//! The role-playing game's moments past the human limit (sound only): standing on a hillside
//! of a morning, the hero's moments one after another as the story says them. A title earned
//! at 0.5 s, a signature technique at 4.5 s, a surge bursting out at 8 s, death cheated at
//! 11 s, Awakened at 16 s, Ascended at 24 s, a Sovereignty at 34 s and its end at dawn at 44 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example beyond -- [out.wav] [--before]
//! ```
//!
//! The moments are the story's words (`title`, `technique`, `surge`, `cheated_death`,
//! `awakened`, `ascended`, `sovereignty`, `sovereignty_ended`). `--before` is as it was: the
//! hillside only.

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
        .unwrap_or_else(|| PathBuf::from("beyond.wav"));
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
        beyond: !before,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 9.0;
        w.sun_direction = Vec3::new(0.5, 0.5, 0.3).normalize();
        w.wind = Vec3::new(0.6, 0.0, 0.2);
    }
    let hero = app
        .world
        .spawn(Transform::from_translation(DVec3::new(0.0, 0.0, -2.0)))
        .id();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 1.5))
            .looking_at(DVec3::new(0.0, 1.2, -2.0), Vec3::Y),
    ));
    let moments = [
        (0.5, "title", "title.army_of_one"),
        (4.5, "technique", "Sever the Moment"),
        (8.0, "surge", "road.iron"),
        (11.0, "cheated_death", ""),
        (16.0, "awakened", "road.iron"),
        (24.0, "ascended", "domain.endurance"),
        (34.0, "sovereignty", "domain.endurance"),
        (44.0, "sovereignty_ended", "domain.endurance"),
    ];
    let secs = 48.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    for i in 0..frames {
        let t = i as f64 / fps;
        for (when, kind, item) in moments {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor: Some(hero),
                    item: item.into(),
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
