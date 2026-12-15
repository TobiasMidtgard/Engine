//! Sitting out of an evening ([`crate::evening`] plays them): a stool carried out under the
//! arm, and the children called in from the door.
//!
//! * `carry_stool` (the game's) carries a three-legged stool under the right arm
//!   ([`CARRYING_STOOL`]): the seat pressed between the upper arm and the side, the legs
//!   out ahead along the forearm and the fist round the near one, so the other arm swings.
//! * `call_out` cups the right hand at the mouth and calls, then beckons twice with it,
//!   palm in ([`CALL_OUT_SECS`], the `call` event at [`CALL_AT`]).

use super::market::{REST_R, Waypoint, at, reach};
use super::water::layer;
use super::*;

/// The game's: carrying a stool, and the stool layer's weight (this module's).
pub const CARRY_STOOL: &str = "carry_stool";
pub const CARRYING_STOOL: &str = "carrying_stool";
const STOOL_CLIP: &str = "carry_stool_held";
/// Where the right fist holds the stool's near leg, before a 1.8 m body (m).
pub const STOOL_FIST: Vec3 = Vec3::new(0.24, 0.98, -0.24);
/// The stool: its seat's radius and its height to the seat's top (m), as
/// [`super::SEAT_HEIGHT`] sits.
pub const STOOL_SEAT: f32 = 0.15;
pub const STOOL_HEIGHT: f32 = SEAT_HEIGHT;
pub const CALL_OUT_CLIP: &str = "call_out";
pub const CALL_OUT_SECS: f32 = 3.2;
/// When the call goes out (s).
pub const CALL_AT: f32 = 0.4;

static RIGHT_ARM: [&str; 4] = ["clavicle_r", "upper_arm_r", "lower_arm_r", "hand_r"];
static TRUNK_AND_RIGHT_ARM: [&str; 8] = [
    "spine",
    "chest",
    "neck",
    "head",
    "clavicle_r",
    "upper_arm_r",
    "lower_arm_r",
    "hand_r",
];

/// An open hand placed by where its fist would close.
fn hand(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    let palm = (palm - f * palm.dot(f)).normalize();
    (t, p - f * 0.085, f, palm)
}

/// The trunk: bent forward `bow` degrees through the spine, the head up `head`.
fn trunk(at: f32, bow: f32, head: f32) -> Key {
    Key {
        at,
        spine: [-bow * 0.5, -bow * 0.35, head * 0.5, head * 0.5 - bow * 0.15],
        ..Key::STAND
    }
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![stool(s), call_out(s)]
}

/// The fist round the stool's near leg, ahead at the hip, the thumb along the leg (ahead),
/// the palm in against it.
fn stool(s: &Skeleton) -> AnimationClip {
    let fist = |t: f32| -> Waypoint {
        let fingers = Vec3::new(-0.35, -0.9, 0.1).normalize();
        (
            t,
            STOOL_FIST - fingers * 0.085,
            fingers,
            Vec3::new(-1.0, 0.0, 0.0),
        )
    };
    reach(
        s,
        STOOL_CLIP,
        2.0,
        true,
        vec![
            Key::STAND,
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [None, Some(vec![fist(0.0), fist(2.0)])],
        // The elbow back and in, pressing the seat to the side.
        [Vec3::new(-0.6, -0.8, 0.3), Vec3::new(0.3, -0.4, 0.9)],
        &RIGHT_ARM,
    )
}

/// The mouth for the call: open on "Tom!", a breath, open on "Supper!", shut.
fn call_curve(ph: f32) -> f32 {
    let t = ph * CALL_OUT_SECS;
    let keys = [
        (0.0, 0.0),
        (CALL_AT, 0.0),
        (CALL_AT + 0.1, 1.0),
        (0.75, 0.8),
        (0.88, 0.2),
        (1.0, 1.0),
        (1.45, 0.85),
        (1.6, 0.0),
        (CALL_OUT_SECS, 0.0),
    ];
    let i = keys.iter().rposition(|k| k.0 <= t).unwrap_or(0);
    let (a, b) = (keys[i], keys[(i + 1).min(keys.len() - 1)]);
    if b.0 <= a.0 {
        return a.1;
    }
    a.1 + (b.1 - a.1) * ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
}

/// Calling the children in: the hand cupped at the mouth for two calls, then raised ahead
/// and beckoning twice, the fingers curling in.
fn call_out(s: &Skeleton) -> AnimationClip {
    let secs = CALL_OUT_SECS;
    let k = |t: f32| t / secs;
    let cupped = |t: f32| {
        hand(
            t,
            Vec3::new(0.1, 1.6, -0.17),
            Vec3::new(-0.1, 1.0, -0.3),
            Vec3::new(-0.85, 0.0, -0.5),
        )
    };
    // Out ahead below the shoulder, palm up and fingers ahead; and the hand flexed up and
    // in toward the body, the fingers curling after it.
    let open = |t: f32| {
        hand(
            t,
            Vec3::new(0.24, 1.24, -0.46),
            Vec3::new(0.1, 0.15, -1.0),
            Vec3::new(0.0, 1.0, 0.0),
        )
    };
    let curled = |t: f32| {
        hand(
            t,
            Vec3::new(0.23, 1.3, -0.4),
            Vec3::new(0.05, 0.85, -0.4),
            Vec3::new(0.0, 0.4, 0.9),
        )
    };
    let right = vec![
        at(0.0, REST_R),
        cupped(0.3),
        cupped(1.55),
        open(1.85),
        curled(2.1),
        open(2.35),
        curled(2.6),
        open(2.8),
        at(secs, REST_R),
    ];
    reach(
        s,
        CALL_OUT_CLIP,
        secs,
        false,
        vec![
            trunk(0.0, 0.0, 0.0),
            trunk(k(0.25), -4.0, 4.0),
            trunk(k(CALL_AT + 0.15), -5.0, 9.0),
            trunk(k(0.9), -2.0, 5.0),
            trunk(k(1.1), -5.0, 10.0),
            trunk(k(1.7), 2.0, 2.0),
            trunk(k(2.8), 3.0, 2.0),
            trunk(1.0, 0.0, 0.0),
        ],
        [None, Some(right)],
        [Vec3::new(-0.5, -0.9, 0.3), Vec3::new(0.9, -0.5, 0.1)],
        &TRUNK_AND_RIGHT_ARM,
    )
    .with_curve("open_r", 2, |_| 1.0)
    .with_curve("shout", 37, call_curve)
    .with_event(k(CALL_AT), "call", Some("head"))
}

/// The stool carried under the right arm alone.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    layer(base, STOOL_CLIP, &["clavicle_r"], CARRYING_STOOL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;

    fn posed(s: &Skeleton, clip: &AnimationClip, secs: f32) -> Vec<Xf> {
        let mut local = s.rest.clone();
        clip.sample(secs, &ClipBinding::new(clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    #[test]
    fn the_stool_is_held_at_the_hip_and_the_hand_goes_to_the_mouth() {
        let s = super::super::skeleton();
        let all = clips(&s);
        let clip = |n: &str| all.iter().find(|c| c.name == n).unwrap();
        let grip = Vec3::new(0.0, -0.085, 0.0);
        let fist = |p: &[Xf], b: &str| {
            let h = p[s.bone(b)];
            h.t + h.r * grip
        };
        let r = fist(&posed(&s, clip(STOOL_CLIP), 1.0), "hand_r");
        assert!(r.distance(STOOL_FIST) < 0.08, "on the stool's leg: {r}");
        let r = fist(&posed(&s, clip(CALL_OUT_CLIP), 1.0), "hand_r");
        assert!(r.y > 1.45 && r.x.abs() < 0.2, "at the mouth: {r}");
        let r = fist(&posed(&s, clip(CALL_OUT_CLIP), 2.35), "hand_r");
        assert!(r.z < -0.25 && r.y > 1.1, "beckoning ahead: {r}");
    }
}
