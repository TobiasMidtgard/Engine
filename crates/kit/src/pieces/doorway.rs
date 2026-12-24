//! What a house sets out at its front: clay pots with whatever its people grow in them, and a
//! shop's goods on a low trestle under its window.

use std::f32::consts::{PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::uv_sphere;

use super::aloft::{GREYED, oak, planks};
use super::garden::plant;
use super::home::{cask_of, cushion, lathe};
use super::hung::flower_pot;
use super::props::sack;
use super::square::wares;
use crate::build::Builder;
use crate::mats::Mat;
use crate::pattern::Art;
use crate::{KitPiece, Style};

/// How many arrangements of pots there are.
const POTS: u32 = 5;
/// The top of a shop's trestle, meters.
const TOP: f32 = 0.44;

/// Which of `n` kinds a seed picks: the next seed the next one, and so does the same seed in
/// its next layout (a layout is 25 seeds).
pub(super) fn kind_of(seed: u32, n: u32) -> u32 {
    (seed % 25 + seed / 25) % n
}

/// Clay pots by a door, `size.x` of the wall in all: a clipped bay tree on its stem, hollyhocks,
/// lavender or roses in the big ones, geraniums in the small ones before them.
pub fn door_pots(p: &KitPiece, b: &mut Builder) {
    let half = (p.size().x.clamp(0.7, 3.0) - 0.4) * 0.5;
    let kind = kind_of(p.seed, POTS);
    let flip = if b.rng.f() < 0.5 { -1.0 } else { 1.0 };
    let at = |x: f32, z: f32| Vec3::new(x * half * flip, 0.0, z);
    // (The big one at one end, what is lower toward the door.)
    let big = at(-0.85, -0.03);
    match kind {
        0 => bay_tree(b, big),
        1 => grown(b, big, 0.21, 0.36, 1, 0.78),
        2 => grown(b, big, 0.22, 0.33, 4, 0.8),
        3 => grown(b, big, 0.2, 0.38, 3, 0.85),
        _ => bay_tree(b, big),
    }
    let next = [0u8, 2, 5, 0, 4][kind as usize];
    let size = if next == 4 { 0.62 } else { 0.8 };
    grown(b, at(0.0, -0.06), 0.16, 0.26, next, size);
    let small = if kind == 4 { 3 } else { 2 };
    for i in 0..small {
        let x = 0.42 + 0.58 * i as f32 / (small - 1) as f32;
        let z = if i % 2 == 0 { 0.1 } else { -0.05 };
        let size = b.rng.range(1.25, 1.7);
        flower_pot(b, at(x, z), size);
    }
    // One of the clay ones stands empty on its side, or a dish is left out.
    if kind % 2 == 1 {
        let lie = Quat::from_rotation_y(b.rng.range(0.3, 1.0)) * Quat::from_rotation_z(PI * 0.5);
        b.at(at(0.2, 0.2) + Vec3::Y * 0.07, lie, |b| {
            pot(b, Vec3::ZERO, 0.075, 0.13);
        });
    }
    b.plain();
    b.solid(
        Mat::ClayTile,
        Vec3::new(half * 2.0 + 0.3, 0.4, 0.36),
        Vec3::Y * 0.2,
        Quat::IDENTITY,
    );
}

/// A clay pot `r` round at its rim and `h` high with its foot at `at`: a rolled rim, limey where
/// it has been wet, earth in it.
fn pot(b: &mut Builder, at: Vec3, r: f32, h: f32) {
    b.tinted(Vec3::new(1.12, 1.4, 1.35) * b.rng.range(0.72, 1.1));
    b.add(
        Mat::ClayTile,
        &lathe(
            &[
                [0.0, 0.0],
                [r * 0.68, 0.0],
                [r * 0.72, h * 0.06],
                [r * 0.92, h * 0.78],
                [r, h * 0.8],
                [r * 1.03, h * 0.9],
                [r, h],
                [r * 0.88, h],
                [r * 0.86, h * 0.86],
            ],
            16,
        ),
        at,
        Quat::IDENTITY,
    );
    b.tinted(Vec3::splat(0.8));
    b.add(
        Mat::Soil,
        &lathe(&[[r * 0.87, h * 0.86], [0.0, h * 0.9]], 12),
        at,
        Quat::IDENTITY,
    );
    b.plain();
}

/// A pot with a plant of a garden in it, `kind` of [`crate::pattern::BLOOMS`].
fn grown(b: &mut Builder, at: Vec3, r: f32, h: f32, kind: u8, size: f32) {
    pot(b, at, r, h);
    let foot = at + Vec3::Y * h * 0.88;
    plant(b, kind, foot, size * b.rng.range(0.92, 1.05));
    let off = Vec3::new(b.rng.s(), 0.0, b.rng.s()) * r * 0.4;
    plant(b, kind, foot + off, size * b.rng.range(0.7, 0.85));
    b.plain();
}

/// A bay tree clipped to a ball on its stem, in a big pot.
fn bay_tree(b: &mut Builder, at: Vec3) {
    let (r, h) = (0.21, 0.36);
    pot(b, at, r, h);
    let (ball, up) = (0.25, 1.12);
    let middle = at + Vec3::Y * up;
    b.vary(0.1);
    b.beam(
        Mat::Bark,
        at + Vec3::Y * h * 0.8,
        middle + Vec3::new(b.rng.s() * 0.02, -0.1, b.rng.s() * 0.02),
        0.035,
        0.035,
    );
    // The dark within, which shows between the leaves.
    b.tinted(Vec3::splat(0.3));
    b.add(
        Mat::Leaves,
        &uv_sphere(ball * 0.82, 10),
        middle,
        Quat::IDENTITY,
    );
    b.plain();
    // Leaves all over it, as evenly as they go.
    let n = 46;
    for i in 0..n {
        let y = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
        let a = i as f32 * 2.4 + b.rng.s() * 0.2;
        let flat = (1.0 - y * y).sqrt();
        let out = Vec3::new(a.cos() * flat, y, a.sin() * flat);
        let turn = Quat::from_rotation_arc(Vec3::Z, out)
            * Quat::from_rotation_z(b.rng.range(0.0, TAU))
            * Quat::from_rotation_x(b.rng.s() * 0.25);
        b.card(
            Art::Hedge(0),
            middle + out * ball * b.rng.range(0.93, 1.02),
            turn,
            Vec2::splat(0.27 * b.rng.range(0.9, 1.1)),
            (0.82 + 0.22 * y) * b.rng.range(0.9, 1.1),
        );
    }
    b.plain();
}

/// A shop's goods set out before it, `size.x` long: two grey boards on trestles with trays of
/// what it sells ([`wares`], the trade picked by the seed), and at the end a sack that stands
/// open, a cask or a box.
pub fn shop_goods(p: &KitPiece, b: &mut Builder) {
    let long = p.size().x.clamp(1.4, 4.0);
    let (w, d) = (long - 0.55, 0.56);
    let flip = if b.rng.f() < 0.5 { -1.0f32 } else { 1.0 };
    let x = 0.26 * flip;
    for z in [-0.14f32, 0.14] {
        planks(b);
        b.bevel(
            Mat::Planks,
            Vec3::new(w + b.rng.s() * 0.04, 0.035, 0.27),
            Vec3::new(x + b.rng.s() * 0.02, TOP - 0.018, z),
            Quat::from_rotation_y(b.rng.s() * 0.01),
        );
    }
    for e in [-1.0f32, 1.0] {
        let at = x + e * (w * 0.5 - 0.16);
        oak(b);
        b.cube(
            Mat::Beam,
            Vec3::new(0.06, 0.06, d - 0.04),
            Vec3::new(at, TOP - 0.066, 0.0),
        );
        for z in [-1.0f32, 1.0] {
            oak(b);
            b.beam(
                Mat::Beam,
                Vec3::new(at + b.rng.s() * 0.015, 0.0, z * 0.25),
                Vec3::new(at, TOP - 0.07, z * 0.13),
                0.045,
                0.045,
            );
        }
    }
    b.plain();
    let laid = KitPiece::new("wares", Style::Timber)
        .sized([w - 0.06, 0.5, d - 0.04])
        .seed(kind_of(p.seed, 5));
    b.at(Vec3::new(x, TOP, 0.0), Quat::IDENTITY, |b| wares(&laid, b));
    let end = Vec3::new(-flip * (long * 0.5 - 0.27), 0.0, 0.02);
    match kind_of(p.seed, 3) {
        0 => {
            let turn = Quat::from_rotation_y(b.rng.range(0.0, TAU));
            let grain = (Mat::Hay, Vec3::new(0.62, 0.52, 0.62), 0.026);
            sack(b, end, turn, Some(grain));
        }
        1 => b.at(end, Quat::IDENTITY, |b| {
            cask_of(b, GREYED * 0.66, 0.22, 0.52, 14);
        }),
        _ => b.at(end, Quat::from_rotation_y(b.rng.s() * 0.2), |b| {
            basket(b, 0.23, 0.26);
        }),
    }
    b.plain();
    b.solid(
        Mat::Planks,
        Vec3::new(long, 0.6, d),
        Vec3::Y * 0.3,
        Quat::IDENTITY,
    );
}

/// A round wicker basket heaped with apples or eggs, whatever is small and round.
fn basket(b: &mut Builder, r: f32, h: f32) {
    b.vary(0.1);
    b.add(
        Mat::Wicker,
        &lathe(
            &[
                [0.0, 0.0],
                [r * 0.78, 0.0],
                [r * 0.95, h * 0.55],
                [r, h * 0.93],
                [r * 1.05, h],
                [r * 0.97, h * 1.02],
                [r * 0.93, h * 0.9],
            ],
            18,
        ),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    let (warm, ripe) = (b.rng.f() < 0.5, b.rng.range(0.8, 1.1));
    let dye = if warm {
        Vec3::new(0.5, 0.075, 0.035)
    } else {
        Vec3::new(0.36, 0.42, 0.09)
    };
    for i in 0..26 {
        let a = i as f32 * 2.4;
        let from = (i as f32 / 26.0).sqrt() * r * 0.82;
        let up = h * 0.9 + 0.07 * (1.0 - (from / r).powi(2));
        b.tinted(dye * ripe * b.rng.range(0.75, 1.2));
        b.add(
            Mat::Ceramic,
            &uv_sphere(0.038, 7),
            Vec3::new(a.cos() * from, up, a.sin() * from),
            Quat::IDENTITY,
        );
    }
    b.tinted(Vec3::splat(0.6));
    b.add(
        Mat::Hay,
        &cushion(Vec3::new(r * 1.6, 0.05, r * 1.6), 0.0, 0.02, 1.0, 6),
        Vec3::Y * (h * 0.82),
        Quat::IDENTITY,
    );
    b.plain();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pieces::build;

    /// Pots and goods stand on the ground, inside the box they say they take.
    #[test]
    fn they_keep_to_their_box() {
        for (key, size) in [
            ("door_pots", [1.3, 1.6, 0.6]),
            ("shop_goods", [2.0, 1.1, 0.7]),
        ] {
            for seed in 0..15 {
                let piece = KitPiece::new(key, Style::Timber)
                    .sized(size)
                    .seed(seed * 25);
                let mut b = Builder::new(piece.seed);
                build(&piece, &mut b);
                let (low, high) = b
                    .meshes
                    .iter()
                    .flat_map(|(_, _, m)| &m.vertices)
                    .map(|v| Vec3::from(v.position))
                    .fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(p), b.max(p)));
                println!("{key} {seed}: {} triangles", b.triangles());
                assert!(low.y > -0.03, "{key} {seed}: {low} under the ground");
                assert!(
                    high.y < size[1] + 0.3 && high.y > 0.4,
                    "{key} {seed}: {high}"
                );
                let wide = low.x.abs().max(high.x);
                let deep = low.z.abs().max(high.z);
                assert!(
                    wide < size[0] * 0.5 + 0.12 && deep < size[2] * 0.5 + 0.16,
                    "{key} {seed}: {wide} x {deep}"
                );
            }
        }
    }
}
