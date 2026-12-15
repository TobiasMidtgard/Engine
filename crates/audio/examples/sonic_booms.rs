//! Sonic booms (sound only), you on a beach of a clear morning. A 70 m booster flying home
//! at Mach 2.5 some 13 km up passed overhead 40 s ago; at about 3.5 s its cone, trailing 30 km
//! behind it, sweeps over you: a distant double crack a third of a second apart and the rumble
//! after. At about 15.5 s a 19 m jet crossing at Mach 1.3 only 1500 m up gives a much harder,
//! shorter "boom-boom".
//!
//! ```text
//! cargo run -p engine_audio --release --example sonic_booms -- [out.wav] [--before]
//! ```
//!
//! The bodies are plain `Velocity` and `Collider` bodies moved by hand (no engines heard, so
//! the booms stand alone). `--before` is as it was: silence.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::physics::{Collider, ColliderShape, Velocity};
use engine_world::{WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("sonic_booms.wav"));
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
        sonic_booms: !before,
        bells: false,
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 7.5;
        w.wind = Vec3::new(2.0, 0.0, 0.0);
    }
    let body = |app: &mut App, at: DVec3, v: Vec3, shape: ColliderShape| {
        app.world
            .spawn((
                Transform::from_translation(at),
                Velocity {
                    linear: v,
                    angular: Vec3::ZERO,
                },
                Collider {
                    shape,
                    ..Default::default()
                },
            ))
            .id()
    };
    // The booster: some 30 km past overhead, heading west at 13 km: its cone trails that far.
    let booster_v = Vec3::new(-740.0, -20.0, 0.0);
    let booster = body(
        &mut app,
        DVec3::new(-30_000.0, 13_000.0, -2_000.0),
        booster_v,
        ColliderShape::Cylinder {
            radius: 4.5,
            half_height: 35.0,
        },
    );
    // The jet: low and fast from the west, behind the booster's boom.
    let jet_v = Vec3::new(440.0, 0.0, 0.0);
    let jet = body(
        &mut app,
        DVec3::new(-5_500.0, 1_500.0, 600.0),
        jet_v,
        ColliderShape::Cuboid {
            half_extents: Vec3::new(9.5, 2.5, 5.0),
        },
    );
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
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
        for (e, v) in [(booster, booster_v), (jet, jet_v)] {
            if let Some(mut tr) = app.world.get_mut::<Transform>(e) {
                tr.translation += v.as_dvec3() / fps;
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name == "sonic_boom")
                .map(|c| (t, format!("{} ({:.2})", c.name, c.loudness))),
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
