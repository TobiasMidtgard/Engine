//! Vehicle sounds: engines and tyres, synthesized from what the vehicle is doing.
//!
//! * [`EngineSound`] for a piston engine fires one exhaust pulse per cylinder per two
//!   crankshaft turns, in firing order with each engine's own small unevenness (what makes a
//!   V8 burble), through the exhaust pipe's and silencer's resonances, with intake roar under
//!   load, valve-train tick, turbo whine and pops on the overrun. Turbines whine and roar,
//!   rockets crackle and thunder, electric motors sing, thrusters hiss.
//! * [`TyreSound`] rolls, crunches, squelches and hisses by ground, and squeals when it
//!   slides on hard ground.
//! * [`vehicle_sounds`] plays both for every vehicle the vehicles module reports through
//!   `engine_world::EngineState` and `WheelContacts`.

use std::collections::{HashMap, VecDeque};

use engine_core::prelude::*;
use engine_world::{EngineKind, EngineState, Env, GroundWear, WheelContacts};

use crate::dsp::{Biquad, Bubble, Noise, OnePole, Resonator};
use crate::footstep::{FootstepSurfaces, SurfaceSound};
use crate::recordings::Recordings;
use crate::systems::clock_for;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// What kind of engine to synthesize.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EngineVoice {
    /// A four-stroke piston engine with this many cylinders and this much displacement,
    /// litres (bigger engines sound deeper).
    Piston {
        cylinders: u8,
        litres: f32,
    },
    /// Jet, turboprop or helicopter turbine.
    Turbine,
    Rocket,
    Electric,
    /// Reaction-control or ion thrusters.
    Thrusters,
}

/// A running engine. Mono; params:
/// `"rpm"`, `"throttle"` 0..1, `"load"` 0..1 (how hard it is working), `"boost"` 0..1 (turbo
/// spool or afterburner), `"thrust"` N (turbines, rockets, thrusters), `"running"` 0 or 1.
pub struct EngineSound {
    fs: f32,
    voice: EngineVoice,
    rng: Noise,
    // Targets and smoothed values.
    target: [f32; 6],
    value: [f32; 6],
    /// Position in the engine cycle (two crankshaft turns for a four-stroke), 0..1.
    cycle: f32,
    /// Each cylinder's firing point in the cycle and its strength.
    fire_at: Vec<(f32, f32)>,
    pulse: f32,
    pipe: Resonator,
    pipe2: Resonator,
    silencer: Resonator,
    body: Biquad,
    exhaust_noise: Biquad,
    intake: Biquad,
    tick: Biquad,
    whine_phase: [f32; 3],
    roar: [Biquad; 2],
    hiss: Biquad,
    pops: Vec<(Biquad, f32, f32)>,
    rumble: [Biquad; 2],
    brown: f32,
    dc: Biquad,
    last_throttle: f32,
    blow_off: f32,
}

const RPM: usize = 0;
const THROTTLE: usize = 1;
const LOAD: usize = 2;
const BOOST: usize = 3;
const THRUST: usize = 4;
const RUNNING: usize = 5;

impl EngineSound {
    pub fn new(fs: f32, voice: EngineVoice, seed: u64) -> Self {
        let mut rng = Noise::new(seed);
        let (fire_at, pipe_hz, silencer_hz) = match voice {
            EngineVoice::Piston { cylinders, litres } => {
                let n = cylinders.clamp(1, 16) as usize;
                // Firing order spacing with each engine's own small unevenness; V8s with a
                // cross-plane crank fire in uneven pairs, which is their burble.
                let uneven = if n == 8 { 0.18 } else { 0.05 };
                let fire = (0..n)
                    .map(|k| {
                        let jitter = rng.range(-uneven, uneven) / n as f32;
                        (
                            (k as f32 / n as f32 + jitter).rem_euclid(1.0),
                            rng.range(0.8, 1.0),
                        )
                    })
                    .collect();
                let size = litres.clamp(0.1, 10.0);
                (fire, 160.0 / size.powf(0.25), 520.0 / size.powf(0.2))
            }
            _ => (Vec::new(), 120.0, 500.0),
        };
        Self {
            fs,
            voice,
            rng,
            target: [800.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            value: [800.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            cycle: 0.0,
            fire_at,
            pulse: 0.0,
            pipe: Resonator::new(fs, pipe_hz, 0.05),
            pipe2: Resonator::new(fs, pipe_hz * 2.7, 0.03),
            silencer: Resonator::new(fs, silencer_hz, 0.02),
            body: Biquad::lowpass(fs, 900.0, 0.7),
            exhaust_noise: Biquad::bandpass(fs, 300.0, 0.8),
            intake: Biquad::bandpass(fs, 1_400.0, 1.2),
            tick: Biquad::bandpass(fs, 6_000.0, 2.0),
            whine_phase: [0.0; 3],
            roar: [
                // Rockets roar much brighter than jets.
                Biquad::lowpass(
                    fs,
                    if voice == EngineVoice::Rocket {
                        3_000.0
                    } else {
                        1_200.0
                    },
                    0.7,
                ),
                Biquad::highpass(fs, 40.0, 0.7),
            ],
            hiss: Biquad::highpass(fs, 2_500.0, 0.7),
            pops: Vec::new(),
            rumble: [
                Biquad::highpass(fs, 35.0, 0.7),
                Biquad::lowpass(fs, 160.0, 0.7),
            ],
            brown: 0.0,
            dc: Biquad::highpass(fs, 25.0, 0.7),
            last_throttle: 0.0,
            blow_off: 0.0,
        }
    }

    fn pop(&mut self, amp: f32, lo: f32, hi: f32) {
        if self.pops.len() < 16 {
            let f = self.rng.range(lo, hi);
            let decay = (-1.0 / (self.rng.range(0.004, 0.02) * self.fs)).exp();
            self.pops
                .push((Biquad::bandpass(self.fs, f, 1.5), amp, decay));
        }
    }

    /// Deep noise, 35 to 160 Hz.
    fn rumble_out(&mut self) -> f32 {
        self.brown = (self.brown + self.rng.white() * 0.05) * 0.99;
        let low = self.rumble[0].process(self.brown);
        self.rumble[1].process(low) * 2.0
    }

    fn pops_out(&mut self) -> f32 {
        let mut y = 0.0;
        for (f, amp, decay) in &mut self.pops {
            y += f.process(self.rng.white()) * *amp;
            *amp *= *decay;
        }
        self.pops.retain(|p| p.1 > 1e-4);
        y
    }

    fn piston(&mut self) -> f32 {
        let fs = self.fs;
        let rpm = self.value[RPM].max(0.0);
        let throttle = self.value[THROTTLE];
        let load = self.value[LOAD];
        let running = self.value[RUNNING];
        // One cycle per two crankshaft turns.
        let step = rpm / 60.0 / 2.0 / fs;
        let before = self.cycle;
        self.cycle = (self.cycle + step).fract();
        let wrapped = self.cycle < before;
        let mut kick = 0.0;
        if running > 0.01 {
            for &(at, strength) in &self.fire_at {
                let crossed = if wrapped {
                    at > before || at <= self.cycle
                } else {
                    at > before && at <= self.cycle
                };
                if crossed {
                    // Harder combustion under load; a light misfire now and then at idle.
                    let misfire = if load < 0.1 && self.rng.chance(0.03) {
                        0.4
                    } else {
                        1.0
                    };
                    kick += strength * (0.35 + 0.65 * load) * misfire * running;
                }
            }
        }
        // Each firing is a sharp pressure step that decays before the next.
        let firing_hz = rpm / 60.0 / 2.0 * self.fire_at.len() as f32;
        let decay = (-firing_hz.max(10.0) * 3.0 / fs).exp();
        self.pulse = self.pulse * decay + kick;
        let p = self.pulse;
        let roar = self.exhaust_noise.process(self.rng.white()) * p * 0.6;
        // Each firing knocks the exhaust pipe and silencer into ringing; the pulse train
        // itself is the engine's drone.
        let ring = self.pipe.process(kick * 0.5)
            + self.pipe2.process(kick * 0.2)
            + self.silencer.process(kick * 0.25);
        let exhaust = self.body.process(p * 0.3 + ring + roar);
        // Intake: air rushing in under throttle, rising with rpm.
        let rev = (rpm / 7_000.0).clamp(0.0, 1.5);
        let intake = self.intake.process(self.rng.white()) * throttle * rev * 0.08 * running;
        // Valve train: a fine tick that thickens with rpm.
        let tick = self.tick.process(self.rng.white()) * p * 0.05;
        // Turbo whine, and a hiss when the throttle snaps shut on boost.
        let boost = self.value[BOOST];
        let mut turbo = 0.0;
        if boost > 0.01 {
            let f = 2_000.0 + 9_000.0 * boost;
            self.whine_phase[0] = (self.whine_phase[0] + f / fs).fract();
            turbo = (self.whine_phase[0] * std::f32::consts::TAU).sin() * boost * 0.015;
        }
        if self.last_throttle - throttle > 0.4 && boost > 0.3 {
            self.blow_off = boost * 0.12;
        }
        self.last_throttle = throttle;
        turbo += self.hiss.process(self.rng.white()) * self.blow_off;
        self.blow_off *= (-1.0 / (0.35 * fs)).exp();
        // Overrun: off the throttle at high revs, unburnt fuel pops in the exhaust.
        if throttle < 0.05 && rev > 0.45 && running > 0.5 && self.rng.chance(6.0 * rev / fs) {
            let amp = self.rng.range(0.2, 0.6);
            self.pop(amp, 300.0, 1_200.0);
        }
        let gain = 0.5 + 0.5 * rev.min(1.0);
        (exhaust * 0.5 + intake + tick + turbo) * gain + self.pops_out()
    }

    fn turbine(&mut self) -> f32 {
        let fs = self.fs;
        let rpm = self.value[RPM].max(0.0);
        let thrust = self.value[THRUST].max(0.0);
        let running = self.value[RUNNING];
        // Fan blades passing: a whine and its overtones.
        let blade = rpm / 60.0 * 24.0;
        let mut whine = 0.0;
        for (k, ph) in self.whine_phase.iter_mut().enumerate() {
            let f = (blade * (k + 1) as f32 * (1.0 + 0.002 * k as f32)).min(fs * 0.45);
            *ph = (*ph + f / fs).fract();
            whine += (*ph * std::f32::consts::TAU).sin() / (k + 1) as f32;
        }
        let spool = (rpm / 12_000.0).clamp(0.0, 1.2);
        let level = (thrust / 50_000.0).max(0.0).powf(0.35).min(2.0);
        let low = self.roar[0].process(self.rng.white());
        let roar = self.roar[1].process(low) * level * 0.3;
        let boost = self.value[BOOST];
        let mut burner = 0.0;
        if boost > 0.01 {
            burner = self.rumble_out() * boost * 1.2;
            if self.rng.chance(40.0 * boost / fs) {
                self.pop(0.3 * boost, 400.0, 2_500.0);
            }
        }
        (whine * spool * 0.05 + roar + burner) * running + self.pops_out()
    }

    fn rocket(&mut self) -> f32 {
        let thrust = self.value[THRUST].max(0.0);
        let running = self.value[RUNNING];
        let level = (thrust / 1.0e5).powf(0.3).min(3.0) * running;
        if level <= 1e-4 {
            return self.pops_out();
        }
        let low = self.roar[0].process(self.rng.white());
        let roar = self.roar[1].process(low) * 0.35;
        let rumble = self.rumble_out();
        // The crackle of shock-laden exhaust: dense random pops.
        if self.rng.chance(220.0 * level.min(1.5) / self.fs) {
            let amp = 0.6 * self.rng.uniform().powi(3) + 0.05;
            self.pop(amp, 600.0, 4_000.0);
        }
        (roar + rumble) * level + self.pops_out() * level.min(1.0)
    }

    fn electric(&mut self) -> f32 {
        let fs = self.fs;
        let rpm = self.value[RPM].max(0.0);
        let load = self.value[LOAD];
        let running = self.value[RUNNING];
        let motor = rpm / 60.0 * 4.0;
        let mut y = 0.0;
        for (k, (ph, amp)) in self
            .whine_phase
            .iter_mut()
            .zip([1.0, 0.4, 0.25])
            .enumerate()
        {
            let f = (motor * [1.0, 3.0, 7.3][k]).min(fs * 0.45);
            *ph = (*ph + f / fs).fract();
            y += (*ph * std::f32::consts::TAU).sin() * amp;
        }
        let road = self.roar[0].process(self.rng.white()) * 0.02 * (rpm / 10_000.0).min(1.0);
        (y * 0.025 * (0.3 + 0.7 * load) + road) * running
    }

    fn thrusters(&mut self) -> f32 {
        let thrust = self.value[THRUST].max(0.0);
        let level = (thrust / 2_000.0).powf(0.4).min(2.0) * self.value[RUNNING];
        self.hiss.process(self.rng.white()) * level * 0.15
    }
}

impl Sound for EngineSound {
    fn set_param(&mut self, name: &str, value: f32) {
        let i = match name {
            "rpm" => RPM,
            "throttle" => THROTTLE,
            "load" => LOAD,
            "boost" => BOOST,
            "thrust" => THRUST,
            "running" => RUNNING,
            _ => return,
        };
        self.target[i] = if i == RPM || i == THRUST {
            value.max(0.0)
        } else {
            value.clamp(0.0, 1.0)
        };
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        // Revs and load glide (a flywheel can't jump), the rest follow quickly.
        let rates = [0.06, 0.03, 0.05, 0.25, 0.08, 0.3];
        for (i, o) in out.iter_mut().enumerate() {
            if i % 32 == 0 {
                for (k, rate) in rates.iter().enumerate() {
                    let a = 1.0 - (-32.0 / (rate * self.fs)).exp();
                    self.value[k] += (self.target[k] - self.value[k]) * a;
                }
            }
            let y = match self.voice {
                EngineVoice::Piston { .. } => self.piston(),
                EngineVoice::Turbine => self.turbine(),
                EngineVoice::Rocket => self.rocket(),
                EngineVoice::Electric => self.electric(),
                EngineVoice::Thrusters => self.thrusters(),
            };
            *o = self.dc.process(y);
        }
        out.len()
    }
}

/// The ground under a vehicle's tyres, as shares 0..1 (they needn't add up to 1).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TyreGround {
    /// Asphalt, concrete, rock, metal.
    pub hard: f32,
    pub gravel: f32,
    /// Dirt, grass, sand.
    pub soft: f32,
    /// Of `soft`, how much is turf: blades swishing past the tread (none on a path worn
    /// bare, which rolls like dirt: a dull rumble and the crackle of fines).
    pub grass: f32,
    pub mud: f32,
    pub snow: f32,
    /// How packed the snow is (0 powder .. 1 a trodden or driven track): a tighter, higher,
    /// faster crunch.
    pub packed: f32,
    /// Cold snow squeaking under the tyres (packed snow below 0 °C, any snow below -4 °C).
    pub squeak: f32,
    /// Standing water or a wet road (hiss and spray).
    pub wet: f32,
}

/// Tyres rolling and sliding. Mono; params `"speed"` m/s, `"slip"` 0..1, `"load"` kg per
/// tyre, and the ground shares `"hard"`, `"gravel"`, `"soft"`, `"grass"`, `"mud"`, `"snow"`,
/// `"packed"`, `"squeak"`, `"wet"` ([`TyreGround`]).
pub struct TyreSound {
    fs: f32,
    rng: Noise,
    speed: f32,
    slip: f32,
    load: f32,
    ground: TyreGround,
    target: (f32, f32, f32, TyreGround),
    road: Biquad,
    road2: Biquad,
    rumble: Biquad,
    grains: Vec<(Biquad, f32, f32)>,
    bubbles: Vec<Bubble>,
    spray: Biquad,
    swish: Biquad,
    swish_mod: OnePole,
    squeal_phase: f32,
    squeal_wobble: OnePole,
    squeal_level: f32,
}

impl TyreSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        let ground = TyreGround {
            hard: 1.0,
            ..Default::default()
        };
        Self {
            fs,
            rng: Noise::new(seed),
            speed: 0.0,
            slip: 0.0,
            load: 400.0,
            ground,
            target: (0.0, 0.0, 400.0, ground),
            road: Biquad::bandpass(fs, 950.0, 0.9),
            road2: Biquad::lowpass(fs, 300.0, 0.7),
            rumble: Biquad::lowpass(fs, 160.0, 0.7),
            grains: Vec::new(),
            bubbles: Vec::new(),
            spray: Biquad::highpass(fs, 1_800.0, 0.7),
            swish: Biquad::bandpass(fs, 4_200.0, 0.6),
            swish_mod: OnePole::new(fs, 20.0),
            squeal_phase: 0.0,
            squeal_wobble: OnePole::new(fs, 12.0),
            squeal_level: 0.0,
        }
    }

    fn grain(&mut self, amp: f32, lo: f32, hi: f32, ms: f32) {
        self.grain_q(amp, lo, hi, ms, 1.2);
    }

    fn grain_q(&mut self, amp: f32, lo: f32, hi: f32, ms: f32, q: f32) {
        if self.grains.len() < 32 {
            let f = self.rng.range(lo, hi);
            let decay = (-1.0 / (ms * 0.001 * self.fs)).exp();
            self.grains
                .push((Biquad::bandpass(self.fs, f, q), amp, decay));
        }
    }
}

impl Sound for TyreSound {
    fn set_param(&mut self, name: &str, value: f32) {
        let g = &mut self.target.3;
        match name {
            "speed" => self.target.0 = value.abs(),
            "slip" => self.target.1 = value.clamp(0.0, 1.0),
            "load" => self.target.2 = value.max(0.0),
            "hard" => g.hard = value.clamp(0.0, 1.0),
            "gravel" => g.gravel = value.clamp(0.0, 1.0),
            "soft" => g.soft = value.clamp(0.0, 1.0),
            "grass" => g.grass = value.clamp(0.0, 1.0),
            "mud" => g.mud = value.clamp(0.0, 1.0),
            "snow" => g.snow = value.clamp(0.0, 1.0),
            "packed" => g.packed = value.clamp(0.0, 1.0),
            "squeak" => g.squeak = value.clamp(0.0, 1.0),
            "wet" => g.wet = value.clamp(0.0, 1.0),
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        for (i, o) in out.iter_mut().enumerate() {
            if i % 64 == 0 {
                let a = 1.0 - (-64.0 / (0.05 * fs)).exp();
                self.speed += (self.target.0 - self.speed) * a;
                self.slip += (self.target.1 - self.slip) * a;
                self.load += (self.target.2 - self.load) * a;
                let (g, t) = (&mut self.ground, self.target.3);
                g.hard += (t.hard - g.hard) * a;
                g.gravel += (t.gravel - g.gravel) * a;
                g.soft += (t.soft - g.soft) * a;
                g.grass += (t.grass - g.grass) * a;
                g.mud += (t.mud - g.mud) * a;
                g.snow += (t.snow - g.snow) * a;
                g.packed += (t.packed - g.packed) * a;
                g.squeak += (t.squeak - g.squeak) * a;
                g.wet += (t.wet - g.wet) * a;
            }
            let v = self.speed;
            let g = self.ground;
            if v < 0.05 && self.grains.is_empty() && self.bubbles.is_empty() {
                *o = 0.0;
                continue;
            }
            let weight = (self.load / 400.0).sqrt().clamp(0.3, 3.0);
            let roll = (v / 25.0).min(2.0);
            // Rolling: tread noise on hard ground, a dull rumble on soft.
            let white = self.rng.white();
            let road = self.road.process(white) * g.hard * roll.powf(1.3) * 0.25;
            let rumble = self.rumble.process(self.rng.white()) * (g.soft + g.mud) * roll * 0.12;
            let low = self.road2.process(white) * g.hard * roll * 0.04;
            // Gravel crunches and pings, snow packs and creaks: grains at a rate set by speed.
            let rate = (v * 40.0).min(900.0) / fs;
            if self.rng.chance(rate * g.gravel) {
                // A few small stones in dirt ping softer than a gravel bed's.
                let amp = self.rng.range(0.02, 0.12) * weight * (0.4 + 0.6 * g.gravel);
                self.grain(amp, 1_200.0, 5_000.0, 4.0);
            }
            // Powder gives way slowly in big soft crunches; a packed track in quick, tight,
            // higher ones.
            let p = g.packed;
            if self.rng.chance(rate * (0.5 + 0.5 * p) * g.snow) {
                let amp = self.rng.range(0.02, 0.08) * weight * (1.0 - 0.3 * p);
                self.grain(amp, 500.0 + 600.0 * p, 1_800.0 + 1_600.0 * p, 9.0 - 5.0 * p);
            }
            // Cold snow squeaks: short narrow chirps.
            if self.rng.chance(rate * 0.12 * g.squeak) {
                let amp = self.rng.range(0.01, 0.04) * weight;
                self.grain_q(amp, 700.0, 1_400.0, 14.0, 6.0);
            }
            // Bare earth: the fines under the tread crackle faintly.
            let fines = (g.soft - g.grass).max(0.0);
            if self.rng.chance(rate * 0.25 * fines) {
                let amp = self.rng.range(0.005, 0.025) * weight;
                self.grain(amp, 700.0, 2_400.0, 3.0);
            }
            // Mud: squelch and sucking bubbles.
            if self.rng.chance((v * 6.0).min(60.0) / fs * g.mud) && self.bubbles.len() < 24 {
                let r = self.rng.range(0.004, 0.015);
                self.bubbles
                    .push(Bubble::new(fs, r, 0.08 * weight, 0.6, 0.0).damped(3.0, fs));
            }
            let mut grains = 0.0;
            for (f, amp, decay) in &mut self.grains {
                grains += f.process(self.rng.white()) * *amp;
                *amp *= *decay;
            }
            self.grains.retain(|g| g.1 > 1e-4);
            let mut bubbles = 0.0;
            for b in &mut self.bubbles {
                bubbles += b.process();
            }
            if i % 256 == 0 {
                self.bubbles.retain(|b| !b.done());
            }
            // Wet: the hiss of water squeezed out of the tread, and spray.
            let spray = self.spray.process(self.rng.white()) * g.wet * roll.powf(1.5) * 0.08;
            // Turf: blades swishing past the tread, in gusts.
            let gust = (0.3 + 4.0 * self.swish_mod.process(self.rng.white()).abs()).min(1.5);
            let swish = self.swish.process(self.rng.white()) * g.grass * roll.min(1.0) * gust * 0.1;
            // Squeal: sliding on dry hard ground makes the rubber sing.
            let squeal_on = smooth(0.12, 0.45, self.slip) * (g.hard - g.wet * 0.7).max(0.0);
            let target = squeal_on * (v / 8.0).min(1.0) * weight;
            self.squeal_level += (target - self.squeal_level) * 0.002;
            let mut squeal = 0.0;
            if self.squeal_level > 1e-4 {
                let wobble = self.squeal_wobble.process(self.rng.white()) * 400.0;
                let f = 1_100.0 + 300.0 * self.slip + wobble;
                self.squeal_phase = (self.squeal_phase + f / fs).fract();
                let s = (self.squeal_phase * std::f32::consts::TAU).sin();
                squeal = (s + 0.3 * s * s * s) * self.squeal_level * 0.09;
            }
            // Sliding on loose ground throws it about instead.
            let scrabble = self.slip * (g.gravel + g.soft + g.snow) * roll;
            if self.rng.chance(scrabble * 300.0 / fs) {
                let amp = self.rng.range(0.03, 0.1);
                self.grain(amp, 800.0, 3_500.0, 6.0);
            }
            *o = road + low + rumble + grains + bubbles + spray + swish + squeal;
        }
        out.len()
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl EngineVoice {
    /// The voice for an engine the vehicles module reports. The contract has no displacement,
    /// so it is guessed from the cylinder count (about half a litre each).
    pub fn from_kind(kind: EngineKind) -> Self {
        match kind {
            EngineKind::Piston { cylinders } => EngineVoice::Piston {
                cylinders: cylinders.max(1),
                litres: 0.3 + 0.55 * cylinders.max(1) as f32,
            },
            EngineKind::Electric => EngineVoice::Electric,
            EngineKind::Turbine => EngineVoice::Turbine,
            EngineKind::Rocket => EngineVoice::Rocket,
            EngineKind::Thrusters => EngineVoice::Thrusters,
        }
    }

    /// Reference distance (full level) and how far it carries, meters.
    fn range(self) -> (f32, f32) {
        match self {
            EngineVoice::Piston { litres, .. } => (2.0 + litres * 0.4, 300.0 + 40.0 * litres),
            EngineVoice::Electric => (1.5, 60.0),
            EngineVoice::Turbine => (8.0, 4_000.0),
            EngineVoice::Rocket => (25.0, 30_000.0),
            EngineVoice::Thrusters => (2.0, 150.0),
        }
    }
}

impl EngineSound {
    /// An engine already in `state`, without gliding up from idle.
    pub fn from_state(fs: f32, state: &EngineState, seed: u64) -> Self {
        let mut e = Self::new(fs, EngineVoice::from_kind(state.kind), seed);
        e.set_state(state);
        e.value = e.target;
        // Still fades in from silence: a voice starting mid-roar would click.
        e.value[RUNNING] = 0.0;
        e
    }

    pub fn set_state(&mut self, s: &EngineState) {
        self.set_param("rpm", s.rpm);
        self.set_param("throttle", s.throttle);
        self.set_param("load", s.load);
        self.set_param("boost", s.boost);
        self.set_param("thrust", s.thrust_n);
        self.set_param("running", if s.running { 1.0 } else { 0.0 });
    }
}

impl TyreGround {
    /// The shares from how the ground sounds underfoot (its material and state: wet, puddles,
    /// snow, frozen), plus how wet its surface is (a wet road hisses even though it soaks
    /// nothing up).
    pub fn from_surface(s: &SurfaceSound, wetness: f32) -> Self {
        Self {
            hard: s.click.clamp(0.0, 1.0),
            gravel: s.grit.clamp(0.0, 1.0).powf(1.5),
            soft: (s.thump * 0.8 * (1.0 - s.click.min(1.0)) + s.rustle * 0.6 + s.hiss * 0.8)
                .clamp(0.0, 1.0),
            grass: (s.rustle * 0.6).clamp(0.0, 1.0),
            mud: s.squelch.clamp(0.0, 1.0),
            snow: (s.crunch - 0.3 * s.grit).clamp(0.0, 1.0),
            packed: if s.crunch > 0.0 {
                s.firmness.clamp(0.0, 1.0)
            } else {
                0.0
            },
            squeak: (s.squeak * 2.5).clamp(0.0, 1.0),
            wet: s.splash.max(wetness * 0.8).clamp(0.0, 1.0),
        }
    }

    fn add(&mut self, o: &Self, k: f32) {
        self.hard += o.hard * k;
        self.gravel += o.gravel * k;
        self.soft += o.soft * k;
        self.grass += o.grass * k;
        self.mud += o.mud * k;
        self.snow += o.snow * k;
        self.packed += o.packed * k;
        self.squeak += o.squeak * k;
        self.wet += o.wet * k;
    }
}

/// A rocket's state when it was where it was, kept for [`rocket_heard`].
#[derive(Clone, Copy)]
struct RocketPast {
    time: f64,
    thrust: f32,
    running: bool,
    at: DVec3,
}

/// What a listener at `ears` hears from a rocket `now`, with sound at `c` m/s: its thrust,
/// whether it was running, where it was and how fast it seemed to move, when the sound
/// arriving now left it. `past` is pushed with now's state and trimmed to what has yet to
/// arrive. A rocket first met mid-flight is heard at once (nothing older is known).
fn rocket_heard(
    past: &mut VecDeque<RocketPast>,
    now: f64,
    s: &EngineState,
    at: DVec3,
    ears: DVec3,
    c: f64,
) -> (f32, bool, DVec3, Vec3) {
    if past.back().is_none_or(|b| b.time < now) {
        past.push_back(RocketPast {
            time: now,
            thrust: s.thrust_n,
            running: s.running,
            at,
        });
    }
    let arrives = |p: &RocketPast| p.time + p.at.distance(ears) / c;
    // Past 90 s of sound (30 km) a launch is too faint to follow.
    while past.len() > 2 && (arrives(&past[1]) <= now || past[0].time < now - 90.0) {
        past.pop_front();
    }
    // Arrival is later for later states while the rocket outruns its sound no faster than
    // sound comes back (always, flying away); coming at you faster than sound, the boom
    // arrives first and this hears the newest state that has arrived.
    let i = past.partition_point(|p| arrives(p) <= now).max(1) - 1;
    let p = past[i];
    let velocity = past.get(i + 1).map_or(Vec3::ZERO, |q| {
        let dt = (arrives(q) - arrives(&p)).max(1e-3);
        ((q.at - p.at) / dt).as_vec3()
    });
    (p.thrust, p.running, p.at, velocity)
}

/// The range rockets play at, m (the biggest launcher's), brought to their own by gain.
const ROCKET_RANGE: (f32, f32) = (4_000.0, 100_000.0);

/// How far tyres are heard, meters.
const TYRE_RANGE_M: f32 = 150.0;

/// The voices playing for one vehicle.
#[derive(Default)]
pub(crate) struct VehicleVoices {
    engine: VoiceId,
    voice: Option<EngineVoice>,
    /// The most a rocket has pushed while heard, N: how far it carries (its cut-off does not
    /// shrink that).
    rocket_peak: f32,
    /// A rocket's recent thrust (time s, N, running), so the listener hears what it did when
    /// the sound left it: a launch 5 km off lifts and cuts off for you 15 s after it does.
    rocket_past: VecDeque<RocketPast>,
    tyres: VoiceId,
    skidding: bool,
    seen: bool,
}

/// What makes vehicle sounds: anything with an engine or wheels.
type VehicleQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static GlobalTransform,
        Option<&'static EngineState>,
        Option<&'static WheelContacts>,
    ),
    Or<(With<EngineState>, With<WheelContacts>)>,
>;

/// Engines and tyres of every vehicle near the listener, from the `EngineState` and
/// `WheelContacts` the vehicles module writes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn vehicle_sounds(
    mut audio: ResMut<Audio>,
    // Only what has an engine or wheels: without the filter this walked every entity with a
    // transform (100 k at the plaza, 0.26 ms a frame on Tobias's PC).
    vehicles: VehicleQuery,
    env: Env,
    surfaces: Res<FootstepSurfaces>,
    settings: Res<AudioSettings>,
    scales: Query<&LocalTimeScale>,
    wear: Option<Res<GroundWear>>,
    time: Res<Time>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut playing: Local<HashMap<Entity, VehicleVoices>>,
) {
    let now = time.elapsed_secs_f64();
    for v in playing.values_mut() {
        v.seen = false;
    }
    if audio.is_running() && settings.vehicles {
        let listener = audio.listener_position();
        let fs = audio.sample_rate();
        for (e, t, engine, wheels) in &vehicles {
            if engine.is_none() && wheels.is_none() {
                continue;
            }
            let p = t.translation();
            let d = p.distance(listener) as f32;
            let v = playing.entry(e).or_default();
            v.seen = true;

            if let Some(s) = engine {
                let voice = EngineVoice::from_kind(s.kind);
                // A rocket is heard as it was when its sound set out (the mixer only delays a
                // voice's start; a launch's lift-off and cut-off must arrive late too).
                let mut heard_state = *s;
                let (mut p, mut d, mut seen_moving) = (p, d, Vec3::ZERO);
                if voice == EngineVoice::Rocket {
                    let c = audio.speed_of_sound().max(1.0) as f64;
                    let (thrust, running, at, velocity) =
                        rocket_heard(&mut v.rocket_past, now, s, p, listener, c);
                    heard_state.thrust_n = thrust;
                    heard_state.running = running;
                    p = at;
                    d = at.distance(listener) as f32;
                    // Half the Doppler drop: a climbing launch outruns sound, and the full
                    // shift takes its roar under hearing.
                    seen_moving = velocity * 0.5;
                }
                let s = &heard_state;
                if voice == EngineVoice::Rocket {
                    v.rocket_peak = v.rocket_peak.max(s.thrust_n);
                }
                let (near, far) = if voice == EngineVoice::Rocket {
                    crate::rocket::range_for(v.rocket_peak)
                } else {
                    voice.range()
                };
                let heard = d < far * 1.1 && (s.running || s.rpm > 1.0 || s.thrust_n > 1.0);
                // A rocket's recordings load while it stands within earshot (on the pad), so a
                // launch has them as it lights.
                if voice == EngineVoice::Rocket && d < far * 1.1 {
                    for path in crate::rocket::recordings_for(s.thrust_n) {
                        let _ = recordings.get(path);
                    }
                }
                if v.voice != Some(voice) || !heard {
                    if !v.engine.is_none() {
                        // A rocket's roar dies by itself at cut-off; a model rocket's recorded
                        // climb plays on a moment.
                        let rocket = v.voice == Some(EngineVoice::Rocket);
                        if rocket {
                            audio.set_param(v.engine, "thrust", 0.0);
                            audio.set_param(v.engine, "running", 0.0);
                        }
                        audio.stop(v.engine, if rocket { 3.0 } else { 0.6 });
                    }
                    v.engine = VoiceId::NONE;
                    v.voice = None;
                    if !heard {
                        v.rocket_peak = 0.0;
                    }
                }
                // A rocket plays at the widest range and is brought to its own by gain, so a
                // launch that lights from nothing carries as far as its full thrust does.
                let rocket_gain_db = (voice == EngineVoice::Rocket)
                    .then(|| crate::rocket::range_gain_db(near, far, d, ROCKET_RANGE));
                if heard && audio.is_playing(v.engine) {
                    audio.set_param(v.engine, "rpm", s.rpm);
                    audio.set_param(v.engine, "throttle", s.throttle);
                    audio.set_param(v.engine, "load", s.load);
                    audio.set_param(v.engine, "boost", s.boost);
                    audio.set_param(v.engine, "thrust", s.thrust_n);
                    audio.set_param(v.engine, "running", if s.running { 1.0 } else { 0.0 });
                    audio.set_param(v.engine, "distance", d);
                    if let Some(db) = rocket_gain_db {
                        audio.set_position(v.engine, p, seen_moving);
                        audio.set_gain_db(v.engine, db);
                    }
                } else if heard {
                    let seed = audio.next_seed();
                    let options = PlayOptions::at(p)
                        .range(near, far)
                        .clock(clock_for(Some(e), &scales))
                        .fade_in(0.3)
                        .reverb(0.2);
                    // Rockets are placed where they were heard from and carry their own delay
                    // (above), at the widest range brought to their own by gain.
                    let options = match rocket_gain_db {
                        Some(db) => options
                            .range(ROCKET_RANGE.0, ROCKET_RANGE.1)
                            .gain_db(db)
                            .no_propagation_delay(),
                        None => options.follow(e),
                    };
                    v.engine = if voice == EngineVoice::Rocket {
                        let wait = audio.is_offline();
                        let mut load = |path: &'static str| {
                            let wanted = crate::rocket::recordings_for(s.thrust_n).contains(&path);
                            wanted
                                .then(|| {
                                    if wait {
                                        recordings.wait(path, 3.0)
                                    } else {
                                        recordings.loaded(path)
                                    }
                                })
                                .flatten()
                        };
                        let (near_bed, far_bed, hobby) = crate::rocket::stretches(seed);
                        let (n, f, h) = (load(near_bed.path), load(far_bed.path), load(hobby.path));
                        let mut r = crate::rocket::RocketSound::new(fs, seed, s.thrust_n, false)
                            .with_recordings(seed, n.as_ref(), f.as_ref(), h.as_ref());
                        r.set_param("thrust", s.thrust_n);
                        r.set_param("running", if s.running { 1.0 } else { 0.0 });
                        r.set_param("distance", d);
                        audio.play_boxed(Box::new(r), options.fade_in(0.0))
                    } else {
                        audio.play(EngineSound::from_state(fs, s, seed), options)
                    };
                    v.voice = Some(voice);
                    if !v.engine.is_none() {
                        let name = match voice {
                            EngineVoice::Piston { .. } => "engine.piston",
                            EngineVoice::Electric => "engine.electric",
                            EngineVoice::Turbine => "engine.turbine",
                            EngineVoice::Rocket => "engine.rocket",
                            EngineVoice::Thrusters => "engine.thrusters",
                        };
                        cues.write(AudioCue {
                            voice: v.engine,
                            position: Some(p),
                            name: name.into(),
                            loudness: (near / 25.0).sqrt().min(1.0),
                        });
                    }
                }
            }

            let Some(w) = wheels else {
                if !v.tyres.is_none() {
                    audio.stop(v.tyres, 0.3);
                    v.tyres = VoiceId::NONE;
                }
                continue;
            };
            // One voice for all the wheels: the mean roll and load, the worst slip, and the
            // ground shared out by how much each wheel carries.
            let n = w.wheels.len().max(1) as f32;
            let mut speed = 0.0;
            let mut slip = 0.0f32;
            let mut load = 0.0;
            let mut ground = TyreGround::default();
            let total: f32 = w.wheels.iter().map(|c| c.load_kg.max(1.0)).sum();
            for c in &w.wheels {
                speed += c.rolling_speed.abs() / n;
                slip = slip.max(c.slip);
                load += c.load_kg / n;
                let material = env.material(c.surface);
                let cell = env.surface_state(c.position);
                let wading = env
                    .water(c.position)
                    .map(|s| (s.surface_height - c.position.y) as f32)
                    .filter(|d| *d > 0.0)
                    .unwrap_or(0.0)
                    .min(1.5);
                // A worn path rolls like bare earth (mud when wet), a trodden track in snow
                // like packed snow, read the same way as footsteps.
                let worn = surfaces.worn_path(
                    material,
                    wear.as_ref().map_or(0.0, |w| w.wear(c.position)),
                    &cell,
                );
                let sound = worn.apply(&surfaces.get(material)).with_state(
                    &cell,
                    worn.absorbency(material.absorbency),
                    env.temperature(c.position),
                    wading,
                    &worn.snow,
                );
                let share = c.load_kg.max(1.0) / total;
                ground.add(&TyreGround::from_surface(&sound, cell.wetness), share);
            }
            let moving = speed > 0.3 || slip > 0.1;
            let stopped = speed < 0.05 && slip < 0.02;
            if d > TYRE_RANGE_M * 1.1 || (stopped && !v.tyres.is_none()) {
                if !v.tyres.is_none() {
                    audio.stop(v.tyres, 0.3);
                }
                v.tyres = VoiceId::NONE;
            } else if moving && !audio.is_playing(v.tyres) && d < TYRE_RANGE_M {
                let seed = audio.next_seed();
                v.tyres = audio.play(
                    TyreSound::new(fs, seed),
                    PlayOptions::at(p)
                        .range(2.0, TYRE_RANGE_M)
                        .follow(e)
                        .clock(clock_for(Some(e), &scales))
                        .fade_in(0.15)
                        .reverb(0.15),
                );
            }
            if audio.is_playing(v.tyres) {
                for (name, value) in [
                    ("speed", speed),
                    ("slip", slip),
                    ("load", load),
                    ("hard", ground.hard),
                    ("gravel", ground.gravel),
                    ("soft", ground.soft),
                    ("grass", ground.grass),
                    ("mud", ground.mud),
                    ("snow", ground.snow),
                    ("packed", ground.packed),
                    ("squeak", ground.squeak),
                    ("wet", ground.wet),
                ] {
                    audio.set_param(v.tyres, name, value);
                }
            }
            // A skid starting is something to hear (and for AI to notice).
            let skid = slip > 0.4 && speed > 3.0 && ground.hard > 0.5 && ground.wet < 0.5;
            if skid && !v.skidding && !v.tyres.is_none() {
                cues.write(AudioCue {
                    voice: v.tyres,
                    position: Some(p),
                    name: "tyre.skid".into(),
                    loudness: (0.3 + 0.5 * slip).min(1.0),
                });
            }
            v.skidding = if v.skidding { slip > 0.25 } else { skid };
        }
    }
    // Vehicles gone, out of earshot or audio off.
    playing.retain(|_, v| {
        if !v.seen {
            if !v.engine.is_none() {
                audio.stop(v.engine, 0.6);
            }
            if !v.tyres.is_none() {
                audio.stop(v.tyres, 0.3);
            }
        }
        v.seen
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(sound: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let mut buf = vec![0.0; (secs * FS) as usize];
        let n = sound.fill(&mut buf);
        buf.truncate(n);
        buf
    }

    fn rms(x: &[f32]) -> f32 {
        let x = &x[x.len() / 3..];
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// The strongest frequency between `lo` and `hi` Hz (a plain DFT scan, 1 Hz steps).
    fn dominant(x: &[f32], lo: f32, hi: f32) -> f32 {
        let x = &x[x.len() / 2..];
        let mut best = (0.0, 0.0);
        let mut f = lo;
        while f <= hi {
            let w = std::f32::consts::TAU * f / FS;
            let (mut re, mut im) = (0.0f32, 0.0f32);
            for (n, v) in x.iter().enumerate().step_by(2) {
                re += v * (w * n as f32).cos();
                im += v * (w * n as f32).sin();
            }
            let m = re * re + im * im;
            if m > best.1 {
                best = (f, m);
            }
            f += 1.0;
        }
        best.0
    }

    fn v8(rpm: f32, throttle: f32, load: f32) -> EngineSound {
        let mut e = EngineSound::new(
            FS,
            EngineVoice::Piston {
                cylinders: 8,
                litres: 5.0,
            },
            3,
        );
        e.set_param("rpm", rpm);
        e.value[RPM] = rpm;
        e.set_param("throttle", throttle);
        e.set_param("load", load);
        e
    }

    #[test]
    fn a_v8_fires_four_times_a_turn_and_gets_louder_with_load() {
        // 1 800 rpm = 30 turns/s; a V8 fires 4 times per turn = 120 Hz.
        let x = render(&mut v8(1_800.0, 0.3, 0.3), 1.0);
        let f = dominant(&x, 60.0, 200.0);
        assert!((f - 120.0).abs() < 6.0, "firing at {f} Hz");
        let idle = rms(&render(&mut v8(1_800.0, 0.0, 0.05), 1.0));
        let pulling = rms(&render(&mut v8(1_800.0, 1.0, 1.0), 1.0));
        assert!(pulling > idle * 1.5, "idle {idle} pulling {pulling}");
        let screaming = rms(&render(&mut v8(6_500.0, 1.0, 1.0), 1.0));
        assert!(screaming > pulling, "{pulling} vs {screaming}");
        assert!(screaming < 1.0);
    }

    #[test]
    fn every_engine_makes_sound_and_stops_when_off() {
        for voice in [
            EngineVoice::Turbine,
            EngineVoice::Rocket,
            EngineVoice::Electric,
            EngineVoice::Thrusters,
            EngineVoice::Piston {
                cylinders: 4,
                litres: 1.6,
            },
        ] {
            let mut e = EngineSound::new(FS, voice, 1);
            e.set_param("rpm", 9_000.0);
            e.set_param("thrust", 80_000.0);
            e.set_param("throttle", 1.0);
            e.set_param("load", 1.0);
            let on = rms(&render(&mut e, 1.0));
            assert!(on > 0.003 && on < 1.0, "{voice:?}: {on}");
            e.set_param("running", 0.0);
            render(&mut e, 2.0);
            let off = rms(&render(&mut e, 1.0));
            assert!(off < on * 0.05, "{voice:?} still going: {off}");
        }
    }

    #[test]
    fn tyres_squeal_sliding_on_tarmac_but_not_on_gravel() {
        let tyre = |hard: f32, gravel: f32, slip: f32| {
            let mut t = TyreSound::new(FS, 2);
            t.set_param("speed", 15.0);
            t.set_param("slip", slip);
            t.set_param("hard", hard);
            t.set_param("gravel", gravel);
            render(&mut t, 2.0)
        };
        let rolling = tyre(1.0, 0.0, 0.0);
        let sliding = tyre(1.0, 0.0, 0.8);
        let squeal = dominant(&sliding, 900.0, 1_800.0);
        assert!(rms(&sliding) > rms(&rolling) * 2.0, "no squeal");
        assert!(
            (1_000.0..1_700.0).contains(&squeal),
            "squeal at {squeal} Hz"
        );
        let gravel = tyre(0.0, 1.0, 0.0);
        let gravel_slide = tyre(0.0, 1.0, 0.8);
        assert!(rms(&gravel) > 0.003, "gravel is silent");
        // Sliding on gravel is louder (stones thrown about) but has no tonal squeal.
        assert!(rms(&gravel_slide) > rms(&gravel));
        let stopped = {
            let mut t = TyreSound::new(FS, 2);
            rms(&render(&mut t, 1.0))
        };
        assert!(stopped < 1e-4);
    }

    #[test]
    fn tyres_read_the_ground_from_its_footstep_sound() {
        let g = |name: &str, wet: f32| {
            TyreGround::from_surface(&SurfaceSound::preset(name).unwrap(), wet)
        };
        let road = g("concrete", 0.0);
        assert!(
            road.hard > 0.9 && road.gravel < 0.05 && road.soft < 0.1,
            "{road:?}"
        );
        assert!(g("concrete", 0.8).wet > 0.5, "a wet road hisses");
        let gravel = g("gravel", 0.0);
        assert!(gravel.gravel > 0.9 && gravel.hard < 0.1, "{gravel:?}");
        assert!(g("mud", 0.0).mud > 0.9);
        assert!(g("snow", 0.0).snow > 0.9);
        assert!(g("grass", 0.0).soft > 0.7);
    }

    /// The tyres' ground on `name` worn `wear` deep, as `vehicle_sounds` reads it.
    fn worn_ground(name: &str, wear: f32, temperature_c: f32) -> TyreGround {
        let mats = engine_world::SurfaceMaterials::default();
        let m = mats.get(mats.id(name).unwrap());
        let surfaces = FootstepSurfaces::default();
        let cell = engine_world::SurfaceCell::default();
        let w = surfaces.worn_path(m, wear, &cell);
        let s = w.apply(&surfaces.get(m)).with_state(
            &cell,
            w.absorbency(m.absorbency),
            temperature_c,
            0.0,
            &w.snow,
        );
        TyreGround::from_surface(&s, 0.0)
    }

    fn rolling_on(g: TyreGround) -> Vec<f32> {
        let mut t = TyreSound::new(FS, 5);
        t.set_param("speed", 12.0);
        t.set_param("load", 400.0);
        for (name, v) in [
            ("hard", g.hard),
            ("gravel", g.gravel),
            ("soft", g.soft),
            ("grass", g.grass),
            ("mud", g.mud),
            ("snow", g.snow),
            ("packed", g.packed),
            ("squeak", g.squeak),
            ("wet", g.wet),
        ] {
            t.set_param(name, v);
        }
        render(&mut t, 2.0)
    }

    /// RMS above 3 kHz (after the first third).
    fn high_rms(x: &[f32]) -> f32 {
        let mut hp = Biquad::highpass(FS, 3_000.0, 0.707);
        let y: Vec<f32> = x.iter().map(|&v| hp.process(v)).collect();
        rms(&y)
    }

    #[test]
    fn tyres_on_a_worn_path_roll_like_dirt_and_on_a_snow_track_like_packed_snow() {
        let meadow = worn_ground("grass", 0.0, 12.0);
        let path = worn_ground("grass", 1.0, 12.0);
        let dirt = TyreGround::from_surface(&SurfaceSound::preset("path").unwrap(), 0.0);
        assert!(meadow.grass > 0.5, "{meadow:?}");
        assert_eq!(path, dirt);
        assert!(path.grass < 0.01 && path.soft > 0.3, "{path:?}");
        // The meadow swishes (blades past the tread, high up), the bare path doesn't.
        let bare = TyreGround {
            grass: 0.0,
            ..meadow
        };
        let (m, b) = (high_rms(&rolling_on(meadow)), high_rms(&rolling_on(bare)));
        assert!(m > b * 1.5, "meadow {m}, without blades {b}");
        assert!(rms(&rolling_on(path)) > 0.003);
        // Snow: a driven track is packed; its crunch is higher than powder's.
        let powder = worn_ground("snow", 0.0, -2.0);
        let track = worn_ground("snow", 1.0, -2.0);
        assert!(
            powder.packed < 0.01 && track.packed > 0.7,
            "{powder:?} {track:?}"
        );
        // Mean frequency, from how fast the signal changes (√(Σ diff² / Σ x²) · fs / 2π).
        let centroid = |x: &[f32]| {
            let d: f32 = x.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
            let e: f32 = x.iter().map(|v| v * v).sum();
            (d / e.max(1e-12)).sqrt() * FS / std::f32::consts::TAU
        };
        let (cp, ct) = (centroid(&rolling_on(powder)), centroid(&rolling_on(track)));
        assert!(ct > cp * 1.2, "powder {cp} Hz, track {ct} Hz");
        // It squeaks only in the cold.
        assert_eq!(worn_ground("snow", 1.0, 3.0).squeak, 0.0);
        assert!(worn_ground("snow", 1.0, -8.0).squeak > 0.3);
    }

    #[test]
    fn a_rocket_is_heard_as_it_was_when_its_sound_left_it() {
        let mut past = VecDeque::new();
        let ears = DVec3::ZERO;
        let mut heard = |t: f64, running: bool, at: DVec3| {
            let s = EngineState {
                kind: EngineKind::Rocket,
                running,
                thrust_n: if running { 1.0e6 } else { 0.0 },
                ..Default::default()
            };
            rocket_heard(&mut past, t, &s, at, ears, 343.0)
        };
        // Standing 343 m off, lit at 0.5 s and cut off at 1.5 s: heard from 1.5 s to 2.5 s.
        let pad = DVec3::new(343.0, 0.0, 0.0);
        let mut seen = Vec::new();
        for f in 0..100 {
            let t = f as f64 / 30.0;
            seen.push((t, heard(t, (0.5..1.5).contains(&t), pad).1));
        }
        let at = |t: f64| seen.iter().rev().find(|s| s.0 <= t).unwrap().1;
        assert!(!at(1.2));
        assert!(at(2.0));
        assert!(!at(2.8));
        // Climbing away faster than sound, it is still heard climbing (where it was then).
        let mut past = VecDeque::new();
        let mut last = DVec3::ZERO;
        for f in 0..300 {
            let t = f as f64 / 30.0;
            let at = DVec3::new(343.0, 500.0 * t, 0.0);
            let s = EngineState {
                kind: EngineKind::Rocket,
                running: true,
                thrust_n: 1.0e6,
                ..Default::default()
            };
            let (_, running, from, _) = rocket_heard(&mut past, t, &s, at, ears, 343.0);
            assert!(running);
            assert!(
                from.y >= last.y,
                "heard from where it was, rising: {from} after {last}"
            );
            last = from;
        }
        assert!(last.y > 500.0 && last.y < 500.0 * 9.0, "{last}");
    }
}
