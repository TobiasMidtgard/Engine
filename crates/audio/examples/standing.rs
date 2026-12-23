//! Standing and rank (sound only, the UI bus): at 0.5 s Halfbell comes to know the hero, at
//! 3.5 s to respect them, at 7 s the Vale comes to distrust them, at 10.5 s the hero earns a
//! rank in the guild, and at 14 s Halfbell's standing is told again unchanged (not heard).
//!
//! ```text
//! cargo run -p engine_audio --release --example standing -- [out.wav] [--before]
//! ```
//!
//! The moments are the role-playing game's story events `standing` (the tier, by place) and
//! `rank` for the player's character. `--before` is as it was: their toasts came up in silence.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{Interactor, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("standing.wav"));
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
        progress: !before,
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
            .looking_at(DVec3::new(0.0, 0.5, -2.0), Vec3::Y),
    ));
    let hero = app
        .world
        .spawn((
            Interactor,
            Transform::from_translation(DVec3::new(0.0, 0.0, -3.0)),
        ))
        .id();
    let moments = [
        (0.5, "standing", "standing.halfbell", 3.0),
        (3.5, "standing", "standing.halfbell", 4.0),
        (7.0, "standing", "standing.the_vale", 1.0),
        (10.5, "rank", "faction.wardens", 2.0),
        (14.0, "standing", "standing.halfbell", 4.0),
    ];
    let secs = 16.5;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        for &(when, kind, item, amount) in &moments {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor: Some(hero),
                    item: item.into(),
                    amount,
                    ..Default::default()
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("progress."))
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
