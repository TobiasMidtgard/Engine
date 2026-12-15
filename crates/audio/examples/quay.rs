//! Work on the quay (sound only): a harbour quay of a morning, you standing on it. A sailor
//! beside you coils a line from 0.5 s and throws it ahead at 8 s; a second makes it fast at
//! a bollard 3 m off at 12 s; at 18 s a third fends a boat off the quay with a hook.
//!
//! ```text
//! cargo run -p engine_audio --release --example quay -- [out.wav] [--before] [--alone]
//! ```
//!
//! The moments are Animation's quay moves: the param `coil_rope` and the triggers
//! `throw_line`, `make_fast` and `fend_off`. `--before` is as it was: the harbour only.
//! `--alone` leaves the harbour's own sounds out.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let alone = args.iter().any(|a| a == "--alone");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("quay.wav"));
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
        quay: !before,
        nature: !alone,
        weather_ambience: !alone,
        town: false,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 8.5;
        w.sun_direction = Vec3::new(0.6, -0.3, 0.3).normalize();
        w.wind = Vec3::new(2.0, 0.0, 0.8);
    }
    let facing = |p: DVec3, to: DVec3| {
        let mut to = to;
        to.y = p.y;
        Transform::from_translation(p).looking_at(to, Vec3::Y)
    };
    let mut body = |p: DVec3, to: DVec3| {
        app.world
            .spawn((AnimationParams::default(), facing(p, to)))
            .id()
    };
    let coiler = body(DVec3::new(0.8, 0.0, -0.6), DVec3::new(0.8, 0.0, -6.0));
    let fastener = body(DVec3::new(-2.5, 0.0, -2.0), DVec3::new(-2.5, 0.0, -3.0));
    let fender = body(DVec3::new(3.0, 0.0, -3.5), DVec3::new(3.0, 0.0, -6.0));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.2, -5.0), Vec3::Y),
    ));
    let moments: [(f64, Entity, &str); 3] = [
        (8.0, coiler, "throw_line"),
        (12.0, fastener, "make_fast"),
        (18.0, fender, "fend_off"),
    ];
    let secs = 22.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        let coil = if (0.5..8.0).contains(&t) { 1.0 } else { 0.0 };
        app.world
            .get_mut::<AnimationParams>(coiler)
            .unwrap()
            .set("coil_rope", coil);
        for (when, who, name) in moments {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("quay"))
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
