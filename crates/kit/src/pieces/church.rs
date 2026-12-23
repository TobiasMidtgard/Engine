//! A churchyard and a cloister: headstones in four kinds with the grass grown up round them, the
//! high cross on its steps, and the covered walk of an abbey round its garth.

use std::f32::consts::{FRAC_PI_2, PI};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::{cylinder, torus};

use super::home::grain;
use super::landmarks::cloth;
use super::roofs;
use super::walls;
use crate::build::Builder;
use crate::mats::Mat;
use crate::{KitPiece, Style};

/// The kinds of a grave: a round-headed stone, a cross, a slab on the ground, a wooden cross.
pub const GRAVE_CROSS: u32 = 1;
pub const GRAVE_SLAB: u32 = 2;
pub const GRAVE_WOOD: u32 = 3;
/// How wide a cloister's walk is between its wall and its columns, and how thick that wall.
const WALK: f32 = 3.0;
const WALL: f32 = 0.5;
/// How far a cloister's floor goes down into the ground.
const DOWN: f32 = 1.2;

/// Stone that has stood in the rain for a hundred years: a grey of its own, `t` bright.
fn old_stone(b: &mut Builder, t: f32) {
    let t = t * b.rng.range(0.88, 1.1);
    let green = b.rng.f() * 0.07;
    b.tinted(Vec3::new(t * (1.0 - green), t, t * (0.95 - green)));
}

/// Cushions of moss on whatever is at `at`, within `wide`.
fn moss(b: &mut Builder, at: Vec3, wide: Vec3, n: usize) {
    for _ in 0..n {
        let p = at + Vec3::new(b.rng.s() * wide.x, b.rng.s() * wide.y, b.rng.s() * wide.z);
        let s = b.rng.range(0.03, 0.085);
        let t = b.rng.range(0.6, 1.1);
        b.tinted(Vec3::new(t, t * 1.02, t * 0.8));
        b.soft(
            Mat::Moss,
            Vec3::new(s * 1.6, s * 0.45, s * 1.2),
            s * 0.2,
            p,
            Quat::from_rotation_y(b.rng.f() * PI),
        );
    }
    b.plain();
}

/// A grave, its head at -z: the stone and the low mound before it.
pub fn gravestone(p: &KitPiece, b: &mut Builder) {
    let kind = p.flags & 3;
    let k = b.rng.range(0.0, 20.0);
    let head = -0.78f32;
    let lean =
        Quat::from_rotation_x(b.rng.range(-0.05, 0.11)) * Quat::from_rotation_z(b.rng.s() * 0.07);
    if kind != GRAVE_SLAB {
        // The mound, long since sunk and grown over.
        let mound = move |u: f32, v: f32| {
            let (x, z) = ((u * 2.0 - 1.0) * 0.5, (v * 2.0 - 1.0) * 0.98 + 0.28);
            let up = (1.0 - (u * 2.0 - 1.0).powi(4)) * (1.0 - (v * 2.0 - 1.0).powi(6));
            let y = 0.13 * up + 0.02 * (x * 13.0 + k).sin() * (z * 9.0).cos() * up - 0.02;
            Vec3::new(x, y, z)
        };
        b.tinted(Vec3::new(0.72, 0.86, 0.5));
        b.add(
            Mat::Moss,
            &cloth(8, 14, &mound, &|u, v| {
                Vec3::splat(0.75 + 0.2 * ((u * 11.0 + k).sin() * (v * 23.0).cos()))
            }),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
        // Tufts nobody cuts, thickest at the foot of the stone.
        for i in 0..64 {
            let by_stone = i % 3 == 0;
            let foot = if by_stone {
                Vec3::new(b.rng.s() * 0.42, 0.0, head + b.rng.s() * 0.14)
            } else {
                Vec3::new(b.rng.s() * 0.52, 0.04, b.rng.range(-0.7, 1.25))
            };
            let tall = b.rng.range(0.09, if by_stone { 0.3 } else { 0.2 });
            let bow = Vec3::new(b.rng.s(), 0.0, b.rng.s()) * tall * 0.45;
            let t = b.rng.range(0.7, 1.2);
            b.tinted(Vec3::new(0.62, 0.8, 0.34) * t);
            b.beam(Mat::Sedge, foot, foot + Vec3::Y * tall + bow, 0.012, 0.004);
        }
    }
    b.at(Vec3::new(0.0, 0.0, head), lean, |b| match kind {
        GRAVE_CROSS => {
            // A squat cross with a ring, cut from one block.
            old_stone(b, 0.8);
            b.bevel(
                Mat::Limestone,
                Vec3::new(0.52, 0.42, 0.3),
                Vec3::new(0.0, 0.05, 0.0),
                Quat::IDENTITY,
            );
            old_stone(b, 0.86);
            b.bevel(
                Mat::Limestone,
                Vec3::new(0.19, 1.05, 0.14),
                Vec3::new(0.0, 0.72, 0.0),
                Quat::IDENTITY,
            );
            b.bevel(
                Mat::Limestone,
                Vec3::new(0.66, 0.18, 0.136),
                Vec3::new(0.0, 0.92, 0.0),
                Quat::IDENTITY,
            );
            b.add(
                Mat::Limestone,
                &torus(0.215, 0.045, 24),
                Vec3::new(0.0, 0.92, 0.0),
                Quat::from_rotation_x(FRAC_PI_2),
            );
            moss(
                b,
                Vec3::new(0.0, 0.28, 0.02),
                Vec3::new(0.24, 0.02, 0.13),
                6,
            );
            moss(b, Vec3::new(0.0, 1.02, 0.0), Vec3::new(0.3, 0.005, 0.05), 3);
        }
        GRAVE_WOOD => {
            grain(b, 0.45, 0.62);
            b.bevel(
                Mat::Beam,
                Vec3::new(0.1, 1.15, 0.06),
                Vec3::new(0.0, 0.48, 0.0),
                Quat::IDENTITY,
            );
            grain(b, 0.45, 0.62);
            b.bevel(
                Mat::Beam,
                Vec3::new(0.54, 0.1, 0.045),
                Vec3::new(0.0, 0.78, 0.045),
                Quat::from_rotation_z(b.rng.s() * 0.07),
            );
            // Two boards for a roof, to keep the rain off the name.
            for e in [-1.0f32, 1.0] {
                grain(b, 0.4, 0.55);
                b.bevel(
                    Mat::Planks,
                    Vec3::new(0.38, 0.022, 0.15),
                    Vec3::new(e * 0.15, 1.03, 0.02),
                    Quat::from_rotation_z(-e * 0.62),
                );
            }
            // A wreath gone brown.
            b.tinted(Vec3::new(0.62, 0.5, 0.26));
            b.add(
                Mat::Leaves,
                &torus(0.12, 0.028, 14),
                Vec3::new(0.0, 0.76, 0.08),
                Quat::from_rotation_x(FRAC_PI_2 - 0.15),
            );
        }
        GRAVE_SLAB => {}
        _ => {
            // A round-headed stone, shouldered, a sunk panel and the lines of its verse.
            let (w, h) = (0.33f32, 0.72f32);
            let mut out = vec![Vec2::new(-w, -0.3), Vec2::new(w, -0.3), Vec2::new(w, h)];
            for i in 0..=10 {
                let a = PI * i as f32 / 10.0;
                out.push(Vec2::new(a.cos() * (w - 0.05), h + 0.03 + a.sin() * 0.27));
            }
            out.push(Vec2::new(-w, h));
            old_stone(b, 0.82);
            b.prism(Mat::Limestone, &out, 0.13, Vec3::ZERO, Quat::IDENTITY);
            old_stone(b, 0.6);
            let inner: Vec<Vec2> = out
                .iter()
                .map(|p| Vec2::new(p.x * 0.8, (p.y - 0.36) * 0.8 + 0.42))
                .collect();
            b.prism(
                Mat::Limestone,
                &inner,
                0.012,
                Vec3::new(0.0, 0.0, 0.064),
                Quat::IDENTITY,
            );
            for i in 0..6 {
                let y = 0.66 - i as f32 * 0.085;
                let half = 0.2 * b.rng.range(0.62, 1.0);
                b.tinted(Vec3::splat(0.3));
                b.cube(
                    Mat::Limestone,
                    Vec3::new(half * 2.0, 0.02, 0.006),
                    Vec3::new(b.rng.s() * 0.01, y, 0.071),
                );
            }
            // A little cross over them.
            for size in [Vec3::new(0.024, 0.13, 0.008), Vec3::new(0.09, 0.024, 0.008)] {
                b.cube(Mat::Limestone, size, Vec3::new(0.0, 0.8, 0.071));
            }
            moss(
                b,
                Vec3::new(0.0, h + 0.27, 0.0),
                Vec3::new(0.12, 0.01, 0.04),
                4,
            );
            moss(b, Vec3::new(0.0, 0.1, 0.07), Vec3::new(0.3, 0.08, 0.005), 6);
        }
    });
    if kind == GRAVE_SLAB {
        // A ledger stone on a low kerb, a cross cut along it, one corner sunk.
        let sunk =
            Quat::from_rotation_z(b.rng.s() * 0.035) * Quat::from_rotation_x(b.rng.s() * 0.025);
        b.at(Vec3::new(0.0, 0.0, 0.2), sunk, |b| {
            old_stone(b, 0.62);
            b.bevel(
                Mat::Footing,
                Vec3::new(0.98, 0.42, 2.02),
                Vec3::new(0.0, 0.0, 0.0),
                Quat::IDENTITY,
            );
            old_stone(b, 0.86);
            b.bevel(
                Mat::Limestone,
                Vec3::new(1.06, 0.12, 2.1),
                Vec3::new(0.0, 0.27, 0.0),
                Quat::IDENTITY,
            );
            b.tinted(Vec3::splat(0.5));
            b.cube(
                Mat::Limestone,
                Vec3::new(0.07, 0.01, 1.4),
                Vec3::new(0.0, 0.331, 0.05),
            );
            b.cube(
                Mat::Limestone,
                Vec3::new(0.5, 0.01, 0.07),
                Vec3::new(0.0, 0.331, -0.35),
            );
            moss(b, Vec3::new(0.0, 0.33, 0.0), Vec3::new(0.48, 0.0, 1.0), 16);
        });
        b.solid(
            Mat::Stone,
            Vec3::new(1.06, 0.34, 2.1),
            Vec3::new(0.0, 0.17, 0.2),
            Quat::IDENTITY,
        );
    } else {
        b.solid(
            Mat::Stone,
            Vec3::new(0.6, 1.0, 0.16),
            Vec3::new(0.0, 0.5, head),
            lean,
        );
    }
    b.plain();
}

/// The high cross: a tall wheel-headed cross on three steps worn hollow, carved in panels.
pub fn high_cross(p: &KitPiece, b: &mut Builder) {
    let h = p.size().y.max(2.6);
    let mut y = -0.5;
    for (i, half) in [1.15f32, 0.82, 0.52].into_iter().enumerate() {
        let tall = if i == 0 { 0.72 } else { 0.24 };
        // Each step of four long stones, their joints open.
        for side in 0..4 {
            let turn = Quat::from_rotation_y(FRAC_PI_2 * side as f32);
            old_stone(b, 0.74);
            let long = half * 2.0 - 0.36;
            b.bevel(
                Mat::Footing,
                Vec3::new(long, tall, 0.38),
                turn * Vec3::new(-0.18, y + tall * 0.5, half - 0.19),
                turn * Quat::from_rotation_x(b.rng.s() * 0.012),
            );
        }
        b.plain();
        b.cube(
            Mat::Footing,
            Vec3::new(half * 2.0 - 0.7, tall - 0.03, half * 2.0 - 0.7),
            Vec3::Y * (y + tall * 0.5 - 0.02),
        );
        b.solid(
            Mat::Stone,
            Vec3::new(half * 2.0, tall, half * 2.0),
            Vec3::Y * (y + tall * 0.5),
            Quat::IDENTITY,
        );
        y += tall;
        moss(
            b,
            Vec3::Y * (y + 0.005),
            Vec3::new(half * 0.95, 0.0, half * 0.95),
            if i == 0 { 26 } else { 10 },
        );
    }
    // The shaft tapers; panels are sunk into its faces, each with a knot of its own.
    let (foot, head) = (y, h - 0.62);
    let shaft = head - foot;
    old_stone(b, 0.9);
    b.add(
        Mat::Limestone,
        &cylinder(0.24, 0.175, shaft + 0.02, 4),
        Vec3::Y * (foot + shaft * 0.5),
        Quat::from_rotation_y(FRAC_PI_2 * 0.5),
    );
    for face in 0..4 {
        let turn = Quat::from_rotation_y(FRAC_PI_2 * face as f32);
        for i in 0..4 {
            let t = (i as f32 + 0.5) / 4.0;
            let wide = 0.21 - 0.05 * t;
            let y = foot + shaft * t;
            let out = 0.171 - 0.046 * t;
            b.tinted(Vec3::splat(0.55));
            let tilt = turn * Quat::from_rotation_x(-0.046 / shaft);
            b.cube_r(
                Mat::Limestone,
                Vec3::new(wide, shaft * 0.21, 0.012),
                turn * Vec3::new(0.0, y, out - 0.003),
                tilt,
            );
            old_stone(b, 1.0);
            for (r, dy) in [(0.055f32, 0.05f32), (0.055, -0.05), (0.035, 0.0)] {
                b.add(
                    Mat::Limestone,
                    &torus(r * wide / 0.2, 0.011, 14),
                    turn * Vec3::new(0.0, y + dy, out + 0.004),
                    tilt * Quat::from_rotation_x(FRAC_PI_2),
                );
            }
        }
    }
    let middle = Vec3::Y * head;
    old_stone(b, 0.92);
    b.bevel(
        Mat::Limestone,
        Vec3::new(0.27, 1.16, 0.2),
        middle + Vec3::Y * 0.06,
        Quat::IDENTITY,
    );
    b.bevel(
        Mat::Limestone,
        Vec3::new(1.12, 0.25, 0.196),
        middle,
        Quat::IDENTITY,
    );
    b.add(
        Mat::Limestone,
        &torus(0.38, 0.062, 32),
        middle,
        Quat::from_rotation_x(FRAC_PI_2),
    );
    for z in [-1.0f32, 1.0] {
        b.add(
            Mat::Limestone,
            &cylinder(0.1, 0.07, 0.05, 14),
            middle + Vec3::Z * z * 0.115,
            Quat::from_rotation_x(z * FRAC_PI_2),
        );
    }
    b.plain();
    b.solid(
        Mat::Stone,
        Vec3::new(0.34, h - foot, 0.34),
        Vec3::Y * (h + foot) * 0.5,
        Quat::IDENTITY,
    );
    moss(b, middle + Vec3::Y * 0.13, Vec3::new(0.5, 0.0, 0.07), 5);
}

/// One bay of the arcade between column middles `wide` apart: the wall over a round arch, from
/// where it springs up to `top`, `thick` deep, its middle at x = 0.
fn arch_bay(b: &mut Builder, wide: f32, spring: f32, top: f32, thick: f32) {
    const N: usize = 10;
    let r = wide * 0.5 - 0.13;
    let under = |x: f32| spring + (r * r - x * x).max(0.0).sqrt();
    let mut xs = vec![-wide * 0.5];
    xs.extend((0..=N).map(|i| -(PI * i as f32 / N as f32).cos() * r));
    xs.push(wide * 0.5);
    for w in xs.windows(2) {
        let (a, c) = (w[0], w[1]);
        if c - a < 1e-3 {
            continue;
        }
        b.prism(
            Mat::Limestone,
            &[
                Vec2::new(a, under(a)),
                Vec2::new(c, under(c)),
                Vec2::new(c, top),
                Vec2::new(a, top),
            ],
            thick,
            Vec3::ZERO,
            Quat::IDENTITY,
        );
    }
    // The arch stones stand a thumb proud on both faces.
    let stones = 9;
    for i in 0..stones {
        let a = PI * (i as f32 + 0.5) / stones as f32;
        let at = Vec3::new(-a.cos() * (r + 0.07), spring + a.sin() * (r + 0.07), 0.0);
        let t = b.rng.range(0.8, 1.0);
        b.tinted(Vec3::new(t, t * 0.98, t * 0.94));
        b.bevel(
            Mat::Limestone,
            Vec3::new(PI * (r + 0.07) / stones as f32 - 0.01, 0.15, thick + 0.05),
            at,
            Quat::from_rotation_z(FRAC_PI_2 - a),
        );
    }
    b.plain();
}

/// A column with its base and cushion capital, from `y` up `tall`.
fn column(b: &mut Builder, at: Vec3, tall: f32) {
    let t = b.rng.range(0.84, 1.0);
    b.tinted(Vec3::new(t, t * 0.98, t * 0.94));
    b.bevel(
        Mat::Limestone,
        Vec3::new(0.3, 0.09, 0.3),
        at + Vec3::Y * 0.045,
        Quat::IDENTITY,
    );
    b.add(
        Mat::Limestone,
        &torus(0.105, 0.032, 14),
        at + Vec3::Y * 0.12,
        Quat::IDENTITY,
    );
    b.post(
        Mat::Limestone,
        0.092,
        0.086,
        tall - 0.34,
        at + Vec3::Y * 0.1,
        12,
    );
    b.post(
        Mat::Limestone,
        0.09,
        0.17,
        0.16,
        at + Vec3::Y * (tall - 0.25),
        12,
    );
    b.bevel(
        Mat::Limestone,
        Vec3::new(0.34, 0.09, 0.36),
        at + Vec3::Y * (tall - 0.045),
        Quat::IDENTITY,
    );
    b.plain();
}

/// The covered walk of an abbey: a stone wall round a square, a door in the middle of each
/// side, a walk paved with flags inside it, and an arcade of round arches on slim columns that
/// looks onto the garth. Its roof leans in on all four sides.
pub fn cloister(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let cells = |x: f32| (x / 4.0).round().max(4.0) * 4.0;
    let (w, d) = (cells(s.x), cells(s.z));
    let h = s.y.max(4.4);
    let eave = 3.02f32;
    let (sill, spring) = (0.62f32, 2.0f32);
    let slope = (h - 0.25 - eave).atan2(WALK + WALL * 0.5);
    for side in 0..4 {
        let turn = Quat::from_rotation_y(FRAC_PI_2 * side as f32);
        // In this side's own frame: x along it, +z out.
        let (half, out) = if side % 2 == 0 {
            (w * 0.5, d * 0.5)
        } else {
            (d * 0.5, w * 0.5)
        };
        let inner = out - WALL - WALK;
        let run = half - WALL - WALK;
        b.at(Vec3::ZERO, turn, |b| {
            // The wall, of the kit's own rubble stone, an arched door in the middle.
            let n = (half * 2.0 / 4.0).round() as i32;
            let door = n / 2;
            for i in 0..n {
                let x = -half + 4.0 * (i as f32 + 0.5);
                let key = if i == door { "arch" } else { "wall" };
                let piece = KitPiece::new(key, Style::Stone)
                    .sized([4.0, h, WALL])
                    .seed(p.seed.wrapping_add(25 * (i as u32 + 7 * side as u32)));
                b.at(Vec3::new(x, 0.0, out - WALL * 0.5), Quat::IDENTITY, |b| {
                    walls::wall(&piece, b);
                });
            }
            b.plain();
            // Its foot goes on into the ground.
            b.wall(
                Mat::Footing,
                Vec3::new(half * 2.0 + 0.1, DOWN + 0.1, WALL + 0.1),
                Vec3::new(0.0, -DOWN * 0.5 + 0.05, out - WALL * 0.5),
            );
            // The coping.
            let long = half * 2.0 + 0.16;
            let copes = (long / 0.9).round() as usize;
            for i in 0..copes {
                let each = long / copes as f32;
                old_stone(b, 0.78);
                b.bevel(
                    Mat::Limestone,
                    Vec3::new(each - 0.012, 0.13, WALL + 0.2),
                    Vec3::new(
                        -long * 0.5 + each * (i as f32 + 0.5),
                        h + 0.065,
                        out - WALL * 0.5,
                    ),
                    Quat::from_rotation_x(b.rng.s() * 0.01),
                );
            }
            // Flags of the walk, uneven under many feet.
            let mut z = inner - 0.24;
            while z < out - WALL - 0.05 {
                let deep = b.rng.range(0.55, 0.85).min(out - WALL - z);
                // (The corners belong to the sides along x.)
                let reach = if side % 2 == 0 {
                    half - WALL
                } else {
                    run + 0.24
                };
                let mut x = -reach;
                while x < reach - 0.05 {
                    let long = b.rng.range(0.6, 1.2).min(reach - x);
                    old_stone(b, 0.7);
                    b.bevel(
                        Mat::Footing,
                        Vec3::new(long - 0.014, 0.12, deep - 0.014),
                        Vec3::new(x + long * 0.5, 0.06 + b.rng.s() * 0.006, z + deep * 0.5),
                        Quat::from_rotation_z(b.rng.s() * 0.004),
                    );
                    x += long;
                }
                z += deep;
            }
            b.plain();
            b.wall(
                Mat::Footing,
                Vec3::new((half - WALL) * 2.0, DOWN + 0.04, WALK + 0.24),
                Vec3::new(0.0, -DOWN * 0.5 + 0.02, inner + WALK * 0.5 - 0.12),
            );
            b.solid(
                Mat::Stone,
                Vec3::new((half - WALL) * 2.0, 0.12, WALK + 0.24),
                Vec3::new(0.0, 0.06, inner + WALK * 0.5 - 0.12),
                Quat::IDENTITY,
            );
            // The arcade: an odd number of bays, the middle one open to the garth.
            let bays = (((run * 2.0 - 0.5) / 1.62).round() as i32 | 1).max(3);
            let wide = (run * 2.0 - 0.5) / bays as f32;
            for i in 0..bays {
                let x = (i - bays / 2) as f32 * wide;
                b.at(Vec3::new(x, 0.0, inner), Quat::IDENTITY, |b| {
                    arch_bay(b, wide, spring, eave - 0.2, 0.3)
                });
                let way = i == bays / 2;
                if i > 0 {
                    // (A pair of columns stands either side of the way through.)
                    let low = way || i == bays / 2 + 1;
                    let from = if low { 0.12 } else { sill };
                    column(b, Vec3::new(x - wide * 0.5, from, inner), spring - from);
                }
                if way {
                    continue;
                }
                old_stone(b, 0.8);
                b.bevel(
                    Mat::Limestone,
                    Vec3::new(wide + 0.02, sill - 0.12, 0.3),
                    Vec3::new(x, 0.12 + (sill - 0.12) * 0.5 - 0.04, inner),
                    Quat::IDENTITY,
                );
                old_stone(b, 0.92);
                b.bevel(
                    Mat::Limestone,
                    Vec3::new(wide - 0.01, 0.09, 0.42),
                    Vec3::new(x, sill - 0.045, inner),
                    Quat::IDENTITY,
                );
                b.plain();
                b.solid(
                    Mat::Stone,
                    Vec3::new(wide, sill, 0.4),
                    Vec3::new(x, sill * 0.5, inner),
                    Quat::IDENTITY,
                );
            }
            b.solid(
                Mat::Stone,
                Vec3::new(run * 2.0, 0.4, 0.3),
                Vec3::new(0.0, eave - 0.3, inner),
                Quat::IDENTITY,
            );
            // A pier at the corner.
            old_stone(b, 0.86);
            b.bevel(
                Mat::Limestone,
                Vec3::new(0.52, eave - 0.2, 0.52),
                Vec3::new(run, (eave - 0.2) * 0.5, inner),
                Quat::IDENTITY,
            );
            old_stone(b, 0.95);
            b.bevel(
                Mat::Limestone,
                Vec3::new(0.62, 0.12, 0.62),
                Vec3::new(run, spring, inner),
                Quat::IDENTITY,
            );
            b.plain();
            b.solid(
                Mat::Stone,
                Vec3::new(0.52, eave, 0.52),
                Vec3::new(run, eave * 0.5, inner),
                Quat::IDENTITY,
            );
            // The plate the rafters stand on.
            grain(b, 0.5, 0.65);
            b.bevel(
                Mat::Beam,
                Vec3::new(run * 2.0 + 0.3, 0.2, 0.26),
                Vec3::new(0.0, eave - 0.1, inner),
                Quat::IDENTITY,
            );
            // The roof leans in: narrow at the eave over the garth, full length at the wall.
            let over = 0.42;
            let start = inner - over;
            let foot = Vec3::new(0.0, eave - over * slope.tan() + 0.04, start);
            let ext = |v: f32| {
                let to = run - over + v * slope.cos();
                (-to, to)
            };
            let long = (out - WALL - start) / slope.cos();
            let (at, rot) = roofs::slope_frame(foot, PI, slope);
            b.at(at, rot, |b| {
                roofs::deck(b, long, &ext, true, false);
                roofs::lay(b, p.cover, long, &ext);
            });
            // Lead in the valley where it meets the next side's.
            b.plain();
            b.beam(
                Mat::Lead,
                Vec3::new(run - over, foot.y + 0.1, start),
                Vec3::new(half - WALL, foot.y + 0.1 + long * slope.sin(), out - WALL),
                0.05,
                0.34,
            );
        });
    }
    b.plain();
    // A bench along the wall of one walk, books left on it.
    let z = d * 0.5 - WALL - 0.24;
    grain(b, 0.55, 0.7);
    b.bevel(
        Mat::Planks,
        Vec3::new(w * 0.28, 0.06, 0.4),
        Vec3::new(-w * 0.24, 0.56, z),
        Quat::IDENTITY,
    );
    for e in [-1.0f32, 0.0, 1.0] {
        old_stone(b, 0.75);
        b.bevel(
            Mat::Limestone,
            Vec3::new(0.2, 0.42, 0.34),
            Vec3::new(-w * 0.24 + e * w * 0.12, 0.32, z),
            Quat::IDENTITY,
        );
    }
    b.plain();
}
