//! Cutting a captive free ([`crate::cut_free`] plays the rescuer's side and unties the
//! rope). Paired clips made like [`super::takedown`]'s, each hand solved onto the other body
//! as it is posed.
//!
//! * The captive stands with its wrists tied behind it (`wrists_bound` 1, walking or standing
//!   in `move`). Stand the rescuer at [`CUTTER_AT`] in the captive's frame (behind it and a
//!   little to its right, facing the same way) and fire `cut_rope` on the rescuer
//!   ([`FREE_SECS`], played over its body, the dagger out) and `cut_free` on the captive in
//!   the same frame. The captive looks round over its shoulder; the rescuer takes the rope
//!   at its left wrist and saws through it between the wrists (event `cut` at
//!   [`CUT_THROUGH_AT`]: the captive's `wrists_bound` goes to 0 and the rope is gone, the
//!   rescuer puts the dagger away at [`KNIFE_AWAY_AT`]). The captive's arms spring apart; it
//!   brings them round, rubs the rope marks on its right wrist, shakes its hands out and
//!   stands free.
//! * Neither root moves; both end standing. Character frame, a 1.8 m body.

use super::escort::{STOOD_TIED_ARM, Target, tied_standing};
use super::market::Waypoint;
use super::merry::HandGoal;
use super::takedown::{Grip, Hand, Pair, braced, eased_at, hand, pair_clips_rerooted, turned};
use super::water::{hand_along, with_hands};
use super::*;

pub const CUT_ROPE: &str = "cut_rope";
pub const CUT_FREE: &str = "cut_free";
pub const FREE_SECS: f32 = 6.6;
/// The rope parts (event `cut`), s.
pub const CUT_THROUGH_AT: f32 = 3.4;
/// The rescuer's dagger goes back in its sheath, s.
pub const KNIFE_AWAY_AT: f32 = 4.6;
/// The captive's curve: its rope gone (from [`CUT_THROUGH_AT`]).
pub const WRISTS_CUT: &str = "wrists_cut";
/// Where the rescuer stands (the captive's frame, m, × height / 1.8), facing the same way.
pub const CUTTER_AT: Vec3 = Vec3::new(0.16, 0.0, 0.5);

/// When the rescuer saws, s.
const SAW: (f32, f32) = (1.7, CUT_THROUGH_AT);

fn captive_keys() -> Vec<Key> {
    let ph = |t: f32| t / FREE_SECS;
    // Looking round over the right shoulder.
    let looking = |at: f32, w: f32| Key {
        turn: [0.0, 4.0 * w, 10.0 * w, 30.0 * w],
        tilt: [0.0, 0.0, 0.0, 4.0 * w],
        ..tied_standing(at)
    };
    let free = |at: f32, arm: Arm, spine: [f32; 4], effort: f32| Key {
        at,
        arm: [arm; 2],
        spine,
        effort,
        ..Key::STAND
    };
    let round = Arm {
        flex: 40.0,
        abduct: -14.0,
        twist: -20.0,
        elbow: 85.0,
        ..Arm::HANG
    };
    vec![
        tied_standing(0.0),
        looking(ph(0.9), 1.0),
        looking(ph(2.6), 0.8),
        // Straining at the rope as it goes.
        Key {
            effort: 0.7,
            ..looking(ph(CUT_THROUGH_AT - 0.1), 0.5)
        },
        // The arms spring apart.
        free(
            ph(CUT_THROUGH_AT + 0.3),
            Arm {
                flex: -12.0,
                abduct: 18.0,
                elbow: 30.0,
                ..STOOD_TIED_ARM
            },
            [-2.0, 0.0, 2.0, 2.0],
            0.4,
        ),
        // Brought round in front, rubbing the right wrist.
        free(
            ph(CUT_THROUGH_AT + 0.9),
            round,
            [2.0, 2.0, -4.0, -20.0],
            0.2,
        ),
        free(ph(5.6), round, [2.0, 2.0, -4.0, -22.0], 0.2),
        // Shaken out.
        free(
            ph(6.1),
            Arm {
                flex: 14.0,
                elbow: 30.0,
                ..Arm::HANG
            },
            [0.0, 0.0, 2.0, 4.0],
            0.1,
        ),
        Key {
            at: 1.0,
            ..Key::STAND
        },
    ]
}

/// The rubbing: the right hand held out palm down, the left round its wrist, working up and
/// down it (the captive's frame, m).
fn rubbing() -> [Vec<Waypoint>; 2] {
    let right_at = Vec3::new(0.05, 1.08, -0.3);
    let right = vec![
        hand(
            CUT_THROUGH_AT + 1.0,
            right_at,
            Vec3::new(-0.3, 0.0, -1.0),
            Vec3::NEG_Y,
        ),
        hand(
            5.6,
            right_at + Vec3::new(0.0, 0.01, 0.0),
            Vec3::new(-0.3, 0.0, -1.0),
            Vec3::NEG_Y,
        ),
    ];
    let mut left = vec![];
    let mut t = CUT_THROUGH_AT + 1.0;
    let mut up = true;
    while t <= 5.6 {
        let along = if up { 0.03 } else { -0.03 };
        left.push(hand(
            t,
            Vec3::new(0.0, 1.11, -0.18 + along),
            Vec3::new(1.0, -0.2, -0.1),
            Vec3::new(0.2, -1.0, 0.0),
        ));
        t += 0.35;
        up = !up;
    }
    [left, right]
}

fn rescuer_keys() -> Vec<Key> {
    let ph = |t: f32| t / FREE_SECS;
    let feet = [
        Vec3::new(-0.13, 0.074, -0.03),
        Vec3::new(0.13, 0.074, -0.01),
    ];
    let leaning = |at: f32, pitch: f32, effort: f32| Key {
        leg: [
            [10.0, 4.0, 18.0, -pitch * 1.3],
            [-2.0, 4.0, 16.0, -pitch * 1.3],
        ],
        ..braced(at, Vec3::new(0.0, 0.93, 0.05), pitch, 0.0, feet, effort)
    };
    vec![
        Key {
            at: 0.0,
            ..Key::STAND
        },
        leaning(ph(0.9), -14.0, 0.3),
        leaning(ph(SAW.0), -16.0, 0.5),
        leaning(ph(CUT_THROUGH_AT), -18.0, 0.8),
        leaning(ph(CUT_THROUGH_AT + 0.4), -8.0, 0.3),
        Key {
            at: ph(KNIFE_AWAY_AT + 0.4),
            ..Key::STAND
        },
        Key {
            at: 1.0,
            ..Key::STAND
        },
    ]
}

/// The crossed wrists, the way across them (the captive's left) and back from them.
fn wrists(s: &Skeleton, m: &[Xf]) -> (Vec3, Vec3, Vec3) {
    let l = super::takedown::on(s, m, HAND[0], Vec3::new(0.0, 0.03, 0.0));
    let r = super::takedown::on(s, m, HAND[1], Vec3::new(0.0, 0.03, 0.0));
    (
        (l + r) * 0.5,
        turned(s, m, "hips", Vec3::NEG_X),
        turned(s, m, "hips", Vec3::Z),
    )
}

/// The rescuer's left hand: the rope round the captive's left wrist, from behind.
fn left(s: &Skeleton, m: &[Xf], _t: f32) -> Target {
    let (c, left, back) = wrists(s, m);
    let fingers = turned(s, m, "hips", Vec3::NEG_Y);
    (
        c + left * 0.05 + back * 0.06 - fingers * 0.04,
        fingers,
        -back,
    )
}

/// The right fist round the dagger, its blade along the rope between the wrists (pointing to
/// the captive's left), sawing.
fn right(s: &Skeleton, m: &[Xf], t: f32) -> Target {
    let (c, left, back) = wrists(s, m);
    let saw = if (SAW.0..SAW.1).contains(&t) {
        ((t - SAW.0) * std::f32::consts::TAU * 2.6).sin() * 0.035
    } else {
        0.0
    };
    let d = (left - Vec3::Y * 0.25).normalize();
    let palm = (-back - d * d.dot(-back)).normalize();
    let fingers = palm.cross(d);
    // The middle of the blade on the rope, just right of the wrists.
    let contact = c - left * 0.03 + back * 0.03 + d * saw;
    let k = super::body_scale(s);
    (contact - (d * 0.1 + fingers * 0.085) * k, fingers, palm)
}

fn pair() -> Pair {
    Pair {
        secs: FREE_SECS,
        attacker: rescuer_keys(),
        victim: captive_keys(),
        attacker_hands: [
            Hand {
                own: None,
                grip: Some(left as Grip),
                hold: vec![(0.7, 0.0), (1.3, 1.0), (3.6, 1.0), (4.0, 0.0)],
                elbow: Vec3::new(-0.7, -0.6, 0.3),
            },
            Hand {
                own: None,
                grip: Some(right as Grip),
                hold: vec![(0.8, 0.0), (1.5, 1.0), (3.5, 1.0), (4.1, 0.0)],
                elbow: Vec3::new(0.7, -0.6, 0.3),
            },
        ],
        victim_hands: [Hand::free(), Hand::free()],
        attacker_floor: vec![(0.0, 0.0)],
        victim_floor: vec![(0.0, 0.0)],
        events: vec![(CUT_THROUGH_AT, "cut")],
        victim_at: (0.0, -CUTTER_AT),
    }
}

/// How far the captive's hands are on [`rubbing`]'s way (s, 0..1).
const RUB_HOLD: [(f32, f32); 4] = [
    (CUT_THROUGH_AT + 0.4, 0.0),
    (CUT_THROUGH_AT + 1.0, 1.0),
    (5.6, 1.0),
    (6.0, 0.0),
];

/// The captive's side: its keys, its hands eased onto the rubbing after the cut (its hands
/// touch nothing of the rescuer's, so it is made here rather than by the pair).
fn captive_clip(s: &Skeleton) -> AnimationClip {
    let keys = captive_keys();
    let effort = keys.clone();
    let paths = rubbing();
    let k = body_scale(s);
    let samples = (FREE_SECS * 30.0) as usize + 1;
    AnimationClip::from_fn(CUT_FREE, FREE_SECS, samples, false, move |ph| {
        let t = ph * FREE_SECS;
        let pose = Key::sample(s, &keys, ph).1;
        let w = eased_at(t, &RUB_HOLD);
        if w <= 0.0 {
            return pose;
        }
        with_hands(s, pose, |own| {
            [0, 1].map(|side| {
                let h = own[s.bone(HAND[side])];
                let palm = if side == 0 { Vec3::X } else { Vec3::NEG_X };
                let (wrist, fingers, palm_to) = hand_along(&paths[side], t);
                Some(HandGoal {
                    wrist: h.t.lerp(wrist * k, w),
                    fingers: (h.r * Vec3::NEG_Y).lerp(fingers, w).normalize_or(fingers),
                    palm: (h.r * palm).lerp(palm_to, w).normalize_or(palm_to),
                    elbow: Vec3::new(if side == 0 { -0.6 } else { 0.6 }, -1.0, 0.3).normalize(),
                })
            })
        })
    })
    .with_curve("effort", samples, move |ph| {
        Key::sample(s, &effort, ph).0.effort
    })
    .with_curve("floor", 2, |_| 0.0)
    .with_event(CUT_THROUGH_AT / FREE_SECS, "cut", Some("head"))
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let [rescuer, _] = pair_clips_rerooted(s, &pair(), CUT_ROPE, CUT_FREE, (0.0, Vec3::ZERO));
    vec![
        rescuer,
        super::first_aid::window(
            captive_clip(s),
            WRISTS_CUT,
            FREE_SECS,
            (CUT_THROUGH_AT, FREE_SECS + 1.0),
        ),
    ]
}

pub(super) fn states() -> Vec<StateDef> {
    vec![StateDef {
        name: CUT_FREE.into(),
        node: NodeDef::one_shot(CUT_FREE),
        speed: 1.0,
        speed_param: None,
    }]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    vec![
        TransitionDef::new("move", CUT_FREE, Condition::trigger(CUT_FREE), 0.2),
        TransitionDef::new(CUT_FREE, "move", Condition::Finished, 0.2),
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
        super::super::clips(s)
            .into_iter()
            .find(|c| c.name == name)
            .unwrap()
    }

    fn lowest(m: &[Xf]) -> f32 {
        m.iter().map(|x| x.t.y).fold(f32::MAX, f32::min)
    }

    #[test]
    fn the_rope_is_held_and_sawn_through_and_the_wrists_rubbed() {
        let s = super::super::skeleton();
        let (rescuer, captive) = (clip(&s, CUT_ROPE), clip(&s, CUT_FREE));
        let tied = posed(&s, &clip(&s, TIED_WALK_CLIP), 0.0);
        let start = posed(&s, &captive, 0.0);
        let end = posed(&s, &captive, FREE_SECS);
        let stand = Key::sample(&s, &[Key::STAND], 0.0).1;
        let stand = super::super::takedown::model_of(&s, &stand);
        let mut off = vec![];
        for b in ["hips", "head", "hand_l", "hand_r", "foot_l"] {
            let i = s.bone(b);
            if start[i].t.distance(tied[i].t) >= 0.03 {
                off.push(format!(
                    "{b} at the start: {} for {}",
                    start[i].t, tied[i].t
                ));
            }
            if end[i].t.distance(stand[i].t) >= 0.03 {
                off.push(format!("{b} at the end: {} for {}", end[i].t, stand[i].t));
            }
        }
        assert!(off.is_empty(), "{off:#?}");
        let mut misses = vec![];
        for t in [1.4, 2.0, 2.5, 3.0, 3.3] {
            let b = posed(&s, &captive, t);
            let m = posed(&s, &rescuer, t);
            for (side, grip) in [(0, left as Grip), (1, right as Grip)] {
                let (want, ..) = grip(&s, &b, t);
                let got = m[s.bone(HAND[side])].t + CUTTER_AT;
                if got.distance(want) >= 0.08 {
                    misses.push(format!("hand {side} at {t}: {got} for {want}"));
                }
            }
        }
        assert!(misses.is_empty(), "{misses:#?}");
        // Rubbing: the left hand at the right wrist, in front.
        for t in [4.6, 5.0, 5.4] {
            let m = posed(&s, &captive, t);
            let (l, r) = (m[s.bone("hand_l")].t, m[s.bone("hand_r")].t);
            assert!(l.distance(r) < 0.16 && l.z < -0.1, "at {t}: {l} {r}");
        }
        for i in 0..=(FREE_SECS * 10.0) as usize {
            let t = i as f32 * 0.1;
            for c in [&captive, &rescuer] {
                let low = lowest(&posed(&s, c, t));
                assert!(low > -0.02, "{} at {t}: {low}", c.name);
            }
        }
    }
}
