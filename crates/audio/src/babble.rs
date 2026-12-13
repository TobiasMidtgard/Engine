//! STAND-IN VOICES: a formant-synthesized murmur that follows a line's text, for every line
//! that has no recorded or generated voice yet (the voices decision is the owner's). It is not
//! speech and is not meant to be: it gives a line its length, its rhythm, its rise and fall
//! and the speaker's register, like the "babble" voices of Animal Crossing, Celeste or
//! Banjo-Kazooie, so conversations are heard, ducking and subtitles can be judged, and faces
//! have something to move to.
//!
//! How: the text is split into syllables (a consonant onset, a vowel nucleus taken from the
//! written vowels, a coda at the word's end). A glottal pulse train (with breath noise) goes
//! through a cascade of five formant resonators (Klatt's cascade synthesizer) that glide
//! between the vowels; plosives are a closure and a burst, fricatives filtered noise (the
//! hissing ones kept soft), nasals a closed-mouth hum. Pitch follows the phrase: a declination
//! from start to end, an accent on each word's first syllable, ±0.8 semitone of randomness per
//! syllable, a fall at a full stop and a rise at a question. The speaker's [`VoiceProfile`]
//! sets the register, the vocal tract length and the breathiness; the line's mood bends it
//! (angry, afraid, sad, happy, pained, whisper, shout). The same speaker and text always sound
//! the same.

use std::f32::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::Sound;
use crate::dsp::{Biquad, Noise as Rng};

/// Who is speaking: the register and the instrument.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceProfile {
    /// Speaking pitch, Hz (men ~95–130, women ~180–230, children ~260).
    pub pitch_hz: f32,
    /// Vocal tract: formants × this (1 an adult man, ~1.17 a woman, ~1.3 a child).
    pub formant: f32,
    /// Breath noise in the voice, 0..1.
    pub breath: f32,
    /// Speaking rate, × the normal ~6.5 syllables a second.
    pub rate: f32,
    /// Pitch range, × (0.6 a monotone, 1.4 lively).
    pub range: f32,
    /// Roughness (jitter and shimmer), 0..1: an old voice, a smoker's.
    pub rough: f32,
}

impl Default for VoiceProfile {
    fn default() -> Self {
        Self {
            pitch_hz: 115.0,
            formant: 1.0,
            breath: 0.12,
            rate: 1.0,
            range: 1.0,
            rough: 0.1,
        }
    }
}

impl VoiceProfile {
    /// A voice picked from a name, for speakers nobody has cast: stable for the name, half
    /// lower and half higher registers.
    pub fn from_name(name: &str) -> Self {
        let mut rng = Rng::new(hash(name.as_bytes()) | 1);
        let high = rng.chance(0.45);
        let (pitch, formant) = if high {
            (rng.range(180.0, 230.0), rng.range(1.12, 1.22))
        } else {
            (rng.range(92.0, 135.0), rng.range(0.94, 1.06))
        };
        Self {
            pitch_hz: pitch,
            formant,
            breath: rng.range(0.06, if high { 0.28 } else { 0.2 }),
            rate: rng.range(0.9, 1.1),
            range: rng.range(0.8, 1.25),
            rough: rng.range(0.02, 0.25),
        }
    }
}

impl VoiceProfile {
    /// A voice picked from a name for someone whose look is known: `sex` 0 female .. 1 male
    /// and `age` in years (an [`engine_world::Appearance`]'s), so a woman is never given a
    /// man's register or a child a grown man's. Stable for the name; the name still varies
    /// the voice within the register.
    pub fn from_look(name: &str, sex: f32, age: f32) -> Self {
        let mut rng = Rng::new(hash(name.as_bytes()) ^ 0x4C4F_4F4B | 1);
        let man = sex.clamp(0.0, 1.0);
        let lerp = |a: f32, b: f32| a + (b - a) * man;
        let mut v = Self {
            // Women about 165..230 Hz, men 90..135 Hz, someone in between in between.
            pitch_hz: lerp(rng.range(170.0, 228.0), rng.range(92.0, 135.0)),
            formant: lerp(rng.range(1.12, 1.22), rng.range(0.94, 1.06)),
            breath: lerp(rng.range(0.08, 0.28), rng.range(0.06, 0.2)),
            rate: rng.range(0.9, 1.1),
            range: rng.range(0.8, 1.25),
            rough: rng.range(0.02, 0.22),
        };
        let age = if age > 0.0 { age } else { 35.0 };
        if age < 15.0 {
            // A child: high and short-throated, more so the younger; a boy breaking at 13..15.
            let young = ((15.0 - age) / 9.0).clamp(0.0, 1.0);
            let breaking = if man > 0.5 {
                ((age - 12.5) / 2.5).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let child_hz = 230.0 + 70.0 * young;
            v.pitch_hz = child_hz + (v.pitch_hz - child_hz) * breaking;
            v.formant = (1.24 + 0.1 * young).max(v.formant);
            v.rate *= 1.05;
            v.rough *= 0.4;
        } else if age > 55.0 {
            // Old: rougher and breathier; a woman's voice drops, a man's rises a little.
            let old = ((age - 55.0) / 30.0).clamp(0.0, 1.0);
            v.rough = (v.rough + 0.3 * old).min(0.7);
            v.breath = (v.breath + 0.08 * old).min(0.45);
            v.pitch_hz *= lerp(1.0 - 0.12 * old, 1.0 + 0.06 * old);
            v.rate *= 1.0 - 0.1 * old;
        }
        v
    }
}

/// FNV-1a.
pub fn hash(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// How the mood bends the voice.
#[derive(Debug, Clone, Copy)]
struct Mood {
    semitones: f32,
    rate: f32,
    amp: f32,
    breath: f32,
    range: f32,
    tremolo: f32,
    voiced: bool,
    bright: f32,
}

fn mood(tag: &str) -> Mood {
    let base = Mood {
        semitones: 0.0,
        rate: 1.0,
        amp: 1.0,
        breath: 0.0,
        range: 1.0,
        tremolo: 0.0,
        voiced: true,
        bright: 1.0,
    };
    match tag.trim_start_matches('#') {
        "angry" => Mood {
            semitones: 1.5,
            rate: 1.08,
            amp: 1.35,
            range: 1.2,
            bright: 1.35,
            ..base
        },
        "afraid" => Mood {
            semitones: 3.0,
            rate: 1.15,
            breath: 0.2,
            tremolo: 0.6,
            ..base
        },
        "sad" => Mood {
            semitones: -1.5,
            rate: 0.85,
            amp: 0.8,
            breath: 0.25,
            range: 0.6,
            bright: 0.8,
            ..base
        },
        "happy" => Mood {
            semitones: 1.5,
            rate: 1.05,
            range: 1.4,
            bright: 1.1,
            ..base
        },
        "pained" => Mood {
            semitones: 1.0,
            rate: 0.9,
            breath: 0.35,
            range: 1.3,
            ..base
        },
        "whisper" => Mood {
            rate: 0.95,
            amp: 0.55,
            voiced: false,
            range: 0.0,
            ..base
        },
        "shout" => Mood {
            semitones: 4.0,
            rate: 0.95,
            amp: 1.7,
            range: 1.3,
            bright: 1.5,
            ..base
        },
        _ => base,
    }
}

/// Formants F1..F3 of a man's vowel, Hz (Peterson & Barney).
fn vowel(c: char) -> [f32; 3] {
    match c {
        'a' => [730.0, 1_090.0, 2_440.0],
        'e' => [530.0, 1_840.0, 2_480.0],
        'i' | 'y' => [300.0, 2_200.0, 2_960.0],
        'o' => [570.0, 840.0, 2_410.0],
        'u' => [330.0, 900.0, 2_240.0],
        'å' | 'ø' | 'ö' => [460.0, 1_300.0, 2_350.0],
        'æ' | 'ä' => [660.0, 1_720.0, 2_410.0],
        'ü' => [300.0, 1_650.0, 2_250.0],
        _ => [500.0, 1_500.0, 2_500.0],
    }
}

fn is_vowel(c: char) -> bool {
    matches!(
        c,
        'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'å' | 'ø' | 'ö' | 'æ' | 'ä' | 'ü' | 'é' | 'á'
    )
}

fn base_vowel(c: char) -> char {
    match c {
        'é' => 'e',
        'á' => 'a',
        c => c,
    }
}

/// One stretch of the line.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    /// Silence (a pause, a plosive's closure).
    Gap,
    /// Voiced, mouth open on a vowel gliding from `from` to `to`.
    Vowel { from: [f32; 3], to: [f32; 3] },
    /// Voiced with the mouth closed or nearly (m, n, l, r, w, the murmur between words).
    Hum { f1: f32, f2: f32 },
    /// A plosive's release: a short noise burst around `hz`.
    Burst { hz: f32 },
    /// Turbulence through a narrowing at `hz` (bandwidth `bw`); `voiced` adds the buzz (v, z).
    Hiss {
        hz: f32,
        bw: f32,
        gain: f32,
        voiced: bool,
    },
    /// Breath through the next vowel's shape (h).
    Breath,
}

#[derive(Debug, Clone, Copy)]
struct Seg {
    part: Part,
    secs: f32,
    /// Pitch at the start and the end, semitones from the speaker's pitch.
    st0: f32,
    st1: f32,
    amp: f32,
}

/// Onset consonants, vowel group, coda consonants (a space marks the word's end), stressed.
type Syllable = (Vec<char>, Vec<char>, Vec<char>, bool);

/// Seconds a stand-in voice takes to say `text`, as [`Babble::new`] will.
pub fn babble_secs(text: &str, profile: &VoiceProfile, mood_tag: &str) -> f32 {
    plan(text, profile, mood_tag, line_seed(text, profile))
        .iter()
        .map(|s| s.secs)
        .sum()
}

/// The seed a line is said with: the same speaker and words sound the same every time.
fn line_seed(text: &str, profile: &VoiceProfile) -> u64 {
    hash(text.as_bytes()) ^ hash(&profile.pitch_hz.to_le_bytes()).rotate_left(17)
}

/// The line as a list of segments.
fn plan(text: &str, profile: &VoiceProfile, mood_tag: &str, seed: u64) -> Vec<Seg> {
    let m = mood(mood_tag);
    let mut rng = Rng::new(seed | 1);
    let rate = (profile.rate * m.rate).clamp(0.4, 2.5);
    let range = profile.range * m.range;
    let t = |s: f32| s / rate;
    let lower = text.to_lowercase();
    let mut segs: Vec<Seg> = Vec::new();

    // Phrases end at punctuation; each has its own declination and ending.
    let mut phrases: Vec<(String, char)> = Vec::new();
    let mut cur = String::new();
    for c in lower.chars() {
        if matches!(c, '.' | ',' | '?' | '!' | ';' | ':' | '…' | '—') {
            if cur.trim().chars().any(|c| c.is_alphanumeric()) {
                phrases.push((std::mem::take(&mut cur), c));
            } else {
                cur.clear();
            }
        } else {
            cur.push(c);
        }
    }
    if cur.trim().chars().any(|c| c.is_alphanumeric()) {
        phrases.push((cur, '.'));
    }

    for (pi, (phrase, end)) in phrases.iter().enumerate() {
        let words: Vec<Vec<char>> = phrase
            .split(|c: char| c.is_whitespace() || c == '-')
            .map(|w| {
                w.chars()
                    .filter(|c| c.is_alphanumeric())
                    .collect::<Vec<_>>()
            })
            .filter(|w| !w.is_empty())
            .collect();
        // Syllables per word: (onset consonants, vowel group, coda consonants).
        let mut sylls: Vec<Syllable> = Vec::new();
        for w in &words {
            let w: Vec<char> = if w.iter().all(|c| c.is_ascii_digit()) {
                // A number: a few syllables of murmur.
                "nambe".chars().collect()
            } else {
                w.clone()
            };
            let mut i = 0;
            let mut first = true;
            let start = sylls.len();
            while i < w.len() {
                let mut onset = Vec::new();
                while i < w.len() && !is_vowel(w[i]) {
                    onset.push(w[i]);
                    i += 1;
                }
                let mut nucleus = Vec::new();
                while i < w.len() && is_vowel(w[i]) {
                    nucleus.push(base_vowel(w[i]));
                    i += 1;
                }
                if nucleus.is_empty() {
                    // Trailing consonants: the last syllable's coda (or a word of none).
                    if let Some(last) = sylls.get_mut(start..).and_then(|s| s.last_mut()) {
                        last.2 = onset;
                    } else {
                        sylls.push((onset, vec!['ə'], vec![], true));
                    }
                    break;
                }
                // A silent final e ("make", "stone") is not a syllable.
                if !first
                    && i == w.len()
                    && nucleus == ['e']
                    && onset.len() == 1
                    && let Some(last) = sylls.last_mut()
                {
                    last.2 = onset;
                    break;
                }
                sylls.push((onset, nucleus, vec![], first));
                first = false;
            }
            // Word boundary marker: the next syllable is a new word.
            if let Some(last) = sylls.last_mut() {
                last.2.push(' ');
            }
        }
        let n = sylls.len().max(1);
        let exclaim = *end == '!';
        let question = *end == '?';
        let shift = m.semitones + if exclaim { 1.5 } else { 0.0 };
        let amp = m.amp * if exclaim { 1.25 } else { 1.0 };
        for (si, (onset, nucleus, coda, stressed)) in sylls.iter().enumerate() {
            let x = si as f32 / n as f32;
            let last = si + 1 == n;
            let mut st = shift + range * (1.0 - 2.5 * x);
            if *stressed {
                st += 1.5 * range;
            }
            st += rng.range(-0.8, 0.8) * range.min(1.2);
            let st_end = if last {
                if question {
                    st + 5.0 * range.max(0.5)
                } else if *end == ',' {
                    st + 0.5
                } else {
                    st - 4.0 * range.max(0.4)
                }
            } else {
                st - 0.4
            };
            let v0 = vowel(nucleus[0]);
            let v1 = vowel(*nucleus.last().unwrap_or(&nucleus[0]));
            for &c in onset {
                consonant(&mut segs, c, st, amp, t, &mut rng, Some(v0));
            }
            let mut len = if *stressed { 0.13 } else { 0.1 };
            if last {
                len = if question || exclaim { 0.2 } else { 0.18 };
            }
            if nucleus.len() > 1 {
                len += 0.04;
            }
            if mood_tag.contains("shout") {
                len *= 1.2;
            }
            segs.push(Seg {
                part: Part::Vowel { from: v0, to: v1 },
                secs: t(len * rng.range(0.9, 1.12)),
                st0: st,
                st1: st_end,
                amp,
            });
            let mut word_end = false;
            for &c in coda {
                if c == ' ' {
                    word_end = true;
                } else {
                    consonant(&mut segs, c, st_end, amp * 0.8, t, &mut rng, None);
                }
            }
            if word_end && !last {
                // The mouth closes between words: a soft hum or a breath of silence.
                if rng.chance(0.45) {
                    segs.push(Seg {
                        part: Part::Hum {
                            f1: 260.0,
                            f2: 1_000.0,
                        },
                        secs: t(0.035),
                        st0: st_end,
                        st1: st_end,
                        amp: amp * 0.25,
                    });
                } else {
                    segs.push(gap(t(rng.range(0.025, 0.06))));
                }
            }
        }
        if pi + 1 < phrases.len() {
            let pause = match end {
                ',' | '—' => 0.2,
                ';' | ':' => 0.28,
                _ => 0.38,
            };
            segs.push(gap(t(pause * rng.range(0.85, 1.2))));
        }
    }
    if segs.is_empty() {
        segs.push(gap(0.3));
    }
    // A breath of tail so the last syllable's release isn't cut.
    segs.push(gap(0.06));
    if !m.voiced {
        for s in &mut segs {
            if let Part::Vowel { .. } | Part::Hum { .. } = s.part {
                s.amp *= 0.9;
            }
        }
    }
    segs
}

fn gap(secs: f32) -> Seg {
    Seg {
        part: Part::Gap,
        secs,
        st0: 0.0,
        st1: 0.0,
        amp: 0.0,
    }
}

fn consonant(
    segs: &mut Vec<Seg>,
    c: char,
    st: f32,
    amp: f32,
    t: impl Fn(f32) -> f32,
    rng: &mut Rng,
    next: Option<[f32; 3]>,
) {
    let seg = |part, secs: f32, amp: f32| Seg {
        part,
        secs: t(secs),
        st0: st,
        st1: st,
        amp,
    };
    let _ = next;
    match c {
        'p' | 'b' | 't' | 'd' | 'k' | 'g' | 'c' | 'q' => {
            let hz = match c {
                'p' | 'b' => 900.0,
                't' | 'd' => 3_600.0,
                _ => 1_900.0,
            };
            let voiced = matches!(c, 'b' | 'd' | 'g');
            segs.push(if voiced {
                seg(
                    Part::Hum {
                        f1: 200.0,
                        f2: 900.0,
                    },
                    0.035,
                    amp * 0.18,
                )
            } else {
                gap(t(0.045))
            });
            segs.push(seg(Part::Burst { hz }, 0.018, amp * 0.5));
        }
        'x' => {
            segs.push(gap(t(0.04)));
            segs.push(seg(Part::Burst { hz: 1_900.0 }, 0.016, amp * 0.5));
            segs.push(seg(
                Part::Hiss {
                    hz: 5_500.0,
                    bw: 2_500.0,
                    gain: 0.25,
                    voiced: false,
                },
                0.06,
                amp,
            ));
        }
        // The hissing sounds are the harsh part of a babble: kept short and soft.
        's' | 'z' | 'ç' => segs.push(seg(
            Part::Hiss {
                hz: 5_800.0,
                bw: 2_800.0,
                gain: 0.22,
                voiced: c == 'z',
            },
            0.065,
            amp,
        )),
        'f' | 'v' => segs.push(seg(
            Part::Hiss {
                hz: 3_500.0,
                bw: 4_000.0,
                gain: 0.3,
                voiced: c == 'v',
            },
            0.06,
            amp,
        )),
        'j' => segs.push(seg(
            Part::Hum {
                f1: 280.0,
                f2: 2_100.0,
            },
            0.05,
            amp * 0.6,
        )),
        'h' => segs.push(seg(Part::Breath, 0.05, amp * 0.5)),
        'm' => segs.push(seg(
            Part::Hum {
                f1: 250.0,
                f2: 1_100.0,
            },
            0.06,
            amp * 0.45,
        )),
        'n' => segs.push(seg(
            Part::Hum {
                f1: 250.0,
                f2: 1_600.0,
            },
            0.055,
            amp * 0.45,
        )),
        'l' => segs.push(seg(
            Part::Hum {
                f1: 360.0,
                f2: 1_200.0,
            },
            0.045,
            amp * 0.6,
        )),
        'r' => segs.push(seg(
            Part::Hum {
                f1: 420.0,
                f2: 1_250.0,
            },
            0.045,
            amp * 0.6,
        )),
        'w' => segs.push(seg(
            Part::Hum {
                f1: 300.0,
                f2: 700.0,
            },
            0.04,
            amp * 0.55,
        )),
        _ if c.is_alphabetic() && rng.chance(0.5) => segs.push(gap(t(0.03))),
        _ => {}
    }
}

/// Klatt's digital resonator: unity gain at DC, a peak at `f` of width `bw`.
#[derive(Debug, Clone, Copy, Default)]
struct Resonator {
    a: f32,
    b: f32,
    c: f32,
    y1: f32,
    y2: f32,
}

impl Resonator {
    fn set(&mut self, fs: f32, f: f32, bw: f32) {
        let f = f.clamp(50.0, 0.45 * fs);
        let r = (-std::f32::consts::PI * bw / fs).exp();
        self.c = -r * r;
        self.b = 2.0 * r * (TAU * f / fs).cos();
        self.a = 1.0 - self.b - self.c;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.a * x + self.b * self.y1 + self.c * self.y2;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// A line said by a stand-in voice. Mono.
pub struct Babble {
    fs: f32,
    segs: Vec<Seg>,
    seg: usize,
    /// Samples into the current segment and its length.
    at: usize,
    len: usize,
    profile: VoiceProfile,
    mood: Mood,
    rng: Rng,
    // Smoothed state.
    formants: [f32; 3],
    open: f32,
    voicing: f32,
    noise_amp: f32,
    amp: f32,
    phase: f32,
    /// Glottal flow at the last sample (the source is its slope).
    flow: f32,
    tract: [Resonator; 5],
    hiss: [Biquad; 2],
    hiss_target: (f32, f32, f32),
    hiss_amp: f32,
    burst: Biquad,
    /// Breath noise is brighter than the buzz: a gentle high-pass.
    breath_hp: Biquad,
    /// Takes off the thump of each syllable's onset below the voice (a vocal mic's low cut).
    low_cut: Biquad,
    trem: f32,
    jitter: f32,
    shimmer: f32,
    retune: u32,
}

impl Babble {
    /// `seed` 0 picks one from the speaker and text, so a line always sounds the same.
    pub fn new(fs: f32, text: &str, profile: VoiceProfile, mood_tag: &str, seed: u64) -> Self {
        let seed = if seed == 0 {
            line_seed(text, &profile)
        } else {
            seed
        };
        let segs = plan(text, &profile, mood_tag, seed);
        let mut s = Self {
            fs,
            len: 0,
            segs,
            seg: 0,
            at: 0,
            profile,
            mood: mood(mood_tag),
            rng: Rng::new(seed.rotate_left(7) | 1),
            formants: [500.0, 1_500.0, 2_500.0],
            open: 0.0,
            voicing: 0.0,
            noise_amp: 0.0,
            amp: 0.0,
            phase: 0.0,
            flow: 0.0,
            tract: [Resonator::default(); 5],
            hiss: [Biquad::bandpass(fs, 5_000.0, 1.5); 2],
            hiss_target: (5_000.0, 2_000.0, 0.0),
            hiss_amp: 0.0,
            burst: Biquad::bandpass(fs, 2_000.0, 1.2),
            breath_hp: Biquad::highpass(fs, 900.0, 0.7),
            low_cut: Biquad::highpass(fs, (profile.pitch_hz * 0.7).clamp(60.0, 140.0), 0.7),
            trem: 0.0,
            jitter: 0.0,
            shimmer: 1.0,
            retune: 0,
        };
        s.len = s.seg_len(0);
        s
    }

    /// How long the line takes, seconds.
    pub fn secs(&self) -> f32 {
        self.segs.iter().map(|s| s.secs).sum()
    }

    fn seg_len(&self, i: usize) -> usize {
        self.segs.get(i).map_or(0, |s| (s.secs * self.fs) as usize)
    }

    fn retune(&mut self) {
        let fs = self.fs;
        let k = self.profile.formant;
        let bright = self.mood.bright;
        // F4, F5 fixed for the speaker; bandwidths narrower when the voice is bright.
        let f = [
            self.formants[0] * k,
            self.formants[1] * k,
            self.formants[2] * k,
            3_400.0 * k,
            4_300.0 * k,
        ];
        let bw = [70.0, 95.0, 140.0, 250.0, 320.0];
        for (i, r) in self.tract.iter_mut().enumerate() {
            r.set(
                fs,
                f[i],
                bw[i] / bright.max(0.5) * (1.0 + 0.6 * (1.0 - self.open)),
            );
        }
        let (hz, w, _) = self.hiss_target;
        let f = Biquad::bandpass(fs, hz * k.sqrt(), (hz / w.max(100.0)).clamp(0.5, 8.0));
        for r in &mut self.hiss {
            r.retune(f);
        }
    }
}

impl Sound for Babble {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let mut n = 0;
        let base = self.profile.pitch_hz.max(40.0);
        let breath = (self.profile.breath + self.mood.breath).clamp(0.0, 1.0);
        let rough = self.profile.rough.clamp(0.0, 1.0);
        // Smoothing per sample: ~25 ms glides between articulations, ~6 ms amplitude.
        let kf = 1.0 - (-1.0 / (0.022 * fs)).exp();
        let ka = 1.0 - (-1.0 / (0.006 * fs)).exp();
        for o in out.iter_mut() {
            while self.at >= self.len {
                self.seg += 1;
                self.at = 0;
                if self.seg >= self.segs.len() {
                    return n;
                }
                self.len = self.seg_len(self.seg);
                if let Part::Burst { hz } = self.segs[self.seg].part {
                    self.burst
                        .retune(Biquad::bandpass(fs, hz * self.profile.formant.sqrt(), 1.2));
                }
            }
            let s = self.segs[self.seg];
            let x = self.at as f32 / self.len.max(1) as f32;
            // Targets for this segment.
            let (tf, open, voiced, noise, hiss) = match s.part {
                Part::Gap => (self.formants, self.open * 0.5, 0.0, 0.0, 0.0),
                Part::Vowel { from, to } => {
                    let y = (x * 1.4 - 0.2).clamp(0.0, 1.0);
                    let f = [
                        from[0] + (to[0] - from[0]) * y,
                        from[1] + (to[1] - from[1]) * y,
                        from[2] + (to[2] - from[2]) * y,
                    ];
                    (f, 1.0, 1.0, breath * 0.35, 0.0)
                }
                Part::Hum { f1, f2 } => ([f1, f2, 2_500.0], 0.35, 1.0, breath * 0.15, 0.0),
                Part::Burst { .. } => (self.formants, 0.6, 0.0, 0.0, 0.0),
                Part::Hiss {
                    hz,
                    bw,
                    gain,
                    voiced,
                } => {
                    self.hiss_target = (hz, bw, gain);
                    (
                        self.formants,
                        0.3,
                        if voiced { 0.4 } else { 0.0 },
                        0.0,
                        gain,
                    )
                }
                Part::Breath => (self.formants, 0.8, 0.0, 0.5, 0.0),
            };
            let voiced = if self.mood.voiced { voiced } else { 0.0 };
            let noise = if self.mood.voiced {
                noise
            } else {
                // Whisper: breath through the vowel shapes.
                noise.max(voiced_whisper(s.part))
            };
            for (f, t) in self.formants.iter_mut().zip(tf) {
                *f += (t - *f) * kf;
            }
            self.open += (open - self.open) * kf;
            self.voicing += (voiced - self.voicing) * ka;
            self.noise_amp += (noise - self.noise_amp) * ka;
            self.hiss_amp += (hiss - self.hiss_amp) * ka;
            self.amp += (s.amp - self.amp) * ka;
            self.retune += 1;
            if self.retune >= 32 {
                self.retune = 0;
                self.retune();
            }

            // Pitch: the segment's contour, tremolo when afraid, jitter when rough.
            let st = s.st0 + (s.st1 - s.st0) * x;
            self.trem += 5.5 / fs;
            let trem = self.mood.tremolo * (TAU * self.trem).sin();
            let f0 = base * 2f32.powf((st + trem + self.jitter) / 12.0);

            // Glottal source: the slope of a Rosenberg flow pulse (opening 40 % of the period,
            // closing 16 %, shut the rest); its sharp closure is where the voice's harmonics
            // come from, and taking the slope is the lips' radiation already.
            let dphi = f0 / fs;
            self.phase += dphi;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                self.jitter = rough * 0.25 * self.rng.range(-1.0, 1.0);
                self.shimmer = 1.0 + rough * 0.3 * self.rng.range(-1.0, 1.0);
            }
            let (open_q, close_q) = (0.4, 0.16 / self.mood.bright.max(0.6));
            let ph = self.phase;
            let flow = if ph < open_q {
                0.5 * (1.0 - (std::f32::consts::PI * ph / open_q).cos())
            } else if ph < open_q + close_q {
                (std::f32::consts::FRAC_PI_2 * (ph - open_q) / close_q).cos()
            } else {
                0.0
            };
            let slope = (flow - self.flow) / dphi.max(1e-5);
            self.flow = flow;
            let white = self.rng.white();
            let breath_n = self.breath_hp.process(white) * (0.5 + 0.5 * flow);
            let src = slope * self.voicing * self.shimmer * VOICED_GAIN
                + breath_n * self.noise_amp * BREATH_GAIN;
            let mut v = src;
            for r in &mut self.tract {
                v = r.process(v);
            }
            v *= 0.4 + 0.6 * self.open;
            // Fricative turbulence and plosive bursts are added after the tract.
            if self.hiss_amp > 1e-4 {
                let mut h = white;
                for r in &mut self.hiss {
                    h = r.process(h);
                }
                v += h * self.hiss_amp * HISS_GAIN;
            }
            if let Part::Burst { .. } = s.part {
                let env = (1.0 - x).powi(2);
                v += self.burst.process(white) * env * BURST_GAIN;
            }
            *o = soft_clip(self.low_cut.process(v) * self.amp);
            self.at += 1;
            n += 1;
        }
        n
    }
}

/// Level of the buzz, the breath, the hiss and the bursts (tuned so a calm line sits near
/// -22 dBFS RMS with peaks under -3 dBFS).
const VOICED_GAIN: f32 = 0.016;
const BREATH_GAIN: f32 = 0.15;
const HISS_GAIN: f32 = 0.15;
const BURST_GAIN: f32 = 0.35;

#[inline]
fn soft_clip(x: f32) -> f32 {
    if x.abs() < 0.7 {
        x
    } else {
        x.signum() * (0.7 + 0.3 * ((x.abs() - 0.7) / 0.3).tanh())
    }
}

fn voiced_whisper(p: Part) -> f32 {
    match p {
        Part::Vowel { .. } => 0.8,
        Part::Hum { .. } => 0.25,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(b: &mut Babble) -> Vec<f32> {
        let mut out = Vec::new();
        let mut buf = vec![0.0; 512];
        loop {
            let n = b.fill(&mut buf);
            out.extend_from_slice(&buf[..n]);
            if n < buf.len() {
                return out;
            }
        }
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// Zero crossings per second of the low band: a rough pitch for a voiced stretch.
    fn pitch(x: &[f32]) -> f32 {
        let mut lp = [0.0f32; 4];
        let k = 1.0 - (-TAU * 250.0 / FS).exp();
        let mut last = 0.0f32;
        let mut n = 0;
        for &s in x {
            let mut v = s;
            for l in &mut lp {
                *l += (v - *l) * k;
                v = *l;
            }
            if (v > 0.0) != (last > 0.0) {
                n += 1;
            }
            last = v;
        }
        n as f32 / 2.0 / (x.len() as f32 / FS)
    }

    #[test]
    fn a_look_sets_the_register_whatever_the_name() {
        for name in [
            "Wenna Kell",
            "Hesse Holm",
            "Brannoc Tull",
            "Kit Fenn",
            "Ama Brisk",
        ] {
            let her = VoiceProfile::from_look(name, 0.0, 40.0);
            let him = VoiceProfile::from_look(name, 1.0, 40.0);
            let child = VoiceProfile::from_look(name, 0.0, 8.0);
            assert!(her.pitch_hz > 165.0 && her.formant > 1.1, "{name}: {her:?}");
            assert!(him.pitch_hz < 140.0 && him.formant < 1.1, "{name}: {him:?}");
            assert!(
                child.pitch_hz > 250.0 && child.formant > 1.25,
                "{name}: {child:?}"
            );
            assert_eq!(her, VoiceProfile::from_look(name, 0.0, 40.0), "stable");
        }
    }

    #[test]
    fn a_line_lasts_as_long_as_it_says_and_is_never_silent_or_clipped() {
        let p = VoiceProfile::default();
        let text = "Board's on the rail by the door. Take what you can carry, and mind the dog.";
        let mut b = Babble::new(FS, text, p, "", 0);
        let secs = b.secs();
        let out = render(&mut b);
        let got = out.len() as f32 / FS;
        assert!((got - secs).abs() < 0.05, "{got} vs {secs}");
        // Roughly natural speed: 6-9 syllables a second for ~20 syllables.
        assert!((2.4..6.0).contains(&secs), "{secs}");
        let level = 20.0 * rms(&out).log10();
        assert!((-30.0..-12.0).contains(&level), "level {level:.1} dBFS");
        let peak = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(
            peak < 0.99 && out.iter().all(|v| v.is_finite()),
            "peak {peak}"
        );
        assert_eq!(babble_secs(text, &p, ""), secs);
    }

    #[test]
    fn the_same_line_sounds_the_same_and_speakers_differ() {
        let p = VoiceProfile::default();
        let a = render(&mut Babble::new(FS, "Hello there.", p, "", 0));
        let b = render(&mut Babble::new(FS, "Hello there.", p, "", 0));
        assert_eq!(a, b);
        let high = VoiceProfile {
            pitch_hz: 210.0,
            formant: 1.17,
            ..p
        };
        let low_p = pitch(&render(&mut Babble::new(FS, "Aaaa aaaa aaaa.", p, "", 0)));
        let high_p = pitch(&render(&mut Babble::new(
            FS,
            "Aaaa aaaa aaaa.",
            high,
            "",
            0,
        )));
        assert!(high_p > low_p * 1.4, "{low_p} {high_p}");
        assert_ne!(
            VoiceProfile::from_name("Ostrow"),
            VoiceProfile::from_name("Kit Fenn")
        );
    }

    #[test]
    fn questions_rise_and_statements_fall() {
        let p = VoiceProfile::default();
        let tail = |text: &str| {
            let segs = plan(text, &p, "", 7);
            let last = segs
                .iter()
                .rev()
                .find(|s| matches!(s.part, Part::Vowel { .. }))
                .copied()
                .unwrap();
            last.st1 - last.st0
        };
        assert!(tail("You came by the road?") > 3.0);
        assert!(tail("You came by the road.") < -2.0);
    }

    #[test]
    fn moods_change_the_voice() {
        let p = VoiceProfile::default();
        let text = "Get out of my barn, now.";
        let calm = rms(&render(&mut Babble::new(FS, text, p, "", 0)));
        let shout = rms(&render(&mut Babble::new(FS, text, p, "shout", 0)));
        let whisper = rms(&render(&mut Babble::new(FS, text, p, "whisper", 0)));
        assert!(
            shout > calm * 1.3 && whisper < calm,
            "{calm} {shout} {whisper}"
        );
        assert!(babble_secs(text, &p, "sad") > babble_secs(text, &p, "afraid"));
    }
}
