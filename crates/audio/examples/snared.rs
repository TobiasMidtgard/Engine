//! Traps in a pine wood of an afternoon (sound only), you stood on the path. A trapper kneels
//! 4 m ahead and lays a spring trap at 1 s, then winds a clockwork decoy at 6 s that walks
//! off at 9 s and runs down at 12 s; a poacher off to the right steps into another trap at
//! 12.5 s, wrenches at it at 15 and 18 s and gets free at 19.5 s; the trapper takes the first
//! trap back up at 23 s; and at 25 s someone further off is shut in a cage trap and shakes its
//! bars until the end.
//!
//! ```text
//! cargo run -p engine_audio --release --example snared -- [out.wav] [--before]
//! ```
//!
//! The moments are Animation's trap triggers (`set_device`, `wind_decoy`, `take_device`,
//! `wrench`, `wrench_free`) and params (`caught_leg`, `caged`), with the RPG's tinkering story
//! words. `--before` is as it was: the tinkering words only.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("snared.wav"));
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
        trapping: !before,
        bells: false,
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 15.0;
        w.wind = Vec3::new(0.6, 0.0, 0.2);
    }
    let body = |app: &mut App, p: DVec3, to: DVec3| {
        app.world
            .spawn((
                AnimationParams::default(),
                Transform::from_translation(p).looking_at(to, Vec3::Y),
            ))
            .id()
    };
    let spot = |app: &mut App, p: DVec3| app.world.spawn(Transform::from_translation(p)).id();
    let trapper = body(
        &mut app,
        DVec3::new(-0.5, 0.0, -4.0),
        DVec3::new(-0.5, 0.0, -6.0),
    );
    let trap = spot(&mut app, DVec3::new(-0.5, 0.0, -4.9));
    let decoy = spot(&mut app, DVec3::new(-0.5, 0.0, -4.9));
    let poacher = body(
        &mut app,
        DVec3::new(5.0, 0.0, -6.0),
        DVec3::new(0.0, 0.0, -6.0),
    );
    let caged = body(
        &mut app,
        DVec3::new(-6.0, 0.0, -11.0),
        DVec3::new(0.0, 0.0, -11.0),
    );
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let secs = 32.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    let tell = |app: &mut App, kind: &str, actor: Entity, target: Entity, item: &str| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(actor),
            target: Some(target),
            item: item.into(),
            ..Default::default()
        });
    };
    let play = |app: &mut App, e: Entity, name: &str| {
        app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let param = |app: &mut App, e: Entity, name: &str, v: f32| {
        if let Some(mut p) = app.world.get_mut::<AnimationParams>(e) {
            p.set(name, v);
        }
    };
    let mut decoy_gone = false;
    for i in 0..frames {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        if at(1.0) {
            play(&mut app, trapper, "set_device");
        }
        if at(3.05) {
            tell(&mut app, "device_set", trapper, trap, "item.spring_trap");
        }
        if at(6.0) {
            play(&mut app, trapper, "wind_decoy");
        }
        if at(7.2) {
            tell(
                &mut app,
                "device_set",
                trapper,
                decoy,
                "item.clockwork_decoy",
            );
        }
        if at(9.05) {
            tell(
                &mut app,
                "decoy_walked",
                trapper,
                decoy,
                "item.clockwork_decoy",
            );
        }
        if t > 9.05 && !decoy_gone {
            if let Some(mut tr) = app.world.get_mut::<Transform>(decoy) {
                tr.translation += DVec3::new(-0.25, 0.0, -0.35) / fps;
            }
            if t >= 12.0 {
                app.world.despawn(decoy);
                app.world.write_message(StoryEvent {
                    kind: "decoy_down".into(),
                    item: "item.clockwork_decoy".into(),
                    ..Default::default()
                });
                decoy_gone = true;
            }
        }
        if at(12.5) {
            tell(
                &mut app,
                "device_sprung",
                trapper,
                poacher,
                "item.spring_trap",
            );
            param(&mut app, poacher, "caught_leg", 1.0);
        }
        if at(15.0) || at(18.2) {
            play(&mut app, poacher, "wrench");
        }
        if at(19.5) {
            play(&mut app, poacher, "wrench_free");
            param(&mut app, poacher, "caught_leg", 0.0);
        }
        if at(23.0) {
            play(&mut app, trapper, "take_device");
        }
        if at(25.0) {
            tell(&mut app, "device_sprung", trapper, caged, "item.cage_trap");
            param(&mut app, caged, "caged", 1.0);
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| {
                    ["trap.", "decoy.", "cage.", "tinker."]
                        .iter()
                        .any(|p| c.name.starts_with(p))
                })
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
