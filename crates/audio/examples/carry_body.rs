//! Carrying a body over the shoulder (sound only): a guardhouse yard by night, you in the
//! shadow of the wall. A guard lies out cold 5 m off; at 1 s someone heaves them up over a
//! shoulder, carries them across the yard and lays them down at 9.5 s; at 12.5 s lifts them
//! again, carries them to a chest and dumps them in at 19 s (the game telling `hid_body` as
//! the lid comes down, which is not heard twice).
//!
//! ```text
//! cargo run -p engine_audio --release --example carry_body -- [out.wav] [--before]
//! ```
//!
//! The moments are Animation's carry triggers (`lift_body`, `put_down_body`, `dump_body`, the
//! body's `lifted`, `put_down`, `dumped`) and param `carrying_body`, with the RPG's
//! `hid_body`. `--before` is as it was: only the body hidden in the chest.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("carry_body.wav"));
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
        shouldered: !before,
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
    app.world.resource_mut::<WeatherState>().time_of_day_h = 1.0;
    let start = DVec3::new(-2.0, 0.0, -5.0);
    let hero = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_translation(start).looking_at(start + DVec3::X, Vec3::Y),
        ))
        .id();
    let guard = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_translation(start),
        ))
        .id();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let secs = 22.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    let play = |app: &mut App, e: Entity, name: &str| {
        app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let carrying = |app: &mut App, on: bool| {
        if let Some(mut p) = app.world.get_mut::<AnimationParams>(hero) {
            p.set("carrying_body", if on { 1.0 } else { 0.0 });
        }
    };
    for i in 0..frames {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        if at(1.0) || at(12.5) {
            play(&mut app, hero, "lift_body");
            play(&mut app, guard, "lifted");
        }
        if at(3.2) || at(14.7) {
            carrying(&mut app, true);
        }
        // Walking with the load: across the yard, then back to the chest.
        let walk = if (3.2..9.3).contains(&t) {
            Some(DVec3::new(0.9, 0.0, 0.0))
        } else if (14.7..18.8).contains(&t) {
            Some(DVec3::new(-0.8, 0.0, -0.4))
        } else {
            None
        };
        if let Some(v) = walk {
            for e in [hero, guard] {
                if let Some(mut tr) = app.world.get_mut::<Transform>(e) {
                    tr.translation += v / fps;
                }
            }
        }
        if at(9.5) {
            carrying(&mut app, false);
            play(&mut app, hero, "put_down_body");
            play(&mut app, guard, "put_down");
        }
        if at(19.0) {
            carrying(&mut app, false);
            play(&mut app, hero, "dump_body");
            play(&mut app, guard, "dumped");
        }
        if at(19.8) {
            app.world.write_message(StoryEvent {
                kind: "hid_body".into(),
                actor: Some(hero),
                target: Some(guard),
                item: "out_cold".into(),
                ..Default::default()
            });
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("carry") || c.name.starts_with("delve"))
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
