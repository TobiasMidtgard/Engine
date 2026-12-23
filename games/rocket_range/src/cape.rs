//! The ground round the Kennedy Space Center for the Shuttle's landing: Merritt Island's low
//! scrub and marsh a metre or two over the sea, the Atlantic beach east of pad 39A, Banana
//! Creek winding past the runway's south end, the Indian River on the western horizon, and
//! the Shuttle Landing Facility's runway 15/33 laid flat at its 2.5 m on the curved Earth.
//!
//! Heights are world y in the range's home frame (pad 39A at the origin, +Y up there, north
//! −Z, east +X); they fall by `d² / 2R` with distance so the ground follows the sphere.

use std::sync::OnceLock;

use engine::prelude::DVec3;
use engine_terrain::OverlayPaint;

use crate::shuttle::{runway_home, sts133};

/// Earth's radius the range uses, m.
const R: f64 = 6_371_000.0;
/// How far the hand-made ground reaches from the pad, and its blend back into the planet, m.
pub const REACH_M: f64 = 16_000.0;
pub const BLEND_M: f64 = 5_000.0;
/// The runway's paved width and the overruns at each end, m.
pub const RUNWAY_HALF_W: f64 = 0.5 * sts133::RUNWAY_WIDTH_M;
pub const OVERRUN_M: f64 = 305.0;
/// The mown strip either side of the pavement, m.
const MOWN_M: f64 = 150.0;

/// Runway 15/33 in the home frame: threshold of 15, landing direction, across (to the right
/// of a landing on 15), up, length.
#[derive(Debug, Clone, Copy)]
pub struct Strip {
    pub threshold: DVec3,
    pub along: DVec3,
    pub across: DVec3,
    pub up: DVec3,
    pub length: f64,
}

impl Strip {
    /// Distance along the runway from 15's threshold and across from the centre line.
    pub fn local(&self, x: f64, z: f64) -> (f64, f64) {
        let dx = x - self.threshold.x;
        let dz = z - self.threshold.z;
        let (ax, az) = (self.along.x, self.along.z);
        let n = (ax * ax + az * az).sqrt();
        let (ax, az) = (ax / n, az / n);
        (dx * ax + dz * az, dx * -az + dz * ax)
    }

    /// The home-frame point `s` along and `c` across, on the runway's surface plus `lift`.
    pub fn point(&self, s: f64, c: f64, lift: f64) -> DVec3 {
        let (ax, az) = (self.along.x, self.along.z);
        let n = (ax * ax + az * az).sqrt();
        let (ax, az) = (ax / n, az / n);
        let x = self.threshold.x + s * ax - c * az;
        let z = self.threshold.z + s * az + c * ax;
        DVec3::new(x, height(x, z) + lift, z)
    }
}

/// Runway 15/33, worked out once.
pub fn strip() -> Strip {
    static STRIP: OnceLock<Strip> = OnceLock::new();
    *STRIP.get_or_init(|| {
        let (a, b, _, d, up) = runway_home();
        let across = d.cross(up).normalize();
        Strip {
            threshold: a,
            along: d,
            across,
            up,
            length: (b - a).length(),
        }
    })
}

fn smooth(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash(i: i64, j: i64, k: u64) -> f64 {
    let mut h = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ k.wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// Smooth value noise in 0..1 at cells of `cell` m.
fn noise(x: f64, z: f64, cell: f64, k: u64) -> f64 {
    let (fx, fz) = (x / cell, z / cell);
    let (i, j) = (fx.floor() as i64, fz.floor() as i64);
    let (u, v) = (fx - fx.floor(), fz - fz.floor());
    let (u, v) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
    let a = hash(i, j, k);
    let b = hash(i + 1, j, k);
    let c = hash(i, j + 1, k);
    let d = hash(i + 1, j + 1, k);
    a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
}

/// Distance east of the Atlantic shore (negative inland), m: the beach runs north-north-west
/// past the pads, a kilometre and a half east of 39A.
fn shore(x: f64, z: f64) -> f64 {
    let wiggle = 60.0 * (z * 0.0011).sin() + 25.0 * (z * 0.0047 + 0.8).sin();
    x - (1_500.0 + 0.36 * z + wiggle)
}

/// Distance from the middle of Banana Creek, m, and its half width: it winds west to east a
/// kilometre south of the runway's far end, and on to the Banana River.
fn creek(x: f64, z: f64) -> (f64, f64) {
    let mid = 2_350.0 + 420.0 * (x * 0.00042 + 0.6).sin() + 140.0 * (x * 0.0019).sin()
        - 0.08 * (x + 6_000.0);
    let half = 70.0 + 40.0 * noise(x, 0.0, 900.0, 5);
    ((z - mid).abs(), half)
}

/// Distance east of the Indian River's eastern shore, m (negative in the river).
fn indian_river(x: f64, z: f64) -> f64 {
    x - (-13_800.0 + 0.12 * z + 300.0 * (z * 0.0006).sin())
}

/// Height over sea level of the ground at home `(x, z)`, before the Earth's curve.
pub fn height_asl(x: f64, z: f64) -> f64 {
    // Merritt Island: low and flat, scrub ridges and wet hollows.
    let mut h = 1.4
        + 1.1 * (noise(x, z, 700.0, 1) - 0.5)
        + 0.45 * (noise(x, z, 140.0, 2) - 0.5)
        + 0.15 * (noise(x, z, 35.0, 3) - 0.5);
    // Marsh hollows that hold water.
    let marsh = noise(x, z, 1_800.0, 4);
    h -= 1.6 * smooth(0.62, 0.8, marsh);
    // Pad 39A's level ground.
    let r_pad = (x * x + z * z).sqrt();
    h *= smooth(500.0, 1_100.0, r_pad);
    // The dune line and the beach, then the Atlantic's shelf.
    let e = shore(x, z);
    let dune = 3.5 * smooth(-160.0, -60.0, e) * (1.0 - smooth(-40.0, -5.0, e));
    h = h.max(0.0) + dune;
    let beach = smooth(-60.0, 0.0, e);
    h = h * (1.0 - beach) + beach * (1.2 - 0.03 * (e + 60.0));
    if e > 0.0 {
        h = -0.03 * e - 0.004 * e * e.min(800.0) / 10.0 - 0.2;
        h = h.max(-14.0);
    }
    // Banana Creek and the Indian River.
    let (dc, half) = creek(x, z);
    let bank = smooth(half, half + 40.0, dc);
    h = h * bank + (1.0 - bank) * -1.8;
    let ir = indian_river(x, z);
    let shore_w = smooth(-60.0, 80.0, ir);
    h = h * shore_w + (1.0 - shore_w) * -2.5;
    // The runway: the pavement at 2.5 m on a raised bed, the overruns and mown strips sloping
    // gently to the ground round it.
    let s = strip();
    let (along, across) = s.local(x, z);
    let over = (-along).max(along - s.length).max(0.0);
    let off = (across.abs() - RUNWAY_HALF_W).max(0.0);
    let bed = (over.powi(2) + off.powi(2)).sqrt();
    let w = 1.0 - smooth(40.0, 40.0 + MOWN_M + 120.0, bed);
    let flat = sts133::RUNWAY_M - 0.25 * smooth(0.0, 30.0, bed);
    h = h * (1.0 - w) + flat * w;
    // The tow-way to the apron off the north-west end.
    h
}

/// World y of the ground at home `(x, z)`: the height over the sea on the curved Earth.
pub fn height(x: f64, z: f64) -> f64 {
    height_asl(x, z) - (x * x + z * z) / (2.0 * R)
}

/// The ground's paint: the runway's concrete, its overruns and mown strips, the beach's sand,
/// marsh and scrub.
pub fn paint(x: f64, z: f64) -> Option<OverlayPaint> {
    let s = strip();
    let (along, across) = s.local(x, z);
    let inside = (0.0..=s.length).contains(&along);
    let a = across.abs();
    if inside && a <= RUNWAY_HALF_W {
        // Grooved concrete, darker down the middle where the tyres run and at the touchdown
        // zones with their rubber.
        let rubber = (1.0 - smooth(4.0, 18.0, a))
            * (smooth(200.0, 450.0, along) * (1.0 - smooth(900.0, 1_500.0, along))
                + smooth(s.length - 1_500.0, s.length - 900.0, along)
                    * (1.0 - smooth(s.length - 450.0, s.length - 200.0, along)));
        let slab = 0.03 * (noise(along, across, 7.6, 9) - 0.5);
        let g = (0.42 - 0.17 * rubber + slab) as f32;
        return Some(OverlayPaint::layer("concrete", 1.0).tinted([g, g * 0.98, g * 0.95], 0.75));
    }
    let over = (-along).max(along - s.length);
    if over > 0.0 && over < OVERRUN_M && a <= RUNWAY_HALF_W {
        return Some(OverlayPaint::layer("concrete", 1.0).tinted([0.24, 0.235, 0.22], 0.7));
    }
    // Paved shoulders.
    if (-OVERRUN_M..=s.length + OVERRUN_M).contains(&along) && a <= RUNWAY_HALF_W + 15.0 {
        return Some(OverlayPaint::layer("concrete", 0.85).tinted([0.3, 0.29, 0.27], 0.6));
    }
    // The mown grass round the runway.
    let off = (a - RUNWAY_HALF_W).max(0.0);
    let ov = over.max(0.0);
    let bed = (ov * ov + off * off).sqrt();
    if bed < MOWN_M + 40.0 {
        let stripe = if ((along / 25.0).floor() as i64) % 2 == 0 {
            0.0
        } else {
            0.03
        };
        return Some(
            OverlayPaint::layer("grass", 1.0)
                .tinted([0.17 + stripe as f32, 0.24 + stripe as f32, 0.08], 0.55),
        );
    }
    // The beach.
    let e = shore(x, z);
    if e > -70.0 && e < 6.0 {
        return Some(OverlayPaint::layer("sand", 1.0).tinted([0.62, 0.56, 0.44], 0.5));
    }
    if e > -170.0 && e < 6.0 {
        return Some(OverlayPaint::layer("sand", 0.6).tinted([0.33, 0.33, 0.18], 0.4));
    }
    // Marsh round the hollows and along the creek: dark olive needlerush.
    let (dc, half) = creek(x, z);
    let marsh = noise(x, z, 1_800.0, 4);
    if marsh > 0.56 || dc < half + 140.0 || indian_river(x, z) < 160.0 {
        return Some(OverlayPaint::layer("mud", 0.35).tinted([0.16, 0.17, 0.07], 0.65));
    }
    // Saw palmetto and slash pine scrub.
    let k = noise(x, z, 260.0, 7) as f32;
    Some(OverlayPaint::layer("grass", 0.8).tinted([0.09 + 0.05 * k, 0.13 + 0.04 * k, 0.05], 0.6))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_runway_lies_at_its_height_and_the_sea_lies_east() {
        let s = strip();
        for f in [0.0, 0.25, 0.5, 0.75, 1.0] {
            for c in [-40.0, 0.0, 40.0] {
                let p = s.point(f * s.length, c, 0.0);
                let h = height_asl(p.x, p.z);
                assert!((h - sts133::RUNWAY_M).abs() < 0.02, "{f} {c}: {h}");
            }
        }
        assert!(height_asl(4_000.0, 0.0) < -1.0, "sea east");
        assert!(height_asl(0.0, 0.0).abs() < 0.01, "pad level");
        // 15 001 ft long.
        assert!(
            (s.length - sts133::RUNWAY_LENGTH_M).abs() < 15.0,
            "{}",
            s.length
        );
    }
}
