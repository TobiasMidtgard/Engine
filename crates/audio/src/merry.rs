//! Music where people make it, and the noise of a merry room. The townsfolk's own doings are
//! read from their animation parameters (as the NPC module poses them) and story words:
//!
//! * **The dance on the green.** A piper (`pipe`) plays a branle for the ring (`dance`) on
//!   the dance's beat ([`BEAT_S`], from the `dance` story word): a bagpipe with two drones,
//!   or a three-hole pipe and tabor, picked by the piper. Those standing round (`clap`) clap
//!   on the beat. With no piper the ring sings a carole: the leader sings a strain, the ring
//!   answers it.
//! * **Songs at the inn.** A merry room (`sing`) sings a drinking song together, each voice a
//!   little apart, wider of the note and later the drunker they are (`drunk`), fists on the
//!   table on the beat.
//! * **Toasts.** Cups raised together (`toast`) knock, and the room answers "hey!".
//! * **Brawls.** The ring round two fighters (`cheer`) shouts them on, "ooh"s at a blow
//!   landed (AnimationTrigger `flinch`) and roars when one goes down (`knocked_down`); the
//!   fists swish (`punch`) and land.
//!
//! Where the room's own recordings have loaded (`merry.json`) they play under or in place of
//! the synthesis: tankards knocked and the room's "cheers!", the ring's crowd shouting a fight
//! on (louder as it heats up), its "ooh" at a blow and its roar at a knock-down, fists on
//! bodies, a body on the boards, and the dance clapped off.
//!
//! Tunes: three branles in the manner of Arbeau's (1589) and a drinking song in six-eight,
//! written for this, in just intonation against the drones (bagpipe scale after Macpherson's
//! chanter measurements: the third 5:4, the sixth 5:3, the seventh near 7:4). Hand claps are
//! a short noise through the cupped hands' resonance (the Helmholtz model of Fletcher's group,
//! 2025; Repp, 1987: 1 to 2.5 kHz by how the hands meet).

use std::collections::HashMap;

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animal_takes::TakeFile;
use crate::belongings::{Bed, Held, Rec};
use crate::dsp::{Biquad, Noise, Resonator};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::singing::{Onset, Singer, Syllable, Throat, Vowel, syllable};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// One beat of the dance, s (the NPC dance's step and close).
pub const BEAT_S: f64 = 0.5;
/// A beat of the drinking song (a dotted quarter), s.
pub const SONG_BEAT_S: f64 = 0.56;
/// How far each is heard, m.
pub const BAGPIPE_M: f32 = 260.0;
pub const TABOR_M: f32 = 180.0;
pub const CAROLE_M: f32 = 90.0;
pub const SONG_M: f32 = 55.0;
pub const RING_M: f32 = 60.0;
/// Fists and toasts, m.
pub const NEAR_M: f32 = 35.0;
/// Of each kind, only the nearest few are heard.
pub const MOST_GREENS: usize = 2;
pub const MOST_SONGS: usize = 2;
pub const MOST_RINGS: usize = 2;

/// Recorded levels (RMS at full gain), set against the synthesis they stand for.
const CLINK_RMS: f32 = 0.06;
const CHEERS_RMS: f32 = 0.12;
const PUNCH_RMS: f32 = 0.12;
const FALL_RMS: f32 = 0.09;
const OOH_RMS: f32 = 0.09;
const ROAR_RMS: f32 = 0.13;
const APPLAUSE_RMS: f32 = 0.05;
/// The ring's crowd bed at rest and at its loudest.
const CROWD_REST: f32 = 0.04;
const CROWD_HOT: f32 = 0.1;

/// Recorded takes (`assets/audio/merry.json`): `toast_clink`, `toast_cheer`, `fight_crowd`,
/// `fight_ooh`, `fight_roar`, `punch_body`, `bodyfall_wood`, `small_applause`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: std::sync::OnceLock<Vec<TakeFile>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/merry.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/merry.json: {e}");
                Vec::new()
            })
    })
}

/// The first of `species` that has a take, played: whether one did.
fn take_any(rec: &mut Rec, f: &mut Foley, species: &[&str], at: f32, rms: f32, max_s: f32) -> bool {
    species.iter().any(|s| rec.take(f, s, at, rms, max_s))
}

// ---------------------------------------------------------------------------------------------
// Tunes

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Mixolydian,
    Dorian,
    Major,
}

impl Mode {
    /// Just ratio of a scale degree (0 the tonic, 7 its octave, negative below).
    pub fn ratio(self, degree: i32) -> f32 {
        let oct = degree.div_euclid(7);
        let d = degree.rem_euclid(7) as usize;
        let r = match self {
            // G A B C D E F: the bagpipe's flat seventh near 7:4.
            Mode::Mixolydian => [
                1.0,
                9.0 / 8.0,
                5.0 / 4.0,
                4.0 / 3.0,
                1.5,
                5.0 / 3.0,
                7.0 / 4.0,
            ][d],
            Mode::Dorian => [
                1.0,
                9.0 / 8.0,
                6.0 / 5.0,
                4.0 / 3.0,
                1.5,
                5.0 / 3.0,
                16.0 / 9.0,
            ][d],
            Mode::Major => [
                1.0,
                9.0 / 8.0,
                5.0 / 4.0,
                4.0 / 3.0,
                1.5,
                5.0 / 3.0,
                15.0 / 8.0,
            ][d],
        };
        r * 2f32.powi(oct)
    }
}

/// A note of a tune: its start and length in beats, and its degree (None a rest).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    pub at: f64,
    pub len: f64,
    pub degree: Option<i32>,
    /// The last note of a strain.
    pub cadence: bool,
}

/// A tune laid out in beats, played round and round.
#[derive(Debug, Clone)]
pub struct Tune {
    pub notes: Vec<Note>,
    pub beats: f64,
    pub mode: Mode,
    /// Beats in a strain (the carole alternates leader and ring by strain).
    pub strain: f64,
}

/// Letters of the scale from the tonic up: G A B C D E F (one octave), g a b c d e f the next;
/// a "," after a letter takes it an octave down. "." holds the last note one more unit, "-" is a
/// rest, "|" is a bar line and ignored.
fn parse(strain: &str, unit: f64, at0: f64, out: &mut Vec<Note>) -> f64 {
    let mut at = at0;
    let chars: Vec<char> = strain.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        let degree = match c {
            'G' => Some(0),
            'A' => Some(1),
            'B' => Some(2),
            'C' => Some(3),
            'D' => Some(4),
            'E' => Some(5),
            'F' => Some(6),
            'g' => Some(7),
            'a' => Some(8),
            'b' => Some(9),
            'c' => Some(10),
            'd' => Some(11),
            'e' => Some(12),
            'f' => Some(13),
            '.' => {
                if let Some(n) = out.last_mut() {
                    n.len += unit;
                }
                at += unit;
                continue;
            }
            '-' => {
                out.push(Note {
                    at,
                    len: unit,
                    degree: None,
                    cadence: false,
                });
                at += unit;
                continue;
            }
            _ => continue,
        };
        let mut d = degree.expect("a letter");
        while i < chars.len() && chars[i] == ',' {
            d -= 7;
            i += 1;
        }
        out.push(Note {
            at,
            len: unit,
            degree: Some(d),
            cadence: false,
        });
        at += unit;
    }
    if let Some(n) = out.last_mut() {
        n.cadence = true;
    }
    at
}

impl Tune {
    /// Strains played in `form` order (indices into `strains`), each note `unit` beats.
    pub fn new(strains: &[&str], form: &[usize], unit: f64, mode: Mode) -> Self {
        let mut notes = Vec::new();
        let mut at = 0.0;
        let mut strain = 0.0;
        for &k in form {
            let start = at;
            at = parse(strains[k], unit, at, &mut notes);
            strain = at - start;
        }
        Self {
            notes,
            beats: at,
            mode,
            strain,
        }
    }

    /// Which strain (counting from 0 round and round) a beat is in.
    pub fn strain_of(&self, beat: f64) -> u64 {
        (beat / self.strain.max(1e-6)).floor().max(0.0) as u64
    }
}

/// The three branles (A A B B, eighths on a 0.5 s beat).
const BRANLES: [(&str, &str, Mode); 3] = [
    (
        "D D C B | A G G B | C B A G | A A A . | D D C B | A G G B | C B A B | G G G .",
        "g g g F | E F g . | F F F E | D E F . | g a g F | E D C E | D C B D | G . G .",
        Mode::Mixolydian,
    ),
    (
        "G B D B | C A F, A | G B D g | F D D . | G B D B | C A F, A | G B A F, | G G G .",
        "g F D F | g F D . | C B C D | A F, A . | g F D C | B C D B | C A F, A | G G G .",
        Mode::Mixolydian,
    ),
    (
        "G . A B | C B A G | F, . G A | B A G F, | G . A B | C D C B | A G F, A | G . . .",
        "D . C D | F D C B | C . B C | D C B A | B . C D | C B A G | F, G A F, | G . . .",
        Mode::Dorian,
    ),
];

/// The drinking song, in six-eight (thirds of a beat): two verses' worth of A A B.
const DRINKING_SONG: [&str; 3] = [
    "D . g F . E | D . B G . . | C . E D . B | A . . D . .",
    "D . g F . E | D . B G . B | C . A F, . A | G . . - . .",
    "B . C D . D | E . D C . . | C . D E . E | F . E D . . | g . F E . D | C . B A . D | C . A F, . A | G . . - . .",
];

pub fn branle(k: usize) -> Tune {
    let (a, b, mode) = BRANLES[k % BRANLES.len()];
    Tune::new(&[a, b], &[0, 0, 1, 1], 0.5, mode)
}

pub fn drinking_song() -> Tune {
    Tune::new(&DRINKING_SONG, &[0, 1, 2], 1.0 / 3.0, Mode::Major)
}

/// Walks a tune in time: call [`Score::advance`] once a sample; it says when a note begins.
struct Score {
    tune: Tune,
    /// Beats per sample.
    rate: f64,
    beat: f64,
    cursor: usize,
    cycle: u64,
}

impl Score {
    fn new(tune: Tune, fs: f32, beat_s: f64, start_beat: f64) -> Self {
        let start = start_beat.max(0.0);
        let cycle = (start / tune.beats).floor() as u64;
        let within = start - cycle as f64 * tune.beats;
        let cursor = tune
            .notes
            .iter()
            .position(|n| n.at >= within - 1e-9)
            .unwrap_or(tune.notes.len());
        Self {
            rate: 1.0 / (beat_s * fs as f64),
            tune,
            beat: start,
            cursor,
            cycle,
        }
    }

    /// Step a sample; a note that begins now.
    #[inline]
    fn advance(&mut self) -> Option<(usize, Note)> {
        self.beat += self.rate;
        if self.cursor >= self.tune.notes.len() {
            self.cursor = 0;
            self.cycle += 1;
        }
        let n = self.tune.notes[self.cursor];
        let abs = self.cycle as f64 * self.tune.beats + n.at;
        if self.beat >= abs {
            let i = self.cursor;
            self.cursor += 1;
            return Some((i, n));
        }
        None
    }

    /// A whole beat just began (its number).
    #[inline]
    fn on_beat(&self) -> Option<u64> {
        let b = self.beat.floor();
        (self.beat - b < self.rate && self.beat >= 0.0).then_some(b as u64)
    }

    fn degree_hz(&self, tonic: f32, d: i32) -> f32 {
        tonic * self.tune.mode.ratio(d)
    }
}

// ---------------------------------------------------------------------------------------------
// Instruments

/// One period of a waveform from harmonic amplitudes.
fn table(harmonics: &[f32], seed: u64) -> Vec<f32> {
    const N: usize = 2048;
    let mut rng = Noise::new(seed | 1);
    let phases: Vec<f32> = harmonics
        .iter()
        .map(|_| rng.range(0.0, std::f32::consts::TAU))
        .collect();
    let mut t: Vec<f32> = (0..N)
        .map(|i| {
            let x = i as f32 / N as f32 * std::f32::consts::TAU;
            harmonics
                .iter()
                .zip(&phases)
                .enumerate()
                .map(|(k, (a, p))| a * ((k + 1) as f32 * x + p).sin())
                .sum()
        })
        .collect();
    let peak = t.iter().fold(0f32, |m, v| m.max(v.abs())).max(1e-6);
    for v in &mut t {
        *v /= peak;
    }
    t
}

#[inline]
fn read(t: &[f32], phase: f32) -> f32 {
    let x = phase * t.len() as f32;
    let i = x as usize % t.len();
    let j = (i + 1) % t.len();
    let f = x - x.floor();
    t[i] + (t[j] - t[i]) * f
}

/// A bagpipe: a conical chanter (all harmonics, nasal peaks near 1.2 and 2.8 kHz) that never
/// stops between notes, gracenotes to part repeated notes, and two drones on the tonic an
/// octave and two below, beating slowly against each other.
struct Bagpipe {
    fs: f32,
    tonic: f32,
    chanter: Vec<f32>,
    drone: Vec<f32>,
    ph: [f32; 3],
    f: f32,
    target: f32,
    grace: u32,
    grace_hz: f32,
    nasal: [Biquad; 2],
    lp: Biquad,
    rng: Noise,
    wander: f32,
    swell: f32,
}

impl Bagpipe {
    fn new(fs: f32, tonic: f32, seed: u64) -> Self {
        let chanter: Vec<f32> = (1..=24).map(|k| 1.0 / (k as f32).powf(0.95)).collect();
        let drone: Vec<f32> = (1..=40)
            .map(|k| {
                let k = k as f32;
                if k as u32 % 2 == 1 { 1.0 / k } else { 0.4 / k }
            })
            .collect();
        Self {
            fs,
            tonic,
            chanter: table(&chanter, seed),
            drone: table(&drone, seed ^ 0xD20E),
            ph: [0.0, 0.31, 0.67],
            f: tonic,
            target: tonic,
            grace: 0,
            grace_hz: tonic * 2.0,
            nasal: [
                Biquad::bandpass(fs, 1_200.0, 1.6),
                Biquad::bandpass(fs, 2_800.0, 2.2),
            ],
            lp: Biquad::lowpass(fs, 3_800.0, 0.7),
            rng: Noise::new(seed | 1),
            wander: 0.0,
            swell: 0.0,
        }
    }

    fn note(&mut self, hz: f32, grace_hz: Option<f32>) {
        self.target = hz;
        if let Some(g) = grace_hz {
            self.grace = (0.028 * self.fs) as u32;
            self.grace_hz = g;
        }
    }

    #[inline]
    fn sample(&mut self) -> f32 {
        // The bag fills: the drones and chanter come in over a third of a second.
        self.swell = (self.swell + 1.0 / (0.35 * self.fs)).min(1.0);
        let f = if self.grace > 0 {
            self.grace -= 1;
            self.grace_hz
        } else {
            self.f += (self.target - self.f) * 0.02;
            self.f
        };
        // Bag pressure wanders by a few cents.
        self.wander += (self.rng.white() * 0.002 - self.wander * 0.0005).clamp(-0.01, 0.01);
        let k = 1.0 + self.wander * 0.01;
        self.ph[0] = (self.ph[0] + f * k / self.fs).fract();
        self.ph[1] = (self.ph[1] + (self.tonic * 0.5 + 0.13) / self.fs).fract();
        self.ph[2] = (self.ph[2] + self.tonic * 0.25 / self.fs).fract();
        let c = read(&self.chanter, self.ph[0]);
        let chanter = 0.3 * self.lp.process(c)
            + 0.9 * self.nasal[0].process(c)
            + 0.5 * self.nasal[1].process(c);
        let drones = 0.22 * read(&self.drone, self.ph[1]) + 0.2 * read(&self.drone, self.ph[2]);
        (chanter * 0.55 + drones * 0.5) * self.swell
    }
}

/// A three-hole pipe: nearly a sine, a breath of noise round the note, each note tongued with
/// a chiff.
struct Pipe {
    fs: f32,
    ph: f32,
    f: f32,
    target: f32,
    amp: f32,
    target_amp: f32,
    chiff: f32,
    breath: Biquad,
    chiff_band: Biquad,
    rng: Noise,
    vib: f32,
    held: u32,
    release_at: u32,
}

impl Pipe {
    fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            ph: 0.0,
            f: 700.0,
            target: 700.0,
            amp: 0.0,
            target_amp: 0.0,
            chiff: 0.0,
            breath: Biquad::bandpass(fs, 700.0, 6.0),
            chiff_band: Biquad::bandpass(fs, 2_500.0, 1.5),
            rng: Noise::new(seed | 1),
            vib: 0.0,
            held: 0,
            release_at: u32::MAX,
        }
    }

    fn note(&mut self, hz: f32, secs: f32, loud: f32) {
        self.target = hz;
        if self.amp < 0.05 {
            self.f = hz;
        }
        self.target_amp = loud;
        self.chiff = 0.5 * loud;
        self.held = 0;
        // Tongued: a breath between notes.
        self.release_at = ((secs - 0.03).max(0.05) * self.fs) as u32;
        self.breath = Biquad::bandpass(self.fs, hz, 6.0);
        self.chiff_band = Biquad::bandpass(self.fs, (hz * 3.0).min(8_000.0), 1.5);
    }

    fn rest(&mut self) {
        self.target_amp = 0.0;
    }

    #[inline]
    fn sample(&mut self) -> f32 {
        self.held += 1;
        if self.held == self.release_at {
            self.target_amp *= 0.15;
        }
        self.amp += (self.target_amp - self.amp) * (1.0 / (0.008 * self.fs));
        self.f += (self.target - self.f) * 0.01;
        let into = ((self.held as f32 / self.fs) - 0.3).clamp(0.0, 0.3) / 0.3;
        self.vib += 5.5 / self.fs;
        let f = self.f * (1.0 + 0.006 * into * (std::f32::consts::TAU * self.vib).sin());
        self.ph = (self.ph + f / self.fs).fract();
        let x = self.ph * std::f32::consts::TAU;
        let tone = x.sin() + 0.12 * (2.0 * x).sin() + 0.05 * (3.0 * x).sin();
        let w = self.rng.white();
        let breath = self.breath.process(w) * 1.6 + w * 0.02;
        let chiff = self.chiff_band.process(w) * self.chiff;
        self.chiff *= 1.0 - 1.0 / (0.012 * self.fs);
        (tone * 0.5 + breath * 0.25) * self.amp + chiff
    }
}

/// A tabor: a shallow snared drum struck with one stick.
struct Tabor {
    fs: f32,
    shell: Vec<(Resonator, f32)>,
    snare: Biquad,
    click: Biquad,
    snare_env: f32,
    click_env: f32,
    rng: Noise,
}

impl Tabor {
    fn new(fs: f32, hz: f32, seed: u64) -> Self {
        Self {
            fs,
            shell: modes(
                fs,
                hz,
                &[
                    (1.0, 0.28, 1.0),
                    (1.59, 0.2, 0.6),
                    (2.14, 0.15, 0.5),
                    (2.30, 0.14, 0.4),
                    (2.65, 0.1, 0.3),
                    (2.92, 0.09, 0.25),
                    (3.16, 0.08, 0.2),
                ],
            ),
            snare: Biquad::bandpass(fs, 3_800.0, 0.7),
            click: Biquad::highpass(fs, 2_000.0, 0.7),
            snare_env: 0.0,
            click_env: 0.0,
            rng: Noise::new(seed | 1),
        }
    }

    fn hit(&mut self, force: f32) {
        for (r, w) in &mut self.shell {
            r.process(force * *w * 0.5);
        }
        self.snare_env = self.snare_env.max(force);
        self.click_env = force;
    }

    #[inline]
    fn sample(&mut self) -> f32 {
        let mut body = 0.0;
        for (r, _) in &mut self.shell {
            body += r.process(0.0);
        }
        let w = self.rng.white();
        let snare = self.snare.process(w) * self.snare_env;
        let click = self.click.process(w) * self.click_env;
        self.snare_env *= 1.0 - 1.0 / (0.07 * self.fs);
        self.click_env *= 1.0 - 1.0 / (0.0015 * self.fs);
        // The snare also buzzes along with the head.
        body * 0.35 + snare * (0.5 + body.abs().min(1.0)) * 0.35 + click * 0.4
    }
}

/// Hands clapping on the beat: each pair its own cupping (resonance), lag and strength.
struct Claps {
    fs: f32,
    hands: Vec<Hand>,
    n: usize,
    rng: Noise,
}

struct Hand {
    band: Biquad,
    lag: f32,
    level: f32,
    /// Claps only on the bar's first beat.
    sparse: bool,
    env: f32,
    wait: Option<u32>,
}

impl Claps {
    fn new(fs: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed | 1);
        let hands = (0..12)
            .map(|_| Hand {
                band: Biquad::bandpass(fs, rng.range(900.0, 2_300.0), rng.range(1.5, 3.5)),
                lag: rng.range(-0.012, 0.03),
                level: rng.range(0.5, 1.0),
                sparse: rng.chance(0.25),
                env: 0.0,
                wait: None,
            })
            .collect();
        Self {
            fs,
            hands,
            n: 0,
            rng,
        }
    }

    fn beat(&mut self, b: u64) {
        for h in self.hands.iter_mut().take(self.n) {
            if h.sparse && b % 2 == 1 {
                continue;
            }
            let at = (h.lag + self.rng.range(-0.012, 0.012)).max(0.0);
            h.wait = Some((at * self.fs) as u32);
        }
    }

    #[inline]
    fn sample(&mut self) -> f32 {
        let mut y = 0.0;
        let decay = 1.0 - 1.0 / (0.0018 * self.fs);
        for h in &mut self.hands {
            if let Some(w) = h.wait {
                if w == 0 {
                    h.env = h.level;
                    h.wait = None;
                } else {
                    h.wait = Some(w - 1);
                }
            }
            if h.env > 1e-4 {
                let w = self.rng.white() * h.env;
                y += h.band.process(w) * 2.2 + w * 0.25;
                h.env *= decay;
            }
        }
        // Many pairs together are louder, not n times louder.
        y * 0.45 / (self.n.max(1) as f32).powf(0.35)
    }
}

/// Who plays for the dance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Band {
    Bagpipe,
    PipeAndTabor,
    /// No piper: the ring sings.
    Carole,
}

impl Band {
    pub fn reach_m(self) -> f32 {
        match self {
            Band::Bagpipe => BAGPIPE_M,
            Band::PipeAndTabor => TABOR_M,
            Band::Carole => CAROLE_M,
        }
    }

    /// The piper's instrument, picked from the piper.
    pub fn of_piper(seed: u64) -> Self {
        if (seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33).is_multiple_of(2) {
            Band::Bagpipe
        } else {
            Band::PipeAndTabor
        }
    }
}

/// The ring's voices for a carole.
struct Carole {
    leader: Singer,
    leader_oct: f32,
    ring: Vec<(Singer, f32, f32)>,
    n: usize,
}

const CAROLE_WORDS: [&str; 8] = ["la", "la", "li", "la", "lo", "la", "di", "la"];

/// The music of a dance on the green: the band's tune on the dance's beat, and the claps.
/// Params: `clappers` and `dancers` (counts), `end` (1 lets the last note ring and stops).
pub struct GreenMusic {
    fs: f32,
    band: Band,
    score: Score,
    tonic: f32,
    bag: Option<Bagpipe>,
    pipe: Option<Pipe>,
    tabor: Option<Tabor>,
    carole: Option<Carole>,
    claps: Claps,
    last: Option<i32>,
    rng: Noise,
    fade: f32,
    ending: bool,
}

impl GreenMusic {
    /// `start_s` seconds into the dance (it keeps the dance's beat).
    pub fn new(fs: f32, band: Band, tune: Tune, start_s: f64, seed: u64) -> Self {
        let mut rng = Noise::new(seed | 1);
        let start_beat = start_s / BEAT_S;
        let (tonic, bag, pipe, tabor, carole) = match band {
            Band::Bagpipe => (392.0, Some(Bagpipe::new(fs, 392.0, seed)), None, None, None),
            Band::PipeAndTabor => (
                784.0,
                None,
                Some(Pipe::new(fs, seed)),
                Some(Tabor::new(fs, rng.range(170.0, 220.0), seed ^ 0x7AB0)),
                None,
            ),
            Band::Carole => {
                let (throat, woman) = Throat::of(seed);
                let ring = (0..5)
                    .map(|k| {
                        let (t, w) = Throat::of(seed.wrapping_add(k * 7919 + 1));
                        (
                            Singer::new(fs, t, seed ^ (k + 3)),
                            if w { 1.0 } else { 0.5 },
                            rng.range(0.0, 0.035),
                        )
                    })
                    .collect();
                (
                    392.0,
                    None,
                    None,
                    None,
                    Some(Carole {
                        leader: Singer::new(fs, throat, seed ^ 0x1EAD),
                        leader_oct: if woman { 1.0 } else { 0.5 },
                        ring,
                        n: 4,
                    }),
                )
            }
        };
        Self {
            fs,
            band,
            score: Score::new(tune, fs, BEAT_S, start_beat),
            tonic,
            bag,
            pipe,
            tabor,
            carole,
            claps: Claps::new(fs, seed ^ 0xC1A9),
            last: None,
            rng,
            fade: 1.0,
            ending: false,
        }
    }

    fn begin(&mut self, i: usize, n: Note) {
        let secs = (n.len * BEAT_S) as f32;
        match self.band {
            Band::Bagpipe => {
                let Some(bag) = self.bag.as_mut() else {
                    return;
                };
                if let Some(d) = n.degree {
                    let hz = self.score.degree_hz(self.tonic, d);
                    // A gracenote parts a repeated note, and graces strong beats now and then.
                    let strong = (n.at * 2.0).round() as i64 % 4 == 0;
                    let grace =
                        (self.last == Some(d) || (strong && self.rng.chance(0.35))).then(|| {
                            let g = if d >= 7 { d + 1 } else { 7 };
                            self.score.degree_hz(self.tonic, g)
                        });
                    bag.note(hz, grace);
                }
            }
            Band::PipeAndTabor => {
                let Some(pipe) = self.pipe.as_mut() else {
                    return;
                };
                match n.degree {
                    Some(d) => {
                        let hz = self.score.degree_hz(self.tonic, d);
                        let loud = if (n.at * 2.0).round() as i64 % 2 == 0 {
                            1.0
                        } else {
                            0.85
                        };
                        pipe.note(hz, secs, loud);
                    }
                    None => pipe.rest(),
                }
            }
            Band::Carole => {
                let Some(c) = self.carole.as_mut() else {
                    return;
                };
                // The leader sings a strain, the ring answers it.
                let lead = self
                    .score
                    .tune
                    .strain_of(self.score.beat + 1e-6)
                    .is_multiple_of(2);
                let word = syllable(CAROLE_WORDS[i % CAROLE_WORDS.len()]);
                let slur = self.last.is_some() && i % 3 == 2;
                match n.degree {
                    Some(d) => {
                        let hz = self.tonic * self.score.tune.mode.ratio(d);
                        if lead {
                            for (s, _, _) in &mut c.ring {
                                s.hush();
                            }
                            c.leader.sing(hz * c.leader_oct, word, 0.9, 0.0, slur);
                        } else {
                            c.leader.hush();
                            for (k, (s, oct, _)) in c.ring.iter_mut().enumerate() {
                                if k < c.n {
                                    let off = self.rng.range(-0.12, 0.12);
                                    let hz = hz * *oct * 2f32.powf(off / 12.0);
                                    s.sing(hz, word, 0.8, 0.0, slur);
                                } else {
                                    s.hush();
                                }
                            }
                        }
                    }
                    None => {
                        c.leader.hush();
                        for (s, _, _) in &mut c.ring {
                            s.hush();
                        }
                    }
                }
                if n.cadence {
                    // Breathe at the strain's end.
                    self.last = None;
                    return;
                }
            }
        }
        self.last = n.degree;
    }
}

impl Sound for GreenMusic {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        for (i, o) in out.iter_mut().enumerate() {
            if self.ending {
                self.fade -= 1.0 / (1.5 * self.fs);
                if self.fade <= 0.0 {
                    return i;
                }
            }
            if let Some((k, n)) = self.score.advance() {
                self.begin(k, n);
            }
            if let Some(b) = self.score.on_beat() {
                self.claps.beat(b);
                if let Some(t) = self.tabor.as_mut() {
                    // Long and short on the drum: DUM - da da in a bar of two beats, a roll
                    // into the strain's last bar.
                    let bar_beat = b % 2;
                    let strain_end =
                        (b as f64 % self.score.tune.strain) >= self.score.tune.strain - 2.0;
                    t.hit(if bar_beat == 0 { 1.0 } else { 0.6 });
                    if strain_end && bar_beat == 1 {
                        t.hit(0.45);
                    }
                }
            }
            // The off-beat eighth on the tabor.
            if let Some(t) = self.tabor.as_mut() {
                let half = self.score.beat * 2.0;
                let h = half.floor();
                if half - h < self.score.rate * 2.0 && (h as u64) % 4 == 3 {
                    t.hit(0.4);
                }
            }
            let mut y = 0.0;
            if let Some(b) = self.bag.as_mut() {
                y += b.sample() * 1.2;
            }
            if let Some(p) = self.pipe.as_mut() {
                y += p.sample() * 0.7;
            }
            if let Some(t) = self.tabor.as_mut() {
                y += t.sample() * 0.85;
            }
            if let Some(c) = self.carole.as_mut() {
                let mut v = c.leader.sample() * 1.2;
                let mut ring = 0.0;
                for (s, _, _) in &mut c.ring {
                    ring += s.sample();
                }
                v += ring * 1.4 / (c.n.max(1) as f32).sqrt();
                y += v;
            }
            y += self.claps.sample() * 0.45;
            *o = y * self.fade;
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "clappers" => self.claps.n = (value.max(0.0) as usize).min(12),
            "dancers" => {
                if let Some(c) = self.carole.as_mut() {
                    c.n = (value.max(1.0) as usize).min(c.ring.len());
                }
            }
            "end" if value > 0.5 => self.ending = true,
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The drinking song

const SONG_WORDS: [&str; 12] = [
    "fa", "la", "la", "la", "hey", "ho", "di", "dum", "la", "la", "di", "do",
];

struct Chorister {
    singer: Singer,
    oct: f32,
    lag: f32,
    /// A note waiting for the singer to come in late: samples, hz, syllable, scoop.
    pending: Option<(u32, f32, Syllable, f32)>,
    /// Forgot the words this strain.
    lost: bool,
}

/// A merry room singing together, fists on the table on the beat. Params: `singers` (count),
/// `drunk` (0..1), `end`.
pub struct TavernSong {
    fs: f32,
    score: Score,
    tonic: f32,
    voices: Vec<Chorister>,
    n: usize,
    drunk: f32,
    table: Vec<(Resonator, f32)>,
    rattle: Biquad,
    rattle_env: f32,
    rng: Noise,
    fade: f32,
    ending: bool,
    strain: u64,
}

impl TavernSong {
    pub fn new(fs: f32, start_s: f64, seed: u64) -> Self {
        let mut rng = Noise::new(seed | 1);
        let voices = (0..6)
            .map(|k| {
                let (mut t, woman) = Throat::of(seed.wrapping_add(k * 104_729 + 5));
                // Singing out in a loud room.
                t.press = (t.press + 0.25).min(1.0);
                // Mostly men in the alehouse.
                let woman = woman && k % 3 == 2;
                if !woman {
                    t.tract = t.tract.min(1.05);
                }
                Chorister {
                    singer: Singer::new(fs, t, seed ^ (k * 31 + 1)),
                    oct: if woman { 1.0 } else { 0.5 },
                    lag: rng.range(0.0, 0.05),
                    pending: None,
                    lost: false,
                }
            })
            .collect();
        Self {
            fs,
            score: Score::new(drinking_song(), fs, SONG_BEAT_S, start_s / SONG_BEAT_S),
            tonic: 392.0,
            voices,
            n: 4,
            drunk: 0.5,
            table: modes(
                fs,
                95.0,
                &[(1.0, 0.12, 1.0), (2.2, 0.08, 0.5), (4.0, 0.05, 0.3)],
            ),
            rattle: Biquad::bandpass(fs, 2_600.0, 1.2),
            rattle_env: 0.0,
            rng,
            fade: 1.0,
            ending: false,
            strain: u64::MAX,
        }
    }

    fn begin(&mut self, i: usize, n: Note) {
        let fs = self.fs;
        let drunk = self.drunk;
        let strain = (self.score.beat / 16.0).floor() as u64;
        let new_strain = strain != self.strain;
        self.strain = strain;
        let word = syllable(SONG_WORDS[i % SONG_WORDS.len()]);
        for (k, v) in self.voices.iter_mut().enumerate() {
            if k >= self.n {
                v.singer.hush();
                v.pending = None;
                continue;
            }
            if new_strain {
                // The drunk lose the words now and then, and come back next strain.
                v.lost = k > 0 && self.rng.chance(0.15 * drunk);
            }
            match n.degree {
                Some(d) if !v.lost => {
                    let err = self.rng.range(-1.0, 1.0) * (0.12 + 0.6 * drunk);
                    let hz =
                        self.tonic * self.score.tune.mode.ratio(d) * v.oct * 2f32.powf(err / 12.0);
                    let scoop = if self.rng.chance(0.15 + 0.45 * drunk) {
                        self.rng.range(0.5, 2.0)
                    } else {
                        0.0
                    };
                    let late = v.lag + self.rng.range(0.0, 0.02 + 0.09 * drunk);
                    v.pending = Some(((late * fs) as u32, hz, word, scoop));
                }
                _ => {
                    v.singer.hush();
                    v.pending = None;
                }
            }
        }
        // A whoop at a verse's end.
        if n.cadence && self.rng.chance(0.4) {
            let k = (self.rng.next_u32() as usize) % self.n.max(1);
            if let Some(v) = self.voices.get_mut(k) {
                let hz = self.tonic * v.oct * 2.0 * self.rng.range(0.9, 1.1);
                v.pending = Some(((0.5 * fs) as u32, hz, syllable("hey"), 3.0));
            }
        }
    }
}

impl Sound for TavernSong {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        for (i, o) in out.iter_mut().enumerate() {
            if self.ending {
                self.fade -= 1.0 / (1.2 * self.fs);
                if self.fade <= 0.0 {
                    return i;
                }
            }
            if let Some((k, n)) = self.score.advance() {
                self.begin(k, n);
            }
            if let Some(b) = self.score.on_beat() {
                // Fists on the table: hard on the bar's first beat.
                let f = if b.is_multiple_of(2) { 1.0 } else { 0.55 } * self.rng.range(0.7, 1.0);
                if self.rng.chance(0.85) {
                    for (r, w) in &mut self.table {
                        r.process(f * *w);
                    }
                    self.rattle_env = self.rattle_env.max(f * 0.5);
                }
            }
            let mut voices = 0.0;
            for v in &mut self.voices {
                if let Some((w, hz, syl, scoop)) = v.pending {
                    if w == 0 {
                        v.singer.sing(hz, syl, 0.95, scoop, false);
                        v.pending = None;
                    } else {
                        v.pending = Some((w - 1, hz, syl, scoop));
                    }
                }
                voices += v.singer.sample();
            }
            let mut table = 0.0;
            for (r, _) in &mut self.table {
                table += r.process(0.0);
            }
            let rattle = self.rattle.process(self.rng.white()) * self.rattle_env;
            self.rattle_env *= 1.0 - 1.0 / (0.05 * self.fs);
            *o = (voices * 1.05 / (self.n.max(1) as f32).sqrt() + table * 0.5 + rattle * 0.12)
                * self.fade;
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "singers" => self.n = (value.max(1.0) as usize).min(self.voices.len()),
            "drunk" => self.drunk = value.clamp(0.0, 1.0),
            "end" if value > 0.5 => self.ending = true,
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The hymn

/// A long-metre psalm tune in the manner of the Genevan and English psalters (eight syllables
/// a line, each line ending on a held note), written for this.
const HYMN_TUNE: [&str; 4] = [
    "G | B A G C | B A G . .",
    "B | D D C B | A G A . .",
    "B | C B A G | F, G A . .",
    "D | C B A G | A F, G . . -",
];

/// The words sung to it: William Kethe's "All people that on earth do dwell" (1561).
const HYMN_WORDS: [&str; 32] = [
    "al", "pi", "pel", "dat", "on", "erth", "du", "dwel", "sing", "tu", "de", "lord", "wi",
    "cheer", "ful", "voi", "him", "ser", "wi", "fear", "his", "prai", "forth", "tel", "kum", "yi",
    "be", "for", "him", "an", "re", "joi",
];

/// One beat of the hymn (a minim, as a congregation drags it), s.
pub const HYMN_BEAT_S: f64 = 0.72;

pub fn hymn_tune() -> Tune {
    Tune::new(&HYMN_TUNE, &[0, 1, 2, 3], 1.0, Mode::Major)
}

/// A congregation singing a hymn in unison, the men an octave under the women, untrained and
/// sober: a little apart in time and pitch, scooping now and then, breathing at the lines'
/// ends. Params: `singers` (count), `end` (fade out over a couple of seconds).
pub struct Hymn {
    fs: f32,
    score: Score,
    tonic: f32,
    voices: Vec<Chorister>,
    n: usize,
    rng: Noise,
    fade: f32,
    rise: f32,
    ending: bool,
}

impl Hymn {
    pub fn new(fs: f32, singers: usize, seed: u64) -> Self {
        let mut rng = Noise::new(seed | 1);
        let voices = (0..12)
            .map(|k| {
                let (mut t, woman) = Throat::of(seed.wrapping_add(k * 7_919 + 11));
                // Half and half, the women singing out a little less.
                let woman = if k % 2 == 0 {
                    woman || k % 4 == 0
                } else {
                    false
                };
                t.press = (t.press + if woman { 0.05 } else { 0.12 }).min(1.0);
                if !woman {
                    t.tract = t.tract.min(1.05);
                }
                Chorister {
                    singer: Singer::new(fs, t, seed ^ (k * 53 + 7)),
                    oct: if woman { 1.0 } else { 0.5 },
                    lag: rng.range(0.0, 0.07),
                    pending: None,
                    lost: false,
                }
            })
            .collect();
        Self {
            fs,
            score: Score::new(hymn_tune(), fs, HYMN_BEAT_S, 0.0),
            tonic: rng.range(330.0, 370.0),
            voices,
            n: singers.clamp(1, 12),
            rng,
            fade: 1.0,
            rise: 0.0,
            ending: false,
        }
    }

    fn begin(&mut self, i: usize, n: Note) {
        let fs = self.fs;
        let notes = self.score.tune.notes.len();
        // Syllables counted over the sung notes only.
        let sung = self.score.tune.notes[..i.min(notes)]
            .iter()
            .filter(|m| m.degree.is_some())
            .count();
        let word = syllable(HYMN_WORDS[sung % HYMN_WORDS.len()]);
        for (k, v) in self.voices.iter_mut().enumerate() {
            if k >= self.n {
                v.singer.hush();
                v.pending = None;
                continue;
            }
            match n.degree {
                Some(d) => {
                    let err = self.rng.range(-1.0, 1.0) * 0.18;
                    let hz =
                        self.tonic * self.score.tune.mode.ratio(d) * v.oct * 2f32.powf(err / 12.0);
                    let scoop = if self.rng.chance(0.2) {
                        self.rng.range(0.4, 1.5)
                    } else {
                        0.0
                    };
                    let late = v.lag + self.rng.range(0.0, 0.04);
                    v.pending = Some(((late * fs) as u32, hz, word, scoop));
                }
                None => {
                    // A breath between the verses.
                    v.singer.hush();
                    v.pending = None;
                }
            }
        }
    }
}

impl Sound for Hymn {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        for (i, o) in out.iter_mut().enumerate() {
            if self.ending {
                self.fade -= 1.0 / (2.0 * self.fs);
                if self.fade <= 0.0 {
                    return i;
                }
            }
            self.rise = (self.rise + 1.0 / (0.6 * self.fs)).min(1.0);
            if let Some((k, n)) = self.score.advance() {
                self.begin(k, n);
            }
            let mut voices = 0.0;
            for v in &mut self.voices {
                if let Some((w, hz, syl, scoop)) = v.pending {
                    if w == 0 {
                        v.singer.sing(hz, syl, 0.8, scoop, false);
                        v.pending = None;
                    } else {
                        v.pending = Some((w - 1, hz, syl, scoop));
                    }
                }
                voices += v.singer.sample();
            }
            *o = voices * 1.1 / (self.n.max(1) as f32).sqrt() * self.fade * self.rise;
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "singers" => self.n = (value.max(1.0) as usize).min(self.voices.len()),
            "end" if value > 0.5 => self.ending = true,
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Shouts: the brawl's ring, the toast's answer

struct Shouter {
    singer: Singer,
    base: f32,
    next: f32,
    left: f32,
    bent: bool,
}

const SHOUTS: [&str; 7] = ["hey", "ho", "ha", "oh", "do", "eh", "hey"];

/// A ring of people shouting two fighters on. Params: `people` (count), `excite` (0..1),
/// `ooh` (1: a blow landed), `down` (1: one went down), `end`.
pub struct CheerCrowd {
    fs: f32,
    voices: Vec<Shouter>,
    n: usize,
    excite: f32,
    rng: Noise,
    fade: f32,
    ending: bool,
    /// After a knock-down: a roar, then more.
    roar: f32,
    /// A recorded crowd under the shouts (`fight_crowd`), louder as it heats up.
    crowd: Option<Bed>,
    scratch: Vec<f32>,
}

impl CheerCrowd {
    pub fn new(fs: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed | 1);
        let voices = (0..8)
            .map(|k| {
                let (mut t, woman) = Throat::of(seed.wrapping_add(k * 6151 + 3));
                t.press = (t.press + 0.35).min(1.0);
                let base = if woman {
                    rng.range(300.0, 400.0)
                } else {
                    rng.range(150.0, 230.0)
                };
                Shouter {
                    singer: Singer::new(fs, t, seed ^ (k * 77 + 9)),
                    base,
                    next: rng.range(0.0, 1.2),
                    left: 0.0,
                    bent: false,
                }
            })
            .collect();
        Self {
            fs,
            voices,
            n: 4,
            excite: 0.5,
            rng,
            fade: 1.0,
            ending: false,
            roar: 0.0,
            crowd: None,
            scratch: Vec::new(),
        }
    }

    /// With a recorded crowd under the shouts, which then stand back a little.
    pub(crate) fn with_crowd(mut self, takes: Held, seed: u64) -> Self {
        if !takes.is_empty() {
            self.crowd = Some(Bed::new(self.fs, takes, 0.8, seed ^ 0xC0D));
        }
        self
    }

    /// Most at once: an "ooh" falling, or (everyone) a roar.
    fn all(&mut self, roar: bool) {
        for v in self.voices.iter_mut().take(self.n) {
            if !roar && self.rng.chance(0.35) {
                continue;
            }
            let lag = self.rng.range(0.0, 0.08);
            let (syl, hz) = if roar {
                (Syllable(Onset::None, Vowel::O), v.base * 1.35)
            } else {
                (Syllable(Onset::None, Vowel::U), v.base * 1.25)
            };
            v.singer.sing(hz, syl, 0.9, 1.5, false);
            v.left = if roar { 0.9 } else { 0.7 } + lag;
            v.bent = false;
            // Counted from when this one is done.
            v.next = self.rng.range(0.1, 0.5);
        }
    }
}

impl Sound for CheerCrowd {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let dt = 1.0 / self.fs;
        let mut bed = std::mem::take(&mut self.scratch);
        bed.clear();
        bed.resize(out.len(), 0.0);
        let shouts = match &mut self.crowd {
            Some(c) => {
                let heat = (self.excite + self.roar).min(1.0);
                // A few watching murmur; a packed ring roars.
                let many = (self.n as f32 / 6.0).clamp(0.4, 1.0);
                c.fill(
                    &mut bed,
                    (CROWD_REST + (CROWD_HOT - CROWD_REST) * heat) * many,
                );
                0.55
            }
            None => 1.0,
        };
        for (i, o) in out.iter_mut().enumerate() {
            if self.ending {
                self.fade -= dt / 1.5;
                if self.fade <= 0.0 {
                    self.scratch = bed;
                    return i;
                }
            }
            self.roar = (self.roar - dt / 4.0).max(0.0);
            let excite = (self.excite + self.roar).min(1.0);
            let mut y = 0.0;
            for v in self.voices.iter_mut().take(self.n) {
                if v.left > 0.0 {
                    v.left -= dt;
                    if !v.bent && v.left < 0.15 {
                        // A shout falls away at its end.
                        v.bent = true;
                        v.singer.bend(v.base * 0.8);
                    }
                    if v.left <= 0.0 {
                        v.singer.hush();
                    }
                } else if !self.ending {
                    v.next -= dt;
                    if v.next <= 0.0 {
                        let w = SHOUTS[(self.rng.next_u32() as usize) % SHOUTS.len()];
                        let hz = v.base * (1.0 + 0.45 * excite) * self.rng.range(0.9, 1.2);
                        v.singer
                            .sing(hz, syllable(w), 0.6 + 0.4 * excite, 0.0, false);
                        v.left = self.rng.range(0.18, 0.45);
                        v.bent = false;
                        v.next = self.rng.range(0.2, 2.0 - 1.6 * excite);
                    }
                }
                y += v.singer.sample();
            }
            *o = (y * 1.3 / (self.n.max(1) as f32).sqrt() * shouts + bed[i]) * self.fade;
        }
        self.scratch = bed;
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "people" => self.n = (value.max(1.0) as usize).min(self.voices.len()),
            "excite" => self.excite = value.clamp(0.0, 1.0),
            "ooh" if value > 0.5 => self.all(false),
            "down" if value > 0.5 => {
                self.all(true);
                self.roar = 0.8;
            }
            "end" if value > 0.5 => self.ending = true,
            _ => {}
        }
    }
}

/// Cups knocked together and the room's "hey!". Mono, done when all is quiet.
pub struct Toast {
    foley: Foley,
    scratch: Vec<f32>,
    voices: Vec<(f32, Singer, f32, Syllable)>,
    t: f32,
    fs: f32,
    len: f32,
}

impl Toast {
    pub fn new(fs: f32, cups: usize, seed: u64) -> Self {
        Self::build(fs, cups, seed, None)
    }

    /// With recorded tankards and the room's "cheers!" where they have loaded.
    pub(crate) fn recorded(fs: f32, cups: usize, seed: u64, rec: &mut Rec) -> Self {
        Self::build(fs, cups, seed, Some(rec))
    }

    fn build(fs: f32, cups: usize, seed: u64, rec: Option<&mut Rec>) -> Self {
        let mut rng = Noise::new(seed | 1);
        let mut f = Foley::new(fs, Noise::new(seed ^ 0x70A5));
        let cups = cups.clamp(2, 8);
        // A bigger toast is a louder one.
        let more = (cups as f32 / 4.0).sqrt();
        let (clinked, cheered) = match rec {
            Some(rec) => {
                let c = rec.take(&mut f, "toast_clink", 0.05, CLINK_RMS * more, 1.4);
                let h = take_any(rec, &mut f, &["toast_cheer"], 0.5, CHEERS_RMS * more, 1.8);
                (c, h)
            }
            None => (false, false),
        };
        for k in 0..if clinked { 0 } else { cups / 2 + 1 } {
            let at = rng.range(0.0, 0.35) + k as f32 * 0.04;
            // Pewter rings, earthenware and wood knock.
            match rng.next_u32() % 3 {
                0 => {
                    let hz = rng.range(1_300.0, 2_100.0);
                    f.strike(
                        at,
                        0.0006,
                        0.5,
                        modes(
                            fs,
                            hz,
                            &[(1.0, 0.25, 1.0), (2.32, 0.15, 0.5), (4.1, 0.08, 0.3)],
                        ),
                    );
                }
                1 => {
                    let hz = rng.range(900.0, 1_500.0);
                    f.strike(
                        at,
                        0.0009,
                        0.5,
                        modes(fs, hz, &[(1.0, 0.06, 1.0), (2.7, 0.04, 0.5)]),
                    );
                }
                _ => {
                    let hz = rng.range(500.0, 800.0);
                    f.strike(
                        at,
                        0.0012,
                        0.6,
                        modes(fs, hz, &[(1.0, 0.04, 1.0), (2.4, 0.03, 0.4)]),
                    );
                }
            }
            let s = f.burst(at, 0.05, Biquad::bandpass(fs, 3_000.0, 0.8), 0.06, 0.05);
            s.grains = 0.2;
        }
        f.last(0.6);
        let voices = (0..if cheered { 0 } else { cups.min(6) })
            .map(|k| {
                let (t, woman) = Throat::of(seed.wrapping_add(k as u64 * 313 + 1));
                let hz = if woman {
                    rng.range(280.0, 360.0)
                } else {
                    rng.range(140.0, 200.0)
                };
                let syl = syllable(["hey", "hey", "ho", "ah"][k % 4]);
                (
                    0.55 + rng.range(0.0, 0.1),
                    Singer::new(fs, t, seed ^ (k as u64 + 11)),
                    hz,
                    syl,
                )
            })
            .collect();
        Self {
            foley: f,
            scratch: Vec::new(),
            len: if cheered { 2.4 } else { 1.6 },
            voices,
            t: 0.0,
            fs,
        }
    }
}

impl Sound for Toast {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = out.len();
        let mut f = std::mem::take(&mut self.scratch);
        f.clear();
        f.resize(n, 0.0);
        let got = self.foley.fill(&mut f);
        for v in f.iter_mut().skip(got) {
            *v = 0.0;
        }
        let dt = 1.0 / self.fs;
        let k = 1.0 / (self.voices.len().max(1) as f32).sqrt();
        for (i, o) in out.iter_mut().enumerate() {
            if self.t >= self.len {
                self.scratch = f;
                return i;
            }
            let mut y = f[i];
            for (at, s, hz, syl) in &mut self.voices {
                if self.t < *at && self.t + dt >= *at {
                    s.sing(*hz, *syl, 0.9, 1.0, false);
                }
                if self.t < *at + 0.35 && self.t + dt >= *at + 0.35 {
                    s.bend(*hz * 0.75);
                }
                if self.t < *at + 0.5 && self.t + dt >= *at + 0.5 {
                    s.hush();
                }
                y += s.sample() * k;
            }
            self.t += dt;
            *o = y;
        }
        self.scratch = f;
        n
    }
}

/// A fist: the swing (`landed` false) or the blow landing on a body with a grunt.
pub(crate) fn fist(fs: f32, landed: bool, seed: u64) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0xF157));
    if landed {
        let hz = rng.range(70.0, 110.0);
        f.strike(
            0.0,
            0.004,
            1.0,
            modes(
                fs,
                hz,
                &[(1.0, 0.08, 1.0), (2.3, 0.05, 0.5), (4.4, 0.03, 0.2)],
            ),
        );
        // Cloth and skin slapped.
        let s = f.burst(0.0, 0.06, Biquad::bandpass(fs, 1_400.0, 0.8), 0.35, 0.03);
        s.grains = 0.1;
        f.last(0.4);
    } else {
        f.whoosh(0.0, 0.2, 1_400.0, 500.0, 0.12);
        f.last(0.25);
    }
    f
}

/// A blow landing as recorded (`punch_body`, else the fight foley's `punch`), with the body's
/// own thud under it; the swing, and anything with no take loaded, as [`fist`].
pub(crate) fn fist_recorded(fs: f32, landed: bool, seed: u64, rec: &mut Rec) -> Foley {
    if !landed {
        return fist(fs, false, seed);
    }
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0xF158));
    if !take_any(rec, &mut f, &["punch_body", "punch"], 0.0, PUNCH_RMS, 0.5) {
        return fist(fs, true, seed);
    }
    let hz = rng.range(70.0, 110.0);
    f.strike(
        0.0,
        0.004,
        0.45,
        modes(fs, hz, &[(1.0, 0.08, 1.0), (2.3, 0.05, 0.5)]),
    );
    f.last(0.4);
    f
}

/// A body on the boards as recorded (`bodyfall_wood`, else `bodyfall`), and the stool it
/// knocks over; with no take loaded, as [`fall`].
pub(crate) fn fall_recorded(fs: f32, seed: u64, rec: &mut Rec) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0xFA12));
    if !take_any(
        rec,
        &mut f,
        &["bodyfall_wood", "bodyfall"],
        0.0,
        FALL_RMS,
        1.4,
    ) {
        return fall(fs, seed);
    }
    // The floor's weight under it.
    f.strike(
        0.1,
        0.01,
        0.5,
        modes(fs, 62.0, &[(1.0, 0.14, 1.0), (1.8, 0.1, 0.5)]),
    );
    if rng.chance(0.6) {
        for (at, force) in [(0.32, 0.5), (0.45, 0.3)] {
            f.strike(
                at,
                0.002,
                force,
                modes(
                    fs,
                    rng.range(300.0, 450.0),
                    &[(1.0, 0.08, 1.0), (2.6, 0.05, 0.5)],
                ),
            );
        }
    }
    f.last(0.9);
    f
}

/// A body falling flat on the floor: knees, then the rest, a stool knocked over.
pub(crate) fn fall(fs: f32, seed: u64) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0xFA11));
    f.strike(
        0.0,
        0.006,
        0.6,
        modes(fs, 85.0, &[(1.0, 0.1, 1.0), (2.1, 0.06, 0.4)]),
    );
    f.strike(
        0.14,
        0.01,
        1.0,
        modes(
            fs,
            62.0,
            &[(1.0, 0.14, 1.0), (1.8, 0.1, 0.5), (3.3, 0.05, 0.3)],
        ),
    );
    // Floorboards rattle.
    let s = f.burst(0.14, 0.2, Biquad::bandpass(fs, 900.0, 0.8), 0.25, 0.02);
    s.grains = 0.3;
    if rng.chance(0.6) {
        f.strike(
            0.3,
            0.002,
            0.5,
            modes(
                fs,
                rng.range(300.0, 450.0),
                &[(1.0, 0.08, 1.0), (2.6, 0.05, 0.5)],
            ),
        );
        f.strike(
            0.42,
            0.002,
            0.3,
            modes(
                fs,
                rng.range(300.0, 450.0),
                &[(1.0, 0.06, 1.0), (2.6, 0.04, 0.5)],
            ),
        );
    }
    f.last(0.9);
    f
}

/// A grunt (a blow taken).
pub struct Grunt {
    singer: Singer,
    t: f32,
    fs: f32,
    hz: f32,
}

impl Grunt {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self::with_look(fs, seed, None)
    }

    /// A grunt in the voice `look` (sex, age) calls for.
    pub fn with_look(fs: f32, seed: u64, look: Option<(f32, f32)>) -> Self {
        let (mut t, woman) = Throat::of_look(seed, look);
        t.press = 0.9;
        t.rough = (t.rough + 0.3).min(1.0);
        let hz = if woman { 260.0 } else { 120.0 } * Noise::new(seed | 1).range(0.9, 1.15);
        let mut singer = Singer::new(fs, t, seed);
        singer.sing(hz * 1.2, Syllable(Onset::H, Vowel::Uh), 0.8, 0.0, false);
        Self {
            singer,
            t: 0.0,
            fs,
            hz,
        }
    }
}

impl Sound for Grunt {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let dt = 1.0 / self.fs;
        for (i, o) in out.iter_mut().enumerate() {
            if self.t > 0.45 {
                return i;
            }
            if self.t < 0.1 && self.t + dt >= 0.1 {
                self.singer.bend(self.hz * 0.8);
            }
            if self.t < 0.2 && self.t + dt >= 0.2 {
                self.singer.hush();
            }
            self.t += dt;
            *o = self.singer.sample() * 0.7;
        }
        out.len()
    }
}

// ---------------------------------------------------------------------------------------------
// The system

/// What the townsfolk are doing, by their animation parameters.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Doing {
    pipe: bool,
    dance: bool,
    clap: bool,
    sing: bool,
    cheer: bool,
    brawl: bool,
    toast: bool,
    down: bool,
    drunk: f32,
}

impl Doing {
    fn of(p: &AnimationParams) -> Self {
        let on = |n: &str| p.values.get(n).is_some_and(|v| *v > 0.5);
        Self {
            pipe: on("pipe"),
            dance: on("dance"),
            clap: on("clap"),
            sing: on("sing"),
            cheer: on("cheer"),
            brawl: on("brawl"),
            toast: on("toast"),
            down: on("knocked_down"),
            drunk: p.values.get("drunk").copied().unwrap_or(0.0),
        }
    }

    fn any(&self) -> bool {
        self.pipe
            || self.dance
            || self.clap
            || self.sing
            || self.cheer
            || self.brawl
            || self.toast
            || self.down
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Green,
    Song,
    Ring,
}

/// A group making a sound together, matched from tick to tick by where it is.
struct Group {
    kind: Kind,
    at: DVec3,
    since: f64,
    seen: f64,
    band: Band,
    tune: usize,
    seed: u64,
    voice: Option<VoiceId>,
    count: usize,
    drunk: f32,
    excite: f32,
}

#[derive(Default)]
pub(crate) struct MerryState {
    was: HashMap<Entity, Doing>,
    groups: Vec<Group>,
    /// Story words not yet matched to a group: (kind, time).
    starts: Vec<(Kind, f64)>,
    toasts: Vec<(DVec3, f64)>,
    /// Dances told over (`dance_ends`), not yet clapped: when.
    ends: Vec<f64>,
    /// Dances lately gone quiet: where, how many danced, when.
    gone_greens: Vec<(DVec3, usize, f64)>,
    /// The applause's cheers, and when they die down.
    applause: Vec<(VoiceId, f64)>,
    /// When a ring last "ooh"ed as recorded (they come no closer than [`OOH_GAP_S`]).
    last_ooh: f64,
    played: u64,
}

/// The least time between two recorded "ooh"s, s.
const OOH_GAP_S: f64 = 1.6;

/// A dance's end: the dancers and the ring clapping, quick and ragged, dying away; a recorded
/// small crowd clapping (`small_applause`) where one has loaded, with a few hands near by.
pub(crate) fn applause_recorded(fs: f32, people: usize, seed: u64, rec: &mut Rec) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x434c_4150));
    let more = (people as f32 / 8.0).clamp(0.6, 1.5).sqrt();
    let recorded = rec.take(&mut f, "small_applause", 0.0, APPLAUSE_RMS * more, 3.5);
    let hands = if recorded { 3 } else { people.clamp(3, 16) };
    for _ in 0..hands {
        // Each pair of hands its own pitch and pace, starting together, stopping in turn.
        let hz = rng.range(1_100.0, 2_600.0);
        let rate = rng.range(3.5, 5.5);
        let until = rng.range(1.4, 2.8);
        let mut at = rng.range(0.0, 0.15);
        while at < until {
            let fade = 1.0 - 0.6 * at / until;
            f.burst(
                at,
                rng.range(0.008, 0.014),
                Biquad::bandpass(fs, hz * rng.range(0.9, 1.1), 1.1),
                1.4 * fade,
                0.05,
            );
            at += rng.range(0.85, 1.15) / rate;
        }
    }
    f.last(3.0);
    f
}

/// Groups of nearby points (single linkage within `r`).
fn clusters(points: &[DVec3], r: f64) -> Vec<Vec<usize>> {
    let mut seen = vec![false; points.len()];
    let mut out = Vec::new();
    for s in 0..points.len() {
        if seen[s] {
            continue;
        }
        seen[s] = true;
        let mut group = vec![s];
        let mut k = 0;
        while k < group.len() {
            let p = points[group[k]];
            for (j, q) in points.iter().enumerate() {
                if !seen[j] && p.distance(*q) < r {
                    seen[j] = true;
                    group.push(j);
                }
            }
            k += 1;
        }
        out.push(group);
    }
    out
}

fn centroid(points: &[DVec3], idx: &[usize]) -> DVec3 {
    idx.iter().map(|&i| points[i]).sum::<DVec3>() / idx.len().max(1) as f64
}

/// The dance's music, the inn's songs and toasts, the brawl's ring and fists.
#[allow(clippy::too_many_arguments)]
pub(crate) fn merry_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    bodies: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    looks: crate::speech::Looks,
    mut stories: MessageReader<StoryEvent>,
    mut triggers: MessageReader<AnimationTrigger>,
    mut cues: MessageWriter<AudioCue>,
    mut live: ResMut<crate::music::LiveMusic>,
    mut recordings: ResMut<Recordings>,
    mut state: Local<MerryState>,
) {
    let now = time.elapsed_secs_f64();
    let enabled = audio.is_running() && settings.merry;
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    let state = &mut *state;
    state.played += 1;
    let mut rec = Rec {
        recordings: &mut recordings,
        wait: audio.is_offline(),
        rng: Noise::new(0x4d45_5252 ^ state.played.wrapping_mul(0x9e37_79b9_7f4a_7c15)),
    };
    for s in stories.read() {
        match s.kind.as_str() {
            "dance" => state.starts.push((Kind::Green, now)),
            "song" => state.starts.push((Kind::Song, now)),
            "brawl" => state.starts.push((Kind::Ring, now)),
            "dance_ends" => state.ends.push(now),
            _ => {}
        }
    }
    state.starts.retain(|s| now - s.1 < 20.0);
    let triggers: Vec<(Entity, bool)> = triggers
        .read()
        .filter_map(|t| match t.name.as_str() {
            "punch" => Some((t.entity, false)),
            "flinch" => Some((t.entity, true)),
            _ => None,
        })
        .collect();

    // Who is doing what, and what just began.
    let mut green_pts = Vec::new();
    let mut pipers: Vec<(DVec3, u64)> = Vec::new();
    let mut clappers = Vec::new();
    let mut dancers = Vec::new();
    let mut singers: Vec<(DVec3, f32)> = Vec::new();
    let mut ring_pts = Vec::new();
    let mut cheerers = Vec::new();
    let mut downs = Vec::new();
    let mut now_doing: HashMap<Entity, Doing> = HashMap::new();
    for (e, p, t) in &bodies {
        let d = Doing::of(p);
        if !d.any() && !state.was.contains_key(&e) {
            continue;
        }
        let was = state.was.get(&e).copied().unwrap_or_default();
        let at = t.translation();
        if d.pipe {
            pipers.push((at, e.to_bits()));
            green_pts.push(at);
        }
        if d.dance {
            dancers.push(at);
            green_pts.push(at);
        }
        if d.clap {
            clappers.push(at);
            green_pts.push(at);
        }
        if d.sing {
            singers.push((at, d.drunk));
        }
        if d.cheer || d.brawl {
            ring_pts.push(at);
            if d.cheer {
                cheerers.push(at);
            }
        }
        if d.toast && !was.toast {
            state.toasts.push((at, now));
        }
        if d.down && !was.down {
            downs.push(at);
        }
        if d.any() {
            now_doing.insert(e, d);
        }
    }
    state.was = now_doing;

    // Groups this tick: (kind, centre, count, band, seed, drunk).
    let mut found: Vec<(Kind, DVec3, usize, Band, u64, f32)> = Vec::new();
    for c in clusters(&green_pts, 22.0) {
        let pts: Vec<DVec3> = c.iter().map(|&i| green_pts[i]).collect();
        let piper = pipers
            .iter()
            .find(|(p, _)| pts.iter().any(|q| q.distance(*p) < 1e-3));
        let n_clap = clappers
            .iter()
            .filter(|p| pts.iter().any(|q| q.distance(**p) < 1e-3))
            .count();
        let n_dance = dancers
            .iter()
            .filter(|p| pts.iter().any(|q| q.distance(**p) < 1e-3))
            .count();
        if n_dance == 0 && piper.is_none() {
            continue;
        }
        let (at, band, seed) = match piper {
            Some((p, s)) => (*p + DVec3::Y * 1.5, Band::of_piper(*s), *s),
            None => (centroid(&green_pts, &c) + DVec3::Y * 1.5, Band::Carole, 0),
        };
        found.push((Kind::Green, at, n_clap * 1000 + n_dance, band, seed, 0.0));
    }
    let song_pts: Vec<DVec3> = singers.iter().map(|s| s.0).collect();
    for c in clusters(&song_pts, 10.0) {
        let drunk = c.iter().map(|&i| singers[i].1).sum::<f32>() / c.len() as f32;
        found.push((
            Kind::Song,
            centroid(&song_pts, &c) + DVec3::Y * 1.4,
            c.len(),
            Band::Carole,
            0,
            drunk,
        ));
    }
    for c in clusters(&ring_pts, 8.0) {
        let pts: Vec<DVec3> = c.iter().map(|&i| ring_pts[i]).collect();
        let n = cheerers
            .iter()
            .filter(|p| pts.iter().any(|q| q.distance(**p) < 1e-3))
            .count();
        if n == 0 {
            continue;
        }
        found.push((
            Kind::Ring,
            centroid(&ring_pts, &c) + DVec3::Y * 1.5,
            n,
            Band::Carole,
            0,
            0.0,
        ));
    }

    // Match them to the groups already sounding.
    for (kind, at, count, band, seed, drunk) in found {
        let k = state
            .groups
            .iter()
            .position(|g| g.kind == kind && g.at.distance(at) < 18.0);
        match k {
            Some(k) => {
                let g = &mut state.groups[k];
                g.at = at;
                g.seen = now;
                g.count = count;
                g.drunk = drunk;
                if kind == Kind::Green && g.band != band {
                    // A piper came (or went): the music starts afresh, on the same beat.
                    if let Some(id) = g.voice.take() {
                        audio.stop(id, 0.5);
                    }
                    g.band = band;
                    g.seed = seed;
                }
            }
            None => {
                let since = state
                    .starts
                    .iter()
                    .position(|s| s.0 == kind)
                    .map(|i| state.starts.remove(i).1)
                    .unwrap_or(now);
                let seed = if seed == 0 { audio.next_seed() } else { seed };
                state.groups.push(Group {
                    kind,
                    at,
                    since,
                    seen: now,
                    band,
                    tune: (seed >> 7) as usize % BRANLES.len(),
                    seed,
                    voice: None,
                    count,
                    drunk,
                    excite: 0.45,
                });
            }
        }
    }

    // Blows landing and fists swinging in a ring; knock-downs.
    for (e, landed) in &triggers {
        // Only fists in a brawl (fights with weapons are the combat sounds').
        let Ok((_, p, t)) = bodies.get(*e) else {
            continue;
        };
        if !Doing::of(p).brawl {
            continue;
        }
        let at = t.translation() + DVec3::Y * 1.3;
        if *landed
            && let Some(g) = state
                .groups
                .iter_mut()
                .find(|g| g.kind == Kind::Ring && g.at.distance(at) < 10.0)
        {
            g.excite = (g.excite + 0.15).min(1.0);
            if let Some(id) = g.voice {
                audio.set_param(id, "ooh", 1.0);
                // The ring winces as one, now and then.
                if now - state.last_ooh > OOH_GAP_S && rec.rng.chance(0.7) {
                    let mut f = Foley::new(fs, Noise::new(audio.next_seed()));
                    let heat = 0.7 + 0.5 * g.excite;
                    if take_any(
                        &mut rec,
                        &mut f,
                        &["fight_ooh", "crowd_ooh"],
                        0.05,
                        OOH_RMS * heat,
                        2.0,
                    ) {
                        state.last_ooh = now;
                        audio.play(f, PlayOptions::at(g.at).range(3.0, RING_M).reverb(0.45));
                    }
                }
            }
        }
        if enabled && at.distance(listener) < NEAR_M as f64 {
            let seed = audio.next_seed();
            audio.play(
                fist_recorded(fs, *landed, seed, &mut rec),
                PlayOptions::at(at).range(1.0, NEAR_M).reverb(0.4),
            );
            if *landed {
                let seed = audio.next_seed();
                audio.play(
                    Grunt::with_look(fs, e.to_bits() ^ seed, crate::speech::look_of(&looks, *e)),
                    PlayOptions::at(at + DVec3::Y * 0.3)
                        .range(1.0, NEAR_M)
                        .reverb(0.4),
                );
            }
        }
    }
    for at in downs {
        if let Some(g) = state
            .groups
            .iter_mut()
            .find(|g| g.kind == Kind::Ring && g.at.distance(at) < 10.0)
        {
            g.excite = 1.0;
            if let Some(id) = g.voice {
                audio.set_param(id, "down", 1.0);
                let mut f = Foley::new(fs, Noise::new(audio.next_seed()));
                if take_any(
                    &mut rec,
                    &mut f,
                    &["fight_roar", "crowd_cheer"],
                    0.1,
                    ROAR_RMS,
                    3.5,
                ) {
                    audio.play(f, PlayOptions::at(g.at).range(3.0, RING_M).reverb(0.45));
                }
            }
        }
        if enabled && at.distance(listener) < NEAR_M as f64 {
            let seed = audio.next_seed();
            let id = audio.play(
                fall_recorded(fs, seed, &mut rec),
                PlayOptions::at(at).range(1.0, NEAR_M).reverb(0.4),
            );
            if !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(at),
                    name: "merry.fall".into(),
                    loudness: 0.6,
                });
            }
        }
    }

    // Toasts: cups raised together within half a second are one toast.
    let ready: Vec<(DVec3, f64)> = state
        .toasts
        .iter()
        .copied()
        .filter(|t| now - t.1 >= 0.4)
        .collect();
    if !ready.is_empty() {
        state.toasts.retain(|t| now - t.1 < 0.4);
        let pts: Vec<DVec3> = ready.iter().map(|t| t.0).collect();
        for c in clusters(&pts, 8.0) {
            let at = centroid(&pts, &c) + DVec3::Y * 1.3;
            if enabled && at.distance(listener) < NEAR_M as f64 {
                let seed = audio.next_seed();
                let id = audio.play(
                    Toast::recorded(fs, c.len().max(2), seed, &mut rec),
                    PlayOptions::at(at).range(1.5, NEAR_M).reverb(0.45),
                );
                if !id.is_none() {
                    cues.write(AudioCue {
                        voice: id,
                        position: Some(at),
                        name: "merry.toast".into(),
                        loudness: 0.4,
                    });
                }
            }
        }
    }

    // Groups gone quiet end; the nearest few of each kind are heard.
    let mut heard: Vec<(usize, f64)> = Vec::new();
    for (k, g) in state.groups.iter().enumerate() {
        let d = g.at.distance(listener);
        let reach = match g.kind {
            Kind::Green => g.band.reach_m(),
            Kind::Song => SONG_M,
            Kind::Ring => RING_M,
        } as f64;
        if enabled && now - g.seen < 0.8 && d < reach {
            heard.push((k, d));
        }
    }
    heard.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut keep = vec![false; state.groups.len()];
    let mut per = [0usize; 3];
    for (k, _) in heard {
        let kind = state.groups[k].kind;
        let i = kind as usize;
        let most = match kind {
            Kind::Green => MOST_GREENS,
            Kind::Song => MOST_SONGS,
            Kind::Ring => MOST_RINGS,
        };
        if per[i] < most {
            per[i] += 1;
            keep[k] = true;
        }
    }
    for (k, g) in state.groups.iter_mut().enumerate() {
        // Excitement settles between blows.
        g.excite = (g.excite - 0.04 * time.delta_secs()).max(0.35);
        match (keep[k], g.voice) {
            (false, Some(id)) => {
                audio.set_param(id, "end", 1.0);
                g.voice = None;
            }
            (true, Some(id)) if !audio.is_playing(id) => g.voice = None,
            (true, Some(id)) => {
                audio.set_position(id, g.at, Vec3::ZERO);
                match g.kind {
                    Kind::Green => {
                        audio.set_param(id, "clappers", (g.count / 1000) as f32);
                        audio.set_param(id, "dancers", (g.count % 1000) as f32);
                    }
                    Kind::Song => {
                        audio.set_param(id, "singers", g.count as f32);
                        audio.set_param(id, "drunk", g.drunk);
                    }
                    Kind::Ring => {
                        audio.set_param(id, "people", g.count as f32);
                        audio.set_param(id, "excite", g.excite);
                    }
                }
            }
            _ => {}
        }
        if keep[k] && g.voice.is_none() {
            let into = now - g.since;
            let (sound, near, far, reverb, name): (Box<dyn Sound>, f32, f32, f32, &str) =
                match g.kind {
                    Kind::Green => {
                        let mut m = GreenMusic::new(fs, g.band, branle(g.tune), into, g.seed);
                        m.set_param("clappers", (g.count / 1000) as f32);
                        m.set_param("dancers", (g.count % 1000) as f32);
                        (
                            Box::new(m),
                            if g.band == Band::Carole { 3.0 } else { 6.0 },
                            g.band.reach_m(),
                            0.15,
                            "merry.dance",
                        )
                    }
                    Kind::Song => {
                        let mut s = TavernSong::new(fs, into, g.seed);
                        s.set_param("singers", g.count as f32);
                        s.set_param("drunk", g.drunk);
                        (Box::new(s), 3.0, SONG_M, 0.5, "merry.song")
                    }
                    Kind::Ring => {
                        let crowd = Held::gather(rec.recordings, rec.wait, "fight_crowd");
                        let mut c = CheerCrowd::new(fs, g.seed).with_crowd(crowd, g.seed);
                        c.set_param("people", g.count as f32);
                        c.set_param("excite", g.excite);
                        (Box::new(c), 3.0, RING_M, 0.45, "merry.ring")
                    }
                };
            let id = audio.play_boxed(
                sound,
                PlayOptions::at(g.at)
                    .range(near, far)
                    .reverb(reverb)
                    .fade_in(0.3),
            );
            if !id.is_none() {
                g.voice = Some(id);
                cues.write(AudioCue {
                    voice: id,
                    position: Some(g.at),
                    name: name.into(),
                    loudness: 0.6,
                });
            }
        }
    }
    let mut gone_greens = Vec::new();
    state.groups.retain(|g| {
        let gone = now - g.seen > 1.2;
        if gone && let Some(id) = g.voice {
            audio.set_param(id, "end", 1.0);
        }
        if gone && g.kind == Kind::Green {
            gone_greens.push((g.at, g.count % 1000, now));
        }
        !gone
    });
    state.gone_greens.extend(gone_greens);
    state.gone_greens.retain(|g| now - g.2 < 4.0);
    // A dance over: the green that went quiet about then, else the nearest still dancing (the
    // ring's last few still about it), else (after a while) none.
    let mut clap: Vec<(DVec3, usize)> = Vec::new();
    let ends = std::mem::take(&mut state.ends);
    for end in ends {
        let near = |p: &DVec3| p.distance(listener);
        let gone = state
            .gone_greens
            .iter()
            .enumerate()
            .filter(|(_, g)| (g.2 - end).abs() < 3.0)
            .min_by(|a, b| near(&a.1.0).total_cmp(&near(&b.1.0)))
            .map(|(k, g)| (k, g.0, g.1));
        if let Some((k, at, n)) = gone {
            state.gone_greens.remove(k);
            clap.push((at, n));
        } else if now - end > 3.0 {
            if let Some(g) = state
                .groups
                .iter()
                .filter(|g| g.kind == Kind::Green)
                .min_by(|a, b| near(&a.at).total_cmp(&near(&b.at)))
            {
                clap.push((g.at, g.count % 1000));
            }
        } else {
            state.ends.push(end);
        }
    }
    for (at, n) in clap {
        if !enabled || at.distance(listener) > CLAP_M {
            continue;
        }
        let seed = audio.next_seed();
        let people = n.max(6);
        let id = audio.play_boxed(
            Box::new(applause_recorded(fs, people, seed, &mut rec)),
            PlayOptions::at(at)
                .range(3.0, CLAP_M as f32)
                .gain_db(4.0)
                .reverb(0.2),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: "merry.applause".into(),
                loudness: 0.4,
            });
        }
        let mut c = CheerCrowd::new(fs, seed ^ 0xC1A9);
        c.set_param("people", people as f32);
        c.set_param("excite", 0.6);
        let id = audio.play_boxed(
            Box::new(c),
            PlayOptions::at(at).range(3.0, CLAP_M as f32).gain_db(-4.0),
        );
        if !id.is_none() {
            state.applause.push((id, now + 1.6));
        }
    }
    state.applause.retain(|(id, until)| {
        let going = now < *until;
        if !going {
            audio.set_param(*id, "end", 1.0);
        }
        going
    });
    // Music played here and heard: the score makes way for it.
    if state.groups.iter().any(|g| {
        matches!(g.kind, Kind::Green | Kind::Song)
            && g.voice.is_some()
            && g.at.distance(listener) < LIVE_MUSIC_M
    }) {
        live.heard = time.real_elapsed_secs_f64();
    }
}

/// A dance's applause heard within this, meters.
const CLAP_M: f64 = 60.0;

/// Within this of a dance's band or a singing room the score falls silent, meters.
const LIVE_MUSIC_M: f64 = 50.0;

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
    fn tunes_fill_whole_bars() {
        for k in 0..BRANLES.len() {
            let t = branle(k);
            // A A B B of sixteen beats each.
            assert!((t.beats - 64.0).abs() < 1e-9, "branle {k}: {}", t.beats);
            assert!((t.strain - 16.0).abs() < 1e-9);
        }
        let s = drinking_song();
        assert!((s.beats - 32.0).abs() < 1e-6, "song {}", s.beats);
        // Just ratios: the fifth is 3:2, the octave 2:1, below the tonic halves.
        assert!((Mode::Major.ratio(4) - 1.5).abs() < 1e-6);
        assert!((Mode::Major.ratio(7) - 2.0).abs() < 1e-6);
        assert!((Mode::Mixolydian.ratio(-1) - 7.0 / 8.0).abs() < 1e-6);
    }

    #[test]
    fn every_band_plays_and_ends_when_told() {
        for band in [Band::Bagpipe, Band::PipeAndTabor, Band::Carole] {
            let mut m = GreenMusic::new(FS, band, branle(0), 0.0, 9);
            m.set_param("clappers", 6.0);
            m.set_param("dancers", 8.0);
            let x = render(&mut m, 4.0);
            assert_eq!(x.len(), (4.0 * FS) as usize);
            let r = rms(&x);
            assert!(r > 0.02 && r < 0.5, "{band:?} rms {r}");
            assert!(x.iter().all(|v| v.is_finite() && v.abs() < 1.5));
            m.set_param("end", 1.0);
            let y = render(&mut m, 3.0);
            assert!(
                y.len() < (2.0 * FS) as usize,
                "{band:?} ended after {}",
                y.len()
            );
        }
    }

    #[test]
    fn claps_land_on_the_beat() {
        // Claps alone: energy in the first 40 ms after each beat, quiet in between.
        let mut m = GreenMusic::new(FS, Band::Carole, branle(1), 0.0, 3);
        m.carole = None;
        m.set_param("clappers", 8.0);
        let x = render(&mut m, 4.0);
        let beat = (BEAT_S as f32 * FS) as usize;
        let (mut on, mut off) = (0.0, 0.0);
        for b in 1..7 {
            let s = b * beat;
            on += rms(&x[s..s + (0.04 * FS) as usize]);
            off += rms(&x[s + (0.2 * FS) as usize..s + (0.4 * FS) as usize]);
        }
        assert!(on > off * 8.0, "on {on} off {off}");
    }

    #[test]
    fn the_song_is_sung_and_a_crowd_cheers() {
        let mut s = TavernSong::new(FS, 0.0, 5);
        s.set_param("singers", 5.0);
        s.set_param("drunk", 0.7);
        let x = render(&mut s, 6.0);
        let r = rms(&x);
        assert!(r > 0.02 && r < 0.5, "song rms {r}");
        let mut c = CheerCrowd::new(FS, 4);
        c.set_param("people", 6.0);
        c.set_param("excite", 0.8);
        let quiet = rms(&render(&mut c, 3.0));
        c.set_param("down", 1.0);
        let roar = rms(&render(&mut c, 1.0));
        assert!(roar > quiet, "roar {roar} vs {quiet}");
        let t = render(&mut Toast::new(FS, 5, 2), 3.0);
        assert!(t.len() < (2.0 * FS) as usize && rms(&t) > 0.005);
    }

    #[test]
    fn the_room_has_its_recordings() {
        for species in [
            "toast_clink",
            "toast_cheer",
            "fight_crowd",
            "fight_ooh",
            "fight_roar",
            "punch_body",
            "bodyfall_wood",
            "small_applause",
        ] {
            let cuts: usize = takes()
                .iter()
                .filter(|t| t.species == species)
                .map(|t| t.cuts.len())
                .sum();
            assert!(cuts > 0, "{species}: no cuts");
        }
        // The crowd bed's takes outlast two of its crossfades, or the bed would drop them.
        for t in takes().iter().filter(|t| t.species == "fight_crowd") {
            for c in &t.cuts {
                assert!(
                    c.end - c.start > 2.0 * 0.8 + 0.5,
                    "{}: a short bed cut",
                    t.file
                );
            }
        }
    }

    #[test]
    fn with_nothing_loaded_the_room_is_synthesized() {
        let mut recordings = Recordings::default();
        let mut rec = Rec {
            recordings: &mut recordings,
            wait: false,
            rng: Noise::new(7),
        };
        // Recordings load in the background: the first toast is all synthesis.
        let t = render(&mut Toast::recorded(FS, 5, 2, &mut rec), 3.0);
        assert!(t.iter().any(|v| v.abs() > 0.01));
        let c = CheerCrowd::new(FS, 4).with_crowd(Held::default(), 4);
        assert!(c.crowd.is_none());
    }

    #[test]
    fn groups_cluster_by_distance() {
        let p = [
            DVec3::ZERO,
            DVec3::new(5.0, 0.0, 0.0),
            DVec3::new(9.0, 0.0, 0.0),
            DVec3::new(100.0, 0.0, 0.0),
        ];
        let c = clusters(&p, 6.0);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].len(), 3);
    }
}
