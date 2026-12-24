//! What people keep on their roofs: a pigeon loft, a cistern on a stand, a terrace on posts
//! over the ridge with washing on it, a roof light, a weather vane, boards nailed over a leak,
//! a stove's pipe, a cartwheel put up for a stork.
//!
//! The piece's origin lies on the roof's covering. Things for a slope ([`LOFT`], [`CISTERN`],
//! [`LIGHT`], [`PATCH`], [`PIPE`]) have their middle there and the slope falls toward +z;
//! things for a ridge ([`TERRACE`], [`VANE`], [`NEST`]) stand over it, the ridge along x and
//! the roof falling away on both sides. The size's y says how steep the roof is: how far it
//! falls in a meter, next to nothing for a flat one.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::{cylinder, torus};

use super::home::{cask_of, grain};
use super::hung::{flower_pot, line_of_washing};
use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;

/// How many different things there are; the seed goes round them.
pub const KINDS: u32 = 8;
/// Their numbers, as the seed counts.
pub const LOFT: u32 = 0;
pub const CISTERN: u32 = 1;
pub const LIGHT: u32 = 2;
pub const PATCH: u32 = 3;
pub const PIPE: u32 = 4;
pub const TERRACE: u32 = 5;
pub const VANE: u32 = 6;
pub const NEST: u32 = 7;

/// Half a terrace's floor, along the ridge and across it, and how far it lies over the ridge.
pub const FLOOR: [f32; 2] = [1.35, 1.0];
pub const FLOOR_UP: f32 = 0.24;
/// How far a leg goes into the covering, so that none ends in the air where a roof sags.
const SUNK: f32 = 0.1;
/// Boards that have stood in the rain for years: what takes the orange out of [`Mat::Planks`].
pub(super) const GREYED: Vec3 = Vec3::new(0.6, 1.08, 2.15);

/// Whether the thing with this seed stands over a ridge, and not on a slope.
pub fn on_ridge(seed: u32) -> bool {
    matches!(seed % KINDS, TERRACE | VANE | NEST)
}

/// Timber that has stood in the rain for years.
pub(super) fn oak(b: &mut Builder) {
    b.outdoors(false, 0.2);
}

/// Boards of the same.
pub(super) fn planks(b: &mut Builder) {
    let t = b.rng.range(0.52, 0.9);
    let warm = b.rng.s() * 0.12;
    b.tinted(GREYED * Vec3::new(1.0 + warm, 1.0, 1.0 - warm) * t);
}

/// What a roof has on it: `seed % 8` says what, the rest how.
pub fn roof_things(p: &KitPiece, b: &mut Builder) {
    let steep = p.size().y.clamp(0.0, 2.4);
    match p.seed % KINDS {
        LOFT => loft(b, steep),
        CISTERN => cistern(b, steep),
        LIGHT => light(b, steep),
        PATCH => patch(b, steep),
        PIPE => pipe(b, steep),
        TERRACE => terrace(b, steep),
        VANE => vane(b),
        _ => nest(b, steep),
    }
    b.plain();
}

/// A level stand on a slope, `half` its floor and `up` its height at the middle: legs down to
/// the covering, a rail between them, boards on top. Returns the height of its boards.
fn stand(b: &mut Builder, steep: f32, half: Vec2) -> f32 {
    let top = half.y * steep + 0.16;
    let ground = |z: f32| -z * steep;
    for x in [-half.x + 0.06, half.x - 0.06] {
        for z in [-half.y + 0.06, half.y - 0.06] {
            oak(b);
            b.beam(
                Mat::Beam,
                Vec3::new(x, ground(z) - SUNK, z),
                Vec3::new(x, top - 0.04, z),
                0.08,
                0.08,
            );
        }
        // (A brace from the foot of the long leg to the head of the short one.)
        if steep > 0.4 {
            oak(b);
            b.beam(
                Mat::Beam,
                Vec3::new(x, ground(half.y - 0.1) + 0.1, half.y - 0.06),
                Vec3::new(x, top - 0.1, -half.y + 0.1),
                0.05,
                0.04,
            );
        }
        oak(b);
        b.beam(
            Mat::Beam,
            Vec3::new(x, top - 0.07, -half.y),
            Vec3::new(x, top - 0.07, half.y),
            0.08,
            0.07,
        );
    }
    let n = (half.y * 2.0 / 0.17).round().max(2.0) as usize;
    let deep = half.y * 2.0 / n as f32;
    for i in 0..n {
        planks(b);
        let z = -half.y + deep * (i as f32 + 0.5);
        b.bevel(
            Mat::Planks,
            Vec3::new(half.x * 2.0 + b.rng.s() * 0.05, 0.032, deep - 0.012),
            Vec3::new(b.rng.s() * 0.015, top - 0.016, z),
            Quat::from_rotation_y(b.rng.s() * 0.008),
        );
    }
    b.plain();
    b.solid(
        Mat::Planks,
        Vec3::new(half.x * 2.0, 0.12, half.y * 2.0),
        Vec3::Y * (top - 0.06),
        Quat::IDENTITY,
    );
    top
}

/// A house for pigeons: whitewashed once, rows of holes with a board to land on under each, a
/// shingled roof of its own.
fn loft(b: &mut Builder, steep: f32) {
    let half = Vec2::new(0.56, 0.42);
    let top = stand(b, steep, half);
    let (w, d) = (0.96, 0.68);
    let rows = 2 + usize::from(b.rng.f() < 0.5);
    let h = 0.12 + 0.27 * rows as f32;
    let lime = [Vec3::new(0.62, 0.6, 0.54), Vec3::new(0.3, 0.42, 0.44)][b.rng.pick(2)];
    // Its walls, of boards standing up.
    for (n, long, out) in [
        (6usize, w, Vec3::Z),
        (6, w, Vec3::NEG_Z),
        (4, d, Vec3::X),
        (4, d, Vec3::NEG_X),
    ] {
        let turn = Quat::from_rotation_y(out.x.atan2(out.z));
        let far = if out.z == 0.0 { w } else { d } * 0.5;
        for i in 0..n {
            let x = ((i as f32 + 0.5) / n as f32 - 0.5) * long;
            // (The limewash has gone from some of it.)
            let bare = b.rng.f() * 0.55;
            let shade = lime.lerp(Vec3::new(0.2, 0.17, 0.14), bare) * b.rng.range(0.85, 1.1);
            b.tinted(shade * GREYED * 1.7);
            b.cube_r(
                Mat::Planks,
                Vec3::new(long / n as f32 - 0.008, h, 0.022),
                turn * Vec3::new(x, 0.0, far - 0.011) + Vec3::Y * (top + h * 0.5),
                turn,
            );
        }
    }
    b.plain();
    // The holes, dark, round at the head, and the boards under them.
    for r in 0..rows {
        let y = top + 0.16 + 0.27 * r as f32;
        let n = 3 + r % 2;
        for i in 0..n {
            let x = ((i as f32 + 0.5) / n as f32 - 0.5) * (w - 0.1);
            let at = Vec3::new(x, y, d * 0.5 + 0.002);
            b.tinted(Vec3::splat(0.12));
            b.cube(Mat::Iron, Vec3::new(0.11, 0.1, 0.012), at);
            b.add(
                Mat::Iron,
                &cylinder(0.055, 0.055, 0.012, 12),
                at + Vec3::Y * 0.05,
                Quat::from_rotation_x(FRAC_PI_2),
            );
        }
        planks(b);
        b.bevel(
            Mat::Planks,
            Vec3::new(w + 0.04, 0.02, 0.15),
            Vec3::new(0.0, y - 0.065, d * 0.5 + 0.075),
            Quat::from_rotation_x(0.05),
        );
    }
    // Two slopes and the gables between them.
    let (rise, over) = (0.27, 0.09);
    let long = ((w * 0.5 + over).powi(2) + (rise * (1.0 + over * 2.0 / w)).powi(2)).sqrt();
    let lean = (rise / (w * 0.5)).atan();
    for e in [-1.0f32, 1.0] {
        b.tinted(Vec3::new(0.62, 0.86, 1.1) * b.rng.range(0.65, 0.95));
        let mid = Vec3::new(e * (w * 0.5 + over) * 0.5, 0.0, 0.0);
        let y = top + h + rise * (1.0 - mid.x.abs() / (w * 0.5));
        b.cube_r(
            Mat::Shingle,
            Vec3::new(long, 0.03, d + 0.2),
            mid + Vec3::Y * (y + 0.018),
            Quat::from_rotation_z(-e * lean),
        );
    }
    b.tinted(lime * GREYED * 1.35);
    let gable = [
        Vec2::new(-w * 0.5, 0.0),
        Vec2::new(w * 0.5, 0.0),
        Vec2::new(0.0, rise),
    ];
    for z in [-d * 0.5 + 0.012, d * 0.5 - 0.012] {
        b.prism(
            Mat::Planks,
            &gable,
            0.022,
            Vec3::new(0.0, top + h, z),
            Quat::IDENTITY,
        );
    }
    b.plain();
    b.solid(
        Mat::Planks,
        Vec3::new(w, h + rise * 0.7, d),
        Vec3::Y * (top + (h + rise * 0.7) * 0.5),
        Quat::IDENTITY,
    );
}

/// A cask that catches the rain, a lid on it, a spout down to the gutter.
fn cistern(b: &mut Builder, steep: f32) {
    let top = stand(b, steep, Vec2::splat(0.5));
    let (r, h) = (0.43, 0.94);
    b.at(Vec3::Y * top, Quat::from_rotation_y(b.rng.f() * TAU), |b| {
        cask_of(b, GREYED * 0.72, r, h, 12);
        // The lid, in two halves, one pushed aside.
        for e in [-1.0f32, 1.0] {
            planks(b);
            let aside = if e > 0.0 { b.rng.range(0.0, 0.16) } else { 0.0 };
            b.bevel(
                Mat::Planks,
                Vec3::new(r * 1.62, 0.028, r * 0.86),
                Vec3::new(aside, h + 0.014, e * r * 0.44),
                Quat::from_rotation_y(aside * 0.8),
            );
        }
        b.plain();
    });
    // Its spout: a cane from the foot of the cask to the edge of the stand and on down.
    let from = Vec3::new(0.12, top + 0.13, r * 0.9);
    let out = Vec3::new(0.12, top + 0.05, 0.72);
    // (Cane that hangs outdoors goes grey.)
    b.tinted(Vec3::new(0.5, 0.52, 0.62));
    b.rod(Mat::Bamboo, from, out, 0.03, 7);
    let foot = Vec3::new(0.12, -1.25 * steep + 0.06, 1.25);
    if steep > 0.2 {
        b.rod(Mat::Bamboo, out + Vec3::Y * 0.01, foot, 0.026, 7);
    }
    b.plain();
    b.solid(
        Mat::Planks,
        Vec3::new(r * 1.7, h, r * 1.7),
        Vec3::Y * (top + h * 0.5),
        Quat::IDENTITY,
    );
}

/// Turns what lies flat (y up, z down the slope) into a slope that falls `steep` in a meter.
fn lain(steep: f32) -> Quat {
    Quat::from_rotation_x(steep.atan())
}

/// A window in the roof: a kerb of boards, small panes, propped open now and then.
fn light(b: &mut Builder, steep: f32) {
    let half = Vec2::new(0.42, 0.56);
    let up = 0.17;
    let open = if b.rng.f() < 0.4 { 0.42 } else { 0.0 };
    b.at(Vec3::ZERO, lain(steep), |b| {
        for e in [-1.0f32, 1.0] {
            oak(b);
            b.bevel(
                Mat::Beam,
                Vec3::new(0.06, up + 0.1, half.y * 2.0 + 0.06),
                Vec3::new(e * half.x, up * 0.5 - 0.05, 0.0),
                Quat::IDENTITY,
            );
            oak(b);
            b.bevel(
                Mat::Beam,
                Vec3::new(half.x * 2.0 + 0.06, up + 0.1, 0.06),
                Vec3::new(0.0, up * 0.5 - 0.05, e * half.y),
                Quat::IDENTITY,
            );
        }
        // Lead round it, dressed down over the slates.
        b.tinted(Vec3::splat(0.8));
        b.cube(
            Mat::Lead,
            Vec3::new(half.x * 2.0 + 0.34, 0.014, half.y * 2.0 + 0.36),
            Vec3::Y * 0.03,
        );
        // What one sees down there.
        b.tinted(Vec3::splat(0.1));
        b.cube(
            Mat::Iron,
            Vec3::new(half.x * 2.0 - 0.06, 0.012, half.y * 2.0 - 0.06),
            Vec3::Y * 0.045,
        );
        b.plain();
        // The sash hangs from its upper edge.
        let hinge = Vec3::new(0.0, up + 0.02, -half.y);
        b.at(hinge, Quat::from_rotation_x(-open), |b| {
            let long = half.y * 2.0 + 0.05;
            b.cube(
                Mat::Glass,
                Vec3::new(half.x * 2.0 - 0.04, 0.008, long - 0.04),
                Vec3::new(0.0, 0.0, long * 0.5),
            );
            for x in [-half.x, 0.0, half.x] {
                oak(b);
                let wide = if x == 0.0 { 0.026 } else { 0.055 };
                b.bevel(
                    Mat::Beam,
                    Vec3::new(wide, 0.045, long),
                    Vec3::new(x, 0.004, long * 0.5),
                    Quat::IDENTITY,
                );
            }
            for i in 0..4 {
                oak(b);
                let wide = if i % 3 == 0 { 0.055 } else { 0.026 };
                b.bevel(
                    Mat::Beam,
                    Vec3::new(half.x * 2.0, 0.04, wide),
                    Vec3::new(0.0, 0.004, long * i as f32 / 3.0),
                    Quat::IDENTITY,
                );
            }
        });
        if open > 0.0 {
            // The stick that holds it.
            let long = half.y * 2.0;
            let head = hinge + Vec3::new(0.2, long * 0.9 * open.sin(), long * 0.9 * open.cos());
            grain(b, 0.8, 1.2);
            b.rod(
                Mat::Beam,
                Vec3::new(0.2, up - 0.02, half.y - 0.03),
                head,
                0.013,
                5,
            );
        }
    });
}

/// Boards nailed over a leak, no two of a length, and a cloth under one end of them.
fn patch(b: &mut Builder, steep: f32) {
    let boards = 4 + b.rng.pick(3);
    let cloth = b.rng.f() < 0.55;
    b.at(Vec3::ZERO, lain(steep), |b| {
        let wide = 0.21;
        let across = boards as f32 * wide;
        if cloth {
            // Tarred canvas, held down by the boards and two battens of its own.
            let dye = [Vec3::new(0.34, 0.3, 0.24), Vec3::new(0.3, 0.17, 0.12)][b.rng.pick(2)];
            b.tinted(dye * b.rng.range(0.9, 1.2));
            let size = Vec3::new(across + 0.5, 0.02, 1.36);
            let turn = Quat::from_rotation_y(b.rng.s() * 0.07);
            b.soft(Mat::Canvas, size, 0.009, Vec3::Y * 0.022, turn);
            for e in [-1.0f32, 1.0] {
                oak(b);
                b.bevel(
                    Mat::Beam,
                    Vec3::new(0.05, 0.03, 1.3),
                    turn * Vec3::new(e * (across * 0.5 + 0.19), 0.046, 0.0),
                    turn,
                );
            }
        }
        for i in 0..boards {
            let x = (i as f32 + 0.5) * wide - across * 0.5;
            let long = b.rng.range(0.95, 1.5);
            planks(b);
            b.bevel(
                Mat::Planks,
                Vec3::new(wide - 0.014, 0.026, long),
                Vec3::new(x, 0.045 + 0.012 * (i % 2) as f32, b.rng.s() * 0.1),
                Quat::from_rotation_y(b.rng.s() * 0.05),
            );
        }
        // Two boards across hold them.
        for z in [-0.34f32, 0.3] {
            planks(b);
            b.bevel(
                Mat::Planks,
                Vec3::new(across + b.rng.range(0.06, 0.2), 0.028, 0.12),
                Vec3::new(b.rng.s() * 0.04, 0.083, z + b.rng.s() * 0.05),
                Quat::from_rotation_y(b.rng.s() * 0.06),
            );
        }
    });
}

/// The pipe of a stove under the roof: sheet iron, a hat on three straps, stays to the slope.
fn pipe(b: &mut Builder, steep: f32) {
    let (r, h) = (0.095, b.rng.range(1.15, 1.6));
    let lean = Quat::from_rotation_z(b.rng.s() * 0.035);
    let up = lean * Vec3::Y;
    b.at(Vec3::ZERO, lain(steep), |b| {
        b.tinted(Vec3::splat(0.8));
        b.cube(Mat::Lead, Vec3::new(0.52, 0.016, 0.56), Vec3::Y * 0.035);
    });
    // Rust below, soot above, a band at each joint.
    let joints = 3;
    for i in 0..joints {
        let (y0, y1) = (
            h * i as f32 / joints as f32 - if i == 0 { SUNK } else { 0.0 },
            h * (i + 1) as f32 / joints as f32,
        );
        let soot = i as f32 / joints as f32;
        b.tinted(Vec3::new(1.5, 0.95, 0.68).lerp(Vec3::splat(0.55), soot) * b.rng.range(0.9, 1.1));
        b.rod(Mat::Iron, up * y0, up * y1, r, 12);
        b.tinted(Vec3::splat(0.7));
        b.rod(Mat::Iron, up * (y1 - 0.03), up * (y1 + 0.01), r + 0.012, 12);
    }
    let hat = up * (h + 0.11);
    b.tinted(Vec3::new(1.2, 0.8, 0.6) * 0.7);
    b.add(
        Mat::Iron,
        &cylinder(r * 2.0, 0.012, 0.13, 12),
        hat + Vec3::Y * 0.065,
        lean,
    );
    for k in 0..3 {
        let a = k as f32 * TAU / 3.0;
        let side = Vec3::new(a.cos(), 0.0, a.sin()) * (r + 0.004);
        b.rod(
            Mat::Iron,
            up * (h - 0.08) + side,
            hat + side * 1.2,
            0.007,
            4,
        );
    }
    // Two wires.
    for x in [-0.75f32, 0.75] {
        let z = b.rng.range(-0.5, 0.3);
        let foot = Vec3::new(x, -z * steep + 0.02, z);
        b.rod(Mat::Iron, up * h * 0.72, foot, 0.005, 3);
    }
    b.plain();
    b.solid(
        Mat::Iron,
        Vec3::new(r * 2.0, h, r * 2.0),
        up * h * 0.5,
        lean,
    );
}

/// A floor on posts over the ridge, a railing round it: washing, pots, something to sit on.
fn terrace(b: &mut Builder, steep: f32) {
    let [hx, hz] = FLOOR;
    let top = FLOOR_UP;
    let posts = [-hx + 0.06, 0.0, hx - 0.06];
    for z in [-hz + 0.06, hz - 0.06] {
        for &x in &posts {
            // In one piece from the covering to the handrail.
            oak(b);
            b.beam(
                Mat::Beam,
                Vec3::new(x, -z.abs() * steep - SUNK, z),
                Vec3::new(x, top + 0.94, z),
                0.085,
                0.085,
            );
        }
        // Under the floor, and a brace each way.
        oak(b);
        b.beam(
            Mat::Beam,
            Vec3::new(-hx - 0.08, top - 0.09, z),
            Vec3::new(hx + 0.08, top - 0.09, z),
            0.12,
            0.08,
        );
        for e in [-1.0f32, 1.0] {
            oak(b);
            b.beam(
                Mat::Beam,
                Vec3::new(e * (hx - 0.1), -z.abs() * steep * 0.86, z),
                Vec3::new(e * 0.42, top - 0.14, z),
                0.06,
                0.05,
            );
        }
        for (y, w) in [(0.94, 0.085), (0.5, 0.055)] {
            oak(b);
            b.beam(
                Mat::Beam,
                Vec3::new(-hx - 0.03, top + y + b.rng.s() * 0.012, z),
                Vec3::new(hx + 0.03, top + y + b.rng.s() * 0.012, z),
                0.05,
                w,
            );
        }
    }
    // The railing's ends; one is open, where the ladder comes up.
    let way_up = if b.rng.f() < 0.5 { -1.0f32 } else { 1.0 };
    for (y, w) in [(0.94, 0.085), (0.5, 0.055)] {
        oak(b);
        let x = -way_up * (hx - 0.06);
        b.beam(
            Mat::Beam,
            Vec3::new(x, top + y, -hz),
            Vec3::new(x, top + y, hz),
            0.05,
            w,
        );
    }
    // Boards across the ridge.
    let n = 14;
    let wide = hx * 2.0 / n as f32;
    for i in 0..n {
        planks(b);
        b.bevel(
            Mat::Planks,
            Vec3::new(wide - 0.012, 0.034, hz * 2.0 + b.rng.range(0.02, 0.14)),
            Vec3::new(-hx + wide * (i as f32 + 0.5), top - 0.017, b.rng.s() * 0.02),
            Quat::from_rotation_y(b.rng.s() * 0.006),
        );
    }
    b.plain();
    // Washing on a line between two poles, over one side.
    let side = if b.rng.f() < 0.5 { -1.0f32 } else { 1.0 };
    let z = side * (hz - 0.3);
    for x in [-hx + 0.14, hx - 0.14] {
        oak(b);
        let foot = Vec3::new(x, top, z);
        b.rod(Mat::Beam, foot, foot + Vec3::Y * 1.96, 0.028, 7);
    }
    b.plain();
    b.at(Vec3::Z * z, Quat::IDENTITY, |b| {
        line_of_washing(b, Vec3::new(0.0, top + 1.9, 0.0), hx - 0.16);
    });
    // Pots along the other side, a stool.
    for i in 0..3 {
        let x = -way_up * (hx - 0.35 - 0.42 * i as f32) + b.rng.s() * 0.05;
        let big = b.rng.range(1.5, 2.1);
        flower_pot(b, Vec3::new(x, top, -side * (hz - 0.28)), big);
    }
    let at = Vec3::new(way_up * 0.5, top, -side * 0.3);
    b.at(at, Quat::from_rotation_y(b.rng.f() * PI), |b| {
        grain(b, 0.8, 1.1);
        b.add(
            Mat::Planks,
            &cylinder(0.17, 0.17, 0.035, 12),
            Vec3::Y * 0.42,
            Quat::IDENTITY,
        );
        for k in 0..3 {
            let a = k as f32 * TAU / 3.0;
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            grain(b, 0.75, 1.1);
            b.rod(Mat::Beam, out * 0.17, out * 0.1 + Vec3::Y * 0.41, 0.016, 5);
        }
    });
    b.plain();
    // One can land on it.
    b.solid(
        Mat::Planks,
        Vec3::new(hx * 2.0, 0.14, hz * 2.0),
        Vec3::Y * (top - 0.07),
        Quat::IDENTITY,
    );
    for e in [-1.0f32, 1.0] {
        b.solid(
            Mat::Beam,
            Vec3::new(hx * 2.0, 0.98, 0.08),
            Vec3::new(0.0, top + 0.49, e * (hz - 0.06)),
            Quat::IDENTITY,
        );
    }
    b.solid(
        Mat::Beam,
        Vec3::new(0.08, 0.98, hz * 2.0),
        Vec3::new(-way_up * (hx - 0.06), top + 0.49, 0.0),
        Quat::IDENTITY,
    );
}

/// A weather vane of beaten copper: a ship, a fish or a plain arrow, over the four winds.
fn vane(b: &mut Builder) {
    let h = 1.75;
    b.tinted(Vec3::splat(0.8));
    b.cube_r(
        Mat::Lead,
        Vec3::new(0.34, 0.05, 0.34),
        Vec3::Y * 0.02,
        Quat::IDENTITY,
    );
    b.tinted(Vec3::splat(0.6));
    b.post(Mat::Iron, 0.022, 0.012, h + SUNK, Vec3::NEG_Y * SUNK, 7);
    b.plain();
    b.ball(Mat::Copper, 0.075, Vec3::Y * 0.42, 10);
    for k in 0..4 {
        let a = k as f32 * FRAC_PI_2;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        b.tinted(Vec3::splat(0.6));
        b.rod(
            Mat::Iron,
            Vec3::Y * 0.82,
            out * 0.3 + Vec3::Y * 0.82,
            0.008,
            4,
        );
        b.plain();
        b.ball(Mat::Copper, 0.024, out * 0.31 + Vec3::Y * 0.82, 6);
    }
    let kind = b.rng.pick(3);
    let turn = Quat::from_rotation_y(b.rng.f() * TAU);
    b.at(Vec3::Y * 1.3, turn, |b| {
        let mut sheet = |points: &[[f32; 2]]| {
            let points: Vec<Vec2> = points.iter().map(|&p| Vec2::from(p)).collect();
            b.prism(Mat::Copper, &points, 0.012, Vec3::ZERO, Quat::IDENTITY);
        };
        match kind {
            // A ship before the wind.
            0 => {
                sheet(&[[-0.3, 0.02], [0.24, 0.02], [0.42, 0.15], [-0.36, 0.13]]);
                sheet(&[[-0.2, 0.16], [0.03, 0.16], [0.0, 0.46], [-0.17, 0.46]]);
                sheet(&[[0.07, 0.16], [0.3, 0.16], [0.09, 0.42]]);
            }
            // A fish.
            1 => {
                sheet(&[
                    [-0.2, 0.17],
                    [0.02, 0.07],
                    [0.24, 0.09],
                    [0.36, 0.17],
                    [0.24, 0.26],
                    [0.02, 0.28],
                ]);
                sheet(&[[-0.38, 0.04], [-0.18, 0.17], [-0.38, 0.31]]);
                sheet(&[[-0.02, 0.27], [0.16, 0.27], [0.02, 0.36]]);
            }
            _ => {
                sheet(&[[-0.34, 0.15], [0.24, 0.15], [0.24, 0.18], [-0.34, 0.18]]);
                sheet(&[[0.22, 0.07], [0.42, 0.165], [0.22, 0.26]]);
                sheet(&[[-0.42, 0.06], [-0.24, 0.13], [-0.24, 0.2], [-0.42, 0.27]]);
            }
        }
    });
}

/// A cartwheel on a post for a stork to build on, and what the last one built.
fn nest(b: &mut Builder, steep: f32) {
    let h = 0.62 + 0.3 * b.rng.f();
    oak(b);
    b.post(Mat::Beam, 0.075, 0.06, h + SUNK, Vec3::NEG_Y * SUNK, 8);
    for z in [-0.42f32, 0.42] {
        oak(b);
        b.beam(
            Mat::Beam,
            Vec3::new(0.0, -z.abs() * steep, z),
            Vec3::new(0.0, h * 0.72, 0.0),
            0.06,
            0.05,
        );
    }
    let r = 0.6;
    b.at(Vec3::Y * h, Quat::from_rotation_y(b.rng.f()), |b| {
        oak(b);
        b.add(Mat::Beam, &torus(r, 0.035, 20), Vec3::ZERO, Quat::IDENTITY);
        for k in 0..4 {
            let a = k as f32 * PI / 4.0;
            let out = Vec3::new(a.cos(), 0.0, a.sin()) * r;
            oak(b);
            b.rod(Mat::Beam, -out, out, 0.022, 5);
        }
        // Its bed of twigs and reeds, trodden into a bowl.
        b.tinted(Vec3::new(1.9, 3.0, 4.6));
        b.add(
            Mat::Beam,
            &cylinder(r * 0.62, r * 0.8, 0.2, 14),
            Vec3::Y * 0.13,
            Quat::IDENTITY,
        );
        b.tinted(Vec3::new(0.42, 0.37, 0.3));
        b.add(
            Mat::Hay,
            &cylinder(r * 0.56, r * 0.6, 0.03, 12),
            Vec3::Y * 0.235,
            Quat::IDENTITY,
        );
        // Sticks, laid round and round, looser toward the top, with a rim higher than the bed.
        const STICKS: usize = 118;
        for i in 0..STICKS {
            let t = i as f32 / STICKS as f32;
            let a = i as f32 * 2.4 + b.rng.s() * 0.3;
            let ring = r * (0.78 + 0.12 * (t * PI).sin()) + b.rng.s() * 0.05;
            let mid = Vec3::new(a.cos() * ring, 0.03 + 0.32 * t, a.sin() * ring);
            let way = Vec3::new(-a.sin(), b.rng.s() * 0.24, a.cos());
            let turned = Quat::from_rotation_y(b.rng.s() * 0.45) * way;
            let long = b.rng.range(0.14, 0.27);
            let shade = b.rng.range(0.5, 1.2);
            b.tinted(Vec3::new(3.4, 5.6, 9.0) * shade);
            b.rod(
                Mat::Beam,
                mid - turned * long,
                mid + turned * long,
                b.rng.range(0.008, 0.017),
                3,
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Style;

    /// Everything stands on its roof on every pitch: legs down to the covering and no further
    /// than their feet go into it. And it costs little: a city has hundreds.
    #[test]
    fn it_stands_on_the_roof() {
        for steep in [0.01f32, 0.4, 1.0, 1.5] {
            for seed in 0..KINDS * 2 {
                let built = KitPiece::new("roof_things", Style::Timber)
                    .sized([1.6, steep, 1.6])
                    .seed(seed)
                    .build();
                let (mut low, mut high) = (f32::MAX, f32::MIN);
                for v in built.meshes.iter().flat_map(|(_, _, m)| &m.vertices) {
                    let [_, y, z] = v.position;
                    let roof = if on_ridge(seed) { -z.abs() } else { -z } * steep;
                    low = low.min(y - roof);
                    high = high.max(y);
                }
                let n = built.triangles();
                println!("{seed} on {steep}: {n} triangles, {low:.2} to {high:.2}");
                assert!(
                    (-0.3..0.06).contains(&low),
                    "{seed} on {steep}: {low} over the roof"
                );
                assert!(high < 3.2, "{seed} is {high} high");
                assert!(n < 5200, "{seed}: {n} triangles");
            }
        }
    }
}
