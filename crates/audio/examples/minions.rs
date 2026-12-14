//! A summoner's fight (sound only): a stone golem climbs out of the floor ahead of you at
//! 0.5 s and lumbers forward, a torch crackling on its pillar beside you; two skeletons claw their way up at 2.5 s and run in; hellhounds
//! bound out of a hellgate torn open at 4.6 s (it shuts again at 19.5 s) and circle at the trot, growling; an imp flits round you from
//! 7 s; a wisp hangs humming over your shoulder from 10 s; the bone dragon beats over from 12 s.
//! Then they fall: the skeletons at 13 and 14 s, the hounds at 18 s, the imp at 20 s, the golem
//! at 21 s, the wisp at 24 s, the dragon at 25 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example minions -- [out.wav] [--before]
//! ```
//!
//! The creatures are known by the names magic gives them; `--before` turns their sounds off,
//! as it was until now.

use std::f64::consts::TAU;
use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{WeatherState, WorldPlugin};

/// One creature: its name, when it comes and falls, and where it is at a time.
struct Script {
    name: &'static str,
    from: f64,
    until: f64,
    path: fn(f64) -> DVec3,
}

fn lerp(a: DVec3, b: DVec3, k: f64) -> DVec3 {
    a + (b - a) * k.clamp(0.0, 1.0)
}

fn golem(t: f64) -> DVec3 {
    let start = DVec3::new(4.0, 0.0, -9.0);
    if t < 2.3 {
        // Climbing out of the floor.
        return start - DVec3::Y * 2.9 * (1.0 - (t - 0.5) / 1.8).clamp(0.0, 1.0);
    }
    lerp(start, DVec3::new(1.5, 0.0, -3.0), (t - 3.0) / 6.0)
}

fn skeleton_a(t: f64) -> DVec3 {
    let start = DVec3::new(-3.0, 0.0, -7.0);
    if t < 3.7 {
        return start - DVec3::Y * 1.95 * (1.0 - (t - 2.5) / 1.2).clamp(0.0, 1.0);
    }
    lerp(start, DVec3::new(-0.8, 0.0, -1.8), (t - 5.0) / 2.5)
}

fn skeleton_b(t: f64) -> DVec3 {
    let start = DVec3::new(-5.5, 0.0, -6.0);
    if t < 4.0 {
        return start - DVec3::Y * 1.95 * (1.0 - (t - 2.8) / 1.2).clamp(0.0, 1.0);
    }
    lerp(start, DVec3::new(-2.0, 0.0, -1.0), (t - 5.5) / 2.0)
}

fn circle(t: f64, middle: DVec3, r: f64, speed: f64, phase: f64) -> DVec3 {
    let a = phase + t * speed / r;
    middle + DVec3::new(a.cos() * r, 0.0, a.sin() * r)
}

fn hound_a(t: f64) -> DVec3 {
    circle(t - 6.0, DVec3::new(5.0, 0.0, -8.0), 5.0, 6.0, 0.0)
}

fn hound_b(t: f64) -> DVec3 {
    circle(t - 6.4, DVec3::new(5.0, 0.0, -8.0), 6.5, 6.0, 3.0)
}

fn imp(t: f64) -> DVec3 {
    let a = (t - 7.0) * TAU / 6.0;
    DVec3::new(
        a.cos() * 3.5,
        2.2 + 0.4 * (t * 2.3).sin(),
        -3.0 + a.sin() * 2.5,
    )
}

fn wisp(t: f64) -> DVec3 {
    DVec3::new(0.8, 1.9 + 0.1 * (t * 1.3).sin(), 0.6)
}

fn gate(_: f64) -> DVec3 {
    DVec3::new(6.0, 0.0, -12.0)
}

fn torch(_: f64) -> DVec3 {
    DVec3::new(-2.5, 1.3, -2.0)
}

fn dragon(t: f64) -> DVec3 {
    // Up from far off, round overhead, down to land.
    let a = (t - 12.0) * 0.55;
    let h = if t < 22.0 {
        9.0
    } else {
        9.0 * (1.0 - (t - 22.0) / 2.0).max(0.0)
    };
    DVec3::new(a.cos() * 16.0, h, -14.0 + a.sin() * 12.0)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("minions.wav"));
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
        minions: !before,
        bells: false,
        woods: false,
        nature: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 17.0;
        w.sun_direction = Vec3::new(-0.6, 0.4, 0.3).normalize();
        w.wind = Vec3::new(0.5, 0.0, 0.2);
    }
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let cast = [
        Script {
            name: "Torch bowl",
            from: 0.0,
            until: 99.0,
            path: torch,
        },
        Script {
            name: "Hellgate",
            from: 4.6,
            until: 19.5,
            path: gate,
        },
        Script {
            name: "Summoned golem",
            from: 0.5,
            until: 21.0,
            path: golem,
        },
        Script {
            name: "Skeleton warrior",
            from: 2.5,
            until: 13.0,
            path: skeleton_a,
        },
        Script {
            name: "Skeleton warrior",
            from: 2.8,
            until: 14.0,
            path: skeleton_b,
        },
        Script {
            name: "Hellhound",
            from: 6.0,
            until: 18.0,
            path: hound_a,
        },
        Script {
            name: "Hellhound",
            from: 6.4,
            until: 18.2,
            path: hound_b,
        },
        Script {
            name: "Imp",
            from: 7.0,
            until: 20.0,
            path: imp,
        },
        Script {
            name: "Summoned wisp",
            from: 10.0,
            until: 24.0,
            path: wisp,
        },
        Script {
            name: "Bone dragon",
            from: 12.0,
            until: 25.0,
            path: dragon,
        },
    ];
    let mut alive: Vec<Option<Entity>> = vec![None; cast.len()];
    let secs = 27.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    for f in 0..(secs * fps) as usize {
        let t = f as f64 / fps;
        for (k, c) in cast.iter().enumerate() {
            match alive[k] {
                None if t >= c.from && t < c.until => {
                    let p = (c.path)(t);
                    alive[k] = Some(
                        app.world
                            .spawn((Name::new(c.name), Transform::from_translation(p)))
                            .id(),
                    );
                }
                Some(e) if t >= c.until => {
                    app.world.despawn(e);
                    alive[k] = None;
                }
                Some(e) => {
                    app.world.get_mut::<Transform>(e).unwrap().translation = (c.path)(t);
                }
                None => {}
            }
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("minion")
                && (std::env::var("ALL").is_ok() || !c.name.ends_with(".step"))
            {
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
