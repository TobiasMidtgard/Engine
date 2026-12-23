//! The hero getting better (sound only, the UI bus): a skill up at 0.5 s, a technique learned
//! from a trainer at 3 s, another skill up at 6.5 s, a breakthrough at 9 s, and at 13 s a skill
//! up that brings a level up; at 18 s a companion levels up, which is not the player's and is
//! not heard.
//!
//! ```text
//! cargo run -p engine_audio --release --example progress -- [out.wav] [--before]
//! ```
//!
//! The moments are the role-playing game's story events (`skill_up`, `learn`, `breakthrough`,
//! `level_up`) for the player's character (the body with `Interactor`). `--before` is as it
//! was: their toasts came up in silence.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{Interactor, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("progress.wav"));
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
        progress: !before,
        bells: false,
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.resource_mut::<WeatherState>().time_of_day_h = 19.5;
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 0.5, -2.0), Vec3::Y),
    ));
    let hero = app
        .world
        .spawn((
            Interactor,
            Transform::from_translation(DVec3::new(0.0, 0.0, -3.0)),
        ))
        .id();
    let friend = app
        .world
        .spawn(Transform::from_translation(DVec3::new(1.5, 0.0, -2.5)))
        .id();
    let moments = [
        (0.5, hero, "skill_up"),
        (3.0, hero, "learn"),
        (6.5, hero, "skill_up"),
        (9.0, hero, "breakthrough"),
        (13.0, hero, "skill_up"),
        (13.0, hero, "level_up"),
        (18.0, friend, "level_up"),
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
        for &(when, who, name) in &moments {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(StoryEvent {
                    kind: name.into(),
                    actor: Some(who),
                    ..Default::default()
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("progress."))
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
