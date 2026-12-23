//! A shed that leans on a wall: a slope of roof on posts, boarded at its ends, and under it what
//! has to stay dry.

use std::f32::consts::FRAC_PI_2;

use engine_core::math::{Quat, Vec3};
use engine_render::mesh::cylinder;

use crate::build::Builder;
use crate::mats::Mat;
use crate::{KitPiece, Style};

/// Shed flag: nothing under it.
pub const SHED_BARE: u32 = 1;

/// How much of its depth the roof climbs toward the wall.
const CLIMB: f32 = 0.42;

/// A shed `x` long and `z` deep against a wall behind it (-z), `y` high there. What is kept in
/// it is up to the seed: hay, firewood, casks, a cart, a workshop.
pub fn lean_to(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h, d) = (s.x.max(2.2), s.y.max(2.3), s.z.max(1.4));
    let (climb, back, front) = (d * CLIMB, -d * 0.5, d * 0.5);
    let low = (h - climb).max(1.7);
    let over = |z: f32| low + climb * (0.5 - z / d);
    // Posts on their stones, braced to the beam they carry.
    let n = (w / 2.6).round().max(1.0) as usize;
    let along = |i: usize| -w * 0.5 + 0.1 + (w - 0.2) * i as f32 / n as f32;
    for i in 0..=n {
        let at = Vec3::new(along(i), 0.0, front - 0.1);
        let lean = Quat::from_rotation_z(b.rng.s() * 0.02);
        b.vary(0.1);
        b.bevel(
            Mat::Footing,
            Vec3::new(0.3, 0.16, 0.3),
            at + Vec3::Y * 0.05,
            Quat::from_rotation_y(b.rng.s() * 0.3),
        );
        b.vary(0.12);
        let high = low - 0.1;
        b.bevel(
            Mat::Beam,
            Vec3::new(0.15, high, 0.15),
            at + Vec3::Y * high * 0.5,
            lean,
        );
        b.solid(
            Mat::Beam,
            Vec3::new(0.16, high, 0.16),
            at + Vec3::Y * high * 0.5,
            Quat::IDENTITY,
        );
        for side in [-1.0f32, 1.0] {
            if (side < 0.0 && i == 0) || (side > 0.0 && i == n) {
                continue;
            }
            b.vary(0.12);
            b.beam(
                Mat::Beam,
                at + Vec3::Y * (high - 0.5),
                at + Vec3::new(side * 0.46, high - 0.02, 0.0),
                0.09,
                0.09,
            );
        }
    }
    for (y, z) in [(low - 0.06, front - 0.1), (over(back) - 0.2, back + 0.08)] {
        b.vary(0.1);
        let beam = Vec3::new(w + 0.1, 0.14, 0.13);
        b.bevel(Mat::Beam, beam, Vec3::new(0.0, y, z), Quat::IDENTITY);
    }
    // Its ends boarded up, a board gone here and there.
    for side in [-1.0f32, 1.0] {
        let x = side * (w * 0.5 - 0.03);
        let boards = (d / 0.21).round().max(2.0);
        let wide = d / boards;
        for i in 0..boards as usize {
            if b.rng.f() < 0.06 {
                continue;
            }
            let z = back + wide * (i as f32 + 0.5);
            let foot = b.rng.range(0.03, 0.12);
            let tall = over(z + wide * 0.5) - 0.05 - foot;
            b.vary(0.22);
            b.cube(
                Mat::Planks,
                Vec3::new(0.026, tall, wide - 0.012),
                Vec3::new(x + b.rng.s() * 0.006, foot + tall * 0.5, z),
            );
        }
        b.vary(0.1);
        let rail = Vec3::new(0.07, 0.1, d - 0.1);
        b.cube(Mat::Beam, rail, Vec3::new(x - side * 0.05, 0.75, 0.0));
        let mid = Vec3::new(x, over(0.0) * 0.5, 0.0);
        b.solid(
            Mat::Planks,
            Vec3::new(0.08, over(0.0), d),
            mid,
            Quat::IDENTITY,
        );
    }
    b.plain();
    let mut roof = KitPiece::new("roof", Style::Timber)
        .cover(p.cover)
        .seed(p.seed)
        .flags(super::roofs::LEAN | super::roofs::OPEN);
    roof.size = [w, climb, d];
    b.at(Vec3::Y * low, Quat::IDENTITY, |b| {
        super::roofs::roof(&roof, b);
    });
    if p.flags & SHED_BARE == 0 {
        goods(p, b, w - 0.4, back + 0.1);
    }
}

/// What is under it, from one end to the other as far as `wide` goes, its back at `z`.
fn goods(p: &KitPiece, b: &mut Builder, wide: f32, z: f32) {
    // (Each: how wide and deep it is, and how it is turned.)
    let hay = ("hay", [1.9, 1.8], 0.0);
    let cart = ("cart", [3.0, 1.6], 0.0);
    let casks = ("barrel", [0.68, 0.66], 0.0);
    let crates = ("crate", [0.8, 0.76], 0.0);
    let bench = ("workbench", [1.9, 0.9], 0.0);
    let planks = ("timber_stack", [3.3, 1.0], 0.0);
    let logs = ("", [2.0, 0.6], 0.0);
    let all: &[(&str, [f32; 2], f32)] = match p.seed % 6 {
        0 => &[hay, hay, crates],
        1 => &[logs, logs, casks, crates],
        2 => &[casks, casks, crates, casks, crates, crates, casks],
        3 => &[cart, crates, casks],
        4 => &[bench, planks, casks],
        _ => &[logs, hay, casks],
    };
    let full: f32 = all.iter().map(|g| g.1[0]).sum();
    let (mut x, gap) = (-wide * 0.5, (wide - full).max(0.0) / all.len() as f32);
    for &(key, [w, d], turn) in all {
        if x + w > wide * 0.5 + 0.05 {
            break;
        }
        let at = Vec3::new(
            x + w * 0.5 + gap * b.rng.f() * 0.8,
            0.0,
            z + d * 0.5 + b.rng.range(0.0, 0.12),
        );
        x += w + gap;
        let seed = b.rng.next() % 97;
        let askew = Quat::from_rotation_y(turn + b.rng.s() * 0.05);
        b.at(at, askew, |b| {
            if key.is_empty() {
                firewood(b, w - 0.12);
            } else {
                super::build(&KitPiece::new(key, Style::Timber).seed(seed), b);
            }
        });
        b.plain();
    }
}

/// Split logs stacked chest high, `long` meters of them.
fn firewood(b: &mut Builder, long: f32) {
    let high = b.rng.range(1.0, 1.35);
    let mut y = 0.0;
    while y < high {
        let mut x = -long * 0.5;
        while x < long * 0.5 - 0.1 {
            let r = b.rng.range(0.065, 0.1);
            b.vary(0.16);
            let turned = Quat::from_rotation_x(FRAC_PI_2) * Quat::from_rotation_y(b.rng.f() * 6.0);
            let segs = if b.rng.f() < 0.5 { 5 } else { 6 };
            b.add(
                Mat::Bark,
                &cylinder(r, r, 0.46 + b.rng.s() * 0.04, segs),
                Vec3::new(x + r, y + r, b.rng.s() * 0.03),
                turned,
            );
            x += r * 2.0 + 0.008;
        }
        y += 0.165;
    }
    b.plain();
    b.solid(
        Mat::Bark,
        Vec3::new(long, high, 0.5),
        Vec3::Y * high * 0.5,
        Quat::IDENTITY,
    );
}
