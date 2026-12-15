//! Battening down as a storm blows in (sound only): a lane of cottages of a dark afternoon, a
//! gale getting up, you by a garden wall. The storm is told brewing; at 1 s a man sheets the
//! woodpile 4 m off, at 5.5 s a woman across the lane sheets hers, and at 10 s a stallholder
//! further down throws a cloth over the goods. With `--after` the storm has been over a minute
//! and the sheets come off again at 1 s and 6 s, the wind dropped.
//!
//! ```text
//! cargo run -p engine_audio --release --example battening -- [out.wav] [--after] [--before]
//! ```
//!
//! The moments are NPC AI's `storm_coming` and `storm_over` story words and its `pack_in`
//! triggers. `--before` is as it was: silence (the wind aside).

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationTrigger;
use engine_world::{StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let after = args.iter().any(|a| a == "--after");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("battening.wav"));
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
        battening: !before,
        bells: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 16.0;
        w.wind = if after {
            Vec3::new(3.0, 0.0, 1.0)
        } else {
            Vec3::new(12.0, 0.0, 4.0)
        };
        w.gustiness = if after { 0.2 } else { 0.7 };
        w.cloud_cover = 0.95;
    }
    let folk = |app: &mut App, p: DVec3, to: DVec3| {
        app.world
            .spawn(Transform::from_translation(p).looking_at(to, Vec3::Y))
            .id()
    };
    let man = folk(
        &mut app,
        DVec3::new(-2.0, 0.0, -3.5),
        DVec3::new(-4.0, 0.0, -3.5),
    );
    let woman = folk(
        &mut app,
        DVec3::new(5.0, 0.0, -8.0),
        DVec3::new(7.0, 0.0, -8.0),
    );
    let keeper = folk(
        &mut app,
        DVec3::new(-6.0, 0.0, -15.0),
        DVec3::new(-6.0, 0.0, -17.0),
    );
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let tell = |app: &mut App, kind: &str| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            amount: 3.0,
            ..Default::default()
        });
    };
    tell(&mut app, "storm_coming");
    app.update();
    if after {
        // Blown over a minute ago.
        tell(&mut app, "storm_over");
        for _ in 0..(62.0 * fps) as usize {
            app.update();
        }
    }
    let secs = if after { 11.0 } else { 15.0 };
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    let jobs: &[(f64, Entity)] = if after {
        &[(1.0, man), (6.0, woman)]
    } else {
        &[(1.0, man), (5.5, woman), (10.0, keeper)]
    };
    for i in 0..frames {
        let t = i as f64 / fps;
        for &(when, who) in jobs {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(AnimationTrigger {
                    entity: who,
                    name: "pack_in".into(),
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("batten"))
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
