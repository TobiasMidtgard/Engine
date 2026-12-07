//! Smoke systems: volumes, sources, everything that pushes smoke around, and the step.

use engine_core::math::{DVec2, DVec3, UVec3, Vec3};
use engine_core::prelude::*;
use engine_render::Camera;
use engine_world::{
    FocusPoints, Ground, Indoors, ProjectileTrace, SimulationRange, SmokeEmission, WeatherState,
    WindField, WorldImpulse,
};

use std::sync::{Arc, Mutex, mpsc};

use engine_core::tasks::AsyncComputeTaskPool;

use crate::domain::{AIR, Change, Domain, INDOOR, StepParams, WALL};
use crate::settings::SmokeSettings;

/// A box where smoke is simulated, its `Transform` at the center of its floor. Smoke released
/// inside it stays in it; elsewhere the module makes volumes on its own
/// (`SmokeSettings::auto_size_m`). Place one over a battlefield, a burning town or a valley
/// that fills with smoke.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmokeVolume {
    /// Size, meters (x, y, z).
    pub size: [f32; 3],
    /// Voxel size, meters (smaller is sharper and costlier: 0.25 for a room, 1–2 for a valley).
    pub cell_m: f32,
}

impl Default for SmokeVolume {
    fn default() -> Self {
        Self {
            size: [32.0, 16.0, 32.0],
            cell_m: 0.5,
        }
    }
}

/// Something that keeps releasing smoke: a smoke grenade, a chimney, a steam vent, a flare.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmokeSource {
    /// kg per second (a smoke grenade ≈ 0.05, a chimney ≈ 0.01).
    pub rate_kg_s: f32,
    /// Radius of the release, m.
    pub radius: f32,
    /// Gas temperature, °C (hot smoke rises; 20 °C stays low and spreads).
    pub temperature_c: f32,
    /// Release velocity (world axes), m/s.
    pub velocity: [f32; 3],
    /// Smoke color (linear albedo): white [0.9, 0.9, 0.9], soot [0.05, 0.05, 0.05], red signal
    /// smoke [0.85, 0.12, 0.1].
    pub color: [f32; 3],
    /// Gas released with the smoke, m³/s: pushes the air out so the cloud billows (a smoke
    /// grenade's cloud grows to several meters in seconds; a chimney's barely does).
    pub gas_m3_s: f32,
    /// Seconds it runs for (0 = forever); it stops by itself after that.
    pub duration_secs: f32,
    /// Seconds it has run.
    pub age_secs: f32,
    pub active: bool,
}

impl Default for SmokeSource {
    fn default() -> Self {
        Self {
            rate_kg_s: 0.05,
            radius: 0.4,
            temperature_c: 60.0,
            velocity: [0.0, 1.5, 0.0],
            color: [0.85, 0.85, 0.85],
            gas_m3_s: 0.0,
            duration_secs: 0.0,
            age_secs: 0.0,
            active: true,
        }
    }
}

impl SmokeSource {
    /// A smoke grenade's worth: `secs` of thick, slightly warm smoke.
    pub fn grenade(color: [f32; 3], secs: f32) -> Self {
        Self {
            rate_kg_s: 0.08,
            radius: 0.35,
            temperature_c: 45.0,
            velocity: [0.0, 1.0, 0.0],
            color,
            gas_m3_s: 15.0,
            duration_secs: secs,
            ..Default::default()
        }
    }
}

/// Something that moves through smoke and stirs it: a car, a character, a helicopter's body.
/// The smoke inside its ball moves with it and gets pushed out of the way.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmokeObstacle {
    pub radius: f32,
}

impl Default for SmokeObstacle {
    fn default() -> Self {
        Self { radius: 1.0 }
    }
}

/// A fan, vent or rotor downwash that blows air (and the smoke in it) along the entity's
/// forward direction (local -Z). It also stirs the shared `WindField`, so grass and particles
/// nearby feel it too.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmokeFan {
    /// Air speed at the fan, m/s.
    pub speed: f32,
    /// Radius of the jet, m.
    pub radius: f32,
    /// How far the jet reaches, m.
    pub reach: f32,
    pub on: bool,
}

impl Default for SmokeFan {
    fn default() -> Self {
        Self {
            speed: 8.0,
            radius: 1.5,
            reach: 12.0,
            on: true,
        }
    }
}

/// Where an obstacle was last step (to know how fast it moves).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SmokeObstacleTrack {
    last: Option<DVec3>,
}

impl SmokeObstacleTrack {
    /// Where it was, in a new reference frame, so a world shift doesn't look like a dash.
    pub(crate) fn shift(&mut self, s: &engine_world::WorldShift) {
        self.last = self.last.map(|p| s.point(p));
    }
}

/// One simulated volume.
#[derive(Debug, Clone)]
pub struct SmokeDomain {
    pub id: u32,
    /// The `SmokeVolume` entity, or `None` for volumes made around released smoke.
    pub owner: Option<Entity>,
    pub domain: Domain,
    /// Seconds with no smoke in it.
    pub empty_secs: f32,
    /// Far from every focus: it keeps its smoke as it was and doesn't step until someone
    /// comes back.
    pub resting: bool,
    /// Steps of the simulation clock per step of this volume: 2 while its smoke fills more
    /// than [`BIG_VOLUME_VOXELS`] (a meadow fire's plume), so it costs half as much. Its
    /// steps are twice as long; semi-Lagrangian smoke takes that in its stride.
    pub stride: u32,
    /// Seconds of simulation clock since it last stepped.
    pub owed_secs: f32,
    /// Seconds of simulation clock since the air it shows now was made (since its step
    /// landed), and that step's length: the renderer fades from the step before to it over
    /// that long ([`progress`](Self::progress)).
    pub shown_secs: f32,
    pub shown_dt: f32,
    /// Its step running on a background task, if one is.
    pub background: Background,
    /// The air's densities as its last background step left them, and the version of the
    /// air they are of: the step's task copies them out for [`crate::obscurance`], so the
    /// frame doesn't.
    pub(crate) stepped_density: Option<(u64, Arc<Vec<f32>>)>,
}

/// A volume's step running on a background task: it steps a copy of the air, and the copy
/// replaces the air when it is done, with what was done to the air meanwhile done to it again.
#[derive(Default)]
pub struct Background {
    job: Option<Mutex<mpsc::Receiver<Stepped>>>,
    /// Changes made to the air since the job started.
    pending: Vec<Change>,
    /// The air before the last step landed: memory for the next job's copy.
    spare: Option<Domain>,
    /// The air as the last step left it, copied by that step's task for the next step to
    /// work on: copying a big volume's air on the frame was most of what a step cost it
    /// (0.5 ms for the field's volume). A stepping volume so holds its air three times.
    ahead: Option<Domain>,
    /// What was done to the air since `ahead` was copied; the next step's task does it to
    /// the copy first.
    since: Vec<Change>,
    /// The running step's length, seconds.
    dt: f32,
}

/// Most changes kept for the copy [`Background::ahead`]: a volume that is changed this often
/// without stepping (bodies moving through clear air) gives the copy up.
const MAX_SINCE: usize = 4096;

/// What a background step sends back.
struct Stepped {
    air: Domain,
    /// A copy of `air` for the next step to work on.
    ahead: Domain,
    /// `air`'s densities, for [`crate::obscurance`].
    density: Vec<f32>,
}

impl Background {
    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    /// Give up the copy made for the next step: the air changed in a way the copy can't be
    /// told about, or stopped stepping. Its memory is kept for the next copy if none is.
    fn forget_ahead(&mut self) {
        self.since.clear();
        if let Some(a) = self.ahead.take() {
            self.spare.get_or_insert(a);
        }
    }
}

/// A copy of a volume doesn't take its running step with it.
impl Clone for Background {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl std::fmt::Debug for Background {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Background")
            .field("running", &self.running())
            .field("pending", &self.pending.len())
            .finish()
    }
}

/// Active voxels above which a volume steps at most every other tick.
pub const BIG_VOLUME_VOXELS: u32 = 40_000;

/// Most ticks of the simulation clock one step of a volume may cover.
pub const MAX_STRIDE: u32 = 4;

/// How far smoke may move in one step, voxels (see [`Domain::steady_secs`]).
pub const STEP_CELLS: f32 = 1.0;

impl SmokeDomain {
    /// Ticks (of `tick` seconds) until this volume's next step: as many as its smoke takes to
    /// move a voxel, up to [`MAX_STRIDE`], so slow smoke, drifting dust and fog step a few
    /// times a second and a fast plume or a blast every tick (the renderer cross-fades between
    /// steps); a big volume at least every other tick, so it costs half as much. Steps grow
    /// longer one tick at a time, so fresh smoke that is about to speed up (a hot puff that
    /// has not risen yet) gets a few short steps first.
    pub fn next_stride(&self, tick: f32) -> u32 {
        let fit = (self.domain.steady_secs(STEP_CELLS) / tick.max(1e-4)).floor();
        let least = if self.domain.active_voxels > BIG_VOLUME_VOXELS {
            2
        } else {
            1
        };
        (fit.min(MAX_STRIDE as f32) as u32)
            .min(self.stride + 1)
            .max(least)
    }

    /// How far to draw it from the step before to the air it shows now (0..1), for drawing
    /// smoothly between steps; `clock` is the simulation clock's own progress. It counts from
    /// when that air landed, not from when the step started: a step running in the background
    /// lands a tick or more after it starts, and counting from its start showed the old air
    /// again for that long each step (the smoke shook back and forth).
    pub fn progress(&self, clock: f32, settings: &SmokeSettings) -> f32 {
        let step = 1.0 / settings.sim_hz.clamp(1.0, 120.0);
        ((self.shown_secs + clock * step) / self.shown_dt.max(step)).clamp(0.0, 1.0)
    }

    /// The air it shows was just made by a step `dt` long.
    fn shown(&mut self, dt: f32) {
        self.shown_secs = 0.0;
        self.shown_dt = dt;
    }

    /// Do `c` to the air. While a step runs in the background, `c` is kept and done to that
    /// step's air when it lands instead: the air on show is replaced then, and the picture
    /// only changes then, so doing it to both cost the frame every puff, bullet and fan twice
    /// (in play a step is nearly always running). Clearing shows at once.
    pub fn change(&mut self, c: Change) {
        let b = &mut self.background;
        if b.running() {
            if c == Change::Clear {
                self.domain.apply(&c);
            }
            b.pending.push(c);
            return;
        }
        self.domain.apply(&c);
        if b.ahead.is_some() {
            if c == Change::Clear {
                b.since.clear();
            }
            if b.since.len() < MAX_SINCE {
                b.since.push(c);
            } else {
                b.forget_ahead();
            }
        }
    }

    /// Forget the step running in the background, if one is: the air stays as it shows and
    /// that step is skipped. Anything that changes the air other than by
    /// [`change`](Self::change) (a world shift, a new floor, fog, a step on the spot) does this
    /// first. It never waits: a system waiting on a worker that waits on the compute threads
    /// can hold them all up.
    pub fn drop_running(&mut self) {
        self.background.job = None;
        self.settle_pending();
        self.background.forget_ahead();
    }

    /// Do what was kept for a step that will not land to the air on show (what came before
    /// a clearing is gone with it, and the clearing itself shows already).
    fn settle_pending(&mut self) {
        let pending = std::mem::take(&mut self.background.pending);
        let from = pending
            .iter()
            .rposition(|c| *c == Change::Clear)
            .map_or(0, |i| i + 1);
        for c in &pending[from..] {
            self.domain.apply(c);
        }
    }

    /// Put the background step in place if it is done (or `wait` for it); true when none
    /// runs any more.
    fn land(&mut self, wait: bool) -> bool {
        let Some(job) = self.background.job.as_mut() else {
            return true;
        };
        let rx = job.get_mut().unwrap_or_else(|e| e.into_inner());
        let stepped = if wait {
            rx.recv().ok()
        } else {
            match rx.try_recv() {
                Ok(d) => Some(d),
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => None,
            }
        };
        self.background.job = None;
        // A step that died leaves the air as it is, with what was done meanwhile.
        if stepped.is_none() {
            self.settle_pending();
        }
        let pending = std::mem::take(&mut self.background.pending);
        if let Some(Stepped {
            air: mut stepped,
            ahead,
            density,
        }) = stepped
        {
            for c in &pending {
                stepped.apply(c);
            }
            stepped.version = stepped.version.max(self.domain.version) + 1;
            stepped.resampled = self.domain.resampled;
            // The densities were copied before what was done meanwhile: the next step's copy
            // has that. Cleared air has no next step, so its copy is made from the air.
            self.stepped_density =
                (!pending.contains(&Change::Clear)).then(|| (stepped.version, Arc::new(density)));
            self.background.spare = Some(std::mem::replace(&mut self.domain, stepped));
            self.background.ahead = Some(ahead);
            self.background.since = pending;
            let dt = self.background.dt;
            self.shown(dt);
        }
        true
    }

    /// Step a copy of the air on `pool`, in `wind` (a snapshot of the wind as it is now: the
    /// task samples it, which cost the frame more than copying the air did); it lands at a
    /// later [`land`](Self::land).
    fn start(
        &mut self,
        pool: &AsyncComputeTaskPool,
        params: StepParams,
        wind: impl Fn(DVec3) -> Vec3 + Send + Sync + 'static,
    ) {
        let b = &mut self.background;
        // The copy the last step's task made, with what was done since still to do to it;
        // without one (the first step, or the air changed some other way) a copy made here.
        let since = std::mem::take(&mut b.since);
        let (mut work, since) = match (b.ahead.take(), b.spare.take()) {
            (Some(a), spare) => {
                b.spare = spare;
                (a, since)
            }
            (None, Some(mut w)) => {
                let _span = tracing::info_span!("smoke step: copy air").entered();
                w.copy_from(&self.domain);
                (w, Vec::new())
            }
            (None, None) => {
                let _span = tracing::info_span!("smoke step: copy air").entered();
                (self.domain.clone(), Vec::new())
            }
        };
        // Memory for the copy this step's task makes for the next one.
        let spare = b.spare.take();
        b.dt = params.dt;
        let (tx, rx) = mpsc::channel();
        pool.spawn(async move {
            for c in &since {
                work.apply(c);
            }
            work.sample_wind(&wind);
            work.step_sampled(&params);
            let density = crate::obscurance::densities(&work.voxels, &work.walls, work.dims);
            let ahead = match spare {
                Some(mut a) => {
                    a.copy_from(&work);
                    a
                }
                None => work.clone(),
            };
            let _ = tx.send(Stepped {
                air: work,
                ahead,
                density,
            });
        })
        .detach();
        b.job = Some(Mutex::new(rx));
    }
}

/// Every smoke volume.
#[derive(Resource, Debug, Clone, Default)]
pub struct SmokeDomains {
    pub list: Vec<SmokeDomain>,
    next_id: u32,
}

impl SmokeDomains {
    /// The volume that holds a point, if any: explicit volumes first, and of those the one
    /// with the finest cells, so a small fine box inside a big coarse one (a campfire's wisp
    /// in a meadow's air) gets the smoke released in it.
    pub fn find(&self, p: DVec3) -> Option<usize> {
        let mut best: Option<usize> = None;
        for (i, d) in self.list.iter().enumerate() {
            if d.owner.is_some()
                && d.domain.contains(p)
                && best.is_none_or(|b| d.domain.cell < self.list[b].domain.cell)
            {
                best = Some(i);
            }
        }
        best.or_else(|| self.list.iter().position(|d| d.domain.contains(p)))
    }

    pub fn add(&mut self, owner: Option<Entity>, domain: Domain) -> usize {
        self.next_id += 1;
        self.list.push(SmokeDomain {
            id: self.next_id,
            owner,
            domain,
            empty_secs: 0.0,
            resting: false,
            stride: 1,
            owed_secs: 0.0,
            shown_secs: 0.0,
            shown_dt: 0.0,
            background: Background::default(),
            stepped_density: None,
        });
        self.list.len() - 1
    }

    /// Step the first volume once on a background task and land it, clearing it meanwhile
    /// if `clear_meanwhile`.
    #[cfg(test)]
    pub(crate) fn step_in_background_for_test(&mut self, clear_meanwhile: bool) {
        let d = &mut self.list[0];
        let params = SmokeSettings::default().step_params(0.05, 15.0);
        d.start(AsyncComputeTaskPool::get(), params, |_| Vec3::X);
        if clear_meanwhile {
            d.change(Change::Clear);
        }
        d.land(true);
    }

    /// Smoke density at a point, kg/m³.
    pub fn density(&self, p: DVec3) -> f32 {
        self.find(p)
            .map(|i| self.list[i].domain.sample(p).density)
            .unwrap_or(0.0)
    }

    /// Fraction of light that gets from `a` to `b` through every volume (1 = clear).
    pub fn transmittance(&self, a: DVec3, b: DVec3, extinction: f32) -> f32 {
        self.list
            .iter()
            .map(|d| d.domain.transmittance(a, b, extinction))
            .product()
    }

    /// Smoke in all volumes, kg.
    pub fn mass_kg(&self) -> f32 {
        self.list.iter().map(|d| d.domain.mass_kg).sum()
    }
}

/// A bullet's path, kept a moment so the renderer can draw the sharp tunnel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tunnel {
    pub from: DVec3,
    pub to: DVec3,
    pub radius: f32,
    pub age: f32,
}

/// Recent bullet tunnels.
#[derive(Resource, Debug, Clone, Default)]
pub struct SmokeTunnels {
    pub list: Vec<Tunnel>,
}

/// Asked of the smoke module through its API.
#[derive(Debug, Clone, Copy)]
pub enum SmokeCommand {
    Emit(SmokeEmission, Vec3),
    Clear,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct SmokeCommands(pub Vec<SmokeCommand>);

#[derive(Resource, Debug, Clone, Default)]
pub struct SmokeClock {
    acc: f32,
    /// Where smoke is awake: the foci, or the active cameras when there are none ([`watch`]).
    points: Vec<DVec3>,
    /// The last step's volumes stepped, volumes still waiting on their last step, and its time
    /// on the frame, ms (published by [`watch`]).
    stepped: u32,
    waiting: u32,
    step_ms: f64,
}

impl SmokeClock {
    /// How far world time is toward the next simulation step (0..1), for drawing smoothly
    /// between steps.
    pub fn progress(&self, settings: &SmokeSettings) -> f32 {
        (self.acc * settings.sim_hz.clamp(1.0, 120.0)).clamp(0.0, 1.0)
    }
}

/// Albedo of smoke `darkness` (0 white steam .. 1 black soot).
pub fn albedo_of(darkness: f32) -> Vec3 {
    let a = 0.92 + (0.06 - 0.92) * darkness.clamp(0.0, 1.0);
    // Wood smoke is a touch warm when thin, soot is neutral.
    Vec3::new(a, a * 0.985, a * 0.96)
}

fn ground_floor(ground: &Ground) -> impl Fn(f64, f64) -> Option<f64> + Sync + '_ {
    move |x, z| ground.height(DVec3::new(x, 1.0e5, z))
}

/// Volumes whose air is being made on a worker, with the box each will fill. Smoke released
/// in one meanwhile is let go rather than given a volume of its own.
#[derive(Resource, Default)]
pub struct VolumesMaking(Vec<Making>);

struct Making {
    owner: Entity,
    origin: DVec3,
    cell: f32,
    dims: UVec3,
    made: Mutex<mpsc::Receiver<Domain>>,
}

impl VolumesMaking {
    /// Volumes still being made.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn covers(&self, p: DVec3) -> bool {
        self.0.iter().any(|m| {
            let size = m.dims.as_dvec3() * m.cell as f64;
            p.cmpge(m.origin).all() && p.cmplt(m.origin + size).all()
        })
    }
}

/// The box a volume component asks for: origin, cell, voxels.
fn volume_box(v: &SmokeVolume, gt: &GlobalTransform) -> (DVec3, f32, UVec3) {
    let cell = v.cell_m.max(0.05);
    let dims = (Vec3::from(v.size) / cell)
        .ceil()
        .as_uvec3()
        .clamp(UVec3::splat(4), UVec3::splat(256));
    let size = dims.as_dvec3() * cell as f64;
    let base = gt.translation();
    let origin = DVec3::new(base.x - size.x * 0.5, base.y, base.z - size.z * 0.5);
    (origin, cell, dims)
}

/// Keep volumes in sync with `SmokeVolume` components (made again when one moves or changes;
/// one a world shift moved along with its entity is kept), and measure the ground again under
/// volumes the world turned.
///
/// A new volume's air and floor (a ground query per column: 0.55 s for the smoke range's
/// 6,700 columns on the session VM, as the range streamed in) are made on a worker in play
/// and land at a later step; with a manual clock (tests, tours) or no worker pool, at once.
pub fn sync_volumes(
    q: Query<(Entity, &SmokeVolume, &GlobalTransform)>,
    mut removed: RemovedComponents<SmokeVolume>,
    mut domains: ResMut<SmokeDomains>,
    mut making: ResMut<VolumesMaking>,
    ground: Res<Ground>,
    time: Res<Time>,
) {
    for e in removed.read() {
        domains.list.retain(|d| d.owner != Some(e));
        making.0.retain(|m| m.owner != e);
    }
    for d in &mut domains.list {
        if d.domain.floor_stale {
            d.drop_running();
            d.domain.set_floor(ground_floor(&ground));
            d.domain.floor_stale = false;
        }
    }
    // Volumes made since the last step, if still wanted where they were made (one that moved
    // meanwhile, by a world shift or a turn, is made again below).
    let wanted: Vec<(Entity, DVec3, f32, UVec3)> = q
        .iter()
        .map(|(e, v, gt)| {
            let (o, c, d) = volume_box(v, gt);
            (e, o, c, d)
        })
        .collect();
    making.0.retain(|m| {
        let Ok(domain) = m.made.lock().unwrap().try_recv() else {
            return true;
        };
        let still = wanted.iter().any(|&(e, o, c, d)| {
            e == m.owner && c == m.cell && d == m.dims && o.distance_squared(m.origin) < 1e-6
        });
        if still {
            domains.list.retain(|d| d.owner != Some(m.owner));
            domains.add(Some(m.owner), domain);
        }
        false
    });
    let manual = matches!(time.source(), engine_core::time::TimeSource::Manual { .. });
    let pool = AsyncComputeTaskPool::try_get().filter(|_| !manual);
    for (e, origin, cell, dims) in wanted {
        let same = domains.list.iter().any(|d| {
            d.owner == Some(e)
                && d.domain.dims == dims
                && d.domain.cell == cell
                && d.domain.origin.distance_squared(origin) < 1e-6
        });
        if same || making.0.iter().any(|m| m.owner == e) {
            continue;
        }
        let Some(pool) = pool else {
            domains.list.retain(|d| d.owner != Some(e));
            let mut domain = Domain::new(origin, cell, dims);
            domain.set_floor(ground_floor(&ground));
            domains.add(Some(e), domain);
            continue;
        };
        let ground = ground.clone();
        let (tx, rx) = mpsc::channel();
        pool.spawn(async move {
            let _span = tracing::info_span!("smoke: make a volume").entered();
            let mut domain = Domain::new(origin, cell, dims);
            domain.set_floor(ground_floor(&ground));
            let _ = tx.send(domain);
        })
        .detach();
        making.0.push(Making {
            owner: e,
            origin,
            cell,
            dims,
            made: Mutex::new(rx),
        });
    }
}

/// Smoke from emissions, sources and the API, into the volumes (making volumes as needed).
#[allow(clippy::too_many_arguments)]
pub fn release(
    time: Res<Time>,
    settings: Res<SmokeSettings>,
    mut emissions: MessageReader<SmokeEmission>,
    mut commands_queue: ResMut<SmokeCommands>,
    mut sources: Query<(&GlobalTransform, &mut SmokeSource)>,
    mut domains: ResMut<SmokeDomains>,
    weather: Res<WeatherState>,
    ground: Res<Ground>,
    (focus, range): (Res<FocusPoints>, Option<Res<SimulationRange>>),
    making: Res<VolumesMaking>,
    indoors: Res<Indoors>,
) {
    let mut list: Vec<Puff> = Vec::new();
    for e in emissions.read() {
        list.push((*e, albedo_of(e.darkness), 0.0));
    }
    for c in std::mem::take(&mut commands_queue.0) {
        match c {
            SmokeCommand::Emit(e, albedo) => list.push((e, albedo, 0.0)),
            SmokeCommand::Clear => {
                for d in &mut domains.list {
                    d.change(Change::Clear);
                }
            }
        }
    }
    let dt = time.delta_secs();
    for (gt, mut s) in &mut sources {
        if let Some(puff) = run_source(&mut s, gt.translation(), dt) {
            list.push(puff);
        }
    }
    // Smoke released where the world rests (far from every focus) is let go: a volume made
    // for it there would never step, and making one costs a ground query per column.
    if let Some(range) = range
        && !focus.points.is_empty()
    {
        let far = range.active_m * (1.0 + range.hysteresis.max(0.0));
        list.retain(|(e, ..)| focus.distance(e.position) <= far);
    }
    // A volume still being made there takes the smoke once it is in.
    if !making.0.is_empty() {
        list.retain(|(e, ..)| !making.covers(e.position));
    }
    if settings.enabled {
        // Nearest first: when volumes run short (a lane of chimneys), the smoke nearest the
        // player gets them.
        let focus = (!focus.points.is_empty()).then_some(&*focus);
        if let Some(f) = focus {
            list.sort_by(|a, b| {
                f.distance(a.0.position)
                    .total_cmp(&f.distance(b.0.position))
            });
        }
        deposit(
            &mut domains,
            &settings,
            &ground,
            &indoors,
            weather.temperature_c,
            list,
            focus,
        );
    }
}

/// Released smoke: what, its color, and the gas released with it (m³).
type Puff = (SmokeEmission, Vec3, f32);

/// Age a source by `dt` and return what it released.
fn run_source(s: &mut SmokeSource, at: DVec3, dt: f32) -> Option<Puff> {
    if !s.active || dt <= 0.0 {
        return None;
    }
    s.age_secs += dt;
    if s.duration_secs > 0.0 && s.age_secs > s.duration_secs {
        s.active = false;
        return None;
    }
    // Grenades sputter out at the end.
    let fade = if s.duration_secs > 0.0 {
        (1.0 - (s.age_secs / s.duration_secs).powi(4)).max(0.0)
    } else {
        1.0
    };
    Some((
        SmokeEmission {
            position: at,
            velocity: Vec3::from(s.velocity),
            radius: s.radius,
            mass_kg: s.rate_kg_s * dt * fade,
            temperature_c: s.temperature_c,
            darkness: 0.0,
        },
        Vec3::from(s.color),
        s.gas_m3_s * dt * fade,
    ))
}

/// The volume made round released smoke outdoors (not a `SmokeVolume`, a building's or fog)
/// farthest from `focus`, if it is well farther than `p`: 30 m and half as far again, so two
/// chimneys don't take a volume from each other back and forth.
fn far_volume(domains: &SmokeDomains, focus: &FocusPoints, p: DVec3) -> Option<usize> {
    let near = focus.distance(p);
    domains
        .list
        .iter()
        .enumerate()
        .filter(|(_, d)| {
            d.owner.is_none() && !d.domain.fog && d.domain.cell > BUILDING_CELL_M * 1.5
        })
        .map(|(i, d)| (i, focus.distance(d.domain.center())))
        .filter(|&(_, far)| far > near * 1.5 + 30.0)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Put released smoke into the volume holding it, making a volume around it if none does.
fn deposit(
    domains: &mut SmokeDomains,
    settings: &SmokeSettings,
    ground: &Ground,
    indoors: &Indoors,
    ambient_c: f32,
    list: Vec<Puff>,
    focus: Option<&FocusPoints>,
) {
    for (e, albedo, gas) in list {
        if e.mass_kg <= 0.0 && gas <= 0.0 {
            continue;
        }
        // Indoors smoke needs a volume fine enough for walls and doorways; just outside a
        // building, the building's volume takes it so it carries on out of the window.
        let fine = domains
            .list
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                d.domain.cell <= BUILDING_CELL_M * 1.5 && d.domain.contains(e.position)
            })
            .min_by(|a, b| a.1.domain.cell.total_cmp(&b.1.domain.cell))
            .map(|(i, _)| i);
        let room = indoors.room_at(e.position).filter(|r| r.indoor);
        let found = fine.or_else(|| domains.find(e.position));
        let i = match found {
            Some(i) if fine.is_some() || room.is_none() => i,
            _ if domains.list.len() >= settings.max_volumes as usize => match found {
                Some(i) => i,
                None => match focus.and_then(|f| far_volume(domains, f, e.position)) {
                    // Out of volumes: one made round smoke far off (another chimney down
                    // the valley) gives way to this nearer one.
                    Some(far) => {
                        domains.list.remove(far);
                        domains.add(None, auto_domain(settings, e.position, e.radius, ground))
                    }
                    None => continue,
                },
            },
            _ => match room {
                Some(room) => domains.add(None, building_domain(indoors, &room.name, ground)),
                None => domains.add(None, auto_domain(settings, e.position, e.radius, ground)),
            },
        };
        let d = &mut domains.list[i];
        d.change(Change::Splat {
            at: e.position,
            radius: e.radius,
            mass_kg: e.mass_kg,
            heat_c: (e.temperature_c - ambient_c).max(0.0),
            vel: e.velocity,
            albedo,
        });
        d.change(Change::Inflate {
            at: e.position,
            radius: e.radius,
            gas_m3: gas,
        });
    }
}

/// Size of the wind's eddies that smoke feels, m. Near the ground the biggest eddies are
/// about as big as their height; tens of meters is what tears and sways a fire's plume.
const EDDY_M: f64 = 14.0;

/// The wind at `p` with its eddies: the steady wind (`WindField::sample`) plus gusts that
/// change its direction too, about `turbulence` × its speed across and along it and half that
/// up and down (the air near the ground is never steady). The eddy pattern drifts with the
/// wind and slowly changes as it goes, so a plume meanders, puffs and spreads.
pub fn turbulent_wind(wind: &WindField, p: DVec3, turbulence: f32, time: f64) -> Vec3 {
    let steady = wind.sample(p);
    let speed = wind.prevailing.length();
    if turbulence <= 0.0 || speed < 0.05 {
        return steady;
    }
    let q = (p - wind.gust_origin - wind.prevailing.as_dvec3() * time) / EDDY_M;
    let n = |seed: u64| {
        let a = engine_core::math::noise::perlin3(q.x, q.y, q.z + time * 0.04, seed);
        let b = engine_core::math::noise::perlin3(
            q.x * 2.3 + 17.0,
            q.y * 2.3,
            q.z * 2.3 + time * 0.1,
            seed + 1,
        );
        a + 0.45 * b
    };
    // Perlin noise's spread is about a third of its range.
    let eddy = Vec3::new(n(0xEDD1), 0.5 * n(0xEDD3), n(0xEDD5)) * (3.0 * speed * turbulence);
    steady + eddy
}

/// Run `secs` of sources and simulation at once (no bullets or blasts), e.g. so a demo
/// starts with its smoke already built up. Volumes must exist (`SmokeDomains`).
pub fn fast_forward(world: &mut World, secs: f32) {
    let settings = world
        .resource::<SmokeSettings>()
        .in_weather(world.resource::<WeatherState>());
    if !settings.enabled || secs <= 0.0 {
        return;
    }
    let dt = 1.0 / settings.sim_hz.clamp(1.0, 120.0);
    let ambient = world.resource::<WeatherState>().temperature_c;
    let params = settings.step_params(dt, ambient);
    for d in &mut world.resource_mut::<SmokeDomains>().list {
        d.drop_running();
    }
    let mut q = world.query::<(&GlobalTransform, &mut SmokeSource)>();
    let start = world.resource::<WindField>().time as f64;
    for i in 0..(secs / dt).ceil() as u32 {
        let puffs: Vec<_> = q
            .iter_mut(world)
            .filter_map(|(gt, mut s)| run_source(&mut s, gt.translation(), dt))
            .collect();
        world.resource_scope(|world, mut domains: Mut<SmokeDomains>| {
            let ground = world.resource::<Ground>();
            let indoors = world.resource::<Indoors>();
            deposit(
                &mut domains,
                &settings,
                ground,
                indoors,
                ambient,
                puffs,
                None,
            );
            let wind = world.resource::<WindField>();
            let time = start + i as f64 * dt as f64;
            let wind_fn = |p: DVec3| turbulent_wind(wind, p, settings.turbulence, time);
            for d in &mut domains.list {
                d.domain.step(&params, &wind_fn);
            }
        });
    }
}

/// Voxel size of a building's own volume, m: walls a voxel or two thick, doors a few wide.
pub const BUILDING_CELL_M: f32 = 0.25;

/// The rooms joined to `start` by doors, stairs and hatches (a whole building).
fn building_rooms<'a>(
    indoors: &'a Indoors,
    start: &str,
) -> Vec<&'a engine_world::interior::RoomEntry> {
    let mut names: Vec<&str> = vec![start];
    let mut k = 0;
    while k < names.len() {
        let here = names[k];
        for p in indoors.portals_of(here) {
            for other in [p.portal.front.as_str(), p.portal.back.as_str()] {
                if !other.is_empty() && !names.contains(&other) {
                    names.push(other);
                }
            }
        }
        k += 1;
    }
    indoors
        .rooms
        .iter()
        .filter(|r| r.indoor && names.contains(&r.name.as_str()))
        .collect()
}

/// World bounds of rooms' boxes.
fn rooms_bounds(rooms: &[&engine_world::interior::RoomEntry]) -> Option<(DVec3, DVec3)> {
    let mut lo = DVec3::splat(f64::MAX);
    let mut hi = DVec3::splat(f64::MIN);
    for r in rooms {
        let to_world = r.to_local.inverse();
        for b in &r.boxes {
            for i in 0..8 {
                let s = Vec3::new(
                    if i & 1 == 0 { -1.0 } else { 1.0 },
                    if i & 2 == 0 { -1.0 } else { 1.0 },
                    if i & 4 == 0 { -1.0 } else { 1.0 },
                );
                let p = to_world.transform_point3((b.center + b.half_extents * s).as_dvec3());
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
    }
    (lo.x <= hi.x).then_some((lo, hi))
}

/// A fine volume round a building: its rooms, a few meters about it and room above for the
/// smoke pouring out of its windows to rise.
fn building_domain(indoors: &Indoors, room: &str, ground: &Ground) -> Domain {
    let rooms = building_rooms(indoors, room);
    let (lo, hi) = rooms_bounds(&rooms).unwrap_or((DVec3::ZERO, DVec3::ONE));
    let lo = lo - DVec3::new(4.0, 1.0, 4.0);
    let hi = hi + DVec3::new(4.0, 14.0, 4.0);
    let size = hi - lo;
    // At most 160 voxels along a side.
    let cell = (size.max_element() as f32 / 160.0).max(BUILDING_CELL_M);
    let dims = (size.as_vec3() / cell).ceil().as_uvec3();
    let mut d = Domain::new(lo, cell, dims);
    d.set_floor(ground_floor(ground));
    d
}

/// What `indoors` looks like, for knowing when to mark buildings in again: rooms and portals
/// where they stand, and which doors and windows are open (open past a third or not, so a
/// door swinging doesn't redo it every frame).
fn indoors_key(indoors: &Indoors) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for r in indoors.rooms.iter().filter(|r| r.indoor) {
        r.name.hash(&mut h);
        for v in r.to_local.to_cols_array() {
            ((v * 100.0).round() as i64).hash(&mut h);
        }
        for b in &r.boxes {
            for v in b
                .center
                .to_array()
                .into_iter()
                .chain(b.half_extents.to_array())
            {
                ((v * 100.0).round() as i64).hash(&mut h);
            }
        }
    }
    for p in &indoors.portals {
        for v in p.center.to_array() {
            ((v * 100.0).round() as i64).hash(&mut h);
        }
        (p.portal.open > 0.3).hash(&mut h);
    }
    h.finish() | 1
}

/// Mark buildings into the volumes they stand in: walls, floors and roofs where rooms meet
/// each other or the outside, holes where doors, windows, stairs and hatches stand open, and
/// the air inside out of the wind.
pub fn mark_buildings(indoors: Res<Indoors>, mut domains: ResMut<SmokeDomains>) {
    if domains.list.is_empty() {
        return;
    }
    let key = indoors_key(&indoors);
    for d in &mut domains.list {
        if d.domain.walls_key == key {
            continue;
        }
        let lo = d.domain.origin;
        let hi = lo + d.domain.size();
        let rooms: Vec<&engine_world::interior::RoomEntry> = indoors
            .rooms
            .iter()
            .filter(|r| {
                r.indoor
                    && rooms_bounds(&[*r])
                        .is_some_and(|(a, b)| a.cmplt(hi).all() && b.cmpgt(lo).all())
            })
            .collect();
        if rooms.is_empty() {
            if !d.domain.walls.is_empty() {
                d.drop_running();
                d.domain.set_walls(key, |_| AIR);
            }
            d.domain.walls_key = key;
            continue;
        }
        // Too coarse to hold a wall: leave it open.
        if d.domain.cell > BUILDING_CELL_M * 2.0 {
            d.domain.walls_key = key;
            continue;
        }
        let names: Vec<&str> = rooms.iter().map(|r| r.name.as_str()).collect();
        let portals: Vec<&engine_world::interior::PortalEntry> = indoors
            .portals
            .iter()
            .filter(|p| {
                p.portal.open > 0.3
                    && (names.contains(&p.portal.front.as_str())
                        || names.contains(&p.portal.back.as_str()))
            })
            .collect();
        let t = (d.domain.cell * 0.75).max(0.12) as f64;
        // Which room a point is in (index into `rooms`), or none.
        let label = |p: DVec3| -> u16 {
            for (k, r) in rooms.iter().enumerate() {
                if r.contains(p) {
                    return k as u16 + 1;
                }
            }
            0
        };
        d.drop_running();
        d.domain.set_walls(key, |p| {
            let here = label(p);
            let mut edge = false;
            for o in [
                DVec3::X,
                DVec3::NEG_X,
                DVec3::Y,
                DVec3::NEG_Y,
                DVec3::Z,
                DVec3::NEG_Z,
            ] {
                if label(p + o * t) != here {
                    edge = true;
                    break;
                }
            }
            if !edge {
                return if here > 0 { INDOOR } else { AIR };
            }
            // Where rooms meet each other or the outside: a wall, unless a door, window or
            // stairwell stands open there.
            for q in &portals {
                let rel = (p - q.center).as_vec3();
                let ax = q.axis_x.length_squared().max(1e-6);
                let ay = q.axis_y.length_squared().max(1e-6);
                if rel.dot(q.normal).abs() < t as f32 + 0.5
                    && rel.dot(q.axis_x).abs() <= ax
                    && rel.dot(q.axis_y).abs() <= ay
                {
                    return if here > 0 { INDOOR } else { AIR };
                }
            }
            WALL
        });
    }
}

/// A volume around released smoke, its corner snapped to a world grid a quarter of its size
/// (cells of neighbors line up) so the smoke starts at least a quarter of the way in from
/// every side: smoke does not cross from one volume into the next, so a chimney on the
/// edge of a volume smoked into nothing.
fn auto_domain(settings: &SmokeSettings, p: DVec3, radius: f32, ground: &Ground) -> Domain {
    let fine = if radius < settings.fine_below_radius_m {
        0.5
    } else {
        1.0
    };
    let cell = (settings.auto_cell_m * fine).max(0.1);
    let size = (Vec3::from(settings.auto_size_m) * fine).max(Vec3::splat(cell * 4.0));
    let dims = (size / cell).ceil().as_uvec3();
    let size = dims.as_dvec3() * cell as f64;
    let snap = |v: f64, s: f64| {
        let step = ((s * 0.25) / cell as f64).floor().max(1.0) * cell as f64;
        ((v - s * 0.5) / step).floor() * step
    };
    let ground_y = ground.height(p).unwrap_or(p.y).min(p.y);
    let origin = DVec3::new(
        snap(p.x, size.x),
        ground_y - (cell as f64 * 2.0).max(1.0),
        snap(p.z, size.z),
    );
    let mut d = Domain::new(origin, cell, dims);
    d.set_floor(ground_floor(ground));
    d
}

/// Bullets, blasts and moving things push the smoke. A volume resting beyond the simulation
/// range is left as it is: it doesn't step, so what was done to it would only pile up unseen.
#[allow(clippy::too_many_arguments)]
pub fn disturb(
    settings: Res<SmokeSettings>,
    mut bullets: MessageReader<ProjectileTrace>,
    mut impulses: MessageReader<WorldImpulse>,
    mut obstacles: Query<(&GlobalTransform, &SmokeObstacle, &mut SmokeObstacleTrack)>,
    fans: Query<(&GlobalTransform, &SmokeFan)>,
    time: Res<Time>,
    mut domains: ResMut<SmokeDomains>,
    mut tunnels: ResMut<SmokeTunnels>,
    mut wind: ResMut<WindField>,
) {
    let span = tracing::info_span!("smoke disturb: bullets").entered();
    for b in bullets.read() {
        let mut hit = false;
        for d in &mut domains.list {
            if !d.resting && d.domain.clip(b.from, b.to).is_some() && d.domain.mass_kg > 0.0 {
                d.change(Change::Carve {
                    from: b.from,
                    to: b.to,
                    radius: settings.tunnel_radius_m.max(b.radius),
                    clear: settings.bullet_clear,
                    speed: b.speed,
                });
                hit = true;
            }
        }
        if hit {
            tunnels.list.push(Tunnel {
                from: b.from,
                to: b.to,
                radius: settings.tunnel_radius_m.max(b.radius),
                age: 0.0,
            });
        }
    }
    drop(span);
    let span = tracing::info_span!("smoke disturb: blasts").entered();
    for i in impulses.read() {
        if i.strength <= 0.0 {
            continue;
        }
        for d in &mut domains.list {
            let c = d.domain.center();
            let half = d.domain.size() * 0.5 + DVec3::splat(i.radius as f64);
            let o = (i.center - c).abs();
            if !d.resting && o.x < half.x && o.y < half.y && o.z < half.z {
                d.change(Change::Blast {
                    at: i.center,
                    radius: i.radius,
                    strength: i.strength,
                });
            }
        }
    }
    drop(span);
    let span = tracing::info_span!("smoke disturb: fans").entered();
    let dt = time.delta_secs();
    for (gt, fan) in &fans {
        if !fan.on || fan.speed == 0.0 || dt <= 0.0 {
            continue;
        }
        let from = gt.translation();
        let dir = gt.rotation() * Vec3::NEG_Z;
        let reach = fan.reach.max(0.1);
        // The shared wind decays at about 1.5/s; this keeps it near the fan's speed.
        let mid = from + (dir * reach * 0.5).as_dvec3();
        wind.add_gust(mid, reach * 0.5, fan.speed * 1.5 * dt, Some(dir));
        for d in &mut domains.list {
            let c = d.domain.center();
            let half = d.domain.size() * 0.5 + DVec3::splat(reach as f64);
            let o = (mid - c).abs();
            // (Air with no smoke in it isn't stepped; once smoke comes a fan has it up to
            // speed in a few steps.)
            if !d.resting && d.domain.mass_kg > 0.0 && o.x < half.x && o.y < half.y && o.z < half.z
            {
                d.change(Change::Jet {
                    from,
                    dir,
                    length: reach,
                    radius: fan.radius,
                    speed: fan.speed,
                    dt,
                });
            }
        }
    }
    drop(span);
    let _span = tracing::info_span!("smoke disturb: obstacles").entered();
    for (gt, o, mut track) in &mut obstacles {
        let p = gt.translation();
        let vel = match track.last {
            Some(last) if dt > 0.0 => ((p - last) / dt as f64).as_vec3(),
            _ => Vec3::ZERO,
        };
        track.last = Some(p);
        if vel.length_squared() < 0.01 {
            continue;
        }
        for d in &mut domains.list {
            if !d.resting && d.domain.contains(p) && d.domain.mass_kg > 0.0 {
                d.change(Change::Obstacle {
                    at: p,
                    radius: o.radius,
                    vel,
                });
            }
        }
    }
}

/// Give obstacles their tracker.
pub fn track_obstacles(
    mut commands: Commands,
    q: Query<Entity, (With<SmokeObstacle>, Without<SmokeObstacleTrack>)>,
) {
    for e in &q {
        commands.entity(e).insert(SmokeObstacleTrack::default());
    }
}

/// Where smoke is awake for the next step (the foci, or the active cameras when there are
/// none), and the smoke's numbers for `engine.describe`. Its own small system, so [`step`]
/// reads no transforms and shares nothing with physics.
pub fn watch(
    mut clock: ResMut<SmokeClock>,
    domains: Res<SmokeDomains>,
    focus: Res<FocusPoints>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    diagnostics: Res<Metrics>,
) {
    let clock = &mut *clock;
    clock.points.clear();
    clock.points.extend(focus.points.iter().copied());
    if clock.points.is_empty() {
        clock.points.extend(
            cameras
                .iter()
                .filter(|(c, _)| c.active)
                .map(|(_, t)| t.translation()),
        );
    }
    diagnostics.set("smoke.volumes", domains.list.len() as f64);
    diagnostics.set("smoke.stepped", clock.stepped as f64);
    diagnostics.set("smoke.waiting", clock.waiting as f64);
    diagnostics.set("smoke.mass_kg", domains.mass_kg() as f64);
    diagnostics.set("smoke.step_ms", clock.step_ms);
}

/// Advance every volume with smoke in it near where [`watch`] last found smoke awake, at
/// `sim_hz` of world time. It needs nothing from this physics step (last step's wind and
/// weather), so it runs in `SimSet::DuringPhysics`, beside physics.
pub fn step(
    time: Res<Time>,
    settings: Res<SmokeSettings>,
    mut clock: ResMut<SmokeClock>,
    mut domains: ResMut<SmokeDomains>,
    wind: Res<WindField>,
    weather: Res<WeatherState>,
    range: Option<Res<SimulationRange>>,
) {
    if !settings.enabled {
        return;
    }
    let settings = &settings.in_weather(&weather);
    let step = 1.0 / settings.sim_hz.clamp(1.0, 120.0);
    clock.acc += time.delta_secs();
    if clock.acc < step {
        return;
    }
    let dt = clock.acc.min(step * 3.0);
    clock.acc = 0.0;
    let points = std::mem::take(&mut clock.points);
    // Volumes step within the shared simulation range (or the smoke's own radius if that is
    // smaller) and rest beyond it and its margin, so ones at the edge don't flicker.
    let (active_m, hysteresis) =
        range.map_or((f64::INFINITY, 0.25), |r| (r.active_m, r.hysteresis));
    let active_m = active_m.min(settings.sim_radius_m as f64);
    let wind_fn = |p: DVec3| turbulent_wind(&wind, p, settings.turbulence, wind.time as f64);
    // The wind as it is now, for the volumes stepping in the background (copied once a tick,
    // when one starts).
    let mut wind_now: Option<std::sync::Arc<WindField>> = None;
    let turbulence = settings.turbulence;
    let pool = AsyncComputeTaskPool::try_get().filter(|_| settings.background);
    let started = std::time::Instant::now();
    let mut stepped = 0;
    let mut waiting = 0;
    for d in &mut domains.list {
        // A step done in the background since the last tick shows now.
        d.shown_secs += dt;
        let ready = {
            let _span = d
                .background
                .running()
                .then(|| tracing::info_span!("smoke step: land").entered());
            d.land(false)
        };
        let c = d.domain.center();
        let size = d.domain.size();
        let reach = 0.5 * DVec2::new(size.x, size.z).length();
        let gap = points
            .iter()
            .map(|f| DVec2::new(f.x - c.x, f.z - c.z).length() - reach)
            .fold(f64::INFINITY, f64::min);
        if points.is_empty() || gap <= active_m {
            d.resting = false;
        } else if gap > active_m * (1.0 + hysteresis) {
            d.resting = true;
        }
        if d.resting {
            continue;
        }
        if d.domain.is_idle() {
            d.empty_secs += dt;
            d.stride = 1;
            // An empty volume keeps no copy of its air for a next step.
            if ready {
                d.background.forget_ahead();
            }
            continue;
        }
        d.empty_secs = 0.0;
        d.owed_secs += dt;
        if d.owed_secs < dt * (d.stride as f32 - 0.5) {
            continue;
        }
        if !ready {
            // Its last step is still running: this one is owed, up to a few ticks' worth.
            d.owed_secs = d.owed_secs.min(step * 3.0 * d.stride as f32);
            waiting += 1;
            continue;
        }
        let params = settings.step_params(d.owed_secs, weather.temperature_c);
        d.owed_secs = 0.0;
        d.stride = d.next_stride(step);
        match pool {
            // Fog settles every frame, so it steps on the spot.
            Some(pool) if !d.domain.fog => {
                let w = wind_now
                    .get_or_insert_with(|| std::sync::Arc::new(wind.clone()))
                    .clone();
                let time = w.time as f64;
                d.start(pool, params, move |p| {
                    turbulent_wind(&w, p, turbulence, time)
                });
            }
            _ => {
                d.background.forget_ahead();
                d.domain.step(&params, &wind_fn);
                d.shown(params.dt);
            }
        }
        stepped += 1;
    }
    // Volumes made around released smoke go away once their smoke has gone.
    domains
        .list
        .retain(|d| d.owner.is_some() || d.empty_secs < 10.0);
    clock.points = points;
    clock.stepped = stepped;
    clock.waiting = waiting;
    clock.step_ms = started.elapsed().as_secs_f64() * 1000.0;
}

/// Age bullet tunnels (every frame, world time).
pub fn age_tunnels(
    time: Res<Time>,
    settings: Res<SmokeSettings>,
    mut tunnels: ResMut<SmokeTunnels>,
) {
    let dt = time.delta_secs();
    for t in &mut tunnels.list {
        t.age += dt;
    }
    let life = settings.tunnel_secs.max(0.05);
    tunnels.list.retain(|t| t.age < life);
    if tunnels.list.len() > 32 {
        let n = tunnels.list.len() - 32;
        tunnels.list.drain(..n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoke_released_anywhere_starts_well_inside_its_volume() {
        let settings = SmokeSettings::default();
        let ground = Ground::default();
        for x in [0.0, 0.01, 11.99, 12.0, 23.5, 47.9, 48.0, -3.2, -48.0] {
            let p = DVec3::new(x, 5.4, x * 0.5 + 2.6);
            let d = auto_domain(&settings, p, 1.0, &ground);
            let size = d.dims.as_dvec3() * d.cell as f64;
            for (at, lo, len) in [(p.x, d.origin.x, size.x), (p.z, d.origin.z, size.z)] {
                let inside = at - lo;
                assert!(
                    inside >= len * 0.25 && inside <= len * 0.75,
                    "{p} in {lo} + {len}"
                );
                // On the grid of cells: a neighbor's cells line up.
                assert!((lo / d.cell as f64).fract().abs() < 1e-9);
            }
        }
        // Out of a chimney: finer cells, the same count of them.
        let wide = auto_domain(&settings, DVec3::ZERO, 1.0, &ground);
        let chimney = auto_domain(&settings, DVec3::ZERO, 0.2, &ground);
        assert_eq!(chimney.cell, wide.cell * 0.5);
        assert_eq!(chimney.dims, wide.dims);
    }

    #[test]
    fn out_of_volumes_the_nearest_chimney_gets_one() {
        let settings = SmokeSettings {
            max_volumes: 2,
            ..Default::default()
        };
        let (ground, indoors) = (Ground::default(), Indoors::default());
        let focus = FocusPoints {
            points: vec![DVec3::ZERO],
        };
        let mut domains = SmokeDomains::default();
        let chimney = |x: f64| {
            let e = SmokeEmission {
                position: DVec3::new(x, 6.0, 0.0),
                velocity: Vec3::Y,
                radius: 0.15,
                mass_kg: 0.001,
                temperature_c: 100.0,
                darkness: 0.3,
            };
            vec![(e, albedo_of(0.3), 0.0)]
        };
        let put = |d: &mut SmokeDomains, x: f64| {
            deposit(
                d,
                &settings,
                &ground,
                &indoors,
                10.0,
                chimney(x),
                Some(&focus),
            );
        };
        put(&mut domains, 400.0);
        put(&mut domains, 300.0);
        assert_eq!(domains.list.len(), 2);
        // A chimney by the player takes the farthest volume.
        put(&mut domains, 10.0);
        let mut xs: Vec<f64> = domains.list.iter().map(|d| d.domain.center().x).collect();
        xs.sort_by(f64::total_cmp);
        assert!(xs[0].abs() < 20.0 && (xs[1] - 300.0).abs() < 20.0, "{xs:?}");
        // The far one doesn't take it back, nor does one about as far as the others.
        put(&mut domains, 400.0);
        put(&mut domains, 320.0);
        let mut again: Vec<f64> = domains.list.iter().map(|d| d.domain.center().x).collect();
        again.sort_by(f64::total_cmp);
        assert_eq!(again, xs);
    }

    /// A step in the background lands as the same step on the spot would have, with what was
    /// done to the air while it ran done again on top.
    /// Smoke drifting slowly steps a few times a second, working up to it; a fast plume and
    /// a blast step every tick.
    #[test]
    fn slow_smoke_takes_longer_steps() {
        engine_core::tasks::init_task_pools();
        let mut domain = Domain::new(DVec3::new(-8.0, 0.0, -8.0), 0.5, UVec3::new(32, 32, 32));
        domain.set_floor(|_, _| Some(0.0));
        let mut domains = SmokeDomains::default();
        let i = domains.add(None, domain);
        let d = &mut domains.list[i];
        let puff = |speed: f32, heat_c: f32| Change::Splat {
            at: DVec3::new(0.0, 4.0, 0.0),
            radius: 1.0,
            mass_kg: 0.2,
            heat_c,
            vel: Vec3::new(speed, 0.0, 0.0),
            albedo: Vec3::splat(0.5),
        };
        let mut params = SmokeSettings::default().step_params(0.05, 15.0);
        params.buoyancy = 0.0;
        let tick = 0.05;
        // Cool dust drifting at 1.5 m/s in a calm: half a meter a step takes a tick of 1/3.
        d.change(puff(1.5, 0.0));
        let calm = |_: DVec3| Vec3::new(1.5, 0.0, 0.0);
        let mut strides = Vec::new();
        for _ in 0..5 {
            d.domain.step(&params, &calm);
            d.stride = d.next_stride(tick);
            strides.push(d.stride);
        }
        assert_eq!(
            strides,
            [2, 3, 4, 4, 4],
            "steps grow a tick at a time to the most"
        );

        // A fast plume steps every tick.
        let gale = |_: DVec3| Vec3::new(12.0, 0.0, 0.0);
        d.change(puff(12.0, 0.0));
        d.domain.step(&params, &gale);
        d.domain.step(&params, &gale);
        assert_eq!(d.next_stride(tick), 1);

        // So does air a blast is pushing out.
        d.change(Change::Inflate {
            at: DVec3::new(0.0, 4.0, 0.0),
            radius: 1.0,
            gas_m3: 2.0,
        });
        assert_eq!(d.next_stride(tick), 1);
    }

    /// The copy a background step works on is the air exactly, slab by slab.
    #[test]
    fn a_volume_copies_its_air_exactly() {
        engine_core::tasks::init_task_pools();
        let mut a = Domain::new(DVec3::ZERO, 0.5, UVec3::new(24, 20, 40));
        a.set_floor(|_, _| Some(0.0));
        let mut b = a.clone();
        for (i, x) in [1.0, 5.0, 9.0].into_iter().enumerate() {
            a.apply(&Change::Splat {
                at: DVec3::new(x, 4.0, 3.0 + 6.0 * i as f64),
                radius: 1.5,
                mass_kg: 0.3,
                heat_c: 200.0,
                vel: Vec3::Y,
                albedo: Vec3::splat(0.4),
            });
        }
        a.step(&SmokeSettings::default().step_params(0.05, 15.0), &|_| {
            Vec3::new(1.0, 0.0, 0.5)
        });
        b.copy_from(&a);
        assert!(a.voxels == b.voxels, "voxels differ");
        assert_eq!(a.mass_kg, b.mass_kg);
    }

    #[test]
    fn a_background_step_lands_with_what_was_done_meanwhile() {
        engine_core::tasks::init_task_pools();
        let pool = AsyncComputeTaskPool::get();
        let mut domain = Domain::new(DVec3::new(-8.0, 0.0, -8.0), 0.5, UVec3::new(32, 32, 32));
        domain.set_floor(|_, _| Some(0.0));
        let mut domains = SmokeDomains::default();
        let i = domains.add(None, domain);
        let d = &mut domains.list[i];
        let puff = |x: f64| Change::Splat {
            at: DVec3::new(x, 2.0, 0.0),
            radius: 1.0,
            mass_kg: 0.2,
            heat_c: 300.0,
            vel: Vec3::Y,
            albedo: Vec3::splat(0.5),
        };
        d.change(puff(-2.0));
        let mut on_the_spot = d.domain.clone();
        let params = SmokeSettings::default().step_params(0.05, 15.0);
        let wind = |_: DVec3| Vec3::new(2.0, 0.0, 0.0);
        d.start(pool, params, wind);
        // The air shows as it was until the step lands; what is done meanwhile lands with it.
        let shown = d.domain.mass_kg;
        d.change(puff(3.0));
        assert!(d.background.running());
        assert_eq!(d.domain.mass_kg, shown);
        let before = d.domain.version;
        d.land(true);
        assert!(!d.background.running());
        assert!(d.domain.version > before);
        on_the_spot.step(&params, &wind);
        on_the_spot.apply(&puff(3.0));
        assert!((d.domain.mass_kg - on_the_spot.mass_kg).abs() < 1e-4);
        let worst = d
            .domain
            .voxels
            .iter()
            .zip(&on_the_spot.voxels)
            .map(|(a, b)| (a.density - b.density).abs())
            .fold(0.0, f32::max);
        assert!(worst < 1e-5, "{worst}");
    }

    /// What a step of a big volume (the field's, 80×32×48 voxels) costs the frame: starting
    /// it, landing it and the obscurance snapshot, beside the two copies the frame made
    /// before the step's task took them over.
    /// `cargo test --release -p engine_smoke --lib frame_cost -- --ignored --nocapture`
    #[test]
    #[ignore = "a timing, not a check"]
    fn frame_cost_of_a_background_step() {
        engine_core::tasks::init_task_pools();
        let pool = AsyncComputeTaskPool::get();
        let mut domain = Domain::new(DVec3::new(-50.0, 0.0, -30.0), 1.25, UVec3::new(80, 32, 48));
        domain.set_floor(|_, _| Some(0.0));
        let mut domains = SmokeDomains::default();
        domains.add(None, domain);
        let puff = |x: f64| Change::Splat {
            at: DVec3::new(x, 3.0, 0.0),
            radius: 4.0,
            mass_kg: 2.0,
            heat_c: 300.0,
            vel: Vec3::Y,
            albedo: Vec3::splat(0.5),
        };
        let params = SmokeSettings::default().step_params(0.05, 15.0);
        let wind = |_: DVec3| Vec3::new(2.0, 0.0, 0.5);
        let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1e3;
        let (mut start, mut land, mut snap, mut copy_air, mut copy_density, mut twice) =
            (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        let mut scratch = domains.list[0].domain.clone();
        let rounds = 60;
        for round in 0..rounds {
            let d = &mut domains.list[0];
            for x in [-30.0, -10.0, 10.0, 30.0] {
                d.change(puff(x + round as f64 * 0.1));
            }
            let t = std::time::Instant::now();
            d.start(pool, params, wind);
            // The first step has no copy to work on yet and makes its own.
            if round > 0 {
                start += ms(t);
            }
            // What is released while the step runs (a fire's front: forty puffs) lands with it.
            let meanwhile: Vec<_> = (0..40).map(|i| puff(-40.0 + 2.0 * i as f64)).collect();
            let t = std::time::Instant::now();
            for c in &meanwhile {
                d.change(*c);
            }
            land += ms(t);
            // The task runs off the clock: the frame doesn't wait for it.
            std::thread::sleep(std::time::Duration::from_millis(80));
            let t = std::time::Instant::now();
            d.land(true);
            land += ms(t);
            let t = std::time::Instant::now();
            let s = crate::obscurance::SmokeSnapshot::of(&domains, 100.0);
            snap += ms(t);
            drop(s);
            let d = &domains.list[0];
            let t = std::time::Instant::now();
            scratch.copy_from(&d.domain);
            copy_air += ms(t);
            let t = std::time::Instant::now();
            let v = crate::obscurance::densities(&d.domain.voxels, &d.domain.walls, d.domain.dims);
            copy_density += ms(t);
            drop(v);
            let t = std::time::Instant::now();
            for c in &meanwhile {
                scratch.apply(c);
            }
            twice += ms(t);
        }
        let n = rounds as f64;
        println!(
            "per step, ms: start {:.3}, forty puffs and landing {:.3}, snapshot {:.3}; before, \
             on the frame too: air copy {:.3}, density copy {:.3}, the puffs a second time {:.3}",
            start / n,
            land / n,
            snap / n,
            copy_air / n,
            copy_density / n,
            twice / n
        );
    }

    /// A step given up (the world shifted, the floor changed) must not take what was done
    /// meanwhile with it.
    #[test]
    fn a_dropped_step_leaves_what_was_done_meanwhile() {
        engine_core::tasks::init_task_pools();
        let pool = AsyncComputeTaskPool::get();
        let mut empty = Domain::new(DVec3::new(-8.0, 0.0, -8.0), 0.5, UVec3::new(32, 32, 32));
        empty.set_floor(|_, _| Some(0.0));
        let mut domains = SmokeDomains::default();
        let i = domains.add(None, empty.clone());
        let d = &mut domains.list[i];
        let puff = |x: f64| Change::Splat {
            at: DVec3::new(x, 2.0, 0.0),
            radius: 1.0,
            mass_kg: 0.2,
            heat_c: 300.0,
            vel: Vec3::Y,
            albedo: Vec3::splat(0.5),
        };
        d.change(puff(-2.0));
        let params = SmokeSettings::default().step_params(0.05, 15.0);
        d.start(pool, params, |_| Vec3::X);
        d.change(puff(3.0));
        d.drop_running();
        let mut want = empty.clone();
        want.apply(&puff(-2.0));
        want.apply(&puff(3.0));
        assert!(d.domain.voxels == want.voxels);
        // Cleared meanwhile: only what came after the clearing is left.
        d.start(pool, params, |_| Vec3::X);
        d.change(puff(1.0));
        d.change(Change::Clear);
        assert_eq!(d.domain.mass_kg, 0.0);
        d.change(puff(4.0));
        d.drop_running();
        let mut want = empty;
        want.apply(&puff(4.0));
        assert!(d.domain.voxels == want.voxels);
        assert!(d.domain.mass_kg > 0.0);
    }

    /// From the second step on, a step works on the copy the step before it made, with what
    /// was done to the air between and during steps done to it too.
    #[test]
    fn steps_work_on_the_copy_the_last_one_made() {
        engine_core::tasks::init_task_pools();
        let pool = AsyncComputeTaskPool::get();
        let mut domain = Domain::new(DVec3::new(-8.0, 0.0, -8.0), 0.5, UVec3::new(32, 32, 32));
        domain.set_floor(|_, _| Some(0.0));
        let mut domains = SmokeDomains::default();
        let i = domains.add(None, domain);
        let d = &mut domains.list[i];
        let puff = |x: f64, z: f64| Change::Splat {
            at: DVec3::new(x, 2.0, z),
            radius: 1.0,
            mass_kg: 0.2,
            heat_c: 300.0,
            vel: Vec3::Y,
            albedo: Vec3::splat(0.5),
        };
        let shot = |z: f64| Change::Carve {
            from: DVec3::new(-7.0, 2.0, z),
            to: DVec3::new(7.0, 3.0, z),
            radius: 0.4,
            clear: 0.8,
            speed: 6.0,
        };
        d.change(puff(-2.0, 0.0));
        let mut on_the_spot = d.domain.clone();
        let params = SmokeSettings::default().step_params(0.05, 15.0);
        let wind = |_: DVec3| Vec3::new(2.0, 0.0, 0.0);
        for round in 0..5 {
            let z = round as f64 - 2.0;
            // Between steps, then while the step runs.
            let (between, during) = ([puff(1.0, z), shot(z)], [puff(-3.0, z), shot(z + 0.5)]);
            for c in between {
                d.change(c);
                on_the_spot.apply(&c);
            }
            assert_eq!(d.background.ahead.is_some(), round > 0);
            assert_eq!(d.background.since.len(), if round > 0 { 4 } else { 0 });
            d.start(pool, params, wind);
            assert!(d.background.ahead.is_none() && d.background.since.is_empty());
            for c in during {
                d.change(c);
            }
            d.land(true);
            on_the_spot.step(&params, &wind);
            for c in during {
                on_the_spot.apply(&c);
            }
        }
        assert!(d.domain.mass_kg > 0.05, "{}", d.domain.mass_kg);
        assert!((d.domain.mass_kg - on_the_spot.mass_kg).abs() < 1e-4);
        let worst = d
            .domain
            .voxels
            .iter()
            .zip(&on_the_spot.voxels)
            .map(|(a, b)| (a.density - b.density).abs().max((a.vel - b.vel).length()))
            .fold(0.0, f32::max);
        assert!(worst < 1e-4, "{worst}");
        // Air changed some other way gives the copy up and keeps its memory.
        d.drop_running();
        assert!(d.background.ahead.is_none() && d.background.spare.is_some());
    }
}
