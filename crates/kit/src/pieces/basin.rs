//! The Sifting Basin: a desert city in a hollow. Its slopes are rings of mud-walled terraces
//! stepping down to the floor, its windward side dry sand terraces between canvas sails, and
//! its water is kept in tiled pools.
//!
//! [`mud_terrace`] is a sector of a ring like the arena's ([`super::arena::terrace`]): its
//! origin is the middle of its inner edge at its foot, the hollow's centre lies toward +Z and
//! the piece runs back to −Z; `size` = [the inner edge's distance from the centre, rise,
//! depth] and the low bits of `flags` are its angle in tenths of a degree. The other pieces
//! have their origin at the middle of their foot.

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::Mesh;

use super::arena::{half_angle, sector_solids, slab};
use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;

/// [`mud_terrace`]: no parapet along the inner edge.
pub const NO_PARAPET: u32 = 0x1000;
/// [`mud_terrace`]: a dry sifting terrace: loose sand on top behind a low mud wall.
pub const SAND: u32 = 0x2000;
/// [`mud_terrace`]: open desert: a plain bank with sand on top and nothing else.
pub const PLAIN: u32 = 0x4000;
/// [`sail_baffle`]: one mast and a three-cornered sail.
pub const LATEEN: u32 = 1;
/// [`shade_cloth`]: blue and cream stripes.
pub const STRIPED: u32 = 1;

const FOOT: f32 = 0.6;

/// A sector of a ring terrace in mud plaster (`p.size` = [inner edge from the centre, rise,
/// depth]): a battered face with buttresses, beam ends and a stone footing, packed earth on
/// top and a low parapet along the inner edge. [`NO_PARAPET`] leaves the parapet off, [`SAND`]
/// makes a dry sifting terrace and [`PLAIN`] a bank of open desert.
pub fn mud_terrace(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (r, rise, d) = (s.x.max(4.0), s.y.max(0.3), s.z.max(1.0));
    let tan = half_angle(p).tan();
    let (wi, wo) = (r * tan, (r + d) * tan);
    let outline = [(-wi, 0.0), (wi, 0.0), (wo, -d), (-wo, -d)];
    let (plain, sand) = (p.flags & PLAIN != 0, p.flags & SAND != 0);
    b.plain();
    let body = if plain || sand { Mat::Sand } else { Mat::Adobe };
    slab(b, body, &outline, -FOOT, rise - 0.06);
    slab(
        b,
        if plain || sand { Mat::Sand } else { Mat::Earth },
        &outline,
        rise - 0.06,
        rise,
    );
    sector_solids(b, r, d, tan, -FOOT, rise);
    if plain {
        return;
    }
    if sand {
        // A low wall of packed mud holds the sand, with a stake in it every few paces, and
        // the sand lies in low drifts behind it.
        let mut x = -wi;
        while x < wi - 0.05 {
            let w = b.rng.range(1.6, 3.4).min(wi - x);
            let h = b.rng.range(0.3, 0.48);
            b.vary(0.07);
            b.cube(
                Mat::Earth,
                Vec3::new(
                    w - 0.02,
                    rise + h + FOOT * 0.5,
                    0.4 + b.rng.range(0.0, 0.08),
                ),
                Vec3::new(x + w * 0.5, (rise + h - FOOT * 0.5) * 0.5, 0.12),
            );
            if b.rng.f() < 0.45 {
                b.post(
                    Mat::Beam,
                    0.06,
                    0.045,
                    rise + h + b.rng.range(0.3, 0.6),
                    Vec3::new(x + 0.1, 0.0, 0.36),
                    6,
                );
            }
            x += w;
        }
        b.plain();
        // Sand lies banked against the foot of the wall.
        let out = (rise * 0.55).clamp(0.5, 1.4);
        b.prism(
            Mat::Sand,
            &[
                Vec2::new(-out, -FOOT),
                Vec2::new(0.0, -FOOT),
                Vec2::new(0.0, rise * b.rng.range(0.38, 0.52)),
            ],
            (r - out) * tan * 2.0,
            Vec3::new(0.0, 0.0, 0.5),
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
        );
        let n = ((wi * 2.0 * d) / 60.0).round().clamp(1.0, 14.0) as usize;
        for _ in 0..n {
            let z = -b.rng.range(1.2, (d - 1.0).max(1.4));
            let half = (r - z) * tan - 1.0;
            let x = b.rng.s() * half.max(0.2);
            let (l, w) = (b.rng.range(2.5, 6.0), b.rng.range(1.2, 2.6));
            b.vary(0.05);
            b.ball(Mat::Sand, 1.0, Vec3::new(x, rise - 0.86, z), 10);
            b.cube_r(
                Mat::Sand,
                Vec3::new(l, 0.1, w),
                Vec3::new(x, rise + 0.02, z),
                Quat::from_rotation_y(b.rng.s() * 0.5) * Quat::from_rotation_z(b.rng.s() * 0.03),
            );
        }
        b.plain();
        return;
    }
    // The face: a stone footing, plaster above it, buttresses and a row of beam ends.
    let foot = (rise * 0.16).clamp(0.3, 0.9);
    let mut x = -wi;
    while x < wi - 0.05 {
        let w = b.rng.range(0.7, 1.5).min(wi - x);
        b.vary(0.14);
        b.cube(
            Mat::Stone,
            Vec3::new(w - 0.03, foot + FOOT, 0.2 + b.rng.range(0.0, 0.05)),
            Vec3::new(x + w * 0.5, (foot - FOOT) * 0.5, 0.08),
        );
        x += w;
    }
    b.plain();
    let n = ((wi * 2.0) / 5.5).round().max(1.0) as usize;
    for i in 0..=n {
        let x = -wi + wi * 2.0 * i as f32 / n as f32;
        let x = x.clamp(-wi + 0.35, wi - 0.35);
        b.vary(0.05);
        // A buttress leans back into the wall as it rises.
        let lean = (0.55f32).atan2(rise.max(1.0));
        b.cube_r(
            Mat::Adobe,
            Vec3::new(0.7, rise + 0.2, 0.7),
            Vec3::new(x, rise * 0.5 - 0.1, 0.12),
            Quat::from_rotation_x(-lean),
        );
    }
    b.plain();
    if rise > 2.6 {
        let beams = ((wi * 2.0) / 1.1).floor().max(1.0) as usize;
        for i in 0..beams {
            let x = -wi + wi * 2.0 * (i as f32 + 0.5) / beams as f32;
            b.rod(
                Mat::Beam,
                Vec3::new(x, rise - 0.62, -0.1),
                Vec3::new(x, rise - 0.62, 0.34 + b.rng.range(0.0, 0.1)),
                0.06,
                6,
            );
        }
    }
    // Weather stains run down from the cope.
    for _ in 0..(wi * 0.5) as usize {
        let x = b.rng.s() * (wi - 0.4);
        let h = b.rng.range(0.6, (rise * 0.6).max(0.8));
        b.tinted(Vec3::splat(b.rng.range(0.8, 0.9)));
        b.cube(
            Mat::Adobe,
            Vec3::new(b.rng.range(0.25, 0.7), h, 0.02),
            Vec3::new(x, rise - 0.2 - h * 0.5, 0.012),
        );
    }
    b.plain();
    if p.flags & NO_PARAPET == 0 {
        // The parapet: a knee-high mud wall with a rounded top, open at the middle.
        let gap = (wi * 0.16).clamp(0.9, 1.6);
        for (x0, x1) in [(-wi, -gap), (gap, wi)] {
            let (len, mid) = (x1 - x0, (x0 + x1) * 0.5);
            if len < 0.5 {
                continue;
            }
            b.cube(
                Mat::Adobe,
                Vec3::new(len, 0.62, 0.36),
                Vec3::new(mid, rise + 0.31, -0.2),
            );
            b.rod(
                Mat::Adobe,
                Vec3::new(x0, rise + 0.62, -0.2),
                Vec3::new(x1, rise + 0.62, -0.2),
                0.2,
                8,
            );
            b.solid(
                Mat::Adobe,
                Vec3::new(len, 0.8, 0.4),
                Vec3::new(mid, rise + 0.4, -0.2),
                Quat::IDENTITY,
            );
        }
    }
}

/// A sector of a ring that is a stair in mud (`p.size` and the angle as [`mud_terrace`]): a
/// flight of packed-earth steps from the ring below up to this ring's level, a landing behind
/// it and a plastered wall at either side of the flight.
pub fn mud_stair(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (r, rise, d) = (s.x.max(4.0), s.y.max(0.3), s.z.max(2.0));
    let half = half_angle(p);
    let tan = half.tan();
    let cheek = 0.5;
    let n = (rise / 0.18).round().max(2.0) as usize;
    let riser = rise / n as f32;
    let going = ((d - 1.2).min(d * 0.8) / n as f32).clamp(0.26, 0.44);
    let run = going * n as f32;
    b.plain();
    for i in 0..n {
        let (za, zb) = (-going * i as f32, -going * (i + 1) as f32);
        let w = (r - zb) * tan - cheek * 0.5;
        let top = riser * (i + 1) as f32;
        b.vary(0.05);
        b.cube(
            Mat::Earth,
            Vec3::new(w * 2.0, top + FOOT, za - zb + 0.03),
            Vec3::new(0.0, (top - FOOT) * 0.5, (za + zb) * 0.5 + 0.015),
        );
        b.solid(
            Mat::Earth,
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
        Mat::Earth,
        &[(-wa, -run), (wa, -run), (wb, -d), (-wb, -d)],
        -FOOT,
        rise,
    );
    b.solid(
        Mat::Earth,
        Vec3::new(wa + wb, rise + FOOT, d - run),
        Vec3::new(0.0, (rise - FOOT) * 0.5, -(run + d) * 0.5),
        Quat::IDENTITY,
    );
    // The walls beside the flight follow the sector's sides, in panels a few paces long, a
    // buttress between every two.
    for side in [-1.0_f32, 1.0] {
        let len = run / half.cos() + 0.3;
        let turn = Quat::from_rotation_y(-side * half);
        b.at(Vec3::new(side * r * tan, 0.0, 0.0), turn, |b| {
            let panels = (len / 3.2).round().max(1.0) as usize;
            let each = len / panels as f32;
            for i in 0..panels {
                let z = -each * (i as f32 + 0.5);
                let top = rise + 0.85 + b.rng.range(0.0, 0.12);
                b.vary(0.06);
                b.cube(
                    Mat::Adobe,
                    Vec3::new(cheek, top + FOOT, each + 0.02),
                    Vec3::new(0.0, (top - FOOT) * 0.5, z),
                );
                if i % 2 == 1 {
                    b.cube(
                        Mat::Adobe,
                        Vec3::new(cheek + 0.3, top + FOOT + 0.25, 0.6),
                        Vec3::new(0.0, (top + 0.25 - FOOT) * 0.5, z + each * 0.5),
                    );
                }
            }
            b.plain();
        });
    }
}

/// A canvas sail that turns the wind and drops its sand (`p.size` = [width, height, how far
/// its stays reach]): cream canvas in panels, bellied a little, between two poles with rope
/// stays. [`LATEEN`] makes it one mast with a three-cornered sail.
pub fn sail_baffle(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h, reach) = (s.x.max(1.0), s.y.max(1.5), s.z.clamp(0.4, 6.0));
    b.plain();
    if p.flags & LATEEN != 0 {
        b.post(Mat::Beam, 0.09, 0.05, h, Vec3::ZERO, 8);
        // The yard leans out from the mast head; the sail hangs between yard and mast.
        let (head, peak) = (Vec3::new(0.0, h * 0.96, 0.0), Vec3::new(w, h * 0.5, 0.0));
        b.rod(Mat::Beam, head, peak, 0.035, 6);
        b.tinted(Vec3::splat(0.97));
        b.prism(
            Mat::Sailcloth,
            &[
                Vec2::new(0.04, h * 0.12),
                Vec2::new(w * 0.98, h * 0.5),
                Vec2::new(0.04, h * 0.94),
            ],
            0.014,
            Vec3::new(0.0, 0.0, 0.03),
            Quat::IDENTITY,
        );
        b.plain();
        for e in [-1.0f32, 1.0] {
            b.rod(
                Mat::Rope,
                Vec3::new(0.0, h * 0.8, 0.0),
                Vec3::new(-reach * 0.4, 0.0, e * reach),
                0.012,
                4,
            );
        }
        b.rod(Mat::Rope, peak, Vec3::new(w * 0.9, 0.0, 0.0), 0.012, 4);
        b.solid(
            Mat::Beam,
            Vec3::new(0.2, h, 0.2),
            Vec3::new(0.0, h * 0.5, 0.0),
            Quat::IDENTITY,
        );
        return;
    }
    for e in [-1.0f32, 1.0] {
        let x = e * w * 0.5;
        b.post(Mat::Beam, 0.075, 0.05, h, Vec3::new(x, 0.0, 0.0), 8);
        for side in [-1.0f32, 1.0] {
            b.rod(
                Mat::Rope,
                Vec3::new(x, h * 0.9, 0.0),
                Vec3::new(x + e * reach * 0.25, 0.0, side * reach),
                0.012,
                4,
            );
        }
        b.solid(
            Mat::Beam,
            Vec3::new(0.16, h, 0.16),
            Vec3::new(x, h * 0.5, 0.0),
            Quat::IDENTITY,
        );
    }
    b.rod(
        Mat::Beam,
        Vec3::new(-w * 0.5, h * 0.97, 0.0),
        Vec3::new(w * 0.5, h * 0.97, 0.0),
        0.03,
        6,
    );
    // The canvas in upright panels, each bellied a little downwind (+Z).
    let (y0, y1) = (h * 0.14, h * 0.95);
    let n = ((w / 1.1).round() as usize).clamp(2, 12);
    let pw = (w - 0.12) / n as f32;
    for i in 0..n {
        let x = -w * 0.5 + 0.06 + pw * (i as f32 + 0.5);
        let t = (i as f32 + 0.5) / n as f32 - 0.5;
        let belly = (0.25 - t * t) * w.min(h) * 0.22;
        b.tinted(Vec3::splat(1.0 + b.rng.s() * 0.05));
        b.cube_r(
            Mat::Sailcloth,
            Vec3::new(pw + 0.01, y1 - y0, 0.014),
            Vec3::new(x, (y0 + y1) * 0.5, belly),
            Quat::from_rotation_y(t * 0.5),
        );
    }
    b.plain();
}

/// A run of a windcatcher wall (`p.size` = [length, height, thickness of its foot]): a mud
/// brick foot with buttresses, tall masts on it and great canvas panels between the masts.
/// The wind comes from +Z.
pub fn wind_wall(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, h, t) = (s.x.max(3.0), s.y.max(4.0), s.z.clamp(0.6, 4.0));
    let foot = (h * 0.22).clamp(1.2, 5.0);
    b.plain();
    b.cube(
        Mat::Adobe,
        Vec3::new(len, foot, t),
        Vec3::new(0.0, foot * 0.5, 0.0),
    );
    b.cube(
        Mat::Adobe,
        Vec3::new(len + 0.04, 0.2, t + 0.2),
        Vec3::new(0.0, foot + 0.1, 0.0),
    );
    b.solid(
        Mat::Adobe,
        Vec3::new(len, foot + 0.2, t),
        Vec3::new(0.0, (foot + 0.2) * 0.5, 0.0),
        Quat::IDENTITY,
    );
    let bays = ((len / 6.0).round() as usize).max(1);
    let bay = len / bays as f32;
    for i in 0..=bays {
        let x = -len * 0.5 + bay * i as f32;
        b.vary(0.05);
        for side in [-1.0f32, 1.0] {
            b.cube_r(
                Mat::Adobe,
                Vec3::new(0.9, foot + 0.3, 0.9),
                Vec3::new(
                    x.clamp(-len * 0.5 + 0.45, len * 0.5 - 0.45),
                    foot * 0.5 - 0.1,
                    side * t * 0.5,
                ),
                Quat::from_rotation_x(side * 0.16),
            );
        }
        b.plain();
        b.post(
            Mat::Beam,
            0.14,
            0.07,
            h - foot,
            Vec3::new(x.clamp(-len * 0.5 + 0.2, len * 0.5 - 0.2), foot, 0.0),
            8,
        );
    }
    for i in 0..bays {
        let x = -len * 0.5 + bay * (i as f32 + 0.5);
        b.rod(
            Mat::Beam,
            Vec3::new(x - bay * 0.5, h * 0.97, 0.0),
            Vec3::new(x + bay * 0.5, h * 0.97, 0.0),
            0.045,
            6,
        );
        // One bay in seven has its sail furled under the yard.
        if b.rng.f() < 0.14 {
            b.rod(
                Mat::Sailcloth,
                Vec3::new(x - bay * 0.42, h * 0.93, 0.0),
                Vec3::new(x + bay * 0.42, h * 0.93, 0.0),
                0.28,
                8,
            );
            continue;
        }
        // Each bay's sail in four panels, bellied downwind (-Z), its foot at its own height,
        // with battens across it.
        let (y0, y1) = (foot + b.rng.range(0.5, 2.6), h * 0.95);
        for k in 0..4 {
            let u = (k as f32 + 0.5) / 4.0 - 0.5;
            let belly = (0.25 - u * u) * bay * 0.5;
            b.tinted(Vec3::splat(1.0 + b.rng.s() * 0.06));
            b.cube_r(
                Mat::Sailcloth,
                Vec3::new((bay - 0.5) / 4.0 - 0.03, y1 - y0, 0.016),
                Vec3::new(x + u * (bay - 0.5), (y0 + y1) * 0.5, -belly),
                Quat::from_rotation_y(u * 0.5),
            );
        }
        b.plain();
        for k in 1..4 {
            let y = y0 + (y1 - y0) * k as f32 / 4.0;
            b.rod(
                Mat::Beam,
                Vec3::new(x - bay * 0.5, y, 0.0),
                Vec3::new(x + bay * 0.5, y, 0.0),
                0.03,
                5,
            );
        }
        b.plain();
    }
}

/// A raised pool (`p.size` = [width, height of its wall, depth]): a mud wall coped in blue
/// tile round turquoise water over a pale tiled bed.
pub fn tiled_pool(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h, d) = (s.x.max(1.2), s.y.clamp(0.25, 2.0), s.z.max(1.2));
    let t = 0.34;
    b.plain();
    for (size, at) in [
        (
            Vec3::new(w, h, t),
            Vec3::new(0.0, h * 0.5, d * 0.5 - t * 0.5),
        ),
        (
            Vec3::new(w, h, t),
            Vec3::new(0.0, h * 0.5, -d * 0.5 + t * 0.5),
        ),
        (
            Vec3::new(t, h, d - t * 2.0),
            Vec3::new(w * 0.5 - t * 0.5, h * 0.5, 0.0),
        ),
        (
            Vec3::new(t, h, d - t * 2.0),
            Vec3::new(-w * 0.5 + t * 0.5, h * 0.5, 0.0),
        ),
    ] {
        b.wall(Mat::Adobe, size, at);
        // The cope: a course of blue tiles, each its own shade.
        let (along_x, len) = if size.x > size.z {
            (true, size.x)
        } else {
            (false, size.z)
        };
        let n = ((len / 0.3).round() as usize).max(1);
        for i in 0..n {
            let u = -len * 0.5 + len * (i as f32 + 0.5) / n as f32;
            b.vary(0.2);
            let tile = if along_x {
                Vec3::new(len / n as f32 - 0.012, 0.05, t + 0.06)
            } else {
                Vec3::new(t + 0.06, 0.05, len / n as f32 - 0.012)
            };
            let pos = if along_x {
                Vec3::new(u, h + 0.025, at.z)
            } else {
                Vec3::new(at.x, h + 0.025, u)
            };
            b.cube(Mat::BlueTile, tile, pos);
        }
        b.plain();
    }
    b.cube(
        Mat::PoolTile,
        Vec3::new(w - t * 2.0, 0.06, d - t * 2.0),
        Vec3::new(0.0, 0.03, 0.0),
    );
    b.cube(
        Mat::PoolWater,
        Vec3::new(w - t * 2.0, 0.02, d - t * 2.0),
        Vec3::new(0.0, h - 0.12, 0.0),
    );
}

/// A shade cloth on four poles (`p.size` = [width, height, depth]): canvas in strips that
/// sag between the poles, roped to pegs. [`STRIPED`] makes every other strip blue.
pub fn shade_cloth(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h, d) = (s.x.max(1.0), s.y.max(1.6), s.z.max(1.0));
    b.plain();
    for ex in [-1.0f32, 1.0] {
        for ez in [-1.0f32, 1.0] {
            let at = Vec3::new(ex * w * 0.5, 0.0, ez * d * 0.5);
            // The back poles stand a little taller, so the cloth sheds sand.
            let top = if ez < 0.0 { h } else { h * 0.88 };
            b.post(Mat::Beam, 0.055, 0.04, top, at, 6);
            b.rod(
                Mat::Rope,
                at + Vec3::Y * top,
                at + Vec3::new(ex * 0.7, 0.0, ez * 0.7),
                0.01,
                4,
            );
        }
    }
    let n = ((w / 0.9).round() as usize).clamp(2, 10);
    let sw = w / n as f32;
    let slope = (h * 0.12).atan2(d);
    for i in 0..n {
        let x = -w * 0.5 + sw * (i as f32 + 0.5);
        let u = (i as f32 + 0.5) / n as f32 - 0.5;
        let sag = (0.25 - u * u) * w.min(d) * 0.16;
        let mat = if p.flags & STRIPED != 0 && i % 2 == 1 {
            Mat::AwningBlue
        } else {
            Mat::Canvas
        };
        b.tinted(Vec3::splat(1.0 + b.rng.s() * 0.05));
        b.cube_r(
            mat,
            Vec3::new(sw + 0.01, 0.014, d + 0.3),
            Vec3::new(x, h * 0.94 - sag, 0.0),
            Quat::from_rotation_x(slope) * Quat::from_rotation_z(-u * 0.25),
        );
    }
    b.plain();
}

/// A caravan road over sand (`p.size` = [width, height of its marker stones, length]): packed
/// earth between two lines of stones set a few paces apart, running along Z from its middle.
pub fn sand_road(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h, l) = (s.x.max(1.0), s.y.clamp(0.05, 1.0), s.z.max(1.0));
    b.plain();
    b.tinted(Vec3::splat(0.88));
    b.cube(Mat::Earth, Vec3::new(w, 0.1, l), Vec3::new(0.0, 0.03, 0.0));
    b.plain();
    for side in [-1.0_f32, 1.0] {
        let mut z = -l * 0.5;
        while z < l * 0.5 - 1.2 {
            let len = b.rng.range(0.5, 1.1);
            let tall = h * b.rng.range(0.7, 1.3);
            b.vary(0.14);
            b.cube(
                Mat::Earth,
                Vec3::new(b.rng.range(0.3, 0.5), tall, len),
                Vec3::new(side * (w * 0.5 + 0.2), tall * 0.4, z + len * 0.5),
            );
            z += len + b.rng.range(1.5, 4.0);
        }
    }
    b.plain();
}

/// A dune of open sand (`p.size` = [length across the wind, height, width along it]): a long
/// gentle back to windward (+Z), a short slip face to lee, and horns that run on downwind.
/// Its foot is sunk a hand into the ground it lies on.
pub fn dune(p: &KitPiece, b: &mut Builder) {
    mound(p, b, Mat::Sand);
}

/// The dune's shape in any ground (a green hill is the same mound in meadow).
pub(super) fn mound(p: &KitPiece, b: &mut Builder, ground: Mat) {
    let s = p.size();
    let (l, h, w) = (s.x.max(4.0), s.y.max(0.3), s.z.max(4.0));
    const NX: usize = 32;
    const NZ: usize = 20;
    // Where the crest lies along the wind (−1 lee edge, 1 windward edge) and how far the
    // horns bend downwind of it.
    let crest = -b.rng.range(0.25, 0.45);
    let bend = b.rng.range(0.25, 0.5);
    let lean = b.rng.s() * 0.25;
    let height = |u: f32, t: f32| -> f32 {
        let across = (1.0 - u * u).max(0.0).powf(1.4) * (1.0 + lean * u);
        let at = (crest - bend * u * u).max(-0.92);
        let d = t - at;
        let q = if d > 0.0 {
            d / (1.0 - at)
        } else {
            -d / (1.0 + at)
        }
        .min(1.0);
        let along = 0.5 + 0.5 * (std::f32::consts::PI * q).cos();
        h * across * along - 0.12
    };
    let point = |i: usize, k: usize| -> Vec3 {
        let (u, t) = (
            i as f32 / NX as f32 * 2.0 - 1.0,
            k as f32 / NZ as f32 * 2.0 - 1.0,
        );
        Vec3::new(u * l * 0.5, height(u, t), t * w * 0.5)
    };
    let mut m = Mesh::default();
    let (du, dt) = (1.0 / NX as f32, 1.0 / NZ as f32);
    for k in 0..=NZ {
        for i in 0..=NX {
            let at = point(i, k);
            let (u, t) = (
                i as f32 / NX as f32 * 2.0 - 1.0,
                k as f32 / NZ as f32 * 2.0 - 1.0,
            );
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
    b.add(ground, &m, Vec3::ZERO, Quat::IDENTITY);
}
