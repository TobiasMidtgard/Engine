//! A walk over four kinds of timber, as heard (sound only): boards laid on the ground, an
//! upper floor with a room under it, a pier a metre over the water, and a rope bridge hung
//! over a canal.
//!
//! ```text
//! cargo run -p engine_audio --release --example hollow_boards -- [out.wav] [--before]
//! ```
//!
//! Every step lands on the same "wood" surface; what is under the boards comes from the
//! physics world, as in a game. `--before` turns the hollow boards off, as every board
//! sounded until they were made: the same footstep on the ground floor as on the bridge.

use std::path::PathBuf;
use std::sync::Arc;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::physics::{ColliderShape, Hit, PhysicsQueries, PhysicsQuery, QueryFilter};
use engine_world::{
    ContactKind, GroundContact, SurfaceMaterials, WaterQuery, WaterSample, WorldPlugin,
};

/// Where each stretch of the walk begins along X, m.
const FLOOR: f64 = 0.0;
const UPSTAIRS: f64 = 9.0;
const PIER: f64 = 18.0;
const BRIDGE: f64 = 27.0;
const END: f64 = 38.0;

/// The boards' top at `x`, the next thing under them, and whether a roof is over them.
fn boards(x: f64) -> (f64, f64, bool) {
    if x < UPSTAIRS {
        (0.1, 0.0, true)
    } else if x < PIER {
        // A room under this floor.
        (3.0, 0.2, true)
    } else if x < BRIDGE {
        (1.0, f64::NEG_INFINITY, false)
    } else {
        // Hung between posts 3.5 m up, sagging 0.8 m in the middle.
        let t = ((x - BRIDGE) / (END - BRIDGE)).clamp(0.0, 1.0);
        (3.5 - 0.8 * 4.0 * t * (1.0 - t), f64::NEG_INFINITY, false)
    }
}

struct Yard;

impl WaterQuery for Yard {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        (p.x >= PIER).then_some(WaterSample {
            surface_height: 0.0,
            depth: 2.0,
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

fn hit(entity: u32, y: f64, origin: DVec3) -> Hit {
    Hit {
        entity: Entity::from_raw_u32(entity).unwrap(),
        point: DVec3::new(origin.x, y, origin.z),
        normal: Vec3::Y,
        distance: (origin.y - y).abs() as f32,
        surface: Default::default(),
    }
}

impl PhysicsQuery for Yard {
    fn raycast(&self, origin: DVec3, dir: Vec3, max: f32, filter: &QueryFilter) -> Option<Hit> {
        let (top, under, roofed) = boards(origin.x);
        let boards_e = Entity::from_raw_u32(1).unwrap();
        let h = if dir.y > 0.9 {
            // Up: the ceiling.
            roofed.then(|| hit(3, top + 2.6, origin))
        } else if dir.y < -0.9 {
            if origin.y >= top && !filter.exclude.contains(&boards_e) {
                Some(hit(1, top, origin))
            } else if under.is_finite() && origin.y >= under {
                Some(hit(2, under, origin))
            } else {
                None
            }
        } else {
            None
        };
        h.filter(|h| h.point.distance(origin) <= max as f64)
    }
    fn shapecast(
        &self,
        _: &ColliderShape,
        _: DVec3,
        _: Quat,
        _: Vec3,
        _: f32,
        _: &QueryFilter,
    ) -> Option<Hit> {
        None
    }
    fn overlap(&self, _: &ColliderShape, _: DVec3, _: Quat, _: &QueryFilter, _: &mut Vec<Entity>) {}
    fn closest_point(&self, _: DVec3, _: f32, _: &QueryFilter) -> Option<Hit> {
        None
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("hollow_boards.wav"));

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
        hollow_boards: !before,
        // Just the boards: no wind, birds or water.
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
    // The fetched recordings, wherever this is run from.
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.insert_resource(engine_world::Water(Arc::new(Yard)));
    app.insert_resource(PhysicsQueries(Arc::new(Yard)));
    let ears = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.8, 0.0)))
        .id();

    let speed = 1.2;
    let secs = ((END - FLOOR) / speed + 1.5) as f32;
    let total = (secs * fps as f32) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs + 1.0)
        .expect("start recording");
    let wood = app.world.resource::<SurfaceMaterials>().id("wood");
    let mut next_step = 0.3;
    let mut left_foot = true;
    for f in 0..total {
        let t = f as f64 / fps;
        let x = (FLOOR + 0.3 + t * speed).min(END - 0.2);
        let (top, _, _) = boards(x);
        *app.world.get_mut::<Transform>(ears).unwrap() = Transform::from_xyz(x, top + 1.7, 0.0);
        if t >= next_step && x < END - 0.3 {
            next_step += 0.58;
            let side = if left_foot { 0.1 } else { -0.1 };
            left_foot = !left_foot;
            app.world.write_message(GroundContact {
                position: DVec3::new(x, top, side),
                normal: Vec3::Y,
                size: [0.1, 0.27],
                yaw: 0.0,
                load_kg: 75.0,
                speed: speed as f32,
                kind: ContactKind::Foot,
                surface: wood,
                entity: Some(ears),
            });
        }
        app.update();
        let msgs = app.world.resource::<Messages<engine_audio::AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("boards") {
                println!("{t:5.1} s  x {x:4.1}  {}", c.name);
            }
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
