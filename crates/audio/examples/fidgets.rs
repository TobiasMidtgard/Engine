//! Standing about (sound only): three villagers wait by a well, 2 m from you, fidgeting as
//! Animation's idles have them (each fidget counted in `fidget_count`, named by
//! `fidget_last`): he rubs his hands (1 s), she brushes off her sleeve (4.5 s), the old man
//! rolls his shoulders (8 s), she looks around (11 s), he shades his eyes (15.5 s), the old man
//! rubs his hands (20 s) and she rolls her shoulders (23.5 s).
//!
//! ```text
//! cargo run -p engine_audio --release --example fidgets -- [out.wav] [--before]
//! ```
//!
//! `--before` is before this round: the fidgets make no sound.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{Appearance, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("fidgets.wav"));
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
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -2.0), Vec3::Y),
    ));
    let person = |app: &mut App, x: f64, sex: f32, age: f32| {
        app.world
            .spawn((
                Appearance {
                    sex,
                    age,
                    ..Default::default()
                },
                AnimationParams::default(),
                Transform::from_xyz(x, 0.0, -2.0),
            ))
            .id()
    };
    let him = person(&mut app, -0.9, 1.0, 30.0);
    let her = person(&mut app, 0.2, 0.0, 25.0);
    let old = person(&mut app, 1.1, 1.0, 70.0);
    // (when, who, which of Animation's FIDGETS).
    let script: [(f64, Entity, f32); 7] = [
        (1.0, him, 2.0),
        (4.5, her, 4.0),
        (8.0, old, 1.0),
        (11.0, her, 0.0),
        (15.5, him, 3.0),
        (20.0, old, 2.0),
        (23.5, her, 1.0),
    ];
    let secs = 27.5;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        let dt = 1.0 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 10.0;
        if !before {
            for (at, who, which) in script {
                if (at..at + dt).contains(&t) {
                    let mut p = app.world.get_mut::<AnimationParams>(who).unwrap();
                    let n = p.get("fidget_count");
                    p.set("fidget_last", which);
                    p.set("fidget_count", n + 1.0);
                }
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("fidget"))
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    for (t, name) in &cues {
        println!("{t:6.2}s  {name}");
    }
    println!(
        "wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
