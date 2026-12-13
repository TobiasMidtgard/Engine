//! Goods carried by hand (sound only). You stand on the quay by the warehouse door while a
//! docker brings the barge's cargo up past you, one load at a time: a crate at 0 s, a sack
//! at 11 s, a keg at 22 s. Each is lifted off the pile (trigger `lift_load`, then params
//! `carry_load` and `carry_crate` / `carry_sack` / `carry_barrel`), carried 7 m past you and
//! set down on the warehouse pile (trigger `set_down_load`); the carry params are up from the
//! lift to the end of the set-down, as NPC AI sets them. `--before`: without the hauling
//! sounds.
//!
//! ```text
//! cargo run -p engine_audio --release --example haul -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationParams, AnimationTrigger};

const LOADS: [&str; 3] = ["carry_crate", "carry_sack", "carry_barrel"];
/// Each load's turn, s.
const TURN_S: f64 = 11.0;
const LIFT_S: f64 = 1.6;
const SET_DOWN_S: f64 = 1.3;
const WALK_MS: f64 = 1.2;
const CARRY_M: f64 = 7.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("haul.wav"));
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
        hauling: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.7, 0.0).looking_at(DVec3::new(0.0, 1.7, 3.0), Vec3::Y),
    ));
    // The docker: from the barge's pile (x = -3.5) to the warehouse pile (x = 3.5), 2.5 m in
    // front of you.
    let docker = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(-3.5, 0.0, 2.5),
        ))
        .id();
    let secs = 34.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let carry_s = CARRY_M / WALK_MS;
    for f in 0..total {
        let t = f as f64 / fps;
        let k = (t / TURN_S) as usize;
        let u = t - k as f64 * TURN_S;
        let x;
        let mut held = false;
        let mut trigger = None;
        let turn_f = (TURN_S * fps) as usize;
        let first = f % turn_f == 0;
        let set_f = ((LIFT_S + carry_s) * fps).ceil() as usize;
        if u < LIFT_S {
            // Its carry params are up from the lift itself (NPC AI's hauling).
            held = true;
            x = -3.5;
            if first {
                trigger = Some("lift_load");
            }
        } else if u < LIFT_S + carry_s {
            held = true;
            x = -3.5 + (u - LIFT_S) * WALK_MS;
        } else if u < LIFT_S + carry_s + SET_DOWN_S {
            held = true;
            x = 3.5;
            if f % turn_f == set_f {
                trigger = Some("set_down_load");
            }
        } else {
            // Back for the next, quickly.
            let back =
                (u - LIFT_S - carry_s - SET_DOWN_S) / (TURN_S - LIFT_S - carry_s - SET_DOWN_S);
            x = 3.5 - 7.0 * back.min(1.0);
        }
        app.world.get_mut::<Transform>(docker).unwrap().translation = DVec3::new(x, 0.0, 2.5);
        {
            let mut p = app.world.get_mut::<AnimationParams>(docker).unwrap();
            p.set("carry_load", if held { 1.0 } else { 0.0 });
            for (j, name) in LOADS.iter().enumerate() {
                p.set(name, if held && j == k % 3 { 1.0 } else { 0.0 });
            }
        }
        if let Some(name) = trigger {
            app.world.write_message(AnimationTrigger {
                entity: docker,
                name: name.into(),
            });
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("haul.") {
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
