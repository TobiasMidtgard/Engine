//! What a rope looks like close by: three strands laid round each other, each of them yarns of
//! hemp with loose fibres. One turn of it is one picture, worn by every rope the builder draws
//! ([`crate::mats::Mat::Laid`]).

use engine_core::math::{Vec2, Vec3};
use engine_render::Image;

use crate::pattern::noise;

/// Pixels round the rope and along one turn of it.
const PIXELS: (usize, usize) = (96, 192);

/// How far a strand goes along the rope in one turn round it, as a part of the rope's
/// thickness.
pub const LAY: f32 = 3.4;

/// The picture's average brightness: what a material reckons with for its colour from afar.
pub const MEAN: f32 = 0.69;

/// The strands a rope is laid of.
const STRANDS: f32 = 3.0;

/// How light the hemp is at (`u` round the rope, `v` along one turn), and how far it stands
/// out, 0 between two strands and 1 on the back of one.
fn hemp(u: f32, v: f32) -> (f32, f32) {
    let across = (STRANDS * (u + v)).rem_euclid(1.0) * 2.0 - 1.0;
    let back = (1.0 - across * across).max(0.0).sqrt();
    // The yarns of a strand are twisted the other way, so that they run along the rope.
    let strand = (STRANDS * (u + v)).floor().rem_euclid(STRANDS);
    let yarn = ((across * 2.6 + strand * 0.37 + (v * 12.0)).rem_euclid(1.0) - 0.5).abs() * 2.0;
    let fibre = noise(Vec2::new(u * 40.0, v * 24.0), 61, 24);
    let blotch = noise(Vec2::new(u * 3.0, v * 4.0), 62, 4);
    let light = (0.2 + 0.62 * back.powf(0.8))
        * (0.86 + 0.2 * yarn)
        * (0.84 + 0.3 * fibre)
        * (0.9 + 0.2 * blotch);
    (light, back * 0.86 + yarn * 0.08 + fibre * 0.06)
}

/// Paints it: its colour and its relief (a normal map).
pub fn paint() -> (Image, Image) {
    let (w, h) = PIXELS;
    let at = |i: usize, j: usize| {
        hemp(
            ((i % w) as f32 + 0.5) / w as f32,
            ((j % h) as f32 + 0.5) / h as f32,
        )
    };
    let mut colour = Vec::with_capacity(w * h * 4);
    let mut relief = Vec::with_capacity(w * h * 4);
    // A strand stands out by a fifth of the rope's thickness; a pixel's size in the same
    // measure, round the rope and along it.
    let (px, py) = (std::f32::consts::PI / w as f32, LAY / h as f32);
    for j in 0..h {
        for i in 0..w {
            let light = at(i, j).0.clamp(0.0, 1.0);
            // (Darker is browner: the dirt is in the grooves.)
            let c = Vec3::new(
                light,
                light * (0.95 + 0.05 * light),
                light * (0.86 + 0.14 * light),
            );
            colour.extend([c.x, c.y, c.z].map(|x| (x.powf(1.0 / 2.2) * 255.0 + 0.5) as u8));
            colour.push(255);
            let dx = (at(i + 1, j).1 - at(i + w - 1, j).1) * 0.2 / (2.0 * px);
            let dy = (at(i, j + 1).1 - at(i, j + h - 1).1) * 0.2 / (2.0 * py);
            // (+Y is up the picture, whose rows run down.)
            let n = Vec3::new(-dx, dy, 1.0).normalize();
            relief.extend([n.x, n.y, n.z].map(|x| ((x * 0.5 + 0.5) * 255.0 + 0.5) as u8));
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

    /// The picture's average is what materials reckon with, and one turn follows on the last.
    #[test]
    fn a_rope_is_as_bright_as_said_and_goes_on() {
        let (n, m) = (48, 96);
        let mut sum = 0.0;
        for j in 0..m {
            for i in 0..n {
                sum += hemp((i as f32 + 0.5) / n as f32, (j as f32 + 0.5) / m as f32).0;
            }
        }
        let mean = sum / (n * m) as f32;
        assert!((mean - MEAN).abs() < 0.04, "the picture's mean is {mean}");
        for k in 0..64 {
            let u = (k as f32 + 0.5) / 64.0;
            let (a, b) = (hemp(u, 0.0005), hemp(u, 0.9995));
            assert!(
                (a.1 - b.1).abs() < 0.12,
                "a seam at {u}: {} and {}",
                a.1,
                b.1
            );
        }
    }
}
