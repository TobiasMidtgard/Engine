//! A meal in an inn's yard (sound only): at a table 1.5 m from you a man eats his stew
//! (1 s), the woman across from him drinks (3.5 s), they raise their tankards to each other
//! (8 s), and he goes back to his stew (14 s).
//!
//! ```text
//! cargo run -p engine_audio --release --example dining -- [out.wav] [--before]
//! ```
//!
//! `--before` is before this round: the meal clips play in silence.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{Appearance, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("dining.wav"));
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
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.2, 0.0))
            .looking_at(DVec3::new(0.0, 0.8, -1.5), Vec3::Y),
    ));
    let seated = |app: &mut App, x: f64, z: f64, sex: f32| {
        let mut p = AnimationParams::default();
        p.set("sit", 1.0);
        p.set("at_table", 1.0);
        app.world
            .spawn((
                Appearance {
                    sex,
                    ..Default::default()
                },
                p,
                Transform::from_xyz(x, 0.0, z),
            ))
            .id()
    };
    let him = seated(&mut app, -0.3, -1.3, 1.0);
    let her = seated(&mut app, -0.3, -2.3, 0.0);
    let script: [(f64, Entity, &str); 5] = [
        (1.0, him, "eat"),
        (3.5, her, "drink_seated"),
        (8.0, him, "toast_seated"),
        (8.0, her, "toast_seated"),
        (14.0, him, "eat"),
    ];
    let secs = 20.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        let dt = 1.0 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 13.0;
        if !before {
            for (at, who, name) in script {
                if (at..at + dt).contains(&t) {
                    app.world.write_message(AnimationTrigger {
                        entity: who,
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
                .filter(|c| c.name.starts_with("dining"))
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
