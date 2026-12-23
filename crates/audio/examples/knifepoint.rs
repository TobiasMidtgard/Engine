//! Your purse or your life (sound only): a lane at night, you face to face with a carter, a
//! knife out. At 1 s he is cowed and drops to his knees with his hands up, breathing fast; at
//! 7 s you take his purse (14 chits) and he fumbles it off his belt and into your hand.
//!
//! ```text
//! cargo run -p engine_audio --release --example knifepoint -- [out.wav] [--before]
//! ```
//!
//! `--before` is before this round: none of it was heard (and the purse taken was heard as
//! you coming round robbed yourself).

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{Appearance, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("knifepoint.wav"));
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
    let you = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
                .looking_at(DVec3::new(0.0, 1.0, -1.2), Vec3::Y),
        ))
        .id();
    let him = app
        .world
        .spawn((
            Appearance {
                sex: 1.0,
                age: 45.0,
                ..Default::default()
            },
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -1.2),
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
        let dt = 1.0 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 22.5;
        if !before {
            for (at, kind, item, amount) in [
                (1.0, "threatened", "cowed", 0.0),
                (7.0, "robbed", "purse", 14.0),
            ] {
                if (at..at + dt).contains(&t) {
                    app.world.write_message(StoryEvent {
                        kind: kind.into(),
                        actor: Some(you),
                        target: Some(him),
                        item: item.into(),
                        amount,
                        ..Default::default()
                    });
                }
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("knifepoint") || c.name.starts_with("daze"))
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
