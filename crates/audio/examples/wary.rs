//! A second look, and a knife (sound only): a village lane at dusk, you standing by the wall.
//! At 0.5 s a villager 3 m off glances away and does a double take at a stranger 6 m down
//! the lane; at 3.5 s the stranger comes on with a knife held out low; at 4.5 s the villager
//! puts up open hands and talks them down, backing off, until 13 s; the knife goes away at
//! 14 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example wary -- [out.wav] [--before]
//! ```
//!
//! The moments are Animation's `double_take` trigger and its `placate` and `menace` params.
//! `--before` is as it was: nothing is heard.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("wary.wav"));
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
    app.world.resource_mut::<WeatherState>().time_of_day_h = 19.5;
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -3.0), Vec3::Y),
    ));
    let villager = app
        .world
        .spawn((
            Transform::from_translation(DVec3::new(1.0, 0.0, -3.0)),
            AnimationParams::default(),
        ))
        .id();
    let stranger = app
        .world
        .spawn((
            Transform::from_translation(DVec3::new(-1.5, 0.0, -8.5)),
            AnimationParams::default(),
        ))
        .id();
    // (from, to, who, param)
    let layers = [
        (4.5, 13.0, villager, "placate"),
        (3.5, 14.0, stranger, "menace"),
    ];
    let secs = 16.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        if (t - 0.5).abs() < 0.5 / fps {
            app.world.write_message(AnimationTrigger {
                entity: villager,
                name: "double_take".into(),
            });
        }
        for &(from, to, who, param) in &layers {
            let want = if t >= from && t < to { 1.0 } else { 0.0 };
            let mut p = app.world.get_mut::<AnimationParams>(who).unwrap();
            let v = p.get(param);
            p.set(param, v + (want - v) * 0.08);
        }
        // The villager backs off while placating, the stranger comes on with the knife.
        if (4.5..13.0).contains(&t) {
            app.world
                .get_mut::<Transform>(villager)
                .unwrap()
                .translation
                .x += 0.4 / fps;
        }
        if (3.5..14.0).contains(&t) {
            app.world
                .get_mut::<Transform>(stranger)
                .unwrap()
                .translation
                .z += 0.35 / fps;
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("wary"))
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
