//! A role-playing game's pack, hands and locks (sound only), as the game tells them with
//! `engine_audio::UiSound`:
//!
//! * `pack`: the inventory opened, a sword, coins, a mail shirt, a potion, herbs and a book
//!   taken; the mail put on, the sword drawn and sheathed, a cuirass buckled, a cloak; an
//!   apple eaten, a potion drunk, a wound bound, the book read.
//! * `rise`: a skill, a perk, a level, a rank, standing lost.
//! * `lock`: a locked door tried, then the pick: along the pins, loose springs, the binding
//!   pin, sets, an overset, a snapped pick, and the plug turning.
//! * `crime`: a purse lifted, then being caught.
//!
//! ```text
//! cargo run -p engine_audio --release --example pack -- [out.wav] [--scene pack|rise|lock|crime]
//! ```

use std::path::PathBuf;

use engine_audio::{
    Audio, AudioOutput, AudioPlugin, AudioSettings, Handled, Tone, Tumbler, UiSound,
};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;

fn pack() -> Vec<(f64, UiSound)> {
    use Handled::*;
    use UiSound::*;
    let mut m = vec![(0.5, Open)];
    let mut t = 1.3;
    for h in [Blade, Coins, Mail, Glass, Herb, Book] {
        m.push((t, Take(h)));
        t += 1.1;
    }
    t += 0.4;
    for (u, gap) in [
        (Equip(Mail), 1.6),
        (Equip(Blade), 1.8),
        (Unequip(Blade), 1.6),
        (Equip(Plate), 1.6),
        (Equip(Cloth), 1.6),
        (Equip(Leather), 1.6),
        (Use(Food), 2.4),
        (Use(Glass), 2.4),
        (Use(Cloth), 2.4),
        (Use(Book), 2.2),
    ] {
        m.push((t, u));
        t += gap;
    }
    m.push((t, Close));
    m
}

fn rise() -> Vec<(f64, UiSound)> {
    use UiSound::*;
    vec![
        (0.5, Rise(engine_audio::Rise::Skill)),
        (2.8, Rise(engine_audio::Rise::Perk)),
        (5.8, Rise(engine_audio::Rise::Level)),
        (10.0, Rise(engine_audio::Rise::Rank)),
        (13.5, Rise(engine_audio::Rise::Fall)),
        (16.0, Notify(Tone::Info)),
    ]
}

fn lock() -> Vec<(f64, UiSound)> {
    use Tumbler::*;
    let mut m = vec![(0.4, Rattle), (1.6, Rattle)];
    let mut t = 3.2;
    let mut at = |gap: f64, w: Tumbler| {
        m.push((t, w));
        t += gap;
    };
    // Along the pins, lifting each: two loose, the third binds, gives, sets.
    for w in [Spring, Slide, Spring, Slide, Bind, Give, Set] {
        at(if w == Slide { 0.35 } else { 0.7 }, w);
    }
    at(0.35, Slide);
    at(0.6, Bind);
    at(0.6, Give);
    at(0.9, Set);
    // Too far: every pin drops.
    at(0.4, Slide);
    at(0.5, Bind);
    at(1.4, Drop);
    // The pick snaps on a stiff pin.
    at(0.6, Bind);
    at(1.6, Snap);
    // A new pick, and all three set; the plug turns.
    for _ in 0..3 {
        at(0.35, Slide);
        at(0.55, Bind);
        at(0.5, Give);
        at(0.8, Set);
    }
    at(1.0, Turn);
    m.into_iter().map(|(t, w)| (t, UiSound::Lock(w))).collect()
}

fn crime() -> Vec<(f64, UiSound)> {
    use UiSound::*;
    vec![
        (0.5, Take(Handled::Coins)),
        (0.6, Crime { seen: false }),
        (3.5, Crime { seen: true }),
        (3.6, Notify(Tone::Bad)),
    ]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let scene = args
        .iter()
        .position(|a| a == "--scene")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .unwrap_or_else(|| "pack".into());
    let out = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--scene"))
        .map(|(_, a)| PathBuf::from(a))
        .unwrap_or_else(|| PathBuf::from(format!("{scene}.wav")));
    let mut moments = match scene.as_str() {
        "rise" => rise(),
        "lock" => lock(),
        "crime" => crime(),
        _ => pack(),
    };
    moments.sort_by(|a, b| a.0.total_cmp(&b.0));
    let secs = moments.last().map_or(5.0, |m| m.0) + 3.5;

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
    let mut next = 0;
    for f in 0..total {
        let t = f as f64 / fps;
        while next < moments.len() && moments[next].0 <= t {
            app.world.write_message(moments[next].1);
            next += 1;
        }
        app.update();
        let msgs = app.world.resource::<Messages<engine_audio::AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("ui") {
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
