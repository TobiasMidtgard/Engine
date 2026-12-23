//! The barrow's dead rising (sound only): you step past the pressure plate into the barrow's
//! hall; at 2 s the six soldiers in its alcoves come up out of their bones one after another
//! and walk at you; at 12 s, the king wounded, two more are called up behind you.
//!
//! ```text
//! cargo run -p engine_audio --release --example barrow_dead -- [out.wav] [--before]
//! ```
//!
//! The RPG spawns each one as an NPC named "Barrow soldier N" where its bones lay (and hides
//! the bones). `--before` is as it was: they appeared without a sound.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("barrow_dead.wav"));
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
        minions: !before,
        bells: false,
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.7, -10.0), Vec3::Y),
    ));
    // The alcoves down both sides of the hall, then two behind you.
    let mut dead: Vec<(f64, DVec3, Option<Entity>)> = Vec::new();
    for (k, z) in [-3.0, -6.0, -9.0].into_iter().enumerate() {
        for (j, x) in [-2.15, 2.15].into_iter().enumerate() {
            dead.push((
                2.0 + (k * 2 + j) as f64 * 0.45,
                DVec3::new(x, 0.95, z),
                None,
            ));
        }
    }
    dead.push((12.0, DVec3::new(-3.0, 0.95, 5.0), None));
    dead.push((12.3, DVec3::new(3.0, 0.95, 5.5), None));
    let secs = 18.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        for (n, d) in dead.iter_mut().enumerate() {
            if d.2.is_none() && t >= d.0 {
                d.2 = Some(
                    app.world
                        .spawn((
                            Name::new(format!("Barrow soldier {}", n + 1)),
                            Transform::from_translation(d.1),
                        ))
                        .id(),
                );
            }
            // Up after a breath, then walking at you, 1.2 m/s, to stand 1.5 m off.
            if let Some(e) = d.2
                && t > d.0 + 2.0
            {
                let mut tr = app.world.get_mut::<Transform>(e).unwrap();
                let to = DVec3::new(0.0, 0.95, 0.0) - tr.translation;
                let flat = DVec3::new(to.x, 0.0, to.z);
                if flat.length() > 1.5 {
                    tr.translation += flat.normalize() * 1.2 / fps;
                }
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("minion") && !c.name.ends_with("step"))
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
