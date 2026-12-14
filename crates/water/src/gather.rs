//! Where a sump's skin gathers: against walls, hulls and piles, in dead ends and narrow
//! canals, and on the downwind side of whatever stands in the water.
//!
//! Floating stuff goes where the water is still and the wind drives it. Duckweed and scum
//! drift downwind at a few percent of the wind's speed until something stops them, so they
//! pile up against the downwind wall of a canal and pack into its corners and blind ends; in
//! a narrow channel between houses there is no fetch for waves to break the mats, and they
//! close over it bank to bank, with a lane down the middle where boats go. Open water stays
//! mostly clear: the wind keeps it stirred and the mats drift off it (Hillman 1961, the
//! ecology of duckweeds; Langmuir circulation sorts what is left into rows).
//!
//! [`GatherField`] holds that on a [`GATHER_N`]² grid round the place the camera looks at on
//! the nearest water body that has a skin (`WaterBody::scum`): which cells something solid
//! stands in at the waterline (any non-sensor [`Collider`], read from the scene, and the
//! ground where it comes within [`SLAB_BELOW`] of the surface), and for the water cells their
//! distance to it, how shut in they are (how far one can see over open water, 16 ways round)
//! and how close the next obstacle is downwind. The water shader reads it in `floating_at`:
//! mats grow toward walls and in shut-in water, thin out over open water, a drift line of scum
//! and rubbish packs against the downwind side. Bodies without a skin pay nothing.

use engine_core::math::{DVec2, DVec3, Quat, Vec2, Vec3};
use engine_core::prelude::*;
use engine_world::Ground;
use engine_world::physics::{Collider, ColliderShape};

use crate::body::{WaterBody, WaterExtent};
use crate::state::SharedWater;

/// Cells per side of the field.
pub const GATHER_N: usize = 192;
/// Something counts as standing in the water where it reaches from this far under the still
/// surface (m) ...
pub const SLAB_BELOW: f32 = 0.6;
/// ... to this far over it (m): a deck on piles over the water is not a wall, its piles are.
pub const SLAB_ABOVE: f32 = 0.05;
/// Distances to a wall are kept to this (m).
pub const DIST_MAX_M: f32 = 16.0;
/// How far one looks over the water for how shut in it is (m).
pub const ENCLOSE_M: f32 = 32.0;
/// How far downwind an obstacle still gathers what drifts toward it (m).
pub const PILE_M: f32 = 14.0;
/// Ways round the shut-in look goes.
const WAYS: usize = 16;
/// The camera's look on the water moving this share of the field's span builds it again.
const MOVE_SHARE: f64 = 1.0 / 6.0;
/// The wind turning this far builds it again, degrees.
const TURN_DEG: f32 = 20.0;
/// Colliders added, changed or taken away build it again, at most this often (s).
const SCENE_EVERY_S: f64 = 1.0;

/// Where a sump's skin gathers round the camera. See the module docs.
#[derive(Resource, Debug, Clone, Default)]
pub struct GatherField {
    /// The water body it covers.
    pub body: Option<Entity>,
    /// World x/z of the corner of cell (0, 0); cells run +x then +z.
    pub corner: DVec2,
    /// Cell size, meters.
    pub cell: f32,
    /// The still surface's height it was made for, world y.
    pub level: f64,
    /// The wind direction it was made for (unit, world x/z, toward where it blows).
    pub wind_dir: Vec2,
    /// [`GATHER_N`]² texels: distance to the nearest wall / [`DIST_MAX_M`], how shut in (0
    /// open .. 1 walled round), how near the next obstacle downwind (0 none .. 1 right there),
    /// solid (1) or water (0); each 0..255.
    pub texels: Vec<[u8; 4]>,
    /// Bumped on every rebuild (the renderer uploads it again).
    pub version: u64,
}

impl GatherField {
    /// The texel at world x/z (nearest cell), as 0..1; `None` outside the field.
    pub fn at(&self, x: f64, z: f64) -> Option<[f32; 4]> {
        if self.texels.len() != GATHER_N * GATHER_N || self.cell <= 0.0 {
            return None;
        }
        let f = (DVec2::new(x, z) - self.corner) / self.cell as f64;
        if f.x < 0.0 || f.y < 0.0 || f.x >= GATHER_N as f64 || f.y >= GATHER_N as f64 {
            return None;
        }
        let t = self.texels[f.y as usize * GATHER_N + f.x as usize];
        Some(t.map(|c| c as f32 / 255.0))
    }
}

/// One solid piece of a collider in world space, as the field sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Solid {
    /// A box: center, rotation, half extents.
    Box {
        center: DVec3,
        rot: Quat,
        half: Vec3,
    },
    /// Something round and upright (a pile, a post, a buoy): center, radius, half height.
    Round {
        center: DVec3,
        radius: f32,
        half_height: f32,
    },
    /// Anything else: its world bounds (filled whole where they are small).
    Bounds { min: DVec3, max: DVec3 },
}

impl Solid {
    /// World bounds.
    fn bounds(&self) -> (DVec3, DVec3) {
        match *self {
            Solid::Box { center, rot, half } => {
                let m = engine_core::math::Mat3::from_quat(rot);
                let e = m.x_axis.abs() * half.x + m.y_axis.abs() * half.y + m.z_axis.abs() * half.z;
                (center - e.as_dvec3(), center + e.as_dvec3())
            }
            Solid::Round {
                center,
                radius,
                half_height,
            } => {
                let e = DVec3::new(radius as f64, half_height as f64, radius as f64);
                (center - e, center + e)
            }
            Solid::Bounds { min, max } => (min, max),
        }
    }

    /// Whether it fills world x/z at the waterline `y` (a height inside its own reach).
    fn covers(&self, x: f64, y: f64, z: f64) -> bool {
        match *self {
            Solid::Box { center, rot, half } => {
                let l = rot.inverse() * (DVec3::new(x, y, z) - center).as_vec3();
                l.x.abs() <= half.x && l.y.abs() <= half.y + 1e-3 && l.z.abs() <= half.z
            }
            Solid::Round { center, radius, .. } => {
                DVec2::new(x - center.x, z - center.z).length_squared()
                    <= (radius as f64) * (radius as f64)
            }
            Solid::Bounds { .. } => true,
        }
    }
}

/// The solid pieces of `shape` placed by `at` (world), appended to `out`. Big triangle meshes,
/// hulls and height grids (terrain, whole buildings' shells) are left to the ground or
/// counted only where they are small.
pub fn solids_of(shape: &ColliderShape, at: &GlobalTransform, out: &mut Vec<Solid>) {
    let scale = at.scale().abs();
    let rot = at.rotation();
    let center = at.translation();
    match shape {
        ColliderShape::Cuboid { half_extents } => out.push(Solid::Box {
            center,
            rot,
            half: *half_extents * scale,
        }),
        ColliderShape::Sphere { radius } => out.push(Solid::Round {
            center,
            radius: radius * scale.max_element(),
            half_height: radius * scale.max_element(),
        }),
        ColliderShape::Capsule {
            radius,
            half_height,
        }
        | ColliderShape::Cylinder {
            radius,
            half_height,
        } => {
            // Upright, as piles and posts stand; a lying one is a box round it.
            let up = rot * Vec3::Y;
            let r = radius * scale.x.max(scale.z);
            let h = half_height * scale.y;
            if up.y.abs() > 0.9 {
                out.push(Solid::Round {
                    center,
                    radius: r,
                    half_height: h + if matches!(shape, ColliderShape::Capsule { .. }) {
                        r
                    } else {
                        0.0
                    },
                });
            } else {
                out.push(Solid::Box {
                    center,
                    rot,
                    half: Vec3::new(r, h + r, r),
                });
            }
        }
        ColliderShape::ConvexHull { points } => {
            if let Some(b) = point_bounds(points.iter().map(|p| at.transform_point(p.as_dvec3()))) {
                out.push(b);
            }
        }
        ColliderShape::TriMesh { vertices, .. } => {
            if let Some(b) = point_bounds(vertices.iter().map(|p| at.transform_point(p.as_dvec3())))
            {
                out.push(b);
            }
        }
        ColliderShape::Heightfield { .. } => {}
        ColliderShape::Compound(parts) => {
            for (offset, r, s) in parts {
                let child = at.mul_transform(&Transform {
                    translation: offset.as_dvec3(),
                    rotation: *r,
                    scale: Vec3::ONE,
                });
                solids_of(s, &child, out);
            }
        }
    }
}

/// A hull's or mesh's bounds, when small enough to stand for it: over [`BIG_BOUNDS_M`]
/// across both ways it is a shell or a landscape, not a post.
fn point_bounds(points: impl Iterator<Item = DVec3>) -> Option<Solid> {
    let (mut min, mut max) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
    for p in points {
        min = min.min(p);
        max = max.max(p);
    }
    let size = max - min;
    (min.x <= max.x && (size.x < BIG_BOUNDS_M || size.z < BIG_BOUNDS_M))
        .then_some(Solid::Bounds { min, max })
}

/// A piece wider than this both ways (m) lies under everything: a floor, a ground plane.
const SLAB_M: f64 = 150.0;

/// See [`point_bounds`], meters.
const BIG_BOUNDS_M: f64 = 6.0;

/// Which cells of the grid at `corner`, `cell` m, something solid stands in at the waterline
/// `level`: the `solids`, and the ground where it comes up within [`SLAB_BELOW`] of the
/// surface.
pub fn solid_mask(
    solids: &[Solid],
    ground: Option<&(dyn Fn(f64, f64) -> Option<f64> + Sync)>,
    corner: DVec2,
    cell: f32,
    level: f64,
) -> Vec<bool> {
    let n = GATHER_N;
    let mut mask = vec![false; n * n];
    let (lo, hi) = (level - SLAB_BELOW as f64, level + SLAB_ABOVE as f64);
    let c = cell as f64;
    for s in solids {
        let (min, max) = s.bounds();
        if max.y < lo || min.y > hi {
            continue;
        }
        // The height to test it at: the waterline, or as near it as it reaches.
        let y = level.clamp(min.y, max.y);
        let i0 = (((min.x - corner.x) / c).floor() as i64).max(0);
        let i1 = (((max.x - corner.x) / c).floor() as i64).min(n as i64 - 1);
        let j0 = (((min.z - corner.y) / c).floor() as i64).max(0);
        let j1 = (((max.z - corner.y) / c).floor() as i64).min(n as i64 - 1);
        if i0 > i1 || j0 > j1 {
            continue;
        }
        // A piece thinner than a cell still marks the cell it stands in.
        let thin = (max.x - min.x) < c || (max.z - min.z) < c;
        for j in j0..=j1 {
            for i in i0..=i1 {
                let x = corner.x + (i as f64 + 0.5) * c;
                let z = corner.y + (j as f64 + 0.5) * c;
                let hit = s.covers(x, y, z)
                    || (thin && {
                        let mid = (min + max) * 0.5;
                        ((mid.x - corner.x) / c).floor() as i64 == i
                            && ((mid.z - corner.y) / c).floor() as i64 == j
                    });
                if hit {
                    mask[j as usize * n + i as usize] = true;
                }
            }
        }
    }
    if let Some(height) = ground {
        engine_core::tasks::init_task_pools();
        engine_core::tasks::par_chunks_mut(&mut mask, n * 8, |k, chunk| {
            for (o, m) in chunk.iter_mut().enumerate() {
                if *m {
                    continue;
                }
                let idx = k * n * 8 + o;
                let (i, j) = (idx % n, idx / n);
                let x = corner.x + (i as f64 + 0.5) * c;
                let z = corner.y + (j as f64 + 0.5) * c;
                *m = height(x, z).is_some_and(|h| h > lo);
            }
        });
    }
    mask
}

/// The field's texels from the solid cells (see [`GatherField::texels`]).
pub fn texels(mask: &[bool], cell: f32, wind_dir: Vec2) -> Vec<[u8; 4]> {
    let n = GATHER_N;
    // Distance to the nearest solid cell's center (two-pass chamfer, 1 and √2 a step), less
    // half a cell: about the distance to its edge.
    let big = f32::MAX / 4.0;
    let mut d: Vec<f32> = mask.iter().map(|&m| if m { 0.0 } else { big }).collect();
    let s2 = std::f32::consts::SQRT_2;
    for j in 0..n {
        for i in 0..n {
            let k = j * n + i;
            let mut v = d[k];
            if i > 0 {
                v = v.min(d[k - 1] + 1.0);
            }
            if j > 0 {
                v = v.min(d[k - n] + 1.0);
                if i > 0 {
                    v = v.min(d[k - n - 1] + s2);
                }
                if i + 1 < n {
                    v = v.min(d[k - n + 1] + s2);
                }
            }
            d[k] = v;
        }
    }
    for j in (0..n).rev() {
        for i in (0..n).rev() {
            let k = j * n + i;
            let mut v = d[k];
            if i + 1 < n {
                v = v.min(d[k + 1] + 1.0);
            }
            if j + 1 < n {
                v = v.min(d[k + n] + 1.0);
                if i + 1 < n {
                    v = v.min(d[k + n + 1] + s2);
                }
                if i > 0 {
                    v = v.min(d[k + n - 1] + s2);
                }
            }
            d[k] = v;
        }
    }
    let ways: Vec<Vec2> = (0..WAYS)
        .map(|w| Vec2::from_angle(w as f32 / WAYS as f32 * std::f32::consts::TAU))
        .collect();
    let wind = wind_dir.try_normalize().unwrap_or(Vec2::X);
    let downwind: Vec<Vec2> = [-0.4f32, 0.0, 0.4]
        .iter()
        .map(|a| Vec2::from_angle(*a).rotate(wind))
        .collect();
    let solid_at = |x: f32, z: f32| -> Option<bool> {
        if x < 0.0 || z < 0.0 || x >= n as f32 || z >= n as f32 {
            return None;
        }
        Some(mask[z as usize * n + x as usize])
    };
    // How far over open water along `dir` from cell center (x, z), cells, up to `max`; off the
    // field counts as open.
    let open_along = |x: f32, z: f32, dir: Vec2, max: f32| -> f32 {
        let mut s = 1.0;
        while s <= max {
            match solid_at(x + dir.x * s, z + dir.y * s) {
                Some(true) => return s - 0.5,
                Some(false) => s += 1.0,
                None => return max,
            }
        }
        max
    };
    let (look, pile) = (ENCLOSE_M / cell, PILE_M / cell);
    let mut out = vec![[0u8; 4]; n * n];
    engine_core::tasks::init_task_pools();
    engine_core::tasks::par_chunks_mut(&mut out, n * 4, |k, chunk| {
        for (o, t) in chunk.iter_mut().enumerate() {
            let idx = k * n * 4 + o;
            if mask[idx] {
                *t = [0, 255, 255, 255];
                continue;
            }
            let (x, z) = ((idx % n) as f32 + 0.5, (idx / n) as f32 + 0.5);
            let dist = ((d[idx] - 0.5).max(0.0) * cell / DIST_MAX_M).min(1.0);
            let seen: f32 = ways.iter().map(|w| open_along(x, z, *w, look)).sum::<f32>();
            let shut = 1.0 - seen / (WAYS as f32 * look);
            let near: f32 = downwind
                .iter()
                .map(|w| 1.0 - open_along(x, z, *w, pile) / pile)
                .sum::<f32>()
                / downwind.len() as f32;
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            *t = [q(dist), q(shut), q(near), 0];
        }
    });
    out
}

/// The cell size for a camera `height` m over the water: fine from a deck, coarse from the
/// air, so the field covers what is seen.
pub fn cell_for(height: f64) -> f32 {
    if height < 25.0 {
        0.8
    } else if height < 90.0 {
        1.25
    } else {
        2.0
    }
}

/// Where the field goes for a camera at `eye` looking along `forward` over water at `level`:
/// round the place it looks at on the water (no farther than the field reaches), snapped to
/// four cells so a rebuild doesn't slide the texels under the eye. Returns the corner.
pub fn place(eye: DVec3, forward: Vec3, level: f64, cell: f32) -> DVec2 {
    let span = cell as f64 * GATHER_N as f64;
    let h = eye.y - level;
    let flat = DVec2::new(forward.x as f64, forward.z as f64).normalize_or(DVec2::X);
    let reach = if h > 0.5 && forward.y < -0.05 {
        (h / -forward.y as f64).min(span * 0.45) * (1.0 - (forward.y as f64).powi(2)).sqrt()
    } else {
        span * 0.2
    };
    let look = DVec2::new(eye.x, eye.z) + flat * reach.min(span * 0.35);
    let snap = cell as f64 * 4.0;
    ((look - span * 0.5) / snap).round() * snap
}

/// Build the field over the body at `level` from the scene's `solids` and the `ground`.
pub fn build(
    solids: &[Solid],
    ground: Option<&(dyn Fn(f64, f64) -> Option<f64> + Sync)>,
    corner: DVec2,
    cell: f32,
    level: f64,
    wind_dir: Vec2,
) -> GatherField {
    let mask = solid_mask(solids, ground, corner, cell, level);
    GatherField {
        body: None,
        corner,
        cell,
        level,
        wind_dir,
        texels: texels(&mask, cell, wind_dir),
        version: 0,
    }
}

/// `ENGINE_WATER_PLAIN_SUMP=1`: no field, the skin lies as it did before it gathered (for
/// before pictures from the same build).
fn plain_sump() -> bool {
    static PLAIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PLAIN.get_or_init(|| std::env::var("ENGINE_WATER_PLAIN_SUMP").is_ok_and(|v| v == "1"))
}

/// What [`gather_system`] keeps between frames.
#[derive(Default)]
pub struct GatherBuilds {
    running: Option<std::sync::mpsc::Receiver<GatherField>>,
    /// The scene changed since the last build started.
    dirty: bool,
    /// When the last build started (s since the app started).
    last: f64,
    /// Which body the running build is for.
    for_body: Option<Entity>,
}

type ChangedColliders<'w, 's> =
    Query<'w, 's, (), (With<Collider>, Or<(Added<Collider>, Changed<Collider>)>)>;

/// The same field over the whole of a town from the air: [`GATHER_N`]² cells of this size
/// (m), round the camera's look as the near [`GatherField`] is. The water shader reads it where
/// the near one doesn't reach, so the far wards' canals choke with weed and froth lines their
/// walls as the near ones' do, not a noise-placed skin (from high over a town the near field
/// covers its nearer half).
pub const FAR_CELL_M: f32 = 4.0;
/// Over the water from this high (m) up the far field is built (below it the near field
/// covers about what is seen).
pub const FAR_FROM_M: f64 = 25.0;

/// The far field (see [`FAR_CELL_M`]): a [`GatherField`] with coarse cells.
#[derive(Resource, Debug, Clone, Default)]
pub struct GatherFar(pub GatherField);

/// Keep the fields round the camera's look over the nearest skinned water body up to date with
/// the camera, the wind and the scene's colliders: the near [`GatherField`], and from high up
/// the far [`GatherFar`]. Built on the async pool; the old field stays up until the new one is
/// in.
#[allow(clippy::too_many_arguments)]
pub fn gather_system(
    shared: Option<Res<SharedWater>>,
    ground: Option<Res<Ground>>,
    cameras: Query<(&engine_render::Camera, &GlobalTransform), Without<engine_render::ExtraView>>,
    bodies: Query<(Entity, &WaterBody, &GlobalTransform)>,
    colliders: Query<(&Collider, &GlobalTransform)>,
    changed: ChangedColliders,
    mut removed: RemovedComponents<Collider>,
    mut field: ResMut<GatherField>,
    mut far: ResMut<GatherFar>,
    mut builds: Local<GatherBuilds>,
    mut far_builds: Local<GatherBuilds>,
) {
    let now = std::time::Instant::now();
    let now_s = {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        now.duration_since(*START.get_or_init(|| now)).as_secs_f64()
    };
    if !changed.is_empty() || removed.read().next().is_some() {
        builds.dirty = true;
        far_builds.dirty = true;
    }
    let near_busy = take_built(&mut field, &mut builds);
    let far_busy = take_built(&mut far.0, &mut far_builds);
    let Some((eye, forward)) = cameras
        .iter()
        .filter(|(c, _)| c.active)
        .max_by_key(|(c, _)| c.order)
        .map(|(_, g)| (g.translation(), g.forward()))
    else {
        return;
    };
    // The nearest body with a skin.
    let nearest = bodies
        .iter()
        .filter(|(_, b, _)| b.visible && b.scum.any() && !plain_sump())
        .map(|(e, b, g)| {
            let c = g.translation();
            let r = match b.extent {
                WaterExtent::Infinite => f64::INFINITY,
                ext => ext.bounding_radius() as f64,
            };
            let d = (DVec2::new(eye.x - c.x, eye.z - c.z).length() - r).max(0.0);
            (d, e, c.y, matches!(b.bed, crate::body::WaterBed::Ground))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((_, body, level, on_ground)) = nearest else {
        for f in [&mut *field, &mut far.0] {
            if f.body.is_some() {
                *f = GatherField {
                    version: f.version + 1,
                    ..Default::default()
                };
            }
        }
        return;
    };
    let wind_dir = shared
        .as_ref()
        .and_then(|s| {
            let state = s.0.read();
            state
                .bodies
                .iter()
                .find(|b| b.entity == body)
                .and_then(|b| Vec2::new(b.wind.x, b.wind.z).try_normalize())
        })
        .unwrap_or(Vec2::X);
    // The ground is the bed only of a body that says so: under a flat or depth-mapped bed it
    // may lie anywhere (the editor's ground plane at the water's level).
    let ground = ground.filter(|_| on_ground).map(|g| g.clone());
    let want = Want {
        body,
        level,
        wind_dir,
        now_s,
    };
    if !near_busy {
        let cell = cell_for(eye.y - level);
        let corner = place(eye, forward, level, cell);
        keep(
            &field,
            &mut builds,
            &want,
            cell,
            corner,
            &colliders,
            &ground,
        );
    }
    if far_busy {
        return;
    }
    if eye.y - level < FAR_FROM_M || no_far() {
        // Low down it would only cost: drop it (the shader then reads the near one alone).
        if far.0.body.is_some() {
            far.0 = GatherField {
                version: far.0.version + 1,
                ..Default::default()
            };
        }
        return;
    }
    let corner = place(eye, forward, level, FAR_CELL_M);
    keep(
        &far.0,
        &mut far_builds,
        &want,
        FAR_CELL_M,
        corner,
        &colliders,
        &ground,
    );
}

/// `ENGINE_WATER_NO_FAR_GATHER=1`: no far field (the near one alone, as before it).
fn no_far() -> bool {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OFF.get_or_init(|| std::env::var("ENGINE_WATER_NO_FAR_GATHER").is_ok_and(|v| v == "1"))
}

/// What a field is wanted for this frame.
struct Want {
    body: Entity,
    level: f64,
    wind_dir: Vec2,
    now_s: f64,
}

/// Put a finished build in `field`. Whether one is still running.
fn take_built(field: &mut GatherField, builds: &mut GatherBuilds) -> bool {
    let Some(rx) = &builds.running else {
        return false;
    };
    use std::sync::mpsc::TryRecvError;
    match rx.try_recv() {
        Ok(mut built) => {
            built.body = builds.for_body;
            built.version = field.version + 1;
            *field = built;
            builds.running = None;
            false
        }
        Err(TryRecvError::Disconnected) => {
            builds.running = None;
            false
        }
        Err(TryRecvError::Empty) => true,
    }
}

/// Start building `field` again at `cell` and `corner` if it no longer fits what is wanted
/// (or the scene changed under it). Without a task pool it is built here and now, into
/// `builds` (taken next frame).
fn keep(
    field: &GatherField,
    builds: &mut GatherBuilds,
    want: &Want,
    cell: f32,
    corner: DVec2,
    colliders: &Query<(&Collider, &GlobalTransform)>,
    ground: &Option<Ground>,
) {
    let Want {
        body,
        level,
        wind_dir,
        now_s,
    } = *want;
    let span = cell as f64 * GATHER_N as f64;
    let fits = field.body == Some(body)
        && field.cell == cell
        && (field.level - level).abs() < 0.05
        && (field.corner - corner).length() < span * MOVE_SHARE
        && field.wind_dir.dot(wind_dir) > TURN_DEG.to_radians().cos();
    let stale = builds.dirty && now_s - builds.last > SCENE_EVERY_S;
    if fits && !stale {
        return;
    }
    // The pieces in reach, read here (the scene is the main thread's), built off it.
    let (lo, hi) = (corner, corner + DVec2::splat(span));
    let mut solids = Vec::new();
    let mut parts = Vec::new();
    for (c, g) in colliders {
        if c.sensor {
            continue;
        }
        parts.clear();
        solids_of(&c.shape, g, &mut parts);
        solids.extend(parts.iter().copied().filter(|s| {
            let (a, b) = s.bounds();
            // (A slab under the whole place, a floor or a ground plane, is no wall.)
            let slab = b.x - a.x > SLAB_M && b.z - a.z > SLAB_M;
            !slab && b.x >= lo.x && a.x <= hi.x && b.z >= lo.y && a.z <= hi.y
        }));
    }
    let ground = ground.clone();
    let pieces = solids.len();
    builds.dirty = false;
    builds.last = now_s;
    builds.for_body = Some(body);
    let job = move || {
        let probe = level + 50.0;
        let height = ground.as_ref().map(|g| {
            let g = g.clone();
            move |x: f64, z: f64| g.height(DVec3::new(x, probe, z))
        });
        let height_ref: Option<&(dyn Fn(f64, f64) -> Option<f64> + Sync)> = height
            .as_ref()
            .map(|h| h as &(dyn Fn(f64, f64) -> Option<f64> + Sync));
        let built = build(&solids, height_ref, corner, cell, level, wind_dir);
        let walled = built.texels.iter().filter(|t| t[3] > 127).count();
        tracing::info!(
            "water gather: {pieces} pieces, {:.1}% of {:.0} m walled",
            100.0 * walled as f64 / built.texels.len().max(1) as f64,
            cell as f64 * GATHER_N as f64
        );
        built
    };
    let (tx, rx) = std::sync::mpsc::channel();
    match engine_core::tasks::AsyncComputeTaskPool::try_get() {
        Some(pool) => {
            pool.spawn(async move {
                let _ = tx.send(job());
            })
            .detach();
        }
        None => {
            let _ = tx.send(job());
        }
    }
    builds.running = Some(rx);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A canal 12 m wide along x between two blocks of rafts, shut at x = 40 by a cross wall;
    /// open water south of the lower block.
    fn canal() -> Vec<Solid> {
        let block = |cx: f64, cz: f64, hx: f32, hz: f32| Solid::Box {
            center: DVec3::new(cx, 0.2, cz),
            rot: Quat::IDENTITY,
            half: Vec3::new(hx, 0.4, hz),
        };
        vec![
            block(0.0, 12.0, 40.0, 6.0),
            block(0.0, -12.0, 40.0, 6.0),
            block(43.0, 0.0, 3.0, 18.0),
            // A deck on piles: over the water, it is no wall ...
            Solid::Box {
                center: DVec3::new(-20.0, 1.2, 0.0),
                rot: Quat::IDENTITY,
                half: Vec3::new(1.0, 0.1, 6.0),
            },
            // ... its pile is.
            Solid::Round {
                center: DVec3::new(-20.0, 0.0, 0.0),
                radius: 0.15,
                half_height: 1.2,
            },
        ]
    }

    fn field(wind: Vec2) -> GatherField {
        let corner = DVec2::splat(-0.5 * GATHER_N as f64);
        build(&canal(), None, corner, 1.0, 0.0, wind)
    }

    #[test]
    fn walls_stand_and_decks_over_the_water_do_not() {
        let f = field(Vec2::X);
        assert_eq!(f.at(0.0, 12.0).unwrap()[3], 1.0, "raft block");
        assert_eq!(f.at(-20.0, 0.0).unwrap()[3], 1.0, "pile");
        assert_eq!(f.at(-20.0, 4.0).unwrap()[3], 0.0, "under the deck");
        assert_eq!(f.at(0.0, 0.0).unwrap()[3], 0.0, "canal");
        assert!(f.at(500.0, 0.0).is_none());
    }

    #[test]
    fn a_canal_is_shut_in_and_open_water_is_not() {
        let f = field(Vec2::X);
        let canal = f.at(10.0, 0.0).unwrap();
        let open = f.at(0.0, -60.0).unwrap();
        let blind = f.at(38.0, 0.0).unwrap();
        assert!(canal[1] > 0.45, "canal {canal:?}");
        assert!(open[1] < 0.15, "open {open:?}");
        assert!(blind[1] > canal[1], "blind end {blind:?} vs {canal:?}");
        // Near the wall, far from it.
        assert!(f.at(10.0, 5.0).unwrap()[0] < f.at(10.0, 0.0).unwrap()[0]);
        let d = f.at(10.0, 0.0).unwrap()[0] * DIST_MAX_M;
        assert!((d - 5.5).abs() < 1.0, "canal middle {d} m from the walls");
    }

    #[test]
    fn what_drifts_piles_against_the_downwind_wall() {
        // Wind toward +x: the blind end at x = 40 is downwind.
        let f = field(Vec2::X);
        assert!(f.at(38.0, 0.0).unwrap()[2] > 0.7);
        assert!(f.at(10.0, 0.0).unwrap()[2] < 0.2);
        // Wind toward -x: that end is upwind now.
        let f = field(Vec2::NEG_X);
        assert!(f.at(38.0, 0.0).unwrap()[2] < 0.2);
    }

    #[test]
    fn the_field_goes_where_the_camera_looks() {
        // From a deck, looking along the water: a little ahead.
        let c = place(DVec3::new(0.0, 2.0, 0.0), Vec3::X, 0.0, 0.8);
        let mid = c + 0.8 * GATHER_N as f64 * 0.5;
        assert!(mid.x > 10.0 && mid.x < 60.0 && mid.y.abs() < 4.0, "{mid}");
        // From the air, looking down at 45°: round the place it looks at.
        let f = Vec3::new(1.0, -1.0, 0.0).normalize();
        let c = place(DVec3::new(0.0, 150.0, 0.0), f, 0.0, 2.0);
        let mid = c + 2.0 * GATHER_N as f64 * 0.5;
        assert!(mid.x > 110.0 && mid.x < 160.0, "{mid}");
    }

    #[test]
    fn a_compound_counts_its_parts() {
        let shape = ColliderShape::Compound(vec![
            (
                Vec3::new(5.0, 0.0, 0.0),
                Quat::IDENTITY,
                ColliderShape::Cuboid {
                    half_extents: Vec3::ONE,
                },
            ),
            (
                Vec3::ZERO,
                Quat::IDENTITY,
                ColliderShape::Cylinder {
                    radius: 0.2,
                    half_height: 2.0,
                },
            ),
        ]);
        let mut out = Vec::new();
        let at = GlobalTransform::from(Transform::from_translation(DVec3::new(10.0, 0.0, 0.0)));
        solids_of(&shape, &at, &mut out);
        assert_eq!(out.len(), 2);
        assert!(matches!(out[0], Solid::Box { center, .. } if (center.x - 15.0).abs() < 1e-6));
        assert!(matches!(out[1], Solid::Round { .. }));
    }
}
