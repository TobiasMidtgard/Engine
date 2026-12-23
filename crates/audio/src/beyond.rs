//! Past the human limit, and the names the world gives, heard: the role-playing game's
//! greatest moments, which until now were cards and light with no sound.
//!
//! * **A title earned**: a wax seal pressed, then a herald's trumpet call (three quick notes
//!   climbing to a held one, a second trumpet and a low horn joining it) over a timpani stroke.
//! * **Awakened**: a deep gong struck and swelling, the air drawn up past you, a choir's chord
//!   blooming over a low horn, and high bells.
//! * **Ascended**: all of that larger: a boom and two gongs, the choir rising from its chord to
//!   one an octave up, bells climbing and a shimmer of air.
//! * **A surge** (heard where it bursts out, in the world): a breath drawn in, a concussive
//!   whump with a blast of air falling from bright to dull, crackle and grit.
//! * **Death cheated**: the ears ringing, the heart kicking back in two hard beats, a gasp, and
//!   a warm low hum with a soft bell as the world comes back.
//! * **A Sovereignty**: a war horn's fifth swelling over a rumble in the ground, a men's choir,
//!   a great bell tolled twice. **Its end at dawn**: the horn's last note fading, a small high
//!   bell, a sigh of wind.
//! * **A signature technique**: a blade's ring drawn out bright over a low hit, a horn's stab.
//!   (Sever the Moment slows the world, and [`crate::slowtime`] says that.)
//!
//! From the story's own words (`title`, `awakened`, `ascended`, `surge`, `cheated_death`,
//! `sovereignty`, `sovereignty_ended`, `technique`); all but the surge are the player's own
//! moments and play on the UI bus, in real time, as the cards they come with do.

use std::f32::consts::TAU;

use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::mixer::Sound;
use crate::recordings::Recordings;
use crate::singing::{Singer, Throat, syllable};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A surge is heard this far, m.
pub const SURGE_REACH_M: f32 = 60.0;
/// Loudness (rms) of a recorded gong struck full.
const GONG_RMS: f32 = 0.05;

/// A moment past the limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beyond {
    Title,
    Awakened,
    Ascended,
    Surge,
    CheatedDeath,
    Sovereignty,
    SovereigntyEnded,
    Technique,
}

impl Beyond {
    pub const ALL: [Beyond; 8] = [
        Beyond::Title,
        Beyond::Awakened,
        Beyond::Ascended,
        Beyond::Surge,
        Beyond::CheatedDeath,
        Beyond::Sovereignty,
        Beyond::SovereigntyEnded,
        Beyond::Technique,
    ];

    /// The moment a story word names.
    pub fn of_story(kind: &str) -> Option<Self> {
        Some(match kind {
            "title" => Beyond::Title,
            "awakened" => Beyond::Awakened,
            "ascended" => Beyond::Ascended,
            "surge" => Beyond::Surge,
            "cheated_death" => Beyond::CheatedDeath,
            "sovereignty" => Beyond::Sovereignty,
            "sovereignty_ended" => Beyond::SovereigntyEnded,
            "technique" => Beyond::Technique,
            _ => return None,
        })
    }

    fn cue(self) -> &'static str {
        match self {
            Beyond::Title => "beyond.title",
            Beyond::Awakened => "beyond.awakened",
            Beyond::Ascended => "beyond.ascended",
            Beyond::Surge => "beyond.surge",
            Beyond::CheatedDeath => "beyond.cheated_death",
            Beyond::Sovereignty => "beyond.sovereignty",
            Beyond::SovereigntyEnded => "beyond.sovereignty_ended",
            Beyond::Technique => "beyond.technique",
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Beyond::Title => -2.0,
            Beyond::Awakened => -3.0,
            Beyond::Ascended => -5.0,
            Beyond::Surge => -1.0,
            Beyond::CheatedDeath => -1.0,
            Beyond::Sovereignty => -7.0,
            Beyond::SovereigntyEnded => 3.0,
            Beyond::Technique => 2.0,
        }
    }
}

/// A brass voice: harmonics brightening as it swells, a scoop up into the note, a vibrato.
struct Horn {
    hz: f32,
    start: f32,
    attack: f32,
    end: f32,
    release: f32,
    amp: f32,
    bright: f32,
    scoop: f32,
    phase: [f32; HORN_HARMONICS],
}

const HORN_HARMONICS: usize = 12;
/// Each choir voice is scaled by this (a [`Singer`] is about -18 dBFS on its own).
const CHOIR_GAIN: f32 = 0.3;

impl Horn {
    #[allow(clippy::too_many_arguments)]
    fn new(
        hz: f32,
        start: f32,
        attack: f32,
        end: f32,
        release: f32,
        amp: f32,
        bright: f32,
    ) -> Self {
        Self {
            hz,
            start,
            attack,
            end,
            release,
            amp,
            bright,
            scoop: 1.0,
            phase: [0.0; HORN_HARMONICS],
        }
    }

    fn sample(&mut self, t: f32, fs: f32) -> f32 {
        if t < self.start || t > self.end + self.release {
            return 0.0;
        }
        let held = t - self.start;
        let env = if held < self.attack {
            let x = held / self.attack;
            x * x * (3.0 - 2.0 * x)
        } else if t < self.end {
            1.0
        } else {
            1.0 - (t - self.end) / self.release
        }
        .clamp(0.0, 1.0);
        let vib = 1.0 + 0.004 * (TAU * 5.2 * held).sin() * (held / 0.5).min(1.0);
        let scoop = 2f32.powf(-self.scoop / 12.0 * (-held / 0.05).exp());
        let f0 = self.hz * vib * scoop;
        // Louder is brighter.
        let b = self.bright * (0.3 + 0.7 * env);
        let roll = 1.7 - 1.35 * b;
        let mut s = 0.0;
        for (n, ph) in self.phase.iter_mut().enumerate() {
            let f = f0 * (n + 1) as f32;
            if f > 0.45 * fs {
                break;
            }
            *ph = (*ph + f / fs).fract();
            s += (-(n as f32) * roll).exp() * (TAU * *ph).sin();
        }
        s * env * self.amp
    }
}

/// A choir's voice holding one note, swelling in and dying away.
struct Sung {
    singer: Singer,
    hz: f32,
    /// Bent to this pitch over the note (a groan falling, a roar breaking).
    bend_to: Option<f32>,
    gain: f32,
    vowel: &'static str,
    loud: f32,
    start: f32,
    attack: f32,
    end: f32,
    release: f32,
    begun: bool,
    hushed: bool,
}

impl Sung {
    fn sample(&mut self, t: f32) -> f32 {
        if t < self.start || t > self.end + self.release {
            return 0.0;
        }
        if !self.begun {
            self.begun = true;
            self.singer
                .sing(self.hz, syllable(self.vowel), self.loud, 0.0, false);
        }
        if t >= self.end && !self.hushed {
            self.hushed = true;
            self.singer.hush();
        }
        let held = t - self.start;
        if let Some(to) = self.bend_to
            && t < self.end
        {
            let x = (held / (self.end - self.start).max(1e-3)).clamp(0.0, 1.0);
            self.singer.bend(self.hz * (to / self.hz).powf(x));
        }
        let env = if held < self.attack {
            held / self.attack
        } else if t < self.end {
            1.0
        } else {
            1.0 - (t - self.end) / self.release
        }
        .clamp(0.0, 1.0);
        self.singer.sample() * env * self.gain
    }
}

/// One moment: struck and blown parts, brass and voices together.
pub(crate) struct MomentSound {
    pub(crate) fs: f32,
    t: f32,
    pub(crate) len: f32,
    pub(crate) foley: Foley,
    horns: Vec<Horn>,
    choir: Vec<Sung>,
    /// Whole sounds laid in: from when (s), at what gain.
    extras: Vec<(f32, f32, Box<dyn Sound>, bool)>,
    scratch: Vec<f32>,
    seed: u64,
}

impl MomentSound {
    pub(crate) fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            t: 0.0,
            len: 1.0,
            foley: Foley::new(fs, Noise::new(seed ^ 0x4245_594f)),
            horns: Vec::new(),
            choir: Vec::new(),
            extras: Vec::new(),
            scratch: Vec::new(),
            seed,
        }
    }

    /// A brass voice from `start` to `end` s (see [`Horn`]).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn horn(
        &mut self,
        hz: f32,
        start: f32,
        attack: f32,
        end: f32,
        release: f32,
        amp: f32,
        bright: f32,
    ) {
        self.horns
            .push(Horn::new(hz, start, attack, end, release, amp, bright));
    }

    /// A whole sound laid in from `at` s.
    pub(crate) fn lay(&mut self, at: f32, gain: f32, sound: Box<dyn Sound>) {
        self.extras.push((at, gain, sound, false));
    }

    /// A human (or not quite human) voice: `throat`, from `hz` (bent to `bend_to`), the vowel,
    /// how loud, its times (s) and its gain.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn voice(
        &mut self,
        throat: Throat,
        hz: f32,
        bend_to: Option<f32>,
        vowel: &'static str,
        loud: f32,
        start: f32,
        attack: f32,
        end: f32,
        release: f32,
        gain: f32,
    ) {
        let n = self.choir.len() as u64 + 1;
        let seed = self
            .seed
            .wrapping_add(n.wrapping_mul(0x2545_f491_4f6c_dd1d));
        self.choir.push(Sung {
            singer: Singer::new(self.fs, throat, seed),
            hz,
            bend_to,
            gain,
            vowel,
            loud,
            start,
            attack,
            end,
            release,
            begun: false,
            hushed: false,
        });
    }

    /// A choir voice: a woman's throat over `high` Hz.
    #[allow(clippy::too_many_arguments)]
    fn sing(
        &mut self,
        hz: f32,
        vowel: &'static str,
        loud: f32,
        start: f32,
        attack: f32,
        end: f32,
        release: f32,
    ) {
        let n = self.choir.len() as u64 + 1;
        let seed = self
            .seed
            .wrapping_add(n.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut r = Noise::new(seed | 1);
        let throat = Throat {
            tract: if hz > 250.0 {
                r.range(1.12, 1.2)
            } else {
                r.range(0.96, 1.03)
            },
            breath: 0.2,
            rough: 0.08,
            press: 0.3,
        };
        self.choir.push(Sung {
            singer: Singer::new(self.fs, throat, seed),
            hz: hz * r.range(0.997, 1.003),
            bend_to: None,
            gain: CHOIR_GAIN,
            vowel,
            loud,
            start,
            attack,
            end,
            release,
            begun: false,
            hushed: false,
        });
    }
}

impl Sound for MomentSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        out.fill(0.0);
        // The foley plays as long as the moment, whatever was laid in it: a strike or a burst
        // doesn't lengthen it by itself, and one past the last recorded take was silent.
        let len = self.len;
        self.foley.last(len);
        let got = self.foley.fill(out);
        out[got..].fill(0.0);
        let dt = 1.0 / self.fs;
        let n = out.len();
        for (at, gain, sound, done) in &mut self.extras {
            if *done {
                continue;
            }
            let from = (((*at - self.t) * self.fs).max(0.0) as usize).min(n);
            if from >= n {
                continue;
            }
            self.scratch.clear();
            self.scratch.resize(n - from, 0.0);
            let k = sound.fill(&mut self.scratch);
            if k < n - from {
                *done = true;
            }
            for (o, v) in out[from..from + k].iter_mut().zip(&self.scratch) {
                *o += *v * *gain;
            }
        }
        for (i, o) in out.iter_mut().enumerate() {
            let t = self.t + i as f32 * dt;
            if t >= self.len {
                self.t = t;
                return i;
            }
            let mut y = 0.0;
            for h in &mut self.horns {
                y += h.sample(t, self.fs);
            }
            for v in &mut self.choir {
                y += v.sample(t);
            }
            *o += y;
        }
        self.t += out.len() as f32 * dt;
        out.len()
    }
}

/// A gong: inharmonic, long, struck soft. A recorded gong's stroke under it where there is
/// one, the made one kept softer to carry the chord's pitch.
fn gong(m: &mut MomentSound, rec: &mut Rec, at: f32, hz: f32, force: f32) {
    let fs = m.fs;
    let made = if rec.take(&mut m.foley, "gong", at, GONG_RMS * force, 8.0) {
        0.6
    } else {
        1.0
    };
    m.foley.strike(
        at,
        0.02,
        force * made,
        modes(
            fs,
            hz,
            &[
                (1.0, 5.0, 1.0),
                (1.47, 4.2, 0.7),
                (2.09, 3.4, 0.5),
                (2.56, 2.8, 0.4),
                (3.24, 2.0, 0.3),
                (4.1, 1.4, 0.2),
                (5.3, 1.0, 0.12),
            ],
        ),
    );
    // Its shimmer swelling after the stroke.
    let b = m.foley.burst(
        at,
        3.2,
        Biquad::bandpass(fs, hz * 14.0, 0.9),
        0.02 * force,
        0.35,
    );
    b.wobble = 0.6;
}

/// A bell: hum, prime, minor tierce, quint, nominal.
fn bell(m: &mut MomentSound, at: f32, hz: f32, force: f32, ring_s: f32) {
    let fs = m.fs;
    m.foley.strike(
        at,
        0.0008,
        force,
        modes(
            fs,
            hz,
            &[
                (0.5, ring_s * 1.3, 0.6),
                (1.0, ring_s, 1.0),
                (1.2, ring_s * 0.8, 0.45),
                (1.5, ring_s * 0.6, 0.3),
                (2.0, ring_s * 0.5, 0.35),
                (2.76, ring_s * 0.3, 0.15),
            ],
        ),
    );
}

/// One moment, put together.
pub(crate) fn moment_sound(
    fs: f32,
    what: Beyond,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x474f_4e47),
    };
    let mut m = MomentSound::new(fs, seed);
    m.len = match what {
        Beyond::Title => {
            // The seal pressed into the wax ...
            m.foley.strike(
                0.0,
                0.012,
                0.5,
                modes(fs, 120.0, &[(1.0, 0.06, 1.0), (2.3, 0.03, 0.3)]),
            );
            let b = m
                .foley
                .burst(0.0, 0.1, Biquad::bandpass(fs, 2_600.0, 0.8), 0.03, 0.02);
            b.grains = 0.3;
            // ... and the herald's call: up to the octave and held.
            let r = rng.range(380.0, 400.0);
            for (k, step) in [1.0f32, 4.0 / 3.0, 5.0 / 3.0].iter().enumerate() {
                let at = 0.3 + k as f32 * 0.15;
                m.horns
                    .push(Horn::new(r * step, at, 0.02, at + 0.1, 0.06, 0.07, 0.85));
            }
            let held = 0.75;
            m.horns
                .push(Horn::new(r * 2.0, held, 0.03, held + 0.95, 0.5, 0.08, 0.9));
            m.horns.push(Horn::new(
                r * 1.5,
                held + 0.02,
                0.06,
                held + 0.95,
                0.5,
                0.05,
                0.75,
            ));
            m.horns
                .push(Horn::new(r * 0.5, held, 0.1, held + 0.9, 0.6, 0.05, 0.5));
            // A timpani stroke under the held note.
            m.foley.strike(
                held,
                0.015,
                0.7,
                modes(
                    fs,
                    r / 4.0,
                    &[(1.0, 1.1, 1.0), (1.5, 0.7, 0.4), (1.98, 0.45, 0.25)],
                ),
            );
            2.6
        }
        Beyond::Awakened => {
            let r = rng.range(140.0, 150.0);
            gong(&mut m, &mut rec, 0.0, r * 0.45, 1.0);
            // The air drawn up past you.
            let b = m
                .foley
                .burst(0.0, 1.7, Biquad::bandpass(fs, 300.0, 0.9), 0.05, 0.75);
            b.glide = Some((200.0, 3_000.0, 0.9));
            m.horns
                .push(Horn::new(r * 0.5, 0.4, 1.2, 4.2, 1.6, 0.05, 0.4));
            // The choir's chord blooming.
            for (k, (step, vowel)) in [(1.0, "ah"), (1.5, "ah"), (2.0, "ah"), (2.52, "oh")]
                .iter()
                .enumerate()
            {
                let at = 0.9 + k as f32 * 0.12;
                m.sing(r * step, vowel, 0.55, at, 1.0, 4.6, 1.6);
            }
            bell(&mut m, 1.4, r * 8.0, 0.2, 2.6);
            bell(&mut m, 2.3, r * 6.0, 0.16, 2.6);
            6.6
        }
        Beyond::Ascended => {
            let r = rng.range(128.0, 136.0);
            // A boom ...
            m.foley.strike(
                0.0,
                0.02,
                1.0,
                modes(
                    fs,
                    42.0,
                    &[(1.0, 1.6, 1.0), (1.52, 0.9, 0.4), (2.03, 0.5, 0.2)],
                ),
            );
            let b = m
                .foley
                .burst(0.0, 1.6, Biquad::lowpass(fs, 240.0, 0.7), 0.06, 0.01);
            b.wobble = 0.7;
            // ... two gongs ...
            gong(&mut m, &mut rec, 0.05, r * 0.42, 1.0);
            gong(&mut m, &mut rec, 1.8, r * 0.63, 0.6);
            m.horns
                .push(Horn::new(r * 0.5, 0.3, 1.4, 5.6, 2.0, 0.05, 0.45));
            m.horns
                .push(Horn::new(r * 0.75, 0.6, 1.4, 5.6, 2.0, 0.035, 0.45));
            // ... the choir rising from its chord to one an octave up ...
            for (k, step) in [1.0, 1.5, 2.0, 2.52].iter().enumerate() {
                let at = 0.7 + k as f32 * 0.1;
                m.sing(r * step, "ah", 0.5, at, 0.9, 3.3, 0.6);
            }
            for (k, step) in [2.0, 3.0, 4.0, 5.04].iter().enumerate() {
                let at = 3.0 + k as f32 * 0.08;
                m.sing(r * step, "ah", 0.5, at, 0.7, 6.0, 1.8);
            }
            // ... bells climbing, and a shimmer of air.
            for (k, step) in [1.0f32, 1.25, 1.5, 2.0, 2.5].iter().enumerate() {
                bell(&mut m, 3.0 + k as f32 * 0.14, r * 4.0 * step, 0.16, 2.4);
            }
            let b = m
                .foley
                .burst(3.0, 4.0, Biquad::bandpass(fs, 7_000.0, 1.2), 0.02, 0.4);
            b.grains = 0.15;
            b.glide = Some((5_000.0, 9_000.0, 1.2));
            8.2
        }
        Beyond::Surge => {
            // A breath drawn in ...
            let b = m
                .foley
                .burst(0.0, 0.24, Biquad::bandpass(fs, 300.0, 1.2), 0.05, 0.85);
            b.glide = Some((150.0, 700.0, 1.2));
            // ... and the whump, a blast of air falling from bright to dull ...
            m.foley.strike(
                0.22,
                0.03,
                1.0,
                modes(
                    fs,
                    rng.range(36.0, 42.0),
                    &[(1.0, 0.55, 1.0), (1.6, 0.3, 0.45), (2.3, 0.18, 0.2)],
                ),
            );
            let b = m
                .foley
                .burst(0.22, 0.8, Biquad::bandpass(fs, 3_000.0, 0.6), 0.16, 0.005);
            b.glide = Some((3_500.0, 220.0, 0.6));
            // ... crackle and grit.
            let b = m
                .foley
                .burst(0.22, 0.5, Biquad::bandpass(fs, 3_200.0, 0.8), 0.05, 0.004);
            b.grains = 0.2;
            let b = m
                .foley
                .burst(0.4, 1.2, Biquad::bandpass(fs, 5_000.0, 0.7), 0.014, 0.08);
            b.grains = 0.4;
            1.9
        }
        Beyond::CheatedDeath => {
            // The ears ringing ...
            m.foley
                .burst(0.0, 3.4, Biquad::bandpass(fs, 3_900.0, 25.0), 0.03, 0.01);
            // ... the heart kicking back in ...
            for (t, force) in [(0.35, 1.0), (0.62, 0.7)] {
                m.foley.strike(
                    t,
                    0.012,
                    force,
                    modes(
                        fs,
                        rng.range(48.0, 54.0),
                        &[(1.0, 0.2, 1.0), (1.8, 0.1, 0.4), (3.1, 0.06, 0.15)],
                    ),
                );
            }
            // ... a gasp ...
            let b = m
                .foley
                .burst(0.85, 0.45, Biquad::bandpass(fs, 1_100.0, 1.5), 0.09, 0.12);
            b.glide = Some((700.0, 1_800.0, 1.5));
            m.foley
                .burst(0.85, 0.45, Biquad::bandpass(fs, 2_600.0, 2.0), 0.04, 0.12);
            // ... and the world coming back warm.
            let r = rng.range(108.0, 114.0);
            for (step, vowel) in [(1.0, "oo"), (1.5, "oo"), (2.0, "oh")] {
                m.sing(r * step, vowel, 0.4, 1.2, 0.6, 3.0, 1.0);
            }
            bell(&mut m, 1.4, r * 10.0, 0.12, 2.0);
            4.2
        }
        Beyond::Sovereignty => {
            let r = rng.range(70.0, 76.0);
            // The war horn's fifth swelling ...
            let mut h = Horn::new(r, 0.0, 0.8, 3.6, 1.6, 0.05, 0.7);
            h.scoop = 2.0;
            m.horns.push(h);
            let mut h = Horn::new(r * 1.5, 0.15, 0.8, 3.6, 1.6, 0.04, 0.7);
            h.scoop = 2.0;
            m.horns.push(h);
            // ... over a rumble in the ground ...
            let b = m
                .foley
                .burst(0.3, 4.5, Biquad::lowpass(fs, 140.0, 0.7), 0.07, 0.25);
            b.wobble = 0.9;
            // ... the men's choir, and the great bell tolled twice.
            m.sing(r * 2.0, "oh", 0.55, 1.0, 1.0, 5.0, 1.5);
            m.sing(r * 3.0, "oh", 0.5, 1.1, 1.0, 5.0, 1.5);
            bell(&mut m, 3.2, r * 2.0, 0.5, 4.0);
            bell(&mut m, 5.4, r * 2.0, 0.4, 4.0);
            8.4
        }
        Beyond::SovereigntyEnded => {
            let r = rng.range(105.0, 112.0);
            m.horns.push(Horn::new(r, 0.0, 0.3, 0.9, 1.4, 0.06, 0.35));
            bell(&mut m, 0.6, r * 12.0, 0.12, 2.2);
            let b = m
                .foley
                .burst(0.2, 2.6, Biquad::bandpass(fs, 600.0, 0.7), 0.03, 0.4);
            b.glide = Some((550.0, 300.0, 0.7));
            3.8
        }
        Beyond::Technique => {
            // A low hit ...
            m.foley.strike(
                0.0,
                0.02,
                0.8,
                modes(fs, 60.0, &[(1.0, 0.4, 1.0), (1.7, 0.2, 0.4)]),
            );
            // ... a blade's ring drawn out bright ...
            let b = m
                .foley
                .burst(0.0, 0.28, Biquad::bandpass(fs, 4_000.0, 1.5), 0.06, 0.15);
            b.glide = Some((2_500.0, 7_000.0, 1.5));
            m.foley.strike(
                0.06,
                0.0006,
                0.25,
                modes(
                    fs,
                    rng.range(2_000.0, 2_200.0),
                    &[(1.0, 1.4, 1.0), (2.7, 0.9, 0.4), (4.9, 0.5, 0.2)],
                ),
            );
            // ... and a horn's stab.
            let r = rng.range(250.0, 270.0);
            m.horns.push(Horn::new(r, 0.05, 0.02, 0.35, 0.4, 0.06, 0.8));
            m.horns
                .push(Horn::new(r * 1.5, 0.05, 0.02, 0.35, 0.4, 0.04, 0.8));
            2.2
        }
    };
    m.foley.last(m.len);
    m
}

/// Moments lately heard (a story says some twice in a frame).
#[derive(Resource, Default)]
pub struct Beyonds {
    played: u64,
}

impl Beyonds {
    pub fn played(&self) -> u64 {
        self.played
    }
}

/// The story's moments past the limit, heard (`Update`).
pub(crate) fn beyond_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Beyonds>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.beyond {
        stories.clear();
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let mut heard: Vec<Beyond> = Vec::new();
    for ev in stories.read() {
        let Some(what) = Beyond::of_story(&ev.kind) else {
            continue;
        };
        if heard.contains(&what) {
            continue;
        }
        heard.push(what);
        state.played += 1;
        let seed = 0x4259_0000 ^ state.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let sound = Box::new(moment_sound(fs, what, seed, &mut recordings, wait));
        let (opts, position) = if what == Beyond::Surge {
            let Some(at) = ev
                .actor
                .and_then(|e| places.get(e).ok())
                .map(|t| t.translation())
            else {
                continue;
            };
            (
                PlayOptions::at(at)
                    .range(3.0, SURGE_REACH_M)
                    .gain_db(what.gain_db())
                    .reverb(0.3),
                Some(at),
            )
        } else {
            (PlayOptions::ui().gain_db(what.gain_db()), None)
        };
        let id = audio.play_boxed(sound, opts);
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position,
                name: what.cue().into(),
                loudness: 0.8,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moments_strikes_and_bursts_play_without_any_recorded_take() {
        let fs = 48_000.0;
        let mut m = MomentSound::new(fs, 3);
        let b = m.foley.burst(
            0.5,
            0.2,
            crate::dsp::Biquad::lowpass(fs, 900.0, 0.7),
            0.1,
            0.01,
        );
        b.grains = 0.3;
        m.len = 1.0;
        let mut buf = vec![0.0; fs as usize];
        let n = m.fill(&mut buf);
        let late = &buf[(0.5 * fs) as usize..n];
        let peak = late.iter().fold(0.0f32, |a, x| a.max(x.abs()));
        assert!(peak > 1e-3, "the burst at 0.5 s was silent: {peak}");
    }

    fn render(what: Beyond) -> Vec<f32> {
        let mut s = moment_sound(48_000.0, what, 7, &mut Recordings::default(), false);
        let mut out = Vec::new();
        let mut buf = vec![0.0; 1024];
        loop {
            let n = s.fill(&mut buf);
            out.extend_from_slice(&buf[..n]);
            if n < buf.len() {
                break;
            }
        }
        out
    }

    #[test]
    fn every_moment_sounds_and_ends_and_stays_in_range() {
        for what in Beyond::ALL {
            let x = render(what);
            let secs = x.len() as f32 / 48_000.0;
            assert!((1.5..9.0).contains(&secs), "{what:?} {secs}");
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
            assert!(peak < 1.0 && peak.is_finite(), "{what:?} peak {peak}");
            assert!(rms > 0.003, "{what:?} rms {rms}");
        }
    }

    #[test]
    fn the_story_words_name_the_moments() {
        assert_eq!(Beyond::of_story("awakened"), Some(Beyond::Awakened));
        assert_eq!(Beyond::of_story("title"), Some(Beyond::Title));
        assert_eq!(Beyond::of_story("level_up"), None);
    }
}
