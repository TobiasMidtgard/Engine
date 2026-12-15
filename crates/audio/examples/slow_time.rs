//! Time slowing (sound only): a workshop street of a morning, a cooper driving hoops 4 m to
//! your right and a joiner sawing 5 m to your left. At 3 s time slows to a fifth (as
//! Movement's perception does) and holds for 4 s, then catches up; at 11 s a breakthrough
//! slows it to a quarter for 1.6 s, as the RPG's do.
//!
//! ```text
//! cargo run -p engine_audio --release --example slow_time -- [out.wav] [--before]
//! ```
//!
//! The moments are core's `TimeDilation` (keys `perception` and `breakthrough`); the world's
//! sounds slowing and darkening was already the mixer's. `--before` is as it was: the world
//! slowing, the moment itself unheard.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::{TimeDilation, TimeSource};
use engine_world::animation::AnimationParams;
use engine_world::{StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("slow_time.wav"));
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
        slow_time: !before,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 10.0;
        w.sun_direction = Vec3::new(0.5, 0.6, 0.3).normalize();
        w.wind = Vec3::new(0.3, 0.0, 0.1);
    }
    let mut workers = Vec::new();
    for (craft, param, at) in [
        ("cooper", "hammer", DVec3::new(3.5, 0.0, -2.0)),
        ("joiner", "saw", DVec3::new(-4.0, 0.0, -2.5)),
    ] {
        let e = app
            .world
            .spawn((
                AnimationParams::default(),
                Transform::from_translation(at).looking_at(DVec3::ZERO, Vec3::Y),
            ))
            .id();
        workers.push((e, craft, param));
    }
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.7, -10.0), Vec3::Y),
    ));
    let secs = 16.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    for (e, craft, _) in &workers {
        app.world.write_message(StoryEvent {
            kind: "craft_out".into(),
            actor: Some(*e),
            item: (*craft).into(),
            amount: 1.0,
            ..Default::default()
        });
    }
    for (e, _, param) in &workers {
        app.world
            .get_mut::<AnimationParams>(*e)
            .unwrap()
            .set(param, 1.0);
    }
    let frames = (secs * fps) as usize;
    for i in 0..frames {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        {
            let mut d = app.world.resource_mut::<TimeDilation>();
            if at(3.0) {
                d.hold("perception", 0.2, 0.25);
            }
            if at(7.0) {
                d.release("perception");
            }
            if at(11.0) {
                d.pulse("breakthrough", 0.25, 1.6);
            }
        }
        app.update();
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    println!(
        "wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
