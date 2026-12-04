//! First person with a body, and casting with the hands: a camera at a character's eyes
//! that keeps the game's rotation, settles the head's bob, hides the head and pitches the
//! spine with the look; the magic module's cast triggers throw a hand, heave both, or hold
//! them out; and while the body walks and casts, its hands keep still in the view.

use engine_anim::AnimationPlugin;
use engine_anim::build::humanoid::{CAST_ONE_HAND, CAST_TWO_HAND, CHANNELING, CHANNELING_PARAM};
use engine_anim::first_person::{FirstPerson, FirstPersonView, NEAR};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationParams, AnimationTrigger, BodyRequest, SkeletonPose};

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

fn person(app: &mut App) -> Entity {
    let t = Transform::default();
    app.world
        .spawn((
            t,
            GlobalTransform::from(t),
            BodyRequest::new("human").with_seed(7),
            AnimationParams::default(),
        ))
        .id()
}

/// A camera looking `pitch` radians down along −Z.
fn camera(app: &mut App, pitch: f32) -> Entity {
    let t = Transform::from_translation(DVec3::new(0.0, 1.6, 3.0))
        .with_rotation(Quat::from_rotation_x(-pitch));
    app.world
        .spawn((
            t,
            GlobalTransform::from(t),
            engine_render::Camera::perspective(70.0),
        ))
        .id()
}

/// Walk `body` along −Z at `speed` for `secs`, calling `each` after every step.
fn walk(app: &mut App, body: Entity, speed: f64, secs: f64, mut each: impl FnMut(&App)) {
    for _ in 0..(secs / STEP).round() as usize {
        let mut t = app.world.get_mut::<Transform>(body).unwrap();
        t.translation.z -= speed * STEP;
        app.update();
        each(app);
    }
}

fn bone_world(app: &App, e: Entity, name: &str) -> Vec3 {
    let p = app.world.get::<SkeletonPose>(e).expect("a pose");
    let g = app.world.get::<GlobalTransform>(e).unwrap();
    p.bone_world(g, p.index_of(name).unwrap())
        .unwrap()
        .0
        .as_vec3()
}

fn span(v: &[f32]) -> f32 {
    v.iter().copied().fold(f32::MIN, f32::max) - v.iter().copied().fold(f32::MAX, f32::min)
}

#[test]
fn the_camera_sits_at_the_eyes_and_the_body_follows_the_look() {
    let mut app = app();
    let body = person(&mut app);
    let cam = camera(&mut app, 0.5);
    for _ in 0..30 {
        app.update();
    }
    let chest_before = {
        let p = app.world.get::<SkeletonPose>(body).unwrap();
        p.bones[p.index_of("chest").unwrap()].rotation * Vec3::NEG_Z
    };
    let near_before = 0.1;
    if let engine_render::Projection::Perspective { near, .. } = &mut app
        .world
        .get_mut::<engine_render::Camera>(cam)
        .unwrap()
        .projection
    {
        *near = near_before;
    }
    app.world.entity_mut(cam).insert(FirstPersonView::new(body));
    for _ in 0..60 {
        app.update();
    }
    let t = *app.world.get::<Transform>(cam).unwrap();
    let head = bone_world(&app, body, "head");
    let eye = t.translation.as_vec3();
    eprintln!("eye {eye}, head {head}");
    assert!((1.5..1.85).contains(&eye.y), "at eye height: {eye}");
    assert!(eye.distance(head) < 0.2, "at the head: {eye} vs {head}");
    // The rotation is the game's.
    assert!((t.rotation * Vec3::NEG_Z).dot(Quat::from_rotation_x(-0.5) * Vec3::NEG_Z) > 0.9999);
    let cam_c = app.world.get::<engine_render::Camera>(cam).unwrap();
    assert!(
        matches!(cam_c.projection, engine_render::Projection::Perspective { near, .. } if near == NEAR),
        "the near plane comes in"
    );
    let p = app.world.get::<SkeletonPose>(body).unwrap();
    let h = p.index_of("head").unwrap();
    assert!(
        p.bones[h].scale.x < 0.01,
        "no head to see: {}",
        p.bones[h].scale
    );
    let chest = p.bones[p.index_of("chest").unwrap()].rotation * Vec3::NEG_Z;
    eprintln!("chest forward {chest_before} → {chest}");
    assert!(
        chest.y < chest_before.y - 0.1,
        "the chest bows with the look down"
    );
    // Back to third person: the head comes back.
    app.world.get_mut::<FirstPersonView>(cam).unwrap().on = false;
    for _ in 0..5 {
        app.update();
    }
    let p = app.world.get::<SkeletonPose>(body).unwrap();
    assert!(p.bones[h].scale.x > 0.9, "the head is back");
    assert!(!app.world.get::<FirstPerson>(body).unwrap().on);
    let cam_c = app.world.get::<engine_render::Camera>(cam).unwrap();
    assert!(
        matches!(cam_c.projection, engine_render::Projection::Perspective { near, .. } if near == near_before),
        "and goes back"
    );
}

#[test]
fn walking_the_view_does_not_bob_and_casting_hands_stay_still_in_it() {
    let mut app = app();
    let body = person(&mut app);
    let cam = camera(&mut app, 0.15);
    for _ in 0..30 {
        app.update();
    }
    app.world.entity_mut(cam).insert(FirstPersonView::new(body));
    walk(&mut app, body, 1.4, 1.5, |_| {});
    // The view against the head while walking.
    let (mut eye_y, mut head_y) = (Vec::new(), Vec::new());
    walk(&mut app, body, 1.4, 2.0, |app| {
        eye_y.push(app.world.get::<Transform>(cam).unwrap().translation.y as f32);
        head_y.push(bone_world(app, body, "head").y);
    });
    eprintln!("eye bobs {} m, head {} m", span(&eye_y), span(&head_y));
    assert!(
        span(&eye_y) < 0.6 * span(&head_y),
        "the view settles the bob"
    );
    // Holding a channel open while walking: the hands against the camera, and against the
    // head (as they would be with no steadying).
    app.world
        .get_mut::<AnimationParams>(body)
        .unwrap()
        .set(CHANNELING_PARAM, 1.0);
    walk(&mut app, body, 1.4, 1.0, |_| {});
    let states = {
        let a = app
            .world
            .get::<engine_anim::animator::Animator>(body)
            .unwrap();
        a.graph().map(|g| g.active_states()).unwrap_or_default()
    };
    assert!(
        states.iter().any(|s| s == CHANNELING),
        "channeling: {states:?}"
    );
    let (mut to_cam, mut to_head) = (Vec::new(), Vec::new());
    walk(&mut app, body, 1.4, 2.0, |app| {
        let hand = bone_world(app, body, "hand_r");
        let cam_at = app
            .world
            .get::<Transform>(cam)
            .unwrap()
            .translation
            .as_vec3();
        to_cam.push(hand.y - cam_at.y);
        to_head.push(hand.y - bone_world(app, body, "head").y);
    });
    eprintln!(
        "hand against the view moves {} m, against the head {} m",
        span(&to_cam),
        span(&to_head)
    );
    assert!(
        span(&to_cam) < 0.02,
        "steady in the view: {}",
        span(&to_cam)
    );
    let hand = bone_world(&app, body, "hand_r");
    let cam_at = app
        .world
        .get::<Transform>(cam)
        .unwrap()
        .translation
        .as_vec3();
    let rel = app.world.get::<Transform>(cam).unwrap().rotation.inverse() * (hand - cam_at);
    eprintln!("hand in view space {rel}");
    assert!(
        rel.z < -0.25 && rel.y.abs() < rel.z.abs(),
        "in front, in view: {rel}"
    );
}

#[test]
fn cast_triggers_throw_heave_and_hold_with_the_hands() {
    let mut app = app();
    let body = person(&mut app);
    for _ in 0..30 {
        app.update();
    }
    let rest = bone_world(&app, body, "hand_r");
    for (name, rises) in [(CAST_ONE_HAND, 0.25), (CAST_TWO_HAND, 0.25)] {
        app.world.write_message(AnimationTrigger {
            entity: body,
            name: name.into(),
        });
        let (mut ahead, mut up) = (0.0f32, 0.0f32);
        let mut seen = false;
        for _ in 0..120 {
            app.update();
            let h = bone_world(&app, body, "hand_r");
            ahead = ahead.max(rest.z - h.z);
            up = up.max(h.y - rest.y);
            let a = app
                .world
                .get::<engine_anim::animator::Animator>(body)
                .unwrap();
            seen |= a
                .graph()
                .is_some_and(|g| g.active_states().iter().any(|s| s == name));
        }
        eprintln!("{name}: hand out {ahead} m, up {up} m");
        assert!(seen, "{name} plays");
        assert!(
            ahead > 0.35 && up > rises,
            "{name} throws the hand out: {ahead}, {up}"
        );
        let a = app
            .world
            .get::<engine_anim::animator::Animator>(body)
            .unwrap();
        assert_eq!(a.graph().unwrap().active_states()[0], "move", "and is done");
    }
}
