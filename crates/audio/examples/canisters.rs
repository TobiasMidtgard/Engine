//! Smoke canisters in a fight (sound only): you lie behind a wall 15 m from a downed squad
//! mate. At 1 s their medic's canister lands between you and them and burns, and at 6.5 s a
//! second one lands 6 m to the left. Each gives off its gas the way the NPC module's canister
//! does into a smoke module (`engine_npc::smoke`: 3 s of `SmokeEmission`s, 0.08 kg/s).
//!
//! ```text
//! cargo run -p engine_audio --release --example canisters -- [out.wav] [--before]
//! ```
//!
//! `--before` is as it was: the canisters were silent.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{SmokeEmission, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("canisters.wav"));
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
        combat: !before,
        bells: false,
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 0.4, 0.0))
            .looking_at(DVec3::new(0.0, 0.4, -15.0), Vec3::Y),
    ));
    let cans = [
        (1.0, DVec3::new(1.0, 0.2, -8.0)),
        (6.5, DVec3::new(-6.0, 0.2, -10.0)),
    ];
    let secs = 11.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        for &(from, at) in &cans {
            if (from..from + 3.0).contains(&t) {
                app.world.write_message(SmokeEmission {
                    position: at,
                    velocity: Vec3::Y * 0.6,
                    radius: 0.6,
                    mass_kg: 0.08 / fps as f32,
                    temperature_c: 60.0,
                    darkness: 0.25,
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("smoke"))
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
