//! Shots (sound only). You stand in a field at the edge of a skirmish, the camera's ears 1.7 m
//! up. An archer 22 m to your left draws at 1 s and looses at 2 s: the arrow passes 1.5 m in
//! front of you and lands in the earth behind; at 5 s another draw, and a shot into a wooden
//! post. A rifleman 25 m off to the right fires three shots from 8 s (the first snapping past
//! 2 m away, the others landing in the earth and on stone), changes magazines at 10 s and fires
//! again at 12.5 s. From 15 s a fight 350 m away. At 20 s an arrow lobbed high over a wall
//! comes down 6 m in front of you. `--before`: without the shot sounds.
//!
//! ```text
//! cargo run -p engine_audio --release --example shots -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationTrigger;
use engine_world::{Ground, ItemClass, Loadout, ProjectileTrace, WorldPlugin};

const END_S: f64 = 25.0;

enum Do {
    Trigger(Entity, &'static str),
    Shot(Entity, DVec3, DVec3, f32),
    Lob(Entity, DVec3, DVec3),
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("shots.wav"));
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
        water: false,
        moorings: false,
        frogs: false,
        bells: false,
        shots: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(Ground::default());
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.7, 0.0).looking_at(DVec3::new(0.0, 1.7, 10.0), Vec3::Y),
    ));
    let armed = |app: &mut App, at: DVec3, main: ItemClass| {
        app.world
            .spawn((
                Loadout {
                    main,
                    two_handed: true,
                    ..Default::default()
                },
                Transform::from_translation(at),
            ))
            .id()
    };
    let archer = armed(&mut app, DVec3::new(-22.0, 0.0, 6.0), ItemClass::Bow);
    let rifle = armed(&mut app, DVec3::new(24.0, 0.0, 8.0), ItemClass::Firearm);
    let far: Vec<Entity> = (0..3)
        .map(|k| {
            armed(
                &mut app,
                DVec3::new(-120.0 + 40.0 * k as f64, 0.0, 330.0),
                ItemClass::Firearm,
            )
        })
        .collect();
    let lobber = armed(&mut app, DVec3::new(10.0, 0.0, 45.0), ItemClass::Bow);
    let eye = |e: DVec3| e + DVec3::Y * 1.45;
    let bow_eye = eye(DVec3::new(-22.0, 0.0, 6.0));
    let gun_eye = eye(DVec3::new(24.0, 0.0, 8.0));
    // The plan: (when, what).
    let mut plan: Vec<(f64, Do)> = vec![
        (1.0, Do::Trigger(archer, "draw")),
        (
            2.0,
            Do::Shot(archer, bow_eye, DVec3::new(14.0, 0.0, -4.0), 60.0),
        ),
        (4.2, Do::Trigger(archer, "draw")),
        (
            5.2,
            Do::Shot(archer, bow_eye, DVec3::new(-4.0, 1.2, 9.0), 60.0),
        ),
        (
            8.0,
            Do::Shot(rifle, gun_eye, DVec3::new(-30.0, 0.0, 6.0), 600.0),
        ),
        (
            8.6,
            Do::Shot(rifle, gun_eye, DVec3::new(6.0, 0.0, 12.0), 600.0),
        ),
        (
            9.2,
            Do::Shot(rifle, gun_eye, DVec3::new(9.0, 1.0, 14.0), 600.0),
        ),
        (10.0, Do::Trigger(rifle, "reload")),
        (
            12.5,
            Do::Shot(rifle, gun_eye, DVec3::new(4.0, 0.0, 15.0), 600.0),
        ),
        (
            20.0,
            Do::Lob(
                lobber,
                eye(DVec3::new(10.0, 0.0, 45.0)),
                DVec3::new(1.0, 0.0, 6.0),
            ),
        ),
    ];
    for (k, t) in [15.0, 15.4, 16.1, 16.3, 17.2, 17.9, 18.1, 18.8]
        .iter()
        .enumerate()
    {
        let who = far[k % far.len()];
        let from = eye(DVec3::new(-120.0 + 40.0 * (k % 3) as f64, 0.0, 330.0));
        plan.push((
            *t,
            Do::Shot(who, from, from + DVec3::new(30.0, -1.45, -60.0), 600.0),
        ));
    }
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, END_S as f32 + 0.5)
        .expect("start recording");
    let total = (END_S * fps) as usize;
    // A lob in the air: its shooter, the arc's start, velocity and when it was loosed.
    let mut lobs: Vec<(Entity, DVec3, DVec3, f64, DVec3)> = Vec::new();
    for f in 0..total {
        let t = f as f64 / fps;
        for (when, what) in &plan {
            if f != (when * fps).round() as usize {
                continue;
            }
            match *what {
                Do::Trigger(e, name) => {
                    app.world.write_message(AnimationTrigger {
                        entity: e,
                        name: name.into(),
                    });
                }
                Do::Shot(e, from, to, speed) => {
                    app.world.write_message(ProjectileTrace {
                        from,
                        to,
                        radius: 0.08,
                        speed,
                        shooter: Some(e),
                    });
                }
                Do::Lob(e, from, to) => {
                    // A 2.2 s arc.
                    let flight = 2.2;
                    let v = (to - from) / flight + DVec3::Y * 9.81 * flight / 2.0;
                    lobs.push((e, from, v, t, from));
                }
            }
        }
        // Lobbed arrows: a piece of the arc a step.
        lobs.retain_mut(|(e, from, v, t0, last)| {
            let u = (t - *t0 + 1.0 / fps).min(2.2);
            let mut at = *from + *v * u - DVec3::Y * 0.5 * 9.81 * u * u;
            let done = at.y <= 0.0 || u >= 2.2;
            if done {
                at.y = 0.0;
            }
            app.world.write_message(ProjectileTrace {
                from: *last,
                to: at,
                radius: 0.05,
                speed: (*v - DVec3::Y * 9.81 * u).length() as f32,
                shooter: Some(*e),
            });
            *last = at;
            !done
        });
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("shot.") {
                println!("{t:5.2} s  {}", c.name);
            }
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
