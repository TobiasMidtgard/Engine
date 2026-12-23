//! Vantress's upper layers, built for people who would rather not use the street: plank
//! catwalks between houses, galleries round a storey, bamboo scaffolds, masts with crow's
//! nests, tightropes, clotheslines, lantern strings and zip lines, wall ladders, cargo nets,
//! planks from roof to roof and roofers' ladders up the slopes, mooring piles to hop across
//! a channel on, and the Chainyards' jib crane.
//!
//! The sizes follow what a runner can do (crates/movement): a standing jump clears 1.35 m and
//! a ledge is caught up to 2.7 m, so a 3 m storey is one jump and a pull; a running leap
//! carries 8 m, so lines and gaps stay under that; a beam is walked from 0.25 m wide and a
//! rail balanced on below that; a rail up to 1.3 m is vaulted. [`crate::traverse`] says what
//! each piece offers.

use std::f32::consts::{FRAC_PI_2, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::{cylinder, torus};

use super::water::{chain, lantern_body};
use crate::build::Builder;
use crate::mats::Mat;
use crate::{KitPiece, LEVEL};

/// Catwalk and gallery flag: no rail (an open edge to leap from).
pub const NO_RAIL: u32 = 1;
/// Catwalk flag: rails on both sides.
pub const BOTH_RAILS: u32 = 2;
/// Mast flag: no stays down to the deck.
pub const NO_STAYS: u32 = 1;
/// Crane flag: a crate hangs on the hook.
pub const LOADED: u32 = 1;
/// Roof plank flag: a hand rope on posts along one side.
pub const HAND_ROPE: u32 = 1;
/// Roof plank flag: a roofer's ladder that lies on a slope, hooked over the ridge.
pub const ROOF_LADDER: u32 = 2;
/// Roof plank flag: a small paper lantern on a crook at its −x end, to find it by at night.
pub const WAY_LAMP: u32 = 4;
/// Roof plank flag: a rope step. The board runs out level from a slope (its −x end lies on
/// the slates) and stands on two legs at its +x end, where a tightrope is made fast: one
/// steps onto the rope from a floor, with the roof well below. The legs' length in tenths of
/// a meter goes in the flags above bit 8 ([`rope_step`]).
pub const ROPE_STEP: u32 = 8;

/// The flags of a rope step whose outer end stands `leg` meters over the roof under it.
pub fn rope_step(leg: f32) -> u32 {
    ROPE_STEP | (((leg.clamp(0.0, 6.0) * 10.0).round() as u32) << 8)
}

/// Zip line gate flag: a paper lantern under one end of its beam. The length of its legs in
/// tenths of a meter goes in the flags above bit 8 ([`gate_legs`]).
pub const GATE_LAMP: u32 = 1;
/// How far in from its outer end a zip line gate's posts stand, m.
pub const GATE_IN: f32 = 0.6;
/// How high over its board a gate holds the line, m: a runner on the board reaches it with a
/// hop, and one who comes in hanging from it (feet 1.95 m under it) comes in over the board.
pub const GATE_UP: f32 = 2.3;

/// The flags of a zip line gate whose posts go `leg` meters down past its board.
pub fn gate_legs(leg: f32) -> u32 {
    ((leg.clamp(0.0, 6.0) * 10.0).round() as u32) << 8
}

/// What a [`line`] is, in its flags.
pub const TIGHTROPE: u32 = 0;
pub const CLOTHESLINE: u32 = 1;
pub const LANTERNS: u32 = 2;
pub const ZIPLINE: u32 = 3;
/// With a post under both ends, [`LINE_HIGH`] tall: washing in a garden.
pub const LINE_POSTS: u32 = 4;
/// How high over the ground a line on posts of its own hangs.
pub const LINE_HIGH: f32 = 1.95;

/// A rope rail: thin posts with red caps and two ropes between them, along x at `z`.
pub(crate) fn rope_rail(b: &mut Builder, half: f32, z: f32, y: f32) {
    let n = ((half * 2.0 / 1.6).round() as usize).max(1);
    let mut prev: Option<Vec3> = None;
    for i in 0..=n {
        let x = -half + 0.06 + (half * 2.0 - 0.12) * i as f32 / n as f32;
        let at = Vec3::new(x, y, z);
        b.plain();
        b.post(Mat::Lacquer, 0.035, 0.03, 1.05, at, 6);
        b.post(Mat::LacquerRed, 0.042, 0.042, 0.07, at + Vec3::Y * 1.0, 6);
        if let Some(p) = prev {
            b.rope(
                Mat::Rope,
                p + Vec3::Y * 0.98,
                at + Vec3::Y * 0.98,
                0.05,
                0.016,
            );
            b.rope(
                Mat::Rope,
                p + Vec3::Y * 0.52,
                at + Vec3::Y * 0.52,
                0.06,
                0.012,
            );
        }
        prev = Some(at);
    }
}

/// A plank catwalk between two buildings (`p.size` = [length, -, width]); its origin is the
/// middle of the walking surface. One rope rail unless the flags say none or both; at 0.5 m
/// wide or less it is a bare balance beam.
pub fn catwalk(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, w) = (s.x, s.z.max(0.25));
    let half = len * 0.5;
    let narrow = w <= 0.5;
    // Two stringers under the planks (one beam when narrow).
    let sides: &[f32] = if narrow { &[0.0] } else { &[-1.0, 1.0] };
    for &e in sides {
        b.vary(0.05);
        b.bevel(
            Mat::Lacquer,
            Vec3::new(len + 0.5, 0.16, if narrow { w * 0.6 } else { 0.09 }),
            Vec3::new(0.0, -0.125, e * (w * 0.5 - 0.08)),
            Quat::IDENTITY,
        );
    }
    let n = (len / 0.22).floor() as usize;
    for i in 0..n {
        let x = -half + 0.11 + (len - 0.22) * i as f32 / (n - 1).max(1) as f32;
        b.vary(0.14);
        b.cube_r(
            Mat::Deck,
            Vec3::new(0.2, 0.045, w + b.rng.s() * 0.04),
            Vec3::new(x, -0.0225, 0.0),
            Quat::from_rotation_y(b.rng.s() * 0.02),
        );
    }
    b.plain();
    // Red iron cleats where it lands on a sill at each end.
    for e in [-1.0f32, 1.0] {
        b.cube(
            Mat::ChainRed,
            Vec3::new(0.08, 0.2, w + 0.06),
            Vec3::new(e * (half + 0.2), -0.12, 0.0),
        );
    }
    if !narrow {
        let rails: &[f32] = match p.flags & 3 {
            NO_RAIL => &[],
            BOTH_RAILS => &[-1.0, 1.0],
            _ => &[1.0],
        };
        for &e in rails {
            rope_rail(b, half, e * (w * 0.5 - 0.05), 0.0);
        }
    }
    b.solid(
        Mat::Deck,
        Vec3::new(len, 0.1, w),
        Vec3::new(0.0, -0.05, 0.0),
        Quat::IDENTITY,
    );
}

/// A gallery: a plank walk on brackets along the outside (+z) of a wall, with a red top
/// rail (`p.size` = [length, rail height, depth]). Its origin is the middle of the wall's
/// edge at floor height; run it round a storey to make a street one floor up.
pub fn gallery(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, d) = (s.x, s.z.max(0.6));
    let half = len * 0.5;
    let z0 = p.style.thickness() * 0.5;
    // Joists out of the wall with knee braces under them.
    let n = (len.round() as usize).max(1);
    for i in 0..=n {
        let x = -half + 0.08 + (len - 0.16) * i as f32 / n as f32;
        b.vary(0.05);
        b.bevel(
            Mat::Lacquer,
            Vec3::new(0.1, 0.14, d),
            Vec3::new(x, -0.125, z0 + d * 0.5),
            Quat::IDENTITY,
        );
        if i % 2 == 0 {
            b.beam(
                Mat::Lacquer,
                Vec3::new(x, -0.95, z0 + 0.02),
                Vec3::new(x, -0.2, z0 + d * 0.8),
                0.08,
                0.08,
            );
        }
    }
    // Planks along the wall.
    let rows = (d / 0.2).floor() as usize;
    let pw = d / rows as f32;
    for r in 0..rows {
        b.vary(0.13);
        b.cube(
            Mat::Deck,
            Vec3::new(len - 0.01, 0.045, pw - 0.012),
            Vec3::new(0.0, -0.0225, z0 + pw * (r as f32 + 0.5)),
        );
    }
    b.plain();
    b.solid(
        Mat::Deck,
        Vec3::new(len, 0.1, d),
        Vec3::new(0.0, -0.05, z0 + d * 0.5),
        Quat::IDENTITY,
    );
    if p.flags & NO_RAIL == 0 {
        let z = z0 + d - 0.05;
        for i in 0..=2 {
            let x = -half + 0.05 + (len - 0.1) * i as f32 / 2.0;
            b.cube(
                Mat::Lacquer,
                Vec3::new(0.07, 1.0, 0.07),
                Vec3::new(x, 0.5, z),
            );
        }
        b.bevel(
            Mat::LacquerRed,
            Vec3::new(len, 0.07, 0.11),
            Vec3::new(0.0, 1.03, z),
            Quat::IDENTITY,
        );
        b.cube(
            Mat::Lacquer,
            Vec3::new(len, 0.04, 0.05),
            Vec3::new(0.0, 0.55, z),
        );
        b.cube(
            Mat::Lacquer,
            Vec3::new(len, 0.04, 0.05),
            Vec3::new(0.0, 0.14, z),
        );
        b.solid(
            Mat::Lacquer,
            Vec3::new(len, 1.0, 0.08),
            Vec3::new(0.0, 0.5, z),
            Quat::IDENTITY,
        );
        // Something on the rail: a pot of herbs, a cloth over it, or nothing.
        match p.seed % 4 {
            0 => {
                let x = -half * 0.5;
                b.post(
                    Mat::ClayTile,
                    0.11,
                    0.14,
                    0.22,
                    Vec3::new(x, 0.0, z - 0.22),
                    10,
                );
                b.vary(0.15)
                    .ball(Mat::Leaves, 0.2, Vec3::new(x, 0.34, z - 0.22), 8);
                b.plain();
            }
            1 => {
                let colours = [Mat::AwningBlue, Mat::Linen, Mat::AwningGold, Mat::AwningRed];
                let c = colours[(p.seed / 4 % 4) as usize];
                b.vary(0.06);
                b.cube(
                    c,
                    Vec3::new(0.7, 0.55, 0.02),
                    Vec3::new(half * 0.4, 0.78, z + 0.07),
                );
                b.cube(
                    c,
                    Vec3::new(0.7, 0.02, 0.14),
                    Vec3::new(half * 0.4, 1.075, z),
                );
                b.plain();
            }
            _ => {}
        }
    }
}

/// A bamboo scaffold up the outside (+z) of a wall: standards, ledgers, plank lifts level
/// with every storey, a guard pole and braces, all lashed (`p.size` = [length, height,
/// depth]). Its origin is the middle of the wall's edge at the bottom.
pub fn scaffold(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, h, d) = (s.x, s.y.max(LEVEL), s.z.max(0.8));
    let half = len * 0.5;
    let z0 = p.style.thickness() * 0.5 + 0.18;
    let lifts = (h / LEVEL).round().max(1.0) as usize;
    let cols = ((len / 2.0).round() as usize).max(1);
    let pole = |b: &mut Builder, a: Vec3, c: Vec3, r: f32| {
        b.vary(0.12);
        b.rod(Mat::Bamboo, a, c, r, 7);
        // Nodes along the cane.
        let l = (c - a).length();
        let n = (l / 0.55).floor() as usize;
        let rot = Quat::from_rotation_arc(Vec3::Y, (c - a) / l.max(1e-3));
        for i in 1..n {
            let at = a.lerp(c, i as f32 / n as f32);
            b.add(
                Mat::Bamboo,
                &cylinder(r * 1.16, r * 1.16, 0.025, 7),
                at,
                rot,
            );
        }
    };
    let lash = |b: &mut Builder, at: Vec3| {
        b.plain();
        b.add(
            Mat::Rope,
            &cylinder(0.062, 0.062, 0.1, 7),
            at,
            Quat::IDENTITY,
        );
    };
    // Standards.
    for i in 0..=cols {
        let x = -half + 0.1 + (len - 0.2) * i as f32 / cols as f32;
        for z in [z0, z0 + d] {
            let top = h + 0.9 + b.rng.f() * 0.5;
            let lean = Vec3::new(b.rng.s() * 0.03, 0.0, b.rng.s() * 0.02);
            pole(b, Vec3::new(x, 0.0, z), Vec3::new(x, top, z) + lean, 0.045);
        }
    }
    for l in 1..=lifts {
        let y = l as f32 * LEVEL - 0.13;
        // Ledgers along the wall, transoms across, lashings where they cross.
        for z in [z0, z0 + d] {
            pole(
                b,
                Vec3::new(-half - 0.25, y, z + 0.05),
                Vec3::new(half + 0.25, y + b.rng.s() * 0.02, z + 0.05),
                0.036,
            );
        }
        for i in 0..=cols {
            let x = -half + 0.1 + (len - 0.2) * i as f32 / cols as f32;
            pole(
                b,
                Vec3::new(x + 0.05, y + 0.06, z0 - 0.15),
                Vec3::new(x + 0.05, y + 0.06, z0 + d + 0.22),
                0.03,
            );
            for z in [z0, z0 + d] {
                lash(b, Vec3::new(x, y + 0.02, z));
            }
        }
        // The lift: four planks.
        for r in 0..4 {
            b.vary(0.14);
            b.cube_r(
                Mat::Deck,
                Vec3::new(len - 0.06 + b.rng.s() * 0.08, 0.04, d / 4.0 - 0.02),
                Vec3::new(b.rng.s() * 0.06, y + 0.11, z0 + d * (r as f32 + 0.5) / 4.0),
                Quat::from_rotation_y(b.rng.s() * 0.008),
            );
        }
        b.plain();
        b.solid(
            Mat::Deck,
            Vec3::new(len, 0.1, d),
            Vec3::new(0.0, y + 0.08, z0 + d * 0.5),
            Quat::IDENTITY,
        );
        // Guard pole on the outside.
        pole(
            b,
            Vec3::new(-half - 0.15, y + 1.2, z0 + d + 0.05),
            Vec3::new(half + 0.15, y + 1.2, z0 + d + 0.05),
            0.03,
        );
    }
    // Braces across the outer face, leaning one way then the other.
    for l in 0..lifts {
        let (y0, y1) = (l as f32 * LEVEL + 0.25, (l + 1) as f32 * LEVEL - 0.35);
        let (a, c) = if l % 2 == 0 {
            (-half, half)
        } else {
            (half, -half)
        };
        pole(
            b,
            Vec3::new(a, y0, z0 + d + 0.1),
            Vec3::new(c, y1, z0 + d + 0.1),
            0.03,
        );
    }
    b.plain();
}

/// A mast: a tapering lacquered pole on a stone foot with iron rungs, a railed crow's nest
/// near the top, a yard with two lanterns, a pennant, and rope stays to the deck
/// (`p.size.y` = height). A way up to the high lines, and where they start.
pub fn mast(p: &KitPiece, b: &mut Builder) {
    let h = p.size().y.max(6.0);
    let nest = h - 2.4;
    b.vary(0.06);
    b.add(
        Mat::Ashlar,
        &cylinder(0.55, 0.48, 0.5, 10),
        Vec3::new(0.0, 0.25, 0.0),
        Quat::IDENTITY,
    );
    b.plain();
    b.add(
        Mat::Iron,
        &cylinder(0.3, 0.26, 0.22, 12),
        Vec3::new(0.0, 0.61, 0.0),
        Quat::IDENTITY,
    );
    // Three sections, a red band and an iron hoop at each joint.
    let secs = 3;
    let r_at = |y: f32| 0.2 - 0.09 * (y / h);
    for k in 0..secs {
        let (y0, y1) = (h * k as f32 / secs as f32, h * (k + 1) as f32 / secs as f32);
        b.vary(0.04);
        b.post(
            Mat::Lacquer,
            r_at(y0),
            r_at(y1),
            y1 - y0 + 0.02,
            Vec3::new(0.0, y0, 0.0),
            12,
        );
        b.plain();
        let r = r_at(y1) + 0.012;
        b.post(
            Mat::LacquerRed,
            r,
            r,
            0.16,
            Vec3::new(0.0, y1 - 0.4, 0.0),
            12,
        );
        b.add(
            Mat::Iron,
            &torus(r + 0.004, 0.012, 14),
            Vec3::new(0.0, y1 - 0.42, 0.0),
            Quat::IDENTITY,
        );
    }
    b.solid(
        Mat::Lacquer,
        Vec3::new(0.3, h, 0.3),
        Vec3::new(0.0, h * 0.5, 0.0),
        Quat::IDENTITY,
    );
    // Rungs up the +z face: iron staples left and right in turn.
    let mut y = 0.9;
    let mut k = 0;
    while y < nest - 0.2 {
        let r = r_at(y);
        let e = if k % 2 == 0 { -1.0 } else { 1.0 };
        let a = Vec3::new(e * 0.02, y, r - 0.01);
        let c = Vec3::new(e * 0.24, y, r + 0.04);
        b.rod(Mat::Iron, a, c, 0.014, 5);
        b.rod(Mat::Iron, c, c + Vec3::new(0.0, 0.05, 0.0), 0.014, 5);
        y += 0.3;
        k += 1;
    }
    // The crow's nest: a round plank floor on knees, a red rail ring on stanchions, a rope
    // ring halfway, open on the rung side.
    let nr = 1.0;
    b.vary(0.08);
    b.add(
        Mat::Deck,
        &cylinder(nr, nr, 0.07, 18),
        Vec3::new(0.0, nest - 0.035, 0.0),
        Quat::IDENTITY,
    );
    b.plain();
    b.add(
        Mat::Lacquer,
        &torus(nr, 0.045, 20),
        Vec3::new(0.0, nest - 0.04, 0.0),
        Quat::IDENTITY,
    );
    for i in 0..8 {
        let a = TAU * (i as f32 + 0.5) / 8.0;
        let dir = Vec3::new(a.cos(), 0.0, a.sin());
        b.beam(
            Mat::Lacquer,
            dir * (r_at(nest) + 0.02) + Vec3::Y * (nest - 0.85),
            dir * (nr - 0.1) + Vec3::Y * (nest - 0.1),
            0.07,
            0.06,
        );
        b.post(
            Mat::Lacquer,
            0.028,
            0.024,
            1.02,
            dir * (nr - 0.05) + Vec3::Y * nest,
            6,
        );
    }
    b.add(
        Mat::LacquerRed,
        &torus(nr - 0.05, 0.035, 22),
        Vec3::new(0.0, nest + 1.03, 0.0),
        Quat::IDENTITY,
    );
    b.add(
        Mat::Rope,
        &torus(nr - 0.05, 0.014, 22),
        Vec3::new(0.0, nest + 0.55, 0.0),
        Quat::IDENTITY,
    );
    b.solid(
        Mat::Deck,
        Vec3::new(nr * 1.75, 0.1, nr * 1.75),
        Vec3::new(0.0, nest - 0.05, 0.0),
        Quat::IDENTITY,
    );
    // The yard with a lantern at each end, a brass ball on top and a pennant.
    let yard = h - 0.7;
    b.rod(
        Mat::Lacquer,
        Vec3::new(-1.5, yard, 0.0),
        Vec3::new(1.5, yard, 0.0),
        0.04,
        8,
    );
    for e in [-1.0f32, 1.0] {
        let end = Vec3::new(e * 1.45, yard, 0.0);
        b.post(Mat::LacquerRed, 0.048, 0.048, 0.1, end - Vec3::Y * 0.05, 8);
        b.rod(Mat::Iron, end, end - Vec3::Y * 0.25, 0.008, 4);
        lantern_body(b, end - Vec3::Y * 0.55);
        b.rod(Mat::Rope, end, Vec3::new(0.0, h - 0.05, 0.0), 0.008, 4);
    }
    b.ball(Mat::Brass, 0.09, Vec3::new(0.0, h + 0.07, 0.0), 10);
    let flag = [
        Mat::AwningRed,
        Mat::Banner,
        Mat::AwningGold,
        Mat::AwningGreen,
    ][(p.seed % 4) as usize];
    for i in 0..5 {
        let t = i as f32 / 5.0;
        b.cube_r(
            flag,
            Vec3::new(0.3, 0.5 * (1.0 - t * 0.85), 0.012),
            Vec3::new(0.22 + 0.29 * i as f32, h - 0.3 - 0.05 * i as f32, 0.0),
            Quat::from_rotation_z(-0.18) * Quat::from_rotation_y((i as f32 * 1.3).sin() * 0.25),
        );
    }
    // Stays from under the nest to rings in the deck.
    if p.flags & NO_STAYS == 0 {
        let reach = (h * 0.22).clamp(2.2, 4.5);
        for i in 0..4 {
            let a = TAU * (i as f32 + 0.5) / 4.0;
            let foot = Vec3::new(a.cos() * reach, 0.05, a.sin() * reach);
            b.rope(
                Mat::Rope,
                Vec3::new(0.0, nest - 0.9, 0.0),
                foot,
                0.25,
                0.018,
            );
            b.add(
                Mat::Iron,
                &torus(0.07, 0.014, 10),
                foot,
                Quat::from_rotation_x(FRAC_PI_2),
            );
        }
    }
}

/// A line from (-length/2, 0) up or down to (+length/2, rise): a tightrope, a clothesline
/// with washing, a string of lanterns or a zip line (`p.size` = [length, sag, rise]; the
/// flags pick which). Its origin is under the middle, level with the −x end.
pub fn line(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    // The rise is read raw: it may be negative (the far end lower).
    let (len, sag, rise) = (s.x.max(1.0), s.y.max(0.0), p.size[2]);
    let half = len * 0.5;
    let (a, e) = (Vec3::new(-half, 0.0, 0.0), Vec3::new(half, rise, 0.0));
    let at = |t: f32| a.lerp(e, t) - Vec3::Y * (sag * 4.0 * t * (1.0 - t));
    let eye = |b: &mut Builder, q: Vec3| {
        b.plain();
        b.add(
            Mat::Iron,
            &torus(0.06, 0.014, 10),
            q,
            Quat::from_rotation_z(FRAC_PI_2),
        );
    };
    eye(b, a);
    eye(b, e);
    if p.flags & LINE_POSTS != 0 {
        for q in [a, e] {
            let foot = q - Vec3::Y * LINE_HIGH;
            b.outdoors(p.paint.beams > 0, 0.15);
            b.post(Mat::Beam, 0.055, 0.045, LINE_HIGH + 0.12, foot, 7);
            let half = Vec3::Y * LINE_HIGH * 0.5;
            let size = Vec3::new(0.11, LINE_HIGH, 0.11);
            b.solid(Mat::Beam, size, foot + half, Quat::IDENTITY);
        }
    }
    match p.flags & 3 {
        CLOTHESLINE => {
            b.rope(Mat::Rope, a, e, sag, 0.012);
            let colours = [
                Mat::Linen,
                Mat::AwningBlue,
                Mat::Canvas,
                Mat::AwningRed,
                Mat::Linen,
                Mat::AwningGold,
                Mat::Wool,
                Mat::AwningGreen,
            ];
            let mut x = 0.7 + b.rng.f() * 0.4;
            let mut k = p.seed as usize;
            while x < len - 0.9 {
                let w = b.rng.range(0.45, 0.95);
                let hgt = b.rng.range(0.5, 1.0);
                let t = (x + w * 0.5) / len;
                let top = at(t);
                let slope = (at(t + 0.01) - at(t - 0.01)).y / (len * 0.02);
                b.vary(0.07);
                b.cube_r(
                    colours[k % colours.len()],
                    Vec3::new(w, hgt, 0.012),
                    top - Vec3::Y * (hgt * 0.5 - 0.02),
                    Quat::from_rotation_z(slope.atan() * 0.5)
                        * Quat::from_rotation_y(b.rng.s() * 0.12),
                );
                x += w + b.rng.range(0.12, 0.7);
                k += 1;
            }
            b.plain();
        }
        LANTERNS => {
            b.rope(Mat::Rope, a, e, sag, 0.012);
            let n = ((len / 1.8).round() as usize).max(1);
            for i in 0..n {
                let q = at((i as f32 + 0.5) / n as f32);
                b.rod(Mat::Iron, q, q - Vec3::Y * 0.14, 0.006, 4);
                b.at(q - Vec3::Y * 0.4, Quat::IDENTITY, |b| {
                    // A small lantern, three fifths the size of a pole's.
                    b.add(
                        Mat::Paper,
                        &engine_render::mesh::uv_sphere(0.14, 10),
                        Vec3::ZERO,
                        Quat::IDENTITY,
                    );
                    for y in [-0.17f32, 0.17] {
                        b.add(
                            Mat::LacquerRed,
                            &cylinder(0.065, 0.065, 0.05, 8),
                            Vec3::new(0.0, y, 0.0),
                            Quat::IDENTITY,
                        );
                    }
                    b.add(
                        Mat::LacquerRed,
                        &torus(0.142, 0.006, 14),
                        Vec3::ZERO,
                        Quat::IDENTITY,
                    );
                    b.add(
                        Mat::LacquerRed,
                        &cylinder(0.012, 0.03, 0.14, 5),
                        Vec3::new(0.0, -0.27, 0.0),
                        Quat::IDENTITY,
                    );
                });
            }
        }
        ZIPLINE => {
            // A steel cable, a trolley with a handle bar waiting at the high end, red
            // markers near both ends where riders let go.
            b.rope(Mat::LineSteel, a, e, sag, 0.014);
            let (hi_t, lo_t) = if rise >= 0.0 {
                (0.96, 0.04)
            } else {
                (0.04, 0.96)
            };
            let q = at(hi_t);
            b.add(
                Mat::Iron,
                &cylinder(0.07, 0.07, 0.03, 12),
                q + Vec3::Y * 0.05,
                Quat::from_rotation_x(FRAC_PI_2),
            );
            b.cube(Mat::Iron, Vec3::new(0.06, 0.32, 0.02), q - Vec3::Y * 0.1);
            b.rod(
                Mat::LacquerRed,
                q + Vec3::new(0.0, -0.28, -0.22),
                q + Vec3::new(0.0, -0.28, 0.22),
                0.018,
                8,
            );
            for t in [
                hi_t - 0.03 * (hi_t - lo_t).signum(),
                lo_t + 0.03 * (hi_t - lo_t).signum(),
            ] {
                b.ball(Mat::ChainRed, 0.06, at(t), 8);
            }
        }
        _ => {
            // A tightrope: thick laid rope, whipped red at the ends, a tassel at the middle.
            b.rope(Mat::LineRope, a, e, sag, 0.03);
            let dir = (e - a).normalize_or(Vec3::X);
            let rot = Quat::from_rotation_arc(Vec3::Y, dir);
            for (q, d) in [(a, 1.0f32), (e, -1.0)] {
                b.add(
                    Mat::LacquerRed,
                    &cylinder(0.036, 0.036, 0.3, 8),
                    q + dir * (d * 0.25),
                    rot,
                );
            }
            let mid = at(0.5);
            b.add(
                Mat::LacquerRed,
                &cylinder(0.012, 0.04, 0.22, 6),
                mid - Vec3::Y * 0.14,
                Quat::IDENTITY,
            );
        }
    }
}

/// A plank from roof to roof, or a ladder up a roof's slope: boards with battens nailed
/// across for the feet, from (−length/2, 0) up or down to (+length/2, rise) (`p.size` =
/// [length, width, rise]; the rise is read raw). Its origin is under the middle, level with
/// the −x end. As a plank it lies on a cross timber at each end, lashed down, with a
/// red-capped post to hold on to where one steps on; flag [`HAND_ROPE`] strings a rope along
/// one side instead, and flag [`WAY_LAMP`] hangs a small lantern at the −x end. Flag
/// [`ROOF_LADDER`] makes it a roofer's ladder: one board between two rails, its battens
/// close together, with an iron hook over the ridge at its higher end.
pub fn roof_plank(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (run, wide, rise) = (s.x.max(0.6), s.y.clamp(0.25, 1.2), p.size[2]);
    let len = run.hypot(rise);
    let half = len * 0.5;
    let ladder = p.flags & ROOF_LADDER != 0;
    let tilt = Quat::from_rotation_z(rise.atan2(run));
    b.at(Vec3::new(0.0, rise * 0.5, 0.0), tilt, |b| {
        // Grey weathered boards, none quite the colour or the length of the next.
        let boards = if ladder || wide < 0.45 { 1 } else { 2 };
        let each = if ladder {
            wide - 0.14
        } else {
            wide / boards as f32
        };
        for k in 0..boards {
            let z = (k as f32 + 0.5 - boards as f32 * 0.5) * each;
            // (Paler than a deck: nobody tars a plank that is moved when the watch asks.)
            let grey = b.rng.range(1.02, 1.42);
            b.tinted(Vec3::new(grey * 1.03, grey, grey * 0.95));
            let (out_a, out_b) = (b.rng.range(0.0, 0.14), b.rng.range(0.0, 0.14));
            b.cube_r(
                Mat::Deck,
                Vec3::new(len + out_a + out_b, 0.045, each - 0.012),
                Vec3::new((out_b - out_a) * 0.5, -0.0225, z),
                Quat::from_rotation_y(b.rng.s() * 0.006),
            );
        }
        if ladder {
            // Its rails: weathered wood a shade darker than the board between them.
            for e in [-1.0f32, 1.0] {
                let grey = b.rng.range(0.62, 0.8);
                b.tinted(Vec3::new(grey * 1.04, grey, grey * 0.94));
                b.bevel(
                    Mat::Deck,
                    Vec3::new(len + 0.1, 0.07, 0.06),
                    Vec3::new(0.0, -0.01, e * (wide * 0.5 - 0.03)),
                    Quat::IDENTITY,
                );
            }
        }
        // Battens for the feet: closer on a ladder, and one or two have gone.
        let step = if ladder { 0.3 } else { 0.46 };
        let n = ((len - 0.3) / step).floor().max(1.0) as usize;
        for i in 0..=n {
            if !ladder && n > 4 && b.rng.f() < 0.08 {
                continue;
            }
            let x = -half + 0.15 + (len - 0.3) * i as f32 / n as f32;
            b.vary(0.16);
            b.cube_r(
                Mat::Deck,
                Vec3::new(0.05, 0.028, if ladder { wide - 0.12 } else { wide + 0.03 }),
                Vec3::new(x, 0.012, 0.0),
                Quat::from_rotation_y(b.rng.s() * 0.04),
            );
        }
        b.plain();
        if ladder {
            // The hook over the ridge, at whichever end is the higher.
            let e = if rise >= 0.0 { 1.0f32 } else { -1.0 };
            let top = Vec3::new(e * half, 0.0, 0.0);
            for z in [-1.0f32, 1.0] {
                let side = Vec3::Z * (z * (wide * 0.5 - 0.03));
                b.rod(
                    Mat::Iron,
                    top + side - Vec3::X * (e * 0.1) + Vec3::Y * 0.03,
                    top + side + Vec3::new(e * 0.16, 0.05, 0.0),
                    0.014,
                    5,
                );
                b.rod(
                    Mat::Iron,
                    top + side + Vec3::new(e * 0.16, 0.05, 0.0),
                    top + side + Vec3::new(e * 0.3, -0.22, 0.0),
                    0.014,
                    5,
                );
            }
        } else if p.flags & HAND_ROPE != 0 {
            rope_rail(b, half - 0.2, wide * 0.5 - 0.04, 0.0);
        }
        b.solid(
            Mat::Deck,
            Vec3::new(len, 0.1, wide),
            Vec3::new(0.0, -0.05, 0.0),
            Quat::IDENTITY,
        );
    });
    if !ladder {
        // A cross timber under each end, level on the roof, and the lashing that holds the
        // plank to it; beside it a post to hold on to, on the side the rope is not.
        let slope = rise / run;
        for e in [-1.0f32, 1.0] {
            let x = e * (run * 0.5 - 0.22);
            let y = rise * 0.5 + slope * x;
            b.vary(0.06);
            b.bevel(
                Mat::Lacquer,
                Vec3::new(0.11, 0.1, wide + 0.34),
                Vec3::new(x, y - 0.1, 0.0),
                Quat::from_rotation_y(b.rng.s() * 0.08),
            );
            b.plain();
            for z in [-1.0f32, 1.0] {
                let knot = Vec3::new(x, y - 0.06, z * (wide * 0.5 + 0.035));
                b.add(
                    Mat::Rope,
                    &torus(0.075, 0.016, 8),
                    knot,
                    Quat::from_rotation_x(FRAC_PI_2) * Quat::from_rotation_z(b.rng.s() * 0.3),
                );
            }
            let foot = Vec3::new(x, y - 0.15, -(wide * 0.5 + 0.12));
            let lamp = e < 0.0 && p.flags & WAY_LAMP != 0;
            let tall = if lamp { 1.75 } else { 1.05 };
            b.post(Mat::Lacquer, 0.04, 0.032, tall, foot, 6);
            b.post(
                Mat::LacquerRed,
                0.046,
                0.046,
                0.08,
                foot + Vec3::Y * tall,
                6,
            );
            if lamp {
                // A crook out over the plank's end, and a lantern three fifths the size of
                // a pole's on it.
                let top = foot + Vec3::Y * (tall - 0.06);
                let out = top + Vec3::new(e * 0.28, 0.05, 0.1);
                b.rod(Mat::Lacquer, top, out, 0.018, 5);
                b.rod(Mat::Iron, out, out - Vec3::Y * 0.12, 0.006, 4);
                let at = out - Vec3::Y * 0.3;
                b.add(
                    Mat::Paper,
                    &engine_render::mesh::uv_sphere(0.14, 10),
                    at,
                    Quat::IDENTITY,
                );
                for cap in [-0.15f32, 0.15] {
                    b.add(
                        Mat::LacquerRed,
                        &cylinder(0.065, 0.065, 0.05, 8),
                        at + Vec3::Y * cap,
                        Quat::IDENTITY,
                    );
                }
                b.add(
                    Mat::LacquerRed,
                    &torus(0.142, 0.006, 14),
                    at,
                    Quat::IDENTITY,
                );
            }
            if e > 0.0 && p.flags & ROPE_STEP != 0 {
                // A rope step's outer end: two legs down to the slates, a little splayed,
                // a brace between them, and the ring the rope is made fast in.
                let leg = ((p.flags >> 8) & 0xff) as f32 * 0.1;
                if leg > 0.25 {
                    let mut feet = [Vec3::ZERO; 2];
                    for (k, z) in [-1.0f32, 1.0].into_iter().enumerate() {
                        let top = Vec3::new(x, y - 0.12, z * (wide * 0.5 + 0.06));
                        feet[k] = top + Vec3::new(-0.08, -leg, z * 0.14);
                        b.vary(0.08);
                        b.rod(Mat::Lacquer, top, feet[k], 0.034, 6);
                    }
                    b.plain();
                    if leg > 0.9 {
                        let up = Vec3::Y * (leg * 0.45);
                        b.rod(Mat::Lacquer, feet[0] + up, feet[1] + up * 0.6, 0.02, 5);
                    }
                }
                b.add(
                    Mat::Iron,
                    &torus(0.05, 0.012, 8),
                    Vec3::new(x + 0.2, y + 0.03, 0.0),
                    Quat::from_rotation_z(FRAC_PI_2),
                );
            }
        }
    }
}

/// Where a zip line is made fast on a roof: a level standing board at the eave, and at its
/// outer end (+x, toward the line) two posts and a beam that carry the line over one's head
/// (`p.size` = [length of the board, height of the line over it, its width]). The board's
/// inner end lies on the slates; the posts go on down past the board to the roof
/// ([`gate_legs`]). Flag [`GATE_LAMP`] hangs a paper lantern from the beam. Its origin is
/// the middle of the board's top, and the line is made fast [`GATE_IN`] in from the outer
/// end, `p.size.y` up.
pub fn zip_gate(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, up, wide) = (s.x.max(1.2), s.y.clamp(1.8, 3.0), s.z.clamp(0.8, 2.0));
    let half = len * 0.5;
    let leg = ((p.flags >> 8) & 0xff) as f32 * 0.1;
    let gate = half - GATE_IN;
    // The board: planks out over the eave, none quite the colour or the length of the next,
    // battens for the feet.
    let planks = (wide / 0.27).round().max(3.0) as usize;
    let each = wide / planks as f32;
    for k in 0..planks {
        let z = (k as f32 + 0.5) * each - wide * 0.5;
        let grey = b.rng.range(0.95, 1.4);
        b.tinted(Vec3::new(grey * 1.03, grey, grey * 0.95));
        let (in_a, in_b) = (b.rng.range(0.0, 0.12), b.rng.range(0.0, 0.08));
        b.cube_r(
            Mat::Deck,
            Vec3::new(len - in_a - in_b, 0.045, each - 0.014),
            Vec3::new((in_a - in_b) * 0.5, -0.0225, z),
            Quat::from_rotation_y(b.rng.s() * 0.005),
        );
    }
    for x in [-half + 0.45, gate - 0.45] {
        b.vary(0.14);
        b.cube_r(
            Mat::Deck,
            Vec3::new(0.05, 0.026, wide - 0.1),
            Vec3::new(x, 0.012, 0.0),
            Quat::from_rotation_y(b.rng.s() * 0.03),
        );
    }
    b.plain();
    b.solid(
        Mat::Deck,
        Vec3::new(len, 0.1, wide),
        Vec3::new(0.0, -0.05, 0.0),
        Quat::IDENTITY,
    );
    // The timbers it lies on, one on the slates and one from post to post.
    for x in [-half + 0.2, gate] {
        b.vary(0.06);
        b.bevel(
            Mat::Lacquer,
            Vec3::new(0.13, 0.12, wide + 0.46),
            Vec3::new(x, -0.105, 0.0),
            Quat::from_rotation_y(b.rng.s() * 0.02),
        );
    }
    // The gate: two posts from the slates to over the line, a beam across them with its ends
    // proud, red caps, a brace back down to the board at either hand.
    let side = wide * 0.5 + 0.13;
    let head = up + 0.34;
    for e in [-1.0f32, 1.0] {
        let z = e * side;
        b.vary(0.05);
        b.bevel(
            Mat::Lacquer,
            Vec3::new(0.13, head + leg.max(0.2), 0.13),
            Vec3::new(gate, (head - leg.max(0.2)) * 0.5, z),
            Quat::IDENTITY,
        );
        b.vary(0.05);
        b.rod(
            Mat::Lacquer,
            Vec3::new(gate - 0.05, up * 0.72, z),
            Vec3::new(-half + 0.2, -0.08, z),
            0.036,
            6,
        );
        b.plain();
        b.bevel(
            Mat::LacquerRed,
            Vec3::new(0.17, 0.09, 0.17),
            Vec3::new(gate, head + 0.045, z),
            Quat::IDENTITY,
        );
        // Rope wound where the beam crosses the post.
        for k in 0..4 {
            b.add(
                Mat::Rope,
                &torus(0.105, 0.017, 10),
                Vec3::new(gate, up - 0.03 - 0.036 * k as f32, z),
                Quat::IDENTITY,
            );
        }
        b.solid(
            Mat::Lacquer,
            Vec3::new(0.14, head + leg, 0.14),
            Vec3::new(gate, (head - leg) * 0.5, z),
            Quat::IDENTITY,
        );
        // A strip of red cloth at either end of the beam, washed out by the sun and slit up the
        // middle by the wind: from three roofs off it says that a line starts or ends here.
        let drop = b.rng.range(0.55, 0.85);
        let slit = b.rng.range(0.25, 0.5);
        let faded = b.rng.range(0.42, 0.6);
        b.tinted(Vec3::new(faded, faded * 1.1, faded * 1.1));
        let hung = Quat::from_rotation_y(FRAC_PI_2 + b.rng.s() * 0.3);
        for (hand, tail) in [(-1.0f32, 1.0), (1.0, b.rng.range(0.72, 0.95))] {
            let mut half = [
                Vec2::new(0.0, 0.0),
                Vec2::new(0.0, -drop * (1.0 - slit)),
                Vec2::new(0.035 * hand, -drop * tail),
                Vec2::new(0.105 * hand, -drop * tail * 0.93),
                Vec2::new(0.095 * hand, 0.0),
            ];
            if hand < 0.0 {
                half.reverse();
            }
            b.prism(
                Mat::AwningRed,
                &half,
                0.012,
                Vec3::new(gate, up + 0.07, e * (side + 0.24)),
                hung * Quat::from_rotation_x(0.05 + b.rng.s() * 0.1),
            );
        }
    }
    if leg > 0.9 {
        // Long legs are tied across.
        b.rod(
            Mat::Lacquer,
            Vec3::new(gate, -0.2, -side),
            Vec3::new(gate, -leg + 0.15, side),
            0.026,
            5,
        );
    }
    b.vary(0.05);
    b.bevel(
        Mat::Lacquer,
        Vec3::new(0.15, 0.16, side * 2.0 + 0.62),
        Vec3::new(gate, up + 0.14, 0.0),
        Quat::IDENTITY,
    );
    b.plain();
    // The iron strap round the beam and the eye the line is spliced to.
    b.cube(
        Mat::Iron,
        Vec3::new(0.17, 0.18, 0.07),
        Vec3::new(gate, up + 0.14, 0.0),
    );
    b.add(
        Mat::Iron,
        &torus(0.06, 0.016, 10),
        Vec3::new(gate, up, 0.0),
        Quat::from_rotation_z(FRAC_PI_2),
    );
    if p.flags & GATE_LAMP != 0 {
        let at = Vec3::new(gate, up - 0.32, side - 0.24);
        b.rod(
            Mat::Iron,
            at + Vec3::Y * 0.38,
            at + Vec3::Y * 0.17,
            0.006,
            4,
        );
        b.add(
            Mat::Paper,
            &engine_render::mesh::uv_sphere(0.15, 10),
            at,
            Quat::IDENTITY,
        );
        for cap in [-0.16f32, 0.16] {
            b.add(
                Mat::LacquerRed,
                &cylinder(0.07, 0.07, 0.05, 8),
                at + Vec3::Y * cap,
                Quat::IDENTITY,
            );
        }
    }
}

/// A ladder fixed to a wall behind it (−z): two rails on stand-offs, rungs every 0.3 m, the
/// rails carried a step above the top to hold on to (`p.size.y` = height).
pub fn ladder(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h) = (s.x.max(0.3), s.y.max(1.0));
    for e in [-1.0f32, 1.0] {
        let x = e * w * 0.5;
        b.vary(0.05);
        b.bevel(
            Mat::Lacquer,
            Vec3::new(0.06, h + 0.95, 0.07),
            Vec3::new(x, (h + 0.95) * 0.5, 0.0),
            Quat::IDENTITY,
        );
        b.plain();
        b.cube(
            Mat::LacquerRed,
            Vec3::new(0.07, 0.1, 0.08),
            Vec3::new(x, h + 0.93, 0.0),
        );
        let n = ((h / 1.5).ceil() as usize).max(1);
        for i in 0..=n {
            let y = 0.2 + (h - 0.3) * i as f32 / n as f32;
            b.rod(
                Mat::Iron,
                Vec3::new(x, y, 0.0),
                Vec3::new(x, y, -0.2),
                0.012,
                5,
            );
        }
    }
    let mut y = 0.3;
    while y < h + 0.05 {
        b.vary(0.1);
        b.rod(
            Mat::Deck,
            Vec3::new(-w * 0.5, y, 0.0),
            Vec3::new(w * 0.5, y, 0.0),
            0.02,
            6,
        );
        y += 0.3;
    }
    b.plain();
}

/// A cargo net hung from a beam down a wall behind it (−z): a way up anywhere a ladder
/// would look too tidy (`p.size` = [width, height, -]).
pub fn net(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h) = (s.x.max(0.9), s.y.max(1.5));
    let half = w * 0.5;
    b.bevel(
        Mat::Lacquer,
        Vec3::new(w + 0.5, 0.14, 0.14),
        Vec3::new(0.0, h + 0.05, -0.02),
        Quat::IDENTITY,
    );
    for e in [-1.0f32, 1.0] {
        b.cube(
            Mat::LacquerRed,
            Vec3::new(0.06, 0.16, 0.16),
            Vec3::new(e * (half + 0.2), h + 0.05, -0.02),
        );
    }
    let cols = (w / 0.3).round() as usize;
    let rows = (h / 0.3).round() as usize;
    // The net bellies out a little toward the bottom.
    let z_at = |y: f32| 0.06 + 0.1 * (1.0 - y / h) * (y / h) * 4.0;
    for i in 0..=cols {
        let x = -half + w * i as f32 / cols as f32;
        let mut prev = Vec3::new(x, h, z_at(h));
        for r in (0..rows).rev() {
            let y = h * r as f32 / rows as f32 + 0.12;
            let q = Vec3::new(x + b.rng.s() * 0.015, y, z_at(y));
            b.rod(Mat::Rope, prev, q, 0.012, 4);
            prev = q;
        }
    }
    for r in 0..rows {
        let y = h * r as f32 / rows as f32 + 0.12;
        b.rope(
            Mat::Rope,
            Vec3::new(-half, y, z_at(y)),
            Vec3::new(half, y, z_at(y)),
            0.03,
            0.012,
        );
    }
    // Lead weights along the foot.
    for i in 0..=cols / 2 {
        let x = -half + w * (i * 2) as f32 / cols as f32;
        b.ball(Mat::Lead, 0.035, Vec3::new(x, 0.08, z_at(0.1)), 6);
    }
}

/// A mooring pile standing out of the water (`p.size.y` above it): a tarred post with algae
/// at the water line, a red band, an iron cap flat enough to land on, and a coil of line.
/// A row of them a few meters apart is a way across a channel.
pub fn pile(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (r, h) = (s.x * 0.5, s.y.max(0.4));
    b.vary(0.08);
    b.post(
        Mat::Lacquer,
        r + 0.03,
        r,
        h + 2.6,
        Vec3::new(0.0, -2.6, 0.0),
        10,
    );
    b.vary(0.12);
    b.add(
        Mat::Algae,
        &cylinder(r + 0.04, r + 0.025, 0.34, 10),
        Vec3::new(0.0, 0.02, 0.0),
        Quat::IDENTITY,
    );
    b.plain();
    b.post(
        Mat::LacquerRed,
        r + 0.012,
        r + 0.012,
        0.12,
        Vec3::new(0.0, h - 0.3, 0.0),
        10,
    );
    b.add(
        Mat::Iron,
        &cylinder(r + 0.02, r + 0.02, 0.05, 10),
        Vec3::new(0.0, h - 0.025, 0.0),
        Quat::IDENTITY,
    );
    if p.seed.is_multiple_of(2) {
        for j in 0..3 {
            b.add(
                Mat::Rope,
                &torus(r + 0.035, 0.022, 12),
                Vec3::new(0.0, h - 0.5 - j as f32 * 0.045, 0.0),
                Quat::IDENTITY,
            );
        }
    }
    b.add(
        Mat::Iron,
        &torus(0.08, 0.014, 10),
        Vec3::new(0.0, h * 0.5, r + 0.07),
        Quat::from_rotation_x(FRAC_PI_2) * Quat::from_rotation_z(FRAC_PI_2),
    );
    b.solid(
        Mat::Lacquer,
        Vec3::new(r * 2.0, h + 1.0, r * 2.0),
        Vec3::new(0.0, (h - 1.0) * 0.5, 0.0),
        Quat::IDENTITY,
    );
}

/// The Chainyards' jib crane: a braced lacquered post on a stone drum, a jib out along +x
/// wide enough to run along, a counterweight behind, a king post with iron stays, a red
/// chain and hook from the jib's end, rungs up the post and a winch at the foot
/// (`p.size` = [reach, height, -]).
pub fn crane(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (reach, h) = (s.x.max(3.0), s.y.max(4.0));
    let back = (reach * 0.3).clamp(1.2, 2.6);
    b.vary(0.06);
    b.add(
        Mat::Ashlar,
        &cylinder(0.95, 0.9, 0.6, 12),
        Vec3::new(0.0, 0.3, 0.0),
        Quat::IDENTITY,
    );
    b.plain();
    b.add(
        Mat::Iron,
        &torus(0.6, 0.05, 20),
        Vec3::new(0.0, 0.62, 0.0),
        Quat::IDENTITY,
    );
    b.solid(
        Mat::Stone,
        Vec3::new(1.7, 0.6, 1.7),
        Vec3::new(0.0, 0.3, 0.0),
        Quat::IDENTITY,
    );
    // The post, banded red, with four feet.
    b.vary(0.04);
    b.bevel(
        Mat::Lacquer,
        Vec3::new(0.4, h, 0.4),
        Vec3::new(0.0, h * 0.5 + 0.3, 0.0),
        Quat::IDENTITY,
    );
    b.plain();
    b.solid(
        Mat::Lacquer,
        Vec3::new(0.4, h, 0.4),
        Vec3::new(0.0, h * 0.5 + 0.3, 0.0),
        Quat::IDENTITY,
    );
    for y in [1.6, h * 0.5, h - 0.9] {
        b.cube(
            Mat::LacquerRed,
            Vec3::new(0.43, 0.12, 0.43),
            Vec3::new(0.0, y, 0.0),
        );
    }
    for (dx, dz) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        b.beam(
            Mat::Lacquer,
            Vec3::new(dx * 0.75, 0.62, dz * 0.75),
            Vec3::new(dx * 0.18, 1.9, dz * 0.18),
            0.14,
            0.14,
        );
    }
    // The jib: its top face is at y = jib.
    let jib = h;
    let (x0, x1) = (-back, reach);
    b.vary(0.04);
    b.bevel(
        Mat::Lacquer,
        Vec3::new(x1 - x0, 0.3, 0.3),
        Vec3::new((x0 + x1) * 0.5, jib - 0.15, 0.0),
        Quat::IDENTITY,
    );
    b.plain();
    b.solid(
        Mat::Lacquer,
        Vec3::new(x1 - x0, 0.3, 0.3),
        Vec3::new((x0 + x1) * 0.5, jib - 0.15, 0.0),
        Quat::IDENTITY,
    );
    for x in [x0 + 0.12, x1 - 0.12, reach * 0.5] {
        b.cube(
            Mat::LacquerRed,
            Vec3::new(0.14, 0.32, 0.32),
            Vec3::new(x, jib - 0.15, 0.0),
        );
    }
    // A knee under the jib and a king post over it, with iron stays to both ends.
    b.beam(
        Mat::Lacquer,
        Vec3::new(0.15, jib - 2.4, 0.0),
        Vec3::new(reach * 0.42, jib - 0.3, 0.0),
        0.18,
        0.18,
    );
    let king = jib + (reach * 0.3).clamp(1.2, 2.4);
    b.bevel(
        Mat::Lacquer,
        Vec3::new(0.2, king - jib, 0.2),
        Vec3::new(0.0, (king + jib) * 0.5, 0.0),
        Quat::IDENTITY,
    );
    b.ball(Mat::Brass, 0.1, Vec3::new(0.0, king + 0.08, 0.0), 8);
    for x in [x0 + 0.15, x1 - 0.2] {
        for z in [-0.11f32, 0.11] {
            b.rod(
                Mat::Iron,
                Vec3::new(0.0, king - 0.1, z),
                Vec3::new(x, jib + 0.02, z),
                0.012,
                5,
            );
        }
    }
    // The counterweight: stone blocks strapped under the jib's tail.
    for k in 0..2 {
        b.vary(0.08);
        b.bevel(
            Mat::Ashlar,
            Vec3::new(0.7, 0.42, 0.6),
            Vec3::new(x0 + 0.45, jib - 0.54 - k as f32 * 0.44, 0.0),
            Quat::IDENTITY,
        );
    }
    b.plain();
    for z in [-0.2f32, 0.2] {
        b.cube(
            Mat::Iron,
            Vec3::new(0.05, 1.25, 0.03),
            Vec3::new(x0 + 0.45, jib - 0.6, z * 1.55),
        );
    }
    // The fall: a sheave at the jib's end, a red chain, a hook, perhaps a crate on it.
    let tip = Vec3::new(x1 - 0.25, jib - 0.42, 0.0);
    b.add(
        Mat::Iron,
        &cylinder(0.16, 0.16, 0.06, 14),
        tip,
        Quat::from_rotation_x(FRAC_PI_2),
    );
    b.cube(Mat::Iron, Vec3::new(0.08, 0.36, 0.12), tip + Vec3::Y * 0.12);
    let drop = (h * 0.55).min(h - 1.4);
    let hook = tip - Vec3::Y * drop;
    chain(b, Mat::ChainRed, tip - Vec3::Y * 0.16, hook, 0.16);
    b.add(
        Mat::Iron,
        &torus(0.11, 0.028, 12),
        hook - Vec3::Y * 0.12,
        Quat::from_rotation_x(FRAC_PI_2),
    );
    if p.flags & LOADED != 0 {
        let c = hook - Vec3::Y * 0.95;
        for (dx, dz) in [(1.0f32, 1.0f32), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
            b.rod(
                Mat::Rope,
                hook - Vec3::Y * 0.2,
                c + Vec3::new(dx * 0.38, 0.36, dz * 0.38),
                0.012,
                4,
            );
        }
        b.vary(0.1);
        b.bevel(
            Mat::Planks,
            Vec3::new(0.8, 0.7, 0.8),
            c,
            Quat::from_rotation_y(0.3),
        );
        b.plain();
    }
    // The winch at the foot: a drum of rope between cheeks, a crank, and the fall up the post.
    b.at(Vec3::new(0.0, 0.95, 0.42), Quat::IDENTITY, |b| {
        for e in [-1.0f32, 1.0] {
            b.cube(
                Mat::Lacquer,
                Vec3::new(0.06, 0.5, 0.4),
                Vec3::new(e * 0.33, 0.0, 0.0),
            );
        }
        b.add(
            Mat::Rope,
            &cylinder(0.14, 0.14, 0.56, 12),
            Vec3::ZERO,
            Quat::from_rotation_z(FRAC_PI_2),
        );
        b.rod(
            Mat::Iron,
            Vec3::new(0.36, 0.0, 0.0),
            Vec3::new(0.5, 0.0, 0.0),
            0.016,
            6,
        );
        b.rod(
            Mat::Iron,
            Vec3::new(0.5, 0.0, 0.0),
            Vec3::new(0.5, -0.22, 0.0),
            0.016,
            6,
        );
        b.rod(
            Mat::LacquerRed,
            Vec3::new(0.5, -0.22, 0.0),
            Vec3::new(0.66, -0.22, 0.0),
            0.022,
            6,
        );
    });
    // Rungs up the −z face of the post.
    let mut y = 1.1;
    while y < jib - 0.4 {
        b.rod(
            Mat::Iron,
            Vec3::new(-0.16, y, -0.25),
            Vec3::new(0.16, y, -0.25),
            0.014,
            5,
        );
        for e in [-1.0f32, 1.0] {
            b.rod(
                Mat::Iron,
                Vec3::new(e * 0.16, y, -0.25),
                Vec3::new(e * 0.16, y, -0.19),
                0.014,
                5,
            );
        }
        y += 0.3;
    }
}
