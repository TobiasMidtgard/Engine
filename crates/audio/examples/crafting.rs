//! Making and gathering, one after another, close by (sound only): a sword forged and
//! quenched, a helm, ingots smelted, a brew, a stew, a hide tanned, a jerkin stitched, herbs
//! picked, a kill skinned, ore broken, a taste.
//!
//! ```text
//! cargo run -p engine_audio --release --example crafting -- [out.wav] [--only blade|...]
//! ```
//!
//! Each is a story event (`craft`, `gather`, `taste`) with the item, as the RPG sends them.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{StoryEvent, WorldPlugin};

const WORKS: [(&str, &str, &str); 11] = [
    ("blade", "craft", "arming_sword"),
    ("armour", "craft", "helm"),
    ("smelt", "craft", "steel_ingot"),
    ("brew", "craft", "clarity"),
    ("cook", "craft", "hunters_stew"),
    ("tan", "craft", "heavy_leather"),
    ("leather", "craft", "jerkin"),
    ("herb", "gather", "woundwort"),
    ("skin", "gather", "pelt"),
    ("ore", "gather", "iron_ore"),
    ("taste", "taste", "clarity"),
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let only = args
        .iter()
        .position(|a| a == "--only")
        .and_then(|i| args.get(i + 1))
        .cloned();
    let out = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--only"))
        .map(|(_, a)| PathBuf::from(a))
        .unwrap_or_else(|| PathBuf::from("crafting.wav"));
    let works: Vec<_> = WORKS
        .iter()
        .filter(|w| only.as_deref().is_none_or(|o| o == w.0))
        .collect();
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
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let hands = app.world.spawn(Transform::from_xyz(0.3, 1.1, -0.6)).id();
    let gap = 5.0;
    let secs = works.len() as f64 * gap + 1.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let mut next = 0;
    for f in 0..total {
        let t = f as f64 / fps;
        if next < works.len() && t >= 0.5 + next as f64 * gap {
            let (_, kind, item) = works[next];
            app.world.write_message(StoryEvent {
                kind: (*kind).into(),
                actor: Some(hands),
                item: (*item).into(),
                amount: 1.0,
                ..Default::default()
            });
            next += 1;
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("craft.") {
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
