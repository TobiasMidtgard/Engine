//! Still water alive (sound only): the bank of a pond on a still, warm afternoon, the water
//! 14 m across and a metre deep, you standing at its edge. Marsh gas comes up and bursts here
//! and there, and fish rise, now and then one turning with a plop.
//!
//! ```text
//! cargo run -p engine_audio --release --example pond -- [out.wav] [--secs 40]
//! ```
//!
//! The water is any `WaterQuery`'s still, shallow water.

use std::path::PathBuf;
use std::sync::Arc;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{WaterQuery, WaterSample, WeatherState, WorldPlugin};

/// A round pond 14 m across, its middle 7.5 m ahead of the listener.
struct Pond;

impl WaterQuery for Pond {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        let d = (p.x * p.x + (p.z + 7.5) * (p.z + 7.5)).sqrt();
        (d < 7.0).then_some(WaterSample {
            surface_height: 0.0,
            depth: 1.0,
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args
        .iter()
        .find(|a| !a.starts_with("--") && a.parse::<f64>().is_err())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("pond.wav"));
    let secs: f64 = args
        .iter()
        .position(|a| a == "--secs")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(40.0);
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
        frogs: false,
        town: false,
        room_crowds: false,
        weather_ambience: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_world::Water(Arc::new(Pond)));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 15.0;
        w.wind = Vec3::new(1.0, 0.0, 0.5);
        w.precipitation_mm_h = 0.0;
        w.temperature_c = 22.0;
    }
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 0.0, -7.5), Vec3::Y),
    ));
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("pond"))
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    for (t, name) in &cues {
        println!("{t:6.2}s  {name}");
    }
    println!("wrote {}", out.display());
}
