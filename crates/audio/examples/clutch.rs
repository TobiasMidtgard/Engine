//! A bolt in his side (sound only): a lane at dusk. A man shot with a crossbow bolt walks
//! hunched past you from 1 s, 2 m off, his hand pressed to his side and staggering on his
//! left leg (Animation's `clutch` with `lame_l`); at 11 s he sits down against the wall and
//! breathes his last (`dying`).
//!
//! ```text
//! cargo run -p engine_audio --release --example clutch -- [out.wav] [--before]
//! ```
//!
//! `--before` is before this round: his steps (and, from the earlier rounds, the limp's scuff,
//! the sinking down and the last breath), but not his ragged breathing as he walks.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationEvent, AnimationParams};
use engine_world::{Appearance, ContactKind, GroundContact, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("clutch.wav"));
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
            .looking_at(DVec3::new(0.0, 1.0, -2.0), Vec3::Y),
    ));
    let mut p = AnimationParams::default();
    p.set("lame_l", 1.0);
    let him = app
        .world
        .spawn((
            Appearance {
                sex: 1.0,
                ..Default::default()
            },
            p,
            Transform::from_xyz(-4.0, 0.0, -2.0),
        ))
        .id();
    let secs = 22.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    let mut next = 1.0;
    let mut foot = 0;
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 19.5;
        let walking = (1.0..10.5).contains(&t);
        {
            let mut p = app.world.get_mut::<AnimationParams>(him).unwrap();
            // (Before this round nothing heard `clutch`: setting it changes nothing there.)
            p.set("clutch", if walking && !before { 1.0 } else { 0.0 });
            p.set("dying", if t >= 11.0 { 1.0 } else { 0.0 });
            p.set("lame_l", if walking { 1.0 } else { 0.0 });
        }
        if walking {
            let x = -4.0 + (t - 1.0) * 0.7;
            app.world.get_mut::<Transform>(him).unwrap().translation.x = x;
            if t >= next {
                let side = foot % 2;
                foot += 1;
                next = t + if side == 0 { 0.85 } else { 0.6 };
                app.world.write_message(GroundContact {
                    position: DVec3::new(x, 0.0, -2.0),
                    normal: Vec3::Y,
                    size: [0.1, 0.27],
                    yaw: GroundContact::yaw_of(Vec3::X),
                    load_kg: 75.0,
                    speed: 0.7,
                    kind: ContactKind::Foot,
                    surface: None,
                    entity: Some(him),
                });
                app.world.write_message(AnimationEvent {
                    entity: him,
                    name: "footstep".into(),
                    bone: Some(if side == 0 { "foot_l" } else { "foot_r" }.into()),
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("wounded") || c.name.starts_with("limping"))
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
