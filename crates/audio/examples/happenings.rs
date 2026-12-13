//! A harbour town at work, as heard from the strategy camera's ears (sound only): a house is
//! put up, a road laid, a warehouse built, an old shed pulled down, a schooner moors, a steamer
//! casts off, a barque is launched from the yard and a dreadnought comes in.
//!
//! ```text
//! cargo run -p engine_audio --release --example happenings -- [out.wav] [--secs N] [--only K]
//! ```
//!
//! Each moment is an `engine_audio::Happening` as Brightsund writes them.

use std::path::PathBuf;

use engine_audio::{
    Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings, Happen, Happening,
};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .and_then(|s| s.parse::<f32>().ok())
    };
    let secs = value("--secs").unwrap_or(46.0);
    let only = value("--only").map(|k| k as usize);
    let out = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || !args[i - 1].starts_with("--")))
        .map(|(_, a)| PathBuf::from(a))
        .unwrap_or_else(|| PathBuf::from("happenings.wav"));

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
        traffic: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    // Ears partway down the camera's view, 30 m over the quay.
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 30.0, 0.0),
    ));
    let steam = |length_m| Happen::CastOff {
        steam: true,
        length_m,
    };
    // (when, where, what)
    let moments: Vec<(f64, DVec3, Happen)> = vec![
        (
            0.5,
            DVec3::new(-25.0, 0.0, -20.0),
            Happen::Built { size_m: 8.0 },
        ),
        (5.5, DVec3::new(10.0, 0.0, -15.0), Happen::Paved),
        (
            8.5,
            DVec3::new(35.0, 0.0, -30.0),
            Happen::Built { size_m: 16.0 },
        ),
        (
            13.5,
            DVec3::new(-30.0, 0.0, 10.0),
            Happen::Demolished { size_m: 12.0 },
        ),
        (
            18.5,
            DVec3::new(20.0, 0.0, 35.0),
            Happen::Moored {
                steam: false,
                length_m: 30.0,
            },
        ),
        (23.5, DVec3::new(-60.0, 0.0, 70.0), steam(56.0)),
        (
            30.0,
            DVec3::new(90.0, 0.0, 60.0),
            Happen::Launched { length_m: 44.0 },
        ),
        (
            38.0,
            DVec3::new(-150.0, 0.0, 180.0),
            Happen::Moored {
                steam: true,
                length_m: 150.0,
            },
        ),
    ];

    let total = (secs * fps as f32) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs + 1.0)
        .expect("start recording");
    let mut next = 0;
    for f in 0..total {
        let t = f as f64 / fps;
        while next < moments.len() && moments[next].0 <= t {
            let (_, at, what) = moments[next];
            if only.is_none_or(|o| o == next) {
                app.world
                    .resource_mut::<Messages<Happening>>()
                    .write(Happening { at, what });
            }
            next += 1;
        }
        app.update();
        let msgs = app.world.resource::<Messages<engine_audio::AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("happen") {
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
