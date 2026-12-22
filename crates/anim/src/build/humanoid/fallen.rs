//! Turning the fallen over, and coming round ([`crate::fallen`] plays the roller's side).
//!
//! * **Rolling a body onto its face.** A body lying on its side (out cold after a choke, or
//!   dead after a knife from behind) can't be dragged by the armpits; rolled onto its face it
//!   can. The roller stands at [`ROLL_FROM`] behind its back (the body's frame, facing the
//!   same way), sets its `roll_from` param (0 [`OUT_COLD_SIDE`], 1 [`DEAD_ON_SIDE`], in
//!   [`ROLL_LIES`] order) and fires `roll_over` ([`ROLL_OVER_SECS`]): down on one knee, a hand on
//!   the top shoulder and one on the hip, a shove that rolls it away onto its face (event
//!   `rolled` at [`ROLLED_AT`]), and up again. With it the game fires `rolled_over` on the
//!   body and, in the same frame, turns the body's root [`ROLLED_TURN`] about up and moves it
//!   [`ROLLED_MOVE`] (its frame before turning, × height / 1.8): the body's clip is made from
//!   there, and it ends lying in [`ROLLED_TO`] (out cold or dead on its face, as after a
//!   knockout), ready for `grabbed_to_drag` or a lift.
//! * **Coming to sitting.** A body out cold on its side or face (in [`SIT_UP_FROM`] order)
//!   comes round on `come_to_sitting` ([`SIT_UP_SECS`]): it pushes itself up, sits, puts a
//!   hand to its head and settles slumped ([`SLUMPED_SITTING`], so `help_up` follows on). The
//!   game sets `slumped` to 1 with the trigger and moves the root [`SIT_UP_MOVE`] (its frame,
//!   × height / 1.8) in the same frame.
//! * Character frame, a 1.8 m body.

use super::market::Waypoint;
use super::takedown::{
    Grip, Hand, Pair, face_down, kneeling, on, pair_clips_rerooted, rerooted, side_lying, turned,
};
use super::wounded::slumped_key;
use super::*;

/// The roller's trigger, its param naming the lying state, and its clips (in
/// [`ROLL_LIES`] order).
pub const ROLL_OVER: &str = "roll_over";
pub const ROLL_FROM_PARAM: &str = "roll_from";
pub const ROLL_OVER_CLIPS: [&str; 2] = ["roll_over_side", "roll_over_dead"];
pub const ROLL_OVER_SECS: f32 = 2.9;
/// The body is on its face (event `rolled`), s.
pub const ROLLED_AT: f32 = 1.9;
/// The body's trigger, the lying states it is rolled from, its clips and states, and the
/// lying states it ends in.
pub const ROLLED_OVER: &str = "rolled_over";
pub const ROLL_LIES: [&str; 2] = [OUT_COLD_SIDE, DEAD_ON_SIDE];
pub const ROLLED_CLIPS: [&str; 2] = ["rolled_side", "rolled_dead"];
pub const ROLLED_TO: [&str; 2] = [OUT_COLD_FRONT, DEAD_FACE_DOWN];
/// Where the roller stands, the body's frame (m, × height / 1.8), facing the same way:
/// behind the back of one on its left side (head to its left) or right.
pub const ROLL_FROM: [Vec3; 2] = [Vec3::new(-0.1, 0.0, 0.52), Vec3::new(0.1, 0.0, 0.52)];
/// How the game turns (degrees about up, + to the left) and moves (the old frame) the body's
/// root with `rolled_over`: onto its face with the head where it lay, the face-down state's
/// frame.
pub const ROLLED_TURN: [f32; 2] = [90.0, -90.0];
pub const ROLLED_MOVE: [Vec3; 2] = [Vec3::new(0.8, 0.0, -0.1), Vec3::new(-0.8, 0.0, -0.1)];

/// Coming round: the trigger, the lying states it comes from, the clips (and states).
pub const COME_TO_SITTING: &str = "come_to_sitting";
pub const SIT_UP_FROM: [&str; 2] = [OUT_COLD_SIDE, OUT_COLD_FRONT];
pub const SIT_UP_CLIPS: [&str; 2] = ["sit_up_side", "sit_up_front"];
pub const SIT_UP_SECS: f32 = 3.6;
/// The root's move with `come_to_sitting` (its frame, m, × height / 1.8): from the face down
/// it sits back where its chest was.
pub const SIT_UP_MOVE: [Vec3; 2] = [Vec3::ZERO, Vec3::new(0.0, 0.0, -0.62)];

/// The body lying on its side (`side` 0: on its left, the head to its left), its frame.
fn on_side(side: usize, at: f32) -> Key {
    side_lying(side, at, 0.08)
}

/// Rolled onto its face where it lay, the head the same way: the face-down key as the old
/// frame sees it (the root turned and moved back).
fn rolled(side: usize, at: f32) -> Key {
    let m = if side == 0 { 1.0 } else { -1.0 };
    let r = Quat::from_rotation_y(ROLLED_TURN[side].to_radians());
    Key {
        at,
        hips: ROLLED_MOVE[side] + r * KO_LIES_AT,
        pitch: 0.0,
        // Rolled about its own length: on its side, then a quarter turn onto the chest.
        roll: 90.0 * m,
        yaw: 90.0 * m,
        // The hands where the face-down pose has them, held there on the way down.
        plant: [
            Some(ROLLED_MOVE[side] + r * Vec3::new(-0.38, 0.03, -0.78)),
            Some(ROLLED_MOVE[side] + r * Vec3::new(0.38, 0.03, -0.78)),
            None,
            None,
        ],
        ..face_down(at)
    }
}

/// Half over, on its shoulder and chest, the top leg coming over.
fn rolling(side: usize, at: f32) -> Key {
    let m = if side == 0 { 1.0 } else { -1.0 };
    let (a, b) = (on_side(side, at), rolled(side, at));
    let mut k = a.lerp(&b, 0.5);
    k.at = at;
    k.hips = Vec3::new(0.0, 0.22, -0.02);
    k.roll = 91.0 * m;
    k.yaw = 48.0 * m;
    // The hands on the ground before the chest as it goes over.
    let flip = |v: Vec3| Vec3::new(v.x * m, v.y, v.z);
    let mut plant = [None; 4];
    plant[side] = Some(flip(Vec3::new(-0.42, 0.07, -0.26)));
    plant[1 - side] = Some(flip(Vec3::new(-0.2, 0.09, -0.32)));
    k.plant = plant;
    // The arms in along the sides as it goes over.
    k.arm = [Arm {
        flex: 24.0,
        abduct: -4.0,
        elbow: 20.0,
        ..Arm::HANG
    }; 2];
    k
}

/// On the body's top shoulder blade (the body's frame as at rest: its right for one on its
/// left side), the palm into the back, the fingers over the top.
fn shoulder(s: &Skeleton, v: &[Xf], side: usize) -> (Vec3, Vec3, Vec3) {
    let x = if side == 0 { 1.0 } else { -1.0 };
    (
        on(s, v, "chest", Vec3::new(0.14 * x, 0.14, 0.12)),
        turned(s, v, "chest", Vec3::new(x, 0.0, -0.3)),
        turned(s, v, "chest", Vec3::NEG_Z),
    )
}

/// On the top hip, the palm into the back of it.
fn hip(s: &Skeleton, v: &[Xf], side: usize) -> (Vec3, Vec3, Vec3) {
    let x = if side == 0 { 1.0 } else { -1.0 };
    (
        on(s, v, "hips", Vec3::new(0.12 * x, 0.0, 0.1)),
        turned(s, v, "hips", Vec3::new(x, 0.0, -0.3)),
        turned(s, v, "hips", Vec3::NEG_Z),
    )
}

// For one on its left side (head to the roller's left): the roller's left hand on the
// shoulder, its right on the hip; mirrored for one on its right.
fn shoulder_0(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    shoulder(s, v, 0)
}
fn hip_0(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    hip(s, v, 0)
}
fn shoulder_1(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    shoulder(s, v, 1)
}
fn hip_1(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    hip(s, v, 1)
}

/// The roller kneeling, leant over the body (`lean` 0..1: reaching, shoving).
fn leaning(side: usize, at: f32, lean: f32, effort: f32) -> Key {
    let m = if side == 0 { 1.0 } else { -1.0 };
    let k = kneeling(at, effort);
    Key {
        hips: Vec3::new(0.06 * m, 0.48 - 0.04 * lean, -0.06 - 0.1 * lean),
        pitch: -34.0 - 10.0 * lean,
        roll: -3.0 * m,
        spine: [
            -16.0 - 6.0 * lean,
            -14.0 - 6.0 * lean,
            -10.0 - 4.0 * lean,
            8.0,
        ],
        ..k
    }
}

/// Rolling the body on its `side` over onto its face.
fn roll(side: usize) -> Pair {
    let secs = ROLL_OVER_SECS;
    let ph = |t: f32| t / secs;
    let attacker = vec![
        Key {
            at: 0.0,
            ..Key::STAND
        },
        kneeling(ph(0.7), 0.3),
        leaning(side, ph(1.0), 0.0, 0.5),
        leaning(side, ph(ROLLED_AT), 1.0, 0.9),
        leaning(side, ph(ROLLED_AT + 0.25), 0.6, 0.4),
        kneeling(ph(2.4), 0.3),
        Key {
            at: 1.0,
            ..Key::STAND
        },
    ];
    let victim = vec![
        on_side(side, 0.0),
        on_side(side, ph(1.05)),
        rolling(side, ph(1.5)),
        rolled(side, ph(ROLLED_AT)),
        rolled(side, 1.0),
    ];
    let hand = |grip: Grip, elbow: Vec3| Hand {
        own: None::<Vec<Waypoint>>,
        grip: Some(grip),
        hold: vec![
            (0.75, 0.0),
            (1.0, 1.0),
            (ROLLED_AT, 1.0),
            (ROLLED_AT + 0.3, 0.0),
        ],
        elbow,
    };
    let (shoulder_hand, hip_hand) = if side == 0 {
        (
            hand(shoulder_0, Vec3::new(-1.0, 0.2, 0.3)),
            hand(hip_0, Vec3::new(1.0, 0.2, 0.3)),
        )
    } else {
        (
            hand(shoulder_1, Vec3::new(1.0, 0.2, 0.3)),
            hand(hip_1, Vec3::new(-1.0, 0.2, 0.3)),
        )
    };
    // The shoulder is to the head's side: the roller's left hand for one on its left side.
    let attacker_hands = if side == 0 {
        [shoulder_hand, hip_hand]
    } else {
        [hip_hand, shoulder_hand]
    };
    Pair {
        secs,
        attacker,
        victim,
        attacker_hands,
        victim_hands: [Hand::free(), Hand::free()],
        attacker_floor: vec![],
        victim_floor: vec![(0.0, 1.0)],
        events: vec![(ROLLED_AT, "rolled")],
        victim_at: (0.0, -ROLL_FROM[side]),
    }
}

/// Up on the elbow from lying on the left side.
fn on_elbow(at: f32) -> Key {
    Key {
        hips: Vec3::new(0.0, 0.14, 0.1),
        roll: 58.0,
        pitch: 4.0,
        spine: [-4.0, -6.0, -10.0, -12.0],
        plant: [
            Some(Vec3::new(-0.36, 0.05, -0.12)),
            Some(Vec3::new(-0.2, 0.08, -0.26)),
            Some(Vec3::new(0.7, 0.07, -0.16)),
            Some(Vec3::new(0.58, 0.1, -0.3)),
        ],
        knee: [Vec3::new(0.0, 0.3, -1.0); 2],
        ..on_side(0, at)
    }
}

/// Pushed up on the left hand onto the left hip, the knees drawn up ahead.
fn on_hip(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.13, 0.14),
        pitch: 12.0,
        yaw: 4.0,
        roll: 22.0,
        spine: [-8.0, -10.0, -12.0, -18.0],
        turn: [0.0; 4],
        tilt: [0.0; 4],
        arm: [Arm {
            flex: 10.0,
            elbow: 20.0,
            ..Arm::HANG
        }; 2],
        leg: [[70.0, 16.0, 100.0, 10.0], [86.0, 20.0, 110.0, 10.0]],
        plant: [
            Some(Vec3::new(-0.32, 0.05, 0.08)),
            Some(Vec3::new(-0.12, 0.07, -0.2)),
            Some(Vec3::new(-0.1, 0.08, -0.52)),
            Some(Vec3::new(0.12, 0.08, -0.46)),
        ],
        knee: [Vec3::new(-0.3, 1.0, -0.4), Vec3::new(0.2, 1.0, -0.5)],
        elbow: Key::ELBOWS_BACK,
        effort: 0.5,
    }
}

/// Sitting, the right hand to the forehead, the head bowed into it.
fn hand_to_head(at: f32, by: Vec3) -> Key {
    let k = sat(at, by);
    let hips = k.hips;
    let mut plant = k.plant;
    plant[1] = Some(hips + Vec3::new(0.04, 0.62, -0.25));
    Key {
        hips,
        pitch: 6.0,
        yaw: 0.0,
        roll: -2.0,
        spine: [-12.0, -12.0, -14.0, -26.0],
        plant,
        elbow: [Key::ELBOWS_BACK[0], Vec3::new(1.0, -0.3, -0.2)],
        effort: 0.5,
        ..k
    }
}

/// Slumped where it sat up: the slumped key as this frame sees it (before the root moves).
fn sat(at: f32, by: Vec3) -> Key {
    // As the slumped loop starts: the breath all the way out.
    let mut k = slumped_key(at, -1.0);
    k.hips += by;
    for p in k.plant.iter_mut().flatten() {
        *p += by;
    }
    k
}

/// From the left side: up on the elbow, onto the hip, sitting with a hand to the head, then
/// slumped.
fn sit_up_side() -> Vec<Key> {
    let secs = SIT_UP_SECS;
    let ph = |t: f32| t / secs;
    let by = SIT_UP_MOVE[0];
    // The feet held where they lie while the hips come up.
    let still = Key {
        plant: [
            Some(Vec3::new(-0.52, 0.06, -0.28)),
            Some(Vec3::new(-0.28, 0.065, -0.22)),
            Some(Vec3::new(0.8, 0.07, -0.09)),
            Some(Vec3::new(0.65, 0.18, -0.19)),
        ],
        ..on_side(0, ph(0.4))
    };
    vec![
        on_side(0, 0.0),
        still,
        on_elbow(ph(1.0)),
        on_hip(ph(1.7)),
        hand_to_head(ph(2.3), by),
        hand_to_head(ph(2.9), by),
        sat(1.0, by),
    ]
}

/// Pressed up on the hands from the face, the hips still down.
fn pressed_up(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.15, -0.78),
        pitch: -66.0,
        spine: [-6.0, -8.0, -10.0, 6.0],
        arm: [Arm {
            flex: 40.0,
            elbow: 20.0,
            ..Arm::HANG
        }; 2],
        plant: [
            Some(Vec3::new(-0.24, 0.05, -1.22)),
            Some(Vec3::new(0.24, 0.05, -1.22)),
            Some(Vec3::new(-0.16, 0.1, 0.12)),
            Some(Vec3::new(0.18, 0.1, 0.11)),
        ],
        knee: [Vec3::new(0.0, -0.4, -1.0); 2],
        elbow: Key::ELBOWS_BACK,
        effort: 0.6,
        ..face_down(at)
    }
}

/// On hands and knees.
fn all_fours(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.5, -0.62),
        pitch: -78.0,
        yaw: 0.0,
        roll: 0.0,
        spine: [-4.0, -4.0, -6.0, 10.0],
        turn: [0.0; 4],
        tilt: [0.0; 4],
        arm: [Arm {
            flex: 80.0,
            elbow: 6.0,
            ..Arm::HANG
        }; 2],
        leg: [[84.0, 4.0, 96.0, -30.0], [84.0, 4.0, 96.0, -30.0]],
        plant: [
            Some(Vec3::new(-0.22, 0.05, -1.14)),
            Some(Vec3::new(0.22, 0.05, -1.14)),
            Some(Vec3::new(-0.13, 0.1, -0.2)),
            Some(Vec3::new(0.13, 0.1, -0.2)),
        ],
        knee: [Vec3::new(0.0, -0.15, -1.0); 2],
        elbow: Key::ELBOWS_BACK,
        effort: 0.6,
    }
}

/// Sat back down onto the left hip beside the heels, the left hand planted.
fn side_sit(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(-0.14, 0.14, -0.4),
        pitch: 8.0,
        yaw: -10.0,
        roll: 16.0,
        spine: [-8.0, -8.0, -10.0, -14.0],
        turn: [0.0; 4],
        tilt: [0.0; 4],
        arm: [Arm {
            flex: 14.0,
            elbow: 20.0,
            ..Arm::HANG
        }; 2],
        leg: [[60.0, -10.0, 120.0, 10.0], [70.0, -14.0, 120.0, 10.0]],
        plant: [
            Some(Vec3::new(-0.44, 0.05, -0.42)),
            Some(Vec3::new(0.02, 0.07, -0.72)),
            Some(Vec3::new(0.24, 0.08, -0.3)),
            Some(Vec3::new(0.36, 0.08, -0.56)),
        ],
        knee: [Vec3::new(-0.2, 1.0, -1.0), Vec3::new(-0.2, 1.0, -1.0)],
        elbow: Key::ELBOWS_BACK,
        effort: 0.5,
    }
}

/// From the face: pressed up, onto hands and knees, sat back onto the hip, the legs out,
/// a hand to the head, slumped.
fn sit_up_front() -> Vec<Key> {
    let secs = SIT_UP_SECS;
    let ph = |t: f32| t / secs;
    let by = SIT_UP_MOVE[1];
    // The hands held where they lie as they start to press.
    let still = Key {
        plant: [
            Some(Vec3::new(-0.38, 0.03, -0.78)),
            Some(Vec3::new(0.38, 0.03, -0.78)),
            None,
            None,
        ],
        ..face_down(ph(0.3))
    };
    vec![
        face_down(0.0),
        still,
        pressed_up(ph(0.85)),
        // The hips up and the knees drawn in under.
        Key {
            hips: Vec3::new(0.0, 0.3, -0.72),
            pitch: -72.0,
            plant: [
                Some(Vec3::new(-0.23, 0.05, -1.18)),
                Some(Vec3::new(0.23, 0.05, -1.18)),
                Some(Vec3::new(-0.15, 0.09, 0.09)),
                Some(Vec3::new(0.16, 0.09, 0.08)),
            ],
            ..all_fours(ph(1.15))
        },
        Key {
            hips: Vec3::new(0.0, 0.44, -0.66),
            pitch: -76.0,
            plant: [
                Some(Vec3::new(-0.22, 0.05, -1.15)),
                Some(Vec3::new(0.22, 0.05, -1.15)),
                Some(Vec3::new(-0.14, 0.1, -0.06)),
                Some(Vec3::new(0.14, 0.1, -0.06)),
            ],
            ..all_fours(ph(1.32))
        },
        all_fours(ph(1.5)),
        // Sat back on the heels, the hands off the ground.
        Key {
            hips: Vec3::new(-0.03, 0.4, -0.36),
            pitch: -10.0,
            spine: [-6.0, -6.0, -8.0, -6.0],
            arm: [Arm {
                flex: 24.0,
                elbow: 30.0,
                ..Arm::HANG
            }; 2],
            plant: [
                None,
                None,
                Some(Vec3::new(-0.13, 0.1, -0.28)),
                Some(Vec3::new(0.13, 0.1, -0.28)),
            ],
            knee: [Vec3::new(0.0, 0.3, -1.0); 2],
            ..all_fours(ph(1.8))
        },
        side_sit(ph(2.15)),
        hand_to_head(ph(2.55), by),
        hand_to_head(ph(3.0), by),
        sat(1.0, by),
    ]
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let mut out = Vec::new();
    for side in 0..2 {
        out.extend(pair_clips_rerooted(
            s,
            &roll(side),
            ROLL_OVER_CLIPS[side],
            ROLLED_CLIPS[side],
            (ROLLED_TURN[side], ROLLED_MOVE[side]),
        ));
    }
    for (i, keys) in [sit_up_side(), sit_up_front()].into_iter().enumerate() {
        let by = SIT_UP_MOVE[i];
        let samples = (SIT_UP_SECS * 30.0) as usize + 1;
        let effort = keys.clone();
        out.push(
            AnimationClip::from_fn(SIT_UP_CLIPS[i], SIT_UP_SECS, samples, false, move |ph| {
                rerooted(s, Key::sample(s, &keys, ph).1, (0.0, by))
            })
            .with_curve("effort", samples, move |ph| {
                Key::sample(s, &effort, ph).0.effort
            })
            .with_curve("floor", 2, |_| 1.0),
        );
    }
    out
}

pub(super) fn states() -> Vec<StateDef> {
    let state = |name: &str| StateDef {
        name: name.into(),
        node: NodeDef::one_shot(name),
        speed: 1.0,
        speed_param: None,
    };
    ROLLED_CLIPS
        .iter()
        .chain(SIT_UP_CLIPS.iter())
        .map(|n| state(n))
        .collect()
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    let mut v = vec![];
    for i in 0..2 {
        v.extend([
            TransitionDef::new(
                ROLL_LIES[i],
                ROLLED_CLIPS[i],
                Condition::trigger(ROLLED_OVER),
                0.0,
            ),
            TransitionDef::new(ROLLED_CLIPS[i], ROLLED_TO[i], Condition::Finished, 0.0),
            TransitionDef::new(
                SIT_UP_FROM[i],
                SIT_UP_CLIPS[i],
                Condition::trigger(COME_TO_SITTING),
                0.0,
            ),
            TransitionDef::new(SIT_UP_CLIPS[i], SLUMPED_SITTING, Condition::Finished, 0.0),
        ]);
    }
    v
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

    fn lying(s: &Skeleton, name: &str) -> Vec<Xf> {
        super::super::clips(s)
            .into_iter()
            .find(|c| c.name == name)
            .map(|c| posed(s, &c, 0.0))
            .unwrap()
    }

    /// `m` (a pose in the root's frame) seen from the frame before the root turned `turn` and
    /// moved `by`.
    fn unrooted(mut m: Vec<Xf>, turn: f32, by: Vec3) -> Vec<Xf> {
        let r = Quat::from_rotation_y(turn.to_radians());
        for x in &mut m {
            x.t = r * x.t + by;
            x.r = r * x.r;
        }
        m
    }

    const BONES: [&str; 8] = [
        "hips",
        "head",
        "hand_l",
        "hand_r",
        "foot_l",
        "foot_r",
        "chest",
        "lower_leg_l",
    ];

    #[test]
    fn the_body_rolls_from_its_side_onto_its_face() {
        let s = super::super::skeleton();
        for side in 0..2 {
            let c = clip(&s, ROLLED_CLIPS[side]);
            let (turn, by) = (ROLLED_TURN[side], ROLLED_MOVE[side]);
            // Starts as it lay (before the root moved), ends as it lies on its face.
            let start = unrooted(posed(&s, &c, 0.0), turn, by);
            let from = lying(&s, ROLL_LIES[side]);
            let end = posed(&s, &c, ROLL_OVER_SECS);
            let to = lying(&s, ROLLED_TO[side]);
            for b in BONES {
                let (p, q) = (start[s.bone(b)].t, from[s.bone(b)].t);
                assert!(p.distance(q) < 0.03, "side {side} start {b} {p} vs {q}");
                let (p, q) = (end[s.bone(b)].t, to[s.bone(b)].t);
                assert!(p.distance(q) < 0.03, "side {side} end {b} {p} vs {q}");
            }
            // Never into the ground on the way.
            for i in 0..=30 {
                let t = ROLL_OVER_SECS * i as f32 / 30.0;
                let m = posed(&s, &c, t);
                for b in BONES {
                    let y = m[s.bone(b)].t.y;
                    assert!(y > 0.0, "side {side} at {t}: {b} at {y}");
                }
            }
        }
    }

    #[test]
    fn the_hands_shove_the_shoulder_and_hip() {
        let s = super::super::skeleton();
        for side in 0..2 {
            let a = clip(&s, ROLL_OVER_CLIPS[side]);
            let v = clip(&s, ROLLED_CLIPS[side]);
            let (turn, by) = (ROLLED_TURN[side], ROLLED_MOVE[side]);
            for t in [1.0, 1.45, ROLLED_AT] {
                let roller = posed(&s, &a, t);
                // The body in the roller's frame.
                let body: Vec<Xf> = unrooted(posed(&s, &v, t), turn, by)
                    .into_iter()
                    .map(|mut x| {
                        x.t -= ROLL_FROM[side];
                        x
                    })
                    .collect();
                let (l, r) = if side == 0 {
                    (shoulder(&s, &body, 0).0, hip(&s, &body, 0).0)
                } else {
                    (hip(&s, &body, 1).0, shoulder(&s, &body, 1).0)
                };
                for (h, want) in [("hand_l", l), ("hand_r", r)] {
                    let got = roller[s.bone(h)].t;
                    assert!(
                        got.distance(want) < 0.05,
                        "side {side} at {t}: {h} {got} vs {want}"
                    );
                }
            }
        }
    }

    #[test]
    fn coming_round_ends_slumped() {
        let s = super::super::skeleton();
        let slumped = lying(&s, SLUMPED_SITTING);
        for i in 0..2 {
            let c = clip(&s, SIT_UP_CLIPS[i]);
            let start = unrooted(posed(&s, &c, 0.0), 0.0, SIT_UP_MOVE[i]);
            let from = lying(&s, SIT_UP_FROM[i]);
            let end = posed(&s, &c, SIT_UP_SECS);
            for b in BONES {
                let (p, q) = (start[s.bone(b)].t, from[s.bone(b)].t);
                assert!(p.distance(q) < 0.03, "{i} start {b} {p} vs {q}");
                let (p, q) = (end[s.bone(b)].t, slumped[s.bone(b)].t);
                assert!(p.distance(q) < 0.04, "{i} end {b} {p} vs {q}");
            }
            for k in 0..=36 {
                let t = SIT_UP_SECS * k as f32 / 36.0;
                let m = posed(&s, &c, t);
                for b in BONES {
                    let y = m[s.bone(b)].t.y;
                    assert!(y > 0.0, "{i} at {t}: {b} at {y}");
                }
            }
            // The hand at the head on the way.
            let m = posed(&s, &c, 2.7);
            let d = m[s.bone("hand_r")].t.distance(m[s.bone("head")].t);
            assert!(d < 0.2, "{i}: the hand {d} from the head");
        }
    }
}
