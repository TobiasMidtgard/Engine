//! Talking with the hands (sound only): two villagers in a market lane, 2 m from you. He
//! points the way (1 s), she shrugs (3.5 s), he scratches his head (5.5 s), she nods (8.5 s),
//! he shakes his head (10 s), she beckons him along (11.5 s); he folds his arms (14 s), she
//! puts her hands on her hips (16 s), and he lets his arms go (19 s).
//!
//! ```text
//! cargo run -p engine_audio --release --example gestures -- [out.wav] [--before]
//! ```
//!
//! `--before` is before this round: the gestures make no sound.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{Appearance, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("gestures.wav"));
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
    let person = |app: &mut App, x: f64, sex: f32| {
        app.world
            .spawn((
                Appearance {
                    sex,
                    ..Default::default()
                },
                AnimationParams::default(),
                Transform::from_xyz(x, 0.0, -2.0),
            ))
            .id()
    };
    let him = person(&mut app, -0.6, 1.0);
    let her = person(&mut app, 0.6, 0.0);
    let script: [(f64, Entity, &str); 6] = [
        (1.0, him, "point_at"),
        (3.5, her, "shrug"),
        (5.5, him, "scratch_head"),
        (8.5, her, "nod_yes"),
        (10.0, him, "shake_head"),
        (11.5, her, "beckon"),
    ];
    let secs = 21.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        let dt = 1.0 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 11.0;
        if !before {
            for (at, who, name) in script {
                if (at..at + dt).contains(&t) {
                    app.world.write_message(AnimationTrigger {
                        entity: who,
                        name: name.into(),
                    });
                }
            }
            let mut p = app.world.get_mut::<AnimationParams>(him).unwrap();
            p.set(
                "cross_arms",
                if (14.0..19.0).contains(&t) { 1.0 } else { 0.0 },
            );
            let mut p = app.world.get_mut::<AnimationParams>(her).unwrap();
            p.set("hands_on_hips", if t >= 16.0 { 1.0 } else { 0.0 });
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("gesture"))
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
