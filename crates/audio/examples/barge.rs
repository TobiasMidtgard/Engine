//! A barge at the quay (sound only). You stand on the quay by the landing. At 2 s a laden
//! barge comes in and ties up alongside, 3 m off (an entity named `barge`, as NPC AI's
//! hauling spawns it); it lies there until 24 s, when it casts off (the entity goes).
//! `--before`: without the barge sounds.
//!
//! ```text
//! cargo run -p engine_audio --release --example barge -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;

const IN_S: f64 = 2.0;
const OFF_S: f64 = 24.0;
const END_S: f64 = 33.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("barge.wav"));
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
        barges: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.7, 0.0).looking_at(DVec3::new(0.0, 1.7, 3.0), Vec3::Y),
    ));
    let total = (END_S * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, END_S as f32 + 1.0)
        .expect("start recording");
    let mut barge = None;
    for f in 0..total {
        let t = f as f64 / fps;
        if f == (IN_S * fps) as usize {
            // Its deck 0.55 m under the quay, its middle 2.3 m out from the edge.
            barge = Some(
                app.world
                    .spawn((Name::new("barge"), Transform::from_xyz(0.5, -0.85, 3.0)))
                    .id(),
            );
        }
        if f == (OFF_S * fps) as usize
            && let Some(b) = barge.take()
        {
            app.world.despawn(b);
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("barge.") {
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
