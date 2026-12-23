//! Open wounds (sound only): after a fight, you standing over a man 1.5 m off with a deep cut
//! in his thigh, bleeding hard at first and clotting over half a minute; at 12 s the fight
//! comes back and a second man, 3 m off, has his shin cut off, the stump spurting.
//!
//! ```text
//! cargo run -p engine_audio --release --example bleeding -- [out.wav] [--before]
//! ```
//!
//! The bleeding is the combat module's `BodyInjuries` (clotting as `bleed.rs` does, here by
//! hand). `--before` is as it was: the wounds bled in silence.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::combat::{BodyInjuries, BodyZone};
use engine_world::{WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("bleeding.wav"));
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
        nature: false,
        combat: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 0.0, -1.5), Vec3::Y),
    ));
    let body = |app: &mut App, x: f64, z: f64| {
        app.world
            .spawn((
                BodyInjuries::default(),
                Transform::from_translation(DVec3::new(x, 0.0, z)),
            ))
            .id()
    };
    let cut = body(&mut app, 0.3, -1.5);
    let stump = body(&mut app, -2.0, -2.2);
    let secs = 24.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 17.0;
        {
            let mut inj = app.world.get_mut::<BodyInjuries>(cut).unwrap();
            let z = inj.get_mut(BodyZone::ThighL);
            if i == 30 {
                z.wound = 0.6;
                z.bleeding = 1.6f32.min(1.0);
            } else {
                z.bleeding *= (-1.0f32 / fps as f32 / 9.0).exp();
                if z.bleeding < 0.01 {
                    z.bleeding = 0.0;
                }
            }
        }
        {
            let mut inj = app.world.get_mut::<BodyInjuries>(stump).unwrap();
            let z = inj.get_mut(BodyZone::ShinR);
            if (t - 12.0).abs() < 0.5 / fps {
                z.severed = true;
                z.bleeding = 1.0;
            } else if z.severed {
                z.bleeding *= (-1.0f32 / fps as f32 / 27.0).exp();
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("bleeding"))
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
