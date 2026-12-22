//! Air rushing past a fast body: the roar of a ship belly-flopping down through the sky, the
//! whoosh of a glider or a falling stage going over, the wind round a fast car.
//!
//! Any body with a `Velocity` and a `Collider` moving through the air faster than
//! [`START_MS`] (a falling body nears that in a few seconds; a car on a fast road; any
//! aircraft) is heard from the turbulence it leaves. Bodies past the speed of sound are left to
//! the booms (`booms.rs`) as well; under it this is all a falling stage or a gliding body has.
//!
//! How loud, after Curle's dipole law for flow round a solid body (aerodynamic noise of
//! bluff bodies: sound power ~ ρ U⁶ A / c³, so twice the speed is 18 dB louder): a person
//! falling at 50 m/s is a breathy whoosh a few metres off, a light aircraft gliding past at
//! 70 m/s is heard a few hundred metres off, and a 50 m ship falling broadside at 80 m/s roars
//! over a kilometre away. The area is the body's outline across the flow, from its collider and
//! how it is turned: a ship falling flat on its belly is a hundred times the outline of one
//! falling nose first, so it roars where the same ship nose first only hisses.
//!
//! What it sounds like: a low roar whose top rises with the speed, swelling and fading as the
//! wake's big eddies shed (slower and deeper the bigger the body, Strouhal ~0.2), with a
//! hiss of the flow over its skin and edges on top, stronger the more streamlined it is.

use std::collections::HashMap;

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::Env;
use engine_world::physics::{Collider, ColliderShape, Velocity};

use crate::dsp::{Biquad, Noise, OnePole};
use crate::mixer::{Sound, VoiceId};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Airspeed a body starts being heard at, m/s, and the one it stops at (a little lower, so a
/// body hovering about it doesn't flicker).
pub const START_MS: f32 = 35.0;
const STOP_MS: f32 = 29.0;
/// Smallest body heard, m (an arrow or a stone thrown is left to its own whoosh).
const SMALLEST_M: f32 = 1.2;
/// Thinnest air anything is heard in, kg/m³ (above ~40 km nothing carries).
const THINNEST: f32 = 0.004;
/// Most bodies heard at once (the loudest).
const MAX_VOICES: usize = 6;
/// Curle's constant: the share of the flow's power over a body (ρ U³ A) radiated as sound,
/// per Mach number cubed, for a bluff body; a streamlined one sheds far less ([`STREAMLINED`]).
const CURLE_K: f64 = 2.0e-6;
/// What a body end on to the flow radiates against one flat on to it.
const STREAMLINED: f64 = 0.15;
/// The level, dB SPL, a voice at its reference distance plays at full gain.
const FULL_DB: f32 = 57.0;
/// Quietest a body is still heard at, dB SPL at the listener (and the one it starts at).
const STOP_DB: f32 = 18.0;
const START_DB: f32 = 24.0;

/// How the body meets the air: half extents of its collider's box, local.
pub fn half_box(shape: &ColliderShape) -> Option<Vec3> {
    let of_points = |pts: &mut dyn Iterator<Item = Vec3>| {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for p in pts {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        lo.x.is_finite().then(|| 0.5 * (hi - lo))
    };
    match shape {
        ColliderShape::Sphere { radius } => Some(Vec3::splat(*radius)),
        ColliderShape::Cuboid { half_extents } => Some(*half_extents),
        ColliderShape::Capsule {
            radius,
            half_height,
        } => Some(Vec3::new(*radius, half_height + radius, *radius)),
        ColliderShape::Cylinder {
            radius,
            half_height,
        } => Some(Vec3::new(*radius, *half_height, *radius)),
        ColliderShape::ConvexHull { points } => of_points(&mut points.iter().copied()),
        ColliderShape::TriMesh { vertices, .. } => of_points(&mut vertices.iter().copied()),
        ColliderShape::Heightfield { .. } => None,
        ColliderShape::Compound(parts) => {
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            for (at, _, s) in parts {
                if let Some(h) = half_box(s) {
                    // Turned parts are taken at their largest reach.
                    let h = Vec3::splat(h.length());
                    lo = lo.min(*at - h);
                    hi = hi.max(*at + h);
                }
            }
            lo.x.is_finite().then(|| 0.5 * (hi - lo))
        }
    }
}

/// The body's outline across a flow along `dir` (local, unit), m², and how bluff it is
/// meeting it that way, 0 (end on) .. 1 (flat on its broadest face).
pub fn outline(h: Vec3, dir: Vec3) -> (f32, f32) {
    let d = dir.abs();
    let faces = Vec3::new(4.0 * h.y * h.z, 4.0 * h.x * h.z, 4.0 * h.x * h.y);
    let a = faces.dot(d);
    let broadest = faces.max_element().max(1e-6);
    let narrowest = faces.min_element().min(broadest);
    // A long body end on is the least bluff; a square one is as bluff any way it turns.
    let bluff = if broadest - narrowest < 1e-6 {
        1.0
    } else {
        ((a - narrowest) / (broadest - narrowest)).clamp(0.0, 1.0)
    };
    (a, bluff)
}

/// Sound power level, dB re 1 pW, of air at `density` kg/m³ (speed of sound `c`) rushing past
/// an outline of `area` m² at `speed` m/s, `bluff` 0 (end on) .. 1 (flat on).
pub fn power_db(speed: f32, area: f32, bluff: f32, density: f32, c: f32) -> f32 {
    let k = CURLE_K * (STREAMLINED + (1.0 - STREAMLINED) * f64::from(bluff.clamp(0.0, 1.0)));
    let w = k * f64::from(density) * f64::from(speed).powi(6) * f64::from(area)
        / f64::from(c.max(1.0)).powi(3);
    (10.0 * (w.max(1e-30) / 1e-12).log10()) as f32
}

/// Level, dB SPL, `d` m from a source of power level `lw` dB (hemispherical spread).
pub fn level_at(lw: f32, d: f32) -> f32 {
    lw - 8.0 - 20.0 * d.max(1.0).log10()
}

/// The reference distance of a body `length` m long, m.
fn reference_m(length: f32) -> f32 {
    (0.5 * length).max(2.0)
}

/// The roar and hiss of air past one body. Params: `"speed"` (airspeed, m/s), `"area"`
/// (outline across the flow, m²), `"bluff"` (0..1). Plays until stopped.
pub struct RushSound {
    fs: f32,
    noise: Noise,
    speed: f32,
    area: f32,
    bluff: f32,
    // Smoothed copies the filters follow.
    s_speed: f32,
    s_bluff: f32,
    roar: [Biquad; 2],
    hiss: Biquad,
    flutter: Biquad,
    eddies: OnePole,
    eddy_level: OnePole,
    retune_in: usize,
}

impl RushSound {
    pub fn new(fs: f32, seed: u64, speed: f32, area: f32, bluff: f32) -> Self {
        let mut s = Self {
            fs,
            noise: Noise::new(seed ^ 0x5255_5348),
            speed,
            area,
            bluff,
            s_speed: speed,
            s_bluff: bluff,
            roar: [
                Biquad::lowpass(fs, 200.0, 0.6),
                Biquad::lowpass(fs, 200.0, 0.6),
            ],
            hiss: Biquad::bandpass(fs, 1000.0, 0.7),
            flutter: Biquad::bandpass(fs, 60.0, 2.0),
            eddies: OnePole::new(fs, 1.0),
            eddy_level: OnePole::new(fs, 0.5),
            retune_in: 0,
        };
        s.retune();
        s
    }

    fn width(&self) -> f32 {
        self.area.max(0.01).sqrt()
    }

    /// The roar's top, Hz: higher the faster, deeper the bigger the body.
    pub fn roar_hz(speed: f32, width: f32) -> f32 {
        (3.5 * speed / width.max(0.3).powf(0.3)).clamp(50.0, 1_400.0)
    }

    /// The middle of the skin's hiss, Hz: higher the faster, lower the bigger the body (its
    /// boundary layer thicker).
    pub fn hiss_hz(speed: f32, width: f32) -> f32 {
        (18.0 * speed / width.max(0.3).sqrt()).clamp(200.0, 6_000.0)
    }

    /// How often the wake's big eddies shed, Hz (Strouhal 0.2 over the body's width).
    pub fn shedding_hz(speed: f32, width: f32) -> f32 {
        (0.2 * speed / width.max(0.1)).clamp(0.3, 12.0)
    }

    fn retune(&mut self) {
        let fs = self.fs;
        let u = self.s_speed.max(1.0);
        let top = Self::roar_hz(u, self.width());
        for f in &mut self.roar {
            f.retune(Biquad::lowpass(fs, top, 0.6));
        }
        self.hiss
            .retune(Biquad::bandpass(fs, Self::hiss_hz(u, self.width()), 0.7));
        self.flutter.retune(Biquad::bandpass(
            fs,
            (35.0 + 0.6 * u).clamp(30.0, 160.0),
            2.5,
        ));
        self.eddies.set(fs, Self::shedding_hz(u, self.width()));
    }
}

impl Sound for RushSound {
    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "speed" => self.speed = value.max(0.0),
            "area" => self.area = value.max(0.0),
            "bluff" => self.bluff = value.clamp(0.0, 1.0),
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let k = 1.0 - (-1.0 / (0.15 * self.fs)).exp();
        let big = ((self.width() - 1.0) / 15.0).clamp(0.0, 1.0);
        for o in out.iter_mut() {
            if self.retune_in == 0 {
                self.retune();
                self.retune_in = 256;
            }
            self.retune_in -= 1;
            self.s_speed += k * (self.speed - self.s_speed);
            self.s_bluff += k * (self.bluff - self.s_bluff);
            let b = self.s_bluff;
            let w = self.noise.white();
            // The wake: eddies swelling and fading the roar, deeper the bluffer.
            let eddy = self.eddies.process(self.noise.white() * 6.0);
            let swell = self.eddy_level.process(eddy.abs());
            let depth = 0.35 + 0.5 * b;
            let env = (1.0 - depth + depth * 2.2 * swell).max(0.05);
            let first = self.roar[0].process(w);
            let roar = self.roar[1].process(first) * env;
            let hiss = self.hiss.process(self.noise.white()) * (0.55 - 0.3 * b);
            let flutter = self.flutter.process(w) * env * b * big * 1.6;
            *o = 0.55 * roar + 0.35 * hiss + flutter;
        }
        out.len()
    }
}

struct Rushing {
    voice: VoiceId,
    reference: f32,
}

/// The bodies heard rushing through the air now.
#[derive(Resource, Default)]
pub struct Rushes {
    playing: HashMap<Entity, Rushing>,
    started: u64,
}

struct Heard {
    e: Entity,
    at: DVec3,
    v: Vec3,
    speed: f32,
    area: f32,
    bluff: f32,
    length: f32,
    db: f32,
    lw: f32,
}

pub(crate) fn rushing_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    env: Env,
    bodies: Query<(Entity, &GlobalTransform, &Velocity, &Collider)>,
    mut state: ResMut<Rushes>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    if !audio.is_running() || !settings.rushing_air {
        for (_, r) in st.playing.drain() {
            audio.stop(r.voice, 0.5);
        }
        return;
    }
    let ears = audio.listener_position();
    let mut heard: Vec<Heard> = Vec::new();
    for (e, tf, vel, collider) in &bodies {
        let playing = st.playing.contains_key(&e);
        let raw = vel.linear.length();
        if raw < if playing { STOP_MS } else { START_MS } * 0.8 {
            continue;
        }
        let Some(h) = half_box(&collider.shape) else {
            continue;
        };
        let h = h * tf.scale().abs();
        let length = 2.0 * h.max_element();
        if length < SMALLEST_M {
            continue;
        }
        let at = tf.translation();
        let air = env.air(at);
        if air.density < THINNEST {
            continue;
        }
        let flow = vel.linear - air.wind;
        let speed = flow.length();
        if speed < if playing { STOP_MS } else { START_MS } {
            continue;
        }
        let d = (at - ears).length() as f32;
        // Riding it: the body's own cabin or saddle has its own sounds.
        if d < 0.6 * length + 2.0 {
            continue;
        }
        let dir = tf.rotation().inverse() * (flow / speed);
        let (area, bluff) = outline(h, dir);
        let lw = power_db(speed, area, bluff, air.density, air.speed_of_sound);
        let db = level_at(lw, d.max(reference_m(length)));
        if db < if playing { STOP_DB } else { START_DB } {
            continue;
        }
        heard.push(Heard {
            e,
            at,
            v: vel.linear,
            speed,
            area,
            bluff,
            length,
            db,
            lw,
        });
    }
    heard.sort_by(|a, b| b.db.total_cmp(&a.db));
    heard.truncate(MAX_VOICES);
    let keep: Vec<Entity> = heard.iter().map(|h| h.e).collect();
    st.playing.retain(|e, r| {
        let stay = keep.contains(e) && audio.is_playing(r.voice);
        if !stay {
            audio.stop(r.voice, 0.8);
        }
        stay
    });
    let fs = audio.sample_rate();
    for h in heard {
        if let Some(r) = st.playing.get(&h.e) {
            audio.set_param(r.voice, "speed", h.speed);
            audio.set_param(r.voice, "area", h.area);
            audio.set_param(r.voice, "bluff", h.bluff);
            audio.set_position(r.voice, h.at, h.v);
            audio.set_gain_db(r.voice, gain_db(h.lw, r.reference));
            continue;
        }
        st.started += 1;
        let seed = 0x5255_5348 ^ st.started.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let reference = reference_m(h.length);
        let voice = audio.play_boxed(
            Box::new(RushSound::new(fs, seed, h.speed, h.area, h.bluff)),
            PlayOptions::at(h.at)
                .range(reference, (reference * 3_000.0).min(40_000.0))
                .source(Some(h.e))
                .gain_db(gain_db(h.lw, reference))
                .fade_in(0.6)
                .no_propagation_delay()
                .reverb(0.25)
                .outdoors(),
        );
        if voice.is_none() {
            continue;
        }
        audio.set_position(voice, h.at, h.v);
        cues.write(AudioCue {
            voice,
            position: Some(h.at),
            name: "rushing_air".into(),
            loudness: ((h.db - 20.0) / 70.0).clamp(0.0, 1.0),
        });
        st.playing.insert(h.e, Rushing { voice, reference });
    }
}

/// The voice gain, dB, that plays a source of power `lw` at its level at `reference` m.
fn gain_db(lw: f32, reference: f32) -> f32 {
    (level_at(lw, reference) - FULL_DB).min(40.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|v| v * v).sum::<f32>() / s.len().max(1) as f32).sqrt()
    }

    #[test]
    fn twice_the_speed_is_eighteen_db_louder() {
        let a = power_db(40.0, 1.0, 1.0, 1.2, 340.0);
        let b = power_db(80.0, 1.0, 1.0, 1.2, 340.0);
        assert!((b - a - 18.06).abs() < 0.1, "{a} {b}");
    }

    #[test]
    fn levels_are_as_heard() {
        // A person falling at 50 m/s, 5 m off: a whoosh, not a roar.
        let person = level_at(power_db(50.0, 0.7, 0.7, 1.2, 340.0), 5.0);
        assert!((50.0..72.0).contains(&person), "{person}");
        // A 50 m ship broadside at 80 m/s, 1 km off: clearly heard.
        let ship = level_at(power_db(80.0, 9.0 * 50.0, 1.0, 1.2, 340.0), 1_000.0);
        assert!((52.0..72.0).contains(&ship), "{ship}");
        // The same ship nose first is much quieter.
        let nose = level_at(power_db(80.0, 81.0, 0.0, 1.2, 340.0), 1_000.0);
        assert!(ship - nose > 12.0, "{ship} {nose}");
        // A glider gliding past at 70 m/s, 100 m off: faint.
        let glider = level_at(power_db(70.0, 4.0, 0.1, 1.2, 340.0), 100.0);
        assert!((35.0..55.0).contains(&glider), "{glider}");
    }

    #[test]
    fn a_long_body_end_on_is_least_bluff() {
        let h = Vec3::new(4.5, 25.0, 4.5);
        let (end_a, end_b) = outline(h, Vec3::Y);
        let (side_a, side_b) = outline(h, Vec3::X);
        assert!(end_b < 0.01 && side_b > 0.99, "{end_b} {side_b}");
        assert!((end_a - 81.0).abs() < 0.1 && (side_a - 450.0).abs() < 0.1);
        let (_, ball) = outline(Vec3::splat(1.0), Vec3::new(0.6, 0.8, 0.0));
        assert!(ball > 0.99);
    }

    #[test]
    fn boxes_come_from_colliders() {
        let c = ColliderShape::Cylinder {
            radius: 4.5,
            half_height: 25.0,
        };
        assert_eq!(half_box(&c), Some(Vec3::new(4.5, 25.0, 4.5)));
        let hull = ColliderShape::ConvexHull {
            points: vec![Vec3::new(-1.0, 0.0, 0.0), Vec3::new(3.0, 2.0, 1.0)].into(),
        };
        assert_eq!(half_box(&hull), Some(Vec3::new(2.0, 1.0, 0.5)));
    }

    #[test]
    fn faster_is_brighter_and_bluff_swells_more() {
        let band = |s: &[f32]| {
            // Energy above 400 Hz against the total, via a first difference.
            let d: Vec<f32> = s.windows(2).map(|w| w[1] - w[0]).collect();
            rms(&d) / rms(s).max(1e-9)
        };
        let mut slow = RushSound::new(FS, 1, 40.0, 4.0, 0.5);
        let mut fast = RushSound::new(FS, 1, 160.0, 4.0, 0.5);
        let mut a = vec![0.0; FS as usize * 2];
        let mut b = vec![0.0; FS as usize * 2];
        slow.fill(&mut a);
        fast.fill(&mut b);
        assert!(band(&b) > band(&a) * 1.5, "{} {}", band(&a), band(&b));
        for s in [&a, &b] {
            let r = rms(s);
            assert!((0.01..0.6).contains(&r), "{r}");
            assert!(s.iter().all(|v| v.abs() < 1.5));
        }
        // A flat body's roar swells and fades more than an end-on one's.
        let swing = |bluff: f32| {
            let mut s = RushSound::new(FS, 3, 80.0, 400.0, bluff);
            let mut buf = vec![0.0; FS as usize * 8];
            s.fill(&mut buf);
            let w: Vec<f32> = buf.chunks(FS as usize / 10).map(rms).collect();
            let mean = w.iter().sum::<f32>() / w.len() as f32;
            (w.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / w.len() as f32).sqrt() / mean
        };
        assert!(swing(1.0) > swing(0.0), "{} {}", swing(1.0), swing(0.0));
    }

    #[test]
    fn retuning_follows_the_speed() {
        assert!(RushSound::roar_hz(100.0, 2.0) > RushSound::roar_hz(40.0, 2.0));
        assert!(RushSound::roar_hz(80.0, 20.0) < RushSound::roar_hz(80.0, 1.0));
        assert!(RushSound::hiss_hz(80.0, 20.0) < RushSound::hiss_hz(80.0, 1.0));
        assert!(RushSound::shedding_hz(80.0, 20.0) < RushSound::shedding_hz(80.0, 1.0));
    }
}
