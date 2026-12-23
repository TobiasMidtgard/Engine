//! At a door ([`crate::doors`] plays it and draws the key): knocking, unlocking it with a key
//! and pushing it open. Each is a trigger played over the body, standing squarely in front
//! of a shut door [`DOOR_AHEAD`] ahead, its hinge on the left ([`DOOR_HINGE`]), opening away.
//!
//! * `knock_door` ([`KNOCK_SECS`]): the right fist up to the door and three knocks (event
//!   `knock` at each of [`KNOCKS`]), the fist down, a lean in to listen.
//! * `unlock_door` ([`UNLOCK_SECS`]): a key from the belt into the keyhole ([`KEYHOLE`]),
//!   turned twice (event `unlocked` at [`UNLOCKED_AT`]), drawn out and put away; the key shows
//!   in the right hand from [`KEY_TAKEN_AT`] to [`KEY_STOWED_AT`].
//! * `open_door` ([`OPEN_DOOR_SECS`]): the right hand to the latch handle, the thumb on the
//!   latch, a lean and a push that swings the door away; let go at [`DOOR_LET_GO`] it swings
//!   on open by itself. [`door_swing`] gives its angle through the clip (the game turns its
//!   door by it; [`door_handle`] is where the handle is at an angle). Then the game walks the
//!   person through.
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::market::{REST_R, Waypoint, at, reach};
use super::search::{across, open};
use super::town::ALL;
use super::*;

pub const KNOCK_DOOR: &str = "knock_door";
pub const UNLOCK_DOOR: &str = "unlock_door";
pub const OPEN_DOOR: &str = "open_door";
pub const KNOCK_SECS: f32 = 2.6;
pub const UNLOCK_SECS: f32 = 3.2;
pub const OPEN_DOOR_SECS: f32 = 2.8;
/// The knocks (event `knock`), s.
pub const KNOCKS: [f32; 3] = [0.8, 1.06, 1.32];
/// The key turned home (event `unlocked`), s.
pub const UNLOCKED_AT: f32 = 1.95;
/// The key is in the right hand from [`KEY_TAKEN_AT`] to [`KEY_STOWED_AT`] of an
/// `unlock_door` (s).
pub const KEY_TAKEN_AT: f32 = 0.5;
pub const KEY_STOWED_AT: f32 = 2.8;
/// The door's face toward the person (m ahead, × height / 1.8), its width, and its hinge
/// (the face's left edge, on the floor).
pub const DOOR_AHEAD: f32 = 0.36;
pub const DOOR_WIDTH: f32 = 0.9;
pub const DOOR_HINGE: Vec3 = Vec3::new(-0.45, 0.0, -DOOR_AHEAD);
/// The latch handle along the door from the hinge, its height, and how far it stands out.
pub const HANDLE_ALONG: f32 = 0.8;
pub const HANDLE_HEIGHT: f32 = 1.0;
pub const HANDLE_OUT: f32 = 0.05;
/// The keyhole on the door's face.
pub const KEYHOLE: Vec3 = Vec3::new(0.2, 1.12, -DOOR_AHEAD);
/// The push: the door starts to swing at [`PUSH_FROM`] and is let go at [`DOOR_LET_GO`],
/// [`DOOR_PUSHED`] degrees open; it swings on to [`DOOR_OPEN`] by itself.
pub const PUSH_FROM: f32 = 0.8;
pub const DOOR_LET_GO: f32 = 1.5;
pub const DOOR_PUSHED: f32 = 18.0;
pub const DOOR_OPEN: f32 = 88.0;
/// Where a knock lands on the door.
const KNOCK_AT: Vec3 = Vec3::new(0.06, 1.45, -DOOR_AHEAD);

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// The door's angle open (degrees, away from the person) `t` s into an `open_door`.
pub fn door_swing(t: f32) -> f32 {
    if t < DOOR_LET_GO {
        DOOR_PUSHED * smooth((t - PUSH_FROM) / (DOOR_LET_GO - PUSH_FROM))
    } else {
        let u = ((t - DOOR_LET_GO) / 0.9).min(1.0);
        DOOR_PUSHED + (DOOR_OPEN - DOOR_PUSHED) * (1.0 - (1.0 - u) * (1.0 - u))
    }
}

/// The door's turn about its hinge at `deg` open.
fn swung(deg: f32) -> Quat {
    Quat::from_rotation_y(deg.to_radians())
}

/// The middle of the latch handle with the door `deg` open.
pub fn door_handle(deg: f32) -> Vec3 {
    DOOR_HINGE + swung(deg) * Vec3::new(HANDLE_ALONG, HANDLE_HEIGHT, HANDLE_OUT)
}

/// A fist round something at `p`, the thumb along `thumb`, the knuckles toward `fingers`.
fn fist(t: f32, p: Vec3, thumb: Vec3, fingers: Vec3) -> Waypoint {
    let u = thumb.normalize();
    let f = across(fingers, u);
    (t, p - f * 0.085, f, u.cross(f))
}

/// The right hand on the handle with the door `deg` open: the fingers round it from below,
/// the thumb up on the latch.
fn on_handle(t: f32, deg: f32, press: f32) -> Waypoint {
    let r = swung(deg);
    let into = r * Vec3::NEG_Z;
    let p = door_handle(deg) + Vec3::NEG_Y * 0.012 * press;
    fist(t, p, r * Vec3::new(0.3, 1.0, 0.0), into + Vec3::NEG_Y * 0.3)
}

/// The fist at the door (`d` m off it) to knock: the knuckles forward.
fn knuckles(t: f32, d: f32) -> Waypoint {
    let fingers = Vec3::new(-0.15, 0.25, -1.0).normalize();
    let p = KNOCK_AT + Vec3::Z * d + Vec3::Z * 0.03;
    (t, p - fingers * 0.085, fingers, Vec3::new(-1.0, 0.0, 0.1))
}

/// Feet where they stand, held.
const FEET: [Option<Vec3>; 4] = [
    None,
    None,
    Some(Vec3::new(-0.117, 0.073, -0.03)),
    Some(Vec3::new(0.117, 0.073, -0.03)),
];

/// Standing at the door, leaned toward it by `lean` (0..1).
fn at_door(at: f32, lean: f32, head: f32) -> Key {
    Key {
        at,
        hips: Key::STAND.hips + Vec3::new(0.0, -0.02 * lean, -0.08 * lean),
        pitch: -10.0 * lean,
        spine: [-1.0 - 2.0 * lean, -lean, 1.0, -1.0 + head],
        plant: FEET,
        ..Key::STAND
    }
}

fn stand(at: f32) -> Key {
    Key {
        at,
        plant: FEET,
        ..Key::STAND
    }
}

fn knock(s: &Skeleton) -> AnimationClip {
    let secs = KNOCK_SECS;
    let k = |t: f32| t / secs;
    let mut right = vec![at(0.0, REST_R), knuckles(0.55, 0.12)];
    for (i, &t) in KNOCKS.iter().enumerate() {
        right.push(knuckles(t - 0.09, 0.09));
        right.push(knuckles(t, 0.0));
        if i < 2 {
            right.push(knuckles(t + 0.08, 0.07));
        }
    }
    right.extend([knuckles(1.5, 0.1), at(2.05, REST_R), at(secs, REST_R)]);
    let mut clip = reach(
        s,
        KNOCK_DOOR,
        secs,
        false,
        vec![
            stand(0.0),
            at_door(k(0.6), 0.2, 0.0),
            at_door(k(1.4), 0.2, 0.0),
            // Leaning in, the head turned to listen.
            Key {
                turn: [0.0, 4.0, 12.0, 32.0],
                tilt: [0.0, 1.0, 3.0, 10.0],
                ..at_door(k(2.0), 0.65, -6.0)
            },
            stand(1.0),
        ],
        [None, Some(right)],
        [Vec3::new(-0.5, -1.0, 0.3), Vec3::new(0.45, -1.0, 0.15)],
        &ALL,
    )
    .with_curve("grip", (secs * 30.0) as usize + 1, move |ph| {
        let t = ph * secs;
        if (0.4..1.7).contains(&t) { 1.0 } else { 0.2 }
    })
    .with_curve("floor", 2, |_| 1.0);
    for t in KNOCKS {
        clip = clip.with_event(k(t), "knock", Some("hand_r"));
    }
    clip
}

/// The key, pinched between the thumb and the side of the bent forefinger, runs on along the
/// fingers: its tip [`KEY_REACH`] past the pinch, which is [`KEY_PINCH`] from the wrist along
/// the fingers and toward the thumb (m).
pub const KEY_REACH: f32 = 0.065;
pub const KEY_PINCH: [f32; 2] = [0.075, 0.035];
/// The way the key goes into the keyhole (along the fingers).
const KEY_IN: Vec3 = Vec3::new(-0.25, -0.05, -1.0);
/// One turn of the key (degrees, clockwise as the person sees it: the forearm rolls the palm
/// up).
const KEY_TURN: f32 = 80.0;

/// The right hand with the key in the keyhole, turned `turn` (0..1 of [`KEY_TURN`]) and drawn
/// `out` m back out of it: the thumb up to begin with.
fn key_in(t: f32, turn: f32, out: f32) -> Waypoint {
    let f = KEY_IN.normalize();
    let palm = Quat::from_axis_angle(f, (turn * KEY_TURN).to_radians()) * across(Vec3::NEG_X, f);
    let thumb = f.cross(palm);
    let wrist = KEYHOLE - f * (KEY_REACH + KEY_PINCH[0] + out) - thumb * KEY_PINCH[1];
    (t, wrist, f, palm)
}

fn unlock(s: &Skeleton) -> AnimationClip {
    let secs = UNLOCK_SECS;
    let k = |t: f32| t / secs;
    // The key from the belt at the right hip.
    let belt = |t: f32| {
        open(
            t,
            Vec3::new(0.2, 0.9, -0.06),
            Vec3::new(0.0, -1.0, -0.2),
            Vec3::NEG_X,
        )
    };
    let right = vec![
        at(0.0, REST_R),
        belt(0.35),
        belt(KEY_TAKEN_AT),
        key_in(0.95, 0.0, 0.1),
        key_in(1.15, 0.0, 0.0),
        key_in(1.45, 1.0, 0.0),
        key_in(1.6, 0.2, 0.0),
        key_in(UNLOCKED_AT, 1.1, 0.0),
        key_in(2.2, 0.0, 0.0),
        key_in(2.4, 0.0, 0.12),
        belt(KEY_STOWED_AT),
        at(secs, REST_R),
    ];
    reach(
        s,
        UNLOCK_DOOR,
        secs,
        false,
        vec![
            stand(0.0),
            at_door(k(0.9), 0.4, -10.0),
            at_door(k(2.2), 0.5, -12.0),
            at_door(k(2.6), 0.1, 0.0),
            stand(1.0),
        ],
        [None, Some(right)],
        [Vec3::new(-0.7, -0.7, 0.2), Vec3::new(0.7, -0.8, 0.1)],
        &ALL,
    )
    .with_event(k(UNLOCKED_AT), "unlocked", Some("hand_r"))
    // The right hand closed on the key.
    .with_curve("grip", 2, |_| 0.15)
    .with_curve("fist", (secs * 30.0) as usize + 1, move |ph| {
        let t = ph * secs;
        if (KEY_TAKEN_AT - 0.1..KEY_STOWED_AT + 0.05).contains(&t) {
            0.9
        } else {
            0.0
        }
    })
    .with_curve("floor", 2, |_| 1.0)
}

fn push_open(s: &Skeleton) -> AnimationClip {
    let secs = OPEN_DOOR_SECS;
    let k = |t: f32| t / secs;
    let mut right = vec![at(0.0, REST_R), on_handle(0.6, 0.0, 0.0)];
    right.push(on_handle(PUSH_FROM - 0.05, 0.0, 1.0));
    for i in 0..=4 {
        let t = PUSH_FROM + (DOOR_LET_GO - PUSH_FROM) * i as f32 / 4.0;
        right.push(on_handle(t, door_swing(t), 1.0));
    }
    // Let go, the hand following a little after it.
    let gone = door_handle(door_swing(DOOR_LET_GO)) + Vec3::new(-0.06, 0.0, 0.12);
    right.extend([
        open(
            DOOR_LET_GO + 0.2,
            gone,
            Vec3::new(-0.2, 0.2, -1.0),
            Vec3::new(-0.3, 0.0, -1.0),
        ),
        at(2.3, REST_R),
        at(secs, REST_R),
    ]);
    reach(
        s,
        OPEN_DOOR,
        secs,
        false,
        vec![
            stand(0.0),
            at_door(k(0.6), 0.3, -4.0),
            at_door(k(PUSH_FROM), 0.4, -4.0),
            at_door(k(DOOR_LET_GO), 1.0, 0.0),
            at_door(k(1.9), 0.4, 2.0),
            stand(1.0),
        ],
        [None, Some(right)],
        [Vec3::new(-0.5, -1.0, 0.3), Vec3::new(0.7, -0.7, 0.2)],
        &ALL,
    )
    .with_event(k(PUSH_FROM), "latch", Some("hand_r"))
    .with_curve("grip", (secs * 30.0) as usize + 1, move |ph| {
        let t = ph * secs;
        if (0.5..DOOR_LET_GO).contains(&t) {
            0.8
        } else {
            0.2
        }
    })
    .with_curve("effort", (secs * 30.0) as usize + 1, move |ph| {
        let t = ph * secs;
        if (PUSH_FROM..DOOR_LET_GO).contains(&t) {
            0.6
        } else {
            0.1
        }
    })
    .with_curve("floor", 2, |_| 1.0)
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![knock(s), unlock(s), push_open(s)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;

    fn posed(s: &Skeleton, clip: &AnimationClip, t: f32) -> Vec<Xf> {
        let mut local = s.rest.clone();
        clip.sample(t, &ClipBinding::new(clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    fn clip(s: &Skeleton, name: &str) -> AnimationClip {
        super::super::clips(s)
            .into_iter()
            .find(|c| c.name == name)
            .unwrap()
    }

    #[test]
    fn the_fist_knocks_the_key_turns_and_the_door_is_pushed() {
        let s = super::super::skeleton();
        let stand = super::super::takedown::model_of(&s, &Key::sample(&s, &[Key::STAND], 0.0).1);
        let r = s.bone("hand_r");
        let mut off = vec![];
        for (name, secs) in [
            (KNOCK_DOOR, KNOCK_SECS),
            (UNLOCK_DOOR, UNLOCK_SECS),
            (OPEN_DOOR, OPEN_DOOR_SECS),
        ] {
            let c = clip(&s, name);
            for t in [0.0, secs] {
                let m = posed(&s, &c, t);
                for b in ["hips", "head", "foot_l", "foot_r"] {
                    let i = s.bone(b);
                    if m[i].t.distance(stand[i].t) >= 0.03 {
                        off.push(format!("{name} {b} at {t}: {}", m[i].t));
                    }
                }
            }
            for i in 0..=(secs * 10.0) as usize {
                let m = posed(&s, &c, i as f32 * 0.1);
                let low = m.iter().map(|x| x.t.y).fold(f32::MAX, f32::min);
                assert!(low > -0.02, "{name} at {}: {low}", i as f32 * 0.1);
                // Nothing through the shut door (until it swings).
                if name != OPEN_DOOR || (i as f32 * 0.1) < PUSH_FROM {
                    let front = m.iter().map(|x| x.t.z).fold(f32::MAX, f32::min);
                    assert!(
                        front > -DOOR_AHEAD - 0.01,
                        "{name} through the door: {front}"
                    );
                }
            }
        }
        assert!(off.is_empty(), "{off:#?}");
        let near = |name: &str, t: f32, want: Vec3, by: f32| {
            let got = posed(&s, &clip(&s, name), t)[r].t;
            assert!(got.distance(want) < by, "{name} at {t}: {got} for {want}");
        };
        for t in KNOCKS {
            near(KNOCK_DOOR, t, knuckles(t, 0.0).1, 0.04);
        }
        for t in [1.15, 1.45, UNLOCKED_AT] {
            let w = [key_in(1.15, 0.0, 0.0), key_in(1.45, 1.0, 0.0)][usize::from(t > 1.2)];
            near(UNLOCK_DOOR, t, w.1, 0.05);
        }
        for t in [PUSH_FROM, 1.0, 1.2, DOOR_LET_GO] {
            near(OPEN_DOOR, t, on_handle(t, door_swing(t), 1.0).1, 0.05);
        }
        assert!((door_swing(OPEN_DOOR_SECS) - DOOR_OPEN).abs() < 0.5);
    }
}
