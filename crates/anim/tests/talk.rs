//! Talking: a person saying a line to another moves its mouth with the words (lips shut on
//! "m", open on "a"), turns its head to the one it speaks to, talks with its free hands
//! through a long phrase and lets them fall after; the one spoken to looks back. A
//! conversation camera frames the speaker over the listener's shoulder and cuts when the
//! other answers. (With or without fetched models: these use the generated body.)

use engine_anim::AnimationPlugin;
use engine_anim::build::humanoid::{TALK_GESTURE, TALK_GESTURE_KIND};
use engine_anim::talk::{ConversationCamera, Talker};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationParams, BodyRequest, SkeletonPose};
use engine_world::speech::{Speaking, SpokenLine};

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

/// A person at `x` (m) facing `yaw` (radians, 0 = −Z).
fn person(app: &mut App, at: DVec3, yaw: f32, seed: u64) -> Entity {
    let t = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw));
    app.world
        .spawn((
            t,
            GlobalTransform::from(t),
            BodyRequest::new("human").with_seed(seed),
            AnimationParams::default(),
        ))
        .id()
}

fn run(app: &mut App, secs: f64) {
    for _ in 0..(secs / STEP).round() as usize {
        app.update();
    }
}

/// `who` says `text` to `to`, as a conversation runner does.
fn say(app: &mut App, who: Entity, text: &str, to: Entity) {
    app.world.write_message(SpokenLine {
        to: Some(to),
        ..SpokenLine::new(who, "", text)
    });
}

/// The head's forward direction (world, flat).
fn facing(app: &App, e: Entity) -> Vec3 {
    let p = app.world.get::<SkeletonPose>(e).expect("a pose");
    let h = p.index_of("head").unwrap();
    let r = app.world.get::<GlobalTransform>(e).unwrap().rotation() * p.bones[h].rotation;
    (r * Vec3::NEG_Z).with_y(0.0).normalize()
}

#[test]
fn a_speaker_mouths_the_words_looks_at_its_listener_and_talks_with_its_hands() {
    let mut app = app();
    // Face to face, 1.4 m apart, the speaker turned 40° off its listener.
    let speaker = person(&mut app, DVec3::ZERO, 0.7, 3);
    let listener = person(
        &mut app,
        DVec3::new(0.0, 0.0, -1.4),
        std::f32::consts::PI,
        4,
    );
    run(&mut app, 1.0);
    let before = facing(&app, speaker);
    let line = "Mind the bridge, my friend, the planks are rotten and the water is deep. \
                Go round by the mill and you will be home before the bells.";
    say(&mut app, speaker, line, listener);
    let mut jaw = Vec::new();
    let mut press = 0.0f32;
    let mut gesture = 0.0f32;
    // (The engine puts `Speaking` on at the end of the frame, the talker comes the next.)
    run(&mut app, 2.0 * STEP);
    for _ in 0..360 {
        app.update();
        let t = app.world.get::<Talker>(speaker).expect("a talker");
        jaw.push(t.face.mouth.jaw);
        press = press.max(t.face.mouth.press);
        let p = app.world.get::<AnimationParams>(speaker).unwrap();
        gesture = gesture.max(p.get(TALK_GESTURE));
    }
    let open = jaw.iter().copied().fold(0.0, f32::max);
    let shut = jaw.iter().filter(|j| **j < 0.05).count();
    eprintln!("jaw up to {open}, {shut} frames shut, press up to {press}, gesture {gesture}");
    assert!(open > 0.4, "the jaw opens on the vowels: {open}");
    assert!(shut > 5 && press > 0.7, "and the lips close on m, b, p");
    assert!(gesture > 0.9, "talks with its hands: {gesture}");
    let to = (Vec3::new(0.0, 0.0, -1.4)).normalize();
    let after = facing(&app, speaker);
    eprintln!("head from {before} to {after}");
    assert!(
        after.dot(to) > before.dot(to) + 0.15,
        "turns its head to the listener: {before} → {after}"
    );
    let heard = app
        .world
        .get::<Talker>(listener)
        .expect("a listening talker");
    assert_eq!(heard.listening_to(), Some(speaker), "the listener listens");
    assert!(heard.face.look.is_some(), "and looks at the speaker");
    // The line ends (the engine takes `Speaking` off): hands down, mouth shut.
    while app.world.get::<Speaking>(speaker).is_some() {
        app.update();
    }
    run(&mut app, 1.5);
    let t = app.world.get::<Talker>(speaker).unwrap();
    let p = app.world.get::<AnimationParams>(speaker).unwrap();
    assert!(
        p.get(TALK_GESTURE) < 0.01,
        "hands down: {}",
        p.get(TALK_GESTURE)
    );
    assert!(t.face.mouth.jaw < 0.01, "mouth shut");
    let _ = p.get(TALK_GESTURE_KIND);
}

#[test]
fn a_conversation_camera_frames_the_speaker_over_the_listeners_shoulder() {
    let mut app = app();
    let a = person(&mut app, DVec3::ZERO, 0.0, 3);
    let b = person(
        &mut app,
        DVec3::new(0.0, 0.0, -1.5),
        std::f32::consts::PI,
        4,
    );
    let cam = app
        .world
        .spawn((
            Transform::default(),
            GlobalTransform::default(),
            engine_render::Camera::perspective(50.0),
            ConversationCamera::between(a, Some(b)),
        ))
        .id();
    run(&mut app, 1.0);
    say(&mut app, a, "Who sent you here?", b);
    run(&mut app, 0.5);
    let shot = |app: &App| *app.world.get::<Transform>(cam).unwrap();
    let s = shot(&app);
    let look = s.rotation * Vec3::NEG_Z;
    eprintln!("on a: camera at {} looking {look}", s.translation);
    // Behind b (beyond it from a), looking back toward a.
    assert!(
        s.translation.z < -1.5,
        "behind the listener: {}",
        s.translation
    );
    assert!(look.z > 0.8, "looking at the speaker: {look}");
    assert!(
        s.translation.y > 1.3 && s.translation.y < 1.9,
        "at head height"
    );
    // b answers: the shot cuts to b over a's shoulder, on the same side of the line.
    run(&mut app, 1.0);
    assert!(app.world.get::<Speaking>(a).is_none(), "a's line is over");
    say(&mut app, b, "Nobody. I came on my own.", a);
    run(&mut app, 0.3);
    let r = shot(&app);
    let look_b = r.rotation * Vec3::NEG_Z;
    eprintln!("on b: camera at {} looking {look_b}", r.translation);
    assert!(r.translation.z > 0.0, "behind a now: {}", r.translation);
    assert!(look_b.z < -0.8, "looking at b");
    assert!(
        s.translation.x.signum() == r.translation.x.signum() && s.translation.x.abs() > 0.1,
        "the same side of the line: {} then {}",
        s.translation.x,
        r.translation.x
    );
}
