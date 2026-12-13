//! Market day and the stocks ([`crate::market`]): a shopper's basket on the left forearm,
//! paying (coins from the purse counted into the seller's hand, on `pay`) and a stallholder
//! handing the ware over (on `hand_over`); one sitting in the stocks bent forward with head
//! and hands through the boards, turning the face from what hits it (`flinch`) and drinking
//! what kin hold up (`drink`); kin holding a cup to their mouth (`give`); a guard closing and
//! opening the boards (`lock`, `unlock`); the crowd jeering with a shaken fist and pelting
//! them overarm (`throw`).
//!
//! The game raises [`BASKET`], [`STOCKS`] and [`JEER`] (0 or 1); the module eases its own
//! copies.

use super::merry::HandGoal;
use super::water::{HELD_FINGERS, HELD_PALM, HELD_WRIST, hand_along, layer, with_hands};
use super::*;

/// Carrying a basket on the left forearm, 0 or 1 (the game's).
pub const BASKET: &str = "basket";
/// Sitting in the stocks, 0 or 1 (the game's, the stocks spot's action).
pub const STOCKS: &str = "stocks";
/// Jeering at someone in the stocks, 0 or 1 (the game's).
pub const JEER: &str = "jeer";

/// The eased copies the layers follow (this module's), 0..1.
pub const CARRYING_BASKET: &str = "carrying_basket";
pub const IN_STOCKS: &str = "in_stocks";
pub const JEERING: &str = "jeering";
/// A ware in the stallholder's hands, a pelt in the thrower's, a cup in kin's (this
/// module's, 0 or 1, while the clips that hold them play).
pub const HOLDING_WARE: &str = "holding_ware";
pub const HOLDING_PELT: &str = "holding_pelt";
pub const GIVING_WATER: &str = "giving_water";

/// The game's parameters and the eased copies.
pub const MARKET: [(&str, &str); 3] = [
    (BASKET, CARRYING_BASKET),
    (STOCKS, IN_STOCKS),
    (JEER, JEERING),
];

/// Overlays ([`crate::market`] plays them on the game's triggers).
pub const PAY_CLIP: &str = "market_pay";
pub const HAND_OVER_CLIP: &str = "market_hand_over";
pub const PELT_CLIP: &str = "stocks_pelt";
pub const STOCKS_FLINCH_CLIP: &str = "stocks_flinch";
pub const STOCKS_DRINK_CLIP: &str = "stocks_drink";
pub const GIVE_CLIP: &str = "stocks_give";
pub const LOCK_CLIP: &str = "stocks_lock";
pub const UNLOCK_CLIP: &str = "stocks_unlock";

/// When things are in hand, s into their clips: the ware from the counter until the buyer
/// has it, the pelt until it leaves the hand, the cup the whole while.
pub const WARE_HELD: (f32, f32) = (0.42, 1.3);
pub const PELT_RELEASE: f32 = 0.62;
pub const PAY_SECS: f32 = 2.2;
pub const HAND_OVER_SECS: f32 = 2.2;
pub const PELT_SECS: f32 = 1.5;
pub const GIVE_SECS: f32 = 3.6;

/// Where the boards of the stocks hold the neck, for a body of standard size (from the
/// spot, m): its seat is [`STOCKS_SEAT`] high.
pub const STOCKS_NECK: Vec3 = Vec3::new(0.0, 0.89, -0.24);
pub const STOCKS_SEAT: f32 = 0.42;

const BASKET_CLIP: &str = "market_basket";
const STOCKS_CLIP: &str = "stocks";
const JEER_CLIP: &str = "jeer";

/// A wrist waypoint: (time, wrist, fingers, palm).
pub(super) type Waypoint = (f32, Vec3, Vec3, Vec3);
pub(super) type Path = [Waypoint];

/// Hands hanging at the sides (character frame, m): wrists, fingers, palms.
pub(super) const REST_R: (Vec3, Vec3, Vec3) = (
    Vec3::new(0.21, 0.86, -0.02),
    Vec3::new(0.0, -1.0, -0.1),
    Vec3::NEG_X,
);
pub(super) const REST_L: (Vec3, Vec3, Vec3) = (
    Vec3::new(-0.21, 0.86, -0.02),
    Vec3::new(0.0, -1.0, -0.1),
    Vec3::X,
);

pub(super) const fn at(t: f32, h: (Vec3, Vec3, Vec3)) -> (f32, Vec3, Vec3, Vec3) {
    (t, h.0, h.1, h.2)
}

/// The upper body's bones (an overlay over the legs), and the arms', and the head's.
pub(super) const UPPER: [&str; 12] = [
    "spine",
    "chest",
    "neck",
    "head",
    "clavicle_l",
    "clavicle_r",
    "upper_arm_l",
    "upper_arm_r",
    "lower_arm_l",
    "lower_arm_r",
    "hand_l",
    "hand_r",
];
const LEFT_ARM: [&str; 4] = ["clavicle_l", "upper_arm_l", "lower_arm_l", "hand_l"];
const HEAD: [&str; 2] = ["neck", "head"];

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        basket(s),
        pay(s),
        hand_over(s),
        stocks(s),
        stocks_flinch(s),
        stocks_drink(s),
        give(s),
        lock(s, LOCK_CLIP, 1.2, 1.04),
        lock(s, UNLOCK_CLIP, 1.04, 1.3),
        pelt(s),
        jeer(s),
    ]
}

pub(super) fn only(pose: Vec<(&'static str, Xf)>, bones: &[&str]) -> Vec<(&'static str, Xf)> {
    pose.into_iter()
        .filter(|(b, _)| bones.contains(b))
        .collect()
}

/// A clip of `keys` (the trunk) with each hand along its path by IK, keying only `bones`.
#[allow(clippy::too_many_arguments)]
pub(super) fn reach(
    s: &Skeleton,
    name: &str,
    secs: f32,
    looping: bool,
    keys: Vec<Key>,
    paths: [Option<Vec<Waypoint>>; 2],
    elbows: [Vec3; 2],
    bones: &'static [&'static str],
) -> AnimationClip {
    reach_then(s, name, secs, looping, keys, paths, elbows, bones, |pose| {
        pose
    })
}

/// [`reach`], with each sampled pose passed through `then` (a head tilt, say) at the end.
#[allow(clippy::too_many_arguments)]
pub(super) fn reach_then(
    s: &Skeleton,
    name: &str,
    secs: f32,
    looping: bool,
    keys: Vec<Key>,
    paths: [Option<Vec<Waypoint>>; 2],
    elbows: [Vec3; 2],
    bones: &'static [&'static str],
    then: impl Fn(Vec<(&'static str, Xf)>) -> Vec<(&'static str, Xf)>,
) -> AnimationClip {
    let samples = (secs * 30.0) as usize + 1;
    AnimationClip::from_fn(name, secs, samples, looping, move |ph| {
        let t = ph * secs;
        let k = body_scale(s);
        let pose = Key::sample(s, &keys, ph).1;
        let posed = with_hands(s, pose, |_| {
            [0, 1].map(|side| {
                paths[side].as_ref().map(|p| {
                    let (wrist, fingers, palm) = hand_along(p, t);
                    HandGoal {
                        wrist: wrist * k,
                        fingers,
                        palm,
                        elbow: elbows[side].normalize(),
                    }
                })
            })
        });
        then(only(posed, bones))
    })
}

/// Elbows down, out and a little back: the usual pole for a hand held in front.
pub(super) const ELBOWS: [Vec3; 2] = [Vec3::new(-0.5, -1.0, 0.3), Vec3::new(0.5, -1.0, 0.3)];

pub(super) fn lean(at: f32, spine: [f32; 4]) -> Key {
    Key {
        at,
        spine,
        ..Key::STAND
    }
}

/// The basket on the left forearm: the upper arm down at the side, the forearm out ahead and
/// a little out, the hand loose.
fn basket(s: &Skeleton) -> AnimationClip {
    const PATH: &Path = &[
        (
            0.0,
            Vec3::new(-0.27, 1.08, -0.27),
            Vec3::new(-0.1, -0.3, -1.0),
            Vec3::X,
        ),
        (
            1.0,
            Vec3::new(-0.27, 1.09, -0.27),
            Vec3::new(-0.1, -0.32, -1.0),
            Vec3::X,
        ),
        (
            2.0,
            Vec3::new(-0.27, 1.08, -0.27),
            Vec3::new(-0.1, -0.3, -1.0),
            Vec3::X,
        ),
    ];
    reach(
        s,
        BASKET_CLIP,
        2.0,
        true,
        vec![
            Key::STAND,
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [Some(PATH.to_vec()), None],
        [Vec3::new(-0.6, -1.0, 0.5), ELBOWS[1]],
        &LEFT_ARM,
    )
}

/// Paying: the right hand into the purse at the belt, the coins counted in the palm ahead,
/// held out and tipped into the seller's hand, and back.
fn pay(s: &Skeleton) -> AnimationClip {
    const PURSE: Vec3 = Vec3::new(0.12, 0.93, -0.13);
    const DIG: (Vec3, Vec3) = (Vec3::new(0.0, -1.0, -0.2), Vec3::NEG_X);
    const PATH: &Path = &[
        at(0.0, REST_R),
        (0.35, PURSE, DIG.0, DIG.1),
        (0.6, Vec3::new(0.12, 0.91, -0.13), DIG.0, DIG.1),
        (
            0.95,
            Vec3::new(0.08, 1.06, -0.3),
            Vec3::new(-0.2, 0.0, -1.0),
            Vec3::Y,
        ),
        (
            1.25,
            Vec3::new(0.07, 1.07, -0.31),
            Vec3::new(-0.2, 0.0, -1.0),
            Vec3::Y,
        ),
        (
            1.6,
            Vec3::new(0.1, 1.12, -0.52),
            Vec3::new(-0.1, -0.1, -1.0),
            Vec3::NEG_Y,
        ),
        (
            1.85,
            Vec3::new(0.1, 1.11, -0.52),
            Vec3::new(-0.1, -0.2, -1.0),
            Vec3::NEG_Y,
        ),
        at(PAY_SECS, REST_R),
    ];
    let p = |t: f32| t / PAY_SECS;
    reach(
        s,
        PAY_CLIP,
        PAY_SECS,
        false,
        vec![
            Key::STAND,
            lean(p(0.4), [-3.0, -3.0, 0.0, -12.0]),
            lean(p(1.0), [-2.0, -3.0, 0.0, -16.0]),
            lean(p(1.6), [-5.0, -5.0, 0.0, -6.0]),
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [None, Some(PATH.to_vec())],
        ELBOWS,
        &UPPER,
    )
    .with_event(p(1.65), "coins", Some("hand_r"))
}

/// Handing a ware over the counter: both hands down to it, lifted and held out to the buyer;
/// the left lets go, the right turns up for the coins and takes them to the purse.
fn hand_over(s: &Skeleton) -> AnimationClip {
    const RIGHT: &Path = &[
        at(0.0, REST_R),
        (
            WARE_HELD.0 - 0.07,
            Vec3::new(0.1, 0.96, -0.42),
            Vec3::new(0.0, -0.6, -0.8),
            Vec3::NEG_X,
        ),
        (
            0.6,
            Vec3::new(0.09, 1.08, -0.3),
            Vec3::new(0.0, -0.3, -1.0),
            Vec3::NEG_X,
        ),
        (
            1.0,
            Vec3::new(0.09, 1.12, -0.52),
            Vec3::new(0.0, -0.2, -1.0),
            Vec3::NEG_X,
        ),
        (
            WARE_HELD.1,
            Vec3::new(0.09, 1.12, -0.52),
            Vec3::new(0.0, -0.2, -1.0),
            Vec3::NEG_X,
        ),
        (
            1.5,
            Vec3::new(0.1, 1.08, -0.48),
            Vec3::new(-0.2, 0.0, -1.0),
            Vec3::Y,
        ),
        (
            1.7,
            Vec3::new(0.1, 1.07, -0.47),
            Vec3::new(-0.2, 0.0, -1.0),
            Vec3::Y,
        ),
        (
            1.95,
            Vec3::new(0.13, 0.93, -0.12),
            Vec3::new(0.0, -1.0, -0.2),
            Vec3::NEG_X,
        ),
        at(HAND_OVER_SECS, REST_R),
    ];
    const LEFT: &Path = &[
        at(0.0, REST_L),
        (
            WARE_HELD.0 - 0.07,
            Vec3::new(-0.1, 0.96, -0.42),
            Vec3::new(0.0, -0.6, -0.8),
            Vec3::X,
        ),
        (
            0.6,
            Vec3::new(-0.09, 1.08, -0.3),
            Vec3::new(0.0, -0.3, -1.0),
            Vec3::X,
        ),
        (
            1.0,
            Vec3::new(-0.09, 1.12, -0.52),
            Vec3::new(0.0, -0.2, -1.0),
            Vec3::X,
        ),
        (
            WARE_HELD.1,
            Vec3::new(-0.09, 1.12, -0.52),
            Vec3::new(0.0, -0.2, -1.0),
            Vec3::X,
        ),
        (1.75, REST_L.0, REST_L.1, REST_L.2),
        at(HAND_OVER_SECS, REST_L),
    ];
    let p = |t: f32| t / HAND_OVER_SECS;
    reach(
        s,
        HAND_OVER_CLIP,
        HAND_OVER_SECS,
        false,
        vec![
            Key::STAND,
            lean(p(0.35), [-6.0, -8.0, 0.0, -14.0]),
            lean(p(1.0), [-4.0, -5.0, 0.0, -6.0]),
            lean(p(1.6), [-2.0, -3.0, 0.0, -10.0]),
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [Some(LEFT.to_vec()), Some(RIGHT.to_vec())],
        ELBOWS,
        &UPPER,
    )
    .with_event(p(1.65), "coins_taken", Some("hand_r"))
}

/// Sitting in the stocks: on the low seat, the feet on the ground ahead, bent forward with
/// the neck in the boards and a hand through each hole beside it; straining at them now and
/// then, breathing.
fn stocks_key() -> Key {
    Key {
        at: 0.0,
        hips: Vec3::new(0.0, STOCKS_SEAT + 0.05, 0.06),
        pitch: -24.0,
        // The neck out through the boards, the face lifted to look out over the square.
        spine: [-10.0, -12.0, -22.0, 22.0],
        leg: [[80.0, 8.0, 82.0, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.16, 0.08, -0.4)),
            Some(Vec3::new(0.16, 0.08, -0.4)),
        ],
        knee: [Vec3::NEG_Z; 2],
        elbow: Key::ELBOWS_BACK,
        ..Key::STAND
    }
}

fn stocks(s: &Skeleton) -> AnimationClip {
    let base = stocks_key();
    let secs = 6.0;
    AnimationClip::from_fn(STOCKS_CLIP, secs, 121, true, move |ph| {
        // A strain at the boards once a loop, breathing under it.
        let strain = bump(ph, 0.62, 0.08);
        let breath = cycle_sin(ph * 2.0);
        let mut key = base;
        key.spine[1] += 1.5 * breath - 3.0 * strain;
        key.spine[3] += 4.0 * strain;
        key.hips.y += 0.03 * strain;
        let keys = [key, Key { at: 1.0, ..key }];
        let pose = Key::sample(s, &keys, 0.0).1;
        with_hands(s, pose, |model| {
            // Beside the neck where it is, through the holes (a little ahead of it).
            let neck = model[s.bone("neck")].t;
            [0, 1].map(|side| {
                let pull = 0.012 * strain * S[side];
                Some(HandGoal {
                    wrist: neck + Vec3::new(0.25 * S[side] - pull, -0.02, -0.06),
                    fingers: Vec3::new(0.15 * S[side], -0.25, -1.0).normalize(),
                    palm: Vec3::NEG_Y,
                    elbow: Vec3::new(0.8 * S[side], -0.4, 0.5).normalize(),
                })
            })
        })
    })
}

/// The neck and head of the stocks pose turned by (`yaw`, `pitch`, `roll`) degrees, the
/// head taking `head` of it.
fn head_turned(
    s: &Skeleton,
    yaw: f32,
    pitch: f32,
    roll: f32,
    head: f32,
) -> Vec<(&'static str, Xf)> {
    let keys = [
        stocks_key(),
        Key {
            at: 1.0,
            ..stocks_key()
        },
    ];
    let pose = Key::sample(s, &keys, 0.0).1;
    only(pose, &HEAD)
        .into_iter()
        .map(|(b, mut x)| {
            let w = if b == "head" { head } else { 1.0 - head };
            x.r *= Quat::from_euler(
                EulerRot::YXZ,
                (yaw * w).to_radians(),
                (pitch * w).to_radians(),
                (roll * w).to_radians(),
            );
            (b, x)
        })
        .collect()
}

/// Hit (or nearly): the face turned hard away and down, eyes shut, and slowly back.
fn stocks_flinch(s: &Skeleton) -> AnimationClip {
    let secs = 1.0;
    AnimationClip::from_fn(STOCKS_FLINCH_CLIP, secs, 31, false, move |ph| {
        let a = keyed(ph, &[(0.0, 0.0), (0.08, 1.0), (0.35, 0.9), (1.0, 0.0)]);
        head_turned(s, 38.0 * a, -14.0 * a, 12.0 * a, 0.6)
    })
    .with_curve("fear", 31, |ph| {
        keyed(ph, &[(0.0, 0.0), (0.06, 1.0), (0.5, 1.0), (0.7, 0.0)])
    })
}

/// Drinking what kin hold up: the chin lifted to the cup, three swallows, and down.
fn stocks_drink(s: &Skeleton) -> AnimationClip {
    let secs = 3.2;
    AnimationClip::from_fn(STOCKS_DRINK_CLIP, secs, 97, false, move |ph| {
        let up = keyed(ph, &[(0.0, 0.0), (0.18, 1.0), (0.85, 1.0), (1.0, 0.0)]);
        let gulp = bump(ph, 0.35, 0.05) + bump(ph, 0.52, 0.05) + bump(ph, 0.69, 0.05);
        head_turned(s, 0.0, 22.0 * up - 6.0 * gulp, 0.0, 0.7)
    })
    .with_curve("jaw_open", 97, |ph| {
        keyed(ph, &[(0.0, 0.0), (0.2, 0.5), (0.8, 0.5), (1.0, 0.0)])
    })
}

/// Kin holding water to the mouth of one in the stocks: the cup in the right hand brought up
/// ahead at their mouth's height, the left under it, tipped while they drink, and taken back.
fn give(s: &Skeleton) -> AnimationClip {
    // A fist holding a cup upright by its handle: thumb up, fingers ahead, palm in. Kin stand
    // 0.8 m in front of the stocks spot, the lips 0.4 m from them.
    const UPRIGHT: (Vec3, Vec3) = (Vec3::NEG_Z, Vec3::NEG_X);
    const TIPPED: (Vec3, Vec3) = (Vec3::new(0.0, -0.5, -0.86), Vec3::NEG_X);
    const RIGHT: &Path = &[
        (0.0, Vec3::new(0.2, 0.92, -0.2), UPRIGHT.0, UPRIGHT.1),
        (0.7, Vec3::new(0.06, 1.0, -0.25), UPRIGHT.0, UPRIGHT.1),
        (1.2, Vec3::new(0.05, 1.02, -0.245), TIPPED.0, TIPPED.1),
        (2.6, Vec3::new(0.05, 1.04, -0.245), TIPPED.0, TIPPED.1),
        (3.0, Vec3::new(0.06, 1.0, -0.25), UPRIGHT.0, UPRIGHT.1),
        (GIVE_SECS, Vec3::new(0.2, 0.92, -0.2), UPRIGHT.0, UPRIGHT.1),
    ];
    const LEFT: &Path = &[
        at(0.0, REST_L),
        (
            0.8,
            Vec3::new(-0.04, 0.93, -0.28),
            Vec3::new(0.5, 0.0, -0.86),
            Vec3::Y,
        ),
        (
            2.7,
            Vec3::new(-0.04, 0.95, -0.29),
            Vec3::new(0.5, 0.0, -0.86),
            Vec3::Y,
        ),
        at(GIVE_SECS, REST_L),
    ];
    let p = |t: f32| t / GIVE_SECS;
    reach(
        s,
        GIVE_CLIP,
        GIVE_SECS,
        false,
        vec![
            Key::STAND,
            lean(p(0.7), [-8.0, -8.0, -2.0, -14.0]),
            lean(p(2.8), [-9.0, -8.0, -2.0, -14.0]),
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [Some(LEFT.to_vec()), Some(RIGHT.to_vec())],
        ELBOWS,
        &UPPER,
    )
}

/// A guard closing (`from` high, down to `to`) or opening the top board: both hands on it
/// ahead, leaning in, pressed down or lifted.
fn lock(s: &Skeleton, name: &str, from: f32, to: f32) -> AnimationClip {
    let secs = 1.4;
    let side = |x: f32, y: f32| Vec3::new(x, y, -0.5);
    let fingers = Vec3::new(0.0, -0.3, -1.0);
    let paths = [0, 1].map(|i| {
        let x = 0.2 * S[i];
        let palm = Vec3::NEG_Y;
        let rest = if i == 0 { REST_L } else { REST_R };
        vec![
            at(0.0, rest),
            (0.4, side(x, from), fingers, palm),
            (0.8, side(x, to), fingers, palm),
            (1.0, side(x, to), fingers, palm),
            at(secs, rest),
        ]
    });
    let p = |t: f32| t / secs;
    reach(
        s,
        name,
        secs,
        false,
        vec![
            Key::STAND,
            lean(p(0.45), [-10.0, -10.0, -2.0, -8.0]),
            lean(p(0.9), [-14.0, -12.0, -2.0, -8.0]),
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        paths.map(Some),
        ELBOWS,
        &UPPER,
    )
    .with_event(
        p(0.8),
        if from > to {
            "boards_shut"
        } else {
            "boards_open"
        },
        None,
    )
}

/// Pelting one in the stocks: the thing held by the hip, the arm drawn back up behind the
/// shoulder with the other pointing at the target, thrown overarm, the arm following down
/// across.
fn pelt(s: &Skeleton) -> AnimationClip {
    const RIGHT: &Path = &[
        (0.0, HELD_WRIST, HELD_FINGERS, HELD_PALM),
        (
            0.4,
            Vec3::new(0.3, 1.5, 0.16),
            Vec3::new(0.0, 1.0, 0.3),
            Vec3::NEG_Z,
        ),
        (
            PELT_RELEASE,
            Vec3::new(0.22, 1.6, -0.42),
            Vec3::new(0.0, 0.4, -1.0),
            Vec3::new(0.0, -1.0, -0.3),
        ),
        (
            0.85,
            Vec3::new(0.02, 1.1, -0.4),
            Vec3::new(-0.3, -0.6, -0.7),
            Vec3::NEG_X,
        ),
        at(PELT_SECS, REST_R),
    ];
    const LEFT: &Path = &[
        at(0.0, REST_L),
        (
            0.4,
            Vec3::new(-0.16, 1.38, -0.45),
            Vec3::new(0.1, 0.1, -1.0),
            Vec3::X,
        ),
        (
            0.75,
            Vec3::new(-0.15, 1.08, -0.16),
            Vec3::new(0.3, -0.5, -0.8),
            Vec3::X,
        ),
        at(PELT_SECS, REST_L),
    ];
    let p = |t: f32| t / PELT_SECS;
    reach(
        s,
        PELT_CLIP,
        PELT_SECS,
        false,
        vec![
            Key::STAND,
            lean(p(0.4), [4.0, 4.0, 0.0, -6.0]),
            lean(p(0.75), [-8.0, -8.0, 0.0, -4.0]),
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [Some(LEFT.to_vec()), Some(RIGHT.to_vec())],
        [Vec3::new(-0.5, -1.0, 0.3), Vec3::new(0.8, -0.3, 0.4)],
        &UPPER,
    )
    .with_event(p(PELT_RELEASE), "pelt_release", Some("hand_r"))
}

/// Jeering: leaning in, the right fist shaken at them, then the finger pointed; the left hand
/// on the hip.
fn jeer(s: &Skeleton) -> AnimationClip {
    const FIST: (Vec3, Vec3) = (Vec3::new(-0.2, 0.6, -0.8), Vec3::NEG_X);
    const POINT: (Vec3, Vec3) = (Vec3::new(-0.1, 0.0, -1.0), Vec3::NEG_Y);
    const RIGHT: &Path = &[
        (0.0, Vec3::new(0.24, 1.4, -0.3), FIST.0, FIST.1),
        (0.2, Vec3::new(0.24, 1.46, -0.33), FIST.0, FIST.1),
        (0.4, Vec3::new(0.24, 1.38, -0.3), FIST.0, FIST.1),
        (0.6, Vec3::new(0.24, 1.46, -0.33), FIST.0, FIST.1),
        (0.8, Vec3::new(0.24, 1.38, -0.3), FIST.0, FIST.1),
        (1.0, Vec3::new(0.24, 1.45, -0.33), FIST.0, FIST.1),
        (1.5, Vec3::new(0.17, 1.44, -0.58), POINT.0, POINT.1),
        (2.4, Vec3::new(0.17, 1.42, -0.57), POINT.0, POINT.1),
        (3.0, Vec3::new(0.24, 1.4, -0.3), FIST.0, FIST.1),
    ];
    const LEFT: &Path = &[
        (
            0.0,
            Vec3::new(-0.27, 1.02, 0.02),
            Vec3::new(0.15, -0.7, -0.7),
            Vec3::X,
        ),
        (
            3.0,
            Vec3::new(-0.27, 1.02, 0.02),
            Vec3::new(0.15, -0.7, -0.7),
            Vec3::X,
        ),
    ];
    let p = |t: f32| t / 3.0;
    reach(
        s,
        JEER_CLIP,
        3.0,
        true,
        vec![
            lean(0.0, [-4.0, -4.0, 0.0, -8.0]),
            lean(p(1.5), [-7.0, -6.0, 0.0, -4.0]),
            lean(1.0, [-4.0, -4.0, 0.0, -8.0]),
        ],
        [Some(LEFT.to_vec()), Some(RIGHT.to_vec())],
        [Vec3::new(-1.0, -0.2, 0.5), Vec3::new(0.7, -1.0, 0.2)],
        &UPPER,
    )
    .with_curve("shout", 91, |ph| 0.35 + 0.25 * cycle(ph * 6.0))
}

/// The market's and the stocks' layers over `base`.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let base = layer(base, BASKET_CLIP, &["clavicle_l"], CARRYING_BASKET);
    let base = layer(base, JEER_CLIP, &["spine"], JEERING);
    layer(base, STOCKS_CLIP, &["hips"], IN_STOCKS)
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
    fn in_the_stocks_the_hands_are_beside_the_neck_and_it_sits_low() {
        let s = super::super::skeleton();
        let m = posed(&s, &stocks(&s), 1.0);
        let neck = m[s.bone("neck")].t;
        assert!(
            (neck.y - STOCKS_NECK.y).abs() < 0.1,
            "neck in the boards: {neck}"
        );
        assert!(neck.z < -0.15, "bent forward: {neck}");
        for side in 0..2 {
            let hand = m[s.bone(HAND[side])].t;
            assert!(
                (hand.y - neck.y).abs() < 0.06,
                "hand {side} level: {hand} vs {neck}"
            );
            assert!((hand.x - neck.x).abs() > 0.18, "hand {side} beside: {hand}");
        }
        assert!(m[s.bone("hips")].t.y < 0.55, "seated");
    }

    #[test]
    fn paying_reaches_the_coins_out_and_handing_over_holds_out_both_hands() {
        let s = super::super::skeleton();
        let m = posed(&s, &pay(&s), 1.7);
        assert!(m[s.bone("hand_r")].t.z < -0.4, "held out");
        let m = posed(&s, &hand_over(&s), 1.1);
        for side in 0..2 {
            assert!(m[s.bone(HAND[side])].t.z < -0.4, "hand {side} out");
        }
    }

    #[test]
    fn a_pelt_leaves_the_hand_high_and_ahead() {
        let s = super::super::skeleton();
        let back = posed(&s, &pelt(&s), 0.4)[s.bone("hand_r")].t;
        let out = posed(&s, &pelt(&s), PELT_RELEASE)[s.bone("hand_r")].t;
        assert!(back.z > 0.0 && back.y > 1.3, "drawn back: {back}");
        assert!(out.z < -0.3 && out.y > 1.4, "let go ahead: {out}");
    }
}
