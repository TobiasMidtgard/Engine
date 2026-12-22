//! Orath: a holy hill town of pale limestone under the Hollow Crown, its great ring temple.
//!
//! The Crown and the hill are both built of ring sectors that face OUTWARD, down the hill:
//! a [`crown_tier`] is one sector of one terrace, arcaded for the temple or a plain retaining
//! wall for a street of the town; a [`crown_stair`] is the same sector as a flight of steps.
//! The [`crown_rib`]s stand on the temple's top terrace, the [`crown_hub`] is where its four
//! bridges meet over the spring, and the [`spring_pit`] is the black rock under them.
//!
//! An outward sector's origin is the middle of its outer edge at its foot; +Z looks outward
//! and the body runs back toward the centre. With [`INNER`] it is the other way round, as the
//! Arena's terraces are: the origin on the inner edge, +Z toward the centre.

use std::f32::consts::{FRAC_PI_2, TAU};

use engine_core::math::{EulerRot, Quat, Vec2, Vec3};

use super::arena::{balustrade, flag_rows, half_angle, slab};
use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;

/// [`crown_tier`], [`crown_stair`]: the face looks toward the centre (`size[0]` is then the
/// inner edge's distance from it).
pub const INNER: u32 = 0x1000;
/// [`crown_tier`], [`crown_stair`]: a street of the hill town: a retaining wall of ochre
/// stone, pale paving on top and a low parapet.
pub const HILL: u32 = 0x2000;
/// [`crown_tier`]: black foundation stone, in big plain blocks, with no arcade.
pub const DARK: u32 = 0x4000;
/// [`crown_tier`]: nothing along the edge (no balustrade, no parapet).
pub const NO_EDGE: u32 = 0x8000;
/// [`crown_tier`]: a long banner hangs in every second bay of the arcade.
pub const BANNERS: u32 = 0x1_0000;
/// [`crown_tier`]: one of the Four Waters runs over it: the top lies lower and is water, and
/// a fall drops down the face.
pub const WATER: u32 = 0x2_0000;
/// [`crown_tier`]: dry earth on top instead of paving, and no wall to speak of (the basin).
pub const EARTH: u32 = 0x4_0000;

/// [`crown_tier`]: one great arch across the whole sector instead of an arcade: a gate.
pub const PORTAL: u32 = 0x8_0000;

const FOOT: f32 = 0.6;
/// How deep an arcade's arches are.
const RECESS: f32 = 1.0;

/// The outline of a sector's body from `z0` back to `z1` (both ≤ 0), `half(z)` its half
/// width.
fn outline(z0: f32, z1: f32, half: &impl Fn(f32) -> f32) -> [(f32, f32); 4] {
    let (a, c) = (half(z0), half(z1));
    [(-a, z0), (a, z0), (c, z1), (-c, z1)]
}

/// The colliders of a sector's body: three slices from front to back.
fn solids(b: &mut Builder, mat: Mat, d: f32, y0: f32, y1: f32, half: &impl Fn(f32) -> f32) {
    for k in 0..3 {
        let (za, zb) = (-d * k as f32 / 3.0, -d * (k + 1) as f32 / 3.0);
        let w = half((za + zb) * 0.5);
        b.solid(
            mat,
            Vec3::new(w * 2.0, y1 - y0, za - zb),
            Vec3::new(0.0, (y0 + y1) * 0.5, (za + zb) * 0.5),
            Quat::IDENTITY,
        );
    }
}

/// An arcade from `x0` to `x1` and `y0` up to `y1`, its face at z 0 and its arches
/// [`RECESS`] deep: piers, round arches with their imposts, the wall over them and a cornice.
fn arcade(b: &mut Builder, x0: f32, x1: f32, y0: f32, y1: f32, banners: bool, portal: bool) {
    arcade_of(b, Mat::Limestone, x0, x1, y0, y1, banners, portal);
}

/// [`arcade`] in another stone (the dam's galleries are built the same way).
#[allow(clippy::too_many_arguments)]
pub(super) fn arcade_of(
    b: &mut Builder,
    stone: Mat,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    banners: bool,
    portal: bool,
) {
    let bays = if portal {
        1
    } else {
        (((x1 - x0) / 5.4).round() as usize).max(1)
    };
    let bay = (x1 - x0) / bays as f32;
    let aw = (bay * 0.58).min(if portal { 6.4 } else { 3.6 });
    let r = aw * 0.5;
    let (foot, springing) = (y0 + 0.3, y1 - 0.75 - r);
    let zc = -RECESS * 0.5;
    if springing - foot < 0.8 {
        b.plain();
        b.cube(
            stone,
            Vec3::new(x1 - x0, y1 - y0, RECESS),
            Vec3::new((x0 + x1) * 0.5, (y0 + y1) * 0.5, zc),
        );
        return;
    }
    // The plinth the arcade stands on.
    b.plain();
    b.cube(
        stone,
        Vec3::new(x1 - x0, foot - y0, RECESS + 0.12),
        Vec3::new((x0 + x1) * 0.5, (y0 + foot) * 0.5, zc + 0.06),
    );
    for i in 0..=bays {
        // A pier where two bays meet (half a pier at either end), with a pilaster on it.
        let x = x0 + bay * i as f32;
        let (a, c) = (
            (x - (bay - aw) * 0.5).max(x0),
            (x + (bay - aw) * 0.5).min(x1),
        );
        b.vary(0.05);
        b.cube(
            stone,
            Vec3::new(c - a, y1 - foot, RECESS),
            Vec3::new((a + c) * 0.5, (foot + y1) * 0.5, zc),
        );
        let w = (c - a).min(0.7);
        b.cube(
            stone,
            Vec3::new(w, y1 - foot - 0.3, 0.14),
            Vec3::new((a + c) * 0.5, (foot + y1 - 0.3) * 0.5, 0.07),
        );
        b.cube(
            stone,
            Vec3::new(c - a + 0.16, 0.16, RECESS + 0.16),
            Vec3::new((a + c) * 0.5, springing - 0.08, zc + 0.04),
        );
    }
    for i in 0..bays {
        let xm = x0 + bay * (i as f32 + 0.5);
        // The shadow at the back of the arch.
        b.tinted(Vec3::splat(0.3));
        b.cube(
            Mat::Mortar,
            Vec3::new(aw, springing + r - foot, 0.06),
            Vec3::new(xm, (foot + springing + r) * 0.5, -RECESS + 0.03),
        );
        // A lamp on a chain in the arch: the Crown is lit arch by arch at night.
        b.plain();
        b.cube(
            Mat::Brass,
            Vec3::new(0.025, 0.5, 0.025),
            Vec3::new(xm, springing + r - 0.27, -0.45),
        );
        b.cube(
            Mat::HushLantern,
            Vec3::new(0.16, 0.2, 0.16),
            Vec3::new(xm, springing + r - 0.62, -0.45),
        );
        // The wall over the arch, and its corners down to the springing.
        b.vary(0.04);
        b.cube(
            stone,
            Vec3::new(aw, y1 - springing - r, RECESS),
            Vec3::new(xm, (springing + r + y1) * 0.5, zc),
        );
        let steps = 5;
        for side in [-1.0_f32, 1.0] {
            for j in 0..steps {
                let (a0, a1) = (
                    FRAC_PI_2 * j as f32 / steps as f32,
                    FRAC_PI_2 * (j + 1) as f32 / steps as f32,
                );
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
                b.prism(
                    stone,
                    &quad,
                    RECESS,
                    Vec3::new(0.0, 0.0, zc),
                    Quat::IDENTITY,
                );
            }
        }
        // A keystone.
        b.vary(0.08);
        b.cube(
            stone,
            Vec3::new(0.34, 0.5, 0.12),
            Vec3::new(xm, springing + r + 0.2, 0.06),
        );
        if banners && i % 2 == 0 {
            // A long banner from the cornice: one of the four faiths' colours.
            let mat = [Mat::Banner, Mat::AwningBlue, Mat::AwningGold, Mat::Lead][b.rng.pick(4)];
            let drop = (y1 - y0) * b.rng.range(0.55, 0.8);
            b.plain();
            b.cube(
                mat,
                Vec3::new(0.9, drop, 0.03),
                Vec3::new(xm + bay * 0.5, y1 - 0.5 - drop * 0.5, 0.2),
            );
            b.cube(
                Mat::Brass,
                Vec3::new(1.1, 0.05, 0.05),
                Vec3::new(xm + bay * 0.5, y1 - 0.48, 0.2),
            );
        }
    }
    // The cornice.
    b.plain();
    b.cube(
        stone,
        Vec3::new(x1 - x0 + 0.06, 0.24, RECESS + 0.36),
        Vec3::new((x0 + x1) * 0.5, y1 - 0.12, zc + 0.18),
    );
    b.cube(
        stone,
        Vec3::new(x1 - x0 + 0.04, 0.12, RECESS + 0.2),
        Vec3::new((x0 + x1) * 0.5, y1 - 0.3, zc + 0.1),
    );
}

/// Big plain blocks in courses on the face at z 0, from `x0` to `x1` and `y0` up to `y1`.
fn block_face(b: &mut Builder, mat: Mat, x0: f32, x1: f32, y0: f32, y1: f32, vary: f32) {
    let mut y = y0;
    let mut row = 0;
    while y < y1 - 0.05 {
        let h = b.rng.range(0.7, 1.1).min(y1 - y);
        let mut x = x0
            - if row % 2 == 1 {
                b.rng.range(0.5, 1.2)
            } else {
                0.0
            };
        while x < x1 - 0.03 {
            let w = b.rng.range(1.4, 2.6);
            let (a, c) = (x.max(x0), (x + w).min(x1));
            x += w;
            if c - a > 0.06 {
                b.vary(vary);
                let proud = b.rng.range(0.0, 0.07);
                b.cube(
                    mat,
                    Vec3::new(c - a - 0.03, h - 0.03, 0.2 + proud),
                    Vec3::new((a + c) * 0.5, y + h * 0.5, proud * 0.5),
                );
            }
        }
        y += h;
        row += 1;
    }
    b.plain();
}

/// One sector of one terrace (`p.size` = [the outer edge's distance from the centre, rise,
/// depth]; the flags' low bits its angle, as the Arena's ring pieces). Plain, it is a terrace
/// of the Hollow Crown: an arcade of round arches down its face, a cornice, flagstones on top
/// and a balustrade along the edge ([`BANNERS`] hangs banners in the arcade, [`DARK`] makes
/// it black foundation stone with no arches, [`INNER`] turns it to face the centre). With
/// [`HILL`] it is a street of the town: an ochre retaining wall, paving and a low parapet;
/// with [`WATER`] one of the Four Waters runs across it and falls down its face; with
/// [`EARTH`] it is the dry ground of the basin.
pub fn crown_tier(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (edge, rise, d) = (s.x.max(4.0), s.y.max(0.3), s.z.max(1.0));
    let tan = half_angle(p).tan();
    let inner = p.flags & INNER != 0;
    let half = move |z: f32| {
        if inner {
            (edge - z) * tan
        } else {
            (edge + z).max(0.5) * tan
        }
    };
    let (hill, dark) = (p.flags & HILL != 0, p.flags & DARK != 0);
    let (water, earth) = (p.flags & WATER != 0, p.flags & EARTH != 0);
    let wf = half(0.0);
    b.plain();
    if water {
        // A channel: its bed a metre and more under the street, water in it, and a fall
        // down the face into the channel below.
        let (bed, top) = (rise - 1.5, rise - 1.05);
        slab(b, Mat::Mortar, &outline(0.0, -d, &half), -FOOT, bed);
        slab(b, Mat::StreamWater, &outline(0.0, -d, &half), bed, top);
        solids(b, Mat::Mortar, d, -FOOT, bed, &half);
        b.cube(
            Mat::StreamWater,
            Vec3::new(wf * 1.7, top + 1.0, 0.12),
            Vec3::new(0.0, (top - 1.0) * 0.5, 0.1),
        );
        b.cube(
            Mat::Limestone,
            Vec3::new(wf * 2.0, 0.22, 0.5),
            Vec3::new(0.0, bed + 0.05, 0.05),
        );
        return;
    }
    if earth {
        slab(b, Mat::Earth, &outline(0.0, -d, &half), -FOOT, rise);
        solids(b, Mat::Earth, d, -FOOT, rise, &half);
        return;
    }
    if hill {
        slab(b, Mat::Mortar, &outline(0.0, -d, &half), -FOOT, rise - 0.1);
        b.tinted(Vec3::new(0.88, 0.82, 0.72));
        slab(
            b,
            Mat::Limestone,
            &outline(0.0, -d, &half),
            rise - 0.1,
            rise,
        );
        b.plain();
        solids(b, Mat::Mortar, d, -FOOT, rise, &half);
        b.tinted(Vec3::new(1.0, 0.93, 0.8));
        block_face(b, Mat::Limestone, -wf, wf, -FOOT, rise, 0.12);
        if p.flags & NO_EDGE == 0 {
            // A low parapet with a cope, broken where a stair or a lane comes through.
            b.tinted(Vec3::new(1.0, 0.94, 0.82));
            b.cube(
                Mat::Limestone,
                Vec3::new(wf * 2.0, 0.85, 0.4),
                Vec3::new(0.0, rise + 0.42, -0.2),
            );
            b.plain();
            b.cube(
                Mat::Limestone,
                Vec3::new(wf * 2.0 + 0.04, 0.1, 0.52),
                Vec3::new(0.0, rise + 0.9, -0.2),
            );
            b.solid(
                Mat::Limestone,
                Vec3::new(wf * 2.0, 0.95, 0.4),
                Vec3::new(0.0, rise + 0.47, -0.2),
                Quat::IDENTITY,
            );
        }
        return;
    }
    if dark {
        slab(
            b,
            Mat::Blackstone,
            &outline(0.0, -d, &half),
            -FOOT,
            rise - 0.1,
        );
        solids(b, Mat::Blackstone, d, -FOOT, rise, &half);
        block_face(b, Mat::Blackstone, -wf, wf, -FOOT, rise - 0.1, 0.2);
    } else {
        // The body stands behind the arcade.
        slab(
            b,
            Mat::Mortar,
            &outline(-RECESS, -d, &half),
            -FOOT,
            rise - 0.1,
        );
        solids(b, Mat::Limestone, d, -FOOT, rise, &half);
        arcade(
            b,
            -wf,
            wf,
            0.0,
            rise - 0.1,
            p.flags & BANNERS != 0,
            p.flags & PORTAL != 0,
        );
    }
    // Flagstones, and a balustrade along the edge.
    slab(
        b,
        Mat::Limestone,
        &outline(0.0, -d, &half),
        rise - 0.1,
        rise - 0.04,
    );
    flag_rows(b, -0.2, -d, rise, half);
    if p.flags & NO_EDGE == 0 {
        balustrade(b, -wf, wf, rise, -0.25);
    }
}

/// A sector that is a flight of steps (`p.size` and the angle as [`crown_tier`]): from the
/// foot of its outer edge the steps climb back into the terrace, between cheek walls, to a
/// landing at the terrace's level. [`HILL`] gives it the town's ochre stone.
pub fn crown_stair(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (edge, rise, d) = (s.x.max(4.0), s.y.max(0.3), s.z.max(1.0));
    let tan = half_angle(p).tan();
    let inner = p.flags & INNER != 0;
    let half = move |z: f32| {
        if inner {
            (edge - z) * tan
        } else {
            (edge + z).max(0.5) * tan
        }
    };
    let hill = p.flags & HILL != 0;
    let tint = if hill {
        Vec3::new(1.0, 0.93, 0.8)
    } else {
        Vec3::ONE
    };
    let run = (rise * 1.6).min(d);
    let n = (rise / 0.185).round().max(2.0) as usize;
    let (riser, going) = (rise / n as f32, run / n as f32);
    let cheek = 0.5;
    b.tinted(tint);
    // Under the flight, and the landing behind it.
    slab(b, Mat::Mortar, &outline(0.0, -d, &half), -FOOT, 0.0);
    if d - run > 0.05 {
        slab(b, Mat::Mortar, &outline(-run, -d, &half), 0.0, rise - 0.1);
        slab(
            b,
            Mat::Limestone,
            &outline(-run, -d, &half),
            rise - 0.1,
            rise,
        );
        let w = half(-(run + d) * 0.5);
        b.solid(
            Mat::Limestone,
            Vec3::new(w * 2.0, rise + FOOT, d - run),
            Vec3::new(0.0, (rise - FOOT) * 0.5, -(run + d) * 0.5),
            Quat::IDENTITY,
        );
    }
    for i in 0..n {
        let z = -going * (i as f32 + 0.5);
        let top = riser * (i + 1) as f32;
        let w = (half(z) - cheek).max(0.3);
        b.tinted(tint * (1.0 + b.rng.s() * 0.04));
        b.cube(
            Mat::Limestone,
            Vec3::new(w * 2.0, top + 0.02, going + 0.02),
            Vec3::new(0.0, top * 0.5 - 0.01, z),
        );
    }
    // Colliders: the flight as a ramp in four slices.
    for k in 0..4 {
        let z = -run * (k as f32 + 0.5) / 4.0;
        let top = rise * (k as f32 + 0.5) / 4.0;
        b.solid(
            Mat::Limestone,
            Vec3::new(half(z) * 2.0, top + FOOT, run / 4.0),
            Vec3::new(0.0, (top - FOOT) * 0.5, z),
            Quat::IDENTITY,
        );
    }
    // The cheek walls step up with the flight.
    b.tinted(tint);
    let blocks = 4;
    for k in 0..blocks {
        let (za, zb) = (
            -run * k as f32 / blocks as f32,
            -run * (k + 1) as f32 / blocks as f32,
        );
        let top = rise * (k + 1) as f32 / blocks as f32 + 0.75;
        let zm = (za + zb) * 0.5;
        for side in [-1.0_f32, 1.0] {
            b.cube(
                Mat::Limestone,
                Vec3::new(cheek, top + FOOT, za - zb),
                Vec3::new(side * (half(zm) - cheek * 0.5), (top - FOOT) * 0.5, zm),
            );
            b.cube(
                Mat::Limestone,
                Vec3::new(cheek + 0.12, 0.1, za - zb + 0.06),
                Vec3::new(side * (half(zm) - cheek * 0.5), top + 0.05, zm),
            );
        }
    }
    b.plain();
}

/// One of the forty ribs of the Crown (`p.size` = [thickness, height, how far its tip leans
/// in]): a tall blade of pale stone that stands on the top terrace, swells a little, then
/// curves in over the open centre and tapers to its tip. The centre is toward −Z.
pub fn crown_rib(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (thick, h, reach) = (s.x.max(0.4), s.y.max(3.0), s.z.max(0.5));
    let base = (h * 0.16).clamp(1.2, 4.0);
    // The outer and inner edge of the blade at height t (0 to 1), as z.
    let outer = |t: f32| 0.25 * base * (t * 3.2).min(1.0) * (1.0 - t) - reach * t.powf(2.4);
    let inner = |t: f32| outer(t) - base * (1.0 - 0.72 * t);
    let n = 9;
    b.plain();
    for i in 0..n {
        let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
        // The profile lies in the Z-Y plane: turned a quarter, the prism's x is −z here.
        let quad = [
            Vec2::new(-outer(t0), h * t0),
            Vec2::new(-inner(t0), h * t0),
            Vec2::new(-inner(t1), h * t1),
            Vec2::new(-outer(t1), h * t1),
        ];
        b.vary(0.05);
        b.prism(
            Mat::Limestone,
            &quad,
            thick * (1.0 - 0.35 * (t0 + t1) * 0.5),
            Vec3::ZERO,
            Quat::from_rotation_y(FRAC_PI_2),
        );
        let zm = (outer(t0) + inner(t0) + outer(t1) + inner(t1)) * 0.25;
        b.solid(
            Mat::Limestone,
            Vec3::new(thick, h / n as f32, base * (1.0 - 0.72 * t0)),
            Vec3::new(0.0, h * (t0 + t1) * 0.5, zm),
            Quat::IDENTITY,
        );
    }
    // A plinth, and a bronze band where the blade begins to lean.
    b.plain();
    b.cube(
        Mat::Limestone,
        Vec3::new(thick + 0.5, 0.7, base + 0.6),
        Vec3::new(0.0, 0.35, -base * 0.5),
    );
    b.cube(
        Mat::Copper,
        Vec3::new(thick + 0.08, 0.3, base * 0.86 + 0.1),
        Vec3::new(0.0, h * 0.3, (outer(0.3) + inner(0.3)) * 0.5),
    );
}

/// Where the Crown's four bridges meet (`p.size` = [width across, thickness of the deck,
/// width of the opening in the middle]): a ring of paving with a parapet round its opening
/// and round its rim, open toward the four bridges on the axes.
pub fn crown_hub(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (ro, thick) = (s.x.max(3.0) * 0.5, s.y.max(0.3));
    let ri = (s.z * 0.5).clamp(0.5, ro - 1.0);
    let n = 24;
    let step = TAU / n as f32;
    let t = (step * 0.5).tan();
    b.plain();
    for i in 0..n {
        let a = step * (i as f32 + 0.5);
        b.at(Vec3::ZERO, Quat::from_rotation_y(a), |b| {
            // A wedge of the deck, its inner edge toward the middle.
            b.vary(0.05);
            slab(
                b,
                Mat::Limestone,
                &[(-ri * t, -ri), (ri * t, -ri), (ro * t, -ro), (-ro * t, -ro)],
                -thick,
                0.0,
            );
            b.solid(
                Mat::Limestone,
                Vec3::new((ri + ro) * t, thick, ro - ri),
                Vec3::new(0.0, -thick * 0.5, -(ri + ro) * 0.5),
                Quat::IDENTITY,
            );
            b.plain();
            b.cube(
                Mat::Limestone,
                Vec3::new(ri * t * 2.0 + 0.04, 0.9, 0.3),
                Vec3::new(0.0, 0.45, -ri - 0.15),
            );
            // The rim's parapet, but for the wedges a bridge comes in at.
            if !(i % 6 == 0 || i % 6 == 5) {
                b.cube(
                    Mat::Limestone,
                    Vec3::new(ro * t * 2.0 + 0.04, 0.9, 0.3),
                    Vec3::new(0.0, 0.45, -ro + 0.15),
                );
                b.cube(
                    Mat::Limestone,
                    Vec3::new(ro * t * 2.0 + 0.06, 0.1, 0.4),
                    Vec3::new(0.0, 0.95, -ro + 0.15),
                );
            }
        });
    }
}

/// The rock under the Crown (`p.size` = [width across at the top, depth, width of the pool]):
/// a funnel of black foundation rock in rough steps, moss on its ledges, and at the bottom
/// the First Spring. The origin is the middle of the top.
pub fn spring_pit(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (top, depth) = (s.x.max(6.0) * 0.5, s.y.max(2.0));
    let pool = (s.z * 0.5).clamp(1.0, top - 2.0);
    let rows = 6;
    for j in 0..rows {
        let (t0, t1) = (j as f32 / rows as f32, (j + 1) as f32 / rows as f32);
        // Steeper at the top, shelving toward the pool.
        let r0 = top - (top - pool) * t0.powf(1.6);
        let r1 = top - (top - pool) * t1.powf(1.6);
        let (y0, y1) = (-depth * t0, -depth * t1);
        let n = ((TAU * r0 / 4.2).round() as usize).max(8);
        for i in 0..n {
            let a = TAU * (i as f32 + b.rng.range(0.0, 0.5)) / n as f32;
            let rm = (r0 + r1) * 0.5 + b.rng.range(0.3, 1.6);
            let w = TAU * r0 / n as f32 * b.rng.range(1.0, 1.35);
            let deep = (r0 - r1) + b.rng.range(2.0, 3.2);
            b.vary(0.22);
            b.cube_r(
                Mat::Blackstone,
                Vec3::new(w, (y0 - y1) * b.rng.range(1.0, 1.3), deep),
                Vec3::new(
                    a.sin() * (rm + deep * 0.5 - 0.6),
                    (y0 + y1) * 0.5,
                    a.cos() * (rm + deep * 0.5 - 0.6),
                ),
                Quat::from_euler(
                    EulerRot::YXZ,
                    a + b.rng.s() * 0.2,
                    b.rng.s() * 0.12,
                    b.rng.s() * 0.1,
                ),
            );
            if j > 0 && b.rng.f() < 0.35 {
                b.plain();
                b.cube_r(
                    Mat::Moss,
                    Vec3::new(w * 0.6, 0.12, 1.0),
                    Vec3::new(a.sin() * (r0 + 0.2), y0 + 0.02, a.cos() * (r0 + 0.2)),
                    Quat::from_rotation_y(a),
                );
            }
        }
    }
    // The walls the rock stands in, for whoever falls.
    for i in 0..12 {
        let a = TAU * i as f32 / 12.0;
        b.solid(
            Mat::Blackstone,
            Vec3::new(TAU * top / 12.0 + 0.5, depth, 1.0),
            Vec3::new(a.sin() * (top + 0.5), -depth * 0.5, a.cos() * (top + 0.5)),
            Quat::from_rotation_y(a),
        );
    }
    // The First Spring.
    b.plain();
    b.post(
        Mat::Blackstone,
        pool + 1.5,
        pool + 1.5,
        0.6,
        Vec3::new(0.0, -depth - 0.9, 0.0),
        24,
    );
    b.post(
        Mat::PoolWater,
        pool + 1.2,
        pool + 1.2,
        0.3,
        Vec3::new(0.0, -depth - 0.3, 0.0),
        24,
    );
}
