//! Rats about the yard at night (sound only): a farmyard at 23:00, you by the barn door, two
//! rats at a spilled sack 2.5 m off, close enough to squabble, another at the grain bin 4 m
//! off, and one sat still by the trough 6 m away; at 18 s that one bolts across the yard, and
//! at 30 s the two at the sack bolt too.
//!
//! ```text
//! cargo run -p engine_audio --release --example rats -- [out.wav] [--before]
//! ```
//!
//! The rats are Animation's (`BodyRequest` rat), feeding head down (`graze`) or sat still.
//! `--before` is as it was: only their face-washing was heard, and none washes here.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, BodyRequest};
use engine_world::{WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("rats.wav"));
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
        animals: !before,
        bells: false,
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        weather_ambience: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.resource_mut::<WeatherState>().time_of_day_h = 23.0;
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -3.0), Vec3::Y),
    ));
    // (where, feeding, bolts at, bolting towards)
    let rats = [
        (
            DVec3::new(-1.0, 0.0, -2.3),
            true,
            30.0,
            DVec3::new(-1.0, 0.0, 1.0),
        ),
        (
            DVec3::new(-0.4, 0.0, -2.5),
            true,
            30.2,
            DVec3::new(1.0, 0.0, -0.3),
        ),
        (DVec3::new(3.0, 0.0, -2.7), true, f64::MAX, DVec3::ZERO),
        (
            DVec3::new(-4.5, 0.0, 4.0),
            false,
            18.0,
            DVec3::new(-1.0, 0.0, 0.2),
        ),
    ];
    let mut ents = Vec::new();
    for (i, (at, feeding, _, _)) in rats.iter().enumerate() {
        let mut p = AnimationParams::default();
        p.set("graze", if *feeding { 1.0 } else { 0.0 });
        ents.push(
            app.world
                .spawn((
                    Transform::from_translation(*at),
                    BodyRequest::new("rat").with_seed(i as u64 + 1),
                    p,
                ))
                .id(),
        );
    }
    let secs = 40.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        for (e, (_, _, at, to)) in ents.iter().zip(rats.iter()) {
            if t >= *at && t < at + 2.0 {
                let mut tr = app.world.get_mut::<Transform>(*e).unwrap();
                tr.translation += *to * (2.2 / fps);
                let mut p = app.world.get_mut::<AnimationParams>(*e).unwrap();
                p.set("graze", 0.0);
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("rat."))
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
