//! Crafts out of doors (sound only): walking down a street of workshops of a morning, past
//! each craftsperson at work before its door: the spinner at 4 m along (sitting, left), the
//! joiner sawing (11 m, right), the potter at its kick wheel (18 m, left), the cooper driving
//! hoops (25 m, right), the tanner scraping a hide (32 m, left), the net maker mending (39 m,
//! right), the boatwright planing (46 m, left), and at the end the ropemaker's wheel at a door
//! while it walks backward up the street paying out the yarn. The potter sets a pot aside at
//! 16 s, the cooper stands a cask by the wall at 22 s, the boatwright lays a board on its pile
//! at 36 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example trades -- [out.wav] [--before]
//! ```
//!
//! The moments are what NPC AI's crafts send: story events `craft_out` and `craft_made`, the
//! craft's param while it works (`hammer`, `scrape`, `mend`, `throw_pot`, `spin`, `plane`,
//! `saw`, `twist_rope`) and the triggers `lay_out` and `set_aside`. `--before` is as it was:
//! only the cooper heard, and as if at an anvil.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("trades.wav"));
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
        trades: !before,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 10.0;
        w.sun_direction = Vec3::new(0.5, 0.6, 0.3).normalize();
        w.wind = Vec3::new(0.3, 0.0, 0.1);
    }
    // (craft, its param, where along the street, which side)
    let crafts = [
        ("spinner", "spin", -4.0, -1.0),
        ("joiner", "saw", -11.0, 1.0),
        ("potter", "throw_pot", -18.0, -1.0),
        ("cooper", "hammer", -25.0, 1.0),
        ("tanner", "scrape", -32.0, -1.0),
        ("net_maker", "mend", -39.0, 1.0),
        ("boatwright", "plane", -46.0, -1.0),
    ];
    let mut workers = Vec::new();
    for (craft, param, z, side) in crafts {
        let at = DVec3::new(3.0 * side, 0.0, z);
        let e = app
            .world
            .spawn((
                AnimationParams::default(),
                Transform::from_translation(at).looking_at(DVec3::new(0.0, 0.0, z), Vec3::Y),
            ))
            .id();
        workers.push((e, craft, param));
    }
    let rope_from = DVec3::new(2.5, 0.0, -54.0);
    let roper = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_translation(rope_from).looking_at(DVec3::new(2.5, 0.0, -60.0), Vec3::Y),
        ))
        .id();
    workers.push((roper, "ropemaker", "twist_rope"));
    let walk_from = DVec3::new(0.0, 1.7, 4.0);
    let listener = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_translation(walk_from).looking_at(DVec3::new(0.0, 1.7, -60.0), Vec3::Y),
        ))
        .id();
    let secs = 45.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    let find = |name: &str| workers.iter().find(|w| w.1 == name).map(|w| w.0).unwrap();
    let sets = [
        (16.0, find("potter")),
        (22.0, find("cooper")),
        (36.0, find("boatwright")),
    ];
    for i in 0..frames {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        if at(0.2) && !before {
            for (e, craft, _) in &workers {
                app.world.write_message(StoryEvent {
                    kind: "craft_out".into(),
                    actor: Some(*e),
                    item: (*craft).into(),
                    amount: 1.0,
                    ..Default::default()
                });
            }
        }
        if at(0.3) {
            app.world.write_message(AnimationTrigger {
                entity: find("spinner"),
                name: "lay_out".into(),
            });
        }
        for (when, who) in sets {
            if at(when) {
                app.world.write_message(AnimationTrigger {
                    entity: who,
                    name: "set_aside".into(),
                });
            }
        }
        if at(2.0) {
            for (e, _, param) in &workers {
                app.world
                    .get_mut::<AnimationParams>(*e)
                    .unwrap()
                    .set(param, 1.0);
            }
        }
        // The ropemaker walking backward up the street, paying out the yarn.
        app.world.get_mut::<Transform>(roper).unwrap().translation =
            rope_from + DVec3::Z * (t - 2.0).max(0.0) * 0.35;
        // You walking down the street.
        app.world
            .get_mut::<Transform>(listener)
            .unwrap()
            .translation = walk_from - DVec3::Z * t * 1.3;
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| {
                    c.name.starts_with("trade")
                        || c.name.starts_with("work")
                        || c.name.starts_with("laundry")
                        || c.name.starts_with("shop")
                })
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    for (t, name) in &cues {
        println!("{t:6.2}s  {name}");
    }
    println!(
        "wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
