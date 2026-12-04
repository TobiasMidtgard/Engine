//! Mills: a waterwheel turning in its race. Put a [`Waterwheel`] on the wheel's entity and it
//! is heard within [`WHEEL_RANGE_M`] of the listener: the water pouring and churning, a paddle
//! slapping into the race each time one comes round, the wooden axle groaning in its bearing
//! once or twice a turn, a loose knock in the shaft now and then and water dripping off the
//! rising paddles. The beat follows the wheel: give its `rpm`, or leave that out and the speed
//! is read from how the entity turns.

use std::collections::HashMap;

use engine_core::math::{Quat, Vec3};
use engine_core::prelude::*;

use crate::dsp::{Biquad, Bubble, Noise, OnePole, Resonator, decay_coef};
use crate::layers::{Layer, Layered};
use crate::recordings::{Recording, Recordings};
use crate::systems::clock_for;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Waterwheels farther away than this aren't played, meters.
pub const WHEEL_RANGE_M: f32 = 60.0;

/// A waterwheel (or any wheel turning in water: a paddle steamer's, a noria). Sound only; the
/// owner turns the mesh.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[require(Transform)]
#[serde(default)]
pub struct Waterwheel {
    /// Wheel radius, meters (a village mill's is 2–3).
    pub radius_m: f32,
    /// Paddles (buckets) round the rim.
    pub paddles: u32,
    /// Turns per minute; `None` reads the speed from the entity's rotation about `axis`.
    pub rpm: Option<f32>,
    /// The axle, in the entity's own frame.
    pub axis: Vec3,
    /// How much water drives it, 0..1: an undershot wheel in a stream ≈ 0.6, an overshot wheel
    /// under a flume 1.0, a dry wheel 0.
    pub wet: f32,
    pub gain_db: f32,
}

impl Default for Waterwheel {
    fn default() -> Self {
        Self {
            radius_m: 2.5,
            paddles: 16,
            rpm: None,
            axis: Vec3::X,
            wet: 0.7,
            gain_db: 0.0,
        }
    }
}

// ---------------------------------------------------------------- the sound

/// Most splash and drip bubbles ringing at once.
const MAX_BUBBLES: usize = 32;
/// Most knocks and creak pulses ringing at once.
const MAX_HITS: usize = 12;

struct Hit {
    modes: [Resonator; 3],
    weights: [f32; 3],
    /// Noise burst through `click` at the start (the contact itself).
    burst: f32,
    burst_decay: f32,
    click: Biquad,
    pan: f32,
}

/// One groan of the axle: a stick-slip pulse train gliding in pitch under an envelope.
struct Groan {
    /// Samples into the groan and its length.
    t: u32,
    len: u32,
    f0: f32,
    glide: f32,
    amp: f32,
    /// Phase toward the next slip, 0..1.
    phase: f32,
}

/// A waterwheel turning. Stereo. Params: `"rpm"`, `"wet"` 0..1.
pub struct WaterwheelSound {
    fs: f32,
    rng: Noise,
    radius: f32,
    paddles: u32,
    rpm: f32,
    rpm_target: f32,
    wet: f32,
    wet_target: f32,
    /// Fraction of a turn, 0..1.
    turn: f64,
    /// Turns since it started (paddle timing), and paddles that have entered the water.
    turns: f64,
    paddle: u64,
    /// Turn fractions the axle groans at, and how many of them (1 or 2).
    groan_at: [f64; 2],
    groans: usize,
    knock_at: f64,
    // Continuous water.
    churn: [Biquad; 2],
    churn_low: [Biquad; 2],
    pour: [Biquad; 2],
    swell: OnePole,
    /// Wash after each slap (envelope) and its filter.
    wash: f32,
    wash_decay: f32,
    wash_f: [Biquad; 2],
    // Slaps: noise burst level and its filters, the thump.
    slap: f32,
    slap_decay: f32,
    slap_f: [Biquad; 2],
    slap_pan: f32,
    thump: Resonator,
    /// Slaps waiting to land (samples to go, strength), for timing jitter.
    pending: Vec<(u32, f32)>,
    bubbles: Vec<(Bubble, f32)>,
    hits: Vec<Hit>,
    groan: Option<Groan>,
    groan_modes: [Resonator; 4],
    drip_rate: f32,
    t: u32,
    out_hp: [Biquad; 2],
}

impl WaterwheelSound {
    pub fn new(fs: f32, wheel: &Waterwheel, seed: u64) -> Self {
        let mut rng = Noise::new(seed);
        let radius = wheel.radius_m.clamp(0.3, 12.0);
        let groans = if rng.chance(0.5) { 1 } else { 2 };
        let g0 = rng.uniform() as f64;
        let groan_at = [g0, (g0 + rng.range(0.42, 0.58) as f64).fract()];
        let knock_at = rng.uniform() as f64;
        // A bigger wheel has a heavier axle: lower groans and a deeper thump.
        let s = (2.5 / radius).sqrt();
        let groan_modes = [
            Resonator::new(fs, rng.range(150.0, 190.0) * s, 0.09),
            Resonator::new(fs, rng.range(380.0, 460.0) * s, 0.06),
            Resonator::new(fs, rng.range(880.0, 1_050.0) * s, 0.035),
            Resonator::new(fs, rng.range(1_800.0, 2_300.0), 0.02),
        ];
        let rpm = wheel.rpm.unwrap_or(0.0).max(0.0);
        let wet = wheel.wet.clamp(0.0, 1.0);
        Self {
            fs,
            radius,
            paddles: wheel.paddles.clamp(1, 64),
            rpm,
            rpm_target: rpm,
            wet,
            wet_target: wet,
            turn: rng.uniform() as f64,
            turns: 0.0,
            paddle: 0,
            groan_at,
            groans,
            knock_at,
            churn: [
                Biquad::bandpass(fs, 650.0, 0.55),
                Biquad::bandpass(fs, 720.0, 0.55),
            ],
            churn_low: [
                Biquad::lowpass(fs, 220.0, 0.6),
                Biquad::lowpass(fs, 240.0, 0.6),
            ],
            pour: [
                Biquad::bandpass(fs, 2_600.0, 0.7),
                Biquad::bandpass(fs, 2_900.0, 0.7),
            ],
            swell: OnePole::new(fs, 0.7),
            wash: 0.0,
            wash_decay: decay_coef(fs, 0.9),
            wash_f: [
                Biquad::bandpass(fs, 1_100.0, 0.6),
                Biquad::bandpass(fs, 1_250.0, 0.6),
            ],
            slap: 0.0,
            slap_decay: decay_coef(fs, 0.07),
            slap_f: [
                Biquad::bandpass(fs, 700.0, 0.9),
                Biquad::bandpass(fs, 760.0, 0.9),
            ],
            slap_pan: 0.0,
            thump: Resonator::new(fs, 95.0 * s, 0.12),
            pending: Vec::with_capacity(8),
            bubbles: Vec::with_capacity(MAX_BUBBLES),
            hits: Vec::with_capacity(MAX_HITS),
            groan: None,
            groan_modes,
            drip_rate: 0.0,
            t: 0,
            out_hp: [
                Biquad::highpass(fs, 35.0, 0.7),
                Biquad::highpass(fs, 35.0, 0.7),
            ],
            rng,
        }
    }

    /// Turns per second now.
    fn rps(&self) -> f32 {
        self.rpm / 60.0
    }

    /// A paddle hits the water with `strength` 0..1.
    fn slap(&mut self, strength: f32) {
        let fs = self.fs;
        let r = &mut self.rng;
        let wet = self.wet;
        let size = (self.radius / 2.5).clamp(0.4, 2.5);
        let amp = strength * wet.max(0.15) * r.range(0.7, 1.15);
        self.slap = self.slap.max(amp);
        self.slap_decay = decay_coef(fs, r.range(0.05, 0.11) * size.sqrt());
        let f = r.range(520.0, 950.0) / size.powf(0.3);
        self.slap_f = [
            Biquad::bandpass(fs, f, 0.9),
            Biquad::bandpass(fs, f * r.range(1.05, 1.2), 0.9),
        ];
        self.slap_pan = r.range(-0.35, 0.35);
        self.thump.process(amp * 0.9 * size.sqrt());
        self.wash = self.wash.max(amp * 0.8);
        // The splash throws droplets that land and a few bubbles caught under the paddle.
        let n = (3.0 + 6.0 * wet * strength) as usize;
        for _ in 0..n {
            if self.bubbles.len() >= MAX_BUBBLES {
                break;
            }
            let radius = r.range(0.0012, 0.006);
            let b = Bubble::new(
                fs,
                radius,
                amp * r.range(0.04, 0.14),
                r.range(0.05, 0.3),
                r.range(0.0, 0.35),
            );
            self.bubbles.push((b, r.range(-0.6, 0.6)));
        }
    }

    /// A wooden knock: the shaft's loose wedge or a gear tooth.
    fn knock(&mut self, amp: f32) {
        if self.hits.len() >= MAX_HITS {
            return;
        }
        let fs = self.fs;
        let r = &mut self.rng;
        let s = (2.5 / self.radius).sqrt();
        let f = r.range(200.0, 290.0) * s;
        self.hits.push(Hit {
            modes: [
                Resonator::new(fs, f, r.range(0.05, 0.09)),
                Resonator::new(fs, f * r.range(2.3, 2.8), 0.04),
                Resonator::new(fs, f * r.range(5.1, 6.3), 0.018),
            ],
            weights: [1.0, 0.55, 0.25],
            burst: amp,
            burst_decay: decay_coef(fs, 0.004),
            click: Biquad::bandpass(fs, r.range(1_500.0, 2_600.0), 1.0),
            pan: r.range(-0.25, 0.25),
        });
    }

    fn start_groan(&mut self) {
        let fs = self.fs;
        // Slower wheels groan longer and lower: the wood sticks longer before it slips.
        let rps = self.rps().max(0.02);
        let radius = self.radius;
        let r = &mut self.rng;
        let len = (r.range(0.35, 0.8) / (rps * 6.0).sqrt().clamp(0.6, 1.6)).clamp(0.25, 1.2);
        let s = (2.5 / radius).sqrt();
        self.groan = Some(Groan {
            t: 0,
            len: (len * fs) as u32,
            f0: r.range(85.0, 170.0) * s,
            glide: r.range(-0.35, 0.5),
            amp: r.range(0.5, 1.0),
            phase: 0.0,
        });
    }
}

impl Sound for WaterwheelSound {
    fn channels(&self) -> usize {
        2
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if !value.is_finite() {
            return;
        }
        match name {
            "rpm" => self.rpm_target = value.abs().min(120.0),
            "wet" => self.wet_target = value.clamp(0.0, 1.0),
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let frames = out.len() / 2;
        for f in 0..frames {
            if self.t.is_multiple_of(64) {
                let k = 1.0 - (-64.0 / (0.6 * fs)).exp();
                self.rpm += (self.rpm_target - self.rpm) * k;
                self.wet += (self.wet_target - self.wet) * k;
                // Water runs off the rising paddles: more the faster and wetter it turns.
                self.drip_rate =
                    (3.0 + 14.0 * self.rps() * self.paddles as f32 / 4.0).min(40.0) * self.wet / fs;
            }
            self.t = self.t.wrapping_add(1);

            // --- the turn: paddles, groans, knocks
            let rps = self.rps();
            let before = self.turn;
            self.turn += rps as f64 / fs as f64;
            let wrapped = self.turn >= 1.0;
            if wrapped {
                self.turn -= 1.0;
            }
            let total = self.turns + rps as f64 / fs as f64;
            let entered = (total * self.paddles as f64).floor() as u64;
            if rps > 0.005 && entered != (self.turns * self.paddles as f64).floor() as u64 {
                // Slower wheels slap more gently; a few ms of jitter so it's not a metronome.
                let strength = (0.35 + 0.65 * (rps * 6.0).min(1.0)) * self.rng.range(0.75, 1.0);
                let delay = (self.rng.range(0.0, 0.025) * fs) as u32;
                self.pending.push((delay, strength));
                self.paddle = self.paddle.wrapping_add(1);
            }
            self.turns = total;
            let after = self.turn;
            let crossed = |at: f64| {
                if wrapped {
                    at >= before || at < after
                } else {
                    at >= before && at < after
                }
            };
            if rps > 0.005 {
                for i in 0..self.groans {
                    if crossed(self.groan_at[i]) && self.groan.is_none() && self.rng.chance(0.85) {
                        self.start_groan();
                    }
                }
                if crossed(self.knock_at) && self.rng.chance(0.35) {
                    let a = self.rng.range(0.15, 0.4);
                    self.knock(a);
                }
            }
            let mut i = 0;
            while i < self.pending.len() {
                if self.pending[i].0 == 0 {
                    let (_, s) = self.pending.swap_remove(i);
                    self.slap(s);
                } else {
                    self.pending[i].0 -= 1;
                    i += 1;
                }
            }
            if self.rng.chance(self.drip_rate) && self.bubbles.len() < MAX_BUBBLES {
                let b = Bubble::new(
                    fs,
                    self.rng.range(0.0015, 0.0045),
                    self.rng.range(0.01, 0.045),
                    self.rng.range(0.1, 0.5),
                    0.0,
                );
                let pan = self.rng.range(-0.7, 0.7);
                self.bubbles.push((b, pan));
            }

            // --- continuous water: churn round the wheel, the pour, slow swells
            let wet = self.wet;
            let speed = (rps * 6.0).min(1.5);
            let swell = 1.0 + 3.0 * self.swell.process(self.rng.white());
            let churn_amp = wet * (0.12 + 0.12 * speed) * swell.max(0.25);
            let pour_amp = wet * wet * 0.03;
            let mut ch = [0.0f32; 2];
            for (c, o) in ch.iter_mut().enumerate() {
                let n = self.rng.white();
                *o = self.churn[c].process(n) * churn_amp
                    + self.churn_low[c].process(n) * churn_amp * 2.0
                    + self.pour[c].process(self.rng.white()) * pour_amp;
            }

            // --- slaps and their wash
            let n = self.rng.white();
            let (sl, sr) = crate::dsp::pan_gains(self.slap_pan);
            let burst = [
                self.slap_f[0].process(n) * self.slap,
                self.slap_f[1].process(self.rng.white()) * self.slap,
            ];
            self.slap *= self.slap_decay;
            let thump = self.thump.process(0.0) * 0.15;
            let wn = self.rng.white();
            let wash = [
                self.wash_f[0].process(wn) * self.wash * 0.25,
                self.wash_f[1].process(self.rng.white()) * self.wash * 0.25,
            ];
            self.wash *= self.wash_decay;
            ch[0] += burst[0] * sl * 1.4 + thump + wash[0];
            ch[1] += burst[1] * sr * 1.4 + thump + wash[1];

            // --- bubbles and drips
            for (b, pan) in &mut self.bubbles {
                let x = b.process();
                ch[0] += x * (0.5 - 0.5 * *pan);
                ch[1] += x * (0.5 + 0.5 * *pan);
            }
            self.bubbles.retain(|(b, _)| !b.done());

            // --- the axle groan: stick-slip pulses through the wood's modes
            let mut excite = 0.0;
            if let Some(g) = &mut self.groan {
                let u = g.t as f32 / g.len.max(1) as f32;
                // Swells in, holds, lets go.
                let env = (u * 6.0).min(1.0) * (1.0 - u).powf(0.7) * g.amp;
                let f0 = g.f0 * (1.0 + g.glide * (u * std::f32::consts::PI).sin());
                g.phase += f0 / fs * self.rng.range(0.9, 1.1);
                if g.phase >= 1.0 {
                    g.phase -= 1.0;
                    excite = env * self.rng.range(0.6, 1.0);
                }
                g.t += 1;
                if g.t >= g.len {
                    self.groan = None;
                }
            }
            let mut groan = 0.0;
            if excite != 0.0 || self.groan.is_some() || !self.groan_modes[0].quiet() {
                for (m, w) in self.groan_modes.iter_mut().zip([1.0, 0.7, 0.4, 0.15]) {
                    groan += m.process(excite) * w;
                }
            }
            let groan = groan * 0.07;
            ch[0] += groan * 1.05;
            ch[1] += groan * 0.95;

            // --- knocks
            for h in &mut self.hits {
                let b = h.click.process(self.rng.white()) * h.burst;
                let ex = h.burst;
                h.burst *= h.burst_decay;
                let mut x = b * 0.5;
                for (m, w) in h.modes.iter_mut().zip(h.weights) {
                    x += m.process(ex * 0.08) * w;
                }
                ch[0] += x * (0.5 - 0.5 * h.pan);
                ch[1] += x * (0.5 + 0.5 * h.pan);
            }
            self.hits
                .retain(|h| h.burst > 1e-5 || !h.modes.iter().all(|m| m.quiet()));

            out[f * 2] = self.out_hp[0].process(ch[0]);
            out[f * 2 + 1] = self.out_hp[1].process(ch[1]);
        }
        out.len() / 2
    }
}

// ---------------------------------------------------------------- the system

#[derive(Default)]
pub(crate) struct WheelVoices {
    wheels: HashMap<Entity, Wheel>,
}

struct Wheel {
    voice: VoiceId,
    last_rot: Option<Quat>,
    /// Smoothed turns per minute read from the rotation.
    rpm: f32,
    sent_rpm: f32,
    sent_wet: f32,
    seen: bool,
}

/// Turns per second about `axis` (world, unit) between two rotations `dt` seconds apart.
fn turn_rate(prev: Quat, now: Quat, axis: Vec3, dt: f32) -> f32 {
    let mut d = now * prev.inverse();
    // Shortest way round: the wheel never turns half a turn in one frame.
    if d.w < 0.0 {
        d = -d;
    }
    let (a, angle) = d.to_axis_angle();
    if !angle.is_finite() || dt <= 0.0 {
        return 0.0;
    }
    angle * a.dot(axis) / dt / std::f32::consts::TAU
}

#[allow(clippy::too_many_arguments)]
/// Water pouring over a weir, under the wheel's water.
pub const WEIR: &str = "fetched/audio/ambience/mill/benniknop_weir_351359.ogg";
/// A real wheel turning in its race: churn and wood.
pub const WHEEL: &str = "fetched/audio/ambience/mill/tombinambur_waterwheel_344180.ogg";

/// A wheel's sound: the synthesis (paddles in time with the turning, the axle, drips) with
/// the recorded water and wheel under it when they are loaded. The recorded wheel follows
/// the turning's speed in level only, so its own rhythm stays a texture under the paddles.
pub(crate) fn wheel_sound(
    fs: f32,
    wheel: &Waterwheel,
    rpm: f32,
    seed: u64,
    weir: Option<&Recording>,
    turning: Option<&Recording>,
) -> Box<dyn Sound> {
    let mut sound = WaterwheelSound::new(fs, wheel, seed);
    sound.set_param("rpm", rpm);
    if weir.is_none() && turning.is_none() {
        return Box::new(sound);
    }
    let mut s = Layered::new(sound, fs);
    let start = |rec: &Recording| (seed % 991) as f32 / 991.0 * rec.secs * 0.8;
    if let Some(rec) = weir
        && let Some(stream) = rec.open(fs, start(rec), Some(0.0))
    {
        s = s.with(
            Layer::new(stream)
                .gain(rec.gain_for(0.02))
                .follow("wet", |w| w / 0.7),
        );
    }
    if let Some(rec) = turning
        && let Some(stream) = rec.open(fs, start(rec), Some(0.0))
    {
        s = s.with(
            Layer::new(stream)
                .gain(rec.gain_for(0.016))
                .follow("rpm", |r| (r / 12.0).clamp(0.0, 1.6).powf(0.7)),
        );
    }
    s.set_param("wet", wheel.wet);
    s.set_param("rpm", rpm);
    Box::new(s)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn waterwheel_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    wheels: Query<(Entity, &GlobalTransform, &Waterwheel)>,
    scales: Query<&LocalTimeScale>,
    time: Res<Time>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<WheelVoices>,
) {
    if !wheels.is_empty() {
        recordings.get(WEIR);
        recordings.get(WHEEL);
    }
    for w in state.wheels.values_mut() {
        w.seen = false;
    }
    let dt = time.delta_secs();
    let on = audio.is_running() && settings.water;
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    for (e, t, wheel) in &wheels {
        let p = t.translation();
        let rot = t.rotation();
        let entry = state.wheels.entry(e).or_insert(Wheel {
            voice: VoiceId::NONE,
            last_rot: None,
            rpm: wheel.rpm.unwrap_or(0.0),
            sent_rpm: -1.0,
            sent_wet: -1.0,
            seen: true,
        });
        entry.seen = true;
        let rpm = match wheel.rpm {
            Some(r) => r.abs(),
            None => {
                if let Some(prev) = entry.last_rot
                    && dt > 0.0
                {
                    let axis = (rot * wheel.axis).normalize_or_zero();
                    let measured = (turn_rate(prev, rot, axis, dt) * 60.0).abs();
                    let k = 1.0 - (-dt / 0.3).exp();
                    entry.rpm += (measured - entry.rpm) * k;
                }
                entry.rpm
            }
        };
        entry.last_rot = Some(rot);
        entry.rpm = rpm;
        let d = p.distance(listener) as f32;
        let heard = on && d < WHEEL_RANGE_M;
        if !heard {
            if !entry.voice.is_none() {
                audio.stop(entry.voice, 1.0);
                entry.voice = VoiceId::NONE;
            }
            continue;
        }
        if audio.is_playing(entry.voice) {
            if (rpm - entry.sent_rpm).abs() > 0.02 {
                audio.set_param(entry.voice, "rpm", rpm);
                entry.sent_rpm = rpm;
            }
            if (wheel.wet - entry.sent_wet).abs() > 0.01 {
                audio.set_param(entry.voice, "wet", wheel.wet);
                entry.sent_wet = wheel.wet;
            }
            continue;
        }
        let seed = audio.next_seed();
        let sound = wheel_sound(
            fs,
            wheel,
            rpm,
            seed,
            recordings.loaded(WEIR).as_ref(),
            recordings.loaded(WHEEL).as_ref(),
        );
        let r = wheel.radius_m.clamp(0.3, 12.0);
        entry.voice = audio.play_boxed(
            sound,
            PlayOptions::at(p)
                .range(1.2 * r, WHEEL_RANGE_M + 10.0)
                .follow(e)
                .clock(clock_for(Some(e), &scales))
                .gain_db(wheel.gain_db)
                .fade_in(1.5)
                .reverb(0.25),
        );
        entry.sent_rpm = rpm;
        entry.sent_wet = wheel.wet;
        if !entry.voice.is_none() {
            cues.write(AudioCue {
                voice: entry.voice,
                position: Some(p),
                name: "waterwheel".into(),
                loudness: (0.2 * wheel.wet * (r / 2.5).sqrt()).min(1.0),
            });
        }
    }
    // Wheels that went away.
    state.wheels.retain(|_, w| {
        if !w.seen && !w.voice.is_none() {
            audio.stop(w.voice, 1.0);
        }
        w.seen
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn wheel_sound(rpm: f32, seed: u64) -> WaterwheelSound {
        let w = Waterwheel {
            rpm: Some(rpm),
            ..Default::default()
        };
        WaterwheelSound::new(FS, &w, seed)
    }

    #[test]
    fn paddles_slap_once_each_as_the_wheel_turns() {
        for rpm in [6.0f32, 12.0] {
            let mut s = wheel_sound(rpm, 3);
            let secs = 20.0;
            let before = s.paddle;
            let mut buf = vec![0.0; (secs * FS) as usize * 2];
            s.fill(&mut buf);
            let slaps = (s.paddle - before) as f32;
            let expected = rpm / 60.0 * 16.0 * secs;
            assert!(
                (slaps - expected).abs() <= 2.0,
                "{rpm} rpm: {slaps} slaps, expected {expected}"
            );
            assert!(buf.iter().all(|x| x.is_finite()));
            let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(peak < 1.0 && peak > 0.02, "peak {peak}");
        }
    }

    #[test]
    fn a_stopped_dry_wheel_is_quiet_and_extremes_stay_sane() {
        let w = Waterwheel {
            rpm: Some(0.0),
            wet: 0.0,
            ..Default::default()
        };
        let mut s = WaterwheelSound::new(FS, &w, 1);
        let mut buf = vec![0.0; (2.0 * FS) as usize * 2];
        s.fill(&mut buf);
        assert!(buf.iter().all(|x| x.abs() < 1e-3));

        let w = Waterwheel {
            rpm: Some(120.0),
            wet: 1.0,
            radius_m: 12.0,
            paddles: 64,
            ..Default::default()
        };
        let mut s = WaterwheelSound::new(FS, &w, 2);
        s.set_param("rpm", f32::NAN);
        let mut buf = vec![0.0; (5.0 * FS) as usize * 2];
        s.fill(&mut buf);
        assert!(buf.iter().all(|x| x.is_finite() && x.abs() < 1.5));
    }

    #[test]
    fn the_turn_rate_is_read_from_the_rotation() {
        let axis = Vec3::X;
        let dt = 1.0 / 60.0;
        // 10 rpm = 1/6 turn a second.
        let step = std::f32::consts::TAU / 6.0 * dt;
        let a = Quat::from_axis_angle(axis, 3.0);
        let b = Quat::from_axis_angle(axis, 3.0 + step);
        let rps = turn_rate(a, b, axis, dt);
        assert!((rps * 60.0 - 10.0).abs() < 0.05, "{}", rps * 60.0);
        // Across the wrap at a full turn.
        let a = Quat::from_axis_angle(axis, std::f32::consts::TAU - step * 0.5);
        let b = Quat::from_axis_angle(axis, step * 0.5);
        let rps = turn_rate(a, b, axis, dt);
        assert!((rps * 60.0 - 10.0).abs() < 0.05, "{}", rps * 60.0);
    }

    /// Renders listening clips and prints levels per second and the spectral centroid:
    /// `ENGINE_AUDIO_CLIPS=dir cargo test -p engine_audio --lib render_mill_and_fire_clips
    /// -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn render_mill_and_fire_clips() {
        use crate::ambience::{CollapseSound, FireSound};
        let dir = std::path::PathBuf::from(
            std::env::var("ENGINE_AUDIO_CLIPS").unwrap_or_else(|_| "target/clips".into()),
        );
        std::fs::create_dir_all(&dir).unwrap();
        let secs = 20.0;
        let frames = (secs * FS) as usize;
        let stereo = |s: &mut dyn Sound| {
            let ch = s.channels();
            let mut buf = vec![0.0; frames * ch];
            let n = s.fill(&mut buf);
            buf.truncate(n * ch);
            if ch == 1 {
                buf.iter().flat_map(|v| [*v, *v]).collect::<Vec<f32>>()
            } else {
                buf
            }
        };
        let clips: Vec<(&str, Vec<f32>)> = vec![
            ("waterwheel_6rpm", stereo(&mut wheel_sound(6.0, 7))),
            ("waterwheel_12rpm", stereo(&mut wheel_sound(12.0, 8))),
            ("fire_300m2", {
                let mut f = FireSound::new(FS, 21);
                f.set_param("size", 300.0);
                stereo(&mut f)
            }),
            (
                "collapse_400kg",
                stereo(&mut CollapseSound::new(FS, 400.0, 5)),
            ),
        ];
        for (name, x) in clips {
            let path = dir.join(format!("{name}.wav"));
            crate::save_wav(&path, &x, FS).unwrap();
            println!("{} ({:.1} s)", path.display(), x.len() as f32 / 2.0 / FS);
            for (i, c) in x.chunks(FS as usize * 2).enumerate() {
                let rms = (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt();
                let peak = c.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                // Spectral centroid from zero crossings and a crude DFT-free estimate: the
                // mean absolute slope over the mean level, in Hz.
                let l: Vec<f32> = c.iter().step_by(2).copied().collect();
                let slope: f32 =
                    l.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f32>() / l.len() as f32;
                let level: f32 = l.iter().map(|v| v.abs()).sum::<f32>() / l.len() as f32;
                let centroid = FS / (2.0 * std::f32::consts::PI) * slope / level.max(1e-9)
                    * std::f32::consts::FRAC_PI_2;
                println!(
                    "  {i:>2}s rms {:>6.1} dB peak {:>6.1} dB centroid ~{:>5.0} Hz",
                    crate::dsp::to_db(rms),
                    crate::dsp::to_db(peak),
                    centroid
                );
            }
        }
    }
}
