//! Water you can hear (sound only). You stand in four places for 14 s each: on a lake shore
//! on a calm day, on the same shore in a strong wind (big waves), beside a brook, and beside
//! a river running fast over rocks.
//!
//! ```text
//! cargo run -p engine_audio --release --example waters -- [out.wav]
//! ```

use std::path::PathBuf;
use std::sync::Arc;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{
    Ground, GroundQuery, GroundSample, Water, WaterQuery, WaterSample, WeatherState, WorldPlugin,
};

/// Seconds in each place.
const STAY_S: f64 = 14.0;
/// The places, 1 km apart along x: (wind m/s, stream speed m/s; 0 = a lake shore instead).
const PLACES: [(f32, f32); 4] = [(1.0, 0.0), (9.0, 0.0), (1.0, 0.8), (1.0, 3.0)];

fn place(p: DVec3) -> (usize, f64) {
    let i = ((p.x + 500.0) / 1000.0).floor().clamp(0.0, 3.0) as usize;
    (i, p.x - 1000.0 * i as f64)
}

/// A lake east of x = 6 m in the first two places; a stream 2 m wide at x = -4 m in the
/// other two.
struct Shores;

impl GroundQuery for Shores {
    fn sample(&self, p: DVec3) -> Option<GroundSample> {
        let (i, x) = place(p);
        let height = if PLACES[i].1 == 0.0 {
            if x > 6.0 { -(x - 6.0) * 0.3 } else { 0.0 }
        } else if (x + 4.0).abs() < 1.0 {
            -0.5
        } else {
            0.0
        };
        Some(GroundSample {
            height,
            normal: Vec3::Y,
            surface: Default::default(),
        })
    }
}

impl WaterQuery for Shores {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        let (i, x) = place(p);
        let speed = PLACES[i].1;
        let (surface_height, depth, velocity) = if speed == 0.0 {
            if x <= 6.0 {
                return None;
            }
            (0.0, (x - 6.0) as f32 * 0.3, Vec3::ZERO)
        } else if (x + 4.0).abs() < 1.0 {
            (-0.1, 0.4, Vec3::new(0.0, 0.0, -speed))
        } else {
            return None;
        };
        Some(WaterSample {
            surface_height,
            depth,
            velocity,
            normal: Vec3::Y,
        })
    }
}

fn main() {
    let out = std::env::args()
        .skip(1)
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("waters.wav"));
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
        nature: false,
        town: false,
        room_crowds: false,
        frogs: false,
        weather_ambience: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(Ground(Arc::new(Shores)));
    app.insert_resource(Water(Arc::new(Shores)));
    let listener = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(3.0, 1.7, 0.0)))
        .id();
    let secs = STAY_S * PLACES.len() as f64;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    for f in 0..frames {
        let t = f as f64 / fps;
        let i = ((t / STAY_S) as usize).min(PLACES.len() - 1);
        {
            let mut w = app.world.resource_mut::<WeatherState>();
            w.time_of_day_h = 11.0;
            w.wind = Vec3::new(PLACES[i].0, 0.0, 0.0);
        }
        let x = if PLACES[i].1 == 0.0 { 3.0 } else { -1.0 };
        app.world
            .entity_mut(listener)
            .insert(Transform::from_xyz(1000.0 * i as f64 + x, 1.7, 0.0));
        app.update();
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    println!("wrote {}", out.display());
}
