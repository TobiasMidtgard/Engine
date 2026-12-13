//! Climbing faces and walking lines, as heard (sound only). The listener rides 3 m behind the
//! climber, as a third-person camera does:
//!
//! * 0 to 10 s: up a frozen waterfall with two ice axes, pick, foot, foot (triggers `pick`,
//!   `crampon`).
//! * 10 to 19 s: on up a rock face hold by hold, one limb at a time (`hold`, `foothold`).
//! * 19 to 27 s: across a tightrope slung between two masts (`line_step`, nothing solid
//!   underfoot: a rope), then stepping off onto a crow's nest (`step_down`).
//! * 32 s: a swing on a bar let go at just the right moment (`perfect`).
//!
//! `--before`: these moves without their new sounds (as until now: nothing at all).
//!
//! ```text
//! cargo run -p engine_audio --release --example climb -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationTrigger;
use engine_world::{LocomotionState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("climb.wav"));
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
        traversal: true,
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
    let climber = app
        .world
        .spawn((
            LocomotionState::default(),
            Transform::from_xyz(0.0, 0.0, 0.0),
        ))
        .id();
    // The moves, each at its time.
    let mut moves: Vec<(f64, &str)> = Vec::new();
    // Ice: pick, foot, foot, every 1.7 s, the axes alternating.
    let mut t = 0.4;
    while t < 9.5 {
        moves.push((t, "pick"));
        moves.push((t + 0.6, "crampon"));
        moves.push((t + 1.0, "crampon"));
        t += 1.7;
    }
    // Rock: a hand, then a foot, a limb at a time.
    let mut t = 10.5;
    let mut hand = true;
    while t < 18.8 {
        moves.push((t, if hand { "hold" } else { "foothold" }));
        hand = !hand;
        t += if hand { 0.9 } else { 0.6 };
    }
    // The tightrope: carefully, a step every 0.55 m at 1.3 m/s.
    let mut t = 19.5;
    while t < 26.5 {
        moves.push((t, "line_step"));
        t += 0.42;
    }
    moves.push((26.8, "step_down"));
    moves.push((32.0, "bar_grab"));
    moves.push((33.2, "perfect"));
    moves.push((34.2, "land"));
    let secs = 36.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let mut next = 0;
    for f in 0..total {
        let t = f as f64 / fps;
        // Climbing up (ice and rock), then across.
        let y = (t.min(19.0) * 0.5).min(9.5);
        let x = (t - 19.0).clamp(0.0, 16.0) * 1.3;
        app.world.get_mut::<Transform>(climber).unwrap().translation = DVec3::new(x, y, 0.0);
        app.world.get_mut::<Transform>(ears).unwrap().translation = DVec3::new(x, y + 1.8, 3.0);
        while next < moves.len() && moves[next].0 <= t {
            let name = moves[next].1;
            let new = matches!(
                name,
                "pick" | "crampon" | "hold" | "foothold" | "line_step" | "step_down" | "perfect"
            );
            if !(before && new) {
                app.world.write_message(AnimationTrigger {
                    entity: climber,
                    name: name.into(),
                });
            }
            next += 1;
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("move.") && !c.name.ends_with("line") {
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
