//! Dart traps in a barrow (sound only): you walk down the stone hall, spot a pressure plate at
//! 2 s and disarm it at 4 s, walk on, step on a hidden one at 9 s (every dart misses), then on
//! another at 13 s that finds you.
//!
//! ```text
//! cargo run -p engine_audio --release --example traps -- [out.wav] [--before]
//! ```
//!
//! The moments are the RPG's story events (`trap_found`, `trap_disarmed`, `trap_sprung` with
//! the damage done); `--before` turns trap sounds off, as they were until now.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{
    ContactKind, GroundContact, Room, RoomBox, StoryEvent, SurfaceMaterials, WeatherState,
    WorldPlugin,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("traps.wav"));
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
        traps: !before,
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
        w.time_of_day_h = 15.0;
        w.sun_direction = Vec3::new(-0.5, 0.6, 0.3).normalize();
        w.wind = Vec3::new(3.0, 0.0, 1.0);
    }
    // The barrow's hall: 6 m by 30 m, 3 m high, along -Z.
    app.world.spawn((
        Room {
            name: "ruthven.barrow.hall".into(),
            boxes: vec![RoomBox {
                center: Vec3::ZERO,
                half_extents: Vec3::new(3.0, 1.5, 15.0),
            }],
            indoor: true,
            reverb_s: 2.2,
            ..Default::default()
        },
        Transform::from_xyz(0.0, 1.5, -14.0),
    ));
    let you = app.world.spawn(Transform::from_xyz(0.0, 0.0, 0.0)).id();
    let ears = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    // Three plates down the hall.
    let plates: Vec<Entity> = [-3.0, -9.0, -14.5]
        .into_iter()
        .map(|z| app.world.spawn(Transform::from_xyz(0.0, 0.0, z)).id())
        .collect();
    // (from s, walking speed m/s along -Z)
    let plan: [(f64, f64); 6] = [
        (0.0, 1.1),
        (1.8, 0.0),
        (6.0, 1.1),
        (9.0, 0.0),
        (10.5, 1.1),
        (13.0, 0.0),
    ];
    let events: [(f64, &str, usize, f64); 4] = [
        (2.0, "trap_found", 0, 1.0),
        (4.0, "trap_disarmed", 0, 1.0),
        (9.0, "trap_sprung", 1, 0.0),
        (13.0, "trap_sprung", 2, 12.0),
    ];
    let secs = 16.0;
    let stone = app.world.resource::<SurfaceMaterials>().id("stone");
    let mut z = 1.0;
    let mut next_step = 0.2;
    let mut foot = 1.0;
    let mut sent = 0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    for f in 0..(secs * fps) as usize {
        let t = f as f64 / fps;
        let &(_, speed) = plan.iter().rev().find(|p| p.0 <= t).unwrap();
        z -= speed / fps;
        app.world.get_mut::<Transform>(you).unwrap().translation = DVec3::new(0.0, 0.0, z);
        app.world.get_mut::<Transform>(ears).unwrap().translation = DVec3::new(0.0, 1.7, z);
        if speed > 0.0 && t >= next_step {
            foot = -foot;
            app.world.write_message(GroundContact {
                position: DVec3::new(0.12 * foot, 0.0, z),
                normal: Vec3::Y,
                size: [0.1, 0.27],
                yaw: 0.0,
                load_kg: 75.0,
                speed: speed as f32,
                kind: ContactKind::Foot,
                surface: stone,
                entity: Some(you),
            });
            next_step = t + 0.6;
        }
        while sent < events.len() && events[sent].0 <= t {
            let (_, kind, plate, damage) = events[sent];
            app.world.write_message(StoryEvent {
                kind: kind.into(),
                actor: Some(you),
                target: Some(plates[plate]),
                item: "darts".into(),
                place: "ruthven_barrow".into(),
                amount: damage,
            });
            sent += 1;
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("trap") {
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
