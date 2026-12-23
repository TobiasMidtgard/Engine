//! Takedowns from above, in bed, and gone wrong (sound only): a night in a village, you in a
//! cottage doorway. At 1 s a sleeper 2 m in is smothered in their bed, at 6.5 s another 3 m in
//! is stabbed asleep; outside, at 11 s a guard 5 m off has someone drop onto them off a roof,
//! at 15 s another 7 m off is dropped on with a dagger; at 19.5 s a guard 4 m off breaks a
//! choke with an elbow to the belly and ducks out, and at 24 s one twists a knife away until
//! it falls.
//!
//! ```text
//! cargo run -p engine_audio --release --example takedown_more -- [out.wav] [--before]
//! ```
//!
//! The moments are the animation triggers the pairs send: `takedown_smother` / `smothered`,
//! `takedown_sleeper_lethal` / `stabbed_asleep`, `takedown_drop` / `dropped_on`,
//! `takedown_drop_lethal` / `stabbed_from_above`, `takedown_choke_broken` / `broke_choke`,
//! `takedown_knife_twisted` / `twisted_knife_away`. `--before` is as it was: only the
//! attacker's dagger drawn and sheathed is heard, and nothing else.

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
        .unwrap_or_else(|| PathBuf::from("takedown_more.wav"));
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
        takedowns: true,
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
    // (victim x, z, facing x, attacker offset): sleepers with the attacker at the bedside,
    // the rest with it behind.
    let spots = [
        (1.2, -2.0, 1.0, DVec3::new(0.0, 0.0, 0.62)),
        (-1.5, -3.0, -1.0, DVec3::new(0.0, 0.0, 0.62)),
        (3.0, -4.0, 1.0, DVec3::new(-0.3, 0.0, 0.0)),
        (-4.0, -5.6, -1.0, DVec3::new(0.3, 0.0, 0.0)),
        (2.0, -3.5, 1.0, DVec3::new(-0.45, 0.0, 0.0)),
        (-2.2, -3.4, -1.0, DVec3::new(0.45, 0.0, 0.0)),
    ];
    let pairs: Vec<(Entity, Entity)> = spots
        .iter()
        .map(|&(x, z, fx, off)| {
            let at = DVec3::new(x, 0.0, z);
            let ahead = DVec3::new(fx, 0.0, 0.0);
            let victim = app
                .world
                .spawn(Transform::from_translation(at).looking_at(at + ahead, Vec3::Y))
                .id();
            let attacker = app
                .world
                .spawn(Transform::from_translation(at + off).looking_at(at + ahead, Vec3::Y))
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
        (1.0, "takedown_smother", "smothered"),
        (6.5, "takedown_sleeper_lethal", "stabbed_asleep"),
        (11.0, "takedown_drop", "dropped_on"),
        (15.0, "takedown_drop_lethal", "stabbed_from_above"),
        (19.5, "takedown_choke_broken", "broke_choke"),
        (24.0, "takedown_knife_twisted", "twisted_knife_away"),
    ];
    let secs = 28.5;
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
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("takedown"))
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
