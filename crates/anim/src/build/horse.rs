//! A procedural horse: four hoofed legs on a [`LeggedGait`] with walk, trot, canter and
//! gallop, a nodding neck, a tail on springs, and muscles (hindquarters, shoulders, forearms,
//! gaskins, neck) that flex with each leg's load and the gait's intensity.

use engine_core::prelude::*;
use serde::{Deserialize, Serialize};

use super::quadruped::{Leg, Rig, Stance, action_clip, sample, sized_name};
use super::sdf::{Body, Paint, Shape};
use super::{PoseBuilder, bone, cycle_sin};
use crate::clip::AnimationClip;
use crate::graph::{AnimGraph, NodeDef};
use crate::muscle::{Muscle, MuscleDriver};
use crate::procedural::gait::{FootKind, GaitLeg, GaitStage, GaitSway, LegStyle, LeggedGait};
use crate::procedural::spring::SpringChainDef;
use crate::skeleton::Skeleton;
use crate::skin::SkinnedMesh;

pub const SKELETON: &str = "horse";
pub const GRAPH: &str = "horse";
const SIDE: [&str; 2] = ["l", "r"];
const X: [f32; 2] = [-0.2, 0.2];

/// Joint positions (model space): shoulder/hip, elbow/stifle, knee/hock, fetlock.
fn front_leg(side: usize) -> [Vec3; 4] {
    let x = X[side];
    [
        Vec3::new(x, 1.2, -0.78),
        Vec3::new(x * 1.05, 0.93, -0.66),
        Vec3::new(x, 0.52, -0.72),
        Vec3::new(x, 0.18, -0.72),
    ]
}

fn hind_leg(side: usize) -> [Vec3; 4] {
    let x = X[side] * 1.05;
    [
        Vec3::new(x, 1.26, 0.7),
        Vec3::new(x * 1.08, 0.9, 0.5),
        Vec3::new(x, 0.56, 0.84),
        Vec3::new(x, 0.18, 0.8),
    ]
}

fn name(prefix: &str, part: &str, side: usize) -> String {
    format!("{prefix}_{part}_{}", SIDE[side])
}

pub fn skeleton() -> Skeleton {
    let i = Quat::IDENTITY;
    let body = Vec3::new(0.0, 1.25, 0.0);
    let neck = [
        Vec3::new(0.0, 1.45, -0.85),
        Vec3::new(0.0, 1.75, -1.08),
        Vec3::new(0.0, 1.98, -1.27),
        Vec3::new(0.0, 2.1, -1.42),
    ];
    let tail = [
        Vec3::new(0.0, 1.43, 1.0),
        Vec3::new(0.0, 1.3, 1.13),
        Vec3::new(0.0, 1.0, 1.2),
        Vec3::new(0.0, 0.68, 1.22),
    ];
    let mut bones = vec![
        bone("root", None, Vec3::ZERO, i),
        bone("body", Some("root"), body, i),
        bone("neck_1", Some("body"), neck[0] - body, i),
        bone("neck_2", Some("neck_1"), neck[1] - neck[0], i),
        bone("neck_3", Some("neck_2"), neck[2] - neck[1], i),
        bone("head", Some("neck_3"), neck[3] - neck[2], i),
        bone("tail_1", Some("body"), tail[0] - body, i),
        bone("tail_2", Some("tail_1"), tail[1] - tail[0], i),
        bone("tail_3", Some("tail_2"), tail[2] - tail[1], i),
        bone("tail_4", Some("tail_3"), tail[3] - tail[2], i),
    ];
    for side in 0..2 {
        for (prefix, j) in [("front", front_leg(side)), ("hind", hind_leg(side))] {
            let upper = name(prefix, "upper", side);
            let lower = name(prefix, "lower", side);
            let cannon = name(prefix, "cannon", side);
            bones.push(bone(&upper, Some("body"), j[0] - body, i));
            bones.push(bone(&lower, Some(&upper), j[1] - j[0], i));
            bones.push(bone(&cannon, Some(&lower), j[2] - j[1], i));
            bones.push(bone(
                &name(prefix, "hoof", side),
                Some(&cannon),
                j[3] - j[2],
                i,
            ));
        }
    }
    Skeleton::new(SKELETON, bones).expect("horse skeleton")
}

pub fn body() -> Body {
    let coat = Paint::hide([0.27, 0.11, 0.04]);
    // Veins show on the working legs, not across the barrel.
    let trunk = Paint {
        mask: Vec4::new(0.0, 0.6, 0.0, 1.0),
        ..coat
    };
    let dark = Paint::hide([0.018, 0.013, 0.011]);
    let muzzle = Paint::hide([0.06, 0.035, 0.025]);
    let hoof = Paint::hard([0.035, 0.03, 0.028]);
    let blaze = Paint::hide([0.75, 0.73, 0.7]);
    let eye = Paint::hard([0.008, 0.006, 0.005]);
    let mut b = Body::default();
    // Trunk.
    b.part(
        "body",
        Shape::ellipsoid(Vec3::new(0.0, 1.22, 0.0), Vec3::new(0.31, 0.35, 0.82)),
        trunk,
        0.12,
    )
    .part(
        "body",
        Shape::ellipsoid(Vec3::new(0.0, 1.18, -0.6), Vec3::new(0.29, 0.37, 0.36)),
        trunk,
        0.12,
    )
    .part(
        "body",
        Shape::ellipsoid(Vec3::new(0.0, 1.3, 0.62), Vec3::new(0.32, 0.32, 0.38)),
        trunk,
        0.12,
    )
    .part(
        "body",
        Shape::ellipsoid(Vec3::new(0.0, 1.49, -0.55), Vec3::new(0.13, 0.13, 0.32)),
        trunk,
        0.1,
    )
    // Neck, head.
    .part(
        "neck_1",
        Shape::capsule(
            Vec3::new(0.0, 1.38, -0.78),
            Vec3::new(0.0, 1.75, -1.08),
            0.25,
            0.17,
        ),
        trunk,
        0.1,
    )
    .part(
        "neck_2",
        Shape::capsule(
            Vec3::new(0.0, 1.75, -1.08),
            Vec3::new(0.0, 1.98, -1.27),
            0.17,
            0.13,
        ),
        trunk,
        0.06,
    )
    .part(
        "neck_3",
        Shape::capsule(
            Vec3::new(0.0, 1.98, -1.27),
            Vec3::new(0.0, 2.08, -1.4),
            0.13,
            0.12,
        ),
        trunk,
        0.05,
    )
    .part(
        "head",
        Shape::ellipsoid(Vec3::new(0.0, 2.08, -1.47), Vec3::new(0.115, 0.13, 0.16)),
        trunk,
        0.05,
    )
    .part(
        "head",
        Shape::capsule(
            Vec3::new(0.0, 2.0, -1.55),
            Vec3::new(0.0, 1.73, -1.84),
            0.105,
            0.075,
        ),
        trunk,
        0.06,
    )
    .part(
        "head",
        Shape::ellipsoid(Vec3::new(0.0, 1.72, -1.86), Vec3::new(0.08, 0.07, 0.085)),
        muzzle,
        0.03,
    )
    .part(
        "head",
        Shape::capsule(
            Vec3::new(0.0, 2.1, -1.6),
            Vec3::new(0.0, 1.88, -1.8),
            0.035,
            0.03,
        ),
        blaze,
        0.01,
    );
    // Mane: a crest of dark hair along the top of the neck.
    for (k, (bone_name, a, b2)) in [
        (
            "neck_1",
            Vec3::new(0.0, 1.62, -0.78),
            Vec3::new(0.0, 1.9, -1.02),
        ),
        (
            "neck_2",
            Vec3::new(0.0, 1.9, -1.02),
            Vec3::new(0.0, 2.1, -1.22),
        ),
        (
            "neck_3",
            Vec3::new(0.0, 2.1, -1.22),
            Vec3::new(0.0, 2.22, -1.38),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let r = [0.06, 0.05, 0.04][k];
        b.part(bone_name, Shape::capsule(a, b2, r, r * 0.9), dark, 0.02);
    }
    // Tail.
    let tail = [
        Vec3::new(0.0, 1.43, 1.0),
        Vec3::new(0.0, 1.3, 1.13),
        Vec3::new(0.0, 1.0, 1.2),
        Vec3::new(0.0, 0.68, 1.22),
        Vec3::new(0.0, 0.42, 1.22),
    ];
    for (k, r) in [
        (0usize, (0.07, 0.07)),
        (1, (0.07, 0.1)),
        (2, (0.1, 0.085)),
        (3, (0.085, 0.04)),
    ] {
        b.part(
            &format!("tail_{}", k + 1),
            Shape::capsule(tail[k], tail[k + 1], r.0, r.1),
            dark,
            0.03,
        );
    }
    for side in 0..2 {
        let x = X[side];
        b.part(
            "head",
            Shape::ellipsoid(Vec3::new(x * 0.55, 2.07, -1.56), Vec3::splat(0.026)),
            eye,
            0.008,
        )
        .part(
            "head",
            Shape::capsule(
                Vec3::new(x * 0.3, 2.2, -1.43),
                Vec3::new(x * 0.38, 2.34, -1.4),
                0.032,
                0.01,
            ),
            coat,
            0.02,
        )
        .part(
            "head",
            Shape::ellipsoid(Vec3::new(x * 0.2, 1.71, -1.93), Vec3::splat(0.018)),
            eye,
            0.006,
        );
        // Front leg.
        let [sh, el, kn, fe] = front_leg(side);
        let f = |part: &str| name("front", part, side);
        // The shoulder blade's mass rides on the trunk; the leg swings below it.
        b.part(
            "body",
            Shape::ellipsoid(
                sh + Vec3::new(x * 0.1, -0.05, 0.02),
                Vec3::new(0.12, 0.3, 0.19),
            ),
            trunk,
            0.1,
        )
        .part(&f("upper"), Shape::capsule(sh, el, 0.13, 0.1), coat, 0.06)
        .part(&f("lower"), Shape::capsule(el, kn, 0.085, 0.05), coat, 0.05)
        .part(
            &f("lower"),
            Shape::ellipsoid(
                el + Vec3::new(0.0, -0.14, -0.02),
                Vec3::new(0.075, 0.15, 0.08),
            ),
            coat,
            0.04,
        )
        .part(
            &f("cannon"),
            Shape::ellipsoid(kn, Vec3::new(0.055, 0.06, 0.055)),
            dark,
            0.03,
        )
        .part(
            &f("cannon"),
            Shape::capsule(kn, fe, 0.042, 0.038),
            dark,
            0.02,
        )
        .part(
            &f("hoof"),
            Shape::ellipsoid(fe, Vec3::new(0.05, 0.055, 0.055)),
            dark,
            0.02,
        )
        .part(
            &f("hoof"),
            Shape::capsule(fe, fe + Vec3::new(0.0, -0.1, -0.045), 0.042, 0.048),
            dark,
            0.02,
        )
        .part(
            &f("hoof"),
            Shape::cylinder(
                fe + Vec3::new(0.0, -0.135, -0.055),
                Vec3::Y,
                0.066,
                0.045,
                0.015,
            ),
            hoof,
            0.015,
        );
        // Hind leg.
        let [hip, st, ho, fe] = hind_leg(side);
        let h = |part: &str| name("hind", part, side);
        // Likewise the haunch: the pelvis carries it, only the thigh below swings.
        b.part(
            "body",
            Shape::ellipsoid(
                hip + Vec3::new(x * 0.05, -0.1, -0.02),
                Vec3::new(0.16, 0.3, 0.27),
            ),
            trunk,
            0.12,
        )
        .part(&h("upper"), Shape::capsule(hip, st, 0.16, 0.12), coat, 0.08)
        .part(&h("lower"), Shape::capsule(st, ho, 0.11, 0.055), coat, 0.05)
        .part(
            &h("lower"),
            Shape::ellipsoid(st + Vec3::new(0.0, -0.1, 0.07), Vec3::new(0.08, 0.15, 0.09)),
            coat,
            0.04,
        )
        .part(
            &h("cannon"),
            Shape::ellipsoid(ho, Vec3::new(0.05, 0.065, 0.075)),
            coat,
            0.03,
        )
        .part(
            &h("cannon"),
            Shape::capsule(ho + Vec3::new(0.0, -0.06, 0.0), fe, 0.043, 0.038),
            dark,
            0.02,
        )
        .part(
            &h("hoof"),
            Shape::ellipsoid(fe, Vec3::new(0.05, 0.055, 0.055)),
            dark,
            0.02,
        )
        .part(
            &h("hoof"),
            Shape::capsule(fe, fe + Vec3::new(0.0, -0.1, -0.045), 0.042, 0.048),
            dark,
            0.02,
        )
        .part(
            &h("hoof"),
            Shape::cylinder(
                fe + Vec3::new(0.0, -0.135, -0.055),
                Vec3::Y,
                0.066,
                0.045,
                0.015,
            ),
            hoof,
            0.015,
        );
        // Muscles.
        let n = |m: &str| format!("{m}_{}", SIDE[side]);
        b.muscle(
            &n("haunch"),
            Vec3::new(x * 1.15, 1.18, 0.64),
            Vec3::new(0.16, 0.3, 0.3),
            0.028,
            Vec3::new(0.0, -0.01, 0.0),
        )
        .muscle(
            &n("shoulder"),
            Vec3::new(x * 1.2, 1.2, -0.7),
            Vec3::new(0.13, 0.28, 0.2),
            0.02,
            Vec3::new(0.0, -0.006, 0.0),
        )
        .muscle(
            &n("forearm"),
            el + Vec3::new(x * 0.2, -0.14, -0.02),
            Vec3::new(0.08, 0.17, 0.09),
            0.014,
            Vec3::ZERO,
        )
        .muscle(
            &n("gaskin"),
            st + Vec3::new(x * 0.2, -0.12, 0.08),
            Vec3::new(0.09, 0.17, 0.1),
            0.014,
            Vec3::ZERO,
        );
    }
    b.muscle(
        "neck",
        Vec3::new(0.0, 1.66, -1.02),
        Vec3::new(0.25, 0.22, 0.22),
        0.014,
        Vec3::ZERO,
    )
    .muscle(
        "belly",
        Vec3::new(0.0, 0.92, 0.0),
        Vec3::new(0.3, 0.18, 0.55),
        0.004,
        Vec3::new(0.0, -0.03, 0.0),
    );
    b
}

pub fn mesh() -> SkinnedMesh {
    body().build(&skeleton(), 0.022, 0.04)
}

/// The procedural horse in `coat` (its own colours are a chestnut's with dark legs and mane).
pub fn mesh_with(coat: Coat) -> SkinnedMesh {
    let mut m = mesh();
    if coat == Coat::Chestnut {
        return m;
    }
    let marks = Marks {
        s: 1.0,
        knee: 0.54,
        belly: 0.92,
        back: 1.5,
        withers_z: -0.7,
        croup_z: 0.8,
        nose: Vec3::new(0.0, 1.72, -1.86),
    };
    for v in &mut m.vertices {
        let c = v.color.truncate();
        let hide = c.x > 1.8 * c.y && c.y > 1.5 * c.z && c.x > 0.1;
        let dark = c.max_element() < 0.03;
        if hide {
            let rgb = coat.recolor(c, v.position, &marks);
            v.color = rgb.extend(v.color.w);
        } else if dark {
            v.color = (coat.points() * (c.x / 0.018)).extend(v.color.w);
        }
    }
    m
}

/// A horse's coat (see [`Coat::recolor`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Coat {
    /// Red-gold all over, the mane and tail the same or paler.
    #[default]
    Chestnut,
    /// Red-brown with black points: the mane, the tail and the lower legs.
    Bay,
    Black,
    /// Pale grey, darker on the legs.
    Grey,
    /// Yellow-tan with black points, a dark stripe down the back and faint bars on the legs
    /// (a Fjord, a Konik).
    Dun,
    /// The wild horse's: a dun with a pale, mealy muzzle and belly, dark legs barred above
    /// the knees and a stripe down the back.
    Przewalski,
}

/// Where a coat's marks fall on a horse (model space): its size against the procedural
/// horse, the height of the knees, the belly's underline and the back's top, where the back
/// runs from the withers to the croup along Z, and the nose.
#[derive(Debug, Clone, Copy)]
pub struct Marks {
    pub s: f32,
    pub knee: f32,
    pub belly: f32,
    pub back: f32,
    pub withers_z: f32,
    pub croup_z: f32,
    pub nose: Vec3,
}

/// The chestnut both horses are drawn in (linear): what a coat recolours from.
pub const CHESTNUT: Vec3 = Vec3::new(0.27, 0.11, 0.04);

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lin(r: f32, g: f32, b: f32) -> Vec3 {
    Vec3::new(r, g, b).map(|c| (c / 255.0).powf(2.2))
}

/// The `BodyRequest` kinds that get a horse.
pub const KINDS: [&str; 13] = [
    "horse",
    "mare",
    "stallion",
    "gelding",
    "pony",
    "wild_horse",
    "przewalski",
    "przewalskis_horse",
    "takhi",
    "konik",
    "fjord",
    "fjord_horse",
    "dun_horse",
];

/// Withers height (m) a horse kind stands at when the request names none: a pony 1.3, a
/// Przewalski's or a Konik 1.35, a Fjord 1.42, a riding horse 1.6.
pub fn withers_for(kind: &str) -> f32 {
    match kind {
        "pony" => 1.3,
        "wild_horse" | "przewalski" | "przewalskis_horse" | "takhi" | "konik" => 1.35,
        "fjord" | "fjord_horse" => 1.42,
        _ => 1.6,
    }
}

impl Coat {
    /// The coat a `BodyRequest` gets: a wild horse (`wild_horse`, `przewalski`, `takhi`) the
    /// Przewalski's, a `konik` or `fjord` a dun; a `pony` dun, bay, chestnut or grey and any
    /// other horse chestnut, bay, black, grey or dun, picked by the seed (seed 0 chestnut).
    pub fn of(kind: &str, seed: u64) -> Coat {
        use Coat::*;
        match kind {
            "wild_horse" | "przewalski" | "przewalskis_horse" | "takhi" => Przewalski,
            "konik" | "fjord" | "fjord_horse" | "dun_horse" => Dun,
            "pony" => [Dun, Bay, Chestnut, Grey][seed as usize % 4],
            _ => [Chestnut, Bay, Black, Bay, Grey, Dun][seed as usize % 6],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Coat::Chestnut => "chestnut",
            Coat::Bay => "bay",
            Coat::Black => "black",
            Coat::Grey => "grey",
            Coat::Dun => "dun",
            Coat::Przewalski => "przewalski",
        }
    }

    /// The body's colour (linear).
    pub fn body(self) -> Vec3 {
        match self {
            Coat::Chestnut => CHESTNUT,
            Coat::Bay => lin(80.0, 42.0, 25.0),
            Coat::Black => lin(30.0, 27.0, 26.0),
            Coat::Grey => lin(176.0, 174.0, 170.0),
            Coat::Dun => lin(172.0, 136.0, 92.0),
            Coat::Przewalski => lin(166.0, 120.0, 74.0),
        }
    }

    /// The lower legs', and the mane's and tail's unless [`Coat::mane`] says otherwise.
    pub fn points(self) -> Vec3 {
        match self {
            Coat::Chestnut => Vec3::new(0.018, 0.013, 0.011),
            Coat::Grey => lin(92.0, 90.0, 88.0),
            Coat::Black => lin(18.0, 16.0, 16.0),
            _ => lin(26.0, 21.0, 18.0),
        }
    }

    /// The mane's and tail's colour (linear).
    pub fn mane(self) -> Vec3 {
        match self {
            Coat::Chestnut => Vec3::new(0.16, 0.042, 0.015),
            Coat::Grey => lin(200.0, 198.0, 194.0),
            other => other.points(),
        }
    }

    /// A coat colour at `p` from the chestnut `c` it was drawn in: the chestnut's shading
    /// (its brightness against [`CHESTNUT`]) kept over the coat's colour there.
    pub fn recolor(self, c: Vec3, p: Vec3, m: &Marks) -> Vec3 {
        if self == Coat::Chestnut {
            return c;
        }
        let lum = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
        let k = (lum(c) / lum(CHESTNUT)).clamp(0.1, 3.0).powf(0.85);
        let s = m.s;
        let along = smoothstep(m.withers_z - 0.1 * s, m.withers_z + 0.1 * s, p.z)
            * (1.0 - smoothstep(m.croup_z - 0.1 * s, m.croup_z + 0.1 * s, p.z));
        let legs = 1.0 - smoothstep(m.knee - 0.02 * s, m.knee + 0.1 * s, p.y);
        let (pale, mealy, stripe, bars) = match self {
            Coat::Przewalski => (lin(222.0, 198.0, 160.0), 1.0, 1.0, 0.35),
            Coat::Dun => (lin(198.0, 170.0, 128.0), 0.3, 0.8, 0.2),
            Coat::Bay => (lin(150.0, 92.0, 52.0), 0.4, 0.0, 0.0),
            _ => (self.body(), 0.0, 0.0, 0.0),
        };
        let belly = (1.0 - smoothstep(m.belly - 0.02 * s, m.belly + 0.16 * s, p.y))
            * smoothstep(m.knee + 0.08 * s, m.knee + 0.2 * s, p.y)
            * along;
        let nose = 1.0 - smoothstep(0.1 * s, 0.24 * s, p.distance(m.nose));
        let mut out = self.body().lerp(pale, mealy * belly.max(nose));
        let dorsal = stripe
            * (1.0 - smoothstep(0.02 * s, 0.05 * s, p.x.abs()))
            * smoothstep(m.back - 0.16 * s, m.back - 0.04 * s, p.y)
            * along;
        out = out.lerp(self.points(), 0.85 * dorsal);
        // Primitive bars across the forearms and gaskins.
        let above = smoothstep(m.knee, m.knee + 0.04 * s, p.y)
            * (1.0 - smoothstep(m.knee + 0.2 * s, m.knee + 0.3 * s, p.y));
        let wave = (0.5 + 0.5 * (p.y / (0.045 * s) * std::f32::consts::TAU).sin()).powi(3);
        out = out.lerp(self.points(), bars * above * wave);
        out = out.lerp(self.points(), legs);
        out * k
    }
}

/// Legs in the order front left, front right, hind left, hind right.
pub fn gait() -> LeggedGait {
    let mut legs = Vec::new();
    for prefix in ["front", "hind"] {
        for side in 0..2 {
            legs.push(GaitLeg {
                bones: ["upper", "lower", "cannon", "hoof"]
                    .iter()
                    .map(|p| name(prefix, p, side))
                    .collect(),
                style: LegStyle::Hoofed,
                phase: 0.0,
                pole: if prefix == "front" {
                    Vec3::Z
                } else {
                    Vec3::NEG_Z
                },
                kind: FootKind::Hoof,
                foot_size: [0.13, 0.15],
                sole: 0.18,
                stance_offset: Vec3::ZERO,
                release: RIG.release[legs.len()].into(),
                fold: 1.0,
            });
        }
    }
    let stage = |name: &str, min_speed: f32, offsets: [f32; 4], duty: f32, bob: f32, pitch: f32| {
        GaitStage {
            name: name.into(),
            min_speed,
            offsets: offsets.to_vec(),
            duty,
            bob,
            pitch_deg: pitch,
        }
    };
    LeggedGait {
        body: "body".into(),
        legs,
        stages: vec![
            // Four-beat walk: LH, LF, RH, RF.
            stage("walk", 0.0, [0.25, 0.75, 0.0, 0.5], 0.64, 0.02, 1.5),
            // Two-beat trot: diagonal pairs.
            stage("trot", 2.4, [0.0, 0.5, 0.5, 0.0], 0.45, 0.05, 1.0),
            // Three-beat canter on the left lead: RH, then LH + RF, then LF.
            stage("canter", 5.0, [0.58, 0.32, 0.32, 0.0], 0.4, 0.07, 5.0),
            // Four-beat transverse gallop.
            stage("gallop", 8.5, [0.6, 0.48, 0.12, 0.0], 0.3, 0.06, 6.0),
        ],
        base_frequency: 0.75,
        frequency_per_speed: 0.13,
        step_height: 0.1,
        step_height_per_speed: 0.022,
        body_follow_ground: 0.8,
        body_tilt: 0.8,
        full_speed: 11.0,
        turn_radius: 1.2,
        mass_kg: 500.0,
        // The neck pumps once a stride, lowest as the leading foreleg takes the weight
        // (mid-stance at about 0.75 of a canter or gallop stride) and highest through the
        // hind push and suspension; the head counters part of it so the face stays steadier.
        sway: vec![
            GaitSway {
                bone: "neck_1".into(),
                axis: Vec3::X,
                amplitude_deg: 11.0,
                frequency: 1.0,
                phase: 0.0,
            },
            GaitSway {
                bone: "neck_2".into(),
                axis: Vec3::X,
                amplitude_deg: 4.0,
                frequency: 1.0,
                phase: 0.03,
            },
            GaitSway {
                bone: "head".into(),
                axis: Vec3::X,
                amplitude_deg: -7.0,
                frequency: 1.0,
                phase: 0.05,
            },
        ],
        ..Default::default()
    }
}

/// Muscles matching [`mesh`]'s targets. Leg loads come from the gait (`gait.load.N`).
pub fn muscles() -> Vec<Muscle> {
    let input = |name: &str, weight: f32| MuscleDriver::Input {
        name: name.into(),
        weight,
    };
    let muscle = |name: &str, bone: &str, drivers: Vec<MuscleDriver>| Muscle {
        name: name.into(),
        bulge: name.into(),
        sway: Some(format!("{name}.sway")),
        drivers,
        bone: bone.into(),
        rise_secs: 0.06,
        fall_secs: 0.35,
        ..Default::default()
    };
    let mut out = Vec::new();
    for (side, suffix) in SIDE.iter().enumerate() {
        let n = |m: &str| format!("{m}_{suffix}");
        let front_load = format!("gait.load.{side}");
        let hind_load = format!("gait.load.{}", side + 2);
        out.extend([
            muscle(
                &n("haunch"),
                &name("hind", "upper", side),
                vec![input(&hind_load, 0.55), input("gait.intensity", 0.55)],
            ),
            muscle(
                &n("shoulder"),
                &name("front", "upper", side),
                vec![input(&front_load, 0.45), input("gait.intensity", 0.45)],
            ),
            muscle(
                &n("forearm"),
                &name("front", "lower", side),
                vec![input(&front_load, 0.6), input("gait.intensity", 0.3)],
            ),
            muscle(
                &n("gaskin"),
                &name("hind", "lower", side),
                vec![input(&hind_load, 0.6), input("gait.intensity", 0.3)],
            ),
        ]);
    }
    out.push(muscle("neck", "neck_1", vec![input("gait.intensity", 0.7)]));
    out.push(Muscle {
        jiggle_hz: 2.5,
        jiggle_damping: 0.12,
        tone: 0.0,
        ..muscle("belly", "body", Vec::new())
    });
    out
}

pub fn tail() -> SpringChainDef {
    SpringChainDef {
        bones: vec![
            "tail_1".into(),
            "tail_2".into(),
            "tail_3".into(),
            "tail_4".into(),
        ],
        stiffness: 0.05,
        damping: 0.88,
        gravity: 0.7,
        wind: 0.6,
        tip_length: 0.26,
    }
}

/// Head and neck idle: breathing, looking around, ear-flick nod.
fn idle(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn("horse_idle", 6.0, 61, true, |ph| {
        let mut p = PoseBuilder::new(s);
        let look = cycle_sin(ph);
        let breath = cycle_sin(ph * 3.0);
        p.rot("neck_1", 1.5 * breath, 3.0 * look, 0.0)
            .rot("neck_2", 0.0, 4.0 * look, 1.0 * look)
            .rot("neck_3", -breath, 4.0 * look, 0.0)
            .rot("head", 2.0 * cycle_sin(ph * 2.0), 5.0 * look, -2.0 * look);
        p.take()
    })
}

pub fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let mut out = vec![idle(s)];
    out.extend(actions(s, None));
    out
}

/// The horse's actions for a horse rig fitted to a model (`s`, at `scale` times this horse's
/// size, its muzzle at `muzzle` in its head's frame at scale 1), named for it with
/// [`sized_name`] (`horse_graze@150cm.model` for `horse@150cm.model`): the head goes down
/// until the muzzle is as low as this horse's, held the way this horse holds it, whatever the
/// model's neck is like, and a foreleg lifted to rear or paw keeps to its own shoulder.
pub fn fitted_actions(s: &Skeleton, scale: f32, muzzle: Vec3) -> Vec<AnimationClip> {
    actions(s, Some(&Fit::new(s, scale, muzzle)))
}

/// How the actions carry over to a fitted horse rig (see [`fitted_actions`]).
struct Fit {
    scale: f32,
    /// The fitted skeleton brought to scale 1.
    unit: Skeleton,
    template: Skeleton,
    muzzle: Vec3,
    /// Each leg's top at scale 1, the fitted rig's less this horse's.
    tops: [Vec3; 4],
}

impl Fit {
    fn new(s: &Skeleton, scale: f32, muzzle: Vec3) -> Fit {
        let rest = s
            .rest
            .iter()
            .map(|x| crate::xform::Xf {
                t: x.t / scale,
                ..*x
            })
            .collect();
        let unit = Skeleton::from_parts(&s.name, s.names.to_vec(), s.parents.to_vec(), rest, None);
        let template = skeleton();
        let tops = std::array::from_fn(|leg| {
            let top = RIG.legs[leg][0];
            unit.rest_model[unit.bone(top)].t - template.rest_model[template.bone(top)].t
        });
        Fit {
            scale,
            unit,
            template,
            muzzle,
            tops,
        }
    }

    /// Neck pitches for the fitted rig that bring its muzzle down to `aim`'s height (m at
    /// scale 1) with the head's poll-to-muzzle line `aim`'s degrees below level ahead (`None`:
    /// as low as `base`'s brings this horse's, the head as it holds it). The neck's own
    /// pitches are scaled to the first that reaches, by bisection (past `base`'s, only the
    /// root's), and the head's is set to hold the angle.
    fn neck(&self, base: Stance, aim: Option<(f32, f32)>) -> [f32; 4] {
        let (nose, dir) = head_pose(&self.template, MUZZLE, &base);
        let (goal, want) = match aim {
            Some((height, below)) => {
                let below = below.to_radians();
                (height, (-below.sin()).atan2(-below.cos()))
            }
            None => (nose.y, dir.y.atan2(dir.z)),
        };
        let wrap = |a: f32| {
            (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
        };
        let pose = |t: f32| -> ([f32; 4], f32) {
            let mut st = base;
            // Past the pose's own bend, only the neck's root goes on swinging down (bending
            // every bone further would curl the nose under).
            let k = t.min(1.0);
            st.neck = [base.neck[0] * t, base.neck[1] * k, base.neck[2] * k, 0.0];
            let (_, d0) = head_pose(&self.unit, self.muzzle, &st);
            st.neck[3] = 10.0;
            let (_, d1) = head_pose(&self.unit, self.muzzle, &st);
            let a0 = d0.y.atan2(d0.z);
            let per = wrap(d1.y.atan2(d1.z) - a0) / 10.0;
            st.neck[3] = if per.abs() > 1e-6 {
                (wrap(want - a0) / per).clamp(-90.0, 90.0)
            } else {
                base.neck[3]
            };
            let (nose, _) = head_pose(&self.unit, self.muzzle, &st);
            (st.neck, nose.y)
        };
        let steps = 44;
        let at = |i: usize| 2.2 * i as f32 / steps as f32;
        let (mut lo, mut hi) = match (0..=steps).find(|&i| pose(at(i)).1 <= goal) {
            Some(0) => (0.0, 0.0),
            Some(i) => (at(i - 1), at(i)),
            None => {
                let low = (0..=steps)
                    .min_by(|a, b| pose(at(*a)).1.total_cmp(&pose(at(*b)).1))
                    .unwrap_or(steps);
                (at(low), at(low))
            }
        };
        for _ in 0..24 {
            let mid = 0.5 * (lo + hi);
            if pose(mid).1 > goal {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        pose(hi).0
    }

    /// `leg` set down `ahead` m forward of where it stands (`lift` m up), the cannon swung
    /// `tilt` degrees (+ its foot forward), the hoof kept flat; on this rig at scale 1.
    fn step(&self, leg: usize, ahead: f32, lift: f32, tilt: f32) -> Leg {
        let m = &self.unit.rest_model;
        let chain = RIG.legs[leg];
        let joint = m[self.unit.bone(chain[2])].t;
        let fetlock = m[self.unit.bone(chain[3])].t;
        let len = joint.distance(fetlock);
        let dir = Quat::from_rotation_x(tilt.to_radians()) * ((fetlock - joint) / len);
        let at = fetlock + Vec3::new(0.0, lift, -ahead);
        Leg::Free {
            joint: at - dir * len,
            cannon: dir,
            end: tilt,
            pole: if leg < 2 { Vec3::Z } else { Vec3::NEG_Z },
        }
    }

    /// A foreleg's free pose moved with the fitted rig's shoulder.
    fn leg(&self, leg: usize, l: Leg) -> Leg {
        match l {
            Leg::Free {
                joint,
                cannon,
                end,
                pole,
            } => Leg::Free {
                joint: joint + self.tops[leg],
                cannon,
                end,
                pole,
            },
            l => l,
        }
    }
}

/// Where the muzzle (`muzzle`, in the head's frame) is in `base`'s first pose on `s` at scale
/// 1, and which way it lies from the head.
fn head_pose(s: &Skeleton, muzzle: Vec3, base: &Stance) -> (Vec3, Vec3) {
    let keys = [base.at(0.0), base.at(1.0)];
    let (posed, _) = sample(&RIG, s, 1.0, &keys, 0.0);
    let mut local = s.rest.clone();
    for (b, x) in &posed {
        let k = s.bone(b);
        local[k].r = x.r;
        if x.t != Vec3::ZERO {
            local[k].t = x.t;
        }
    }
    let mut model = s.rest_model.clone();
    s.to_model(&local, &mut model);
    let head = &model[s.bone("head")];
    (head.transform_point(muzzle), head.r * muzzle)
}

/// What the horse's actions move.
const RIG: Rig = Rig {
    legs: [
        &[
            "front_upper_l",
            "front_lower_l",
            "front_cannon_l",
            "front_hoof_l",
        ],
        &[
            "front_upper_r",
            "front_lower_r",
            "front_cannon_r",
            "front_hoof_r",
        ],
        &[
            "hind_upper_l",
            "hind_lower_l",
            "hind_cannon_l",
            "hind_hoof_l",
        ],
        &[
            "hind_upper_r",
            "hind_lower_r",
            "hind_cannon_r",
            "hind_hoof_r",
        ],
    ],
    release: [
        "release.front_l",
        "release.front_r",
        "release.hind_l",
        "release.hind_r",
    ],
    neck: &["neck_1", "neck_2", "neck_3", "head"],
    jaw: None,
    tail: &["tail_1", "tail_2", "tail_3", "tail_4"],
    loin: None,
};

/// The horse's actions ([`crate::actions`]): `horse_graze`, `horse_drink`, `horse_rear`,
/// `horse_shake` and `horse_paw`.
pub const ACTIONS: [&str; 5] = ["graze", "drink", "rear", "shake", "paw"];

/// Where the muzzle is in the head bone's frame (the head bone sits at the poll), m.
pub const MUZZLE: Vec3 = Vec3::new(0.0, -0.34, -0.42);

/// How high the muzzle comes down to graze, m (at full size): lips on the grass.
const GRAZE_MUZZLE: f32 = 0.06;
/// How steeply the head hangs to graze: its poll-to-muzzle line, degrees below level ahead.
const GRAZE_HEAD: f32 = 80.0;
/// How far ahead the leading foreleg stands while grazing, m (at full size).
const GRAZE_STEP: f32 = 0.3;

/// How high the head bone (the poll) is at rest, m: a horse of another size reaches with its
/// muzzle scaled by its own head's height over this.
pub fn head_height() -> f32 {
    static HEAD: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *HEAD.get_or_init(|| {
        let s = skeleton();
        s.rest_model[s.bone("head")].t.y
    })
}

fn actions(s: &Skeleton, fit: Option<&Fit>) -> Vec<AnimationClip> {
    let rest = Stance::REST;
    // This horse's own rig is fitted to itself (its neck still solved to reach the grass).
    let own;
    let fit = match fit {
        Some(f) => f,
        None => {
            own = Fit::new(s, 1.0, MUZZLE);
            &own
        }
    };
    let scale = fit.scale;
    let name = |action: &str| sized_name(&format!("horse_{action}"), &s.name);
    // The neck's pitches for a pose (down to a height with the head at an angle, or as low
    // and as this horse's goes), and a free leg's, on this rig.
    let neck = |base: Stance, aim: Option<(f32, f32)>| fit.neck(base, aim);
    let leg = |k: usize, l: Leg| fit.leg(k, l);
    // Head down to the grass, nibbling, then up. Going down, the left foreleg steps out
    // ahead (a grazing horse stands split, one foreleg forward, so the short neck reaches
    // the ground); halfway, the right one steps up a little as it moves on; coming up, it
    // squares up again.
    // The forehand lowered and tipped forward, so the neck can slope ahead to the grass.
    let planted = [Leg::Planted; 4];
    let split = |left: Leg, right: Leg| [left, right, Leg::Planted, Leg::Planted];
    let out = fit.step(0, GRAZE_STEP, 0.0, 8.0);
    let lifting = fit.step(0, 0.4 * GRAZE_STEP, 0.13, -22.0);
    let up_r = fit.step(1, 0.5 * GRAZE_STEP, 0.12, -24.0);
    let on_r = fit.step(1, 0.35 * GRAZE_STEP, 0.0, 4.0);
    let back_r = fit.step(1, 0.0, 0.11, -18.0);
    let down = Stance {
        body: Vec3::new(0.0, -0.07, -0.03),
        pitch: -8.0,
        neck: [-60.0, -8.0, -4.0, -18.0],
        tail: -4.0,
        legs: split(out, Leg::Planted),
        ..rest
    };
    let down = Stance {
        neck: neck(down, Some((GRAZE_MUZZLE, GRAZE_HEAD))),
        ..down
    };
    let nibble = |at: f32, yaw: f32, nod: f32, legs: [Leg; 4]| Stance {
        neck_yaw: [yaw, yaw * 0.6, yaw * 0.3, 0.0],
        neck: [down.neck[0], down.neck[1], down.neck[2], down.neck[3] + nod],
        legs,
        ..down.at(at)
    };
    let moved = split(out, on_r);
    let graze = action_clip(
        &RIG,
        s,
        scale,
        &name("graze"),
        &[
            rest.at(0.0),
            Stance {
                legs: split(lifting, Leg::Planted),
                body: Vec3::new(0.0, -0.02, -0.01),
                neck: [-20.0, -4.0, -2.0, -8.0],
                ..rest.at(0.45)
            },
            Stance {
                legs: split(out, Leg::Planted),
                ..down.at(0.85)
            },
            down.at(1.3),
            nibble(2.2, 4.0, -5.0, down.legs),
            nibble(3.0, 6.0, 2.0, down.legs),
            nibble(3.4, 2.0, -1.0, split(out, up_r)),
            nibble(3.8, -3.0, -6.0, moved),
            nibble(4.8, -5.0, 3.0, moved),
            nibble(5.6, 0.0, -2.0, moved),
            Stance {
                legs: split(lifting, on_r),
                body: Vec3::new(0.0, -0.03, -0.02),
                neck: [-24.0, -5.0, -2.0, -8.0],
                ..rest.at(6.2)
            },
            Stance {
                legs: split(Leg::Planted, back_r),
                ..rest.at(6.6)
            },
            Stance {
                legs: planted,
                ..rest.at(7.0)
            },
        ],
        &[(1.0, 0.0), (1.3, 1.0), (5.6, 1.0), (6.1, 0.0)],
    );
    // Head down to a trough's water, drinking in pulls, then up.
    let low = Stance {
        neck: [-38.0, -16.0, -8.0, -20.0],
        pitch: -2.0,
        ..rest
    };
    let low = Stance {
        neck: neck(low, None),
        ..low
    };
    let pull = |at: f32, k: f32| Stance {
        neck: [
            low.neck[0] - 2.0 * k,
            low.neck[1],
            low.neck[2],
            low.neck[3] - 3.0 * k,
        ],
        ..low.at(at)
    };
    let drink = action_clip(
        &RIG,
        s,
        scale,
        &name("drink"),
        &[
            rest.at(0.0),
            low.at(1.1),
            pull(1.9, 1.0),
            pull(2.5, 0.0),
            pull(3.1, 1.0),
            pull(3.7, 0.0),
            pull(4.3, 1.0),
            low.at(5.0),
            rest.at(6.4),
        ],
        &[(0.8, 0.0), (1.1, 1.0), (5.0, 1.0), (5.5, 0.0)],
    );
    // Gathering onto the haunches, up on the hind legs with the forelegs folded and
    // pawing the air, then down again.
    let folded = |lift: f32, reach: f32| Leg::Free {
        joint: Vec3::new(0.2, 1.25 + lift, -0.75 - reach),
        cannon: Vec3::new(0.0, -0.75, 0.6),
        end: 40.0,
        pole: Vec3::Z,
    };
    let mirror = |l: Leg| match l {
        Leg::Free {
            joint,
            cannon,
            end,
            pole,
        } => Leg::Free {
            joint: Vec3::new(-joint.x, joint.y, joint.z),
            cannon,
            end,
            pole,
        },
        l => l,
    };
    let gather = Stance {
        body: Vec3::new(0.0, -0.08, 0.12),
        pitch: 6.0,
        neck: [8.0, 4.0, 0.0, 6.0],
        ..rest
    };
    let up = |at: f32, a: f32, b: f32| Stance {
        at,
        body: Vec3::new(0.0, -0.05, 0.42),
        pitch: 42.0,
        neck: [14.0, 6.0, 4.0, 14.0],
        tail: -12.0,
        legs: [
            leg(0, mirror(folded(a, 0.05 * a))),
            leg(1, folded(b, 0.05 * b)),
            Leg::Planted,
            Leg::Planted,
        ],
        ..rest
    };
    let rear = action_clip(
        &RIG,
        s,
        scale,
        &name("rear"),
        &[
            rest.at(0.0),
            gather.at(0.45),
            up(1.0, 0.1, 0.0),
            up(1.35, -0.05, 0.12),
            up(1.7, 0.1, -0.02),
            gather.at(2.25),
            rest.at(2.8),
        ],
        &[(0.0, 0.0)],
    );
    // Shaking the head and neck from side to side.
    let shake_to = |at: f32, side: f32| Stance {
        neck_yaw: [6.0 * side, 14.0 * side, 10.0 * side, 8.0 * side],
        head_roll: 18.0 * side,
        roll: -2.0 * side,
        neck: [4.0, 0.0, 0.0, -6.0],
        ..rest.at(at)
    };
    let shake = action_clip(
        &RIG,
        s,
        scale,
        &name("shake"),
        &[
            rest.at(0.0),
            shake_to(0.25, 1.0),
            shake_to(0.5, -1.0),
            shake_to(0.72, 1.0),
            shake_to(0.92, -0.8),
            shake_to(1.1, 0.4),
            rest.at(1.5),
        ],
        &[(0.0, 0.0)],
    );
    // Pawing the ground with the right foreleg: lifted, reached forward and scraped back,
    // twice, the head down watching.
    let watch = Stance {
        neck: [-14.0, -6.0, -4.0, -10.0],
        ..rest
    };
    let fore = |at: f32, joint: Vec3, cannon: Vec3| Stance {
        legs: [
            Leg::Planted,
            leg(
                1,
                Leg::Free {
                    joint,
                    cannon,
                    end: 20.0,
                    pole: Vec3::Z,
                },
            ),
            Leg::Planted,
            Leg::Planted,
        ],
        ..watch.at(at)
    };
    let lift = (Vec3::new(0.2, 0.72, -0.86), Vec3::new(0.0, -0.8, 0.55));
    let ahead = (Vec3::new(0.2, 0.6, -1.02), Vec3::new(0.0, -0.95, -0.3));
    let scrape = (Vec3::new(0.2, 0.53, -0.7), Vec3::new(0.0, -1.0, 0.12));
    let paw = action_clip(
        &RIG,
        s,
        scale,
        &name("paw"),
        &[
            rest.at(0.0),
            fore(0.35, lift.0, lift.1),
            fore(0.65, ahead.0, ahead.1),
            fore(0.95, scrape.0, scrape.1),
            fore(1.25, lift.0, lift.1),
            fore(1.55, ahead.0, ahead.1),
            fore(1.85, scrape.0, scrape.1),
            watch.at(2.2),
            rest.at(2.6),
        ],
        &[(0.0, 0.0)],
    );
    vec![graze, drink, rear, shake, paw]
}

pub fn graph() -> AnimGraph {
    AnimGraph {
        name: GRAPH.into(),
        root: NodeDef::clip("horse_idle"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::muscle::MorphWeights;

    /// The muzzle's height at `t` s into `clip` on `s` (muzzle in the head's frame).
    fn muzzle_at(clip: &AnimationClip, s: &Skeleton, muzzle: Vec3, t: f32) -> f32 {
        let binding = crate::clip::ClipBinding::new(clip, s);
        let mut local = s.rest.clone();
        clip.sample(t, &binding, &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model[s.bone("head")].transform_point(muzzle).y
    }

    #[test]
    fn a_grazing_horse_stands_with_a_foreleg_out_ahead() {
        let horse = skeleton();
        let clips = clips(&horse);
        let graze = clips.iter().find(|c| c.name == "horse_graze").unwrap();
        let hooves = |t: f32| {
            let binding = crate::clip::ClipBinding::new(graze, &horse);
            let mut local = horse.rest.clone();
            graze.sample(t, &binding, &mut local);
            let mut model = horse.rest_model.clone();
            horse.to_model(&local, &mut model);
            ["front_hoof_l", "front_hoof_r"].map(|b| model[horse.bone(b)].t)
        };
        let rest = ["front_hoof_l", "front_hoof_r"].map(|b| horse.rest_model[horse.bone(b)].t);
        let [l, r] = hooves(2.5);
        assert!(
            l.z < rest[0].z - 0.25,
            "left fore out ahead: {l} from {}",
            rest[0]
        );
        assert!((l.y - rest[0].y).abs() < 0.02, "and on the ground: {l}");
        let [l, r2] = hooves(4.5);
        assert!(
            l.z < r2.z - 0.12 && r2.z < r.z - 0.05,
            "the right steps up: {r} {r2}"
        );
        let [l, r] = hooves(7.0);
        for (h, at) in [(l, rest[0]), (r, rest[1])] {
            assert!(h.distance(at) < 0.01, "squared up again: {h} {at}");
        }
    }

    #[test]
    fn a_horse_grazes_with_its_lips_on_the_grass_on_its_own_neck_or_another() {
        let horse = skeleton();
        let own = clips(&horse);
        // A shorter, lower-set neck, a horse 1.2 times the size, and a muzzle further out.
        let scale = 1.2;
        let mut rest = horse.rest.clone();
        for b in ["neck_2", "neck_3", "head"] {
            rest[horse.bone(b)].t *= Vec3::new(1.0, 0.7, 1.15);
        }
        for x in &mut rest {
            x.t *= scale;
        }
        let name = "horse@180cm.test";
        let fitted = Skeleton::from_parts(
            name,
            horse.names.to_vec(),
            horse.parents.to_vec(),
            rest,
            None,
        );
        let muzzle = MUZZLE + Vec3::new(0.0, 0.0, -0.06);
        let made = fitted_actions(&fitted, scale, muzzle);
        let names: Vec<&str> = made.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            ACTIONS
                .map(|a| format!("horse_{a}@180cm.test"))
                .iter()
                .map(|n| n.as_str())
                .collect::<Vec<_>>()
        );
        for (action, at) in [("graze", 1.3), ("drink", 1.1)] {
            let base = own
                .iter()
                .find(|c| c.name == format!("horse_{action}"))
                .unwrap();
            let fit = made
                .iter()
                .find(|c| c.name.starts_with(&format!("horse_{action}@")))
                .unwrap();
            let want = muzzle_at(base, &horse, MUZZLE, at) * scale;
            if action == "graze" {
                assert!(
                    want < 0.1 * scale,
                    "the horse grazes with its muzzle at {want}"
                );
            }
            let got = muzzle_at(fit, &fitted, muzzle * scale, at);
            assert!(
                (got - want).abs() < 0.02 * scale,
                "{action}: muzzle at {got}, the horse's at {want}"
            );
            // Without the fit, the horse's own pitches leave it well off the ground.
            let unfit = muzzle_at(base, &fitted, muzzle * scale, at);
            assert!(
                (unfit - want).abs() > 0.05,
                "{action}: unfitted muzzle at {unfit}"
            );
        }
    }

    #[test]
    fn wild_horses_are_przewalskis_konik_and_fjord_dun_and_the_rest_vary_by_seed() {
        for kind in ["wild_horse", "przewalski", "takhi"] {
            assert_eq!(Coat::of(kind, 3), Coat::Przewalski, "{kind}");
            assert!(withers_for(kind) < 1.4);
        }
        assert_eq!(Coat::of("konik", 0), Coat::Dun);
        assert_eq!(Coat::of("fjord", 5), Coat::Dun);
        assert!(withers_for("pony") < 1.35 && withers_for("horse") > 1.55);
        let coats: std::collections::HashSet<_> = (0..12).map(|s| Coat::of("horse", s)).collect();
        assert!(coats.len() >= 4, "{coats:?}");
        assert!(
            KINDS
                .iter()
                .all(|k| crate::build::wild::Wild::of_kind(k).is_none())
        );
        // A dun's body is paler than a chestnut's, its legs stay dark, and a Przewalski's
        // belly and muzzle are mealy pale.
        let lum = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
        let mean = |m: &SkinnedMesh, f: &dyn Fn(Vec3) -> bool| {
            let (sum, n) = m
                .vertices
                .iter()
                .filter(|v| f(v.position))
                .fold((0.0, 0), |(s, n), v| (s + lum(v.color.truncate()), n + 1));
            sum / n.max(1) as f32
        };
        let flank = |p: Vec3| p.y > 1.1 && p.y < 1.4 && p.z.abs() < 0.3 && p.x.abs() > 0.2;
        let cannon = |p: Vec3| p.y > 0.25 && p.y < 0.45;
        let belly = |p: Vec3| p.y < 0.95 && p.y > 0.8 && p.z.abs() < 0.3 && p.x.abs() < 0.15;
        let (chestnut, dun, wild) = (mesh(), mesh_with(Coat::Dun), mesh_with(Coat::Przewalski));
        assert!(mean(&dun, &flank) > 1.5 * mean(&chestnut, &flank));
        assert!(mean(&dun, &cannon) < 0.5 * mean(&dun, &flank));
        assert!(mean(&wild, &belly) > 1.2 * mean(&wild, &flank));
    }

    #[test]
    fn horse_stands_on_its_hooves() {
        let s = skeleton();
        for side in 0..2 {
            for prefix in ["front", "hind"] {
                let f = s.rest_model[s.bone(&name(prefix, "hoof", side))].t;
                assert!((f.y - 0.18).abs() < 1e-4);
            }
        }
        let mesh = mesh();
        assert!(mesh.triangle_count() > 6000, "{}", mesh.triangle_count());
        let lowest = mesh
            .vertices
            .iter()
            .map(|v| v.position.y)
            .fold(f32::MAX, f32::min);
        assert!(lowest.abs() < 0.02, "hooves end at {lowest}");
        let morphs = MorphWeights::new(mesh.morph_names());
        for m in muscles() {
            assert!(morphs.index_of(&m.bulge).is_some(), "{}", m.bulge);
        }
    }
}
