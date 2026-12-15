//! Room dressing for games' interiors, in the village's materials: limewash and board
//! wainscot on the walls, hewn joists under the ceiling, a peg rail's pegs, and the soft
//! things of a room people sleep in (straw ticks, wool blankets draped over the bed, bolsters,
//! cloaks and hats hung on pegs, boots kicked off by the bed) and a wooden bucket.
//!
//! Pieces go into an [`outbuilding::Kit`](crate::outbuilding::Kit) like the yard's and the
//! smithy's, each in its own frame; the game keeps its own colliders.

use std::f32::consts::{FRAC_PI_2, PI};

use engine::core::math::{Rng, hash01, smoothstep};
use engine::prelude::*;

use crate::outbuilding::Kit;
use crate::village::{Mb, Part};

/// Limewash, a warm off-white (a tint over the village's plaster).
pub const LIME: Vec3 = Vec3::new(0.86, 0.83, 0.76);
/// Pine boards gone honey-brown.
const PINE: Vec3 = Vec3::new(0.62, 0.48, 0.34);
/// Hewn oak, browned by years of lamp smoke.
const SMOKED_OAK: Vec3 = Vec3::new(0.36, 0.28, 0.21);
/// Striped linen ticking stuffed with straw.
const TICK: Vec3 = Vec3::new(0.74, 0.69, 0.57);
/// Bleached linen.
const LINEN: Vec3 = Vec3::new(0.85, 0.82, 0.74);
/// Boot leather.
const LEATHER: Vec3 = Vec3::new(0.2, 0.13, 0.08);
/// Forged iron, blackened.
const IRON: Vec3 = Vec3::new(0.3, 0.29, 0.28);

/// Undyed and dyed wool for blankets and cloaks: fleece grey, walnut brown, woad blue, madder
/// red, weld-and-woad green, oat.
pub const WOOLS: [Vec3; 6] = [
    Vec3::new(0.46, 0.44, 0.4),
    Vec3::new(0.36, 0.25, 0.17),
    Vec3::new(0.2, 0.25, 0.34),
    Vec3::new(0.45, 0.16, 0.12),
    Vec3::new(0.24, 0.3, 0.2),
    Vec3::new(0.6, 0.53, 0.4),
];

/// A polygon with a color per vertex, texture coordinates projected onto it like
/// [`Mb::face`].
fn vface(m: &mut Mb, pts: &[Vec3], cols: &[Vec3], facing: Vec3) {
    let f = facing.normalize_or(Vec3::Y);
    let mut t = Vec3::X - f * f.x;
    if t.length_squared() < 0.04 {
        t = Vec3::Y - f * f.y;
    }
    let t = t.normalize_or(f.any_orthonormal_vector());
    let bt = f.cross(t);
    let uvs: Vec<Vec2> = pts.iter().map(|p| Vec2::new(p.dot(t), p.dot(bt))).collect();
    m.poly(pts, &uvs, cols, f);
}

/// Smooth value noise in 0..1 over the plane, `cell` meters between lattice points.
fn noise2(p: Vec2, cell: f32, seed: u64) -> f32 {
    let q = p / cell;
    let (i, j) = (q.x.floor() as i64, q.y.floor() as i64);
    let (fx, fy) = (
        smoothstep(0.0, 1.0, q.x - q.x.floor()),
        smoothstep(0.0, 1.0, q.y - q.y.floor()),
    );
    let h = |a: i64, b: i64| hash01(a, b, 0, seed);
    let top = h(i, j + 1) + (h(i + 1, j + 1) - h(i, j + 1)) * fx;
    let bottom = h(i, j) + (h(i + 1, j) - h(i, j)) * fx;
    bottom + (top - bottom) * fy
}

/// Points from 0 to `lim` through every edge in `edges` (those inside), no further apart than
/// `step`.
fn cuts(lim: f32, mut edges: Vec<f32>, step: f32) -> Vec<f32> {
    edges.extend([0.0, lim]);
    edges.retain(|v| (0.0..=lim).contains(v));
    edges.sort_by(f32::total_cmp);
    edges.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    let mut out = Vec::new();
    for w in edges.windows(2) {
        let n = ((w[1] - w[0]) / step).ceil().max(1.0) as usize;
        out.extend((0..n).map(|i| w[0] + (w[1] - w[0]) * i as f32 / n as f32));
    }
    out.push(lim);
    out
}

/// A limewashed lining on a wall. In its own frame the wall's face is the plane z = 0 seen
/// from +Z; the lining runs x = 0 to `len` and y = 0 to `h`, leaving `holes`
/// (`[x0, x1, y0, y1]`: doors, windows) open. The coats are patchy, grubby along the foot of
/// the wall where boots and bunks rub, and smoked toward the ceiling.
pub fn limewash(k: &mut Kit, len: f32, h: f32, holes: &[[f32; 4]], seed: u64) {
    let xs = cuts(len, holes.iter().flat_map(|o| [o[0], o[1]]).collect(), 0.25);
    let ys = cuts(h, holes.iter().flat_map(|o| [o[2], o[3]]).collect(), 0.25);
    let tint = |x: f32, y: f32| {
        let p = Vec2::new(x, y);
        let coats = 0.9 + 0.07 * noise2(p, 0.7, seed) + 0.03 * noise2(p, 0.17, seed ^ 1);
        let foot = 0.7 + 0.3 * smoothstep(0.0, 0.55, y + 0.12 * noise2(p, 0.4, seed ^ 2));
        let smoke = 1.0 - 0.2 * smoothstep(h - 0.7, h, y);
        LIME * coats * foot * smoke
    };
    let m = k.get(Part::Plaster);
    for xw in xs.windows(2) {
        for yw in ys.windows(2) {
            let c = Vec2::new((xw[0] + xw[1]) * 0.5, (yw[0] + yw[1]) * 0.5);
            if holes
                .iter()
                .any(|o| c.x > o[0] && c.x < o[1] && c.y > o[2] && c.y < o[3])
            {
                continue;
            }
            let pts = [
                Vec3::new(xw[0], yw[0], 0.0),
                Vec3::new(xw[1], yw[0], 0.0),
                Vec3::new(xw[1], yw[1], 0.0),
                Vec3::new(xw[0], yw[1], 0.0),
            ];
            let cols = pts.map(|p| tint(p.x, p.y));
            vface(m, &pts, &cols, Vec3::Z);
        }
    }
}

/// Board wainscot against a wall (the wall's face z = 0, seen from +Z): upright boards of
/// mixed widths from x = 0 to `len`, `h` high, under a moulded cap rail, a skirting along the
/// floor.
pub fn wainscot(k: &mut Kit, len: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x3a1e_5c07);
    let m = k.get(Part::Timber);
    let mut x = 0.0;
    while x < len - 0.01 {
        let w = rng.range(0.15, 0.27).min(len - x);
        let col = PINE * rng.range(0.78, 1.04);
        m.abox(
            Vec3::new(x + 0.003, 0.0, 0.0),
            Vec3::new(x + w - 0.003, h, 0.022),
            0.004,
            1,
            col,
        );
        x += w;
    }
    m.abox(
        Vec3::new(-0.01, h, 0.0),
        Vec3::new(len + 0.01, h + 0.045, 0.05),
        0.01,
        0,
        PINE * 0.8,
    );
    m.abox(
        Vec3::new(0.0, 0.0, 0.02),
        Vec3::new(len, 0.13, 0.042),
        0.006,
        0,
        PINE * 0.62,
    );
}

/// Joists under a ceiling. In their own frame the ceiling's underside is y = 0; the joists
/// span along Z from 0 to `span`, spread evenly over x = 0..`len` about `every` apart, `d`
/// deep, on a wall plate at each end. Hewn, smoke-browned, darker toward the middle of the
/// room where the lamp hangs.
pub fn joists(k: &mut Kit, len: f32, span: f32, every: f32, d: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x1015_7000);
    let n = (len / every).round().max(1.0) as usize;
    let m = k.get(Part::Timber);
    for i in 0..n {
        let x = (i as f32 + 0.5) * len / n as f32 + rng.range(-0.03, 0.03);
        let w = rng.range(0.11, 0.14);
        m.cbox_rough(
            Vec3::new(x, -d * 0.5, span * 0.5),
            [Vec3::Z, Vec3::Y, Vec3::X],
            Vec3::new(span * 0.5 - 0.01, d * 0.5, w * 0.5),
            0.012,
            SMOKED_OAK * rng.range(0.8, 1.1),
            0,
            0.008,
            seed ^ (i as u64 + 1),
        );
    }
    for z in [0.08f32, span - 0.08] {
        m.cbox_rough(
            Vec3::new(len * 0.5, -d - 0.07, z),
            [Vec3::X, Vec3::Y, Vec3::Z],
            Vec3::new(len * 0.5, 0.07, 0.08),
            0.01,
            SMOKED_OAK * 0.85,
            0,
            0.006,
            seed ^ 0x99 ^ z.to_bits() as u64,
        );
    }
}

/// Pegs out of a rail or wall (z = 0, seen from +Z) at `xs`, at height `y`.
pub fn pegs(k: &mut Kit, xs: &[f32], y: f32) {
    let m = k.get(Part::Timber);
    for &x in xs {
        m.lathe_axis(
            Vec3::new(x, y, 0.0),
            Vec3::Z,
            &[
                Vec2::new(0.014, 0.0),
                Vec2::new(0.012, 0.085),
                Vec2::new(0.02, 0.095),
                Vec2::new(0.016, 0.11),
                Vec2::new(0.0, 0.112),
            ],
            8,
            PINE * 0.7,
            0.0,
        );
    }
}

/// A peg rail on a wall (z = 0, seen from +Z) from x = 0 to `len` at height `y`, with pegs
/// about `every` apart; returns the pegs' x.
pub fn peg_rail(k: &mut Kit, len: f32, y: f32, every: f32) -> Vec<f32> {
    k.get(Part::Timber).abox(
        Vec3::new(0.0, y - 0.045, 0.0),
        Vec3::new(len, y + 0.045, 0.035),
        0.008,
        0,
        PINE * 0.72,
    );
    let n = (len / every).round().max(1.0) as usize;
    let xs: Vec<f32> = (0..n).map(|i| (i as f32 + 0.5) * len / n as f32).collect();
    k.place(Mat4::from_translation(Vec3::new(0.0, 0.0, 0.035)), |k| {
        pegs(k, &xs, y);
    });
    xs
}

/// Split logs stacked against a wall (z = 0, seen from +Z) on y = 0: `len` along it, `h`
/// high, `depth` deep; split faces pale, bark dark.
pub fn log_pile(k: &mut Kit, len: f32, h: f32, depth: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x1095_0000);
    let m = k.get(Part::Timber);
    let mut y = 0.0;
    let mut row = 0;
    while y < h - 0.05 {
        let r = rng.range(0.055, 0.075);
        let mut x = if row % 2 == 0 { r } else { r * 2.0 };
        let end = len - (len * 0.08 * row as f32).min(len * 0.3);
        while x < end - r {
            let rr = r * rng.range(0.85, 1.1);
            let bark = Vec3::new(0.3, 0.24, 0.18) * rng.range(0.75, 1.1);
            let (z0, ll) = (rng.range(0.0, 0.04), depth * rng.range(0.9, 0.98));
            let turn = rng.range(0.0, 1.0);
            m.lathe_axis(
                Vec3::new(x, y + rr, z0),
                Vec3::Z,
                &[
                    Vec2::new(0.0, 0.0),
                    Vec2::new(rr, 0.0),
                    Vec2::new(rr, ll),
                    Vec2::new(0.0, ll),
                ],
                6,
                bark,
                turn,
            );
            // The sawn end toward the room, pale.
            m.lathe_axis(
                Vec3::new(x, y + rr, z0 + ll + 0.001),
                Vec3::Z,
                &[Vec2::new(rr * 0.97, 0.0), Vec2::new(0.0, 0.002)],
                6,
                Vec3::new(0.72, 0.6, 0.44) * rng.range(0.85, 1.05),
                turn,
            );
            x += rr * 2.05;
        }
        y += r * 1.75;
        row += 1;
    }
}

/// A turned wooden bowl standing on y = 0, `r` round.
pub fn bowl(k: &mut Kit, r: f32) {
    k.get(Part::Timber).lathe(
        Vec3::ZERO,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(r * 0.5, 0.0),
            Vec2::new(r * 0.55, 0.01),
            Vec2::new(r * 0.9, r * 0.35),
            Vec2::new(r, r * 0.6),
            Vec2::new(r * 0.92, r * 0.62),
            Vec2::new(r * 0.82, r * 0.35),
            Vec2::new(r * 0.45, r * 0.12),
            Vec2::new(0.0, r * 0.1),
        ],
        14,
        PINE * 0.85,
        0.0,
    );
}

/// A pewter tankard with its handle toward +X, standing on y = 0.
pub fn tankard(k: &mut Kit) {
    let pewter = Vec3::new(0.62, 0.62, 0.6);
    let m = k.get(Part::Iron);
    m.lathe(
        Vec3::ZERO,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.045, 0.0),
            Vec2::new(0.044, 0.006),
            Vec2::new(0.04, 0.13),
            Vec2::new(0.043, 0.14),
            Vec2::new(0.036, 0.14),
            Vec2::new(0.034, 0.02),
            Vec2::new(0.0, 0.02),
        ],
        14,
        pewter,
        0.0,
    );
    m.cbox(
        Vec3::new(0.06, 0.075, 0.0),
        [Vec3::Y, Vec3::X, Vec3::Z],
        Vec3::new(0.045, 0.008, 0.009),
        0.003,
        pewter * 0.9,
        0,
    );
    for y in [0.115f32, 0.035] {
        m.cbox(
            Vec3::new(0.05, y, 0.0),
            [Vec3::X, Vec3::Y, Vec3::Z],
            Vec3::new(0.014, 0.007, 0.009),
            0.003,
            pewter * 0.9,
            0,
        );
    }
}

/// A braided rag rug on the floor (y = 0), `w` across X and `len` along Z, centered: an oval
/// of rings in mixed rag colors.
pub fn rug(k: &mut Kit, w: f32, len: f32, seed: u64) {
    let rags = [WOOLS[1], WOOLS[3], WOOLS[5], WOOLS[2], WOOLS[0], WOOLS[4]];
    let (rings, seg) = (9usize, 28usize);
    let at = |i: usize, j: usize| {
        let r = i as f32 / rings as f32;
        let a = j as f32 / seg as f32 * PI * 2.0;
        // A stadium: straight sides along Z, round ends.
        let (hx, hz) = (w * 0.5 * r, len * 0.5 * r);
        let straight = (hz - hx).max(0.0);
        let (x, z) = (a.cos() * hx, a.sin() * hx);
        let z = z + z.signum() * straight;
        let lift = 0.006 + 0.004 * (1.0 - r);
        Vec3::new(x, lift, z)
    };
    let m = k.get(Part::Plaster);
    for i in 0..rings {
        let col =
            rags[(i + seed as usize) % rags.len()] * (0.85 + 0.25 * hash01(i as i64, 4, 0, seed));
        for j in 0..seg {
            let q = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
            let shade = 0.92 + 0.08 * ((j as f32 * 1.7).sin());
            m.face(&q, Vec3::Y, Vec3::X, Vec3::Z, col * shade);
        }
    }
}

/// A straw tick (mattress) lying on y = 0 over x in ±`w`/2 and z = 0..`len`, `t` thick:
/// soft-cornered and lumpy.
pub fn straw_tick(k: &mut Kit, w: f32, len: f32, t: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x7c1c_0000);
    k.get(Part::Plaster).cbox_rough(
        Vec3::new(0.0, t * 0.5, len * 0.5),
        [Vec3::Z, Vec3::Y, Vec3::X],
        Vec3::new(len * 0.5, t * 0.5, w * 0.5),
        t * 0.42,
        TICK * rng.range(0.86, 1.02),
        0,
        0.006,
        seed,
    );
}

/// A bolster across a bed, lying on y = 0 along X, centered, `len` long and `r` round.
pub fn bolster(k: &mut Kit, len: f32, r: f32) {
    k.get(Part::Plaster).lathe_axis(
        Vec3::new(-len * 0.5, r * 0.85, 0.0),
        Vec3::X,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(r * 0.55, 0.004),
            Vec2::new(r * 0.9, 0.03),
            Vec2::new(r, 0.07),
            Vec2::new(r, len - 0.07),
            Vec2::new(r * 0.9, len - 0.03),
            Vec2::new(r * 0.55, len - 0.004),
            Vec2::new(0.0, len),
        ],
        12,
        LINEN,
        0.0,
    );
}

/// The cross-section of cloth over an edge: arc length `s` from the middle of a top `half`
/// wide to (offset out, height), rounding over the edge with radius `r`, then hanging
/// straight down and flaring a little.
fn drape(s: f32, half: f32, r: f32) -> (f32, f32, f32) {
    let (a, sg) = (s.abs(), s.signum());
    let flat = half - r;
    if a <= flat {
        (s, 0.0, 0.0)
    } else if a <= flat + r * FRAC_PI_2 {
        let t = (a - flat) / r;
        (sg * (flat + r * t.sin()), -r * (1.0 - t.cos()), 0.0)
    } else {
        let e = a - flat - r * FRAC_PI_2;
        (sg * (half + 0.08 * e), -r - e, e)
    }
}

/// A wool blanket over a bed whose top is y = 0 over x in ±`w`/2 and z = 0..`len`: flat and
/// rucked on the bed, rounding over the edges and hanging `drop` down both long sides and the
/// foot (+Z); the head edge turned back. `col` its wool, two dark stripes across near each
/// end.
pub fn blanket(k: &mut Kit, w: f32, len: f32, drop: f32, col: Vec3, seed: u64) {
    let r = 0.05;
    let ph = hash01(seed as i64, 1, 0, 0x5eed) * PI * 2.0;
    let sx = w * 0.5 - r + r * FRAC_PI_2 + (drop - r);
    let sz = len - r + r * FRAC_PI_2 + (drop - r);
    let (nu, nv) = (18usize, 22usize);
    let stripe = |v: f32| {
        let d = v.min(len - v);
        let band = |c: f32, hw: f32| (d - c).abs() < hw;
        if band(0.16, 0.03) || band(0.26, 0.015) {
            0.45
        } else {
            1.0
        }
    };
    let at = |i: usize, j: usize| -> (Vec3, Vec3) {
        let s = -sx + 2.0 * sx * i as f32 / nu as f32;
        let t = sz * j as f32 / nv as f32;
        let (x, yx, hx) = drape(s, w * 0.5, r);
        let (z, yz, hz) = drape(t, len, r);
        let hang = (hx + hz).min(drop * 1.2);
        let y = (yx + yz).max(-drop * 1.15);
        // Rucks on top, folds in the hanging cloth.
        let ruck = 0.008 * (x * 21.0 + ph).sin() * (z * 13.0 - ph).sin() * (1.0 - hang / drop);
        let fx = 0.018 * (z * 10.0 + ph).sin() * (hx / drop);
        let fz = 0.018 * (x * 12.0 - ph).sin() * (hz / drop);
        let p = Vec3::new(x + x.signum() * fx, y + ruck, z + fz);
        // Darker down the hang (the bed's shadow) and in the stripes; worn paler on top.
        let shade = stripe(z.clamp(0.0, len)) * (1.0 - 0.35 * (hang / drop).min(1.0));
        (
            p,
            col * shade * (0.95 + 0.1 * noise2(Vec2::new(x, z), 0.3, seed)),
        )
    };
    let m = k.get(Part::Plaster);
    for i in 0..nu {
        for j in 0..nv {
            let q = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
            let pts = q.map(|v| v.0);
            let cols = q.map(|v| v.1);
            let n = (pts[1] - pts[0])
                .cross(pts[3] - pts[0])
                .normalize_or(Vec3::Y);
            // Wound so the outside faces up and out.
            let mid = (pts[0] + pts[2]) * 0.5;
            let out = Vec3::new(mid.x, 0.6, mid.z - len * 0.5);
            let n = if n.dot(out) < 0.0 { -n } else { n };
            vface(m, &pts, &cols, n);
            vface(m, &pts, &cols.map(|c| c * 0.5), -n);
        }
    }
    // The head edge turned back over itself: the fold on top and its edge.
    let (turn, x, y) = (0.14, w * 0.5 + 0.01, 0.024);
    let top = [
        Vec3::new(-x, y, 0.0),
        Vec3::new(x, y, 0.0),
        Vec3::new(x, y, turn),
        Vec3::new(-x, y, turn),
    ];
    m.face(&top, Vec3::Y, Vec3::X, Vec3::Z, col * 0.82);
    let edge = [
        Vec3::new(-x, 0.0, turn),
        Vec3::new(x, 0.0, turn),
        Vec3::new(x, y, turn),
        Vec3::new(-x, y, turn),
    ];
    m.face(&edge, Vec3::Z, Vec3::X, Vec3::Y, col * 0.7);
}

/// A cloak hung by its hood from a peg at the origin against a wall (z = 0, seen from +Z):
/// gathered at the top, falling `len` and spreading to `w` at the hem in folds.
pub fn cloak(k: &mut Kit, len: f32, w: f32, col: Vec3, seed: u64) {
    let ph = hash01(seed as i64, 2, 0, 0x5eed) * PI * 2.0;
    let (nu, nv) = (10usize, 12usize);
    let at = |i: usize, j: usize| {
        let u = i as f32 / nu as f32;
        let v = j as f32 / nv as f32;
        let width = 0.12 + (w - 0.12) * smoothstep(0.0, 1.0, v);
        let x = (u - 0.5) * width;
        let hem = 0.04 * (u * 7.0 + ph).sin() * v.powi(4);
        // Lying against the wall, the folds deeper toward the hem.
        let z = 0.035 + 0.035 * (u * PI).sin() * v.sqrt() - 0.02 * v
            + 0.04 * v.sqrt() * (u * PI * 6.0 + ph).sin().abs();
        (
            Vec3::new(x, -v * len - hem, z),
            1.0 - 0.25 * (u * PI * 5.0 + ph).cos().max(0.0),
        )
    };
    let m = k.get(Part::Plaster);
    for i in 0..nu {
        for j in 0..nv {
            let q = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
            let pts = q.map(|v| v.0);
            let cols = q.map(|v| col * v.1);
            let n = (pts[1] - pts[0])
                .cross(pts[3] - pts[0])
                .normalize_or(Vec3::Z);
            let n = if n.z < 0.0 { -n } else { n };
            vface(m, &pts, &cols, n);
            vface(m, &pts, &cols.map(|c| c * 0.45), -n);
        }
    }
    // The hood, bunched over the peg.
    m.cbox_rough(
        Vec3::new(0.0, -0.06, 0.07),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(0.1, 0.09, 0.06),
        0.05,
        col * 0.9,
        0,
        0.02,
        seed ^ 7,
    );
}

/// A felt hat hung on a peg at the origin, its crown out from the wall (z = 0, seen from +Z).
pub fn hat(k: &mut Kit, r: f32, col: Vec3) {
    k.get(Part::Plaster).lathe_axis(
        Vec3::new(0.0, -0.04, 0.01),
        Vec3::Z,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(r, 0.0),
            Vec2::new(r, 0.012),
            Vec2::new(r * 0.6, 0.02),
            Vec2::new(r * 0.55, 0.1),
            Vec2::new(r * 0.4, 0.125),
            Vec2::new(0.0, 0.13),
        ],
        14,
        col,
        0.0,
    );
}

/// A pair of boots standing on y = 0 at the origin, toes toward +Z; `slumped` lays the
/// second one over on its side.
pub fn boots(k: &mut Kit, slumped: bool, seed: u64) {
    let col = LEATHER * (0.85 + 0.3 * hash01(seed as i64, 3, 0, 0x5eed));
    let boot = |k: &mut Kit| {
        let m = k.get(Part::Plaster);
        m.cbox_rough(
            Vec3::new(0.0, 0.17, -0.02),
            [Vec3::X, Vec3::Y, Vec3::Z],
            Vec3::new(0.05, 0.15, 0.06),
            0.03,
            col,
            0,
            0.008,
            seed,
        );
        m.cbox_rough(
            Vec3::new(0.0, 0.045, 0.06),
            [Vec3::X, Vec3::Y, Vec3::Z],
            Vec3::new(0.048, 0.045, 0.13),
            0.03,
            col,
            0,
            0.006,
            seed ^ 1,
        );
        m.abox(
            Vec3::new(-0.05, 0.0, -0.075),
            Vec3::new(0.05, 0.015, 0.19),
            0.004,
            2,
            col * 0.5,
        );
    };
    k.place(
        Mat4::from_rotation_translation(Quat::from_rotation_y(0.12), Vec3::new(-0.07, 0.0, 0.0)),
        boot,
    );
    let second = if slumped {
        Mat4::from_translation(Vec3::new(0.16, 0.05, 0.02))
            * Mat4::from_rotation_y(-0.5)
            * Mat4::from_rotation_z(-1.45)
    } else {
        Mat4::from_rotation_translation(Quat::from_rotation_y(-0.08), Vec3::new(0.07, 0.0, 0.01))
    };
    k.place(second, boot);
}

/// A staved wooden bucket standing on y = 0, `r` round and `h` high, with two iron hoops,
/// water in it.
pub fn bucket(k: &mut Kit, r: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0xb0c7_e700);
    let staves = 14;
    let m = k.get(Part::Timber);
    for i in 0..staves {
        let a0 = i as f32 / staves as f32 * PI * 2.0;
        let a1 = (i as f32 + 0.94) / staves as f32 * PI * 2.0;
        let col = PINE * rng.range(0.7, 0.95);
        let ring = |a: f32, rr: f32, y: f32| Vec3::new(a.cos() * rr, y, a.sin() * rr);
        let (rb, rt) = (r * 0.86, r);
        let out = [
            ring(a0, rb, 0.0),
            ring(a1, rb, 0.0),
            ring(a1, rt, h),
            ring(a0, rt, h),
        ];
        let n = Vec3::new(((a0 + a1) * 0.5).cos(), 0.12, ((a0 + a1) * 0.5).sin());
        m.face(&out, n, Vec3::Y, Vec3::X, col);
        let inn = out.map(|p| Vec3::new(p.x * 0.88, p.y, p.z * 0.88));
        m.face(&inn, -n, Vec3::Y, Vec3::X, col * 0.7);
        m.face(
            &[out[3], out[2], inn[2], inn[3]],
            Vec3::Y,
            Vec3::X,
            Vec3::Z,
            col * 1.1,
        );
    }
    k.get(Part::Plaster).lathe(
        Vec3::new(0.0, h * 0.62, 0.0),
        &[Vec2::new(0.0, 0.0), Vec2::new(r * 0.85, 0.0)],
        16,
        Vec3::new(0.08, 0.1, 0.1),
        0.0,
    );
    let iron = k.get(Part::Iron);
    for y in [h * 0.18, h * 0.8] {
        let rr = r * (0.86 + 0.14 * y / h) + 0.004;
        iron.lathe(
            Vec3::new(0.0, y, 0.0),
            &[
                Vec2::new(rr, -0.018),
                Vec2::new(rr + 0.004, -0.014),
                Vec2::new(rr + 0.004, 0.014),
                Vec2::new(rr, 0.018),
            ],
            16,
            IRON,
            0.0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_pieces_stay_in_their_boxes() {
        let mut k = Kit::new();
        limewash(&mut k, 4.0, 2.4, &[[1.0, 2.0, 0.0, 2.0]], 1);
        let lime: usize = k.triangles();
        assert!(lime > 50, "limewash {lime} triangles");
        let mut k = Kit::new();
        blanket(&mut k, 0.9, 1.6, 0.22, WOOLS[2], 4);
        straw_tick(&mut k, 0.86, 1.95, 0.2, 5);
        bolster(&mut k, 0.8, 0.07);
        // Hung from a peg a meter up.
        k.place(Mat4::from_translation(Vec3::Y), |k| {
            cloak(k, 0.9, 0.5, WOOLS[1], 6)
        });
        boots(&mut k, true, 7);
        bucket(&mut k, 0.15, 0.3, 8);
        peg_rail(&mut k, 2.0, 1.6, 0.4);
        log_pile(&mut k, 1.0, 0.9, 0.4, 10);
        bowl(&mut k, 0.08);
        tankard(&mut k);
        k.place(Mat4::from_translation(Vec3::Z), |k| rug(k, 0.8, 1.4, 11));
        joists(&mut k, 4.0, 3.0, 0.6, 0.16, 9);
        for (_, mesh) in k.finish() {
            for v in &mesh.vertices {
                let p = Vec3::from(v.position);
                assert!(p.is_finite(), "{p:?}");
                assert!(p.y > -0.5 && p.y < 2.0, "{p:?}");
                assert!(p.x.abs() < 4.5 && p.z > -0.3 && p.z < 3.2, "{p:?}");
            }
        }
        // The blanket hangs past the bed's sides and foot, no lower than its drop.
        let mut k = Kit::new();
        blanket(&mut k, 0.9, 1.6, 0.22, WOOLS[0], 1);
        let (mut lo, mut hi) = (Vec3::splat(9.0), Vec3::splat(-9.0));
        for (_, mesh) in k.finish() {
            for v in &mesh.vertices {
                lo = lo.min(Vec3::from(v.position));
                hi = hi.max(Vec3::from(v.position));
            }
        }
        assert!(lo.x < -0.45 && hi.x > 0.45 && hi.z > 1.6, "{lo:?} {hi:?}");
        assert!(lo.y > -0.22 * 1.2 && hi.y < 0.05, "{lo:?} {hi:?}");
    }
}
