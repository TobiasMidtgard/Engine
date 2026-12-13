//! Over the city's high road, as heard (sound only). The listener rides 3 m behind the
//! runner, as a third-person camera does:
//!
//! * 0 to 6 s: up a ladder to a scaffold (param `ladder`, a rung every 0.3 m), off the top
//!   (`ladder_exit`).
//! * 7 to 13 s: onto a zip line (`zip_grab`, param `zipline`) down across the lane, picking up
//!   speed to 15 m/s, letting go over a roof (`zip_release`) and landing.
//! * 14 to 17 s: shimmying along a ledge, hop by hop (`ledge_hop`).
//! * 18 s: round a pole (`pole_grab`, `pole_swing`) and off it.
//! * 21 to 24 s: the grapple out to a tower and reeled in (param `grapple`).
//!
//! `--before`: as until now (the ladder grab, the zip line's grab, the landing and the
//! grapple's shot only).
//!
//! ```text
//! cargo run -p engine_audio --release --example high_road -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{LocomotionState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("high_road.wav"));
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
        nature: false,
        woods: false,
        water: false,
        moorings: false,
        frogs: false,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    let ears = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.8, 3.0)))
        .id();
    let runner = app
        .world
        .spawn((
            LocomotionState::default(),
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, 0.0),
        ))
        .id();
    let new = |n: &str| {
        matches!(
            n,
            "ladder_exit" | "zip_release" | "ledge_hop" | "pole_grab" | "pole_swing"
        )
    };
    let mut moves: Vec<(f64, &str)> = vec![(0.2, "ladder_grab"), (6.0, "ladder_exit")];
    moves.push((7.0, "zip_grab"));
    moves.push((12.6, "zip_release"));
    moves.push((13.2, "land"));
    for k in 0..4 {
        moves.push((14.0 + k as f64 * 0.8, "ledge_hop"));
    }
    moves.push((18.0, "pole_grab"));
    moves.push((18.5, "pole_swing"));
    moves.push((19.4, "let_go"));
    moves.push((20.0, "land"));
    moves.push((21.0, "grapple_fire"));
    moves.push((21.4, "grapple_hit"));
    moves.push((24.0, "grapple_release"));
    let secs = 26.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let mut next = 0;
    let mut pos = DVec3::ZERO;
    for f in 0..total {
        let t = f as f64 / fps;
        let ladder = (0.2..6.0).contains(&t);
        let zip = (7.0..12.6).contains(&t);
        let reel = (21.4..24.0).contains(&t);
        let v = if ladder {
            Vec3::new(0.0, 0.8, 0.0)
        } else if zip {
            Vec3::new(2.0 + 13.0 * ((t - 7.0) / 5.6) as f32, -1.5, 0.0)
        } else if reel {
            Vec3::new(12.0, 3.0, 0.0)
        } else {
            Vec3::new(1.0, 0.0, 0.0)
        };
        pos += v.as_dvec3() / fps;
        {
            let mut p = app.world.get_mut::<AnimationParams>(runner).unwrap();
            let on = |b: bool| if b && !before { 1.0 } else { 0.0 };
            p.set("ladder", on(ladder));
            p.set("zipline", on(zip));
            p.set("grapple", on(reel));
        }
        app.world
            .get_mut::<LocomotionState>(runner)
            .unwrap()
            .velocity = v;
        app.world.get_mut::<Transform>(runner).unwrap().translation = pos;
        app.world.get_mut::<Transform>(ears).unwrap().translation = pos + DVec3::new(0.0, 1.8, 3.0);
        while next < moves.len() && moves[next].0 <= t {
            let name = moves[next].1;
            if !(before && new(name)) {
                app.world.write_message(AnimationTrigger {
                    entity: runner,
                    name: name.into(),
                });
            }
            next += 1;
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("move.") && c.name != "move.rung" {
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
