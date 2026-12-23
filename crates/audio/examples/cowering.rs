//! A wolf in the lane (sound only): a woman 3 m from you cowers at 1 s, ducking with her arms
//! over her head, and stays down shaking until 4.5 s; then she runs off scared. A man and a
//! boy run past 5 m off from 2 s, scared too.
//!
//! ```text
//! cargo run -p engine_audio --release --example cowering -- [out.wav] [--before]
//! ```
//!
//! `--before` is before this round: their running footsteps only (NPC AI's `cower` and
//! `afraid` set as now, unheard).

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{Appearance, ContactKind, GroundContact, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("cowering.wav"));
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
        fright: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.0, -3.0), Vec3::Y),
    ));
    let person = |app: &mut App, x: f64, z: f64, sex: f32, age: f32| {
        app.world
            .spawn((
                Appearance {
                    sex,
                    age,
                    ..Default::default()
                },
                AnimationParams::default(),
                Transform::from_xyz(x, 0.0, z),
            ))
            .id()
    };
    let her = person(&mut app, 0.5, -3.0, 0.0, 30.0);
    let man = person(&mut app, -8.0, -5.0, 1.0, 40.0);
    let boy = person(&mut app, -9.0, -5.6, 1.0, 10.0);
    let secs = 10.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    let mut next_step = [0.0f64; 3];
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        let dt = 1.0 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 17.0;
        // (who, cowering, running, x, z)
        let her_run = t >= 4.6;
        let plan = [
            (
                her,
                (1.0..4.5).contains(&t),
                her_run,
                0.5 + if her_run { (t - 4.6) * 3.8 } else { 0.0 },
                -3.0 - if her_run { (t - 4.6) * 0.8 } else { 0.0 },
            ),
            (man, false, t >= 2.0, -8.0 + (t - 2.0).max(0.0) * 3.6, -5.0),
            (boy, false, t >= 2.0, -9.0 + (t - 2.0).max(0.0) * 3.9, -5.6),
        ];
        for (k, (who, cower, run, x, z)) in plan.into_iter().enumerate() {
            {
                let mut p = app.world.get_mut::<AnimationParams>(who).unwrap();
                p.set("cower", if cower { 1.0 } else { 0.0 });
                p.set("afraid", if run || cower { 1.0 } else { 0.0 });
                p.set("speed", if run { 3.6 } else { 0.0 });
            }
            app.world.get_mut::<Transform>(who).unwrap().translation = DVec3::new(x, 0.0, z);
            if run && t >= next_step[k] {
                next_step[k] = t + if k == 2 { 0.28 } else { 0.33 };
                app.world.write_message(GroundContact {
                    position: DVec3::new(x, 0.0, z),
                    normal: Vec3::Y,
                    size: [0.1, 0.27],
                    yaw: GroundContact::yaw_of(Vec3::X),
                    load_kg: if k == 2 { 35.0 } else { 70.0 },
                    speed: 3.6,
                    kind: ContactKind::Foot,
                    surface: None,
                    entity: Some(who),
                });
            }
        }
        let _ = dt;
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("cower"))
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    let n = cues.len();
    for (t, name) in cues.iter().take(12) {
        println!("{t:6.2}s  {name}");
    }
    println!(
        "{n} cues; wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
