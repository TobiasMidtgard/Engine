//! Animals grazing and drinking (sound only): a still summer meadow. You walk slowly across
//! it, past three sheep, two horses and a rabbit grazing a few meters off the path, a boar
//! rooting at the field's edge, and on to a pond where a dog laps and a deer drinks.
//!
//! ```text
//! cargo run -p engine_audio --release --example grazing -- [out.wav] [--before]
//! ```
//!
//! Each animal's head goes down and up (the `graze` animation param) for a few seconds at a
//! time, as the NPC AI's grazers do; `--before` turns grazing off, as it was until now: the
//! heads went down in silence.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, BodyRequest};
use engine_world::{WaterQuery, WaterSample, WeatherState, WorldPlugin};

/// A pond beyond z 5.8 m on the far side of the meadow, its surface at 0.
struct Pond;

impl WaterQuery for Pond {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        (p.z > 5.8 && p.x > 7.0).then_some(WaterSample {
            surface_height: 0.0,
            depth: 0.8,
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
        .unwrap_or_else(|| PathBuf::from("grazing.wav"));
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
        grazing: !before,
        bells: false,
        woods: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_world::Water(std::sync::Arc::new(Pond)));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 15.0;
        w.sun_direction = Vec3::new(0.3, 0.8, 0.2).normalize();
        w.wind = Vec3::new(0.3, 0.0, 0.1);
    }
    // (kind, where, facing the pond).
    let herd: [(&str, DVec3, bool); 9] = [
        ("sheep", DVec3::new(-11.0, 0.0, -3.0), false),
        ("sheep", DVec3::new(-9.0, 0.0, -4.5), false),
        ("sheep", DVec3::new(-12.0, 0.0, -5.5), false),
        ("horse", DVec3::new(-1.0, 0.0, -4.0), false),
        ("horse", DVec3::new(2.0, 0.0, -6.5), false),
        ("rabbit", DVec3::new(-3.0, 0.0, -1.3), false),
        ("boar", DVec3::new(7.0, 0.0, -5.0), false),
        ("dog", DVec3::new(10.5, 0.0, 5.3), true),
        ("deer", DVec3::new(13.0, 0.0, 5.3), true),
    ];
    let animals: Vec<Entity> = herd
        .iter()
        .map(|(kind, at, to_pond)| {
            let mut t = Transform::from_translation(*at);
            if *to_pond {
                t.rotation = Quat::from_rotation_y(std::f32::consts::PI);
            }
            app.world
                .spawn((BodyRequest::new(*kind), AnimationParams::default(), t))
                .id()
        })
        .collect();
    let ears = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_xyz(-16.0, 1.7, 0.0),
        ))
        .id();
    let secs = 34.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        // Heads down a few seconds, up a moment, each animal on its own beat.
        for (k, &e) in animals.iter().enumerate() {
            let cycle = 7.0 + (k as f64 * 1.7) % 4.0;
            let phase = (t + k as f64 * 2.3) % cycle;
            let down = if phase < cycle - 2.2 { 1.0 } else { 0.0 };
            app.world
                .get_mut::<AnimationParams>(e)
                .unwrap()
                .set("graze", down);
        }
        let x = -16.0 + 32.0 * t / secs;
        app.world.get_mut::<Transform>(ears).unwrap().translation = DVec3::new(x, 1.7, 0.0);
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("grazing"))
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
        "wrote {} ({} mouthfuls{})",
        out.display(),
        cues.len(),
        if before { ", before" } else { "" }
    );
}
