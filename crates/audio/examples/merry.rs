//! Music where people make it, as heard (sound only).
//!
//! ```text
//! cargo run -p engine_audio --release --example merry -- [out.wav] [--scene green|carole|inn]
//!     [--band bagpipe|tabor] [--before] [--secs N] [--end N]
//! ```
//!
//! * `green`: the rest day's dance. A piper in the middle of a ring of ten dancers, six
//!   onlookers clapping round them; the listener walks up from 60 m off and stands by the ring.
//!   `--end N`: the dance ends N s in (the ring breaks up and claps it off).
//! * `carole`: the same dance with no piper: the leader sings, the ring answers.
//! * `inn`: an evening at the inn, sat at a table: a toast, the room's song, another toast,
//!   then two come to blows, the room rings round and cheers, and one goes down.
//!
//! The townsfolk are bodies playing the animation params the NPC module sets (`pipe`,
//! `dance`, `clap`, `sing`, `drunk`, `toast`, `brawl`, `cheer`, `knocked_down`), with its story
//! words (`dance`, `song`, `brawl`) and the fighters' `punch` and `flinch` triggers.
//! `--before` turns these sounds off, as they were until now.

use std::path::PathBuf;

use engine_audio::merry::Band;
use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings, ReverbZone};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{StoryEvent, WorldPlugin};

fn arg<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(|s| s.as_str())
}

fn body(app: &mut App, at: DVec3) -> Entity {
    app.world
        .spawn((AnimationParams::default(), Transform::from_translation(at)))
        .id()
}

fn set(app: &mut App, e: Entity, name: &str, v: f32) {
    app.world
        .get_mut::<AnimationParams>(e)
        .unwrap()
        .set(name, v);
}

fn ring(n: usize, r: f64, y: f64) -> Vec<DVec3> {
    (0..n)
        .map(|k| {
            let a = k as f64 / n as f64 * std::f64::consts::TAU;
            DVec3::new(r * a.cos(), y, r * a.sin())
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let scene = arg(&args, "--scene").unwrap_or("green").to_string();
    let band = arg(&args, "--band").unwrap_or("bagpipe").to_string();
    let secs: f32 = arg(&args, "--secs")
        .and_then(|s| s.parse().ok())
        .unwrap_or(if scene == "inn" { 56.0 } else { 44.0 });
    let end_at: Option<f64> = arg(&args, "--end").and_then(|s| s.parse().ok());
    let out = args
        .iter()
        .enumerate()
        .find(|(i, a)| {
            !a.starts_with("--")
                && (*i == 0
                    || !["--secs", "--scene", "--band", "--end"].contains(&args[i - 1].as_str()))
        })
        .map(|(_, a)| PathBuf::from(a))
        .unwrap_or_else(|| PathBuf::from("merry.wav"));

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
        merry: !before,
        weather_ambience: false,
        water: false,
        nature: false,
        woods: false,
        moorings: false,
        frogs: false,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    let ears = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_xyz(-60.0, 1.7, 0.0),
        ))
        .id();

    let total = (secs * fps as f32) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs + 1.0)
        .expect("start recording");
    let mut said = String::new();
    let cue = |app: &mut App, t: f64, said: &mut String| {
        let msgs = app.world.resource::<Messages<engine_audio::AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("merry") && c.name != *said {
                println!("{t:5.1} s  {}", c.name);
                *said = c.name.clone();
            }
        }
    };

    if scene == "inn" {
        // A taproom 10 x 8 m, sat at a table by the wall.
        app.world.spawn((
            ReverbZone {
                half_extents: Vec3::new(5.0, 1.6, 4.0),
                room: 0.3,
                damping: 0.6,
                wet: 0.5,
                fade_m: 0.5,
            },
            Transform::from_xyz(0.0, 1.6, 0.0),
        ));
        app.world.get_mut::<Transform>(ears).unwrap().translation = DVec3::new(-3.0, 1.2, 2.5);
        let seats = ring(7, 1.4, 0.0);
        let folk: Vec<Entity> = seats.iter().map(|p| body(&mut app, *p)).collect();
        for (k, e) in folk.iter().enumerate() {
            set(&mut app, *e, "drunk", 0.55 + 0.06 * k as f32);
        }
        let (a, b) = (folk[1], folk[4]);
        let mut next_swing = [37.6, 38.3];
        let mut swings = 0;
        for f in 0..total {
            let t = f as f64 / fps;
            let at = |t0: f64| t >= t0 && t - 1.0 / fps < t0;
            if at(2.0) || at(31.0) {
                let n = if t < 10.0 { 3 } else { 6 };
                for e in folk.iter().take(n) {
                    set(&mut app, *e, "toast", 1.0);
                }
            }
            if at(3.6) || at(32.6) {
                for e in &folk {
                    set(&mut app, *e, "toast", 0.0);
                }
            }
            if at(6.0) {
                app.world.write_message(StoryEvent {
                    kind: "song".into(),
                    actor: Some(folk[0]),
                    place: "inn.taproom".into(),
                    ..Default::default()
                });
                for e in folk.iter().take(6) {
                    set(&mut app, *e, "sing", 1.0);
                }
            }
            if at(29.0) {
                for e in &folk {
                    set(&mut app, *e, "sing", 0.0);
                }
            }
            if at(36.0) {
                // They square up in the middle of the room; the rest stand round.
                app.world.write_message(StoryEvent {
                    kind: "brawl".into(),
                    actor: Some(a),
                    target: Some(b),
                    place: "inn.taproom".into(),
                    ..Default::default()
                });
                app.world.get_mut::<Transform>(a).unwrap().translation =
                    DVec3::new(-0.65, 0.0, -1.0);
                app.world.get_mut::<Transform>(b).unwrap().translation =
                    DVec3::new(0.65, 0.0, -1.0);
                set(&mut app, a, "brawl", 1.0);
                set(&mut app, b, "brawl", 1.0);
                for (k, e) in folk.iter().enumerate() {
                    if *e != a && *e != b {
                        let p = ring(5, 2.6, 0.0)[k % 5] + DVec3::new(0.0, 0.0, -1.0);
                        app.world.get_mut::<Transform>(*e).unwrap().translation = p;
                        set(&mut app, *e, "cheer", 1.0);
                    }
                }
            }
            if (36.0..48.0).contains(&t) {
                for (k, who) in [a, b].into_iter().enumerate() {
                    if t >= next_swing[k] {
                        next_swing[k] += 1.4 + 0.3 * ((swings * 7) % 5) as f64 / 5.0;
                        swings += 1;
                        app.world.write_message(AnimationTrigger {
                            entity: who,
                            name: "punch".into(),
                        });
                        // Every other swing lands.
                        if swings % 2 == 1 {
                            app.world.write_message(AnimationTrigger {
                                entity: if k == 0 { b } else { a },
                                name: "flinch".into(),
                            });
                        }
                    }
                }
            }
            if at(48.0) {
                set(&mut app, a, "brawl", 0.0);
                set(&mut app, b, "brawl", 0.0);
                set(&mut app, b, "knocked_down", 1.0);
                app.world.write_message(StoryEvent {
                    kind: "brawl_over".into(),
                    actor: Some(a),
                    target: Some(b),
                    place: "inn.taproom".into(),
                    amount: 1.0,
                    ..Default::default()
                });
            }
            if at(52.0) {
                for e in &folk {
                    set(&mut app, *e, "cheer", 0.0);
                }
            }
            app.update();
            cue(&mut app, t, &mut said);
        }
    } else {
        // The piper: spawn bodies until one's own pick is the asked-for instrument.
        let want = if band == "tabor" {
            Band::PipeAndTabor
        } else {
            Band::Bagpipe
        };
        let piper = (scene == "green").then(|| {
            loop {
                let e = body(&mut app, DVec3::ZERO);
                if Band::of_piper(e.to_bits()) == want {
                    break e;
                }
                app.world.despawn(e);
            }
        });
        let dancers: Vec<Entity> = ring(10, 3.6, 0.0)
            .into_iter()
            .map(|p| body(&mut app, p))
            .collect();
        let onlookers: Vec<Entity> = ring(6, 7.0, 0.0)
            .into_iter()
            .map(|p| body(&mut app, p))
            .collect();
        for f in 0..total {
            let t = f as f64 / fps;
            if t >= 1.0 && t - 1.0 / fps < 1.0 {
                app.world.write_message(StoryEvent {
                    kind: "dance".into(),
                    actor: piper,
                    place: "green".into(),
                    ..Default::default()
                });
                if let Some(p) = piper {
                    set(&mut app, p, "pipe", 1.0);
                }
                for e in &dancers {
                    set(&mut app, *e, "dance", 1.0);
                }
            }
            // The onlookers come in one by one.
            for (k, e) in onlookers.iter().enumerate() {
                let t0 = 4.0 + 2.5 * k as f64;
                if t >= t0 && t - 1.0 / fps < t0 {
                    set(&mut app, *e, "clap", 1.0);
                }
            }
            if end_at.is_some_and(|e| t >= e && t - 1.0 / fps < e) {
                if let Some(p) = piper {
                    set(&mut app, p, "pipe", 0.0);
                }
                for e in dancers.iter().chain(&onlookers) {
                    set(&mut app, *e, "dance", 0.0);
                    set(&mut app, *e, "clap", 0.0);
                }
                app.world.write_message(StoryEvent {
                    kind: "dance_ends".into(),
                    item: "green".into(),
                    place: "green".into(),
                    ..Default::default()
                });
            }
            // The listener walks up from 60 m and stands by the ring.
            let x = (-60.0 + 1.5 * t).min(-8.0);
            app.world.get_mut::<Transform>(ears).unwrap().translation = DVec3::new(x, 1.7, 0.0);
            app.update();
            cue(&mut app, t, &mut said);
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
