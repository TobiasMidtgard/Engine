//! What makes a room somebody's, and a hall a lord's: shelves of jars, a dresser of plates,
//! an iron-bound chest, books, a woven rug, candles overhead and on a stand, banners, a rack
//! of arms and the high seat.
//!
//! Origins are the middle of the foot on the floor, backs toward -z. What hangs is put down
//! the same way, at the foot of its wall or on the floor under its hook, and hangs at the
//! height it should. `seed % 25` picks dyes, `seed / 25` what lies where.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::{cylinder, torus};

use super::home::{bowl, candle, cushion, grain, jug, lathe};
use super::landmarks::cloth;
use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;
use crate::pattern::{self, Art, heater};

const GLAZES: [Vec3; 5] = [
    Vec3::new(0.32, 0.4, 0.28),
    Vec3::new(0.5, 0.26, 0.11),
    Vec3::new(0.22, 0.3, 0.42),
    Vec3::new(0.75, 0.68, 0.52),
    Vec3::new(0.16, 0.12, 0.1),
];

/// The house whose hall this is: its field and its charge.
fn arms(p: &KitPiece) -> [Vec3; 2] {
    pattern::arms((p.seed % 25) as u8)
}

/// Which house that is, by number: what its pictures are drawn by.
fn house(p: &KitPiece) -> u8 {
    (p.seed % 25 % 6) as u8
}

// ------------------------------------------------------------------------------- goods

/// A squat jar with a cloth tied over its mouth, `h` tall.
fn jar(b: &mut Builder, at: Vec3, h: f32) {
    let glaze = GLAZES[b.rng.pick(GLAZES.len())] * b.rng.range(0.85, 1.15);
    b.tinted(glaze);
    let s = h;
    b.add(
        Mat::Ceramic,
        &lathe(
            &[
                [0.0, 0.0],
                [0.26 * s, 0.0],
                [0.34 * s, 0.12 * s],
                [0.38 * s, 0.4 * s],
                [0.35 * s, 0.68 * s],
                [0.24 * s, 0.8 * s],
                [0.24 * s, 0.86 * s],
            ],
            12,
        ),
        at,
        Quat::IDENTITY,
    );
    b.tinted(Vec3::new(0.7, 0.6, 0.42));
    b.add(
        Mat::Linen,
        &lathe(
            &[
                [0.33 * s, 0.74 * s],
                [0.265 * s, 0.85 * s],
                [0.265 * s, 0.93 * s],
                [0.0, 0.96 * s],
            ],
            12,
        ),
        at,
        Quat::IDENTITY,
    );
    b.plain();
    b.add(
        Mat::Rope,
        &torus(0.265 * s, 0.012 * s.max(0.4), 12),
        at + Vec3::Y * (0.86 * s),
        Quat::IDENTITY,
    );
}

/// A row of books standing on a shelf from `at` along +x for `long`, no taller than `most`;
/// some lean, some lie in a pile.
fn books(b: &mut Builder, at: Vec3, long: f32, most: f32, deep: f32) {
    let mut x = 0.0;
    while x < long - 0.03 {
        if b.rng.f() < 0.12 && long - x > 0.3 {
            // A pile lying down.
            let mut y = 0.0;
            for _ in 0..3 + b.rng.pick(3) {
                let t = b.rng.range(0.028, 0.05);
                if y + t > most {
                    break;
                }
                let turn = b.rng.s() * 0.14;
                let (w, d) = (b.rng.range(0.2, 0.25), deep * b.rng.range(0.7, 0.85));
                b.at(
                    at + Vec3::new(x + 0.14, y + t * 0.5, 0.0),
                    Quat::from_rotation_y(turn),
                    |b| book(b, Vec3::new(w, t, d), true),
                );
                y += t;
            }
            x += 0.3;
            continue;
        }
        let t = b.rng.range(0.022, 0.055).min(long - x);
        let h = most * b.rng.range(0.7, 0.96);
        let d = deep * b.rng.range(0.7, 0.92);
        let lean = if b.rng.f() < 0.12 { -0.16 } else { 0.0 };
        b.at(
            at + Vec3::new(x + t * 0.5, h * 0.5, (d - deep) * -0.5),
            Quat::from_rotation_z(lean),
            |b| book(b, Vec3::new(t, h, d), false),
        );
        x += t + if lean != 0.0 { 0.04 } else { 0.001 };
        if b.rng.f() < 0.06 {
            x += b.rng.range(0.05, 0.12);
        }
    }
}

/// A leather book, `size` over all, its spine at +z when it stands and its pages behind.
fn book(b: &mut Builder, size: Vec3, lying: bool) {
    let hide = [
        Vec3::new(0.2, 0.07, 0.035),
        Vec3::new(0.32, 0.05, 0.035),
        Vec3::new(0.05, 0.09, 0.14),
        Vec3::new(0.07, 0.11, 0.05),
        Vec3::new(0.32, 0.2, 0.08),
        Vec3::new(0.09, 0.06, 0.05),
    ][b.rng.pick(6)]
        * b.rng.range(0.8, 1.25);
    let (cover, pages) = (0.004, Vec3::new(0.78, 0.68, 0.48));
    // The thickness runs along x standing and along y lying.
    let thin = if lying { Vec3::Y } else { Vec3::X };
    let t = size.dot(thin);
    b.tinted(pages);
    let block = size
        - thin * (cover * 2.0)
        - Vec3::new(0.0, 0.0, 0.008)
        - if lying {
            Vec3::X * 0.008
        } else {
            Vec3::Y * 0.008
        };
    b.cube(Mat::Linen, block, Vec3::Z * -0.002);
    b.tinted(hide);
    for s in [-1.0f32, 1.0] {
        let board = size - thin * (t - cover);
        b.cube(Mat::Ceramic, board, thin * (s * (t - cover) * 0.5));
    }
    let spine = Vec3::new(size.x, size.y, cover);
    b.cube(Mat::Ceramic, spine, Vec3::Z * (size.z * 0.5));
    // Raised bands across the spine, one gilt.
    for (k, gilt) in [(0.25f32, false), (0.0, true), (-0.28, false)] {
        let (at, band) = if lying {
            (
                Vec3::X * (k * size.x),
                Vec3::new(0.007, size.y + 0.002, 0.007),
            )
        } else {
            (
                Vec3::Y * (k * size.y),
                Vec3::new(size.x + 0.002, 0.007, 0.007),
            )
        };
        if gilt {
            b.plain();
        } else {
            b.tinted(hide * 0.8);
        }
        b.cube(
            if gilt { Mat::Gilt } else { Mat::Ceramic },
            band,
            at + Vec3::Z * (size.z * 0.5),
        );
    }
    b.plain();
}

// ------------------------------------------------------------------------- shelf and dresser

/// A wall shelf on brackets, its back against the wall (-z): jars, bowls and a jug on two
/// boards, and herbs, a ladle and a pan hung from the pegs under them. Its origin is on the
/// wall at the lower board's height.
pub fn shelf(p: &KitPiece, b: &mut Builder) {
    b.at(Vec3::Y * SHELF_UP, Quat::IDENTITY, |b| boards(p, b));
}

/// How high the lower board of a shelf hangs: over a bench, under a tall man's reach.
const SHELF_UP: f32 = 1.3;

fn boards(p: &KitPiece, b: &mut Builder) {
    let w = p.size().x.max(0.6);
    let deep = 0.26;
    for y in [0.0f32, 0.38] {
        grain(b, 0.75, 1.05);
        b.bevel(
            Mat::Planks,
            Vec3::new(w, 0.028, deep),
            Vec3::new(0.0, y, deep * 0.5),
            Quat::IDENTITY,
        );
        for s in [-1.0f32, 1.0] {
            let x = s * (w * 0.5 - 0.12);
            grain(b, 0.95, 1.25);
            b.prism(
                Mat::Beam,
                &[
                    Vec2::new(0.0, -0.17),
                    Vec2::new(0.035, -0.17),
                    Vec2::new(0.19, -0.045),
                    Vec2::new(0.2, 0.0),
                    Vec2::new(0.0, 0.0),
                ],
                0.03,
                Vec3::new(x, y - 0.014, 0.0),
                Quat::from_rotation_y(-FRAC_PI_2),
            );
        }
    }
    // What stands on them.
    for (y, most) in [(0.014f32, 0.3f32), (0.394, 0.28)] {
        let mut x = -w * 0.5 + 0.1;
        while x < w * 0.5 - 0.08 {
            let at = Vec3::new(x, y, deep * b.rng.range(0.42, 0.58));
            match b.rng.pick(6) {
                0 => {
                    let turn = b.rng.range(0.0, TAU);
                    let glaze = GLAZES[b.rng.pick(4)];
                    jug(b, at, b.rng.range(0.18, 0.26), turn, glaze);
                    x += 0.23;
                }
                1 => {
                    let n = 2 + b.rng.pick(4);
                    let glaze = GLAZES[b.rng.pick(4)];
                    for i in 0..n {
                        bowl(
                            b,
                            at + Vec3::Y * (0.024 * i as f32),
                            0.085,
                            Mat::Ceramic,
                            glaze * (1.0 - 0.05 * i as f32),
                        );
                    }
                    x += 0.2;
                }
                2 => x += 0.12,
                _ => {
                    let h = most * b.rng.range(0.45, 0.8);
                    jar(b, at, h);
                    x += h * 0.76 + 0.035;
                }
            }
        }
    }
    // Pegs under the lower board.
    let n = ((w / 0.24) as usize).max(2);
    for i in 0..n {
        let x = (i as f32 - (n - 1) as f32 * 0.5) * 0.23;
        let peg = Vec3::new(x, -0.075, 0.03);
        grain(b, 1.0, 1.3);
        b.rod(
            Mat::Beam,
            peg - Vec3::Z * 0.03,
            peg + Vec3::Z * 0.05,
            0.008,
            6,
        );
        let hang = peg + Vec3::Z * 0.035;
        match i % 4 {
            0 => {
                // A bunch of herbs, heads down.
                for _ in 0..16 {
                    let t = b.rng.range(0.8, 1.5);
                    b.tinted(Vec3::new(1.0, 1.0, 0.75) * t);
                    let to = hang
                        + Vec3::new(
                            b.rng.s() * 0.06,
                            -b.rng.range(0.18, 0.28),
                            b.rng.s() * 0.03 + 0.02,
                        );
                    b.rod(Mat::Sedge, hang, to, 0.0032, 3);
                }
                b.plain();
                b.add(
                    Mat::Rope,
                    &torus(0.012, 0.005, 8),
                    hang - Vec3::Y * 0.035,
                    Quat::IDENTITY,
                );
            }
            1 => {
                // A ladle.
                b.plain();
                b.rod(Mat::Iron, hang, hang - Vec3::Y * 0.27, 0.0055, 6);
                b.at(
                    hang - Vec3::Y * 0.31 + Vec3::Z * 0.02,
                    Quat::from_rotation_x(0.5),
                    |b| bowl(b, Vec3::ZERO, 0.045, Mat::Iron, Vec3::ONE),
                );
            }
            2 => {
                // A pan, its black bottom to the room.
                b.plain();
                b.rod(Mat::Iron, hang, hang - Vec3::Y * 0.16, 0.008, 6);
                b.at(
                    hang - Vec3::new(0.0, 0.27, -0.012),
                    Quat::from_rotation_x(FRAC_PI_2),
                    |b| {
                        b.add(
                            Mat::Iron,
                            &lathe(
                                &[
                                    [0.115, -0.03],
                                    [0.12, -0.028],
                                    [0.1, 0.008],
                                    [0.09, 0.012],
                                    [0.0, 0.012],
                                ],
                                20,
                            ),
                            Vec3::ZERO,
                            Quat::IDENTITY,
                        )
                    },
                );
            }
            _ => {
                // Garlic on its plait.
                b.plain();
                b.rod(Mat::Rope, hang, hang - Vec3::Y * 0.24, 0.007, 5);
                for j in 0..8 {
                    let a = j as f32 * 2.2;
                    b.tinted(Vec3::new(0.95, 0.88, 0.8) * b.rng.range(0.85, 1.05));
                    b.add(
                        Mat::Linen,
                        &lathe(
                            &[
                                [0.0, -0.02],
                                [0.02, -0.013],
                                [0.022, 0.003],
                                [0.006, 0.022],
                                [0.0, 0.032],
                            ],
                            8,
                        ),
                        hang + Vec3::new(
                            a.cos() * 0.02,
                            -0.09 - 0.022 * j as f32,
                            a.sin() * 0.02 + 0.012,
                        ),
                        Quat::from_rotation_z(a.cos() * 0.5),
                    );
                }
            }
        }
    }
    b.plain();
}

/// A dresser: a cupboard with panelled doors, and over it open shelves with plates on edge,
/// jugs hung from hooks and bowls.
pub fn dresser(p: &KitPiece, b: &mut Builder) {
    let w = p.size().x.max(0.9);
    let (deep, top, high) = (0.46, 0.92, 1.95);
    let z = -0.23;
    // The cupboard's carcass, plinth and top.
    b.tinted(Vec3::splat(0.72));
    b.cube(
        Mat::Planks,
        Vec3::new(w - 0.03, top - 0.12, deep - 0.03),
        Vec3::new(0.0, 0.08 + (top - 0.12) * 0.5, z + deep * 0.5 - 0.012),
    );
    grain(b, 0.8, 0.95);
    b.bevel(
        Mat::Beam,
        Vec3::new(w, 0.09, deep),
        Vec3::new(0.0, 0.045, z + deep * 0.5),
        Quat::IDENTITY,
    );
    grain(b, 0.6, 0.72);
    b.soft(
        Mat::Planks,
        Vec3::new(w + 0.07, 0.04, deep + 0.05),
        0.012,
        Vec3::new(0.0, top - 0.02, z + deep * 0.5 + 0.01),
        Quat::IDENTITY,
    );
    // Doors: frame, sunk panel, strap hinges and a knob; a drawer over each.
    let n = ((w / 0.55).round() as usize).max(2);
    let bay = (w - 0.04) / n as f32;
    let face = z + deep - 0.004;
    for i in 0..n {
        let x = -(w - 0.04) * 0.5 + bay * (i as f32 + 0.5);
        let (lo, hi) = (0.11, 0.68);
        for (size, at) in [
            (
                Vec3::new(bay - 0.02, 0.07, 0.024),
                Vec3::new(x, hi - 0.035, face),
            ),
            (
                Vec3::new(bay - 0.02, 0.07, 0.024),
                Vec3::new(x, lo + 0.035, face),
            ),
            (
                Vec3::new(0.07, hi - lo - 0.14, 0.024),
                Vec3::new(x - bay * 0.5 + 0.045, (lo + hi) * 0.5, face),
            ),
            (
                Vec3::new(0.07, hi - lo - 0.14, 0.024),
                Vec3::new(x + bay * 0.5 - 0.045, (lo + hi) * 0.5, face),
            ),
            (Vec3::new(bay - 0.02, 0.14, 0.022), Vec3::new(x, 0.77, face)),
        ] {
            grain(b, 0.8, 1.0);
            b.bevel(Mat::Planks, size, at, Quat::IDENTITY);
        }
        grain(b, 0.62, 0.8);
        b.cube(
            Mat::Planks,
            Vec3::new(bay - 0.14, hi - lo - 0.12, 0.012),
            Vec3::new(x, (lo + hi) * 0.5, face - 0.002),
        );
        let hinge = if i % 2 == 0 { -1.0 } else { 1.0 };
        b.plain();
        for y in [lo + 0.05, hi - 0.05] {
            b.cube(
                Mat::Iron,
                Vec3::new(0.15, 0.018, 0.005),
                Vec3::new(x + hinge * (bay * 0.5 - 0.085), y, face + 0.014),
            );
        }
        for (dx, y) in [(-hinge * (bay * 0.5 - 0.045), 0.42), (0.0, 0.77)] {
            b.ball(Mat::Brass, 0.014, Vec3::new(x + dx, y, face + 0.024), 8);
        }
    }
    // The rack above: two cheeks, a boarded back, a cornice, two shelves.
    let rack = 0.24;
    for s in [-1.0f32, 1.0] {
        grain(b, 0.75, 0.95);
        b.bevel(
            Mat::Planks,
            Vec3::new(0.03, high - top, rack),
            Vec3::new(s * (w * 0.5 - 0.02), (high + top) * 0.5, z + rack * 0.5),
            Quat::IDENTITY,
        );
    }
    let boards = ((w / 0.16) as usize).max(4);
    for i in 0..boards {
        let bw = (w - 0.04) / boards as f32;
        grain(b, 0.6, 0.82);
        b.cube(
            Mat::Planks,
            Vec3::new(bw - 0.004, high - top, 0.014),
            Vec3::new(
                -(w - 0.04) * 0.5 + bw * (i as f32 + 0.5),
                (high + top) * 0.5,
                z + 0.008,
            ),
        );
    }
    grain(b, 0.8, 0.95);
    b.bevel(
        Mat::Beam,
        Vec3::new(w + 0.06, 0.07, rack + 0.05),
        Vec3::new(0.0, high + 0.02, z + rack * 0.5 + 0.02),
        Quat::IDENTITY,
    );
    for y in [1.3f32, 1.65] {
        grain(b, 0.75, 0.95);
        b.cube(
            Mat::Planks,
            Vec3::new(w - 0.05, 0.022, rack - 0.02),
            Vec3::new(0.0, y, z + rack * 0.5),
        );
        // A rail that keeps the plates from sliding.
        grain(b, 0.75, 0.95);
        b.cube(
            Mat::Planks,
            Vec3::new(w - 0.05, 0.016, 0.012),
            Vec3::new(0.0, y + 0.05, z + rack - 0.03),
        );
    }
    // Plates on edge, each with a ring of its glaze.
    let across = ((w - 0.1) / 0.215) as usize;
    for (row, y) in [1.311f32, 1.661].into_iter().enumerate() {
        for i in 0..across {
            if b.rng.f() < 0.1 {
                continue;
            }
            let x = (i as f32 - (across - 1) as f32 * 0.5) * 0.215;
            let r = if row == 0 { 0.1 } else { 0.092 };
            let glaze = GLAZES[(row + i * (1 + b.rng.pick(2))) % 4];
            b.at(
                Vec3::new(x, y + r, z + 0.055),
                Quat::from_rotation_x(FRAC_PI_2 - 0.2),
                |b| {
                    b.tinted(Vec3::new(0.86, 0.8, 0.66));
                    b.add(
                        Mat::Ceramic,
                        &lathe(&[[0.62 * r, 0.008], [0.6 * r, 0.004], [0.0, 0.004]], 20),
                        Vec3::ZERO,
                        Quat::IDENTITY,
                    );
                    b.tinted(glaze);
                    b.add(
                        Mat::Ceramic,
                        &lathe(
                            &[
                                [0.0, -0.004],
                                [0.6 * r, -0.004],
                                [r, 0.012],
                                [r, 0.016],
                                [0.62 * r, 0.008],
                            ],
                            20,
                        ),
                        Vec3::ZERO,
                        Quat::IDENTITY,
                    );
                },
            );
        }
    }
    // On the top: a jug, bowls, a candle, a cloth hanging over the edge.
    let on = |x: f32, back: f32| Vec3::new(x, top, z + back);
    jug(b, on(-w * 0.36, 0.2), 0.27, 0.7, GLAZES[b.rng.pick(4)]);
    for i in 0..4 {
        bowl(
            b,
            on(w * 0.32, 0.2) + Vec3::Y * (0.026 * i as f32),
            0.11,
            Mat::Planks,
            Vec3::splat(0.65 + 0.07 * i as f32),
        );
    }
    candle(b, on(w * 0.08, 0.16), 0.13);
    let k = b.rng.range(0.0, 9.0);
    let cloth_at = move |u: f32, v: f32| {
        let s = v * 0.52;
        let x = -w * 0.12 + (u - 0.5) * 0.26;
        let edge = deep + 0.032;
        let wave = 0.006 * (u * 17.0 + k).sin();
        if s < 0.24 {
            Vec3::new(x, top + 0.004, z + edge - 0.24 + s)
        } else {
            Vec3::new(
                x + 0.01 * (s - 0.24),
                top + 0.002 - (s - 0.24),
                z + edge + 0.004 + wave,
            )
        }
    };
    b.plain();
    b.add(
        Mat::Drawn(Art::Runner(house(p))),
        &cloth(10, 26, &cloth_at, &|_, _| Vec3::ONE),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    b.solid(
        Mat::Planks,
        Vec3::new(w, high, deep),
        Vec3::new(0.0, high * 0.5, z + deep * 0.5),
        Quat::IDENTITY,
    );
}

/// A bookcase: five shelves of books, some standing, some piled, a skull-white candle and a
/// few jars where there was room left.
pub fn bookcase(p: &KitPiece, b: &mut Builder) {
    let w = p.size().x.max(0.7);
    let (h, deep) = (2.15, 0.34);
    let z = -0.17;
    for s in [-1.0f32, 1.0] {
        grain(b, 0.85, 1.1);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.045, h, deep),
            Vec3::new(s * (w * 0.5 - 0.022), h * 0.5, z + deep * 0.5),
            Quat::IDENTITY,
        );
    }
    b.tinted(Vec3::splat(0.6));
    b.cube(
        Mat::Beam,
        Vec3::new(w - 0.05, h - 0.08, 0.016),
        Vec3::new(0.0, h * 0.5, z + 0.01),
    );
    for (y, t, out) in [(0.05f32, 0.1f32, 0.02f32), (h, 0.08, 0.05)] {
        grain(b, 0.85, 1.05);
        b.bevel(
            Mat::Beam,
            Vec3::new(w + out * 1.4, t, deep + out),
            Vec3::new(0.0, y, z + (deep + out) * 0.5),
            Quat::IDENTITY,
        );
    }
    let rows = 5;
    let step = (h - 0.16) / rows as f32;
    for r in 0..rows {
        let y = 0.1 + step * r as f32;
        if r > 0 {
            grain(b, 0.8, 1.05);
            b.bevel(
                Mat::Beam,
                Vec3::new(w - 0.08, 0.028, deep - 0.03),
                Vec3::new(0.0, y - 0.014, z + deep * 0.5),
                Quat::IDENTITY,
            );
        }
        let inside = w - 0.12;
        let left = -inside * 0.5;
        let front = z + deep - 0.03 - (deep - 0.07) * 0.5;
        let kept = b.rng.range(0.62, 1.0);
        books(
            b,
            Vec3::new(left, y, front),
            inside * kept,
            step - 0.07,
            deep - 0.07,
        );
        let mut x = left + inside * kept + 0.07;
        while x < inside * 0.5 - 0.05 {
            jar(b, Vec3::new(x, y, front), 0.17);
            x += 0.16;
        }
    }
    b.solid(
        Mat::Beam,
        Vec3::new(w, h, deep),
        Vec3::new(0.0, h * 0.5, z + deep * 0.5),
        Quat::IDENTITY,
    );
    b.plain();
}

// --------------------------------------------------------------------------------- chest

/// An oak chest with a rounded lid, bound in iron straps with a lock plate and ring handles.
pub fn chest(p: &KitPiece, b: &mut Builder) {
    let (w, h, d) = (p.size().x.max(0.6), 0.42, 0.52);
    for r in 0..3 {
        for s in [-1.0f32, 1.0] {
            grain(b, 0.62, 0.9);
            b.bevel(
                Mat::Planks,
                Vec3::new(w, 0.134, 0.03),
                Vec3::new(0.0, 0.04 + 0.067 + 0.14 * r as f32, s * (d * 0.5 - 0.015)),
                Quat::IDENTITY,
            );
            grain(b, 0.62, 0.9);
            b.bevel(
                Mat::Planks,
                Vec3::new(0.03, 0.134, d - 0.06),
                Vec3::new(s * (w * 0.5 - 0.015), 0.04 + 0.067 + 0.14 * r as f32, 0.0),
                Quat::IDENTITY,
            );
        }
    }
    b.tinted(Vec3::splat(0.3));
    b.cube(
        Mat::Planks,
        Vec3::new(w - 0.04, h, d - 0.04),
        Vec3::Y * (0.04 + h * 0.5),
    );
    for x in [-1.0f32, 1.0] {
        for z in [-1.0f32, 1.0] {
            grain(b, 0.8, 1.0);
            b.bevel(
                Mat::Beam,
                Vec3::new(0.1, 0.05, 0.1),
                Vec3::new(x * (w * 0.5 - 0.07), 0.025, z * (d * 0.5 - 0.07)),
                Quat::IDENTITY,
            );
        }
    }
    // The lid: staves over an arc.
    let (base, rise) = (0.04 + h + 0.004, 0.17);
    let arc = |t: f32| {
        let a = PI * t;
        Vec3::new(0.0, base + a.sin() * rise, -a.cos() * (d * 0.5 + 0.004))
    };
    const STAVES: usize = 8;
    for i in 0..STAVES {
        let (a, c) = (
            arc(i as f32 / STAVES as f32),
            arc((i + 1) as f32 / STAVES as f32),
        );
        let run = c - a;
        grain(b, 0.62, 0.9);
        b.cube_r(
            Mat::Planks,
            Vec3::new(w + 0.012, 0.024, run.length() + 0.004),
            (a + c) * 0.5 - run.cross(Vec3::X).normalize() * -0.01,
            Quat::from_rotation_x(-run.y.atan2(run.z)),
        );
    }
    for s in [-1.0f32, 1.0] {
        let end: Vec<Vec2> = (0..=10)
            .map(|i| arc(i as f32 / 10.0))
            .map(|p| Vec2::new(p.z, p.y))
            .collect();
        grain(b, 0.62, 0.8);
        // (Seen from +x, z runs to the left: the outline turned round.)
        let end: Vec<Vec2> = end.into_iter().rev().collect();
        b.prism(
            Mat::Planks,
            &end.iter()
                .map(|p| Vec2::new(-p.x, p.y))
                .rev()
                .collect::<Vec<_>>(),
            0.024,
            Vec3::X * (s * (w * 0.5 - 0.01)),
            Quat::from_rotation_y(FRAC_PI_2),
        );
    }
    // Straps over the lid and down both faces, studded.
    b.plain();
    for x in [-w * 0.34, 0.0, w * 0.34] {
        for i in 0..STAVES {
            let (a, c) = (
                arc(i as f32 / STAVES as f32),
                arc((i + 1) as f32 / STAVES as f32),
            );
            let run = c - a;
            let out = (Vec3::X.cross(run)).normalize() * -1.0;
            b.cube_r(
                Mat::Iron,
                Vec3::new(0.052, 0.006, run.length() + 0.006),
                Vec3::X * x + (a + c) * 0.5 + out * 0.024,
                Quat::from_rotation_x(-run.y.atan2(run.z)),
            );
            b.ball(
                Mat::Iron,
                0.009,
                Vec3::X * x + (a + c) * 0.5 + out * 0.028,
                6,
            );
        }
        for s in [-1.0f32, 1.0] {
            b.cube(
                Mat::Iron,
                Vec3::new(0.052, h - 0.01, 0.006),
                Vec3::new(x, 0.04 + h * 0.5, s * (d * 0.5 + 0.004)),
            );
            for k in 0..3 {
                b.ball(
                    Mat::Iron,
                    0.009,
                    Vec3::new(x, 0.1 + 0.14 * k as f32, s * (d * 0.5 + 0.008)),
                    6,
                );
            }
        }
    }
    for x in [-1.0f32, 1.0] {
        for z in [-1.0f32, 1.0] {
            b.cube(
                Mat::Iron,
                Vec3::new(0.03, h + 0.004, 0.03),
                Vec3::new(x * (w * 0.5 - 0.011), 0.04 + h * 0.5, z * (d * 0.5 - 0.011)),
            );
        }
        // Ring handles at the ends.
        b.add(
            Mat::Iron,
            &torus(0.05, 0.009, 14),
            Vec3::new(x * (w * 0.5 + 0.016), 0.27, 0.0),
            Quat::from_rotation_z(FRAC_PI_2 + x * 0.12),
        );
        b.ball(
            Mat::Iron,
            0.018,
            Vec3::new(x * (w * 0.5 + 0.004), 0.32, 0.0),
            8,
        );
    }
    // The lock.
    b.cube(
        Mat::Brass,
        Vec3::new(0.12, 0.13, 0.008),
        Vec3::new(0.0, 0.37, d * 0.5 + 0.01),
    );
    b.tinted(Vec3::splat(0.05));
    b.cube(
        Mat::Lead,
        Vec3::new(0.012, 0.035, 0.002),
        Vec3::new(0.0, 0.355, d * 0.5 + 0.0145),
    );
    b.plain();
    b.solid(
        Mat::Planks,
        Vec3::new(w, 0.6, d),
        Vec3::Y * 0.3,
        Quat::IDENTITY,
    );
}

// ----------------------------------------------------------------------------------- rug

/// A woven rug, `size` across: a border, a field of lozenges, a fringe at both ends, and a
/// corner that never lies quite flat.
pub fn rug(p: &KitPiece, b: &mut Builder) {
    let (w, d) = (p.size().x.max(0.8), p.size().z.max(0.6));
    let k = b.rng.range(0.0, 9.0);
    let lie = move |u: f32, v: f32| {
        let ripple = 0.004 * ((u * 7.0 + k).sin() + (v * 5.0 + k * 1.7).sin()).max(0.0);
        let curl = ((u + v - 1.72).max(0.0) * 0.22).powi(2) * 3.0;
        Vec3::new((u - 0.5) * w, 0.013 + ripple + curl, (v - 0.5) * d)
    };
    b.plain();
    b.add(
        Mat::Drawn(Art::Rug(house(p))),
        &cloth(30, 20, &lie, &|_, _| Vec3::ONE),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    for s in [-1.0f32, 1.0] {
        let n = (d / 0.026) as usize;
        for i in 0..n {
            let z = (i as f32 + 0.5) / n as f32 * d - d * 0.5;
            let from = Vec3::new(s * w * 0.5, 0.013, z);
            let to = Vec3::new(
                s * (w * 0.5 + b.rng.range(0.05, 0.075)),
                0.004,
                z + b.rng.s() * 0.014,
            );
            b.tinted(Vec3::new(0.7, 0.62, 0.46) * b.rng.range(0.85, 1.1));
            b.rod(Mat::Linen, from, to, 0.0035, 3);
        }
    }
    b.plain();
}

// -------------------------------------------------------------------------------- lights

/// An iron candle: a drip pan, the wax, its flame.
fn pan_candle(b: &mut Builder, at: Vec3, h: f32) {
    b.plain();
    b.add(
        Mat::Iron,
        &lathe(
            &[
                [0.0, -0.012],
                [0.035, -0.008],
                [0.05, 0.008],
                [0.046, 0.009],
                [0.03, -0.002],
                [0.0, -0.003],
            ],
            12,
        ),
        at,
        Quat::IDENTITY,
    );
    let h = h * b.rng.range(0.7, 1.1);
    b.tinted(Vec3::new(1.0, 0.95, 0.8));
    b.add(
        Mat::Linen,
        &lathe(
            &[
                [0.026, -0.002],
                [0.019, 0.008],
                [0.017, h],
                [0.0, h - 0.004],
            ],
            10,
        ),
        at,
        Quat::IDENTITY,
    );
    b.plain();
    b.add(
        Mat::Flame,
        &lathe(
            &[
                [0.0, 0.0],
                [0.007, 0.007],
                [0.009, 0.019],
                [0.005, 0.038],
                [0.0, 0.056],
            ],
            8,
        ),
        at + Vec3::Y * (h + 0.006),
        Quat::IDENTITY,
    );
}

/// A wheel of iron hung on chains with a ring of lit candles over the spot it stands on:
/// `size` is [width, how high the ceiling is, 0]. It hangs low enough to light the table and
/// high enough to walk under.
pub fn chandelier(p: &KitPiece, b: &mut Builder) {
    let up = p.size().y.max(2.6);
    b.at(Vec3::Y * up, Quat::IDENTITY, |b| {
        wheel(p, b, (up - 2.0).clamp(0.6, 3.0))
    });
}

fn wheel(p: &KitPiece, b: &mut Builder, down: f32) {
    let r = p.size().x.max(0.6) * 0.5;
    let y = -down;
    b.plain();
    b.add(
        Mat::Iron,
        &lathe(
            &[
                [0.0, -0.05],
                [0.02, -0.045],
                [0.055, -0.012],
                [0.06, 0.0],
                [0.0, 0.0],
            ],
            12,
        ),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    // The hub ring the chains meet in, then three chains down to the wheel.
    let hub = Vec3::Y * (-0.12 - down * 0.12);
    let chain = |b: &mut Builder, a: Vec3, c: Vec3| {
        let run = c - a;
        let n = (run.length() / 0.052).ceil().max(1.0) as usize;
        let to = Quat::from_rotation_arc(Vec3::Y, run.normalize());
        for i in 0..n {
            let at = a + run * ((i as f32 + 0.5) / n as f32);
            let turn = to
                * Quat::from_rotation_y(FRAC_PI_2 * (i % 2) as f32)
                * Quat::from_rotation_x(FRAC_PI_2);
            b.add(Mat::Iron, &torus(0.024, 0.006, 8), at, turn);
        }
    };
    chain(b, Vec3::Y * -0.045, hub);
    b.add(Mat::Iron, &torus(0.05, 0.01, 14), hub, Quat::IDENTITY);
    for i in 0..3 {
        let a = TAU * i as f32 / 3.0 + 0.3;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        chain(
            b,
            hub + out * 0.05,
            Vec3::Y * (y + 0.03) + out * (r - 0.015),
        );
    }
    // The wheel: a hoop on edge, spokes, a boss with a drop.
    let (t, tall) = (0.012, 0.055);
    b.add(
        Mat::Iron,
        &lathe(
            &[
                [r - t, -tall * 0.5],
                [r, -tall * 0.5],
                [r, tall * 0.5],
                [r - t, tall * 0.5],
                [r - t, -tall * 0.5],
            ],
            36,
        ),
        Vec3::Y * y,
        Quat::IDENTITY,
    );
    let n = ((r * TAU / 0.42).round() as usize).max(6);
    for i in 0..n {
        let a = TAU * i as f32 / n as f32;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        if i % 2 == 0 {
            b.beam(
                Mat::Iron,
                Vec3::Y * y,
                Vec3::Y * y + out * (r - 0.006),
                0.02,
                0.012,
            );
        }
        // Each candle stands out from the hoop on a short bracket.
        let foot = Vec3::Y * (y + 0.05) + out * (r + 0.055);
        b.rod(
            Mat::Iron,
            Vec3::Y * (y - 0.015) + out * r,
            foot - Vec3::Y * 0.01,
            0.008,
            6,
        );
        pan_candle(b, foot, 0.12);
    }
    b.add(
        Mat::Iron,
        &lathe(
            &[
                [0.0, -0.13],
                [0.012, -0.11],
                [0.02, -0.085],
                [0.01, -0.065],
                [0.045, -0.03],
                [0.05, 0.0],
                [0.035, 0.03],
                [0.0, 0.045],
            ],
            14,
        ),
        Vec3::Y * y,
        Quat::IDENTITY,
    );
}

/// A tall iron stand on three feet with five candles in a crown.
pub fn candle_stand(_p: &KitPiece, b: &mut Builder) {
    let h = 1.42;
    b.plain();
    for i in 0..3 {
        let a = TAU * i as f32 / 3.0 + 0.2;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let bow = |t: f32| out * (0.21 * (1.0 - t).powf(0.7)) + Vec3::Y * (0.02 + 0.2 * t * t);
        for k in 0..5 {
            b.rod(
                Mat::Iron,
                bow(k as f32 / 5.0),
                bow((k + 1) as f32 / 5.0),
                0.011,
                7,
            );
        }
        b.ball(Mat::Iron, 0.02, bow(0.0) + Vec3::Y * 0.001, 8);
    }
    b.add(
        Mat::Iron,
        &lathe(
            &[
                [0.0, 0.13],
                [0.012, 0.15],
                [0.014, 0.24],
                [0.03, 0.26],
                [0.014, 0.28],
                [0.012, 0.7],
                [0.026, 0.72],
                [0.034, 0.745],
                [0.026, 0.77],
                [0.012, 0.79],
                [0.012, h - 0.16],
                [0.028, h - 0.14],
                [0.012, h - 0.12],
                [0.011, h],
                [0.0, h],
            ],
            12,
        ),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    pan_candle(b, Vec3::Y * h, 0.2);
    for i in 0..4 {
        let a = FRAC_PI_2 * i as f32 + 0.4;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let arm = |t: f32| {
            let s = t * PI;
            out * (0.012 + 0.17 * t) + Vec3::Y * (h - 0.14 - 0.06 * s.sin() + 0.04 * t)
        };
        for k in 0..6 {
            b.rod(
                Mat::Iron,
                arm(k as f32 / 6.0),
                arm((k + 1) as f32 / 6.0),
                0.007,
                6,
            );
        }
        pan_candle(b, arm(1.0) + Vec3::Y * 0.012, 0.15);
    }
    b.solid(
        Mat::Iron,
        Vec3::new(0.2, h, 0.2),
        Vec3::Y * (h * 0.5),
        Quat::IDENTITY,
    );
}

// ------------------------------------------------------------------------- banner and arms

/// A heraldic banner on a pole against a wall, its foot cut in two tails that hang
/// [`TAILS`] over the floor: `size` is [width, length, 0]. `seed % 25` picks the arms.
pub fn banner(p: &KitPiece, b: &mut Builder) {
    let up = p.size().y.max(0.8) + TAILS;
    b.at(Vec3::Y * up, Quat::IDENTITY, |b| hung_banner(p, b));
}

const TAILS: f32 = 0.55;

fn hung_banner(p: &KitPiece, b: &mut Builder) {
    let size = p.size();
    let (w, long) = (size.x.max(0.4), size.y.max(0.8));
    let charge = arms(p)[1];
    let k = b.rng.range(0.0, 9.0);
    let z = 0.07;
    grain(b, 1.0, 1.3);
    b.rod(
        Mat::Beam,
        Vec3::new(-w * 0.5 - 0.1, 0.0, z),
        Vec3::new(w * 0.5 + 0.1, 0.0, z),
        0.018,
        8,
    );
    b.plain();
    for s in [-1.0f32, 1.0] {
        b.ball(
            Mat::Gilt,
            0.032,
            Vec3::new(s * (w * 0.5 + 0.12), 0.0, z),
            10,
        );
        b.rod(
            Mat::Iron,
            Vec3::new(s * w * 0.36, 0.03, 0.0),
            Vec3::new(s * w * 0.36, 0.01, z),
            0.008,
            6,
        );
        // Cord from both ends up to one nail.
        b.rope(
            Mat::Rope,
            Vec3::new(s * (w * 0.5 + 0.06), 0.015, z),
            Vec3::new(0.0, 0.2, 0.02),
            0.015,
            0.006,
        );
    }
    let hang = move |u: f32, v: f32| {
        let x = (u - 0.5) * w;
        // Two tails: the foot is cut up to a notch in the middle.
        let notch = 1.0 - 0.13 * (1.0 - ((u - 0.5).abs() * 2.0));
        let t = v * notch;
        let sway = (0.5 + 0.5 * t) * 0.02;
        let fold = sway * (u * 9.0 + k + t * 1.3).sin() + 0.01 * (u * 21.0 + k * 2.0).sin() * t;
        Vec3::new(x * (1.0 - 0.02 * t), -t * long, z + 0.022 + fold)
    };
    b.add(
        Mat::Drawn(Art::Banner(house(p))),
        &cloth(28, 24, &hang, &|_, _| Vec3::ONE),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    // Loops over the pole.
    b.tinted(charge);
    for i in 0..6 {
        let x = (i as f32 - 2.5) / 5.0 * w * 0.94;
        b.add(
            Mat::Linen,
            &torus(0.026, 0.008, 10),
            Vec3::new(x, -0.004, z),
            Quat::from_rotation_z(FRAC_PI_2),
        );
    }
    b.plain();
}

/// A rack of arms: three spears and a halberd upright in a rail, swords hung by their
/// guards, two painted shields leaning before them.
pub fn arms_rack(p: &KitPiece, b: &mut Builder) {
    let w = p.size().x.max(1.2);
    let z = -0.12;
    for s in [-1.0f32, 1.0] {
        grain(b, 0.9, 1.15);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.09, 1.5, 0.09),
            Vec3::new(s * (w * 0.5 - 0.05), 0.75, z),
            Quat::IDENTITY,
        );
        grain(b, 0.9, 1.15);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.1, 0.08, 0.46),
            Vec3::new(s * (w * 0.5 - 0.05), 0.04, z + 0.08),
            Quat::IDENTITY,
        );
        grain(b, 0.9, 1.15);
        b.beam(
            Mat::Beam,
            Vec3::new(s * (w * 0.5 - 0.05), 0.08, z + 0.27),
            Vec3::new(s * (w * 0.5 - 0.05), 0.46, z + 0.03),
            0.05,
            0.05,
        );
    }
    for (y, deep) in [(1.3f32, 0.12f32), (0.36, 0.14)] {
        grain(b, 0.8, 1.05);
        b.bevel(
            Mat::Planks,
            Vec3::new(w - 0.1, 0.05, deep),
            Vec3::new(0.0, y, z + 0.03),
            Quat::IDENTITY,
        );
    }
    // Pole arms.
    let poles = ((w * 0.5 / 0.17) as usize).clamp(3, 6);
    for i in 0..poles {
        let x = -w * 0.5 + 0.2 + 0.17 * i as f32;
        let lean = Quat::from_rotation_x(-0.03) * Quat::from_rotation_z(b.rng.s() * 0.02);
        let long = b.rng.range(2.05, 2.3);
        b.at(Vec3::new(x, 0.0, z + 0.07), lean, |b| {
            grain(b, 0.8, 1.2);
            b.rod(Mat::Planks, Vec3::Y * 0.01, Vec3::Y * long, 0.015, 8);
            b.tinted(Vec3::splat(2.4));
            if i == 1 {
                // A halberd: an axe blade, a hook and a spike.
                b.prism(
                    Mat::Lead,
                    &[
                        Vec2::new(0.01, 0.0),
                        Vec2::new(0.13, -0.045),
                        Vec2::new(0.165, 0.09),
                        Vec2::new(0.13, 0.215),
                        Vec2::new(0.01, 0.16),
                    ],
                    0.006,
                    Vec3::Y * (long - 0.22),
                    Quat::IDENTITY,
                );
                b.prism(
                    Mat::Lead,
                    &[
                        Vec2::new(-0.01, 0.1),
                        Vec2::new(-0.13, 0.03),
                        Vec2::new(-0.01, 0.04),
                    ],
                    0.006,
                    Vec3::Y * (long - 0.2),
                    Quat::IDENTITY,
                );
                b.add(
                    Mat::Lead,
                    &cylinder(0.013, 0.0, 0.3, 4),
                    Vec3::Y * (long + 0.13),
                    Quat::IDENTITY,
                );
            } else {
                b.prism(
                    Mat::Lead,
                    &[
                        Vec2::new(-0.013, 0.0),
                        Vec2::new(0.013, 0.0),
                        Vec2::new(0.034, 0.08),
                        Vec2::new(0.0, 0.25),
                        Vec2::new(-0.034, 0.08),
                    ],
                    0.007,
                    Vec3::Y * long,
                    Quat::IDENTITY,
                );
                b.add(
                    Mat::Lead,
                    &cylinder(0.019, 0.016, 0.1, 8),
                    Vec3::Y * (long - 0.02),
                    Quat::IDENTITY,
                );
            }
        });
    }
    // Swords in the rail, points down.
    let from = -w * 0.5 + 0.2 + 0.17 * poles as f32 + 0.03;
    let mut x = from;
    while x < w * 0.5 - 0.14 {
        let at = Vec3::new(x, 1.33, z + 0.045);
        b.at(at, Quat::from_rotation_z(b.rng.s() * 0.02), |b| {
            b.tinted(Vec3::splat(2.6));
            b.prism(
                Mat::Lead,
                &[
                    Vec2::new(-0.024, 0.0),
                    Vec2::new(-0.018, -0.72),
                    Vec2::new(0.0, -0.82),
                    Vec2::new(0.018, -0.72),
                    Vec2::new(0.024, 0.0),
                ],
                0.006,
                Vec3::ZERO,
                Quat::IDENTITY,
            );
            b.plain();
            b.bevel(
                Mat::Brass,
                Vec3::new(0.19, 0.022, 0.026),
                Vec3::Y * 0.01,
                Quat::IDENTITY,
            );
            b.tinted(Vec3::new(0.16, 0.07, 0.04));
            for k in 0..6 {
                b.add(
                    Mat::Ceramic,
                    &torus(0.0105, 0.0055, 8),
                    Vec3::Y * (0.034 + 0.018 * k as f32),
                    Quat::IDENTITY,
                );
            }
            b.plain();
            b.ball(Mat::Brass, 0.024, Vec3::Y * 0.155, 10);
        });
        x += 0.16;
    }
    // Shields leaning on the lower rail.
    for i in 0..2 {
        let whose = (house(p) + i * 2) % 6;
        let x = if i == 0 { w * 0.08 } else { w * 0.31 };
        let (sw, sh) = (0.46, 0.58);
        let shape = move |u: f32, v: f32| {
            // A heater shield: straight sides, then an arc to the point.
            let s = u * 2.0 - 1.0;
            let half = heater(v);
            Vec3::new(
                s * half * sw * 0.5,
                sh * (1.0 - v),
                0.045 * (1.0 - s * s * half * half),
            )
        };
        b.plain();
        b.at(
            Vec3::new(x, 0.005, z + 0.33 - 0.03 * i as f32),
            Quat::from_rotation_y(0.06 - 0.16 * i as f32) * Quat::from_rotation_x(-0.32),
            |b| {
                b.add(
                    Mat::Drawn(Art::Shield(whose)),
                    &cloth(14, 24, &shape, &|_, _| Vec3::ONE),
                    Vec3::ZERO,
                    Quat::IDENTITY,
                );
                b.add(
                    Mat::Brass,
                    &lathe(
                        &[[0.05, 0.0], [0.045, 0.012], [0.025, 0.026], [0.0, 0.03]],
                        14,
                    ),
                    Vec3::new(0.0, sh * 0.6, 0.044),
                    Quat::from_rotation_x(FRAC_PI_2),
                );
            },
        );
    }
    b.plain();
    b.solid(
        Mat::Beam,
        Vec3::new(w, 1.5, 0.36),
        Vec3::new(0.0, 0.75, 0.0),
        Quat::IDENTITY,
    );
}

// ------------------------------------------------------------------------------ the throne

/// The high seat: a carved oak chair with a tall pointed back, lions' feet and a cushion in
/// the lord's colour, on two steps under a carpet.
pub fn throne(p: &KitPiece, b: &mut Builder) {
    let [field, charge] = arms(p);
    // Two steps of dressed stone and the carpet that runs up them.
    for (w, d, y, h) in [(2.3f32, 1.9f32, 0.0f32, 0.16f32), (1.75, 1.45, 0.16, 0.16)] {
        let n = (w / 0.55).round() as usize;
        for i in 0..n {
            let t = b.rng.range(0.86, 1.04);
            b.tinted(Vec3::splat(t));
            let step = w / n as f32;
            b.bevel(
                Mat::Ashlar,
                Vec3::new(step - 0.006, h, d),
                Vec3::new(-w * 0.5 + step * (i as f32 + 0.5), y + h * 0.5, 0.1),
                Quat::IDENTITY,
            );
        }
        b.solid(
            Mat::Ashlar,
            Vec3::new(w, h, d),
            Vec3::new(0.0, y + h * 0.5, 0.1),
            Quat::IDENTITY,
        );
    }
    let seat = 0.32;
    let run = move |u: f32, v: f32| {
        let x = (u - 0.5) * 0.9;
        // Down over the steps' edges and out over the floor.
        let path = [
            (-0.35f32, seat + 0.008),
            (0.832, seat + 0.008),
            (0.836, 0.168),
            (1.056, 0.168),
            (1.06, 0.01),
            (1.55, 0.01),
        ];
        let total: f32 = path
            .windows(2)
            .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
            .sum();
        let mut s = v * total;
        for w in path.windows(2) {
            let len = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
            if s <= len {
                let t = s / len;
                return Vec3::new(
                    x,
                    w[0].1 + (w[1].1 - w[0].1) * t,
                    w[0].0 + (w[1].0 - w[0].0) * t,
                );
            }
            s -= len;
        }
        Vec3::new(x, 0.01, 1.55)
    };
    b.plain();
    b.add(
        Mat::Drawn(Art::Carpet(house(p))),
        &cloth(8, 72, &run, &|_, _| Vec3::ONE),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    b.at(Vec3::new(0.0, seat, -0.12), Quat::IDENTITY, |b| {
        let oak = |b: &mut Builder| grain(b, 0.85, 1.1);
        for x in [-0.36f32, 0.36] {
            // Back posts to their finials, front posts under the arms.
            oak(b);
            b.bevel(
                Mat::Beam,
                Vec3::new(0.095, 1.86, 0.095),
                Vec3::new(x, 0.93, -0.3),
                Quat::IDENTITY,
            );
            b.plain();
            b.add(
                Mat::Gilt,
                &lathe(
                    &[
                        [0.05, 0.0],
                        [0.055, 0.015],
                        [0.028, 0.035],
                        [0.052, 0.085],
                        [0.036, 0.135],
                        [0.012, 0.165],
                        [0.0, 0.2],
                    ],
                    12,
                ),
                Vec3::new(x, 1.86, -0.3),
                Quat::IDENTITY,
            );
            oak(b);
            b.add(
                Mat::Beam,
                &lathe(
                    &[
                        [0.0, 0.0],
                        [0.065, 0.0],
                        [0.075, 0.03],
                        [0.06, 0.08],
                        [0.036, 0.11],
                        [0.05, 0.16],
                        [0.05, 0.36],
                        [0.036, 0.42],
                        [0.052, 0.5],
                        [0.036, 0.58],
                        [0.045, 0.66],
                        [0.0, 0.67],
                    ],
                    14,
                ),
                Vec3::new(x, 0.0, 0.26),
                Quat::IDENTITY,
            );
            // The arm, ending in a scroll.
            oak(b);
            b.bevel(
                Mat::Beam,
                Vec3::new(0.1, 0.065, 0.62),
                Vec3::new(x, 0.7, 0.0),
                Quat::from_rotation_x(0.03),
            );
            b.add(
                Mat::Beam,
                &cylinder(0.055, 0.055, 0.11, 14),
                Vec3::new(x, 0.685, 0.32),
                Quat::from_rotation_z(FRAC_PI_2),
            );
            b.plain();
            b.add(
                Mat::Gilt,
                &cylinder(0.024, 0.024, 0.118, 10),
                Vec3::new(x, 0.685, 0.32),
                Quat::from_rotation_z(FRAC_PI_2),
            );
            // Panels under the arms.
            oak(b);
            b.cube(
                Mat::Planks,
                Vec3::new(0.022, 0.3, 0.5),
                Vec3::new(x, 0.52, -0.02),
            );
        }
        oak(b);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.78, 0.11, 0.66),
            Vec3::new(0.0, 0.42, -0.01),
            Quat::IDENTITY,
        );
        // The front board under the seat, carved with an arcade.
        oak(b);
        b.cube(
            Mat::Beam,
            Vec3::new(0.66, 0.3, 0.03),
            Vec3::new(0.0, 0.22, 0.26),
        );
        for i in 0..4 {
            let x = -0.24 + 0.16 * i as f32;
            b.tinted(Vec3::splat(0.45));
            b.cube(
                Mat::Beam,
                Vec3::new(0.1, 0.17, 0.004),
                Vec3::new(x, 0.18, 0.277),
            );
            b.add(
                Mat::Beam,
                &cylinder(0.05, 0.05, 0.004, 14),
                Vec3::new(x, 0.265, 0.277),
                Quat::from_rotation_x(FRAC_PI_2),
            );
        }
        // The back: boards up to a pointed gable, the lord's charge gilt on it.
        for i in 0..5 {
            let x = -0.248 + 0.124 * i as f32;
            let top = 1.72 + 0.34 * (1.0 - (x / 0.31).abs());
            grain(b, 0.6, 0.85);
            b.bevel(
                Mat::Planks,
                Vec3::new(0.12, top - 0.46, 0.04),
                Vec3::new(x, (top + 0.46) * 0.5, -0.31),
                Quat::IDENTITY,
            );
        }
        for s in [-1.0f32, 1.0] {
            oak(b);
            b.beam(
                Mat::Beam,
                Vec3::new(s * 0.35, 1.7, -0.3),
                Vec3::new(-s * 0.02, 2.13, -0.3),
                0.075,
                0.09,
            );
            // Crockets up the gable.
            b.plain();
            for k in 0..3 {
                let t = 0.2 + 0.27 * k as f32;
                b.ball(
                    Mat::Gilt,
                    0.026,
                    Vec3::new(s * (0.35 - 0.37 * t), 1.755 + 0.43 * t, -0.3),
                    8,
                );
            }
        }
        b.add(
            Mat::Gilt,
            &lathe(
                &[
                    [0.03, 0.0],
                    [0.05, 0.03],
                    [0.022, 0.06],
                    [0.045, 0.11],
                    [0.0, 0.22],
                ],
                12,
            ),
            Vec3::new(0.0, 2.15, -0.3),
            Quat::IDENTITY,
        );
        let hung = move |u: f32, v: f32| Vec3::new((u - 0.5) * 0.44, 1.62 - 0.86 * v, -0.286);
        b.add(
            Mat::Drawn(Art::Hanging(house(p))),
            &cloth(4, 8, &hung, &|_, _| Vec3::ONE),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
        // The cushion, tasselled.
        b.tinted(field * 1.4);
        b.add(
            Mat::Linen,
            &cushion(Vec3::new(0.6, 0.13, 0.54), 0.06, 0.008, 2.0, 12),
            Vec3::new(0.0, 0.53, 0.01),
            Quat::IDENTITY,
        );
        for x in [-0.28f32, 0.28] {
            b.tinted(charge);
            b.add(
                Mat::Linen,
                &lathe(
                    &[
                        [0.0, 0.0],
                        [0.02, 0.002],
                        [0.012, 0.055],
                        [0.017, 0.07],
                        [0.0, 0.085],
                    ],
                    8,
                ),
                Vec3::new(x, 0.42, 0.33),
                Quat::IDENTITY,
            );
        }
        b.plain();
        b.solid(
            Mat::Beam,
            Vec3::new(0.82, 1.9, 0.16),
            Vec3::new(0.0, 0.95, -0.31),
            Quat::IDENTITY,
        );
        b.solid(
            Mat::Beam,
            Vec3::new(0.82, 0.5, 0.66),
            Vec3::new(0.0, 0.25, 0.0),
            Quat::IDENTITY,
        );
    });
}

#[cfg(test)]
mod tests {
    use crate::{KitPiece, Style};

    /// Everything of a hall keeps to its place and stays cheap enough to furnish one with.
    #[test]
    fn it_keeps_to_its_place() {
        for (key, lo, hi, most) in [
            ("shelf", [-0.85, 0.85, -0.02], [0.85, 2.1, 0.32], 12_000),
            ("dresser", [-0.85, 0.0, -0.25], [0.85, 2.1, 0.4], 16_000),
            ("bookcase", [-0.75, 0.0, -0.2], [0.75, 2.3, 0.3], 14_000),
            ("chest", [-0.7, 0.0, -0.32], [0.7, 0.75, 0.32], 6_000),
            ("rug", [-1.4, 0.0, -1.0], [1.4, 0.12, 1.0], 8_000),
            ("chandelier", [-0.8, 1.7, -0.8], [0.8, 2.95, 0.8], 14_000),
            ("candle_stand", [-0.3, 0.0, -0.3], [0.3, 1.9, 0.3], 6_000),
            ("banner", [-0.72, 0.5, -0.02], [0.72, 3.05, 0.2], 6_000),
            ("arms_rack", [-1.0, 0.0, -0.25], [1.0, 2.7, 0.5], 16_000),
            ("throne", [-1.2, 0.0, -0.95], [1.2, 2.85, 1.6], 26_000),
        ] {
            for seed in [0, 1, 7, 28, 77] {
                let built = KitPiece::new(key, Style::Timber).seed(seed).build();
                let n = built.triangles();
                println!("{key} {seed}: {n} triangles");
                assert!((300..most).contains(&n), "{key} {seed}: {n} triangles");
                for (mat, _, mesh) in &built.meshes {
                    for v in &mesh.vertices {
                        let at = v.position;
                        let inside = (0..3).all(|i| at[i] >= lo[i] - 0.03 && at[i] <= hi[i] + 0.03);
                        assert!(inside, "{key} {seed}: {mat:?} at {at:?}");
                    }
                }
            }
        }
    }
}
