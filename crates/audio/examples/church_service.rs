//! Church on the day of rest (sound only), shortened. You stand on the path 14 m outside the
//! church's open west door while its bell tolls the town in, then walk in at 6 s and stand at
//! the back of the nave. The service (NPC AI's story words): at 10 s the hymn, everyone
//! getting to their feet and ten voices singing; at 36 s the prayers, the whole church down on
//! its knees and the priest chanting; at 46 s the sermon, everyone sitting; at 50 s the
//! blessing and the sung "Amen"; at 55 s the rows filing out.
//!
//! ```text
//! cargo run -p engine_audio --release --example church_service -- [out.wav] [--before]
//! ```
//!
//! `--before`: as it was, the priest's chant at the prayers only.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec2, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{Portal, PortalKind, Room, RoomBox, StoryEvent, WorldPlugin};

const NAVE: &str = "village.church.nave";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("church_service.wav"));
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
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        church_service: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    // The nave: 8 m wide, 20 m long, 8 m high, stone; the west door at its foot (z = 10).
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
            Transform::from_xyz(0.0, 1.7, 24.0).looking_at(DVec3::new(0.0, 1.7, 0.0), Vec3::Y),
        ))
        .id();
    let priest = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -8.5),
        ))
        .id();
    let folk: Vec<Entity> = (0..10)
        .map(|k| {
            let side = if k % 2 == 0 { -2.0 } else { 2.0 };
            app.world
                .spawn((
                    AnimationParams::default(),
                    Transform::from_xyz(
                        side + (k % 3) as f64 * 0.4,
                        0.0,
                        -5.0 + (k / 2) as f64 * 2.0,
                    ),
                ))
                .id()
        })
        .collect();
    // (when, step): NPC AI's steps (0 bell, 1 gathering, 2 hymn, 3 prayer, 4 sermon,
    // 5 last hymn, 6 blessing, 7 out).
    let steps = [
        (0.0, 0.0),
        (7.5, 1.0),
        (10.0, 2.0),
        (36.0, 3.0),
        (46.0, 4.0),
        (50.0, 6.0),
        (55.0, 7.0),
    ];
    let secs = 64.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let mut next_toll = 0.3;
    let mut tolls = 0.0;
    for f in 0..total {
        let t = f as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        // On the path, then in at the door to the back of the nave.
        let z = if t < 6.0 {
            24.0
        } else {
            (24.0 - 1.4 * (t - 6.0)).max(7.0)
        };
        app.world.get_mut::<Transform>(ears).unwrap().translation = DVec3::new(0.0, 1.7, z);
        if t < 7.5 && t >= next_toll {
            next_toll += 2.4;
            tolls += 1.0;
            app.world.write_message(StoryEvent {
                kind: "church_bell".into(),
                place: NAVE.into(),
                amount: tolls,
                ..Default::default()
            });
        }
        for &(when, step) in &steps {
            if at(when) {
                app.world.write_message(StoryEvent {
                    kind: "service".into(),
                    actor: Some(priest),
                    place: NAVE.into(),
                    amount: step,
                    ..Default::default()
                });
                // The prayers on their knees, the sermon sat (NPC AI's params).
                let (sit, pray) = match step as u8 {
                    3 => (0.0, 1.0),
                    4 => (1.0, 0.0),
                    _ => (0.0, 0.0),
                };
                for e in folk.iter().copied().chain([priest]) {
                    let mut p = app.world.get_mut::<AnimationParams>(e).unwrap();
                    p.set("sit", if e == priest { 0.0 } else { sit });
                    p.set("pray", pray);
                }
            }
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("service.") || c.name.starts_with("worship.") {
                println!("{t:5.1} s  {}", c.name);
            }
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!(
        "wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
