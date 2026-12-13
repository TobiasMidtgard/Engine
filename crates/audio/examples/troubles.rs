//! A town's troubles, heard from 40 m up (sound only): a house fire put out by the pump crew,
//! a house burning down, a riot the constables break up, sickness in a house.
//!
//! ```text
//! cargo run -p engine_audio --release --example troubles -- [out.wav] [--scene fire|ruin|riot|sick] [--before]
//! ```
//!
//! The game puts a `Trouble` on the building, `Smouldering` on a ruin and a `Responder` on
//! each crew, as Brightsund does. `--before` turns the trouble sounds off.

use std::path::PathBuf;

use engine_audio::{
    Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings, Responder,
    Smouldering, Traffic, Trouble, TroubleKind,
};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let scene = args
        .iter()
        .position(|a| a == "--scene")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .unwrap_or_else(|| "fire".into());
    let out = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--scene"))
        .map(|(_, a)| PathBuf::from(a))
        .unwrap_or_else(|| PathBuf::from("troubles.wav"));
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
        troubles: !before,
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
    let height = if scene == "sick" { 14.0 } else { 40.0 };
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, height, 0.0),
    ));
    let house = app.world.spawn(Transform::from_xyz(18.0, 4.0, 10.0)).id();
    let what = match scene.as_str() {
        "riot" => TroubleKind::Riot,
        "sick" => TroubleKind::Sickness,
        _ => TroubleKind::Fire,
    };
    let crew = match scene.as_str() {
        "fire" => Some(
            app.world
                .spawn((Transform::from_xyz(-130.0, 1.0, 10.0), Traffic::Cart))
                .id(),
        ),
        "riot" => Some(app.world.spawn(Transform::from_xyz(-110.0, 1.0, 10.0)).id()),
        _ => None,
    };
    let secs = 36.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let mut over = false;
    for f in 0..total {
        let t = f as f64 / fps;
        // (level, fought, crew x, crew going, crew working); None: over.
        let state: Option<(f32, bool)> = match scene.as_str() {
            "fire" => {
                if t < 1.0 {
                    None
                } else if t < 16.0 {
                    Some(((0.15 + (t - 1.0) * 0.045).min(0.8) as f32, false))
                } else if t < 32.0 {
                    Some(((0.8 - (t - 16.0) * 0.05).max(0.02) as f32, true))
                } else {
                    None
                }
            }
            "ruin" => {
                if t < 1.0 {
                    None
                } else if t < 20.0 {
                    Some(((0.3 + (t - 1.0) * 0.04).min(1.0) as f32, false))
                } else {
                    None
                }
            }
            "riot" => {
                if t < 1.0 {
                    None
                } else if t < 15.0 {
                    Some(((0.5 + (t - 1.0) * 0.03).min(0.9) as f32, false))
                } else if t < 31.0 {
                    Some(((0.9 - (t - 15.0) * 0.045).max(0.1) as f32, true))
                } else {
                    None
                }
            }
            _ => {
                if t < 1.0 || t >= 26.0 {
                    None
                } else {
                    Some((0.7, false))
                }
            }
        };
        match state {
            Some((level, fought)) => {
                app.world.entity_mut(house).insert(Trouble {
                    what,
                    level,
                    fought,
                });
            }
            None if t >= 1.0 && !over => {
                over = true;
                app.world.entity_mut(house).remove::<Trouble>();
                if scene == "ruin" {
                    app.world.entity_mut(house).insert(Smouldering);
                }
            }
            None => {}
        }
        if let Some(c) = crew {
            // Out from the station at t 4 s, there at 15 s, home again once it is over.
            let arrive = 15.0;
            let x = if t < 4.0 {
                -130.0
            } else if t < arrive {
                -130.0 + (t - 4.0) / (arrive - 4.0) * 140.0
            } else {
                10.0
            };
            let done = over;
            app.world.entity_mut(c).insert(Responder {
                what,
                going: (4.0..arrive).contains(&t),
                working: t >= arrive && !done,
            });
            app.world.get_mut::<Transform>(c).unwrap().translation = DVec3::new(x, 1.0, 10.0);
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("trouble") || c.name.starts_with("traffic") {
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
