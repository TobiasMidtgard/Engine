//! Street players at the market (sound only). A puppeteer's set in its striped booth, heard
//! from the ring of onlookers 5 m in front: the hat goes down at 0.5 s, the show plays from 3 s
//! to 28 s with the children laughing every 7 s or so, the ring claps the bow at 28.5 s, four
//! coins land in the hat from 34 s and the hat is picked up at 40.5 s. `--juggle`: a juggler
//! instead, the ring gasping at its tricks. `--before`: without the players' sounds.
//!
//! ```text
//! cargo run -p engine_audio --release --example buskers -- [out.wav] [--juggle] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{GameClock, StoryEvent, WeatherState, WorldPlugin};

const END_S: f64 = 43.0;
const PLAY: (f64, f64) = (3.0, 28.0);
const CLAP: (f64, f64) = (28.5, 33.5);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let juggle = args.iter().any(|a| a == "--juggle");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("buskers.wav"));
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
        buskers: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    if let Some(mut c) = app.world.get_resource_mut::<GameClock>() {
        c.set_hour(11.5);
    }
    if let Some(mut w) = app.world.get_resource_mut::<WeatherState>() {
        w.time_of_day_h = 11.5;
    }
    // The pitch at the origin, its crowd to +Z.
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.6, 1.6, 5.0).looking_at(DVec3::new(0.0, 1.7, 0.0), Vec3::Y),
    ));
    if !juggle {
        app.world.spawn((
            Name::new("puppet booth"),
            Transform::from_xyz(0.0, 0.0, 0.0),
        ));
    }
    let player = app
        .world
        .spawn((
            Transform::from_xyz(0.0, 0.0, if juggle { 0.6 } else { -0.1 }),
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
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, END_S as f32 + 0.5)
        .expect("start recording");
    let trig = |e: Entity, name: &str| AnimationTrigger {
        entity: e,
        name: name.into(),
    };
    let act = if juggle { "juggle" } else { "puppets" };
    let mut triggers: Vec<(f64, AnimationTrigger)> = vec![(0.5, trig(player, "lay_hat"))];
    let mut t = 7.5;
    let mut k = 0;
    while t < PLAY.1 - 1.0 {
        triggers.push((
            t,
            trig(
                crowd[k % crowd.len()],
                if juggle { "gasp" } else { "laugh" },
            ),
        ));
        t += 5.5 + 2.5 * ((k * 7) % 5) as f64 / 4.0;
        k += 1;
    }
    triggers.push((CLAP.0 - 0.3, trig(player, "bow")));
    triggers.push((40.5, trig(player, "lift_hat")));
    triggers.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut stories: Vec<(f64, StoryEvent)> = vec![(
        PLAY.0,
        StoryEvent {
            kind: "busk".into(),
            actor: Some(player),
            item: if juggle { "juggling" } else { "puppets" }.into(),
            amount: crowd.len() as f64,
            ..Default::default()
        },
    )];
    for k in 0..4 {
        stories.push((
            34.0 + 1.4 * k as f64,
            StoryEvent {
                kind: "toss_coin".into(),
                actor: Some(crowd[k * 2]),
                target: Some(player),
                amount: 1.0,
                ..Default::default()
            },
        ));
    }
    stories.reverse();
    let total = (END_S * fps) as usize;
    for f in 0..total {
        let t = f as f64 / fps;
        let playing = (PLAY.0..PLAY.1).contains(&t);
        let clapping = (CLAP.0..CLAP.1).contains(&t);
        if let Some(mut p) = app.world.get_mut::<AnimationParams>(player) {
            let v = if playing { 1.0 } else { 0.0 };
            if p.get(act) != v {
                p.set(act, v);
            }
        }
        for &c in &crowd {
            if let Some(mut p) = app.world.get_mut::<AnimationParams>(c) {
                let v = if clapping { 1.0 } else { 0.0 };
                if p.get("clap") != v {
                    p.set("clap", v);
                }
            }
        }
        while triggers.last().is_some_and(|(at, _)| *at <= t) {
            let (_, e) = triggers.pop().unwrap();
            app.world.write_message(e);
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
