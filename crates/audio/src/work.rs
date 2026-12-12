//! Villagers at work heard. Whoever plays one of the animation module's work loops (the NPC
//! module sets the param of a [`engine_world::UseSpot`]'s action while a resident uses it) is
//! heard at it ([`Work`]):
//!
//! * at an anvil, each hammer blow: the dull clang on hot iron and the bright ring of the
//!   hammer bouncing on the anvil's face, each smith's anvil at its own pitch;
//! * in a field, the hoe biting into the soil, a stone now and then, the blade drawn back;
//! * at a kitchen bench, the knife coming down on the board;
//! * at a hearth, the pot simmering, the ladle stirring and knocking on the rim;
//! * behind a counter, the cloth squeaking round a tankard and a tankard set down;
//! * at a stall, coins counted out.
//!
//! The blows keep time with the animation: the hammer's `strike` and the knife's `chop` clip
//! events, the hoe's lowest point from the hand's swing (`SkeletonPose`). Without those (no
//! animation module, a body that isn't posed) each keeps the clip's own beat. Recorded blows
//! (`assets/audio/work.json`) play under the synthesized ones where they have loaded.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationEvent, AnimationParams, SkeletonPose};

use crate::animal_takes::{Cut, TakeFile, TakeSound};
use crate::dsp::{Biquad, Bubble, Noise, Resonator};
use crate::layers::{Layer, Layered};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// A recording of a pot of stew simmering, under each cook's synthesized pot (each starting
/// somewhere else in it).
pub const POT_BED: &str = "fetched/audio/foley/work/kyles_pot_simmering_635618.ogg";
/// Cooks' pots heard at once, the nearest.
const MAX_POTS: usize = 3;
/// A hoe stroke: the hands come down at least this far, m.
const HOE_STROKE_M: f32 = 0.22;

/// A kind of work heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Work {
    /// At an anvil.
    Hammer,
    /// In a field.
    Hoe,
    /// Chopping on a board.
    Chop,
    /// At a pot on the hearth.
    Cook,
    /// Polishing tankards behind a counter.
    Serve,
    /// Selling at a stall.
    Sell,
}

impl Work {
    pub const ALL: [Work; 6] = [
        Work::Hammer,
        Work::Hoe,
        Work::Chop,
        Work::Cook,
        Work::Serve,
        Work::Sell,
    ];

    /// The animation param that plays it (a spot's action).
    pub fn param(self) -> &'static str {
        match self {
            Work::Hammer => "hammer",
            Work::Hoe => "hoe",
            Work::Chop => "chop",
            Work::Cook => "cook",
            Work::Serve => "serve",
            Work::Sell => "sell",
        }
    }

    /// The work an action names.
    pub fn of(action: &str) -> Option<Work> {
        Work::ALL.into_iter().find(|w| w.param() == action)
    }

    /// The work an animated body is doing: the first param of one that is up.
    pub fn doing(params: &AnimationParams) -> Option<Work> {
        Work::ALL.into_iter().find(|w| params.get(w.param()) > 0.5)
    }

    /// Farther than this it isn't heard, m. An anvil rings across a village.
    pub fn reach_m(self) -> f32 {
        match self {
            Work::Hammer => 90.0,
            Work::Hoe => 30.0,
            Work::Chop => 22.0,
            Work::Cook => 14.0,
            Work::Serve => 14.0,
            Work::Sell => 18.0,
        }
    }

    /// Nearer than this it is heard at full level, m: a hammer on an anvil is loud.
    pub fn near_m(self) -> f32 {
        match self {
            Work::Hammer => 3.0,
            Work::Hoe => 2.0,
            Work::Sell => 1.2,
            _ => 1.0,
        }
    }

    /// The beat it keeps when the animation marks none: its clip's length per blow (a stall's
    /// customers come oftener than its clip), s.
    pub fn beat_s(self) -> f32 {
        match self {
            Work::Hammer => 1.1,
            Work::Hoe => 1.6,
            Work::Chop => 0.4,
            Work::Cook => 6.0,
            Work::Serve => 6.0,
            Work::Sell => 4.0,
        }
    }

    /// The clip event that marks a blow.
    pub fn event(self) -> Option<&'static str> {
        match self {
            Work::Hammer => Some("strike"),
            Work::Chop => Some("chop"),
            _ => None,
        }
    }
}

/// One sound of work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blow {
    /// A hammer blow on hot iron and its bounce on the anvil.
    Hammer,
    /// A hoe into the soil and drawn back.
    Hoe,
    /// A knife down on a board.
    Chop,
    /// A cloth rubbed round a tankard, four rounds.
    Rub,
    /// A tankard set down on wood.
    Mug,
    /// Coins counted out onto a board.
    Coins,
    /// A ladle stirring round a pot.
    Stir,
}

impl Blow {
    /// The recorded blows that stand for it (`work.json` species).
    fn species(self) -> &'static str {
        match self {
            Blow::Hammer => "anvil",
            Blow::Hoe => "hoe",
            Blow::Chop => "chop",
            Blow::Rub => "rub",
            Blow::Mug => "mug",
            Blow::Coins => "coins",
            Blow::Stir => "stir",
        }
    }

    /// The RMS a recorded one plays at, over its cut.
    fn take_rms(self) -> f32 {
        match self {
            Blow::Hammer => 0.12,
            Blow::Hoe => 0.07,
            Blow::Chop => 0.05,
            Blow::Rub => 0.012,
            Blow::Mug => 0.06,
            Blow::Coins => 0.05,
            Blow::Stir => 0.02,
        }
    }

    fn cue(self) -> &'static str {
        match self {
            Blow::Hammer => "work.hammer",
            Blow::Hoe => "work.hoe",
            Blow::Chop => "work.chop",
            Blow::Rub => "work.rub",
            Blow::Mug => "work.mug",
            Blow::Coins => "work.coins",
            Blow::Stir => "work.stir",
        }
    }
}

/// A worker's own tools, the same each time: fixed by who works.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorkVoice {
    /// The anvil's lowest ring, Hz.
    pub anvil_hz: f32,
    /// The cutting board's knock, Hz.
    pub board_hz: f32,
    /// The tankard's ring, Hz.
    pub mug_hz: f32,
    /// The pot's ring, Hz.
    pub pot_hz: f32,
    pub seed: u64,
}

impl WorkVoice {
    pub fn of(seed: u64) -> Self {
        let mut r = Noise::new(seed ^ 0x0A7_1F0E);
        Self {
            anvil_hz: r.range(620.0, 1_050.0),
            board_hz: r.range(620.0, 980.0),
            mug_hz: r.range(900.0, 1_400.0),
            pot_hz: r.range(330.0, 520.0),
            seed,
        }
    }
}

/// A struck body: modes (resonator, weight) driven by `count` half-sine pushes of `w`
/// samples, `every` samples apart (a stick-slip squeal is many), from `at`.
struct Strike {
    at: u32,
    w: u32,
    force: f32,
    count: u32,
    every: u32,
    modes: Vec<(Resonator, f32)>,
}

/// Noise through a band: `at`, `len` samples, the share of it rising, a level, how much of it
/// comes as grains (0 none) and a wobble (Hz, 0 none) for a circling scrape.
struct Burst {
    at: u32,
    len: u32,
    band: Biquad,
    amp: f32,
    attack: f32,
    grains: f32,
    wobble: f32,
}

/// One sound of work ([`Blow`]). Mono.
pub struct WorkSound {
    fs: f32,
    t: u32,
    len: u32,
    rng: Noise,
    strikes: Vec<Strike>,
    bursts: Vec<Burst>,
    /// A recorded blow under it, from its start, and how loud the synthesis then plays.
    take: Option<(u32, TakeSound)>,
    synth: f32,
    blow: Blow,
    scratch: Vec<f32>,
}

impl WorkSound {
    pub fn new(fs: f32, blow: Blow, v: &WorkVoice, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0x3A0B_1011);
        let s = |x: f32| (x * fs).max(0.0) as u32;
        let mut strikes = Vec::new();
        let mut bursts = Vec::new();
        let modes = |fs: f32, f: f32, ratios: &[(f32, f32, f32)]| -> Vec<(Resonator, f32)> {
            ratios
                .iter()
                .map(|&(r, t60, w)| (Resonator::new(fs, f * r, t60), w))
                .collect()
        };
        let one = |at: f32, w: f32, force: f32, modes: Vec<(Resonator, f32)>| Strike {
            at: s(at),
            w: s(w).max(1),
            force,
            count: 1,
            every: 0,
            modes,
        };
        let burst = |at: f32, len: f32, band: Biquad, amp: f32, attack: f32| Burst {
            at: s(at),
            len: s(len).max(1),
            band,
            amp,
            attack,
            grains: 0.0,
            wobble: 0.0,
        };
        let end: f32 = match blow {
            Blow::Hammer => {
                // A forged anvil: a bar's modes, ringing long. On hot iron the blow is damped
                // to a clang; the hammer's bounce on the bare face rings out.
                let anvil = |damp: f32| {
                    let r = [
                        (1.0, 1.6, 0.7),
                        (1.51, 1.2, 1.0),
                        (2.24, 0.9, 0.8),
                        (2.97, 0.7, 0.6),
                        (3.86, 0.5, 0.45),
                        (5.12, 0.35, 0.3),
                    ]
                    .map(|(r, t, w)| (r, t * damp, w));
                    modes(fs, v.anvil_hz, &r)
                };
                let hard = rng.range(0.8, 1.15);
                bursts.push(burst(
                    0.0,
                    0.025,
                    Biquad::lowpass(fs, 1_300.0, 0.7),
                    0.6 * hard,
                    0.05,
                ));
                strikes.push(one(0.0, 0.001, 0.55 * hard, anvil(0.22)));
                // Iron squashed under it: a short buzz of the work piece.
                strikes.push(one(
                    0.0,
                    0.0006,
                    0.25 * hard,
                    modes(
                        fs,
                        rng.range(1_700.0, 2_600.0),
                        &[(1.0, 0.06, 1.0), (1.73, 0.04, 0.6)],
                    ),
                ));
                let bounce = rng.range(0.07, 0.11);
                strikes.push(one(bounce, 0.0003, 0.3 * hard, anvil(0.7)));
                if rng.chance(0.35) {
                    let again = bounce + rng.range(0.045, 0.07);
                    strikes.push(one(again, 0.0003, 0.1 * hard, anvil(0.7)));
                }
                1.9
            }
            Blow::Hoe => {
                let hard = rng.range(0.7, 1.2);
                bursts.push(burst(
                    0.0,
                    0.04,
                    Biquad::bandpass(fs, rng.range(170.0, 260.0), 0.8),
                    1.6 * hard,
                    0.1,
                ));
                let mut grit = burst(
                    0.0,
                    0.07,
                    Biquad::bandpass(fs, rng.range(2_000.0, 3_200.0), 0.9),
                    0.22 * hard,
                    0.05,
                );
                grit.grains = 0.08;
                bursts.push(grit);
                if rng.chance(0.15) {
                    let f = rng.range(2_100.0, 3_400.0);
                    strikes.push(one(
                        0.003,
                        0.0003,
                        0.15,
                        modes(fs, f, &[(1.0, 0.04, 1.0), (1.62, 0.03, 0.6)]),
                    ));
                }
                // Drawn back through the soil.
                let mut drag = burst(
                    rng.range(0.25, 0.35),
                    rng.range(0.3, 0.45),
                    Biquad::bandpass(fs, rng.range(1_000.0, 1_600.0), 0.6),
                    0.07,
                    0.3,
                );
                drag.grains = 0.05;
                bursts.push(drag);
                0.85
            }
            Blow::Chop => {
                let hard = rng.range(0.8, 1.2);
                strikes.push(one(
                    0.0,
                    0.0006,
                    0.5 * hard,
                    modes(
                        fs,
                        v.board_hz * rng.range(0.97, 1.03),
                        &[(1.0, 0.05, 1.0), (2.31, 0.03, 0.6), (4.1, 0.02, 0.3)],
                    ),
                ));
                // Through something crisp.
                let mut crunch = burst(
                    0.0,
                    0.014,
                    Biquad::bandpass(fs, rng.range(3_200.0, 4_800.0), 0.8),
                    0.16,
                    0.2,
                );
                crunch.grains = 0.2;
                bursts.push(crunch);
                0.22
            }
            Blow::Rub => {
                // Four rounds of the cloth, a squeak now and then where it grips.
                for i in 0..4 {
                    let at = i as f32 + rng.range(0.0, 0.1);
                    let mut rub = burst(
                        at,
                        0.9,
                        Biquad::bandpass(fs, rng.range(1_500.0, 2_300.0), 0.7),
                        0.07,
                        0.4,
                    );
                    rub.wobble = 2.0;
                    bursts.push(rub);
                    if rng.chance(0.5) {
                        let rate = rng.range(260.0, 380.0);
                        strikes.push(Strike {
                            at: s(at + rng.range(0.2, 0.6)),
                            w: s(0.0004).max(1),
                            force: 0.035,
                            count: rng.range(14.0, 30.0) as u32,
                            every: s(1.0 / rate).max(2),
                            modes: modes(
                                fs,
                                v.mug_hz * 2.1,
                                &[(1.0, 0.05, 1.0), (1.57, 0.04, 0.6)],
                            ),
                        });
                    }
                }
                4.3
            }
            Blow::Mug => {
                strikes.push(one(
                    0.0,
                    0.002,
                    0.45,
                    modes(
                        fs,
                        rng.range(150.0, 200.0),
                        &[(1.0, 0.09, 1.0), (2.4, 0.06, 0.5)],
                    ),
                ));
                let ring = |fs: f32| {
                    modes(
                        fs,
                        v.mug_hz,
                        &[(1.0, 0.3, 1.0), (2.32, 0.2, 0.6), (3.9, 0.12, 0.35)],
                    )
                };
                strikes.push(one(0.003, 0.0005, 0.12, ring(fs)));
                strikes.push(one(rng.range(0.025, 0.04), 0.0005, 0.05, ring(fs)));
                0.6
            }
            Blow::Coins => {
                let n = rng.range(3.0, 7.99) as u32;
                let mut at = 0.0;
                for _ in 0..n {
                    let c = rng.range(3_500.0, 6_500.0);
                    strikes.push(one(
                        at,
                        0.00015,
                        rng.range(0.06, 0.1),
                        modes(
                            fs,
                            c,
                            &[
                                (1.0, 0.18, 1.0),
                                (1.59, 0.12, 0.8),
                                (2.38, 0.09, 0.6),
                                (3.1, 0.06, 0.4),
                            ],
                        ),
                    ));
                    // On the board.
                    bursts.push(burst(
                        at,
                        0.006,
                        Biquad::bandpass(fs, 900.0, 1.0),
                        0.12,
                        0.1,
                    ));
                    at += rng.range(0.06, 0.18);
                }
                at + 0.3
            }
            Blow::Stir => {
                let len = rng.range(1.0, 1.6);
                let mut scrape = burst(
                    0.0,
                    len,
                    Biquad::bandpass(fs, rng.range(550.0, 900.0), 0.7),
                    0.05,
                    0.3,
                );
                scrape.wobble = rng.range(1.2, 1.8);
                scrape.grains = 0.03;
                bursts.push(scrape);
                if rng.chance(0.35) {
                    // The ladle knocked on the rim.
                    strikes.push(one(
                        len + 0.05,
                        0.001,
                        0.15,
                        modes(
                            fs,
                            v.pot_hz,
                            &[(1.0, 0.4, 1.0), (2.68, 0.3, 0.7), (4.84, 0.2, 0.4)],
                        ),
                    ));
                    strikes.push(one(len + 0.13, 0.001, 0.07, {
                        modes(
                            fs,
                            v.pot_hz,
                            &[(1.0, 0.4, 1.0), (2.68, 0.3, 0.7), (4.84, 0.2, 0.4)],
                        )
                    }));
                }
                len + 0.6
            }
        };
        Self {
            fs,
            t: 0,
            len: s(end),
            rng,
            strikes,
            bursts,
            take: None,
            synth: 1.0,
            blow,
            scratch: Vec::new(),
        }
    }

    /// A recorded blow under the synthesized one where one has loaded (`wait` for tools and
    /// tests), which then plays quieter: the recording carries the material, the synthesis
    /// each worker's own tools.
    pub fn recorded(mut self, v: &WorkVoice, recordings: &mut Recordings, wait: bool) -> Self {
        let all = work_cuts(self.blow.species());
        if all.is_empty() {
            return self;
        }
        for (f, _) in &all {
            recordings.get(&f.path());
        }
        let pick = (self.rng.next_u32() as usize) % all.len();
        let (file, cut) = all[pick];
        let rec = if wait {
            recordings.wait(&file.path(), 5.0)
        } else {
            recordings.loaded(&file.path())
        };
        let Some(rec) = rec else {
            return self;
        };
        let fs = self.fs;
        let pitch = match self.blow {
            // Each smith's anvil a little apart.
            Blow::Hammer => (v.anvil_hz / 830.0).powf(0.25),
            _ => 1.0,
        } * self.rng.range(0.96, 1.04);
        let rms = self.blow.take_rms() * self.rng.range(0.8, 1.1);
        if let Some(take) = TakeSound::filtered(
            fs,
            &rec,
            cut,
            pitch,
            rms / cut.rms.max(1e-5),
            file.highpass_hz,
        ) {
            // The cut starts a little before its blow.
            let start = 0;
            self.len = self
                .len
                .max((take.secs(fs) * fs) as u32 + (0.05 * fs) as u32);
            self.take = Some((start, take));
            self.synth = if self.blow == Blow::Hammer {
                0.25
            } else {
                0.35
            };
        }
        self
    }

    /// Whether a recording plays under it.
    pub fn is_recorded(&self) -> bool {
        self.take.is_some()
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

impl Sound for WorkSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = self.synth(out);
        let t0 = self.t - n as u32;
        if let Some((start, take)) = &mut self.take {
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

/// A pot of stew simmering on a hearth while someone cooks at it: bubbles rising and
/// popping through the thick of it, a breath of steam, and the cook's ladle stirring round
/// and now and then knocked on the rim. Mono; plays until stopped.
pub struct PotSound {
    fs: f32,
    rng: Noise,
    voice: WorkVoice,
    bubbles: Vec<Bubble>,
    next_bubble: u32,
    steam: Biquad,
    stir: Option<WorkSound>,
    next_stir: u32,
    scratch: Vec<f32>,
}

impl PotSound {
    pub fn new(fs: f32, voice: &WorkVoice, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0x0907_57E3);
        let next_stir = (rng.range(0.5, 3.0) * fs) as u32;
        Self {
            fs,
            rng,
            voice: *voice,
            bubbles: Vec::new(),
            next_bubble: 0,
            steam: Biquad::bandpass(fs, 3_200.0, 0.5),
            stir: None,
            next_stir,
            scratch: Vec::new(),
        }
    }
}

impl Sound for PotSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        for o in out.iter_mut() {
            if self.next_bubble == 0 {
                // Thick stew: big slow bubbles that die quickly, now and then a cluster.
                let r = self.rng.range(1.8e-3, 5.5e-3);
                let amp = self.rng.range(0.012, 0.04);
                self.bubbles
                    .push(Bubble::new(fs, r, amp, self.rng.range(0.1, 0.3), 0.0).damped(2.2, fs));
                self.next_bubble = (self.rng.exp_interval(9.0) * fs) as u32;
            } else {
                self.next_bubble -= 1;
            }
            let mut y = self.steam.process(self.rng.white()) * 0.004;
            for b in &mut self.bubbles {
                y += b.process();
            }
            *o = y;
        }
        self.bubbles.retain(|b| !b.done());
        // The ladle.
        let n = out.len() as u32;
        if self.stir.is_none() {
            if self.next_stir <= n {
                self.stir = Some(WorkSound::new(
                    fs,
                    Blow::Stir,
                    &self.voice,
                    self.rng.next_u32() as u64,
                ));
                self.next_stir = (self.rng.range(4.0, 8.0) * fs) as u32;
            } else {
                self.next_stir -= n;
            }
        }
        if let Some(stir) = &mut self.stir {
            self.scratch.clear();
            self.scratch.resize(out.len(), 0.0);
            let got = stir.fill(&mut self.scratch);
            for (o, v) in out.iter_mut().zip(&self.scratch[..got]) {
                *o += v;
            }
            if got < out.len() {
                self.stir = None;
            }
        }
        out.len()
    }
}

/// Recorded blows (`assets/audio/work.json`), by species.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/work.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/work.json: {e}");
                Vec::new()
            })
    })
}

fn work_cuts(kind: &str) -> Vec<(&'static TakeFile, Cut)> {
    takes()
        .iter()
        .filter(|f| f.species == kind)
        .flat_map(|f| f.cuts.iter().map(move |c| (f, *c)))
        .collect()
}

/// The right hand's height in a hoe's swing: its lowest after a stroke is the blade in the
/// soil.
#[derive(Default)]
struct Swing {
    last: Option<f32>,
    high: f32,
    falling: bool,
}

impl Swing {
    /// Whether the hand at `y` (model space) has just turned up from a stroke's bottom.
    fn bottomed(&mut self, y: f32) -> bool {
        let Some(last) = self.last.replace(y) else {
            self.high = y;
            return false;
        };
        let mut hit = false;
        if y < last - 1e-4 {
            self.falling = true;
        } else if y > last + 1e-4 {
            if self.falling && self.high - last >= HOE_STROKE_M {
                hit = true;
            }
            if self.falling {
                self.high = last;
            }
            self.falling = false;
        }
        if !self.falling {
            self.high = self.high.max(y);
        }
        hit
    }
}

struct Worker {
    work: Work,
    voice: WorkVoice,
    /// When it next blows on its own beat, and until when the animation keeps time instead.
    next: f64,
    synced_until: f64,
    swing: Swing,
    pot: Option<VoiceId>,
    seen: bool,
}

#[derive(Default)]
pub(crate) struct WorkState {
    workers: HashMap<Entity, Worker>,
    rng: Option<Noise>,
}

/// Where a worker's blows are heard: the right hand when the body is posed, else in front at
/// the work's height.
fn where_at(work: Work, t: &GlobalTransform, pose: Option<&SkeletonPose>) -> DVec3 {
    let fwd = t.rotation() * Vec3::NEG_Z;
    let p = t.translation();
    if work == Work::Hoe {
        // The blade, out in front on the ground.
        return p + (fwd * 0.9 + Vec3::Y * 0.05).as_dvec3();
    }
    if let Some((at, _)) = pose
        .and_then(|s| s.index_of("hand_r").map(|i| (s, i)))
        .and_then(|(s, i)| s.bone_world(t, i))
    {
        return at;
    }
    let up = match work {
        Work::Hammer => 0.8,
        Work::Cook => 0.5,
        _ => 0.95,
    };
    p + (fwd * 0.5 + Vec3::Y * up).as_dvec3()
}

/// Every villager at work near the listener heard at it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn work_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    bodies: Query<(
        Entity,
        &AnimationParams,
        &GlobalTransform,
        Option<&SkeletonPose>,
    )>,
    mut events: MessageReader<AnimationEvent>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<WorkState>,
) {
    let now = time.elapsed_secs_f64();
    let enabled = audio.is_running() && settings.work;
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    let marked: Vec<(Entity, String)> = events
        .read()
        .filter(|e| e.name == "strike" || e.name == "chop")
        .map(|e| (e.entity, e.name.clone()))
        .collect();
    let mut rng = state.rng.take().unwrap_or_else(|| Noise::new(0x0A7_5EED));
    for w in state.workers.values_mut() {
        w.seen = false;
    }
    let mut pots: Vec<(Entity, f64)> = Vec::new();
    for (e, params, t, pose) in &bodies {
        let Some(work) = Work::doing(params) else {
            continue;
        };
        let worker = state.workers.entry(e).or_insert_with(|| Worker {
            work,
            voice: WorkVoice::of(e.to_bits()),
            next: now + rng.range(0.1, 1.0) as f64 * work.beat_s() as f64,
            synced_until: 0.0,
            swing: Swing::default(),
            pot: None,
            seen: true,
        });
        worker.seen = true;
        if worker.work != work {
            worker.work = work;
            worker.swing = Swing::default();
            worker.synced_until = 0.0;
        }
        let at = where_at(work, t, pose);
        let d = at.distance(listener);
        let heard = enabled && d < work.reach_m() as f64;
        let mut blows: Vec<Blow> = Vec::new();
        // Kept in time by the animation.
        if let Some(ev) = work.event() {
            let n = marked
                .iter()
                .filter(|(m, name)| *m == e && name == ev)
                .count();
            if n > 0 {
                worker.synced_until = now + 2.5 * work.beat_s() as f64;
                let b = if work == Work::Hammer {
                    Blow::Hammer
                } else {
                    Blow::Chop
                };
                blows.extend(std::iter::repeat_n(b, n.min(2)));
            }
        }
        if work == Work::Hoe
            && let Some(y) = pose
                .and_then(|s| s.index_of("hand_r").and_then(|i| s.bones.get(i)))
                .map(|b| b.translation.y)
        {
            if worker.swing.bottomed(y) {
                blows.push(Blow::Hoe);
            }
            // A posed body keeps its own time, even between strokes.
            worker.synced_until = now + 4.0;
        }
        // On its own beat.
        if now >= worker.next {
            worker.next = now + work.beat_s() as f64 * rng.range(0.9, 1.1) as f64;
            if now > worker.synced_until {
                match work {
                    Work::Hammer => blows.push(Blow::Hammer),
                    Work::Hoe => blows.push(Blow::Hoe),
                    Work::Chop => blows.push(Blow::Chop),
                    Work::Cook => {}
                    Work::Serve => {
                        blows.push(Blow::Rub);
                        if rng.chance(0.5) {
                            blows.push(Blow::Mug);
                        }
                    }
                    Work::Sell => {
                        if rng.chance(0.75) {
                            blows.push(Blow::Coins);
                        }
                    }
                }
            }
        }
        if work == Work::Cook && heard {
            pots.push((e, d));
        }
        if !heard {
            continue;
        }
        for blow in blows {
            let sound = WorkSound::new(fs, blow, &worker.voice, audio.next_seed()).recorded(
                &worker.voice,
                &mut recordings,
                audio.is_offline(),
            );
            let id = audio.play(
                sound,
                PlayOptions::at(at)
                    .range(work.near_m(), work.reach_m())
                    .reverb(0.35),
            );
            if !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(at),
                    name: blow.cue().into(),
                    loudness: if blow == Blow::Hammer { 0.8 } else { 0.3 },
                });
            }
        }
    }
    // The nearest few pots simmer; the rest, and those whose cook has gone, fall quiet.
    pots.sort_by(|a, b| a.1.total_cmp(&b.1));
    pots.truncate(MAX_POTS);
    // Loading: wait for the simmer rather than start a pot without it.
    let bed = recordings.get(POT_BED);
    let loading = bed.is_none();
    let bed = bed.flatten();
    for (e, w) in state.workers.iter_mut() {
        let keep = w.seen && w.work == Work::Cook && pots.iter().any(|p| p.0 == *e);
        match (keep, w.pot) {
            (false, Some(id)) => {
                audio.stop(id, 1.0);
                w.pot = None;
            }
            (true, Some(id)) if !audio.is_playing(id) => w.pot = None,
            _ => {}
        }
        if keep && w.pot.is_none() && !loading {
            let Ok((_, _, t, pose)) = bodies.get(*e) else {
                continue;
            };
            let pot = PotSound::new(fs, &w.voice, audio.next_seed());
            let sound: Box<dyn Sound> = match bed.as_ref().and_then(|rec| {
                let start = (w.voice.seed % 1000) as f32 / 1000.0 * rec.secs * 0.8;
                rec.open(fs, start, Some(0.0))
                    .map(|s| (s, rec.gain_for(0.02)))
            }) {
                Some((stream, gain)) => {
                    Box::new(Layered::new(pot, fs).with(Layer::new(stream).gain(gain)))
                }
                None => Box::new(pot),
            };
            let at = where_at(Work::Cook, t, pose);
            let id = audio.play_boxed(
                sound,
                PlayOptions::at(at)
                    .range(1.0, Work::Cook.reach_m())
                    .reverb(0.3)
                    .fade_in(1.0),
            );
            if !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(at),
                    name: "work.pot".into(),
                    loudness: 0.2,
                });
                w.pot = Some(id);
            }
        }
    }
    state.workers.retain(|_, w| w.seen || w.pot.is_some());
    state.rng = Some(rng);
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(s: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * FS) as usize];
        let n = s.fill(&mut out);
        out.truncate(n);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn work_is_read_off_the_spot_actions() {
        assert_eq!(Work::of("hammer"), Some(Work::Hammer));
        assert_eq!(Work::of("sit"), None);
        let mut p = AnimationParams::default();
        assert_eq!(Work::doing(&p), None);
        p.set("hoe", 1.0);
        assert_eq!(Work::doing(&p), Some(Work::Hoe));
    }

    #[test]
    fn every_blow_sounds_and_ends() {
        let v = WorkVoice::of(5);
        for blow in [
            Blow::Hammer,
            Blow::Hoe,
            Blow::Chop,
            Blow::Rub,
            Blow::Mug,
            Blow::Coins,
            Blow::Stir,
        ] {
            let x = render(&mut WorkSound::new(FS, blow, &v, 3), 6.0);
            assert!(x.len() < (5.0 * FS) as usize, "{blow:?} {}", x.len());
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.01 && peak < 0.99, "{blow:?} {peak}");
        }
    }

    #[test]
    fn an_anvil_rings_on_after_the_blow_and_each_smith_has_their_own() {
        let a = WorkVoice::of(1);
        assert_eq!(a, WorkVoice::of(1));
        assert_ne!(a.anvil_hz, WorkVoice::of(2).anvil_hz);
        let x = render(&mut WorkSound::new(FS, Blow::Hammer, &a, 7), 3.0);
        let blow = rms(&x[..4_800]);
        let ring = rms(&x[24_000..28_800]);
        assert!(ring > blow * 0.03 && ring < blow, "{ring} vs {blow}");
    }

    #[test]
    fn a_hoe_stroke_is_found_at_the_bottom_of_the_swing() {
        let mut s = Swing::default();
        let mut hits = 0;
        // Two strokes of 0.4 m, a wobble of 2 cm between.
        for i in 0..200 {
            let ph = i as f32 / 100.0;
            let y = 1.1 - 0.2 * (1.0 - (TAU * ph).cos()) + 0.01 * (TAU * 9.0 * ph).sin();
            if s.bottomed(y) {
                hits += 1;
            }
        }
        assert_eq!(hits, 2);
    }

    #[test]
    fn a_pot_simmers_and_is_stirred() {
        let mut pot = PotSound::new(FS, &WorkVoice::of(3), 4);
        let x = render(&mut pot, 10.0);
        assert_eq!(x.len(), (10.0 * FS) as usize);
        let level = rms(&x);
        assert!(level > 0.002 && level < 0.1, "{level}");
    }
}
