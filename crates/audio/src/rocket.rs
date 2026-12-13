//! Rocket engines, heard (`EngineKind::Rocket`): from a hobby motor's hiss to a heavy launcher
//! shaking the ground kilometres off.
//!
//! What a launch sounds like, after the acoustics measurements of large rockets (Gee, Neilsen
//! et al. on crackle and the noise of the Space Launch System and Falcon 9; McInerny 1990s on
//! launch-vehicle noise spectra):
//!
//! * **The roar** is turbulent mixing noise whose spectrum peaks lower the bigger the engine
//!   (a Strouhal number over a wider, faster plume): a few hundred hertz for a hobby motor,
//!   some tens of hertz for an orbital launcher. It rolls: the plume's big eddies swell and
//!   fade it over a second or two.
//! * **Crackle** is what makes a launch unmistakable: sharp, positive-going shocks in the
//!   waveform (a skewed pressure signal from the supersonic plume), heard as tearing pops. They
//!   steepen as they travel, so far off a launch still crackles while the rest goes dull;
//!   the voice keeps its crackle bright with distance against the mixer's air absorption.
//! * **Ignition** is a deep thump and a rush as the engines light, the roar swelling up from
//!   it; **cut-off** is a dull chuff as the thrust collapses.
//!
//! Under the synthesis play real launches ([`NEAR_BEDS`], [`FAR_BED`]: a Space Shuttle and a
//! Delta IV Heavy from the Cape's viewing sites, and a launch from some 20 km off, all rumble),
//! a steady stretch of each looped and crossfaded so it never jumps, near or far by the
//! listener's distance; a hobby motor plays a recorded model-rocket launch ([`HOBBY_TAKES`]) as
//! it lights. Without the recordings (tests, offline before they load) the synthesis plays
//! alone at full strength.
//!
//! [`RocketSound`] is driven by `"thrust"` (N) and `"running"`, as the vehicles module writes
//! `EngineState`, and `"distance"` (m, from the listener). [`range_for`] gives the voice's
//! reference distance from its thrust, so a heavy launcher carries across the land while a
//! hobby rocket is heard across a field.

use crate::Sound;
use crate::dsp::{Biquad, Noise, OnePole, soft_clip};
use crate::recordings::Recording;
use crate::stream::{OggStream, Resampled};

/// The thrust of a reference engine, N (a small orbital stage's engine).
const REF_N: f32 = 1.0e5;

/// The voice's reference distance (full level) and how far it carries, m, for `thrust` N:
/// 25 m for a hobby motor up to 4 km for a heavy launcher, heard 25 times that far (a heavy
/// launch rumbles 30 km off).
pub fn range_for(thrust: f32) -> (f32, f32) {
    let r = (40.0 * (thrust.max(1.0) / REF_N).powf(0.8)).clamp(25.0, 4_000.0);
    (r, (r * 25.0).max(3_000.0))
}

/// How big an engine pushing `thrust` N is, 0 (a hobby motor) .. 1 (a heavy launcher).
fn size_of(thrust: f32) -> f32 {
    ((thrust.max(1.0) / 1.0e3).log10() / 4.5).clamp(0.0, 1.0)
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The gain, dB, that makes a voice played at range `played` (reference, max) sound as one at
/// `near`..`far` would `d` m off (the mixer's inverse-distance law and fade-out).
pub fn range_gain_db(near: f32, far: f32, d: f32, played: (f32, f32)) -> f32 {
    let law = |r: f32| r / d.max(r);
    let fade = 1.0 - smooth((d - 0.8 * far) / (0.2 * far));
    let g = law(near) / law(played.0) * fade;
    20.0 * g.max(1e-5).log10()
}

/// The roar's spectral peak, Hz, for `thrust` N: lower the bigger the engine.
pub fn peak_hz(thrust: f32) -> f32 {
    (160.0 / (thrust.max(1.0) / 1.0e6).powf(0.22)).clamp(30.0, 600.0)
}

/// A steady stretch of a recorded launch: the file, from and to (s), and its RMS there.
#[derive(Clone, Copy, Debug)]
pub struct Stretch {
    pub path: &'static str,
    pub from: f32,
    pub to: f32,
    pub rms: f32,
}

/// Launches heard from a viewing site a few kilometres off (full band, crackling).
pub const NEAR_BEDS: [Stretch; 2] = [
    // The Space Shuttle.
    Stretch {
        path: "fetched/audio/foley/rockets/klangfabrik_launch_near_220127.ogg",
        from: 4.0,
        to: 70.0,
        rms: 0.138,
    },
    // A Delta IV Heavy (heavily limited: steady and dense).
    Stretch {
        path: "fetched/audio/foley/rockets/cocoabeachproductions_launch_near_258357.ogg",
        from: 108.0,
        to: 162.0,
        rms: 0.63,
    },
];

/// A launch from some 20 km off: all rumble under 400 Hz.
pub const FAR_BED: Stretch = Stretch {
    path: "fetched/audio/foley/rockets/felixblume_launch_far_613855.ogg",
    from: 12.0,
    to: 92.0,
    rms: 0.202,
};

/// Model rockets going up: lighting, the motor's rush and the climb, a few seconds each.
pub const HOBBY_TAKES: [Stretch; 4] = [
    Stretch {
        path: "fetched/audio/foley/rockets/mensageirocs_model_rocket_232680.ogg",
        from: 1.95,
        to: 7.6,
        rms: 0.114,
    },
    Stretch {
        path: "fetched/audio/foley/rockets/mensageirocs_model_rocket_232680.ogg",
        from: 8.45,
        to: 14.8,
        rms: 0.119,
    },
    Stretch {
        path: "fetched/audio/foley/rockets/mensageirocs_model_rocket_232680.ogg",
        from: 20.45,
        to: 27.6,
        rms: 0.118,
    },
    Stretch {
        path: "fetched/audio/foley/rockets/qubodup_model_rocket_840511.ogg",
        from: 0.05,
        to: 2.0,
        rms: 0.066,
    },
];

/// The recordings' level at full thrust (RMS, before distance), against the synthesis's ~0.38.
const BED_RMS: f32 = 0.3;
const HOBBY_RMS: f32 = 0.025;

/// How much of the synthesized roar stays under a recorded bed (the crackle and the thumps
/// stay whole).
const ROAR_UNDER_BED: f32 = 0.45;

/// The recordings a rocket's voice plays, picked by its seed: `(near, far, hobby)`.
pub fn stretches(seed: u64) -> (Stretch, Stretch, Stretch) {
    (
        NEAR_BEDS[(seed % NEAR_BEDS.len() as u64) as usize],
        FAR_BED,
        HOBBY_TAKES[((seed / 7) % HOBBY_TAKES.len() as u64) as usize],
    )
}

/// Thrust above which an engine plays recorded launches, N (a sounding rocket's motor); below
/// it a model rocket's.
const BIG_N: f32 = 3.0e4;

/// The recordings an engine pushing `thrust` N may play; every rocket recording for one not
/// yet lit (how big it is is not known until it pushes).
pub fn recordings_for(thrust: f32) -> Vec<&'static str> {
    let mut paths = Vec::new();
    if thrust <= 1.0 || thrust >= BIG_N {
        paths.extend(NEAR_BEDS.iter().map(|s| s.path));
        paths.push(FAR_BED.path);
    }
    if thrust < BIG_N {
        paths.extend(HOBBY_TAKES.iter().map(|s| s.path));
    }
    paths.dedup();
    paths
}

/// One stretch of a recording looped without a seam: two passes half a loop apart, each
/// silent as it jumps back while the other is at full strength.
struct Looped {
    a: Resampled<OggStream>,
    b: Resampled<OggStream>,
    /// Loop length, output samples, and where pass `a` is in it (0..1).
    len: f32,
    phase: f32,
    norm: f32,
    bufs: [Vec<f32>; 2],
    gain: f32,
}

impl Looped {
    fn new(rec: &Recording, s: &Stretch, fs: f32, seed: u64) -> Option<Self> {
        let span = s.to - s.from;
        let phase = (seed % 997) as f32 / 997.0;
        let open = |at: f32| -> Option<Resampled<OggStream>> {
            let st = OggStream::new(rec.bytes.clone())
                .ok()?
                .looping(s.from, s.to)
                .starting_at(s.from + at.fract() * span);
            Some(Resampled::new(st, rec.rate as f32, fs))
        };
        Some(Self {
            a: open(phase)?,
            b: open(phase + 0.5)?,
            len: span * fs,
            phase,
            norm: 1.0 / s.rms.max(1e-3),
            bufs: [Vec::new(), Vec::new()],
            gain: 0.0,
        })
    }

    /// Add to `out`, ramping to `gain` (as an RMS) across it.
    fn add(&mut self, out: &mut [f32], gain: f32) {
        let n = out.len();
        for (buf, s) in self.bufs.iter_mut().zip([&mut self.a, &mut self.b]) {
            buf.resize(n, 0.0);
            let got = s.fill(buf);
            buf[got..].fill(0.0);
        }
        let (g0, g1) = (self.gain, gain * self.norm);
        let step = 1.0 / self.len.max(1.0);
        for (i, o) in out.iter_mut().enumerate() {
            let w = (self.phase * std::f32::consts::PI).sin();
            let v = (self.phase * std::f32::consts::PI).cos().abs();
            let g = g0 + (g1 - g0) * (i as f32 / n.max(1) as f32);
            *o += (self.bufs[0][i] * w + self.bufs[1][i] * v) * g;
            self.phase = (self.phase + step).fract();
        }
        self.gain = g1;
    }
}

/// A recorded model-rocket launch, played once from its lighting.
struct Take {
    s: Resampled<OggStream>,
    left: usize,
    gain: f32,
    buf: Vec<f32>,
}

impl Take {
    fn new(rec: &Recording, s: &Stretch, fs: f32) -> Option<Self> {
        let st = OggStream::new(rec.bytes.clone()).ok()?.starting_at(s.from);
        let total = ((s.to - s.from) * fs) as usize;
        Some(Self {
            s: Resampled::new(st, rec.rate as f32, fs),
            left: total,
            gain: HOBBY_RMS / s.rms.max(1e-3),
            buf: Vec::new(),
        })
    }

    fn add(&mut self, out: &mut [f32], fs: f32) {
        let n = out.len().min(self.left);
        if n == 0 {
            return;
        }
        self.buf.resize(n, 0.0);
        let got = self.s.fill(&mut self.buf);
        self.buf[got..].fill(0.0);
        let fade = (0.3 * fs) as usize;
        for (i, o) in out[..n].iter_mut().enumerate() {
            let left = self.left - i;
            let f = (left as f32 / fade as f32).min(1.0);
            *o += self.buf[i] * self.gain * f;
        }
        self.left -= n;
    }
}

/// The recordings under a rocket's synthesis.
#[derive(Default)]
struct Beds {
    near: Option<Looped>,
    far: Option<Looped>,
    /// A model rocket's launch, ready to play when it lights; playing once it has.
    take: Option<Take>,
    taking: bool,
}

/// A rocket engine. Mono; params `"thrust"` N, `"running"` 0 or 1, `"distance"` m.
pub struct RocketSound {
    fs: f32,
    rng: Noise,
    thrust: f32,
    target: f32,
    running: f32,
    distance: f32,
    /// The thrust the roar's filters are tuned to.
    tuned: f32,
    /// Lit: past the ignition.
    lit: bool,
    peak: Biquad,
    body: Biquad,
    air: Biquad,
    brown: f32,
    rumble: Biquad,
    swell: [OnePole; 2],
    /// Crackle: the current shock's level and decay, and its undershoot.
    shock: f32,
    shock_decay: f32,
    under: f32,
    crackle_hp: Biquad,
    /// Ignition and cut-off: a thump's level and its resonator phase.
    thump: f32,
    thump_phase: f32,
    thump_hz: f32,
    rush: f32,
    rush_band: Biquad,
    /// How loud the thump and the rush are (by the engine's size), and how long since it lit
    /// (samples, while that is still being judged).
    boom_scale: (f32, f32),
    lighting: u32,
    /// Thrust a moment ago, for a cut-off.
    was: f32,
    since: u32,
    beds: Beds,
    /// How much of the synthesized roar plays (less over a recording).
    roar_mix: f32,
}

impl RocketSound {
    /// `lit`: already burning (a voice restarted mid-flight), so no ignition.
    pub fn new(fs: f32, seed: u64, thrust: f32, lit: bool) -> Self {
        let f = peak_hz(thrust.max(REF_N * 0.1));
        Self {
            fs,
            rng: Noise::new(seed | 1),
            thrust: if lit { thrust } else { 0.0 },
            target: thrust,
            running: if lit { 1.0 } else { 0.0 },
            distance: 100.0,
            tuned: thrust,
            lit,
            peak: Biquad::bandpass(fs, f, 0.6),
            body: Biquad::lowpass(fs, f * 8.0, 0.7),
            air: Biquad::highpass(fs, 20.0, 0.7),
            brown: 0.0,
            rumble: Biquad::lowpass(fs, f * 1.2, 0.7),
            swell: [OnePole::new(fs, 0.7), OnePole::new(fs, 2.3)],
            shock: 0.0,
            shock_decay: 0.0,
            under: 0.0,
            crackle_hp: Biquad::highpass(fs, 350.0, 0.7),
            thump: 0.0,
            thump_phase: 0.0,
            thump_hz: 40.0,
            rush: 0.0,
            rush_band: Biquad::bandpass(fs, 700.0, 0.6),
            boom_scale: (0.0, 0.0),
            lighting: u32::MAX,
            was: 0.0,
            since: 0,
            beds: Beds::default(),
            roar_mix: 1.0,
        }
    }

    /// Play real launches under the synthesis: `near`, `far` and `hobby` as [`stretches`]
    /// picks them, each `None` when not fetched (the synthesis then plays alone).
    pub fn with_recordings(
        mut self,
        seed: u64,
        near: Option<&Recording>,
        far: Option<&Recording>,
        hobby: Option<&Recording>,
    ) -> Self {
        let (n, f, h) = stretches(seed);
        let fs = self.fs;
        self.beds.near = near.and_then(|r| Looped::new(r, &n, fs, seed));
        self.beds.far = far.and_then(|r| Looped::new(r, &f, fs, seed / 3));
        if !self.lit {
            self.beds.take = hobby.and_then(|r| Take::new(r, &h, fs));
        }
        self
    }

    fn retune(&mut self) {
        let f = peak_hz(self.thrust);
        self.peak.retune(Biquad::bandpass(self.fs, f, 0.6));
        self.body
            .retune(Biquad::lowpass(self.fs, (f * 8.0).min(9_000.0), 0.7));
        self.rumble
            .retune(Biquad::lowpass(self.fs, (f * 1.2).min(400.0), 0.7));
        self.tuned = self.thrust;
    }

    /// How big the engine is, 0 (a hobby motor) .. 1 (a heavy launcher).
    fn size(&self) -> f32 {
        size_of(self.thrust)
    }

    /// The recordings under the synthesis, by how hard the engine pushes, how big it is and
    /// how far off it is heard.
    fn add_recordings(&mut self, out: &mut [f32]) {
        let size = self.size();
        let level = (self.thrust / REF_N).powf(0.25).min(1.4) / 1.4 * self.running;
        // Recorded launches for orbital engines; within some 6 km the viewing-site sound,
        // the far rumble beyond 14 km, between them both.
        let big = smooth((size - 0.35) / 0.25);
        let far = smooth((self.distance - 6_000.0) / 8_000.0);
        let mut bed = 0.0;
        if let Some(n) = &mut self.beds.near {
            let w = big * (1.0 - far);
            n.add(out, BED_RMS * level * w);
            bed += w;
        }
        if let Some(f) = &mut self.beds.far {
            let w = big * far;
            f.add(out, BED_RMS * level * w);
            bed += w;
        }
        if self.beds.taking
            && let Some(t) = &mut self.beds.take
        {
            t.add(out, self.fs);
            bed = bed.max((t.left > 0) as u8 as f32);
        }
        self.roar_mix = 1.0 - (1.0 - ROAR_UNDER_BED) * bed.min(1.0);
    }

    fn sample(&mut self) -> f32 {
        let fs = self.fs;
        let on = self.running * (self.thrust > 1.0) as u8 as f32;
        // The level of the source, by how hard it pushes (compressed: the reference distance
        // already carries the size).
        let level = (self.thrust / REF_N).powf(0.25).min(1.4) * on;
        let size = self.size();
        // The roar: noise round the peak, a broad body above it, and a deep rumble under.
        let w = self.rng.white();
        self.brown = (self.brown + w * 0.04) * 0.995;
        let swell = 1.0
            + 0.35 * self.swell[0].process(self.rng.white() * 6.0)
            + 0.25 * self.swell[1].process(self.rng.white() * 6.0);
        let roar = (self.peak.process(w) * 0.9
            + self.body.process(w) * (0.35 - 0.2 * size)
            + self.rumble.process(self.brown) * (1.0 + 2.5 * size))
            * swell.max(0.2);
        // Crackle: shocks arriving as a Poisson train, heavy-tailed in strength, each a sharp
        // rise decaying in under a millisecond with a slower undershoot.
        let rate = 120.0 + 380.0 * size;
        if self.rng.chance(rate * level.min(1.0) / fs) {
            let u = self.rng.uniform();
            let amp = 0.15 + 1.6 * u * u * u * u;
            self.shock += amp;
            self.under += amp * 0.25;
            self.shock_decay = (-1.0 / (self.rng.range(0.0002, 0.0009) * fs)).exp();
        }
        let crack = self.shock - self.under;
        self.shock *= self.shock_decay;
        self.under *= (-1.0 / (0.004 * fs)).exp();
        // Kept bright with distance (the shocks steepen as they travel) against the air's
        // dulling in the mixer.
        let bright = 1.0 + (self.distance / 600.0).min(12.0);
        let crackle = self.crackle_hp.process(crack) * 0.22 * bright * (0.5 + 0.5 * size);
        // Ignition and cut-off.
        let mut boom = 0.0;
        if self.thump > 1e-4 {
            self.thump_phase = (self.thump_phase + self.thump_hz / fs).fract();
            boom =
                (self.thump_phase * std::f32::consts::TAU).sin() * self.thump * self.boom_scale.0;
            self.thump *= (-1.0 / (0.35 * fs)).exp();
        }
        if self.rush > 1e-4 {
            boom += self.rush_band.process(self.rng.white()) * self.rush * self.boom_scale.1;
            self.rush *= (-1.0 / (0.5 * fs)).exp();
        }
        let y = (roar * 0.45 * self.roar_mix + crackle) * level + boom;
        self.air.process(soft_clip(y * 0.7) / 0.7)
    }
}

impl Sound for RocketSound {
    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "thrust" => self.target = value.max(0.0),
            "running" => {
                if value <= 0.5 {
                    self.target = 0.0;
                }
            }
            "distance" => self.distance = value.max(0.0),
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        for (i, o) in out.iter_mut().enumerate() {
            if i % 32 == 0 {
                // Thrust builds over a few tenths of a second and dies a little slower.
                let tau = if self.target > self.thrust { 0.25 } else { 0.4 };
                let a = 1.0 - (-32.0 / (tau * self.fs)).exp();
                self.thrust += (self.target - self.thrust) * a;
                let want = if self.target > 1.0 { 1.0 } else { 0.0 };
                self.running += (want - self.running) * (1.0 - (-32.0 / (0.15 * self.fs)).exp());
                if (self.thrust / self.tuned.max(1.0) - 1.0).abs() > 0.15 {
                    self.retune();
                }
                // Lit: a deep thump and a rush, the roar swelling up out of it, as big as the
                // engine turns out to be while its thrust builds.
                if !self.lit && self.target > 1.0 {
                    self.lit = true;
                    self.lighting = 0;
                    self.thump = 1.0;
                    self.rush = 1.0;
                    self.boom_scale = (0.0, 0.0);
                }
                if self.lighting < (0.6 * self.fs) as u32 {
                    self.lighting += 32;
                    let size = size_of(self.target);
                    self.beds.taking = self.target < BIG_N;
                    self.boom_scale.0 = self.boom_scale.0.max(0.05 + 0.85 * size * size);
                    self.boom_scale.1 = self.boom_scale.1.max(0.04 + 0.21 * size);
                    self.thump_hz = 55.0 - 30.0 * size;
                }
                // Cut off: thrust collapsing from full, a dull chuff.
                self.since += 32;
                if self.since as f32 > 0.2 * self.fs {
                    if self.lit && self.was > 1.0 && self.target < 0.3 * self.was {
                        let size = size_of(self.was);
                        self.thump = 1.0;
                        self.rush = 1.0;
                        self.boom_scale = (0.03 + 0.42 * size * size, 0.02 + 0.1 * size);
                        self.thump_hz = 70.0 - 30.0 * size;
                        self.lit = false;
                    }
                    self.was = self.target;
                    self.since = 0;
                }
            }
            *o = self.sample();
        }
        self.add_recordings(out);
        out.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(s: &mut RocketSound, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * FS) as usize];
        s.fill(&mut out);
        out
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32).sqrt()
    }

    /// How skewed the signal is: crackle is positive-going shocks.
    fn skew(s: &[f32]) -> f32 {
        let n = s.len() as f32;
        let m = s.iter().sum::<f32>() / n;
        let v = s.iter().map(|x| (x - m).powi(2)).sum::<f32>() / n;
        let k = s.iter().map(|x| (x - m).powi(3)).sum::<f32>() / n;
        k / v.powf(1.5).max(1e-12)
    }

    #[test]
    fn a_big_engine_is_heard_farther_and_roars_lower() {
        let (small, _) = range_for(5_000.0);
        let (big, far) = range_for(7.6e6);
        assert!(small <= 25.0 && big > 1_000.0 && far > 15_000.0);
        assert!(peak_hz(7.6e6) < 0.4 * peak_hz(5_000.0));
    }

    #[test]
    fn ignition_thumps_then_the_roar_swells_and_crackles() {
        let mut r = RocketSound::new(FS, 3, 7.6e6, false);
        r.set_param("thrust", 7.6e6);
        r.set_param("running", 1.0);
        let x = render(&mut r, 4.0);
        let at = |t: f32| (t * FS) as usize;
        let lighting = rms(&x[..at(0.3)]);
        let roar = rms(&x[at(2.0)..at(4.0)]);
        assert!(lighting > 0.02, "{lighting}");
        assert!(roar > 0.05, "{roar}");
        // Crackle above the roar: the highs are positive-skewed shocks.
        let mut hp = Biquad::highpass(FS, 2_000.0, 0.7);
        let highs: Vec<f32> = x[at(2.0)..].iter().map(|&v| hp.process(v)).collect();
        assert!(skew(&highs) > 0.3, "skew {}", skew(&highs));
    }

    #[test]
    fn cut_off_lets_the_roar_die() {
        let mut r = RocketSound::new(FS, 5, 1.0e6, true);
        r.set_param("thrust", 1.0e6);
        r.set_param("running", 1.0);
        let on = render(&mut r, 1.0);
        r.set_param("running", 0.0);
        let _ = render(&mut r, 2.5);
        let off = render(&mut r, 1.0);
        assert!(rms(&off) < 0.05 * rms(&on), "{} {}", rms(&off), rms(&on));
    }

    #[test]
    fn a_rocket_is_brought_to_its_own_range_by_gain() {
        let wide = (4_000.0, 100_000.0);
        // Within its reference distance, full level; beyond, the inverse-distance law of its
        // own reference against the wide one; past its reach, silence.
        assert!(range_gain_db(25.0, 3_000.0, 10.0, wide).abs() < 0.01);
        assert!((range_gain_db(25.0, 3_000.0, 100.0, wide) + 12.04).abs() < 0.1);
        let (near, far) = range_for(7.6e6);
        let g = range_gain_db(near, far, 8_000.0, wide);
        assert!((g - 20.0 * (near / 4_000.0).log10()).abs() < 0.1, "{g}");
        assert!(range_gain_db(near, far, far * 1.01, wide) < -90.0);
    }

    #[test]
    fn a_recorded_launch_loops_without_a_seam() {
        // Run where the recordings are fetched; elsewhere there is nothing to loop.
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut recs = crate::recordings::Recordings::with_root(root);
        let Some(rec) = recs.wait(NEAR_BEDS[0].path, 10.0) else {
            return;
        };
        // A two-second stretch, looped twice over.
        let s = Stretch {
            from: 20.0,
            to: 22.0,
            ..NEAR_BEDS[0]
        };
        let mut bed = Looped::new(&rec, &s, FS, 11).expect("opens");
        let mut out = vec![0.0; (5.0 * FS) as usize];
        for c in out.chunks_mut(512) {
            bed.add(c, 0.1);
        }
        let out = &out[(0.1 * FS) as usize..];
        // Steady in level, window by window (each pass is silent as it jumps back), and at
        // the level asked for.
        let w = (0.25 * FS) as usize;
        let levels: Vec<f32> = out.chunks(w).filter(|c| c.len() == w).map(rms).collect();
        let (lo, hi) = levels
            .iter()
            .fold((f32::MAX, 0.0f32), |(a, b), &l| (a.min(l), b.max(l)));
        assert!(hi / lo < 2.0, "{levels:?}");
        let all = rms(out);
        assert!((0.05..0.2).contains(&all), "{all}");
    }
}
