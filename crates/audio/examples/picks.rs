//! Picking buildings in a city builder (sound only): from the strategy camera high over the
//! town, the player clicks a woodcutter's, the sawmill, a fishery, the bakery, a sheep farm,
//! the weaver's, the windmill, the shipyard, the market, the tavern and the chapel, and each
//! trade is heard close up for a moment.
//!
//! ```text
//! cargo run -p engine_audio --release --example picks -- [out.wav]
//! ```
//!
//! Each pick is an `engine_audio::Inspect` as Brightsund sends it.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings, Inspect};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{Building, BuildingUse, WorldPlugin};

fn main() {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("picks.wav"));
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
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    // High over the town: the streets are a murmur from here.
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 300.0, 0.0),
    ));
    let names = [
        ("Woodcutter's Hut", BuildingUse::Workshop),
        ("Sawmill", BuildingUse::Workshop),
        ("Fishery", BuildingUse::Workshop),
        ("Bakery", BuildingUse::Workshop),
        ("Sheep Farm", BuildingUse::Farm),
        ("Weaver", BuildingUse::Workshop),
        ("Windmill", BuildingUse::Workshop),
        ("Shipyard", BuildingUse::Workshop),
        ("Market", BuildingUse::Shop),
        ("Tavern", BuildingUse::Tavern),
        ("Chapel", BuildingUse::Shrine),
    ];
    let mut picks = Vec::new();
    for (k, (name, use_)) in names.iter().enumerate() {
        let e = app
            .world
            .spawn((
                Building {
                    name: (*name).into(),
                    use_: use_.clone(),
                    ..Default::default()
                },
                Transform::from_xyz(k as f64 * 30.0 - 150.0, 0.0, 40.0),
            ))
            .id();
        picks.push(e);
    }
    let gap = 3.6;
    let secs = 1.0 + gap * picks.len() as f64;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let mut next = 0;
    for f in 0..total {
        let t = f as f64 / fps;
        if next < picks.len() && t >= 0.5 + gap * next as f64 {
            app.world.write_message(Inspect {
                building: picks[next],
            });
            next += 1;
        }
        app.update();
        let msgs = app.world.resource::<Messages<engine_audio::AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("inspect") {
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
