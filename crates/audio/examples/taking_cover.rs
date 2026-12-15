//! A village taking cover (sound only): a wolf comes snarling into a lane of cottages of an
//! afternoon. From 2 s the villagers run indoors one after another, their doors shutting
//! behind them, three on your left and three on your right; each bars the door, and most yank
//! a shutter to. At 18 s the wolf has gone and it is all clear: the bars come out, shutters
//! are pushed open and the doors open again, one house after another.
//!
//! ```text
//! cargo run -p engine_audio --release --example taking_cover -- [out.wav] [--before] [--no-fright]
//! ```
//!
//! Each villager cries out as they see the wolf (`danger`) before running; `--no-fright` leaves
//! the cries out.
//!
//! The moments are NPC AI's story words `sheltered` and `all_clear`; the doors are plain
//! [`Portal`]s, heard as they already were. `--before` is as it was: the doors and the wolf
//! only.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec2, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{AnimalCall, Portal, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let no_fright = before || args.iter().any(|a| a == "--no-fright");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("taking_cover.wav"));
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
        cover: !before,
        fright: !no_fright,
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
        w.sun_direction = Vec3::new(0.4, 0.5, 0.3).normalize();
        w.wind = Vec3::new(0.4, 0.0, 0.1);
    }
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.7, -10.0), Vec3::Y),
    ));
    // Three cottages either side of the lane: (door, villager inside it).
    let mut houses = Vec::new();
    for (x, z) in [
        (-5.0, -3.0),
        (5.5, -6.0),
        (-5.5, -10.0),
        (5.0, 1.5),
        (-6.0, 4.0),
        (6.0, -14.0),
    ] {
        let door = app
            .world
            .spawn((
                Portal {
                    half_size: Vec2::new(0.45, 0.95),
                    ..Default::default()
                },
                Transform::from_xyz(x, 0.95, z),
            ))
            .id();
        let inside = if x < 0.0 { x - 0.8 } else { x + 0.8 };
        let villager = app.world.spawn(Transform::from_xyz(inside, 0.0, z)).id();
        houses.push((door, villager));
    }
    let wolf = app.world.spawn(Transform::from_xyz(1.0, 0.0, -22.0)).id();
    let wolf_at = DVec3::new(1.0, 0.4, -18.0);
    let secs = 30.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let at = |t: f64, when: f64| (t - when).abs() < 0.5 / fps;
    for i in 0..frames {
        let t = i as f64 / fps;
        for (when, call) in [
            (1.0, "growl"),
            (6.5, "snarl"),
            (11.0, "growl"),
            (15.0, "howl"),
        ] {
            if at(t, when) {
                app.world.write_message(AnimalCall {
                    entity: wolf,
                    position: wolf_at,
                    species: "wolf".into(),
                    call: call.into(),
                    urgency: 0.8,
                });
            }
        }
        for (k, (door, villager)) in houses.iter().enumerate() {
            let run = 2.0 + k as f64 * 1.1;
            let out_again = 18.5 + k as f64 * 0.9;
            // Seeing the wolf, a moment before running for the door.
            if at(t, run - 0.7) {
                app.world.write_message(StoryEvent {
                    kind: "danger".into(),
                    actor: Some(wolf),
                    target: Some(*villager),
                    item: "beast".into(),
                    ..Default::default()
                });
            }
            if at(t, run) {
                app.world.get_mut::<Portal>(*door).unwrap().open = 1.0;
            }
            if at(t, run + 0.9) {
                app.world.get_mut::<Portal>(*door).unwrap().open = 0.0;
            }
            if at(t, run + 1.0) || at(t, out_again) {
                app.world.write_message(StoryEvent {
                    kind: if t < 17.0 { "sheltered" } else { "all_clear" }.into(),
                    actor: Some(wolf),
                    target: Some(*villager),
                    item: "beast".into(),
                    ..Default::default()
                });
            }
            if at(t, out_again + 3.5) {
                app.world.get_mut::<Portal>(*door).unwrap().open = 1.0;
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
