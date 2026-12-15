//! Drains and flumes pouring (sound only): an evening walk along a town canal. A drain spouts
//! from the quay wall into the canal at 6 m, a downpipe gushes onto the cobbles at 14 m, a thin
//! trickle runs from a crack at 22 m, and at the far end a tannery's sluice roars into the
//! water. You walk the quay from 0 to 44 m in 36 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example drains -- [out.wav] [--before]
//! ```
//!
//! The pours are the water module's `WaterPour`s, written every 0.4 s per outfall near the
//! camera; `--before` writes none, as until now: the outfalls poured in silence.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{WaterPour, WaterQuery, WaterSample, WeatherState, WorldPlugin};

/// The canal beyond z -2.5 m, its surface 1.5 m below the quay.
struct Canal;

impl WaterQuery for Canal {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        (p.z < -2.5).then_some(WaterSample {
            surface_height: -1.5,
            depth: 2.0,
            velocity: Vec3::new(0.2, 0.0, 0.0),
            normal: Vec3::Y,
        })
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("drains.wav"));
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
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_world::Water(std::sync::Arc::new(Canal)));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 20.0;
        w.sun_direction = Vec3::new(-0.8, 0.06, 0.3).normalize();
        w.wind = Vec3::new(0.4, 0.0, 0.1);
    }
    // (where the stream lands, l/s, drop m).
    let outfalls: [(DVec3, f32, f32); 4] = [
        (DVec3::new(6.0, -1.5, -3.2), 3.0, 1.4),
        (DVec3::new(14.0, 0.0, 1.5), 1.6, 3.5),
        (DVec3::new(22.0, 0.0, 1.2), 0.25, 1.0),
        (DVec3::new(42.0, -1.5, -4.0), 70.0, 2.5),
    ];
    let lips: Vec<Entity> = outfalls
        .iter()
        .map(|(at, ..)| app.world.spawn(Transform::from_translation(*at)).id())
        .collect();
    let ears = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let secs = 36.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        if !before && i % 24 == 0 {
            for (k, (at, flow, drop)) in outfalls.iter().enumerate() {
                app.world.write_message(WaterPour {
                    position: *at,
                    flow_l_s: *flow,
                    drop_m: *drop,
                    source: Some(lips[k]),
                });
            }
        }
        let x = 44.0 * t / secs;
        app.world.get_mut::<Transform>(ears).unwrap().translation = DVec3::new(x, 1.7, 0.0);
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("pour"))
                .map(|c| (t, c.name.clone())),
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
