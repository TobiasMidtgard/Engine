//! A sea of fog filling the harbour's basin (sound only). You stand on a quay with the open sea
//! beyond it on a calm early morning, the weather's ground fog nil. From 3 s the weather's sea
//! of fog (its `"fog_sea"` layer in `engine_world::Obscurance`) rises over the quay, up to its
//! top 40 m over the water by 10 s: the songbirds go quieter, the bell buoy out in the fairway
//! rings as the swell rolls it, and the foghorn on the headland sounds every 30 s (first at
//! about 14 s). `--before`: the same morning as audio heard it before the sea of fog counted
//! (only the weather's own ground fog did).
//!
//! ```text
//! cargo run -p engine_audio --release --example fog_sea -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use std::sync::Arc;

use engine_world::{
    GameClock, Obscurance, ObscuranceQuery, WaterQuery, WaterSample, WeatherState, WorldPlugin,
};

const END_S: f64 = 50.0;
const FOG: (f64, f64) = (3.0, 10.0);

/// The sea beyond the quay (z past 8 m), deepening out to 12 m.
struct Sea;

impl WaterQuery for Sea {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        (p.z > 8.0).then(|| WaterSample {
            surface_height: 0.0,
            depth: (2.5 + (p.z - 8.0) as f32 * 0.05).min(12.0),
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

/// The sea of fog: level, its top at `top` m, fog as thick as the weather's 120 m sight.
struct FogSea {
    top: f64,
}

impl FogSea {
    const EXTINCTION: f32 = 3.912 / 120.0;
}

impl ObscuranceQuery for FogSea {
    fn transmittance(&self, from: DVec3, to: DVec3) -> f32 {
        let inside = |p: DVec3| p.y < self.top;
        let share = match (inside(from), inside(to)) {
            (true, true) => 1.0,
            (false, false) => 0.0,
            _ => {
                let (lo, hi) = (from.y.min(to.y), from.y.max(to.y));
                ((self.top - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0)
            }
        };
        (-(Self::EXTINCTION as f64) * from.distance(to) * share).exp() as f32
    }

    fn extinction(&self, p: DVec3) -> f32 {
        if p.y < self.top {
            Self::EXTINCTION
        } else {
            0.0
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
        .unwrap_or_else(|| PathBuf::from("fog_sea.wav"));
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
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_world::Water(std::sync::Arc::new(Sea)));
    if let Some(mut c) = app.world.get_resource_mut::<GameClock>() {
        c.set_hour(7.0);
    }
    let set_weather = |app: &mut App, fog: f32| {
        if let Some(mut w) = app.world.get_resource_mut::<WeatherState>() {
            w.time_of_day_h = 7.0;
            w.wind = Vec3::new(2.5, 0.0, 1.0);
            w.temperature_c = 9.0;
            w.precipitation_mm_h = 0.0;
            w.fog = fog;
        }
    };
    set_weather(&mut app, 0.0);
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.7, 6.0).looking_at(DVec3::new(0.0, 1.7, 40.0), Vec3::Y),
    ));
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, END_S as f32 + 0.5)
        .expect("start recording");
    let total = (END_S * fps) as usize;
    for f in 0..total {
        let t = f as f64 / fps;
        let k = ((t - FOG.0) / (FOG.1 - FOG.0)).clamp(0.0, 1.0);
        set_weather(&mut app, 0.0);
        // The sea of fog rises from under the quay (2 m down) to 40 m over the water. Before,
        // audio heard only the weather's ground fog, so the layer might as well not be there.
        if !before {
            let top = -2.0 + 42.0 * k;
            app.world
                .resource_mut::<Obscurance>()
                .set("fog_sea", Arc::new(FogSea { top }));
        }
        app.update();
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {} ({END_S:.0} s)", out.display());
}
