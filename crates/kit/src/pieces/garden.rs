//! Gardens on a deck: beds of earth held in timber and tubs a tree grows in, for a quarter
//! that can afford soil where everything else floats. The plants themselves are the foliage
//! module's; these hold them.

use std::f32::consts::TAU;

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::torus;
use engine_render::{Mesh, Vertex};

use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;
use crate::pattern::{Art, BLOOMS};

/// Garden bed flag: a sitting plank runs along its front.
pub const BED_SEAT: u32 = 1;
/// Tree tub flag: a bench goes round it.
pub const TUB_BENCH: u32 = 1;

/// How far under a bed's or a tub's rim its earth lies.
pub const EARTH: f32 = 0.07;

/// Earth heaped in a bed: a grid over `half`, highest in the middle, lumpy, `at` its rim's
/// height; `round` leaves the corners out.
fn earth(b: &Builder, half: Vec2, rise: f32, round: bool) -> Mesh {
    let mut mesh = Mesh::default();
    let (n, m) = (
        ((half.x * 2.0 / 0.22).ceil() as usize).clamp(4, 40),
        ((half.y * 2.0 / 0.22).ceil() as usize).clamp(4, 40),
    );
    let lumps: Vec<f32> = (0..(n + 1) * (m + 1))
        .map(|_| b.rng.range(-0.018, 0.018))
        .collect();
    let height = |u: f32, v: f32| {
        let far = if round {
            (u * u + v * v).min(1.0)
        } else {
            u.abs().max(v.abs()).powi(3)
        };
        rise * (1.0 - far)
    };
    for j in 0..=m {
        for i in 0..=n {
            let (mut u, mut v) = (
                i as f32 / n as f32 * 2.0 - 1.0,
                j as f32 / m as f32 * 2.0 - 1.0,
            );
            if round {
                // The square's grid drawn in to a disc.
                (u, v) = (
                    u * (1.0 - v * v * 0.5).sqrt(),
                    v * (1.0 - u * u * 0.5).sqrt(),
                );
            }
            let p = Vec3::new(
                u * half.x,
                height(u, v) + lumps[j * (n + 1) + i],
                v * half.y,
            );
            let e = 0.02;
            let slope = Vec2::new(
                (height(u + e, v) - height(u - e, v)) / (2.0 * e * half.x),
                (height(u, v + e) - height(u, v - e)) / (2.0 * e * half.y),
            );
            let normal = Vec3::new(-slope.x, 1.0, -slope.y).normalize();
            let mut vertex = Vertex::new(p, normal, Vec2::new(p.x, p.z));
            let c = 0.85 + lumps[j * (n + 1) + i] * 9.0;
            vertex.color = [c, c * 0.97, c * 0.92, 1.0];
            mesh.vertices.push(vertex);
        }
    }
    let row = n as u32 + 1;
    for j in 0..m as u32 {
        for i in 0..n as u32 {
            let a = j * row + i;
            mesh.indices
                .extend_from_slice(&[a, a + row, a + 1, a + 1, a + row, a + row + 1]);
        }
    }
    mesh
}

/// A raised bed of earth `size.x` long, `size.z` deep and `size.y` high, held by two or three
/// courses of thick planks between corner posts, a flat rail round its rim, moss where the
/// damp comes through.
pub fn garden_bed(p: &KitPiece, b: &mut Builder) {
    let size = p.size();
    let (w, h, d) = (size.x.max(0.8), size.y.max(0.25), size.z.max(0.6));
    let courses = (h / 0.2).round().max(1.0) as usize;
    let tall = h / courses as f32;
    let hue = b.rng.range(0.6, 0.9);
    for (long, off, turn) in [
        (w, d * 0.5 - 0.035, 0.0),
        (w, -d * 0.5 + 0.035, 0.0),
        (d, w * 0.5 - 0.035, 1.0),
        (d, -w * 0.5 + 0.035, 1.0),
    ] {
        for k in 0..courses {
            let shade = hue * b.rng.range(0.85, 1.12);
            b.tinted(Vec3::new(shade, shade * 0.95, shade * 0.86));
            let y = tall * (k as f32 + 0.5);
            let at = if turn > 0.5 {
                Vec3::new(off, y, 0.0)
            } else {
                Vec3::new(0.0, y, off)
            };
            b.bevel(
                Mat::Deck,
                Vec3::new(long, tall * 0.965, 0.07),
                at,
                Quat::from_rotation_y(turn * TAU * 0.25),
            );
        }
        // The rail one leans or sits on.
        let shade = hue * b.rng.range(1.0, 1.2);
        b.tinted(Vec3::new(shade, shade * 0.96, shade * 0.9));
        let at = if turn > 0.5 {
            Vec3::new(off, h + 0.02, 0.0)
        } else {
            Vec3::new(0.0, h + 0.02, off)
        };
        b.bevel(
            Mat::Deck,
            Vec3::new(long + 0.1, 0.045, 0.17),
            at,
            Quat::from_rotation_y(turn * TAU * 0.25),
        );
    }
    let ribs = (w / 1.6).round().max(1.0) as usize;
    for i in 0..=ribs {
        let x = (i as f32 / ribs as f32 - 0.5) * (w - 0.08);
        for z in [-1.0f32, 1.0] {
            b.vary(0.12);
            b.bevel(
                Mat::Bark,
                Vec3::new(0.1, h + 0.02, 0.09),
                Vec3::new(x, (h + 0.02) * 0.5, z * (d * 0.5 + 0.03)),
                Quat::IDENTITY,
            );
        }
    }
    b.plain();
    let ground = earth(
        b,
        Vec2::new(w * 0.5 - 0.06, d * 0.5 - 0.06),
        0.09_f32.min(d * 0.05),
        false,
    );
    b.add(Mat::Soil, &ground, Vec3::Y * (h - EARTH), Quat::IDENTITY);
    // Moss along the foot, thicker on one side.
    for _ in 0..(w * 1.6) as usize {
        let side = if b.rng.f() < 0.7 { 1.0 } else { -1.0 };
        let r = b.rng.range(0.06, 0.16);
        b.tinted(Vec3::splat(b.rng.range(0.7, 1.05)));
        let at = Vec3::new(
            b.rng.s() * w * 0.48,
            0.015,
            side * (d * 0.5 + 0.03 + r * 0.2),
        );
        b.soft(
            Mat::Moss,
            Vec3::new(r * 2.0, 0.04, r * 0.9),
            0.018,
            at,
            Quat::from_rotation_y(b.rng.s() * 0.3),
        );
    }
    if p.flags & BED_SEAT != 0 {
        let z = d * 0.5 + 0.27;
        for k in 0..2 {
            b.vary(0.1);
            b.bevel(
                Mat::Deck,
                Vec3::new(w * 0.92, 0.045, 0.17),
                Vec3::new(0.0, 0.44, z - 0.09 + 0.18 * k as f32),
                Quat::IDENTITY,
            );
        }
        for s in [-1.0f32, 0.0, 1.0] {
            b.vary(0.1);
            b.bevel(
                Mat::Deck,
                Vec3::new(0.08, 0.42, 0.32),
                Vec3::new(s * w * 0.4, 0.21, z),
                Quat::IDENTITY,
            );
        }
    }
    b.solid(
        Mat::Deck,
        Vec3::new(w, h, d),
        Vec3::Y * (h * 0.5),
        Quat::IDENTITY,
    );
}

/// A tub of staves a tree grows in, `size.x` across and `size.y` high, two iron hoops round
/// it; with [`TUB_BENCH`] eight planks on legs go round it to sit on in the shade.
pub fn tree_tub(p: &KitPiece, b: &mut Builder) {
    let size = p.size();
    let (r, h) = (size.x.max(0.6) * 0.5, size.y.max(0.3));
    let (foot, rim) = (r * 0.88, r);
    let n = ((r * TAU / 0.17).round() as usize).clamp(10, 60);
    let hue = b.rng.range(0.62, 0.9);
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let (s, c) = a.sin_cos();
        let shade = hue * b.rng.range(0.8, 1.15);
        // (Weathered oak: the kit's planks are ruddy.)
        b.tinted(Vec3::new(shade * 0.56, shade * 0.62, shade * 0.66));
        let top = h + b.rng.range(-0.012, 0.012);
        let (lo, hi) = (
            Vec3::new(s * foot, 0.0, c * foot),
            Vec3::new(s * rim, top, c * rim),
        );
        let lean = Quat::from_rotation_y(a) * Quat::from_rotation_x((rim - foot).atan2(h));
        b.bevel(
            Mat::Planks,
            Vec3::new(rim * TAU / n as f32 * 0.98, (hi - lo).length(), 0.055),
            (lo + hi) * 0.5,
            lean,
        );
    }
    for at in [0.2, 0.78] {
        b.tinted(Vec3::splat(b.rng.range(0.6, 0.9)));
        let round = foot + (rim - foot) * at + 0.034;
        b.add(
            Mat::Iron,
            &torus(round, 0.022, 28),
            Vec3::Y * (h * at),
            Quat::IDENTITY,
        );
    }
    b.plain();
    let ground = earth(b, Vec2::splat(rim - 0.05), 0.1, true);
    b.add(Mat::Soil, &ground, Vec3::Y * (h - EARTH), Quat::IDENTITY);
    if p.flags & TUB_BENCH != 0 {
        let sides = 8;
        for i in 0..sides {
            let a = i as f32 / sides as f32 * TAU;
            for k in 0..2 {
                let out = rim + 0.2 + 0.19 * k as f32;
                // Each plank as long as its side of the ring.
                let long = 2.0 * (out - 0.09) * (TAU / sides as f32 * 0.5).tan() - 0.02;
                b.vary(0.12);
                b.bevel(
                    Mat::Deck,
                    Vec3::new(long, 0.045, 0.175),
                    Quat::from_rotation_y(a) * Vec3::new(0.0, 0.45, out),
                    Quat::from_rotation_y(a),
                );
            }
            let corner = a + TAU / sides as f32 * 0.5;
            let out = rim + 0.3;
            b.vary(0.1);
            b.bevel(
                Mat::Deck,
                Vec3::new(0.09, 0.43, 0.3),
                Quat::from_rotation_y(corner) * Vec3::new(0.0, 0.215, out * 1.04),
                Quat::from_rotation_y(corner),
            );
        }
    }
    let wide = rim * 1.8;
    for turn in [0.0, TAU / 8.0] {
        b.solid(
            Mat::Planks,
            Vec3::new(wide, h, rim * 0.95),
            Vec3::Y * (h * 0.5),
            Quat::from_rotation_y(turn),
        );
        b.solid(
            Mat::Planks,
            Vec3::new(rim * 0.95, h, wide),
            Vec3::Y * (h * 0.5),
            Quat::from_rotation_y(turn),
        );
    }
}

/// Hedge flag: hawthorn, looser and lighter than box.
pub const HEDGE_THORN: u32 = 1;

/// A drift of a border: the plants of its back row and of its front one.
const DRIFTS: [([u8; 3], [u8; 3]); 4] = [
    ([1, 4, 3], [0, 2, 5]),
    ([3, 1, 2], [5, 0, 2]),
    ([4, 3, 1], [2, 5, 0]),
    ([1, 3, 4], [0, 0, 2]),
];

/// One plant of a garden, `kind` of [`BLOOMS`], its foot at `at`, `size` times its usual size:
/// two cards through one another.
pub(super) fn plant(b: &mut Builder, kind: u8, at: Vec3, size: f32) {
    let [w, h] = BLOOMS[kind as usize % BLOOMS.len()];
    let size = Vec2::new(w, h) * size;
    let turn = b.rng.range(0.0, TAU);
    let light = b.rng.range(0.85, 1.15);
    for quarter in [0.0, 0.25] {
        let lean = Quat::from_rotation_z(b.rng.s() * 0.06);
        b.card(
            Art::Bloom(kind),
            at + Vec3::Y * (size.y * 0.5 - 0.03),
            Quat::from_rotation_y(turn + quarter * TAU) * lean,
            size,
            light,
        );
    }
}

/// A flower border along a wall or a path: dug earth `size.x` long and `size.z` deep behind a
/// row of half sunk field stones, tall plants at its back (-z), low ones spilling over its
/// front. `size.y` is how tall the tallest may grow.
pub fn flower_border(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, tall, d) = (s.x.max(0.6), s.y.clamp(0.4, 2.2), s.z.max(0.35));
    b.plain();
    let ground = earth(b, Vec2::new(w * 0.5, d * 0.5 - 0.04), 0.06, false);
    b.add(Mat::Soil, &ground, Vec3::Y * 0.035, Quat::IDENTITY);
    // The stones: along the front, and round both ends.
    let rows = [
        (Vec3::new(-w * 0.5, 0.0, d * 0.5), Vec3::X, w),
        (Vec3::new(-w * 0.5, 0.0, -d * 0.5), Vec3::Z, d),
        (Vec3::new(w * 0.5, 0.0, -d * 0.5), Vec3::Z, d),
    ];
    for (from, way, long) in rows {
        let mut x = 0.05;
        while x < long - 0.04 {
            let l = b.rng.range(0.13, 0.27);
            let (high, thick) = (b.rng.range(0.09, 0.17), b.rng.range(0.1, 0.16));
            b.vary(0.2);
            b.bevel(
                Mat::Stone,
                Vec3::new(l, high, thick),
                from + way * (x + l * 0.5) + Vec3::Y * (high * 0.5 - 0.035),
                Quat::from_rotation_y((-way.z).atan2(way.x) + b.rng.s() * 0.16)
                    * Quat::from_rotation_x(b.rng.s() * 0.12),
            );
            x += l + b.rng.range(0.0, 0.03);
        }
    }
    b.plain();
    // The plants, in drifts of one kind and another.
    let (back, front) = DRIFTS[(p.seed / 25) as usize % DRIFTS.len()];
    let fits = |k: u8| BLOOMS[k as usize][1] * 0.82 < tall;
    for (row, z, every, spread) in [(0, -0.24, 0.36, 0.95), (1, 0.2, 0.27, 0.9)] {
        let kinds = if row == 0 { back } else { front };
        let n = (w / every).round().max(1.0) as usize;
        for i in 0..n {
            let u = (i as f32 + 0.5) / n as f32;
            // (Drifts a stride wide, running into one another.)
            let drift = (u * w / 1.1 + b.rng.s() * 0.22 + 0.3) as usize;
            let mut kind = kinds[drift % 3];
            if !fits(kind) {
                kind = kinds.into_iter().find(|k| fits(*k)).unwrap_or(2);
            }
            let size = b.rng.range(0.8, 1.08);
            let size = size.min(tall * 1.12 / BLOOMS[kind as usize][1]);
            let at = Vec3::new(
                (u - 0.5) * w * spread + b.rng.s() * 0.05,
                0.05,
                z * d + b.rng.s() * 0.05,
            );
            plant(b, kind, at, size);
        }
    }
}

/// A clipped hedge `size.x` long, `size.y` high and `size.z` thick: a dark core in a coat of
/// leaves, a little wider at its foot than at its top, as one clips it so that light gets down.
pub fn hedge(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let thorn = p.flags & HEDGE_THORN != 0;
    let (w, h, d) = (s.x.max(0.5), s.y.max(0.35), s.z.max(0.3));
    let art = Art::Hedge(u8::from(thorn));
    // The dark within, which shows between the leaves.
    b.tinted(Vec3::splat(0.3));
    for (low, high, thick) in [(0.12, 0.55, 0.78), (0.5, 0.94, 0.68)] {
        b.cube(
            Mat::Leaves,
            Vec3::new(w - 0.14, h * (high - low), d * thick),
            Vec3::Y * (h * (low + high) * 0.5),
        );
    }
    // Stems at its foot.
    let stems = (w / 0.32).round().max(2.0) as usize;
    for i in 0..stems {
        let x = ((i as f32 + 0.5) / stems as f32 - 0.5) * (w - 0.2);
        b.vary(0.15);
        b.beam(
            Mat::Bark,
            Vec3::new(x, -0.05, b.rng.s() * 0.04),
            Vec3::new(x + b.rng.s() * 0.08, h * 0.3, b.rng.s() * 0.1),
            0.035,
            0.035,
        );
    }
    b.plain();
    let step = if thorn { 0.33 } else { 0.29 };
    let card = step * 1.75;
    let loose = if thorn { 0.06 } else { 0.025 };
    let leaf = |b: &mut Builder, at: Vec3, out: Quat, light: f32| {
        let turn = Quat::from_rotation_z(b.rng.range(0.0, TAU));
        let tilt =
            Quat::from_rotation_x(b.rng.s() * 0.28) * Quat::from_rotation_y(b.rng.s() * 0.28);
        let size = Vec2::splat(card * b.rng.range(0.88, 1.12));
        let light = light * b.rng.range(0.88, 1.1);
        let away = out * Vec3::Z * (b.rng.s() * loose - 0.03);
        b.card(art, at + away, out * tilt * turn, size, light);
    };
    let (cols, rows) = (
        (w / step).round().max(2.0) as usize,
        (h / step).round().max(2.0) as usize,
    );
    let deep = (d / step).round().max(1.0) as usize;
    for j in 0..rows {
        let v = (j as f32 + 0.5) / rows as f32;
        // (Darker toward the foot, where less light comes.)
        let light = 0.68 + 0.4 * v;
        let half = d * 0.5 * (1.04 - 0.12 * v);
        for side in [0.0, 0.5] {
            let out = Quat::from_rotation_y(side * TAU);
            for i in 0..cols {
                let x = ((i as f32 + 0.5) / cols as f32 - 0.5) * (w - 0.12);
                leaf(
                    b,
                    out * Vec3::new(x, 0.0, half) + Vec3::Y * (v * h),
                    out,
                    light,
                );
            }
        }
        for side in [0.25, 0.75] {
            let out = Quat::from_rotation_y(side * TAU);
            for i in 0..deep {
                let x = ((i as f32 + 0.5) / deep as f32 - 0.5) * (d - 0.12);
                let at = out * Vec3::new(x, 0.0, w * 0.5 - 0.03) + Vec3::Y * (v * h);
                leaf(b, at, out, light);
            }
        }
    }
    let up = Quat::from_rotation_x(-TAU * 0.25);
    for i in 0..cols {
        for j in 0..deep {
            let x = ((i as f32 + 0.5) / cols as f32 - 0.5) * (w - 0.12);
            let z = ((j as f32 + 0.5) / deep as f32 - 0.5) * (d * 0.86);
            let y = h * (0.985 + 0.02 * b.rng.s());
            leaf(b, Vec3::new(x, y, z), up, 1.12);
        }
    }
    b.solid(
        Mat::Leaves,
        Vec3::new(w, h, d * 0.85),
        Vec3::Y * (h * 0.5),
        Quat::IDENTITY,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Style;

    /// A border's plants stand in their bed and no taller than asked; a hedge fills its box
    /// and costs little.
    #[test]
    fn borders_and_hedges_keep_to_their_place() {
        for seed in [0, 26, 53, 77] {
            for tall in [0.9, 1.9] {
                let b = built("flower_border", [3.0, tall, 0.8], seed, 0);
                for (mat, _, m) in &b.meshes {
                    for v in &m.vertices {
                        let p = Vec3::from(v.position);
                        assert!(
                            p.x.abs() < 2.0 && p.z.abs() < 0.95 && p.y < tall * 1.25 && p.y > -0.2,
                            "{mat:?} at {p}, {tall} tall"
                        );
                    }
                }
                assert!(b.triangles() < 2400, "{} triangles", b.triangles());
            }
        }
        for thorn in [0, HEDGE_THORN] {
            let b = built("hedge", [4.0, 1.2, 0.7], 3, thorn);
            assert!(b.triangles() < 2200, "{} triangles", b.triangles());
            let (low, high) = reach(&b, Mat::Drawn(Art::Hedge(thorn as u8)));
            assert!(high.y > 1.1 && high.y < 1.5 && high.x < 2.35 && high.z < 0.65);
            assert!(low.y < 0.15, "{low}");
        }
    }

    fn built(key: &str, size: [f32; 3], seed: u32, flags: u32) -> Builder {
        let piece = KitPiece::new(key, Style::Lacquer)
            .sized(size)
            .seed(seed)
            .flags(flags);
        let mut b = Builder::new(seed);
        super::super::build(&piece, &mut b);
        b
    }

    fn reach(b: &Builder, mat: Mat) -> (Vec3, Vec3) {
        b.meshes
            .iter()
            .filter(|(m, _, _)| *m == mat)
            .flat_map(|(_, _, m)| m.vertices.iter())
            .map(|v| Vec3::from(v.position))
            .fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(p), b.max(p)))
    }

    /// The earth lies inside its timber, just under the rim, and shows from above.
    #[test]
    fn earth_lies_just_under_the_rim() {
        for (key, size) in [
            ("garden_bed", [4.0, 0.5, 1.6]),
            ("tree_tub", [2.2, 0.7, 2.2]),
        ] {
            for seed in 0..4 {
                let b = built(key, size, seed, 1);
                let (low, high) = reach(&b, Mat::Soil);
                assert!(
                    low.y > size[1] - 0.12 && high.y < size[1] + 0.07,
                    "{key}: earth from {low} to {high}"
                );
                assert!(
                    high.x < size[0] * 0.5 && high.z < size[2] * 0.5,
                    "{key}: {high}"
                );
                let up = b
                    .meshes
                    .iter()
                    .filter(|(m, _, _)| *m == Mat::Soil)
                    .flat_map(|(_, _, m)| {
                        m.indices.as_chunks::<3>().0.iter().map(|t| {
                            let p = |i: u32| Vec3::from(m.vertices[i as usize].position);
                            (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).y
                        })
                    })
                    .all(|y| y > -1e-6);
                assert!(up, "{key}: the earth faces down somewhere");
                assert!(!b.solids.is_empty());
                assert!(b.triangles() < 8000, "{key}: {}", b.triangles());
            }
        }
    }
}
