//! Horses standing in a stable (sound only): Halfbell's stable on a still afternoon, you just
//! inside the door, two horses in their stalls 3 m and 6 m off and a third tied up outside
//! 9 m away; at 30 s it gets late and they doze.
//!
//! ```text
//! cargo run -p engine_audio --release --example stable -- [out.wav] [--before]
//! ```
//!
//! The horses are Animation's (`BodyRequest` horse, cob, fjord), standing: not ridden, not
//! grazing, going nowhere. `--before` is as it was: they stood in silence.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, BodyRequest};
use engine_world::{WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("stable.wav"));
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
        animals: !before,
        bells: false,
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        weather_ambience: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.resource_mut::<WeatherState>().time_of_day_h = 15.0;
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -3.0), Vec3::Y),
    ));
    for (kind, x, z, seed) in [
        ("horse", -1.5, -2.6, 1),
        ("cob", 2.0, -5.7, 2),
        ("fjord", -6.0, 6.5, 3),
    ] {
        app.world.spawn((
            Transform::from_translation(DVec3::new(x, 0.0, z)),
            BodyRequest::new(kind).with_seed(seed),
            AnimationParams::default(),
        ));
    }
    let secs = 55.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        if (t - 30.0).abs() < 0.5 / fps {
            app.world.resource_mut::<WeatherState>().time_of_day_h = 23.0;
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("stalled"))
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
