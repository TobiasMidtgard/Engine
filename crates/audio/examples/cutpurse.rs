//! A cutpurse in the street players' crowd (sound only). A juggler plays to its ring; you
//! stand at the back of the ring beside a mark. At 4 s the cutpurse behind it cuts its purse,
//! at 6 s the mark feels it and raises the hue and cry, at 8.5 s the thief breaks from the
//! ring and runs, and at 12.5 s, 10 m off, it is caught and pinned. At 22 s another of the
//! ring, robbed unawares, reaches for its purse at the hat and finds it gone. `--before`:
//! without the cutpurse's sounds (the juggling and the hue and cry as before).
//!
//! ```text
//! cargo run -p engine_audio --release --example cutpurse -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{GameClock, StoryEvent, WeatherState, WorldPlugin};

const END_S: f64 = 27.0;
const LIFT_S: f64 = 4.0;
const HUE_S: f64 = 6.0;
const RUN: (f64, f64) = (8.5, 12.3);
const SEIZED_S: f64 = 12.5;
const GONE_S: f64 = 22.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("cutpurse.wav"));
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
        water: false,
        moorings: false,
        frogs: false,
        bells: false,
        cutpurse: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    if let Some(mut c) = app.world.get_resource_mut::<GameClock>() {
        c.set_hour(11.5);
    }
    if let Some(mut w) = app.world.get_resource_mut::<WeatherState>() {
        w.time_of_day_h = 11.5;
    }
    // The juggler at the origin, its ring to +Z; you at the back of it.
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(1.2, 1.6, 6.2).looking_at(DVec3::new(0.0, 1.5, 0.0), Vec3::Y),
    ));
    let player = app
        .world
        .spawn((
            Transform::from_xyz(0.0, 0.0, 0.6),
            AnimationParams::default(),
        ))
        .id();
    app.world.spawn((
        Name::new("busker's hat"),
        Transform::from_xyz(0.0, 0.0, 1.4),
    ));
    let crowd: Vec<Entity> = (0..9)
        .map(|k| {
            let a = -1.2 + 0.3 * k as f64;
            app.world
                .spawn((
                    Transform::from_xyz(4.0 * a.sin(), 0.0, 4.0 * a.cos()),
                    AnimationParams::default(),
                ))
                .id()
        })
        .collect();
    // The mark at your side, the cutpurse behind it.
    let mark = app.world.spawn(Transform::from_xyz(0.4, 0.0, 5.6)).id();
    let start = DVec3::new(0.7, 0.0, 6.4);
    let stop = DVec3::new(-7.0, 0.0, 12.5);
    let nip = app.world.spawn(Transform::from_translation(start)).id();
    // Robbed unawares, it comes to the hat to give.
    let giver = app.world.spawn(Transform::from_xyz(0.3, 0.0, 2.1)).id();
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, END_S as f32 + 0.5)
        .expect("start recording");
    let ev =
        |kind: &str, actor: Entity, target: Option<Entity>, item: &str, amount: f64| StoryEvent {
            kind: kind.into(),
            actor: Some(actor),
            target,
            item: item.into(),
            amount,
            ..Default::default()
        };
    let mut stories: Vec<(f64, StoryEvent)> = vec![
        (
            0.1,
            ev("busk", player, None, "juggling", crowd.len() as f64),
        ),
        (LIFT_S, ev("cut_purse", nip, Some(mark), "purse", 4.0)),
        (HUE_S, ev("hue", nip, Some(mark), "theft", 0.0)),
        (RUN.0, ev("fled", nip, None, "theft", 0.0)),
        (SEIZED_S, ev("seized", nip, Some(crowd[8]), "purse", 4.0)),
        (
            GONE_S,
            ev("purse_gone", giver, Some(player), "juggling", 0.0),
        ),
    ];
    stories.reverse();
    let total = (END_S * fps) as usize;
    for f in 0..total {
        let t = f as f64 / fps;
        if let Some(mut p) = app.world.get_mut::<AnimationParams>(player) {
            let v = if t < HUE_S + 0.5 { 1.0 } else { 0.0 };
            if p.get("juggle") != v {
                p.set("juggle", v);
            }
        }
        let k = ((t - RUN.0) / (RUN.1 - RUN.0)).clamp(0.0, 1.0);
        if let Some(mut tr) = app.world.get_mut::<Transform>(nip) {
            tr.translation = start.lerp(stop, k);
        }
        while stories.last().is_some_and(|(at, _)| *at <= t) {
            let (_, e) = stories.pop().unwrap();
            app.world.write_message(e);
        }
        app.update();
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {} ({END_S:.0} s)", out.display());
}
