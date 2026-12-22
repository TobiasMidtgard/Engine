//! A walk in the rain (sound only): steady rain of 6 mm/h, heard in a garden, on a stone
//! square and at a pond's edge, then from under four roofs one after another: a tin lean-to,
//! a plank barn, a tiled loft and a thatched cottage. Eight seconds each.
//!
//! ```text
//! cargo run -p engine_audio --release --example rain_walk -- [out.wav] [--before]
//! ```
//!
//! What the rain falls on comes from the world's ground and water, and the roofs from the
//! physics world, as in a game. `--before` loads no rain recordings: the rain and the roofs
//! as they were modelled until now.

use std::path::PathBuf;
use std::sync::Arc;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::physics::{ColliderShape, Hit, PhysicsQueries, PhysicsQuery, QueryFilter};
use engine_world::{
    Ground, GroundQuery, GroundSample, PrecipitationKind, SurfaceId, SurfaceMaterials, Water,
    WaterQuery, WaterSample, WeatherState, WorldPlugin,
};

/// Seconds at each stop.
const STOP_S: f64 = 8.0;
/// Where each stop is along X, m: garden, square, pond, then the four roofs.
const STOPS: [f64; 7] = [0.0, 100.0, 200.0, 300.0, 400.0, 500.0, 600.0];

#[derive(Clone, Copy)]
struct Surfaces {
    grass: SurfaceId,
    rock: SurfaceId,
    metal: SurfaceId,
    wood: SurfaceId,
    thatch: SurfaceId,
}

/// The ground: grass in the garden, stone everywhere else.
struct Land(Surfaces);

impl GroundQuery for Land {
    fn sample(&self, p: DVec3) -> Option<GroundSample> {
        Some(GroundSample {
            height: 0.0,
            normal: Vec3::Y,
            surface: if p.x < 50.0 || p.x > 150.0 {
                self.0.grass
            } else {
                self.0.rock
            },
        })
    }
}

/// The pond: everything past x = 198 m round the third stop.
struct Pond;

impl WaterQuery for Pond {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        (p.x > 196.0 && p.x < 250.0).then_some(WaterSample {
            surface_height: 0.0,
            depth: 1.2,
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

/// The roofs over the last four stops: (material, height above the ground).
struct Roofs(Surfaces);

impl Roofs {
    fn over(&self, x: f64) -> Option<(SurfaceId, f64)> {
        let s = &self.0;
        [
            (STOPS[3], s.metal, 2.6),
            (STOPS[4], s.wood, 4.5),
            (STOPS[5], s.rock, 3.0),
            (STOPS[6], s.thatch, 3.2),
        ]
        .into_iter()
        .find(|r| (x - r.0).abs() < 5.0)
        .map(|r| (r.1, r.2))
    }
}

impl PhysicsQuery for Roofs {
    fn raycast(&self, origin: DVec3, dir: Vec3, max: f32, filter: &QueryFilter) -> Option<Hit> {
        if dir.y < 0.9 {
            return None;
        }
        let (surface, y) = self.over(origin.x)?;
        let entity = Entity::from_raw_u32(10 + (origin.x / 100.0) as u32).unwrap();
        let distance = (y - origin.y) as f32;
        (distance > 0.0 && distance <= max && !filter.exclude.contains(&entity)).then(|| Hit {
            entity,
            point: DVec3::new(origin.x, y, origin.z),
            normal: -Vec3::Y,
            distance,
            surface,
        })
    }
    fn shapecast(
        &self,
        _: &ColliderShape,
        _: DVec3,
        _: Quat,
        _: Vec3,
        _: f32,
        _: &QueryFilter,
    ) -> Option<Hit> {
        None
    }
    fn overlap(&self, _: &ColliderShape, _: DVec3, _: Quat, _: &QueryFilter, _: &mut Vec<Entity>) {}
    fn closest_point(&self, _: DVec3, _: f32, _: &QueryFilter) -> Option<Hit> {
        None
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("rain_walk.wav"));
    let fps = 60.0;
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / fps,
        });
    app.insert_resource(AudioSettings {
        output: AudioOutput::Offline,
        bells: false,
        woods: false,
        nature: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    // Before: a root with no recordings in it, so the rain is modelled alone.
    let root = if before {
        std::env::temp_dir().join("rain_walk_no_recordings")
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    };
    app.insert_resource(engine_audio::recordings::Recordings::with_root(root));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 15.0;
        w.sun_direction = Vec3::new(-0.4, 0.5, 0.3).normalize();
        w.cloud_cover = 1.0;
        w.precipitation_mm_h = 6.0;
        w.precipitation_kind = PrecipitationKind::Rain;
        w.wind = Vec3::new(1.5, 0.0, 0.6);
    }
    let surfaces = {
        let m = app.world.resource::<SurfaceMaterials>();
        Surfaces {
            grass: m.id_or_default("grass"),
            rock: m.id_or_default("rock"),
            metal: m.id_or_default("metal"),
            wood: m.id_or_default("wood"),
            thatch: m.id_or_default("leaves"),
        }
    };
    app.insert_resource(PhysicsQueries(Arc::new(Roofs(surfaces))));
    app.insert_resource(Ground(Arc::new(Land(surfaces))));
    app.insert_resource(Water(Arc::new(Pond)));
    let ears = app
        .world
        .spawn((AudioListener::default(), Transform::IDENTITY))
        .id();
    let secs = STOP_S * STOPS.len() as f64;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let names = ["garden", "square", "pond", "tin", "barn", "tiles", "thatch"];
    let mut at = usize::MAX;
    for f in 0..(secs * fps) as usize {
        let t = f as f64 / fps;
        let k = ((t / STOP_S) as usize).min(STOPS.len() - 1);
        if k != at {
            at = k;
            println!("{t:5.1} s  {}", names[k]);
        }
        app.world.get_mut::<Transform>(ears).unwrap().translation = DVec3::new(STOPS[k], 1.7, 0.0);
        app.update();
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
