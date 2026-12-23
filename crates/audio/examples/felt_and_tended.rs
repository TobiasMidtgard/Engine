//! Felt and tended (sound only): a cutpurse lifts the purse of a woman 2 m in front of you
//! at 1.5 s and she feels it, clapping a hand to her belt; at 5 s a man lying hurt in the
//! road 3 m off is given water by a neighbour kneeling at his head, and at 15 s his leg is
//! bound.
//!
//! ```text
//! cargo run -p engine_audio --release --example felt_and_tended -- [out.wav] [--before]
//! ```
//!
//! `--before` is before this round: the lift and the neighbour heard, the woman's pat and the
//! hurt man (NPC AI's `pat_purse`, `drink_given_downed` and `leg_bound_downed`) silent.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::StoryEvent;
use engine_world::animation::AnimationTrigger;
use engine_world::{Appearance, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("felt_and_tended.wav"));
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
            .looking_at(DVec3::new(0.0, 1.0, -2.5), Vec3::Y),
    ));
    let body = |app: &mut App, sex: f32, age: f32, at: DVec3| {
        app.world
            .spawn((
                Appearance {
                    sex,
                    age,
                    ..Default::default()
                },
                Transform::from_translation(at),
            ))
            .id()
    };
    let woman = body(&mut app, 0.0, 35.0, DVec3::new(0.8, 0.0, -2.0));
    let thief = body(&mut app, 1.0, 19.0, DVec3::new(1.2, 0.0, -2.3));
    let hurt = body(&mut app, 1.0, 45.0, DVec3::new(-1.0, 0.0, -3.0));
    let neighbour = body(&mut app, 0.0, 50.0, DVec3::new(-0.4, 0.0, -3.0));
    let secs = 26.0;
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
        let now = |at: f64| (at..at + dt).contains(&t);
        if now(1.5) {
            app.world.write_message(StoryEvent {
                kind: "cut_purse".into(),
                actor: Some(thief),
                target: Some(woman),
                item: "purse".into(),
                amount: 4.0,
                ..Default::default()
            });
        }
        let mut trigger = |who: Entity, name: &str, new: bool| {
            if !(before && new) {
                app.world.write_message(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
        };
        if now(1.5) {
            trigger(woman, "pat_purse", true);
        }
        if now(5.0) {
            trigger(neighbour, "give_drink", false);
            trigger(hurt, "drink_given_downed", true);
        }
        if now(15.0) {
            trigger(neighbour, "bind_leg", false);
            trigger(hurt, "leg_bound_downed", true);
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("cutpurse") || c.name.starts_with("rescue"))
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    let n = cues.len();
    for (t, name) in cues.iter().take(10) {
        println!("{t:6.2}s  {name}");
    }
    println!(
        "{n} cues; wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
