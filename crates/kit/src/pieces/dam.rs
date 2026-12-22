//! Keth Veyra: a city built into the face of a colossal dam.
//!
//! The dam is laid up from straight pieces. A [`dam_step`] is one terrace of its stepped face:
//! a wall of great weathered blocks with paving on top, a gallery of arches in its foot where
//! the Deep Streets come out to the light, or the rock of the gorge beside the dam. A
//! [`dam_buttress`] is one of the tall piers that stand either side of a spillway, and a
//! [`spillway`] is the chute between them with white water running down it. [`dam_water`] is
//! a sheet of water (the reservoir above, the river below), a [`raft_farm`] one of the
//! floating fields of the reservoir, a [`valley_hill`] a green hill of the valley, and a
//! [`dam_ramp`] the way from one terrace up to the next.
//!
//! A step, a buttress and a spillway all have their origin at the middle of the front edge
//! at the foot; +Z looks downstream and the body runs back into the dam.

use std::f32::consts::FRAC_PI_2;

use engine_core::math::{Quat, Vec2, Vec3};

use super::basin::mound;
use super::crown::arcade_of;
use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;

/// [`dam_step`]: a gallery of round arches along the foot of the face.
pub const GALLERY: u32 = 0x1000;
/// [`dam_step`]: no parapet along the edge.
pub const NO_EDGE: u32 = 0x2000;
/// [`dam_step`]: meadow on top instead of paving (a garden terrace, a pasture, a bank).
pub const GREEN: u32 = 0x4000;
/// [`dam_step`]: the living rock of the gorge instead of laid blocks.
pub const ROCK: u32 = 0x8000;
/// [`dam_water`]: running water with flecks of foam, instead of a still reservoir.
pub const RIVER: u32 = 1;
/// [`dam_water`]: the grey-green sea of a northern coast.
pub const SEA: u32 = 2;
/// [`valley_hill`]: under forest, the dark green of trees seen from far off.
pub const WOODED: u32 = 1;

const FOOT: f32 = 0.8;
/// How tall a gallery is.
const GALLERY_H: f32 = 4.6;

/// Great blocks in courses on the face at z 0, from `x0` to `x1` and `y0` up to `y1`.
#[allow(clippy::too_many_arguments)]
fn courses(b: &mut Builder, mat: Mat, x0: f32, x1: f32, y0: f32, y1: f32, rough: f32) {
    let mut y = y0;
    let mut row = 0;
    while y < y1 - 0.05 {
        let h = b.rng.range(1.3, 1.9).min(y1 - y);
        let mut x = x0
            - if row % 2 == 1 {
                b.rng.range(1.0, 2.4)
            } else {
                0.0
            };
        while x < x1 - 0.03 {
            let w = b.rng.range(2.6, 4.8);
            let (a, c) = (x.max(x0), (x + w).min(x1));
            x += w;
            if c - a > 0.06 {
                b.vary(0.1 + rough * 0.08);
                let proud = b.rng.range(0.0, 0.1 + rough);
                b.cube(
                    mat,
                    Vec3::new(c - a - 0.05, h - 0.05, 0.3 + proud),
                    Vec3::new((a + c) * 0.5, y + h * 0.5, proud * 0.5),
                );
            }
        }
        y += h;
        row += 1;
    }
    b.plain();
}

/// One terrace of the dam's stepped face (`p.size` = [length, rise, depth]): a wall of great
/// weathered blocks, dark streaks where water has run down it, paving on top and a parapet
/// along the edge. [`GALLERY`] opens an arcade along its foot, [`GREEN`] turfs its top,
/// [`ROCK`] makes it the rough rock of the gorge and [`NO_EDGE`] leaves the parapet off.
pub fn dam_step(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, rise, d) = (s.x.max(1.0), s.y.max(0.3), s.z.max(1.0));
    let rock = p.flags & ROCK != 0;
    let h = l * 0.5;
    b.plain();
    if rock {
        b.tinted(Vec3::new(0.92, 0.9, 0.84));
    }
    // The body, and what lies on top of it.
    b.cube(
        Mat::DamStone,
        Vec3::new(l, rise + FOOT - 0.12, d),
        Vec3::new(0.0, (rise - FOOT - 0.12) * 0.5, -d * 0.5 - 0.15),
    );
    b.plain();
    let top = if p.flags & GREEN != 0 {
        Mat::Meadow
    } else {
        Mat::Cobbles
    };
    b.cube(
        top,
        Vec3::new(l, 0.12, d),
        Vec3::new(0.0, rise - 0.06, -d * 0.5 - 0.15),
    );
    b.solid(
        Mat::DamStone,
        Vec3::new(l, rise + FOOT, d),
        Vec3::new(0.0, (rise - FOOT) * 0.5, -d * 0.5),
        Quat::IDENTITY,
    );
    // The face.
    let gallery = p.flags & GALLERY != 0 && rise > GALLERY_H + 1.5 && !rock;
    let from = if gallery {
        arcade_of(b, Mat::DamStone, -h, h, 0.0, GALLERY_H, false, false);
        courses(b, Mat::DamStone, -h, h, -FOOT, 0.0, 0.0);
        GALLERY_H
    } else {
        -FOOT
    };
    if rock {
        b.tinted(Vec3::new(0.92, 0.9, 0.84));
    }
    courses(
        b,
        Mat::DamStone,
        -h,
        h,
        from,
        rise,
        if rock { 0.7 } else { 0.0 },
    );
    if !rock {
        // Where water has run down the face for three hundred years.
        let streaks = (l / 9.0).round() as usize;
        for _ in 0..streaks {
            let x = b.rng.range(-h + 0.6, h - 0.6);
            let w = b.rng.range(0.2, 0.55);
            let run = (rise - from) * b.rng.range(0.25, 0.8);
            b.cube(
                Mat::DamWet,
                Vec3::new(w, run, 0.06),
                Vec3::new(x, rise - run * 0.5, 0.33),
            );
        }
    }
    if p.flags & NO_EDGE == 0 {
        b.plain();
        b.cube(
            Mat::DamStone,
            Vec3::new(l, 0.95, 0.5),
            Vec3::new(0.0, rise + 0.47, -0.1),
        );
        b.cube(
            Mat::DamStone,
            Vec3::new(l + 0.04, 0.12, 0.66),
            Vec3::new(0.0, rise + 1.0, -0.1),
        );
        b.solid(
            Mat::DamStone,
            Vec3::new(l, 1.05, 0.5),
            Vec3::new(0.0, rise + 0.52, -0.1),
            Quat::IDENTITY,
        );
    }
}

/// One of the tall piers either side of a spillway (`p.size` = [width, height, how far its
/// foot runs out]): its front leans back as it rises, with a cap on top and string courses
/// across it.
pub fn dam_buttress(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h, run) = (s.x.max(0.6), s.y.max(2.0), s.z.max(2.0));
    let crown = run * 0.1;
    // Seen from the side: x runs back into the dam, y up.
    let side = [
        Vec2::new(0.0, -FOOT),
        Vec2::new(run, -FOOT),
        Vec2::new(run, h),
        Vec2::new(run - crown, h),
    ];
    let turn = Quat::from_rotation_y(FRAC_PI_2);
    b.vary(0.06);
    b.prism(Mat::DamStone, &side, w, Vec3::ZERO, turn);
    b.plain();
    // String courses across the leaning front, and a streak of wet down it.
    let front = |y: f32| -(run - crown) * (y + FOOT) / (h + FOOT);
    for k in 1..4 {
        let y = h * k as f32 / 4.0;
        b.cube(
            Mat::DamStone,
            Vec3::new(w + 0.3, 0.4, 0.5),
            Vec3::new(0.0, y, front(y) + 0.1),
        );
    }
    b.cube(
        Mat::DamStone,
        Vec3::new(w + 0.5, 0.6, crown + 0.6),
        Vec3::new(0.0, h + 0.3, -run + crown * 0.5),
    );
    b.solid(
        Mat::DamStone,
        Vec3::new(w, h + FOOT, run * 0.6),
        Vec3::new(0.0, (h - FOOT) * 0.5, -run * 0.7),
        Quat::IDENTITY,
    );
}

/// A spillway (`p.size` = [width, height, run]): a chute of wet stone from the gate at the
/// top back down to the foot at the front, a sheet of water on it streaked with white, kerbs
/// either side and a boil of foam where it lands.
pub fn spillway(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h, run) = (s.x.max(1.0), s.y.max(1.0), s.z.max(1.0));
    let slope = h.atan2(run);
    let len = h.hypot(run);
    let tilt = Quat::from_rotation_x(slope);
    // The middle of the chute's surface, and the way out of it.
    let mid = Vec3::new(0.0, h * 0.5, -run * 0.5);
    let up = Vec3::new(0.0, slope.cos(), slope.sin());
    b.plain();
    b.cube_r(Mat::DamWet, Vec3::new(w, 1.2, len), mid - up * 0.6, tilt);
    b.cube_r(
        Mat::StreamWater,
        Vec3::new(w * 0.94, 0.16, len),
        mid + up * 0.08,
        tilt,
    );
    // White water: long streaks down the sheet, thicker toward the foot.
    let streaks = (w * 2.6).round().max(6.0) as usize;
    for _ in 0..streaks {
        let x = b.rng.range(-w * 0.45, w * 0.45);
        let part = b.rng.range(0.5, 1.0);
        let wide = b.rng.range(0.4, 1.5);
        // The streak ends at the foot and starts `part` of the way up.
        let along = Vec3::new(0.0, -slope.sin(), slope.cos());
        let at = mid + along * (len * (1.0 - part) * 0.5) + up * 0.2;
        b.cube_r(
            Mat::Foam,
            Vec3::new(wide, 0.1, len * part),
            Vec3::new(x, at.y, at.z),
            tilt,
        );
    }
    for side in [-1.0_f32, 1.0] {
        b.cube_r(
            Mat::DamStone,
            Vec3::new(0.9, 2.2, len),
            mid + Vec3::new(side * (w * 0.5 + 0.45), 0.0, 0.0) + up * 0.3,
            tilt,
        );
    }
    // The gate's sill at the top.
    b.cube(
        Mat::DamStone,
        Vec3::new(w + 1.8, 1.0, 2.0),
        Vec3::new(0.0, h + 0.1, -run - 0.6),
    );
    // The boil at the foot.
    let boils = (w * 3.5).round().max(8.0) as usize;
    for _ in 0..boils {
        let r = b.rng.range(0.5, 1.5);
        b.ball(
            Mat::Foam,
            r,
            Vec3::new(
                b.rng.range(-w * 0.6, w * 0.6),
                r * 0.2,
                b.rng.range(-1.0, w * 0.9),
            ),
            8,
        );
    }
    // The wash running out from the foot.
    for _ in 0..(w * 1.5).round() as usize {
        let long = b.rng.range(4.0, 16.0);
        b.cube(
            Mat::Foam,
            Vec3::new(b.rng.range(0.4, 1.4), 0.06, long),
            Vec3::new(
                b.rng.range(-w * 0.7, w * 0.7),
                0.42,
                w * 0.5 + b.rng.range(0.0, 26.0) + long * 0.5,
            ),
        );
    }
    b.solid(Mat::DamWet, Vec3::new(w, 1.2, len), mid - up * 0.6, tilt);
}

/// A sheet of water (`p.size` = [length, depth, width]), its surface at the origin's height:
/// the still deep water of a reservoir, or with [`RIVER`] running water flecked with foam.
pub fn dam_water(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, deep, w) = (s.x.max(1.0), s.y.max(0.05), s.z.max(1.0));
    b.plain();
    let river = p.flags & RIVER != 0;
    b.cube(
        if river {
            Mat::RiverWater
        } else if p.flags & SEA != 0 {
            Mat::SeaWater
        } else {
            Mat::LakeWater
        },
        Vec3::new(l, deep, w),
        Vec3::new(0.0, -deep * 0.5, 0.0),
    );
    if river {
        let flecks = ((l * w) / 260.0).round().min(160.0) as usize;
        for _ in 0..flecks {
            let long = b.rng.range(2.0, 9.0);
            b.cube(
                Mat::Foam,
                Vec3::new(long, 0.04, b.rng.range(0.3, 1.0)),
                Vec3::new(
                    b.rng.range(-l * 0.5 + long, l * 0.5 - long),
                    0.03,
                    b.rng.range(-w * 0.45, w * 0.45),
                ),
            );
        }
    }
}

/// A floating field of the reservoir (`p.size` = [length, how high it rides, width]): a raft
/// of logs under a bed of soil, rows of crop, a fodder stack and a mooring post at each
/// corner.
pub fn raft_farm(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, ride, w) = (s.x.max(3.0), s.y.max(0.2), s.z.max(3.0));
    b.vary(0.08);
    b.cube(
        Mat::Deck,
        Vec3::new(l, ride + 0.5, w),
        Vec3::new(0.0, (ride - 0.5) * 0.5, 0.0),
    );
    b.plain();
    b.cube(
        Mat::Soil,
        Vec3::new(l - 1.2, 0.2, w - 1.2),
        Vec3::new(0.0, ride + 0.1, 0.0),
    );
    let rows = ((w - 1.8) / 1.3).floor().max(1.0) as usize;
    for k in 0..rows {
        let z = -(w - 1.8) * 0.5 + 0.65 + 1.3 * k as f32;
        b.vary(0.2);
        b.cube(
            Mat::Crop,
            Vec3::new(l - 2.0, b.rng.range(0.3, 0.7), 0.7),
            Vec3::new(0.0, ride + 0.4, z),
        );
    }
    b.plain();
    b.cube(
        Mat::Hay,
        Vec3::new(1.6, 1.3, 1.6),
        Vec3::new(l * 0.5 - 1.6, ride + 0.85, -w * 0.5 + 1.6),
    );
    for (sx, sz) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        b.post(
            Mat::Beam,
            0.14,
            0.1,
            1.5,
            Vec3::new(sx * (l * 0.5 - 0.3), ride, sz * (w * 0.5 - 0.3)),
            6,
        );
    }
    b.solid(
        Mat::Deck,
        Vec3::new(l, ride + 0.5, w),
        Vec3::new(0.0, (ride - 0.5) * 0.5, 0.0),
        Quat::IDENTITY,
    );
}

/// A green hill (`p.size` = [length, height, width]): the dune's long mound, in meadow.
pub fn valley_hill(p: &KitPiece, b: &mut Builder) {
    let ground = if p.flags & WOODED != 0 {
        Mat::Woodland
    } else {
        Mat::Meadow
    };
    mound(p, b, ground);
}

/// A ramp for people and animals from one terrace up to the next (`p.size` = [length, rise,
/// width]): a wedge of the dam's stone that climbs toward +X, with a kerb either side. The
/// origin is the middle of its foot.
pub fn dam_ramp(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, rise, w) = (s.x.max(2.0), s.y.max(0.3), s.z.max(1.0));
    let wedge = [
        Vec2::new(-l * 0.5, -0.2),
        Vec2::new(l * 0.5, -0.2),
        Vec2::new(l * 0.5, rise),
        Vec2::new(-l * 0.5, 0.0),
    ];
    b.vary(0.05);
    b.prism(Mat::DamStone, &wedge, w, Vec3::ZERO, Quat::IDENTITY);
    b.plain();
    let slope = rise.atan2(l);
    let len = rise.hypot(l);
    let tilt = Quat::from_rotation_z(slope);
    let up = Vec3::new(-slope.sin(), slope.cos(), 0.0);
    let mid = Vec3::new(0.0, rise * 0.5, 0.0);
    // Paving on the slope, a kerb either side, and cross ribs for hooves to grip.
    b.cube_r(
        Mat::Cobbles,
        Vec3::new(len, 0.1, w - 0.7),
        mid + up * 0.03,
        tilt,
    );
    for side in [-1.0_f32, 1.0] {
        b.cube_r(
            Mat::DamStone,
            Vec3::new(len, 0.8, 0.35),
            mid + Vec3::new(0.0, 0.0, side * (w * 0.5 - 0.17)) + up * 0.4,
            tilt,
        );
    }
    let ribs = (len / 1.6).floor() as usize;
    for k in 1..ribs {
        let along = Vec3::new(slope.cos(), slope.sin(), 0.0) * (-len * 0.5 + 1.6 * k as f32);
        b.cube_r(
            Mat::DamStone,
            Vec3::new(0.16, 0.08, w - 0.8),
            mid + along + up * 0.1,
            tilt,
        );
    }
    b.solid(Mat::DamStone, Vec3::new(len, 0.5, w), mid - up * 0.25, tilt);
}
