//! Ways over Vantress's channels besides the rope bridge: a humpbacked timber bridge on piles
//! for the main routes (boats pass under its middle), a level pile walk for the long reaches
//! and a rope ferry where a channel is too wide for either.
//!
//! Each lies along x with its origin in the middle of the span, at the height of the decks
//! it joins; the water is [`WATER`] below that.

use std::f32::consts::{PI, TAU};

use engine_core::math::{Quat, Vec3};

use super::layers::rope_rail;
use super::water::{lantern_body, storm_lantern};
use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;

/// How far below a deck's top the water is, meters (a raft's deck is this thick).
pub const WATER: f32 = 0.6;
/// Pile bridge flag: paper lanterns hang at its four end posts.
pub const LANTERNS: u32 = 1;
/// Pile walk flag: no rail.
pub const NO_RAIL: u32 = 1;
/// Pile walk flag: a rail on both sides.
pub const BOTH_RAILS: u32 = 2;

/// The height of a span's walking surface over the decks it joins, `x` from its middle: level
/// where it meets them and at its top, `rise` high there.
pub fn hump(x: f32, len: f32, rise: f32) -> f32 {
    rise * 0.5 * (1.0 + (TAU * x / len).cos())
}

fn slope(x: f32, len: f32, rise: f32) -> f32 {
    -rise * PI / len * (TAU * x / len).sin()
}

/// The planks, the stringers under them, the pile bents down into the water and the
/// colliders to walk on, for a span `len` long and `w` wide that rises `rise`.
fn span(b: &mut Builder, len: f32, rise: f32, w: f32) {
    let half = len * 0.5;
    let y = |x: f32| hump(x, len, rise);
    // Planks across, no two quite alike, each lying on the curve.
    let n = ((len / 0.24).floor() as usize).max(2);
    for i in 0..n {
        let x = -half + 0.12 + (len - 0.24) * i as f32 / (n - 1) as f32;
        let rot = Quat::from_rotation_z(slope(x, len, rise).atan() + b.rng.s() * 0.012)
            * Quat::from_rotation_y(b.rng.s() * 0.02);
        b.vary(0.14);
        b.cube_r(
            Mat::Deck,
            Vec3::new(0.225, 0.05, w - 0.04 + b.rng.s() * 0.05),
            Vec3::new(x, y(x) - 0.025, 0.0),
            rot,
        );
    }
    b.plain();
    // Two stringers under the planks.
    let pieces = ((len / 1.6).ceil() as usize).max(2);
    for e in [-1.0f32, 1.0] {
        let z = e * (w * 0.5 - 0.3);
        for i in 0..pieces {
            let x0 = -half + len * i as f32 / pieces as f32;
            let x1 = -half + len * (i + 1) as f32 / pieces as f32;
            b.beam(
                Mat::Lacquer,
                Vec3::new(x0, y(x0) - 0.15, z),
                Vec3::new(x1, y(x1) - 0.15, z),
                0.2,
                0.13,
            );
        }
    }
    // Bents: two weathered piles, a cap beam across them and a brace, slimed at the water line.
    let bents = ((len / 3.4).round() as usize).max(2) - 1;
    for k in 1..=bents {
        let x = -half + len * k as f32 / (bents + 1) as f32;
        let top = y(x) - 0.3;
        let zp = w * 0.5 - 0.16;
        for e in [-1.0f32, 1.0] {
            let lean = Vec3::new(b.rng.s() * 0.07, 0.0, e * 0.12 + b.rng.s() * 0.05);
            let foot = Vec3::new(x, -WATER - 2.4, e * zp) + lean;
            let head = Vec3::new(x, top, e * zp);
            b.outdoors(false, 0.2);
            b.rod(Mat::Beam, foot, head, 0.12, 8);
            let wet = foot.lerp(head, (2.4 - 0.12) / (head.y - foot.y));
            b.plain();
            b.post(Mat::Algae, 0.135, 0.13, 0.3, wet, 8);
        }
        b.beam(
            Mat::Lacquer,
            Vec3::new(x, top + 0.08, -w * 0.5 - 0.12),
            Vec3::new(x, top + 0.08, w * 0.5 + 0.12),
            0.16,
            0.2,
        );
        if top + WATER > 1.0 {
            let (lo, hi) = (-WATER + 0.25, top - 0.15);
            b.beam(
                Mat::Boards,
                Vec3::new(x + 0.13, lo, -zp),
                Vec3::new(x + 0.13, hi, zp),
                0.05,
                0.14,
            );
            b.beam(
                Mat::Boards,
                Vec3::new(x - 0.13, lo, zp),
                Vec3::new(x - 0.13, hi, -zp),
                0.05,
                0.14,
            );
        }
    }
    // Walkable segments along the curve.
    let segs = ((len / 0.8).ceil() as usize).max(2);
    for i in 0..segs {
        let x0 = -half + len * i as f32 / segs as f32;
        let x1 = -half + len * (i + 1) as f32 / segs as f32;
        let (y0, y1) = (y(x0), y(x1));
        let l = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
        b.solid(
            Mat::Deck,
            Vec3::new(l + 0.02, 0.1, w),
            Vec3::new((x0 + x1) * 0.5, (y0 + y1) * 0.5 - 0.05, 0.0),
            Quat::from_rotation_z(((y1 - y0) / (x1 - x0)).atan()),
        );
    }
}

/// A humpbacked timber bridge on piles (`p.size` = [length, rise, width]): planks on
/// stringers, pile bents with braces, posts with a red top rail and a mid rail on both sides,
/// taller capped posts at its ends. The ends are at deck height and level, so it is walked on
/// to without a step; a skiff passes under its middle from a rise of about a meter.
pub fn pile_bridge(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, rise, w) = (s.x.max(3.0), s.y.max(0.0), s.z.max(1.0));
    let half = len * 0.5;
    span(b, len, rise, w);
    let y = |x: f32| hump(x, len, rise);
    let n = ((len / 1.4).round() as usize).max(2);
    for e in [-1.0f32, 1.0] {
        let z = e * (w * 0.5 - 0.07);
        let mut prev: Option<Vec3> = None;
        for i in 0..=n {
            let x = -half + 0.08 + (len - 0.16) * i as f32 / n as f32;
            let foot = Vec3::new(x, y(x), z);
            let end = i == 0 || i == n;
            let h = if end { 1.5 } else { 1.08 };
            b.vary(0.06);
            b.cube(
                Mat::Lacquer,
                Vec3::new(0.09, h + 0.3, 0.09),
                foot + Vec3::Y * (h * 0.5 - 0.15),
            );
            if end {
                b.plain();
                b.cube(
                    Mat::LacquerRed,
                    Vec3::new(0.16, 0.05, 0.16),
                    foot + Vec3::Y * (h + 0.025),
                );
                b.ball(Mat::LacquerRed, 0.06, foot + Vec3::Y * (h + 0.1), 8);
                if p.flags & LANTERNS != 0 {
                    // A bracket out over the water and a lantern under it.
                    let out = foot + Vec3::new(0.0, h - 0.12, e * 0.42);
                    b.beam(Mat::Lacquer, foot + Vec3::Y * (h - 0.12), out, 0.05, 0.05);
                    b.rod(
                        Mat::Rope,
                        out - Vec3::Z * (e * 0.06),
                        out - Vec3::new(0.0, 0.2, e * 0.06),
                        0.008,
                        4,
                    );
                    lantern_body(b, out - Vec3::new(0.0, 0.46, e * 0.06));
                }
            }
            if let Some(a) = prev {
                b.plain();
                b.beam(
                    Mat::LacquerRed,
                    a + Vec3::Y * 1.03,
                    foot + Vec3::Y * 1.03,
                    0.07,
                    0.1,
                );
                b.beam(
                    Mat::Lacquer,
                    a + Vec3::Y * 0.55,
                    foot + Vec3::Y * 0.55,
                    0.045,
                    0.05,
                );
                let d = foot - a;
                b.solid(
                    Mat::Lacquer,
                    Vec3::new(d.length(), 1.05, 0.1),
                    (a + foot) * 0.5 + Vec3::Y * 0.53,
                    Quat::from_rotation_z((d.y / d.x).atan()),
                );
            }
            prev = Some(foot);
        }
    }
    b.plain();
}

/// A level plank walk on piles (`p.size` = [length, -, width]) with a rope rail on its −z
/// side (flags: none, or both sides); on the open side every other pile stands up through
/// the planks as a mooring post.
pub fn pile_walk(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, w) = (s.x.max(2.0), s.z.max(0.8));
    span(b, len, 0.0, w);
    let sides: &[f32] = match p.flags & 3 {
        NO_RAIL => &[],
        BOTH_RAILS => &[-1.0, 1.0],
        _ => &[-1.0],
    };
    for &e in sides {
        rope_rail(b, len * 0.5, e * (w * 0.5 - 0.06), 0.0);
        b.solid(
            Mat::Rope,
            Vec3::new(len, 1.0, 0.06),
            Vec3::new(0.0, 0.5, e * (w * 0.5 - 0.06)),
            Quat::IDENTITY,
        );
    }
    if p.flags & 3 != BOTH_RAILS {
        let posts = ((len / 6.8).round() as usize).max(1);
        for k in 0..posts {
            let x = -len * 0.5 + len * (k as f32 + 0.5) / posts as f32 + b.rng.s() * 0.4;
            let at = Vec3::new(x, -0.3, w * 0.5 + 0.1);
            b.outdoors(false, 0.2);
            b.post(Mat::Beam, 0.11, 0.1, 1.15, at, 8);
            b.plain();
            b.post(Mat::Iron, 0.12, 0.12, 0.05, at + Vec3::Y * 1.15, 8);
            b.solid(
                Mat::Lacquer,
                Vec3::new(0.2, 1.2, 0.2),
                at + Vec3::Y * 0.6,
                Quat::IDENTITY,
            );
        }
    }
}

/// Quay piles flag: a storm lantern hangs over the water from the tallest of them.
pub const QUAY_LAMP: u32 = 1;

/// The piles of a quay's edge (`p.size` = [length, how high the tallest stand, -]): how far
/// along each stands, how far out, its radius and how high its head is over the deck. No two
/// stand alike, and one in five was sawn off level with the planks.
pub fn quay_heads(p: &KitPiece) -> Vec<(f32, f32, f32, f32)> {
    let s = p.size();
    let (len, high) = (s.x.max(1.0), s.y.max(0.3));
    let rng = crate::build::Rng::new(p.seed ^ 0x51AB);
    let n = ((len / 1.95).round() as usize).max(1);
    let apart = len / n as f32;
    (0..n)
        .map(|k| {
            let x = -len * 0.5 + apart * (k as f32 + 0.5 + rng.s() * 0.22);
            let r = rng.range(0.105, 0.155);
            let h = match rng.f() {
                f if f < 0.2 => 0.03,
                f if f < 0.32 => high * rng.range(0.85, 1.0),
                _ => high * rng.range(0.4, 0.68),
            };
            (x, r + 0.05 + rng.f() * 0.05, r, h)
        })
        .collect()
}

/// The edge of an old quay: a rubbing strake along the deck's side, bolted to a row of piles
/// that stand up past the planks, worn, leaning a little and furred green at the water, some
/// with a hawser's turns or an iron hoop round the head, a rope slung between two here and
/// there and a rope fender down to the water. It runs along x at a deck's height with the
/// water toward +z. ([`QUAY_LAMP`]: its lantern glows; a light for it is the scene's to add.)
pub fn quay_piles(p: &KitPiece, b: &mut Builder) {
    let len = p.size().x.max(1.0);
    let heads = quay_heads(p);
    b.tinted(super::boats::GREY * b.rng.range(0.55, 0.8));
    b.cube(
        Mat::Boards,
        Vec3::new(len - 0.04, 0.2, 0.07),
        Vec3::new(0.0, -0.2, 0.035),
    );
    let lamp = heads
        .iter()
        .max_by(|a, b| a.3.total_cmp(&b.3))
        .filter(|_| p.flags & QUAY_LAMP != 0)
        .map(|h| h.0);
    let mut last: Option<(Vec3, f32)> = None;
    for &(x, out, r, h) in &heads {
        let foot = Vec3::new(x + b.rng.s() * 0.12, -WATER - 1.8, out + b.rng.f() * 0.14);
        let head = Vec3::new(x, h, out);
        b.outdoors(false, 0.2);
        b.rod(Mat::Beam, foot, head, r, 7);
        // Worn round at the top, where the end grain shows pale.
        if h > 0.1 {
            b.post(Mat::Boards, r, r * 0.62, 0.05, head - Vec3::Y * 0.004, 7);
        }
        b.plain();
        let wet = foot.lerp(head, (1.8 - 0.1) / (head.y - foot.y));
        b.post(Mat::Algae, r + 0.012, r + 0.008, 0.26, wet, 7);
        match b.rng.pick(9) {
            0 | 1 if h > 0.4 => {
                let y = h - 0.3 + b.rng.f() * 0.08;
                for k in 0..3 {
                    let wide = r + 0.022 + b.rng.f() * 0.012;
                    let at = Vec3::new(x, y + 0.04 * k as f32, out);
                    b.post(Mat::Rope, wide, wide, 0.036, at, 8);
                }
            }
            2 | 3 if h > 0.3 => b.post(
                Mat::Iron,
                r + 0.008,
                r + 0.008,
                0.055,
                Vec3::new(x, h - 0.13, out),
                8,
            ),
            4 => {
                // A fender of old rope, hung to the water.
                let top = Vec3::new(x + 0.3, -0.12, out + 0.04);
                b.rod(Mat::Rope, top, top + Vec3::Y * 0.2, 0.012, 4);
                b.post(Mat::Rope, 0.06, 0.085, 0.42, top - Vec3::Y * 0.42, 7);
            }
            _ => {}
        }
        if let Some((a, tall)) = last
            && tall.min(h) > 0.42
            && b.rng.f() < 0.45
        {
            let (a, e) = (a - Vec3::Y * 0.12, head - Vec3::Y * 0.12);
            b.rope(Mat::Rope, a, e, 0.1 + 0.18 * b.rng.f(), 0.016);
        }
        last = Some((head, h));
        if lamp == Some(x) {
            // A pole lashed to the pile, its crook out over the water.
            let top = head + Vec3::new(b.rng.s() * 0.08, 1.05, 0.12);
            b.rod(Mat::Bamboo, head - Vec3::Y * 0.4, top, 0.024, 6);
            let tip = top + Vec3::new(0.0, -0.02, 0.38);
            b.rod(Mat::Bamboo, top, top + Vec3::new(0.0, 0.09, 0.2), 0.017, 5);
            b.rod(Mat::Bamboo, top + Vec3::new(0.0, 0.09, 0.2), tip, 0.017, 5);
            b.post(Mat::Rope, r + 0.03, r + 0.03, 0.1, head - Vec3::Y * 0.22, 8);
            storm_lantern(b, tip);
        }
        if h > 0.1 {
            b.solid(
                Mat::Beam,
                Vec3::new(r * 1.8, h + 0.5, r * 1.8),
                Vec3::new(x, (h - 0.5) * 0.5, out),
                Quat::IDENTITY,
            );
        }
    }
}

/// Ferry flag: its two posts alone. The punt and the rope are drawn by whoever runs it
/// ([`crate::ferry`]).
pub const FERRY_POSTS: u32 = 1;
/// How long a ferry's punt is, without the ramps at its ends.
pub const PUNT_LONG: f32 = 4.4;
/// How high its deck lies against the landings.
pub const PUNT_DECK: f32 = -0.3;

/// How far a punt goes from one mooring to the other on a crossing `span` long.
pub fn ferry_way(span: f32) -> f32 {
    (span - 6.4).max(0.0)
}

/// Where a ferry floats along its rope, from the span's middle, for a piece's seed (the
/// part of it that does not pick a layout: `seed % 25`).
pub fn ferry_at(span: f32, seed: u32) -> f32 {
    let t = (seed % 25 % 11) as f32 / 10.0 - 0.5;
    t * ferry_way(span)
}

/// The z of the rope of a ferry with a punt `wide`.
fn rope_side(wide: f32) -> f32 {
    -(wide * 0.5 - 0.12)
}

/// A ferry's rope with its punt `x` along the crossing from its middle: from the first post
/// to the punt's near fork, from fork to fork, and on to the second post, each with its sag.
pub fn ferry_rope(span: f32, wide: f32, x: f32) -> [(Vec3, Vec3, f32); 3] {
    let z = rope_side(wide);
    let [a, b] = [-1.0f32, 1.0].map(|e| Vec3::new(e * (span * 0.5 + 0.4), 1.6, z));
    let [f, g] = [-1.0f32, 1.0].map(|e| Vec3::new(x + e * 1.5, PUNT_DECK + 1.05, z));
    let slack = |a: Vec3, e: Vec3| ((a - e).length() * 0.045).min(a.y.min(e.y) + WATER - 0.25);
    [(a, f, slack(a, f)), (f, g, 0.03), (g, b, slack(g, b))]
}

/// A rope ferry (`p.size` = [span, -, width]): a flat punt with a plank deck, a rail on one
/// side and a lantern on a pole, pulled along a rope that runs through two forks on its other
/// side between a post on each landing. The seed says where on the crossing it floats; with
/// [`FERRY_POSTS`] there are only the posts.
pub fn ferry(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (span, w) = (s.x.max(7.0), s.z.max(1.6));
    let half = span * 0.5;
    // A stout post with a red cap and a knee brace on each landing.
    for e in [-1.0f32, 1.0] {
        let foot = Vec3::new(e * (half + 0.4), 0.0, rope_side(w));
        b.plain();
        b.post(Mat::Lacquer, 0.1, 0.085, 1.9, foot, 8);
        b.post(Mat::LacquerRed, 0.1, 0.1, 0.09, foot + Vec3::Y * 1.9, 8);
        b.beam(
            Mat::Lacquer,
            foot + Vec3::new(e * 0.7, 0.0, 0.0),
            foot + Vec3::Y * 1.1,
            0.07,
            0.07,
        );
        b.solid(
            Mat::Lacquer,
            Vec3::new(0.22, 1.9, 0.22),
            foot + Vec3::Y * 0.95,
            Quat::IDENTITY,
        );
    }
    if p.flags & FERRY_POSTS != 0 {
        return;
    }
    let x = ferry_at(span, p.seed);
    punt_at(b, x, w);
    for (from, to, sag) in ferry_rope(span, w, x) {
        b.rope(Mat::Rope, from, to, sag, 0.026);
    }
}

/// A ferry's punt alone, its middle at the origin, which is level with the landings
/// (`p.size` = [-, -, width]).
pub fn punt(p: &KitPiece, b: &mut Builder) {
    punt_at(b, 0.0, p.size[2].max(1.6));
}

/// The punt of a ferry, `w` wide, `xf` along its crossing: a tarred hull low in the water,
/// planks across it, ramps at both ends, a rail, two forks for the rope, a lantern and what
/// is being carried over.
fn punt_at(b: &mut Builder, xf: f32, w: f32) {
    let (hull, deck) = (PUNT_LONG, PUNT_DECK);
    b.bevel(
        Mat::Lacquer,
        Vec3::new(hull, 0.5, w),
        Vec3::new(xf, deck - 0.27, 0.0),
        Quat::IDENTITY,
    );
    b.cube(
        Mat::Algae,
        Vec3::new(hull + 0.02, 0.1, w + 0.02),
        Vec3::new(xf, -WATER + 0.03, 0.0),
    );
    let n = (hull / 0.24).floor() as usize;
    for i in 0..n {
        let x = xf - hull * 0.5 + 0.12 + (hull - 0.24) * i as f32 / (n - 1) as f32;
        b.vary(0.14);
        b.cube(
            Mat::Deck,
            Vec3::new(0.225, 0.04, w - 0.05 + b.rng.s() * 0.04),
            Vec3::new(x, deck, 0.0),
        );
    }
    for e in [-1.0f32, 1.0] {
        b.vary(0.1);
        b.cube_r(
            Mat::Deck,
            Vec3::new(0.9, 0.04, w - 0.3),
            Vec3::new(xf + e * (hull * 0.5 + 0.4), deck + 0.1, 0.0),
            Quat::from_rotation_z(e * 0.24),
        );
    }
    b.plain();
    b.solid(
        Mat::Deck,
        Vec3::new(hull, 0.1, w),
        Vec3::new(xf, deck - 0.03, 0.0),
        Quat::IDENTITY,
    );
    // A rail on the far side from the rope.
    let rz = w * 0.5 - 0.07;
    for i in 0..=3 {
        let x = xf - hull * 0.5 + 0.3 + (hull - 0.6) * i as f32 / 3.0;
        b.cube(
            Mat::Lacquer,
            Vec3::new(0.07, 0.95, 0.07),
            Vec3::new(x, deck + 0.47, rz),
        );
    }
    b.bevel(
        Mat::LacquerRed,
        Vec3::new(hull - 0.4, 0.06, 0.09),
        Vec3::new(xf, deck + 0.95, rz),
        Quat::IDENTITY,
    );
    b.solid(
        Mat::Lacquer,
        Vec3::new(hull - 0.4, 0.95, 0.1),
        Vec3::new(xf, deck + 0.47, rz),
        Quat::IDENTITY,
    );
    // The rope's two forks.
    let forks = [-1.0f32, 1.0].map(|e| Vec3::new(xf + e * 1.5, deck + 1.05, rope_side(w)));
    for f in forks {
        b.post(
            Mat::Lacquer,
            0.045,
            0.04,
            1.05,
            Vec3::new(f.x, deck, f.z),
            6,
        );
        for e in [-1.0f32, 1.0] {
            b.rod(
                Mat::Iron,
                f - Vec3::Y * 0.02,
                f + Vec3::new(0.0, 0.12, e * 0.07),
                0.012,
                5,
            );
        }
    }
    // A lantern on a pole at one corner, and what is being carried over.
    let pole = Vec3::new(xf + hull * 0.5 - 0.3, deck, rz - 0.05);
    b.post(Mat::Lacquer, 0.035, 0.03, 2.3, pole, 6);
    b.beam(
        Mat::Lacquer,
        pole + Vec3::Y * 2.25,
        pole + Vec3::new(-0.4, 2.25, 0.0),
        0.04,
        0.04,
    );
    lantern_body(b, pole + Vec3::new(-0.36, 1.85, 0.0));
    b.vary(0.1);
    b.bevel(
        Mat::Boards,
        Vec3::splat(0.6),
        Vec3::new(xf - 0.9, deck + 0.32, 0.25),
        Quat::from_rotation_y(0.3),
    );
    b.vary(0.1);
    b.post(
        Mat::Beam,
        0.26,
        0.24,
        0.72,
        Vec3::new(xf - 0.15, deck + 0.02, 0.4),
        10,
    );
    b.plain();
}
