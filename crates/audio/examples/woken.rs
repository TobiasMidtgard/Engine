//! Woken sleeping rough (sound only): a night in the open by a dying campfire. At 2 s the
//! sleeper is woken by robbers creeping up (a stick snaps), at 14 s by wolves: each time a
//! sharp breath, the blanket thrown off, scrambling up and the blade drawn. `--before`:
//! without it (the night only).
//!
//! ```text
//! cargo run -p engine_audio --release --example woken -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::Vec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{BurnState, Combustible, GameClock, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("woken.wav"));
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
        bells: false,
        daze: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    if let Some(mut c) = app.world.get_resource_mut::<GameClock>() {
        c.set_hour(2.5);
    }
    {
        // Deep night: owls, not birdsong.
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 2.5;
        w.sun_direction = Vec3::new(0.2, -0.6, -0.7).normalize();
        w.precipitation_mm_h = 0.0;
        w.wind = Vec3::new(1.5, 0.0, 0.5);
    }
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let player = app.world.spawn(Transform::from_xyz(0.0, 0.3, -3.0)).id();
    app.world.spawn((
        Combustible {
            fuel_kg: 3.0,
            state: BurnState::Burning,
            ..Default::default()
        },
        Transform::from_xyz(2.0, 0.2, -4.0),
    ));
    let secs = 26.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        for (at, by, slept) in [(2.0, "bandits", 3.5), (14.0, "wolves", 5.0)] {
            if (t - at).abs() < 0.5 / fps {
                app.world.write_message(StoryEvent {
                    kind: "woken".into(),
                    actor: Some(player),
                    item: by.into(),
                    amount: slept,
                    ..Default::default()
                });
            }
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
