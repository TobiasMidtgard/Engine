//! The player's own lantern (sound only). Night in a lane: the lantern is brought out of the
//! pack and lit, the player walks 12 m with it swinging from the hand, stops to listen, walks
//! on, and at the end it is blown out and put away (the RPG's `Carried lantern` spawned and
//! despawned). The ears follow 3 m behind, as the camera does. `--before`: without the lantern
//! sounds.
//!
//! ```text
//! cargo run -p engine_audio --release --example lantern -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{GameClock, WeatherState, WorldPlugin};

const WALK_MS: f64 = 1.3;
/// Out at, walk from, stop, walk on, stop, put away at (s).
const OUT_S: f64 = 0.5;
const WALK_S: f64 = 5.0;
const STOP_S: f64 = 11.0;
const ON_S: f64 = 14.0;
const STILL_S: f64 = 19.0;
const AWAY_S: f64 = 20.0;
const END_S: f64 = 24.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("lantern.wav"));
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
        carried_lantern: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    if let Some(mut c) = app.world.get_resource_mut::<GameClock>() {
        c.set_hour(22.5);
    }
    if let Some(mut w) = app.world.get_resource_mut::<WeatherState>() {
        // Night: the sun well under the hills, so no birds.
        w.time_of_day_h = 22.5;
        w.sun_direction = Vec3::new(0.3, -0.6, 0.2).normalize();
    }
    let ears = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_xyz(-3.0, 1.7, 0.0).looking_at(DVec3::new(0.0, 1.7, 0.0), Vec3::Y),
        ))
        .id();
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, END_S as f32 + 0.5)
        .expect("start recording");
    let total = (END_S * fps) as usize;
    let mut lantern = None;
    let mut x = 0.0;
    for f in 0..total {
        let t = f as f64 / fps;
        let walking = (WALK_S..STOP_S).contains(&t) || (ON_S..STILL_S).contains(&t);
        if walking {
            x += WALK_MS / fps;
        }
        if lantern.is_none() && (OUT_S..AWAY_S).contains(&t) {
            lantern = Some(
                app.world
                    .spawn((
                        Name::new("Carried lantern"),
                        Transform::from_xyz(x, 0.75, -0.3),
                    ))
                    .id(),
            );
        }
        if let Some(e) = lantern {
            if t >= AWAY_S {
                app.world.despawn(e);
                lantern = None;
            } else {
                // Swinging from the hand a little with each stride.
                let swing = if walking {
                    0.12 * (t * std::f64::consts::TAU * 0.9).sin()
                } else {
                    0.0
                };
                app.world.get_mut::<Transform>(e).unwrap().translation =
                    DVec3::new(x + swing, 0.75, -0.3);
            }
        }
        app.world.get_mut::<Transform>(ears).unwrap().translation = DVec3::new(x - 3.0, 1.7, 0.0);
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("lantern.") {
                println!("{t:5.1} s  {}", c.name);
            }
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
