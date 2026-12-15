//! Work in caves and dungeons (sound only): a crypt under an old keep, you standing in it. A torch
//! bearer walks past from 10 m off between 0 and 9 s; a miner 4 m off to the left works a
//! seam from 1 s to 9 s; from 10 s a thief kneels at a door 2 m ahead picking its lock, and
//! at 17.5 s the pick snaps; at 21 s it opens a chest beside you; at 27 s someone 5 m off to
//! the right hauls a lever down.
//!
//! ```text
//! cargo run -p engine_audio --release --example delve -- [out.wav] [--before]
//! ```
//!
//! The moves are Animation's delving clips: the game's `carry_torch`, `mine` and `pick_lock`
//! params and its `pick_snap`, `open_chest` and `pull_lever` triggers. `--before` is as it was:
//! the hall only.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{Room, RoomBox, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("delve.wav"));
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
        delve: !before,
        bells: false,
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.resource_mut::<WeatherState>().time_of_day_h = 22.0;
    // A vaulted hall 12 m by 24 m, 6 m high.
    app.world.spawn((
        Room {
            name: "crypt.old_keep.undercroft".into(),
            boxes: vec![RoomBox {
                center: Vec3::ZERO,
                half_extents: Vec3::new(6.0, 3.0, 12.0),
            }],
            indoor: true,
            reverb_s: 2.2,
            ..Default::default()
        },
        Transform::from_xyz(0.0, 3.0, -6.0),
    ));
    let facing = |p: DVec3, to: DVec3| Transform::from_translation(p).looking_at(to, Vec3::Y);
    let mut body = |p: DVec3, to: DVec3| {
        app.world
            .spawn((AnimationParams::default(), facing(p, to)))
            .id()
    };
    let bearer = body(DVec3::new(1.5, 0.0, -10.0), DVec3::new(1.5, 0.0, 10.0));
    let miner = body(DVec3::new(-4.0, 0.0, -1.0), DVec3::new(-6.0, 0.0, -1.0));
    let thief = body(DVec3::new(0.0, 0.0, -1.4), DVec3::new(0.0, 0.0, -3.0));
    let hauler = body(DVec3::new(5.0, 0.0, -1.0), DVec3::new(6.0, 0.0, -1.0));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let triggers: [(f64, Entity, &str); 3] = [
        (17.5, thief, "pick_snap"),
        (21.0, thief, "open_chest"),
        (27.0, hauler, "pull_lever"),
    ];
    let secs = 31.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        // The bearer walks up the hall past you at 2.2 m/s.
        let z = -10.0 + 2.2 * t.min(9.0);
        if let Some(mut tr) = app.world.get_mut::<Transform>(bearer) {
            tr.translation = DVec3::new(1.5, 0.0, z);
        }
        let on = |a: f64, b: f64| if (a..b).contains(&t) { 1.0 } else { 0.0 };
        app.world
            .get_mut::<AnimationParams>(bearer)
            .unwrap()
            .set("carry_torch", on(0.0, 9.0));
        app.world
            .get_mut::<AnimationParams>(miner)
            .unwrap()
            .set("mine", on(1.0, 9.0));
        app.world
            .get_mut::<AnimationParams>(thief)
            .unwrap()
            .set("pick_lock", on(10.0, 17.5));
        for (when, who, name) in triggers {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("delve"))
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
