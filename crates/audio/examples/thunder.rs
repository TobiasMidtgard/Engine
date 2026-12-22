//! Thunder from lightning at four distances (sound only). You stand in an open field in a
//! calm, dry spell between showers: a bolt strikes the ground 700 m off, then one 2.5 km off,
//! one 6.5 km off, and last a flash that stays in the clouds 3 km up the valley.
//!
//! ```text
//! cargo run -p engine_audio --release --example thunder -- [out.wav]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{LightningStrike, WorldPlugin};

const SECS: f64 = 68.0;

fn main() {
    let out = std::env::args()
        .skip(1)
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("thunder.wav"));
    let fps = 30.0;
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / fps,
        });
    app.insert_resource(AudioSettings {
        output: AudioOutput::Offline,
        nature: false,
        town: false,
        woods: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, SECS as f32 + 1.0)
        .expect("start recording");
    // (when, where the channel leaves the cloud, where it ends, kA, to the ground)
    let bolts = [
        (
            1.0,
            DVec3::new(500.0, 2_600.0, -300.0),
            DVec3::new(600.0, 0.0, -360.0),
            35.0,
            true,
        ),
        (
            13.0,
            DVec3::new(-1_900.0, 3_000.0, -1_400.0),
            DVec3::new(-2_100.0, 0.0, -1_300.0),
            30.0,
            true,
        ),
        (
            29.0,
            DVec3::new(5_200.0, 3_200.0, 3_600.0),
            DVec3::new(5_300.0, 0.0, 3_900.0),
            45.0,
            true,
        ),
        (
            47.0,
            DVec3::new(-2_400.0, 3_400.0, 1_200.0),
            DVec3::new(-3_600.0, 3_100.0, 1_900.0),
            25.0,
            false,
        ),
    ];
    let total = (SECS * fps) as usize;
    for f in 0..total {
        let t = f as f64 / fps;
        for (k, (at, from, to, ka, ground)) in bolts.iter().enumerate() {
            if t >= *at && t - 1.0 / fps < *at {
                println!("{t:5.1} s  bolt {} m off", to.length().round());
                app.world.write_message(LightningStrike {
                    from: *from,
                    to: *to,
                    peak_current_ka: *ka,
                    cloud_to_ground: *ground,
                    seed: 0x7417 + k as u64 * 977,
                });
            }
        }
        app.update();
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
