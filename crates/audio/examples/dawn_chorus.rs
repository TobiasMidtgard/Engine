//! Birds and insects (sound only). You stand in a meadow by a wood for three times of day: the
//! dawn chorus on a May morning (24 s), a hot July afternoon with cicadas (16 s) and a warm
//! summer night with owls and crickets (20 s). Where each bird perches and what it is are as
//! the game picks them.
//!
//! ```text
//! cargo run -p engine_audio --release --example dawn_chorus -- [out.wav]
//! ```
//!
//! To hear the birds and insects as they were before the recordings, empty
//! `assets/audio/birds.json` (`{"files": []}`) and run it again.

use std::path::PathBuf;
use std::sync::Arc;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{
    Ground, GroundQuery, GroundSample, SurfaceId, SurfaceMaterials, WeatherState, WorldPlugin,
};

/// The scenes: (seconds, hour, day of the year, sine of the sun's height, °C).
const SCENES: [(f64, f32, f32, f32, f32); 3] = [
    (24.0, 5.2, 140.0, 0.04, 11.0),
    (16.0, 14.5, 200.0, 0.8, 31.0),
    (20.0, 23.5, 200.0, -0.4, 21.0),
];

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
        .unwrap_or_else(|| PathBuf::from("dawn_chorus.wav"));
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
        weather_ambience: false,
        woods: false,
        water: false,
        bells: false,
        town: false,
        room_crowds: false,
        frogs: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    let grass = app
        .world
        .resource::<SurfaceMaterials>()
        .id("grass")
        .expect("grass is built in");
    app.insert_resource(Ground(Arc::new(Meadow(grass))));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let secs: f64 = SCENES.iter().map(|s| s.0).sum();
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut last = usize::MAX;
    for f in 0..frames {
        let t = f as f64 / fps;
        let mut i = 0;
        let mut from = 0.0;
        while i + 1 < SCENES.len() && t >= from + SCENES[i].0 {
            from += SCENES[i].0;
            i += 1;
        }
        if i != last {
            last = i;
            println!("{from:5.1} s  {:04.1} h, day {}", SCENES[i].1, SCENES[i].2);
        }
        let (_, hour, day, sun, celsius) = SCENES[i];
        {
            let mut w = app.world.resource_mut::<WeatherState>();
            w.time_of_day_h = hour;
            w.day_of_year = day;
            w.temperature_c = celsius;
            w.wind = Vec3::new(1.0, 0.0, 0.0);
            w.precipitation_mm_h = 0.0;
            w.fog = 0.0;
            w.sun_direction = Vec3::new((1.0 - sun * sun).sqrt(), sun, 0.0);
        }
        app.update();
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    println!("wrote {}", out.display());
}
