//! Greetings (sound only): a town square of a morning, you 3 m off. Two men meet and shake
//! hands at 1 s; at 5.5 s two women who have not seen each other in a while embrace.
//!
//! ```text
//! cargo run -p engine_audio --release --example greet -- [out.wav] [--before]
//! ```
//!
//! Both are Animation's `shake_hands` and `embrace`, fired on both people in the same frame.
//! `--before` is as it was: neither was heard.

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
        .unwrap_or_else(|| PathBuf::from("greet.wav"));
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
        talk: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.2, -3.0), Vec3::Y),
    ));
    let at = |app: &mut App, x: f64, z: f64| {
        app.world
            .spawn(Transform::from_translation(DVec3::new(x, 0.0, z)))
            .id()
    };
    let men = [at(&mut app, 0.5, -2.6), at(&mut app, 0.5, -3.55)];
    let women = [at(&mut app, -1.6, -3.0), at(&mut app, -1.6, -3.36)];
    let secs = 10.5;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 9.0;
        let now = |s: f64| (t - s).abs() < 0.5 / fps;
        for (s, pair, name) in [(1.0, men, "shake_hands"), (5.5, women, "embrace")] {
            if now(s) {
                for e in pair {
                    app.world.write_message(AnimationTrigger {
                        entity: e,
                        name: name.into(),
                    });
                }
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("greet"))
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
