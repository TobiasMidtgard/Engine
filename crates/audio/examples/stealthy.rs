//! A thief's small sounds (sound only), at night in a lane. At 1 s the candle on the sill
//! beside you is pinched out; then pebbles thrown to draw folk off land on flagstones (3 s),
//! the boards of a porch (5.5 s), gravel (7.5 s), the water butt's puddle (9 s) and grass
//! (10.5 s). A lantern is blown out at 12.5 s and a torch ground out at 15 s; the keeper
//! notices and strikes a light for the lantern at 17.5 s and the torch at 21 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example stealthy -- [out.wav] [--before]
//! ```
//!
//! The events are the RPG's stories (`stone_landed` with its place-only `NoiseEvent`,
//! `lamp_doused`, `lamp_lit`) written by hand. `--before` is as it was: silence.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{NoiseEvent, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("stealthy.wav"));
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
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 23.0;
        w.wind = Vec3::ZERO;
    }
    let lamp = |app: &mut App, at: DVec3| app.world.spawn(Transform::from_translation(at)).id();
    let candle = lamp(&mut app, DVec3::new(0.8, 1.0, -1.2));
    let lantern = lamp(&mut app, DVec3::new(-2.5, 2.2, -1.5));
    let torch = lamp(&mut app, DVec3::new(3.5, 1.8, 2.0));
    let hero = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_translation(DVec3::new(0.0, 1.6, 0.0))
                .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
        ))
        .id();
    let stones = [
        (3.0, "hard", 18.0, DVec3::new(-6.0, 0.0, -10.0)),
        (5.5, "boards", 14.0, DVec3::new(8.0, 0.4, -4.0)),
        (7.5, "loose", 12.0, DVec3::new(-5.0, 0.0, 4.5)),
        (9.0, "water", 12.0, DVec3::new(4.0, 0.0, 9.0)),
        (10.5, "soft", 5.0, DVec3::new(-3.0, 0.0, -4.0)),
    ];
    let lamps = [
        (1.0, "lamp_doused", candle, "candle"),
        (12.5, "lamp_doused", lantern, "lantern"),
        (15.0, "lamp_doused", torch, "torch"),
        (17.5, "lamp_lit", lantern, "lantern"),
        (21.0, "lamp_lit", torch, "torch"),
    ];
    let secs = 24.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        let now = |at: f64| t <= at && at < t + 1.0 / fps;
        for (at, floor, radius, p) in stones {
            if now(at) {
                app.world.write_message(NoiseEvent {
                    position: p,
                    radius,
                    source: None,
                });
                app.world.write_message(StoryEvent {
                    kind: "stone_landed".into(),
                    actor: Some(hero),
                    item: floor.into(),
                    amount: f64::from(radius),
                    ..Default::default()
                });
            }
        }
        for (at, kind, which, item) in lamps {
            if now(at) {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor: Some(hero),
                    target: Some(which),
                    item: item.into(),
                    ..Default::default()
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("stealth."))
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
