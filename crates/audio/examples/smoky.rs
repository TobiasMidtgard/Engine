//! Out of the burning tavern (sound only): a man and a woman stumble out through the smoke
//! and past you 3 m off from 1 s, each with a forearm over the mouth, coughing as they go;
//! out in the clear at 7 s they drop the arm and the woman has one more fit.
//!
//! ```text
//! cargo run -p engine_audio --release --example smoky -- [out.wav] [--before]
//! ```
//!
//! `--before` is before this round: their footsteps only (NPC AI's `smoke` and `cough` as
//! now, unheard).

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{Appearance, ContactKind, GroundContact, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("smoky.wav"));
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
        fright: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.2, -3.0), Vec3::Y),
    ));
    let person = |app: &mut App, sex: f32| {
        app.world
            .spawn((
                Appearance {
                    sex,
                    ..Default::default()
                },
                AnimationParams::default(),
                Transform::from_xyz(-8.0, 0.0, -3.0),
            ))
            .id()
    };
    let man = person(&mut app, 1.0);
    let woman = person(&mut app, 0.0);
    // Their coughing fits (s).
    let fits: [(f64, Entity); 6] = [
        (1.6, man),
        (2.4, woman),
        (4.3, man),
        (5.0, woman),
        (6.4, man),
        (8.2, woman),
    ];
    let secs = 11.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    let mut next_step = [0.0f64; 2];
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        let dt = 1.0 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 21.0;
        for (k, who) in [man, woman].into_iter().enumerate() {
            let start = 1.0 + 0.6 * k as f64;
            let going = t >= start;
            let clear = t >= 7.0;
            let pace = if clear { 1.0 } else { 2.4 };
            let x = if going {
                -8.0 + ((t.min(7.0) - start) * 2.4 + (t - 7.0).max(0.0) * 1.0)
            } else {
                -8.0
            };
            app.world.get_mut::<Transform>(who).unwrap().translation =
                DVec3::new(x, 0.0, -3.0 - 0.5 * k as f64);
            {
                let mut p = app.world.get_mut::<AnimationParams>(who).unwrap();
                let s = if going && !clear { 1.0 } else { 0.0 };
                if p.get("smoke") != s {
                    p.set("smoke", s);
                }
            }
            if going && t >= next_step[k] {
                next_step[k] = t + if clear { 0.55 } else { 0.4 };
                app.world.write_message(GroundContact {
                    position: DVec3::new(x, 0.0, -3.0),
                    normal: Vec3::Y,
                    size: [0.1, 0.27],
                    yaw: GroundContact::yaw_of(Vec3::X),
                    load_kg: 70.0,
                    speed: pace,
                    kind: ContactKind::Foot,
                    surface: None,
                    entity: Some(who),
                });
            }
        }
        for (at, who) in fits {
            if (at..at + dt).contains(&t) {
                app.world.write_message(AnimationTrigger {
                    entity: who,
                    name: "cough".into(),
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("smoky"))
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
