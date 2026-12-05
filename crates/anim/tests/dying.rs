//! Kit Fenn's death: `clutch` walks hunched with the right hand pressed to the left side,
//! `dying` sits the person down slumped, the breaths run out to a `last_breath`, and they stay
//! dead with the head hanging and the hand fallen from the wound; dropping `dying` before
//! then keeps them alive.

use engine_anim::AnimationPlugin;
use engine_anim::build::humanoid::{
    CLUTCH, DEAD_SLUMPED, DYING, DYING_SECS, DYING_SLUMPED, LAST_BREATH, SLUMPED_SITTING,
};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationEvent, AnimationParams, BodyRequest, SkeletonPose};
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

fn heard(app: &App, e: Entity, name: &str) -> bool {
    app.world
        .resource::<Heard>()
        .0
        .iter()
        .any(|(who, n)| *who == e && n == name)
}

#[test]
fn kit_walks_in_holding_his_side() {
    let mut app = app();
    let kit = person(&mut app, 21);
    let free = person(&mut app, 21);
    app.world.get_mut::<Transform>(free).unwrap().translation.x = 3.0;
    set(&mut app, kit, CLUTCH, 1.0);
    run(&mut app, 1.0);
    let (hand, hips) = (bone(&app, kit, "hand_r"), bone(&app, kit, "hips"));
    // The right hand on the left side of the belly, under the ribs.
    assert!(hand.x < hips.x + 0.02, "across to the left: {hand} {hips}");
    assert!(
        hand.y > hips.y + 0.05 && hand.y < hips.y + 0.35,
        "at the ribs: {hand}"
    );
    // Hunched over it.
    let lean = |app: &App, e| {
        let (h, c) = (bone(app, e, "head"), bone(app, e, "hips"));
        c.z - h.z
    };
    assert!(lean(&app, kit) > lean(&app, free) + 0.03, "hunched");
}

#[test]
fn kit_sits_down_breathes_his_last_and_stays_dead() {
    let mut app = app();
    let kit = person(&mut app, 22);
    run(&mut app, 0.8);
    let standing = bone(&app, kit, "hips");
    set(&mut app, kit, DYING, 1.0);
    run(&mut app, 2.4);
    assert_eq!(state(&app, kit), DYING_SLUMPED);
    assert!(bone(&app, kit, "hips").y < standing.y - 0.5, "sat down");
    let hand_on_wound = bone(&app, kit, "hand_r");
    run(&mut app, LAST_BREATH as f64 + 0.1);
    assert!(heard(&app, kit, "last_breath"));
    run(&mut app, (DYING_SECS - LAST_BREATH) as f64 + 0.5);
    assert_eq!(state(&app, kit), DEAD_SLUMPED);
    let a = app
        .world
        .get::<engine_anim::animator::Animator>(kit)
        .unwrap();
    assert!(a.curve("slack") > 0.9, "gone slack");
    let hand = bone(&app, kit, "hand_r");
    assert!(hand.y < hand_on_wound.y - 0.15, "the hand fallen: {hand}");
    let p = app.world.get::<SkeletonPose>(kit).unwrap();
    let face = p.bones[p.index_of("head").unwrap()].rotation * Vec3::NEG_Z;
    assert!(
        face.y < -0.5,
        "the head hanging, the face to the ground: {face}"
    );
    // Dead is dead: it stays, whatever the parameter does.
    set(&mut app, kit, DYING, 0.0);
    run(&mut app, 2.0);
    assert_eq!(state(&app, kit), DEAD_SLUMPED);
}

#[test]
fn saved_before_the_last_breath_he_stays_slumped() {
    let mut app = app();
    let kit = person(&mut app, 23);
    run(&mut app, 0.8);
    set(&mut app, kit, DYING, 1.0);
    set(&mut app, kit, "slumped", 1.0);
    run(&mut app, 4.0);
    assert_eq!(state(&app, kit), DYING_SLUMPED);
    set(&mut app, kit, DYING, 0.0);
    run(&mut app, 1.0);
    assert_eq!(state(&app, kit), SLUMPED_SITTING);
    assert!(!heard(&app, kit, "last_breath"));
}
