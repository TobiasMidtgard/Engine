//! Brightsund's sky carrier passing over (sound only): you stand on a hill as the 220 m
//! airship comes over at 260 m, 18 m/s, with her two escort biplanes circling her 170 m out
//! at 42 m/s, as `games/archipelago/src/flagships.rs` flies them.
//!
//! ```text
//! cargo run -p engine_audio --release --example sky_carrier -- [out.wav] [--before]
//! ```
//!
//! The carrier carries `engine_audio::Traffic` as the game puts it on her; the escorts are
//! spawned by name only ("Escort fighter"). `--before` is as it was: the escorts went
//! unheard, and only the carrier's drone was there.

use std::f64::consts::TAU;
use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings, Traffic};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;

/// Brightsund's escort ring (flagships.rs WING_R, WING_UP, WING_SPEED).
const WING_R: f64 = 170.0;
const WING_UP: f64 = 28.0;
const WING_SPEED: f64 = 42.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("sky_carrier.wav"));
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
        weather_ambience: false,
        water: false,
        nature: false,
        woods: false,
        moorings: false,
        frogs: false,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let secs = 50.0;
    let carrier_at = |t: f64| DVec3::new(-450.0 + 18.0 * t, 260.0, 60.0);
    let carrier = app
        .world
        .spawn((
            Traffic::Airship { length_m: 220.0 },
            Transform::from_translation(carrier_at(0.0)),
        ))
        .id();
    let wing_at = |t: f64, k: usize| {
        let a = k as f64 * TAU / 2.0 + t * WING_SPEED / WING_R;
        carrier_at(t)
            + DVec3::new(
                a.cos() * WING_R,
                WING_UP + (a * 2.0).sin() * 12.0,
                a.sin() * WING_R,
            )
    };
    let wings: Vec<Entity> = (0..2)
        .map(|k| {
            let t = Transform::from_translation(wing_at(0.0, k));
            if before {
                app.world.spawn(t).id()
            } else {
                app.world.spawn((Name::new("Escort fighter"), t)).id()
            }
        })
        .collect();
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        app.world.get_mut::<Transform>(carrier).unwrap().translation = carrier_at(t);
        for (k, w) in wings.iter().enumerate() {
            app.world.get_mut::<Transform>(*w).unwrap().translation = wing_at(t, k);
        }
        app.update();
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    println!(
        "wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
