//! A body split in two where it rests: the kept piece's collider shrinks in place and the
//! dropped piece is spawned at the same pose, touching the ground and the kept piece face to
//! face (a lunar module's ascent stage leaving its descent stage on the pad). Neither piece
//! may be flung on the first step.

use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_physics::PhysicsPlugin;
use engine_world::WorldPlugin;
use engine_world::physics::{Collider, ColliderShape, RigidBody, Velocity};

const DT: f64 = 1.0 / 60.0;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins(WorldPlugin);
    app.add_plugins(PhysicsPlugin);
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: DT });
    app.world.resource_mut::<FixedTime>().set_hz(60.0);
    app
}

fn ground(app: &mut App, field: bool, at: DVec3) {
    if field {
        let n = 33u32;
        app.world.spawn((
            Transform::from_translation(at),
            RigidBody::fixed(),
            Collider {
                shape: ColliderShape::Heightfield {
                    heights: vec![0.0; (n * n) as usize],
                    rows: n,
                    cols: n,
                    size: [64.0, 64.0],
                },
                ..Collider::default()
            },
        ));
    } else {
        app.world.spawn((
            Transform::from_translation(at + DVec3::new(0.0, -0.5, 0.0)),
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(20.0, 0.5, 20.0)),
        ));
    }
}

/// A stage on four foot pads: a box `half` round its middle `mid` above its origin, pads at
/// the origin's height under its corners.
fn legged(half: Vec3, mid: f32, pads: bool) -> Collider {
    let mut shapes = vec![(
        Vec3::Y * mid,
        Quat::IDENTITY,
        ColliderShape::Cuboid { half_extents: half },
    )];
    if pads {
        for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            shapes.push((
                Vec3::new(sx * (half.x + 0.4), 0.05, sz * (half.z + 0.4)),
                Quat::IDENTITY,
                ColliderShape::Cylinder {
                    radius: 0.3,
                    half_height: 0.05,
                },
            ));
        }
    }
    Collider {
        shape: ColliderShape::Compound(shapes),
        ..Collider::default()
    }
}

fn speed(app: &App, e: Entity) -> f32 {
    app.world.get::<Velocity>(e).unwrap().linear.length()
}

fn split_on_the_ground(sink: f32, field: bool, at: DVec3) -> (f32, f32) {
    split(sink, field, at, 2.35)
}

/// `top_y`: the kept piece's box middle (2.35 sits on the dropped box; lower, inside it).
fn split(sink: f32, field: bool, at: DVec3, top_y: f32) -> (f32, f32) {
    let mut app = app();
    ground(&mut app, field, at);
    // The whole lander: pads on the ground, a descent box to 1.6 m, an ascent box over it.
    let half = Vec3::new(1.2, 0.75, 1.2);
    let whole = {
        let mut c = legged(half, 0.85, true);
        if let ColliderShape::Compound(s) = &mut c.shape {
            s.push((
                Vec3::Y * top_y,
                Quat::IDENTITY,
                ColliderShape::Cuboid {
                    half_extents: Vec3::new(1.0, 0.75, 1.0),
                },
            ));
        }
        c
    };
    let lander = app
        .world
        .spawn((
            Transform::from_translation(at + DVec3::new(0.0, -f64::from(sink), 0.0)),
            RigidBody::dynamic().with_mass_properties(
                15_000.0,
                Vec3::Y * 1.2,
                Vec3::splat(40_000.0),
            ),
            whole,
            Velocity::default(),
        ))
        .id();
    for _ in 0..90 {
        app.update();
    }
    assert!(
        speed(&app, lander) < 0.05,
        "settled: {}",
        speed(&app, lander)
    );
    // The split: the kept piece is the ascent box alone, in place; the dropped one the pads
    // and the descent box, spawned at the same pose, at rest.
    let pose = *app.world.get::<Transform>(lander).unwrap();
    {
        let mut e = app.world.entity_mut(lander);
        *e.get_mut::<Collider>().unwrap() = Collider {
            shape: ColliderShape::Compound(vec![(
                Vec3::Y * top_y,
                Quat::IDENTITY,
                ColliderShape::Cuboid {
                    half_extents: Vec3::new(1.0, 0.75, 1.0),
                },
            )]),
            ..Collider::default()
        };
        *e.get_mut::<RigidBody>().unwrap() = RigidBody::dynamic().with_mass_properties(
            4_700.0,
            Vec3::Y * top_y,
            Vec3::splat(5_000.0),
        );
    }
    let dropped = app
        .world
        .spawn((
            pose,
            RigidBody::dynamic().with_mass_properties(
                10_300.0,
                Vec3::Y * 0.8,
                Vec3::splat(30_000.0),
            ),
            legged(half, 0.85, true),
            Velocity::default(),
        ))
        .id();
    let mut worst = (0.0f32, 0.0f32);
    for _ in 0..30 {
        app.update();
        worst.0 = worst.0.max(speed(&app, lander));
        worst.1 = worst.1.max(speed(&app, dropped));
    }
    worst
}

#[test]
fn a_body_split_where_it_rests_is_not_flung() {
    let (kept, dropped) = split_on_the_ground(0.0, false, DVec3::ZERO);
    assert!(
        kept < 1.0 && dropped < 1.0,
        "kept {kept} m/s, dropped {dropped} m/s"
    );
}

/// The pads a little into the ground when it splits (resting contact sinks a few mm).
#[test]
fn a_body_split_with_its_feet_a_little_in_the_ground_is_not_flung() {
    let (kept, dropped) = split_on_the_ground(0.02, false, DVec3::ZERO);
    assert!(
        kept < 1.0 && dropped < 1.0,
        "kept {kept} m/s, dropped {dropped} m/s"
    );
}

/// On terrain (a heightfield), far from the world's origin.
#[test]
fn a_body_split_on_terrain_far_out_is_not_flung() {
    for at in [DVec3::ZERO, DVec3::new(2.0e5, 30.0, -1.5e5)] {
        let (kept, dropped) = split_on_the_ground(0.01, true, at);
        assert!(
            kept < 1.0 && dropped < 1.0,
            "at {at}: kept {kept} m/s, dropped {dropped} m/s"
        );
    }
}

/// The kept piece's collider reaching deep into the dropped one's (they were one body, its
/// boxes overlapped): split, the two must ease apart, not fire out.
#[test]
fn pieces_split_out_of_one_overlapping_body_ease_apart() {
    for field in [false, true] {
        let (kept, dropped) = split(0.01, field, DVec3::ZERO, 1.9);
        assert!(
            kept < 3.0 && dropped < 3.0,
            "kept {kept} m/s, dropped {dropped} m/s"
        );
    }
}
