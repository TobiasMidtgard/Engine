//! What makes a castle's walls look as old as they are: stones of more than one bed, rain
//! streaks under everything that stands out, damp and green at the foot, moss on what lies
//! flat; and what the masons and the garrison left on them: the holes their scaffold stood in,
//! arrow loops in dressed frames, buttresses, a privy on corbels, a timber gallery over the
//! battlements, ivy.
//!
//! A wall's face is at `z` and looks to +z, its foot is at the height 0.

use std::f32::consts::FRAC_PI_2;

use engine_core::math::{Quat, Vec2, Vec3};

use super::aloft::{oak, planks};
use crate::build::Builder;
use crate::house::waves;
use crate::mats::Mat;

/// The shade of the next dressed stone: most are of one bed; some are of another, darker,
/// warmer or bluer, and a few were put in new.
pub(super) fn stone(b: &mut Builder) {
    let bed = match b.rng.f() {
        r if r < 0.09 => Vec3::new(0.72, 0.7, 0.68),
        r if r < 0.17 => Vec3::new(1.04, 0.92, 0.76),
        r if r < 0.25 => Vec3::new(0.82, 0.88, 0.94),
        r if r < 0.29 => Vec3::new(1.2, 1.18, 1.14),
        _ => Vec3::ONE,
    };
    b.vary(0.1);
    b.tint *= bed;
}

/// What the weather has done to the stone at `p`, whose face looks to `n`: rain has run down
/// from each of the heights `tops` and from `stains` (where along x, how high, how wide).
fn weathered(p: Vec3, n: Vec3, tops: &[f32], stains: &[Vec3], off: Vec3) -> Vec3 {
    // (Streaks are the same all the way down: they go by where one stands, not how high.)
    let flat = Vec3::new(p.x, 0.0, p.z);
    let fine = waves(flat * 2.6 + off) * 0.6 + waves(flat * 5.3 - off) * 0.4;
    let broad = waves(p * 0.45 + off);
    let under = |top: f32, long: f32| {
        if p.y > top + 0.05 {
            return 0.0;
        }
        (1.0 - (top - p.y) / long).clamp(0.0, 1.0)
    };
    // Some streaks run further down than others.
    let mut wet = tops
        .iter()
        .map(|&t| under(t, 4.6 + 2.2 * fine))
        .fold(0.0, f32::max);
    wet = wet.powf(0.7) * ((fine + 0.3) * 1.9).clamp(0.0, 1.0);
    for s in stains {
        let beside = 1.0 - ((p.x - s.x).abs() / (s.z * 0.5)).min(1.0);
        wet = wet.max(under(s.y, 6.0).sqrt() * beside.sqrt());
    }
    let foot = 1.0 - ((p.y - 0.2 + 0.9 * broad + 0.7 * fine) / 2.4).clamp(0.0, 1.0);
    // Moss lies on whatever is flat, and creeps up from the foot on the damp side.
    let moss = if n.y > 0.6 {
        ((waves(p * 1.7 + off) + 0.6) * 1.6).clamp(0.0, 1.0)
    } else {
        ((broad + 0.4) * 1.7).clamp(0.0, 1.0) * foot.sqrt()
    };
    Vec3::new(0.94, 0.96, 1.0)
        * (1.0 + 0.2 * broad)
        * Vec3::ONE.lerp(Vec3::new(0.12, 0.125, 0.125), wet * 0.85)
        * Vec3::ONE.lerp(Vec3::new(0.22, 0.23, 0.2), foot * 0.85)
        * Vec3::ONE.lerp(Vec3::new(0.5, 0.78, 0.22), moss * 0.9)
}

/// Lays the weather on all the stone built so far (see [`weathered`]). Call it last.
pub(super) fn weather(b: &mut Builder, seed: u32, tops: &[f32], stains: &[Vec3]) {
    let off = Vec3::new(seed as f32 * 1.7, seed as f32 * 0.6, seed as f32 * 2.9);
    let stone = |mat: Mat| matches!(mat, Mat::Ashlar | Mat::Mortar | Mat::Footing);
    for (_, _, mesh) in b.meshes.iter_mut().filter(|(mat, ..)| stone(*mat)) {
        for v in &mut mesh.vertices {
            let t = weathered(v.position.into(), v.normal.into(), tops, stains, off);
            for (c, t) in v.color.iter_mut().zip(t.to_array()) {
                *c *= t;
            }
        }
    }
    // (A ruin is built anew out of its parts.)
    let of: Vec<bool> = b.meshes.iter().map(|(mat, ..)| stone(*mat)).collect();
    for part in b.parts.iter_mut().flatten().filter(|p| of[p.mesh]) {
        part.tint *= weathered(part.at, Vec3::ZERO, tops, stains, off);
    }
}

/// A square hole the scaffold's poles stood in.
pub(super) fn putlog(b: &mut Builder, at: Vec3, rot: Quat) {
    b.tinted(Vec3::splat(0.12));
    b.cube_r(Mat::Mortar, Vec3::new(0.12, 0.13, 0.05), at, rot);
    b.plain();
}

/// Rows of them along a wall, a little out of line.
pub(super) fn putlogs(b: &mut Builder, x0: f32, x1: f32, rows: &[f32], z: f32) {
    for &y in rows {
        let mut x = x0 + b.rng.range(0.6, 1.6);
        while x < x1 - 0.4 {
            // (Some were filled again.)
            if b.rng.f() < 0.55 {
                let at = Vec3::new(x, y + b.rng.s() * 0.03, z);
                putlog(b, at, Quat::IDENTITY);
            }
            x += b.rng.range(1.9, 2.5);
        }
    }
}

/// An arrow loop with a cross in a frame of dressed stones, its middle at `at`.
pub(super) fn arrow_loop(b: &mut Builder, at: Vec3, rot: Quat) {
    b.at(at, rot, |b| {
        for s in [-1.0f32, 1.0] {
            for (y, w) in [(-0.6, 0.3), (-0.2, 0.22), (0.2, 0.3), (0.6, 0.22)] {
                b.vary(0.08);
                b.bevel(
                    Mat::Ashlar,
                    Vec3::new(w, 0.385, 0.12),
                    Vec3::new(s * (0.05 + w * 0.5), y, 0.0),
                    Quat::IDENTITY,
                );
            }
        }
        for s in [-1.0f32, 1.0] {
            b.vary(0.08);
            b.bevel(
                Mat::Ashlar,
                Vec3::new(0.72, 0.24, 0.14),
                Vec3::new(0.0, s * 0.92, 0.01),
                Quat::IDENTITY,
            );
        }
        b.tinted(Vec3::splat(0.07));
        b.cube(
            Mat::Mortar,
            Vec3::new(0.1, 1.6, 0.06),
            Vec3::new(0.0, 0.0, -0.01),
        );
        b.cube(
            Mat::Mortar,
            Vec3::new(0.42, 0.09, 0.128),
            Vec3::new(0.0, 0.2, 0.0),
        );
        b.plain();
    });
}

/// A pier of stones against the wall at `x`, `w` wide, in two stages with sloped heads: the
/// lower to `mid`, the upper to `top`.
pub(super) fn buttress(b: &mut Builder, x: f32, z: f32, w: f32, mid: f32, top: f32) {
    // A slope of stone `deep` out from the wall and `high`.
    let head = |b: &mut Builder, y: f32, from: f32, deep: f32, high: f32| {
        b.vary(0.06);
        b.prism(
            Mat::Ashlar,
            &[
                Vec2::ZERO,
                Vec2::new(deep + 0.05, 0.0),
                Vec2::new(0.0, high),
            ],
            w + 0.08,
            Vec3::new(x, y, z + from),
            Quat::from_rotation_y(-FRAC_PI_2),
        );
    };
    for (y0, y1, deep, under) in [(0.0, mid, 1.05, 0.62), (mid, top, 0.62, 0.0)] {
        let n = ((y1 - y0) / 0.5).round().max(1.0) as usize;
        let ch = (y1 - y0) / n as f32;
        for k in 0..n {
            let y = y0 + ch * (k as f32 + 0.5);
            // One stone across, or two.
            let cut = if k % 2 == 0 {
                [0.0, w]
            } else {
                [w * b.rng.range(0.4, 0.6), 0.0]
            };
            let mut from = 0.0;
            for to in [cut[0], w] {
                if to - from < 0.05 {
                    continue;
                }
                stone(b);
                let jut = b.rng.range(0.0, 0.03);
                b.bevel(
                    Mat::Ashlar,
                    Vec3::new(to - from - 0.016, ch - 0.016, deep + jut),
                    Vec3::new(
                        x - w * 0.5 + (from + to) * 0.5,
                        y,
                        z + (deep + jut) * 0.5 - 0.02,
                    ),
                    Quat::IDENTITY,
                );
                from = to;
            }
        }
        head(
            b,
            y1,
            under - 0.02,
            deep - under,
            if under > 0.0 { 0.55 } else { 0.8 },
        );
    }
    b.plain();
    b.solid(
        Mat::Ashlar,
        Vec3::new(w, mid, 1.05),
        Vec3::new(x, mid * 0.5, z + 0.52),
        Quat::IDENTITY,
    );
    b.solid(
        Mat::Ashlar,
        Vec3::new(w, top - mid, 0.62),
        Vec3::new(x, (mid + top) * 0.5, z + 0.3),
        Quat::IDENTITY,
    );
}

/// The privy: a little room of stone on corbels, its roof under `top`. What it has done to the
/// wall below is up to [`weather`].
pub(super) fn privy(b: &mut Builder, x: f32, z: f32, top: f32) {
    let (w, h, d) = (1.35, 1.9, 0.75);
    let foot = top - h - 0.4;
    for k in 0..4 {
        stone(b);
        let y = foot + h * (k as f32 + 0.5) / 4.0;
        b.bevel(
            Mat::Ashlar,
            Vec3::new(w, h / 4.0 - 0.016, d),
            Vec3::new(x, y, z + d * 0.5 - 0.02),
            Quat::IDENTITY,
        );
    }
    for s in [-1.0f32, 1.0] {
        for k in 0..3 {
            stone(b);
            let out = d * (3 - k) as f32 / 3.4;
            b.bevel(
                Mat::Ashlar,
                Vec3::new(0.3, 0.23, out),
                Vec3::new(
                    x + s * (w * 0.5 - 0.17),
                    foot - 0.12 - 0.23 * k as f32,
                    z + out * 0.5 - 0.02,
                ),
                Quat::IDENTITY,
            );
        }
    }
    // A slab for a roof, tipped to throw the rain off, and a slit to breathe by.
    b.vary(0.06);
    b.prism(
        Mat::Ashlar,
        &[
            Vec2::ZERO,
            Vec2::new(d + 0.12, 0.0),
            Vec2::new(d + 0.12, 0.09),
            Vec2::new(0.0, 0.42),
        ],
        w + 0.16,
        Vec3::new(x, foot + h, z - 0.02),
        Quat::from_rotation_y(-FRAC_PI_2),
    );
    b.tinted(Vec3::splat(0.07));
    b.cube(
        Mat::Mortar,
        Vec3::new(0.1, 0.6, 0.03),
        Vec3::new(x, foot + h * 0.62, z + d - 0.02),
    );
    b.plain();
    b.solid(
        Mat::Ashlar,
        Vec3::new(w, h, d),
        Vec3::new(x, foot + h * 0.5, z + d * 0.5),
        Quat::IDENTITY,
    );
}

/// A hoard: a gallery of timber hung outside the battlements from `x0` to `x1`, its floor at
/// `y`, for who has to see the wall's foot. `z` is the outer face of the parapet, `wall` that
/// of the wall under it, `back` where its roof ends behind the parapet.
pub(super) fn hoard(b: &mut Builder, x0: f32, x1: f32, y: f32, z: f32, wall: f32, back: f32) {
    let (deep, front) = (1.25, 1.95);
    let (mid, long) = ((x0 + x1) * 0.5, x1 - x0);
    let out = z + deep;
    let n = (long / 1.7).round().max(1.0) as usize;
    for i in 0..=n {
        let x = x0 + 0.09 + (long - 0.18) * i as f32 / n as f32;
        // A beam out of the wall, a strut under it, a post and a rafter.
        oak(b);
        b.cube(
            Mat::Beam,
            Vec3::new(0.18, 0.2, out - wall + 0.3),
            Vec3::new(x, y - 0.1, (out + wall) * 0.5),
        );
        oak(b);
        b.rod(
            Mat::Beam,
            Vec3::new(x, y - 1.5, wall - 0.05),
            Vec3::new(x, y - 0.16, out - 0.12),
            0.085,
            6,
        );
        oak(b);
        b.cube(
            Mat::Beam,
            Vec3::new(0.16, front, 0.16),
            Vec3::new(x, y + front * 0.5, out - 0.08),
        );
        // And one on the walk, behind the battlements.
        oak(b);
        b.cube(
            Mat::Beam,
            Vec3::new(0.14, 2.8, 0.14),
            Vec3::new(x, y + 1.4, back + 0.16),
        );
    }
    // Its floor of boards along it, with a gap to drop things through.
    for k in 0..5 {
        planks(b);
        let zz = z + 0.32 + 0.2 * k as f32;
        b.cube(
            Mat::Planks,
            Vec3::new(long + b.rng.s() * 0.06, 0.045, 0.185),
            Vec3::new(mid, y + 0.022, zz),
        );
    }
    // Upright boards before it, a few of them short: the loops.
    let m = (long / 0.235).round().max(1.0) as usize;
    let w = long / m as f32;
    for i in 0..m {
        let x = x0 + w * (i as f32 + 0.5);
        planks(b);
        let drop = b.rng.range(0.05, 0.22);
        let looped = i % 6 == 3;
        for (lo, hi) in if looped {
            [(-drop, 0.95), (1.45, front)]
        } else {
            [(-drop, front), (0.0, 0.0)]
        } {
            if hi > lo {
                b.cube(
                    Mat::Planks,
                    Vec3::new(w - 0.012, hi - lo, 0.035),
                    Vec3::new(x, y + (lo + hi) * 0.5, out + 0.02 + b.rng.f() * 0.012),
                );
            }
        }
    }
    for yy in [0.5, front - 0.12] {
        oak(b);
        b.cube(
            Mat::Beam,
            Vec3::new(long, 0.14, 0.1),
            Vec3::new(mid, y + yy, out - 0.2),
        );
    }
    // Its ends, boarded too.
    for x in [x0 + 0.02, x1 - 0.02] {
        for k in 0..5 {
            planks(b);
            b.cube(
                Mat::Planks,
                Vec3::new(0.035, front - 0.05, 0.225),
                Vec3::new(x, y + front * 0.5, z + 0.14 + 0.235 * k as f32),
            );
        }
    }
    // The roof: boards along it, each lapped over the next one down.
    let (high, low) = (y + 2.85, y + front - 0.02);
    let (from, to) = (back, out + 0.32);
    let fall = ((high - low) / (to - from)).atan();
    let rows = 9;
    let wide = (to - from) / rows as f32 / fall.cos();
    for i in 0..rows {
        let t = (i as f32 + 0.5) / rows as f32;
        let mut x = x0 - 0.18;
        while x < x1 + 0.17 {
            let long = b.rng.range(1.8, 3.4).min(x1 + 0.18 - x);
            planks(b);
            b.cube_r(
                Mat::Planks,
                Vec3::new(long - 0.012, 0.04, wide + 0.07),
                Vec3::new(
                    x + long * 0.5,
                    high + (low - high) * t + 0.05,
                    from + (to - from) * t,
                ),
                Quat::from_rotation_x(fall - 0.06),
            );
            x += long;
        }
    }
    b.plain();
    b.solid(
        Mat::Planks,
        Vec3::new(long, 0.12, deep),
        Vec3::new(mid, y - 0.04, z + deep * 0.5),
        Quat::IDENTITY,
    );
    b.solid(
        Mat::Planks,
        Vec3::new(long, front, 0.1),
        Vec3::new(mid, y + front * 0.5, out),
        Quat::IDENTITY,
    );
    b.solid(
        Mat::Planks,
        Vec3::new(long + 0.3, 0.08, (to - from) / fall.cos()),
        Vec3::new(mid, (high + low) * 0.5 + 0.02, (from + to) * 0.5),
        Quat::from_rotation_x(fall),
    );
}

#[cfg(test)]
mod tests {
    use crate::mats::Mat;
    use crate::{KitPiece, Style};

    /// Neighbouring runs of a castle's wall differ, their feet are dark with damp, and what
    /// hangs on them stays on their outer side and off the ground's way.
    #[test]
    fn walls_are_weathered_and_no_two_alike() {
        let mut counts = Vec::new();
        for seed in 0..6 {
            let piece = KitPiece::new("curtain", Style::Castle)
                .sized([14.0, 8.0, 2.6])
                .seed(seed);
            let b = piece.build();
            counts.push(b.meshes.iter().map(|m| m.2.indices.len()).sum::<usize>() / 3);
            let shade = |lo: f32, hi: f32| {
                let stones = b.meshes.iter().filter(|m| m.0 == Mat::Ashlar);
                let (mut sum, mut n) = (0.0, 0);
                for v in stones.flat_map(|m| &m.2.vertices) {
                    if (lo..hi).contains(&v.position[1]) {
                        sum += v.color[1];
                        n += 1;
                    }
                }
                sum / n.max(1) as f32
            };
            let (foot, face) = (shade(0.0, 0.8), shade(2.5, 4.5));
            assert!(
                foot < face * 0.85,
                "seed {seed}: {foot} at the foot, {face}"
            );
            for v in b.meshes.iter().flat_map(|m| &m.2.vertices) {
                let [x, y, z] = v.position;
                assert!(x.abs() < 7.3 && y < 11.3, "seed {seed}: {x} {y} {z}");
                // (A timber gallery is over head height, and nothing comes out at the back.)
                let out = if y < 3.0 { 2.6 } else { 3.4 };
                assert!((-1.7..out).contains(&z), "seed {seed}: {x} {y} {z}");
            }
        }
        println!("triangles of a run of 14 m: {counts:?}");
        counts.sort_unstable();
        counts.dedup();
        assert_eq!(counts.len(), 6);
    }
}
