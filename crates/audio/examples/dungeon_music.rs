//! Music in a barrow (sound only): you climb to the barrow's door by day with the village's
//! music playing, find the barrow at 7 s (its sting), go in at 12 s, where the barrow's own
//! dark music takes over, fight its lord from 30 s and beat it at 44 s (the cleared sting; the
//! fight's music stops with it).
//!
//! ```text
//! cargo run -p engine_audio --release --example dungeon_music -- [out.wav] [--before]
//! ```
//!
//! Run it from the repository root after `cargo run -p fetch-assets -- audio` (the music is
//! fetched). The moments are the RPG's story events (`dungeon_entered`, `dungeon_cleared`);
//! `--before` takes the dungeon music and the stings out of the library, as it was until now.

use std::path::PathBuf;

use engine_audio::{
    Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings, MusicLibrary, MusicState,
};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{
    AttackEvent, AttackKind, ContactKind, GameClock, GroundContact, Room, RoomBox, StoryEvent,
    SurfaceMaterials, WeatherState, WorldPlugin,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("dungeon_music.wav"));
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
        music_library: "audio/music.json".into(),
        bells: false,
        woods: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from("assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 16.0;
        w.sun_direction = Vec3::new(-0.5, 0.5, 0.3).normalize();
        w.wind = Vec3::new(2.0, 0.0, 1.0);
    }
    app.insert_resource(GameClock::at(3, 16.0));
    // The barrow's hall: 6 m by 30 m, 3 m high, along -Z from its door at z = 1.
    app.world.spawn((
        Room {
            name: "barrow.hall".into(),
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
    let you = app.world.spawn(Transform::from_xyz(0.0, 0.0, 10.0)).id();
    let ears = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_xyz(0.0, 1.7, 10.0),
        ))
        .id();
    let lord = app.world.spawn(Transform::from_xyz(0.0, 0.0, -22.0)).id();
    // (from s, walking speed m/s along -Z)
    let plan: [(f64, f64); 5] = [
        (0.0, 1.15),
        (7.0, 0.0),
        (12.0, 1.1),
        (30.0, 0.0),
        (46.0, 0.0),
    ];
    let secs = 58.0;
    let stone = app.world.resource::<SurfaceMaterials>().id("stone");
    let grass = app.world.resource::<SurfaceMaterials>().id("grass");
    let mut z = 10.0;
    let mut next_step = 0.2;
    let mut next_blow = 30.0;
    let mut foot = 1.0;
    let (mut found, mut cleared) = (false, false);
    app.update();
    if before {
        let mut lib = app.world.resource_mut::<MusicLibrary>();
        lib.stings.clear();
        lib.rooms.retain(|r| r.mood != "dungeon");
    }
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut said = String::new();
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
                surface: if z < 1.0 { stone } else { grass },
                entity: Some(you),
            });
            next_step = t + 0.6;
        }
        // The barrow's lord comes at you: blow after blow until it falls.
        if (30.0..44.0).contains(&t) && t >= next_blow {
            let (attacker, target) = if (next_blow * 2.0) as i64 % 2 == 0 {
                (lord, you)
            } else {
                (you, lord)
            };
            app.world.write_message(AttackEvent {
                attacker,
                target: Some(target),
                windup_secs: 0.4,
                reach: 2.0,
                kind: AttackKind::Melee,
            });
            next_blow += 1.5;
        }
        if t >= 7.0 && !found {
            found = true;
            app.world.write_message(StoryEvent {
                kind: "dungeon_entered".into(),
                actor: Some(you),
                place: "barrows_of_ruthven".into(),
                amount: 1.0,
                ..Default::default()
            });
        }
        if t >= 44.0 && !cleared {
            cleared = true;
            app.world.write_message(StoryEvent {
                kind: "dungeon_cleared".into(),
                actor: Some(you),
                item: "killed".into(),
                place: "barrows_of_ruthven".into(),
                amount: 1.0,
                ..Default::default()
            });
        }
        app.world.get_mut::<Transform>(lord).unwrap().translation =
            DVec3::new(0.0, 0.0, (z - 1.5).max(-22.0));
        app.update();
        let m = app.world.resource::<MusicState>();
        let now = format!("{} ({}) {} {}", m.mood, m.why, m.track, m.sting);
        if now != said {
            println!("{t:5.1} s  {now}");
            said = now;
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
