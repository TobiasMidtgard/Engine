//! What a town built in the rain does with the water: split-cane gutters hung under the eaves,
//! chains of copper cups that lead it down, barrels that catch it, and oiled paper umbrellas
//! over whoever has to stand out in it.
//!
//! The water itself ([`Mat::Runnel`]) is drawn only while it rains (see [`crate::KitRunnel`]).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::{cylinder, torus};
use engine_render::{Mesh, Vertex};

use super::props::pail;
use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;

/// Rain chain flag: it ends in a clay bowl of pebbles on the deck (without it, at its foot:
/// over a barrel, or over the water).
pub const CHAIN_BOWL: u32 = 1;
/// Rain barrel flag: a board lid with a stone on it covers half of it.
pub const BARREL_LID: u32 = 1;
/// Paper umbrella flag: it stands on a cane in a weighted foot, over a stall or a bench.
pub const UMBRELLA_UP: u32 = 1;
/// Paper umbrella flag: furled, two of them leaning together in a jar.
pub const UMBRELLA_SHUT: u32 = 2;

/// The water in a rain barrel stands this high.
pub const BARREL_BRIM: f32 = 0.72;
/// How far a rain barrel reaches from its middle.
pub const BARREL_REACH: f32 = 0.33;
/// A cup of a rain chain hangs in every so many meters.
const CUP: f32 = 0.16;
/// A gutter's trough, half as wide as this.
const TROUGH: f32 = 0.062;
/// How much a gutter falls in a meter.
const FALL: f32 = 0.018;

/// How far under the eave a gutter `len` long lets its water out: where the chain below it
/// is hung.
pub fn gutter_drop(len: f32) -> f32 {
    0.05 + len * FALL + TROUGH
}

/// A gutter of split cane under an eave, on iron straps. Its origin is the eave's edge over
/// its outlet; it runs back along -x, rising a little, so that the water comes to the origin.
/// `size.x` is its length.
pub fn rain_gutter(p: &KitPiece, b: &mut Builder) {
    let len = p.size().x.max(0.6);
    let lean = Quat::from_rotation_z(-FALL.atan());
    // The trough's own middle line, from its outlet back.
    let outlet = Vec3::new(0.05, -(0.05 + len * FALL), 0.0);
    // Canes of up to 2.6 m, each laid in the mouth of the one below it.
    let canes = (len / 2.6).ceil().max(1.0) as usize;
    let each = len / canes as f32;
    for c in 0..canes {
        // (Cane that hangs outdoors goes grey.)
        let shade = b.rng.range(0.42, 0.68);
        let grow = c as f32 * 0.003;
        let mid = outlet + lean * Vec3::new(-(c as f32 + 0.5) * each, grow, 0.0);
        let r = TROUGH - 0.004 * c as f32;
        b.at(mid, lean, |b| {
            let slats = |b: &mut Builder, r: f32, long: f32, thick: f32, x: f32, tint: f32| {
                for k in 0..6 {
                    let a = PI + PI * (k as f32 + 0.5) / 6.0;
                    let t = tint * (1.0 + 0.1 * b.rng.s());
                    b.tinted(Vec3::new(t * 0.98, t, t * 1.22));
                    b.cube_r(
                        Mat::Bamboo,
                        Vec3::new(long, 2.0 * r * (PI / 12.0).tan() + 0.002, thick),
                        Vec3::new(x, a.sin() * r, a.cos() * r),
                        Quat::from_rotation_x(FRAC_PI_2 - a),
                    );
                }
            };
            slats(b, r, each + 0.1, 0.008, 0.0, shade);
            // The cane's knots, a finger thicker and darker.
            let knots = (each / 0.42) as usize;
            for k in 0..knots {
                let x = (k as f32 + 0.5 + 0.2 * b.rng.s()) / knots.max(1) as f32 - 0.5;
                slats(b, r + 0.003, 0.016, 0.012, x * each, shade * 0.66);
            }
        });
    }
    // Straps over it from the eave.
    b.plain();
    let straps = (len / 0.95).ceil().max(2.0) as usize;
    for k in 0..straps {
        let t = 0.12 + (len - 0.24) * k as f32 / (straps - 1) as f32;
        let at = outlet + lean * Vec3::new(-t, 0.0, 0.0);
        b.add(
            Mat::Iron,
            &torus(TROUGH + 0.012, 0.005, 12),
            at,
            Quat::from_rotation_z(FRAC_PI_2),
        );
        b.rod(
            Mat::Iron,
            at + Vec3::Y * (TROUGH + 0.012),
            Vec3::new(at.x, 0.03, 0.0),
            0.005,
            4,
        );
    }
}

/// A chain of copper cups from an eave to the deck: `size.y` is how high its hook is over
/// its foot. In the rain the water runs down it from cup to cup.
pub fn rain_chain(p: &KitPiece, b: &mut Builder) {
    let h = p.size().y.max(0.5);
    let bowl = p.flags & CHAIN_BOWL != 0;
    let foot = if bowl { 0.12 } else { 0.03 };
    b.rod(
        Mat::Iron,
        Vec3::new(0.0, h, 0.0),
        Vec3::new(0.0, h + 0.05, 0.0),
        0.006,
        5,
    );
    let cups = ((h - foot) / CUP) as usize;
    for k in 0..cups {
        let top = h - 0.02 - k as f32 * CUP;
        // Green where the water always runs, brown where it is only wet; each hung a little
        // out of true.
        let t = b.rng.range(0.55, 0.95);
        let brown = b.rng.f() * 0.55;
        b.tinted(Vec3::new(
            t * (1.0 + brown),
            t * (1.0 - 0.25 * brown),
            t * (1.0 - 0.6 * brown),
        ));
        b.add(
            Mat::Copper,
            &cylinder(0.017, 0.042, 0.074, 9),
            Vec3::new(b.rng.s() * 0.003, top - 0.04, b.rng.s() * 0.003),
            Quat::from_rotation_z(b.rng.s() * 0.06),
        );
        // The cup's dark mouth, and the ring that carries the next.
        b.tinted(Vec3::splat(0.16));
        b.add(
            Mat::Copper,
            &cylinder(0.036, 0.036, 0.002, 9),
            Vec3::new(0.0, top - 0.002, 0.0),
            Quat::IDENTITY,
        );
        b.plain();
        b.rod(
            Mat::Iron,
            Vec3::new(0.0, top - 0.078, 0.0),
            Vec3::new(0.0, top - CUP + 0.004, 0.0),
            0.004,
            4,
        );
    }
    b.plain();
    if bowl {
        // A clay bowl with river pebbles in it; the water stands between them.
        b.tinted(Vec3::new(0.42, 0.36, 0.33));
        b.add(
            Mat::ClayTile,
            &cylinder(0.15, 0.24, 0.13, 14),
            Vec3::Y * 0.065,
            Quat::IDENTITY,
        );
        b.plain();
        b.add(
            Mat::DarkWater,
            &cylinder(0.215, 0.215, 0.004, 14),
            Vec3::Y * 0.13,
            Quat::IDENTITY,
        );
        for _ in 0..11 {
            let (a, d) = (b.rng.f() * TAU, b.rng.range(0.02, 0.17));
            let r = b.rng.range(0.025, 0.05);
            b.tinted(Vec3::splat(b.rng.range(0.35, 0.8)));
            b.ball(
                Mat::Footing,
                r,
                Vec3::new(a.cos() * d, 0.125, a.sin() * d),
                6,
            );
        }
        b.plain();
    }
    if bowl {
        for _ in 0..3 {
            let a = b.rng.f() * TAU;
            let r = b.rng.range(0.16, 0.3);
            b.add(
                Mat::Puddle,
                &cylinder(r, r, 0.003, 9),
                Vec3::new(a.cos() * 0.2, 0.0025, a.sin() * 0.2),
                Quat::from_rotation_y(a),
            );
        }
    }
    // The water: a strand wound round the chain, one turn a cup, thick where it spills over
    // a rim and thin between. It is spun while it rains, so its turns run down.
    let low = if bowl { 0.13 } else { 0.0 };
    b.plain();
    b.add(
        Mat::Runnel,
        &strand(h - 0.01, low, 0.02, 0.011),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    b.add(
        Mat::Runnel,
        &strand(h - 0.01, low, -0.012, 0.007),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    // Where it lands.
    ripples(b, low + 0.008, 0.11);
}

/// A strand of water round the y axis from `top` down to `low`: `out` meters off it, `r`
/// thick, one turn to a chain's cup, turning so that it runs down when it is spun forward.
fn strand(top: f32, low: f32, out: f32, r: f32) -> Mesh {
    const SIDES: u32 = 4;
    let steps = (((top - low) / CUP * 7.0) as u32).max(4);
    let mut m = Mesh::default();
    for i in 0..=steps {
        let y = top + (low - top) * i as f32 / steps as f32;
        let turn = y / CUP * TAU;
        let (s, c) = turn.sin_cos();
        // Where along its cup it is: 0 at the rim, 1 at the next.
        let t = ((top - y) / CUP).fract();
        let (out, r) = (out * (1.25 - 0.7 * t), r * (1.3 - 0.75 * t));
        let mid = Vec3::new(c * out, y, s * out);
        let away = Vec3::new(c, 0.0, s);
        for k in 0..SIDES {
            let a = TAU * k as f32 / SIDES as f32;
            let n = (away * a.cos() + Vec3::Y * a.sin()).normalize();
            m.vertices.push(Vertex::new(
                mid + n * r,
                n,
                Vec2::new(k as f32 / SIDES as f32, y),
            ));
        }
        if i > 0 {
            let (a, b) = ((i - 1) * SIDES, i * SIDES);
            for k in 0..SIDES {
                let l = (k + 1) % SIDES;
                m.indices
                    .extend_from_slice(&[a + k, b + k, b + l, a + k, b + l, a + l]);
            }
        }
    }
    m
}

/// Rings on standing water where a runnel falls into it, not quite round.
fn ripples(b: &mut Builder, y: f32, reach: f32) {
    for k in 0..3 {
        let r = reach * (0.3 + 0.35 * k as f32);
        b.add(
            Mat::Runnel,
            &torus(r, 0.0028, 18),
            Vec3::new(0.006 * k as f32, y, 0.004),
            Quat::from_rotation_x(0.012 * k as f32),
        );
    }
}

/// A barrel of bellied staves and iron hoops, brimful, under an eave's chain: with a cane
/// dipper across it, or a board lid with a stone on it over half of it; a bucket beside some.
pub fn rain_barrel(p: &KitPiece, b: &mut Builder) {
    let (waist, end, h) = (0.3f32, 0.25f32, 0.8f32);
    let n = 16;
    for i in 0..n {
        let a = TAU * i as f32 / n as f32;
        let shade = b.rng.range(0.36, 0.66);
        let warm = b.rng.s() * 0.08;
        b.tinted(Vec3::new(shade * (1.0 + warm), shade, shade * (1.0 - warm)));
        b.at(Vec3::ZERO, Quat::from_rotation_y(a), |b| {
            let half = h * 0.5;
            let lean = ((waist - end) / half).atan();
            let wide = 2.0 * waist * (PI / n as f32).tan() - 0.004;
            for (y, lean) in [(half * 0.5, -lean), (half * 1.5, lean)] {
                b.cube_r(
                    Mat::Deck,
                    Vec3::new(0.026, half / lean.cos() + 0.004, wide),
                    Vec3::new((waist + end) * 0.5, y, 0.0),
                    Quat::from_rotation_z(lean),
                );
            }
        });
    }
    b.plain();
    for (y, r) in [
        (0.05, end + 0.008),
        (0.24, end + 0.031),
        (h - 0.24, end + 0.031),
        (h - 0.05, end + 0.008),
    ] {
        // A flat band to each hoop, rusty where the water runs.
        let rust = b.rng.range(0.0, 1.0);
        b.tinted(Vec3::new(
            1.5 + 2.2 * rust,
            1.4 + 0.7 * rust,
            1.35 + 0.1 * rust,
        ));
        for i in 0..n {
            let turn = Quat::from_rotation_y(TAU * i as f32 / n as f32);
            let out = r + 0.017;
            b.cube_r(
                Mat::Iron,
                Vec3::new(0.007, 0.036, 2.0 * out * (PI / n as f32).tan() + 0.004),
                turn * Vec3::X * out + Vec3::Y * y,
                turn,
            );
        }
    }
    // What is behind the seams.
    b.tinted(Vec3::splat(0.1));
    for (y, r0, r1) in [(h * 0.25, end, waist), (h * 0.75, waist, end)] {
        b.add(
            Mat::Deck,
            &cylinder(r0 - 0.008, r1 - 0.008, h * 0.5 - 0.02, 16),
            Vec3::Y * y,
            Quat::IDENTITY,
        );
    }
    b.plain();
    b.add(
        Mat::DarkWater,
        &cylinder(end, end, 0.006, 16),
        Vec3::Y * BARREL_BRIM,
        Quat::IDENTITY,
    );
    if p.flags & BARREL_LID != 0 {
        for k in 0..2 {
            b.vary(0.15);
            let z = -0.1 - 0.13 * k as f32;
            let long = 2.0 * (0.27f32.powi(2) - (z + 0.02).powi(2)).max(0.01).sqrt();
            b.cube_r(
                Mat::Deck,
                Vec3::new(long + 0.06, 0.022, 0.126),
                Vec3::new(0.0, h + 0.012, z),
                Quat::from_rotation_y(0.03 * b.rng.s()),
            );
        }
        b.tinted(Vec3::splat(b.rng.range(0.5, 0.8)));
        b.soft(
            Mat::Footing,
            Vec3::new(0.17, 0.1, 0.13),
            0.045,
            Vec3::new(0.04, h + 0.07, -0.16),
            Quat::from_rotation_y(b.rng.f() * PI),
        );
        b.plain();
    } else {
        // A cane dipper lying over the rim.
        let turn = 0.6 + b.rng.f() * 1.2;
        b.at(
            Vec3::new(0.0, h + 0.012, 0.0),
            Quat::from_rotation_y(turn),
            |b| {
                b.tinted(Vec3::splat(0.85));
                b.rod(
                    Mat::Bamboo,
                    Vec3::new(-0.34, 0.0, 0.1),
                    Vec3::new(0.22, 0.012, 0.1),
                    0.009,
                    6,
                );
                b.add(
                    Mat::Bamboo,
                    &cylinder(0.042, 0.045, 0.085, 10),
                    Vec3::new(0.24, 0.02, 0.1),
                    Quat::IDENTITY,
                );
                b.plain();
            },
        );
    }
    if b.rng.f() < 0.45 {
        let shade = b.rng.range(0.7, 1.0);
        pail(b, Vec3::new(0.46, 0.0, 0.12), 0.14, 0.26, Mat::Deck, shade);
    }
    // The deck is always wet round it.
    b.plain();
    for _ in 0..3 {
        let a = b.rng.f() * TAU;
        let r = b.rng.range(0.2, 0.32);
        b.add(
            Mat::Puddle,
            &cylinder(r, r * 0.97, 0.002, 22),
            Vec3::new(a.cos() * 0.2, 0.0015, a.sin() * 0.2),
            Quat::from_rotation_y(a),
        );
    }
    b.solid(
        Mat::Planks,
        Vec3::new(waist * 1.8, h, waist * 1.8),
        Vec3::Y * (h * 0.5),
        Quat::IDENTITY,
    );
}

/// The papers umbrellas come in: the cloth's material and the tint of its field, then of
/// the ring round it.
const PAPERS: [(Mat, [f32; 3], [f32; 3]); 5] = [
    (Mat::AwningRed, [0.72, 0.8, 0.8], [1.0, 3.2, 3.2]),
    (Mat::AwningGold, [0.8, 0.76, 0.7], [0.5, 0.38, 0.5]),
    (Mat::AwningBlue, [0.62, 0.66, 0.66], [3.4, 2.0, 1.15]),
    (Mat::AwningRed, [0.42, 0.42, 0.42], [0.78, 0.8, 0.8]),
    (Mat::Linen, [0.68, 0.62, 0.5], [0.46, 0.22, 0.16]),
];

/// An umbrella's roof about the y axis: `r` wide, `h` high from its rim to its top at the
/// origin, of oiled paper pleated over `ribs` cane ribs, a ring of another colour round it.
fn canopy(b: &mut Builder, r: f32, h: f32, ribs: usize, paper: usize) {
    let (mat, field, ring) = PAPERS[paper % PAPERS.len()];
    // From the top out: where each band starts, and whether it is the ring.
    let bands = [(0.03f32, false), (0.52, true), (0.7, false), (1.0, false)];
    let at = |t: f32, k: f32| {
        // It sags a little between top and rim, and between one rib and the next.
        let a = TAU * k / ribs as f32;
        let pleat = if (k * 2.0) as i32 % 2 == 0 {
            0.0
        } else {
            0.022
        };
        let y = -h * (0.75 * t + 0.25 * t * t) - pleat * r * t;
        let rr = r * t * if pleat > 0.0 { 0.985 } else { 1.0 };
        Vec3::new(a.cos() * rr, y, a.sin() * rr)
    };
    for w in bands.windows(2) {
        let ((t0, is_ring), (t1, _)) = (w[0], w[1]);
        let mut m = Mesh::default();
        for k in 0..ribs * 2 {
            let (k0, k1) = (k as f32 * 0.5, k as f32 * 0.5 + 0.5);
            let q = [at(t0, k0), at(t1, k0), at(t1, k1), at(t0, k1)];
            let up = (q[2] - q[0]).cross(q[1] - q[3]).normalize_or(Vec3::Y);
            let up = if up.y < 0.0 { -up } else { up };
            for (n, lift) in [(up, 0.0f32), (-up, 0.0015)] {
                let base = m.vertices.len() as u32;
                for p in q {
                    m.vertices
                        .push(Vertex::new(p - up * lift, n, Vec2::new(p.x, p.z)));
                }
                if n.y > 0.0 {
                    m.indices.extend_from_slice(&[
                        base,
                        base + 2,
                        base + 1,
                        base,
                        base + 3,
                        base + 2,
                    ]);
                } else {
                    m.indices.extend_from_slice(&[
                        base,
                        base + 1,
                        base + 2,
                        base,
                        base + 2,
                        base + 3,
                    ]);
                }
            }
        }
        b.tinted(Vec3::from_array(if is_ring { ring } else { field }));
        b.add(mat, &m, Vec3::ZERO, Quat::IDENTITY);
    }
    // Ribs under the paper, and stretchers from the runner on the handle to them.
    b.tinted(Vec3::splat(0.8));
    for k in 0..ribs {
        let low = Vec3::NEG_Y * (0.006 + 0.004 * r);
        b.rod(
            Mat::Bamboo,
            at(0.03, k as f32) + low,
            at(1.02, k as f32) + low,
            0.0035 + 0.0018 * r,
            4,
        );
        if k % 2 == 0 {
            b.rod(
                Mat::Bamboo,
                at(0.5, k as f32) + low,
                Vec3::new(0.0, -h * 1.35, 0.0),
                0.003 + 0.0012 * r,
                4,
            );
        }
    }
    b.tinted(Vec3::splat(0.35));
    b.add(
        Mat::Lacquer,
        &cylinder(0.05 * r + 0.012, 0.02, 0.06, 8),
        Vec3::Y * 0.02,
        Quat::IDENTITY,
    );
    b.plain();
}

/// An umbrella of oiled paper on cane ribs. As it comes: open, stood on its rim and its
/// handle to dry. [`UMBRELLA_UP`]: a big one on a cane over a stall. [`UMBRELLA_SHUT`]: two
/// furled in a jar. `size.x` is how wide it is, `size.y` how high an upright one stands;
/// `seed % 25` picks its paper.
pub fn umbrella(p: &KitPiece, b: &mut Builder) {
    let size = p.size();
    let paper = p.seed as usize % PAPERS.len();
    if p.flags & UMBRELLA_SHUT != 0 {
        b.tinted(Vec3::new(0.5, 0.44, 0.4));
        for (r0, r1, h, y) in [
            (0.11, 0.17, 0.2, 0.1),
            (0.17, 0.12, 0.16, 0.28),
            (0.12, 0.135, 0.04, 0.38),
        ] {
            b.add(
                Mat::ClayTile,
                &cylinder(r0, r1, h, 12),
                Vec3::Y * y,
                Quat::IDENTITY,
            );
        }
        for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
            let (mat, field, _) = PAPERS[(paper + 2 * k) % PAPERS.len()];
            let lean = Quat::from_rotation_z(-side * 0.14) * Quat::from_rotation_x(-0.1);
            b.at(Vec3::new(side * 0.03, 0.12, 0.0), lean, |b| {
                b.tinted(Vec3::splat(0.8));
                b.rod(Mat::Bamboo, Vec3::ZERO, Vec3::Y * 0.86, 0.011, 6);
                b.tinted(Vec3::from_array(field) * 0.9);
                b.add(
                    mat,
                    &cylinder(0.022, 0.048, 0.5, 9),
                    Vec3::Y * 0.52,
                    Quat::IDENTITY,
                );
                b.plain();
                b.add(
                    Mat::Rope,
                    &torus(0.043, 0.006, 9),
                    Vec3::Y * 0.6,
                    Quat::IDENTITY,
                );
            });
        }
        b.plain();
        b.solid(
            Mat::Ceramic,
            Vec3::new(0.3, 0.4, 0.3),
            Vec3::Y * 0.2,
            Quat::IDENTITY,
        );
        return;
    }
    let r = size.x.max(0.6) * 0.5;
    let h = r * 0.42;
    if p.flags & UMBRELLA_UP != 0 {
        let top = size.y.max(1.6);
        // A foot of two boards with a stone on them, the cane, and the roof a little askew.
        for turn in [0.0, FRAC_PI_2] {
            b.vary(0.15);
            b.cube_r(
                Mat::Deck,
                Vec3::new(0.62, 0.05, 0.11),
                Vec3::Y * 0.025,
                Quat::from_rotation_y(turn + 0.3),
            );
        }
        b.tinted(Vec3::splat(0.7));
        b.soft(
            Mat::Footing,
            Vec3::new(0.22, 0.13, 0.18),
            0.05,
            Vec3::new(0.15, 0.11, 0.03),
            Quat::from_rotation_y(0.7),
        );
        let lean =
            Quat::from_rotation_z(b.rng.s() * 0.05) * Quat::from_rotation_x(b.rng.s() * 0.05);
        b.at(Vec3::ZERO, lean, |b| {
            b.tinted(Vec3::splat(0.75));
            b.rod(Mat::Bamboo, Vec3::ZERO, Vec3::Y * (top + 0.03), 0.026, 8);
            b.at(Vec3::Y * top, Quat::IDENTITY, |b| {
                canopy(b, r, h, 20, paper)
            });
        });
        b.solid(
            Mat::Planks,
            Vec3::new(0.12, top, 0.12),
            Vec3::Y * (top * 0.5),
            Quat::IDENTITY,
        );
    } else {
        // Lying open: the rim's lowest rib and the end of the handle on the deck.
        let handle = r * 1.55;
        // The roof's rim is `r` out and `h` down from its top, the handle's end `handle`
        // down: turned until the line between those two is level, it lies on the deck.
        let tip = (handle - h).atan2(r);
        let up = h * tip.cos() + r * tip.sin();
        b.at(Vec3::Y * (up + 0.01), Quat::from_rotation_z(-tip), |b| {
            b.tinted(Vec3::splat(0.75));
            b.rod(Mat::Bamboo, Vec3::ZERO, Vec3::NEG_Y * handle, 0.011, 6);
            canopy(b, r, h, 20, paper);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Style;

    fn built(piece: &str, size: [f32; 3], flags: u32) -> Builder {
        KitPiece::new(piece, Style::Lacquer)
            .sized(size)
            .flags(flags)
            .build()
    }

    /// Lowest and highest point of what is made of `mat` (all of it for `None`).
    fn reach(b: &Builder, mat: Option<Mat>) -> (Vec3, Vec3) {
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for (m, _, mesh) in &b.meshes {
            if mat.is_none_or(|w| w == *m) {
                for v in &mesh.vertices {
                    lo = lo.min(Vec3::from_array(v.position));
                    hi = hi.max(Vec3::from_array(v.position));
                }
            }
        }
        (lo, hi)
    }

    #[test]
    fn a_chain_reaches_from_the_eave_to_its_foot_and_the_water_with_it() {
        for h in [2.0, 3.3, 5.6] {
            let b = built("rain_chain", [0.0, h, 0.0], 0);
            let (lo, hi) = reach(&b, Some(Mat::Copper));
            assert!(hi.y <= h && hi.y > h - 0.1, "{h}: cups up to {}", hi.y);
            assert!(lo.y > 0.0 && lo.y < 0.3, "{h}: cups down to {}", lo.y);
            let (lo, hi) = reach(&b, Some(Mat::Runnel));
            assert!(hi.y > h - 0.1 && lo.y < 0.05, "{h}: water {lo} to {hi}");
            assert!(hi.x < 0.15, "the water stays by its chain");
        }
    }

    /// A gutter falls to its outlet, over the chain's hook.
    #[test]
    fn a_gutter_falls_toward_its_outlet() {
        for len in [1.8, 3.4, 6.0] {
            let b = built("rain_gutter", [len, 0.0, 0.0], 0);
            let (lo, hi) = reach(&b, Some(Mat::Bamboo));
            assert!(
                lo.x < -len + 0.15 && hi.x < 0.15 && hi.x > 0.0,
                "{lo} to {hi}"
            );
            assert!(hi.y < 0.03, "it hangs under the eave: {hi}");
            let drop = gutter_drop(len);
            assert!((lo.y + drop).abs() < 0.03, "outlet at {}, {drop}", lo.y);
        }
    }

    /// An umbrella left open to dry lies on its rim and the end of its handle, neither
    /// through the deck nor over it; one that is up stands as high as it is told.
    #[test]
    fn umbrellas_stand_and_lie_on_the_deck() {
        for wide in [0.9, 1.1, 2.3] {
            let (lo, _) = reach(&built("umbrella", [wide, 2.3, wide], 0), None);
            assert!(lo.y.abs() < 0.03, "{wide} m wide: {} off the deck", lo.y);
        }
        let (lo, hi) = reach(&built("umbrella", [2.3, 2.75, 2.3], UMBRELLA_UP), None);
        assert!(
            lo.y.abs() < 0.03 && (hi.y - 2.8).abs() < 0.1,
            "{lo} to {hi}"
        );
    }
}
