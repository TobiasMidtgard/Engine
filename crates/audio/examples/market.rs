//! Market day and the stocks (sound only), from the townsfolk's story events: two sales at a
//! stall beside you, then a man locked in the stocks 6 m off, pelted with eggs, a cabbage, mud
//! and a fish head (one misses), given water, and freed.
//!
//! ```text
//! cargo run -p engine_audio --release --example market -- [out.wav]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{StoryEvent, WorldPlugin};

/// (seconds, kind, item, amount, at the stall rather than the stocks)
const MOMENTS: [(f64, &str, &str, f64, bool); 11] = [
    (0.5, "bought", "bread", 2.0, true),
    (2.5, "bought", "cheese", 6.0, true),
    (5.0, "stocks", "", 2.0, false),
    (7.5, "pelt", "rotten_egg", 1.0, false),
    (9.0, "pelt", "cabbage", 1.0, false),
    (10.5, "pelt", "turnip", 0.0, false),
    (12.0, "pelt", "mud", 1.0, false),
    (13.5, "pelt", "fish_head", 1.0, false),
    (15.0, "pelt", "rotten_egg", 1.0, false),
    (17.5, "water", "", 1.0, false),
    (21.0, "freed", "", 1.0, false),
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("market.wav"));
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
    let buyer = app.world.spawn(Transform::from_xyz(0.8, 1.3, -1.2)).id();
    let stocks = app.world.spawn(Transform::from_xyz(-3.0, 1.0, -5.5)).id();
    let thrower = app.world.spawn(Transform::from_xyz(-1.0, 1.4, -2.5)).id();
    let secs = 24.5;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let mut next = 0;
    for f in 0..total {
        let t = f as f64 / fps;
        while next < MOMENTS.len() && t >= MOMENTS[next].0 {
            let (_, kind, item, amount, stall) = MOMENTS[next];
            app.world.write_message(StoryEvent {
                kind: kind.into(),
                actor: Some(if stall { buyer } else { thrower }),
                target: (!stall).then_some(stocks),
                item: item.into(),
                amount,
                ..Default::default()
            });
            next += 1;
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("market.") || c.name.starts_with("stocks.") {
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
