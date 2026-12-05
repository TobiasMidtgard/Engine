//! The RPG's people and places follow a `WorldShift`: a warning bear keeps to the mouth of its
//! den, a barking dog to its post, a bandit to her window, a warden's errand and the road
//! graph move with the world, and they carry on in the new frame as if nothing happened.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::camp::{Bandit, Post};
use engine_npc::den::{DenMood, Denned};
use engine_npc::errands::{Errand, Task};
use engine_npc::guard::{DogMood, GuardDog};
use engine_npc::roads::NavRoads;
use engine_npc::wildlife::{Animal, Species};
use engine_npc::*;
use engine_world::locomotion::{LocomotionMode, LocomotionState};
use engine_world::{WorldPlugin, WorldShift};

fn app() -> App {
    let mut app = App::new();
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

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

#[test]
fn the_den_the_dogs_post_the_bandits_window_an_errand_and_the_roads_move_with_the_world() {
    let mut app = app();
    let mouth = DVec3::new(0.0, 0.0, 3.0);
    let bear = app
        .world
        .spawn((
            Transform::default(),
            Animal::new(Species::Bear),
            Denned::new(DVec3::ZERO, mouth),
        ))
        .id();
    let post = DVec3::new(60.0, 0.0, 0.0);
    let dog = app
        .world
        .spawn((
            Transform::from_translation(post),
            Animal::new(Species::Dog),
            GuardDog::new(post, Faction::ENEMY),
        ))
        .id();
    // Someone standing between them: 13 m from the den, 22 m from the dog's post.
    app.world.spawn((
        Transform::from_translation(DVec3::new(38.0, 0.0, 0.0)),
        Faction::PLAYER,
        LocomotionState {
            mode: LocomotionMode::Walk,
            ..Default::default()
        },
    ));
    let window = DVec3::new(-40.0, 4.0, 10.0);
    let archer = app
        .world
        .spawn((
            Transform::from_translation(window),
            Npc::default(),
            Faction::ENEMY,
            NpcWeapon::bow(),
            Bandit::new(
                "test.mill",
                Post::Window {
                    at: window,
                    fall_back: DVec3::new(-50.0, 0.0, 20.0),
                },
            ),
        ))
        .id();
    let errand = app
        .world
        .spawn(Errand::new(Task::GoTo {
            at: DVec3::new(5.0, 0.0, 5.0),
            facing: Some(Vec3::X),
            action: String::new(),
        }))
        .id();
    app.world.resource_mut::<NavRoads>().add_road(&[
        DVec2::new(-100.0, 0.0),
        DVec2::new(0.0, 0.0),
        DVec2::new(100.0, 50.0),
    ]);
    // A person 13 m off the den's mouth wakes the bear and holds the dog's attention.
    let near = app
        .world
        .spawn((
            Transform::from_translation(DVec3::new(0.0, 0.0, 16.0)),
            Faction::PLAYER,
            LocomotionState::default(),
        ))
        .id();
    let mut warned = false;
    for _ in 0..(8 * 60) {
        app.update();
        warned |= app.world.get::<Denned>(bear).unwrap().mood == DenMood::Warning;
        if warned && app.world.get::<GuardDog>(dog).unwrap().mood == DogMood::Bark {
            break;
        }
    }
    assert!(warned, "the bear warns");
    assert_eq!(app.world.get::<GuardDog>(dog).unwrap().mood, DogMood::Bark);
    let roads_before = app.world.resource::<NavRoads>().clone();
    let bear_at = pos(&app, bear);
    // The world re-anchors 900 m off.
    let by = DVec3::new(-900.0, 0.0, 400.0);
    app.world.write_message(WorldShift::translate(by));
    app.update();
    let d = app.world.get::<Denned>(bear).unwrap();
    assert!(d.mouth.distance(mouth + by) < 1e-6 && d.bed.distance(by) < 1e-6);
    assert!(
        app.world
            .get::<GuardDog>(dog)
            .unwrap()
            .post
            .distance(post + by)
            < 1e-6
    );
    assert_eq!(
        app.world.get::<Bandit>(archer).unwrap().post,
        Post::Window {
            at: window + by,
            fall_back: DVec3::new(-50.0, 0.0, 20.0) + by
        }
    );
    let Task::GoTo { at, .. } = app.world.get::<Errand>(errand).unwrap().task.clone() else {
        panic!()
    };
    assert!(at.distance(DVec3::new(5.0, 0.0, 5.0) + by) < 1e-6);
    let roads = app.world.resource::<NavRoads>();
    assert!(roads.generation > roads_before.generation);
    for (a, b) in roads.points.iter().zip(&roads_before.points) {
        assert!(a.distance(*b + DVec2::new(by.x, by.z)) < 1e-6);
    }
    // They carry on: the bear keeps to its den, the dog to its post, nobody runs back to
    // where things were.
    for _ in 0..(6 * 60) {
        app.update();
    }
    assert!(
        flat(pos(&app, bear), bear_at + by) < 4.0,
        "the bear at its den: {:.1?}",
        pos(&app, bear)
    );
    assert!(
        flat(pos(&app, dog), post + by) < 26.0,
        "the dog by its post"
    );
    assert!(flat(pos(&app, near), DVec3::new(0.0, 0.0, 16.0) + by) < 1e-6);
}
