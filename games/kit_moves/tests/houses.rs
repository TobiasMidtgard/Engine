//! A pilot climbing houses free, with the real physics: a model house in convex pieces like
//! the town's fitted ones (a jetty, eaves, a roof too steep or just flat enough to stand
//! on), and, where `VANTRESS_HULLS` names a folder of them, the town's own fitted bodies
//! (`editor --script vantress_highroad` with `HIGHROAD_HULLS` writes them).

use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_movement::prelude::*;
use engine_world::LocomotionMode;
use engine_world::locomotion::MoveIntent;
use engine_world::physics::{Collider, ColliderShape, RigidBody};
use engine_world::{SimulationFocus, WorldPlugin};

const DT: f64 = 1.0 / 60.0;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins(WorldPlugin)
        .add_plugins(engine_physics::PhysicsPlugin)
        .add_plugins(MovementPlugin);
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: DT });
    app.world.resource_mut::<FixedTime>().set_hz(60.0);
    app.world
        .spawn((Transform::default(), SimulationFocus::default()));
    // The ground: its top at 0.
    app.world.spawn((
        Transform::from_translation(DVec3::new(0.0, -0.5, 0.0)),
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(100.0, 0.5, 100.0)),
    ));
    app
}

fn run(app: &mut App, secs: f64) {
    app.update_n((secs / DT).round() as usize);
}

/// A box as a convex piece.
fn boxed(low: Vec3, high: Vec3) -> ColliderShape {
    let mut points = Vec::new();
    for x in [low.x, high.x] {
        for y in [low.y, high.y] {
            for z in [low.z, high.z] {
                points.push(Vec3::new(x, y, z));
            }
        }
    }
    ColliderShape::ConvexHull {
        points: points.into(),
    }
}

fn body(app: &mut App, pieces: Vec<ColliderShape>, at: DVec3, yaw: f32) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)),
            RigidBody::fixed(),
            Collider {
                shape: ColliderShape::Compound(
                    pieces
                        .into_iter()
                        .map(|s| (Vec3::ZERO, Quat::IDENTITY, s))
                        .collect(),
                ),
                ..Default::default()
            },
        ))
        .id()
}

/// The ridge of the model house's roof, for a pitch in degrees.
fn ridge(pitch: f32) -> f32 {
    6.0 + pitch.to_radians().tan() * 3.25
}

/// A model house, 6 m wide (x) and 5 m deep: a ground storey 3 m tall, an upper storey that
/// juts out half a meter over the front (+z), and a gable roof of `pitch` degrees whose
/// eaves stand out half a meter front and back, its ridge along x.
fn house(app: &mut App, at: DVec3, pitch: f32) -> Entity {
    let top = ridge(pitch);
    let roof = ColliderShape::ConvexHull {
        points: vec![
            Vec3::new(-3.3, 6.0, -3.0),
            Vec3::new(3.3, 6.0, -3.0),
            Vec3::new(-3.3, 6.0, 3.5),
            Vec3::new(3.3, 6.0, 3.5),
            Vec3::new(-3.3, top, 0.25),
            Vec3::new(3.3, top, 0.25),
        ]
        .into(),
    };
    body(
        app,
        vec![
            boxed(Vec3::new(-3.0, 0.0, -2.5), Vec3::new(3.0, 3.0, 2.5)),
            boxed(Vec3::new(-3.0, 3.0, -2.5), Vec3::new(3.0, 6.0, 3.0)),
            roof,
        ],
        at,
        0.0,
    )
}

fn pilot(app: &mut App, at: DVec3) -> Entity {
    let e = app
        .world
        .spawn((Transform::from_translation(at), MovementProfile::pilot()))
        .id();
    app.update();
    app.world.get_mut::<Mover>(e).unwrap().variable_jump = true;
    run(app, 0.3);
    e
}

fn intent(app: &mut App, e: Entity, f: impl FnOnce(&mut MoveIntent)) {
    f(&mut app.world.get_mut::<MoveIntent>(e).unwrap());
}

fn tap_jump(app: &mut App, e: Entity) {
    intent(app, e, |i| i.jump = true);
    app.update();
    intent(app, e, |i| i.jump = false);
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn mover(app: &App, e: Entity) -> Mover {
    app.world.get::<Mover>(e).unwrap().clone()
}

/// What the pilot holds, in a word.
fn held(m: &Mover) -> &'static str {
    if m.face
        .is_some_and(|f| f.wall.is_some_and(|w| w.round.is_some()))
    {
        "round"
    } else if m.face.is_some() {
        "wall"
    } else if m.hang.is_some() {
        "hang"
    } else if m.mantle.is_some() {
        "mantle"
    } else if m.perch.is_some() {
        "perch"
    } else if m.grounded {
        "ground"
    } else {
        "air"
    }
}

thread_local! {
    /// Steps between the lines of a [`steer`] log (`VANTRESS_LOG` sets it).
    static LOG_EVERY: std::cell::Cell<usize> = const { std::cell::Cell::new(15) };
}

/// Runs up to `secs` with the stick held along `stick`, until `done`; says how long it took
/// and what happened on the way (four lines a second).
fn steer(
    app: &mut App,
    e: Entity,
    stick: Vec3,
    secs: f64,
    mut done: impl FnMut(&Mover, DVec3) -> bool,
) -> (f64, String) {
    intent(app, e, |i| {
        i.direction = stick;
        i.look = stick.try_normalize();
    });
    let mut log = String::new();
    let mut t = 0.0;
    let mut k = 0;
    while t < secs {
        app.update();
        t += DT;
        let m = mover(app, e);
        let p = pos(app, e);
        if k % LOG_EVERY.with(|l| l.get()) == 0 {
            log.push_str(&format!(
                "\n{t:5.2} {:6.2} {:6.2} {:6.2} {} {:?}",
                p.x,
                p.y,
                p.z,
                held(&m),
                m.mode
            ));
        }
        k += 1;
        if done(&m, p) {
            break;
        }
    }
    (t, log)
}

/// Walks at the wall along `stick`, jumps at it, and says whether it is held.
fn take_hold(app: &mut App, e: Entity, stick: Vec3) -> String {
    let (_, mut log) = steer(app, e, stick, 0.5, |_, _| false);
    tap_jump(app, e);
    let (_, more) = steer(app, e, stick, 1.0, |m, _| m.face.is_some());
    log.push_str(&more);
    log
}

#[test]
fn a_jump_at_a_wall_with_the_stick_into_it_takes_hold_and_the_stick_climbs() {
    let mut app = app();
    house(&mut app, DVec3::ZERO, 40.0);
    // The west wall (the gable's): no eaves over it for five meters.
    let c = pilot(&mut app, DVec3::new(-4.2, 0.9, -1.0));
    let log = take_hold(&mut app, c, Vec3::X);
    let m = mover(&app, c);
    assert!(m.face.is_some(), "holds the wall:{log}");
    assert_eq!(m.mode, LocomotionMode::Climb);
    // Up: about two meters a second, faster with sprint.
    let y0 = pos(&app, c).y;
    let (_, log) = steer(&mut app, c, Vec3::X, 1.0, |_, _| false);
    let rose = pos(&app, c).y - y0;
    assert!(
        (1.5..2.6).contains(&rose),
        "rose {rose:.2} m in a second:{log}"
    );
    // No stick: stays where it is.
    let y1 = pos(&app, c).y;
    let (_, log) = steer(&mut app, c, Vec3::ZERO, 0.6, |_, _| false);
    assert!((pos(&app, c).y - y1).abs() < 0.45, "hangs on:{log}");
    assert!(mover(&app, c).face.is_some());
    // Sideways along it.
    let z0 = pos(&app, c).z;
    let (_, log) = steer(&mut app, c, Vec3::Z, 1.0, |_, _| false);
    let went = pos(&app, c).z - z0;
    assert!(
        (0.8..2.0).contains(&went),
        "went {went:.2} m along it:{log}"
    );
    // Back: down to the ground, and off.
    let (secs, log) = steer(&mut app, c, Vec3::NEG_X, 6.0, |m, _| {
        m.grounded && m.face.is_none()
    });
    assert!(secs < 4.0, "down in {secs:.2} s:{log}");
    assert!(pos(&app, c).y < 1.0, "{log}");
}

#[test]
fn a_climber_goes_on_round_a_houses_corner() {
    let mut app = app();
    house(&mut app, DVec3::ZERO, 40.0);
    let c = pilot(&mut app, DVec3::new(-4.2, 0.9, -1.5));
    take_hold(&mut app, c, Vec3::X);
    steer(&mut app, c, Vec3::X, 0.8, |_, _| false);
    // Along the west wall to its back corner, and on with the stick held the same way:
    // along the back wall.
    let (secs, log) = steer(&mut app, c, Vec3::NEG_Z, 6.0, |m, p| {
        m.face.is_some() && p.x > -1.5
    });
    let (m, p) = (mover(&app, c), pos(&app, c));
    assert!(secs < 5.0 && m.face.is_some(), "round the corner:{log}");
    assert!(
        (p.z + 2.5 + 0.42).abs() < 0.2 && p.y > 2.0,
        "on the back wall at {p:?}:{log}"
    );
}

#[test]
fn a_wall_is_not_caught_without_the_stick_into_it_nor_by_one_who_cannot_climb() {
    let mut app = app();
    house(&mut app, DVec3::ZERO, 40.0);
    // A jump beside the wall, the stick along it.
    let c = pilot(&mut app, DVec3::new(-3.5, 0.9, -1.0));
    tap_jump(&mut app, c);
    let (_, log) = steer(&mut app, c, Vec3::Z * 0.6, 1.2, |m, _| m.face.is_some());
    assert!(mover(&app, c).face.is_none(), "{log}");
    // A soldier jumps at it.
    let s = app
        .world
        .spawn((
            Transform::from_translation(DVec3::new(-4.2, 0.9, 1.0)),
            MovementProfile::human(),
        ))
        .id();
    run(&mut app, 0.3);
    let log = take_hold(&mut app, s, Vec3::X);
    assert!(mover(&app, s).face.is_none(), "{log}");
}

#[test]
fn crouch_lets_go_of_a_wall_and_jump_kicks_off_it() {
    let mut app = app();
    house(&mut app, DVec3::ZERO, 40.0);
    let c = pilot(&mut app, DVec3::new(-4.2, 0.9, -1.0));
    take_hold(&mut app, c, Vec3::X);
    steer(&mut app, c, Vec3::X, 1.0, |_, _| false);
    // Jump with the stick back: off the wall, away from it.
    intent(&mut app, c, |i| i.direction = Vec3::NEG_X);
    tap_jump(&mut app, c);
    let m = mover(&app, c);
    assert!(m.face.is_none() && m.velocity.x < -3.0, "{:?}", m.velocity);
    // Another on it, then crouch: let go.
    let d = pilot(&mut app, DVec3::new(-4.2, 0.9, 1.0));
    let log = take_hold(&mut app, d, Vec3::X);
    assert!(mover(&app, d).face.is_some(), "{log}");
    run(&mut app, 0.4);
    intent(&mut app, d, |i| {
        i.direction = Vec3::ZERO;
        i.crouch = true;
    });
    app.update();
    intent(&mut app, d, |i| i.crouch = false);
    assert!(mover(&app, d).face.is_none());
}

#[test]
fn up_the_back_of_a_house_round_its_eaves_and_onto_a_roof_that_can_be_stood_on() {
    let mut app = app();
    house(&mut app, DVec3::ZERO, 40.0);
    let c = pilot(&mut app, DVec3::new(0.0, 0.9, -3.8));
    let log = take_hold(&mut app, c, Vec3::Z);
    assert!(mover(&app, c).face.is_some(), "holds the wall:{log}");
    let (secs, log) = steer(&mut app, c, Vec3::Z, 10.0, |m, p| {
        m.grounded && m.face.is_none() && p.y > 6.5
    });
    let p = pos(&app, c);
    assert!(secs < 6.5, "on the roof in {secs:.2} s:{log}");
    assert!(p.z > -3.1 && p.y < ridge(40.0) as f64 + 1.0, "{log}");
}

#[test]
fn up_the_front_of_a_house_round_its_jetty_and_its_eaves() {
    let mut app = app();
    house(&mut app, DVec3::ZERO, 40.0);
    let c = pilot(&mut app, DVec3::new(1.0, 0.9, 3.9));
    let log = take_hold(&mut app, c, Vec3::NEG_Z);
    assert!(mover(&app, c).face.is_some(), "holds the wall:{log}");
    let (secs, log) = steer(&mut app, c, Vec3::NEG_Z, 12.0, |m, p| {
        m.grounded && m.face.is_none() && p.y > 6.5
    });
    assert!(secs < 8.0, "on the roof in {secs:.2} s:{log}");
}

#[test]
fn a_sprint_into_a_wall_with_a_jetty_over_the_head_takes_hold_of_it() {
    let mut app = app();
    // A wall, and at the head a soffit that leans out 25° to an upper wall 0.3 m forward of
    // it: nothing to run up, the head would meet the soffit.
    let jetty = ColliderShape::ConvexHull {
        points: [-3.0, 3.0]
            .into_iter()
            .flat_map(|x| {
                [
                    Vec3::new(x, 1.68, -4.0),
                    Vec3::new(x, 2.32, -3.7),
                    Vec3::new(x, 6.0, -3.7),
                    Vec3::new(x, 6.0, -4.0),
                ]
            })
            .collect::<Vec<_>>()
            .into(),
    };
    body(
        &mut app,
        vec![
            boxed(Vec3::new(-3.0, 0.0, -6.0), Vec3::new(3.0, 6.0, -4.0)),
            jetty,
        ],
        DVec3::ZERO,
        0.0,
    );
    // One who cannot climb walls is stopped by it; the pilot, sprinting, has its hands on
    // it without a jump.
    let h = app
        .world
        .spawn((
            Transform::from_translation(DVec3::new(-1.5, 0.9, 1.0)),
            MovementProfile::human(),
        ))
        .id();
    let c = pilot(&mut app, DVec3::new(1.0, 0.9, 1.0));
    intent(&mut app, h, |i| {
        i.direction = Vec3::NEG_Z;
        i.sprint = true;
    });
    intent(&mut app, c, |i| i.sprint = true);
    let (secs, log) = steer(&mut app, c, Vec3::NEG_Z, 2.5, |m, _| m.face.is_some());
    assert!(secs < 2.0, "the pilot holds the wall:{log}");
    run(&mut app, 1.0);
    let (m, at) = (mover(&app, h), pos(&app, h));
    assert!(
        m.face.is_none() && at.y < 1.2,
        "the human does not: {at:.2?}"
    );
    // And on up round the jetty onto the top.
    let (secs, log) = steer(&mut app, c, Vec3::NEG_Z, 12.0, |m, p| {
        m.grounded && m.face.is_none() && p.y > 6.5
    });
    assert!(secs < 10.0, "on the top in {secs:.2} s:{log}");
}

#[test]
fn a_roof_too_steep_to_stand_on_is_climbed_to_its_ridge() {
    let mut app = app();
    house(&mut app, DVec3::ZERO, 65.0);
    let c = pilot(&mut app, DVec3::new(0.0, 0.9, -3.8));
    let log = take_hold(&mut app, c, Vec3::Z);
    assert!(mover(&app, c).face.is_some(), "holds the wall:{log}");
    let top = ridge(65.0) as f64;
    // (The stick is let go of once the ridge is under the feet.)
    let (secs, log) = steer(&mut app, c, Vec3::Z, 14.0, |m, _| m.perch.is_some());
    assert!(secs < 10.0, "at the ridge in {secs:.2} s:{log}");
    let (_, more) = steer(&mut app, c, Vec3::ZERO, 2.0, |_, _| false);
    let (m, p) = (mover(&app, c), pos(&app, c));
    assert!(
        m.perch.is_some() && (p.y - (top + 0.9)).abs() < 0.1 && (p.z - 0.25).abs() < 0.1,
        "crouches on the ridge at {p:?}:{log}{more}"
    );
    // Along the ridge with the stick along it.
    let (_, log) = steer(&mut app, c, Vec3::X, 1.0, |_, _| false);
    let q = pos(&app, c);
    assert!(
        (1.8..2.8).contains(&(q.x - p.x)) && (q.y - p.y).abs() < 0.1 && (q.z - 0.25).abs() < 0.1,
        "along the ridge to {q:?}:{log}"
    );
    // The stick held down the far side: climbing down it, to its eaves.
    let (_, log) = steer(&mut app, c, Vec3::Z, 1.5, |m, _| m.face.is_some());
    assert!(mover(&app, c).face.is_some(), "onto the far side:{log}");
    let (_, log) = steer(&mut app, c, Vec3::Z, 2.0, |_, _| false);
    let r = pos(&app, c);
    assert!(
        mover(&app, c).face.is_some() && r.y < q.y - 2.0 && r.z > 1.5,
        "down the far side to {r:?}:{log}"
    );
}

/// Sides of the town's houses a walk straight at them does not get up (2026-12-13): a
/// counter under an awning with no room to stand on it, and a dormer's overhang met at
/// 57% of the height. The climber is not trapped at either: a step to the side goes on.
/// (The third of that day, the tenement's notch beside its outside stair, is climbed since
/// the hands hold lower right under what stands out, 2026-12-15.)
const NOT_CLIMBED: [(&str, usize); 2] = [("shop_house", 3), ("lodging_house", 3)];

/// The town's own fitted bodies, where `VANTRESS_HULLS` names the folder they were written
/// to: every house is climbed from the ground to somewhere to stand above its eaves, from
/// each of its four sides. `VANTRESS_HOUSE` and `VANTRESS_SIDE` pick one (and print what
/// happened), `VANTRESS_LOG` sets the steps between log lines, `VANTRESS_PROFILE` prints the
/// side's section.
#[test]
fn the_towns_houses_are_climbed_from_every_side() {
    let Ok(dir) = std::env::var("VANTRESS_HULLS") else {
        return;
    };
    let only = std::env::var("VANTRESS_HOUSE").ok();
    if let Some(n) = std::env::var("VANTRESS_LOG")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        LOG_EVERY.with(|l| l.set(n));
    }
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|f| Some(f.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "hulls"))
        .collect();
    files.sort();
    let mut failed = Vec::new();
    for file in files {
        let name = file.file_stem().unwrap().to_string_lossy().to_string();
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        let pieces: Vec<Vec<Vec3>> = text
            .lines()
            .map(|l| {
                let n: Vec<f32> = l
                    .split_whitespace()
                    .filter_map(|v| v.parse().ok())
                    .collect();
                n.as_chunks::<3>()
                    .0
                    .iter()
                    .map(|c| Vec3::from_array(*c))
                    .collect()
            })
            .filter(|p: &Vec<Vec3>| p.len() >= 4)
            .collect();
        let all = || pieces.iter().flatten().copied();
        let low = all().reduce(Vec3::min).unwrap();
        let high = all().reduce(Vec3::max).unwrap();
        let mid = (low + high) * 0.5;
        for (side, way) in [
            (0, Vec3::X),
            (1, Vec3::NEG_X),
            (2, Vec3::Z),
            (3, Vec3::NEG_Z),
        ] {
            if std::env::var("VANTRESS_SIDE").is_ok_and(|s| s != side.to_string()) {
                continue;
            }
            let mut app = app();
            let shapes = pieces
                .iter()
                .map(|p| ColliderShape::ConvexHull {
                    points: p.clone().into(),
                })
                .collect();
            body(&mut app, shapes, DVec3::new(0.0, -low.y as f64, 0.0), 0.0);
            // From outside the side `way` looks at, walking in.
            let half = (high - low) * 0.5;
            let out = half.x * way.x.abs() + half.z * way.z.abs() + 2.5;
            let start = Vec3::new(mid.x, 0.9, mid.z) - way * out;
            if std::env::var_os("VANTRESS_PROFILE").is_some() {
                // The side's section where the pilot meets it: what a ray in finds, by height.
                run(&mut app, 0.1);
                let q = app
                    .world
                    .resource::<engine_world::physics::PhysicsQueries>()
                    .0
                    .clone();
                let filter = engine_world::physics::QueryFilter::default();
                let mut h = 0.2;
                while h < high.y - low.y + 0.3 {
                    let from = DVec3::new(start.x as f64, h as f64, start.z as f64);
                    let hit = q.raycast(from, way, 12.0, &filter);
                    println!(
                        "  {h:5.1} {}",
                        hit.map_or("-".to_string(), |x| format!(
                            "{:5.2} in, normal {:.2?}",
                            x.distance - 2.5,
                            x.normal
                        ))
                    );
                    h += 0.2;
                }
            }
            let c = pilot(&mut app, start.as_dvec3());
            let (_, mut log) = steer(&mut app, c, way, 3.0, |m, _| {
                m.velocity.length() < 0.5 && m.grounded
            });
            let height = (high.y - low.y) as f64;
            // A player's way: jump at it, hold the stick; where it stops, jump again. Up is
            // standing (or perched) over 45% of its height.
            let mut up = 0.0;
            let stood = |m: &Mover, p: DVec3| {
                (m.grounded
                    || m.perch.is_some()
                    || matches!(m.mode, LocomotionMode::Walk | LocomotionMode::Run))
                    && m.face.is_none()
                    && m.mantle.is_none()
                    && p.y - 0.9 > height * 0.45
            };
            for _ in 0..6 {
                // (Held a moment, as for a full jump.)
                intent(&mut app, c, |i| i.jump = true);
                let (_, more) = steer(&mut app, c, way, 0.2, |_, _| false);
                log.push_str(&more);
                intent(&mut app, c, |i| i.jump = false);
                let (_, more) = steer(&mut app, c, way, 12.0, |m, p| {
                    stood(m, p)
                        || (m.grounded
                            && m.face.is_none()
                            && m.mantle.is_none()
                            && m.mode_secs > 0.6)
                        || m.face.is_some_and(|f| f.moving.is_none() && f.secs > 1.0)
                            && m.velocity.length() < 0.05
                });
                log.push_str(&more);
                let (m, p) = (mover(&app, c), pos(&app, c));
                up = p.y - 0.9;
                if stood(&m, p) {
                    break;
                }
            }
            let m = mover(&app, c);
            let ok = stood(&m, pos(&app, c));
            println!(
                "{name} side {side}: {} at {up:.1} of {height:.1} m ({})",
                if ok { "up" } else { "STUCK" },
                held(&m)
            );
            if !ok {
                if only.is_some() {
                    println!("{log}");
                }
                if NOT_CLIMBED.contains(&(name.as_str(), side)) {
                    continue;
                }
                failed.push(format!(
                    "{name} side {side} at {up:.1} of {height:.1} ({})",
                    held(&m)
                ));
            }
        }
    }
    assert!(failed.is_empty(), "not climbed: {failed:#?}");
}
