//! Traffic past a harbour, as heard from the quay (sound only): carts trot by on the road
//! behind, a schooner sails past, a biplane flies over, a paddle steamer comes in, and an
//! airship drones across high up.
//!
//! ```text
//! cargo run -p engine_audio --release --example traffic -- [out.wav] [--before] [--secs N]
//! ```
//!
//! Each mover carries `engine_audio::Traffic` as a game puts it on its carts, ships and
//! aircraft; `--before` turns traffic sounds off, as they were until now.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings, Traffic};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let secs: f32 = args
        .iter()
        .position(|a| a == "--secs")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(48.0);
    let out = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--secs"))
        .map(|(_, a)| PathBuf::from(a))
        .unwrap_or_else(|| PathBuf::from("traffic.wav"));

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
        traffic: !before,
        weather_ambience: false,
        water: false,
        nature: false,
        woods: false,
        moorings: false,
        frogs: false,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    // (what, from (s), start, velocity m/s)
    let movers: Vec<(Traffic, f64, DVec3, DVec3)> = vec![
        (
            Traffic::Cart,
            0.0,
            DVec3::new(-50.0, 0.0, -9.0),
            DVec3::new(6.0, 0.0, 0.0),
        ),
        (
            Traffic::Cart,
            5.0,
            DVec3::new(50.0, 0.0, -11.0),
            DVec3::new(-5.0, 0.0, 0.0),
        ),
        (
            Traffic::Cart,
            11.0,
            DVec3::new(-40.0, 0.0, -9.0),
            DVec3::new(2.0, 0.0, 0.0),
        ),
        (
            Traffic::Sail { length_m: 30.0 },
            0.0,
            DVec3::new(-120.0, 0.0, 35.0),
            DVec3::new(6.0, 0.0, 0.0),
        ),
        (
            Traffic::Prop {
                engines: 1,
                span_m: 9.0,
            },
            13.0,
            DVec3::new(-1_100.0, 150.0, 20.0),
            DVec3::new(55.0, 0.0, 0.0),
        ),
        (
            Traffic::Steam {
                length_m: 42.0,
                paddles: true,
            },
            12.0,
            DVec3::new(210.0, 0.0, 55.0),
            DVec3::new(-7.0, 0.0, 0.0),
        ),
        (
            Traffic::Airship { length_m: 96.0 },
            0.0,
            DVec3::new(-300.0, 250.0, -100.0),
            DVec3::new(8.0, 0.0, 0.0),
        ),
    ];
    // TRAFFIC_ONLY=k keeps only the k-th mover (for balancing).
    let only: Option<usize> = std::env::var("TRAFFIC_ONLY")
        .ok()
        .and_then(|v| v.parse().ok());
    let mut spawned: Vec<Option<Entity>> = vec![None; movers.len()];

    let total = (secs * fps as f32) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs + 1.0)
        .expect("start recording");
    let mut said = String::new();
    for f in 0..total {
        let t = f as f64 / fps;
        for (k, (kind, from, start, vel)) in movers.iter().enumerate() {
            if t < *from || only.is_some_and(|o| o != k) {
                continue;
            }
            let at = *start + *vel * (t - from);
            match spawned[k] {
                Some(e) => app.world.get_mut::<Transform>(e).unwrap().translation = at,
                None => {
                    spawned[k] = Some(
                        app.world
                            .spawn((*kind, Transform::from_translation(at)))
                            .id(),
                    )
                }
            }
        }
        app.update();
        let msgs = app.world.resource::<Messages<engine_audio::AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("traffic") && c.name != said {
                println!("{t:5.1} s  {}", c.name);
                said = c.name.clone();
            }
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
