//! Arena City: a city built into the seats of a colossal arena. The bowl is rings of stone
//! terraces stepping up and back from a round floor, cut by radial stairs; the floor is
//! paving between channels, with round stages on it and a warded wall round it.
//!
//! Ring pieces ([`terrace`], [`ring_stair`]) are sectors of a ring: their origin is the middle
//! of their inner edge at their foot, the arena's centre lies toward +Z and the piece runs
//! back to −Z. `size` = [the inner edge's distance from the centre, rise, depth] and the low
//! bits of `flags` are the sector's angle in tenths of a degree, so every sector of a ring is
//! one shared mesh. [`floor_quadrant`] and [`round_stage`] have their origin at their centre.

use std::f32::consts::{FRAC_PI_2, TAU};

use engine_core::math::{Quat, Vec2, Vec3};

use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;

/// The bits of a ring piece's flags that hold its angle, tenths of a degree.
pub const ANGLE_BITS: u32 = 0xfff;
/// A terrace with no balustrade along its inner edge (houses stand there).
pub const NO_RAIL: u32 = 0x1000;
/// A terrace whose inner face stands in water: a quay, with mooring rings and a landing step.
pub const QUAY: u32 = 0x2000;
/// A terrace with a parapet along its outer edge (the bowl's rim).
pub const RIM: u32 = 0x4000;
/// A stage that is the Grand Exchange: lifting plinth, trapdoors and bidding lanterns.
pub const EXCHANGE: u32 = 1;

/// How far a ring piece's stone goes below its foot (into the ring below, or the water).
const FOOT: f32 = 0.6;

/// A ring piece's flags for a sector `degrees` wide.
pub fn sector(degrees: f32) -> u32 {
    ((degrees * 10.0).round() as u32).clamp(1, ANGLE_BITS)
}

/// Half a ring piece's angle, radians (8 degrees where its flags give none).
pub(super) fn half_angle(p: &KitPiece) -> f32 {
    let tenths = p.flags & ANGLE_BITS;
    let degrees = if tenths == 0 {
        8.0
    } else {
        tenths as f32 / 10.0
    };
    (degrees * 0.5).to_radians()
}

/// A level slab over the convex outline `pts` (x, z), from `y0` up to `y1`.
pub(super) fn slab(b: &mut Builder, mat: Mat, pts: &[(f32, f32)], y0: f32, y1: f32) {
    let mut poly: Vec<Vec2> = pts.iter().map(|&(x, z)| Vec2::new(x, -z)).collect();
    let area: f32 = (0..poly.len())
        .map(|i| {
            let (a, c) = (poly[i], poly[(i + 1) % poly.len()]);
            a.x * c.y - c.x * a.y
        })
        .sum();
    if area < 0.0 {
        poly.reverse();
    }
    b.prism(
        mat,
        &poly,
        y1 - y0,
        Vec3::new(0.0, (y0 + y1) * 0.5, 0.0),
        Quat::from_rotation_x(-FRAC_PI_2),
    );
}

/// Dressed blocks in courses on the face at `z` that looks toward +Z, between `x0` and `x1`
/// and from `y0` up to `y1`, standing `t` proud.
fn ashlar_face(b: &mut Builder, x0: f32, x1: f32, y0: f32, y1: f32, z: f32, t: f32) {
    let mut y = y0;
    let mut row = 0;
    while y < y1 - 0.02 {
        let h = b.rng.range(0.36, 0.48).min(y1 - y);
        let mut x = x0
            - if row % 2 == 1 {
                b.rng.range(0.3, 0.6)
            } else {
                b.rng.range(0.0, 0.2)
            };
        while x < x1 - 0.02 {
            let w = b.rng.range(0.7, 1.3);
            let (a, c) = (x.max(x0), (x + w).min(x1));
            x += w;
            if c - a > 0.04 {
                // Each block its own shade, now and then a stained one, and a little proud
                // of or behind its neighbours so the joints catch the light.
                b.vary(0.12);
                if b.rng.f() < 0.12 {
                    b.tint *= 0.84;
                }
                let proud = b.rng.range(0.0, 0.03);
                b.cube(
                    Mat::Limestone,
                    Vec3::new(c - a - 0.022, h - 0.022, t + proud),
                    Vec3::new((a + c) * 0.5, y + h * 0.5, z + (t + proud) * 0.5 - 0.02),
                );
            }
        }
        y += h;
        row += 1;
    }
    b.plain();
}

/// Paving slabs in rows across a sector, from `z0` back to `z1` (`z1` < `z0`), their tops at
/// `y`; `half(z)` is half the sector's width there.
pub(super) fn flag_rows(b: &mut Builder, z0: f32, z1: f32, y: f32, half: impl Fn(f32) -> f32) {
    let mut z = z0;
    while z > z1 + 0.02 {
        let d = b.rng.range(0.7, 1.0).min(z - z1);
        let w = half(z - d * 0.5);
        let mut x = -w - b.rng.range(0.0, 0.5);
        while x < w - 0.02 {
            let l = b.rng.range(0.8, 1.4);
            let (a, c) = (x.max(-w), (x + l).min(w));
            x += l;
            if c - a > 0.05 {
                b.vary(0.13);
                b.tint *= 0.86;
                let sunk = b.rng.range(0.0, 0.012);
                b.cube(
                    Mat::Limestone,
                    Vec3::new(c - a - 0.024, 0.08, d - 0.024),
                    Vec3::new((a + c) * 0.5, y - 0.04 - sunk, z - d * 0.5),
                );
            }
        }
        z -= d;
    }
    b.plain();
}

/// A stone balustrade along x from `x0` to `x1` at `z`, standing on `y`: a plinth, square
/// balusters, a rail and a pier at each end.
pub(super) fn balustrade(b: &mut Builder, x0: f32, x1: f32, y: f32, z: f32) {
    let len = x1 - x0;
    if len < 0.6 {
        return;
    }
    let mid = (x0 + x1) * 0.5;
    b.plain();
    b.cube(
        Mat::Limestone,
        Vec3::new(len, 0.14, 0.3),
        Vec3::new(mid, y + 0.07, z),
    );
    b.cube(
        Mat::Limestone,
        Vec3::new(len, 0.12, 0.34),
        Vec3::new(mid, y + 0.96, z),
    );
    let n = ((len - 0.5) / 0.32).floor().max(1.0) as usize;
    let gap = (len - 0.5) / n as f32;
    for i in 0..n {
        let x = x0 + 0.25 + gap * (i as f32 + 0.5);
        b.vary(0.05);
        b.post(
            Mat::Limestone,
            0.085,
            0.06,
            0.38,
            Vec3::new(x, y + 0.14, z),
            6,
        );
        b.post(
            Mat::Limestone,
            0.06,
            0.085,
            0.38,
            Vec3::new(x, y + 0.52, z),
            6,
        );
    }
    b.plain();
    for x in [x0 + 0.17, x1 - 0.17] {
        b.cube(
            Mat::Limestone,
            Vec3::new(0.34, 1.12, 0.4),
            Vec3::new(x, y + 0.56, z),
        );
        b.cube(
            Mat::Limestone,
            Vec3::new(0.44, 0.08, 0.5),
            Vec3::new(x, y + 1.16, z),
        );
    }
    b.solid(
        Mat::Limestone,
        Vec3::new(len, 1.1, 0.3),
        Vec3::new(mid, y + 0.55, z),
        Quat::IDENTITY,
    );
}

/// The colliders of a sector's body: three slices from front to back.
pub(super) fn sector_solids(b: &mut Builder, r: f32, d: f32, tan: f32, y0: f32, y1: f32) {
    for k in 0..3 {
        let (za, zb) = (-d * k as f32 / 3.0, -d * (k + 1) as f32 / 3.0);
        let w = (r - (za + zb) * 0.5) * tan;
        b.solid(
            Mat::Limestone,
            Vec3::new(w * 2.0, y1 - y0, za - zb),
            Vec3::new(0.0, (y0 + y1) * 0.5, (za + zb) * 0.5),
            Quat::IDENTITY,
        );
    }
}

/// A sector of a ring terrace (`p.size` = [inner edge from the centre, rise, depth]; the
/// flags' low bits its angle): a stone body with a dressed face toward the arena, a moulded
/// cope, paving on top and a balustrade along the inner edge ([`NO_RAIL`] leaves it off,
/// [`QUAY`] gives the face mooring rings and a landing step, [`RIM`] a parapet at the back).
pub fn terrace(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (r, rise, d) = (s.x.max(4.0), s.y.max(0.3), s.z.max(1.0));
    let tan = half_angle(p).tan();
    let (wi, wo) = (r * tan, (r + d) * tan);
    b.plain();
    slab(
        b,
        Mat::Mortar,
        &[(-wi, 0.0), (wi, 0.0), (wo, -d), (-wo, -d)],
        -FOOT,
        rise - 0.08,
    );
    sector_solids(b, r, d, tan, -FOOT, rise);
    ashlar_face(b, -wi, wi, -FOOT, rise - 0.16, 0.0, 0.14);
    // The cope: a moulded course that overhangs the face.
    b.cube(
        Mat::Limestone,
        Vec3::new(wi * 2.0 + 0.02, 0.16, 0.5),
        Vec3::new(0.0, rise - 0.08, 0.02),
    );
    b.cube(
        Mat::Limestone,
        Vec3::new(wi * 2.0 + 0.02, 0.07, 0.42),
        Vec3::new(0.0, rise - 0.2, 0.04),
    );
    flag_rows(b, -0.22, -d, rise, |z| (r - z) * tan);
    if p.flags & NO_RAIL == 0 {
        balustrade(b, -wi, wi, rise, -0.2);
    }
    if p.flags & QUAY != 0 {
        // Iron mooring rings on the face and a landing step at the water.
        let n = (wi * 2.0 / 3.5).floor().max(1.0) as usize;
        for i in 0..n {
            let x = -wi + wi * 2.0 * (i as f32 + 0.5) / n as f32;
            b.cube(
                Mat::Iron,
                Vec3::new(0.1, 0.1, 0.08),
                Vec3::new(x, rise - 0.75, 0.16),
            );
            b.at(
                Vec3::new(x, rise - 0.9, 0.2),
                Quat::from_rotation_x(FRAC_PI_2),
                |b| b.ring(Mat::Iron, 0.11, 8, 0.03, 0.03, 0.0, 0.0, 0.0),
            );
        }
        b.vary(0.06);
        let along = b.rng.s() * wi * 0.4;
        b.cube(
            Mat::Limestone,
            Vec3::new((wi * 0.5).min(2.4), 0.2, 0.7),
            Vec3::new(along, rise - 1.25, 0.4),
        );
        b.plain();
    }
    if p.flags & RIM != 0 {
        // The rim's parapet: a breast-high wall with a cope along the outer edge.
        b.cube(
            Mat::Limestone,
            Vec3::new(wo * 2.0 + 0.04, 1.15, 0.45),
            Vec3::new(0.0, rise + 0.575, -d + 0.225),
        );
        b.cube(
            Mat::Limestone,
            Vec3::new(wo * 2.0 + 0.04, 0.1, 0.6),
            Vec3::new(0.0, rise + 1.2, -d + 0.225),
        );
        b.solid(
            Mat::Limestone,
            Vec3::new(wo * 2.0, 1.25, 0.45),
            Vec3::new(0.0, rise + 0.62, -d + 0.225),
            Quat::IDENTITY,
        );
    }
}

/// A sector of a ring that is a great stair (`p.size` and the angle as [`terrace`]): a flight
/// of steps from the ring below up to this ring's level, a paved landing behind it and a
/// dressed cheek wall with a cope at either side.
pub fn ring_stair(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (r, rise, d) = (s.x.max(4.0), s.y.max(0.3), s.z.max(2.0));
    let half = half_angle(p);
    let tan = half.tan();
    let cheek = 0.45;
    // A tall rise is climbed as a stadium's stair is, steeply, and keeps a short landing at
    // its top; a low one keeps more than half its depth as landing.
    let n = (rise / if rise > 6.5 { 0.19 } else { 0.17 })
        .round()
        .max(2.0) as usize;
    let riser = rise / n as f32;
    let going = ((d - 1.2).min(d * 0.8) / n as f32).clamp(0.24, 0.42);
    let run = going * n as f32;
    b.plain();
    for i in 0..n {
        let (za, zb) = (-going * i as f32, -going * (i + 1) as f32);
        let w = (r - zb) * tan - cheek * 0.5;
        let top = riser * (i + 1) as f32;
        b.vary(0.05);
        b.cube(
            Mat::Limestone,
            Vec3::new(w * 2.0, top + FOOT, za - zb + 0.03),
            Vec3::new(0.0, (top - FOOT) * 0.5, (za + zb) * 0.5 + 0.015),
        );
        b.solid(
            Mat::Limestone,
            Vec3::new(w * 2.0, top + FOOT, za - zb),
            Vec3::new(0.0, (top - FOOT) * 0.5, (za + zb) * 0.5),
            Quat::IDENTITY,
        );
    }
    b.plain();
    // The landing behind the flight.
    let (wa, wb) = ((r + run) * tan, (r + d) * tan);
    slab(
        b,
        Mat::Mortar,
        &[(-wa, -run), (wa, -run), (wb, -d), (-wb, -d)],
        -FOOT,
        rise - 0.08,
    );
    b.solid(
        Mat::Limestone,
        Vec3::new(wa + wb, rise + FOOT, d - run),
        Vec3::new(0.0, (rise - FOOT) * 0.5, -(run + d) * 0.5),
        Quat::IDENTITY,
    );
    flag_rows(b, -run, -d, rise, |z| (r - z) * tan);
    // The cheek walls follow the sector's sides beside the flight.
    for side in [-1.0_f32, 1.0] {
        let len = run / half.cos() + 0.3;
        let turn = Quat::from_rotation_y(-side * half);
        let at = Vec3::new(side * r * tan, 0.0, 0.0);
        b.at(at, turn, |b| {
            // In this frame the wall runs back along −Z from the sector's front corner; its
            // faces are dressed by a frame turned a quarter.
            let inner = Quat::from_rotation_y(-side * FRAC_PI_2);
            b.at(Vec3::new(-side * cheek * 0.5, 0.0, 0.0), inner, |b| {
                ashlar_face(
                    b,
                    -len * side.max(0.0),
                    len * (-side).max(0.0),
                    -FOOT,
                    rise + 0.9,
                    0.0,
                    0.12,
                );
            });
            // Its outer face shows over the terrace beside it.
            let outer = Quat::from_rotation_y(side * FRAC_PI_2);
            b.at(Vec3::new(side * cheek * 0.5, 0.0, 0.0), outer, |b| {
                ashlar_face(
                    b,
                    -len * (-side).max(0.0),
                    len * side.max(0.0),
                    rise,
                    rise + 0.9,
                    0.0,
                    0.12,
                );
            });
            b.plain();
            b.cube(
                Mat::Mortar,
                Vec3::new(cheek - 0.1, rise + 0.9 + FOOT, len),
                Vec3::new(0.0, (rise + 0.9 - FOOT) * 0.5, -len * 0.5),
            );
            b.cube(
                Mat::Limestone,
                Vec3::new(cheek + 0.12, 0.12, len + 0.1),
                Vec3::new(0.0, rise + 0.96, -len * 0.5),
            );
            b.solid(
                Mat::Limestone,
                Vec3::new(cheek, rise + 1.0 + FOOT, len),
                Vec3::new(0.0, (rise + 1.0 - FOOT) * 0.5, -len * 0.5),
                Quat::IDENTITY,
            );
            // A pier with a ball at the foot of the flight.
            b.cube(
                Mat::Limestone,
                Vec3::new(cheek + 0.25, rise + 1.3 + FOOT, cheek + 0.25),
                Vec3::new(0.0, (rise + 1.3 - FOOT) * 0.5, 0.0),
            );
            b.ball(Mat::Limestone, 0.26, Vec3::new(0.0, rise + 1.5, 0.0), 10);
        });
    }
}

/// A quarter of the arena's floor (`p.size` = [outer radius, height of the paving over the
/// piece's foot, inner radius]; flags = half the width of the channels that cross the floor,
/// tenths of a metre): paving in ring courses round the centre, between a channel along +X
/// and one along +Z, with a raised kerb along both channels and round the inner ring.
pub fn floor_quadrant(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (ro, top, ri) = (
        s.x.max(8.0),
        s.y.max(0.2),
        s.z.clamp(1.0, s.x.max(8.0) - 2.0),
    );
    let c = if p.flags == 0 {
        3.0
    } else {
        (p.flags & 0xff) as f32 / 10.0
    };
    let c = c.min(ri * 0.9);
    // The quadrant's edge angles at a radius: where the channels' banks cut the ring there.
    let lo = |r: f32| (c / r).clamp(-1.0, 1.0).asin();
    // The body: slices of 3 degrees, each from the inner edge (the ring or a bank) out.
    let (t0, t1) = (lo(ro), FRAC_PI_2 - lo(ro));
    let steps = ((t1 - t0) / 3.0_f32.to_radians()).ceil().max(1.0) as usize;
    let inner = |t: f32| {
        let by_x = c / t.cos().max(1e-4);
        let by_z = c / t.sin().max(1e-4);
        ri.max(by_x).max(by_z).min(ro)
    };
    b.plain();
    for i in 0..steps {
        let (ta, tb) = (
            t0 + (t1 - t0) * i as f32 / steps as f32,
            t0 + (t1 - t0) * (i + 1) as f32 / steps as f32,
        );
        let (ra, rb) = (inner(ta), inner(tb));
        let pt = |r: f32, t: f32| (r * t.cos(), r * t.sin());
        slab(
            b,
            Mat::Mortar,
            &[pt(ra, ta), pt(ro, ta), pt(ro, tb), pt(rb, tb)],
            -1.0,
            top - 0.08,
        );
        let tm = (ta + tb) * 0.5;
        let rm = (inner(tm) + ro) * 0.5;
        b.solid(
            Mat::Limestone,
            Vec3::new(ro - inner(tm), top + 1.0, ro * (tb - ta)),
            Vec3::new(rm * tm.cos(), (top - 1.0) * 0.5, rm * tm.sin()),
            Quat::from_rotation_y(-tm),
        );
    }
    // Paving in ring courses.
    let mut r = ri + 0.45;
    while r < ro - 0.3 {
        let d = b.rng.range(0.8, 1.05).min(ro - r);
        let rm = r + d * 0.5;
        let (a0, a1) = (lo(rm) + 0.3 / rm, FRAC_PI_2 - lo(rm) - 0.3 / rm);
        let mut a = a0 - b.rng.range(0.0, 0.6) / rm;
        while a < a1 - 0.02 / rm {
            let l = b.rng.range(0.9, 1.5) / rm;
            let (u, v) = (a.max(a0), (a + l).min(a1));
            a += l;
            if (v - u) * rm > 0.06 {
                let t = (u + v) * 0.5;
                b.vary(0.13);
                b.tint *= 0.86;
                let sunk = b.rng.range(0.0, 0.006);
                b.cube_r(
                    Mat::Limestone,
                    Vec3::new(d - 0.014, 0.08, (v - u) * rm - 0.014),
                    Vec3::new(rm * t.cos(), top - 0.04 - sunk, rm * t.sin()),
                    Quat::from_rotation_y(-t),
                );
            }
        }
        r += d;
    }
    b.plain();
    // Kerbs: along the two channels, and round the inner ring.
    let kerb = |b: &mut Builder, from: Vec3, to: Vec3| {
        let len = (to - from).length();
        let n = (len / 1.6).round().max(1.0) as usize;
        let yaw = (to.x - from.x).atan2(to.z - from.z);
        for i in 0..n {
            let at = from.lerp(to, (i as f32 + 0.5) / n as f32);
            b.vary(0.06);
            b.cube_r(
                Mat::Limestone,
                Vec3::new(0.5, 0.16, len / n as f32 - 0.015),
                at,
                Quat::from_rotation_y(yaw),
            );
        }
        b.plain();
    };
    let reach = |r: f32| (r * r - c * c).max(0.0).sqrt();
    let y = top + 0.02;
    kerb(
        b,
        Vec3::new(reach(ri), y, c + 0.25),
        Vec3::new(reach(ro), y, c + 0.25),
    );
    kerb(
        b,
        Vec3::new(c + 0.25, y, reach(ri)),
        Vec3::new(c + 0.25, y, reach(ro)),
    );
    let (k0, k1) = (lo(ri + 0.25), FRAC_PI_2 - lo(ri + 0.25));
    let n = (((k1 - k0) * ri) / 1.2).round().max(2.0) as usize;
    for i in 0..n {
        let (ta, tb) = (
            k0 + (k1 - k0) * i as f32 / n as f32,
            k0 + (k1 - k0) * (i + 1) as f32 / n as f32,
        );
        let at = |t: f32| Vec3::new((ri + 0.25) * t.cos(), y, (ri + 0.25) * t.sin());
        kerb(b, at(ta), at(tb));
    }
}

/// A round stage (`p.size` = [width across, height, -]): a drum of dressed stone, paved in
/// ring courses, with two steps all round. With [`EXCHANGE`] it is the Grand Exchange: no
/// steps (it stands in its moat), a brass rail round the rim, trapdoors, a lifting plinth at
/// the centre and eight bidding lanterns.
pub fn round_stage(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (r, h) = (s.x.max(2.0) * 0.5, s.y.max(0.2));
    let exchange = p.flags & EXCHANGE != 0;
    let sides = ((r * TAU / 1.1).round() as usize).clamp(12, 72);
    let ring = |r: f32| -> Vec<(f32, f32)> {
        (0..sides)
            .map(|i| {
                let a = TAU * i as f32 / sides as f32;
                (r * a.cos(), r * a.sin())
            })
            .collect()
    };
    b.plain();
    slab(b, Mat::Mortar, &ring(r - 0.1), -1.0, h - 0.08);
    // The drum's face: courses of blocks round it.
    let mut y = -1.0;
    while y < h - 0.2 {
        let ch = b.rng.range(0.36, 0.46).min(h - 0.16 - y).max(0.1);
        let a0 = b.rng.f();
        b.ring(
            Mat::Limestone,
            r - 0.07,
            sides,
            ch - 0.012,
            0.16,
            y + ch * 0.5,
            a0,
            0.012,
        );
        y += ch;
    }
    b.plain();
    b.ring(
        Mat::Limestone,
        r - 0.02,
        sides,
        0.16,
        0.4,
        h - 0.08,
        0.0,
        0.01,
    );
    // Paving in ring courses, a round slab at the middle.
    let mut q = 0.9;
    slab(b, Mat::Limestone, &ring(0.9), h - 0.08, h);
    while q < r - 0.25 {
        let d = b.rng.range(0.7, 0.95).min(r - 0.2 - q);
        let rm = q + d * 0.5;
        let l = b.rng.range(0.9, 1.3);
        let n = ((rm * TAU) / l).round().max(6.0) as usize;
        let a0 = b.rng.f();
        for i in 0..n {
            let t = a0 + TAU * i as f32 / n as f32;
            b.vary(0.13);
            b.tint *= 0.86;
            b.cube_r(
                Mat::Limestone,
                Vec3::new(d - 0.024, 0.08, rm * TAU / n as f32 - 0.024),
                Vec3::new(rm * t.cos(), h - 0.04, rm * t.sin()),
                Quat::from_rotation_y(-t),
            );
        }
        q += d;
    }
    b.plain();
    for k in 0..sides.min(16) {
        let a = TAU * (k as f32 + 0.5) / sides.min(16) as f32;
        let w = r * TAU / sides.min(16) as f32;
        b.solid(
            Mat::Limestone,
            Vec3::new(r, h + 1.0, w),
            Vec3::new(r * 0.5 * a.cos(), (h - 1.0) * 0.5, r * 0.5 * a.sin()),
            Quat::from_rotation_y(-a),
        );
    }
    if !exchange {
        // Two steps all round.
        for (k, out) in [(1.0_f32, 0.38_f32), (2.0, 0.76)] {
            let top = h - k * h / 3.0;
            b.vary(0.04);
            b.ring(
                Mat::Limestone,
                r + out - 0.19,
                sides,
                top + 1.0,
                0.38,
                (top - 1.0) * 0.5,
                0.0,
                0.0,
            );
        }
        b.plain();
        return;
    }
    // A brass rail on posts round the rim, open at the four bridges.
    let posts = 32;
    for i in 0..posts {
        let a = TAU * i as f32 / posts as f32;
        let quarter = (a / FRAC_PI_2).round() * FRAC_PI_2;
        if (a - quarter).abs() < 0.16 {
            continue;
        }
        let at = Vec3::new((r - 0.35) * a.cos(), h, (r - 0.35) * a.sin());
        b.post(Mat::Brass, 0.035, 0.03, 0.95, at, 6);
        b.ball(Mat::Brass, 0.06, at + Vec3::Y * 0.97, 6);
        let next = TAU * (i + 1) as f32 / posts as f32;
        let nq = (next / FRAC_PI_2).round() * FRAC_PI_2;
        if (next - nq).abs() >= 0.16 {
            let to = Vec3::new((r - 0.35) * next.cos(), h, (r - 0.35) * next.sin());
            b.rod(Mat::Brass, at + Vec3::Y * 0.9, to + Vec3::Y * 0.9, 0.02, 5);
            b.rod(Mat::Brass, at + Vec3::Y * 0.5, to + Vec3::Y * 0.5, 0.012, 5);
        }
    }
    // Four trapdoors, iron-bound, where the hoists come up from the vaults.
    for k in 0..4 {
        let a = FRAC_PI_2 * (k as f32 + 0.5);
        let at = Vec3::new(r * 0.55 * a.cos(), h + 0.005, r * 0.55 * a.sin());
        let rot = Quat::from_rotation_y(-a);
        b.cube_r(Mat::Iron, Vec3::new(2.3, 0.03, 2.3), at, rot);
        b.tinted(Vec3::splat(0.75));
        b.cube_r(
            Mat::Planks,
            Vec3::new(2.0, 0.035, 2.0),
            at + Vec3::Y * 0.005,
            rot,
        );
        b.plain();
        b.cube_r(Mat::Iron, Vec3::new(2.0, 0.045, 0.06), at, rot);
    }
    // The lifting plinth: a stone drum on steps, a brass column and a table for one lot.
    b.ring(Mat::Limestone, 2.3, 24, 0.2, 0.5, h + 0.1, 0.0, 0.01);
    b.ring(Mat::Limestone, 1.9, 24, 0.4, 0.5, h + 0.2, 0.1, 0.01);
    let drum: Vec<(f32, f32)> = (0..16)
        .map(|i| {
            let a = TAU * i as f32 / 16.0;
            (1.7 * a.cos(), 1.7 * a.sin())
        })
        .collect();
    slab(b, Mat::Limestone, &drum, h, h + 0.62);
    b.post(
        Mat::Brass,
        0.5,
        0.42,
        1.5,
        Vec3::new(0.0, h + 0.62, 0.0),
        16,
    );
    b.post(
        Mat::Iron,
        0.56,
        0.56,
        0.08,
        Vec3::new(0.0, h + 0.62, 0.0),
        16,
    );
    b.post(
        Mat::Brass,
        1.15,
        1.2,
        0.1,
        Vec3::new(0.0, h + 2.12, 0.0),
        20,
    );
    b.post(
        Mat::Marble,
        1.1,
        1.1,
        0.06,
        Vec3::new(0.0, h + 2.22, 0.0),
        20,
    );
    b.solid(
        Mat::Limestone,
        Vec3::new(3.4, 0.62, 3.4),
        Vec3::new(0.0, h + 0.31, 0.0),
        Quat::IDENTITY,
    );
    b.solid(
        Mat::Brass,
        Vec3::new(1.0, 1.7, 1.0),
        Vec3::new(0.0, h + 1.45, 0.0),
        Quat::IDENTITY,
    );
    // Eight bidding lanterns on iron posts between the rail and the plinth.
    for k in 0..8 {
        let a = TAU * (k as f32 + 0.5) / 8.0;
        let at = Vec3::new((r - 1.3) * a.cos(), h, (r - 1.3) * a.sin());
        b.post(Mat::Iron, 0.07, 0.045, 3.2, at, 8);
        b.post(Mat::Iron, 0.16, 0.16, 0.05, at, 8);
        b.cube(Mat::Iron, Vec3::new(0.3, 0.03, 0.3), at + Vec3::Y * 3.2);
        b.cube(
            Mat::LitWindow,
            Vec3::new(0.24, 0.34, 0.24),
            at + Vec3::Y * 3.39,
        );
        b.cube(Mat::Iron, Vec3::new(0.32, 0.04, 0.32), at + Vec3::Y * 3.58);
    }
}

/// A run of the Ward Wall (`p.size` = [length, height of the solid wall, thickness]): dressed
/// stone below, and above it an open gallery whose piers carry a lintel; between the piers
/// stand the ward posts, brass with a lens at the head, and the ward itself, faint as glass.
/// The arena is toward −Z.
pub fn ward_wall(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, h, t) = (s.x.max(2.0), s.y.max(1.0), s.z.max(0.5));
    let half = len * 0.5;
    b.plain();
    b.wall(
        Mat::Mortar,
        Vec3::new(len, h, t - 0.2),
        Vec3::new(0.0, h * 0.5, 0.0),
    );
    ashlar_face(b, -half, half, 0.0, h - 0.14, t * 0.5 - 0.1, 0.12);
    b.at(
        Vec3::ZERO,
        Quat::from_rotation_y(std::f32::consts::PI),
        |b| {
            ashlar_face(b, -half, half, 0.0, h - 0.14, t * 0.5 - 0.1, 0.12);
        },
    );
    b.cube(
        Mat::Limestone,
        Vec3::new(len, 0.14, t + 0.16),
        Vec3::new(0.0, h - 0.07, 0.0),
    );
    // The gallery: a pier at either end and a lintel over.
    let gh = 2.3;
    for x in [-half + 0.25, half - 0.25] {
        b.vary(0.04);
        b.cube(
            Mat::Limestone,
            Vec3::new(0.5, gh, t * 0.7),
            Vec3::new(x, h + gh * 0.5, 0.0),
        );
        b.cube(
            Mat::Limestone,
            Vec3::new(0.62, 0.12, t * 0.7 + 0.12),
            Vec3::new(x, h + gh - 0.06, 0.0),
        );
    }
    b.plain();
    b.cube(
        Mat::Limestone,
        Vec3::new(len, 0.3, t * 0.8),
        Vec3::new(0.0, h + gh + 0.15, 0.0),
    );
    b.cube(
        Mat::Limestone,
        Vec3::new(len, 0.08, t * 0.8 + 0.14),
        Vec3::new(0.0, h + gh + 0.34, 0.0),
    );
    // A low parapet on the gallery's outer side, toward the canal.
    b.cube(
        Mat::Limestone,
        Vec3::new(len - 1.0, 0.8, 0.16),
        Vec3::new(0.0, h + 0.4, t * 0.5 - 0.1),
    );
    // Ward posts on the arena side, and the ward between the piers.
    let n = ((len - 1.0) / 1.6).round().max(1.0) as usize;
    for i in 0..n {
        let x = -half + 0.5 + (len - 1.0) * (i as f32 + 0.5) / n as f32;
        let at = Vec3::new(x, h, -t * 0.5 + 0.18);
        b.post(Mat::Brass, 0.05, 0.035, 1.55, at, 6);
        b.post(Mat::Brass, 0.09, 0.09, 0.05, at, 8);
        b.ball(Mat::LitWindow, 0.1, at + Vec3::Y * 1.66, 8);
    }
    b.cube(
        Mat::Glass,
        Vec3::new(len - 1.0, gh - 0.1, 0.02),
        Vec3::new(0.0, h + gh * 0.5, -t * 0.5 + 0.1),
    );
    b.solid(
        Mat::Limestone,
        Vec3::new(len, gh + 0.4, 0.3),
        Vec3::new(0.0, h + gh * 0.5 + 0.2, 0.0),
        Quat::IDENTITY,
    );
}

/// A stone footbridge on one low arch (`p.size` = [span, rise of the deck at its middle,
/// width]): it lies along x with its origin at the middle of the span, level with the quays
/// it joins, and has a solid parapet with a cope at either side.
pub fn stone_bridge(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (span, rise, w) = (s.x.max(2.0), s.y.max(0.0), s.z.max(1.0));
    let half = span * 0.5;
    let n = ((span / 0.8).round() as usize).clamp(6, 24);
    // The deck's top and the arch's underside along the span.
    let top = |x: f32| rise * (1.0 - (x / half).powi(2));
    let spring = half - 0.35;
    let under = |x: f32| {
        let u = (x / spring).clamp(-1.0, 1.0);
        -1.1 + (rise + 0.75) * (1.0 - u * u).max(0.0).sqrt()
    };
    for i in 0..n {
        let (x0, x1) = (
            -half + span * i as f32 / n as f32,
            -half + span * (i + 1) as f32 / n as f32,
        );
        b.vary(0.13);
        // The arch ring and what it carries, the whole width.
        b.prism(
            Mat::Limestone,
            &[
                Vec2::new(x0, under(x0).min(top(x0) - 0.25)),
                Vec2::new(x1, under(x1).min(top(x1) - 0.25)),
                Vec2::new(x1, top(x1)),
                Vec2::new(x0, top(x0)),
            ],
            w,
            Vec3::ZERO,
            Quat::IDENTITY,
        );
        let (xm, ym) = ((x0 + x1) * 0.5, (top(x0) + top(x1)) * 0.5);
        let slope = ((top(x1) - top(x0)) / (x1 - x0)).atan();
        b.solid(
            Mat::Limestone,
            Vec3::new(x1 - x0 + 0.05, 0.3, w),
            Vec3::new(xm, ym - 0.15, 0.0),
            Quat::from_rotation_z(slope),
        );
        for side in [-1.0_f32, 1.0] {
            let z = side * (w * 0.5 - 0.13);
            b.vary(0.06);
            b.prism(
                Mat::Limestone,
                &[
                    Vec2::new(x0, top(x0)),
                    Vec2::new(x1, top(x1)),
                    Vec2::new(x1, top(x1) + 0.82),
                    Vec2::new(x0, top(x0) + 0.82),
                ],
                0.26,
                Vec3::new(0.0, 0.0, z),
                Quat::IDENTITY,
            );
            b.plain();
            b.cube_r(
                Mat::Limestone,
                Vec3::new((x1 - x0) / slope.cos() + 0.02, 0.09, 0.36),
                Vec3::new(xm, ym + 0.86, z),
                Quat::from_rotation_z(slope),
            );
            b.solid(
                Mat::Limestone,
                Vec3::new(x1 - x0 + 0.05, 0.9, 0.26),
                Vec3::new(xm, ym + 0.45, z),
                Quat::from_rotation_z(slope),
            );
        }
    }
    b.plain();
    // A pier with a cap at each of the four ends of the parapets.
    for x in [-half + 0.2, half - 0.2] {
        for z in [-(w * 0.5 - 0.13), w * 0.5 - 0.13] {
            b.cube(
                Mat::Limestone,
                Vec3::new(0.4, 1.05, 0.4),
                Vec3::new(x, top(x) + 0.52, z),
            );
            b.cube(
                Mat::Limestone,
                Vec3::new(0.5, 0.08, 0.5),
                Vec3::new(x, top(x) + 1.08, z),
            );
        }
    }
}

/// A run of the bowl's outer wall (`p.size` = [length, height, thickness]), outside toward
/// +Z: big dressed courses, an engaged pier at either end, string courses that part it into
/// a tier about every seven metres and two blind arches in every tier.
pub fn bowl_wall(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, h, t) = (s.x.max(4.0), s.y.max(4.0), s.z.max(0.6));
    let half = len * 0.5;
    let face = t * 0.5 - 0.12;
    // The core shows in the arches: dark, as an arcade's shadow is.
    b.tinted(Vec3::splat(0.42));
    b.wall(
        Mat::Mortar,
        Vec3::new(len, h, t - 0.3),
        Vec3::new(0.0, h * 0.5, 0.0),
    );
    b.plain();
    // The tiers and their arches: each (left, right, foot, springing) of an opening.
    let tiers = ((h / 7.4).round() as usize).clamp(2, 12);
    let tier_h = h / tiers as f32;
    let bays = ((len / 5.5).round() as usize).max(1);
    let bay = len / bays as f32;
    let (aw, pier) = ((bay * 0.48).min(3.2), 0.5);
    let mut holes: Vec<(f32, f32, f32, f32)> = Vec::new();
    for k in 0..tiers {
        let foot = tier_h * k as f32 + 0.9;
        let springing = tier_h * (k + 1) as f32 - 0.9 - aw * 0.5;
        if springing - foot < 1.0 {
            continue;
        }
        for i in 0..bays {
            let x = -half + bay * (i as f32 + 0.5);
            holes.push((x - aw * 0.5, x + aw * 0.5, foot, springing));
        }
    }
    // Courses, cut round the openings (an opening counts to the top of its arch here; the
    // corners over the arch are filled below).
    let mut y = 0.0;
    let mut row = 0;
    while y < h - 0.02 {
        let ch = b.rng.range(0.52, 0.7).min(h - y);
        let ym = y + ch * 0.5;
        let mut cuts: Vec<(f32, f32)> = holes
            .iter()
            .filter(|o| ym > o.2 && ym < o.3 + aw * 0.5)
            .map(|o| (o.0, o.1))
            .collect();
        cuts.sort_by(|a, c| a.0.total_cmp(&c.0));
        let mut runs = Vec::new();
        let mut from = -half;
        for (a, c) in cuts {
            runs.push((from, a));
            from = c;
        }
        runs.push((from, half));
        for (x0, x1) in runs {
            let mut x = x0
                - if row % 2 == 1 {
                    b.rng.range(0.4, 0.9)
                } else {
                    b.rng.range(0.0, 0.3)
                };
            while x < x1 - 0.02 {
                let w = b.rng.range(1.2, 2.0);
                let (a, c) = (x.max(x0), (x + w).min(x1));
                x += w;
                if c - a > 0.05 {
                    b.vary(0.12);
                    if b.rng.f() < 0.15 {
                        b.tint *= 0.84;
                    }
                    let proud = b.rng.range(0.0, 0.04);
                    b.cube(
                        Mat::Limestone,
                        Vec3::new(c - a - 0.03, ch - 0.03, 0.16 + proud),
                        Vec3::new((a + c) * 0.5, ym, face + 0.06 + proud * 0.5),
                    );
                }
            }
        }
        y += ch;
        row += 1;
    }
    b.plain();
    for &(x0, x1, foot, springing) in &holes {
        let (xm, r) = ((x0 + x1) * 0.5, (x1 - x0) * 0.5);
        // The recess: a shadowed back, a sill, and the corners over the arch filled in.
        b.tinted(Vec3::splat(0.5));
        b.cube(
            Mat::Mortar,
            Vec3::new(x1 - x0, springing + r - foot, 0.05),
            Vec3::new(xm, (foot + springing + r) * 0.5, face - 0.35),
        );
        b.plain();
        b.cube(
            Mat::Limestone,
            Vec3::new(x1 - x0 + 0.3, 0.16, 0.5),
            Vec3::new(xm, foot - 0.08, face - 0.05),
        );
        let steps = 8;
        for side in [-1.0_f32, 1.0] {
            for j in 0..steps {
                let (a0, a1) = (
                    FRAC_PI_2 * j as f32 / steps as f32,
                    FRAC_PI_2 * (j + 1) as f32 / steps as f32,
                );
                // From the springing (angle 0, at the opening's edge) up to the crown.
                let pt = |a: f32| Vec2::new(xm + side * r * a.cos(), springing + r * a.sin());
                let (p0, p1) = (pt(a0), pt(a1));
                let mut quad = vec![
                    p0,
                    Vec2::new(p0.x, springing + r + 0.02),
                    Vec2::new(p1.x, springing + r + 0.02),
                    p1,
                ];
                if side > 0.0 {
                    quad.reverse();
                }
                b.vary(0.05);
                b.prism(
                    Mat::Limestone,
                    &quad,
                    0.16,
                    Vec3::new(0.0, 0.0, face + 0.06),
                    Quat::IDENTITY,
                );
                // A voussoir of the arch ring over it.
                let am = (a0 + a1) * 0.5;
                let c = Vec2::new(
                    xm + side * (r - 0.02) * am.cos(),
                    springing + (r - 0.02) * am.sin(),
                );
                b.vary(0.08);
                b.cube_r(
                    Mat::Limestone,
                    Vec3::new(0.46, r * FRAC_PI_2 / steps as f32 + 0.02, 0.24),
                    Vec3::new(c.x, c.y, face + 0.1),
                    Quat::from_rotation_z(side * am),
                );
            }
            // The jamb below the springing.
            b.vary(0.04);
            b.cube(
                Mat::Limestone,
                Vec3::new(0.3, springing - foot, 0.24),
                Vec3::new(xm + side * (r + 0.02), (foot + springing) * 0.5, face + 0.1),
            );
        }
        b.plain();
    }
    // String courses between the tiers, a cornice, and the piers.
    for k in 1..=tiers {
        let y = tier_h * k as f32;
        let out = if k == tiers { 0.5 } else { 0.3 };
        b.cube(
            Mat::Limestone,
            Vec3::new(len, 0.28, 0.2 + out),
            Vec3::new(0.0, y - 0.14, face + out * 0.5),
        );
        b.cube(
            Mat::Limestone,
            Vec3::new(len, 0.12, 0.2 + out * 0.6),
            Vec3::new(0.0, y - 0.34, face + out * 0.3),
        );
    }
    for x in [-half, half] {
        b.vary(0.03);
        b.cube(
            Mat::Limestone,
            Vec3::new(pier * 2.0, h, 0.5),
            Vec3::new(x, h * 0.5, face + 0.2),
        );
        b.cube(
            Mat::Limestone,
            Vec3::new(pier * 2.0 + 0.3, 0.9, 0.7),
            Vec3::new(x, 0.45, face + 0.25),
        );
    }
    b.plain();
}

/// A long cloth banner hung flat against a wall from a brass bar (`p.size` = [width, drop,
/// how far it hangs off the wall]): red, a gold border down either side, a gold eight-point
/// star and a swallow tail. The origin is the middle of the bar on the wall's face, the wall
/// behind toward -Z.
pub fn arena_banner(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, drop, off) = (s.x.max(0.3), s.y.max(0.8), s.z.clamp(0.04, 0.6));
    b.plain();
    // The bar on two brackets.
    b.rod(
        Mat::Brass,
        Vec3::new(-w * 0.5 - 0.12, 0.0, off),
        Vec3::new(w * 0.5 + 0.12, 0.0, off),
        0.025,
        8,
    );
    for e in [-1.0f32, 1.0] {
        let x = e * (w * 0.5 + 0.06);
        b.rod(
            Mat::Brass,
            Vec3::new(x, 0.0, 0.0),
            Vec3::new(x, 0.0, off),
            0.018,
            6,
        );
        b.ball(
            Mat::Brass,
            0.045,
            Vec3::new(e * (w * 0.5 + 0.14), 0.0, off),
            8,
        );
    }
    // The cloth in bands, each hanging a little off true so it does not read as a board.
    let tail = (w * 0.6).min(drop * 0.25);
    let body = drop - tail;
    let bands = ((body / 0.9).round() as usize).clamp(2, 8);
    let band = body / bands as f32;
    let edge = (w * 0.1).clamp(0.03, 0.14);
    let mut last = 0.0;
    for i in 0..bands {
        let lean = b.rng.s() * 0.035;
        let shade = 1.0 + b.rng.s() * 0.07;
        let y = -band * (i as f32 + 0.5);
        let z = off + last + lean * 0.5 * band;
        let turn = Quat::from_rotation_x(lean);
        b.tinted(Vec3::splat(shade));
        b.cube_r(
            Mat::AwningRed,
            Vec3::new(w - edge * 2.0, band + 0.01, 0.012),
            Vec3::new(0.0, y, z),
            turn,
        );
        for e in [-1.0f32, 1.0] {
            b.cube_r(
                Mat::Gold,
                Vec3::new(edge, band + 0.01, 0.014),
                Vec3::new(e * (w - edge) * 0.5, y, z),
                turn,
            );
        }
        last += lean * band;
    }
    // The swallow tail: two points.
    b.tinted(Vec3::splat(0.97));
    for e in [-1.0f32, 1.0] {
        let poly = if e < 0.0 {
            [
                Vec2::new(-w * 0.5, 0.0),
                Vec2::new(-w * 0.5, -tail),
                Vec2::new(0.0, 0.0),
            ]
        } else {
            [
                Vec2::new(0.0, 0.0),
                Vec2::new(w * 0.5, -tail),
                Vec2::new(w * 0.5, 0.0),
            ]
        };
        b.prism(
            Mat::AwningRed,
            &poly,
            0.012,
            Vec3::new(0.0, -body, off + last - 0.006),
            Quat::IDENTITY,
        );
    }
    // The star: two squares, one turned an eighth, a third of the way down.
    b.plain();
    let star = (w * 0.3).min(body * 0.2);
    let at = Vec3::new(0.0, -body * 0.36, off + last * 0.36 + 0.012);
    for turn in [0.0f32, 0.5 * FRAC_PI_2] {
        b.cube_r(
            Mat::Gold,
            Vec3::new(star, star, 0.01),
            at,
            Quat::from_rotation_z(turn),
        );
    }
}
