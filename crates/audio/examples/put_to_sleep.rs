//! Put to sleep (sound only): a gatehouse yard at night, you by the wall. At 1 s sleeping
//! smoke takes three guards where they stand, 3, 5 and 7 m off; from 3.5 s they sleep on the
//! ground, each in their own way. At 13 s the nearest is struck and jerks awake; at 21 s the
//! second wakes as it wears off; the third sleeps on.
//!
//! ```text
//! cargo run -p engine_audio --release --example put_to_sleep -- [out.wav] [--before]
//! ```
//!
//! The moments are `engine_world::MindEffect` (`MindKind::Sleep`, for its seconds) and a
//! `DamageEvent` on a sleeper. `--before` is as it was: the spell taking hold only.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{DamageEvent, DamageKind, MindEffect, MindKind, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("put_to_sleep.wav"));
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
        sleepers: !before,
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
    let guards: Vec<Entity> = [(1.5, -2.6), (-2.0, -4.6), (3.0, -6.4)]
        .iter()
        .map(|&(x, z)| {
            app.world
                .spawn(Transform::from_translation(DVec3::new(x, 0.0, z)))
                .id()
        })
        .collect();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let secs = 28.0;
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
        if at(1.0) {
            for (g, secs) in guards.iter().zip([40.0, 20.0, 40.0]) {
                app.world.write_message(MindEffect {
                    target: *g,
                    kind: MindKind::Sleep,
                    secs,
                    source: None,
                });
            }
        }
        if at(13.0) {
            app.world.write_message(DamageEvent {
                target: guards[0],
                amount: 4.0,
                kind: DamageKind::Blunt,
                point: DVec3::new(1.5, 0.3, -2.6),
                impulse: Vec3::ZERO,
                source: None,
            });
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("sleep") || c.name.starts_with("aftermath"))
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
