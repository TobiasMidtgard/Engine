//! A long gallery out over the street along a floor of a house, and the stair outside that
//! goes up to it: heavy timber on braces, a railing somebody has mended, a roof on its posts
//! where the house has room for one, and what people keep there.
//!
//! The gallery's origin is the foot of the wall it hangs on, the middle of its length; the
//! wall is behind it (-z) and its boards are `size.y` up. The stair's origin is the foot of
//! the wall it runs along, the middle of its run.

use std::f32::consts::{FRAC_PI_2, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::torus;

use super::home::cask_body;
use super::roofs::{deck, lay, slope_frame};
use super::water::storm_lantern;
use super::{hung, props};
use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;
use crate::pattern::Art;

/// A roof of its own on its posts.
pub const ROOFED: u32 = 1;
/// It runs on past the wall's left end (-x) or its right one by [`LANDING`], open at the back
/// there: where an outside stair comes up.
pub const LANDING_LEFT: u32 = 2;
pub const LANDING_RIGHT: u32 = 4;
/// The wall under it stands back by [`BACK`]: its floor stands out over the one below.
pub const JETTY: u32 = 8;
/// The bay with a door onto it, counted from the left and from one (0: none), is in the flags
/// from this bit on.
pub const DOOR_AT: u32 = 8;
/// Flag of the stair: it goes up toward -x.
pub const MIRROR: u32 = 1;

/// How far a landing runs on, and how wide the stair to it is, meters.
pub const LANDING: f32 = 1.0;
const BACK: f32 = 0.32;
/// How high the railing is, and the underside of the beam that carries the roof.
const RAIL: f32 = 0.98;
const BEAM: f32 = 2.06;

/// Old oak that has stood in the rain and gone grey: paler and less red than a beam indoors,
/// every piece of it by itself.
fn oak(b: &mut Builder) {
    // (What takes the red and the yellow out of [`Mat::Beam`]'s brown.)
    let grey = Vec3::new(1.0, 1.36, 1.72);
    let t = b.rng.range(0.72, 1.22);
    let warm = b.rng.s() * 0.09;
    b.tinted(grey * Vec3::new(1.0 + warm, 1.0, 1.0 - warm) * t);
}

/// Boards of the same, walked on every day.
fn planks(b: &mut Builder) {
    let grey = Vec3::new(0.86, 1.18, 1.75);
    let t = b.rng.range(0.34, 0.6);
    let warm = b.rng.s() * 0.09;
    b.tinted(grey * Vec3::new(1.0 + warm, 1.0, 1.0 - warm) * t);
}

pub fn long_gallery(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, high, out) = (s.x.max(1.6), s.y.max(1.8), s.z.clamp(0.7, 1.8));
    b.at(Vec3::Y * high, Quat::IDENTITY, |b| {
        let g = Gallery::new(p, len, high, out);
        g.under(b);
        g.boards(b);
        g.railing(b);
        if p.flags & ROOFED != 0 {
            g.roof(p, b);
        }
        let door = (p.flags >> DOOR_AT) & 15;
        if door > 0 && door <= g.bays {
            g.door(b, door - 1);
        }
        g.kept_here(b, door);
    });
    b.plain();
}

struct Gallery {
    half: f32,
    high: f32,
    out: f32,
    bays: u32,
    flags: u32,
    /// Its two ends, landings and all.
    ends: [f32; 2],
    /// Where its posts stand along its edge.
    posts: Vec<f32>,
    kind: u32,
    roll: u32,
}

impl Gallery {
    fn new(p: &KitPiece, len: f32, high: f32, out: f32) -> Self {
        let half = len * 0.5;
        let bays = (len / 1.9).round().max(1.0) as u32;
        let on = |flag: u32| {
            if p.flags & flag != 0 { LANDING } else { 0.0 }
        };
        let ends = [-half - on(LANDING_LEFT), half + on(LANDING_RIGHT)];
        let mut posts: Vec<f32> = (0..=bays)
            .map(|i| -half + 0.07 + (len - 0.14) * i as f32 / bays as f32)
            .collect();
        if ends[0] < -half {
            posts.insert(0, ends[0] + 0.07);
        }
        if ends[1] > half {
            posts.push(ends[1] - 0.07);
        }
        Self {
            half,
            high,
            out,
            bays,
            flags: p.flags,
            ends,
            posts,
            kind: p.seed % 3,
            roll: p.seed / 3,
        }
    }

    /// Whether a post along the edge has wall behind it, or stands on a landing.
    fn walled(&self, x: f32) -> bool {
        x.abs() < self.half
    }

    /// Braces out of the wall, the beam they carry and the joists on that.
    fn under(&self, b: &mut Builder) {
        let (d, [x0, x1]) = (self.out, self.ends);
        let edge = d - 0.17;
        let foot = if self.flags & JETTY != 0 { -BACK } else { 0.0 };
        for &x in &self.posts {
            if self.walled(x) {
                oak(b);
                b.bevel(
                    Mat::Beam,
                    Vec3::new(0.14, 1.15, 0.1),
                    Vec3::new(x, -0.76, foot + 0.05),
                    Quat::IDENTITY,
                );
                oak(b);
                b.beam(
                    Mat::Beam,
                    Vec3::new(x, -1.16, foot + 0.06),
                    Vec3::new(x, -0.3, edge - 0.03),
                    0.12,
                    0.11,
                );
                continue;
            }
            // Under a landing there is no wall to brace against: posts, down to the ground.
            for z in [0.12, edge] {
                oak(b);
                b.bevel(
                    Mat::Beam,
                    Vec3::new(0.15, self.high - 0.17, 0.15),
                    Vec3::new(x, -(self.high + 0.17) * 0.5, z),
                    Quat::IDENTITY,
                );
                b.solid(
                    Mat::Beam,
                    Vec3::new(0.15, self.high, 0.15),
                    Vec3::new(x, -self.high * 0.5, z),
                    Quat::IDENTITY,
                );
            }
            let inward = -x.signum();
            oak(b);
            b.beam(
                Mat::Beam,
                Vec3::new(x, -0.95, edge),
                Vec3::new(x + inward * 0.55, -0.32, edge),
                0.09,
                0.09,
            );
        }
        oak(b);
        b.beam(
            Mat::Beam,
            Vec3::new(x0 - 0.09, -0.26 + b.rng.s() * 0.012, edge),
            Vec3::new(x1 + 0.09, -0.26 + b.rng.s() * 0.012, edge),
            0.19,
            0.15,
        );
        let n = ((x1 - x0) / 0.62).round().max(2.0) as usize;
        for i in 0..=n {
            let x = x0 + 0.06 + (x1 - x0 - 0.12) * i as f32 / n as f32;
            // (Sawn off where the saw happened to be.)
            let end = d + b.rng.range(0.03, 0.11);
            oak(b);
            b.beam(
                Mat::Beam,
                Vec3::new(x, -0.105, -0.05),
                Vec3::new(x, -0.105, end),
                0.13,
                0.085,
            );
        }
        b.plain();
    }

    /// The walk: boards along it, joined where a joist is, none quite like the next.
    fn boards(&self, b: &mut Builder) {
        let (d, [x0, x1]) = (self.out, self.ends);
        let rows = (d / 0.19).round().max(3.0) as usize;
        let wide = (d + 0.03) / rows as f32;
        for r in 0..rows {
            let z = wide * (r as f32 + 0.5);
            let cut = x0 + (x1 - x0) * b.rng.range(0.3, 0.7);
            for (from, to) in [(x0 - 0.03 * b.rng.f(), cut), (cut, x1 + 0.03 * b.rng.f())] {
                planks(b);
                b.cube(
                    Mat::Planks,
                    Vec3::new(to - from - 0.008, 0.04, wide - b.rng.range(0.006, 0.02)),
                    Vec3::new((from + to) * 0.5, -0.02 + b.rng.s() * 0.003, z),
                );
            }
        }
        b.plain();
        b.solid(
            Mat::Planks,
            Vec3::new(x1 - x0, 0.14, d),
            Vec3::new((x0 + x1) * 0.5, -0.07, d * 0.5),
            Quat::IDENTITY,
        );
    }

    fn railing(&self, b: &mut Builder) {
        let edge = self.out - 0.08;
        let roofed = self.flags & ROOFED != 0;
        for &x in &self.posts {
            let tall = if roofed && self.walled(x) {
                BEAM
            } else {
                RAIL + 0.1
            };
            let lean = Quat::from_rotation_z(b.rng.s() * 0.008);
            oak(b);
            b.bevel(
                Mat::Beam,
                Vec3::new(0.12, tall + 0.2, 0.12),
                Vec3::new(x, (tall - 0.2) * 0.5, edge),
                lean,
            );
            if tall < BEAM {
                oak(b);
                b.bevel(
                    Mat::Beam,
                    Vec3::new(0.165, 0.05, 0.165),
                    Vec3::new(x, tall + 0.02, edge),
                    lean,
                );
            }
        }
        for pair in self.posts.windows(2) {
            self.panel(
                b,
                Vec3::new(pair[0] + 0.06, 0.0, edge),
                Vec3::new(pair[1] - 0.06, 0.0, edge),
            );
        }
        // Back to the wall at either end.
        for x in [self.ends[0] + 0.07, self.ends[1] - 0.07] {
            let from = if self.walled(x) { 0.05 } else { 0.16 };
            self.panel(b, Vec3::new(x, 0.0, from), Vec3::new(x, 0.0, edge - 0.06));
            if !self.walled(x) {
                oak(b);
                b.bevel(
                    Mat::Beam,
                    Vec3::new(0.11, RAIL + 0.1, 0.11),
                    Vec3::new(x, (RAIL + 0.1) * 0.5, 0.12),
                    Quat::IDENTITY,
                );
            }
        }
        b.plain();
    }

    /// One field of the railing, from post to post.
    fn panel(&self, b: &mut Builder, from: Vec3, to: Vec3) {
        let along = to - from;
        let span = along.length();
        if span < 0.2 {
            return;
        }
        let way = along / span;
        let turn = Quat::from_rotation_arc(Vec3::X, way);
        let up = |y: f32| Vec3::Y * y;
        let (a, e) = (b.rng.s() * 0.012, b.rng.s() * 0.012);
        oak(b);
        b.beam(
            Mat::Beam,
            from + up(RAIL + a),
            to + up(RAIL + e),
            0.055,
            0.105,
        );
        oak(b);
        b.beam(
            Mat::Beam,
            from + up(0.13 + a),
            to + up(0.13 + e),
            0.06,
            0.06,
        );
        match self.kind {
            // Boards on edge, one of them gone here and there.
            0 => {
                let n = (span / 0.165).round().max(1.0) as usize;
                for i in 0..n {
                    let at = from + way * (span * (i as f32 + 0.5) / n as f32);
                    if b.rng.f() < 0.045 {
                        continue;
                    }
                    let lean = Quat::from_axis_angle(way.cross(Vec3::Y), b.rng.s() * 0.02);
                    oak(b);
                    b.cube_r(
                        Mat::Beam,
                        Vec3::new(b.rng.range(0.055, 0.075), 0.8, 0.032),
                        at + up(0.55),
                        lean * turn,
                    );
                }
            }
            // Rails split from a pole.
            1 => {
                for y in [0.4, 0.68] {
                    oak(b);
                    b.beam(
                        Mat::Beam,
                        from + up(y + b.rng.s() * 0.03),
                        to + up(y + b.rng.s() * 0.03),
                        0.06,
                        0.045,
                    );
                }
            }
            // Crossed braces.
            _ => {
                let fields = (span / 1.0).round().max(1.0) as usize;
                let wide = span / fields as f32;
                for i in 0..fields {
                    let left = from + way * (wide * i as f32 + 0.02);
                    let right = from + way * (wide * (i + 1) as f32 - 0.02);
                    let side = way.cross(Vec3::Y) * 0.016;
                    oak(b);
                    b.beam(
                        Mat::Beam,
                        left + up(0.16) + side,
                        right + up(0.95) + side,
                        0.06,
                        0.032,
                    );
                    oak(b);
                    b.beam(
                        Mat::Beam,
                        left + up(0.95) - side,
                        right + up(0.16) - side,
                        0.06,
                        0.032,
                    );
                    if i > 0 {
                        oak(b);
                        b.cube(Mat::Beam, Vec3::new(0.06, 0.8, 0.06), left + up(0.55));
                    }
                }
            }
        }
        b.solid(
            Mat::Beam,
            Vec3::new(span, RAIL, 0.09),
            (from + to) * 0.5 + up(RAIL * 0.5),
            turn,
        );
    }

    /// The beam on its posts, and a slope of roof from the wall out over it.
    fn roof(&self, p: &KitPiece, b: &mut Builder) {
        let edge = self.out - 0.08;
        let (half, y) = (self.half, BEAM + 0.075);
        oak(b);
        b.beam(
            Mat::Beam,
            Vec3::new(-half - 0.08, y + b.rng.s() * 0.015, edge),
            Vec3::new(half + 0.08, y + b.rng.s() * 0.015, edge),
            0.15,
            0.13,
        );
        for &x in self.posts.iter().filter(|x| self.walled(**x)) {
            for s in [-1.0f32, 1.0] {
                if (x + s * 0.4).abs() > half {
                    continue;
                }
                oak(b);
                b.beam(
                    Mat::Beam,
                    Vec3::new(x + s * 0.04, BEAM - 0.4, edge),
                    Vec3::new(x + s * 0.38, BEAM + 0.01, edge),
                    0.07,
                    0.07,
                );
            }
        }
        // (Its top is under the floor above, which may stand out over it.)
        let (top, over) = (2.56, 0.3);
        let front = y + 0.12;
        let pitch = ((top - front) / edge).atan();
        let eave = Vec3::new(0.0, front - over * pitch.tan(), edge + over);
        let (at, rot) = slope_frame(eave, 0.0, pitch);
        let up = (edge + over + 0.04) / pitch.cos();
        let wide = half + 0.12;
        b.at(at, rot, |b| {
            deck(b, up, &|_| (-wide, wide), true, false);
            lay(b, p.cover, up, &|_| (-wide, wide));
        });
        b.plain();
    }

    /// The middle of a bay.
    fn mid(&self, bay: u32) -> f32 {
        let wide = self.half * 2.0 / self.bays as f32;
        -self.half + wide * (bay as f32 + 0.5)
    }

    /// A door of boards in the wall behind it.
    fn door(&self, b: &mut Builder, bay: u32) {
        let (x, wide, tall) = (self.mid(bay), 0.9f32, 1.92f32);
        for s in [-1.0f32, 1.0] {
            oak(b);
            b.bevel(
                Mat::Beam,
                Vec3::new(0.12, tall + 0.1, 0.17),
                Vec3::new(x + s * (wide * 0.5 + 0.05), (tall + 0.1) * 0.5, 0.075),
                Quat::IDENTITY,
            );
        }
        oak(b);
        b.bevel(
            Mat::Beam,
            Vec3::new(wide + 0.36, 0.14, 0.2),
            Vec3::new(x, tall + 0.1, 0.08),
            Quat::IDENTITY,
        );
        oak(b);
        b.cube(
            Mat::Beam,
            Vec3::new(wide + 0.1, 0.05, 0.2),
            Vec3::new(x, 0.025, 0.09),
        );
        for i in 0..5 {
            planks(b);
            b.cube(
                Mat::Planks,
                Vec3::new(wide / 5.0 - 0.006, tall - 0.04, 0.05),
                Vec3::new(
                    x + wide * ((i as f32 + 0.5) / 5.0 - 0.5),
                    tall * 0.5 + 0.02,
                    0.085,
                ),
            );
        }
        b.plain();
        for y in [0.42, 1.52] {
            b.cube(
                Mat::Iron,
                Vec3::new(0.62, 0.045, 0.012),
                Vec3::new(x - 0.12, y, 0.115),
            );
        }
        b.add(
            Mat::Iron,
            &torus(0.045, 0.008, 12),
            Vec3::new(x + wide * 0.36, 0.98, 0.125),
            Quat::from_rotation_x(FRAC_PI_2),
        );
    }

    /// What people keep out here, bay by bay, the way to the door left free.
    fn kept_here(&self, b: &mut Builder, door: u32) {
        let roofed = self.flags & ROOFED != 0;
        let edge = self.out - 0.08;
        for bay in 0..self.bays {
            let x = self.mid(bay);
            let half = self.half / self.bays as f32 - 0.12;
            match (self.roll + bay * 2) % 6 {
                // Washing: under the beam, or over the rail.
                0 | 3 if roofed => {
                    hung::line_of_washing(b, Vec3::new(x, 1.92, edge - 0.02), half);
                }
                0 | 3 => cloth_over(b, Vec3::new(x + 0.2, RAIL + 0.035, edge), half),
                1 => trough(b, Vec3::new(x, 0.62, edge + 0.13), half.min(0.55)),
                2 => {
                    // A net thrown over the rail to dry.
                    let at = Vec3::new(x, RAIL - 2.02, edge);
                    b.at(at, Quat::IDENTITY, |b| hung::net(b, half * 0.9));
                }
                4 if bay + 1 != door => {
                    let at = Vec3::new(x - half * 0.5, 0.0, 0.42);
                    b.at(at, Quat::from_rotation_y(b.rng.range(0.0, TAU)), |b| {
                        cask_body(b, 0.24, 0.66, 12);
                    });
                    b.plain();
                    hung::flower_pot(b, Vec3::new(x + half * 0.45, 0.0, edge - 0.22), 1.5);
                }
                4 | 5 => {
                    for k in [-0.62f32, 0.7] {
                        let at = Vec3::new(x + half * k, 0.0, edge - 0.2);
                        hung::flower_pot(b, at, b.rng.range(1.3, 1.7));
                    }
                }
                _ => {}
            }
            b.plain();
        }
        if self.roll.is_multiple_of(2) {
            let x = self.posts[self.posts.len() / 2] + 0.45;
            let y = if roofed { BEAM } else { -0.35 };
            storm_lantern(b, Vec3::new(x.min(self.half - 0.3), y, edge - 0.1));
        }
        if self.roll % 3 == 1 {
            let at = Vec3::new(self.half - 0.36, 0.0, 0.3);
            props::sack(b, at, Quat::from_rotation_y(0.7), None);
        }
    }
}

/// A box of flowers hung outside a railing, its middle at `at`.
fn trough(b: &mut Builder, at: Vec3, half: f32) {
    planks(b);
    b.bevel(
        Mat::Planks,
        Vec3::new(half * 2.0, 0.19, 0.2),
        at,
        Quat::IDENTITY,
    );
    b.tinted(Vec3::new(0.2, 0.15, 0.11));
    b.cube(
        Mat::Planks,
        Vec3::new(half * 2.0 - 0.05, 0.02, 0.15),
        at + Vec3::Y * 0.09,
    );
    let n = (half * 2.0 / 0.15).round() as usize;
    let kind = b.rng.pick(3) as u8;
    for i in 0..n {
        let x = half * 2.0 * ((i as f32 + 0.5) / n as f32 - 0.5);
        let turn =
            Quat::from_rotation_y(b.rng.s() * 0.9) * Quat::from_rotation_x(b.rng.range(-0.1, 0.5));
        let size = Vec2::new(0.32, 0.28) * b.rng.range(0.85, 1.15);
        let shade = b.rng.range(0.8, 1.15);
        let kind = if b.rng.f() < 0.25 {
            (kind + 1) % 3
        } else {
            kind
        };
        b.card(
            Art::Posy(kind),
            at + Vec3::new(x, 0.2, b.rng.range(-0.03, 0.06)),
            turn,
            size,
            shade,
        );
    }
}

/// A blanket airing over a rail, its fold at `at`.
fn cloth_over(b: &mut Builder, at: Vec3, half: f32) {
    let wide = half.min(0.55);
    let dye = [
        Vec3::new(0.36, 0.13, 0.09),
        Vec3::new(0.16, 0.22, 0.28),
        Vec3::new(0.42, 0.36, 0.26),
        Vec3::new(0.22, 0.24, 0.14),
    ][b.rng.pick(4)];
    let (front, back) = (b.rng.range(0.5, 0.75), 0.35);
    let k = b.rng.range(0.0, TAU);
    let over = |u: f32, v: f32| {
        // (Down the outside, over the rail, down the inside.)
        let s = v * (front + back + 0.16) - front;
        let (y, z) = if s < 0.0 {
            (s, 0.066)
        } else if s < 0.16 {
            (
                0.012 * (s / 0.16 * std::f32::consts::PI).sin(),
                0.066 - s * 0.82,
            )
        } else {
            (0.16 - s, -0.066)
        };
        let loose = (-s / front).max(0.0);
        let fold = 0.024 * (u * 13.0 + k).sin() * loose + 0.03 * loose;
        // (Thrown over, not laid: it hangs lower at one end, and narrower at its hem.)
        let low = 0.09 * (u - 0.5) * (k - 3.0).signum() * loose;
        let narrow = 1.0 - 0.06 * loose;
        at + Vec3::new((u - 0.5) * wide * 2.0 * narrow, y - low, z + fold)
    };
    b.tinted(dye);
    b.add(
        Mat::Linen,
        &super::landmarks::cloth(14, 10, &over, &|_, v| {
            // (Woven with stripes across either end.)
            let end = v.min(1.0 - v);
            Vec3::splat(
                if (0.09..0.13).contains(&end) || (0.18..0.29).contains(&end) {
                    1.9
                } else {
                    1.0
                },
            )
        }),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    b.plain();
}

/// A stair up the outside of a wall: open treads between two strings, a railing on the side of
/// the street (`p.size` = [run, rise, width]).
pub fn outside_stair(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (run, rise, wide) = (s.x.max(1.0), s.y.max(0.6), s.z.max(0.6));
    let up = if p.flags & MIRROR != 0 { -1.0 } else { 1.0 };
    let steps = (rise / 0.2).round().max(2.0) as usize;
    let (tread, riser) = (run / steps as f32, rise / steps as f32);
    let x_of = |t: f32| up * (t - 0.5) * run;
    let (inner, outer) = (0.09, wide - 0.05);
    for z in [inner, outer] {
        oak(b);
        b.beam(
            Mat::Beam,
            Vec3::new(x_of(-0.01), -0.06, z),
            Vec3::new(x_of(0.985), rise - 0.2, z),
            0.25,
            0.065,
        );
    }
    for i in 0..steps {
        let (t, y) = ((i as f32 + 0.5) / steps as f32, riser * (i + 1) as f32);
        // (Worn, and one of them newer than the rest.)
        planks(b);
        b.bevel(
            Mat::Planks,
            Vec3::new(tread + 0.045, 0.045, wide - 0.05),
            Vec3::new(x_of(t), y - 0.0225, wide * 0.5 + 0.02),
            Quat::from_rotation_x(b.rng.s() * 0.008),
        );
        b.solid(
            Mat::Planks,
            Vec3::new(tread + 0.01, riser, wide),
            Vec3::new(x_of(t), y - riser * 0.5, wide * 0.5),
            Quat::IDENTITY,
        );
    }
    // What holds it up in the middle and at its head.
    for (t, brace) in [(0.52f32, false), (0.97, true)] {
        let head = rise * t - 0.2;
        for z in [inner + 0.02, outer - 0.02] {
            oak(b);
            b.bevel(
                Mat::Beam,
                Vec3::new(0.13, head, 0.13),
                Vec3::new(x_of(t), head * 0.5, z),
                Quat::IDENTITY,
            );
        }
        if brace {
            oak(b);
            b.beam(
                Mat::Beam,
                Vec3::new(x_of(t), 0.35, outer),
                Vec3::new(x_of(0.55), rise * 0.5 - 0.2, outer),
                0.08,
                0.06,
            );
        }
    }
    // The railing: posts on the outer string, a hand rail, one or two under it.
    let on = |t: f32, h: f32| Vec3::new(x_of(t), rise * t + h, outer);
    for t in [0.02f32, 0.35, 0.68, 0.98] {
        oak(b);
        let foot = on(t, -0.12);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.09, 1.16, 0.09),
            foot + Vec3::Y * 0.58,
            Quat::from_rotation_z(b.rng.s() * 0.012),
        );
    }
    for (h, w) in [(0.98, 0.09), (0.55, 0.045)] {
        oak(b);
        b.beam(Mat::Beam, on(-0.02, h), on(1.0, h), 0.05, w);
    }
    let slope = Quat::from_rotation_z(up * (rise / run).atan());
    b.solid(
        Mat::Beam,
        Vec3::new(run.hypot(rise), 0.7, 0.07),
        on(0.5, 0.6),
        slope,
    );
    // Nobody ever goes round the back of it but to put something there.
    if p.seed.is_multiple_of(2) {
        b.at(Vec3::new(x_of(0.8), 0.0, wide * 0.5), Quat::IDENTITY, |b| {
            cask_body(b, 0.29, 0.8, 14);
        });
    } else {
        for k in 0..2 {
            let at = Vec3::new(x_of(0.72 + 0.16 * k as f32), 0.0, wide * 0.5);
            props::sack(b, at, Quat::from_rotation_y(k as f32 * 2.0), None);
        }
    }
    b.plain();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cover, Style};

    #[test]
    fn it_stays_on_its_wall_and_can_be_walked() {
        for seed in 0..18 {
            for flags in [
                0,
                ROOFED,
                LANDING_LEFT | JETTY,
                ROOFED | LANDING_RIGHT | (2 << DOOR_AT),
            ] {
                for len in [3.6, 5.5, 7.4] {
                    let p = KitPiece::new("long_gallery", Style::Timber)
                        .cover(Cover::Slate)
                        .sized([len, 2.86, 1.05])
                        .seed(seed)
                        .flags(flags);
                    let mut b = Builder::new(p.seed);
                    long_gallery(&p, &mut b);
                    let n = b.triangles();
                    assert!((700..11_000).contains(&n), "{seed} {flags} {len}: {n}");
                    // The walk is there from end to end, level with the floor behind it.
                    let walk = b
                        .solids
                        .iter()
                        .find(|s| {
                            s.half.x * 2.0 >= len && s.half.y < 0.1 && s.rot.is_near_identity()
                        })
                        .expect("a walk");
                    assert!((walk.center.y + walk.half.y - 2.86).abs() < 1e-3);
                    for s in &b.solids {
                        assert!(s.center.z - s.half.z > -0.2, "{seed}: into the wall");
                    }
                }
            }
        }
    }

    #[test]
    fn its_stair_goes_up_a_step_at_a_time() {
        for flags in [0, MIRROR] {
            let p = KitPiece::new("outside_stair", Style::Timber)
                .sized([3.0, 2.86, 1.0])
                .flags(flags);
            let mut b = Builder::new(1);
            outside_stair(&p, &mut b);
            let mut tops: Vec<(f32, f32)> = b
                .solids
                .iter()
                .filter(|s| s.half.z > 0.4)
                .map(|s| (s.center.x, s.center.y + s.half.y))
                .collect();
            tops.sort_by(|a, b| a.1.total_cmp(&b.1));
            assert!((tops[tops.len() - 1].1 - 2.86).abs() < 1e-3);
            for pair in tops.windows(2) {
                let (over, up) = (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1);
                assert!(up > 0.1 && up < 0.24, "a step of {up}");
                assert_eq!(over > 0.0, flags == 0);
            }
        }
    }
}
