//! The badly hurt: sitting slumped against something behind ([`SLUMPED`]: a log, a wall, a
//! cart wheel) with a hand pressed to the wound and the head hanging, breathing hard; and an
//! arm carried in a sling ([`SLING`], either side), whatever the rest of the body does.
//!
//! `slumped` (0 or 1, from NPC AI or a scene) lowers the person to the ground with a hand
//! behind, holds it there, and brings it up again when it drops (a body created with it up
//! sits down at once). Where things are, from where the person stood (facing −Z): the thing
//! leant on [`SLUMP_BACK`] behind. `sling_l` / `sling_r` (0..1) carry that forearm across
//! the belly, the hand at the far side of the chest. A lame leg (`lame_l` / `lame_r`) is
//! [`crate::wounds`]'s limp and stiff knee without a wound.

use engine_core::prelude::*;

use super::{Arm, Key, RELAXED};
use crate::clip::AnimationClip;
use crate::graph::{BoneMaskDef, Cmp, Condition, NodeDef, StateDef, TransitionDef, Weight};
use crate::skeleton::Skeleton;
use crate::xform::Xf;

/// Sitting slumped on the ground while up (0 or 1).
pub const SLUMPED: &str = "slumped";
/// Carrying the left or right arm in a sling (0..1).
pub const SLING: [&str; 2] = ["sling_l", "sling_r"];
/// Limping on a lame left or right leg (0..1): the wound pass's limp and a stiff knee.
pub const LAME: [&str; 2] = ["lame_l", "lame_r"];

/// The states: getting down, sitting slumped, getting up again.
pub const SLUMP_DOWN: &str = "slump_down";
pub const SLUMPED_SITTING: &str = "slumped_sitting";
pub const SLUMP_UP: &str = "slump_up";
/// How far behind the spot the slumped back rests (the face of a log, a wall), m.
pub const SLUMP_BACK: f32 = 0.36;

/// The sling clips (in [`SLING`] order).
const SLING_CLIPS: [&str; 2] = ["sling_arm_l", "sling_arm_r"];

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

/// The good foot (right) drawn up, the other leg out long.
const FEET: [Vec3; 2] = [Vec3::new(-0.2, 0.08, -0.78), Vec3::new(0.17, 0.08, -0.38)];

/// Slumped: the back on what is behind, the hips on the ground, the head hanging, the right
/// hand pressed under the left ribs and the left arm loose on the ground. `breath` −1..1.
fn slumped_key(at: f32, breath: f32) -> Key {
    let b = breath;
    Key {
        at,
        hips: Vec3::new(0.0, 0.13, SLUMP_BACK - 0.2),
        pitch: 24.0 + 2.0 * b,
        yaw: 6.0,
        roll: -4.0,
        spine: [-14.0 + 3.0 * b, -12.0 + 4.0 * b, -16.0, -24.0 - b],
        arm: [
            Arm {
                flex: 12.0,
                twist: -10.0,
                abduct: -5.0,
                elbow: 18.0,
                wrist: 10.0,
                protract: 2.0,
                elevate: 1.0 + 2.0 * b,
            },
            Arm {
                flex: 30.0,
                twist: 60.0,
                abduct: -24.0,
                elbow: 112.0,
                wrist: 14.0,
                protract: 8.0,
                elevate: 3.0 + 3.0 * b,
            },
        ],
        leg: [[76.0, 8.0, 14.0, 6.0], [98.0, 12.0, 104.0, 8.0]],
        plant: [
            Some(Vec3::new(-0.3, 0.05, 0.04)),
            Some(Vec3::new(-0.05, 0.36 + 0.008 * b, -0.02)),
            Some(FEET[0]),
            Some(FEET[1]),
        ],
        knee: [Vec3::new(-0.2, 1.0, -0.3), Vec3::new(0.3, 1.0, -0.4)],
        effort: 0.3,
    }
}

/// Halfway down: crouched over the good foot, a hand back on the ground.
fn crouch_key(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.46, SLUMP_BACK - 0.3),
        pitch: -18.0,
        yaw: 4.0,
        roll: -3.0,
        spine: [-10.0, -6.0, 0.0, -6.0],
        arm: [
            Arm {
                flex: -30.0,
                twist: 0.0,
                abduct: -10.0,
                elbow: 10.0,
                wrist: 40.0,
                protract: -4.0,
                elevate: 4.0,
            },
            Arm {
                flex: 30.0,
                twist: 60.0,
                abduct: -24.0,
                elbow: 110.0,
                wrist: 14.0,
                protract: 8.0,
                elevate: 3.0,
            },
        ],
        leg: [[60.0, 8.0, 110.0, 20.0], [70.0, 10.0, 120.0, 30.0]],
        plant: [
            Some(Vec3::new(-0.26, 0.05, SLUMP_BACK - 0.08)),
            Some(Vec3::new(-0.05, 0.75, -0.14)),
            Some(Vec3::new(-0.14, 0.08, -0.22)),
            Some(Vec3::new(0.16, 0.08, -0.26)),
        ],
        knee: [Vec3::new(-0.2, 0.3, -1.0), Vec3::new(0.2, 0.3, -1.0)],
        effort: 0.7,
    }
}

/// Standing, holding the wound.
fn stand_key(at: f32) -> Key {
    Key {
        at,
        spine: [-6.0, -4.0, 0.0, -4.0],
        arm: [
            RELAXED,
            Arm {
                flex: 30.0,
                twist: 60.0,
                abduct: -24.0,
                elbow: 112.0,
                wrist: 14.0,
                protract: 8.0,
                elevate: 3.0,
            },
        ],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.12, 0.08, -0.05)),
            Some(Vec3::new(0.12, 0.08, -0.05)),
        ],
        effort: 0.3,
        ..Key::STAND
    }
}

/// The forearm across the belly in a sling, the shoulder drawn up a little to hold it.
fn sling_arm() -> (Arm, f32) {
    (
        Arm {
            flex: 18.0,
            twist: 62.0,
            abduct: -20.0,
            elbow: 94.0,
            wrist: 6.0,
            protract: 6.0,
            elevate: 4.0,
        },
        // Thumb up, palm to the body.
        -20.0,
    )
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    // Breathing hard and shallow: a short in, a long out.
    let breathing = |ph: f32| {
        let x = (ph * 3.0).fract();
        if x < 0.35 {
            -1.0 + 2.0 * (x / 0.35)
        } else {
            1.0 - 2.0 * ((x - 0.35) / 0.65)
        }
    };
    let slumped = AnimationClip::from_fn(SLUMPED_SITTING, 6.0, 121, true, |ph| {
        pose(s, slumped_key(0.0, breathing(ph)))
    })
    .with_curve("effort", 2, |_| 0.3)
    .with_curve("floor", 2, |_| 1.0);
    let down = through(
        s,
        SLUMP_DOWN,
        1.8,
        false,
        &[stand_key(0.0), crouch_key(0.45), slumped_key(1.0, 0.0)],
    )
    .with_curve("floor", 2, |_| 1.0);
    let up = through(
        s,
        SLUMP_UP,
        2.2,
        false,
        &[slumped_key(0.0, 0.0), crouch_key(0.55), stand_key(1.0)],
    )
    .with_curve("floor", 2, |_| 1.0);
    let sling = (0..2).map(|side| {
        let (a, supinate) = sling_arm();
        AnimationClip::from_fn(SLING_CLIPS[side], 1.0, 2, true, move |_| {
            let mut p = super::PoseBuilder::new(s);
            super::arm(&mut p, side, a);
            let sgn = super::S[side];
            p.rot(super::LOWER_ARM[side], a.elbow, supinate * sgn, 0.0);
            p.take()
        })
    });
    [slumped, down, up].into_iter().chain(sling).collect()
}

pub(super) fn states() -> Vec<StateDef> {
    let state = |name: &str, node: NodeDef| StateDef {
        name: name.into(),
        node,
        speed: 1.0,
        speed_param: None,
    };
    vec![
        state(SLUMP_DOWN, NodeDef::one_shot(SLUMP_DOWN)),
        state(SLUMPED_SITTING, NodeDef::clip(SLUMPED_SITTING)),
        state(SLUMP_UP, NodeDef::one_shot(SLUMP_UP)),
    ]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    let up = Condition::param(SLUMPED, Cmp::Gt, 0.5);
    let down = Condition::param(SLUMPED, Cmp::Lt, 0.5);
    vec![
        TransitionDef::new("move", SLUMP_DOWN, up, 0.35),
        TransitionDef::new(SLUMP_DOWN, SLUMPED_SITTING, Condition::Finished, 0.3),
        TransitionDef::new(SLUMP_DOWN, SLUMP_UP, down.clone(), 0.4),
        TransitionDef::new(SLUMPED_SITTING, SLUMP_UP, down, 0.4),
        TransitionDef::new(SLUMP_UP, "move", Condition::Finished, 0.35).inertialize(),
    ]
}

/// The sling arms over whatever the body does (the whole graph: standing, sitting, slumped).
pub(super) fn layer(base: NodeDef) -> NodeDef {
    (0..2).fold(base, |base, side| NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(NodeDef::clip(SLING_CLIPS[side])),
        mask: BoneMaskDef {
            bones: vec![
                super::UPPER_ARM[side].to_string(),
                super::CLAVICLE[side].to_string(),
            ],
            include_children: true,
        },
        weight: Weight::param(SLING[side]),
        additive: false,
    })
}
