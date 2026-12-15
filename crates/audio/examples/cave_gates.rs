//! The cave works (sound only): in a cave you strike an ore seam three times from 0.5 s, pull
//! a lever at 6 s and the iron gate ahead winds up, go through and pull the far lever at
//! 13.2 s so it slams down behind you, feel a draught through loose stones at 17.5 s and pull
//! them down at 21 s, then turn a key in a second gate at 30 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example cave_gates -- [out.wav] [--before]
//! ```
//!
//! The moments are the RPG's story events (`ore_struck`, `gate_opened`, `gate_shut`,
//! `hidden_found`, `hidden_way`, `gate_unlocked`); `--before` turns these sounds off, as they
//! were until now.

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
        .unwrap_or_else(|| PathBuf::from("cave_gates.wav"));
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
        gates: !before,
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
        w.time_of_day_h = 14.0;
        w.sun_direction = Vec3::new(-0.5, 0.6, 0.3).normalize();
    }
    // A cave passage 5 m wide and 4 m high, 40 m along -Z.
    app.world.spawn((
        Room {
            name: "cave.smugglers_cut.passage".into(),
            boxes: vec![RoomBox {
                center: Vec3::ZERO,
                half_extents: Vec3::new(2.5, 2.0, 20.0),
            }],
            indoor: true,
            reverb_s: 3.0,
            ..Default::default()
        },
        Transform::from_xyz(0.0, 2.0, -18.0),
    ));
    let you = app.world.spawn(Transform::from_xyz(0.0, 0.0, 0.0)).id();
    let ears = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let seam = app.world.spawn(Transform::from_xyz(-1.6, 1.2, -0.8)).id();
    let gate = app.world.spawn(Transform::from_xyz(0.0, 0.0, -5.0)).id();
    let stones = app.world.spawn(Transform::from_xyz(2.4, 0.5, -10.6)).id();
    let gate2 = app.world.spawn(Transform::from_xyz(0.0, 0.0, -20.0)).id();
    // (from s, walking speed m/s along -Z)
    let plan: [(f64, f64); 9] = [
        (0.0, 0.0),
        (3.6, 1.1),
        (5.6, 0.0),
        (9.0, 1.1),
        (13.0, 0.0),
        (14.0, 1.1),
        (17.0, 0.0),
        (22.5, 1.1),
        (29.5, 0.0),
    ];
    let events: [(f64, &str, Entity); 8] = [
        (0.5, "ore_struck", seam),
        (1.6, "ore_struck", seam),
        (2.7, "ore_struck", seam),
        (6.0, "gate_opened", gate),
        (13.2, "gate_shut", gate),
        (17.5, "hidden_found", stones),
        (21.0, "hidden_way", stones),
        (30.0, "gate_unlocked", gate2),
    ];
    let secs = 35.0;
    let mut z = 0.0;
    let mut next_step = 0.0;
    let mut foot = 1.0;
    let mut sent = 0;
    // The gates' bars: how far up (0..1) and where they are going.
    let mut lift = [0.0f32, 0.0];
    let mut want = [0.0f32, 0.0];
    app.update();
    let stone = app.world.resource::<SurfaceMaterials>().id("rock");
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
            let (_, kind, target) = events[sent];
            match kind {
                "gate_opened" => want[0] = 1.0,
                "gate_shut" => want[0] = 0.0,
                "gate_unlocked" => want[1] = 1.0,
                _ => {}
            }
            app.world.write_message(StoryEvent {
                kind: kind.into(),
                actor: Some(you),
                target: Some(target),
                item: if kind == "ore_struck" {
                    "iron_ore".into()
                } else {
                    String::new()
                },
                place: "smugglers_cut".into(),
                amount: 1.0,
            });
            sent += 1;
        }
        // The bars slide at 0.4 a second, 2.2 m all the way.
        for (k, g) in [gate, gate2].into_iter().enumerate() {
            let step = 0.4 / fps as f32;
            lift[k] += (want[k] - lift[k]).clamp(-step, step);
            app.world.get_mut::<Transform>(g).unwrap().translation.y = f64::from(lift[k] * 2.2);
        }
        app.update();
        if std::env::var("ALL").is_ok() {
            let msgs = app.world.resource::<Messages<AudioCue>>();
            for c in msgs.iter_current_update_messages() {
                if !c.name.starts_with("step") {
                    println!("{t:5.1} s  {}", c.name);
                }
            }
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
