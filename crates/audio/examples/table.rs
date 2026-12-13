//! Households at table (sound only). Dinner time: you walk down the lane, 1.2 m/s, to a
//! cottage's open door and stand on the threshold at 12 s. Inside, the mother is at the
//! hearth (animation param `cook`) and the household sits at the table (`sit`): benches
//! scraped back, the stew ladled into bowls, grace, then spoons in the bowls, a cup drunk
//! from and set down, bread. `--alone`: one old man eating by himself, no one cooking.
//! `--before`: without the table sounds.
//!
//! ```text
//! cargo run -p engine_audio --release --example table -- [out.wav] [--alone] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec2, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{Portal, PortalKind, Room, RoomBox, WorldPlugin};

const HALL: &str = "village.cottage_2.hall";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let alone = args.iter().any(|a| a == "--alone");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("table.wav"));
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
        tables: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    // The cottage's hall: 6 m by 5 m, timber; its door on the lane side (z = 2.5).
    app.world.spawn((
        Room {
            name: HALL.into(),
            boxes: vec![RoomBox {
                center: Vec3::new(0.0, 1.5, 0.0),
                half_extents: Vec3::new(3.0, 1.5, 2.5),
            }],
            indoor: true,
            reverb_s: 0.5,
            ..Default::default()
        },
        Transform::default(),
    ));
    app.world.spawn((
        Portal {
            kind: PortalKind::Door,
            half_size: Vec2::new(0.5, 1.0),
            open: 1.0,
            front: String::new(),
            back: HALL.into(),
            ..Default::default()
        },
        Transform::from_xyz(1.5, 1.0, 2.5),
    ));
    // You come down the lane, 3 m in front of the cottage, and turn in at its door.
    let ears = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_xyz(-13.0, 1.7, 5.5).looking_at(DVec3::new(1.5, 1.7, 5.5), Vec3::Y),
        ))
        .id();
    let posed = |name: &str| {
        let mut p = AnimationParams::default();
        p.set(name, 1.0);
        p
    };
    if alone {
        app.world
            .spawn((posed("sit"), Transform::from_xyz(-0.5, 0.5, -0.5)));
    } else {
        app.world
            .spawn((posed("cook"), Transform::from_xyz(-2.4, 0.0, -1.8)));
        for (x, z) in [
            (-1.0, -0.9),
            (0.0, -0.9),
            (1.0, -0.9),
            (-0.5, 0.3),
            (0.5, 0.3),
        ] {
            app.world
                .spawn((posed("sit"), Transform::from_xyz(x, 0.5, z)));
        }
    }
    let secs = 40.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        // Along the lane to the door (x = 1.5), then onto the threshold.
        let x = (-13.0 + 1.2 * t).min(1.5);
        let z = if t < 12.1 {
            5.5
        } else {
            (5.5 - 1.2 * (t - 12.1)).max(2.8)
        };
        app.world.get_mut::<Transform>(ears).unwrap().translation = DVec3::new(x, 1.7, z);
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("table.") {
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
