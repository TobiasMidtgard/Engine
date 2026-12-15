//! Hiding bodies (sound only): a castle storeroom at night, you by the door. At 1 s a chest
//! 3 m off has its lid lifted, at 2.5 s a body is bundled into it and at 4.5 s the lid drops
//! shut. Then the bodies left lying are found: at 7.5 s a watchman 12 m off finds one out
//! cold, at 10.5 s a maid 9 m off finds one dead, at 14 s a guard finds a pool of blood.
//!
//! ```text
//! cargo run -p engine_audio --release --example hidden_bodies -- [out.wav] [--before]
//! ```
//!
//! The moments are the RPG's story words `lid_opened`, `hid_body`, `lid_shut` and
//! `found_body`. `--before` is as it was: nothing is heard.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{Appearance, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("hidden_bodies.wav"));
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
        delve: !before,
        fright: !before,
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
    app.world.resource_mut::<WeatherState>().time_of_day_h = 23.0;
    let spawn = |app: &mut App, x: f64, z: f64| {
        app.world
            .spawn(Transform::from_translation(DVec3::new(x, 0.0, z)))
            .id()
    };
    let chest = spawn(&mut app, 2.0, -2.2);
    let hero = spawn(&mut app, 2.0, -1.4);
    let body = spawn(&mut app, 1.4, -1.6);
    let person = |app: &mut App, x: f64, z: f64, sex: f32| {
        app.world
            .spawn((
                Transform::from_translation(DVec3::new(x, 0.0, z)),
                Appearance {
                    sex,
                    age: 34.0,
                    ..Default::default()
                },
            ))
            .id()
    };
    let watchman = person(&mut app, -6.0, -10.5, 1.0);
    let maid = person(&mut app, 5.0, -7.5, 0.0);
    let guard = person(&mut app, -3.0, -6.0, 1.0);
    let lying = spawn(&mut app, -5.0, -11.5);
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    // (when, word, actor, target, item)
    let moments = [
        (1.0, "lid_opened", Some(hero), Some(chest), ""),
        (2.5, "hid_body", Some(hero), Some(body), "out_cold"),
        (4.5, "lid_shut", Some(hero), Some(chest), ""),
        (7.5, "found_body", Some(lying), Some(watchman), "out_cold"),
        (10.5, "found_body", Some(lying), Some(maid), "dead"),
        (14.0, "found_body", Some(lying), Some(guard), "blood"),
    ];
    let secs = 17.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        for &(when, kind, actor, target, item) in &moments {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor,
                    target,
                    item: item.into(),
                    amount: 1.0,
                    ..Default::default()
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("delve") || c.name.starts_with("fright"))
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
