//! Level of detail: far physics simulates coarsely, splits off and merges back
//! (`engine_physics::lod`).

use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_physics::{PhysicsPlugin, PhysicsStats};
use engine_world::physics::{
    CharacterController, CharacterMove, Collider, ColliderShape, RigidBody, Velocity,
};
use engine_world::{Gravity, Scalability, SimulationFocus, WorldPlugin};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins(WorldPlugin);
    app.add_plugins(PhysicsPlugin);
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.world.resource_mut::<FixedTime>().set_hz(60.0);
    app.world
        .spawn((Transform::default(), SimulationFocus::default()));
    // Simulate far out, so the coarse and half rate tiers are seen instead of resting.
    app.world.resource_mut::<Scalability>().simulation_m = 10_000.0;
    app
}

fn stats(app: &App) -> PhysicsStats {
    *app.world.resource::<PhysicsStats>()
}

/// A flat floor 2.4 km across, its top at y = 0.
fn floor(app: &mut App) {
    app.world.spawn((
        Transform::from_xyz(0.0, -0.5, 0.0),
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(1200.0, 0.5, 1200.0)),
    ));
}

fn seeded(mut seed: u64) -> impl FnMut() -> f32 {
    move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 33) as f64 / (1u64 << 31) as f64) as f32
    }
}

fn rock(app: &mut App, at: DVec3, rnd: &mut impl FnMut() -> f32) -> Entity {
    let size = Vec3::new(0.18 + 0.12 * rnd(), 0.12 + 0.1 * rnd(), 0.15 + 0.12 * rnd());
    let points: Vec<Vec3> = (0..12)
        .map(|_| {
            Vec3::new(rnd() * 2.0 - 1.0, rnd() * 2.0 - 1.0, rnd() * 2.0 - 1.0).normalize() * size
        })
        .collect();
    app.world
        .spawn((
            Transform::from_translation(at).with_rotation(Quat::from_rotation_y(rnd() * 6.0)),
            RigidBody::dynamic(),
            Collider {
                shape: ColliderShape::ConvexHull {
                    points: points.into(),
                },
                ..Collider::cuboid(Vec3::ONE)
            }
            .with_density(2700.0),
            Velocity::default(),
        ))
        .id()
}

/// A kinematic drum (radius 3 m, 4 m long) turning about +Z, with `rocks` rocks inside.
fn drum(app: &mut App, center: DVec3, rocks: usize, rnd: &mut impl FnMut() -> f32) -> Vec<Entity> {
    let body = app
        .world
        .spawn((
            Transform::from_translation(center),
            RigidBody::kinematic(),
            Velocity {
                linear: Vec3::ZERO,
                angular: Vec3::new(0.0, 0.0, 0.6),
            },
        ))
        .id();
    let staves = 10;
    let half_chord = 3.0 * (std::f32::consts::PI / staves as f32).tan() + 0.1;
    for k in 0..staves {
        let a = k as f32 / staves as f32 * std::f32::consts::TAU;
        app.world.spawn((
            Transform::from_xyz(a.cos() as f64 * 3.2, a.sin() as f64 * 3.2, 0.0)
                .with_rotation(Quat::from_rotation_z(a)),
            Collider::cuboid(Vec3::new(0.2, half_chord, 2.3)),
            ChildOf(body),
        ));
    }
    for z in [-2.15, 2.15] {
        app.world.spawn((
            Transform::from_xyz(0.0, 0.0, z),
            Collider::cuboid(Vec3::new(3.4, 3.4, 0.15)),
            ChildOf(body),
        ));
    }
    (0..rocks)
        .map(|i| {
            let cell = |k: usize| (k as f64 - 2.5) * 0.6;
            let at = DVec3::new(cell(i % 6), cell((i / 6) % 6), cell(i / 36) * 0.8);
            rock(app, center + at, rnd)
        })
        .collect()
}

fn position(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

#[test]
fn far_drums_tumble_coarsely_and_keep_their_rocks() {
    let mut app = app();
    let mut rnd = seeded(3);
    let drums: Vec<(DVec3, Vec<Entity>)> = [20.0, 300.0, 900.0]
        .into_iter()
        .map(|x| {
            let c = DVec3::new(x, 3.5, 0.0);
            (c, drum(&mut app, c, 60, &mut rnd))
        })
        .collect();
    app.update_n(240);
    let s = stats(&app);
    let full = s.awake - s.coarse_awake - s.half_rate_awake;
    // Each tier tumbles its own drum (the drums are kinematic movers too).
    assert!((55..=61).contains(&full), "{s:?}");
    assert!((55..=61).contains(&s.coarse_awake), "{s:?}");
    assert!((55..=61).contains(&s.half_rate_awake), "{s:?}");
    assert!(s.regions >= 3, "{s:?}");
    for (c, rocks) in &drums {
        for r in rocks {
            let p = position(&app, *r) - *c;
            assert!(
                DVec3::new(p.x, p.y, 0.0).length() < 3.3 && p.z.abs() < 2.3,
                "a rock left the drum at {c}: {p}"
            );
        }
    }
}

#[test]
fn far_piles_settle_and_sleep() {
    let mut app = app();
    floor(&mut app);
    let mut rnd = seeded(11);
    let mut rocks = Vec::new();
    for x in [400.0, 800.0] {
        for i in 0..40 {
            let at = DVec3::new(
                x + (i % 5) as f64 * 0.6,
                0.5 + (i / 25) as f64 * 0.6,
                ((i / 5) % 5) as f64 * 0.6,
            );
            rocks.push((x, rock(&mut app, at, &mut rnd)));
        }
    }
    let (mut coarse, mut half) = (0, 0);
    for _ in 0..600 {
        app.update();
        let s = stats(&app);
        coarse = coarse.max(s.coarse_awake);
        half = half.max(s.half_rate_awake);
    }
    assert!(
        coarse >= 35 && half >= 35,
        "coarse {coarse}, half rate {half}"
    );
    assert_eq!(stats(&app).awake, 0, "{:?}", stats(&app));
    for (x, r) in rocks {
        let p = position(&app, r);
        // (A rock's origin can sit just outside its hull of 12 random points.)
        assert!(p.y > -0.1 && p.y < 2.0, "rock at {p}");
        assert!(
            (p.x - x).abs() < 6.0 && p.z.abs() < 8.0,
            "rock rolled far: {p}"
        );
    }
}

#[test]
fn a_ball_flying_in_from_afar_hits_the_near_crate_at_full_detail() {
    let mut app = app();
    app.world.resource_mut::<Gravity>().uniform = Vec3::ZERO;
    // Something near the focus keeps the near region at full detail.
    let crate_ = app
        .world
        .spawn((
            Transform::from_xyz(5.0, 0.0, 0.0),
            RigidBody::dynamic(),
            Collider::cuboid(Vec3::splat(0.5)).with_density(200.0),
            Velocity::default(),
        ))
        .id();
    let ball = app
        .world
        .spawn((
            Transform::from_xyz(260.0, 0.0, 0.0),
            RigidBody::dynamic(),
            Collider::sphere(0.4).with_density(2000.0),
            Velocity {
                linear: Vec3::new(-40.0, 0.0, 0.0),
                angular: Vec3::ZERO,
            },
        ))
        .id();
    let mut was_coarse = false;
    let mut hit = None;
    for frame in 0..600 {
        app.update();
        let s = stats(&app);
        was_coarse |= s.coarse_awake == 1;
        let v = app.world.get::<Velocity>(crate_).unwrap().linear;
        if hit.is_none() && v.length() > 0.5 {
            hit = Some((frame, s));
        }
    }
    assert!(was_coarse, "the far ball never simulated coarsely");
    let (frame, s) = hit.expect("the ball never hit the crate");
    assert_eq!(
        (s.coarse_awake, s.half_rate_awake),
        (0, 0),
        "the hit (frame {frame}) was not at full detail: {s:?}"
    );
    assert!(
        position(&app, crate_).x < 0.0,
        "the crate wasn't knocked away"
    );
    let ball_v = app.world.get::<Velocity>(ball).unwrap().linear;
    assert!(ball_v.x > -40.0 * 0.8, "the ball didn't slow: {ball_v}");
}

#[test]
fn far_characters_keep_walking_every_frame() {
    let mut app = app();
    floor(&mut app);
    let mut rnd = seeded(5);
    // Rocks tumbling beside the walker make its region worth simulating at half rate.
    for i in 0..20 {
        rock(
            &mut app,
            DVec3::new(
                805.0 + (i % 5) as f64 * 0.6,
                1.0 + (i / 5) as f64 * 0.6,
                0.0,
            ),
            &mut rnd,
        );
    }
    let walker = app
        .world
        .spawn((
            Transform::from_xyz(800.0, 1.0, 0.0),
            CharacterController::default(),
            CharacterMove {
                velocity: Vec3::new(0.0, 0.0, 1.5),
            },
        ))
        .id();
    app.update_n(60);
    let mut last = position(&app, walker);
    for frame in 0..120 {
        app.update();
        let p = position(&app, walker);
        assert!(
            p.z - last.z > 0.01,
            "the walker stood still on frame {frame}"
        );
        last = p;
    }
    assert_eq!(stats(&app).half_rate_awake, 0, "{:?}", stats(&app));
}

#[test]
fn piles_past_the_simulation_range_rest_until_someone_comes_near() {
    let mut app = app();
    *app.world.resource_mut::<Scalability>() = Scalability::default();
    floor(&mut app);
    let mut rnd = seeded(5);
    // Rocks in the air 300 m out: past the range they stay there, not stepped.
    let rocks: Vec<Entity> = (0..20)
        .map(|i| {
            let at = DVec3::new(300.0 + (i % 5) as f64 * 0.6, 3.0, (i / 5) as f64 * 0.6);
            rock(&mut app, at, &mut rnd)
        })
        .collect();
    app.update_n(120);
    let s = stats(&app);
    assert_eq!(s.resting_awake, 20, "{s:?}");
    for r in &rocks {
        assert!(position(&app, *r).y > 2.9, "a resting rock fell");
    }
    // A shot flying in from as far keeps flying: travelling things don't rest.
    let ball = app
        .world
        .spawn((
            Transform::from_xyz(-300.0, 1.0, 0.0),
            RigidBody::dynamic(),
            Collider::sphere(0.3).with_density(2000.0),
            Velocity {
                linear: Vec3::new(30.0, 0.0, 0.0),
                angular: Vec3::ZERO,
            },
        ))
        .id();
    app.update_n(60);
    assert!(
        position(&app, ball).x > -290.0,
        "the far shot hung in the air"
    );
    // Walk the focus over: the rocks wake and fall.
    let focus = app
        .world
        .query_filtered::<Entity, With<SimulationFocus>>()
        .single(&app.world)
        .unwrap();
    app.world.get_mut::<Transform>(focus).unwrap().translation = DVec3::new(290.0, 2.0, 0.0);
    app.update_n(240);
    for r in &rocks {
        assert!(position(&app, *r).y < 1.0, "a rock never fell");
    }
}

/// A rock fallen through the ground far away (out there the terrain's colliders may not be
/// loaded) rests like the rest past the range, though it falls fast: it isn't travelling
/// anywhere, and kept its region stepping for good, falling ever deeper.
#[test]
fn a_rock_fallen_through_the_ground_far_away_rests() {
    let mut app = app();
    *app.world.resource_mut::<Scalability>() = Scalability::default();
    let rock = app
        .world
        .spawn((
            Transform::from_xyz(400.0, -120.0, 0.0),
            RigidBody::dynamic(),
            Collider::sphere(0.3).with_density(2000.0),
            Velocity {
                linear: Vec3::new(0.0, -40.0, 0.0),
                angular: Vec3::ZERO,
            },
        ))
        .id();
    app.update_n(30);
    let y = position(&app, rock).y;
    app.update_n(60);
    // Held as resting, or as out of the world (`grounding`): either way it stops.
    let s = stats(&app);
    assert_eq!(s.resting_awake + s.ungrounded, 1, "{s:?}");
    assert!(
        (position(&app, rock).y - y).abs() < 0.01,
        "the lost rock kept falling: {y} -> {}",
        position(&app, rock).y
    );
}

/// Out past the range, where the ground's colliders may not be loaded yet, a crate that starts
/// falling with nothing under it (the default ground is at y = 0, no collider there) is held
/// where it is, though a shot flying by keeps its region stepping; once the focus comes near
/// it is let go (there the terrain builds the ground under bodies at once).
#[test]
fn a_crate_with_no_ground_loaded_under_it_waits_for_it() {
    let mut app = app();
    *app.world.resource_mut::<Scalability>() = Scalability::default();
    let crate_ = app
        .world
        .spawn((
            Transform::from_xyz(305.0, 2.0, 5.0),
            RigidBody::dynamic(),
            Collider::cuboid(Vec3::splat(0.4)),
        ))
        .id();
    app.world.spawn((
        Transform::from_xyz(300.0, 100.0, 0.0),
        RigidBody::dynamic(),
        Collider::sphere(0.3).with_density(2000.0),
        Velocity {
            linear: Vec3::new(40.0, 0.0, 0.0),
            angular: Vec3::ZERO,
        },
    ));
    app.update_n(60);
    let s = stats(&app);
    assert_eq!(s.ungrounded, 1, "{s:?}");
    let y = position(&app, crate_).y;
    assert!(y > 1.8, "the crate fell to {y}");
    app.update_n(60);
    assert!(
        (position(&app, crate_).y - y).abs() < 1e-3,
        "the held crate moved"
    );
    // The focus comes near: it is let go, and falls (there is nothing under it at all).
    let focus = app
        .world
        .query_filtered::<Entity, With<SimulationFocus>>()
        .single(&app.world)
        .unwrap();
    app.world.get_mut::<Transform>(focus).unwrap().translation = DVec3::new(300.0, 2.0, 0.0);
    // (Each held body looks again on steps of its own: let go within a look's steps, it
    // falls, and may be held again under the ground before these frames are over.)
    let mut let_go = false;
    for _ in 0..90 {
        app.update();
        let_go |= stats(&app).ungrounded == 0 && position(&app, crate_).y < y - 0.1;
    }
    assert!(let_go, "the crate was never let go");
    assert!(
        position(&app, crate_).y < 0.0,
        "the crate didn't fall when let go"
    );
    // Under the ground, out of the world, it is held again, though the focus is near (as
    // Unreal's kill height stops what falls out of the level).
    app.update_n(120);
    // (The shot, fallen as far by now, with it.)
    assert_eq!(stats(&app).ungrounded, 2, "{:?}", stats(&app));
    let y = position(&app, crate_).y;
    // (Held soon after 3 m under: looked at every few steps, it falls a little further.)
    assert!((-25.0..-3.0).contains(&y), "the crate fell to {y}");
    app.update_n(30);
    assert!((position(&app, crate_).y - y).abs() < 1e-3, "it fell on");
}

/// Far bodies settle sooner: a crate drifting on at 0.12 m/s with no gravity (as a moored boat
/// rocks on ripples for good) sleeps 800 m off, at half rate, while its twin near the focus keeps
/// drifting; when the focus comes over, the far crate gets the usual rule back and wakes.
#[test]
fn a_slowly_drifting_crate_far_away_sleeps_and_wakes_when_the_focus_comes() {
    let mut app = app();
    app.world.resource_mut::<Gravity>().uniform = Vec3::ZERO;
    let drifting = |app: &mut App, x: f64| {
        app.world
            .spawn((
                Transform::from_xyz(x, 2.0, 0.0),
                RigidBody::dynamic(),
                Collider::cuboid(Vec3::splat(0.4)),
                Velocity {
                    linear: Vec3::new(0.0, 0.0, 0.12),
                    angular: Vec3::ZERO,
                },
            ))
            .id()
    };
    let (near, far) = (drifting(&mut app, 40.0), drifting(&mut app, 800.0));
    app.update_n(300);
    let (n0, f0) = (position(&app, near), position(&app, far));
    app.update_n(60);
    let (n1, f1) = (position(&app, near), position(&app, far));
    assert!(n1.z - n0.z > 0.05, "the near crate stopped: {n0} to {n1}");
    assert!(
        (f1 - f0).length() < 1e-4,
        "the far crate kept drifting: {f0} to {f1}"
    );
    let s = stats(&app);
    assert_eq!((s.awake, s.half_rate_awake), (1, 0), "{s:?}");
    // The focus comes over: the far crate is woken (it lay still, so it settles again).
    let focus = app
        .world
        .query_filtered::<Entity, With<SimulationFocus>>()
        .single(&app.world)
        .unwrap();
    app.world.get_mut::<Transform>(focus).unwrap().translation = DVec3::new(800.0, 2.0, 0.0);
    let mut awake = 0;
    for _ in 0..30 {
        app.update();
        awake = awake.max(stats(&app).awake);
    }
    assert_eq!(awake, 2, "the far crate wasn't woken: {:?}", stats(&app));
}

/// A focus that is itself a fast body (a rocket the camera rides) keeps stepping through a
/// frame of many steps: the frame's `FocusPoints` are where it was at the frame's start, and
/// measured from there its region left the simulation range and stopped mid-frame (Rocketry's
/// film: 7.8 km/s at 240 steps a frame, frozen for the last ~24 of them).
#[test]
fn a_fast_focus_body_keeps_stepping_through_a_long_frame() {
    let mut app = App::new();
    app.add_plugins(WorldPlugin);
    app.add_plugins(PhysicsPlugin);
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: 4.0 });
    app.world.resource_mut::<Time>().set_max_delta(10.0);
    app.world.resource_mut::<FixedTime>().set_hz(60.0);
    app.world.resource_mut::<FixedTime>().set_max_steps(240);
    let rocket = app
        .world
        .spawn((
            Transform::from_xyz(0.0, 100_000.0, 0.0),
            RigidBody::dynamic(),
            Collider::sphere(1.0),
            Velocity {
                linear: Vec3::new(7_800.0, 0.0, 0.0),
                angular: Vec3::ZERO,
            },
            SimulationFocus::default(),
        ))
        .id();
    // The first frame finds the rocket and the focus; the second is the long one.
    app.update();
    let from = app.world.get::<Transform>(rocket).unwrap().translation;
    app.update();
    let to = app.world.get::<Transform>(rocket).unwrap().translation;
    let flown = (to - from).x;
    assert!(
        flown > 30_000.0,
        "the rocket flew {flown:.0} m of its 31,200 in a 4 s frame"
    );
}
