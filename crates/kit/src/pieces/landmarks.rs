//! What a city is known by from far off: the peaked tents of its market, the great hides on
//! their frames over the tanners' yards, the slipways of its boat yards, and the gilded names
//! on its halls.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::{cylinder, torus};
use engine_render::{Mesh, Vertex};

use super::home::grain;
use super::props::sack;
use super::water::lantern_body;
use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;
use crate::pattern::Art;

/// A crate of slats, `size` over all, with a gap between them; `shut` has its lid on.
fn slats(b: &mut Builder, size: Vec3, shut: bool) {
    let (half, t) = (size * 0.5, 0.018);
    let step = size.y / 3.0;
    for side in [-1.0f32, 1.0] {
        for i in 0..3 {
            let y = step * (i as f32 + 0.5);
            b.vary(0.2);
            b.cube(
                Mat::Planks,
                Vec3::new(size.x, step - 0.016, t),
                Vec3::new(0.0, y, side * (half.z - t * 0.5)),
            );
            b.cube(
                Mat::Planks,
                Vec3::new(t, step - 0.016, size.z - t * 2.0),
                Vec3::new(side * (half.x - t * 0.5), y, 0.0),
            );
        }
        for x in [-1.0f32, 1.0] {
            let at = Vec3::new(x * (half.x - 0.035), half.y, side * (half.z + 0.006));
            b.cube(Mat::Planks, Vec3::new(0.05, size.y, 0.014), at);
        }
    }
    let y = if shut { size.y } else { size.y * 0.62 };
    let wide = Vec3::new(size.x - t * 2.0, 0.02, size.z - t * 2.0);
    b.vary(0.2);
    b.cube(Mat::Planks, wide, Vec3::Y * (y - 0.012));
    if !shut {
        // Fruit, in one heap.
        for _ in 0..6 {
            let at = Vec3::new(b.rng.s() * half.x * 0.7, y + 0.03, b.rng.s() * half.z * 0.7);
            b.vary(0.2);
            b.ball(Mat::Apple, b.rng.range(0.045, 0.06), at, 6);
        }
    }
    b.plain();
}

/// Market tent flag: bare, with nothing under it (without it: a trestle of goods and a
/// paper lantern).
pub const TENT_BARE: u32 = 1;
/// Hide frame flag: the beast of the yard is painted on its middle hide.
pub const HIDE_BEAST: u32 = 1;
/// Slipway flag: a hull stands on it, half planked.
pub const SLIP_HULL: u32 = 1;

/// The names a hall can carry (`seed % 25` picks one).
pub const NAMES: [&str; 8] = [
    "THE GILDED LEDGER",
    "HALL OF SEALS",
    "FOSSIL EXCHANGE",
    "RAFTWORKS",
    "RAINWORKS",
    "DOCKSIDE PRISON",
    "THE HANGING THEATRE",
    "REEDWALK YARDS",
];

/// A cloth drawn from `at(u, v)` for u and v from 0 to 1, `n` by `m` squares, seen from both
/// sides; `shade(u, v)` is its colour there (times the builder's tint).
pub(crate) fn cloth(
    n: usize,
    m: usize,
    at: &dyn Fn(f32, f32) -> Vec3,
    shade: &dyn Fn(f32, f32) -> Vec3,
) -> Mesh {
    let mut mesh = Mesh::default();
    let e = 0.01;
    for side in [1.0f32, -1.0] {
        let base = mesh.vertices.len() as u32;
        for j in 0..=m {
            for i in 0..=n {
                let (u, v) = (i as f32 / n as f32, j as f32 / m as f32);
                let across = at((u + e).min(1.0), v) - at((u - e).max(0.0), v);
                let down = at(u, (v + e).min(1.0)) - at(u, (v - e).max(0.0));
                let normal = down.cross(across).normalize_or(Vec3::Y) * side;
                let mut p = Vertex::new(at(u, v) + normal * 0.002, normal, Vec2::new(u, v));
                let c = shade(u, v);
                p.color = [c.x, c.y, c.z, 1.0];
                mesh.vertices.push(p);
            }
        }
        let row = n as u32 + 1;
        for j in 0..m as u32 {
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

/// A [`cloth`] of which nobody sees the inside (a roll, a fish, a cover over something): the
/// half of it that looks out from its middle.
pub(crate) fn outside(mut mesh: Mesh) -> Mesh {
    let (v, i) = (mesh.vertices.len() / 2, mesh.indices.len() / 2);
    let mid = mesh.vertices[..v]
        .iter()
        .map(|p| Vec3::from(p.position))
        .sum::<Vec3>()
        / v as f32;
    let out: f32 = mesh.vertices[..v]
        .iter()
        .map(|p| (Vec3::from(p.position) - mid).dot(Vec3::from(p.normal)))
        .sum();
    if out > 0.0 {
        mesh.vertices.truncate(v);
        mesh.indices.truncate(i);
    } else {
        mesh.vertices.drain(..v);
        mesh.indices.drain(..i);
        for k in &mut mesh.indices {
            *k -= v as u32;
        }
    }
    mesh
}

/// A smooth unevenness from -1 to 1 along a cloth.
fn sway(u: f32, v: f32, k: f32) -> f32 {
    ((u * 5.1 + k).sin() + (v * 3.7 + k * 1.7).sin() + (u * 9.3 - v * 6.1 + k * 0.6).sin()) / 3.0
}

/// What the market's tents are sewn of: sun-faded blue, brick red and unbleached cloth.
const TENTS: [[f32; 3]; 6] = [
    [0.12, 0.18, 0.29],
    [0.34, 0.09, 0.066],
    [0.66, 0.59, 0.46],
    [0.19, 0.25, 0.31],
    [0.4, 0.19, 0.13],
    [0.52, 0.45, 0.34],
];

/// A market tent: a square of cloth drawn up to a peak in its middle and pulled out to four
/// leaning poles, its edges hanging in between; a trestle of goods and a lantern under it.
/// `size` is [width, height at the peak, depth]; `seed % 25` picks its cloth.
pub fn market_tent(p: &KitPiece, b: &mut Builder) {
    let size = p.size();
    let (w, h, d) = (size.x.max(1.8), size.y.max(2.2), size.z.max(1.8));
    let eave = h * 0.68;
    let color = Vec3::from_array(TENTS[p.seed as usize % 25 % TENTS.len()]);
    let k = b.rng.range(0.0, 20.0);
    let lean = [b.rng.s(), b.rng.s(), b.rng.s(), b.rng.s()];
    let corner = |a: usize| {
        let (x, z) = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)][a];
        Vec3::new(x * w * 0.5, eave + lean[a] * 0.09, z * d * 0.5)
    };
    let top = |u: f32, v: f32| {
        // The four corners' own heights between them.
        let low = corner(0).y * (1.0 - u) * (1.0 - v)
            + corner(1).y * u * (1.0 - v)
            + corner(2).y * u * v
            + corner(3).y * (1.0 - u) * v;
        let (x, z) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
        let r = x.abs().max(z.abs());
        // Steep at the peak, flat toward the poles, slack between them.
        let rise = (h - low) * (1.0 - r).powf(1.45);
        let slack = 0.13 * r * r * (1.0 - (x.abs().min(z.abs()) / r.max(1e-3)).powi(2));
        // The edges are drawn in between the poles.
        let draw = 1.0 - 0.07 * (1.0 - z * z) * x.abs().powi(3);
        let draw_z = 1.0 - 0.07 * (1.0 - x * x) * z.abs().powi(3);
        Vec3::new(
            x * w * 0.5 * draw,
            low + rise - slack + sway(u, v, k) * 0.012,
            z * d * 0.5 * draw_z,
        )
    };
    // Paler where the sun has it at the top, soiled along its seams and its hem; the four
    // panels come off different bolts, and rain has run down them in streaks.
    let bolts = [0, 1, 2, 3].map(|_| 1.0 + 0.13 * b.rng.s());
    let worn = |u: f32, v: f32| {
        let (x, z) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
        let panel = match (x.abs() > z.abs(), x > 0.0, z > 0.0) {
            (true, true, _) => 0,
            (true, false, _) => 1,
            (false, _, true) => 2,
            (false, _, false) => 3,
        };
        let streak = (z.atan2(x) * 11.0 + k).sin() * (z.atan2(x) * 7.0 - k).sin();
        let r = x.abs().max(z.abs());
        let sun = 1.0 + 0.18 * (1.0 - r) + 0.12 * sway(u * 2.0, v * 2.0, k + 3.0);
        let hem = 1.0 - 0.28 * ((r - 0.86) / 0.14).clamp(0.0, 1.0);
        let seam = 1.0 - 0.16 * (1.0 - ((x.abs() - z.abs()).abs() / 0.05).min(1.0));
        let soil = 1.0 - 0.17 * streak.max(0.0) * r;
        // (Soiled cloth goes brown, not only darker.)
        Vec3::new(1.0, 0.985, 0.95).powf(3.0 * (1.0 - soil * seam * hem))
            * (sun * hem * seam * soil * bolts[panel])
    };
    b.tinted(color);
    b.add(
        Mat::Drawn(Art::Tent),
        &cloth(14, 14, &top, &worn),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    // The hem hangs a hand down, cut in tongues.
    for side in 0..4 {
        let hem = |u: f32, v: f32| {
            let edge = match side {
                0 => top(u, 0.0),
                1 => top(1.0, u),
                2 => top(1.0 - u, 1.0),
                _ => top(0.0, 1.0 - u),
            };
            let tongue = 0.62 + 0.38 * (u * 7.0 * PI).sin().abs();
            edge - Vec3::Y * (0.19 * v * tongue)
        };
        let dark = |_: f32, v: f32| Vec3::splat(0.82 - 0.12 * v);
        let mut strip = cloth(28, 1, &hem, &dark);
        // (Cut from the same strips: the drawing's own edge goes on down it.)
        for v in &mut strip.vertices {
            v.uv[1] = 0.93 + 0.07 * v.uv[1];
        }
        b.add(Mat::Drawn(Art::Tent), &strip, Vec3::ZERO, Quat::IDENTITY);
    }
    // Poles cut in the woods and peeled, a hand outside the cloth's corners at the foot, the
    // cloth lashed to them, and a line down from each.
    for a in 0..4 {
        let c = corner(a);
        let out = Vec3::new(c.x.signum(), 0.0, c.z.signum());
        let foot = c.with_y(0.0) + out * 0.05;
        let head = c + Vec3::Y * 0.16;
        // (No sapling is straight: it bows a finger's width on the way up.)
        let bow = Vec3::new(b.rng.s(), 0.0, b.rng.s()) * 0.022;
        let mid = foot.lerp(head, 0.55) + bow;
        grain(b, 0.8, 1.25);
        b.rod(Mat::Beam, foot, mid, 0.038, 8);
        b.rod(
            Mat::Beam,
            mid - (mid - foot).normalize() * 0.012,
            head,
            0.033,
            8,
        );
        b.plain();
        b.tinted(Vec3::new(0.62, 0.55, 0.47));
        for (y, r) in [(-0.05, 0.042), (0.012, 0.045)] {
            let at = c + Vec3::Y * y;
            b.rod(Mat::Rope, at, at + Vec3::Y * 0.036, r, 8);
        }
        b.plain();
        b.solids.push(crate::build::Solid {
            center: b.point(foot + Vec3::Y * eave * 0.5),
            rot: Quat::IDENTITY,
            half: Vec3::new(0.05, eave * 0.5, 0.05),
            mat: Mat::Beam,
        });
        if b.rng.f() < 0.6 {
            let peg = foot + out * Vec3::new(b.rng.range(0.2, 0.42), 0.0, b.rng.range(0.2, 0.42));
            b.rod(Mat::Rope, c, peg + Vec3::Y * 0.02, 0.007, 4);
        }
    }
    // A king pole's top through the peak, with a scrap of the cloth on it.
    grain(b, 0.8, 1.2);
    b.rod(
        Mat::Beam,
        Vec3::Y * (h - 0.12),
        Vec3::Y * (h + 0.38),
        0.022,
        7,
    );
    b.plain();
    let turn = b.rng.f() * TAU;
    let flag = |u: f32, v: f32| {
        Vec3::new(
            turn.cos() * u * 0.34,
            h + 0.35 - 0.2 * v * (1.0 - u) - 0.1 * u,
            turn.sin() * u * 0.34 + 0.03 * (u * 6.0).sin(),
        )
    };
    b.tinted(color * 1.1);
    let plain = |_: f32, _: f32| Vec3::ONE;
    b.add(
        Mat::Sailcloth,
        &cloth(5, 2, &flag, &plain),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    b.plain();
    if p.flags & TENT_BARE != 0 {
        return;
    }
    // A trestle along its back, a cloth over it, and what it sells in crates and heaps.
    let (tw, td, th) = (w * 0.68, (d * 0.28).min(0.85), 0.78);
    let back = -d * 0.5 + td * 0.5 + 0.38;
    b.vary(0.15);
    b.solid(
        Mat::Planks,
        Vec3::new(tw, 0.045, td),
        Vec3::new(0.0, th, back),
        Quat::IDENTITY,
    );
    for x in [-1.0f32, 1.0] {
        for z in [-1.0f32, 1.0] {
            let head = Vec3::new(x * tw * 0.4, th - 0.02, back + z * 0.04);
            let foot = Vec3::new(x * tw * 0.4, 0.0, back + z * td * 0.42);
            b.beam(Mat::Planks, foot, head, 0.05, 0.05);
        }
    }
    let other = Vec3::from_array(TENTS[(p.seed as usize % 25 + 2) % TENTS.len()]);
    let runner = |u: f32, v: f32| {
        let z = back + td * 0.52;
        let fold = 0.012 * (u * 40.0 + k).sin() * v;
        Vec3::new(
            (u - 0.5) * tw * 1.01,
            th + 0.026 - 0.52 * v,
            z + fold + 0.02 * v,
        )
    };
    b.tinted(other * 0.8);
    let mut spread = cloth(24, 2, &runner, &plain);
    // (Out of the same bolt as a tent's side, near its hem.)
    for v in &mut spread.vertices {
        v.uv = [0.15 + 0.7 * v.uv[0], 0.7 + 0.16 * v.uv[1]];
    }
    b.add(Mat::Drawn(Art::Tent), &spread, Vec3::ZERO, Quat::IDENTITY);
    let wares = [
        (Mat::Apple, [1.0, 1.0, 1.0]),
        (Mat::Wicker, [1.0, 0.95, 0.85]),
        (Mat::Ceramic, [0.9, 0.62, 0.45]),
        (Mat::Apple, [1.1, 2.6, 0.9]),
        (Mat::Linen, [0.8, 0.7, 0.55]),
        (Mat::Copper, [1.0, 1.0, 1.0]),
    ];
    let n = (tw / 0.52).floor().max(2.0) as usize;
    for i in 0..n {
        let x = ((i as f32 + 0.5) / n as f32 - 0.5) * tw * 0.96;
        let (mat, tint) = wares[b.rng.pick(wares.len())];
        let at = Vec3::new(x, th + 0.03, back + b.rng.s() * 0.05);
        b.vary(0.2);
        b.cube(
            Mat::Planks,
            Vec3::new(0.42, 0.1, td * 0.66),
            at + Vec3::Y * 0.05,
        );
        for _ in 0..9 {
            let r = b.rng.range(0.045, 0.075);
            let spot = Vec3::new(b.rng.s() * 0.15, 0.1 + r * 0.6, b.rng.s() * td * 0.26);
            let shade = b.rng.range(0.75, 1.1);
            b.tinted(Vec3::from_array(tint) * shade);
            b.ball(mat, r, at + spot, 7);
        }
    }
    // Sacks and crates on the deck at its sides, one sack in three open.
    for side in [-1.0f32, 1.0] {
        let x = side * (w * 0.5 - 0.42);
        for i in 0..1 + b.rng.pick(3) {
            let z = d * 0.24 - i as f32 * 0.5 + b.rng.s() * 0.06;
            let at = Vec3::new(x, 0.0, z);
            if b.rng.f() < 0.5 {
                let s = b.rng.range(0.36, 0.48);
                let size = Vec3::new(s, s * 0.8, s * 0.9);
                let turn = Quat::from_rotation_y(b.rng.s() * 0.3);
                let shut = b.rng.f() < 0.5;
                b.at(at, turn, |b| {
                    slats(b, size, shut);
                    let middle = Vec3::Y * size.y * 0.5;
                    b.solid(Mat::Planks, size, middle, Quat::IDENTITY);
                });
            } else {
                let turn = Quat::from_rotation_y(b.rng.range(-PI, PI));
                let heaps = [
                    (Mat::Hay, Vec3::new(1.0, 0.85, 0.6)),
                    (Mat::Linen, Vec3::new(0.85, 0.8, 0.7)),
                    (Mat::Hay, Vec3::new(0.75, 0.4, 0.22)),
                ];
                let open = (b.rng.pick(3) == 0).then(|| heaps[b.rng.pick(heaps.len())]);
                sack(b, at, turn, open);
            }
        }
    }
    // The lantern under the peak: with the lamps about it, what makes the cloth glow.
    b.plain();
    b.rod(
        Mat::Rope,
        Vec3::Y * (h - 0.15),
        Vec3::Y * (h * 0.7 + 0.2),
        0.006,
        4,
    );
    lantern_body(b, Vec3::Y * (h * 0.7));
}

/// The outline of the yard's beast, facing right, in a square from -1 to 1: a long hound of
/// the swamp with a mane, one paw up.
const BEAST: [[f32; 2]; 38] = [
    [-0.95, 0.28],
    [-0.8, 0.12],
    [-0.62, 0.2],
    [-0.42, 0.27],
    [-0.15, 0.25],
    [0.1, 0.33],
    [0.24, 0.52],
    [0.3, 0.72],
    [0.38, 0.92],
    [0.44, 0.74],
    [0.52, 0.86],
    [0.56, 0.68],
    [0.7, 0.62],
    [0.94, 0.55],
    [0.9, 0.44],
    [0.7, 0.42],
    [0.6, 0.32],
    [0.5, 0.12],
    [0.52, -0.06],
    [0.72, -0.12],
    [0.82, -0.3],
    [0.74, -0.33],
    [0.64, -0.2],
    [0.42, -0.2],
    [0.36, -0.5],
    [0.44, -0.86],
    [0.24, -0.86],
    [0.2, -0.45],
    [0.02, -0.16],
    [-0.28, -0.14],
    [-0.38, -0.42],
    [-0.3, -0.64],
    [-0.34, -0.88],
    [-0.52, -0.88],
    [-0.5, -0.62],
    [-0.66, -0.3],
    [-0.68, 0.02],
    [-0.86, 0.0],
];

/// Whether `p` is inside the outline `poly`.
fn inside(poly: &[[f32; 2]], p: Vec2) -> bool {
    let mut within = false;
    for i in 0..poly.len() {
        let (a, b) = (
            Vec2::from_array(poly[i]),
            Vec2::from_array(poly[(i + 1) % poly.len()]),
        );
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            within = !within;
        }
    }
    within
}

/// The tanners' great hides: a frame of lashed poles as high as a house, and hides the size
/// of a sail laced into it to dry, ragged where they were cut. `size` is [length, height,
/// 0]; `seed % 25` picks how they are dyed; [`HIDE_BEAST`] paints the yard's beast on one.
pub fn hide_frame(p: &KitPiece, b: &mut Builder) {
    let size = p.size();
    let (long, h) = (size.x.max(3.0), size.y.max(3.0));
    let bays = (long / 4.4).round().max(1.0) as usize;
    let bay = long / bays as f32;
    let dyes = [
        [0.8, 0.7, 0.53],
        [0.58, 0.27, 0.17],
        [0.72, 0.6, 0.43],
        [0.86, 0.78, 0.63],
        [0.5, 0.3, 0.2],
    ];
    let roll = p.seed as usize % 25;
    // The poles, each with a stay fore and aft, and three rails across them.
    b.vary(0.12);
    for i in 0..=bays {
        let x = (i as f32 / bays as f32 - 0.5) * long;
        let lean = b.rng.s() * 0.05;
        let top = Vec3::new(x + lean, h + b.rng.range(0.2, 0.9), b.rng.s() * 0.06);
        b.rod(Mat::Bark, Vec3::new(x, 0.0, 0.0), top, 0.085, 8);
        b.solids.push(crate::build::Solid {
            center: b.point(Vec3::new(x, h * 0.5, 0.0)),
            rot: Quat::IDENTITY,
            half: Vec3::new(0.09, h * 0.5, 0.09),
            mat: Mat::Bark,
        });
        for z in [-1.0f32, 1.0] {
            let foot = Vec3::new(x, 0.0, z * h * 0.24);
            b.rod(Mat::Bark, foot, Vec3::new(x, h * 0.72, 0.0), 0.05, 6);
        }
    }
    let rails = [h * 0.985, h * 0.5, 0.32];
    for (k, y) in rails.into_iter().enumerate() {
        let over = if k == 0 { 0.5 } else { 0.25 };
        let z = 0.1 - 0.2 * (k % 2) as f32;
        let a = Vec3::new(-long * 0.5 - over, y + b.rng.s() * 0.08, z);
        let c = Vec3::new(long * 0.5 + over, y + b.rng.s() * 0.08, z);
        b.rod(Mat::Bark, a, c, 0.06, 7);
    }
    for i in 0..=bays {
        let x = (i as f32 / bays as f32 - 0.5) * long;
        for y in rails {
            b.tinted(Vec3::splat(0.8));
            let at = Vec3::new(x, y, 0.03);
            let ring = Quat::from_rotation_z(FRAC_PI_2);
            b.add(Mat::Rope, &cylinder(0.12, 0.12, 0.11, 9), at, ring);
        }
    }
    // The hides.
    let beast = bays / 2;
    for i in 0..bays {
        let mid = ((i as f32 + 0.5) / bays as f32 - 0.5) * long;
        let painted = p.flags & HIDE_BEAST != 0 && i == beast;
        let wide = bay * b.rng.range(0.76, 0.86);
        let high = h * b.rng.range(0.74, 0.84);
        let top = h * 0.985 - 0.26;
        let k = b.rng.range(0.0, 30.0) + i as f32;
        let hang = move |u: f32, v: f32| {
            // Drawn in between its lacings, bellied by the wind, ragged at the foot.
            let edge = (u * 2.0 - 1.0).abs();
            let lace = 0.05 * (v * 7.0 * PI).sin().abs() * edge.powi(6);
            let rag = 0.055 * h * ((u * 23.0 + k).sin() * 0.6 + (u * 51.0 - k).sin() * 0.4);
            let scallop = 0.09 * (u * 6.0 * PI).sin().abs() * (1.0 - v).powi(6);
            let y = top - scallop - v * (high + rag * v.powi(3));
            let belly = 0.26 * (v * PI).sin() * (1.0 - edge * edge * 0.7);
            let x = (u - 0.5) * wide * (1.0 - 0.06 * v) * (1.0 - lace);
            Vec3::new(mid + x, y, 0.13 + belly + 0.05 * sway(u, v, k))
        };
        let dye = Vec3::from_array(if painted {
            dyes[3]
        } else {
            dyes[(roll + i) % dyes.len()]
        });
        let stain = move |u: f32, v: f32| {
            let edge = (u * 2.0 - 1.0).abs().max((v * 2.0 - 1.0).abs());
            let mottle = 1.0 + 0.16 * sway(u * 2.4, v * 3.0, k + 5.0);
            // Creased where it hung folded, darker at its rim, wet at its foot.
            let crease = 1.0 - 0.1 * (1.0 - ((v * 3.0).fract() - 0.5).abs() * 12.0).max(0.0);
            let rim = 1.0 - 0.3 * ((edge - 0.86) / 0.14).clamp(0.0, 1.0);
            let wet = 1.0 - 0.25 * ((v - 0.75) / 0.25).clamp(0.0, 1.0);
            let base = Vec3::splat(mottle * crease * rim * wet);
            let q = Vec2::new((u - 0.5) * 2.35, (0.47 - v) * 2.35 * high / wide);
            if painted && inside(&BEAST, q) {
                // (Limewash and lampblack: it has worn thin in places.)
                base * (0.16 + 0.12 * (sway(u * 9.0, v * 9.0, k) + 1.0) * 0.5)
            } else {
                base
            }
        };
        let (n, m) = if painted { (72, 88) } else { (26, 20) };
        b.tinted(dye);
        b.add(
            Mat::Sailcloth,
            &cloth(n, m, &hang, &stain),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
        // Laced to the rail and the poles.
        b.tinted(Vec3::splat(0.85));
        for s in 0..7 {
            let u = (s as f32 + 0.5) / 7.0;
            let from = hang(u, 0.0);
            let to = Vec3::new(from.x + b.rng.s() * 0.05, h * 0.985, 0.1);
            b.rod(Mat::Rope, from, to, 0.012, 4);
        }
        for side in [0.0f32, 1.0] {
            for s in 0..5 {
                let v = 0.12 + 0.18 * s as f32;
                let from = hang(side, v);
                let pole = mid + (side - 0.5) * bay;
                let to = Vec3::new(pole, from.y + b.rng.range(0.05, 0.3), 0.0);
                b.rod(Mat::Rope, from, to, 0.009, 4);
            }
        }
    }
    b.plain();
}

/// A boat yard's slipway: ways of heavy timber that run down from the deck's edge into the
/// water between two rows of piles, cross-ties and rollers on them. Its origin is the edge of
/// the deck, it runs out along +z; `size` is [width, drop, length]. [`SLIP_HULL`]: a hull on
/// it, its ribs still open to the sky.
pub fn slipway(p: &KitPiece, b: &mut Builder) {
    let size = p.size();
    let (w, drop, long) = (size.x.max(2.4), size.y.max(0.3), size.z.max(3.0));
    let slope = (drop / long).atan();
    let down = |x: f32, s: f32, up: f32| {
        Vec3::new(x, -drop * s / long + up, s) + Vec3::new(0.0, 0.0, up * slope.sin())
    };
    // The ways: long balks side by side with the water showing between.
    let n = (w / 0.62).round().max(3.0) as usize;
    for i in 0..n {
        let x = ((i as f32 + 0.5) / n as f32 - 0.5) * w * 0.94;
        let end = long * b.rng.range(0.94, 1.04);
        let shade = b.rng.range(0.5, 0.85);
        b.tinted(Vec3::new(shade, shade * 0.96, shade * 0.88));
        b.beam(
            Mat::Deck,
            down(x, -0.35, -0.08),
            down(x, end, -0.08),
            0.24,
            0.2,
        );
    }
    // Ties under them, rollers over them.
    let ties = (long / 1.5).round().max(2.0) as usize;
    for i in 0..ties {
        let s = (i as f32 + 0.5) / ties as f32 * long;
        b.vary(0.15);
        b.beam(
            Mat::Deck,
            down(-w * 0.54, s, -0.27),
            down(w * 0.54, s, -0.27),
            0.2,
            0.18,
        );
        if i % 2 == 0 {
            b.tinted(Vec3::splat(0.55));
            b.rod(
                Mat::Bark,
                down(-w * 0.42, s + 0.3, 0.1),
                down(w * 0.42, s + 0.3, 0.1),
                0.08,
                8,
            );
        }
    }
    b.solids.push(crate::build::Solid {
        center: b.point(down(0.0, long * 0.5, -0.1)),
        rot: Quat::from_rotation_x(slope),
        half: Vec3::new(w * 0.5, 0.1, long * 0.5 / slope.cos()),
        mat: Mat::Deck,
    });
    // Piles down both sides with a rail of rope, each its own height.
    let piles = (long / 2.6).round().max(2.0) as usize;
    for side in [-1.0f32, 1.0] {
        let mut last: Option<Vec3> = None;
        for i in 0..=piles {
            let s = i as f32 / piles as f32 * long;
            let foot = down(side * (w * 0.5 + 0.2), s, 0.0);
            let head = foot.with_y(1.05 + b.rng.range(-0.15, 0.35) - drop * 0.5 * s / long);
            b.vary(0.2);
            b.rod(Mat::Bark, foot.with_y(-drop - 2.4), head, 0.13, 9);
            b.tinted(Vec3::splat(0.8));
            let knot = head - Vec3::Y * 0.22;
            b.add(Mat::Rope, &torus(0.14, 0.022, 12), knot, Quat::IDENTITY);
            if let Some(last) = last {
                b.rope(Mat::Rope, last, knot, 0.22, 0.02);
            }
            last = Some(knot);
        }
    }
    if p.flags & SLIP_HULL == 0 {
        b.plain();
        return;
    }
    // The hull: a keel on blocks, ribs, and the lower strakes on.
    let (len, beam, deep) = ((long * 0.82).min(9.0), (w * 0.62).min(3.0), 1.5f32);
    let mid = long * 0.46;
    let tilt = Quat::from_rotation_x(slope);
    let keel = down(0.0, mid, 0.5);
    // Half the width and the height of the hull at `t` (-1 stern, 1 stem), `v` up its side.
    let skin = |t: f32, v: f32| {
        let full = (1.0 - t.abs().powf(2.6)).max(0.0).powf(0.6);
        let sheer = 0.38 * t * t;
        let bow = t + 0.13 * v * t.signum() * t.abs().powi(6);
        Vec3::new(
            beam * 0.5 * full * (v * FRAC_PI_2).sin().powf(0.62),
            (deep + sheer) * v,
            bow * len * 0.5,
        )
    };
    b.at(keel, tilt, |b| {
        // (Oak and elm that weathers grey, not a joiner's shop: the kit's planks are ruddy.)
        let grey = |k: f32| Vec3::new(0.52, 0.6, 0.66) * k;
        b.tinted(grey(0.9));
        b.beam(
            Mat::Planks,
            Vec3::new(0.0, -0.06, -len * 0.5),
            Vec3::new(0.0, -0.06, len * 0.5),
            0.16,
            0.2,
        );
        for i in 0..5 {
            let z = (i as f32 / 4.0 - 0.5) * len * 0.8;
            b.cube(
                Mat::Planks,
                Vec3::new(0.5, 0.34, 0.24),
                Vec3::new(0.0, -0.32, z),
            );
        }
        let ribs = (len / 0.55) as usize;
        for i in 0..=ribs {
            let t = (i as f32 / ribs as f32 * 2.0 - 1.0) * 0.96;
            for side in [-1.0f32, 1.0] {
                let mirror = Vec3::new(side, 1.0, 1.0);
                b.tinted(grey(b.rng.range(0.8, 1.1)));
                for j in 0..6 {
                    let (a, c) = (skin(t, j as f32 / 6.0), skin(t, (j + 1) as f32 / 6.0));
                    b.beam(Mat::Planks, a * mirror, c * mirror, 0.07, 0.08);
                }
            }
        }
        // The strakes go on from the keel up: higher amidships than at the ends.
        for side in [-1.0f32, 1.0] {
            for s in 0..5 {
                let (v0, v1) = (s as f32 / 8.0, (s as f32 + 0.96) / 8.0);
                let reach = 0.97 - 0.07 * s as f32 * b.rng.range(0.4, 1.4);
                let plank = |u: f32, v: f32| {
                    let t = (u * 2.0 - 1.0) * reach;
                    let p = skin(t, v0 + (v1 - v0) * v);
                    (p + Vec3::X * 0.035) * Vec3::new(side, 1.0, 1.0)
                };
                b.tinted(grey(b.rng.range(0.85, 1.35)));
                let plain = |_: f32, _: f32| Vec3::ONE;
                b.add(
                    Mat::Planks,
                    &cloth(24, 1, &plank, &plain),
                    Vec3::ZERO,
                    Quat::IDENTITY,
                );
            }
        }
        // Shores against her sides.
        for z in [-0.28f32, 0.05, 0.32] {
            for side in [-1.0f32, 1.0] {
                let a = skin(z * 2.0, 0.62) * Vec3::new(side, 1.0, 1.0);
                let foot = Vec3::new(side * (w * 0.46), -0.42, z * len);
                b.vary(0.2);
                b.rod(Mat::Bark, foot, a, 0.05, 6);
            }
        }
    });
    b.plain();
}

/// The strokes of a capital letter, in a cell 4 wide and 6 high.
pub(super) fn strokes(c: char) -> &'static [[f32; 4]] {
    match c {
        'A' => &[
            [0.0, 0.0, 2.0, 6.0],
            [2.0, 6.0, 4.0, 0.0],
            [0.8, 2.2, 3.2, 2.2],
        ],
        'B' => &[
            [0.0, 0.0, 0.0, 6.0],
            [0.0, 6.0, 2.9, 6.0],
            [2.9, 6.0, 3.6, 5.2],
            [3.6, 5.2, 2.9, 3.2],
            [0.0, 3.2, 2.9, 3.2],
            [2.9, 3.2, 4.0, 1.8],
            [4.0, 1.8, 3.1, 0.0],
            [3.1, 0.0, 0.0, 0.0],
        ],
        'C' => &[
            [4.0, 5.0, 2.8, 6.0],
            [2.8, 6.0, 1.0, 5.6],
            [1.0, 5.6, 0.0, 3.8],
            [0.0, 3.8, 0.0, 2.2],
            [0.0, 2.2, 1.0, 0.4],
            [1.0, 0.4, 2.8, 0.0],
            [2.8, 0.0, 4.0, 1.0],
        ],
        'D' => &[
            [0.0, 0.0, 0.0, 6.0],
            [0.0, 6.0, 2.4, 6.0],
            [2.4, 6.0, 4.0, 4.2],
            [4.0, 4.2, 4.0, 1.8],
            [4.0, 1.8, 2.4, 0.0],
            [2.4, 0.0, 0.0, 0.0],
        ],
        'E' => &[
            [0.0, 0.0, 0.0, 6.0],
            [0.0, 6.0, 3.6, 6.0],
            [0.0, 3.1, 2.8, 3.1],
            [0.0, 0.0, 3.7, 0.0],
        ],
        'F' => &[
            [0.0, 0.0, 0.0, 6.0],
            [0.0, 6.0, 3.6, 6.0],
            [0.0, 3.1, 2.8, 3.1],
        ],
        'G' => &[
            [4.0, 5.0, 2.8, 6.0],
            [2.8, 6.0, 1.0, 5.6],
            [1.0, 5.6, 0.0, 3.8],
            [0.0, 3.8, 0.0, 2.2],
            [0.0, 2.2, 1.0, 0.4],
            [1.0, 0.4, 2.8, 0.0],
            [2.8, 0.0, 4.0, 1.0],
            [4.0, 1.0, 4.0, 2.7],
            [4.0, 2.7, 2.4, 2.7],
        ],
        'H' => &[
            [0.0, 0.0, 0.0, 6.0],
            [4.0, 0.0, 4.0, 6.0],
            [0.0, 3.1, 4.0, 3.1],
        ],
        'I' => &[[2.0, 0.0, 2.0, 6.0]],
        'K' => &[
            [0.0, 0.0, 0.0, 6.0],
            [0.0, 2.4, 3.8, 6.0],
            [1.2, 3.5, 4.0, 0.0],
        ],
        'L' => &[[0.0, 0.0, 0.0, 6.0], [0.0, 0.0, 3.6, 0.0]],
        'M' => &[
            [0.0, 0.0, 0.0, 6.0],
            [0.0, 6.0, 2.0, 2.2],
            [2.0, 2.2, 4.0, 6.0],
            [4.0, 6.0, 4.0, 0.0],
        ],
        'N' => &[
            [0.0, 0.0, 0.0, 6.0],
            [0.0, 6.0, 4.0, 0.0],
            [4.0, 0.0, 4.0, 6.0],
        ],
        'O' => &[
            [1.1, 6.0, 2.9, 6.0],
            [2.9, 6.0, 4.0, 4.4],
            [4.0, 4.4, 4.0, 1.6],
            [4.0, 1.6, 2.9, 0.0],
            [2.9, 0.0, 1.1, 0.0],
            [1.1, 0.0, 0.0, 1.6],
            [0.0, 1.6, 0.0, 4.4],
            [0.0, 4.4, 1.1, 6.0],
        ],
        'P' => &[
            [0.0, 0.0, 0.0, 6.0],
            [0.0, 6.0, 2.8, 6.0],
            [2.8, 6.0, 3.9, 4.6],
            [3.9, 4.6, 2.8, 3.0],
            [2.8, 3.0, 0.0, 3.0],
        ],
        'R' => &[
            [0.0, 0.0, 0.0, 6.0],
            [0.0, 6.0, 2.8, 6.0],
            [2.8, 6.0, 3.9, 4.6],
            [3.9, 4.6, 2.8, 3.1],
            [2.8, 3.1, 0.0, 3.1],
            [1.8, 3.1, 4.0, 0.0],
        ],
        'S' => &[
            [3.8, 5.2, 2.6, 6.0],
            [2.6, 6.0, 1.0, 5.8],
            [1.0, 5.8, 0.2, 4.6],
            [0.2, 4.6, 1.0, 3.5],
            [1.0, 3.5, 3.0, 2.7],
            [3.0, 2.7, 3.9, 1.5],
            [3.9, 1.5, 3.0, 0.2],
            [3.0, 0.2, 1.3, 0.0],
            [1.3, 0.0, 0.1, 0.9],
        ],
        'T' => &[[2.0, 0.0, 2.0, 6.0], [0.0, 6.0, 4.0, 6.0]],
        'U' => &[
            [0.0, 6.0, 0.0, 1.5],
            [0.0, 1.5, 1.2, 0.0],
            [1.2, 0.0, 2.8, 0.0],
            [2.8, 0.0, 4.0, 1.5],
            [4.0, 1.5, 4.0, 6.0],
        ],
        'V' => &[[0.0, 6.0, 2.0, 0.0], [2.0, 0.0, 4.0, 6.0]],
        'W' => &[
            [0.0, 6.0, 1.0, 0.0],
            [1.0, 0.0, 2.0, 4.2],
            [2.0, 4.2, 3.0, 0.0],
            [3.0, 0.0, 4.0, 6.0],
        ],
        'X' => &[[0.0, 0.0, 4.0, 6.0], [0.0, 6.0, 4.0, 0.0]],
        'Y' => &[
            [0.0, 6.0, 2.0, 2.9],
            [4.0, 6.0, 2.0, 2.9],
            [2.0, 2.9, 2.0, 0.0],
        ],
        _ => &[],
    }
}

/// A hall's name in gilded capitals on a dark board in a gilded frame, hung on a wall: its
/// origin is the middle of the board's back, its face is +z. `size` is [width, height, 0];
/// `seed % 25` picks the name from [`NAMES`].
pub fn hall_sign(p: &KitPiece, b: &mut Builder) {
    let size = p.size();
    let (w, h) = (size.x.max(1.0), size.y.max(0.3));
    let name = NAMES[p.seed as usize % 25 % NAMES.len()];
    b.tinted(Vec3::new(0.5, 0.42, 0.36));
    b.bevel(
        Mat::Lacquer,
        Vec3::new(w, h, 0.1),
        Vec3::Z * 0.05,
        Quat::IDENTITY,
    );
    // The frame: a gilded moulding a little proud of the board.
    let edge = (h * 0.055).clamp(0.02, 0.06);
    b.tinted(Vec3::splat(0.8));
    for (size, at) in [
        (
            Vec3::new(w, edge, 0.03),
            Vec3::new(0.0, h * 0.5 - edge, 0.11),
        ),
        (
            Vec3::new(w, edge, 0.03),
            Vec3::new(0.0, edge - h * 0.5, 0.11),
        ),
        (
            Vec3::new(edge, h, 0.03),
            Vec3::new(w * 0.5 - edge, 0.0, 0.11),
        ),
        (
            Vec3::new(edge, h, 0.03),
            Vec3::new(edge - w * 0.5, 0.0, 0.11),
        ),
    ] {
        b.cube(Mat::Gilt, size, at);
    }
    // The letters, as big as the board takes them, a word's space between words.
    let advance = |c: char| match c {
        ' ' => 3.4,
        'I' => 3.2,
        _ => 5.5,
    };
    let cells: f32 = name.chars().map(advance).sum::<f32>() - 1.5;
    let unit = ((w - edge * 5.0 - h * 0.25) / cells).min(h * 0.6 / 6.0);
    let mut x = -cells * unit * 0.5;
    let y = -3.0 * unit;
    b.plain();
    for c in name.chars() {
        let left = if c == 'I' { x - 0.4 * unit } else { x };
        for s in strokes(c) {
            let a = Vec3::new(left + s[0] * unit, y + s[1] * unit, 0.115);
            let e = Vec3::new(left + s[2] * unit, y + s[3] * unit, 0.115);
            // (Strokes down are the broad ones, as a brush draws them.)
            let steep = (e.y - a.y).abs() > (e.x - a.x).abs() * 1.2;
            let broad = unit * if steep { 0.95 } else { 0.62 };
            let along = (e - a).normalize_or(Vec3::X);
            let len = a.distance(e) + broad * 0.55;
            let turn = Quat::from_rotation_z(along.y.atan2(along.x));
            b.cube_r(Mat::Gilt, Vec3::new(len, broad, 0.028), (a + e) * 0.5, turn);
        }
        x += advance(c) * unit;
    }
    // Two iron brackets over it, and a lamp's hood on each to light it after dark.
    for side in [-1.0f32, 1.0] {
        let x = side * w * 0.3;
        b.plain();
        let head = Vec3::new(x, h * 0.5 + 0.22, 0.42);
        b.rod(
            Mat::Iron,
            Vec3::new(x, h * 0.5 - 0.05, 0.05),
            head,
            0.014,
            5,
        );
        b.add(
            Mat::Iron,
            &cylinder(0.1, 0.035, 0.09, 10),
            head,
            Quat::from_rotation_x(0.5),
        );
        b.ball(Mat::LitWindow, 0.045, head - Vec3::new(0.0, 0.05, 0.03), 8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Style;

    fn built(key: &str, size: [f32; 3], seed: u32, flags: u32) -> Builder {
        let piece = KitPiece::new(key, Style::Lacquer)
            .sized(size)
            .seed(seed)
            .flags(flags);
        let mut b = Builder::new(seed);
        super::super::build(&piece, &mut b);
        b
    }

    fn bounds(b: &Builder) -> (Vec3, Vec3) {
        b.meshes
            .iter()
            .flat_map(|(_, _, m)| m.vertices.iter())
            .map(|v| Vec3::from(v.position))
            .fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(p), b.max(p)))
    }

    /// A tent is as high at its peak as it says, and one can walk in under its edge.
    #[test]
    fn a_tent_is_high_enough_to_walk_under() {
        for seed in 0..6 {
            let b = built("market_tent", [3.6, 3.2, 3.6], seed, 0);
            let (low, high) = bounds(&b);
            assert!(
                low.y > -0.02 && (3.2..3.7).contains(&high.y),
                "{low} {high}"
            );
            // The middle of its front hangs no lower than a tall man's hat.
            let hem = b
                .meshes
                .iter()
                .filter(|(m, _, _)| *m == Mat::Drawn(Art::Tent))
                .flat_map(|(_, _, m)| m.vertices.iter())
                .map(|v| Vec3::from(v.position))
                .filter(|p| p.x.abs() < 0.6 && p.z > 1.5)
                .map(|p| p.y)
                .fold(f32::MAX, f32::min);
            assert!(hem > 1.75, "the hem hangs at {hem}");
            assert!(b.triangles() < 6500, "{} triangles", b.triangles());
        }
    }

    /// Every letter of every name can be drawn, and the names fit their boards.
    #[test]
    fn every_name_fits_its_board() {
        for (k, name) in NAMES.iter().enumerate() {
            for c in name.chars().filter(|c| *c != ' ') {
                assert!(!strokes(c).is_empty(), "no strokes for {c} in {name}");
            }
            for size in [[5.0, 0.8, 0.0], [7.5, 1.0, 0.0], [2.4, 0.6, 0.0]] {
                let b = built("hall_sign", size, k as u32, 0);
                for (m, _, mesh) in &b.meshes {
                    if *m == Mat::Gilt {
                        for v in &mesh.vertices {
                            assert!(v.position[0].abs() <= size[0] * 0.5 + 0.01, "{name}");
                            assert!(v.position[1].abs() <= size[1] * 0.5 + 0.01, "{name}");
                        }
                    }
                }
            }
        }
    }

    /// The beast is on the middle hide and nowhere else, and it covers a good part of it.
    #[test]
    fn the_beast_is_painted_on_one_hide() {
        let dark = |b: &Builder| {
            b.meshes
                .iter()
                .filter(|(m, _, _)| *m == Mat::Sailcloth)
                .flat_map(|(_, _, m)| m.vertices.iter())
                .filter(|v| v.color[0] < 0.26)
                .map(|v| v.position[0])
                .collect::<Vec<f32>>()
        };
        let plain = dark(&built("hide_frame", [13.2, 8.0, 0.0], 0, 0));
        let painted = dark(&built("hide_frame", [13.2, 8.0, 0.0], 0, HIDE_BEAST));
        assert!(plain.is_empty(), "{} dark spots", plain.len());
        assert!(painted.len() > 1200, "{} dark spots", painted.len());
        assert!(painted.iter().all(|x| x.abs() < 2.2));
    }

    /// The ways run from the deck down into the water, and a hull on them stands clear.
    #[test]
    fn a_slipway_runs_into_the_water() {
        let b = built("slipway", [5.0, 1.8, 11.0], 0, SLIP_HULL);
        let (low, high) = bounds(&b);
        assert!(low.y < -2.0 && high.y > 1.2 && high.z > 10.5 && low.z > -1.0);
        assert!(b.triangles() < 40_000, "{}", b.triangles());
    }
}
