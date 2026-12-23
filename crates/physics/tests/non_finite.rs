//! Non-finite numbers (NaN, infinity) from gameplay stop at the physics door, and a simulation
//! that blows up beside a character does not take the character with it. In a film trial
//! (2026-12-22) a burning bandit's ragdoll went non-finite when the hero cut it, and one step
//! later the hero's own body was switched off with it, for good.

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_physics::PhysicsPlugin;
use engine_world::WorldPlugin;
use engine_world::physics::{
    ApplyImpulse, CharacterController, CharacterMove, CharacterState, Collider, ExternalForce,
    Joint, JointKind, PhysicsQueries, QueryFilter, RigidBody, SwitchedOff, Velocity,
};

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
    app
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

/// What a ray straight down onto `e` hits first.
fn seen_from_above(app: &App, e: Entity) -> Option<Entity> {
    let q = app.world.resource::<PhysicsQueries>().clone();
    let p = pos(app, e);
    q.raycast(
        DVec3::new(p.x, 10.0, p.z),
        -Vec3::Y,
        40.0,
        &QueryFilter::default(),
    )
    .map(|h| h.entity)
}

struct Scene {
    app: App,
    hero: Entity,
    parts: Vec<Entity>,
}

/// A floor, a character standing on it, and a "ragdoll" standing a centimetre from the
/// character's capsule: a column of six boxes on ball joints.
fn scene() -> Scene {
    let mut app = app();
    app.world.spawn((
        Transform::from_xyz(0.0, -0.5, 0.0),
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(30.0, 0.5, 30.0)),
    ));
    let hero = app
        .world
        .spawn((
            Transform::from_xyz(0.0, 0.92, 0.0),
            CharacterController::default(),
            CharacterMove { velocity: -Vec3::Y },
        ))
        .id();
    let parts: Vec<Entity> = (0..6)
        .map(|i| {
            app.world
                .spawn((
                    Transform::from_xyz(0.5, 0.15 + 0.3 * i as f64, 0.0),
                    RigidBody::dynamic(),
                    Collider::cuboid(Vec3::splat(0.14)),
                    Velocity::default(),
                    ExternalForce::default(),
                ))
                .id()
        })
        .collect();
    for pair in parts.windows(2) {
        app.world.spawn(Joint {
            kind: JointKind::Spherical { cone_limit: None },
            body_a: pair[0],
            body_b: Some(pair[1]),
            anchor_a: Vec3::new(0.0, 0.15, 0.0),
            anchor_b: DVec3::new(0.0, -0.15, 0.0),
            break_force: None,
            collide_connected: false,
        });
    }
    for _ in 0..20 {
        app.update();
    }
    Scene { app, hero, parts }
}

impl Scene {
    /// The character is where it stood, can be hit, and walks when told to.
    fn the_hero_is_well(&mut self, why: &str) {
        let (app, hero) = (&mut self.app, self.hero);
        for step in 0..30 {
            app.update();
            let p = pos(app, hero);
            assert!(
                p.is_finite() && p.length() < 0.95,
                "{why}: the hero is at {p:?}"
            );
            assert_eq!(
                seen_from_above(app, hero),
                Some(hero),
                "{why}, step {step}: nothing can hit the hero"
            );
        }
        app.world.get_mut::<CharacterMove>(hero).unwrap().velocity = Vec3::new(-2.0, -1.0, 0.0);
        for _ in 0..30 {
            app.update();
        }
        let p = pos(app, hero);
        assert!(
            (p.x + 1.0).abs() < 0.1,
            "{why}: told to walk 1 m, it is at {p:?}"
        );
        assert!(app.world.get::<CharacterState>(hero).unwrap().grounded);
        assert_eq!(seen_from_above(app, hero), Some(hero), "{why}");
    }

    /// The ragdoll's parts are somewhere finite and still simulate: lifted, the top one rises.
    fn the_ragdoll_is_well(&mut self, why: &str) {
        let app = &mut self.app;
        for _ in 0..10 {
            app.update();
        }
        for e in &self.parts {
            let p = pos(app, *e);
            assert!(
                p.is_finite() && p.length() < 5.0,
                "{why}: a part is at {p:?}"
            );
        }
        let top = *self.parts.last().unwrap();
        let before = pos(app, top).y;
        app.world.get_mut::<ExternalForce>(top).unwrap().force = Vec3::Y * 2_000.0;
        for _ in 0..10 {
            app.update();
        }
        let rose = pos(app, top).y - before;
        assert!(rose > 0.05, "{why}: lifted, the top part rose {rose} m");
    }
}

#[test]
fn a_ragdoll_that_blows_up_does_not_switch_off_the_character_beside_it() {
    let mut s = scene();
    // Finite, so it is let in; inside the step it overflows and everything jointed to it or
    // touching it goes non-finite. Rapier switches the parts off where they were.
    let part = s.parts[2];
    s.app.world.get_mut::<ExternalForce>(part).unwrap().force = Vec3::new(-3.0e38, 0.0, 0.0);
    s.the_hero_is_well("a force that overflows");
    for e in &s.parts {
        assert!(pos(&s.app, *e).is_finite());
    }
}

#[test]
fn a_ragdoll_switched_off_simulates_again_once_its_owner_places_it() {
    let mut s = scene();
    let part = s.parts[2];
    s.app.world.get_mut::<ExternalForce>(part).unwrap().force = Vec3::new(-3.0e38, 0.0, 0.0);
    for _ in 0..5 {
        s.app.update();
    }
    // Switched off: gravity leaves a part put in the air where it is... until it is placed.
    s.app.world.get_mut::<ExternalForce>(part).unwrap().force = Vec3::ZERO;
    let top = *s.parts.last().unwrap();
    let was = pos(&s.app, top);
    for _ in 0..20 {
        s.app.update();
    }
    assert_eq!(pos(&s.app, top), was, "switched off, it stays");
    // Their owner can see it, and nobody else is marked.
    for e in &s.parts {
        assert!(s.app.world.get::<SwitchedOff>(*e).is_some());
    }
    assert!(s.app.world.get::<SwitchedOff>(s.hero).is_none());
    for (i, e) in s.parts.clone().into_iter().enumerate() {
        let mut t = s.app.world.get_mut::<Transform>(e).unwrap();
        t.translation = DVec3::new(3.0, 2.15 + 0.3 * i as f64, 0.0);
    }
    for _ in 0..90 {
        s.app.update();
    }
    let p = pos(&s.app, top);
    assert!(
        p.is_finite() && p.y < 2.0,
        "placed, the column falls: {p:?}"
    );
    for e in &s.parts {
        assert!(s.app.world.get::<SwitchedOff>(*e).is_none(), "back on");
    }
    // In one piece: its joints were made again.
    let end = |e: Entity, y: f32| {
        let t = s.app.world.get::<Transform>(e).unwrap();
        t.translation + (t.rotation * Vec3::new(0.0, y, 0.0)).as_dvec3()
    };
    for pair in s.parts.windows(2) {
        let gap = end(pair[0], 0.15).distance(end(pair[1], -0.15));
        assert!(gap < 0.02, "a joint's ends are {gap} m apart");
    }
}

#[test]
fn non_finite_inputs_to_a_body_are_dropped() {
    let nan = Vec3::new(f32::NAN, 0.0, 0.0);
    let inf = Vec3::new(0.0, f32::INFINITY, 0.0);
    for bad in [nan, inf] {
        let mut s = scene();
        let part = s.parts[2];
        s.app.world.get_mut::<ExternalForce>(part).unwrap().force = bad;
        s.app.update();
        s.app.world.get_mut::<ExternalForce>(part).unwrap().torque = bad;
        s.app.update();
        s.app.world.get_mut::<ExternalForce>(part).unwrap().at = Some(bad.as_dvec3());
        s.app.update();
        *s.app.world.get_mut::<ExternalForce>(part).unwrap() = ExternalForce::default();
        s.the_ragdoll_is_well("a non-finite force");
        s.the_hero_is_well("a non-finite force");

        let mut s = scene();
        let part = s.parts[2];
        s.app.world.get_mut::<Velocity>(part).unwrap().linear = bad;
        s.app.update();
        s.app.world.get_mut::<Velocity>(part).unwrap().angular = bad;
        s.the_ragdoll_is_well("a non-finite velocity");
        s.the_hero_is_well("a non-finite velocity");

        let mut s = scene();
        let part = s.parts[2];
        s.app.world.get_mut::<Transform>(part).unwrap().translation = bad.as_dvec3();
        // (Awake, the body's `Transform` is put right by the next write back.)
        s.the_ragdoll_is_well("a non-finite position");
        s.the_hero_is_well("a non-finite position");

        let mut s = scene();
        let part = s.parts[2];
        s.app.world.write_message(ApplyImpulse {
            entity: part,
            impulse: bad,
            at: None,
            angular: Vec3::ZERO,
        });
        s.app.world.write_message(ApplyImpulse {
            entity: part,
            impulse: Vec3::ZERO,
            at: Some(bad.as_dvec3()),
            angular: bad,
        });
        s.the_ragdoll_is_well("a non-finite impulse");
        s.the_hero_is_well("a non-finite impulse");
    }
}

#[test]
fn non_finite_inputs_to_a_character_are_dropped() {
    let nan = Vec3::new(f32::NAN, 0.0, 0.0);
    let inf = Vec3::new(0.0, f32::INFINITY, 0.0);
    for bad in [nan, inf] {
        let mut s = scene();
        let hero = s.hero;
        s.app.world.get_mut::<CharacterMove>(hero).unwrap().velocity = bad;
        for _ in 0..3 {
            s.app.update();
        }
        s.app.world.get_mut::<CharacterMove>(hero).unwrap().velocity = -Vec3::Y;
        s.the_hero_is_well("a non-finite move");

        // Its `Transform` is put back where it stands, without gameplay's help.
        let mut s = scene();
        s.app.world.get_mut::<Transform>(hero).unwrap().translation = bad.as_dvec3();
        s.app.update();
        s.the_hero_is_well("a non-finite position");
    }
}

#[test]
fn a_body_or_character_spawned_somewhere_non_finite_waits_for_a_real_place() {
    let mut s = scene();
    let nowhere = Transform::from_xyz(f64::NAN, 1.0, 0.0);
    let crate_ = s
        .app
        .world
        .spawn((
            nowhere,
            RigidBody::dynamic(),
            Collider::cuboid(Vec3::splat(0.2)),
        ))
        .id();
    let walker = s
        .app
        .world
        .spawn((
            nowhere,
            CharacterController::default(),
            CharacterMove { velocity: -Vec3::Y },
        ))
        .id();
    for _ in 0..10 {
        s.app.update();
    }
    // Nothing else is touched by them (a region anchored nowhere would be).
    for e in s.parts.clone() {
        assert!(pos(&s.app, e).is_finite());
    }
    s.app
        .world
        .get_mut::<Transform>(crate_)
        .unwrap()
        .translation = DVec3::new(-4.0, 3.0, 0.0);
    s.app
        .world
        .get_mut::<Transform>(walker)
        .unwrap()
        .translation = DVec3::new(-6.0, 1.5, 0.0);
    for _ in 0..120 {
        s.app.update();
    }
    let p = pos(&s.app, crate_);
    assert!(
        (p.y - 0.2).abs() < 0.02,
        "given a place, the crate fell to the floor: {p:?}"
    );
    let p = pos(&s.app, walker);
    assert!(
        (p.y - 0.92).abs() < 0.05,
        "given a place, the walker stands: {p:?}"
    );
    assert_eq!(seen_from_above(&s.app, walker), Some(walker));
    s.the_hero_is_well("neighbours spawned nowhere");
}
