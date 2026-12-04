//! Villager days at scale (RPG wave 2): thirty villagers leave their fields at six and go to
//! supper in the tavern through its one door, sitting where there are chairs, leaning at the
//! wall and standing where there are none, nobody on top of anybody; ten more at Halfbell, far
//! off, keep their day at no cost. With `--release` it also says what a step costs.

use std::time::Instant;

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::days::{Activity, Block, Phase, Resident, ResidentState, Schedule};
use engine_npc::*;
use engine_world::physics::Collider;
use engine_world::{
    GameClock, Portal, PortalKind, Room, SimulationFocus, SpotKind, UseSpot, WorldPlugin,
};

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
    app.world.spawn((
        Transform::from_translation(DVec3::new(0.0, 1.7, 20.0)),
        SimulationFocus::default(),
    ));
    app
}

fn solid(app: &mut App, min: DVec3, max: DVec3) {
    app.world.spawn((
        Transform::from_translation((min + max) * 0.5),
        Collider::cuboid(((max - min) * 0.5).as_vec3()),
    ));
}

/// A tavern `half` m about `c` (X/Z), walls 0.3 m thick, 4 m high, one door 1.8 m wide in
/// its +Z wall: `chairs` chairs at tables in rows and `leans` places at the back wall.
fn tavern(app: &mut App, name: &str, c: DVec3, half: DVec2, chairs: usize, leans: usize) {
    let (t, top, hw) = (0.3, 4.0, 0.9);
    let (min, max) = (
        DVec2::new(c.x - half.x, c.z - half.y),
        DVec2::new(c.x + half.x, c.z + half.y),
    );
    let w = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
    solid(app, w(min.x, 0.0, min.y), w(max.x, top, min.y + t));
    solid(app, w(min.x, 0.0, min.y), w(min.x + t, top, max.y));
    solid(app, w(max.x - t, 0.0, min.y), w(max.x, top, max.y));
    solid(app, w(min.x, 0.0, max.y - t), w(c.x - hw, top, max.y));
    solid(app, w(c.x + hw, 0.0, max.y - t), w(max.x, top, max.y));
    solid(app, w(c.x - hw, 2.2, max.y - t), w(c.x + hw, top, max.y));
    app.world.spawn((
        Transform::from_translation(DVec3::new(c.x, top * 0.5, c.z)),
        Room::new(
            name,
            Vec3::new((half.x - t) as f32, top as f32 * 0.5, (half.y - t) as f32),
        ),
    ));
    app.world.spawn((
        Transform::from_translation(DVec3::new(c.x, 1.1, max.y - t * 0.5)),
        Portal {
            kind: PortalKind::Door,
            half_size: Vec2::new(hw as f32, 1.1),
            back: name.to_string(),
            ..Default::default()
        },
    ));
    let sit = |kind: SpotKind, action: &str| UseSpot {
        kind,
        action: action.into(),
        room: name.into(),
        ..Default::default()
    };
    // Chairs in pairs facing each other across tables, rows 2.4 m apart.
    for k in 0..chairs {
        let (row, col, side) = (k / 8, (k / 2) % 4, k % 2);
        let at = c + DVec3::new(
            -half.x + 2.5 + col as f64 * 2.6,
            0.0,
            -half.y + 2.0 + row as f64 * 2.6 + side as f64 * 1.2,
        );
        let face = if side == 0 { Vec3::Z } else { Vec3::NEG_Z };
        spot(app, at, face, sit(SpotKind::Chair, "sit"));
    }
    for k in 0..leans {
        let at = c + DVec3::new(half.x - 1.0, 0.0, -half.y + 1.5 + k as f64 * 1.0);
        spot(app, at, Vec3::NEG_X, sit(SpotKind::Lean, "lean"));
    }
}

fn spot(app: &mut App, at: DVec3, facing: Vec3, s: UseSpot) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at)
                .with_rotation(Quat::from_rotation_y((-facing.x).atan2(-facing.z))),
            s,
        ))
        .id()
}

/// Someone who works their own field until six, then goes to `inn` till ten.
fn villager(app: &mut App, id: &str, field: DVec3, inn: &str) -> Entity {
    spot(
        app,
        field,
        Vec3::NEG_Z,
        UseSpot {
            kind: SpotKind::Field,
            owner: id.into(),
            action: "hoe".into(),
            ..Default::default()
        },
    );
    let schedule = Schedule {
        blocks: vec![
            Block::new(6.0, 18.0, Activity::Work),
            Block::new(18.0, 22.0, Activity::Inn).in_room(inn),
        ],
        week: 7,
    };
    app.world
        .spawn((
            Transform::from_translation(field),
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

const TAVERN: DVec3 = DVec3::new(0.0, 0.0, 0.0);
const HALF: DVec2 = DVec2::new(12.0, 8.0);
const HALFBELL: DVec3 = DVec3::new(900.0, 0.0, 0.0);

fn inside(p: DVec3) -> bool {
    (p.x - TAVERN.x).abs() < HALF.x - 0.3 && (p.z - TAVERN.z).abs() < HALF.y - 0.3
}

#[test]
fn thirty_go_to_supper_through_one_door_and_halfbell_keeps_its_day_far_off() {
    let mut app = app();
    app.insert_resource(GameClock {
        timescale: 30.0,
        ..GameClock::at(0, 17.0)
    });
    tavern(&mut app, "village.tavern", TAVERN, HALF, 16, 8);
    tavern(
        &mut app,
        "halfbell.inn",
        HALFBELL,
        DVec2::new(8.0, 6.0),
        8,
        2,
    );
    // Fields in the valley south of the tavern, 25 to 70 m off.
    let village: Vec<Entity> = (0..30)
        .map(|k| {
            let at = DVec3::new(
                -30.0 + (k % 6) as f64 * 12.0,
                0.0,
                25.0 + (k / 6) as f64 * 11.0,
            );
            villager(&mut app, &format!("npc.village_{k}"), at, "village.tavern")
        })
        .collect();
    let halfbell: Vec<Entity> = (0..10)
        .map(|k| {
            let at = HALFBELL
                + DVec3::new(
                    -12.0 + (k % 5) as f64 * 6.0,
                    0.0,
                    20.0 + (k / 5) as f64 * 8.0,
                );
            villager(&mut app, &format!("npc.halfbell_{k}"), at, "halfbell.inn")
        })
        .collect();
    app.update_n(10);
    for &v in &village {
        assert_eq!(
            app.world.get::<ResidentState>(v).unwrap().phase,
            Phase::Using,
            "at work in the field"
        );
    }
    for &h in &halfbell {
        assert!(
            app.world.get::<engine_npc::rest::Resting>(h).is_some(),
            "far off, resting"
        );
    }
    // Six o'clock: supper.
    set_hour(&mut app, 18.0);
    let mut steps = Vec::new();
    let mut all_in = None;
    for k in 0..(150 * 60usize) {
        let t0 = Instant::now();
        app.update();
        steps.push(t0.elapsed().as_secs_f64() * 1e3);
        if k.is_multiple_of(600) && std::env::var("TRACE").is_ok() {
            let n = village.iter().filter(|&&v| inside(pos(&app, v))).count();
            eprintln!("{k}: {n} in");
        }
        if village.iter().all(|&v| {
            let st = app.world.get::<ResidentState>(v).unwrap();
            inside(pos(&app, v)) && matches!(st.phase, Phase::Using | Phase::Idle)
        }) {
            all_in = Some(k);
            break;
        }
    }
    let n_in = village.iter().filter(|&&v| inside(pos(&app, v))).count();
    assert!(all_in.is_some(), "all thirty in the tavern: {n_in}");
    // Sitting where there are chairs, leaning where there's room, nobody on anybody.
    let using: Vec<ResidentState> = village
        .iter()
        .map(|&v| app.world.get::<ResidentState>(v).unwrap().clone())
        .collect();
    let seated = using.iter().filter(|s| s.phase == Phase::Using).count();
    assert!(seated >= 22, "chairs and places taken: {seated}");
    let at: Vec<DVec3> = village.iter().map(|&v| pos(&app, v)).collect();
    let mut closest = f64::MAX;
    for i in 0..at.len() {
        for j in (i + 1)..at.len() {
            let d = DVec2::new(at[i].x - at[j].x, at[i].z - at[j].z).length();
            if d < 0.6 && std::env::var("TRACE").is_ok() {
                eprintln!(
                    "close {d:.2}: {:.1?} {:?} {:?} / {:.1?} {:?} {:?}",
                    at[i], using[i].phase, using[i].target, at[j], using[j].phase, using[j].target
                );
            }
            closest = closest.min(d);
        }
    }
    assert!(closest > 0.4, "nobody on top of anybody: {closest:.2} m");
    // Halfbell, unwatched, cost nothing and is at supper when someone comes.
    for &h in &halfbell {
        assert!(app.world.get::<engine_npc::rest::Resting>(h).is_some());
    }
    let mut q = app
        .world
        .query_filtered::<&mut Transform, With<SimulationFocus>>();
    for mut t in q.iter_mut(&mut app.world) {
        t.translation = HALFBELL + DVec3::new(0.0, 1.7, 20.0);
    }
    app.update_n(5);
    let there = halfbell
        .iter()
        .filter(|&&h| {
            let p = pos(&app, h);
            (p.x - HALFBELL.x).abs() < 7.7 && (p.z - HALFBELL.z).abs() < 5.7
        })
        .count();
    assert_eq!(there, 10, "Halfbell at its inn");
    steps.sort_by(f64::total_cmp);
    let mean = steps.iter().sum::<f64>() / steps.len() as f64;
    let p99 = steps[steps.len() * 99 / 100];
    eprintln!(
        "40 villagers: all in after {:.0} s; step mean {mean:.3} ms, p99 {p99:.3} ms over {} steps",
        all_in.unwrap_or(0) as f64 / 60.0,
        steps.len()
    );
    if !cfg!(debug_assertions) {
        assert!(mean < 1.0, "a step with forty villagers: {mean:.3} ms");
    }
}
