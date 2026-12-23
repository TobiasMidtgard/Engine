//! A villager's day at its spots ([`engine_world::UseSpot`]): sitting down on a chair and
//! getting up, lying down in bed and sleeping, striking at an anvil, hoeing a field, leaning
//! on a wall, and climbing ladders up and down. NPC schedules say what a person does by the
//! spot's action: an animation parameter of that name (`sit`, `sleep`, `hammer`, `hoe`,
//! `lean`) is 1 while it is used, and `climb` is 1 while crossing a ladder.
//!
//! Sitting down, sitting and getting up, and hoeing are motion capture from the CMU Graphics
//! Lab Motion Capture Database (fetched, see [`crate::mocap`]); without the files they are
//! posed here with the same names, as sleeping, smithing, leaning and climbing are (the
//! database's ladders are stepladders climbed holding the rails).
//!
//! Where things are, from the spot (on the floor where the person stands, facing −Z): a seat
//! [`SEAT_HEIGHT`] high, its middle [`SEAT_BACK`] behind the spot; a bed's mattress
//! [`MATTRESS_HEIGHT`] high under the hips, the feet toward −Z and the head toward +Z; an
//! anvil's face at [`ANVIL_FACE`]; a wall [`WALL_BEHIND`] behind a leaning person; ladder
//! rungs [`RUNG_SPACING`] apart in a plane [`RUNG_AHEAD`] in front of a climber, who rises
//! [`LADDER_RISE`] m/s at pace 1 (the body module paces the clip to how fast the person
//! actually moves: `ladder_pace`, and `ladder_dir` up or down).

use engine_core::prelude::*;

use super::{Arm, Key, RELAXED};
use crate::build::keyed;
use crate::clip::AnimationClip;
use crate::graph::{Blend1dChild, Cmp, Condition, NodeDef, StateDef, TransitionDef};
use crate::mocap::{Take, cmu, humanoid_clip};
use crate::skeleton::Skeleton;
use crate::xform::Xf;

/// The parameters spots and ladders raise (0 or 1).
pub const SIT: &str = "sit";
pub const SLEEP: &str = "sleep";
pub const HAMMER: &str = "hammer";
pub const HOE: &str = "hoe";
pub const LEAN: &str = "lean";
pub const CLIMB: &str = "climb";
/// Which way a climber goes (−1 down, 1 up) and how fast against the clip (1 at
/// [`LADDER_RISE`]); the body module writes both from the person's motion.
pub const LADDER_DIR: &str = "ladder_dir";
pub const LADDER_PACE: &str = "ladder_pace";

/// The clips (and graph states of the same names).
pub const SIT_DOWN: &str = "sit_down";
pub const SEATED: &str = "seated";
pub const SIT_UP: &str = "sit_up";
pub const LIE_DOWN: &str = "lie_down";
pub const ASLEEP: &str = "asleep";
pub const GET_OUT_OF_BED: &str = "get_out_of_bed";
/// How long getting out of bed takes (s). It ends standing on the spot, facing −Z as it
/// stood before lying down: the root does not move.
pub const OUT_OF_BED_SECS: f32 = 2.0;
pub const HAMMERING: &str = "hammering";
pub const HOEING: &str = "hoeing";
pub const LEANING: &str = "leaning";
pub const LADDER_UP: &str = "ladder_up";
pub const LADDER_DOWN: &str = "ladder_down";
/// The graph state that climbs (by [`LADDER_DIR`]).
pub const LADDER: &str = "ladder";

/// A seat's height and how far its middle is behind the spot, meters.
pub const SEAT_HEIGHT: f32 = 0.45;
pub const SEAT_BACK: f32 = 0.38;
/// A bed's mattress top, meters (the hips lie over the spot).
pub const MATTRESS_HEIGHT: f32 = 0.5;
/// Where the hammer meets the work on an anvil, from the spot, meters.
pub const ANVIL_FACE: Vec3 = Vec3::new(0.04, 0.78, -0.46);
/// How far behind a leaning person the wall is, meters.
pub const WALL_BEHIND: f32 = 0.24;
/// Ladder rungs: spacing, and how far in front of the climber's spot their plane is, meters.
pub const RUNG_SPACING: f32 = 0.3;
pub const RUNG_AHEAD: f32 = 0.12;
/// How fast a climber rises at pace 1, m/s.
pub const LADDER_RISE: f32 = 0.32;

/// The motion-capture files and stretches (seconds into the file).
const SIT_FILE: &str = "14_31";
const SIT_MEASURE: (f32, f32) = (3.0, 6.6);
const HOE_FILE: &str = "80_34";
pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let mocap = |id: &str, take: Take| {
        let bvh = cmu(id)?;
        humanoid_clip(&bvh, s, &take).map(|(clip, _)| clip)
    };
    let seated = |t: Take| {
        t.measured(SIT_MEASURE.0, SIT_MEASURE.1)
            .seated_at(0.0, SEAT_BACK)
    };
    let on_seat = |clip| on_furniture(clip, s, SEAT_HEIGHT + 0.12);
    let on_bed = |clip| on_furniture(clip, s, MATTRESS_HEIGHT + 0.1);
    vec![
        on_seat(
            mocap(SIT_FILE, seated(Take::new(SIT_DOWN, 1.45, 2.9))).unwrap_or_else(|| sit_down(s)),
        ),
        on_seat(
            mocap(SIT_FILE, seated(Take::new(SEATED, 3.0, 6.6).looped(0.6)))
                .unwrap_or_else(|| sitting(s)),
        ),
        on_seat(mocap(SIT_FILE, seated(Take::new(SIT_UP, 6.7, 7.75))).unwrap_or_else(|| sit_up(s))),
        on_bed(lie_down(s, LIE_DOWN, false)),
        on_bed(asleep(s)),
        on_bed(lie_down(s, GET_OUT_OF_BED, true)),
        hammering(s),
        mocap(HOE_FILE, Take::new(HOEING, 7.1, 11.1).looped(0.4)).unwrap_or_else(|| hoeing(s)),
        leaning(s),
        climbing(s, LADDER_UP, 1.0),
        climbing(s, LADDER_DOWN, -1.0),
    ]
}

/// `clip` with a [`FURNITURE`](crate::animator::FURNITURE) curve from how far its hips have
/// come down from standing to `seated` (their height on the seat or mattress): 0 standing, 1
/// sat, so every build sits on the same seat and lies on the same mattress.
fn on_furniture(clip: AnimationClip, s: &Skeleton, seated: f32) -> AnimationClip {
    let stand = super::HIPS_HEIGHT * super::body_scale(s);
    let hips = clip
        .tracks
        .iter()
        .find(|t| t.bone == "hips")
        .map(|t| t.translation.clone());
    let keys = (clip.duration * 30.0) as usize + 1;
    let duration = clip.duration;
    clip.with_curve(crate::animator::FURNITURE, keys, |ph| {
        let y = hips
            .as_ref()
            .and_then(|t| t.sample(ph * duration))
            .map_or(seated, |h| h.y);
        let u = ((stand - y) / (stand - seated).max(1e-3)).clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    })
}

/// The pose of one key on its own: joint angles, with planted hands and feet held by IK.
fn pose(s: &Skeleton, k: Key) -> Vec<(&'static str, Xf)> {
    Key::sample(s, &[Key { at: 0.0, ..k }, Key { at: 1.0, ..k }], 0.0).1
}

/// A clip through `keys` (sorted by phase), with their effort.
fn through(s: &Skeleton, name: &str, secs: f32, looping: bool, keys: &[Key]) -> AnimationClip {
    let samples = (secs * 30.0) as usize + 1;
    AnimationClip::from_fn(name, secs, samples, looping, |ph| {
        Key::sample(s, keys, ph).1
    })
    .with_curve("effort", samples, |ph| Key::sample(s, keys, ph).0.effort)
}

/// Feet on the floor where a sitter stands before and after.
const SIT_FEET: [Vec3; 2] = [Vec3::new(-0.12, 0.08, -0.04), Vec3::new(0.12, 0.08, -0.04)];

fn seat_key(breath: f32) -> Key {
    Key {
        at: 1.0,
        hips: Vec3::new(0.0, SEAT_HEIGHT + 0.075, SEAT_BACK),
        pitch: -4.0 + breath,
        spine: [-4.0, -2.0 - breath, 2.0, -4.0],
        // Forearms on the thighs.
        arm: [Arm {
            flex: 40.0,
            twist: -10.0,
            abduct: -10.0,
            elbow: 55.0 + 2.0 * breath,
            wrist: 12.0,
            protract: 4.0,
            elevate: 0.0,
        }; 2],
        leg: [[88.0, 5.0, 92.0, 2.0]; 2],
        plant: [None, None, Some(SIT_FEET[0]), Some(SIT_FEET[1])],
        knee: [Vec3::NEG_Z; 2],
        effort: 0.0,
        ..Key::STAND
    }
}

fn stand_key(at: f32) -> Key {
    Key {
        at,
        plant: [None, None, Some(SIT_FEET[0]), Some(SIT_FEET[1])],
        arm: [RELAXED; 2],
        ..Key::STAND
    }
}

/// Lowering onto a seat behind: hips back over the heels, trunk forward, arms out to balance.
fn sit_down(s: &Skeleton) -> AnimationClip {
    let reaching = Key {
        at: 0.5,
        hips: Vec3::new(0.0, 0.7, 0.24),
        pitch: -30.0,
        spine: [-8.0, -4.0, 2.0, 8.0],
        arm: [Arm {
            flex: 28.0,
            elbow: 35.0,
            ..RELAXED
        }; 2],
        leg: [[70.0, 5.0, 85.0, 10.0]; 2],
        effort: 0.5,
        ..seat_key(0.0)
    };
    through(
        s,
        SIT_DOWN,
        1.4,
        false,
        &[
            stand_key(0.0),
            reaching,
            Key {
                at: 1.0,
                ..seat_key(0.0)
            },
        ],
    )
}

/// Seated, breathing.
fn sitting(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn(SEATED, 4.0, 41, true, |ph| {
        pose(s, seat_key(crate::build::cycle_sin(ph)))
    })
}

/// Up off a seat: lean well forward over the feet, then push up.
fn sit_up(s: &Skeleton) -> AnimationClip {
    let over = Key {
        at: 0.4,
        hips: Vec3::new(0.0, 0.62, 0.26),
        pitch: -38.0,
        spine: [-10.0, -4.0, 4.0, 10.0],
        arm: [Arm {
            flex: 20.0,
            elbow: 30.0,
            ..RELAXED
        }; 2],
        leg: [[85.0, 5.0, 95.0, 14.0]; 2],
        effort: 0.8,
        ..seat_key(0.0)
    };
    through(
        s,
        SIT_UP,
        1.2,
        false,
        &[
            Key {
                at: 0.0,
                ..seat_key(0.0)
            },
            over,
            stand_key(1.0),
        ],
    )
}

/// Lying on the back on a mattress, the head toward +Z on a pillow, breathing slowly.
fn lying(breath: f32) -> Key {
    Key {
        at: 1.0,
        hips: Vec3::new(0.0, MATTRESS_HEIGHT + 0.1, 0.0),
        pitch: 90.0,
        spine: [1.0 - breath, -breath, -14.0, -10.0],
        arm: [Arm {
            flex: -2.0,
            twist: -10.0,
            abduct: -22.0,
            elbow: 8.0 + breath,
            wrist: 0.0,
            protract: 0.0,
            elevate: 0.0,
        }; 2],
        leg: [[4.0, 5.0, 8.0, -30.0], [2.0, 7.0, 12.0, -30.0]],
        plant: [None; 4],
        knee: [Vec3::Y; 2],
        effort: 0.0,
        ..Key::STAND
    }
}

fn asleep(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn(ASLEEP, 5.0, 51, true, |ph| {
        pose(s, lying(2.0 * crate::build::cycle_sin(ph)))
    })
    .with_curve("floor", 2, |_| 1.0)
}

/// Into bed from standing over the spot: sit down on the mattress, swing the legs up straight
/// along it, lean back on the elbows and lie down. `out` plays it the other way: getting up.
fn lie_down(s: &Skeleton, name: &str, out: bool) -> AnimationClip {
    let m = MATTRESS_HEIGHT;
    let hands_behind = Arm {
        flex: -30.0,
        twist: 0.0,
        abduct: -6.0,
        elbow: 12.0,
        wrist: -55.0,
        protract: -6.0,
        elevate: 6.0,
    };
    let keys = [
        Key {
            arm: [RELAXED; 2],
            ..Key {
                at: 0.0,
                ..Key::STAND
            }
        },
        // Sat on the mattress, the legs along it, leaning on the hands behind.
        Key {
            at: 0.35,
            hips: Vec3::new(0.0, m + 0.1, 0.04),
            pitch: 4.0,
            spine: [-6.0, -4.0, 0.0, -4.0],
            arm: [hands_behind; 2],
            leg: [[86.0, 4.0, 8.0, -20.0], [84.0, 6.0, 12.0, -20.0]],
            plant: [
                Some(Vec3::new(-0.2, m + 0.03, 0.3)),
                Some(Vec3::new(0.2, m + 0.03, 0.3)),
                None,
                None,
            ],
            knee: [Vec3::Y; 2],
            effort: 0.4,
            ..Key::STAND
        },
        Key {
            at: 0.55,
            hips: Vec3::new(0.0, m + 0.1, 0.02),
            pitch: 22.0,
            spine: [-6.0, -4.0, -2.0, -8.0],
            arm: [hands_behind; 2],
            leg: [[66.0, 4.0, 6.0, -20.0], [64.0, 6.0, 10.0, -20.0]],
            plant: [
                Some(Vec3::new(-0.22, m + 0.03, 0.34)),
                Some(Vec3::new(0.22, m + 0.03, 0.34)),
                None,
                None,
            ],
            knee: [Vec3::Y; 2],
            effort: 0.3,
            ..Key::STAND
        },
        // On the elbows.
        Key {
            at: 0.78,
            hips: Vec3::new(0.0, m + 0.1, 0.0),
            pitch: 58.0,
            spine: [-4.0, -4.0, -10.0, -14.0],
            arm: [Arm {
                flex: -50.0,
                elbow: 80.0,
                ..hands_behind
            }; 2],
            leg: [[30.0, 5.0, 10.0, -25.0], [28.0, 7.0, 14.0, -25.0]],
            effort: 0.2,
            ..Key::STAND
        },
        lying(0.0),
    ];
    let samples = 2 * 30 + 1;
    let floor = [(0.0, 0.0), (0.15, 0.0), (0.3, 1.0), (1.0, 1.0)];
    let at = move |ph: f32| if out { 1.0 - ph } else { ph };
    AnimationClip::from_fn(
        name,
        if out { OUT_OF_BED_SECS } else { 2.4 },
        samples,
        false,
        |ph| Key::sample(s, &keys, at(ph)).1,
    )
    .with_curve("floor", 25, move |ph| keyed(at(ph), &floor))
    .with_curve("effort", 25, |ph| Key::sample(s, &keys, at(ph)).0.effort)
}

/// Where the hammering fist is (from the spot, meters) through a blow: raised over the
/// shoulder, down onto the work, a little bounce, and up again.
const HAMMER_FIST: [(f32, Vec3); 5] = [
    (0.0, Vec3::new(0.38, 1.5, 0.0)),
    (0.28, Vec3::new(0.4, 1.55, 0.03)),
    (0.42, Vec3::new(0.14, 1.0, -0.33)),
    (0.52, Vec3::new(0.15, 1.06, -0.31)),
    (1.0, Vec3::new(0.38, 1.5, 0.0)),
];
/// Seconds per blow.
const HAMMER_SECS: f32 = 1.1;

/// A smith at an anvil: feet apart, left foot forward, the left hand holding the work with
/// tongs, the right striking with a hand hammer once a second or so, the body behind it.
fn hammering(s: &Skeleton) -> AnimationClip {
    let fist = |ph: f32| {
        let i = HAMMER_FIST
            .windows(2)
            .position(|w| ph <= w[1].0)
            .unwrap_or(HAMMER_FIST.len() - 2);
        let (a, b) = (HAMMER_FIST[i], HAMMER_FIST[i + 1]);
        let w = ((ph - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
        // Accelerating down, easing everywhere else.
        let w = if i == 1 {
            w * w
        } else {
            w * w * (3.0 - 2.0 * w)
        };
        a.1.lerp(b.1, w)
    };
    let key = |ph: f32| {
        let down = keyed(
            ph,
            &[
                (0.0, 0.0),
                (0.28, -0.2),
                (0.42, 1.0),
                (0.6, 0.7),
                (1.0, 0.0),
            ],
        );
        Key {
            at: 0.0,
            hips: Vec3::new(0.0, 0.93 - 0.03 * down, 0.02),
            pitch: -12.0 - 4.0 * down,
            yaw: -6.0 + 8.0 * down,
            spine: [-6.0 - 4.0 * down, -6.0 - 6.0 * down, 4.0, 10.0 + 4.0 * down],
            arm: [
                Arm {
                    flex: 45.0,
                    twist: -30.0,
                    abduct: -10.0,
                    elbow: 70.0,
                    wrist: 0.0,
                    protract: 6.0,
                    elevate: 0.0,
                },
                Arm {
                    flex: 120.0 - 70.0 * down,
                    twist: 10.0,
                    abduct: 10.0,
                    elbow: 110.0 - 70.0 * down,
                    wrist: -30.0 + 40.0 * down,
                    protract: 8.0,
                    elevate: 10.0 * (1.0 - down),
                },
            ],
            leg: [[18.0, 6.0, 20.0, 0.0], [-8.0, 8.0, 14.0, 0.0]],
            plant: [
                Some(Vec3::new(-0.13, 0.87, -0.36)),
                Some(fist(ph)),
                Some(Vec3::new(-0.16, 0.08, -0.22)),
                Some(Vec3::new(0.18, 0.08, 0.14)),
            ],
            knee: [Vec3::NEG_Z; 2],
            effort: 0.3 + 0.6 * down.max(0.0),
            ..Key::STAND
        }
    };
    let samples = (HAMMER_SECS * 30.0) as usize + 1;
    AnimationClip::from_fn(HAMMERING, HAMMER_SECS, samples, true, |ph| pose(s, key(ph)))
        .with_curve("effort", samples, move |ph| key(ph).effort)
        .with_event(0.42, "strike", Some("hand_r"))
}

/// Hoeing a field: a long-handled hoe chopped in front and drawn back, stepping on.
fn hoeing(s: &Skeleton) -> AnimationClip {
    let key = |ph: f32| {
        let chop = keyed(ph, &[(0.0, 0.0), (0.35, 1.0), (0.5, 0.9), (1.0, 0.0)]);
        let reach = Vec3::new(0.0, 1.2 - 0.25 * chop, -0.25 - 0.25 * chop);
        Key {
            at: 0.0,
            hips: Vec3::new(0.0, 0.95 - 0.03 * chop, 0.02),
            pitch: -10.0 - 12.0 * chop,
            spine: [-4.0 - 6.0 * chop, -4.0 - 6.0 * chop, 4.0, 8.0 + 4.0 * chop],
            arm: [Arm {
                flex: 50.0,
                twist: 0.0,
                abduct: -20.0,
                elbow: 60.0,
                wrist: 0.0,
                protract: 8.0,
                elevate: 0.0,
            }; 2],
            leg: [[16.0, 4.0, 16.0, 0.0], [-6.0, 6.0, 10.0, 0.0]],
            plant: [
                Some(reach + Vec3::new(-0.04, -0.05, -0.12)),
                Some(reach + Vec3::new(0.06, 0.12, 0.08)),
                Some(Vec3::new(-0.14, 0.08, -0.18)),
                Some(Vec3::new(0.16, 0.08, 0.16)),
            ],
            knee: [Vec3::NEG_Z; 2],
            effort: 0.2 + 0.5 * chop,
            ..Key::STAND
        }
    };
    AnimationClip::from_fn(HOEING, 1.6, 49, true, |ph| pose(s, key(ph))).with_curve(
        "effort",
        49,
        move |ph| key(ph).effort,
    )
}

/// Leaning back on a wall, arms folded, the right ankle crossed over the left.
fn leaning(s: &Skeleton) -> AnimationClip {
    let key = |ph: f32| {
        let breath = crate::build::cycle_sin(ph);
        Key {
            at: 0.0,
            hips: Vec3::new(0.0, 0.93, WALL_BEHIND - 0.14),
            pitch: 9.0,
            yaw: 4.0,
            spine: [-3.0, -2.0 - breath, 2.0, -5.0],
            arm: [
                Arm {
                    flex: 35.0 + 1.5 * breath,
                    twist: 80.0,
                    abduct: -30.0,
                    elbow: 95.0,
                    wrist: 4.0,
                    protract: 2.0,
                    elevate: 1.0 + breath,
                },
                Arm {
                    flex: 30.0 + 1.5 * breath,
                    twist: 80.0,
                    abduct: -30.0,
                    elbow: 84.0,
                    wrist: 4.0,
                    protract: 2.0,
                    elevate: 1.0 + breath,
                },
            ],
            leg: [[-6.0, 2.0, 6.0, 0.0], [-2.0, -10.0, 10.0, -10.0]],
            plant: [
                None,
                None,
                Some(Vec3::new(-0.08, 0.08, -0.22)),
                Some(Vec3::new(-0.16, 0.1, -0.32)),
            ],
            knee: [Vec3::NEG_Z, Vec3::new(-0.5, 0.0, -1.0)],
            effort: 0.0,
            ..Key::STAND
        }
    };
    AnimationClip::from_fn(LEANING, 5.0, 51, true, |ph| pose(s, key(ph)))
}

/// Climbing a ladder in place (the body rises at [`LADDER_RISE`]): right foot, right hand,
/// left foot, left hand, each up two rungs in a quarter of the cycle. `dir` −1 climbs down.
fn climbing(s: &Skeleton, name: &str, dir: f32) -> AnimationClip {
    let climb = 2.0 * RUNG_SPACING;
    let secs = climb / LADDER_RISE;
    let rung = RUNG_AHEAD;
    // (start of the limb's move, height at the cycle's start, its distance out from the
    // rungs) for left hand, right hand, left foot, right foot.
    let limbs = [
        (0.75, 1.55, -0.03, -0.2),
        (0.25, 1.25, -0.03, 0.2),
        (0.5, 0.38, 0.1, -0.13),
        (0.0, 0.08, 0.1, 0.13),
    ];
    let key = move |ph: f32| {
        // Up: as the cycle runs; down: the same played backwards.
        let p = if dir > 0.0 { ph } else { 1.0 - ph };
        let plant = limbs.map(|(start, y, out, x)| {
            let w = ((p - start) / 0.25).clamp(0.0, 1.0);
            let w = w * w * (3.0 - 2.0 * w);
            let lift = (w * std::f32::consts::PI).sin();
            Some(Vec3::new(x, y + climb * (w - p), -rung + out + 0.1 * lift))
        });
        Key {
            at: 0.0,
            hips: Vec3::new(0.0, 0.9, 0.16),
            pitch: -6.0,
            spine: [-2.0, -2.0, 4.0, 14.0],
            arm: [Arm {
                flex: 70.0,
                elbow: 60.0,
                ..RELAXED
            }; 2],
            leg: [[40.0, 6.0, 60.0, 10.0]; 2],
            plant,
            knee: [Vec3::new(-0.6, 0.3, -0.8), Vec3::new(0.6, 0.3, -0.8)],
            effort: 0.5,
            ..Key::STAND
        }
    };
    let samples = (secs * 30.0) as usize + 1;
    AnimationClip::from_fn(name, secs, samples, true, |ph| pose(s, key(ph)))
        .with_curve("effort", 2, |_| 0.5)
        .with_curve("floor", 2, |_| 1.0)
}

/// The states: down onto a seat or into bed (and up again), working, leaning, climbing.
pub(super) fn states() -> Vec<StateDef> {
    let state = |name: &str, node: NodeDef| StateDef {
        name: name.into(),
        node,
        speed: 1.0,
        speed_param: None,
    };
    vec![
        state(SIT_DOWN, NodeDef::one_shot(SIT_DOWN)),
        state(SEATED, super::dining::seated(NodeDef::clip(SEATED))),
        state(SIT_UP, NodeDef::one_shot(SIT_UP)),
        state(LIE_DOWN, NodeDef::one_shot(LIE_DOWN)),
        state(ASLEEP, NodeDef::clip(ASLEEP)),
        state(GET_OUT_OF_BED, NodeDef::one_shot(GET_OUT_OF_BED)),
        state(HAMMERING, NodeDef::clip(HAMMERING)),
        state(HOEING, NodeDef::clip(HOEING)),
        state(LEANING, NodeDef::clip(LEANING)),
        StateDef {
            speed_param: Some(LADDER_PACE.into()),
            ..state(
                LADDER,
                NodeDef::Blend1d {
                    param: LADDER_DIR.into(),
                    children: vec![
                        Blend1dChild {
                            at: -1.0,
                            node: NodeDef::clip(LADDER_DOWN),
                        },
                        Blend1dChild {
                            at: 1.0,
                            node: NodeDef::clip(LADDER_UP),
                        },
                    ],
                    sync: true,
                    match_speed: false,
                },
            )
        },
    ]
}

/// Into each from `move` while its parameter is up, back when it drops.
pub(super) fn transitions() -> Vec<TransitionDef> {
    let up = |p: &str| Condition::param(p, Cmp::Gt, 0.5);
    let down = |p: &str| Condition::param(p, Cmp::Lt, 0.5);
    let mut all = vec![
        TransitionDef::new("move", SIT_DOWN, up(SIT), 0.35),
        TransitionDef::new(SIT_DOWN, SEATED, Condition::Finished, 0.25),
        TransitionDef::new(SIT_DOWN, SIT_UP, down(SIT), 0.3),
        TransitionDef::new(SEATED, SIT_UP, down(SIT), 0.3),
        TransitionDef::new(SIT_UP, "move", Condition::Finished, 0.35).inertialize(),
        TransitionDef::new("move", LIE_DOWN, up(SLEEP), 0.35),
        TransitionDef::new(LIE_DOWN, ASLEEP, Condition::Finished, 0.4),
        TransitionDef::new(LIE_DOWN, GET_OUT_OF_BED, down(SLEEP), 0.4),
        TransitionDef::new(ASLEEP, GET_OUT_OF_BED, down(SLEEP), 0.4),
        TransitionDef::new(GET_OUT_OF_BED, "move", Condition::Finished, 0.35).inertialize(),
        TransitionDef::new("move", LADDER, up(CLIMB), 0.25),
        TransitionDef::new(LADDER, "move", down(CLIMB), 0.3).inertialize(),
    ];
    for (param, state, fade) in [(HAMMER, HAMMERING, 0.4), (HOE, HOEING, 0.4)] {
        all.push(TransitionDef::new("move", state, up(param), fade));
        all.push(TransitionDef::new(state, "move", down(param), fade));
    }
    // A lean with the besom in hand is on the besom (a layer, [`super::yardwork`]), not
    // against a wall.
    let broom = super::yardwork::BROOM;
    all.push(TransitionDef::new(
        "move",
        LEANING,
        Condition::All(vec![up(LEAN), down(broom)]),
        0.6,
    ));
    all.push(TransitionDef::new(
        LEANING,
        "move",
        Condition::Any(vec![down(LEAN), up(broom)]),
        0.6,
    ));
    all
}
