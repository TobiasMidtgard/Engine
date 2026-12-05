//! Scenes pose people by name: `anim.pose` (Yarn's `<<pose "Kit Fenn" slumped>>`).

use engine_anim::AnimationPlugin;
use engine_anim::build::humanoid::{PRAY, PRAYING, SLUMPED, SLUMPED_SITTING};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationParams, BodyRequest};
use engine_world::locomotion::MoveIntent;
use serde_json::json;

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

#[test]
fn a_scene_poses_kit_by_name() {
    let mut app = app();
    let t = Transform::default();
    let kit = app
        .world
        .spawn((
            Name::new("Kit Fenn"),
            t,
            GlobalTransform::from(t),
            BodyRequest::new("human").with_seed(52),
            AnimationParams::default(),
            MoveIntent::default(),
        ))
        .id();
    run(&mut app, 0.5);
    let r = call_api(
        &mut app.world,
        "anim.pose",
        json!({ "who": "Kit Fenn", "pose": "slumped" }),
    )
    .expect("posed");
    assert_eq!(r["param"], SLUMPED);
    run(&mut app, 4.0);
    assert_eq!(state(&app, kit), SLUMPED_SITTING, "sat down slumped");
    // Another pose drops the first; `now` skips kneeling down.
    call_api(
        &mut app.world,
        "anim.pose",
        json!({ "who": kit.to_bits(), "pose": "kneel", "now": true }),
    )
    .expect("posed");
    run(&mut app, 0.1);
    let p = app.world.get::<AnimationParams>(kit).unwrap();
    assert_eq!((p.get(SLUMPED), p.get(PRAY)), (0.0, 1.0));
    assert_eq!(state(&app, kit), PRAYING);
    call_api(
        &mut app.world,
        "anim.pose",
        json!({ "who": "Kit Fenn", "pose": "stand", "now": true }),
    )
    .expect("stood");
    run(&mut app, 0.1);
    assert_eq!(state(&app, kit), "move");
    let err = call_api(
        &mut app.world,
        "anim.pose",
        json!({ "who": "Kit Fenn", "pose": "cartwheel" }),
    )
    .unwrap_err();
    assert!(err.contains("slumped"), "names the poses: {err}");
}
