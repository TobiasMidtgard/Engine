//! Sitting round a fire ([`crate::camp`] eases and plays these): down onto the ground and up
//! again, sitting three ways, and two things done sitting by a campfire.
//!
//! * The game raises [`SIT_GROUND`] (0 or 1): the body lowers itself to the ground on the
//!   spot (`sit_to_ground`, [`SIT_TO_GROUND_SECS`]: squats, a hand back to the ground, sits,
//!   crosses its legs) and sits there until it drops, then gets up (`stand_from_ground`,
//!   [`STAND_FROM_GROUND_SECS`]). The root doesn't move: the hips settle [`GROUND_HIPS`]
//!   behind the spot.
//! * [`GROUND_POSE`] (the game's, 0..2) picks how it sits, eased into [`GROUND_POSING`]: 0
//!   cross-legged with the hands on the knees, 1 knees up with the arms round them, 2 leant
//!   back on the hands with the legs out.
//! * Fire [`POKE_FIRE`] (a stick from [`STICK_TAKEN_AT`] to [`STICK_LAID_AT`], its tip stirring
//!   the embers at [`FIRE_AT`]) or [`WARM_HANDS_SEATED`] (both palms held out to the fire) to
//!   play them over the sitting body; they key the trunk, arms and head only.
//! * Fire [`BEG_SEATED`] (cupped hands held up toward someone ahead and to the right,
//!   [`ALMS_AT`], the head raised to them, bobbing twice) or [`BLESS_SEATED`] (the right hand
//!   to the chest and a bow of the head) for someone sitting by a church door or a road;
//!   same upper-body keys.
//! * Character frame, a 1.8 m body.

use super::market::{UPPER, Waypoint};
use super::search::across;
use super::*;

pub const SIT_GROUND: &str = "sit_ground";
pub const GROUND_POSE: &str = "ground_pose";
pub const GROUND_POSING: &str = "ground_posing";
pub const SIT_TO_GROUND: &str = "sit_to_ground";
pub const ON_GROUND: &str = "on_ground";
pub const STAND_FROM_GROUND: &str = "stand_from_ground";
pub const CROSS_LEGGED: &str = "cross_legged";
pub const KNEES_UP: &str = "knees_up";
pub const LEANING_BACK: &str = "leaning_back";
pub const POKE_FIRE: &str = "poke_fire";
pub const WARM_HANDS_SEATED: &str = "warm_hands_seated";
pub const BEG_SEATED: &str = "beg_seated";
pub const BLESS_SEATED: &str = "bless_seated";
pub const CAMP: [&str; 4] = [POKE_FIRE, WARM_HANDS_SEATED, BEG_SEATED, BLESS_SEATED];
pub const SIT_TO_GROUND_SECS: f32 = 2.6;
pub const STAND_FROM_GROUND_SECS: f32 = 2.4;
pub const POKE_FIRE_SECS: f32 = 4.4;
pub const WARM_HANDS_SEATED_SECS: f32 = 4.0;
pub const BEG_SEATED_SECS: f32 = 3.2;
pub const BLESS_SEATED_SECS: f32 = 2.4;
/// Where a seated beggar holds the cupped hands out, toward someone standing ahead and to
/// the right: the middle between the little fingers (m).
pub const ALMS_AT: Vec3 = Vec3::new(0.1, 0.5, -0.42);
/// Where the hips sit on the ground, behind the spot (m).
pub const GROUND_HIPS: Vec3 = Vec3::new(0.0, 0.16, 0.25);
/// The fire's middle ahead of a sitter's spot, on the ground (m).
pub const FIRE_AT: Vec3 = Vec3::new(0.0, 0.0, -0.85);
/// The stick: in the right hand from here to here of [`POKE_FIRE`] (s), and how long.
pub const STICK_TAKEN_AT: f32 = 0.5;
pub const STICK_LAID_AT: f32 = 3.9;
pub const STICK_LENGTH: f32 = 0.95;
const FIST: f32 = 0.085;
/// The stick rests by the right hip, this end in reach.
const STICK_BY: Vec3 = Vec3::new(0.32, 0.04, 0.05);
const FEET: [Vec3; 2] = [Vec3::new(-0.11, 0.07, 0.0), Vec3::new(0.11, 0.07, 0.0)];
const ELBOWS_OUT: [Vec3; 2] = [Vec3::new(-1.0, 0.0, 0.4), Vec3::new(1.0, 0.0, 0.4)];

fn standing(at: f32) -> Key {
    Key {
        at,
        plant: [None, None, Some(FEET[0]), Some(FEET[1])],
        ..Key::STAND
    }
}

/// Cross-legged: each ankle under the other shin, the knees out, the hands on the knees.
fn cross_legged_key(at: f32, breath: f32) -> Key {
    Key {
        at,
        hips: GROUND_HIPS,
        pitch: 10.0,
        spine: [-12.0 - breath, -8.0, 2.0 + breath, -6.0],
        arm: [Arm {
            flex: 30.0,
            elbow: 40.0,
            ..RELAXED
        }; 2],
        leg: [[70.0, 40.0, 130.0, 20.0]; 2],
        plant: [
            Some(Vec3::new(-0.3, 0.2, -0.02)),
            Some(Vec3::new(0.3, 0.2, -0.02)),
            Some(Vec3::new(0.1, 0.085, -0.06)),
            Some(Vec3::new(-0.1, 0.085, -0.12)),
        ],
        knee: [Vec3::new(-1.0, 0.4, -0.4), Vec3::new(1.0, 0.4, -0.4)],
        elbow: ELBOWS_OUT,
        effort: 0.0,
        ..Key::STAND
    }
}

/// Knees up, the feet flat ahead, the arms round the shins and the hands clasped.
fn knees_up_key(at: f32, breath: f32) -> Key {
    Key {
        at,
        hips: GROUND_HIPS + Vec3::new(0.0, 0.0, 0.04),
        pitch: 14.0,
        spine: [-16.0 - breath, -10.0, 2.0 + breath, -4.0],
        arm: [Arm {
            flex: 50.0,
            elbow: 60.0,
            ..RELAXED
        }; 2],
        leg: [[100.0, 8.0, 120.0, 20.0]; 2],
        plant: [
            Some(Vec3::new(0.025, 0.4, -0.2)),
            Some(Vec3::new(-0.025, 0.4, -0.2)),
            Some(Vec3::new(-0.12, 0.07, -0.18)),
            Some(Vec3::new(0.12, 0.07, -0.18)),
        ],
        knee: [Vec3::new(-0.15, 1.0, -0.3), Vec3::new(0.15, 1.0, -0.3)],
        elbow: ELBOWS_OUT,
        effort: 0.0,
        ..Key::STAND
    }
}

/// Leant back on the hands behind, the left leg out, the right knee up.
fn leaning_back_key(at: f32, breath: f32) -> Key {
    Key {
        at,
        hips: GROUND_HIPS + Vec3::new(0.0, -0.01, 0.0),
        pitch: 30.0 + breath,
        spine: [2.0, 0.0, -2.0, -14.0 - breath],
        arm: [Arm {
            flex: -30.0,
            ..RELAXED
        }; 2],
        leg: [[80.0, 6.0, 10.0, 10.0], [80.0, 8.0, 90.0, 10.0]],
        plant: [
            Some(Vec3::new(-0.22, 0.03, 0.56)),
            Some(Vec3::new(0.22, 0.03, 0.56)),
            Some(Vec3::new(-0.12, 0.07, -0.72)),
            Some(Vec3::new(0.15, 0.07, -0.3)),
        ],
        knee: [Vec3::new(0.0, 1.0, -0.1), Vec3::new(0.25, 1.0, -0.2)],
        elbow: Key::ELBOWS_BACK,
        effort: 0.0,
        ..Key::STAND
    }
}

pub(super) fn through(
    s: &Skeleton,
    name: &str,
    secs: f32,
    looping: bool,
    keys: Vec<Key>,
    floor_from: f32,
    floor_to: f32,
) -> AnimationClip {
    let samples = (secs * 30.0) as usize + 1;
    let k2 = keys.clone();
    AnimationClip::from_fn(name, secs, samples, looping, move |ph| {
        Key::sample(s, &keys, ph).1
    })
    .with_curve("effort", samples, move |ph| {
        Key::sample(s, &k2, ph).0.effort
    })
    .with_curve("floor", samples, move |ph| {
        if (floor_from..=floor_to).contains(&ph) {
            1.0
        } else {
            0.0
        }
    })
}

fn sitting(s: &Skeleton, name: &str, key: fn(f32, f32) -> Key) -> AnimationClip {
    through(
        s,
        name,
        4.0,
        true,
        vec![key(0.0, 0.0), key(0.5, 2.0), key(1.0, 0.0)],
        0.0,
        1.0,
    )
}

fn sit_to_ground(s: &Skeleton) -> AnimationClip {
    let squat = Key {
        at: 0.3,
        hips: Vec3::new(0.0, 0.5, 0.12),
        pitch: -34.0,
        spine: [-6.0, -4.0, 2.0, 10.0],
        arm: [Arm {
            flex: 40.0,
            elbow: 30.0,
            ..RELAXED
        }; 2],
        leg: [[100.0, 10.0, 120.0, 44.0]; 2],
        plant: [None, None, Some(FEET[0]), Some(FEET[1])],
        knee: [Vec3::new(-0.2, 0.0, -1.0), Vec3::new(0.2, 0.0, -1.0)],
        effort: 0.6,
        ..Key::STAND
    };
    // The right hand back on the ground, lowering onto it.
    let hand_back = Key {
        at: 0.55,
        hips: Vec3::new(0.0, 0.3, 0.22),
        pitch: -8.0,
        spine: [-8.0, -4.0, 0.0, 4.0],
        plant: [
            None,
            Some(Vec3::new(0.26, 0.03, 0.42)),
            Some(Vec3::new(-0.12, 0.07, -0.08)),
            Some(Vec3::new(0.12, 0.07, -0.08)),
        ],
        elbow: Key::ELBOWS_BACK,
        effort: 0.7,
        ..squat
    };
    let down = Key {
        at: 0.75,
        ..knees_up_key(0.75, 0.0)
    };
    let down = Key {
        plant: [
            None,
            Some(Vec3::new(0.26, 0.03, 0.42)),
            down.plant[2],
            down.plant[3],
        ],
        elbow: Key::ELBOWS_BACK,
        effort: 0.3,
        ..down
    };
    through(
        s,
        SIT_TO_GROUND,
        SIT_TO_GROUND_SECS,
        false,
        vec![
            standing(0.0),
            squat,
            hand_back,
            down,
            cross_legged_key(1.0, 0.0),
        ],
        0.62,
        1.0,
    )
}

fn stand_from_ground(s: &Skeleton) -> AnimationClip {
    let gather = Key {
        at: 0.3,
        plant: [
            None,
            Some(Vec3::new(0.3, 0.03, 0.3)),
            Some(Vec3::new(-0.12, 0.07, -0.1)),
            Some(Vec3::new(0.12, 0.07, -0.1)),
        ],
        elbow: Key::ELBOWS_BACK,
        effort: 0.4,
        ..knees_up_key(0.3, 0.0)
    };
    // Rocked forward over the feet, pushing off the right hand.
    let over = Key {
        at: 0.55,
        hips: Vec3::new(0.0, 0.36, 0.1),
        pitch: -42.0,
        spine: [-8.0, -6.0, 2.0, 14.0],
        arm: [Arm {
            flex: 50.0,
            elbow: 20.0,
            ..RELAXED
        }; 2],
        leg: [[110.0, 10.0, 130.0, 55.0]; 2],
        plant: [
            None,
            Some(Vec3::new(0.22, 0.03, 0.05)),
            Some(FEET[0]),
            Some(FEET[1]),
        ],
        knee: [Vec3::new(-0.2, 0.0, -1.0), Vec3::new(0.2, 0.0, -1.0)],
        elbow: Key::ELBOWS_BACK,
        effort: 0.9,
        ..Key::STAND
    };
    let rising = Key {
        at: 0.8,
        hips: Vec3::new(0.0, 0.72, 0.06),
        pitch: -24.0,
        spine: [-4.0, -2.0, 2.0, 6.0],
        arm: [Arm {
            flex: 20.0,
            elbow: 20.0,
            ..RELAXED
        }; 2],
        leg: [[60.0, 5.0, 70.0, 31.0]; 2],
        plant: [None, None, Some(FEET[0]), Some(FEET[1])],
        effort: 0.6,
        ..over
    };
    through(
        s,
        STAND_FROM_GROUND,
        STAND_FROM_GROUND_SECS,
        false,
        vec![
            cross_legged_key(0.0, 0.0),
            gather,
            over,
            rising,
            standing(1.0),
        ],
        0.0,
        0.45,
    )
}

/// The right fist round the stick, its tip at `tip`, the stick down along `toward` (from the
/// hand to the tip).
fn stick(t: f32, tip: Vec3, toward: Vec3) -> Waypoint {
    let along = toward.normalize();
    let palm = across(Vec3::NEG_X, along);
    let f = palm.cross(along);
    (t, tip - along * (STICK_LENGTH - 0.1) - f * FIST, f, palm)
}

/// A clip over the cross-legged trunk, keying the trunk, arms and head only.
fn over_sitting(
    s: &Skeleton,
    name: &str,
    secs: f32,
    keys: Vec<Key>,
    paths: [Option<Vec<Waypoint>>; 2],
) -> AnimationClip {
    super::market::reach(
        s,
        name,
        secs,
        false,
        keys,
        paths,
        [Vec3::new(-0.7, -1.0, 0.2), Vec3::new(0.7, -1.0, 0.2)],
        &UPPER,
    )
}

/// Where a hand rests on its knee, cross-legged.
fn on_knee(t: f32, side: f32) -> Waypoint {
    let f = Vec3::new(0.3 * side, -0.3, -1.0).normalize();
    (
        t,
        Vec3::new(0.3 * side, 0.2, -0.02),
        f,
        across(Vec3::NEG_Y, f),
    )
}

fn poke_fire(s: &Skeleton) -> AnimationClip {
    let secs = POKE_FIRE_SECS;
    let k = |t: f32| t / secs;
    let ember = FIRE_AT + Vec3::new(0.0, 0.06, 0.12);
    let toward = Vec3::new(-0.25, -0.4, -1.0);
    let picked = (
        STICK_TAKEN_AT,
        STICK_BY + Vec3::new(0.0, 0.06, 0.0),
        Vec3::new(0.2, -0.3, -1.0).normalize(),
        Vec3::NEG_X,
    );
    let mut right = vec![on_knee(0.0, 1.0), picked];
    for (i, t) in [1.2f32, 1.7, 2.2, 2.7, 3.1].into_iter().enumerate() {
        let push = if i % 2 == 0 { 0.08 } else { -0.04 };
        let stir = Vec3::new(if i % 2 == 0 { 0.05 } else { -0.05 }, 0.0, -push);
        right.push(stick(t, ember + stir, toward));
    }
    right.extend([
        (STICK_LAID_AT, picked.1, picked.2, picked.3),
        on_knee(secs, 1.0),
    ]);
    let leant = |at: f32, w: f32| Key {
        spine: [-12.0 - 12.0 * w, -8.0 - 6.0 * w, 2.0, -6.0 - 10.0 * w],
        ..cross_legged_key(at, 0.0)
    };
    over_sitting(
        s,
        POKE_FIRE,
        secs,
        vec![
            leant(0.0, 0.0),
            leant(k(1.0), 1.0),
            leant(k(3.3), 1.0),
            leant(1.0, 0.0),
        ],
        [
            Some(vec![on_knee(0.0, -1.0), on_knee(secs, -1.0)]),
            Some(right),
        ],
    )
    .with_curve("grip", (secs * 30.0) as usize + 1, move |ph| {
        let t = ph * secs;
        if (STICK_TAKEN_AT..STICK_LAID_AT).contains(&t) {
            1.0
        } else {
            0.0
        }
    })
}

/// A palm held out to the fire (`side` −1 left, 1 right), the fingers up.
fn warming(t: f32, side: f32, out: f32) -> Waypoint {
    let f = Vec3::new(0.15 * side, 0.7, -0.6).normalize();
    (
        t,
        Vec3::new(0.14 * side, 0.52, -0.36 - out),
        f,
        across(Vec3::NEG_Z, f),
    )
}

fn warm_hands_seated(s: &Skeleton) -> AnimationClip {
    let secs = WARM_HANDS_SEATED_SECS;
    let k = |t: f32| t / secs;
    let path = |side: f32| {
        vec![
            on_knee(0.0, side),
            warming(0.7, side, 0.0),
            warming(1.6, side, 0.04),
            warming(2.5, side, 0.0),
            warming(3.2, side, 0.03),
            on_knee(secs, side),
        ]
    };
    let leant = |at: f32, w: f32| Key {
        spine: [-12.0 - 8.0 * w, -8.0 - 4.0 * w, 2.0, -6.0 - 4.0 * w],
        ..cross_legged_key(at, 0.0)
    };
    over_sitting(
        s,
        WARM_HANDS_SEATED,
        secs,
        vec![
            leant(0.0, 0.0),
            leant(k(0.7), 1.0),
            leant(k(3.2), 1.0),
            leant(1.0, 0.0),
        ],
        [Some(path(-1.0)), Some(path(1.0))],
    )
    .with_curve("open", 2, |_| 0.9)
}

/// A cupped hand held out (`side` −1 left, 1 right), palm up, the little fingers together
/// at [`ALMS_AT`] raised by `lift`.
fn cupped(t: f32, side: f32, lift: f32) -> Waypoint {
    let f = Vec3::new(0.25 - 0.2 * side, 0.2, -1.0).normalize();
    let mid = ALMS_AT + Vec3::new(0.0, lift, 0.0);
    (
        t,
        mid + Vec3::new(0.045 * side, -0.01, 0.0) - f * FIST,
        f,
        across(Vec3::new(-0.25 * side, 1.0, 0.0), f),
    )
}

fn beg_seated(s: &Skeleton) -> AnimationClip {
    let secs = BEG_SEATED_SECS;
    let k = |t: f32| t / secs;
    let path = |side: f32| {
        vec![
            on_knee(0.0, side),
            cupped(0.75, side, 0.0),
            cupped(1.15, side, 0.035),
            cupped(1.5, side, 0.0),
            cupped(1.9, side, 0.035),
            cupped(2.35, side, 0.0),
            on_knee(secs, side),
        ]
    };
    // Looking up at the one asked, ahead and to the right; each bob a little bow.
    let plea = |at: f32, w: f32, bob: f32| Key {
        spine: [
            -12.0 - 6.0 * w - 4.0 * bob,
            -8.0 - 4.0 * w - 3.0 * bob,
            2.0 + 4.0 * w - 4.0 * bob,
            -6.0 + 14.0 * w - 10.0 * bob,
        ],
        turn: [0.0, -5.0 * w, -8.0 * w, -16.0 * w],
        tilt: [0.0, 0.0, 2.0 * w, 6.0 * w],
        ..cross_legged_key(at, 0.0)
    };
    over_sitting(
        s,
        BEG_SEATED,
        secs,
        vec![
            plea(0.0, 0.0, 0.0),
            plea(k(0.75), 1.0, 0.0),
            plea(k(1.15), 1.0, 1.0),
            plea(k(1.5), 1.0, 0.0),
            plea(k(1.9), 1.0, 1.0),
            plea(k(2.35), 1.0, 0.0),
            plea(1.0, 0.0, 0.0),
        ],
        [Some(path(-1.0)), Some(path(1.0))],
    )
    .with_curve("open", 2, |_| 0.5)
}

/// Where the right palm lies flat over the heart, the fingers across to the left and up.
const ON_CHEST: Vec3 = Vec3::new(-0.06, 0.47, 0.03);

fn on_chest(t: f32) -> Waypoint {
    let f = Vec3::new(-0.8, 0.5, 0.05).normalize();
    (
        t,
        ON_CHEST - f * FIST,
        f,
        across(Vec3::new(0.0, 0.0, 1.0), f),
    )
}

fn bless_seated(s: &Skeleton) -> AnimationClip {
    let secs = BLESS_SEATED_SECS;
    let k = |t: f32| t / secs;
    let bow = |at: f32, w: f32| Key {
        spine: [
            -12.0 - 3.0 * w,
            -8.0 - 3.0 * w,
            2.0 - 12.0 * w,
            -6.0 - 18.0 * w,
        ],
        ..cross_legged_key(at, 0.0)
    };
    over_sitting(
        s,
        BLESS_SEATED,
        secs,
        vec![
            bow(0.0, 0.0),
            bow(k(0.55), 0.2),
            bow(k(0.95), 1.0),
            bow(k(1.5), 1.0),
            bow(k(1.95), 0.15),
            bow(1.0, 0.0),
        ],
        [
            Some(vec![on_knee(0.0, -1.0), on_knee(secs, -1.0)]),
            Some(vec![
                on_knee(0.0, 1.0),
                on_chest(0.55),
                on_chest(1.7),
                on_knee(secs, 1.0),
            ]),
        ],
    )
    .with_curve("open_r", 2, |_| 0.9)
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        sit_to_ground(s),
        stand_from_ground(s),
        sitting(s, CROSS_LEGGED, cross_legged_key),
        sitting(s, KNEES_UP, knees_up_key),
        sitting(s, LEANING_BACK, leaning_back_key),
        poke_fire(s),
        warm_hands_seated(s),
        beg_seated(s),
        bless_seated(s),
    ]
}

pub(super) fn states() -> Vec<StateDef> {
    let state = |name: &str, node: NodeDef| StateDef {
        name: name.into(),
        node,
        speed: 1.0,
        speed_param: None,
    };
    let child = |at: f32, clip: &str| Blend1dChild {
        at,
        node: NodeDef::clip(clip),
    };
    vec![
        state(SIT_TO_GROUND, NodeDef::one_shot(SIT_TO_GROUND)),
        state(
            ON_GROUND,
            NodeDef::Blend1d {
                param: GROUND_POSING.into(),
                children: vec![
                    child(0.0, CROSS_LEGGED),
                    child(1.0, KNEES_UP),
                    child(2.0, LEANING_BACK),
                ],
                sync: false,
                match_speed: false,
            },
        ),
        state(STAND_FROM_GROUND, NodeDef::one_shot(STAND_FROM_GROUND)),
    ]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    let up = Condition::param(SIT_GROUND, Cmp::Gt, 0.5);
    let down = || Condition::param(SIT_GROUND, Cmp::Lt, 0.5);
    vec![
        TransitionDef::new("move", SIT_TO_GROUND, up, 0.3),
        TransitionDef::new(SIT_TO_GROUND, ON_GROUND, Condition::Finished, 0.3),
        TransitionDef::new(ON_GROUND, STAND_FROM_GROUND, down(), 0.5),
        TransitionDef::new(STAND_FROM_GROUND, "move", Condition::Finished, 0.35).inertialize(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;

    fn posed(s: &Skeleton, clip: &AnimationClip, t: f32) -> Vec<Xf> {
        let mut local = s.rest.clone();
        // Over the cross-legged body (the camp clips key the upper body only).
        let sat = sitting(s, "sat", cross_legged_key);
        sat.sample(0.0, &ClipBinding::new(&sat, s), &mut local);
        clip.sample(t, &ClipBinding::new(clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    #[test]
    fn down_on_the_ground_the_feet_stay_up_and_the_stick_reaches_the_fire() {
        let s = super::super::skeleton();
        let cs = clips(&s);
        let clip = |n: &str| cs.iter().find(|c| c.name == n).unwrap();
        let k = super::super::body_scale(&s);
        // Sitting each way: the hips low, nothing through the ground.
        for n in [CROSS_LEGGED, KNEES_UP, LEANING_BACK] {
            let m = posed(&s, clip(n), 1.0);
            assert!(
                m[s.bone("hips")].t.y < 0.25,
                "{n} hips {}",
                m[s.bone("hips")].t
            );
            for (i, x) in m.iter().enumerate() {
                assert!(x.t.y > -0.02, "{n}: {} at {}", s.names[i], x.t);
            }
        }
        // Down and up: never through the ground, standing at both ends.
        for c in [clip(SIT_TO_GROUND), clip(STAND_FROM_GROUND)] {
            for i in 0..=24 {
                let m = posed(&s, c, c.duration * i as f32 / 24.0);
                let (j, low) = m
                    .iter()
                    .enumerate()
                    .map(|(j, x)| (j, x.t.y))
                    .fold((0, f32::MAX), |a, b| if b.1 < a.1 { b } else { a });
                assert!(low > -0.03, "{} at {i}/24: {} {low}", c.name, s.names[j]);
            }
        }
        let stood = posed(&s, clip(STAND_FROM_GROUND), STAND_FROM_GROUND_SECS)[s.bone("hips")].t;
        assert!(stood.y > 0.85 * k, "stood {stood}");
        // The stick's tip in the embers.
        let ember = FIRE_AT + Vec3::new(0.05, 0.06, 0.04);
        let want = stick(0.0, ember, Vec3::new(-0.25, -0.4, -1.0)).1 * k;
        let got = posed(&s, clip(POKE_FIRE), 1.2)[s.bone("hand_r")].t;
        // (The trunk is posed cross-legged in the clip, so hand positions are its own.)
        assert!(got.distance(want) < 0.06, "poking {got} for {want}");
        // Begging: the cupped hands held out where asked, the head turned right and up.
        let face = |m: &[Xf]| {
            let i = s.bone("head");
            m[i].r * s.rest_model[i].r.inverse() * Vec3::NEG_Z
        };
        let rest = posed(&s, clip(BEG_SEATED), 0.0);
        let held = posed(&s, clip(BEG_SEATED), 1.5);
        let mid = (held[s.bone("hand_l")].t + held[s.bone("hand_r")].t) * 0.5;
        let want = (cupped(1.5, -1.0, 0.0).1 + cupped(1.5, 1.0, 0.0).1) * 0.5 * k;
        assert!(mid.distance(want) < 0.05, "cupped {mid} for {want}");
        let (was, now) = (face(&rest), face(&held));
        assert!(now.x > 0.3 && now.y > was.y + 0.1, "looking {was} -> {now}");
        // Blessing: the right hand over the heart, the head bowed.
        let blessed = posed(&s, clip(BLESS_SEATED), 1.2);
        let hand = blessed[s.bone("hand_r")].t;
        let want = on_chest(1.2).1 * k;
        assert!(hand.distance(want) < 0.05, "on the chest {hand} for {want}");
        let bowed = face(&blessed);
        assert!(bowed.y < was.y - 0.3, "bowed {was} -> {bowed}");
        for c in CAMP {
            assert!(
                clip(c)
                    .tracks
                    .iter()
                    .all(|t| UPPER.contains(&t.bone.as_str())),
                "{c}"
            );
        }
    }
}
