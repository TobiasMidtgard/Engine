//! A burning house heard from the lane 12 m off (sound only): the parlour catches, a window's
//! glass bursts in the heat, the room flashes over, a second window goes, and a charred beam
//! comes down. The parlour's burning furniture plays as fire throughout (`fires.rs`).
//!
//! ```text
//! cargo run -p engine_audio --release --example blaze -- [out.wav] [--before]
//! ```
//!
//! `--before`: without the building's moments, only the burning furniture. Run from the
//! repository root so the recordings in `assets/fetched` are found.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::Vec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{
    BurnState, Combustible, Portal, PortalKind, Room, RoomBox, StoryEvent, WorldPlugin,
};

const ROOM: &str = "lane.house.parlour";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("blaze.wav"));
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
        weather_ambience: false,
        water: false,
        nature: false,
        woods: false,
        moorings: false,
        frogs: false,
        bells: false,
        blaze: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    app.world.spawn((
        Room {
            name: ROOM.into(),
            boxes: vec![RoomBox {
                center: Vec3::new(0.0, 1.4, 0.0),
                half_extents: Vec3::new(3.0, 1.4, 2.5),
            }],
            ..Default::default()
        },
        Transform::from_xyz(0.0, 0.0, -12.0),
    ));
    let window = || Portal {
        kind: PortalKind::Window,
        half_size: engine_core::math::Vec2::new(0.4, 0.6),
        glass: 0.8,
        front: String::new(),
        back: ROOM.into(),
        ..Default::default()
    };
    let w1 = app
        .world
        .spawn((window(), Transform::from_xyz(-1.5, 1.5, -9.5)))
        .id();
    let w2 = app
        .world
        .spawn((window(), Transform::from_xyz(1.6, 1.5, -9.5)))
        .id();
    let beam = app.world.spawn(Transform::from_xyz(0.3, 2.6, -12.0)).id();
    for x in [-1.2, 1.0] {
        app.world.spawn((
            Combustible {
                fuel_kg: 60.0,
                state: BurnState::Burning,
                ..Default::default()
            },
            Transform::from_xyz(x, 0.6, -12.5),
        ));
    }
    let secs = 24.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        let at = |s: f64| (t - s).abs() < 0.5 / fps;
        let story = |kind: &str, target: Option<Entity>| StoryEvent {
            kind: kind.into(),
            target,
            place: ROOM.into(),
            ..Default::default()
        };
        if at(0.5) {
            app.world.write_message(story("room_on_fire", None));
        }
        for (s, w) in [(7.0, w1), (9.4, w2)] {
            if at(s) {
                let mut p = app.world.get_mut::<Portal>(w).unwrap();
                p.open = 1.0;
                p.glass = 0.0;
            }
        }
        if at(9.0) {
            app.world.write_message(story("room_flashover", None));
        }
        if at(16.0) {
            app.world.write_message(story("beam_falls", Some(beam)));
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("blaze.") {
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
