//! What a camp is made of: tents and a commander's pavilion, a fire with its kettle and the
//! logs one sits on, a wall of sharpened stakes with its gate, and a watch tower.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::{cylinder, torus};

use super::home::{fire_sheet, grain};
use super::landmarks::cloth;
use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;

/// A tent with its flaps tied back, a bed to be seen inside.
pub const TENT_OPEN: u32 = 1;
/// A pavilion in two colours by turns.
pub const PAVILION_STRIPED: u32 = 1;
/// A fire with nothing over it.
pub const FIRE_BARE: u32 = 1;
/// The gate in a palisade.
pub const PALISADE_GATE: u32 = 1;
/// How far a palisade's stakes go into the ground, meters: what a slope under it may fall.
pub const STAKED: f32 = 1.4;
/// Where a watch tower's platform is, meters under its whole height.
const LOOKOUT: f32 = 2.6;

/// The colours a lord's cloth is dyed: madder, woad, weld, moss and walnut.
const DYES: [[f32; 3]; 5] = [
    [0.52, 0.13, 0.1],
    [0.14, 0.23, 0.42],
    [0.66, 0.47, 0.13],
    [0.2, 0.33, 0.17],
    [0.34, 0.23, 0.16],
];

/// Cloth that has been out in all weathers: lighter where the sun has it, brown at its foot
/// where the mud splashes up, streaked between.
fn weathered(u: f32, v: f32, k: f32, seams: f32) -> Vec3 {
    let run = (u * 31.0 + k).sin() * (u * 17.0 - k).sin();
    let soil = 0.1 * run.max(0.0) * v + 0.34 * ((v - 0.78) / 0.22).clamp(0.0, 1.0).powi(2);
    let seam = 0.13
        * (1.0
            - (((u * seams).fract() - 0.5).abs() * 2.0 - 1.0)
                .abs()
                .min(0.06)
                / 0.06);
    let sun = 1.0 + 0.1 * (1.0 - v) + 0.05 * (u * 9.0 + v * 7.0 + k).sin();
    let dirt = (soil + seam).min(0.6);
    Vec3::new(1.0 - dirt * 0.8, 1.0 - dirt * 0.95, 1.0 - dirt * 1.15) * sun
}

/// A line from the cloth to its peg.
fn guy(b: &mut Builder, from: Vec3, foot: Vec3) {
    b.tinted(Vec3::splat(0.86));
    b.rod(Mat::Rope, from, foot + Vec3::Y * 0.05, 0.008, 4);
    let lean = (foot - from).with_y(0.0).normalize_or(Vec3::X) * 0.05;
    grain(b, 0.5, 0.7);
    b.rod(
        Mat::Beam,
        foot - Vec3::Y * 0.08 - lean,
        foot + Vec3::Y * 0.12 + lean,
        0.014,
        5,
    );
}

/// A ridge tent of unbleached canvas for two, its door toward +z: patched, slack between its
/// poles, pegged down along both sides.
pub fn tent(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h, d) = (s.x.max(1.6), s.y.max(1.3), s.z.max(2.0));
    let (hx, hz) = (w * 0.5, d * 0.5);
    let k = b.rng.range(0.0, 20.0);
    let shade = b.rng.range(0.78, 1.0);
    let raw = Vec3::new(0.66, 0.58, 0.44) * shade;
    // How high the ridge hangs along the tent: up at the poles, slack between them.
    let ridge = move |z: f32| h - 0.09 * (1.0 - (z / hz).powi(2));
    // One side from the ridge (v 0) down to the ground (v 1), bellied in by the wind.
    let side = move |e: f32| {
        move |u: f32, v: f32| {
            let z = (u * 2.0 - 1.0) * hz;
            let top = ridge(z);
            let slack = 0.1 * (v * PI).sin() * (1.0 - 0.6 * (z / hz).powi(2))
                + 0.022 * (u * 15.0 + v * 4.0 + k + e).sin() * v;
            let scallop = 0.05 * (u * 6.0 * PI).sin().abs() * ((v - 0.8) / 0.2).max(0.0);
            Vec3::new(e * (hx * v - slack), top * (1.0 - v) + scallop, z)
        }
    };
    for e in [-1.0f32, 1.0] {
        b.tinted(raw);
        b.add(
            Mat::Sailcloth,
            &cloth(20, 10, &side(e), &|u, v| weathered(u, v, k + e, 4.0)),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
        // Turned-in sod cloth along the foot.
        for i in 0..=3 {
            let z = (i as f32 / 3.0 * 2.0 - 1.0) * (hz - 0.08);
            let from = Vec3::new(e * hx * 0.9, ridge(z) * 0.1 + 0.06, z);
            let out = b.rng.range(0.3, 0.5);
            guy(
                b,
                from,
                Vec3::new(e * (hx + out), 0.0, z + b.rng.s() * 0.08),
            );
        }
        // A patch or two in a cloth that was something else.
        if b.rng.f() < 0.7 {
            let (u, v) = (b.rng.range(0.15, 0.75), b.rng.range(0.25, 0.6));
            let at = side(e);
            let patch = move |a: f32, c: f32| {
                at(u + a * 0.12, v + c * 0.16) + Vec3::new(e * 0.014, 0.01, 0.0)
            };
            b.tinted(raw * Vec3::new(0.72, 0.66, 0.6));
            b.add(
                Mat::Sailcloth,
                &cloth(3, 3, &patch, &|_, _| Vec3::ONE),
                Vec3::ZERO,
                Quat::IDENTITY,
            );
        }
    }
    // The back, and the two flaps of the front: closed, or tied back to the walls.
    let open = p.flags & TENT_OPEN != 0;
    let end = move |z: f32, bow: f32| {
        move |u: f32, v: f32| {
            let half = hx * v;
            let x = (u * 2.0 - 1.0) * half;
            Vec3::new(
                x,
                ridge(z) * (1.0 - v),
                z + bow * (v * PI).sin() * (1.0 - (u * 2.0 - 1.0).powi(2)),
            )
        }
    };
    b.tinted(raw * 0.93);
    b.add(
        Mat::Sailcloth,
        &cloth(8, 8, &end(-hz, 0.05), &|u, v| weathered(u, v, k + 5.0, 2.0)),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    for e in [-1.0f32, 1.0] {
        let flap = move |u: f32, v: f32| {
            // `u` from the middle seam out to the wall.
            let half = hx * v;
            let (x, z) = if open {
                // Gathered to the wall by a tie at waist height.
                let tie = 1.0 - 0.55 * (-((v - 0.55) / 0.22).powi(2)).exp();
                let folds = 0.05 * (u * 14.0 + v * 3.0).sin() * v;
                (
                    half * (1.0 - (1.0 - u) * 0.42 * tie),
                    0.16 * (1.0 - u) * (v * PI).sin() + folds,
                )
            } else {
                let hang = 0.012 * (u * 9.0 + v * 5.0 + k).sin();
                (
                    half * (u * 0.985 + 0.015),
                    0.05 * (v * PI).sin() * (1.0 - u) + hang,
                )
            };
            Vec3::new(e * x, ridge(hz) * (1.0 - v), hz + z)
        };
        b.tinted(raw * 0.97);
        b.add(
            Mat::Sailcloth,
            &cloth(8, 9, &flap, &|u, v| weathered(u, v, k + e * 3.0, 1.0)),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
        if !open {
            // Toggles down the seam.
            for i in 1..5 {
                let v = 0.25 + i as f32 * 0.13;
                b.tinted(Vec3::splat(0.4));
                let y = ridge(hz) * (1.0 - v);
                b.rod(
                    Mat::Rope,
                    Vec3::new(-0.05, y, hz + 0.055),
                    Vec3::new(0.05, y + 0.01, hz + 0.055),
                    0.007,
                    4,
                );
            }
        }
    }
    // Two poles with the ridge pole across them, its ends standing out.
    for z in [-hz + 0.03, hz - 0.03] {
        grain(b, 0.55, 0.75);
        b.rod(
            Mat::Beam,
            Vec3::new(0.0, 0.0, z),
            Vec3::new(0.0, h + 0.13, z),
            0.032,
            7,
        );
        guy(
            b,
            Vec3::new(0.0, h, z),
            Vec3::new(b.rng.s() * 0.2, 0.0, z * 1.62),
        );
    }
    grain(b, 0.5, 0.7);
    b.rod(
        Mat::Beam,
        Vec3::new(0.0, h - 0.01, -hz - 0.16),
        Vec3::new(0.0, h - 0.01, hz + 0.16),
        0.026,
        6,
    );
    if open {
        // Straw, a blanket on it, a rolled one for the head and a bag.
        b.tinted(Vec3::new(0.95, 0.86, 0.62));
        b.soft(
            Mat::Hay,
            Vec3::new(0.86, 0.13, d - 0.7),
            0.05,
            Vec3::new(-hx * 0.42, 0.07, -0.1),
            Quat::IDENTITY,
        );
        let dye = Vec3::from_array(DYES[p.seed as usize % DYES.len()]);
        b.tinted(dye * 1.2);
        b.soft(
            Mat::Wool,
            Vec3::new(0.8, 0.08, d - 1.3),
            0.035,
            Vec3::new(-hx * 0.42, 0.16, 0.12),
            Quat::from_rotation_y(0.04),
        );
        b.tinted(Vec3::new(0.7, 0.62, 0.5));
        b.rod(
            Mat::Wool,
            Vec3::new(-hx * 0.42 - 0.3, 0.24, -hz + 0.62),
            Vec3::new(-hx * 0.42 + 0.3, 0.24, -hz + 0.62),
            0.1,
            9,
        );
        b.tinted(Vec3::new(0.62, 0.46, 0.32));
        b.soft(
            Mat::Canvas,
            Vec3::new(0.36, 0.42, 0.3),
            0.12,
            Vec3::new(hx * 0.45, 0.21, -hz * 0.4),
            Quat::from_rotation_y(0.5),
        );
    }
    b.plain();
    // Walls one bumps into; the door of an open one stays free.
    for e in [-1.0f32, 1.0] {
        let lean = (hx / h).atan();
        b.solid(
            Mat::Canvas,
            Vec3::new(0.06, h.hypot(hx), d),
            Vec3::new(e * hx * 0.5, h * 0.5, 0.0),
            Quat::from_rotation_z(e * lean),
        );
    }
    b.solid(
        Mat::Canvas,
        Vec3::new(w * 0.6, h * 0.8, 0.06),
        Vec3::new(0.0, h * 0.4, -hz),
        Quat::IDENTITY,
    );
    if !open {
        b.solid(
            Mat::Canvas,
            Vec3::new(w * 0.6, h * 0.8, 0.06),
            Vec3::new(0.0, h * 0.4, hz),
            Quat::IDENTITY,
        );
    }
}

/// The commander's: a round tent of dyed cloth as high as a cottage's eaves, its roof drawn up
/// to a gilded ball, scallops along the eave, the door held open toward +z.
pub fn pavilion(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (r, h) = (s.x.min(s.z).max(2.6) * 0.5, s.y.max(3.0));
    let eave = h * 0.47;
    const PANELS: usize = 14;
    let k = b.rng.range(0.0, 20.0);
    let pick = p.seed as usize % 25;
    let first = Vec3::from_array(DYES[pick % DYES.len()]);
    let raw = Vec3::new(0.74, 0.67, 0.54);
    let second = if p.flags & PAVILION_STRIPED != 0 {
        raw
    } else {
        first * 0.86
    };
    // Angles run from the door (+z) round and back to it.
    let on = move |a: f32, rad: f32, y: f32| Vec3::new(a.sin() * rad, y, a.cos() * rad);
    for i in 0..PANELS {
        let color = if i % 2 == 0 { first } else { second };
        let step = TAU / PANELS as f32;
        let (a0, a1) = (step * (i as f32 - 0.5), step * (i as f32 + 0.5));
        // The roof's gore: hollow between the seams and drawn up toward the peak.
        let gore = move |u: f32, v: f32| {
            let a = a0 + (a1 - a0) * u;
            let sag = 1.0 - 0.035 * (u * PI).sin() * (v * PI).sin();
            let y = eave + (h - eave) * (1.0 - v).powf(1.32) - 0.05 * (u * PI).sin() * v;
            on(a, (r + 0.16) * v * sag, y)
        };
        b.tinted(color * 1.05);
        b.add(
            Mat::Sailcloth,
            &cloth(4, 10, &gore, &|u, v| {
                weathered(u, v * 0.7, k + i as f32, 1.0) * (0.9 + 0.12 * v)
            }),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
        // The valance: a scallop to each half panel, edged in the other colour.
        let hang = move |u: f32, v: f32| {
            let a = a0 + (a1 - a0) * u;
            let tongue = 0.55 + 0.45 * (u * TAU).sin().abs().sqrt();
            on(
                a,
                r + 0.16 + 0.02 * v,
                eave - 0.05 * (u * PI).sin() - 0.3 * v * tongue,
            )
        };
        b.tinted(if i % 2 == 0 { raw * 0.95 } else { first });
        b.add(
            Mat::Sailcloth,
            &cloth(8, 2, &hang, &|_, v| Vec3::splat(1.0 - 0.18 * v)),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
        // The wall, a fold between every two pegs. The door's panel is drawn aside.
        let wall = move |u: f32, v: f32| {
            let mut a = a0 + (a1 - a0) * u;
            if i == 0 {
                // Both halves of it gather at their seam.
                let out = if u < 0.5 { a0 } else { a1 };
                let keep = 0.3 - 0.14 * (-((v - 0.5) / 0.2).powi(2)).exp();
                a = out + (a - out) * keep;
            }
            let fold = 0.03 * (u * TAU * 1.5 + k).sin() * (0.3 + v);
            on(a, r + fold, (eave - 0.02) * (1.0 - v) + 0.02)
        };
        b.tinted(color * 0.96);
        let nets: &[(f32, f32)] = if i == 0 {
            &[(0.0, 0.499), (0.501, 1.0)]
        } else {
            &[(0.0, 1.0)]
        };
        for &(from, to) in nets {
            let part = move |u: f32, v: f32| wall(from + (to - from) * u, v);
            b.add(
                Mat::Sailcloth,
                &cloth(8, 6, &part, &|u, v| weathered(u, v, k - i as f32, 1.0)),
                Vec3::ZERO,
                Quat::IDENTITY,
            );
        }
        // A line out from every seam, clear of the door.
        let a = a1;
        if i != 0 && i != PANELS - 1 {
            guy(b, on(a, r + 0.15, eave), on(a, r + 1.15, 0.0));
        }
        b.plain();
        if i != 0 {
            let mid = (a0 + a1) * 0.5;
            b.solid(
                Mat::Canvas,
                Vec3::new(2.0 * r * (step * 0.5).tan(), eave, 0.08),
                on(mid, r, eave * 0.5),
                Quat::from_rotation_y(mid),
            );
        }
    }
    // The pole, the ball on it and a pennon.
    grain(b, 0.6, 0.75);
    b.rod(Mat::Beam, Vec3::ZERO, Vec3::Y * (h + 0.5), 0.05, 9);
    b.solid(
        Mat::Beam,
        Vec3::new(0.1, h, 0.1),
        Vec3::Y * h * 0.5,
        Quat::IDENTITY,
    );
    b.plain();
    b.ball(Mat::Gilt, 0.1, Vec3::Y * (h + 0.1), 12);
    b.ball(Mat::Gilt, 0.05, Vec3::Y * (h + 0.52), 8);
    let turn = b.rng.f() * TAU;
    let pennon = move |u: f32, v: f32| {
        let along = u * 0.95;
        let half = 0.17 * (1.0 - u * 0.86);
        Vec3::new(
            turn.cos() * along - turn.sin() * 0.06 * (u * 7.0).sin() * u,
            h + 0.35 + (0.5 - v) * 2.0 * half - 0.1 * u * u,
            turn.sin() * along + turn.cos() * 0.06 * (u * 7.0).sin() * u,
        )
    };
    b.tinted(first * 1.15);
    b.add(
        Mat::Sailcloth,
        &cloth(12, 3, &pennon, &|u, _| Vec3::splat(1.0 - 0.1 * u)),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    // A rug and a camp table with a map on it, to be seen through the door.
    b.tinted(first * 0.9 + Vec3::splat(0.05));
    b.soft(
        Mat::Wool,
        Vec3::new(r * 1.1, 0.03, r * 0.9),
        0.012,
        Vec3::new(0.0, 0.02, 0.1),
        Quat::IDENTITY,
    );
    grain(b, 0.6, 0.8);
    b.bevel(
        Mat::Planks,
        Vec3::new(1.3, 0.05, 0.75),
        Vec3::new(0.0, 0.76, -r * 0.42),
        Quat::IDENTITY,
    );
    for (x, z) in [(-0.52, -0.26), (0.52, -0.26), (-0.52, 0.26), (0.52, 0.26)] {
        grain(b, 0.5, 0.7);
        b.beam(
            Mat::Beam,
            Vec3::new(x, 0.02, -r * 0.42 + z),
            Vec3::new(x * 0.8, 0.74, -r * 0.42 - z),
            0.045,
            0.03,
        );
    }
    b.tinted(Vec3::new(1.0, 0.93, 0.76));
    b.cube_r(
        Mat::Paper,
        Vec3::new(0.72, 0.004, 0.5),
        Vec3::new(0.08, 0.789, -r * 0.42),
        Quat::from_rotation_y(0.16),
    );
    b.plain();
}

/// A fire in a ring of stones, a kettle over it from three poles.
pub fn campfire(p: &KitPiece, b: &mut Builder) {
    // Ash, and burnt ground round it.
    b.tinted(Vec3::splat(0.32));
    let k = b.rng.range(0.0, 9.0);
    let bed = move |u: f32, v: f32| {
        let (a, r) = (u * TAU, v * 0.86);
        let lump = 0.014 * (a * 5.0 + k).sin() * (r * 9.0).sin();
        let y = 0.07 * (1.0 - (r / 0.6).powi(2)).max(0.0) + lump * (1.0 - v) + 0.012 - 0.03 * v;
        Vec3::new(a.sin() * r, y, a.cos() * r)
    };
    b.add(
        Mat::Soil,
        &cloth(28, 7, &bed, &|_, v| {
            Vec3::splat(1.6 - 1.1 * (v * 1.6).min(1.0))
        }),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    let n = 13;
    for i in 0..n {
        let a = TAU * (i as f32 + b.rng.s() * 0.18) / n as f32;
        let s = b.rng.range(0.15, 0.25);
        let r = 0.55 + b.rng.s() * 0.03;
        let t = b.rng.range(0.5, 0.95);
        // (Black toward the fire is black all over in time.)
        b.tinted(Vec3::new(t, t * 0.97, t * 0.93));
        b.soft(
            Mat::Footing,
            Vec3::new(s * 1.25, s * 0.85, s),
            s * 0.3,
            Vec3::new(a.sin() * r, s * 0.3, a.cos() * r),
            Quat::from_rotation_y(a + b.rng.s() * 0.4) * Quat::from_rotation_z(b.rng.s() * 0.25),
        );
    }
    // Billets leant together, charred to the middle, and embers between them.
    for i in 0..7 {
        let a = TAU * (i as f32 + b.rng.s() * 0.25) / 7.0;
        let out = Vec3::new(a.sin(), 0.0, a.cos());
        let foot = out * b.rng.range(0.3, 0.44) + Vec3::Y * 0.05;
        let top = out * -0.05 + Vec3::Y * b.rng.range(0.3, 0.42);
        let r = b.rng.range(0.03, 0.05);
        b.tinted(Vec3::splat(0.62));
        b.rod(Mat::Bark, foot, foot.lerp(top, 0.45), r, 7);
        b.tinted(Vec3::splat(0.16));
        b.rod(Mat::Bark, foot.lerp(top, 0.42), top, r * 0.92, 7);
    }
    for _ in 0..34 {
        let (a, r) = (b.rng.range(0.0, TAU), b.rng.f().sqrt() * 0.32);
        let s = b.rng.range(0.03, 0.06);
        b.tinted(Vec3::splat(b.rng.range(0.3, 1.0)));
        b.cube_r(
            Mat::Ember,
            Vec3::new(s, s * 0.7, s * 0.9),
            Vec3::new(a.sin() * r, 0.09 + 0.05 * (0.32 - r), a.cos() * r),
            Quat::from_rotation_y(a * 5.0),
        );
    }
    b.plain();
    for (turn, w, h, i) in [
        (0.2f32, 0.62f32, 0.78f32, 1u8),
        (1.25, 0.56, 0.66, 5),
        (2.3, 0.6, 0.72, 9),
    ] {
        fire_sheet(b, Vec3::Y * 0.1, w, h, turn, i);
    }
    if p.flags & FIRE_BARE == 0 {
        // Three poles, a chain and the kettle, clear over the flames.
        let head = Vec3::new(0.0, 1.62, 0.0);
        for i in 0..3 {
            let a = TAU * i as f32 / 3.0 + 0.5;
            let foot = Vec3::new(a.sin() * 0.86, 0.0, a.cos() * 0.86);
            grain(b, 0.45, 0.65);
            b.rod(Mat::Beam, foot, head + (head - foot) * 0.13, 0.026, 7);
        }
        b.tinted(Vec3::splat(0.8));
        for y in [1.58f32, 1.62, 1.66] {
            b.add(
                Mat::Rope,
                &torus(0.06, 0.013, 10),
                Vec3::Y * y,
                Quat::IDENTITY,
            );
        }
        b.plain();
        b.rod(Mat::Iron, Vec3::Y * 1.56, Vec3::Y * 1.22, 0.009, 5);
        for e in [-1.0f32, 1.0] {
            b.rod(
                Mat::Iron,
                Vec3::Y * 1.22,
                Vec3::new(e * 0.2, 1.05, 0.0),
                0.009,
                5,
            );
        }
        b.add(
            Mat::Iron,
            &cylinder(0.15, 0.22, 0.2, 16),
            Vec3::Y * 0.94,
            Quat::IDENTITY,
        );
        b.add(
            Mat::Iron,
            &torus(0.222, 0.015, 18),
            Vec3::Y * 1.04,
            Quat::IDENTITY,
        );
        b.tinted(Vec3::new(1.9, 1.2, 0.6));
        b.add(
            Mat::Liquor,
            &cylinder(0.2, 0.2, 0.006, 14),
            Vec3::Y * 1.01,
            Quat::IDENTITY,
        );
    }
    b.plain();
    b.solid(
        Mat::Stone,
        Vec3::new(1.1, 0.3, 1.1),
        Vec3::Y * 0.12,
        Quat::IDENTITY,
    );
}

/// Half a log to sit on, on two round billets.
pub fn log_seat(p: &KitPiece, b: &mut Builder) {
    let len = p.size().x.max(0.8);
    let r = 0.19;
    for e in [-1.0f32, 1.0] {
        grain(b, 0.5, 0.75);
        let x = e * (len * 0.5 - 0.28);
        b.rod(
            Mat::Bark,
            Vec3::new(x, 0.09, -0.24),
            Vec3::new(x, 0.09, 0.24),
            0.1,
            9,
        );
    }
    // The bark's round below, the hewn face above.
    b.vary(0.1);
    let round = move |u: f32, v: f32| {
        let a = PI * v;
        let knot = 1.0 + 0.04 * (u * 23.0 + v * 5.0).sin();
        Vec3::new(
            (u - 0.5) * len,
            0.42 - a.sin() * r * 1.15 * knot,
            -a.cos() * r * knot,
        )
    };
    b.add(
        Mat::Bark,
        &cloth(10, 8, &round, &|_, _| Vec3::splat(0.85)),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    grain(b, 0.75, 0.95);
    b.bevel(
        Mat::Planks,
        Vec3::new(len, 0.03, r * 2.0),
        Vec3::new(0.0, 0.425, 0.0),
        Quat::IDENTITY,
    );
    let ends: Vec<Vec2> = (0..=8)
        .map(|i| {
            let a = PI * i as f32 / 8.0;
            Vec2::new(-a.cos() * r, -a.sin() * r * 1.15)
        })
        .collect();
    for e in [-1.0f32, 1.0] {
        b.prism(
            Mat::Planks,
            &ends,
            0.02,
            Vec3::new(e * (len * 0.5 - 0.005), 0.42, 0.0),
            Quat::from_rotation_y(e * FRAC_PI_2),
        );
    }
    b.plain();
    b.solid(
        Mat::Beam,
        Vec3::new(len, 0.44, 0.38),
        Vec3::Y * 0.22,
        Quat::IDENTITY,
    );
}

/// One stake: a barked trunk with a hewn point, `STAKED` deep in the ground.
fn stake(b: &mut Builder, x: f32, z: f32, tall: f32, r: f32) {
    let lean = Vec3::new(b.rng.s() * 0.04, 0.0, b.rng.s() * 0.035);
    let foot = Vec3::new(x, -STAKED, z) - lean * 0.4;
    let neck = Vec3::new(x, tall - r * 2.6, z) + lean;
    let t = b.rng.range(0.55, 0.95);
    let grey = b.rng.f() * 0.12;
    b.tinted(Vec3::new(t, t * (0.96 + grey * 0.3), t * (0.9 + grey)));
    b.rod(Mat::Bark, foot, neck, r, 8);
    // The point, fresh wood gone grey.
    let axis = (neck - foot).normalize();
    grain(b, 0.62, 0.95);
    b.add(
        Mat::Planks,
        &cylinder(r * 1.0, 0.012, r * 2.7, 8),
        neck + axis * (r * 1.33),
        Quat::from_rotation_arc(Vec3::Y, axis),
    );
}

/// A run of sharpened stakes along x (its length), a rail lashed behind them; or the gate in
/// it: two great posts, a beam across and two leaves standing open.
pub fn palisade(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, h) = (s.x.max(1.0), s.y.max(1.6));
    let gate = p.flags & PALISADE_GATE != 0;
    let clear = if gate { 3.4f32.min(len - 0.8) } else { 0.0 };
    let n = (len / 0.235).round().max(2.0) as usize;
    let step = len / n as f32;
    for i in 0..n {
        let x = -len * 0.5 + step * (i as f32 + 0.5);
        if gate && x.abs() < clear * 0.5 + 0.3 {
            continue;
        }
        let tall = h + b.rng.s() * 0.16;
        let r = step * b.rng.range(0.46, 0.55);
        stake(b, x, b.rng.s() * 0.025, tall, r);
    }
    // Rails inside (-z), lashed to every few stakes.
    let runs: Vec<(f32, f32)> = if gate {
        vec![
            (-len * 0.5, -clear * 0.5 - 0.2),
            (clear * 0.5 + 0.2, len * 0.5),
        ]
    } else {
        vec![(-len * 0.5, len * 0.5)]
    };
    for &(from, to) in &runs {
        if to - from < 0.4 {
            continue;
        }
        for y in [h * 0.32, h * 0.72] {
            grain(b, 0.5, 0.7);
            b.rod(
                Mat::Beam,
                Vec3::new(from + 0.02, y, -0.18),
                Vec3::new(to - 0.02, y + b.rng.s() * 0.04, -0.18),
                0.055,
                7,
            );
            let ties = ((to - from) / 0.95).ceil() as usize;
            for i in 0..ties {
                let x = from + (to - from) * (i as f32 + 0.5) / ties as f32;
                b.tinted(Vec3::splat(b.rng.range(0.7, 0.95)));
                for dy in [-0.035f32, 0.02] {
                    b.add(
                        Mat::Rope,
                        &torus(0.15, 0.014, 10),
                        Vec3::new(x, y + dy, -0.08),
                        Quat::from_rotation_z(0.2 * dy.signum()),
                    );
                }
            }
        }
        b.plain();
        b.solid(
            Mat::Beam,
            Vec3::new(to - from, h + STAKED, 0.3),
            Vec3::new((from + to) * 0.5, (h - STAKED) * 0.5, -0.03),
            Quat::IDENTITY,
        );
    }
    if !gate {
        return;
    }
    for e in [-1.0f32, 1.0] {
        let x = e * (clear * 0.5 + 0.14);
        stake(b, x, 0.0, h + 1.15, 0.17);
        b.plain();
        b.solid(
            Mat::Beam,
            Vec3::new(0.36, h + 1.0, 0.36),
            Vec3::new(x, h * 0.5 + 0.5, 0.0),
            Quat::IDENTITY,
        );
        // Its leaf, swung in: boards on two ledges and a brace.
        let wide = clear * 0.5 - 0.06;
        let hinge = Vec3::new(e * (clear * 0.5 - 0.04), 0.0, -0.16);
        let swing = e * -1.25 + if e > 0.0 { PI } else { 0.0 } + b.rng.s() * 0.12;
        b.at(hinge, Quat::from_rotation_y(swing), |b| {
            let boards = 7;
            let each = wide / boards as f32;
            for i in 0..boards {
                grain(b, 0.5, 0.75);
                let tall = h * 0.86 + b.rng.s() * 0.04;
                b.bevel(
                    Mat::Planks,
                    Vec3::new(each - 0.012, tall, 0.05),
                    Vec3::new(each * (i as f32 + 0.5), 0.12 + tall * 0.5, 0.0),
                    Quat::IDENTITY,
                );
            }
            for y in [0.5f32, h * 0.72] {
                grain(b, 0.45, 0.6);
                b.bevel(
                    Mat::Beam,
                    Vec3::new(wide, 0.14, 0.06),
                    Vec3::new(wide * 0.5, y, 0.055),
                    Quat::IDENTITY,
                );
                b.plain();
                b.cube(
                    Mat::Iron,
                    Vec3::new(wide * 0.6, 0.045, 0.012),
                    Vec3::new(wide * 0.3, y, 0.092),
                );
            }
            grain(b, 0.45, 0.6);
            b.beam(
                Mat::Beam,
                Vec3::new(0.08, 0.56, 0.055),
                Vec3::new(wide - 0.08, h * 0.7, 0.055),
                0.055,
                0.12,
            );
            b.plain();
            b.solid(
                Mat::Planks,
                Vec3::new(wide, h * 0.86, 0.1),
                Vec3::new(wide * 0.5, 0.1 + h * 0.43, 0.02),
                Quat::IDENTITY,
            );
        });
    }
    // The beam over the gate, a skull's place taken by a shield board.
    grain(b, 0.5, 0.65);
    b.rod(
        Mat::Beam,
        Vec3::new(-clear * 0.5 - 0.62, h + 0.62, -0.16),
        Vec3::new(clear * 0.5 + 0.62, h + 0.66, -0.16),
        0.11,
        9,
    );
    for e in [-1.0f32, 1.0] {
        b.tinted(Vec3::splat(0.85));
        for y in [-0.05f32, 0.0, 0.05] {
            b.add(
                Mat::Rope,
                &torus(0.2, 0.017, 12),
                Vec3::new(e * (clear * 0.5 + 0.14), h + 0.64 + y, -0.07),
                Quat::from_rotation_z(e * 0.3),
            );
        }
    }
    b.plain();
}

/// Where a lookout of this size has its ladder: its foot, and its head a metre over the boards.
pub(crate) fn lookout_ladder(size: Vec3) -> (Vec3, Vec3) {
    let (w, h) = (size.x.max(2.2), size.y.max(5.0));
    let foot = (w * 0.5 - 0.12) * 1.42;
    (
        Vec3::new(0.0, 0.0, -foot - 0.95),
        Vec3::new(0.0, h - LOOKOUT + 1.0, -w * 0.5 + 0.08),
    )
}

/// A watch tower of round timber: four raking legs with crossed braces, a platform to look out
/// from, boards to stand behind, a shingled cap, and a ladder up its -z side.
pub fn watch_tower(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h) = (s.x.max(2.2), s.y.max(5.0));
    let deck = h - LOOKOUT;
    let top = w * 0.5 - 0.12;
    let foot = top * 1.42;
    let leg = |ex: f32, ez: f32, y: f32| {
        let r = foot + (top - foot) * (y / deck).min(1.0);
        Vec3::new(ex * r, y, ez * r)
    };
    let corners = [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let round = |b: &mut Builder, a: Vec3, c: Vec3, r: f32| {
        let t = b.rng.range(0.55, 0.85);
        b.tinted(Vec3::new(t, t * 0.97, t * 0.93));
        b.rod(Mat::Bark, a, c, r, 8);
    };
    for (i, &(ex, ez)) in corners.iter().enumerate() {
        let (low, high) = (leg(ex, ez, -0.9), leg(ex, ez, deck));
        round(b, low, high, 0.13);
        round(b, high, Vec3::new(high.x, h - 0.42, high.z), 0.075);
        b.plain();
        let mid = (leg(ex, ez, 0.0) + high) * 0.5;
        b.solid(
            Mat::Beam,
            Vec3::new(0.26, (high - leg(ex, ez, 0.0)).length(), 0.26),
            mid,
            Quat::from_rotation_arc(Vec3::Y, (high - leg(ex, ez, 0.0)).normalize()),
        );
        // Crossed braces in every bay of the side to the next leg, but where the ladder goes.
        let (nx, nz) = corners[(i + 1) % 4];
        let bays = ((deck / 2.4).round() as usize).max(1);
        for j in 0..bays {
            let (y0, y1) = (
                deck * j as f32 / bays as f32 + 0.25,
                deck * (j + 1) as f32 / bays as f32 - 0.2,
            );
            round(b, leg(ex, ez, y1), leg(nx, nz, y1), 0.06);
            if i == 0 {
                continue;
            }
            round(b, leg(ex, ez, y0), leg(nx, nz, y1), 0.05);
            round(b, leg(nx, nz, y0), leg(ex, ez, y1), 0.05);
            b.tinted(Vec3::splat(0.82));
            let mid = (leg(ex, ez, y0) + leg(nx, nz, y1)) * 0.5;
            b.add(
                Mat::Rope,
                &torus(0.075, 0.016, 9),
                mid,
                Quat::from_rotation_x(0.8),
            );
        }
    }
    // The platform: joists standing out, boards with a gap here and there.
    let half = w * 0.5 + 0.22;
    for z in [-top, 0.0, top] {
        round(
            b,
            Vec3::new(-half - 0.14, deck + 0.02, z),
            Vec3::new(half + 0.14, deck + 0.02, z),
            0.075,
        );
    }
    let boards = (half * 2.0 / 0.24).round() as usize;
    for i in 0..boards {
        let x = -half + half * 2.0 * (i as f32 + 0.5) / boards as f32;
        // The hatch the ladder comes up through.
        let hatch = x.abs() < 0.42;
        let z0 = if hatch { -half + 0.95 } else { -half };
        grain(b, 0.5, 0.8);
        let long = half - z0 + b.rng.s() * 0.04;
        b.bevel(
            Mat::Planks,
            Vec3::new(half * 2.0 / boards as f32 - 0.014, 0.05, long),
            Vec3::new(x, deck + 0.12, z0 + long * 0.5),
            Quat::IDENTITY,
        );
    }
    b.plain();
    let floor = deck + 0.1;
    b.solid(
        Mat::Planks,
        Vec3::new(half * 2.0, 0.1, half * 2.0 - 0.95),
        Vec3::new(0.0, floor, 0.475),
        Quat::IDENTITY,
    );
    for e in [-1.0f32, 1.0] {
        b.solid(
            Mat::Planks,
            Vec3::new(half - 0.42, 0.1, 0.95),
            Vec3::new(e * (half + 0.42) * 0.5, floor, -half + 0.475),
            Quat::IDENTITY,
        );
    }
    // Boards to stand behind, chest high, their heads uneven.
    let breast = 1.05;
    for side in 0..4 {
        let turn = Quat::from_rotation_y(FRAC_PI_2 * side as f32);
        let n = (half * 2.0 / 0.2) as usize;
        for i in 0..n {
            let x = -half + half * 2.0 * (i as f32 + 0.5) / n as f32;
            // (Side 2 faces -z: the ladder's way in stays open.)
            if side == 2 && x.abs() < 0.45 {
                continue;
            }
            grain(b, 0.48, 0.78);
            let tall = breast + b.rng.s() * 0.06;
            b.at(Vec3::ZERO, turn, |b| {
                b.bevel(
                    Mat::Planks,
                    Vec3::new(half * 2.0 / n as f32 - 0.012, tall, 0.035),
                    Vec3::new(x, deck + 0.13 + tall * 0.5, half - 0.05),
                    Quat::from_rotation_z(b.rng.s() * 0.012),
                );
            });
        }
        let gaps: &[(f32, f32)] = if side == 2 {
            &[(-1.0, -0.45), (0.45, 1.0)]
        } else {
            &[(-1.0, 1.0)]
        };
        for &(from, to) in gaps {
            let (from, to) = (
                if from <= -1.0 { -half } else { from },
                if to >= 1.0 { half } else { to },
            );
            let mid = turn * Vec3::new((from + to) * 0.5, deck + 0.13 + breast * 0.5, half - 0.05);
            b.plain();
            b.solid(Mat::Planks, Vec3::new(to - from, breast, 0.07), mid, turn);
            grain(b, 0.45, 0.6);
            b.at(Vec3::ZERO, turn, |b| {
                b.bevel(
                    Mat::Beam,
                    Vec3::new(to - from, 0.07, 0.07),
                    Vec3::new((from + to) * 0.5, deck + 0.13 + breast - 0.12, half - 0.1),
                    Quat::IDENTITY,
                );
            });
        }
    }
    // A hipped cap of shingles on the four posts, a little askew.
    let (eave, rise) = (h - 0.45, 1.0f32);
    let over = half + 0.32;
    b.at(
        Vec3::Y * eave,
        Quat::from_rotation_z(b.rng.s() * 0.02) * Quat::from_rotation_y(b.rng.s() * 0.03),
        |b| {
            for side in 0..4 {
                let turn = Quat::from_rotation_y(FRAC_PI_2 * side as f32);
                let slope = rise.atan2(over);
                let long = rise.hypot(over);
                let rows = 9;
                b.at(Vec3::ZERO, turn, |b| {
                    for r in 0..rows {
                        let v = r as f32 / rows as f32;
                        let wide = over * (1.0 - v);
                        let each = long / rows as f32;
                        let n = ((wide * 2.0) / 0.2).ceil().max(1.0) as usize;
                        for i in 0..n {
                            let w = wide * 2.0 / n as f32;
                            let x = -wide + w * (i as f32 + 0.5);
                            let up = v * long + each * 0.55;
                            let at = Vec3::new(x, up * slope.sin() + 0.03, over - up * slope.cos());
                            let t = b.rng.range(0.7, 1.05);
                            b.tinted(Vec3::new(t, t * 0.98, t * 0.95));
                            b.cube_r(
                                Mat::Shingle,
                                Vec3::new(w - 0.012, 0.03, each * 1.35),
                                at,
                                Quat::from_rotation_x(slope - 0.09),
                            );
                        }
                    }
                });
            }
            grain(b, 0.5, 0.65);
            b.rod(
                Mat::Beam,
                Vec3::Y * (rise - 0.15),
                Vec3::Y * (rise + 0.75),
                0.04,
                7,
            );
        },
    );
    b.plain();
    b.solid(
        Mat::Shingle,
        Vec3::new(over * 2.0, 0.2, over * 2.0),
        Vec3::Y * (eave + 0.1),
        Quat::IDENTITY,
    );
    // The ladder up into the hatch.
    let (low, high) = lookout_ladder(s);
    for e in [-1.0f32, 1.0] {
        let x = Vec3::X * (e * 0.24);
        round(b, low + x - Vec3::Y * 0.2, high + x, 0.036);
    }
    let rungs = ((high - low).length() / 0.3) as usize;
    for i in 1..rungs {
        let at = low.lerp(high, i as f32 / rungs as f32);
        grain(b, 0.5, 0.75);
        b.rod(
            Mat::Beam,
            at - Vec3::X * 0.27,
            at + Vec3::X * 0.27,
            0.022,
            6,
        );
    }
    b.plain();
}
