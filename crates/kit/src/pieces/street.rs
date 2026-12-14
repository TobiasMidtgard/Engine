//! Street life: what the people of a lane leave at their doors and along their walls. A
//! bench with the day's things on it, a wash tub, eel pots stacked to dry, a net over its
//! rack, sawn timber on bearers, a cook's stove and table, a shop's sign on its post.
//!
//! Each piece's origin is the middle of its foot on the deck; its back (-z) is the side
//! that stands against a wall, its front (+z) the side the lane passes.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::{cylinder, torus, uv_sphere};

use super::props::pail;
use super::water::lantern_body;
use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;

/// Shop sign flag: a paper lantern hangs from the end of its arm.
pub const SIGN_LANTERN: u32 = 1;
/// Timber stack flag: a sawhorse stands before it with a plank half cut.
pub const SAWHORSE: u32 = 1;

/// A grey, used board's colour for what follows, `lo..hi` of the material's own.
fn used(b: &mut Builder, lo: f32, hi: f32) {
    let t = b.rng.range(lo, hi);
    let warm = b.rng.s() * 0.05;
    b.tinted(Vec3::new(t * (1.0 + warm), t, t * (1.0 - warm)));
}

/// What benches, stools, tubs and tables are knocked together from: deck boards gone grey.
const OLD: Mat = Mat::Deck;

/// An earthenware jug standing at `at`, `s` times 30 cm tall, its handle toward `turn`.
fn jug(b: &mut Builder, at: Vec3, s: f32, turn: f32, glaze: Vec3) {
    b.tinted(glaze);
    b.at(at, Quat::from_rotation_y(turn), |b| {
        for (r0, r1, h, y) in [
            (0.06, 0.1, 0.1, 0.05),
            (0.1, 0.055, 0.1, 0.15),
            (0.04, 0.052, 0.07, 0.235),
        ] {
            b.add(
                Mat::ClayTile,
                &cylinder(r0 * s, r1 * s, h * s, 10),
                Vec3::new(0.0, y * s, 0.0),
                Quat::IDENTITY,
            );
        }
        b.add(
            Mat::ClayTile,
            &torus(0.05 * s, 0.012 * s, 10),
            Vec3::new(0.09 * s, 0.19 * s, 0.0),
            Quat::from_rotation_x(FRAC_PI_2),
        );
    });
    b.plain();
}

/// A turned bowl standing at `at`, `r` at its rim.
fn bowl(b: &mut Builder, at: Vec3, r: f32, shade: f32) {
    b.tinted(Vec3::new(shade * 1.04, shade, shade * 0.92));
    b.add(
        Mat::Ceramic,
        &cylinder(r * 0.5, r, r * 0.6, 10),
        at + Vec3::Y * (r * 0.3),
        Quat::IDENTITY,
    );
    // Its hollow: a dark disc just under the rim.
    b.tinted(Vec3::splat(shade * 0.45));
    b.add(
        Mat::Ceramic,
        &cylinder(r * 0.86, r * 0.86, 0.004, 10),
        at + Vec3::Y * (r * 0.6),
        Quat::IDENTITY,
    );
    b.plain();
}

/// A three-legged stool at `at`, its seat `h` up.
fn stool(b: &mut Builder, at: Vec3, h: f32) {
    used(b, 0.9, 1.25);
    b.add(
        OLD,
        &cylinder(0.17, 0.165, 0.04, 10),
        at + Vec3::Y * (h - 0.02),
        Quat::from_rotation_y(b.rng.f()),
    );
    let turn = b.rng.f() * TAU;
    for k in 0..3 {
        let a = turn + TAU * k as f32 / 3.0;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        b.rod(
            OLD,
            at + out * 0.17,
            at + out * 0.09 + Vec3::Y * (h - 0.03),
            0.02,
            6,
        );
    }
    b.plain();
}

/// A coil of line lying at `at`, `r` across its turns.
fn coil(b: &mut Builder, at: Vec3, r: f32) {
    for k in 0..4 {
        b.vary(0.12);
        b.add(
            Mat::Rope,
            &torus(r - k as f32 * 0.012, 0.02, 14),
            at + Vec3::new(
                b.rng.s() * 0.012,
                0.02 + k as f32 * 0.034,
                b.rng.s() * 0.012,
            ),
            Quat::from_rotation_x(b.rng.s() * 0.05),
        );
    }
    b.plain();
}

/// A besom: a cane handle from `foot` up to `top`, twigs bound round its foot.
fn broom(b: &mut Builder, foot: Vec3, top: Vec3) {
    let dir = (top - foot).normalize_or(Vec3::Y);
    b.tinted(Vec3::splat(0.8));
    b.rod(Mat::Bamboo, foot + dir * 0.2, top, 0.014, 6);
    let rot = Quat::from_rotation_arc(Vec3::Y, dir);
    b.tinted(Vec3::new(0.5, 0.42, 0.3));
    b.add(
        Mat::Thatch,
        &cylinder(0.1, 0.03, 0.34, 9),
        foot + dir * 0.17,
        rot,
    );
    b.plain();
    b.add(Mat::Rope, &torus(0.036, 0.008, 8), foot + dir * 0.3, rot);
}

/// A pair of wooden clogs kicked off at `at`.
fn clogs(b: &mut Builder, at: Vec3) {
    for e in [-1.0f32, 1.0] {
        used(b, 0.85, 1.2);
        b.soft(
            Mat::Planks,
            Vec3::new(0.09, 0.07, 0.24),
            0.03,
            at + Vec3::new(e * 0.07 + b.rng.s() * 0.02, 0.035, b.rng.s() * 0.05),
            Quat::from_rotation_y(b.rng.s() * 0.5),
        );
    }
    b.plain();
}

/// A doorstep bench: two boards on board legs, grey with weather, and on and about it what
/// the house was last doing. A jug and a bowl, a folded cloth, a bucket at its end, a besom
/// against the wall, clogs under it. The seed picks which.
pub fn stoop(p: &KitPiece, b: &mut Builder) {
    let len = p.size().x.clamp(1.0, 2.6) - 0.25 + b.rng.s() * 0.06;
    let seat = 0.46;
    for z in [-0.085f32, 0.085] {
        used(b, 0.95, 1.35);
        b.bevel(
            OLD,
            Vec3::new(len + b.rng.s() * 0.05, 0.042, 0.165),
            Vec3::new(b.rng.s() * 0.02, seat - 0.021 + b.rng.s() * 0.003, z),
            Quat::from_rotation_y(b.rng.s() * 0.012),
        );
    }
    for e in [-1.0f32, 1.0] {
        used(b, 0.85, 1.2);
        b.bevel(
            OLD,
            Vec3::new(0.045, seat - 0.03, 0.3),
            Vec3::new(e * (len * 0.5 - 0.22), (seat - 0.03) * 0.5, 0.0),
            Quat::from_rotation_z(-e * 0.1),
        );
    }
    used(b, 0.85, 1.2);
    b.bevel(
        OLD,
        Vec3::new(len - 0.42, 0.07, 0.028),
        Vec3::new(0.0, 0.2, 0.0),
        Quat::IDENTITY,
    );
    b.solid(
        OLD,
        Vec3::new(len, seat, 0.34),
        Vec3::new(0.0, seat * 0.5, 0.0),
        Quat::IDENTITY,
    );
    let roll = b.rng.next();
    // On the seat.
    if roll & 1 == 0 {
        let x = -len * 0.5 + 0.2 + b.rng.f() * 0.2;
        let glaze = Vec3::new(0.5, 0.36, 0.26) * b.rng.range(0.7, 1.1);
        jug(b, Vec3::new(x, seat, -0.03), 1.0, b.rng.f() * TAU, glaze);
        bowl(b, Vec3::new(x + 0.24, seat, 0.05), 0.075, 0.42);
    }
    if roll & 2 == 0 {
        // A folded cloth, a second fold on it.
        let x = len * 0.5 - 0.3 - b.rng.f() * 0.25;
        let dye = [
            Vec3::new(0.42, 0.4, 0.36),
            Vec3::new(0.2, 0.27, 0.36),
            Vec3::new(0.42, 0.17, 0.12),
            Vec3::new(0.34, 0.33, 0.2),
        ][b.rng.pick(4)];
        let turn = b.rng.s() * 0.3;
        for (k, (w, d)) in [(0.3, 0.24), (0.27, 0.2)].into_iter().enumerate() {
            b.tinted(dye * (1.0 - 0.12 * k as f32));
            b.soft(
                Mat::Linen,
                Vec3::new(w, 0.04, d),
                0.016,
                Vec3::new(x, seat + 0.02 + 0.036 * k as f32, 0.0),
                Quat::from_rotation_y(turn + k as f32 * 0.12),
            );
        }
    }
    if roll & 12 == 4 {
        // A wide basket of washing or greens left on it.
        let x = b.rng.s() * 0.15;
        b.tinted(Vec3::splat(b.rng.range(0.42, 0.6)));
        b.add(
            Mat::Wicker,
            &cylinder(0.14, 0.2, 0.14, 12),
            Vec3::new(x, seat + 0.07, 0.0),
            Quat::IDENTITY,
        );
        b.add(
            Mat::Wicker,
            &torus(0.2, 0.014, 12),
            Vec3::new(x, seat + 0.14, 0.0),
            Quat::IDENTITY,
        );
        b.tinted(Vec3::new(0.3, 0.42, 0.2));
        b.add(
            Mat::Crop,
            &uv_sphere(0.17, 8),
            Vec3::new(x, seat + 0.09, 0.0),
            Quat::IDENTITY,
        );
    }
    b.plain();
    // About it.
    if roll & 16 == 0 {
        pail(
            b,
            Vec3::new(len * 0.5 + 0.24, 0.0, 0.06),
            0.15,
            0.28,
            OLD,
            0.95,
        );
    }
    if roll & 32 == 0 {
        let x = -len * 0.5 - 0.18;
        broom(b, Vec3::new(x, 0.0, 0.16), Vec3::new(x + 0.05, 1.32, -0.26));
    }
    if roll & 64 == 0 {
        clogs(b, Vec3::new(b.rng.s() * (len * 0.5 - 0.4), 0.0, 0.1));
    }
    b.plain();
}

/// A wash tub of staves and iron hoops, grey suds standing in it and a washboard leaning
/// in; a stool beside it with the wrung linen, a bucket, and the deck wet all round.
pub fn wash_tub(_p: &KitPiece, b: &mut Builder) {
    let (r, h) = (0.43, 0.36);
    let n = 18;
    for i in 0..n {
        let a = TAU * i as f32 / n as f32;
        // Two staves stand proud, cut through for a hand.
        let ear = if i % (n / 2) == 0 { 0.1 } else { 0.0 };
        used(b, 0.8, 1.15);
        b.cube_r(
            OLD,
            Vec3::new(2.0 * r * (PI / n as f32).tan() + 0.004, h + ear, 0.028),
            Vec3::new(a.cos() * r, 0.02 + (h + ear) * 0.5, -a.sin() * r),
            Quat::from_rotation_y(a + FRAC_PI_2),
        );
    }
    b.plain();
    for y in [0.09, h - 0.05] {
        b.add(
            Mat::Iron,
            &torus(r + 0.017, 0.012, 20),
            Vec3::Y * y,
            Quat::IDENTITY,
        );
    }
    b.tinted(Vec3::splat(0.8));
    b.add(
        OLD,
        &cylinder(r - 0.01, r - 0.01, 0.03, 18),
        Vec3::Y * 0.035,
        Quat::IDENTITY,
    );
    // Grey wash water, and lumps of suds riding on it.
    let level = h * 0.8;
    b.tinted(Vec3::new(0.62, 0.66, 0.7));
    b.add(
        Mat::LimeMilk,
        &cylinder(r - 0.015, r - 0.015, 0.01, 18),
        Vec3::Y * level,
        Quat::IDENTITY,
    );
    for _ in 0..9 {
        let a = b.rng.f() * TAU;
        let d = b.rng.range(0.05, r - 0.1);
        b.tinted(Vec3::splat(b.rng.range(0.5, 0.62)));
        b.ball(
            Mat::Linen,
            b.rng.range(0.025, 0.06),
            Vec3::new(a.cos() * d, level - 0.005, a.sin() * d),
            6,
        );
    }
    // The washboard, foot in the water, head on the rim.
    b.at(
        Vec3::new(-0.06, 0.12, 0.05),
        Quat::from_rotation_y(0.2) * Quat::from_rotation_x(0.62),
        |b| {
            used(b, 1.1, 1.4);
            b.cube(OLD, Vec3::new(0.3, 0.58, 0.022), Vec3::new(0.0, 0.29, 0.0));
            b.plain();
            for k in 0..8 {
                b.cube(
                    Mat::Lead,
                    Vec3::new(0.24, 0.014, 0.014),
                    Vec3::new(0.0, 0.16 + k as f32 * 0.04, 0.014),
                );
            }
        },
    );
    // The stool and the wrung linen on it.
    let at = Vec3::new(0.82, 0.0, -0.08);
    stool(b, at, 0.4);
    for (k, dye) in [
        Vec3::new(0.44, 0.42, 0.38),
        Vec3::new(0.21, 0.28, 0.36),
        Vec3::new(0.46, 0.44, 0.4),
    ]
    .into_iter()
    .enumerate()
    {
        b.tinted(dye * b.rng.range(0.85, 1.1));
        b.soft(
            Mat::Linen,
            Vec3::new(0.27 - 0.03 * k as f32, 0.075, 0.2),
            0.035,
            at + Vec3::new(b.rng.s() * 0.02, 0.44 + 0.06 * k as f32, b.rng.s() * 0.02),
            Quat::from_rotation_y(b.rng.s() * 0.6),
        );
    }
    pail(b, Vec3::new(-0.74, 0.0, 0.22), 0.15, 0.28, OLD, 0.95);
    // Slopped water on the planks.
    b.plain();
    for _ in 0..4 {
        let a = b.rng.f() * TAU;
        let d = b.rng.range(0.45, 0.75);
        let pr = b.rng.range(0.12, 0.26);
        b.add(
            Mat::Puddle,
            &cylinder(pr, pr, 0.003, 9),
            Vec3::new(a.cos() * d, 0.0025, a.sin().abs() * d * 0.8),
            Quat::from_rotation_y(a),
        );
    }
    b.solid(
        Mat::Planks,
        Vec3::new(r * 2.0, h, r * 2.0),
        Vec3::new(0.0, h * 0.5, 0.0),
        Quat::IDENTITY,
    );
}

/// One wicker eel pot lying along z, its wide mouth at -z, its belly on y = 0.
fn eel_pot(b: &mut Builder, len: f32) {
    let lay = Quat::from_rotation_x(FRAC_PI_2);
    let (wide, narrow) = (0.15, 0.08);
    let shade = b.rng.range(0.38, 0.62);
    b.tinted(Vec3::new(shade * 1.04, shade, shade * 0.9));
    b.add(
        Mat::Wicker,
        &cylinder(wide, narrow, len, 10),
        Vec3::new(0.0, wide, 0.0),
        lay,
    );
    // The stakes the weave is worked round, standing a little proud of it.
    b.tinted(Vec3::splat(shade * 0.62));
    for k in 0..8 {
        let a = TAU * (k as f32 + 0.5) / 8.0;
        let at = |r: f32, z: f32| Vec3::new(a.cos() * r, wide + a.sin() * r, z);
        b.rod(
            Mat::Wicker,
            at(wide + 0.004, -len * 0.5),
            at(narrow + 0.004, len * 0.5),
            0.007,
            4,
        );
    }
    for t in [0.03f32, 0.3, 0.58, 0.82, 0.97] {
        let r = wide + (narrow - wide) * t + 0.006;
        b.add(
            Mat::Wicker,
            &torus(r, 0.011, 10),
            Vec3::new(0.0, wide, -len * 0.5 + len * t),
            lay,
        );
    }
    // The funnel the eel goes in by, dark inside; a bung in the tail.
    b.tinted(Vec3::splat(0.45));
    b.add(
        Mat::Lacquer,
        &cylinder(wide - 0.025, 0.05, 0.02, 10),
        Vec3::new(0.0, wide, -len * 0.5 - 0.004),
        lay,
    );
    b.tinted(Vec3::splat(0.6));
    b.add(
        Mat::Planks,
        &cylinder(0.055, 0.045, 0.07, 8),
        Vec3::new(0.0, wide, len * 0.5 + 0.02),
        lay,
    );
    b.plain();
}

/// Eel pots stacked to dry: three lying on the deck, two in the hollows between them, one
/// stood on its mouth against the heap; their line coiled beside them, a string of painted
/// cork floats and a boat hook.
pub fn eel_pots(_p: &KitPiece, b: &mut Builder) {
    let len = 0.78;
    let lie = |b: &mut Builder, x: f32, y: f32| {
        let flip = if b.rng.f() < 0.4 { PI } else { 0.0 };
        b.at(
            Vec3::new(x + b.rng.s() * 0.015, y, b.rng.s() * 0.07 - 0.1),
            Quat::from_rotation_y(flip + b.rng.s() * 0.09),
            |b| eel_pot(b, len + b.rng.s() * 0.05),
        );
    };
    for x in [-0.33f32, 0.0, 0.33] {
        lie(b, x, 0.0);
    }
    for x in [-0.165f32, 0.165] {
        lie(b, x, 0.255);
    }
    // One on its mouth, leaning on the heap.
    b.at(
        Vec3::new(0.66, 0.38, -0.1),
        Quat::from_rotation_z(0.2) * Quat::from_rotation_x(-FRAC_PI_2),
        |b| {
            b.at(Vec3::new(0.0, -0.15, 0.0), Quat::IDENTITY, |b| {
                eel_pot(b, len)
            })
        },
    );
    coil(b, Vec3::new(-0.72, 0.0, 0.3), 0.19);
    // Floats on their line, dropped in a curve before the heap.
    let mut prev: Option<Vec3> = None;
    for k in 0..7 {
        let t = k as f32 / 6.0;
        let at = Vec3::new(
            -0.45 + 1.05 * t,
            0.05,
            0.5 + 0.12 * (t * PI).sin() + b.rng.s() * 0.02,
        );
        if k % 2 == 0 {
            b.tinted(Vec3::new(0.75, 0.9, 0.9));
            b.ball(Mat::LacquerRed, 0.05, at, 8);
        } else {
            b.tinted(Vec3::new(0.5, 0.42, 0.33));
            b.ball(Mat::Planks, 0.05, at, 8);
        }
        b.plain();
        if let Some(q) = prev {
            b.rod(Mat::Rope, q - Vec3::Y * 0.03, at - Vec3::Y * 0.03, 0.01, 4);
        }
        prev = Some(at);
    }
    // A boat hook against the wall behind.
    let (foot, top) = (Vec3::new(0.95, 0.0, 0.12), Vec3::new(0.88, 2.0, -0.36));
    b.tinted(Vec3::splat(0.5));
    b.rod(Mat::Bamboo, foot, top, 0.018, 6);
    b.plain();
    b.add(
        Mat::Iron,
        &torus(0.045, 0.009, 8),
        top + Vec3::new(0.0, 0.03, 0.04),
        Quat::from_rotation_z(FRAC_PI_2),
    );
    b.solid(
        Mat::Wicker,
        Vec3::new(1.05, 0.5, len),
        Vec3::new(0.0, 0.25, -0.1),
        Quat::IDENTITY,
    );
}

/// A fishing net drying over its rack: a cane pole on two crossed trestles (`p.size.x` from
/// end to end), the bark-tanned net hung over it to both sides, its hem sagging between
/// painted cork floats.
pub fn net_rack(p: &KitPiece, b: &mut Builder) {
    let w = p.size().x.clamp(1.6, 6.0) - 0.5;
    let top = 1.68;
    let half = w * 0.5;
    for e in [-1.0f32, 1.0] {
        let x = e * (half + 0.12);
        for s in [-1.0f32, 1.0] {
            used(b, 0.9, 1.25);
            b.rod(
                Mat::Beam,
                Vec3::new(x + b.rng.s() * 0.03, 0.0, s * 0.46),
                Vec3::new(x, top + 0.16, -s * 0.07),
                0.032,
                6,
            );
        }
        b.plain();
        for k in 0..3 {
            b.add(
                Mat::Rope,
                &torus(0.055, 0.012, 8),
                Vec3::new(x, top - 0.03 + k as f32 * 0.022, 0.0),
                Quat::from_rotation_x(0.3),
            );
        }
    }
    b.tinted(Vec3::splat(0.8));
    b.rod(
        Mat::Bamboo,
        Vec3::new(-half - 0.38, top + 0.06, 0.0),
        Vec3::new(half + 0.42, top + 0.04, 0.0),
        0.03,
        7,
    );
    let cols = ((w / 0.21).round() as usize).max(3);
    let tan = Vec3::new(0.26, 0.2, 0.16);
    for side in [1.0f32, -1.0] {
        let low = if side > 0.0 { 0.24 } else { 0.55 } + b.rng.f() * 0.12;
        let rows = (((top - low) / 0.21).round() as usize).max(2);
        let phase = b.rng.f() * TAU;
        // A knot of the net: column `i`, row `r` down from the pole.
        let knot = |i: usize, r: usize| {
            let x = -half + w * i as f32 / cols as f32;
            let t = r as f32 / rows as f32;
            // The hem hangs lower between the floats (every other column).
            let droop = 0.07 * (x * 2.3 + phase).sin() + if i % 4 == 2 { 0.05 } else { 0.0 };
            let y = top + 0.05 - (top - low) * t - droop * t * t;
            let z = side * (0.035 + 0.36 * t.powf(0.8));
            Vec3::new(x + 0.02 * (y * 9.0 + x * 4.0).sin() * t, y, z)
        };
        for i in 0..=cols {
            for r in 0..rows {
                b.tinted(tan * b.rng.range(0.8, 1.15));
                b.rod(Mat::Rope, knot(i, r), knot(i, r + 1), 0.006, 4);
            }
        }
        for r in 1..=rows {
            for i in 0..cols {
                b.tinted(tan * b.rng.range(0.8, 1.15));
                b.rod(Mat::Rope, knot(i, r), knot(i + 1, r), 0.006, 4);
            }
        }
        for i in (0..=cols).step_by(4) {
            let at = knot(i, rows) - Vec3::Y * 0.03;
            if (i / 4) % 2 == 0 {
                b.tinted(Vec3::new(0.75, 0.9, 0.9));
                b.ball(Mat::LacquerRed, 0.046, at, 7);
            } else {
                b.tinted(Vec3::new(0.5, 0.42, 0.33));
                b.ball(Mat::Planks, 0.046, at, 7);
            }
        }
    }
    b.plain();
    b.solid(
        Mat::Rope,
        Vec3::new(w, top, 0.5),
        Vec3::new(0.0, top * 0.5, 0.0),
        Quat::IDENTITY,
    );
}

/// Sawn timber stacked to season (`p.size.x` long): planks in layers on bearers with laths
/// between, none of a length, the newest still pale; one thrown askew on top and offcuts at
/// the end. [`SAWHORSE`] stands a sawhorse before it with a plank half cut.
pub fn timber_stack(p: &KitPiece, b: &mut Builder) {
    let len = p.size().x.clamp(1.8, 6.0);
    let depth = 0.86;
    let bearers = [-len * 0.36, 0.0, len * 0.36];
    for x in bearers {
        used(b, 0.5, 0.7);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.11, 0.1, depth + 0.1),
            Vec3::new(x + b.rng.s() * 0.03, 0.05, 0.0),
            Quat::from_rotation_y(b.rng.s() * 0.03),
        );
    }
    let layers = 3 + b.rng.pick(2);
    let mut y = 0.1;
    // Sawn this year, or grey from last.
    let plank = |b: &mut Builder| {
        if b.rng.f() < 0.7 {
            let t = b.rng.range(2.0, 2.7);
            b.tinted(Vec3::new(t * 1.22, t, t * 0.68));
        } else {
            used(b, 0.8, 1.15);
        }
        OLD
    };
    for layer in 0..layers {
        let count = if layer + 1 == layers {
            2 + b.rng.pick(2)
        } else {
            4
        };
        let pw = depth / 4.0;
        for k in 0..count {
            let mat = plank(b);
            let l = len * b.rng.range(0.78, 1.0);
            b.bevel(
                mat,
                Vec3::new(l, 0.045, pw - b.rng.range(0.01, 0.03)),
                Vec3::new(
                    b.rng.s() * (len - l) * 0.5,
                    y + 0.0225,
                    -depth * 0.5 + pw * (k as f32 + 0.5) + b.rng.s() * 0.008,
                ),
                Quat::from_rotation_y(b.rng.s() * 0.012),
            );
        }
        y += 0.045;
        if layer + 1 < layers {
            for x in bearers {
                used(b, 0.9, 1.3);
                b.cube(
                    OLD,
                    Vec3::new(0.035, 0.02, depth + b.rng.s() * 0.06),
                    Vec3::new(x + b.rng.s() * 0.05, y + 0.01, 0.0),
                );
            }
            y += 0.02;
        }
    }
    // One thrown down askew on top.
    let mat = plank(b);
    b.bevel(
        mat,
        Vec3::new(len * 0.7, 0.045, 0.2),
        Vec3::new(len * 0.08, y + 0.024, 0.02),
        Quat::from_rotation_y(0.16 + b.rng.s() * 0.08) * Quat::from_rotation_z(0.012),
    );
    // Offcuts at the end.
    for _ in 0..6 {
        let mat = plank(b);
        let l = b.rng.range(0.22, 0.6);
        b.bevel(
            mat,
            Vec3::new(l, 0.045, b.rng.range(0.12, 0.2)),
            Vec3::new(
                len * 0.5 + 0.32 + b.rng.s() * 0.22,
                0.023 + 0.045 * b.rng.pick(2) as f32,
                b.rng.s() * 0.3,
            ),
            Quat::from_rotation_y(b.rng.f() * PI),
        );
    }
    b.plain();
    b.solid(
        Mat::Planks,
        Vec3::new(len, y, depth),
        Vec3::new(0.0, y * 0.5, 0.0),
        Quat::IDENTITY,
    );
    if p.flags & SAWHORSE != 0 {
        let at = Vec3::new(-len * 0.12, 0.0, depth * 0.5 + 0.75);
        b.at(at, Quat::from_rotation_y(0.12), |b| {
            used(b, 0.85, 1.2);
            b.bevel(
                Mat::Beam,
                Vec3::new(1.15, 0.09, 0.1),
                Vec3::new(0.0, 0.6, 0.0),
                Quat::IDENTITY,
            );
            for e in [-1.0f32, 1.0] {
                for s in [-1.0f32, 1.0] {
                    used(b, 0.85, 1.2);
                    b.beam(
                        Mat::Beam,
                        Vec3::new(e * 0.52, 0.0, s * 0.3),
                        Vec3::new(e * 0.42, 0.58, s * 0.03),
                        0.06,
                        0.05,
                    );
                }
            }
            // The plank on it, cut half through, its sawdust under the cut.
            let t = b.rng.range(2.2, 2.6);
            b.tinted(Vec3::new(t * 1.22, t, t * 0.68));
            b.bevel(
                OLD,
                Vec3::new(2.3, 0.045, 0.21),
                Vec3::new(0.35, 0.668, 0.0),
                Quat::from_rotation_y(FRAC_PI_2 * 0.08),
            );
            b.tinted(Vec3::new(2.9, 2.3, 1.5));
            b.add(
                OLD,
                &cylinder(0.22, 0.04, 0.05, 9),
                Vec3::new(0.78, 0.018, 0.05),
                Quat::IDENTITY,
            );
            b.plain();
            b.solid(
                Mat::Beam,
                Vec3::new(1.15, 0.64, 0.5),
                Vec3::new(0.0, 0.32, 0.0),
                Quat::IDENTITY,
            );
        });
    }
}

/// A street cook's stand: a sooted clay stove with its fire showing at the mouth and round
/// the pot, broth in the pot and a ladle, kindling by it; a plank table with bowls, a jug
/// and flat bread; a stool, and a paper lantern on a cane over it all.
pub fn cook_stand(_p: &KitPiece, b: &mut Builder) {
    let stove = Vec3::new(-0.5, 0.0, 0.0);
    // Three bricks under the drum.
    for k in 0..3 {
        let a = TAU * k as f32 / 3.0 + 0.5;
        b.vary(0.15);
        b.cube_r(
            Mat::Brick,
            Vec3::new(0.2, 0.07, 0.1),
            stove + Vec3::new(a.cos() * 0.2, 0.035, a.sin() * 0.2),
            Quat::from_rotation_y(-a),
        );
    }
    let soot = Vec3::new(0.42, 0.34, 0.3);
    b.tinted(soot);
    b.add(
        Mat::ClayTile,
        &cylinder(0.31, 0.27, 0.5, 14),
        stove + Vec3::Y * 0.32,
        Quat::IDENTITY,
    );
    b.tinted(soot * 0.7);
    b.add(
        Mat::ClayTile,
        &torus(0.265, 0.03, 14),
        stove + Vec3::Y * 0.57,
        Quat::IDENTITY,
    );
    // The fire mouth: a black arch on the front and the coals in it.
    b.tinted(Vec3::splat(0.25));
    b.cube(
        Mat::Lacquer,
        Vec3::new(0.2, 0.17, 0.03),
        stove + Vec3::new(0.0, 0.2, 0.29),
    );
    b.plain();
    b.cube(
        Mat::Ember,
        Vec3::new(0.15, 0.07, 0.012),
        stove + Vec3::new(0.0, 0.16, 0.302),
    );
    b.add(
        Mat::Ember,
        &cylinder(0.25, 0.25, 0.008, 12),
        stove + Vec3::Y * 0.575,
        Quat::IDENTITY,
    );
    // The pot, its broth and a ladle.
    b.add(
        Mat::Iron,
        &cylinder(0.19, 0.3, 0.14, 14),
        stove + Vec3::Y * 0.65,
        Quat::IDENTITY,
    );
    b.add(
        Mat::Iron,
        &torus(0.3, 0.012, 14),
        stove + Vec3::Y * 0.72,
        Quat::IDENTITY,
    );
    b.tinted(Vec3::new(2.4, 1.5, 0.6));
    b.add(
        Mat::Liquor,
        &cylinder(0.28, 0.28, 0.006, 14),
        stove + Vec3::Y * 0.7,
        Quat::IDENTITY,
    );
    b.plain();
    b.rod(
        OLD,
        stove + Vec3::new(0.1, 0.7, 0.05),
        stove + Vec3::new(0.36, 0.95, 0.22),
        0.012,
        5,
    );
    // Kindling split small, in a heap by the mouth.
    for _ in 0..7 {
        b.vary(0.2);
        let at = stove + Vec3::new(b.rng.s() * 0.16, 0.03 + b.rng.f() * 0.07, 0.55);
        let turn = Quat::from_rotation_y(b.rng.s() * 0.5) * Quat::from_rotation_z(FRAC_PI_2);
        b.add(
            Mat::Bark,
            &cylinder(0.025, 0.02, b.rng.range(0.3, 0.42), 5),
            at,
            turn,
        );
    }
    b.plain();
    b.solid(
        Mat::ClayTile,
        Vec3::new(0.6, 0.7, 0.6),
        stove + Vec3::Y * 0.35,
        Quat::IDENTITY,
    );
    // The table: two planks on trestle legs.
    let table = Vec3::new(0.55, 0.0, 0.0);
    let th = 0.74;
    for z in [-0.125f32, 0.125] {
        used(b, 0.9, 1.3);
        b.bevel(
            OLD,
            Vec3::new(1.08 + b.rng.s() * 0.04, 0.04, 0.245),
            table + Vec3::new(b.rng.s() * 0.02, th - 0.02, z),
            Quat::from_rotation_y(b.rng.s() * 0.01),
        );
    }
    for e in [-1.0f32, 1.0] {
        for s in [-1.0f32, 1.0] {
            used(b, 0.85, 1.2);
            b.beam(
                OLD,
                table + Vec3::new(e * 0.42, 0.0, s * 0.27),
                table + Vec3::new(e * 0.4, th - 0.04, s * 0.06),
                0.05,
                0.04,
            );
        }
    }
    b.solid(
        OLD,
        Vec3::new(1.08, th, 0.5),
        table + Vec3::Y * (th * 0.5),
        Quat::IDENTITY,
    );
    // Bowls in a stack and set out, a jug, and flat bread on a board.
    for k in 0..4 {
        bowl(
            b,
            table + Vec3::new(-0.38, th + k as f32 * 0.022, -0.1),
            0.075,
            0.4,
        );
    }
    for (x, z) in [(-0.18, 0.1), (0.02, 0.12), (-0.12, -0.12)] {
        bowl(b, table + Vec3::new(x, th, z), 0.07, 0.42);
    }
    jug(
        b,
        table + Vec3::new(0.42, th, -0.1),
        1.05,
        2.0,
        Vec3::new(0.24, 0.3, 0.26),
    );
    used(b, 1.2, 1.5);
    b.cube_r(
        OLD,
        Vec3::new(0.34, 0.02, 0.26),
        table + Vec3::new(0.22, th + 0.01, 0.1),
        Quat::from_rotation_y(0.15),
    );
    for k in 0..3 {
        b.tinted(Vec3::new(0.42, 0.31, 0.17) * b.rng.range(0.85, 1.1));
        b.add(
            Mat::Hay,
            &cylinder(0.1, 0.105, 0.014, 10),
            table + Vec3::new(0.22 + b.rng.s() * 0.02, th + 0.028 + k as f32 * 0.015, 0.1),
            Quat::IDENTITY,
        );
    }
    b.plain();
    stool(b, Vec3::new(0.5, 0.0, -0.55), 0.42);
    // The lantern on its cane, lashed to the table's end.
    let foot = table + Vec3::new(0.62, 0.0, -0.2);
    let head = foot + Vec3::new(0.05, 2.15, 0.02);
    b.tinted(Vec3::splat(0.8));
    b.rod(Mat::Bamboo, foot, head, 0.022, 6);
    let tip = head + Vec3::new(-0.42, 0.08, 0.12);
    b.rod(Mat::Bamboo, head - Vec3::Y * 0.04, tip, 0.014, 5);
    b.plain();
    b.rod(Mat::Iron, tip, tip - Vec3::Y * 0.12, 0.006, 4);
    lantern_body(b, tip - Vec3::Y * 0.4);
}

/// A shop's emblem, flat, in the XY plane about the origin and facing +z.
fn emblem(b: &mut Builder, kind: u32) {
    let flat = Quat::from_rotation_x(FRAC_PI_2);
    let t = 0.012;
    match kind % 6 {
        // A tankard, foam on it: an alehouse.
        0 => {
            b.tinted(Vec3::splat(1.5));
            b.cube(
                Mat::Lead,
                Vec3::new(0.13, 0.17, t),
                Vec3::new(-0.025, -0.02, 0.0),
            );
            b.add(
                Mat::Lead,
                &torus(0.045, 0.012, 10),
                Vec3::new(0.06, -0.02, 0.0),
                flat,
            );
            b.tinted(Vec3::splat(0.6));
            for (x, r) in [(-0.065, 0.032), (-0.02, 0.04), (0.025, 0.03)] {
                b.add(
                    Mat::Linen,
                    &cylinder(r, r, t, 9),
                    Vec3::new(x, 0.075, 0.0),
                    flat,
                );
            }
        }
        // A key: a locksmith, or rooms to let.
        1 => {
            b.tinted(Vec3::splat(0.85));
            b.add(
                Mat::Gold,
                &torus(0.05, 0.014, 12),
                Vec3::new(-0.1, 0.0, 0.0),
                flat,
            );
            b.cube(
                Mat::Gold,
                Vec3::new(0.2, 0.024, t),
                Vec3::new(0.045, 0.0, 0.0),
            );
            b.cube(
                Mat::Gold,
                Vec3::new(0.024, 0.06, t),
                Vec3::new(0.125, -0.035, 0.0),
            );
            b.cube(
                Mat::Gold,
                Vec3::new(0.024, 0.045, t),
                Vec3::new(0.08, -0.03, 0.0),
            );
        }
        // A jar: an oil seller, a potter.
        2 => {
            b.tinted(Vec3::new(0.62, 0.42, 0.28));
            b.prism(
                Mat::ClayTile,
                &[
                    Vec2::new(-0.05, -0.11),
                    Vec2::new(0.05, -0.11),
                    Vec2::new(0.1, -0.03),
                    Vec2::new(0.085, 0.045),
                    Vec2::new(0.035, 0.08),
                    Vec2::new(-0.035, 0.08),
                    Vec2::new(-0.085, 0.045),
                    Vec2::new(-0.1, -0.03),
                ],
                t,
                Vec3::ZERO,
                Quat::IDENTITY,
            );
            b.cube(
                Mat::ClayTile,
                Vec3::new(0.06, 0.04, t),
                Vec3::new(0.0, 0.095, 0.0),
            );
            b.cube(
                Mat::ClayTile,
                Vec3::new(0.095, 0.02, t),
                Vec3::new(0.0, 0.12, 0.0),
            );
        }
        // An anchor: a chandler.
        3 => {
            b.tinted(Vec3::splat(0.6));
            b.cube(
                Mat::Iron,
                Vec3::new(0.024, 0.23, t),
                Vec3::new(0.0, 0.0, 0.0),
            );
            b.cube(
                Mat::Iron,
                Vec3::new(0.13, 0.022, t),
                Vec3::new(0.0, 0.075, 0.0),
            );
            b.add(
                Mat::Iron,
                &torus(0.026, 0.009, 10),
                Vec3::new(0.0, 0.135, 0.0),
                flat,
            );
            for e in [-1.0f32, 1.0] {
                b.cube_r(
                    Mat::Iron,
                    Vec3::new(0.13, 0.024, t),
                    Vec3::new(e * 0.045, -0.085, 0.0),
                    Quat::from_rotation_z(-e * 0.75),
                );
            }
        }
        // A boot: a cobbler. A tall shaft with a turned cuff, a foot with a rounded toe, a
        // dark sole and heel.
        4 => {
            b.tinted(Vec3::new(0.5, 0.33, 0.22));
            b.prism(
                Mat::Beam,
                &[
                    Vec2::new(-0.08, -0.03),
                    Vec2::new(0.0, -0.03),
                    Vec2::new(0.012, 0.1),
                    Vec2::new(-0.092, 0.1),
                ],
                t,
                Vec3::ZERO,
                Quat::IDENTITY,
            );
            b.prism(
                Mat::Beam,
                &[
                    Vec2::new(-0.08, -0.1),
                    Vec2::new(0.1, -0.1),
                    Vec2::new(0.128, -0.078),
                    Vec2::new(0.122, -0.05),
                    Vec2::new(0.08, -0.022),
                    Vec2::new(0.0, -0.005),
                    Vec2::new(-0.08, -0.005),
                ],
                t,
                Vec3::ZERO,
                Quat::IDENTITY,
            );
            b.tinted(Vec3::new(0.85, 0.62, 0.4));
            b.cube(
                Mat::Beam,
                Vec3::new(0.118, 0.034, t + 0.004),
                Vec3::new(-0.04, 0.105, 0.0),
            );
            b.tinted(Vec3::splat(0.22));
            b.cube(
                Mat::Beam,
                Vec3::new(0.21, 0.014, t),
                Vec3::new(0.024, -0.107, 0.0),
            );
            b.cube(
                Mat::Beam,
                Vec3::new(0.058, 0.03, t),
                Vec3::new(-0.052, -0.128, 0.0),
            );
        }
        // A loaf, slashed: a baker.
        _ => {
            let crust: Vec<Vec2> = (0..14)
                .map(|k| {
                    let a = TAU * k as f32 / 14.0;
                    Vec2::new(a.cos() * 0.14, a.sin() * 0.078)
                })
                .collect();
            b.tinted(Vec3::new(0.66, 0.43, 0.2));
            b.prism(Mat::Linen, &crust, t * 2.0, Vec3::ZERO, Quat::IDENTITY);
            b.tinted(Vec3::new(0.3, 0.17, 0.07));
            for x in [-0.07f32, 0.0, 0.07] {
                b.cube_r(
                    Mat::Linen,
                    Vec3::new(0.014, 0.085, t * 2.0 + 0.004),
                    Vec3::new(x, 0.0, 0.0),
                    Quat::from_rotation_z(-0.45),
                );
            }
        }
    }
    b.plain();
}

/// A shop's sign on its own post: a lacquered post with a braced arm out over the lane
/// (+z), and under the arm a painted board on two iron hangers with the trade's emblem on
/// both faces (the seed picks the trade: alehouse, locksmith, oil seller, chandler,
/// cobbler, baker). [`SIGN_LANTERN`] hangs a paper lantern from the arm's end.
pub fn shop_sign(p: &KitPiece, b: &mut Builder) {
    let kind = p.seed % 25 % 6;
    let h = p.size().y.clamp(2.4, 4.0);
    let arm = h - 0.22;
    b.vary(0.08);
    b.bevel(
        Mat::Lacquer,
        Vec3::new(0.28, 0.1, 0.28),
        Vec3::new(0.0, 0.05, 0.0),
        Quat::IDENTITY,
    );
    b.bevel(
        Mat::Lacquer,
        Vec3::new(0.12, h, 0.12),
        Vec3::new(0.0, h * 0.5, 0.0),
        Quat::from_rotation_y(b.rng.s() * 0.05),
    );
    b.plain();
    b.cube(
        Mat::LacquerRed,
        Vec3::new(0.128, 0.07, 0.128),
        Vec3::new(0.0, 1.25, 0.0),
    );
    b.solid(
        Mat::Lacquer,
        Vec3::new(0.14, h, 0.14),
        Vec3::new(0.0, h * 0.5, 0.0),
        Quat::IDENTITY,
    );
    let reach = if p.flags & SIGN_LANTERN != 0 {
        1.5
    } else {
        1.08
    };
    b.bevel(
        Mat::Lacquer,
        Vec3::new(0.07, 0.07, reach + 0.1),
        Vec3::new(0.0, arm, reach * 0.5 - 0.05),
        Quat::IDENTITY,
    );
    b.rod(
        Mat::Iron,
        Vec3::new(0.0, arm - 0.42, 0.05),
        Vec3::new(0.0, arm - 0.02, 0.46),
        0.012,
        5,
    );
    // The board, swung a little out of true by the last wind.
    let swing = b.rng.s() * 0.05;
    let (bw, bh) = (0.74, 0.56);
    let field = [
        (Mat::Shutter, Vec3::new(0.62, 0.7, 0.62)),
        (Mat::LacquerRed, Vec3::new(0.7, 0.7, 0.7)),
        (Mat::Banner, Vec3::new(1.0, 1.0, 1.0)),
        (Mat::Canvas, Vec3::new(0.4, 0.38, 0.33)),
        (Mat::AwningGold, Vec3::new(0.55, 0.5, 0.4)),
        (Mat::Lacquer, Vec3::new(1.4, 1.3, 1.2)),
    ][kind as usize];
    b.at(
        Vec3::new(0.0, arm - 0.1, 0.6),
        Quat::from_rotation_z(swing),
        |b| {
            for z in [-0.27f32, 0.27] {
                b.rod(
                    Mat::Iron,
                    Vec3::new(0.0, 0.07, z),
                    Vec3::new(0.0, -0.06, z),
                    0.008,
                    4,
                );
            }
            let mid = Vec3::new(0.0, -0.06 - bh * 0.5, 0.0);
            b.tinted(field.1 * b.rng.range(0.85, 1.1));
            b.cube(field.0, Vec3::new(0.026, bh, bw), mid);
            // A lacquered frame round it.
            b.tinted(Vec3::splat(0.9));
            for e in [-1.0f32, 1.0] {
                b.cube(
                    Mat::Lacquer,
                    Vec3::new(0.04, 0.03, bw + 0.04),
                    mid + Vec3::Y * (e * (bh * 0.5 + 0.005)),
                );
                b.cube(
                    Mat::Lacquer,
                    Vec3::new(0.04, bh + 0.04, 0.03),
                    mid + Vec3::Z * (e * (bw * 0.5 + 0.005)),
                );
            }
            b.plain();
            // The emblem, half as big again as it is drawn, on both faces.
            let mut art = Builder::new(0);
            emblem(&mut art, kind);
            for (mat, _, mesh) in &mut art.meshes {
                for v in &mut mesh.vertices {
                    v.position = v.position.map(|c| c * 1.5);
                }
                for e in [-1.0f32, 1.0] {
                    b.add(
                        *mat,
                        mesh,
                        mid + Vec3::X * (e * 0.022),
                        Quat::from_rotation_y(e * FRAC_PI_2),
                    );
                }
            }
        },
    );
    if p.flags & SIGN_LANTERN != 0 {
        let hang = Vec3::new(0.0, arm - 0.035, reach - 0.06);
        b.rod(Mat::Iron, hang, hang - Vec3::Y * 0.14, 0.006, 4);
        lantern_body(b, hang - Vec3::Y * 0.42);
    }
}
