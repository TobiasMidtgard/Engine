//! A body made, time-skipped or teleported into a chore is already at it: settling puts the
//! graph straight into the state its parameters hold it in.

use engine_anim::AnimationPlugin;
use engine_anim::build::humanoid::{ASLEEP, HAMMER, HAMMERING, LIE_DOWN, SEATED, SIT, SLEEP};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationParams, AnimationTrigger, BodyRequest, SkeletonPose};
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

fn person(app: &mut App, seed: u64, params: &[(&str, f32)]) -> Entity {
    let t = Transform::default();
    let mut p = AnimationParams::default();
    for &(name, value) in params {
        p.set(name, value);
    }
    app.world
        .spawn((
            t,
            GlobalTransform::from(t),
            BodyRequest::new("human").with_seed(seed),
            p,
            MoveIntent::default(),
        ))
        .id()
}

fn run(app: &mut App, secs: f64) {
    for _ in 0..(secs / STEP).round() as usize {
        app.update();
    }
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

fn hips(app: &App, e: Entity) -> Vec3 {
    let p = app.world.get::<SkeletonPose>(e).expect("a pose");
    p.bones[p.index_of("hips").expect("hips")].translation
}

#[test]
fn a_body_made_mid_chore_starts_in_it() {
    let mut app = app();
    let sleeper = person(&mut app, 31, &[(SLEEP, 1.0)]);
    let sitter = person(&mut app, 32, &[(SIT, 1.0)]);
    let smith = person(&mut app, 33, &[(HAMMER, 1.0)]);
    // One who goes to bed the ordinary way, to compare with.
    let other = person(&mut app, 34, &[]);
    run(&mut app, 0.2);
    assert_eq!(state(&app, sleeper), ASLEEP, "asleep, not lying down");
    assert_eq!(state(&app, sitter), SEATED);
    assert_eq!(state(&app, smith), HAMMERING);
    assert!(
        hips(&app, sleeper).y < 0.8,
        "lying on the mattress: {}",
        hips(&app, sleeper)
    );
    app.world
        .get_mut::<AnimationParams>(other)
        .unwrap()
        .set(SLEEP, 1.0);
    run(&mut app, 0.2);
    assert_eq!(
        state(&app, other),
        LIE_DOWN,
        "set later, it lies down as before"
    );
    run(&mut app, 8.0);
    assert_eq!(state(&app, other), ASLEEP);
    let (a, b) = (hips(&app, sleeper), hips(&app, other));
    assert!(
        (a - b).length() < 0.12,
        "settled where lying down ends: {a} against {b}"
    );
}

#[test]
fn the_settle_trigger_skips_to_the_chore() {
    let mut app = app();
    let p = person(&mut app, 35, &[]);
    run(&mut app, 1.0);
    // A time skip: the schedule puts them to bed and asks the body to catch up.
    app.world
        .get_mut::<AnimationParams>(p)
        .unwrap()
        .set(SLEEP, 1.0);
    app.world.write_message(AnimationTrigger {
        entity: p,
        name: engine_anim::SETTLE.into(),
    });
    run(&mut app, 0.1);
    assert_eq!(state(&app, p), ASLEEP);
    // And up again at once in the morning.
    app.world
        .get_mut::<AnimationParams>(p)
        .unwrap()
        .set(SLEEP, 0.0);
    app.world.write_message(AnimationTrigger {
        entity: p,
        name: engine_anim::SETTLE.into(),
    });
    run(&mut app, 0.1);
    assert_eq!(state(&app, p), "move");
}
