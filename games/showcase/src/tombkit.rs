//! The dead laid out in a grave chamber, for games' barrows and crypts: a stone bier with a
//! moulded plinth, panelled sides carved with sun discs and an overhanging top; a body under
//! its linen shroud (the feet standing up the cloth, the knees, the hands folded on the chest,
//! the face on a stone pillow); and a sword laid on the body, resting on the hands.
//!
//! Pieces go into an [`outbuilding::Kit`](crate::outbuilding::Kit) like the room and den
//! pieces, each in its own frame: a bier stands on y = 0, a shroud lies on y = 0 (the bier's
//! top) with the head toward +Z. The game keeps its colliders.

use std::f32::consts::TAU;

use engine::core::math::Rng;
use engine::prelude::*;
use engine::render::Vertex;

use crate::outbuilding::Kit;
use crate::village::Part;

/// Grave linen: unbleached, greyed by the years in the dark.
const LINEN: Vec3 = Vec3::new(0.7, 0.67, 0.59);
/// Linen far older, yellowed and brown in its folds.
const LINEN_OLD: Vec3 = Vec3::new(0.55, 0.5, 0.41);
/// The dust that settles in the folds.
const DUST: Vec3 = Vec3::new(0.36, 0.34, 0.3);
/// The bier's dressed stone.
const BIER: Vec3 = Vec3::new(0.6, 0.58, 0.54);
/// Old steel, dulled and spotted.
const STEEL: Vec3 = Vec3::new(0.8, 0.79, 0.76);
/// A grip's leather, black with age.
const GRIP: Vec3 = Vec3::new(0.16, 0.12, 0.09);

/// The body's long parts as keyed cross sections from the feet (t = 0) to the crown (t = 1):
/// `[t, middle x, half width, top]` on a body 1.8 m long (the legs and arms on both sides).
const LEG: [[f32; 4]; 9] = [
    [0.0, 0.1, 0.05, 0.02],
    [0.025, 0.1, 0.06, 0.15],
    [0.06, 0.1, 0.065, 0.13],
    [0.11, 0.095, 0.06, 0.085],
    [0.2, 0.095, 0.065, 0.095],
    [0.3, 0.095, 0.07, 0.115],
    [0.38, 0.1, 0.08, 0.11],
    [0.5, 0.11, 0.1, 0.14],
    [0.53, 0.1, 0.08, 0.13],
];
const TORSO: [[f32; 4]; 7] = [
    [0.46, 0.0, 0.17, 0.12],
    [0.54, 0.0, 0.19, 0.15],
    [0.64, 0.0, 0.19, 0.16],
    [0.74, 0.0, 0.2, 0.18],
    [0.79, 0.0, 0.23, 0.16],
    [0.83, 0.0, 0.16, 0.12],
    [0.85, 0.0, 0.07, 0.1],
];
const ARM: [[f32; 4]; 5] = [
    [0.54, 0.215, 0.04, 0.08],
    [0.6, 0.22, 0.05, 0.11],
    [0.72, 0.215, 0.055, 0.12],
    [0.8, 0.19, 0.06, 0.13],
    [0.82, 0.17, 0.05, 0.1],
];
const NECK: [[f32; 4]; 2] = [[0.83, 0.0, 0.065, 0.12], [0.87, 0.0, 0.065, 0.125]];
/// Rounded swellings: `[x, t, half width, half length, height, over, sharpness]` (the folded
/// hands, the head on its pillow, the nose and the chin).
const LUMPS: [[f32; 7]; 5] = [
    [-0.05, 0.665, 0.08, 0.06, 0.2, 0.0, 0.5],
    [0.05, 0.675, 0.08, 0.06, 0.205, 0.0, 0.5],
    [0.0, 0.925, 0.095, 0.115, 0.15, 0.05, 0.5],
    [0.0, 0.93, 0.028, 0.04, 0.175, 0.05, 0.7],
    [0.0, 0.895, 0.05, 0.03, 0.155, 0.05, 0.6],
];

/// A keyed cross section at `t` (eased between its keys), or none outside them.
fn keyed(keys: &[[f32; 4]], t: f32) -> Option<(f32, f32, f32)> {
    let (first, last) = (keys.first()?, keys.last()?);
    if t <= first[0] || t >= last[0] {
        return None;
    }
    let i = keys.windows(2).position(|w| t <= w[1][0])?;
    let (a, b) = (keys[i], keys[i + 1]);
    let f = (t - a[0]) / (b[0] - a[0]);
    let f = f * f * (3.0 - 2.0 * f);
    let l = |j: usize| a[j] + (b[j] - a[j]) * f;
    Some((l(1), l(2), l(3)))
}

/// A rounded ridge `top` high and `hw` either side of `cx`, at `x`.
fn lobe(x: f32, cx: f32, hw: f32, top: f32) -> f32 {
    let q = ((x - cx) / hw).powi(2);
    if q < 1.0 { top * (1.0 - q).sqrt() } else { 0.0 }
}

/// How high the body (and the pillow under its head) stands over the bier under the point
/// (`x` across, `z` along from the middle; a body `len` m long).
fn body_height(len: f32, x: f32, z: f32) -> f32 {
    let s = len / 1.8;
    let (x, t) = (x / s, z / len + 0.5);
    let mut h: f32 = 0.0;
    // The pillow: a low stone under the head.
    if x.abs() < 0.17 && t > 0.84 && t < 1.0 {
        h = 0.05;
    }
    if let Some((cx, hw, top)) = keyed(&LEG, t) {
        // Both legs, and the cloth caught between them.
        h = h
            .max(lobe(x, cx, hw, top))
            .max(lobe(x, -cx, hw, top))
            .max(lobe(x, 0.0, cx, top * 0.72));
    }
    for keys in [&TORSO[..], &NECK[..]] {
        if let Some((cx, hw, top)) = keyed(keys, t) {
            h = h.max(lobe(x, cx, hw, top));
        }
    }
    if let Some((cx, hw, top)) = keyed(&ARM, t) {
        h = h.max(lobe(x, cx, hw, top)).max(lobe(x, -cx, hw, top));
    }
    for [cx, ct, rx, rz, top, over, p] in LUMPS {
        let q = ((x - cx) / rx).powi(2) + ((t - ct) * 1.8 / rz).powi(2);
        if q < 1.0 {
            h = h.max(over + top * (1.0 - q).powf(p));
        }
    }
    h * s
}

/// The cloth laid over a body: heights on a grid, tented over the body and between the legs.
struct Drape {
    nx: usize,
    nz: usize,
    w: f32,
    l: f32,
    h: Vec<f32>,
}

impl Drape {
    fn new(len: f32) -> Self {
        let s = len / 1.8;
        let (nx, nz) = (44usize, 108usize);
        let (w, l) = (0.82 * s, len + 0.14);
        let at = |i: usize, j: usize| {
            (
                (i as f32 / nx as f32 - 0.5) * w,
                (j as f32 / nz as f32 - 0.5) * l,
            )
        };
        let idx = |i: usize, j: usize| j * (nx + 1) + i;
        let mut body = vec![0.0f32; (nx + 1) * (nz + 1)];
        for j in 0..=nz {
            for i in 0..=nx {
                let (x, z) = at(i, j);
                body[idx(i, j)] = body_height(len, x, z);
            }
        }
        // The cloth spans from swelling to swelling: a blur of the body, never below it.
        let blur = |src: &[f32], r: usize| -> Vec<f32> {
            let mut a = vec![0.0f32; src.len()];
            for j in 0..=nz {
                for i in 0..=nx {
                    let (lo, hi) = (i.saturating_sub(r), (i + r).min(nx));
                    let sum: f32 = (lo..=hi).map(|k| src[idx(k, j)]).sum();
                    a[idx(i, j)] = sum / (2 * r + 1) as f32;
                }
            }
            let mut b = vec![0.0f32; src.len()];
            for j in 0..=nz {
                for i in 0..=nx {
                    let (lo, hi) = (j.saturating_sub(r), (j + r).min(nz));
                    let sum: f32 = (lo..=hi).map(|k| a[idx(i, k)]).sum();
                    b[idx(i, j)] = sum / (2 * r + 1) as f32;
                }
            }
            b
        };
        let wide = blur(&blur(&body, 4), 4);
        let tent: Vec<f32> = body
            .iter()
            .zip(&wide)
            .map(|(b, w)| b.max(w * 1.1))
            .collect();
        let close: Vec<f32> = blur(&tent, 2)
            .iter()
            .zip(&body)
            .map(|(c, b)| c.max(b * 0.98))
            .collect();
        let h = blur(&close, 1);
        Self { nx, nz, w, l, h }
    }

    /// The cloth's height (before its folds) under a point of the shroud's frame.
    fn height(&self, x: f32, z: f32) -> f32 {
        let fi = ((x / self.w + 0.5) * self.nx as f32).clamp(0.0, self.nx as f32 - 1e-3);
        let fj = ((z / self.l + 0.5) * self.nz as f32).clamp(0.0, self.nz as f32 - 1e-3);
        let (i, j) = (fi as usize, fj as usize);
        let (a, b) = (fi - i as f32, fj - j as f32);
        let g = |i: usize, j: usize| self.h[j * (self.nx + 1) + i];
        let top = g(i, j) * (1.0 - a) + g(i + 1, j) * a;
        let bottom = g(i, j + 1) * (1.0 - a) + g(i + 1, j + 1) * a;
        top * (1.0 - b) + bottom * b
    }
}

/// How high a body `len` m long lies under its shroud at a point of the shroud's frame (the
/// cloth's top over the bier, m): where the game sets things down on it.
pub fn shroud_height(len: f32, x: f32, z: f32) -> f32 {
    Drape::new(len).height(x, z) + 0.006
}

/// A body `len` m long under its linen shroud, lying on y = 0 with its head toward +Z: the
/// cloth tented over the feet, knees, folded hands and face, folded where it lies on the stone,
/// greyed with dust in its folds. `age` (0 to 1) yellows it.
pub fn shroud(k: &mut Kit, len: f32, age: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x5a2d_0000);
    let d = Drape::new(len);
    let o: [f32; 4] = std::array::from_fn(|_| rng.range(0.0, TAU));
    let base = LINEN.lerp(LINEN_OLD, age.clamp(0.0, 1.0));
    let (nx, nz) = (d.nx, d.nz);
    // The hem: a little ragged, and the cloth falling the last centimeters to the stone.
    let pos = |i: usize, j: usize| {
        let u = i as f32 / nx as f32 - 0.5;
        let v = j as f32 / nz as f32 - 0.5;
        let z = v * d.l;
        let ragged = 1.0 + 0.04 * (z * 7.0 + o[0]).sin() + 0.02 * (z * 19.0 + o[1]).sin();
        let x = u * d.w * ragged;
        let c = d.height(x, z);
        // Folds where it lies loose beside the body, running out from it to the hem.
        let loose = (1.0 - c / 0.05).clamp(0.0, 1.0);
        let fold = 0.016
            * loose
            * ((z * 15.0 + x * 4.0 + o[2] + 1.6 * (z * 3.0 + o[3]).sin()).sin() * 0.7
                + (z * 31.0 - x * 9.0 + o[1]).sin() * 0.3);
        let hem = 1.0 - ((u.abs() * 2.0 - 0.88) / 0.12).clamp(0.0, 1.0);
        let end = 1.0 - ((v.abs() * 2.0 - 0.94) / 0.06).clamp(0.0, 1.0);
        let y = ((c + fold) * hem.max(c.min(0.02) / 0.02) * end.max(0.2)).max(0.004);
        Vec3::new(x, y + 0.002, z)
    };
    let m = k.get(Part::Plaster);
    let b = m.mesh.vertices.len() as u32;
    for j in 0..=nz {
        for i in 0..=nx {
            let p = pos(i, j);
            // Dust in the low folds and along the hem; the high places paler.
            let low = (1.0 - p.y / 0.06).clamp(0.0, 1.0);
            let mottle =
                ((p.x * 17.0 + o[0]).sin() * (p.z * 13.0 + o[3]).cos() * 0.5 + 0.5).powf(2.0);
            let col = base.lerp(DUST, low * 0.32 + mottle * 0.14) * rng.range(0.96, 1.03);
            m.mesh.vertices.push(
                Vertex::new(p, Vec3::Y, Vec2::new(p.x * 2.0, p.z * 2.0))
                    .with_color(col.extend(1.0)),
            );
        }
    }
    let row = nx as u32 + 1;
    for j in 0..nz as u32 {
        for i in 0..nx as u32 {
            let a = b + j * row + i;
            m.mesh
                .indices
                .extend_from_slice(&[a, a + row, a + 1, a + 1, a + row, a + row + 1]);
        }
    }
    for j in 0..=nz {
        for i in 0..=nx {
            let px = pos((i + 1).min(nx), j) - pos(i.saturating_sub(1), j);
            let pz = pos(i, (j + 1).min(nz)) - pos(i, j.saturating_sub(1));
            let n = pz.cross(px).normalize_or(Vec3::Y);
            let n = if n.y < 0.0 { -n } else { n };
            m.mesh.vertices[(b as usize) + j * (nx + 1) + i].normal = n.to_array();
        }
    }
}

/// A sword laid on a shrouded body `len` m long (the shroud's frame), its tip by the shins and
/// its hilt over the folded hands, resting where the cloth holds it up.
pub fn laid_sword(k: &mut Kit, len: f32) {
    let s = len / 1.8;
    let d = Drape::new(len);
    let (tip, guard) = ((0.16 - 0.5) * len, (0.62 - 0.5) * len);
    let hilt = guard + 0.2 * s;
    let x = 0.0;
    let rest = 0.014;
    // Rigid: down on the cloth at the tip, tilted up until it rests on the highest point.
    let y_tip = d.height(x, tip) + rest;
    let mut slope: f32 = 0.0;
    for n in 1..=60 {
        let z = tip + (hilt + 0.03 - tip) * n as f32 / 60.0;
        slope = slope.max((d.height(x, z) + rest - y_tip) / (z - tip));
    }
    let y = |z: f32| y_tip + slope * (z - tip);
    let along = Vec3::new(0.0, slope, 1.0).normalize();
    let across = Vec3::X;
    let up = along.cross(across).normalize();
    let up = if up.y < 0.0 { -up } else { up };
    let p = |z: f32, off: f32| Vec3::new(x, y(z), z) + up * off;
    let iron = k.get(Part::Iron);
    // The blade, a fuller down its middle, the point.
    let blade_len = (guard - tip) - 0.12 * s;
    let mid = (tip + 0.12 * s + guard) * 0.5;
    iron.cbox(
        p(mid, 0.004),
        [along, across, up],
        Vec3::new(blade_len * 0.5, 0.03 * s, 0.004),
        0.003,
        STEEL,
        0,
    );
    let (a, b0) = (p(tip, 0.004), p(tip + 0.12 * s, 0.004));
    for side in [0.004f32, -0.004] {
        iron.face(
            &[
                b0 - across * 0.03 * s + up * side,
                a + up * side * 0.5,
                b0 + across * 0.03 * s + up * side,
            ],
            if side > 0.0 { up } else { -up },
            along,
            across,
            STEEL,
        );
    }
    iron.cbox(
        p(mid, 0.0085),
        [along, across, up],
        Vec3::new(blade_len * 0.42, 0.006 * s, 0.0008),
        0.0,
        STEEL * 0.7,
        0,
    );
    // The cross guard, the grip bound in leather, the pommel.
    iron.cbox(
        p(guard + 0.012, 0.012),
        [across, up, along],
        Vec3::new(0.1 * s, 0.012, 0.012),
        0.004,
        STEEL * 0.9,
        0,
    );
    iron.ball(p(hilt, 0.016), 0.026 * s, 10, STEEL * 0.85);
    let grip = k.get(Part::Timber);
    grip.sweep(
        &[p(guard + 0.024, 0.014), p(hilt - 0.02 * s, 0.014)],
        &|t| 0.014 * s * (1.0 + 0.12 * (t * TAU).sin().abs()),
        8,
        GRIP,
        true,
    );
}

/// A stone bier `len` long, `w` wide and `h` high standing on y = 0, its length along Z: a
/// moulded plinth, panelled sides with a carved sun disc in each panel, an overhanging top.
pub fn bier(k: &mut Kit, len: f32, w: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0xb1e7_0000);
    let tint = BIER * rng.range(0.9, 1.06);
    let m = k.get(Part::Stone);
    let (hx, hz) = (w * 0.5, len * 0.5);
    let ab = |m: &mut crate::village::Mb, lo: Vec3, hi: Vec3, c: f32, col: Vec3| {
        m.abox(lo, hi, c, 2, col);
    };
    // The plinth and its step.
    ab(
        m,
        Vec3::new(-hx - 0.03, 0.0, -hz - 0.03),
        Vec3::new(hx + 0.03, 0.09, hz + 0.03),
        0.015,
        tint * 0.92,
    );
    ab(
        m,
        Vec3::new(-hx - 0.005, 0.09, -hz - 0.005),
        Vec3::new(hx + 0.005, 0.13, hz + 0.005),
        0.018,
        tint * 0.96,
    );
    // The body, a little in, and the frames of its panels standing out of it.
    let (y0, y1) = (0.13, h - 0.11);
    ab(
        m,
        Vec3::new(-hx + 0.02, y0, -hz + 0.02),
        Vec3::new(hx - 0.02, y1, hz - 0.02),
        0.0,
        tint * 0.86,
    );
    let panels = 3;
    let inner = hz - 0.02;
    for side in [-1.0f32, 1.0] {
        let x = side * (hx - 0.02);
        let (xa, xb) = (x.min(x + side * 0.014), x.max(x + side * 0.014));
        // Rails along the top and the bottom.
        for (ya, yb) in [(y0, y0 + 0.05), (y1 - 0.045, y1)] {
            ab(
                m,
                Vec3::new(xa, ya, -inner),
                Vec3::new(xb, yb, inner),
                0.006,
                tint,
            );
        }
        // Stiles between the panels, and a sun disc carved in each.
        for p in 0..=panels {
            let z = -inner + (2.0 * inner) * p as f32 / panels as f32;
            let (za, zb) = ((z - 0.035).max(-inner), (z + 0.035).min(inner));
            ab(m, Vec3::new(xa, y0, za), Vec3::new(xb, y1, zb), 0.006, tint);
            if p < panels {
                let zc = z + inner / panels as f32;
                let yc = (y0 + 0.05 + y1 - 0.045) * 0.5;
                let r = ((y1 - y0) * 0.3).min(inner / panels as f32 * 0.6);
                m.lathe_axis(
                    Vec3::new(x, yc, zc),
                    Vec3::X * side,
                    &[
                        Vec2::new(0.0, 0.0),
                        Vec2::new(r, 0.0),
                        Vec2::new(r * 1.02, 0.008),
                        Vec2::new(r * 0.82, 0.014),
                        Vec2::new(r * 0.5, 0.012),
                        Vec2::new(r * 0.32, 0.02),
                        Vec2::new(0.0, 0.022),
                    ],
                    16,
                    tint * 1.02,
                    0.0,
                );
                // Its rays.
                for n in 0..8 {
                    let a = n as f32 * TAU / 8.0;
                    let dir = Vec3::new(0.0, a.sin(), a.cos());
                    let c = Vec3::new(x, yc, zc) + dir * r * 1.25;
                    m.cbox(
                        c + Vec3::X * side * 0.006,
                        [dir, Vec3::X, dir.cross(Vec3::X)],
                        Vec3::new(r * 0.2, 0.006, 0.012),
                        0.004,
                        tint,
                        0,
                    );
                }
            }
        }
    }
    // The ends: a plain frame.
    for side in [-1.0f32, 1.0] {
        let z = side * (hz - 0.02);
        let (za, zb) = (z.min(z + side * 0.014), z.max(z + side * 0.014));
        for (ya, yb) in [(y0, y0 + 0.05), (y1 - 0.045, y1)] {
            ab(
                m,
                Vec3::new(-hx + 0.02, ya, za),
                Vec3::new(hx - 0.02, yb, zb),
                0.006,
                tint,
            );
        }
        for x in [-hx + 0.055, hx - 0.055] {
            ab(
                m,
                Vec3::new(x - 0.035, y0, za),
                Vec3::new(x + 0.035, y1, zb),
                0.006,
                tint,
            );
        }
    }
    // The top slab, overhanging, its edge moulded in two steps.
    ab(
        m,
        Vec3::new(-hx - 0.035, y1, -hz - 0.035),
        Vec3::new(hx + 0.035, h - 0.03, hz + 0.035),
        0.02,
        tint * 1.02,
    );
    ab(
        m,
        Vec3::new(-hx - 0.015, h - 0.03, -hz - 0.015),
        Vec3::new(hx + 0.015, h, hz + 0.015),
        0.012,
        tint * 1.05,
    );
}

/// The stone pillow on an empty bier (`len` long), where the head lay.
pub fn bier_pillow(k: &mut Kit, len: f32) {
    let s = len / 1.8;
    let m = k.get(Part::Stone);
    m.abox(
        Vec3::new(-0.17 * s, 0.0, len * 0.34),
        Vec3::new(0.17 * s, 0.05 * s, len * 0.5),
        0.012,
        0,
        BIER * 0.98,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(k: Kit) -> (Vec3, Vec3, usize) {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        let mut n = 0;
        for (_, mesh) in k.finish() {
            for v in &mesh.vertices {
                let p = Vec3::from(v.position);
                assert!(p.is_finite() && Vec3::from(v.normal).is_finite());
                lo = lo.min(p);
                hi = hi.max(p);
                n += 1;
            }
        }
        (lo, hi, n)
    }

    #[test]
    fn a_shrouded_body_lies_on_its_bier_and_stands_up_the_cloth() {
        let mut k = Kit::new();
        shroud(&mut k, 1.8, 0.3, 7);
        laid_sword(&mut k, 1.8);
        let (lo, hi, n) = bounds(k);
        assert!(n > 500);
        assert!(lo.y >= 0.0, "below the bier: {lo}");
        // The face and the feet stand up under the cloth; nothing floats far over it.
        assert!(hi.y > 0.2 && hi.y < 0.32, "{hi}");
        assert!(lo.x > -0.48 && hi.x < 0.48, "wider than a bier: {lo} {hi}");
        assert!(lo.z > -1.0 && hi.z < 1.0, "longer than a bier: {lo} {hi}");
        // Head toward +Z: the face stands higher than the shins, the feet higher than the shins.
        let (face, shin, feet) = (
            shroud_height(1.8, 0.0, 0.43 * 1.8),
            shroud_height(1.8, -0.09, -0.3 * 1.8),
            shroud_height(1.8, -0.1, -0.465 * 1.8),
        );
        assert!(face > 0.15 && face > shin + 0.05, "{face} {shin}");
        assert!(feet > shin, "{feet} {shin}");
    }

    #[test]
    fn a_bier_stands_on_the_floor_with_its_top_at_its_height() {
        let mut k = Kit::new();
        bier(&mut k, 2.4, 0.9, 0.62, 3);
        bier_pillow(&mut k, 1.8);
        let (lo, hi, _) = bounds(k);
        assert!(lo.y.abs() < 1e-4, "{lo}");
        assert!((hi.y - 0.62).abs() < 1e-4, "{hi}");
        assert!(hi.x < 0.5 && hi.z < 1.25, "{hi}");
    }
}
