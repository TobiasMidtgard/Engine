//! Weddings and funerals ([`crate::rites`]): bearers with a coffin on the shoulder, the
//! inner hand up flat against its side and the head leaned away from it (`carry_coffin`),
//! lifting it off the trestles (`lift`), setting it down again (`set_down`) and paying it
//! down into the grave (`lower`); those it passes bowing, head and shoulders down and hands
//! clasped (`bow`); a couple walking arm in arm (`arm_in_arm`), one slipping a hand through
//! the other's crooked arm; guests casting grain underarm over the couple (`throw` from one
//! not jeering), cheering with a fist up (`cheer`) and drinking the couple's health (`toast`).
//! Hands held and the ring given are placed by IK on the live bodies ([`crate::rites`]).
//!
//! The game raises [`CARRY_COFFIN`], [`BOW`], [`ARM_IN_ARM`] and [`HOLD_HANDS`] (0 or 1); the
//! module eases its own copies and works out which side the coffin or the partner is on.

use super::market::{ELBOWS, Path, REST_L, REST_R, UPPER, Waypoint, at, lean, reach, reach_then};
use super::water::layer;
use super::*;

/// Bearing a coffin on the shoulder, bowing as something passes, walking arm in arm, holding
/// hands (the game's, 0 or 1).
pub const CARRY_COFFIN: &str = "carry_coffin";
pub const BOW: &str = "bow";
pub const ARM_IN_ARM: &str = "arm_in_arm";
pub const HOLD_HANDS: &str = "hold_hands";

/// The eased copies (this module's, 0..1).
pub const BOWING: &str = "bowing";
pub const HOLDING_HANDS: &str = "holding_hands";
/// The layers' weights (this module's, 0..1): bearing with the coffin on the right shoulder
/// or the left; arm in arm with the partner on the right (this hand slipped through their
/// arm) or on the left (this arm crooked for theirs).
pub const BEARING_RIGHT: &str = "bearing_right";
pub const BEARING_LEFT: &str = "bearing_left";
pub const LINKED_RIGHT: &str = "linked_right";
pub const LINKED_LEFT: &str = "linked_left";
/// A cup up for a toast, a ring in the hand (this module's, 0 or 1, while their clips play).
pub const RAISING_CUP: &str = "raising_cup";
pub const HOLDING_RING: &str = "holding_ring";

/// The game's parameters and the eased copies the module keeps itself.
pub const RITES: [(&str, &str); 2] = [(BOW, BOWING), (HOLD_HANDS, HOLDING_HANDS)];

/// Overlays ([`crate::rites`] plays them on the game's triggers): the coffin lifted from the
/// trestles to the right or left shoulder, set down from it, lowered into the grave; grain
/// cast, a cheer, a toast.
pub const LIFT_RIGHT_CLIP: &str = "coffin_lift_right";
pub const LIFT_LEFT_CLIP: &str = "coffin_lift_left";
pub const SET_DOWN_RIGHT_CLIP: &str = "coffin_set_down_right";
pub const SET_DOWN_LEFT_CLIP: &str = "coffin_set_down_left";
pub const LOWER_CLIP: &str = "coffin_lower";
pub const GRAIN_CLIP: &str = "grain_cast";
pub const CHEER_ONCE_CLIP: &str = "cheer_once";
pub const TOAST_ONCE_CLIP: &str = "toast_once";

pub const LIFT_SECS: f32 = 2.6;
pub const LOWER_SECS: f32 = 4.0;
pub const GRAIN_SECS: f32 = 1.3;
/// When the grain leaves the hand, s into [`GRAIN_CLIP`].
pub const GRAIN_RELEASE: f32 = 0.55;
pub const CHEER_SECS: f32 = 1.8;
pub const TOAST_SECS: f32 = 3.4;
/// The ring given: the giver's right hand meets the other's left this long (s).
pub const RING_SECS: f32 = 3.2;

/// Where a coffin rides (bearer's frame, m, a standard body): its middle this far out to the
/// side and this high (the funeral module's 0.42 and 1.5), this wide and deep. On the
/// trestles its middle is this high.
pub const COFFIN_SIDE: f32 = 0.42;
pub const COFFIN_HIGH: f32 = 1.5;
pub const COFFIN_SIZE: Vec3 = Vec3::new(0.5, 0.32, 1.9);
pub const TRESTLE_HIGH: f32 = 0.55;
/// How far the lift has the coffin up off the trestles, 0..1, `secs` into it (the example
/// and tests move a coffin by this).
pub fn coffin_raised(secs: f32) -> f32 {
    smooth01(((secs - 0.9) / 1.0).clamp(0.0, 1.0))
}

const BOW_CLIP: &str = "rite_bow";
const BEAR_RIGHT_CLIP: &str = "coffin_bear_right";
const BEAR_LEFT_CLIP: &str = "coffin_bear_left";
const LINK_RIGHT_CLIP: &str = "arm_in_arm_right";
const LINK_LEFT_CLIP: &str = "arm_in_arm_left";

/// Every bone a whole-body overlay keys (the trunk, arms and legs).
const ALL: [&str; 21] = [
    "hips",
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
    "upper_leg_l",
    "upper_leg_r",
    "lower_leg_l",
    "lower_leg_r",
    "foot_l",
    "foot_r",
    "toe_l",
    "toe_r",
];
const RIGHT_ARM: [&str; 4] = ["clavicle_r", "upper_arm_r", "lower_arm_r", "hand_r"];
const LEFT_ARM: [&str; 4] = ["clavicle_l", "upper_arm_l", "lower_arm_l", "hand_l"];

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        bow(s),
        bear(s, BEAR_RIGHT_CLIP, 1.0),
        bear(s, BEAR_LEFT_CLIP, -1.0),
        lift(s, LIFT_RIGHT_CLIP, 1.0, false),
        lift(s, LIFT_LEFT_CLIP, -1.0, false),
        lift(s, SET_DOWN_RIGHT_CLIP, 1.0, true),
        lift(s, SET_DOWN_LEFT_CLIP, -1.0, true),
        lower(s),
        link_slipped(s),
        link_offered(s),
        grain(s),
        cheer_once(s),
        toast_once(s),
    ]
}

/// A path for the right hand mirrored onto the left (or kept, for `side` 1).
fn sided(path: &Path, side: f32) -> Vec<Waypoint> {
    let m = |v: Vec3| Vec3::new(v.x * side, v.y, v.z);
    path.iter()
        .map(|&(t, w, f, p)| (t, m(w), m(f), m(p)))
        .collect()
}

/// Tilt the neck and head over to the side (degrees, + toward the right shoulder) and nod
/// them down (degrees, + forward), over a clip's pose.
fn tilt(pose: Vec<(&'static str, Xf)>, roll: f32, nod: f32) -> Vec<(&'static str, Xf)> {
    pose.into_iter()
        .map(|(b, mut x)| {
            let w = match b {
                "neck" => 0.4,
                "head" => 0.6,
                _ => 0.0,
            };
            if w > 0.0 {
                x.r *= Quat::from_euler(
                    EulerRot::ZXY,
                    (-roll * w).to_radians(),
                    (-nod * w).to_radians(),
                    0.0,
                );
            }
            (b, x)
        })
        .collect()
}

/// Bowing as the dead go by: head and shoulders down, the hands clasped low in front,
/// breathing slowly under it.
fn bow(s: &Skeleton) -> AnimationClip {
    let secs = 4.0;
    let right: Vec<Waypoint> = vec![
        (
            0.0,
            Vec3::new(0.03, 0.93, -0.17),
            Vec3::new(-0.35, -0.6, -0.72),
            Vec3::new(-0.7, 0.0, 0.7),
        ),
        (
            secs,
            Vec3::new(0.03, 0.93, -0.17),
            Vec3::new(-0.35, -0.6, -0.72),
            Vec3::new(-0.7, 0.0, 0.7),
        ),
    ];
    let left: Vec<Waypoint> = vec![
        (
            0.0,
            Vec3::new(-0.035, 0.9, -0.15),
            Vec3::new(0.35, -0.6, -0.72),
            Vec3::new(0.7, 0.0, 0.7),
        ),
        (
            secs,
            Vec3::new(-0.035, 0.9, -0.15),
            Vec3::new(0.35, -0.6, -0.72),
            Vec3::new(0.7, 0.0, 0.7),
        ),
    ];
    let bowed = |at: f32, d: f32| Key {
        at,
        spine: [-6.0 - d, -10.0 - d, -16.0, -18.0 - d],
        ..Key::STAND
    };
    reach(
        s,
        BOW_CLIP,
        secs,
        true,
        vec![bowed(0.0, 0.0), bowed(0.5, 1.5), bowed(1.0, 0.0)],
        [Some(left), Some(right)],
        ELBOWS,
        &UPPER,
    )
}

/// Where the inner hand steadies the coffin (right side; mirrored for the left): flat against
/// its side, fingers up, between the head and the wood.
const STEADY: (Vec3, Vec3, Vec3) = (
    Vec3::new(0.13, 1.58, 0.04),
    Vec3::new(0.15, 1.0, -0.1),
    Vec3::new(1.0, 0.0, 0.0),
);

/// A coffin on the shoulder (`side` 1 the right): the inner hand up flat against its side,
/// the shoulder under it hunched, the head leaned away, the outer arm loose at the side.
fn bear(s: &Skeleton, name: &str, side: f32) -> AnimationClip {
    let secs = 2.0;
    let inner = sided(&[at(0.0, STEADY), at(secs, STEADY)], side);
    let outer_rest = if side > 0.0 { REST_L } else { REST_R };
    let outer: Vec<Waypoint> = vec![at(0.0, outer_rest), at(secs, outer_rest)];
    let paths = if side > 0.0 {
        [Some(outer), Some(inner)]
    } else {
        [Some(inner), Some(outer)]
    };
    let elbows = [Vec3::new(-0.3, -1.0, 0.1), Vec3::new(0.3, -1.0, 0.1)];
    let keys = vec![
        Key {
            at: 0.0,
            roll: -3.0 * side,
            spine: [-2.0, -2.0, 1.0, 0.0],
            ..Key::STAND
        },
        Key {
            at: 1.0,
            roll: -3.0 * side,
            spine: [-2.0, -2.0, 1.0, 0.0],
            ..Key::STAND
        },
    ];
    reach_then(
        s,
        name,
        secs,
        true,
        keys,
        paths,
        elbows,
        &UPPER,
        move |pose| tilt(pose, -11.0 * side, 4.0),
    )
}

/// Lifting the coffin off the trestles at the side (`side` 1 the right) up onto that
/// shoulder: squat with both hands on its near edge, stand and heave it up, the inner hand
/// going up its side to steady it and the outer dropping. `down` runs it the other way, from
/// the shoulder to the trestles.
fn lift(s: &Skeleton, name: &str, side: f32, down: bool) -> AnimationClip {
    let secs = LIFT_SECS;
    let k_at = |t: f32| t / secs;
    let grip = |z: f32, y: f32| Vec3::new(0.2, y, z);
    let fingers = Vec3::new(0.7, -0.4, -0.2);
    let palm = Vec3::new(0.6, -0.8, 0.0);
    // The hands as the lift goes (right side): times run forward for a lift.
    let mut inner: Vec<Waypoint> = vec![
        at(0.0, REST_R),
        (0.75, grip(0.2, TRESTLE_HIGH + 0.15), fingers, palm),
        (1.0, grip(0.2, TRESTLE_HIGH + 0.15), fingers, palm),
        (1.8, grip(0.15, 1.28), Vec3::new(0.4, 0.6, -0.4), palm),
        at(secs, STEADY),
    ];
    let mut outer: Vec<Waypoint> = vec![
        at(0.0, REST_L),
        (
            0.75,
            grip(-0.25, TRESTLE_HIGH + 0.15) + Vec3::new(-0.08, 0.0, 0.0),
            fingers,
            palm,
        ),
        (
            1.0,
            grip(-0.25, TRESTLE_HIGH + 0.15) + Vec3::new(-0.08, 0.0, 0.0),
            fingers,
            palm,
        ),
        (
            1.8,
            grip(-0.2, 1.24) + Vec3::new(-0.06, 0.0, 0.0),
            Vec3::new(0.5, 0.6, -0.3),
            palm,
        ),
        at(secs, REST_L),
    ];
    let mut keys = vec![
        Key {
            at: 0.0,
            ..Key::STAND
        },
        squat(k_at(0.75), side),
        squat(k_at(1.0), side),
        Key {
            at: k_at(1.9),
            roll: -3.0 * side,
            ..Key::STAND
        },
        Key {
            at: 1.0,
            roll: -3.0 * side,
            spine: [-2.0, -2.0, 1.0, 0.0],
            ..Key::STAND
        },
    ];
    if down {
        for p in [&mut inner, &mut outer] {
            p.reverse();
            for w in p.iter_mut() {
                w.0 = secs - w.0;
            }
        }
        keys.reverse();
        for key in keys.iter_mut() {
            key.at = 1.0 - key.at;
        }
    }
    // Both written for the coffin on the right (the outer hand is the left); mirrored for a
    // coffin on the left.
    let (inner, outer) = (sided(&inner, side), sided(&outer, side));
    let paths = if side > 0.0 {
        [Some(outer), Some(inner)]
    } else {
        [Some(inner), Some(outer)]
    };
    let clip = reach(s, name, secs, false, keys, paths, ELBOWS, &ALL);
    let event = if down { "coffin_down" } else { "coffin_up" };
    clip.with_event(k_at(if down { 1.6 } else { 1.9 }), event, None)
        .with_curve("effort", 41, move |ph| {
            let t = ph * secs;
            let t = if down { secs - t } else { t };
            bump(t / secs, 0.55, 0.2)
        })
}

/// Crouched over the trestles, feet set apart, the trunk leaning a little to the coffin.
fn squat(at: f32, side: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.03 * side, HIPS_HEIGHT - 0.27, 0.06),
        pitch: -14.0,
        roll: 4.0 * side,
        spine: [-8.0, -6.0, 2.0, -6.0],
        leg: [[55.0, 6.0, 95.0, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.15, 0.08, 0.0)),
            Some(Vec3::new(0.15, 0.08, 0.0)),
        ],
        knee: [Vec3::new(-0.2, 0.0, -1.0), Vec3::new(0.2, 0.0, -1.0)],
        ..Key::STAND
    }
}

/// Lowering the coffin into the grave on its straps: lean and bend over the grave ahead,
/// both hands paying the strap out down, hand under hand, then straighten.
fn lower(s: &Skeleton) -> AnimationClip {
    let secs = LOWER_SECS;
    let k_at = |t: f32| t / secs;
    let fingers = Vec3::new(0.0, -0.3, -1.0);
    let palm = Vec3::new(-0.6, -0.8, 0.0);
    let strap = |y: f32, z: f32| Vec3::new(0.07, y, z);
    let right: Vec<Waypoint> = vec![
        at(0.0, REST_R),
        (0.6, strap(1.0, -0.35), fingers, palm),
        (1.4, strap(0.9, -0.42), fingers, palm),
        (2.0, strap(0.84, -0.45), fingers, palm),
        (2.6, strap(0.74, -0.5), fingers, palm),
        (3.2, strap(0.7, -0.5), fingers, palm),
        at(secs, REST_R),
    ];
    let left: Vec<Waypoint> = sided(&right, -1.0)
        .into_iter()
        .enumerate()
        .map(|(i, (t, w, f, p))| {
            // Hand under hand: the left a little below and behind the right, a beat after.
            let w = if i == 0 || i + 1 == right.len() {
                w
            } else {
                w + Vec3::new(0.0, -0.08, 0.05)
            };
            (t, w, f, p)
        })
        .collect();
    let bent = |at: f32, d: f32| Key {
        at,
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.12 - d, 0.08 + d * 0.4),
        pitch: -18.0 - 30.0 * d,
        spine: [-8.0, -6.0, 0.0, -14.0],
        leg: [[30.0, 4.0, 40.0, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.13, 0.08, 0.0)),
            Some(Vec3::new(0.13, 0.08, 0.0)),
        ],
        ..Key::STAND
    };
    reach(
        s,
        LOWER_CLIP,
        secs,
        false,
        vec![
            Key {
                at: 0.0,
                ..Key::STAND
            },
            bent(k_at(0.6), 0.0),
            bent(k_at(2.0), 0.12),
            bent(k_at(3.2), 0.2),
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [Some(left), Some(right)],
        ELBOWS,
        &ALL,
    )
    .with_event(k_at(3.2), "coffin_lowered", None)
    .with_curve("effort", 41, |ph| bump(ph, 0.5, 0.3) * 0.6)
}

/// Arm in arm with the partner on the right: this right hand slipped through their crooked
/// left arm, resting on their forearm.
fn link_slipped(s: &Skeleton) -> AnimationClip {
    let secs = 1.0;
    let hand = (
        Vec3::new(0.26, 1.0, -0.13),
        Vec3::new(0.35, -0.15, -0.92),
        Vec3::new(0.0, -1.0, 0.1),
    );
    let right: Vec<Waypoint> = vec![at(0.0, hand), at(secs, hand)];
    reach(
        s,
        LINK_RIGHT_CLIP,
        secs,
        true,
        vec![
            Key {
                at: 0.0,
                ..Key::STAND
            },
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [None, Some(right)],
        [ELBOWS[0], Vec3::new(0.3, -1.0, 0.5)],
        &RIGHT_ARM,
    )
}

/// Arm in arm with the partner on the left: this left arm crooked at the waist, the elbow out
/// a little, for their hand.
fn link_offered(s: &Skeleton) -> AnimationClip {
    let secs = 1.0;
    let hand = (
        Vec3::new(-0.1, 1.0, -0.28),
        Vec3::new(0.35, 0.0, -0.94),
        Vec3::new(0.94, 0.1, 0.35),
    );
    let left: Vec<Waypoint> = vec![at(0.0, hand), at(secs, hand)];
    reach(
        s,
        LINK_LEFT_CLIP,
        secs,
        true,
        vec![
            Key {
                at: 0.0,
                ..Key::STAND
            },
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [Some(left), None],
        [Vec3::new(-1.0, -0.6, 0.2), ELBOWS[1]],
        &LEFT_ARM,
    )
}

/// Casting a handful of grain over the couple: the cupped hand low by the hip, swung up and
/// out underarm and opened high ahead (`grain_cast` at [`GRAIN_RELEASE`]), and back.
fn grain(s: &Skeleton) -> AnimationClip {
    let secs = GRAIN_SECS;
    const RIGHT: &Path = &[
        (
            0.0,
            Vec3::new(0.21, 0.86, -0.02),
            Vec3::new(0.0, -1.0, -0.1),
            Vec3::NEG_X,
        ),
        (
            0.3,
            Vec3::new(0.2, 0.84, 0.06),
            Vec3::new(0.0, -0.3, -0.95),
            Vec3::new(0.0, 1.0, -0.3),
        ),
        (
            0.55,
            Vec3::new(0.14, 1.45, -0.48),
            Vec3::new(0.0, 0.5, -0.86),
            Vec3::new(0.0, 0.86, 0.5),
        ),
        (
            0.75,
            Vec3::new(0.13, 1.55, -0.45),
            Vec3::new(0.0, 0.8, -0.6),
            Vec3::new(0.0, 0.6, 0.8),
        ),
        (
            GRAIN_SECS,
            Vec3::new(0.21, 0.86, -0.02),
            Vec3::new(0.0, -1.0, -0.1),
            Vec3::NEG_X,
        ),
    ];
    let k_at = |t: f32| t / secs;
    reach(
        s,
        GRAIN_CLIP,
        secs,
        false,
        vec![
            Key {
                at: 0.0,
                ..Key::STAND
            },
            lean(k_at(0.3), [-6.0, -4.0, 0.0, 0.0]),
            lean(k_at(0.6), [3.0, 4.0, 2.0, 6.0]),
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [None, Some(RIGHT.to_vec())],
        ELBOWS,
        &UPPER,
    )
    .with_event(k_at(GRAIN_RELEASE), "grain_cast", Some("hand_r"))
    .with_curve("smile", 2, |_| 0.6)
}

/// A cheer: the right fist punched up high, the left hand up after it, and down.
fn cheer_once(s: &Skeleton) -> AnimationClip {
    let secs = CHEER_SECS;
    let up_r = (
        Vec3::new(0.2, 1.88, -0.1),
        Vec3::new(0.05, 1.0, -0.1),
        Vec3::new(0.0, 0.0, -1.0),
    );
    let up_l = (
        Vec3::new(-0.24, 1.72, -0.14),
        Vec3::new(-0.2, 1.0, -0.1),
        Vec3::new(0.0, 0.0, -1.0),
    );
    let right: Vec<Waypoint> = vec![
        at(0.0, REST_R),
        at(0.35, up_r),
        (0.7, up_r.0 + Vec3::Y * 0.05, up_r.1, up_r.2),
        (1.0, up_r.0, up_r.1, up_r.2),
        at(secs, REST_R),
    ];
    let left: Vec<Waypoint> = vec![
        at(0.0, REST_L),
        at(0.15, REST_L),
        at(0.5, up_l),
        at(1.05, up_l),
        at(secs, REST_L),
    ];
    let k_at = |t: f32| t / secs;
    reach(
        s,
        CHEER_ONCE_CLIP,
        secs,
        false,
        vec![
            Key {
                at: 0.0,
                ..Key::STAND
            },
            lean(k_at(0.4), [3.0, 5.0, 3.0, 10.0]),
            lean(k_at(1.0), [3.0, 5.0, 3.0, 8.0]),
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.8, -0.4, 0.3), Vec3::new(0.8, -0.4, 0.3)],
        &UPPER,
    )
    .with_curve("shout", 37, move |ph| {
        0.8 * smooth01((ph * secs / 0.3).clamp(0.0, 1.0))
            * (1.0 - smooth01(((ph * secs - 1.1) / 0.5).clamp(0.0, 1.0)))
    })
}

/// Drinking the couple's health: the cup raised high toward them, then to the lips and
/// tipped, and down.
fn toast_once(s: &Skeleton) -> AnimationClip {
    let secs = TOAST_SECS;
    let upright = (Vec3::new(0.0, 0.25, -0.97), Vec3::NEG_X);
    let tipped = (Vec3::new(0.0, 0.6, -0.8), Vec3::NEG_X);
    let raised = Vec3::new(0.19, 1.74, -0.3);
    let lips = Vec3::new(0.08, 1.5, -0.14);
    let right: Vec<Waypoint> = vec![
        (0.0, Vec3::new(0.2, 0.95, -0.2), upright.0, upright.1),
        (0.7, raised, upright.0, upright.1),
        (1.3, raised + Vec3::Y * 0.02, upright.0, upright.1),
        (1.9, lips, tipped.0, tipped.1),
        (2.5, lips + Vec3::new(0.0, 0.02, 0.01), tipped.0, tipped.1),
        (secs, Vec3::new(0.2, 0.95, -0.2), upright.0, upright.1),
    ];
    let k_at = |t: f32| t / secs;
    reach(
        s,
        TOAST_ONCE_CLIP,
        secs,
        false,
        vec![
            Key {
                at: 0.0,
                ..Key::STAND
            },
            lean(k_at(0.8), [2.0, 3.0, 2.0, 6.0]),
            lean(k_at(2.2), [2.0, 4.0, 4.0, 14.0]),
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [None, Some(right)],
        [ELBOWS[0], Vec3::new(0.9, -0.3, 0.3)],
        &UPPER,
    )
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("smile", 2, |_| 0.7)
}

/// The rites' layers over `base`: bowing over the trunk and arms, the coffin on one shoulder
/// or the other, each arm of arm in arm on its own.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let base = layer(base, BOW_CLIP, &["spine"], BOWING);
    let base = layer(base, BEAR_RIGHT_CLIP, &["spine"], BEARING_RIGHT);
    let base = layer(base, BEAR_LEFT_CLIP, &["spine"], BEARING_LEFT);
    let base = layer(base, LINK_RIGHT_CLIP, &["clavicle_r"], LINKED_RIGHT);
    layer(base, LINK_LEFT_CLIP, &["clavicle_l"], LINKED_LEFT)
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
    fn a_bearer_steadies_the_coffin_beside_the_head_on_its_side() {
        let s = super::super::skeleton();
        for (clip, side) in [(bear(&s, "r", 1.0), 1.0), (bear(&s, "l", -1.0), -1.0)] {
            let m = posed(&s, &clip, 0.5);
            let inner = m[s.bone(if side > 0.0 { "hand_r" } else { "hand_l" })].t;
            let outer = m[s.bone(if side > 0.0 { "hand_l" } else { "hand_r" })].t;
            let head = m[s.bone("head")].t;
            assert!(inner.y > 1.45, "the inner hand up: {inner}");
            assert!(
                inner.x * side > 0.04 && inner.x * side < 0.25,
                "between the head and the coffin: {inner}"
            );
            assert!(outer.y < 1.0, "the outer hand down: {outer}");
            assert!(head.x * side < 0.0, "the head leaned away: {head}");
        }
    }

    #[test]
    fn the_lift_takes_the_coffin_up_from_the_trestles_and_set_down_returns_it() {
        let s = super::super::skeleton();
        let lift = lift(&s, "l", 1.0, false);
        let low = posed(&s, &lift, 0.9);
        for hand in ["hand_l", "hand_r"] {
            let h = low[s.bone(hand)].t;
            assert!(
                h.y < TRESTLE_HIGH + 0.35,
                "{hand} down at the trestles: {h}"
            );
            assert!(h.x > 0.0, "{hand} toward the coffin: {h}");
        }
        assert!(low[s.bone("hips")].t.y < HIPS_HEIGHT - 0.15, "squatting");
        let up = posed(&s, &lift, LIFT_SECS);
        assert!(up[s.bone("hand_r")].t.y > 1.45, "steadying it up top");
        let down = lift_down_start(&s);
        assert!(
            down[s.bone("hand_r")].t.y > 1.45,
            "set down starts from the shoulder"
        );
        assert!(coffin_raised(0.0) == 0.0 && coffin_raised(LIFT_SECS) == 1.0);
    }

    fn lift_down_start(s: &Skeleton) -> Vec<Xf> {
        posed(s, &lift(s, "d", 1.0, true), 0.0)
    }

    #[test]
    fn lowering_pays_the_straps_down_ahead() {
        let s = super::super::skeleton();
        let m = posed(&s, &lower(&s), 3.2);
        for hand in ["hand_l", "hand_r"] {
            let h = m[s.bone(hand)].t;
            assert!(h.y < 0.85 && h.z < -0.3, "{hand} low and ahead: {h}");
        }
    }

    #[test]
    fn grain_leaves_the_hand_high_and_ahead_and_arm_in_arm_links_inward() {
        let s = super::super::skeleton();
        let h = posed(&s, &grain(&s), GRAIN_RELEASE)[s.bone("hand_r")].t;
        assert!(h.y > 1.3 && h.z < -0.35, "cast up and out: {h}");
        let slipped = posed(&s, &link_slipped(&s), 0.5)[s.bone("hand_r")].t;
        assert!(
            slipped.x > 0.18 && (slipped.y - 1.0).abs() < 0.12,
            "{slipped}"
        );
        let offered = posed(&s, &link_offered(&s), 0.5)[s.bone("hand_l")].t;
        assert!(
            offered.z < -0.15 && (offered.y - 1.0).abs() < 0.12,
            "{offered}"
        );
    }
}
