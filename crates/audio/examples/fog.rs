//! Fog at the harbour (sound only). You stand on a quay with the open sea beyond it on a calm
//! late morning. From 3 s the fog rolls in, thick by 10 s: the gulls and songbirds go quieter,
//! the bell buoy out in the fairway rings as the swell rolls it, and the foghorn on the
//! headland sounds every 30 s (first at about 14 s). `--before`: the same morning without the
//! fog signals or the fog's hush.
//!
//! ```text
//! cargo run -p engine_audio --release --example fog -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{GameClock, WaterQuery, WaterSample, WeatherState, WorldPlugin};

const END_S: f64 = 50.0;
const FOG: (f64, f64) = (3.0, 10.0);

/// The sea beyond the quay (z past 8 m), deepening out to 12 m.
struct Sea;

impl WaterQuery for Sea {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        (p.z > 8.0).then(|| WaterSample {
            surface_height: 0.0,
            depth: (2.5 + (p.z - 8.0) as f32 * 0.05).min(12.0),
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("fog.wav"));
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
        fog_signals: !before,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_world::Water(std::sync::Arc::new(Sea)));
    if let Some(mut c) = app.world.get_resource_mut::<GameClock>() {
        c.set_hour(10.5);
    }
    let set_weather = |app: &mut App, fog: f32| {
        if let Some(mut w) = app.world.get_resource_mut::<WeatherState>() {
            w.time_of_day_h = 10.5;
            w.wind = Vec3::new(2.5, 0.0, 1.0);
            w.temperature_c = 9.0;
            w.precipitation_mm_h = 0.0;
            w.fog = fog;
        }
    };
    set_weather(&mut app, 0.0);
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.7, 6.0).looking_at(DVec3::new(0.0, 1.7, 40.0), Vec3::Y),
    ));
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, END_S as f32 + 0.5)
        .expect("start recording");
    let total = (END_S * fps) as usize;
    for f in 0..total {
        let t = f as f64 / fps;
        let k = ((t - FOG.0) / (FOG.1 - FOG.0)).clamp(0.0, 1.0) as f32;
        // The before had no fog in its sound at all: the weather is the same.
        set_weather(&mut app, 0.9 * k);
        app.update();
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {} ({END_S:.0} s)", out.display());
}
