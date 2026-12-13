//! Drawing fire: flame sprites over burning cells and objects, embers, and a screen-space
//! decal that chars the ground and shows glowing coals.

use std::sync::{Arc, Mutex};

use bytemuck::{Pod, Zeroable};
use engine_core::math::{DVec2, DVec3, IVec2, Vec3, smoothstep};
use engine_core::prelude::*;
use engine_render::wgpu;
use engine_render::{
    FeatureStats, FrameContext, GpuShared, GrowBuffer, PrepareOut, RenderFeature, RenderPhase,
    RenderSettings, ViewData,
};
use engine_world::{Combustible, WindField};

use crate::embers::Embers;
use crate::field::{FireField, TILE};
use crate::fuel::FuelKind;
use crate::ground::PaintedGround;
use crate::objects::{Burning, FlameLines, FlameShape};
use crate::settings::FireSettings;
use crate::volume::{FireLine, FirePoint, FlameVolumes, FrameFires, WorldMoves, ground_share};

pub const FLAMES_SHADER: &str = include_str!("shaders/flames.wgsl");
pub const SCORCH_SHADER: &str = include_str!("shaders/scorch.wgsl");

/// Vertices per flame: a strip of four quads up its height (`FLAME_SEGMENTS` in flames.wgsl).
const FLAME_VERTICES: u32 = 4 * 6;

/// Grid spacing of the flame sheet under a burning room's ceiling, m.
const SHEET_SPACING_M: f32 = 1.2;

/// GPU layout of `FlameInstance` in `flames.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct FlameInstance {
    pub pos_height: [f32; 4],
    pub shape: [f32; 4],
    pub extra: [f32; 4],
    /// How much smoke lies between the camera and it (x: 0 clear .. 1 hidden; yzw unused but
    /// by ceiling sheets, kind 3: see `sheet_vertex` in flames.wgsl).
    /// Flames are drawn after the smoke, so the smoke in front dims them by this and the smoke
    /// behind them doesn't.
    pub hidden: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct ScorchParams {
    rect: [f32; 4],
    ground: [f32; 4],
    /// Painted grounds, which char themselves (camera-relative min x, z and max x, z): the
    /// decal leaves their ground and grass alone, or it would darken them a second time.
    self_charred: [[f32; 4]; MAX_SELF_CHARRED],
}

/// Most painted grounds the scorch decal leaves alone.
const MAX_SELF_CHARRED: usize = 4;

/// The fire map uploaded for the scorch decal: a window over the field.
struct FireMap {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    size: [u32; 2],
}

/// Largest fire map side, texels (at 0.5 m cells, 512 m).
const MAX_MAP: u32 = 1024;

/// What the heat haze or the flames draw this frame, handed from [`FireFeature`] to
/// [`HazeFeature`] and [`FlamesFeature`].
#[derive(Default)]
struct SpriteDraw {
    pipeline: Option<wgpu::RenderPipeline>,
    group: Option<wgpu::BindGroup>,
    count: u32,
}

/// Something burning, as `FireFeature` reads it.
type BurningItem = (
    Entity,
    &'static GlobalTransform,
    &'static Combustible,
    &'static Burning,
    Option<&'static FlameShape>,
    Option<&'static FlameLines>,
);

#[derive(Default)]
pub struct FireFeature {
    /// What burns (made in `prepare_serial`, read in `prepare_shared`).
    burning_query: Option<QueryState<BurningItem>>,
    /// Painted grounds, charred where they lie.
    grounds_query: Option<QueryState<(&'static PaintedGround, &'static GlobalTransform)>>,
    flame_pipeline: Option<wgpu::RenderPipeline>,
    haze_pipeline: Option<wgpu::RenderPipeline>,
    /// The flame flipbook (made on a worker thread at startup, uploaded when first needed).
    flipbook: Option<(wgpu::Texture, wgpu::TextureView)>,
    scorch_pipeline: Option<wgpu::RenderPipeline>,
    flame_layout: Option<wgpu::BindGroupLayout>,
    scorch_layout: Option<wgpu::BindGroupLayout>,
    instances: Option<GrowBuffer>,
    params: Option<wgpu::Buffer>,
    flame_group: Option<wgpu::BindGroup>,
    scorch_group: Option<wgpu::BindGroup>,
    map: Option<FireMap>,
    scratch: Vec<FlameInstance>,
    keyed: Vec<(f32, FlameInstance)>,
    map_data: Vec<[u16; 4]>,
    /// Field version the map was built from.
    map_version: u64,
    /// Map window: world X/Z of its min corner, texels, base height.
    map_origin: DVec2,
    map_texels: [u32; 2],
    map_base_y: f64,
    map_valid: bool,
    count: u32,
    stats: FeatureStats,
    haze: Arc<Mutex<SpriteDraw>>,
    flames: Arc<Mutex<SpriteDraw>>,
    /// The fires nearest the camera, burning as gas (`volume.rs`).
    volumes: FlameVolumes,
    /// What burns near the main view's camera, for the volumes.
    points: Vec<FirePoint>,
    /// The lines those fires' flames stand along (`FirePoint::lines`).
    lines: Vec<FireLine>,
}

impl FireFeature {
    /// The heat haze over this feature's flames, as its own feature drawn first in the
    /// transparent phase.
    pub fn haze_feature(&self) -> HazeFeature {
        HazeFeature {
            draw: self.haze.clone(),
        }
    }

    /// The flame sprites and embers, as their own feature drawn after the smoke.
    pub fn flames_feature(&self) -> FlamesFeature {
        FlamesFeature {
            draw: self.flames.clone(),
        }
    }

    /// What burns within `range` of the camera, as the flame volumes see it.
    fn gather_points(
        &mut self,
        world: &World,
        view: &ViewData,
        range: f32,
        ground: bool,
        widest: f32,
    ) {
        self.points.clear();
        self.lines.clear();
        let Some(q) = self.burning_query.as_mut() else {
            return;
        };
        let eye = view.origin;
        for (_, gt, c, b, shape, lines) in q.iter(world) {
            if b.intensity <= 0.02 {
                continue;
            }
            let shape = shape
                .copied()
                .unwrap_or_else(|| FlameShape::from_fuel(c.fuel_kg));
            let base = shape.base(gt.translation());
            if shape.radius > widest || (base - eye).length() as f32 > range + shape.height {
                continue;
            }
            let first = self.lines.len() as u32;
            if let Some(lines) = lines {
                self.lines.extend(lines.0.iter().map(|l| FireLine {
                    a: gt.transform_point(Vec3::from(l.from).as_dvec3()),
                    b: gt.transform_point(Vec3::from(l.to).as_dvec3()),
                    radius: l.radius,
                    up: gt.transform_vector(Vec3::from(l.up)),
                    wedge: l.wedge,
                }));
            }
            self.points.push(FirePoint {
                base,
                radius: shape.radius,
                height: shape.height * b.intensity.sqrt().max(0.6),
                full_height: shape.height,
                power: b.intensity.min(1.0),
                soot: 0.6,
                ground: false,
                lines: [first, self.lines.len() as u32 - first],
            });
        }
        let Some(field) = world.get_resource::<FireField>() else {
            return;
        };
        if !ground {
            return;
        }
        let tile_size = field.tile_size();
        let cell = field.cell_m as f64;
        for tile in &field.tiles {
            if tile.burning == 0 {
                continue;
            }
            let o = field.tile_origin(tile.key);
            let center = o + DVec2::splat(tile_size * 0.5);
            let d = DVec2::new(center.x - eye.x, center.y - eye.z).length();
            if d > range as f64 + tile_size {
                continue;
            }
            for y in 0..TILE {
                for x in 0..TILE {
                    let c = tile.cell(IVec2::new(x, y));
                    if !c.is_burning() {
                        continue;
                    }
                    let flame = c.flame_length();
                    let share = ground_share(flame);
                    if share <= 0.0 {
                        continue;
                    }
                    self.points.push(FirePoint {
                        base: DVec3::new(
                            o.x + (x as f64 + 0.5) * cell,
                            tile.base_y + c.ground_y as f64,
                            o.y + (y as f64 + 0.5) * cell,
                        ),
                        // Wider than its cell: neighbouring cells' flames join into a front.
                        radius: cell as f32 * 0.75,
                        height: flame,
                        full_height: flame / c.burn.clamp(0.1, 1.0).sqrt(),
                        power: c.burn.min(1.0) * share,
                        soot: c.kind.behavior().smoke_darkness,
                        ground: true,
                        lines: [0; 2],
                    });
                }
            }
        }
    }

    fn build_instances(&mut self, world: &World, view: &ViewData) {
        self.scratch.clear();
        let Some(q) = self.burning_query.as_mut() else {
            return;
        };
        let objects: Vec<(u32, DVec3, f32, Burning, Option<FlameShape>)> = q
            .iter(world)
            .filter(|(.., b, _, _)| b.intensity > 0.02)
            .map(|(e, gt, c, b, s, _)| (e.index_u32(), gt.translation(), c.fuel_kg, *b, s.copied()))
            .collect();
        let Some(field) = world.get_resource::<FireField>() else {
            return;
        };
        let settings = world.get_resource::<FireSettings>();
        let max_d = settings.map(|s| s.view_distance_m).unwrap_or(1500.0) as f64;
        let widest = settings.map_or(0.0, |s| s.volume_widest_m);
        let wind = world.get_resource::<WindField>();
        let cell = field.cell_m;
        let tile_size = field.tile_size();
        let lean_of = |p: DVec3, h: f32| {
            let w = wind
                .map(|w| w.sample(p + DVec3::Y * h as f64 * 0.5))
                .unwrap_or(Vec3::ZERO);
            // Flames lean with the wind but their own buoyancy keeps them up; tall flames (big,
            // buoyant fires) stand up better than knee-high grass flames.
            let l = w / (3.0 + w.length() * 0.35) * (1.5 / h.max(1.5)).sqrt();
            [l.x, l.z]
        };
        let origin = view.origin;
        let unburnt = |g: IVec2| {
            let (key, local) = FireField::split(g);
            field.tile(key).is_some_and(|t| t.cell(local).is_intact())
        };
        for tile in &field.tiles {
            // How near a burning cell is to fuel that can still catch: 1 on the fire's leading
            // edge, 2 a cell behind it, 3 or more deeper in the burning band.
            let from_edge = |at: IVec2| {
                let inside = |l: IVec2| l.x >= 0 && l.y >= 0 && l.x < TILE && l.y < TILE;
                let mut best = 3;
                for dy in -2..=2i32 {
                    for dx in -2..=2i32 {
                        let ring = dx.abs().max(dy.abs());
                        if ring == 0 || ring >= best {
                            continue;
                        }
                        let l = at + IVec2::new(dx, dy);
                        let intact = if inside(l) {
                            tile.cell(l).is_intact()
                        } else {
                            unburnt(tile.key * TILE + l)
                        };
                        if intact {
                            best = ring;
                        }
                    }
                }
                best
            };
            if tile.burning == 0 {
                continue;
            }
            let o = field.tile_origin(tile.key);
            let center = o + DVec2::splat(tile_size * 0.5);
            let d = DVec2::new(center.x - origin.x, center.y - origin.z).length();
            if d > max_d + tile_size {
                continue;
            }
            let rel_c = (DVec3::new(center.x, tile.base_y, center.y) - origin).as_vec3();
            if !view
                .frustum
                .intersects_sphere(rel_c, tile_size as f32 + 8.0)
            {
                continue;
            }
            // Merge cells far away: one sprite per 2×2 or 4×4 block.
            let block = if d < 70.0 {
                1
            } else if d < 220.0 {
                2
            } else {
                4
            };
            for by in (0..TILE).step_by(block as usize) {
                for bx in (0..TILE).step_by(block as usize) {
                    let mut burn = 0.0f32;
                    let mut flame = 0.0f32;
                    let mut gy = 0.0f32;
                    let mut fresh = 0.0f32;
                    let mut edge = 3;
                    let mut n = 0;
                    for y in by..by + block {
                        for x in bx..bx + block {
                            let at = IVec2::new(x, y);
                            let c = tile.cell(at);
                            if c.is_burning() {
                                burn = burn.max(c.burn);
                                flame = flame.max(c.flame_length());
                                gy += c.ground_y;
                                fresh = fresh.max(c.fuel / c.load.max(1e-3));
                                if block == 1 {
                                    edge = edge.min(from_edge(at));
                                }
                                n += 1;
                            }
                        }
                    }
                    if n == 0 {
                        continue;
                    }
                    let gx = (tile.key.x * TILE + bx) as i64;
                    let gz = (tile.key.y * TILE + by) as i64;
                    let r1 = engine_core::math::hash01(gx, gz, 1, 0xF1);
                    let r2 = engine_core::math::hash01(gx, gz, 2, 0xF1);
                    let r3 = engine_core::math::hash01(gx, gz, 3, 0xF1);
                    let size = block as f64 * cell as f64;
                    let p = DVec3::new(
                        o.x + bx as f64 * cell as f64 + size * (0.25 + 0.5 * r1 as f64),
                        tile.base_y + (gy / n as f32) as f64 - 0.05,
                        o.y + by as f64 * cell as f64 + size * (0.25 + 0.5 * r2 as f64),
                    );
                    // A grass fire's flames stand along its leading edge, tallest and brightest
                    // where they bite into fresh fuel and lean out over it; behind them the
                    // band still burning has only scattered, lower flames over blackened
                    // stubble, gaps between them (as in photographs of grass fires). Drawn as
                    // a sprite per burning cell, every one alike, the band read as a flat
                    // orange carpet.
                    let young = smoothstep(0.35, 0.9, fresh);
                    let lead = match edge {
                        1 => 1.0,
                        2 => 0.75,
                        // Its fuel nearly gone, the flame is dying down.
                        _ if fresh < 0.08 => 0.0,
                        _ => young * young * 0.45,
                    };
                    // Far off, each sprite stands for a block of cells and the gaps between
                    // flames are smaller than a pixel: keep them all.
                    let keep = if block > 1 {
                        1.0
                    } else if fresh < 0.08 {
                        0.12
                    } else {
                        0.25 + 0.75 * lead
                    };
                    let r4 = engine_core::math::hash01(gx, gz, 4, 0xF1);
                    if r4 > keep {
                        continue;
                    }
                    let h = flame
                        * (0.4 + 1.2 * r3 * r3)
                        * (1.0 + 0.15 * (block as f32 - 1.0))
                        * (0.7 + 0.5 * lead);
                    if h < 0.12 {
                        continue;
                    }
                    // The flipbook's flame fills about 70% of the sprite's width at its base. A
                    // short flame stays about as wide as it is tall: stretched across its whole
                    // cell it would lie on the burnt ground as a flat red smear. Behind the
                    // edge, narrower still, so the black ground shows between them.
                    let w = (size as f32 * 0.8 + h * 0.3)
                        .min(h * 0.6 + size as f32 * 0.1 * block as f32)
                        .max(0.08)
                        * (0.7 + 0.3 * lead);
                    let rel = (p - origin).as_vec3();
                    let lean = lean_of(p, h);
                    // A flame volume shows this fire: the sprite gives way to it, and only
                    // bends the air above (kind 2).
                    let left = 1.0 - self.volumes.plan.cover(p, true) * ground_share(flame);
                    let kind = if left < 0.05 { 2.0 } else { 0.0 };
                    self.scratch.push(FlameInstance {
                        hidden: [0.0; 4],
                        pos_height: [rel.x, rel.y, rel.z, h.max(0.2)],
                        // Ground flames overlap a lot along a front: each one is dimmer.
                        shape: [
                            w,
                            burn.min(1.0)
                                * (0.45 + 0.4 * lead)
                                * if kind > 1.0 { 1.0 } else { left },
                            r1 * 97.0 + r2 * 13.0,
                            kind,
                        ],
                        // The root fades in over the bottom tenth, down among the blades.
                        extra: [lean[0], lean[1], burn, 0.1],
                    });
                }
            }
        }

        // Torches, lanterns and candles: a few small sprites each (one for a wick's flame).
        if let Some(lamps) = world.get_resource::<crate::lamps::LampFlames>() {
            for f in &lamps.0 {
                let rel_c = (f.base - origin).as_vec3();
                if rel_c.length() as f64 > max_d.min(400.0)
                    || !view.frustum.intersects_sphere(rel_c, f.height + 0.2)
                {
                    continue;
                }
                let torch = f.kind == crate::lamps::LampKind::Torch;
                if !torch {
                    // A lamp's steady teardrop (flames.wgsl `steady_flame`), its sprite
                    // reaching below and round the flame for its glow.
                    let half = (f.width * 0.5).max(1e-3);
                    let sprite = f.height * 0.55;
                    let p = f.base - DVec3::Y * (f.height * 0.25) as f64;
                    let rel = (p - origin).as_vec3();
                    self.scratch.push(FlameInstance {
                        hidden: [0.0; 4],
                        pos_height: [rel.x, rel.y, rel.z, f.height * 1.6],
                        shape: [sprite, f.intensity, f.seed as f32 % 113.0, 0.0],
                        extra: [f.lean[0], f.lean[1], f.intensity, -(sprite / half)],
                    });
                    continue;
                }
                let count = 4;
                for i in 0..count {
                    let r = |k: i64| engine_core::math::hash01(f.seed as i64, i, k, 0xF3);
                    // A torch's head burns all over: the tall flame from its top, shorter ones
                    // licking up its sides.
                    let (off, y0, tall) = if i == 0 {
                        (Vec3::ZERO, -0.03, 1.0)
                    } else {
                        let a = r(1) * std::f32::consts::TAU;
                        (
                            Vec3::new(a.cos(), 0.0, a.sin()) * 0.035,
                            -0.12 + 0.06 * r(2),
                            0.45 + 0.3 * r(3),
                        )
                    };
                    let h = f.height * tall;
                    let p = f.base + (off + Vec3::Y * y0).as_dvec3();
                    let rel = (p - origin).as_vec3();
                    self.scratch.push(FlameInstance {
                        hidden: [0.0; 4],
                        pos_height: [rel.x, rel.y, rel.z, h],
                        shape: [
                            f.width * if i == 0 { 1.0 } else { 0.7 },
                            f.intensity,
                            r(5) * 113.0,
                            0.0,
                        ],
                        extra: [f.lean[0], f.lean[1], f.intensity, 0.2],
                    });
                }
            }
        }

        // Burning objects: a cluster of sprites filling their flame volume.
        for (id, pos, fuel_kg, b, shape) in objects.iter().copied() {
            let shape = shape.unwrap_or_else(|| FlameShape::from_fuel(fuel_kg));
            let base = shape.base(pos);
            // (A fire too wide for a volume keeps its sprites inside another fire's box.)
            let left = if shape.radius > widest {
                1.0
            } else {
                1.0 - self.volumes.plan.cover(base, false)
            };
            let kind = if left < 0.05 { 2.0 } else { 0.0 };
            let rel_c = (shape.center(pos) - origin).as_vec3();
            if rel_c.length() as f64 > max_d
                || !view
                    .frustum
                    .intersects_sphere(rel_c, shape.radius + shape.height)
            {
                continue;
            }
            let count = ((shape.radius * shape.height * 2.0).clamp(7.0, 32.0) * b.intensity.sqrt())
                .ceil() as u32;
            let id = id as i64;
            for i in 0..count {
                let r = |k: i64| engine_core::math::hash01(id, i as i64, k, 0xF2);
                let a = r(1) * std::f32::consts::TAU;
                // The first flame is the tall one in the middle; the others crowd round it.
                let (rad, y0, tall) = if i == 0 {
                    (0.0, 0.0, 1.0)
                } else {
                    (
                        r(2).sqrt() * shape.radius * 0.75,
                        r(3) * r(3) * shape.height * 0.4,
                        0.5 + 0.4 * r(4),
                    )
                };
                let h = shape.height * tall * b.intensity.sqrt().max(0.6);
                let p =
                    base + DVec3::new((a.cos() * rad) as f64, y0 as f64, (a.sin() * rad) as f64);
                let rel = (p - origin).as_vec3();
                let lean = lean_of(p, h);
                // The flames crowding round rise out of the fire, not off a flat line in the
                // air: their roots fade in over a third of their height.
                let root = if i == 0 { 0.15 } else { 0.35 };
                self.scratch.push(FlameInstance {
                    hidden: [0.0; 4],
                    pos_height: [rel.x, rel.y, rel.z, h],
                    shape: [
                        // No wider than about half the height: the flipbook's tongues smear
                        // sideways when stretched; wide fires get more sprites instead.
                        (shape.radius * 0.8 + h * 0.2).min(h * 0.45).max(0.25)
                            * if i == 0 { 1.2 } else { 1.0 },
                        b.intensity.min(1.0) * if kind > 1.0 { 1.0 } else { left },
                        r(5) * 113.0,
                        kind,
                    ],
                    extra: [lean[0], lean[1], b.intensity, root],
                });
            }
        }

        // Buildings on fire: flames out of their doors and windows, rolling under burning
        // ceilings and up burning walls; and flour flashing.
        if let Some(rooms) = world.get_resource::<crate::rooms::RoomFires>() {
            self.room_flames(rooms, &objects, view, max_d);
        }
        // Little flames a gust fans on a ruin's smouldering heaps.
        if let Some(ruin) = world.get_resource::<crate::ruin::RuinFlames>() {
            for &(at, tall, fan, seed) in &ruin.0 {
                let rel = (at - origin).as_vec3();
                if rel.length() as f64 > max_d || !view.frustum.intersects_sphere(rel, tall + 0.5) {
                    continue;
                }
                let h = |k: i64| engine_core::math::hash01(seed as i64, k, 0, 0xFB);
                self.scratch.push(FlameInstance {
                    hidden: [0.0; 4],
                    pos_height: [rel.x, rel.y, rel.z, tall],
                    shape: [0.12 + 0.12 * h(1), fan, h(2) * 113.0, 0.0],
                    extra: [0.0, 0.0, fan, 0.3],
                });
            }
        }
        if let Some(flashes) = world.get_resource::<crate::rooms::DustFlashes>() {
            for (n, f) in flashes.0.iter().enumerate() {
                let rel_c = (f.center - origin).as_vec3();
                if rel_c.length() as f64 > max_d
                    || !view.frustum.intersects_sphere(rel_c, f.radius * 2.0)
                {
                    continue;
                }
                let t = f.age / crate::rooms::FLASH_SECS;
                // Swells fast, then burns out from inside as it rises.
                let grow = (t * 4.0).min(1.0).sqrt();
                let fade = (1.0 - t).clamp(0.0, 1.0);
                let r = f.radius * (0.4 + 0.6 * grow);
                for i in 0..40u32 {
                    let h = |k: i64| engine_core::math::hash01(n as i64, i as i64, k, 0xF7);
                    let dir = Vec3::new(h(1) * 2.0 - 1.0, h(2) * 2.0 - 1.0, h(3) * 2.0 - 1.0)
                        .normalize_or_zero();
                    let at = rel_c + dir * r * h(4).sqrt() * 0.8 + Vec3::Y * (t * r * 0.6);
                    let tall = r * (0.6 + 0.6 * h(5)) * (0.5 + grow);
                    self.scratch.push(FlameInstance {
                        hidden: [0.0; 4],
                        pos_height: [at.x, at.y - tall * 0.4, at.z, tall],
                        shape: [tall * 0.7, fade * fade, h(6) * 113.0, 0.0],
                        extra: [dir.x * 0.4, dir.z * 0.4, fade, 0.3],
                    });
                }
            }
        }

        // Embers.
        if let Some(embers) = world.get_resource::<Embers>() {
            for e in &embers.list {
                let rel = (e.position - origin).as_vec3();
                if rel.length() > 400.0 || !view.frustum.intersects_sphere(rel, 1.0) {
                    continue;
                }
                self.scratch.push(FlameInstance {
                    hidden: [0.0; 4],
                    pos_height: [rel.x, rel.y, rel.z, 0.0],
                    shape: [
                        // The glowing core: a few millimeters of a flake that's mostly ash.
                        e.size * 0.3,
                        1.0,
                        e.age * 3.1 + e.size * 1000.0,
                        1.0,
                    ],
                    extra: [
                        e.velocity.x,
                        e.velocity.y,
                        e.velocity.z,
                        e.heat.clamp(0.0, 1.0),
                    ],
                });
            }
        }

        // Back to front (alpha is small, but it keeps tall flames in front looking right).
        self.keyed.clear();
        self.keyed.extend(self.scratch.iter().map(|i| {
            let p = Vec3::new(i.pos_height[0], i.pos_height[1], i.pos_height[2]);
            // Ceiling sheets first: they are the layer above every flame in the room.
            let sheet = if i.shape[3] > 2.5 { 1.0e12 } else { 0.0 };
            (p.length_squared() + sheet, *i)
        }));
        self.keyed.sort_by(|a, b| b.0.total_cmp(&a.0));
        self.scratch.clear();
        self.scratch.extend(self.keyed.iter().map(|(_, i)| *i));
        if let Some(obscurance) = world.get_resource::<engine_world::Obscurance>() {
            veil_in_smoke(&mut self.scratch, obscurance, view.origin);
        }
    }

    /// Sprites for the fires of rooms: out of openings, under ceilings, up walls.
    fn room_flames(
        &mut self,
        rooms: &crate::rooms::RoomFires,
        objects: &[(u32, DVec3, f32, Burning, Option<FlameShape>)],
        view: &ViewData,
        max_d: f64,
    ) {
        let origin = view.origin;
        for (n, f) in rooms.flames.iter().enumerate() {
            let rel_c = (f.top - origin).as_vec3();
            if rel_c.length() as f64 > max_d
                || !view
                    .frustum
                    .intersects_sphere(rel_c, f.height_m + f.opening_m + 2.0)
            {
                continue;
            }
            let half_w = f.along.length();
            let count = ((half_w * 2.0 / 0.3).ceil() as u32).clamp(3, 12);
            let strength = (f.hrr_w / 1.0e6).sqrt().clamp(0.35, 1.0);
            for i in 0..count {
                let h = |k: i64| engine_core::math::hash01(n as i64 + 1000, i as i64, k, 0xF5);
                let t = (i as f32 + 0.5) / count as f32 * 2.0 - 1.0;
                // Out of the upper part of the opening, then up the wall above it.
                let root = f.top + (f.along * t * 0.85 + f.out * (0.1 + 0.25 * h(1))).as_dvec3()
                    - DVec3::Y * (f.opening_m * (0.25 + 0.2 * h(2))) as f64;
                let tall = (f.height_m + f.opening_m * 0.35) * (0.55 + 0.6 * h(3) * h(3));
                let rel = (root - origin).as_vec3();
                self.scratch.push(FlameInstance {
                    hidden: [0.0; 4],
                    pos_height: [rel.x, rel.y, rel.z, tall],
                    shape: [
                        (half_w * 2.0 / count as f32 * 1.8)
                            .min(tall * 0.45)
                            .max(0.25),
                        strength,
                        h(4) * 113.0,
                        0.0,
                    ],
                    extra: [f.out.x * 0.55, f.out.z * 0.55, strength, 0.2],
                });
            }
        }
        for (n, r) in rooms.rooms.iter().enumerate() {
            let hot = (r.hrr_w / 1.5e6).clamp(0.0, 1.0);
            let rolling = if r.flashed_over && r.hrr_w > 0.0 {
                hot.max(r.lining_burning)
            } else {
                r.lining_burning
            };
            let rollover = r.layer_c(r.ambient_c) > 480.0;
            if (rolling < 0.03 && !rollover && r.burnt_through() * r.fierce() < 0.05)
                || r.boxes.is_empty()
            {
                continue;
            }
            let c = (r.min + r.max) * 0.5;
            let rel_c = (c - origin).as_vec3();
            let radius = ((r.max - r.min).length() * 0.5) as f32;
            if rel_c.length() as f64 > max_d || !view.frustum.intersects_sphere(rel_c, radius) {
                continue;
            }
            // Under the ceiling: flames rolling along the underside of the hot layer, from
            // where the fire's plume strikes the ceiling out toward the walls (see
            // `ceiling_sheet` in flames.wgsl).
            if !r.roofless {
                self.ceiling_sheet(n, r, rolling, objects, view);
            }
            // Up the walls where the lining burns.
            if r.lining_burning > 0.05 {
                let count = (r.perimeter / 1.0 * r.lining_burning)
                    .ceil()
                    .clamp(2.0, 40.0) as u32;
                for i in 0..count {
                    let h = |k: i64| engine_core::math::hash01(n as i64 + 9000, i as i64, k, 0xF8);
                    // A point on the box's side faces, a little in from the wall.
                    let side = (h(1) * 4.0) as u32;
                    let along = h(2);
                    let u = match side {
                        0 => Vec3::new(0.03, 0.0, along),
                        1 => Vec3::new(0.97, 0.0, along),
                        2 => Vec3::new(along, 0.0, 0.03),
                        _ => Vec3::new(along, 0.0, 0.97),
                    };
                    let floor = r.point(i as usize, u);
                    let height = r.height();
                    let y0 = height * (0.1 + 0.5 * h(3));
                    let tall = (height - y0).min(0.6 + 1.2 * h(4));
                    let rel = (floor + DVec3::Y * y0 as f64 - origin).as_vec3();
                    self.scratch.push(FlameInstance {
                        hidden: [0.0; 4],
                        pos_height: [rel.x, rel.y, rel.z, tall],
                        shape: [0.35 + 0.3 * h(5), r.lining_burning, h(6) * 113.0, 0.0],
                        extra: [0.0, 0.0, r.lining_burning, 0.35],
                    });
                }
            }
            // Burnt through: the boards' outer faces burn too, flames up the outside of the
            // walls (a burning wall holds flames a meter or two tall), and once the ceiling
            // of a top room goes, fire stands up out of the roof.
            let through = r.burnt_through() * r.fierce();
            if through < 0.05 {
                continue;
            }
            let height = r.height();
            let outside = (r.perimeter / 1.6 * through).ceil().clamp(1.0, 40.0) as u32;
            for i in 0..outside {
                let h = |k: i64| engine_core::math::hash01(n as i64 + 13000, i as i64, k, 0xF9);
                let side = (h(1) * 4.0) as u32;
                let along = 0.05 + 0.9 * h(2);
                let (u, out) = match side {
                    0 => (Vec3::new(-0.03, 0.0, along), Vec3::NEG_X),
                    1 => (Vec3::new(1.03, 0.0, along), Vec3::X),
                    2 => (Vec3::new(along, 0.0, -0.03), Vec3::NEG_Z),
                    _ => (Vec3::new(along, 0.0, 1.03), Vec3::Z),
                };
                let k = i as usize;
                let y0 = height * (0.15 + 0.55 * h(3));
                let foot = r.point(k, u) + DVec3::Y * y0 as f64;
                // Only where the wall is an outside wall (no room beyond it).
                let out = r
                    .to_world
                    .transform_vector3(out.as_dvec3())
                    .normalize_or_zero();
                if rooms.room_at(foot + out * 0.4).is_some() {
                    continue;
                }
                let foot = foot + out * 0.35;
                let out = out.as_vec3();
                let tall = 0.8 + 1.6 * h(4) * h(4);
                let rel = (foot - origin).as_vec3();
                self.scratch.push(FlameInstance {
                    hidden: [0.0; 4],
                    pos_height: [rel.x, rel.y, rel.z, tall],
                    shape: [0.4 + 0.35 * h(5), through, h(6) * 113.0, 0.0],
                    extra: [out.x * 0.35, out.z * 0.35, through, 0.3],
                });
            }
            let top = r.point(0, Vec3::new(0.5, 1.0, 0.5)) + DVec3::Y * 0.6;
            if rooms.room_at(top).is_none() && through > 0.3 {
                let roof = (r.area / 2.5 * through).ceil().clamp(1.0, 24.0) as u32;
                for i in 0..roof {
                    let h = |k: i64| engine_core::math::hash01(n as i64 + 17000, i as i64, k, 0xFA);
                    let p = r.point(
                        i as usize,
                        Vec3::new(0.1 + 0.8 * h(1), 1.0, 0.1 + 0.8 * h(2)),
                    );
                    let tall = 2.0 + 3.0 * h(3);
                    let rel = (p + DVec3::Y * 0.2 - origin).as_vec3();
                    self.scratch.push(FlameInstance {
                        hidden: [0.0; 4],
                        pos_height: [rel.x, rel.y, rel.z, tall],
                        shape: [0.8 + 0.6 * h(4), through, h(5) * 113.0, 0.0],
                        extra: [0.0, 0.0, through, 0.2],
                    });
                }
            }
        }
    }

    /// Tiles of the flame sheet under a room's ceiling ([`FlameInstance`] kind 3).
    ///
    /// Rollover: once the hot layer passes about 500 °C its gas burns where it meets the air
    /// below, flames running out under the ceiling from the plume (they reach the walls by
    /// about 700 °C); at flashover the whole layer burns. `rolling` is how much of the
    /// lining is in flames (or the room flashed over).
    fn ceiling_sheet(
        &mut self,
        n: usize,
        r: &crate::rooms::RoomFire,
        rolling: f32,
        objects: &[(u32, DVec3, f32, Burning, Option<FlameShape>)],
        view: &ViewData,
    ) {
        let depth = r.layer_depth();
        let layer_c = r.layer_c(r.ambient_c);
        let spread = if r.flashed_over && r.hrr_w > 0.0 {
            1.0
        } else {
            ((layer_c - 480.0) / 220.0).clamp(0.0, 1.0)
        };
        let intensity = rolling.max(spread * 0.75).min(1.0);
        if depth < 0.1 || intensity < 0.03 || r.boxes.is_empty() {
            return;
        }
        let to_room = r.to_world.inverse();
        // The plume strikes the ceiling over the biggest fire in the room.
        let src = objects
            .iter()
            .filter(|o| r.holds(o.1))
            .max_by(|a, b| (a.2 * a.3.intensity).total_cmp(&(b.2 * b.3.intensity)))
            .map(|o| to_room.transform_point3(o.1).as_vec3())
            .unwrap_or(r.boxes[0].center);
        let reach = (r.max - r.min).length() as f32;
        let front = if spread >= 1.0 {
            1.0e3
        } else {
            spread * reach * 1.1
        };
        let ax = r.to_world.transform_vector3(DVec3::X);
        let yaw = (-ax.z).atan2(ax.x) as f32;
        // The layer's underside, kept a little under the ceiling and, when the layer reaches
        // down most of the room, near the top of it (that is where it burns, its tongues
        // hanging from there: see `ceiling_sheet`).
        let y = r.ceiling_y - depth.clamp(0.25, 0.5) as f64;
        let origin = view.origin;
        for b in &r.boxes {
            let half = b.half_extents;
            let nx = ((half.x * 2.0 / SHEET_SPACING_M).ceil() as u32).clamp(1, 24);
            let nz = ((half.z * 2.0 / SHEET_SPACING_M).ceil() as u32).clamp(1, 24);
            let sx = half.x * 2.0 / nx as f32;
            let sz = half.z * 2.0 / nz as f32;
            for i in 0..=nx {
                for j in 0..=nz {
                    let lx = b.center.x - half.x + i as f32 * sx;
                    let lz = b.center.z - half.z + j as f32 * sz;
                    let w = r
                        .to_world
                        .transform_point3(DVec3::new(lx as f64, 0.0, lz as f64));
                    let rel = (DVec3::new(w.x, y, w.z) - origin).as_vec3();
                    if !view.frustum.intersects_sphere(rel, sx.max(sz) * 1.5) {
                        continue;
                    }
                    let cut = (i == 0) as u32
                        | ((i == nx) as u32) << 1
                        | ((j == 0) as u32) << 2
                        | ((j == nz) as u32) << 3;
                    self.scratch.push(FlameInstance {
                        hidden: [0.0, cut as f32, src.x, src.z],
                        pos_height: [rel.x, rel.y, rel.z, sz],
                        shape: [sx, intensity, (n as f32 * 7.31).fract() * 113.0, 3.0],
                        extra: [lx, lz, yaw, front],
                    });
                }
            }
        }
    }

    /// Rebuild the fire map texture when the field changed.
    fn build_map(&mut self, world: &World, gpu: &GpuShared, view: &ViewData) {
        let Some(field) = world.get_resource::<FireField>() else {
            self.map_valid = false;
            return;
        };
        let version: u64 = field
            .tiles
            .iter()
            .map(|t| t.version)
            .sum::<u64>()
            .wrapping_add(field.tiles.len() as u64 * 1_000_003);
        let cell = field.cell_m as f64;
        let tile_size = field.tile_size();
        let settings = world.get_resource::<FireSettings>();
        let max_d = settings.map(|s| s.view_distance_m).unwrap_or(1500.0) as f64;
        // Window: tiles with something to show near the camera, clamped around the camera.
        let mut min = DVec2::splat(f64::INFINITY);
        let mut max = DVec2::splat(f64::NEG_INFINITY);
        let mut base_y = f64::INFINITY;
        let cam = DVec2::new(view.origin.x, view.origin.z);
        let half = MAX_MAP as f64 * cell * 0.5;
        for t in &field.tiles {
            let o = field.tile_origin(t.key);
            let c = o + DVec2::splat(tile_size * 0.5);
            if (c - cam).length() > max_d.min(half * 1.5) + tile_size {
                continue;
            }
            if !t
                .cells
                .iter()
                .any(|c| c.scorch > 0.0 || c.glow > 0.0 || c.burn > 0.0)
            {
                continue;
            }
            min = min.min(o);
            max = max.max(o + DVec2::splat(tile_size));
            base_y = base_y.min(t.base_y);
        }
        if !min.x.is_finite() {
            self.map_valid = false;
            return;
        }
        min = min.max(cam - DVec2::splat(half));
        max = max.min(cam + DVec2::splat(half));
        if max.x <= min.x || max.y <= min.y {
            self.map_valid = false;
            return;
        }
        let texels = [
            (((max.x - min.x) / cell).round() as u32).clamp(1, MAX_MAP),
            (((max.y - min.y) / cell).round() as u32).clamp(1, MAX_MAP),
        ];
        let same_window = self.map_valid
            && self.map_origin == min
            && self.map_texels == texels
            && self.map_base_y == base_y;
        if same_window && version == self.map_version {
            return;
        }
        self.map_version = version;
        self.map_origin = min;
        self.map_texels = texels;
        self.map_base_y = base_y;
        self.map_valid = true;

        let [w, h] = texels;
        self.map_data.clear();
        self.map_data.resize((w * h) as usize, [0; 4]);
        let first = field.cell_coord(DVec3::new(min.x + cell * 0.5, 0.0, min.y + cell * 0.5));
        for t in &field.tiles {
            let o = t.key * TILE;
            for ly in 0..TILE {
                let ty = o.y + ly - first.y;
                if ty < 0 || ty >= h as i32 {
                    continue;
                }
                for lx in 0..TILE {
                    let tx = o.x + lx - first.x;
                    if tx < 0 || tx >= w as i32 {
                        continue;
                    }
                    let c = t.cell(IVec2::new(lx, ly));
                    let ground = (t.base_y + c.ground_y as f64 - base_y) as f32;
                    // Burning petrol has no glowing bed under its flames (they stand off the
                    // liquid on a dark layer of vapor): only the light of the flames above.
                    // Once the film has burned off there is nothing left to light.
                    let (glow, base) = if c.kind == FuelKind::Accelerant {
                        (0.0, if c.fuel > 0.0 { c.burn * 0.12 } else { 0.0 })
                    } else {
                        // The fuel bed glows under its flames while it still has fuel to burn:
                        // bright along the edge, gone where only the flames' tail is left.
                        let fresh = smoothstep(0.06, 0.45, c.fuel / c.load.max(1e-3));
                        (c.glow.max(c.burn * 0.6), c.burn * fresh)
                    };
                    self.map_data[(ty as u32 * w + tx as u32) as usize] =
                        [f16(c.scorch), f16(glow), f16(base), f16(ground)];
                }
            }
        }
        let recreate = self.map.as_ref().is_none_or(|m| m.size != texels);
        if recreate {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("fire map"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.map = Some(FireMap {
                texture,
                view,
                size: texels,
            });
            self.scorch_group = None;
        }
        let map = self.map.as_ref().expect("fire map");
        gpu.queue.write_texture(
            map.texture.as_image_copy(),
            bytemuck::cast_slice(&self.map_data),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 8),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }
}

/// The flame flipbook as a 3D texture (across, up, frame), simulating it first if the worker
/// thread hasn't finished.
fn upload_flipbook(gpu: &GpuShared) -> (wgpu::Texture, wgpu::TextureView) {
    let book = crate::flipbook::flipbook();
    let [w, h, frames] = book.size;
    let size = wgpu::Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: frames,
    };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("fire flipbook"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::Rg8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        texture.as_image_copy(),
        bytemuck::cast_slice(&book.texels),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w * 2),
            rows_per_image: Some(h),
        },
        size,
    );
    let view = texture.create_view(&Default::default());
    (texture, view)
}

/// f32 → IEEE half (round to nearest, no NaN handling needed for these values).
pub fn f16(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mant = bits & 0x7f_ffff;
    if exp <= 0 {
        if exp < -10 {
            return sign;
        }
        let m = (mant | 0x80_0000) >> (1 - exp);
        return sign | ((m + 0x1000) >> 13) as u16;
    }
    if exp >= 31 {
        return sign | 0x7c00;
    }
    let h = sign as u32 | ((exp as u32) << 10) | (mant >> 13);
    // Round half up on the dropped bits.
    (h + ((mant >> 12) & 1)) as u16
}

/// How much the smoke between the camera (`origin`) and each flame hides it: flames are drawn
/// after the smoke, so the smoke in front of a flame dims it and the smoke behind it doesn't
/// (drawn before, the smoke veiled every flame in a smoke-filled room as if the whole room
/// stood in front of it). Looked up a little up each flame, where its light is.
fn veil_in_smoke(
    instances: &mut [FlameInstance],
    obscurance: &engine_world::Obscurance,
    origin: DVec3,
) {
    // Only the smoke module's own smoke, which is drawn before the flames: fog already dims
    // them in their shader, and foliage (also a source) is drawn and depth-tested anyway.
    let mut smoke = obscurance.clone();
    let others: Vec<String> = smoke
        .names()
        .filter(|n| *n != SMOKE_SOURCE)
        .map(str::to_string)
        .collect();
    for n in &others {
        smoke.remove(n);
    }
    if smoke.names().next().is_none() {
        return;
    }
    let obscurance = &smoke;
    engine_core::tasks::par_chunks_mut(instances, 64, |_, chunk| {
        for i in chunk {
            let base = Vec3::new(i.pos_height[0], i.pos_height[1], i.pos_height[2]);
            // Embers and ceiling sheets: at their point; flames: partway up.
            let ember = (i.shape[3] > 0.5 && i.shape[3] < 1.5) || i.shape[3] > 2.5;
            let at = if ember {
                base
            } else {
                base + Vec3::Y * i.pos_height[3] * 0.4
            };
            let t = obscurance.transmittance(origin, origin + at.as_dvec3());
            // The raymarch breaks thin smoke into billows with gaps between them, so it shows
            // a little less smoke than the simulation holds.
            i.hidden[0] = 1.0 - t.powf(VEIL_POWER);
        }
    });
}

/// The name the smoke module's smoke goes by in [`engine_world::Obscurance`].
const SMOKE_SOURCE: &str = "smoke";

/// How much thinner the drawn smoke is than the simulated smoke, as a power of transmittance.
const VEIL_POWER: f32 = 0.8;

impl RenderFeature for FireFeature {
    fn name(&self) -> &str {
        "fire"
    }

    /// After water and before smoke: the scorched ground and the flame volumes, which smoke
    /// drawn later veils.
    fn order(&self) -> i32 {
        40
    }

    fn needs_scene_copy(&self) -> bool {
        true
    }

    fn init(&mut self, gpu: &GpuShared) {
        self.volumes.init(gpu);
        let device = &gpu.device;
        let depth_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Depth,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let flame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fire flames"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                depth_entry(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let scorch_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fire scorch"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                depth_entry(2),
            ],
        });
        let premultiplied = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let pipeline = |label: &str,
                        src: &str,
                        layout: &wgpu::BindGroupLayout,
                        vs: &str,
                        fs: &str,
                        depth_test: bool| {
            let shader = gpu.shader(label, src, true);
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(&gpu.frame_layout), Some(layout)],
                immediate_size: 0,
            });
            let mut depth = gpu.depth_state(false);
            if !depth_test {
                depth.depth_compare = Some(wgpu::CompareFunction::Always);
            }
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(depth),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: gpu.formats.hdr,
                        blend: Some(premultiplied),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        self.flame_pipeline = Some(pipeline(
            "fire flames",
            FLAMES_SHADER,
            &flame_layout,
            "vs_flame",
            "fs_flame",
            true,
        ));
        self.haze_pipeline = Some(pipeline(
            "fire heat haze",
            FLAMES_SHADER,
            &flame_layout,
            "vs_haze",
            "fs_haze",
            true,
        ));
        // Simulate the flame flipbook in the background; it's waited for only if a flame needs
        // drawing before it's done.
        std::thread::spawn(|| {
            crate::flipbook::flipbook();
        });
        self.scorch_pipeline = Some(pipeline(
            "fire scorch",
            SCORCH_SHADER,
            &scorch_layout,
            "vs_scorch",
            "fs_scorch",
            false,
        ));
        self.instances = Some(GrowBuffer::new(
            device,
            "fire instances",
            wgpu::BufferUsages::STORAGE,
            4096 * std::mem::size_of::<FlameInstance>() as u64,
        ));
        self.params = Some(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fire scorch params"),
            size: std::mem::size_of::<ScorchParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        self.flame_layout = Some(flame_layout);
        self.scorch_layout = Some(scorch_layout);
    }

    fn resize(&mut self, _gpu: &GpuShared, _width: u32, _height: u32) {
        // The scene depth copy is recreated with the other size-dependent targets.
        self.flame_group = None;
        self.scorch_group = None;
    }

    fn prepares_shared(&self) -> bool {
        true
    }

    fn prepare_serial(
        &mut self,
        world: &mut World,
        _gpu: &GpuShared,
        _view: &ViewData,
        _settings: &RenderSettings,
    ) {
        if self.burning_query.is_none() {
            self.burning_query = Some(world.query());
        }
        if self.grounds_query.is_none() {
            self.grounds_query = Some(world.query());
        }
    }

    fn prepare_shared(
        &mut self,
        world: &World,
        gpu: &GpuShared,
        view: &ViewData,
        _settings: &RenderSettings,
        out: &mut PrepareOut,
    ) {
        self.stats = FeatureStats::default();
        self.count = 0;
        if world
            .get_resource::<FireSettings>()
            .is_some_and(|s| !s.enabled)
        {
            self.map_valid = false;
            return;
        }
        if let Some(settings) = world.get_resource::<FireSettings>() {
            // The main view hands the volumes out and steps them; other views (mirrors) draw
            // them as it left them.
            let main = !view.extra_view;
            if main {
                self.gather_points(
                    world,
                    view,
                    settings.volume_range_m,
                    settings.volume_ground,
                    settings.volume_widest_m,
                );
            }
            let wind = world.get_resource::<WindField>();
            let dt = world.get_resource::<Time>().map_or(0.0, |t| t.delta_secs());
            self.volumes.prepare(
                gpu,
                view,
                |p| wind.map_or(Vec3::ZERO, |w| w.sample(p)),
                FrameFires {
                    points: main.then_some(self.points.as_slice()),
                    lines: &self.lines,
                    dt,
                    settings,
                    moves: world.get_resource::<WorldMoves>(),
                },
            );
        }
        self.build_instances(world, view);
        self.build_map(world, gpu, view);
        if !self.scratch.is_empty() && self.flipbook.is_none() {
            self.flipbook = Some(upload_flipbook(gpu));
            self.flame_group = None;
        }
        if let Some(buf) = &mut self.instances {
            if !self.scratch.is_empty()
                && buf.write(&gpu.device, &gpu.queue, bytemuck::cast_slice(&self.scratch))
            {
                self.flame_group = None;
            }
            self.count = self.scratch.len() as u32;
        }
        if self.map_valid
            && let Some(params) = &self.params
        {
            let cell = world
                .get_resource::<FireField>()
                .map(|f| f.cell_m)
                .unwrap_or(0.5);
            let rel_min = DVec2::new(
                self.map_origin.x - view.origin.x,
                self.map_origin.y - view.origin.z,
            );
            let mut self_charred = [[0.0; 4]; MAX_SELF_CHARRED];
            let mut count = 0;
            let grounds = self.grounds_query.as_mut().into_iter();
            for (g, t) in grounds.flat_map(|q| q.iter(world)).take(MAX_SELF_CHARRED) {
                // Inside its frayed edge, where the terrain under it no longer shows.
                let at = t.translation() - view.origin;
                let half = DVec2::new(
                    (g.half_extents[0] - g.edge_m).max(0.0) as f64,
                    (g.half_extents[1] - g.edge_m).max(0.0) as f64,
                );
                self_charred[count] = [
                    (at.x - half.x) as f32,
                    (at.z - half.y) as f32,
                    (at.x + half.x) as f32,
                    (at.z + half.y) as f32,
                ];
                count += 1;
            }
            let p = ScorchParams {
                self_charred,
                rect: [
                    rel_min.x as f32,
                    rel_min.y as f32,
                    self.map_texels[0] as f32 * cell,
                    self.map_texels[1] as f32 * cell,
                ],
                ground: [
                    (self.map_base_y - view.origin.y) as f32,
                    cell,
                    view.time,
                    count as f32,
                ],
            };
            gpu.queue.write_buffer(params, 0, bytemuck::bytes_of(&p));
        }
        self.stats.instances = self.count;
        self.stats.draw_calls = self.count.min(1) + self.map_valid as u32;
        out.set("fire.sprites", self.count as f64);
        out.set(
            "fire.volumes",
            self.volumes.plan.slots.iter().flatten().count() as f64,
        );
    }

    fn compute(&mut self, encoder: &mut wgpu::CommandEncoder, ctx: &FrameContext) {
        self.volumes.compute(encoder, ctx);
        let device = &ctx.gpu.device;
        if self.flame_group.is_none()
            && let (Some(layout), Some(buf), Some((_, book))) =
                (&self.flame_layout, &self.instances, &self.flipbook)
        {
            self.flame_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fire flames"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: buf.buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(ctx.scene_depth_copy),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(book),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(ctx.scene_color_copy),
                    },
                ],
            }));
        }
        if self.scorch_group.is_none()
            && let (Some(layout), Some(params), Some(map)) =
                (&self.scorch_layout, &self.params, &self.map)
        {
            self.scorch_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fire scorch"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: params.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&map.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(ctx.scene_depth_copy),
                    },
                ],
            }));
        }
        if let Ok(mut haze) = self.haze.lock() {
            *haze = SpriteDraw {
                pipeline: self.haze_pipeline.clone(),
                group: self.flame_group.clone(),
                count: self.count,
            };
        }
        if let Ok(mut flames) = self.flames.lock() {
            *flames = SpriteDraw {
                pipeline: self.flame_pipeline.clone(),
                group: self.flame_group.clone(),
                count: self.count,
            };
        }
    }

    fn draw(&self, phase: RenderPhase, pass: &mut wgpu::RenderPass<'_>, _ctx: &FrameContext) {
        if phase != RenderPhase::Transparent {
            return;
        }
        // The heat haze was drawn first in the transparent phase, by `HazeFeature`; the flame
        // sprites and embers are drawn after the smoke, by `FlamesFeature`.
        if self.map_valid
            && let (Some(p), Some(g)) = (&self.scorch_pipeline, &self.scorch_group)
        {
            pass.set_pipeline(p);
            pass.set_bind_group(1, g, &[]);
            pass.draw(0..3, 0..1);
        }
        // The flame volumes.
        self.volumes.draw(pass);
    }

    fn stats(&self) -> FeatureStats {
        self.stats
    }
}

/// Heat haze: the scene behind the flames' hot columns, bent. It replaces pixels with the bent
/// scene copy, which is taken before the transparent phase, so anything drawn in that phase
/// before it (water, clouds in front of the hills, rain, the fire's own scorch decal) would be
/// erased where the air shimmers. So it draws first, and those draw over it unbent.
pub struct HazeFeature {
    draw: Arc<Mutex<SpriteDraw>>,
}

impl RenderFeature for HazeFeature {
    fn name(&self) -> &str {
        "fire haze"
    }

    /// First in the transparent phase, even before the weather's wet and snowy ground (-1000),
    /// which also rewrites pixels from the scene copy: wet ground behind a fire stays wet
    /// rather than shimmering.
    fn order(&self) -> i32 {
        -1001
    }

    fn needs_scene_copy(&self) -> bool {
        true
    }

    fn draw(&self, phase: RenderPhase, pass: &mut wgpu::RenderPass<'_>, _ctx: &FrameContext) {
        if phase != RenderPhase::Transparent {
            return;
        }
        let Ok(haze) = self.draw.lock() else {
            return;
        };
        if let (Some(p), Some(g)) = (&haze.pipeline, &haze.group)
            && haze.count > 0
        {
            pass.set_pipeline(p);
            pass.set_bind_group(1, g, &[]);
            pass.draw(0..FLAME_VERTICES, 0..haze.count);
        }
    }
}

/// The flame sprites and embers, drawn after the smoke: each one dimmed by the smoke between it
/// and the camera ([`FlameInstance::hidden`]) and not by the smoke behind it, so a burning room
/// full of smoke shows the flames at its front instead of a uniform fog.
pub struct FlamesFeature {
    draw: Arc<Mutex<SpriteDraw>>,
}

impl RenderFeature for FlamesFeature {
    fn name(&self) -> &str {
        "fire flames"
    }

    /// After the smoke (50).
    fn order(&self) -> i32 {
        55
    }

    fn needs_scene_copy(&self) -> bool {
        true
    }

    fn draw(&self, phase: RenderPhase, pass: &mut wgpu::RenderPass<'_>, _ctx: &FrameContext) {
        if phase != RenderPhase::Transparent {
            return;
        }
        let Ok(flames) = self.draw.lock() else {
            return;
        };
        if let (Some(p), Some(g)) = (&flames.pipeline, &flames.group)
            && flames.count > 0
        {
            pass.set_pipeline(p);
            pass.set_bind_group(1, g, &[]);
            pass.draw(0..FLAME_VERTICES, 0..flames.count);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render::{compose_shader, validate_wgsl};

    #[test]
    fn shaders_validate() {
        for (name, src) in [("flames", FLAMES_SHADER), ("scorch", SCORCH_SHADER)] {
            validate_wgsl(name, &compose_shader(src, true)).unwrap();
        }
    }

    /// Smoke between the camera and a flame dims it; other obscurance sources (foliage,
    /// drawn and depth-tested anyway) don't.
    #[test]
    fn only_the_smoke_in_front_of_a_flame_veils_it() {
        struct Bank;
        impl engine_world::ObscuranceQuery for Bank {
            // A bank of smoke from z = 5 m on: a tenth of the light gets through it.
            fn transmittance(&self, from: DVec3, to: DVec3) -> f32 {
                if from.z.max(to.z) > 5.0 { 0.1 } else { 1.0 }
            }
            fn extinction(&self, _: DVec3) -> f32 {
                0.0
            }
        }
        struct Opaque;
        impl engine_world::ObscuranceQuery for Opaque {
            fn transmittance(&self, _: DVec3, _: DVec3) -> f32 {
                0.0
            }
            fn extinction(&self, _: DVec3) -> f32 {
                1.0
            }
        }
        let mut o = engine_world::Obscurance::default();
        o.set(SMOKE_SOURCE, Arc::new(Bank));
        o.set("foliage", Arc::new(Opaque));
        let flame = |z: f32| FlameInstance {
            pos_height: [0.0, 0.0, z, 1.0],
            shape: [0.3, 1.0, 0.0, 0.0],
            extra: [0.0; 4],
            hidden: [0.0; 4],
        };
        let origin = DVec3::new(100.0, 0.0, 0.0);
        let mut list = vec![flame(2.0), flame(8.0)];
        veil_in_smoke(&mut list, &o, DVec3::ZERO);
        assert_eq!(list[0].hidden[0], 0.0);
        assert!((list[1].hidden[0] - (1.0 - 0.1f32.powf(VEIL_POWER))).abs() < 1e-4);
        // Instances are camera-relative: the camera's world position doesn't matter.
        let mut moved = vec![flame(8.0)];
        veil_in_smoke(&mut moved, &o, origin);
        assert!(moved[0].hidden[0] > 0.5);
    }

    #[test]
    fn half_floats() {
        assert_eq!(f16(0.0), 0);
        assert_eq!(f16(1.0), 0x3c00);
        assert_eq!(f16(-2.0), 0xc000);
        assert_eq!(f16(0.5), 0x3800);
        assert_eq!(f16(65504.0), 0x7bff);
    }
}
