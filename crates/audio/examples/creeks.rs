//! Creeks along a valley (sound only): you walk 60 s up a side valley at a steady pace. You
//! start on the bank of the main stream (6 m wide, slow over a gentle bed), follow a side creek
//! (2 m wide) up from where it joins, past where its bed steepens into steps and pools, and
//! end beside a headwater brook (1 m wide) tumbling down in a cascade.
//!
//! ```text
//! cargo run -p engine_audio --release --example creeks -- [out.wav] [--before]
//! ```
//!
//! The creeks are the terrain's (`engine_world::terrain::Creeks`), here a small network of the
//! example's own. `--before` is as it was: the water module draws creeks without simulating
//! them, so nothing heard them.

use std::path::PathBuf;
use std::sync::Arc;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec2, DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::terrain::{CreekPoint, CreekQuery, CreekReach, CreekSample, Creeks};
use engine_world::{WeatherState, WorldPlugin};

/// Three reaches: the main stream along X, a side creek up Z from it, and a brook above.
struct Valley(Vec<CreekReach>);

impl Valley {
    fn new() -> Self {
        let reach = |id, pts: Vec<(f64, f64, f64)>, w: f32, d: f32, q: f32| CreekReach {
            id,
            order: 1,
            points: pts
                .into_iter()
                .map(|(x, y, z)| CreekPoint {
                    at: DVec3::new(x, y, z),
                    width_m: w,
                    depth_m: d,
                    flow_m3_s: q,
                })
                .collect(),
        };
        // The main stream: gentle, wide.
        let main = reach(
            1,
            (0..=12)
                .map(|i| (-120.0 + i as f64 * 20.0, 10.0 - i as f64 * 0.06, -4.0))
                .collect(),
            6.0,
            0.7,
            2.8,
        );
        // The side creek: up Z from the main stream, gentle then stepping (slope 0.045).
        let side = reach(
            2,
            (0..=10)
                .rev()
                .map(|i| {
                    let z = i as f64 * 12.0;
                    let y = if z < 50.0 {
                        10.0 + z * 0.01
                    } else {
                        10.5 + (z - 50.0) * 0.045
                    };
                    (6.0 + (z * 0.08).sin() * 3.0, y, z)
                })
                .collect(),
            2.0,
            0.35,
            0.4,
        );
        // The brook: a cascade above (slope 0.1).
        let brook = reach(
            3,
            (0..=8)
                .rev()
                .map(|i| {
                    let z = 120.0 + i as f64 * 10.0;
                    (6.0 + (z * 0.08).sin() * 3.0, 13.2 + (z - 120.0) * 0.1, z)
                })
                .collect(),
            1.1,
            0.25,
            0.12,
        );
        Valley(vec![main, side, brook])
    }
}

impl CreekQuery for Valley {
    fn nearest(&self, _p: DVec3, _within_m: f32) -> Option<CreekSample> {
        None
    }

    fn reaches(&self, lo: DVec2, hi: DVec2, out: &mut Vec<CreekReach>) {
        for r in &self.0 {
            if r.points
                .iter()
                .any(|p| (lo.x..=hi.x).contains(&p.at.x) && (lo.y..=hi.y).contains(&p.at.z))
            {
                out.push(r.clone());
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("creeks.wav"));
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
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    if !before {
        app.insert_resource(Creeks(Arc::new(Valley::new())));
    }
    // The path: along the main stream's bank, then up beside the side creek and the brook,
    // 3 m off its line.
    let path = |t: f64| -> DVec3 {
        let z = if t < 8.0 { 0.0 } else { (t - 8.0) * 3.4 };
        let x = if t < 8.0 {
            -30.0 + t * 4.4
        } else {
            6.0 + (z * 0.08).sin() * 3.0 + 3.0
        };
        DVec3::new(x, 13.0 + z * 0.05, z)
    };
    let me = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_translation(path(0.0)).looking_at(path(1.0), Vec3::Y),
        ))
        .id();
    let secs = 60.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        {
            let mut w = app.world.resource_mut::<WeatherState>();
            w.time_of_day_h = 11.0;
            w.precipitation_mm_h = 0.0;
        }
        *app.world.get_mut::<Transform>(me).unwrap() =
            Transform::from_translation(path(t)).looking_at(path(t + 0.5), Vec3::Y);
        app.update();
        if i % (10 * fps as usize) == 0 {
            println!(
                "{t:5.1}s  at z {:5.1}  heard {}",
                path(t).z,
                app.world
                    .resource::<engine_audio::creeks::CreekVoices>()
                    .heard()
            );
        }
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    println!(
        "wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
