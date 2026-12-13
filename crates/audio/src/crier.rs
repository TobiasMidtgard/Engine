//! The town crier, heard (NPC AI's `crier.rs`): three times a day the handbell at the market
//! cross, the paper unrolled, each piece of news and how the crowd round takes it.
//!
//! * **The bell.** While the crier's `bell` animation param is up they swing a big brass
//!   handbell, the clapper striking on the swing out and the swing back: a recorded `handbell`
//!   take when fetched, else a hand [`BellSound`] struck in that rhythm. It follows the crier
//!   and carries across the market ([`BELL_M`]); when they stop, a hand damps it.
//! * **The paper.** The `unroll` trigger is the stiff paper crackling open and snapping taut;
//!   `roll_up` is it rolled and tapped into the palm.
//! * **The crowd.** Each piece of news (story event `proclaim`, item "word:about", amount how
//!   many stand listening) is answered a moment after it is read ([`STIR_S`]), by as many voices
//!   as stand there (at most [`MOST_VOICES`]), in a half ring before the crier: a hush and
//!   "God rest them" for a burial, a cheer for a wedding, laughter at the stocks, a grumble at a
//!   theft, a murmur at one wanted, a gasp at wolves, a pleased "market day!". "All's well" and
//!   an empty square get nothing. A recorded crowd take is used when fetched and enough stand
//!   there; a few voices of the crowd say something on top ([`crate::babble`]).
//!
//! The crier's own lines (Oyez, the news, God save the King) are barks, voiced by `speech.rs`.
//!
//! As the crier in Kingdom Come: Deliverance and the town square in Assassin's Creed Unity: the
//! bell is what makes you turn, and the crowd's answer tells you what the news meant to them.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animal_takes::TakeFile;
use crate::babble::{Babble, VoiceProfile};
use crate::bells::{Bell, BellKind, BellSound, Ringing};
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::Foley;
use crate::recordings::Recordings;
use crate::singing::{Singer, Syllable, Throat, Vowel, syllable};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// The handbell is heard within this, m (NPC AI's bell is a noise heard 70 m off).
pub const BELL_M: f64 = 90.0;
/// The paper and the crowd are heard within this, m.
pub const NEWS_M: f64 = 45.0;
/// The crowd answers this long after a piece of news is begun, s (it takes ITEM_S = 7).
pub const STIR_S: f32 = 3.2;
/// At most this many voices in the crowd's answer.
pub const MOST_VOICES: usize = 8;
/// A recorded crowd take answers for this many or more.
const CROWD_TAKE_FROM: usize = 4;
/// The bell laid out this long; the crier stops it sooner (they ring 5 s).
const RING_LAID_S: f32 = 9.0;
/// The crowd stands this far before the crier (m), over this much of a half ring (radians).
const RING_M: f64 = 4.2;
const RING_RAD: f32 = 0.95;

/// Recorded takes: `handbell` (rung on), `scroll` (paper unrolled, rolled up), and
/// crowds: `crowd_murmur`, `crowd_gasp`, `crowd_laugh`, `crowd_cheer`, `crowd_grumble`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/crier.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/crier.json: {e}");
                Vec::new()
            })
    })
}

// --------------------------------------------------------------------------- the bell

/// A crier's handbell swung on until `stop`: the clapper on the swing out and the swing back.
pub struct Handbell {
    fs: f32,
    bell: BellSound,
    /// Strikes still to come (sample from the start, strength), the next last.
    strikes: Vec<(u32, f32)>,
    n: u32,
    /// A recorded bell laid out instead.
    rec: Option<Foley>,
    fade: Option<f32>,
}

impl Handbell {
    pub(crate) fn new(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Self {
        let mut rng = Noise::new(seed | 1);
        let mut f = Foley::new(fs, Noise::new(seed ^ 0x4842_454c));
        let mut rec = Rec {
            recordings,
            wait,
            rng: Noise::new(seed ^ 0x4245_4c4c),
        };
        let mut recorded = false;
        let mut at = 0.0f32;
        while at < RING_LAID_S && rec.take(&mut f, "handbell", at, 0.09, 4.0) {
            recorded = true;
            at = (f.len as f32 / fs - 0.12).max(at + 0.5);
        }
        let bell = Bell {
            kind: BellKind::Hand,
            mass_kg: 2.5,
            hours: false,
        };
        let mut strikes = Vec::new();
        if !recorded {
            // About two and a half swings a second, the back stroke a little lighter; the
            // first stroke is the bell's own.
            let mut t = 0.0f32;
            let mut first = true;
            while t < RING_LAID_S {
                if !first {
                    strikes.push(((t * fs) as u32, rng.range(0.8, 1.0)));
                }
                first = false;
                let back = t + rng.range(0.17, 0.21);
                strikes.push(((back * fs) as u32, rng.range(0.55, 0.8)));
                t += rng.range(0.38, 0.46);
            }
            strikes.reverse();
        }
        Self {
            fs,
            bell: BellSound::new(fs, bell, Ringing::Once, seed),
            strikes,
            n: 0,
            rec: recorded.then_some(f),
            fade: None,
        }
    }

    fn ring(&mut self, out: &mut [f32]) -> usize {
        if let Some(f) = &mut self.rec {
            return f.fill(out);
        }
        let mut i = 0;
        while i < out.len() {
            let until = self
                .strikes
                .last()
                .map_or(usize::MAX, |&(at, _)| at.saturating_sub(self.n) as usize);
            if until == 0 {
                let (_, s) = self.strikes.pop().unwrap_or_default();
                self.bell.strike(s);
                continue;
            }
            let end = i.saturating_add(until).min(out.len());
            let got = self.bell.fill(&mut out[i..end]);
            if got < end - i {
                if self.strikes.is_empty() {
                    return i + got;
                }
                out[i + got..end].fill(0.0);
            }
            self.n += (end - i) as u32;
            i = end;
        }
        out.len()
    }
}

impl Sound for Handbell {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let got = self.ring(out);
        out[got..].fill(0.0);
        if let Some(f) = &mut self.fade {
            // A hand on the bell: it dies in a moment.
            let step = 1.0 / (0.9 * self.fs);
            for (k, o) in out[..got].iter_mut().enumerate() {
                *o *= *f * *f;
                *f -= step;
                if *f <= 0.0 {
                    return k;
                }
            }
        }
        got
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "stop" && value > 0.5 && self.fade.is_none() {
            self.strikes.clear();
            self.fade = Some(1.0);
        }
    }
}

// --------------------------------------------------------------------------- the paper

/// The proclamation unrolled (`unroll`) or rolled up and tapped into the palm.
pub(crate) fn paper_sound(
    fs: f32,
    unroll: bool,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5041_5045));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5343_524f),
    };
    if !rec.take(&mut f, "scroll", 0.0, 0.03, if unroll { 1.2 } else { 1.6 }) {
        // Stiff paper: a crackle as it gives, under it the softer rustle.
        let len = if unroll { 0.45 } else { 0.7 };
        let s = f.burst(0.0, len, Biquad::bandpass(fs, 3_800.0, 0.7), 0.12, 0.15);
        s.grains = 0.93;
        let s = f.burst(
            0.04,
            len * 0.85,
            Biquad::bandpass(fs, 1_500.0, 0.9),
            0.06,
            0.2,
        );
        s.grains = 0.8;
        if unroll {
            // Falling open, and pulled taut between the hands.
            f.whoosh(0.3, 0.2, 700.0, 2_200.0, 0.07);
            f.burst(0.52, 0.025, Biquad::bandpass(fs, 2_400.0, 1.2), 0.28, 0.05);
        } else {
            // The roll tapped into the palm: a soft, hollow tap.
            f.burst(0.78, 0.04, Biquad::bandpass(fs, 420.0, 2.0), 0.3, 0.05);
        }
    }
    f.last(1.0);
    f
}

// --------------------------------------------------------------------------- the crowd

/// How the crowd takes a piece of news.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stir {
    /// A burial: a hush, a sigh, "God rest them".
    Hush,
    /// A wedding: a cheer.
    Cheer,
    /// One in the stocks: laughter.
    Laugh,
    /// A theft: a grumble.
    Grumble,
    /// One wanted: a murmur, heads turning.
    Murmur,
    /// Wolves on the road: a gasp.
    Gasp,
    /// A market tomorrow, the rest day: pleased.
    Pleased,
}

impl Stir {
    /// From a `proclaim` event's item ("word:about"); `None` for "All's well".
    pub fn of(item: &str) -> Option<Self> {
        Some(match item.split(':').next().unwrap_or("") {
            "burial" => Self::Hush,
            "wedding" => Self::Cheer,
            "stocks" => Self::Laugh,
            "theft" => Self::Grumble,
            "wanted" => Self::Murmur,
            "wolves" => Self::Gasp,
            "market_tomorrow" | "rest_day_tomorrow" => Self::Pleased,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Hush => "hush",
            Self::Cheer => "cheer",
            Self::Laugh => "laugh",
            Self::Grumble => "grumble",
            Self::Murmur => "murmur",
            Self::Gasp => "gasp",
            Self::Pleased => "pleased",
        }
    }

    /// The recorded crowd take, and how loud it is played (rms for a crowd of eight).
    fn crowd_take(self) -> (&'static str, f32) {
        match self {
            Self::Hush => ("crowd_murmur", 0.016),
            Self::Cheer => ("crowd_cheer", 0.07),
            Self::Laugh => ("crowd_laugh", 0.08),
            Self::Grumble => ("crowd_grumble", 0.055),
            Self::Murmur => ("crowd_murmur", 0.045),
            Self::Gasp => ("crowd_gasp", 0.07),
            Self::Pleased => ("crowd_murmur", 0.045),
        }
    }

    /// What a few of them say, and how.
    fn remarks(self, item: &str) -> (&'static [&'static str], &'static str) {
        match self {
            Self::Hush => (
                &["God rest them.", "Poor soul.", "Ah, no.", "So young."],
                "sad",
            ),
            Self::Cheer => (&["Bless them!", "About time!", "Huzzah!"], "happy"),
            Self::Laugh => (
                &["Serves them right!", "Bring a cabbage!", "The stocks!"],
                "happy",
            ),
            Self::Grumble => (
                &[
                    "Thieves again.",
                    "Lock your doors.",
                    "Shameful.",
                    "Who'd do that?",
                ],
                "angry",
            ),
            Self::Murmur => (
                &[
                    "Who is it?",
                    "I've seen that face.",
                    "Mind yourselves.",
                    "A reward?",
                ],
                "",
            ),
            Self::Gasp => (
                &[
                    "Wolves!",
                    "On the road?",
                    "God help us.",
                    "Keep the children in.",
                ],
                "afraid",
            ),
            Self::Pleased if item.starts_with("rest_day") => {
                (&["A day of rest!", "Thank God.", "Good."], "happy")
            }
            Self::Pleased => (&["Market day!", "Good.", "I'll want eggs."], "happy"),
        }
    }

    /// One listener's wordless answer: (from s, syllable, pitch × base from, to, loud, s).
    fn utter(self, rng: &mut Noise) -> Vec<Note> {
        let note = |at: f32, syl: Syllable, hz: f32, to: f32, loud: f32, len: f32| Note {
            at,
            syl,
            hz,
            to,
            loud,
            len,
        };
        let mm = Syllable(crate::singing::Onset::None, Vowel::M);
        match self {
            Self::Hush => vec![note(0.0, mm, 0.95, 0.8, 0.3, rng.range(0.6, 0.9))],
            Self::Grumble => vec![
                note(0.0, mm, 0.9, 0.8, 0.35, 0.35),
                note(0.42, syllable("uh"), 0.92, 0.78, 0.4, rng.range(0.3, 0.5)),
            ],
            Self::Murmur => vec![note(0.0, syllable("eh"), 1.0, 1.3, 0.35, 0.3)],
            Self::Pleased => vec![
                note(0.0, mm, 1.0, 1.3, 0.35, 0.22),
                note(0.24, mm, 1.25, 1.05, 0.35, 0.3),
            ],
            Self::Gasp => vec![
                // A sharp breath in, then "oh!" falling.
                note(0.0, syllable("ha"), 1.6, 1.8, 0.45, 0.16),
                note(rng.range(0.35, 0.5), syllable("oh"), 1.45, 1.0, 0.6, 0.45),
            ],
            Self::Cheer => {
                if rng.chance(0.5) {
                    // "Huz-zah!"
                    vec![
                        note(0.0, syllable("ha"), 1.25, 1.25, 0.6, 0.14),
                        note(0.16, syllable("ah"), 1.65, 1.35, 0.9, 0.5),
                    ]
                } else {
                    vec![
                        note(0.0, syllable("hey"), 1.45, 1.65, 0.85, 0.35),
                        note(0.6, syllable("hey"), 1.5, 1.3, 0.75, 0.4),
                    ]
                }
            }
            Self::Laugh => {
                // "Ha-ha-ha", each a little lower and softer.
                let n = 3 + (rng.next_u32() % 4) as usize;
                let gap = rng.range(0.14, 0.19);
                let vowel = if rng.chance(0.5) { "ha" } else { "hey" };
                let mut hz = rng.range(1.4, 1.7);
                (0..n)
                    .map(|k| {
                        let n = note(
                            k as f32 * gap,
                            syllable(vowel),
                            hz,
                            hz * 0.94,
                            0.65 * 0.9f32.powi(k as i32),
                            gap * 0.55,
                        );
                        hz *= 0.95;
                        n
                    })
                    .collect()
            }
        }
    }
}

/// One wordless note of a listener's answer (pitches as multiples of their speaking pitch).
#[derive(Debug, Clone, Copy)]
struct Note {
    at: f32,
    syl: Syllable,
    hz: f32,
    to: f32,
    loud: f32,
    len: f32,
}

/// A listener's wordless answer: a few notes on a [`Singer`].
pub struct Utter {
    singer: Singer,
    /// (sample, what): sing note k, bend to hz, hush. The next last.
    events: Vec<(u32, Ev)>,
    n: u32,
    end: u32,
}

#[derive(Debug, Clone, Copy)]
enum Ev {
    Sing(f32, Syllable, f32),
    Bend(f32),
    Hush,
}

impl Utter {
    pub(crate) fn new(fs: f32, stir: Stir, seed: u64) -> Self {
        let mut rng = Noise::new(seed | 1);
        let (throat, high) = Throat::of(seed.wrapping_add(0x5713));
        let base = if high {
            rng.range(190.0, 240.0)
        } else {
            rng.range(100.0, 135.0)
        };
        let s = |t: f32| (t * fs) as u32;
        let mut events = Vec::new();
        let mut end = 0;
        for n in stir.utter(&mut rng) {
            events.push((s(n.at), Ev::Sing(base * n.hz, n.syl, n.loud)));
            events.push((s(n.at + n.len * 0.3), Ev::Bend(base * n.to)));
            events.push((s(n.at + n.len), Ev::Hush));
            end = end.max(s(n.at + n.len + 0.25));
        }
        events.sort_by_key(|e| std::cmp::Reverse(e.0));
        Self {
            singer: Singer::new(fs, throat, seed ^ 0x0BE7),
            events,
            n: 0,
            end,
        }
    }
}

impl Sound for Utter {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        for (i, o) in out.iter_mut().enumerate() {
            while let Some(&(at, ev)) = self.events.last() {
                if at > self.n {
                    break;
                }
                self.events.pop();
                match ev {
                    Ev::Sing(hz, syl, loud) => self.singer.sing(hz, syl, loud, 0.0, false),
                    Ev::Bend(hz) => self.singer.bend(hz),
                    Ev::Hush => self.singer.hush(),
                }
            }
            if self.n >= self.end {
                return i;
            }
            *o = self.singer.sample();
            self.n += 1;
        }
        out.len()
    }
}

/// One part of the crowd's answer: a sound and where in the half ring, how late, how loud.
pub(crate) struct Part {
    pub sound: Box<dyn Sound>,
    /// Across the half ring, -1 (the crier's left) .. 1.
    pub across: f32,
    pub delay: f32,
    pub gain_db: f32,
    pub name: &'static str,
}

/// The crowd's answer to `item` from `people` standing there: recorded when fetched and
/// enough stand there, a voice each otherwise, and a few saying something on top.
pub(crate) fn stir_parts(
    fs: f32,
    item: &str,
    people: usize,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Vec<Part> {
    let Some(stir) = Stir::of(item) else {
        return Vec::new();
    };
    let n = people.min(MOST_VOICES);
    if n == 0 {
        return Vec::new();
    }
    let mut rng = Noise::new(seed | 1);
    let mut parts = Vec::new();
    // The quick ones (a gasp, a laugh) come at once; the rest as it sinks in.
    let quick = matches!(stir, Stir::Gasp | Stir::Laugh | Stir::Cheer);
    let lag = |rng: &mut Noise| {
        STIR_S
            + if quick {
                rng.range(0.0, 0.35)
            } else {
                rng.range(0.0, 1.1)
            }
    };
    let mut taken = false;
    if n >= CROWD_TAKE_FROM {
        let (species, rms) = stir.crowd_take();
        let mut f = Foley::new(fs, Noise::new(seed ^ 0x4352_4f57));
        let mut rec = Rec {
            recordings,
            wait,
            rng: Noise::new(seed ^ 0x5354_4952),
        };
        if rec.take(&mut f, species, 0.0, rms * (n as f32 / 8.0).sqrt(), 3.6) {
            taken = true;
            let len = f.len as usize;
            parts.push(Part {
                sound: Box::new(Dying {
                    inner: f,
                    n: 0,
                    len,
                    fade: (0.9 * fs) as usize,
                }),
                across: 0.0,
                delay: STIR_S,
                gain_db: 0.0,
                name: "crier.crowd",
            });
        }
    }
    let (remarks, mood) = stir.remarks(item);
    // Who says something: one in three, at least one, two with a crowd's take under them.
    let say = if taken { 2.min(n) } else { (n / 3).max(1) };
    let mut said = (rng.next_u32() as usize) % remarks.len();
    for k in 0..n {
        let across = if n == 1 {
            0.0
        } else {
            -1.0 + 2.0 * k as f32 / (n - 1) as f32
        };
        let voice = seed.wrapping_add(k as u64 * 0x9E37_79B9);
        if k % 3 == 1 || (k == 0 && n < 3) || (taken && k < say) {
            if parts.iter().filter(|p| p.name == "crier.remark").count() >= say {
                continue;
            }
            let text = remarks[said % remarks.len()];
            said += 1;
            let profile = VoiceProfile::from_name(&format!("listener {voice}"));
            // Said after the first sounds, to a neighbour.
            parts.push(Part {
                sound: Box::new(Babble::new(fs, text, profile, mood, voice)),
                across,
                delay: lag(&mut rng) + 0.5,
                gain_db: if stir == Stir::Hush { -9.0 } else { -5.0 },
                name: "crier.remark",
            });
        } else if !taken {
            parts.push(Part {
                sound: Box::new(Utter::new(fs, stir, voice)),
                across,
                delay: lag(&mut rng),
                gain_db: -3.0,
                name: "crier.voice",
            });
        }
    }
    parts
}

/// A crowd's take dying away over its last `fade` samples (a cheer cut short would stop dead).
struct Dying<S: Sound> {
    inner: S,
    n: usize,
    len: usize,
    fade: usize,
}

impl<S: Sound> Sound for Dying<S> {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let got = self.inner.fill(out);
        let from = self.len.saturating_sub(self.fade);
        for (k, o) in out[..got].iter_mut().enumerate() {
            let at = self.n + k;
            if at > from {
                let g = 1.0 - (at - from) as f32 / self.fade.max(1) as f32;
                *o *= g.max(0.0) * g.max(0.0);
            }
        }
        self.n += got;
        got
    }
}

/// Where a listener `across` the half ring stands, before a crier at `at` facing `facing`.
fn in_ring(at: DVec3, facing: DVec3, across: f32) -> DVec3 {
    let a = (across * RING_RAD) as f64;
    let (s, c) = a.sin_cos();
    let f = DVec3::new(facing.x, 0.0, facing.z).normalize_or(DVec3::Z);
    let d = DVec3::new(f.x * c - f.z * s, 0.0, f.x * s + f.z * c);
    at + d * RING_M + DVec3::Y * 1.55
}

// --------------------------------------------------------------------------- the system

#[derive(Resource, Debug, Default)]
pub(crate) struct Criers {
    /// Bells ringing: whose, the voice.
    bells: Vec<(Entity, VoiceId)>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn crier_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    mut triggers: MessageReader<AnimationTrigger>,
    ringers: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<Criers>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let running = audio.is_running() && settings.crier;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let at = |e: Entity| places.get(e).ok().map(|t| t.translation());
    // The bells: rung while the param is up, stopped when it is down (or the crier gone).
    state.bells.retain(|&(who, v)| {
        let ringing = running
            && audio.is_playing(v)
            && ringers.get(who).is_ok_and(|(_, a, _)| a.get("bell") > 0.5);
        if !ringing {
            audio.set_param(v, "stop", 1.0);
        }
        ringing
    });
    if running {
        for (who, params, t) in &ringers {
            let p = t.translation();
            if params.get("bell") <= 0.5
                || p.distance(ears) > BELL_M
                || state.bells.iter().any(|b| b.0 == who)
            {
                continue;
            }
            let seed = audio.next_seed();
            let bell = Handbell::new(fs, seed, &mut recordings, wait);
            let id = audio.play_boxed(
                Box::new(bell),
                PlayOptions::at(p + DVec3::Y * 1.5)
                    .range(4.0, BELL_M as f32 * 1.4)
                    .reverb(0.35)
                    .follow(who),
            );
            if !id.is_none() {
                state.bells.push((who, id));
                cues.write(AudioCue {
                    voice: id,
                    position: Some(p),
                    name: "crier.bell".into(),
                    loudness: 0.7,
                });
            }
        }
    }
    // The paper.
    for t in triggers.read() {
        let unroll = match t.name.as_str() {
            "unroll" => true,
            "roll_up" => false,
            _ => continue,
        };
        if !running {
            continue;
        }
        let Some(p) = at(t.entity).filter(|p| p.distance(ears) < NEWS_M) else {
            continue;
        };
        let seed = audio.next_seed();
        let f = paper_sound(fs, unroll, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(p + DVec3::Y * 1.3)
                .range(1.0, 20.0)
                .reverb(0.2)
                .follow(t.entity),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: "crier.paper".into(),
                loudness: 0.15,
            });
        }
    }
    // The crowd's answer to each piece of news.
    for s in stories.read() {
        if !running || s.kind != "proclaim" {
            continue;
        }
        let Some(crier) = s.actor else {
            continue;
        };
        let Some(p) = at(crier).filter(|p| p.distance(ears) < NEWS_M) else {
            continue;
        };
        let facing = places
            .get(crier)
            .map(|t| t.forward().as_dvec3())
            .unwrap_or(DVec3::Z);
        let people = s.amount.max(0.0).round() as usize;
        let seed = audio.next_seed();
        for part in stir_parts(fs, &s.item, people, seed, &mut recordings, wait) {
            let q = in_ring(p, facing, part.across);
            let id = audio.play_boxed(
                part.sound,
                PlayOptions::at(q)
                    .range(2.0, 40.0)
                    .reverb(0.25)
                    .gain_db(part.gain_db)
                    .delay(part.delay),
            );
            if !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(q),
                    name: part.name.into(),
                    loudness: 0.3,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(s: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let len = (secs * FS) as usize;
        let mut out = vec![0.0; len];
        let mut n = 0;
        while n < len {
            let want = 1024.min(len - n);
            let got = s.fill(&mut out[n..n + want]);
            n += got;
            if got < want {
                break;
            }
        }
        out.truncate(n);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn the_handbell_rings_on_in_its_swing_and_a_hand_stops_it() {
        let mut rec = Recordings::default();
        let mut b = Handbell::new(FS, 7, &mut rec, false);
        let a = render(&mut b, 3.0);
        assert_eq!(a.len(), (3.0 * FS) as usize, "still ringing");
        // Struck again and again: every quarter second has its loud moment.
        for w in a.chunks((0.5 * FS) as usize) {
            let peak = w.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.1 && peak < 1.0, "peak {peak}");
        }
        b.set_param("stop", 1.0);
        let tail = render(&mut b, 4.0);
        assert!(tail.len() < (1.0 * FS) as usize, "damped in {}", tail.len());
    }

    #[test]
    fn the_paper_crackles_open_and_is_rolled_up() {
        let mut rec = Recordings::default();
        for unroll in [true, false] {
            let mut f = paper_sound(FS, unroll, 3, &mut rec, false);
            let a = render(&mut f, 2.0);
            let r = rms(&a);
            assert!(r > 0.003 && r < 0.1, "rms {r}");
            assert!(a.len() < (1.2 * FS) as usize);
        }
    }

    #[test]
    fn the_crowd_answers_each_piece_of_news_as_it_takes_it() {
        assert_eq!(Stir::of("burial:npc.miller"), Some(Stir::Hush));
        assert_eq!(Stir::of("stocks:theft"), Some(Stir::Laugh));
        assert_eq!(Stir::of("rest_day_tomorrow"), Some(Stir::Pleased));
        assert_eq!(Stir::of("all_well"), None);
        let mut rec = Recordings::default();
        assert!(stir_parts(FS, "all_well", 8, 1, &mut rec, false).is_empty());
        assert!(stir_parts(FS, "theft:purse", 0, 1, &mut rec, false).is_empty());
        let mut level = Vec::new();
        for item in [
            "burial:x",
            "wedding:x",
            "stocks:x",
            "theft:x",
            "wanted:x",
            "wolves:hurt",
        ] {
            let parts = stir_parts(FS, item, 6, 11, &mut rec, false);
            assert_eq!(parts.len(), 6, "{item}");
            assert!(parts.iter().any(|p| p.name == "crier.remark"), "{item}");
            assert!(
                parts
                    .iter()
                    .all(|p| p.delay >= STIR_S && p.delay < STIR_S + 2.0)
            );
            let mut sum = 0.0;
            for mut p in parts {
                let a = render(p.sound.as_mut(), 4.0);
                assert!(
                    !a.is_empty() && a.len() < (4.0 * FS) as usize,
                    "{item} ends"
                );
                assert!(a.iter().all(|v| v.is_finite() && v.abs() < 1.0), "{item}");
                sum += rms(&a) * 10f32.powf(p.gain_db / 20.0);
            }
            level.push((item, sum));
        }
        // A cheer is louder than a hush.
        let of = |w: &str| level.iter().find(|l| l.0.starts_with(w)).unwrap().1;
        assert!(of("wedding") > of("burial") * 1.5, "{level:?}");
    }

    #[test]
    fn a_laugh_is_ha_ha_ha() {
        let mut u = Utter::new(FS, Stir::Laugh, 5);
        let a = render(&mut u, 3.0);
        // Its pulses: count the rises of a 10 ms envelope.
        let env: Vec<f32> = a.chunks(480).map(rms).collect();
        let top = env.iter().fold(0.0f32, |m, v| m.max(*v));
        let mut pulses = 0;
        let mut up = false;
        for e in env {
            if !up && e > top * 0.5 {
                pulses += 1;
                up = true;
            } else if up && e < top * 0.2 {
                up = false;
            }
        }
        assert!((3..=6).contains(&pulses), "{pulses} pulses");
    }
}
