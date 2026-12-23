//! A potter's day out of doors (sound only): a potter 3 m in front of you carries out its
//! work in two goes (1 s and 3.5 s), sets two finished pots aside on the plank on its left
//! (8 s and 12 s), and as a storm brews at 15 s carries it all back in, two goes.
//!
//! ```text
//! cargo run -p engine_audio --release --example craft_goes -- [out.wav]
//! ```
//!
//! The moments are what NPC AI's crafts send now: `set_out`, `craft_out`, `set_aside_left`,
//! `pack_in`, `craft_in` (renamed on 12-15; the "before" was rendered with the old
//! `trades.rs` and `battening.rs`).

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
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("craft_goes.wav"));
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
    let potter = app
        .world
        .spawn((
            Appearance {
                sex: 1.0,
                age: 40.0,
                ..Default::default()
            },
            Transform::from_xyz(1.0, 0.0, -3.0).looking_at(DVec3::new(0.0, 0.0, 0.0), Vec3::Y),
        ))
        .id();
    let secs = 22.0;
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
        let now = |at: f64| (at..at + dt).contains(&t);
        let story = |app: &mut App, kind: &str| {
            app.world.write_message(StoryEvent {
                kind: kind.into(),
                actor: Some(potter),
                item: "potter".into(),
                amount: 1.0,
                ..Default::default()
            });
        };
        let trigger = |app: &mut App, name: &str| {
            app.world.write_message(AnimationTrigger {
                entity: potter,
                name: name.into(),
            });
        };
        if now(1.0) {
            trigger(&mut app, "set_out");
        }
        if now(3.5) {
            story(&mut app, "craft_out");
        }
        if now(8.0) || now(12.0) {
            trigger(&mut app, "set_aside_left");
        }
        if now(15.0) {
            app.world.write_message(StoryEvent {
                kind: "storm_coming".into(),
                amount: 4.0,
                ..Default::default()
            });
            trigger(&mut app, "pack_in");
        }
        if now(17.5) {
            trigger(&mut app, "pack_in");
        }
        if now(20.0) {
            story(&mut app, "craft_in");
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("trade") || c.name.starts_with("batten"))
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
    println!("{n} cues; wrote {}", out.display());
}
