//! The small test town the law and talk tests share: chapel, two households, smithy, bakery,
//! inn, market, fields and the watchman's post, and its nine townsfolk with days from their
//! trades.
#![allow(dead_code)]

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::days::Resident;
use engine_npc::*;
use engine_world::physics::Collider;
use engine_world::{
    GameClock, Portal, PortalKind, Room, SimulationFocus, SpotKind, StoryEvent, UseSpot,
    WaitRequest, WorldPlugin,
};

#[derive(Resource, Default)]
pub struct Told(pub Vec<StoryEvent>);

pub fn listen(mut r: MessageReader<StoryEvent>, mut told: ResMut<Told>) {
    told.0.extend(r.read().cloned());
}

pub fn app() -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((WorldPlugin, NpcPlugin));
    app.init_resource::<Told>();
    app.add_systems(Last, listen);
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    app
}

pub fn solid(app: &mut App, min: DVec3, max: DVec3) {
    app.world.spawn((
        Transform::from_translation((min + max) * 0.5),
        Collider::cuboid(((max - min) * 0.5).as_vec3()),
    ));
}

/// A one-room building on `x0..x1`, z -4..4, roofed, its door in the front (+Z) wall.
pub fn building(app: &mut App, name: &str, x0: f64, x1: f64) {
    let (t, top) = (0.3, 3.2);
    let door = (x0 + x1) * 0.5;
    let w = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
    solid(app, w(x0, 0.0, -4.0), w(x1, top, -4.0 + t));
    solid(app, w(x0, 0.0, -4.0), w(x0 + t, top, 4.0));
    solid(app, w(x1 - t, 0.0, -4.0), w(x1, top, 4.0));
    solid(app, w(x0, 0.0, 4.0 - t), w(door - 0.7, top, 4.0));
    solid(app, w(door + 0.7, 0.0, 4.0 - t), w(x1, top, 4.0));
    solid(app, w(x0, top, -4.0), w(x1, top + 0.2, 4.0));
    app.world.spawn((
        Transform::from_translation(DVec3::new(door, top * 0.5, 0.0)),
        Room::new(
            name,
            Vec3::new(((x1 - x0) * 0.5 - t) as f32, top as f32 * 0.5, 3.7),
        ),
    ));
    app.world.spawn((
        Transform::from_translation(DVec3::new(door, 1.1, 4.0 - t * 0.5)),
        Portal {
            kind: PortalKind::Door,
            half_size: Vec2::new(0.7, 1.1),
            back: name.to_string(),
            ..Default::default()
        },
    ));
}

/// An open yard (the market, the fields): a room with no walls.
pub fn yard(app: &mut App, name: &str, center: DVec3, half: Vec3) {
    app.world.spawn((
        Transform::from_translation(center),
        Room {
            indoor: false,
            ..Room::new(name, half)
        },
    ));
}

pub fn spot(app: &mut App, at: DVec3, kind: SpotKind, owner: &str, room: &str) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at),
            UseSpot {
                kind,
                owner: owner.into(),
                room: room.into(),
                ..Default::default()
            },
        ))
        .id()
}

/// The town along a lane (z 6): the chapel, the smith's house, the farmer's house, the
/// smithy, the bakery and the inn, the market yard across the lane, the fields beyond the
/// inn, and the watchman's post at `post` (his lodging beside it).
pub fn town(app: &mut App, post: DVec3) {
    use SpotKind::*;
    let at = |x: f64, z: f64| DVec3::new(x, 0.0, z);
    building(app, "town.chapel", -36.0, -28.0);
    spot(app, at(-32.0, -2.5), Altar, "", "town.chapel");
    for k in 0..6 {
        let x = -34.5 + (k % 3) as f64 * 2.0;
        let z = if k < 3 { 0.0 } else { 1.8 };
        spot(app, at(x, z), Chair, "", "town.chapel");
    }
    spot(app, at(-29.5, -2.5), Bed, "npc.priest", "town.chapel");
    building(app, "town.ward", -24.0, -16.0);
    spot(app, at(-23.0, -3.0), Bed, "household.ward", "town.ward");
    spot(app, at(-21.0, -3.0), Bed, "household.ward", "town.ward");
    spot(app, at(-18.0, -3.0), Hearth, "household.ward", "town.ward");
    spot(
        app,
        at(-17.5, 0.0),
        Workbench,
        "household.ward",
        "town.ward",
    );
    spot(app, at(-21.0, 1.0), Chair, "household.ward", "town.ward");
    spot(app, at(-19.5, 1.0), Chair, "household.ward", "town.ward");
    building(app, "town.miller", -12.0, -4.0);
    spot(app, at(-11.0, -3.0), Bed, "household.miller", "town.miller");
    spot(app, at(-9.0, -3.0), Bed, "household.miller", "town.miller");
    spot(
        app,
        at(-6.0, -3.0),
        Hearth,
        "household.miller",
        "town.miller",
    );
    spot(app, at(-9.0, 1.0), Chair, "household.miller", "town.miller");
    spot(app, at(-7.5, 1.0), Chair, "household.miller", "town.miller");
    building(app, "town.smithy", 0.0, 8.0);
    spot(app, at(4.0, -1.0), Anvil, "npc.smith", "town.smithy");
    building(app, "town.bakery", 12.0, 20.0);
    spot(app, at(13.0, -3.0), Bed, "npc.baker", "town.bakery");
    spot(app, at(18.0, -3.0), Hearth, "npc.baker", "town.bakery");
    spot(app, at(16.0, 2.5), Counter, "npc.baker", "town.bakery");
    spot(app, at(14.0, 0.5), Chair, "npc.baker", "town.bakery");
    building(app, "town.inn", 24.0, 34.0);
    spot(app, at(25.0, -3.0), Bed, "npc.innkeeper", "town.inn");
    spot(app, at(27.0, -3.0), Bed, "npc.merchant", "town.inn");
    spot(app, at(32.0, -2.0), Counter, "npc.innkeeper", "town.inn");
    for k in 0..6 {
        let x = 26.0 + (k % 3) as f64 * 2.0;
        let z = if k < 3 { 0.5 } else { 2.3 };
        spot(app, at(x, z), Chair, "", "town.inn");
    }
    yard(
        app,
        "market",
        DVec3::new(2.0, 1.5, 14.0),
        Vec3::new(6.0, 1.5, 4.0),
    );
    spot(app, at(0.0, 12.0), Stall, "npc.merchant", "market");
    for k in 0..4 {
        spot(app, at(-2.0 + k as f64 * 2.5, 16.5), Lean, "", "market");
    }
    yard(
        app,
        "town.fields",
        DVec3::new(48.0, 1.5, 0.0),
        Vec3::new(8.0, 1.5, 8.0),
    );
    for k in 0..3 {
        spot(
            app,
            at(44.0 + k as f64 * 4.0, 0.0),
            Field,
            "household.miller",
            "town.fields",
        );
    }
    yard(
        app,
        "town.watch",
        post + DVec3::new(0.0, 1.5, 0.0),
        Vec3::new(3.0, 1.5, 3.0),
    );
    spot(app, post, Post, "npc.watchman", "town.watch");
    spot(
        app,
        post + DVec3::new(2.0, 0.0, 0.0),
        Bed,
        "npc.watchman",
        "town.watch",
    );
}

/// The townsfolk: id, role, home, work, household.
pub const FOLK: [(&str, &str, &str, &str, &str); 9] = [
    (
        "smith",
        "blacksmith",
        "town.ward",
        "town.smithy",
        "household.ward",
    ),
    (
        "wife",
        "the smith's wife",
        "town.ward",
        "",
        "household.ward",
    ),
    (
        "farmer",
        "farmer",
        "town.miller",
        "town.fields",
        "household.miller",
    ),
    (
        "girl",
        "the farmer's daughter",
        "town.miller",
        "",
        "household.miller",
    ),
    ("baker", "baker", "town.bakery", "town.bakery", ""),
    ("innkeeper", "innkeeper", "town.inn", "town.inn", ""),
    ("merchant", "cloth merchant", "town.inn", "market", ""),
    ("priest", "priest", "town.chapel", "town.chapel", ""),
    ("watchman", "town guard", "town.watch", "town.watch", ""),
];

/// A town at `day`, `hour` (the clock stopped there), its watchman's post at `post`, with
/// everyone where their day puts them and the player (the focus) out in the lane.
pub fn settled_town(day: u64, hour: f64, post: DVec3) -> (App, Vec<Entity>, Entity) {
    let mut app = app();
    town(&mut app, post);
    // The tests on this town stage their scenes among the market-day crowd standing about
    // the market; the shopping round has its own (tests/market.rs).
    app.world
        .resource_mut::<engine_npc::market::Markets>()
        .quiet = true;
    // Nor do the rest day's weddings take its folk (tests/wedding.rs).
    app.world
        .resource_mut::<engine_npc::wedding::Weddings>()
        .quiet = true;
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(0, 1.0)
    });
    let people: Vec<Entity> = FOLK
        .iter()
        .enumerate()
        .map(|(k, &(id, role, home, work, household))| {
            let mut r = Resident::living(format!("npc.{id}"), role, home, work);
            if !household.is_empty() {
                r = r.of(household);
            }
            let at = DVec3::new(-30.0 + k as f64 * 7.0, 0.0, 7.0);
            app.world.spawn((Transform::from_translation(at), r)).id()
        })
        .collect();
    let player = app
        .world
        .spawn((
            Transform::from_translation(DVec3::new(-10.0, 0.0, 30.0)),
            SimulationFocus::default(),
        ))
        .id();
    for _ in 0..3 {
        app.update();
    }
    app.world.write_message(WaitRequest {
        hours: day as f64 * 24.0 + hour - 1.0,
    });
    for _ in 0..3 {
        app.update();
    }
    (app, people, player)
}

pub fn who(people: &[Entity], id: &str) -> Entity {
    people[FOLK.iter().position(|f| f.0 == id).unwrap()]
}

pub fn seconds(app: &mut App, s: f64) {
    for _ in 0..(s * 60.0).round() as usize {
        app.update();
    }
}

pub fn told(app: &App, kind: &str) -> Vec<StoryEvent> {
    app.world
        .resource::<Told>()
        .0
        .iter()
        .filter(|e| e.kind == kind)
        .cloned()
        .collect()
}

pub fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

pub fn put(app: &mut App, e: Entity, at: DVec3) {
    app.world.get_mut::<Transform>(e).unwrap().translation = at;
}

pub fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}
