//! Birds for the NPC module's wildlife: a gull, a grey heron, a raven (or a rook), a mallard, a
//! golden eagle, a griffon vulture and a red grouse, asked for as `BodyRequest` kinds `gull`,
//! `heron`, `raven` (`rook`, `crow`), `mallard` (`duck`, `drake`; `mallard_hen` for the
//! brown female), `eagle`, `vulture` and `grouse`.
//!
//! They share one rig: a body, a tail with a fan of feathers either side, a four-bone neck, the
//! head and its lower bill, and for each side a wing (arm, forearm and hand, with the
//! tertials, secondaries, inner and outer primaries on bones of their own, so a folded wing
//! lays its flight feathers back along the body) and a leg (thigh, drumstick, the bare tarsus
//! and the toes). The body, neck, head and legs are grown over the bones (smooth
//! signed-distance shapes, [`super::sdf`]); each flight and tail feather is its own vane, so
//! the primaries of an eagle or a vulture part into fingers at the wingtip.
//!
//! Wingbeats come from the bird's weight, span and wing area by Pennycuick's formula
//! (f = m^3/8 g^1/2 b^-23/24 S^-1/3 ρ^-3/8; Pennycuick 1996, J. Exp. Biol. 199, 1613): a
//! vulture beats about 2.5 times a second, a heron 2.6, a gull 3.6, an eagle 2.9, a raven 4.2, a mallard 7 and
//! a grouse 10. Bigger or smaller birds of a kind beat in proportion to 1/√size.
//!
//! The parameters NPC AI drives (see [`graph`]): `fly` (in the air; up from the ground it
//! takes off, down in the air it lands), `glide` (0 flapping .. 1 gliding on still wings),
//! `hover` (hanging in the air on beating wings), `swim` (on the water), `peck` (or `graze`:
//! feeding at the ground; a heron fishes), `alert` (neck up and still), `lie` (or `rest`:
//! settled on its belly) and `downed` (dead on its side). The triggers `take_off` and `land`
//! play the take-off and the landing at once; the take-off fires `lift_off` as the feet leave
//! the ground and the landing `touch_down` as they meet it. On the ground the legs walk and run
//! from the body's speed. In the air the entity's origin is where the feet would stand: the
//! body is carried its standing height above it. Afloat, the origin is the waterline.
//!
//! Folded, the wing lies in a Z against the body's side (the arm back, the forearm forward to
//! the wrist, the hand back), solved from where each bone should point; the
//! tertials and secondaries hang from a bone at each end of their row, blended along it, so
//! each feather turns about its own root and the row stays on the bone.

// Wings and legs are built per side by index: `side` picks the name, the mirror and the sign.
#![allow(clippy::needless_range_loop)]

use engine_core::prelude::*;

use super::sdf::{Body, Paint, Shape};
use super::{bone, keyed};
use crate::clip::AnimationClip;
use crate::graph::{AnimGraph, Blend1dChild, Cmp, Condition, NodeDef, StateDef, TransitionDef};
use crate::skeleton::Skeleton;
use crate::skin::{SkinMaterial, SkinVertex, SkinnedMesh};
use crate::xform::Xf;

/// Which bird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Bird {
    Gull,
    Heron,
    Raven,
    Mallard,
    Eagle,
    Vulture,
    Grouse,
}

pub const ALL: [Bird; 7] = [
    Bird::Gull,
    Bird::Heron,
    Bird::Raven,
    Bird::Mallard,
    Bird::Eagle,
    Bird::Vulture,
    Bird::Grouse,
];

impl Bird {
    /// The bird a `BodyRequest` kind asks for.
    pub fn of_kind(kind: &str) -> Option<Bird> {
        match kind {
            "gull" | "seagull" | "common_gull" | "mew_gull" | "herring_gull" => Some(Bird::Gull),
            "heron" | "grey_heron" | "gray_heron" => Some(Bird::Heron),
            "raven" | "common_raven" | "rook" | "crow" | "carrion_crow" | "corvid" => {
                Some(Bird::Raven)
            }
            "mallard" | "duck" | "drake" | "mallard_hen" | "hen_mallard" | "wild_duck" => {
                Some(Bird::Mallard)
            }
            "eagle" | "golden_eagle" => Some(Bird::Eagle),
            "vulture" | "griffon" | "griffon_vulture" => Some(Bird::Vulture),
            "grouse" | "red_grouse" => Some(Bird::Grouse),
            _ => None,
        }
    }

    /// The bird a skeleton is (its name before any size).
    pub fn of_skeleton(name: &str) -> Option<Bird> {
        let family = name.split('@').next().unwrap_or_default();
        ALL.into_iter().find(|b| b.name() == family)
    }

    pub fn name(self) -> &'static str {
        match self {
            Bird::Gull => "gull",
            Bird::Heron => "heron",
            Bird::Raven => "raven",
            Bird::Mallard => "mallard",
            Bird::Eagle => "eagle",
            Bird::Vulture => "vulture",
            Bird::Grouse => "grouse",
        }
    }

    /// The typical adult's length from the bill's tip to the tail's (scale 1), m: what a
    /// field guide gives, and what a `BodyRequest`'s height asks for.
    pub fn length(self) -> f32 {
        spec(self).length
    }

    /// The typical adult's weight, kg.
    pub fn mass_kg(self) -> f32 {
        spec(self).mass
    }

    /// The typical adult's wingspan, m.
    pub fn span(self) -> f32 {
        spec(self).span
    }

    /// Wingbeats per second in cruising flight at `scale` (Pennycuick's formula, at sea
    /// level).
    pub fn wingbeat_hz(self, scale: f32) -> f32 {
        let s = spec(self);
        let (rho, g) = (1.225f32, 9.81f32);
        let f = s.mass.powf(3.0 / 8.0)
            * g.sqrt()
            * s.span.powf(-23.0 / 24.0)
            * s.area.powf(-1.0 / 3.0)
            * rho.powf(-3.0 / 8.0);
        f / scale.max(0.05).sqrt()
    }
}

/// The skeleton (and graph) name for `bird` at `scale` (sizes kept to whole centimeters).
pub fn skeleton_name(bird: Bird, scale: f32) -> String {
    let here = (scale * bird.length() * 100.0).round() as i32;
    if here == (bird.length() * 100.0).round() as i32 {
        bird.name().into()
    } else {
        format!("{}@{here}cm", bird.name())
    }
}

/// The scale a requested length asks for (rounded as [`skeleton_name`] rounds); without one,
/// the kind's own typical size (a herring gull is bigger than the common gull, a rook and a
/// crow smaller than a raven).
pub fn scale_for(bird: Bird, kind: &str, length: Option<f32>) -> f32 {
    let typical = match kind {
        "herring_gull" => 0.6,
        "rook" | "crow" | "carrion_crow" => 0.47,
        _ => bird.length(),
    };
    let l = length.unwrap_or(typical);
    let l = (l.clamp(bird.length() * 0.3, bird.length() * 1.6) * 100.0).round() / 100.0;
    l / bird.length()
}

/// How one bird looks beyond its kind and size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Look {
    /// A mallard hen (mottled brown) rather than a drake.
    pub hen: bool,
}

impl Look {
    pub fn of(bird: Bird, kind: &str, seed: u64) -> Look {
        let hen = bird == Bird::Mallard
            && match kind {
                "mallard_hen" | "hen_mallard" => true,
                "drake" => false,
                // A pair: every other duck is a hen.
                _ => seed % 2 == 1,
            };
        Look { hen }
    }
}

// ------------------------------------------------------------------------------------------
// The birds' measurements.

/// Where things are at scale 1 (meters; the bird faces −Z, its right is +X).
struct Spec {
    length: f32,
    mass: f32,
    span: f32,
    /// Wing area, both wings and the body between, m².
    area: f32,
    /// The body's half extents (half-width, half-height, half-length).
    body: Vec3,
    /// The right hip from the body's middle.
    hip: Vec3,
    thigh: f32,
    shin: f32,
    tarsus: f32,
    toe: f32,
    /// The neck's four bones and how each leans forward from upright standing, degrees.
    neck: [f32; 4],
    neck_lean: [f32; 4],
    /// Where the neck starts, from the body's middle.
    neck_base: Vec3,
    /// The head's half extents.
    head: Vec3,
    bill: f32,
    bill_depth: f32,
    /// How far the upper bill hooks over the lower (0 straight .. 1 a raptor's hook).
    hook: f32,
    tail: f32,
    /// Half-width of the closed tail.
    tail_width: f32,
    /// −1 forked .. 0 square .. 1 wedge-shaped.
    tail_shape: f32,
    /// The right shoulder from the body's middle.
    shoulder: Vec3,
    arm: f32,
    fore: f32,
    hand: f32,
    /// The longest primary.
    primary: f32,
    /// The secondaries' length (the inner wing's chord less the coverts' share).
    chord: f32,
    /// How many outer primaries part into fingers (0: a closed, pointed or rounded tip).
    fingers: usize,
    /// 0 a pointed wingtip (the outermost primary longest) .. 1 rounded (the middle ones).
    round_tip: f32,
    secondaries: usize,
    webbed: bool,
    /// How far down the leg feathers grow (0 bare from the drumstick, 1 to the toes).
    feathered: f32,
    /// A full walking stride (two steps), m, and its time, s; the same for running, which a
    /// raven and an eagle do as hops.
    walk: (f32, f32),
    run: (f32, f32),
    hops: bool,
    /// Wings held while gliding: dihedral at the shoulder, droop of the hand (a gull's kink),
    /// sweep of the hand, degrees; and how far the fingers spread.
    glide: (f32, f32, f32, f32),
    /// The wingbeat's amplitude at the shoulder, degrees up and down from level.
    beat: (f32, f32),
}

fn spec(bird: Bird) -> Spec {
    let v = Vec3::new;
    match bird {
        // A common gull (Larus canus): 43 cm, 1.15 m across.
        Bird::Gull => Spec {
            length: 0.43,
            mass: 0.42,
            span: 1.15,
            area: 0.13,
            body: v(0.052, 0.048, 0.1),
            hip: v(0.026, -0.018, 0.028),
            thigh: 0.04,
            shin: 0.06,
            tarsus: 0.05,
            toe: 0.04,
            neck: [0.022, 0.022, 0.02, 0.018],
            neck_lean: [15.0, 5.0, -5.0, -10.0],
            neck_base: v(0.0, 0.024, -0.085),
            head: v(0.021, 0.022, 0.028),
            bill: 0.038,
            bill_depth: 0.011,
            hook: 0.5,
            tail: 0.12,
            tail_width: 0.04,
            tail_shape: 0.0,
            shoulder: v(0.038, 0.024, -0.05),
            arm: 0.1,
            fore: 0.125,
            hand: 0.07,
            primary: 0.23,
            chord: 0.1,
            fingers: 0,
            round_tip: 0.0,
            secondaries: 12,
            webbed: true,
            feathered: 0.0,
            walk: (0.16, 0.42),
            run: (0.3, 0.3),
            hops: false,
            glide: (4.0, -14.0, 22.0, 0.0),
            beat: (42.0, 34.0),
        },
        // A grey heron (Ardea cinerea): 95 cm, 1.75 m across; it stands about 90 cm tall.
        Bird::Heron => Spec {
            length: 0.95,
            mass: 1.5,
            span: 1.75,
            area: 0.42,
            body: v(0.065, 0.075, 0.14),
            hip: v(0.032, -0.02, 0.035),
            thigh: 0.08,
            shin: 0.19,
            tarsus: 0.16,
            toe: 0.09,
            neck: [0.085, 0.09, 0.085, 0.07],
            neck_lean: [25.0, -20.0, 40.0, -25.0],
            neck_base: v(0.0, 0.035, -0.12),
            head: v(0.023, 0.028, 0.048),
            bill: 0.12,
            bill_depth: 0.024,
            hook: 0.0,
            tail: 0.16,
            tail_width: 0.06,
            tail_shape: 0.3,
            shoulder: v(0.045, 0.035, -0.07),
            arm: 0.17,
            fore: 0.21,
            hand: 0.09,
            primary: 0.34,
            chord: 0.22,
            fingers: 2,
            round_tip: 0.55,
            secondaries: 16,
            webbed: false,
            feathered: 0.0,
            walk: (0.5, 1.4),
            run: (0.7, 0.9),
            hops: false,
            glide: (-2.0, -16.0, 10.0, 6.0),
            beat: (40.0, 30.0),
        },
        // A common raven (Corvus corax): 62 cm, 1.25 m across.
        Bird::Raven => Spec {
            length: 0.62,
            mass: 1.2,
            span: 1.25,
            area: 0.21,
            body: v(0.065, 0.06, 0.12),
            hip: v(0.032, -0.026, 0.035),
            thigh: 0.055,
            shin: 0.085,
            tarsus: 0.068,
            toe: 0.05,
            neck: [0.028, 0.026, 0.022, 0.02],
            neck_lean: [20.0, 15.0, 5.0, 0.0],
            neck_base: v(0.0, 0.025, -0.1),
            head: v(0.031, 0.033, 0.042),
            bill: 0.07,
            bill_depth: 0.028,
            hook: 0.3,
            tail: 0.22,
            tail_width: 0.055,
            tail_shape: 0.8,
            shoulder: v(0.045, 0.024, -0.06),
            arm: 0.11,
            fore: 0.14,
            hand: 0.07,
            primary: 0.27,
            chord: 0.15,
            fingers: 5,
            round_tip: 0.45,
            secondaries: 12,
            webbed: false,
            feathered: 0.0,
            walk: (0.2, 0.45),
            run: (0.25, 0.32),
            hops: true,
            glide: (3.0, -4.0, 12.0, 10.0),
            beat: (40.0, 32.0),
        },
        // A mallard (Anas platyrhynchos): 56 cm, 88 cm across.
        Bird::Mallard => Spec {
            length: 0.56,
            mass: 1.1,
            span: 0.88,
            area: 0.1,
            body: v(0.08, 0.065, 0.15),
            hip: v(0.045, -0.03, 0.055),
            thigh: 0.05,
            shin: 0.052,
            tarsus: 0.042,
            toe: 0.055,
            neck: [0.036, 0.036, 0.032, 0.026],
            neck_lean: [25.0, 5.0, -5.0, -10.0],
            neck_base: v(0.0, 0.03, -0.13),
            head: v(0.029, 0.033, 0.042),
            bill: 0.055,
            bill_depth: 0.016,
            hook: 0.0,
            tail: 0.09,
            tail_width: 0.045,
            tail_shape: 0.4,
            shoulder: v(0.055, 0.03, -0.07),
            arm: 0.08,
            fore: 0.1,
            hand: 0.06,
            primary: 0.15,
            chord: 0.085,
            fingers: 0,
            round_tip: 0.1,
            secondaries: 12,
            webbed: true,
            feathered: 0.0,
            walk: (0.12, 0.42),
            run: (0.2, 0.28),
            hops: false,
            glide: (-3.0, -6.0, 18.0, 0.0),
            beat: (38.0, 30.0),
        },
        // A golden eagle (Aquila chrysaetos): 85 cm, 2.1 m across.
        Bird::Eagle => Spec {
            length: 0.85,
            mass: 4.5,
            span: 2.1,
            area: 0.65,
            body: v(0.095, 0.09, 0.18),
            hip: v(0.048, -0.03, 0.055),
            thigh: 0.09,
            shin: 0.13,
            tarsus: 0.1,
            toe: 0.07,
            neck: [0.035, 0.035, 0.03, 0.026],
            neck_lean: [25.0, 15.0, 0.0, -5.0],
            neck_base: v(0.0, 0.04, -0.15),
            head: v(0.042, 0.046, 0.058),
            bill: 0.065,
            bill_depth: 0.038,
            hook: 1.0,
            tail: 0.3,
            tail_width: 0.09,
            tail_shape: 0.3,
            shoulder: v(0.065, 0.04, -0.08),
            arm: 0.19,
            fore: 0.24,
            hand: 0.1,
            primary: 0.4,
            chord: 0.27,
            fingers: 7,
            round_tip: 0.6,
            secondaries: 16,
            webbed: false,
            feathered: 1.0,
            walk: (0.3, 0.8),
            run: (0.45, 0.55),
            hops: true,
            glide: (8.0, -2.0, 8.0, 14.0),
            beat: (38.0, 26.0),
        },
        // A griffon vulture (Gyps fulvus): 1 m, 2.6 m across.
        Bird::Vulture => Spec {
            length: 1.0,
            mass: 8.0,
            span: 2.6,
            area: 1.05,
            body: v(0.125, 0.115, 0.21),
            hip: v(0.06, -0.04, 0.065),
            thigh: 0.1,
            shin: 0.14,
            tarsus: 0.11,
            toe: 0.08,
            neck: [0.07, 0.07, 0.06, 0.05],
            neck_lean: [55.0, 30.0, -15.0, -35.0],
            neck_base: v(0.0, 0.05, -0.17),
            head: v(0.038, 0.042, 0.055),
            bill: 0.07,
            bill_depth: 0.038,
            hook: 1.0,
            tail: 0.26,
            tail_width: 0.11,
            tail_shape: 0.05,
            shoulder: v(0.085, 0.05, -0.1),
            arm: 0.25,
            fore: 0.3,
            hand: 0.12,
            primary: 0.5,
            chord: 0.38,
            fingers: 7,
            round_tip: 0.7,
            secondaries: 20,
            webbed: false,
            feathered: 0.3,
            walk: (0.35, 0.8),
            run: (0.6, 0.55),
            hops: true,
            glide: (5.0, -1.0, 4.0, 16.0),
            beat: (34.0, 24.0),
        },
        // A red grouse (Lagopus lagopus scotica): 38 cm, 60 cm across.
        Bird::Grouse => Spec {
            length: 0.38,
            mass: 0.65,
            span: 0.6,
            area: 0.06,
            body: v(0.068, 0.063, 0.105),
            hip: v(0.034, -0.032, 0.038),
            thigh: 0.04,
            shin: 0.048,
            tarsus: 0.034,
            toe: 0.034,
            neck: [0.018, 0.018, 0.016, 0.014],
            neck_lean: [25.0, 10.0, 0.0, -10.0],
            neck_base: v(0.0, 0.028, -0.085),
            head: v(0.024, 0.026, 0.031),
            bill: 0.017,
            bill_depth: 0.013,
            hook: 0.4,
            tail: 0.085,
            tail_width: 0.045,
            tail_shape: 0.15,
            shoulder: v(0.05, 0.026, -0.05),
            arm: 0.06,
            fore: 0.075,
            hand: 0.04,
            primary: 0.095,
            chord: 0.075,
            fingers: 0,
            round_tip: 1.0,
            secondaries: 10,
            webbed: false,
            feathered: 1.0,
            walk: (0.12, 0.4),
            run: (0.25, 0.25),
            hops: false,
            glide: (-6.0, -10.0, 14.0, 0.0),
            beat: (44.0, 34.0),
        },
    }
}

// ------------------------------------------------------------------------------------------
// The skeleton.

const NECK: [&str; 4] = ["neck_1", "neck_2", "neck_3", "neck_4"];
const TAIL_SIDE: [&str; 2] = ["tail_l", "tail_r"];
const ARM: [&str; 2] = ["wing_arm_l", "wing_arm_r"];
const FORE: [&str; 2] = ["wing_fore_l", "wing_fore_r"];
const HAND: [&str; 2] = ["wing_hand_l", "wing_hand_r"];
/// The feather groups: tertials (on the arm), secondaries (forearm), inner and outer
/// primaries (hand). The tertials and secondaries each hang from two bones turned alike, one
/// at each end of their row: blended along the row, the feathers turn each about its own
/// root and stay on the bone (a rigid group would swing its far roots off it).
const TERT: [&str; 2] = ["wing_tert_l", "wing_tert_r"];
const TERT_END: [&str; 2] = ["wing_tert_end_l", "wing_tert_end_r"];
const SEC: [&str; 2] = ["wing_sec_l", "wing_sec_r"];
const SEC_END: [&str; 2] = ["wing_sec_end_l", "wing_sec_end_r"];
/// Where the tertials' row runs along the arm and the secondaries' along the forearm.
const TERT_ROW: (f32, f32) = (0.25, 0.95);
const SEC_ROW: (f32, f32) = (-0.08, 0.97);
const PRI: [&str; 2] = ["wing_pri_l", "wing_pri_r"];
const PRI_END: [&str; 2] = ["wing_pri_end_l", "wing_pri_end_r"];
/// The innermost primary's angle back from the span, degrees: the inner group's turn.
const PRI_ANGLE: f32 = 78.0;
const TIP: [&str; 2] = ["wing_tip_l", "wing_tip_r"];
const THIGH: [&str; 2] = ["thigh_l", "thigh_r"];
const SHIN: [&str; 2] = ["shin_l", "shin_r"];
const TARSUS: [&str; 2] = ["tarsus_l", "tarsus_r"];
const TOES: [&str; 2] = ["toes_l", "toes_r"];

/// −1 for the left side (−X), 1 for the right.
fn sign(side: usize) -> f32 {
    if side == 0 { -1.0 } else { 1.0 }
}

fn mirror(p: Vec3, side: usize) -> Vec3 {
    Vec3::new(p.x * sign(side), p.y, p.z)
}

/// The rest (bind) pose at scale 1, model space: standing, the wings spread straight out.
struct Frame {
    body: Vec3,
    tail: Vec3,
    neck: [Vec3; 5],
    bill: Vec3,
    /// The bill's tip in model space.
    bill_tip: Vec3,
    shoulder: Vec3,
    elbow: Vec3,
    wrist: Vec3,
    tip: Vec3,
    hip: Vec3,
    knee: Vec3,
    ankle: Vec3,
    foot: Vec3,
}

/// The toes' thickness under the foot, as a share of the toe's length.
const SOLE: f32 = 0.12;

fn frame(bird: Bird) -> Frame {
    let s = spec(bird);
    // The legs from the hip down: the femur forward and down to the knee inside the body,
    // the drumstick back and down to the ankle (the "backward knee"), the tarsus down and a
    // little forward to the toes.
    let knee_d = Vec3::new(0.0, -0.55, -0.83) * s.thigh;
    let ankle_d = Vec3::new(0.0, -0.9, 0.42).normalize() * s.shin;
    let foot_d = Vec3::new(0.0, -0.985, -0.17).normalize() * s.tarsus;
    let drop = -(knee_d.y + ankle_d.y + foot_d.y) + s.toe * SOLE;
    let body = Vec3::new(0.0, drop - s.hip.y, 0.0);
    let hip = body + s.hip;
    let knee = hip + knee_d;
    let ankle = knee + ankle_d;
    let foot = ankle + foot_d;
    let mut neck = [body + s.neck_base; 5];
    for i in 0..4 {
        let a = s.neck_lean[i].to_radians();
        neck[i + 1] = neck[i] + Vec3::new(0.0, a.cos(), -a.sin()) * s.neck[i];
    }
    let head = neck[4];
    let bill = head + Vec3::new(0.0, -0.35 * s.head.y, -0.6 * s.head.z);
    let bill_tip = head + Vec3::new(0.0, -0.15 * s.head.y, -(0.8 * s.head.z + s.bill));
    let shoulder = body + s.shoulder;
    let elbow = shoulder + Vec3::X * s.arm;
    let wrist = elbow + Vec3::X * s.fore;
    let tip = wrist + Vec3::X * s.hand;
    let tail = body + Vec3::new(0.0, 0.25 * s.body.y, 0.85 * s.body.z);
    Frame {
        body,
        tail,
        neck,
        bill,
        bill_tip,
        shoulder,
        elbow,
        wrist,
        tip,
        hip,
        knee,
        ankle,
        foot,
    }
}

pub fn skeleton(bird: Bird, scale: f32) -> Skeleton {
    let f = frame(bird);
    let s = scale;
    let i = Quat::IDENTITY;
    let mut bones = vec![
        bone("root", None, Vec3::ZERO, i),
        bone("body", Some("root"), f.body * s, i),
        bone("tail", Some("body"), (f.tail - f.body) * s, i),
        bone("neck_1", Some("body"), (f.neck[0] - f.body) * s, i),
    ];
    for k in 1..4 {
        bones.push(bone(
            NECK[k],
            Some(NECK[k - 1]),
            (f.neck[k] - f.neck[k - 1]) * s,
            i,
        ));
    }
    bones.push(bone("head", Some("neck_4"), (f.neck[4] - f.neck[3]) * s, i));
    bones.push(bone("bill", Some("head"), (f.bill - f.neck[4]) * s, i));
    for side in 0..2 {
        let m = |p: Vec3| mirror(p, side);
        let sg = sign(side);
        bones.push(bone(
            TAIL_SIDE[side],
            Some("tail"),
            Vec3::X * sg * 0.001 * s,
            i,
        ));
        bones.push(bone(
            ARM[side],
            Some("body"),
            (m(f.shoulder) - f.body) * s,
            i,
        ));
        bones.push(bone(
            FORE[side],
            Some(ARM[side]),
            (m(f.elbow) - m(f.shoulder)) * s,
            i,
        ));
        bones.push(bone(
            HAND[side],
            Some(FORE[side]),
            (m(f.wrist) - m(f.elbow)) * s,
            i,
        ));
        // The feather groups pivot at their feathers' roots on the bone.
        for (name, at) in [(TERT[side], TERT_ROW.0), (TERT_END[side], TERT_ROW.1)] {
            let p = m(f.shoulder.lerp(f.elbow, at)) - m(f.shoulder);
            bones.push(bone(name, Some(ARM[side]), p * s, i));
        }
        for (name, at) in [(SEC[side], SEC_ROW.0), (SEC_END[side], SEC_ROW.1)] {
            let p = m(f.elbow.lerp(f.wrist, at)) - m(f.elbow);
            bones.push(bone(name, Some(FORE[side]), p * s, i));
        }
        bones.push(bone(
            PRI[side],
            Some(HAND[side]),
            Vec3::X * sg * 0.001 * s,
            i,
        ));
        bones.push(bone(
            PRI_END[side],
            Some(HAND[side]),
            (m(f.tip) - m(f.wrist)) * s,
            i,
        ));
        bones.push(bone(
            TIP[side],
            Some(HAND[side]),
            (m(f.tip) - m(f.wrist)) * s,
            i,
        ));
        bones.push(bone(THIGH[side], Some("body"), (m(f.hip) - f.body) * s, i));
        bones.push(bone(
            SHIN[side],
            Some(THIGH[side]),
            (m(f.knee) - m(f.hip)) * s,
            i,
        ));
        bones.push(bone(
            TARSUS[side],
            Some(SHIN[side]),
            (m(f.ankle) - m(f.knee)) * s,
            i,
        ));
        bones.push(bone(
            TOES[side],
            Some(TARSUS[side]),
            (m(f.foot) - m(f.ankle)) * s,
            i,
        ));
    }
    Skeleton::new(&skeleton_name(bird, scale), bones).expect("bird skeleton")
}

// ------------------------------------------------------------------------------------------
// The plumage.

/// sRGB 0..255 to linear.
fn lin(rgb: [f32; 3]) -> [f32; 3] {
    rgb.map(|c| (c / 255.0).powf(2.2))
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// The colors a bird is painted with (linear RGB).
struct Plumage {
    /// Crown, face and the neck's back.
    head: [f32; 3],
    /// Throat and the neck's front.
    throat: [f32; 3],
    /// The back and the closed wing's coverts.
    back: [f32; 3],
    breast: [f32; 3],
    belly: [f32; 3],
    /// Under the tail.
    vent: [f32; 3],
    tail: [f32; 3],
    coverts: [f32; 3],
    secondaries: [f32; 3],
    primaries: [f32; 3],
    bill: [f32; 3],
    bill_tip: [f32; 3],
    legs: [f32; 3],
    eye: [f32; 3],
    /// How strongly the feathers are mottled darker and paler (0 clean).
    mottle: f32,
}

fn plumage(bird: Bird, look: Look) -> Plumage {
    let c = lin;
    match bird {
        Bird::Gull => Plumage {
            head: c([236.0, 238.0, 240.0]),
            throat: c([240.0, 241.0, 242.0]),
            back: c([158.0, 166.0, 176.0]),
            breast: c([240.0, 241.0, 242.0]),
            belly: c([238.0, 239.0, 240.0]),
            vent: c([238.0, 239.0, 240.0]),
            tail: c([240.0, 241.0, 242.0]),
            coverts: c([160.0, 168.0, 178.0]),
            secondaries: c([150.0, 158.0, 168.0]),
            primaries: c([22.0, 22.0, 26.0]),
            bill: c([196.0, 192.0, 82.0]),
            bill_tip: c([214.0, 200.0, 70.0]),
            legs: c([186.0, 184.0, 96.0]),
            eye: c([30.0, 24.0, 20.0]),
            mottle: 0.0,
        },
        Bird::Heron => Plumage {
            head: c([232.0, 232.0, 230.0]),
            throat: c([236.0, 236.0, 234.0]),
            back: c([150.0, 156.0, 162.0]),
            breast: c([206.0, 208.0, 210.0]),
            belly: c([196.0, 198.0, 200.0]),
            vent: c([214.0, 214.0, 214.0]),
            tail: c([124.0, 130.0, 138.0]),
            coverts: c([146.0, 152.0, 160.0]),
            secondaries: c([70.0, 74.0, 84.0]),
            primaries: c([34.0, 35.0, 42.0]),
            bill: c([214.0, 178.0, 78.0]),
            bill_tip: c([200.0, 160.0, 66.0]),
            legs: c([150.0, 128.0, 82.0]),
            eye: c([226.0, 200.0, 60.0]),
            mottle: 0.04,
        },
        Bird::Raven => Plumage {
            head: c([20.0, 20.0, 26.0]),
            throat: c([22.0, 22.0, 28.0]),
            back: c([20.0, 20.0, 27.0]),
            breast: c([22.0, 22.0, 28.0]),
            belly: c([24.0, 24.0, 30.0]),
            vent: c([24.0, 24.0, 30.0]),
            tail: c([18.0, 18.0, 24.0]),
            coverts: c([20.0, 21.0, 28.0]),
            secondaries: c([18.0, 18.0, 25.0]),
            primaries: c([16.0, 16.0, 22.0]),
            bill: c([18.0, 18.0, 20.0]),
            bill_tip: c([24.0, 24.0, 26.0]),
            legs: c([22.0, 22.0, 24.0]),
            eye: c([24.0, 18.0, 14.0]),
            mottle: 0.0,
        },
        Bird::Mallard if look.hen => Plumage {
            head: c([136.0, 108.0, 78.0]),
            throat: c([176.0, 150.0, 116.0]),
            back: c([104.0, 78.0, 54.0]),
            breast: c([150.0, 116.0, 80.0]),
            belly: c([166.0, 136.0, 100.0]),
            vent: c([150.0, 120.0, 88.0]),
            tail: c([140.0, 116.0, 88.0]),
            coverts: c([112.0, 92.0, 70.0]),
            secondaries: c([46.0, 56.0, 150.0]),
            primaries: c([100.0, 88.0, 74.0]),
            bill: c([190.0, 120.0, 50.0]),
            bill_tip: c([80.0, 60.0, 40.0]),
            legs: c([222.0, 124.0, 42.0]),
            eye: c([30.0, 22.0, 18.0]),
            mottle: 0.55,
        },
        Bird::Mallard => Plumage {
            head: c([22.0, 74.0, 44.0]),
            throat: c([22.0, 70.0, 42.0]),
            back: c([112.0, 104.0, 92.0]),
            breast: c([104.0, 58.0, 40.0]),
            belly: c([196.0, 196.0, 192.0]),
            vent: c([18.0, 18.0, 20.0]),
            tail: c([210.0, 210.0, 206.0]),
            coverts: c([132.0, 128.0, 120.0]),
            secondaries: c([40.0, 52.0, 156.0]),
            primaries: c([108.0, 104.0, 96.0]),
            bill: c([206.0, 196.0, 78.0]),
            bill_tip: c([60.0, 60.0, 50.0]),
            legs: c([226.0, 120.0, 38.0]),
            eye: c([30.0, 22.0, 18.0]),
            mottle: 0.06,
        },
        Bird::Eagle => Plumage {
            head: c([164.0, 116.0, 50.0]),
            throat: c([74.0, 52.0, 34.0]),
            back: c([66.0, 46.0, 30.0]),
            breast: c([60.0, 42.0, 28.0]),
            belly: c([58.0, 40.0, 27.0]),
            vent: c([84.0, 64.0, 42.0]),
            tail: c([56.0, 46.0, 38.0]),
            coverts: c([96.0, 72.0, 46.0]),
            secondaries: c([48.0, 38.0, 30.0]),
            primaries: c([36.0, 30.0, 26.0]),
            bill: c([64.0, 64.0, 70.0]),
            bill_tip: c([30.0, 30.0, 34.0]),
            legs: c([222.0, 182.0, 62.0]),
            eye: c([96.0, 58.0, 26.0]),
            mottle: 0.16,
        },
        Bird::Vulture => Plumage {
            head: c([214.0, 208.0, 196.0]),
            throat: c([200.0, 192.0, 180.0]),
            back: c([168.0, 132.0, 88.0]),
            breast: c([176.0, 138.0, 94.0]),
            belly: c([164.0, 128.0, 86.0]),
            vent: c([150.0, 118.0, 80.0]),
            tail: c([44.0, 36.0, 32.0]),
            coverts: c([176.0, 140.0, 96.0]),
            secondaries: c([46.0, 38.0, 32.0]),
            primaries: c([36.0, 30.0, 28.0]),
            bill: c([118.0, 112.0, 104.0]),
            bill_tip: c([70.0, 66.0, 60.0]),
            legs: c([128.0, 128.0, 122.0]),
            eye: c([90.0, 60.0, 30.0]),
            mottle: 0.14,
        },
        Bird::Grouse => Plumage {
            head: c([104.0, 50.0, 28.0]),
            throat: c([112.0, 54.0, 30.0]),
            back: c([86.0, 50.0, 30.0]),
            breast: c([92.0, 44.0, 26.0]),
            belly: c([84.0, 44.0, 28.0]),
            vent: c([76.0, 44.0, 30.0]),
            tail: c([36.0, 26.0, 20.0]),
            coverts: c([94.0, 62.0, 38.0]),
            secondaries: c([90.0, 68.0, 46.0]),
            primaries: c([92.0, 76.0, 58.0]),
            bill: c([30.0, 28.0, 26.0]),
            bill_tip: c([20.0, 20.0, 20.0]),
            legs: c([226.0, 222.0, 212.0]),
            eye: c([24.0, 20.0, 18.0]),
            mottle: 0.6,
        },
    }
}

/// Which feathers a vane is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Group {
    Tertial,
    Secondary,
    Primary,
    Tail,
}

/// A flight or tail feather's color at `along` (0 root .. 1 tip), the feather `i` of its
/// group at `across` (0 inner .. 1 outer), seen from above or below.
fn feather_color(
    bird: Bird,
    look: Look,
    p: &Plumage,
    group: Group,
    across: f32,
    along: f32,
    under: bool,
) -> [f32; 3] {
    let tipped = |base: [f32; 3], tip: [f32; 3], from: f32| {
        mix(base, tip, ((along - from) / 0.08).clamp(0.0, 1.0))
    };
    let white = lin([238.0, 240.0, 242.0]);
    let c = match (bird, group) {
        (Bird::Gull, Group::Primary) => {
            // The outer primaries black with white "mirrors" near the tips, the inner grey
            // with a black band; all tipped white.
            let black = across > 0.45 || (along > 0.62 && along < 0.86 && across > 0.2);
            let base = if black { p.primaries } else { p.secondaries };
            let mirror = across > 0.75 && along > 0.82 && along < 0.94;
            let tip = along > 0.95;
            if mirror || tip { white } else { base }
        }
        (Bird::Gull, Group::Secondary | Group::Tertial) => tipped(p.secondaries, white, 0.86),
        (Bird::Heron, Group::Tertial) => p.coverts,
        (Bird::Mallard, Group::Secondary) => {
            // The blue speculum between white bars.
            let speculum = if look.hen {
                lin([52.0, 60.0, 150.0])
            } else {
                p.secondaries
            };
            if along > 0.9 { white } else { speculum }
        }
        (Bird::Mallard, Group::Tertial) => {
            if look.hen {
                p.back
            } else {
                lin([96.0, 74.0, 56.0])
            }
        }
        (Bird::Mallard, Group::Tail) => {
            if look.hen {
                p.tail
            } else {
                mix(p.tail, lin([150.0, 150.0, 146.0]), 1.0 - across)
            }
        }
        (Bird::Eagle, Group::Tail) => {
            // Faint grey bars on the dark tail.
            let band = (along * 5.0).fract();
            mix(
                p.tail,
                lin([96.0, 92.0, 86.0]),
                if band < 0.35 { 0.35 } else { 0.0 },
            )
        }
        (Bird::Eagle, Group::Secondary) => mix(p.secondaries, p.coverts, 0.15 * (1.0 - along)),
        (Bird::Grouse, Group::Tail) => p.tail,
        (_, Group::Tertial) => p.back,
        (_, Group::Secondary) => p.secondaries,
        (_, Group::Primary) => p.primaries,
        (_, Group::Tail) => p.tail,
    };
    if under {
        // Undersides are paler and duller (light through the vanes).
        let pale = match bird {
            Bird::Raven => 0.08,
            Bird::Gull | Bird::Heron => 0.25,
            _ => 0.18,
        };
        mix(c, mix(c, white, 0.5), pale)
    } else {
        c
    }
}

/// A little value noise for mottling (0..1).
fn noise(p: Vec3) -> f32 {
    let hash = |x: i32, y: i32, z: i32| {
        let mut h = (x as u32).wrapping_mul(0x8da6_b343)
            ^ (y as u32).wrapping_mul(0xd816_3841)
            ^ (z as u32).wrapping_mul(0xcb1a_b31f);
        h ^= h >> 13;
        h = h.wrapping_mul(0x5bd1_e995);
        h ^= h >> 15;
        (h & 0xffff) as f32 / 65535.0
    };
    let f = p.floor();
    let t = p - f;
    let s = t * t * (Vec3::splat(3.0) - 2.0 * t);
    let (x, y, z) = (f.x as i32, f.y as i32, f.z as i32);
    let mut acc = 0.0;
    for dz in 0..2 {
        for dy in 0..2 {
            for dx in 0..2 {
                let w = (if dx == 1 { s.x } else { 1.0 - s.x })
                    * (if dy == 1 { s.y } else { 1.0 - s.y })
                    * (if dz == 1 { s.z } else { 1.0 - s.z });
                acc += w * hash(x + dx, y + dy, z + dz);
            }
        }
    }
    acc
}

// ------------------------------------------------------------------------------------------
// The body.

/// Grows shapes given at scale 1 at the bird's scale.
struct Grow<'a> {
    b: &'a mut Body,
    s: f32,
}

impl Grow<'_> {
    fn blob(&mut self, bone: &str, center: Vec3, radii: Vec3, r: Quat, paint: Paint, blend: f32) {
        self.b.part(
            bone,
            Shape::ellipsoid(center * self.s, radii * self.s).rotated(r),
            paint,
            blend * self.s,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn cap(&mut self, bone: &str, a: Vec3, b: Vec3, ra: f32, rb: f32, paint: Paint, blend: f32) {
        self.b.part(
            bone,
            Shape::capsule(a * self.s, b * self.s, ra * self.s, rb * self.s),
            paint,
            blend * self.s,
        );
    }
}

/// The body plumage: feathers lie close, with a little down showing (fur shells).
fn plume(rgb: [f32; 3]) -> Paint {
    Paint {
        mask: Vec4::new(0.0, 0.25, 0.0, 1.0),
        ..Paint::fur(rgb, 0.6)
    }
}

/// Bare horn and scaled skin.
fn horn(rgb: [f32; 3]) -> Paint {
    Paint {
        mask: Vec4::new(0.0, 0.3, 0.0, 0.2),
        ..Paint::hard(rgb)
    }
}

fn body_shapes(bird: Bird, scale: f32, look: Look) -> Body {
    let s = spec(bird);
    let f = frame(bird);
    let p = plumage(bird, look);
    let mut body = Body::default();
    let g = &mut Grow {
        b: &mut body,
        s: scale,
    };
    let v = Vec3::new;
    let i = Quat::IDENTITY;
    let bd = s.body;
    let c = f.body;
    // The trunk: back, breast, belly and the rump tapering to the tail.
    g.blob("body", c, bd, i, plume(p.back), 0.0);
    g.blob(
        "body",
        c + v(0.0, -0.25 * bd.y, -0.35 * bd.z),
        v(0.92 * bd.x, 0.8 * bd.y, 0.62 * bd.z),
        i,
        plume(p.breast),
        0.3 * bd.y,
    );
    g.blob(
        "body",
        c + v(0.0, -0.45 * bd.y, 0.15 * bd.z),
        v(0.85 * bd.x, 0.55 * bd.y, 0.7 * bd.z),
        i,
        plume(p.belly),
        0.3 * bd.y,
    );
    g.blob(
        "tail",
        f.tail + v(0.0, -0.25 * bd.y, -0.1 * bd.z),
        v(0.55 * bd.x, 0.45 * bd.y, 0.45 * bd.z),
        i,
        plume(p.vent),
        0.35 * bd.y,
    );
    g.blob(
        "tail",
        f.tail + v(0.0, 0.1 * bd.y, -0.05 * bd.z),
        v(0.5 * bd.x, 0.35 * bd.y, 0.5 * bd.z),
        i,
        plume(p.back),
        0.35 * bd.y,
    );
    // The mantle over the shoulders, where the folded wings tuck in.
    g.blob(
        "body",
        c + v(0.0, 0.45 * bd.y, -0.2 * bd.z),
        v(0.9 * bd.x, 0.5 * bd.y, 0.7 * bd.z),
        i,
        plume(p.back),
        0.35 * bd.y,
    );
    if bird == Bird::Mallard && !look.hen {
        // The drake's black stern and its curled tail coverts.
        g.blob(
            "tail",
            f.tail + v(0.0, 0.02 * bd.y, 0.05 * bd.z),
            v(0.5 * bd.x, 0.5 * bd.y, 0.45 * bd.z),
            i,
            plume(p.vent),
            0.25 * bd.y,
        );
        g.cap(
            "tail",
            f.tail + v(0.0, 0.3 * bd.y, 0.25 * bd.z),
            f.tail + v(0.0, 0.62 * bd.y, 0.3 * bd.z),
            0.008,
            0.004,
            plume(p.vent),
            0.004,
        );
    }
    // The neck and the head.
    let nr = |k: usize| -> f32 {
        let base = 0.55 * bd.x.min(bd.y);
        let top = 0.7 * s.head.x;
        base + (top - base) * (k as f32 / 4.0)
    };
    for k in 0..4 {
        let paint = if bird == Bird::Mallard && !look.hen && k == 1 {
            plume(lin([238.0, 238.0, 236.0]))
        } else if bird == Bird::Mallard && !look.hen && k == 0 {
            plume(p.breast)
        } else if bird == Bird::Vulture && k >= 1 {
            // Bare, sparsely downed neck skin.
            Paint {
                fur: 0.25,
                ..plume(p.head)
            }
        } else if k >= 2 {
            plume(p.head)
        } else {
            plume(mix(p.back, p.head, 0.5))
        };
        let thick = if bird == Bird::Vulture { 0.75 } else { 1.0 };
        g.cap(
            NECK[k],
            f.neck[k],
            f.neck[k + 1],
            nr(k) * thick,
            nr(k + 1) * thick,
            paint,
            0.012 * s.length,
        );
        // The throat and front of the neck paler.
        if bird != Bird::Vulture {
            g.cap(
                NECK[k],
                f.neck[k] + v(0.0, 0.0, -0.35 * nr(k)),
                f.neck[k + 1] + v(0.0, 0.0, -0.35 * nr(k + 1)),
                0.7 * nr(k),
                0.7 * nr(k + 1),
                plume(p.throat),
                0.008 * s.length,
            );
        }
    }
    if bird == Bird::Vulture {
        // The white ruff at the neck's base.
        g.blob(
            "neck_1",
            f.neck[0] + v(0.0, 0.01, 0.01),
            v(0.75 * bd.x, 0.4 * bd.y, 0.45 * bd.x),
            i,
            Paint::fur(lin([234.0, 230.0, 220.0]), 1.0),
            0.03,
        );
    }
    let h = f.neck[4];
    let hd = s.head;
    g.blob("head", h, hd, i, plume(p.head), 0.0);
    // Cheeks and chin a touch fuller.
    g.blob(
        "head",
        h + v(0.0, -0.3 * hd.y, -0.25 * hd.z),
        v(0.85 * hd.x, 0.6 * hd.y, 0.7 * hd.z),
        i,
        plume(p.throat),
        0.3 * hd.y,
    );
    match bird {
        Bird::Heron => {
            // The black stripe from the eye back to the crest plumes.
            for side in 0..2 {
                g.cap(
                    "head",
                    h + mirror(v(0.65 * hd.x, 0.35 * hd.y, -0.1 * hd.z), side),
                    h + mirror(v(0.3 * hd.x, 0.45 * hd.y, 0.85 * hd.z), side),
                    0.006,
                    0.005,
                    plume(lin([22.0, 22.0, 26.0])),
                    0.002,
                );
            }
            g.cap(
                "head",
                h + v(0.0, 0.5 * hd.y, 0.7 * hd.z),
                h + v(0.0, 0.2 * hd.y, 2.3 * hd.z),
                0.005,
                0.0015,
                plume(lin([22.0, 22.0, 26.0])),
                0.004,
            );
            // Black streaks down the front of the neck.
            for k in 1..4 {
                g.cap(
                    NECK[k],
                    f.neck[k] + v(0.0, 0.0, -0.8 * nr(k)),
                    f.neck[k + 1] + v(0.0, 0.0, -0.8 * nr(k + 1)),
                    0.3 * nr(k),
                    0.3 * nr(k + 1),
                    plume(lin([60.0, 60.0, 66.0])),
                    0.003,
                );
            }
        }
        Bird::Eagle => {
            // The golden nape down the back of the neck.
            for k in 2..4 {
                g.cap(
                    NECK[k],
                    f.neck[k] + v(0.0, 0.0, 0.35 * nr(k)),
                    f.neck[k + 1] + v(0.0, 0.0, 0.35 * nr(k + 1)),
                    0.75 * nr(k),
                    0.75 * nr(k + 1),
                    plume(p.head),
                    0.01,
                );
            }
            // The brow ridge shading the eye.
            g.blob(
                "head",
                h + v(0.0, 0.42 * hd.y, -0.45 * hd.z),
                v(0.85 * hd.x, 0.3 * hd.y, 0.45 * hd.z),
                i,
                plume(lin([70.0, 50.0, 32.0])),
                0.008,
            );
        }
        Bird::Grouse => {
            // The red comb over each eye.
            for side in 0..2 {
                g.blob(
                    "head",
                    h + mirror(v(0.55 * hd.x, 0.45 * hd.y, -0.25 * hd.z), side),
                    v(0.25 * hd.x, 0.18 * hd.y, 0.35 * hd.z),
                    i,
                    horn(lin([206.0, 34.0, 22.0])),
                    0.002,
                );
            }
        }
        Bird::Raven => {
            // Shaggy throat hackles.
            g.blob(
                NECK[1],
                f.neck[1] + v(0.0, -0.005, -0.6 * nr(1)),
                v(0.7 * nr(1), 1.2 * nr(1), 0.5 * nr(1)),
                i,
                Paint::fur(p.throat, 1.0),
                0.01,
            );
        }
        _ => {}
    }
    // Eyes: dark and glossy, set a little forward of the head's middle.
    let eye_r = 0.17 * hd.y.min(hd.z) * if bird == Bird::Grouse { 0.9 } else { 1.0 };
    for side in 0..2 {
        let at = h + mirror(
            v(
                0.78 * hd.x,
                0.2 * hd.y,
                -0.35 * hd.z - 0.15 * s.bill.min(hd.z),
            ),
            side,
        );
        g.blob(
            "head",
            at,
            Vec3::splat(eye_r),
            i,
            Paint {
                mask: Vec4::new(0.0, 0.0, 0.0, 0.0),
                ..Paint::hard(p.eye)
            },
            0.0,
        );
        // A dark pupil.
        g.blob(
            "head",
            at + mirror(v(0.55 * eye_r, 0.0, -0.1 * eye_r), side),
            Vec3::splat(0.55 * eye_r),
            i,
            Paint::hard(lin([8.0, 8.0, 10.0])),
            0.0,
        );
        if matches!(bird, Bird::Eagle | Bird::Vulture) || bird == Bird::Mallard {
            // (A raptor's eye sits under its brow; a duck's is small and dark.)
        }
    }
    // The bill: the upper mandible from the face to the tip, the lower on its own bone.
    let base = h + v(0.0, -0.1 * hd.y, -0.75 * hd.z);
    let tip = f.bill_tip;
    let depth = s.bill_depth;
    let wide = if bird == Bird::Mallard { 1.6 } else { 1.0 };
    let upper_tip = tip + v(0.0, 0.0, 0.0);
    g.blob(
        "head",
        base.lerp(upper_tip, 0.5) + v(0.0, 0.15 * depth, 0.0),
        v(
            0.35 * depth * wide,
            0.42 * depth,
            0.5 * (base - upper_tip).length(),
        ),
        i,
        horn(p.bill),
        0.25 * depth,
    );
    g.cap(
        "head",
        base + v(0.0, 0.1 * depth, 0.0),
        upper_tip,
        0.5 * depth * wide.min(1.2),
        if bird == Bird::Mallard {
            0.28 * depth * wide
        } else {
            0.08 * depth
        },
        horn(p.bill),
        0.3 * depth,
    );
    if s.hook > 0.0 {
        g.cap(
            "head",
            upper_tip + v(0.0, 0.15 * depth, 0.08 * s.bill),
            upper_tip + v(0.0, -0.55 * depth * s.hook, 0.0),
            0.16 * depth,
            0.06 * depth,
            horn(p.bill_tip),
            0.12 * depth,
        );
    }
    if bird == Bird::Eagle {
        // The yellow cere at the bill's base.
        g.blob(
            "head",
            base + v(0.0, 0.25 * depth, -0.12 * s.bill),
            v(0.4 * depth, 0.3 * depth, 0.2 * s.bill),
            i,
            horn(lin([224.0, 184.0, 64.0])),
            0.2 * depth,
        );
    }
    if bird == Bird::Mallard {
        // The nail at the tip.
        g.blob(
            "head",
            upper_tip + v(0.0, 0.15 * depth, 0.08 * s.bill),
            v(0.22 * depth * wide, 0.12 * depth, 0.1 * s.bill),
            i,
            horn(p.bill_tip),
            0.1 * depth,
        );
    }
    let lower_tip = tip + v(0.0, -0.35 * depth, 0.06 * s.bill);
    g.cap(
        "bill",
        f.bill + v(0.0, -0.05 * depth, 0.0),
        lower_tip,
        0.32 * depth * wide.min(1.3),
        if bird == Bird::Mallard {
            0.22 * depth * wide
        } else {
            0.06 * depth
        },
        horn(mix(p.bill, p.bill_tip, 0.3)),
        0.15 * depth,
    );
    // The legs: feathered drumsticks into the body, bare or feathered tarsi, the toes.
    let leg_paint = horn(p.legs);
    for side in 0..2 {
        let m = |q: Vec3| mirror(q, side);
        let shin_r = 0.42 * s.body.x.min(s.body.y) * if bird == Bird::Heron { 0.5 } else { 1.0 };
        g.cap(
            THIGH[side],
            m(f.hip),
            m(f.knee),
            shin_r * 1.15,
            shin_r,
            plume(p.belly),
            0.02 * s.length,
        );
        let trouser =
            if s.feathered > 0.0 || matches!(bird, Bird::Raven | Bird::Gull | Bird::Grouse) {
                1.0
            } else {
                0.55
            };
        g.cap(
            SHIN[side],
            m(f.knee),
            m(f.knee.lerp(f.ankle, trouser)),
            shin_r,
            0.5 * shin_r,
            plume(if s.feathered > 0.0 { p.vent } else { p.belly }),
            0.01 * s.length,
        );
        let leg_r = 0.11 * s.tarsus.max(0.04) * if bird == Bird::Heron { 0.45 } else { 1.0 };
        g.cap(
            SHIN[side],
            m(f.knee.lerp(f.ankle, 0.5)),
            m(f.ankle),
            leg_r * 1.2,
            leg_r * 1.1,
            leg_paint,
            0.002,
        );
        let tarsus_paint = if s.feathered >= 1.0 {
            plume(if bird == Bird::Grouse { p.legs } else { p.vent })
        } else {
            leg_paint
        };
        let fr = if s.feathered >= 1.0 { 1.9 } else { 1.0 };
        g.cap(
            TARSUS[side],
            m(f.ankle),
            m(f.foot),
            leg_r * 1.1 * fr,
            leg_r * 0.9 * fr,
            tarsus_paint,
            0.002,
        );
        // Three toes forward, one back (small on the webbed swimmers).
        let toe_paint = if bird == Bird::Eagle {
            horn(p.legs)
        } else if bird == Bird::Grouse {
            plume(p.legs)
        } else {
            leg_paint
        };
        let fp = m(f.foot);
        let sole = s.toe * SOLE;
        let toe_r = (0.09 * s.toe).max(0.0025) * if bird == Bird::Heron { 0.7 } else { 1.0 };
        for (yaw, len) in [(-26.0f32, 0.85f32), (0.0, 1.0), (26.0, 0.8), (180.0, 0.45)] {
            let a = (yaw * sign(side)).to_radians();
            let len = if yaw > 90.0 && s.webbed { 0.2 } else { len };
            let d = Vec3::new(-a.sin(), 0.0, -a.cos());
            let end = fp + d * s.toe * len + v(0.0, -0.4 * sole, 0.0);
            g.cap(
                TOES[side],
                fp,
                end,
                toe_r * 1.1,
                toe_r * 0.7,
                toe_paint,
                0.003,
            );
            if matches!(bird, Bird::Eagle | Bird::Vulture | Bird::Raven) {
                // Claws.
                g.cap(
                    TOES[side],
                    end,
                    end + d * 0.25 * s.toe + v(0.0, -0.5 * sole, 0.0),
                    toe_r * 0.55,
                    toe_r * 0.15,
                    horn(lin([24.0, 22.0, 22.0])),
                    0.001,
                );
            }
        }
        if s.webbed {
            // The web between the forward toes.
            g.blob(
                TOES[side],
                fp + v(0.0, -0.35 * sole, -0.55 * s.toe),
                v(0.42 * s.toe, 0.25 * toe_r, 0.4 * s.toe),
                i,
                leg_paint,
                0.004,
            );
        }
    }
    body
}

// ------------------------------------------------------------------------------------------
// The feathers.

/// Adds two-sided vanes to a mesh.
struct Vanes<'a> {
    mesh: &'a mut SkinnedMesh,
    skeleton: &'a Skeleton,
    scale: f32,
}

impl Vanes<'_> {
    fn joint(&self, bone: &str) -> u16 {
        self.skeleton.index_of(bone).expect("bird bone") as u16
    }

    /// One feather: from `root` along `dir` (scale-1 model space), `len` long, `width` wide at
    /// its widest, lying in the plane with normal `up`; `taper` narrows the tip (1 pointed,
    /// 0 square), `notch` narrows the outer half (a primary's emargination, a finger).
    /// Skinned to `bones` with `weights`; colored by `color(along, under)`.
    #[allow(clippy::too_many_arguments)]
    fn feather(
        &mut self,
        root: Vec3,
        dir: Vec3,
        up: Vec3,
        len: f32,
        width: f32,
        taper: f32,
        notch: f32,
        bones: [(&str, f32); 3],
        color: impl Fn(f32, bool) -> [f32; 3],
    ) {
        let s = self.scale;
        let dir = dir.normalize();
        let side = up.cross(dir).normalize();
        let up = dir.cross(side).normalize();
        let j = bones.map(|b| self.joint(b.0));
        let w = bones.map(|b| b.1);
        // Rows along the feather: root, shoulder, middle, notch, near tip, tip.
        let rows: [(f32, f32); 6] = [
            (0.0, 0.55),
            (0.15, 0.95),
            (0.5, 1.0),
            (0.72, 1.0 - 0.45 * notch),
            (0.9, (1.0 - 0.45 * notch) * (1.0 - 0.45 * taper)),
            (1.0, (1.0 - 0.5 * notch) * (1.0 - 0.95 * taper) * 0.9 + 0.02),
        ];
        // The vane curves down a little toward its tip and its trailing side.
        let thick = 0.0008 * (len / 0.2).clamp(0.4, 2.0);
        for under in [false, true] {
            let first = self.mesh.vertices.len() as u32;
            let n = if under { -up } else { up };
            for &(along, wid) in &rows {
                for k in 0..3 {
                    let across = k as f32 - 1.0;
                    let droop = -0.04 * len * along * along - 0.02 * len * across.abs() * wid;
                    let p = root
                        + dir * (len * along)
                        + side * (across * 0.5 * width * wid)
                        + up * (droop + if under { -thick } else { thick });
                    let rgb = color(along, under);
                    self.mesh.vertices.push(SkinVertex {
                        position: p * s,
                        normal: n,
                        uv: Vec2::new(0.5 + 0.5 * across, along),
                        color: Vec3::from(rgb).extend(1.0),
                        joints: [j[0], j[1], j[2], 0],
                        weights: [w[0], w[1], w[2], 0.0],
                        pattern: p * s,
                        axis: dir,
                        mask: Vec4::new(0.0, 0.0, 0.0, 0.3),
                        fur: 0.0,
                        cavity: 0.35,
                    });
                }
            }
            for r in 0..rows.len() as u32 - 1 {
                for k in 0..2u32 {
                    let a = first + r * 3 + k;
                    let b = a + 1;
                    let c = a + 3;
                    let d = c + 1;
                    // Counter-clockwise seen from the face's side.
                    let quad = if under {
                        [a, b, d, a, d, c]
                    } else {
                        [a, d, b, a, c, d]
                    };
                    self.mesh.indices.extend_from_slice(&quad);
                }
            }
        }
    }

    /// A strip of covert feathers over the wing between two span lines: `lead` along the
    /// leading edge and `trail` behind it, skinned along the span by `bone_at(t)`.
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_arguments)]
    fn coverts(
        &mut self,
        lead: &[Vec3],
        trail: &[Vec3],
        bones: &[[(&str, f32); 2]],
        groups: &[[(&str, f32); 2]],
        thickness: f32,
        top: [f32; 3],
        under: [f32; 3],
        flip: bool,
    ) {
        let s = self.scale;
        let n = lead.len();
        for face in [false, true] {
            let first = self.mesh.vertices.len() as u32;
            for i in 0..n {
                for (row, edge) in [lead[i], lead[i].lerp(trail[i], 0.5), trail[i]]
                    .into_iter()
                    .enumerate()
                {
                    // Rounded over the leading edge, thin at the trailing.
                    let bulge = match row {
                        0 => 0.6,
                        1 => 1.0,
                        _ => 0.25,
                    } * thickness;
                    let y = if face { -0.6 * bulge } else { bulge };
                    let p = edge + Vec3::Y * y;
                    // The leading edge rides the bones; behind it the coverts lie over the
                    // flight feathers' roots and turn with them when the wing folds.
                    let g = [0.0, 0.45, 0.9][row];
                    let b0 = bones[i][0].1 * (1.0 - g);
                    let b1 = (1.0 - bones[i][0].1) * (1.0 - g);
                    let g0 = groups[i][0].1 * g;
                    let j = [
                        self.joint(bones[i][0].0),
                        self.joint(bones[i][1].0),
                        self.joint(groups[i][0].0),
                        self.joint(groups[i][1].0),
                    ];
                    self.mesh.vertices.push(SkinVertex {
                        position: p * s,
                        normal: if face { Vec3::NEG_Y } else { Vec3::Y },
                        uv: Vec2::new(row as f32 * 0.5, i as f32 / (n - 1) as f32),
                        color: Vec3::from(if face { under } else { top }).extend(1.0),
                        joints: j,
                        weights: [b0, b1, g0, g - g0],
                        pattern: p * s,
                        axis: Vec3::X,
                        mask: Vec4::new(0.0, 0.05, 0.0, 0.4),
                        fur: if face { 0.2 } else { 0.35 },
                        cavity: 0.0,
                    });
                }
            }
            for i in 0..n as u32 - 1 {
                for r in 0..2u32 {
                    let a = first + i * 3 + r;
                    let b = a + 1;
                    let c = a + 3;
                    let d = c + 1;
                    let quad = if face != flip {
                        [a, d, b, a, c, d]
                    } else {
                        [a, b, d, a, d, c]
                    };
                    self.mesh.indices.extend_from_slice(&quad);
                }
            }
        }
    }
}

/// Lays the wings' flight feathers and coverts, and the tail's fan, over the body's mesh.
fn add_feathers(mesh: &mut SkinnedMesh, bird: Bird, skeleton: &Skeleton, scale: f32, look: Look) {
    let s = spec(bird);
    let f = frame(bird);
    let p = plumage(bird, look);
    let mut v = Vanes {
        mesh,
        skeleton,
        scale,
    };
    for side in 0..2 {
        let sg = sign(side);
        let m = |q: Vec3| mirror(q, side);
        let up = Vec3::Y;
        let aft = Vec3::Z;
        let out = Vec3::X * sg;
        // Tertials: long feathers off the inner arm, pointing back over the body.
        let nt = 4;
        for k in 0..nt {
            let t = (k as f32 + 0.5) / nt as f32;
            let along = TERT_ROW.0 + (TERT_ROW.1 - TERT_ROW.0) * t;
            let root = m(f.shoulder.lerp(f.elbow, along)) + aft * 0.25 * s.chord;
            let dir = (aft * 1.0 + out * (0.1 * t - 0.15)).normalize();
            let len = s.chord * (0.85 + 0.1 * t);
            v.feather(
                root,
                dir,
                up,
                len,
                s.arm * 0.45,
                0.35,
                0.0,
                [(TERT[side], 1.0 - t), (TERT_END[side], t), (ARM[side], 0.0)],
                |along, under| feather_color(bird, look, &p, Group::Tertial, t, along, under),
            );
        }
        // Secondaries along the forearm, a little fanned toward the wrist.
        let ns = s.secondaries;
        for k in 0..ns {
            let t = (k as f32 + 0.5) / ns as f32;
            let along = SEC_ROW.0 + (SEC_ROW.1 - SEC_ROW.0) * t;
            let root = m(f.elbow.lerp(f.wrist, along)) + aft * 0.18 * s.chord;
            let dir = (aft + out * (0.12 * t - 0.04)).normalize();
            let len = s.chord * (1.0 - 0.05 * t);
            v.feather(
                root,
                dir,
                up,
                len,
                1.9 * s.fore / ns as f32,
                0.25,
                0.0,
                [(SEC[side], 1.0 - t), (SEC_END[side], t), (FORE[side], 0.0)],
                |along, under| feather_color(bird, look, &p, Group::Secondary, t, along, under),
            );
        }
        // Ten primaries off the hand, fanning from aft (inner) to outward (outer).
        let np = 10;
        let fingers = s.fingers;
        for k in 0..np {
            let t = k as f32 / (np - 1) as f32;
            let finger = fingers > 0 && k >= np - fingers;
            // Inner ones point back like the secondaries, the outer ones out along the span.
            let swing_to = if fingers > 0 { 0.92 } else { 0.84 };
            let angle = (PRI_ANGLE - swing_to * 90.0 * t.powf(1.25)).to_radians();
            // A pointed tip: the outer feathers longest; rounded: the middle ones; a finger
            // tip: the outermost a little shorter than the next.
            let pointed = 0.55 + 0.45 * t.powf(0.7);
            let rounded = 1.0 - 1.6 * (t - 0.65) * (t - 0.65);
            let shape = pointed + (rounded - pointed) * s.round_tip;
            let len = s.primary * shape.clamp(0.4, 1.0).max(s.chord / s.primary * (1.0 - t));
            let root = m(f.wrist.lerp(f.tip, t)) + aft * 0.1 * s.chord * (1.0 - t);
            let dir = Vec3::new(sg * angle.cos(), 0.0, angle.sin());
            let width = if finger {
                0.5 * s.hand / fingers as f32 + 0.05 * s.primary
            } else {
                2.2 * s.hand / np as f32 + 0.04 * s.primary
            };
            // The fan closes as each feather turns onto the hand: the inner primaries with the
            // inner group's whole turn, the rest with the share their angle needs; along the
            // hand the inner turn is split between the wrist and the tip bone, so each
            // feather turns about its own root.
            let w = (angle.to_degrees() / PRI_ANGLE).clamp(0.0, 1.0);
            v.feather(
                root,
                dir,
                up,
                len,
                width,
                if finger {
                    0.6
                } else {
                    0.55 + 0.3 * (1.0 - s.round_tip)
                },
                if finger { 0.5 } else { 0.0 },
                [
                    (PRI[side], w * (1.0 - t)),
                    (PRI_END[side], w * t),
                    (TIP[side], 1.0 - w),
                ],
                |along, under| feather_color(bird, look, &p, Group::Primary, t, along, under),
            );
        }
        // The coverts over the arm, forearm and hand: from a rounded leading edge back over
        // the feathers' roots.
        let lead_pts = [
            f.shoulder + Vec3::new(-0.2 * s.arm, 0.0, -0.06 * s.chord),
            f.shoulder.lerp(f.elbow, 0.5) + Vec3::new(0.0, 0.0, -0.08 * s.chord),
            f.elbow + Vec3::new(0.0, 0.0, -0.1 * s.chord),
            f.elbow.lerp(f.wrist, 0.5) + Vec3::new(0.0, 0.0, -0.09 * s.chord),
            f.wrist + Vec3::new(0.0, 0.0, -0.07 * s.chord),
            f.wrist.lerp(f.tip, 0.5) + Vec3::new(0.0, 0.0, -0.04 * s.chord),
            f.tip + Vec3::new(0.15 * s.hand, 0.0, 0.0),
        ];
        let trail_pts = [
            f.shoulder + Vec3::new(-0.2 * s.arm, 0.0, 0.6 * s.chord),
            f.shoulder.lerp(f.elbow, 0.5) + Vec3::new(0.0, 0.0, 0.55 * s.chord),
            f.elbow + Vec3::new(0.0, 0.0, 0.5 * s.chord),
            f.elbow.lerp(f.wrist, 0.5) + Vec3::new(0.0, 0.0, 0.48 * s.chord),
            f.wrist + Vec3::new(0.0, 0.0, 0.45 * s.chord),
            f.wrist.lerp(f.tip, 0.5) + Vec3::new(0.0, 0.0, 0.3 * s.chord),
            f.tip + Vec3::new(0.2 * s.hand, 0.0, 0.12 * s.chord),
        ];
        let bones: [[(&str, f32); 2]; 7] = [
            [(ARM[side], 1.0), ("body", 0.0)],
            [(ARM[side], 1.0), ("body", 0.0)],
            [(ARM[side], 0.5), (FORE[side], 0.5)],
            [(FORE[side], 1.0), (HAND[side], 0.0)],
            [(FORE[side], 0.5), (HAND[side], 0.5)],
            [(HAND[side], 1.0), (TIP[side], 0.0)],
            [(HAND[side], 0.3), (TIP[side], 0.7)],
        ];
        let lead: Vec<Vec3> = lead_pts.iter().map(|q| m(*q)).collect();
        let trail: Vec<Vec3> = trail_pts.iter().map(|q| m(*q)).collect();
        let under = mix(p.coverts, p.belly, 0.6);
        let top = if bird == Bird::Heron {
            p.coverts
        } else {
            mix(p.coverts, p.back, 0.3)
        };
        // Each column's share of the two row bones it lies over.
        let groups: [[(&str, f32); 2]; 7] = [
            [(TERT[side], 1.0), (TERT_END[side], 0.0)],
            [(TERT[side], 0.4), (TERT_END[side], 0.6)],
            [(TERT_END[side], 1.0), (SEC[side], 0.0)],
            [(SEC[side], 0.5), (SEC_END[side], 0.5)],
            [(SEC_END[side], 1.0), (PRI[side], 0.0)],
            [(PRI[side], 0.4), (TIP[side], 0.6)],
            [(TIP[side], 1.0), (PRI[side], 0.0)],
        ];
        v.coverts(
            &lead,
            &trail,
            &bones,
            &groups,
            0.12 * s.chord,
            top,
            under,
            side == 0,
        );
    }
    // The tail: a fan of twelve feathers, the outer ones on the tail's side bones.
    let nt = 12;
    for k in 0..nt {
        let t = (k as f32 + 0.5) / nt as f32 * 2.0 - 1.0;
        let side = if t < 0.0 { 0 } else { 1 };
        let a = t * 14.0f32.to_radians();
        let dir = Vec3::new(a.sin(), 0.0, a.cos());
        let shape = 1.0 - s.tail_shape * 0.35 * t.abs();
        let root = f.tail + Vec3::new(t * 0.5 * s.tail_width, 0.0, 0.1 * s.body.z);
        let w = (1.0 - t.abs() * 1.4).clamp(0.0, 1.0);
        v.feather(
            root,
            dir,
            Vec3::Y,
            s.tail * shape,
            2.6 * s.tail_width / nt as f32 * 2.0,
            0.4,
            0.0,
            [("tail", w), (TAIL_SIDE[side], 1.0 - w), ("tail", 0.0)],
            |along, under| feather_color(bird, look, &p, Group::Tail, t.abs(), along, under),
        );
    }
}

pub fn mesh(bird: Bird, scale: f32, look: Look) -> SkinnedMesh {
    let s = spec(bird);
    let skeleton = skeleton(bird, scale);
    let cell = 0.0085 * s.length * scale;
    let mut mesh = body_shapes(bird, scale, look).build(&skeleton, cell, 0.03 * s.length * scale);
    // Mottling over the body's feathers.
    let p = plumage(bird, look);
    if p.mottle > 0.0 {
        for v in &mut mesh.vertices {
            if v.fur > 0.1 {
                let q = v.pattern / (s.length * scale);
                let n = noise(q * 38.0) * 0.6 + noise(q * 90.0) * 0.4;
                let k = 1.0 + p.mottle * (n - 0.5) * 1.6;
                v.color = (v.color.truncate() * k).extend(v.color.w);
            }
        }
    }
    add_feathers(&mut mesh, bird, &skeleton, scale, look);
    mesh
}

/// The feathers' finish (the body's down as short shells; the vanes are geometry).
pub fn material(bird: Bird, scale: f32) -> SkinMaterial {
    let s = spec(bird);
    let size = s.length * scale;
    let (rough, sheen) = match bird {
        // Glossy black, blue-purple in the sun.
        Bird::Raven => (0.38, 0.8),
        Bird::Mallard => (0.55, 0.7),
        _ => (0.7, 0.5),
    };
    SkinMaterial {
        skin_roughness: rough,
        subsurface: 0.08,
        sheen,
        veins: 0.0,
        wrinkles: 0.0,
        fur_length: 0.012 * size.sqrt().min(1.0),
        fur_density: 2600.0 / scale.max(0.3),
        fur_shells: 10,
        fur_lod: 6.0 * (size / 0.5).sqrt(),
        fur_droop: 0.2,
        fur_comb: 0.95,
        fur_root: 0.8,
        fur_tip: [1.08, 1.08, 1.08],
        ..Default::default()
    }
}

// ------------------------------------------------------------------------------------------
// Poses.

/// One wing's pose (degrees). The wing rests spread straight out; `sweep` swings it forward
/// (+) or back about the shoulder, `lift` raises it, `twist` turns its leading edge up;
/// `elbow` and `wrist` fold the forearm forward and the hand back in the wing's plane;
/// `hand_lift` raises the hand at the wrist (negative: a gull's kinked glide); `fold` (0..1)
/// turns the flight feathers to lie back along the folded wing; `fan` spreads the outer
/// primaries forward (fingers) and `tip` twists them open (the upstroke's slots).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct WingPose {
    sweep: f32,
    lift: f32,
    twist: f32,
    elbow: f32,
    wrist: f32,
    hand_lift: f32,
    hand_twist: f32,
    fold: f32,
    fan: f32,
    tip: f32,
    /// How far (0..1) the wing's bones turn to the solved fold against the body
    /// ([`folded_wing`]) over the angles above.
    tuck: f32,
}

impl WingPose {
    fn lerp(&self, o: &Self, t: f32) -> Self {
        let l = |a: f32, b: f32| a + (b - a) * t;
        Self {
            sweep: l(self.sweep, o.sweep),
            lift: l(self.lift, o.lift),
            twist: l(self.twist, o.twist),
            elbow: l(self.elbow, o.elbow),
            wrist: l(self.wrist, o.wrist),
            hand_lift: l(self.hand_lift, o.hand_lift),
            hand_twist: l(self.hand_twist, o.hand_twist),
            fold: l(self.fold, o.fold),
            fan: l(self.fan, o.fan),
            tip: l(self.tip, o.tip),
            tuck: l(self.tuck, o.tuck),
        }
    }
}

/// The wing folded against the body.
const FOLDED: WingPose = WingPose {
    sweep: -84.0,
    lift: -8.0,
    twist: -72.0,
    elbow: -150.0,
    wrist: -156.0,
    hand_lift: 0.0,
    hand_twist: 0.0,
    fold: 1.0,
    fan: 0.0,
    tip: 0.0,
    tuck: 1.0,
};

/// The rotation turning the bind axes `from` (a span or feather axis, then the wing's
/// upper side) onto `to` (the second made square to the first).
fn turn(from: [Vec3; 2], to: [Vec3; 2]) -> Quat {
    let basis = |a: Vec3, b: Vec3| {
        let a = a.normalize();
        let b = (b - a * a.dot(b)).normalize();
        Mat3::from_cols(a, b, a.cross(b))
    };
    Quat::from_mat3(&(basis(to[0], to[1]) * basis(from[0], from[1]).transpose()))
}

/// The folded wing's local rotations, in the order arm, forearm, hand, tertials,
/// secondaries, inner primaries, outer primaries: the arm back along the body, the forearm
/// forward to the wrist at the breast's top, the hand back again, the upper side facing out,
/// and every flight feather turned to lie back and a little down along the body's side.
fn folded_wing(side: usize) -> [Quat; 7] {
    let sg = sign(side);
    let m = |v: Vec3| Vec3::new(v.x * sg, v.y, v.z).normalize();
    let span = Vec3::X * sg;
    let up = Vec3::Y;
    let aft = Vec3::Z;
    let out = |lean: f32| m(Vec3::new(1.0, lean, 0.0));
    // Model-space frames (the body's frame) for each bone.
    let arm = turn([span, up], [m(Vec3::new(-0.04, -0.5, 1.0)), out(0.3)]);
    let fore = turn([span, up], [m(Vec3::new(0.0, 0.36, -1.0)), out(0.25)]);
    let hand = turn([span, up], [m(Vec3::new(-0.06, -0.12, 1.0)), out(0.35)]);
    let tert = turn([aft, up], [m(Vec3::new(-0.04, -0.02, 1.0)), out(0.4)]);
    let sec = turn([aft, up], [m(Vec3::new(-0.03, -0.08, 1.0)), out(0.3)]);
    let a = PRI_ANGLE.to_radians();
    let inner = Vec3::new(sg * a.cos(), 0.0, a.sin());
    let pri = turn([inner, up], [m(Vec3::new(-0.06, -0.14, 1.0)), out(0.3)]);
    let tip = turn([span, up], [m(Vec3::new(-0.08, -0.1, 1.0)), out(0.35)]);
    let inv = |q: Quat| q.inverse();
    [
        arm,
        inv(arm) * fore,
        inv(fore) * hand,
        inv(arm) * tert,
        inv(fore) * sec,
        inv(hand) * pri,
        inv(hand) * tip,
    ]
}

/// One leg: where its foot is, on the ground (`ground`, root space at scale 1, weighted by
/// `planted`) or held (`free`, an offset from the foot's rest spot in the body's frame); the
/// toes' pitch (+ up; on the ground against the ground, held against the tarsus) and the
/// femur's swing (+ forward).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct LegPose {
    ground: Vec3,
    free: Vec3,
    planted: f32,
    toe: f32,
    thigh: f32,
}

impl LegPose {
    fn lerp(&self, o: &Self, t: f32) -> Self {
        let l = |a: f32, b: f32| a + (b - a) * t;
        Self {
            ground: self.ground.lerp(o.ground, t),
            free: self.free.lerp(o.free, t),
            planted: l(self.planted, o.planted),
            toe: l(self.toe, o.toe),
            thigh: l(self.thigh, o.thigh),
        }
    }
}

/// A whole pose (degrees; offsets in meters at scale 1).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Pose {
    /// The body's offset from where it stands, and its pitch (+ nose up), roll (+ right
    /// side up) and yaw (+ left).
    body: Vec3,
    pitch: f32,
    roll: f32,
    yaw: f32,
    /// Each neck bone bends up (+) or down from its rest, and the neck turns `neck_yaw`
    /// spread along it.
    neck: [f32; 4],
    neck_yaw: f32,
    /// The head's pitch, yaw and roll: against the world while `head_level` is 1 (a bird
    /// holds its head still as its body moves), against the neck at 0.
    head: Vec3,
    head_level: f32,
    /// The bill's gape.
    bill: f32,
    /// The tail raised (+), fanned (0..1) and turned.
    tail: f32,
    tail_fan: f32,
    tail_yaw: f32,
    wing: [WingPose; 2],
    leg: [LegPose; 2],
}

impl Pose {
    fn lerp(&self, o: &Self, t: f32) -> Self {
        let l = |a: f32, b: f32| a + (b - a) * t;
        let mut neck = [0.0; 4];
        for k in 0..4 {
            neck[k] = l(self.neck[k], o.neck[k]);
        }
        Self {
            body: self.body.lerp(o.body, t),
            pitch: l(self.pitch, o.pitch),
            roll: l(self.roll, o.roll),
            yaw: l(self.yaw, o.yaw),
            neck,
            neck_yaw: l(self.neck_yaw, o.neck_yaw),
            head: self.head.lerp(o.head, t),
            head_level: l(self.head_level, o.head_level),
            bill: l(self.bill, o.bill),
            tail: l(self.tail, o.tail),
            tail_fan: l(self.tail_fan, o.tail_fan),
            tail_yaw: l(self.tail_yaw, o.tail_yaw),
            wing: [
                self.wing[0].lerp(&o.wing[0], t),
                self.wing[1].lerp(&o.wing[1], t),
            ],
            leg: [
                self.leg[0].lerp(&o.leg[0], t),
                self.leg[1].lerp(&o.leg[1], t),
            ],
        }
    }

    fn wings(mut self, w: WingPose) -> Self {
        self.wing = [w, w];
        self
    }

    fn legs_free(mut self, free: Vec3, toe: f32, thigh: f32) -> Self {
        for l in &mut self.leg {
            l.planted = 0.0;
            l.free = free;
            l.toe = toe;
            l.thigh = thigh;
        }
        self
    }
}

fn rx(d: f32) -> Quat {
    Quat::from_rotation_x(d.to_radians())
}
fn ry(d: f32) -> Quat {
    Quat::from_rotation_y(d.to_radians())
}
fn rz(d: f32) -> Quat {
    Quat::from_rotation_z(d.to_radians())
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// A bird at one size, for posing.
struct Rig<'a> {
    s: &'a Skeleton,
    bird: Bird,
    spec: Spec,
    f: Frame,
    scale: f32,
}

impl<'a> Rig<'a> {
    fn new(bird: Bird, s: &'a Skeleton, scale: f32) -> Self {
        Self {
            s,
            bird,
            spec: spec(bird),
            f: frame(bird),
            scale,
        }
    }

    /// Body-frame rest position of a scale-1 model point.
    fn body_frame(&self, p: Vec3) -> Vec3 {
        (p - self.f.body) * self.scale
    }

    /// The pose standing: wings folded, feet on their rest spots, head level.
    fn stand(&self) -> Pose {
        let mut p = Pose {
            head_level: 1.0,
            ..Default::default()
        }
        .wings(FOLDED);
        // At rest most birds draw the neck down into the shoulders (the heron keeps its S).
        let hunch = match self.bird {
            Bird::Gull => 0.3,
            Bird::Heron => 0.0,
            Bird::Raven => 0.42,
            Bird::Mallard => 0.32,
            Bird::Eagle => 0.28,
            Bird::Vulture => 0.3,
            Bird::Grouse => 0.38,
        };
        if hunch > 0.0 {
            let neck: f32 = self.spec.neck.iter().sum();
            let head = self.f.neck[4] + Vec3::new(0.0, -hunch * neck, 0.35 * hunch * neck);
            p = self.reach(p, head, true);
        }
        for side in 0..2 {
            p.leg[side] = LegPose {
                ground: mirror(self.f.foot, side) * Vec3::new(1.0, 0.0, 1.0),
                planted: 1.0,
                ..Default::default()
            };
        }
        p
    }

    /// The legs drawn up in flight: tucked under the body (or trailed straight back by a
    /// heron).
    fn tucked(&self, p: Pose) -> Pose {
        let s = &self.spec;
        if self.bird == Bird::Heron {
            // The feet out past the tail.
            let foot = self.f.foot;
            let target = Vec3::new(
                foot.x * 0.4,
                self.f.body.y - 0.1 * s.body.y,
                self.f.body.z + s.body.z + 0.9 * s.tail,
            );
            p.legs_free(target - foot, -10.0, -40.0)
        } else {
            // The feet drawn up under the belly's rear, against the feathers.
            let target = Vec3::new(
                self.f.foot.x,
                self.f.body.y - 0.62 * s.body.y,
                self.f.body.z + 0.55 * s.body.z,
            );
            p.legs_free(target - self.f.foot, -80.0, -25.0)
        }
    }

    /// Bone transforms for a pose.
    fn emit(&self, p: &Pose) -> Vec<(&'static str, Xf)> {
        let sc = self.scale;
        let mut out: Vec<(&'static str, Xf)> = Vec::with_capacity(40);
        let rot = |bone: &'static str, r: Quat| (bone, Xf::from_tr(Vec3::ZERO, r));
        let body_rest = self.f.body * sc;
        let body_r = ry(p.yaw) * rx(p.pitch) * rz(p.roll);
        let mut body_t = body_rest + p.body * sc;
        if body_t == Vec3::ZERO {
            body_t = Vec3::splat(1e-7);
        }
        out.push(("body", Xf::from_tr(body_t, body_r)));
        out.push(rot("tail", rx(-p.tail) * ry(p.tail_yaw)));
        for side in 0..2 {
            out.push(rot(TAIL_SIDE[side], ry(sign(side) * p.tail_fan * 28.0)));
        }
        let mut chain = body_r;
        for k in 0..4 {
            let q = rx(p.neck[k]) * ry(p.neck_yaw * 0.25);
            chain *= q;
            out.push(rot(NECK[k], q));
        }
        let relative = ry(p.head.y) * rx(p.head.x) * rz(p.head.z);
        let level = chain.inverse() * relative;
        out.push(rot(
            "head",
            relative.slerp(level, p.head_level.clamp(0.0, 1.0)),
        ));
        out.push(rot("bill", rx(-p.bill)));
        for side in 0..2 {
            let sg = sign(side);
            let w = &p.wing[side];
            out.push(rot(
                ARM[side],
                ry(sg * w.sweep) * rz(sg * w.lift) * rx(w.twist),
            ));
            out.push(rot(FORE[side], ry(sg * w.elbow)));
            out.push(rot(
                HAND[side],
                ry(-sg * w.wrist) * rz(sg * w.hand_lift) * rx(w.hand_twist),
            ));
            out.push(rot(TERT[side], ry(sg * 78.0 * w.fold)));
            out.push(rot(SEC[side], ry(-sg * 86.0 * w.fold)));
            out.push(rot(PRI[side], ry(sg * 80.0 * w.fold) * rx(0.5 * w.tip)));
            out.push(rot(TIP[side], ry(sg * (w.fan - 8.0 * w.fold)) * rx(w.tip)));
            let tuck = w.tuck.clamp(0.0, 1.0);
            if tuck > 0.0 {
                let n = out.len();
                let solved = folded_wing(side);
                for (k, q) in solved.iter().enumerate() {
                    let x = &mut out[n - 7 + k].1;
                    x.r = x.r.slerp(*q, tuck);
                }
            }
            let n = out.len();
            out.push((TERT_END[side], out[n - 4].1));
            out.push((SEC_END[side], out[n - 3].1));
            out.push((PRI_END[side], out[n - 2].1));
            self.leg(&mut out, side, &p.leg[side], body_t, body_r);
        }
        out
    }

    /// Solves one leg: the femur by its swing, the drumstick and tarsus by two-bone IK to
    /// the foot (the ankle bending back), the toes flat on the ground or held.
    fn leg(
        &self,
        out: &mut Vec<(&'static str, Xf)>,
        side: usize,
        l: &LegPose,
        body_t: Vec3,
        body_r: Quat,
    ) {
        let m = |q: Vec3| mirror(q, side);
        let f = &self.f;
        let hip = self.body_frame(m(f.hip));
        let knee0 = self.body_frame(m(f.knee));
        let ankle0 = self.body_frame(m(f.ankle));
        let foot0 = self.body_frame(m(f.foot));
        let qt = rx(l.thigh);
        let knee = hip + qt * (knee0 - hip);
        let planted = body_r.inverse() * (l.ground * self.scale - body_t);
        let free = foot0 + l.free * self.scale;
        let w = l.planted.clamp(0.0, 1.0);
        let target = free.lerp(planted, w);
        let a = self.spec.shin * self.scale;
        let b = self.spec.tarsus * self.scale;
        let d = target - knee;
        let dist = d
            .length()
            .clamp((a - b).abs() * 1.02 + 1e-5, (a + b) * 0.999);
        let u = d.normalize_or(Vec3::NEG_Y);
        let pole = (Vec3::Z - u * u.z).normalize_or(Vec3::Z);
        let x = (a * a - b * b + dist * dist) / (2.0 * dist);
        let h = (a * a - x * x).max(0.0).sqrt();
        let ankle = knee + u * x + pole * h;
        let foot = knee + u * dist;
        let shin0 = (ankle0 - knee0).normalize();
        let tar0 = (foot0 - ankle0).normalize();
        let rs = crate::xform::rotation_between(shin0, (ankle - knee).normalize());
        let rt = crate::xform::rotation_between(tar0, (foot - ankle).normalize());
        let toes_free = rt * rx(l.toe);
        let toes_ground = body_r.inverse() * rx(l.toe);
        let toes = toes_free.slerp(toes_ground, w);
        out.push((THIGH[side], Xf::from_tr(Vec3::ZERO, qt)));
        out.push((SHIN[side], Xf::from_tr(Vec3::ZERO, qt.inverse() * rs)));
        out.push((TARSUS[side], Xf::from_tr(Vec3::ZERO, rs.inverse() * rt)));
        out.push((TOES[side], Xf::from_tr(Vec3::ZERO, rt.inverse() * toes)));
    }

    /// Where the bill's tip and the head end up in model space for a pose (scale-1 meters).
    fn head_points(&self, p: &Pose) -> (Vec3, Vec3) {
        let s = self.s;
        let locals = self.emit(p);
        let mut local: Vec<Xf> = s.rest.clone();
        for (name, x) in locals {
            if let Some(i) = s.index_of(name) {
                local[i] = Xf {
                    t: if x.t == Vec3::ZERO { s.rest[i].t } else { x.t },
                    r: s.rest[i].r * x.r,
                    s: Vec3::ONE,
                };
            }
        }
        let mut model = vec![Xf::IDENTITY; s.len()];
        for i in 0..s.len() {
            model[i] = match s.parents[i] {
                Some(p) => model[usize::from(p)].mul(&local[i]),
                None => local[i],
            };
        }
        let head = model[s.bone("head")];
        let tip = head.transform_point((self.f.bill_tip - self.f.neck[4]) * self.scale);
        (tip / self.scale, head.t / self.scale)
    }

    /// Bends the neck (its lower and upper halves) so the bill's tip (or, with `head`, the
    /// head) reaches `target` (scale-1 model space); keeps the rest of `p`.
    fn reach(&self, mut p: Pose, target: Vec3, head: bool) -> Pose {
        let miss = |p: &Pose| {
            let (tip, h) = self.head_points(p);
            (if head { h } else { tip }).distance(target)
        };
        let base = p.neck;
        let mut best = (f32::MAX, 0.0, 0.0);
        let mut a = -110.0;
        while a <= 70.0 {
            let mut b = -110.0;
            while b <= 70.0 {
                p.neck = [base[0] + a, base[1] + a, base[2] + b, base[3] + b];
                let d = miss(&p);
                if d < best.0 {
                    best = (d, a, b);
                }
                b += 5.0;
            }
            a += 5.0;
        }
        let (_, mut a, mut b) = best;
        let mut step = 2.5;
        while step > 0.1 {
            for (da, db) in [(step, 0.0), (-step, 0.0), (0.0, step), (0.0, -step)] {
                p.neck = [
                    base[0] + a + da,
                    base[1] + a + da,
                    base[2] + b + db,
                    base[3] + b + db,
                ];
                let d = miss(&p);
                if d < best.0 {
                    best = (d, a + da, b + db);
                }
            }
            if (best.1, best.2) == (a, b) {
                step *= 0.5;
            }
            (a, b) = (best.1, best.2);
        }
        p.neck = [base[0] + a, base[1] + a, base[2] + b, base[3] + b];
        p
    }

    /// The length of the neck and head together (scale 1).
    fn reach_len(&self) -> f32 {
        self.spec.neck.iter().sum::<f32>() + self.spec.head.z
    }

    fn clip(
        &self,
        name: &str,
        secs: f32,
        looping: bool,
        keys_per_sec: f32,
        pose: impl Fn(f32) -> Pose,
    ) -> AnimationClip {
        let samples = ((secs * keys_per_sec) as usize).max(24) + 1;
        AnimationClip::from_fn(
            &super::quadruped::sized_name(&format!("{}_{name}", self.bird.name()), &self.s.name),
            secs,
            samples,
            looping,
            |ph| self.emit(&pose(ph)),
        )
    }
}

// ------------------------------------------------------------------------------------------
// The clips.

/// The clips' names (each `{bird}_{name}`, with the size the skeleton carries).
pub const CLIPS: [&str; 15] = [
    "idle", "walk", "run", "peck", "alert", "sit", "swim", "paddle", "dabble", "flap", "glide",
    "hover", "take_off", "land", "downed",
];

/// Ground speeds (m/s) the walk and run clips are made for, and the swimming paddle's, at
/// `scale`.
pub fn speeds(bird: Bird, scale: f32) -> (f32, f32, f32) {
    let s = spec(bird);
    let k = scale.sqrt();
    (
        s.walk.0 / s.walk.1 * k,
        s.run.0 / s.run.1 * k,
        0.45 * (s.length / 0.5).sqrt() * k,
    )
}

/// How long the take-off and the landing take at `scale`, s, and when in them the feet leave
/// the ground and meet it (share of the clip).
pub fn take_off_secs(bird: Bird, scale: f32) -> f32 {
    (0.5 + 0.4 * (spec(bird).length / 0.5).sqrt()) * scale.sqrt()
}
pub fn land_secs(bird: Bird, scale: f32) -> f32 {
    (0.75 + 0.45 * (spec(bird).length / 0.5).sqrt()) * scale.sqrt()
}
pub const LIFT_OFF_AT: f32 = 0.3;
pub const TOUCH_DOWN_AT: f32 = 0.52;

/// One wingbeat's pose at `phase` (0 the top of the upstroke; the downstroke takes 55%),
/// `gain` scales its amplitude.
fn beat(s: &Spec, phase: f32, gain: f32) -> WingPose {
    let ph = phase.rem_euclid(1.0);
    let down = 0.55;
    let w = if ph < down {
        ph / down
    } else {
        1.0 + (ph - down) / (1.0 - down)
    };
    let (up, low) = (s.beat.0 * gain, s.beat.1 * gain);
    let mid = 0.5 * (up - low);
    let amp = 0.5 * (up + low);
    let lift = mid + amp * (std::f32::consts::PI * w).cos();
    // The upstroke flexes the wing: the hand sweeps back and in, the primaries twist open.
    let u = if ph < down {
        0.0
    } else {
        (std::f32::consts::PI * (ph - down) / (1.0 - down))
            .sin()
            .powi(2)
    };
    // The downstroke pronates (leading edge down), the upstroke supinates.
    let twist = if ph < down {
        -6.0 * (std::f32::consts::PI * ph / down).sin()
    } else {
        14.0 * u
    };
    WingPose {
        sweep: 2.0 - 14.0 * u,
        lift,
        twist,
        elbow: 6.0 + 38.0 * u,
        wrist: 4.0 + 58.0 * u,
        hand_lift: -6.0 * u,
        hand_twist: 6.0 * u,
        fold: 0.22 * u,
        fan: s.glide.3 * 0.4 * (1.0 - u),
        tip: 30.0 * u,
        tuck: 0.0,
    }
}

/// The wings held out gliding, with a little play.
fn glide_wing(s: &Spec, play: f32) -> WingPose {
    WingPose {
        sweep: -2.0,
        lift: s.glide.0 + play,
        twist: 3.0,
        elbow: 0.5 * s.glide.2,
        wrist: s.glide.2,
        hand_lift: s.glide.1 - 0.5 * play,
        hand_twist: 2.0,
        fold: 0.0,
        fan: s.glide.3,
        tip: 4.0,
        tuck: 0.0,
    }
}

pub fn clips(bird: Bird, s: &Skeleton, scale: f32) -> Vec<AnimationClip> {
    let r = Rig::new(bird, s, scale);
    let sp = &r.spec;
    let f = &r.f;
    let stand = r.stand();
    let len = sp.length;
    let k = scale.sqrt();
    let mut out = Vec::new();

    // Idle: breathing, the head turned in quick saccades and held, a tail flick.
    out.push(r.clip("idle", 6.0 * k, true, 20.0, |ph| {
        let mut p = stand;
        p.body.y = 0.004 * len * crate::build::cycle_sin(ph * 3.0);
        p.head.y = keyed(
            ph,
            &[
                (0.0, 0.0),
                (0.12, 0.0),
                (0.14, -38.0),
                (0.34, -38.0),
                (0.36, 12.0),
                (0.55, 12.0),
                (0.57, 32.0),
                (0.8, 32.0),
                (0.82, 0.0),
                (1.0, 0.0),
            ],
        );
        p.head.z = 8.0 * super::bump(ph, 0.45, 0.06);
        p.tail = 8.0 * super::bump(ph, 0.66, 0.02);
        p.neck_yaw = 0.25 * p.head.y;
        p
    }));

    // Walking and running: the feet planted while they bear weight and swung through, the
    // body rocking over them, the head held still and thrust forward with each step (a
    // mallard waddles instead); ravens and raptors run in two-footed hops.
    let gait = |stride: f32, cycle: f32, duty: f32, hop: bool, lean: f32| {
        move |ph: f32| {
            let mut p = stand;
            for side in 0..2 {
                let q = if hop {
                    ph
                } else {
                    (ph + 0.5 * side as f32).rem_euclid(1.0)
                };
                let (z, lift) = if q < duty {
                    (-0.5 * stride + stride * q / duty, 0.0)
                } else {
                    let t = (q - duty) / (1.0 - duty);
                    (
                        0.5 * stride - stride * smooth(t),
                        (std::f32::consts::PI * t).sin(),
                    )
                };
                let foot = mirror(f.foot, side);
                let l = &mut p.leg[side];
                l.ground = Vec3::new(foot.x * 0.8, 0.0, foot.z + z);
                l.planted = 1.0 - smooth(lift * 3.0);
                l.free = Vec3::new(
                    0.0,
                    0.45 * sp.tarsus * lift,
                    l.ground.z - foot.z - 0.2 * sp.tarsus * lift,
                );
                l.toe = -40.0 * lift;
            }
            let steps = if hop { 1.0 } else { 2.0 };
            if hop {
                // Airborne between hops: the body arcs up.
                let air = if ph < duty {
                    0.0
                } else {
                    (std::f32::consts::PI * (ph - duty) / (1.0 - duty)).sin()
                };
                p.body.y = 0.25 * stride * air - 0.06 * sp.tarsus * (1.0 - air);
                let w = WingPose {
                    sweep: -70.0,
                    lift: 18.0,
                    twist: 95.0,
                    elbow: 120.0,
                    wrist: 130.0,
                    fold: 0.75,
                    ..FOLDED
                };
                p = p.wings(FOLDED.lerp(&w, 0.4 + 0.6 * air));
            } else {
                p.body.y = -0.012 * len * crate::build::cycle(ph * steps).abs();
            }
            let sway = crate::build::cycle_sin(ph);
            let waddle = if bird == Bird::Mallard { 8.0 } else { 2.5 };
            p.roll = waddle * sway;
            p.yaw = 0.4 * waddle * sway;
            p.pitch = lean;
            p.tail_yaw = -0.6 * waddle * sway;
            if bird != Bird::Mallard {
                // Hold and thrust: the head drifts back against the body while the foot is
                // down and thrusts forward as the next lands.
                let q = (ph * steps).fract();
                let saw = if q < 0.7 {
                    q / 0.7
                } else {
                    1.0 - smooth((q - 0.7) / 0.3)
                };
                let a = 10.0 * (saw - 0.5);
                p.neck[0] -= a;
                p.neck[2] += a;
            }
            let _ = cycle;
            p
        }
    };
    let (walk, run, _) = speeds(bird, scale);
    let _ = (walk, run);
    out.push(r.clip(
        "walk",
        sp.walk.1 * k,
        true,
        60.0,
        gait(sp.walk.0, sp.walk.1, 0.62, false, -2.0),
    ));
    out.push(r.clip(
        "run",
        sp.run.1 * k,
        true,
        60.0,
        gait(
            sp.run.0,
            sp.run.1,
            if sp.hops { 0.45 } else { 0.42 },
            sp.hops,
            -8.0,
        ),
    ));

    // Feeding at the ground: the body tips forward, the bill goes down to the grass and pecks;
    // now and then the head comes up to look. A heron stands and fishes: it leans out over the
    // water, freezes, and strikes.
    let tip = f.bill_tip;
    let down = |ahead: f32, height: f32, pitch: f32| {
        let mut p = stand;
        p.pitch = pitch;
        p.head.x = -55.0;
        r.reach(p, Vec3::new(0.0, height, tip.z - ahead), false)
    };
    if bird == Bird::Heron {
        let watch = down(0.25 * len, 0.25 * f.neck[4].y, -6.0);
        let strike = down(0.5 * len, 0.0, -18.0);
        let mut watch_h = watch;
        watch_h.head.x = -40.0;
        let mut strike_h = strike;
        strike_h.head.x = -70.0;
        out.push(r.clip("peck", 6.0 * k, true, 30.0, move |ph| {
            let t = keyed(
                ph,
                &[
                    (0.0, 0.0),
                    (0.62, 0.0),
                    (0.66, 1.0),
                    (0.72, 1.0),
                    (0.85, 0.0),
                    (1.0, 0.0),
                ],
            );
            let mut p = stand
                .lerp(&watch_h, smooth(ph * 6.0).min(1.0))
                .lerp(&strike_h, t);
            p.bill = 12.0 * super::bump(ph, 0.7, 0.02);
            p
        }));
    } else {
        let low = down(0.06 * len, 0.004 * len, -24.0);
        let mut high = low;
        high.neck = stand.neck;
        high.pitch = -6.0;
        high.head.x = -10.0;
        let peck = down(0.07 * len, -0.01 * len, -26.0);
        out.push(r.clip("peck", 3.0 * k, true, 40.0, move |ph| {
            let up = keyed(
                ph,
                &[(0.0, 1.0), (0.12, 0.0), (0.7, 0.0), (0.84, 1.0), (1.0, 1.0)],
            );
            let mut p = low.lerp(&high, up);
            let jab = [0.22, 0.33, 0.44, 0.58]
                .iter()
                .map(|c| super::bump(ph, *c, 0.025))
                .sum::<f32>();
            p = p.lerp(&peck, jab.min(1.0) * (1.0 - up));
            p.head.y = 20.0 * up * crate::build::cycle_sin(ph * 2.0);
            p
        }));
    }

    // Alert: the neck stretched up, still, the head turning slowly.
    let mut tall = stand;
    tall.pitch = 6.0;
    let neck_top = f.neck[4] + Vec3::new(0.0, 0.25 * r.reach_len(), 0.15 * r.reach_len());
    tall = r.reach(tall, neck_top, true);
    out.push(r.clip("alert", 4.0 * k, true, 20.0, move |ph| {
        let mut p = tall;
        p.head.y = 30.0 * crate::build::cycle_sin(ph);
        p.neck_yaw = 0.3 * p.head.y;
        p
    }));

    // Settled on the belly, the head drawn into the shoulders.
    let mut sit = stand;
    sit.body.y = 0.95 * sp.body.y - f.body.y;
    for l in &mut sit.leg {
        l.toe = 0.0;
    }
    let snug = f.neck[0] + Vec3::new(0.0, 0.5 * sp.head.y, 0.2 * sp.head.z) + sit.body;
    sit = r.reach(sit, snug, true);
    out.push(r.clip("sit", 5.0 * k, true, 15.0, move |ph| {
        let mut p = sit;
        p.body.y += 0.003 * len * crate::build::cycle_sin(ph * 2.0);
        p.head.y = 15.0 * super::bump(ph, 0.5, 0.15);
        p
    }));

    // Swimming: floating with the waterline along the belly (the entity's origin at the
    // water's surface), the feet paddling under it; dabbling with the head under.
    let float = |paddle: f32, cycle_pace: f32| {
        let mut base = stand;
        base.body.y = 0.3 * sp.body.y - f.body.y;
        base.tail = 12.0;
        base.pitch = 2.0;
        move |ph: f32| {
            let mut p = base;
            for side in 0..2 {
                let q = (ph * cycle_pace + 0.5 * side as f32).rem_euclid(1.0);
                // Power stroke back with the web open, recovery forward folded.
                let z = if q < 0.5 {
                    -0.5 + 2.0 * q
                } else {
                    0.5 - 2.0 * smooth((q - 0.5) * 2.0)
                };
                let l = &mut p.leg[side];
                l.planted = 0.0;
                l.free = Vec3::new(
                    0.0,
                    0.35 * (sp.shin + sp.tarsus),
                    0.6 * sp.toe * paddle * z + 0.25 * sp.tarsus,
                );
                l.toe = if q < 0.5 { 10.0 } else { -50.0 };
            }
            p.body.y += 0.003 * len * crate::build::cycle_sin(ph * 2.0);
            p.head.y = 10.0 * crate::build::cycle_sin(ph);
            p
        }
    };
    out.push(r.clip("swim", 3.0 * k, true, 30.0, float(0.3, 2.0)));
    out.push(r.clip("paddle", 0.6 * k, true, 60.0, float(1.0, 1.0)));
    let mut dip = float(0.6, 1.0)(0.0);
    dip.pitch = -18.0;
    dip.head.x = -60.0;
    dip = r.reach(dip, Vec3::new(0.0, -0.12 * len, tip.z - 0.05 * len), false);
    let dabble_float = float(0.6, 2.0);
    out.push(r.clip("dabble", 3.0 * k, true, 30.0, move |ph| {
        let under = keyed(
            ph,
            &[(0.0, 0.0), (0.15, 1.0), (0.75, 1.0), (0.9, 0.0), (1.0, 0.0)],
        );
        let mut p = dabble_float(ph).lerp(&dip, under);
        p.bill = 10.0 * under * crate::build::cycle_sin(ph * 12.0).abs();
        p
    }));

    // Flight. The neck stretched forward (a heron draws it back into an S), the head level,
    // the legs tucked (trailed by a heron).
    let mut air = r.tucked(stand);
    air.tail_fan = 0.15;
    if bird == Bird::Heron {
        let drawn = f.neck[0] + Vec3::new(0.0, 0.1 * r.reach_len(), -0.25 * r.reach_len());
        air = r.reach(air, drawn, true);
    } else {
        let ahead = f.neck[0] + Vec3::new(0.0, 0.15 * r.reach_len(), -0.85 * r.reach_len());
        air = r.reach(air, ahead, true);
    }
    let hz = bird.wingbeat_hz(scale);
    let beat_secs = 1.0 / hz;
    out.push(r.clip("flap", beat_secs, true, 600.0, move |ph| {
        let w = beat(sp, ph, 1.0);
        let mut p = air.wings(w);
        // The body rises on the downstroke and pitches a little against it.
        p.body.y = 0.012 * len * (std::f32::consts::TAU * (ph - 0.15)).sin();
        p.pitch = 1.5 * (std::f32::consts::TAU * ph).cos();
        p.tail = 4.0 * (std::f32::consts::TAU * ph).sin();
        p
    }));
    out.push(r.clip("glide", 4.0 * k, true, 15.0, move |ph| {
        let play = 1.5 * crate::build::cycle_sin(ph) + 0.8 * crate::build::cycle_sin(ph * 3.0);
        let mut p = air.wings(glide_wing(sp, play));
        p.wing[0].lift += 0.6 * play;
        p.wing[1].lift -= 0.6 * play;
        p.tail_fan = if sp.fingers > 0 { 0.35 } else { 0.15 };
        p.tail_yaw = 2.0 * crate::build::cycle_sin(ph * 2.0);
        p.roll = 1.2 * play;
        p
    }));

    // Hovering: the body tipped up, the wings sweeping fore and aft through a nearly level
    // stroke, the tail fanned down, the legs let down.
    let mut hang = air;
    hang.pitch = 48.0;
    hang.tail = -28.0;
    hang.tail_fan = 0.9;
    let hang = hang.legs_free(
        Vec3::new(0.0, 0.1 * sp.tarsus, -0.4 * sp.tarsus),
        -30.0,
        25.0,
    );
    let hover_secs = beat_secs / 1.2;
    out.push(r.clip("hover", hover_secs, true, 600.0, move |ph| {
        let mut w = beat(sp, ph, 0.8);
        let c = (std::f32::consts::TAU * ph).cos();
        w.sweep = 10.0 + 34.0 * c;
        w.lift = 0.4 * w.lift - 10.0;
        w.twist += 20.0 * (std::f32::consts::TAU * ph).sin();
        let mut p = hang.wings(w);
        p.body.y = 0.006 * len * (std::f32::consts::TAU * ph).sin();
        p
    }));

    // Taking off: a crouch with the wings raised, a spring off the legs, then hard
    // wingbeats ending at the top of a stroke (where flapping starts) with the legs tucked.
    let beats = (hz * 0.55 * take_off_secs(bird, scale)).round().max(1.0);
    let raised = WingPose {
        sweep: 10.0,
        lift: sp.beat.0 * 1.2,
        twist: 8.0,
        elbow: 30.0,
        wrist: 40.0,
        fold: 0.2,
        ..Default::default()
    };
    let leap = 0.5 * (sp.shin + sp.tarsus);
    let rig = &r;
    out.push(
        r.clip(
            "take_off",
            take_off_secs(bird, scale),
            false,
            120.0,
            move |t| {
                let crouch = smooth(t / 0.22) * (1.0 - smooth((t - 0.22) / 0.1));
                let mut p = stand;
                p.body.y = -0.18 * sp.tarsus * crouch;
                p.pitch = -10.0 * crouch;
                let open = smooth(t / 0.22);
                p = p.wings(FOLDED.lerp(&raised, open));
                if t > 0.25 {
                    let q = (t - 0.25) / 0.75;
                    let w = beat(sp, q * beats, 1.25);
                    p = p.wings(raised.lerp(&w, smooth(q * 4.0)));
                    let lifted = smooth((t - 0.27) / 0.08);
                    let up = leap * lifted * (1.0 - smooth((t - 0.5) / 0.5));
                    p.body.y = up;
                    p.pitch = 14.0 * lifted * (1.0 - 0.6 * q);
                    let tuck = rig.tucked(p);
                    let gone = smooth((t - LIFT_OFF_AT) / 0.06);
                    for side in 0..2 {
                        let ground = p.leg[side];
                        let mut l = ground.lerp(&tuck.leg[side], smooth((t - 0.38) / 0.4));
                        l.ground = ground.ground;
                        l.planted = 1.0 - gone;
                        if gone < 1.0 {
                            // Legs straightening as they push off.
                            l.free = Vec3::new(0.0, -0.1 * sp.tarsus, 0.0);
                        }
                        p.leg[side] = l;
                    }
                    p.tail_fan = 0.6 * (1.0 - q);
                    p.neck = p.neck.map(|n| n * (1.0 - q));
                    p = p.lerp(&air.wings(p.wing[0]), smooth((q - 0.4) / 0.6));
                }
                p
            },
        )
        .with_event(LIFT_OFF_AT, "lift_off", None),
    );

    // Landing: the flare (body up, wings forward and braking, the tail fanned down, the feet
    // reaching ahead), touching down, then folding the wings away.
    let flare_w = WingPose {
        sweep: 16.0,
        lift: 22.0,
        twist: 26.0,
        elbow: 12.0,
        wrist: 18.0,
        fan: sp.glide.3 + 6.0,
        tip: 10.0,
        ..Default::default()
    };
    let reach_legs = air.legs_free(
        Vec3::new(0.0, -0.05 * sp.tarsus, -0.45 * (sp.shin + sp.tarsus)),
        10.0,
        30.0,
    );
    out.push(
        r.clip("land", land_secs(bird, scale), false, 120.0, move |t| {
            let flare = smooth(t / 0.35);
            let mut p = air.lerp(&reach_legs, smooth(t / 0.4));
            let braking = beat(sp, t * hz * land_secs(bird, scale) * 0.9, 0.5);
            let w = glide_wing(sp, 0.0).lerp(&flare_w, flare);
            let mut w = w.lerp(&braking, 0.35 * flare * (1.0 - smooth((t - 0.45) / 0.1)));
            w.sweep += 0.0;
            p = p.wings(w);
            p.pitch = 38.0 * flare;
            p.tail = -30.0 * flare;
            p.tail_fan = 0.3 + 0.7 * flare;
            // Touch down.
            let down = smooth((t - TOUCH_DOWN_AT + 0.04) / 0.08);
            if down > 0.0 {
                let mut g = stand;
                for side in 0..2 {
                    g.leg[side].ground.z -= 0.15 * sp.toe;
                }
                g.body.y = -0.2 * sp.tarsus * super::bump(t, TOUCH_DOWN_AT + 0.08, 0.06);
                g.pitch = 10.0 * (1.0 - smooth((t - 0.6) / 0.25));
                let settle = smooth((t - 0.6) / 0.35);
                g = g.wings(w.lerp(&FOLDED, settle));
                g.tail_fan = 0.6 * (1.0 - settle);
                g.tail = -10.0 * (1.0 - settle);
                p = p.lerp(&g, down);
            }
            p
        })
        .with_event(TOUCH_DOWN_AT, "touch_down", None),
    );

    // Dead: it drops onto its side, the upper wing half open, the neck limp.
    let mut dead = stand;
    dead.body.y = 0.9 * sp.body.x - f.body.y;
    dead.roll = 84.0;
    dead.head_level = 0.0;
    dead.neck = [-25.0, -20.0, -15.0, -10.0];
    dead.neck_yaw = -40.0;
    dead.head = Vec3::new(-20.0, -20.0, 0.0);
    dead.tail_fan = 0.3;
    dead.wing[1] = FOLDED.lerp(&glide_wing(sp, 0.0), 0.45);
    dead = dead.legs_free(
        Vec3::new(0.0, 0.25 * sp.tarsus, -0.25 * sp.shin),
        -60.0,
        10.0,
    );
    out.push(r.clip("downed", 1.4 * k, false, 40.0, move |t| {
        let fall = smooth(t / 0.45);
        let mut p = stand.lerp(&dead, fall);
        p.body.y += 0.08 * sp.body.y * super::bump(t, 0.5, 0.05);
        p
    }));
    out
}

// ------------------------------------------------------------------------------------------
// The graph.

pub const FLY: &str = "fly";
pub const GLIDE: &str = "glide";
pub const HOVER: &str = "hover";
pub const SWIM: &str = "swim";
pub const PECK: &str = "peck";
pub const TAKE_OFF: &str = "take_off";
pub const LAND: &str = "land";

/// The graph for one size of `bird` (named as its skeleton): see the module's docs.
pub fn graph(bird: Bird, scale: f32) -> AnimGraph {
    let name = skeleton_name(bird, scale);
    let clip = |c: &str| super::quadruped::sized_name(&format!("{}_{c}", bird.name()), &name);
    let (walk, run, paddle) = speeds(bird, scale);
    let state = |n: &str, node: NodeDef| StateDef {
        name: n.into(),
        node,
        speed: 1.0,
        speed_param: None,
    };
    let up = |p: &str| Condition::param(p, Cmp::Gt, 0.5);
    let down = |p: &str| Condition::param(p, Cmp::Le, 0.5);
    let either = |a: &str, b: &str| Condition::Any(vec![up(a), up(b)]);
    let neither = |a: &str, b: &str| Condition::All(vec![down(a), down(b)]);
    let child = |at: f32, c: &str| Blend1dChild {
        at,
        node: NodeDef::clip(&clip(c)),
    };
    let states = vec![
        state(
            "ground",
            NodeDef::Blend1d {
                param: "speed".into(),
                children: vec![child(0.0, "idle"), child(walk, "walk"), child(run, "run")],
                sync: true,
                match_speed: true,
            },
        ),
        state("peck", NodeDef::clip(&clip("peck"))),
        state("alert", NodeDef::clip(&clip("alert"))),
        state("sit", NodeDef::clip(&clip("sit"))),
        state(
            "swim",
            NodeDef::Blend1d {
                param: "speed".into(),
                children: vec![child(0.0, "swim"), child(paddle, "paddle")],
                sync: false,
                match_speed: true,
            },
        ),
        state("dabble", NodeDef::clip(&clip("dabble"))),
        state("take_off", NodeDef::one_shot(&clip("take_off"))),
        state(
            "fly",
            NodeDef::Blend1d {
                param: GLIDE.into(),
                children: vec![child(0.0, "flap"), child(1.0, "glide")],
                sync: false,
                match_speed: false,
            },
        ),
        state("hover", NodeDef::clip(&clip("hover"))),
        state("land", NodeDef::one_shot(&clip("land"))),
        state("downed", NodeDef::one_shot(&clip("downed"))),
    ];
    let lift = Condition::Any(vec![Condition::trigger(TAKE_OFF), up(FLY)]);
    let alight = Condition::Any(vec![Condition::trigger(LAND), down(FLY)]);
    let mut t = vec![
        TransitionDef::new("*", "downed", up("downed"), 0.2),
        TransitionDef::new("downed", "ground", down("downed"), 0.6),
    ];
    for from in ["ground", "peck", "alert", "sit", "swim", "dabble"] {
        t.push(TransitionDef::new(from, "take_off", lift.clone(), 0.15));
    }
    t.extend([
        TransitionDef::new("ground", "swim", up(SWIM), 0.4),
        TransitionDef::new("swim", "ground", down(SWIM), 0.4),
        TransitionDef::new("swim", "dabble", either(PECK, "graze"), 0.3),
        TransitionDef::new("dabble", "swim", neither(PECK, "graze"), 0.3),
        TransitionDef::new("ground", "peck", either(PECK, "graze"), 0.3),
        TransitionDef::new("peck", "ground", neither(PECK, "graze"), 0.3),
        TransitionDef::new("ground", "alert", up("alert"), 0.25),
        TransitionDef::new("alert", "ground", down("alert"), 0.35),
        TransitionDef::new("ground", "sit", either("lie", "rest"), 0.8),
        TransitionDef::new("sit", "ground", neither("lie", "rest"), 0.6),
        TransitionDef::new(
            "take_off",
            "fly",
            Condition::All(vec![Condition::Finished, up(FLY)]),
            0.05,
        ),
        TransitionDef::new(
            "take_off",
            "land",
            Condition::All(vec![Condition::Finished, down(FLY)]),
            0.2,
        ),
        TransitionDef::new("fly", "hover", up(HOVER), 0.3),
        TransitionDef::new("hover", "fly", down(HOVER), 0.3),
        TransitionDef::new("fly", "land", alight.clone(), 0.2),
        TransitionDef::new("hover", "land", alight, 0.2),
        TransitionDef::new(
            "land",
            "swim",
            Condition::All(vec![Condition::Finished, up(SWIM)]),
            0.3,
        ),
        TransitionDef::new("land", "ground", Condition::Finished, 0.3),
    ]);
    AnimGraph {
        name,
        root: NodeDef::StateMachine {
            states,
            transitions: t,
            initial: Some("ground".into()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Model-space bone transforms for a pose.
    fn posed(bird: Bird, p: impl Fn(&Rig) -> Pose) -> (Skeleton, Vec<Xf>) {
        let sk = skeleton(bird, 1.0);
        let r = Rig::new(bird, &sk, 1.0);
        let mut local = sk.rest.clone();
        for (b, x) in r.emit(&p(&r)) {
            let i = sk.bone(b);
            local[i].r = x.r;
            if x.t != Vec3::ZERO {
                local[i].t = x.t;
            }
        }
        let mut model = Vec::new();
        sk.to_model(&local, &mut model);
        (sk, model)
    }

    #[test]
    fn folded_wings_lie_back_along_the_body_with_every_feather_turned_aft() {
        for bird in ALL {
            let (sk, m) = posed(bird, |r| r.stand());
            let body = m[sk.bone("body")];
            let sp = spec(bird);
            for side in 0..2 {
                // The flight feathers' axes, as laid in the bind pose, turned by the fold.
                let a = PRI_ANGLE.to_radians();
                let checks = [
                    (TERT[side], Vec3::Z),
                    (TERT_END[side], Vec3::Z),
                    (SEC[side], Vec3::Z),
                    (SEC_END[side], Vec3::Z),
                    (PRI[side], Vec3::new(sign(side) * a.cos(), 0.0, a.sin())),
                    (TIP[side], Vec3::X * sign(side)),
                ];
                for (bone, axis) in checks {
                    let d = body.r.inverse() * (m[sk.bone(bone)].r * axis);
                    assert!(d.z > 0.9, "{bird:?} {bone}: feathers aft, not {d:?}");
                }
                // The wing's joints hug the body's side.
                for bone in [ARM[side], FORE[side], HAND[side], TIP[side]] {
                    let p = body.r.inverse() * (m[sk.bone(bone)].t - body.t);
                    let out = p.x * sign(side);
                    assert!(
                        out > 0.5 * sp.body.x && out < 1.6 * sp.body.x,
                        "{bird:?} {bone}: {out} m out from a {} m half-width",
                        sp.body.x
                    );
                    assert!(
                        p.z.abs() < 1.2 * sp.body.z,
                        "{bird:?} {bone}: along the body"
                    );
                }
            }
        }
    }

    #[test]
    fn bigger_birds_beat_their_wings_slower() {
        let hz = |b: Bird| b.wingbeat_hz(1.0);
        // Field figures: a mallard near 5-6 beats a second, a gull 3, a heron and an eagle
        // near 2-3, a griffon vulture under 2.
        assert!(
            (4.0..8.0).contains(&hz(Bird::Mallard)),
            "{}",
            hz(Bird::Mallard)
        );
        assert!((2.4..4.5).contains(&hz(Bird::Gull)), "{}", hz(Bird::Gull));
        assert!((1.5..3.2).contains(&hz(Bird::Heron)), "{}", hz(Bird::Heron));
        assert!(hz(Bird::Grouse) > hz(Bird::Mallard));
        assert!(hz(Bird::Eagle) > hz(Bird::Vulture));
        assert!(Bird::Gull.wingbeat_hz(1.4) < hz(Bird::Gull));
    }
}
