//! What spells leave behind, as heard (sound only), standing in a courtyard by a pond while
//! a fight goes on round you: a bandit set alight and doused with a bucket; another chilled
//! stack by stack, frozen solid and shattered; a third shocked, held in a lightning beam,
//! gripped by stone; fear and dread; the pond freezing over; plants made to grow; a calm;
//! a body bleeding and one rotting; someone going veiled and coming back; the pond thawing;
//! a frenzy; a ward broken in the hands.
//!
//! ```text
//! cargo run -p engine_audio --release --example aftermath -- [out.wav] [--before]
//! ```
//!
//! Everything is what magic writes: bodies' `Statuses`, a `SpellLook` (role `Status`) on
//! each status while it lasts, the spark beams a shocked body throws every 0.11 s, a held
//! beam redrawn every half second, and the world's requests (`IgniteRequest`, `Douse`,
//! `FreezeRequest`, `GrowthPulse`, `MindEffect`, `Died`). `--before` turns these moments off.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{
    DamageKind, Died, Douse, FreezeRequest, GrowthPulse, IgniteRequest, MindEffect, MindKind,
    SpellCue, SpellLook, SpellRole, Statuses, WorldPlugin,
};

/// A status look on a body: from, to (s), body, look, scale.
struct Look {
    from: f64,
    to: f64,
    body: usize,
    look: &'static str,
    scale: f32,
}

/// What happens at a moment.
enum Do {
    Set(usize, fn(&mut Statuses)),
    Cue(SpellCue),
    Ignite(DVec3, f32),
    Douse(DVec3, f32),
    Freeze(DVec3, f32, f32),
    Grow(DVec3, f32, f32),
    Mind(usize, MindKind),
    Die(usize, DamageKind),
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("aftermath.wav"));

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
        aftermath: !before,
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
    // Bodies: a bandit to the right, one to the left, one ahead, someone close by.
    let spots = [
        DVec3::new(6.0, 0.0, 4.0),
        DVec3::new(-5.0, 0.0, 6.0),
        DVec3::new(2.0, 0.0, -7.0),
        DVec3::new(1.5, 0.0, 3.0),
    ];
    let bodies: Vec<Entity> = spots
        .iter()
        .map(|p| {
            app.world
                .spawn((Statuses::default(), Transform::from_translation(*p)))
                .id()
        })
        .collect();
    let chest = |i: usize| spots[i] + DVec3::new(0.0, 1.2, 0.0);
    let caster = DVec3::new(-1.0, 1.4, 1.0);
    let pond = DVec3::new(-6.0, 0.0, -8.0);
    let looks = [
        Look {
            from: 0.5,
            to: 3.1,
            body: 0,
            look: "burning",
            scale: 0.92,
        },
        Look {
            from: 5.5,
            to: 7.5,
            body: 1,
            look: "chilled",
            scale: 0.8,
        },
        Look {
            from: 7.5,
            to: 11.0,
            body: 1,
            look: "frozen",
            scale: 1.0,
        },
        Look {
            from: 12.0,
            to: 13.5,
            body: 2,
            look: "shocked",
            scale: 1.0,
        },
        Look {
            from: 18.0,
            to: 21.0,
            body: 0,
            look: "dread",
            scale: 1.0,
        },
        Look {
            from: 30.0,
            to: 34.5,
            body: 2,
            look: "bleeding",
            scale: 1.0,
        },
        Look {
            from: 30.0,
            to: 35.0,
            body: 0,
            look: "rot",
            scale: 1.1,
        },
    ];
    let mut moments: Vec<(f64, Do)> = vec![
        (
            0.5,
            Do::Cue(SpellCue::Impact {
                at: chest(0),
                normal: Vec3::X,
                look: "fire".into(),
                scale: 1.0,
                color: [1.0; 3],
            }),
        ),
        (0.5, Do::Ignite(chest(0), 0.5)),
        (0.5, Do::Set(0, |s| s.burning = 0.6)),
        (3.0, Do::Douse(chest(0), 10.0)),
        (3.1, Do::Set(0, |s| s.burning = 0.0)),
        (5.5, Do::Set(1, |s| s.chill = 1)),
        (6.0, Do::Set(1, |s| s.chill = 2)),
        (6.5, Do::Set(1, |s| s.chill = 3)),
        (7.0, Do::Set(1, |s| s.chill = 4)),
        (7.5, Do::Set(1, |s| s.frozen = true)),
        (
            11.0,
            Do::Cue(SpellCue::Impact {
                at: chest(1),
                normal: Vec3::Y,
                look: "stone".into(),
                scale: 0.8,
                color: [1.0; 3],
            }),
        ),
        (
            11.0,
            Do::Set(1, |s| {
                s.frozen = false;
                s.chill = 0
            }),
        ),
        (11.0, Do::Die(1, DamageKind::Cold)),
        (12.0, Do::Set(2, |s| s.shocked = true)),
        (13.5, Do::Set(2, |s| s.shocked = false)),
        (17.5, Do::Set(2, |s| s.rooted = true)),
        (18.0, Do::Mind(0, MindKind::Fear)),
        (18.0, Do::Set(0, |s| s.dread = 1.0)),
        (20.0, Do::Set(2, |s| s.rooted = false)),
        (21.0, Do::Set(0, |s| s.dread = 0.0)),
        (21.5, Do::Freeze(pond, 5.0, 20.0)),
        (25.0, Do::Grow(DVec3::new(4.0, 0.0, -4.0), 4.0, 2.0)),
        (27.5, Do::Mind(0, MindKind::Calm)),
        (29.0, Do::Set(3, |s| s.veil = 1.0)),
        (30.0, Do::Set(2, |s| s.bleeding = 0.5)),
        (30.0, Do::Set(0, |s| s.rot = 0.6)),
        (32.0, Do::Set(3, |s| s.veil = 0.0)),
        (33.0, Do::Freeze(pond, 5.0, -1.0)),
        (34.5, Do::Mind(2, MindKind::Frenzy)),
        (35.5, Do::Set(3, |s| s.staggered = true)),
        (36.2, Do::Set(3, |s| s.staggered = false)),
    ];
    // A shocked body throws a spark every 0.11 s.
    let mut t: f64 = 12.0;
    while t < 13.5 {
        let k = (t * 37.0).sin();
        moments.push((
            t,
            Do::Cue(SpellCue::Beam {
                from: chest(2) + DVec3::new(k * 0.5, 0.6, (1.0 - k.abs()) * 0.5),
                to: chest(2) + DVec3::new(-k * 0.4, -0.7, -(1.0 - k.abs()) * 0.4),
                look: "storm".into(),
                width_m: 0.05,
                secs: 0.09,
            }),
        ));
        t += 0.11;
    }
    // A lightning beam held on the third bandit: drawn for 2 s, then every half second.
    moments.push((
        14.0,
        Do::Cue(SpellCue::Beam {
            from: caster,
            to: chest(2),
            look: "storm".into(),
            width_m: 0.15,
            secs: 2.0,
        }),
    ));
    let mut t = 16.0;
    while t < 17.0 {
        moments.push((
            t,
            Do::Cue(SpellCue::Beam {
                from: caster,
                to: chest(2),
                look: "storm".into(),
                width_m: 0.15,
                secs: 0.5,
            }),
        ));
        t += 0.5;
    }
    moments.sort_by(|x, y| x.0.total_cmp(&y.0));
    let secs = 37.0f32;
    let total = (secs * fps as f32) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs + 1.0)
        .expect("start recording");
    let mut live: Vec<Option<Entity>> = looks.iter().map(|_| None).collect();
    let mut next = 0;
    for f in 0..total {
        let t = f as f64 / fps;
        for (i, k) in looks.iter().enumerate() {
            let on = t >= k.from && t < k.to;
            match (on, live[i]) {
                (true, None) => {
                    let e = app.world.spawn((
                        SpellLook {
                            look: k.look.into(),
                            role: SpellRole::Status,
                            scale: k.scale,
                            ..Default::default()
                        },
                        Transform::from_translation(chest(k.body)),
                    ));
                    live[i] = Some(e.id());
                }
                (false, Some(e)) => {
                    app.world.despawn(e);
                    live[i] = None;
                }
                _ => {}
            }
        }
        while next < moments.len() && t >= moments[next].0 {
            match &moments[next].1 {
                Do::Set(i, set) => {
                    set(&mut app.world.get_mut::<Statuses>(bodies[*i]).unwrap());
                }
                Do::Cue(c) => {
                    app.world.write_message(c.clone());
                }
                Do::Ignite(at, r) => {
                    app.world.write_message(IgniteRequest {
                        position: *at,
                        radius: *r,
                        temperature_c: 900.0,
                        source: None,
                    });
                }
                Do::Douse(at, kg) => {
                    app.world.write_message(Douse {
                        at: *at,
                        radius: 1.0,
                        water_kg: *kg,
                        velocity: Vec3::new(-3.0, -2.0, 0.0),
                        source: None,
                    });
                }
                Do::Freeze(at, r, s) => {
                    app.world.write_message(FreezeRequest {
                        center: *at,
                        radius_m: *r,
                        secs: *s,
                        source: None,
                    });
                }
                Do::Grow(at, r, s) => {
                    app.world.write_message(GrowthPulse {
                        center: *at,
                        radius_m: *r,
                        amount: 1.0,
                        secs: *s,
                        source: None,
                    });
                }
                Do::Mind(i, kind) => {
                    app.world.write_message(MindEffect {
                        target: bodies[*i],
                        kind: *kind,
                        secs: 3.0,
                        source: None,
                    });
                }
                Do::Die(i, cause) => {
                    app.world.write_message(Died {
                        entity: bodies[*i],
                        killer: None,
                        cause: *cause,
                        point: chest(*i),
                    });
                }
            }
            next += 1;
        }
        app.update();
        let msgs = app.world.resource::<Messages<engine_audio::AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("spell") || c.name.starts_with("aftermath") {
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
