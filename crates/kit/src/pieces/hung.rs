//! What people hang on the outside of their houses: washing on a line, a ladder on its hooks,
//! a net drying with its floats, ivy that nobody planted, onions and fish on a pole, pots on a
//! shelf, oars and a coil of rope, baskets.
//!
//! The piece's origin is the foot of a wall, the middle of the stretch it covers; the wall is
//! behind it (-z). Nothing of it is in anybody's way: it has no colliders, and all but the ivy
//! hangs above a bench or a barrel that stands there already.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::{Mesh, Vertex, cylinder, torus, uv_sphere};

use super::home::{bowl, grain, jug};
use super::landmarks::cloth;
use super::square;
use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;
use crate::pattern::Art;

/// How many different things there are; the seed goes round them.
pub const KINDS: u32 = 8;
/// Their numbers, as the seed counts.
pub const WASHING: u32 = 0;
pub const LADDER: u32 = 1;
pub const NET: u32 = 2;
pub const IVY: u32 = 3;
pub const STRINGS: u32 = 4;
pub const SHELF: u32 = 5;
pub const OARS: u32 = 6;
pub const BASKETS: u32 = 7;

/// What a wall has hanging on it: `seed % 8` says what, the rest how. x is how much of the wall
/// it takes.
pub fn wall_things(p: &KitPiece, b: &mut Builder) {
    let half = p.size().x.clamp(1.0, 4.0) * 0.5;
    match p.seed % KINDS {
        WASHING => washing(b, half),
        LADDER => ladder(b, half),
        NET => net(b, half),
        IVY => ivy(b, half),
        STRINGS => strings(b, half, p.seed / KINDS),
        SHELF => shelf(b, half),
        OARS => oars(b, half),
        _ => baskets(b, half),
    }
    b.plain();
}

/// A peg of wood driven into the wall at `at`, its end `out` from it.
fn peg(b: &mut Builder, at: Vec3, out: f32) {
    grain(b, 0.7, 1.0);
    b.rod(
        Mat::Beam,
        at - Vec3::Z * 0.03,
        at + Vec3::new(0.0, 0.012, out),
        0.013,
        6,
    );
    b.plain();
}

/// A line on two arms, and a household's washing on it.
fn washing(b: &mut Builder, half: f32) {
    let (y, z) = (2.02, 0.34);
    for x in [-half, half] {
        grain(b, 0.8, 1.15);
        let head = Vec3::new(x, y, z + 0.05);
        b.rod(Mat::Beam, Vec3::new(x, y - 0.02, -0.03), head, 0.02, 6);
        b.rod(
            Mat::Beam,
            Vec3::new(x, y - 0.3, 0.0),
            Vec3::new(x, y - 0.02, z * 0.8),
            0.014,
            5,
        );
    }
    b.plain();
    line_of_washing(b, Vec3::new(0.0, y, z), half);
}

/// The line itself, its middle at `at` and its ends `half` to either side, and what is on it.
pub(super) fn line_of_washing(b: &mut Builder, at: Vec3, half: f32) {
    b.at(at.with_y(0.0).with_z(0.0), Quat::IDENTITY, |b| {
        pegged(b, half, at.y, at.z);
    });
}

fn pegged(b: &mut Builder, half: f32, y: f32, z: f32) {
    let sag = 0.06 + 0.03 * b.rng.f();
    let line = |x: f32| Vec3::new(x, y - sag * (1.0 - (x / half).powi(2)), z);
    for i in 0..8 {
        let at = |k: i32| line(-half + 2.0 * half * k as f32 / 8.0);
        b.rod(Mat::Rope, at(i), at(i + 1), 0.006, 4);
    }
    // Linen gone grey, and what was once dyed.
    let dyes = [
        Vec3::new(0.86, 0.83, 0.75),
        Vec3::new(0.32, 0.41, 0.5),
        Vec3::new(0.74, 0.7, 0.6),
        Vec3::new(0.5, 0.25, 0.18),
        Vec3::new(0.8, 0.78, 0.72),
        Vec3::new(0.58, 0.45, 0.23),
        Vec3::new(0.42, 0.44, 0.38),
    ];
    let mut n = b.rng.pick(dyes.len());
    let mut x = -half + 0.12;
    while x < half - 0.24 {
        // (Stockings go where nothing else does.)
        let what = if half - x < 0.42 { 3 } else { b.rng.pick(4) };
        let wide = [0.44f32, 0.34, 0.62, 0.2][what].min(half - 0.06 - x);
        let mid = x + wide * 0.5;
        let k = b.rng.range(0.0, TAU);
        let long = match what {
            0 => 0.56,
            1 => 0.72,
            2 => b.rng.range(0.6, 0.85),
            _ => 0.34,
        };
        // (It hangs in folds from two pins, and swings a little off the wall.)
        let swing = b.rng.range(0.02, 0.1);
        let piece = |x0: f32, x1: f32, top: f32, low: f32, spread: f32| {
            move |u: f32, v: f32| {
                let across = x0 + (x1 - x0) * u;
                let across = mid + (across - mid) * (1.0 + spread * v);
                let fold = 0.018 * (u * 9.0 + k).sin() * v + 0.012 * (u * 17.0 - k).sin() * v;
                let pinch = 0.014 * (u * PI).sin() * (1.0 - v);
                Vec3::new(
                    across,
                    line(across.clamp(-half, half)).y - top - pinch - (low - top) * v,
                    z + fold + swing * v * v,
                )
            }
        };
        b.tinted(dyes[n % dyes.len()] * b.rng.range(0.85, 1.05));
        n += 1;
        let shade = |_: f32, v: f32| Vec3::splat(1.0 - 0.14 * v);
        let mut hang = |at: &dyn Fn(f32, f32) -> Vec3, w: usize, h: usize| {
            b.add(
                Mat::Linen,
                &cloth(w, h, at, &shade),
                Vec3::ZERO,
                Quat::IDENTITY,
            );
        };
        match what {
            // A shirt by its hem, its sleeves hanging lower.
            0 => {
                hang(&piece(x, x + wide, 0.0, long, -0.05), 6, 3);
                for (from, to) in [(x - 0.02, x + 0.1), (x + wide - 0.1, x + wide + 0.02)] {
                    hang(&piece(from, to, long * 0.72, long * 1.42, 0.12), 2, 3);
                }
            }
            // Breeches.
            1 => {
                hang(&piece(x, x + wide, 0.0, long * 0.36, 0.0), 5, 2);
                hang(&piece(x, x + wide * 0.46, long * 0.34, long, 0.06), 3, 3);
                hang(
                    &piece(x + wide * 0.54, x + wide, long * 0.34, long, 0.06),
                    3,
                    3,
                );
            }
            // A sheet.
            2 => hang(&piece(x, x + wide, 0.0, long, 0.0), 10, 4),
            // A pair of stockings.
            _ => {
                hang(&piece(x, x + 0.08, 0.0, long, 0.0), 2, 3);
                hang(&piece(x + 0.12, x + 0.2, 0.0, long * 0.95, 0.0), 2, 3);
            }
        }
        x += wide + b.rng.range(0.05, 0.16);
    }
}

/// A ladder lying on two hooks, a coil of rope hung from the end of one.
fn ladder(b: &mut Builder, half: f32) {
    let (low, high) = (1.36, 1.7);
    let tilt = b.rng.s() * 0.02;
    let at = |x: f32, y: f32| Vec3::new(x, y + x * tilt, 0.09);
    for x in [-half * 0.62, half * 0.62] {
        for y in [low, high] {
            let hook = at(x, y - 0.035);
            b.beam(
                Mat::Iron,
                hook.with_z(-0.02),
                hook.with_z(0.13),
                0.018,
                0.018,
            );
            b.beam(
                Mat::Iron,
                hook.with_z(0.13),
                hook.with_z(0.14) + Vec3::Y * 0.07,
                0.018,
                0.018,
            );
        }
    }
    for y in [low, high] {
        grain(b, 0.9, 1.35);
        b.rod(Mat::Beam, at(-half, y), at(half, y), 0.026, 7);
    }
    let n = (half * 2.0 / 0.29) as usize;
    for i in 0..n {
        let x = (i as f32 - (n - 1) as f32 * 0.5) * 0.29;
        grain(b, 0.85, 1.3);
        b.rod(Mat::Beam, at(x, low), at(x, high), 0.015, 6);
    }
    b.plain();
    let x = half * 0.62;
    coil(b, at(x, low - 0.2) + Vec3::Z * 0.06, 0.17);
}

/// A coil of rope hanging against the wall, its middle at `at`.
fn coil(b: &mut Builder, at: Vec3, r: f32) {
    for k in 0..4 {
        b.tinted(Vec3::new(0.72, 0.64, 0.54) * b.rng.range(0.85, 1.1));
        b.coil(
            r - 0.012 * (k % 2) as f32,
            0.014,
            14,
            at + Vec3::new(b.rng.s() * 0.012, b.rng.s() * 0.012, 0.018 * k as f32),
            Quat::from_rotation_x(FRAC_PI_2 + b.rng.s() * 0.08),
        );
    }
    b.plain();
}

/// A net hung up to dry over its pegs, floats along its head.
pub(super) fn net(b: &mut Builder, half: f32) {
    let top = 2.08;
    let pegs = 3;
    let k = b.rng.range(0.0, TAU);
    for i in 0..=pegs {
        let x = -half + 2.0 * half * i as f32 / pegs as f32;
        peg(b, Vec3::new(x, top, 0.0), 0.1);
    }
    let cols = ((half * 2.0 / 0.17) as usize).max(4);
    const ROWS: usize = 6;
    let knot = |i: usize, r: usize| {
        let (u, t) = (i as f32 / cols as f32, r as f32 / ROWS as f32);
        // From peg to peg its head sags; its foot hangs in slack bights.
        let sag = 0.11 * (u * pegs as f32 * PI).sin().abs();
        let low = 0.16 * (u * 5.0 + k).sin();
        let x = -half + 2.0 * half * u + 0.03 * (t * 5.0 + u * 7.0 + k).sin() * t;
        let y = top - sag * (1.0 - 0.5 * t) - (0.92 + low) * t;
        Vec3::new(x, y, 0.07 + 0.03 * (u * 13.0 + t * 4.0 + k).sin())
    };
    for r in 0..=ROWS {
        let row: Vec<Vec3> = (0..=cols).map(|i| knot(i, r)).collect();
        cord(b, &row, if r == 0 { 0.011 } else { 0.005 });
    }
    for i in 0..=cols {
        let fall: Vec<Vec3> = (0..=ROWS).map(|r| knot(i, r)).collect();
        cord(b, &fall, 0.005);
        if i % 2 == 1 {
            let paint = [Vec3::new(0.42, 0.09, 0.06), Vec3::new(0.66, 0.6, 0.48)][(i / 2) % 2];
            b.tinted(paint);
            b.add(
                Mat::Linen,
                &uv_sphere(0.036, 6),
                knot(i, 0) + Vec3::Z * 0.03,
                Quat::IDENTITY,
            );
        }
    }
}

/// A thin cord of radius `r` along `points`: three-sided and open at its ends, for nobody sees
/// more of it.
pub(super) fn cord(b: &mut Builder, points: &[Vec3], r: f32) {
    let mut mesh = Mesh::default();
    // What its way is not: along a wall, out from it.
    let whole = points[points.len() - 1] - points[0];
    let off = if whole.z.abs() > whole.length() * 0.8 {
        Vec3::X
    } else {
        Vec3::Z
    };
    for (i, &p) in points.iter().enumerate() {
        let way = (points[(i + 1).min(points.len() - 1)] - points[i.saturating_sub(1)]).normalize();
        let side = way.cross(off).normalize_or_zero();
        for k in 0..3 {
            let (sin, cos) = (k as f32 * TAU / 3.0).sin_cos();
            let n = side * cos + off * sin;
            mesh.vertices.push(Vertex::new(
                p + n * r,
                n,
                Vec2::new(k as f32 / 3.0, i as f32 * 0.17),
            ));
        }
        if i > 0 {
            let at = i as u32 * 3;
            for k in 0..3 {
                let (a, c) = (at + k, at + (k + 1) % 3);
                mesh.indices.extend([a - 3, a, c - 3, a, c, c - 3]);
            }
        }
    }
    b.tinted(Vec3::new(0.3, 0.24, 0.18) * b.rng.range(0.8, 1.2));
    b.add(Mat::Rope, &mesh, Vec3::ZERO, Quat::IDENTITY);
}

/// Ivy from the foot of the wall up, thinner the higher it has got.
fn ivy(b: &mut Builder, half: f32) {
    let k = b.rng.range(0.0, TAU);
    let high = b.rng.range(1.9, 2.5);
    climb(b, half, high, k, 44);
}

/// Ivy `half` to either side and `high` on a wall, in `leaves` sprays; no two with different
/// `k` (an angle) grow alike.
pub(super) fn climb(b: &mut Builder, half: f32, high: f32, k: f32, leaves: usize) {
    // Its stems.
    for i in 0..4 {
        let mut last = Vec3::new(b.rng.s() * 0.14, 0.0, 0.03);
        let lean = (i as f32 - 1.5) * 0.3 * half;
        for s in 1..=5 {
            let t = s as f32 / 5.0;
            let next = Vec3::new(
                lean * t.powf(1.3) + 0.07 * (t * 9.0 + k + i as f32 * 2.0).sin(),
                high * 0.86 * t,
                0.025,
            );
            b.tinted(Vec3::new(0.42, 0.36, 0.28));
            b.rod(Mat::Beam, last, next, 0.016 - 0.0022 * s as f32, 5);
            last = next;
        }
    }
    b.plain();
    for i in 0..leaves {
        let t = (i as f32 + b.rng.f()) / leaves as f32;
        // As wide as the wall a third of the way up, and pointed at the top.
        let wide = half * (0.42 + 1.9 * t).min(1.0) * (1.25 - t * 1.05).clamp(0.12, 1.0);
        let at = Vec3::new(
            b.rng.s() * wide + 0.08 * (t * 7.0 + k).sin(),
            0.08 + (high - 0.08) * t,
            b.rng.range(0.03, 0.1),
        );
        let turn = Quat::from_rotation_y(b.rng.s() * 0.42)
            * Quat::from_rotation_x(b.rng.range(-0.38, 0.12))
            * Quat::from_rotation_z(b.rng.s() * 0.9);
        let size = b.rng.range(0.32, 0.52) * (1.05 - 0.4 * t);
        let art = Art::Ivy(b.rng.pick(2) as u8);
        let light = b.rng.range(0.7, 1.2);
        b.card(art, at, turn, Vec2::splat(size), light);
    }
}

/// Onions in plaits, or fish, along a pole under the eaves.
fn strings(b: &mut Builder, half: f32, roll: u32) {
    let (y, z) = (2.12, 0.2);
    for x in [-half * 0.86, half * 0.86] {
        peg(b, Vec3::new(x, y - 0.025, 0.0), z + 0.05);
    }
    grain(b, 0.8, 1.2);
    b.rod(
        Mat::Beam,
        Vec3::new(-half, y, z),
        Vec3::new(half, y, z),
        0.017,
        6,
    );
    let n = ((half * 2.0 - 0.3) / 0.3) as usize;
    square::strung(b, roll, n, y, z - 0.03);
}

/// A shelf on two brackets: jugs, bowls, a pot with something green in it.
fn shelf(b: &mut Builder, half: f32) {
    let (y, deep) = (1.36, 0.24);
    let half = half * 0.86;
    grain(b, 0.8, 1.15);
    b.bevel(
        Mat::Planks,
        Vec3::new(half * 2.0, 0.032, deep),
        Vec3::new(0.0, y - 0.016, deep * 0.5),
        Quat::from_rotation_z(b.rng.s() * 0.012),
    );
    for x in [-half * 0.7, half * 0.7] {
        grain(b, 0.8, 1.15);
        b.beam(
            Mat::Beam,
            Vec3::new(x, y - 0.26, 0.012),
            Vec3::new(x, y - 0.035, deep * 0.82),
            0.035,
            0.03,
        );
    }
    let glaze = [
        Vec3::new(0.32, 0.4, 0.28),
        Vec3::new(0.5, 0.26, 0.11),
        Vec3::new(0.22, 0.3, 0.42),
        Vec3::new(0.75, 0.68, 0.52),
    ];
    let n = (half * 2.0 / 0.25) as usize;
    let first = b.rng.pick(5);
    for i in 0..n {
        let x = (i as f32 - (n - 1) as f32 * 0.5) * 0.25 + b.rng.s() * 0.02;
        let at = Vec3::new(x, y, deep * 0.5);
        let dye = glaze[b.rng.pick(4)];
        match (i + first) % 5 {
            0 | 3 => {
                let (h, turn) = (b.rng.range(0.17, 0.26), b.rng.range(0.0, TAU));
                jug(b, at, h, turn, dye);
            }
            1 => {
                for j in 0..3 {
                    bowl(b, at + Vec3::Y * 0.028 * j as f32, 0.095, Mat::Ceramic, dye);
                }
            }
            _ => {
                flower_pot(b, at, 1.0);
            }
        }
    }
}

/// A clay pot, geraniums or something that was one, `big` times a sill's.
pub(super) fn flower_pot(b: &mut Builder, at: Vec3, big: f32) {
    b.tinted(Vec3::new(1.0, 0.72, 0.55) * b.rng.range(0.8, 1.1));
    b.add(
        Mat::ClayTile,
        &cylinder(0.06 * big, 0.082 * big, 0.14 * big, 12),
        at + Vec3::Y * 0.07 * big,
        Quat::IDENTITY,
    );
    for s in 0..3 {
        let turn = Quat::from_rotation_y(s as f32 * 2.1 + at.x);
        let art = Art::Posy(b.rng.pick(3) as u8);
        b.card(
            art,
            at + Vec3::Y * 0.24 * big,
            turn,
            Vec2::new(0.27, 0.24) * big,
            b.rng.range(0.85, 1.15),
        );
    }
    b.plain();
}

/// A pair of oars and a boat hook stood in their pegs, a coil of rope beside them.
fn oars(b: &mut Builder, half: f32) {
    let left = -half * 0.55;
    for (i, x) in [left, left + 0.2].into_iter().enumerate() {
        for y in [0.95, 1.85] {
            for s in [-0.045, 0.045] {
                peg(b, Vec3::new(x + s, y, 0.0), 0.1);
            }
        }
        let lean = Quat::from_rotation_z(b.rng.s() * 0.015);
        b.at(Vec3::new(x, 0.42, 0.055), lean, |b| {
            grain(b, 0.95, 1.4);
            b.rod(Mat::Beam, Vec3::Y * 0.5, Vec3::Y * 1.86, 0.021, 7);
            // The blade, painted by whoever owns it.
            let paint = [Vec3::new(0.5, 0.13, 0.09), Vec3::new(0.62, 0.58, 0.48)][i];
            b.bevel(
                Mat::Beam,
                Vec3::new(0.12, 0.56, 0.018),
                Vec3::Y * 0.26,
                Quat::IDENTITY,
            );
            b.tinted(paint);
            b.bevel(
                Mat::Linen,
                Vec3::new(0.123, 0.2, 0.021),
                Vec3::Y * 0.09,
                Quat::IDENTITY,
            );
        });
        b.plain();
    }
    let x = half * 0.42;
    peg(b, Vec3::new(x, 1.78, 0.0), 0.13);
    coil(b, Vec3::new(x, 1.6, 0.035), 0.19);
    peg(b, Vec3::new(x - 0.06, 1.2, 0.0), 0.1);
    // A boat hook across two pegs under it.
    let (a, e) = (
        Vec3::new(0.0, 1.13, 0.07),
        Vec3::new(half * 0.98, 1.2, 0.07),
    );
    peg(b, Vec3::new(half * 0.86, 1.17, 0.0), 0.1);
    grain(b, 0.9, 1.3);
    b.rod(Mat::Beam, a, e, 0.016, 6);
    b.plain();
    b.rod(Mat::Iron, a, a - Vec3::X * 0.1, 0.012, 6);
    b.rod(
        Mat::Iron,
        a - Vec3::X * 0.04,
        a + Vec3::new(0.0, 0.07, 0.0),
        0.008,
        5,
    );
}

/// Baskets by their handles, a sieve, a pan.
fn baskets(b: &mut Builder, half: f32) {
    let n = ((half * 2.0) / 0.42) as usize;
    for i in 0..n {
        let x = (i as f32 - (n - 1) as f32 * 0.5) * 0.42 + b.rng.s() * 0.04;
        let y = 1.86 + b.rng.s() * 0.16;
        peg(b, Vec3::new(x, y, 0.0), 0.12);
        let r = b.rng.range(0.13, 0.17);
        let shade = b.rng.range(0.55, 0.95);
        if i % 3 == 2 {
            // A sieve flat against the wall.
            let mid = Vec3::new(x, y - r, 0.05);
            let flat = Quat::from_rotation_x(FRAC_PI_2);
            b.tinted(Vec3::new(1.0, 0.93, 0.8) * shade);
            b.add(Mat::Planks, &torus(r, 0.018, 18), mid, flat);
            b.tinted(Vec3::splat(shade * 0.8));
            b.add(Mat::Wicker, &cylinder(r, r, 0.012, 16), mid, flat);
            continue;
        }
        let tall = b.rng.range(0.2, 0.3);
        let foot = Vec3::new(x, y - 0.24 - tall, 0.05 + r);
        b.tinted(Vec3::new(1.0, 0.95, 0.85) * shade);
        b.add(
            Mat::Wicker,
            &cylinder(r * 0.78, r, tall, 14),
            foot + Vec3::Y * tall * 0.5,
            Quat::IDENTITY,
        );
        for (h, wide) in [(0.02, 0.79), (tall - 0.01, 1.0)] {
            b.add(
                Mat::Wicker,
                &torus(r * wide, 0.014, 14),
                foot + Vec3::Y * h,
                Quat::IDENTITY,
            );
        }
        // (Dark inside.)
        b.tinted(Vec3::splat(0.22));
        b.add(
            Mat::Wicker,
            &cylinder(r * 0.93, r * 0.93, 0.004, 14),
            foot + Vec3::Y * (tall + 0.001),
            Quat::IDENTITY,
        );
        // Its handle over the peg.
        b.tinted(Vec3::splat(shade));
        let at = |t: f32| {
            let a = t * PI;
            foot + Vec3::new(-a.cos() * r, tall + a.sin() * 0.25, -(a.sin()) * r * 0.45)
        };
        for s in 0..6 {
            b.rod(
                Mat::Wicker,
                at(s as f32 / 6.0),
                at((s + 1) as f32 / 6.0),
                0.01,
                5,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Style;

    /// Whatever hangs on a wall keeps to its stretch of it, is seen, and costs little: a city
    /// has hundreds.
    #[test]
    fn it_hangs_on_its_own_stretch_of_the_wall() {
        for seed in 0..KINDS * 3 {
            let p = KitPiece::new("wall_things", Style::Timber).seed(seed);
            let half = p.size().x * 0.5;
            let built = p.build();
            let n = built.triangles();
            println!("{seed}: {n} triangles");
            assert!((250..4_500).contains(&n), "{seed}: {n} triangles");
            assert!(built.solids.is_empty(), "{seed} is in somebody's way");
            for (mat, _, mesh) in &built.meshes {
                for v in &mesh.vertices {
                    let [x, y, z] = v.position;
                    // (Ivy comes out of the ground.)
                    assert!(
                        x.abs() < half + 0.24 && (-0.2..2.75).contains(&y),
                        "{seed}: {mat:?} at {x} {y}"
                    );
                    assert!(
                        (-0.25..0.6).contains(&z),
                        "{seed}: {mat:?} {z} off the wall"
                    );
                    if seed % KINDS != IVY {
                        assert!(y > 0.38, "{seed}: {mat:?} hangs down to {y}");
                    }
                }
            }
        }
    }
}
