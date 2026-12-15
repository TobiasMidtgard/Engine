//! Caught in a shower, and jostled in a press (sound only). You stand in under a doorway in a
//! steady shower; three passers-by run in under the next doors along and shake off the rain
//! (2 s, 4.5 s, 7.5 s). Then the shower stops and the street fills: three people in the press
//! beside you are jostled and stumble (14 s, 17.5 s, 20.5 s).
//!
//! ```text
//! cargo run -p engine_audio --release --example shower -- [out.wav] [--before]
//! ```
//!
//! The moments are the NPC AI's `shake_off` and `stumble` animation triggers; `--before`
//! leaves them unheard, as until now.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{PrecipitationKind, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("shower.wav"));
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
        chores: !before,
        bells: false,
        woods: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 11.0;
        w.sun_direction = Vec3::new(0.3, 0.7, 0.2).normalize();
        w.wind = Vec3::new(0.6, 0.0, 0.2);
        w.precipitation_kind = PrecipitationKind::Rain;
        w.precipitation_mm_h = 6.0;
        w.temperature_c = 12.0;
    }
    // (where, when, trigger).
    let moments: [(DVec3, f64, &str); 6] = [
        (DVec3::new(2.5, 0.0, -0.5), 2.0, "shake_off"),
        (DVec3::new(-3.0, 0.0, -0.4), 4.5, "shake_off"),
        (DVec3::new(6.0, 0.0, -0.6), 7.5, "shake_off"),
        (DVec3::new(1.5, 0.0, 2.0), 14.0, "stumble"),
        (DVec3::new(-2.0, 0.0, 3.0), 17.5, "stumble"),
        (DVec3::new(3.5, 0.0, 4.0), 20.5, "stumble"),
    ];
    let people: Vec<Entity> = moments
        .iter()
        .map(|(at, ..)| {
            app.world
                .spawn((AnimationParams::default(), Transform::from_translation(*at)))
                .id()
        })
        .collect();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let secs = 24.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        if (t - 11.0).abs() < 0.5 / fps {
            // The shower passes.
            app.world.resource_mut::<WeatherState>().precipitation_mm_h = 0.0;
        }
        for (k, (_, when, name)) in moments.iter().enumerate() {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(AnimationTrigger {
                    entity: people[k],
                    name: (*name).into(),
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("chores"))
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
