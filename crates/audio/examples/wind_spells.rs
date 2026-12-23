//! Magic's wind, as heard (sound only), the listener standing at the edge of a field: wind
//! gathered in a mage's hands and thrown as a gust, a wall of wind raised across the field,
//! an updraft standing beside you, a cyclone walking past that takes up a fire bolt and
//! becomes a fire whirl, a windrider going over, and a cyclone breaking up.
//!
//! ```text
//! cargo run -p engine_audio --release --example wind_spells -- [out.wav]
//! ```
//!
//! The works are what magic writes: a `SpellLook` on each (wind_art's looks: "wind",
//! "windwall", "updraft", "whirl", "whirl_fire", "windride"), a `SpellCue` for each moment,
//! and the `Gust` it spawns at the hands for a gust's breath.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{SpellCue, SpellLook, SpellRole, WorldPlugin};

/// A work: from, to (s), look, role, scale, where it starts and its velocity.
struct Work {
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
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("wind_spells.wav"));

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
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    // The mage 7 m to the left, at the hands.
    let mage = DVec3::new(-7.0, 1.4, 2.0);
    let w = |from, to, look, role, scale, at, v| Work {
        from,
        to,
        look,
        role,
        scale,
        at,
        v,
    };
    let mut works = vec![
        w(0.5, 2.0, "wind", SpellRole::Charge, 1.0, mage, DVec3::ZERO),
        w(
            12.5,
            13.5,
            "wind",
            SpellRole::Charge,
            1.0,
            mage,
            DVec3::ZERO,
        ),
        // An updraft 4 m off, ten seconds.
        w(
            14.0,
            22.0,
            "updraft",
            SpellRole::Field,
            1.25,
            DVec3::new(3.0, 0.0, 3.0),
            DVec3::ZERO,
        ),
        // A cyclone walking past at 2.2 m/s; at 30.5 s it takes up a fire bolt.
        w(
            23.0,
            30.5,
            "whirl",
            SpellRole::Field,
            1.6,
            DVec3::new(-14.0, 0.0, 6.0),
            DVec3::new(2.2, 0.0, 0.0),
        ),
        w(
            30.5,
            36.0,
            "whirl_fire",
            SpellRole::Field,
            1.6,
            DVec3::new(-14.0 + 2.2 * 7.5, 0.0, 6.0),
            DVec3::new(2.2, 0.0, 0.0),
        ),
        // A windrider coming over from behind and going off ahead, 9.5 m/s, 4 m up.
        w(
            37.0,
            43.0,
            "windride",
            SpellRole::Field,
            1.0,
            DVec3::new(-28.0, 5.0, -4.0),
            DVec3::new(9.5, 0.0, 0.0),
        ),
    ];
    // A wall of wind 6 m ahead, 18 m long, pieces 1.5 m apart, from 4 s to 11.5 s.
    for i in 0..12 {
        let x = -8.25 + 1.5 * i as f64;
        works.push(w(
            4.0,
            11.5,
            "windwall",
            SpellRole::Wall,
            1.0,
            DVec3::new(x, 0.1, 6.0),
            DVec3::ZERO,
        ));
    }
    // (s, cue)
    let bolt = DVec3::new(-14.0 + 2.2 * 7.5, 1.0, 6.0);
    let mut moments: Vec<(f64, SpellCue)> = vec![
        (
            30.5,
            SpellCue::Impact {
                at: bolt,
                normal: Vec3::Y,
                look: "fire".into(),
                scale: 1.0,
                color: [1.0; 3],
            },
        ),
        (
            36.0,
            SpellCue::Impact {
                at: bolt + DVec3::new(2.2 * 5.5, 0.0, 0.0),
                normal: Vec3::Y,
                look: "wind".into(),
                scale: 1.6,
                color: [1.0; 3],
            },
        ),
    ];
    moments.sort_by(|x, y| x.0.total_cmp(&y.0));
    // Gusts: the `Gust` magic spawns at the hands, gone after its breath.
    let gusts = [2.0, 13.5];
    let secs = 45.0f32;
    let total = (secs * fps as f32) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs + 1.0)
        .expect("start recording");
    let mut live: Vec<Option<Entity>> = works.iter().map(|_| None).collect();
    let mut breaths: Vec<(Entity, f64)> = Vec::new();
    let mut next = 0;
    for f in 0..total {
        let t = f as f64 / fps;
        for (i, k) in works.iter().enumerate() {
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
        for g in gusts {
            if t >= g && t < g + 0.5 / fps {
                let e = app
                    .world
                    .spawn((Name::new("Gust"), Transform::from_translation(mage)))
                    .id();
                breaths.push((e, t + 0.4));
            }
        }
        breaths.retain(|(e, until)| {
            if t >= *until {
                app.world.despawn(*e);
                false
            } else {
                true
            }
        });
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
