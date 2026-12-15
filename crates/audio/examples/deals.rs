//! A bargain struck and pelts judged (sound only): a trading post's yard of an afternoon, you
//! beside the hero. It haggles a merchant down hard and shakes on it at 0.5 s, and again for
//! a little at 4 s; then holds up the pelts it has skinned: a common one at 7 s, a fine one at
//! 10 s and a masterwork at 13.5 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example deals -- [out.wav] [--before] [--alone]
//! ```
//!
//! The moments are the RPG's story words `haggled` (amount the chits saved) and `graded`
//! (place the grade). `--before` is as it was: the yard only. `--alone` leaves the yard's own
//! sounds out.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{Appearance, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let alone = args.iter().any(|a| a == "--alone");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("deals.wav"));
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
        trifles: !before,
        town: false,
        room_crowds: false,
        nature: !alone,
        weather_ambience: !alone,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 14.5;
        w.sun_direction = Vec3::new(0.4, -0.5, 0.3).normalize();
        w.wind = Vec3::new(0.3, 0.0, 0.1);
    }
    let at = |app: &mut App, p: DVec3| {
        app.world
            .spawn((Appearance::default(), Transform::from_translation(p)))
            .id()
    };
    let hero = at(&mut app, DVec3::new(0.6, 0.0, -0.8));
    let merchant = at(&mut app, DVec3::new(0.6, 0.0, -1.9));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    // (when, story word, target, place, amount)
    let moments: [(f64, &str, Option<Entity>, &str, f64); 5] = [
        (0.5, "haggled", Some(merchant), "", 6.0),
        (4.0, "haggled", Some(merchant), "", 1.0),
        (7.0, "graded", None, "common", 0.0),
        (10.0, "graded", None, "fine", 0.0),
        (13.5, "graded", None, "masterwork", 0.0),
    ];
    let secs = 17.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        for (when, kind, target, place, amount) in moments {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor: Some(hero),
                    target,
                    item: "pelt".into(),
                    place: place.into(),
                    amount,
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("trifles"))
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
