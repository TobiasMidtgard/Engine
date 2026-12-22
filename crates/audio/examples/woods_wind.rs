//! Wind in the woods (sound only). You stand in four places for 14 s each while the wind
//! rises from a breeze (2 m/s) to a gale (10 m/s) and drops back: a summer meadow, a summer
//! beech wood, a pine wood and the beech wood in January with its leaves down.
//!
//! ```text
//! cargo run -p engine_audio --release --example woods_wind -- [out.wav]
//! ```

use std::path::PathBuf;
use std::sync::Arc;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{
    ForestCover, ForestQuery, ForestSample, Ground, GroundQuery, GroundSample, SurfaceId,
    SurfaceMaterials, WeatherState, WorldPlugin,
};

/// Seconds in each place.
const STAY_S: f64 = 14.0;
/// The places, 1 km apart along x: (wood, conifer share, day of the year).
const PLACES: [(f32, f32, f32); 4] = [
    (0.0, 0.0, 180.0),
    (0.9, 0.0, 180.0),
    (0.9, 1.0, 180.0),
    (0.9, 0.0, 15.0),
];

/// Woods by the km along x.
struct Stands;

impl ForestQuery for Stands {
    fn sample(&self, p: DVec3) -> Option<ForestSample> {
        let i = ((p.x + 500.0) / 1000.0).floor().clamp(0.0, 3.0) as usize;
        let (density, conifer, _) = PLACES[i];
        (density > 0.0).then_some(ForestSample { density, conifer })
    }
}

/// Flat grass everywhere.
struct Meadow(SurfaceId);

impl GroundQuery for Meadow {
    fn sample(&self, _: DVec3) -> Option<GroundSample> {
        Some(GroundSample {
            height: 0.0,
            normal: Vec3::Y,
            surface: self.0,
        })
    }
}

fn main() {
    let out = std::env::args()
        .skip(1)
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("woods_wind.wav"));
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
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    let grass = app
        .world
        .resource::<SurfaceMaterials>()
        .id("grass")
        .expect("grass is built in");
    app.insert_resource(Ground(Arc::new(Meadow(grass))));
    app.insert_resource(ForestCover(Arc::new(Stands)));
    let listener = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let secs = STAY_S * PLACES.len() as f64;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    for f in 0..frames {
        let t = f as f64 / fps;
        let i = ((t / STAY_S) as usize).min(PLACES.len() - 1);
        let u = (t - i as f64 * STAY_S) / STAY_S;
        // Up to a gale and back down in each place.
        let wind = 2.0 + 8.0 * (std::f64::consts::PI * u).sin().powi(2);
        {
            let mut w = app.world.resource_mut::<WeatherState>();
            w.time_of_day_h = 11.0;
            w.day_of_year = PLACES[i].2;
            w.wind = Vec3::new(wind as f32, 0.0, 0.0);
        }
        app.world
            .entity_mut(listener)
            .insert(Transform::from_xyz(1000.0 * i as f64, 1.7, 0.0));
        app.update();
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    println!("wrote {}", out.display());
}
