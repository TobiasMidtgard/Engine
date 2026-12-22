//! Power you can see (sound only), on an open field by day. A level-30 swordsman's missed swing
//! pushes the grass flat 3 m off at 1 s, a stronger one with a greatsword at 3 s; an Awakened
//! blow cracks the ground 6 m away at 5.5 s and a harder one 9 m away at 9.5 s; an Ascendant
//! craters the land 12 m away at 14 s, and another 30 m off at 20 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example power_blows -- [out.wav] [--before]
//! ```
//!
//! The blows are the game's messages written by hand: the `WorldImpulse`, the `power_seen`
//! story and a Felt swing's `NoiseEvent`. `--before` is as it was: the same impulses with
//! nothing to tell them from a blast, so the strong blows are heard as explosions and the
//! Felt swings as nothing (or, the heaviest, a bang).

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{NoiseEvent, StoryEvent, WeatherState, WorldImpulse, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("power_blows.wav"));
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
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 14.0;
        w.wind = Vec3::ZERO;
    }
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.6, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let striker = |app: &mut App| app.world.spawn(Transform::default()).id();
    // (at s, tier, where, reach m, air m/s, energy J)
    let blows = [
        (1.0, "felt", DVec3::new(-2.0, 0.0, -2.2), 1.6, 2.4, 0.0),
        (3.0, "felt", DVec3::new(2.5, 0.0, -3.0), 3.4, 6.2, 0.0),
        (
            5.5,
            "awakened",
            DVec3::new(-3.5, 0.0, -5.0),
            4.5,
            8.5,
            110e3,
        ),
        (
            9.5,
            "awakened",
            DVec3::new(5.0, 0.0, -7.5),
            7.5,
            15.0,
            330e3,
        ),
        (
            14.0,
            "ascendant",
            DVec3::new(-4.0, 0.0, -11.0),
            9.5,
            22.0,
            1.0e6,
        ),
        (
            20.0,
            "ascendant",
            DVec3::new(18.0, 0.0, -24.0),
            12.0,
            28.0,
            1.4e6,
        ),
    ];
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
        let now = |at: f64| t <= at && at < t + 1.0 / fps;
        for (at, tier, p, reach, air, energy) in blows {
            if !now(at) {
                continue;
            }
            let who = striker(&mut app);
            app.world.write_message(WorldImpulse {
                center: p + DVec3::Y * 0.3,
                radius: reach,
                strength: air,
                energy_j: energy,
                heat_c: 0.0,
                source: Some(who),
            });
            if before {
                continue;
            }
            if tier == "felt" {
                app.world.write_message(NoiseEvent {
                    position: p,
                    radius: reach / 1.25 * 2.0,
                    source: Some(who),
                });
            } else {
                app.world.write_message(StoryEvent {
                    kind: "power_seen".into(),
                    actor: Some(who),
                    item: tier.into(),
                    amount: f64::from(energy),
                    ..Default::default()
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("power.") || c.name == "explosion")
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
