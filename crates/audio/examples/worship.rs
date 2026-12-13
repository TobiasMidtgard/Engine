//! The church at prayer (sound only). A rest-day morning: you walk up the path to the
//! church's open west door, 1.2 m/s, step in at 9 s and stand at the back of the nave. The
//! priest is at the altar 18 m ahead (animation param `pray`) and ten villagers sit on the
//! benches (`sit`): mass, the priest chanting, the congregation coughing, shifting on the
//! benches, answering "Amen", the sanctus bell. `--hours`: the priest alone at his hours, the
//! benches empty. `--before`: without the church's sounds.
//!
//! ```text
//! cargo run -p engine_audio --release --example worship -- [out.wav] [--hours] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec2, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{Portal, PortalKind, Room, RoomBox, WorldPlugin};

const NAVE: &str = "village.church.nave";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let hours = args.iter().any(|a| a == "--hours");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("worship.wav"));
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
        worship: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    // The nave: 8 m wide, 20 m long, stone; the west door at its foot (z = 10).
    app.world.spawn((
        Room {
            name: NAVE.into(),
            boxes: vec![RoomBox {
                center: Vec3::new(0.0, 4.0, 0.0),
                half_extents: Vec3::new(4.0, 4.0, 10.0),
            }],
            indoor: true,
            reverb_s: 2.6,
            ..Default::default()
        },
        Transform::default(),
    ));
    app.world.spawn((
        Portal {
            kind: PortalKind::Door,
            half_size: Vec2::new(0.7, 1.2),
            open: 1.0,
            front: String::new(),
            back: NAVE.into(),
            ..Default::default()
        },
        Transform::from_xyz(0.0, 1.2, 10.0),
    ));
    let ears = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_xyz(0.0, 1.7, 21.0).looking_at(DVec3::new(0.0, 1.7, 0.0), Vec3::Y),
        ))
        .id();
    // The priest at the altar, facing it.
    let mut p = AnimationParams::default();
    p.set("pray", 1.0);
    app.world.spawn((p, Transform::from_xyz(0.0, 0.0, -8.5)));
    if !hours {
        for k in 0..10 {
            let mut p = AnimationParams::default();
            p.set("sit", 1.0);
            let side = if k % 2 == 0 { -2.0 } else { 2.0 };
            app.world.spawn((
                p,
                Transform::from_xyz(
                    side + (k % 3) as f64 * 0.4,
                    0.5,
                    -5.0 + (k / 2) as f64 * 2.0,
                ),
            ));
        }
    }
    let secs = 42.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        // Up the path and in at the door, then a few steps to the back of the nave.
        let z = (21.0 - 1.2 * t).max(7.0);
        app.world.get_mut::<Transform>(ears).unwrap().translation = DVec3::new(0.0, 1.7, z);
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("worship.") {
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
