//! Wild animals' moments (sound only): a meadow at the forest's edge at dusk, you standing
//! still. A fox 6 m off pounces into the grass at 2 s (landing at 3.9 s) and again at 10 s; a
//! deer startled 8 m off rears at 6.5 s and bolts for the trees; from 14 s a wolf drags its
//! kill out of the wood and past you, 4 m off at the closest.
//!
//! ```text
//! cargo run -p engine_audio --release --example wild -- [out.wav] [--before]
//! ```
//!
//! The moments are what NPC AI's wildlife sends: triggers `pounce` and `rear`, the wolf's
//! `drag` param as it moves, the deer's hooves as `GroundContact`s. `--before` is as it was:
//! the dusk and the hooves only.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger, BodyRequest};
use engine_world::{ContactKind, GroundContact, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("wild.wav"));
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
        wild: !before,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 20.5;
        w.sun_direction = Vec3::new(-0.8, 0.05, 0.2).normalize();
        w.wind = Vec3::new(0.3, 0.0, 0.1);
    }
    let fox = app
        .world
        .spawn((
            BodyRequest::new("fox"),
            AnimationParams::default(),
            Transform::from_xyz(4.0, 0.0, -4.5),
        ))
        .id();
    let deer_at = DVec3::new(-6.0, 0.0, -5.0);
    let deer = app
        .world
        .spawn((
            BodyRequest::new("deer"),
            AnimationParams::default(),
            Transform::from_translation(deer_at),
        ))
        .id();
    let wolf_from = DVec3::new(18.0, 0.0, -14.0);
    let wolf_to = DVec3::new(-12.0, 0.0, -3.0);
    let wolf = app
        .world
        .spawn((
            BodyRequest::new("wolf"),
            AnimationParams::default(),
            Transform::from_translation(wolf_from),
        ))
        .id();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let secs = 32.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    let mut next_hoof = 0.0;
    let mut hoof = 0usize;
    for i in 0..frames {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        for (when, who, name) in [
            (2.0, fox, "pounce"),
            (10.0, fox, "pounce"),
            (6.5, deer, "rear"),
        ] {
            if at(when) {
                app.world.write_message(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
        }
        // The fox carried forward through each leap.
        for start in [2.0, 10.0] {
            let air = t - start;
            if (1.32..1.88).contains(&air) {
                app.world.get_mut::<Transform>(fox).unwrap().translation.x += 1.0 / 0.56 / fps;
            }
        }
        // The deer bolting for the trees after it rears, its hooves drumming.
        if t > 7.0 && t < 11.0 {
            let away = DVec3::new(-0.6, 0.0, -1.0).normalize();
            let pos = deer_at + away * (t - 7.0) * 9.0;
            app.world.get_mut::<Transform>(deer).unwrap().translation = pos;
            if t >= next_hoof {
                app.world.write_message(GroundContact {
                    position: pos,
                    normal: Vec3::Y,
                    size: [0.06, 0.08],
                    yaw: 0.0,
                    load_kg: 60.0,
                    speed: 9.0,
                    kind: ContactKind::Hoof,
                    surface: None,
                    entity: Some(deer),
                });
                hoof += 1;
                next_hoof = t + if hoof % 4 == 3 { 0.2 } else { 0.06 };
            }
        }
        // The wolf hauling its kill along.
        let k = ((t - 14.0) / 16.0).clamp(0.0, 1.0);
        let dragging = t > 14.0 && t < 30.0;
        app.world.get_mut::<Transform>(wolf).unwrap().translation = wolf_from.lerp(wolf_to, k);
        app.world
            .get_mut::<AnimationParams>(wolf)
            .unwrap()
            .set("drag", if dragging { 1.0 } else { 0.0 });
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("wild"))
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
