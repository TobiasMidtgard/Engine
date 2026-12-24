//! What sacking looks like close by: a loose plain weave of jute, thick and thin threads over
//! and under each other, here and there a slub or a gap. One square of it is one picture that
//! goes on past its edges, worn by every sack ([`crate::mats::Mat::Sacking`]).

use engine_core::math::{Vec2, Vec3};
use engine_render::Image;

use crate::pattern::noise;

/// How long a side of the square is, meters.
pub const SIDE: f32 = 0.24;

/// The picture's average brightness: what a material reckons with for its colour from afar.
pub const MEAN: f32 = 0.69;

/// Pixels to a side, and threads.
const PIXELS: usize = 384;
const THREADS: f32 = 32.0;

/// Smooth noise that repeats after 1 both ways, `n` cells to a side.
fn round_noise(p: Vec2, k: i32, n: i32) -> f32 {
    let q = p * n as f32;
    // (The noise repeats along y by itself. Across, the two ends fade into each other.)
    let end = ((p.x - 0.75) * 4.0).max(0.0);
    let back = Vec2::new(q.x - n as f32, q.y);
    noise(q, k, n) * (1.0 - end) + noise(back, k, n) * end
}

/// How light the cloth is at `p` (each way 0 to 1 over the square), and how far it stands out.
fn cloth(p: Vec2) -> (f32, f32) {
    let q = p * THREADS;
    // The thread nearest each way: how thick and how light it is, by its number.
    let thread = |along: f32, across: f32, k: i32| {
        let own = across.floor().rem_euclid(THREADS);
        let thick = 0.7 + 0.42 * noise(Vec2::new(own * 7.3 + 0.5, along * 7.0), k, 7);
        let light = 0.78 + 0.44 * noise(Vec2::new(own * 3.1 + 0.5, along * 4.0), k + 1, 4);
        let off = (across.rem_euclid(1.0) * 2.0 - 1.0) / thick.min(1.0);
        ((1.0 - off * off).max(0.0).sqrt(), light, own)
    };
    let (warp, warp_light, i) = thread(p.y, q.x, 71);
    let (weft, weft_light, j) = thread(p.x, q.y, 81);
    // Which of the two is on top changes from crossing to crossing.
    let turn = if (i + j) as i32 % 2 == 0 { 1.0 } else { -1.0 };
    let bow = |t: f32| (std::f32::consts::PI * t.rem_euclid(1.0)).sin();
    let over = |t: f32, sign: f32| 0.55 + 0.45 * sign * bow(t);
    let (a, b) = (warp * over(q.y, turn), weft * over(q.x, -turn));
    let (high, light) = if a > b {
        (a, warp_light)
    } else {
        (b, weft_light)
    };
    let fibre = noise(q * 3.0, 91, (THREADS * 3.0) as i32);
    let blotch = round_noise(p, 92, 3);
    let light = light * (0.3 + 0.7 * high) * (0.86 + 0.28 * fibre) * (0.74 + 0.4 * blotch);
    (light, high * 0.92 + fibre * 0.08)
}

/// Paints it: its colour and its relief (a normal map).
pub fn paint() -> (Image, Image) {
    let n = PIXELS;
    let all: Vec<(f32, f32)> = (0..n * n)
        .map(|k| {
            let at = Vec2::new((k % n) as f32 + 0.5, (k / n) as f32 + 0.5);
            cloth(at / n as f32)
        })
        .collect();
    let at = |i: usize, j: usize| all[(j % n) * n + i % n];
    let mut colour = Vec::with_capacity(n * n * 4);
    let mut relief = Vec::with_capacity(n * n * 4);
    // A thread stands out by a third of its width.
    let slope = 0.33 / THREADS * n as f32 / 2.0;
    for j in 0..n {
        for i in 0..n {
            let light = at(i, j).0.clamp(0.0, 1.0);
            // (Darker is browner: the dirt is between the threads.)
            let c = Vec3::new(
                light,
                light * (0.94 + 0.06 * light),
                light * (0.84 + 0.16 * light),
            );
            colour.extend(
                c.to_array()
                    .map(|x| (x.powf(1.0 / 2.2) * 255.0 + 0.5) as u8),
            );
            colour.push(255);
            let dx = (at(i + 1, j).1 - at(i + n - 1, j).1) * slope;
            let dy = (at(i, j + 1).1 - at(i, j + n - 1).1) * slope;
            // (+Y is up the picture, whose rows run down.)
            let up = Vec3::new(-dx, dy, 1.0).normalize();
            relief.extend(up.to_array().map(|x| ((x * 0.5 + 0.5) * 255.0 + 0.5) as u8));
            relief.push(255);
        }
    }
    (
        Image::new(n as u32, n as u32, colour, true),
        Image::new(n as u32, n as u32, relief, false),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The picture's average is what materials reckon with, and it goes on past its edges.
    #[test]
    fn sacking_is_as_bright_as_said_and_goes_on() {
        let n = 128;
        let mut sum = 0.0;
        for k in 0..n * n {
            let at = Vec2::new((k % n) as f32 + 0.5, (k / n) as f32 + 0.5);
            sum += cloth(at / n as f32).0;
        }
        let mean = sum / (n * n) as f32;
        assert!((mean - MEAN).abs() < 0.04, "the picture's mean is {mean}");
        for k in 0..64 {
            let u = (k as f32 + 0.5) / 64.0;
            for (a, b) in [
                (Vec2::new(0.0002, u), Vec2::new(0.9998, u)),
                (Vec2::new(u, 0.0002), Vec2::new(u, 0.9998)),
            ] {
                let (a, b) = (cloth(a).1, cloth(b).1);
                assert!((a - b).abs() < 0.2, "a seam at {u}: {a} and {b}");
            }
        }
    }
}
