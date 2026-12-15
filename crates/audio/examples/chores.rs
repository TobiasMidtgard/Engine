//! Chores in the street (sound only): the neighbour sweeps her step beside you, stops to lean
//! on the broom for a word from 6 to 10 s and sweeps on; across the way a cloth is shaken out
//! at 9 s and again at 12.4 s; down the street a man splits firewood at his block, a stroke
//! every two seconds or so, and gathers the pieces up at the end.
//!
//! ```text
//! cargo run -p engine_audio --release --example chores -- [out.wav] [--before] [--snow]
//! ```
//!
//! The chores are the NPC AI's params and triggers (`sweep`, `axe`, `shake_cloth`, `chop`,
//! `gather_logs`); `--before` turns their sounds off, as they were until now. `--snow` lays
//! 10 cm of snow over the street, so the neighbour is clearing her front.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::Vec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{SurfaceLayers, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let snow = args.iter().any(|a| a == "--snow");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("chores.wav"));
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
        chores: !before,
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
        w.time_of_day_h = 7.5;
        w.sun_direction = Vec3::new(-0.7, 0.3, 0.3).normalize();
        w.wind = Vec3::new(1.5, 0.0, 0.5);
        if snow {
            w.temperature_c = -2.0;
        }
    }
    if snow {
        let mut s = app.world.resource_mut::<SurfaceLayers>();
        for x in -25..=25 {
            for z in -25..=25 {
                s.modify(
                    engine_core::math::DVec3::new(x as f64, 0.0, z as f64),
                    |c| c.snow_m = 0.1,
                );
            }
        }
    }
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let sweeper = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(2.5, 0.0, -1.5),
        ))
        .id();
    let shaker = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(-6.0, 0.0, -8.0),
        ))
        .id();
    let chopper = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(9.0, 0.0, -14.0),
        ))
        .id();
    let secs = 22.0;
    let chops = [2.0, 4.1, 6.0, 8.2, 10.3, 12.2, 14.4, 16.3];
    let mut events: Vec<(f64, Entity, &str)> =
        chops.iter().map(|&t| (t, chopper, "chop")).collect();
    events.extend([
        (9.0, shaker, "shake_cloth"),
        (12.4, shaker, "shake_cloth"),
        (17.5, chopper, "gather_logs"),
    ]);
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut sent = 0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    for f in 0..(secs * fps) as usize {
        let t = f as f64 / fps;
        let sweeping = (0.5..6.0).contains(&t) || (10.0..19.0).contains(&t);
        app.world
            .get_mut::<AnimationParams>(sweeper)
            .unwrap()
            .set("sweep", if sweeping { 1.0 } else { 0.0 });
        app.world
            .get_mut::<AnimationParams>(chopper)
            .unwrap()
            .set("axe", if (1.5..17.4).contains(&t) { 1.0 } else { 0.0 });
        while sent < events.len() && events[sent].0 <= t {
            let (_, who, name) = events[sent];
            app.world.write_message(AnimationTrigger {
                entity: who,
                name: name.into(),
            });
            sent += 1;
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("chores") && c.name != "chores.sweep" {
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
