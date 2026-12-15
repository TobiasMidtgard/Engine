//! Sung and shouted voices: a glottal pulse through five formant resonators (Klatt's cascade,
//! as the stand-in speech of [`crate::babble`]) that holds a pitch and a vowel as long as a
//! note lasts. Untrained voices: no singer's formant, a little breath, a wobble rather than a
//! vibrato, a scoop up into a note now and then, and (drunk) wide of the note and late.
//!
//! A [`Singer`] is driven a note at a time ([`Singer::sing`], [`Singer::hush`]) and gives one
//! sample at a time ([`Singer::sample`]); the tunes, choruses and crowds in `merry.rs` drive
//! several.

use std::f32::consts::{PI, TAU};

use crate::dsp::{Biquad, Noise};

/// Vowels: F1, F2, F3 of a man's voice (Peterson and Barney, 1952).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vowel {
    A,
    E,
    I,
    O,
    U,
    /// The schwa of "uh".
    Uh,
    /// The lips shut: a hum through the nose ("mm"), quiet above its low resonance.
    M,
}

impl Vowel {
    pub fn formants(self) -> [f32; 3] {
        match self {
            Vowel::A => [730.0, 1_090.0, 2_440.0],
            Vowel::E => [530.0, 1_840.0, 2_480.0],
            Vowel::I => [390.0, 1_990.0, 2_550.0],
            Vowel::O => [570.0, 840.0, 2_410.0],
            Vowel::U => [440.0, 1_020.0, 2_240.0],
            Vowel::Uh => [640.0, 1_190.0, 2_390.0],
            Vowel::M => [250.0, 1_350.0, 2_300.0],
        }
    }
}

/// How a sung syllable begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Onset {
    /// Straight into the vowel (a slur from the last note).
    None,
    /// "l": the tongue up, the vowel opening out of it.
    L,
    /// "n" or "m": a hum first.
    N,
    /// "h": breath first.
    H,
    /// "d": a short closure and a tap.
    D,
    /// "f": a hiss first.
    F,
}

/// A syllable: how it starts and its vowel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Syllable(pub Onset, pub Vowel);

/// A few common vocables ("la", "hey", "ho", "fa", "dum", "di", "na", "oh").
pub fn syllable(s: &str) -> Syllable {
    use Onset::*;
    use Vowel::*;
    match s {
        "la" => Syllable(L, A),
        "lo" => Syllable(L, O),
        "li" => Syllable(L, I),
        "le" => Syllable(L, E),
        "hey" => Syllable(H, E),
        "ho" => Syllable(H, O),
        "ha" => Syllable(H, A),
        "fa" => Syllable(F, A),
        "dum" => Syllable(D, Uh),
        "di" => Syllable(D, I),
        "do" => Syllable(D, O),
        "na" => Syllable(N, A),
        "no" => Syllable(N, O),
        "oh" => Syllable(None, O),
        "oo" => Syllable(None, U),
        "ah" => Syllable(None, A),
        "uh" => Syllable(None, Uh),
        "eh" => Syllable(None, E),
        "mm" => Syllable(None, M),
        "hm" => Syllable(H, M),
        _ => spelled(s),
    }
}

/// Any other word as sung: its first letter's onset and its first vowel ("cheer" is an F
/// onset on I, "lord" an L on O); "la" when it has no vowel.
fn spelled(s: &str) -> Syllable {
    use Onset::*;
    use Vowel::*;
    let w = s.to_ascii_lowercase();
    let onset = match w.chars().next() {
        Some('l' | 'r' | 'w' | 'y') => L,
        Some('n' | 'm') => N,
        Some('h') => H,
        Some('d' | 't' | 'b' | 'p' | 'g' | 'k' | 'c' | 'j' | 'q') => D,
        Some('f' | 'v' | 's' | 'z' | 'x') => F,
        _ => None,
    };
    let vowel = if w.contains("ee") || w.contains("ea") {
        Some(I)
    } else {
        w.chars().find_map(|c| match c {
            'a' => Some(A),
            'e' => Some(E),
            'i' | 'y' => Some(I),
            'o' => Some(O),
            'u' => Some(Uh),
            _ => Option::None,
        })
    };
    match vowel {
        Some(v) => Syllable(onset, v),
        Option::None => Syllable(L, A),
    }
}

/// Klatt's digital resonator: unity gain at DC, a peak at `f` of width `bw`.
#[derive(Debug, Clone, Copy, Default)]
struct Formant {
    a: f32,
    b: f32,
    c: f32,
    y1: f32,
    y2: f32,
}

impl Formant {
    fn set(&mut self, fs: f32, f: f32, bw: f32) {
        let f = f.clamp(50.0, 0.45 * fs);
        let r = (-PI * bw / fs).exp();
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

/// Who sings: register and tract.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Throat {
    /// Formants × this (1 a man, ~1.17 a woman, ~1.3 a child).
    pub tract: f32,
    /// Breath in the voice, 0..1.
    pub breath: f32,
    /// Jitter and shimmer, 0..1.
    pub rough: f32,
    /// Pressed and bright (shouting, singing out), 0..1.
    pub press: f32,
}

impl Throat {
    /// A voice picked from a seed: men and women about half and half.
    pub fn of(seed: u64) -> (Self, bool) {
        let mut r = Noise::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let woman = r.chance(0.45);
        (
            Self {
                tract: if woman {
                    r.range(1.12, 1.22)
                } else {
                    r.range(0.94, 1.05)
                },
                breath: r.range(0.05, 0.25),
                rough: r.range(0.05, 0.4),
                press: r.range(0.3, 0.7),
            },
            woman,
        )
    }
}

impl Throat {
    /// A voice for someone whose look is known, `look` (sex 0 female .. 1 male, age in years):
    /// a woman's throat for a woman, a child's for a child; picked from the seed otherwise.
    /// Whether it is a high voice (a woman's or a child's).
    pub fn of_look(seed: u64, look: Option<(f32, f32)>) -> (Self, bool) {
        let (mut t, woman) = Self::of(seed);
        let Some((sex, age)) = look else {
            return (t, woman);
        };
        let mut r = Noise::new(seed.wrapping_mul(0x2545_F491_4F6C_DD1D) | 1);
        let woman = sex < 0.5;
        t.tract = if age > 0.0 && age < 14.0 {
            r.range(1.28, 1.38)
        } else if woman {
            r.range(1.12, 1.22)
        } else {
            r.range(0.94, 1.05)
        };
        if age > 60.0 {
            t.rough = (t.rough + 0.25).min(0.9);
        }
        (t, woman || (age > 0.0 && age < 14.0))
    }
}

/// One voice holding notes. Mono, about -18 dBFS RMS on an open vowel at `loud` 1.
pub struct Singer {
    fs: f32,
    pub throat: Throat,
    rng: Noise,
    tract: [Formant; 5],
    /// Smoothed state.
    f0: f32,
    target_f0: f32,
    formants: [f32; 3],
    target_formants: [f32; 3],
    amp: f32,
    target_amp: f32,
    voicing: f32,
    target_voicing: f32,
    noise: f32,
    target_noise: f32,
    hiss: f32,
    target_hiss: f32,
    hiss_band: Biquad,
    breath_hp: Biquad,
    low_cut: Biquad,
    /// The onset still to come: (samples left, what happens after it).
    onset_left: u32,
    after: Option<([f32; 3], f32)>,
    /// Glides in samples' time constants.
    kf: f32,
    ka: f32,
    kp: f32,
    phase: f32,
    flow: f32,
    jitter: f32,
    shimmer: f32,
    wobble: f32,
    /// Samples into the held note (for the wobble's onset).
    held: u32,
    retune: u32,
}

impl Singer {
    pub fn new(fs: f32, throat: Throat, seed: u64) -> Self {
        let mut s = Self {
            fs,
            throat,
            rng: Noise::new(seed | 1),
            tract: [Formant::default(); 5],
            f0: 150.0,
            target_f0: 150.0,
            formants: Vowel::Uh.formants(),
            target_formants: Vowel::Uh.formants(),
            amp: 0.0,
            target_amp: 0.0,
            voicing: 0.0,
            target_voicing: 0.0,
            noise: 0.0,
            target_noise: 0.0,
            hiss: 0.0,
            target_hiss: 0.0,
            hiss_band: Biquad::bandpass(fs, 6_000.0, 1.0),
            breath_hp: Biquad::highpass(fs, 900.0, 0.7),
            low_cut: Biquad::highpass(fs, 90.0, 0.7),
            onset_left: 0,
            after: None,
            kf: 1.0 - (-1.0 / (0.03 * fs)).exp(),
            ka: 1.0 - (-1.0 / (0.012 * fs)).exp(),
            kp: 1.0 - (-1.0 / (0.04 * fs)).exp(),
            phase: 0.0,
            flow: 0.0,
            jitter: 0.0,
            shimmer: 1.0,
            wobble: seed as f32 % 7.0,
            held: 0,
            retune: 0,
        };
        s.retune();
        s
    }

    /// Begin a note: pitch, syllable, loudness 0..1. `scoop` semitones below to slide up from
    /// (0 for none); `slur` keeps the voice going from the last note (no onset).
    pub fn sing(&mut self, hz: f32, syl: Syllable, loud: f32, scoop: f32, slur: bool) {
        let k = self.throat.tract;
        let v = syl.1.formants().map(|f| f * k);
        let start_hz = hz * 2f32.powf(-scoop.max(0.0) / 12.0);
        // From silence the pitch starts at the note (or its scoop), not glides from the last.
        if self.amp < 0.02 || scoop > 0.0 {
            self.f0 = start_hz;
        }
        self.target_f0 = hz;
        self.held = 0;
        let ms = |m: f32| (m * 0.001 * self.fs) as u32;
        let onset = if slur { Onset::None } else { syl.0 };
        match onset {
            Onset::None => {
                self.target_formants = v;
                self.target_amp = loud;
                self.target_voicing = 1.0;
                self.target_noise = self.throat.breath * 0.4;
                self.target_hiss = 0.0;
                self.after = None;
                self.onset_left = 0;
            }
            Onset::L => {
                self.target_formants = [360.0 * k, 1_300.0 * k, 2_700.0 * k];
                self.formants = self.target_formants;
                self.target_amp = loud * 0.55;
                self.target_voicing = 1.0;
                self.target_noise = 0.0;
                self.onset_left = ms(45.0);
                self.after = Some((v, loud));
            }
            Onset::N => {
                self.target_formants = [260.0 * k, 1_400.0 * k, 2_300.0 * k];
                self.formants = self.target_formants;
                self.target_amp = loud * 0.35;
                self.target_voicing = 1.0;
                self.target_noise = 0.0;
                self.onset_left = ms(55.0);
                self.after = Some((v, loud));
            }
            Onset::H => {
                self.target_formants = v;
                self.target_amp = loud;
                self.target_voicing = 0.0;
                self.target_noise = 0.9;
                self.onset_left = ms(50.0);
                self.after = Some((v, loud));
            }
            Onset::D => {
                self.target_amp = 0.0;
                self.amp *= 0.2;
                self.onset_left = ms(28.0);
                self.target_formants = [300.0 * k, 1_700.0 * k, 2_600.0 * k];
                self.after = Some((v, loud));
            }
            Onset::F => {
                self.target_amp = loud;
                self.target_voicing = 0.0;
                self.target_noise = 0.0;
                self.target_hiss = 0.35;
                self.onset_left = ms(70.0);
                self.after = Some((v, loud));
            }
        }
    }

    /// Glide the held note to another pitch (a fall at a shout's end, an "ooh" dropping).
    pub fn bend(&mut self, hz: f32) {
        self.target_f0 = hz;
    }

    /// Stop singing (a short release).
    pub fn hush(&mut self) {
        self.target_amp = 0.0;
        self.after = None;
        self.onset_left = 0;
    }

    fn retune(&mut self) {
        let fs = self.fs;
        let k = self.throat.tract;
        let press = self.throat.press;
        let f = [
            self.formants[0],
            self.formants[1],
            self.formants[2],
            3_400.0 * k,
            4_300.0 * k,
        ];
        // A pressed voice has narrower bandwidths (brighter, louder).
        let bw = [80.0, 100.0, 150.0, 260.0, 330.0];
        let open = 1.3 - 0.5 * press;
        for (i, r) in self.tract.iter_mut().enumerate() {
            r.set(fs, f[i], bw[i] * open);
        }
    }

    #[inline]
    pub fn sample(&mut self) -> f32 {
        if self.onset_left > 0 {
            self.onset_left -= 1;
            if self.onset_left == 0
                && let Some((v, loud)) = self.after.take()
            {
                self.target_formants = v;
                self.target_amp = loud;
                self.target_voicing = 1.0;
                self.target_noise = self.throat.breath * 0.4;
                self.target_hiss = 0.0;
                if self.amp < 0.05 {
                    // After a "d" closure: a tap.
                    self.amp = loud * 0.6;
                }
            }
        }
        for i in 0..3 {
            self.formants[i] += (self.target_formants[i] - self.formants[i]) * self.kf;
        }
        self.amp += (self.target_amp - self.amp) * self.ka;
        self.voicing += (self.target_voicing - self.voicing) * self.ka;
        self.noise += (self.target_noise - self.noise) * self.ka;
        self.hiss += (self.target_hiss - self.hiss) * self.ka;
        self.f0 += (self.target_f0 - self.f0) * self.kp;
        self.retune += 1;
        if self.retune >= 32 {
            self.retune = 0;
            self.retune();
        }
        if self.amp < 1e-5 && self.target_amp == 0.0 {
            return 0.0;
        }
        // An untrained wobble that comes in after a quarter second on a held note.
        self.held = self.held.saturating_add(1);
        let into = (self.held as f32 / self.fs - 0.25).clamp(0.0, 0.4) / 0.4;
        self.wobble += 5.2 / self.fs;
        let wob = 0.25 * into * (TAU * self.wobble).sin();
        let f0 = self.f0 * 2f32.powf((wob + self.jitter) / 12.0);
        let dphi = f0 / self.fs;
        self.phase += dphi;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            let r = self.throat.rough;
            self.jitter = r * 0.2 * self.rng.range(-1.0, 1.0);
            self.shimmer = 1.0 + r * 0.25 * self.rng.range(-1.0, 1.0);
        }
        // Rosenberg flow pulse; a pressed voice closes faster (more harmonics).
        let open_q = 0.45 - 0.08 * self.throat.press;
        let close_q = 0.18 - 0.06 * self.throat.press;
        let ph = self.phase;
        let flow = if ph < open_q {
            0.5 * (1.0 - (PI * ph / open_q).cos())
        } else if ph < open_q + close_q {
            (std::f32::consts::FRAC_PI_2 * (ph - open_q) / close_q).cos()
        } else {
            0.0
        };
        let slope = (flow - self.flow) / dphi.max(1e-5);
        self.flow = flow;
        let white = self.rng.white();
        let breath = self.breath_hp.process(white) * (0.4 + 0.6 * flow);
        let src = slope * self.voicing * self.shimmer * 0.016 + breath * self.noise * 0.15;
        let mut v = src;
        for r in &mut self.tract {
            v = r.process(v);
        }
        if self.hiss > 1e-4 {
            v += self.hiss_band.process(white) * self.hiss * 0.15;
        }
        crate::dsp::soft_clip(self.low_cut.process(v) * self.amp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn pitch_of(x: &[f32], lo: f32, hi: f32) -> f32 {
        // Autocorrelation peak between lo and hi Hz.
        let (mut best, mut at) = (f32::MIN, 0usize);
        for lag in (FS / hi) as usize..=(FS / lo) as usize {
            let c: f32 = x.iter().zip(&x[lag..]).map(|(a, b)| a * b).sum();
            if c > best {
                best = c;
                at = lag;
            }
        }
        FS / at as f32
    }

    #[test]
    fn a_look_picks_the_throat() {
        for seed in 0..40u64 {
            let (her, high) = Throat::of_look(seed, Some((0.0, 30.0)));
            assert!(high && her.tract > 1.1);
            let (him, high) = Throat::of_look(seed, Some((1.0, 30.0)));
            assert!(!high && him.tract < 1.06);
            let (child, high) = Throat::of_look(seed, Some((1.0, 9.0)));
            assert!(high && child.tract > 1.25);
            assert_eq!(Throat::of_look(seed, None), Throat::of(seed));
        }
    }

    #[test]
    fn a_held_note_is_at_its_pitch_and_stops_when_hushed() {
        let (throat, _) = Throat::of(3);
        let mut s = Singer::new(FS, throat, 7);
        s.sing(220.0, syllable("la"), 1.0, 0.0, false);
        let x: Vec<f32> = (0..(FS * 0.6) as usize).map(|_| s.sample()).collect();
        let tail = &x[(FS * 0.2) as usize..(FS * 0.35) as usize];
        let f = pitch_of(tail, 150.0, 400.0);
        assert!((f - 220.0).abs() < 6.0, "pitch {f}");
        let rms = (tail.iter().map(|v| v * v).sum::<f32>() / tail.len() as f32).sqrt();
        assert!(rms > 0.02, "rms {rms}");
        s.hush();
        let y: Vec<f32> = (0..(FS * 0.3) as usize).map(|_| s.sample()).collect();
        let end = &y[(FS * 0.2) as usize..];
        assert!(end.iter().all(|v| v.abs() < 1e-3));
    }
}
