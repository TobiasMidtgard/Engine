//! Small story moments (sound only): an inn's yard of an afternoon, you beside the hero. It
//! breaks the seal of a letter and opens it at 0.5 s, reads a book at 4 s, finds the food in
//! its pack gone off at 8 s, and buys a horse at the trader's rail at 11 s. At the dice table
//! it notices the other's loaded die at 16 s, and the loaded dice are told as the stake is
//! paid at 19 s, with three looking on. At 23 s a villager 4 m off gives up searching.
//!
//! ```text
//! cargo run -p engine_audio --release --example trifles -- [out.wav] [--before] [--alone]
//! ```
//!
//! The moments are the story words `letter_opened`, `read`, `spoiled`, `horse_bought`,
//! `dice_noticed`, `dice_loaded` and `searched`. `--before` is as it was: the yard only (the
//! dice's own throws and coins are not in either clip). `--alone` leaves the yard's own sounds
//! out.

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
        .unwrap_or_else(|| PathBuf::from("trifles.wav"));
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
    let cheat = at(&mut app, DVec3::new(0.6, 0.0, -1.9));
    for k in 0..3 {
        at(&mut app, DVec3::new(-0.8 + 0.9 * k as f64, 0.0, -2.9));
    }
    let searcher = at(&mut app, DVec3::new(-3.5, 0.0, -2.0));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let moments: [(f64, &str, Entity, Option<Entity>, &str); 7] = [
        (0.5, "letter_opened", hero, None, "letter_from_home"),
        (4.0, "read", hero, None, "herbal"),
        (8.0, "spoiled", hero, None, "bread"),
        (11.0, "horse_bought", hero, None, "fjord"),
        (16.0, "dice_noticed", hero, Some(cheat), "harl"),
        (19.0, "dice_loaded", hero, Some(cheat), "harl"),
        (23.0, "searched", searcher, None, "lost_ring"),
    ];
    let secs = 27.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        for (when, kind, actor, target, item) in moments {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor: Some(actor),
                    target,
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
