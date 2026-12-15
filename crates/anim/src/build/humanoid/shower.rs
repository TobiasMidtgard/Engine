//! Caught in a shower ([`crate::shower`] plays it): running for a doorway with a hand over the
//! head, shaking the wet off under the lintel, and a hand held out to feel whether it has
//! stopped.
//!
//! * `cover_head` (the game's, 0 or 1) eases in [`COVERING_HEAD`]: the left forearm up over
//!   the head, the palm flat on the hair, the shoulders hunched and the head ducked, laid over
//!   the left arm and the neck so the right arm and the legs keep their run.
//! * `shake_off` shakes the water off ([`SHAKE_OFF_SECS`]): each hand brushes down the other
//!   arm from the shoulder, twice, then both are flicked at the sides.
//! * `feel_rain` holds the right hand out palm up and looks up at the sky ([`FEEL_RAIN_SECS`],
//!   the hand out from [`PALM_OUT`]).

use super::market::{REST_L, REST_R, UPPER, Waypoint, at, lean, reach};
use super::*;

/// The game's: running for cover from the rain.
pub const COVER_HEAD: &str = "cover_head";
/// How much of the hand-over-the-head is laid on (eased toward `cover_head`).
pub const COVERING_HEAD: &str = "covering_head";
const COVER_CLIP: &str = "cover_head_held";
/// The water shaken off under the lintel.
pub const SHAKE_OFF_CLIP: &str = "shake_off";
pub const SHAKE_OFF_SECS: f32 = 2.2;
/// A hand held out to the sky as they step out again.
pub const FEEL_RAIN_CLIP: &str = "feel_rain";
pub const FEEL_RAIN_SECS: f32 = 2.6;
/// When the palm is out and still (s; the `palm_out` event).
pub const PALM_OUT: f32 = 0.7;

/// The left arm and the neck: what the cover lays over the run.
static COVER_BONES: [&str; 2] = ["clavicle_l", "neck"];

/// An open hand placed by where its fist would close, fingers along `fingers`, the palm
/// toward `palm`.
fn hand(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    let palm = (palm - f * palm.dot(f)).normalize();
    (t, p - f * 0.085, f, palm)
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![cover(s), shake_off(s), feel_rain(s)]
}

/// The left palm flat on top of the head, fingers across to the right and a little ahead,
/// the forearm over the brow, the elbow out ahead and to the left; the head ducked.
fn cover(s: &Skeleton) -> AnimationClip {
    let on_head = |t: f32| {
        hand(
            t,
            Vec3::new(0.06, 1.8, -0.1),
            Vec3::new(0.75, -0.1, -0.65),
            Vec3::NEG_Y,
        )
    };
    let keys = vec![
        lean(0.0, [0.0, 0.0, -14.0, -12.0]),
        lean(1.0, [0.0, 0.0, -14.0, -12.0]),
    ];
    reach(
        s,
        COVER_CLIP,
        1.0,
        true,
        keys,
        [Some(vec![on_head(0.0), on_head(1.0)]), None],
        [Vec3::new(-0.7, 0.3, -0.6), Vec3::new(0.6, -0.8, 0.3)],
        &UPPER,
    )
    .with_curve("open_l", 2, |_| 1.0)
    .with_curve("effort", 2, |_| 0.3)
}

/// Brushing down the other arm from the shoulder (`right`: the right hand down the left arm).
fn brush(t: f32, down: f32, right: bool) -> Waypoint {
    let x = if right { -1.0 } else { 1.0 };
    hand(
        t,
        Vec3::new(0.2 * x, 1.42 - 0.24 * down, -0.07 - 0.02 * down),
        Vec3::new(0.35 * x, -0.6, -0.5),
        Vec3::new(x, 0.0, 0.2),
    )
}

/// A hand flicked at the side, fingers out (`out`) or down.
fn flick(t: f32, out: bool, right: bool) -> Waypoint {
    let x = if right { 1.0 } else { -1.0 };
    let fingers = if out {
        Vec3::new(0.6 * x, -0.6, -0.5)
    } else {
        Vec3::new(0.05 * x, -1.0, -0.1)
    };
    hand(
        t,
        Vec3::new(0.27 * x, 0.85, -0.12),
        fingers,
        Vec3::new(-x, 0.0, 0.0),
    )
}

/// Under the lintel: the right hand down the left arm twice, the left down the right twice,
/// then both flicked at the sides, the shoulders shrugging through it.
fn shake_off(s: &Skeleton) -> AnimationClip {
    let secs = SHAKE_OFF_SECS;
    let k = |t: f32| t / secs;
    let right = vec![
        at(0.0, REST_R),
        brush(0.25, 0.0, true),
        brush(0.45, 1.0, true),
        brush(0.6, 0.0, true),
        brush(0.8, 1.0, true),
        at(1.05, REST_R),
        flick(1.25, false, true),
        flick(1.35, true, true),
        flick(1.45, false, true),
        flick(1.55, true, true),
        flick(1.65, false, true),
        at(secs, REST_R),
    ];
    let left = vec![
        at(0.0, REST_L),
        at(0.7, REST_L),
        brush(0.85, 0.0, false),
        brush(1.0, 0.6, false),
        flick(1.25, false, false),
        flick(1.35, true, false),
        flick(1.45, false, false),
        flick(1.55, true, false),
        flick(1.65, false, false),
        at(secs, REST_L),
    ];
    reach(
        s,
        SHAKE_OFF_CLIP,
        secs,
        false,
        vec![
            lean(0.0, [0.0; 4]),
            lean(k(0.3), [-3.0, -4.0, -8.0, -10.0]),
            lean(k(0.85), [-3.0, -4.0, -8.0, -12.0]),
            lean(k(1.3), [-2.0, -2.0, -4.0, -6.0]),
            lean(k(1.7), [0.0, 0.0, 0.0, 0.0]),
            lean(1.0, [0.0; 4]),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.6, 0.1), Vec3::new(0.7, -0.6, 0.1)],
        &UPPER,
    )
    .with_curve("open_l", 2, |_| 1.0)
    .with_curve("open_r", 2, |_| 1.0)
}

/// Stepping out: the right hand out ahead at the chest, palm up, held while the face turns up
/// to the sky, and back.
fn feel_rain(s: &Skeleton) -> AnimationClip {
    let secs = FEEL_RAIN_SECS;
    let k = |t: f32| t / secs;
    let out = |t: f32| {
        hand(
            t,
            Vec3::new(0.24, 1.12, -0.42),
            Vec3::new(0.15, 0.05, -1.0),
            Vec3::Y,
        )
    };
    reach(
        s,
        FEEL_RAIN_CLIP,
        secs,
        false,
        vec![
            lean(0.0, [0.0; 4]),
            lean(k(PALM_OUT), [0.0, 1.0, 10.0, 14.0]),
            lean(k(1.9), [0.0, 1.0, 12.0, 16.0]),
            lean(1.0, [0.0; 4]),
        ],
        [
            None,
            Some(vec![
                at(0.0, REST_R),
                out(PALM_OUT),
                out(1.95),
                at(secs, REST_R),
            ]),
        ],
        [Vec3::new(-0.6, -0.8, 0.3), Vec3::new(0.7, -0.7, 0.2)],
        &UPPER,
    )
    .with_curve("open_r", 2, |_| 1.0)
    .with_event(k(PALM_OUT), "palm_out", Some("hand_r"))
}

/// The hand over the head, laid over the left arm and the neck.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(NodeDef::clip(COVER_CLIP)),
        mask: BoneMaskDef {
            bones: COVER_BONES.iter().map(|b| b.to_string()).collect(),
            include_children: true,
        },
        weight: Weight::param(COVERING_HEAD),
        additive: false,
    }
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

    fn clip(s: &Skeleton, name: &str) -> AnimationClip {
        clips(s).into_iter().find(|c| c.name == name).unwrap()
    }

    #[test]
    fn the_hand_covers_the_head_and_the_palm_is_held_out() {
        let s = super::super::skeleton();
        let grip = Vec3::new(0.0, -0.085, 0.0);
        let fist = |p: &[Xf], b: &str| {
            let h = p[s.bone(b)];
            h.t + h.r * grip
        };
        let p = posed(&s, &clip(&s, COVER_CLIP), 0.5);
        let head = p[s.bone("head")].t;
        let l = fist(&p, "hand_l");
        assert!(
            l.y > head.y && l.distance(head) < 0.3,
            "the hand at {l}, the head at {head}"
        );
        // Shaking off: the right hand on the left upper arm.
        let p = posed(&s, &clip(&s, SHAKE_OFF_CLIP), 0.45);
        let r = fist(&p, "hand_r");
        assert!(r.x < -0.1 && r.y > 1.1, "brushing at {r}");
        // Feeling for rain: the palm out ahead and up.
        let p = posed(&s, &clip(&s, FEEL_RAIN_CLIP), 1.2);
        let h = p[s.bone("hand_r")];
        let r = h.t + h.r * grip;
        assert!(r.z < -0.3 && r.y > 1.0, "the palm out at {r}");
        let palm = h.r * Vec3::NEG_X;
        assert!(palm.y > 0.7, "the palm up: {palm}");
    }
}
