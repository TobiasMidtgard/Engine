//! Knocked down and getting up (sound only): a fighting yard of an afternoon, you at its edge.
//! At 1 s a brawler 3 m ahead is knocked flat and is up again at 4.5 s; at 7 s a woman 5 m off
//! to the left goes down and lies there till 12 s; at 14.5 s a stuntman goes over 8 m off and
//! is up at 18.5 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example floored -- [out.wav] [--before] [--alone]
//! ```
//!
//! The bodies' [`Ragdoll`] weight goes to 1 as they are knocked down and back to 0 as they get
//! up, as the animation module's knockdowns set it. `--before` is as it was: the yard only.
//! `--alone` leaves the yard's own sounds out.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::Ragdoll;
use engine_world::{Appearance, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let alone = args.iter().any(|a| a == "--alone");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("floored.wav"));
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
        floored: !before,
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
        w.time_of_day_h = 15.0;
        w.wind = Vec3::new(0.4, 0.0, 0.1);
    }
    let body = |app: &mut App, p: DVec3, sex: f32| {
        app.world
            .spawn((
                Appearance {
                    sex,
                    ..Default::default()
                },
                Ragdoll { weight: 0.0 },
                Transform::from_translation(p),
            ))
            .id()
    };
    let brawler = body(&mut app, DVec3::new(0.4, 0.0, -3.0), 1.0);
    let woman = body(&mut app, DVec3::new(-4.0, 0.0, -3.0), 0.0);
    let stuntman = body(&mut app, DVec3::new(2.0, 0.0, -8.0), 1.0);
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let moments: [(f64, Entity, f32); 6] = [
        (1.0, brawler, 1.0),
        (4.5, brawler, 0.0),
        (7.0, woman, 1.0),
        (12.0, woman, 0.0),
        (14.5, stuntman, 1.0),
        (18.5, stuntman, 0.0),
    ];
    let secs = 21.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        for (when, who, weight) in moments {
            if (t - when).abs() < 0.5 / fps
                && let Some(mut r) = app.world.get_mut::<Ragdoll>(who)
            {
                r.weight = weight;
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("floored"))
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
