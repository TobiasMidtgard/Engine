//! Disarmed (sound only): a fight in a yard, you 4 m off. At 1 s a swordsman's sword arm is
//! cut and he lets his sword fall; at 4 s a shield-bearer's shield arm is broken and the
//! shield drops; at 7 s a man with a war hammer has his hand ruined and lets it go; at 9.5 s
//! a woman sheathes her dagger (her arm whole: nothing falls).
//!
//! ```text
//! cargo run -p engine_audio --release --example disarmed -- [out.wav] [--before]
//! ```
//!
//! The combat module empties a ruined arm's hand of the body's `Loadout`. `--before` is as it
//! was: the weapons vanished from the hands without a sound.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::combat::{BodyInjuries, BodyZone, ItemClass, Loadout};
use engine_world::{WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("disarmed.wav"));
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
        bells: false,
        town: false,
        room_crowds: false,
        combat: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 0.5, -4.0), Vec3::Y),
    ));
    let fighter = |app: &mut App, x: f64, main: ItemClass, off: ItemClass| {
        app.world
            .spawn((
                BodyInjuries::default(),
                Loadout {
                    main,
                    off,
                    two_handed: false,
                },
                Transform::from_translation(DVec3::new(x, 0.0, -4.0)),
            ))
            .id()
    };
    let swordsman = fighter(&mut app, 1.5, ItemClass::OneHandedBlade, ItemClass::None);
    let shield = fighter(&mut app, -1.0, ItemClass::Mace, ItemClass::Shield);
    let hammer = fighter(&mut app, 0.5, ItemClass::TwoHandedAxe, ItemClass::None);
    let dagger = fighter(&mut app, -2.5, ItemClass::Dagger, ItemClass::None);
    let secs = 11.5;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        {
            let mut w = app.world.resource_mut::<WeatherState>();
            w.time_of_day_h = 16.0;
            w.wind = Vec3::new(0.4, 0.0, 0.1);
        }
        let now = |s: f64| (t - s).abs() < 0.5 / fps;
        // The wound, and the combat module emptying the hand.
        for (s, who, zone, main) in [
            (1.0, swordsman, Some(BodyZone::ForearmR), true),
            (4.0, shield, Some(BodyZone::ForearmL), false),
            (7.0, hammer, Some(BodyZone::HandR), true),
            (9.5, dagger, None, true),
        ] {
            if now(s) {
                if let Some(z) = zone {
                    app.world
                        .get_mut::<BodyInjuries>(who)
                        .unwrap()
                        .get_mut(z)
                        .wound = 0.75;
                }
                let mut l = app.world.get_mut::<Loadout>(who).unwrap();
                if main {
                    l.main = ItemClass::None;
                } else {
                    l.off = ItemClass::None;
                }
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("dropped"))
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
