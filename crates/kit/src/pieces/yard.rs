//! The yard and what is out behind the houses: paving, a haycock, a jetty, a pond with reeds and
//! water lilies, and a footbridge over the stream.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Quat, Vec3};
use engine_render::mesh::torus;

use super::home::grain;
use super::landmarks::cloth;
use crate::build::Builder;
use crate::mats::Mat;
use crate::pattern::Art;
use crate::{CELL, KitPiece};

// ------------------------------------------------------------------------------ the paving

/// Cobbles over one cell, with grass and moss in their joints where few feet go.
pub fn paving(_p: &KitPiece, b: &mut Builder) {
    let slab = Vec3::new(CELL, 0.1, CELL);
    b.plain();
    b.cube(Mat::Cobbles, slab, Vec3::Y * 0.03);
    b.solid(Mat::Cobbles, slab, Vec3::Y * 0.03, Quat::IDENTITY);
    let half = CELL * 0.5 - 0.12;
    for _ in 0..7 {
        let at = Vec3::new(b.rng.s() * half, 0.074, b.rng.s() * half);
        for _ in 0..6 {
            let foot = at + Vec3::new(b.rng.s(), 0.0, b.rng.s()) * 0.045;
            let lean = Vec3::new(b.rng.s(), 0.0, b.rng.s()) * 0.05;
            let tint = Vec3::new(0.42, 0.62, 0.24) * b.rng.range(0.7, 1.15);
            let tall = b.rng.range(0.035, 0.1);
            blade(b, foot, tall, 0.008, lean, tint);
        }
    }
    b.plain();
}

// --------------------------------------------------------------------- hay and the jetty

/// A cock of loose hay as high as a man's chest, straws standing out of it all over, with a
/// fork left in it and what fell off lying round it.
pub fn hay(_p: &KitPiece, b: &mut Builder) {
    let k = b.rng.range(0.0, 9.0);
    let (wide, high) = (0.86f32, 1.28f32);
    let lump = move |a: f32, t: f32| {
        1.0 + 0.07 * (a * 3.0 + k).sin() * (t * 5.0 + k).cos()
            + 0.05 * (a * 7.0 + t * 9.0 + k).sin()
            + 0.03 * (a * 13.0 - t * 17.0).sin()
    };
    let out = move |t: f32| wide * (1.0 - t * t * 0.75).max(0.0).sqrt() * (1.0 - t).powf(0.28);
    let heap = move |u: f32, v: f32| {
        let (a, t) = (u * TAU, 1.0 - v);
        let r = out(t) * lump(a, t);
        Vec3::new(a.cos() * r, high * t, -a.sin() * r)
    };
    // Darker where a fold goes in, and toward the damp foot.
    let shade = move |u: f32, v: f32| {
        let (a, t) = (u * TAU, 1.0 - v);
        let fold = ((lump(a, t) - 1.0) * 4.0).clamp(-0.5, 0.3);
        Vec3::splat((1.0 + fold) * (0.7 + 0.3 * (t * 4.0).min(1.0)))
    };
    b.plain();
    b.add(
        Mat::Drawn(Art::Hay),
        &cloth(44, 16, &heap, &shade),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    // Tufts standing out of it, most of them combed down the way it was thrown up.
    for i in 0..84 {
        let (a, t) = (b.rng.range(0.0, TAU), b.rng.f().powf(1.3) * 0.96);
        let r = out(t) * lump(a, t);
        let from = Vec3::new(a.cos() * r, high * t, -a.sin() * r) * 0.965;
        let away = Vec3::new(a.cos(), 0.0, -a.sin());
        let side = Vec3::new(away.z, 0.0, -away.x);
        let (wide, long) = (b.rng.range(0.3, 0.52), b.rng.range(0.22, 0.4));
        let fall = b.rng.range(-0.95, 0.25) - 0.35;
        let way = (away * b.rng.range(0.5, 0.9) + side * (b.rng.s() * 0.6) + Vec3::Y * fall)
            .normalize_or(away);
        let long = long.min(if way.y < 0.0 { from.y / -way.y } else { 1.0 });
        if long < 0.1 {
            continue;
        }
        let card = |u: f32, v: f32| from + side * ((u - 0.5) * wide) + way * (long * (1.0 - v));
        let s = b.rng.range(0.8, 1.2);
        b.add(
            Mat::Drawn(Art::Tuft(i % 3)),
            &cloth(1, 1, &card, &|_, v| Vec3::splat(s * (1.0 - 0.35 * v))),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
    }
    for _ in 0..46 {
        let (a, r) = (b.rng.range(0.0, TAU), b.rng.range(0.85, 1.22));
        let at = Vec3::new(a.cos() * r, 0.008, a.sin() * r);
        let way = Vec3::new(b.rng.s(), 0.02, b.rng.s()) * 0.12;
        b.tinted(Vec3::splat(b.rng.range(0.7, 1.1)));
        b.rod(Mat::Hay, at, at + way, 0.0035, 3);
    }
    // The fork, its tines deep in the side.
    let (foot, end) = (Vec3::new(0.42, 0.62, 0.52), Vec3::new(1.02, 1.62, 1.02));
    grain(b, 1.0, 1.2);
    b.rod(Mat::Planks, foot, end, 0.016, 8);
    let across = (end - foot).cross(Vec3::Y).normalize_or(Vec3::X);
    let down = (foot - end).normalize_or(Vec3::NEG_Y);
    b.plain();
    b.rod(
        Mat::Iron,
        foot - across * 0.09,
        foot + across * 0.09,
        0.009,
        6,
    );
    for s in [-0.09f32, 0.0, 0.09] {
        let at = foot + across * s;
        b.rod(Mat::Iron, at, at + down * 0.3, 0.0065, 5);
    }
    b.solid(
        Mat::Hay,
        Vec3::new(1.4, 1.1, 1.4),
        Vec3::Y * 0.55,
        Quat::IDENTITY,
    );
    b.plain();
}

/// A jetty out over the water along +z: planks on bearers between crooked piles, no two the
/// same length, a mooring post with its rope and a ladder down at the end.
pub fn jetty(_p: &KitPiece, b: &mut Builder) {
    let (half, long, top) = (0.8f32, 4.4f32, 0.46f32);
    let z0 = 2.0 - long * 0.5;
    for x in [-0.55f32, 0.55] {
        grain(b, 0.7, 0.9);
        b.bevel(
            Mat::Deck,
            Vec3::new(0.12, 0.14, long),
            Vec3::new(x, top - 0.11, 2.0),
            Quat::IDENTITY,
        );
    }
    let n = 26;
    let step = long / n as f32;
    for i in 0..n {
        let z = z0 + step * (i as f32 + 0.5);
        grain(b, 0.8, 1.15);
        b.bevel(
            Mat::Deck,
            Vec3::new(half * 2.0 + b.rng.s() * 0.05, 0.04, step - 0.012),
            Vec3::new(b.rng.s() * 0.015, top - 0.02 + b.rng.s() * 0.004, z),
            Quat::from_rotation_y(b.rng.s() * 0.012) * Quat::from_rotation_z(b.rng.s() * 0.008),
        );
    }
    for (i, z) in [0.15f32, 1.6, 3.0, 4.05].into_iter().enumerate() {
        for x in [-0.72f32, 0.72] {
            let lean =
                Quat::from_rotation_z(b.rng.s() * 0.035) * Quat::from_rotation_x(b.rng.s() * 0.03);
            let up = if i % 2 == 1 { 0.34 } else { 0.0 };
            grain(b, 0.6, 0.85);
            b.at(Vec3::new(x, top - 0.02, z), lean, |b| {
                b.post(Mat::Deck, 0.1, 0.088, 1.5 + up, Vec3::Y * -1.5, 9);
                if up > 0.0 {
                    b.plain();
                    for k in 0..3 {
                        b.add(
                            Mat::Rope,
                            &torus(0.098, 0.014, 12),
                            Vec3::Y * (0.14 + 0.026 * k as f32),
                            Quat::from_rotation_z(0.05 * k as f32),
                        );
                    }
                }
            });
        }
        // Green where the water comes and goes.
        b.plain();
        for x in [-0.72f32, 0.72] {
            b.post(Mat::Algae, 0.106, 0.103, 0.24, Vec3::new(x, -0.12, z), 9);
        }
        grain(b, 0.6, 0.8);
        b.beam(
            Mat::Deck,
            Vec3::new(-0.72, -0.35, z + 0.06),
            Vec3::new(0.72, top - 0.2, z + 0.06),
            0.09,
            0.035,
        );
    }
    // The ladder over its end.
    let z = z0 + long + 0.05;
    for x in [-0.22f32, 0.22] {
        grain(b, 0.8, 1.0);
        b.beam(
            Mat::Deck,
            Vec3::new(x, -0.9, z),
            Vec3::new(x, top + 0.42, z),
            0.06,
            0.045,
        );
    }
    for i in 0..5 {
        grain(b, 0.8, 1.0);
        b.rod(
            Mat::Deck,
            Vec3::new(-0.22, -0.7 + 0.27 * i as f32, z),
            Vec3::new(0.22, -0.7 + 0.27 * i as f32, z),
            0.018,
            7,
        );
    }
    b.solid(
        Mat::Planks,
        Vec3::new(half * 2.0, 0.08, long),
        Vec3::new(0.0, top - 0.04, 2.0),
        Quat::IDENTITY,
    );
    b.plain();
}

// ------------------------------------------------------------------------------ the pond

/// A field stone `size` across, worn round, no two alike (`k`), of `n` faces about.
pub(crate) fn boulder(b: &mut Builder, at: Vec3, size: Vec3, turn: f32, k: f32, n: usize) {
    let shape = |u: f32, v: f32| {
        let (a, t) = (u * TAU, v * PI);
        let way = Vec3::new(a.cos() * t.sin(), t.cos(), -a.sin() * t.sin());
        let lump = 1.0
            + 0.12 * (way.x * 3.1 + k).sin() * (way.z * 2.7 + k * 1.3).cos()
            + 0.07 * (way.y * 5.3 + way.x * 4.1 + k * 2.0).sin()
            + 0.03 * (way.z * 11.0 + way.y * 9.0 + k).sin();
        // Boxier than a ball, as stone breaks.
        let square = |x: f32| x.signum() * x.abs().powf(0.72);
        Vec3::new(square(way.x), square(way.y), square(way.z)) * size * 0.5 * lump
    };
    let shade = |_: f32, v: f32| Vec3::splat(1.06 - 0.4 * v * v);
    b.add(
        Mat::Stone,
        &cloth(n, n * 2 / 3, &shape, &shade),
        at,
        Quat::from_rotation_y(turn),
    );
}

/// A blade of reed standing `tall` at `at`, bent over towards `lean` (level).
pub(crate) fn blade(b: &mut Builder, at: Vec3, tall: f32, wide: f32, lean: Vec3, tint: Vec3) {
    let side = Vec3::new(-lean.z, 0.0, lean.x).normalize_or(Vec3::X);
    let shape = |u: f32, v: f32| {
        let w = wide * (1.0 - v * v * 0.9) * (0.6 + 0.4 * (v * 6.0).min(1.0));
        side * ((u - 0.5) * w) + lean * (v * v) + Vec3::Y * (tall * (v - 0.12 * v * v * v))
    };
    let shade = |_: f32, v: f32| tint * (0.75 + 0.5 * v);
    b.plain();
    b.add(
        Mat::Leaves,
        &cloth(1, 5, &shape, &shade),
        at,
        Quat::IDENTITY,
    );
}

/// A pond with a muddy bank set with field stones, reeds and bulrushes at its edge and water
/// lilies on it. (The water is the scene's: [`crate::water`] stands at 0.1 m.)
pub fn pond(_p: &KitPiece, b: &mut Builder) {
    let k = b.rng.range(0.0, 9.0);
    const WATER: f32 = 0.1;
    // The bank, wider here and narrower there.
    let edge = move |a: f32| 3.98 + 0.14 * (a * 3.0 + k).sin() + 0.09 * (a * 7.0 + k * 2.0).sin();
    let bank = move |u: f32, v: f32| {
        let a = u * TAU;
        let r = 3.12 + (edge(a) - 3.12) * v;
        let bump = 0.02 * (a * 11.0 + v * 7.0 + k).sin() + 0.014 * (a * 23.0 - v * 5.0).sin();
        let y = if v < 0.55 {
            let t = v / 0.55;
            0.02 + 0.16 * t * t * (3.0 - 2.0 * t)
        } else {
            let t = (v - 0.55) / 0.45;
            0.18 - 0.2 * t * t
        };
        Vec3::new(a.cos() * r, y + bump * (v * PI).sin(), -a.sin() * r)
    };
    // Wet and dark at the water, greener on its back.
    let mud = |u: f32, v: f32| {
        let green = (0.5 + 0.5 * (u * TAU * 5.0 + k).sin()) * ((v - 0.45) * 2.2).clamp(0.0, 1.0);
        Vec3::new(0.62, 0.6, 0.56).lerp(Vec3::new(0.6, 0.86, 0.42), green) * (0.6 + 0.5 * v)
    };
    b.plain();
    b.add(
        Mat::Soil,
        &cloth(72, 6, &bank, &mud),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    b.post(Mat::Soil, 3.5, 3.5, 0.03, Vec3::Y * 0.001, 40);
    // Field stones along it, crowded in some places and missing in others.
    let mut a = 0.0f32;
    while a < TAU - 0.09 {
        let big = b.rng.f();
        let wide = 0.3 + 0.42 * big * big;
        let r = 3.52 + b.rng.s() * 0.13;
        let size = Vec3::new(
            wide,
            wide * b.rng.range(0.5, 0.72),
            wide * b.rng.range(0.7, 0.95),
        );
        let at = Vec3::new(a.cos() * r, 0.1 + size.y * 0.16, -a.sin() * r);
        let turn = a + FRAC_PI_2 + b.rng.s() * 0.5;
        let s = b.rng.range(0.72, 1.08);
        b.tinted(Vec3::new(s, s * 0.985, s * 0.95));
        let seed = b.rng.range(0.0, 20.0);
        boulder(b, at, size, turn, seed, 12);
        if wide > 0.42 {
            b.solid(Mat::Stone, size * 0.85, at, Quat::from_rotation_y(turn));
        }
        a += (wide * 0.86 + if b.rng.f() < 0.16 { 0.34 } else { 0.0 }) / 3.52;
    }
    for _ in 0..44 {
        let (a, r) = (b.rng.range(0.0, TAU), b.rng.range(3.25, 3.95));
        let w = b.rng.range(0.06, 0.15);
        let s = b.rng.range(0.7, 1.1);
        b.tinted(Vec3::splat(s));
        let at = Vec3::new(
            a.cos() * r,
            if r > 3.75 { 0.07 } else { 0.14 },
            -a.sin() * r,
        );
        let seed = b.rng.range(0.0, 20.0);
        boulder(b, at, Vec3::new(w, w * 0.6, w * 0.8), a, seed, 7);
    }
    // Reeds in the shallows, bulrushes among them.
    let first = b.rng.range(0.0, TAU);
    for (turn, many) in [(0.0f32, 34), (0.62, 20), (2.5, 26), (4.3, 14)] {
        let a = first + turn;
        let foot = Vec3::new(a.cos() * 2.98, 0.0, -a.sin() * 2.98);
        let along = Vec3::new(-a.sin(), 0.0, -a.cos());
        for i in 0..many {
            let (s, t) = (b.rng.s(), b.rng.s());
            let at = foot + along * (s * 0.62) + foot.normalize() * (t * 0.2);
            let tall = b.rng.range(0.75, 1.55) * (1.0 - 0.35 * s.abs());
            let lean = Vec3::new(b.rng.s(), 0.0, b.rng.s()) * 0.32;
            let dry = b.rng.f().powi(3);
            let tint = Vec3::new(0.5, 0.82, 0.32).lerp(Vec3::new(1.15, 0.98, 0.55), dry);
            blade(b, at, tall, 0.026, lean, tint * b.rng.range(0.8, 1.15));
            if i % 6 == 0 {
                let top = at + Vec3::new(lean.x * 0.25, tall * 0.98, lean.z * 0.25);
                b.tinted(Vec3::new(0.6, 0.85, 0.4));
                b.rod(Mat::Leaves, at, top, 0.0055, 5);
                b.tinted(Vec3::new(0.42, 0.25, 0.14));
                let up = (top - at).normalize();
                b.rod(Mat::Wool, top - up * 0.19, top - up * 0.03, 0.017, 8);
                b.tinted(Vec3::new(0.9, 0.8, 0.5));
                b.rod(Mat::Leaves, top - up * 0.03, top + up * 0.07, 0.003, 4);
            }
        }
    }
    // Lilies: notched pads lying on the water in a drift, a few in flower.
    let drift = first + 1.6;
    let middle = Vec3::new(drift.cos() * 1.7, 0.0, -drift.sin() * 1.7);
    let mut pads: Vec<(Vec3, f32)> = Vec::new();
    for _ in 0..90 {
        let r = b.rng.range(0.1, 0.21);
        let at = middle + Vec3::new(b.rng.s() * 1.25, 0.0, b.rng.s() * 0.95);
        let free = pads.iter().all(|(o, q)| o.distance(at) > (r + q) * 0.93);
        if free && at.length() < 2.9 && pads.len() < 24 {
            pads.push((at, r));
        }
    }
    for (i, (at, r)) in pads.into_iter().enumerate() {
        let turn = b.rng.range(0.0, TAU);
        let pad = |u: f32, v: f32| {
            let a = turn + 0.16 + u * (TAU - 0.32);
            let lip = 0.012 * (v * v * v) + 0.004 * (a * 3.0).sin() * v;
            Vec3::new(a.cos() * r * v, lip, -a.sin() * r * v)
        };
        let green = Vec3::new(0.42, 0.78, 0.3) * b.rng.range(0.75, 1.15);
        let ribs =
            |u: f32, v: f32| green * (0.86 + 0.2 * (u * TAU * 9.0).cos().abs() * (1.0 - v * 0.5));
        b.plain();
        b.add(
            Mat::Leaves,
            &cloth(18, 2, &pad, &ribs),
            at + Vec3::Y * (WATER + 0.012),
            Quat::IDENTITY,
        );
        if i % 6 == 2 {
            let at = at + Vec3::new(r * 0.5, WATER + 0.03, 0.0);
            for (row, (n, len, up)) in [(9, 0.1f32, 0.035f32), (7, 0.08, 0.06), (5, 0.055, 0.07)]
                .into_iter()
                .enumerate()
            {
                for j in 0..n {
                    let a = turn + (j as f32 + 0.5 * row as f32) * TAU / n as f32;
                    let out = Vec3::new(a.cos(), 0.0, a.sin());
                    let side = Vec3::new(-out.z, 0.0, out.x);
                    let petal = |u: f32, v: f32| {
                        let w = 0.034 * ((v * 0.9 + 0.08) * PI).sin().max(0.02);
                        out * (len * v) + side * ((u * 2.0 - 1.0) * w) + Vec3::Y * (up * v * v)
                    };
                    let pink = |_: f32, v: f32| {
                        Vec3::new(1.5, 1.15, 1.25).lerp(Vec3::new(1.6, 1.5, 1.5), v)
                    };
                    b.plain();
                    b.add(Mat::Linen, &cloth(2, 3, &petal, &pink), at, Quat::IDENTITY);
                }
            }
            b.tinted(Vec3::new(1.6, 1.1, 0.25));
            b.ball(Mat::Linen, 0.016, at + Vec3::Y * 0.03, 8);
        }
    }
    b.plain();
}

// ---------------------------------------------------------------------------- the footbridge

/// A timber footbridge 6 m long, arched over a stream: planks across two bent beams between
/// abutments of field stone, a handrail and a lower rail on posts with braces outside.
pub fn bridge(_p: &KitPiece, b: &mut Builder) {
    // (The arch a walker feels, as it always was: 0.3 m at its ends, 0.75 in the middle.)
    let rise = |x: f32| 0.75 - 0.45 * (x / 3.0) * (x / 3.0);
    let pitch = |x: f32| (-0.1 * x).atan();
    let bent = |b: &mut Builder, mat: Mat, high: f32, deep: f32, up: f32, z: f32, half: f32| {
        const N: usize = 10;
        for i in 0..N {
            let at = |k: usize| -half + 2.0 * half * k as f32 / N as f32;
            let (x0, x1) = (at(i), at(i + 1));
            let mid = Vec3::new((x0 + x1) * 0.5, (rise(x0) + rise(x1)) * 0.5 + up, z);
            let turn = (rise(x1) - rise(x0)).atan2(x1 - x0);
            b.bevel(
                mat,
                Vec3::new((x1 - x0) / turn.cos() + 0.012, high, deep),
                mid,
                Quat::from_rotation_z(turn),
            );
        }
    };
    for z in [-0.68f32, 0.68] {
        grain(b, 0.66, 0.82);
        bent(b, Mat::Beam, 0.24, 0.15, -0.21, z, 3.05);
    }
    // Planks, worn paler and thinner where people walk.
    let (n, wide) = (32usize, 6.1f32);
    let step = wide / n as f32;
    for i in 0..n {
        let x = -wide * 0.5 + step * (i as f32 + 0.5);
        grain(b, 0.78, 1.16);
        b.bevel(
            Mat::Planks,
            Vec3::new(step - 0.014, 0.055, 1.8 + b.rng.s() * 0.045),
            Vec3::new(x, rise(x) - 0.03 + b.rng.s() * 0.004, b.rng.s() * 0.015),
            Quat::from_rotation_y(b.rng.s() * 0.01) * Quat::from_rotation_z(pitch(x)),
        );
        b.plain();
        for z in [-0.68f32, 0.68] {
            let at = Vec3::new(x, rise(x) - 0.004, z + b.rng.s() * 0.01);
            b.post(Mat::Iron, 0.01, 0.007, 0.01, at, 5);
        }
    }
    for z in [-0.93f32, 0.93] {
        let out = z.signum();
        grain(b, 0.8, 0.95);
        bent(b, Mat::Beam, 0.075, 0.085, 0.97, z, 3.12);
        grain(b, 0.75, 0.95);
        bent(b, Mat::Beam, 0.055, 0.05, 0.5, z, 2.92);
        for i in 0..5 {
            let x = -2.86 + 1.43 * i as f32;
            let y = rise(x);
            grain(b, 0.7, 0.9);
            b.bevel(
                Mat::Beam,
                Vec3::new(0.095, 1.28, 0.095),
                Vec3::new(x, y + 0.3, z + out * 0.012),
                Quat::from_rotation_y(b.rng.s() * 0.05),
            );
            if i % 4 != 0 {
                // A brace from a longer cross-plank out to the post.
                grain(b, 0.7, 0.9);
                b.bevel(
                    Mat::Beam,
                    Vec3::new(0.09, 0.07, 0.5),
                    Vec3::new(x, y - 0.1, out * 1.12),
                    Quat::from_rotation_z(pitch(x)),
                );
                b.beam(
                    Mat::Beam,
                    Vec3::new(x, y - 0.07, out * 1.33),
                    Vec3::new(x, y + 0.52, out * 0.985),
                    0.06,
                    0.045,
                );
            }
        }
    }
    // Abutments: field stones laid up to the beams' ends, a worn step onto the planks.
    for s in [-1.0f32, 1.0] {
        for (row, y) in [0.06f32, 0.2].into_iter().enumerate() {
            let mut z = -1.12f32 + 0.12 * row as f32;
            while z < 1.08 - 0.1 * row as f32 {
                let w = b.rng.range(0.28, 0.5);
                let size = Vec3::new(b.rng.range(0.42, 0.6), 0.24, w);
                let at = Vec3::new(s * (3.22 + b.rng.s() * 0.06), y, z + w * 0.5);
                let tone = b.rng.range(0.72, 1.06);
                b.tinted(Vec3::new(tone, tone * 0.985, tone * 0.95));
                let seed = b.rng.range(0.0, 20.0);
                boulder(b, at, size, b.rng.s() * 0.16, seed, 10);
                z += w * 0.9;
            }
        }
        grain(b, 0.86, 1.0);
        b.bevel(
            Mat::Stone,
            Vec3::new(0.62, 0.15, 1.5),
            Vec3::new(s * 3.36, 0.23, b.rng.s() * 0.05),
            Quat::from_rotation_y(b.rng.s() * 0.05) * Quat::from_rotation_z(-s * 0.05),
        );
        b.solid(
            Mat::Stone,
            Vec3::new(0.8, 0.5, 2.2),
            Vec3::new(s * 3.2, 0.05, 0.0),
            Quat::IDENTITY,
        );
    }
    for i in 0..6 {
        let (x0, x1) = (-3.0 + i as f32, -2.0 + i as f32);
        let turn = (rise(x1) - rise(x0)).atan2(1.0);
        b.solid(
            Mat::Planks,
            Vec3::new(1.0 / turn.cos() + 0.02, 0.1, 1.8),
            Vec3::new((x0 + x1) * 0.5, (rise(x0) + rise(x1)) * 0.5 - 0.05, 0.0),
            Quat::from_rotation_z(turn),
        );
    }
    b.plain();
}

#[cfg(test)]
mod tests {
    use crate::{KitPiece, Style};

    /// Everything of the yard stays in its place, and is no heavier than it looks.
    #[test]
    fn the_yard_stays_in_its_place() {
        for (key, room, most) in [
            ("paving", [2.0, 0.2, 2.0], 2_000),
            ("hay", [1.4, 1.75, 1.4], 8_000),
            ("pond", [4.3, 1.8, 4.3], 60_000),
            ("jetty", [1.0, 0.95, 4.4], 12_000),
            ("bridge", [3.8, 1.95, 1.5], 16_000),
        ] {
            for seed in [0, 7, 26, 51] {
                let built = KitPiece::new(key, Style::Timber).seed(seed).build();
                let n = built.triangles();
                println!("{key} {seed}: {n} triangles");
                assert!((500..most).contains(&n), "{key}: {n} triangles");
                assert!(!built.solids.is_empty(), "{key} has nothing to stand on");
                for (mat, _, mesh) in &built.meshes {
                    for v in &mesh.vertices {
                        let [x, y, z] = v.position;
                        assert!(
                            x.abs() <= room[0] && y <= room[1] && z.abs() <= room[2],
                            "{key} {seed}: {mat:?} at {x} {y} {z}"
                        );
                    }
                }
            }
        }
    }
}
