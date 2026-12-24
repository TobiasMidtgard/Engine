//! A whole field of the land round a city, cheap enough to lay a hundred of: seen from the
//! city's walls it is a stripe of colour with the furrows showing, and from the lane beside it
//! rows one can walk between.

use std::f32::consts::TAU;

use engine_core::math::{Quat, Vec2, Vec3};

use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;
use crate::pattern::Art;

/// What grows on it, by `seed % KINDS`: bare furrows, young green, cabbages, ripe corn, stubble
/// with haycocks, or pasture.
pub const KINDS: u32 = 6;
/// No hedge along its two sides.
pub const OPEN: u32 = 1;
/// Not a field but a farm track of its size: trodden earth, two ruts and grass between them.
pub const TRACK: u32 = 2;

/// A field `size.x` long and `size.z` wide, its furrows along its length, with a low hedge along
/// two of its sides (the next field has the other two), a gap in each for a gate.
pub fn field(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, w) = (s.x.max(6.0), s.z.max(6.0));
    if p.flags & TRACK != 0 {
        return track(b, s.x.max(2.0), s.z.max(1.5));
    }
    let kind = p.seed % KINDS;
    let ground = |b: &mut Builder, mat: Mat, tint: Vec3| {
        b.tinted(tint);
        b.cube(mat, Vec3::new(l, 0.5, w), Vec3::Y * -0.15);
        b.plain();
    };
    // Rows of `mat`, each `wide` and `tall`, `gap` from one to the next, in lengths that differ.
    let rows = |b: &mut Builder, mat: Mat, tint: Vec3, gap: f32, wide: f32, tall: f32| {
        let n = ((w - 1.6) / gap).floor().max(1.0) as usize;
        for i in 0..n {
            let z = (i as f32 + 0.5 - n as f32 * 0.5) * gap;
            let parts = (l / 16.0).ceil() as usize;
            let each = (l - 2.0) / parts as f32;
            for k in 0..parts {
                let x = (k as f32 + 0.5 - parts as f32 * 0.5) * each;
                b.tinted(tint * b.rng.range(0.86, 1.12));
                let high = tall * b.rng.range(0.88, 1.1);
                b.cube(
                    mat,
                    Vec3::new(each, high, wide),
                    Vec3::new(x, 0.1 + high * 0.5, z),
                );
            }
        }
        b.plain();
    };
    let one = Vec3::ONE;
    match kind {
        0 => {
            ground(b, Mat::Soil, one);
            rows(b, Mat::Soil, one * 1.15, 0.95, 0.5, 0.16);
        }
        1 => {
            ground(b, Mat::Soil, one);
            rows(b, Mat::Crop, Vec3::new(0.36, 0.42, 0.5), 0.95, 0.42, 0.3);
        }
        2 => {
            ground(b, Mat::Soil, one * 0.9);
            rows(b, Mat::Crop, Vec3::new(0.3, 0.42, 0.62), 1.3, 0.8, 0.42);
        }
        3 => {
            // Corn stands as thick as it was sown: broad strips with a hand's breadth between.
            ground(b, Mat::Hay, Vec3::new(0.5, 0.47, 0.4));
            rows(b, Mat::Hay, Vec3::new(0.8, 0.7, 0.55), 2.1, 1.95, 0.95);
        }
        4 => {
            ground(b, Mat::Hay, Vec3::new(0.66, 0.65, 0.6));
            rows(b, Mat::Hay, Vec3::new(0.74, 0.71, 0.62), 1.5, 0.9, 0.1);
            for i in 0..7 {
                let x = ((i as f32 + b.rng.range(0.25, 0.75)) / 7.0 - 0.5) * (l - 6.0);
                let z = b.rng.s() * (w * 0.5 - 4.0);
                b.vary(0.1);
                b.soft(
                    Mat::Hay,
                    Vec3::new(2.3, 2.0, 2.3),
                    0.95,
                    Vec3::new(x, 0.95, z),
                    Quat::from_rotation_y(b.rng.f() * 3.0),
                );
            }
            b.plain();
        }
        _ => ground(b, Mat::Meadow, Vec3::new(1.05, 1.1, 0.9)),
    }
    if p.flags & OPEN != 0 {
        return;
    }
    // The hedges: thorn, no two lengths the same height, a gate's width left out.
    for (long, along, at) in [
        (l, 0.0, Vec3::new(0.0, 0.0, -w * 0.5 + 0.6)),
        (w, 0.25, Vec3::new(-l * 0.5 + 0.6, 0.0, 0.0)),
    ] {
        let turn = Quat::from_rotation_y(along * TAU);
        let gate = b.rng.range(-0.3, 0.3) * long;
        let mut t = -long * 0.5;
        while t < long * 0.5 - 0.4 {
            let each = b.rng.range(1.7, 3.1).min(long * 0.5 - t);
            let mid = t + each * 0.5;
            t += each;
            if (mid - gate).abs() > 2.2 {
                let size = Vec3::new(each, b.rng.range(1.0, 1.75), b.rng.range(0.8, 1.2));
                thorn(b, at + turn * Vec3::X * mid, turn, size);
            }
        }
    }
    b.plain();
}

/// A length of thorn hedge, never clipped: a dark core in a coat of leaves, coarser than the
/// garden's (`garden::hedge`), for a field has eighty meters of it.
fn thorn(b: &mut Builder, foot: Vec3, turn: Quat, size: Vec3) {
    const STEP: f32 = 0.62;
    let Vec3 { x: w, y: h, z: d } = size;
    b.tinted(Vec3::splat(0.3));
    let core = Vec3::new(w + 0.1, h * 0.8, d * 0.55);
    b.cube_r(Mat::Leaves, core, foot + Vec3::Y * (h * 0.44), turn);
    b.plain();
    let (cols, rows) = (
        (w / STEP).round().max(2.0) as usize,
        (h / STEP).round().max(2.0) as usize,
    );
    let leaf = |b: &mut Builder, own: Vec3, out: Quat, light: f32| {
        let lean = Quat::from_rotation_x(b.rng.s() * 0.35) * Quat::from_rotation_y(b.rng.s() * 0.4);
        let roll = Quat::from_rotation_z(b.rng.range(0.0, TAU));
        let wide = Vec2::splat(STEP * b.rng.range(1.45, 1.95));
        let light = light * b.rng.range(0.85, 1.1);
        let away = out * Vec3::Z * (b.rng.s() * 0.1);
        let at = foot + turn * (own + away);
        b.card(Art::Hedge(1), at, turn * out * lean * roll, wide, light);
    };
    for i in 0..cols {
        let x = ((i as f32 + 0.5) / cols as f32 - 0.5) * w;
        for j in 0..rows {
            let v = (j as f32 + 0.5) / rows as f32;
            for side in [0.0, 0.5] {
                let out = Quat::from_rotation_y(side * TAU);
                let own = out * Vec3::new(x, 0.0, d * (0.46 - 0.1 * v)) + Vec3::Y * (v * h);
                leaf(b, own, out, 0.66 + 0.4 * v);
            }
        }
        let up = Quat::from_rotation_x(-TAU * 0.25);
        let y = h * b.rng.range(0.93, 1.04);
        leaf(b, Vec3::new(x, y, b.rng.s() * 0.1), up, 1.1);
    }
}

/// A farm track `l` long and `w` wide.
fn track(b: &mut Builder, l: f32, w: f32) {
    b.tinted(Vec3::new(0.62, 0.56, 0.48));
    b.cube(Mat::Earth, Vec3::new(l, 0.5, w), Vec3::Y * -0.2);
    b.tinted(Vec3::new(0.42, 0.37, 0.31));
    for side in [-1.0, 1.0] {
        let rut = Vec3::new(l, 0.5, 0.42);
        b.cube(Mat::Earth, rut, Vec3::new(0.0, -0.19, side * w * 0.22));
    }
    b.tinted(Vec3::new(0.95, 1.0, 0.85));
    b.cube(Mat::Meadow, Vec3::new(l, 0.5, w * 0.2), Vec3::Y * -0.18);
    b.plain();
}
