//! The tools of a village's trades, for games' yards and workrooms: a wash copper on its
//! stone fire-house with a washing line of laundry, a chopping block with the axe in it, a
//! potter's kick wheel with pots drying on a plank, a sawhorse under planks, an upright
//! warp-weighted loom, a domed bread oven with its peel and loaves, and a healer's mortar.
//!
//! Pieces go into an [`outbuilding::Kit`](crate::outbuilding::Kit) like the room and yard
//! pieces, each in its own frame (front toward +Z unless said); the game keeps its colliders.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine::core::math::Rng;
use engine::prelude::*;

use crate::outbuilding::{Kit, log_post};
use crate::village::{Mb, Part};

/// Hewn oak.
const OAK: Vec3 = Vec3::new(0.46, 0.34, 0.23);
/// Grey, weathered outdoor wood.
const GREY_WOOD: Vec3 = Vec3::new(0.58, 0.55, 0.5);
/// Beaten copper, dulled by the wash.
const COPPER: Vec3 = Vec3::new(0.62, 0.34, 0.2);
/// Forged iron.
const IRON: Vec3 = Vec3::new(0.2, 0.19, 0.18);
/// Raw clay, wet and dry.
const CLAY_WET: Vec3 = Vec3::new(0.5, 0.3, 0.2);
const CLAY_DRY: Vec3 = Vec3::new(0.72, 0.52, 0.38);
/// Bleached linen and a few dyed wools for laundry and cloth.
const CLOTHS: [Vec3; 5] = [
    Vec3::new(0.86, 0.83, 0.75),
    Vec3::new(0.8, 0.76, 0.66),
    Vec3::new(0.26, 0.32, 0.45),
    Vec3::new(0.5, 0.2, 0.15),
    Vec3::new(0.42, 0.44, 0.3),
];
/// Baked crust.
const CRUST: Vec3 = Vec3::new(0.62, 0.36, 0.16);

/// An axis-aligned frame for a bar from `a` to `b`: the axis along it and two square to it.
fn frame(a: Vec3, b: Vec3) -> [Vec3; 3] {
    let t = (b - a).normalize_or(Vec3::Y);
    let side = if t.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let n = t.cross(side).normalize();
    [t, n, t.cross(n)]
}

/// A squared timber from `a` to `b`, `w` by `d`.
#[allow(clippy::too_many_arguments)]
fn bar(m: &mut Mb, a: Vec3, b: Vec3, w: f32, d: f32, col: Vec3, rough: f32, seed: u64) {
    m.cbox_rough(
        (a + b) * 0.5,
        frame(a, b),
        Vec3::new(a.distance(b) * 0.5, w * 0.5, d * 0.5),
        w.min(d) * 0.2,
        col,
        0,
        rough,
        seed,
    );
}

/// A round rod from `a` to `b`, `r` thick.
fn rod(m: &mut Mb, a: Vec3, b: Vec3, r: f32, col: Vec3) {
    let ax = (b - a).normalize_or(Vec3::Y);
    m.lathe_axis(
        a,
        ax,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(r, 0.0),
            Vec2::new(r, a.distance(b)),
            Vec2::new(0.0, a.distance(b)),
        ],
        7,
        col,
        0.0,
    );
}

/// Rough stones laid in courses round a box from y = 0 to `h`, `half` across (x, z), leaving
/// `gap` ([x0, x1, y0, y1] on the front face, +Z) open.
fn coursed_box(k: &mut Kit, half: Vec2, h: f32, gap: [f32; 4], seed: u64) {
    let mut rng = Rng::new(seed ^ 0xc0b5_0000);
    let m = k.get(Part::Stone);
    let course = 0.15;
    let n = (h / course).round().max(1.0) as usize;
    let ch = h / n as f32;
    for row in 0..n {
        let y = row as f32 * ch;
        // Four faces: (start corner, run direction, length, outward normal).
        let faces = [
            (
                Vec3::new(-half.x, 0.0, half.y),
                Vec3::X,
                2.0 * half.x,
                Vec3::Z,
            ),
            (
                Vec3::new(half.x, 0.0, -half.y),
                Vec3::NEG_X,
                2.0 * half.x,
                Vec3::NEG_Z,
            ),
            (
                Vec3::new(half.x, 0.0, half.y),
                Vec3::NEG_Z,
                2.0 * half.y,
                Vec3::X,
            ),
            (
                Vec3::new(-half.x, 0.0, -half.y),
                Vec3::Z,
                2.0 * half.y,
                Vec3::NEG_X,
            ),
        ];
        for (fi, (start, dir, len, out)) in faces.into_iter().enumerate() {
            let mut u = if row % 2 == 0 { 0.0 } else { -0.12 };
            while u < len {
                let w = rng.range(0.2, 0.34);
                let (a, b) = (u.max(0.0), (u + w).min(len));
                u += w;
                if b - a < 0.05 {
                    continue;
                }
                let mid = (a + b) * 0.5;
                if fi == 0 {
                    let x = start.x + mid;
                    if x > gap[0] && x < gap[1] && y + ch * 0.5 > gap[2] && y + ch * 0.5 < gap[3] {
                        continue;
                    }
                }
                let c = start + dir * mid + Vec3::Y * (y + ch * 0.5) - out * 0.07;
                let tint = Vec3::new(0.62, 0.58, 0.52) * rng.range(0.72, 1.08);
                m.cbox_rough(
                    c,
                    [dir, Vec3::Y, out],
                    Vec3::new((b - a) * 0.5 - 0.008, ch * 0.5 - 0.008, 0.08),
                    0.02,
                    tint,
                    0,
                    0.012,
                    seed ^ ((row * 64 + fi * 16) as u64) ^ (u.to_bits() as u64),
                );
            }
        }
    }
    // Mortar behind the stones, so no daylight shows between them.
    m.cbox(
        Vec3::new(0.0, h * 0.5, 0.0),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(half.x - 0.05, h * 0.5, half.y - 0.05),
        0.0,
        Vec3::new(0.42, 0.4, 0.36),
        0,
    );
}

/// A wash copper on its fire-house in a yard, standing on y = 0: a square of coursed stones
/// `h` high with the fire's mouth in the front (+Z, 0.6 wide, 0.22 high) and a sooty slab
/// inside it, the copper (`r` round) set into the top with its rolled rim, a board lid half
/// across it and the wash dolly leaning on it.
pub fn wash_copper(k: &mut Kit, half: f32, h: f32, r: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x3a5c_0000);
    coursed_box(k, Vec2::splat(half), h, [-0.3, 0.3, 0.05, 0.42], seed);
    // The firebox behind the mouth: soot.
    k.get(Part::Stone).cbox(
        Vec3::new(0.0, 0.2, half - 0.2),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(0.3, 0.17, 0.14),
        0.0,
        Vec3::splat(0.04),
        0,
    );
    // A flat cope over the stones.
    k.get(Part::Stone).cbox_rough(
        Vec3::new(0.0, h + 0.03, 0.0),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(half + 0.02, 0.03, half + 0.02),
        0.015,
        Vec3::new(0.6, 0.57, 0.52),
        0,
        0.006,
        seed ^ 1,
    );
    // The copper: its belly sunk in the stones, the rim rolled over the cope.
    let top = h + 0.06;
    k.get(Part::Iron).lathe(
        Vec3::new(0.0, top - 0.35, 0.0),
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(r * 0.6, 0.02),
            Vec2::new(r * 0.92, 0.16),
            Vec2::new(r, 0.34),
            Vec2::new(r + 0.035, 0.36),
            Vec2::new(r + 0.035, 0.385),
            Vec2::new(r - 0.01, 0.385),
            Vec2::new(r - 0.02, 0.3),
            Vec2::new(0.0, 0.3),
        ],
        24,
        COPPER,
        0.0,
    );
    // Grey water in it.
    k.get(Part::Glass).lathe(
        Vec3::new(0.0, top - 0.06, 0.0),
        &[Vec2::new(0.0, 0.0), Vec2::new(r - 0.02, 0.0)],
        20,
        Vec3::new(0.5, 0.52, 0.5),
        0.0,
    );
    // The lid: three boards on two battens, pushed half off.
    let tm = k.get(Part::Timber);
    let lid = Vec3::new(r * 0.55, top + 0.33, -0.05);
    for i in 0..3 {
        tm.cbox(
            lid + Vec3::new(0.0, 0.02, (i as f32 - 1.0) * 0.19),
            [Vec3::X, Vec3::Y, Vec3::Z],
            Vec3::new(r + 0.05, 0.012, 0.09),
            0.004,
            GREY_WOOD * rng.range(0.85, 1.05),
            0,
        );
    }
    for x in [-0.25, 0.25] {
        tm.cbox(
            lid + Vec3::new(x, 0.0, 0.0),
            [Vec3::X, Vec3::Y, Vec3::Z],
            Vec3::new(0.025, 0.012, r * 0.85),
            0.004,
            GREY_WOOD * 0.8,
            0,
        );
    }
    // The dolly: a T-handled pole with its foot in the water, leaning on the rim.
    let foot = Vec3::new(-r * 0.4, top - 0.2, 0.1);
    let head = Vec3::new(-r - 0.25, top + 0.9, 0.3);
    rod(tm, foot, head, 0.02, OAK * 1.2);
    rod(
        tm,
        head + Vec3::new(0.0, 0.0, -0.16),
        head + Vec3::new(0.0, 0.0, 0.16),
        0.018,
        OAK * 1.2,
    );
}

/// A washing line between two posts `len` apart along X (from x = 0), the rope `h` up and
/// sagging, with linen and wool pegged out on it to dry.
pub fn washing_line(k: &mut Kit, len: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x3a51_0000);
    log_post(k, Vec3::ZERO, h + 0.15, 0.06, seed ^ 1);
    log_post(k, Vec3::X * len, h + 0.15, 0.06, seed ^ 2);
    let sag = 0.06 * len;
    let line = |x: f32| {
        let s = x / len;
        Vec3::new(x, h - sag * 4.0 * s * (1.0 - s), 0.0)
    };
    let segs = 20;
    let rope = Vec3::new(0.66, 0.6, 0.48);
    for i in 0..segs {
        let (a, b) = (
            line(len * i as f32 / segs as f32),
            line(len * (i + 1) as f32 / segs as f32),
        );
        bar(k.get(Part::Plaster), a, b, 0.008, 0.008, rope, 0.0, 0);
    }
    // The wash: sheets, shirts and cloths, each hanging from the line in a few soft folds.
    let mut x = 0.3;
    let mut i = 0;
    while x < len - 0.4 {
        let w = rng.range(0.45, 0.9).min(len - 0.3 - x);
        let drop = rng.range(0.45, 0.95);
        let col = CLOTHS[(i + seed as usize) % CLOTHS.len()] * rng.range(0.9, 1.04);
        let folds = ((w / 0.12) as usize).max(3);
        let m = k.get(Part::Plaster);
        for f in 0..folds {
            let (u0, u1) = (f as f32 / folds as f32, (f + 1) as f32 / folds as f32);
            let (x0, x1) = (x + w * u0, x + w * u1);
            let z = |u: f32| 0.025 * (u * folds as f32 * PI).sin();
            let (t0, t1) = (line(x0), line(x1));
            let pts = [
                Vec3::new(x0, t0.y - 0.01, z(u0)),
                Vec3::new(x1, t1.y - 0.01, z(u1)),
                Vec3::new(x1, t1.y - drop, z(u1) + 0.01),
                Vec3::new(x0, t0.y - drop, z(u0) + 0.01),
            ];
            for facing in [Vec3::Z, Vec3::NEG_Z] {
                let p = if facing.z > 0.0 {
                    pts
                } else {
                    [pts[1], pts[0], pts[3], pts[2]]
                };
                m.face(&p, facing, Vec3::Y, Vec3::X, col);
            }
        }
        // Two pegs.
        for px in [x + 0.04, x + w - 0.04] {
            let p = line(px);
            k.get(Part::Timber).cbox(
                p + Vec3::Y * -0.02,
                [Vec3::X, Vec3::Y, Vec3::Z],
                Vec3::new(0.008, 0.04, 0.012),
                0.003,
                GREY_WOOD,
                0,
            );
        }
        x += w + rng.range(0.08, 0.2);
        i += 1;
    }
}

/// A chopping block on y = 0: a sawn stump with the axe stuck in its top, split logs fallen
/// round it and a few chips.
pub fn chopping_block(k: &mut Kit, seed: u64) {
    let mut rng = Rng::new(seed ^ 0xc409_0000);
    let h = 0.5;
    log_post(k, Vec3::ZERO, h, 0.27, seed);
    k.get(Part::Timber).lathe(
        Vec3::new(0.0, h - 0.01, 0.0),
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.24, 0.0),
            Vec2::new(0.24, 0.02),
            Vec2::new(0.0, 0.02),
        ],
        12,
        Vec3::new(0.7, 0.58, 0.42),
        0.0,
    );
    // The axe: its bit sunk in the top, the haft rising at a slant.
    let bit = Vec3::new(0.04, h + 0.02, 0.0);
    let haft_end = bit + Vec3::new(0.5, 0.42, 0.08);
    rod(k.get(Part::Timber), bit, haft_end, 0.018, OAK * 1.3);
    k.get(Part::Iron).cbox(
        bit + Vec3::new(-0.02, 0.01, 0.0),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(0.09, 0.03, 0.012),
        0.004,
        IRON,
        0,
    );
    // Split logs round about.
    for i in 0..5 {
        let a = rng.range(0.0, TAU);
        let d = rng.range(0.45, 0.8);
        let c = Vec3::new(a.cos() * d, 0.06, a.sin() * d);
        let yaw = rng.range(0.0, PI);
        let dir = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
        let len = rng.range(0.3, 0.42);
        let m = k.get(Part::Timber);
        m.cbox_rough(
            c,
            [dir, Vec3::Y, dir.cross(Vec3::Y)],
            Vec3::new(len * 0.5, 0.055, 0.07),
            0.02,
            Vec3::new(0.72, 0.6, 0.44) * rng.range(0.8, 1.05),
            0,
            0.01,
            seed ^ (10 + i),
        );
    }
}

/// A potter's kick wheel standing on y = 0, the potter's seat toward +Z: a frame of four
/// legs and rails, a heavy flywheel near the floor, the shaft, the wheel head at 0.6 m with
/// a pot half thrown on it, the seat board and a bowl of slip.
pub fn potters_wheel(k: &mut Kit, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x9077_0000);
    let tm = k.get(Part::Timber);
    let (hx, hz) = (0.32, 0.42);
    for (x, z) in [(-hx, -hz), (hx, -hz), (-hx, hz), (hx, hz)] {
        let top = if z > 0.0 { 0.5 } else { 0.58 };
        bar(
            tm,
            Vec3::new(x, 0.0, z),
            Vec3::new(x, top, z),
            0.06,
            0.06,
            OAK,
            0.004,
            seed ^ 1,
        );
    }
    for (y, z) in [(0.12, -hz), (0.12, hz), (0.56, -hz)] {
        bar(
            tm,
            Vec3::new(-hx, y, z),
            Vec3::new(hx, y, z),
            0.05,
            0.04,
            OAK,
            0.004,
            seed ^ 2,
        );
    }
    for x in [-hx, hx] {
        bar(
            tm,
            Vec3::new(x, 0.12, -hz),
            Vec3::new(x, 0.12, hz),
            0.05,
            0.04,
            OAK,
            0.004,
            seed ^ 3,
        );
    }
    // The seat board over the back rails.
    tm.cbox(
        Vec3::new(0.0, 0.52, hz - 0.05),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(hx + 0.04, 0.02, 0.14),
        0.006,
        OAK * 1.1,
        0,
    );
    // The shaft and the flywheel.
    let (cx, cz) = (0.0, -0.1);
    rod(
        tm,
        Vec3::new(cx, 0.06, cz),
        Vec3::new(cx, 0.6, cz),
        0.025,
        IRON * 2.0,
    );
    tm.lathe(
        Vec3::new(cx, 0.08, cz),
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.3, 0.0),
            Vec2::new(0.31, 0.04),
            Vec2::new(0.3, 0.08),
            Vec2::new(0.0, 0.08),
        ],
        20,
        OAK * 0.8,
        0.0,
    );
    // The wheel head, clay-smeared.
    tm.lathe(
        Vec3::new(cx, 0.6, cz),
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.16, 0.0),
            Vec2::new(0.17, 0.03),
            Vec2::new(0.0, 0.03),
        ],
        18,
        CLAY_WET * 1.2,
        0.0,
    );
    // A jar half thrown, wet.
    let hgt = rng.range(0.16, 0.22);
    k.get(Part::Plaster).lathe(
        Vec3::new(cx, 0.63, cz),
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.07, 0.0),
            Vec2::new(0.085, hgt * 0.4),
            Vec2::new(0.06, hgt * 0.85),
            Vec2::new(0.055, hgt),
            Vec2::new(0.045, hgt),
            Vec2::new(0.05, hgt * 0.85),
            Vec2::new(0.0, hgt * 0.85),
        ],
        16,
        CLAY_WET,
        0.0,
    );
    // The slip bowl on the frame's rail.
    k.get(Part::Plaster).lathe(
        Vec3::new(hx - 0.06, 0.58, -hz + 0.06),
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.05, 0.0),
            Vec2::new(0.08, 0.06),
            Vec2::new(0.07, 0.06),
            Vec2::new(0.0, 0.04),
        ],
        12,
        CLAY_DRY * 0.9,
        0.0,
    );
}

/// A drying plank along X from its middle, `len` long, its top at `h`, on two stacked-brick
/// piers, with `n` unfired pots of several shapes along it.
pub fn drying_plank(k: &mut Kit, len: f32, h: f32, n: usize, seed: u64) {
    let mut rng = Rng::new(seed ^ 0xd2a1_0000);
    for x in [-len * 0.4, len * 0.4] {
        let mut y = 0.0;
        let mut j = 0;
        while y < h - 0.07 {
            let bh = 0.075f32.min(h - 0.03 - y);
            k.get(Part::Brick).cbox_rough(
                Vec3::new(x, y + bh * 0.5, 0.0),
                [Vec3::X, Vec3::Y, Vec3::Z],
                Vec3::new(0.11, bh * 0.5 - 0.004, 0.09),
                0.008,
                Vec3::new(0.62, 0.34, 0.24) * rng.range(0.8, 1.05),
                0,
                0.004,
                seed ^ (j + 1),
            );
            y += bh;
            j += 1;
        }
    }
    k.get(Part::Timber).cbox_rough(
        Vec3::new(0.0, h - 0.025, 0.0),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(len * 0.5, 0.025, 0.16),
        0.008,
        GREY_WOOD,
        0,
        0.004,
        seed,
    );
    for i in 0..n {
        let x = -len * 0.5 + (i as f32 + 0.5) * len / n as f32 + rng.range(-0.04, 0.04);
        let hgt = rng.range(0.14, 0.3);
        let r = rng.range(0.06, 0.1);
        let col = CLAY_DRY * rng.range(0.85, 1.05);
        let neck = rng.range(0.45, 0.8);
        k.get(Part::Plaster).lathe(
            Vec3::new(x, h, rng.range(-0.04, 0.04)),
            &[
                Vec2::new(0.0, 0.0),
                Vec2::new(r * 0.7, 0.0),
                Vec2::new(r, hgt * 0.45),
                Vec2::new(r * neck, hgt * 0.9),
                Vec2::new(r * neck + 0.01, hgt),
                Vec2::new(r * neck - 0.005, hgt),
                Vec2::new(0.0, hgt * 0.9),
            ],
            14,
            col,
            rng.range(0.0, 1.0),
        );
    }
}

/// A sawhorse along X from its middle, `len` long and `h` high (its top), legs splayed in
/// pairs at each end, with a few planks laid across it.
pub fn sawhorse(k: &mut Kit, len: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x5a40_0000);
    let tm = k.get(Part::Timber);
    let hl = len * 0.5 - 0.1;
    bar(
        tm,
        Vec3::new(-len * 0.5, h - 0.05, 0.0),
        Vec3::new(len * 0.5, h - 0.05, 0.0),
        0.1,
        0.1,
        GREY_WOOD,
        0.008,
        seed,
    );
    for x in [-hl, hl] {
        for s in [-1.0f32, 1.0] {
            bar(
                tm,
                Vec3::new(x + s * 0.06, h - 0.08, 0.0),
                Vec3::new(x + s * 0.12, 0.0, s * 0.28),
                0.06,
                0.05,
                GREY_WOOD * 0.9,
                0.006,
                seed ^ 1,
            );
        }
        bar(
            tm,
            Vec3::new(x + 0.09, 0.3, -0.18),
            Vec3::new(x + 0.09, 0.3, 0.18),
            0.04,
            0.03,
            GREY_WOOD * 0.85,
            0.004,
            seed ^ 2,
        );
    }
    // Planks across it, one sawn short, a little askew.
    for i in 0..3 {
        let l = rng.range(1.6, 2.3) * if i == 2 { 0.6 } else { 1.0 };
        let yaw = rng.range(-0.06, 0.06);
        let d = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
        tm.cbox_rough(
            Vec3::new(
                rng.range(-0.1, 0.1),
                h + 0.012 + i as f32 * 0.026,
                -0.12 + i as f32 * 0.11,
            ),
            [d, Vec3::Y, d.cross(Vec3::Y)],
            Vec3::new(l * 0.5, 0.012, 0.11),
            0.004,
            Vec3::new(0.74, 0.6, 0.42) * rng.range(0.88, 1.05),
            0,
            0.003,
            seed ^ (8 + i),
        );
    }
}

/// An upright warp-weighted loom along X from x = 0 to `w`, standing on y = 0 and leaning
/// back (toward −Z) against a wall: two uprights, the cloth beam across the top with woven
/// cloth wound on it and hanging down to the weaving edge, the heddle bar on its brackets,
/// the shed rod, the warp threads below in two sheds with clay loom weights hanging from
/// them.
pub fn loom(k: &mut Kit, w: f32, h: f32, col: Vec3, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x1003_0000);
    let lean = 0.16f32;
    let up = Vec3::new(0.0, lean.cos(), -lean.sin());
    let at = |x: f32, y: f32| Vec3::new(x, 0.0, 0.0) + up * y;
    for x in [0.04, w - 0.04] {
        bar(
            k.get(Part::Timber),
            at(x, 0.0),
            at(x, h),
            0.08,
            0.07,
            OAK,
            0.006,
            seed ^ 1,
        );
    }
    // The cloth beam, with the woven cloth rolled on it.
    let beam_y = h - 0.12;
    let beam = |x: f32| at(x, beam_y) + Vec3::Z * 0.06;
    rod(
        k.get(Part::Timber),
        beam(-0.05),
        beam(w + 0.05),
        0.045,
        OAK * 0.9,
    );
    k.get(Part::Plaster).lathe_axis(
        beam(0.12),
        Vec3::X,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.065, 0.0),
            Vec2::new(0.07, w - 0.24),
            Vec2::new(0.0, w - 0.24),
        ],
        12,
        col * 0.9,
        0.0,
    );
    // The woven cloth hanging from the beam to the weaving edge.
    let edge_y = h * 0.55;
    let (x0, x1) = (0.12, w - 0.12);
    let rows = 6;
    for r in 0..rows {
        let (y0, y1) = (
            beam_y - (beam_y - edge_y) * r as f32 / rows as f32,
            beam_y - (beam_y - edge_y) * (r + 1) as f32 / rows as f32,
        );
        let stripe = if r % 3 == 2 { 0.72 } else { 1.0 };
        let off = Vec3::Z * 0.08;
        let pts = [
            at(x0, y1) + off,
            at(x1, y1) + off,
            at(x1, y0) + off,
            at(x0, y0) + off,
        ];
        let n = up.cross(Vec3::X).normalize() * -1.0;
        k.get(Part::Plaster)
            .face(&pts, n, up, Vec3::X, col * stripe * rng.range(0.94, 1.02));
        let back = [pts[1], pts[0], pts[3], pts[2]];
        k.get(Part::Plaster)
            .face(&back, -n, up, Vec3::X, col * stripe * 0.8);
    }
    // The heddle bar on brackets and the shed rod lower down.
    let heddle = |x: f32| at(x, edge_y - 0.2) + Vec3::Z * 0.2;
    rod(
        k.get(Part::Timber),
        heddle(0.0),
        heddle(w),
        0.018,
        OAK * 1.2,
    );
    for x in [0.04, w - 0.04] {
        bar(
            k.get(Part::Timber),
            at(x, edge_y - 0.2),
            heddle(x),
            0.03,
            0.03,
            OAK,
            0.0,
            seed ^ 2,
        );
    }
    let shed = |x: f32| at(x, h * 0.28) + Vec3::Z * 0.05;
    rod(k.get(Part::Timber), shed(0.0), shed(w), 0.022, OAK * 1.1);
    // Warp threads in bunches down to the weights, the front shed pulled forward by the
    // heddle, the back shed behind the shed rod.
    let threads = ((x1 - x0) / 0.04) as usize;
    let weight_y = 0.32f32;
    let wool = col.lerp(Vec3::new(0.8, 0.76, 0.66), 0.5);
    for i in 0..threads {
        let x = x0 + (i as f32 + 0.5) * (x1 - x0) / threads as f32;
        let front = i % 2 == 0;
        let mid = if front {
            heddle(x) + Vec3::Z * 0.005
        } else {
            shed(x) - Vec3::Z * 0.03
        };
        let top = at(x, edge_y) + Vec3::Z * 0.08;
        let bunch = (i / 4) * 4;
        let bx = x0 + (bunch as f32 + 2.0) * (x1 - x0) / threads as f32;
        let bottom = at(bx, weight_y) + Vec3::Z * if front { 0.2 } else { 0.0 };
        let thread = 0.0035;
        bar(k.get(Part::Plaster), top, mid, thread, thread, wool, 0.0, 0);
        bar(
            k.get(Part::Plaster),
            mid,
            bottom,
            thread,
            thread,
            wool,
            0.0,
            0,
        );
    }
    // The loom weights: lumpy fired-clay rings, one to each bunch, front and back.
    let wm = k.get(Part::Brick);
    let mut i = 0;
    while i < threads {
        let bx = x0 + (i as f32 + 2.0) * (x1 - x0) / threads as f32;
        for front in [true, false] {
            let c = at(bx, weight_y - 0.06) + Vec3::Z * if front { 0.2 } else { 0.0 };
            wm.lathe_axis(
                c - Vec3::Z * 0.015,
                Vec3::Z,
                &[
                    Vec2::new(0.0, 0.0),
                    Vec2::new(0.05, 0.0),
                    Vec2::new(0.055, 0.015),
                    Vec2::new(0.05, 0.03),
                    Vec2::new(0.0, 0.03),
                ],
                9,
                Vec3::new(0.56, 0.38, 0.26) * rng.range(0.8, 1.1),
                rng.range(0.0, 1.0),
            );
        }
        i += 4;
    }
}

/// A domed bread oven standing on y = 0, its mouth toward +Z: a base of coursed stones
/// `half` across and `base_h` high, a clay dome `r` round on it, a brick arch round the mouth
/// with a sooty iron door leant beside it, and a flue pipe up from the dome's back.
pub fn bread_oven(k: &mut Kit, half: Vec2, base_h: f32, r: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0xb7ea_0000);
    coursed_box(k, half, base_h, [0.0, 0.0, 0.0, 0.0], seed);
    k.get(Part::Stone).cbox_rough(
        Vec3::new(0.0, base_h + 0.03, 0.0),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(half.x + 0.02, 0.03, half.y + 0.02),
        0.015,
        Vec3::new(0.58, 0.55, 0.5),
        0,
        0.006,
        seed ^ 1,
    );
    let floor = base_h + 0.06;
    // The dome: clay over brick, smoke-browned toward the mouth.
    let profile: Vec<Vec2> = (0..=10)
        .map(|i| {
            let a = FRAC_PI_2 * i as f32 / 10.0;
            Vec2::new(r * a.cos(), r * 0.82 * a.sin())
        })
        .collect();
    let mut p = vec![Vec2::new(0.0, 0.0)];
    p.extend(profile);
    k.get(Part::Plaster).lathe(
        Vec3::new(0.0, floor, 0.0),
        &p,
        24,
        Vec3::new(0.7, 0.55, 0.42),
        0.0,
    );
    // The mouth: a dark opening in the dome's front, under a ring of bricks on edge.
    let (mw, mh) = (0.26f32, 0.28f32);
    let front = r - 0.02;
    k.get(Part::Stone).cbox(
        Vec3::new(0.0, floor + mh * 0.5, front),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(mw, mh * 0.5, 0.06),
        0.0,
        Vec3::splat(0.03),
        0,
    );
    let bricks = 9;
    for i in 0..=bricks {
        let a = PI * i as f32 / bricks as f32;
        let (c, s) = (a.cos(), a.sin());
        let centre = Vec3::new(
            c * (mw + 0.05),
            floor + mh * 0.5 + s * (mh * 0.5 + 0.05),
            front + 0.04,
        );
        let out = Vec3::new(c, s, 0.0);
        k.get(Part::Brick).cbox_rough(
            centre,
            [out, out.cross(Vec3::Z) * -1.0, Vec3::Z],
            Vec3::new(0.06, 0.035, 0.06),
            0.008,
            Vec3::new(0.55, 0.28, 0.18) * rng.range(0.6, 0.95),
            0,
            0.004,
            seed ^ (20 + i as u64),
        );
    }
    // The mouth's iron door, leant against the base beside it.
    k.get(Part::Iron).cbox(
        Vec3::new(mw + 0.35, base_h - 0.15, half.y + 0.06),
        [
            Vec3::X,
            Vec3::new(0.0, 0.97, -0.24),
            Vec3::new(0.0, 0.24, 0.97),
        ],
        Vec3::new(0.22, 0.17, 0.01),
        0.004,
        IRON,
        0,
    );
    // A flue from the dome's back.
    let flue = Vec3::new(0.0, floor + r * 0.6, -r * 0.55);
    k.get(Part::Brick).cbox_rough(
        flue + Vec3::Y * 0.4,
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(0.12, 0.45, 0.12),
        0.01,
        Vec3::new(0.5, 0.27, 0.18),
        0,
        0.006,
        seed ^ 3,
    );
}

/// A baker's peel standing on its blade's tip, leant back against a wall (z = 0, seen from
/// +Z), `len` long.
pub fn peel(k: &mut Kit, len: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x9ee1_0000);
    let lean = 0.15f32;
    let up = Vec3::new(0.0, lean.cos(), -lean.sin());
    let base = Vec3::new(0.0, 0.0, len * lean.sin() + 0.02);
    let tm = k.get(Part::Timber);
    tm.cbox_rough(
        base + up * 0.17,
        [Vec3::X, up, Vec3::X.cross(up)],
        Vec3::new(0.15, 0.17, 0.008),
        0.006,
        Vec3::new(0.72, 0.6, 0.44) * rng.range(0.9, 1.05),
        0,
        0.002,
        seed,
    );
    rod(tm, base + up * 0.34, base + up * len, 0.017, OAK * 1.3);
}

/// A round loaf lying on y = 0, `len` long along X, scored across the top.
pub fn loaf(k: &mut Kit, len: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x10af_0000);
    let w = len * rng.range(0.55, 0.7);
    let hgt = w * 0.62;
    let p: Vec<Vec2> = (0..=10)
        .map(|i| {
            let s = i as f32 / 10.0;
            let a = (s * PI).sin().max(0.0);
            Vec2::new(w * 0.5 * a.powf(0.6), len * s)
        })
        .collect();
    let crust = CRUST * rng.range(0.8, 1.1);
    k.get(Part::Plaster).lathe_axis(
        Vec3::new(-len * 0.5, hgt * 0.45, 0.0),
        Vec3::X,
        &p,
        12,
        crust,
        0.0,
    );
    // Flatten the underside: a floury base.
    k.get(Part::Plaster).cbox(
        Vec3::new(0.0, 0.01, 0.0),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(len * 0.38, 0.01, w * 0.3),
        0.0,
        Vec3::new(0.86, 0.8, 0.66),
        0,
    );
    for i in 0..3 {
        let x = (i as f32 - 1.0) * len * 0.22;
        k.get(Part::Plaster).cbox(
            Vec3::new(x, hgt * 0.9, 0.0),
            [
                Vec3::new(0.94, 0.0, 0.34),
                Vec3::Y,
                Vec3::new(-0.34, 0.0, 0.94),
            ],
            Vec3::new(0.008, 0.006, w * 0.32),
            0.0,
            Vec3::new(0.86, 0.76, 0.56),
            0,
        );
    }
}

/// A stone mortar on y = 0 with its pestle in it.
pub fn mortar(k: &mut Kit, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x3027_0000);
    k.get(Part::Stone).lathe(
        Vec3::ZERO,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.07, 0.0),
            Vec2::new(0.085, 0.07),
            Vec2::new(0.08, 0.1),
            Vec2::new(0.06, 0.1),
            Vec2::new(0.04, 0.05),
            Vec2::new(0.0, 0.045),
        ],
        14,
        Vec3::new(0.64, 0.62, 0.58) * rng.range(0.9, 1.05),
        0.0,
    );
    let a = rng.range(0.0, TAU);
    let tip = Vec3::new(0.0, 0.05, 0.0);
    let top = tip + Vec3::new(a.cos() * 0.08, 0.15, a.sin() * 0.08);
    k.get(Part::Timber).lathe_axis(
        tip,
        (top - tip).normalize(),
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.022, 0.01),
            Vec2::new(0.018, 0.05),
            Vec2::new(0.012, 0.15),
            Vec2::new(0.014, 0.17),
            Vec2::new(0.0, 0.175),
        ],
        8,
        OAK * 1.3,
        0.0,
    );
}

/// Fresh and old straw for hay.
const HAY_FRESH: Vec3 = Vec3::new(0.74, 0.62, 0.34);
const HAY_OLD: Vec3 = Vec3::new(0.5, 0.43, 0.29);
/// Hay and reed are drawn on the thatch part (its straw texture, golden); its tint is about
/// this much brighter than the straw's own colour.
const ON_THATCH: Vec3 = Vec3::new(1.0, 0.97, 0.88);

/// A stalk's colour on the thatch part: fresh to old, old less often.
fn hay(rng: &mut Rng) -> Vec3 {
    let c = HAY_FRESH.lerp(HAY_OLD, rng.range(0.0, 1.0f32).powi(2));
    c * ON_THATCH / HAY_FRESH.max_element() * 0.95
}

/// A haycock on y = 0, `r` round and `h` high: a lumpy dome of hay, its skin bristling with
/// loose stalks lying every way, a few pulled out round its foot.
pub fn haycock(k: &mut Kit, r: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x4a7c_0000);
    let n = 12;
    let prof: Vec<Vec2> = (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let a = t * FRAC_PI_2;
            Vec2::new(
                r * a.cos() * (1.0 + 0.05 * (t * 9.0).sin()),
                h * a.sin().powf(0.8),
            )
        })
        .collect();
    let m = k.get(Part::Thatch);
    m.lathe(Vec3::new(0.0, -0.02, 0.0), &prof, 18, ON_THATCH * 0.82, 0.0);
    // Its skin: stalks over the dome, lying mostly down its slope.
    let count = (r * r * 900.0) as usize;
    for _ in 0..count {
        let a = rng.range(0.0, TAU);
        let t = rng.range(0.0, 1.0f32).powf(0.7);
        let el = t * FRAC_PI_2;
        let rr = r * el.cos();
        let y = h * el.sin().powf(0.8);
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let normal = (out * (h / r) * el.cos() + Vec3::Y * el.sin()).normalize_or(Vec3::Y);
        let down = (Vec3::Y - normal * normal.y).normalize_or(out);
        let side = normal.cross(down).normalize_or(Vec3::X);
        let turn = rng.range(-1.2, 1.2);
        let dir = (down * turn.cos() + side * turn.sin()).normalize_or(down);
        let l = rng.range(0.12, 0.32);
        let lift = rng.range(0.0, 0.025);
        let col = hay(&mut rng) * rng.range(0.82, 1.12);
        let c = out * rr + Vec3::Y * y + normal * (0.01 + lift);
        let ax2 = normal.cross(dir).normalize_or(Vec3::X);
        m.cbox(
            c,
            [dir, ax2, dir.cross(ax2)],
            Vec3::new(l * 0.5, 0.0026, 0.0014),
            0.0,
            col,
            0,
        );
    }
    // Wisps pulled out round its foot.
    for _ in 0..(r * 60.0) as usize {
        let a = rng.range(0.0, TAU);
        let d = r * rng.range(0.95, 1.35);
        let yaw = rng.range(0.0, PI);
        let dir = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
        let l = rng.range(0.1, 0.28);
        m.cbox(
            Vec3::new(a.cos() * d, 0.004, a.sin() * d),
            [dir, Vec3::Y, dir.cross(Vec3::Y)],
            Vec3::new(l * 0.5, 0.0014, 0.0026),
            0.0,
            hay(&mut rng) * rng.range(0.85, 1.1),
            0,
        );
    }
}

/// A hay rack along X from its middle, against a wall (its face the plane z = 0, the rack
/// toward +Z): a rail on the wall at `top`, a lower rail 0.4 m out and 0.6 m down, slats
/// between, and hay stuffed in it with wisps hanging through.
pub fn hay_rack(k: &mut Kit, len: f32, top: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x4a7d_0000);
    let hl = len * 0.5;
    let wall = Vec3::new(0.0, top, 0.06);
    let low = Vec3::new(0.0, top - 0.6, 0.42);
    let tm = k.get(Part::Timber);
    for c in [wall, low] {
        bar(
            tm,
            c - Vec3::X * hl,
            c + Vec3::X * hl,
            0.07,
            0.07,
            OAK,
            0.002,
            seed,
        );
    }
    // Brackets at the ends.
    for x in [-hl + 0.04, hl - 0.04] {
        bar(
            tm,
            Vec3::new(x, top - 0.62, 0.03),
            Vec3::new(x, top - 0.62, 0.45),
            0.06,
            0.06,
            OAK * 0.9,
            0.002,
            seed ^ 3,
        );
    }
    let n = (len / 0.12).round().max(3.0) as usize;
    for i in 0..=n {
        let x = -hl + len * i as f32 / n as f32;
        rod(
            tm,
            Vec3::new(x, low.y, low.z),
            Vec3::new(x, wall.y, wall.z + 0.03),
            0.014,
            OAK * 1.2 * rng.range(0.9, 1.05),
        );
    }
    // The hay in it: stalks heaped in the rack's trough, some hanging out through the slats.
    let m = k.get(Part::Thatch);
    for i in 0..(len * 260.0) as usize {
        let x = rng.range(-hl + 0.05, hl - 0.05);
        let u = rng.range(0.1, 0.95f32);
        let p = Vec3::new(
            x,
            low.y + (wall.y - low.y) * u,
            low.z + (wall.z - low.z) * u,
        );
        let back = rng.range(0.0, 0.25) * (1.0 - u);
        let hang = i % 5 == 0;
        let yaw = rng.range(0.0, PI);
        let dir = if hang {
            Vec3::new(rng.range(-0.3, 0.3), -1.0, rng.range(0.1, 0.5)).normalize()
        } else {
            Vec3::new(yaw.cos(), rng.range(-0.4, 0.4), -yaw.sin()).normalize()
        };
        let side = dir.cross(Vec3::Y).normalize_or(Vec3::Z);
        let l = rng.range(0.12, 0.3);
        m.cbox(
            p + Vec3::new(0.0, 0.03, -back) + dir * (l * 0.5),
            [dir, side, dir.cross(side)],
            Vec3::new(l * 0.5, 0.0026, 0.0014),
            0.0,
            hay(&mut rng) * rng.range(0.82, 1.1),
            0,
        );
    }
}

/// A hay fork leaning back against a wall (the plane z = 0 behind it, toward -Z), `len` long:
/// an ash haft and three iron tines.
pub fn pitchfork(k: &mut Kit, len: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0xf0e4_0000);
    let lean = 0.2f32;
    let up = Vec3::new(0.0, lean.cos(), -lean.sin());
    let base = Vec3::new(0.0, 0.0, len * lean.sin() + 0.04);
    let side = Vec3::X;
    // Tines down at the foot, the haft rising to the wall.
    let head = base + up * 0.34;
    rod(
        k.get(Part::Timber),
        head,
        base + up * len,
        0.016,
        OAK * 1.35 * rng.range(0.9, 1.05),
    );
    let im = k.get(Part::Iron);
    im.cbox(
        head,
        [side, up, side.cross(up)],
        Vec3::new(0.1, 0.012, 0.01),
        0.003,
        IRON,
        0,
    );
    for i in -1..=1 {
        let x = i as f32 * 0.085;
        let a = head + side * x;
        let b = base + side * (x * 1.1) + up * 0.01 + Vec3::Z * 0.03;
        rod(im, a, b, 0.006, IRON);
    }
}

/// Fresh-sawn oak, pale before the weather greys it (over the grey stain).
const SAWN: Vec3 = Vec3::new(0.86, 0.72, 0.55);

/// A builder's stack of sawn timber from its middle on y = 0, the planks along Z: two bearers
/// across under it (along X, at z = ±0.7), then `layers` layers of four planks 0.36 wide and
/// 0.12 thick, `len` long, every other layer shifted 0.1 m, their sawn ends darker.
pub fn timber_stack(k: &mut Kit, len: f32, layers: usize, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x7b5a_0000);
    let tm = k.get(Part::Timber);
    for z in [-0.7f32, 0.7] {
        bar(
            tm,
            Vec3::new(-0.9, 0.05, z),
            Vec3::new(0.9, 0.05, z),
            0.1,
            0.12,
            OAK * 0.8,
            0.004,
            seed ^ 1,
        );
    }
    for layer in 0..layers {
        let y = 0.1 + layer as f32 * 0.13 + 0.06;
        for i in 0..4 {
            let x = -0.66 + i as f32 * 0.44 + if layer % 2 == 1 { 0.1 } else { 0.0 };
            let col = SAWN * rng.range(0.82, 1.05);
            let skew = rng.range(-0.04, 0.04);
            let hl = len * 0.5 + rng.range(-0.06, 0.04);
            tm.cbox_rough(
                Vec3::new(x, y, skew),
                [Vec3::Z, Vec3::Y, Vec3::X],
                Vec3::new(hl, 0.058, 0.175),
                0.006,
                col,
                0,
                0.002,
                seed ^ (layer as u64 * 8 + i as u64 + 2),
            );
            // The sawn ends, darker end grain.
            for s in [-1.0f32, 1.0] {
                tm.cbox(
                    Vec3::new(x, y, skew + s * (hl + 0.001)),
                    [Vec3::X, Vec3::Y, Vec3::Z],
                    Vec3::new(0.168, 0.052, 0.002),
                    0.0,
                    col * 0.72,
                    0,
                );
            }
        }
    }
}

/// A bundle of thatching reed lying along X from its middle on y = 0, `len` long and `r`
/// round: the butts cut square at -X, the heads tapering to +X, two withy ties, stalks
/// standing out of its skin and loose at the butt.
pub fn thatch_bundle(k: &mut Kit, len: f32, r: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x7ac4_0000);
    let m = k.get(Part::Thatch);
    let hl = len * 0.5;
    let base = Vec3::new(-hl, r * 0.92, 0.0);
    let prof = [
        Vec2::new(0.0, 0.0),
        Vec2::new(r * 0.96, 0.0),
        Vec2::new(r, 0.04),
        Vec2::new(r * 0.95, len * 0.45),
        Vec2::new(r * 0.82, len * 0.7),
        Vec2::new(r * 0.5, len * 0.92),
        Vec2::new(0.0, len),
    ];
    m.lathe_axis(
        base,
        Vec3::X,
        &prof,
        12,
        ON_THATCH * 0.85,
        rng.range(0.0, 1.0),
    );
    // The butts: the cut ends, a darker disc of stalk ends.
    m.lathe_axis(
        base - Vec3::X * 0.004,
        Vec3::X,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(r * 0.94, 0.0),
            Vec2::new(r * 0.94, 0.003),
        ],
        12,
        ON_THATCH * 0.5,
        0.0,
    );
    // Stalks along its skin, lying with the bundle.
    for _ in 0..(len * r * 420.0) as usize {
        let a = rng.range(0.0, TAU);
        let t = rng.range(0.0, 0.85f32);
        let rr = r * if t < 0.45 {
            0.97
        } else {
            0.97 - (t - 0.45) * 0.6
        };
        let n = Vec3::new(0.0, a.cos(), a.sin());
        let dir = (Vec3::X + n * rng.range(-0.05, 0.12)).normalize();
        let l = rng.range(0.25, 0.5);
        let c = base + Vec3::X * (t * len + l * 0.5) + n * (rr + 0.004);
        let side = n.cross(dir).normalize_or(Vec3::Z);
        m.cbox(
            c,
            [dir, side, dir.cross(side)],
            Vec3::new(l * 0.5, 0.0028, 0.0016),
            0.0,
            ON_THATCH * rng.range(0.7, 1.0),
            0,
        );
    }
    // Two withy ties.
    for f in [0.3f32, 0.62] {
        let x = len * f;
        let rr = r * if f < 0.45 {
            1.0
        } else {
            1.0 - (f - 0.45) * 0.6
        } + 0.008;
        m.lathe_axis(
            base + Vec3::X * (x - 0.02),
            Vec3::X,
            &[
                Vec2::new(rr - 0.01, 0.0),
                Vec2::new(rr, 0.005),
                Vec2::new(rr, 0.035),
                Vec2::new(rr - 0.01, 0.04),
            ],
            12,
            OAK * 0.9,
            0.0,
        );
    }
}

/// A small staved keg on y = 0 (nails, pitch), `r` round at its belly and `h` high: bellied
/// staves, three iron hoops and a lid of boards.
pub fn keg(k: &mut Kit, r: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x6e60_0000);
    let n = 10;
    let prof: Vec<Vec2> = (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let belly = 1.0 - 0.14 * (2.0 * t - 1.0).powi(2);
            Vec2::new(r * belly, h * t)
        })
        .collect();
    let mut closed = vec![Vec2::new(0.0, 0.0)];
    closed.extend(prof.iter().copied());
    closed.push(Vec2::new(r * 0.84, h - 0.015));
    closed.push(Vec2::new(0.0, h - 0.015));
    k.get(Part::Timber).lathe(
        Vec3::ZERO,
        &closed,
        16,
        OAK * rng.range(1.0, 1.2),
        rng.range(0.0, 1.0),
    );
    let im = k.get(Part::Iron);
    for t in [0.1f32, 0.5, 0.9] {
        let belly = 1.0 - 0.14 * (2.0 * t - 1.0).powi(2);
        let rr = r * belly + 0.004;
        im.lathe(
            Vec3::new(0.0, h * t - 0.018, 0.0),
            &[
                Vec2::new(rr - 0.004, 0.0),
                Vec2::new(rr, 0.002),
                Vec2::new(rr, 0.034),
                Vec2::new(rr - 0.004, 0.036),
            ],
            16,
            IRON,
            0.0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trade_pieces_stay_in_their_boxes() {
        let mut k = Kit::new();
        wash_copper(&mut k, 0.55, 0.65, 0.42, 1);
        washing_line(&mut k, 3.0, 1.8, 2);
        chopping_block(&mut k, 3);
        potters_wheel(&mut k, 4);
        drying_plank(&mut k, 1.4, 0.55, 4, 5);
        sawhorse(&mut k, 1.2, 0.7, 6);
        loom(&mut k, 1.1, 1.9, CLOTHS[2], 7);
        bread_oven(&mut k, Vec2::new(0.9, 0.75), 0.75, 0.72, 8);
        peel(&mut k, 1.8, 9);
        loaf(&mut k, 0.28, 10);
        mortar(&mut k, 11);
        for (_, mesh) in k.finish() {
            for v in &mesh.vertices {
                let p = Vec3::from(v.position);
                assert!(p.is_finite(), "{p:?}");
                assert!(p.y > -0.2 && p.y < 2.6, "{p:?}");
                assert!(p.x > -1.2 && p.x < 3.4 && p.z.abs() < 1.1, "{p:?}");
            }
        }
    }
    #[test]
    fn stable_pieces_stay_in_their_boxes() {
        let mut k = Kit::new();
        haycock(&mut k, 1.25, 1.25, 12);
        hay_rack(&mut k, 1.4, 1.9, 13);
        pitchfork(&mut k, 1.7, 14);
        for (_, mesh) in k.finish() {
            for v in &mesh.vertices {
                let p = Vec3::from(v.position);
                assert!(p.is_finite(), "{p:?}");
                assert!(p.y > -0.1 && p.y < 2.1, "{p:?}");
                assert!(p.x.abs() < 1.8 && p.z.abs() < 1.8, "{p:?}");
            }
        }
    }
    #[test]
    fn building_site_pieces_stay_in_their_boxes() {
        let mut k = Kit::new();
        timber_stack(&mut k, 2.2, 4, 15);
        thatch_bundle(&mut k, 1.3, 0.2, 16);
        keg(&mut k, 0.2, 0.5, 17);
        for (_, mesh) in k.finish() {
            for v in &mesh.vertices {
                let p = Vec3::from(v.position);
                assert!(p.is_finite(), "{p:?}");
                assert!(p.y > -0.05 && p.y < 0.8, "{p:?}");
                assert!(p.x.abs() < 1.2 && p.z.abs() < 1.3, "{p:?}");
            }
        }
    }
}
