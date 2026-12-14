//! Street players at the market (NPC AI's `busker.rs`): a puppeteer in its striped booth, or a
//! juggler, plays to the ring of onlookers, bows to their clapping and passes the hat.
//!
//! * **The puppet show** (param `puppets`, the puppeteer inside the booth): Mr Punch's voice,
//!   the buzzing, squawking swazzle, chattering in sing-song phrases; every
//!   [`THWACK_EVERY_S`] he lunges at the other puppet and the slapstick cracks on its wooden
//!   head, then he crows; before it his stick knocks on the playboard. Every
//!   [`DUCK_EVERY_S`] the other ducks out of sight to a falling slide whistle and pops up again
//!   to a rising one. Heard at the booth's playboard, in time with the puppets the eye sees
//!   (NPC AI moves them on the game clock; these sounds are laid out on the same clock).
//! * **The juggling** (param `juggle`): the balls slap into the palms, one catch every
//!   [`BEAT_S`], hand to hand, as the cascade the eye sees.
//! * **The crowd**: the children laugh at the puppets (trigger `laugh`), the ring gasps
//!   "ooh" at the juggling (trigger `gasp`) and claps a little; at the bow it applauds (param
//!   `clap`, the onlookers round a player), more hands the bigger the ring.
//! * **The hat**: set down on the stones with a soft felt thump (trigger `lay_hat`); each coin
//!   tossed lands in it (story event `toss_coin`), dull on the felt at first, then clinking on
//!   the others; picked up (trigger `lift_hat`) with the takings chinking and tipped into the
//!   purse.
//!
//! As the market players of old Europe: the Punch and Judy booth with its swazzle and
//! slapstick and the children crowding in front, the juggler's cascade, and the hat.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::mixer::Sound;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// A show is heard within this, m (a market square's width).
pub const BUSK_M: f64 = 45.0;
/// At most this many shows heard at once (the nearest).
const MOST_SHOWS: usize = 2;
/// Punch lunges at the other puppet every this long, s: Animation's 10 s puppet loop
/// (`puppet_hand`) thwacks at 3.35 s and 8.35 s; the show's time here runs 3 s behind it.
pub const THWACK_EVERY_S: f64 = 5.0;
/// The lunge's height, when the stick lands, s into each [`THWACK_EVERY_S`].
const THWACK_AT_S: f64 = 0.35;
/// The other puppet ducks out of sight once a loop (Animation's: down at 5.4 s, up by 7.2 s).
pub const DUCK_EVERY_S: f64 = 10.0;
/// It goes down at this, s into each [`DUCK_EVERY_S`], and is back up [`DUCK_S`] later.
const DUCK_AT_S: f64 = 2.4;
const DUCK_S: f64 = 1.8;
/// One catch every this long, s (Animation's `JUGGLE_BEAT`).
pub const BEAT_S: f64 = 0.23;
/// The juggler's cascade clock (Animation's, in beats; it wraps every [`CASCADE_BEATS`]).
pub const JUGGLE_CLOCK: &str = "juggle_clock";
const CASCADE_BEATS: u32 = 6;
/// The puppets' loop clock (Animation's, s into its 10 s loop), and how far behind it the
/// show's time here runs.
pub const PUPPETS_CLOCK: &str = "puppets_clock";
const PUPPETS_LAG_S: f64 = 3.0;
/// The juggling is laid out this many catches at a time.
const CATCHES: f64 = 20.0;
/// Each stretch of a show is laid out this long before it is heard, s.
const LEAD_S: f64 = 0.3;
/// The playboard's height over the booth's foot, m (NPC AI's puppets at 1.86).
const PLAYBOARD_H: f64 = 1.9;
/// The juggler's hands, m over its feet.
const HANDS_H: f64 = 1.15;
/// A booth or a hat this near its player is its own, m.
const OWN_M: f64 = 4.0;
/// Clappers this near a player are its crowd, m (NPC AI's ring is within about 6).
const RING_M: f64 = 12.0;
/// A player is known as one this long after it last played or was told of, s.
const KNOWN_S: f64 = 300.0;
/// The show's gain, dB.
const SHOW_DB: f32 = 2.0;

/// Recorded takes: `juggle_catch`, `swazzle`, `slapstick`, `coin_hat`, `applause`,
/// `kids_laugh`, `crowd_ooh`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/buskers.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/buskers.json: {e}");
                Vec::new()
            })
    })
}

fn foley(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> (Foley, Rec<'_>, Noise) {
    (
        Foley::new(fs, Noise::new(seed ^ 0x4255_534b)),
        Rec {
            recordings,
            wait,
            rng: Noise::new(seed ^ 0x5055_4e43),
        },
        Noise::new(seed | 1),
    )
}

/// What a player plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Puppets,
    Juggling,
}

impl Act {
    /// What someone is playing, from NPC AI's params.
    pub fn of(p: &AnimationParams) -> Option<Self> {
        if p.get("puppets") > 0.5 {
            Some(Self::Puppets)
        } else if p.get("juggle") > 0.5 {
            Some(Self::Juggling)
        } else {
            None
        }
    }

    /// How long a stretch of the show is laid out at once, s.
    fn stretch_s(self) -> f64 {
        match self {
            Self::Puppets => THWACK_EVERY_S,
            Self::Juggling => BEAT_S * CATCHES,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The swazzle and the slide whistle.

/// One sung syllable or whistled slide.
#[derive(Debug, Clone, Copy)]
struct Note {
    at: u32,
    len: u32,
    f0: f32,
    f1: f32,
    amp: f32,
    /// The vowel's first formant, Hz (the swazzle only).
    vowel: f32,
    whistle: bool,
}

/// A puppet's voice: the swazzle's buzzing reed through the showman's mouth (a pulse wave
/// with a rasp, through two formants), and the slide whistle (a breathy sine). One note at a
/// time; notes are laid out in order.
pub struct Reed {
    fs: f32,
    t: u32,
    notes: Vec<Note>,
    k: usize,
    phase: f32,
    sub: f32,
    vib: f32,
    f1: Biquad,
    f2: Biquad,
    air: Biquad,
    tone: Biquad,
    rng: Noise,
}

impl Reed {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            t: 0,
            notes: Vec::new(),
            k: 0,
            phase: 0.0,
            sub: 0.0,
            vib: 0.0,
            f1: Biquad::bandpass(fs, 900.0, 2.2),
            f2: Biquad::bandpass(fs, 2_600.0, 3.0),
            air: Biquad::highpass(fs, 3_000.0, 0.7),
            tone: Biquad::lowpass(fs, 6_500.0, 0.7),
            rng: Noise::new(seed | 1),
        }
    }

    fn s(&self, secs: f32) -> u32 {
        (secs.max(0.0) * self.fs) as u32
    }

    /// The end of the last note, s.
    pub fn end_s(&self) -> f32 {
        self.notes
            .iter()
            .map(|n| (n.at + n.len) as f32 / self.fs)
            .fold(0.0, f32::max)
    }

    fn push(&mut self, n: Note) {
        let k = self.notes.partition_point(|m| m.at <= n.at);
        self.notes.insert(k, n);
    }

    /// A swazzle syllable from `at` for `len` s, gliding `f0` to `f1` Hz.
    pub fn squawk(&mut self, at: f32, len: f32, f0: f32, f1: f32, amp: f32, vowel: f32) {
        let n = Note {
            at: self.s(at),
            len: self.s(len).max(1),
            f0,
            f1,
            amp,
            vowel,
            whistle: false,
        };
        self.push(n);
    }

    /// A slide whistle from `at` for `len` s, `f0` to `f1` Hz.
    pub fn slide(&mut self, at: f32, len: f32, f0: f32, f1: f32, amp: f32) {
        let n = Note {
            at: self.s(at),
            len: self.s(len).max(1),
            f0,
            f1,
            amp,
            vowel: 0.0,
            whistle: true,
        };
        self.push(n);
    }

    fn sample(&mut self) -> f32 {
        let t = self.t;
        self.t += 1;
        while self.k < self.notes.len() && self.notes[self.k].at + self.notes[self.k].len <= t {
            self.k += 1;
        }
        let Some(&n) = self.notes.get(self.k) else {
            return 0.0;
        };
        if t < n.at {
            return 0.0;
        }
        let i = t - n.at;
        if i == 0 && !n.whistle {
            self.f1 = Biquad::bandpass(self.fs, n.vowel, 2.2);
        }
        let s = i as f32 / n.len as f32;
        let fs = self.fs;
        // Up quick, down a touch slower, as a syllable is spoken.
        let edge = |x: f32, w: f32| (x / w).min(1.0);
        let env = edge(i as f32 / fs, 0.018) * edge((n.len - i) as f32 / fs, 0.045);
        let glide = s * s * (3.0 - 2.0 * s);
        self.vib += 2.0 * std::f32::consts::PI * 6.5 / fs;
        let wob = 1.0 + if n.whistle { 0.012 } else { 0.03 } * self.vib.sin();
        let hz = (n.f0 + (n.f1 - n.f0) * glide) * wob;
        self.phase = (self.phase + hz / fs).fract();
        if n.whistle {
            let breath = self.air.process(self.rng.white()) * 0.05;
            let x = (2.0 * std::f32::consts::PI * self.phase).sin();
            return n.amp * env * (0.4 * x + breath);
        }
        // The reed: a narrow pulse, every other one a touch weaker (the rasp), with reed noise.
        self.sub = (self.sub + hz / fs * 0.5).fract();
        let pulse = if self.phase < 0.26 { 1.0 } else { -0.35 };
        let rasp = if self.sub < 0.5 { 1.0 } else { 0.72 };
        let x = pulse * rasp + 0.12 * self.rng.white();
        let y = self.f1.process(x) * 0.9 + self.f2.process(x) * 0.55 + 0.12 * x;
        n.amp * env * self.tone.process(y) * 0.5
    }
}

impl Sound for Reed {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let end = self.notes.iter().map(|n| n.at + n.len).max().unwrap_or(0);
        let n = (end.saturating_sub(self.t) as usize).min(out.len());
        for o in out.iter_mut().take(n) {
            *o = self.sample();
        }
        n
    }
}

/// Foley with a voice over it: the booth's knocks and cracks under Punch and the whistle.
pub(crate) struct Booth {
    pub foley: Foley,
    pub reed: Reed,
    scratch: Vec<f32>,
}

impl Booth {
    pub fn new(foley: Foley, reed: Reed) -> Self {
        let mut b = Self {
            foley,
            reed,
            scratch: Vec::new(),
        };
        let end = b.reed.end_s();
        if end > b.foley.len as f32 / b.foley.fs {
            b.foley.last(end + 0.05);
        }
        b
    }
}

impl Sound for Booth {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = self.foley.fill(out);
        self.scratch.clear();
        self.scratch.resize(n, 0.0);
        let got = self.reed.fill(&mut self.scratch);
        for (o, v) in out.iter_mut().zip(&self.scratch[..got]) {
            *o += v;
        }
        n
    }
}

/// Punch's sing-song: `syllables` squawked from `at`, rising and falling about `hz`; crowing
/// (`crow`) climbs to a long high last syllable. Returns when it ends, s.
fn chatter(
    reed: &mut Reed,
    at: f32,
    syllables: usize,
    hz: f32,
    crow: bool,
    rng: &mut Noise,
) -> f32 {
    let mut t = at;
    let vowels = [650.0, 850.0, 1_100.0, 520.0, 950.0];
    for k in 0..syllables {
        let last = k + 1 == syllables;
        let len = if last && crow {
            rng.range(0.32, 0.45)
        } else {
            rng.range(0.08, 0.17)
        };
        // A lilt: up on the stressed syllables, down between, a whoop on a crow's end.
        let lift = if k % 2 == 0 { 1.12 } else { 0.92 } * rng.range(0.92, 1.08);
        let f0 = hz * lift;
        let f1 = if last && crow {
            f0 * rng.range(1.35, 1.6)
        } else if last {
            f0 * rng.range(0.7, 0.85)
        } else {
            f0 * rng.range(0.9, 1.15)
        };
        let v = vowels[rng.next_u32() as usize % vowels.len()];
        reed.squawk(t, len, f0, f1, rng.range(0.75, 1.0), v);
        t += len + rng.range(0.015, 0.05);
    }
    t
}

/// The slapstick's crack on a wooden head: the two leaves clapping (two cracks a few ms apart)
/// and the head's hollow bonk under them.
fn thwack(f: &mut Foley, at: f32, force: f32, rec: &mut Rec, rng: &mut Noise) {
    let fs = f.fs;
    if !rec.take(f, "slapstick", at, 0.025 * force, 0.5) {
        for (dt, a) in [(0.0, 1.0), (rng.range(0.004, 0.008), 0.75)] {
            f.strike(
                at + dt,
                0.0004,
                1.1 * force * a,
                modes(
                    fs,
                    rng.range(1_500.0, 1_900.0),
                    &[
                        (1.0, 0.03, 1.0),
                        (2.4, 0.02, 0.6),
                        (3.9, 0.012, 0.4),
                        (5.6, 0.008, 0.25),
                    ],
                ),
            );
            f.burst(
                at + dt,
                0.01,
                Biquad::bandpass(fs, rng.range(2_200.0, 3_200.0), 0.8),
                1.6 * force * a,
                0.02,
            );
        }
    }
    // The puppet's carved head.
    f.strike(
        at + 0.002,
        0.0012,
        0.5 * force,
        modes(
            fs,
            rng.range(380.0, 460.0),
            &[(1.0, 0.07, 1.0), (2.7, 0.04, 0.5), (4.4, 0.02, 0.3)],
        ),
    );
}

/// Punch's stick knocked on the playboard's ledge.
fn board_knock(f: &mut Foley, at: f32, force: f32, rng: &mut Noise) {
    let fs = f.fs;
    f.strike(
        at,
        0.001,
        0.7 * force,
        modes(
            fs,
            rng.range(230.0, 280.0),
            &[(1.0, 0.06, 1.0), (2.2, 0.04, 0.6), (3.6, 0.025, 0.4)],
        ),
    );
    f.burst(
        at,
        0.006,
        Biquad::bandpass(fs, 1_800.0, 1.0),
        0.4 * force,
        0.05,
    );
}

/// The puppet show from `t0` to `t1` on the game clock (s), laid out from `t0`.
pub(crate) fn puppet_stretch(
    fs: f32,
    seed: u64,
    t0: f64,
    t1: f64,
    recordings: &mut Recordings,
    wait: bool,
) -> Booth {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    let mut reed = Reed::new(fs, seed ^ 0x5357_415a);
    let rel = |t: f64| (t - t0) as f32;
    let hz = 780.0;
    // The ducks: down with a falling whistle, up again with a rising one.
    let mut quiet: Vec<(f64, f64)> = Vec::new();
    let mut k = ((t0 - DUCK_AT_S) / DUCK_EVERY_S).floor();
    loop {
        let down = k * DUCK_EVERY_S + DUCK_AT_S;
        if down >= t1 {
            break;
        }
        if down >= t0 {
            reed.slide(rel(down), 0.7, 1_900.0, 520.0, 0.8);
            reed.slide(rel(down + 0.85), 0.6, 560.0, 2_100.0, 0.8);
            quiet.push((down - 0.2, down + DUCK_S + 0.1));
        }
        k += 1.0;
    }
    let free = |a: f64, b: f64| quiet.iter().all(|q| b <= q.0 || a >= q.1);
    // The thwacks: knocks on the board as the stick comes up, the crack, Punch crowing.
    let mut k = (t0 / THWACK_EVERY_S).floor();
    loop {
        let hit = k * THWACK_EVERY_S + THWACK_AT_S;
        if hit - 0.95 >= t1 {
            break;
        }
        if rng.chance(0.6) {
            for (j, dt) in [-0.9, -0.6].into_iter().enumerate() {
                let at = hit + dt;
                if (t0..t1).contains(&at) {
                    board_knock(&mut f, rel(at), 0.8 + 0.2 * j as f32, &mut rng);
                }
            }
        }
        if (t0..t1).contains(&hit) {
            thwack(&mut f, rel(hit), rng.range(0.85, 1.0), &mut rec, &mut rng);
            if free(hit + 0.2, hit + 1.6) {
                let at = rel(hit) + rng.range(0.25, 0.4);
                if !rec.take(&mut f, "swazzle", at, 0.06, 1.4) {
                    let n = 4 + rng.next_u32() as usize % 4;
                    chatter(&mut reed, at, n, hz * 1.1, true, &mut rng);
                }
            }
        }
        k += 1.0;
    }
    // Between, Punch's chatter: a phrase or two where nothing else is going on.
    let mut at = t0 + rng.range(0.1, 0.6) as f64;
    while at < t1 - 0.6 {
        let phase = at.rem_euclid(THWACK_EVERY_S);
        // Not over the knocks, the crack and the crow.
        if !(1.9..=3.9).contains(&phase) {
            at += 0.25;
            continue;
        }
        let n = 3 + rng.next_u32() as usize % 5;
        let len = n as f64 * 0.16;
        if free(at, at + len) && at + len < t1 {
            let end = if rng.chance(0.25) && rec.take(&mut f, "swazzle", rel(at), 0.05, len as f32)
            {
                rel(at) + len as f32
            } else {
                chatter(
                    &mut reed,
                    rel(at),
                    n,
                    hz * rng.range(0.85, 1.15),
                    rng.chance(0.3),
                    &mut rng,
                )
            };
            at = t0 + end as f64 + rng.range(0.3, 0.9) as f64;
        } else {
            at += 0.25;
        }
    }
    // The puppets' wooden hands patting the board as they bob along.
    for _ in 0..rng.range(1.0, 3.5) as usize {
        let at = rng.range(0.0, (t1 - t0) as f32);
        f.strike(
            at,
            0.0008,
            0.18,
            modes(
                fs,
                rng.range(600.0, 800.0),
                &[(1.0, 0.03, 1.0), (2.6, 0.02, 0.5)],
            ),
        );
    }
    f.last((t1 - t0) as f32 + 0.6);
    Booth::new(f, reed)
}

/// A ball into a palm: a soft slap and the hand's give, `hand` 0 or 1 a touch different.
fn catch(f: &mut Foley, at: f32, hand: u32, force: f32, rec: &mut Rec, rng: &mut Noise) {
    let fs = f.fs;
    if rec.take(f, "juggle_catch", at, 0.018 * force, 0.3) {
        return;
    }
    let hz = if hand == 0 { 950.0 } else { 820.0 } * rng.range(0.9, 1.1);
    f.burst(at, 0.016, Biquad::bandpass(fs, hz, 0.9), 0.9 * force, 0.04);
    f.strike(
        at,
        0.0025,
        0.35 * force,
        modes(
            fs,
            rng.range(140.0, 180.0),
            &[(1.0, 0.05, 1.0), (2.3, 0.02, 0.4)],
        ),
    );
}

/// The juggling from `t0` to `t1` on the game clock (s), laid out from `t0`: a catch on every
/// beat, hand to hand.
pub(crate) fn juggle_stretch(
    fs: f32,
    seed: u64,
    t0: f64,
    t1: f64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    let mut n = (t0 / BEAT_S).ceil() as i64;
    loop {
        let t = n as f64 * BEAT_S;
        if t >= t1 {
            break;
        }
        let at = (t - t0) as f32 + rng.range(-0.006, 0.006);
        catch(
            &mut f,
            at.max(0.0),
            n.rem_euclid(2) as u32,
            rng.range(0.75, 1.1),
            &mut rec,
            &mut rng,
        );
        n += 1;
    }
    f.last((t1 - t0) as f32 + 0.3);
    f
}

/// The children laughing at the puppets, `people` of them about.
pub(crate) fn laugh_sound(
    fs: f32,
    seed: u64,
    people: usize,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    let many = (people as f32 / 6.0).clamp(0.6, 1.6);
    if !rec.take(&mut f, "kids_laugh", 0.0, 0.07 * many, 3.0) {
        rec.take(&mut f, "crowd_laugh", 0.0, 0.05 * many, 3.0);
        for k in 0..(people / 4).clamp(1, 3) {
            let sp = if rng.chance(0.5) { "laugh" } else { "giggle" };
            rec.take(&mut f, sp, 0.1 + 0.25 * k as f32, 0.03, 1.8);
        }
    }
    f.last(3.2);
    f
}

/// The ring's "ooh" at a juggler's trick, and a few hands after.
pub(crate) fn gasp_sound(
    fs: f32,
    seed: u64,
    people: usize,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    let many = (people as f32 / 6.0).clamp(0.6, 1.6);
    if !rec.take(&mut f, "crowd_ooh", 0.0, 0.045 * many, 2.5) {
        rec.take(&mut f, "crowd_gasp", 0.0, 0.05 * many, 2.0);
    }
    if rng.chance(0.6) {
        clapping(&mut f, 1.1, (people / 3).clamp(2, 5), 1.0, 0.5, &mut rng);
    }
    f.last(3.0);
    f
}

/// `people` pairs of hands clapping from `at` for about `secs`, `loud` as given.
fn clapping(f: &mut Foley, at: f32, people: usize, secs: f32, loud: f32, rng: &mut Noise) {
    let fs = f.fs;
    for _ in 0..people {
        let hz = rng.range(1_100.0, 2_600.0);
        let rate = rng.range(3.5, 5.5);
        let until = secs * rng.range(0.7, 1.2);
        let mut t = rng.range(0.0, 0.15);
        while t < until {
            let fade = 1.0 - 0.6 * t / until;
            f.burst(
                at + t,
                rng.range(0.008, 0.014),
                Biquad::bandpass(fs, hz * rng.range(0.9, 1.1), 1.1),
                1.4 * fade * loud,
                0.05,
            );
            t += rng.range(0.85, 1.15) / rate;
        }
    }
}

/// The ring applauding the bow, `people` of them.
pub(crate) fn applause_sound(
    fs: f32,
    seed: u64,
    people: usize,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    let many = (people as f32 / 8.0).clamp(0.5, 1.6);
    if !rec.take(&mut f, "applause", 0.0, 0.03 * many, 6.0) {
        clapping(&mut f, 0.0, people.clamp(3, 16), 3.5, 1.0, &mut rng);
    }
    rec.take(&mut f, "crowd_cheer", 0.15, 0.025 * many, 2.5);
    f.last(6.2);
    f
}

/// A coin into the hat: dull on the felt if it is the first, else clinking on the others.
pub(crate) fn coin_sound(
    fs: f32,
    seed: u64,
    already: u32,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    if !rec.take(&mut f, "coin_hat", 0.0, 0.012, 0.8) {
        let fs = f.fs;
        if already == 0 {
            // Onto felt: a muffled tick and a soft thud.
            f.burst(0.0, 0.02, Biquad::lowpass(fs, 900.0, 0.7), 0.5, 0.05);
            f.strike(
                0.0,
                0.0006,
                0.06,
                modes(fs, rng.range(3_000.0, 3_600.0), &[(1.0, 0.012, 1.0)]),
            );
        } else {
            // Onto coins: a bright chink, a bounce, a settle.
            let mut at = 0.0;
            let mut force = 0.35;
            for _ in 0..2 + rng.next_u32() % 2 {
                f.strike(
                    at,
                    0.0003,
                    force,
                    modes(
                        fs,
                        rng.range(3_800.0, 5_200.0),
                        &[(1.0, 0.09, 1.0), (1.47, 0.07, 0.6), (2.3, 0.04, 0.4)],
                    ),
                );
                at += rng.range(0.04, 0.09);
                force *= 0.5;
            }
            f.burst(0.0, 0.03, Biquad::lowpass(fs, 700.0, 0.7), 0.25, 0.05);
        }
    }
    f.last(0.6);
    f
}

/// The hat set down on the stones: a soft felt flop.
pub(crate) fn hat_down_sound(fs: f32, seed: u64) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4841_5444));
    f.burst(0.0, 0.05, Biquad::lowpass(fs, 600.0, 0.7), 0.9, 0.1);
    f.burst(0.01, 0.08, Biquad::bandpass(fs, 2_400.0, 0.7), 0.12, 0.3);
    f.strike(
        0.0,
        0.003,
        0.2,
        modes(fs, rng.range(110.0, 140.0), &[(1.0, 0.04, 1.0)]),
    );
    f.last(0.4);
    f
}

/// The hat picked up with `coins` in it: they chink as it comes up and are tipped into the
/// purse (NPC AI's `LIFT_AT_S` into the gathering).
pub(crate) fn hat_up_sound(
    fs: f32,
    seed: u64,
    coins: u32,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    let fs = f.fs;
    f.burst(0.0, 0.12, Biquad::bandpass(fs, 1_800.0, 0.7), 0.08, 0.4);
    if coins > 0 {
        for _ in 0..(coins * 2).clamp(2, 10) {
            let at = rng.range(0.05, 0.6);
            f.strike(
                at,
                0.0003,
                rng.range(0.08, 0.2),
                modes(
                    fs,
                    rng.range(3_800.0, 5_400.0),
                    &[(1.0, 0.07, 1.0), (1.47, 0.05, 0.5)],
                ),
            );
        }
        // Tipped out: the coins pour into the purse.
        if !rec.take(&mut f, "coins", 0.9, 0.04, 0.9) {
            for k in 0..coins.clamp(1, 10) {
                f.strike(
                    0.9 + 0.035 * k as f32 + rng.range(0.0, 0.02),
                    0.0003,
                    0.15,
                    modes(fs, rng.range(3_600.0, 5_000.0), &[(1.0, 0.06, 1.0)]),
                );
            }
        }
    }
    f.last(1.8);
    f
}

// ---------------------------------------------------------------------------------------------
// The system.

struct Playing {
    who: Entity,
    act: Act,
    /// The game time the next stretch starts at.
    next: f64,
    voices: Vec<(VoiceId, f64)>,
}

#[derive(Resource, Default)]
pub struct Buskers {
    booths: Vec<Entity>,
    hats: Vec<(Entity, u32)>,
    playing: Vec<Playing>,
    /// Players lately playing or told of: who, how many watched, when.
    players: Vec<(Entity, usize, f64)>,
    /// Who was clapping round a player last tick.
    clapping: Vec<Entity>,
    /// Applause lately started: where, when.
    applause: Vec<(DVec3, f64)>,
    /// Laughs and gasps lately heard: where, when.
    reacts: Vec<(DVec3, f64)>,
}

/// The puppet shows, the juggling, the crowd and the hat.
#[allow(clippy::too_many_arguments)]
pub(crate) fn busker_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    mut stories: MessageReader<StoryEvent>,
    folk: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    named: Query<(Entity, &Name), Added<Name>>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<Buskers>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.buskers;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let state = &mut *state;
    for (e, n) in &named {
        match n.as_str() {
            "puppet booth" => state.booths.push(e),
            "busker's hat" => state.hats.push((e, 0)),
            _ => {}
        }
    }
    state.booths.retain(|e| places.get(*e).is_ok());
    state.hats.retain(|h| places.get(h.0).is_ok());
    state.players.retain(|p| now - p.2 < KNOWN_S);
    state.applause.retain(|a| now - a.1 < 8.0);
    state.reacts.retain(|a| now - a.1 < 1.5);
    let at_of = |e: Entity| places.get(e).ok().map(|g| g.translation());
    let nearest = |list: &mut dyn Iterator<Item = Entity>, to: DVec3| -> Option<(Entity, DVec3)> {
        list.filter_map(|e| at_of(e).map(|p| (e, p)))
            .filter(|(_, p)| p.distance(to) < OWN_M)
            .min_by(|a, b| a.1.distance(to).total_cmp(&b.1.distance(to)))
    };
    let mut play = |audio: &mut Audio,
                    s: Box<dyn Sound>,
                    at: DVec3,
                    follow: Option<Entity>,
                    name: &str,
                    loud: f32,
                    delay: f32,
                    db: f32| {
        let mut o = PlayOptions::at(at)
            .range(2.0, BUSK_M as f32)
            .gain_db(db)
            .delay(delay)
            .reverb(0.15);
        if let Some(e) = follow {
            o = o.follow(e);
        }
        let id = audio.play_boxed(s, o);
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: name.into(),
                loudness: loud,
            });
        }
        id
    };
    let know =
        |players: &mut Vec<(Entity, usize, f64)>, who: Entity, crowd: Option<usize>| match players
            .iter_mut()
            .find(|p| p.0 == who)
        {
            Some(p) => {
                p.2 = now;
                if let Some(c) = crowd {
                    p.1 = c;
                }
            }
            None => players.push((who, crowd.unwrap_or(6), now)),
        };
    let crowd_at = |players: &[(Entity, usize, f64)], at: DVec3| -> usize {
        players
            .iter()
            .filter_map(|p| at_of(p.0).map(|q| (q, p.1)))
            .filter(|(q, _)| q.distance(at) < RING_M)
            .map(|(_, n)| n)
            .max()
            .unwrap_or(6)
    };

    // The shows playing, the nearest few.
    let mut shows: Vec<(f64, Entity, Act, DVec3, Option<f64>)> = Vec::new();
    for (who, p, gt) in &folk {
        let Some(act) = Act::of(p) else { continue };
        let at = gt.translation();
        know(&mut state.players, who, None);
        let d = at.distance(ears);
        // The show's own time where Animation keeps a clock for it: the cascade's beats, the
        // puppets' loop (the show's time here runs 3 s behind that loop).
        let clock = match act {
            Act::Juggling => (JUGGLE_CLOCK, BEAT_S, 0.0),
            Act::Puppets => (PUPPETS_CLOCK, 1.0, PUPPETS_LAG_S),
        };
        let clock = p
            .values
            .contains_key(clock.0)
            .then(|| f64::from(p.get(clock.0)) * clock.1 - clock.2);
        if running && d < BUSK_M {
            shows.push((d, who, act, at, clock));
        }
    }
    shows.sort_by(|a, b| a.0.total_cmp(&b.0));
    shows.truncate(MOST_SHOWS);
    // Ended or out of earshot: its laid-out stretches stopped.
    state.playing.retain_mut(|p| {
        let on = shows.iter().any(|s| s.1 == p.who && s.2 == p.act);
        p.voices.retain(|v| v.1 > now);
        if !on {
            for v in p.voices.drain(..) {
                audio.stop(v.0, 0.25);
            }
        }
        on
    });
    for &(_, who, act, at, clock) in &shows {
        let k = match state.playing.iter().position(|p| p.who == who) {
            Some(k) => k,
            None => {
                state.playing.push(Playing {
                    who,
                    act,
                    next: now,
                    voices: Vec::new(),
                });
                state.playing.len() - 1
            }
        };
        let p = &mut state.playing[k];
        if p.next - now > LEAD_S {
            continue;
        }
        let t0 = p.next.max(now);
        // Stretches end on the show's own beat (a thwack's period, a run of catches).
        let w = act.stretch_s();
        let mut t1 = (t0 / w).floor() * w + w;
        if t1 - t0 < 1.0 {
            t1 += w;
        }
        let seed = audio.next_seed();
        let delay = (t0 - now) as f32;
        let id = match act {
            Act::Puppets => {
                let booth = nearest(&mut state.booths.iter().copied(), at);
                let place = booth.map_or(at + DVec3::Y * PLAYBOARD_H, |(_, b)| {
                    b + DVec3::Y * PLAYBOARD_H
                });
                let off = clock.map_or(0.0, |c| (c - now).rem_euclid(DUCK_EVERY_S));
                let s = puppet_stretch(fs, seed, t0 + off, t1 + off, &mut recordings, wait);
                play(
                    &mut audio,
                    Box::new(s),
                    place,
                    None,
                    "busk.puppets",
                    0.15,
                    delay,
                    SHOW_DB,
                )
            }
            Act::Juggling => {
                // On the cascade's clock where there is one: a catch as each beat comes round
                // (the clock is in beats, and wraps every whole number of them).
                let off = clock.map_or(0.0, |c| {
                    (c - now).rem_euclid(BEAT_S * f64::from(CASCADE_BEATS))
                });
                let s = juggle_stretch(fs, seed, t0 + off, t1 + off, &mut recordings, wait);
                play(
                    &mut audio,
                    Box::new(s),
                    at + DVec3::Y * HANDS_H,
                    Some(who),
                    "busk.juggle",
                    0.06,
                    delay,
                    SHOW_DB,
                )
            }
        };
        let p = &mut state.playing[k];
        p.next = t1;
        if !id.is_none() {
            p.voices.push((id, now + (t1 - now) + 1.0));
        }
    }

    // The players told of: how many watch.
    for ev in stories.read() {
        match ev.kind.as_str() {
            "busk" => {
                if let Some(who) = ev.actor {
                    know(&mut state.players, who, Some(ev.amount.max(0.0) as usize));
                }
            }
            "toss_coin" => {
                let Some(player) = ev.target else { continue };
                let Some(pat) = at_of(player) else { continue };
                let hat = state
                    .hats
                    .iter()
                    .filter_map(|h| at_of(h.0).map(|q| (h.0, q)))
                    .filter(|(_, q)| q.distance(pat) < OWN_M + 2.0)
                    .min_by(|a, b| a.1.distance(pat).total_cmp(&b.1.distance(pat)));
                let at = hat.map_or(pat, |h| h.1 + DVec3::Y * 0.1);
                let already = hat
                    .and_then(|h| state.hats.iter_mut().find(|x| x.0 == h.0))
                    .map_or(0, |x| {
                        x.1 += 1;
                        x.1 - 1
                    });
                if running && at.distance(ears) < BUSK_M * 0.5 {
                    let f = coin_sound(fs, audio.next_seed(), already, &mut recordings, wait);
                    play(
                        &mut audio,
                        Box::new(f),
                        at,
                        None,
                        "busk.coin",
                        0.03,
                        0.0,
                        0.0,
                    );
                }
            }
            _ => {}
        }
    }

    // The crowd's laughs and gasps, the hat down and up.
    for t in triggers.read() {
        let name = t.name.as_str();
        if !matches!(name, "laugh" | "gasp" | "lay_hat" | "lift_hat") {
            continue;
        }
        let Some(at) = at_of(t.entity) else { continue };
        if !running || at.distance(ears) > BUSK_M {
            continue;
        }
        match name {
            "laugh" | "gasp" => {
                // One laugh for the ring, however many start it.
                if state.reacts.iter().any(|r| r.0.distance(at) < RING_M) {
                    continue;
                }
                state.reacts.push((at, now));
                let people = crowd_at(&state.players, at);
                let seed = audio.next_seed();
                let (f, cue) = if name == "laugh" {
                    (
                        laugh_sound(fs, seed, people, &mut recordings, wait),
                        "busk.laugh",
                    )
                } else {
                    (
                        gasp_sound(fs, seed, people, &mut recordings, wait),
                        "busk.gasp",
                    )
                };
                play(
                    &mut audio,
                    Box::new(f),
                    at + DVec3::Y * 1.3,
                    None,
                    cue,
                    0.15,
                    0.0,
                    3.0,
                );
            }
            "lay_hat" => {
                know(&mut state.players, t.entity, None);
                let f = hat_down_sound(fs, audio.next_seed());
                play(
                    &mut audio,
                    Box::new(f),
                    at + DVec3::Y * 0.2,
                    None,
                    "busk.hat",
                    0.03,
                    0.35,
                    0.0,
                );
            }
            _ => {
                let coins = nearest(&mut state.hats.iter().map(|h| h.0), at)
                    .and_then(|(e, _)| state.hats.iter().find(|h| h.0 == e))
                    .map_or(0, |h| h.1);
                let f = hat_up_sound(fs, audio.next_seed(), coins, &mut recordings, wait);
                play(
                    &mut audio,
                    Box::new(f),
                    at + DVec3::Y * 0.6,
                    Some(t.entity),
                    "busk.hat",
                    0.04,
                    0.2,
                    0.0,
                );
            }
        }
    }

    // The bow's applause: clapping round a player.
    let players: Vec<DVec3> = state.players.iter().filter_map(|p| at_of(p.0)).collect();
    let mut clapping: Vec<(Entity, DVec3)> = Vec::new();
    for (who, p, gt) in &folk {
        if p.get("clap") <= 0.5 {
            continue;
        }
        let at = gt.translation();
        if players.iter().any(|q| q.distance(at) < RING_M) {
            clapping.push((who, at));
        }
    }
    let started: Vec<DVec3> = clapping
        .iter()
        .filter(|c| !state.clapping.contains(&c.0))
        .map(|c| c.1)
        .collect();
    state.clapping = clapping.iter().map(|c| c.0).collect();
    for at in started {
        if !running
            || at.distance(ears) > BUSK_M
            || state.applause.iter().any(|a| a.0.distance(at) < RING_M)
        {
            continue;
        }
        let near: Vec<DVec3> = clapping
            .iter()
            .map(|c| c.1)
            .filter(|q| q.distance(at) < RING_M)
            .collect();
        let middle = near.iter().sum::<DVec3>() / near.len().max(1) as f64;
        state.applause.push((middle, now));
        let people = near.len().max(crowd_at(&state.players, middle) / 2);
        let f = applause_sound(fs, audio.next_seed(), people, &mut recordings, wait);
        play(
            &mut audio,
            Box::new(f),
            middle + DVec3::Y * 1.2,
            None,
            "busk.applause",
            0.2,
            0.0,
            1.0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(mut s: impl Sound) -> Vec<f32> {
        let mut out = vec![0.0; 48_000 * 12];
        let n = s.fill(&mut out);
        out.truncate(n);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn the_puppets_thwack_on_their_beat_and_punch_squawks_between() {
        let mut rec = Recordings::default();
        let fs = 48_000.0;
        // The game clock from 10 s to 15 s: the thwack at 10.35.
        let x = render(puppet_stretch(fs, 7, 10.0, 15.0, &mut rec, false));
        assert!(x.len() as f32 / fs >= 5.0);
        let win = |a: f32, b: f32| &x[(a * fs) as usize..(b * fs) as usize];
        let peak = |s: &[f32]| s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        // The crack is the loudest moment.
        let crack = peak(win(0.33, 0.4));
        assert!(crack > 0.2, "crack {crack}");
        assert!(
            crack >= peak(win(2.0, 4.0)),
            "nothing louder than the crack"
        );
        // Punch talks between thwacks.
        assert!(rms(win(1.9, 3.9)) > 0.01, "chatter {}", rms(win(1.9, 3.9)));
        // A duck at 15 (9 + 6) is the next stretch's: a stretch from 14 to 16 has its whistle.
        let y = render(puppet_stretch(fs, 7, 14.0, 16.0, &mut rec, false));
        let w = &y[(1.05 * fs) as usize..(1.6 * fs) as usize];
        assert!(rms(w) > 0.02, "whistle {}", rms(w));
    }

    #[test]
    fn the_juggling_catches_on_every_beat() {
        let mut rec = Recordings::default();
        let fs = 48_000.0;
        let x = render(juggle_stretch(fs, 3, 0.0, BEAT_S * 8.0, &mut rec, false));
        // Energy in 20 ms after each beat, little between.
        for n in 1..8 {
            let at = (n as f64 * BEAT_S * fs as f64) as usize;
            let on = rms(&x[at..at + 960]);
            let off = rms(&x[at + 4_800..at + 5_760]);
            assert!(on > 4.0 * off, "beat {n}: {on} vs {off}");
        }
    }

    #[test]
    fn coins_ring_brighter_once_the_hat_has_some() {
        let mut rec = Recordings::default();
        let fs = 48_000.0;
        let first = render(coin_sound(fs, 5, 0, &mut rec, false));
        let more = render(coin_sound(fs, 5, 3, &mut rec, false));
        // The clink rings on: more energy after the first 30 ms.
        let tail = |x: &[f32]| rms(&x[(0.03 * fs) as usize..(0.2 * fs) as usize]);
        assert!(tail(&more) > 2.0 * tail(&first));
    }
}
