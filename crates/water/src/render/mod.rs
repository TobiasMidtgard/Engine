//! The water renderer: lakes and oceans on a camera-centered polar grid, flowing regions,
//! puddles and the underwater view. The light model is in `water.wgsl`.
//!
//! Lakes and oceans are drawn on one grid of rings around the camera whose spacing grows with
//! distance (fine near the camera, coarse at the horizon), so the cost is the same for a pond
//! and an ocean. The vertex shader displaces it with the body's Gerstner waves and the
//! interactive ripples; the fragment shader recomputes the waves per pixel down to what the
//! pixel can show. Everything draws in the transparent phase from the scene copies (refraction
//! and screen-space reflections).

use std::f64::consts::TAU;

use bytemuck::{Pod, Zeroable};
use engine_core::math::{DVec2, DVec3};
use engine_core::prelude::*;
use engine_render::features::{
    FeatureStats, FrameContext, GpuShared, PrepareOut, RenderFeature, RenderPhase,
};
use engine_render::texture::f32_to_f16;
use engine_render::{RenderSettings, ViewData};
use engine_world::{Ground, SurfaceLayers, WeatherState};

use crate::body::{RainShower, WaterBed, WaterExtent, WaterOptics};
use crate::ripples::TILE;
use crate::state::{BodyState, SharedWater, WaterState};
use crate::waves::MAX_WAVES;

mod detail;
mod ray;
mod spray;
mod surface;
mod swash;
mod waterline;

/// The water shader, composed after the renderer's `lib_types` and `lib_frame` with a
/// `ray_reflection` in front of it (`with_reflection_ray`):
/// `engine_render::ray_scene::WATER_REFLECTION_STUB` (finds nothing, no binding), or
/// `engine_render::ray_scene::water_reflection_lib(device_type)` for the bodies' traced pipeline,
/// with the ray scene's group at 3.
pub const SHADER: &str = include_str!("water.wgsl");

/// Bodies drawn at once (the nearest ones).
pub const MAX_BODIES: usize = 16;
const MAX_SHOWERS: usize = 4;
/// Most plunge pools boiling under falls and creek steps (nearest first).
const MAX_PLUNGES: usize = 16;
/// Most stream mouths a flood's plume spreads from.
const MAX_MOUTHS: usize = 4;
use crate::outfall::MAX_OUTFALLS;
/// Kinds of waste a drain lets out (`crate::outfall::Waste::ALL`).
const WASTES: usize = crate::outfall::Waste::ALL.len();
/// A stream bringing this much in (m³/s) spreads a plume of the full radius.
const MOUTH_FULL_M3_S: f32 = 1.0;
/// Plunge pools further than this from the camera don't boil, meters.
const PLUNGE_REACH: f64 = 400.0;
/// Grid points around each ring: a point every 0.7° (25 pixels of a picture 2560 wide), so
/// a ridge or a steep front of swash a few meters from the eye is held by points 10 cm apart,
/// not 20 (twice as many as before 2026-12-02, when such a ridge showed saw teeth).
const SEGMENTS: u32 = 512;
/// The rings are drawn in sectors of this many segments, and only the sectors a view can see
/// ([`sector_bands`]): a view along the water sees a third of the circle, so it shades no
/// more points than the whole circle of half as many did.
const SECTOR_SEGMENTS: u32 = 16;
const SECTORS: u32 = SEGMENTS / SECTOR_SEGMENTS;
/// The rings stand as far apart as the points round them (square cells) until that is this
/// far, m: about 60 m out. Beyond, they spread twice as fast, as they did with half the
/// points round, so the far water takes no more rings than it did.
const FINE_SPACING_M: f64 = 0.75;
/// Most rings a body can use (30 km and more from the finest inner spacing).
const MAX_RINGS: u32 = 600;
/// The fine tiles laid over a curling wave (`vs_fine` in water.wgsl): a tile's width, m, and
/// its steps a side. They are drawn where the swash's cells are no wider than
/// [`FINE_MOST_CELL_M`] (a coarser swash has no wave worth the mesh).
const FINE_TILE_M: f32 = 1.0;
const FINE_N: u32 = 20;
const FINE_MOST_CELL_M: f32 = 0.13;
/// Puddle window, cells per side (of the ground-surface grid).
const PUDDLE_N: u32 = 128;
/// How far an ocean is drawn, meters.
const OCEAN_REACH: f64 = 30_000.0;
/// Segments down each falling curtain. Water falls free where its surface drops more than a
/// cell's width in one cell (steeper than 45°, [`crate::flow::FlowSim::fall_drop`]); the flow
/// surface hides triangles as steep as that (`fs_flow`).
const FALL_SEGMENTS: usize = crate::flow::FALL_POINTS;
/// `FallVertex::uv_speed.w` on a curtain where it slides down rock (0 where it falls free, 1
/// on a spray cloud): `fs_falls` reads anything under a half as how much it touches rock.
const ROCK_KIND: f32 = 0.45;
/// Most lips drawn (nearest first).
const MAX_LIPS: usize = 1024;
/// Lips further than this from the camera aren't drawn, meters.
const FALLS_REACH: f64 = 1500.0;
/// The falls' strips are built again once the camera is this far from where they were built
/// (which lips are near enough to draw changes, and the strips are relative to it in f32).
const FALLS_REANCHOR_M: f64 = 64.0;

/// One vertex of a falling curtain (see `vs_falls`).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FallVertex {
    /// Camera-relative position, and the water over the lip per meter of it (m²/s).
    rel_q: [f32; 4],
    /// Outward normal, and how far down the fall (0 lip, 1 foot).
    normal_frac: [f32; 4],
    /// Horizontal direction across the curtain, and which edge of this strip (-1, 1).
    across_side: [f32; 4],
    /// Meters across (continuous between neighboring strips), seconds since the water left
    /// the lip, speed it left at (m/s), and 0 (a curtain; 1 is a spray cloud, see
    /// [`mist_puff`]; 2 a splash clump, [`splash_crown`]).
    uv_speed: [f32; 4],
    /// On a curtain, its spray and wet rock: 1 on a strip's side where the fall ends (no
    /// neighboring lip carries the sheet on: its edge frays there), 0 inside it; the jet's
    /// break-up length (m, [`Lip::break_up`](crate::flow::Lip::break_up)); how far the water
    /// has fallen here (m); and the lip's turbulence. On mist and splashes, the pool's height.
    edge: [f32; 4],
}

/// One stretch of a falling jet between two points of its path, where the aerated body's
/// clumps of white water ride down (see `vs_fall_body`): each instance draws up to
/// [`BODY_PER_SEG`] camera-facing clumps, placed by a seed and the time alone, so nothing is
/// simulated or uploaded per frame. Positions are relative to where the falls were built
/// (`Gpu::fall_origin`), as the strips.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FallSeg {
    /// Its top: position, and seconds since the water left the lip.
    p0: [f32; 4],
    /// Its bottom: the same.
    p1: [f32; 4],
    /// Velocity at the top (m/s), and the water over the lip per meter of it (m²/s).
    v0: [f32; 4],
    /// Velocity at the bottom, and the jet's break-up length (m).
    v1: [f32; 4],
    /// Horizontal direction across the jet, and the lip's turbulence.
    across: [f32; 4],
    /// Half the sheet's width at the top and bottom (m), and how far the aerated water
    /// reaches out from the middle of the sheet there (its core plus the jet's spread, m).
    shape: [f32; 4],
    /// How far the water has fallen at the top and bottom (m), how many clumps ride this
    /// stretch, and how much bigger each is drawn (a stretch with more than [`BODY_PER_SEG`]
    /// draws that many, larger).
    misc: [f32; 4],
    /// Height of the foot (where the jet lands, relative as `p0`), a seed, 1 on rock (+2 / +4
    /// where the fall ends to the -across / +across side), and the share of its clumps kept
    /// for its distance when built (`thin_body`).
    foot: [f32; 4],
}

/// A point down a jet as `fall_strip` builds it: position (relative), velocity, seconds
/// since the lip, half the sheet's width, reach of the aerated water, drop, on rock.
type JetPoint = (Vec3, Vec3, f32, f32, f32, f32, bool);

/// Most clumps of white water drawn down one stretch of one lip's jet (`FallSeg`).
const BODY_PER_SEG: u32 = 64;
/// Clumps per square meter of falling sheet, once broken up (see `fall_strip`).
const BODY_DENSITY: f32 = 40.0;
/// Clumps are drawn in full out to this distance, meters; further out fewer, larger ones
/// with the same cover (`BODY_LOD_M` in water.wgsl).
const BODY_LOD_M: f32 = 45.0;
/// Jets further than this from the camera have no aerated body (their curtains alone read
/// as white water from there), meters.
const BODY_REACH_M: f32 = 600.0;
/// Stretches carrying at most this many clumps once thinned for distance go in a second,
/// cheaper draw (`Gpu::body_split`).
const BODY_FEW: u32 = 16;

/// `FallVertex::uv_speed.w` on the aerated spray round a falling curtain (see `fall_shell`).
const SHELL_KIND: f32 = -1.0;
/// `FallVertex::uv_speed.w` on the wet rock under a sheet sliding down it (see `fall_wet`).
const WET_KIND: f32 = -2.0;
/// How far back from its brink a curtain starts, meters: the water rolling over the edge
/// (glassy, bending down), so a fall doesn't begin at a ruled line.
const APPROACH_M: f32 = 0.35;

/// How far the free-falling jet over `lip` has spread to each side of its core after falling
/// `drop` meters: the turbulent spreading of a rectangular jet, ξ = 2φ √h₀ (√H − √h₀) with
/// φ = 1.07 Tu (the lip's turbulence), h₀ the brink's velocity head and H = h₀ + drop
/// (Castillo, Carrillo & Sordo-Ward 2015); plus, once it has broken up (past its break-up
/// length, [`Lip::break_up`](crate::flow::Lip::break_up)), the spray thrown off its clumps.
fn jet_spread(lip: &crate::flow::Lip, drop: f32) -> f32 {
    let h0 = lip.speed * lip.speed / (2.0 * 9.81);
    let phi = 1.07 * lip.turbulence;
    let turbulent = 2.0 * phi * h0.sqrt() * ((h0 + drop.max(0.0)).sqrt() - h0.sqrt());
    let spread = turbulent + 0.12 * (drop - 0.5 * lip.break_up()).max(0.0);
    spread.min(spray_reach(lip))
}

/// Half the width of the sheet over `lip` a share `frac` of the way down its path (0 at the
/// brink, 1 at its foot), after `spread` of fanning out over rock (0.06 a point it slides down,
/// see `fall_strip`): it spreads and frays as it falls, so neighboring lips' sheets overlap.
/// The drawn curtain's core and its stand-in in the ray scene (`ray::curtain`) share it.
fn sheet_half(lip: &crate::flow::Lip, frac: f32, spread: f32) -> f32 {
    lip.width * (0.66 + 0.3 * frac + spread.min(0.35))
}

/// How far to each side of its core the spray round the jet over `lip` stays dense enough to
/// see, meters: it grows with the root of the flow (the drops thrown off a jet spread at the
/// same angle whatever its size, but a thread of a few litres a second throws off too few to
/// veil anything past half a meter: a storm's threads down a cliff read as thin white lines,
/// not cones of haze). A creek's pour or a river's falls never reach it.
fn spray_reach(lip: &crate::flow::Lip) -> f32 {
    3.0 * (lip.q * lip.width).max(0.0).sqrt()
}

/// The curtain of water over `lip` as triangles down its `path` (see
/// [`FlowSim::fall_path`](crate::flow::FlowSim::fall_path)), relative to the camera via `rel`.
/// It starts a little upstream, rolling over the brink. Where it slides down rock it lies on
/// it, spreading wider, over a band of rock it wets darker (into `wet`, drawn first). Falling
/// free it is a volume: the glassy core, and in front of and behind it the aerated water and
/// spray that it spreads into as it falls ([`jet_spread`]), so it has depth from every side.
/// `sides`: whether neighboring lips carry the sheet on past each end (see
/// [`Falls::sides`](crate::flow::Falls::sides)); where none does, its edge frays.
/// `waste`: what the water carries ([`Falls::waste`](crate::flow::Falls::waste)), passed
/// in the across direction's y (always level, so free; `vs_falls` takes it out).
#[allow(clippy::too_many_arguments)]
fn fall_strip(
    lip: &crate::flow::Lip,
    path: &[crate::flow::FallPoint],
    sides: [bool; 2],
    waste: f32,
    rel: impl Fn(DVec3) -> Vec3,
    out: &mut Vec<FallVertex>,
    wet: &mut Vec<FallVertex>,
    body: &mut Vec<FallSeg>,
) {
    let across = Vec3::new(-lip.dir.y, 0.0, lip.dir.x);
    let break_up = lip.break_up();
    let foot_y = path.last().map_or(0.0, |p| rel(p.pos).y);
    let mut seg_top: Option<JetPoint> = None;
    // Across coordinate from world x/z, so strips side by side share one pattern.
    let u0 = (lip.top.x * across.x as f64 + lip.top.z * across.z as f64).rem_euclid(4096.0) as f32;
    let last = path.len().saturating_sub(1).max(1);
    let mut spread = 0.0f32;
    // The water on its way to the brink, level with it and a little above the flow's own
    // surface there.
    let ahead = Vec3::new(lip.dir.x, 0.0, lip.dir.y);
    let approach = path.first().map(|p| crate::flow::FallPoint {
        pos: p.pos - (ahead * APPROACH_M).as_dvec3() + DVec3::Y * 0.015,
        vel: ahead * lip.speed.max(0.3),
        t: -APPROACH_M / lip.speed.max(0.3),
        rock: Vec3::ZERO,
    });
    // Core, front spray, back spray, wet rock.
    let mut prev: [Option<[FallVertex; 2]>; 4] = [None; 4];
    for (k, point) in approach.iter().chain(path).enumerate() {
        let frac = k.saturating_sub(1) as f32 / last as f32;
        let on_rock = point.rock != Vec3::ZERO;
        let normal = if on_rock {
            point.rock
        } else {
            across
                .cross(point.vel.normalize_or(Vec3::NEG_Y))
                .normalize_or(Vec3::Y)
        };
        // The sheet spreads and frays as it falls, and fans out a little over the rock it runs
        // down (neighboring lips' sheets overlap there, see `fs_falls`).
        if on_rock {
            spread += 0.06;
        }
        let half = sheet_half(lip, frac, spread);
        let drop = (lip.top.y - point.pos.y) as f32;
        let jet = jet_spread(lip, drop);
        // The core's own thickness: the water over the brink at the speed it falls.
        let core = (0.5 * lip.core_thickness(drop)).clamp(0.003, 0.5);
        let p = rel(point.pos);
        if k > 0 || approach.is_none() {
            let here = (p, point.vel, point.t, half, core + jet, drop, on_rock);
            if let Some(top) = seg_top {
                body.extend(body_segment(
                    lip,
                    top,
                    here,
                    sides,
                    foot_y,
                    u0 + k as f32,
                    waste,
                ));
            }
            seg_top = Some(here);
        }
        let layers = [
            (p, normal, half, 0.0, if on_rock { ROCK_KIND } else { 0.0 }),
            // On rock the spray lies over the sheet; falling free it surrounds the core.
            (
                p + normal * (core + jet),
                normal,
                half + jet,
                37.0,
                SHELL_KIND,
            ),
            (
                p - normal * if on_rock { 0.0 } else { core + jet },
                -normal,
                half + jet,
                71.0,
                SHELL_KIND,
            ),
            // The rock under the sheet, wet wider than the sheet runs (splashed, and where the
            // flow wandered). The strip lies at the sheet (the drawn rock is within a few
            // tenths of a meter of the flow's bed) and darkens the scene just behind it
            // (`fall_wet`).
            (
                p - normal * 0.01,
                normal,
                (half + jet) * 1.3 + 0.25,
                0.0,
                WET_KIND,
            ),
        ];
        for (layer, (at, n, w, du, kind)) in layers.into_iter().enumerate() {
            // Behind a sheet on rock is the rock; only there is rock to wet.
            if (layer == 2 && on_rock) || (layer == 3 && !on_rock) {
                prev[layer] = None;
                continue;
            }
            // (The spray is thrown off as the water falls: none before the brink.)
            if k == 0 && approach.is_some() && (layer == 1 || layer == 2) {
                continue;
            }
            let ring = [-1.0f32, 1.0].map(|side| {
                let open = !sides[(side > 0.0) as usize];
                FallVertex {
                    rel_q: (at + across * (w * side)).extend(lip.q).to_array(),
                    normal_frac: n.extend(frac).to_array(),
                    across_side: [across.x, waste, across.z, side],
                    uv_speed: [u0 + du + w * side, point.t, lip.speed, kind],
                    edge: [open as u8 as f32, break_up, drop, lip.turbulence],
                }
            });
            if let Some(before) = prev[layer] {
                // Wound so the front face is the one `normal` points out of.
                let to = if layer == 3 { &mut *wet } else { &mut *out };
                to.extend_from_slice(&[before[0], before[1], ring[0], before[1], ring[1], ring[0]]);
            }
            prev[layer] = Some(ring);
        }
    }
}

/// The stretch of `lip`'s jet from `top` to `bottom` (position, velocity, time, half width,
/// reach of the aerated water, drop, on rock) as a [`FallSeg`]: how many clumps ride it,
/// from its area and how broken up the jet is there (a glassy jet carries few: only what
/// its turbulence tears off its surface). None where it carries none.
fn body_segment(
    lip: &crate::flow::Lip,
    top: JetPoint,
    bottom: JetPoint,
    sides: [bool; 2],
    foot_y: f32,
    seed: f32,
    waste: f32,
) -> Option<FallSeg> {
    let (p0, v0, t0, half0, reach0, drop0, rock0) = top;
    let (p1, v1, t1, half1, reach1, drop1, rock1) = bottom;
    if t1 <= t0 {
        return None;
    }
    let break_up = lip.break_up();
    let mid_drop = 0.5 * (drop0 + drop1);
    let broken = smoothstep(0.3, 1.0, mid_drop / break_up.max(0.1));
    let on_rock = rock0 && rock1;
    // A thin trickle is a few threads, not a body of white water.
    let water = (lip.q * 6.0 + 0.2).clamp(0.0, 1.0);
    let torn = (lip.turbulence * 3.0).min(0.5);
    let fill = (torn + (1.0 - torn) * broken) * water * if on_rock { 0.6 } else { 1.0 };
    let reach = 0.5 * (reach0 + reach1);
    let area = p0.distance(p1) * 2.0 * (0.5 * (half0 + half1) + reach);
    // A thicker jet is deeper: more clumps behind one another.
    let deep = (1.0 + reach / 0.6).min(3.0);
    let want = BODY_DENSITY * area * fill * deep;
    if want < 0.5 {
        return None;
    }
    let count = want.min(BODY_PER_SEG as f32).round();
    let flags =
        on_rock as u8 as f32 + 2.0 * (!sides[0]) as u8 as f32 + 4.0 * (!sides[1]) as u8 as f32;
    let across = Vec3::new(-lip.dir.y, 0.0, lip.dir.x);
    Some(FallSeg {
        p0: p0.extend(t0).to_array(),
        p1: p1.extend(t1).to_array(),
        v0: v0.extend(lip.q).to_array(),
        v1: v1.extend(break_up).to_array(),
        // (The waste in y, as `fall_strip` passes it: across is level.)
        across: [across.x, waste, across.z, lip.turbulence],
        shape: [half0, half1, reach0, reach1],
        misc: [drop0, drop1, count, (want / count).sqrt().max(1.0)],
        foot: [foot_y, hash01(seed * 0.731 + 0.17) * 97.0, flags, 1.0],
    })
}

/// Thin the jets' bodies `segs` (relative to where they were built) for distance: drop those
/// past [`BODY_REACH_M`], draw fewer, larger clumps down those far off (the camera may come up
/// to [`FALLS_REANCHOR_M`] closer before they are built again, so they are thinned as if it
/// had; `vs_fall_body` thins them further as it goes away), and put those carrying at most
/// [`BODY_FEW`] last. Returns where they start.
fn thin_body(segs: &mut Vec<FallSeg>) -> usize {
    segs.retain(|s| Vec3::from_slice(&s.p0[..3]).length() < BODY_REACH_M);
    for s in segs.iter_mut() {
        let d = Vec3::from_slice(&s.p0[..3]).length() - FALLS_REANCHOR_M as f32;
        let built = (BODY_LOD_M / d.max(1.0)).clamp(0.2, 1.0);
        s.misc[2] = (s.misc[2] * built).ceil().min(BODY_PER_SEG as f32);
        s.misc[3] /= built.sqrt();
        s.foot[3] = built;
    }
    segs.sort_by_key(|s| s.misc[2] as u32 <= BODY_FEW);
    segs.iter()
        .take_while(|s| s.misc[2] as u32 > BODY_FEW)
        .count()
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Radius of the white boil where a fall of `power` watts lands, meters: about 2 m under a
/// 5 m fall of 0.2 m³/s, growing with the root of flow times drop (about 10 m under 5 m³/s
/// falling 20 m).
fn boil_radius(power: f32) -> f32 {
    (0.8 + 1.0 * (power / 9810.0).max(0.0).sqrt()).min(12.0)
}

/// Creek steps boil only this near the camera, meters (they are small).
const CREEK_BOIL_REACH: f64 = 120.0;

/// Radius of the white boil under a creek's step of `power` watts, meters: a step pool's
/// hydraulic jump, about the width of the sheet pouring in (a few hundred watts for a
/// meadow creek over a 30 cm step: ~0.5 m), up to a meter and a bit.
fn step_boil_radius(power: f32) -> f32 {
    (0.3 + 0.12 * (power / 100.0).max(0.0).sqrt()).clamp(0.3, 1.2)
}

/// The cloud of spray where a fall of `power` watts lands at `foot` (world; `rel` relative
/// to the camera): camera-facing quads (`right`, `up`) drawn over the curtain's foot, out the way it lands
/// (`away`, its horizontal velocity there). A dense
/// cloud boiling off the pool, and over it a plume that billows up, grows and thins (the
/// air the plunge drags down comes back up full of droplets). Corners go in
/// `normal_frac.xy`, the radius in `.z` and how dense it is in `.w`.
fn mist_puff(
    foot: DVec3,
    rel: Vec3,
    power: f32,
    away: Vec2,
    right: Vec3,
    up: Vec3,
    out: &mut Vec<FallVertex>,
) {
    // Flow times drop (m⁴/s), as for the spray particles: bigger falls make bigger clouds.
    let size = (power / 9810.0).max(0.0).sqrt();
    // (The cloud a big fall stands in is volumetric fog, `crate::mist`: these cards are only
    // the billows boiling off the pool.)
    let radius = (0.8 + size * 0.9).min(4.5);
    let strength = (0.45 + size * 0.2).min(0.85);
    // Each cloud billows differently.
    let seed = (foot.x * 0.37 + foot.z * 0.61).rem_euclid(97.0) as f32;
    // (height over the foot, radius, density) in units of the foot cloud's radius: its lower
    // half is under the pool; the plume above it rises with the falls' power.
    let rise = (0.5 + size * 0.2).min(0.9);
    let outward = Vec3::new(away.x, 0.0, away.y).normalize_or_zero();
    let layers = [
        (0.1, 1.0, 1.0),
        (0.55 * rise, 1.3, 0.3),
        (1.1 * rise, 1.6, 0.12),
    ];
    // Each layer is a cluster of overlapping puffs, not one disc: one big flat card reads as
    // a sheet hung in the air (playtest 2026-11-01 item 34; games build waterfall mist from
    // many soft particles faded against what they meet, NVIDIA's soft particles).
    let side = right.normalize_or_zero();
    let puffs = layers
        .into_iter()
        .enumerate()
        .flat_map(|(k, (lift, scale, density))| {
            let spread = radius * scale * 0.75;
            [
                (k, 0.0, lift, scale * 0.8, density),
                (k + 3, -spread, lift * 0.85, scale * 0.5, density * 0.5),
                (k + 6, spread, lift * 1.1, scale * 0.45, density * 0.4),
            ]
        });
    // Over a big fall the plume is the volumetric cloud (`crate::mist`): cards standing in
    // front of its curtain read as grey blots on it, so only the boil on the pool is kept.
    let plume = 1.0 - smoothstep(1.5, 4.0, size);
    for (k, offset, lift, scale, density) in puffs {
        let density = if k % 3 == 0 { density } else { density * plume };
        if density < 0.01 {
            continue;
        }
        let r = radius * scale;
        // Out from the rock the water came down (where it lands against a wall the cloud
        // would be all but hidden in it) and up.
        let center = rel + outward * (radius * 0.6) + Vec3::Y * (radius * lift) + side * offset;
        let corner = |cx: f32, cy: f32| FallVertex {
            rel_q: (center + (right * cx + up * cy) * r).extend(0.0).to_array(),
            normal_frac: [cx, cy, r, strength * density],
            across_side: [0.0; 4],
            uv_speed: [seed + k as f32 * 13.7, 0.0, 0.0, 1.0],
            // The pool's surface (camera-relative height): the cloud fades out into it.
            edge: [rel.y, 0.0, 0.0, 0.0],
        };
        out.extend_from_slice(&[
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(-1.0, 1.0),
            corner(-1.0, 1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
        ]);
    }
}

/// `FallVertex::uv_speed.w` on a clump of white water thrown up where a fall lands (see
/// `fall_splash`).
const SPLASH_KIND: f32 = 2.0;
/// Clumps in the splash where a small fall lands; a big one throws more (see `splash_crown`).
const SPLASH_CLUMPS: usize = 14;

/// A repeatable pseudo-random number in 0..1 from `x`.
fn hash01(x: f32) -> f32 {
    ((x * 12.9898).sin() * 43_758.547).rem_euclid(1.0)
}

/// The splash where a fall of `power` watts lands at `foot` (world; `rel` relative to the
/// camera): clumps of white water thrown up and out of the pool, mostly away from the rock
/// the water came down (`away`, its horizontal velocity there), each falling back and thrown
/// up again on its own cycle (`vs_falls` flies them). A fall landing without one is a sheet
/// laid on the water (playtest 2026-11-01 item 34; games give the impact its own element,
/// waterfall-research.md). Camera-facing cards (`right`, `up`): corners in
/// `normal_frac.xy`, radius in `.z`, density in `.w`; thrown velocity (m/s) and phase in
/// `across_side`; seed and flight time (s) in `uv_speed.xy`.
fn splash_crown(
    foot: DVec3,
    rel: Vec3,
    power: f32,
    away: Vec2,
    right: Vec3,
    up: Vec3,
    out: &mut Vec<FallVertex>,
) {
    // Flow times drop (m⁴/s), as for the mist: about 1.3 for a small stream falling 8 m.
    let size = (power / 9810.0).max(0.0).sqrt();
    if size < 0.05 {
        return;
    }
    // The water lands at sqrt(2 g h), several meters a second, and throws a crown of drops up
    // a fraction of the drop: tens of centimeters under a small fall, a couple of meters
    // under a big one.
    let height = (0.3 + 0.45 * size).min(6.0);
    let reach = boil_radius(power);
    let outward = Vec3::new(away.x, 0.0, away.y).normalize_or_zero();
    let across = if outward == Vec3::ZERO {
        Vec3::X
    } else {
        Vec3::new(-outward.z, 0.0, outward.x)
    };
    let seed = (foot.x * 0.37 + foot.z * 0.61).rem_euclid(97.0) as f32;
    let clumps = (SPLASH_CLUMPS as f32 + 3.0 * size).min(48.0) as usize;
    for k in 0..clumps {
        let h = |n: f32| hash01(seed + k as f32 * 7.31 + n * 3.17);
        // Along the line the curtain lands on, a little out from the rock.
        let at = rel + across * ((h(1.0) - 0.5) * reach * 0.9) + outward * (reach * 0.15);
        let rise = height * (0.35 + 0.65 * h(2.0));
        // Flight time, slowed by the air from the 2 sqrt(2 h / g) of a free throw.
        let period = 2.3 * (2.0 * rise / 9.81).sqrt();
        // Peak height is thrown.y * period / 4 (see `vs_falls`).
        let vy = 4.0 * rise / period;
        // Mostly out over the pool (behind is the rock), some to the sides.
        let angle = (h(3.0) - 0.5) * std::f32::consts::PI * 1.4;
        let dir = if outward == Vec3::ZERO {
            Vec3::new(angle.cos(), 0.0, angle.sin())
        } else {
            outward * angle.cos() + across * angle.sin()
        };
        let out_m = reach * (0.2 + 0.4 * h(4.0));
        let thrown = dir * (out_m / period) + Vec3::Y * vy;
        let r = (0.18 + 0.14 * size).min(1.6) * (0.7 + 0.6 * h(5.0));
        let corner = |cx: f32, cy: f32| FallVertex {
            rel_q: (at + (right * cx + up * cy) * r).extend(0.0).to_array(),
            normal_frac: [cx, cy, r, 0.85],
            across_side: thrown.extend(h(6.0)).to_array(),
            uv_speed: [seed + k as f32 * 13.7, period, 0.0, SPLASH_KIND],
            // The pool's surface (camera-relative height): no clump under it.
            edge: [rel.y, 0.0, 0.0, 0.0],
        };
        out.extend_from_slice(&[
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(-1.0, 1.0),
            corner(-1.0, 1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
        ]);
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuWave {
    a: [f32; 4],
    b: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuBody {
    origin: [f32; 4],
    extent: [f32; 4],
    rot: [f32; 4],
    bed: [f32; 4],
    absorb: [f32; 4],
    scatter: [f32; 4],
    look: [f32; 4],
    grid: [f32; 4],
    grid2: [f32; 4],
    wind: [f32; 4],
    detail: [f32; 4],
    /// What floats on it: duckweed, scum, oil, litter (`WaterScum`).
    scum: [f32; 4],
    waves: [GpuWave; MAX_WAVES],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    ripple: [f32; 4],
    rain: [f32; 4],
    showers: [[f32; 4]; MAX_SHOWERS],
    puddle: [f32; 4],
    puddle2: [f32; 4],
    counts: [u32; 4],
    under: [f32; 4],
    under2: [f32; 4],
    detail: [f32; 4],
    detail2: [f32; 4],
    plunges: [[f32; 4]; MAX_PLUNGES],
    coarse: [f32; 4],
    /// The lake mirror's picture (`crate::mirror`): its view-projection relative to this camera,
    /// (exposure ratio, near plane m, mips, body slot or -1), (mirrored eye rel camera xyz,
    /// plane rel camera y).
    mirror_vp: [[f32; 4]; 4],
    mirror: [f32; 4],
    mirror2: [f32; 4],
    /// The wind exposure mask (`crate::shelter`): corner rel camera x, z, size (m), body slot
    /// or -1 (-2: shelter and slicks off).
    shelter: [f32; 4],
    /// Where a sump's skin gathers (`crate::gather`): corner rel camera x, z, size (m), body
    /// slot or -1. Its texels share the shelter mask's texture, under the mask's rows.
    gather: [f32; 4],
    /// The far field (`crate::gather::GatherFar`), over the same body: corner rel camera x, z,
    /// size (m), on (1) or off (0). Its texels lie under the near field's.
    gather_far: [f32; 4],
    /// The swash (`render/swash.rs`): corner rel camera x, z, size (m), on (1/0); its datum rel
    /// camera y, cell (m), false colour on (`ENGINE_WATER_SWASH_DEBUG`), reflection sources in
    /// false colour (`ENGINE_WATER_REFLECT_DEBUG`).
    swash: [f32; 4],
    swash2: [f32; 4],
    /// The camera at the waterline (`waterline.rs`): split per pixel (1/0), the lens's dome
    /// radius (m), the lens's wetness (0..1), seconds since it surfaced; meters of the dome per
    /// pixel, the drops' seed, unused, unused.
    waterline: [f32; 4],
    waterline2: [f32; 4],
    /// The trail of foam and bubbles round the ripple grid (`crate::trail`): corner rel camera
    /// x, z, size (m), anything on it (1/0).
    trail: [f32; 4],
    /// The falls' strips (`Gpu::fall_strips`): where they were built relative to, rel this
    /// camera xyz (`vs_falls` moves them by it), unused.
    falls: [f32; 4],
    /// A flood's brown plume spreading round where the falls land in a lake
    /// (`crate::freshet::Freshet::plume_m`): radius (m), strength 0..1, mouths ([`Globals::mouths`]),
    /// and how muddy the streams run (`Freshet::mud`, the falls' froth).
    plume: [f32; 4],
    /// Flood water's absorption rgb and scattering, and scatter colour rgb (times
    /// backscatter) and roughness, as `optics_vectors` gives them.
    flood_absorb: [f32; 4],
    flood_scatter: [f32; 4],
    /// Where streams run into lakes, for the plume ([`crate::flow::Falls::mouths`]): the
    /// plume's middle rel camera xyz (carried a little way out into the lake), its share of
    /// the plume's radius. `plume[2]` counts them.
    mouths: [[f32; 4]; MAX_MOUTHS],
    plunge_dirs: [[f32; 4]; MAX_PLUNGES],
    /// x: lakes take the open sky's share and the fog from their vertices
    /// (`WaterSettings::vertex_sky_and_fog`: 1/0); y: the tallest waves (m, summed) of a body
    /// that may reflect through the frame's rays (fs_body's `use_rays`,
    /// `crate::mirror::MAX_WAVES_M`); z: the straight view under water (`WaterSettings::bent_view`
    /// off: 1/0); w unused.
    cheaper: [f32; 4],
    /// Drains pouring into the water (`crate::outfall`), nearest first: where each lands rel
    /// camera xyz (at the drain's height), its stain's length (m).
    outfalls: [[f32; 4]; MAX_OUTFALLS],
    /// The way each pours (world xz, unit), its waste (`Waste::index`), its boil's radius (m).
    outfall_dirs: [[f32; 4]; MAX_OUTFALLS],
    /// How many drains, unused x3.
    outfall_n: [f32; 4],
    /// Each waste's water (`Waste::optics`, in `Waste::ALL`'s order) as `optics_vectors` gives
    /// it: absorption rgb and scattering; scatter colour rgb (times backscatter) and roughness.
    waste_absorb: [[f32; 4]; WASTES],
    waste_scatter: [[f32; 4]; WASTES],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct WaterUniform {
    g: Globals,
    bodies: [GpuBody; MAX_BODIES],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FlowUniform {
    origin: [f32; 4],
    dims: [f32; 4],
    absorb: [f32; 4],
    scatter: [f32; 4],
    look: [f32; 4],
}

fn optics_vectors(o: &WaterOptics) -> ([f32; 4], [f32; 4]) {
    (
        [
            o.absorption[0],
            o.absorption[1],
            o.absorption[2],
            o.scattering,
        ],
        // Per meter of scattering, what each band sends back (the shader multiplies by
        // the scattering).
        [
            o.scatter_color[0] * o.backscatter,
            o.scatter_color[1] * o.backscatter,
            o.scatter_color[2] * o.backscatter,
            o.roughness,
        ],
    )
}

/// The fine wind waves a body's wind sea raises, if any ([`crate::detail`]).
fn detail_sea(b: &BodyState) -> Option<crate::detail::DetailSea> {
    let w = &b.body.waves;
    let wind = engine_core::math::Vec2::new(b.wind.x, b.wind.z);
    let speed = wind.length();
    (w.wind_waves && speed > 0.2).then(|| crate::detail::DetailSea {
        wind: speed,
        dir: wind / speed,
        fetch_m: w.fetch_m,
        height_scale: w.height_scale,
        choppiness: w.choppiness,
    })
}

/// A body's view of the fine waves' tiles: (amplitude scale, cos and sin of the turn from the
/// tiles' wind to its own, the slope variance nothing draws).
fn body_detail(b: &BodyState, tiles: Option<&detail::DetailState>) -> [f32; 4] {
    // Slopes the Gerstner waves draw: (k·a)²/2 each.
    let gerstner: f32 = b
        .waves
        .waves
        .iter()
        .map(|w| 0.5 * (w.k * w.amp) * (w.k * w.amp))
        .sum();
    let sea = detail_sea(b);
    let wind = sea.map_or(0.0, |s| s.wind);
    let (scale, turn, held) = match (
        tiles,
        sea.and_then(|s| Some((s, crate::detail::Spectrum::of(&s)?))),
    ) {
        (Some(t), Some((s, spectrum))) => {
            let scale = t.scale_for(&spectrum);
            let turn = [t.sea.dir.dot(s.dir), t.sea.dir.perp_dot(s.dir)];
            (scale, turn, t.slope_variance * scale * scale)
        }
        _ => (0.0, [1.0, 0.0], 0.0),
    };
    [
        scale,
        turn[0],
        turn[1],
        crate::detail::residual_slope_variance(wind, gerstner + held),
    ]
}

/// One body's draw: which bands of the grid to draw.
#[derive(Debug, Clone, Copy)]
struct BodyDraw {
    first_band: u32,
    last_band: u32,
    /// The bands of each sector of its rings the view can see ([`sector_bands`]).
    sectors: [(u32, u32); SECTORS as usize],
    /// Its waves are as low as the lake mirror takes ([`crate::mirror::MAX_WAVES_M`]): it may
    /// reflect through the frame's rays (`trial_cut_more::RAY_WATER`, fs_body's `use_rays`).
    calm: bool,
    /// The swash runs up its beaches: the fine tiles over curling waves are drawn for it.
    swash: bool,
}

impl BodyDraw {
    fn triangles(&self) -> u64 {
        let bands: u32 = self.sectors.iter().map(|(a, b)| b.saturating_sub(*a)).sum();
        (bands * SECTOR_SEGMENTS * 2) as u64
    }

    fn draws(&self) -> u32 {
        self.sectors.iter().filter(|(a, b)| a < b).count() as u32
    }
}

/// GPU resources of one flowing region.
struct FlowGpu {
    entity: Entity,
    nx: u32,
    nz: u32,
    texture: wgpu::Texture,
    uniform: wgpu::Buffer,
    index: wgpu::Buffer,
    index_count: u32,
    group: wgpu::BindGroup,
    version: u64,
    /// The bed the triangles were laid out for.
    bed_version: u64,
    drawn: bool,
    /// Frames the texture has held an older step of the water (see [`flow_refresh_frames`]).
    behind: u32,
}

/// How many frames a flow region's texture may lag its water, by how far the camera is from
/// its edge (`gap`, m): every frame near it; far off, where a cell is a pixel or less, every
/// few frames. Writing every region's texels each frame took 0.30 ms of the prepare at the
/// fortress (round 29). Its waves move in the shader all the same.
fn flow_refresh_frames(gap: f64) -> u32 {
    if gap < 60.0 {
        1
    } else if gap < 200.0 {
        3
    } else {
        6
    }
}

/// GPU resources of the creeks' ribbons ([`crate::creeks::CreekRibbons`]).
struct CreeksGpu {
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    /// Group 2 for them: the uniform and a texel standing in for a flow grid's.
    group: wgpu::BindGroup,
    vertices: Option<wgpu::Buffer>,
    indices: Option<wgpu::Buffer>,
    /// Vertices and indices the buffers have room for.
    capacity: (usize, usize),
    index_count: u32,
    /// The ribbons' version uploaded.
    version: u64,
    /// The ribbons' anchor (world).
    anchor: DVec3,
    drawn: bool,
}

struct Gpu {
    body: wgpu::RenderPipeline,
    /// The bodies' pipeline that traces the frame's ray scene ([`WaterFeature::body_rays`]),
    /// once the water has asked for it.
    body_rays: Option<wgpu::RenderPipeline>,
    /// The bodies' fine tiles over a curling wave (`vs_fine`), and the same with the frame's
    /// ray scene.
    fine: wgpu::RenderPipeline,
    fine_rays: Option<wgpu::RenderPipeline>,
    fine_index: wgpu::Buffer,
    /// The water shader every pipeline is made from (water.wgsl, or `ENGINE_WATER_SHADER`'s).
    source: String,
    flow: wgpu::RenderPipeline,
    puddle: wgpu::RenderPipeline,
    sand: wgpu::RenderPipeline,
    under: wgpu::RenderPipeline,
    lens: wgpu::RenderPipeline,
    group1_layout: wgpu::BindGroupLayout,
    group2_layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    grid_index: wgpu::Buffer,
    puddle_index: wgpu::Buffer,
    ripple: wgpu::Texture,
    /// The currents in the ripple grid: x, z (m/s), how fast the water turns (1/s).
    currents: wgpu::Texture,
    ripple_n: u32,
    ripple_version: u64,
    /// What the ripple textures hold (f16 texels), kept between uploads: tiles that were and
    /// stay still water aren't written again.
    ripple_data: Vec<u16>,
    ripple_currents: Vec<u16>,
    /// Per ripple tile, whether anything moved there at the last upload.
    ripple_live: Vec<bool>,
    /// Whether the last upload wrote the grid's own heights (only drawn while the dispersive
    /// surface isn't).
    ripple_heights: bool,
    puddle_tex: wgpu::Texture,
    /// Group 1 for each set of views it binds (the main view's and each extra view's scene
    /// copies, the mirror's picture), newest last; cleared when the textures it binds change.
    group1: Vec<(Group1Key, wgpu::BindGroup)>,
    /// Which of them this view draws with.
    group1_now: usize,
    /// Bound while there is no mirror picture.
    no_mirror: (wgpu::TextureView, wgpu::TextureView),
    /// The wind exposure mask over the nearest lake, and the mask version it holds.
    shelter: wgpu::Texture,
    shelter_version: u64,
    gather_version: u64,
    gather_far_version: u64,
    /// The ripple grid's trail (`crate::trail`): foam, bubbles; and the version it holds.
    trail: wgpu::Texture,
    trail_version: u64,
    flows: Vec<FlowGpu>,
    falls: wgpu::RenderPipeline,
    fall_buffer: wgpu::Buffer,
    /// Vertices the buffer holds, and how many to draw this frame.
    fall_capacity: usize,
    fall_count: u32,
    /// The falls' rock and curtains as last built, relative to `fall_origin` (`None` before
    /// the first): every view draws them moved to its own camera in `vs_falls`, and they are
    /// built and uploaded again only when the falls change or the camera has gone
    /// [`FALLS_REANCHOR_M`] from where they were built. (Traced again for every frame they
    /// cost 0.53 ms of the prepare at the fortress, round 29.)
    fall_strips: Vec<FallVertex>,
    fall_origin: Option<DVec3>,
    /// The falls the strips were built from (`Falls` addresses, one per visible flow).
    fall_key: Vec<usize>,
    /// Whether the buffer holds `fall_strips` as they are.
    fall_uploaded: bool,
    /// The jets' aerated bodies: clumps of white water riding down each stretch of each jet
    /// (`FallSeg`), built with the strips.
    fall_body: wgpu::RenderPipeline,
    body_buffer: wgpu::Buffer,
    body_capacity: usize,
    body_segs: Vec<FallSeg>,
    /// `body_segs` before this carry up to [`BODY_PER_SEG`] clumps; from it on, up to
    /// [`BODY_FEW`].
    body_split: usize,
    body_uploaded: bool,
    /// Creeks drawn without simulation (`crate::creeks`): their ribbons as last uploaded.
    creeks: CreeksGpu,
    /// The fine wind waves' tiles.
    detail: detail::DetailGpu,
    /// The dispersive ripples over the ripple grid.
    surface: surface::SurfaceGpu,
    /// The swash over the beaches under it, and the count of its grids when group 1 was last
    /// bound (its textures are made again when the simulation's quality changes).
    swash: swash::SwashGpu,
    swash_generation: u32,
    /// Spray the surf has thrown, in the air.
    spray: spray::Spray,
}

/// What the puddle window holds.
#[derive(Default)]
struct PuddleWindow {
    /// World x/z of the corner of texel (0, 0).
    origin: DVec2,
    cell: f32,
    /// Ground height under each texel, world y, for the window `ground_at` names.
    ground: Vec<f64>,
    /// Where `ground` was read: (origin, cell, `WaterState::shifts`; a vertical shift keeps
    /// the origin). Read only while there are puddles to draw.
    ground_at: Option<(DVec2, f32, u64)>,
    /// The ground heights in the texture are relative to this world y.
    base: f64,
    /// Any standing water in the window.
    wet: bool,
    since_upload: f32,
}

/// What a group 1 binds that changes from view to view: the scene copies and the mirror's
/// picture (color, depth).
type Group1Key = [wgpu::TextureView; 4];

/// The water [`RenderFeature`]. Added by [`crate::WaterPlugin`].
#[derive(Default)]
pub struct WaterFeature {
    gpu: Option<Gpu>,
    bodies: Vec<BodyDraw>,
    underwater: bool,
    /// The camera straddles the waterline: the screen splits per pixel.
    split: bool,
    /// The lens pass draws (the meniscus, or a wet lens).
    lens_on: bool,
    /// Water on the main view's lens.
    lens: waterline::Lens,
    /// The water the camera last came out of: absorption, scattering, surface world y (what
    /// the drops refract of it).
    lens_water: Option<([f32; 4], [f32; 4], f64)>,
    puddles: PuddleWindow,
    stats: FeatureStats,
    showers: Option<QueryState<(&'static GlobalTransform, &'static RainShower)>>,
    /// This view is an extra one (a mirror's, a portal's, an inset): it draws the water as the
    /// main view left it, without stepping the GPU simulations again.
    extra_view: bool,
    /// The lake mirror's picture this view samples (color, depth).
    mirror: Option<(wgpu::TextureView, wgpu::TextureView)>,
    /// The body the mirror reflects for, how many frames in a row it has had a picture there
    /// (the main view samples it only after [`MIRROR_SETTLE_FRAMES`]), and the eye last frame.
    mirror_age: (Option<Entity>, u32, DVec3),
    /// The bodies' stand-ins and the falls' curtains in the ray scene.
    rays: ray::WaterRays,
    /// This view's calm bodies reflect through the frame's rays (`trial_cut_more::RAY_WATER`,
    /// [`engine_render::ray_scene::water_wanted`]): the main view only, while one is drawn.
    ray_water: bool,
    /// Fine tiles the swash's window is laid out in (`vs_fine`), 0 while none are drawn.
    fine_tiles: u32,
}

/// Frames a lake mirror's picture is left to settle before the water shows it, after the
/// mirror comes on or moves to another body: its first pictures after loading (the view's
/// first frame, a camera that just jumped there) put a bright straight-edged wedge on the
/// night lake (round 24 on the PC). Screen-space reflections stand in meanwhile.
const MIRROR_SETTLE_FRAMES: u32 = 8;

/// A camera that moved farther than this in a frame, m, jumped.
const MIRROR_JUMP_M: f64 = 30.0;

/// The shelter mask's and the gather fields' texture (`Gpu::shelter`): the mask in the top
/// left corner, the near field under it, the far one under that (water.wgsl `shelter_at`,
/// `gather_at`).
const ATLAS_W: u32 = crate::gather::GATHER_N as u32;
const ATLAS_H: u32 = (2 * crate::gather::GATHER_N + crate::shelter::MASK_N) as u32;

fn create_texture(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn write_texture(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
    bytes_per_texel: u32,
    data: &[u8],
) {
    queue.write_texture(
        texture.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * bytes_per_texel),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}

/// Triangles of an `nx` × `nz` vertex grid (row-major, rows along +z), facing up.
///
/// With `heights` (one per vertex), each quad is split along the diagonal that follows them,
/// so a channel crossing the grid at an angle keeps straight banks.
fn grid_indices(nx: u32, nz: u32, heights: Option<&[f32]>) -> Vec<u32> {
    let mut out = Vec::with_capacity(((nx - 1) * (nz - 1) * 6) as usize);
    for j in 0..nz - 1 {
        for i in 0..nx - 1 {
            let a = j * nx + i;
            let b = a + 1;
            let c = a + nx;
            let d = c + 1;
            let along_ad = heights.is_some_and(|h| {
                let h = |v: u32| h[v as usize];
                (h(a) - h(d)).abs() < (h(b) - h(c)).abs()
            });
            if along_ad {
                out.extend_from_slice(&[a, c, d, a, d, b]);
            } else {
                out.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
    }
    out
}

/// Triangles of the polar grid: band `i` joins ring `i` to ring `i + 1`, `SEGMENTS * 6`
/// indices per band, facing up.
///
/// Odd rings stand half a segment round from even ones (`vs_body`), so each band is a row of
/// near-equal triangles only if its quads are cut the way the stagger leans: an even band
/// from its inner ring's next point to its outer ring's point, an odd band the other way.
/// Cut the same way in both, every other band was slivers with an edge near two spacings
/// long, and a ridge or a thin sheet of swash crossing them was drawn with teeth and pits
/// (2026-12-02).
///
/// Sector by sector ([`SECTOR_SEGMENTS`] segments each), and band by band within a sector: one
/// sector's bands `first..last` are one run of indices ([`sector_indices`]).
fn polar_indices() -> Vec<u32> {
    let s = SEGMENTS;
    let mut out = Vec::with_capacity(((MAX_RINGS - 1) * s * 6) as usize);
    for sector in 0..SECTORS {
        for i in 0..MAX_RINGS - 1 {
            for j in sector * SECTOR_SEGMENTS..(sector + 1) * SECTOR_SEGMENTS {
                let a = i * s + j;
                let b = (i + 1) * s + j;
                let c = i * s + (j + 1) % s;
                let d = (i + 1) * s + (j + 1) % s;
                if i % 2 == 0 {
                    out.extend_from_slice(&[a, c, b, c, d, b]);
                } else {
                    out.extend_from_slice(&[a, c, d, a, d, b]);
                }
            }
        }
    }
    out
}

/// The indices of bands `first..last` of one sector in [`polar_indices`].
fn sector_indices(sector: u32, first: u32, last: u32) -> std::ops::Range<u32> {
    let per_band = SECTOR_SEGMENTS * 6;
    let base = sector * (MAX_RINGS - 1);
    (base + first) * per_band..(base + last) * per_band
}

/// A fine tile's triangles: [`FINE_N`] steps a side, its points row by row (`vs_fine`).
fn fine_indices() -> Vec<u32> {
    let n1 = FINE_N + 1;
    let mut out = Vec::with_capacity((FINE_N * FINE_N * 6) as usize);
    for j in 0..FINE_N {
        for i in 0..FINE_N {
            let a = j * n1 + i;
            out.extend_from_slice(&[a, a + n1, a + 1, a + 1, a + n1, a + n1 + 1]);
        }
    }
    out
}

/// The rings of a body's mesh: `s0` m apart at the camera, growing by `alpha` a ring up to
/// ring `k0` and twice as fast beyond ([`ring_radius`]).
#[derive(Clone, Copy)]
struct Rings {
    s0: f64,
    alpha: f64,
    k0: f64,
}

/// Which bands of each sector of a body's rings a view can see: `(first, last)` a sector,
/// empty (`first >= last`) for one it sees nothing of. A sector is a wedge of water, sector
/// `k` between the angles of segments `16 k` and `16 k + 16.5` (odd rings stand half a segment
/// round); it is tried in pieces from near to far against the four sides of the view's
/// pyramid, and drawn from its nearest piece that reaches inside them to its farthest.
/// `level`: the water over the camera, m. `sideways` and `upward`: how far the waves (and the
/// swash) can move a point from where it rests, m.
fn sector_bands(
    view_proj: Mat4,
    level: f32,
    rings: Rings,
    (first, last): (u32, u32),
    (sideways, upward): (f32, f32),
) -> [(u32, u32); SECTORS as usize] {
    // The sides as planes over camera-relative points, normals inward (Gribb and Hartmann):
    // a point is inside where every plane's value is positive. A point that rests outside one
    // can be moved inside it only from nearer than the moves reach along its normal.
    let (x, y, w) = (view_proj.row(0), view_proj.row(1), view_proj.row(3));
    let planes = [w + x, w - x, w + y, w - y].map(|p| {
        let p = p / p.truncate().length().max(1e-12);
        (
            p,
            sideways * Vec2::new(p.x, p.z).length() + upward * p.y.abs(),
        )
    });
    let radius = |ring: u32| ring_radius(ring as f64, rings.s0, rings.alpha, rings.k0) as f32;
    let (near, far) = (radius(first), radius(last));
    // Pieces: short near the camera, where a wedge's point is in every direction at once.
    let mut edges = vec![near];
    let mut r = 0.5f32;
    while r < far {
        if r > near {
            edges.push(r);
        }
        r *= if r < 16.0 { 2.0 } else { 4.0 };
    }
    edges.push(far);
    let step = std::f32::consts::TAU / SEGMENTS as f32;
    let mut out = [(0, 0); SECTORS as usize];
    for (sector, bands) in out.iter_mut().enumerate() {
        let from = (sector as u32 * SECTOR_SEGMENTS) as f32 * step;
        let to = from + (SECTOR_SEGMENTS as f32 + 0.5) * step;
        let mid = 0.5 * (from + to);
        let dir = |a: f32| Vec3::new(a.cos(), level, a.sin());
        let (mut inner, mut outer) = (f32::MAX, f32::MIN);
        for piece in edges.windows(2) {
            // The piece's hull: its inner arc's ends, and its outer arc pushed out to a
            // polygon the arc lies inside.
            let out_r = piece[1] / (0.25 * (to - from)).cos();
            let at = |a: f32, r: f32| dir(a) * Vec3::new(r, 1.0, r);
            let hull = [
                at(from, piece[0]),
                at(to, piece[0]),
                at(from, out_r),
                at(0.5 * (from + mid), out_r),
                at(0.5 * (mid + to), out_r),
                at(to, out_r),
            ];
            let outside = planes
                .iter()
                .any(|(p, reach)| hull.iter().all(|c| p.dot(c.extend(1.0)) < -reach));
            if !outside {
                inner = inner.min(piece[0]);
                outer = outer.max(piece[1]);
            }
        }
        if inner < outer {
            let ring = |r: f32| ring_at(r as f64, rings.s0, rings.alpha, rings.k0);
            *bands = (
                (ring(inner).floor() as u32).clamp(first, last),
                (ring(outer).ceil() as u32 + 1).clamp(first, last),
            );
        }
    }
    out
}

/// Texels of a flow region: surface (m above its origin), depth, velocity x, z.
///
/// Cells under still water (lake reservoirs) are hidden: the lake draws them. A dry cell next
/// to water continues the water's surface when that surface is below its ground (so the
/// terrain cuts a smooth waterline), and drops under its ground otherwise (the foot of a
/// fall).
fn flow_texels(sim: &crate::flow::FlowSim) -> Vec<f32> {
    let (nx, nz) = (sim.nx, sim.nz);
    let wet = |idx: usize| sim.depth[idx] > 0.0015 && !sim.reservoir[idx].is_finite();
    let mut data = Vec::with_capacity(nx * nz * 4);
    for j in 0..nz {
        for i in 0..nx {
            let idx = j * nx + i;
            let bed = sim.bed[idx];
            if wet(idx) {
                let d = sim.depth[idx];
                // The shader works in world axes.
                let v = sim.world_dir(sim.vel[idx]);
                data.extend_from_slice(&[bed + d, d, v.x, v.y]);
                continue;
            }
            let mut best: Option<(f32, usize)> = None;
            if !sim.reservoir[idx].is_finite() {
                for (di, dj) in [
                    (-1i64, 0i64),
                    (1, 0),
                    (0, -1),
                    (0, 1),
                    (-1, -1),
                    (1, -1),
                    (-1, 1),
                    (1, 1),
                ] {
                    let (ii, jj) = (i as i64 + di, j as i64 + dj);
                    if ii < 0 || jj < 0 || ii >= nx as i64 || jj >= nz as i64 {
                        continue;
                    }
                    let n = jj as usize * nx + ii as usize;
                    if wet(n) {
                        let level = sim.bed[n] + sim.depth[n];
                        if best.is_none_or(|(b, _)| level > b) {
                            best = Some((level, n));
                        }
                    }
                }
            }
            match best {
                Some((level, n)) if level <= bed + 0.03 => {
                    let v = sim.world_dir(sim.vel[n]);
                    data.extend_from_slice(&[level, 0.006, v.x, v.y]);
                }
                // Under its own ground: the water's edge is where the surface dips below it.
                _ => data.extend_from_slice(&[bed - 0.08, 0.0, 0.0, 0.0]),
            }
        }
    }
    data
}

/// The ring from which the rings spread twice as fast as the points round them: where their
/// spacing, `s0` at the camera and growing by `alpha` a ring, reaches [`FINE_SPACING_M`].
fn far_ring(s0: f64, alpha: f64) -> f64 {
    ((FINE_SPACING_M / s0).ln() / alpha).ceil().max(0.0)
}

/// Radius of ring `i` for inner spacing `s0` and growth `alpha` a ring up to ring `k0`, twice
/// that beyond (matches `vs_body`).
fn ring_radius(i: f64, s0: f64, alpha: f64, k0: f64) -> f64 {
    let near = s0 * ((alpha * i.min(k0)).exp() - 1.0) / alpha;
    if i <= k0 {
        return near;
    }
    near + s0 * (alpha * k0).exp() * ((2.0 * alpha * (i - k0)).exp() - 1.0) / (2.0 * alpha)
}

/// First ring at or beyond radius `r`.
fn ring_at(r: f64, s0: f64, alpha: f64, k0: f64) -> f64 {
    let r = r.max(0.0);
    let turn = ring_radius(k0, s0, alpha, k0);
    if r <= turn {
        return (1.0 + r * alpha / s0).ln() / alpha;
    }
    k0 + (1.0 + (r - turn) * 2.0 * alpha / (s0 * (alpha * k0).exp())).ln() / (2.0 * alpha)
}

/// `ENGINE_WATER_PLAIN_SHORE` set: shores as before round 29 (no swash), for before shots.
fn plain_shore() -> bool {
    static PLAIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PLAIN.get_or_init(|| std::env::var_os("ENGINE_WATER_PLAIN_SHORE").is_some())
}

/// `ENGINE_WATER_PLAIN_WATERLINE` set: the camera as before round 31 (all under the water or
/// all above it, no meniscus or drops), for before shots.
fn plain_waterline() -> bool {
    static PLAIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PLAIN.get_or_init(|| std::env::var_os("ENGINE_WATER_PLAIN_WATERLINE").is_some())
}

/// `ENGINE_WATER_REFLECT_DEBUG` set: the water shows where its reflection comes from (the lake
/// mirror's picture red, screen-space reflections green, the sky blue, the frame's rays magenta
/// in diagonal stripes; darker in the sun's shadow).
fn reflect_debug() -> bool {
    static DEBUG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DEBUG.get_or_init(|| std::env::var_os("ENGINE_WATER_REFLECT_DEBUG").is_some())
}

/// `ENGINE_WATER_SWASH_DEBUG` set: the sand in false colour (depth red, damp green, sheen blue).
fn swash_debug() -> bool {
    static DEBUG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DEBUG.get_or_init(|| std::env::var_os("ENGINE_WATER_SWASH_DEBUG").is_some())
}

/// Nearest and farthest horizontal distance from `p` to the body's water, meters.
fn extent_range(b: &BodyState, p: DVec2) -> (f64, f64) {
    let c = DVec2::new(b.center.x, b.center.z);
    let d = (p - c).length();
    match b.body.extent {
        WaterExtent::Infinite => (0.0, OCEAN_REACH),
        WaterExtent::Circle { radius } => {
            let r = radius as f64;
            ((d - r).max(0.0), d + r)
        }
        WaterExtent::Rect { half_size } => {
            let local = b.local(DVec3::new(p.x, 0.0, p.y)).as_dvec2();
            let h = DVec2::new(half_size[0] as f64, half_size[1] as f64);
            let outside = (local.abs() - h).max(DVec2::ZERO);
            let far = (local.abs() + h).length();
            (outside.length(), far)
        }
    }
}

/// The water shader `source` with its reflection ray (`ray_reflection` in water.wgsl's
/// `shade_water`): with `traced`, the type of the device it is for, the one that asks the frame's
/// ray scene (`engine_render::ray_scene::water_reflection_lib`, `trial_cut_more::RAY_WATER`: the
/// bodies' `Gpu::body_rays`, its group at 3), or else the stub that finds nothing, with no
/// binding (every other pipeline, and the bodies' own without the bit).
fn with_reflection_ray(traced: Option<wgpu::DeviceType>, source: &str) -> String {
    match traced {
        Some(device) => format!(
            "{}\n{source}",
            engine_render::ray_scene::water_reflection_lib(device)
        ),
        None => format!(
            "{}\n{source}",
            engine_render::ray_scene::WATER_REFLECTION_STUB
        ),
    }
}

/// One of the water's pipelines with no vertex buffers, drawing into the HDR target.
fn water_pipeline(
    gpu: &GpuShared,
    module: &wgpu::ShaderModule,
    label: &str,
    layout: &wgpu::PipelineLayout,
    (vs, fs): (&str, &str),
    depth: wgpu::DepthStencilState,
) -> wgpu::RenderPipeline {
    gpu.device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some(vs),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(depth),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: gpu.formats.hdr,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
}

impl WaterFeature {
    /// The bodies' pipeline that traces the frame's ray scene (`trial_cut_more::RAY_WATER`):
    /// `Gpu::body`'s, from the shader with the traced reflection ray, the scene's group at 3
    /// (and none at 2). `None` where the device can't hold the scene. Made the first frame the
    /// water asks for it: the water shader's second compile.
    fn body_rays(
        shared: &GpuShared,
        gpu: &Gpu,
    ) -> Option<(wgpu::RenderPipeline, wgpu::RenderPipeline)> {
        let ray = shared.ray_group_layout()?;
        let module = shared.shader(
            "water rays",
            &with_reflection_ray(Some(shared.adapter_info.device_type), &gpu.source),
            true,
        );
        let layout = shared
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("water body rays"),
                bind_group_layouts: &[
                    Some(&shared.frame_layout),
                    Some(&gpu.group1_layout),
                    None,
                    Some(&ray),
                ],
                immediate_size: 0,
            });
        let rays = |label: &str, vs: &str| {
            water_pipeline(
                shared,
                &module,
                label,
                &layout,
                (vs, "fs_body"),
                shared.depth_state(true),
            )
        };
        Some((
            rays("water body rays", "vs_body"),
            rays("water fine tiles rays", "vs_fine"),
        ))
    }

    fn build(gpu: &GpuShared) -> Gpu {
        let device = &gpu.device;
        // Shader work without a rebuild: `ENGINE_WATER_SHADER=<path to water.wgsl>` loads the
        // shader from that file instead of the copy built in (for both modules: `Gpu::source`).
        let source = std::env::var_os("ENGINE_WATER_SHADER")
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_else(|| SHADER.to_owned());
        // Every pipeline but the bodies' traced one (`body_rays`): its reflection ray finds
        // nothing.
        let shader = gpu.shader("water", &with_reflection_ray(None, &source), true);
        let vf = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let tex = |binding: u32, sample_type: wgpu::TextureSampleType| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: vf,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let uniform_entry = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: vf,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let group1_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water"),
            entries: &[
                uniform_entry,
                tex(1, wgpu::TextureSampleType::Float { filterable: true }),
                tex(2, wgpu::TextureSampleType::Float { filterable: true }),
                tex(3, wgpu::TextureSampleType::Depth),
                tex(4, wgpu::TextureSampleType::Float { filterable: false }),
                tex(5, wgpu::TextureSampleType::Float { filterable: true }),
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: vf,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                tex(7, wgpu::TextureSampleType::Float { filterable: true }),
                tex(8, wgpu::TextureSampleType::Float { filterable: true }),
                tex(9, wgpu::TextureSampleType::Float { filterable: true }),
                tex(10, wgpu::TextureSampleType::Depth),
                tex(11, wgpu::TextureSampleType::Float { filterable: true }),
                tex(12, wgpu::TextureSampleType::Float { filterable: true }),
                tex(13, wgpu::TextureSampleType::Float { filterable: true }),
                tex(14, wgpu::TextureSampleType::Float { filterable: true }),
                tex(15, wgpu::TextureSampleType::Float { filterable: true }),
                tex(16, wgpu::TextureSampleType::Float { filterable: true }),
                tex(17, wgpu::TextureSampleType::Float { filterable: true }),
                tex(18, wgpu::TextureSampleType::Float { filterable: true }),
                tex(19, wgpu::TextureSampleType::Float { filterable: true }),
            ],
        });
        let group2_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water flow"),
            entries: &[
                uniform_entry,
                tex(1, wgpu::TextureSampleType::Float { filterable: false }),
            ],
        });
        let layout1 = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("water"),
            bind_group_layouts: &[Some(&gpu.frame_layout), Some(&group1_layout)],
            immediate_size: 0,
        });
        let layout2 = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("water flow"),
            bind_group_layouts: &[
                Some(&gpu.frame_layout),
                Some(&group1_layout),
                Some(&group2_layout),
            ],
            immediate_size: 0,
        });
        let pipeline = |label: &str,
                        layout: &wgpu::PipelineLayout,
                        vs: &str,
                        fs: &str,
                        depth: wgpu::DepthStencilState| {
            water_pipeline(gpu, &shader, label, layout, (vs, fs), depth)
        };
        let always = wgpu::DepthStencilState {
            depth_compare: Some(wgpu::CompareFunction::Always),
            ..gpu.depth_state(false)
        };
        let body = pipeline(
            "water body",
            &layout1,
            "vs_body",
            "fs_body",
            gpu.depth_state(true),
        );
        let fine = pipeline(
            "water fine tiles",
            &layout1,
            "vs_fine",
            "fs_body",
            gpu.depth_state(true),
        );
        let flow = pipeline(
            "water flow",
            &layout2,
            "vs_flow",
            "fs_flow",
            gpu.depth_state(true),
        );
        // Creeks' ribbons: the flow grids' shading on vertices of their own.
        let creek_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("water creeks"),
            layout: Some(&layout2),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_creek"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<crate::creeks::CreekVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4, 1 => Float32x4, 2 => Float32x4
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(gpu.depth_state(true)),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_creek"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: gpu.formats.hdr,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let creeks = {
            let uniform = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("water creeks"),
                size: std::mem::size_of::<FlowUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let texel = create_texture(
                device,
                "water creeks",
                1,
                1,
                wgpu::TextureFormat::Rgba32Float,
            );
            let view = texel.create_view(&Default::default());
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("water creeks"),
                layout: &group2_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                ],
            });
            CreeksGpu {
                pipeline: creek_pipeline,
                uniform,
                group,
                vertices: None,
                indices: None,
                capacity: (0, 0),
                index_count: 0,
                version: u64::MAX,
                anchor: DVec3::ZERO,
                drawn: false,
            }
        };
        let puddle = pipeline(
            "water puddles",
            &layout1,
            "vs_puddle",
            "fs_puddle",
            gpu.depth_state(false),
        );
        let under = pipeline(
            "underwater",
            &layout1,
            "vs_under",
            "fs_under",
            always.clone(),
        );
        // Fullscreen decals over what is drawn: darken it and add to it (dst · a + rgb).
        let decal = |label: &str, fs: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout1),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_under"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: Some(always.clone()),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: gpu.formats.hdr,
                        blend: Some(wgpu::BlendState {
                            color: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::One,
                                dst_factor: wgpu::BlendFactor::SrcAlpha,
                                operation: wgpu::BlendOperation::Add,
                            },
                            alpha: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::Zero,
                                dst_factor: wgpu::BlendFactor::One,
                                operation: wgpu::BlendOperation::Add,
                            },
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        // Wet sand where the swash has been.
        let sand = decal("water wet sand", "fs_sand");
        // Water on the lens: the meniscus at the waterline, the drops after.
        let lens = decal("water lens", "fs_lens");
        // Falling curtains: aerated water blended over everything (premultiplied alpha).
        let falls = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("water falls"),
            layout: Some(&layout1),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_falls"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<FallVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4,
                        4 => Float32x4
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(gpu.depth_state(false)),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_falls"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: gpu.formats.hdr,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let fall_capacity = 64 * FALL_SEGMENTS * 6;
        let fall_buffer = Self::fall_buffer(device, fall_capacity);
        // The jets' aerated bodies: camera-facing clumps, instanced per stretch of each jet,
        // drawn over the curtains with the same blend.
        let fall_body = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("water fall body"),
            layout: Some(&layout1),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fall_body"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<FallSeg>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4,
                        4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(gpu.depth_state(false)),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_fall_body"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: gpu.formats.hdr,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let body_capacity = 256;
        let body_buffer = Self::body_buffer(device, body_capacity);

        use wgpu::util::DeviceExt;
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water uniform"),
            size: std::mem::size_of::<WaterUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let grid_index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("water grid"),
            contents: bytemuck::cast_slice(&polar_indices()),
            usage: wgpu::BufferUsages::INDEX,
        });
        let fine_index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("water fine tile"),
            contents: bytemuck::cast_slice(&fine_indices()),
            usage: wgpu::BufferUsages::INDEX,
        });
        let puddle_index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("puddle grid"),
            contents: bytemuck::cast_slice(&grid_indices(PUDDLE_N, PUDDLE_N, None)),
            usage: wgpu::BufferUsages::INDEX,
        });
        let ripple = create_texture(
            device,
            "water ripples",
            8,
            8,
            wgpu::TextureFormat::Rgba16Float,
        );
        let currents = create_texture(
            device,
            "water currents",
            8,
            8,
            wgpu::TextureFormat::Rgba16Float,
        );
        let puddle_tex = create_texture(
            device,
            "puddles",
            PUDDLE_N,
            PUDDLE_N,
            wgpu::TextureFormat::Rg32Float,
        );
        let detail = detail::DetailGpu::new(gpu);
        let surface = surface::SurfaceGpu::new(gpu);
        let swash = swash::SwashGpu::new(gpu);
        let no_mirror = (
            create_texture(device, "no mirror", 1, 1, gpu.formats.hdr)
                .create_view(&Default::default()),
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("no mirror depth"),
                    size: wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: gpu.formats.depth,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default()),
        );
        Gpu {
            body,
            body_rays: None,
            fine,
            fine_rays: None,
            fine_index,
            source,
            flow,
            puddle,
            sand,
            under,
            lens,
            group1_layout,
            group2_layout,
            uniform,
            grid_index,
            puddle_index,
            ripple,
            currents,
            ripple_n: 8,
            ripple_version: u64::MAX,
            ripple_data: Vec::new(),
            ripple_currents: Vec::new(),
            ripple_live: Vec::new(),
            ripple_heights: true,
            puddle_tex,
            group1: Vec::new(),
            group1_now: 0,
            no_mirror,
            // The shelter mask in the top left corner, the gather field under it.
            shelter: create_texture(
                device,
                "water shelter and gather",
                ATLAS_W,
                ATLAS_H,
                wgpu::TextureFormat::Rgba8Unorm,
            ),
            shelter_version: u64::MAX,
            gather_version: u64::MAX,
            gather_far_version: u64::MAX,
            trail: create_texture(
                device,
                "water trail",
                crate::trail::N as u32,
                crate::trail::N as u32,
                wgpu::TextureFormat::Rg16Float,
            ),
            trail_version: u64::MAX,
            flows: Vec::new(),
            falls,
            fall_buffer,
            fall_capacity,
            fall_count: 0,
            fall_strips: Vec::new(),
            fall_origin: None,
            fall_key: Vec::new(),
            fall_uploaded: false,
            fall_body,
            creeks,
            body_buffer,
            body_capacity,
            body_segs: Vec::new(),
            body_split: 0,
            body_uploaded: false,
            detail,
            surface,
            swash,
            swash_generation: 0,
            spray: spray::Spray::default(),
        }
    }

    fn fall_buffer(device: &wgpu::Device, vertices: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water falls"),
            size: (vertices * std::mem::size_of::<FallVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn body_buffer(device: &wgpu::Device, segs: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water fall body"),
            size: (segs * std::mem::size_of::<FallSeg>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Curtains of water falling free over the flowing regions' lips.
    /// `plunges`: where the visible falls land (world), their horizontal velocity there
    /// (m/s) and their power (W).
    fn upload_falls(
        gpu: &mut Gpu,
        shared: &GpuShared,
        state: &WaterState,
        view: &ViewData,
        plunges: &[(DVec3, Vec2, f32)],
        extra: &[&crate::flow::Falls],
        feet: &[(DVec3, Vec2, f32)],
    ) -> [f32; 4] {
        // The falls as the flow step last worked them out (a few times a second while the
        // water moves), built once for every view and frame until they change; and the
        // creeks' pour-overs (`crate::creek_stones::PourOver`), laid with their ribbons.
        let key: Vec<usize> = state
            .flows
            .iter()
            .filter(|sim| sim.visible)
            .map(|sim| sim.falls() as *const crate::flow::Falls as usize)
            .chain(
                extra
                    .iter()
                    .map(|f| *f as *const crate::flow::Falls as usize),
            )
            .collect();
        let stale = gpu.fall_key != key
            || gpu
                .fall_origin
                .is_none_or(|o| o.distance(view.origin) > FALLS_REANCHOR_M);
        // An extra view (the lake mirror, drawn first) keeps the main view's strips.
        if stale && (!view.extra_view || gpu.fall_origin.is_none()) {
            type Drawn<'a> = (
                f64,
                &'a crate::flow::Lip,
                &'a [crate::flow::FallPoint],
                [bool; 2],
                f32,
            );
            let mut lips: Vec<Drawn> = state
                .flows
                .iter()
                .filter(|sim| sim.visible)
                .map(|sim| sim.falls())
                .chain(extra.iter().copied())
                .flat_map(|falls| {
                    falls
                        .lips
                        .iter()
                        .zip(&falls.paths)
                        .zip(&falls.sides)
                        .enumerate()
                        .map(|(i, ((lip, path), sides))| {
                            let waste = falls.waste.get(i).copied().unwrap_or(0.0);
                            let d = lip.top.distance(view.origin);
                            (d, lip, path.as_slice(), *sides, waste)
                        })
                })
                .filter(|(d, ..)| *d < FALLS_REACH)
                .collect();
            lips.sort_by(|a, b| a.0.total_cmp(&b.0));
            lips.truncate(MAX_LIPS);
            let vertices = &mut gpu.fall_strips;
            vertices.clear();
            gpu.body_segs.clear();
            let mut curtains = Vec::with_capacity(lips.len() * crate::flow::FALL_POINTS * 18);
            for (_, lip, path, sides, waste) in &lips {
                fall_strip(
                    lip,
                    path,
                    *sides,
                    *waste,
                    |p| view.relative(p),
                    &mut curtains,
                    vertices,
                    &mut gpu.body_segs,
                );
            }
            // The wet rock first, under the curtains; spray clouds last, over their feet.
            vertices.append(&mut curtains);
            gpu.fall_origin = Some(view.origin);
            gpu.fall_key = key;
            gpu.fall_uploaded = false;
            gpu.body_split = thin_body(&mut gpu.body_segs);
            gpu.body_uploaded = false;
        }
        if !gpu.body_uploaded && !gpu.body_segs.is_empty() {
            if gpu.body_segs.len() > gpu.body_capacity {
                gpu.body_capacity = gpu.body_segs.len().next_power_of_two();
                gpu.body_buffer = Self::body_buffer(&shared.device, gpu.body_capacity);
            }
            shared
                .queue
                .write_buffer(&gpu.body_buffer, 0, bytemuck::cast_slice(&gpu.body_segs));
            gpu.body_uploaded = true;
        }
        let shift = gpu.fall_origin.map_or([0.0; 4], |o| {
            (o - view.origin).as_vec3().extend(0.0).to_array()
        });
        let strips = &gpu.fall_strips;
        let mut puffs = Vec::new();
        if !strips.is_empty() {
            let (right, up) = (view.rotation * Vec3::X, view.rotation * Vec3::Y);
            for &(foot, away, power) in plunges {
                let far = foot.distance(view.origin);
                if far < FALLS_REACH {
                    let rel = view.relative(foot);
                    mist_puff(foot, rel, power, away, right, up, &mut puffs);
                    // (Drawn over the mist: the white clumps in front of the cloud.)
                    if far < PLUNGE_REACH {
                        splash_crown(foot, rel, power, away, right, up, &mut puffs);
                    }
                }
            }
            // Storm threads landing on the ground: a crown of drops, no cloud.
            for &(foot, away, power) in feet {
                if foot.distance(view.origin) < PLUNGE_REACH {
                    let rel = view.relative(foot);
                    splash_crown(foot, rel, power, away, right, up, &mut puffs);
                }
            }
        }
        // The surf's spray, flown on the CPU.
        gpu.spray.cards(
            |p| view.relative(p),
            view.rotation * Vec3::X,
            view.rotation * Vec3::Y,
            &mut puffs,
        );
        // Water held in the air, over everything else here.
        spray::ball_cards(
            &state.held.balls(),
            |p| view.relative(p),
            view.rotation * Vec3::X,
            view.rotation * Vec3::Y,
            &mut puffs,
        );
        let count = strips.len() + puffs.len();
        gpu.fall_count = count as u32;
        if count == 0 {
            return shift;
        }
        if count > gpu.fall_capacity {
            gpu.fall_capacity = count.next_power_of_two();
            gpu.fall_buffer = Self::fall_buffer(&shared.device, gpu.fall_capacity);
            gpu.fall_uploaded = false;
        }
        let strips = &gpu.fall_strips;
        if !gpu.fall_uploaded {
            shared
                .queue
                .write_buffer(&gpu.fall_buffer, 0, bytemuck::cast_slice(strips));
            gpu.fall_uploaded = true;
        }
        if !puffs.is_empty() {
            let at = (strips.len() * std::mem::size_of::<FallVertex>()) as u64;
            shared
                .queue
                .write_buffer(&gpu.fall_buffer, at, bytemuck::cast_slice(&puffs));
        }
        shift
    }

    /// Fill one body's uniform and decide which grid bands to draw.
    fn body_uniform(b: &BodyState, view: &ViewData) -> Option<(GpuBody, BodyDraw)> {
        let cam = view.origin;
        let cam_xz = DVec2::new(cam.x, cam.z);
        let (near, far) = extent_range(b, cam_xz);
        let level = b.center.y - cam.y;
        let height = level.abs() + 0.3;
        let spread = b.waves.waves.iter().map(|w| w.horiz).sum::<f32>() as f64 + 1.0;
        // Fine near the camera, coarser when looking down from high up.
        let s0 = (height * 0.0125).clamp(0.02, 8.0);
        let alpha = TAU / SEGMENTS as f64;
        let k0 = far_ring(s0, alpha);
        let first = ring_at(near - spread, s0, alpha, k0).floor().max(0.0) as u32;
        let last = (ring_at(far + spread, s0, alpha, k0).ceil() as u32 + 1).min(MAX_RINGS - 1);
        if first >= last {
            return None;
        }
        let r_max = ring_radius(last as f64, s0, alpha, k0);
        // (The swash stands up to a couple of meters over the lake where it runs up or two
        // waves meet.)
        let lift = if b.body.interactive { 2.0 } else { 0.0 };
        let sectors = sector_bands(
            view.view_proj,
            level as f32,
            Rings { s0, alpha, k0 },
            (first, last),
            (spread as f32, b.waves.max_height() + lift),
        );
        if sectors.iter().all(|(a, b)| a >= b) {
            return None;
        }
        let rel = |x: f64, z: f64| [(x - cam.x) as f32, (z - cam.z) as f32];
        let center = rel(b.center.x, b.center.z);
        let (kind, ext) = match b.body.extent {
            WaterExtent::Infinite => (0.0, [0.0, 0.0]),
            WaterExtent::Circle { radius } => (1.0, [radius, 0.0]),
            WaterExtent::Rect { half_size } => (2.0, half_size),
        };
        let (bed_kind, bed_depth, shore) = match b.body.bed {
            WaterBed::Ground => (0.0, b.mean_depth, 0.0),
            WaterBed::Flat { depth_m } => (1.0, depth_m, 0.0),
            WaterBed::Bowl { depth_m, shore_m } => (2.0, depth_m, shore_m),
        };
        let mut waves = [GpuWave::zeroed(); MAX_WAVES];
        // Waves are referenced to the camera (exactly, in f64) so positions stay small.
        let shift = cam_xz - DVec2::new(b.center.x, b.center.z);
        for (g, w) in waves.iter_mut().zip(&b.waves.waves) {
            let phase = (w.phase as f64 - w.k as f64 * w.dir.as_dvec2().dot(shift)).rem_euclid(TAU);
            g.a = [w.dir.x, w.dir.y, w.k, w.amp];
            g.b = [w.horiz, phase as f32, w.omega, 0.0];
        }
        let wind = b.wind;
        let speed = (wind.x * wind.x + wind.z * wind.z).sqrt();
        let dir = if speed > 1e-3 {
            [wind.x / speed, wind.z / speed]
        } else {
            [1.0, 0.0]
        };
        let (absorb, scatter) = optics_vectors(&b.body.optics);
        let o = &b.body.optics;
        let (sin, cos) = b.yaw.sin_cos();
        let gpu = GpuBody {
            origin: [0.0, level as f32, 0.0, kind],
            extent: [center[0], center[1], ext[0], ext[1]],
            rot: [cos, sin, bed_kind, bed_depth],
            bed: [
                shore,
                b.mean_depth,
                speed,
                b.waves.waves.len().min(MAX_WAVES) as f32,
            ],
            absorb,
            scatter,
            look: [
                o.foam,
                o.caustics,
                o.refraction,
                if b.body.interactive { 1.0 } else { 0.0 },
            ],
            grid: [k0 as f32, 0.0, s0 as f32, alpha as f32],
            grid2: [
                (last + 1) as f32,
                SEGMENTS as f32,
                r_max as f32,
                b.waves.max_height().max(0.01),
            ],
            wind: [dir[0], dir[1], b.body.current[0], b.body.current[1]],
            // Filled in by `prepare` once the fine waves' tiles are known.
            detail: [0.0; 4],
            scum: b.body.scum.to_array(),
            waves,
        };
        Some((
            gpu,
            BodyDraw {
                first_band: first,
                last_band: last,
                sectors,
                calm: b.waves.max_height() <= crate::mirror::MAX_WAVES_M,
                swash: b.body.interactive,
            },
        ))
    }

    /// `heights`: write the grid's own heights and slopes too (the dispersive surface's
    /// replace them while it is drawn; only the foam is read then).
    fn upload_trail(gpu: &mut Gpu, shared: &GpuShared, trail: &crate::trail::Trail) {
        if gpu.trail_version == trail.version {
            return;
        }
        gpu.trail_version = trail.version;
        let data: Vec<u16> = trail
            .foam
            .iter()
            .zip(&trail.bubbles)
            .flat_map(|(f, b)| [f32_to_f16(*f), f32_to_f16(*b)])
            .collect();
        let n = crate::trail::N as u32;
        write_texture(
            &shared.queue,
            &gpu.trail,
            n,
            n,
            4,
            bytemuck::cast_slice(data.as_slice()),
        );
    }

    fn upload_ripples(gpu: &mut Gpu, shared: &GpuShared, state: &WaterState, heights: bool) {
        let r = &state.ripples;
        let n = r.n as u32;
        if gpu.ripple_n != n {
            gpu.ripple = create_texture(
                &shared.device,
                "water ripples",
                n,
                n,
                wgpu::TextureFormat::Rgba16Float,
            );
            gpu.currents = create_texture(
                &shared.device,
                "water currents",
                n,
                n,
                wgpu::TextureFormat::Rgba16Float,
            );
            gpu.ripple_n = n;
            gpu.ripple_version = u64::MAX;
            gpu.group1.clear();
        }
        if gpu.ripple_heights != heights {
            gpu.ripple_heights = heights;
            gpu.ripple_version = u64::MAX;
            gpu.ripple_live.fill(true);
        }
        if gpu.ripple_version == r.version {
            return;
        }
        gpu.ripple_version = r.version;
        let n = r.n;
        let inv = 0.5 / r.cell;
        let t = n.div_ceil(TILE);
        if gpu.ripple_data.len() != n * n * 4 {
            gpu.ripple_data = vec![0; n * n * 4];
            gpu.ripple_currents = vec![0; n * n * 4];
            gpu.ripple_live = vec![true; t * t];
        }
        // Tiles where anything moves now; with those that did at the last upload and their
        // neighbors (slopes reach across a tile's edge), the only ones whose texels change.
        let live: Vec<bool> = (0..t * t)
            .map(|k| {
                let (tx, ty) = (k % t, k / t);
                (ty * TILE..((ty + 1) * TILE).min(n)).any(|j| {
                    let row = j * n + tx * TILE..j * n + ((tx + 1) * TILE).min(n);
                    r.h[row.clone()].iter().any(|v| *v != 0.0)
                        || r.foam[row.clone()].iter().any(|v| *v != 0.0)
                        || r.bubbles[row.clone()].iter().any(|v| *v != 0.0)
                        || r.vel[row].iter().any(|v| *v != [0.0; 2])
                })
            })
            .collect();
        let near = |flags: &[bool], tx: usize, ty: usize| {
            (ty.saturating_sub(1)..=(ty + 1).min(t - 1))
                .any(|y| (tx.saturating_sub(1)..=(tx + 1).min(t - 1)).any(|x| flags[y * t + x]))
        };
        let (data, currents) = (&mut gpu.ripple_data, &mut gpu.ripple_currents);
        for ty in 0..t {
            for tx in 0..t {
                if !near(&live, tx, ty) && !near(&gpu.ripple_live, tx, ty) {
                    continue;
                }
                for j in ty * TILE..((ty + 1) * TILE).min(n) {
                    for i in tx * TILE..((tx + 1) * TILE).min(n) {
                        let idx = j * n + i;
                        let o = idx * 4;
                        if heights {
                            let h = |ii: usize, jj: usize| r.h[jj * n + ii];
                            let gx = (h((i + 1).min(n - 1), j) - h(i.saturating_sub(1), j)) * inv;
                            let gz = (h(i, (j + 1).min(n - 1)) - h(i, j.saturating_sub(1))) * inv;
                            data[o] = f32_to_f16(r.h[idx]);
                            data[o + 2] = f32_to_f16(gx);
                            data[o + 3] = f32_to_f16(gz);
                        }
                        data[o + 1] = f32_to_f16(r.foam[idx]);
                        let v = r.cell_current(i, j);
                        currents[o] = f32_to_f16(v.x);
                        currents[o + 1] = f32_to_f16(v.y);
                        currents[o + 3] = f32_to_f16(r.bubbles[idx]);
                    }
                }
            }
        }
        gpu.ripple_live = live;
        let (data, currents) = (&gpu.ripple_data, &gpu.ripple_currents);
        write_texture(
            &shared.queue,
            &gpu.ripple,
            n as u32,
            n as u32,
            8,
            bytemuck::cast_slice(data.as_slice()),
        );
        write_texture(
            &shared.queue,
            &gpu.currents,
            n as u32,
            n as u32,
            8,
            bytemuck::cast_slice(currents.as_slice()),
        );
    }

    fn upload_flows(
        gpu: &mut Gpu,
        shared: &GpuShared,
        state: &WaterState,
        view: &ViewData,
        spate: f32,
    ) {
        let device = &shared.device;
        gpu.flows.retain(|f| {
            state.flows.iter().any(|s| {
                s.entity == f.entity
                    && s.nx as u32 == f.nx
                    && s.nz as u32 == f.nz
                    && s.bed_version == f.bed_version
            })
        });
        for f in &mut gpu.flows {
            f.drawn = false;
        }
        for sim in &state.flows {
            if !sim.visible {
                continue;
            }
            let pos = match gpu.flows.iter().position(|f| f.entity == sim.entity) {
                Some(p) => p,
                None => {
                    use wgpu::util::DeviceExt;
                    let (nx, nz) = (sim.nx as u32, sim.nz as u32);
                    let texture = create_texture(
                        device,
                        "water flow",
                        nx,
                        nz,
                        wgpu::TextureFormat::Rgba32Float,
                    );
                    let uniform = device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("water flow"),
                        size: std::mem::size_of::<FlowUniform>() as u64,
                        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    });
                    let indices = grid_indices(nx, nz, Some(&sim.bed));
                    let index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("water flow grid"),
                        contents: bytemuck::cast_slice(&indices),
                        usage: wgpu::BufferUsages::INDEX,
                    });
                    let tex_view = texture.create_view(&Default::default());
                    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("water flow"),
                        layout: &gpu.group2_layout,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: uniform.as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::TextureView(&tex_view),
                            },
                        ],
                    });
                    gpu.flows.push(FlowGpu {
                        entity: sim.entity,
                        nx,
                        nz,
                        texture,
                        uniform,
                        index,
                        index_count: indices.len() as u32,
                        group,
                        version: u64::MAX,
                        bed_version: sim.bed_version,
                        drawn: false,
                        behind: 0,
                    });
                    gpu.flows.len() - 1
                }
            };
            let f = &mut gpu.flows[pos];
            if !sim.depth.iter().any(|d| *d > 0.003) {
                continue;
            }
            f.drawn = true;
            let o = view.relative(sim.origin);
            let (absorb, scatter) = optics_vectors(&sim.optics);
            let u = FlowUniform {
                origin: [o.x, o.y, o.z, sim.cell],
                dims: [sim.nx as f32, sim.nz as f32, sim.yaw.cos(), sim.yaw.sin()],
                absorb,
                scatter,
                look: [
                    sim.optics.foam,
                    sim.optics.caustics,
                    sim.optics.refraction,
                    spate,
                ],
            };
            shared
                .queue
                .write_buffer(&f.uniform, 0, bytemuck::bytes_of(&u));
            let (center, radius) = sim.bounds();
            let gap = center.distance(view.origin) - radius;
            if f.version != sim.version && !view.extra_view {
                f.behind += 1;
            }
            if f.version != sim.version
                && (f.version == u64::MAX || f.behind >= flow_refresh_frames(gap))
            {
                f.version = sim.version;
                f.behind = 0;
                let data = flow_texels(sim);
                write_texture(
                    &shared.queue,
                    &f.texture,
                    f.nx,
                    f.nz,
                    16,
                    bytemuck::cast_slice(&data),
                );
            }
        }
    }

    /// The creeks' ribbons ([`crate::creeks::CreekRibbons`]): uploaded when rebuilt, placed
    /// for this view. Returns the triangles drawn.
    fn upload_creeks(gpu: &mut Gpu, shared: &GpuShared, world: &World, view: &ViewData) -> u32 {
        let c = &mut gpu.creeks;
        c.drawn = false;
        let Some(ribbons) = world.get_resource::<crate::creeks::CreekRibbons>() else {
            return 0;
        };
        if ribbons.version != c.version {
            c.version = ribbons.version;
            c.anchor = ribbons.anchor;
            c.index_count = ribbons.indices.len() as u32;
            if !ribbons.indices.is_empty() {
                let device = &shared.device;
                let (nv, ni) = (ribbons.vertices.len(), ribbons.indices.len());
                if c.vertices.is_none() || nv > c.capacity.0 || ni > c.capacity.1 {
                    // With room to grow, so a walk doesn't make new buffers every rebuild.
                    let (cv, ci) = (
                        (nv + nv / 2).max(c.capacity.0).max(1024),
                        (ni + ni / 2).max(c.capacity.1).max(4096),
                    );
                    c.vertices = Some(device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("water creek vertices"),
                        size: (cv * std::mem::size_of::<crate::creeks::CreekVertex>()) as u64,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }));
                    c.indices = Some(device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("water creek indices"),
                        size: (ci * 4) as u64,
                        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }));
                    c.capacity = (cv, ci);
                }
                if let (Some(v), Some(i)) = (&c.vertices, &c.indices) {
                    shared
                        .queue
                        .write_buffer(v, 0, bytemuck::cast_slice(&ribbons.vertices));
                    shared
                        .queue
                        .write_buffer(i, 0, bytemuck::cast_slice(&ribbons.indices));
                }
            }
        } else if ribbons.anchor != c.anchor {
            // Moved by a world shift, not yet rebuilt.
            c.anchor = ribbons.anchor;
        }
        if c.index_count == 0 {
            return 0;
        }
        c.drawn = true;
        let o = view.relative(c.anchor);
        // Clear stream water, browned by a rain's mud (`crate::freshet`).
        let (mud, spate) = world
            .get_resource::<crate::freshet::Freshet>()
            .map_or((0.0, 0.0), |f| (f.mud, f.spate()));
        let optics =
            crate::freshet::muddy(&WaterOptics::stream(), &crate::freshet::flood_optics(), mud);
        let (absorb, scatter) = optics_vectors(&optics);
        let u = FlowUniform {
            origin: [o.x, o.y, o.z, 1.0],
            dims: [0.0, 0.0, 1.0, 0.0],
            absorb,
            scatter,
            look: [optics.foam, optics.caustics, optics.refraction, spate],
        };
        shared
            .queue
            .write_buffer(&c.uniform, 0, bytemuck::bytes_of(&u));
        c.index_count / 3
    }

    /// Standing water near the camera from `SurfaceLayers`. Returns the uniform's
    /// (puddle, puddle2) and whether to draw.
    fn upload_puddles(
        &mut self,
        world: &World,
        shared: &GpuShared,
        view: &ViewData,
    ) -> ([f32; 4], [f32; 4], bool) {
        let Some(gpu) = self.gpu.as_ref() else {
            return ([0.0; 4], [0.0; 4], false);
        };
        let Some(layers) = world.get_resource::<SurfaceLayers>() else {
            return ([0.0; 4], [0.0; 4], false);
        };
        let grid = &layers.grid;
        let w = &mut self.puddles;
        // Extra views (the lake mirror) draw the main view's window as it stands.
        if view.extra_view && w.cell > 0.0 {
            let o = view.relative(DVec3::new(w.origin.x, 0.0, w.origin.y));
            return (
                [o.x, o.z, w.cell, PUDDLE_N as f32],
                [(w.base - view.origin.y) as f32, 0.0, 0.0, 0.0],
                w.wet,
            );
        }
        let cell = grid.cell;
        let n = PUDDLE_N as usize;
        // Window snapped to the grid's cells around the camera.
        let half = n as f64 * cell as f64 * 0.5;
        let corner =
            ((DVec2::new(view.origin.x, view.origin.z) - DVec2::splat(half) - grid.origin)
                / cell as f64)
                .round();
        let origin = grid.origin + corner * cell as f64;
        let moved = origin != w.origin || cell != w.cell;
        w.origin = origin;
        w.cell = cell;
        w.since_upload += view.delta.max(0.0);
        if moved || w.since_upload >= 0.2 {
            w.since_upload = 0.0;
            let mut data = vec![0f32; n * n * 2];
            let mut wet = false;
            for (idx, px) in data.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let (i, j) = (
                    corner.x as i64 + (idx % n) as i64,
                    corner.y as i64 + (idx / n) as i64,
                );
                let depth = if i >= 0 && j >= 0 && i < grid.width as i64 && j < grid.height as i64 {
                    grid.data[j as usize * grid.width as usize + i as usize].puddle_m
                } else {
                    0.0
                };
                wet |= depth > 0.0005;
                px[0] = depth;
            }
            w.wet = wet;
            // Dry ground draws no puddles, so it needs no heights (reading them is the costly
            // part: thousands of terrain samples).
            if wet {
                let shifts = world
                    .get_resource::<SharedWater>()
                    .map_or(0, |s| s.0.read().shifts);
                let ground = world.get_resource::<Ground>();
                w.read_ground(ground, (origin, cell, shifts), view.origin.y + 200.0);
                for (px, g) in data.as_chunks_mut::<2>().0.iter_mut().zip(&w.ground) {
                    px[1] = (g - w.base) as f32;
                }
                write_texture(
                    &shared.queue,
                    &gpu.puddle_tex,
                    PUDDLE_N,
                    PUDDLE_N,
                    8,
                    bytemuck::cast_slice(&data),
                );
            }
        }
        let o = view.relative(DVec3::new(w.origin.x, 0.0, w.origin.y));
        (
            [o.x, o.z, cell, PUDDLE_N as f32],
            [(w.base - view.origin.y) as f32, 0.0, 0.0, 0.0],
            w.wet,
        )
    }
}

impl PuddleWindow {
    /// Make `ground` the heights under the window `at`, probing from `probe_y` down. Most
    /// moves are a cell or two as the camera walks: the heights the old window shares with
    /// the new one are kept and only the cells it newly covers are read. A jump reads all of
    /// them, across the cores.
    fn read_ground(&mut self, ground: Option<&Ground>, at: (DVec2, f32, u64), probe_y: f64) {
        if self.ground_at == Some(at) {
            return;
        }
        let n = PUDDLE_N as usize;
        let (origin, cell, _) = at;
        let mut heights = vec![f64::NAN; n * n];
        if let Some((old, old_cell, old_shifts)) = self.ground_at
            && old_cell == cell
            && old_shifts == at.2
            && self.ground.len() == n * n
        {
            let step = ((origin - old) / cell as f64).round();
            if step.x.abs() < n as f64 && step.y.abs() < n as f64 {
                let (di, dj) = (step.x as i64, step.y as i64);
                for (idx, h) in heights.iter_mut().enumerate() {
                    let (i, j) = ((idx % n) as i64 + di, (idx / n) as i64 + dj);
                    if i >= 0 && j >= 0 && i < n as i64 && j < n as i64 {
                        *h = self.ground[j as usize * n + i as usize];
                    }
                }
            }
        }
        let sample = |idx: usize, h: &mut f64| {
            if h.is_nan() {
                let p = origin
                    + DVec2::new((idx % n) as f64 + 0.5, (idx / n) as f64 + 0.5) * cell as f64;
                *h = ground
                    .and_then(|g| g.height(DVec3::new(p.x, probe_y, p.y)))
                    .unwrap_or(0.0);
            }
        };
        if heights.iter().filter(|h| h.is_nan()).count() > 4 * n {
            let rows = 8;
            engine_core::tasks::init_task_pools();
            engine_core::tasks::par_chunks_mut(&mut heights, n * rows, |k, chunk| {
                for (o, h) in chunk.iter_mut().enumerate() {
                    sample(k * n * rows + o, h);
                }
            });
        } else {
            for (idx, h) in heights.iter_mut().enumerate() {
                sample(idx, h);
            }
        }
        self.base = heights.iter().copied().fold(f64::INFINITY, f64::min);
        if !self.base.is_finite() {
            self.base = 0.0;
        }
        self.ground = heights;
        self.ground_at = Some(at);
    }
}

impl RenderFeature for WaterFeature {
    fn name(&self) -> &str {
        "water"
    }

    fn order(&self) -> i32 {
        // Before the clouds' composite (weather, -90) and the far bodies (space, -50): a cloud
        // or rain veil between the camera and a lake goes over it, as over the ground, and the
        // bodies, farther than any water, fail the depth test the water writes.
        -95
    }

    fn init(&mut self, gpu: &GpuShared) {
        self.gpu = Some(Self::build(gpu));
    }

    // One flat stand-in per body for probe light and world reflections (the ray-traced
    // lighting round, engine-design/rt-lighting-round/plan-corrected.md, step 5), and the
    // falls' white curtains (step 12).
    fn ray_scene(
        &mut self,
        _gpu: &GpuShared,
        view: &engine_render::RayView,
        out: &mut engine_render::RaySceneOut<'_>,
    ) {
        self.rays.fill(view, out);
    }

    fn resize(&mut self, _gpu: &GpuShared, _width: u32, _height: u32) {
        if let Some(g) = &mut self.gpu {
            g.group1.clear();
        }
    }

    // Beside the other features (Rendering's shared prepare, render-perf/shared-prepare.md):
    // the water only reads the world while it prepares.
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
        if self.showers.is_none() {
            self.showers = Some(world.query());
        }
    }

    fn prepare_shared(
        &mut self,
        world: &World,
        shared: &GpuShared,
        view: &ViewData,
        settings: &RenderSettings,
        out: &mut PrepareOut,
    ) {
        self.bodies.clear();
        self.underwater = false;
        self.split = false;
        self.lens_on = false;
        self.ray_water = false;
        self.stats = FeatureStats::default();
        self.extra_view = view.extra_view;
        self.mirror = None;
        if !view.extra_view {
            self.rays.bodies.clear();
        }
        if self.gpu.is_none() {
            return;
        }
        let Some(water) = world.get_resource::<SharedWater>().cloned() else {
            return;
        };
        // Local rain (showers).
        let cam = view.origin;
        let mut showers: Vec<(f64, [f32; 4])> = self
            .showers
            .as_mut()
            .map(|q| q.iter(world).collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .map(|(g, s)| {
                let p = g.translation();
                let d = DVec2::new(p.x - cam.x, p.z - cam.z).length() - s.radius_m as f64;
                (
                    d,
                    [
                        (p.x - cam.x) as f32,
                        (p.z - cam.z) as f32,
                        s.radius_m,
                        s.mm_h,
                    ],
                )
            })
            .collect();
        showers.sort_by(|a, b| a.0.total_cmp(&b.0));
        let rain = world
            .get_resource::<WeatherState>()
            .filter(|w| w.is_raining())
            .map_or(0.0, |w| w.precipitation_mm_h);
        let span = tracing::info_span!("water", name = "puddles").entered();
        let (puddle, puddle2, puddles_on) = self.upload_puddles(world, shared, view);
        drop(span);
        let surface_damping = world
            .get_resource::<crate::body::WaterSettings>()
            .map_or(0.05, |s| s.surface_damping);
        // The lake mirror: in its own view the lake it reflects for isn't drawn; the main view
        // samples its picture.
        let lake = world
            .get_resource::<crate::mirror::LakeMirror>()
            .copied()
            .unwrap_or_default();
        // In the mirror's view: its lake, and every body level with it or below (puddles, a
        // stream's mouth), which would stand in front of the reflected scene.
        let hidden = lake
            .entity
            .filter(|e| engine_render::rendering_reflection(world) == Some(*e))
            .and(lake.body);
        let mut picture = lake
            .entity
            .filter(|_| !view.extra_view)
            .and_then(|e| engine_render::planar_reflection_picture(world, e))
            .cloned();
        if !view.extra_view {
            let age = &mut self.mirror_age;
            // A camera that jumped (a tour stop, a teleport) starts the count again.
            let jumped = age.2.distance(view.origin) > MIRROR_JUMP_M;
            *age = match (&picture, age.0 == lake.body && !jumped) {
                (Some(_), true) => (lake.body, age.1.saturating_add(1), view.origin),
                (Some(_), false) => (lake.body, 1, view.origin),
                (None, _) => (lake.body, 0, view.origin),
            };
            if age.1 < MIRROR_SETTLE_FRAMES {
                picture = None;
            }
        }
        let shelter = world.get_resource::<crate::shelter::ShelterMask>();
        let shelter_body = shelter.and_then(|m| m.body);
        let shelter_place = shelter.map(|m| (m.corner, m.cell));
        if let (Some(mask), Some(gpu)) = (shelter, self.gpu.as_mut())
            && mask.version != gpu.shelter_version
            && mask.exposure.len() == crate::shelter::MASK_N * crate::shelter::MASK_N
        {
            let n = crate::shelter::MASK_N as u32;
            let bytes: Vec<u8> = mask
                .exposure
                .iter()
                .flat_map(|e| [(e.clamp(0.0, 1.0) * 255.0).round() as u8, 0, 0, 255])
                .collect();
            shared.queue.write_texture(
                gpu.shelter.as_image_copy(),
                &bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(n * 4),
                    rows_per_image: Some(n),
                },
                wgpu::Extent3d {
                    width: n,
                    height: n,
                    depth_or_array_layers: 1,
                },
            );
            gpu.shelter_version = mask.version;
        }
        let gather = world.get_resource::<crate::gather::GatherField>();
        let gather_body = gather.and_then(|f| f.body);
        let gather_place = gather.map(|f| (f.corner, f.cell));
        let far = world
            .get_resource::<crate::gather::GatherFar>()
            .map(|f| &f.0)
            .filter(|f| f.body.is_some() && f.body == gather_body);
        let far_place = far.map(|f| (f.corner, f.cell));
        if let Some(gpu) = self.gpu.as_mut() {
            let n = crate::gather::GATHER_N;
            let rows = crate::shelter::MASK_N as u32;
            for (field, version, y) in [
                (gather, &mut gpu.gather_version, rows),
                (far, &mut gpu.gather_far_version, rows + n as u32),
            ] {
                let Some(field) = field else { continue };
                if field.version == *version || field.texels.len() != n * n {
                    continue;
                }
                let n = n as u32;
                shared.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &gpu.shelter,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x: 0, y, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    bytemuck::cast_slice(&field.texels),
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(n * 4),
                        rows_per_image: Some(n),
                    },
                    wgpu::Extent3d {
                        width: n,
                        height: n,
                        depth_or_array_layers: 1,
                    },
                );
                *version = field.version;
            }
        }

        let lock = tracing::info_span!("water", name = "prepare: lock").entered();
        let state = water.0.read();
        drop(lock);
        if !view.extra_view {
            self.rays.bodies.extend(
                state
                    .bodies
                    .iter()
                    .filter(|b| b.body.visible)
                    .map(ray::RayBody::of),
            );
        }
        let bodies_span = tracing::info_span!("water", name = "prepare: bodies").entered();
        let hidden_below = hidden
            .and_then(|e| state.bodies.iter().find(|b| b.entity == e))
            .map(|b| b.center.y + 0.1);
        let gpu = self.gpu.as_mut().expect("checked above");
        let mut uniform = WaterUniform::zeroed();

        // Nearest bodies first.
        let cam_xz = DVec2::new(cam.x, cam.z);
        let mut order: Vec<(f64, usize)> = state
            .bodies
            .iter()
            .enumerate()
            .filter(|(_, b)| b.body.visible)
            .map(|(i, b)| (extent_range(b, cam_xz).0, i))
            .collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The fine waves follow the nearest sea with wind waves.
        let sea = order
            .iter()
            .map(|&(_, i)| detail_sea(&state.bodies[i]))
            .find(|s| s.is_some_and(|s| crate::detail::Spectrum::of(&s).is_some()))
            .flatten();
        // Without one, streams still take the ripples of the breeze.
        let breeze = || {
            let wind = engine_core::math::Vec2::new(view.wind.x, view.wind.z);
            crate::detail::DetailSea {
                wind: wind.length().max(3.0),
                dir: wind.try_normalize().unwrap_or(engine_core::math::Vec2::X),
                fetch_m: 50.0,
                height_scale: 1.0,
                choppiness: 0.5,
            }
        };
        if !view.extra_view {
            gpu.detail.update(
                shared,
                Some(sea.unwrap_or_else(breeze)),
                view.time,
                view.delta,
            );
        }
        let tiles = gpu.detail.state.filter(|_| gpu.detail.active);
        // (slot, surface rel camera y, the camera straddles it)
        let mut under: Option<(usize, f32, bool)> = None;
        // How near the surface the screen splits: the waves' reach and then some (not in
        // mirrors and other extra views, nor orthographic ones).
        let split_reach = |b: &GpuBody| {
            (!plain_waterline() && !view.extra_view && !view.orthographic)
                .then(|| b.grid2[3] as f64 + waterline::SLACK_M + waterline::DOME_M as f64)
        };
        let mut mirror_slot = None;
        let mut shelter_slot = None;
        let mut gather_slot = None;
        for &(_, i) in order.iter() {
            if self.bodies.len() >= MAX_BODIES {
                break;
            }
            let b = &state.bodies[i];
            if hidden_below.is_some_and(|y| b.center.y <= y) {
                continue;
            }
            let Some((mut body, draw)) = Self::body_uniform(b, view) else {
                continue;
            };
            body.detail = body_detail(b, tiles.as_ref());
            let slot = self.bodies.len();
            if under.is_none()
                && let Some((height, depth, ..)) = state.sample_body(b, cam)
                && cam.y > height - depth as f64 - 0.5
            {
                let reach = split_reach(&body);
                let split = reach.is_some_and(|r| (cam.y - height).abs() <= r);
                if split || cam.y < height - reach.unwrap_or(0.02) {
                    under = Some((slot, (height - cam.y) as f32, split));
                }
            }
            if lake.body == Some(b.entity) {
                mirror_slot = Some(slot);
            }
            if shelter_body == Some(b.entity) {
                shelter_slot = Some(slot);
            }
            if gather_body == Some(b.entity) {
                gather_slot = Some(slot);
            }
            uniform.bodies[slot] = body;
            self.bodies.push(draw);
        }

        drop(bodies_span);
        let r = &state.ripples;
        let ripple_rel = view.relative(DVec3::new(r.origin.x, 0.0, r.origin.y));
        let mut g = Globals::zeroed();
        g.ripple = [
            ripple_rel.x,
            ripple_rel.z,
            r.size() as f32,
            if r.has_water { 1.0 } else { 0.0 },
        ];
        let trail_rel = view.relative(DVec3::new(r.trail.origin.x, 0.0, r.trail.origin.y));
        g.trail = [
            trail_rel.x,
            trail_rel.z,
            crate::trail::Trail::size() as f32,
            if r.trail.live { 1.0 } else { 0.0 },
        ];
        g.rain = [rain, view.time, -1.0, 0.0];
        for (dst, (_, s)) in g.showers.iter_mut().zip(&showers) {
            *dst = *s;
        }
        g.puddle = puddle;
        g.puddle2 = puddle2;
        g.counts = [
            self.bodies.len() as u32,
            showers.len().min(MAX_SHOWERS) as u32,
            puddles_on as u32,
            0,
        ];
        // Where the falls land, the water boils white (`plunge_boil`).
        let plunges: Vec<(DVec3, Vec2, f32)> = state
            .flows
            .iter()
            .filter(|sim| sim.visible)
            .flat_map(|sim| sim.falls().plunges.iter().copied())
            .collect();
        // And under the creeks' steps inside their simulated stretch (`crate::creeks`): a
        // smaller boil, given as a negative radius so it never spreads a flood's plume.
        let creek_boils = world
            .get_resource::<crate::creeks::CreekRibbons>()
            .map(|r| r.falls.clone());
        let mut near: Vec<_> = plunges
            .iter()
            .map(|(foot, away, power)| (*foot, *away, boil_radius(*power)))
            .chain(
                creek_boils
                    .iter()
                    .flat_map(|f| f.plunges.iter())
                    .filter(|(foot, ..)| foot.distance(view.origin) < CREEK_BOIL_REACH)
                    .map(|(foot, away, power)| (*foot, *away, -step_boil_radius(*power))),
            )
            .map(|(foot, away, r)| (foot.distance(view.origin), foot, away, r))
            .filter(|(d, ..)| *d < PLUNGE_REACH)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for ((dst, dir), (_, foot, away, radius)) in g
            .plunges
            .iter_mut()
            .zip(g.plunge_dirs.iter_mut())
            .zip(&near)
        {
            *dst = view.relative(*foot).extend(*radius).to_array();
            // The way the water runs on from where it lands, and how fast it lands.
            let way = away.normalize_or_zero();
            *dir = [way.x, way.y, away.length(), 0.0];
        }
        g.counts[3] = near.len().min(MAX_PLUNGES) as u32;
        // How muddy the streams run: their falls' froth goes beige (`flood_froth`).
        let mud = world
            .get_resource::<crate::freshet::Freshet>()
            .map_or(0.0, |f| f.mud);
        // A flood browns the lake round where its falls come in (`crate::freshet`).
        if let Some(f) = world.get_resource::<crate::freshet::Freshet>()
            && f.plume_mud > 0.01
            && f.plume_m > 1.0
        {
            // The nearest mouths; a trickle's plume is smaller than a stream's.
            let mut mouths: Vec<(f64, DVec3, Vec2, f32)> = state
                .flows
                .iter()
                .filter(|sim| sim.visible)
                .flat_map(|sim| sim.falls().mouths.iter().copied())
                .map(|(at, dir, q)| (at.distance(view.origin), at, dir, q))
                .filter(|m| m.0 < PLUNGE_REACH + f.plume_m as f64)
                .collect();
            mouths.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (dst, (_, at, dir, q)) in g.mouths.iter_mut().zip(&mouths) {
                let share = (q / MOUTH_FULL_M3_S).sqrt().clamp(0.3, 1.0);
                let out = (dir * 0.35 * f.plume_m * share).as_dvec2();
                let mid = *at + DVec3::new(out.x, 0.0, out.y);
                *dst = view.relative(mid).extend(share).to_array();
            }
            let n = mouths.len().min(MAX_MOUTHS);
            g.plume = [f.plume_m, f.plume_mud, n as f32, 0.0];
            (g.flood_absorb, g.flood_scatter) = optics_vectors(&crate::freshet::flood_optics());
        }
        g.plume[3] = mud;
        let frame_wind = engine_core::math::Vec2::new(view.wind.x, view.wind.z);
        (g.detail, g.detail2) = gpu.detail.globals(frame_wind);
        let span = tracing::info_span!("water", name = "surface").entered();
        if !view.extra_view {
            gpu.surface.update(
                shared,
                &state.ripples,
                state.shifts,
                view.delta,
                surface_damping,
            );
        }
        // The swash over the beaches, driven by the surface's waves (before shots:
        // `ENGINE_WATER_PLAIN_SHORE=1`).
        if !view.extra_view {
            let foam_life = world
                .get_resource::<crate::body::WaterSettings>()
                .map_or(6.0, |s| s.foam_life_s);
            let ripple_view = gpu.ripple.create_view(&Default::default());
            let current_view = gpu.currents.create_view(&Default::default());
            let bed = state.ripples.swash.as_ref().filter(|_| !plain_shore());
            // The lake whose waves reach the beaches: the one nearest the grid's middle.
            let lake = bed.and_then(|bed| {
                let mid = bed.origin + DVec2::splat((bed.cell * bed.n as f32) as f64 * 0.5);
                state
                    .bodies
                    .iter()
                    .min_by(|a, b| {
                        let d = |b: &crate::state::BodyState| {
                            (DVec2::new(b.center.x, b.center.z) - mid).length_squared()
                        };
                        d(a).total_cmp(&d(b))
                    })
                    .map(|b| (b, DVec2::new(b.center.x, b.center.z), &b.waves.waves[..]))
            });
            // Foam on the sea outlasts a lake's: salt keeps its bubbles from merging, so they
            // stay small and burst slowly (Monahan & Zietlow 1969 on whitecaps in salt and
            // fresh water). A body with swell is a sea.
            let salt = lake.is_some_and(|(b, ..)| b.body.waves.swell_height_m > 0.0);
            let foam_life = if salt { foam_life * 1.8 } else { foam_life };
            let lake = lake.map(|(_, at, waves)| (at, waves));
            gpu.swash.update(
                shared,
                bed,
                &gpu.surface,
                (r.origin, r.cell, r.n),
                (&ripple_view, &current_view),
                lake,
                &state.ripples.swash_link,
                view.delta,
                foam_life,
            );
            if gpu.swash_generation != gpu.swash.generation() {
                gpu.swash_generation = gpu.swash.generation();
                gpu.group1.clear();
            }
            // What is breaking throws spray (drawn with the falls' cards the frame after).
            let surf = gpu.swash.surf().clone();
            let shed = gpu.swash.shed().clone();
            for burst in state.held.take_bursts() {
                gpu.spray.burst(&burst);
            }
            gpu.spray.step(&surf, &shed, view.origin, view.delta);
        }
        self.fine_tiles = 0;
        if let Some(f) = gpu.swash.frame() {
            let rel = view.relative(DVec3::new(f.origin.x, f.datum, f.origin.y));
            // (2: with fine tiles over its curling waves.)
            let fine = f.cell <= FINE_MOST_CELL_M;
            self.fine_tiles = if fine {
                let side = (f.size / FINE_TILE_M).ceil() as u32;
                (side * side).min(0xffff)
            } else {
                0
            };
            g.swash = [rel.x, rel.z, f.size, if fine { 2.0 } else { 1.0 }];
            let debug = if swash_debug() { 1.0 } else { 0.0 };
            g.swash2 = [rel.y, f.cell, debug, 0.0];
        }
        g.swash2[3] = if reflect_debug() { 1.0 } else { 0.0 };
        // The ripples' heights come from the dispersive surface while it runs.
        g.detail[3] = if gpu.surface.drawn() { 1.0 } else { 0.0 };
        if let Some((corner, size)) = gpu.surface.coarse_drawn() {
            let rel = view.relative(DVec3::new(corner.x, 0.0, corner.y));
            g.coarse = [rel.x, rel.z, size, 1.0];
        }
        // -2: no shelter at all (`WaterSettings::wind_shelter` off), not even slicks.
        let sheltering = world
            .get_resource::<crate::body::WaterSettings>()
            .is_none_or(|s| s.wind_shelter);
        g.shelter = [0.0, 0.0, 1.0, if sheltering { -1.0 } else { -2.0 }];
        let per_vertex = world
            .get_resource::<crate::body::WaterSettings>()
            .is_some_and(|s| s.vertex_sky_and_fog);
        // The calm bodies' reflections through the frame's rays (`trial_cut_more::RAY_WATER`):
        // the waves a body may have for them, as for the lake mirror (fs_body's `use_rays`).
        let straight = world
            .get_resource::<crate::body::WaterSettings>()
            .is_some_and(|s| !s.bent_view);
        g.cheaper = [
            if per_vertex { 1.0 } else { 0.0 },
            crate::mirror::MAX_WAVES_M,
            if straight { 1.0 } else { 0.0 },
            0.0,
        ];
        // The drains pouring in round the camera, and what each kind of waste looks like.
        // (The looks always: the foam's dye reads them even where no drain pours, and zeros
        // made every patch of foam NaN, drawn black, on water without a drain near.)
        for (i, w) in crate::outfall::Waste::ALL.iter().enumerate() {
            (g.waste_absorb[i], g.waste_scatter[i]) = optics_vectors(&w.optics());
        }
        if let Some(outfalls) = world.get_resource::<crate::outfall::Outfalls>() {
            for ((dst, dir), n) in g
                .outfalls
                .iter_mut()
                .zip(g.outfall_dirs.iter_mut())
                .zip(&outfalls.near)
            {
                *dst = view.relative(n.at).extend(n.outfall.plume_m()).to_array();
                *dir = [
                    n.out.x,
                    n.out.y,
                    n.outfall.waste.index() as f32,
                    n.outfall.boil_m(),
                ];
            }
            let count = outfalls.near.len().min(MAX_OUTFALLS);
            g.outfall_n = [count as f32, 0.0, 0.0, 0.0];
        }
        if !view.extra_view {
            let calm = self.bodies.iter().filter(|d| d.calm).count();
            self.ray_water = calm > 0 && engine_render::ray_scene::water_wanted(settings, shared);
            if self.ray_water && gpu.body_rays.is_none() {
                (gpu.body_rays, gpu.fine_rays) = Self::body_rays(shared, gpu).unzip();
            }
            self.ray_water &= gpu.body_rays.is_some();
            out.set("water.ray", if self.ray_water { 1.0 } else { 0.0 });
            out.set(
                "water.ray_bodies",
                if self.ray_water { calm as f64 } else { 0.0 },
            );
        }
        g.gather = [0.0, 0.0, 1.0, -1.0];
        g.gather_far = [0.0, 0.0, 1.0, 0.0];
        if let (Some((corner, cell)), Some(slot)) = (gather_place, gather_slot) {
            let rel = view.relative(DVec3::new(corner.x, 0.0, corner.y));
            g.gather = [
                rel.x,
                rel.z,
                cell * crate::gather::GATHER_N as f32,
                slot as f32,
            ];
            if let Some((corner, cell)) = far_place {
                let rel = view.relative(DVec3::new(corner.x, 0.0, corner.y));
                g.gather_far = [rel.x, rel.z, cell * crate::gather::GATHER_N as f32, 1.0];
            }
        }
        if let (Some((corner, cell)), Some(slot)) = (shelter_place, shelter_slot) {
            let rel = view.relative(DVec3::new(corner.x, 0.0, corner.y));
            g.shelter = [
                rel.x,
                rel.z,
                cell * crate::shelter::MASK_N as f32,
                slot as f32,
            ];
        }
        g.mirror = [1.0, 1.0, 1.0, -1.0];
        if let (Some(picture), Some(slot)) = (&picture, mirror_slot) {
            g.mirror_vp = picture.view_proj_from(view.origin).to_cols_array_2d();
            g.mirror = [
                view.exposure / picture.exposure.max(1e-12),
                picture.near,
                picture.mips as f32,
                slot as f32,
            ];
            g.mirror2 = view
                .relative(picture.origin)
                .extend((picture.plane_point.y - view.origin.y) as f32)
                .to_array();
            self.mirror = Some((picture.color.clone(), picture.depth.clone()));
        }
        if let Some((slot, level, split)) = under {
            let b = &uniform.bodies[slot];
            g.rain[2] = slot as f32;
            g.rain[3] = level.max(0.0);
            g.under = b.absorb;
            g.under2 = [b.scatter[0], b.scatter[1], b.scatter[2], level];
            self.underwater = true;
            self.split = split;
            if !view.extra_view {
                self.lens_water = Some((b.absorb, b.scatter, cam.y + level as f64));
            }
        }
        // The lens: wet for a while after the camera comes up.
        if !view.extra_view && !plain_waterline() {
            self.lens.step(
                under.map_or(-1.0, |(_, level, _)| level),
                view.delta,
                !view.history_valid,
            );
            let wet = self.lens.wetness();
            if wet > 0.0 {
                if under.is_none()
                    && let Some((absorb, scatter, level)) = self.lens_water
                {
                    g.under = absorb;
                    g.under2 = [scatter[0], scatter[1], scatter[2], (level - cam.y) as f32];
                }
                g.waterline[2] = wet;
                g.waterline[3] = self.lens.since();
                self.lens_on = true;
            }
        }
        self.lens_on |= self.split;
        g.waterline[0] = if self.split { 1.0 } else { 0.0 };
        g.waterline[1] = waterline::DOME_M;
        g.waterline2 = [
            waterline::DOME_M * view.fov_y / view.height.max(1) as f32,
            self.lens.seed(),
            0.0,
            0.0,
        ];
        drop(span);
        let span = tracing::info_span!("water", name = "falls upload").entered();
        let creek_falls = world
            .get_resource::<crate::creeks::CreekRibbons>()
            .map(|r| r.falls.clone());
        // Threads of storm water down the cliffs (`crate::runoff`).
        let storm_falls = world
            .get_resource::<crate::runoff::StormRunoff>()
            .map(|r| r.falls.clone());
        // Drains pouring into the water (`crate::outfall`).
        let pour_falls = world
            .get_resource::<crate::outfall::Outfalls>()
            .map(|o| o.falls.clone());
        let extra: Vec<&crate::flow::Falls> = [
            creek_falls.as_deref(),
            storm_falls.as_deref(),
            pour_falls.as_deref(),
        ]
        .into_iter()
        .flatten()
        .filter(|f| !f.lips.is_empty())
        .collect();
        let feet = storm_falls
            .as_deref()
            .map_or(&[][..], |f| f.plunges.as_slice());
        g.falls = Self::upload_falls(gpu, shared, &state, view, &plunges, &extra, feet);
        if !view.extra_view {
            // The same falls' curtains in the ray scene while there is one (`ray::WaterRays::
            // take_falls`): every visible flow's, the creeks' pour-overs and the storm's threads.
            let sources = engine_render::ray_scene::wanted(settings, shared)
                .then(|| {
                    state
                        .flows
                        .iter()
                        .filter(|sim| sim.visible)
                        .map(|sim| (ray::flow_falls(sim.entity), sim.falls_shared()))
                        .chain(creek_falls.iter().map(|f| (ray::CREEK_FALLS, f)))
                        .chain(storm_falls.iter().map(|f| (ray::STORM_FALLS, f)))
                })
                .into_iter()
                .flatten();
            self.rays.take_falls(sources, state.shifts, ray::froth(mud));
        }
        drop(span);
        let span = tracing::info_span!("water", name = "uniform").entered();
        uniform.g = g;
        shared
            .queue
            .write_buffer(&gpu.uniform, 0, bytemuck::bytes_of(&uniform));

        drop(span);
        let span = tracing::info_span!("water", name = "ripple upload").entered();
        let heights = !gpu.surface.drawn();
        if !view.extra_view {
            Self::upload_ripples(gpu, shared, &state, heights);
            Self::upload_trail(gpu, shared, &state.ripples.trail);
        }
        drop(span);
        let span = tracing::info_span!("water", name = "flow upload").entered();
        let spate = world
            .get_resource::<crate::freshet::Freshet>()
            .map_or(0.0, |f| f.spate());
        Self::upload_flows(gpu, shared, &state, view, spate);
        let creek_triangles = Self::upload_creeks(gpu, shared, world, view);
        drop(span);

        // Stats.
        let flows = gpu.flows.iter().filter(|f| f.drawn);
        self.stats.draw_calls = self.bodies.iter().map(BodyDraw::draws).sum::<u32>()
            + flows.clone().count() as u32
            + puddles_on as u32
            + self.underwater as u32
            + self.lens_on as u32
            + (gpu.fall_count > 0) as u32
            + !gpu.body_segs.is_empty() as u32
            + gpu.creeks.drawn as u32;
        self.stats.instances = self.bodies.len() as u32;
        self.stats.triangles = self.bodies.iter().map(|d| d.triangles()).sum::<u64>()
            + flows.map(|f| f.index_count as u64 / 3).sum::<u64>()
            + gpu.fall_count as u64 / 3
            + creek_triangles as u64
            + gpu
                .body_segs
                .iter()
                .map(|s| s.misc[2] as u64 * 2)
                .sum::<u64>()
            + if puddles_on {
                ((PUDDLE_N - 1) * (PUDDLE_N - 1) * 2) as u64
            } else {
                0
            };
        self.puddles.wet = puddles_on;
    }

    fn compute(&mut self, encoder: &mut wgpu::CommandEncoder, ctx: &FrameContext) {
        let Some(gpu) = &mut self.gpu else {
            return;
        };
        if !self.extra_view {
            gpu.detail.dispatch(encoder);
            gpu.surface.dispatch(encoder);
            gpu.swash.dispatch(encoder);
        }
        // Built again only when what it binds is made anew: the scene copies on resize and per
        // view, the mirror's picture, the ripple textures when the grid changes size (which
        // clears them all).
        let (mirror, mirror_depth) = self.mirror.as_ref().unwrap_or(&gpu.no_mirror);
        let key: Group1Key = [
            ctx.scene_color_copy.clone(),
            ctx.scene_depth_copy.clone(),
            mirror.clone(),
            mirror_depth.clone(),
        ];
        if let Some(i) = gpu.group1.iter().position(|(k, _)| *k == key) {
            gpu.group1_now = i;
            return;
        }
        let ripple = gpu.ripple.create_view(&Default::default());
        let currents = gpu.currents.create_view(&Default::default());
        let puddle = gpu.puddle_tex.create_view(&Default::default());
        let shelter = gpu.shelter.create_view(&Default::default());
        let trail = gpu.trail.create_view(&Default::default());
        let group = ctx
            .gpu
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("water"),
                layout: &gpu.group1_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: gpu.uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&ripple),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(ctx.scene_color_copy),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(ctx.scene_depth_copy),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&puddle),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(&currents),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: wgpu::BindingResource::TextureView(&gpu.detail.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: wgpu::BindingResource::TextureView(gpu.surface.view()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 8,
                        resource: wgpu::BindingResource::TextureView(gpu.surface.coarse_view()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 9,
                        resource: wgpu::BindingResource::TextureView(mirror),
                    },
                    wgpu::BindGroupEntry {
                        binding: 10,
                        resource: wgpu::BindingResource::TextureView(mirror_depth),
                    },
                    wgpu::BindGroupEntry {
                        binding: 11,
                        resource: wgpu::BindingResource::TextureView(&shelter),
                    },
                    wgpu::BindGroupEntry {
                        binding: 12,
                        resource: wgpu::BindingResource::TextureView(gpu.swash.view_a()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 13,
                        resource: wgpu::BindingResource::TextureView(gpu.swash.view_b()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 14,
                        resource: wgpu::BindingResource::TextureView(&trail),
                    },
                    wgpu::BindGroupEntry {
                        binding: 15,
                        resource: wgpu::BindingResource::TextureView(gpu.swash.view_c()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 16,
                        resource: wgpu::BindingResource::TextureView(gpu.swash.view_d()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 17,
                        resource: wgpu::BindingResource::TextureView(gpu.swash.view_e()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 18,
                        resource: wgpu::BindingResource::TextureView(gpu.swash.view_f()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 19,
                        resource: wgpu::BindingResource::TextureView(gpu.swash.view_t()),
                    },
                ],
            });
        // A few views at most (the main one, a mirror's, a portal's): drop the oldest.
        if gpu.group1.len() >= 4 {
            gpu.group1.remove(0);
        }
        gpu.group1.push((key, group));
        gpu.group1_now = gpu.group1.len() - 1;
    }

    fn draw(&self, phase: RenderPhase, pass: &mut wgpu::RenderPass<'_>, ctx: &FrameContext) {
        if phase != RenderPhase::Transparent {
            return;
        }
        let Some(gpu) = &self.gpu else {
            return;
        };
        let Some((_, group1)) = gpu.group1.get(gpu.group1_now) else {
            return;
        };
        pass.set_bind_group(1, group1, &[]);
        // At the waterline the sand goes on first: the underwater pass covers it where the
        // screen is under the water.
        if gpu.swash.frame().is_some() && (!self.underwater || self.split) {
            pass.set_pipeline(&gpu.sand);
            pass.draw(0..3, 0..1);
        }
        if self.underwater {
            pass.set_pipeline(&gpu.under);
            pass.draw(0..3, 0..1);
        }
        if self.puddles.wet {
            pass.set_pipeline(&gpu.puddle);
            pass.set_index_buffer(gpu.puddle_index.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..(PUDDLE_N - 1) * (PUDDLE_N - 1) * 6, 0, 0..1);
        }
        if gpu.flows.iter().any(|f| f.drawn) {
            pass.set_pipeline(&gpu.flow);
            for f in gpu.flows.iter().filter(|f| f.drawn) {
                pass.set_bind_group(2, &f.group, &[]);
                pass.set_index_buffer(f.index.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..f.index_count, 0, 0..1);
            }
        }
        if let (true, Some(v), Some(i)) =
            (gpu.creeks.drawn, &gpu.creeks.vertices, &gpu.creeks.indices)
        {
            pass.set_pipeline(&gpu.creeks.pipeline);
            pass.set_bind_group(2, &gpu.creeks.group, &[]);
            pass.set_vertex_buffer(0, v.slice(..));
            pass.set_index_buffer(i.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..gpu.creeks.index_count, 0, 0..1);
        }
        if !self.bodies.is_empty() {
            // The calm bodies' reflections through the frame's rays (`trial_cut_more::RAY_WATER`,
            // main view only): the scene's group at 3, set once and after every group 1 and 2 of
            // this draw. A lower group set after it, or a switch between the two pipelines,
            // binds it again: one more walk of the scene's instances at submit.
            let traced = match ctx
                .ray_group
                .filter(|_| self.ray_water)
                .zip(gpu.body_rays.as_ref())
            {
                Some((group, rays)) => {
                    pass.set_pipeline(rays);
                    pass.set_bind_group(3, group, &[]);
                    true
                }
                None => {
                    pass.set_pipeline(&gpu.body);
                    false
                }
            };
            pass.set_index_buffer(gpu.grid_index.slice(..), wgpu::IndexFormat::Uint32);
            for (i, d) in self.bodies.iter().enumerate() {
                for (sector, &(first, last)) in d.sectors.iter().enumerate() {
                    if first < last {
                        let indices = sector_indices(sector as u32, first, last);
                        pass.draw_indexed(indices, 0, i as u32..i as u32 + 1);
                    }
                }
            }
            // The fine tiles over the swash's curling waves, for every body (a tile is
            // nothing but where a body's own swash has a front: `vs_fine`).
            if self.fine_tiles > 0 {
                match gpu.fine_rays.as_ref().filter(|_| traced) {
                    Some(rays) => pass.set_pipeline(rays),
                    None => pass.set_pipeline(&gpu.fine),
                }
                pass.set_index_buffer(gpu.fine_index.slice(..), wgpu::IndexFormat::Uint32);
                for (i, b) in self.bodies.iter().enumerate() {
                    // (Not for a lake without a swash, nor for one out of sight.)
                    if !b.swash || b.draws() == 0 {
                        continue;
                    }
                    let i = i as u32;
                    pass.draw_indexed(
                        0..FINE_N * FINE_N * 6,
                        0,
                        i << 16..(i << 16) + self.fine_tiles,
                    );
                }
            }
        }
        if gpu.fall_count > 0 {
            pass.set_pipeline(&gpu.falls);
            pass.set_vertex_buffer(0, gpu.fall_buffer.slice(..));
            // Two instances: the second is a sheet behind each falling curtain (`vs_falls`).
            pass.draw(0..gpu.fall_count, 0..2);
        }
        if !gpu.body_segs.is_empty() {
            // Each instance a stretch of a jet, up to `BODY_PER_SEG` clumps down it; the
            // far ones, thinned, up to `BODY_FEW`.
            pass.set_pipeline(&gpu.fall_body);
            pass.set_vertex_buffer(0, gpu.body_buffer.slice(..));
            let (split, len) = (gpu.body_split as u32, gpu.body_segs.len() as u32);
            if split > 0 {
                pass.draw(0..BODY_PER_SEG * 6, 0..split);
            }
            if len > split {
                pass.draw(0..BODY_FEW * 6, split..len);
            }
        }
        if self.lens_on {
            pass.set_pipeline(&gpu.lens);
            pass.draw(0..3, 0..1);
        }
    }

    fn needs_scene_copy(&self) -> bool {
        !self.bodies.is_empty()
            || self.lens_on
            || self.puddles.wet
            || self.gpu.as_ref().is_some_and(|g| {
                g.fall_count > 0
                    || g.flows.iter().any(|f| f.drawn)
                    || g.creeks.drawn
                    || g.swash.frame().is_some()
            })
    }

    fn stats(&self) -> FeatureStats {
        self.stats
    }

    fn describe(&self) -> serde_json::Value {
        serde_json::json!({
            "bodies": self.bodies.len(),
            "bands": self.bodies.iter().map(|d| d.last_band - d.first_band).collect::<Vec<_>>(),
            "underwater": self.underwater,
            "puddles": self.puddles.wet,
            "flows": self.gpu.as_ref().map_or(0, |g| g.flows.iter().filter(|f| f.drawn).count()),
            "fall_triangles": self.gpu.as_ref().map_or(0, |g| g.fall_count / 3),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_validates() {
        // With the reflection ray's stub (every pipeline) and with the traced ray (the bodies'
        // `body_rays`).
        for traced in [
            None,
            Some(wgpu::DeviceType::DiscreteGpu),
            Some(wgpu::DeviceType::Cpu),
        ] {
            let code =
                engine_render::features::compose_shader(&with_reflection_ray(traced, SHADER), true);
            engine_render::features::validate_wgsl("water", &code)
                .unwrap_or_else(|e| panic!("traced {traced:?}: {e}"));
        }
    }

    #[test]
    fn uniform_layout_matches_the_shader() {
        // WGSL: Globals 10 vec4 + 4 showers + 16 plunges + the mirror's matrix and 2 vec4 +
        // the shelter mask's and the gather fields' 3 + the swash's 2 + the waterline's 2 + the trail's + the falls' +
        // the plume's 3 + mouths + plunges' ways + `cheaper` + the drains' 2 each, their count
        // and each waste's 2; GpuBody 11 vec4
        // + 24 waves of 2 vec4.
        assert_eq!(
            std::mem::size_of::<Globals>(),
            (10 + 4
                + MAX_PLUNGES
                + 4
                + 2
                + 3
                + 2
                + 2
                + 1
                + 1
                + 3
                + MAX_MOUTHS
                + MAX_PLUNGES
                + 1
                + 2 * MAX_OUTFALLS
                + 1
                + 2 * WASTES)
                * 16
        );
        assert_eq!(std::mem::size_of::<GpuBody>(), (12 + MAX_WAVES * 2) * 16);
        assert_eq!(
            std::mem::size_of::<WaterUniform>(),
            std::mem::size_of::<Globals>() + MAX_BODIES * std::mem::size_of::<GpuBody>()
        );
        assert_eq!(std::mem::size_of::<FlowUniform>(), 5 * 16);
    }

    #[test]
    fn rings_cover_the_requested_radius() {
        let alpha = TAU / SEGMENTS as f64;
        // From the finest inner spacing (the camera at the water) and from a coarse one
        // (high over it, where the rings spread fast from the first).
        for s0 in [0.02, 0.05, 2.0] {
            let k0 = far_ring(s0, alpha);
            for r in [0.5, 10.0, 59.0, 61.0, 300.0, 20_000.0] {
                let i = ring_at(r, s0, alpha, k0);
                assert!((ring_radius(i, s0, alpha, k0) - r).abs() < 1e-6 * r.max(1.0));
            }
            assert!(ring_radius(MAX_RINGS as f64, s0, alpha, k0) > OCEAN_REACH);
        }
        // Square cells out to 60 m: the rings there as far apart as the points round them.
        let k0 = far_ring(0.02, alpha);
        let gap = |i: f64| ring_radius(i + 1.0, 0.02, alpha, k0) - ring_radius(i, 0.02, alpha, k0);
        let at = ring_at(30.0, 0.02, alpha, k0).floor();
        assert!((gap(at) / (30.0 * alpha) - 1.0).abs() < 0.1);
        assert!((55.0..70.0).contains(&ring_radius(k0, 0.02, alpha, k0)));
    }

    #[test]
    fn a_view_along_the_water_draws_the_sectors_ahead_of_it_and_one_from_above_all() {
        let alpha = TAU / SEGMENTS as f64;
        let rings = |s0: f64| Rings {
            s0,
            alpha,
            k0: far_ring(s0, alpha),
        };
        let proj =
            engine_render::frame::perspective_infinite_reverse(60f32.to_radians(), 16.0 / 9.0, 0.1);
        // The view looking along `forward` (rows: right, up, back).
        let look = |forward: Vec3, up: Vec3| {
            let f = forward.normalize();
            let r = f.cross(up).normalize();
            let u = r.cross(f);
            Mat4::from_cols(r.extend(0.0), u.extend(0.0), (-f).extend(0.0), Vec4::W).transpose()
        };
        // 1.7 m over a lake 500 m across, looking along +x (angle 0 of the rings).
        let near = rings(0.02);
        let last = ring_at(500.0, near.s0, alpha, near.k0).ceil() as u32;
        let ahead = proj * look(Vec3::X, Vec3::Y);
        let seen = sector_bands(ahead, -1.7, near, (0, last), (0.3, 0.2));
        // Ahead: from where the picture's lower edge meets the water, 3 m out, to the far side.
        let start = ring_at(3.0, near.s0, alpha, near.k0) as u32;
        let whole = |k: u32| seen[k as usize].0 <= start && seen[k as usize].1 == last;
        assert!(whole(0) && whole(SECTORS - 1), "{seen:?}");
        // Behind and beside the camera only the water at its feet, if any.
        let feet = ring_at(1.0, near.s0, alpha, near.k0).ceil() as u32 + 1;
        for k in SECTORS / 4..3 * SECTORS / 4 {
            assert!(seen[k as usize].1 <= feet, "sector {k}: {seen:?}");
        }
        let drawn: u32 = seen.iter().map(|(a, b)| b.saturating_sub(*a)).sum();
        assert!(
            drawn < last * SECTORS * 4 / 10,
            "{drawn} of {}",
            last * SECTORS
        );
        // Every point of the rings that is in the picture, moved as far as the waves may, is
        // in a band that is drawn.
        let step = std::f32::consts::TAU / SEGMENTS as f32;
        for seg in 0..SEGMENTS {
            for ring in (0..last).step_by(7) {
                let r = ring_radius(ring as f64, near.s0, alpha, near.k0) as f32;
                let a = (seg as f32 + 0.5 * (ring % 2) as f32) * step;
                let rest = Vec3::new(a.cos() * r, -1.7, a.sin() * r);
                for moved in [Vec3::ZERO, Vec3::Y * 0.2, Vec3::X * 0.3, Vec3::Z * -0.3] {
                    let clip = ahead * (rest + moved).extend(1.0);
                    let inside = clip.w > 0.0 && clip.x.abs() <= clip.w && clip.y.abs() <= clip.w;
                    let (a, b) = seen[(seg / SECTOR_SEGMENTS) as usize];
                    assert!(
                        !inside || (a <= ring && ring < b),
                        "segment {seg} ring {ring}"
                    );
                }
            }
        }
        // Looking straight down from 50 m: the whole circle.
        let high = rings(0.625);
        let last = ring_at(500.0, high.s0, alpha, high.k0).ceil() as u32;
        let down = proj * look(-Vec3::Y, Vec3::X);
        let seen = sector_bands(down, -50.0, high, (0, last), (0.3, 0.2));
        assert!(seen.iter().all(|(a, b)| a < b), "{seen:?}");
        // Looking up at the sky from the beach: nothing.
        let up = proj * look(Vec3::new(1.0, 1.0, 0.0), Vec3::Y);
        let seen = sector_bands(up, -1.7, near, (0, last), (0.3, 0.2));
        assert!(seen.iter().all(|(a, b)| a >= b), "{seen:?}");
    }

    #[test]
    fn a_storm_thread_stays_a_thin_line_and_a_river_still_spreads() {
        let thread = crate::flow::Lip {
            top: DVec3::ZERO,
            dir: Vec2::X,
            speed: 0.8,
            q: 0.08,
            drop: 30.0,
            width: 0.3,
            launch: 0.0,
            turbulence: 0.1,
        };
        // A few litres a second down a 30 m cliff: its spray stays within half a meter of it.
        assert!(
            jet_spread(&thread, 30.0) < 0.5,
            "{}",
            jet_spread(&thread, 30.0)
        );
        // A river's falls spread as before, meters wide by its foot.
        let river = crate::flow::Lip {
            q: 1.0,
            width: 12.0,
            speed: 2.0,
            ..thread
        };
        let h0: f32 = 4.0 / (2.0 * 9.81);
        let free = 2.0 * 1.07 * 0.1 * h0.sqrt() * ((h0 + 30.0f32).sqrt() - h0.sqrt())
            + 0.12 * (30.0 - 0.5 * river.break_up()).max(0.0);
        assert!((jet_spread(&river, 30.0) - free).abs() < 1e-5 && free > 2.0);
    }

    #[test]
    fn a_curtain_falls_from_its_lip_to_its_foot() {
        let lip = crate::flow::Lip {
            top: DVec3::new(10.0, 9.0, 0.0),
            dir: Vec2::X,
            speed: 2.0,
            q: 0.2,
            drop: 8.0,
            width: 0.75,
            launch: 0.0,
            turbulence: 0.18,
        };
        // Its free-fall arc down 8.4 m (as `FlowSim::fall_path` gives it, evenly in time here).
        let t_end = (2.0 * 8.4f32 / 9.81).sqrt();
        let path: Vec<crate::flow::FallPoint> = (0..=FALL_SEGMENTS)
            .map(|k| {
                let t = t_end * k as f32 / FALL_SEGMENTS as f32;
                crate::flow::FallPoint {
                    pos: lip.top + DVec3::new(2.0 * t as f64, -0.5 * 9.81 * (t * t) as f64, 0.0),
                    vel: Vec3::new(2.0, -9.81 * t, 0.0),
                    t,
                    rock: Vec3::ZERO,
                }
            })
            .collect();
        let (mut v, mut wet, mut body) = (Vec::new(), Vec::new(), Vec::new());
        let camera = DVec3::new(9.0, 7.0, -3.0);
        fall_strip(
            &lip,
            &path,
            [false, true],
            0.0,
            |p| (p - camera).as_vec3(),
            &mut v,
            &mut wet,
            &mut body,
        );
        // Falling free it wets no rock.
        assert!(wet.is_empty());
        // Its aerated body rides down it end to end (from where its turbulence starts tearing
        // its surface), with more clumps once it has broken up; all fray toward the -across
        // side.
        assert!(
            body.len() > FALL_SEGMENTS / 2 && body.len() <= FALL_SEGMENTS,
            "{}",
            body.len()
        );
        for pair in body.windows(2) {
            assert_eq!(pair[0].p1, pair[1].p0);
        }
        let (top, foot) = (body.first().unwrap(), body.last().unwrap());
        assert!(
            foot.misc[2] > top.misc[2] * 1.5,
            "{} {}",
            top.misc[2],
            foot.misc[2]
        );
        assert!(
            body.iter()
                .all(|s| s.foot[2] == 2.0 && s.misc[2] <= BODY_PER_SEG as f32)
        );
        assert!((foot.foot[0] - (path.last().unwrap().pos - camera).y as f32).abs() < 1e-4);
        // The core (from a little before the brink), and the spray in front of and behind it.
        assert_eq!(v.len(), (FALL_SEGMENTS + 1) * 6 + FALL_SEGMENTS * 6 * 2);
        let (core, shells): (Vec<FallVertex>, Vec<FallVertex>) =
            v.iter().partition(|f| f.uv_speed[3] == 0.0);
        assert_eq!(core.len(), (FALL_SEGMENTS + 1) * 6);
        assert!(shells.iter().all(|f| f.uv_speed[3] == SHELL_KIND));
        // Only the end no other lip continues frays.
        assert!(
            v.iter()
                .all(|f| f.edge[0] == if f.across_side[3] < 0.0 { 1.0 } else { 0.0 })
        );
        let pos = |f: &FallVertex| Vec3::from_slice(&f.rel_q[..3]);
        // The spray spreads wider than the core as the jet falls (`jet_spread`), and stands
        // off it to both sides.
        let width = |set: &[FallVertex]| {
            set.iter()
                .filter(|f| f.normal_frac[3] == 1.0)
                .map(|f| pos(f).z)
                .fold((f32::MAX, f32::MIN), |(lo, hi), z| (lo.min(z), hi.max(z)))
        };
        let (c, s) = (width(&core), width(&shells));
        assert!(s.1 - s.0 > c.1 - c.0 + 0.2, "core {c:?}, spray {s:?}");
        let v = core;
        // Starts just short of the lip, the water level with it rolling over it, a strip as
        // wide as the lip (a little more, to overlap).
        let first = &v[0];
        assert!(first.normal_frac[3] == 0.0 && first.normal_frac[1] > 0.99);
        assert!(first.uv_speed[1] < 0.0);
        let start = Vec3::new(1.0 - APPROACH_M, 2.015, 3.0 - 0.75 * 0.66);
        assert!((pos(first) - start).length() < 1e-4, "{}", pos(first));
        let brink = v.iter().find(|f| f.uv_speed[1] == 0.0).unwrap();
        assert!((pos(brink) - Vec3::new(1.0, 2.0, 3.0 - 0.75 * 0.66)).length() < 1e-4);
        // Ends where it lands, having carried on outward on its arc.
        let last = v
            .iter()
            .max_by(|a, b| a.normal_frac[3].total_cmp(&b.normal_frac[3]));
        let end = pos(last.unwrap());
        assert!((end.y - (2.0 - 8.4)).abs() < 1e-3, "{end}");
        let t = (2.0 * 8.4f32 / 9.81).sqrt();
        assert!((end.x - (1.0 + 2.0 * t)).abs() < 1e-3, "{end}");
        // Every triangle faces outward or up, never into the cliff, and is wound so its front
        // face is that side.
        for f in &v {
            let n = Vec3::from_slice(&f.normal_frac[..3]);
            assert!(n.x >= -1e-4 && (n.length() - 1.0).abs() < 1e-3, "{n}");
        }
        for tri in v.chunks(3) {
            let [a, b, c] = [pos(&tri[0]), pos(&tri[1]), pos(&tri[2])];
            let n = Vec3::from_slice(&tri[0].normal_frac[..3]);
            assert!((b - a).cross(c - a).dot(n) > 0.0);
        }
    }

    #[test]
    fn a_sheet_sliding_down_rock_wets_a_wider_band_of_it() {
        let lip = crate::flow::Lip {
            top: DVec3::new(0.0, 5.0, 0.0),
            dir: Vec2::X,
            speed: 1.0,
            q: 0.05,
            drop: 4.0,
            width: 0.5,
            launch: 0.0,
            turbulence: 0.18,
        };
        // Down a 60° slab facing +x.
        let rock = Vec3::new(0.866, 0.5, 0.0);
        let path: Vec<crate::flow::FallPoint> = (0..=FALL_SEGMENTS)
            .map(|k| {
                let s = 8.0 * k as f32 / FALL_SEGMENTS as f32;
                crate::flow::FallPoint {
                    pos: lip.top + DVec3::new(0.5 * s as f64, -0.866 * s as f64 * 0.577, 0.0),
                    vel: Vec3::new(1.0, -1.7, 0.0),
                    t: 0.2 * k as f32,
                    rock: if k == 0 { Vec3::ZERO } else { rock },
                }
            })
            .collect();
        let (mut v, mut wet, mut body) = (Vec::new(), Vec::new(), Vec::new());
        fall_strip(
            &lip,
            &path,
            [true, true],
            0.0,
            |p| p.as_vec3(),
            &mut v,
            &mut wet,
            &mut body,
        );
        // The white water tumbling down it is marked as on rock (it lies over the sheet).
        assert!(body.iter().skip(1).all(|s| s.foot[2] == 1.0));
        assert_eq!(wet.len(), (FALL_SEGMENTS - 1) * 6);
        assert!(
            wet.iter()
                .all(|f| f.uv_speed[3] == WET_KIND && f.edge[0] == 0.0)
        );
        let half = |set: &[FallVertex], at: f32| {
            set.iter()
                .filter(|f| f.normal_frac[3] == at)
                .map(|f| f.rel_q[2].abs())
                .fold(0.0f32, f32::max)
        };
        let sheet: Vec<_> = v
            .iter()
            .copied()
            .filter(|f| f.uv_speed[3] == ROCK_KIND)
            .collect();
        assert!(half(&wet, 1.0) > half(&sheet, 1.0) + 0.2);
        // Under the sheet, on the rock side of it.
        let (w, c) = (wet.last().unwrap(), sheet.last().unwrap());
        let d = Vec3::from_slice(&c.rel_q[..3]) - Vec3::from_slice(&w.rel_q[..3]);
        assert!(d.dot(rock) > 0.005, "{d}");
    }

    #[test]
    fn spray_clouds_face_the_camera_over_the_foot() {
        let (right, up) = (Vec3::X, Vec3::Y);
        let mut v = Vec::new();
        let foot = Vec3::new(0.0, -5.0, -20.0);
        // A small stream falling 8 m (0.2 m³/s): about 16 kW.
        mist_puff(
            DVec3::new(3.0, 1.0, 4.0),
            foot,
            16_000.0,
            Vec2::ZERO,
            right,
            up,
            &mut v,
        );
        // The cloud on the pool and two layers of plume over it, each rising and spreading,
        // each a cluster of three puffs: a big one over the foot and smaller ones either side.
        assert_eq!(v.len(), 3 * 3 * 6);
        let pos = |f: &FallVertex| Vec3::from_slice(&f.rel_q[..3]);
        let center = |puff: &[FallVertex]| puff.iter().map(pos).sum::<Vec3>() / 6.0;
        let mut below = (foot.y, 0.0);
        for layer in v.chunks(18) {
            let (main, left, right_puff) = (&layer[..6], &layer[6..12], &layer[12..]);
            let (c, radius) = (center(main), main[0].normal_frac[2]);
            assert!(c.y > below.0 && radius > below.1, "{c} {radius}");
            assert!((c.with_y(0.0) - foot.with_y(0.0)).length() < 1e-4);
            assert!(center(left).x < c.x && center(right_puff).x > c.x);
            assert!(left[0].normal_frac[2] < radius && right_puff[0].normal_frac[2] < radius);
            below = (c.y, radius);
        }
        let radius = v[0].normal_frac[2];
        assert!((1.2..2.5).contains(&radius), "{radius}");
        for f in &v {
            assert_eq!(f.uv_speed[3], 1.0);
            assert!((pos(f).z - foot.z).abs() < 1e-4, "not facing the camera");
        }
    }

    #[test]
    fn far_streams_refresh_their_water_every_few_frames() {
        assert_eq!(flow_refresh_frames(-5.0), 1, "inside it");
        assert_eq!(flow_refresh_frames(30.0), 1);
        let mut last = 1;
        for gap in [100.0, 500.0, 2000.0] {
            let n = flow_refresh_frames(gap);
            assert!(n >= last && n > 1 && n <= 8, "{gap}: {n}");
            last = n;
        }
    }

    #[test]
    fn far_jets_carry_fewer_larger_clumps_and_the_farthest_none() {
        let seg = |x: f32| FallSeg {
            p0: [x, 10.0, 0.0, 0.0],
            misc: [0.0, 1.0, 40.0, 1.0],
            foot: [0.0, 0.0, 0.0, 1.0],
            ..Zeroable::zeroed()
        };
        let mut segs = vec![seg(400.0), seg(10.0), seg(900.0), seg(150.0)];
        let split = thin_body(&mut segs);
        assert_eq!(segs.len(), 3);
        assert_eq!(split, 2);
        // Near: all of them; further: fewer, each larger by the root, so they cover as much.
        assert_eq!(segs[0].misc[2], 40.0);
        let mid = segs.iter().find(|s| s.p0[0] == 150.0).unwrap();
        assert!(
            mid.misc[2] < 40.0 && mid.misc[2] > BODY_FEW as f32,
            "{:?}",
            mid.misc
        );
        let far = &segs[2];
        assert!(
            far.misc[2] <= BODY_FEW as f32 && far.misc[3] > 2.0,
            "{:?}",
            far.misc
        );
        assert!((far.misc[2] * far.misc[3] * far.misc[3] - 40.0).abs() < 8.0);
    }

    #[test]
    fn a_fall_throws_up_a_splash_out_over_its_pool() {
        let (right, up) = (Vec3::X, Vec3::Y);
        let mut v = Vec::new();
        let foot = Vec3::new(0.0, -5.0, -20.0);
        // The small stream falling 8 m (about 16 kW), landing toward +x.
        let away = Vec2::new(3.0, 0.0);
        splash_crown(
            DVec3::new(3.0, 1.0, 4.0),
            foot,
            16_000.0,
            away,
            right,
            up,
            &mut v,
        );
        // A few more clumps than the least, as it is a small fall.
        assert_eq!(v.len(), (SPLASH_CLUMPS + 3) * 6);
        let reach = boil_radius(16_000.0);
        let mut out = 0.0;
        for clump in v.chunks(6) {
            let f = clump[0];
            assert_eq!(f.uv_speed[3], SPLASH_KIND);
            assert!(
                clump
                    .iter()
                    .all(|c| c.across_side == f.across_side && c.uv_speed == f.uv_speed)
            );
            let center = clump
                .iter()
                .map(|c| Vec3::from_slice(&c.rel_q[..3]))
                .sum::<Vec3>()
                / 6.0;
            // Thrown from the line it lands on, at the pool's surface, facing the camera.
            assert!((center.y - foot.y).abs() < 1e-4 && (center.z - foot.z).abs() < reach);
            assert!(clump.iter().all(|c| (c.rel_q[2] - center.z).abs() < 1e-4));
            // Up tens of centimeters to a meter or so (peak thrown.y * period / 4), back down
            // within about a second, and not past the boil.
            let (thrown, period) = (Vec3::from_slice(&f.across_side[..3]), f.uv_speed[1]);
            let peak = thrown.y * period / 4.0;
            assert!((0.25..1.2).contains(&peak), "{peak}");
            assert!((0.3..1.5).contains(&period), "{period}");
            assert!(thrown.with_y(0.0).length() * period < reach * 0.7);
            out += thrown.x;
        }
        // Out over the pool more than back toward the rock.
        assert!(out > 0.0);
        // A trickle throws up nothing.
        let mut none = Vec::new();
        splash_crown(DVec3::ZERO, foot, 10.0, away, right, up, &mut none);
        assert!(none.is_empty());
    }

    #[test]
    fn grids_face_up() {
        // Positions of a 3×3 vertex grid (x = i, z = j); every triangle's normal points +y.
        // Either diagonal: a valley along +x+z on the second grid flips every quad.
        let valley: Vec<f32> = (0..9)
            .map(|v| ((v % 3) as f32 - (v / 3) as f32).abs())
            .collect();
        for idx in [grid_indices(3, 3, None), grid_indices(3, 3, Some(&valley))] {
            let pos = |v: u32| ((v % 3) as f32, (v / 3) as f32);
            for t in idx.chunks(3) {
                let (a, b, c) = (pos(t[0]), pos(t[1]), pos(t[2]));
                let (u, v) = ((b.0 - a.0, b.1 - a.1), (c.0 - a.0, c.1 - a.1));
                // y of (u × v) with u, v in (x, z): u.z * v.x − u.x * v.z.
                assert!(u.1 * v.0 - u.0 * v.1 > 0.0);
            }
        }
        assert_ne!(grid_indices(3, 3, None), grid_indices(3, 3, Some(&valley)));
    }
}
