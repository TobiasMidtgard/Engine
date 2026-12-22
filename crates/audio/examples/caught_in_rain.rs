//! Caught in the rain (sound only): you in a market square with two dozen people strolling
//! about. At 3 s the rain comes on; as each of them notices, they put a hand over their head and
//! make for the doorways round the square, and some cry out about it: gasps, dismayed "ohh"s,
//! laughs as they run, a "come on!" to a friend.
//!
//! ```text
//! cargo run -p engine_audio --release --example caught_in_rain -- [out.wav] [--before]
//! ```
//!
//! The people are bodies with the NPC thread's `cover_head` animation parameter set by hand.
//! `--before` is as it was: only the rain.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{Appearance, PrecipitationKind, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("caught_in_rain.wav"));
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
        caught_in_rain: !before,
        bells: false,
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 11.0;
        w.wind = Vec3::new(1.5, 0.0, 0.5);
        w.cloud_cover = 0.9;
        w.precipitation_mm_h = 0.0;
        w.precipitation_kind = PrecipitationKind::Rain;
    }
    // Two dozen people round the square: who, where, when they notice, which way they run.
    let mut seed = 0x0051_5541_5245_u64;
    let mut next = || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as f32 / (1u64 << 31) as f32
    };
    let mut people = Vec::new();
    for k in 0..24 {
        let a = next() * std::f32::consts::TAU;
        let d = 4.0 + next() * 24.0;
        let at = DVec3::new((a.cos() * d) as f64, 0.0, (a.sin() * d) as f64);
        let look = Appearance {
            sex: if next() < 0.5 { 0.0 } else { 1.0 },
            age: if k % 6 == 0 {
                9.0
            } else {
                18.0 + next() * 45.0
            },
            ..Default::default()
        };
        let e = app
            .world
            .spawn((
                look,
                AnimationParams::default(),
                Transform::from_translation(at),
            ))
            .id();
        let notice = 3.3 + next() as f64 * 4.0;
        let away = Vec3::new(a.cos(), 0.0, a.sin()) * (2.0 + next());
        people.push((e, notice, away));
    }
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let secs = 16.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        app.world.resource_mut::<WeatherState>().precipitation_mm_h =
            (((t - 3.0) / 3.0).clamp(0.0, 1.0) * 8.0) as f32;
        for &(e, notice, away) in &people {
            if t < notice {
                continue;
            }
            if let Some(mut p) = app.world.get_mut::<AnimationParams>(e) {
                p.set("cover_head", 1.0);
            }
            if let Some(mut tr) = app.world.get_mut::<Transform>(e) {
                tr.translation += away.as_dvec3() / fps;
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("rain."))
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
