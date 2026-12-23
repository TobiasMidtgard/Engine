//! Fixed-step systems: keep bodies, waves, ripples and flowing regions up to date.

use std::hash::{Hash, Hasher};

use bevy_tasks::Task;
use bevy_tasks::futures::check_ready;
use engine_core::tasks::AsyncComputeTaskPool;

use engine_core::math::{DVec2, DVec3, EulerRot, Vec2, Vec3};
use engine_core::prelude::*;
use engine_render::Camera;
use engine_world::{FocusPoints, Ground, SimulationRange, WaterSplash, WindField};

use crate::body::{WaterBed, WaterBody, WaterSettings};
use crate::flow::{FlowBed, FlowRegion, FlowSim, grid_point};
use crate::state::{BedCache, BodyState, SharedWater, WaterState};
use crate::waves::{WaveSet, build_waves};

/// Bookkeeping between steps.
#[derive(Resource, Default)]
pub struct SimBook {
    /// Hash of every body's placement and bed: when it changes, wave speeds and reservoirs are
    /// rebuilt.
    pub layout: u64,
    /// Seconds since the ripple speeds were last rebuilt.
    pub since_rebuild: f32,
    /// Ripple grid rebuilds so far (a diagnostic: `water.ripple_rebuilds`).
    pub rebuilds: u64,
    /// Ripple grid settings in use (cells, cell size).
    pub ripple_dims: (u32, f32),
    /// The wave height the surf zone was last laid out for, m (`swash::Strip::step_for`).
    pub surf_hs: f32,
}

fn typical_depth(body: &WaterBody, center: DVec3, ground: &Ground) -> f32 {
    match body.bed {
        WaterBed::Flat { depth_m } => depth_m,
        WaterBed::Bowl { depth_m, .. } => depth_m * 0.7,
        WaterBed::Ground => ground
            .height(center)
            .map(|h| (center.y - h) as f32)
            .filter(|d| *d > 0.1)
            .unwrap_or(30.0),
    }
}

/// Steps a lake's flood rise is laid out in, m.
const LAKE_RISE_STEP_M: f32 = 0.05;

/// Where an entity is, and how it is turned: a root's own transform, which is its place even
/// on the step it was made (its `GlobalTransform` is the world's origin until transforms
/// propagate); a child's as propagated.
fn placed(parent: Option<&ChildOf>, local: &Transform, gt: &GlobalTransform) -> (DVec3, Quat) {
    match parent {
        None => (local.translation, local.rotation),
        Some(_) => (gt.translation(), gt.rotation()),
    }
}

/// What is read of a rock in the shallows: where it stands, its size, and its own surface
/// where it carries one.
type ShoreRockParts = (
    &'static GlobalTransform,
    &'static Transform,
    Option<&'static ChildOf>,
    &'static crate::swash::ShoreRock,
    Option<&'static crate::swash::RockRelief>,
);

/// Frames since the last fixed step (see [`still`]).
#[derive(Resource, Debug, Default)]
pub struct FramesSinceFixed(pub u32);

/// Frames without a fixed step after which the world is taken to stand still (an editor in
/// Edit mode, a picture script holding the clock): a running game at 60 fixed steps a
/// second has a step at least every few frames even at 400 frames a second.
pub const STILL_FRAMES: u32 = 8;

/// Marks that a fixed step ran this frame (first in `FixedUpdate`).
pub fn fixed_ran_system(mut frames: ResMut<FramesSinceFixed>) {
    frames.0 = 0;
}

/// Counts the frames since the last fixed step (in `Update`).
pub fn count_frames_system(mut frames: ResMut<FramesSinceFixed>) {
    frames.0 = frames.0.saturating_add(1);
}

/// Whether no fixed step has run for [`STILL_FRAMES`] frames: the bodies are then synced in
/// `Update` instead ([`sync_bodies_system`], whose clock stands still with the world's), so
/// what asks the water (`engine_world::Water::sample`: mist banks over open water, rain
/// landing on it) is answered in an editor's stills too.
pub fn still(frames: Res<FramesSinceFixed>) -> bool {
    frames.0 > STILL_FRAMES && !*NO_STILL_SYNC
}

/// `ENGINE_WATER_NO_STILL_SYNC=1` keeps the bodies synced in fixed steps only (as before).
static NO_STILL_SYNC: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var_os("ENGINE_WATER_NO_STILL_SYNC").is_some());

/// Mirror `WaterBody` components into the simulation and advance their waves.
#[allow(clippy::too_many_arguments)]
pub fn sync_bodies_system(
    time: Res<Time>,
    shared: Res<SharedWater>,
    wind: Res<WindField>,
    ground: Res<Ground>,
    bodies: Query<(
        Entity,
        &GlobalTransform,
        &Transform,
        Option<&ChildOf>,
        &WaterBody,
    )>,
    beaches: Query<(
        Entity,
        &GlobalTransform,
        &Transform,
        Option<&ChildOf>,
        &crate::swash::BeachGround,
    )>,
    rocks: Query<ShoreRockParts>,
    mut book: ResMut<SimBook>,
    config: Res<EngineConfig>,
    mut beds: ResMut<BedJobs>,
    mut changes: MessageReader<engine_world::TerrainChanged>,
    focus: Res<FocusPoints>,
    range: Res<SimulationRange>,
    freshet: Option<Res<crate::freshet::Freshet>>,
) {
    let lake_rise = freshet.map_or(0.0, |f| f.lake_rise_m);
    let dt = time.delta_secs();
    let mut state = shared.0.write();
    state.ground = ground.clone();
    state.time += dt as f64;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let mut seen = Vec::with_capacity(state.bodies.len());
    for (entity, gt, local, parent, body) in &bodies {
        // A root's own transform is its place even on its first step, before transforms have
        // propagated: flow regions made that step fill from the lakes they spill from.
        let (mut center, rotation) = placed(parent, local, gt);
        // Lakes the streams run into rise in a flood (`Freshet::lake_rise_m`), in 5 cm steps:
        // each step lays the shallows and the streams' reservoirs out again.
        if matches!(body.bed, WaterBed::Ground) {
            center.y += (lake_rise / LAKE_RISE_STEP_M).round() as f64 * LAKE_RISE_STEP_M as f64;
        }
        let yaw = rotation.to_euler(EulerRot::YXZ).0;
        entity.hash(&mut hasher);
        for v in [center.x, center.y, center.z, yaw as f64] {
            v.to_bits().hash(&mut hasher);
        }
        format!("{:?}{:?}{}", body.extent, body.bed, body.interactive).hash(&mut hasher);

        let span = tracing::info_span!("water", name = "bodies: depth and waves").entered();
        let depth = typical_depth(body, center, &state.ground);
        // The sea answers to the mean wind 10 m up, not to each passing gust (a storm's gusts
        // swing the wind by ±90%); local disturbances such as rotor wash still count.
        let w = wind.prevailing + wind.local.sample(center + DVec3::Y * 10.0);
        let target = build_waves(&body.waves, Vec2::new(w.x, w.z), depth);
        drop(span);
        let idx = match state.bodies.iter().position(|b| b.entity == entity) {
            Some(i) => i,
            None => {
                state.bodies.push(BodyState {
                    entity,
                    center,
                    yaw,
                    body: body.clone(),
                    waves: WaveSet::default(),
                    mean_depth: depth,
                    wind: w,
                    bed: None,
                });
                let i = state.bodies.len() - 1;
                // Start with the full sea state (no slow build-up at load).
                state.bodies[i].waves.blend_toward(&target, 1.0);
                i
            }
        };
        let b = &mut state.bodies[idx];
        b.center = center;
        b.yaw = yaw;
        if b.body != *body {
            b.body = body.clone();
        }
        b.mean_depth = depth;
        // The sea builds and calms over `response_s`; a wind that jumps in one step (the
        // weather skipped ahead, a tour stop set a storm) brings its sea state with it.
        let jump = Vec2::new(w.x - b.wind.x, w.z - b.wind.z).length() > WIND_JUMP;
        b.wind = w;
        let t = if jump {
            1.0
        } else {
            1.0 - (-dt / body.waves.response_s.max(0.05)).exp()
        };
        b.waves.blend_toward(&target, t);
        b.waves.advance(dt);
        seen.push(entity);
    }
    state.bodies.retain(|b| seen.contains(&b.entity));
    state.beaches.clear();
    for (entity, gt, local, parent, beach) in &beaches {
        // (On its first step too: a beach read at the world's origin for one step, when the
        // camera is already over it, has the shallows laid over the bare ground under it,
        // meters deep, and that water then stands on the beach when it arrives.)
        let (at, _) = placed(parent, local, gt);
        entity.hash(&mut hasher);
        for v in [at.x, at.y, at.z] {
            v.to_bits().hash(&mut hasher);
        }
        state.beaches.push((at, beach.clone()));
    }
    // The rocks in the shallows (the swash lays its bed again when they change).
    let mut shore_rocks: Vec<crate::swash::RockShape> = rocks
        .iter()
        .map(|(gt, local, parent, rock, relief)| {
            let (at, rotation) = placed(parent, local, gt);
            crate::swash::RockShape {
                center: DVec2::new(at.x, at.z),
                foot: at.y,
                half_m: rock.half_m,
                top_m: rock.top_m,
                yaw: rotation.to_euler(EulerRot::YXZ).0,
                relief: relief.cloned(),
            }
        })
        .collect();
    shore_rocks.sort_by(|a, b| {
        (a.center.x, a.center.y)
            .partial_cmp(&(b.center.x, b.center.y))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    if *state.rocks != shore_rocks {
        state.rocks = std::sync::Arc::new(shore_rocks);
    }
    let changes: Vec<_> = changes.read().copied().collect();
    let span = tracing::info_span!("water", name = "bodies: keep beds").entered();
    let builds = keep_beds(&mut state, &mut beds, &changes);
    drop(span);
    // A lake's bed grid coming in changes the layout too: what waited for it reads it then.
    // A grid read again that came back the same doesn't.
    for b in &state.bodies {
        b.bed.as_ref().map(|r| r.rev).hash(&mut hasher);
    }
    let layout = hasher.finish();
    if layout != book.layout {
        book.layout = layout;
        book.since_rebuild = f32::INFINITY;
    }
    if builds.is_empty() {
        return;
    }
    // Read with the water unlocked (AGENTS.md, "Performance rules"): the read goes wide.
    let ground = state.ground.clone();
    let beaches = state.beaches.clone();
    drop(state);
    // Headless runs (tests, tours) read the lakes near a focus there and then, so they see
    // the same water; lakes far off are read on workers as in a game (`flow_system`). A lake
    // read again while its old grid stays in use (`ReRead::Keeps`) is read on a worker in
    // every run: read on the frame, a ground provider that is new every step (with no edit
    // to say where) had the RPG tour read its lake each step, seconds a frame.
    let (now, later): (Vec<_>, Vec<_>) = builds.into_iter().partition(|(b, re)| {
        *re == ReRead::Missing
            && !config.off_frame()
            && (focus.points.is_empty()
                || range.is_active_sphere(&focus, b.center, b.half as f64 * 1.5))
    });
    if !now.is_empty() {
        let _span = tracing::info_span!("water", name = "bodies: read beds here").entered();
        let made: Vec<_> = now
            .into_iter()
            .map(|(b, _)| {
                (
                    b,
                    BedCache::build(b.center, b.yaw, b.half, &ground, &beaches),
                )
            })
            .collect();
        let mut state = shared.0.write();
        for (b, grid) in made {
            install_bed(&mut state, b, grid);
        }
    }
    if !later.is_empty() {
        engine_core::tasks::init_task_pools();
        for (b, _) in later {
            let (ground, beaches) = (ground.clone(), beaches.clone());
            let task = AsyncComputeTaskPool::get()
                .spawn(async move { BedCache::build(b.center, b.yaw, b.half, &ground, &beaches) });
            beds.jobs.push((b, task));
        }
    }
}

/// A lake's bed grid being read on a worker ([`BedCache`]), for the place it was asked for
/// (moved along by world shifts).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BedAsk {
    pub entity: Entity,
    pub center: DVec3,
    pub yaw: f32,
    pub half: f32,
}

/// Bed grids being read off the frame thread.
#[derive(Resource, Default)]
pub struct BedJobs {
    pub jobs: Vec<(BedAsk, Task<BedCache>)>,
    /// The ground provider they were read from (an address; a new provider reads them anew).
    ground: usize,
    /// Lakes whose grid is read again (the ground provider changed with no edit to say where).
    stale: Vec<Entity>,
    /// The provider changed with no edit since the grids were last read again, and when
    /// (water time, s) they last were ([`STALE_EVERY_S`]).
    stale_due: bool,
    stale_last: Option<f64>,
}

/// Grids are read again for a new ground provider with no edit to say where at most this
/// often, seconds of water time: a terrain may install one every step.
pub const STALE_EVERY_S: f64 = 3.0;

/// Why a lake's bed is read: it has none yet, or it keeps its grid in use meanwhile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReRead {
    Missing,
    Keeps,
}

impl BedJobs {
    /// Follow a world shift: a tilt of the frame drops them (they will be asked again).
    pub fn shift(&mut self, s: &engine_world::WorldShift) {
        if !crate::state::keeps_level(s) {
            self.jobs.clear();
        }
        for (b, _) in &mut self.jobs {
            b.center = s.point(b.center);
            b.yaw = crate::flow::turned_yaw(s, b.yaw);
        }
    }
}

/// Same place (a world shift moves both alike), within rounding.
/// The same place for a bed grid: across and turned alike. Up and down doesn't count: a lake
/// rising in a flood reads its depths off the same ground ([`BodyState::depth_at`]).
fn same_place(a: (DVec3, f32), b: (DVec3, f32)) -> bool {
    DVec2::new(a.0.x - b.0.x, a.0.z - b.0.z).length() < 1e-3 && (a.1 - b.1).abs() < 1e-5
}

fn install_bed(state: &mut WaterState, ask: BedAsk, grid: BedCache) {
    if let Some(b) = state.bodies.iter_mut().find(|b| b.entity == ask.entity)
        && same_place((b.center, b.yaw), (ask.center, ask.yaw))
    {
        let rev = match &b.bed {
            // Read again after the ground provider changed: the same bed keeps its revision.
            Some(old) if same_place((old.center, old.yaw), (ask.center, ask.yaw)) => {
                if same_bed(&old.grid, &grid) {
                    return;
                }
                old.rev.wrapping_add(1)
            }
            Some(old) => old.rev.wrapping_add(1),
            None => 0,
        };
        b.bed = Some(crate::state::BedRef {
            center: ask.center,
            yaw: ask.yaw,
            grid: std::sync::Arc::new(grid),
            rev,
        });
    }
}

/// Bed heights that differ by less than this, m, are the same bed.
const SAME_BED_M: f32 = 0.01;

/// Two reads of a lake's bed that found the same ground.
fn same_bed(a: &BedCache, b: &BedCache) -> bool {
    a.n == b.n
        && a.half == b.half
        && a.rel
            .iter()
            .zip(&b.rel)
            .all(|(x, y)| (x.is_nan() && y.is_nan()) || (x - y).abs() < SAME_BED_M)
}

/// Keep each ground-bedded lake's bed grid in step with it: put in the finished reads, drop
/// grids of lakes that moved, turned or grew, read terrain edits into them, and return the
/// lakes that need a read.
fn keep_beds(
    state: &mut WaterState,
    beds: &mut BedJobs,
    changes: &[engine_world::TerrainChanged],
) -> Vec<(BedAsk, ReRead)> {
    // A new ground provider (the terrain installs one for every edit, and when a planet comes
    // near or moves): the grids read so far stay in use, so what depends on them (the ripple
    // grid's depths, the streams' reservoirs) isn't rebuilt each time, as streaming engines
    // keep the old LOD showing until the new one is in. Edits come with their own
    // `TerrainChanged`, read into the grids below; a new provider with none is read again
    // in the background, and only a read that comes back different replaces the old.
    // The drawn ground (`BeachGround`) counts as part of the provider: a beach that came or
    // moved reads the beds under it again.
    let mut drawn = std::collections::hash_map::DefaultHasher::new();
    for (at, beach) in &state.beaches {
        for v in [at.x, at.y, at.z, beach.half_size as f64] {
            v.to_bits().hash(&mut drawn);
        }
    }
    let ground =
        (std::sync::Arc::as_ptr(&state.ground.0) as *const () as usize) ^ (drawn.finish() as usize);
    if beds.ground != ground {
        beds.ground = ground;
        if changes.is_empty() {
            beds.stale_due = true;
        }
    }
    // (Once every few seconds at most, and not while a read is still under way: the reads
    // under way finish and are put in, and the one after them reads the newest provider.)
    if beds.stale_due
        && beds.jobs.is_empty()
        && beds
            .stale_last
            .is_none_or(|t| state.time - t >= STALE_EVERY_S)
    {
        beds.stale_due = false;
        beds.stale_last = Some(state.time);
        beds.stale = state
            .bodies
            .iter()
            .filter(|b| b.bed.is_some())
            .map(|b| b.entity)
            .collect();
    }
    // Finished reads.
    let mut k = 0;
    while k < beds.jobs.len() {
        if let Some(grid) = check_ready(&mut beds.jobs[k].1) {
            let (ask, _) = beds.jobs.swap_remove(k);
            install_bed(state, ask, grid);
        } else {
            k += 1;
        }
    }
    let mut builds = Vec::new();
    let ground = state.ground.clone();
    let beaches = state.beaches.clone();
    for b in &mut state.bodies {
        let half = b.body.extent.bounding_radius();
        let ask = BedAsk {
            entity: b.entity,
            center: b.center,
            yaw: b.yaw,
            half,
        };
        if !matches!(b.body.bed, WaterBed::Ground) || !half.is_finite() {
            b.bed = None;
            continue;
        }
        if b.bed.as_ref().is_some_and(|r| {
            r.grid.half != half || !same_place((r.center, r.yaw), (b.center, b.yaw))
        }) {
            b.bed = None;
        }
        // Edits of the ground under it.
        let reach = half as f64 * std::f64::consts::SQRT_2;
        for c in changes {
            let flat = DVec2::new(c.center.x - b.center.x, c.center.z - b.center.z).length();
            if flat > reach + c.radius as f64 {
                continue;
            }
            if let Some(r) = &mut b.bed {
                let local = b_local(r.center, r.yaw, c.center);
                let (center, yaw, reach) = (r.center, r.yaw, c.radius + r.grid.cell);
                std::sync::Arc::make_mut(&mut r.grid)
                    .reread(center, yaw, local, reach, &ground, &beaches);
            }
            // A read under way missed it: ask again.
            beds.jobs.retain(|(j, _)| j.entity != b.entity);
        }
        let asked = beds.jobs.iter().any(|(j, _)| {
            j.entity == b.entity
                && j.half == half
                && same_place((j.center, j.yaw), (b.center, b.yaw))
        });
        let stale = beds.stale.contains(&b.entity);
        if (b.bed.is_none() || stale) && !asked {
            beds.jobs.retain(|(j, _)| j.entity != b.entity);
            let re = if b.bed.is_some() {
                ReRead::Keeps
            } else {
                ReRead::Missing
            };
            builds.push((ask, re));
        }
        if stale {
            beds.stale.retain(|e| *e != b.entity);
        }
    }
    beds.jobs
        .retain(|(j, _)| state.bodies.iter().any(|b| b.entity == j.entity));
    beds.stale.clear();
    builds
}

/// `p` in the frame of a body at `center` turned by `yaw` (as [`BodyState::local`]).
fn b_local(center: DVec3, yaw: f32, p: DVec3) -> Vec2 {
    let d = DVec2::new(p.x - center.x, p.z - center.z).as_vec2();
    let (s, c) = yaw.sin_cos();
    Vec2::new(c * d.x - s * d.y, s * d.x + c * d.y)
}

/// The point detail follows: the primary `SimulationFocus`, or the active camera when nothing
/// is marked as the focus.
pub fn focus_point(focus: &FocusPoints, cameras: &Query<(&GlobalTransform, &Camera)>) -> DVec3 {
    if !focus.points.is_empty() {
        return focus.primary();
    }
    cameras
        .iter()
        .filter(|(_, c)| c.active)
        .max_by_key(|(_, c)| c.order)
        .map_or(DVec3::ZERO, |(g, _)| g.translation())
}

/// A change in the wind over one step bigger than this, m/s, is a jump (gusts change far
/// more slowly): the waves take on the new sea state at once.
const WIND_JUMP: f32 = 4.0;

/// The ripple grid moves over a lake whose edge is at most this far from the focus, meters
/// (otherwise it stays round the focus, where there is no water to step): farther, rain, spray
/// and drifting floats ring it a few pixels wide. Round 26 on the PC, the fortress stop stepped
/// the test area's tarn 66-120 m behind the camera at 1.8 ms a frame (this was 150 m for all).
const LAKE_REACH_M: f64 = 40.0;
/// ... and over one with a boat on it in front of the camera at most this far: a hull's wake
/// stays in sight far off.
const HULL_LAKE_REACH_M: f64 = 150.0;
/// "In front of the camera": the cosine of the widest angle, on the ground, between where it
/// looks and the lake's nearest edge (70°: wider than a 16:9 view's half width).
const IN_VIEW_COS: f64 = 0.34;
/// A hull this long or longer (its half length, m) is a boat ([`Disturbance::keel`]).
const BOAT_HALF_LENGTH_M: f32 = 1.0;

/// Where the ripple grid goes: on the focus when it is over interactive water or near a
/// stream, else over the nearest interactive water within [`LAKE_REACH_M`] (so a camera on the
/// shore sees wakes on the lake), or [`HULL_LAKE_REACH_M`] when a boat is on it and `view`
/// (the camera's eye and forward) looks its way.
fn ripple_center(
    state: &WaterState,
    focus: DVec3,
    half: f64,
    view: Option<(DVec3, Vec3)>,
) -> DVec2 {
    let p = DVec2::new(focus.x, focus.z);
    // Over or beside a stream: follow the focus (rings, wakes and foam show on the stream
    // round it).
    let margin = half * 0.5;
    if state.flows.iter().any(|f| {
        let l = f.local(focus);
        let (w, d) = ((f.nx as f32 * f.cell) as f64, (f.nz as f32 * f.cell) as f64);
        f.visible && l.x > -margin && l.y > -margin && l.x < w + margin && l.y < d + margin
    }) {
        return p;
    }
    let mut best: Option<(f64, DVec2)> = None;
    // Boats pushing the water this step.
    let boats: Vec<DVec2> = state
        .ripples
        .pending
        .iter()
        .filter(|d| d.keel.length() >= BOAT_HALF_LENGTH_M)
        .map(|d| d.pos)
        .collect();
    for b in state.bodies.iter().filter(|b| b.body.interactive) {
        let inset = b.body.extent.inset(b.local(focus)) as f64;
        if inset >= 0.0 {
            return p;
        }
        let gap = -inset;
        let to_center = DVec2::new(b.center.x, b.center.z) - p;
        let edge = p + to_center.normalize_or_zero() * gap;
        let seen = view.is_none_or(|(eye, forward)| {
            let to = edge - DVec2::new(eye.x, eye.z);
            let ahead = DVec2::new(forward.x as f64, forward.z as f64).normalize_or_zero();
            to.length() < 1.0 || to.normalize().dot(ahead) > IN_VIEW_COS
        });
        let boat = boats.iter().any(|h| {
            b.body
                .extent
                .inset(b.local(DVec3::new(h.x, b.center.y, h.y)))
                > -1.0
        });
        let reach = if boat && seen {
            HULL_LAKE_REACH_M
        } else {
            LAKE_REACH_M
        };
        if gap > reach || best.is_some_and(|(g, _)| g <= gap) {
            continue;
        }
        let reach = (gap + half * 0.5).min(to_center.length());
        best = Some((gap, p + to_center.normalize_or_zero() * reach));
    }
    best.map_or(p, |(_, c)| c)
}

/// Still-water depth of the interactive bodies under each ripple cell, kept between
/// rebuilds: reading it means a terrain sample per cell under a lake on the ground, seconds
/// for the whole grid on a real landscape, and it only changes when the grid moves (then
/// only the cells it newly covers are read) or the bodies do. After a jump (a teleport, a
/// tour stop) the new cells are read [`STILL_READS`] a step, nearest the focus first, rather
/// than all at once (188 ms in one frame on arriving at the yard).
#[derive(Default)]
pub struct StillDepths {
    /// (grid corner, cells, cell size, `SimBook::layout`) the depths were read for.
    at: Option<(DVec2, usize, f32, u64)>,
    /// Per cell: the deepest interactive body there, NaN for none, infinite while unread.
    depth: Vec<f32>,
    /// Cells still unread.
    unread: usize,
    /// Never read more than [`STILL_READS`] a step, even the first time (the coarse level,
    /// whose water can come in over a few steps).
    patient: bool,
    /// After the lakes changed under a grid that stayed put: the depths read before, which
    /// cells not read again yet keep showing.
    prior: Vec<f32>,
    /// Spread the first read over steps too ([`RELAYOUT_READS`] a step): in the game, where
    /// it read the whole grid in one 202 ms step at the overview (round 25, under the loading
    /// screen). Headless runs read it at once.
    pub spread_first: bool,
    /// Read on a worker (in a game): the cells are handed to a job and their depths taken
    /// in when it is done, a step or a few later, never read in the frame. On arriving at
    /// the lake these reads still took 1.75 ms a step over 33 steps on the PC (round 26).
    /// Headless runs read in the step, as before.
    pub off_frame: bool,
    /// The cells being read on a worker, for the grid (`at`) they were asked for.
    job: Option<(StillKey, Task<StillRead>)>,
    /// Counts every change to what [`StillDepths::at_cell`] answers, so a reader can skip
    /// remaking what it built from the cells when nothing landed since.
    changes: u64,
}

/// (grid corner, cells, cell size, `SimBook::layout`): what a [`StillDepths`] read is for.
type StillKey = (DVec2, usize, f32, u64);

/// What a worker read: (depth, cell index) per cell.
type StillRead = Vec<(f32, usize)>;

/// Depth of the still water of `bodies` at `p` (the deepest one), NaN where there is none,
/// never infinite (that marks an unread cell).
fn still_depth_at(bodies: &[BodyState], ground: &Ground, p: DVec3) -> f32 {
    let d = bodies
        .iter()
        .filter_map(|b| b.depth_at(p, ground))
        .fold(f32::NAN, f32::max);
    // A body that reads infinitely deep would never count as read.
    if d == f32::INFINITY { f32::MAX } else { d }
}

/// Cells read a step after the lakes changed under the grid (a lake streaming in), nearest
/// the focus first: reading all 65 536 at once cost 105 ms in a frame on arriving at the lake
/// on the PC (round 23).
const RELAYOUT_READS: usize = 8192;

/// Cells of the ripple grid whose still depth is read per step after a jump (on four cores
/// about 2 ms of terrain samples).
const STILL_READS: usize = 2048;

impl StillDepths {
    /// Make `depth` the bodies' depths under a grid of `n`² cells of `cell` m from `origin`,
    /// reading at most `budget` new cells (all of them on the first read, or when the bodies
    /// change): call again while [`StillDepths::unread`] is above zero. Runs with the water
    /// unlocked: it goes wide when much is new.
    fn read(
        &mut self,
        at: StillKey,
        bodies: &[BodyState],
        ground: &Ground,
        level_y: f64,
        focus: DVec2,
    ) {
        let (origin, n, cell, layout) = at;
        let mut budget = STILL_READS;
        if self.at != Some(at) {
            let mut depth = vec![f32::INFINITY; n * n];
            self.prior.clear();
            match self.at {
                // Only the lakes changed: read again over a few steps, showing what was read
                // before meanwhile.
                Some((old, old_n, old_cell, old_layout))
                    if (old, old_n, old_cell) == (origin, n, cell)
                        && old_layout != layout
                        && self.depth.len() == n * n =>
                {
                    self.prior = std::mem::take(&mut self.depth);
                    budget = RELAYOUT_READS;
                }
                Some((old, old_n, old_cell, old_layout))
                    if (old_n, old_cell, old_layout) == (n, cell, layout)
                        && self.depth.len() == n * n =>
                {
                    let step = ((origin - old) / cell as f64).round();
                    if step.x.abs() < n as f64 && step.y.abs() < n as f64 {
                        let (di, dj) = (step.x as i64, step.y as i64);
                        for (idx, d) in depth.iter_mut().enumerate() {
                            let (i, j) = ((idx % n) as i64 + di, (idx / n) as i64 + dj);
                            if i >= 0 && j >= 0 && i < n as i64 && j < n as i64 {
                                *d = self.depth[j as usize * n + i as usize];
                            }
                        }
                    }
                }
                // The first read: all at once headless; in the game over a few steps.
                None if !self.patient && !self.spread_first => budget = usize::MAX,
                None if !self.patient => budget = RELAYOUT_READS,
                // Moved and the lakes changed too: over a few steps, nearest first.
                Some(_) if !self.patient => budget = RELAYOUT_READS,
                _ => {}
            }
            self.unread = depth.iter().filter(|d| **d == f32::INFINITY).count();
            self.depth = depth;
            self.at = Some(at);
            // (A read under way is for the old grid: dropped, it stops.)
            self.job = None;
            self.changes += 1;
        }
        if self.off_frame
            && let Some((key, task)) = &mut self.job
        {
            let Some(got) = check_ready(task) else {
                return;
            };
            let key = *key;
            self.job = None;
            if key == at {
                for (d, idx) in got {
                    if self.depth[idx] == f32::INFINITY {
                        self.depth[idx] = d;
                        self.unread -= 1;
                    }
                }
                self.changes += 1;
            }
        }
        if self.unread == 0 {
            if !self.prior.is_empty() {
                self.prior.clear();
                self.changes += 1;
            }
            return;
        }
        if (self.at == Some(at) && !self.prior.is_empty()) || self.off_frame {
            budget = budget.max(RELAYOUT_READS);
        }
        // The unread cells nearest the focus first.
        let mut todo: Vec<(f32, usize)> = self
            .depth
            .iter()
            .enumerate()
            .filter(|(_, d)| **d == f32::INFINITY)
            .map(|(idx, _)| {
                let p = origin
                    + DVec2::new((idx % n) as f64 + 0.5, (idx / n) as f64 + 0.5) * cell as f64;
                ((p - focus).length_squared() as f32, idx)
            })
            .collect();
        if todo.len() > budget {
            todo.select_nth_unstable_by(budget, |a, b| a.0.total_cmp(&b.0));
            todo.truncate(budget);
        }
        let point = move |idx: usize| {
            let p =
                origin + DVec2::new((idx % n) as f64 + 0.5, (idx / n) as f64 + 0.5) * cell as f64;
            DVec3::new(p.x, level_y, p.y)
        };
        if self.off_frame {
            let (bodies, ground) = (bodies.to_vec(), ground.clone());
            let task = AsyncComputeTaskPool::get().spawn(async move {
                let _span = tracing::info_span!("water", name = "still depths").entered();
                let mut got = todo;
                for c in &mut got {
                    c.0 = still_depth_at(&bodies, &ground, point(c.1));
                }
                got
            });
            self.job = Some((at, task));
            return;
        }
        let read = |idx: usize| still_depth_at(bodies, ground, point(idx));
        let mut got: Vec<(f32, usize)> = todo;
        if got.len() > 4 * n {
            engine_core::tasks::par_chunks_mut(&mut got, n * 8, |_, chunk| {
                for c in chunk {
                    c.0 = read(c.1);
                }
            });
        } else {
            for c in &mut got {
                c.0 = read(c.1);
            }
        }
        for (d, idx) in got {
            self.depth[idx] = d;
            self.unread -= 1;
        }
        self.changes += 1;
        if self.unread == 0 {
            self.prior.clear();
        }
    }

    /// Read again after the lakes changed under a grid that stayed put, and not finished:
    /// what isn't read yet shows the depths from before.
    fn catching_up(&self) -> bool {
        self.unread > 0 && !self.prior.is_empty()
    }

    /// Depth under cell `idx`: NaN where there is no still water or it isn't read yet.
    fn at_cell(&self, idx: usize) -> f32 {
        let d = match self.depth[idx] {
            f32::INFINITY => self.prior.get(idx).copied().unwrap_or(f32::NAN),
            d => d,
        };
        if d == f32::INFINITY { f32::NAN } else { d }
    }
}

/// The water under the dispersive surface's coarse level ([`crate::surface::CoarseBed`]),
/// read like the ripple grid's still depths, but a few thousand cells a step from the
/// start.
pub struct CoarseStill {
    depths: StillDepths,
    /// (`StillDepths::changes`, origin, cell) the field's coarse bed was last made from.
    made_from: Option<(u64, DVec2, f32)>,
}

impl Default for CoarseStill {
    fn default() -> Self {
        Self {
            depths: StillDepths {
                patient: true,
                ..Default::default()
            },
            made_from: None,
        }
    }
}

impl CoarseStill {
    /// Read the coarse level's water round the ripple grid `field` (its old bed, moved in
    /// whole coarse cells), and hand `field` the bed when it changed.
    fn read(
        &mut self,
        field: &mut crate::ripples::RippleField,
        layout: u64,
        bodies: &[BodyState],
        ground: &Ground,
        level_y: f64,
        focus: DVec2,
    ) {
        use crate::surface::{COARSE, CoarseBed, N};
        if field.n != N {
            field.coarse = None;
            return;
        }
        let cell = field.cell * COARSE as f32;
        let c = cell as f64;
        let want = field.origin + DVec2::splat((field.size() - c * N as f64) * 0.5);
        let origin = match &field.coarse {
            Some(b) if b.cell == cell => b.origin + ((want - b.origin) / c).round() * c,
            _ => (want / c).round() * c,
        };
        self.depths
            .read((origin, N, cell, layout), bodies, ground, level_y, focus);
        // Read again under the same cells: the old bed stays until the read is through.
        if self.depths.catching_up() && field.coarse.as_ref().is_some_and(|b| b.origin == origin) {
            return;
        }
        // Nothing new read under the same cells: the bed made last time still holds (remaking
        // and comparing it cost ~1 ms a step while a read was out on a worker, VM).
        let key = (self.depths.changes, origin, cell);
        if self.made_from == Some(key)
            && field
                .coarse
                .as_ref()
                .is_some_and(|b| b.origin == origin && b.cell == cell)
        {
            return;
        }
        self.made_from = Some(key);
        let (mut sum, mut count) = (0.0f64, 0usize);
        let mut absorb = vec![0.0; N * N];
        let mut depths = vec![0.0; N * N];
        let wet: Vec<f32> = (0..N * N)
            .map(|k| {
                let d = self.depths.at_cell(k);
                if d > 0.0 && d < 1e4 {
                    sum += d as f64;
                    count += 1;
                    absorb[k] = crate::surface::shore_absorb(d);
                    depths[k] = d;
                    1.0
                } else {
                    0.0
                }
            })
            .collect();
        let depth = if count > 0 {
            (sum / count as f64) as f32
        } else {
            crate::surface::DEPTH_M
        }
        .clamp(0.5, 30.0);
        let same = field.coarse.as_ref().is_some_and(|b| {
            b.origin == origin
                && b.cell == cell
                && b.wet == wet
                && b.depths == depths
                && (b.depth - depth).abs() < 0.25
        });
        if !same {
            let version = field.coarse.as_ref().map_or(0, |b| b.version + 1);
            field.coarse = Some(std::sync::Arc::new(CoarseBed {
                origin,
                cell,
                wet,
                depth,
                absorb,
                depths,
                version,
            }));
        }
    }
}

/// Fields stepped beside the physics step ([`SimSet::DuringPhysics`]), waiting to be put back
/// in [`SimSet::Environment`]. Meanwhile readers (the physics step's buoyancy among them) see
/// a copy of the state as it was, so what they read doesn't depend on which finishes first.
#[derive(Resource, Default)]
pub struct RipplesInFlight {
    /// The ripple field stepped this step, and the spare that holds readers' copy.
    ripples: Option<crate::ripples::RippleField>,
    ripple_spare: Option<crate::ripples::RippleField>,
}

/// Height above the ground, m, past which the ripple grid stops following the focus.
pub const RIPPLES_SEEN_FROM_M: f64 = 250.0;

/// Follow the focus and advance the interactive ripples, on a field taken out of the water
/// (readers see a copy of it until [`publish_ripples_system`] puts it back).
#[allow(clippy::too_many_arguments)]
pub fn ripple_system(
    time: Res<Time>,
    settings: Res<WaterSettings>,
    shared: Res<SharedWater>,
    focus: Res<FocusPoints>,
    cameras: Query<(&GlobalTransform, &Camera)>,
    mut book: ResMut<SimBook>,
    mut flight: ResMut<RipplesInFlight>,
    mut still: Local<StillDepths>,
    mut coarse: Local<CoarseStill>,
    mut swash: Local<crate::swash::SwashReader>,
    mut streams: Local<StreamCells>,
    config: Res<EngineConfig>,
    scalability: Option<Res<engine_world::Scalability>>,
) {
    let dt = time.delta_secs();
    let off_frame = config.off_frame();
    swash.off_frame = off_frame;
    still.spread_first = off_frame;
    still.off_frame = off_frame;
    coarse.depths.off_frame = off_frame;
    let mut state = shared.0.write();
    let dims = (
        settings.ripple_cells.clamp(16, 1024),
        settings.ripple_cell_m.max(0.02),
    );
    if book.ripple_dims != dims {
        book.ripple_dims = dims;
        state.ripples = crate::ripples::RippleField::new(dims.0 as usize, dims.1);
        flight.ripple_spare = None;
        book.since_rebuild = f32::INFINITY;
    }
    let f = focus_point(&focus, &cameras);
    state.ripples.focus = Some(DVec2::new(f.x, f.z));
    // High above the ground the grid (tens of meters of quarter-meter cells) is under a pixel
    // or two: it stays where it is instead of following a fast flight and rebuilding every
    // frame (18-39 ms a frame on the 2 km legs of the free-flight route, round 21d). Rings
    // already on it still play out.
    let aloft = state
        .ground
        .height(f)
        .is_some_and(|h| f.y - h > RIPPLES_SEEN_FROM_M);
    let view = cameras
        .iter()
        .filter(|(_, c)| c.active)
        .max_by_key(|(_, c)| c.order)
        .map(|(g, _)| (g.translation(), g.forward()));
    let center = ripple_center(&state, f, state.ripples.size() * 0.5, view);
    book.since_rebuild += dt;
    // A lake under the grid still having its bed read on a worker: the grid waits for it
    // (reading tens of thousands of cells from the terrain instead cost 77 ms in a frame on
    // the PC when the lake streamed in), stepping where it is meanwhile.
    let reach = state.ripples.size() * std::f64::consts::FRAC_1_SQRT_2;
    let waiting = state.bodies.iter().any(|b| {
        b.body.interactive
            && b.bed_pending()
            && DVec2::new(b.center.x - center.x, b.center.z - center.y).length()
                < b.body.extent.bounding_radius() as f64 + reach
    });
    let rebuild = !aloft
        && !waiting
        && (state.ripples.would_recenter(center)
            || book.since_rebuild > 2.0
            || still.unread > 0
            || coarse.depths.unread > 0
            || swash.unread() > 0
            || swash.busy());
    if !rebuild && !state.ripples.needs_step() {
        // Calm water: nothing to step, copy or upload.
        state.ripples.pending.clear();
        return;
    }
    // Step with the water unlocked: the step runs on the compute pool, and a thread waiting
    // for it there may pick up another system that reads the water, which would wait for
    // this lock forever. The field steps aside, and readers see a copy of what it held until
    // it is put back.
    let hand_over = tracing::info_span!("water", name = "ripples: hand over").entered();
    let mut field = flight
        .ripple_spare
        .take()
        .unwrap_or_else(|| state.ripples.clone());
    std::mem::swap(&mut state.ripples, &mut field);
    if state.ripples.n != field.n {
        state.ripples = field.clone();
    }
    state.ripples.copy_view_from(&field);
    state.ripples.pending.clear();
    drop(hand_over);
    let span = tracing::info_span!("water", name = "ripples: rebuild").entered();
    if rebuild {
        let moved = field.recenter(center);
        // Every 2 s the streams' depths and currents are read again (they rise and fall, and
        // one may come into view); with none in view nothing changes, so nothing is redone.
        // (Round 25 on the PC: every stop with water rebuilt 2-3 times per 5 s standing still.)
        let (lo, hi) = (field.origin, field.origin + DVec2::splat(field.size()));
        let periodic = book.since_rebuild > 2.0
            && (streams.any
                || state.flows.iter().filter(|f| f.visible).any(|f| {
                    let (c, r) = f.bounds();
                    c.x + r >= lo.x && c.x - r <= hi.x && c.z + r >= lo.y && c.z - r <= hi.y
                }));
        book.since_rebuild = 0.0;
        // The lakes under the grid, read with the water unlocked (AGENTS.md, "Performance
        // rules"): only cells the grid newly covers, or all of them when the lakes change.
        let at = (field.origin, field.n, field.cell, book.layout);
        let bodies: Vec<BodyState> = state
            .bodies
            .iter()
            .filter(|b| b.body.interactive)
            .cloned()
            .collect();
        let ground = state.ground.clone();
        let beaches = state.beaches.clone();
        // How fine the swash runs, how far out (by the waves coming in over the grid) and
        // round which rocks.
        let reach = field.size() * std::f64::consts::FRAC_1_SQRT_2;
        let mid = field.origin + DVec2::splat(field.size() * 0.5);
        let hs = bodies
            .iter()
            .filter(|b| {
                DVec2::new(b.center.x - mid.x, b.center.z - mid.y).length()
                    < b.body.extent.bounding_radius() as f64 + reach
            })
            .map(|b| b.waves.significant_height())
            .fold(0.0f32, f32::max);
        let setup = if crate::swash::old_surf() {
            crate::swash::SwashSetup::default()
        } else {
            crate::swash::SwashSetup {
                cell: crate::swash::cell_for(settings.sim_tier(scalability.as_deref())),
                strip: {
                    book.surf_hs = crate::swash::Strip::step_for(hs, book.surf_hs);
                    crate::swash::Strip::for_waves(book.surf_hs)
                },
                rocks: state.rocks.clone(),
            }
        };
        drop(state);
        // Each part of a rebuild under its own span, for the PC profiles.
        let part = tracing::info_span!("water", name = "ripples: depths").entered();
        let near = tracing::info_span!("water", name = "ripples: depths: grid").entered();
        still.read(at, &bodies, &ground, f.y, DVec2::new(f.x, f.z));
        drop(near);
        let far = tracing::info_span!("water", name = "ripples: depths: coarse").entered();
        coarse.read(
            &mut field,
            book.layout,
            &bodies,
            &ground,
            f.y,
            DVec2::new(f.x, f.z),
        );
        drop(far);
        drop(part);
        // The whole pass (streams, speeds and drift over every cell) runs when the grid moved,
        // every 2 s over streams, and once the lakes' depths under where it stands are all in.
        // Not at every step of a read spread over several (the lakes read again under a grid
        // that stayed put, the swash's ground after a move): cells not read yet keep their old
        // depths meanwhile. Each pass is a sweep over all 65 536 cells; at the fortress they ran
        // every step (28-36 ms, round 24), and walking along a lake 5 or 6 times per move.
        let complete = still.unread == 0 && coarse.depths.unread == 0;
        let key = (field.origin, field.n, field.cell.to_bits(), book.layout);
        let full = moved || periodic || (complete && streams.complete_for != Some(key));
        let (origin, n, cell) = (field.origin, field.n, field.cell);
        let index = |p: DVec2| {
            let g = ((p - origin) / cell as f64 - DVec2::splat(0.5)).round();
            (g.y as usize * n + g.x as usize).min(n * n - 1)
        };
        if !full {
            // The swash's ground read goes on, with the streams as last found.
            if swash.unread() > 0 || swash.busy() {
                let part = tracing::info_span!("water", name = "ripples: swash").entered();
                let none = crate::swash::StreamMask::default();
                let mask = if streams.mask.origin == origin && streams.mask.n == n {
                    &streams.mask
                } else {
                    &none
                };
                if let Some(bed) = swash.read(
                    origin,
                    field.size(),
                    book.layout,
                    &bodies,
                    &beaches,
                    &ground,
                    f,
                    mask,
                    &setup,
                ) {
                    field.swash = bed.any().then_some(bed);
                }
                drop(part);
            }
        }
        'full: {
            if !full {
                break 'full;
            }
            // The cells this grid held at the last pass with every depth read keep what it
            // found (moved along by the recenter), unless the lakes changed since or the streams
            // are due: only the strip a move uncovered is worked out.
            let kept = match streams.complete_for {
                Some((o, cn, cb, lay))
                    if !periodic && cn == n && cb == cell.to_bits() && lay == book.layout =>
                {
                    let d = ((origin - o) / cell as f64).round();
                    Some((d.x as i64, d.y as i64))
                }
                _ => None,
            };
            if complete {
                streams.complete_for = Some(key);
            }
            book.rebuilds += 1;
            let part = tracing::info_span!("water", name = "ripples: streams").entered();
            // Read only: other readers of the water go on meanwhile.
            let water = shared.0.read();
            // Streams, cell by cell only where each one lies (cheap: a grid lookup).
            let mut stream = vec![(f32::NAN, None::<Vec2>); n * n];
            for sim in water.flows.iter().filter(|f| f.visible) {
                let (c, radius) = sim.bounds();
                let lo = ((DVec2::new(c.x, c.z) - DVec2::splat(radius) - origin) / cell as f64)
                    .floor()
                    .max(DVec2::ZERO);
                let hi = ((DVec2::new(c.x, c.z) + DVec2::splat(radius) - origin) / cell as f64)
                    .ceil()
                    .min(DVec2::splat(n as f64));
                for j in lo.y as usize..hi.y as usize {
                    for i in lo.x as usize..hi.x as usize {
                        let p = origin + DVec2::new(i as f64 + 0.5, j as f64 + 0.5) * cell as f64;
                        if let Some((_, depth, v)) = sim.sample(DVec3::new(p.x, sim.origin.y, p.y))
                        {
                            let s = &mut stream[j * n + i];
                            s.0 = s.0.max(depth);
                            s.1 = s.1.or(Some(v));
                        }
                    }
                }
            }
            drop(water);
            drop(part);
            // The beaches under the grid, for the swash (none over streams: they run their own).
            let part = tracing::info_span!("water", name = "ripples: swash").entered();
            streams.mask = crate::swash::StreamMask {
                origin,
                n,
                cell,
                wet: std::sync::Arc::new(stream.iter().map(|s| !s.0.is_nan()).collect()),
            };
            if let Some(bed) = swash.read(
                origin,
                field.size(),
                book.layout,
                &bodies,
                &beaches,
                &ground,
                f,
                &streams.mask,
                &setup,
            ) {
                field.swash = bed.any().then_some(bed);
            }
            drop(part);
            // Lakes and streams: footsteps, cloth and swimmers ring both.
            let _part = tracing::info_span!("water", name = "ripples: speeds").entered();
            let still = &*still;
            field.rebuild_speeds_kept(
                settings.ripple_speed,
                |p| {
                    let k = index(p);
                    let d = still.at_cell(k).max(stream[k].0);
                    (!d.is_nan()).then_some(d)
                },
                kept,
            );
            // Streams carry their rings and foam downstream.
            field.rebuild_drift_kept(|p| stream[index(p)].1, kept);
            streams.any = streams.mask.wet.iter().any(|w| *w);
        }
    } else {
        drop(state);
    }
    drop(span);
    let _span = tracing::info_span!("water", name = "ripples: step").entered();
    if field.needs_step() {
        field.current_damping = 1.1 / settings.current_life_s.max(0.1);
        field.swirl = settings.swirl.max(0.0);
        field.step(dt, settings.ripple_damping, settings.foam_life_s);
    }
    flight.ripples = Some(field);
}

/// Where the streams under the ripple grid ran when the last whole rebuild looked, for the
/// swash's reads in between.
#[derive(Default)]
pub struct StreamCells {
    mask: crate::swash::StreamMask,
    /// Any stream under the grid: its depths are read again every 2 s.
    any: bool,
    /// Where the grid stood (corner, cells, cell size bits, layout) when a whole rebuild last
    /// ran with every lake depth under it read.
    complete_for: Option<(DVec2, usize, u32, u64)>,
}

/// Put the ripple field stepped beside the physics step back where readers see it.
pub fn publish_ripples_system(shared: Res<SharedWater>, mut flight: ResMut<RipplesInFlight>) {
    let Some(mut field) = flight.ripples.take() else {
        return;
    };
    let mut state = shared.0.write();
    // Disturbances that came in meanwhile wait for the next step.
    field.pending.append(&mut state.ripples.pending);
    std::mem::swap(&mut state.ripples, &mut field);
    flight.ripple_spare = Some(field);
}

/// Bed heights for a new flow region (relative to its origin; the grid turned by `yaw`).
fn flow_bed(region: &FlowRegion, origin: DVec3, yaw: f32, ground: &Ground) -> Vec<f32> {
    let (nx, nz) = (
        region.cells[0].max(2) as usize,
        region.cells[1].max(2) as usize,
    );
    match &region.bed {
        FlowBed::Heights(h) => h.clone(),
        FlowBed::Ground => {
            let mut out = Vec::with_capacity(nx * nz);
            for j in 0..nz {
                for i in 0..nx {
                    let c = region.cell_m as f64;
                    let p = grid_point(
                        origin,
                        yaw,
                        DVec2::new((i as f64 + 0.5) * c, (j as f64 + 0.5) * c),
                        1000.0,
                    );
                    out.push(
                        ground
                            .height(p)
                            .map(|h| (h - origin.y) as f32)
                            .unwrap_or(0.0),
                    );
                }
            }
            out
        }
    }
}

/// Mark cells of a flow region that lie in still water (lakes act as reservoirs).
fn set_reservoirs(sim: &mut FlowSim, state_bodies: &[BodyState], ground: &Ground) {
    for j in 0..sim.nz {
        for i in 0..sim.nx {
            let p = sim.cell_center(i, j);
            let idx = j * sim.nx + i;
            let mut level = f32::NAN;
            for b in state_bodies {
                if let Some(d) = b.depth_at(DVec3::new(p.x, b.center.y, p.z), ground) {
                    let rel = (b.center.y - sim.origin.y) as f32;
                    if d > 0.0 && rel > sim.bed[idx] {
                        level = rel;
                    }
                }
            }
            sim.reservoir[idx] = level;
        }
    }
}

/// Create and update flowing-water regions (stepped by [`flow_step_system`]). Those out of
/// the `SimulationRange` of every focus hold still, as they last ran, until one comes near.
#[allow(clippy::too_many_arguments)]
pub fn flow_system(
    shared: Res<SharedWater>,
    focus: Res<FocusPoints>,
    range: Res<SimulationRange>,
    regions: Query<(
        Entity,
        &GlobalTransform,
        &Transform,
        Option<&ChildOf>,
        &FlowRegion,
    )>,
    book: Res<SimBook>,
    config: Res<EngineConfig>,
    mut status: ResMut<WaterLoading>,
    mut loading: Local<Vec<(Entity, Task<FlowSim>)>>,
    mut last_layout: Local<u64>,
) {
    engine_core::tasks::init_task_pools();
    let mut guard = shared.0.write();
    let state = &mut *guard;
    // While a lake's bed grid is being read the reservoirs stay as they are (asking the
    // terrain for every cell instead cost a third of a second for the showcase's stream): the
    // grid coming in changes the layout again.
    let pending_beds = state.bodies.iter().filter(|b| b.bed_pending()).count();
    let waiting = pending_beds > 0;
    if status.beds != pending_beds {
        status.beds = pending_beds;
    }
    let relayout = *last_layout != book.layout && !waiting;
    if !waiting {
        *last_layout = book.layout;
    }
    let mut seen = Vec::new();
    // Regions headless runs make in place, after the lock is let go.
    let mut builds = Vec::new();
    for (entity, gt, local, parent, region) in &regions {
        seen.push(entity);
        // A root's own transform is its place even on the first step, before transforms have
        // propagated (a region sampling its bed from the ground at the world origin would
        // keep the wrong riverbed).
        let (origin, rotation) = match parent {
            None => (local.translation, local.rotation),
            Some(_) => (gt.translation(), gt.rotation()),
        };
        let yaw = rotation.to_euler(EulerRot::YXZ).0;
        let idx = match state.flows.iter().position(|f| f.entity == entity) {
            Some(i) => i,
            None => {
                // A new region's bed, its lakes and the stream settling along it take seconds
                // for a long course: that runs on a worker, as Unreal's async loading thread
                // and Unity's async loads do, and the frame thread only picks the region up
                // once it is ready (`WaterLoading` says how many are still settling). Headless
                // runs (tests, tours) wait for it there and then, so they see the same water.
                if !loading.iter().any(|(e, _)| *e == entity) {
                    let job = FlowJob {
                        entity,
                        region: region.clone(),
                        origin,
                        yaw,
                        ground: state.ground.clone(),
                        bodies: state.bodies.clone(),
                    };
                    // Only near a focus, though: a region that streams in far off (the test
                    // area coming into view on a climb, kilometers below) settles on a worker
                    // as in a game, and a headless profile run sees the frames a player would
                    // (it held one frame for seconds).
                    if !config.off_frame() && within_reach(&range, &focus, origin, region) {
                        builds.push(job);
                        continue;
                    }
                    let task = AsyncComputeTaskPool::get().spawn(async move { job.build() });
                    loading.push((entity, task));
                }
                // Picked up where it is now (a world shift meanwhile moves it below).
                if let Some(k) = loading.iter().position(|(e, _)| *e == entity) {
                    let Some(sim) = check_ready(&mut loading[k].1) else {
                        continue;
                    };
                    // Finished: dropping its handle cancels nothing.
                    drop(loading.swap_remove(k));
                    state.flows.push(sim);
                }
                state.flows.len() - 1
            }
        };
        let sim = &mut state.flows[idx];
        sim.sync(region);
        if (sim.origin - origin).length_squared() > 1e-6 {
            sim.origin = origin;
        }
        if (sim.yaw - yaw).abs() > 1e-6 {
            sim.yaw = yaw;
        }
        if relayout {
            let before = sim.reservoir.clone();
            set_reservoirs(sim, &state.bodies, &state.ground);
            if !same_levels(&before, &sim.reservoir) {
                sim.unsettle();
            }
        }
        let (center, radius) = sim.bounds();
        crate::rests(&range, &focus, center, radius, &mut sim.resting);
        // Far off, a settled stream looks the same holding still as running: only those
        // within the flows' detail range keep stepping (the way engines tick far actors less,
        // Unreal's significance manager and its update-rate optimization of far meshes).
        let detail = range.active_m * FLOW_DETAIL_SHARE;
        let far = focus.distance(center) - radius.max(0.0);
        // With no focus at all (tests, tools) everything runs, as `SimulationRange` keeps it.
        if sim.resting || focus.points.is_empty() || far < detail || !sim.settled() {
            sim.dozing = false;
        } else if far > detail * (1.0 + range.hysteresis) {
            sim.dozing = true;
        }
    }
    state.flows.retain(|f| seen.contains(&f.entity));
    // A region removed while it was settling: drop its work (that cancels it).
    loading.retain(|(e, _)| seen.contains(e));
    if status.settling != loading.len() {
        status.settling = loading.len();
    }
    if builds.is_empty() {
        return;
    }
    // Made with the water unlocked (AGENTS.md, "Performance rules").
    drop(guard);
    let built: Vec<FlowSim> = builds.into_iter().map(FlowJob::build).collect();
    shared.0.write().flows.extend(built);
}

/// Is `region` (its grid corner at `origin`) within the `SimulationRange` of a focus, or is
/// there no focus at all (tests, tools)? A sphere round the corner as wide as the grid's whole
/// diagonal covers it at any yaw.
fn within_reach(
    range: &SimulationRange,
    focus: &FocusPoints,
    origin: DVec3,
    region: &FlowRegion,
) -> bool {
    let c = region.cell_m as f64;
    let (w, d) = (region.cells[0] as f64 * c, region.cells[1] as f64 * c);
    focus.points.is_empty() || range.is_active_sphere(focus, origin, (w * w + d * d).sqrt())
}

/// Share of the `SimulationRange` within which a settled flow keeps stepping; past it (110 m
/// at Ultra) it dozes ([`FlowSim::dozing`]).
pub const FLOW_DETAIL_SHARE: f64 = 0.5;

/// Do two reservoir tables pin the same levels (NaN where none)?
fn same_levels(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| (x.is_nan() && y.is_nan()) || (x - y).abs() < 1e-3)
}

/// Flow regions stepped beside the physics step, waiting for [`publish_flows_system`], and the
/// copies readers see meanwhile.
#[derive(Resource, Default)]
pub struct FlowsInFlight {
    flows: Option<Vec<FlowSim>>,
    views: Vec<FlowSim>,
}

/// Advance the flowing-water regions that aren't resting, on the regions taken out of the
/// water: readers see copies of them as they were until [`publish_flows_system`] puts them
/// back. Falls send their spray out as `WaterSplash` puffs (particles show it, audio plays
/// it).
pub fn flow_step_system(
    time: Res<Time>,
    shared: Res<SharedWater>,
    mut splashes: MessageWriter<WaterSplash>,
    mut flight: ResMut<FlowsInFlight>,
    mut since_spray: Local<f32>,
) {
    let dt = time.delta_secs();
    *since_spray += dt;
    let spray = *since_spray >= SPRAY_PERIOD;
    if spray {
        *since_spray = 0.0;
    }
    let mut state = shared.0.write();
    if state
        .flows
        .iter()
        .all(|f| f.resting || (f.dozing && !spray))
    {
        return;
    }
    // Step with the water unlocked (AGENTS.md, "Performance rules"): the step goes wide on
    // the compute pool, and a thread waiting there runs other modules' tasks, such as fire
    // sampling `Water`, which would wait for this lock forever.
    let views = tracing::info_span!("water", name = "flows: views").entered();
    let mut flows = std::mem::take(&mut state.flows);
    let mut view = std::mem::take(&mut flight.views);
    view.truncate(flows.len());
    for (i, sim) in flows.iter().enumerate() {
        match view.get_mut(i) {
            Some(v)
                if v.entity == sim.entity
                    && v.version == sim.version
                    && (sim.resting || sim.dozing) => {}
            Some(v) => v.copy_from(sim),
            None => view.push(sim.clone()),
        }
    }
    state.flows = view;
    drop(state);
    drop(views);

    let _span = tracing::info_span!("water", name = "flows: step").entered();
    for sim in flows.iter_mut().filter(|sim| !sim.resting) {
        // A dozing stream holds still but its falls still throw spray.
        if !sim.dozing {
            sim.step(dt);
        }
        if spray {
            for &(foot, v, power) in &sim.falls().plunges {
                // About 1 kg of spray per second per 2 kW of falling water, as mist: never
                // the 50 kg and more an effects module reads as a column of water thrown up
                // by a blast (a 1 MW fall drew one standing over its curtain, a grey T).
                let mass = (power * 5e-4 * SPRAY_PERIOD).min(45.0);
                if mass < 0.02 {
                    continue;
                }
                // Flow times drop (m⁴/s): bigger falls throw spray higher and wider. The
                // cloud spans a few meters round the plunge (a 9 m fall of 1 m³/s: about 2 m
                // across), the mist drifting off it with the wind.
                let size = (power / 9810.0).max(0.0).sqrt();
                splashes.write(WaterSplash {
                    position: foot,
                    velocity: Vec3::new(v.x * 0.4, 1.5 + size.min(4.0), v.y * 0.4),
                    radius: (0.3 + size * 0.25).min(2.5),
                    mass_kg: mass,
                    source: Some(sim.entity),
                });
            }
        }
    }
    flight.flows = Some(flows);
}

/// Put the flow regions stepped beside the physics step back where readers see them.
pub fn publish_flows_system(shared: Res<SharedWater>, mut flight: ResMut<FlowsInFlight>) {
    let Some(flows) = flight.flows.take() else {
        return;
    };
    let mut state = shared.0.write();
    flight.views = std::mem::replace(&mut state.flows, flows);
}

/// Flowing water still being made ready: a loading screen waits until [`is_ready`].
///
/// [`is_ready`]: WaterLoading::is_ready
#[derive(Resource, Debug, Clone, Default)]
pub struct WaterLoading {
    /// Flow regions whose bed and settling stream are still being worked out.
    pub settling: usize,
    /// Lakes whose bed grid is still being read (the streams' reservoirs wait for it).
    pub beds: usize,
    /// Pieces of the demos' art (textures, ground, rocks, people) still being made on
    /// workers ([`crate::demo::art`]).
    pub art: usize,
}

impl WaterLoading {
    /// Nothing left to make: the demo art and the lakes' bed grids are in and every stream
    /// has settled.
    pub fn is_ready(&self) -> bool {
        self.settling == 0 && self.art == 0 && self.beds == 0
    }
}

/// Everything a new flow region needs to be made ready off the frame thread.
struct FlowJob {
    entity: Entity,
    region: FlowRegion,
    origin: DVec3,
    yaw: f32,
    ground: Ground,
    bodies: Vec<BodyState>,
}

impl FlowJob {
    /// The region's bed from the ground, its lakes, and its stream run until it has settled.
    fn build(self) -> FlowSim {
        let region = &self.region;
        let bed = flow_bed(region, self.origin, self.yaw, &self.ground);
        let mut sim = FlowSim::new(self.entity, self.origin, region, bed);
        sim.yaw = self.yaw;
        set_reservoirs(&mut sim, &self.bodies, &self.ground);
        // Let the stream establish itself before anyone looks: its priming springs run
        // alongside its own for the first half, so a long course fills along its whole
        // length, then its own alone so the stream settles to them.
        let steps = (region.prewarm_s.max(0.0) * 30.0) as u32;
        sim.sources = region
            .sources
            .iter()
            .chain(&region.priming)
            .copied()
            .collect();
        for k in 0..steps {
            if k == steps / 2 {
                sim.sources = region.sources.clone();
            }
            sim.step(1.0 / 30.0);
        }
        sim.sources = region.sources.clone();
        sim.drained_m3 = 0.0;
        sim.refresh_falls();
        sim
    }
}

/// Seconds between spray puffs from each waterfall.
const SPRAY_PERIOD: f32 = 0.25;

/// Publish counters for `engine.describe` / `render.stats`.
pub fn diagnostics_system(
    shared: Res<SharedWater>,
    book: Res<SimBook>,
    mut diagnostics: ResMut<Diagnostics>,
) {
    let state = shared.0.read();
    diagnostics.set("water.bodies", state.bodies.len() as f64);
    diagnostics.set("water.ripple_rebuilds", book.rebuilds as f64);
    diagnostics.set("water.flow_regions", state.flows.len() as f64);
    let energy = if state.ripples.has_water {
        state.ripples.energy() as f64
    } else {
        0.0
    };
    diagnostics.set("water.ripple_energy", energy);
    let volume: f64 = state.flows.iter().map(|f| f.volume()).sum();
    diagnostics.set("water.flow_volume_m3", volume);
    if let Some(b) = state.bodies.first() {
        diagnostics.set("water.wave_height_m", b.waves.significant_height() as f64);
        diagnostics.set(
            "water.wind_m_s",
            Vec3::new(b.wind.x, 0.0, b.wind.z).length() as f64,
        );
    }
}

/// Make sure the grid has a sensible size before the first step.
pub fn init_state(settings: &WaterSettings) -> WaterState {
    WaterState::new(
        settings.ripple_cells.clamp(16, 1024) as usize,
        settings.ripple_cell_m.max(0.02),
    )
}

/// Cells per side of the patches [`flow_bed_system`] looks over at once.
const BED_PATCH: usize = 8;
/// Rays cast per step at most, across all streams (two a cell where something moving stands
/// in a patch; a patch is 64 cells). Patches past it wait for the next step.
const BED_RAYS_PER_STEP: usize = 768;
/// Things standing less than this above the ground don't part the water, meters.
const STANDING_MIN: f32 = 0.15;

/// A moving body's pose, rounded (cm, thousandths of the quaternion): a patch whose movers
/// hold the same poses as when it was last looked at is left as it is.
type Pose = (Entity, [i32; 7]);

/// What [`flow_bed_system`] last found in one stream: per patch looked at, the moving bodies
/// over it then (an empty list once they had all gone, until it was looked at again).
pub struct BedScan {
    flow: Entity,
    seen: std::collections::HashMap<usize, Vec<Pose>>,
}

/// One patch of a stream to look over: its box (center, half extents, turn) and its cells
/// (index, middle, ground and water surface, world y).
struct BedPatch {
    flow: Entity,
    patch: usize,
    poses: Vec<Pose>,
    center: DVec3,
    half: Vec3,
    yaw: f32,
    cells: Vec<(usize, DVec3, f64, f64)>,
}

/// How far a collider reaches from its entity's origin, meters.
fn reach(shape: &engine_world::physics::ColliderShape) -> f32 {
    use engine_world::physics::ColliderShape as S;
    let far = |points: &[Vec3]| points.iter().map(|p| p.length()).fold(0.0, f32::max);
    match shape {
        S::Sphere { radius } => *radius,
        S::Cuboid { half_extents } => half_extents.length(),
        S::Capsule {
            radius,
            half_height,
        } => radius + half_height,
        S::Cylinder {
            radius,
            half_height,
        } => radius.hypot(*half_height),
        S::ConvexHull { points } => far(points),
        S::TriMesh { vertices, .. } => far(vertices),
        S::Heightfield { size, .. } => Vec2::from(*size).length() * 0.5,
        S::Compound(parts) => parts
            .iter()
            .map(|(at, _, s)| at.length() + reach(s))
            .fold(0.0, f32::max),
    }
}

/// A body `flow_bed_system` watches: its own collider and its children's.
type BedMover = (
    Entity,
    &'static GlobalTransform,
    &'static engine_world::physics::RigidBody,
    Option<&'static engine_world::physics::Collider>,
    Option<&'static Children>,
);

/// Keep the streams' beds up to date with what stands in them and the ground under them, so
/// the water parts round a rock dropped in, piles up behind a crate and finds the trench dug
/// for it. Terrain edits re-read the ground. Only moving bodies (dynamic or kinematic) are
/// looked for, and only in the patches they are over and where they last were, the way
/// Recast's tile cache rebuilds only the tiles an obstacle touches: fixed scenery was there
/// when the stream was made (its bed was made round it, or it is the ground), and a patch
/// whose movers hold still is not looked at again until one of them moves.
#[allow(clippy::too_many_arguments)]
pub fn flow_bed_system(
    shared: Res<SharedWater>,
    physics: Option<Res<engine_world::physics::PhysicsQueries>>,
    regions: Query<&FlowRegion>,
    bodies: Query<BedMover>,
    colliders: Query<(&GlobalTransform, &engine_world::physics::Collider)>,
    kinds: Query<&engine_world::physics::RigidBody>,
    parents: Query<&ChildOf>,
    mut changes: MessageReader<engine_world::TerrainChanged>,
    mut scans: Local<Vec<BedScan>>,
    mut diagnostics: ResMut<Diagnostics>,
) {
    use engine_world::physics::{BodyKind, ColliderShape, QueryFilter};
    let changes: Vec<_> = changes.read().copied().collect();
    let mut patches: Vec<BedPatch> = Vec::new();
    let mut regrade: Vec<(Entity, usize, f32)> = Vec::new();
    {
        let state = shared.0.read();
        // Terrain edits: the ground under ground-bedded streams, read again where it changed.
        for c in &changes {
            for sim in &state.flows {
                let ground_bed = regions
                    .get(sim.entity)
                    .is_ok_and(|r| matches!(r.bed, FlowBed::Ground));
                let (center, radius) = sim.bounds();
                if !ground_bed || center.distance(c.center) > radius + c.radius as f64 {
                    continue;
                }
                for j in 0..sim.nz {
                    for i in 0..sim.nx {
                        let p = sim.cell_center(i, j);
                        let flat = DVec2::new(p.x - c.center.x, p.z - c.center.z).length();
                        if flat > c.radius as f64 + sim.cell as f64 {
                            continue;
                        }
                        let top = DVec3::new(p.x, sim.origin.y + 1000.0, p.z);
                        if let Some(h) = state.ground.height(top) {
                            regrade.push((sim.entity, j * sim.nx + i, (h - sim.origin.y) as f32));
                        }
                    }
                }
            }
        }
        scans.retain(|s| state.flows.iter().any(|f| f.entity == s.flow));
        let running: Vec<&FlowSim> = state
            .flows
            .iter()
            .filter(|f| f.visible && !f.resting && !f.dozing)
            .collect();
        if physics.is_some() && !running.is_empty() {
            // The moving bodies, with how far their colliders reach.
            let mut movers: Vec<(DVec3, f32, Pose)> = Vec::new();
            for (e, gt, body, own, children) in &bodies {
                if !matches!(body.kind, BodyKind::Dynamic | BodyKind::Kinematic) {
                    continue;
                }
                let at = gt.translation();
                let mut r = own.map_or(0.0, |c| reach(&c.shape));
                for child in children.into_iter().flatten() {
                    if let Ok((cg, c)) = colliders.get(*child) {
                        r = r.max(cg.translation().distance(at) as f32 + reach(&c.shape));
                    }
                }
                if r <= 0.0 {
                    continue;
                }
                let q = gt.rotation();
                let pose = [
                    (at.x * 100.0).round() as i32,
                    (at.y * 100.0).round() as i32,
                    (at.z * 100.0).round() as i32,
                    (q.x * 1000.0).round() as i32,
                    (q.y * 1000.0).round() as i32,
                    (q.z * 1000.0).round() as i32,
                    (q.w * 1000.0).round() as i32,
                ];
                movers.push((at, r, (e, pose)));
            }
            let mut rays = 0;
            for sim in running {
                let slot = match scans.iter().position(|s| s.flow == sim.entity) {
                    Some(k) => k,
                    None => {
                        scans.push(BedScan {
                            flow: sim.entity,
                            seen: Default::default(),
                        });
                        scans.len() - 1
                    }
                };
                let (px, pz) = (sim.nx.div_ceil(BED_PATCH), sim.nz.div_ceil(BED_PATCH));
                let span = BED_PATCH as f64 * sim.cell as f64;
                // Each patch with the movers over it now.
                let mut over: std::collections::BTreeMap<usize, Vec<Pose>> = Default::default();
                let (c, radius) = sim.bounds();
                for (at, r, pose) in &movers {
                    if at.distance(c) > radius + *r as f64 {
                        continue;
                    }
                    let l = sim.local(*at);
                    let r = *r as f64;
                    let lo = ((l - DVec2::splat(r)) / span).floor().max(DVec2::ZERO);
                    let hi = ((l + DVec2::splat(r)) / span)
                        .floor()
                        .min(DVec2::new(px as f64 - 1.0, pz as f64 - 1.0));
                    for pj in lo.y as usize..=hi.y.max(-1.0) as usize {
                        for pi in lo.x as usize..=hi.x.max(-1.0) as usize {
                            if pi < px && pj < pz && lo.x <= hi.x && lo.y <= hi.y {
                                over.entry(pj * px + pi).or_default().push(*pose);
                            }
                        }
                    }
                }
                // And where something stood when last looked at.
                for (&patch, poses) in &scans[slot].seen {
                    if !poses.is_empty() {
                        over.entry(patch).or_default();
                    }
                }
                for (patch, mut poses) in over {
                    poses.sort();
                    if scans[slot].seen.get(&patch).is_some_and(|p| *p == poses)
                        || (poses.is_empty() && !scans[slot].seen.contains_key(&patch))
                    {
                        continue;
                    }
                    let (i0, j0) = ((patch % px) * BED_PATCH, (patch / px) * BED_PATCH);
                    let (i1, j1) = ((i0 + BED_PATCH).min(sim.nx), (j0 + BED_PATCH).min(sim.nz));
                    // Only patches with water in them, or something standing there last time.
                    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
                    let (mut wet, mut had) = (false, false);
                    let mut cells = Vec::with_capacity(BED_PATCH * BED_PATCH);
                    for j in j0..j1 {
                        for i in i0..i1 {
                            let k = j * sim.nx + i;
                            wet |= sim.depth[k] > 0.01;
                            had |= sim.standing[k] > f32::NEG_INFINITY;
                            lo = lo.min(sim.ground[k]);
                            hi = hi.max(sim.bed[k] + sim.depth[k]);
                            cells.push((
                                k,
                                sim.cell_center(i, j),
                                sim.origin.y + sim.ground[k] as f64,
                                sim.origin.y + (sim.bed[k] + sim.depth[k]) as f64,
                            ));
                        }
                    }
                    if !wet && !had {
                        if poses.is_empty() {
                            scans[slot].seen.remove(&patch);
                        } else {
                            scans[slot].seen.insert(patch, poses);
                        }
                        continue;
                    }
                    if rays + 2 * cells.len() > BED_RAYS_PER_STEP && rays > 0 {
                        continue;
                    }
                    rays += 2 * cells.len();
                    let c = sim.cell as f64;
                    let mid = DVec2::new((i0 + i1) as f64 * 0.5 * c, (j0 + j1) as f64 * 0.5 * c);
                    let (bottom, top) = (lo + STANDING_MIN, hi.max(lo + STANDING_MIN) + 0.5);
                    patches.push(BedPatch {
                        flow: sim.entity,
                        patch,
                        poses,
                        center: sim.world(mid, (bottom + top) as f64 * 0.5),
                        half: Vec3::new(
                            (i1 - i0) as f32 * sim.cell * 0.5,
                            (top - bottom) * 0.5,
                            (j1 - j0) as f32 * sim.cell * 0.5,
                        ),
                        yaw: sim.yaw,
                        cells,
                    });
                }
            }
            diagnostics.set("water.bed_patches", patches.len() as f64);
        }
    }
    // The physics queries with the water unlocked (AGENTS.md, "Performance rules").
    let moves = |e: Entity| {
        let kind = |e: Entity| kinds.get(e).ok().map(|b| b.kind);
        let k = kind(e).or_else(|| parents.get(e).ok().and_then(|p| kind(p.parent())));
        matches!(k, Some(BodyKind::Dynamic | BodyKind::Kinematic))
    };
    let mut standing: Vec<(Entity, usize, f32)> = Vec::new();
    if let Some(physics) = &physics {
        for patch in patches {
            let Some(scan) = scans.iter_mut().find(|s| s.flow == patch.flow) else {
                continue;
            };
            let mut found = Vec::new();
            physics.overlap(
                &ColliderShape::Cuboid {
                    half_extents: patch.half,
                },
                patch.center,
                engine_core::math::Quat::from_rotation_y(patch.yaw),
                &QueryFilter::default(),
                &mut found,
            );
            // Rays pass through the fixed things there (scenery, the ground).
            let (moving, fixed): (Vec<Entity>, Vec<Entity>) =
                found.into_iter().partition(|e| moves(*e));
            let filter = QueryFilter {
                exclude: fixed,
                ..Default::default()
            };
            for &(k, at, ground, surface) in &patch.cells {
                let from = surface.max(ground) + 3.0;
                let reach = (from - ground) as f32 + 0.3;
                let top = (!moving.is_empty())
                    .then(|| {
                        physics.raycast(DVec3::new(at.x, from, at.z), Vec3::NEG_Y, reach, &filter)
                    })
                    .flatten()
                    .map(|h| h.point.y)
                    .filter(|y| *y > ground + STANDING_MIN as f64)
                    // Standing on the ground, not floating over it: right above the ground
                    // there is something (a ray starting inside it hits at once).
                    .filter(|_| {
                        physics
                            .raycast(
                                DVec3::new(at.x, ground + 0.05, at.z),
                                Vec3::Y,
                                0.25,
                                &filter,
                            )
                            .is_some_and(|h| h.distance <= 0.2)
                    });
                standing.push((patch.flow, k, top.map_or(f32::NAN, |y| y as f32)));
            }
            if patch.poses.is_empty() {
                scan.seen.remove(&patch.patch);
            } else {
                scan.seen.insert(patch.patch, patch.poses);
            }
        }
    }
    if regrade.is_empty() && standing.is_empty() {
        return;
    }
    let mut state = shared.0.write();
    for sim in state.flows.iter_mut() {
        for &(e, k, h) in &regrade {
            if e == sim.entity && k < sim.ground.len() {
                sim.set_ground(k, h);
            }
        }
        let base = sim.origin.y;
        for &(e, k, top) in &standing {
            if e == sim.entity && k < sim.standing.len() {
                let rel = if top.is_nan() {
                    f32::NEG_INFINITY
                } else {
                    (top as f64 - base) as f32
                };
                sim.set_standing(k, rel);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bodies_sync_in_update_only_once_fixed_steps_stop() {
        let mut world = bevy_ecs::world::World::new();
        world.init_resource::<FramesSinceFixed>();
        let count = |w: &mut bevy_ecs::world::World, n: u32| {
            for _ in 0..n {
                w.run_system_cached(count_frames_system).unwrap();
            }
        };
        count(&mut world, STILL_FRAMES);
        assert!(
            !world.run_system_cached(still).unwrap(),
            "a few frames between steps"
        );
        count(&mut world, 1);
        assert!(
            world.run_system_cached(still).unwrap(),
            "no step for a while: still"
        );
        world.run_system_cached(fixed_ran_system).unwrap();
        assert!(
            !world.run_system_cached(still).unwrap(),
            "a step ran: not still"
        );
    }

    fn lake(x: f64, radius: f32, depth: f32) -> BodyState {
        BodyState {
            entity: Entity::PLACEHOLDER,
            center: DVec3::new(x, 0.0, 0.0),
            yaw: 0.0,
            body: WaterBody {
                bed: WaterBed::Flat { depth_m: depth },
                ..WaterBody::lake(radius)
            },
            waves: WaveSet::default(),
            mean_depth: depth,
            wind: Vec3::ZERO,
            bed: None,
        }
    }

    /// The ripple grid goes over a lake whose edge is near, or farther only for a boat the
    /// camera looks toward (round 26: the fortress stepped a tarn 66 m behind the camera).
    #[test]
    fn the_grid_goes_to_a_far_lake_only_for_a_boat_in_view() {
        let mut state = WaterState::new(64, 0.5);
        // Its edge 70 m off.
        state.bodies.push(lake(100.0, 30.0, 3.0));
        let (focus, half) = (DVec3::ZERO, 32.0);
        assert_eq!(
            ripple_center(&state, focus, half, None),
            DVec2::ZERO,
            "a lake 70 m off with nothing on it"
        );
        state.bodies.push(lake(-60.0, 30.0, 3.0));
        let c = ripple_center(&state, focus, half, None);
        assert!(c.x < -20.0, "a lake 30 m off: {c}");
        state.bodies.pop();
        // A motorboat under way on the far one.
        state.ripples.pending.push(crate::ripples::Disturbance {
            pos: DVec2::new(100.0, 0.0),
            radius: 0.8,
            depth: 0.07,
            press: 0.05,
            keel: Vec2::new(2.3, 0.0),
            ..Default::default()
        });
        let looking = |x: f32| Some((DVec3::new(0.0, 2.0, 0.0), Vec3::new(x, -0.1, 0.0)));
        let c = ripple_center(&state, focus, half, looking(1.0));
        assert!(c.x > 50.0, "looking at the boat: {c}");
        assert_eq!(
            ripple_center(&state, focus, half, looking(-1.0)),
            DVec2::ZERO,
            "looking away from it"
        );
    }

    /// A lake streaming in under a grid that stays put is read over a few steps, nearest the
    /// focus first, and the cells not read again yet keep their old depths meanwhile.
    #[test]
    fn a_lake_streaming_in_is_read_over_a_few_steps() {
        engine_core::tasks::init_task_pools();
        let (n, cell) = (256usize, 0.25f32);
        let origin = DVec2::splat(-32.0);
        let ground = Ground::default();
        let mut still = StillDepths::default();
        let old = vec![lake(0.0, 100.0, 3.0)];
        still.read((origin, n, cell, 1), &old, &ground, 0.0, DVec2::ZERO);
        assert_eq!(still.unread, 0, "the first read is whole");
        // A deeper lake comes in over it.
        let new = vec![lake(0.0, 100.0, 3.0), lake(0.0, 100.0, 5.0)];
        still.read((origin, n, cell, 2), &new, &ground, 0.0, DVec2::ZERO);
        assert_eq!(still.unread, n * n - RELAYOUT_READS);
        let middle = (n / 2) * n + n / 2;
        assert_eq!(still.at_cell(middle), 5.0, "nearest the focus first");
        assert_eq!(
            still.at_cell(0),
            3.0,
            "a far corner keeps its old depth meanwhile"
        );
        let mut steps = 1;
        while still.unread > 0 {
            still.read((origin, n, cell, 2), &new, &ground, 0.0, DVec2::ZERO);
            steps += 1;
        }
        assert_eq!(steps, (n * n).div_ceil(RELAYOUT_READS));
        assert_eq!(still.at_cell(0), 5.0);
        assert!(still.prior.is_empty());
    }

    /// In a game the depths are read on a worker: no step reads any itself, the old depths
    /// show until the job is in, and once all are in they are what a read in the step finds.
    #[test]
    fn in_a_game_still_depths_are_read_on_workers_with_the_same_result() {
        engine_core::tasks::init_task_pools();
        let (n, cell) = (128usize, 0.25f32);
        let origin = DVec2::splat(-16.0);
        let ground = Ground::default();
        let lakes = vec![lake(0.0, 100.0, 3.0), lake(-30.0, 25.0, 6.0)];
        let mut here = StillDepths::default();
        here.read((origin, n, cell, 1), &lakes, &ground, 0.0, DVec2::ZERO);
        assert_eq!(here.unread, 0);
        let mut game = StillDepths {
            off_frame: true,
            spread_first: true,
            ..Default::default()
        };
        game.read((origin, n, cell, 1), &lakes, &ground, 0.0, DVec2::ZERO);
        assert_eq!(game.unread, n * n, "nothing read in the step");
        assert!(game.at_cell(0).is_nan());
        let mut steps = 0;
        while game.unread > 0 {
            std::thread::sleep(std::time::Duration::from_millis(1));
            game.read((origin, n, cell, 1), &lakes, &ground, 0.0, DVec2::ZERO);
            steps += 1;
            assert!(steps < 10_000, "the job never came in");
        }
        for k in 0..n * n {
            let (a, b) = (here.at_cell(k), game.at_cell(k));
            assert!(a == b || (a.is_nan() && b.is_nan()), "{k}: {a} {b}");
        }
        // The grid moves while a read is under way: that read is dropped, and the new grid's
        // cells come in all the same.
        let moved = origin + DVec2::new(8.0, 0.0);
        game.read((moved, n, cell, 1), &lakes, &ground, 0.0, DVec2::ZERO);
        game.read(
            (moved + DVec2::X, n, cell, 1),
            &lakes,
            &ground,
            0.0,
            DVec2::ZERO,
        );
        let mut steps = 0;
        while game.unread > 0 {
            std::thread::sleep(std::time::Duration::from_millis(1));
            game.read(
                (moved + DVec2::X, n, cell, 1),
                &lakes,
                &ground,
                0.0,
                DVec2::ZERO,
            );
            steps += 1;
            assert!(steps < 10_000, "the job never came in");
        }
        assert_eq!(game.at, Some((moved + DVec2::X, n, cell, 1)));
    }
}
