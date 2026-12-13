//! A rope ferry crossing, heard from the landing (sound only): the ferryman hauls the punt
//! away across 30 m of water and back.
//!
//! ```text
//! cargo run -p engine_audio --release --example ferry -- [out.wav] [--before]
//! ```
//!
//! The ferryman is a body with the animation param `haul` up while hauling, as the NPC module
//! sets it. `--before` turns the ferry sound off.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;
use engine_world::animation::AnimationParams;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ferry.wav"));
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
        ferries: !before,
        weather_ambience: false,
        water: false,
        nature: false,
        woods: false,
        moorings: false,
        frogs: false,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let ferryman = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(1.5, 0.6, 2.0),
        ))
        .id();
    let secs = 34.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        // Waits 1 s, hauls out 14 s, lands for 3 s, hauls back 14 s.
        let (haul, x) = if t < 1.0 {
            (false, 0.0)
        } else if t < 15.0 {
            (true, (t - 1.0) / 14.0 * 30.0)
        } else if t < 18.0 {
            (false, 30.0)
        } else if t < 32.0 {
            (true, 30.0 - (t - 18.0) / 14.0 * 30.0)
        } else {
            (false, 0.0)
        };
        app.world
            .get_mut::<Transform>(ferryman)
            .unwrap()
            .translation = DVec3::new(1.5, 0.6, 2.0 + x);
        app.world
            .get_mut::<AnimationParams>(ferryman)
            .unwrap()
            .set("haul", if haul { 1.0 } else { 0.0 });
        app.update();
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
