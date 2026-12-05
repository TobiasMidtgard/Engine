//! NPC acts on NPC AI's word: `surrender` up takes a person (sword drawn or not) down to kneel
//! with the hands up and back up when it drops, the `surrender` trigger throws the hands up
//! where they stand, `carry` holds the right arm down for a bucket, and the `throw`, `shout`
//! and `spring` triggers play with their events.

use engine_anim::AnimationPlugin;
use engine_anim::build::humanoid::{
    CARRY, SHOUT, SHOUTING, SPRING, SPRINGING, SURRENDER, SURRENDERED, THROW,
};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;
use engine_world::animation::{
    AnimationEvent, AnimationParams, AnimationTrigger, BodyRequest, SkeletonPose,
};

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

fn person(app: &mut App, seed: u64, params: &[(&str, f32)]) -> Entity {
    let t = Transform::default();
    let mut p = AnimationParams::default();
    for (k, v) in params {
        p.set(k, *v);
    }
    app.world
        .spawn((
            t,
            GlobalTransform::from(t),
            BodyRequest::new("human").with_seed(seed),
            p,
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

fn trigger(app: &mut App, e: Entity, name: &str) {
    app.world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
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
fn a_bandit_with_his_sword_up_gives_up_kneels_and_gets_up_again() {
    let mut app = app();
    let bandit = person(&mut app, 11, &[("sword_stance", 1.0)]);
    run(&mut app, 1.0);
    let standing = bone(&app, bandit, "hips");
    set(&mut app, bandit, SURRENDER, 1.0);
    run(&mut app, 3.8);
    assert_eq!(state(&app, bandit), SURRENDERED);
    assert!(heard(&app, bandit, "weapon_drop"), "the sword laid down");
    let (hips, head) = (bone(&app, bandit, "hips"), bone(&app, bandit, "head"));
    assert!(hips.y < standing.y - 0.3, "kneeling: {hips} vs {standing}");
    for hand in ["hand_l", "hand_r"] {
        assert!(bone(&app, bandit, hand).y > head.y, "{hand} up");
    }
    set(&mut app, bandit, SURRENDER, 0.0);
    run(&mut app, 3.0);
    let hips = bone(&app, bandit, "hips");
    assert!(hips.y > standing.y - 0.08, "up again: {hips}");
    assert_ne!(state(&app, bandit), SURRENDERED);
}

#[test]
fn hands_go_up_on_the_trigger_and_come_down_again() {
    let mut app = app();
    let p = person(&mut app, 12, &[]);
    run(&mut app, 0.8);
    trigger(&mut app, p, SURRENDER);
    run(&mut app, 0.9);
    let head = bone(&app, p, "head");
    assert!(bone(&app, p, "hand_r").y > head.y && bone(&app, p, "hand_l").y > head.y);
    run(&mut app, 2.5);
    assert!(bone(&app, p, "hand_r").y < head.y - 0.4, "down again");
}

#[test]
fn a_bucket_is_carried_on_a_straight_arm_and_thrown_with_both_hands() {
    let mut app = app();
    let carrier = person(&mut app, 13, &[(CARRY, 1.0)]);
    let free = person(&mut app, 13, &[]);
    run(&mut app, 1.0);
    // The arm straight and out from the thigh, the shoulder dragged down.
    let elbow = |app: &App, e| {
        let (u, l, h) = (
            bone(app, e, "upper_arm_r"),
            bone(app, e, "lower_arm_r"),
            bone(app, e, "hand_r"),
        );
        (l - u).normalize().dot((h - l).normalize())
    };
    assert!(elbow(&app, carrier) > elbow(&app, free), "straighter");
    assert!(
        elbow(&app, carrier) > 0.98,
        "straight: {}",
        elbow(&app, carrier)
    );
    assert!(
        bone(&app, carrier, "hand_r").x > bone(&app, free, "hand_r").x + 0.01,
        "clear of the thigh"
    );
    trigger(&mut app, carrier, THROW);
    run(&mut app, 0.65);
    assert!(heard(&app, carrier, "water_release"));
    let (r, l) = (bone(&app, carrier, "hand_r"), bone(&app, carrier, "hand_l"));
    assert!(r.y > 1.15 && r.z < -0.3, "out at the fire: {r}");
    assert!(l.distance(r) < 0.55, "both hands on it: {l} {r}");
}

#[test]
fn a_war_cry_then_a_spring() {
    let mut app = app();
    let p = person(&mut app, 14, &[("sword_stance", 1.0)]);
    run(&mut app, 1.0);
    trigger(&mut app, p, SHOUT);
    run(&mut app, 0.5);
    assert_eq!(state(&app, p), SHOUTING);
    assert!(heard(&app, p, "shout"));
    let a = app.world.get::<engine_anim::animator::Animator>(p).unwrap();
    assert!(a.curve("shout") > 0.9, "the mouth wide");
    trigger(&mut app, p, SPRING);
    run(&mut app, 0.7);
    assert_eq!(state(&app, p), SPRINGING);
    let feet = bone(&app, p, "foot_l").y.min(bone(&app, p, "foot_r").y);
    assert!(feet > 0.15, "in the air: {feet}");
    run(&mut app, 0.4);
    assert!(heard(&app, p, "spring_land"));
}
