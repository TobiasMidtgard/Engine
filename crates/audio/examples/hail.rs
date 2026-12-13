//! Hail, sleet and a blizzard (sound only). You stand in a yard 12 m from a cottage: hail
//! comes down from 0 s (12 mm/h); at 12 s you step inside under its wooden roof, and out again
//! at 22 s; at 24 s it turns to sleet; at 32 s to snow, still at first, then the wind rises
//! from 2 to 18 m/s by 44 s, a blizzard. `--before`: hail and sleet as plain rain, snow silent
//! (as it was).
//!
//! ```text
//! cargo run -p engine_audio --release --example hail -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{PrecipitationKind, Room, WeatherState, WorldPlugin};

const END_S: f64 = 48.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("hail.wav"));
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
        water: false,
        moorings: false,
        frogs: false,
        bells: false,
        nature: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    let ears = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_xyz(0.0, 1.6, 12.0),
        ))
        .id();
    // A cottage 8 x 3 x 6 m (no roof collider: a plain wooden roof is assumed).
    app.world.spawn((
        Room::new("cottage", Vec3::new(4.0, 1.5, 3.0)),
        Transform::from_xyz(0.0, 1.5, 0.0),
    ));
    let weather = |app: &mut App, kind: PrecipitationKind, mm_h: f32, wind: f32| {
        let mut w = app.world.resource_mut::<WeatherState>();
        // As it was: hail and sleet fell as rain, and snow was not heard.
        let kind = match kind {
            PrecipitationKind::Hail | PrecipitationKind::Sleet if before => PrecipitationKind::Rain,
            k => k,
        };
        w.precipitation_kind = kind;
        w.precipitation_mm_h = mm_h;
        w.wind = Vec3::new(wind, 0.0, 0.0);
        w.temperature_c = if kind == PrecipitationKind::Snow {
            -4.0
        } else {
            2.0
        };
    };
    weather(&mut app, PrecipitationKind::Hail, 12.0, 1.5);
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, END_S as f32 + 0.5)
        .expect("start recording");
    let total = (END_S * fps) as usize;
    for f in 0..total {
        let t = f as f64 / fps;
        let at = if (12.0..22.0).contains(&t) {
            DVec3::new(0.0, 1.6, -1.0)
        } else {
            DVec3::new(0.0, 1.6, 12.0)
        };
        app.world.get_mut::<Transform>(ears).unwrap().translation = at;
        if t >= 32.0 {
            let wind = 2.0 + 16.0 * ((t - 34.0) / 10.0).clamp(0.0, 1.0) as f32;
            weather(&mut app, PrecipitationKind::Snow, 3.0, wind);
        } else if t >= 24.0 {
            weather(&mut app, PrecipitationKind::Sleet, 6.0, 2.0);
        }
        app.update();
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {} ({END_S:.0} s)", out.display());
}
