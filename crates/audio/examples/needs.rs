//! The player's body in the weather (sound only). A winter night outdoors: the player grows
//! Chilly at 0.5 s, Very cold at 6 s and Freezing at 12 s, and is warmed back to Comfortable by a
//! fire at 24 s; Hungry at 27 s; eats something gone off at 31 s (poisoned); Exhausted at 36 s.
//! The ears are 3 m behind, as the camera is. `--before`: without the body's sounds. `--female`:
//! the player is a woman.
//!
//! ```text
//! cargo run -p engine_audio --release --example needs -- [out.wav] [--before] [--female]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{Appearance, GameClock, StoryEvent, WeatherState, WorldPlugin};

const END_S: f64 = 42.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let female = args.iter().any(|a| a == "--female");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("needs.wav"));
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
        bells: false,
        needs: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    if let Some(mut c) = app.world.get_resource_mut::<GameClock>() {
        c.set_hour(22.5);
    }
    if let Some(mut w) = app.world.get_resource_mut::<WeatherState>() {
        // Night: the sun well under the hills, so no birds.
        w.time_of_day_h = 22.5;
        w.sun_direction = Vec3::new(0.3, -0.6, 0.2).normalize();
    }
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(-3.0, 1.7, 0.0).looking_at(DVec3::new(0.0, 1.7, 0.0), Vec3::Y),
    ));
    let player = app
        .world
        .spawn((
            Transform::from_xyz(0.0, 1.6, 0.0),
            Appearance {
                sex: if female { 0.0 } else { 1.0 },
                age: 30.0,
                ..Default::default()
            },
        ))
        .id();
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, END_S as f32 + 0.5)
        .expect("start recording");
    let need = |need: &str, level: u8| StoryEvent {
        kind: "need".into(),
        actor: Some(player),
        item: format!("need.{need}"),
        amount: f64::from(level),
        ..Default::default()
    };
    let mut script = vec![
        (0.5, need("chill", 2)),
        (6.0, need("chill", 3)),
        (12.0, need("chill", 4)),
        (24.0, need("chill", 1)),
        (27.0, need("hunger", 3)),
        (
            31.0,
            StoryEvent {
                kind: "poisoned".into(),
                actor: Some(player),
                item: "item.raw_venison".into(),
                ..Default::default()
            },
        ),
        (36.0, need("weary", 2)),
    ];
    script.reverse();
    let total = (END_S * fps) as usize;
    for f in 0..total {
        let t = f as f64 / fps;
        while script.last().is_some_and(|(at, _)| *at <= t) {
            let (_, e) = script.pop().unwrap();
            app.world.write_message(e);
        }
        app.update();
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {} ({END_S:.0} s)", out.display());
}
