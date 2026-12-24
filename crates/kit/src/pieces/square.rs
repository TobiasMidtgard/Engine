//! What stands on a square and in a yard: market stalls with their goods, barrels and crates,
//! lamp posts, a fountain, an altar, signposts, a watch fire and a vegetable plot.
//!
//! Each piece's origin is the middle of its foot on the ground and its front is +z.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::{cylinder, torus, uv_sphere};

use super::aloft::GREYED;
use super::home::{
    HANDLED, bowl, candle, cask_of, cushion, fire_sheet, grain, grain_of, jug, lathe, loaf,
    plank_top, round_fruit,
};
use super::landmarks::{cloth, outside, strokes};
use super::props::sack;
use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;
use crate::pattern::Art;

/// The words a signpost can carry (`seed` picks which).
pub const WAYS: [&str; 8] = [
    "MARKET", "CHAPEL", "HARBOUR", "CASTLE", "THE INN", "MILL", "TOWER", "OLD TOWN",
];

// ------------------------------------------------------------------------------ the goods

/// A leaf from `at` out along `dir` (level), `len` long and `wide`, rising `up` at its tip
/// and cupped; paler down its middle rib.
fn leaf(b: &mut Builder, at: Vec3, dir: f32, len: f32, wide: f32, up: f32, tint: Vec3) {
    let out = Vec3::new(dir.cos(), 0.0, dir.sin());
    let side = Vec3::new(-out.z, 0.0, out.x);
    let shape = |u: f32, v: f32| {
        let s = u * 2.0 - 1.0;
        // Widest past the middle, round at the tip.
        let w = wide * 0.5 * ((v * 0.86 + 0.12) * PI).sin().max(0.05).sqrt();
        let curl = wide * 0.22 * s * s;
        out * (len * v * (1.0 - 0.18 * v * v))
            + side * (s * w)
            + Vec3::Y * (up * (1.0 - (1.0 - v) * (1.0 - v)) + curl)
    };
    let shade = |u: f32, _: f32| tint * (1.25 - 0.45 * (u * 2.0 - 1.0).abs());
    b.plain();
    b.add(
        Mat::Leaves,
        &cloth(4, 4, &shape, &shade),
        at,
        Quat::IDENTITY,
    );
}

/// A cabbage `r` round sitting at `at`: a tight pale heart in open outer leaves.
fn cabbage(b: &mut Builder, at: Vec3, r: f32, tint: Vec3) {
    b.tinted(tint * 1.7);
    b.add(
        Mat::Leaves,
        &uv_sphere(r * 0.72, 8),
        at + Vec3::Y * (r * 0.68),
        Quat::IDENTITY,
    );
    let turn = b.rng.range(0.0, TAU);
    for i in 0..9 {
        let a = turn + i as f32 * 2.4;
        let inner = i < 4;
        let (len, up) = if inner {
            (r * 0.85, r * 1.45)
        } else {
            (r * 1.35, r * 0.75)
        };
        let t = tint * b.rng.range(0.85, 1.15) * if inner { 1.35 } else { 0.95 };
        let foot = at + Vec3::new(a.cos(), 0.1, a.sin()) * (r * 0.25);
        leaf(b, foot, a, len, r * 1.25, up, t);
    }
}

/// A bunch of carrots lying at `at`, their tops toward `turn`.
fn carrots(b: &mut Builder, at: Vec3, turn: f32) {
    b.at(at, Quat::from_rotation_y(turn), |b| {
        for i in 0..6 {
            let z = (i as f32 - 2.5) * 0.026;
            let len = b.rng.range(0.13, 0.19);
            let t = b.rng.range(0.85, 1.15);
            b.tinted(Vec3::new(0.78, 0.24, 0.035) * t);
            let root = lathe(
                &[
                    [0.0, 0.0],
                    [0.013, 0.003],
                    [0.0155, 0.012],
                    [0.011, len * 0.5],
                    [0.004, len * 0.88],
                    [0.0, len],
                ],
                7,
            );
            let lie = Quat::from_rotation_y(b.rng.s() * 0.16) * Quat::from_rotation_z(FRAC_PI_2);
            b.add(
                Mat::Linen,
                &root,
                Vec3::new(0.0, 0.015 + 0.012 * (i % 2) as f32, z),
                lie,
            );
        }
        b.plain();
        b.add(
            Mat::Rope,
            &torus(0.02, 0.005, 8),
            Vec3::new(0.035, 0.022, 0.0),
            Quat::from_rotation_z(FRAC_PI_2),
        );
        for _ in 0..9 {
            let to = Vec3::new(
                b.rng.range(0.13, 0.22),
                b.rng.range(0.0, 0.05),
                b.rng.s() * 0.08,
            );
            let t = b.rng.range(0.8, 1.4);
            b.tinted(Vec3::new(1.0, 1.15, 0.7) * t);
            b.rod(
                Mat::Leaves,
                Vec3::new(0.0, 0.02, b.rng.s() * 0.03),
                to,
                0.0035,
                3,
            );
        }
    });
    b.plain();
}

/// A fish `len` long lying at `at`, its head toward `turn`.
fn fish(b: &mut Builder, at: Vec3, len: f32, turn: f32) {
    let t = b.rng.range(0.85, 1.2);
    let k = b.rng.range(0.0, 9.0);
    b.at(at, Quat::from_rotation_y(turn), |b| {
        // Body: silver below, dark along the back, drawn from snout to tail.
        let round = |u: f32, v: f32| {
            let a = u * TAU;
            let w = (v * PI).sin().max(0.0).powf(0.7) * (1.0 - 0.35 * v) + 0.12 * v;
            Vec3::new(
                len * (0.5 - 0.86 * v),
                0.024 + a.cos() * w * len * 0.075,
                a.sin() * w * len * 0.13 + 0.004 * (v * 6.0 + k).sin(),
            )
        };
        let skin = |u: f32, v: f32| {
            let back = ((u * TAU).sin() * 0.5 + 0.5).powi(2);
            let scale = 1.0 - 0.12 * ((v * 60.0).sin() * (u * 40.0).sin()).abs();
            (Vec3::new(0.62, 0.66, 0.68)).lerp(Vec3::new(0.1, 0.13, 0.13), back) * scale * t
        };
        b.plain();
        b.add(
            Mat::Ceramic,
            &outside(cloth(10, 9, &round, &skin)),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
        b.tinted(Vec3::new(0.24, 0.27, 0.27) * t);
        for s in [-1.0f32, 1.0] {
            b.prism(
                Mat::Ceramic,
                &[
                    Vec2::new(0.0, 0.0),
                    Vec2::new(-len * 0.17, s * len * 0.05 + len * 0.055),
                    Vec2::new(-len * 0.12, s * len * 0.055 - len * 0.055),
                ],
                0.003,
                Vec3::new(-len * 0.35, 0.022, 0.0),
                Quat::from_rotation_x(-FRAC_PI_2),
            );
        }
        b.tinted(Vec3::splat(0.03));
        b.ball(
            Mat::Ceramic,
            len * 0.012,
            Vec3::new(len * 0.42, 0.03, len * 0.028),
            5,
        );
    });
    b.plain();
}

/// A round of cheese at `at`, one with a wedge cut from it.
fn cheese(b: &mut Builder, at: Vec3, r: f32, cut: bool) {
    let rind = [
        Vec3::new(0.5, 0.33, 0.13),
        Vec3::new(0.33, 0.1, 0.06),
        Vec3::new(0.6, 0.5, 0.34),
    ][b.rng.pick(3)];
    let h = r * 0.62;
    let (from, to) = if cut {
        (0.5f32, TAU - 0.35)
    } else {
        (0.0, TAU)
    };
    let n = if r > 0.06 { 22 } else { 12 };
    let mut poly = Vec::new();
    for i in 0..=n {
        let a = from + (to - from) * i as f32 / n as f32;
        poly.push((a.cos() * r, a.sin() * r));
    }
    // Slices from the middle, so that a cut round shows its paste.
    for i in 0..n {
        let (p, q) = (poly[i], poly[i + 1]);
        b.tinted(rind);
        b.prism(
            Mat::Linen,
            &[Vec2::ZERO, Vec2::new(p.0, p.1), Vec2::new(q.0, q.1)],
            h,
            at + Vec3::Y * (h * 0.5),
            Quat::from_rotation_x(-FRAC_PI_2),
        );
    }
    if cut {
        b.tinted(Vec3::new(0.93, 0.76, 0.36));
        for a in [from, to] {
            let out = Vec3::new(a.cos(), 0.0, -a.sin());
            b.cube_r(
                Mat::Linen,
                Vec3::new(r * 0.97, h * 0.96, 0.004),
                at + out * (r * 0.49) + Vec3::Y * (h * 0.5),
                Quat::from_rotation_y(a),
            );
        }
    }
    b.plain();
}

/// What a stall sells.
#[derive(Clone, Copy, PartialEq)]
enum Trade {
    Greens,
    Baker,
    Dairy,
    Fish,
    Potter,
}

impl Trade {
    /// The trade a piece's seed picks: the next seed sells something else, and so does the
    /// same seed in its next layout.
    fn of(seed: u32) -> Self {
        [
            Self::Greens,
            Self::Baker,
            Self::Dairy,
            Self::Fish,
            Self::Potter,
        ][(seed as usize % 25 + seed as usize / 25) % 5]
    }
}

/// A shallow tray of boards at `at`, tipped toward the buyer, with `fill` in its frame (its
/// floor's middle, x along the counter).
fn tray(b: &mut Builder, at: Vec3, w: f32, d: f32, fill: impl FnOnce(&mut Builder)) {
    b.at(at, Quat::from_rotation_x(0.2), |b| {
        for i in 0..4 {
            grain(b, 0.75, 1.05);
            b.cube(
                Mat::Planks,
                Vec3::new(w, 0.012, d / 4.0 - 0.006),
                Vec3::new(0.0, 0.006, -d * 0.5 + d / 4.0 * (i as f32 + 0.5)),
            );
        }
        for s in [-1.0f32, 1.0] {
            grain(b, 0.75, 1.05);
            b.cube(
                Mat::Planks,
                Vec3::new(w + 0.03, 0.085, 0.015),
                Vec3::new(0.0, 0.042, s * d * 0.5),
            );
            grain(b, 0.75, 1.05);
            b.cube(
                Mat::Planks,
                Vec3::new(0.015, 0.085, d),
                Vec3::new(s * w * 0.5, 0.042, 0.0),
            );
        }
        b.plain();
        fill(b);
    });
    b.plain();
}

/// The goods of one tray, `w` by `d`.
fn goods(b: &mut Builder, trade: Trade, kind: usize, w: f32, d: f32) {
    let rows = |b: &mut Builder, step: f32, r: f32, each: &mut dyn FnMut(&mut Builder, Vec3)| {
        // A layer in rows, and a few on top.
        let (nx, nz) = (((w - 0.03) / step) as usize, ((d - 0.03) / step) as usize);
        for i in 0..nx {
            for j in 0..nz {
                let at = Vec3::new(
                    (i as f32 - (nx - 1) as f32 * 0.5) * step + b.rng.s() * 0.004,
                    0.013,
                    (j as f32 - (nz - 1) as f32 * 0.5) * step + b.rng.s() * 0.004,
                );
                each(b, at);
                if i + 1 < nx && j + 1 < nz && b.rng.f() < 0.55 {
                    each(b, at + Vec3::new(step * 0.5, r * 1.35, step * 0.5));
                }
            }
        }
    };
    match (trade, kind % 4) {
        (Trade::Greens, 0) => rows(b, 0.083, 0.04, &mut |b, at| {
            round_fruit(b, at, 0.04, Vec3::new(0.5, 0.055, 0.03), true)
        }),
        (Trade::Greens, 1) => rows(b, 0.17, 0.0, &mut |b, at| {
            if at.y < 0.02 {
                cabbage(b, at, 0.075, Vec3::new(0.95, 1.25, 0.75))
            }
        }),
        (Trade::Greens, 2) => {
            for i in 0..4 {
                let at = Vec3::new(
                    -0.04,
                    0.013 + 0.03 * (i / 3) as f32,
                    (i % 3) as f32 * 0.13 - 0.12,
                );
                carrots(b, at, b.rng.s() * 0.2);
            }
        }
        (Trade::Greens, _) => rows(b, 0.074, 0.035, &mut |b, at| {
            round_fruit(b, at, 0.035, Vec3::new(0.62, 0.37, 0.14), false)
        }),
        (Trade::Baker, k) => {
            b.tinted(Vec3::splat(0.92));
            // A cloth over the floor of the tray, up its front board and down before it.
            let lined = |u: f32, v: f32| {
                let floor = d - 0.026;
                let (rise, fall) = (
                    ((v - 0.7) / 0.1).clamp(0.0, 1.0),
                    ((v - 0.9) / 0.1).max(0.0),
                );
                let hem = 0.05 + 0.012 * (u * 11.0 + d * 40.0).sin();
                let over = ((v - 0.8) / 0.1).clamp(0.0, 1.0);
                Vec3::new(
                    (u - 0.5) * (w - 0.024),
                    0.017 + 0.074 * rise - hem * fall + 0.003 * (v * 14.0 + u * 5.0).sin(),
                    -floor * 0.5 + floor * (v / 0.7).min(1.0) + 0.026 * over,
                )
            };
            b.add(
                Mat::Linen,
                &cloth(8, 10, &lined, &|_, _| Vec3::ONE),
                Vec3::ZERO,
                Quat::IDENTITY,
            );
            if k % 2 == 0 {
                for i in 0..4 {
                    let at = Vec3::new(-0.16 + 0.105 * i as f32, 0.025, 0.0);
                    loaf(b, at, true, FRAC_PI_2 + b.rng.s() * 0.08);
                }
                loaf(b, Vec3::new(-0.02, 0.105, 0.0), true, 1.2);
            } else {
                for (x, z) in [(-0.11, -0.09), (0.11, -0.08), (-0.1, 0.11), (0.12, 0.1)] {
                    loaf(b, Vec3::new(x, 0.025, z), false, b.rng.range(0.0, 3.0));
                }
            }
        }
        (Trade::Dairy, _) => {
            cheese(b, Vec3::new(-0.13, 0.013, -0.05), 0.11, true);
            cheese(b, Vec3::new(0.12, 0.013, -0.07), 0.1, false);
            cheese(b, Vec3::new(0.115, 0.075, -0.06), 0.085, false);
            for i in 0..4 {
                let at = Vec3::new(-0.15 + 0.09 * i as f32, 0.013, 0.125);
                cheese(b, at, 0.04, false);
            }
        }
        (Trade::Fish, _) => {
            // Wet rushes under them.
            for _ in 0..34 {
                let at = Vec3::new(b.rng.s() * w * 0.4, 0.018, b.rng.s() * d * 0.42);
                let t = b.rng.range(0.7, 1.3);
                b.tinted(Vec3::splat(t));
                let run = Vec3::new(b.rng.s() * 0.13, 0.004, b.rng.s() * 0.05);
                b.rod(Mat::Sedge, at - run, at + run, 0.003, 3);
            }
            for i in 0..5 {
                let at = Vec3::new(-0.17 + 0.085 * i as f32, 0.02, 0.0);
                let len = b.rng.range(0.28, 0.35);
                fish(b, at, len, FRAC_PI_2 + b.rng.s() * 0.1);
            }
        }
        (Trade::Potter, k) => {
            let glaze = [
                Vec3::new(0.32, 0.4, 0.28),
                Vec3::new(0.5, 0.26, 0.11),
                Vec3::new(0.22, 0.3, 0.42),
                Vec3::new(0.75, 0.68, 0.52),
            ];
            if k % 2 == 0 {
                for i in 0..3 {
                    let at = Vec3::new(-0.15 + 0.15 * i as f32, 0.013, b.rng.s() * 0.05);
                    let turn = b.rng.range(0.0, TAU);
                    jug(b, at, b.rng.range(0.17, 0.25), turn, glaze[(k + i) % 4]);
                }
            } else {
                for (x, n) in [(-0.13f32, 4), (0.12, 3)] {
                    for i in 0..n {
                        let at = Vec3::new(x, 0.013 + 0.028 * i as f32, 0.0);
                        bowl(b, at, 0.1, Mat::Ceramic, glaze[(k + i) % 4]);
                    }
                }
            }
        }
    }
}

// ------------------------------------------------------------------------------ the stall

/// A market stall: a counter of planks under a striped awning with a scalloped edge, trays
/// of goods tipped toward the buyers, a balance to weigh them on, more hung from the rail
/// behind, crates and a sack at the seller's feet. `seed % 25` picks the awning's dye, the
/// layout the trade: greens, bread, cheese, fish or pots.
pub fn stall(p: &KitPiece, b: &mut Builder) {
    let trade = Trade::of(p.seed);
    let dyes = (p.seed % 25 % 6) as u8;
    let (hx, back, front) = (1.22, -0.7, 0.78);
    let (high, low) = (2.56, 2.18);
    // The frame: four poles, their rails, knee braces, lashed with rope.
    for x in [-hx, hx] {
        for (z, h) in [(back, high), (front, low)] {
            grain(b, 0.9, 1.3);
            b.at(
                Vec3::new(x, 0.0, z),
                Quat::from_rotation_z(b.rng.s() * 0.012),
                |b| {
                    b.bevel(
                        Mat::Beam,
                        Vec3::new(0.075, h, 0.075),
                        Vec3::Y * (h * 0.5),
                        Quat::IDENTITY,
                    );
                    b.plain();
                    for k in 0..3 {
                        b.add(
                            Mat::Rope,
                            &torus(0.052, 0.009, 10),
                            Vec3::Y * (h - 0.06 - 0.017 * k as f32),
                            Quat::from_rotation_y(0.7),
                        );
                    }
                },
            );
        }
        grain(b, 0.9, 1.3);
        b.beam(
            Mat::Beam,
            Vec3::new(x, high - 0.02, back - 0.14),
            Vec3::new(x, low - 0.06, front + 0.18),
            0.05,
            0.05,
        );
        grain(b, 0.9, 1.3);
        b.beam(
            Mat::Beam,
            Vec3::new(x * 0.98, high - 0.55, back),
            Vec3::new(x * 0.62, high - 0.05, back),
            0.045,
            0.04,
        );
    }
    for (z, y) in [(back, high - 0.03), (front, low - 0.03)] {
        grain(b, 0.9, 1.3);
        b.rod(
            Mat::Beam,
            Vec3::new(-hx - 0.16, y, z),
            Vec3::new(hx + 0.16, y, z),
            0.03,
            8,
        );
    }
    // The awning, sagging between its rafters, its front edge cut in scallops.
    let k = b.rng.range(0.0, 9.0);
    let (z0, z1) = (back - 0.2, front + 0.32);
    let (y0, y1) = (high + 0.075, low - 0.03);
    const SCALLOPS: f32 = 9.0;
    let sheet = |u: f32, v: f32| {
        let x = (u - 0.5) * (2.0 * hx + 0.34);
        let edge = 0.84;
        let t = (v / edge).min(1.0);
        let across = (u * 2.0 - 1.0).abs().min(1.0);
        let sag = 0.07 * (1.0 - across * across) * (t * PI).sin()
            + 0.014 * (u * 19.0 + k).sin() * (t * PI).sin();
        let fall = ((v - edge) / (1.0 - edge)).max(0.0);
        let bite = ((u * SCALLOPS).fract() * PI).sin();
        let drop = fall * (0.13 + 0.1 * bite);
        Vec3::new(
            x,
            y0 + (y1 - y0) * t - sag - drop,
            z0 + (z1 - z0) * t + fall * 0.02 * (u * 26.0 + k).sin(),
        )
    };
    b.plain();
    // (Each stripe is cloth of its own: its scallop is a curve from seam to seam.)
    for i in 0..SCALLOPS as usize {
        let (a, w) = (i as f32 / SCALLOPS, 1.0 / SCALLOPS);
        let at = |u: f32, v: f32| {
            let mut p = sheet((a + u * w).min(1.0), v);
            if v > 0.84 {
                // The scallop's own curve, zero at both its ends.
                let fall = (v - 0.84) / 0.16;
                p.y = y1 - fall * (0.13 + 0.1 * (u * PI).sin());
            }
            p
        };
        let mut strip = cloth(6, 19, &at, &|_, _| Vec3::ONE);
        for v in &mut strip.vertices {
            v.uv[0] = a + v.uv[0] * w;
        }
        b.add(
            Mat::Drawn(Art::Awning(dyes)),
            &strip,
            Vec3::ZERO,
            Quat::IDENTITY,
        );
    }
    // The counter on its trestles, a cloth down its front.
    let top = 0.94;
    plank_top(b, Mat::Planks, Vec3::new(2.56, 0.045, 0.94), top, 5);
    b.solid(
        Mat::Planks,
        Vec3::new(2.56, top, 0.94),
        Vec3::Y * (top * 0.5) + Vec3::Z * 0.0,
        Quat::IDENTITY,
    );
    for x in [-1.05f32, 0.0, 1.05] {
        for s in [-1.0f32, 1.0] {
            grain(b, 0.8, 1.2);
            b.beam(
                Mat::Beam,
                Vec3::new(x, 0.0, s * 0.42),
                Vec3::new(x, top - 0.05, s * 0.27),
                0.06,
                0.05,
            );
        }
        grain(b, 0.8, 1.2);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.05, 0.05, 0.78),
            Vec3::new(x, 0.32, 0.0),
            Quat::IDENTITY,
        );
    }
    let skirt = |u: f32, v: f32| {
        let x = (u - 0.5) * 2.58;
        let fold = 0.02 * (x * 13.0 + k).sin() + 0.012 * (x * 29.0 + k * 2.0).sin();
        Vec3::new(
            x,
            top + 0.006 - 0.8 * v,
            0.478 + 0.018 + fold * (0.25 + v) + 0.03 * v,
        )
    };
    b.add(
        Mat::Drawn(Art::Skirt(dyes)),
        &cloth(48, 6, &skirt, &|_, _| Vec3::ONE),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    // Trays along the counter, five of them, one place kept for the balance.
    let bay = 0.5;
    let scale_at = b.rng.pick(5);
    for i in 0..5 {
        let x = (i as f32 - 2.0) * bay;
        if i == scale_at {
            balance(b, Vec3::new(x, top, -0.05));
            continue;
        }
        let kind = i + b.rng.pick(2);
        tray(b, Vec3::new(x, top + 0.045, 0.2), 0.45, 0.42, |b| {
            goods(b, trade, kind, 0.45, 0.42)
        });
        // More behind them, up on a box.
        if i % 2 == 0 {
            let at = Vec3::new(x, top + 0.17, -0.22);
            grain(b, 0.6, 0.8);
            b.cube(
                Mat::Planks,
                Vec3::new(0.42, 0.13, 0.32),
                Vec3::new(x, top + 0.065, -0.24),
            );
            tray(b, at, 0.45, 0.36, |b| goods(b, trade, kind + 1, 0.45, 0.36));
        }
    }
    hung(b, trade, 7, high - 0.06, back);
    // At the seller's feet: crates one on the other, a sack.
    for (x, y, z, turn) in [
        (0.92f32, 0.0f32, -0.36f32, 0.1f32),
        (0.9, 0.36, -0.38, -0.12),
        (-0.95, 0.0, -0.4, -0.2),
    ] {
        b.at(Vec3::new(x, y, z), Quat::from_rotation_y(turn), |b| {
            slat_box(b, HANDLED, Vec3::new(0.5, 0.35, 0.36), false)
        });
    }
    let at = Vec3::new(-0.42, 0.0, -0.45);
    sack(b, at, Quat::from_rotation_y(0.4), None);
}

/// Goods laid out for sale on a counter, a table or a shelf that stands there already: the
/// piece's foot is the counter's top, x its length and z its depth. On a deep one trays tipped
/// toward the buyers (+z), a balance in one place and more trays up on boxes behind; on a
/// shelf less than a hand's length deep one row of things. The seed picks the trade.
pub fn wares(p: &KitPiece, b: &mut Builder) {
    let Vec3 { x: w, z: d, .. } = p.size();
    let trade = Trade::of(p.seed);
    if d < 0.36 {
        shelf_row(b, trade, w, d);
        return;
    }
    let n = ((w / 0.5) as usize).max(1);
    let bay = w / n as f32;
    let deep = (d - 0.06).min(0.42);
    let ahead = d * 0.5 - deep * 0.5;
    // (On a short counter there is no room to spare for the balance.)
    let scale_at = if n > 2 {
        (p.seed as usize * 3 + 1) % n
    } else {
        n
    };
    for i in 0..n {
        let x = (i as f32 - (n - 1) as f32 * 0.5) * bay + b.rng.s() * 0.012;
        let kind = i + b.rng.pick(2);
        if i == scale_at {
            balance(b, Vec3::new(x, 0.0, ahead - 0.1));
        } else {
            tray(b, Vec3::new(x, 0.045, ahead), 0.45, deep, |b| {
                goods(b, trade, kind, 0.45, deep)
            });
        }
        // More behind them, up on a box, where the counter is deep enough for two rows.
        let left = d - deep;
        if left > 0.24 && i % 2 == 1 {
            let z = -d * 0.5 + left * 0.5;
            grain(b, 0.6, 0.8);
            b.cube(
                Mat::Planks,
                Vec3::new(0.42, 0.13, left - 0.03),
                Vec3::new(x, 0.065, z),
            );
            tray(b, Vec3::new(x, 0.165, z), 0.45, left, |b| {
                goods(b, trade, kind + 1, 0.45, left)
            });
        }
    }
}

/// One row of a trade's goods along a shelf `w` long and `d` deep, unevenly spaced, here and
/// there a gap where something has been sold.
fn shelf_row(b: &mut Builder, trade: Trade, w: f32, d: f32) {
    let step = match trade {
        Trade::Greens => 0.2,
        Trade::Baker => 0.24,
        Trade::Dairy | Trade::Fish => 0.26,
        Trade::Potter => 0.21,
    };
    let n = ((w / step) as usize).max(1);
    let fat = d * 0.5 - 0.01;
    for i in 0..n {
        if n > 3 && b.rng.f() < 0.16 {
            continue;
        }
        let x = (i as f32 - (n - 1) as f32 * 0.5) * (w / n as f32) + b.rng.s() * 0.02;
        let at = Vec3::new(x, 0.0, b.rng.s() * 0.008);
        let turn = b.rng.range(0.0, TAU);
        match (trade, i % 3) {
            (Trade::Greens, 1) => {
                // A few onions huddled together.
                for j in 0..4 {
                    let a = turn + j as f32 * FRAC_PI_2;
                    let by = Vec3::new(a.cos(), 0.0, a.sin()) * 0.045;
                    round_fruit(b, at + by, 0.034, Vec3::new(0.62, 0.37, 0.14), false);
                }
            }
            (Trade::Greens, _) => {
                cabbage(b, at, 0.078f32.min(fat), Vec3::new(0.95, 1.25, 0.75));
            }
            (Trade::Baker, k) => loaf(b, at, k == 1, turn * 0.06),
            (Trade::Dairy, k) => {
                cheese(b, at, [0.095f32, 0.08, 0.09][k].min(fat), k == 1);
                if k == 0 {
                    cheese(b, at + Vec3::Y * 0.066, 0.07f32.min(fat), false);
                }
            }
            // A fishmonger's bowls, for what is sold by the measure.
            (Trade::Fish, k) => {
                let glaze = [Vec3::new(0.32, 0.4, 0.38), Vec3::new(0.6, 0.56, 0.46)];
                for j in 0..=k {
                    let up = Vec3::Y * 0.028 * j as f32;
                    bowl(b, at + up, 0.095f32.min(fat), Mat::Ceramic, glaze[j % 2]);
                }
            }
            (Trade::Potter, k) => {
                let glaze = [
                    Vec3::new(0.32, 0.4, 0.28),
                    Vec3::new(0.5, 0.26, 0.11),
                    Vec3::new(0.22, 0.3, 0.42),
                    Vec3::new(0.75, 0.68, 0.52),
                ][(i + b.rng.pick(2)) % 4];
                jug(b, at, [0.26, 0.17, 0.21][k], turn, glaze);
            }
        }
    }
}

/// A brass balance standing at `at`: a stem, a beam and two pans on chains.
fn balance(b: &mut Builder, at: Vec3) {
    b.plain();
    b.add(
        Mat::Brass,
        &lathe(
            &[
                [0.0, 0.0],
                [0.09, 0.0],
                [0.09, 0.012],
                [0.03, 0.03],
                [0.011, 0.05],
                [0.01, 0.2],
                [0.02, 0.215],
                [0.01, 0.23],
                [0.009, 0.42],
                [0.018, 0.44],
                [0.0, 0.46],
            ],
            14,
        ),
        at,
        Quat::IDENTITY,
    );
    let tip = 0.09;
    let ends = [-1.0f32, 1.0].map(|s| at + Vec3::new(s * 0.19, 0.41 - s * tip * 0.35, 0.0));
    b.beam(Mat::Brass, ends[0], ends[1], 0.014, 0.008);
    for end in ends {
        let pan = end - Vec3::Y * 0.27;
        for i in 0..3 {
            let a = TAU * i as f32 / 3.0 + 0.4;
            b.rod(
                Mat::Brass,
                end,
                pan + Vec3::new(a.cos() * 0.075, 0.012, a.sin() * 0.075),
                0.002,
                4,
            );
        }
        b.add(
            Mat::Brass,
            &lathe(
                &[
                    [0.0, 0.0],
                    [0.05, 0.003],
                    [0.08, 0.016],
                    [0.077, 0.018],
                    [0.048, 0.007],
                    [0.0, 0.004],
                ],
                16,
            ),
            pan,
            Quat::IDENTITY,
        );
    }
    for i in 0..3 {
        let r = 0.012 + 0.004 * i as f32;
        b.post(
            Mat::Brass,
            r,
            r * 0.9,
            r * 1.8,
            at + Vec3::new(-0.12 + 0.04 * i as f32, 0.0, 0.13),
            10,
        );
    }
}

/// `n` strings of onions, or of fish, from a pole at (`y`, `z`): what a household hangs up.
pub(super) fn strung(b: &mut Builder, roll: u32, n: usize, y: f32, z: f32) {
    let trade = [Trade::Greens, Trade::Fish][roll as usize % 2];
    hung(b, trade, n, y, z);
}

/// What hangs from the rail behind the seller.
fn hung(b: &mut Builder, trade: Trade, n: usize, y: f32, z: f32) {
    for i in 0..n {
        let x = 0.3 * (i as f32 - (n - 1) as f32 * 0.5) + b.rng.s() * 0.05;
        let at = Vec3::new(x, y, z + 0.03);
        b.plain();
        match trade {
            Trade::Greens => {
                // Onions plaited on a string.
                b.rod(Mat::Rope, at, at - Vec3::Y * 0.62, 0.006, 5);
                for j in 0..9 {
                    let a = j as f32 * 2.2;
                    let from = at - Vec3::Y * (0.2 + 0.05 * j as f32);
                    let tint = Vec3::new(0.62, 0.3, 0.12);
                    round_fruit(
                        b,
                        from + Vec3::new(a.cos() * 0.03, 0.0, a.sin() * 0.03),
                        0.028,
                        tint,
                        false,
                    );
                }
            }
            Trade::Baker => {
                // Ring loaves on a cord.
                b.rod(Mat::Rope, at, at - Vec3::Y * 0.2, 0.005, 5);
                for j in 0..3 {
                    b.tinted(Vec3::new(0.5, 0.25, 0.09) * b.rng.range(0.85, 1.2));
                    b.add(
                        Mat::Linen,
                        &torus(0.07, 0.026, 12),
                        at - Vec3::Y * (0.24 + 0.012 * j as f32) + Vec3::Z * (0.055 * j as f32),
                        Quat::from_rotation_x(FRAC_PI_2 + 0.1),
                    );
                }
            }
            Trade::Dairy => {
                // Sausages in loops, a ham now and then.
                if i % 3 == 1 {
                    b.rod(Mat::Rope, at, at - Vec3::Y * 0.16, 0.005, 5);
                    b.tinted(Vec3::new(0.34, 0.11, 0.055));
                    b.add(
                        Mat::Ceramic,
                        &lathe(
                            &[
                                [0.0, 0.0],
                                [0.07, 0.03],
                                [0.095, 0.11],
                                [0.075, 0.21],
                                [0.03, 0.29],
                                [0.022, 0.34],
                                [0.0, 0.35],
                            ],
                            12,
                        ),
                        at - Vec3::Y * 0.5,
                        Quat::from_rotation_z(0.06),
                    );
                } else {
                    for j in 0..2 {
                        let w = 0.08 + 0.02 * j as f32;
                        b.tinted(Vec3::new(0.36, 0.085, 0.05) * b.rng.range(0.85, 1.2));
                        b.rope(
                            Mat::Ceramic,
                            at + Vec3::new(-w, 0.0, 0.02 * j as f32),
                            at + Vec3::new(w, 0.0, 0.02 * j as f32),
                            0.24 + 0.09 * j as f32,
                            0.017,
                        );
                    }
                }
            }
            Trade::Fish => {
                // Dried fish by the tail.
                for j in 0..2 {
                    let top = at + Vec3::new(0.07 * j as f32, -0.02, 0.0);
                    b.rod(
                        Mat::Rope,
                        top + Vec3::Y * 0.02,
                        top - Vec3::Y * 0.05,
                        0.004,
                        4,
                    );
                    b.at(
                        top - Vec3::Y * 0.2,
                        Quat::from_rotation_z(-FRAC_PI_2) * Quat::from_rotation_x(FRAC_PI_2),
                        |b| fish(b, Vec3::ZERO, 0.32, 0.0),
                    );
                }
            }
            Trade::Potter => {
                // Mugs and pots on hooks.
                b.rod(Mat::Iron, at, at - Vec3::Y * 0.06, 0.004, 5);
                let glaze = [
                    Vec3::new(0.32, 0.4, 0.28),
                    Vec3::new(0.5, 0.26, 0.11),
                    Vec3::new(0.22, 0.3, 0.42),
                ][i % 3];
                jug(
                    b,
                    at - Vec3::new(0.05, 0.27, 0.0),
                    0.2,
                    0.4 * i as f32,
                    glaze,
                );
            }
        }
    }
    b.plain();
}

// ----------------------------------------------------------------------- barrel and crate

/// A box of slats `size` standing on the current frame's origin: battens at its corners,
/// gaps between the slats, their `wood` a tint of [`Mat::Planks`]; `lid` closes it.
fn slat_box(b: &mut Builder, wood: Vec3, size: Vec3, lid: bool) {
    let (w, h, d) = (size.x, size.y, size.z);
    let t = (size.min_element() * 0.045).clamp(0.012, 0.024);
    let rows = ((h / 0.12).round() as usize).max(2);
    let step = h / rows as f32;
    for r in 0..rows {
        let y = step * (r as f32 + 0.5);
        for s in [-1.0f32, 1.0] {
            for along_x in [true, false] {
                grain_of(b, wood, 0.72, 1.1);
                let tip = b.rng.s() * 0.008;
                let (len, off) = if along_x { (w, d) } else { (d - t * 2.0, w) };
                let at = if along_x {
                    Vec3::new(0.0, y, s * (off * 0.5 - t * 0.5))
                } else {
                    Vec3::new(s * (off * 0.5 - t * 0.5), y, 0.0)
                };
                let turn = if along_x { 0.0 } else { FRAC_PI_2 };
                b.cube_r(
                    Mat::Planks,
                    Vec3::new(len, step - 0.014, t),
                    at,
                    Quat::from_rotation_y(turn) * Quat::from_rotation_z(tip),
                );
            }
        }
    }
    // Corner battens outside, with their nails.
    for x in [-1.0f32, 1.0] {
        for z in [-1.0f32, 1.0] {
            grain_of(b, wood, 0.85, 1.15);
            let at = Vec3::new(x * (w * 0.5 - 0.03), h * 0.5, z * (d * 0.5 + t * 0.4));
            b.bevel(Mat::Planks, Vec3::new(0.055, h, t), at, Quat::IDENTITY);
            b.plain();
            for r in 0..rows {
                b.cube(
                    Mat::Iron,
                    Vec3::new(0.01, 0.01, 0.006),
                    Vec3::new(at.x + 0.012, step * (r as f32 + 0.5), at.z + z * t * 0.5),
                );
            }
        }
    }
    let n = ((d / 0.12).round() as usize).max(2);
    for top in [false, true] {
        if top && !lid {
            // Straw to its brim, where a lid would be.
            b.tinted(Vec3::splat(0.8));
            b.add(
                Mat::Hay,
                &cushion(
                    Vec3::new(w - 0.06, 0.09, d - 0.06),
                    0.0,
                    0.02,
                    b.rng.range(0.0, 9.0),
                    8,
                ),
                Vec3::Y * (h - 0.05),
                Quat::IDENTITY,
            );
            continue;
        }
        for i in 0..n {
            grain_of(b, wood, 0.72, 1.1);
            let z = -d * 0.5 + d / n as f32 * (i as f32 + 0.5);
            b.cube(
                Mat::Planks,
                Vec3::new(w, t, d / n as f32 - 0.01),
                Vec3::new(0.0, if top { h + t * 0.5 } else { t * 0.5 }, z),
            );
        }
        if top {
            for x in [-1.0f32, 1.0] {
                grain_of(b, wood, 0.85, 1.15);
                b.bevel(
                    Mat::Planks,
                    Vec3::new(0.06, t, d),
                    Vec3::new(x * w * 0.36, h + t * 1.5, 0.0),
                    Quat::IDENTITY,
                );
            }
        }
    }
    b.plain();
}

/// Barrel and crate flag: it has stood out in the rain for years and gone grey.
pub const WEATHERED: u32 = 1;

/// The colour of a barrel's or a crate's wood.
fn wood_of(p: &KitPiece) -> Vec3 {
    if p.flags & WEATHERED != 0 {
        GREYED * 0.72
    } else {
        HANDLED
    }
}

/// A crate of slats with a battened lid and rope handles.
pub fn crate_box(p: &KitPiece, b: &mut Builder) {
    let s = 0.7;
    slat_box(b, wood_of(p), Vec3::new(s, s - 0.05, s - 0.06), true);
    for x in [-1.0f32, 1.0] {
        let at = Vec3::new(x * (s * 0.5 + 0.006), 0.42, 0.0);
        b.tinted(Vec3::new(0.5, 0.5, 0.55));
        b.rope(
            Mat::Rope,
            at + Vec3::new(0.0, 0.0, -0.1),
            at + Vec3::new(x * 0.012, 0.0, 0.1),
            0.07,
            0.011,
        );
        for z in [-0.1f32, 0.1] {
            b.ball(Mat::Rope, 0.018, at + Vec3::Z * z, 6);
        }
    }
    b.plain();
    b.solid(
        Mat::Planks,
        Vec3::splat(s),
        Vec3::Y * (s * 0.5),
        Quat::IDENTITY,
    );
}

/// An oak barrel: bellied staves, iron hoops, a sunk head and a bung.
pub fn barrel(p: &KitPiece, b: &mut Builder) {
    let turn = b.rng.range(0.0, TAU);
    b.at(Vec3::ZERO, Quat::from_rotation_y(turn), |b| {
        cask_of(b, wood_of(p), 0.33, 0.9, 20);
        grain_of(b, wood_of(p), 1.1, 1.3);
        b.rod(
            Mat::Beam,
            Vec3::new(0.33, 0.45, 0.0),
            Vec3::new(0.345, 0.45, 0.0),
            0.026,
            10,
        );
    });
    b.solid(
        Mat::Planks,
        Vec3::new(0.56, 0.9, 0.56),
        Vec3::Y * 0.45,
        Quat::IDENTITY,
    );
    b.plain();
}

// ------------------------------------------------------------------------- the lamp post

/// A cast iron lamp post on a stone foot: a ringed shaft, a scrolled arm, and a glazed
/// lantern with a lit candle hanging from it.
pub fn lamp(_p: &KitPiece, b: &mut Builder) {
    b.tinted(Vec3::splat(0.9));
    b.add(
        Mat::Footing,
        &lathe(
            &[
                [0.0, 0.0],
                [0.24, 0.0],
                [0.24, 0.1],
                [0.21, 0.13],
                [0.17, 0.13],
                [0.16, 0.26],
                [0.0, 0.27],
            ],
            8,
        ),
        Vec3::ZERO,
        Quat::from_rotation_y(PI / 8.0),
    );
    b.plain();
    b.add(
        Mat::Iron,
        &lathe(
            &[
                [0.12, 0.26],
                [0.12, 0.3],
                [0.075, 0.34],
                [0.06, 0.42],
                [0.07, 0.62],
                [0.045, 0.72],
                [0.06, 0.745],
                [0.045, 0.77],
                [0.038, 1.5],
                [0.052, 1.52],
                [0.052, 1.55],
                [0.036, 1.57],
                [0.032, 2.6],
                [0.05, 2.63],
                [0.05, 2.67],
                [0.03, 2.7],
                [0.028, 2.92],
                [0.044, 2.95],
                [0.03, 2.99],
                [0.012, 3.06],
                [0.0, 3.09],
            ],
            14,
        ),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    // The arm: a bar with a scroll under it.
    let end = Vec3::new(0.42, 2.94, 0.0);
    b.beam(Mat::Iron, Vec3::new(0.0, 2.9, 0.0), end, 0.026, 0.022);
    let mut last = Vec3::new(0.03, 2.62, 0.0);
    for i in 1..=18 {
        let t = i as f32 / 18.0;
        // A quarter sweep out to the bar that ends in a curl.
        let next = if t < 0.6 {
            let a = t / 0.6 * FRAC_PI_2;
            Vec3::new(0.03 + 0.26 * a.sin(), 2.62 + 0.24 * (1.0 - a.cos()), 0.0)
        } else {
            let a = (t - 0.6) / 0.4 * TAU * 0.85;
            let r = 0.05 * (1.0 - (t - 0.6) * 1.3);
            Vec3::new(0.24 + a.cos() * r, 2.86 + a.sin() * r * 0.9, 0.0)
        };
        b.rod(Mat::Iron, last, next, 0.0085, 6);
        last = next;
    }
    b.ball(Mat::Iron, 0.02, end + Vec3::X * 0.01, 8);
    b.rod(Mat::Iron, end, end - Vec3::Y * 0.07, 0.006, 6);
    // The lantern: four panes in a frame that widens upward under a hipped cap.
    let mid = Vec3::new(0.42, 2.62, 0.0);
    let turned = Quat::from_rotation_y(PI / 4.0);
    b.add(
        Mat::Iron,
        &lathe(
            &[
                [0.0, 0.215],
                [0.02, 0.24],
                [0.05, 0.24],
                [0.07, 0.205],
                [0.17, 0.145],
                [0.17, 0.125],
                [0.0, 0.125],
            ]
            .iter()
            .rev()
            .copied()
            .collect::<Vec<_>>(),
            4,
        ),
        mid,
        turned,
    );
    b.add(
        Mat::Iron,
        &lathe(
            &[
                [0.0, -0.2],
                [0.03, -0.19],
                [0.05, -0.165],
                [0.115, -0.155],
                [0.115, -0.135],
                [0.0, -0.135],
            ],
            4,
        ),
        mid,
        turned,
    );
    for i in 0..4 {
        let a = FRAC_PI_2 * i as f32 + PI / 4.0;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        b.rod(
            Mat::Iron,
            mid + out * 0.108 - Vec3::Y * 0.14,
            mid + out * 0.155 + Vec3::Y * 0.13,
            0.0075,
            5,
        );
        let a = FRAC_PI_2 * i as f32;
        let out = Vec3::new(a.cos(), 0.0, -a.sin());
        b.cube_r(
            Mat::Glass,
            Vec3::new(0.18, 0.265, 0.003),
            mid + out * 0.092 - Vec3::Y * 0.004,
            Quat::from_rotation_y(a + FRAC_PI_2) * Quat::from_rotation_x(0.12),
        );
    }
    b.tinted(Vec3::new(1.0, 0.95, 0.8));
    b.post(Mat::Linen, 0.024, 0.021, 0.09, mid - Vec3::Y * 0.135, 10);
    b.plain();
    b.add(
        Mat::Flame,
        &lathe(
            &[
                [0.0, 0.0],
                [0.022, 0.014],
                [0.028, 0.04],
                [0.016, 0.085],
                [0.0, 0.125],
            ],
            10,
        ),
        mid - Vec3::Y * 0.04,
        Quat::IDENTITY,
    );
    b.solid(
        Mat::Iron,
        Vec3::new(0.3, 2.9, 0.3),
        Vec3::Y * 1.45,
        Quat::IDENTITY,
    );
}

// ------------------------------------------------------------------------------ fountain

/// A marble fountain: a stepped round basin with a moulded rim, a baluster that carries a
/// wide bowl and a small one, and water that spills from lip to lip into the rings it makes.
pub fn fountain(_p: &KitPiece, b: &mut Builder) {
    let round = |list: &[[f32; 2]], segs: u32| lathe(list, segs);
    // Step and basin; the wall's inside goes down to the bed.
    b.tinted(Vec3::splat(0.82));
    b.add(
        Mat::Marble,
        &round(&[[2.32, 0.0], [2.32, 0.1], [2.29, 0.13], [2.0, 0.13]], 48),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    b.plain();
    b.add(
        Mat::Marble,
        &round(
            &[
                [2.02, 0.13],
                [2.02, 0.18],
                [1.94, 0.22],
                [1.9, 0.3],
                [1.92, 0.42],
                [2.0, 0.48],
                [2.04, 0.5],
                [2.04, 0.56],
                [2.0, 0.585],
                [1.8, 0.585],
                [1.77, 0.56],
                [1.76, 0.2],
                [0.0, 0.18],
            ],
            48,
        ),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    // Panels carved between the pilasters of the basin's wall.
    for i in 0..12 {
        let a = TAU * i as f32 / 12.0;
        let out = Vec3::new(a.cos(), 0.0, -a.sin());
        b.vary(0.05);
        b.bevel(
            Mat::Marble,
            Vec3::new(0.16, 0.24, 0.07),
            out * 1.93 + Vec3::Y * 0.33,
            Quat::from_rotation_y(a + FRAC_PI_2),
        );
    }
    b.plain();
    // The baluster and its two bowls.
    b.add(
        Mat::Marble,
        &round(
            &[
                [0.42, 0.18],
                [0.42, 0.6],
                [0.36, 0.64],
                [0.24, 0.68],
                [0.17, 0.78],
                [0.21, 0.95],
                [0.24, 1.08],
                [0.18, 1.24],
                [0.14, 1.36],
                [0.2, 1.42],
                [0.3, 1.46],
                [0.62, 1.58],
                [0.82, 1.7],
                [0.86, 1.76],
                [0.82, 1.77],
                [0.6, 1.66],
                [0.3, 1.6],
                [0.12, 1.6],
            ],
            32,
        ),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    b.add(
        Mat::Marble,
        &round(
            &[
                [0.13, 1.58],
                [0.1, 1.7],
                [0.13, 1.8],
                [0.085, 1.92],
                [0.1, 1.96],
                [0.28, 2.06],
                [0.36, 2.14],
                [0.34, 2.15],
                [0.2, 2.08],
                [0.06, 2.06],
                [0.075, 2.14],
                [0.04, 2.24],
                [0.06, 2.3],
                [0.035, 2.37],
                [0.0, 2.39],
            ],
            24,
        ),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    // Lichen where the water runs down its foot.
    b.tinted(Vec3::new(1.2, 1.3, 1.0));
    b.add(
        Mat::Moss,
        &round(&[[0.424, 0.44], [0.426, 0.5], [0.4225, 0.56]], 24),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    b.plain();
    // Water: rings spread from where it falls.
    let still = |r0: f32, r1: f32, y: f32, from: f32, high: f32, n: usize| {
        let list: Vec<_> = (0..=n)
            .rev()
            .map(|i| {
                let r = r0 + (r1 - r0) * i as f32 / n as f32;
                let far = (r - from).abs();
                [r, y + high * (far * 46.0).cos() * (-far * 2.6).exp()]
            })
            .collect();
        lathe(&list, 40)
    };
    b.add(
        Mat::Water,
        &still(0.4, 1.775, 0.485, 0.92, 0.008, 40),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    b.add(
        Mat::Water,
        &still(0.1, 0.8, 1.735, 0.4, 0.004, 14),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    b.add(
        Mat::Water,
        &still(0.04, 0.325, 2.125, 0.1, 0.002, 5),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    // Threads that spill over the lips.
    for (n, r, y, to, fall) in [
        (16usize, 0.865f32, 1.755f32, 0.485f32, 0.1f32),
        (10, 0.365, 2.135, 1.735, 0.06),
    ] {
        for i in 0..n {
            let a = TAU * (i as f32 + b.rng.s() * 0.3) / n as f32;
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            let wide = b.rng.range(0.006, 0.014);
            let mut last = out * r + Vec3::Y * y;
            for k in 1..=6 {
                let t = k as f32 / 6.0;
                let next = out * (r + fall * t) + Vec3::Y * (y + (to - y) * t * t);
                b.rod(Mat::Water, last, next, wide * (1.0 - 0.35 * t), 5);
                last = next;
            }
        }
    }
    b.solid(
        Mat::Marble,
        Vec3::new(3.7, 0.58, 3.7),
        Vec3::Y * 0.29,
        Quat::from_rotation_y(PI / 4.0),
    );
    b.solid(
        Mat::Marble,
        Vec3::new(3.7, 0.58, 3.7),
        Vec3::Y * 0.29,
        Quat::IDENTITY,
    );
    b.solid(
        Mat::Marble,
        Vec3::new(0.6, 2.3, 0.6),
        Vec3::Y * 1.15,
        Quat::IDENTITY,
    );
}

// --------------------------------------------------------------------------------- altar

/// A stone altar: a panelled block between colonnettes under a moulded slab, an embroidered
/// cloth down its front, candles at both ends and an open book on its rest.
pub fn altar(p: &KitPiece, b: &mut Builder) {
    let dyes = (p.seed % 25 % 6) as u8;
    b.tinted(Vec3::splat(0.85));
    b.bevel(
        Mat::Footing,
        Vec3::new(1.62, 0.12, 0.9),
        Vec3::Y * 0.06,
        Quat::IDENTITY,
    );
    b.plain();
    b.cube(Mat::Ashlar, Vec3::new(1.36, 0.8, 0.64), Vec3::Y * 0.52);
    for i in 0..3 {
        // Pointed panels sunk in the front: a frame of mouldings round each.
        let x = -0.42 + 0.42 * i as f32;
        b.tinted(Vec3::splat(0.62));
        b.cube(
            Mat::Ashlar,
            Vec3::new(0.3, 0.6, 0.012),
            Vec3::new(x, 0.52, 0.321),
        );
        b.plain();
        for s in [-1.0f32, 1.0] {
            b.rod(
                Mat::Ashlar,
                Vec3::new(x + s * 0.155, 0.2, 0.328),
                Vec3::new(x + s * 0.155, 0.62, 0.328),
                0.014,
                8,
            );
            b.rod(
                Mat::Ashlar,
                Vec3::new(x + s * 0.155, 0.62, 0.328),
                Vec3::new(x + s * 0.09, 0.76, 0.328),
                0.014,
                8,
            );
            b.rod(
                Mat::Ashlar,
                Vec3::new(x + s * 0.09, 0.76, 0.328),
                Vec3::new(x, 0.83, 0.328),
                0.014,
                8,
            );
        }
    }
    for x in [-1.0f32, 1.0] {
        for z in [-1.0f32, 1.0] {
            b.vary(0.05);
            b.add(
                Mat::Limestone,
                &lathe(
                    &[
                        [0.065, 0.12],
                        [0.065, 0.16],
                        [0.045, 0.19],
                        [0.055, 0.21],
                        [0.036, 0.24],
                        [0.034, 0.78],
                        [0.045, 0.8],
                        [0.036, 0.82],
                        [0.065, 0.9],
                        [0.065, 0.93],
                    ],
                    14,
                ),
                Vec3::new(x * 0.69, 0.0, z * 0.33),
                Quat::IDENTITY,
            );
        }
    }
    b.plain();
    for (w, h, y) in [(1.5f32, 0.04f32, 0.945f32), (1.6, 0.065, 0.997)] {
        b.bevel(
            Mat::Marble,
            Vec3::new(w, h, w - 0.75),
            Vec3::Y * y,
            Quat::IDENTITY,
        );
    }
    let top = 1.03;
    // The cloth, a runner over the middle with a border and a fringe.
    let run = |u: f32, v: f32| {
        let s = v * 1.45;
        let edge = 0.43;
        let x = (u - 0.5) * 0.56;
        if s < 0.8 {
            Vec3::new(x, top + 0.006, -0.37 + s)
        } else {
            let down = s - 0.8;
            let fold = 0.008 * (x * 40.0).sin() * (down * 2.0).min(1.0);
            Vec3::new(x, top + 0.004 - down, edge + 0.008 + fold)
        }
    };
    b.add(
        Mat::Drawn(Art::AltarCloth(dyes)),
        &cloth(14, 58, &run, &|_, _| Vec3::ONE),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    b.tinted(Vec3::new(0.74, 0.46, 0.12));
    for i in 0..28 {
        let x = -0.27 + 0.02 * i as f32;
        b.rod(
            Mat::Linen,
            Vec3::new(x, top - 0.64, 0.442),
            Vec3::new(x + b.rng.s() * 0.004, top - 0.7, 0.444),
            0.003,
            4,
        );
    }
    b.plain();
    for x in [-0.66f32, -0.5, 0.5, 0.66] {
        let h = if x.abs() > 0.6 { 0.24 } else { 0.15 };
        candle(b, Vec3::new(x, top, -0.18), h);
    }
    // The book, open on a sloped rest.
    b.at(
        Vec3::new(0.0, top + 0.055, -0.1),
        Quat::from_rotation_x(0.45),
        |b| {
            grain(b, 0.8, 1.0);
            b.bevel(
                Mat::Beam,
                Vec3::new(0.46, 0.02, 0.3),
                Vec3::Y * 0.01,
                Quat::IDENTITY,
            );
            for s in [-1.0f32, 1.0] {
                b.tinted(Vec3::new(0.8, 0.3, 0.2));
                b.cube_r(
                    Mat::Beam,
                    Vec3::new(0.205, 0.008, 0.27),
                    Vec3::new(s * 0.103, 0.026, 0.0),
                    Quat::IDENTITY,
                );
                let page = |u: f32, v: f32| {
                    let x = u * 0.19;
                    Vec3::new(
                        s * (x + 0.002),
                        0.034 + 0.026 * (u * PI * 0.9 + 0.25).sin(),
                        (v - 0.5) * 0.25,
                    )
                };
                // (`page` runs out from the fold, the writing from left to right.)
                let mut leaf = cloth(10, 2, &page, &|_, _| Vec3::ONE);
                if s < 0.0 {
                    for v in &mut leaf.vertices {
                        v.uv[0] = 1.0 - v.uv[0];
                    }
                }
                b.plain();
                b.add(
                    Mat::Drawn(Art::Page { left: s < 0.0 }),
                    &leaf,
                    Vec3::ZERO,
                    Quat::IDENTITY,
                );
            }
        },
    );
    b.solid(
        Mat::Stone,
        Vec3::new(1.6, 1.03, 0.85),
        Vec3::Y * 0.515,
        Quat::IDENTITY,
    );
    b.plain();
}

// ------------------------------------------------------------------------------ signpost

/// A signpost: an oak post with a cap wedged upright by stones, two or three arrow boards
/// that name where the ways go, grass grown up round its foot. `seed` picks the names.
pub fn signpost(p: &KitPiece, b: &mut Builder) {
    let h = 2.62;
    grain(b, 1.0, 1.3);
    let lean = Quat::from_rotation_z(b.rng.s() * 0.02) * Quat::from_rotation_x(b.rng.s() * 0.02);
    b.at(Vec3::ZERO, lean, |b| {
        b.bevel(
            Mat::Beam,
            Vec3::new(0.125, h, 0.125),
            Vec3::Y * (h * 0.5 - 0.05),
            Quat::IDENTITY,
        );
        grain(b, 0.9, 1.1);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.19, 0.045, 0.19),
            Vec3::Y * (h - 0.035),
            Quat::IDENTITY,
        );
        b.add(
            Mat::Beam,
            &cylinder(0.12, 0.0, 0.11, 4),
            Vec3::Y * (h + 0.042),
            Quat::from_rotation_y(PI / 4.0),
        );
        let first = p.seed as usize;
        for (i, (y, turn)) in [(2.3f32, 0.4f32), (2.0, -0.9), (1.7, 2.5)]
            .into_iter()
            .take(2 + first % 2)
            .enumerate()
        {
            let name = WAYS[(first * 3 + i * 5 + first / 8) % WAYS.len()];
            let turn = turn + b.rng.s() * 0.12;
            b.at(Vec3::Y * y, Quat::from_rotation_y(turn), |b| {
                way_board(b, name)
            });
        }
    });
    // Stones round its foot and what grows between them.
    for i in 0..9 {
        let a = TAU * i as f32 / 9.0 + b.rng.s() * 0.2;
        let s = b.rng.range(0.09, 0.17);
        let t = b.rng.range(0.75, 1.1);
        b.tinted(Vec3::splat(t));
        b.soft(
            Mat::Stone,
            Vec3::new(s * 1.3, s, s),
            s * 0.36,
            Vec3::new(a.cos() * 0.17, s * 0.3, a.sin() * 0.17),
            Quat::from_rotation_y(-a + 0.4) * Quat::from_rotation_z(b.rng.s() * 0.3),
        );
    }
    for _ in 0..34 {
        let (a, r) = (b.rng.range(0.0, TAU), b.rng.range(0.16, 0.32));
        let foot = Vec3::new(a.cos() * r, -0.01, a.sin() * r);
        let up = Vec3::new(b.rng.s() * 0.07, b.rng.range(0.1, 0.26), b.rng.s() * 0.07);
        let t = b.rng.range(0.8, 1.3);
        b.tinted(Vec3::splat(t));
        b.rod(Mat::Sedge, foot, foot + up, 0.0035, 3);
    }
    b.plain();
    b.solid(
        Mat::Beam,
        Vec3::new(0.14, h, 0.14),
        Vec3::Y * (h * 0.5),
        Quat::IDENTITY,
    );
}

/// An arrow board pointing along +x with `name` painted on both its faces.
fn way_board(b: &mut Builder, name: &str) {
    let (letter, gap) = (0.105, 0.028);
    let cell = letter * 4.0 / 6.0;
    let long = name.chars().count() as f32 * (cell + gap) - gap;
    let (x0, x1) = (-0.16, long + 0.2);
    let hy = 0.11;
    grain(b, 0.95, 1.2);
    b.prism(
        Mat::Boards,
        &[
            Vec2::new(x0, -hy),
            Vec2::new(x1, -hy),
            Vec2::new(x1 + 0.12, 0.0),
            Vec2::new(x1, hy),
            Vec2::new(x0, hy),
            Vec2::new(x0 + 0.05, 0.0),
        ],
        0.034,
        Vec3::new(0.0, 0.0, 0.082),
        Quat::IDENTITY,
    );
    b.plain();
    for y in [-0.05f32, 0.05] {
        b.ball(Mat::Iron, 0.013, Vec3::new(0.0, y, 0.1), 6);
    }
    b.tinted(Vec3::new(0.93, 0.86, 0.68));
    for front in [true, false] {
        let z = if front { 0.1 } else { 0.064 };
        for (i, c) in name.chars().enumerate() {
            let from = 0.11 + i as f32 * (cell + gap);
            for s in strokes(c) {
                let at = |x: f32, y: f32| {
                    let along = from + x / 6.0 * letter;
                    // On the back it reads the other way, from the point to the tail.
                    let x = if front { along } else { 0.22 + long - along };
                    Vec3::new(x, (y / 6.0 - 0.5) * letter, z)
                };
                let (a, c) = (at(s[0], s[1]), at(s[2], s[3]));
                let d = c - a;
                b.cube_r(
                    Mat::Linen,
                    Vec3::new(d.length() + 0.012, 0.014, 0.003),
                    (a + c) * 0.5,
                    Quat::from_rotation_z(d.y.atan2(d.x)),
                );
            }
        }
    }
    b.plain();
}

// ------------------------------------------------------------------------------- brazier

/// A watch fire: an iron basket on three bowed legs, heaped with coals and burning.
pub fn brazier(_p: &KitPiece, b: &mut Builder) {
    let ring = |b: &mut Builder, r: f32, y: f32, t: f32| {
        b.add(Mat::Iron, &torus(r, t, 24), Vec3::Y * y, Quat::IDENTITY)
    };
    b.plain();
    for i in 0..3 {
        let a = TAU * i as f32 / 3.0 + 0.3;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let at = |t: f32| {
            let r = 0.2 + 0.16 * (1.0 - t).powi(2) + 0.05 * (t * PI).sin();
            out * r + Vec3::Y * (0.02 + 0.84 * t)
        };
        for k in 0..6 {
            b.beam(
                Mat::Iron,
                at(k as f32 / 6.0),
                at((k + 1) as f32 / 6.0),
                0.03,
                0.022,
            );
        }
        b.ball(Mat::Iron, 0.028, at(0.0) + Vec3::Y * 0.004, 8);
    }
    ring(b, 0.24, 0.42, 0.011);
    // The basket: hoops and bars that turn out at the top.
    for (r, y, t) in [(0.17, 0.86, 0.012), (0.27, 1.02, 0.01), (0.33, 1.2, 0.015)] {
        ring(b, r, y, t);
    }
    for i in 0..14 {
        let a = TAU * i as f32 / 14.0;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let pts = [
            out * 0.17 + Vec3::Y * 0.86,
            out * 0.27 + Vec3::Y * 1.02,
            out * 0.33 + Vec3::Y * 1.2,
            out * 0.385 + Vec3::Y * 1.29,
        ];
        for w in pts.windows(2) {
            b.rod(Mat::Iron, w[0], w[1], 0.0085, 5);
        }
    }
    b.add(
        Mat::Iron,
        &cylinder(0.17, 0.17, 0.012, 16),
        Vec3::Y * 0.86,
        Quat::IDENTITY,
    );
    // Coals, bright under a grey skin, and a few billets.
    for i in 0..95 {
        let (a, r) = (b.rng.range(0.0, TAU), b.rng.f().sqrt());
        let y = b.rng.range(0.9, 1.17);
        let wide = 0.13 + (y - 0.88) * 0.52;
        let s = b.rng.range(0.035, 0.062);
        let lit = i % 5 != 0;
        let glow = if lit { b.rng.range(0.35, 1.0) } else { 0.3 };
        b.tinted(Vec3::splat(glow));
        b.cube_r(
            if lit { Mat::Ember } else { Mat::Bark },
            Vec3::new(s, s * 0.8, s * 0.9),
            Vec3::new(a.cos() * r * wide, y + 0.03 * (1.0 - r), a.sin() * r * wide),
            Quat::from_rotation_y(a * 7.0) * Quat::from_rotation_x(r * 5.0),
        );
    }
    for (a, tip) in [(0.4f32, 0.5f32), (2.4, 0.6), (4.4, 0.45)] {
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        b.tinted(Vec3::splat(0.3));
        b.rod(
            Mat::Bark,
            Vec3::Y * 1.08 - out * 0.12,
            Vec3::Y * (1.1 + tip * 0.5) + out * 0.17,
            0.035,
            7,
        );
    }
    b.plain();
    for (turn, w, h, k) in [
        (0.3f32, 0.6f32, 0.74f32, 0u8),
        (1.4, 0.56, 0.66, 4),
        (2.4, 0.58, 0.7, 8),
    ] {
        fire_sheet(b, Vec3::Y * 1.1, w, h, turn, k);
    }
    b.solid(
        Mat::Iron,
        Vec3::new(0.55, 1.2, 0.55),
        Vec3::Y * 0.6,
        Quat::IDENTITY,
    );
}

// --------------------------------------------------------------------- the vegetable plot

/// A kitchen garden of a cell: tilled ridges inside a low woven fence, a row each of
/// cabbages, carrots, leeks and lettuce, beans up their poles, a spade left standing.
pub fn plot(p: &KitPiece, b: &mut Builder) {
    let half = p.size().x.max(2.0) * 0.5 - 0.12;
    const ROWS: usize = 5;
    let step = (2.0 * half - 0.3) / ROWS as f32;
    let row_z = |i: usize| -half + 0.15 + step * (i as f32 + 0.5);
    let k = b.rng.range(0.0, 9.0);
    // Ridges, and clods on them.
    let earth = |x: f32, z: f32| {
        let t = ((z + half - 0.15) / step).clamp(0.0, ROWS as f32);
        let ridge = 0.5 - 0.5 * (t * TAU).cos();
        let ends = ((half - x.abs()) / 0.25).clamp(0.0, 1.0);
        let lump = (x * 9.0 + k).sin() * (z * 11.0 + k).cos() + (x * 21.0 + z * 17.0).sin() * 0.5;
        0.035 + 0.1 * ridge * ends + 0.012 * lump
    };
    b.plain();
    b.add(
        Mat::Soil,
        &cloth(
            30,
            60,
            &|u, v| {
                let (x, z) = ((u - 0.5) * 2.0 * half, (v - 0.5) * 2.0 * half);
                Vec3::new(x, earth(x, z), z)
            },
            &|u, v| Vec3::splat(0.85 + 0.12 * ((u * 53.0 + k).sin() * (v * 71.0).sin())),
        ),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    for _ in 0..70 {
        let (x, z) = (b.rng.s() * (half - 0.1), b.rng.s() * (half - 0.1));
        let s = b.rng.range(0.02, 0.055);
        let t = b.rng.range(0.7, 1.15);
        b.tinted(Vec3::splat(t));
        b.cube_r(
            Mat::Soil,
            Vec3::new(s * 1.3, s * 0.7, s),
            Vec3::new(x, earth(x, z), z),
            Quat::from_rotation_y(s * 90.0) * Quat::from_rotation_x(s * 40.0),
        );
    }
    // What grows, a kind to a row.
    let first = b.rng.pick(4);
    for i in 0..ROWS - 1 {
        let z = row_z(i);
        let kind = (first + i) % 4;
        let gap = [0.42, 0.13, 0.17, 0.32][kind];
        let n = ((2.0 * half - 0.5) / gap) as usize;
        for j in 0..n {
            // Here and there one was pulled for the pot.
            if b.rng.f() < 0.07 {
                continue;
            }
            let x = (j as f32 - (n - 1) as f32 * 0.5) * gap + b.rng.s() * 0.03;
            let at = Vec3::new(x, earth(x, z), z + b.rng.s() * 0.03);
            match kind {
                0 => {
                    let r = b.rng.range(0.1, 0.145);
                    cabbage(b, at, r, Vec3::new(0.85, 1.2, 0.95));
                }
                1 => {
                    // Carrot tops: a feathery tuft, the orange shoulder showing.
                    b.tinted(Vec3::new(0.78, 0.24, 0.035));
                    b.ball(Mat::Linen, 0.016, at, 6);
                    for _ in 0..7 {
                        let t = b.rng.range(0.8, 1.4);
                        b.tinted(Vec3::new(0.95, 1.25, 0.7) * t);
                        let up =
                            Vec3::new(b.rng.s() * 0.1, b.rng.range(0.12, 0.24), b.rng.s() * 0.1);
                        b.rod(Mat::Leaves, at, at + up, 0.0045, 3);
                        b.rod(
                            Mat::Leaves,
                            at + up * 0.55,
                            at + up * 0.8 + Vec3::new(b.rng.s(), 0.4, b.rng.s()) * 0.05,
                            0.004,
                            3,
                        );
                    }
                }
                2 => {
                    // Leeks: a white shank and a fan of blue-green straps.
                    b.tinted(Vec3::new(0.85, 0.88, 0.7));
                    b.post(Mat::Linen, 0.017, 0.016, 0.1, at - Vec3::Y * 0.02, 7);
                    let fan = b.rng.range(0.0, PI);
                    for s in [-1.0f32, 1.0, -0.6, 0.6] {
                        let a = if s > 0.0 { fan } else { fan + PI };
                        let t = b.rng.range(0.85, 1.15);
                        leaf(
                            b,
                            at + Vec3::Y * 0.07,
                            a,
                            0.24 * s.abs(),
                            0.05,
                            0.3,
                            Vec3::new(0.7, 1.05, 1.1) * t,
                        );
                    }
                }
                _ => {
                    // Lettuce, green or copper.
                    let tint = if first.is_multiple_of(2) {
                        Vec3::new(1.5, 1.7, 0.9)
                    } else {
                        Vec3::new(1.5, 0.75, 0.75)
                    };
                    for m in 0..10 {
                        let a = m as f32 * 2.4;
                        let inner = m < 4;
                        let (len, up) = if inner { (0.06, 0.13) } else { (0.13, 0.07) };
                        let t = b.rng.range(0.85, 1.2);
                        leaf(b, at, a, len, 0.11, up, tint * t);
                    }
                }
            }
        }
    }
    // Beans on wigwams of poles along the back... the last row, away from the lane.
    let z = row_z(ROWS - 1);
    for i in 0..4 {
        let x = (i as f32 - 1.5) * (half * 0.52);
        let top = Vec3::new(x, 1.75, z);
        for q in 0..4 {
            let a = FRAC_PI_2 * q as f32 + 0.6;
            let foot = Vec3::new(x + a.cos() * 0.26, 0.05, z + a.sin() * 0.24);
            let over = top + (top - foot) * 0.07;
            let t = b.rng.range(0.8, 1.2);
            b.tinted(Vec3::splat(t));
            b.rod(Mat::Bamboo, foot, over, 0.011, 5);
            // The vine winds up the pole, leaves all the way.
            for m in 0..17 {
                let t = 0.05 + 0.92 * m as f32 / 17.0;
                let at = foot.lerp(top, t);
                let a = m as f32 * 2.1 + q as f32;
                let tint = Vec3::new(0.95, 1.2, 0.75) * b.rng.range(0.8, 1.2);
                leaf(b, at, a, b.rng.range(0.09, 0.14), 0.1, 0.02, tint);
                if m % 6 == 3 {
                    b.tinted(Vec3::new(1.1, 0.9, 0.9));
                    b.ball(
                        Mat::FlowerRed,
                        0.012,
                        at + Vec3::new(a.cos() * 0.05, 0.03, a.sin() * 0.05),
                        5,
                    );
                }
            }
        }
        b.plain();
        b.add(Mat::Rope, &torus(0.03, 0.009, 8), top, Quat::IDENTITY);
    }
    wattle(b, half + 0.06);
    // A spade left standing at the corner of a row.
    let at = Vec3::new(
        half - 0.35,
        earth(half - 0.35, row_z(1)) - 0.08,
        row_z(1) + step * 0.5,
    );
    b.at(
        at,
        Quat::from_rotation_x(-0.1) * Quat::from_rotation_y(0.5),
        |b| {
            grain(b, 0.9, 1.1);
            b.rod(Mat::Planks, Vec3::Y * 0.22, Vec3::Y * 0.98, 0.016, 8);
            b.rod(
                Mat::Planks,
                Vec3::new(-0.055, 0.985, 0.0),
                Vec3::new(0.055, 0.985, 0.0),
                0.014,
                8,
            );
            b.plain();
            b.prism(
                Mat::Iron,
                &[
                    Vec2::new(-0.075, 0.0),
                    Vec2::new(0.075, 0.0),
                    Vec2::new(0.085, 0.26),
                    Vec2::new(-0.085, 0.26),
                ],
                0.01,
                Vec3::ZERO,
                Quat::IDENTITY,
            );
        },
    );
    b.solid(
        Mat::Soil,
        Vec3::new(2.0 * half, 0.1, 2.0 * half),
        Vec3::Y * 0.03,
        Quat::IDENTITY,
    );
    b.plain();
}

/// A low fence of rods woven round stakes, square, `half` from its middle to each side,
/// open for a stride in the middle of the front.
fn wattle(b: &mut Builder, half: f32) {
    let stakes = ((2.0 * half / 0.32).round() as usize).max(4);
    let gap = 2.0 * half / stakes as f32;
    for side in 0..4 {
        let turn = Quat::from_rotation_y(FRAC_PI_2 * side as f32);
        let door = |i: usize| side == 0 && (i as f32 * gap - half).abs() < 0.45;
        for i in 0..stakes {
            if door(i) {
                continue;
            }
            let x = i as f32 * gap - half;
            let t = b.rng.range(0.8, 1.2);
            b.tinted(Vec3::splat(t));
            let foot = turn * Vec3::new(x, -0.05, half);
            let up = Vec3::new(b.rng.s() * 0.02, b.rng.range(0.36, 0.44), b.rng.s() * 0.02);
            b.rod(Mat::Bark, foot, foot + up, 0.016, 6);
        }
        for r in 0..6 {
            let y = 0.05 + 0.05 * r as f32;
            for i in 0..stakes {
                if door(i) || door(i + 1) {
                    continue;
                }
                let weave = |i: usize| {
                    if (i + r).is_multiple_of(2) {
                        0.024
                    } else {
                        -0.024
                    }
                };
                let at = |i: usize| {
                    turn * Vec3::new(
                        i as f32 * gap - half,
                        y + 0.006 * ((i * 7 + r * 3) % 5) as f32,
                        half + weave(i),
                    )
                };
                let t = b.rng.range(0.75, 1.25);
                b.tinted(Vec3::new(t, t * 0.95, t * 0.9));
                b.rod(Mat::Wicker, at(i), at(i + 1), 0.013, 5);
            }
        }
    }
    b.plain();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{KitPiece, Style};

    /// Every letter of every way can be drawn.
    #[test]
    fn signposts_can_spell() {
        for c in WAYS.join("").chars().filter(|c| *c != ' ') {
            assert!(!strokes(c).is_empty(), "no letter {c}");
        }
    }

    /// Everything on a square stands on the ground in its place, and every stall of every
    /// trade stays cheap enough for a market of them.
    #[test]
    fn it_stands_on_the_ground_in_its_place() {
        for (key, room, most) in [
            ("stall", [1.5, 2.75, 1.3], 34_000),
            ("wares", [1.25, 0.6, 0.42], 20_000),
            ("barrel", [0.4, 0.95, 0.4], 4_000),
            ("crate", [0.42, 0.75, 0.42], 4_000),
            ("lamp", [0.7, 3.1, 0.35], 4_000),
            ("fountain", [2.35, 2.45, 2.35], 20_000),
            ("altar", [0.85, 1.5, 0.6], 16_000),
            ("signpost", [1.7, 2.8, 1.7], 8_000),
            ("brazier", [0.5, 1.9, 0.5], 9_000),
            ("plot", [2.1, 1.95, 2.1], 60_000),
        ] {
            for seed in [0, 1, 2, 3, 4, 31, 77] {
                let built = KitPiece::new(key, Style::Timber).seed(seed).build();
                let n = built.triangles();
                println!("{key} {seed}: {n} triangles");
                assert!((300..most).contains(&n), "{key} {seed}: {n} triangles");
                let mut low = f32::MAX;
                for (mat, _, mesh) in &built.meshes {
                    for v in &mesh.vertices {
                        let [x, y, z] = v.position;
                        low = low.min(y);
                        assert!(
                            x.abs() <= room[0] && y <= room[1] && z.abs() <= room[2],
                            "{key} {seed}: {mat:?} at {x} {y} {z}"
                        );
                    }
                }
                assert!((-0.12..0.03).contains(&low), "{key} {seed} stands at {low}");
            }
        }
    }
}
