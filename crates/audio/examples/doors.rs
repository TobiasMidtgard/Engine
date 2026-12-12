//! Doors opened and shut, as heard (sound only): a villager comes out of a cottage, crosses
//! the lane and goes into the tavern, then the listener opens the tavern's back door, and a
//! heavy barn door is swung shut across the yard.
//!
//! ```text
//! cargo run -p engine_audio --release --example doors -- [out.wav] [--before]
//! ```
//!
//! The doors are plain [`Portal`]s set straight open or shut, as the RPG's doors and its
//! villagers set them (the leaf swings after, 0.8 s). `--before` turns the doors' sound off,
//! as every door was until now: only the footsteps.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{ContactKind, GroundContact, Portal, SurfaceMaterials, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("doors.wav"));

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
        doors: !before,
        weather_ambience: false,
        water: false,
        nature: false,
        woods: false,
        moorings: false,
        frogs: false,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    // The listener stands in the lane between the cottage (west) and the tavern (east).
    let ears = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let door = |app: &mut App, x: f64, z: f64, w: f32, h: f32| {
        app.world
            .spawn((
                Portal {
                    half_size: Vec2::new(w * 0.5, h * 0.5),
                    ..Default::default()
                },
                Transform::from_xyz(x, h as f64 * 0.5, z),
            ))
            .id()
    };
    let cottage = door(&mut app, -6.0, 2.0, 0.85, 1.9);
    let tavern = door(&mut app, 6.0, 3.0, 1.0, 2.1);
    let back = door(&mut app, 1.2, -1.0, 0.9, 2.0);
    let barn = door(&mut app, -14.0, -12.0, 1.8, 2.6);

    // (seconds, door, open)
    let moves = [
        (0.8, cottage, 1.0),
        (3.6, cottage, 0.0),
        (7.2, tavern, 1.0),
        (9.6, tavern, 0.0),
        (11.5, back, 1.0),
        (14.0, back, 0.0),
        (15.5, barn, 1.0),
        (19.0, barn, 0.0),
    ];
    // The villager's path: out of the cottage, across the lane, into the tavern.
    let walker = |t: f64| -> Option<DVec3> {
        let a = DVec3::new(-6.0, 0.0, 2.6);
        let b = DVec3::new(6.0, 0.0, 3.4);
        let (t0, t1) = (1.6, 8.4);
        (t > t0 && t < t1).then(|| a + (b - a) * ((t - t0) / (t1 - t0)))
    };
    let secs = 22.0f32;
    let total = (secs * fps as f32) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs + 1.0)
        .expect("start recording");
    let ground = app.world.resource::<SurfaceMaterials>().id("dirt");
    let mut next_step = 1.7;
    let mut left = true;
    let mut done = 0;
    for f in 0..total {
        let t = f as f64 / fps;
        while done < moves.len() && t >= moves[done].0 {
            let (_, e, open) = moves[done];
            app.world.get_mut::<Portal>(e).unwrap().open = open;
            done += 1;
        }
        if let Some(p) = walker(t)
            && t >= next_step
        {
            next_step += 0.55;
            left = !left;
            app.world.write_message(GroundContact {
                position: p + DVec3::Z * if left { 0.1 } else { -0.1 },
                normal: Vec3::Y,
                size: [0.1, 0.27],
                yaw: 0.0,
                load_kg: 70.0,
                speed: 1.3,
                kind: ContactKind::Foot,
                surface: ground,
                entity: None,
            });
        }
        let _ = ears;
        app.update();
        let msgs = app.world.resource::<Messages<engine_audio::AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("door") {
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
