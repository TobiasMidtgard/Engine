//! Wild birds feeding (sound only): a lake shore meadow on a still spring morning, you
//! standing at the water's edge. Eight small birds peck in the grass 3 to 5 m to your right,
//! three rooks jab about 6 m ahead, three mallards dabble 12 m out on the lake, and a heron
//! stands in the shallows 10 m off to the left, striking at 5, 13, 19 and 26 s. At 24 s the
//! small birds go up.
//!
//! ```text
//! cargo run -p engine_audio --release --example feeding -- [out.wav] [--before]
//! ```
//!
//! The birds set NPC AI's wildlife bird params: `peck` (feeding; afloat, a duck upending),
//! `swim`, `fly`, their breed in `BodyRequest`. `--before` is as it was: only the morning and
//! the wings; `--alone` leaves the morning out.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, BodyRequest};
use engine_world::{WaterQuery, WaterSample, WeatherState, WorldPlugin};

/// A lake beyond z -9 m, its surface at 0.
struct Lake;

impl WaterQuery for Lake {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        (p.z < -9.0).then_some(WaterSample {
            surface_height: 0.0,
            depth: if p.z < -11.0 { 1.0 } else { 0.25 },
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

/// A bird: its body, where it is, afloat, when it feeds (windows of s), and when it goes up.
struct Bird {
    kind: Option<&'static str>,
    at: DVec3,
    swim: bool,
    feeds: Vec<(f64, f64)>,
    up: Option<f64>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let alone = args.iter().any(|a| a == "--alone");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("feeding.wav"));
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
        feeding: !before,
        bells: false,
        woods: false,
        nature: !alone,
        weather_ambience: !alone,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_world::Water(std::sync::Arc::new(Lake)));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 8.0;
        w.sun_direction = Vec3::new(0.6, 0.4, 0.2).normalize();
        w.wind = Vec3::new(0.3, 0.0, 0.1);
    }
    let mut birds: Vec<Bird> = Vec::new();
    for k in 0..8 {
        let a = k as f64 * 2.4;
        birds.push(Bird {
            kind: None,
            at: DVec3::new(4.0 + a.cos() * 1.2, 0.0, -2.0 + a.sin() * 1.2),
            swim: false,
            feeds: vec![(0.0, 24.0)],
            up: Some(24.0 + 0.012 * k as f64),
        });
    }
    for k in 0..3 {
        // Heads up a moment now and then.
        let o = k as f64 * 2.3;
        birds.push(Bird {
            kind: Some("rook"),
            at: DVec3::new(-3.0 + 1.4 * k as f64, 0.0, -6.0),
            swim: false,
            feeds: vec![(o, 9.0 + o), (11.0 + o, 21.0 + o), (23.0 + o, 40.0)],
            up: None,
        });
    }
    for k in 0..3 {
        let o = 1.5 + k as f64 * 2.1;
        birds.push(Bird {
            kind: Some("mallard"),
            at: DVec3::new(-2.0 + 2.0 * k as f64, 0.0, -12.0 - k as f64),
            swim: true,
            feeds: (0..5)
                .map(|n| {
                    let s = o + n as f64 * 6.2;
                    (s, s + 2.2 + 0.6 * k as f64)
                })
                .collect(),
            up: None,
        });
    }
    birds.push(Bird {
        kind: Some("heron"),
        at: DVec3::new(-7.0, 0.0, -10.2),
        swim: false,
        feeds: [5.0, 13.0, 19.0, 26.0]
            .iter()
            .map(|&s| (s, s + 0.7))
            .collect(),
        up: None,
    });
    let ids: Vec<Entity> = birds
        .iter()
        .map(|b| {
            let mut p = AnimationParams::default();
            p.set("fly", 0.0);
            p.set("peck", 0.0);
            p.set("swim", if b.swim { 1.0 } else { 0.0 });
            let mut e = app.world.spawn((p, Transform::from_translation(b.at)));
            if let Some(k) = b.kind {
                e.insert(BodyRequest::new(k));
            }
            e.id()
        })
        .collect();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.7, 0.0).looking_at(DVec3::new(0.0, 1.0, -10.0), Vec3::Y),
    ));
    let secs = 30.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        for (b, &e) in birds.iter().zip(&ids) {
            let flying = b.up.is_some_and(|u| t >= u);
            let feeding = !flying && b.feeds.iter().any(|&(s, f)| t >= s && t < f);
            let at = if let Some(u) = b.up.filter(|_| flying) {
                b.at + DVec3::new(4.0, 2.5, -3.0) * (t - u)
            } else {
                b.at
            };
            let mut p = app.world.get_mut::<AnimationParams>(e).unwrap();
            let set = |p: &mut AnimationParams, name: &str, v: f32| {
                if p.get(name) != v {
                    p.set(name, v);
                }
            };
            set(&mut p, "fly", if flying { 1.0 } else { 0.0 });
            set(&mut p, "peck", if feeding { 1.0 } else { 0.0 });
            set(
                &mut p,
                "flap",
                ((t * 16.0) % 1.0) as f32 * std::f32::consts::TAU,
            );
            app.world.get_mut::<Transform>(e).unwrap().translation = at;
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("feeding") || c.name.starts_with("wings"))
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    let mut counts: std::collections::BTreeMap<&str, usize> = Default::default();
    for (_, name) in &cues {
        *counts.entry(name.as_str()).or_default() += 1;
    }
    for (t, name) in cues.iter().filter(|c| !c.1.ends_with("peck")) {
        println!("{t:6.2}s  {name}");
    }
    println!("{counts:?}");
    println!(
        "wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
