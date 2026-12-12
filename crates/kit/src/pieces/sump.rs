//! What floats on a swamp city's water and runs into it: mats of duckweed, of grey-brown
//! scum and of oil lying on the surface, and the drains that feed them. Vantress stands in a
//! sump, and its channels show it.
//!
//! A mat's origin is on the water, in its middle; it has no collider and casts no shadow.

use std::f32::consts::TAU;

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::{Mesh, Vertex};

use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;

/// What a [`scum`] mat is, in its flags.
pub const DUCKWEED: u32 = 0;
pub const FOAM: u32 = 1;
pub const SLICK: u32 = 2;

/// How high a mat lies over the still water, meters: clear of the ripples' troughs.
const FLOAT: f32 = 0.012;

/// One flat patch: an uneven round of `n` corners, `rx` by `rz`, the `k`th of its mat (each
/// a hair higher than the last, so that overlapping patches do not flicker). Only its top is
/// made: it lies on the water.
fn patch(b: &mut Builder, mat: Mat, at: Vec2, rx: f32, rz: f32, n: usize, k: usize) {
    let a0 = b.rng.f() * TAU;
    let y = FLOAT + 0.00004 * k as f32;
    let mut mesh = Mesh::default();
    for i in 0..n {
        let a = a0 + TAU * i as f32 / n as f32;
        let r = 1.0 + b.rng.s() * 0.16;
        let p = Vec3::new(at.x + a.cos() * rx * r, y, at.y - a.sin() * rz * r);
        mesh.vertices
            .push(Vertex::new(p, Vec3::Y, Vec2::new(p.x, p.z)));
    }
    for i in 1..n as u32 - 1 {
        mesh.indices.extend_from_slice(&[0, i, i + 1]);
    }
    b.add(mat, &mesh, Vec3::ZERO, Quat::IDENTITY);
}

/// A mat `lx` by `lz` round `mid` (on the water plane, x and z): a few broad patches for its
/// body, then leaf clusters in their hundreds, thick in the middle and thinning to single
/// flecks adrift past its edge, so that it has no outline to speak of.
fn mat_of(b: &mut Builder, mat: Mat, mid: Vec2, lx: f32, lz: f32, shade: f32) {
    let tint = |b: &mut Builder| {
        if mat == Mat::Slick {
            // Oil shows its colours: each patch leans toward another of them.
            let hue = b.rng.f() * TAU;
            let c = |o: f32| 1.0 + 0.45 * (hue + o).cos();
            b.tinted(Vec3::new(c(0.0), c(2.1), c(4.2)));
        } else {
            // Mottled: a cluster in three lies thin and wet and so darker, one in eight has
            // dried to a paler crust; none is quite the colour of the next.
            let roll = b.rng.f();
            let body = if roll < 0.34 {
                0.58
            } else if roll > 0.88 {
                1.28
            } else {
                1.0
            };
            let light = body * (1.0 + b.rng.s() * shade);
            let warm = b.rng.s() * 0.07;
            b.tinted(Vec3::new(light * (1.0 + warm), light, light * (1.0 - warm)));
        }
    };
    // Duckweed grows in sheets; scum and oil gather out of small rafts of it.
    let (sheets, reach) = if mat == Mat::Duckweed {
        (5 + b.rng.pick(4), 1.0)
    } else {
        (2 + b.rng.pick(2), 0.6)
    };
    let mut k = 0;
    for _ in 0..sheets {
        let at = mid + Vec2::new(b.rng.s() * 0.3 * lx, b.rng.s() * 0.12 * lz);
        let rx = b.rng.range(0.08, 0.17) * lx * reach;
        let rz = b.rng.range(0.18, 0.3) * lz * reach;
        let corners = 10 + b.rng.pick(3);
        tint(b);
        patch(b, mat, at, rx, rz, corners, k);
        k += 1;
    }
    // Clusters: more of them the bigger the mat, each smaller the further out it lies.
    let clusters = ((lx * lz * 16.0) as usize).clamp(70, 320);
    for _ in 0..clusters {
        // Two draws averaged: most fall near the middle, few at the edge.
        let u = (b.rng.s() + b.rng.s()) * 0.5;
        let w = (b.rng.s() + b.rng.s()) * 0.5;
        let out = (u * u + w * w).sqrt().min(1.0);
        let at = mid + Vec2::new(u * lx * 0.66, w * lz * 0.66);
        let r = b.rng.range(0.07, 0.24) * (1.15 - out) * lz.clamp(0.7, 2.2);
        let squash = b.rng.range(0.6, 1.0);
        let corners = 5 + b.rng.pick(3);
        tint(b);
        patch(b, mat, at, r, r * squash, corners, k);
        k += 1;
    }
    b.plain();
}

/// A floating mat (`p.size` = [length, -, width]): duckweed, scum or an oil slick by its
/// flags, shaped by its seed.
pub fn scum(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (mat, shade) = match p.flags & 3 {
        FOAM => (Mat::Scum, 0.12),
        SLICK => (Mat::Slick, 0.0),
        _ => (Mat::Duckweed, 0.1),
    };
    mat_of(b, mat, Vec2::ZERO, s.x.max(0.4), s.z.max(0.4), shade);
}

/// A drain out of a deck's side (`p.size` = [-, drop to the water, reach of its scum; a
/// negative reach leaves the scum out]): a
/// lead pipe with a collar, what runs out of it, the stain it has left down the hull and
/// the scum it feeds. Its origin is on the hull's face at the deck's top, +z out over the
/// water.
pub fn outfall(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (drop, reach) = (s.y.max(0.3), s.z.max(0.6));
    // A negative reach leaves the scum out: for water that has a skin of its own.
    let fan = p.size[2] >= 0.0;
    let mouth = Vec3::new(0.0, -0.32, 0.5);
    b.vary(0.08);
    b.rod(Mat::Lead, Vec3::new(0.0, -0.26, -0.2), mouth, 0.16, 12);
    // Its collar at the mouth, and the strap that holds it to the hull.
    b.rod(
        Mat::Lead,
        mouth - Vec3::new(0.0, -0.008, 0.07),
        mouth + Vec3::new(0.0, -0.001, 0.01),
        0.19,
        12,
    );
    b.cube(
        Mat::Iron,
        Vec3::new(0.52, 0.07, 0.03),
        Vec3::new(0.0, -0.27, 0.02),
    );
    b.plain();
    // What runs out of it, and what that has left down the hull: slime, and a paler crust
    // where it dries.
    b.rod(
        Mat::Scum,
        mouth + Vec3::new(0.0, -0.1, -0.02),
        Vec3::new(0.0, -drop, 0.56),
        0.045,
        6,
    );
    let fall = (drop - 0.4).max(0.1);
    b.cube(
        Mat::Algae,
        Vec3::new(0.5, fall, 0.02),
        Vec3::new(0.03, -0.4 - fall * 0.5, 0.012),
    );
    b.cube(
        Mat::Scum,
        Vec3::new(0.2, fall, 0.02),
        Vec3::new(-0.02, -0.4 - fall * 0.5, 0.02),
    );
    if !fan {
        return;
    }
    b.at(Vec3::new(0.0, -drop, 0.0), Quat::IDENTITY, |b| {
        mat_of(
            b,
            Mat::Scum,
            Vec2::new(0.0, reach * 0.5 + 0.2),
            reach * 1.3,
            reach,
            0.12,
        );
    });
}
