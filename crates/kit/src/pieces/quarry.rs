//! Veyrhold: a city down the terraces of an old quarry. Its ground is benches of dark
//! hushstone with sheer cut faces, stairs that hug the faces, heaps of spent stone outside
//! the rim, and on the quarry floor the fused rings and ward arcs of the testing ground.
//!
//! [`quarry_bench`] is a piece of a terrace like the arena's ([`super::arena::terrace`]): its
//! origin is the middle of its inner edge at its foot, the pit lies toward +Z and the piece
//! runs back to −Z. As a sector, `size` = [the inner edge's distance from the centre, rise,
//! depth] and the low bits of `flags` are its angle in tenths of a degree; with [`STRAIGHT`],
//! `size` = [length, rise, depth]. The other pieces have their origin at the middle of their
//! foot.

use engine_core::math::{EulerRot, Quat, Vec2, Vec3};
use engine_render::Mesh;

use super::arena::{half_angle, sector_solids, slab};
use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;

/// [`quarry_bench`]: no parapet of blocks along the inner edge.
pub const NO_PARAPET: u32 = 0x1000;
/// [`quarry_bench`]: a straight run: `size[0]` is its length.
pub const STRAIGHT: u32 = 0x2000;
/// [`quarry_bench`]: a face still being cut: fresh pale stone in cutting ledges, with
/// scaffolds, ladders and ropes.
pub const WORKING: u32 = 0x4000;
/// [`quarry_bench`]: a plain block: no cut face and no parapet (the quarry floor, the
/// ground outside the pit).
pub const PLAIN: u32 = 0x8000;
/// [`quarry_bench`]: heath on top instead of cobbles.
pub const HEATH: u32 = 0x10000;
/// [`quarry_bench`]: wet flagstones on top (the quarry floor) instead of cobbles.
pub const WET: u32 = 0x20000;
/// [`quarry_stair`]: the flight rises toward −X instead of +X.
pub const MIRROR: u32 = 1;
/// [`spoil_heap`]: a grassed hill instead of spent stone.
pub const GRASSED: u32 = 1;
/// [`ward_arc`]: violet instead of cyan.
pub const VIOLET: u32 = 1;

const FOOT: f32 = 0.6;

/// A piece of a quarry terrace in hushstone: a sheer face cut in lifts, each a row of slabs
/// that stand a little proud of one another, a cobbled top and a parapet of spare blocks along
/// the edge. Here and there a pale seam branches across a slab, where magic has got into the
/// stone.
pub fn quarry_bench(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (rise, d) = (s.y.max(0.3), s.z.max(1.0));
    let straight = p.flags & STRAIGHT != 0;
    let (plain, working) = (p.flags & PLAIN != 0, p.flags & WORKING != 0);
    let (wi, wo, r, tan) = if straight {
        let half = s.x.max(1.0) * 0.5;
        (half, half, 0.0, 0.0)
    } else {
        let (r, tan) = (s.x.max(4.0), half_angle(p).tan());
        (r * tan, (r + d) * tan, r, tan)
    };
    let outline = [(-wi, 0.0), (wi, 0.0), (wo, -d), (-wo, -d)];
    b.plain();
    slab(b, Mat::Hushstone, &outline, -FOOT, rise - 0.08);
    let top = if p.flags & HEATH != 0 {
        Mat::Heath
    } else if p.flags & WET != 0 {
        Mat::HushWet
    } else {
        // Cobbles split from the quarry's own spoil, worn paler than the faces.
        b.tinted(Vec3::new(1.25, 1.3, 1.4));
        Mat::Cobbles
    };
    slab(b, top, &outline, rise - 0.08, rise);
    b.plain();
    if straight {
        b.solid(
            Mat::Hushstone,
            Vec3::new(wi * 2.0, rise + FOOT, d),
            Vec3::new(0.0, (rise - FOOT) * 0.5, -d * 0.5),
            Quat::IDENTITY,
        );
    } else {
        sector_solids(b, r, d, tan, -FOOT, rise);
    }
    if p.flags & WET != 0 {
        // Flagstones: dark joints across the run every few metres and along it.
        b.tinted(Vec3::splat(0.42));
        let (y, wide) = (rise + 0.002, 0.07);
        let mut z = b.rng.range(1.2, 3.0);
        while z < d - 0.4 {
            let half = wi + (wo - wi) * z / d;
            b.cube(
                Mat::Hushstone,
                Vec3::new(half * 2.0, 0.006, wide),
                Vec3::new(0.0, y, -z),
            );
            z += 3.3;
        }
        if straight {
            let n = (wi * 2.0 / 2.6).round().max(1.0) as usize;
            for i in 0..n {
                let x = -wi + wi * 2.0 * (i as f32 + 0.5) / n as f32;
                b.cube(
                    Mat::Hushstone,
                    Vec3::new(wide, 0.006, d),
                    Vec3::new(x, y, -d * 0.5),
                );
            }
        } else {
            // A fan: one joint down the middle of the sector's wide half.
            b.cube(
                Mat::Hushstone,
                Vec3::new(wide, 0.006, d * 0.5),
                Vec3::new(0.0, y, -d * 0.75),
            );
        }
        b.plain();
    }
    if plain {
        return;
    }
    // The face: lifts a few metres high, the lower ones standing further out.
    let lifts = (rise / 5.2).ceil().max(1.0) as usize;
    let lift = rise / lifts as f32;
    let step = if working { 1.25 } else { 0.4 };
    let stone = if working {
        Mat::HushFresh
    } else {
        Mat::Hushstone
    };
    for j in 0..lifts {
        let out = step * (lifts - 1 - j) as f32;
        // (The slabs reach back under the paving: the last lift ends just below its top.)
        let under = if j + 1 == lifts { 0.02 } else { 0.0 };
        let (y0, y1) = (lift * j as f32, lift * (j + 1) as f32 - under);
        let mut x = -wi;
        while x < wi - 0.05 {
            let w = b.rng.range(1.6, 4.4).min(wi - x);
            // Most slabs stand a hand or two proud; one in six is a rib of rock left standing.
            let rib = !working && b.rng.f() < 0.16;
            let proud = out
                + if rib {
                    b.rng.range(0.7, 1.15)
                } else {
                    b.rng.range(0.06, 0.55)
                };
            b.vary(if working { 0.14 } else { 0.2 });
            // Rough-hewn rock: each slab stands a little askew, so the face breaks the light
            // into facets. The top lift only turns, to keep the ledge's edge level.
            let top = j + 1 == lifts;
            let rot = if working {
                Quat::IDENTITY
            } else {
                Quat::from_euler(
                    EulerRot::YXZ,
                    b.rng.s() * 0.15,
                    if top { 0.0 } else { b.rng.s() * 0.07 },
                    if top { 0.0 } else { b.rng.s() * 0.045 },
                )
            };
            let deep = proud + 1.3;
            b.cube_r(
                stone,
                Vec3::new(w + 0.06, y1 - y0 + if j == 0 { FOOT } else { 0.0 }, deep),
                Vec3::new(
                    x + w * 0.5,
                    (y0 + y1) * 0.5 - if j == 0 { FOOT * 0.5 } else { 0.0 },
                    proud - deep * 0.5,
                ),
                rot,
            );
            // Now and then a block of the bed stands out of the slab.
            if !working && w > 2.0 && b.rng.f() < 0.3 {
                let (bw, bh) = (b.rng.range(0.9, w * 0.7), b.rng.range(0.8, lift * 0.6));
                let by = y0 + b.rng.range(0.0, lift - bh);
                let out = b.rng.range(0.25, 0.7);
                b.vary(0.24);
                b.cube_r(
                    stone,
                    Vec3::new(bw, bh, out + 1.0),
                    Vec3::new(
                        x + bw * 0.5 + b.rng.range(0.0, w - bw),
                        by + bh * 0.5,
                        proud + out - (out + 1.0) * 0.5,
                    ),
                    Quat::from_euler(
                        EulerRot::YXZ,
                        b.rng.s() * 0.22,
                        b.rng.s() * 0.1,
                        b.rng.s() * 0.08,
                    ),
                );
            }
            // A seam: a pale trunk up the slab with a branch or two.
            if !working && w > 2.4 && b.rng.f() < 0.07 {
                let z = proud + 0.3;
                let (mx, base) = (x + w * b.rng.range(0.35, 0.65), y0 + 0.2);
                let top = Vec3::new(mx + b.rng.s() * 0.5, y1 - 0.3, z);
                let mid = Vec3::new(mx + b.rng.s() * 0.3, (y0 + y1) * 0.5, z);
                b.plain();
                b.rod(Mat::Seam, Vec3::new(mx, base, z), mid, 0.035, 4);
                b.rod(Mat::Seam, mid, top, 0.028, 4);
                let side = if b.rng.f() < 0.5 { -1.0 } else { 1.0 };
                b.rod(
                    Mat::Seam,
                    mid,
                    mid + Vec3::new(side * w * 0.28, lift * 0.22, 0.0),
                    0.022,
                    4,
                );
            }
            x += w;
        }
        // A cutting ledge on a working face carries its scaffold: posts, a plank deck and
        // a ladder up to it.
        if working && j + 1 < lifts {
            let mut x = -wi + b.rng.range(1.0, 4.0);
            while x < wi - 4.0 {
                let w = b.rng.range(2.6, 4.2);
                let front = out + 1.0;
                b.plain();
                for (px, pz) in [(x, front), (x + w, front)] {
                    b.post(Mat::Beam, 0.08, 0.07, y1, Vec3::new(px, 0.0, pz), 6);
                }
                b.vary(0.1);
                b.cube(
                    Mat::Planks,
                    Vec3::new(w + 0.5, 0.07, 1.1),
                    Vec3::new(x + w * 0.5, y1 + 0.04, front - 0.45),
                );
                b.plain();
                let lx = x + w * 0.5;
                for dx in [-0.22_f32, 0.22] {
                    b.rod(
                        Mat::Beam,
                        Vec3::new(lx + dx, y0, front + 0.9),
                        Vec3::new(lx + dx, y1 + 0.6, front + 0.12),
                        0.03,
                        5,
                    );
                }
                x += w + b.rng.range(5.0, 11.0);
            }
        }
    }
    b.plain();
    if working {
        // Ropes hang down the face from the top.
        let n = ((wi * 2.0) / 7.0).round().max(1.0) as usize;
        for _ in 0..n {
            let x = b.rng.s() * (wi - 0.6);
            let low = rise * b.rng.range(0.15, 0.6);
            let z = step * (lifts - 1) as f32 * (1.0 - low / rise) + 0.75;
            b.rod(
                Mat::Rope,
                Vec3::new(x, rise + 0.1, 0.2),
                Vec3::new(x + b.rng.s() * 0.2, low, z),
                0.02,
                4,
            );
        }
    }
    if p.flags & NO_PARAPET != 0 {
        return;
    }
    // The parapet: spare blocks set along the edge, not all the same height.
    let mut x = -wi;
    while x < wi - 0.3 {
        let w = b.rng.range(1.1, 2.3).min(wi - x);
        let h = b.rng.range(0.82, 1.02);
        b.vary(0.1);
        b.cube(
            Mat::Hushstone,
            Vec3::new(w - 0.04, h, 0.42 + b.rng.range(0.0, 0.08)),
            Vec3::new(x + w * 0.5, rise + h * 0.5, -0.34),
        );
        // A lantern on its iron stalk on one block in three: the ledges are lit end to end.
        if w > 1.2 && b.rng.f() < 0.3 {
            let at = Vec3::new(x + w * 0.5, rise + h, -0.34);
            b.plain();
            b.post(Mat::Iron, 0.03, 0.02, 0.42, at, 5);
            b.cube(Mat::Iron, Vec3::new(0.19, 0.03, 0.19), at + Vec3::Y * 0.43);
            b.cube(
                Mat::HushLantern,
                Vec3::new(0.12, 0.2, 0.12),
                at + Vec3::Y * 0.545,
            );
            for (cx, cz) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                b.cube(
                    Mat::Iron,
                    Vec3::new(0.02, 0.2, 0.02),
                    at + Vec3::new(cx * 0.08, 0.545, cz * 0.08),
                );
            }
            b.cube(Mat::Iron, Vec3::new(0.23, 0.03, 0.23), at + Vec3::Y * 0.66);
            b.cube(Mat::Iron, Vec3::new(0.13, 0.05, 0.13), at + Vec3::Y * 0.7);
            b.cube(Mat::Iron, Vec3::new(0.04, 0.06, 0.04), at + Vec3::Y * 0.75);
        }
        x += w;
    }
    b.plain();
    b.solid(
        Mat::Hushstone,
        Vec3::new(wi * 2.0, 0.95, 0.45),
        Vec3::new(0.0, rise + 0.47, -0.34),
        Quat::IDENTITY,
    );
}

/// A stair cut along a quarry face (`p.size` = [length along the face, rise, width]): the
/// face stands behind it at −Z and the flight rises toward +X ([`MIRROR`]: toward −X), solid
/// stone under every step, with a timber rail on the open side.
pub fn quarry_stair(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, rise, wide) = (s.x.max(2.0), s.y.max(0.4), s.z.max(0.8));
    let dir = if p.flags & MIRROR != 0 { -1.0 } else { 1.0 };
    let n = (rise / 0.19).round().max(2.0) as usize;
    let (riser, going) = (rise / n as f32, len / n as f32);
    b.plain();
    // The flight's body is one wedge of rock; the steps are treads cut on top of it.
    let (h, under) = (len * 0.5, riser * 0.6);
    let mut wedge = [
        Vec2::new(-h, -FOOT),
        Vec2::new(h, -FOOT),
        Vec2::new(h, rise - under),
        Vec2::new(-h, -under),
    ];
    if dir < 0.0 {
        for q in &mut wedge {
            q.x = -q.x;
        }
        wedge.reverse();
    }
    b.prism(
        Mat::Hushstone,
        &wedge,
        wide - 0.06,
        Vec3::new(0.0, 0.0, (wide - 0.06) * 0.5),
        Quat::IDENTITY,
    );
    let thick = riser + 0.25;
    for i in 0..n {
        let top = riser * (i + 1) as f32;
        let x = dir * (-len * 0.5 + going * (i as f32 + 0.5));
        if i % 3 == 0 {
            b.vary(0.07);
        }
        b.cube(
            Mat::Hushstone,
            Vec3::new(going + 0.02, thick, wide),
            Vec3::new(x, top - thick * 0.5, wide * 0.5),
        );
        b.solid(
            Mat::Hushstone,
            Vec3::new(going, top + FOOT, wide),
            Vec3::new(x, (top - FOOT) * 0.5, wide * 0.5),
            Quat::IDENTITY,
        );
    }
    b.plain();
    // The rail: a post every few steps and a rail from foot to head.
    let every = ((2.2 / going).round() as usize).max(1);
    for i in (0..n).step_by(every) {
        let top = riser * (i + 1) as f32;
        let x = dir * (-len * 0.5 + going * (i as f32 + 0.5));
        b.post(
            Mat::Beam,
            0.06,
            0.05,
            1.05,
            Vec3::new(x, top, wide - 0.12),
            6,
        );
    }
    b.rod(
        Mat::Beam,
        Vec3::new(-dir * len * 0.5, riser + 1.0, wide - 0.12),
        Vec3::new(dir * len * 0.5, rise + 1.0, wide - 0.12),
        0.045,
        6,
    );
}

/// A heap of spent stone (`p.size` = [length, height, width]): a long lumpy mound, pale
/// where the quarry tipped it, its foot sunk a hand into the ground. [`GRASSED`] makes a
/// green hill of it.
pub fn spoil_heap(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, h, w) = (s.x.max(4.0), s.y.max(0.3), s.z.max(4.0));
    const NX: usize = 28;
    const NZ: usize = 20;
    let (f1, f2) = (
        b.rng.range(0.0, std::f32::consts::TAU),
        b.rng.range(0.0, std::f32::consts::TAU),
    );
    let (k1, k2) = (b.rng.range(2.2, 3.6), b.rng.range(2.0, 3.4));
    let flat = b.rng.range(0.62, 0.8);
    // A tipped heap: slopes at the angle the stone comes to rest at, a flattened top where
    // the barrows ran, and an outline that bulges where each tip ended.
    let height = |u: f32, t: f32| -> f32 {
        let around = t.atan2(u);
        let reach = 1.0 + 0.16 * (3.0 * around + f1).sin() + 0.09 * (5.0 * around + f2).sin();
        let q = (1.0 - (u * u + t * t).sqrt() / reach).max(0.0);
        let lumps = 1.0
            + 0.14 * (k1 * u + f1).sin() * (k2 * t + f2).cos()
            + 0.07 * (3.1 * k1 * u + 1.7 * k2 * t + f2).sin();
        h * (q * lumps / flat).min(1.0 + 0.05 * (lumps - 1.0)) - 0.12
    };
    let mut m = Mesh::default();
    let (du, dt) = (1.0 / NX as f32, 1.0 / NZ as f32);
    for k in 0..=NZ {
        for i in 0..=NX {
            let (u, t) = (
                i as f32 / NX as f32 * 2.0 - 1.0,
                k as f32 / NZ as f32 * 2.0 - 1.0,
            );
            let at = Vec3::new(u * l * 0.5, height(u, t), t * w * 0.5);
            let slope_x = (height(u + du, t) - height(u - du, t)) / (du * l);
            let slope_z = (height(u, t + dt) - height(u, t - dt)) / (dt * w);
            let n = Vec3::new(-slope_x, 1.0, -slope_z).normalize();
            m.vertices
                .push(engine_render::Vertex::new(at, n, Vec2::new(at.x, at.z)));
        }
    }
    let row = NX as u32 + 1;
    for k in 0..NZ as u32 {
        for i in 0..NX as u32 {
            let (a, c) = (k * row + i, (k + 1) * row + i);
            m.indices.extend_from_slice(&[a, c, c + 1, a, c + 1, a + 1]);
        }
    }
    b.plain();
    let mat = if p.flags & GRASSED != 0 {
        Mat::Heath
    } else {
        Mat::Tailings
    };
    b.add(mat, &m, Vec3::ZERO, Quat::IDENTITY);
}

/// The proving floor of a testing ground (`p.size` = [radius, -, -]): bare rock fused to
/// glass in overlapping rings of violet, cyan, amber and green, one long scar across them,
/// and an iron rail round the whole.
pub fn proving_floor(p: &KitPiece, b: &mut Builder) {
    let r = p.size().x.max(3.0);
    b.plain();
    let glass = [
        Mat::FusedViolet,
        Mat::FusedCyan,
        Mat::FusedAmber,
        Mat::FusedGreen,
    ];
    let n = ((r * r) / 26.0).round().clamp(5.0, 26.0) as usize;
    for i in 0..n {
        let rr = b.rng.range(r * 0.12, r * 0.34);
        let a = b.rng.range(0.0, std::f32::consts::TAU);
        let out = b.rng.range(0.0, (r - rr - 0.4).max(0.1));
        let at = Vec3::new(a.cos() * out, 0.004 * (i + 1) as f32, a.sin() * out);
        b.vary(0.12);
        b.post(glass[b.rng.pick(glass.len())], rr, rr, 0.012, at, 28);
    }
    b.plain();
    // The long scar.
    let a = b.rng.range(0.0, std::f32::consts::PI);
    b.cube_r(
        Mat::FusedViolet,
        Vec3::new(r * 1.9, 0.02, 0.5),
        Vec3::new(0.0, 0.004 * (n + 2) as f32, 0.0),
        Quat::from_rotation_y(a),
    );
    b.ring(Mat::Iron, r, 48, 0.09, 0.09, 0.0, 0.0, 0.0);
    b.ring(Mat::Iron, r - 1.4, 48, 0.09, 0.09, 0.0, 0.0, 0.0);
}

/// An arc of ward light between two points (`p.size` = [length, sag, rise]): it runs along X
/// from the piece's origin end at −length/2 to the far end `rise` higher, hanging `sag` low
/// in the middle. Cyan, or with [`VIOLET`] violet.
pub fn ward_arc(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, sag, rise) = (s.x.max(0.5), s.y.max(0.0), s.z);
    let mat = if p.flags & VIOLET != 0 {
        Mat::WardViolet
    } else {
        Mat::WardCyan
    };
    const N: usize = 12;
    let point = |i: usize| {
        let t = i as f32 / N as f32;
        Vec3::new((t - 0.5) * l, rise * t - sag * 4.0 * t * (1.0 - t), 0.0)
    };
    b.plain();
    for i in 0..N {
        b.rod(mat, point(i), point(i + 1), 0.045, 5);
    }
}
