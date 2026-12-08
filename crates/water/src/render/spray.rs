//! Spray off the surf: clumps of white water thrown up where a bore's front turns over or
//! the swash hits a rock, and the fine mist the biggest of them leave hanging.
//!
//! The swash's breaking energy comes back from the GPU a few times a second, a spot per
//! square meter that is breaking ([`SurfSpot`]). Each throws clumps in proportion: forward
//! and up off a bore's front (the water there outruns the wave), nearly straight up off a
//! rock. A small bore's front throws to its own measure: many fine, low drops, not clumps.
//! They fly here on the CPU (a few hundred at most: gravity and the air's drag) and are
//! drawn with the falls' splash cards, so they light, fog and sort as those do. They are a
//! picture only: what falls back does not stir the water again.

use std::sync::Arc;

use engine_core::prelude::*;

use super::FallVertex;
use crate::held::{Ball, Burst, radius_of};
use crate::swash::{Lip, SurfSpot};

/// `FallVertex::uv_speed.w` on a clump flown here (`vs_falls` takes its age from the vertex
/// instead of the clock).
pub(super) const SPRAY_KIND: f32 = 3.0;
/// `FallVertex::uv_speed.w` on a ball of held water (`fall_ball`).
pub(super) const BALL_KIND: f32 = 4.0;
/// `FallVertex::uv_speed.w` on a sheet of thrown water (`fall_sheet`).
pub(super) const SHEET_KIND: f32 = 5.0;
/// `FallVertex::uv_speed.w` on a billow of white water (`fall_burst`).
pub(super) const BURST_KIND: f32 = 6.0;
/// Billows a square meter of water driven hard against rock throws a second: the body of
/// the burst (most of the water a wave throws off a wall leaves as sheets and lumps, a tenth
/// of it as drops: Chen et al. 2023).
const BURST_RATE: f32 = 150.0;
/// Water coming on at rock slower than the first of these, m/s ([`SurfSpot::hit`]), throws
/// no billows, and full measure from the second.
const BURST_FROM: f32 = 0.4;
const BURST_FULL: f32 = 1.2;
/// A billow leaves at up to this many times the speed the water came on at (the water in a
/// wave runs at a third to a half of the wave's own speed, and a wave throws its jet off a
/// rounded rock at one to two times that), and no faster than `BURST_FASTEST` m/s.
const BURST_UP: f32 = 4.0;
const BURST_FASTEST: f32 = 6.5;
/// Most sheets standing at once.
const MOST_SHEETS: usize = 260;
/// Sheets a meter of the line throws a second, where the water is driven together hardest.
const SHEET_RATE: f32 = 16.0;
/// Most clumps and puffs in the air at once.
const MOST: usize = 2600;
/// Spots further than this from the eye throw nothing, m.
const REACH_M: f64 = 80.0;
/// Clumps a square meter of breaking water throws a second, at energy 1.
const RATE: f32 = 13.0;
/// Lips further than this from the eye drop nothing, m (a falling thread is a pixel there).
const LIP_REACH_M: f64 = 40.0;
/// Threads of water a lip (a cell's width of a rock's edge) drops a second while the rock
/// sheds at its hardest.
const LIP_RATE: f32 = 22.0;
/// Most of the clumps in the air that may be water falling from lips.
const MOST_FALLING: usize = 1400;
/// Readbacks further apart than this count as this long, s (a pause, a hitch).
const LONGEST_GAP_S: f32 = 0.3;
/// A thrown sheet leaves at this many times the speed the water was driven together at (a
/// wave on a wall throws its jet at about three times its own speed, more with air trapped
/// under it: Cuomo et al. 2010), and no faster than `SHEET_FASTEST` m/s.
const SHEET_UP: f32 = 2.6;
const SHEET_FASTEST: f32 = 8.2;
/// A clump is drawn out along its flight by what it flies in this long, s (a shutter's blur
/// and the string it leaves as), to at most this many times its own width.
const SMEAR_S: f32 = 1.0 / 14.0;
const SMEAR_MOST: f32 = 3.0;
/// A bore's front throws full clumps when it stands this high, m; a lower one throws finer
/// and lower in proportion, down to `FINEST` of that.
const FULL_BORE_M: f32 = 0.7;
const FINEST: f32 = 0.18;
/// A sheet seen from nearer end-on than this (the cosine between its line and the eye's
/// right) is turned toward the eye, so that a curtain looked along is a plume and not a
/// row of edges.
const SHEET_END_ON: f32 = 0.6;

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
    /// Water falling from a lip of rock ([`Spray::fall`]).
    falls: bool,
    /// How fine a spray it is, 0 (a clump of white water) to 1 (a cluster of drops off a
    /// small bore's front): drawn as drops with little froth between them.
    fine: f32,
    /// A billow of white water off a rock a wave has hit: a jet of froth that lengthens as it
    /// rises, parts into threads and is gone as drops (`fall_burst`).
    billow: bool,
}

/// A sheet of water thrown up along the line where two waves meet, or along a rock's face:
/// a wall of it standing on the line, rising as fast as it left and falling back, torn into
/// fingers along its top and coming apart as it goes (`fall_sheet` draws it; Thürey et al.
/// 2007 throw a row of such sheets along a breaking front).
#[derive(Debug, Clone, Copy)]
struct Sheet {
    /// The middle of its foot (world), on the water.
    at: DVec3,
    /// Along the line it stands on (unit).
    line: Vec3,
    /// How its top drifts, m/s (it leans the way the stronger wave was going).
    lean: Vec3,
    /// Half its width along the line, m.
    half_m: f32,
    /// How fast it left, m/s.
    up: f32,
    age: f32,
    seed: f32,
}

impl Sheet {
    /// Seconds until its top is back on the water.
    fn life(&self) -> f32 {
        2.0 * self.up / 9.81
    }

    /// How high its top stands now, m.
    fn height(&self) -> f32 {
        (self.up * self.age - 4.905 * self.age * self.age).max(0.0)
    }
}

/// The spray in the air.
pub(super) struct Spray {
    drops: Vec<Drop>,
    sheets: Vec<Sheet>,
    /// The list of spots last thrown from (its address: each readback is a new one).
    read: usize,
    /// Seconds since then.
    since: f32,
    /// Where a thrown sheet's fingers stand along its line (a phase, wandering).
    fingers: f32,
    rng: Rng,
}

impl Default for Spray {
    fn default() -> Self {
        Self {
            drops: Vec::new(),
            sheets: Vec::new(),
            read: 0,
            since: 0.0,
            fingers: 0.0,
            rng: Rng::new(0x5B2A7),
        }
    }
}

impl Spray {
    /// Fly what is in the air for `dt` seconds, and if `spots` are new, throw from them and
    /// let water fall from the lips of rock that `shed` (each with how hard, 0..1).
    pub fn step(&mut self, spots: &Arc<Vec<SurfSpot>>, shed: &[(Lip, f32)], eye: DVec3, dt: f32) {
        self.since += dt;
        for d in &mut self.drops {
            d.age += dt;
            if d.age < 0.0 {
                // (Not thrown yet.)
                continue;
            }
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
        for sheet in &mut self.sheets {
            sheet.age += dt;
        }
        self.sheets
            .retain(|s| s.age < s.life() && s.at.distance_squared(eye) < (REACH_M * 1.5).powi(2));
        let read = Arc::as_ptr(spots) as usize;
        if read == self.read {
            return;
        }
        self.read = read;
        let gap = self.since.min(LONGEST_GAP_S);
        self.fingers += gap * 2.0;
        self.since = 0.0;
        self.fall(shed, eye, gap);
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
            // Water driven into a wall or into water coming the other way has nowhere to go
            // but up: it leaves as a sheet standing across the way it was driven, a curtain
            // along a rock's face or along the line where two waves meet (a wall throws its
            // jet at a few times the wave's speed, Cuomo et al. 2010; two bores meeting are
            // each other's wall). The sheet is ragged: it leaves faster in some places along
            // the line than others, and tears into fingers.
            let driven = s.thrown.length();
            let sheet = wall * ((driven - 0.3) / 1.2).clamp(0.0, 1.0);
            let across = if driven > 1e-3 {
                Vec3::new(s.thrown.x, 0.0, s.thrown.y) / driven
            } else {
                Vec3::X
            };
            let line = Vec3::new(-across.z, 0.0, across.x);
            let sheets = SHEET_RATE * sheet * gap * thin;
            let sheets = sheets.floor() as usize + usize::from(self.rng.f32() < sheets.fract());
            for _ in 0..sheets.min(MOST_SHEETS.saturating_sub(self.sheets.len())) {
                let r = &mut self.rng;
                // Ragged along the line: some of it leaves at half the speed of the rest,
                // and narrow tongues go highest.
                let tongue = r.f32();
                let up = (driven * SHEET_UP * r.range(0.85, 1.25) + 0.8)
                    .min(SHEET_FASTEST * (0.55 + 0.45 * tongue * tongue));
                self.sheets.push(Sheet {
                    at: s.at
                        + (line * r.range(-0.5, 0.5) + across * r.range(-0.25, 0.25)).as_dvec3(),
                    line,
                    lean: across * r.range(-0.2, 0.2) * up,
                    half_m: r.range(0.6, 0.95) * (1.0 - 0.45 * tongue * tongue),
                    up,
                    age: 0.0,
                    seed: r.range(0.0, 97.0),
                });
            }
            // The body of the burst: where the water is driven hard at rock, lumps of white
            // water go up with the sheet, a fan of them across the rock's face, slower than
            // the sheet's tongues and falling back the way they came or on over the rock.
            let burst = wall * ((s.hit - BURST_FROM) / (BURST_FULL - BURST_FROM)).clamp(0.0, 1.0);
            let billows = BURST_RATE * burst * s.energy.min(1.5) * gap * thin;
            let billows = billows.floor() as usize + usize::from(self.rng.f32() < billows.fract());
            for _ in 0..billows.min(MOST.saturating_sub(self.drops.len())) {
                let r = &mut self.rng;
                let up = (s.hit * BURST_UP * r.range(0.5, 1.0) + 0.8).min(BURST_FASTEST);
                // A fan: out along the rock's face both ways, back a little the way the
                // water came, or on over the rock.
                let lean = across * r.range(-0.35, 0.25) + line * r.range(-0.45, 0.45);
                self.drops.push(Drop {
                    at: s.at
                        + (line * r.range(-0.55, 0.55) + across * r.range(-0.2, 0.2)).as_dvec3()
                        + DVec3::Y * 0.1,
                    vel: lean * up + Vec3::Y * up,
                    // (They leave one after another until the next reading, not all at
                    // once: lumps born together swell and tear together, a row of twins.)
                    age: -r.range(0.0, gap),
                    // (Gone as threads and drops a little after the top of its flight: what
                    // comes down is spray.)
                    life: (1.2 * up / 9.81).clamp(0.3, 0.8),
                    // (Most of them small, a few big: all of a size, they were a bunch.)
                    radius: (0.06 + 0.13 * r.f32().powi(2)) * (0.75 + 0.3 * s.energy.min(1.5)),
                    seed: r.range(0.0, 97.0),
                    floor: s.at.y,
                    mist: 0.0,
                    falls: false,
                    fine: 0.0,
                    billow: true,
                });
            }
            // Spray is to the measure of what throws it. A bore running at `speed` stands
            // about speed²/g high, and what leaves its roller is drops (millimeters across,
            // flying a few of its own heights at most), not the fistfuls a wave throws off a
            // rock: a knee-high bore fizzes along its front, and only a wave that stands
            // `FULL_BORE_M` or is stopped by a wall throws clumps. The smaller, the more.
            let speed = s.vel.length();
            let measure = (speed * speed / 9.81 / FULL_BORE_M).clamp(FINEST, 1.0);
            let measure = measure + (1.0 - measure) * wall;
            let wanted =
                s.energy * RATE * (1.0 + 0.6 * wall + 2.4 * sheet) * gap * thin / measure.max(0.2);
            let count = wanted.floor() as usize + usize::from(self.rng.f32() < wanted.fract());
            for _ in 0..count {
                let r = &mut self.rng;
                // Off a bore's front: on with the water and up, higher the harder it breaks.
                // Off a rock: up, and back the way it came.
                let lone = r.range(0.9, 2.2) * (0.6 + 0.6 * s.energy.min(1.5));
                let (jitter, vel, up, size) = if r.f32() < sheet {
                    let along = r.range(-0.5, 0.5);
                    // Where along the line this stands, for its fingers (they hold their
                    // places for a moment, then wander).
                    let place = (s.at.x * line.x as f64 + s.at.z * line.z as f64) as f32 + along;
                    let finger = 0.65
                        + 0.35
                            * (place * 4.3 + self.fingers).sin()
                            * (place * 1.9 - 0.6 * self.fingers).cos()
                        + 0.25 * r.range(-1.0, 1.0);
                    let up =
                        (lone * 0.5 + driven * SHEET_UP * finger.max(0.2)).min(SHEET_FASTEST + 1.0);
                    let lean = across * r.range(-0.22, 0.22) + line * r.range(-0.08, 0.08);
                    // (What a sheet sheds is finer than a bore's clumps.)
                    (
                        line * along + across * r.range(-0.1, 0.1),
                        lean * up + Vec3::Y * up,
                        up,
                        0.7,
                    )
                } else {
                    // A bore's own front throws to its own measure: low, and on ahead of
                    // it (drops leave a roller at up to one and a half times the bore's
                    // speed, between skimming and nearly upright: Wüthrich, Shi and
                    // Chanson 2021).
                    let up = lone * measure.powf(0.35) + 3.4 * wall * r.f32();
                    let on = r.range(0.5, 1.0) + 0.5 * (1.0 - measure) * r.f32();
                    let along = Vec3::new(s.vel.x, 0.0, s.vel.y) * (on - 1.1 * wall);
                    let side = Vec3::new(r.range(-0.5, 0.5), 0.0, r.range(-0.5, 0.5))
                        * (0.4 + 0.3 * speed);
                    let jitter = Vec3::new(r.range(-0.5, 0.5), 0.0, r.range(-0.5, 0.5));
                    (
                        jitter,
                        along + side + Vec3::Y * up,
                        up,
                        0.8 * measure.powf(0.7),
                    )
                };
                self.drops.push(Drop {
                    // (A bore's drops leave the top of its roller, a hand over the water.)
                    at: s.at
                        + jitter.as_dvec3()
                        + DVec3::Y * (0.05 + 0.07 * (1.0 - measure) as f64),
                    vel,
                    age: 0.0,
                    // Up and down again, the air holding it back a little.
                    life: (2.3 * up / 9.81).clamp(0.3 * measure.max(0.5), 1.8),
                    radius: r.range(0.07, 0.19) * (0.8 + 0.35 * s.energy.min(1.5)) * size,
                    seed: r.range(0.0, 97.0),
                    floor: s.at.y,
                    mist: 0.0,
                    falls: false,
                    fine: 1.0 - measure,
                    billow: false,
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
                    falls: false,
                    fine: 0.0,
                    billow: false,
                });
            }
        }
    }

    /// Water falling free from rock a wave has been over: off each lip that sheds, threads
    /// of white water that leave the edge at a walk, the way the stone sent them, and fall to
    /// the ledge or the sea below (for `gap` seconds' worth). A lip sheds in pulses, here and
    /// there along the edge, as the film on the tread behind it gathers into rills.
    fn fall(&mut self, shed: &[(Lip, f32)], eye: DVec3, gap: f32) {
        let mut falling = self.drops.iter().filter(|d| d.falls).count();
        for (lip, strength) in shed {
            if falling >= MOST_FALLING || self.drops.len() >= MOST {
                break;
            }
            let far = lip.at.distance(eye);
            if far > LIP_REACH_M {
                continue;
            }
            // (Rills hold their places along an edge for a while: a lip by where it is.)
            let place = (lip.at.x * 7.3 + lip.at.z * 5.1) as f32;
            let rill = 0.5 + 0.5 * (place * 3.1 + self.fingers * 0.35).sin();
            let thin = (1.0 - (far / LIP_REACH_M) as f32).clamp(0.2, 1.0);
            let wanted = LIP_RATE * strength * rill * rill * gap * thin;
            let count = wanted.floor() as usize + usize::from(self.rng.f32() < wanted.fract());
            let out = Vec3::new(lip.out.x, 0.0, lip.out.y);
            let along = Vec3::new(-out.z, 0.0, out.x);
            for _ in 0..count {
                let r = &mut self.rng;
                // Off a tread a few millimeters of water leave at a few decimeters a second.
                let speed = r.range(0.25, 0.6) * (0.6 + 0.4 * strength);
                let fall_s = (2.0 * lip.drop / 9.81).sqrt();
                self.drops.push(Drop {
                    at: lip.at + (along * r.range(-0.04, 0.04) + out * 0.02).as_dvec3(),
                    vel: out * speed + along * r.range(-0.05, 0.05),
                    age: 0.0,
                    life: fall_s * 1.15 + 0.03,
                    radius: r.range(0.012, 0.026) * (0.8 + 0.4 * strength),
                    seed: r.range(0.0, 97.0),
                    floor: lip.at.y - lip.drop as f64,
                    mist: 0.0,
                    falls: true,
                    fine: 0.0,
                    billow: false,
                });
                falling += 1;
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
                falls: false,
                fine: 0.0,
                billow: false,
            });
        }
    }

    /// Clumps, puffs and sheets in the air.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.drops.len() + self.sheets.len()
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
        // The sheets first: the clumps thrown with them fly before and behind.
        for s in &self.sheets {
            let h = s.height();
            if h < 0.03 {
                continue;
            }
            let t = s.age / s.life();
            let foot = rel(s.at);
            let top = foot + Vec3::Y * h + s.lean * s.age;
            // Looked along, it is turned part of the way to face the eye.
            let level = Vec3::new(right.x, 0.0, right.z).normalize_or_zero();
            let facing = s.line.dot(level);
            let turn = (SHEET_END_ON - facing.abs()).max(0.0) * 1.5;
            let line = (s.line * if facing < 0.0 { -1.0 } else { 1.0 } + level * turn)
                .normalize_or(s.line);
            // A little wider at its top than at its foot: it fans out as it rises.
            let corner = |cx: f32, cy: f32| FallVertex {
                rel_q: (if cy > 0.5 {
                    top + line * (cx * s.half_m * 1.2)
                } else {
                    foot + line * (cx * s.half_m)
                })
                .extend(0.0)
                .to_array(),
                normal_frac: [cx, cy, h, 0.92],
                across_side: [s.half_m, 0.0, 0.0, t],
                uv_speed: [s.seed, 0.0, 0.0, SHEET_KIND],
                edge: [foot.y, 0.0, 0.0, 0.0],
            };
            out.extend_from_slice(&[
                corner(-1.0, 0.0),
                corner(1.0, 0.0),
                corner(-1.0, 1.0),
                corner(-1.0, 1.0),
                corner(1.0, 0.0),
                corner(1.0, 1.0),
            ]);
        }
        for d in self.drops.iter().filter(|d| d.age >= 0.0) {
            let at = rel(d.at);
            let floor = rel(DVec3::new(d.at.x, d.floor, d.at.z)).y;
            let t = (d.age / d.life).clamp(0.0, 1.0);
            let (r, density, across, kind) = if d.mist > 0.0 {
                // Swelling and thinning: in over the first tenth, out over the rest.
                let fade = (t * 10.0).min(1.0) * (1.0 - t) * (1.0 - t);
                (d.radius * (0.7 + 1.1 * t), d.mist * fade, 0.0, 1.0)
            } else if d.billow {
                // (It hardly swells: swelling to three times its size as it tore, each was
                // a brush stroke hung in the air.)
                (d.radius * (1.0 + 0.7 * t), 0.97, t, BURST_KIND)
            } else {
                (d.radius, 0.9, t, SPRAY_KIND)
            };
            // A clump is drawn out along its flight as seen on the card: thrown water leaves
            // as fingers and ligaments, not balls.
            let flight = Vec2::new(d.vel.dot(right), d.vel.dot(up));
            let speed = flight.length();
            let (long, wide) = if d.mist > 0.0 || speed < 1e-3 {
                (up * r, right * r)
            } else {
                let dir = flight / speed;
                // (Fine drops are specks: drawn out like a clump, each cluster of them
                // was a needle, and a bore's front a row of bristles.)
                // (A billow is a jet, longer the longer it has flown, its head faster than
                // its tail: drawn out by its speed alone, it was a ball at the top of its
                // flight.)
                let stretch = if d.billow {
                    (0.6 + speed * SMEAR_S / r).min(1.3 + 0.9 * t)
                } else {
                    (speed * SMEAR_S / r).min(SMEAR_MOST) * (1.0 - 0.75 * d.fine)
                };
                (
                    (right * dir.x + up * dir.y) * r * (1.0 + stretch),
                    (right * dir.y - up * dir.x) * r,
                )
            };
            // (A billow's strands lie along its flight: the way it flies, on its card.)
            let fly = if speed < 1e-3 {
                Vec2::Y
            } else {
                flight / speed
            };
            let corner = |cx: f32, cy: f32| FallVertex {
                rel_q: (at + wide * cx + long * cy).extend(0.0).to_array(),
                normal_frac: [cx, cy, r, density],
                across_side: if d.billow {
                    [fly.x, fly.y, 0.0, across]
                } else {
                    [d.fine, 0.0, 0.0, across]
                },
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
            thrown: Vec2::ZERO,
            hit: 0.0,
        }
    }

    #[test]
    fn a_wave_hitting_rock_throws_billows_and_a_roller_does_not() {
        // A third of a second at one spot against a wall, by how fast the water came on:
        // how fast each billow left.
        let billows = |hit: f32| {
            let mut spray = Spray::default();
            let mut read = Vec::new();
            for _ in 0..3 {
                let spots = Arc::new(vec![SurfSpot {
                    thrown: Vec2::new(0.6, 0.0),
                    hit,
                    ..spot(1.0, 1.0)
                }]);
                read.push(spots.clone());
                for _ in 0..3 {
                    spray.step(&spots, &[], DVec3::ZERO, 1.0 / 30.0);
                }
            }
            spray
                .drops
                .iter()
                .filter(|d| d.billow)
                .map(|d| d.vel.y + 9.81 * d.age.max(0.0))
                .collect::<Vec<_>>()
        };
        // A roller's front meets the backwash at a walk: spray, no body.
        assert!(billows(0.35).is_empty());
        // Water coming on at 1.5 m/s: lumps by the dozen to the meter, thrown three quarters
        // of a meter to two meters up (3.8 to 6.5 m/s, less what the air has taken).
        let hard = billows(1.5);
        assert!((12..=70).contains(&hard.len()), "{} billows", hard.len());
        for up in &hard {
            assert!((3.0..=6.6).contains(up), "a billow left at {up} m/s");
        }
    }

    #[test]
    fn breaking_water_throws_clumps_that_fall_back() {
        let mut spray = Spray::default();
        // (Each reading is told from the last by its address: all are kept, so none shares one.)
        let mut read = Vec::new();
        // A second of a bore breaking hard on one square meter, read ten times.
        for _ in 0..10 {
            let spots = Arc::new(vec![spot(1.2, 0.0)]);
            read.push(spots.clone());
            for _ in 0..3 {
                spray.step(&spots, &[], DVec3::ZERO, 1.0 / 30.0);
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
            spray.step(&quiet, &[], DVec3::ZERO, 1.0 / 30.0);
        }
        assert_eq!(spray.len(), 0);
    }

    #[test]
    fn a_small_bore_throws_fine_low_spray_and_a_rock_still_throws_clumps() {
        // A second of breaking at one spot, by how fast the water runs there and how much of
        // it is against a wall: (how many were thrown, their mean width, how high the
        // highest got over the water, how fine they are drawn).
        let thrown = |speed: f32, wall: f32| {
            let mut spray = Spray::default();
            let mut read = Vec::new();
            let (mut count, mut width, mut top, mut fine) = (0usize, 0.0, 0.0f64, 0.0);
            for _ in 0..10 {
                let spots = Arc::new(vec![SurfSpot {
                    vel: Vec2::new(speed, 0.0),
                    ..spot(1.0, wall)
                }]);
                read.push(spots.clone());
                for _ in 0..3 {
                    let before = spray.drops.len();
                    spray.step(&spots, &[], DVec3::ZERO, 1.0 / 30.0);
                    let new = &spray.drops[before.min(spray.drops.len())..];
                    for d in new.iter().filter(|d| d.mist == 0.0 && d.age == 0.0) {
                        count += 1;
                        width += d.radius;
                        fine += d.fine;
                    }
                    for d in spray.drops.iter().filter(|d| d.mist == 0.0) {
                        top = top.max(d.at.y - d.floor);
                    }
                }
            }
            (count, width / count as f32, top, fine / count as f32)
        };
        let (few, wide, high, coarse) = thrown(2.8, 0.0);
        let (many, narrow, low, fine) = thrown(1.1, 0.0);
        // A bore a hand high: several times the drops, a third the size, no higher over
        // the water than a little over its own height (they leave from the top of it).
        assert!(many > 2 * few, "{many} against {few}");
        assert!(narrow < 0.45 * wide, "{narrow} m against {wide} m");
        assert!(low < 0.25 && low < 0.75 * high, "{low} m against {high} m");
        assert!(fine > 0.7 && coarse < 0.05, "{fine} against {coarse}");
        // The same water stopped by a rock is thrown as clumps, whatever its speed.
        let (_, rock, _, rock_fine) = thrown(1.1, 1.0);
        assert!(
            rock > 0.8 * wide && rock_fine < 0.05,
            "{rock} m, {rock_fine}"
        );
    }

    #[test]
    fn two_waves_meeting_throw_a_curtain_along_their_line() {
        let mut spray = Spray::default();
        let mut read = Vec::new();
        // Half a second of two waves driven together along x at 2.5 m/s, over 6 m of z.
        for _ in 0..5 {
            let spots = Arc::new(
                (0..6)
                    .map(|k| SurfSpot {
                        at: DVec3::new(4.0, 1.0, k as f64),
                        vel: Vec2::ZERO,
                        energy: 1.5,
                        wall: 1.0,
                        thrown: Vec2::new(2.5, 0.0),
                        hit: 2.5 * 0.55,
                    })
                    .collect::<Vec<_>>(),
            );
            read.push(spots.clone());
            for _ in 0..3 {
                spray.step(&spots, &[], DVec3::ZERO, 1.0 / 30.0);
            }
        }
        let clumps: Vec<_> = spray.drops.iter().filter(|d| d.mist == 0.0).collect();
        assert!(clumps.len() > 80, "{} clumps", clumps.len());
        // A sheet standing on the line: thin across it, as long as the line, and going up
        // well over a meter (2.5 m/s driven together leaves at 6 to 8 m/s).
        let off = clumps.iter().map(|d| (d.at.x - 4.0).abs()).sum::<f64>() / clumps.len() as f64;
        assert!(off < 0.35, "{off} m off the line on average");
        let (lo, hi) = clumps.iter().fold((f64::MAX, f64::MIN), |(lo, hi), d| {
            (lo.min(d.at.z), hi.max(d.at.z))
        });
        assert!(lo < 0.0 && hi > 5.0, "the curtain runs from {lo} to {hi}");
        let top = clumps
            .iter()
            .map(|d| d.vel.y + 9.81 * d.age)
            .fold(0.0, f32::max);
        assert!((3.0..9.5).contains(&top), "thrown up at {top} m/s at most");
        // And the sheets themselves stand on it: a few to the meter, along the line, a
        // meter high or so at their highest, and gone when they have fallen back.
        assert!(
            (10..=90).contains(&spray.sheets.len()),
            "{} sheets",
            spray.sheets.len()
        );
        for sheet in &spray.sheets {
            assert!(sheet.line.x.abs() < 1e-3 && (sheet.line.z.abs() - 1.0).abs() < 1e-3);
            assert!((sheet.at.x - 4.0).abs() < 0.26);
            let peak = sheet.up * sheet.up / (2.0 * 9.81);
            assert!((0.9..3.6).contains(&peak), "a sheet {peak} m high");
        }
        // Ragged: its tongues stand well over the rest of it.
        let (low, high) = spray.sheets.iter().fold((f32::MAX, 0.0f32), |(lo, hi), s| {
            (lo.min(s.up), hi.max(s.up))
        });
        assert!(high > 1.3 * low, "sheets leave at {low} to {high} m/s");
        // Looked along (the eye's right across the line), a sheet is turned to the eye:
        // its card is as wide on the screen as it is seen from the side, or nearly.
        let mut end_on = Vec::new();
        spray.cards(|p| p.as_vec3(), Vec3::X, Vec3::Y, &mut end_on);
        let first: Vec<_> = end_on
            .iter()
            .filter(|v| v.uv_speed[3] == SHEET_KIND)
            .take(2)
            .collect();
        let wide = (first[1].rel_q[0] - first[0].rel_q[0]).abs();
        let long = (first[1].rel_q[2] - first[0].rel_q[2]).abs();
        assert!(
            wide > 0.5 * long,
            "{wide} m across the eye for {long} m along it"
        );
        let mut cards = Vec::new();
        spray.cards(|p| p.as_vec3(), Vec3::X, Vec3::Y, &mut cards);
        let sheets = cards.iter().filter(|v| v.uv_speed[3] == SHEET_KIND).count();
        assert!(sheets > 0 && sheets % 6 == 0);
        let quiet = Arc::new(Vec::new());
        for _ in 0..60 {
            spray.step(&quiet, &[], DVec3::ZERO, 1.0 / 30.0);
        }
        assert!(spray.sheets.is_empty());
    }

    #[test]
    fn calm_water_and_far_water_throw_nothing() {
        let mut spray = Spray::default();
        for _ in 0..10 {
            let spots = Arc::new(vec![spot(SurfSpot::LEAST * 0.5, 0.0)]);
            spray.step(&spots, &[], DVec3::ZERO, 0.1);
            let spots = Arc::new(vec![spot(1.5, 1.0)]);
            spray.step(&spots, &[], DVec3::new(500.0, 0.0, 0.0), 0.1);
        }
        assert_eq!(spray.len(), 0);
    }

    #[test]
    fn water_falls_from_a_shedding_lip_to_what_lies_below() {
        let lip = Lip {
            at: DVec3::new(2.0, 0.6, 1.0),
            out: Vec2::X,
            drop: 0.3,
        };
        let mut spray = Spray::default();
        let (mut most, mut lowest, mut furthest) = (0, f64::MAX, 0.0f64);
        // (A new readback each frame: the last one still stands when it is made.)
        let mut read = Arc::new(Vec::new());
        for _ in 0..90 {
            let next = Arc::new(Vec::new());
            spray.step(&next, &[(lip, 1.0)], DVec3::ZERO, 1.0 / 30.0);
            read = next;
            most = most.max(spray.drops.len());
            for d in &spray.drops {
                assert!(d.falls && d.vel.y <= 0.0, "{d:?}");
                lowest = lowest.min(d.at.y);
                furthest = furthest.max(d.at.x - lip.at.x);
            }
        }
        // Threads in the air all the while, each gone where it lands: 0.3 m down, a hand or
        // so out from the edge.
        assert!((1..40).contains(&most), "{most} in the air");
        assert!(
            (0.2..0.36).contains(&(lip.at.y - lowest)),
            "fell to {lowest}"
        );
        assert!((0.04..0.25).contains(&furthest), "{furthest} m out");
        // A rock that sheds no more, and one far off, drop nothing.
        for _ in 0..30 {
            let next = Arc::new(Vec::new());
            spray.step(&next, &[], DVec3::ZERO, 1.0 / 30.0);
            read = next;
        }
        assert_eq!(spray.len(), 0);
        let next = Arc::new(Vec::new());
        spray.step(&next, &[(lip, 1.0)], DVec3::new(90.0, 0.0, 0.0), 0.1);
        assert_eq!(spray.len(), 0);
        drop(read);
    }
}
