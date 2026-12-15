//! A bucket chain at a fire (sound only): a shed burning 6 m to your right, the well 6 m to
//! your left, and the street between them in two lines just in front of you. The first at the
//! well draws; the full buckets go hand to hand up the near line to the one who heaves each
//! at the fire, and the empties are tossed back down the far line to the well.
//!
//! ```text
//! cargo run -p engine_audio --release --example brigade -- [out.wav] [--before]
//! ```
//!
//! The chain is worked here as NPC AI works it (`days.rs`, `tend_chains`): params
//! `draw_water` and `carry`, the trigger `throw`, and the `Douse` it lands as. `--before` is
//! as it was: the fire and the douses only.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{BurnState, Combustible, Douse, WorldPlugin};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hand {
    Empty,
    Drawing,
    Full,
    Giving,
    Throwing,
    Empties,
}

const DRAW_S: f64 = 3.0;
const PASS_S: f64 = 1.1;
const THROW_S: f64 = 1.2;
const PICK_S: f64 = 0.5;
const TOSS_MS: f64 = 3.0;
const WELL_X: f64 = -6.0;
const FIRE_X: f64 = 6.5;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("brigade.wav"));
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
        brigade: !before,
        weather_ambience: false,
        water: false,
        nature: false,
        woods: false,
        moorings: false,
        frogs: false,
        bells: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    for z in [-3.0, -4.4] {
        app.world.spawn((
            Combustible {
                fuel_kg: 80.0,
                state: BurnState::Burning,
                ..Default::default()
            },
            Transform::from_translation(DVec3::new(FIRE_X + 1.0, 0.8, z)),
        ));
    }
    let body = |app: &mut App, x: f64, z: f64| {
        app.world
            .spawn((
                Transform::from_translation(DVec3::new(x, 0.0, z)),
                AnimationParams::default(),
            ))
            .id()
    };
    // The full line, from the well to the fire; the empty line, from the fire to the well.
    let line: Vec<(Entity, f64)> = (0..5)
        .map(|i| {
            let x = WELL_X + 1.2 + 1.7 * i as f64;
            (body(&mut app, x, -2.6), x)
        })
        .collect();
    let back: Vec<(Entity, f64)> = (0..3)
        .map(|i| {
            let x = line[4].1 - 2.9 * i as f64;
            (body(&mut app, x, -4.0), x)
        })
        .collect();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let mut hands = vec![(Hand::Empty, 0.0f64); line.len()];
    let mut back_hands = vec![(Hand::Empty, 0.0f64); back.len()];
    let (mut at_well, mut at_fire) = (3u32, 0u32);
    let mut douses: Vec<(f64, DVec3)> = Vec::new();
    let secs = 30.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let now = i as f64 / fps;
        let n = line.len();
        // Hands freed.
        for hand in hands.iter_mut() {
            if hand.1 > now {
                continue;
            }
            match hand.0 {
                Hand::Drawing => hand.0 = Hand::Full,
                Hand::Giving => hand.0 = Hand::Empty,
                Hand::Throwing => {
                    hand.0 = Hand::Empty;
                    at_fire += 1;
                }
                _ => {}
            }
        }
        if hands[0].0 == Hand::Empty && hands[0].1 <= now && at_well > 0 {
            at_well -= 1;
            hands[0] = (Hand::Drawing, now + DRAW_S);
        }
        let last = n - 1;
        if hands[last].0 == Hand::Full && hands[last].1 <= now {
            hands[last] = (Hand::Throwing, now + THROW_S);
            app.world.write_message(AnimationTrigger {
                entity: line[last].0,
                name: "throw".into(),
            });
            douses.push((now + THROW_S, DVec3::new(FIRE_X, 0.6, -3.4)));
        }
        for k in (0..last).rev() {
            if hands[k].0 == Hand::Full
                && hands[k].1 <= now
                && hands[k + 1].0 == Hand::Empty
                && hands[k + 1].1 <= now
            {
                hands[k] = (Hand::Giving, now + PASS_S);
                hands[k + 1] = (Hand::Full, now + PASS_S);
            }
        }
        // The empties tossed back down the far line.
        let m = back.len();
        for hand in back_hands.iter_mut() {
            if hand.1 <= now && hand.0 == Hand::Giving {
                hand.0 = Hand::Empty;
            }
        }
        if back_hands[m - 1].0 == Hand::Empties && back_hands[m - 1].1 <= now {
            at_well += 1;
            back_hands[m - 1] = (Hand::Giving, now + PASS_S * 0.5);
        }
        for k in (0..m - 1).rev() {
            if back_hands[k].0 == Hand::Empties
                && back_hands[k].1 <= now
                && back_hands[k + 1].0 == Hand::Empty
                && back_hands[k + 1].1 <= now
            {
                let t = PASS_S.max((back[k].1 - back[k + 1].1).abs() / TOSS_MS);
                back_hands[k] = (Hand::Giving, now + t);
                back_hands[k + 1] = (Hand::Empties, now + t);
            }
        }
        if back_hands[0].0 == Hand::Empty && back_hands[0].1 <= now && at_fire > 0 {
            at_fire -= 1;
            back_hands[0] = (Hand::Empties, now + PICK_S);
        }
        // Params and facing, as the chain sets them.
        let pose = |app: &mut App, e: Entity, h: Hand, to_fire: bool| {
            let carry = matches!(
                h,
                Hand::Full | Hand::Giving | Hand::Throwing | Hand::Empties
            );
            let mut ent = app.world.entity_mut(e);
            let mut p = ent.get_mut::<AnimationParams>().unwrap();
            for (name, v) in [
                ("carry", if carry { 1.0 } else { 0.0 }),
                ("draw_water", if h == Hand::Drawing { 1.0 } else { 0.0 }),
            ] {
                if p.get(name) != v {
                    p.set(name, v);
                }
            }
            let mut t = ent.get_mut::<Transform>().unwrap();
            let dir: f32 = if to_fire { 1.0 } else { -1.0 };
            t.rotation = Quat::from_rotation_y((-dir).atan2(0.0));
        };
        for (k, &(e, _)) in line.iter().enumerate() {
            let h = hands[k].0;
            let to_fire = matches!(h, Hand::Full | Hand::Giving | Hand::Throwing);
            pose(&mut app, e, h, to_fire);
        }
        for (k, &(e, _)) in back.iter().enumerate() {
            let h = back_hands[k].0;
            let to_fire = !matches!(h, Hand::Empties | Hand::Giving);
            pose(&mut app, e, h, to_fire);
        }
        douses.retain(|&(when, at)| {
            if when > now {
                return true;
            }
            app.world.write_message(Douse {
                at,
                radius: 1.0,
                water_kg: 10.0,
                velocity: Vec3::new(3.0, -2.0, 0.0),
                source: None,
            });
            false
        });
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("brigade") || c.name.starts_with("aftermath"))
                .map(|c| (now, c.name.clone())),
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
