//! Archery practice (sound only): you at the line 14 m from a straw butt, loosing five arrows
//! at it, 2.5 s apart; the fourth goes wide into the turf beside it. Then a carbine ball into
//! it from the same line.
//!
//! ```text
//! cargo run -p engine_audio --release --example archery_butt -- [out.wav] [--before]
//! ```
//!
//! The RPG says `butt_struck` (target the butt) as a shot strikes it. `--before` leaves that
//! out: each arrow landed with the plain miss's sound, as if into earth or wood.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationTrigger;
use engine_world::{ItemClass, Loadout, ProjectileTrace, StoryEvent, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("archery_butt.wav"));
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
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.2, -14.0), Vec3::Y),
    ));
    let you = |app: &mut App, main: ItemClass| {
        app.world
            .spawn((
                Loadout {
                    main,
                    ..Default::default()
                },
                Transform::from_xyz(0.3, 0.0, 0.0),
            ))
            .id()
    };
    let bow = you(&mut app, ItemClass::Bow);
    let gun = you(&mut app, ItemClass::Firearm);
    let butt = app.world.spawn(Transform::from_xyz(0.0, 0.0, -14.0)).id();
    // (when, who, where it stops, in the butt)
    let shots = [
        (1.5, bow, DVec3::new(0.1, 1.25, -13.8), true),
        (4.0, bow, DVec3::new(-0.2, 1.1, -13.8), true),
        (6.5, bow, DVec3::new(0.25, 1.4, -13.8), true),
        (9.0, bow, DVec3::new(3.5, 0.0, -16.5), false),
        (11.5, bow, DVec3::new(0.0, 1.2, -13.8), true),
        (15.0, gun, DVec3::new(0.05, 1.3, -13.8), true),
    ];
    let secs = 18.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    let mut flying: Vec<(Entity, DVec3, DVec3, f64, f64, bool, bool)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        for &(when, who, to, struck) in &shots {
            if who == bow && (t - (when - 1.2)).abs() < 0.5 / fps {
                app.world.write_message(AnimationTrigger {
                    entity: who,
                    name: "draw".into(),
                });
            }
            if (t - when).abs() < 0.5 / fps {
                let from = DVec3::new(0.3, 1.5, -0.4);
                let speed = if who == bow { 55.0 } else { 420.0 };
                flying.push((who, from, to, t, speed, struck, false));
            }
        }
        // Each in flight sends its piece of the way each frame, as the RPG's do.
        for f in flying.iter_mut() {
            if f.6 {
                continue;
            }
            let whole = f.1.distance(f.2);
            let u0 = ((t - f.3) * f.4 / whole).min(1.0);
            let u1 = ((t + 1.0 / fps - f.3) * f.4 / whole).min(1.0);
            app.world.write_message(ProjectileTrace {
                from: f.1.lerp(f.2, u0),
                to: f.1.lerp(f.2, u1),
                radius: 0.05,
                speed: f.4 as f32,
                shooter: Some(f.0),
            });
            if u1 >= 1.0 {
                f.6 = true;
                if f.5 && !before {
                    app.world.write_message(StoryEvent {
                        kind: "butt_struck".into(),
                        actor: Some(f.0),
                        target: Some(butt),
                        item: "arrow".into(),
                        ..Default::default()
                    });
                }
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("shot"))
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
