//! Lying flat, crawling, and burrowing into hay (sound only): a stable yard at night, you
//! standing still. At 1 s someone 3 m ahead drops flat and crawls 2.7 m along the yard on
//! their belly, and gets up at 9 s; at 12 s they go down by the stable's hay heap and crawl
//! into it head first; at 20 s a searcher thrusts a hand into the hay and hauls them out.
//!
//! ```text
//! cargo run -p engine_audio --release --example crawl -- [out.wav] [--before]
//! ```
//!
//! The body sets Animation's prone parameter `proned` as the RPG's hiding does (0 standing,
//! 1 flat), the heap is named for its hay, and the find is the RPG's `found_hiding` story
//! (item `hay`). `--before` is as it was: nothing is heard.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("crawl.wav"));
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
        stealthy: !before,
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
    app.world.resource_mut::<WeatherState>().time_of_day_h = 23.0;
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.0, -3.0), Vec3::Y),
    ));
    // The hay heap 3.5 m off to the right.
    let hay_at = DVec3::new(3.0, 0.0, -2.0);
    app.world
        .spawn((Name::new("stable hay"), Transform::from_translation(hay_at)));
    let start = DVec3::new(-1.4, 0.0, -3.0);
    let crawler = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_translation(start),
        ))
        .id();
    let secs = 23.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    // Down at 1 s, crawl from 2.3 s to 8.3 s at 0.45 m/s, up at 9 s; down by the heap at 12 s,
    // crawl in from 13.3 s for 1.5 m.
    let edge = hay_at + DVec3::new(-1.9, 0.0, 0.0);
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        let ramp = |from: f64| ((t - from) / 1.3).clamp(0.0, 1.0) as f32;
        let (proned, at) = if t < 9.0 {
            let crawled = ((t - 2.3).clamp(0.0, 6.0)) * 0.45;
            (ramp(1.0), start + DVec3::X * crawled)
        } else if t < 12.0 {
            (1.0 - ramp(9.0), start + DVec3::X * 2.7)
        } else if t < 20.0 {
            let crawled = ((t - 13.3) * 0.45).clamp(0.0, 1.5);
            (ramp(12.0), edge + DVec3::X * crawled)
        } else {
            (0.0, edge)
        };
        // Up, they walk round to the heap's edge (not crawled).
        let hop = if (10.5..12.0).contains(&t) { edge } else { at };
        app.world
            .get_mut::<AnimationParams>(crawler)
            .unwrap()
            .set("proned", proned);
        app.world.get_mut::<Transform>(crawler).unwrap().translation = hop;
        if (t - 20.0).abs() < 0.5 / fps {
            app.world.write_message(StoryEvent {
                kind: "found_hiding".into(),
                target: Some(crawler),
                item: "hay".into(),
                ..Default::default()
            });
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("crawl"))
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
