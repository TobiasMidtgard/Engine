//! Riding a horse (sound only): a paddock on a bright afternoon. You whistle at 1 s; your horse
//! out at 40 m whinnies, trots over and nickers as it arrives. You mount at 11.5 s and the
//! camera rides 4 m behind you round a ring: a walk from 13 s, a trot from 17 s, a canter from
//! 22 s and a gallop from 26 s, easing back down to a stand at 35 s, a snort, and you dismount
//! at 37 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example riding -- [out.wav] [--before]
//! ```
//!
//! The moments are what the RPG's horses send: triggers `whistle`, `mount` and `dismount` on
//! the rider, the horse's calls (`AnimalCall` whinny, nicker, snort), the horse's own movement
//! (its gait is told from its speed) and the hooves' `GroundContact`s. `--before` is as it
//! was: the calls and the hooves only.

use std::f64::consts::TAU;
use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationTrigger, BodyRequest};
use engine_world::{AnimalCall, ContactKind, GroundContact, WeatherState, WorldPlugin};

/// The ring's middle and radius, m.
const RING: DVec3 = DVec3::new(0.0, 0.0, -12.0);
const RING_R: f64 = 9.0;

/// The horse's speed when ridden, m/s, at `t` s.
fn ridden_speed(t: f64) -> f64 {
    match t {
        t if t < 13.0 => 0.0,
        t if t < 17.0 => 1.6,
        t if t < 22.0 => 3.6,
        t if t < 26.0 => 6.2,
        t if t < 30.0 => 10.0,
        t if t < 31.5 => 6.0,
        t if t < 33.0 => 3.5,
        t if t < 35.0 => 1.6,
        _ => 0.0,
    }
}

/// Hoof falls a second at `speed` m/s (walk four a stride, trot two, canter three, gallop
/// four).
fn falls_hz(speed: f64) -> f64 {
    match speed {
        s if s < 0.4 => 0.0,
        s if s < 2.5 => 3.8,
        s if s < 4.7 => 2.8,
        s if s < 7.7 => 5.25,
        _ => 9.2,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("riding.wav"));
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
        riding: !before,
        bells: false,
        woods: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 15.0;
        w.sun_direction = Vec3::new(0.4, 0.6, 0.3).normalize();
        w.wind = Vec3::new(0.6, 0.0, 0.2);
    }
    let start = DVec3::new(0.0, 0.0, -42.0);
    let meet = RING + DVec3::new(0.0, 0.0, RING_R);
    let horse = app
        .world
        .spawn((
            BodyRequest::new("horse"),
            Transform::from_translation(start),
        ))
        .id();
    let rider = app
        .world
        .spawn(Transform::from_translation(
            meet + DVec3::new(1.0, 0.0, 0.5),
        ))
        .id();
    let ears = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(5.0, 1.7, 0.0)))
        .id();
    let secs = 39.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let dt = 1.0 / fps;
    let mut angle = TAU / 4.0;
    let mut next_fall = 0.0;
    let mut fall = 0usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    let mut last = start;
    let mut facing = DVec3::new(0.0, 0.0, 1.0);
    for i in 0..frames {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        // The horse: out in the field, trotting over, then ridden round the ring.
        let pos = if t < 2.5 {
            start
        } else if t < 10.2 {
            start.lerp(meet, (t - 2.5) / 7.7)
        } else {
            angle += ridden_speed(t) * dt / RING_R;
            RING + DVec3::new(angle.cos() * RING_R, 0.0, angle.sin() * RING_R)
        };
        let speed = (pos - last).length() / dt;
        let heading = (pos - last).normalize_or_zero();
        if heading.length() > 0.5 {
            facing = heading;
        }
        last = pos;
        // Once you are up, the camera rides along 4 m behind you.
        if t > 12.2 && t < 37.6 {
            app.world.get_mut::<Transform>(ears).unwrap().translation =
                pos - facing * 4.0 + DVec3::Y * 2.4;
        }
        app.world.get_mut::<Transform>(horse).unwrap().translation = pos;
        if t > 12.2 && t < 37.6 {
            app.world.get_mut::<Transform>(rider).unwrap().translation = pos + DVec3::Y * 1.2;
        } else if t >= 37.6 {
            app.world.get_mut::<Transform>(rider).unwrap().translation =
                pos + DVec3::new(1.0, 0.0, 0.0);
        }
        for (when, name) in [(1.0, "whistle"), (11.5, "mount"), (37.0, "dismount")] {
            if at(when) {
                app.world.write_message(AnimationTrigger {
                    entity: rider,
                    name: name.into(),
                });
            }
        }
        for (when, call) in [(1.7, "whinny"), (10.5, "nicker"), (35.6, "snort")] {
            if at(when) {
                app.world.write_message(AnimalCall {
                    entity: horse,
                    position: pos + DVec3::Y * 1.6,
                    species: "horse".into(),
                    call: call.into(),
                    urgency: 0.5,
                });
            }
        }
        // The hooves.
        let hz = falls_hz(speed);
        if hz > 0.0 && t >= next_fall {
            let side = if fall.is_multiple_of(2) { 0.3 } else { -0.3 };
            let across = DVec3::new(-heading.z, 0.0, heading.x);
            app.world.write_message(GroundContact {
                position: pos + across * side + heading * if fall % 4 < 2 { 0.7 } else { -0.7 },
                normal: Vec3::Y,
                size: [0.13, 0.14],
                yaw: 0.0,
                load_kg: 130.0 + 25.0 * speed as f32,
                speed: speed as f32,
                kind: ContactKind::Hoof,
                surface: None,
                entity: Some(horse),
            });
            fall += 1;
            next_fall = t + 1.0 / hz;
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("riding") || c.name.starts_with("animal"))
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    for (t, name) in cues.iter().filter(|c| !c.1.ends_with("tack")) {
        println!("{t:6.2}s  {name}");
    }
    println!(
        "{} tack strides; wrote {}{}",
        cues.iter().filter(|c| c.1.ends_with("tack")).count(),
        out.display(),
        if before { " (before)" } else { "" }
    );
}
