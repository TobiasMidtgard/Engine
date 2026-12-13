//! A fisher rows out, fishes and starts back, heard from the landing, and a child skips stones
//! from the bank (sound only).
//!
//! ```text
//! cargo run -p engine_audio --release --example boats -- [out.wav] [--before]
//! ```
//!
//! The fisher is a body with the animation params `row` and `fish` and the trigger `reel`, and
//! a landed fish is the story event `catch`, as the NPC module sends them. `--before` turns
//! the boat sounds off.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{StoryEvent, WaterQuery, WaterSample, WorldPlugin};

/// A lake beyond the landing (z past 2 m), its surface at 0.
struct Lake;

impl WaterQuery for Lake {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        (p.z > 2.0).then_some(WaterSample {
            surface_height: 0.0,
            depth: 3.0,
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("boats.wav"));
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
        boats: !before,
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
    app.insert_resource(engine_world::Water(std::sync::Arc::new(Lake)));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let fisher = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(1.0, 0.5, 3.0),
        ))
        .id();
    // A child on the bank skipping stones out over the lake.
    let skipper = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(-4.0, 1.2, 1.5).looking_at(DVec3::new(-4.0, 1.2, 20.0), Vec3::Y),
        ))
        .id();
    let secs = 36.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let mut told = [false; 3];
    let mut thrown = [false; 2];
    for f in 0..total {
        let t = f as f64 / fps;
        // Rows out 1..17 s (3 m to 25 m off), fishes 17..31 s, starts back from 31 s.
        let (row, fish, z) = if t < 1.0 {
            (false, false, 3.0)
        } else if t < 17.0 {
            (true, false, 3.0 + (t - 1.0) / 16.0 * 22.0)
        } else if t < 31.0 {
            (false, true, 25.0)
        } else {
            (true, false, 25.0 - (t - 31.0) / 16.0 * 22.0)
        };
        app.world.get_mut::<Transform>(fisher).unwrap().translation = DVec3::new(1.0, 0.5, z);
        {
            let mut p = app.world.get_mut::<AnimationParams>(fisher).unwrap();
            p.set("row", if row { 1.0 } else { 0.0 });
            p.set("fish", if fish { 1.0 } else { 0.0 });
        }
        for (i, (at, n)) in [(29.0, 4.0), (32.5, 6.0)].into_iter().enumerate() {
            if t >= at && !thrown[i] {
                thrown[i] = true;
                app.world.write_message(StoryEvent {
                    kind: "skip".into(),
                    actor: Some(skipper),
                    amount: n,
                    ..Default::default()
                });
            }
        }
        for (k, at) in [20.0, 26.0].into_iter().enumerate() {
            if t >= at && !told[k] {
                told[k] = true;
                app.world.write_message(AnimationTrigger {
                    entity: fisher,
                    name: "reel".into(),
                });
                if k == 1 {
                    app.world.write_message(StoryEvent {
                        kind: "catch".into(),
                        actor: Some(fisher),
                        target: None,
                        item: "fish".into(),
                        place: "boat".into(),
                        amount: 1.0,
                    });
                }
            }
        }
        app.update();
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
