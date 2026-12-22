//! What stands between a house and ground that is not level: a stone footing that carries its
//! floor out over the slope, and the steps from the ground up to its door.
//!
//! Both hang down from the floor: a footing's origin is the middle of its top, a flight's the
//! foot of the door, its steps going out along +z.

use std::f32::consts::FRAC_PI_2;

use engine_core::math::{Quat, Vec3};

use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;

/// Door steps flag: a rail on the side away from the seed's hand.
pub const STEPS_RAIL: u32 = 1;

/// How far a footing's face stands out from the floor it carries, and how much further with
/// every meter down.
const PROUD: f32 = 0.2;
const BATTER: f32 = 0.05;
/// A step's rise and tread, and the landing before the door.
const RISE: f32 = 0.19;
const TREAD: f32 = 0.3;
const LANDING: f32 = 0.75;

/// One face of a footing: `len` along x, from y 0 down to `-h`, facing +z at `z`: uneven
/// courses of field stones, big ones at the ends, leaning in toward the top.
fn face(b: &mut Builder, len: f32, h: f32, z: f32) {
    let mut y = 0.0;
    let mut row = 0;
    while y < h - 0.02 {
        let mut course = b.rng.range(0.22, 0.4);
        if h - y - course < 0.14 {
            course = h - y;
        }
        let out = BATTER * (y + course * 0.5);
        let half = len * 0.5 + out;
        // The corner stones run long and short by turns.
        let quoin = if row % 2 == 0 { 0.62 } else { 0.34 };
        let mut x = -half;
        while x < half - 0.01 {
            let left = half - x;
            let first = x < -half + 0.01;
            let mut w = if first || left < quoin + 0.2 {
                quoin
            } else {
                b.rng.range(0.3, 0.8).min((left - quoin).max(0.24))
            };
            if left - w < 0.12 {
                w = left;
            }
            let big = first || left - w < 0.01;
            let deep = 0.2 + b.rng.range(-0.02, 0.025);
            let size = Vec3::new(w - 0.02, course - 0.02, deep);
            let at = Vec3::new(x + w * 0.5, -(y + course * 0.5), z + out - 0.1);
            if big {
                b.vary(0.08).bevel(Mat::Footing, size, at, Quat::IDENTITY);
            } else {
                b.vary(0.17).cube(Mat::Stone, size, at);
            }
            x += w;
        }
        y += course;
        row += 1;
    }
    b.plain();
}

/// A stone footing under a floor `size.x` by `size.z`, going `size.y` down: field stones in
/// courses round a core, quoins at its corners, a flat course at its top.
pub fn footing(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h, d) = (s.x, s.y.max(0.2), s.z);
    let (fw, fd) = (w + PROUD * 2.0, d + PROUD * 2.0);
    b.plain().wall(
        Mat::Mortar,
        Vec3::new(fw - 0.1, h, fd - 0.1),
        Vec3::new(0.0, -h * 0.5, 0.0),
    );
    for (k, (len, z)) in [(fw, fd), (fd, fw), (fw, fd), (fd, fw)]
        .into_iter()
        .enumerate()
    {
        b.at(
            Vec3::ZERO,
            Quat::from_rotation_y(FRAC_PI_2 * k as f32),
            |b| {
                face(b, len, h, z * 0.5);
                // The flat stones its walls stand on.
                let n = (len / 1.1).round().max(1.0);
                for i in 0..n as usize {
                    let step = len / n;
                    let at = Vec3::new((i as f32 + 0.5) * step - len * 0.5, -0.05, z * 0.5 - 0.08);
                    b.vary(0.07).bevel(
                        Mat::Footing,
                        Vec3::new(step - 0.012, 0.13, 0.28),
                        at,
                        Quat::IDENTITY,
                    );
                }
            },
        );
    }
    b.plain();
}

/// How far a flight for `rise` meters reaches out from the door.
pub fn steps_reach(rise: f32) -> f32 {
    LANDING + TREAD * ((rise / RISE).ceil() - 1.0).max(0.0)
}

/// Stone steps down from a door: `size.x` wide, down `size.y`, a landing before the door
/// first. Worn slabs on a solid block, a low wall down one side when they are many.
pub fn door_steps(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h) = (s.x.max(0.8), s.y.max(0.1));
    let n = (h / RISE).ceil().max(1.0) as usize;
    let rise = h / n as f32;
    let (sunk, mut z) = (0.35, 0.0);
    for i in 0..n {
        let top = -rise * i as f32;
        let run = if i == 0 { LANDING } else { TREAD };
        let deep = h + sunk + top;
        b.vary(0.06).wall(
            Mat::Stone,
            Vec3::new(w - 0.06, deep - 0.09, run),
            Vec3::new(0.0, top - 0.09 - (deep - 0.09) * 0.5, z + run * 0.5),
        );
        // The slabs, two to a step, worn a little out of true.
        let cut = b.rng.range(-0.18, 0.18) * w;
        for (a, c) in [(-w * 0.5, cut), (cut, w * 0.5)] {
            let tilt = b.rng.range(-0.008, 0.008);
            b.vary(0.08).bevel(
                Mat::Footing,
                Vec3::new(c - a - 0.012, 0.1, run + 0.05),
                Vec3::new((a + c) * 0.5, top - 0.05, z + run * 0.5 + 0.025),
                Quat::from_rotation_z(tilt),
            );
        }
        b.solid(
            Mat::Stone,
            Vec3::new(w, 0.1, run + 0.05),
            Vec3::new(0.0, top - 0.05, z + run * 0.5 + 0.025),
            Quat::IDENTITY,
        );
        z += run;
    }
    if p.flags & STEPS_RAIL != 0 && n > 2 {
        let side = if p.seed.is_multiple_of(2) { 1.0 } else { -1.0 };
        let x = side * (w * 0.5 - 0.05);
        let end = Vec3::new(x, -h, z - 0.1);
        let (a, c) = (Vec3::new(x, 0.0, 0.12), Vec3::new(x, 0.0, LANDING - 0.06));
        for foot in [a, c, end] {
            b.vary(0.06)
                .post(Mat::Beam, 0.045, 0.038, 0.95, foot - Vec3::Y * 0.02, 7);
        }
        let up = Vec3::Y * 0.9;
        b.vary(0.06).beam(Mat::Beam, a + up, c + up, 0.07, 0.06);
        b.vary(0.06).beam(Mat::Beam, c + up, end + up, 0.07, 0.06);
    }
    b.plain();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Style;

    fn built(key: &str, size: [f32; 3], flags: u32) -> Builder {
        let piece = KitPiece::new(key, Style::Timber).sized(size).flags(flags);
        let mut b = Builder::new(3);
        super::super::build(&piece, &mut b);
        assert!(b.triangles() > 0, "{key}");
        b
    }

    fn reach(b: &Builder) -> (Vec3, Vec3) {
        b.meshes
            .iter()
            .flat_map(|(_, _, m)| m.vertices.iter())
            .map(|v| Vec3::from(v.position))
            .fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(p), b.max(p)))
    }

    /// A footing carries its floor: its top is level with it all the way round and it goes
    /// down as far as asked, for no more triangles than a wall.
    #[test]
    fn a_footing_reaches_from_the_floor_to_the_ground() {
        for h in [0.3, 1.0, 2.2] {
            let b = built("footing", [12.0, h, 8.0], 0);
            let (low, high) = reach(&b);
            assert!(high.y < 0.03 && (low.y + h).abs() < 0.03, "{low} {high}");
            assert!(high.x > 6.15 && high.x < 6.6, "{high}");
            assert!(b.triangles() < 14_000, "{}", b.triangles());
        }
    }

    /// Every step is one a foot can take, and the flight ends where it says it does.
    #[test]
    fn door_steps_climb_a_stride_at_a_time() {
        for h in [0.25, 0.7, 1.5] {
            let b = built("door_steps", [1.7, h, 0.0], STEPS_RAIL);
            let mut tops: Vec<f32> = b
                .solids
                .iter()
                .filter(|s| (s.half.y - 0.05).abs() < 1e-3)
                .map(|s| s.center.y + s.half.y)
                .collect();
            tops.push(-h);
            assert!(tops[0].abs() < 1e-3);
            assert!(tops.windows(2).all(|w| w[0] - w[1] < 0.2), "{tops:?}");
            let (_, high) = reach(&b);
            assert!((high.z - steps_reach(h)).abs() < 0.1, "{}", high.z);
        }
    }
}
