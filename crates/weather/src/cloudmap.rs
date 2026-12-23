//! The cloud map: a 2D picture of the weather around the player (coverage, cloud type, rain,
//! density) that the volumetric clouds are carved from. Built on the CPU from the same
//! function that decides whether it rains at the player, so what you see is what falls.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use engine_core::math::{DVec2, Vec4};
use engine_core::off_frame::OffFrameCommands;
use engine_core::prelude::*;

use engine_world::CloudCoverMap;

use crate::sim::WeatherSim;

/// Cells per side.
pub const MAP_SIZE: u32 = 128;
/// Cell size, meters (the map spans 128 km).
pub const MAP_CELL_M: f32 = 1000.0;
/// Precipitation stored in the map is divided by this (mm/h) to fit 0..1.
pub const MAP_PRECIP_SCALE: f32 = 50.0;

/// The weather map the renderer draws clouds from. Texels: coverage, cloud type,
/// precipitation / [`MAP_PRECIP_SCALE`], density.
#[derive(Resource, Debug, Clone)]
pub struct CloudMap {
    /// World X/Z of the map's minimum corner.
    pub origin: DVec2,
    pub size: u32,
    pub cell_m: f32,
    /// How far the clouds had drifted when the map was built (see [`WeatherSim::cloud_drift`],
    /// pattern X/Z).
    pub drift_at_build: DVec2,
    /// Weather time when built.
    pub built_at_s: f64,
    pub texels: Vec<[u8; 4]>,
    /// What thunderstorm cells add over each texel (cells.rs): anvil cover, how fibrous the
    /// anvil is, mammatus under it, the share of the rain that evaporates on the way down.
    pub storm: Vec<[u8; 4]>,
    /// Whether any texel of [`Self::storm`] holds an anvil.
    pub anvils: bool,
    /// Weather far beyond the map (coverage, type, precipitation, density).
    pub background: Vec4,
    /// Increases every rebuild (the renderer re-uploads when it changes).
    pub revision: u64,
}

impl Default for CloudMap {
    fn default() -> Self {
        Self {
            origin: DVec2::splat(-(MAP_SIZE as f64) * MAP_CELL_M as f64 * 0.5),
            size: MAP_SIZE,
            cell_m: MAP_CELL_M,
            drift_at_build: DVec2::ZERO,
            built_at_s: f64::NEG_INFINITY,
            texels: vec![[0; 4]; (MAP_SIZE * MAP_SIZE) as usize],
            storm: vec![[0; 4]; (MAP_SIZE * MAP_SIZE) as usize],
            anvils: false,
            background: Vec4::new(0.3, 0.5, 0.0, 0.7),
            revision: 0,
        }
    }
}

fn unorm(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// The map's texel and its storm texel for world X/Z `p`.
fn texel(sim: &WeatherSim, p: DVec2) -> ([u8; 4], [u8; 4]) {
    let c = sim.cell_at(p);
    (
        [
            unorm(c.coverage),
            unorm(c.cloud_type),
            unorm(c.precipitation_mm_h / MAP_PRECIP_SCALE),
            unorm(c.density),
        ],
        [
            unorm(c.anvil),
            unorm(c.fibrous),
            unorm(c.mammatus),
            unorm(c.virga),
        ],
    )
}

/// Rebuild the map centered on the player.
pub fn build(map: &mut CloudMap, sim: &WeatherSim) {
    let mut next = Rebuild::start(map, sim);
    next.rows(sim, map.size as usize);
    next.finish(map, sim);
}

/// A rebuild in progress: the new texels fill a few rows per tick and replace the map's once
/// complete. Built whole, the map cost several milliseconds twice a second, a hitch each time.
pub(crate) struct Rebuild {
    origin: DVec2,
    drift: DVec2,
    time_s: f64,
    texels: Vec<[u8; 4]>,
    storm: Vec<[u8; 4]>,
    next_row: usize,
    /// The map's revision when this started: a newer map (built at once after a world shift)
    /// makes it stale, since its rows were laid out on the old axes.
    after: u64,
}

impl Rebuild {
    /// Start a rebuild centered on the player, at the weather as it is now.
    fn start(map: &CloudMap, sim: &WeatherSim) -> Self {
        let span = map.size as f64 * map.cell_m as f64;
        // Snap to whole cells so the pattern doesn't swim as the player moves.
        let cell = map.cell_m as f64;
        let size = map.size as usize;
        Self {
            origin: ((sim.focus - DVec2::splat(span * 0.5)) / cell).floor() * cell,
            drift: sim.cloud_drift,
            time_s: sim.time_s,
            texels: vec![[0; 4]; size * size],
            storm: vec![[0; 4]; size * size],
            next_row: 0,
            after: map.revision,
        }
    }

    /// Fill the next `rows` rows.
    fn rows(&mut self, sim: &WeatherSim, rows: usize) {
        let size = (self.texels.len() as f64).sqrt() as usize;
        let first = self.next_row.min(size);
        let last = (first + rows).min(size);
        self.next_row = last;
        let (origin, cell) = (self.origin, MAP_CELL_M as f64);
        // Both texels of a cell side by side while they are filled.
        let mut both = vec![([0u8; 4], [0u8; 4]); (last - first) * size];
        engine_core::tasks::par_chunks_mut(&mut both, size * 4, |chunk, texels| {
            for (i, t) in texels.iter_mut().enumerate() {
                let index = first * size + chunk * size * 4 + i;
                let (x, y) = ((index % size) as f64, (index / size) as f64);
                *t = texel(sim, origin + DVec2::new(x + 0.5, y + 0.5) * cell);
            }
        });
        for (i, (t, s)) in both.into_iter().enumerate() {
            self.texels[first * size + i] = t;
            self.storm[first * size + i] = s;
        }
    }

    /// Fill every row left on this thread (a worker's: no fan-out to the frame's pool).
    fn rows_serial(&mut self, sim: &WeatherSim, size: usize) {
        let (origin, cell) = (self.origin, MAP_CELL_M as f64);
        for index in self.next_row * size..self.texels.len() {
            let (x, y) = ((index % size) as f64, (index / size) as f64);
            let (t, s) = texel(sim, origin + DVec2::new(x + 0.5, y + 0.5) * cell);
            self.texels[index] = t;
            self.storm[index] = s;
        }
        self.next_row = size;
    }

    /// The weather beyond the map.
    fn background(&self, sim: &WeatherSim, size: usize) -> Vec4 {
        let b = sim.base;
        Vec4::new(
            background_cover(sim, self.origin, size as f64 * MAP_CELL_M as f64),
            b.cloud_type,
            b.precipitation_mm_h / MAP_PRECIP_SCALE,
            b.cloud_density,
        )
    }

    /// Hand the finished texels to the map.
    fn install(self, map: &mut CloudMap, background: Vec4) {
        map.origin = self.origin;
        map.drift_at_build = self.drift;
        map.built_at_s = self.time_s;
        map.texels = self.texels;
        map.anvils = self.storm.iter().any(|s| s[0] > 0);
        map.storm = self.storm;
        map.background = background;
        map.revision += 1;
    }

    /// Hand the finished texels to the map.
    fn finish(self, map: &mut CloudMap, sim: &WeatherSim) {
        let background = self.background(sim, map.size as usize);
        self.install(map, background);
    }
}

/// Cover beyond the map: the regime's, or with the planet's cloud systems
/// (`WeatherSim::cover_field`) their mean in the ring just outside the map, so the clouds on the
/// horizon are the systems out there and not a band of the weather overhead.
fn background_cover(sim: &WeatherSim, origin: DVec2, span: f64) -> f32 {
    if sim.cover_field.is_none() {
        return sim.base.cloud_cover;
    }
    let center = origin + DVec2::splat(span * 0.5);
    const RING: usize = 48;
    let mut sum = 0.0;
    for i in 0..RING {
        let a = std::f64::consts::TAU * (i as f64 + 0.5) / RING as f64;
        for r in [0.55, 0.75, 0.95] {
            let p = center + DVec2::new(a.cos(), a.sin()) * span * r;
            sum += sim.base_cover(sim.base.cloud_cover, p);
        }
    }
    sum / (RING * 3) as f32
}

/// FixedUpdate: rebuild the map twice per second of weather time, or when the player has
/// moved far from its center. The first map is built at once; every later one is built whole
/// on a worker (off the frame) from a copy of the weather and swapped in when done. Built on
/// the frame, a rebuild after a jump in weather time or a long move held one fixed step for
/// 9-15 ms on the PC (round 23), and spreading it over ticks still cost 0.5 ms a tick.
pub(crate) fn cloud_map_system(
    mut commands: Commands,
    sim: Res<WeatherSim>,
    mut map: ResMut<CloudMap>,
    busy: Local<Arc<AtomicBool>>,
) {
    if map.revision == 0 {
        build(&mut map, &sim);
        return;
    }
    if busy.load(Ordering::Acquire) {
        return;
    }
    let span = map.size as f64 * map.cell_m as f64;
    let center = map.origin + DVec2::splat(span * 0.5);
    let off = (center - sim.focus).abs().max_element();
    let since = (sim.time_s - map.built_at_s).abs();
    if since < 0.5 && off <= span * 0.1 {
        return;
    }
    busy.store(true, Ordering::Release);
    let mut next = Rebuild::start(&map, &sim);
    let size = map.size as usize;
    let sim = sim.clone();
    // Clears the flag if the build never runs or panics; the apply clears it otherwise.
    let guard = Busy {
        flag: busy.clone(),
        done: false,
    };
    let flag = busy.clone();
    commands.off_frame(
        "weather cloud map",
        move || {
            let mut guard = guard;
            next.rows_serial(&sim, size);
            let background = next.background(&sim, size);
            guard.done = true;
            (next, background)
        },
        move |world: &mut World, (next, background): (Rebuild, Vec4)| {
            flag.store(false, Ordering::Release);
            let mut map = world.resource_mut::<CloudMap>();
            // A map built meanwhile (at once, after a world shift) is on newer axes.
            if map.revision == next.after {
                next.install(&mut map, background);
            }
        },
    );
}

/// See [`cloud_map_system`].
struct Busy {
    flag: Arc<AtomicBool>,
    done: bool,
}

impl Drop for Busy {
    fn drop(&mut self) {
        if !self.done {
            self.flag.store(false, Ordering::Release);
        }
    }
}

/// PostUpdate, after world shifts: share the map's coverage as `engine_world`'s
/// [`CloudCoverMap`], so a far cloud layer (space's shell) draws its clouds where these are.
/// The coverage is copied when the map is rebuilt; the drift follows every frame.
pub(crate) fn publish_cover_system(
    sim: Res<WeatherSim>,
    map: Res<CloudMap>,
    mut cover: ResMut<CloudCoverMap>,
    mut published: Local<u64>,
) {
    let drift_m = sim
        .frame
        .dir_to_world((sim.cloud_drift - map.drift_at_build).as_vec2())
        .as_dvec2();
    if *published != map.revision || cover.revision == 0 {
        *published = map.revision;
        cover.origin = map.origin;
        cover.cell_m = map.cell_m;
        cover.size = map.size;
        cover.coverage = map.texels.iter().map(|t| t[0]).collect();
        cover.background = map.background.x;
        cover.revision += 1;
    }
    if cover.drift_m != drift_m {
        cover.drift_m = drift_m;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::WeatherPreset;
    use crate::sim::Weather;

    #[test]
    fn map_matches_the_weather() {
        engine_core::tasks::init_task_pools();
        let mut map = CloudMap::default();
        for (preset, lo, hi) in [
            (WeatherPreset::Clear, 0.0, 0.25),
            (WeatherPreset::Overcast, 0.8, 1.0),
        ] {
            let sim = WeatherSim::new(&Weather {
                preset,
                ..Default::default()
            });
            build(&mut map, &sim);
            let mean = map.texels.iter().map(|t| t[0] as f32 / 255.0).sum::<f32>()
                / map.texels.len() as f32;
            assert!(mean > lo && mean < hi, "{preset:?} coverage {mean}");
        }
        assert!(map.revision >= 2);
    }

    #[test]
    fn beyond_the_map_the_clouds_are_the_planets_systems() {
        engine_core::tasks::init_task_pools();
        let mut sim = WeatherSim::new(&Weather {
            preset: WeatherPreset::Overcast,
            ..Default::default()
        });
        let mut map = CloudMap::default();
        build(&mut map, &sim);
        assert_eq!(map.background.x, sim.base.cloud_cover);
        // Clear skies all around out there.
        sim.cover_field = Some(engine_world::CloudCoverMap {
            origin: DVec2::splat(-256_000.0),
            cell_m: 2000.0,
            size: 256,
            coverage: std::sync::Arc::from(vec![13u8; 256 * 256]),
            background: 0.05,
            revision: 1,
            ..Default::default()
        });
        build(&mut map, &sim);
        assert!(
            (map.background.x - 13.0 / 255.0).abs() < 1e-3,
            "{}",
            map.background.x
        );
    }

    #[test]
    fn the_shared_cover_is_the_maps_and_drifts_with_it() {
        engine_core::tasks::init_task_pools();
        let mut app = App::new();
        app.add_plugins((engine_world::WorldPlugin, crate::WeatherPlugin));
        app.update_n(3);
        let (origin, coverage, drift_at_build) = {
            let map = app.world.resource::<CloudMap>();
            let coverage: Vec<u8> = map.texels.iter().map(|t| t[0]).collect();
            (map.origin, coverage, map.drift_at_build)
        };
        let cover = app.world.resource::<CloudCoverMap>().clone();
        assert!(cover.revision > 0);
        assert_eq!(cover.size, MAP_SIZE);
        assert_eq!(cover.origin, origin);
        assert_eq!(&*cover.coverage, &coverage[..]);
        // Drift the pattern by hand: the shared map moves with it, the cover follows.
        let before = cover.cover_at(DVec2::new(1500.0, -2500.0));
        app.world.resource_mut::<WeatherSim>().cloud_drift =
            drift_at_build + DVec2::new(1000.0, 0.0);
        use bevy_ecs::system::RunSystemOnce;
        app.world.run_system_once(publish_cover_system).unwrap();
        let cover = app.world.resource::<CloudCoverMap>();
        let moved = cover.drift_m;
        assert!((moved.length() - 1000.0).abs() < 1e-3, "{moved}");
        let after = cover.cover_at(DVec2::new(1500.0, -2500.0) + moved);
        assert!((after - before).abs() < 1e-3, "{before} vs {after}");
    }
}

#[cfg(test)]
mod off_frame_tests {
    use super::*;
    use crate::presets::WeatherPreset;
    use crate::sim::Weather;
    use engine_core::off_frame::{OffFrameJobs, OffFrameSettings};

    #[test]
    fn rebuilds_run_off_the_frame_and_a_shift_drops_a_stale_one() {
        engine_core::tasks::init_task_pools();
        let mut app = App::new();
        app.add_plugins((engine_world::WorldPlugin, crate::WeatherPlugin));
        app.world.init_resource::<OffFrameJobs>();
        app.world.insert_resource(OffFrameSettings {
            inline: false,
            ..Default::default()
        });
        app.world
            .resource_mut::<Time>()
            .set_source(engine_core::time::TimeSource::Manual { step_secs: 0.1 });
        app.world.resource_mut::<Weather>().preset = WeatherPreset::PartlyCloudy;
        app.update_n(2);
        let first = app.world.resource::<CloudMap>().revision;
        assert!(first > 0, "the first map is built at once");
        // A long jump in weather time: the next map comes from a worker, not this frame.
        app.world.resource_mut::<WeatherSim>().time_s += 600.0;
        app.update();
        let jobs = app.world.resource::<OffFrameJobs>().pending(None);
        assert!(jobs > 0, "a rebuild is queued off the frame");
        engine_core::off_frame::finish(&mut app.world, None);
        let map = app.world.resource::<CloudMap>();
        assert!(map.revision > first);
        let built = map.built_at_s;
        let now = app.world.resource::<WeatherSim>().time_s;
        assert!((now - built).abs() < 1.0, "built at {built}, now {now}");
        // A job started before a map built at once (as a world shift does) is dropped.
        app.world.resource_mut::<WeatherSim>().time_s += 600.0;
        app.update();
        let before = {
            let sim = app.world.resource::<WeatherSim>().clone();
            let mut map = app.world.resource_mut::<CloudMap>();
            build(&mut map, &sim);
            (map.revision, map.origin)
        };
        engine_core::off_frame::finish(&mut app.world, None);
        let map = app.world.resource::<CloudMap>();
        assert_eq!((map.revision, map.origin), before);
    }
}

#[cfg(test)]
mod spike_bench {
    use super::*;
    use crate::sim::Weather;

    #[test]
    #[ignore]
    fn time_the_cloud_map() {
        engine_core::tasks::init_task_pools();
        let sim = WeatherSim::new(&Weather::default());
        let mut map = CloudMap::default();
        for _ in 0..3 {
            let t = std::time::Instant::now();
            build(&mut map, &sim);
            eprintln!(
                "cloud map build (parallel): {:.2} ms",
                t.elapsed().as_secs_f64() * 1e3
            );
        }
        let t = std::time::Instant::now();
        let mut n = 0.0;
        for y in 0..128 {
            for x in 0..128 {
                n += sim
                    .cell_at(DVec2::new(x as f64 * 1000.0, y as f64 * 1000.0))
                    .coverage;
            }
        }
        eprintln!(
            "serial 16384 cells: {:.2} ms ({n})",
            t.elapsed().as_secs_f64() * 1e3
        );
    }
}
