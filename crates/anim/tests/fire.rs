//! People in a fire: `smoke` holds a forearm across the face as they run out, `cough` bends
//! them over a fist with a `cough` event at each, `aghast` watches with the hands to the head,
//! and `draw_water` hauls a well rope hand over hand.

use engine_anim::AnimationPlugin;
use engine_anim::build::humanoid::{
    AGHAST, AGHAST_WATCHING, COUGH, COUGHING, DRAW_WATER, DRAWING_WATER, SMOKE,
};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;
use engine_world::animation::{
    AnimationEvent, AnimationParams, AnimationTrigger, BodyRequest, SkeletonPose,
};
use engine_world::locomotion::MoveIntent;

const STEP: f64 = 1.0 / 60.0;

#[derive(Resource, Default)]
struct Heard(Vec<(Entity, String)>);

fn listen(mut heard: ResMut<Heard>, mut events: MessageReader<AnimationEvent>) {
    for e in events.read() {
        heard.0.push((e.entity, e.name.clone()));
    }
}

fn app() -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: STEP });
    app.add_plugins((WorldPlugin, AnimationPlugin));
    app.world.init_resource::<Heard>();
    app.add_systems(Last, listen);
    app
}

fn person(app: &mut App, seed: u64) -> Entity {
    let t = Transform::default();
    app.world
        .spawn((
            t,
            GlobalTransform::from(t),
            BodyRequest::new("human").with_seed(seed),
            AnimationParams::default(),
            MoveIntent::default(),
        ))
        .id()
}

fn run(app: &mut App, secs: f64) {
    for _ in 0..(secs / STEP).round() as usize {
        app.update();
    }
}

fn set(app: &mut App, e: Entity, param: &str, value: f32) {
    app.world
        .get_mut::<AnimationParams>(e)
        .unwrap()
        .set(param, value);
}

fn bone(app: &App, e: Entity, name: &str) -> Vec3 {
    let p = app.world.get::<SkeletonPose>(e).expect("a pose");
    p.bones[p.index_of(name).expect(name)].translation
}

fn state(app: &App, e: Entity) -> String {
    let a = app.world.get::<engine_anim::animator::Animator>(e).unwrap();
    a.graph()
        .map(|g| g.active_states())
        .unwrap_or_default()
        .first()
        .cloned()
        .unwrap_or_default()
}

fn count(app: &App, e: Entity, name: &str) -> usize {
    app.world
        .resource::<Heard>()
        .0
        .iter()
        .filter(|(who, n)| *who == e && n == name)
        .count()
}

#[test]
fn out_through_the_smoke_with_an_arm_over_the_face_coughing() {
    let mut app = app();
    let p = person(&mut app, 31);
    set(&mut app, p, SMOKE, 1.0);
    // Running out: the arm stays across the face.
    for _ in 0..90 {
        app.world.get_mut::<Transform>(p).unwrap().translation.z -= 4.0 * STEP;
        app.update();
    }
    let (hand, head) = (bone(&app, p, "hand_l"), bone(&app, p, "head"));
    assert!(hand.distance(head) < 0.3, "over the face: {hand} {head}");
    app.world.write_message(AnimationTrigger {
        entity: p,
        name: COUGH.into(),
    });
    run(&mut app, 0.5);
    assert_eq!(state(&app, p), COUGHING);
    run(&mut app, 1.6);
    assert_eq!(count(&app, p, "cough"), 3);
    assert_eq!(state(&app, p), "move");
}

#[test]
fn watching_it_burn_and_hauling_water() {
    let mut app = app();
    let watcher = person(&mut app, 32);
    let drawer = person(&mut app, 33);
    app.world
        .get_mut::<Transform>(drawer)
        .unwrap()
        .translation
        .x = 2.0;
    run(&mut app, 0.5);
    set(&mut app, watcher, AGHAST, 1.0);
    set(&mut app, drawer, DRAW_WATER, 1.0);
    run(&mut app, 2.5);
    assert_eq!(state(&app, watcher), AGHAST_WATCHING);
    assert_eq!(state(&app, drawer), DRAWING_WATER);
    let head = bone(&app, watcher, "head");
    assert!(
        bone(&app, watcher, "hand_l").y > head.y - 0.05,
        "hands to the head"
    );
    let a = app
        .world
        .get::<engine_anim::animator::Animator>(watcher)
        .unwrap();
    assert!(a.curve("fear") > 0.5, "eyes wide");
    let mut highs = (f32::MAX, f32::MIN);
    for _ in 0..80 {
        app.update();
        let y = bone(&app, drawer, "hand_r").y;
        highs = (highs.0.min(y), highs.1.max(y));
    }
    assert!(highs.1 - highs.0 > 0.3, "hauling: {highs:?}");
    set(&mut app, watcher, AGHAST, 0.0);
    set(&mut app, drawer, DRAW_WATER, 0.0);
    run(&mut app, 1.0);
    assert_eq!(state(&app, watcher), "move");
    assert_eq!(state(&app, drawer), "move");
}
