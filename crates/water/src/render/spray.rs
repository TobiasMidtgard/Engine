//! Spray off the surf: clumps of white water thrown up where a bore's front turns over or
//! the swash hits a rock, and the fine mist the biggest of them leave hanging.
//!
//! The swash's breaking energy comes back from the GPU a few times a second, a spot per
//! square meter that is breaking ([`SurfSpot`]). Each throws clumps in proportion: forward
//! and up off a bore's front (the water there outruns the wave), nearly straight up off a
//! rock. They fly here on the CPU (a few hundred at most: gravity and the air's drag) and are
//! drawn with the falls' splash cards, so they light, fog and sort as those do. They are a
//! picture only: what falls back does not stir the water again.

use std::sync::Arc;

use engine_core::prelude::*;

use super::FallVertex;
use crate::held::{Ball, Burst, radius_of};
use crate::swash::SurfSpot;

/// `FallVertex::uv_speed.w` on a clump flown here (`vs_falls` takes its age from the vertex
/// instead of the clock).
pub(super) const SPRAY_KIND: f32 = 3.0;
/// `FallVertex::uv_speed.w` on a ball of held water (`fall_ball`).
pub(super) const BALL_KIND: f32 = 4.0;
/// Most clumps and puffs in the air at once.
const MOST: usize = 1500;
/// Spots further than this from the eye throw nothing, m.
const REACH_M: f64 = 80.0;
/// Clumps a square meter of breaking water throws a second, at energy 1.
const RATE: f32 = 12.0;
/// Readbacks further apart than this count as this long, s (a pause, a hitch).
const LONGEST_GAP_S: f32 = 0.3;

#[derive(Debug, Clone, Copy)]
struct Drop {
    at: DVec3,
    vel: Vec3,
    age: f32,
    life: f32,
    radius: f32,
    seed: f32,
    /// The water's height where it was thrown (world): gone when it falls back to it.
    floor: f64,
    /// A mist puff's density (0: a clump of white water).
    mist: f32,
}

/// The spray in the air.
pub(super) struct Spray {
    drops: Vec<Drop>,
    /// The list of spots last thrown from (its address: each readback is a new one).
    read: usize,
    /// Seconds since then.
    since: f32,
    rng: Rng,
}

impl Default for Spray {
    fn default() -> Self {
        Self {
            drops: Vec::new(),
            read: 0,
            since: 0.0,
            rng: Rng::new(0x5B2A7),
        }
    }
}

impl Spray {
    /// Fly what is in the air for `dt` seconds and throw from `spots` if they are new.
    pub fn step(&mut self, spots: &Arc<Vec<SurfSpot>>, eye: DVec3, dt: f32) {
        self.since += dt;
        for d in &mut self.drops {
            d.age += dt;
            if d.mist > 0.0 {
                // A puff drifts on what threw it and rises a little as it spreads.
                d.vel *= (-1.6 * dt).exp();
                d.vel.y += 0.25 * dt;
            } else {
                d.vel.y -= 9.81 * dt;
                d.vel *= (-0.9 * dt).exp();
            }
            d.at += (d.vel * dt).as_dvec3();
        }
        self.drops.retain(|d| {
            d.age < d.life
                && (d.mist > 0.0 || d.at.y > d.floor - 0.05)
                && d.at.distance_squared(eye) < (REACH_M * 1.5).powi(2)
        });
        let read = Arc::as_ptr(spots) as usize;
        if read == self.read {
            return;
        }
        self.read = read;
        let gap = self.since.min(LONGEST_GAP_S);
        self.since = 0.0;
        for s in spots.iter() {
            if self.drops.len() >= MOST {
                break;
            }
            let far = s.at.distance(eye);
            if far > REACH_M || s.energy < SurfSpot::LEAST {
                continue;
            }
            // Fewer far off, where a clump is a pixel.
            let thin = (1.0 - (far / REACH_M) as f32).clamp(0.15, 1.0);
            let wall = s.wall.clamp(0.0, 1.0);
            let wanted = s.energy * RATE * (1.0 + 0.6 * wall) * gap * thin;
            let count = wanted.floor() as usize + usize::from(self.rng.f32() < wanted.fract());
            let speed = s.vel.length();
            for _ in 0..count {
                let r = &mut self.rng;
                let jitter = Vec3::new(r.range(-0.5, 0.5), 0.0, r.range(-0.5, 0.5));
                // Off a bore's front: on with the water and up, higher the harder it breaks.
                // Off a rock: up, and back the way it came.
                let up = r.range(0.9, 2.2) * (0.6 + 0.6 * s.energy.min(1.5)) + 3.4 * wall * r.f32();
                let along = Vec3::new(s.vel.x, 0.0, s.vel.y) * (r.range(0.5, 1.0) - 1.1 * wall);
                let side =
                    Vec3::new(r.range(-0.5, 0.5), 0.0, r.range(-0.5, 0.5)) * (0.4 + 0.3 * speed);
                let vel = along + side + Vec3::Y * up;
                self.drops.push(Drop {
                    at: s.at + jitter.as_dvec3() + DVec3::Y * 0.05,
                    vel,
                    age: 0.0,
                    // Up and down again, the air holding it back a little.
                    life: (2.3 * up / 9.81).clamp(0.3, 1.6),
                    radius: r.range(0.13, 0.28) * (0.8 + 0.35 * s.energy.min(1.5)),
                    seed: r.range(0.0, 97.0),
                    floor: s.at.y,
                    mist: 0.0,
                });
            }
            // The hardest breaking leaves a haze of fine drops over the water.
            let hazy = (s.energy - 0.7).max(0.0) + 0.6 * wall * s.energy;
            if self.rng.f32() < hazy * 2.2 * gap * thin {
                let r = &mut self.rng;
                self.drops.push(Drop {
                    at: s.at + Vec3::new(r.range(-0.4, 0.4), 0.25, r.range(-0.4, 0.4)).as_dvec3(),
                    vel: Vec3::new(s.vel.x, 0.0, s.vel.y) * 0.5 + Vec3::Y * r.range(0.3, 0.8),
                    age: 0.0,
                    life: r.range(1.4, 2.4),
                    radius: r.range(0.45, 0.8),
                    seed: r.range(0.0, 97.0),
                    floor: s.at.y,
                    mist: r.range(0.1, 0.2),
                });
            }
        }
    }

    /// Water landing (`crate::held`): a crown of clumps thrown out and up from where it
    /// goes in, most of them on with it, and the mist it leaves.
    pub fn burst(&mut self, b: &Burst) {
        let speed = b.velocity.length().clamp(2.0, 14.0);
        let on = Vec3::new(b.velocity.x, 0.0, b.velocity.z);
        let r = radius_of(b.volume_m3);
        let count = ((90.0 * b.volume_m3.max(0.0).powf(0.67)) as usize).clamp(10, 260);
        for k in 0..count {
            if self.drops.len() >= MOST {
                break;
            }
            let rng = &mut self.rng;
            let a = rng.range(0.0, std::f32::consts::TAU);
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            // A crown: the rim leaves fast and low, the middle slower and high.
            let ring = rng.f32().sqrt();
            let up = (1.15 - 0.6 * ring) * rng.range(0.45, 1.0) * speed * 0.7;
            let away = (0.25 + 0.75 * ring) * rng.range(0.5, 1.0) * speed * 0.5;
            // One in eight is fine mist that hangs.
            let mist = if k % 8 == 0 { rng.range(0.1, 0.2) } else { 0.0 };
            self.drops.push(Drop {
                at: b.at + (out * (ring * r)).as_dvec3() + DVec3::Y * 0.05,
                vel: if mist > 0.0 {
                    out * away * 0.3 + on * 0.2 + Vec3::Y * rng.range(0.4, 1.2)
                } else {
                    out * away + on * 0.5 + Vec3::Y * up
                },
                age: 0.0,
                life: if mist > 0.0 {
                    rng.range(1.6, 2.8)
                } else {
                    (2.3 * up / 9.81).clamp(0.4, 2.2)
                },
                radius: if mist > 0.0 {
                    rng.range(0.5, 0.9) * (0.6 + 0.4 * r)
                } else {
                    rng.range(0.13, 0.34)
                },
                seed: rng.range(0.0, 97.0),
                floor: b.at.y,
                mist,
            });
        }
    }

    /// Clumps and puffs in the air.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.drops.len()
    }

    /// The cards for what is in the air: camera-facing (`right`, `up`), relative to the
    /// camera (`rel`).
    pub fn cards(
        &self,
        rel: impl Fn(DVec3) -> Vec3,
        right: Vec3,
        up: Vec3,
        out: &mut Vec<FallVertex>,
    ) {
        for d in &self.drops {
            let at = rel(d.at);
            let floor = rel(DVec3::new(d.at.x, d.floor, d.at.z)).y;
            let t = (d.age / d.life).clamp(0.0, 1.0);
            let (r, density, across, kind) = if d.mist > 0.0 {
                // Swelling and thinning: in over the first tenth, out over the rest.
                let fade = (t * 10.0).min(1.0) * (1.0 - t) * (1.0 - t);
                (d.radius * (0.7 + 1.1 * t), d.mist * fade, 0.0, 1.0)
            } else {
                (d.radius, 0.9, t, SPRAY_KIND)
            };
            let corner = |cx: f32, cy: f32| FallVertex {
                rel_q: (at + (right * cx + up * cy) * r).extend(0.0).to_array(),
                normal_frac: [cx, cy, r, density],
                across_side: [0.0, 0.0, 0.0, across],
                uv_speed: [d.seed, 0.0, 0.0, kind],
                edge: [floor, 0.0, 0.0, 0.0],
            };
            out.extend_from_slice(&[
                corner(-1.0, -1.0),
                corner(1.0, -1.0),
                corner(-1.0, 1.0),
                corner(-1.0, 1.0),
                corner(1.0, -1.0),
                corner(1.0, 1.0),
            ]);
        }
    }
}

/// The cards for balls of held water: camera-facing (`right`, `up`), relative to the camera
/// (`rel`), the farthest first.
pub(super) fn ball_cards(
    balls: &[Ball],
    rel: impl Fn(DVec3) -> Vec3,
    right: Vec3,
    up: Vec3,
    out: &mut Vec<FallVertex>,
) {
    let mut placed: Vec<(Vec3, &Ball)> = balls.iter().map(|b| (rel(b.at), b)).collect();
    placed.sort_by(|a, b| b.0.length_squared().total_cmp(&a.0.length_squared()));
    for (at, b) in placed {
        // Drawn out along its flight as seen on the card.
        let flight = Vec2::new(b.velocity.dot(right), b.velocity.dot(up));
        let speed = flight.length();
        let dir = if speed > 1e-3 {
            flight / speed
        } else {
            Vec2::Y
        };
        let stretch = (speed * 0.035).min(0.4);
        // A third wider than the ball, for its lobes, and longer for its stretch.
        let r = b.radius * 1.3 * (1.0 + stretch);
        let floor = rel(DVec3::new(b.at.x, b.floor.max(b.at.y - 1e3), b.at.z)).y;
        let corner = |cx: f32, cy: f32| FallVertex {
            rel_q: (at + (right * cx + up * cy) * r).extend(0.0).to_array(),
            normal_frac: [
                cx * (1.0 + stretch),
                cy * (1.0 + stretch),
                r / (1.0 + stretch),
                1.0,
            ],
            across_side: [dir.x, dir.y, stretch, b.wobble],
            uv_speed: [b.seed, 0.0, 0.0, BALL_KIND],
            edge: [floor, 0.0, 0.0, 0.0],
        };
        out.extend_from_slice(&[
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(-1.0, 1.0),
            corner(-1.0, 1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(energy: f32, wall: f32) -> SurfSpot {
        SurfSpot {
            at: DVec3::new(4.0, 1.0, -3.0),
            vel: Vec2::new(2.5, 0.0),
            energy,
            wall,
        }
    }

    #[test]
    fn breaking_water_throws_clumps_that_fall_back() {
        let mut spray = Spray::default();
        // A second of a bore breaking hard on one square meter, read ten times.
        for _ in 0..10 {
            let spots = Arc::new(vec![spot(1.2, 0.0)]);
            for _ in 0..3 {
                spray.step(&spots, DVec3::ZERO, 1.0 / 30.0);
            }
        }
        let thrown = spray.len();
        assert!((3..60).contains(&thrown), "{thrown} clumps in the air");
        let mut cards = Vec::new();
        spray.cards(|p| p.as_vec3(), Vec3::X, Vec3::Y, &mut cards);
        assert_eq!(cards.len(), thrown * 6);
        // On with the bore, over the water it left.
        let clumps: Vec<_> = spray.drops.iter().filter(|d| d.mist == 0.0).collect();
        assert!(clumps.iter().all(|d| d.at.y > d.floor - 0.05));
        let mean_x = clumps.iter().map(|d| d.at.x).sum::<f64>() / clumps.len() as f64;
        assert!(mean_x > 4.0, "thrown back from the bore: {mean_x}");
        // Nothing new: all of it has come down or thinned away three seconds on.
        let quiet = Arc::new(Vec::new());
        for _ in 0..90 {
            spray.step(&quiet, DVec3::ZERO, 1.0 / 30.0);
        }
        assert_eq!(spray.len(), 0);
    }

    #[test]
    fn calm_water_and_far_water_throw_nothing() {
        let mut spray = Spray::default();
        for _ in 0..10 {
            let spots = Arc::new(vec![spot(SurfSpot::LEAST * 0.5, 0.0)]);
            spray.step(&spots, DVec3::ZERO, 0.1);
            let spots = Arc::new(vec![spot(1.5, 1.0)]);
            spray.step(&spots, DVec3::new(500.0, 0.0, 0.0), 0.1);
        }
        assert_eq!(spray.len(), 0);
    }
}
