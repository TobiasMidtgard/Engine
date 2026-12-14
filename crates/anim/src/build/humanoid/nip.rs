//! The cutpurse ([`crate::nip`]): the lift from behind a mark ([`CUT_CLIPS`], trigger
//! `cut_purse`): leaning in close behind them, eyes still on the show, the right hand with a
//! little knife at the purse on their belt and the left cupped under it, a flick that cuts its
//! strings at [`PURSE_CUT`], and the purse tucked away at the cutpurse's own belt; caught,
//! the hands held up beside the head while the game's `hands_up` is up ([`HANDS_RAISED`],
//! thrown up on the `give_up` trigger); and the one robbed patting the belt for the purse
//! that is gone ([`PAT_PURSE_CLIP`], trigger `pat_purse`).

use super::market::{REST_L, REST_R, UPPER, Waypoint, at, lean, reach};
use super::water::layer;
use super::*;

/// The game's: which side of the cutpurse the mark's purse is on (-1 ahead on the left, +1
/// ahead on the right, the default), and the hands held up when caught (0 or 1).
pub const PICK_SIDE: &str = "pick_side";
pub const CAUGHT_HANDS_UP: &str = "hands_up";
/// The eased layer (this module's, 0..1).
pub const HANDS_RAISED: &str = "hands_raised";
/// The lift with the purse ahead on the left and on the right; how long it is, when the
/// strings are cut (the `purse_cut` event) and the purse is in the cutpurse's left hand, and
/// when it is tucked away at its belt (s). The knife is out between [`KNIFE_OUT`].
pub const CUT_CLIPS: [&str; 2] = ["cut_purse_l", "cut_purse_r"];
pub const CUT_SECS: f32 = 1.4;
pub const PURSE_CUT: f32 = 0.75;
pub const PURSE_TUCKED: f32 = 1.2;
pub const KNIFE_OUT: [f32; 2] = [0.2, PURSE_TUCKED];
/// Where the purse hangs once tucked in at the cutpurse's own belt, ahead on its left
/// (character frame, a 1.8 m body's; scale with the height).
pub const BELT_PURSE: Vec3 = Vec3::new(-0.1, 0.88, -0.14);
/// Patting the belt for a purse that is gone.
pub const PAT_PURSE_CLIP: &str = "pat_purse_lost";
pub const PAT_SECS: f32 = 2.0;
/// Where the mark's purse hangs, from the cutpurse behind them (character frame, the right
/// side's; the left's is mirrored).
pub const PURSE_AT: Vec3 = Vec3::new(0.1, 0.93, -0.46);

const HELD_UP_CLIP: &str = "hands_held_up";

/// A hand placed by where its fist closes (the wrist back up the fingers).
fn fist(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    let p_ = (palm - f * palm.dot(f)).normalize();
    (t, p - f * 0.085, f, p_)
}

fn mirror(v: Vec3) -> Vec3 {
    Vec3::new(-v.x, v.y, v.z)
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        cut_purse(s, false),
        cut_purse(s, true),
        held_up(s),
        pat_purse(s),
    ]
}

/// Leaning in behind the mark: the hips a little forward, the knees soft, the chest over, the
/// head up on the show.
fn leaning_in(at: f32, deep: f32) -> Key {
    Key {
        at,
        hips: Key::STAND.hips + Vec3::new(0.0, -0.04 * deep, -0.08 * deep),
        pitch: -8.0 * deep,
        spine: [-6.0 * deep, -4.0 * deep, 6.0 * deep, 8.0 * deep],
        leg: [[14.0 * deep, 4.0, 20.0 * deep, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.1, 0.08, 0.0)),
            Some(Vec3::new(0.1, 0.08, 0.0)),
        ],
        ..Key::STAND
    }
}

/// The lift: in close, the hands to the purse (the left cupped under it), the cut, the purse
/// into the left hand and away to the cutpurse's own belt, standing back easy.
fn cut_purse(s: &Skeleton, right: bool) -> AnimationClip {
    let secs = CUT_SECS;
    let k = |t: f32| t / secs;
    let side = |v: Vec3| if right { v } else { mirror(v) };
    let purse = side(PURSE_AT);
    // The knife hand: fingers down and forward at the strings, the palm toward the purse.
    let knife = |dx: f32, dy: f32| {
        (
            purse + Vec3::new(dx, 0.06 + dy, 0.02),
            Vec3::new(0.0, -0.7, -0.7),
            side(Vec3::NEG_X),
        )
    };
    // The left hand cupped under the purse, palm up.
    let under = (
        purse + Vec3::new(-0.05, -0.08, 0.03),
        Vec3::new(0.3, 0.0, -0.95),
        Vec3::Y,
    );
    // Its own belt, the purse tucked in.
    let tucked = (
        BELT_PURSE + Vec3::new(0.0, 0.07, -0.02),
        Vec3::new(0.2, -0.9, -0.3),
        Vec3::X,
    );
    let w = |t: f32, (p, f, palm): (Vec3, Vec3, Vec3)| fist(t, p, f, palm);
    reach(
        s,
        if right { CUT_CLIPS[1] } else { CUT_CLIPS[0] },
        secs,
        false,
        vec![
            leaning_in(0.0, 0.0),
            leaning_in(k(0.35), 1.0),
            leaning_in(k(0.9), 1.0),
            leaning_in(k(1.25), 0.2),
            leaning_in(1.0, 0.0),
        ],
        [
            Some(vec![
                at(0.0, REST_L),
                w(0.4, under),
                w(PURSE_CUT, under),
                w(
                    PURSE_CUT + 0.12,
                    (under.0 + Vec3::new(0.0, -0.02, 0.05), under.1, under.2),
                ),
                w(PURSE_TUCKED, tucked),
                w(PURSE_TUCKED + 0.08, tucked),
                at(secs, REST_L),
            ]),
            Some(vec![
                at(0.0, REST_R),
                w(0.4, knife(0.0, 0.0)),
                w(PURSE_CUT - 0.08, knife(0.0, 0.0)),
                // The flick through the strings.
                w(PURSE_CUT, knife(-0.04, -0.03)),
                w(PURSE_CUT + 0.15, knife(-0.03, -0.05)),
                at(1.15, REST_R),
                at(secs, REST_R),
            ]),
        ],
        [Vec3::new(-0.6, -0.8, 0.3), Vec3::new(0.6, -0.8, 0.3)],
        &super::town::ALL,
    )
    .with_event(k(PURSE_CUT), "purse_cut", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
}

/// Caught: both hands up beside the head, open, palms out; the shoulders up and the head a
/// little down, a tremble in it.
fn held_up(s: &Skeleton) -> AnimationClip {
    let secs = 2.4;
    let up = |t: f32, shake: f32| {
        (
            t,
            Vec3::new(0.4, 1.6 + shake, -0.16),
            Vec3::new(0.15, 1.0, -0.02),
            Vec3::NEG_Z,
        )
    };
    let path = |left: bool| -> Vec<Waypoint> {
        [
            (0.0, 0.0),
            (0.6, 0.012),
            (1.2, 0.0),
            (1.8, 0.01),
            (secs, 0.0),
        ]
        .into_iter()
        .map(|(t, d)| {
            let (t, p, f, palm) = up(t, if left { 0.01 - d } else { d });
            if left {
                fist(t, mirror(p), mirror(f), palm)
            } else {
                fist(t, p, f, palm)
            }
        })
        .collect()
    };
    // Shrinking back a little from whoever caught it, the head ducked.
    let look = [-3.0, -2.0, -2.0, 6.0];
    reach(
        s,
        HELD_UP_CLIP,
        secs,
        true,
        vec![
            lean(0.0, look),
            lean(0.5, [-4.0, -2.0, -3.0, 8.0]),
            lean(1.0, look),
        ],
        [Some(path(true)), Some(path(false))],
        [Vec3::new(-0.9, -0.5, 0.2), Vec3::new(0.9, -0.5, 0.2)],
        &UPPER,
    )
    .with_curve("grip", 2, |_| 0.0)
    .with_curve("fear", 2, |_| 0.6)
    // The hands open, palms out.
    .with_curve("open", 2, |_| 1.0)
}

/// The purse gone: both hands patting the belt at the hips, twice, the head down to look,
/// then the right hand up to the brow.
fn pat_purse(s: &Skeleton) -> AnimationClip {
    let secs = PAT_SECS;
    let k = |t: f32| t / secs;
    let hip = |t: f32, out: f32| {
        fist(
            t,
            Vec3::new(0.19 + out, 0.95, -0.03),
            Vec3::new(0.0, -1.0, -0.2),
            Vec3::NEG_X,
        )
    };
    let hip_l = |t: f32, out: f32| {
        let (t, p, f, palm) = hip(t, out);
        (t, mirror(p), mirror(f), mirror(palm))
    };
    let brow = (
        Vec3::new(0.06, 1.66, -0.14),
        Vec3::new(-0.6, 0.6, -0.4),
        Vec3::Z,
    );
    reach(
        s,
        PAT_PURSE_CLIP,
        secs,
        false,
        vec![
            lean(0.0, [0.0; 4]),
            lean(k(0.35), [-4.0, -4.0, -10.0, -18.0]),
            lean(k(1.0), [-6.0, -4.0, -12.0, -20.0]),
            lean(k(1.4), [2.0, 2.0, 4.0, 2.0]),
            lean(k(1.7), [2.0, 2.0, 4.0, 4.0]),
            lean(1.0, [0.0; 4]),
        ],
        [
            Some(vec![
                at(0.0, REST_L),
                hip_l(0.25, 0.04),
                hip_l(0.4, 0.0),
                hip_l(0.6, 0.05),
                hip_l(0.75, 0.0),
                hip_l(1.0, 0.0),
                at(1.5, REST_L),
                at(secs, REST_L),
            ]),
            Some(vec![
                at(0.0, REST_R),
                hip(0.25, 0.04),
                hip(0.4, 0.0),
                hip(0.6, 0.05),
                hip(0.75, 0.0),
                hip(1.0, 0.0),
                fist(1.35, brow.0, brow.1, brow.2),
                fist(1.7, brow.0, brow.1, brow.2),
                at(secs, REST_R),
            ]),
        ],
        [Vec3::new(-0.6, -0.8, 0.3), Vec3::new(0.6, -0.8, 0.3)],
        &UPPER,
    )
    .with_curve("grip", 2, |_| 0.0)
    .with_curve("fear", 16, move |ph| {
        let t = ph * secs;
        ((t - 0.6) / 0.3).clamp(0.0, 1.0) * ((secs - t) / 0.4).clamp(0.0, 1.0) * 0.7
    })
}

/// The hands held up over the upper body.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    layer(base, HELD_UP_CLIP, &["spine"], HANDS_RAISED)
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

    fn fist_of(pose: &[Xf], s: &Skeleton, bone: &str) -> Vec3 {
        let h = pose[s.bone(bone)];
        h.t + h.r * Vec3::new(0.0, -0.085, 0.0)
    }

    fn clip(s: &Skeleton, name: &str) -> AnimationClip {
        clips(s).into_iter().find(|c| c.name == name).unwrap()
    }

    #[test]
    fn the_hands_are_at_the_purse_at_the_cut() {
        let s = super::super::skeleton();
        for (i, name) in CUT_CLIPS.iter().enumerate() {
            let pose = posed(&s, &clip(&s, name), PURSE_CUT);
            let purse = if i == 1 { PURSE_AT } else { mirror(PURSE_AT) };
            let r = fist_of(&pose, &s, "hand_r");
            let l = fist_of(&pose, &s, "hand_l");
            assert!(
                r.distance(purse) < 0.12,
                "{name} knife hand {r}, purse {purse}"
            );
            assert!(
                l.distance(purse) < 0.14,
                "{name} cupping hand {l}, purse {purse}"
            );
            // Then the purse is at its own belt.
            let pose = posed(&s, &clip(&s, name), PURSE_TUCKED);
            let l = fist_of(&pose, &s, "hand_l");
            assert!(l.y < 1.05 && l.z > -0.2, "{name} tucked at {l}");
        }
    }

    #[test]
    fn caught_the_hands_are_up_by_the_head() {
        let s = super::super::skeleton();
        let pose = posed(&s, &clip(&s, HELD_UP_CLIP), 0.3);
        let head = pose[s.bone("head")].t;
        for bone in ["hand_l", "hand_r"] {
            let h = fist_of(&pose, &s, bone);
            assert!(h.y > head.y - 0.15, "{bone} at {h}, head {head}");
        }
    }
}
