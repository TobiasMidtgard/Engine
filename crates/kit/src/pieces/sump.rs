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

/// A drain's flag: the water itself draws what pours out of it (`engine_water::OutfallMouth`
/// at [`OUTFALL_MOUTH`]), so the piece leaves its own stand-in stream out.
pub const POURS: u32 = 1;
/// Where a drain's water leaves its pipe, in the piece's own frame: the bottom of the bore at
/// its open end.
pub const OUTFALL_MOUTH: Vec3 = Vec3::new(0.0, -0.45, 0.53);

/// A drain out of a deck's side (`p.size` = [-, drop to the water, reach of its scum; a
/// negative reach leaves the scum out]): a
/// lead pipe with a collar, what runs out of it (not with [`POURS`]), the stain it has left
/// down the hull and the scum it feeds. Its origin is on the hull's face at the deck's top,
/// +z out over the water.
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
    if p.flags & POURS == 0 {
        b.rod(
            Mat::Scum,
            mouth + Vec3::new(0.0, -0.1, -0.02),
            Vec3::new(0.0, -drop, 0.56),
            0.045,
            6,
        );
    }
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

/// Tanning pits (`p.size` = [width, height, depth]): a timber stage of square pits side by
/// side, plank walks along the tops of the walls between them, each pit standing full of its
/// own liquor (oak-bark tan of every strength, milk of lime, rinse water) with froth on it,
/// a hide or two hung over a wall to drain, paddles left standing in the pits, and steps up
/// at its -x end. Its origin is the middle of its foot on the deck.
/// The colour of a tannery's staves for what follows: deck planks gone dark with years of
/// liquor, no two boards quite alike.
fn stave(b: &mut Builder) {
    let t = b.rng.range(0.42, 0.6);
    let warm = b.rng.range(0.0, 0.08);
    b.tinted(Vec3::new(t * (1.0 + warm), t, t * (1.0 - warm)));
}

pub fn tan_pits(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h, d) = (s.x.max(2.4), s.y.clamp(0.5, 1.4), s.z.max(2.4));
    let cols = ((w / 2.3).round() as usize).max(1);
    let rows = ((d / 2.3).round() as usize).max(1);
    let (cw, cd) = (w / cols as f32, d / rows as f32);
    let (wall, walk) = (0.12, 0.4);
    // The walls, staves on edge, each with a board along its top to walk on.
    for r in 0..=rows {
        let z = -d * 0.5 + cd * r as f32;
        stave(b);
        b.cube(
            Mat::Deck,
            Vec3::new(w, h - 0.05, wall),
            Vec3::new(0.0, (h - 0.05) * 0.5, z),
        );
        b.vary(0.14);
        b.bevel(
            Mat::Deck,
            Vec3::new(w + walk, 0.05, walk),
            Vec3::new(0.0, h - 0.025, z),
            Quat::from_rotation_y(b.rng.s() * 0.004),
        );
        b.solid(
            Mat::Deck,
            Vec3::new(w + walk, h, walk),
            Vec3::new(0.0, h * 0.5, z),
            Quat::IDENTITY,
        );
    }
    for c in 0..=cols {
        let x = -w * 0.5 + cw * c as f32;
        stave(b);
        b.cube(
            Mat::Deck,
            Vec3::new(wall, h - 0.05, d),
            Vec3::new(x, (h - 0.05) * 0.5, 0.0),
        );
        b.vary(0.14);
        b.bevel(
            Mat::Deck,
            Vec3::new(walk, 0.05, d + walk),
            Vec3::new(x, h - 0.02, 0.0),
            Quat::from_rotation_y(b.rng.s() * 0.004),
        );
        b.solid(
            Mat::Deck,
            Vec3::new(walk, h, d + walk),
            Vec3::new(x, h * 0.5, 0.0),
            Quat::IDENTITY,
        );
        // A post where the walls meet, a hand over the walk.
        for r in 0..=rows {
            let z = -d * 0.5 + cd * r as f32;
            b.vary(0.1);
            b.bevel(
                Mat::Beam,
                Vec3::new(0.17, h + 0.1, 0.17),
                Vec3::new(x, (h + 0.1) * 0.5, z),
                Quat::from_rotation_y(b.rng.s() * 0.05),
            );
        }
    }
    // Iron straps round the stage, and what has run down its outer staves.
    b.plain();
    for y in [h * 0.3, h * 0.72] {
        for e in [-1.0f32, 1.0] {
            b.cube(
                Mat::Iron,
                Vec3::new(w + 0.03, 0.05, 0.012),
                Vec3::new(0.0, y, e * (d * 0.5 + wall * 0.5 + 0.004)),
            );
            b.cube(
                Mat::Iron,
                Vec3::new(0.012, 0.05, d + 0.03),
                Vec3::new(e * (w * 0.5 + wall * 0.5 + 0.004), y, 0.0),
            );
        }
    }
    for _ in 0..(cols + rows) * 2 {
        let along = b.rng.s();
        let fall = h * b.rng.range(0.35, 0.8);
        let wide = b.rng.range(0.15, 0.5);
        let mat = if b.rng.f() < 0.6 {
            Mat::Scum
        } else {
            Mat::Algae
        };
        let (size, at) = if b.rng.f() < 0.5 {
            let e = if b.rng.f() < 0.5 { -1.0 } else { 1.0 };
            (
                Vec3::new(wide, fall, 0.012),
                Vec3::new(
                    along * w * 0.48,
                    h - 0.05 - fall * 0.5,
                    e * (d * 0.5 + wall * 0.5 + 0.012),
                ),
            )
        } else {
            let e = if b.rng.f() < 0.5 { -1.0 } else { 1.0 };
            (
                Vec3::new(0.012, fall, wide),
                Vec3::new(
                    e * (w * 0.5 + wall * 0.5 + 0.012),
                    h - 0.05 - fall * 0.5,
                    along * d * 0.48,
                ),
            )
        };
        b.cube(mat, size, at);
    }
    // The pits: bark liquor weak to strong along a row (a hide moves from pit to pit for a
    // year), a lime pit and a rinse pit among them; one now and then stands drained.
    for r in 0..rows {
        for c in 0..cols {
            let mid = Vec3::new(
                -w * 0.5 + cw * (c as f32 + 0.5),
                0.0,
                -d * 0.5 + cd * (r as f32 + 0.5),
            );
            let inner = Vec3::new(cw - wall, 0.012, cd - wall);
            let roll = b.rng.f();
            let level = h - b.rng.range(0.14, 0.34);
            let (mat, froth) = if roll < 0.16 {
                b.vary(0.06);
                (Mat::LimeMilk, 0.9)
            } else if roll < 0.28 {
                b.plain();
                (Mat::DarkWater, 0.5)
            } else if roll < 0.36 {
                // Drained: wet boards and a dark lees in the bottom.
                b.tinted(Vec3::splat(0.32));
                b.cube(Mat::Deck, inner, mid + Vec3::Y * 0.02);
                continue;
            } else {
                let strong = (c as f32 + b.rng.f()) / cols as f32;
                let t = 1.25 - strong * 0.6;
                b.tinted(Vec3::new(t, t * 0.96, t * 0.9));
                (Mat::Liquor, 1.0)
            };
            b.cube(mat, inner, mid + Vec3::Y * level);
            // Froth gathered in a corner, and flecks adrift.
            let corner = Vec2::new(
                if b.rng.f() < 0.5 { -1.0 } else { 1.0 },
                if b.rng.f() < 0.5 { -1.0 } else { 1.0 },
            );
            let n = 3 + b.rng.pick(4);
            b.at(mid + Vec3::Y * level, Quat::IDENTITY, |b| {
                for k in 0..n {
                    let near = 0.32 - 0.05 * k as f32;
                    let at = Vec2::new(
                        corner.x * (cw * near) + b.rng.s() * 0.18,
                        corner.y * (cd * near) + b.rng.s() * 0.18,
                    );
                    b.tinted(Vec3::splat(b.rng.range(0.6, 1.1) * froth));
                    let (rx, rz) = (b.rng.range(0.06, 0.2), b.rng.range(0.05, 0.16));
                    patch(b, Mat::Scum, at, rx, rz, 7, k);
                }
            });
            // A paddle left standing in one pit in three, its shaft against the wall.
            if b.rng.f() < 0.34 {
                let foot = mid + Vec3::new(b.rng.s() * cw * 0.2, 0.06, b.rng.s() * cd * 0.2);
                let top = mid
                    + Vec3::new(
                        corner.x * -(cw * 0.5 - wall),
                        h + b.rng.range(0.5, 0.9),
                        b.rng.s() * cd * 0.3,
                    );
                b.vary(0.12);
                b.rod(Mat::Beam, foot, top, 0.022, 6);
                b.cube_r(
                    Mat::Boards,
                    Vec3::new(0.16, 0.3, 0.025),
                    foot + Vec3::Y * 0.15,
                    Quat::from_rotation_y(b.rng.f() * TAU),
                );
            }
        }
    }
    // Hides hung over the walls to drain: a fold along the top board, a flap down either side.
    let hides = 1 + (cols * rows) / 3;
    for _ in 0..hides {
        let r = 1 + b.rng.pick(rows.max(2) - 1);
        let z = -d * 0.5 + cd * r.min(rows) as f32;
        let x = b.rng.s() * (w * 0.5 - 0.7);
        let (len, hang) = (b.rng.range(0.8, 1.3), b.rng.range(0.35, 0.6));
        // (Two in three are out of the bark liquor and rust brown with it, the third is a raw
        // hide from the lime, pale. Dark tints: canvas in the sun is nearly white.)
        let wet = b.rng.range(0.7, 1.25);
        let tint = if b.rng.f() < 0.67 {
            Vec3::new(0.17, 0.055, 0.02)
        } else {
            Vec3::new(0.3, 0.22, 0.14)
        };
        b.tinted(tint * wet);
        let askew = Quat::from_rotation_y(b.rng.s() * 0.09);
        b.at(Vec3::new(x, 0.0, z), askew, |b| {
            b.soft(
                Mat::Canvas,
                Vec3::new(len, 0.035, walk + 0.05),
                0.012,
                Vec3::new(0.0, h + 0.016, 0.0),
                Quat::IDENTITY,
            );
            for e in [-1.0f32, 1.0] {
                // (A flap hangs lower on one side than the other, and not square.)
                let (long, low) = (len * b.rng.range(0.7, 1.0), hang * b.rng.range(0.6, 1.2));
                b.cube_r(
                    Mat::Canvas,
                    Vec3::new(long, low, 0.02),
                    Vec3::new(
                        b.rng.s() * (len - long) * 0.5,
                        h - low * 0.5 + 0.01,
                        e * (walk * 0.5 + 0.035),
                    ),
                    Quat::from_rotation_x(e * 0.07),
                );
            }
        });
    }
    // Steps up at the -x end.
    b.vary(0.1);
    for (k, rise) in [h * 0.36, h * 0.72].into_iter().enumerate() {
        let run = 0.34;
        b.wall(
            Mat::Deck,
            Vec3::new(run, rise, 1.1),
            Vec3::new(
                -w * 0.5 - walk * 0.5 - run * (1.5 - k as f32),
                rise * 0.5,
                0.0,
            ),
        );
    }
}

/// How far a flume's bed falls from its head to its mouth, of its length.
const FLUME_FALL: f32 = 0.04;

/// Where a flume's liquor leaves it, in the piece's own frame: the bed of the trough at its
/// open end (for `engine_water::OutfallMouth`; it pours along +z).
pub fn flume_mouth(p: &KitPiece) -> Vec3 {
    let s = p.size();
    Vec3::new(0.0, s.y.max(0.4), s.x.max(1.0))
}

/// A tannery's flume (`p.size` = [length, height of its mouth over the deck, width]): an open
/// plank trough on trestles that carries spent liquor from the pits out over the quay's
/// edge. It runs along +z from its head at the origin (on the deck) and falls a little on
/// the way; the last trestle stands a stride short of its mouth ([`flume_mouth`]), or as many
/// tenths of a meter short as the flags say from their ninth bit up (`22 << 8`: 2.2 m, on
/// struts), so the end can reach out over the water. With [`POURS`] the water draws what
/// falls from it.
pub fn flume(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, h, w) = (s.x.max(1.0), s.y.max(0.4), s.z.clamp(0.25, 0.9));
    let rise = len * FLUME_FALL;
    let tilt = Quat::from_rotation_x(rise.atan2(len));
    let run = (len * len + rise * rise).sqrt();
    let bed = |z: f32| h + rise * (1.0 - z / len);
    // The trough: a bed board, two sides, cleats across it, and the liquor running in it.
    b.at(Vec3::new(0.0, h + rise * 0.5, len * 0.5), tilt, |b| {
        stave(b);
        b.cube(
            Mat::Deck,
            Vec3::new(w, 0.035, run),
            Vec3::new(0.0, -0.018, 0.0),
        );
        for e in [-1.0f32, 1.0] {
            stave(b);
            b.cube(
                Mat::Deck,
                Vec3::new(0.035, 0.24, run),
                Vec3::new(e * (w * 0.5 + 0.017), 0.085, 0.0),
            );
        }
        let n = (run / 1.1).ceil() as usize;
        for k in 0..=n {
            let z = -run * 0.5 + 0.06 + (run - 0.12) * k as f32 / n as f32;
            b.vary(0.1);
            b.cube(
                Mat::Beam,
                Vec3::new(w + 0.16, 0.05, 0.06),
                Vec3::new(0.0, 0.215, z),
            );
        }
        b.tinted(Vec3::new(1.0, 0.95, 0.9));
        b.cube(
            Mat::Liquor,
            Vec3::new(w - 0.01, 0.01, run - 0.02),
            Vec3::new(0.0, 0.05, 0.0),
        );
        b.solid(
            Mat::Planks,
            Vec3::new(w + 0.07, 0.24, run),
            Vec3::new(0.0, 0.085, 0.0),
            Quat::IDENTITY,
        );
    });
    // What has dripped from its mouth down the outside of the end board.
    b.plain();
    b.cube(
        Mat::Scum,
        Vec3::new(w * 0.7, 0.012, 0.3),
        Vec3::new(0.0, h - 0.045, len - 0.16),
    );
    // Trestles: two splayed legs, a cap under the bed, a brace. From the last one two struts
    // go up under the end that reaches out.
    let over = match p.flags >> 8 {
        0 => 0.9,
        dm => dm as f32 * 0.1,
    };
    let reach = (len - over).max(0.3);
    if over > 1.2 {
        let z = reach + over * 0.55;
        for e in [-1.0f32, 1.0] {
            b.vary(0.12);
            b.beam(
                Mat::Beam,
                Vec3::new(e * (w * 0.5 + 0.36), bed(reach) * 0.3, reach),
                Vec3::new(e * (w * 0.5 + 0.05), bed(z) - 0.03, z),
                0.07,
                0.07,
            );
        }
    }
    let n = ((reach / 2.2).ceil() as usize).max(1);
    for k in 0..=n {
        let z = 0.25 + (reach - 0.25) * k as f32 / n as f32;
        let top = bed(z) - 0.04;
        b.vary(0.12);
        b.bevel(
            Mat::Beam,
            Vec3::new(w + 0.5, 0.09, 0.09),
            Vec3::new(0.0, top - 0.045, z),
            Quat::IDENTITY,
        );
        for e in [-1.0f32, 1.0] {
            b.beam(
                Mat::Beam,
                Vec3::new(e * (w * 0.5 + 0.42), 0.0, z + b.rng.s() * 0.03),
                Vec3::new(e * (w * 0.5 + 0.16), top - 0.09, z),
                0.085,
                0.085,
            );
        }
        b.beam(
            Mat::Boards,
            Vec3::new(-(w * 0.5 + 0.36), top * 0.25, z + 0.05),
            Vec3::new(w * 0.5 + 0.22, top * 0.72, z + 0.05),
            0.1,
            0.025,
        );
    }
    // A box at its head, where the pits are baled out into it.
    stave(b);
    let head = bed(0.0);
    b.cube(
        Mat::Deck,
        Vec3::new(w + 0.3, 0.34, 0.5),
        Vec3::new(0.0, head + 0.1, -0.2),
    );
    b.tinted(Vec3::new(1.0, 0.95, 0.9));
    b.cube(
        Mat::Liquor,
        Vec3::new(w + 0.2, 0.01, 0.42),
        Vec3::new(0.0, head + 0.22, -0.2),
    );
}
