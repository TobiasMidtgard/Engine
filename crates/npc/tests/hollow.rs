//! Bodies inside a hollow mesh the world model can only see as its bounds (a barrow's turf
//! mound over its rooms): put there, they stay where they were put and are not thrown out
//! through the nearest face, nor carried on by that push as if it were their own speed.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::wildlife::{Animal, Species};
use engine_npc::*;
use engine_world::WorldPlugin;
use engine_world::locomotion::LocomotionState;
use engine_world::physics::{Collider, ColliderShape};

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
    app
}

/// A turf mound 45 by 20 m and 6 m high: its roof and four sides, open beneath (the rooms).
fn mound(app: &mut App) {
    let (x, y, z) = (22.5f32, 6.0f32, 10.0f32);
    let v = |a: f32, b: f32, c: f32| Vec3::new(a, b, c);
    let vertices: Vec<Vec3> = vec![
        v(-x, 0.0, -z),
        v(x, 0.0, -z),
        v(x, 0.0, z),
        v(-x, 0.0, z),
        v(-x, y, -z),
        v(x, y, -z),
        v(x, y, z),
        v(-x, y, z),
    ];
    let indices: Vec<[u32; 3]> = vec![
        [4, 6, 5],
        [4, 7, 6],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    app.world.spawn((
        Transform::default(),
        Collider {
            shape: ColliderShape::TriMesh {
                vertices: vertices.into(),
                indices: indices.into(),
            },
            ..Default::default()
        },
    ));
}

#[test]
fn raised_inside_a_barrow_mound_they_stay_in_the_hall() {
    let mut app = app();
    mound(&mut app);
    let at = [
        DVec3::new(2.2, 0.0, 5.0),
        DVec3::new(-6.0, 0.0, -3.0),
        DVec3::new(12.0, 0.0, 0.0),
    ];
    let wolves: Vec<Entity> = at
        .iter()
        .map(|&p| {
            app.world
                .spawn((Transform::from_translation(p), Animal::new(Species::Wolf)))
                .id()
        })
        .collect();
    let (mut fastest, mut jump) = (0.0f32, 0.0f64);
    let mut last: Vec<DVec3> = at.to_vec();
    for _ in 0..(6 * 60) {
        app.update();
        for (k, &w) in wolves.iter().enumerate() {
            let v = app.world.get::<LocomotionState>(w).unwrap().velocity;
            fastest = fastest.max(Vec3::new(v.x, 0.0, v.z).length());
            let now = app.world.get::<Transform>(w).unwrap().translation;
            jump = jump.max(DVec2::new(now.x - last[k].x, now.z - last[k].z).length());
            last[k] = now;
        }
    }
    for (&w, &p) in wolves.iter().zip(&at) {
        let now = app.world.get::<Transform>(w).unwrap().translation;
        assert!(
            now.x.abs() < 22.5 && now.z.abs() < 10.0,
            "still under the mound: raised at {p:?}, now {now:?}"
        );
    }
    assert!(jump < 0.5, "never thrown: {jump:.2} m in a step");
    assert!(fastest < 15.0, "never faster than legs: {fastest:.1} m/s");
}
