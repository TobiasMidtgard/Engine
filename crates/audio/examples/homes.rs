//! A home of your own in the RPG (sound only): the old paddock bought, then built stage by
//! stage (footings, frame, roof, door and hearth), each stage's hours passing in a moment.
//! `--furnish`: the house furnished with a bed, a chest, an herb table, a cooking hearth, a
//! weapon rack, a lock and bar and a garden bed.
//!
//! ```text
//! cargo run -p engine_audio --release --example homes -- [out.wav] [--furnish]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{StoryEvent, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let furnish = args.iter().any(|a| a == "--furnish");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("homes.wav"));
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
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    let you = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let plan: Vec<(f64, &str, f64, &str)> = if furnish {
        vec![
            (0.5, "furnished", 0.0, "bed"),
            (4.0, "furnished", 0.0, "chest"),
            (7.0, "furnished", 0.0, "herb_table"),
            (10.5, "furnished", 0.0, "cook_hearth"),
            (14.5, "furnished", 0.0, "weapon_rack"),
            (18.5, "furnished", 0.0, "lock_and_bar"),
            (22.5, "furnished", 0.0, "garden"),
        ]
    } else {
        vec![
            (0.5, "home_bought", 800.0, ""),
            (5.5, "home_built", 1.0, ""),
            (13.5, "home_built", 2.0, ""),
            (21.5, "home_built", 3.0, ""),
            (29.0, "home_standing", 4.0, ""),
        ]
    };
    let secs = if furnish { 26.0 } else { 35.0 };
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        for &(at, kind, amount, item) in &plan {
            if (t - at).abs() < 0.5 / fps {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor: Some(you),
                    place: "old_paddock".into(),
                    item: item.into(),
                    amount,
                    ..Default::default()
                });
            }
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("home.") {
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
