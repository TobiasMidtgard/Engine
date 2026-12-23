//! Round a campfire at night (sound only): a campfire 1.5 m in front of you on a heath, two
//! travellers come to it. She sits down on the ground (1 s), he sits down across from her
//! (4.5 s), she pokes the fire (8.5 s), he holds his hands out to it (14 s), she pokes it
//! again (19 s), and he gets up (25 s).
//!
//! ```text
//! cargo run -p engine_audio --release --example campfire -- [out.wav] [--before]
//! ```
//!
//! `--before` is before this round: only the fire is heard.

use std::path::PathBuf;

use engine_audio::hearths::Hearth;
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
        .unwrap_or_else(|| PathBuf::from("campfire.wav"));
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
        Transform::from_translation(DVec3::new(0.0, 1.0, 0.0))
            .looking_at(DVec3::new(0.0, 0.3, -1.5), Vec3::Y),
    ));
    app.world.spawn((
        Hearth {
            size_m2: 0.3,
            chimney: false,
            lit: true,
        },
        Transform::from_xyz(0.0, 0.1, -1.5),
    ));
    let person = |app: &mut App, x: f64, z: f64, sex: f32| {
        app.world
            .spawn((
                Appearance {
                    sex,
                    ..Default::default()
                },
                AnimationParams::default(),
                Transform::from_xyz(x, 0.0, z),
            ))
            .id()
    };
    let her = person(&mut app, -1.0, -1.0, 0.0);
    let him = person(&mut app, 1.0, -2.2, 1.0);
    let triggers: [(f64, Entity, &str); 3] = [
        (8.5, her, "poke_fire"),
        (14.0, him, "warm_hands_seated"),
        (19.0, her, "poke_fire"),
    ];
    let secs = 28.5;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        let dt = 1.0 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 22.0;
        if !before {
            for (at, who, name) in triggers {
                if (at..at + dt).contains(&t) {
                    app.world.write_message(AnimationTrigger {
                        entity: who,
                        name: name.into(),
                    });
                }
            }
            let sat = |from: f64, to: f64| if (from..to).contains(&t) { 1.0 } else { 0.0 };
            let v = sat(1.0, 99.0);
            app.world
                .get_mut::<AnimationParams>(her)
                .unwrap()
                .set("sit_ground", v);
            let v = sat(4.5, 25.0);
            app.world
                .get_mut::<AnimationParams>(him)
                .unwrap()
                .set("sit_ground", v);
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("camp"))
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
