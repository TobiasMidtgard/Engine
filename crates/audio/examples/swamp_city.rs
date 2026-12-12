//! A walk across a raft city at dusk, as heard (sound only): rafts lashed into wards on black
//! swamp water with canals between, a market crowd on the square, the bell crane striking
//! nine, water slapping under the decks and the lines creaking, and frogs calling from the
//! open water.
//!
//! ```text
//! cargo run -p engine_audio --release --example swamp_city -- [out.wav] [--secs 48] [--before]
//! ```
//!
//! The rafts follow Vantress's (12 m by 9.6 m decks 0.6 m over the water, a hand's width
//! apart). `--before` turns the bells, the decks' water and the frogs off, as the city sounded
//! until they were made. The walker crosses the square, walks out along a ward to its
//! edge over open water and stands there, stepping on wooden planks all the way.

use std::path::PathBuf;
use std::sync::Arc;

use engine_audio::crowd::Crowd;
use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::physics::{ColliderShape, Hit, PhysicsQueries, PhysicsQuery, QueryFilter};
use engine_world::{
    ContactKind, GameClock, GroundContact, SurfaceMaterials, WaterQuery, WaterSample, WeatherState,
    WorldPlugin,
};

/// The city, north at the top: a letter is a raft, a dot open water. M the market square,
/// B the bell crane's raft.
const MAP: [&str; 9] = [
    "...........",
    ".RRR.RRRR..",
    ".RRR.RRRRB.",
    ".RRRMMMRR..",
    "....MMMRRR.",
    ".RRRMMMRRR.",
    ".RRR..RRRR.",
    ".RRR.......",
    "...........",
];
const RAFT: (f64, f64) = (12.0, 9.6);
const PITCH: (f64, f64) = (12.12, 9.72);
const DECK: f64 = 0.6;

fn raft_at(x: f64, z: f64) -> Option<char> {
    // The map's middle (the square's middle raft) at the origin.
    let (i, j) = ((x / PITCH.0 + 5.5).floor(), (z / PITCH.1 + 4.5).floor());
    if i < 0.0 || j < 0.0 {
        return None;
    }
    let c = MAP.get(j as usize)?.as_bytes().get(i as usize).copied()? as char;
    if c == '.' {
        return None;
    }
    // Inside the deck, not in the gap to the next.
    let (lx, lz) = (x - (i - 5.5) * PITCH.0, z - (j - 4.5) * PITCH.1);
    (lx < RAFT.0 && lz < RAFT.1).then_some(c)
}

struct Swamp;

impl WaterQuery for Swamp {
    fn sample(&self, _: DVec3) -> Option<WaterSample> {
        Some(WaterSample {
            surface_height: 0.0,
            depth: 2.5,
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

impl PhysicsQuery for Swamp {
    fn raycast(&self, origin: DVec3, dir: Vec3, max: f32, _: &QueryFilter) -> Option<Hit> {
        if dir.y > -0.9 || origin.y < DECK || raft_at(origin.x, origin.z).is_none() {
            return None;
        }
        let t = (origin.y - DECK) as f32;
        (t <= max).then(|| Hit {
            entity: Entity::PLACEHOLDER,
            point: DVec3::new(origin.x, DECK, origin.z),
            normal: Vec3::Y,
            distance: t,
            surface: Default::default(),
        })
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

/// Where the walker is at `t` seconds: across the square to the east, then north-east out
/// along the ward to its far edge, where they stop and listen.
fn path(t: f64) -> (DVec3, bool) {
    let way = [
        DVec3::new(-10.0, 0.0, 2.0),
        DVec3::new(8.0, 0.0, 0.0),
        DVec3::new(24.0, 0.0, -2.0),
        DVec3::new(34.0, 0.0, -8.0),
        DVec3::new(39.5, 0.0, -9.0),
    ];
    let mut left = t * 1.3;
    for w in way.windows(2) {
        let d = w[0].distance(w[1]);
        if left < d {
            return (w[0] + (w[1] - w[0]) * (left / d), true);
        }
        left -= d;
    }
    (way[way.len() - 1], false)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let secs: f32 = args
        .iter()
        .position(|a| a == "--secs")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(48.0);
    let out = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--secs"))
        .map(|(_, a)| PathBuf::from(a))
        .unwrap_or_else(|| PathBuf::from("swamp_city.wav"));

    let fps = 30.0;
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / fps,
        });
    app.insert_resource(AudioSettings {
        output: AudioOutput::Offline,
        bells: !before,
        moorings: !before,
        frogs: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    // The fetched recordings, wherever this is run from.
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.insert_resource(engine_world::Water(Arc::new(Swamp)));
    app.insert_resource(PhysicsQueries(Arc::new(Swamp)));
    // Late spring, 20:58, the sun just down, mild and still.
    let mut clock = GameClock::at(60, 20.0 + 58.0 / 60.0);
    clock.timescale = 30.0;
    app.insert_resource(clock);
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.temperature_c = 17.0;
        w.wind = Vec3::new(2.5, 0.0, 1.0);
        w.time_of_day_h = 21.0;
        w.day_of_year = 140.0;
        w.sun_direction = Vec3::new(0.3, -0.12, -0.95).normalize();
        w.cloud_cover = 0.3;
    }
    let ears = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_xyz(-10.0, 2.3, 2.0),
        ))
        .id();
    // The market: forty people round the statue.
    app.world.spawn((
        Crowd {
            people: 40,
            half_extents: Vec3::new(14.0, 1.0, 11.0),
            ..Default::default()
        },
        Transform::from_xyz(0.0, DECK + 1.0, 0.0),
    ));
    // The bell crane on its raft, north-east.
    app.world.spawn((
        Name::new("bell_crane"),
        Transform::from_xyz(42.0, 14.0, -15.0),
    ));

    let total = (secs * fps as f32) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs + 1.0)
        .expect("start recording");
    let wood = app.world.resource::<SurfaceMaterials>().id("wood");
    let mut next_step = 0.4;
    let mut left_foot = true;
    for f in 0..total {
        let t = f as f64 / fps;
        let (p, walking) = path(t);
        *app.world.get_mut::<Transform>(ears).unwrap() = Transform::from_xyz(p.x, DECK + 1.7, p.z);
        if walking && t >= next_step {
            next_step += 0.56;
            let side = if left_foot { 0.1 } else { -0.1 };
            left_foot = !left_foot;
            app.world.write_message(GroundContact {
                position: DVec3::new(p.x, DECK, p.z + side),
                normal: Vec3::Y,
                size: [0.1, 0.27],
                yaw: 0.0,
                load_kg: 75.0,
                speed: 1.3,
                kind: ContactKind::Foot,
                surface: wood,
                entity: Some(ears),
            });
        }
        app.update();
        // Say when each new kind of sound starts.
        let msgs = app.world.resource::<Messages<engine_audio::AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if !c.name.starts_with("footstep") {
                let at = c.position.unwrap_or_default();
                println!(
                    "{t:5.1} s  {} at ({:.0}, {:.0}, {:.0})",
                    c.name, at.x, at.y, at.z
                );
            }
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
