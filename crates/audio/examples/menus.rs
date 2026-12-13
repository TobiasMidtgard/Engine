//! A minute of a city builder's menus (sound only): the pointer runs along the build bar, a
//! tab is turned, a building card opens, a slider is stepped, a building is paid for, notices
//! come in, a crate is dragged to a slot, a ship is ordered.
//!
//! ```text
//! cargo run -p engine_audio --release --example menus -- [out.wav] [--only NAME]
//! ```
//!
//! Each is an `engine_audio::UiSound` as Brightsund sends them. `--only click` (or any name
//! after `ui.`) keeps one kind.

use std::path::PathBuf;

use engine_audio::{Audio, AudioOutput, AudioPlugin, AudioSettings, Tone, UiSound};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;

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
        .unwrap_or_else(|| PathBuf::from("menus.wav"));

    use UiSound::*;
    let mut moments: Vec<(f64, UiSound)> = Vec::new();
    let mut at = |t: f64, u: UiSound| moments.push((t, u));
    // The pointer runs along the build bar.
    for k in 0..6 {
        at(0.5 + k as f64 * 0.16, Hover);
    }
    at(1.6, Click { alt: false });
    at(2.4, Tab);
    at(3.0, Tab);
    // A building card opens; its workforce is stepped up.
    at(4.0, Open);
    for k in 0..4 {
        at(5.0 + k as f64 * 0.22, Adjust);
    }
    at(6.4, Click { alt: true });
    at(7.3, Close);
    // A house is placed and paid for; the island grows.
    at(8.6, Coins { amount: 40.0 });
    at(10.0, Notify(Tone::Good));
    at(12.0, Notify(Tone::Info));
    // Not enough coins.
    at(14.0, Click { alt: false });
    at(14.05, Notify(Tone::Bad));
    // A crate dragged to a ship's hold, another put back.
    at(16.0, Pick);
    at(16.8, Drop);
    at(17.6, Pick);
    at(18.3, Cancel);
    at(19.5, Notify(Tone::Warn));
    // A ship ordered at the yard; a rare find.
    at(21.5, Click { alt: false });
    at(21.6, Coins { amount: 4_000.0 });
    at(23.5, Notify(Tone::Loot));
    let secs = 26.0;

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
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    moments.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut next = 0;
    for f in 0..total {
        let t = f as f64 / fps;
        while next < moments.len() && moments[next].0 <= t {
            let u = moments[next].1;
            next += 1;
            let name = format!("{u:?}").to_lowercase();
            if only.as_ref().is_some_and(|o| !name.starts_with(o.as_str())) {
                continue;
            }
            app.world.write_message(u);
        }
        app.update();
        let msgs = app.world.resource::<Messages<engine_audio::AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("ui.") {
                println!("{t:5.2} s  {}", c.name);
            }
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
