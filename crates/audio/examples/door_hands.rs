//! At a door (sound only): a town street of a morning, you 4 m off. A woman comes to a shut
//! door; at 1 s she knocks three times and leans in to listen; nobody comes, so at 4.5 s she
//! takes her key from her belt and unlocks it; at 8 s she pushes it open (the door's own
//! sound, `doors.rs`, as before) and goes in.
//!
//! ```text
//! cargo run -p engine_audio --release --example door_hands -- [out.wav] [--before]
//! ```
//!
//! The knock and the unlock are Animation's `knock_door` and `unlock_door` triggers.
//! `--before` is as it was: only the door swinging was heard.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationTrigger;
use engine_world::{Portal, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("door_hands.wav"));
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
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(3.0, 1.7, 2.5))
            .looking_at(DVec3::new(0.0, 1.4, -0.4), Vec3::Y),
    ));
    // She stands facing -Z, the door's face 0.36 m ahead.
    let her = app
        .world
        .spawn(Transform::from_translation(DVec3::new(0.0, 0.0, 0.0)))
        .id();
    let door = app
        .world
        .spawn((
            Portal::default(),
            Transform::from_translation(DVec3::new(0.0, 1.05, -0.36)),
        ))
        .id();
    let secs = 11.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 8.0;
        let at = |s: f64| (t - s).abs() < 0.5 / fps;
        for (s, name) in [
            (1.0, "knock_door"),
            (4.5, "unlock_door"),
            (8.0, "open_door"),
        ] {
            if at(s) && !(before && name != "open_door") {
                app.world.write_message(AnimationTrigger {
                    entity: her,
                    name: name.into(),
                });
            }
        }
        // The door swings open from 8.8 s (the push) over a second and a half.
        let open = ((t - 8.8) / 1.5).clamp(0.0, 1.0) as f32;
        app.world.get_mut::<Portal>(door).unwrap().open = open;
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("door"))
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
