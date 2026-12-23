//! At the wayside shrine (sound only): an old woman walks up to the shrine 2.5 m in front of
//! you, kneels to pray at 3 s, whispers two lines of her prayer and gets up again at 15 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example prayer -- [out.wav] [--before]
//! ```
//!
//! `--before` is before this round: her footsteps only (NPC AI's `pray` as now, unheard
//! outside a church).

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{Appearance, ContactKind, GroundContact, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("prayer.wav"));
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
        worship: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.0, -2.5), Vec3::Y),
    ));
    let woman = app
        .world
        .spawn((
            Appearance {
                sex: 0.0,
                age: 64.0,
                ..Default::default()
            },
            AnimationParams::default(),
            Transform::from_xyz(-6.0, 0.0, -2.5),
        ))
        .id();
    let (kneel_at, rise_at) = (3.0, 15.0);
    let secs = 18.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    let mut next_step = 0.3f64;
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 19.5;
        // Up to the shrine, and away again once up.
        let x = if t < kneel_at - 0.4 {
            -6.0 + (t / (kneel_at - 0.4)) * 6.0
        } else if t < rise_at + 2.2 {
            0.0
        } else {
            (t - rise_at - 2.2) * 1.1
        };
        app.world.get_mut::<Transform>(woman).unwrap().translation = DVec3::new(x, 0.0, -2.5);
        let walking = t < kneel_at - 0.4 || t >= rise_at + 2.2;
        if walking && t >= next_step {
            next_step = t + 0.6;
            app.world.write_message(GroundContact {
                position: DVec3::new(x, 0.0, -2.5),
                normal: Vec3::Y,
                size: [0.1, 0.25],
                yaw: GroundContact::yaw_of(Vec3::X),
                load_kg: 60.0,
                speed: 1.0,
                kind: ContactKind::Foot,
                surface: None,
                entity: Some(woman),
            });
        }
        {
            let pray = if (kneel_at..rise_at).contains(&t) {
                1.0
            } else {
                0.0
            };
            let mut p = app.world.get_mut::<AnimationParams>(woman).unwrap();
            if p.get("pray") != pray {
                p.set("pray", pray);
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("prayer"))
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    let n = cues.len();
    for (t, name) in cues.iter().take(10) {
        println!("{t:6.2}s  {name}");
    }
    println!(
        "{n} cues; wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
