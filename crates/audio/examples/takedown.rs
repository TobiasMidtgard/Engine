//! Stealth takedowns (sound only): a castle yard at night, you by the gate. Three guards
//! stand watch, 3.5, 6 and 8 m off, each with someone creeping up behind. At 1 s the nearest
//! is choked out; at 8 s the second is knocked out with one blow to the head; at 13 s the
//! third is stabbed from behind and lowered to the ground, the dagger wiped and sheathed.
//! At 18 s the first comes round and gets up off its back, at 21.5 s the second off its face.
//!
//! ```text
//! cargo run -p engine_audio --release --example takedown -- [out.wav] [--before]
//! ```
//!
//! The moments are the animation triggers the takedown pairs send: `takedown_choke` /
//! `choked`, `takedown_knockout` / `knocked_out_from_behind` and `takedown_lethal` /
//! `stabbed_from_behind`, then `get_up_back` and `get_up_front`. `--before` is as it was:
//! nothing is heard.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationTrigger;
use engine_world::{WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("takedown.wav"));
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
        takedowns: !before,
        get_ups: !before,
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
    app.world.resource_mut::<WeatherState>().time_of_day_h = 23.5;
    // (guard x, z, facing x): the guard looks out, the one behind is 0.45 m back.
    let pairs: Vec<(Entity, Entity)> = [(1.6, -3.1, 1.0), (-3.0, -5.2, -1.0), (2.8, -7.5, 1.0)]
        .iter()
        .map(|&(x, z, fx)| {
            let guard = DVec3::new(x, 0.0, z);
            let ahead = DVec3::new(fx, 0.0, 0.0);
            let victim = app
                .world
                .spawn(Transform::from_translation(guard).looking_at(guard + ahead, Vec3::Y))
                .id();
            let from = guard - ahead * 0.45;
            let attacker = app
                .world
                .spawn(Transform::from_translation(from).looking_at(guard + ahead, Vec3::Y))
                .id();
            (attacker, victim)
        })
        .collect();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let moves = [
        (1.0, "takedown_choke", "choked"),
        (8.0, "takedown_knockout", "knocked_out_from_behind"),
        (13.0, "takedown_lethal", "stabbed_from_behind"),
    ];
    let get_ups = [(18.0, 0, "get_up_back"), (21.5, 1, "get_up_front")];
    let secs = 25.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        for (&(when, attack, struck), &(attacker, victim)) in moves.iter().zip(&pairs) {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(AnimationTrigger {
                    entity: attacker,
                    name: attack.into(),
                });
                app.world.write_message(AnimationTrigger {
                    entity: victim,
                    name: struck.into(),
                });
            }
        }
        for &(when, k, name) in &get_ups {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(AnimationTrigger {
                    entity: pairs[k].1,
                    name: name.into(),
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("takedown") || c.name == "get_up")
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
