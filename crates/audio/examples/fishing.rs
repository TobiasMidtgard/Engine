//! The player fishing (sound only): a still lake shore on a summer evening, the camera 3 m
//! behind the angler. A cast at 1 s, the float lands 9 m out; a bite at 8 s and a fight from
//! 9 s (reeling in spells, the fish running twice) until a 2.4 kg fish is landed at 23 s. A
//! second cast at 27 s, a bite at 31 s, a big fish that runs and runs, and the line snaps at
//! 38 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example fishing -- [out.wav] [--before]
//! ```
//!
//! The moments are what the RPG's fishing sends: triggers `cast` and `bite`, the float's
//! `WaterSplash`, params `reel`, `fish_run` and `line_strain` through the fight, story events
//! `fish_caught` and `fish_lost`. `--before` is as it was: only the lake and the evening.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{StoryEvent, WaterQuery, WaterSample, WaterSplash, WeatherState, WorldPlugin};

/// A lake beyond z -2 m, its surface 0.4 m below the bank.
struct Lake;

impl WaterQuery for Lake {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        (p.z < -2.0).then_some(WaterSample {
            surface_height: -0.4,
            depth: 2.0,
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

/// The fight's params at `t` s: (reel, fish_run, line_strain).
fn fight(t: f64) -> Option<(f32, f32, f32)> {
    let on = |a: f64, b: f64| (a..b).contains(&t);
    if on(9.0, 22.8) {
        let run = on(12.0, 14.0) || on(17.5, 19.0);
        let reel = !run && ((t - 9.0) % 3.2) < 2.2;
        let strain = if run {
            0.85
        } else if reel {
            0.5
        } else {
            0.3
        };
        Some((f32::from(u8::from(reel)), f32::from(u8::from(run)), strain))
    } else if on(32.0, 38.0) {
        let run = on(33.0, 35.5) || on(36.5, 38.0);
        let reel = !run;
        Some((
            f32::from(u8::from(reel)),
            f32::from(u8::from(run)),
            if run { 0.95 } else { 0.7 },
        ))
    } else {
        None
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("fishing.wav"));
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
        angling: !before,
        bells: false,
        woods: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_world::Water(std::sync::Arc::new(Lake)));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 19.0;
        w.sun_direction = Vec3::new(-0.7, 0.15, 0.3).normalize();
        w.wind = Vec3::new(0.3, 0.0, 0.1);
    }
    // The angler on the bank facing the lake (-Z).
    let angler = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -1.0),
        ))
        .id();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 2.0)));
    let secs = 42.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let float = DVec3::new(0.0, -0.4, -10.0);
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        if !before {
            for (when, name) in [(1.0, "cast"), (8.0, "bite"), (27.0, "cast"), (31.0, "bite")] {
                if at(when) {
                    app.world.write_message(AnimationTrigger {
                        entity: angler,
                        name: name.into(),
                    });
                }
            }
            // The float lands, and goes under at a bite.
            for (when, v) in [(2.1, -3.0), (8.0, -1.0), (28.1, -3.0), (31.0, -1.0)] {
                if at(when) {
                    app.world.write_message(WaterSplash {
                        position: float,
                        velocity: Vec3::new(0.0, v, 0.0),
                        radius: 0.05,
                        mass_kg: 0.02,
                        source: Some(angler),
                    });
                }
            }
            for (when, kind, kg) in [(23.0, "fish_caught", 2.4), (38.0, "fish_lost", 6.0)] {
                if at(when) {
                    app.world.write_message(StoryEvent {
                        kind: kind.into(),
                        actor: Some(angler),
                        target: None,
                        item: "pike".into(),
                        place: String::new(),
                        amount: kg,
                    });
                }
            }
            let (reel, run, strain) = fight(t).unwrap_or((0.0, 0.0, 0.0));
            let mut p = app.world.get_mut::<AnimationParams>(angler).unwrap();
            p.set("reel", reel);
            p.set("fish_run", run);
            p.set("line_strain", strain);
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("angling") || c.name.starts_with("water"))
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
