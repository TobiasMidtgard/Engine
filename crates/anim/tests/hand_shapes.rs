//! Hands take the shape of what people do: flat over the brow keeping watch, open and up in
//! surrender, open palms and a pointing finger as people talk.

use engine_anim::AnimationPlugin;
use engine_anim::build::humanoid::{LOOKOUT, SURRENDER, TALK_GESTURE, TALK_GESTURE_KIND};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationParams, BodyRequest};
use engine_world::character::{HandControls, HandShape};
use engine_world::locomotion::MoveIntent;

const STEP: f64 = 1.0 / 60.0;

fn shapes(params: &[(&str, f32)], secs: f64) -> [(HandShape, f32); 2] {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: STEP });
    app.add_plugins((WorldPlugin, AnimationPlugin));
    let t = Transform::default();
    let e = app
        .world
        .spawn((
            t,
            GlobalTransform::from(t),
            BodyRequest::new("human").with_seed(7),
            AnimationParams::default(),
            MoveIntent::default(),
        ))
        .id();
    for _ in 0..30 {
        app.update();
    }
    let mut p = app.world.get_mut::<AnimationParams>(e).unwrap();
    for &(name, v) in params {
        p.set(name, v);
    }
    for _ in 0..(secs / STEP).round() as usize {
        app.update();
    }
    let h = app.world.get::<HandControls>(e).expect("hand controls");
    h.hands.map(|p| (p.shape, p.weight))
}

#[test]
fn hands_are_shaped_by_what_people_do() {
    let [l, r] = shapes(&[], 1.0);
    assert_eq!(
        (l.0, r.0),
        (HandShape::Relaxed, HandShape::Relaxed),
        "at rest"
    );
    let [l, r] = shapes(&[(LOOKOUT, 1.0)], 3.0);
    assert_eq!(r.0, HandShape::Open, "the shading hand is flat");
    assert!(r.1 > 0.9);
    assert_ne!(l.0, HandShape::Open, "the other is on the hip");
    let [l, r] = shapes(&[(SURRENDER, 1.0)], 5.0);
    assert_eq!(
        (l.0, r.0),
        (HandShape::Open, HandShape::Open),
        "hands up, open"
    );
    let talk = |kind: f32| shapes(&[(TALK_GESTURE_KIND, kind), (TALK_GESTURE, 1.0)], 1.0);
    let [l, r] = talk(0.0);
    assert_eq!((l.0, r.0), (HandShape::Open, HandShape::Open), "open palms");
    let [l, r] = talk(5.0);
    assert_eq!(
        (l.0, r.0),
        (HandShape::Relaxed, HandShape::Point),
        "pointing"
    );
}
