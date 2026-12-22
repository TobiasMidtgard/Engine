//! Trees coming down (sound only), at the edge of a wood. A grown birch 15 m off is felled at
//! 1 s and goes over; a big oak 35 m away at 11 s; a dead, dry pine close by at 22 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example felling_trees -- [out.wav] [--before]
//! ```
//!
//! The trees fall as Foliage's felling makes them (a pole pivoting at its cut) and say so with
//! its messages, written by hand: the new log with its noise, its rotation each frame, and on
//! landing the impulse, the noise and the ground contacts. `--before` is as it was: silent as
//! it goes, and on landing a bang for the bigger trees and the contacts' body thumps.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{
    BurnState, Combustible, ContactKind, GroundContact, NoiseEvent, WeatherState, WorldImpulse,
    WorldPlugin,
};

struct Tree {
    at: f64,
    stump: DVec3,
    yaw: f32,
    size: f32,
    dry: bool,
    log: Option<Entity>,
    angle: f32,
    speed: f32,
    landed: bool,
}

fn tip(yaw: f32, angle: f32) -> Quat {
    let dir = Vec3::new(yaw.cos(), 0.0, yaw.sin());
    Quat::from_axis_angle(Vec3::Y.cross(dir).normalize(), angle)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("felling_trees.wav"));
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
        felled_trees: !before,
        bells: false,
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 11.0;
        w.wind = Vec3::ZERO;
    }
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.6, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let tree = |at, stump, yaw: f32, size, dry| Tree {
        at,
        stump,
        yaw,
        size,
        dry,
        log: None,
        angle: 0.02,
        speed: 0.08,
        landed: false,
    };
    let mut trees = [
        tree(1.0, DVec3::new(-5.0, 0.0, -14.0), 0.3, 0.8, false),
        tree(11.0, DVec3::new(18.0, 0.0, -30.0), 2.6, 1.4, false),
        tree(22.0, DVec3::new(4.0, 0.0, -7.0), -0.4, 0.6, true),
    ];
    let secs = 30.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let dt = 1.0 / fps as f32;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        for tr in trees.iter_mut() {
            // Foliage's own numbers: the trunk above a 0.5 m cut, mass from the species.
            let length = 2.5 + 15.0 * tr.size;
            let mass = 900.0 * tr.size * tr.size;
            let hinge = tr.stump + DVec3::Y * 0.5;
            let dir = Vec3::new(tr.yaw.cos(), 0.0, tr.yaw.sin());
            match tr.log {
                None if t >= tr.at => {
                    let log = app
                        .world
                        .spawn((
                            Transform::from_translation(hinge).with_rotation(tip(tr.yaw, 0.02)),
                            Combustible {
                                fuel_kg: mass,
                                moisture: if tr.dry { 0.15 } else { 0.45 },
                                ignition_c: 300.0,
                                temperature_c: 15.0,
                                state: BurnState::Intact,
                            },
                        ))
                        .id();
                    app.world.write_message(NoiseEvent {
                        position: hinge,
                        radius: 30.0 + 40.0 * tr.size,
                        source: Some(log),
                    });
                    tr.log = Some(log);
                }
                Some(log) if !tr.landed => {
                    tr.speed += 1.5 * 9.81 / length * tr.angle.sin() * dt;
                    tr.angle += tr.speed * dt;
                    let land = 1.5;
                    if tr.angle >= land {
                        tr.angle = land;
                        tr.landed = true;
                        let along = |s: f32| {
                            let p = hinge + (dir * length * s).as_dvec3();
                            DVec3::new(p.x, 0.0, p.z)
                        };
                        let crown_r = 3.0 * tr.size + 1.0;
                        app.world.write_message(WorldImpulse {
                            center: along(0.75),
                            radius: crown_r * 1.6 + 2.0,
                            strength: 3.0 + 5.0 * tr.size,
                            energy_j: 0.0,
                            heat_c: 0.0,
                            source: Some(log),
                        });
                        app.world.write_message(NoiseEvent {
                            position: along(0.5),
                            radius: 60.0 + 120.0 * tr.size,
                            source: Some(log),
                        });
                        for s in [0.2, 0.5, 0.8] {
                            app.world.write_message(GroundContact {
                                position: along(s),
                                normal: Vec3::Y,
                                size: [crown_r.min(3.0), length / 3.0],
                                yaw: GroundContact::yaw_of(dir),
                                load_kg: mass / 3.0,
                                speed: tr.speed * length * s,
                                kind: ContactKind::Body,
                                surface: None,
                                entity: Some(log),
                            });
                        }
                    }
                    if let Some(mut tf) = app.world.get_mut::<Transform>(log) {
                        tf.rotation = tip(tr.yaw, tr.angle);
                    }
                }
                _ => {}
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("tree.") || c.name == "explosion")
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
