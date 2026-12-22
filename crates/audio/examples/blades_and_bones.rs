//! Enchanted blades and bones that knit (sound only), at dusk in a barrow's yard. A fighter
//! 3 m in front of you holds a fire-edged sword (0 to 6 s), idle, then swings it four times;
//! then a frost-edged one (7 to 12 s) and a storm-edged one (13 to 18 s) the same. At 19 s a
//! necromancer's skeleton 5 m off falls into a pile of bones; it lies, and from 24 s knits
//! back together and stands at 26 s. A second pile at 28 s is scattered at 30 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example blades_and_bones -- [out.wav]
//! ```
//!
//! The blades are the magic module's edge motes (three `SpellLook` auras riding the blade,
//! at 0.24, 0.54 and 0.84 of its length, scale 0.2 x length, 600 J) moved by hand; the piles
//! are entities named "Bone pile", despawned when they stand or are scattered.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::magic::{SpellLook, SpellRole};
use engine_world::{WeatherState, WorldPlugin};

/// Blade length, m.
const BLADE_M: f64 = 0.9;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("blades_and_bones.wav"));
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
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 19.5;
        w.wind = Vec3::ZERO;
    }
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.6, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let hand = DVec3::new(0.3, 1.2, -3.0);
    let blades = [
        (0.0, 6.0, "fire", [1.0, 0.45, 0.1]),
        (7.0, 12.0, "frost", [0.5, 0.8, 1.0]),
        (13.0, 18.0, "storm", [0.75, 0.7, 1.0]),
    ];
    let mut motes: Vec<Entity> = Vec::new();
    // Piles: (falls, gone, scattered).
    let piles = [
        (19.0, 26.0, DVec3::new(-3.0, 0.0, -4.0)),
        (28.0, 30.0, DVec3::new(3.0, 0.0, -5.0)),
    ];
    let mut pile_e: [Option<Entity>; 2] = [None, None];
    let secs = 32.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        // The blade in hand: which, and its angle (raised idle, then four fast swings).
        let held = blades.iter().find(|b| t >= b.0 && t < b.1);
        match held {
            Some(&(from, _, look, color)) => {
                if motes.is_empty() {
                    for along in [0.24, 0.54, 0.84] {
                        let e = app
                            .world
                            .spawn((
                                Transform::from_translation(hand),
                                SpellLook {
                                    look: look.into(),
                                    role: SpellRole::Aura,
                                    scale: (BLADE_M * 0.2) as f32,
                                    color,
                                    power_j: 600.0,
                                },
                                Name::new(format!("mote {along}")),
                            ))
                            .id();
                        motes.push(e);
                    }
                }
                let into = t - from;
                // Idle up for 1.5 s, then a swing every 0.9 s: 0.25 s across 2.4 rad.
                let angle = if into < 1.5 {
                    0.3 * (into * 2.0).sin()
                } else {
                    let k = ((into - 1.5) / 0.9).floor();
                    let p = (into - 1.5) - k * 0.9;
                    let side = if k as i64 % 2 == 0 { 1.0 } else { -1.0 };
                    let sweep = (p / 0.25).min(1.0);
                    let s = sweep * sweep * (3.0 - 2.0 * sweep);
                    side * (-1.2 + 2.4 * s)
                };
                let dir = DVec3::new(angle.sin(), angle.cos(), -0.3).normalize();
                for (k, e) in motes.iter().enumerate() {
                    let along = [0.24, 0.54, 0.84][k];
                    app.world.get_mut::<Transform>(*e).unwrap().translation =
                        hand + dir * (along * BLADE_M);
                }
            }
            None => {
                for e in motes.drain(..) {
                    app.world.despawn(e);
                }
            }
        }
        for (k, &(falls, gone, at)) in piles.iter().enumerate() {
            if t >= falls && pile_e[k].is_none() && t < gone {
                pile_e[k] = Some(
                    app.world
                        .spawn((
                            Name::new("Bone pile"),
                            Transform::from_translation(at + DVec3::Y * 0.35),
                        ))
                        .id(),
                );
            }
            if t >= gone
                && let Some(e) = pile_e[k].take()
            {
                app.world.despawn(e);
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("bones.") || c.name.starts_with("spell."))
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    for (t, name) in &cues {
        println!("{t:6.2}s  {name}");
    }
    println!("wrote {}", out.display());
}
