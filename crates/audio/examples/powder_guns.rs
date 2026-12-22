//! Black-powder carbines (sound only), on a road through a field. You are the hero, ears 1.7 m
//! up, with a walnut carbine: you fire at 1 s at a post 30 m ahead and load again (the breech,
//! the paper cartridge, the hammer). At 6 s a highwayman 25 m to your right fires: the ball
//! hums past 1.5 m in front of you and lands in the earth; he loads at 7 s and fires again at
//! 11 s into a stone wall. From 14 s a skirmish of powder guns 400 m away.
//!
//! ```text
//! cargo run -p engine_audio --release --example powder_guns -- [out.wav]
//! ```
//!
//! The balls fly at the RPG's 352 m/s.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationTrigger;
use engine_world::{Ground, ItemClass, Loadout, ProjectileTrace, WorldPlugin};

const END_S: f64 = 21.0;
/// The ball's speed, m/s.
const BALL_MPS: f32 = 352.0;

enum Do {
    Trigger(Entity, &'static str),
    Shot(Entity, DVec3, DVec3),
}

fn main() {
    let out = std::env::args()
        .skip(1)
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("powder_guns.wav"));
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
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(Ground::default());
    let gun = |app: &mut App, at: DVec3| {
        app.world
            .spawn((
                Loadout {
                    main: ItemClass::Firearm,
                    two_handed: true,
                    ..Default::default()
                },
                Transform::from_translation(at),
            ))
            .id()
    };
    let hero = gun(&mut app, DVec3::new(0.0, 0.0, 0.0));
    app.world.entity_mut(hero).insert(AudioListener::default());
    app.world
        .entity_mut(hero)
        .insert(Transform::from_xyz(0.0, 1.7, 0.0).looking_at(DVec3::new(0.0, 1.7, 10.0), Vec3::Y));
    let robber = gun(&mut app, DVec3::new(25.0, 0.0, 6.0));
    let far: Vec<Entity> = (0..3)
        .map(|k| gun(&mut app, DVec3::new(-150.0 + 60.0 * k as f64, 0.0, 380.0)))
        .collect();
    let eye = |e: DVec3| e + DVec3::Y * 1.45;
    let muzzle = DVec3::new(0.25, 1.45, 0.6);
    let robber_eye = eye(DVec3::new(25.0, 0.0, 6.0));
    let mut plan: Vec<(f64, Do)> = vec![
        (1.0, Do::Shot(hero, muzzle, DVec3::new(0.0, 1.2, 30.0))),
        (2.0, Do::Trigger(hero, "reload")),
        (
            6.0,
            Do::Shot(robber, robber_eye, DVec3::new(-30.0, 0.0, 0.0)),
        ),
        (7.0, Do::Trigger(robber, "reload")),
        (
            11.0,
            Do::Shot(robber, robber_eye, DVec3::new(6.0, 1.0, 16.0)),
        ),
    ];
    for (k, t) in [14.0, 14.7, 15.1, 16.4, 17.0, 18.2, 18.5]
        .iter()
        .enumerate()
    {
        let from = eye(DVec3::new(-150.0 + 60.0 * (k % 3) as f64, 0.0, 380.0));
        plan.push((
            *t,
            Do::Shot(far[k % 3], from, from + DVec3::new(30.0, -1.45, -60.0)),
        ));
    }
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, END_S as f32 + 0.5)
        .expect("start recording");
    for f in 0..(END_S * fps) as usize {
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
                Do::Shot(e, from, to) => {
                    app.world.write_message(ProjectileTrace {
                        from,
                        to,
                        radius: 0.006,
                        speed: BALL_MPS,
                        shooter: Some(e),
                    });
                }
            }
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("shot.") {
                println!("{t:5.2} s  {}", c.name);
            }
        }
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    println!("wrote {}", out.display());
}
