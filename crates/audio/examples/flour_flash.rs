//! A flour sack flashing in a burning mill (sound only): you stand 10 m off as the room burns;
//! at 3 s a 25 kg sack bursts in the flames and its dust cloud flashes to a fireball, as the
//! fire module sends it (the story word `flour_flash` and the blast's `WorldImpulse`).
//!
//! ```text
//! cargo run -p engine_audio --release --example flour_flash -- [out.wav] [--before]
//! ```
//!
//! `--before`: only the blast, heard as an explosion (as before this round).

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{BurnState, Combustible, StoryEvent, WorldImpulse, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("flour_flash.wav"));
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
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    // The mill's stores burning.
    for k in 0..3 {
        app.world.spawn((
            Combustible {
                state: BurnState::Burning,
                fuel_kg: 40.0,
                temperature_c: 700.0,
                ..Default::default()
            },
            Transform::from_xyz(-1.5 + 1.5 * k as f64, 0.5, -10.0),
        ));
    }
    let sack = app.world.spawn(Transform::from_xyz(0.5, 0.4, -9.0)).id();
    let secs = 9.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        if (t - 3.0).abs() < 0.5 / fps {
            let kg = 25.0f32;
            if !before {
                app.world.write_message(StoryEvent {
                    kind: "flour_flash".into(),
                    target: Some(sack),
                    amount: kg as f64,
                    ..Default::default()
                });
            }
            let r = (kg * 0.3 / 0.5 * 8.0 * 3.0 / (4.0 * std::f32::consts::PI)).cbrt();
            app.world.write_message(WorldImpulse {
                center: DVec3::new(0.5, 0.8, -9.0),
                radius: r * 1.6,
                strength: 8.0 + r * 2.0,
                energy_j: kg * 0.3 * 1.5e7 * 0.002,
                heat_c: 900.0,
                source: Some(sack),
            });
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("blaze.") || c.name.contains("explo") {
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
