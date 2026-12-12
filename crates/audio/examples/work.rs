//! A village at work, as heard (sound only): the listener walks down the street from the
//! fields past a smithy, a kitchen, a market stall and into a tavern, past a villager at each
//! hoeing, hammering at the anvil, chopping and stirring the pot, selling, polishing tankards.
//!
//! ```text
//! cargo run -p engine_audio --release --example work -- [out.wav] [--before] [--secs N]
//! ```
//!
//! The villagers are bodies playing the animation params the NPC module sets at each spot
//! ("hoe", "hammer", "chop", "cook", "sell", "serve"); the smith's hammer `strike` and the
//! knife's `chop` clip events are sent on the clips' beats, as the animation module sends
//! them. `--before` turns work sounds off, as they were until now: only the kitchen fire.

use std::path::PathBuf;

use engine_audio::hearths::Hearth;
use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationEvent, AnimationParams};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let secs: f32 = args
        .iter()
        .position(|a| a == "--secs")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(60.0);
    let out = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--secs"))
        .map(|(_, a)| PathBuf::from(a))
        .unwrap_or_else(|| PathBuf::from("work.wav"));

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
        work: !before,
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
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    let ears = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_xyz(-40.0, 1.7, 0.0),
        ))
        .id();
    // Each villager faces the street's far side (−Z) or near side, at their spot.
    let worker = |app: &mut App, x: f64, z: f64, action: &str, face_street: bool| {
        let mut p = AnimationParams::default();
        p.set(action, 1.0);
        let yaw = if face_street {
            0.0
        } else {
            std::f32::consts::PI
        };
        app.world
            .spawn((
                p,
                Transform::from_xyz(x, 0.0, z).with_rotation(Quat::from_rotation_y(yaw)),
            ))
            .id()
    };
    worker(&mut app, -30.0, 9.0, "hoe", true);
    worker(&mut app, -26.0, 12.0, "hoe", true);
    let smith = worker(&mut app, -10.0, -5.0, "hammer", false);
    let kitchen = worker(&mut app, 8.0, 6.0, "chop", true);
    worker(&mut app, 10.5, 6.5, "cook", true);
    app.world
        .spawn((Hearth::FIREPLACE, Transform::from_xyz(10.5, 0.5, 7.4)));
    worker(&mut app, 22.0, -2.5, "sell", false);
    worker(&mut app, 34.0, 2.5, "serve", true);

    let total = (secs * fps as f32) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs + 1.0)
        .expect("start recording");
    // The listener strolls down the street, stopping a while at the smithy and the kitchen.
    let walk = |t: f64| -> f64 {
        let legs = [
            (0.0, -40.0),
            (11.0, -14.0),
            (17.0, -12.0),
            (27.0, 6.0),
            (32.0, 8.0),
        ];
        let speed = 1.4;
        for w in legs.windows(2) {
            let ((t0, x0), (t1, x1)) = (w[0], w[1]);
            if t < t1 {
                return x0 + (x1 - x0) * ((t - t0) / (t1 - t0));
            }
        }
        let (t0, x0) = legs[legs.len() - 1];
        x0 + speed * (t - t0)
    };
    let (mut next_strike, mut next_chop) = (0.4, 0.3);
    let mut said = String::new();
    for f in 0..total {
        let t = f as f64 / fps;
        app.world.get_mut::<Transform>(ears).unwrap().translation =
            DVec3::new(walk(t).min(34.0), 1.7, 0.0);
        if t >= next_strike {
            next_strike += 1.1;
            app.world.write_message(AnimationEvent {
                entity: smith,
                name: "strike".into(),
                bone: Some("hand_r".into()),
            });
        }
        if t >= next_chop {
            next_chop += 0.4;
            app.world.write_message(AnimationEvent {
                entity: kitchen,
                name: "chop".into(),
                bone: Some("hand_r".into()),
            });
        }
        app.update();
        let msgs = app.world.resource::<Messages<engine_audio::AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("work") && c.name != said {
                println!("{t:5.1} s  {}", c.name);
                said = c.name.clone();
            }
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
