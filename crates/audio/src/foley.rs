//! Foley built from struck bodies and bands of noise ([`Foley`]): the shared machinery of the
//! work sounds (`work.rs`) and the traversal sounds (`traversal.rs`). A [`Strike`] drives a
//! body's modes with one push or a stick-slip train of them; a [`Burst`] is noise through a
//! band, as grains or a circling scrape, or gliding (a whoosh). Recorded takes play under it.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::Sound;
use crate::animal_takes::TakeSound;
use crate::dsp::{Biquad, Noise, Resonator};

/// A struck body: modes (resonator, weight) driven by `count` half-sine pushes of `w`
/// samples, `every` samples apart (a stick-slip squeal is many), from `at`.
pub(crate) struct Strike {
    pub at: u32,
    pub w: u32,
    pub force: f32,
    pub count: u32,
    pub every: u32,
    pub modes: Vec<(Resonator, f32)>,
}

/// Noise through a band: `at`, `len` samples, the share of it rising, a level, how much of it
/// comes as grains (0 none), a wobble (Hz, 0 none) for a circling scrape, and a glide of the
/// band's centre from one frequency to another (Hz, with its Q) for a whoosh.
pub(crate) struct Burst {
    pub at: u32,
    pub len: u32,
    pub band: Biquad,
    pub amp: f32,
    pub attack: f32,
    pub grains: f32,
    pub wobble: f32,
    pub glide: Option<(f32, f32, f32)>,
}

/// Modes at `f` times each ratio: (ratio, t60 s, weight).
pub(crate) fn modes(fs: f32, f: f32, ratios: &[(f32, f32, f32)]) -> Vec<(Resonator, f32)> {
    ratios
        .iter()
        .map(|&(r, t60, w)| (Resonator::new(fs, f * r, t60), w))
        .collect()
}

/// Strikes and bursts, with recorded takes under them. Mono.
pub(crate) struct Foley {
    pub fs: f32,
    pub t: u32,
    pub len: u32,
    pub rng: Noise,
    pub strikes: Vec<Strike>,
    pub bursts: Vec<Burst>,
    /// Recorded takes, each from its start.
    pub takes: Vec<(u32, TakeSound)>,
    /// How loud the synthesis plays.
    pub synth: f32,
    scratch: Vec<f32>,
}

impl Foley {
    pub fn new(fs: f32, rng: Noise) -> Self {
        Self::from_parts(fs, rng, Vec::new(), Vec::new(), 0.0)
    }

    pub fn from_parts(
        fs: f32,
        rng: Noise,
        strikes: Vec<Strike>,
        bursts: Vec<Burst>,
        secs: f32,
    ) -> Self {
        Self {
            fs,
            t: 0,
            len: (secs * fs).max(0.0) as u32,
            rng,
            strikes,
            bursts,
            takes: Vec::new(),
            synth: 1.0,
            scratch: Vec::new(),
        }
    }

    /// Seconds to samples.
    pub fn s(&self, secs: f32) -> u32 {
        (secs * self.fs).max(0.0) as u32
    }

    /// Make it last at least `secs`.
    pub fn last(&mut self, secs: f32) {
        self.len = self.len.max(self.s(secs));
    }

    /// One push of `w` s into `modes`, at `at` s.
    pub fn strike(&mut self, at: f32, w: f32, force: f32, modes: Vec<(Resonator, f32)>) {
        self.strikes.push(Strike {
            at: self.s(at),
            w: self.s(w).max(1),
            force,
            count: 1,
            every: 0,
            modes,
        });
    }

    /// `count` pushes at `rate` /s into `modes`, from `at` s: a squeal or a creak.
    pub fn squeal(
        &mut self,
        at: f32,
        count: u32,
        rate: f32,
        force: f32,
        modes: Vec<(Resonator, f32)>,
    ) {
        self.strikes.push(Strike {
            at: self.s(at),
            w: self.s(0.0004).max(1),
            force,
            count,
            every: self.s(1.0 / rate.max(1.0)).max(2),
            modes,
        });
    }

    /// Noise through `band` from `at` for `len` s; tune it further through the result.
    pub fn burst(&mut self, at: f32, len: f32, band: Biquad, amp: f32, attack: f32) -> &mut Burst {
        self.bursts.push(Burst {
            at: self.s(at),
            len: self.s(len).max(1),
            band,
            amp,
            attack,
            grains: 0.0,
            wobble: 0.0,
            glide: None,
        });
        self.bursts.last_mut().expect("just pushed")
    }

    /// A whoosh: noise through a band gliding from `f0` to `f1` Hz.
    pub fn whoosh(&mut self, at: f32, len: f32, f0: f32, f1: f32, amp: f32) {
        let fs = self.fs;
        let b = self.burst(at, len, Biquad::bandpass(fs, f0, 1.2), amp, 0.45);
        b.glide = Some((f0, f1, 1.2));
    }

    /// A recorded take from `at` s.
    pub fn take(&mut self, at: f32, take: TakeSound) {
        let start = self.s(at);
        let end = start + (take.secs(self.fs) * self.fs) as u32 + self.s(0.05);
        self.len = self.len.max(end);
        self.takes.push((start, take));
    }

    fn synth(&mut self, out: &mut [f32]) -> usize {
        for (i, o) in out.iter_mut().enumerate() {
            if self.t >= self.len {
                return i;
            }
            let t = self.t;
            let mut y = 0.0;
            for st in &mut self.strikes {
                if t < st.at {
                    continue;
                }
                let d = t - st.at;
                let k = d.checked_div(st.every).unwrap_or(0);
                let local = d - k * st.every;
                let mut f = 0.0;
                if k < st.count && local < st.w {
                    let x = local as f32 / st.w as f32;
                    let env = if st.count > 1 {
                        (PI * (k as f32 + 0.5) / st.count as f32).sin()
                    } else {
                        1.0
                    };
                    f = st.force * env * (x * PI).sin() * FRAC_PI_2 / st.w as f32;
                }
                for (m, w) in &mut st.modes {
                    y += m.process(f) * *w;
                }
            }
            for b in &mut self.bursts {
                if t < b.at || t >= b.at + b.len {
                    continue;
                }
                let x = (t - b.at) as f32 / b.len as f32;
                if let Some((f0, f1, q)) = b.glide
                    && (t - b.at).is_multiple_of(32)
                {
                    let f = f0 * (f1 / f0).powf(x);
                    b.band.retune(Biquad::bandpass(self.fs, f, q));
                }
                let mut env = if x < b.attack {
                    x / b.attack
                } else {
                    let r = (1.0 - x) / (1.0 - b.attack).max(1e-3);
                    r * r
                };
                if b.wobble > 0.0 {
                    let secs = (t - b.at) as f32 / self.fs;
                    env *= 0.35 + 0.65 * (TAU * b.wobble * secs).sin().abs();
                }
                let mut n = self.rng.white();
                if b.grains > 0.0 {
                    n *= if self.rng.chance(b.grains) { 5.0 } else { 0.35 };
                }
                y += b.band.process(n) * b.amp * env;
            }
            *o = (y * self.synth).tanh();
            self.t += 1;
        }
        out.len()
    }
}

impl Sound for Foley {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = self.synth(out);
        let t0 = self.t - n as u32;
        for (start, take) in &mut self.takes {
            let from = start.saturating_sub(t0) as usize;
            if from < n {
                self.scratch.clear();
                self.scratch.resize(n - from, 0.0);
                let got = take.fill(&mut self.scratch);
                for (o, v) in out[from..from + got].iter_mut().zip(&self.scratch) {
                    *o += v;
                }
            }
        }
        n
    }
}
