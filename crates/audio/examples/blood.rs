//! Sickness and the blood (sound only): the RPG hero's afflictions one after another, at a
//! village's edge of an evening, a sleeper on a bench 1.5 m away. Fallen ill at 0.5 s; the
//! wolf fever turns to lycanthropy at 4 s; the change at 12 s (villagers seeing the beast scream
//! at 17.5 s), and back at 22 s; the sanguine
//! fever turns to vampirism at 27 s; thirst at 35 s; feeding on the sleeper at 39 s; cured at
//! 45 s; corruption at 49 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example blood -- [out.wav] [--before]
//! ```
//!
//! The moments are the RPG's story words (`fell_ill`, `afflicted`, `change`, `change_end`,
//! `thirst`, `fed`, `cured`, `corruption`, `beast_seen`). `--before` is as it was: the evening
//! only.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("blood.wav"));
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
        blood: !before,
        fright: !before,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 21.5;
        w.sun_direction = Vec3::new(0.3, -0.1, 0.4).normalize();
        w.wind = Vec3::new(0.3, 0.0, 0.1);
    }
    let hero = app
        .world
        .spawn(Transform::from_translation(DVec3::new(0.0, 0.0, -2.5)))
        .id();
    let sleeper = app
        .world
        .spawn(Transform::from_translation(DVec3::new(1.2, 0.0, -3.0)))
        .id();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 1.0))
            .looking_at(DVec3::new(0.0, 1.2, -2.5), Vec3::Y),
    ));
    let moments: [(f64, &str, &str, f64, Option<Entity>); 10] = [
        (0.5, "fell_ill", "wolf_fever", 0.0, None),
        (4.0, "afflicted", "lycanthropy", 0.0, None),
        (12.0, "change", "lycanthropy", 1.0, None),
        (17.5, "beast_seen", "", 3.0, None),
        (22.0, "change_end", "lycanthropy", 0.0, None),
        (27.0, "afflicted", "vampirism", 0.0, None),
        (35.0, "thirst", "vampirism", 3.0, None),
        (39.0, "fed", "vampirism", 0.0, Some(sleeper)),
        (45.0, "cured", "vampirism", 0.0, None),
        (49.0, "corruption", "tainted", 4.0, None),
    ];
    let secs = 54.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    for i in 0..frames {
        let t = i as f64 / fps;
        for (when, kind, item, amount, target) in moments {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor: Some(hero),
                    target,
                    item: item.into(),
                    amount,
                    ..Default::default()
                });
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
