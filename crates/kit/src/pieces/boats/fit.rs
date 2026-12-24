//! What goes onto a hull: cabins with lit windows, a mast and its furled sail, nets, cargo
//! under a tarpaulin, lamps. Every one is a part by itself; [`super`] puts boats together
//! from them.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::{cylinder, torus, uv_sphere};
use engine_render::{Mesh, Vertex};

use super::hull::swept;
use crate::build::Builder;
use crate::mats::{Mat, Wood};
use crate::pattern::Art;
use crate::pieces::home::{cushion, lathe};
use crate::pieces::hung::{cord, flower_pot};
use crate::pieces::landmarks::{cloth, outside};

/// An opening in a cabin's wall: where its middle is along it, how wide it is, and from what
/// height to what height.
#[derive(Debug, Clone, Copy)]
pub struct Hole {
    pub x: f32,
    pub wide: f32,
    pub low: f32,
    pub high: f32,
    pub door: bool,
}

/// What a cabin looks like.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    /// Its boards and what its door, shutters and window frames are painted.
    pub wood: Vec3,
    pub paint: Vec3,
    /// Windows shine by themselves (Vantress), or only when somebody lights a candle.
    pub lit: bool,
    pub shutters: bool,
    pub flowers: bool,
}

/// A wall of upright boards `wide` and `high`, facing +z of the current frame, its foot in
/// the middle of its length at the origin.
fn boarded(b: &mut Builder, wide: f32, high: f32, holes: &[Hole], look: &Look) {
    b.tinted(look.wood * 0.35);
    b.cube(
        Mat::Boards,
        Vec3::new(wide, high, 0.04),
        Vec3::new(0.0, high * 0.5, -0.045),
    );
    let n = (wide / 0.19).round().max(2.0) as usize;
    let step = wide / n as f32;
    for i in 0..n {
        let x = (i as f32 + 0.5) * step - wide * 0.5;
        let hole = holes
            .iter()
            .find(|h| (x - h.x).abs() < h.wide * 0.5 + step * 0.35);
        let tone = look.wood * b.rng.range(0.74, 1.2);
        let runs = match hole {
            Some(h) => [(0.0, h.low), (h.high, high)],
            None => [(0.0, high), (0.0, 0.0)],
        };
        for (lo, hi) in runs {
            if hi - lo < 0.04 {
                continue;
            }
            b.tinted(tone);
            b.cube(
                Mat::Boards,
                Vec3::new(step - 0.008, hi - lo, 0.028),
                Vec3::new(x, (lo + hi) * 0.5, b.rng.s() * 0.003),
            );
        }
    }
    for h in holes {
        if h.door {
            door(b, h, look);
        } else {
            window(b, h, look);
        }
    }
    b.plain();
}

fn frame(b: &mut Builder, h: &Hole, tint: Vec3) {
    let mid = (h.low + h.high) * 0.5;
    let tall = h.high - h.low;
    b.tinted(tint);
    for s in [-1.0f32, 1.0] {
        b.cube(
            Mat::Boards,
            Vec3::new(0.065, tall + 0.1, 0.06),
            Vec3::new(h.x + s * (h.wide * 0.5 + 0.01), mid, 0.02),
        );
    }
    b.bevel(
        Mat::Boards,
        Vec3::new(h.wide + 0.16, 0.07, 0.075),
        Vec3::new(h.x, h.high + 0.025, 0.025),
        Quat::IDENTITY,
    );
}

fn pane(b: &mut Builder, at: Vec3, size: Vec2, lit: bool) {
    b.plain();
    if lit {
        b.cube(Mat::LitWindow, size.extend(0.012), at);
        return;
    }
    b.cube(Mat::Glass, size.extend(0.01), at);
    b.sheet(Art::Evening(0), at - Vec3::Z * 0.015, size);
}

fn window(b: &mut Builder, h: &Hole, look: &Look) {
    let (mid, tall) = ((h.low + h.high) * 0.5, h.high - h.low);
    pane(
        b,
        Vec3::new(h.x, mid, 0.0),
        Vec2::new(h.wide, tall),
        look.lit,
    );
    let trim = look.paint * 0.9;
    frame(b, h, trim);
    // Glazing bars, two panes across and two high.
    b.tinted(trim);
    b.cube(
        Mat::Boards,
        Vec3::new(0.03, tall, 0.025),
        Vec3::new(h.x, mid, 0.012),
    );
    b.cube(
        Mat::Boards,
        Vec3::new(h.wide, 0.028, 0.025),
        Vec3::new(h.x, mid + tall * 0.12, 0.012),
    );
    b.tinted(look.wood * 1.1);
    b.bevel(
        Mat::Boards,
        Vec3::new(h.wide + 0.2, 0.05, 0.13),
        Vec3::new(h.x, h.low - 0.03, 0.05),
        Quat::IDENTITY,
    );
    if look.shutters {
        let leaf = (h.wide * 0.52).min(0.36);
        for s in [-1.0f32, 1.0] {
            let ajar = b.rng.range(0.05, 0.4);
            let hinge = Vec3::new(h.x + s * (h.wide * 0.5 + 0.045), mid, 0.045);
            b.at(hinge, Quat::from_rotation_y(-s * ajar), |b| {
                for (i, x) in [0.25f32, 0.75].into_iter().enumerate() {
                    b.tinted(look.paint * (0.86 + 0.16 * i as f32));
                    b.cube(
                        Mat::Boards,
                        Vec3::new(leaf * 0.5 - 0.006, tall + 0.03, 0.022),
                        Vec3::new(s * leaf * x, 0.0, 0.0),
                    );
                }
                b.tinted(look.paint * 0.7);
                for y in [-0.3f32, 0.3] {
                    b.cube(
                        Mat::Boards,
                        Vec3::new(leaf - 0.03, 0.05, 0.02),
                        Vec3::new(s * leaf * 0.5, tall * y, 0.02),
                    );
                }
            });
        }
    }
    if look.flowers && b.rng.f() < 0.6 {
        let y = h.low - 0.04;
        b.tinted(look.wood * 0.8);
        b.bevel(
            Mat::Boards,
            Vec3::new(h.wide, 0.14, 0.17),
            Vec3::new(h.x, y - 0.05, 0.15),
            Quat::IDENTITY,
        );
        let n = (h.wide / 0.2) as usize;
        for i in 0..n {
            let x = h.x + (i as f32 - (n - 1) as f32 * 0.5) * 0.2;
            let art = Art::Posy(b.rng.pick(3) as u8);
            let turn = Quat::from_rotation_y(b.rng.s() * 0.7);
            let light = b.rng.range(0.85, 1.15);
            b.card(
                art,
                Vec3::new(x, y + 0.13, 0.17),
                turn,
                Vec2::new(0.3, 0.27),
                light,
            );
        }
        b.plain();
    }
}

fn door(b: &mut Builder, h: &Hole, look: &Look) {
    let (mid, tall) = ((h.low + h.high) * 0.5, h.high - h.low);
    let n = (h.wide / 0.16).round().max(3.0) as usize;
    let light = [h.low + tall * 0.62, h.low + tall * 0.86];
    for i in 0..n {
        let x = h.x + ((i as f32 + 0.5) / n as f32 - 0.5) * h.wide;
        b.tinted(look.paint * b.rng.range(0.8, 1.1));
        let inner = i > 0 && i + 1 < n;
        for (lo, hi) in if inner {
            [(h.low, light[0]), (light[1], h.high)]
        } else {
            [(h.low, h.high), (0.0, 0.0)]
        } {
            if hi > lo {
                b.cube(
                    Mat::Boards,
                    Vec3::new(h.wide / n as f32 - 0.006, hi - lo, 0.03),
                    Vec3::new(x, (lo + hi) * 0.5, 0.0),
                );
            }
        }
    }
    let inner = h.wide * (n - 2) as f32 / n as f32;
    pane(
        b,
        Vec3::new(h.x, (light[0] + light[1]) * 0.5, -0.004),
        Vec2::new(inner, light[1] - light[0]),
        look.lit,
    );
    frame(b, h, look.wood * 0.8);
    b.tinted(look.paint * 0.62);
    for y in [0.14f32, 0.52] {
        b.cube(
            Mat::Boards,
            Vec3::new(h.wide - 0.04, 0.09, 0.025),
            Vec3::new(h.x, h.low + tall * y, 0.024),
        );
    }
    b.tinted(Vec3::splat(1.2));
    b.add(
        Mat::Iron,
        &torus(0.045, 0.009, 10),
        Vec3::new(h.x + h.wide * 0.34, mid, 0.04),
        Quat::from_rotation_x(FRAC_PI_2),
    );
    b.plain();
}

/// A cabin: its walls, from the inside of `x[0]` to `x[1]` along the boat, `wide` across,
/// `high` at its eaves, standing at `y`.
#[derive(Debug, Clone, Copy)]
pub struct Cabin {
    pub x: [f32; 2],
    pub y: f32,
    pub wide: f32,
    pub high: f32,
    /// How much higher its roof is in the middle, and how far that stands out all round.
    pub crown: f32,
    pub eaves: f32,
    /// A roof of tarred cloth, not of boards.
    pub cloth: bool,
}

impl Cabin {
    pub fn mid(&self) -> f32 {
        (self.x[0] + self.x[1]) * 0.5
    }

    pub fn long(&self) -> f32 {
        self.x[1] - self.x[0]
    }

    /// The top of its roof at `z` across.
    pub fn top(&self, z: f32) -> f32 {
        let u = z / (self.wide * 0.5 + self.eaves);
        self.y + self.high + 0.05 + self.crown * (1.0 - u * u)
    }
}

/// Builds `c`: `sides` are the holes of its two long walls, `ends` of the one that looks aft
/// and the one that looks ahead.
pub fn cabin(b: &mut Builder, c: &Cabin, look: &Look, sides: [&[Hole]; 2], ends: [&[Hole]; 2]) {
    let (mid, long) = (c.mid(), c.long());
    for (k, turn) in [(0usize, PI), (1, 0.0)] {
        let z = if k == 0 { -0.5 } else { 0.5 } * c.wide;
        b.at(Vec3::new(mid, c.y, z), Quat::from_rotation_y(turn), |b| {
            boarded(b, long, c.high, sides[k], look)
        });
    }
    for (k, turn) in [(0usize, -FRAC_PI_2), (1, FRAC_PI_2)] {
        b.at(
            Vec3::new(c.x[k], c.y, 0.0),
            Quat::from_rotation_y(turn),
            |b| {
                boarded(b, c.wide, c.high, ends[k], look);
                // The gable under the round of the roof.
                b.tinted(look.wood * 0.8);
                let arc: Vec<Vec2> = (0..=8)
                    .map(|i| {
                        let z = (0.5 - i as f32 / 8.0) * c.wide;
                        Vec2::new(z, c.top(z) - c.y - c.high - 0.01)
                    })
                    .collect();
                let mut poly = vec![
                    Vec2::new(-c.wide * 0.5, -0.03),
                    Vec2::new(c.wide * 0.5, -0.03),
                ];
                poly.extend(arc);
                b.prism(
                    Mat::Boards,
                    &poly,
                    0.05,
                    Vec3::new(0.0, c.high, -0.01),
                    Quat::IDENTITY,
                );
            },
        );
    }
    for x in c.x {
        for s in [-0.5f32, 0.5] {
            b.tinted(look.wood * b.rng.range(0.6, 0.85));
            b.bevel(
                Mat::Boards,
                Vec3::new(0.1, c.high, 0.1),
                Vec3::new(x, c.y + c.high * 0.5, s * c.wide),
                Quat::IDENTITY,
            );
        }
    }
    b.solid(
        Mat::Boards,
        Vec3::new(long + 0.1, c.high + c.crown * 0.7, c.wide + 0.1),
        Vec3::new(mid, c.y + (c.high + c.crown * 0.7) * 0.5, 0.0),
        Quat::IDENTITY,
    );
    roof(b, c, look);
}

fn roof(b: &mut Builder, c: &Cabin, look: &Look) {
    let (long, half) = (c.long() + c.eaves * 2.0, c.wide * 0.5 + c.eaves);
    let mid = c.mid();
    if c.cloth {
        let k = b.rng.range(0.0, TAU);
        let over = |u: f32, v: f32| {
            let z = (v * 2.0 - 1.0) * half;
            let drip = 0.05 * ease_in((v - 0.5).abs() * 2.0);
            let lump = 0.006 * (u * 23.0 + k).sin() * (v * 17.0 - k).sin();
            Vec3::new(mid + (u - 0.5) * long, c.top(z) - drip + lump, z)
        };
        let shade = |u: f32, v: f32| {
            let patch = 0.5 + 0.5 * (u * 7.0 + k).sin() * (v * 6.0 + k * 0.7).sin();
            let seam = if ((u * 4.0).fract() - 0.5).abs() > 0.47 {
                0.6
            } else {
                1.0
            };
            Vec3::splat((0.75 + 0.5 * patch) * seam)
        };
        // Sailcloth under tar.
        b.tinted(Vec3::new(0.085, 0.08, 0.078));
        b.add(
            Mat::Canvas,
            &cloth(16, 10, &over, &shade),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
    } else {
        let n = (half * 2.0 / 0.17).round() as usize;
        for i in 0..n {
            let z = ((i as f32 + 0.5) / n as f32 * 2.0 - 1.0) * half;
            let slope = (c.top(z + 0.05) - c.top(z - 0.05)) / 0.1;
            // (Tarred long ago, gone grey, moss on the side away from the sun.)
            let mossy = z < -half * 0.2 && b.rng.f() < 0.45;
            let tone = b.rng.range(0.5, 0.95);
            b.tinted(if mossy {
                Vec3::new(0.62, 0.8, 0.42) * tone
            } else {
                look.wood * 0.8 * tone
            });
            let cut = b.rng.range(-0.02, 0.03);
            b.cube_r(
                Mat::Boards,
                Vec3::new(long + cut, 0.035, half * 2.0 / n as f32 + 0.012),
                Vec3::new(mid, c.top(z), z),
                Quat::from_rotation_x(-slope.atan()),
            );
        }
    }
    // Bargeboards round both ends, and a batten along each eaves.
    for e in [-1.0f32, 1.0] {
        let line: Vec<Vec3> = (0..=8)
            .map(|i| {
                let z = (i as f32 / 4.0 - 1.0) * half;
                Vec3::new(mid + e * long * 0.5, c.top(z) - 0.03, z)
            })
            .collect();
        b.tinted(look.paint * 0.8);
        swept(b, Mat::Sawn(Wood::Boards), &line, 0.035, 0.1);
        b.tinted(look.wood * 0.75);
        b.bevel(
            Mat::Boards,
            Vec3::new(long, 0.07, 0.05),
            Vec3::new(mid, c.top(half) - 0.03, e * (half - 0.02)),
            Quat::IDENTITY,
        );
    }
    b.plain();
}

fn ease_in(u: f32) -> f32 {
    ((u - 0.8) / 0.2).clamp(0.0, 1.0).powi(2)
}

/// A stovepipe through a roof at `foot`, `h` high, with a cowl on it.
pub fn stovepipe(b: &mut Builder, foot: Vec3, h: f32) {
    b.tinted(Vec3::splat(0.55));
    let lean = Vec3::new(b.rng.s() * 0.03, 0.0, b.rng.s() * 0.03);
    b.rod(
        Mat::Iron,
        foot - Vec3::Y * 0.1,
        foot + Vec3::Y * h + lean,
        0.065,
        10,
    );
    b.add(
        Mat::Iron,
        &cylinder(0.13, 0.1, 0.05, 10),
        foot + Vec3::Y * 0.03,
        Quat::IDENTITY,
    );
    let top = foot + Vec3::Y * h + lean;
    b.add(
        Mat::Iron,
        &cylinder(0.14, 0.02, 0.1, 10),
        top + Vec3::Y * 0.13,
        Quat::IDENTITY,
    );
    for k in 0..3 {
        let a = TAU * k as f32 / 3.0;
        let out = Vec3::new(a.cos(), 0.0, a.sin()) * 0.06;
        b.rod(
            Mat::Iron,
            top + out,
            top + out * 1.5 + Vec3::Y * 0.1,
            0.007,
            4,
        );
    }
    // Soot and rust.
    b.tinted(Vec3::new(0.32, 0.2, 0.14));
    b.add(
        Mat::Iron,
        &cylinder(0.071, 0.071, 0.12, 10),
        foot + lean * 0.6 + Vec3::Y * h * 0.6,
        Quat::IDENTITY,
    );
    b.plain();
}

/// A sail furled along its spar from `a` to `c`: a long uneven roll of cloth, lashed on every
/// two feet, hanging a little under the wood.
pub fn furled(b: &mut Builder, a: Vec3, c: Vec3, r: f32, dye: Vec3) {
    let way = (c - a).normalize_or(Vec3::X);
    let long = (c - a).length();
    let side = way.cross(Vec3::Y).normalize_or(Vec3::Z);
    let up = side.cross(way);
    let k = b.rng.range(0.0, TAU);
    let n = (long / 0.16).round().max(8.0) as usize;
    let ties = (long / 0.62).round().max(2.0);
    let roll = |u: f32, v: f32| {
        let tied = (u * ties * PI).sin().abs().powf(0.5);
        let ends = (u * (1.0 - u) * 9.0).clamp(0.0, 1.0).powf(0.6);
        let fat = r * ends * (0.62 + 0.38 * tied) * (1.0 + 0.14 * (u * 19.0 + k).sin());
        let ang = v * TAU;
        let fold = 1.0 + 0.1 * (ang * 5.0 + u * 14.0 + k).sin() * tied;
        a + way * (long * u) - up * (r * 0.75)
            + side * (ang.cos() * fat * fold * 0.85)
            + up * (ang.sin() * fat * fold)
    };
    let shade = |u: f32, v: f32| {
        let fold = 0.82 + 0.18 * (v * TAU * 5.0 + u * 14.0 + k).sin();
        let damp = 0.75 + 0.25 * (v * TAU).sin();
        Vec3::splat(fold * damp)
    };
    b.tinted(dye);
    b.add(
        Mat::Canvas,
        &outside(cloth(n, 11, &roll, &shade)),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    for i in 0..=ties as usize {
        let u = (i as f32 / ties).clamp(0.015, 0.985);
        let mid = a + way * (long * u) - up * (r * 0.62);
        let ring: Vec<Vec3> = (0..=9)
            .map(|k| {
                let (sin, cos) = (k as f32 / 9.0 * TAU).sin_cos();
                mid + (side * cos + up * sin) * r * 0.72
            })
            .collect();
        cord(b, &ring, 0.014);
    }
    b.plain();
}

/// A net hung over a line from `a` to `c`, down `deep` on both sides of it.
pub fn net_over(b: &mut Builder, a: Vec3, c: Vec3, deep: f32) {
    let long = (c - a).length();
    let cols = ((long / 0.23) as usize).max(4);
    const ROWS: usize = 6;
    let k = b.rng.range(0.0, TAU);
    let side = (c - a).cross(Vec3::Y).normalize_or(Vec3::Z);
    for s in [-1.0f32, 1.0] {
        let far = deep * if s < 0.0 { 0.8 } else { 1.0 };
        let knot = |i: usize, r: usize| {
            let (u, t) = (i as f32 / cols as f32, r as f32 / ROWS as f32);
            let low = far * (1.0 + 0.16 * (u * 5.0 + k * s).sin());
            let draw = 1.0 - 0.12 * t;
            a.lerp(c, 0.5 + (u - 0.5) * draw)
                + side * s * (0.04 + 0.16 * t + 0.05 * t * (u * 11.0 + k).sin())
                - Vec3::Y * (low * t)
        };
        for r in 0..=ROWS {
            let row: Vec<Vec3> = (0..=cols).map(|i| knot(i, r)).collect();
            cord(b, &row, if r == ROWS { 0.012 } else { 0.0055 });
        }
        for i in 0..=cols {
            let fall: Vec<Vec3> = (0..=ROWS).map(|r| knot(i, r)).collect();
            cord(b, &fall, 0.0055);
            if i % 3 == 1 {
                floats(b, knot(i, ROWS));
            }
        }
    }
    b.plain();
}

fn floats(b: &mut Builder, at: Vec3) {
    let paint = [
        Vec3::new(0.42, 0.09, 0.06),
        Vec3::new(0.66, 0.6, 0.48),
        Vec3::new(0.62, 0.4, 0.1),
    ][b.rng.pick(3)];
    b.tinted(paint);
    b.add(Mat::Linen, &uv_sphere(0.042, 6), at, Quat::IDENTITY);
}

/// A net in a heap, its floats on top.
pub fn net_heap(b: &mut Builder, at: Vec3, r: f32) {
    let k = b.rng.range(0.0, TAU);
    b.tinted(Vec3::new(0.2, 0.16, 0.12));
    b.add(
        Mat::Rope,
        &cushion(Vec3::new(r * 1.9, r * 0.95, r * 1.7), 0.1, 0.05, k, 8),
        at + Vec3::Y * r * 0.1,
        Quat::from_rotation_y(k),
    );
    // Loose turns of it over the heap.
    for i in 0..9 {
        let a = i as f32 * 0.7 + k;
        let turn: Vec<Vec3> = (0..=10)
            .map(|j| {
                let u = j as f32 / 10.0 * 2.0 - 1.0;
                let bend = 0.28 * (u * 4.0 + i as f32).sin() + (i as f32 - 4.0) * 0.12;
                let (x, z) = (u * 0.95, bend);
                let h = (1.0 - (x * x + z * z).min(1.0)).sqrt();
                at + Quat::from_rotation_y(a) * Vec3::new(x * r, 0.0, z * r)
                    + Vec3::Y * (r * (0.1 + 0.52 * h) + 0.012)
            })
            .collect();
        cord(b, &turn, 0.013);
    }
    for i in 0..6 {
        let a = k + i as f32 * 1.1;
        floats(
            b,
            at + Vec3::new(a.cos() * r * 0.55, r * 0.52, a.sin() * r * 0.5),
        );
    }
    b.plain();
}

/// Reed or hay heaped high over a hold, `size` = along, high, across, roped down.
pub fn hay(b: &mut Builder, at: Vec3, size: Vec3) {
    let k = b.rng.range(0.0, TAU);
    let over = |u: f32, v: f32| {
        let (x, z) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
        let flat = (1.0 - x.powi(4)).max(0.0).powf(0.42) * (1.0 - z.powi(4)).max(0.0).powf(0.45);
        let lumps = 0.1 * (x * 4.3 + k).sin() * (z * 3.1 + k * 0.6).cos()
            + 0.05 * (x * 13.0 - k + z * 5.0).sin()
            + 0.035 * (x * 29.0 + z * 21.0 + k).sin();
        // It bulges out over the coaming.
        let bulge = 1.0 + 0.1 * (flat * 3.0).min(1.0) * (1.0 - flat);
        at + Vec3::new(
            x * size.x * 0.5 * bulge,
            size.y * flat * (0.94 + lumps),
            z * size.z * 0.5 * bulge,
        )
    };
    let shade = |u: f32, v: f32| {
        let low = (u * (1.0 - u) * v * (1.0 - v) * 24.0).clamp(0.0, 1.0);
        Vec3::splat(0.55 + 0.45 * low)
    };
    b.tinted(Vec3::new(0.72, 0.66, 0.55));
    b.add(
        Mat::Hay,
        &outside(cloth(24, 12, &over, &shade)),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    for i in 0..26 {
        let (u, v) = (b.rng.range(0.05, 0.95), b.rng.range(0.06, 0.94));
        let art = Art::Tuft(b.rng.pick(3) as u8);
        let turn = Quat::from_rotation_y(i as f32 * 1.3);
        let light = b.rng.range(0.55, 0.85);
        let up = Vec3::Y * 0.1;
        b.card(art, over(u, v) + up, turn, Vec2::new(0.5, 0.34), light);
    }
    b.tinted(Vec3::splat(0.8));
    for u in [0.2f32, 0.5, 0.8] {
        let line: Vec<Vec3> = (0..=12)
            .map(|i| over(u, i as f32 / 12.0) + Vec3::Y * 0.015)
            .collect();
        cord(b, &line, 0.018);
    }
    b.plain();
}

/// Full sacks lying in a heap, three layers at most: `size` = along, high, across.
pub fn sacks(b: &mut Builder, at: Vec3, size: Vec3) {
    let (long, wide, high) = (0.72f32, 0.46f32, 0.24f32);
    let layers = (size.y / (high * 0.82)) as usize;
    for h in 0..layers.max(1) {
        // Each layer turned across the one under it.
        let (sx, sz) = if h % 2 == 0 {
            (long, wide)
        } else {
            (wide, long)
        };
        let shrink = h as f32 * 0.5;
        let nx = ((size.x - shrink) / sx) as usize;
        let nz = ((size.z - shrink) / sz) as usize;
        for i in 0..nx {
            for j in 0..nz {
                if h > 0 && b.rng.f() < 0.16 * h as f32 {
                    continue;
                }
                let q = Vec3::new(
                    (i as f32 - (nx - 1) as f32 * 0.5) * sx + b.rng.s() * 0.04,
                    high * (0.46 + h as f32 * 0.8),
                    (j as f32 - (nz - 1) as f32 * 0.5) * sz + b.rng.s() * 0.03,
                );
                let turn = if h % 2 == 0 { 0.0 } else { FRAC_PI_2 };
                let turn = Quat::from_rotation_y(turn + b.rng.s() * 0.12)
                    * Quat::from_rotation_z(b.rng.s() * 0.09);
                // Jute, pale and dark.
                b.tinted(Vec3::new(0.4, 0.29, 0.16) * b.rng.range(0.72, 1.25));
                let bag = cushion(
                    Vec3::new(long * 1.04, high * 1.1, wide * 1.04),
                    0.08,
                    0.03,
                    b.rng.range(0.0, 9.0),
                    4,
                );
                b.add(Mat::Linen, &bag, at + q, turn);
            }
        }
    }
    b.plain();
}

/// A tarpaulin over a load: `size` = along, high, across, its middle on the floor at `at`,
/// lashed down with three ropes.
pub fn tarpaulin(b: &mut Builder, at: Vec3, size: Vec3, dye: Vec3) {
    let k = b.rng.range(0.0, TAU);
    let over = |u: f32, v: f32| {
        let (x, z) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
        // Boxes and bales push up from below; between them it sags.
        let flat = (1.0 - x.powi(6)).max(0.0).powf(0.5) * (1.0 - z.powi(6)).max(0.0).powf(0.5);
        let lumps =
            0.12 * (x * 5.0 + k).sin() * (z * 3.4 + k * 0.6).cos() + 0.06 * (x * 11.0 - k).sin();
        let rope = ((x * 1.5 + 0.5).rem_euclid(1.0) * 2.0 - 1.0).abs();
        let tied = 1.0 - 0.12 * rope.powi(8);
        let ruck = 0.018 * (x * 31.0 + z * 9.0 + k).sin();
        at + Vec3::new(
            x * size.x * 0.5,
            size.y * flat * (0.86 + lumps) * tied + ruck * flat,
            z * size.z * 0.5,
        )
    };
    let shade = |u: f32, v: f32| {
        let patch = 0.5 + 0.5 * (u * 9.0 + k).sin() * (v * 7.0 - k).sin();
        let seam = if ((v * 3.0).fract() - 0.5).abs() > 0.475 {
            0.7
        } else {
            1.0
        };
        Vec3::splat((0.72 + 0.34 * patch) * seam)
    };
    b.tinted(dye);
    b.add(
        Mat::Canvas,
        &outside(cloth(26, 12, &over, &shade)),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    for u in [1.0f32 / 6.0, 0.5, 5.0 / 6.0] {
        let line: Vec<Vec3> = (0..=12)
            .map(|i| over(u, i as f32 / 12.0) + Vec3::Y * 0.012)
            .collect();
        cord(b, &line, 0.016);
    }
    b.plain();
}

/// A cask among a cargo's many, standing on the current frame's origin: staves each its own
/// shade, four hoops, a sunk head (and one below, if it is `turned` over).
pub fn cask(b: &mut Builder, r: f32, h: f32, turned: bool) {
    const STAVES: usize = 11;
    const STEPS: usize = 4;
    let belly = |t: f32| r * (0.84 + 0.16 * (1.0 - (2.0 * t - 1.0).powi(2)));
    let mut mesh = Mesh::default();
    for i in 0..STAVES {
        let tone = b.rng.range(0.7, 1.12);
        let from = b.rng.f();
        let base = mesh.vertices.len() as u32;
        for k in 0..=STEPS {
            let t = k as f32 / STEPS as f32;
            for e in 0..2 {
                let a = TAU * (i + e) as f32 / STAVES as f32;
                let out = Vec3::new(a.cos(), 0.0, a.sin());
                let lean = 0.64 * r * (2.0 * t - 1.0) / h;
                let uv = Vec2::new(from + e as f32 * 0.3, from + t * h * 0.5);
                let at = out * belly(t) + Vec3::Y * (t * h);
                let mut v = Vertex::new(at, (out + Vec3::Y * lean).normalize(), uv);
                v.color = [tone, tone * 0.97, tone * 0.93, 1.0];
                mesh.vertices.push(v);
            }
        }
        for k in 0..STEPS as u32 {
            let q = base + k * 2;
            mesh.indices
                .extend_from_slice(&[q, q + 2, q + 1, q + 1, q + 2, q + 3]);
        }
    }
    let wood = Mat::Sawn(Wood::Planks);
    b.plain();
    b.add(wood, &mesh, Vec3::ZERO, Quat::IDENTITY);
    let rim = belly(0.0);
    let head = lathe(
        &[
            [rim, h],
            [rim - 0.022, h],
            [rim - 0.022, h - 0.035],
            [0.0, h - 0.035],
        ],
        STAVES as u32,
    );
    b.vary(0.15);
    b.add(wood, &head, Vec3::ZERO, Quat::IDENTITY);
    if turned {
        let over = Quat::from_rotation_x(PI);
        b.add(wood, &head, Vec3::Y * h, over);
    }
    for t in [0.06f32, 0.25, 0.75, 0.94] {
        let (t0, t1) = (t - 0.018 / h, t + 0.018 / h);
        b.vary(0.15);
        let hoop = lathe(
            &[[belly(t0) + 0.005, t0 * h], [belly(t1) + 0.005, t1 * h]],
            STAVES as u32,
        );
        b.add(Mat::Iron, &hoop, Vec3::ZERO, Quat::IDENTITY);
    }
    b.plain();
}

/// A line coiled down on the deck at `at`, `r` across its turns.
pub fn coil(b: &mut Builder, at: Vec3, r: f32) {
    let k = b.rng.range(0.0, TAU);
    // One long turn after another, each a little inside the one under it.
    let turns = 4;
    let line: Vec<Vec3> = (0..=turns * 11)
        .map(|i| {
            let t = i as f32 / 11.0;
            let (sin, cos) = (t * TAU + k).sin_cos();
            let wide = r - t * 0.012 + 0.008 * (t * 5.0 + k).sin();
            at + Vec3::new(cos * wide, 0.02 + t * 0.032, sin * wide)
        })
        .collect();
    b.vary(0.15);
    b.tint *= 0.85;
    let tint = b.tint;
    rope_of(b, Mat::Rope, &line, 0.019, tint);
    b.plain();
}

/// A thicker rope along `line`, five-sided.
fn rope_of(b: &mut Builder, mat: Mat, line: &[Vec3], r: f32, tint: Vec3) {
    let mut mesh = Mesh::default();
    let last = line.len() - 1;
    let mut along = 0.0;
    for (i, &p) in line.iter().enumerate() {
        let way = (line[(i + 1).min(last)] - line[i.saturating_sub(1)]).normalize_or(Vec3::X);
        let side = way.cross(Vec3::Y).normalize_or(Vec3::Z);
        let up = side.cross(way);
        along += p.distance(line[i.saturating_sub(1)]) / (r * 2.0 * crate::twine::LAY);
        for k in 0..=5 {
            let (sin, cos) = (k as f32 * TAU / 5.0).sin_cos();
            let n = side * cos + up * sin;
            mesh.vertices
                .push(Vertex::new(p + n * r, n, Vec2::new(k as f32 / 5.0, along)));
        }
        if i > 0 {
            let at = i as u32 * 6;
            for k in 0..5 {
                let (a, c) = (at + k, at + k + 1);
                mesh.indices.extend([a - 6, a, c - 6, a, c, c - 6]);
            }
        }
    }
    b.tinted(tint);
    let mat = if mat == Mat::Rope { Mat::Laid } else { mat };
    b.add(mat, &mesh, Vec3::ZERO, Quat::IDENTITY);
}

/// A round basket with its rim, its foot at `at`; `full` of fish or something else.
pub fn basket(b: &mut Builder, at: Vec3, r: f32, h: f32, fill: Option<(Mat, Vec3)>) {
    let shade = b.rng.range(0.6, 1.0);
    b.tinted(Vec3::new(1.0, 0.92, 0.8) * shade);
    let wall = lathe(&[[r * 0.76, 0.0], [r * 0.95, h * 0.6], [r, h]], 14);
    b.add(Mat::Wicker, &wall, at, Quat::IDENTITY);
    let rim: Vec<Vec3> = (0..=12)
        .map(|k| {
            let (sin, cos) = (k as f32 / 12.0 * TAU).sin_cos();
            at + Vec3::new(cos * r, h, sin * r)
        })
        .collect();
    let tint = b.tint;
    rope_of(b, Mat::Wicker, &rim, 0.02, tint);
    match fill {
        Some((mat, dye)) => {
            b.tinted(dye * b.rng.range(0.85, 1.1));
            let heap = lathe(
                &[
                    [r * 0.97, h - 0.04],
                    [r * 0.6, h + r * 0.2],
                    [0.0, h + r * 0.28],
                ],
                10,
            );
            b.add(mat, &heap, at, Quat::IDENTITY);
        }
        None => {
            b.tinted(Vec3::splat(0.2));
            b.add(
                Mat::Wicker,
                &cylinder(r * 0.93, r * 0.93, 0.004, 14),
                at + Vec3::Y * (h * 0.4),
                Quat::IDENTITY,
            );
        }
    }
    b.plain();
}

/// A mast from `foot`, `tall` high, stayed to `stays` with an iron band where they meet it.
pub fn mast(b: &mut Builder, foot: Vec3, tall: f32, stays: &[Vec3], wood: Vec3) {
    b.tinted(wood * 1.25);
    b.post(Mat::Boards, 0.085, 0.05, tall, foot, 10);
    let head = foot + Vec3::Y * (tall - 0.35);
    b.tinted(Vec3::splat(0.6));
    b.add(
        Mat::Iron,
        &cylinder(0.075, 0.072, 0.07, 10),
        head,
        Quat::IDENTITY,
    );
    for &to in stays {
        b.tinted(Vec3::new(0.32, 0.27, 0.22));
        b.rod(Mat::Rope, head, to, 0.013, 4);
        // The block or deadeye it is set up with.
        let low = to.lerp(head, 0.05);
        b.tinted(wood * 0.6);
        b.add(Mat::Boards, &uv_sphere(0.045, 6), low, Quat::IDENTITY);
    }
    b.tinted(wood * 0.8);
    b.ball(Mat::Boards, 0.06, foot + Vec3::Y * (tall + 0.03), 8);
    b.solid(
        Mat::Boards,
        Vec3::new(0.18, tall, 0.18),
        foot + Vec3::Y * tall * 0.5,
        Quat::IDENTITY,
    );
    b.plain();
}

/// A bed of herbs and flowers in a box of boards, `size` = along, high, across.
pub fn planter(b: &mut Builder, at: Vec3, size: Vec3, wood: Vec3) {
    for s in [-1.0f32, 1.0] {
        b.tinted(wood * b.rng.range(0.7, 1.05));
        b.cube(
            Mat::Boards,
            Vec3::new(size.x, size.y, 0.03),
            at + Vec3::new(0.0, size.y * 0.5, s * size.z * 0.5),
        );
        b.tinted(wood * b.rng.range(0.7, 1.05));
        b.cube(
            Mat::Boards,
            Vec3::new(0.03, size.y, size.z),
            at + Vec3::new(s * size.x * 0.5, size.y * 0.5, 0.0),
        );
    }
    b.tinted(Vec3::splat(0.5));
    b.cube(
        Mat::Soil,
        Vec3::new(size.x - 0.03, 0.04, size.z - 0.03),
        at + Vec3::Y * (size.y - 0.04),
    );
    let n = ((size.x / 0.24) as usize).max(1);
    for i in 0..n {
        let x = ((i as f32 + 0.5) / n as f32 - 0.5) * (size.x - 0.1);
        let turn = Quat::from_rotation_y(b.rng.range(0.0, TAU));
        let light = b.rng.range(0.8, 1.15);
        let big = b.rng.range(0.26, 0.4);
        let art = if b.rng.f() < 0.55 {
            Art::Posy(b.rng.pick(3) as u8)
        } else {
            Art::Bloom([0u8, 2, 5][b.rng.pick(3)])
        };
        for q in 0..2 {
            b.card(
                art,
                at + Vec3::new(x, size.y + big * 0.42, b.rng.s() * size.z * 0.2),
                turn * Quat::from_rotation_y(q as f32 * FRAC_PI_2),
                Vec2::new(big, big),
                light,
            );
        }
    }
    b.plain();
}

/// Two or three clay pots at `at`, along x.
pub fn pots(b: &mut Builder, at: Vec3, n: usize) {
    for i in 0..n {
        let big = b.rng.range(1.2, 1.9);
        flower_pot(
            b,
            at + Vec3::new(i as f32 * 0.32, 0.0, b.rng.s() * 0.06),
            big,
        );
    }
}
