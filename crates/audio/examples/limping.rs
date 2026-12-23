//! A limp (sound only): a lane of an afternoon. A man with a bad right knee (a blunt blow
//! locked it) limps past you from 1 s, 2 m off, on packed earth; at 11 s a woman lame in her
//! left leg follows him.
//!
//! ```text
//! cargo run -p engine_audio --release --example limping -- [out.wav] [--before]
//! ```
//!
//! The steps are Animation's `footstep` events and their ground contacts. `--before` is as it
//! was: only the footsteps, the stiff leg's scuff unheard.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationEvent, AnimationParams};
use engine_world::combat::{BodyInjuries, BodyZone};
use engine_world::{ContactKind, GroundContact, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("limping.wav"));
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
        bells: false,
        town: false,
        room_crowds: false,
        rescue: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.0, -2.0), Vec3::Y),
    ));
    let mut knee = BodyInjuries::default();
    knee.get_mut(BodyZone::KneeR).joint_locked = true;
    let him = app
        .world
        .spawn((knee, Transform::from_xyz(-5.0, 0.0, -2.0)))
        .id();
    let mut lame = AnimationParams::default();
    lame.set("lame_l", 1.0);
    let her = app
        .world
        .spawn((lame, Transform::from_xyz(-5.0, 0.0, -2.5)))
        .id();
    let secs = 21.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    // Each walks 10 m at 1 m/s, a step every 0.6 s (the bad leg's a beat longer).
    let walkers = [(him, 1.0), (her, 11.0)];
    let mut next = [0.0f64; 2];
    let mut foot = [0usize; 2];
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 15.0;
        for (k, (who, from)) in walkers.into_iter().enumerate() {
            if !(from..from + 10.0).contains(&t) {
                continue;
            }
            let x = -5.0 + (t - from);
            app.world.get_mut::<Transform>(who).unwrap().translation.x = x;
            if t >= next[k] {
                let side = foot[k] % 2;
                foot[k] += 1;
                next[k] = t + if side == 0 { 0.5 } else { 0.7 };
                let z = app.world.get::<Transform>(who).unwrap().translation.z;
                app.world.write_message(GroundContact {
                    position: DVec3::new(x, 0.0, z + if side == 0 { -0.1 } else { 0.1 }),
                    normal: Vec3::Y,
                    size: [0.1, 0.27],
                    yaw: GroundContact::yaw_of(Vec3::X),
                    load_kg: 75.0,
                    speed: 1.0,
                    kind: ContactKind::Foot,
                    surface: None,
                    entity: Some(who),
                });
                app.world.write_message(AnimationEvent {
                    entity: who,
                    name: "footstep".into(),
                    bone: Some(if side == 0 { "foot_l" } else { "foot_r" }.into()),
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("limping"))
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    println!("{} limping steps", cues.len());
    println!(
        "wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
