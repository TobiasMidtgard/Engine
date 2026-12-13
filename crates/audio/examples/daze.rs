//! Going down (sound only): by a campfire in the open country, birds about, the player is
//! beaten at 3 s (robbed: they come to by the road, feeling for the purse that is gone). The world drains away under ringing ears
//! and a slowing heart, and comes back with a breath. `--death`: they die instead. `--before`:
//! without the daze (only the fall).
//!
//! ```text
//! cargo run -p engine_audio --release --example daze -- [out.wav] [--death] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{BurnState, Combustible, GameClock, StoryEvent, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let death = args.iter().any(|a| a == "--death");
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("daze.wav"));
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
        moorings: false,
        frogs: false,
        bells: false,
        daze: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    if let Some(mut c) = app.world.get_resource_mut::<GameClock>() {
        c.set_hour(10.0);
    }
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let player = app.world.spawn(Transform::from_xyz(0.0, 1.0, -3.0)).id();
    app.world.spawn((
        Combustible {
            fuel_kg: 12.0,
            state: BurnState::Burning,
            ..Default::default()
        },
        Transform::from_xyz(2.5, 0.3, -4.0),
    ));
    let secs = 16.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        if (t - 3.0).abs() < 0.5 / fps {
            app.world.write_message(StoryEvent {
                kind: "defeated".into(),
                target: Some(player),
                item: if death {
                    "outcome.death"
                } else {
                    "outcome.robbed"
                }
                .into(),
                ..Default::default()
            });
        }
        // Robbed while down: told as they wake, still in the dark.
        if !death && (t - 7.8).abs() < 0.5 / fps {
            app.world.write_message(StoryEvent {
                kind: "robbed".into(),
                target: Some(player),
                amount: 40.0,
                ..Default::default()
            });
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("daze.") {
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
