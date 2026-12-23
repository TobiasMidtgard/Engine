//! A town's firework show (sound only): Brightsund's strategy camera over an island town at
//! dusk, 260 m from the square and 140 m up. At 1 s the Town Hall's Fireworks item starts the
//! show (an entity named `fireworks` on the square, as `games/archipelago/src/effects.rs`
//! spawns it); 30 s in it is taken away early and the last stars die out.
//!
//! ```text
//! cargo run -p engine_audio --release --example fireworks -- [out.wav] [--before]
//! ```
//!
//! `--before` is as it was: the show was silent.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("fireworks.wav"));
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
        happenings: !before,
        bells: false,
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 140.0, 220.0))
            .looking_at(DVec3::new(0.0, 0.0, 0.0), Vec3::Y),
    ));
    let secs = 34.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut show = None;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 20.5;
        if (t - 1.0).abs() < 0.5 / fps {
            show = Some(
                app.world
                    .spawn((
                        Name::new("fireworks"),
                        Transform::from_translation(DVec3::new(0.0, 4.0, 0.0)),
                    ))
                    .id(),
            );
        }
        if (t - 31.0).abs() < 0.5 / fps
            && let Some(e) = show.take()
        {
            app.world.despawn(e);
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("fireworks"))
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
