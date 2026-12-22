//! Fires of every size (sound only), ten seconds each: a campfire 4 m away, a bonfire 9 m
//! away, a barn burning 25 m away and a stand of forest ablaze 50 m away. Each is a burning
//! [`Combustible`] of its weight of fuel, heard as a game would hear it (`fires.rs`).
//!
//! ```text
//! cargo run -p engine_audio --release --example fire_sizes -- [out.wav]
//! ```
//!
//! To hear the fires as they were before the recorded beds, empty `assets/audio/fires.json`
//! (`{"files": []}`) and run it again: every fire then falls back to the modelled bed.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{BurnState, Combustible, WorldPlugin};

/// Seconds at each fire.
const STOP_S: f64 = 10.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("fire_sizes.wav"));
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
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    app.insert_resource(engine_audio::recordings::Recordings::with_root(root));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    // (fuel kg, distance m): campfire, bonfire, barn, forest.
    let fires = [(5.0, 4.0), (150.0, 9.0), (4_000.0, 25.0), (40_000.0, 50.0)];
    let ids: Vec<Entity> = fires
        .iter()
        .map(|&(kg, d)| {
            app.world
                .spawn((
                    Combustible {
                        fuel_kg: kg,
                        state: BurnState::Intact,
                        ..Default::default()
                    },
                    Transform::from_xyz(0.0, 0.3, -d),
                ))
                .id()
        })
        .collect();
    let secs = STOP_S * fires.len() as f64;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut at = usize::MAX;
    for f in 0..(secs * fps) as usize {
        let t = f as f64 / fps;
        let k = ((t / STOP_S) as usize).min(fires.len() - 1);
        if k != at {
            at = k;
            println!("{t:5.1} s  {} kg", fires[k].0);
            for (i, e) in ids.iter().enumerate() {
                app.world.get_mut::<Combustible>(*e).unwrap().state = if i == k {
                    BurnState::Burning
                } else {
                    BurnState::Burnt
                };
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
