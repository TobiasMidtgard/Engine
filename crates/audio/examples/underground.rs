//! Walking into a cave and then a barrow (sound only): out on the hillside in a breeze, in
//! through the cave mouth to the dripping chamber, out again; then down into a barrow's dry
//! stone hall, where grit trickles and the stones settle.
//!
//! ```text
//! cargo run -p engine_audio --release --example underground -- [out.wav]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{Room, RoomBox, WeatherState, WorldPlugin};

fn main() {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("underground.wav"));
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
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 15.0;
        w.sun_direction = Vec3::new(-0.5, 0.6, 0.3).normalize();
        w.precipitation_mm_h = 0.0;
        w.wind = Vec3::new(4.0, 0.0, 1.5);
    }
    // The cave: a chamber 16 m by 20 m, 6 m high, its mouth at z = 0.
    app.world.spawn((
        Room {
            name: "hill.cave.chamber".into(),
            boxes: vec![RoomBox {
                center: Vec3::ZERO,
                half_extents: Vec3::new(8.0, 3.0, 10.0),
            }],
            indoor: true,
            reverb_s: 3.5,
            ..Default::default()
        },
        Transform::from_xyz(0.0, 2.0, -10.0),
    ));
    // The barrow: a long stone hall, 6 m by 16 m, 3 m high, off to the east.
    app.world.spawn((
        Room {
            name: "ruthven.barrow.hall".into(),
            boxes: vec![RoomBox {
                center: Vec3::ZERO,
                half_extents: Vec3::new(3.0, 1.5, 8.0),
            }],
            indoor: true,
            reverb_s: 2.2,
            ..Default::default()
        },
        Transform::from_xyz(200.0, 1.5, -8.0),
    ));
    let you = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 6.0)))
        .id();
    // Where you are at time t: up the hill to the cave mouth, in, out; then the barrow.
    let path = |t: f64| -> DVec3 {
        let walk = |from: DVec3, to: DVec3, t0: f64, t1: f64| {
            from + (to - from) * ((t - t0) / (t1 - t0)).clamp(0.0, 1.0)
        };
        if t < 24.0 {
            if t < 18.0 {
                walk(
                    DVec3::new(0.0, 1.7, 6.0),
                    DVec3::new(0.0, 1.7, -12.0),
                    2.0,
                    10.0,
                )
            } else {
                walk(
                    DVec3::new(0.0, 1.7, -12.0),
                    DVec3::new(0.0, 1.7, 6.0),
                    18.0,
                    24.0,
                )
            }
        } else {
            walk(
                DVec3::new(200.0, 1.7, 4.0),
                DVec3::new(200.0, 1.7, -10.0),
                26.0,
                31.0,
            )
        }
    };
    let secs = 48.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    for f in 0..(secs * fps) as usize {
        let t = f as f64 / fps;
        app.world.get_mut::<Transform>(you).unwrap().translation = path(t);
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("underground") {
                println!("{t:5.1} s  {} {:?}", c.name, c.position);
            }
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
