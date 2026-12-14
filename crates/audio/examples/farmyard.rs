//! A farmyard from first light to morning (sound only). You stand in the yard of a farmhouse;
//! another farm lies 260 m off across the fields. Until 16 s it is half an hour before
//! sunrise: the cockerels crow, farm answering farm, and the hens are still in. Over the next
//! 14 s the sun comes up, and from 30 s it is a morning in the yard, the hens about your feet.
//! `--before`: without the farmyard.
//!
//! ```text
//! cargo run -p engine_audio --release --example farmyard -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{GameClock, Room, WeatherState, WorldPlugin};

const END_S: f64 = 48.0;
const SUNRISE: (f64, f64) = (16.0, 30.0);
const HOURS: (f32, f32) = (5.4, 8.6);

/// The sun for an hour of a spring day (rising at 6, setting at 18).
fn sun(hour: f32) -> Vec3 {
    let e = 0.8 * ((hour - 6.0) / 12.0 * std::f32::consts::PI).sin();
    let h = (hour - 12.0) / 12.0 * std::f32::consts::PI;
    Vec3::new(h.sin() * e.cos(), e.sin(), -h.cos() * e.cos()).normalize()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("farmyard.wav"));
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
        farmyard: !before,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    // The farmhouse (its front, and the yard, to +Z) and a neighbour's across the fields.
    for (name, at) in [
        ("home.farmhouse", DVec3::new(0.0, 1.5, -6.0)),
        ("hill.farm.house", DVec3::new(-180.0, 1.5, -190.0)),
    ] {
        app.world.spawn((
            Room::new(name, Vec3::new(5.0, 1.5, 3.0)),
            Transform::from_translation(at),
        ));
    }
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(1.0, 1.7, 3.0))
            .looking_at(DVec3::new(-20.0, 1.7, -30.0), Vec3::Y),
    ));
    let weather = |app: &mut App, hour: f32| {
        if let Some(mut c) = app.world.get_resource_mut::<GameClock>() {
            c.set_hour(f64::from(hour));
        }
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = hour;
        w.sun_direction = sun(hour);
        w.precipitation_mm_h = 0.0;
        w.temperature_c = 9.0;
        w.wind = Vec3::new(1.5, 0.0, 0.5);
        w.gustiness = 0.2;
    };
    weather(&mut app, HOURS.0);
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, END_S as f32 + 0.5)
        .expect("start recording");
    let total = (END_S * fps) as usize;
    let mut heard: Vec<(f64, String)> = Vec::new();
    for f in 0..total {
        let t = f as f64 / fps;
        let k = ((t - SUNRISE.0) / (SUNRISE.1 - SUNRISE.0)).clamp(0.0, 1.0) as f32;
        weather(&mut app, HOURS.0 + (HOURS.1 - HOURS.0) * k);
        app.update();
        let cues = app.world.resource::<Messages<AudioCue>>();
        heard.extend(
            cues.iter_current_update_messages()
                .filter(|c| c.name.starts_with("farmyard."))
                .map(|c| (t, c.name.clone())),
        );
    }
    for (t, name) in &heard {
        println!("{t:5.1} s  {name}");
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {} ({END_S:.0} s)", out.display());
}
