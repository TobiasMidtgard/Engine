//! A game of Bones at an inn table (sound only): you sit at the table, the dice tray in front
//! of you. Your turn: the cup shaken and six dice thrown at 1.8 s, four thrown again at 5.6 s,
//! two at 9.4 s, then you bank and sweep them up. The other player's turn: six at 14 s, three
//! at 17.8 s, swept up. At 21.5 s you win the 20-crown stake and scoop the coins.
//!
//! ```text
//! cargo run -p engine_audio --release --example dice -- [out.wav] [--before]
//! ```
//!
//! The moments are what the RPG's dice game sends: triggers `dice_shake`, `dice_throw`,
//! `dice_land`, `dice_keep`, `dice_gather` and `dice_pay` on the tray with its `dice_left`
//! param, and the story event `dice_won`. `--before` is as it was: the dice silent.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::Vec3;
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
        .unwrap_or_else(|| PathBuf::from("dice.wav"));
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
        dice: !before,
        bells: false,
        woods: false,
        nature: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 21.0;
        w.wind = Vec3::ZERO;
    }
    // The tray on the table, you sat at it (facing -Z).
    let tray = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.8, -0.6),
        ))
        .id();
    let you = app.world.spawn(Transform::from_xyz(0.0, 0.0, 0.0)).id();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.25, 0.0),
    ));
    let secs = 25.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    // (when, trigger, dice in play)
    let mut turns: Vec<(f64, &str, f32)> = Vec::new();
    for (start, left) in [(0.8, 6.0), (4.6, 4.0), (8.4, 2.0), (13.0, 6.0), (16.8, 3.0)] {
        turns.push((start, "dice_shake", left));
        turns.push((start + 1.0, "dice_throw", left));
        turns.push((start + 1.95, "dice_land", left));
        turns.push((start + 2.9, "dice_keep", left));
    }
    turns.push((11.8, "dice_gather", 2.0));
    turns.push((20.4, "dice_gather", 3.0));
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        for &(when, name, left) in &turns {
            if at(when) {
                app.world
                    .get_mut::<AnimationParams>(tray)
                    .unwrap()
                    .set("dice_left", left);
                app.world.write_message(AnimationTrigger {
                    entity: tray,
                    name: name.into(),
                });
            }
        }
        if at(21.5) {
            app.world.write_message(AnimationTrigger {
                entity: tray,
                name: "dice_pay".into(),
            });
            app.world.write_message(StoryEvent {
                kind: "dice_won".into(),
                actor: Some(you),
                target: None,
                item: String::new(),
                place: String::new(),
                amount: 20.0,
            });
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("dice"))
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
