//! Soaked through (sound only): a cobbled lane of an afternoon after a swim. The hero, wet
//! through, walks up the lane toward you from 10 m off, stops beside you at 7 s and stands
//! dripping, and walks on at 13 s, drier by then.
//!
//! ```text
//! cargo run -p engine_audio --release --example soaked -- [out.wav] [--before] [--alone]
//! ```
//!
//! The wetness is the shared statuses' `wet`. `--before` is as it was: the steps alone, dry.
//! `--alone` leaves the lane's own sounds out.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{
    ContactKind, GroundContact, Statuses, SurfaceMaterials, WeatherState, WorldPlugin,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let alone = args.iter().any(|a| a == "--alone");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("soaked.wav"));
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
        soaked: !before,
        nature: !alone,
        weather_ambience: !alone,
        town: false,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 15.0;
        w.sun_direction = Vec3::new(0.4, -0.6, 0.3).normalize();
        w.wind = Vec3::new(0.6, 0.0, 0.2);
    }
    let stones = app.world.resource::<SurfaceMaterials>().id("rock");
    let hero = app
        .world
        .spawn((
            Statuses {
                wet: 1.0,
                ..Default::default()
            },
            Transform::from_xyz(0.8, 0.0, -10.0),
        ))
        .id();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let secs = 20.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    let mut next_step = 0.3;
    let mut foot = 1.0;
    for i in 0..frames {
        let t = i as f64 / fps;
        // Up the lane at 1.3 m/s to stand beside you, then on past you from 13 s.
        let z = if t < 7.0 {
            -10.0 + 1.3 * t
        } else if t < 13.0 {
            -0.9
        } else {
            -0.9 + 1.3 * (t - 13.0)
        };
        *app.world.get_mut::<Transform>(hero).unwrap() = Transform::from_xyz(0.8, 0.0, z);
        // Drying as it goes: wet through, then about half by the time it walks on.
        app.world.get_mut::<Statuses>(hero).unwrap().wet = (1.0 - 0.04 * t as f32).max(0.2);
        let walking = !(7.0..13.0).contains(&t);
        if walking && t >= next_step {
            app.world.write_message(GroundContact {
                position: DVec3::new(0.8 + 0.12 * foot, 0.0, z),
                normal: Vec3::Y,
                size: [0.1, 0.27],
                yaw: 0.0,
                load_kg: 75.0,
                speed: 1.3,
                kind: ContactKind::Foot,
                surface: stones,
                entity: Some(hero),
            });
            foot = -foot;
            next_step = t + 0.55;
        }
        if !walking {
            next_step = t + 0.2;
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("soaked"))
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    let squelches = cues.iter().filter(|c| c.1 == "soaked.squelch").count();
    let drips = cues.iter().filter(|c| c.1 == "soaked.drip").count();
    println!("{squelches} squelches, {drips} drips");
    println!(
        "wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
