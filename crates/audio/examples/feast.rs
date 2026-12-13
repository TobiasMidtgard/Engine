//! A wedding feast on the green (sound only): you sit at the table among sixteen guests, 3 m
//! from the couple. The feast begins at 1 s with pipe and tabor at the ring's edge, the talk,
//! laughter, cups and knives; the toast at 4 s; a few call out to the couple; the music stops
//! as the feast ends at 46 s. `--before`: only the toast (as before this round).
//!
//! ```text
//! cargo run -p engine_audio --release --example feast -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationTrigger;
use engine_world::{StoryEvent, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("feast.wav"));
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
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    let mid = DVec3::new(0.0, 0.0, -3.0);
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.2, 0.0).looking_at(mid + DVec3::Y, Vec3::Y),
    ));
    let couple = [
        app.world
            .spawn(Transform::from_translation(mid + DVec3::X * 0.4))
            .id(),
        app.world
            .spawn(Transform::from_translation(mid - DVec3::X * 0.4))
            .id(),
    ];
    // The guests in a ring round them.
    let guests: Vec<Entity> = (0..16)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / 16.0;
            let r = if k % 2 == 0 { 2.4 } else { 3.3 };
            app.world
                .spawn(Transform::from_translation(
                    mid + DVec3::new(a.cos(), 0.0, a.sin()) * r,
                ))
                .id()
        })
        .collect();
    let secs = 48.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        let now = |at: f64| (t - at).abs() < 0.5 / fps;
        if now(1.0) && !before {
            app.world.write_message(StoryEvent {
                kind: "feast".into(),
                actor: Some(couple[0]),
                target: Some(couple[1]),
                place: "town.green".into(),
                amount: 18.0,
                ..Default::default()
            });
        }
        if now(4.0) {
            for &g in guests.iter().chain(&couple) {
                app.world.write_message(AnimationTrigger {
                    entity: g,
                    name: "toast".into(),
                });
            }
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("wedding.") {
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
