//! Rowing boats and fishing from them. A body with the animation param `row` up (the NPC
//! module's fishers rowing out and home) is heard as [`RowSound`], following it; one with
//! `fish` up as [`AfloatSound`], the boat lying on the water; a bite reeled in (trigger
//! `reel`) and a fish landed (story event `catch`, its actor the fisher) are heard once each.
//!
//! * Each stroke the two blades plunge in together with a hollow bloop, the oars creak in their
//!   thole pins through the drive and water rushes past the blades, the blades come out with a
//!   splash and the looms knock in the locks, and the blades drip all through the recovery.
//!   Water chuckles along the hull, surging after each drive.
//! * At anchor, wavelets slap the hull and knock its planks; now and then a board creaks as
//!   the fisher shifts.
//! * A bite: the line drawn in hand over hand over the gunwale, dripping; the fish fights at the
//!   surface. Landed, it thumps on the boards and flaps.
//!
//! From the bank (the NPC module's townsfolk fishing in their free time: `fish` up on land) the
//! boat is not heard, only bites and catches, a landed fish flapping on the ground. A stone
//! skipped (story event `skip`, its `amount` the skips) flies off the thrower's hand out over
//! the water the way they face, skipping farther and quicker each time, and plunks in.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{Env, StoryEvent};

use std::sync::OnceLock;

use crate::animal_takes::{Cut, TakeFile, TakeSound};
use crate::belongings::{Rec, all_files};
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::{Recording, Recordings};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Seconds a stroke takes, catch to catch (an easy fisher's pace).
const STROKE_S: f32 = 2.6;
/// How loud a recorded stroke, oarlock creak and wavelet on the hull play (RMS, before
/// [`GAIN`]).
const STROKE_RMS: f32 = 0.022;
const CREAK_RMS: f32 = 0.008;
const LAP_RMS: f32 = 0.012;

/// Recorded takes (`assets/audio/rowing.json`): `oar_stroke` (a whole stroke from the catch,
/// blades in, drive, out, dripping), `oar_creak` (an oar working in its lock) and `hull_lap`
/// (a wavelet on a wooden hull). Bites and catches use angling's `rope_handle`'s line hauled,
/// `fish_out`, `flap` and `plop` (`angling.rs`, `quay.rs`).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/rowing.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/rowing.json: {e}");
                Vec::new()
            })
    })
}

/// Recorded takes of one species, held by a boat's long-running sound (picked up as it
/// starts, since its strokes and slaps are made later, away from the recordings).
#[derive(Clone, Default)]
pub struct Held {
    takes: Vec<(Recording, Cut, f32)>,
}

impl Held {
    /// The `species` takes loaded so far (`wait`: offline, load them now).
    pub(crate) fn gather(recordings: &mut Recordings, wait: bool, species: &str) -> Self {
        let mut takes = Vec::new();
        for t in all_files().filter(|t| t.species == species) {
            let rec = if wait {
                recordings.wait(&t.path(), 5.0)
            } else {
                recordings.loaded(&t.path())
            };
            match rec {
                Some(r) => takes.extend(t.cuts.iter().map(|c| (r.clone(), *c, t.highpass_hz))),
                None => {
                    recordings.get(&t.path());
                }
            }
        }
        Self { takes }
    }

    /// One take at `at` s, `rms` loud, at most `max_s` long. Whether one played.
    fn play(&self, f: &mut Foley, rng: &mut Noise, at: f32, rms: f32, max_s: f32) -> bool {
        if self.takes.is_empty() {
            return false;
        }
        let (rec, cut, hp) = &self.takes[rng.next_u32() as usize % self.takes.len()];
        let mut cut = *cut;
        cut.end = cut.end.min(cut.start + max_s);
        let gain = (rms / cut.rms.max(1e-5)).min(10.0);
        match TakeSound::filtered(f.fs, rec, cut, rng.range(0.96, 1.04), gain, *hp) {
            Some(t) => {
                f.take(at, t);
                true
            }
            None => false,
        }
    }
}

/// A boat's recorded oars, locks and hull, where there are any.
#[derive(Clone, Default)]
pub struct BoatTakes {
    pub strokes: Held,
    pub creaks: Held,
    pub laps: Held,
}

impl BoatTakes {
    pub(crate) fn gather(recordings: &mut Recordings, wait: bool) -> Self {
        Self {
            strokes: Held::gather(recordings, wait, "oar_stroke"),
            creaks: Held::gather(recordings, wait, "oar_creak"),
            laps: Held::gather(recordings, wait, "hull_lap"),
        }
    }
}
/// Boats heard at once.
const MOST: usize = 3;
/// Heard this far, m.
const REACH_M: f32 = 50.0;
/// The rowing's level.
const GAIN: f32 = 3.0;

/// Drips off an oar blade or a line between `from` and `to` s.
fn drips(f: &mut Foley, rng: &mut Noise, from: f32, to: f32, n: usize, loud: f32) {
    let fs = f.fs;
    for _ in 0..n {
        let at = rng.range(from, to);
        let hz = rng.range(900.0, 2_600.0);
        f.strike(
            at,
            0.0006,
            rng.range(0.05, 0.18) * loud,
            modes(fs, hz, &[(1.0, 0.03, 1.0)]),
        );
    }
}

/// A boat rowed. Params: `end` (1 fades it out).
pub struct RowSound {
    fs: f32,
    t: f32,
    rng: Noise,
    next: f32,
    strokes: Vec<Foley>,
    lap: Biquad,
    chuckle: Biquad,
    way: f32,
    level: f32,
    ending: bool,
    gone: f32,
    /// The boat's oars and timber, fixed by the boat.
    lock_hz: f32,
    board_hz: f32,
    plunk_hz: f32,
    takes: BoatTakes,
}

impl RowSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed | 1);
        Self {
            fs,
            t: 0.0,
            next: rng.range(0.1, 0.5),
            strokes: Vec::new(),
            lap: Biquad::bandpass(fs, 380.0, 0.9),
            chuckle: Biquad::bandpass(fs, 1_200.0, 1.4),
            way: 0.0,
            level: 0.0,
            ending: false,
            gone: 0.0,
            lock_hz: rng.range(340.0, 560.0),
            board_hz: rng.range(170.0, 240.0),
            plunk_hz: rng.range(140.0, 200.0),
            takes: BoatTakes::default(),
            rng,
        }
    }

    /// Rowed with recorded strokes and creaks where there are any.
    pub fn with_takes(mut self, takes: BoatTakes) -> Self {
        self.takes = takes;
        self
    }

    /// One stroke: catch, drive, release, recovery.
    fn stroke(&mut self) -> Foley {
        let fs = self.fs;
        let seed = (self.rng.uniform() * 1e9) as u64;
        let mut f = Foley::new(fs, Noise::new(seed | 1));
        let r = &mut self.rng;
        // A recorded stroke where there is one: the oars' own catch, drive, splash and drips.
        let recorded = self.takes.strokes.play(&mut f, r, 0.0, STROKE_RMS, 2.4);
        // The oars creak in their locks through the drive (a recorded stroke often has its own
        // creak, so only now and then is one laid over it).
        let creak_at = r.range(0.1, 0.25);
        if recorded {
            if r.uniform() < 0.35 {
                self.takes.creaks.play(&mut f, r, creak_at, CREAK_RMS, 1.1);
            }
            f.last(2.6);
            return f;
        }
        let creaked = self.takes.creaks.play(&mut f, r, creak_at, CREAK_RMS, 1.1);
        // The catch: both blades in, a hair apart, each a hollow bloop and a splash.
        for (k, at) in [0.0, r.range(0.006, 0.025)].into_iter().enumerate() {
            let side = if k == 0 { 1.0 } else { r.range(0.85, 1.1) };
            f.burst(at, 0.08, Biquad::bandpass(fs, 350.0 * side, 1.0), 0.28, 0.1);
            f.strike(
                at + 0.005,
                0.004,
                0.22,
                modes(
                    fs,
                    self.plunk_hz * side,
                    &[(1.0, 0.07, 1.0), (1.9, 0.04, 0.3)],
                ),
            );
            f.burst(at, 0.12, Biquad::bandpass(fs, 2_400.0, 0.9), 0.08, 0.05)
                .grains = 0.5;
        }
        // The drive: water rushing past the blades, the oars creaking in their thole pins.
        f.burst(0.05, 0.85, Biquad::bandpass(fs, 650.0, 0.8), 0.1, 0.5)
            .grains = 0.12;
        if !creaked {
            Self::creak(&mut f, r, self.lock_hz, 1.0);
        }
        // The release: blades out with a splash, the looms knock in the locks.
        let out = r.range(0.9, 1.05);
        f.burst(out, 0.16, Biquad::bandpass(fs, 1_200.0, 0.8), 0.14, 0.15)
            .grains = 0.35;
        f.strike(
            out + 0.04,
            0.002,
            0.28,
            modes(fs, self.board_hz, &[(1.0, 0.08, 1.0), (2.6, 0.05, 0.4)]),
        );
        // The recovery: the feathered blades drip, a trickle off each.
        let n = r.range(6.0, 12.0) as usize;
        drips(&mut f, r, out + 0.1, out + 1.4, n, 1.0);
        f.burst(
            out + 0.1,
            0.6,
            Biquad::highpass(fs, 3_000.0, 0.7),
            0.035,
            0.1,
        )
        .grains = 0.7;
        f.last(2.6);
        f
    }

    /// Both oars creaking in their thole pins through the drive.
    fn creak(f: &mut Foley, r: &mut Noise, lock_hz: f32, loud: f32) {
        let fs = f.fs;
        for side in [1.0, r.range(1.06, 1.15)] {
            f.squeal(
                r.range(0.12, 0.25),
                r.range(18.0, 36.0) as u32,
                r.range(40.0, 70.0),
                0.11 * loud,
                modes(
                    fs,
                    lock_hz * side,
                    &[(1.0, 0.04, 1.0), (2.4, 0.03, 0.4), (4.1, 0.02, 0.2)],
                ),
            );
        }
    }
}

impl Sound for RowSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let dt = 1.0 / self.fs;
        let mut scratch = vec![0.0; out.len()];
        if !self.ending && self.t >= self.next {
            let s = self.stroke();
            self.strokes.push(s);
            self.next = self.t + STROKE_S * self.rng.range(0.92, 1.08);
        }
        out.fill(0.0);
        for s in &mut self.strokes {
            let n = s.fill(&mut scratch);
            for (o, v) in out.iter_mut().zip(&scratch[..n]) {
                *o += v;
            }
        }
        self.strokes.retain(|s| s.t < s.len);
        for o in out.iter_mut() {
            // The hull surges just after the drive and runs on through the recovery.
            let since = 1.0 - ((self.next - self.t) / STROKE_S).clamp(0.0, 1.0);
            let surge = 0.6 + 0.4 * (-((since - 0.4) * 4.0).powi(2)).exp();
            let target = if self.ending { 0.0 } else { 1.0 };
            self.way += (target - self.way) * dt / 4.0;
            self.level += (target - self.level) * dt / 0.4;
            let n = self.rng.white();
            let water = self.lap.process(n) * 0.08 + self.chuckle.process(n) * 0.045;
            *o = (*o + water * self.way * surge) * self.level * GAIN;
            self.t += dt;
        }
        if self.ending {
            self.gone += out.len() as f32 * dt;
            if self.gone > 1.5 {
                return 0;
            }
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "end" && value > 0.5 {
            self.ending = true;
        }
    }
}

/// A boat lying on the water while its fisher fishes: wavelets on the hull, a creak now and
/// then. Params: `end`.
pub struct AfloatSound {
    fs: f32,
    t: f32,
    rng: Noise,
    next_slap: f32,
    next_creak: f32,
    moments: Vec<Foley>,
    level: f32,
    ending: bool,
    gone: f32,
    board_hz: f32,
    laps: Held,
}

impl AfloatSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0x000A_F10A);
        Self {
            fs,
            t: 0.0,
            next_slap: rng.range(0.2, 1.0),
            next_creak: rng.range(3.0, 8.0),
            moments: Vec::new(),
            level: 0.0,
            ending: false,
            gone: 0.0,
            board_hz: rng.range(150.0, 230.0),
            laps: Held::default(),
            rng,
        }
    }

    /// Wavelets on the hull recorded where there are any.
    pub fn with_takes(mut self, takes: &BoatTakes) -> Self {
        self.laps = takes.laps.clone();
        self
    }

    fn slap(&mut self) -> Foley {
        let fs = self.fs;
        let mut f = Foley::new(fs, Noise::new(self.rng.next_u32() as u64 | 1));
        let r = &mut self.rng;
        let amp = r.range(0.08, 0.2);
        if self.laps.play(&mut f, r, 0.0, LAP_RMS * amp / 0.14, 1.2) {
            f.last(1.3);
            return f;
        }
        let len = r.range(0.12, 0.3);
        f.burst(0.0, len, Biquad::lowpass(fs, 520.0, 0.8), amp, 0.25)
            .grains = 0.15;
        f.burst(
            0.01,
            len * 0.6,
            Biquad::bandpass(fs, 1_500.0, 1.0),
            amp * 0.3,
            0.2,
        )
        .grains = 0.4;
        f.strike(
            0.02,
            0.006,
            amp * 0.5,
            modes(
                fs,
                self.board_hz * r.range(0.95, 1.05),
                &[(1.0, 0.12, 1.0), (2.2, 0.06, 0.3)],
            ),
        );
        f.last(len + 0.3);
        f
    }

    fn creak(&mut self) -> Foley {
        let fs = self.fs;
        let mut f = Foley::new(fs, Noise::new(self.rng.next_u32() as u64 | 1));
        let r = &mut self.rng;
        f.squeal(
            0.0,
            r.range(10.0, 30.0) as u32,
            r.range(25.0, 45.0),
            0.1,
            modes(
                fs,
                self.board_hz * r.range(1.6, 2.4),
                &[(1.0, 0.05, 1.0), (2.5, 0.03, 0.4)],
            ),
        );
        f.last(1.2);
        f
    }
}

impl Sound for AfloatSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let dt = 1.0 / self.fs;
        if !self.ending && self.t >= self.next_slap {
            let s = self.slap();
            self.moments.push(s);
            self.next_slap = self.t + self.rng.range(0.6, 2.2);
        }
        if !self.ending && self.t >= self.next_creak {
            let s = self.creak();
            self.moments.push(s);
            self.next_creak = self.t + self.rng.range(6.0, 16.0);
        }
        let mut scratch = vec![0.0; out.len()];
        out.fill(0.0);
        for s in &mut self.moments {
            let n = s.fill(&mut scratch);
            for (o, v) in out.iter_mut().zip(&scratch[..n]) {
                *o += v;
            }
        }
        self.moments.retain(|s| s.t < s.len);
        for o in out.iter_mut() {
            let target = if self.ending { 0.0 } else { 1.0 };
            self.level += (target - self.level) * dt / 0.8;
            *o *= self.level * GAIN * 1.6;
            self.t += dt;
        }
        if self.ending {
            self.gone += out.len() as f32 * dt;
            if self.gone > 2.0 {
                return 0;
            }
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "end" && value > 0.5 {
            self.ending = true;
        }
    }
}

/// A bite reeled in: the line drawn in hand over hand over the gunwale, the fish fighting at
/// the surface.
pub(crate) fn reel(fs: f32, seed: u64, rec: &mut Rec) -> Foley {
    let mut r = Noise::new(seed ^ 0x0005_2EE1);
    let mut f = Foley::new(fs, Noise::new(r.next_u32() as u64 | 1));
    let pulls = r.range(4.0, 8.0) as u32;
    let line_hz = r.range(900.0, 1_300.0);
    let mut at = 0.0;
    for _ in 0..pulls {
        // A real wet line drawn in over the wood where there is one.
        if rec.take(&mut f, "rope_handle", at, 0.012, 0.45) {
            at += r.range(0.32, 0.45);
            continue;
        }
        // The wet line over the wood, and its swish.
        f.squeal(
            at,
            r.range(8.0, 14.0) as u32,
            r.range(100.0, 140.0),
            0.09,
            modes(
                fs,
                line_hz * r.range(0.95, 1.05),
                &[(1.0, 0.03, 1.0), (2.2, 0.02, 0.4)],
            ),
        );
        f.burst(at, 0.12, Biquad::highpass(fs, 2_500.0, 0.7), 0.05, 0.3);
        at += r.range(0.3, 0.45);
    }
    drips(&mut f, &mut r, 0.1, at + 0.3, (pulls * 2) as usize, 0.8);
    // The fish fights at the surface, close by the boat: thrashing water, recorded where
    // there is a take.
    if rec.take(&mut f, "fish_out", (at - 0.7).max(0.0), 0.05, 1.0) {
        f.last(at + 0.6);
        return f;
    }
    for k in 0..r.range(2.0, 4.0) as u32 {
        let t = at - 0.6 + k as f32 * r.range(0.15, 0.3);
        f.burst(t, 0.2, Biquad::bandpass(fs, 900.0, 0.8), 0.22, 0.1)
            .grains = 0.5;
        f.burst(t, 0.15, Biquad::bandpass(fs, 3_000.0, 1.0), 0.07, 0.1)
            .grains = 0.7;
    }
    f.last(at + 0.6);
    f
}

/// A fish landed: it thumps down on the boards (or the bank) and flaps, weaker and weaker.
pub(crate) fn landed(fs: f32, seed: u64, boards: bool, rec: &mut Rec) -> Foley {
    let mut r = Noise::new(seed ^ 0x00F1_5400);
    let mut f = Foley::new(fs, Noise::new(r.next_u32() as u64 | 1));
    // On the bank the ground answers dull and short.
    let board = if boards {
        r.range(170.0, 240.0)
    } else {
        r.range(80.0, 120.0)
    };
    // Swung in over the side: the water off it, then the thump.
    f.burst(0.0, 0.25, Biquad::bandpass(fs, 1_100.0, 0.8), 0.12, 0.2)
        .grains = 0.6;
    f.strike(
        0.3,
        0.004,
        0.55,
        modes(
            fs,
            board,
            &[(1.0, 0.1, 1.0), (2.6, 0.06, 0.4), (4.4, 0.03, 0.2)],
        ),
    );
    // A real fish flapping, weaker and weaker, where there are takes.
    let mut at = 0.45;
    let mut flapped = false;
    for k in 0..4 {
        let fade = 1.0 - k as f32 * 0.22;
        if !rec.take(&mut f, "flap", at, 0.035 * fade, 0.6) {
            break;
        }
        flapped = true;
        at += r.range(0.5, 0.7) * (1.0 + 0.5 * k as f32);
    }
    if flapped {
        f.last(at + 0.4);
        return f;
    }
    let n = r.range(10.0, 20.0) as u32;
    for k in 0..n {
        let fade = 1.0 - k as f32 / n as f32;
        f.strike(
            at,
            0.003,
            0.3 * fade,
            modes(
                fs,
                board * r.range(0.9, 1.15),
                &[(1.0, 0.06, 1.0), (2.6, 0.04, 0.3)],
            ),
        );
        f.burst(
            at,
            0.04,
            Biquad::bandpass(fs, 1_600.0, 1.0),
            0.12 * fade,
            0.1,
        );
        at += r.range(0.09, 0.16) * (1.0 + 0.8 * (1.0 - fade));
    }
    f.last(at + 0.3);
    f
}

/// A flat stone flicked off the hand: the arm's swing and the stone's whirr.
pub(crate) fn throw(fs: f32, seed: u64) -> Foley {
    let mut r = Noise::new(seed ^ 0x0057_0E5E);
    let mut f = Foley::new(fs, Noise::new(r.next_u32() as u64 | 1));
    f.whoosh(0.0, 0.25, 500.0, 1_400.0, 0.12);
    f.whoosh(0.15, 0.35, 2_400.0, 1_800.0, 0.04);
    f.last(0.6);
    f
}

/// One skip of a stone on the water (`last`: it sinks with a plunk).
pub(crate) fn skip(fs: f32, seed: u64, last: bool, rec: &mut Rec) -> Foley {
    let mut r = Noise::new(seed ^ 0x005C_1990);
    let mut f = Foley::new(fs, Noise::new(r.next_u32() as u64 | 1));
    if last && rec.take(&mut f, "plop", 0.0, 0.035, 0.6) {
        f.last(0.7);
    } else if last {
        // In it goes: a bubble ringing up in pitch and a small splash.
        let b = f.burst(0.0, 0.12, Biquad::bandpass(fs, 600.0, 4.0), 0.3, 0.05);
        b.glide = Some((450.0, 1_100.0, 6.0));
        f.strike(
            0.0,
            0.002,
            0.25,
            modes(fs, r.range(500.0, 750.0), &[(1.0, 0.05, 1.0)]),
        );
        f.burst(0.02, 0.25, Biquad::bandpass(fs, 1_800.0, 0.9), 0.1, 0.1)
            .grains = 0.6;
        f.last(0.5);
    } else {
        // A flat slap and a spit of spray.
        f.burst(
            0.0,
            0.035,
            Biquad::bandpass(fs, r.range(1_400.0, 2_200.0), 1.2),
            0.35,
            0.05,
        );
        f.burst(0.005, 0.09, Biquad::highpass(fs, 3_000.0, 0.7), 0.08, 0.1)
            .grains = 0.6;
        f.last(0.2);
    }
    f
}

/// Whether a body at `p` is on the water (in a boat), not on the bank: water a good depth under
/// it.
fn on_water(env: &Env, p: DVec3) -> bool {
    let up = env.up(p).as_dvec3();
    env.water(p + up * 2.0).is_some_and(|w| w.depth > 0.3)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Doing {
    Rowing,
    Fishing,
}

/// The boats now sounding.
#[derive(Default)]
pub(crate) struct Boats {
    voices: Vec<(Entity, Doing, VoiceId)>,
}

/// The nearest bodies rowing or fishing from a boat are heard, following them; bites and
/// catches near enough once each.
#[allow(clippy::too_many_arguments)]
pub(crate) fn boat_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    env: Env,
    bodies: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    places: Query<&GlobalTransform>,
    mut triggers: MessageReader<AnimationTrigger>,
    mut stories: MessageReader<StoryEvent>,
    mut cues: MessageWriter<AudioCue>,
    mut recordings: ResMut<Recordings>,
    mut state: Local<Boats>,
) {
    let enabled = audio.is_running() && settings.boats;
    let wait = audio.is_offline();
    let listener = audio.listener_position();
    let mut afloat: Vec<(Entity, Doing, DVec3, f64)> = if enabled {
        bodies
            .iter()
            .filter_map(|(e, p, t)| {
                let doing = if p.get("row") > 0.5 {
                    Doing::Rowing
                } else if p.get("fish") > 0.5 && on_water(&env, t.translation()) {
                    Doing::Fishing
                } else {
                    return None;
                };
                Some((
                    e,
                    doing,
                    t.translation(),
                    t.translation().distance(listener),
                ))
            })
            .filter(|h| h.3 < REACH_M as f64)
            .collect()
    } else {
        Vec::new()
    };
    afloat.sort_by(|a, b| a.3.total_cmp(&b.3));
    afloat.truncate(MOST);
    state.voices.retain(|(e, doing, id)| {
        let keep = afloat.iter().any(|h| h.0 == *e && h.1 == *doing) && audio.is_playing(*id);
        if !keep {
            audio.set_param(*id, "end", 1.0);
        }
        keep
    });
    let fs = audio.sample_rate();
    for (e, doing, at, _) in afloat {
        if state.voices.iter().any(|v| v.0 == e) {
            continue;
        }
        let seed = e.to_bits();
        let held = BoatTakes::gather(&mut recordings, wait);
        let (sound, name): (Box<dyn Sound>, &str) = match doing {
            Doing::Rowing => (
                Box::new(RowSound::new(fs, seed).with_takes(held)),
                "boat.row",
            ),
            Doing::Fishing => (
                Box::new(AfloatSound::new(fs, seed).with_takes(&held)),
                "boat.afloat",
            ),
        };
        let id = audio.play_boxed(
            sound,
            PlayOptions::at(at)
                .follow(e)
                .range(2.0, REACH_M)
                .reverb(0.15)
                .fade_in(0.4),
        );
        if !id.is_none() {
            state.voices.push((e, doing, id));
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: name.into(),
                loudness: 0.25,
            });
        }
    }
    // Bites and catches.
    let mut moments: Vec<(Entity, &str, u32)> = Vec::new();
    for t in triggers.read() {
        if t.name == "reel" {
            moments.push((t.entity, "reel", 0));
        }
    }
    for s in stories.read() {
        if let Some(who) = s.actor {
            match s.kind.as_str() {
                "catch" => moments.push((who, "catch", 0)),
                "skip" => moments.push((who, "skip", s.amount.clamp(1.0, 12.0) as u32)),
                _ => {}
            }
        }
    }
    if !enabled {
        return;
    }
    for (who, what, skips) in moments {
        let Ok(t) = places.get(who) else {
            continue;
        };
        let at = t.translation();
        if at.distance(listener) > REACH_M as f64 {
            continue;
        }
        let seed = audio.next_seed();
        let mut rec = Rec {
            recordings: &mut recordings,
            wait,
            rng: Noise::new(seed ^ 0x524f_5753),
        };
        if what == "skip" {
            // Off the hand, then out over the water the way the thrower faces: each skip
            // farther, quicker and lighter, the last a plunk.
            let up = env.up(at).as_dvec3();
            let mut out = t.forward().as_dvec3();
            out -= up * out.dot(up);
            let out = out.try_normalize().unwrap_or(DVec3::X);
            let water = at - up * 1.2;
            let mut opts = PlayOptions::at(at).range(2.0, REACH_M).gain_db(4.0);
            opts.delay_secs = 0.0;
            audio.play_boxed(Box::new(throw(fs, seed)), opts);
            let (mut when, mut gap, mut dist) = (0.45f32, 0.36f32, 4.0f64);
            for k in 0..=skips {
                let last = k == skips;
                let s = skip(fs, seed.wrapping_add(k as u64 * 7919), last, &mut rec);
                let mut opts = PlayOptions::at(water + out * dist)
                    .range(2.0, REACH_M)
                    .reverb(0.2)
                    .gain_db(6.0 - k as f32 * 0.8);
                opts.delay_secs = when;
                let id = audio.play_boxed(Box::new(s), opts);
                if k == 0 && !id.is_none() {
                    cues.write(AudioCue {
                        voice: id,
                        position: Some(water + out * dist),
                        name: "boat.skip".into(),
                        loudness: 0.15,
                    });
                }
                when += gap;
                dist += 3.5 * (gap / 0.36) as f64;
                gap *= 0.8;
            }
            continue;
        }
        let (f, delay) = match what {
            "reel" => (reel(fs, seed, &mut rec), 0.0),
            // Landed once it is reeled in.
            _ => (landed(fs, seed, on_water(&env, at), &mut rec), 2.4),
        };
        let mut opts = PlayOptions::at(at)
            .follow(who)
            .range(2.0, REACH_M)
            .reverb(0.15)
            .gain_db(9.0);
        opts.delay_secs = delay;
        let id = audio.play_boxed(Box::new(f), opts);
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: format!("boat.{what}"),
                loudness: 0.2,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn block_rms(s: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let mut buf = vec![0.0; 480];
        let mut rms = Vec::new();
        for _ in 0..(secs * FS / 480.0) as usize {
            assert_eq!(s.fill(&mut buf), 480);
            rms.push((buf.iter().map(|x| x * x).sum::<f32>() / 480.0).sqrt());
        }
        rms
    }

    #[test]
    fn rowing_comes_in_strokes_and_stops_when_told() {
        let mut s = RowSound::new(FS, 5);
        let rms = block_rms(&mut s, 10.0);
        let loud = rms.iter().cloned().fold(0.0, f32::max);
        assert!(loud > 0.02 && loud < 0.9, "peak block rms {loud}");
        let late = &rms[rms.len() / 2..];
        let quiet = late.iter().cloned().fold(1.0, f32::min);
        assert!(loud > 3.0 * quiet, "{loud} vs {quiet}");
        s.set_param("end", 1.0);
        let mut buf = vec![0.0; 480];
        assert!((0..400).any(|_| s.fill(&mut buf) == 0));
    }

    #[test]
    fn a_boat_afloat_is_quieter_than_rowing_and_bites_and_catches_are_short() {
        let row = block_rms(&mut RowSound::new(FS, 5), 10.0);
        let afloat = block_rms(&mut AfloatSound::new(FS, 5), 10.0);
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        assert!(
            mean(&afloat) < mean(&row),
            "{} vs {}",
            mean(&afloat),
            mean(&row)
        );
        assert!(mean(&afloat) > 0.002);
        let mut recordings = Recordings::default();
        let mut rec = Rec {
            recordings: &mut recordings,
            wait: false,
            rng: Noise::new(1),
        };
        for mut f in [
            reel(FS, 3, &mut rec),
            landed(FS, 4, true, &mut rec),
            landed(FS, 4, false, &mut rec),
        ] {
            let mut out = vec![0.0; (6.0 * FS) as usize];
            let n = f.fill(&mut out);
            let secs = n as f32 / FS;
            assert!((0.8..5.0).contains(&secs), "lasts {secs}");
            let peak = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!((0.02..1.0).contains(&peak), "peaks {peak}");
        }
    }
}
