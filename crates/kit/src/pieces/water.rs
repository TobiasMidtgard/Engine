//! Vantress's pieces: floating rafts, rope bridges and gangways between them, anchor posts
//! with red-painted chains, ceramic rain cisterns, market awnings, paper lanterns, and a
//! skiff. From the city's source notes: square rafts of tarred logs, narrow seams a jump
//! wide, rope bridges as streets, black lacquer, pale ceramic, oxidised copper, brilliant
//! awnings, turquoise algae at the waterline, amber lanterns.
//!
//! A raft's origin is the middle of its deck top; the water line is `size.y` below it.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::{cylinder, torus, uv_sphere};

use crate::build::Builder;
use crate::mats::Mat;
use crate::{KitPiece, Style};

/// A chain of oval links from `a` to `e`, each link turned a quarter to the last.
pub fn chain(b: &mut Builder, mat: Mat, a: Vec3, e: Vec3, link: f32) {
    let d = e - a;
    let len = d.length();
    if len < 0.05 {
        return;
    }
    let dir = d / len;
    let n = (len / (link * 0.8)).ceil() as usize;
    let base = Quat::from_rotation_arc(Vec3::X, dir);
    for i in 0..n {
        let at = a + dir * (link * 0.8 * (i as f32 + 0.5));
        let turn = if i % 2 == 0 {
            Quat::IDENTITY
        } else {
            Quat::from_rotation_x(FRAC_PI_2)
        };
        // A torus is a ring about Y; stand it in the XY plane and stretch it along the chain
        // by laying two of them a little apart (an oval link).
        let rot = base * turn * Quat::from_rotation_x(FRAC_PI_2);
        let r = link * 0.32;
        for s in [-1.0f32, 1.0] {
            b.add(
                mat,
                &torus(r, link * 0.08, 8),
                at + base * Vec3::new(s * link * 0.1, 0.0, 0.0),
                rot,
            );
        }
    }
}

/// Raft flag: a deck fresh from the yard, its planks of one width laid flat and dry, with
/// none of the years on it (stains, repairs, moss, weeds, puddles).
pub const FRESH: u32 = 32;
/// Raft flags that keep a landing clear, each shifted by a corner's number (0 to 3: −x −z,
/// +x −z, −x +z, +x +z): no post in that corner itself, none beside it along x, none beside
/// it along z.
pub const NO_CORNER: u32 = 1 << 8;
pub const NO_POST_X: u32 = 1 << 12;
pub const NO_POST_Z: u32 = 1 << 16;
/// How far in from the deck's edge a raft's mooring posts stand, and how far from the corner
/// post the two beside it, m.
pub const POST_IN: f32 = 0.24;
pub const POST_APART: f32 = 1.25;

/// A raft's mooring posts: the corner's number, which of its three posts it is (0 the corner
/// post, 1 the one along x, 2 the one along z), its foot on the deck and its height. A
/// corner inside an island has none (flags 2, 4, 8 and 16), a landing keeps its own clear
/// ([`NO_CORNER`], [`NO_POST_X`], [`NO_POST_Z`]), and a side under five meters has its two
/// corner posts and no more: a post beside one would stand in the middle of it.
pub fn raft_posts(p: &KitPiece) -> Vec<(usize, usize, Vec3, f32)> {
    let s = p.size();
    let (hx, hz) = (s.x * 0.5, s.z * 0.5);
    let mut out = Vec::new();
    for (k, (sx, sz)) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
        .into_iter()
        .enumerate()
    {
        if p.flags & (2 << k) != 0 {
            continue;
        }
        let corner = Vec3::new(sx * (hx - POST_IN), 0.0, sz * (hz - POST_IN));
        for (n, (step, side, flag)) in [
            (Vec3::ZERO, f32::MAX, NO_CORNER),
            (Vec3::X * (sx * POST_APART), s.x, NO_POST_X),
            (Vec3::Z * (sz * POST_APART), s.z, NO_POST_Z),
        ]
        .into_iter()
        .enumerate()
        {
            if side >= 5.0 && p.flags & (flag << k) == 0 {
                let h = 0.75 + 0.55 * lattice(k as i32, n as i32, p.seed / 25 + 7);
                out.push((k, n, corner - step, h));
            }
        }
    }
    out
}

/// A steady 0..1 for a point of a lattice.
fn lattice(ix: i32, iz: i32, seed: u32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(0x9e37_79b1)
        ^ (iz as u32).wrapping_mul(0x85eb_ca77)
        ^ seed.wrapping_mul(0xc2b2_ae3d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Smooth noise, 0..1, over a deck: one hill or hollow about every `cell` meters.
fn field(x: f32, z: f32, cell: f32, seed: u32) -> f32 {
    let (fx, fz) = (x / cell, z / cell);
    let (ix, iz) = (fx.floor(), fz.floor());
    let (tx, tz) = (fx - ix, fz - iz);
    let (tx, tz) = (tx * tx * (3.0 - 2.0 * tx), tz * tz * (3.0 - 2.0 * tz));
    let (ix, iz) = (ix as i32, iz as i32);
    let at = |dx: i32, dz: i32| lattice(ix + dx, iz + dz, seed);
    let near = at(0, 0) + (at(1, 0) - at(0, 0)) * tx;
    let far = at(0, 1) + (at(1, 1) - at(0, 1)) * tx;
    near + (far - near) * tz
}

/// Water standing on a deck at `at`: a pool `long` by `wide`, lying along z but for `yaw`.
/// Each quarter of its rim has its own reach, so no two pools are one shape. Not solid, and
/// no thicker than a film.
pub fn pool(b: &mut Builder, at: Vec3, long: f32, wide: f32, yaw: f32) {
    let n = 16;
    // Half axes toward +x, -x, +y, -y: the quarters still meet smoothly, and the rim stays
    // convex.
    let reach = [
        long * b.rng.range(0.36, 0.64),
        long * b.rng.range(0.36, 0.64),
        wide * b.rng.range(0.34, 0.66),
        wide * b.rng.range(0.34, 0.66),
    ];
    let rim: Vec<Vec2> = (0..n)
        .map(|k| {
            let a = TAU * k as f32 / n as f32;
            let (c, s) = (a.cos(), a.sin());
            Vec2::new(
                c * if c >= 0.0 { reach[0] } else { reach[1] },
                s * if s >= 0.0 { reach[2] } else { reach[3] },
            )
        })
        .collect();
    b.prism(
        Mat::Puddle,
        &rim,
        0.003,
        at + Vec3::Y * 0.0025,
        Quat::from_rotation_y(FRAC_PI_2 + yaw) * Quat::from_rotation_x(-FRAC_PI_2),
    );
}

/// An old deck's planks (`lx` by `lz`, tops about y = 0): widths from a hand to a foot,
/// none quite level with the next, one sprung at an end now and then; grey where they dry
/// and near black where the deck stays damp; a few pale ones where a rotten stretch was
/// relaid, a tarred patch, and a short board nailed across a split.
fn old_planks(b: &mut Builder, lx: f32, lz: f32, seed: u32) {
    let (hx, hz) = (lx * 0.5, lz * 0.5);
    // Where the deck was relaid, and where tar was spilt: (x, z, half x, half z).
    let patch = |b: &Builder, wide: f32, long: f32| {
        (
            b.rng.s() * (hx - 0.6),
            b.rng.s() * (hz - 0.8),
            b.rng.range(0.25, wide),
            b.rng.range(0.7, long),
        )
    };
    let relaid: Vec<_> = (0..1 + b.rng.pick(3)).map(|_| patch(b, 0.7, 1.8)).collect();
    let tarred: Vec<_> = (0..b.rng.pick(3)).map(|_| patch(b, 0.6, 1.0)).collect();
    let inside = |list: &[(f32, f32, f32, f32)], x: f32, z: f32| {
        list.iter()
            .any(|&(px, pz, wx, wz)| (x - px).abs() < wx && (z - pz).abs() < wz)
    };
    let mut x = -hx;
    while x < hx - 0.04 {
        let pw = b.rng.range(0.15, 0.27).min(hx - x);
        // A narrow last strip is one plank with the row before it.
        let pw = if hx - x - pw < 0.1 { hx - x } else { pw };
        let mid = x + pw * 0.5;
        let gap = b.rng.range(0.005, 0.016);
        let mut z = -hz + 0.05 - b.rng.range(0.0, 1.6);
        while z < hz - 0.05 {
            let l = b.rng.range(1.5, 3.7);
            let (a, c) = (z.max(-hz + 0.05), (z + l).min(hz - 0.05));
            z += l;
            if c - a < 0.1 {
                continue;
            }
            let at = (a + c) * 0.5;
            // Damp lies in broad patches, darker toward their middles.
            let damp = field(mid, at, 2.3, seed);
            let damp = ((damp - 0.42) * 2.6).clamp(0.0, 1.0);
            let wet = 1.0 - 0.5 * damp * damp;
            // Most are of an age and a colour; one in nine is a good deal darker or lighter.
            let own = 1.0
                + b.rng.s() * 0.07
                + if b.rng.f() < 0.11 {
                    b.rng.s() * 0.2
                } else {
                    0.0
                };
            let warm = b.rng.s() * 0.03;
            let mut tint = Vec3::new(own * (1.0 + warm), own, own * (1.0 - warm)) * wet;
            // Green creeps in from the rim, where nobody walks.
            if hx - mid.abs() < 0.55 && b.rng.f() < 0.7 {
                tint *= Vec3::new(0.82, 0.98, 0.74);
            } else if hz - a.abs().max(c.abs()) < 0.1 && b.rng.f() < 0.4 {
                tint *= Vec3::new(0.92, 0.99, 0.86);
            }
            if inside(&relaid, mid, at) {
                let pale = b.rng.range(1.28, 1.6);
                tint = Vec3::new(pale * 1.05, pale, pale * 0.93);
            } else if inside(&tarred, mid, at) {
                tint *= b.rng.range(0.42, 0.6);
            } else if b.rng.f() < 0.03 {
                let pale = b.rng.range(1.25, 1.5);
                tint = Vec3::new(pale * 1.03, pale, pale * 0.96);
            }
            b.tinted(tint);
            // Low or proud of its neighbours by a few millimeters; one in twenty has
            // sprung its nails at an end.
            let lift = b.rng.range(-0.007, 0.003);
            let sprung = if b.rng.f() < 0.05 {
                b.rng.s() * 0.012
            } else {
                b.rng.s() * 0.0015
            };
            b.cube_r(
                Mat::Deck,
                Vec3::new(pw - gap, 0.06, c - a - b.rng.range(0.003, 0.009)),
                Vec3::new(mid, -0.03 + lift, at),
                Quat::from_rotation_x(sprung) * Quat::from_rotation_z(b.rng.s() * 0.012),
            );
        }
        x += pw;
    }
    // Short boards nailed across a split, paler than what they hold together.
    for _ in 0..b.rng.pick(3) {
        let at = Vec3::new(b.rng.s() * (hx - 0.7), 0.012, b.rng.s() * (hz - 0.7));
        let pale = b.rng.range(1.15, 1.5);
        b.tinted(Vec3::new(pale * 1.04, pale, pale * 0.95));
        b.cube_r(
            Mat::Deck,
            Vec3::new(b.rng.range(0.5, 0.9), 0.022, b.rng.range(0.13, 0.2)),
            at,
            Quat::from_rotation_y(b.rng.s() * 0.25),
        );
        for e in [-1.0f32, 1.0] {
            b.plain();
            b.cube(
                Mat::Iron,
                Vec3::new(0.02, 0.006, 0.02),
                at + Vec3::new(e * 0.2, 0.012, 0.0),
            );
        }
    }
    b.plain();
}

/// What the years leave on a deck nobody scrubs: rain standing in its hollows, cushions of
/// moss along the rim and in the damp, and sedge seeded in the cracks at its edge.
fn overgrowth(b: &mut Builder, lx: f32, lz: f32, seed: u32) {
    let (hx, hz) = (lx * 0.5, lz * 0.5);
    // Puddles: a few overlapping pools each, where the deck is dampest.
    let mut pools = 0;
    for _ in 0..24 {
        if pools == 2 + (seed % 3) as usize {
            break;
        }
        let (x, z) = (b.rng.s() * (hx - 1.0), b.rng.s() * (hz - 1.0));
        if field(x, z, 2.3, seed) < 0.6 {
            continue;
        }
        pools += 1;
        // It lies along the planks, in the hollow of two or three of them: a ragged patch of
        // lobes run together, not one clean shape.
        let middle = Vec3::new(x, 0.0, z);
        let (long, wide) = (b.rng.range(0.45, 1.0), b.rng.range(0.2, 0.36));
        let lean = b.rng.s() * 0.25;
        pool(b, middle, long, wide, lean);
        for _ in 0..3 + b.rng.pick(3) {
            let off = Vec3::new(b.rng.s() * wide * 0.6, 0.0, b.rng.s() * long * 0.5);
            let (l, w) = (
                long * b.rng.range(0.28, 0.62),
                wide * b.rng.range(0.4, 0.95),
            );
            pool(b, middle + off, l, w, lean + b.rng.s() * 0.9);
        }
    }
    // A point along the rim, `inset` in from it.
    let edge = |b: &Builder, inset: f32| {
        let t = b.rng.s();
        match b.rng.pick(4) {
            0 => Vec3::new(t * (hx - 0.2), 0.0, hz - inset),
            1 => Vec3::new(t * (hx - 0.2), 0.0, -hz + inset),
            2 => Vec3::new(hx - inset, 0.0, t * (hz - 0.2)),
            _ => Vec3::new(-hx + inset, 0.0, t * (hz - 0.2)),
        }
    };
    // Moss: low cushions, three or four grown together.
    for k in 0..9 + b.rng.pick(6) {
        let at = if k < 3 {
            Vec3::new(b.rng.s() * (hx - 0.5), 0.0, b.rng.s() * (hz - 0.5))
        } else {
            edge(b, b.rng.range(0.03, 0.3))
        };
        // In the open deck only where it is damp.
        if k < 3 && field(at.x, at.z, 2.3, seed) < 0.55 {
            continue;
        }
        for _ in 0..5 + b.rng.pick(6) {
            let r = b.rng.range(0.02, 0.06);
            let shade = b.rng.range(0.6, 1.15);
            b.tinted(Vec3::new(
                shade,
                shade * b.rng.range(0.95, 1.1),
                shade * 0.8,
            ));
            b.add(
                Mat::Moss,
                &cylinder(r, r * 0.45, b.rng.range(0.016, 0.04), 6),
                at + Vec3::new(b.rng.s() * 0.11, 0.008, b.rng.s() * 0.11),
                Quat::from_rotation_y(b.rng.f() * TAU),
            );
        }
    }
    // Sedge: a tuft of flat blades, the outer ones bent over.
    for _ in 0..4 + b.rng.pick(5) {
        let at = edge(b, b.rng.range(0.02, 0.16));
        let tall = b.rng.range(0.16, 0.42);
        for _ in 0..7 + b.rng.pick(7) {
            let h = tall * b.rng.range(0.5, 1.0);
            let w = b.rng.range(0.008, 0.014);
            let shade = b.rng.range(0.7, 1.3);
            // Dead blades among the green.
            let straw = if b.rng.f() < 0.2 { 1.5 } else { 1.0 };
            b.tinted(Vec3::new(shade * straw, shade, shade * 0.85));
            let lean = Quat::from_rotation_y(b.rng.f() * TAU)
                * Quat::from_rotation_x(b.rng.range(0.05, 0.6));
            let foot = at + Vec3::new(b.rng.s() * 0.05, 0.0, b.rng.s() * 0.05);
            b.at(foot, lean, |b| {
                b.prism(
                    Mat::Sedge,
                    &[
                        Vec2::new(-w, 0.0),
                        Vec2::new(w, 0.0),
                        Vec2::new(w * 0.6, h * 0.6),
                        Vec2::new(0.0, h),
                        Vec2::new(-w * 0.6, h * 0.6),
                    ],
                    0.003,
                    Vec3::ZERO,
                    Quat::IDENTITY,
                );
            });
        }
    }
    b.plain();
}

/// A raft: tarred logs on the water, cross bearers, a plank deck in random lengths with a
/// new plank here and there, a black rim beam with a red band, rope-wound mooring posts at
/// the corners, algae at the water line and red mooring chains down into the dark
/// (`p.size` = [x, freeboard, z]). It is an old raft, its deck weathered, patched and
/// overgrown ([`old_planks`], [`overgrowth`]), unless [`FRESH`] asks for a new one.
pub fn raft(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (lx, free, lz) = (s.x, s.y, s.z);
    let (hx, hz) = (lx * 0.5, lz * 0.5);
    // Logs along x, half under water.
    let log_r = 0.27;
    let n = (lz / (log_r * 2.0)).floor() as usize;
    let log_y = -free + 0.05;
    for i in 0..n {
        let z = -hz + log_r + (lz - log_r * 2.0) * i as f32 / (n - 1).max(1) as f32;
        b.vary(0.1);
        b.add(
            Mat::Lacquer,
            &cylinder(log_r, log_r * 0.95, lx - 0.1 + b.rng.s() * 0.1, 9),
            Vec3::new(b.rng.s() * 0.05, log_y, z),
            Quat::from_rotation_z(FRAC_PI_2) * Quat::from_rotation_y(b.rng.f() * TAU),
        );
    }
    b.plain();
    // Algae on the logs at the water line, round the edge.
    for (size, at) in [
        (
            Vec3::new(lx + 0.06, 0.1, 0.12),
            Vec3::new(0.0, -free + 0.02, hz),
        ),
        (
            Vec3::new(lx + 0.06, 0.1, 0.12),
            Vec3::new(0.0, -free + 0.02, -hz),
        ),
        (
            Vec3::new(0.12, 0.1, lz),
            Vec3::new(hx - 0.02, -free + 0.02, 0.0),
        ),
        (
            Vec3::new(0.12, 0.1, lz),
            Vec3::new(-hx + 0.02, -free + 0.02, 0.0),
        ),
    ] {
        b.vary(0.15);
        b.cube(Mat::Algae, size, at);
    }
    // Cross bearers on the logs.
    let bearers = ((lx / 1.6).ceil() as usize).max(2);
    for i in 0..=bearers {
        let x = -hx + 0.15 + (lx - 0.3) * i as f32 / bearers as f32;
        b.vary(0.06);
        b.cube(
            Mat::Lacquer,
            Vec3::new(0.2, 0.2, lz - 0.1),
            Vec3::new(x, -0.16, 0.0),
        );
    }
    // The deck: planks across the bearers in random lengths, joints staggered.
    let fresh = p.flags & FRESH != 0;
    if !fresh {
        old_planks(b, lx, lz, p.seed / 25);
    }
    let pw = 0.24;
    let rows = if fresh { (lx / pw).floor() as usize } else { 0 };
    for i in 0..rows {
        let x = -hx + pw * (i as f32 + 0.5);
        let mut z = -hz + 0.05 - b.rng.range(0.0, 1.6);
        while z < hz - 0.05 {
            let l = b.rng.range(1.6, 3.6);
            let (a, c) = (z.max(-hz + 0.05), (z + l).min(hz - 0.05));
            z += l;
            if c - a < 0.1 {
                continue;
            }
            b.vary(0.13);
            // One plank in fifteen is a newer one among the old: paler, the same grey wood.
            if b.rng.f() < 0.065 {
                let pale = b.rng.range(1.3, 1.55);
                b.tinted(Vec3::new(pale * 1.03, pale, pale * 0.96));
            }
            b.cube(
                Mat::Deck,
                Vec3::new(pw - 0.012, 0.06, c - a - 0.01),
                Vec3::new(x, -0.03, (a + c) * 0.5),
            );
        }
    }
    b.plain();
    b.solid(
        Mat::Deck,
        Vec3::new(lx, 0.8, lz),
        Vec3::new(0.0, -0.4, 0.0),
        Quat::IDENTITY,
    );
    // Rim beam, weathered like the planks, with a red band.
    for (size, at) in [
        (
            Vec3::new(lx + 0.3, 0.3, 0.16),
            Vec3::new(0.0, -0.08, hz + 0.08),
        ),
        (
            Vec3::new(lx + 0.3, 0.3, 0.16),
            Vec3::new(0.0, -0.08, -hz - 0.08),
        ),
        (Vec3::new(0.16, 0.3, lz), Vec3::new(hx + 0.08, -0.08, 0.0)),
        (Vec3::new(0.16, 0.3, lz), Vec3::new(-hx - 0.08, -0.08, 0.0)),
    ] {
        let (shade, warm) = (b.rng.range(0.42, 0.62), b.rng.s() * 0.08);
        b.tinted(super::boats::GREY * shade * Vec3::new(1.0 + warm, 1.0, 1.0 - warm));
        b.bevel(Mat::Boards, size, at, Quat::IDENTITY);
        b.plain();
        // (On its outer face only: on the inner one it showed red between the floor's boards.)
        let out = if size.x > size.z { Vec3::Z } else { Vec3::X };
        let out = out * at.dot(out).signum() * 0.006;
        let band = Vec3::new(size.x, 0.05, size.z);
        b.cube(Mat::LacquerRed, band, at + Vec3::Y * 0.02 + out);
    }
    // Mooring posts in a cluster at every corner ([`raft_posts`]): weathered, none quite
    // upright or the same height, rope wound round their heads and slung between them. The
    // middle of each edge stays clear for gangways and bridges.
    let posts = raft_posts(p);
    for k in (0..4).filter(|k| p.flags & (2 << k) == 0) {
        // The tie on the corner post's head.
        let mut corner: Option<Vec3> = None;
        let mut heads = Vec::new();
        for n in 0..3 {
            // (Rolled for a post that is left out too: what grows on the deck comes after
            // this, and stays where it is.)
            b.rng.f();
            let r = b.rng.range(0.085, 0.12);
            let lean =
                Quat::from_rotation_x(b.rng.s() * 0.06) * Quat::from_rotation_z(b.rng.s() * 0.06);
            b.outdoors(false, 0.2);
            let post = posts.iter().find(|post| (post.0, post.1) == (k, n));
            if let Some(&(_, _, at, h)) = post {
                b.add(
                    Mat::Beam,
                    &cylinder(r, r * 0.86, h + 0.5, 8),
                    at + Vec3::Y * (h * 0.5 - 0.25),
                    lean,
                );
            }
            b.plain();
            let turns = 2 + (b.rng.f() * 3.0) as usize;
            let Some(&(_, _, at, h)) = post else {
                continue;
            };
            b.solid(
                Mat::Beam,
                Vec3::new(0.22, h, 0.22),
                at + Vec3::Y * (h * 0.5),
                Quat::IDENTITY,
            );
            let head = at + lean * Vec3::Y * (h - 0.12);
            old_rope(b);
            for j in 0..turns {
                b.coil(
                    r + 0.012,
                    0.022,
                    10,
                    head - Vec3::Y * (j as f32 * 0.04),
                    lean,
                );
            }
            let tie = head - Vec3::Y * 0.06;
            if n == 0 {
                corner = Some(tie);
            } else {
                heads.push(tie);
            }
        }
        // Slack rope from the corner post to each of the others.
        for n in 0..2 {
            let slack = b.rng.range(0.18, 0.4);
            if let (Some(a), Some(&c)) = (corner, heads.get(n)) {
                old_rope(b);
                b.rope(Mat::Rope, a, c, slack, 0.016);
            }
        }
    }
    b.plain();
    if !fresh {
        overgrowth(b, lx, lz, p.seed / 25);
    }
    // Red mooring chains from two corners down into the water.
    if p.flags & 1 == 0 {
        for (x, z, dx, dz) in [(-hx, -hz, -1.0f32, -1.0f32), (hx, hz, 1.0, 1.0)] {
            let a = Vec3::new(x + dx * 0.1, -0.15, z + dz * 0.1);
            let e = a + Vec3::new(dx * 1.1, -2.2, dz * 1.1);
            chain(b, Mat::ChainRed, a, e, 0.2);
        }
    }
}

/// Rope bridge flag: a lantern hangs at each of a long bridge's gates.
pub const BRIDGE_LANTERNS: u32 = 1;
/// From this length a rope bridge's end posts are gates with a beam across.
pub const GATE_FROM: f32 = 8.0;

/// Planks hung on two sagging ropes, with hand lines, suspenders and posts at both ends
/// (`p.size` = [length, sag, width]); the ends are at deck height (y = 0). From 8 m long
/// the posts are gates to walk under, with a lantern each when the flag asks.
pub fn rope_bridge(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, sag, w) = (s.x, s.y, s.z);
    let half = len * 0.5;
    let y_at = |x: f32| {
        let t = (x + half) / len;
        -sag * 4.0 * t * (1.0 - t)
    };
    let slope = |x: f32| {
        let t = (x + half) / len;
        -sag * 4.0 * (1.0 - 2.0 * t) / len
    };
    let n = (len / 0.3).floor() as usize;
    for i in 0..n {
        let x = -half + 0.15 + (len - 0.3) * i as f32 / (n - 1).max(1) as f32;
        let rot = Quat::from_rotation_z(slope(x).atan() + b.rng.s() * 0.02)
            * Quat::from_rotation_y(b.rng.s() * 0.03);
        b.vary(0.15);
        b.cube_r(
            Mat::Deck,
            Vec3::new(0.22, 0.05, w + b.rng.s() * 0.06),
            Vec3::new(x, y_at(x) - 0.025, 0.0),
            rot,
        );
    }
    b.plain();
    // Foot ropes under the plank ends, hand lines over them, suspenders between.
    for e in [-1.0f32, 1.0] {
        let z = e * (w * 0.5 - 0.06);
        b.rope(
            Mat::Rope,
            Vec3::new(-half - 0.1, -0.06, z),
            Vec3::new(half + 0.1, -0.06, z),
            sag,
            0.03,
        );
        b.rope(
            Mat::LineRope,
            Vec3::new(-half - 0.1, 1.15, e * (w * 0.5 + 0.05)),
            Vec3::new(half + 0.1, 1.15, e * (w * 0.5 + 0.05)),
            sag * 0.75,
            0.028,
        );
        let m = (len / 0.6).floor() as usize;
        for i in 1..m {
            let x = -half + len * i as f32 / m as f32;
            let t = (x + half) / len;
            let top = 1.15 - sag * 0.75 * 4.0 * t * (1.0 - t);
            b.rod(
                Mat::Rope,
                Vec3::new(x, y_at(x) - 0.06, z),
                Vec3::new(x, top, e * (w * 0.5 + 0.05)),
                0.012,
                4,
            );
        }
        // Posts at both ends, black with red caps: head high on a short bridge, a gate to
        // walk under on a long one.
        let tall = if len >= GATE_FROM { 2.85 } else { 1.7 };
        for x in [-half - 0.12, half + 0.12] {
            let at = Vec3::new(x, -0.4, e * (w * 0.5 + 0.08));
            b.post(Mat::Lacquer, 0.08, 0.07, tall, at, 8);
            b.post(
                Mat::LacquerRed,
                0.09,
                0.09,
                0.1,
                at + Vec3::Y * (tall - 0.08),
                8,
            );
            b.solid(
                Mat::Lacquer,
                Vec3::new(0.16, tall - 0.4, 0.16),
                Vec3::new(x, (tall - 0.4) * 0.5, e * (w * 0.5 + 0.08)),
                Quat::IDENTITY,
            );
        }
    }
    if len >= GATE_FROM {
        // The gates' cross beams, lashed on, and a lantern out at one hand of each.
        for (k, x) in [-half - 0.12, half + 0.12].into_iter().enumerate() {
            let reach = w * 0.5 + 0.08;
            let hand = if k == 0 { 1.0 } else { -1.0 };
            let lit = p.flags & BRIDGE_LANTERNS != 0;
            let (near, far) = (
                Vec3::new(x, 2.22, -hand * (reach + 0.22)),
                Vec3::new(x, 2.22, hand * (reach + if lit { 0.62 } else { 0.22 })),
            );
            b.plain();
            b.beam(Mat::Lacquer, near, far, 0.09, 0.09);
            for e in [-1.0f32, 1.0] {
                b.post(Mat::Rope, 0.1, 0.1, 0.14, Vec3::new(x, 2.15, e * reach), 8);
            }
            if lit {
                let hang = far - Vec3::Z * (hand * 0.1);
                b.rod(Mat::Rope, hang, hang - Vec3::Y * 0.16, 0.008, 4);
                lantern_body(b, hang - Vec3::Y * 0.42);
            }
        }
    }
    // Walkable segments along the curve.
    let segs = ((len / 0.75).ceil() as usize).max(2);
    for i in 0..segs {
        let x0 = -half + len * i as f32 / segs as f32;
        let x1 = -half + len * (i + 1) as f32 / segs as f32;
        let (y0, y1) = (y_at(x0), y_at(x1));
        let l = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
        b.solid(
            Mat::Deck,
            Vec3::new(l + 0.02, 0.08, w),
            Vec3::new((x0 + x1) * 0.5, (y0 + y1) * 0.5 - 0.04, 0.0),
            Quat::from_rotation_z(((y1 - y0) / (x1 - x0)).atan()),
        );
    }
}

/// A stiff plank gangway with rails between two decks (`p.size` = [length, -, width]).
pub fn gangway(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, w) = (s.x, s.z);
    let half = len * 0.5;
    for e in [-1.0f32, 1.0] {
        b.vary(0.05);
        b.bevel(
            Mat::Lacquer,
            Vec3::new(len, 0.22, 0.1),
            Vec3::new(0.0, -0.17, e * (w * 0.5 - 0.05)),
            Quat::IDENTITY,
        );
        let n = ((len / 1.0).round() as usize).max(1);
        for i in 0..=n {
            let x = -half + 0.05 + (len - 0.1) * i as f32 / n as f32;
            b.plain();
            b.cube(
                Mat::Lacquer,
                Vec3::new(0.08, 1.05, 0.08),
                Vec3::new(x, 0.47, e * (w * 0.5 - 0.04)),
            );
        }
        b.bevel(
            Mat::LacquerRed,
            Vec3::new(len, 0.07, 0.11),
            Vec3::new(0.0, 1.0, e * (w * 0.5 - 0.04)),
            Quat::IDENTITY,
        );
        b.cube(
            Mat::Lacquer,
            Vec3::new(len, 0.04, 0.05),
            Vec3::new(0.0, 0.55, e * (w * 0.5 - 0.04)),
        );
        b.solid(
            Mat::Lacquer,
            Vec3::new(len, 1.0, 0.1),
            Vec3::new(0.0, 0.5, e * (w * 0.5 - 0.04)),
            Quat::IDENTITY,
        );
    }
    let n = (len / 0.25).floor() as usize;
    for i in 0..n {
        let x = -half + 0.125 + (len - 0.25) * i as f32 / (n - 1).max(1) as f32;
        b.vary(0.12);
        b.cube(
            Mat::Deck,
            Vec3::new(0.23, 0.05, w - 0.02),
            Vec3::new(x, -0.03, 0.0),
        );
    }
    b.plain();
    b.solid(
        Mat::Deck,
        Vec3::new(len, 0.1, w),
        Vec3::new(0.0, -0.05, 0.0),
        Quat::IDENTITY,
    );
}

/// A low stone anchor post: drums of dressed stone on a foot that goes down under the
/// water, an iron cap, a ring and a red chain to the raft it holds.
pub fn anchor(_p: &KitPiece, b: &mut Builder) {
    let r = 0.45;
    b.vary(0.08);
    b.add(
        Mat::Stone,
        &cylinder(r + 0.15, r + 0.1, 2.4, 8),
        Vec3::new(0.0, -1.2, 0.0),
        Quat::IDENTITY,
    );
    b.vary(0.1);
    b.add(
        Mat::Algae,
        &cylinder(r + 0.13, r + 0.13, 0.25, 8),
        Vec3::new(0.0, -0.05, 0.0),
        Quat::IDENTITY,
    );
    let mut y = 0.0;
    for k in 0..3 {
        let h = 0.42;
        b.vary(0.07);
        b.add(
            Mat::Ashlar,
            &cylinder(r - k as f32 * 0.02, r - k as f32 * 0.02 - 0.01, h - 0.02, 8),
            Vec3::new(0.0, y + h * 0.5, 0.0),
            Quat::from_rotation_y(k as f32 * 0.2),
        );
        y += h;
    }
    b.plain();
    b.add(
        Mat::Iron,
        &cylinder(r - 0.02, 0.18, 0.28, 8),
        Vec3::new(0.0, y + 0.14, 0.0),
        Quat::IDENTITY,
    );
    b.ball(Mat::Iron, 0.1, Vec3::new(0.0, y + 0.3, 0.0), 8);
    b.add(
        Mat::Iron,
        &cylinder(r + 0.03, r + 0.03, 0.06, 8),
        Vec3::new(0.0, 0.85, 0.0),
        Quat::IDENTITY,
    );
    let ring = Vec3::new(0.0, 0.85, r + 0.06);
    b.add(
        Mat::Iron,
        &torus(0.15, 0.025, 14),
        ring - Vec3::Y * 0.12,
        Quat::from_rotation_x(FRAC_PI_2),
    );
    chain(
        b,
        Mat::ChainRed,
        ring - Vec3::Y * 0.27,
        ring + Vec3::new(0.0, -1.6, 1.4),
        0.2,
    );
    b.solid(
        Mat::Stone,
        Vec3::new(r * 2.0, 1.6, r * 2.0),
        Vec3::new(0.0, 0.8, 0.0),
        Quat::IDENTITY,
    );
}

/// A pale glazed ceramic rain cistern on four lacquered legs with a funnel, iron bands, a
/// copper outlet with a tap and a ladder.
pub fn water_tower(_p: &KitPiece, b: &mut Builder) {
    let r = 1.0;
    let base = 2.5;
    let tank_h: f32 = 1.6;
    // Legs and braces.
    let lx = 0.75;
    for (x, z) in [(-lx, -lx), (lx, -lx), (-lx, lx), (lx, lx)] {
        b.vary(0.05);
        b.bevel(
            Mat::Lacquer,
            Vec3::new(0.16, base, 0.16),
            Vec3::new(x, base * 0.5, z),
            Quat::IDENTITY,
        );
        b.solid(
            Mat::Lacquer,
            Vec3::new(0.16, base, 0.16),
            Vec3::new(x, base * 0.5, z),
            Quat::IDENTITY,
        );
    }
    b.plain();
    for (a, c) in [
        ((-lx, -lx), (lx, -lx)),
        ((lx, -lx), (lx, lx)),
        ((lx, lx), (-lx, lx)),
        ((-lx, lx), (-lx, -lx)),
    ] {
        let (a, c) = (Vec3::new(a.0, 0.3, a.1), Vec3::new(c.0, 0.3, c.1));
        b.beam(Mat::LacquerRed, a, c + Vec3::Y * (base - 0.6), 0.08, 0.06);
        b.beam(Mat::LacquerRed, a + Vec3::Y * (base - 0.6), c, 0.08, 0.06);
        b.beam(
            Mat::Lacquer,
            a + Vec3::Y * (base - 0.3),
            c + Vec3::Y * (base - 0.3),
            0.14,
            0.12,
        );
    }
    // Platform.
    b.cube(
        Mat::Deck,
        Vec3::new(2.0, 0.1, 2.0),
        Vec3::new(0.0, base, 0.0),
    );
    b.solid(
        Mat::Deck,
        Vec3::new(2.0, 0.1, 2.0),
        Vec3::new(0.0, base, 0.0),
        Quat::IDENTITY,
    );
    // The tank: glazed tiles course by course.
    let n = 22;
    let ch = 0.4;
    let courses = (tank_h / ch).round() as usize;
    for k in 0..courses {
        let a0 = if k % 2 == 0 { 0.0 } else { PI / n as f32 };
        for i in 0..n {
            let a = a0 + TAU * i as f32 / n as f32;
            b.vary(0.06);
            b.cube_r(
                Mat::Ceramic,
                Vec3::new(2.0 * r * (PI / n as f32).tan() - 0.01, ch - 0.01, 0.05),
                Vec3::new(
                    a.cos() * (r - 0.025),
                    base + 0.05 + ch * (k as f32 + 0.5),
                    -a.sin() * (r - 0.025),
                ),
                Quat::from_rotation_y(a + FRAC_PI_2),
            );
        }
    }
    b.plain();
    let top = base + 0.05 + tank_h;
    b.add(
        Mat::Mortar,
        &cylinder(r - 0.04, r - 0.04, tank_h, 16),
        Vec3::new(0.0, base + 0.05 + tank_h * 0.5, 0.0),
        Quat::IDENTITY,
    );
    for y in [base + 0.25, base + tank_h * 0.5 + 0.05, top - 0.15] {
        b.add(
            Mat::Iron,
            &torus(r + 0.005, 0.02, 24),
            Vec3::new(0.0, y, 0.0),
            Quat::IDENTITY,
        );
    }
    // A domed lid and the rain funnel.
    b.add(
        Mat::Ceramic,
        &cylinder(r + 0.04, 0.35, 0.45, 22),
        Vec3::new(0.0, top + 0.22, 0.0),
        Quat::IDENTITY,
    );
    b.add(
        Mat::Copper,
        &cylinder(0.12, 0.38, 0.35, 14),
        Vec3::new(0.0, top + 0.62, 0.0),
        Quat::IDENTITY,
    );
    b.add(
        Mat::Copper,
        &torus(0.38, 0.025, 14),
        Vec3::new(0.0, top + 0.8, 0.0),
        Quat::IDENTITY,
    );
    // Outlet and tap.
    b.rod(
        Mat::Copper,
        Vec3::new(0.0, base + 0.1, r - 0.2),
        Vec3::new(0.0, base - 0.6, r - 0.2),
        0.04,
        8,
    );
    b.rod(
        Mat::Copper,
        Vec3::new(0.0, base - 0.6, r - 0.2),
        Vec3::new(0.0, base - 0.6, r + 0.05),
        0.035,
        8,
    );
    b.rod(
        Mat::Brass,
        Vec3::new(-0.08, base - 0.5, r + 0.02),
        Vec3::new(0.08, base - 0.5, r + 0.02),
        0.015,
        6,
    );
    // Ladder up one side.
    for e in [-1.0f32, 1.0] {
        b.rod(
            Mat::Lacquer,
            Vec3::new(lx + 0.15, 0.0, e * 0.2),
            Vec3::new(lx + 0.15, base + 0.9, e * 0.2),
            0.025,
            6,
        );
    }
    let mut y = 0.3;
    while y < base + 0.8 {
        b.rod(
            Mat::Deck,
            Vec3::new(lx + 0.15, y, -0.2),
            Vec3::new(lx + 0.15, y, 0.2),
            0.018,
            5,
        );
        y += 0.3;
    }
}

/// A Rainworks tank: a tall riveted cylinder of grey plate on a timber cradle, hooped, with
/// a shallow cone lid, a hatch, a ladder up its side and an outlet pipe (`p.size` =
/// [diameter, height, diameter]).
pub fn tank(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (r, h) = (s.x * 0.5, s.y);
    let base = 0.45;
    let shell = h - base - 0.7;
    for z in [-r * 0.55, r * 0.55] {
        b.vary(0.06);
        b.cube(
            Mat::Beam,
            Vec3::new(s.x + 0.5, base, 0.34),
            Vec3::new(0.0, base * 0.5, z),
        );
    }
    // Plates course by course, each its own shade of weathered grey.
    let n = 14;
    let ch = 1.25;
    let courses = (shell / ch).round().max(1.0) as usize;
    let ch = shell / courses as f32;
    for k in 0..courses {
        let a0 = if k % 2 == 0 { 0.0 } else { PI / n as f32 };
        for i in 0..n {
            let a = a0 + TAU * i as f32 / n as f32;
            b.vary(0.1);
            b.cube_r(
                Mat::Lead,
                Vec3::new(2.0 * r * (PI / n as f32).tan() - 0.012, ch - 0.012, 0.04),
                Vec3::new(
                    a.cos() * (r - 0.02),
                    base + ch * (k as f32 + 0.5),
                    -a.sin() * (r - 0.02),
                ),
                Quat::from_rotation_y(a + FRAC_PI_2),
            );
        }
    }
    b.plain();
    b.add(
        Mat::Iron,
        &cylinder(r - 0.035, r - 0.035, shell, 20),
        Vec3::new(0.0, base + shell * 0.5, 0.0),
        Quat::IDENTITY,
    );
    b.solid(
        Mat::Lead,
        Vec3::new(r * 1.7, h, r * 1.7),
        Vec3::new(0.0, h * 0.5, 0.0),
        Quat::IDENTITY,
    );
    for k in 0..=courses {
        b.add(
            Mat::Iron,
            &torus(r + 0.012, 0.035, 28),
            Vec3::new(0.0, base + ch * k as f32, 0.0),
            Quat::IDENTITY,
        );
    }
    // The lid, its hatch and the vent.
    let top = base + shell;
    b.add(
        Mat::Lead,
        &cylinder(r + 0.08, 0.3, 0.6, 24),
        Vec3::new(0.0, top + 0.3, 0.0),
        Quat::IDENTITY,
    );
    b.post(
        Mat::Iron,
        0.28,
        0.28,
        0.12,
        Vec3::new(0.0, top + 0.58, 0.0),
        12,
    );
    b.post(
        Mat::Copper,
        0.07,
        0.07,
        0.5,
        Vec3::new(r * 0.5, top + 0.3, 0.0),
        8,
    );
    // Rungs up the side and the outlet with its wheel.
    for side in [-0.22f32, 0.22] {
        b.rod(
            Mat::Iron,
            Vec3::new(side, base, r + 0.12),
            Vec3::new(side, top + 0.1, r + 0.12),
            0.02,
            5,
        );
    }
    let mut y = base + 0.35;
    while y < top {
        b.rod(
            Mat::Iron,
            Vec3::new(-0.22, y, r + 0.12),
            Vec3::new(0.22, y, r + 0.12),
            0.016,
            5,
        );
        y += 0.32;
    }
    b.rod(
        Mat::Copper,
        Vec3::new(r - 0.05, base + 0.5, 0.0),
        Vec3::new(r + 0.55, base + 0.5, 0.0),
        0.09,
        10,
    );
    b.rod(
        Mat::Copper,
        Vec3::new(r + 0.5, base + 0.5, 0.0),
        Vec3::new(r + 0.5, 0.0, 0.0),
        0.09,
        10,
    );
    b.add(
        Mat::ChainRed,
        &torus(0.17, 0.025, 14),
        Vec3::new(r + 0.3, base + 0.72, 0.0),
        Quat::IDENTITY,
    );
}

/// A market awning on poles with stripes, a scalloped valance, guy lines and a trestle of
/// goods under it (`p.size` = [width, height, depth]; the seed picks the colour).
pub fn awning(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h, d) = (s.x, s.y, s.z);
    let colours = [
        Mat::AwningRed,
        Mat::AwningBlue,
        Mat::AwningGold,
        Mat::AwningGreen,
    ];
    let colour = colours[(p.seed % 4) as usize];
    let (back_h, front_h) = (h, h - 0.45);
    let pole = |b: &mut Builder, x: f32, z: f32, top: f32| {
        b.plain();
        b.post(Mat::Lacquer, 0.045, 0.04, top, Vec3::new(x, 0.0, z), 8);
        b.ball(Mat::Brass, 0.05, Vec3::new(x, top + 0.03, z), 8);
    };
    for e in [-1.0f32, 1.0] {
        pole(b, e * w * 0.5, -d * 0.5, back_h);
        pole(b, e * w * 0.5, d * 0.5, front_h);
        // Guy lines to pegs.
        b.rod(
            Mat::Rope,
            Vec3::new(e * w * 0.5, front_h, d * 0.5),
            Vec3::new(e * (w * 0.5 + 0.5), 0.02, d * 0.5 + 0.9),
            0.008,
            4,
        );
        b.cube(
            Mat::Beam,
            Vec3::new(0.04, 0.15, 0.04),
            Vec3::new(e * (w * 0.5 + 0.5), 0.05, d * 0.5 + 0.9),
        );
    }
    // Canvas in stripes, sloping down to the front.
    let drop = back_h - front_h;
    let slope = (drop / d).atan();
    let cl = (d * d + drop * drop).sqrt() + 0.1;
    let stripes = ((w / 0.32).round() as usize).max(2);
    let sw = w / stripes as f32;
    for i in 0..stripes {
        let x = -w * 0.5 + sw * (i as f32 + 0.5);
        let mat = if i % 2 == 0 { colour } else { Mat::Canvas };
        b.vary(0.04);
        b.cube_r(
            mat,
            Vec3::new(sw + 0.002, 0.02, cl),
            Vec3::new(x, (back_h + front_h) * 0.5 + 0.03, 0.0),
            Quat::from_rotation_x(slope),
        );
        // Scalloped valance at the front.
        b.cube(
            mat,
            Vec3::new(sw + 0.002, 0.22, 0.015),
            Vec3::new(x, front_h - 0.08, d * 0.5 + 0.06),
        );
        b.add(
            mat,
            &cylinder(sw * 0.5, sw * 0.5, 0.015, 10),
            Vec3::new(x, front_h - 0.19, d * 0.5 + 0.06),
            Quat::from_rotation_x(FRAC_PI_2),
        );
    }
    b.plain();
    // A trestle table with goods.
    let ty = 0.85;
    b.cube(
        Mat::Planks,
        Vec3::new(w - 0.4, 0.05, d * 0.5),
        Vec3::new(0.0, ty, d * 0.15),
    );
    for e in [-1.0f32, 1.0] {
        let x = e * (w * 0.5 - 0.35);
        for s in [-1.0f32, 1.0] {
            b.rod(
                Mat::Beam,
                Vec3::new(x + s * 0.2, 0.0, d * 0.15),
                Vec3::new(x - s * 0.05, ty - 0.03, d * 0.15),
                0.025,
                5,
            );
        }
    }
    b.solid(
        Mat::Planks,
        Vec3::new(w - 0.4, ty, d * 0.5),
        Vec3::new(0.0, ty * 0.5, d * 0.15),
        Quat::IDENTITY,
    );
    let goods = [Mat::Apple, Mat::FlowerGold, Mat::Leaves, Mat::FlowerViolet];
    let baskets = ((w - 0.6) / 0.55).floor() as usize;
    for i in 0..baskets {
        let x = -(w - 0.6) * 0.5 + 0.27 + 0.55 * i as f32;
        let at = Vec3::new(x, ty + 0.03, d * 0.15);
        b.vary(0.1);
        b.add(
            Mat::Hay,
            &cylinder(0.2, 0.24, 0.16, 12),
            at + Vec3::Y * 0.08,
            Quat::IDENTITY,
        );
        let g = goods[(i + p.seed as usize) % goods.len()];
        for j in 0..7 {
            let a = j as f32 * 2.4;
            let rr = if j == 0 { 0.0 } else { 0.11 };
            b.vary(0.12);
            b.ball(
                g,
                0.065,
                at + Vec3::new(
                    a.cos() * rr,
                    0.2 + if j == 0 { 0.05 } else { 0.0 },
                    a.sin() * rr,
                ),
                6,
            );
        }
    }
    b.plain();
    // Crates behind.
    b.vary(0.1);
    b.bevel(
        Mat::Planks,
        Vec3::new(0.5, 0.45, 0.45),
        Vec3::new(-w * 0.25, 0.225, -d * 0.3),
        Quat::from_rotation_y(0.2),
    );
    b.vary(0.1);
    b.bevel(
        Mat::Planks,
        Vec3::new(0.5, 0.45, 0.45),
        Vec3::new(-w * 0.25 + 0.05, 0.675, -d * 0.3),
        Quat::from_rotation_y(-0.1),
    );
    b.plain();
}

/// A lacquered pole with a curved arm and a hanging amber paper lantern.
pub fn lantern(_p: &KitPiece, b: &mut Builder) {
    let h = 3.1;
    b.post(Mat::Stone, 0.16, 0.14, 0.2, Vec3::ZERO, 8);
    b.post(Mat::Lacquer, 0.06, 0.05, h, Vec3::ZERO, 8);
    b.post(
        Mat::LacquerRed,
        0.07,
        0.07,
        0.12,
        Vec3::new(0.0, h - 0.5, 0.0),
        8,
    );
    b.solid(
        Mat::Lacquer,
        Vec3::new(0.15, h, 0.15),
        Vec3::new(0.0, h * 0.5, 0.0),
        Quat::IDENTITY,
    );
    // The arm: three segments curving out and over.
    let pts = [
        Vec3::new(0.0, h - 0.1, 0.0),
        Vec3::new(0.25, h + 0.05, 0.0),
        Vec3::new(0.55, h + 0.05, 0.0),
        Vec3::new(0.7, h - 0.05, 0.0),
    ];
    for w in pts.windows(2) {
        b.rod(Mat::Lacquer, w[0], w[1], 0.03, 6);
    }
    let hang = Vec3::new(0.7, h - 0.05, 0.0);
    b.rod(Mat::Iron, hang, hang - Vec3::Y * 0.2, 0.008, 4);
    lantern_body(b, hang - Vec3::Y * 0.5);
}

/// [`boat_lamp`] flag: an iron storm lantern with amber panes in place of the paper one.
pub const STORM: u32 = 1;

/// Rope that has been out on a quay for a while: darker, no two lengths quite alike.
fn old_rope(b: &mut Builder) {
    b.vary(0.16);
    b.tint *= Vec3::new(0.74, 0.73, 0.72);
}

/// A boat's light for the evening: a slender pole stepped in a block at the gunwale and
/// lashed there, leaning out over the water (+x), with a crook at its head and a lantern
/// under it. The size's height is the pole's (1.4 to 2.8 m). Its origin is the foot of the
/// block. The lantern glows; a light for it is the scene's to add.
pub fn boat_lamp(p: &KitPiece, b: &mut Builder) {
    let h = p.size().y.clamp(1.4, 2.8);
    let lean = 0.1 + b.rng.f() * 0.06;
    b.vary(0.1);
    b.bevel(
        Mat::Deck,
        Vec3::new(0.2, 0.14, 0.16),
        Vec3::new(0.0, 0.07, 0.0),
        Quat::IDENTITY,
    );
    // The pole, and the lashing that holds it to the thwart.
    let top = Vec3::new(lean.sin() * h, lean.cos() * h, 0.0);
    // One stave of ash, bent over at its head by steam: out, and then down a little. Slimmer
    // the further it goes.
    let out = top + Vec3::new(0.46, -0.04, 0.0);
    let over = top + Vec3::new(0.1 + lean.sin() * 0.2, 0.24, 0.0);
    let mut last = Vec3::new(0.0, 0.1, 0.0);
    b.outdoors(false, 0.3);
    for (i, t) in [0.0f32, 0.12, 0.26, 0.4, 0.54, 0.68, 0.84, 1.0]
        .into_iter()
        .enumerate()
    {
        let to = top.lerp(over, t).lerp(over.lerp(out, t), t);
        b.rod(Mat::Beam, last, to, 0.024 - 0.0014 * i as f32, 7);
        last = to;
    }
    b.plain();
    for y in [0.2f32, 0.224, 0.248, 0.272] {
        b.coil(
            0.034,
            0.011,
            8,
            Vec3::new(lean.sin() * y, y, 0.0),
            Quat::from_rotation_z(-lean),
        );
    }
    let hang = out;
    if p.flags & STORM == 0 {
        b.rod(Mat::Iron, hang, hang - Vec3::Y * 0.16, 0.006, 4);
        lantern_body(b, hang - Vec3::Y * 0.44);
        return;
    }
    storm_lantern(b, hang);
}

/// An iron storm lantern hung from `hang`: a ring, a cap, four bars, amber panes and a base.
pub fn storm_lantern(b: &mut Builder, hang: Vec3) {
    let mid = hang - Vec3::Y * 0.3;
    b.add(
        Mat::Iron,
        &torus(0.045, 0.007, 10),
        hang - Vec3::Y * 0.05,
        Quat::from_rotation_x(FRAC_PI_2),
    );
    b.add(
        Mat::Iron,
        &cylinder(0.11, 0.035, 0.07, 8),
        mid + Vec3::Y * 0.165,
        Quat::IDENTITY,
    );
    b.add(
        Mat::Paper,
        &cylinder(0.075, 0.075, 0.26, 8),
        mid,
        Quat::IDENTITY,
    );
    for k in 0..4 {
        let a = FRAC_PI_2 * k as f32 + 0.4;
        let out = Vec3::new(a.cos() * 0.088, 0.0, a.sin() * 0.088);
        b.rod(
            Mat::Iron,
            mid + out - Vec3::Y * 0.13,
            mid + out + Vec3::Y * 0.13,
            0.006,
            4,
        );
    }
    b.add(
        Mat::Iron,
        &cylinder(0.1, 0.11, 0.04, 8),
        mid - Vec3::Y * 0.15,
        Quat::IDENTITY,
    );
}

/// A paper lantern with red caps and ribs and a tassel, its middle at `at`.
pub fn lantern_body(b: &mut Builder, at: Vec3) {
    b.add(Mat::Paper, &uv_sphere(0.22, 12), at, Quat::IDENTITY);
    b.add(
        Mat::Paper,
        &cylinder(0.215, 0.215, 0.18, 14),
        at,
        Quat::IDENTITY,
    );
    for y in [-0.15f32, 0.0, 0.15] {
        let r = (0.225f32 * 0.225 - (y * 0.7) * (y * 0.7)).max(0.01).sqrt();
        b.add(
            Mat::LacquerRed,
            &cylinder(r + 0.007, r + 0.007, 0.015, 16),
            at + Vec3::Y * y,
            Quat::IDENTITY,
        );
    }
    b.add(
        Mat::LacquerRed,
        &cylinder(0.1, 0.1, 0.07, 10),
        at + Vec3::Y * 0.24,
        Quat::IDENTITY,
    );
    b.add(
        Mat::LacquerRed,
        &cylinder(0.1, 0.1, 0.07, 10),
        at - Vec3::Y * 0.24,
        Quat::IDENTITY,
    );
    b.add(
        Mat::LacquerRed,
        &cylinder(0.02, 0.05, 0.22, 6),
        at - Vec3::Y * 0.4,
        Quat::IDENTITY,
    );
}

/// A flat-bottomed skiff on the water with thwarts, oars, a crate and a coiled line; its
/// origin at the water line.
pub fn skiff(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, w) = (s.x, s.z);
    let half = len * 0.5;
    let (hull, strake) = match p.style {
        Style::Lacquer => (Mat::Lacquer, Mat::LacquerRed),
        _ => (Mat::Planks, Mat::Beam),
    };
    // Plan: beam at x, narrowing to the ends; the sheer rising at bow and stern.
    let beam_at = |x: f32| {
        let t = (x / half).abs();
        (w * 0.5) * (1.0 - 0.72 * t.powf(2.2))
    };
    let sheer = |x: f32| 0.38 + 0.22 * (x / half).powi(4);
    let n = 12;
    let bottom = -0.22;
    for i in 0..n {
        let x0 = -half + len * i as f32 / n as f32;
        let x1 = -half + len * (i + 1) as f32 / n as f32;
        // Bottom planks.
        let (b0, b1) = (beam_at(x0) * 0.8, beam_at(x1) * 0.8);
        b.vary(0.06);
        b.cube(
            hull,
            Vec3::new(x1 - x0 + 0.01, 0.05, (b0 + b1) - 0.02),
            Vec3::new((x0 + x1) * 0.5, bottom, 0.0),
        );
        for e in [-1.0f32, 1.0] {
            // Three strakes flaring out, the top one red.
            for k in 0..3 {
                let f0 = k as f32 / 3.0;
                let f1 = (k + 1) as f32 / 3.0;
                let lo = |x: f32, f: f32| {
                    let z = beam_at(x) * (0.8 + 0.2 * f);
                    let y = bottom + (sheer(x) - bottom) * f;
                    Vec3::new(x, y, e * z)
                };
                let (a0, a1) = (lo(x0, f0), lo(x1, f0));
                let (c0, c1) = (lo(x0, f1), lo(x1, f1));
                let mid0 = (a0 + c0) * 0.5;
                let mid1 = (a1 + c1) * 0.5;
                let hgt = ((c0 - a0).length() + (c1 - a1).length()) * 0.5;
                b.vary(0.05);
                let mat = if k == 2 { strake } else { hull };
                // Lay the strake as a beam from mid0 to mid1, tilted by its flare.
                let dir = (mid1 - mid0).normalize_or(Vec3::X);
                let up = ((c0 + c1) * 0.5 - (a0 + a1) * 0.5).normalize_or(Vec3::Y);
                let side = dir.cross(up).normalize_or(Vec3::Z);
                let up = side.cross(dir);
                let rot = Quat::from_mat3(&engine_core::math::Mat3::from_cols(dir, up, side));
                b.cube_r(
                    mat,
                    Vec3::new((mid1 - mid0).length() + 0.02, hgt + 0.01, 0.035),
                    (mid0 + mid1) * 0.5,
                    rot,
                );
            }
        }
    }
    b.plain();
    // Stem and stern posts, thwarts, oars, a crate and a line.
    for e in [-1.0f32, 1.0] {
        b.beam(
            strake,
            Vec3::new(e * (half - 0.05), bottom, 0.0),
            Vec3::new(e * (half + 0.08), sheer(e * half) + 0.12, 0.0),
            0.1,
            0.08,
        );
    }
    for x in [-half * 0.45, 0.1, half * 0.5] {
        b.vary(0.08);
        b.cube(
            Mat::Planks,
            Vec3::new(0.24, 0.04, beam_at(x) * 1.9),
            Vec3::new(x, 0.12, 0.0),
        );
    }
    b.plain();
    for e in [-1.0f32, 1.0] {
        b.rod(
            Mat::Planks,
            Vec3::new(-half * 0.6, 0.16, e * 0.22),
            Vec3::new(half * 0.55, 0.2, e * 0.3),
            0.022,
            6,
        );
        b.cube_r(
            Mat::Planks,
            Vec3::new(0.55, 0.015, 0.13),
            Vec3::new(half * 0.55 + 0.2, 0.2, e * 0.32),
            Quat::from_rotation_y(-0.08 * e),
        );
    }
    b.vary(0.1);
    b.bevel(
        Mat::Planks,
        Vec3::new(0.45, 0.35, 0.4),
        Vec3::new(-half * 0.2, -0.02, 0.0),
        Quat::from_rotation_y(0.3),
    );
    b.plain();
    for j in 0..3 {
        b.coil(
            0.16 - j as f32 * 0.02,
            0.02,
            12,
            Vec3::new(half * 0.72, -0.17 + j as f32 * 0.035, 0.0),
            Quat::IDENTITY,
        );
    }
    b.solid(
        Mat::Planks,
        Vec3::new(len, 0.6, w),
        Vec3::new(0.0, 0.05, 0.0),
        Quat::IDENTITY,
    );
}
