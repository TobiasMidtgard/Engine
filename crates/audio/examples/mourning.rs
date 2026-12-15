//! The dead found and mourned (sound only): a village lane of a grey morning, a man lying
//! dead in it 5 m off. A neighbour finds him at 1 s (a gasp before the cry); his wife and his
//! brother come and kneel over him and weep from 4 s; from 6 s four neighbours stand round
//! aghast, murmuring.
//!
//! ```text
//! cargo run -p engine_audio --release --example mourning -- [out.wav] [--before]
//! ```
//!
//! The moments are NPC AI's story words (`found_dead`, `mourn`) and poses (`mourn`, `aghast`).
//! `--before` is as it was: the lane only; `--alone` leaves the lane's own sounds out.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{Appearance, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let alone = args.iter().any(|a| a == "--alone");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("mourning.wav"));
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
        mourning: !before,
        nature: !alone,
        weather_ambience: !alone,
        town: !alone,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 8.0;
        w.sun_direction = Vec3::new(0.3, -0.4, 0.4).normalize();
        w.wind = Vec3::new(0.3, 0.0, 0.1);
    }
    let body_at = DVec3::new(1.2, 0.0, -4.2);
    let dead = app.world.spawn(Transform::from_translation(body_at)).id();
    let person = |app: &mut App, p: DVec3, sex: f32, age: f32| {
        app.world
            .spawn((
                Appearance {
                    sex,
                    age,
                    ..Default::default()
                },
                AnimationParams::default(),
                Transform::from_translation(p),
            ))
            .id()
    };
    let finder = person(&mut app, body_at + DVec3::new(-1.5, 0.0, 1.0), 1.0, 50.0);
    let wife = person(&mut app, body_at + DVec3::new(-0.6, 0.0, 0.4), 0.0, 38.0);
    let brother = person(&mut app, body_at + DVec3::new(0.7, 0.0, 0.5), 1.0, 42.0);
    let ring: Vec<Entity> = (0..4)
        .map(|k| {
            let a = 0.6 + k as f64 * 0.9;
            let sex = if k % 2 == 0 { 0.0 } else { 1.0 };
            person(
                &mut app,
                body_at + DVec3::new(a.cos() * 3.0, 0.0, a.sin() * 3.0 - 1.0),
                sex,
                30.0 + 9.0 * k as f32,
            )
        })
        .collect();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 1.0)).looking_at(body_at, Vec3::Y),
    ));
    let secs = 40.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let at = |t: f64, when: f64| (t - when).abs() < 0.5 / fps;
    for i in 0..frames {
        let t = i as f64 / fps;
        if at(t, 1.0) {
            app.world.write_message(StoryEvent {
                kind: "found_dead".into(),
                actor: Some(dead),
                target: Some(finder),
                item: "murder".into(),
                ..Default::default()
            });
        }
        if at(t, 4.0) {
            for who in [wife, brother] {
                app.world.write_message(StoryEvent {
                    kind: "mourn".into(),
                    actor: Some(dead),
                    target: Some(who),
                    item: "murder".into(),
                    place: "dead_man".into(),
                    ..Default::default()
                });
                app.world
                    .get_mut::<AnimationParams>(who)
                    .unwrap()
                    .set("mourn", 1.0);
            }
            // The finder kneels too, but does not weep.
            app.world
                .get_mut::<AnimationParams>(finder)
                .unwrap()
                .set("mourn", 1.0);
        }
        if at(t, 6.0) {
            for who in &ring {
                app.world
                    .get_mut::<AnimationParams>(*who)
                    .unwrap()
                    .set("aghast", 1.0);
            }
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
