//! In disguise (sound only): you walk the market square in a guard's coat. At 4 s a watchman
//! looks you over ("Do I know you?"): your heart quickens and you hold your breath. At 10 s a
//! lie talks him round and you breathe out. At 17 s another looks you over, and at 22 s he sees
//! through it: your heart leaps, you gasp, and the sting of being seen.
//!
//! ```text
//! cargo run -p engine_audio --release --example disguise -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::crowd::Crowd;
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
        .unwrap_or_else(|| PathBuf::from("disguise.wav"));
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
        disguise: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    let you = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let watch: Vec<Entity> = (0..2)
        .map(|k| {
            app.world
                .spawn(Transform::from_xyz(3.0, 0.0, -2.0 + 4.0 * k as f64))
                .id()
        })
        .collect();
    // The market about you.
    app.world.spawn((
        Crowd {
            people: 14,
            half_extents: Vec3::new(12.0, 2.0, 10.0),
            gain_db: -4.0,
            ..Default::default()
        },
        Transform::from_xyz(0.0, 0.0, -6.0),
    ));
    let secs = 30.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        let now = |at: f64| (t - at).abs() < 0.5 / fps;
        for (at, kind, who) in [
            (4.0, "suspicious", 0usize),
            (6.0, "suspicious", 0),
            (10.0, "talked_past", 0),
            (17.0, "suspicious", 1),
            (22.0, "unmasked", 1),
        ] {
            if now(at) {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor: Some(you),
                    target: Some(watch[who]),
                    item: "guard".into(),
                    ..Default::default()
                });
            }
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("disguise.") {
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
