//! A known culprit among the townsfolk (sound only): a market lane of an afternoon, you walking
//! with the culprit. The stall keeper 3 m off turns it away at 0.5 s; a woman by the wall is
//! wary of it at 3.5 s and a man at 6 s; a guard ahead knows it again at 9 s (the hue it
//! raises is not in this clip). It runs into the chapel 25 m off, five people at its heels,
//! and claims sanctuary at 13 s. At 26 s a cutpurse who got away pulls up beside you.
//!
//! ```text
//! cargo run -p engine_audio --release --example outcast -- [out.wav] [--before] [--alone]
//! ```
//!
//! The moments are NPC AI's story words (`shun`, `wary`, `recognised`, `sanctuary`,
//! `got_away`). `--before` is as it was: the lane only (their spoken words are barks, not
//! here). `--alone` leaves the lane's own sounds out.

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
        .unwrap_or_else(|| PathBuf::from("outcast.wav"));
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
        outcast: !before,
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
    let culprit = at(&mut app, DVec3::new(0.6, 0.0, -0.5));
    let keeper = at(&mut app, DVec3::new(-2.5, 0.0, -1.5));
    let woman = at(&mut app, DVec3::new(2.4, 0.0, -2.0));
    let man = at(&mut app, DVec3::new(-2.0, 0.0, -5.0));
    let guard = at(&mut app, DVec3::new(1.0, 0.0, -9.0));
    let chapel = DVec3::new(6.0, 0.0, -25.0);
    for k in 0..5 {
        let a = k as f64 * 0.6;
        at(
            &mut app,
            chapel + DVec3::new(a.cos() * 4.0, 0.0, 4.0 + a.sin()),
        );
    }
    let thief = at(&mut app, DVec3::new(-1.2, 0.0, 0.8));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let moments: [(f64, &str, Entity, Option<Entity>); 6] = [
        (0.5, "shun", culprit, Some(keeper)),
        (3.5, "wary", culprit, Some(woman)),
        (6.0, "wary", culprit, Some(man)),
        (9.0, "recognised", culprit, Some(guard)),
        (13.0, "sanctuary", culprit, Some(guard)),
        (26.0, "got_away", thief, None),
    ];
    let secs = 31.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        // The culprit runs off up the lane to the chapel from 10 s.
        if (10.0..13.0).contains(&t) {
            let k = (t - 10.0) / 3.0;
            let p = DVec3::new(0.6, 0.0, -0.5).lerp(chapel, k);
            *app.world.get_mut::<Transform>(culprit).unwrap() = Transform::from_translation(p);
        }
        for (when, kind, actor, target) in moments {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor: Some(actor),
                    target,
                    item: "theft".into(),
                    place: if kind == "sanctuary" {
                        "chapel".into()
                    } else {
                        String::new()
                    },
                    ..Default::default()
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("outcast"))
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
