//! The badly hurt (sound only): a lane of an afternoon, you 3 m off. A man hurt in a fight
//! sinks down against the wall by you at 1 s (NPC AI's `slumped`) and sits there breathing
//! hard; at 11 s he gets up alone. At 14 s a woman a little further off, a bolt in her side,
//! sits down against the wall to breathe her last (the RPG's played death, `dying`).
//!
//! ```text
//! cargo run -p engine_audio --release --example wounded -- [out.wav] [--before]
//! ```
//!
//! `--before` is as it was: the sinking, the breathing, the last breath and the getting up
//! were all silent.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{Appearance, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("wounded.wav"));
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
        rescue: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.0, -3.0), Vec3::Y),
    ));
    let person = |app: &mut App, p: DVec3, sex: f32| {
        app.world
            .spawn((
                Appearance {
                    sex,
                    ..Default::default()
                },
                AnimationParams::default(),
                Transform::from_translation(p),
            ))
            .id()
    };
    let him = person(&mut app, DVec3::new(0.8, 0.0, -3.0), 1.0);
    let her = person(&mut app, DVec3::new(-3.0, 0.0, -5.0), 0.0);
    let secs = 25.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        {
            let mut w = app.world.resource_mut::<WeatherState>();
            w.time_of_day_h = 15.0;
            w.wind = Vec3::new(0.4, 0.0, 0.1);
        }
        let on = |from: f64, to: f64| if t >= from && t < to { 1.0 } else { 0.0 };
        app.world
            .get_mut::<AnimationParams>(him)
            .unwrap()
            .set("slumped", on(1.0, 11.0));
        app.world
            .get_mut::<AnimationParams>(her)
            .unwrap()
            .set("dying", on(14.0, 99.0));
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("wounded"))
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
