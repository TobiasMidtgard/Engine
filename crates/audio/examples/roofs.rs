//! Over the rooftops (sound only): a walk, then a sprint along a terrace's tiled roofs, a
//! drop onto a thatched cottage at the end, a few steps on its thatch and a stop. The ears
//! follow a couple of steps behind. The street is 7 m below the tiles.
//!
//! ```text
//! cargo run -p engine_audio --release --example roofs -- [out.wav] [--before]
//! ```
//!
//! Every step lands on the roofs' own surfaces ("rock" for tiles, "leaves" for thatch); that
//! they are roofs comes from the physics world, as in a game. `--before` turns the roof sounds
//! off, as the roofs sounded until now: a stone street's footsteps up on the tiles.

use std::path::PathBuf;
use std::sync::Arc;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::physics::{ColliderShape, Hit, PhysicsQueries, PhysicsQuery, QueryFilter};
use engine_world::{
    ContactKind, GroundContact, SurfaceId, SurfaceMaterials, WeatherState, WorldPlugin,
};

/// Each house's width along the street, m.
const HOUSE_W: f64 = 7.0;
/// From the ridge to the eaves, level, m.
const HALF_DEPTH: f64 = 4.0;

/// The terrace: five tiled houses, then a thatched cottage. (ridge, eaves, thatched)
fn house(x: f64) -> Option<(u32, f64, f64, bool)> {
    let k = ((x + 21.0) / HOUSE_W).floor();
    match k as i64 {
        0..=3 => Some((10 + k as u32, 10.0, 7.0, false)),
        4 => Some((14, 7.5, 4.0, true)),
        _ => None,
    }
}

fn roof_y(x: f64, z: f64) -> Option<(u32, f64, f64, bool)> {
    let (e, ridge, eaves, thatch) = house(x)?;
    (z.abs() <= HALF_DEPTH).then(|| {
        (
            e,
            ridge - (ridge - eaves) * z.abs() / HALF_DEPTH,
            (ridge - eaves) / HALF_DEPTH,
            thatch,
        )
    })
}

struct Terrace {
    tiles: SurfaceId,
    thatch: SurfaceId,
}

impl PhysicsQuery for Terrace {
    fn raycast(&self, origin: DVec3, dir: Vec3, max: f32, filter: &QueryFilter) -> Option<Hit> {
        if dir.y > -0.9 {
            return None;
        }
        let roof = roof_y(origin.x, origin.z).and_then(|(e, y, rise, thatch)| {
            let entity = Entity::from_raw_u32(e).unwrap();
            (origin.y >= y && !filter.exclude.contains(&entity)).then(|| {
                let side = origin.z.signum() as f32;
                Hit {
                    entity,
                    point: DVec3::new(origin.x, y, origin.z),
                    normal: Vec3::new(0.0, 1.0, side * rise as f32).normalize(),
                    distance: (origin.y - y) as f32,
                    surface: if thatch { self.thatch } else { self.tiles },
                }
            })
        });
        let h = roof.or_else(|| {
            let street = Entity::from_raw_u32(2).unwrap();
            (origin.y >= 0.0 && !filter.exclude.contains(&street)).then(|| Hit {
                entity: street,
                point: DVec3::new(origin.x, 0.0, origin.z),
                normal: Vec3::Y,
                distance: origin.y as f32,
                surface: self.tiles,
            })
        });
        h.filter(|h| h.distance <= max)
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
        .unwrap_or_else(|| PathBuf::from("roofs.wav"));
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
        roofs: !before,
        bells: false,
        woods: false,
        nature: false,
        // Steps up here are on the roofs' own surfaces, not a stone floor's hollow.
        hollow_boards: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 10.0;
        w.sun_direction = Vec3::new(-0.4, 0.7, 0.3).normalize();
        w.precipitation_mm_h = 0.0;
        w.wind = Vec3::new(2.5, 0.0, 0.8);
    }
    let (tiles, thatch) = {
        let m = app.world.resource::<SurfaceMaterials>();
        (m.id_or_default("rock"), m.id_or_default("leaves"))
    };
    app.insert_resource(PhysicsQueries(Arc::new(Terrace { tiles, thatch })));
    let you = app.world.spawn(Transform::IDENTITY).id();
    let ears = app
        .world
        .spawn((AudioListener::default(), Transform::IDENTITY))
        .id();
    // (from s, speed m/s along +X)
    let plan: [(f64, f64); 5] = [(0.0, 1.4), (4.0, 5.5), (8.0, 0.0), (8.8, 1.4), (13.0, 0.0)];
    let secs = 19.0;
    let z = 1.6;
    let mut x = -20.0;
    let mut next_step = 0.2;
    let mut foot = 1.0;
    let mut landed = false;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    for f in 0..(secs * fps) as usize {
        let t = f as f64 / fps;
        let &(_, speed) = plan.iter().rev().find(|p| p.0 <= t).unwrap();
        x += speed / fps;
        // The sprint ends in a drop onto the cottage's thatch.
        if t >= 8.0 && !landed {
            x = 7.6;
        }
        let y = roof_y(x, z).map_or(0.0, |r| r.1);
        app.world.get_mut::<Transform>(you).unwrap().translation = DVec3::new(x, y, z);
        app.world.get_mut::<Transform>(ears).unwrap().translation =
            DVec3::new(x - 2.5, roof_y(x - 2.5, z).map_or(y, |r| r.1) + 1.7, z);
        let mut step = |load: f64, speed: f64| {
            foot = -foot;
            app.world.write_message(GroundContact {
                position: DVec3::new(x, y, z + 0.12 * foot),
                normal: Vec3::Y,
                size: [0.11, 0.28],
                yaw: GroundContact::yaw_of(Vec3::X),
                load_kg: load as f32,
                speed: speed as f32,
                kind: ContactKind::Foot,
                surface: Some(if x >= 7.0 { thatch } else { tiles }),
                entity: Some(you),
            });
        };
        if t >= 8.0 && !landed {
            landed = true;
            step(120.0, 2.0);
            step(120.0, 2.0);
            next_step = t + 0.8;
        } else if speed > 0.0 && t >= next_step {
            step(75.0, speed);
            next_step = t + if speed > 3.0 { 0.31 } else { 0.55 };
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("roofs") {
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
