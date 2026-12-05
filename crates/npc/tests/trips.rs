//! Far NPCs keep living (E6): a villager whose day takes it down the road to the next
//! village walks there by the clock while nobody is near, at the pace it walks when someone
//! is: met on the road, there it is, walking on; waited for, it arrives when it would have.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::days::{Activity, Block, Phase, Resident, ResidentState, Schedule};
use engine_npc::roads::NavRoads;
use engine_npc::*;
use engine_world::{GameClock, Room, SimulationFocus, SpotKind, UseSpot, WorldPlugin};

fn app() -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((WorldPlugin, NpcPlugin));
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    app.insert_resource(GameClock {
        timescale: 30.0,
        ..GameClock::at(0, 11.9)
    });
    app
}

fn spot(app: &mut App, at: DVec3, s: UseSpot) -> Entity {
    app.world.spawn((Transform::from_translation(at), s)).id()
}

/// The road from the valley (x = 0) to Halfbell (x = 900) at `z`, with a bend, and someone
/// who hoes its field by the valley end till noon and sits in Halfbell's inn after.
fn road_and_traveller(app: &mut App, id: &str, z: f64) -> Entity {
    let p = |x: f64, dz: f64| DVec2::new(x, z + dz);
    app.world.resource_mut::<NavRoads>().add_road(&[
        p(0.0, 0.0),
        p(300.0, 60.0),
        p(600.0, -60.0),
        p(900.0, 0.0),
    ]);
    let inn = format!("halfbell.inn.{id}");
    app.world.spawn((
        Transform::from_translation(DVec3::new(900.0, 2.0, z)),
        Room::new(inn.clone(), Vec3::new(6.0, 2.0, 5.0)),
    ));
    spot(
        app,
        DVec3::new(900.0, 0.0, z),
        UseSpot {
            kind: SpotKind::Chair,
            action: "sit".into(),
            room: inn.clone(),
            ..Default::default()
        },
    );
    spot(
        app,
        DVec3::new(0.0, 0.0, z),
        UseSpot {
            kind: SpotKind::Field,
            owner: id.into(),
            action: "hoe".into(),
            ..Default::default()
        },
    );
    let schedule = Schedule {
        blocks: vec![
            Block::new(6.0, 12.0, Activity::Work),
            Block::new(12.0, 23.0, Activity::Inn).in_room(inn),
        ],
        week: 7,
    };
    app.world
        .spawn((
            Transform::from_translation(DVec3::new(0.0, 0.0, z)),
            Resident::new(id, schedule),
        ))
        .id()
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn set_hour(app: &mut App, hour: f64) {
    let mut c = app.world.resource_mut::<GameClock>();
    *c = GameClock {
        timescale: c.timescale,
        ..GameClock::at(0, hour)
    };
}

/// How far along the road (from the valley end) a point is: its nearest place on the road.
fn along(p: DVec3, z: f64) -> f64 {
    let pts = [
        DVec2::new(0.0, z),
        DVec2::new(300.0, z + 60.0),
        DVec2::new(600.0, z - 60.0),
        DVec2::new(900.0, z),
    ];
    let q = DVec2::new(p.x, p.z);
    let (mut best, mut best_d, mut sum) = (0.0, f64::INFINITY, 0.0);
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let ab = b - a;
        let k = ((q - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
        let d = (a + ab * k).distance(q);
        if d < best_d {
            best_d = d;
            best = sum + ab.length() * k;
        }
        sum += ab.length();
    }
    assert!(best_d < 8.0, "{p} is off the road by {best_d:.1} m");
    best
}

/// Game hours to meters at a villager's walking pace (1.6 m/s with no motor, 30 game seconds
/// to a world second).
fn walked(hours: f64) -> f64 {
    hours * 3600.0 / 30.0 * 1.6
}

#[test]
fn far_off_it_walks_the_road_by_the_clock_and_met_it_walks_on() {
    let mut app = app();
    let focus = app
        .world
        .spawn((
            Transform::from_translation(DVec3::new(0.0, 1.7, -3000.0)),
            SimulationFocus::default(),
        ))
        .id();
    let v = road_and_traveller(&mut app, "npc.tamsin", 0.0);
    app.update_n(60);
    assert!(app.world.get::<rest::Resting>(v).is_some(), "far off");
    // Noon: it sets out. Half an hour in, it is a good way down the road, on it.
    set_hour(&mut app, 12.5);
    app.update_n(60);
    let d = along(pos(&app, v), 0.0);
    assert!(
        (d - walked(0.5)).abs() < 6.0,
        "{d:.0} m down the road, not {:.0}",
        walked(0.5)
    );
    let st = app.world.get::<ResidentState>(v).unwrap();
    assert_eq!(st.phase, Phase::Going);
    assert_eq!(st.activity, Activity::Inn);
    // And on, as the clock goes.
    set_hour(&mut app, 13.5);
    app.update_n(60);
    let d = along(pos(&app, v), 0.0);
    assert!((d - walked(1.5)).abs() < 6.0, "{d:.0} m");
    // Someone comes down the road and meets it: it walks on toward Halfbell.
    let here = pos(&app, v);
    app.world.get_mut::<Transform>(focus).unwrap().translation = here + DVec3::new(-10.0, 1.7, 0.0);
    app.update_n(60);
    assert!(app.world.get::<rest::Resting>(v).is_none(), "awake");
    let from = along(pos(&app, v), 0.0);
    app.update_n(60 * 10);
    let to = along(pos(&app, v), 0.0);
    assert!(to - from > 8.0, "walks on: {from:.0} m to {to:.0} m");
    // Left behind, at evening it is sitting in Halfbell's inn.
    app.world.get_mut::<Transform>(focus).unwrap().translation = DVec3::new(0.0, 1.7, -3000.0);
    app.update_n(60);
    set_hour(&mut app, 19.0);
    app.update_n(120);
    let p = pos(&app, v);
    assert!(
        p.distance(DVec3::new(900.0, 0.0, 0.0)) < 1.0,
        "in the inn: {p}"
    );
}

#[test]
fn followed_or_not_it_gets_as_far_in_the_same_time() {
    let mut app = app();
    // One walks with someone beside it, its twin on a road of its own far off nobody sees.
    let near = road_and_traveller(&mut app, "npc.ash", 0.0);
    let far = road_and_traveller(&mut app, "npc.ash_twin", 3000.0);
    let focus = app
        .world
        .spawn((
            Transform::from_translation(DVec3::new(-5.0, 1.7, 0.0)),
            SimulationFocus::default(),
        ))
        .id();
    set_hour(&mut app, 11.98);
    app.update_n(60);
    assert!(app.world.get::<rest::Resting>(far).is_some());
    for _ in 0..(60 * 90) {
        let p = pos(&app, near);
        app.world.get_mut::<Transform>(focus).unwrap().translation = p + DVec3::new(-4.0, 1.7, 0.0);
        app.update();
    }
    let (a, b) = (along(pos(&app, near), 0.0), along(pos(&app, far), 3000.0));
    assert!(a > 60.0, "the one followed is under way: {a:.0} m");
    assert!(
        (a - b).abs() < 0.2 * b.max(1.0),
        "followed {a:.0} m, unseen {b:.0} m"
    );
}
