//! Market stalls' sales (sound only): you strolling down a row of market stalls of a morning,
//! a sale made at each as you pass: bread on the left at 4 m along, eggs on the right at 8 m,
//! a twist of nails at 12 m, a jug of ale at 16 m, a bundle of firewood at 20 m, fish at 24 m
//! and herbs at 28 m, one every three seconds or so.
//!
//! ```text
//! cargo run -p engine_audio --release --example market_stalls -- [out.wav] [--before]
//! ```
//!
//! The moments are what NPC AI's market sends for a sale: the story event `bought` (the buyer
//! the actor, the stallholder the target, the ware the item, the pennies the amount) and the
//! triggers `pay` on the buyer and `hand_over` on the stallholder. `--before` is as it was:
//! the pennies only.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{StoryEvent, WeatherState, WorldPlugin};

/// (ware, pennies, where along the row, which side)
const STALLS: [(&str, f64, f64, f64); 7] = [
    ("bread", 1.0, -4.0, -1.0),
    ("eggs", 2.0, -8.0, 1.0),
    ("nails", 3.0, -12.0, -1.0),
    ("ale", 2.0, -16.0, 1.0),
    ("firewood", 1.0, -20.0, -1.0),
    ("fish", 3.0, -24.0, 1.0),
    ("herbs", 1.0, -28.0, -1.0),
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("market_stalls.wav"));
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
        shops: !before,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 9.5;
        w.sun_direction = Vec3::new(0.5, 0.55, 0.3).normalize();
        w.wind = Vec3::new(0.2, 0.0, 0.1);
    }
    // Each stall: the holder behind its trestle, the buyer before it, facing each other.
    let mut stalls = Vec::new();
    for (ware, pennies, z, side) in STALLS {
        let holder_at = DVec3::new(2.6 * side, 0.0, z);
        let buyer_at = DVec3::new(1.5 * side, 0.0, z);
        let holder = app
            .world
            .spawn((
                AnimationParams::default(),
                Transform::from_translation(holder_at).looking_at(buyer_at, Vec3::Y),
            ))
            .id();
        let buyer = app
            .world
            .spawn((
                AnimationParams::default(),
                Transform::from_translation(buyer_at).looking_at(holder_at, Vec3::Y),
            ))
            .id();
        stalls.push((holder, buyer, ware, pennies));
    }
    let walk_from = DVec3::new(0.0, 1.7, 2.0);
    let listener = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_translation(walk_from).looking_at(DVec3::new(0.0, 1.7, -40.0), Vec3::Y),
        ))
        .id();
    let speed = 1.1;
    let secs = 30.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        for (k, &(holder, buyer, ware, pennies)) in stalls.iter().enumerate() {
            // A sale as you come level with it, a little before.
            if at(3.5 + k as f64 * 3.6) {
                app.world.write_message(StoryEvent {
                    kind: "bought".into(),
                    actor: Some(buyer),
                    target: Some(holder),
                    item: ware.into(),
                    place: "market".into(),
                    amount: pennies,
                });
                for (who, name) in [(buyer, "pay"), (holder, "hand_over")] {
                    app.world.write_message(AnimationTrigger {
                        entity: who,
                        name: name.into(),
                    });
                }
            }
        }
        app.world
            .get_mut::<Transform>(listener)
            .unwrap()
            .translation = walk_from - DVec3::Z * t * speed;
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("market") || c.name.starts_with("shop"))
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
