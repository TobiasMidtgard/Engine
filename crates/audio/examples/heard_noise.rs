//! Heard, and gone to look (sound only): a quiet hall at night, you crouched behind a pillar.
//! At 1 s a servant 7 m off hears your step (the RPG's story event `heard_noise`); they walk
//! towards you, stand looking, and at 9 s give up and turn back (`looked_about`). At 11 s you
//! put a foot wrong again and they hear it a second time; a third creak at 12 s, too soon
//! after, is not heard again.
//!
//! ```text
//! cargo run -p engine_audio --release --example heard_noise -- [out.wav] [--before]
//! ```
//!
//! `--before` is as it was: the servant hears and looks in silence.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("heard_noise.wav"));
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
        stealthy: true,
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
        Transform::from_translation(DVec3::new(0.0, 1.0, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -3.0), Vec3::Y),
    ));
    let servant = app
        .world
        .spawn((
            Transform::from_translation(DVec3::new(2.0, 0.0, -7.0)),
            AnimationParams::default(),
        ))
        .id();
    let story = |app: &mut App, kind: &str, item: &str| {
        if before {
            return;
        }
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(servant),
            item: item.into(),
            ..Default::default()
        });
    };
    let secs = 14.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 1.5;
        let at = |s: f64| (t - s).abs() < 0.5 / fps;
        if at(1.0) {
            story(&mut app, "heard_noise", "footstep");
        }
        if at(9.0) {
            story(&mut app, "looked_about", "footstep");
        }
        if at(11.0) || at(12.0) {
            story(&mut app, "heard_noise", "creak");
        }
        // Walking over to look (2..5 s), and back after (9.6..12 s).
        let step = if (2.0..5.0).contains(&t) {
            0.9
        } else if (9.6..12.0).contains(&t) {
            -0.9
        } else {
            0.0
        };
        app.world
            .get_mut::<Transform>(servant)
            .unwrap()
            .translation
            .z += step / fps;
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("wary"))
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
