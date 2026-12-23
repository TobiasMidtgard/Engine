//! Laying a body onto a stretcher ([`crate::stretcher`] plays the bearers' side): two bearers
//! squat at one side of a body lying on its back, slide their hands under it (one under the
//! shoulders and back, one under the hips and knees), lift it to their waists, step in and lay
//! it on the stretcher beside it, then step back. They are then where the stretcher's ends
//! are on that side, ready to go round to them and `lift_stretcher`.
//!
//! * **Where.** The body lies on its back, head toward +Z of its frame (as `on_stretcher`
//!   lays it), the stretcher on the ground beside it on its left, [`LOAD_MOVE`] from the
//!   body's root in its frame (the stretcher's frame: same facing, the front at the feet).
//!   The bearers stand at [`LOADER_AT`] on its right (body frame, × height / 1.8), turned
//!   [`LOADER_TURN`] to face it: the one at the knees is the front end
//!   (`stretcher_end` 0), the one at the shoulders the back (1).
//! * **When.** Fire `load_stretcher` on both bearers and `laid_on_stretcher` on the body in
//!   the same frame, and move the body's root by [`LOAD_MOVE`] then (its clip is seen from
//!   there: the root ends on the stretcher's bed, as `on_stretcher` has it). It lies on in
//!   `on_stretcher`. Event `body_down` at [`LAID_DOWN_AT`].

use super::takedown::{Grip, Hand, Pair, on, pair_clips_rerooted, turned};
use super::*;

pub const LOAD_STRETCHER: &str = "load_stretcher";
/// Each end's clip, in `stretcher_end` order (front: at the knees; back: at the shoulders).
pub const LOAD_STRETCHER_CLIPS: [&str; 2] = ["load_stretcher_front", "load_stretcher_back"];
pub const LAID_ON_STRETCHER: &str = "laid_on_stretcher";
pub const LOAD_SECS: f32 = 5.6;
/// The body is down on the bed (event `body_down`), s.
pub const LAID_DOWN_AT: f32 = 4.1;
/// The stretcher's frame from the lying body's root (body frame, m, × height / 1.8): on its
/// left, the bed at the poles' height.
pub const LOAD_MOVE: Vec3 = Vec3::new(-0.8, POLE_DOWN, 0.0);
/// Where each bearer stands (body frame, m, × height / 1.8), in end order, and how far each
/// is turned from the body's facing (degrees about up): facing across it, toward the
/// stretcher.
pub const LOADER_AT: [Vec3; 2] = [Vec3::new(0.46, 0.0, -0.5), Vec3::new(0.46, 0.0, 0.32)];
pub const LOADER_TURN: f32 = 90.0;

const BODY_CLIP: &str = LAID_ON_STRETCHER;

/// The lying body's root in a bearer's frame.
fn body_from(end: usize) -> (f32, Vec3) {
    let p = LOADER_AT[end];
    (-LOADER_TURN, Vec3::new(p.z, 0.0, -p.x))
}

/// The body on its back, its root `(x, y)` from where it lay (body frame), held slack or flat.
fn lying(at: f32, x: f32, y: f32, slack: f32) -> Key {
    let flat = super::stretcher::flat_on_back();
    let mut spine = flat.spine;
    // Carried, it folds a little at the middle and the head falls back.
    for (i, d) in [-6.0, -6.0, -4.0, 14.0].into_iter().enumerate() {
        spine[i] += d * slack;
    }
    let arm = |a: Arm| Arm {
        flex: a.flex - 40.0 * slack,
        elbow: a.elbow + 20.0 * slack,
        abduct: a.abduct + 8.0 * slack,
        ..a
    };
    let leg = |l: [f32; 4]| [l[0] + 28.0 * slack, l[1], l[2] + 46.0 * slack, l[3]];
    Key {
        at,
        hips: flat.hips + Vec3::new(x, y, 0.0),
        spine,
        arm: flat.arm.map(arm),
        leg: flat.leg.map(leg),
        ..flat
    }
}

fn body_keys() -> Vec<Key> {
    let ph = |t: f32| t / LOAD_SECS;
    vec![
        lying(0.0, 0.0, 0.0, 0.0),
        lying(ph(1.5), 0.0, 0.0, 0.0),
        // Up off the ground and in against the bearers.
        lying(ph(2.5), 0.1, 0.74, 1.0),
        // Carried across as they step in.
        lying(ph(3.3), -0.34, 0.76, 1.0),
        // Laid on the bed, flat again.
        lying(ph(LAID_DOWN_AT), LOAD_MOVE.x, LOAD_MOVE.y, 0.2),
        lying(ph(4.6), LOAD_MOVE.x, LOAD_MOVE.y, 0.0),
        lying(1.0, LOAD_MOVE.x, LOAD_MOVE.y, 0.0),
    ]
}

/// Feet (bearer's frame): set apart, the left stepped in toward the stretcher, or lifted.
const FEET: [Vec3; 2] = [Vec3::new(-0.2, 0.08, -0.02), Vec3::new(0.2, 0.08, 0.0)];
const STEP: Vec3 = Vec3::new(-0.16, 0.08, -0.5);

fn bearer(at: f32, hips: Vec3, pitch: f32, left: Vec3, effort: f32) -> Key {
    let bend = (pitch * 0.3).min(0.0);
    Key {
        at,
        hips,
        pitch,
        spine: [bend, bend, -4.0, 6.0],
        // Low, the ankles bend so the toes stay on the ground.
        leg: {
            let foot = ((HIPS_HEIGHT - hips.y) * 80.0).clamp(0.0, 44.0);
            [[0.0, 0.0, 0.0, foot]; 2]
        },
        plant: [None, None, Some(left), Some(FEET[1])],
        knee: [Vec3::new(-0.4, 0.2, -1.0), Vec3::new(0.4, 0.2, -1.0)],
        effort,
        ..Key::STAND
    }
}

fn bearer_keys() -> Vec<Key> {
    let ph = |t: f32| t / LOAD_SECS;
    let mid = (FEET[0] + STEP) * 0.5 + Vec3::new(0.0, 0.1, 0.0);
    vec![
        bearer(0.0, Vec3::new(0.0, HIPS_HEIGHT, 0.0), 0.0, FEET[0], 0.0),
        // Down beside it, leant in, the hands going under.
        bearer(ph(0.9), Vec3::new(0.0, 0.4, 0.16), -54.0, FEET[0], 0.3),
        bearer(ph(1.5), Vec3::new(0.0, 0.38, 0.16), -58.0, FEET[0], 0.8),
        // Up with it to the waist, leant in under the weight.
        bearer(ph(2.5), Vec3::new(0.0, 0.78, 0.08), -14.0, FEET[0], 1.0),
        // The step in.
        bearer(ph(2.9), Vec3::new(0.0, 0.8, -0.1), -14.0, mid, 1.0),
        bearer(ph(3.3), Vec3::new(0.0, 0.78, -0.24), -16.0, STEP, 1.0),
        // Bent over the stretcher, laying it down.
        bearer(
            ph(LAID_DOWN_AT),
            Vec3::new(0.0, 0.44, -0.3),
            -50.0,
            STEP,
            0.7,
        ),
        bearer(ph(4.6), Vec3::new(0.0, 0.46, -0.28), -48.0, STEP, 0.3),
        // Back, and up.
        bearer(ph(5.0), Vec3::new(0.0, 0.8, -0.1), -12.0, mid, 0.2),
        bearer(1.0, Vec3::new(0.0, HIPS_HEIGHT, 0.0), 0.0, FEET[0], 0.0),
    ]
}

/// A hand under the body at `bone`, `off` from it (as at rest: +X the body's right, toward
/// the bearers; +Z behind it, under it lying), the fingers in under it and the palm up
/// against it.
fn under(s: &Skeleton, m: &[Xf], bone: &str, off: Vec3) -> (Vec3, Vec3, Vec3) {
    let k = body_scale(s);
    let point = on(s, m, bone, off);
    // Across under the body (toward its left) and up against its back.
    let fingers = turned(s, m, bone, Vec3::new(-1.0, 0.0, 0.25)).normalize();
    let palm = turned(s, m, bone, Vec3::NEG_Z).normalize();
    (point - fingers * 0.07 * k, fingers, palm)
}

fn shoulders(s: &Skeleton, m: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    under(s, m, "chest", Vec3::new(0.12, 0.12, 0.1))
}
fn back(s: &Skeleton, m: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    under(s, m, "spine", Vec3::new(0.13, -0.02, 0.1))
}
fn seat(s: &Skeleton, m: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    under(s, m, "hips", Vec3::new(0.12, -0.06, 0.09))
}
fn knees(s: &Skeleton, m: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    under(s, m, LOWER_LEG[1], Vec3::new(0.0, 0.02, 0.07))
}

/// The hands' hold: under it, lifting, until it is down.
const HOLD: [(f32, f32); 4] = [(0.8, 0.0), (1.4, 1.0), (4.3, 1.0), (4.8, 0.0)];

fn hand(grip: Grip, side: usize) -> Hand {
    Hand {
        own: None,
        grip: Some(grip),
        hold: HOLD.to_vec(),
        elbow: Vec3::new(if side == 0 { -0.7 } else { 0.7 }, -0.6, 0.2),
    }
}

/// One bearer's pair with the body: the front at the seat and knees, the back at the
/// shoulders and back (the left hand toward the body's head).
fn load(end: usize) -> Pair {
    let grips: [Grip; 2] = if end == 0 {
        [seat, knees]
    } else {
        [shoulders, back]
    };
    Pair {
        secs: LOAD_SECS,
        attacker: bearer_keys(),
        victim: body_keys(),
        attacker_hands: [hand(grips[0], 0), hand(grips[1], 1)],
        victim_hands: [Hand::free(), Hand::free()],
        attacker_floor: vec![(0.0, 0.0)],
        victim_floor: vec![(0.0, 1.0)],
        events: vec![(LAID_DOWN_AT, "body_down")],
        victim_at: body_from(end),
    }
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let mut out = Vec::new();
    for (end, name) in LOAD_STRETCHER_CLIPS.into_iter().enumerate() {
        let [bearer, body] = pair_clips_rerooted(s, &load(end), name, BODY_CLIP, (0.0, LOAD_MOVE));
        out.push(bearer);
        // Both pairs carry the same body; one clip of it.
        if end == 0 {
            out.push(body);
        }
    }
    out
}

pub(super) fn states() -> Vec<StateDef> {
    vec![StateDef {
        name: BODY_CLIP.into(),
        node: NodeDef::one_shot(BODY_CLIP),
        speed: 1.0,
        speed_param: None,
    }]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    vec![
        TransitionDef::new("*", BODY_CLIP, Condition::trigger(LAID_ON_STRETCHER), 0.25),
        TransitionDef::new(BODY_CLIP, ON_STRETCHER, Condition::Finished, 0.0),
    ]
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
        clips(s).into_iter().find(|c| c.name == name).unwrap()
    }

    /// `m` (a bearer's model frames) in the body's frame before it was moved.
    fn in_body_frame(mut m: Vec<Xf>, end: usize) -> Vec<Xf> {
        let r = Quat::from_rotation_y(LOADER_TURN.to_radians());
        for x in &mut m {
            x.t = r * x.t + LOADER_AT[end];
            x.r = r * x.r;
        }
        m
    }

    /// `m` (the body's model frames, seen from its moved root) in its old frame.
    fn body_old_frame(mut m: Vec<Xf>) -> Vec<Xf> {
        for x in &mut m {
            x.t += LOAD_MOVE;
        }
        m
    }

    #[test]
    fn the_hands_hold_the_body_and_it_ends_on_the_bed() {
        let s = super::super::skeleton();
        let body = clip(&s, BODY_CLIP);
        // The body ends lying as on_stretcher lays it on the bed.
        let end = posed(&s, &body, LOAD_SECS);
        let flat = posed(&s, &clip_named(&s, ON_STRETCHER), 0.0);
        for b in ["hips", "head", "foot_l", "hand_r"] {
            let (p, q) = (end[s.bone(b)].t, flat[s.bone(b)].t);
            assert!(p.distance(q) < 0.04, "{b} ends at {p}, on the bed {q}");
        }
        // And starts where it lay: hips off the ground by a pelvis.
        let start = body_old_frame(posed(&s, &body, 0.0));
        let hips = start[s.bone("hips")].t;
        assert!(
            (hips.y - 0.11).abs() < 0.03 && hips.x.abs() < 0.03,
            "{hips}"
        );
        for (end_i, name) in LOAD_STRETCHER_CLIPS.into_iter().enumerate() {
            let c = clip(&s, name);
            let grips: [Grip; 2] = if end_i == 0 {
                [seat, knees]
            } else {
                [shoulders, back]
            };
            for t in [1.6, 2.5, 3.3, LAID_DOWN_AT] {
                let m = in_body_frame(posed(&s, &c, t), end_i);
                let b = body_old_frame(posed(&s, &body, t));
                for side in 0..2 {
                    let (want, ..) = grips[side](&s, &b, t);
                    let got = m[s.bone(HAND[side])].t;
                    assert!(
                        got.distance(want) < 0.07,
                        "end {end_i} hand {side} at {t}: {got} for {want}"
                    );
                }
            }
            // Nothing through the ground.
            for i in 0..=56 {
                let t = i as f32 * 0.1;
                let m = posed(&s, &c, t);
                let low = m.iter().map(|x| x.t.y).fold(f32::MAX, f32::min);
                assert!(low > -0.01, "end {end_i} at {t}: a joint at {low}");
                let f = m[s.bone("foot_r")].t;
                assert!(
                    f.distance(FEET[1]) < 0.05,
                    "end {end_i} at {t}: right foot {f}"
                );
            }
        }
    }

    fn clip_named(s: &Skeleton, name: &str) -> AnimationClip {
        super::super::clips(s)
            .into_iter()
            .find(|c| c.name == name)
            .unwrap()
    }
}
