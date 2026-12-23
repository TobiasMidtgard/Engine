//! Hide and seek (sound only): on the green, a girl 4 m from you stands at the base with her
//! hands over her eyes and counts from 1 s to 13 s while the others hide, giggling.
//!
//! ```text
//! cargo run -p engine_audio --release --example counting -- [out.wav] [--before]
//! ```
//!
//! `--before` is before this round: the game's giggles, but not her counting.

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
        .unwrap_or_else(|| PathBuf::from("counting.wav"));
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
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(-1.0, 1.0, -4.0), Vec3::Y),
    ));
    let her = app
        .world
        .spawn((
            Appearance {
                sex: 0.0,
                age: 9.0,
                ..Default::default()
            },
            AnimationParams::default(),
            Transform::from_xyz(-1.0, 0.0, -4.0),
        ))
        .id();
    let secs = 15.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        let dt = 1.0 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 15.0;
        if (0.5..0.5 + dt).contains(&t) {
            app.world.write_message(StoryEvent {
                kind: "play".into(),
                target: Some(her),
                item: "hide_and_seek".into(),
                amount: 4.0,
                ..Default::default()
            });
        }
        if !before {
            let c = if (1.0..13.0).contains(&t) { 1.0 } else { 0.0 };
            let mut p = app.world.get_mut::<AnimationParams>(her).unwrap();
            if p.get("count") != c {
                p.set("count", c);
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("play"))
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
