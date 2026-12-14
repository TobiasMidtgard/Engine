//! Dusk at the edge of the wood (sound only): rabbits feed by their warren a few meters ahead;
//! at 2 s one sees you, thumps and makes for its hole, and the others bolt after it. Further
//! off a boar lies down in its wallow at 5 s and rolls in the mud, grunting now and then; at
//! 16 s it gets up, goes to its tree and rubs the mud off on the bark until 23 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example doings -- [out.wav] [--before]
//! ```
//!
//! The doings are the NPC AI's [`AnimalCall`]s `thump`, `bolt`, `wallow` and `rub`;
//! `--before` leaves them out, as it was until now (only the boar's grunts are heard).

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{AnimalCall, WeatherState, WorldPlugin};

/// Where an animal is at `t`: from `a` to `b` between `t0` and `t1`.
fn along(t: f64, t0: f64, t1: f64, a: DVec3, b: DVec3) -> DVec3 {
    let k = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
    a.lerp(b, k)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("doings.wav"));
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
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 20.5;
        w.sun_direction = Vec3::new(-0.9, 0.05, 0.3).normalize();
        w.wind = Vec3::new(0.8, 0.0, 0.3);
    }
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    // The rabbits, each from where it feeds to its hole, and when it runs.
    let rabbits = [
        (
            DVec3::new(3.0, 0.0, -5.0),
            DVec3::new(6.5, 0.0, -9.0),
            2.0,
            "thump",
        ),
        (
            DVec3::new(1.5, 0.0, -6.5),
            DVec3::new(4.0, 0.0, -10.0),
            2.35,
            "bolt",
        ),
        (
            DVec3::new(5.0, 0.0, -4.0),
            DVec3::new(8.0, 0.0, -7.5),
            2.6,
            "bolt",
        ),
    ]
    .map(|(a, b, t, call)| {
        let e = app.world.spawn(Transform::from_translation(a)).id();
        (e, a, b, t, call)
    });
    let (mud, tree, away) = (
        DVec3::new(-7.0, 0.0, -11.0),
        DVec3::new(-4.5, 0.0, -14.5),
        DVec3::new(-12.0, 0.0, -24.0),
    );
    let boar = app
        .world
        .spawn(Transform::from_translation(DVec3::new(-11.0, 0.0, -9.0)))
        .id();
    let secs = 26.0;
    let mut boar_calls: Vec<(f64, &str)> = vec![
        (4.2, "grunt"),
        (8.0, "grunt"),
        (11.5, "grunt"),
        (19.0, "grunt"),
        (22.0, "grunt"),
    ];
    if !before {
        boar_calls.extend([(5.0, "wallow"), (16.6, "rub")]);
    }
    boar_calls.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut sent, mut ran) = (0, [false; 3]);
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    for f in 0..(secs * fps) as usize {
        let t = f as f64 / fps;
        for (k, &(e, a, b, t0, call)) in rabbits.iter().enumerate() {
            let p = along(t, t0, t0 + 0.9, a, b);
            app.world.get_mut::<Transform>(e).unwrap().translation = p;
            if t >= t0 && !ran[k] {
                ran[k] = true;
                if !before {
                    app.world.write_message(AnimalCall {
                        entity: e,
                        position: p + DVec3::Y * 0.25,
                        species: "rabbit".into(),
                        call: call.into(),
                        urgency: 0.6,
                    });
                }
            }
        }
        // To the wallow, lying in it, up to the tree, rubbing, and away.
        let p = if t < 4.5 {
            along(t, 0.0, 4.5, DVec3::new(-11.0, 0.0, -9.0), mud)
        } else if t < 15.5 {
            mud
        } else if t < 16.5 {
            along(t, 15.5, 16.5, mud, tree)
        } else if t < 23.0 {
            tree
        } else {
            along(t, 23.0, 26.0, tree, away)
        };
        app.world.get_mut::<Transform>(boar).unwrap().translation = p;
        while sent < boar_calls.len() && boar_calls[sent].0 <= t {
            app.world.write_message(AnimalCall {
                entity: boar,
                position: p + DVec3::Y * 0.7,
                species: "boar".into(),
                call: boar_calls[sent].1.into(),
                urgency: 0.1,
            });
            sent += 1;
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("doings") {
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
