//! By the water ([`crate::water`]): fishing from the bank with a rod and line (a bite reeled
//! in on `reel`), sitting on the bank's edge with the legs over the water, a child skipping
//! stones (a sidearm throw on `throw`), and in a boat: sitting, rowing facing the stern, and
//! fishing over the side; on a rope ferry, hauling the punt across hand over hand.
//!
//! The game raises [`FISH`], [`SIT_EDGE`], [`SKIP`], [`ROW`], [`HAUL`] and [`IN_BOAT`] (0 or
//! 1); the module eases its own copies, splitting fishing into standing and seated.

use super::merry::{HandGoal, ik_arms, solved};
use super::*;

/// Fishing with a rod, 0 or 1 (the game's): standing at the bank, or seated in a boat when
/// [`IN_BOAT`] is up too.
pub const FISH: &str = "fish";
/// Sitting on the bank's edge, legs over the water, 0 or 1 (the game's).
pub const SIT_EDGE: &str = "sit_edge";
/// A child skipping stones, 0 or 1 (the game's); its `throw` trigger throws one.
pub const SKIP: &str = "skip";
/// Rowing a boat, seated facing the stern, 0 or 1 (the game's).
pub const ROW: &str = "row";
/// Hauling a rope ferry's punt across hand over hand, standing on its deck facing along the
/// crossing, 0 or 1 (the game's).
pub const HAUL: &str = "haul";
/// In a boat, seated on a thwart, 0 or 1 (the game's): fishing seated, or just sitting.
pub const IN_BOAT: &str = "in_boat";

/// The eased copies the layers follow (this module's), 0..1.
pub const FISHING_STANDING: &str = "fishing_standing";
pub const FISHING_SEATED: &str = "fishing_seated";
pub const SITTING_EDGE: &str = "sitting_edge";
pub const SKIPPING: &str = "skipping";
pub const ROWING: &str = "rowing";
pub const HAULING: &str = "hauling";
/// Seated in a boat doing nothing else.
pub const SITTING: &str = "sitting";
/// A stone in a skipper's right hand (not between the throw and picking up the next), 0 or 1.
pub const HOLDING_STONE: &str = "holding_stone";

/// A bite reeled in, played over the arms of anyone fishing ([`crate::water`] plays it on
/// `reel`).
pub const REEL_CLIP: &str = "water_reel";
/// A sidearm stone throw, low and flat, then stooping for the next ([`crate::water`] plays
/// it on `throw` while skipping).
pub const SKIP_THROW_CLIP: &str = "skip_throw";
/// When the stone leaves the hand, and when the next is in it, s into [`SKIP_THROW_CLIP`].
pub const SKIP_RELEASE: f32 = 0.86;
pub const SKIP_PICKED: f32 = 1.8;
const SKIP_THROW_SECS: f32 = 2.4;

/// A rod's length from the fist to the tip, and its butt behind the fist, m.
pub const ROD_LENGTH: f32 = 2.5;
pub const ROD_BUTT: f32 = 0.3;
/// The right oarlock in the rower's frame (the left mirrors it), m: out at the gunwale, a
/// little toward the stern the rower faces.
pub const OARLOCK: Vec3 = Vec3::new(0.72, 0.42, -0.22);
/// An oar's length inboard of the lock at the handle's end, and outboard to the blade's tip.
pub const OAR_INBOARD: f32 = 0.72;
pub const OAR_OUTBOARD: f32 = 1.75;
/// A ferry's haul rope in the hauler's frame: this far to its right, this high, running
/// along the way it faces, m.
pub const ROPE_X: f32 = 0.32;
pub const ROPE_HEIGHT: f32 = 1.02;
/// How far the water lies below a bank's edge and a boat's deck, m.
pub const WATER_BELOW_BANK: f32 = 0.4;
pub const WATER_BELOW_DECK: f32 = 0.25;

/// The game's parameters (as the layers want them) and the eased copies.
pub const WATER: [&str; 7] = [
    FISHING_STANDING,
    FISHING_SEATED,
    SITTING_EDGE,
    SKIPPING,
    ROWING,
    HAULING,
    SITTING,
];

const FISH_CLIP: &str = "water_fish";
const FISH_SEATED_CLIP: &str = "water_fish_seated";
const SIT_EDGE_CLIP: &str = "water_sit_edge";
const SIT_CLIP: &str = "water_sit";
const ROW_CLIP: &str = "water_row";
const HAUL_CLIP: &str = "water_haul";
const SKIP_CLIP: &str = "water_skip";

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        fish(s),
        fish_seated(s),
        sit_edge(s),
        sit(s),
        row(s),
        haul(s),
        skip(s),
        skip_throw(s),
        reel(s),
    ]
}

/// The pose of `pose` (a [`Key`]'s bones) with the arms of `goals` put where they say by IK.
pub(super) fn with_hands(
    s: &Skeleton,
    pose: Vec<(&'static str, Xf)>,
    goals: impl Fn(&[Xf]) -> [Option<HandGoal>; 2],
) -> Vec<(&'static str, Xf)> {
    let mut local = s.rest.clone();
    for (bone, x) in &pose {
        let i = s.bone(bone);
        local[i].r = x.r;
        if *bone == "hips" {
            local[i].t = x.t;
        }
    }
    ik_arms(s, &mut local, goals);
    pose.into_iter()
        .map(|(name, x)| {
            let mut y = local[s.bone(name)];
            y.t = x.t;
            (name, y)
        })
        .collect()
}

/// Both hands on a rod: the right fist at `grip` round its butt (the thumb along it, so the
/// rod leaves the fist along `dir`), the left a little up it; character frame.
fn rod_hands(grip: Vec3, dir: Vec3, out: Vec3) -> [Option<HandGoal>; 2] {
    let d = dir.normalize();
    let side = |p: Vec3| (p - d * d.dot(p)).normalize();
    let (pr, pl) = (side(-out), side(out));
    let fr = pr.cross(d);
    let fl = d.cross(pl);
    let up = d.cross(out).cross(d).normalize();
    let left = grip + d * 0.25 - up * 0.01;
    [
        Some(HandGoal {
            wrist: left - fl * 0.085,
            fingers: fl,
            palm: pl,
            elbow: (-out * 0.5 + Vec3::NEG_Y * 0.8 + Vec3::Z * 0.3).normalize(),
        }),
        Some(HandGoal {
            wrist: grip - fr * 0.085,
            fingers: fr,
            palm: pr,
            elbow: (out * 0.6 + Vec3::NEG_Y * 0.8 + Vec3::Z * 0.3).normalize(),
        }),
    ]
}

/// Where the right fist holds the rod and which way it points, standing and seated
/// (character frame, m, for a body of standard size).
const ROD_GRIP: [Vec3; 2] = [Vec3::new(0.07, 1.0, -0.3), Vec3::new(0.06, 0.74, -0.32)];
const ROD_DIR: [Vec3; 2] = [Vec3::new(0.05, 0.75, -0.66), Vec3::new(0.04, 0.68, -0.73)];

/// Standing at the bank, feet apart, watching the line.
fn fish_key() -> Key {
    Key {
        at: 0.0,
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.02, 0.0),
        spine: [-4.0, -2.0, 2.0, -10.0],
        leg: [[3.0, 7.0, 6.0, 0.0], [3.0, 7.0, 6.0, 0.0]],
        ..Key::STAND
    }
}

/// Seated on a boat's thwart: the feet on the boards ahead, the hands resting on the thighs.
fn seated_key() -> Key {
    Key {
        at: 0.0,
        hips: Vec3::new(0.0, 0.47, 0.04),
        pitch: 0.0,
        spine: [-2.0, -2.0, 0.0, -4.0],
        leg: [[85.0, 6.0, 85.0, 0.0]; 2],
        plant: [
            Some(Vec3::new(-0.14, 0.56, -0.2)),
            Some(Vec3::new(0.14, 0.56, -0.2)),
            Some(Vec3::new(-0.15, 0.08, -0.44)),
            Some(Vec3::new(0.15, 0.08, -0.44)),
        ],
        knee: [Vec3::NEG_Z; 2],
        elbow: Key::ELBOWS_BACK,
        ..Key::STAND
    }
}

/// A fishing clip over `key`: the rod held out over the water, jigged now and then.
fn fishing(s: &Skeleton, name: &str, key: Key, at: usize) -> AnimationClip {
    let key = Key {
        plant: [None, None, key.plant[2], key.plant[3]],
        ..key
    };
    let keys = [key, Key { at: 1.0, ..key }];
    AnimationClip::from_fn(name, 4.0, 41, true, move |ph| {
        let jig = bump(ph, 0.3, 0.03) + 0.6 * bump(ph, 0.38, 0.03);
        let breath = cycle_sin(ph);
        let k = body_scale(s);
        let pose = Key::sample(s, &keys, ph).1;
        with_hands(s, pose, |_| {
            let dir = (ROD_DIR[at] + Vec3::Y * (0.12 * jig + 0.01 * breath)).normalize();
            rod_hands(ROD_GRIP[at] * k + Vec3::Y * 0.01 * breath, dir, Vec3::X)
        })
    })
}

fn fish(s: &Skeleton) -> AnimationClip {
    fishing(s, FISH_CLIP, fish_key(), 0)
}

fn fish_seated(s: &Skeleton) -> AnimationClip {
    fishing(s, FISH_SEATED_CLIP, seated_key(), 1)
}

/// Sitting in a boat, hands on the thighs, breathing.
fn sit(s: &Skeleton) -> AnimationClip {
    let key = seated_key();
    let keys = [
        key,
        Key {
            at: 0.5,
            spine: [-1.0, -3.0, 0.0, -2.0],
            ..key
        },
        Key { at: 1.0, ..key },
    ];
    AnimationClip::from_fn(SIT_CLIP, 4.0, 41, true, move |ph| {
        Key::sample(s, &keys, ph).1
    })
}

/// Sitting on the bank's edge (the edge under the knees, at the root), the legs hanging over
/// the water and swinging in turn, leaning back on the hands, looking down at the water.
fn sit_edge(s: &Skeleton) -> AnimationClip {
    let base = Key {
        at: 0.0,
        hips: Vec3::new(0.0, 0.1, 0.16),
        pitch: 10.0,
        yaw: 0.0,
        roll: 0.0,
        spine: [-6.0, -4.0, -2.0, -14.0],
        turn: [0.0; 4],
        tilt: [0.0; 4],
        arm: [Arm::HANG; 2],
        leg: [[82.0, 8.0, 80.0, 10.0], [82.0, 8.0, 80.0, 10.0]],
        plant: [
            Some(Vec3::new(-0.24, 0.03, 0.3)),
            Some(Vec3::new(0.24, 0.03, 0.3)),
            None,
            None,
        ],
        knee: [Vec3::NEG_Z; 2],
        elbow: Key::ELBOWS_BACK,
        effort: 0.0,
    };
    AnimationClip::from_fn(SIT_EDGE_CLIP, 5.0, 101, true, move |ph| {
        // The feet swing in turn, twice a loop; the head turns slowly to look along the water.
        let mut key = base;
        for side in 0..2 {
            let swing = cycle_sin(ph * 2.0 + 0.5 * side as f32);
            key.leg[side][2] = 78.0 + 16.0 * swing;
            key.leg[side][3] = 10.0 + 6.0 * swing;
        }
        key.spine[3] = -14.0 + 3.0 * cycle(ph);
        key.yaw = 2.0 * cycle_sin(ph);
        let keys = [key, Key { at: 1.0, ..key }];
        Key::sample(s, &keys, 0.0).1
    })
}

/// Rowing, one stroke a loop, facing the stern: from the catch (leaning toward the stern, the
/// arms out at full reach, the blades in) the legs and back drive the handles in to the ribs,
/// leaning back past upright; the hands drop to lift the blades, push away and come up for
/// the next catch.
fn row(s: &Skeleton) -> AnimationClip {
    let base = Key {
        plant: [
            None,
            None,
            Some(Vec3::new(-0.16, 0.12, -0.55)),
            Some(Vec3::new(0.16, 0.12, -0.55)),
        ],
        ..seated_key()
    };
    let lean = |at: f32, pitch: f32, chest: f32| Key {
        at,
        pitch,
        spine: [chest * 0.5, chest, 0.0, -4.0 - chest * 0.4],
        effort: if pitch > 0.0 { 0.8 } else { 0.2 },
        ..base
    };
    let keys = [
        lean(0.0, -14.0, -6.0),
        lean(0.42, 12.0, 4.0),
        lean(0.55, 8.0, 2.0),
        lean(1.0, -14.0, -6.0),
    ];
    let samples = 61;
    AnimationClip::from_fn(ROW_CLIP, 2.4, samples, true, move |ph| {
        let k = body_scale(s);
        let pose = Key::sample(s, &keys, ph).1;
        // The handles: in along the drive, a drop to lift the blades, out along the recovery,
        // up to bury them.
        let z = keyed(
            ph,
            &[
                (0.0, -0.62),
                (0.42, -0.1),
                (0.5, -0.08),
                (0.94, -0.62),
                (1.0, -0.62),
            ],
        );
        let y = keyed(
            ph,
            &[
                (0.0, 0.72),
                (0.42, 0.73),
                (0.5, 0.63),
                (0.92, 0.63),
                (1.0, 0.72),
            ],
        );
        let x = keyed(ph, &[(0.0, 0.3), (0.42, 0.21), (0.5, 0.21), (1.0, 0.3)]);
        with_hands(s, pose, |_| {
            [0, 1].map(|side| {
                let out = Vec3::X * S[side];
                Some(HandGoal {
                    wrist: (Vec3::new(x * S[side], y, z) - Vec3::Z * 0.085) * k,
                    fingers: Vec3::Z,
                    palm: Vec3::NEG_Y,
                    elbow: (out * 0.7 + Vec3::NEG_Y * 0.4 + Vec3::Z * 0.6).normalize(),
                })
            })
        })
    })
    .with_curve("effort", samples, move |ph| {
        Key::sample(s, &keys, ph).0.effort
    })
    .with_curve("grip", 2, |_| 1.0)
}

/// Hauling a rope ferry across hand over hand: the rope runs along at the right, chest high;
/// each hand reaches ahead along it, takes it and pulls back to the hip while the other goes
/// forward over it, the body leaning back into each pull.
fn haul(s: &Skeleton) -> AnimationClip {
    let base = Key {
        at: 0.0,
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.05, 0.04),
        yaw: -14.0,
        spine: [2.0, 2.0, 0.0, -4.0],
        leg: [[18.0, 4.0, 16.0, 4.0], [-10.0, 6.0, 12.0, -2.0]],
        ..Key::STAND
    };
    let samples = 49;
    AnimationClip::from_fn(HAUL_CLIP, 1.6, samples, true, move |ph| {
        // Two pulls a loop, one a hand.
        let pull = 0.5 + 0.5 * cycle(ph * 2.0 - 0.15);
        let key = Key {
            pitch: 4.0 + 6.0 * pull,
            ..base
        };
        let keys = [key, Key { at: 1.0, ..key }];
        let pose = Key::sample(s, &keys, 0.0).1;
        with_hands(s, pose, |_| {
            [0, 1].map(|side| {
                let q = (ph + 0.5 * side as f32).rem_euclid(1.0);
                // On the rope pulling back for most of the loop, then forward over it.
                let z = keyed(q, &[(0.0, -0.58), (0.55, 0.12), (0.62, 0.14), (1.0, -0.58)]);
                let off = bump(q, 0.8, 0.13);
                let at = Vec3::new(ROPE_X, ROPE_HEIGHT + 0.1 * off, z);
                let fingers = if side == 1 { Vec3::X } else { Vec3::NEG_X };
                Some(HandGoal {
                    wrist: at - fingers * 0.03 + Vec3::Y * 0.07,
                    fingers: (fingers + Vec3::NEG_Y).normalize(),
                    palm: Vec3::NEG_Y,
                    elbow: (Vec3::X * S[side] * 0.4 + Vec3::NEG_Y + Vec3::Z * 0.4).normalize(),
                })
            })
        })
    })
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("effort", samples, |ph| 0.4 + 0.3 * cycle(ph * 2.0 - 0.15))
}

/// The skipper's right arm with a stone in hand, held at the hip.
const STONE_HELD: Arm = Arm {
    flex: 22.0,
    twist: 0.0,
    abduct: -10.0,
    elbow: 55.0,
    wrist: 0.0,
    protract: 0.0,
    elevate: 0.0,
};

/// A child at the water's edge with a stone, bouncing a little, looking out over the water.
fn skip(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn(SKIP_CLIP, 3.0, 61, true, move |ph| {
        let bob = cycle(ph * 2.0);
        let key = Key {
            at: 0.0,
            hips: Vec3::new(0.0, HIPS_HEIGHT - 0.03 - 0.01 * bob, 0.0),
            spine: [-3.0, -2.0, 0.0, -8.0 + 3.0 * cycle_sin(ph)],
            arm: [RELAXED, STONE_HELD],
            leg: [
                [8.0, 5.0, 10.0 + 4.0 * bob, 2.0],
                [-2.0, 5.0, 8.0 + 4.0 * bob, 0.0],
            ],
            yaw: 4.0 * cycle_sin(ph),
            ..Key::STAND
        };
        let keys = [key, Key { at: 1.0, ..key }];
        let k = body_scale(s);
        with_hands(s, Key::sample(s, &keys, 0.0).1, |_| {
            [
                None,
                Some(HandGoal {
                    wrist: (HELD_WRIST + Vec3::Y * 0.01 * bob) * k,
                    fingers: HELD_FINGERS.normalize(),
                    palm: HELD_PALM,
                    elbow: Vec3::new(0.4, -1.0, 0.3).normalize(),
                }),
            ]
        })
    })
}

/// The throwing hand through a skip, `t` s in (character frame, m, for a body of standard
/// size): the wrist, the way the fingers point and the palm faces. Held by the hip, drawn
/// back low behind, whipped round flat at hip height out to the side, let go ahead, across
/// the body after it, empty by the hip, down at the shingle for the next, and held again.
fn throwing_hand(t: f32) -> (Vec3, Vec3, Vec3) {
    const PATH: [(f32, Vec3, Vec3, Vec3); 9] = [
        (0.0, HELD_WRIST, HELD_FINGERS, HELD_PALM),
        (
            0.32,
            Vec3::new(0.42, 0.8, 0.3),
            Vec3::new(0.3, -0.9, 0.3),
            Vec3::NEG_Z,
        ),
        (
            0.7,
            Vec3::new(0.5, 0.76, 0.06),
            Vec3::new(0.7, -0.6, 0.2),
            Vec3::NEG_Z,
        ),
        (
            SKIP_RELEASE,
            Vec3::new(0.44, 0.78, -0.3),
            Vec3::new(1.0, -0.3, -0.3),
            Vec3::NEG_Z,
        ),
        (
            1.1,
            Vec3::new(-0.06, 0.98, -0.42),
            Vec3::new(-0.6, -0.4, -0.7),
            Vec3::new(-0.6, 0.0, 0.8),
        ),
        (1.42, Vec3::new(0.22, 0.84, -0.1), Vec3::NEG_Y, Vec3::NEG_X),
        (
            SKIP_PICKED - 0.05,
            Vec3::new(0.2, 0.14, -0.3),
            Vec3::new(0.0, -1.0, -0.3),
            Vec3::NEG_X,
        ),
        (2.1, HELD_WRIST, HELD_FINGERS, HELD_PALM),
        (SKIP_THROW_SECS, HELD_WRIST, HELD_FINGERS, HELD_PALM),
    ];
    hand_along(&PATH, t)
}

/// A hand `t` s along `path` (times, wrists, fingers, palms), eased from key to key.
pub(super) fn hand_along(path: &[(f32, Vec3, Vec3, Vec3)], t: f32) -> (Vec3, Vec3, Vec3) {
    let i = path
        .iter()
        .rposition(|p| p.0 <= t)
        .unwrap_or(0)
        .min(path.len() - 2);
    let (a, b) = (path[i], path[i + 1]);
    let w = smooth01(((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0));
    (
        a.1.lerp(b.1, w),
        a.2.lerp(b.2, w).normalize(),
        a.3.lerp(b.3, w).normalize_or(Vec3::NEG_Z),
    )
}

/// A stone held by the hip, ready (character frame, m): the wrist, fingers and palm.
pub(super) const HELD_WRIST: Vec3 = Vec3::new(0.2, 0.86, -0.2);
pub(super) const HELD_FINGERS: Vec3 = Vec3::new(0.1, -0.6, -0.8);
pub(super) const HELD_PALM: Vec3 = Vec3::new(-1.0, 0.3, 0.0);

/// Skipping a stone: crouch and turn back with the arm drawn out low behind, whip it round
/// flat and sidearm at hip height to let go ahead, follow through across, watch it go, then
/// stoop for the next and stand.
fn skip_throw(s: &Skeleton) -> AnimationClip {
    let at = |t: f32| t / SKIP_THROW_SECS;
    let feet = [
        Some(Vec3::new(-0.13, 0.08, -0.14)),
        Some(Vec3::new(0.15, 0.08, 0.1)),
    ];
    let start = Key {
        at: 0.0,
        arm: [RELAXED, STONE_HELD],
        ..Key::STAND
    };
    let set = Key {
        at: at(0.32),
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.08, 0.02),
        pitch: -8.0,
        yaw: -30.0,
        roll: 4.0,
        spine: [-6.0, -4.0, 2.0, -2.0],
        turn: [0.0; 4],
        tilt: [0.0; 4],
        arm: [
            Arm {
                flex: 45.0,
                abduct: 10.0,
                elbow: 30.0,
                ..Arm::HANG
            },
            Arm {
                flex: -25.0,
                twist: 0.0,
                abduct: 45.0,
                elbow: 50.0,
                wrist: -10.0,
                protract: -8.0,
                elevate: 4.0,
            },
        ],
        leg: [[22.0, 4.0, 30.0, 6.0], [-6.0, 6.0, 28.0, 0.0]],
        plant: [None, None, feet[0], feet[1]],
        knee: [Vec3::NEG_Z; 2],
        elbow: Key::ELBOWS_BACK,
        effort: 0.4,
    };
    let whip = Key {
        at: at(SKIP_RELEASE - 0.03),
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.11, -0.02),
        pitch: -12.0,
        yaw: 8.0,
        roll: -6.0,
        arm: [
            Arm {
                flex: 10.0,
                abduct: 30.0,
                elbow: 40.0,
                ..Arm::HANG
            },
            Arm {
                flex: 30.0,
                twist: 0.0,
                abduct: 40.0,
                elbow: 18.0,
                wrist: 10.0,
                protract: 10.0,
                elevate: 0.0,
            },
        ],
        effort: 1.0,
        ..set
    };
    let follow = Key {
        at: at(1.1),
        yaw: 30.0,
        pitch: -14.0,
        roll: -2.0,
        arm: [
            Arm {
                flex: -20.0,
                abduct: 20.0,
                elbow: 30.0,
                ..Arm::HANG
            },
            Arm {
                flex: 75.0,
                twist: 0.0,
                abduct: -10.0,
                elbow: 35.0,
                wrist: 0.0,
                protract: 14.0,
                elevate: 0.0,
            },
        ],
        leg: [[30.0, 4.0, 34.0, 8.0], [-14.0, 6.0, 20.0, -6.0]],
        effort: 0.5,
        ..whip
    };
    let watch = Key {
        at: at(1.42),
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.05, 0.0),
        pitch: -4.0,
        yaw: 10.0,
        roll: 0.0,
        spine: [-3.0, -2.0, 0.0, -6.0],
        arm: [
            RELAXED,
            Arm {
                flex: 20.0,
                abduct: -5.0,
                elbow: 40.0,
                ..Arm::HANG
            },
        ],
        leg: [[16.0, 5.0, 16.0, 4.0], [-6.0, 6.0, 12.0, 0.0]],
        effort: 0.1,
        ..follow
    };
    let stoop = Key {
        at: at(SKIP_PICKED - 0.05),
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.36, 0.14),
        pitch: -40.0,
        yaw: 8.0,
        spine: [-20.0, -14.0, -6.0, -10.0],
        arm: [
            Arm {
                flex: 30.0,
                abduct: 6.0,
                elbow: 30.0,
                ..Arm::HANG
            },
            Arm {
                flex: 70.0,
                abduct: 0.0,
                elbow: 10.0,
                ..Arm::HANG
            },
        ],
        leg: [[70.0, 8.0, 95.0, 20.0], [60.0, 8.0, 100.0, 22.0]],
        effort: 0.3,
        ..watch
    };
    let keys = [
        start,
        set,
        whip,
        follow,
        watch,
        stoop,
        Key { at: 1.0, ..start },
    ];
    let samples = (SKIP_THROW_SECS * 30.0) as usize + 1;
    AnimationClip::from_fn(
        SKIP_THROW_CLIP,
        SKIP_THROW_SECS,
        samples,
        false,
        move |ph| {
            let pose = Key::sample(s, &keys, ph).1;
            let k = body_scale(s);
            let (wrist, fingers, palm) = throwing_hand(ph * SKIP_THROW_SECS);
            with_hands(s, pose, |_| {
                [
                    None,
                    Some(HandGoal {
                        wrist: wrist * k,
                        fingers,
                        palm,
                        elbow: Vec3::new(0.4, -1.0, 0.3).normalize(),
                    }),
                ]
            })
        },
    )
    .with_curve("effort", samples, move |ph| {
        Key::sample(s, &keys, ph).0.effort
    })
    .with_event(at(SKIP_RELEASE), "stone_release", Some("hand_r"))
}

/// A bite reeled in (over the arms and trunk of the fishing pose, standing or seated): the
/// rod struck up near upright, held high and pumped twice against the fish, lifted to swing it out,
/// and back down to fish again.
fn reel(s: &Skeleton) -> AnimationClip {
    // The rod's grip and direction in the chest's frame, from the standing pose.
    let (grip_c, dir_c, out_c) = {
        let keys = [
            fish_key(),
            Key {
                at: 1.0,
                ..fish_key()
            },
        ];
        let pose = Key::sample(s, &keys, 0.0).1;
        let mut local = s.rest.clone();
        for (bone, x) in &pose {
            let i = s.bone(bone);
            local[i].r = x.r;
            if *bone == "hips" {
                local[i].t = x.t;
            }
        }
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        let chest = model[s.bone("chest")];
        let inv = chest.r.inverse();
        (
            inv * (ROD_GRIP[0] * body_scale(s) - chest.t),
            inv * ROD_DIR[0].normalize(),
            inv * Vec3::X,
        )
    };
    let samples = 79;
    let up = [
        (0.0, 0.0),
        (0.08, 20.0),
        (0.2, 13.0),
        (0.32, 21.0),
        (0.44, 12.0),
        (0.56, 21.0),
        (0.72, 27.0),
        (0.82, 23.0),
        (1.0, 0.0),
    ];
    AnimationClip::from_fn(REEL_CLIP, 2.6, samples, false, move |ph| {
        let a = keyed(ph, &up);
        let lift = a / 27.0;
        let mut p = PoseBuilder::new(s);
        spine(
            &mut p,
            [
                -3.0 + 4.0 * lift,
                -1.0 + 5.0 * lift,
                2.0,
                -10.0 + 8.0 * lift,
            ],
            [0.0; 4],
            [0.0; 4],
        );
        solved(s, &mut p, |model| {
            let chest = model[s.bone("chest")];
            let tilt = Quat::from_axis_angle(out_c, a.to_radians());
            let grip = chest.transform_point(grip_c + Vec3::new(0.0, 0.1, 0.08) * lift);
            rod_hands(grip, chest.r * (tilt * dir_c), chest.r * out_c)
        })
    })
    .with_curve("effort", samples, move |ph| keyed(ph, &up) / 27.0)
}

pub(super) fn layer(base: NodeDef, clip: &str, bones: &[&str], weight: &str) -> NodeDef {
    NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(NodeDef::clip(clip)),
        mask: BoneMaskDef {
            bones: bones.iter().map(|b| b.to_string()).collect(),
            include_children: true,
        },
        weight: Weight::param(weight),
        additive: false,
    }
}

/// The waterside's layers over `base`, each over the whole body.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let base = layer(base, SKIP_CLIP, &["hips"], SKIPPING);
    let base = layer(base, SIT_EDGE_CLIP, &["hips"], SITTING_EDGE);
    let base = layer(base, FISH_CLIP, &["hips"], FISHING_STANDING);
    let base = layer(base, SIT_CLIP, &["hips"], SITTING);
    let base = layer(base, FISH_SEATED_CLIP, &["hips"], FISHING_SEATED);
    let base = layer(base, ROW_CLIP, &["hips"], ROWING);
    layer(base, HAUL_CLIP, &["hips"], HAULING)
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

    /// The right fist and the way its thumb (the rod) points.
    fn rod(s: &Skeleton, m: &[Xf]) -> (Vec3, Vec3) {
        let hand = m[s.bone("hand_r")];
        (
            hand.t + hand.r * super::super::super::weapons::GRIP,
            hand.r * super::super::super::weapons::HANDLE_AXIS,
        )
    }

    #[test]
    fn a_fisher_holds_the_rod_out_and_up_in_both_hands() {
        let s = super::super::skeleton();
        for clip in [fish(&s), fish_seated(&s)] {
            let m = posed(&s, &clip, 0.5);
            let (fist, dir) = rod(&s, &m);
            assert!(
                dir.y > 0.35 && dir.z < -0.6,
                "{}: rod out and up: {dir}",
                clip.name
            );
            // The left hand is on the rod, up from the right.
            let left = m[s.bone("hand_l")];
            let lf = left.t + left.r * super::super::super::weapons::GRIP;
            let d = lf - fist;
            let off = (d - dir * dir.dot(d)).length();
            assert!(
                off < 0.05 && dir.dot(d) > 0.18,
                "{}: left on the rod: {off}",
                clip.name
            );
        }
    }

    #[test]
    fn a_strike_lifts_the_rod_and_it_comes_back_down() {
        let s = super::super::skeleton();
        let clip = reel(&s);
        let (_, rest) = rod(&s, &posed(&s, &clip, 0.0));
        let (_, struck) = rod(&s, &posed(&s, &clip, 0.72 * 2.6));
        assert!(
            struck.y > rest.y + 0.15 && struck.z < 0.0,
            "struck up: {rest} -> {struck}"
        );
        let (_, end) = rod(&s, &posed(&s, &clip, 2.6));
        assert!((end - rest).length() < 0.05, "back down");
    }

    #[test]
    fn sitters_sit_and_rowers_pull_the_handles_in_to_the_ribs() {
        let s = super::super::skeleton();
        let h = s.bone("hips");
        let edge = posed(&s, &sit_edge(&s), 1.0);
        assert!(edge[h].t.y < 0.2, "on the edge: {}", edge[h].t);
        let foot = edge[s.bone("foot_l")].t;
        assert!(foot.y < -0.2 && foot.z < 0.0, "legs over the water: {foot}");
        let row = row(&s);
        let catch = posed(&s, &row, 0.0);
        let finish = posed(&s, &row, 0.42 * 2.4);
        for side in 0..2 {
            let (c, f) = (catch[s.bone(HAND[side])].t, finish[s.bone(HAND[side])].t);
            assert!(c.z < f.z - 0.35, "hand {side} drawn in: {c} -> {f}");
        }
        assert!(finish[h].t.y < 0.55 && catch[h].t.y < 0.55, "seated");
    }

    #[test]
    fn a_skipped_stone_leaves_the_hand_low_and_out_to_the_side() {
        let s = super::super::skeleton();
        let clip = skip_throw(&s);
        let m = posed(&s, &clip, SKIP_RELEASE);
        let hand = m[s.bone("hand_r")].t;
        assert!(hand.y < 1.1 && hand.y > 0.5, "low: {hand}");
        let stoop = posed(&s, &clip, SKIP_PICKED - 0.1);
        assert!(stoop[s.bone("hand_r")].t.y < 0.35, "stoops for the next");
    }
}
