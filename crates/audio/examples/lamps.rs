//! The lamplighter (sound only). You stand in a lane at nightfall while the lamplighter comes
//! along it with its pole, lighting the three lamp posts on the far side one by one (trigger
//! `light_lamp` as it reaches each, 8 m apart, the middle one 3 m in front of you).
//! `--dawn`: first light, the same round putting them out (`snuff_lamp`). `--before`: without
//! the lamp sounds.
//!
//! ```text
//! cargo run -p engine_audio --release --example lamps -- [out.wav] [--dawn] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{GameClock, SpotKind, UseSpot, WeatherState, WorldPlugin};

const POSTS_X: [f64; 3] = [-8.0, 0.0, 8.0];
const POST_Z: f64 = 3.0;
/// The lamplighter stands this far out from each post, on the lane side.
const STAND_M: f64 = 0.65;
const WALK_MS: f64 = 1.2;
const TEND_S: f64 = 3.4;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let dawn = args.iter().any(|a| a == "--dawn");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("lamps.wav"));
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
        lamps: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    let hour = if dawn { 5.3 } else { 20.1 };
    if let Some(mut c) = app.world.get_resource_mut::<GameClock>() {
        c.set_hour(hour);
    }
    if let Some(mut w) = app.world.get_resource_mut::<WeatherState>() {
        // Dusk or the grey before dawn: the sun just under the hills.
        w.time_of_day_h = hour as f32;
        w.sun_direction = Vec3::new(1.0, -0.12, 0.2).normalize();
    }
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.7, 0.0).looking_at(DVec3::new(0.0, 1.7, 3.0), Vec3::Y),
    ));
    for x in POSTS_X {
        app.world.spawn((
            UseSpot {
                kind: SpotKind::Other("lamp".into()),
                action: "post".into(),
                ..Default::default()
            },
            Transform::from_xyz(x, 0.0, POST_Z),
        ));
    }
    let lane_z = POST_Z - STAND_M;
    let lighter = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(POSTS_X[0] - 3.0, 0.0, lane_z)
                .looking_at(DVec3::new(POSTS_X[0] - 3.0, 0.0, POST_Z), Vec3::Y),
        ))
        .id();
    // When it reaches each post and is done there.
    let mut legs = Vec::new();
    let mut t = 0.0;
    let mut x = POSTS_X[0] - 3.0;
    for px in POSTS_X {
        t += (px - x) / WALK_MS;
        legs.push((t, px));
        t += TEND_S;
        x = px;
    }
    let secs = t + 3.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let name = if dawn { "snuff_lamp" } else { "light_lamp" };
    for f in 0..total {
        let t = f as f64 / fps;
        // Where it is: at a post, or walking to the next.
        let mut x = POSTS_X[0] - 3.0 + t * WALK_MS;
        let mut from = (0.0, POSTS_X[0] - 3.0);
        for &(at, px) in &legs {
            if t >= at {
                from = (at, px);
            }
        }
        if from.0 > 0.0 {
            let u = t - from.0;
            x = if u < TEND_S {
                from.1
            } else {
                from.1 + (u - TEND_S) * WALK_MS
            };
        }
        app.world.get_mut::<Transform>(lighter).unwrap().translation = DVec3::new(x, 0.0, lane_z);
        app.world
            .get_mut::<AnimationParams>(lighter)
            .unwrap()
            .set("lamp_pole", 1.0);
        if legs.iter().any(|&(at, _)| f == (at * fps).ceil() as usize) {
            app.world.write_message(AnimationTrigger {
                entity: lighter,
                name: name.into(),
            });
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("lamp.") {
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
