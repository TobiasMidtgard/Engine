//! Pushes of air that are not explosions (sound only), in a ruined town. A force bolt of frost
//! lands 8 m away at 1 s and a stone spell 12 m off at 4 s; a wall gives way 15 m away at 7 s
//! and a whole tower 40 m off at 11 s; at 16 s a powder keg goes up 30 m away, which is an
//! explosion and still sounds like one.
//!
//! ```text
//! cargo run -p engine_audio --release --example not_bombs -- [out.wav] [--before]
//! ```
//!
//! The events are Magic's and Destruction's messages written by hand: a spell's impulse with
//! its impact cue, a collapse's impulse with its noise, a keg's blast with its energy.
//! `--before` is as it was: every one of them a bang (the spells with their own impact too).

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{NoiseEvent, SpellCue, WeatherState, WorldImpulse, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("not_bombs.wav"));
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
        blasts_by_kind: !before,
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
        w.time_of_day_h = 16.0;
        w.wind = Vec3::ZERO;
    }
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.6, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let caster = app.world.spawn(Transform::default()).id();
    let secs = 21.0;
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
        // Spells: the push of air and the impact cue together.
        for (at, look, p) in [
            (1.0, "frost", DVec3::new(-4.0, 0.0, -7.0)),
            (4.0, "stone", DVec3::new(6.0, 0.0, -10.5)),
        ] {
            if now(at) {
                app.world.write_message(WorldImpulse {
                    center: p,
                    radius: 3.2,
                    strength: 9.0,
                    energy_j: 0.0,
                    heat_c: 0.0,
                    source: Some(caster),
                });
                app.world.write_message(SpellCue::Impact {
                    at: p,
                    normal: Vec3::Y,
                    look: look.into(),
                    scale: 1.0,
                    color: [0.6, 0.8, 1.0],
                });
            }
        }
        // Collapses: Destruction's push of air for the mass that fell, and its noise.
        for (at, mass, p) in [
            (7.0, 1_700.0f32, DVec3::new(-9.0, 2.0, -12.0)),
            (11.0, 14_000.0, DVec3::new(25.0, 6.0, -31.0)),
        ] {
            if now(at) {
                let size = (mass / 500.0).cbrt().clamp(0.4, 4.0);
                app.world.write_message(NoiseEvent {
                    position: p,
                    radius: (20.0 * size).clamp(10.0, 120.0),
                    source: None,
                });
                app.world.write_message(WorldImpulse {
                    center: p,
                    radius: size * 3.0,
                    strength: (mass.sqrt() * 0.15).clamp(2.0, 25.0),
                    energy_j: 0.0,
                    heat_c: 0.0,
                    source: None,
                });
            }
        }
        if now(16.0) {
            app.world.write_message(WorldImpulse {
                center: DVec3::new(-18.0, 0.5, -24.0),
                radius: 6.0,
                strength: 40.0,
                energy_j: 250_000.0,
                heat_c: 900.0,
                source: None,
            });
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| {
                    c.name.starts_with("collapse.")
                        || c.name.starts_with("spell")
                        || c.name == "explosion"
                })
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
