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

/// An iron cauldron hanging by its bail from a hook at the origin, its bottom `drop` below,
/// `r` round.
pub fn cauldron(k: &mut Kit, r: f32, drop: f32) {
    let m = k.get(Part::Iron);
    let base = Vec3::new(0.0, -drop, 0.0);
    m.lathe(
        base,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(r * 0.55, 0.01),
            Vec2::new(r * 0.92, r * 0.3),
            Vec2::new(r, r * 0.7),
            Vec2::new(r * 0.93, r * 1.05),
            Vec2::new(r * 0.98, r * 1.1),
            Vec2::new(r * 0.9, r * 1.1),
            Vec2::new(r * 0.86, r * 1.0),
            Vec2::new(0.0, r * 0.95),
        ],
        16,
        IRON * 0.7,
        0.0,
    );
    // Three stubby legs and the bail up to the hook.
    for i in 0..3 {
        let a = i as f32 / 3.0 * PI * 2.0;
        m.cbox(
            base + Vec3::new(a.cos() * r * 0.5, -0.02, a.sin() * r * 0.5),
            [Vec3::X, Vec3::Y, Vec3::Z],
            Vec3::new(0.012, 0.03, 0.012),
            0.004,
            IRON * 0.6,
            0,
        );
    }
    let rim = base.y + r * 1.08;
    let n = 8;
    for i in 0..n {
        let a0 = i as f32 / n as f32 * PI;
        let a1 = (i + 1) as f32 / n as f32 * PI;
        let p = |a: f32| Vec3::new(-a.cos() * r * 0.95, rim + a.sin() * (-rim - 0.01), 0.0);
        let (pa, pb) = (p(a0), p(a1));
        let d = pb - pa;
        let len = d.length().max(1e-4);
        let dir = d / len;
        let side = dir.cross(Vec3::Z).normalize_or(Vec3::Y);
        m.cbox(
            (pa + pb) * 0.5,
            [dir, side, Vec3::Z],
            Vec3::new(len * 0.5 + 0.004, 0.005, 0.005),
            0.0,
            IRON,
            0,
        );
    }
}

/// A pot crane in a fireplace: an iron post on the floor at the origin, `h` high, its arm
/// swung out `reach` toward +X near the top, a chain and hook at the arm's end (returned).
pub fn crane(k: &mut Kit, h: f32, reach: f32) -> Vec3 {
    let m = k.get(Part::Iron);
    m.cbox(
        Vec3::new(0.0, h * 0.5, 0.0),
        [Vec3::Y, Vec3::X, Vec3::Z],
        Vec3::new(h * 0.5, 0.016, 0.016),
        0.004,
        IRON,
        0,
    );
    m.cbox(
        Vec3::new(reach * 0.5, h - 0.05, 0.0),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(reach * 0.5 + 0.02, 0.014, 0.012),
        0.004,
        IRON,
        0,
    );
    // The brace from the post up to the arm.
    let (a, b) = (
        Vec3::new(0.0, h * 0.55, 0.0),
        Vec3::new(reach * 0.6, h - 0.06, 0.0),
    );
    let d = b - a;
    let dir = d.normalize();
    m.cbox(
        (a + b) * 0.5,
        [dir, dir.cross(Vec3::Z).normalize(), Vec3::Z],
        Vec3::new(d.length() * 0.5, 0.01, 0.01),
        0.003,
        IRON,
        0,
    );
    // The chain's links down to the hook.
    let links = 6;
    for i in 0..links {
        let y = h - 0.08 - i as f32 * 0.045;
        let (hx, hz) = if i % 2 == 0 {
            (0.012, 0.004)
        } else {
            (0.004, 0.012)
        };
        m.cbox(
            Vec3::new(reach - 0.02, y, 0.0),
            [Vec3::X, Vec3::Y, Vec3::Z],
            Vec3::new(hx, 0.022, hz),
            0.002,
            IRON * 0.8,
            0,
        );
    }
    Vec3::new(reach - 0.02, h - 0.08 - links as f32 * 0.045, 0.0)
}

/// Fire dogs and two half-burnt logs across them, on a hearth at y = 0, centered, the logs
/// along X.
pub fn hearth_logs(k: &mut Kit, w: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0xf1de_0000);
    let m = k.get(Part::Iron);
    for x in [-w * 0.3, w * 0.3] {
        m.cbox(
            Vec3::new(x, 0.09, 0.0),
            [Vec3::Z, Vec3::Y, Vec3::X],
            Vec3::new(0.16, 0.012, 0.012),
            0.003,
            IRON * 0.7,
            0,
        );
        m.cbox(
            Vec3::new(x, 0.14, 0.15),
            [Vec3::Y, Vec3::X, Vec3::Z],
            Vec3::new(0.07, 0.014, 0.014),
            0.003,
            IRON * 0.7,
            0,
        );
    }
    let t = k.get(Part::Timber);
    for (i, z) in [-0.05f32, 0.07].into_iter().enumerate() {
        let r = rng.range(0.05, 0.065);
        let char = Vec3::new(0.09, 0.075, 0.065);
        t.lathe_axis(
            Vec3::new(-w * 0.45, 0.1 + r + i as f32 * 0.06, z),
            Vec3::new(1.0, 0.0, rng.range(-0.15, 0.15)).normalize(),
            &[
                Vec2::new(0.0, 0.0),
                Vec2::new(r * 0.8, 0.0),
                Vec2::new(r, 0.05),
                Vec2::new(r, w * 0.9 - 0.05),
                Vec2::new(r * 0.6, w * 0.9),
                Vec2::new(0.0, w * 0.9),
            ],
            7,
            char,
            rng.range(0.0, 1.0),
        );
    }
}

/// A glazed earthenware crock standing on y = 0, `r` round and `h` high.
pub fn crock(k: &mut Kit, r: f32, h: f32, col: Vec3) {
    k.get(Part::Paint).lathe(
        Vec3::ZERO,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(r * 0.8, 0.0),
            Vec2::new(r, h * 0.4),
            Vec2::new(r * 0.9, h * 0.85),
            Vec2::new(r * 0.7, h * 0.95),
            Vec2::new(r * 0.75, h),
            Vec2::new(r * 0.6, h),
            Vec2::new(0.0, h * 0.97),
        ],
        12,
        col,
        0.0,
    );
}

/// A shelf on a wall (z = 0, seen from +Z): a board from x = 0 to `len`, `depth` deep, its top
/// at `y`, on two brackets.
pub fn shelf(k: &mut Kit, len: f32, depth: f32, y: f32) {
    let m = k.get(Part::Timber);
    m.abox(
        Vec3::new(0.0, y - 0.03, 0.0),
        Vec3::new(len, y, depth),
        0.004,
        0,
        PINE * 0.8,
    );
    for x in [0.12, len - 0.12] {
        m.abox(
            Vec3::new(x - 0.02, y - 0.22, 0.0),
            Vec3::new(x + 0.02, y - 0.03, 0.03),
            0.003,
            1,
            PINE * 0.7,
        );
        m.abox(
            Vec3::new(x - 0.02, y - 0.06, 0.0),
            Vec3::new(x + 0.02, y - 0.03, depth * 0.85),
            0.003,
            2,
            PINE * 0.7,
        );
    }
}

/// A bunch of herbs hung head down from a string at the origin.
pub fn herbs(k: &mut Kit, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x4e2b_0000);
    let m = k.get(Part::Plants);
    let stalks = Vec3::new(0.42, 0.4, 0.22);
    let leaf = [
        Vec3::new(0.3, 0.36, 0.18),
        Vec3::new(0.42, 0.38, 0.2),
        Vec3::new(0.36, 0.3, 0.2),
    ][rng.range_i32(0, 3) as usize];
    m.lathe(
        Vec3::new(0.0, -0.08, 0.0),
        &[
            Vec2::new(0.012, 0.0),
            Vec2::new(0.01, 0.07),
            Vec2::new(0.0, 0.075),
        ],
        6,
        stalks,
        0.0,
    );
    let len = rng.range(0.2, 0.3);
    m.lathe(
        Vec3::new(0.0, -0.08 - len, 0.0),
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.05, 0.04),
            Vec2::new(0.06, len * 0.5),
            Vec2::new(0.02, len),
            Vec2::new(0.0, len + 0.005),
        ],
        7,
        leaf,
        rng.range(0.0, 1.0),
    );
    k.get(Part::Plaster).cbox(
        Vec3::new(0.0, -0.04, 0.0),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(0.002, 0.04, 0.002),
        0.0,
        LINEN * 0.7,
        0,
    );
}

/// A cured ham hung by its knuckle from a string at the origin.
pub fn ham(k: &mut Kit) {
    k.get(Part::Paint).lathe(
        Vec3::new(0.0, -0.55, 0.0),
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.09, 0.03),
            Vec2::new(0.12, 0.15),
            Vec2::new(0.1, 0.28),
            Vec2::new(0.05, 0.38),
            Vec2::new(0.025, 0.45),
            Vec2::new(0.02, 0.5),
            Vec2::new(0.0, 0.51),
        ],
        12,
        Vec3::new(0.34, 0.15, 0.08),
        0.0,
    );
    k.get(Part::Plaster).cbox(
        Vec3::new(0.0, -0.02, 0.0),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(0.002, 0.025, 0.002),
        0.0,
        LINEN * 0.7,
        0,
    );
}

/// A full sack standing on y = 0, `w` across and `h` high, tied at the neck.
pub fn sack(k: &mut Kit, w: f32, h: f32, seed: u64) {
    let m = k.get(Part::Plaster);
    let cloth = Vec3::new(0.72, 0.64, 0.5) * (0.9 + 0.15 * hash01(seed as i64, 5, 0, 0x5eed));
    m.lathe(
        Vec3::ZERO,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(w * 0.42, 0.01),
            Vec2::new(w * 0.5, h * 0.25),
            Vec2::new(w * 0.48, h * 0.65),
            Vec2::new(w * 0.3, h * 0.85),
            Vec2::new(w * 0.08, h * 0.9),
            Vec2::new(w * 0.07, h * 0.94),
            Vec2::new(w * 0.14, h),
            Vec2::new(0.0, h * 0.98),
        ],
        10,
        cloth,
        hash01(seed as i64, 6, 0, 0x5eed),
    );
}

/// A full sack lying on its side on y = 0, along X and centered: `len` long, `w` wide, `h`
/// high, sagging and lumpy, its tied neck at the +X end. For barricades and stacks.
pub fn sack_lying(k: &mut Kit, len: f32, w: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x5ac1_0000);
    let cloth = Vec3::new(0.6, 0.52, 0.39) * rng.range(0.8, 1.05);
    let r = w * 0.5;
    let body = len * 0.84;
    let x0 = -len * 0.5;
    // A round-ended bolster of sacking squashed to `h`: full in the middle, slumping toward
    // the tied end.
    let squash = Mat4::from_translation(Vec3::new(0.0, h * 0.5, 0.0))
        * Mat4::from_scale(Vec3::new(1.0, h / w, 1.0));
    let sag = rng.range(0.82, 0.92);
    let phase = rng.range(0.0, 1.0);
    k.place(squash, |k| {
        let m = k.get(Part::Plaster);
        m.lathe_axis(
            Vec3::new(x0, 0.0, 0.0),
            Vec3::X,
            &[
                Vec2::new(0.0, 0.0),
                Vec2::new(r * 0.62, 0.012),
                Vec2::new(r * 0.9, body * 0.07),
                Vec2::new(r, body * 0.22),
                Vec2::new(r * 0.98, body * 0.55),
                Vec2::new(r * sag, body * 0.82),
                Vec2::new(r * 0.62, body * 0.96),
                Vec2::new(r * 0.22, body),
            ],
            14,
            cloth,
            phase,
        );
        // The gathered neck and its ear past the tie.
        m.lathe_axis(
            Vec3::new(x0 + body - 0.01, 0.0, 0.0),
            Vec3::X,
            &[
                Vec2::new(r * 0.24, 0.0),
                Vec2::new(r * 0.12, (len - body) * 0.5),
                Vec2::new(r * 0.1, (len - body) * 0.55),
                Vec2::new(r * 0.22, len - body),
                Vec2::new(0.0, len - body + 0.01),
            ],
            8,
            cloth * 0.92,
            phase,
        );
    });
}

/// A frying pan hung by its handle from a peg at the origin, flat against the wall (z = 0).
pub fn pan(k: &mut Kit, r: f32) {
    let m = k.get(Part::Iron);
    m.lathe_axis(
        Vec3::new(0.0, -0.3 - r, 0.012),
        Vec3::Z,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(r * 0.85, 0.0),
            Vec2::new(r, 0.04),
            Vec2::new(r * 0.95, 0.045),
            Vec2::new(r * 0.82, 0.008),
            Vec2::new(0.0, 0.008),
        ],
        16,
        IRON * 0.6,
        0.0,
    );
    m.cbox(
        Vec3::new(0.0, -0.15, 0.03),
        [Vec3::Y, Vec3::X, Vec3::Z],
        Vec3::new(0.16, 0.014, 0.005),
        0.002,
        IRON * 0.6,
        0,
    );
}

/// The back of a fireplace on a wall (z = 0, seen from +Z): a stone panel `w` across
/// (centered) and `h` high, standing on y = 0, burnt black over the fire and browner at the
/// edges.
pub fn fireback(k: &mut Kit, w: f32, h: f32, seed: u64) {
    let m = k.get(Part::Stone);
    let (nx, ny) = (6usize, 5usize);
    for i in 0..nx {
        for j in 0..ny {
            let x0 = -w * 0.5 + w * i as f32 / nx as f32;
            let x1 = -w * 0.5 + w * (i + 1) as f32 / nx as f32;
            let y0 = h * j as f32 / ny as f32;
            let y1 = h * (j + 1) as f32 / ny as f32;
            let pts = [
                Vec3::new(x0, y0, 0.0),
                Vec3::new(x1, y0, 0.0),
                Vec3::new(x1, y1, 0.0),
                Vec3::new(x0, y1, 0.0),
            ];
            let cols = pts.map(|p| {
                let edge = (p.x.abs() / (w * 0.5)).powi(2);
                let n = noise2(Vec2::new(p.x, p.y), 0.25, seed);
                Vec3::new(0.025, 0.022, 0.02) + Vec3::new(0.16, 0.13, 0.1) * (edge * 0.6 + 0.1 * n)
            });
            vface(m, &pts, &cols, Vec3::Z);
        }
    }
}

/// One cheek of a fireplace standing on y = 0 at the origin: dressed stones in courses, `w`
/// across (x), `h` high, `d` deep (z), smoked darker on its `inner` side (+X when 1, -X
/// when -1), toward the back and up toward the lintel.
pub fn hearth_cheek(k: &mut Kit, w: f32, h: f32, d: f32, inner: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0xc4ee_0000);
    let m = k.get(Part::Stone);
    let courses = (h / 0.2).round().max(1.0) as usize;
    let ch = h / courses as f32;
    for c in 0..courses {
        // Alternate courses split front and back at different depths, as laid stone does.
        let split = if c % 2 == 0 { 0.42 } else { 0.62 };
        let cuts = [-d * 0.5, -d * 0.5 + d * split, d * 0.5];
        for (b, z) in cuts.windows(2).enumerate() {
            let y = (c as f32 + 0.5) * ch;
            let zc = (z[0] + z[1]) * 0.5;
            let base = Vec3::new(0.56, 0.53, 0.48) * rng.range(0.82, 1.08);
            let soot = (0.35 + 0.45 * (zc / d + 0.5) + 0.3 * (y / h)).min(1.0);
            let soot = if b == 0 { soot * 0.55 } else { soot };
            let col = base * (1.0 - 0.8 * soot) + Vec3::splat(0.03) * soot;
            m.cbox_rough(
                Vec3::new(inner * rng.range(-0.004, 0.004), y, zc),
                [Vec3::X, Vec3::Y, Vec3::Z],
                Vec3::new(w * 0.5, ch * 0.5 - 0.006, (z[1] - z[0]) * 0.5 - 0.006),
                0.015,
                col,
                0,
                0.006,
                seed ^ (c * 2 + b) as u64,
            );
        }
    }
}

/// A drying rack hung from a ceiling (y = 0): a pole along X from 0 to `len`, `drop` below,
/// on two iron straps; returns the hook points along it (about every 0.3 m).
pub fn rack(k: &mut Kit, len: f32, drop: f32) -> Vec<Vec3> {
    k.get(Part::Timber).lathe_axis(
        Vec3::new(0.0, -drop, 0.0),
        Vec3::X,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.028, 0.0),
            Vec2::new(0.03, len * 0.5),
            Vec2::new(0.028, len),
            Vec2::new(0.0, len),
        ],
        7,
        SMOKED_OAK,
        0.0,
    );
    let m = k.get(Part::Iron);
    for x in [len * 0.12, len * 0.88] {
        m.cbox(
            Vec3::new(x, -drop * 0.5, 0.0),
            [Vec3::Y, Vec3::X, Vec3::Z],
            Vec3::new(drop * 0.5, 0.006, 0.018),
            0.002,
            IRON,
            0,
        );
    }
    let n = (len / 0.3).floor().max(1.0) as usize;
    (0..n)
        .map(|i| Vec3::new((i as f32 + 0.5) * len / n as f32, -drop - 0.03, 0.0))
        .collect()
}

/// A bread board on a table (y = 0): a worn oak board along X with a round loaf, a heel cut
/// off it, and a knife.
pub fn bread_board(k: &mut Kit, seed: u64) {
    let tilt = hash01(seed as i64, 7, 0, 0xb4ed) * 0.04;
    let t = k.get(Part::Timber);
    t.abox(
        Vec3::new(-0.2, 0.0, -0.13),
        Vec3::new(0.2, 0.025, 0.13),
        0.006,
        0,
        PINE * 0.9,
    );
    let crust = Vec3::new(0.62, 0.4, 0.2);
    k.get(Part::Paint).lathe(
        Vec3::new(-0.04, 0.025, tilt),
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.095, 0.0),
            Vec2::new(0.11, 0.03),
            Vec2::new(0.1, 0.07),
            Vec2::new(0.06, 0.1),
            Vec2::new(0.0, 0.105),
        ],
        14,
        crust,
        0.0,
    );
    k.get(Part::Paint).cbox(
        Vec3::new(0.12, 0.045, 0.02),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(0.015, 0.02, 0.05),
        0.008,
        Vec3::new(0.86, 0.78, 0.6),
        0,
    );
    let m = k.get(Part::Iron);
    m.cbox(
        Vec3::new(0.06, 0.029, -0.08),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(0.08, 0.002, 0.012),
        0.001,
        Vec3::splat(0.55),
        0,
    );
    k.get(Part::Timber).cbox(
        Vec3::new(0.18, 0.032, -0.08),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(0.05, 0.007, 0.01),
        0.004,
        LEATHER * 1.5,
        0,
    );
}

/// A garland of dried hops along X from the origin to `len`, hung from nails every `every`
/// and sagging `sag` between them: the bine's string, leaves and clusters of pale cones.
pub fn hops(k: &mut Kit, len: f32, every: f32, sag: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x4095_0000);
    let spans = (len / every).round().max(1.0) as usize;
    let span = len / spans as f32;
    let at = |x: f32| {
        let u = (x / span).fract();
        Vec3::new(x, -sag * 4.0 * u * (1.0 - u), 0.0)
    };
    let n = (len / 0.05) as usize;
    let string = Vec3::new(0.38, 0.33, 0.2);
    for i in 0..n {
        let (a, b) = (at(i as f32 * 0.05), at((i + 1) as f32 * 0.05));
        let d = b - a;
        let l = d.length().max(1e-4);
        let dir = d / l;
        k.get(Part::Plants).cbox(
            (a + b) * 0.5,
            [dir, dir.cross(Vec3::Z).normalize_or(Vec3::Y), Vec3::Z],
            Vec3::new(l * 0.5 + 0.004, 0.006, 0.006),
            0.0,
            string,
            0,
        );
    }
    let mut x = 0.04;
    while x < len - 0.04 {
        let p = at(x) + Vec3::new(0.0, -0.02, rng.range(-0.04, 0.04));
        let green = Vec3::new(
            rng.range(0.5, 0.62),
            rng.range(0.52, 0.6),
            rng.range(0.24, 0.32),
        );
        // A cluster: two or three cones, pointed down, and a leaf.
        let cones = 2 + rng.range_i32(0, 2) as usize;
        for c in 0..cones {
            let off = Vec3::new(
                rng.range(-0.03, 0.03),
                -0.02 - 0.03 * c as f32,
                rng.range(-0.03, 0.03),
            );
            let r = rng.range(0.016, 0.022);
            k.get(Part::Plants).lathe(
                p + off - Vec3::Y * r * 2.6,
                &[
                    Vec2::new(0.0, 0.0),
                    Vec2::new(r * 0.7, r * 0.6),
                    Vec2::new(r, r * 1.5),
                    Vec2::new(r * 0.8, r * 2.3),
                    Vec2::new(0.0, r * 2.6),
                ],
                6,
                green * rng.range(0.9, 1.1),
                rng.range(0.0, 1.0),
            );
        }
        let leaf = Vec3::new(0.36, 0.38, 0.2) * rng.range(0.8, 1.05);
        let lp = p + Vec3::new(rng.range(-0.04, 0.04), -0.03, 0.0);
        let tilt = rng.range(-0.6, 0.6);
        let (u, v) = (
            Vec3::new(tilt.cos(), tilt.sin(), 0.3).normalize() * 0.05,
            Vec3::new(0.0, -0.6, 1.0).normalize() * 0.04,
        );
        let pts = [lp, lp + u + v, lp + u * 1.6, lp + u - v];
        let n = u.cross(v).normalize_or(Vec3::Z);
        vface(k.get(Part::Plants), &pts, &[leaf; 4], n);
        vface(
            k.get(Part::Plants),
            &[pts[0], pts[3], pts[2], pts[1]],
            &[leaf * 0.8; 4],
            -n,
        );
        x += rng.range(0.07, 0.11);
    }
    // The nails.
    for i in 0..=spans {
        k.get(Part::Iron).cbox(
            Vec3::new(i as f32 * span, 0.0, 0.0),
            [Vec3::X, Vec3::Y, Vec3::Z],
            Vec3::new(0.006, 0.02, 0.006),
            0.0,
            IRON * 0.6,
            0,
        );
    }
}

/// A pewter plate standing on y = 0 on its rim, leant back against a wall at z = 0 (seen from
/// +Z), `r` round.
pub fn plate(k: &mut Kit, r: f32) {
    let lean = 0.22f32;
    let axis = Vec3::new(0.0, lean.sin(), lean.cos());
    k.get(Part::Iron).lathe_axis(
        Vec3::new(0.0, r * lean.cos(), r * lean.sin() + 0.012),
        axis,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(r * 0.6, 0.0),
            Vec2::new(r * 0.68, 0.012),
            Vec2::new(r, 0.016),
            Vec2::new(r, 0.022),
            Vec2::new(r * 0.66, 0.018),
            Vec2::new(0.0, 0.006),
        ],
        18,
        Vec3::new(0.6, 0.6, 0.58),
        0.0,
    );
}

/// An iron pricket candlestick on y = 0 with a half-burnt tallow candle.
pub fn candlestick(k: &mut Kit, seed: u64) {
    let h = 0.08 + 0.06 * hash01(seed as i64, 3, 0, 0xca4d);
    k.get(Part::Iron).lathe(
        Vec3::ZERO,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.05, 0.0),
            Vec2::new(0.05, 0.01),
            Vec2::new(0.012, 0.025),
            Vec2::new(0.01, 0.12),
            Vec2::new(0.035, 0.13),
            Vec2::new(0.035, 0.14),
            Vec2::new(0.0, 0.14),
        ],
        10,
        IRON * 0.7,
        0.0,
    );
    k.get(Part::Plaster).lathe(
        Vec3::new(0.0, 0.14, 0.0),
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.016, 0.0),
            Vec2::new(0.015, h),
            Vec2::new(0.008, h + 0.006),
            Vec2::new(0.0, h + 0.004),
        ],
        8,
        Vec3::new(0.86, 0.8, 0.64),
        0.0,
    );
}

/// A stair's handrail on its open side, in the stair's frame: `steps` treads `going` deep along
/// +X, each `rise` higher than the last (the first tread's top at `rise`), the rail `h` over the
/// treads' noses, on a balustre at every other tread and a newel at the foot and the head.
pub fn stair_rail(k: &mut Kit, steps: usize, going: f32, rise: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x57a1_0000);
    let m = k.get(Part::Timber);
    let line = |x: f32| x / going * rise + h;
    let run = steps as f32 * going;
    let (a, b) = (
        Vec3::new(0.0, line(0.0) + 0.1, 0.0),
        Vec3::new(run, line(run), 0.0),
    );
    let d = b - a;
    let dir = d.normalize();
    m.cbox(
        (a + b) * 0.5,
        [dir, dir.cross(Vec3::Z).normalize(), Vec3::Z],
        Vec3::new(d.length() * 0.5, 0.03, 0.035),
        0.012,
        SMOKED_OAK * 1.1,
        0,
    );
    for i in (1..steps.saturating_sub(1)).step_by(2) {
        let x = (i as f32 + 0.5) * going;
        let top = rise * (i + 1) as f32;
        let y1 = line(x) - 0.02;
        m.lathe(
            Vec3::new(x, top, 0.0),
            &[
                Vec2::new(0.0, 0.0),
                Vec2::new(0.022, 0.0),
                Vec2::new(0.022, 0.06),
                Vec2::new(0.016, 0.1),
                Vec2::new(0.02, (y1 - top) * 0.5),
                Vec2::new(0.015, y1 - top - 0.06),
                Vec2::new(0.02, y1 - top),
                Vec2::new(0.0, y1 - top),
            ],
            6,
            SMOKED_OAK * rng.range(0.95, 1.15),
            rng.range(0.0, 1.0),
        );
    }
    for (x, foot) in [(0.04f32, 0.0f32), (run - 0.04, rise * steps as f32)] {
        let top = line(x) + 0.16;
        m.abox(
            Vec3::new(x - 0.05, foot, -0.05),
            Vec3::new(x + 0.05, top, 0.05),
            0.008,
            1,
            SMOKED_OAK,
        );
        m.abox(
            Vec3::new(x - 0.065, top, -0.065),
            Vec3::new(x + 0.065, top + 0.04, 0.065),
            0.01,
            0,
            SMOKED_OAK * 0.9,
        );
    }
}

/// A wheel of hard cheese lying on y = 0, `r` round and `h` high: a waxed rind, its edge
/// rounded; `cut` takes a wedge out of it toward +X (seen as the pale paste).
pub fn cheese(k: &mut Kit, r: f32, h: f32, cut: bool) {
    let rind = Vec3::new(0.78, 0.55, 0.18);
    let profile = [
        Vec2::new(0.0, 0.0),
        Vec2::new(r * 0.9, 0.0),
        Vec2::new(r, h * 0.2),
        Vec2::new(r, h * 0.8),
        Vec2::new(r * 0.9, h),
        Vec2::new(0.0, h),
    ];
    if !cut {
        k.get(Part::Paint)
            .lathe(Vec3::ZERO, &profile, 18, rind, 0.0);
        return;
    }
    // The wheel less a wedge: fans of its profile from the cut's two faces round.
    let paste = Vec3::new(0.93, 0.84, 0.55);
    let (a0, a1) = (0.5f32, 2.0 * PI - 0.5);
    let n = 16;
    let m = k.get(Part::Paint);
    let at = |a: f32, p: Vec2| Vec3::new(a.cos() * p.x, p.y, a.sin() * p.x);
    for i in 0..n {
        let (a, b) = (
            a0 + (a1 - a0) * i as f32 / n as f32,
            a0 + (a1 - a0) * (i + 1) as f32 / n as f32,
        );
        for w in profile.windows(2) {
            let q = [at(a, w[0]), at(b, w[0]), at(b, w[1]), at(a, w[1])];
            let mid = (a + b) * 0.5;
            let nrm =
                (q[1] - q[0])
                    .cross(q[3] - q[0])
                    .normalize_or(Vec3::new(mid.cos(), 0.0, mid.sin()));
            let nrm = if nrm.dot(Vec3::new(mid.cos(), 0.5, mid.sin())) < 0.0 {
                -nrm
            } else {
                nrm
            };
            vface(m, &q, &[rind; 4], nrm);
        }
    }
    for (a, side) in [(a0, -1.0f32), (a1, 1.0)] {
        let pts: Vec<Vec3> = profile.iter().map(|&p| at(a, p)).collect();
        let nrm = Vec3::new(-a.sin(), 0.0, a.cos()) * side;
        let pts = if side < 0.0 {
            pts.into_iter().rev().collect::<Vec<_>>()
        } else {
            pts
        };
        let cols = vec![paste; pts.len()];
        vface(m, &pts, &cols, nrm);
    }
}

/// A heap of coal on y = 0, `w` across (x), `d` deep (z) and `h` high: a mound of slack
/// under lumps, glinting a little.
pub fn coal_heap(k: &mut Kit, w: f32, d: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0xc0a1_0000);
    let coal = Vec3::new(0.05, 0.048, 0.045);
    let m = k.get(Part::Stone);
    // The mound: rings of rough boxes, smaller toward the top.
    let rings = 5;
    for r in 0..rings {
        let t = r as f32 / rings as f32;
        let (rx, rz) = (w * 0.5 * (1.0 - t), d * 0.5 * (1.0 - t));
        let y = h * (1.0 - (1.0 - t).powi(2)) * 0.9;
        m.cbox_rough(
            Vec3::new(0.0, y * 0.5, 0.0),
            [Vec3::X, Vec3::Y, Vec3::Z],
            Vec3::new(rx, y * 0.5 + 0.03, rz),
            rx.min(rz) * 0.6,
            coal * rng.range(0.8, 1.2),
            0,
            0.04,
            seed ^ r as u64,
        );
    }
    for i in 0..60 {
        let a = rng.range(0.0, 2.0 * PI);
        let u = rng.range(0.0, 1.0f32).sqrt();
        let (x, z) = (a.cos() * u * w * 0.5, a.sin() * u * d * 0.5);
        let y = h * (1.0 - u * u) * 0.85;
        let s = rng.range(0.03, 0.07);
        m.cbox_rough(
            Vec3::new(x, y + s * 0.5, z),
            [Vec3::X, Vec3::Y, Vec3::Z],
            Vec3::splat(s),
            s * 0.3,
            coal * rng.range(0.9, 2.2),
            0,
            s * 0.35,
            seed ^ (100 + i),
        );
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

/// A ring of `segs` short straight bars round `c` in the plane of `u` and `v` (unit and
/// square to each other), `r` to the wire's middle, `wire` thick across the ring and `band`
/// along its axis: a forged hoop, solid from any side.
#[allow(clippy::too_many_arguments)]
fn hoop(m: &mut Mb, c: Vec3, u: Vec3, v: Vec3, r: f32, wire: f32, band: f32, segs: u32, col: Vec3) {
    let at = |i: u32| {
        let a = i as f32 / segs as f32 * 2.0 * PI;
        c + (u * a.cos() + v * a.sin()) * r
    };
    for i in 0..segs {
        let (p0, p1) = (at(i), at(i + 1));
        let mid = (p0 + p1) * 0.5;
        let t = (p1 - p0).normalize_or(u);
        let n = (mid - c).normalize_or(v);
        let b = t.cross(n);
        m.cbox(
            mid,
            [t, n, b],
            Vec3::new(p0.distance(p1) * 0.5 + wire * 0.35, wire * 0.5, band * 0.5),
            0.0,
            col,
            0,
        );
    }
}

/// One oval chain link round `c`, its long axis along `t` and its loop in the plane of `t` and
/// `n` (unit and square to each other), `len` long outside and `w` wide, of `wire` round iron.
#[allow(clippy::too_many_arguments)]
fn link(m: &mut Mb, c: Vec3, t: Vec3, n: Vec3, len: f32, w: f32, wire: f32, col: Vec3) {
    let b = t.cross(n);
    let h = wire * 0.5;
    for s in [-1.0f32, 1.0] {
        m.cbox(
            c + n * s * (w * 0.5 - h),
            [t, n, b],
            Vec3::new(len * 0.5 - wire, h, h),
            h * 0.6,
            col,
            0,
        );
        m.cbox(
            c + t * s * (len * 0.5 - h),
            [n, t, b],
            Vec3::new(w * 0.5, h, h),
            h * 0.6,
            col,
            0,
        );
    }
}

/// Shackles on a wall (its face the plane z = 0, seen from +Z): an iron plate and eye at x = 0,
/// `ring_h` up, a ring hanging from the eye, and a chain from the ring down to the floor
/// (y = 0) and out across it to a pair of open cuffs about `reach` from the wall.
pub fn shackles(k: &mut Kit, ring_h: f32, reach: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x5ac1_0000);
    let iron = IRON * 0.55;
    let m = k.get(Part::Iron);
    // The plate leaded into the stone and its eye.
    m.cbox_rough(
        Vec3::new(0.0, ring_h + 0.05, 0.005),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(0.04, 0.06, 0.005),
        0.004,
        iron * 0.8,
        0,
        0.002,
        seed,
    );
    m.cbox(
        Vec3::new(0.0, ring_h + 0.05, 0.02),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(0.007, 0.012, 0.012),
        0.003,
        iron,
        0,
    );
    // The ring through the eye, hanging square to the wall.
    let rr = 0.045;
    let ring_c = Vec3::new(0.0, ring_h + 0.05 - rr + 0.006, 0.03);
    hoop(m, ring_c, Vec3::Y, Vec3::Z, rr, 0.01, 0.01, 14, iron);
    // The chain: a curve from the ring's foot down the wall to the floor and out to the cuffs.
    let start = ring_c - Vec3::Y * (rr + 0.012);
    let end = Vec3::new(rng.range(-0.18, 0.18), 0.008, reach);
    let bend = Vec3::new(end.x * 0.2, 0.008, 0.06);
    let curve = |s: f32| {
        let a = start.lerp(bend, s);
        let b = bend.lerp(end, s);
        a.lerp(b, s)
    };
    let (len, w, wire) = (0.055, 0.034, 0.008);
    let pitch = len - 2.0 * wire;
    let mut pts = vec![start];
    let mut walked = 0.0;
    let mut prev = start;
    for i in 1..=400 {
        let p = curve(i as f32 / 400.0);
        walked += p.distance(prev);
        prev = p;
        if walked >= pitch {
            pts.push(p);
            walked = 0.0;
        }
    }
    for (i, pair) in pts.windows(2).enumerate() {
        let t = (pair[1] - pair[0]).normalize_or(Vec3::Z);
        let side = t.cross(Vec3::X).normalize_or(Vec3::Y);
        let twist = rng.range(-0.25, 0.25) + if i % 2 == 0 { 0.0 } else { FRAC_PI_2 };
        let n = side * twist.cos() + t.cross(side) * twist.sin();
        let mut c = (pair[0] + pair[1]) * 0.5;
        // Links lying on the floor rest on it.
        c.y = c.y.max(w * 0.5 * n.y.abs() + wire * 0.5);
        link(m, c, t, n, len, w, wire, iron * rng.range(0.85, 1.15));
    }
    // The cuffs: two hinged bands, one flat on the floor, one fallen half across it.
    let last = *pts.last().unwrap_or(&end);
    let dir = (end - bend).normalize_or(Vec3::Z);
    let across = Vec3::Y.cross(dir).normalize_or(Vec3::X);
    let (cr, band) = (0.048, 0.03);
    let c0 = last + dir * (cr + 0.01) + Vec3::Y * (band * 0.5 - 0.008);
    hoop(m, c0, dir, across, cr, 0.009, band, 16, iron * 0.9);
    let tilt = rng.range(0.35, 0.6);
    let up = Vec3::Y * tilt.cos() + across * tilt.sin();
    let c1 = c0 + dir * (cr * 1.4) + across * (cr * 0.8) + Vec3::Y * 0.022;
    hoop(
        m,
        c1,
        dir,
        up.cross(dir).normalize_or(across),
        cr,
        0.009,
        band,
        16,
        iron * 0.95,
    );
    // The short chain between them and their hinge knuckles.
    link(
        m,
        (c0 + c1) * 0.5,
        (c1 - c0).normalize_or(dir),
        Vec3::Y,
        0.06,
        0.03,
        wire,
        iron,
    );
    for c in [c0, c1] {
        m.cbox(
            c - dir * cr,
            [Vec3::X, Vec3::Y, Vec3::Z],
            Vec3::splat(0.012),
            0.004,
            iron * 0.8,
            0,
        );
    }
}

/// Loose straw strewn over a floor (y = 0) across x in ±`w`/2 and z in ±`d`/2: `n` stalks,
/// most in a few trodden heaps, the rest scattered and thinning toward the edges. Fresh
/// gold mixed with old grey-brown straw.
pub fn straw_litter(k: &mut Kit, w: f32, d: f32, n: usize, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x57a3_0000);
    let fresh = Vec3::new(0.76, 0.63, 0.36);
    let old = Vec3::new(0.44, 0.38, 0.27);
    let m = k.get(Part::Plaster);
    let heaps: Vec<(Vec2, Vec2)> = (0..((w * d * 1.2) as usize).clamp(2, 6))
        .map(|_| {
            (
                Vec2::new(rng.range(-0.3, 0.3) * w, rng.range(-0.3, 0.3) * d),
                Vec2::new(rng.range(0.18, 0.35), rng.range(0.15, 0.3)),
            )
        })
        .collect();
    for i in 0..n {
        // Two in three in a heap, piled toward its middle; the rest anywhere, fewer at the edges.
        let (x, z, y) = if i % 3 != 0 {
            let (c, r) = heaps[i % heaps.len()];
            let a = rng.range(0.0, 2.0 * PI);
            let u = rng.range(0.0, 1.0f32).powf(0.7);
            let p = c + Vec2::new(a.cos() * r.x, a.sin() * r.y) * u;
            (p.x, p.y, (1.0 - u * u) * rng.range(0.005, 0.045))
        } else {
            let a = rng.range(0.0, 2.0 * PI);
            let u = rng.range(0.0, 1.0f32).sqrt();
            (a.cos() * u * w * 0.5, a.sin() * u * d * 0.5, 0.0)
        };
        let (x, z) = (x.clamp(-w * 0.5, w * 0.5), z.clamp(-d * 0.5, d * 0.5));
        let yaw = rng.range(0.0, PI);
        let pitch = rng.range(-0.18, 0.18) * if y > 0.0 { 1.6 } else { 0.4 };
        let t = Vec3::new(
            yaw.cos() * pitch.cos(),
            pitch.sin(),
            -yaw.sin() * pitch.cos(),
        );
        let side = Vec3::Y.cross(t).normalize_or(Vec3::X);
        let up = t.cross(side);
        let l = rng.range(0.08, 0.26);
        let col = fresh.lerp(old, rng.range(0.0, 1.0f32).powi(2)) * rng.range(0.8, 1.1);
        m.cbox(
            Vec3::new(x, y + 0.002 + (l * 0.5 * pitch.sin()).abs(), z),
            [t, side, up],
            Vec3::new(l * 0.5, 0.0024, 0.0013),
            0.0,
            col,
            0,
        );
    }
}

/// Tally marks scratched into a wall (its face the plane z = 0, seen from +Z) by someone
/// counting days: `n` strokes in fives (four down and one struck across), six fives to a row,
/// the rows going down from y = 0, starting at x = 0, `col` the scratched face (pale on stone,
/// grey through limewash).
pub fn tally(k: &mut Kit, n: usize, col: Vec3, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x7a11_0000);
    let m = k.get(Part::Plaster);
    let (sh, gap, group_w, row_h) = (0.075f32, 0.016f32, 0.1f32, 0.11f32);
    let stroke = |m: &mut Mb, a: Vec3, b: Vec3, col: Vec3| {
        let t = (b - a).normalize_or(Vec3::Y);
        let side = Vec3::Z.cross(t);
        m.cbox(
            (a + b) * 0.5 + Vec3::Z * 0.0015,
            [t, side, Vec3::Z],
            Vec3::new(a.distance(b) * 0.5, 0.0022, 0.0015),
            0.0,
            col,
            0,
        );
    };
    for i in 0..n {
        let (g, j) = (i / 5, i % 5);
        let ox = (g % 6) as f32 * group_w;
        let oy = -((g / 6) as f32) * row_h;
        let col = col * rng.range(0.8, 1.2);
        if j < 4 {
            let x = ox + j as f32 * gap + rng.range(-0.003, 0.003);
            let lean = rng.range(-0.008, 0.008);
            let a = Vec3::new(x + lean, oy - sh * rng.range(0.9, 1.05), 0.0);
            let b = Vec3::new(x - lean, oy - rng.range(-0.004, 0.006), 0.0);
            stroke(m, a, b, col);
        } else {
            let a = Vec3::new(ox - 0.01, oy - sh * rng.range(0.7, 0.85), 0.0);
            let b = Vec3::new(ox + 3.0 * gap + 0.01, oy - sh * rng.range(0.15, 0.3), 0.0);
            stroke(m, a, b, col);
        }
    }
}

/// A ledger lying open on y = 0, its spine along Z through the origin: leather boards, a
/// thick block of pages each side bowing up to the spine, a few lines of ink on them and a
/// quill across the right-hand page.
pub fn ledger(k: &mut Kit, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x1ed6_0000);
    let (w, d) = (0.15f32, 0.22f32);
    let leather = Vec3::new(0.3, 0.16, 0.09) * rng.range(0.85, 1.1);
    let paper = Vec3::new(0.84, 0.79, 0.66);
    let ink = Vec3::new(0.12, 0.1, 0.09);
    let a = 0.06f32;
    let lift = Vec3::Y * (w * a.sin());
    for s in [-1.0f32, 1.0] {
        // Outward from the spine, falling a little to the page's outer edge.
        let t = Vec3::new(s * a.cos(), -a.sin(), 0.0);
        let up = Vec3::new(s * a.sin(), a.cos(), 0.0);
        k.get(Part::Timber).cbox(
            lift + t * (w * 0.5 + 0.004) + up * 0.003,
            [t, up, Vec3::Z],
            Vec3::new(w * 0.5 + 0.006, 0.003, d * 0.5 + 0.006),
            0.002,
            leather,
            0,
        );
        let pages = lift + t * (w * 0.5) + up * 0.016;
        k.get(Part::Plaster).cbox(
            pages,
            [t, up, Vec3::Z],
            Vec3::new(w * 0.5 - 0.004, 0.011, d * 0.5 - 0.004),
            0.006,
            paper * rng.range(0.92, 1.0),
            0,
        );
        // Lines of entries: thin dark strokes on the page.
        let top = pages + up * 0.0115;
        for row in 0..9 {
            let z = -d * 0.5 + 0.03 + row as f32 * 0.018;
            let l = rng.range(0.05, w - 0.04);
            let x0 = 0.015 + rng.range(0.0, 0.01);
            k.get(Part::Plaster).cbox(
                top + t * (x0 + l * 0.5) + Vec3::Z * z,
                [t, up, Vec3::Z],
                Vec3::new(l * 0.5, 0.0004, 0.0012),
                0.0,
                ink,
                0,
            );
        }
    }
    // The quill.
    let a = rng.range(-0.5, -0.2);
    let q = Vec3::new(a.sin(), 0.0, a.cos());
    k.get(Part::Plaster).cbox(
        Vec3::new(w * 0.6, 0.036, 0.0),
        [q, Vec3::Y, Vec3::Y.cross(q)],
        Vec3::new(0.1, 0.0015, 0.0025),
        0.0,
        Vec3::new(0.82, 0.8, 0.76),
        0,
    );
    k.get(Part::Plaster).cbox(
        Vec3::new(w * 0.6, 0.037, 0.0) + q * 0.03,
        [q, Vec3::Y, Vec3::Y.cross(q)],
        Vec3::new(0.065, 0.001, 0.012),
        0.0,
        Vec3::new(0.78, 0.76, 0.72),
        0,
    );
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
        k.place(Mat4::from_translation(Vec3::Y), |k| {
            let hook = crane(k, 0.9, 0.5);
            k.place(Mat4::from_translation(hook), |k| cauldron(k, 0.16, 0.4));
            herbs(k, 1);
            ham(k);
            pan(k, 0.12);
        });
        hearth_logs(&mut k, 0.8, 12);
        crock(&mut k, 0.08, 0.2, Vec3::ONE);
        shelf(&mut k, 1.0, 0.25, 1.5);
        sack(&mut k, 0.45, 0.7, 13);
        sack_lying(&mut k, 0.8, 0.46, 0.3, 17);
        k.place(Mat4::from_translation(Vec3::Y), |k| {
            for hook in rack(k, 2.0, 0.3) {
                k.place(Mat4::from_translation(hook), |k| herbs(k, 2));
            }
        });
        fireback(&mut k, 0.9, 1.1, 14);
        k.place(Mat4::from_translation(Vec3::Z * 0.5), |k| {
            hearth_cheek(k, 0.25, 1.1, 0.8, 1.0, 16)
        });
        bread_board(&mut k, 15);
        cheese(&mut k, 0.2, 0.12, false);
        cheese(&mut k, 0.2, 0.12, true);
        k.place(Mat4::from_translation(Vec3::Z), |k| {
            coal_heap(k, 2.0, 1.6, 0.8, 20)
        });
        k.place(Mat4::from_translation(Vec3::Y), |k| {
            hops(k, 2.0, 0.7, 0.2, 17)
        });
        plate(&mut k, 0.13);
        candlestick(&mut k, 18);
        stair_rail(&mut k, 3, 0.27, 0.2, 0.9, 19);
        k.place(Mat4::from_translation(Vec3::Z), |k| rug(k, 0.8, 1.4, 11));
        joists(&mut k, 4.0, 3.0, 0.6, 0.16, 9);
        k.place(Mat4::from_translation(Vec3::new(-1.0, 0.0, 0.3)), |k| {
            shackles(k, 1.2, 0.8, 21)
        });
        k.place(Mat4::from_translation(Vec3::new(0.0, 0.0, 1.5)), |k| {
            straw_litter(k, 2.0, 2.4, 600, 22)
        });
        k.place(Mat4::from_translation(Vec3::Y * 1.5), |k| {
            tally(k, 47, Vec3::splat(0.6), 23)
        });
        ledger(&mut k, 24);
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
