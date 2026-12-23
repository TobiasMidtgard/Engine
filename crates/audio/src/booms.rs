//! Sonic booms: anything big flying faster than sound (a returning booster, a jet, a ship
//! coming down through the air) drags a Mach cone behind it, and where the cone sweeps over the
//! listener they hear its N-wave: a sudden rise in pressure, a straight fall through to as far
//! below, and a sudden return. Heard as a sharp double "boom-boom" (the bow shock and the tail
//! shock), then the rumble of its echoes off the land.
//!
//! * **When**: each frame, for every body with a [`Velocity`] over [`FASTEST_SUBSONIC`] m/s,
//!   whether the listener is inside its cone, from the body's speed through the air at its
//!   height (`Env::air`: the speed of sound and the wind there). Crossing in is the boom
//!   arriving now (the cone already is the wavefront's sweep), so it plays with no further
//!   propagation delay, placed where the shock left the body.
//! * **How strong and how long** (Carlson's simplified sonic-boom method, NASA SP-1122, 1978):
//!   the peak overpressure grows with the body's length `l` as `l^(3/4)` and falls with the
//!   slant distance `r` as `r^(-3/4)`, scaled by the geometric mean of the air pressure at the
//!   body and at the listener and by `(M^2-1)^(1/8)`; the N-wave lasts in proportion to
//!   `M / (M^2-1)^(3/8) * l^(3/4) * r^(1/4)`. Calibrated on Concorde (62 m, Mach 2 at 17 km:
//!   about 93 Pa and 0.3 s on the ground).
//! * The length is the body's [`Collider`] extent (at least [`SHORTEST_M`]: bullets crack in
//!   `shots.rs`). Air too thin at the body (above some 45 km) makes no boom heard.
//!
//! The rise is a few milliseconds near and slower far off (turbulence and absorption round
//! the shock fronts), and very loud booms are rounded by the loudest the mixer can give.

use std::collections::HashMap;

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::Env;
use engine_world::physics::{Collider, ColliderShape, Velocity};

use crate::dsp::{Biquad, Noise, decay_coef};
use crate::mixer::Sound;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Bodies slower than this are not looked at, m/s.
pub const FASTEST_SUBSONIC: f32 = 250.0;
/// Bodies shorter than this make no boom here, m.
pub const SHORTEST_M: f32 = 2.0;
/// Air thinner than this at the body carries no boom we hear, kg/m³.
const THINNEST: f32 = 0.002;
/// Overpressure that plays at full scale, Pa (a low fighter pass); quieter booms play by
/// [`level`].
const FULL_PA: f32 = 600.0;

/// The level a boom of `pa` Pa plays at (0..1): loudness grows slower than pressure, so a
/// Concorde-sized boom is about a third of a low pass.
pub fn level(pa: f32) -> f32 {
    (pa / FULL_PA).clamp(0.0, 1.0).powf(0.6)
}

/// The peak overpressure (Pa) and the N-wave's length (s) at slant distance `r_m` from a body
/// `l_m` long at Mach `mach`, the air pressure `p_body` Pa at the body and `p_ears` at the
/// listener.
pub fn n_wave(l_m: f32, mach: f32, r_m: f32, p_body: f32, p_ears: f32) -> (f32, f32) {
    let m2 = (mach * mach - 1.0).max(1e-3);
    let r = r_m.max(30.0);
    let l = l_m.max(0.1);
    let pa = 0.183
        * (p_body.max(1.0) * p_ears.max(1.0)).sqrt()
        * m2.powf(0.125)
        * r.powf(-0.75)
        * l.powf(0.75);
    let concorde = 2.0 / 3f32.powf(0.375);
    let secs = 0.3 * (mach / m2.powf(0.375)) / concorde
        * (l / 62.0).powf(0.75)
        * (r / 17_000.0).powf(0.25);
    (pa, secs.clamp(0.01, 0.7))
}

/// A body's length from its collider, m.
pub fn length_of(shape: &ColliderShape) -> f32 {
    match shape {
        ColliderShape::Sphere { radius } => 2.0 * radius,
        ColliderShape::Cuboid { half_extents } => 2.0 * half_extents.max_element(),
        ColliderShape::Capsule {
            radius,
            half_height,
        } => 2.0 * (half_height + radius),
        ColliderShape::Cylinder {
            radius,
            half_height,
        } => 2.0 * half_height.max(*radius),
        ColliderShape::ConvexHull { points } => extent(points.iter().copied()),
        ColliderShape::TriMesh { vertices, .. } => extent(vertices.iter().copied()),
        ColliderShape::Heightfield { size, .. } => size[0].max(size[1]),
        ColliderShape::Compound(parts) => {
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            for (at, _, s) in parts {
                let h = 0.5 * length_of(s);
                lo = lo.min(*at - Vec3::splat(h));
                hi = hi.max(*at + Vec3::splat(h));
            }
            if lo.x.is_finite() {
                (hi - lo).max_element()
            } else {
                0.0
            }
        }
    }
}

fn extent(points: impl Iterator<Item = Vec3>) -> f32 {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for p in points {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    if lo.x.is_finite() {
        (hi - lo).max_element()
    } else {
        0.0
    }
}

/// Where the listener `ears` is against the Mach cone of a body at `at` flying at `v` (m/s,
/// through the air) where sound goes `c` m/s: `Some(seconds since the shock now arriving
/// left the body)` inside the cone, `None` outside it (or subsonic).
pub fn in_cone(at: DVec3, v: DVec3, c: f64, ears: DVec3) -> Option<f64> {
    let a = v.length_squared() - c * c;
    if a <= 0.0 {
        return None;
    }
    let r = ears - at;
    let rv = r.dot(v);
    if rv >= 0.0 {
        return None;
    }
    let disc = rv * rv - a * r.length_squared();
    // On the cone the two wavefronts meet (disc = 0): the later root is the one heard first.
    (disc >= 0.0).then(|| (-rv + disc.sqrt()) / a)
}

/// One sonic boom: the N-wave, then the rumble of its echoes.
pub struct BoomSound {
    t: u32,
    /// The N's length and the whole sound's, samples.
    n: u32,
    len: u32,
    lp: [Biquad; 2],
    dc: Biquad,
    tail_lp: Biquad,
    brown: f32,
    tail: f32,
    tail_k: f32,
    rng: Noise,
    gain: f32,
}

impl BoomSound {
    /// `pa` peak overpressure, `secs` the N-wave's length, `r_m` the slant distance (a far
    /// boom's rise is slower).
    pub fn new(fs: f32, pa: f32, secs: f32, r_m: f32, seed: u64) -> Self {
        let rise_s = (0.0015 + r_m / 4.0e6).clamp(0.0015, 0.008);
        let rumble_s = 1.5 + (r_m / 6_000.0).clamp(0.0, 2.0);
        let cut = (0.35 / rise_s).min(0.45 * fs);
        Self {
            t: 0,
            n: (secs * fs).max(8.0) as u32,
            len: ((secs + rumble_s + 0.3) * fs) as u32,
            lp: [
                Biquad::lowpass(fs, cut, 0.6),
                Biquad::lowpass(fs, cut * 1.6, 0.6),
            ],
            dc: Biquad::highpass(fs, 3.0, 0.7),
            tail_lp: Biquad::lowpass(fs, 160.0, 0.7),
            brown: 0.0,
            tail: 0.0,
            tail_k: decay_coef(fs, rumble_s * 0.45),
            rng: Noise::new(seed | 1),
            gain: level(pa),
        }
    }
}

impl Sound for BoomSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        for (i, o) in out.iter_mut().enumerate() {
            if self.t >= self.len {
                return i;
            }
            // The N: up at once, straight down to as far below, back up at once.
            let p = if self.t < self.n {
                1.0 - 2.0 * self.t as f32 / self.n as f32
            } else {
                0.0
            };
            if self.t == self.n {
                self.tail = 0.35;
            }
            let first = self.lp[0].process(p);
            let shock = self.lp[1].process(first);
            // The echoes off the land: a low rumble rolling in after the second shock.
            self.brown = (self.brown + self.rng.white() * 0.05) * 0.996;
            let rumble = self.tail_lp.process(self.brown) * self.tail;
            self.tail *= self.tail_k;
            let fade = ((self.len - self.t) as f32 / 4_000.0).min(1.0);
            let x = self.dc.process(shock * 0.9 + rumble * 1.5);
            *o = (x * 1.2).tanh() / 1.2 * self.gain * fade;
            self.t += 1;
        }
        out.len()
    }
}

/// Bodies and whether the listener was inside their cones.
#[derive(Resource, Default)]
pub struct Booms {
    inside: HashMap<Entity, bool>,
    played: u64,
}

/// Sonic booms heard (`Update`).
pub(crate) fn boom_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    env: Env,
    bodies: Query<(Entity, &GlobalTransform, &Velocity, Option<&Collider>)>,
    mut state: ResMut<Booms>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    let ears = audio.listener_position();
    let p_ears = env.air(ears).pressure_pa;
    let mut seen: std::collections::HashSet<Entity> = Default::default();
    let mut booms: Vec<(DVec3, f32, f32, f32)> = Vec::new();
    for (e, tf, vel, collider) in &bodies {
        if vel.linear.length() < FASTEST_SUBSONIC {
            continue;
        }
        let l = collider.map_or(0.0, |c| length_of(&c.shape));
        if l < SHORTEST_M {
            continue;
        }
        let at = tf.translation();
        let air = env.air(at);
        if air.density < THINNEST {
            continue;
        }
        let v = (vel.linear - air.wind).as_dvec3();
        let c = f64::from(air.speed_of_sound.max(1.0));
        seen.insert(e);
        let now_in = in_cone(at, v, c, ears);
        let was_in = st.inside.insert(e, now_in.is_some()).unwrap_or(true);
        if let (Some(tau), false) = (now_in, was_in) {
            let from = at - v * tau;
            let r = (c * tau) as f32;
            let mach = (v.length() / c) as f32;
            let (pa, secs) = n_wave(l, mach, r, air.pressure_pa, p_ears);
            booms.push((from, pa, secs, r));
        }
    }
    st.inside.retain(|e, _| seen.contains(e));
    if !audio.is_running() || !settings.sonic_booms {
        return;
    }
    let fs = audio.sample_rate();
    for (from, pa, secs, r) in booms {
        if pa < 0.5 {
            continue;
        }
        st.played += 1;
        let seed = 0x424f_4f4d ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let id = audio.play_boxed(
            Box::new(BoomSound::new(fs, pa, secs, r, seed)),
            PlayOptions::at(from)
                .range(r + 1.0, r * 4.0 + 1_000.0)
                .no_propagation_delay()
                .reverb(0.3)
                .outdoors(),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(from),
                name: "sonic_boom".into(),
                loudness: level(pa),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::math::Quat;

    const FS: f32 = 48_000.0;

    #[test]
    fn concorde_booms_as_measured() {
        let (pa, secs) = n_wave(62.0, 2.0, 17_000.0, 8_800.0, 101_325.0);
        assert!((80.0..110.0).contains(&pa), "{pa}");
        assert!((0.27..0.33).contains(&secs), "{secs}");
        // Closer and longer is louder; further is weaker and longer.
        let (near, _) = n_wave(62.0, 2.0, 3_000.0, 60_000.0, 101_325.0);
        let (far, far_s) = n_wave(62.0, 2.0, 40_000.0, 8_800.0, 101_325.0);
        assert!(near > pa && far < pa && far_s > secs);
    }

    #[test]
    fn the_cone_is_behind_a_supersonic_body_only() {
        let c = 340.0;
        let v = DVec3::new(680.0, 0.0, 0.0);
        let at = DVec3::new(0.0, 10_000.0, 0.0);
        // Straight below and well behind: inside; ahead: outside; subsonic: never.
        assert!(in_cone(at, v, c, DVec3::new(-30_000.0, 0.0, 0.0)).is_some());
        assert!(in_cone(at, v, c, DVec3::new(5_000.0, 0.0, 0.0)).is_none());
        assert!(in_cone(at, v, c, DVec3::ZERO).is_none());
        assert!(in_cone(at, v * 0.4, c, DVec3::new(-30_000.0, 0.0, 0.0)).is_none());
        // On the cone's edge (half-angle 30 deg at Mach 2) the shock left one slant
        // distance / c ago.
        let back = 10_000.0 / (30f64.to_radians()).tan();
        let tau = in_cone(at, v, c, DVec3::new(-back - 1.0, 0.0, 0.0)).expect("inside");
        let from = at - v * tau;
        let r = (DVec3::new(-back, 0.0, 0.0) - from).length();
        assert!((r - c * tau).abs() < 50.0, "{r} {}", c * tau);
    }

    #[test]
    fn a_boom_is_two_cracks_then_a_rumble_and_ends() {
        let mut b = BoomSound::new(FS, 100.0, 0.25, 15_000.0, 7);
        assert!((0.3..0.4).contains(&level(100.0)));
        let mut buf = vec![0.0f32; (6.0 * FS) as usize];
        let n = b.fill(&mut buf);
        assert!(n < buf.len());
        let peak = |a: f32, z: f32| {
            buf[(a * FS) as usize..(z * FS) as usize]
                .iter()
                .fold(0.0f32, |m, v| m.max(v.abs()))
        };
        let (front, middle, back) = (peak(0.0, 0.02), peak(0.1, 0.15), peak(0.25, 0.28));
        assert!(front > 0.12 && back > 0.12, "{front} {back}");
        assert!(middle < front * 0.8, "{middle} {front}");
        assert!(peak(0.0, 6.0) < 0.99);
    }

    #[test]
    fn lengths_come_from_colliders() {
        let s = ColliderShape::Cylinder {
            radius: 4.5,
            half_height: 35.0,
        };
        assert_eq!(length_of(&s), 70.0);
        let c = ColliderShape::Compound(vec![
            (Vec3::new(0.0, -10.0, 0.0), Quat::IDENTITY, s.clone()),
            (Vec3::new(0.0, 40.0, 0.0), Quat::IDENTITY, s),
        ]);
        assert!((length_of(&c) - 120.0).abs() < 1e-3);
    }
}
