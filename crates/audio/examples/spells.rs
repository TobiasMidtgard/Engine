//! A duel of mages, as heard (sound only), the listener standing at the side of the hall:
//! a fireball charged and thrown past you, a frost bolt back that shatters, a lightning beam,
//! a stone wall raised and a black flame bolt splashing on it, a field of shadow, a cone of
//! steam, a healing aura, a fizzled cast and an acid storm bolt.
//!
//! ```text
//! cargo run -p engine_audio --release --example spells -- [out.wav] [--before]
//! ```
//!
//! The spells are what magic writes to the engine's spell contracts: a `SpellLook` on each
//! carrier while it lasts, a `SpellCue` for each moment. `--before` turns spell sounds off,
//! as they were until now: silence.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{SpellCue, SpellLook, SpellRole, WorldPlugin};

/// A carrier: from, to (s), look, role, scale, where it starts and its velocity.
struct Carrier {
    from: f64,
    to: f64,
    look: &'static str,
    role: SpellRole,
    scale: f32,
    at: DVec3,
    v: DVec3,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("spells.wav"));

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
        spells: !before,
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
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.7, -4.0),
    ));
    // Mage A on the left (x −9), mage B on the right (x 9), both 1.4 m up at the hands.
    let a = DVec3::new(-9.0, 1.4, 0.0);
    let b = DVec3::new(9.0, 1.4, 0.0);
    let towards = |from: DVec3, to: DVec3, speed: f64| (to - from).normalize() * speed;
    let c = |from, to, look, role, scale, at, v| Carrier {
        from,
        to,
        look,
        role,
        scale,
        at,
        v,
    };
    let fire_v = towards(a, b, 18.0);
    let frost_v = towards(b, a, 22.0);
    let wall = DVec3::new(5.0, 1.0, 0.0);
    let flame_v = towards(a, wall, 20.0);
    let acid_v = towards(b, a, 16.0);
    let carriers = vec![
        c(0.5, 2.0, "fire", SpellRole::Charge, 1.0, a, DVec3::ZERO),
        c(2.0, 3.0, "fire", SpellRole::Bolt, 1.2, a, fire_v),
        c(4.0, 5.0, "frost", SpellRole::Charge, 1.0, b, DVec3::ZERO),
        c(5.0, 5.8, "frost", SpellRole::Bolt, 1.0, b, frost_v),
        c(10.0, 16.0, "stone", SpellRole::Wall, 2.0, wall, DVec3::ZERO),
        c(11.0, 11.8, "black_flame", SpellRole::Bolt, 1.0, a, flame_v),
        c(
            13.0,
            18.0,
            "shadow",
            SpellRole::Field,
            1.5,
            DVec3::new(-3.0, 0.2, 2.0),
            DVec3::ZERO,
        ),
        c(20.5, 25.0, "heal", SpellRole::Aura, 1.0, a, DVec3::ZERO),
        c(26.5, 27.6, "acid_storm", SpellRole::Bolt, 1.0, b, acid_v),
    ];
    // (s, cue)
    let mut moments: Vec<(f64, SpellCue)> = vec![
        (
            3.0,
            SpellCue::Impact {
                at: a + fire_v,
                normal: Vec3::Y,
                look: "fire".into(),
                scale: 1.2,
                color: [1.0; 3],
            },
        ),
        (
            5.8,
            SpellCue::Impact {
                at: b + frost_v * 0.8,
                normal: Vec3::Y,
                look: "frost".into(),
                scale: 1.0,
                color: [1.0; 3],
            },
        ),
        (
            7.5,
            SpellCue::Beam {
                from: a,
                to: b,
                look: "storm".into(),
                width_m: 0.2,
                secs: 1.5,
            },
        ),
        (
            9.0,
            SpellCue::Impact {
                at: b,
                normal: Vec3::Y,
                look: "storm".into(),
                scale: 1.0,
                color: [1.0; 3],
            },
        ),
        (
            11.8,
            SpellCue::Impact {
                at: a + flame_v * 0.8,
                normal: Vec3::X,
                look: "black_flame".into(),
                scale: 1.0,
                color: [1.0; 3],
            },
        ),
        (
            16.0,
            SpellCue::Impact {
                at: wall,
                normal: Vec3::Y,
                look: "stone".into(),
                scale: 2.0,
                color: [1.0; 3],
            },
        ),
        (
            19.0,
            SpellCue::Cone {
                at: b,
                dir: Vec3::NEG_X,
                look: "steam".into(),
                range_m: 5.0,
            },
        ),
        (
            25.5,
            SpellCue::Fizzle {
                at: a,
                look: "arcane".into(),
            },
        ),
        (
            27.6,
            SpellCue::Impact {
                at: b + acid_v * 1.1,
                normal: Vec3::Y,
                look: "acid_storm".into(),
                scale: 1.0,
                color: [1.0; 3],
            },
        ),
    ];
    moments.sort_by(|x, y| x.0.total_cmp(&y.0));
    let secs = 30.0f32;
    let total = (secs * fps as f32) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs + 1.0)
        .expect("start recording");
    let mut live: Vec<Option<Entity>> = carriers.iter().map(|_| None).collect();
    let mut next = 0;
    for f in 0..total {
        let t = f as f64 / fps;
        for (i, k) in carriers.iter().enumerate() {
            let on = t >= k.from && t < k.to;
            match (on, live[i]) {
                (true, None) => {
                    let e = app.world.spawn((
                        SpellLook {
                            look: k.look.into(),
                            role: k.role,
                            scale: k.scale,
                            ..Default::default()
                        },
                        Transform::from_translation(k.at),
                    ));
                    live[i] = Some(e.id());
                }
                (true, Some(e)) => {
                    app.world.get_mut::<Transform>(e).unwrap().translation =
                        k.at + k.v * (t - k.from);
                }
                (false, Some(e)) => {
                    app.world.despawn(e);
                    live[i] = None;
                }
                _ => {}
            }
        }
        while next < moments.len() && t >= moments[next].0 {
            app.world.write_message(moments[next].1.clone());
            next += 1;
        }
        app.update();
        let msgs = app.world.resource::<Messages<engine_audio::AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("spell") {
                println!("{t:5.1} s  {}", c.name);
            }
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
