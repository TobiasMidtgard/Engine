//! Fright and watch: `afraid` glances back over each shoulder on the run, `cower` crouches
//! with the arms over the head, `lookout` shades the eyes and then stands hands on hips.

use engine_anim::AnimationPlugin;
use engine_anim::build::humanoid::{AFRAID, COWER, COWERING, LOOKING_OUT, LOOKOUT};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationParams, BodyRequest, SkeletonPose};
use engine_world::locomotion::MoveIntent;

const STEP: f64 = 1.0 / 60.0;

fn app() -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: STEP });
    app.add_plugins((WorldPlugin, AnimationPlugin));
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

fn rotation(app: &App, e: Entity, name: &str) -> Quat {
    let p = app.world.get::<SkeletonPose>(e).expect("a pose");
    p.bones[p.index_of(name).expect(name)].rotation
}

fn fear(app: &App, e: Entity) -> f32 {
    app.world
        .get::<engine_anim::animator::Animator>(e)
        .unwrap()
        .curve("fear")
}

#[test]
fn running_scared_looks_back_over_both_shoulders() {
    let mut app = app();
    let p = person(&mut app, 41);
    set(&mut app, p, AFRAID, 1.0);
    set(&mut app, p, "speed", 4.0);
    // Where the head looks, against the hips, through a round of glances.
    let (mut left, mut right) = (0.0f32, 0.0f32);
    for _ in 0..(3.4 / STEP) as usize {
        app.world.get_mut::<Transform>(p).unwrap().translation.z -= 4.0 * STEP;
        app.update();
        let look = |b: &str| {
            let f = rotation(&app, p, b) * Vec3::NEG_Z;
            f.x.atan2(-f.z).to_degrees()
        };
        // + right, − left (−Z ahead, +X right).
        let turn = look("head") - look("hips");
        left = left.min(turn);
        right = right.max(turn);
    }
    assert!(left < -50.0 && right > 50.0, "glances back: {left} {right}");
    assert!(fear(&app, p) > 0.5, "eyes wide");
    set(&mut app, p, AFRAID, 0.0);
    run(&mut app, 0.5);
    assert!(fear(&app, p) < 0.1);
}

#[test]
fn cowering_with_the_arms_over_the_head() {
    let mut app = app();
    let p = person(&mut app, 42);
    run(&mut app, 0.5);
    let standing = bone(&app, p, "head").y;
    set(&mut app, p, COWER, 1.0);
    run(&mut app, 1.2);
    assert_eq!(state(&app, p), COWERING);
    let head = bone(&app, p, "head");
    assert!(
        head.y < standing - 0.5,
        "down low: {} from {standing}",
        head.y
    );
    for hand in ["hand_l", "hand_r"] {
        let h = bone(&app, p, hand);
        assert!(
            h.y > head.y - 0.1 && h.distance(head) < 0.35,
            "{hand} over the head: {h} {head}"
        );
    }
    assert!(fear(&app, p) > 0.5);
    set(&mut app, p, COWER, 0.0);
    run(&mut app, 1.5);
    assert_eq!(state(&app, p), "move");
    assert!(
        (bone(&app, p, "head").y - standing).abs() < 0.08,
        "up again"
    );
}

#[test]
fn the_lookout_shades_the_eyes_then_stands_hands_on_hips() {
    let mut app = app();
    let p = person(&mut app, 43);
    run(&mut app, 0.5);
    set(&mut app, p, LOOKOUT, 1.0);
    run(&mut app, 3.0);
    assert_eq!(state(&app, p), LOOKING_OUT);
    let (hand, head) = (bone(&app, p, "hand_r"), bone(&app, p, "head"));
    assert!(
        hand.y > head.y + 0.1 && hand.distance(head) < 0.32,
        "shading the eyes: {hand} {head}"
    );
    run(&mut app, 5.5);
    let (l, r) = (bone(&app, p, "hand_l"), bone(&app, p, "hand_r"));
    let hips = bone(&app, p, "hips");
    assert!(
        (l.y - hips.y).abs() < 0.2 && (r.y - hips.y).abs() < 0.2,
        "hands on the hips: {l} {r} {hips}"
    );
    set(&mut app, p, LOOKOUT, 0.0);
    run(&mut app, 1.0);
    assert_eq!(state(&app, p), "move");
}
