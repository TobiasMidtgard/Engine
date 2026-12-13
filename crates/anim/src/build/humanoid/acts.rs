//! What villagers and bandits do when NPC AI says so: giving up ([`SURRENDER`]), carrying a
//! bucket ([`CARRY`]) and throwing its water at a fire ([`THROW`]), and a bandit's war cry
//! ([`SHOUT`]) and leap from hiding ([`SPRING`]).
//!
//! - `surrender` as a **parameter** (0 or 1) goes down: the hands come up, the weapon hand
//!   lays the weapon on the ground ahead (the `weapon_drop` event, at the right hand, for the
//!   game to let go of it), the person kneels on both knees with the hands up beside the head,
//!   afraid, and stays there ([`SURRENDERED`]); when it drops they get up again with the hands
//!   still half raised. As a **trigger** it throws the hands up where the person stands, the
//!   legs walking on under it ([`HANDS_UP`]); the parameter rising during it carries on down.
//! - `carry` (0..1) holds the right arm straight down at the side, the shoulder pulled down by
//!   the weight, the hand out from the thigh: a bucket's bail in the fist ([`crate::props::
//!   spawn_bucket`] hangs one there). Over walking and standing only.
//! - `throw` heaves the bucket's water: the left hand takes the bottom, both swing it back
//!   low, then up and out at the fire, the mouth turned toward it ([`BUCKET_THROW`], the
//!   `water_release` event at [`THROW_RELEASE`]), the feet set.
//! - `shout` thrusts a fist up and the chest out with the mouth wide (the `shout` curve, which
//!   the face shows), `spring` crouches and leaps up and forward with the weapon arm high,
//!   landing wide in a fighting crouch (`spring_takeoff`, `spring_land`).
//!
//! The `fear` curve (kneeling, hands up) widens the eyes and lifts the brows ([`crate::face`]).

use engine_core::prelude::*;

use super::cast::{DOWN, Hand, clip, key, posed, stand, trunk};
use super::{Arm, Key, RELAXED};
use crate::build::keyed;
use crate::clip::AnimationClip;
use crate::graph::{BoneMaskDef, Cmp, Condition, NodeDef, StateDef, TransitionDef, Weight};
use crate::skeleton::Skeleton;

/// Kneeling with the hands up while up (0 or 1); as a trigger, hands up standing.
pub const SURRENDER: &str = "surrender";
/// Carrying a bucket in the right hand (0..1).
pub const CARRY: &str = "carry";
/// The triggers.
pub const THROW: &str = "throw";
pub const SHOUT: &str = "shout";
pub const SPRING: &str = "spring";

/// The clips and states.
pub const HANDS_UP: &str = "hands_up";
pub const SURRENDER_DOWN: &str = "surrender_down";
pub const SURRENDERED: &str = "surrendered";
pub const SURRENDER_UP: &str = "surrender_up";
pub const BUCKET_THROW: &str = "bucket_throw";
pub const SHOUTING: &str = "war_cry";
pub const SPRINGING: &str = "spring_attack";
const CARRY_CLIP: &str = "carry_bucket";

/// When the water leaves the bucket, s into [`BUCKET_THROW`].
pub const THROW_RELEASE: f32 = 0.62;
/// When the weapon touches the ground, s into [`SURRENDER_DOWN`].
pub const WEAPON_DROP: f32 = 1.05;

const HANDS_UP_SECS: f32 = 2.6;
const DOWN_SECS: f32 = 3.0;
const UP_SECS: f32 = 2.2;
const THROW_SECS: f32 = 1.7;
const SHOUT_SECS: f32 = 1.6;
const SPRING_SECS: f32 = 1.6;

/// The states that stand ready (unarmed, or with a weapon up) and may go into an act.
const READY: [&str; 5] = [
    "move",
    "sword_stance",
    "shield_guard",
    "greatsword_stance",
    "guard",
];

/// The bucket arm: straight down, the hand clear of the thigh, the shoulder dragged down.
pub(super) const CARRY_ARM: Arm = Arm {
    flex: 3.0,
    twist: -6.0,
    abduct: -6.0,
    elbow: 6.0,
    wrist: 0.0,
    protract: -2.0,
    elevate: -7.0,
};

/// An open hand up beside the head, palm forward: the upper arm out to the side, the forearm
/// up. `out` turns it further out (afraid), degrees.
fn up_hand(out: f32) -> Hand {
    Hand {
        arm: Arm {
            flex: 30.0,
            twist: -80.0 - out,
            abduct: 62.0,
            elbow: 100.0,
            wrist: 0.0,
            protract: -4.0,
            elevate: 10.0,
        },
        turn: 10.0,
        bend: 25.0,
    }
}

/// A hand held out before the chest, palm forward: "wait".
fn placating() -> Hand {
    Hand {
        arm: Arm {
            flex: 40.0,
            twist: -30.0,
            abduct: 20.0,
            elbow: 90.0,
            wrist: 0.0,
            protract: 4.0,
            elevate: 6.0,
        },
        turn: -60.0,
        bend: 50.0,
    }
}

/// A fist (the hand as the arm angles leave it).
fn fist(arm: Arm) -> Hand {
    Hand {
        arm,
        turn: 0.0,
        bend: 0.0,
    }
}

/// `hand` with the wrist bent (`bend` degrees, − curling the palm toward the forearm).
fn curled(hand: Hand, bend: f32) -> Hand {
    Hand { bend, ..hand }
}

/// Where the wrists are with the hands up, by the hips' height when upright.
fn up_wrists(hips_y: f32, z: f32, tremble: [Vec3; 2]) -> [Option<Vec3>; 2] {
    let y = hips_y + 0.72;
    [
        Some(Vec3::new(-0.31, y, z) + tremble[0]),
        Some(Vec3::new(0.31, y, z) + tremble[1]),
    ]
}

/// Kneeling up on both knees, the shins flat behind, the hands up beside the head; `breath`
/// −1..1 lifts the chest, `tremble` shakes the hands.
fn kneeling(at: f32, breath: f32, tremble: [Vec3; 2]) -> (Key, [Hand; 2]) {
    let hips = Vec3::new(0.0, 0.56, 0.16);
    key(
        at,
        Key {
            hips,
            pitch: 3.0,
            spine: [-2.0 + 1.5 * breath, -3.0 + 2.0 * breath, -6.0, -12.0],
            leg: [[0.0, 6.0, 95.0, -40.0]; 2],
            plant: {
                let w = up_wrists(hips.y, 0.0, tremble);
                [
                    w[0],
                    w[1],
                    Some(Vec3::new(-0.14, 0.09, 0.6)),
                    Some(Vec3::new(0.14, 0.09, 0.6)),
                ]
            },
            knee: [Vec3::new(0.0, -1.0, -0.4); 2],
            effort: 0.35,
            ..Key::STAND
        },
        [up_hand(6.0), up_hand(6.0)],
    )
}

/// Down on the right knee, the left foot ahead, bowed over: the right hand laying the weapon
/// on the ground ahead, the left held out to calm.
fn laying_down(at: f32, reach: f32) -> (Key, [Hand; 2]) {
    key(
        at,
        Key {
            hips: Vec3::new(0.0, 0.5, 0.34),
            pitch: -40.0,
            yaw: 6.0,
            spine: [-16.0, -12.0, 2.0, -6.0],
            leg: [[96.0, 6.0, 92.0, 2.0], [-6.0, 4.0, 98.0, -40.0]],
            plant: [
                Some(Vec3::new(-0.3, 0.92, -0.26)),
                Some(Vec3::new(0.2, 0.1 + 0.12 * (1.0 - reach), -0.1)),
                Some(Vec3::new(-0.13, 0.08, -0.12)),
                Some(Vec3::new(0.13, 0.1, 0.78)),
            ],
            knee: [Vec3::NEG_Z, Vec3::new(0.0, -1.0, -0.4)],
            effort: 0.55,
            ..Key::STAND
        },
        [
            placating(),
            Hand {
                arm: Arm {
                    flex: 70.0,
                    twist: 10.0,
                    abduct: -6.0,
                    elbow: 20.0,
                    wrist: 0.0,
                    protract: 12.0,
                    elevate: 0.0,
                },
                turn: -70.0,
                bend: 10.0,
            },
        ],
    )
}

/// Down on the right knee with the left foot ahead, upright, the hands at the shoulders.
fn one_knee(at: f32) -> (Key, [Hand; 2]) {
    key(
        at,
        Key {
            hips: Vec3::new(0.0, 0.54, 0.3),
            pitch: -6.0,
            spine: [-4.0, -3.0, -2.0, -8.0],
            leg: [[90.0, 6.0, 90.0, 2.0], [-4.0, 4.0, 96.0, -40.0]],
            plant: [
                Some(Vec3::new(-0.3, 1.02, -0.1)),
                Some(Vec3::new(0.3, 1.02, -0.1)),
                Some(Vec3::new(-0.13, 0.08, -0.14)),
                Some(Vec3::new(0.13, 0.1, 0.76)),
            ],
            knee: [Vec3::NEG_Z, Vec3::new(0.0, -1.0, -0.4)],
            effort: 0.6,
            ..Key::STAND
        },
        [up_hand(0.0), up_hand(0.0)],
    )
}

/// Standing with the hands up (`h` 0..1 of the way from the shoulders to beside the head).
fn standing_up(at: f32, h: f32, tremble: [Vec3; 2]) -> (Key, [Hand; 2]) {
    let y = super::HIPS_HEIGHT - 0.01;
    let w = up_wrists(y, -0.06, tremble);
    let lower = Vec3::new(0.0, -0.3 * (1.0 - h), -0.14 * (1.0 - h));
    key(
        at,
        trunk(
            0.0,
            5.0,
            0.01,
            [w[0].map(|p| p + lower), w[1].map(|p| p + lower)],
            0.4,
        ),
        [up_hand(6.0 * h), up_hand(6.0 * h)],
    )
}

/// A small, quick shake of the hands (`ph` 0..1 through a loop of `secs`).
fn tremble(ph: f32, secs: f32) -> [Vec3; 2] {
    let t = ph * secs;
    let s = |f: f32, p: f32| 0.004 * (std::f32::consts::TAU * (f * t + p)).sin();
    [
        Vec3::new(s(6.0, 0.1), s(8.0, 0.4), 0.0),
        Vec3::new(s(7.0, 0.7), s(5.0, 0.2), 0.0),
    ]
}

fn hands_up(s: &Skeleton) -> AnimationClip {
    let mut keys = vec![stand(0.0)];
    let n = 10;
    for i in 0..=n {
        let at = 0.1 + 0.62 * i as f32 / n as f32;
        keys.push(standing_up(at, 1.0, tremble(i as f32 / n as f32, 1.6)));
    }
    keys.push(standing_up(0.85, 0.3, [Vec3::ZERO; 2]));
    keys.push(stand(1.0));
    let fear = [(0.0, 0.0), (0.08, 1.0), (0.75, 1.0), (1.0, 0.0)];
    // The hands up are open, palms out.
    clip(s, HANDS_UP, HANDS_UP_SECS, false, keys)
        .with_curve("fear", 31, move |ph| keyed(ph, &fear))
        .with_curve("open", 31, move |ph| keyed(ph, &fear))
}

fn surrender_down(s: &Skeleton) -> AnimationClip {
    let drop = WEAPON_DROP / DOWN_SECS;
    let keys = vec![
        stand(0.0),
        standing_up(0.12, 0.2, [Vec3::ZERO; 2]),
        laying_down(drop - 0.1, 0.4),
        laying_down(drop, 1.0),
        laying_down(drop + 0.06, 0.9),
        one_knee(0.6),
        // The left leg swings back under the body.
        key(
            0.72,
            Key {
                hips: Vec3::new(0.0, 0.53, 0.24),
                plant: [
                    Some(Vec3::new(-0.31, 1.1, -0.06)),
                    Some(Vec3::new(0.31, 1.1, -0.06)),
                    Some(Vec3::new(-0.14, 0.2, 0.28)),
                    Some(Vec3::new(0.13, 0.1, 0.7)),
                ],
                knee: [Vec3::new(0.0, -1.0, -0.4); 2],
                ..one_knee(0.0).0
            },
            [up_hand(3.0), up_hand(3.0)],
        ),
        kneeling(0.86, 0.0, [Vec3::ZERO; 2]),
        kneeling(1.0, 0.0, [Vec3::ZERO; 2]),
    ];
    let floor = [
        (0.0, 0.0),
        (drop - 0.16, 0.0),
        (drop - 0.06, 1.0),
        (1.0, 1.0),
    ];
    let fear = [(0.0, 0.0), (0.1, 1.0), (1.0, 1.0)];
    let open = [
        (0.0, 0.0),
        (0.12, 0.8),
        (drop - 0.12, 0.8),
        (drop - 0.04, 0.0),
        (drop + 0.1, 0.0),
        (0.62, 1.0),
        (1.0, 1.0),
    ];
    clip(s, SURRENDER_DOWN, DOWN_SECS, false, keys)
        .with_curve("floor", 31, move |ph| keyed(ph, &floor))
        .with_curve("fear", 31, move |ph| keyed(ph, &fear))
        // Open as they rise, closing to lay the weapon down, open again above the head.
        .with_curve("open", 61, move |ph| keyed(ph, &open))
        .with_event(drop, "weapon_drop", Some("hand_r"))
}

fn surrendered(s: &Skeleton) -> AnimationClip {
    let secs = 3.0;
    // Fast, shallow breaths: four a loop.
    AnimationClip::from_fn(SURRENDERED, secs, 91, true, move |ph| {
        let breath = (std::f32::consts::TAU * 4.0 * ph).sin();
        let k = kneeling(0.0, breath, tremble(ph, secs));
        posed(s, &[k, (Key { at: 1.0, ..k.0 }, k.1)], 0.0)
    })
    .with_curve("effort", 2, |_| 0.35)
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("fear", 2, |_| 1.0)
    .with_curve("open", 2, |_| 1.0)
}

fn surrender_up(s: &Skeleton) -> AnimationClip {
    let keys = vec![
        kneeling(0.0, 0.0, [Vec3::ZERO; 2]),
        // The left foot forward.
        key(
            0.2,
            Key {
                hips: Vec3::new(0.0, 0.54, 0.24),
                plant: [
                    Some(Vec3::new(-0.31, 1.12, -0.04)),
                    Some(Vec3::new(0.31, 1.12, -0.04)),
                    Some(Vec3::new(-0.14, 0.22, 0.2)),
                    Some(Vec3::new(0.13, 0.1, 0.72)),
                ],
                knee: [Vec3::NEG_Z, Vec3::new(0.0, -1.0, -0.4)],
                ..one_knee(0.0).0
            },
            [up_hand(3.0), up_hand(3.0)],
        ),
        one_knee(0.38),
        // Pushing up off the left leg.
        key(
            0.62,
            Key {
                hips: Vec3::new(0.0, 0.8, 0.08),
                pitch: -14.0,
                spine: [-6.0, -4.0, 0.0, -6.0],
                leg: [[50.0, 4.0, 64.0, 8.0], [30.0, 4.0, 80.0, 14.0]],
                plant: [
                    Some(Vec3::new(-0.29, 1.28, -0.2)),
                    Some(Vec3::new(0.29, 1.28, -0.2)),
                    Some(Vec3::new(-0.13, 0.08, -0.12)),
                    Some(Vec3::new(0.13, 0.08, 0.18)),
                ],
                knee: [Vec3::NEG_Z; 2],
                effort: 0.8,
                ..Key::STAND
            },
            [placating(), placating()],
        ),
        standing_up(0.82, 0.25, [Vec3::ZERO; 2]),
        stand(1.0),
    ];
    let floor = [(0.0, 1.0), (0.45, 1.0), (0.62, 0.0)];
    let fear = [(0.0, 1.0), (0.7, 0.8), (1.0, 0.0)];
    let open = [(0.0, 1.0), (0.82, 0.6), (1.0, 0.0)];
    clip(s, SURRENDER_UP, UP_SECS, false, keys)
        .with_curve("floor", 31, move |ph| keyed(ph, &floor))
        .with_curve("fear", 31, move |ph| keyed(ph, &fear))
        .with_curve("open", 31, move |ph| keyed(ph, &open))
}

/// The right arm carrying the bucket.
fn carry(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn(CARRY_CLIP, 1.0, 2, true, move |_| {
        let mut p = super::PoseBuilder::new(s);
        super::arm(&mut p, 1, CARRY_ARM);
        p.take()
    })
}

/// Heaving the bucket's water, feet set: the bucket swung back low past the right hip on
/// bent knees, then up and out, the left hand coming under the bottom on the way up so the
/// mouth turns toward the fire at the release.
fn bucket_throw(s: &Skeleton) -> AnimationClip {
    let r = THROW_RELEASE / THROW_SECS;
    let feet = [
        Some(Vec3::new(-0.13, 0.08, -0.1)),
        Some(Vec3::new(0.14, 0.08, 0.1)),
    ];
    let under = Hand {
        arm: Arm {
            flex: 30.0,
            twist: 30.0,
            abduct: -10.0,
            elbow: 70.0,
            wrist: 0.0,
            protract: 8.0,
            elevate: 0.0,
        },
        turn: 70.0,
        bend: 30.0,
    };
    let balance = fist(Arm {
        flex: 45.0,
        twist: 0.0,
        abduct: -12.0,
        elbow: 35.0,
        wrist: 0.0,
        protract: 6.0,
        elevate: 2.0,
    });
    let bail = |flex: f32, elbow: f32| {
        fist(Arm {
            flex,
            twist: 0.0,
            abduct: -8.0,
            elbow,
            wrist: 0.0,
            protract: 8.0,
            elevate: 2.0,
        })
    };
    let body = |hips: Vec3,
                pitch: f32,
                yaw: f32,
                spine: [f32; 4],
                wrists: [Option<Vec3>; 2],
                effort: f32| Key {
        hips,
        pitch,
        yaw,
        spine,
        plant: [wrists[0], wrists[1], feet[0], feet[1]],
        effort,
        ..Key::STAND
    };
    let keys = vec![
        key(0.0, Key::STAND, [DOWN, fist(CARRY_ARM)]),
        // Setting the feet, the knees giving.
        key(
            0.12,
            body(
                Vec3::new(0.0, 0.92, 0.02),
                -10.0,
                -6.0,
                [-6.0, -4.0, 4.0, 2.0],
                [None, Some(Vec3::new(0.22, 0.8, 0.02))],
                0.4,
            ),
            [balance, bail(0.0, 10.0)],
        ),
        // Back past the hip, low.
        key(
            r - 0.15,
            body(
                Vec3::new(0.0, 0.84, 0.07),
                -24.0,
                -16.0,
                [-10.0, -8.0, 8.0, 6.0],
                [None, Some(Vec3::new(0.24, 0.66, 0.26))],
                0.7,
            ),
            [balance, bail(-35.0, 8.0)],
        ),
        // Coming up, the left hand under the bottom.
        key(
            r - 0.06,
            body(
                Vec3::new(0.0, 0.92, 0.0),
                -10.0,
                -4.0,
                [-4.0, -3.0, 2.0, 0.0],
                [
                    Some(Vec3::new(0.04, 0.9, -0.16)),
                    Some(Vec3::new(0.18, 1.0, -0.36)),
                ],
                0.9,
            ),
            [under, curled(bail(50.0, 12.0), -30.0)],
        ),
        // Up and out: the mouth at the fire.
        key(
            r,
            body(
                Vec3::new(0.0, 0.98, -0.04),
                6.0,
                4.0,
                [6.0, 6.0, -6.0, -8.0],
                [
                    Some(Vec3::new(0.02, 1.16, -0.2)),
                    Some(Vec3::new(0.12, 1.38, -0.5)),
                ],
                1.0,
            ),
            [under, curled(bail(80.0, 10.0), -45.0)],
        ),
        key(
            r + 0.14,
            body(
                Vec3::new(0.0, 0.96, -0.02),
                0.0,
                4.0,
                [0.0, 0.0, -2.0, -4.0],
                [
                    Some(Vec3::new(0.02, 1.04, -0.2)),
                    Some(Vec3::new(0.12, 1.24, -0.5)),
                ],
                0.5,
            ),
            [under, curled(bail(70.0, 14.0), -30.0)],
        ),
        key(
            0.8,
            body(
                Vec3::new(0.0, 0.97, 0.0),
                0.0,
                0.0,
                Key::STAND.spine,
                [None, None],
                0.2,
            ),
            [DOWN, bail(10.0, 14.0)],
        ),
        key(1.0, Key::STAND, [DOWN, fist(CARRY_ARM)]),
    ];
    // The bucket turns with the right hand from the upswing to just after the release, and
    // hangs from the fist before and after.
    let grip = [
        (0.0, 0.0),
        (r - 0.12, 0.0),
        (r - 0.04, 1.0),
        (r + 0.12, 1.0),
        (r + 0.3, 0.0),
    ];
    clip(s, BUCKET_THROW, THROW_SECS, false, keys)
        .with_curve("grip", 31, move |ph| keyed(ph, &grip))
        .with_event(r, "water_release", Some("hand_r"))
}

fn war_cry(s: &Skeleton) -> AnimationClip {
    let up = fist(Arm {
        flex: 150.0,
        twist: 0.0,
        abduct: 20.0,
        elbow: 30.0,
        wrist: 0.0,
        protract: 0.0,
        elevate: 16.0,
    });
    let low = fist(Arm {
        flex: 10.0,
        twist: 0.0,
        abduct: 24.0,
        elbow: 50.0,
        wrist: 0.0,
        protract: -6.0,
        elevate: 4.0,
    });
    let shout = |at: f32, lean: f32, fist_z: f32| {
        key(
            at,
            Key {
                spine: [6.0 - lean, 6.0 - lean, -10.0 - lean, -6.0],
                plant: [
                    Some(Vec3::new(-0.38, 1.0, -0.06)),
                    Some(Vec3::new(0.26, 1.9, fist_z)),
                    None,
                    None,
                ],
                effort: 1.0,
                ..Key::STAND
            },
            [low, up],
        )
    };
    let keys = vec![
        stand(0.0),
        // Drawing breath: the chest up, the fist cocked by the ear.
        key(
            0.12,
            Key {
                spine: [4.0, 6.0, 4.0, 4.0],
                plant: [None, Some(Vec3::new(0.24, 1.52, 0.02)), None, None],
                effort: 0.5,
                ..Key::STAND
            },
            [fist(RELAXED), low],
        ),
        shout(0.24, 0.0, -0.1),
        shout(0.4, 8.0, -0.3),
        shout(0.52, 4.0, -0.2),
        shout(0.64, 8.0, -0.3),
        shout(0.74, 4.0, -0.22),
        stand(1.0),
    ];
    let cry = [(0.0, 0.0), (0.2, 1.0), (0.74, 1.0), (0.86, 0.0)];
    clip(s, SHOUTING, SHOUT_SECS, false, keys)
        .with_curve("shout", 31, move |ph| keyed(ph, &cry))
        .with_event(0.2, "shout", Some("head"))
}

fn spring_attack(s: &Skeleton) -> AnimationClip {
    let raised = fist(Arm {
        flex: 140.0,
        twist: 0.0,
        abduct: 10.0,
        elbow: 50.0,
        wrist: 0.0,
        protract: 6.0,
        elevate: 14.0,
    });
    let reach = fist(Arm {
        flex: 70.0,
        twist: 0.0,
        abduct: -4.0,
        elbow: 30.0,
        wrist: 0.0,
        protract: 10.0,
        elevate: 6.0,
    });
    let back = fist(Arm {
        flex: -40.0,
        twist: 0.0,
        abduct: -10.0,
        elbow: 30.0,
        wrist: 0.0,
        protract: -8.0,
        elevate: 0.0,
    });
    let feet = |l: Vec3, r: Vec3| [Some(l), Some(r)];
    let body = |at: f32, hips: Vec3, pitch: f32, legs: [Option<Vec3>; 2], effort: f32| Key {
        at,
        hips,
        pitch,
        spine: [pitch * 0.3, pitch * 0.2, -pitch * 0.4, -pitch * 0.3],
        plant: [None, None, legs[0], legs[1]],
        effort,
        ..Key::STAND
    };
    let stance = feet(Vec3::new(-0.12, 0.08, -0.04), Vec3::new(0.12, 0.08, 0.04));
    let keys = vec![
        stand(0.0),
        // Coiled low.
        key(
            0.18,
            body(0.0, Vec3::new(0.0, 0.6, 0.06), -34.0, stance, 0.8),
            [back, back],
        ),
        // Off the ground, legs driving.
        key(
            0.3,
            Key {
                leg: [[10.0, 2.0, 6.0, -30.0], [6.0, 2.0, 4.0, -30.0]],
                ..body(0.0, Vec3::new(0.0, 1.06, -0.12), -12.0, [None, None], 1.0)
            },
            [reach, raised],
        ),
        // In the air, knees up, the weapon arm high.
        key(
            0.42,
            Key {
                leg: [[60.0, 6.0, 80.0, 0.0], [40.0, 6.0, 70.0, -10.0]],
                ..body(0.0, Vec3::new(0.0, 1.24, -0.28), -6.0, [None, None], 1.0)
            },
            [reach, raised],
        ),
        // Landing wide, low.
        key(
            0.56,
            Key {
                knee: [Vec3::new(-0.3, 0.0, -1.0), Vec3::new(0.3, 0.0, -1.0)],
                ..body(
                    0.0,
                    Vec3::new(0.0, 0.66, -0.22),
                    -26.0,
                    feet(Vec3::new(-0.26, 0.08, -0.5), Vec3::new(0.24, 0.08, 0.02)),
                    0.9,
                )
            },
            [reach, raised],
        ),
        key(
            0.72,
            Key {
                knee: [Vec3::new(-0.3, 0.0, -1.0), Vec3::new(0.3, 0.0, -1.0)],
                ..body(
                    0.0,
                    Vec3::new(0.0, 0.8, -0.2),
                    -14.0,
                    feet(Vec3::new(-0.26, 0.08, -0.5), Vec3::new(0.24, 0.08, 0.02)),
                    0.6,
                )
            },
            [reach, raised],
        ),
        stand(1.0),
    ];
    let floor = [
        (0.0, 0.0),
        (0.24, 0.0),
        (0.28, 1.0),
        (0.54, 1.0),
        (0.58, 0.0),
    ];
    let cry = [(0.0, 0.0), (0.26, 1.0), (0.6, 1.0), (0.72, 0.0)];
    clip(s, SPRINGING, SPRING_SECS, false, keys)
        .with_curve("floor", 31, move |ph| keyed(ph, &floor))
        .with_curve("shout", 31, move |ph| keyed(ph, &cry))
        .with_event(0.28, "spring_takeoff", Some("foot_l"))
        .with_event(0.56, "spring_land", Some("foot_l"))
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        hands_up(s),
        surrender_down(s),
        surrendered(s),
        surrender_up(s),
        carry(s),
        bucket_throw(s),
        war_cry(s),
        spring_attack(s),
    ]
}

/// The states; `legs` puts the walking legs under the ones done on the move.
pub(super) fn states(legs: impl Fn(NodeDef) -> NodeDef) -> Vec<StateDef> {
    let state = |name: &str, node: NodeDef| StateDef {
        name: name.into(),
        node,
        speed: 1.0,
        speed_param: None,
    };
    vec![
        state(HANDS_UP, legs(NodeDef::one_shot(HANDS_UP))),
        state(SURRENDER_DOWN, NodeDef::one_shot(SURRENDER_DOWN)),
        state(SURRENDERED, NodeDef::clip(SURRENDERED)),
        state(SURRENDER_UP, NodeDef::one_shot(SURRENDER_UP)),
        state(BUCKET_THROW, NodeDef::one_shot(BUCKET_THROW)),
        state(SHOUTING, legs(NodeDef::one_shot(SHOUTING))),
        state(SPRINGING, NodeDef::one_shot(SPRINGING)),
    ]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    let up = || Condition::param(SURRENDER, Cmp::Gt, 0.5);
    let down = || Condition::param(SURRENDER, Cmp::Lt, 0.5);
    let mut all = Vec::new();
    for from in READY {
        all.push(TransitionDef::new(from, SURRENDER_DOWN, up(), 0.3));
        all.push(TransitionDef::new(
            from,
            HANDS_UP,
            Condition::trigger(SURRENDER),
            0.1,
        ));
        all.push(TransitionDef::new(
            from,
            SHOUTING,
            Condition::trigger(SHOUT),
            0.15,
        ));
        all.push(TransitionDef::new(
            from,
            SPRINGING,
            Condition::trigger(SPRING),
            0.12,
        ));
    }
    all.extend([
        TransitionDef::new(HANDS_UP, SURRENDER_DOWN, up(), 0.3),
        TransitionDef::new(HANDS_UP, "move", Condition::Finished, 0.35).inertialize(),
        TransitionDef::new(SURRENDER_DOWN, SURRENDERED, Condition::Finished, 0.2),
        TransitionDef::new(SURRENDER_DOWN, SURRENDER_UP, down(), 0.5),
        TransitionDef::new(SURRENDERED, SURRENDER_UP, down(), 0.4),
        TransitionDef::new(SURRENDER_UP, "move", Condition::Finished, 0.35).inertialize(),
        TransitionDef::new(
            "move",
            BUCKET_THROW,
            // Only with a bucket: a child skipping stones and the crowd at the stocks throw
            // on the same trigger, each its own clip.
            Condition::All(vec![
                Condition::trigger(THROW),
                Condition::param(CARRY, Cmp::Gt, 0.05),
                Condition::param(super::water::SKIP, Cmp::Lt, 0.5),
            ]),
            0.12,
        ),
        TransitionDef::new(BUCKET_THROW, "move", Condition::Finished, 0.3).inertialize(),
        TransitionDef::new(SHOUTING, "move", Condition::Finished, 0.35).inertialize(),
        TransitionDef::new(SPRINGING, "move", Condition::Finished, 0.3).inertialize(),
        // Spring out of a war cry.
        TransitionDef::new(SHOUTING, SPRINGING, Condition::trigger(SPRING), 0.12),
    ]);
    // Struck down in the middle of any of them.
    for from in [
        HANDS_UP,
        SURRENDER_DOWN,
        SURRENDERED,
        SURRENDER_UP,
        BUCKET_THROW,
        SHOUTING,
        SPRINGING,
    ] {
        all.push(TransitionDef::new(
            from,
            super::COLLAPSE,
            Condition::param("downed", Cmp::Gt, 0.5),
            0.2,
        ));
    }
    all
}

/// The bucket arm over walking and standing (`move`).
pub(super) fn carrying(base: NodeDef) -> NodeDef {
    NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(NodeDef::clip(CARRY_CLIP)),
        mask: BoneMaskDef {
            bones: vec![
                super::UPPER_ARM[1].to_string(),
                super::CLAVICLE[1].to_string(),
            ],
            include_children: true,
        },
        weight: Weight::param(CARRY),
        additive: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;
    use crate::xform::Xf;

    /// `name`'s model pose at `secs`.
    fn model_at(s: &Skeleton, name: &str, secs: f32) -> Vec<Xf> {
        let clips = clips(s);
        let clip = clips.iter().find(|c| c.name == name).expect(name);
        let mut local = s.rest.clone();
        clip.sample(secs, &ClipBinding::new(clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    fn at(s: &Skeleton, m: &[Xf], bone: &str) -> Vec3 {
        m[s.bone(bone)].t
    }

    #[test]
    fn the_bucket_mouth_faces_the_fire_at_the_release_with_a_hand_under_it() {
        let s = super::super::skeleton();
        let m = model_at(&s, BUCKET_THROW, THROW_RELEASE);
        let hand = m[s.bone("hand_r")];
        let a = crate::props::BUCKET_AXIS.normalize();
        // From the bail to the bottom: back toward the thrower, so the mouth is ahead.
        let down = hand.r * a;
        let bottom = hand.t + hand.r * (crate::build::weapons::GRIP + a * 0.42);
        let left = at(&s, &m, "hand_l");
        assert!(down.z > 0.75, "the bottom toward the thrower: {down}");
        assert!(hand.t.y > 1.25 && hand.t.z < -0.4, "up and out: {}", hand.t);
        assert!(
            left.distance(bottom) < 0.1,
            "the left hand under the bottom: {left} {bottom}"
        );
        // Swung back low past the hip before it.
        let back = model_at(&s, BUCKET_THROW, THROW_RELEASE - 0.25);
        let hb = at(&s, &back, "hand_r");
        assert!(hb.z > 0.12 && hb.y < 0.85, "back low: {hb}");
    }

    #[test]
    fn giving_up_lays_the_weapon_down_and_kneels_with_the_hands_up() {
        let s = super::super::skeleton();
        let m = model_at(&s, SURRENDER_DOWN, WEAPON_DROP);
        let hand = at(&s, &m, "hand_r");
        assert!(
            hand.y < 0.2 && hand.z < 0.05,
            "the weapon hand at the ground ahead: {hand}"
        );
        let m = model_at(&s, SURRENDERED, 1.0);
        let head = at(&s, &m, "head");
        for side in ["hand_l", "hand_r"] {
            let h = at(&s, &m, side);
            assert!(h.y > head.y, "{side} up beside the head: {h} vs {head}");
            assert!((h.x - head.x).abs() > 0.2, "{side} out to the side: {h}");
        }
        for knee in ["lower_leg_l", "lower_leg_r"] {
            let k = at(&s, &m, knee);
            assert!(k.y < 0.15, "{knee} on the ground: {k}");
        }
        assert!(at(&s, &m, "hips").y < 0.65, "kneeling up");
    }

    #[test]
    fn hands_up_while_standing() {
        let s = super::super::skeleton();
        let m = model_at(&s, HANDS_UP, 0.4 * HANDS_UP_SECS);
        let head = at(&s, &m, "head");
        for side in ["hand_l", "hand_r"] {
            assert!(at(&s, &m, side).y > head.y, "{side} up");
        }
        assert!(at(&s, &m, "hips").y > 0.9, "standing");
    }

    #[test]
    fn the_war_cry_raises_a_fist_and_the_spring_leaves_the_ground() {
        let s = super::super::skeleton();
        let m = model_at(&s, SHOUTING, 0.4 * SHOUT_SECS);
        assert!(
            at(&s, &m, "hand_r").y > at(&s, &m, "head").y + 0.15,
            "a fist up"
        );
        let m = model_at(&s, SPRINGING, 0.42 * SPRING_SECS);
        for foot in ["foot_l", "foot_r"] {
            assert!(at(&s, &m, foot).y > 0.2, "{foot} off the ground");
        }
        let m = model_at(&s, SPRINGING, 0.6 * SPRING_SECS);
        let (l, r) = (at(&s, &m, "foot_l"), at(&s, &m, "foot_r"));
        assert!(l.y < 0.12 && r.y < 0.12, "landed: {l} {r}");
        assert!(l.distance(r) > 0.5, "wide: {l} {r}");
    }
}
