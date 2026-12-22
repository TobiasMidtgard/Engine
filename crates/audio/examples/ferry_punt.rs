//! A rope ferry (sound only). You stand on a landing beside the moored punt for 3 s, step
//! aboard, and a moment later it sets off and carries you 22 m across, eases in and knocks the
//! far landing; you stand aboard a little and step off onto the landing.
//!
//! ```text
//! cargo run -p engine_audio --release --example ferry_punt -- [--before] [out.wav]
//! ```
//!
//! `--before`: with the ferries' sounds off (as before, when the kit's punts made none).

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;

/// The kit's ferry: its pace and how hard it takes it up, m/s and m/s²; the crossing, m.
const PACE: f64 = 1.9;
const PULL: f64 = 0.55;
const WAY: f64 = 22.0;
/// When you step aboard, how long it waits, and how long you stay aboard after, s.
const ABOARD_AT: f64 = 3.0;
const WAITS: f64 = 1.2;
const STAY: f64 = 3.0;

fn main() {
    let before = std::env::args().any(|a| a == "--before");
    let out = std::env::args()
        .skip(1)
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ferry_punt.wav"));
    let fps = 60.0;
    let dt = 1.0 / fps;
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: dt });
    app.insert_resource(AudioSettings {
        output: AudioOutput::Offline,
        bells: false,
        nature: false,
        town: false,
        room_crowds: false,
        ferries: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    let punt = app
        .world
        .spawn((Name::new("Ferry punt"), Transform::from_xyz(0.0, 0.4, 0.0)))
        .id();
    let listener = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_xyz(-2.5, 1.7, 1.0),
        ))
        .id();
    app.update();
    // Played out like the kit's own run: as fast as it can still come to rest from.
    let (mut at, mut speed, mut moored_at) = (0.0f64, 0.0f64, None::<f64>);
    let mut t = 0.0;
    let mut frames = Vec::new();
    loop {
        if t >= ABOARD_AT + WAITS && moored_at.is_none() {
            let left = WAY - at;
            let most = PACE.min((2.0 * PULL * left.abs()).sqrt()).max(0.06);
            speed += (most - speed).clamp(-1.5 * PULL * dt, 1.5 * PULL * dt);
            if left <= (speed * dt).max(0.004) {
                at = WAY;
                speed = 0.0;
                moored_at = Some(t);
            } else {
                at += speed * dt;
            }
        }
        // On the landing, aboard, then off onto the far landing.
        let you = match moored_at {
            Some(m) if t > m + STAY => WAY + 2.5,
            _ if t >= ABOARD_AT => at + 0.3,
            _ => -2.5,
        };
        frames.push((at, you));
        if moored_at.is_some_and(|m| t > m + STAY + 3.0) {
            break;
        }
        t += dt;
    }
    let secs = frames.len() as f64 * dt;
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    for (at, you) in frames {
        app.world
            .entity_mut(punt)
            .insert(Transform::from_xyz(at, 0.4, 0.0));
        app.world.entity_mut(listener).insert(Transform::from_xyz(
            you,
            1.7,
            if you == at + 0.3 { 0.3 } else { 1.0 },
        ));
        app.update();
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    println!("wrote {} ({secs:.1} s)", out.display());
}
