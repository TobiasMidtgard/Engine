//! Feints (sound only): a practice yard of an evening, you by the fence. A swordsman 4 m off
//! feints at 1 s and again at 3.5 s; an axeman 5 m off feints at 2.2 s and 5 s; a brawler
//! with bare fists feints at 6.3 s. At 8 s a rat sat by the fence post 1.5 m off washes its
//! face, and again at 11 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example feints -- [out.wav] [--before]
//! ```
//!
//! The moments are the animation triggers `feint` (the NPC AI pulling a strike back in its
//! wind-up) and `groom` (a rat sat still). `--before` is as it was: nothing is heard.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationTrigger;
use engine_world::{ItemClass, Loadout, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("feints.wav"));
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
        feints: !before,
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
    app.world.resource_mut::<WeatherState>().time_of_day_h = 19.0;
    let fighter = |app: &mut App, x: f64, z: f64, main: ItemClass| {
        app.world
            .spawn((
                Transform::from_translation(DVec3::new(x, 0.0, z)),
                Loadout {
                    main,
                    ..Default::default()
                },
            ))
            .id()
    };
    let sword = fighter(&mut app, 2.0, -3.5, ItemClass::OneHandedBlade);
    let axe = fighter(&mut app, -2.5, -4.4, ItemClass::TwoHandedAxe);
    let fists = fighter(&mut app, 0.5, -6.0, ItemClass::None);
    let rat = app
        .world
        .spawn(Transform::from_translation(DVec3::new(-1.0, 0.0, -1.1)))
        .id();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let moments = [
        (1.0, sword, "feint"),
        (2.2, axe, "feint"),
        (3.5, sword, "feint"),
        (5.0, axe, "feint"),
        (6.3, fists, "feint"),
        (8.0, rat, "groom"),
        (11.0, rat, "groom"),
    ];
    let secs = 13.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        for &(when, entity, name) in &moments {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(AnimationTrigger {
                    entity,
                    name: name.into(),
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("feint") || c.name.starts_with("rat"))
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
