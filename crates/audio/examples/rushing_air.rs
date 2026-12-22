//! Air rushing past fast bodies (sound only), you on a beach of a still morning. A glider goes
//! over 50 m up at 70 m/s, overhead at about 4 s: a soft rising and falling whoosh. From 10 s
//! a 50 m ship falls belly first 1.3 km off at 85 m/s, roaring and buffeting; at 24 s it flips
//! upright and slows (heard some 4 s later, the sound taking that long to arrive): the roar
//! thins to a hiss and dies away.
//!
//! ```text
//! cargo run -p engine_audio --release --example rushing_air -- [out.wav] [--before]
//! ```
//!
//! The bodies are plain `Velocity` and `Collider` bodies moved by hand (no engines heard).
//! `--before` is as it was: silence.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::physics::{Collider, ColliderShape, Velocity};
use engine_world::{WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("rushing_air.wav"));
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
        rushing_air: !before,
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
        w.time_of_day_h = 7.5;
        w.wind = Vec3::ZERO;
    }
    let body = |app: &mut App, at: DVec3, rot: Quat, v: Vec3, shape: ColliderShape| {
        app.world
            .spawn((
                Transform::from_translation(at).with_rotation(rot),
                Velocity {
                    linear: v,
                    angular: Vec3::ZERO,
                },
                Collider {
                    shape,
                    ..Default::default()
                },
            ))
            .id()
    };
    // The glider: its body along +X (local Z turned there), wings across, 50 m up.
    let glider_v = Vec3::new(70.0, 0.0, 0.0);
    let glider = body(
        &mut app,
        DVec3::new(-280.0, 50.0, -10.0),
        Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
        glider_v,
        ColliderShape::Cuboid {
            half_extents: Vec3::new(7.5, 0.25, 3.5),
        },
    );
    // The ship: lying on its side, out of sight until it starts falling at 10 s.
    let flat = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let ship_start = DVec3::new(-200.0, 2_300.0, -600.0);
    let ship = body(
        &mut app,
        ship_start,
        flat,
        Vec3::ZERO,
        ColliderShape::Cylinder {
            radius: 4.5,
            half_height: 25.0,
        },
    );
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let secs = 36.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        if let Some(mut tr) = app.world.get_mut::<Transform>(glider) {
            tr.translation += glider_v.as_dvec3() / fps;
        }
        // Falling flat at 85 m/s; from 24 s turned upright over 3 s and slowed to 20 m/s.
        let (v, rot) = if t < 10.0 {
            (Vec3::ZERO, flat)
        } else if t < 24.0 {
            (Vec3::new(6.0, -85.0, 0.0), flat)
        } else {
            let k = ((t - 24.0) / 3.0).min(1.0) as f32;
            let s = 85.0 + (20.0 - 85.0) * ((t - 24.0) / 4.0).min(1.0) as f32;
            (
                Vec3::new(6.0 * (1.0 - k), -s, 0.0),
                flat.slerp(Quat::IDENTITY, k),
            )
        };
        if let Some(mut tr) = app.world.get_mut::<Transform>(ship) {
            tr.translation += v.as_dvec3() / fps;
            tr.rotation = rot;
        }
        if let Some(mut vel) = app.world.get_mut::<Velocity>(ship) {
            vel.linear = v;
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name == "rushing_air")
                .map(|c| (t, format!("{} ({:.2})", c.name, c.loudness))),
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
