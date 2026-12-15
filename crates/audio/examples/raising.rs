//! Raising a house frame (sound only): a building plot of a fair morning, you 12 m off. The
//! first bent lies flat on the sills; from 1 s the master calls a heave every 2.4 s, four with
//! pikes thrusting from below, and after nine heaves it drops upright on the sills at 23 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example raising -- [out.wav] [--before]
//! ```
//!
//! The moments are NPC AI's story words `heave` and `raised` (the master the actor) and the
//! pushers' `fend_off` triggers. `--before` is as it was: the pikes only.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationTrigger;
use engine_world::{StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("raising.wav"));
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
        raising: !before,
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
    app.world.resource_mut::<WeatherState>().time_of_day_h = 9.5;
    let master = app
        .world
        .spawn(Transform::from_translation(DVec3::new(-3.0, 0.0, -11.0)))
        .id();
    let pushers: Vec<Entity> = (0..4)
        .map(|k| {
            let at = DVec3::new(-1.5 + k as f64 * 1.0, 0.0, -10.0);
            app.world
                .spawn(Transform::from_translation(at).looking_at(at - DVec3::Z, Vec3::Y))
                .id()
        })
        .collect();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let secs = 26.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    let tell = |app: &mut App, kind: &str| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(master),
            place: "town.home.miller".into(),
            amount: 0.0,
            ..Default::default()
        });
    };
    for i in 0..frames {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        for k in 0..9 {
            if at(1.0 + 2.4 * k as f64) {
                tell(&mut app, "heave");
                for &p in &pushers {
                    app.world.write_message(AnimationTrigger {
                        entity: p,
                        name: "fend_off".into(),
                    });
                }
            }
        }
        if at(23.0) {
            tell(&mut app, "raised");
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("raising"))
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
