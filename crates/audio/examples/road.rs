//! The road (sound only): three trips between signposts on a fine day, birds about. Each
//! time the screen darkens for 1.3 s, the party is set down at the far signpost, the dark
//! holds 2.8 s and clears over 1.5 s. The first trip arrives (at 2.3 s), the second is
//! waylaid by robbers (at 11.3 s), the third by wolves (at 20.3 s).
//!
//! ```text
//! cargo run -p engine_audio --release --example road -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{StoryEvent, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("road.wav"));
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
        road: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    let hero = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    app.world
        .spawn((Name::new("Vessa Thorn"), Transform::from_xyz(1.2, 0.0, 1.0)));
    let secs = 29.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let trips = [
        (2.3, "travel", "", 3.5),
        (11.3, "waylaid", "robbers", 2.0),
        (20.3, "waylaid", "wolves", 5.0),
    ];
    for f in 0..total {
        let t = f as f64 / fps;
        for (when, kind, item, hours) in trips {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor: Some(hero),
                    place: "farm".into(),
                    item: item.into(),
                    amount: hours,
                    ..Default::default()
                });
            }
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("road.") {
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
