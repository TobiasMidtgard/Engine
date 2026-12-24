//! Village pieces built in detail: the well, fences in every style, a hand cart, hay bales
//! and a woodpile.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::{cylinder, torus};
use engine_render::{Mesh, Vertex};

use super::aloft::{GREYED, oak, planks};
use super::doorway::kind_of;
use super::home::cask_of;
use crate::build::Builder;
use crate::mats::Mat;
use crate::{KitPiece, Style};

/// A bucket of staves and iron hoops standing at `at` (its foot), `r` round.
pub fn bucket(b: &mut Builder, at: Vec3, r: f32, h: f32) {
    pail(b, at, r, h, Mat::Planks, 1.0);
}

/// [`bucket`] in the wood `mat`, `shade` times its colour.
pub fn pail(b: &mut Builder, at: Vec3, r: f32, h: f32, mat: Mat, shade: f32) {
    let n = 12;
    for i in 0..n {
        let a = TAU * i as f32 / n as f32;
        let rr = r * 0.92;
        b.vary(0.1);
        b.tint *= shade;
        b.cube_r(
            mat,
            Vec3::new(2.0 * rr * (PI / n as f32).tan() + 0.006, h, 0.03),
            at + Vec3::new(a.cos() * rr, h * 0.5, -a.sin() * rr),
            Quat::from_rotation_y(a + FRAC_PI_2),
        );
    }
    b.tinted(Vec3::splat(shade));
    b.add(
        mat,
        &cylinder(r * 0.88, r * 0.88, 0.03, 12),
        at + Vec3::Y * 0.04,
        Quat::IDENTITY,
    );
    b.plain();
    for y in [0.12, h - 0.1] {
        b.add(
            Mat::Iron,
            &torus(r * 0.95, 0.012, 16),
            at + Vec3::Y * y,
            Quat::IDENTITY,
        );
    }
    b.add(
        Mat::Iron,
        &torus(r * 0.9, 0.01, 16),
        at + Vec3::Y * h,
        Quat::from_rotation_x(FRAC_PI_2),
    );
}

/// A stone well: a round shaft wall of stones with a capping ring, dark water deep inside,
/// two posts carrying a windlass with rope, crank and bucket, a little roof over it and
/// flagstones round its foot.
pub fn well(p: &KitPiece, b: &mut Builder) {
    let r = 1.0;
    let skin = 0.3;
    let (post_mat, trim) = match p.style {
        Style::Lacquer => (Mat::Lacquer, Mat::LacquerRed),
        _ => (Mat::Beam, Mat::Beam),
    };
    let stone = if p.style == Style::Castle {
        Mat::Ashlar
    } else {
        Mat::Stone
    };
    // Flagstones round the foot.
    let n = 14;
    for i in 0..n {
        let a = TAU * i as f32 / n as f32 + 0.1;
        b.vary(0.1);
        b.cube_r(
            Mat::Footing,
            Vec3::new(2.0 * 1.35 * (PI / n as f32).tan() - 0.03, 0.08, 0.62),
            Vec3::new(a.cos() * 1.3, 0.04, -a.sin() * 1.3),
            Quat::from_rotation_y(a + FRAC_PI_2),
        );
    }
    // The shaft wall: four courses of stones in a broken bond, then a capping ring.
    let courses = 4;
    let ch = 0.24;
    for k in 0..courses {
        let m = 13 + k % 2;
        let a0 = if k % 2 == 0 { 0.0 } else { PI / m as f32 };
        for i in 0..m {
            let a = a0 + TAU * i as f32 / m as f32 + b.rng.s() * 0.03;
            let rr = r - skin * 0.5;
            let w = 2.0 * r * (PI / m as f32).tan() - 0.035;
            b.vary(0.14);
            b.bevel(
                stone,
                Vec3::new(w, ch - 0.02, skin + b.rng.range(-0.02, 0.03)),
                Vec3::new(a.cos() * rr, 0.08 + ch * (k as f32 + 0.5), -a.sin() * rr),
                Quat::from_rotation_y(a + FRAC_PI_2),
            );
        }
    }
    let top = 0.08 + ch * courses as f32;
    let m = 10;
    for i in 0..m {
        let a = TAU * i as f32 / m as f32 + 0.15;
        let rr = r - skin * 0.5 + 0.02;
        b.vary(0.06);
        b.bevel(
            Mat::Ashlar,
            Vec3::new(
                2.0 * (r + 0.05) * (PI / m as f32).tan() - 0.02,
                0.12,
                skin + 0.1,
            ),
            Vec3::new(a.cos() * rr, top + 0.06, -a.sin() * rr),
            Quat::from_rotation_y(a + FRAC_PI_2),
        );
    }
    b.plain();
    // The dark inside and the water far down.
    b.add(
        Mat::Mortar,
        &cylinder(r - skin + 0.01, r - skin + 0.01, top - 0.1, 16),
        Vec3::new(0.0, (top - 0.1) * 0.5 + 0.1, 0.0),
        Quat::IDENTITY,
    );
    b.add(
        Mat::DarkWater,
        &cylinder(r - skin, r - skin, 0.02, 16),
        Vec3::new(0.0, top - 0.04, 0.0),
        Quat::IDENTITY,
    );
    b.solid(
        Mat::Stone,
        Vec3::new(2.0 * r, top + 0.12, 1.4 * r),
        Vec3::new(0.0, (top + 0.12) * 0.5, 0.0),
        Quat::IDENTITY,
    );
    b.solid(
        Mat::Stone,
        Vec3::new(1.4 * r, top + 0.12, 2.0 * r),
        Vec3::new(0.0, (top + 0.12) * 0.5, 0.0),
        Quat::IDENTITY,
    );
    // Posts on the rim, braced.
    let ph = 2.55;
    let px = r - skin * 0.5;
    for e in [-1.0f32, 1.0] {
        b.vary(0.06);
        b.bevel(
            post_mat,
            Vec3::new(0.15, ph - top, 0.15),
            Vec3::new(e * px, top + (ph - top) * 0.5, 0.0),
            Quat::IDENTITY,
        );
        b.solid(
            post_mat,
            Vec3::new(0.15, ph, 0.15),
            Vec3::new(e * px, ph * 0.5, 0.0),
            Quat::IDENTITY,
        );
        for s in [-1.0f32, 1.0] {
            b.vary(0.06);
            b.beam(
                trim,
                Vec3::new(e * px, top + 0.15, s * 0.5),
                Vec3::new(e * px, top + 0.7, 0.0),
                0.08,
                0.08,
            );
        }
    }
    b.plain();
    // The windlass: a log on iron pins with the rope wound on, a crank on one end.
    let wy = 1.75;
    b.add(
        Mat::Bark,
        &cylinder(0.1, 0.1, 2.0 * px - 0.2, 10),
        Vec3::new(0.0, wy, 0.0),
        Quat::from_rotation_z(FRAC_PI_2),
    );
    b.add(
        Mat::Rope,
        &cylinder(0.135, 0.135, 0.42, 12),
        Vec3::new(-0.1, wy, 0.0),
        Quat::from_rotation_z(FRAC_PI_2),
    );
    let cx = px + 0.12;
    b.rod(
        Mat::Iron,
        Vec3::new(px - 0.1, wy, 0.0),
        Vec3::new(cx + 0.05, wy, 0.0),
        0.025,
        6,
    );
    b.rod(
        Mat::Iron,
        Vec3::new(cx, wy, 0.0),
        Vec3::new(cx, wy - 0.35, 0.12),
        0.02,
        6,
    );
    b.rod(
        Mat::Iron,
        Vec3::new(cx, wy - 0.35, 0.12),
        Vec3::new(cx + 0.2, wy - 0.35, 0.12),
        0.025,
        6,
    );
    b.add(
        Mat::Beam,
        &cylinder(0.03, 0.03, 0.14, 6),
        Vec3::new(cx + 0.17, wy - 0.35, 0.12),
        Quat::from_rotation_z(FRAC_PI_2),
    );
    // The rope down to the bucket, which stands on the rim.
    let bucket_at = Vec3::new(0.25, top + 0.12, r - skin * 0.5);
    b.rod(
        Mat::Rope,
        Vec3::new(0.05, wy - 0.13, 0.0),
        bucket_at + Vec3::new(0.0, 0.42, -0.02),
        0.016,
        5,
    );
    bucket(b, bucket_at, 0.16, 0.3);
    // The roof over it: a small open-gabled roof on a tie beam.
    b.bevel(
        trim,
        Vec3::new(2.0 * px + 0.3, 0.14, 0.14),
        Vec3::new(0.0, ph + 0.07, 0.0),
        Quat::IDENTITY,
    );
    let mut roof = KitPiece::new("roof", p.style)
        .cover(p.cover)
        .seed(p.seed)
        .flags(super::roofs::OPEN);
    roof.size = [2.0 * px + 0.2, 0.0, 1.5];
    b.at(Vec3::new(0.0, ph + 0.14, 0.0), Quat::IDENTITY, |b| {
        super::roofs::roof(&roof, b)
    });
}

/// A fence along a cell edge (`p.size.x` long): post and rail (timber), a dry-stone wall
/// (stone), a crenellated yard wall (castle) or posts with a rope rail (Vantress).
pub fn fence(p: &KitPiece, b: &mut Builder) {
    let len = p.size().x;
    let half = len * 0.5;
    match p.style {
        Style::Timber => {
            let picked = p.paint.beams > 0;
            let n = ((len / 2.0).round() as usize).max(1);
            let xs: Vec<f32> = (0..=n).map(|i| -half + len * i as f32 / n as f32).collect();
            for &x in &xs {
                let x = x.clamp(-half + 0.06, half - 0.06);
                b.outdoors(picked, 0.15);
                b.bevel(
                    Mat::Beam,
                    Vec3::new(0.13, 1.25, 0.13),
                    Vec3::new(x, 0.62, 0.0),
                    Quat::from_rotation_z(b.rng.s() * 0.03),
                );
                b.post(Mat::Beam, 0.07, 0.0, 0.08, Vec3::new(x, 1.25, 0.0), 4);
            }
            for w in xs.windows(2) {
                for y in [0.38f32, 0.72, 1.06] {
                    let sag = b.rng.range(-0.03, 0.03);
                    b.outdoors(picked, 0.15);
                    b.beam(
                        Mat::Beam,
                        Vec3::new(w[0] + 0.04, y + sag, 0.08),
                        Vec3::new(w[1] - 0.04, y - sag, 0.08),
                        0.09,
                        0.06,
                    );
                }
            }
            b.plain();
            b.solid(
                Mat::Beam,
                Vec3::new(len, 1.2, 0.2),
                Vec3::new(0.0, 0.6, 0.0),
                Quat::IDENTITY,
            );
        }
        Style::Stone => {
            // Dry-stone: two faces battered in, through-stones, upright copes on top.
            let h = 1.0;
            let mut y = 0.0;
            let mut row = 0;
            while y < h - 0.05 {
                let ch = b.rng.range(0.17, 0.26).min(h - y);
                let f = y / h;
                let width = 0.72 - 0.24 * f;
                for side in [-1.0f32, 1.0] {
                    let mut x = -half - if row % 2 == 1 { 0.18 } else { 0.0 };
                    while x < half - 0.02 {
                        let w = b.rng.range(0.25, 0.55);
                        let (a, c) = (x.max(-half), (x + w).min(half));
                        x += w;
                        if c - a < 0.08 {
                            continue;
                        }
                        b.vary(0.18);
                        b.bevel(
                            Mat::Stone,
                            Vec3::new(c - a - 0.02, ch - 0.02, 0.24),
                            Vec3::new(
                                (a + c) * 0.5,
                                y + ch * 0.5,
                                side * (width * 0.5 - 0.12) + b.rng.s() * 0.015,
                            ),
                            Quat::from_rotation_z(b.rng.s() * 0.05),
                        );
                    }
                }
                y += ch;
                row += 1;
            }
            b.plain();
            b.cube(
                Mat::Mortar,
                Vec3::new(len, h, 0.4),
                Vec3::new(0.0, h * 0.5, 0.0),
            );
            let mut x = -half + 0.06;
            while x < half - 0.05 {
                let t = b.rng.range(0.07, 0.12);
                b.vary(0.15);
                b.bevel(
                    Mat::Stone,
                    Vec3::new(t, b.rng.range(0.24, 0.34), 0.46),
                    Vec3::new(x, h + 0.13, 0.0),
                    Quat::from_rotation_z(0.25 + b.rng.s() * 0.08),
                );
                x += t + 0.03;
            }
            b.plain();
            b.solid(
                Mat::Stone,
                Vec3::new(len, h + 0.3, 0.6),
                Vec3::new(0.0, (h + 0.3) * 0.5, 0.0),
                Quat::IDENTITY,
            );
        }
        Style::Castle => {
            super::castle::battlements(b, -half, half, 0.0, 0.0, 0.5, 1.1, 1.8);
        }
        Style::Lacquer => {
            let n = ((len / 2.0).round() as usize).max(1);
            let xs: Vec<f32> = (0..=n).map(|i| -half + len * i as f32 / n as f32).collect();
            for &x in &xs {
                let x = x.clamp(-half + 0.07, half - 0.07);
                b.plain();
                b.post(Mat::Lacquer, 0.07, 0.065, 1.05, Vec3::new(x, 0.0, 0.0), 8);
                b.post(
                    Mat::LacquerRed,
                    0.08,
                    0.08,
                    0.08,
                    Vec3::new(x, 0.95, 0.0),
                    8,
                );
                b.ball(Mat::Brass, 0.05, Vec3::new(x, 1.08, 0.0), 8);
            }
            for w in xs.windows(2) {
                for (y, sag) in [(0.95f32, 0.16f32), (0.5, 0.1)] {
                    b.rope(
                        Mat::Rope,
                        Vec3::new(w[0] + 0.07, y, 0.0),
                        Vec3::new(w[1] - 0.07, y, 0.0),
                        sag,
                        0.022,
                    );
                }
            }
            b.solid(
                Mat::Rope,
                Vec3::new(len, 1.0, 0.15),
                Vec3::new(0.0, 0.5, 0.0),
                Quat::IDENTITY,
            );
        }
    }
}

/// A spoked wheel of radius `r` turning about z, its hub at `at`.
fn wheel(b: &mut Builder, at: Vec3, r: f32) {
    let face = Quat::from_rotation_x(FRAC_PI_2);
    b.plain();
    b.add(Mat::Iron, &torus(r, 0.022, 24), at, face);
    oak(b);
    b.add(Mat::Beam, &torus(r - 0.03, 0.04, 24), at, face);
    b.add(Mat::Beam, &cylinder(0.09, 0.09, 0.22, 10), at, face);
    for i in 0..10 {
        let a = TAU * i as f32 / 10.0;
        let d = Vec3::new(a.cos(), a.sin(), 0.0);
        b.rod(Mat::Beam, at + d * 0.08, at + d * (r - 0.05), 0.02, 5);
    }
    b.plain();
}

/// A bag that stands on its foot, as wide at each height as `profile` (radius, height) says:
/// flatter from front to back, lumpy, in folds toward its neck and leaning by `lean`. It is
/// dirty at its foot, dark in its folds and has a seam down one side.
fn bag(profile: &[[f32; 2]], k: f32, lean: f32) -> Mesh {
    const ROUND: usize = 14;
    let mut mesh = Mesh::default();
    for &[r, y] in profile {
        let gathered = ((y - 0.28) / 0.2).clamp(0.0, 1.0);
        for s in 0..=ROUND {
            let a = TAU * s as f32 / ROUND as f32;
            let lumps = 0.035 * (a * 2.0 + k).sin() + 0.03 * (a * 3.0 + y * 9.0 + k * 2.0).sin();
            let folds = 0.12 * gathered * (a * 4.0 + k * 3.0).sin();
            let r = r * (1.0 + lumps + folds);
            let at = Vec3::new(a.cos() * r + lean * y * y, y, a.sin() * r * 0.84);
            // (The weave meets itself: a whole number of its squares goes round.)
            let uv = Vec2::new(s as f32 / ROUND as f32 * 5.0, y / crate::weave::SIDE);
            let mut v = Vertex::new(at, Vec3::Y, uv);
            let damp =
                1.0 - ((y + 0.05 * lumps.signum() * (a * 5.0 + k).sin()) / 0.16).clamp(0.0, 1.0);
            let fold = (-folds * 6.0).clamp(0.0, 0.6);
            let seam = if s % ROUND == 0 { 0.7 } else { 1.0 };
            let shade = (1.0 - 0.45 * damp) * (1.0 - fold) * seam * (1.0 + 2.2 * lumps);
            for (c, own) in v.color.iter_mut().zip([1.0, 0.97, 0.92]) {
                *c = shade * (1.0 - (1.0 - own) * damp);
            }
            mesh.vertices.push(v);
        }
    }
    let row = ROUND as u32 + 1;
    for i in 0..profile.len() as u32 - 1 {
        for s in 0..ROUND as u32 {
            let (a, up) = (i * row + s, (i + 1) * row + s);
            mesh.indices
                .extend_from_slice(&[a, up, a + 1, up, up + 1, a + 1]);
        }
    }
    mesh.compute_normals();
    // One surface where it closes on itself.
    for ring in mesh.vertices.chunks_exact_mut(row as usize) {
        let n = Vec3::from(ring[0].normal) + Vec3::from(ring[ROUND].normal);
        let n = n.normalize_or(Vec3::Y).to_array();
        (ring[0].normal, ring[ROUND].normal) = (n, n);
    }
    mesh
}

/// A grain, a bean, a potato: eight triangles, shaded as if it were round.
fn lump(size: f32) -> Mesh {
    let mut mesh = Mesh::default();
    for n in [Vec3::X, Vec3::Y, Vec3::Z] {
        for n in [n, -n] {
            // (Longer one way than the others.)
            let at = n * size * Vec3::new(1.35, 1.1, 1.1);
            mesh.vertices.push(Vertex::new(at, n, Vec2::ZERO));
        }
    }
    let mut face = |a: u32, b: u32, c: u32| mesh.indices.extend_from_slice(&[a, b, c]);
    for (x, y, z) in [(0, 2, 4), (1, 2, 5), (1, 3, 4), (0, 3, 5)] {
        face(x, y, z);
    }
    for (x, y, z) in [(1, 2, 4), (0, 2, 5), (0, 3, 4), (1, 3, 5)] {
        face(x, z, y);
    }
    mesh
}

/// A full sack of jute with its foot at `foot`, 0.6 m high: tied at the neck, or `open`, its
/// mouth rolled down round a heap of what is in it (a material, its dye, and how big a piece
/// of it is).
pub(super) fn sack(b: &mut Builder, foot: Vec3, rot: Quat, open: Option<(Mat, Vec3, f32)>) {
    let (k, lean) = (b.rng.range(0.0, TAU), b.rng.s() * 0.25);
    b.vary(0.16);
    let body: &[[f32; 2]] = match open {
        None => &[
            [0.15, 0.0],
            [0.2, 0.025],
            [0.232, 0.11],
            [0.228, 0.22],
            [0.205, 0.33],
            [0.155, 0.42],
            [0.085, 0.485],
            [0.045, 0.51],
            [0.078, 0.55],
            [0.108, 0.585],
            [0.02, 0.53],
        ],
        Some(_) => &[
            [0.15, 0.0],
            [0.2, 0.025],
            [0.235, 0.11],
            [0.225, 0.24],
            [0.205, 0.33],
            [0.236, 0.34],
            [0.244, 0.365],
            [0.226, 0.39],
            [0.2, 0.385],
            [0.19, 0.34],
        ],
    };
    b.add(Mat::Sacking, &bag(body, k, lean), foot, rot);
    match open {
        None => {
            b.plain();
            let neck = foot + rot * Vec3::new(lean * 0.26, 0.51, 0.0);
            b.add(Mat::Rope, &cylinder(0.056, 0.056, 0.028, 8), neck, rot);
        }
        Some((of, dye, size)) => {
            let heap = [[0.196, 0.355], [0.15, 0.385], [0.08, 0.405], [0.0, 0.41]];
            b.tinted(dye * 0.55);
            b.add(of, &bag(&heap, k, lean), foot, rot);
            // What lies on top, piece by piece: as many as cover it, out from the middle.
            let n = ((0.0275 / (size * size)) as usize).min(80);
            let one = lump(size);
            for i in 0..n {
                let (t, a) = ((i as f32 + 0.5) / n as f32, i as f32 * 2.399 + k);
                let r = 0.18 * t.sqrt();
                let up = 0.408 - 0.045 * t + b.rng.s() * size * 0.3;
                let at = Vec3::new(a.cos() * r + lean * 0.16, up, a.sin() * r * 0.84);
                b.vary(0.2);
                b.tint *= dye;
                let turn = Quat::from_rotation_y(a * 1.7) * Quat::from_rotation_z(a * 2.3);
                b.add(of, &one, foot + rot * at, rot * turn);
            }
        }
    }
    b.plain();
}

/// A two-wheeled hand cart resting on its legs, grey with weather, with split logs in it or
/// sacks, a barrel and a crate, as its seed picks.
pub fn cart(p: &KitPiece, b: &mut Builder) {
    let bed_y = 0.78;
    let tilt = Quat::from_rotation_z(-0.09);
    wheel(b, Vec3::new(-0.2, 0.62, 0.78), 0.62);
    wheel(b, Vec3::new(-0.2, 0.62, -0.78), 0.62);
    b.rod(
        Mat::Iron,
        Vec3::new(-0.2, 0.62, -0.9),
        Vec3::new(-0.2, 0.62, 0.9),
        0.04,
        6,
    );
    b.at(Vec3::new(-0.2, 0.62, 0.0), tilt, |b| {
        let y = bed_y - 0.62;
        // Bed planks along the cart, side boards on stakes, shafts out the front.
        for i in 0..6 {
            let z = -0.55 + 0.22 * i as f32;
            planks(b);
            b.cube(
                Mat::Planks,
                Vec3::new(1.9, 0.05, 0.21),
                Vec3::new(0.0, y, z),
            );
        }
        b.plain();
        for s in [-1.0f32, 1.0] {
            planks(b);
            b.cube(
                Mat::Planks,
                Vec3::new(1.9, 0.32, 0.04),
                Vec3::new(0.0, y + 0.22, s * 0.64),
            );
            b.cube(
                Mat::Planks,
                Vec3::new(0.04, 0.32, 1.28),
                Vec3::new(s * 0.95, y + 0.22, 0.0),
            );
            oak(b);
            for x in [-0.9f32, 0.0, 0.9] {
                b.cube(
                    Mat::Beam,
                    Vec3::new(0.06, 0.42, 0.06),
                    Vec3::new(x, y + 0.18, s * 0.67),
                );
            }
            b.beam(
                Mat::Beam,
                Vec3::new(-0.9, y - 0.06, s * 0.45),
                Vec3::new(2.1, y - 0.06, s * 0.32),
                0.08,
                0.07,
            );
            b.plain();
        }
        if kind_of(p.seed, 2) == 1 {
            logs(b, y + 0.03);
            return;
        }
        for (at, rot) in [
            (
                Vec3::new(-0.5, y + 0.03, -0.32),
                Quat::from_rotation_x(0.12),
            ),
            (Vec3::new(-0.45, y + 0.03, 0.27), Quat::from_rotation_y(1.3)),
            (Vec3::new(0.2, y + 0.24, 0.04), Quat::from_rotation_z(1.35)),
        ] {
            sack(b, at, rot, None);
        }
        let cask = Vec3::new(0.45, y + 0.03, -0.28);
        b.at(cask, Quat::IDENTITY, |b| {
            cask_of(b, GREYED * 0.72, 0.24, 0.6, 12);
        });
        planks(b);
        b.bevel(
            Mat::Planks,
            Vec3::new(0.45, 0.4, 0.45),
            Vec3::new(0.5, y + 0.23, 0.3),
            Quat::from_rotation_y(0.2),
        );
        b.plain();
    });
    // A leg under the back so it stands level.
    oak(b);
    b.rod(
        Mat::Beam,
        Vec3::new(-1.25, 0.0, 0.0),
        Vec3::new(-1.1, 0.75, 0.0),
        0.04,
        6,
    );
    b.plain();
    b.solid(
        Mat::Planks,
        Vec3::new(2.4, 1.1, 1.4),
        Vec3::new(0.0, 0.55, 0.0),
        Quat::IDENTITY,
    );
}

/// Split logs thrown into the bed of a cart, which is at `y`: a layer across it and fewer on
/// each one above.
fn logs(b: &mut Builder, y: f32) {
    for layer in 0..4 {
        let n = 9 - 2 * layer;
        for i in 0..n {
            let r = b.rng.range(0.07, 0.1);
            let x = (i as f32 - (n - 1) as f32 * 0.5) * 0.19 + b.rng.s() * 0.03;
            let up = y + 0.09 + 0.15 * layer as f32;
            b.vary(0.16);
            b.add(
                Mat::Bark,
                &cylinder(r, r * 0.9, 0.95 + b.rng.s() * 0.12, 6),
                Vec3::new(x, up, b.rng.s() * 0.06),
                Quat::from_rotation_y(b.rng.s() * 0.16)
                    * Quat::from_rotation_x(FRAC_PI_2)
                    * Quat::from_rotation_y(b.rng.f() * TAU),
            );
        }
    }
    b.plain();
}

/// Split logs stacked end-on under a little lean-to roof.
pub fn woodpile(p: &KitPiece, b: &mut Builder) {
    let (len, h) = (2.0, 1.1);
    let mut y = 0.12;
    // Bearers off the ground.
    for z in [-0.15f32, 0.15] {
        b.cube(Mat::Beam, Vec3::new(len, 0.1, 0.1), Vec3::new(0.0, 0.05, z));
    }
    while y < h {
        let mut x = -len * 0.5 + 0.1;
        while x < len * 0.5 - 0.08 {
            let r = b.rng.range(0.06, 0.1);
            b.vary(0.12);
            let rot = Quat::from_rotation_x(FRAC_PI_2) * Quat::from_rotation_y(b.rng.f() * TAU);
            // Split logs: a half-round (6 sides) or quarter, end grain to the front.
            let segs = if b.rng.f() < 0.5 { 5 } else { 7 };
            b.add(
                Mat::Bark,
                &cylinder(r, r, 0.5 + b.rng.s() * 0.03, segs),
                Vec3::new(x + r, y + r, b.rng.s() * 0.02),
                rot,
            );
            x += r * 2.0 + 0.01;
        }
        y += 0.17;
    }
    oak(b);
    for e in [-1.0f32, 1.0] {
        b.cube(
            Mat::Beam,
            Vec3::new(0.1, 1.6, 0.1),
            Vec3::new(e * 1.05, 0.8, -0.35),
        );
        b.cube(
            Mat::Beam,
            Vec3::new(0.1, 1.4, 0.1),
            Vec3::new(e * 1.05, 0.7, 0.35),
        );
    }
    b.plain();
    let mut roof = KitPiece::new("roof", Style::Timber)
        .cover(p.cover)
        .seed(p.seed)
        .flags(super::roofs::LEAN | super::roofs::OPEN);
    roof.size = [2.0, 0.25, 0.7];
    b.at(Vec3::new(0.0, 1.38, 0.0), Quat::IDENTITY, |b| {
        super::roofs::roof(&roof, b)
    });
    b.solid(
        Mat::Bark,
        Vec3::new(2.1, 1.2, 0.6),
        Vec3::new(0.0, 0.6, 0.0),
        Quat::IDENTITY,
    );
}

/// A monument plinth: two footing steps, a die with sunk panels on every face, a moulded
/// base and cornice, `size` wide and high (the statue stands on top at `size.y`). Stone and
/// Castle are pale ashlar, Lacquer black with brass bands and a red cap.
pub fn plinth(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h) = (s.x.max(0.8), s.y.max(0.8));
    let (die, trim, step) = match p.style {
        Style::Lacquer => (Mat::Lacquer, Mat::LacquerRed, Mat::Footing),
        Style::Timber => (Mat::Stone, Mat::Ashlar, Mat::Footing),
        _ => (Mat::Ashlar, Mat::Ashlar, Mat::Footing),
    };
    // Two steps of separate slabs, joints staggered.
    let mut y = 0.0;
    for (k, (ww, hh)) in [(w + 0.9, 0.18), (w + 0.45, 0.18)].into_iter().enumerate() {
        let n = 3 + k;
        let slab = ww / n as f32;
        for i in 0..n {
            for j in 0..n {
                b.vary(0.08);
                let at = Vec3::new(
                    -ww * 0.5 + slab * (i as f32 + 0.5),
                    y + hh * 0.5,
                    -ww * 0.5 + slab * (j as f32 + 0.5),
                );
                b.bevel(
                    step,
                    Vec3::new(slab - 0.012, hh, slab - 0.012),
                    at,
                    Quat::IDENTITY,
                );
            }
        }
        y += hh;
    }
    b.plain();
    // Base moulding: a torus-like roll of two chamfered bands.
    b.bevel(
        trim,
        Vec3::new(w + 0.16, 0.12, w + 0.16),
        Vec3::new(0.0, y + 0.06, 0.0),
        Quat::IDENTITY,
    );
    b.bevel(
        trim,
        Vec3::new(w + 0.06, 0.08, w + 0.06),
        Vec3::new(0.0, y + 0.16, 0.0),
        Quat::IDENTITY,
    );
    y += 0.2;
    // The die, its four faces with a sunk panel framed by a fillet.
    let cap = 0.26;
    let dh = (h - y - cap).max(0.3);
    let die_size = Vec3::new(w - 0.04, dh, w - 0.04);
    b.bevel(
        die,
        die_size,
        Vec3::new(0.0, y + dh * 0.5, 0.0),
        Quat::IDENTITY,
    );
    // Colliders: the steps as one slab, the die and its mouldings as one block.
    b.solid(
        step,
        Vec3::new(w + 0.9, 0.36, w + 0.9),
        Vec3::new(0.0, 0.18, 0.0),
        Quat::IDENTITY,
    );
    b.solid(
        die,
        Vec3::new(w + 0.1, h - 0.36, w + 0.1),
        Vec3::new(0.0, (h + 0.36) * 0.5, 0.0),
        Quat::IDENTITY,
    );
    let frame = if p.style == Style::Lacquer {
        Mat::Brass
    } else {
        trim
    };
    let pw = (w - 0.04) * 0.62;
    let ph = dh * 0.66;
    for k in 0..4 {
        let r = Quat::from_rotation_y(k as f32 * FRAC_PI_2);
        let out = r * Vec3::Z * ((w - 0.04) * 0.5);
        // Frame: four thin raised bars round the panel.
        for (sz, off) in [
            (
                Vec3::new(pw + 0.08, 0.04, 0.025),
                Vec3::new(0.0, ph * 0.5 + 0.02, 0.0),
            ),
            (
                Vec3::new(pw + 0.08, 0.04, 0.025),
                Vec3::new(0.0, -ph * 0.5 - 0.02, 0.0),
            ),
            (
                Vec3::new(0.04, ph, 0.025),
                Vec3::new(pw * 0.5 + 0.02, 0.0, 0.0),
            ),
            (
                Vec3::new(0.04, ph, 0.025),
                Vec3::new(-pw * 0.5 - 0.02, 0.0, 0.0),
            ),
        ] {
            b.cube_r(
                frame,
                sz,
                out + r * (off + Vec3::new(0.0, 0.0, 0.0125)) + Vec3::Y * (y + dh * 0.5),
                r,
            );
        }
        if p.style == Style::Lacquer {
            // A brass laurel roundel in each panel.
            b.add(
                Mat::Brass,
                &cylinder(
                    (pw.min(ph) * 0.28).min(0.2),
                    (pw.min(ph) * 0.28).min(0.2),
                    0.03,
                    20,
                ),
                out + r * Vec3::new(0.0, 0.0, 0.015) + Vec3::Y * (y + dh * 0.5),
                r * Quat::from_rotation_x(FRAC_PI_2),
            );
        }
    }
    if p.style == Style::Lacquer {
        for yy in [y + 0.06, y + dh - 0.06] {
            b.cube(
                Mat::Brass,
                Vec3::new(w - 0.01, 0.04, w - 0.01),
                Vec3::new(0.0, yy, 0.0),
            );
        }
    }
    y += dh;
    // Cornice: a neck, a projecting chamfered slab and a thin top.
    b.bevel(
        trim,
        Vec3::new(w + 0.04, 0.07, w + 0.04),
        Vec3::new(0.0, y + 0.035, 0.0),
        Quat::IDENTITY,
    );
    b.bevel(
        trim,
        Vec3::new(w + 0.22, 0.12, w + 0.22),
        Vec3::new(0.0, y + 0.13, 0.0),
        Quat::IDENTITY,
    );
    b.bevel(
        trim,
        Vec3::new(w + 0.1, 0.07, w + 0.1),
        Vec3::new(0.0, y + 0.225, 0.0),
        Quat::IDENTITY,
    );
}
