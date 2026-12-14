//! A smith's workshop for games, in the village's materials: a stone forge hearth with its
//! coal bed and tuyere, a brick hood narrowing up into a brick chimney, leather bellows on a
//! trestle with their lever, an anvil on its stump, a grindstone in its frame, a stone quench
//! trough, and the small iron things a smithy is full of (tongs, hammers, horseshoes).
//!
//! Pieces go into an [`outbuilding::Kit`](crate::outbuilding::Kit) like the yard's, each in
//! its own frame; the game keeps its own colliders.

use std::f32::consts::PI;

use engine::core::math::Rng;
use engine::prelude::*;

use crate::outbuilding::{Kit, RubbleWall, log_post, rail, rubble_wall, stone_block};
use crate::village::Part;

/// Forged iron, blackened (a tint over the village's iron).
const IRON: Vec3 = Vec3::new(0.34, 0.33, 0.32);
/// Oiled leather.
const LEATHER: Vec3 = Vec3::new(0.36, 0.22, 0.13);
/// Old oak, darkened by the smoke.
const OAK: Vec3 = Vec3::new(0.5, 0.42, 0.34);
/// Coal and clinker.
const COAL: Vec3 = Vec3::new(0.05, 0.045, 0.04);

/// A quad, two-sided when `inside` is given (the side away from `n`, in that color).
fn quad(m: &mut crate::village::Mb, q: [Vec3; 4], n: Vec3, col: Vec3, inside: Option<Vec3>) {
    m.face(&q, n, Vec3::X, Vec3::Y, col);
    if let Some(c) = inside {
        m.face(&q, -n, Vec3::X, Vec3::Y, c);
    }
}

/// A forge hearth standing on y = 0, centered on the origin, `half` (x, z) and `h` high:
/// coursed stone sides with dressed corners, a slab top with the coal bed on it and clinker
/// about, the tuyere's iron pipe coming in through the +X side.
pub fn hearth(k: &mut Kit, half: Vec2, h: f32, seed: u64) {
    let mut w = RubbleWall::new(half.x * 2.0, half.y * 2.0, h - 0.1, seed);
    w.ends = [true, true];
    w.bottom = -0.15;
    rubble_wall(k, &w);
    stone_block(
        k,
        Vec3::new(0.0, h - 0.05, 0.0),
        Vec3::new(half.x + 0.03, 0.05, half.y + 0.03),
        seed ^ 1,
    );
    let mut rng = Rng::new(seed ^ 0x4ea2_7000);
    let m = k.get(Part::Stone);
    // The bed of coals, heaped toward the tuyere, and lumps of clinker raked off it.
    m.cbox_rough(
        Vec3::new(0.05, h + 0.025, 0.0),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(half.x * 0.5, 0.035, half.y * 0.55),
        0.03,
        COAL,
        0,
        0.025,
        seed ^ 2,
    );
    for i in 0..9 {
        let p = Vec3::new(
            rng.range(-half.x * 0.9, half.x * 0.9),
            h + 0.02,
            rng.range(-half.y * 0.85, half.y * 0.85),
        );
        let s = rng.range(0.02, 0.05);
        m.cbox_rough(
            p,
            [Vec3::X, Vec3::Y, Vec3::Z],
            Vec3::splat(s),
            s * 0.4,
            COAL * rng.range(1.0, 3.0),
            0,
            s * 0.4,
            seed ^ (10 + i),
        );
    }
    k.get(Part::Iron).lathe_axis(
        Vec3::new(half.x - 0.1, h - 0.22, 0.0),
        Vec3::X,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.045, 0.0),
            Vec2::new(0.045, 0.32),
            Vec2::new(0.0, 0.32),
        ],
        10,
        IRON,
        0.0,
    );
}

/// A hood over a hearth: a brick funnel from the rectangle `base` (half x, z) at `y0` up to
/// `top` (half x, z, its middle `top_at` off the base's) at `y1`, black with soot inside, its
/// foot on a frame of oak beams strapped with iron.
pub fn hood(k: &mut Kit, y0: f32, base: Vec2, y1: f32, top: Vec2, top_at: Vec2) {
    let b = |sx: f32, sz: f32| Vec3::new(sx * base.x, y0, sz * base.y);
    let t = |sx: f32, sz: f32| Vec3::new(top_at.x + sx * top.x, y1, top_at.y + sz * top.y);
    let mid = Vec3::new(top_at.x * 0.5, (y0 + y1) * 0.5, top_at.y * 0.5);
    let brick = Vec3::new(0.82, 0.74, 0.68);
    let soot = Vec3::splat(0.06);
    let m = k.get(Part::Brick);
    for (a, c) in [
        ((-1.0, -1.0), (1.0, -1.0)),
        ((1.0, -1.0), (1.0, 1.0)),
        ((1.0, 1.0), (-1.0, 1.0)),
        ((-1.0, 1.0), (-1.0, -1.0)),
    ] {
        let q = [b(a.0, a.1), b(c.0, c.1), t(c.0, c.1), t(a.0, a.1)];
        let n = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or(Vec3::Y);
        let centre = (q[0] + q[1] + q[2] + q[3]) * 0.25;
        let n = if n.dot(centre - mid) < 0.0 { -n } else { n };
        // Darker toward the top, where the smoke goes in.
        quad(m, q, n, brick, Some(soot));
    }
    let tm = k.get(Part::Timber);
    let bw = 0.11;
    for (lo, hi) in [
        (
            Vec3::new(-base.x - 0.03, y0 - 0.14, -base.y - 0.03),
            Vec3::new(base.x + 0.03, y0, -base.y - 0.03 + bw),
        ),
        (
            Vec3::new(-base.x - 0.03, y0 - 0.14, base.y + 0.03 - bw),
            Vec3::new(base.x + 0.03, y0, base.y + 0.03),
        ),
        (
            Vec3::new(-base.x - 0.03, y0 - 0.14, -base.y),
            Vec3::new(-base.x - 0.03 + bw, y0, base.y),
        ),
        (
            Vec3::new(base.x + 0.03 - bw, y0 - 0.14, -base.y),
            Vec3::new(base.x + 0.03, y0, base.y),
        ),
    ] {
        tm.abox(lo, hi, 0.012, 0, OAK * 0.55);
    }
    let im = k.get(Part::Iron);
    for sx in [-1.0f32, 1.0] {
        im.abox(
            Vec3::new(sx * base.x * 0.5 - 0.02, y0 - 0.15, base.y + 0.03),
            Vec3::new(sx * base.x * 0.5 + 0.02, y0 + 0.01, base.y + 0.04),
            0.0,
            1,
            IRON,
        );
    }
}

/// A brick chimney stack centered at `c` (x, z) from `y0` to `y1`, `half` (x, z), a corbelled
/// course near the top and a stone cap.
pub fn chimney(k: &mut Kit, c: Vec2, half: Vec2, y0: f32, y1: f32, seed: u64) {
    let brick = Vec3::new(0.8, 0.72, 0.66);
    let m = k.get(Part::Brick);
    m.abox(
        Vec3::new(c.x - half.x, y0, c.y - half.y),
        Vec3::new(c.x + half.x, y1, c.y + half.y),
        0.01,
        1,
        brick,
    );
    m.abox(
        Vec3::new(c.x - half.x - 0.04, y1 - 0.3, c.y - half.y - 0.04),
        Vec3::new(c.x + half.x + 0.04, y1 - 0.16, c.y + half.y + 0.04),
        0.008,
        1,
        brick * 0.9,
    );
    stone_block(
        k,
        Vec3::new(c.x, y1 + 0.04, c.y),
        Vec3::new(half.x + 0.06, 0.04, half.y + 0.06),
        seed,
    );
}

/// A flat polygon `pts` (x, z) pushed `t` thick up from y = 0, its faces moved by `at`.
fn slab(m: &mut crate::village::Mb, pts: &[Vec2], t: f32, at: Mat4, col: Vec3) {
    let p = |v: Vec2, y: f32| at.transform_point3(Vec3::new(v.x, y, v.y));
    let up = at.transform_vector3(Vec3::Y).normalize();
    let top: Vec<Vec3> = pts.iter().map(|&v| p(v, t)).collect();
    let bottom: Vec<Vec3> = pts.iter().rev().map(|&v| p(v, 0.0)).collect();
    m.face(&top, up, at.transform_vector3(Vec3::X), Vec3::Z, col);
    m.face(&bottom, -up, at.transform_vector3(Vec3::X), Vec3::Z, col);
    let c = pts.iter().copied().sum::<Vec2>() / pts.len() as f32;
    let centre = p(c, t * 0.5);
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        let q = [p(a, 0.0), p(b, 0.0), p(b, t), p(a, t)];
        let n = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or(up);
        let n = if n.dot((q[0] + q[2]) * 0.5 - centre) < 0.0 {
            -n
        } else {
            n
        };
        m.face(&q, n, up, Vec3::X, col * 0.9);
    }
}

/// Leather bellows along +X from the tail at the origin to the nozzle at `len`, `w` wide at
/// the tail, the top board lifted `open` radians about the hinge behind the nozzle, on a
/// trestle `y` high, its lever rising from the tail.
pub fn bellows(k: &mut Kit, len: f32, w: f32, y: f32, open: f32, seed: u64) {
    let hinge = len * 0.82;
    let hw = w * 0.5;
    // The boards' outline: round at the tail, narrowing to the neck at the hinge.
    let mut outline = vec![Vec2::new(hinge, hw * 0.22)];
    let n = 8;
    for i in 0..=n {
        let a = PI * 0.5 + i as f32 / n as f32 * PI;
        outline.push(Vec2::new(hw + a.cos() * hw, a.sin() * hw));
    }
    outline.push(Vec2::new(hinge, -hw * 0.22));
    let centre = outline.iter().copied().sum::<Vec2>() / outline.len() as f32;
    let t = 0.03;
    let lower = Mat4::from_translation(Vec3::new(0.0, y, 0.0));
    let upper = Mat4::from_translation(Vec3::new(hinge, y + t, 0.0))
        * Mat4::from_rotation_z(-open)
        * Mat4::from_translation(Vec3::new(-hinge, 0.0, 0.0));
    let tm = k.get(Part::Timber);
    slab(tm, &outline, t, lower, OAK);
    slab(tm, &outline, t, upper, OAK);
    // The leather between them, in pleats.
    let lm = k.get(Part::Plaster);
    for i in 0..outline.len() - 1 {
        let (a, b) = (outline[i], outline[i + 1]);
        let lo = |v: Vec2| lower.transform_point3(Vec3::new(v.x, t, v.y));
        let hi = |v: Vec2| upper.transform_point3(Vec3::new(v.x, 0.0, v.y));
        let pleat = |v: Vec2| {
            let o = (v - centre).normalize_or(Vec2::Y) * 0.035;
            (lo(v) + hi(v)) * 0.5 + Vec3::new(o.x, 0.0, o.y)
        };
        for (p0, p1, q0, q1) in [
            (lo(a), lo(b), pleat(a), pleat(b)),
            (pleat(a), pleat(b), hi(a), hi(b)),
        ] {
            let q = [p0, p1, q1, q0];
            let nn = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or(Vec3::Z);
            let o = (a + b) * 0.5 - centre;
            let out = Vec3::new(o.x, 0.0, o.y);
            let nn = if nn.dot(out) < 0.0 { -nn } else { nn };
            quad(lm, q, nn, LEATHER, Some(LEATHER * 0.5));
        }
    }
    // The nozzle into the hearth.
    k.get(Part::Iron).lathe_axis(
        Vec3::new(hinge - 0.02, y + t, 0.0),
        Vec3::X,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.06, 0.0),
            Vec2::new(0.025, len - hinge + 0.2),
            Vec2::new(0.0, len - hinge + 0.2),
        ],
        10,
        IRON,
        0.0,
    );
    // The trestle under it and the lever from the tail up to a post.
    for x in [0.15f32, hinge - 0.05] {
        for s in [1.0f32, -1.0] {
            rail(
                k,
                Vec3::new(x, 0.0, s * (hw + 0.08)),
                Vec3::new(x, y, s * hw * 0.6),
                0.05,
                0.05,
                seed + 1,
            );
        }
        rail(
            k,
            Vec3::new(x, y - 0.03, -hw * 0.7),
            Vec3::new(x, y - 0.03, hw * 0.7),
            0.06,
            0.05,
            seed + 2,
        );
    }
    let tail = upper.transform_point3(Vec3::new(0.05, t, 0.0));
    rail(
        k,
        tail,
        tail + Vec3::new(-0.35, 0.9, 0.0),
        0.04,
        0.04,
        seed + 3,
    );
}

/// An anvil on its stump, the stump standing on the origin `stump_h` high: a forged body with
/// its feet, waist, face, heel and horn (toward +X).
pub fn anvil(k: &mut Kit, stump_h: f32, seed: u64) {
    log_post(k, Vec3::ZERO, stump_h, 0.27, seed);
    // A flat top to the stump, under the anvil's feet.
    k.get(Part::Timber).lathe(
        Vec3::new(0.0, stump_h - 0.02, 0.0),
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.25, 0.0),
            Vec2::new(0.25, 0.04),
            Vec2::new(0.0, 0.04),
        ],
        14,
        OAK * 0.8,
        0.0,
    );
    let s = stump_h + 0.02;
    let m = k.get(Part::Iron);
    let ax = [Vec3::X, Vec3::Y, Vec3::Z];
    for (c, h) in [
        (Vec3::new(0.0, s + 0.035, 0.0), Vec3::new(0.19, 0.035, 0.13)),
        (Vec3::new(0.0, s + 0.12, 0.0), Vec3::new(0.11, 0.05, 0.075)),
        (Vec3::new(0.0, s + 0.23, 0.0), Vec3::new(0.22, 0.06, 0.07)),
        (
            Vec3::new(-0.27, s + 0.255, 0.0),
            Vec3::new(0.06, 0.035, 0.055),
        ),
    ] {
        m.cbox(c, ax, h, 0.012, IRON, 0);
    }
    m.lathe_axis(
        Vec3::new(0.22, s + 0.24, 0.0),
        Vec3::X,
        &[
            Vec2::new(0.06, 0.0),
            Vec2::new(0.05, 0.07),
            Vec2::new(0.032, 0.15),
            Vec2::new(0.006, 0.24),
        ],
        12,
        IRON,
        0.0,
    );
}

/// A grindstone in its frame, centered on the origin, its wheel `r` round turning about X at
/// `axle_y`: two A-frames, the iron axle and its crank.
pub fn grindstone(k: &mut Kit, r: f32, axle_y: f32, seed: u64) {
    let th = 0.13;
    k.get(Part::Stone).lathe_axis(
        Vec3::new(-th * 0.5, axle_y, 0.0),
        Vec3::X,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(r - 0.025, 0.0),
            Vec2::new(r, 0.025),
            Vec2::new(r, th - 0.025),
            Vec2::new(r - 0.025, th),
            Vec2::new(0.0, th),
        ],
        28,
        Vec3::new(0.78, 0.72, 0.62),
        0.0,
    );
    for x in [-0.2f32, 0.2] {
        for s in [1.0f32, -1.0] {
            rail(
                k,
                Vec3::new(x, 0.0, s * 0.32),
                Vec3::new(x, axle_y + 0.04, 0.0),
                0.06,
                0.06,
                seed + 1,
            );
        }
        rail(
            k,
            Vec3::new(x, 0.2, -0.24),
            Vec3::new(x, 0.2, 0.24),
            0.05,
            0.05,
            seed + 2,
        );
    }
    let im = k.get(Part::Iron);
    im.lathe_axis(
        Vec3::new(-0.3, axle_y, 0.0),
        Vec3::X,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.02, 0.0),
            Vec2::new(0.02, 0.62),
            Vec2::new(0.0, 0.62),
        ],
        8,
        IRON,
        0.0,
    );
    im.abox(
        Vec3::new(0.3, axle_y - 0.22, -0.015),
        Vec3::new(0.33, axle_y + 0.02, 0.015),
        0.0,
        1,
        IRON,
    );
    rail(
        k,
        Vec3::new(0.31, axle_y - 0.2, 0.0),
        Vec3::new(0.48, axle_y - 0.2, 0.0),
        0.035,
        0.035,
        seed + 3,
    );
}

/// A trough cut from stone, along X from its middle on y = 0, `len` long, `w` wide, `h` high
/// (the water is the game's).
pub fn stone_trough(k: &mut Kit, len: f32, w: f32, h: f32, seed: u64) {
    let (hl, hw, t) = (len * 0.5, w * 0.5, 0.07);
    stone_block(k, Vec3::new(0.0, 0.05, 0.0), Vec3::new(hl, 0.05, hw), seed);
    for s in [1.0f32, -1.0] {
        stone_block(
            k,
            Vec3::new(0.0, h * 0.5, s * (hw - t)),
            Vec3::new(hl, h * 0.5, t),
            seed + 1 + s as u64,
        );
        stone_block(
            k,
            Vec3::new(s * (hl - t), h * 0.5, 0.0),
            Vec3::new(t, h * 0.5, hw - 2.0 * t),
            seed + 4 + s as u64,
        );
    }
}

/// Tongs lying with their jaws at `at`, the handles running along `dir`, flat in the plane
/// whose normal is `up`.
pub fn tongs(k: &mut Kit, at: Vec3, dir: Vec3, up: Vec3, len: f32) {
    let d = dir.normalize();
    let side = up.cross(d).normalize_or(Vec3::Z);
    for s in [1.0f32, -1.0] {
        let jaw = at - side * s * 0.015;
        let pivot = at + d * 0.09;
        let end = at + d * len + side * s * 0.05;
        for (a, b) in [(jaw, pivot), (pivot, end)] {
            let m = k.get(Part::Iron);
            let ax = (b - a).normalize_or(d);
            m.cbox(
                (a + b) * 0.5 + up * 0.008,
                [ax, up, ax.cross(up)],
                Vec3::new(a.distance(b) * 0.5, 0.008, 0.008),
                0.0,
                IRON,
                0,
            );
        }
    }
}

/// A hammer lying with its head at `at`, the handle along `dir`, `len` long.
pub fn hammer(k: &mut Kit, at: Vec3, dir: Vec3, up: Vec3, len: f32, seed: u64) {
    let d = dir.normalize();
    rail(k, at, at + d * len, 0.03, 0.025, seed);
    let side = up.cross(d).normalize_or(Vec3::Z);
    k.get(Part::Iron).cbox(
        at + up * 0.03,
        [side, up, d],
        Vec3::new(0.065, 0.025, 0.025),
        0.006,
        IRON,
        0,
    );
}

/// A horseshoe hung on a wall at `at`, its face toward `n`, `r` across, the open end down.
pub fn horseshoe(k: &mut Kit, at: Vec3, n: Vec3, r: f32) {
    let n = n.normalize();
    let right = Vec3::Y.cross(n).normalize_or(Vec3::X);
    let up = n.cross(right);
    let m = k.get(Part::Iron);
    let segs = 9;
    let (a0, a1) = (-0.35f32, std::f32::consts::PI + 0.35);
    for i in 0..segs {
        let a = a0 + (a1 - a0) * (i as f32 + 0.5) / segs as f32;
        let p = at + (right * a.cos() + up * a.sin()) * r;
        let tangent = (right * -a.sin() + up * a.cos()).normalize();
        let l = (a1 - a0) / segs as f32 * r * 0.55;
        m.cbox(
            p + n * 0.006,
            [tangent, tangent.cross(n).normalize(), n],
            Vec3::new(l, 0.011, 0.006),
            0.0,
            IRON,
            0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_smithy_stays_in_its_bounds() {
        let mut k = Kit::new();
        hearth(&mut k, Vec2::new(0.8, 0.55), 0.85, 1);
        hood(
            &mut k,
            1.85,
            Vec2::new(0.8, 0.6),
            2.4,
            Vec2::new(0.35, 0.3),
            Vec2::ZERO,
        );
        chimney(&mut k, Vec2::ZERO, Vec2::new(0.35, 0.3), 2.4, 4.0, 2);
        bellows(&mut k, 0.75, 0.5, 0.5, 0.18, 3);
        anvil(&mut k, 0.5, 4);
        grindstone(&mut k, 0.4, 0.75, 5);
        stone_trough(&mut k, 1.2, 0.5, 0.6, 6);
        tongs(&mut k, Vec3::ZERO, Vec3::X, Vec3::Y, 0.5);
        hammer(&mut k, Vec3::ZERO, Vec3::Z, Vec3::Y, 0.4, 8);
        horseshoe(&mut k, Vec3::new(0.0, 1.5, 0.0), Vec3::Z, 0.06);
        let parts = k.finish();
        assert!(parts.len() >= 5);
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for (_, m) in &parts {
            for v in &m.vertices {
                let p = Vec3::from(v.position);
                assert!(p.is_finite());
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        assert!(lo.y > -0.25 && hi.y < 4.2, "{lo} {hi}");
        assert!(lo.x > -1.0 && hi.x < 1.1, "{lo} {hi}");
    }
}
