//! The grain of a timber: one length of hewn oak, 0.5 m across and 2 m along, painted once and
//! worn by every post, board and beam the long way of the wood ([`crate::mats::Mat::Sawn`]).
//!
//! The engine's planks are a floor: boards side by side with butt joints. Laid over a post they
//! draw joints across it, and timber reads as brickwork; a post is one piece of wood.

use engine_core::math::{Vec2, Vec3};
use engine_render::Image;

/// Meters of wood the picture covers: across the grain and along it.
pub const LENGTH: Vec2 = Vec2::new(0.5, 2.0);
const PIXELS: (usize, usize) = (512, 1024);
/// What the picture's colour comes to on average (linear), by which a material's own colour is
/// raised to come out as picked.
pub const MEAN: f32 = 0.6;

fn hash(x: i32, y: i32, k: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x27d4_eb2f)
        ^ (y as u32).wrapping_mul(0x1656_67b1)
        ^ k.wrapping_mul(0x9e37_79b9);
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    ((h ^ (h >> 16)) >> 8) as f32 / (1u32 << 24) as f32
}

/// Smooth noise from -1 to 1 that goes round after one picture: `nx` cells across, `ny` along.
fn noise(u: f32, v: f32, nx: i32, ny: i32, k: u32) -> f32 {
    let (x, y) = (u * nx as f32, v * ny as f32);
    let (i, j) = (x.floor(), y.floor());
    let (fx, fy) = (x - i, y - j);
    let (fx, fy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let at = |a: i32, b: i32| {
        hash(
            (i as i32 + a).rem_euclid(nx),
            (j as i32 + b).rem_euclid(ny),
            k,
        )
    };
    let (a, b) = (
        at(0, 0) + (at(1, 0) - at(0, 0)) * fx,
        at(0, 1) + (at(1, 1) - at(0, 1)) * fx,
    );
    (a + (b - a) * fy) * 2.0 - 1.0
}

/// Smooth from 0 at `a` to 1 at `b`.
fn ramp(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The nearest way from `a` to `b` on a ring of length 1.
fn round(a: f32, b: f32) -> f32 {
    let d = b - a;
    d - d.round()
}

/// The wood at (`u`, `v`): its colour as a share of the material's, and its height, mm.
fn wood(u: f32, v: f32) -> (Vec3, f32) {
    // The tree did not grow straight: everything in it follows this.
    let bent = 0.03 * noise(u, v, 2, 3, 1) + 0.008 * noise(u, v, 5, 9, 2);
    let w = u + bent;
    let mut year = 26.0 * w + 5.5 * noise(u, v, 3, 2, 3) + 1.6 * noise(w, v, 7, 6, 4);
    // Three knots, the years drawn out round them.
    let mut knot = 0.0f32;
    for (n, (x, y, r)) in [(0.21, 0.17, 0.015), (0.68, 0.46, 0.022), (0.4, 0.83, 0.012)]
        .into_iter()
        .enumerate()
    {
        let (dx, dy) = (round(x, u) * LENGTH.x, round(y, v) * LENGTH.y);
        let d = dx.hypot(dy * 0.42);
        year += 3.2 * (-(d / (r * 2.6)).powi(2)).exp() * if n == 1 { -1.0 } else { 1.0 };
        knot = knot.max(1.0 - ramp(r * 0.7, r * 1.15, d));
    }
    let ring = year - year.floor();
    // Early wood soft and pale, late wood hard and dark, a sharp edge to the next year.
    let late = ramp(0.35, 0.86, ring) * (1.0 - ramp(0.93, 1.0, ring));
    let fibre = noise(w, v, 170, 22, 5) * 0.6 + noise(w, v, 256, 48, 6) * 0.4;
    let pore = ramp(0.35, 0.9, noise(w, v, 230, 70, 7));
    let broad = noise(u, v, 4, 5, 8) * 0.6 + noise(u, v, 11, 7, 9) * 0.4;
    // The adze left shallow scoops one after another, each stroke its own depth.
    let lane = (u * 5.0 + 0.3 * noise(u, v, 5, 4, 10)).floor();
    let along = v * 21.0 + 0.8 * hash(lane as i32 % 5, 3, 11) + 0.5 * noise(u, v, 5, 6, 12);
    let stroke = along - along.floor();
    let scoop = 4.0
        * stroke
        * (1.0 - stroke)
        * (0.4 + 0.6 * hash(lane as i32 % 5, (along.floor() as i32).rem_euclid(21), 13));
    // Checks: long splits that opened as it dried, along the grain.
    let mut split = 0.0f32;
    for n in 0..11 {
        let h = |i: i32| hash(n, i, 14);
        let half = 0.05 + 0.17 * h(0) * h(0);
        let dy = round(h(1), v) / half;
        if dy.abs() >= 1.0 {
            continue;
        }
        let x = h(2) + 0.006 * noise(0.5, v, 1, 23, 40 + n as u32);
        let wide = (0.0045 * (0.4 + 0.6 * h(3))) * (1.0 - dy * dy);
        let d = round(x, w).abs();
        split = split.max(1.0 - ramp(wide * 0.35, wide, d));
    }
    let height = -0.55 * scoop + 0.16 * late + 0.1 * fibre - 0.18 * pore + 0.15 * broad
        - 2.2 * split
        + 0.5 * knot;
    let mut tone = 0.72 + 0.1 * broad + 0.1 * fibre - 0.13 * pore + 0.03 * (scoop - 0.5);
    tone *= 1.0 - 0.34 * late;
    tone *= 1.0 - 0.45 * knot;
    tone *= 1.0 - 0.72 * split;
    // Late wood and knots are redder, the weathered early wood greyer.
    let warm = 0.5 * late + 0.6 * knot;
    let c = Vec3::new(
        1.0 + 0.07 * warm,
        1.0 - 0.02 * warm,
        1.0 - 0.12 * warm + 0.02 * broad,
    );
    ((c * tone).clamp(Vec3::ZERO, Vec3::ONE), height)
}

/// Paints it: its colour and its relief (a normal map).
pub fn paint() -> (Image, Image) {
    let (w, h) = PIXELS;
    let mut heights = Vec::with_capacity(w * h);
    let mut colour = Vec::with_capacity(w * h * 4);
    for j in 0..h {
        for i in 0..w {
            let (c, high) = wood((i as f32 + 0.5) / w as f32, (j as f32 + 0.5) / h as f32);
            heights.push(high);
            for x in [c.x, c.y, c.z] {
                let s = if x <= 0.003_130_8 {
                    x * 12.92
                } else {
                    1.055 * x.powf(1.0 / 2.4) - 0.055
                };
                colour.push((s * 255.0 + 0.5) as u8);
            }
            colour.push(255);
        }
    }
    // Millimeters from one pixel to the next.
    let (px, py) = (LENGTH.x * 1000.0 / w as f32, LENGTH.y * 1000.0 / h as f32);
    let at = |i: usize, j: usize| heights[(j % h) * w + i % w];
    let mut relief = Vec::with_capacity(w * h * 4);
    for j in 0..h {
        for i in 0..w {
            let dx = (at(i + 1, j) - at(i + w - 1, j)) / (2.0 * px);
            let dy = (at(i, j + 1) - at(i, j + h - 1)) / (2.0 * py);
            // (+Y is up the picture, whose rows run down.)
            let n = Vec3::new(-dx, dy, 1.0).normalize();
            for x in [n.x, n.y, n.z] {
                relief.push(((x * 0.5 + 0.5) * 255.0 + 0.5) as u8);
            }
            relief.push(255);
        }
    }
    (
        Image::new(w as u32, h as u32, colour, true),
        Image::new(w as u32, h as u32, relief, false),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The picture's average is what materials reckon with, and it goes round without a seam.
    #[test]
    fn the_grain_is_as_bright_as_said_and_has_no_seam() {
        let (n, m) = (64, 128);
        let mut sum = 0.0;
        for j in 0..m {
            for i in 0..n {
                let c = wood(i as f32 / n as f32, j as f32 / m as f32).0;
                sum += (c.x + c.y + c.z) / 3.0;
            }
        }
        let mean = sum / (n * m) as f32;
        assert!((mean - MEAN).abs() < 0.04, "the picture's mean is {mean}");
        for k in 0..64 {
            let t = k as f32 / 64.0;
            let (a, b) = (wood(0.0, t), wood(0.9999, t));
            assert!((a.1 - b.1).abs() < 0.9, "a seam across at {t}: {a:?} {b:?}");
            let (a, b) = (wood(t, 0.0), wood(t, 0.9999));
            assert!((a.1 - b.1).abs() < 0.9, "a seam along at {t}: {a:?} {b:?}");
        }
        if let Ok(dir) = std::env::var("KIT_ART") {
            // (To look at it: raw RGBA, its size in the name.)
            let (c, r) = paint();
            for (name, image) in [("Grain", c), ("GrainRelief", r)] {
                let path = format!("{dir}/{name}_{}x{}.rgba", image.width, image.height);
                std::fs::write(path, &image.data).expect("written");
            }
        }
    }
}
