//! A gale in the street (sound only). Three houses face you across a lane, with glazed
//! windows, a pair of open shutters, shut shutters and their doors. The wind rises from a
//! breeze to a full gale over the first 16 s and blows on into their fronts; at 32 s you step
//! in through the middle door and hear it from inside. `--before`: without the gale's
//! rattles and moans (the wind as it was). `--no-recordings`: no recorded wind (or anything
//! else recorded), the wind modelled alone.
//!
//! ```text
//! cargo run -p engine_audio --release --example gale -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec2, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{GameClock, Portal, PortalKind, Room, WeatherState, WorldPlugin};

const END_S: f64 = 48.0;
const RISE: (f64, f64) = (2.0, 16.0);
const STEP_IN: (f64, f64) = (30.0, 32.0);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("gale.wav"));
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
        gale: !before,
        bells: false,
        nature: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    let root = if args.iter().any(|a| a == "--no-recordings") {
        std::env::temp_dir().join("gale_no_recordings")
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    };
    app.insert_resource(engine_audio::recordings::Recordings::with_root(root));
    if let Some(mut c) = app.world.get_resource_mut::<GameClock>() {
        c.set_hour(15.0);
    }
    // Three houses south of the lane (their fronts on z = 0, facing +Z).
    let houses = ["house.west", "house.mid", "house.east"];
    for (k, name) in houses.iter().enumerate() {
        let x = (k as f32 - 1.0) * 9.0;
        app.world.spawn((
            Room::new(*name, Vec3::new(4.0, 1.5, 3.5)),
            Transform::from_xyz(x as f64, 1.5, -3.5),
        ));
        let opening = |kind: PortalKind, half: Vec2, glass: f32, open: f32| Portal {
            kind,
            half_size: half,
            open,
            glass,
            front: String::new(),
            back: name.to_string(),
        };
        app.world.spawn((
            opening(PortalKind::Door, Vec2::new(0.5, 1.05), 0.0, 0.0),
            Transform::from_xyz(x as f64, 1.05, 0.0),
        ));
        // A glazed window each side of the door; the west house's are shuttered, the east
        // one's shutters left open.
        for side in [-1.0f64, 1.0] {
            let (glass, open) = match k {
                0 => (0.0, 0.0),
                2 if side > 0.0 => (0.0, 1.0),
                _ => (0.8, 0.0),
            };
            app.world.spawn((
                opening(PortalKind::Window, Vec2::new(0.5, 0.6), glass, open),
                Transform::from_xyz(x as f64 + side * 2.4, 1.6, 0.0),
            ));
        }
    }
    let street = DVec3::new(1.5, 1.7, 5.0);
    let inside = DVec3::new(0.5, 1.7, -2.5);
    let ears = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_translation(street).looking_at(DVec3::new(0.0, 1.7, 0.0), Vec3::Y),
        ))
        .id();
    let weather = |app: &mut App, wind: f32| {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 15.0;
        w.precipitation_mm_h = 0.0;
        w.temperature_c = 8.0;
        w.gustiness = 0.7;
        // From the north, straight into the house fronts.
        w.wind = Vec3::new(0.0, 0.0, -wind);
    };
    weather(&mut app, 4.0);
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, END_S as f32 + 0.5)
        .expect("start recording");
    let total = (END_S * fps) as usize;
    for f in 0..total {
        let t = f as f64 / fps;
        let k = ((t - RISE.0) / (RISE.1 - RISE.0)).clamp(0.0, 1.0) as f32;
        weather(&mut app, 4.0 + 18.0 * k);
        let s = ((t - STEP_IN.0) / (STEP_IN.1 - STEP_IN.0)).clamp(0.0, 1.0);
        if let Some(mut tr) = app.world.get_mut::<Transform>(ears) {
            tr.translation = street.lerp(inside, s);
        }
        app.update();
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {} ({END_S:.0} s)", out.display());
}
