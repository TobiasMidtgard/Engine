//! What stands in a house: a bed made up with straw, linen and a woven blanket, chairs with
//! rush seats, trestle benches and tables laid for a meal, the hearth and its pots, a joiner's
//! bench, a smith's anvil and a bar counter.
//!
//! Each piece's origin is the middle of its foot on the floor and its front is +z; a bed's
//! head is at -z. `seed / 25` rolls what lies on it and how it is worn.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::{cylinder, torus, uv_sphere};
use engine_render::{Mesh, Vertex};

use super::landmarks::{cloth, outside};
use super::props::pail;
use crate::build::Builder;
use crate::mats::Mat;
use crate::pattern::{Art, FLAME_FRAMES, wool};
use crate::{KitPiece, LEVEL};

/// Table flag: nothing on it.
pub const TABLE_BARE: u32 = 1;

// ------------------------------------------------------------------------------- shapes

/// A shape turned on a lathe: `profile` is [radius, height] from the foot up the outside
/// (and on down the inside, for a bowl). Corners sharper than about 45 degrees stay crisp.
pub(super) fn lathe(profile: &[[f32; 2]], segs: u32) -> Mesh {
    let mut mesh = Mesh::default();
    let normal = |i: usize| {
        let (a, b) = (Vec2::from(profile[i]), Vec2::from(profile[i + 1]));
        let d = b - a;
        Vec2::new(d.y, -d.x).normalize_or(Vec2::X)
    };
    let runs = profile.len() - 1;
    for i in 0..runs {
        let n = normal(i);
        let soft = |other: usize| {
            let o = normal(other);
            if o.dot(n) > 0.7 {
                (o + n).normalize()
            } else {
                n
            }
        };
        let low = if i > 0 { soft(i - 1) } else { n };
        let high = if i + 1 < runs { soft(i + 1) } else { n };
        let base = mesh.vertices.len() as u32;
        for k in 0..=segs {
            let a = TAU * k as f32 / segs as f32;
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            for (p, n) in [(profile[i], low), (profile[i + 1], high)] {
                mesh.vertices.push(Vertex::new(
                    out * p[0] + Vec3::Y * p[1],
                    out * n.x + Vec3::Y * n.y,
                    Vec2::new(k as f32 / segs as f32, p[1]),
                ));
            }
        }
        for k in 0..segs {
            let q = base + k * 2;
            mesh.indices
                .extend_from_slice(&[q, q + 1, q + 2, q + 2, q + 1, q + 3]);
        }
    }
    mesh
}

/// A stuffed thing (`size` = width, thickness, length): puffed in the middle, thin at its
/// seams, its corners drawn out by `pinch` and its faces uneven by `lumps` meters, drawn
/// `n` squares by `n` a side.
pub(super) fn cushion(size: Vec3, pinch: f32, lumps: f32, k: f32, n: usize) -> Mesh {
    let mut mesh = Mesh::default();
    let at = |i: f32, j: f32, side: f32| {
        // Points crowd toward the seams, where it curves most.
        let (u, v) = ((i * FRAC_PI_2).sin(), (j * FRAC_PI_2).sin());
        let puff = ((1.0 - u.powi(4)) * (1.0 - v.powi(4))).max(0.0).sqrt();
        let lump = ((u * 4.1 + k).sin() + (v * 5.3 + k * 1.9).sin()) * 0.5 * lumps * puff;
        Vec3::new(
            size.x * 0.5 * u * (1.0 - pinch * (1.0 - v.powi(4))),
            side * size.y * 0.5 * puff + lump,
            size.z * 0.5 * v * (1.0 - pinch * (1.0 - u.powi(4))),
        )
    };
    for side in [1.0f32, -1.0] {
        let base = mesh.vertices.len() as u32;
        for j in 0..=n {
            for i in 0..=n {
                let (s, t) = (
                    i as f32 / n as f32 * 2.0 - 1.0,
                    j as f32 / n as f32 * 2.0 - 1.0,
                );
                let e = 0.02;
                let across = at((s + e).min(1.0), t, side) - at((s - e).max(-1.0), t, side);
                let along = at(s, (t + e).min(1.0), side) - at(s, (t - e).max(-1.0), side);
                let out = along.cross(across).normalize_or(Vec3::Y) * side;
                mesh.vertices
                    .push(Vertex::new(at(s, t, side), out, Vec2::new(s, t)));
            }
        }
        let row = n as u32 + 1;
        for j in 0..n as u32 {
            for i in 0..n as u32 {
                let a = base + j * row + i;
                let (b, c, d) = (a + 1, a + row, a + row + 1);
                if side > 0.0 {
                    mesh.indices.extend_from_slice(&[a, c, b, b, c, d]);
                } else {
                    mesh.indices.extend_from_slice(&[a, b, c, b, d, c]);
                }
            }
        }
    }
    mesh
}

/// A board's own shade of its wood for what follows, `lo..hi` of the material's colour.
pub(super) fn grain(b: &mut Builder, lo: f32, hi: f32) {
    // (Oak and elm that have been handled for years: browner than the fresh boards of
    // [`Mat::Planks`].)
    grain_of(b, HANDLED, lo, hi);
}

pub(super) const HANDLED: Vec3 = Vec3::new(0.8, 0.9, 1.0);

pub(super) fn grain_of(b: &mut Builder, wood: Vec3, lo: f32, hi: f32) {
    let t = b.rng.range(lo, hi);
    let warm = b.rng.s() * 0.06;
    b.tinted(wood * Vec3::new(1.0 + warm, 1.0, 1.0 - warm) * t);
}

/// Flames `w` wide and `h` tall standing on `at`, across the line at `turn` about the
/// upright: one of a fire's pictures ([`Art::Flame`]) on a sheet that bellies a little.
pub(super) fn fire_sheet(b: &mut Builder, at: Vec3, w: f32, h: f32, turn: f32, k: u8) {
    const N: usize = 6;
    let mut mesh = Mesh::default();
    for j in 0..=N {
        for i in 0..=N {
            let (u, v) = (i as f32 / N as f32, j as f32 / N as f32);
            let bend = 0.12 * w * ((u - 0.5) * PI * 2.0 + v * 2.0 + k as f32).sin();
            mesh.vertices.push(Vertex::new(
                Vec3::new((u - 0.5) * w, (1.0 - v) * h, bend),
                Vec3::Z,
                Vec2::new(u, v),
            ));
        }
    }
    for j in 0..N as u32 {
        for i in 0..N as u32 {
            let a = j * (N as u32 + 1) + i;
            let c = a + N as u32 + 1;
            mesh.indices
                .extend_from_slice(&[a, c, a + 1, a + 1, c, c + 1]);
        }
    }
    b.plain();
    b.add(
        Mat::Drawn(Art::Flame(k % FLAME_FRAMES)),
        &mesh,
        at,
        Quat::from_rotation_y(turn),
    );
}

/// A top of planks along x: `n` of them making `size` (length, thickness, depth) with its
/// upper face at `y`, each a little longer or shorter and a shade of its own.
pub(super) fn plank_top(b: &mut Builder, mat: Mat, size: Vec3, y: f32, n: usize) {
    let w = size.z / n as f32;
    for i in 0..n {
        grain(b, 0.78, 1.12);
        let z = -size.z * 0.5 + w * (i as f32 + 0.5);
        let dy = b.rng.s() * 0.0025;
        b.bevel(
            mat,
            Vec3::new(size.x + b.rng.s() * 0.015, size.y, w - 0.006),
            Vec3::new(b.rng.s() * 0.006, y - size.y * 0.5 + dy, z),
            Quat::from_rotation_x(b.rng.s() * 0.006),
        );
    }
    b.plain();
}

// -------------------------------------------------------------------------- small things

const CLAY: Vec3 = Vec3::new(1.5, 1.25, 1.1);
/// A loaf's crust on top and down its sides, as tints of [`Mat::Rope`].
const CRUST: Vec3 = Vec3::new(0.62, 0.43, 0.36);
const GOLDEN: Vec3 = Vec3::new(1.35, 1.15, 0.95);

/// An earthenware jug `h` tall standing at `at`, its handle toward `turn`; glazed `glaze`
/// from the shoulder up, the bare clay under it.
pub(super) fn jug(b: &mut Builder, at: Vec3, h: f32, turn: f32, glaze: Vec3) {
    b.at(at, Quat::from_rotation_y(turn), |b| {
        let s = h / 0.3;
        let turned = |list: &[[f32; 2]]| {
            let list: Vec<_> = list.iter().map(|p| [p[0] * s, p[1] * s]).collect();
            lathe(&list, 16)
        };
        b.tinted(CLAY);
        let foot = turned(&[
            [0.0, 0.0],
            [0.058, 0.0],
            [0.062, 0.012],
            [0.085, 0.06],
            [0.097, 0.11],
        ]);
        b.add(Mat::ClayTile, &foot, Vec3::ZERO, Quat::IDENTITY);
        b.tinted(glaze);
        let body = turned(&[
            [0.098, 0.108],
            [0.1, 0.13],
            [0.092, 0.17],
            [0.07, 0.205],
            [0.05, 0.235],
            [0.046, 0.26],
            [0.056, 0.297],
            [0.052, 0.3],
            [0.04, 0.26],
            [0.04, 0.2],
        ]);
        b.add(Mat::Ceramic, &body, Vec3::ZERO, Quat::IDENTITY);
        let mut last = Vec3::new(0.052, 0.285, 0.0) * s;
        for (x, y) in [(0.09, 0.29), (0.122, 0.26), (0.122, 0.21), (0.092, 0.165)] {
            let next = Vec3::new(x, y, 0.0) * s;
            b.rod(Mat::Ceramic, last, next, 0.0095 * s, 7);
            last = next;
        }
    });
    b.plain();
}

/// A bowl `r` round at its rim standing at `at`, `mat` tinted `tint`.
pub(super) fn bowl(b: &mut Builder, at: Vec3, r: f32, mat: Mat, tint: Vec3) {
    b.tinted(tint);
    let list: Vec<_> = [
        [0.0, 0.0],
        [0.42, 0.0],
        [0.44, 0.07],
        [0.72, 0.2],
        [0.94, 0.42],
        [1.0, 0.6],
        [0.95, 0.6],
        [0.86, 0.42],
        [0.62, 0.24],
        [0.0, 0.14],
    ]
    .iter()
    .map(|p: &[f32; 2]| [p[0] * r, p[1] * r])
    .collect();
    b.add(mat, &lathe(&list, 18), at, Quat::IDENTITY);
    b.plain();
}

/// A stave mug of ale standing at `at`, its handle toward `turn`.
pub(super) fn mug(b: &mut Builder, at: Vec3, turn: f32) {
    b.at(at, Quat::from_rotation_y(turn), |b| {
        grain(b, 0.75, 1.0);
        let body = lathe(
            &[
                [0.0, 0.0],
                [0.048, 0.0],
                [0.05, 0.01],
                [0.043, 0.13],
                [0.037, 0.13],
                [0.038, 0.11],
            ],
            12,
        );
        b.add(Mat::Planks, &body, Vec3::ZERO, Quat::IDENTITY);
        b.beam(
            Mat::Beam,
            Vec3::new(0.045, 0.105, 0.0),
            Vec3::new(0.08, 0.1, 0.0),
            0.014,
            0.02,
        );
        b.beam(
            Mat::Beam,
            Vec3::new(0.076, 0.107, 0.0),
            Vec3::new(0.07, 0.03, 0.0),
            0.014,
            0.02,
        );
        b.beam(
            Mat::Beam,
            Vec3::new(0.075, 0.032, 0.0),
            Vec3::new(0.046, 0.03, 0.0),
            0.014,
            0.02,
        );
        b.plain();
        for (y, r) in [(0.028, 0.05), (0.1, 0.0465)] {
            b.add(Mat::Iron, &torus(r, 0.003, 14), Vec3::Y * y, Quat::IDENTITY);
        }
        // The head on the ale.
        b.tinted(Vec3::new(0.95, 0.86, 0.68));
        b.add(
            Mat::Linen,
            &uv_sphere(0.037, 10),
            Vec3::Y * 0.1,
            Quat::from_rotation_y(0.3),
        );
    });
    b.plain();
}

/// A loaf at `at`: a round one with a cross cut in it, or a long one with slashes.
pub(super) fn loaf(b: &mut Builder, at: Vec3, long: bool, turn: f32) {
    let k = b.rng.range(0.0, 9.0);
    let t = b.rng.range(0.85, 1.15);
    b.at(at, Quat::from_rotation_y(turn), |b| {
        let size = if long {
            Vec3::new(0.32, 0.11, 0.12)
        } else {
            Vec3::new(0.2, 0.13, 0.19)
        };
        // Baked dark on top and golden down its sides, with flour left on it.
        let half = size * 0.5;
        let shape = |u: f32, v: f32| {
            let (a, up) = (-u * TAU, (v * 2.1).cos());
            let round = (v * 2.1).sin().powf(0.8);
            let lump = 1.0 + 0.04 * (a * 3.0 + k).sin() + 0.03 * (a * 5.0 + k * 2.0).cos() * v;
            let y = size.y * (0.4 + if up > 0.0 { 0.6 } else { 0.8 } * up);
            Vec3::new(
                a.cos() * half.x * round * lump,
                y,
                a.sin() * half.z * round * lump,
            )
        };
        let shade = |u: f32, v: f32| {
            let a = u * TAU;
            let flour = ((a * 4.0 + k).sin() * (v * 9.0 + k * 3.0).cos()).max(0.0) * (1.0 - v);
            CRUST
                .lerp(GOLDEN, v * v)
                .lerp(Vec3::new(1.5, 1.95, 3.6), 0.45 * flour * flour)
        };
        b.tinted(Vec3::splat(t));
        b.add(
            Mat::Rope,
            &outside(cloth(18, 7, &shape, &shade)),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
        b.tinted(Vec3::new(1.7, 1.75, 2.2));
        let cuts: &[(f32, f32)] = if long {
            &[(-0.09, 0.6), (-0.03, 0.6), (0.03, 0.6), (0.09, 0.6)]
        } else {
            &[(0.0, 0.4), (0.0, 0.4 + FRAC_PI_2)]
        };
        for (x, a) in cuts {
            b.add(
                Mat::Rope,
                &cushion(Vec3::new(0.105, 0.012, 0.022), 0.0, 0.0, 0.0, 4),
                Vec3::new(*x, size.y * 0.975, 0.0),
                Quat::from_rotation_y(*a),
            );
        }
    });
    b.plain();
}

/// A candle on a brass stick at `at`, lit.
pub(super) fn candle(b: &mut Builder, at: Vec3, h: f32) {
    let stick = lathe(
        &[
            [0.0, 0.0],
            [0.055, 0.0],
            [0.056, 0.008],
            [0.03, 0.016],
            [0.012, 0.03],
            [0.011, 0.05],
            [0.02, 0.06],
            [0.011, 0.07],
            [0.012, 0.09],
            [0.032, 0.1],
            [0.032, 0.105],
            [0.0, 0.104],
        ],
        14,
    );
    b.plain();
    b.add(Mat::Brass, &stick, at, Quat::IDENTITY);
    b.tinted(Vec3::new(1.0, 0.95, 0.8));
    let wax = lathe(
        &[
            [0.022, 0.102],
            [0.0165, 0.112],
            [0.015, 0.1 + h],
            [0.0, 0.096 + h],
        ],
        10,
    );
    b.add(Mat::Linen, &wax, at, Quat::IDENTITY);
    // Drips down one side.
    for a in [0.4f32, 2.6] {
        let d = Vec3::new(a.cos(), 0.0, a.sin()) * 0.0155;
        let low = b.rng.range(0.35, 0.8);
        b.rod(
            Mat::Linen,
            at + d + Vec3::Y * (0.1 + h * low),
            at + d + Vec3::Y * (0.099 + h),
            0.004,
            5,
        );
    }
    b.plain();
    let flame = lathe(
        &[
            [0.0, 0.0],
            [0.006, 0.006],
            [0.0075, 0.016],
            [0.004, 0.032],
            [0.0, 0.046],
        ],
        8,
    );
    b.add(
        Mat::Flame,
        &flame,
        at + Vec3::Y * (0.106 + h),
        Quat::IDENTITY,
    );
}

/// An apple, onion or turnip `r` round resting at `at`.
pub(super) fn round_fruit(b: &mut Builder, at: Vec3, r: f32, tint: Vec3, stalk: bool) {
    let a = b.rng.range(0.0, TAU);
    let tip = Quat::from_rotation_y(a) * Quat::from_rotation_x(b.rng.range(0.0, 0.7));
    let t = b.rng.range(0.8, 1.2);
    b.tinted(tint * t);
    let body = lathe(
        &[
            [0.0, -0.84 * r],
            [0.86 * r, -0.45 * r],
            [r, 0.08 * r],
            [0.8 * r, 0.62 * r],
            [0.4 * r, 0.8 * r],
            [0.0, 0.62 * r],
        ],
        8,
    );
    b.add(Mat::Ceramic, &body, at + Vec3::Y * (r * 0.84), tip);
    if stalk {
        b.tinted(Vec3::new(0.3, 0.22, 0.14));
        let foot = at + Vec3::Y * (r * 0.84);
        b.rod(
            Mat::Bark,
            foot + tip * Vec3::new(0.0, r * 0.6, 0.0),
            foot + tip * Vec3::new(r * 0.12, r * 1.1, 0.0),
            r * 0.055,
            4,
        );
    }
    b.plain();
}

// ----------------------------------------------------------------------------- the bed

/// A plank bed made up for the night: turned posts, a boarded headboard, a straw mattress
/// over slats, linen turned down over a woven blanket that hangs down both sides.
/// `seed % 25` picks the blanket.
pub fn bed(p: &KitPiece, b: &mut Builder) {
    let (hx, hz) = (0.46, 0.96);
    // Posts, squared at the rails and turned above.
    for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let top = if z < 0.0 { 1.06 } else { 0.68 };
        let at = Vec3::new(x * hx, 0.0, z * hz);
        grain(b, 1.0, 1.35);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.085, top - 0.2, 0.085),
            at + Vec3::Y * (top - 0.2) * 0.5,
            Quat::IDENTITY,
        );
        let finial = lathe(
            &[
                [0.036, 0.0],
                [0.026, 0.014],
                [0.024, 0.05],
                [0.036, 0.062],
                [0.026, 0.076],
                [0.043, 0.112],
                [0.041, 0.145],
                [0.02, 0.17],
                [0.0, 0.176],
            ],
            12,
        );
        b.add(
            Mat::Beam,
            &finial,
            at + Vec3::Y * (top - 0.2),
            Quat::IDENTITY,
        );
    }
    // Headboard: boards between two rails, the upper one bowed.
    for i in 0..6 {
        let x = -0.35 + 0.14 * i as f32;
        let up = 0.83 + 0.07 * (1.0 - (x / 0.42) * (x / 0.42));
        grain(b, 0.7, 1.05);
        b.bevel(
            Mat::Planks,
            Vec3::new(0.134, up - 0.34, 0.026),
            Vec3::new(x, (up + 0.34) * 0.5, -hz),
            Quat::IDENTITY,
        );
        grain(b, 1.05, 1.25);
        let slope = -0.33 * x / 0.42;
        b.bevel(
            Mat::Beam,
            Vec3::new(0.15, 0.06, 0.05),
            Vec3::new(x, up + 0.012, -hz),
            Quat::from_rotation_z(slope),
        );
    }
    for i in 0..4 {
        grain(b, 0.7, 1.05);
        b.bevel(
            Mat::Planks,
            Vec3::new(0.205, 0.2, 0.024),
            Vec3::new(-0.315 + 0.21 * i as f32, 0.42, hz),
            Quat::IDENTITY,
        );
    }
    grain(b, 1.05, 1.25);
    b.bevel(
        Mat::Beam,
        Vec3::new(0.86, 0.06, 0.05),
        Vec3::new(0.0, 0.535, hz),
        Quat::IDENTITY,
    );
    for x in [-1.0f32, 1.0] {
        grain(b, 1.0, 1.25);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.045, 0.17, 1.86),
            Vec3::new(x * 0.455, 0.3, 0.0),
            Quat::IDENTITY,
        );
    }
    for i in 0..9 {
        grain(b, 0.7, 1.0);
        b.cube(
            Mat::Planks,
            Vec3::new(0.86, 0.022, 0.1),
            Vec3::new(0.0, 0.335, -0.86 + 0.215 * i as f32),
        );
    }
    // The straw mattress in its ticking, with straw out of a seam.
    let k = b.rng.range(0.0, 9.0);
    b.tinted(Vec3::new(0.8, 0.72, 0.56));
    b.add(
        Mat::Linen,
        &cushion(Vec3::new(0.92, 0.2, 1.88), 0.0, 0.012, k, 14),
        Vec3::new(0.0, 0.435, 0.0),
        Quat::IDENTITY,
    );
    b.plain();
    for _ in 0..9 {
        let at = Vec3::new(0.45, 0.4 + b.rng.f() * 0.05, -0.82 + b.rng.f() * 0.2);
        let to = Vec3::new(
            0.05 + b.rng.f() * 0.05,
            -0.05 - b.rng.f() * 0.07,
            b.rng.s() * 0.09,
        );
        b.rod(Mat::Hay, at, at + to, 0.0022, 3);
    }
    // A bolster and a pillow, each slept on.
    for (at, size, turn, tint) in [
        (
            Vec3::new(0.0, 0.58, -0.8),
            Vec3::new(0.86, 0.15, 0.26),
            0.02,
            Vec3::new(0.9, 0.84, 0.7),
        ),
        (
            Vec3::new(b.rng.s() * 0.05, 0.635, -0.67),
            Vec3::new(0.62, 0.14, 0.4),
            b.rng.s() * 0.12,
            Vec3::splat(1.0),
        ),
    ] {
        b.tinted(tint);
        let lie = Quat::from_rotation_y(turn) * Quat::from_rotation_x(0.2);
        b.add(
            Mat::Linen,
            &cushion(size, 0.07, 0.012, k * 1.7 + at.z, 12),
            at,
            lie,
        );
    }
    b.plain();
    // The blanket, over the mattress and down both sides in folds.
    let (half, drop) = (0.475, 0.26);
    let (head, foot) = (-0.4, 0.915);
    let over = move |lift: f32, from: f32, to: f32, drop: f32| {
        move |u: f32, v: f32| {
            let s = (u - 0.5) * 2.0 * (half + drop);
            let z = from + (to - from) * v;
            let side = s.signum();
            let past = (s.abs() - half).max(0.0);
            let hang = (past / drop).min(1.0);
            let wave = (z * 17.0 + k + side * 1.3).sin() * 0.6 + (z * 31.0 + k * 2.0).sin() * 0.4;
            let round = 1.0 - (s.abs() / half).min(1.0).powi(8);
            let rumple = ((s * 6.0 + k).sin() + (z * 7.0 + k * 1.3 + s * 3.0).sin()) * 0.008;
            Vec3::new(
                side * (s.abs().min(half) + hang * (0.018 + 0.022 * wave) + lift * hang),
                0.505 + 0.045 * round + rumple * round - past * (1.0 + 0.1 * wave) + lift,
                z + hang * 0.012 * (z * 23.0 + k).cos(),
            )
        }
    };
    let dyes = (p.seed % 25 % 5) as u8;
    let stripe = wool(dyes)[1];
    b.add(
        Mat::Drawn(Art::Blanket(dyes)),
        &cloth(40, 40, &over(0.012, head, foot, drop), &|_, _| Vec3::ONE),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    // The sheet, turned down over the blanket's edge.
    let white = |_: f32, v: f32| Vec3::splat(0.95 - 0.05 * v);
    b.add(
        Mat::Linen,
        &cloth(
            36,
            6,
            &over(0.022, head - 0.03, head + 0.17, drop * 0.86),
            &white,
        ),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    // A second blanket folded at the foot, some beds.
    if b.rng.pick(2) == 0 {
        for i in 0..3 {
            b.tinted(stripe * (1.0 - 0.08 * i as f32));
            b.add(
                Mat::Linen,
                &cushion(
                    Vec3::new(0.7 - 0.012 * i as f32, 0.045, 0.34),
                    0.0,
                    0.004,
                    k + i as f32,
                    8,
                ),
                Vec3::new(0.02, 0.6 + 0.036 * i as f32, 0.68),
                Quat::from_rotation_y(0.05 - 0.03 * i as f32),
            );
        }
    }
    b.plain();
}

// ------------------------------------------------------------------------ chair and bench

/// A ladder-back chair: raked back posts, three bowed slats, turned stretchers and a seat
/// woven of rush.
pub fn chair(_p: &KitPiece, b: &mut Builder) {
    let shade = b.rng.range(0.9, 1.4);
    let wood = |b: &mut Builder| {
        let t = shade * b.rng.range(0.93, 1.07);
        b.tinted(Vec3::new(t * 1.02, t, t * 0.96));
    };
    let back = |y: f32| -0.19 - 0.09 * ((y - 0.42).max(0.0) / 0.55);
    for x in [-1.0f32, 1.0] {
        wood(b);
        b.beam(
            Mat::Beam,
            Vec3::new(x * 0.19, 0.0, -0.2),
            Vec3::new(x * 0.19, 0.44, -0.19),
            0.04,
            0.04,
        );
        b.beam(
            Mat::Beam,
            Vec3::new(x * 0.19, 0.43, -0.19),
            Vec3::new(x * 0.195, 0.95, back(0.95)),
            0.04,
            0.036,
        );
        b.add(
            Mat::Beam,
            &lathe(
                &[
                    [0.017, 0.0],
                    [0.013, 0.01],
                    [0.023, 0.03],
                    [0.014, 0.052],
                    [0.0, 0.056],
                ],
                8,
            ),
            Vec3::new(x * 0.195, 0.945, back(0.95)),
            Quat::IDENTITY,
        );
        let leg = lathe(
            &[
                [0.0, 0.0],
                [0.017, 0.0],
                [0.021, 0.06],
                [0.024, 0.17],
                [0.018, 0.19],
                [0.024, 0.21],
                [0.024, 0.45],
                [0.02, 0.465],
                [0.0, 0.467],
            ],
            10,
        );
        wood(b);
        b.add(
            Mat::Beam,
            &leg,
            Vec3::new(x * 0.21, 0.0, 0.2),
            Quat::IDENTITY,
        );
        // Stretchers at the side, two heights.
        for y in [0.15, 0.29] {
            wood(b);
            b.rod(
                Mat::Beam,
                Vec3::new(x * 0.19, y, -0.19),
                Vec3::new(x * 0.21, y, 0.2),
                0.011,
                7,
            );
        }
    }
    for (y, z) in [(0.2, 0.2), (0.33, 0.2), (0.22, -0.195)] {
        wood(b);
        b.rod(
            Mat::Beam,
            Vec3::new(-0.2, y, z),
            Vec3::new(0.2, y, z),
            0.011,
            7,
        );
    }
    // Slats bowed backward.
    for y in [0.58f32, 0.72, 0.86] {
        wood(b);
        let bow = |t: f32| {
            Vec3::new(
                (t - 0.5) * 0.375,
                y,
                back(y) - 0.028 * (1.0 - (2.0 * t - 1.0).powi(2)),
            )
        };
        for i in 0..5 {
            let (a, c) = (bow(i as f32 / 5.0), bow((i + 1) as f32 / 5.0));
            let along = c - a;
            let turn =
                Quat::from_rotation_y(-along.z.atan2(along.x)) * Quat::from_rotation_x(-0.12);
            b.cube_r(
                Mat::Beam,
                Vec3::new(along.length() + 0.004, 0.075, 0.012),
                (a + c) * 0.5,
                turn,
            );
        }
    }
    rush_seat(b, Vec3::new(0.0, 0.45, 0.005), 0.43, 0.42);
}

/// A seat of twisted rush round its four rails: strands run from every rail to the middle,
/// so the seat shows four triangles that meet in a cross.
fn rush_seat(b: &mut Builder, at: Vec3, w: f32, d: f32) {
    const ROWS: usize = 9;
    for side in 0..4 {
        let turn = Quat::from_rotation_y(FRAC_PI_2 * side as f32);
        let (half, deep) = if side % 2 == 0 {
            (w * 0.5, d * 0.5)
        } else {
            (d * 0.5, w * 0.5)
        };
        for i in 0..ROWS {
            let t = (i as f32 + 0.5) / ROWS as f32;
            let shade = b.rng.range(1.1, 1.55);
            b.tinted(Vec3::new(shade * 1.05, shade, shade * 0.72));
            let z = deep * (1.0 - t);
            let long = 2.0 * half * (1.0 - t) + 0.008;
            let y = -0.012 * t;
            b.add(
                Mat::Wicker,
                &cylinder(0.0135, 0.0135, long, 6),
                at + turn * Vec3::new(0.0, y, z),
                turn * Quat::from_rotation_z(FRAC_PI_2),
            );
        }
    }
    b.tinted(Vec3::new(0.9, 0.8, 0.55));
    b.cube(
        Mat::Wicker,
        Vec3::new(w - 0.02, 0.02, d - 0.02),
        at - Vec3::Y * 0.018,
    );
    b.plain();
}

/// A long bench: two planks worn hollow on splayed board legs with a wedged stretcher.
pub fn bench(p: &KitPiece, b: &mut Builder) {
    let w = p.size().x.max(0.8);
    plank_top(b, Mat::Planks, Vec3::new(w, 0.05, 0.36), 0.48, 2);
    let foot = w * 0.5 - 0.17;
    for x in [-1.0f32, 1.0] {
        // A board leg with an arch cut out of its foot: two shins and a head.
        grain(b, 0.75, 0.95);
        let lean = Quat::from_rotation_z(x * -0.13);
        b.at(Vec3::new(x * foot, 0.0, 0.0), lean, |b| {
            b.bevel(
                Mat::Planks,
                Vec3::new(0.045, 0.28, 0.3),
                Vec3::new(0.0, 0.295, 0.0),
                Quat::IDENTITY,
            );
            for z in [-1.0f32, 1.0] {
                b.bevel(
                    Mat::Planks,
                    Vec3::new(0.045, 0.2, 0.09),
                    Vec3::new(0.0, 0.1, z * 0.112),
                    Quat::from_rotation_x(z * -0.1),
                );
            }
        });
        // The wedge through the stretcher's end.
        grain(b, 1.1, 1.4);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.022, 0.12, 0.03),
            Vec3::new(x * (foot + 0.055), 0.25, 0.0),
            Quat::from_rotation_z(x * -0.1),
        );
    }
    grain(b, 0.75, 0.95);
    b.bevel(
        Mat::Planks,
        Vec3::new(foot * 2.0 + 0.2, 0.09, 0.03),
        Vec3::new(0.0, 0.25, 0.0),
        Quat::IDENTITY,
    );
    b.plain();
}

// ------------------------------------------------------------------------------ the table

/// A trestle table of five planks laid for a meal: bread on a board, a jug, bowls and mugs,
/// a candle. `seed / 25` lays it differently; flag [`TABLE_BARE`] clears it.
pub fn table(p: &KitPiece, b: &mut Builder) {
    let (w, d, top) = (p.size().x.max(1.0), p.size().z.max(0.6), 0.79);
    let n = ((d / 0.18).round() as usize).max(3);
    plank_top(b, Mat::Planks, Vec3::new(w, 0.05, d), top, n);
    for x in [-1.0f32, 1.0] {
        // Battens under the top hold the planks; crossed legs stand under them.
        grain(b, 1.0, 1.3);
        let at = x * (w * 0.5 - 0.22);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.09, 0.06, d - 0.1),
            Vec3::new(at, top - 0.08, 0.0),
            Quat::IDENTITY,
        );
        for s in [-1.0f32, 1.0] {
            grain(b, 1.0, 1.3);
            b.beam(
                Mat::Beam,
                Vec3::new(at + s * 0.021, 0.0, s * (d * 0.5 - 0.06)),
                Vec3::new(at + s * 0.021, top - 0.1, -s * (d * 0.5 - 0.17)),
                0.075,
                0.042,
            );
        }
        b.plain();
        b.add(
            Mat::Iron,
            &cylinder(0.014, 0.014, 0.1, 8),
            Vec3::new(at, 0.36, 0.0),
            Quat::from_rotation_z(FRAC_PI_2),
        );
    }
    grain(b, 1.0, 1.25);
    b.bevel(
        Mat::Beam,
        Vec3::new(w - 0.34, 0.075, 0.045),
        Vec3::new(0.0, 0.42, 0.0),
        Quat::IDENTITY,
    );
    b.plain();
    if p.flags & TABLE_BARE != 0 {
        return;
    }
    let flip = if b.rng.pick(2) == 0 { 1.0 } else { -1.0 };
    let spot = |x: f32, z: f32| Vec3::new(x * w * flip, top, z * d);
    // Bread on a board, a slice off it and the knife.
    let board = spot(-0.2, 0.05);
    grain(b, 0.6, 0.8);
    b.at(board, Quat::from_rotation_y(0.2 * flip), |b| {
        b.soft(
            Mat::Planks,
            Vec3::new(0.38, 0.02, 0.22),
            0.008,
            Vec3::Y * 0.01,
            Quat::IDENTITY,
        );
    });
    let long = b.rng.pick(2) == 0;
    loaf(b, board + Vec3::new(-0.03, 0.02, 0.0), long, 0.3 * flip);
    b.plain();
    let knife = board + Vec3::new(0.12, 0.026, 0.085);
    b.at(knife, Quat::from_rotation_y(0.5), |b| {
        b.cube(
            Mat::Lead,
            Vec3::new(0.13, 0.003, 0.022),
            Vec3::new(0.06, 0.0, 0.0),
        );
        b.tinted(Vec3::splat(0.8));
        b.soft(
            Mat::Beam,
            Vec3::new(0.09, 0.016, 0.022),
            0.007,
            Vec3::new(-0.05, 0.004, 0.0),
            Quat::IDENTITY,
        );
    });
    let glaze = [
        Vec3::new(0.32, 0.4, 0.28),
        Vec3::new(0.5, 0.26, 0.11),
        Vec3::new(0.22, 0.3, 0.42),
    ][b.rng.pick(3)];
    jug(b, spot(0.06, -0.14), 0.27, 0.8, glaze);
    // A dish of apples, or of pears gone gold.
    let dish = spot(0.27, 0.0);
    bowl(b, dish, 0.16, Mat::ClayTile, CLAY);
    let fruit = [Vec3::new(0.5, 0.06, 0.035), Vec3::new(0.55, 0.45, 0.09)][b.rng.pick(2)];
    for i in 0..6 {
        let a = TAU * i as f32 / 5.0;
        let (r, up) = if i == 5 { (0.0, 0.1) } else { (0.074, 0.045) };
        round_fruit(
            b,
            dish + Vec3::new(a.cos() * r, up, a.sin() * r),
            0.041,
            fruit,
            true,
        );
    }
    // Places laid, each a bowl, a spoon and a mug.
    let places = [
        (-0.33f32, 0.34f32),
        (0.1, 0.33),
        (-0.1, -0.35),
        (0.36, -0.32),
    ];
    let laid = 2 + b.rng.pick(3);
    for (x, z) in places.into_iter().take(laid) {
        let at = spot(x, z);
        let wood = Vec3::splat(b.rng.range(0.55, 0.8));
        bowl(b, at, 0.085, Mat::Planks, wood);
        b.tinted(Vec3::new(1.6, 0.95, 0.4));
        b.add(
            Mat::Liquor,
            &cylinder(0.071, 0.071, 0.002, 14),
            at + Vec3::Y * 0.036,
            Quat::IDENTITY,
        );
        let out = z.signum();
        let spoon = at + Vec3::new(0.13, 0.008, 0.0);
        b.tinted(wood * 1.1);
        b.rod(
            Mat::Planks,
            spoon + Vec3::new(0.0, 0.0, 0.07 * out),
            spoon - Vec3::new(0.004, -0.002, 0.05 * out),
            0.005,
            5,
        );
        b.add(
            Mat::Planks,
            &cushion(Vec3::new(0.032, 0.012, 0.045), 0.0, 0.0, 0.0, 4),
            spoon - Vec3::new(0.004, -0.001, 0.066 * out),
            Quat::IDENTITY,
        );
        let turn = b.rng.range(0.0, TAU);
        mug(b, at + Vec3::new(-0.14, 0.0, -0.05 * out), turn);
    }
    candle(b, spot(-0.02, 0.12), 0.12);
    // Crumbs.
    b.tinted(CRUST * 1.5);
    for _ in 0..12 {
        let at = board + Vec3::new(b.rng.s() * 0.26, 0.004, b.rng.s() * 0.18);
        b.cube(Mat::Linen, Vec3::splat(0.007), at);
    }
    b.plain();
}

// ------------------------------------------------------------------------------ the hearth

/// Rough stones laid in courses to fill a block of masonry from `lo` to `hi`: each stone
/// stands out a little of its own.
fn masonry(b: &mut Builder, lo: Vec3, hi: Vec3, tint: &dyn Fn(Vec3) -> f32) {
    let size = hi - lo;
    b.tinted(Vec3::splat(0.5 * tint((lo + hi) * 0.5)));
    b.cube(Mat::Mortar, size - Vec3::splat(0.03), (lo + hi) * 0.5);
    let rows = ((size.y / 0.17).round() as usize).max(1);
    let h = size.y / rows as f32;
    let long = size.x.max(size.z);
    let along_x = size.x >= size.z;
    let thick = size.x.min(size.z);
    for r in 0..rows {
        let mut s = 0.0;
        // Every other course starts with half a stone.
        let mut next = b.rng.range(0.16, 0.3) * if r % 2 == 0 { 1.0 } else { 0.55 };
        while s < long - 0.001 {
            let mut len = next.min(long - s);
            if long - s - len < 0.1 {
                len = long - s;
            }
            let at = s + len * 0.5;
            let out = b.rng.range(-0.004, 0.018);
            let mid = Vec3::new(
                if along_x {
                    lo.x + at
                } else {
                    (lo.x + hi.x) * 0.5
                },
                lo.y + h * (r as f32 + 0.5),
                if along_x {
                    (lo.z + hi.z) * 0.5
                } else {
                    lo.z + at
                },
            );
            let block = Vec3::new(len - 0.012, h - 0.012, thick + out * 2.0);
            let t = tint(mid) * b.rng.range(0.78, 1.12);
            let warm = b.rng.s() * 0.05;
            b.tinted(Vec3::new(t * (1.0 + warm), t, t * (1.0 - warm)));
            let turn = if along_x { 0.0 } else { FRAC_PI_2 };
            b.bevel(
                Mat::Stone,
                block,
                mid,
                Quat::from_rotation_y(turn) * Quat::from_rotation_z(b.rng.s() * 0.012),
            );
            s += len;
            next = b.rng.range(0.18, 0.36);
        }
    }
    b.plain();
}

/// An open hearth against a wall: flagstones, sooted stone cheeks, an oak beam over the
/// fire with the household's jugs on it, a plastered hood up to the ceiling; in it split
/// logs on fire dogs, a pot on its crane, and beside it wood, a poker and a broom.
pub fn hearth(_p: &KitPiece, b: &mut Builder) {
    let (half, back, front) = (0.9, -0.55, 0.55);
    // Flags underfoot, raised a step.
    let mut x = -half;
    for w in [0.55, 0.68, 0.57] {
        let t = b.rng.range(0.75, 1.0);
        b.tinted(Vec3::splat(t));
        b.soft(
            Mat::Footing,
            Vec3::new(w - 0.01, 0.16, front - back),
            0.02,
            Vec3::new(x + w * 0.5, 0.08, 0.0),
            Quat::IDENTITY,
        );
        x += w;
    }
    b.solid(
        Mat::Footing,
        Vec3::new(1.8, 0.16, 1.1),
        Vec3::Y * 0.08,
        Quat::IDENTITY,
    );
    // Soot: black over the fire, less to the sides and above.
    let soot = |p: Vec3| {
        let far = ((p.x / 0.62).powi(2) + ((p.y - 0.6) / 0.9).powi(2)).sqrt();
        (0.2 + 0.65 * far).min(1.0)
    };
    masonry(
        b,
        Vec3::new(-half + 0.02, 0.16, back),
        Vec3::new(half - 0.02, 1.42, back + 0.2),
        &soot,
    );
    for side in [-1.0f32, 1.0] {
        let (a, c) = (side * (half - 0.26), side * half);
        masonry(
            b,
            Vec3::new(a.min(c), 0.16, back + 0.2),
            Vec3::new(a.max(c), 1.42, 0.2),
            &|p| (0.5 + 0.5 * (p.z + 0.5)).clamp(0.45, 1.0),
        );
        b.solid(
            Mat::Stone,
            Vec3::new(0.26, 1.3, 0.55),
            Vec3::new(side * (half - 0.13), 0.8, -0.075),
            Quat::IDENTITY,
        );
    }
    b.solid(
        Mat::Stone,
        Vec3::new(1.8, 1.6, 0.22),
        Vec3::new(0.0, 0.95, back + 0.11),
        Quat::IDENTITY,
    );
    // The oak beam, adzed, and a shelf board on it.
    grain(b, 0.85, 1.1);
    b.bevel(
        Mat::Beam,
        Vec3::new(1.92, 0.24, 0.24),
        Vec3::new(0.0, 1.53, 0.1),
        Quat::IDENTITY,
    );
    grain(b, 0.6, 0.8);
    b.bevel(
        Mat::Planks,
        Vec3::new(2.0, 0.04, 0.34),
        Vec3::new(0.0, 1.67, 0.12),
        Quat::IDENTITY,
    );
    // The hood: four sloping plastered faces from the beam up to the flue.
    let (y0, y1) = (1.68, 2.94);
    let low = [
        Vec3::new(-0.86, y0, back),
        Vec3::new(-0.86, y0, 0.04),
        Vec3::new(0.86, y0, 0.04),
        Vec3::new(0.86, y0, back),
    ];
    let high = [
        Vec3::new(-0.42, y1, back),
        Vec3::new(-0.42, y1, -0.16),
        Vec3::new(0.42, y1, -0.16),
        Vec3::new(0.42, y1, back),
    ];
    let bulge = |a: Vec3, c: Vec3, e: Vec3, f: Vec3| {
        move |u: f32, v: f32| {
            let flat = a
                .lerp(c, u)
                .lerp(e.lerp(f, u), v * v * (3.0 - 2.0 * v) * 0.35 + v * 0.65);
            flat + Vec3::new(
                0.0,
                0.0,
                0.004 * ((u * 9.0).sin() + (v * 7.0 + u * 4.0).sin()),
            )
        }
    };
    let smoke = |_: f32, v: f32| {
        let t = 0.62 + 0.38 * (v * 3.0).min(1.0);
        Vec3::new(t, t * 0.985, t * 0.95)
    };
    for i in 0..3 {
        let face = bulge(low[i], low[i + 1], high[i], high[i + 1]);
        b.plain();
        b.add(
            Mat::Plaster,
            &cloth(10, 12, &face, &smoke),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
    }
    b.plain();
    hearth_fire(b);
    // On the shelf: jugs, a plate on edge, a candle.
    let y = 1.69;
    jug(
        b,
        Vec3::new(-0.72, y, 0.12),
        0.25,
        2.6,
        Vec3::new(0.32, 0.4, 0.28),
    );
    jug(
        b,
        Vec3::new(-0.5, y, 0.14),
        0.17,
        0.5,
        Vec3::new(0.5, 0.26, 0.11),
    );
    candle(b, Vec3::new(0.76, y, 0.14), 0.14);
    for i in 0..3 {
        bowl(
            b,
            Vec3::new(0.5, y + 0.02 * i as f32, 0.12),
            0.1,
            Mat::ClayTile,
            CLAY * (1.0 - 0.1 * i as f32),
        );
    }
    // Split wood stacked at the left, a broom and a poker at the right.
    for row in 0..4 {
        for i in 0..(5 - row) {
            let at = Vec3::new(
                -1.32 + 0.12 * i as f32 + 0.06 * row as f32,
                0.055 + 0.095 * row as f32,
                -0.3 + b.rng.s() * 0.02,
            );
            split_log(b, at, 0.42, 0.055, FRAC_PI_2 + b.rng.s() * 0.05);
        }
    }
    b.rod(
        Mat::Iron,
        Vec3::new(1.0, 0.0, 0.02),
        Vec3::new(0.97, 0.98, -0.18),
        0.009,
        6,
    );
    b.add(
        Mat::Iron,
        &torus(0.03, 0.007, 10),
        Vec3::new(0.97, 1.01, -0.185),
        Quat::from_rotation_x(FRAC_PI_2),
    );
    let (foot, head) = (Vec3::new(1.2, 0.3, -0.18), Vec3::new(1.13, 1.42, -0.42));
    grain(b, 0.8, 1.0);
    b.rod(Mat::Planks, foot, head, 0.013, 7);
    for _ in 0..26 {
        let t = b.rng.range(0.8, 1.2);
        b.tinted(Vec3::splat(t));
        let end = Vec3::new(1.21 + b.rng.s() * 0.09, 0.0, -0.13 + b.rng.s() * 0.05);
        b.rod(Mat::Hay, foot + Vec3::Y * 0.05, end, 0.0045, 4);
    }
    b.plain();
    b.add(
        Mat::Rope,
        &torus(0.02, 0.008, 8),
        foot + Vec3::Y * 0.02,
        Quat::IDENTITY,
    );
}

/// A log split in half, `len` long and `r` round, its flat side up; `turn` about upright.
fn split_log(b: &mut Builder, at: Vec3, len: f32, r: f32, turn: f32) {
    let roll = b.rng.range(0.0, TAU);
    let lie = Quat::from_rotation_y(turn) * Quat::from_rotation_x(roll);
    b.at(at, lie, |b| {
        let t = b.rng.range(0.8, 1.2);
        b.tinted(Vec3::splat(t));
        let arc: Vec<Vec2> = (0..=7)
            .map(|i| PI + PI * i as f32 / 7.0)
            .map(|a| Vec2::new(a.cos() * r, a.sin() * r * 0.95 + r * 0.3))
            .collect();
        b.prism(
            Mat::Bark,
            &arc,
            len,
            Vec3::ZERO,
            Quat::from_rotation_y(FRAC_PI_2),
        );
        grain(b, 1.0, 1.3);
        b.cube(
            Mat::Planks,
            Vec3::new(len + 0.004, 0.012, r * 1.9),
            Vec3::Y * (r * 0.3),
        );
    });
    b.plain();
}

/// The fire itself: iron dogs, logs burnt through in the middle, a bed of embers and ash,
/// and the pot over it on its crane and chain.
fn hearth_fire(b: &mut Builder) {
    let floor = 0.16;
    let z = -0.08;
    // Ash and embers in a heap.
    b.tinted(Vec3::splat(0.75));
    b.add(
        Mat::Mortar,
        &cushion(Vec3::new(0.86, 0.09, 0.5), 0.0, 0.01, 1.0, 12),
        Vec3::new(0.0, floor + 0.005, z),
        Quat::IDENTITY,
    );
    b.plain();
    for _ in 0..46 {
        let (a, r) = (b.rng.range(0.0, TAU), b.rng.f().sqrt());
        let at = Vec3::new(
            a.cos() * r * 0.3,
            floor + 0.045 * (1.2 - r) + 0.015,
            z + a.sin() * r * 0.16,
        );
        let s = b.rng.range(0.02, 0.045);
        let turn = Quat::from_rotation_y(a * 3.0) * Quat::from_rotation_x(a * 2.0);
        let lit = b.rng.f() < 0.75;
        if lit {
            b.tinted(Vec3::splat(b.rng.range(0.4, 1.0)));
        } else {
            b.tinted(Vec3::splat(0.25));
        }
        let mat = if lit { Mat::Ember } else { Mat::Bark };
        b.cube_r(mat, Vec3::new(s, s * 0.7, s * 0.8), at, turn);
    }
    b.plain();
    // Fire dogs: a bar on feet with a ball on its front post.
    for x in [-0.26f32, 0.26] {
        b.beam(
            Mat::Iron,
            Vec3::new(x, floor + 0.12, -0.34),
            Vec3::new(x, floor + 0.12, 0.2),
            0.022,
            0.022,
        );
        b.rod(
            Mat::Iron,
            Vec3::new(x, floor, 0.2),
            Vec3::new(x, floor + 0.3, 0.2),
            0.013,
            8,
        );
        b.ball(Mat::Brass, 0.028, Vec3::new(x, floor + 0.32, 0.2), 10);
        for s in [-1.0f32, 1.0] {
            b.rod(
                Mat::Iron,
                Vec3::new(x + s * 0.07, floor, 0.215),
                Vec3::new(x, floor + 0.09, 0.2),
                0.011,
                6,
            );
        }
        b.rod(
            Mat::Iron,
            Vec3::new(x, floor, -0.33),
            Vec3::new(x, floor + 0.12, -0.33),
            0.012,
            6,
        );
    }
    // Logs across the dogs: bark at their ends, char and glow in the middle.
    for (i, (y, dz, turn)) in [
        (0.18f32, -0.17f32, 0.06f32),
        (0.18, 0.02, -0.08),
        (0.18, 0.13, 0.1),
        (0.285, -0.09, 0.22),
        (0.28, 0.06, -0.16),
    ]
    .into_iter()
    .enumerate()
    {
        let r = 0.052 + 0.006 * (i % 3) as f32;
        let at = Vec3::new(b.rng.s() * 0.03, floor + y, z + dz);
        b.at(at, Quat::from_rotation_y(turn), |b| {
            let lie = Quat::from_rotation_z(FRAC_PI_2);
            for s in [-1.0f32, 1.0] {
                b.tinted(Vec3::splat(0.75));
                b.add(
                    Mat::Bark,
                    &cylinder(r, r, 0.2, 10),
                    Vec3::new(s * 0.27, 0.0, 0.0),
                    lie,
                );
                grain(b, 1.0, 1.25);
                b.add(
                    Mat::Planks,
                    &cylinder(r * 0.93, r * 0.93, 0.004, 10),
                    Vec3::new(s * 0.371, 0.0, 0.0),
                    lie,
                );
            }
            b.tinted(Vec3::splat(0.16));
            b.add(
                Mat::Bark,
                &cylinder(r * 0.95, r * 0.95, 0.36, 10),
                Vec3::ZERO,
                lie,
            );
            // Cracks that glow.
            for _ in 0..7 {
                let a = b.rng.range(2.6, 6.8);
                let x = b.rng.s() * 0.15;
                b.tinted(Vec3::splat(b.rng.range(0.5, 1.0)));
                b.cube_r(
                    Mat::Ember,
                    Vec3::new(b.rng.range(0.03, 0.07), 0.006, 0.014),
                    Vec3::new(x, a.sin() * r * 0.95, a.cos() * r * 0.95),
                    Quat::from_rotation_x(FRAC_PI_2 - a),
                );
            }
        });
    }
    b.plain();
    // Flames between the logs and up the back.
    for (x, dz, w, h, turn, k) in [
        (0.0f32, -0.12f32, 0.62f32, 0.5f32, 0.1f32, 0u8),
        (-0.05, 0.02, 0.5, 0.42, -0.35, 5),
        (0.08, 0.08, 0.4, 0.3, 0.45, 9),
    ] {
        fire_sheet(b, Vec3::new(x, floor + 0.14, z + dz), w, h, turn, k);
    }
    // The crane out of the left cheek, a chain, and the pot.
    let arm = 1.17;
    b.rod(
        Mat::Iron,
        Vec3::new(-0.6, 0.5, -0.3),
        Vec3::new(-0.6, 1.3, -0.3),
        0.017,
        8,
    );
    b.beam(
        Mat::Iron,
        Vec3::new(-0.62, arm, -0.3),
        Vec3::new(0.1, arm, -0.06),
        0.028,
        0.016,
    );
    b.beam(
        Mat::Iron,
        Vec3::new(-0.6, 0.86, -0.3),
        Vec3::new(-0.2, arm - 0.02, -0.165),
        0.018,
        0.012,
    );
    let hang = Vec3::new(0.04, arm, -0.08);
    for i in 0..5 {
        b.add(
            Mat::Iron,
            &torus(0.02, 0.0055, 8),
            hang - Vec3::Y * (0.028 + 0.031 * i as f32),
            Quat::from_rotation_y(FRAC_PI_2 * (i % 2) as f32) * Quat::from_rotation_x(FRAC_PI_2),
        );
    }
    let pot = hang - Vec3::Y * 0.5;
    b.tinted(Vec3::splat(0.7));
    b.add(
        Mat::Iron,
        &lathe(
            &[
                [0.0, 0.0],
                [0.09, 0.008],
                [0.155, 0.05],
                [0.18, 0.11],
                [0.172, 0.17],
                [0.15, 0.2],
                [0.172, 0.225],
                [0.163, 0.225],
                [0.14, 0.2],
                [0.158, 0.16],
            ],
            20,
        ),
        pot,
        Quat::IDENTITY,
    );
    b.tinted(Vec3::new(1.9, 1.2, 0.5));
    b.add(
        Mat::Liquor,
        &cylinder(0.157, 0.157, 0.004, 18),
        pot + Vec3::Y * 0.165,
        Quat::IDENTITY,
    );
    b.plain();
    let mut last = pot + Vec3::new(-0.165, 0.2, 0.0);
    for i in 1..=8 {
        let a = PI - PI * i as f32 / 8.0;
        let next = pot + Vec3::new(a.cos() * 0.165, 0.2 + a.sin() * 0.17, 0.0);
        b.rod(Mat::Iron, last, next, 0.006, 6);
        last = next;
    }
}

// --------------------------------------------------------------------- the trades' benches

/// A joiner's bench: a thick beech top with a tool tray, a leg vise, a shelf of offcuts, and
/// the job on it: a board half planed with its shavings, a plane, a mallet, chisels, a saw.
pub fn workbench(_p: &KitPiece, b: &mut Builder) {
    let (w, top) = (2.0, 0.9);
    // Two thick planks in front, the tray behind.
    for (z, d) in [(0.255f32, 0.27f32), (0.0, 0.24)] {
        grain(b, 0.95, 1.2);
        b.bevel(
            Mat::Planks,
            Vec3::new(w, 0.1, d - 0.004),
            Vec3::new(0.0, top - 0.05, z),
            Quat::IDENTITY,
        );
    }
    grain(b, 0.75, 0.95);
    b.cube(
        Mat::Planks,
        Vec3::new(w, 0.025, 0.27),
        Vec3::new(0.0, top - 0.088, -0.255),
    );
    grain(b, 0.85, 1.0);
    b.bevel(
        Mat::Planks,
        Vec3::new(w, 0.12, 0.028),
        Vec3::new(0.0, top - 0.048, -0.386),
        Quat::IDENTITY,
    );
    for x in [-0.82f32, 0.82] {
        for z in [-0.3f32, 0.3] {
            grain(b, 0.8, 1.0);
            b.bevel(
                Mat::Planks,
                Vec3::new(0.1, 0.8, 0.1),
                Vec3::new(x, 0.4, z),
                Quat::IDENTITY,
            );
        }
        grain(b, 0.8, 1.0);
        b.bevel(
            Mat::Planks,
            Vec3::new(0.06, 0.1, 0.56),
            Vec3::new(x, 0.18, 0.0),
            Quat::IDENTITY,
        );
        grain(b, 0.8, 1.0);
        b.bevel(
            Mat::Planks,
            Vec3::new(0.06, 0.1, 0.56),
            Vec3::new(x, 0.74, 0.0),
            Quat::IDENTITY,
        );
    }
    for z in [-0.2f32, 0.0, 0.2] {
        grain(b, 0.7, 0.95);
        b.bevel(
            Mat::Planks,
            Vec3::new(1.72, 0.025, 0.19),
            Vec3::new(0.0, 0.245, z),
            Quat::IDENTITY,
        );
    }
    // The leg vise: a chop, its wooden screw and the bar through it.
    grain(b, 1.0, 1.2);
    b.bevel(
        Mat::Planks,
        Vec3::new(0.13, 0.78, 0.05),
        Vec3::new(-0.82, 0.49, 0.44),
        Quat::IDENTITY,
    );
    grain(b, 1.1, 1.3);
    let screw = lathe(
        &[
            [0.0, 0.0],
            [0.028, 0.0],
            [0.028, 0.06],
            [0.045, 0.07],
            [0.045, 0.15],
            [0.032, 0.165],
            [0.0, 0.167],
        ],
        14,
    );
    b.add(
        Mat::Planks,
        &screw,
        Vec3::new(-0.82, 0.66, 0.455),
        Quat::from_rotation_x(FRAC_PI_2),
    );
    b.rod(
        Mat::Beam,
        Vec3::new(-0.93, 0.5, 0.57),
        Vec3::new(-0.71, 0.82, 0.57),
        0.012,
        8,
    );
    // The job: a pale board, its shavings curled on it and round about.
    b.tinted(Vec3::new(1.45, 1.3, 1.1));
    b.at(Vec3::new(0.0, top, 0.2), Quat::from_rotation_y(0.03), |b| {
        b.bevel(
            Mat::Planks,
            Vec3::new(1.1, 0.03, 0.16),
            Vec3::new(-0.05, 0.015, 0.0),
            Quat::IDENTITY,
        );
    });
    plane(b, Vec3::new(0.16, top + 0.03, 0.2), 0.06);
    for i in 0..15 {
        let floor = i >= 9;
        let at = if floor {
            Vec3::new(b.rng.s() * 0.8, 0.0, 0.3 + b.rng.f() * 0.4)
        } else {
            Vec3::new(0.35 + b.rng.s() * 0.35, top, 0.2 + b.rng.s() * 0.17)
        };
        shaving(b, at);
    }
    // A mallet, a saw in the tray, chisels in a rack on the back board.
    b.at(
        Vec3::new(0.72, top, 0.02),
        Quat::from_rotation_y(0.7),
        |b| {
            grain(b, 1.1, 1.4);
            b.soft(
                Mat::Beam,
                Vec3::new(0.09, 0.11, 0.16),
                0.012,
                Vec3::Y * 0.055,
                Quat::IDENTITY,
            );
            grain(b, 0.9, 1.1);
            b.rod(
                Mat::Planks,
                Vec3::new(0.04, 0.055, 0.0),
                Vec3::new(0.3, 0.02, 0.0),
                0.014,
                8,
            );
        },
    );
    saw(b, Vec3::new(-0.45, top - 0.062, -0.25));
    grain(b, 0.8, 1.0);
    b.bevel(
        Mat::Planks,
        Vec3::new(0.52, 0.03, 0.05),
        Vec3::new(0.55, top + 0.07, -0.4),
        Quat::IDENTITY,
    );
    for i in 0..6 {
        let x = 0.35 + 0.08 * i as f32;
        let at = Vec3::new(x, top + 0.07, -0.4);
        let wide = 0.008 + 0.004 * (i % 4) as f32;
        b.plain();
        b.cube(
            Mat::Lead,
            Vec3::new(wide, 0.13, 0.004),
            at - Vec3::Y * 0.065,
        );
        grain(b, 0.9, 1.4);
        b.add(
            Mat::Planks,
            &lathe(
                &[
                    [0.0, 0.0],
                    [0.009, 0.0],
                    [0.014, 0.04],
                    [0.013, 0.09],
                    [0.016, 0.105],
                    [0.012, 0.115],
                    [0.0, 0.117],
                ],
                10,
            ),
            at + Vec3::Y * 0.015,
            Quat::from_rotation_z(b.rng.s() * 0.05),
        );
    }
    // Offcuts and a paint pot on the shelf.
    for i in 0..7 {
        grain(b, 0.8, 1.4);
        let len = b.rng.range(0.4, 0.95);
        b.cube_r(
            Mat::Planks,
            Vec3::new(len, 0.03, 0.1),
            Vec3::new(
                -0.25 + b.rng.s() * 0.18,
                0.275 + 0.031 * (i / 3) as f32,
                -0.16 + 0.14 * (i % 3) as f32,
            ),
            Quat::from_rotation_y(b.rng.s() * 0.08),
        );
    }
    pail(b, Vec3::new(0.58, 0.257, 0.02), 0.11, 0.2, Mat::Planks, 0.8);
    b.plain();
}

/// A wooden plane at `at`, its toe toward -x.
fn plane(b: &mut Builder, at: Vec3, turn: f32) {
    b.at(at, Quat::from_rotation_y(turn), |b| {
        grain(b, 1.2, 1.5);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.27, 0.065, 0.065),
            Vec3::Y * 0.0325,
            Quat::IDENTITY,
        );
        grain(b, 0.9, 1.1);
        b.bevel(
            Mat::Planks,
            Vec3::new(0.018, 0.09, 0.03),
            Vec3::new(0.085, 0.1, 0.0),
            Quat::from_rotation_z(-0.35),
        );
        b.soft(
            Mat::Planks,
            Vec3::new(0.03, 0.05, 0.03),
            0.012,
            Vec3::new(-0.09, 0.085, 0.0),
            Quat::IDENTITY,
        );
        b.plain();
        b.cube_r(
            Mat::Lead,
            Vec3::new(0.005, 0.11, 0.042),
            Vec3::new(0.02, 0.085, 0.0),
            Quat::from_rotation_z(-0.7),
        );
        grain(b, 0.9, 1.1);
        b.cube_r(
            Mat::Planks,
            Vec3::new(0.014, 0.09, 0.04),
            Vec3::new(0.0, 0.075, 0.0),
            Quat::from_rotation_z(-0.6),
        );
    });
    b.plain();
}

/// A curl of planed wood lying at `at`.
fn shaving(b: &mut Builder, at: Vec3) {
    let (r, turns, wide) = (
        b.rng.range(0.01, 0.02),
        b.rng.range(1.0, 2.1),
        b.rng.range(0.02, 0.035),
    );
    let spiral = move |u: f32, v: f32| {
        let a = turns * TAU * u;
        let out = r * (0.55 + 0.45 * u);
        Vec3::new(
            a.cos() * out,
            r + a.sin() * out,
            (v - 0.5) * wide + 0.02 * u,
        )
    };
    let t = b.rng.range(2.2, 2.8);
    b.tinted(Vec3::new(t, t * 0.9, t * 0.85));
    let turn = b.rng.range(0.0, TAU);
    // (Few enough in a mesh of their own that they are never thinned out at a distance.)
    b.add(
        Mat::Bamboo,
        &cloth(8, 1, &spiral, &|_, _| Vec3::ONE),
        at,
        Quat::from_rotation_y(turn),
    );
    b.plain();
}

/// A hand saw lying flat at `at`, its handle at +x.
fn saw(b: &mut Builder, at: Vec3) {
    b.at(at, Quat::from_rotation_y(0.12), |b| {
        b.tinted(Vec3::splat(2.2));
        b.prism(
            Mat::Lead,
            &[
                Vec2::new(-0.3, -0.02),
                Vec2::new(0.24, -0.055),
                Vec2::new(0.24, 0.05),
                Vec2::new(-0.3, 0.02),
            ],
            0.003,
            Vec3::Y * 0.008,
            Quat::from_rotation_x(-FRAC_PI_2),
        );
        grain(b, 0.7, 0.9);
        for (a, c) in [
            (Vec3::new(0.23, 0.01, -0.05), Vec3::new(0.34, 0.01, -0.06)),
            (Vec3::new(0.335, 0.01, -0.065), Vec3::new(0.35, 0.01, 0.05)),
            (Vec3::new(0.23, 0.01, 0.045), Vec3::new(0.355, 0.01, 0.045)),
        ] {
            b.beam(Mat::Planks, a, c, 0.02, 0.026);
        }
    });
    b.plain();
}

/// A smith's anvil spiked to an elm stump with a hammer on its face, tongs over the stump's
/// band, a slack tub of black water and scale on the floor round it.
pub fn anvil(_p: &KitPiece, b: &mut Builder) {
    // The stump: bark, a sawn top with its rings, an iron band.
    b.tinted(Vec3::splat(0.9));
    b.add(
        Mat::Bark,
        &lathe(
            &[
                [0.0, 0.0],
                [0.36, 0.0],
                [0.335, 0.06],
                [0.31, 0.2],
                [0.305, 0.44],
                [0.3, 0.505],
                [0.285, 0.52],
            ],
            18,
        ),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    for (i, r) in [0.288f32, 0.24, 0.19, 0.14, 0.09, 0.045].iter().enumerate() {
        let t = if i % 2 == 0 { 0.8 } else { 1.02 };
        b.tinted(Vec3::new(t, t * 0.94, t * 0.86));
        b.add(
            Mat::Planks,
            &cylinder(*r, *r, 0.006, 18),
            Vec3::Y * (0.519 + 0.0015 * i as f32),
            Quat::IDENTITY,
        );
    }
    b.plain();
    b.add(
        Mat::Iron,
        &lathe(
            &[[0.308, 0.38], [0.32, 0.382], [0.32, 0.428], [0.304, 0.43]],
            18,
        ),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    // The anvil: feet, waist, body, table and horn. Struck steel on top, scale below.
    let y = 0.526;
    let slab = |b: &mut Builder, lo: [f32; 2], hi: [f32; 2], y0: f32, y1: f32| {
        // A frustum from half sizes `lo` at y0 to `hi` at y1.
        let faces = [
            [(-1.0, -1.0), (-1.0, 1.0)],
            [(-1.0, 1.0), (1.0, 1.0)],
            [(1.0, 1.0), (1.0, -1.0)],
            [(1.0, -1.0), (-1.0, -1.0)],
        ];
        let mut mesh = Mesh::default();
        let mut quad = |c: [Vec3; 4]| {
            let n = (c[1] - c[0]).cross(c[3] - c[0]).normalize_or(Vec3::Y);
            let base = mesh.vertices.len() as u32;
            for p in c {
                mesh.vertices.push(Vertex::new(p, n, Vec2::new(p.x, p.z)));
            }
            mesh.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        };
        let at = |(x, z): (f32, f32), h: [f32; 2], y: f32| Vec3::new(x * h[0], y, z * h[1]);
        for [p, q] in faces {
            quad([at(p, lo, y0), at(q, lo, y0), at(q, hi, y1), at(p, hi, y1)]);
        }
        quad([
            at((-1.0, 1.0), hi, y1),
            at((1.0, 1.0), hi, y1),
            at((1.0, -1.0), hi, y1),
            at((-1.0, -1.0), hi, y1),
        ]);
        b.add(Mat::Iron, &mesh, Vec3::ZERO, Quat::IDENTITY);
    };
    b.tinted(Vec3::splat(0.85));
    slab(b, [0.2, 0.13], [0.185, 0.115], y, y + 0.05);
    slab(b, [0.185, 0.115], [0.1, 0.062], y + 0.05, y + 0.12);
    slab(b, [0.1, 0.062], [0.1, 0.06], y + 0.12, y + 0.17);
    slab(b, [0.1, 0.06], [0.2, 0.075], y + 0.17, y + 0.235);
    b.at(Vec3::X * 0.04, Quat::IDENTITY, |b| {
        b.bevel(
            Mat::Iron,
            Vec3::new(0.46, 0.085, 0.15),
            Vec3::Y * (y + 0.275),
            Quat::IDENTITY,
        );
        // The face, bright from the hammer, and the hardy hole at its heel.
        b.tinted(Vec3::splat(2.6));
        b.cube(
            Mat::Lead,
            Vec3::new(0.42, 0.004, 0.135),
            Vec3::new(0.012, y + 0.3185, 0.0),
        );
        b.tinted(Vec3::splat(0.05));
        b.cube(
            Mat::Lead,
            Vec3::new(0.026, 0.0045, 0.026),
            Vec3::new(0.18, y + 0.319, 0.02),
        );
    });
    b.tinted(Vec3::splat(1.0));
    b.at(
        Vec3::new(-0.18, y + 0.272, 0.0),
        Quat::from_rotation_z(FRAC_PI_2),
        |b| {
            let horn = lathe(
                &[
                    [0.056, 0.0],
                    [0.053, 0.08],
                    [0.042, 0.16],
                    [0.026, 0.225],
                    [0.01, 0.262],
                    [0.0, 0.268],
                ],
                14,
            );
            b.add(Mat::Iron, &horn, Vec3::ZERO, Quat::from_rotation_z(-0.07));
        },
    );
    // Dogs that hold it down.
    for (x, z) in [
        (-0.17f32, 0.13f32),
        (0.17, 0.13),
        (-0.17, -0.13),
        (0.17, -0.13),
    ] {
        b.beam(
            Mat::Iron,
            Vec3::new(x, y + 0.055, z * 0.9),
            Vec3::new(x * 1.12, y - 0.004, z * 1.3),
            0.02,
            0.01,
        );
    }
    let hammer = |b: &mut Builder| {
        grain(b, 0.9, 1.1);
        b.rod(
            Mat::Planks,
            Vec3::new(-0.02, 0.03, 0.0),
            Vec3::new(0.32, 0.022, 0.0),
            0.013,
            8,
        );
        b.tinted(Vec3::splat(1.3));
        b.bevel(
            Mat::Iron,
            Vec3::new(0.05, 0.05, 0.12),
            Vec3::Y * 0.028,
            Quat::IDENTITY,
        );
    };
    b.at(
        Vec3::new(0.0, y + 0.32, 0.01),
        Quat::from_rotation_y(-0.5),
        hammer,
    );
    // Tongs hung over the band.
    for s in [-1.0f32, 1.0] {
        let hip = Vec3::new(0.05 * s, 0.44, 0.35);
        b.plain();
        b.rod(
            Mat::Iron,
            Vec3::new(0.0, 0.52, 0.336),
            hip - Vec3::Y * 0.3,
            0.0075,
            6,
        );
        b.rod(
            Mat::Iron,
            Vec3::new(0.0, 0.52, 0.336),
            Vec3::new(0.028 * s, 0.57, 0.33),
            0.0075,
            6,
        );
    }
    // The slack tub.
    let tub = Vec3::new(0.75, 0.0, 0.2);
    pail(b, tub, 0.28, 0.5, Mat::Boards, 0.8);
    b.add(
        Mat::DarkWater,
        &cylinder(0.255, 0.255, 0.006, 18),
        tub + Vec3::Y * 0.43,
        Quat::IDENTITY,
    );
    // Scale and cinders.
    for _ in 0..26 {
        let (a, r) = (b.rng.range(0.0, TAU), b.rng.range(0.38, 0.85));
        let s = b.rng.range(0.008, 0.028);
        let t = b.rng.range(0.4, 1.2);
        b.tinted(Vec3::splat(t));
        b.cube_r(
            Mat::Iron,
            Vec3::new(s, 0.004, s * 0.7),
            Vec3::new(a.cos() * r, 0.004, a.sin() * r),
            Quat::from_rotation_y(a * 5.0),
        );
    }
    b.plain();
}

// ---------------------------------------------------------------------------- the counter

/// A bar counter: a panelled front between posts, a thick waxed top, a foot rail, and on it
/// mugs, a small cask on its cradle with a tap, a jug, a bowl of nuts and a candle.
pub fn counter(p: &KitPiece, b: &mut Builder) {
    let w = p.size().x.max(1.2) * 1.2;
    let (d, top) = (0.55, 1.04);
    b.solid(
        Mat::Boards,
        Vec3::new(w, top, d + 0.06),
        Vec3::Y * (top * 0.5),
        Quat::IDENTITY,
    );
    let front = d * 0.5;
    b.tinted(Vec3::splat(0.6));
    b.cube(
        Mat::Boards,
        Vec3::new(w - 0.05, top - 0.12, d - 0.08),
        Vec3::new(0.0, 0.5, -0.01),
    );
    let n = (w / 0.6).round().max(2.0) as usize;
    let bay = w / n as f32;
    for i in 0..=n {
        grain(b, 1.1, 1.35);
        let x = -w * 0.5 + bay * i as f32;
        let x = x.clamp(-w * 0.5 + 0.045, w * 0.5 - 0.045);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.09, 0.96, 0.06),
            Vec3::new(x, 0.49, front - 0.02),
            Quat::IDENTITY,
        );
        // Under the overhang: a bracket on every post.
        b.prism(
            Mat::Beam,
            &[
                Vec2::new(0.0, 0.0),
                Vec2::new(0.09, 0.11),
                Vec2::new(0.09, 0.15),
                Vec2::new(0.0, 0.15),
            ],
            0.05,
            Vec3::new(x, top - 0.205, front + 0.008),
            Quat::from_rotation_y(-FRAC_PI_2),
        );
    }
    for (y, h) in [(0.075f32, 0.13f32), (0.91, 0.1)] {
        grain(b, 1.1, 1.3);
        b.bevel(
            Mat::Beam,
            Vec3::new(w, h, 0.05),
            Vec3::new(0.0, y, front - 0.02),
            Quat::IDENTITY,
        );
    }
    for i in 0..n {
        let x = -w * 0.5 + bay * (i as f32 + 0.5);
        let (pw, ph) = (bay - 0.12, 0.68);
        grain(b, 0.8, 1.05);
        b.cube(
            Mat::Planks,
            Vec3::new(pw, ph, 0.012),
            Vec3::new(x, 0.5, front - 0.035),
        );
        grain(b, 0.85, 1.05);
        b.bevel(
            Mat::Planks,
            Vec3::new(pw - 0.12, ph - 0.14, 0.022),
            Vec3::new(x, 0.5, front - 0.028),
            Quat::IDENTITY,
        );
    }
    // Its ends, boarded.
    for x in [-1.0f32, 1.0] {
        grain(b, 0.9, 1.1);
        b.cube(
            Mat::Boards,
            Vec3::new(0.02, 0.95, d - 0.05),
            Vec3::new(x * (w * 0.5 - 0.01), 0.49, -0.02),
        );
    }
    // The top: two planks with a rounded nose, dark with wax and ale.
    for (z, deep) in [(0.115f32, 0.46f32), (-0.24, 0.25)] {
        grain(b, 0.55, 0.7);
        b.soft(
            Mat::Planks,
            Vec3::new(w + 0.12, 0.065, deep - 0.004),
            0.02,
            Vec3::new(0.0, top - 0.032, z),
            Quat::IDENTITY,
        );
    }
    // The foot rail on brass brackets.
    b.plain();
    b.rod(
        Mat::Brass,
        Vec3::new(-w * 0.5 + 0.05, 0.17, front + 0.13),
        Vec3::new(w * 0.5 - 0.05, 0.17, front + 0.13),
        0.018,
        10,
    );
    for x in [-w * 0.38, 0.0, w * 0.38] {
        b.rod(
            Mat::Brass,
            Vec3::new(x, 0.12, front),
            Vec3::new(x, 0.17, front + 0.13),
            0.012,
            8,
        );
    }
    // The cask, lying on its cradle.
    let cask = Vec3::new(w * 0.5 - 0.34, top, -0.1);
    for z in [-0.13f32, 0.13] {
        grain(b, 1.0, 1.3);
        for s in [-1.0f32, 1.0] {
            b.bevel(
                Mat::Beam,
                Vec3::new(0.12, 0.06, 0.04),
                cask + Vec3::new(s * 0.1, 0.03, z),
                Quat::from_rotation_z(s * 0.35),
            );
        }
    }
    b.at(
        cask + Vec3::new(0.0, 0.2, -0.2),
        Quat::from_rotation_x(FRAC_PI_2),
        |b| cask_body(b, 0.165, 0.4, 14),
    );
    b.plain();
    b.rod(
        Mat::Brass,
        cask + Vec3::new(0.0, 0.1, 0.19),
        cask + Vec3::new(0.0, 0.1, 0.27),
        0.011,
        8,
    );
    b.rod(
        Mat::Brass,
        cask + Vec3::new(0.0, 0.1, 0.26),
        cask + Vec3::new(0.0, 0.06, 0.27),
        0.009,
        8,
    );
    b.rod(
        Mat::Brass,
        cask + Vec3::new(0.0, 0.1, 0.24),
        cask + Vec3::new(0.0, 0.15, 0.24),
        0.007,
        6,
    );
    // Mugs, some drained and pushed together, a jug, a bowl of nuts, a candle.
    let count = 3 + b.rng.pick(4);
    for i in 0..count {
        let at = Vec3::new(
            -w * 0.5 + 0.2 + 0.125 * i as f32 + b.rng.s() * 0.02,
            top,
            0.05 + b.rng.s() * 0.12,
        );
        let turn = b.rng.range(0.0, TAU);
        mug(b, at, turn);
    }
    jug(
        b,
        Vec3::new(w * 0.02, top, -0.18),
        0.3,
        0.4,
        Vec3::new(0.5, 0.26, 0.11),
    );
    let dish = Vec3::new(w * 0.13, top, 0.12);
    bowl(b, dish, 0.09, Mat::Planks, Vec3::splat(0.6));
    for _ in 0..14 {
        let (a, r) = (b.rng.range(0.0, TAU), b.rng.f() * 0.055);
        let t = b.rng.range(0.7, 1.1);
        b.tinted(Vec3::new(0.32, 0.18, 0.08) * t);
        b.ball(
            Mat::Linen,
            0.012,
            dish + Vec3::new(a.cos() * r, 0.04 + b.rng.f() * 0.014, a.sin() * r),
            5,
        );
    }
    candle(b, Vec3::new(-w * 0.06, top, 0.16), 0.1);
}

/// A cask standing on the current frame's origin: staves bellied in the middle, each its own
/// shade, iron hoops and a sunk head at each end.
/// (One of a dozen staves or less is for a place nobody gets close to: its curve is made of
/// fewer steps, and its hoops have no rivets.)
pub(super) fn cask_body(b: &mut Builder, r: f32, h: f32, staves: usize) {
    cask_of(b, HANDLED, r, h, staves);
}

/// The same with the colour of its wood, as a tint of [`Mat::Planks`].
pub(super) fn cask_of(b: &mut Builder, wood: Vec3, r: f32, h: f32, staves: usize) {
    let near = staves > 12;
    let steps = if near { 8 } else { 4 };
    let belly = |t: f32| r * (0.84 + 0.16 * (1.0 - (2.0 * t - 1.0).powi(2)));
    for i in 0..staves {
        let (a0, a1) = (
            TAU * i as f32 / staves as f32,
            TAU * (i + 1) as f32 / staves as f32,
        );
        let gap = 0.006 / r.max(0.05) * 0.5;
        let (a0, a1) = (a0 + gap, a1 - gap);
        let mut mesh = Mesh::default();
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let rr = belly(t);
            let slope = 0.16 * r * 4.0 * (2.0 * t - 1.0) / h;
            for a in [a0, a1] {
                let out = Vec3::new(a.cos(), 0.0, a.sin());
                let mid = (a0 + a1) * 0.5 + (a - (a0 + a1) * 0.5) * 0.8;
                let n = Vec3::new(mid.cos(), slope, mid.sin()).normalize();
                mesh.vertices.push(Vertex::new(
                    out * rr + Vec3::Y * (t * h),
                    n,
                    Vec2::new(a * r, t * h),
                ));
            }
        }
        for k in 0..steps as u32 {
            let q = k * 2;
            mesh.indices
                .extend_from_slice(&[q, q + 2, q + 1, q + 1, q + 2, q + 3]);
        }
        grain_of(b, wood, 0.72, 1.08);
        b.add(Mat::Planks, &mesh, Vec3::ZERO, Quat::IDENTITY);
    }
    // Dark seams show between the staves; the chime stands proud of the heads. (Of the same
    // wood: from afar, where the mesh is made simpler, it is what is left of the barrel.)
    b.tinted(wood * 0.5);
    let core: Vec<_> = (0..=steps)
        .map(|k| {
            let t = k as f32 / steps as f32;
            [belly(t) - 0.012, t * h]
        })
        .collect();
    b.add(
        Mat::Planks,
        &lathe(&core, staves as u32),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    for (y, up) in [(0.03 * h, false), (0.97 * h, true)] {
        // The head's boards, cut round.
        let rr = belly(0.0) - 0.008;
        let n = 4;
        for i in 0..n {
            let (x0, x1) = (
                -rr + 2.0 * rr * i as f32 / n as f32 + 0.0015,
                -rr + 2.0 * rr * (i + 1) as f32 / n as f32 - 0.0015,
            );
            let arc = |x: f32| (rr * rr - x * x).max(0.0).sqrt();
            let mut poly = Vec::new();
            let cuts = if near { 5 } else { 2 };
            for k in 0..=cuts {
                let x = x0 + (x1 - x0) * k as f32 / cuts as f32;
                poly.push(Vec2::new(x, -arc(x)));
            }
            for k in (0..=cuts).rev() {
                let x = x0 + (x1 - x0) * k as f32 / cuts as f32;
                poly.push(Vec2::new(x, arc(x)));
            }
            grain_of(b, wood, 0.75, 1.05);
            let face = if up { -FRAC_PI_2 } else { FRAC_PI_2 };
            b.prism(
                Mat::Planks,
                &poly,
                0.012,
                Vec3::Y * y,
                Quat::from_rotation_x(face),
            );
        }
        // The chime's inside.
        let (lo, hi) = if up { (y, h) } else { (0.0, y) };
        b.tinted(wood / HANDLED * 0.75);
        let rim = [[rr - 0.004, hi], [rr - 0.004, lo]];
        b.add(
            Mat::Planks,
            &lathe(&rim, staves as u32),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
        b.add(
            Mat::Planks,
            &lathe(
                &if up {
                    [[belly(1.0) - 0.0005, h + 0.0015], [rr - 0.004, h + 0.0015]]
                } else {
                    [[rr - 0.004, -0.0015], [belly(0.0) - 0.0005, -0.0015]]
                },
                staves as u32,
            ),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
    }
    b.plain();
    for t in [0.05f32, 0.24, 0.76, 0.95] {
        let wide = 0.045 * (h / 0.9).max(0.55);
        let (t0, t1) = (t - wide * 0.5 / h, t + wide * 0.5 / h);
        let e = 0.004;
        b.vary(0.15);
        let hoop = [
            [belly(t0), t0 * h],
            [belly(t0) + e, t0 * h],
            [belly(t1) + e, t1 * h],
            [belly(t1), t1 * h],
        ];
        let hoop = if near {
            lathe(&hoop, (staves as u32 * 2).max(20))
        } else {
            lathe(&hoop[1..3], 14)
        };
        b.add(Mat::Iron, &hoop, Vec3::ZERO, Quat::IDENTITY);
        if near {
            b.ball(Mat::Iron, 0.008, Vec3::new(belly(t) + e, t * h, 0.0), 6);
        }
    }
    b.plain();
}

// -------------------------------------------------------------------------------- stairs

/// A flight of twelve steps up one storey along +x against the wall behind it: worn treads
/// with a nosing, boards under them, a string on each side, turned balusters and a handrail
/// from newel to newel.
pub fn stairs(_p: &KitPiece, b: &mut Builder) {
    const STEPS: usize = 12;
    let (rise, run, wide, z) = (LEVEL / STEPS as f32, 0.3f32, 1.0f32, -1.4f32);
    let (x0, slope) = (-1.8f32, (LEVEL / 3.6).atan());
    for i in 0..STEPS {
        let (x, y) = (x0 + run * i as f32, rise * (i + 1) as f32);
        grain(b, 0.85, 1.1);
        b.bevel(
            Mat::Planks,
            Vec3::new(run + 0.035, 0.036, wide),
            Vec3::new(x + run * 0.5 - 0.0175, y - 0.018, z),
            Quat::IDENTITY,
        );
        grain(b, 0.62, 0.78);
        b.cube(
            Mat::Planks,
            Vec3::new(0.018, rise - 0.036, wide - 0.04),
            Vec3::new(x + 0.012, y - 0.036 - (rise - 0.036) * 0.5, z),
        );
        // (Solid down to the floor, as a cupboard under the stairs is.)
        b.solid(
            Mat::Planks,
            Vec3::new(run, y, wide),
            Vec3::new(x + run * 0.5, y * 0.5, z),
            Quat::IDENTITY,
        );
    }
    let along = Quat::from_rotation_z(slope);
    let mid = Vec3::new(0.0, LEVEL * 0.5 + 0.02, 0.0);
    let long = 3.6f32.hypot(LEVEL);
    for s in [-1.0f32, 1.0] {
        grain(b, 0.75, 0.9);
        b.bevel(
            Mat::Beam,
            Vec3::new(long - 0.2, 0.3, 0.045),
            // (It ends on the floor, not in it.)
            mid + along * Vec3::X * 0.13 + Vec3::Z * (z + s * (wide * 0.5 + 0.018)),
            along,
        );
    }
    // The cupboard under it: upright boards down to the floor, and its door.
    let face = z + wide * 0.5 - 0.02;
    for i in 0..18 {
        let x = x0 + 0.1 + 0.2 * i as f32;
        let top = (x - x0) / 3.6 * LEVEL - 0.1;
        if top > 0.12 {
            grain(b, 0.68, 0.92);
            b.cube(
                Mat::Planks,
                Vec3::new(0.194, top, 0.02),
                Vec3::new(x, top * 0.5, face),
            );
        }
    }
    for y in [0.3f32, 1.35] {
        b.plain();
        b.cube(
            Mat::Iron,
            Vec3::new(0.42, 0.035, 0.008),
            Vec3::new(1.2, y, face + 0.014),
        );
    }
    b.add(
        Mat::Iron,
        &torus(0.035, 0.006, 12),
        Vec3::new(0.87, 0.85, face + 0.018),
        Quat::from_rotation_x(FRAC_PI_2),
    );
    // Newels with a ball, and the rail between them.
    let rail = z + wide * 0.5 + 0.018;
    let turned = |b: &mut Builder, at: Vec3, h: f32, r: f32| {
        b.add(
            Mat::Planks,
            &lathe(
                &[
                    [r * 0.8, 0.0],
                    [r, 0.06 * h],
                    [r * 0.6, 0.14 * h],
                    [r * 1.05, 0.34 * h],
                    [r * 0.62, 0.62 * h],
                    [r * 0.9, 0.9 * h],
                    [r * 0.7, h],
                ],
                8,
            ),
            at,
            Quat::IDENTITY,
        )
    };
    for (x, y) in [(x0 - 0.02, 0.0f32), (1.8 - 0.05, LEVEL - 0.3)] {
        grain(b, 0.8, 0.95);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.1, 1.2, 0.1),
            Vec3::new(x, y + 0.6, rail),
            Quat::IDENTITY,
        );
        grain(b, 0.95, 1.05);
        b.ball(Mat::Planks, 0.06, Vec3::new(x, y + 1.25, rail), 12);
    }
    grain(b, 0.85, 1.0);
    b.add(
        Mat::Planks,
        &cylinder(0.03, 0.03, long, 10),
        Vec3::new(-0.02, LEVEL * 0.5 + 0.97, rail),
        along * Quat::from_rotation_z(-FRAC_PI_2),
    );
    for i in 0..STEPS {
        let x = x0 + run * (i as f32 + 0.5);
        let y = rise * (i as f32 + 0.5) + 0.14;
        grain(b, 0.85, 1.05);
        turned(b, Vec3::new(x, y, rail), 0.84, 0.021);
    }
    b.plain();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{KitPiece, Style};

    /// A lathe's faces look outward: up the outside of a cylinder, over its top.
    #[test]
    fn what_is_turned_faces_outward() {
        let m = lathe(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], 12);
        for t in m.indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.vertices[i as usize].position));
            let n = (b - a).cross(c - a);
            if n.length() < 1e-6 {
                continue;
            }
            let mid = (a + b + c) / 3.0 - Vec3::Y * 0.5;
            assert!(n.dot(mid) > 0.0, "{a} {b} {c}");
        }
    }

    /// Everything in a house stands on its floor, keeps to its place and stays cheap enough
    /// for a town of houses.
    #[test]
    fn furniture_stands_on_the_floor_in_its_place() {
        for (key, room) in [
            ("bed", [0.62, 1.2, 1.05]),
            ("chair", [0.3, 1.05, 0.36]),
            ("bench", [0.85, 0.52, 0.25]),
            ("table", [0.85, 1.15, 0.5]),
            ("hearth", [1.45, 3.0, 0.62]),
            ("workbench", [1.05, 1.2, 0.8]),
            ("anvil", [1.1, 1.0, 0.9]),
            ("counter", [1.35, 1.5, 0.5]),
            ("stairs", [2.1, 4.3, 2.0]),
        ] {
            for seed in [0, 7, 26, 51, 77] {
                let built = KitPiece::new(key, Style::Timber).seed(seed).build();
                let n = built.triangles();
                println!("{key} {seed}: {n} triangles");
                assert!((300..16_000).contains(&n), "{key}: {n} triangles");
                let mut low = f32::MAX;
                for (mat, _, mesh) in &built.meshes {
                    for v in &mesh.vertices {
                        let [x, y, z] = v.position;
                        low = low.min(y);
                        assert!(
                            x.abs() <= room[0] && y <= room[1] && z.abs() <= room[2],
                            "{key} {seed}: {mat:?} at {x} {y} {z}"
                        );
                    }
                }
                assert!(low.abs() < 0.03, "{key} {seed} stands at {low}");
            }
        }
    }
}
