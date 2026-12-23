//! Animal calls, synthesized: a wolf's howl, a dog's barks, a growl, a yelp, a sheep's
//! quavering bleat, a boar's grunts and squeal, a horse's whinny, a deer's snort, a bear's
//! huffs and jaw pops, and the birds: a rook's caw, a raven's kronk, a mallard's quacks, a
//! gull's kek, a heron's croak, a red grouse's go-back.
//!
//! Each call is a source-filter voice like the stand-in speech ([`crate::babble`]): a glottal
//! pulse train (or, for snorts and huffs, breath alone) through three formant bands, shaped
//! by a pitch contour, vibrato and tremolo (the bleat's quaver is both at ~18 Hz), jitter, a
//! subharmonic for the rasp of a growl, and breath noise. Calls repeat where the animal does
//! (a dog barks two to four times, a boar grunts in a string). Urgency raises the pitch,
//! tightens the gaps and roughens the voice. The numbers come from bioacoustics where there
//! are some (wolf howls rise to a 300–700 Hz plateau for 3–7 s; dog barks are 0.1–0.2 s with
//! energy across 0.5–3 kHz; a sheep's bleat has a 15–25 Hz quaver over a 200–350 Hz pitch),
//! by ear elsewhere.

use engine_core::prelude::*;
use engine_world::AnimalCall;

use crate::dsp::{Biquad, Noise};
use crate::mixer::{Sound, VoiceId};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Animals are loud: a dog barking a few meters off is far louder than footsteps. The
/// shapes' levels are relative; this sets them against the rest of the mix.
const CALL_GAIN: f32 = 3.0;

/// Animal calls playing at once; more are dropped (the farthest first).
pub const MAX_CALLS: usize = 8;

/// How one call sounds.
#[derive(Debug, Clone, Copy)]
pub struct CallShape {
    /// Length of one utterance, s (min, max).
    pub secs: (f32, f32),
    /// Pitch contour across the utterance: (0..1 of its length, Hz).
    pub pitch: &'static [(f32, f32)],
    /// Cycle-to-cycle pitch randomness (fraction).
    pub jitter: f32,
    /// Vibrato (Hz, depth as a fraction of the pitch).
    pub vibrato: (f32, f32),
    /// Tremolo (Hz, depth 0..1).
    pub tremolo: (f32, f32),
    /// Formant bands (Hz, Q, gain).
    pub formants: [(f32, f32, f32); 3],
    /// 1 voiced .. 0 breath only.
    pub voiced: f32,
    /// Breath and rasp mixed in (0..1 of the voiced level).
    pub noise: f32,
    /// A subharmonic at half the pitch (0..1): the rasp of a growl or a grunt.
    pub sub: f32,
    /// Attack and release, s.
    pub attack: f32,
    pub release: f32,
    /// How many utterances (min, max), and the gaps between them, s.
    pub repeats: (u32, u32),
    pub gap: (f32, f32),
    /// Peak level at 1 m (linear, before distance).
    pub level: f32,
    /// How far it carries, m (the voice's maximum distance).
    pub range_m: f32,
    /// How much quieter and lower each utterance in a string is than the one before
    /// (0..1 of the level; the pitch drops a fifth as much): a duck's quacks die away.
    pub fall: f32,
}

const HOWL: CallShape = CallShape {
    secs: (2.8, 5.5),
    pitch: &[
        (0.0, 300.0),
        (0.15, 520.0),
        (0.35, 560.0),
        (0.8, 540.0),
        (1.0, 380.0),
    ],
    jitter: 0.004,
    vibrato: (5.0, 0.012),
    tremolo: (0.0, 0.0),
    formants: [
        (700.0, 4.0, 1.0),
        (1_400.0, 6.0, 0.45),
        (2_600.0, 8.0, 0.12),
    ],
    voiced: 1.0,
    noise: 0.06,
    sub: 0.0,
    attack: 0.3,
    release: 0.7,
    repeats: (1, 1),
    gap: (0.0, 0.0),
    level: 0.09,
    range_m: 1_200.0,
    fall: 0.0,
};

const GROWL: CallShape = CallShape {
    secs: (0.8, 2.0),
    pitch: &[(0.0, 92.0), (0.5, 108.0), (1.0, 88.0)],
    jitter: 0.09,
    vibrato: (7.0, 0.04),
    tremolo: (9.0, 0.25),
    formants: [(450.0, 3.0, 1.0), (1_100.0, 4.0, 0.6), (2_400.0, 5.0, 0.3)],
    voiced: 1.0,
    noise: 0.55,
    sub: 0.6,
    attack: 0.08,
    release: 0.2,
    repeats: (1, 2),
    gap: (0.15, 0.35),
    level: 0.06,
    range_m: 45.0,
    fall: 0.0,
};

const BARK: CallShape = CallShape {
    secs: (0.1, 0.2),
    pitch: &[(0.0, 420.0), (0.3, 540.0), (1.0, 360.0)],
    jitter: 0.05,
    vibrato: (0.0, 0.0),
    tremolo: (0.0, 0.0),
    formants: [(800.0, 3.0, 1.0), (1_600.0, 4.0, 0.7), (2_800.0, 6.0, 0.3)],
    voiced: 1.0,
    noise: 0.35,
    sub: 0.15,
    attack: 0.008,
    release: 0.06,
    repeats: (2, 4),
    gap: (0.22, 0.45),
    level: 0.14,
    range_m: 400.0,
    fall: 0.0,
};

const YELP: CallShape = CallShape {
    secs: (0.12, 0.25),
    pitch: &[(0.0, 1_150.0), (0.3, 1_250.0), (1.0, 700.0)],
    jitter: 0.02,
    vibrato: (0.0, 0.0),
    tremolo: (0.0, 0.0),
    formants: [
        (1_200.0, 4.0, 1.0),
        (2_400.0, 6.0, 0.5),
        (3_500.0, 8.0, 0.2),
    ],
    voiced: 1.0,
    noise: 0.15,
    sub: 0.0,
    attack: 0.01,
    release: 0.05,
    repeats: (1, 3),
    gap: (0.12, 0.3),
    level: 0.08,
    range_m: 150.0,
    fall: 0.0,
};

const WHINE: CallShape = CallShape {
    secs: (0.6, 1.2),
    pitch: &[(0.0, 880.0), (0.5, 1_080.0), (1.0, 780.0)],
    jitter: 0.01,
    vibrato: (6.0, 0.03),
    tremolo: (0.0, 0.0),
    formants: [
        (1_000.0, 5.0, 1.0),
        (2_200.0, 8.0, 0.4),
        (3_300.0, 8.0, 0.1),
    ],
    voiced: 1.0,
    noise: 0.1,
    sub: 0.0,
    attack: 0.08,
    release: 0.2,
    repeats: (1, 2),
    gap: (0.2, 0.5),
    level: 0.035,
    range_m: 40.0,
    fall: 0.0,
};

const BLEAT: CallShape = CallShape {
    secs: (0.5, 1.0),
    pitch: &[(0.0, 235.0), (0.2, 300.0), (0.7, 280.0), (1.0, 215.0)],
    jitter: 0.015,
    vibrato: (18.0, 0.04),
    tremolo: (18.0, 0.45),
    formants: [(750.0, 5.0, 1.0), (1_250.0, 6.0, 0.7), (2_600.0, 8.0, 0.3)],
    voiced: 1.0,
    noise: 0.12,
    sub: 0.0,
    attack: 0.05,
    release: 0.15,
    repeats: (1, 1),
    gap: (0.0, 0.0),
    level: 0.06,
    range_m: 150.0,
    fall: 0.0,
};

const SNORT: CallShape = CallShape {
    secs: (0.15, 0.3),
    pitch: &[(0.0, 100.0), (1.0, 100.0)],
    jitter: 0.0,
    vibrato: (0.0, 0.0),
    tremolo: (25.0, 0.35),
    formants: [(600.0, 2.0, 1.0), (1_400.0, 3.0, 0.5), (3_000.0, 3.0, 0.3)],
    voiced: 0.0,
    noise: 1.0,
    sub: 0.0,
    attack: 0.005,
    release: 0.12,
    repeats: (1, 2),
    gap: (0.25, 0.5),
    level: 0.06,
    range_m: 60.0,
    fall: 0.0,
};

const DEER_BARK: CallShape = CallShape {
    secs: (0.15, 0.25),
    pitch: &[(0.0, 260.0), (0.4, 300.0), (1.0, 220.0)],
    jitter: 0.06,
    vibrato: (0.0, 0.0),
    tremolo: (0.0, 0.0),
    formants: [(650.0, 3.0, 1.0), (1_300.0, 4.0, 0.6), (2_500.0, 5.0, 0.3)],
    voiced: 0.8,
    noise: 0.5,
    sub: 0.2,
    attack: 0.01,
    release: 0.08,
    repeats: (1, 3),
    gap: (0.8, 1.5),
    level: 0.1,
    range_m: 300.0,
    fall: 0.0,
};

const GRUNT: CallShape = CallShape {
    secs: (0.12, 0.25),
    pitch: &[(0.0, 92.0), (1.0, 78.0)],
    jitter: 0.1,
    vibrato: (0.0, 0.0),
    tremolo: (0.0, 0.0),
    formants: [(400.0, 3.0, 1.0), (900.0, 4.0, 0.6), (2_000.0, 5.0, 0.2)],
    voiced: 1.0,
    noise: 0.3,
    sub: 0.4,
    attack: 0.02,
    release: 0.08,
    repeats: (2, 5),
    gap: (0.2, 0.45),
    level: 0.07,
    range_m: 60.0,
    fall: 0.0,
};

const SQUEAL: CallShape = CallShape {
    secs: (0.4, 0.9),
    pitch: &[(0.0, 1_100.0), (0.3, 1_500.0), (1.0, 1_200.0)],
    jitter: 0.04,
    vibrato: (9.0, 0.03),
    tremolo: (0.0, 0.0),
    formants: [
        (1_500.0, 4.0, 1.0),
        (3_000.0, 5.0, 0.6),
        (4_200.0, 6.0, 0.3),
    ],
    voiced: 1.0,
    noise: 0.3,
    sub: 0.1,
    attack: 0.02,
    release: 0.1,
    repeats: (1, 2),
    gap: (0.15, 0.3),
    level: 0.1,
    range_m: 200.0,
    fall: 0.0,
};

/// A rat's squeak: a short, thin, high chirp, now and then two or three.
const RAT_SQUEAK: CallShape = CallShape {
    secs: (0.035, 0.1),
    pitch: &[(0.0, 2_900.0), (0.4, 3_600.0), (1.0, 3_000.0)],
    jitter: 0.03,
    vibrato: (0.0, 0.0),
    tremolo: (0.0, 0.0),
    formants: [
        (3_400.0, 3.0, 1.0),
        (6_800.0, 4.0, 0.35),
        (9_000.0, 5.0, 0.15),
    ],
    voiced: 1.0,
    noise: 0.15,
    sub: 0.0,
    attack: 0.004,
    release: 0.02,
    repeats: (1, 3),
    gap: (0.06, 0.18),
    level: 0.05,
    range_m: 15.0,
    fall: 0.15,
};

/// Rats squabbling: a harsh run of chittering squeals, broken and rasping.
const RAT_CHITTER: CallShape = CallShape {
    secs: (0.03, 0.09),
    pitch: &[(0.0, 2_200.0), (0.3, 3_100.0), (1.0, 2_500.0)],
    jitter: 0.12,
    vibrato: (0.0, 0.0),
    tremolo: (55.0, 0.6),
    formants: [
        (2_800.0, 2.5, 1.0),
        (5_500.0, 3.0, 0.5),
        (8_000.0, 4.0, 0.25),
    ],
    voiced: 0.8,
    noise: 0.55,
    sub: 0.25,
    attack: 0.003,
    release: 0.015,
    repeats: (5, 9),
    gap: (0.02, 0.07),
    level: 0.07,
    range_m: 20.0,
    fall: 0.0,
};

const WHINNY: CallShape = CallShape {
    secs: (1.0, 1.6),
    pitch: &[(0.0, 1_100.0), (0.15, 1_300.0), (0.6, 900.0), (1.0, 480.0)],
    jitter: 0.02,
    vibrato: (11.0, 0.07),
    tremolo: (11.0, 0.4),
    formants: [(900.0, 4.0, 1.0), (1_800.0, 5.0, 0.6), (2_900.0, 6.0, 0.3)],
    voiced: 1.0,
    noise: 0.15,
    sub: 0.0,
    attack: 0.04,
    release: 0.3,
    repeats: (1, 1),
    gap: (0.0, 0.0),
    level: 0.1,
    range_m: 300.0,
    fall: 0.0,
};

/// A horse's nicker: a soft low throaty rumble through closed lips, pulsing (the greeting at
/// the grazing or the feed; ~100 Hz with 10–20 Hz pulses, under a second).
const NICKER: CallShape = CallShape {
    secs: (0.5, 0.9),
    pitch: &[(0.0, 115.0), (0.3, 125.0), (1.0, 90.0)],
    jitter: 0.05,
    vibrato: (0.0, 0.0),
    tremolo: (15.0, 0.75),
    formants: [(320.0, 2.5, 1.0), (750.0, 3.0, 0.45), (1_700.0, 4.0, 0.15)],
    voiced: 0.75,
    noise: 0.5,
    sub: 0.3,
    attack: 0.04,
    release: 0.12,
    repeats: (1, 2),
    gap: (0.2, 0.4),
    level: 0.06,
    range_m: 50.0,
    fall: 0.2,
};

const HUFF: CallShape = CallShape {
    secs: (0.15, 0.3),
    pitch: &[(0.0, 80.0), (1.0, 80.0)],
    jitter: 0.0,
    vibrato: (0.0, 0.0),
    tremolo: (0.0, 0.0),
    formants: [(500.0, 1.5, 1.0), (1_100.0, 2.0, 0.5), (2_400.0, 2.0, 0.2)],
    voiced: 0.0,
    noise: 1.0,
    sub: 0.0,
    attack: 0.01,
    release: 0.12,
    repeats: (2, 4),
    gap: (0.25, 0.4),
    level: 0.08,
    range_m: 50.0,
    fall: 0.0,
};

const JAW_POP: CallShape = CallShape {
    secs: (0.012, 0.02),
    pitch: &[(0.0, 80.0), (1.0, 80.0)],
    jitter: 0.0,
    vibrato: (0.0, 0.0),
    tremolo: (0.0, 0.0),
    formants: [(1_800.0, 6.0, 1.0), (3_200.0, 6.0, 0.5), (900.0, 4.0, 0.4)],
    voiced: 0.0,
    noise: 1.0,
    sub: 0.0,
    attack: 0.001,
    release: 0.01,
    repeats: (2, 4),
    gap: (0.1, 0.2),
    level: 0.12,
    range_m: 60.0,
    fall: 0.0,
};

// Birds. Numbers from field guides' sonograms and bioacoustics (corvid calls are harsh,
// noisy and chaotic over a 0.4-0.7 kHz pitch with energy to ~4 kHz; a mallard's quack is a
// nasal 0.15-0.25 s note in a dying string; gull alarm notes are short and rich at
// ~0.7 kHz; a heron's "fraank" is a loud, rasping croak; a red grouse's "go-back" a guttural
// string of quickening notes).

/// A rook's (or crow's) caw: a harsh, nasal "kaah", one to three.
const CAW: CallShape = CallShape {
    secs: (0.28, 0.45),
    pitch: &[(0.0, 560.0), (0.25, 640.0), (1.0, 500.0)],
    jitter: 0.12,
    vibrato: (0.0, 0.0),
    tremolo: (45.0, 0.3),
    formants: [
        (1_250.0, 3.0, 1.0),
        (2_100.0, 4.0, 0.7),
        (3_300.0, 5.0, 0.35),
    ],
    voiced: 1.0,
    noise: 0.7,
    sub: 0.45,
    attack: 0.02,
    release: 0.08,
    repeats: (1, 3),
    gap: (0.35, 0.8),
    level: 0.08,
    range_m: 600.0,
    fall: 0.05,
};

/// A raven's "kronk": deep, hollow and knocking, in twos and threes.
const KRONK: CallShape = CallShape {
    secs: (0.12, 0.24),
    pitch: &[(0.0, 380.0), (0.3, 430.0), (1.0, 340.0)],
    jitter: 0.07,
    vibrato: (0.0, 0.0),
    tremolo: (0.0, 0.0),
    formants: [
        (720.0, 4.0, 1.0),
        (1_450.0, 5.0, 0.55),
        (2_300.0, 6.0, 0.25),
    ],
    voiced: 1.0,
    noise: 0.35,
    sub: 0.5,
    attack: 0.01,
    release: 0.05,
    repeats: (2, 4),
    gap: (0.25, 0.5),
    level: 0.1,
    range_m: 1_200.0,
    fall: 0.0,
};

/// A mallard duck's quacks: a nasal "quaak" in a string that dies away.
const QUACK: CallShape = CallShape {
    secs: (0.14, 0.24),
    pitch: &[(0.0, 420.0), (0.3, 470.0), (1.0, 360.0)],
    jitter: 0.05,
    vibrato: (0.0, 0.0),
    tremolo: (60.0, 0.35),
    formants: [
        (1_050.0, 5.0, 1.0),
        (1_900.0, 6.0, 0.8),
        (2_900.0, 6.0, 0.4),
    ],
    voiced: 1.0,
    noise: 0.3,
    sub: 0.2,
    attack: 0.012,
    release: 0.06,
    repeats: (3, 7),
    gap: (0.09, 0.18),
    level: 0.07,
    range_m: 350.0,
    fall: 0.14,
};

/// A gull's alarm: a quick "kek-kek-kek" (herring gull "ga-ga-ga").
const KEK: CallShape = CallShape {
    secs: (0.08, 0.13),
    pitch: &[(0.0, 720.0), (0.4, 800.0), (1.0, 640.0)],
    jitter: 0.03,
    vibrato: (0.0, 0.0),
    tremolo: (0.0, 0.0),
    formants: [
        (1_500.0, 4.0, 1.0),
        (2_600.0, 5.0, 0.6),
        (4_000.0, 6.0, 0.3),
    ],
    voiced: 1.0,
    noise: 0.2,
    sub: 0.1,
    attack: 0.008,
    release: 0.04,
    repeats: (3, 6),
    gap: (0.07, 0.14),
    level: 0.08,
    range_m: 700.0,
    fall: 0.03,
};

/// A grey heron's "fraank": a loud, rasping croak, as it lifts off.
const FRAANK: CallShape = CallShape {
    secs: (0.3, 0.55),
    pitch: &[(0.0, 260.0), (0.2, 320.0), (1.0, 230.0)],
    jitter: 0.16,
    vibrato: (0.0, 0.0),
    tremolo: (32.0, 0.4),
    formants: [(650.0, 3.0, 1.0), (1_300.0, 3.5, 0.75), (2_500.0, 4.0, 0.4)],
    voiced: 1.0,
    noise: 0.85,
    sub: 0.65,
    attack: 0.015,
    release: 0.12,
    repeats: (1, 2),
    gap: (0.6, 1.1),
    level: 0.12,
    range_m: 1_000.0,
    fall: 0.0,
};

/// A red grouse's "go-back, go-back-back-back": guttural notes, quickening and falling.
const GO_BACK: CallShape = CallShape {
    secs: (0.09, 0.16),
    pitch: &[(0.0, 520.0), (0.5, 560.0), (1.0, 430.0)],
    jitter: 0.08,
    vibrato: (0.0, 0.0),
    tremolo: (28.0, 0.5),
    formants: [(780.0, 3.5, 1.0), (1_500.0, 4.0, 0.6), (2_600.0, 5.0, 0.25)],
    voiced: 1.0,
    noise: 0.45,
    sub: 0.35,
    attack: 0.01,
    release: 0.05,
    repeats: (5, 9),
    gap: (0.05, 0.2),
    level: 0.09,
    range_m: 500.0,
    fall: 0.06,
};

/// A cockerel's crow, "cock-a-doodle-doo": a stepped rise through short syllables to a long
/// strained top note that falls away at the end; harsh, carrying (the crow is ~1.5–2.5 s with
/// its fundamental at ~500–700 Hz and strong harmonics to 4 kHz).
const COCKCROW: CallShape = CallShape {
    secs: (1.5, 2.2),
    pitch: &[
        (0.0, 430.0),
        (0.07, 610.0),
        (0.1, 480.0),
        (0.16, 650.0),
        (0.2, 520.0),
        (0.27, 700.0),
        (0.4, 740.0),
        (0.8, 700.0),
        (1.0, 420.0),
    ],
    jitter: 0.03,
    vibrato: (9.0, 0.02),
    tremolo: (0.0, 0.0),
    formants: [
        (1_100.0, 2.5, 1.0),
        (2_200.0, 3.0, 0.7),
        (3_400.0, 4.0, 0.35),
    ],
    voiced: 1.0,
    noise: 0.4,
    sub: 0.25,
    attack: 0.02,
    release: 0.18,
    repeats: (1, 1),
    gap: (0.5, 0.5),
    level: 0.14,
    range_m: 600.0,
    fall: 0.0,
};

/// A hen's contented clucks: short low "bok"s in a loose string.
const CLUCK: CallShape = CallShape {
    secs: (0.05, 0.11),
    pitch: &[(0.0, 330.0), (0.4, 360.0), (1.0, 270.0)],
    jitter: 0.06,
    vibrato: (0.0, 0.0),
    tremolo: (0.0, 0.0),
    formants: [
        (760.0, 3.0, 1.0),
        (1_550.0, 3.5, 0.55),
        (2_700.0, 4.0, 0.25),
    ],
    voiced: 1.0,
    noise: 0.35,
    sub: 0.2,
    attack: 0.006,
    release: 0.03,
    repeats: (2, 6),
    gap: (0.12, 0.45),
    level: 0.05,
    range_m: 60.0,
    fall: 0.04,
};

/// A hen's egg song, "buk-buk-buk-BAAK": quick buks rising to a drawn-out squawk.
const CACKLE: CallShape = CallShape {
    secs: (0.08, 0.2),
    pitch: &[(0.0, 520.0), (0.5, 760.0), (1.0, 640.0)],
    jitter: 0.05,
    vibrato: (0.0, 0.0),
    tremolo: (0.0, 0.0),
    formants: [(950.0, 3.0, 1.0), (1_900.0, 3.5, 0.6), (3_000.0, 4.0, 0.3)],
    voiced: 1.0,
    noise: 0.4,
    sub: 0.15,
    attack: 0.008,
    release: 0.05,
    repeats: (6, 10),
    gap: (0.08, 0.2),
    level: 0.09,
    range_m: 150.0,
    fall: 0.0,
};

/// How `species` makes `call`, and how much lower or higher than the call's usual pitch.
/// Unknown pairs fall back on the call alone, then on a bark.
pub fn shape(species: &str, call: &str) -> (CallShape, f32) {
    let s = species.to_ascii_lowercase();
    let c = call.to_ascii_lowercase();
    match (s.as_str(), c.as_str()) {
        ("deer", "bark") => (DEER_BARK, 1.0),
        // The farmyard (before the birds: a cockerel's "crow" is not a crow's caw).
        ("rooster" | "cockerel" | "cock", _) | (_, "cockcrow") => (COCKCROW, 1.0),
        ("hen" | "chicken", "cackle") | (_, "egg_song") => (CACKLE, 1.0),
        ("hen" | "chicken", _) | (_, "cluck") => (CLUCK, 1.0),
        ("deer" | "horse", "snort") => (SNORT, if s == "horse" { 0.8 } else { 1.0 }),
        ("boar", "snort") => (SNORT, 0.8),
        ("bear", "growl" | "roar" | "bellow") => (GROWL, 0.68),
        ("bear", "huff") => (HUFF, 1.0),
        // A stag's rut roar: no synthesis of its own yet, a low growl stands in.
        ("deer", "bellow" | "roar") => (GROWL, 0.8),
        ("wolf", "bark") => (BARK, 0.75),
        ("dog", "howl") => (HOWL, 1.15),
        ("rabbit" | "hare", "squeal" | "scream") => (SQUEAL, 1.3),
        ("rat" | "brown_rat" | "black_rat" | "house_rat" | "mouse", "chitter" | "squeal")
        | (_, "chitter") => (RAT_CHITTER, if s == "mouse" { 1.3 } else { 1.0 }),
        ("rat" | "brown_rat" | "black_rat" | "house_rat" | "mouse", _) | (_, "squeak") => {
            (RAT_SQUEAK, if s == "mouse" { 1.4 } else { 1.0 })
        }
        (_, "nicker") => (NICKER, 1.0),
        // A fox's bark is a hoarse high yap; its scream a long raw shriek.
        ("fox", "bark") => (BARK, 1.5),
        ("fox", "scream" | "squeal") => (SQUEAL, 1.15),
        (_, "howl") => (HOWL, 1.0),
        (_, "growl" | "snarl") => (GROWL, 1.0),
        (_, "bark") => (BARK, 1.0),
        (_, "yelp") => (YELP, 1.0),
        (_, "whine" | "whimper") => (WHINE, 1.0),
        (_, "bleat" | "baa") => (BLEAT, 1.0),
        (_, "snort") => (SNORT, 1.0),
        (_, "grunt") => (GRUNT, 1.0),
        (_, "squeal" | "scream") => (SQUEAL, 1.0),
        (_, "whinny" | "neigh") => (WHINNY, 1.0),
        (_, "huff") => (HUFF, 1.0),
        (_, "jaw_pop" | "jaw-pop") => (JAW_POP, 1.0),
        // Birds: by their calls, then by the bird (a jackdaw caws higher than a rook, a crow
        // lower; a raven's croak is its kronk).
        ("jackdaw", _) => (CAW, 1.35),
        ("crow" | "carrion_crow" | "hooded_crow", _) => (CAW, 0.92),
        ("raven", _) | (_, "kronk") => (KRONK, 1.0),
        (_, "caw") | ("rook", _) => (CAW, 1.0),
        (_, "quack") | ("mallard" | "duck", _) => (QUACK, 1.0),
        (_, "kek" | "ha") | ("gull", _) => (KEK, 1.0),
        (_, "croak" | "fraank") | ("heron", _) => (FRAANK, 1.0),
        (_, "go_back" | "go-back") | ("grouse", _) => (GO_BACK, 1.0),
        _ => (BARK, 1.0),
    }
}

/// One utterance of a call: where it starts, how long, its pitch scale.
#[derive(Debug, Clone, Copy)]
struct Utterance {
    start: u32,
    len: u32,
    pitch: f32,
    /// Level (0..1) against the first in the string.
    amp: f32,
}

/// One animal's call. Mono, placed at the animal.
pub struct AnimalCallSound {
    shape: CallShape,
    fs: f32,
    rng: Noise,
    utterances: Vec<Utterance>,
    end: u32,
    t: u32,
    /// Glottal phase (cycles) and the subharmonic's.
    phase: f32,
    prev_pulse: f32,
    cycle_jitter: f32,
    formants: [Biquad; 3],
    breath: Biquad,
    urgency: f32,
    gain: f32,
}

impl AnimalCallSound {
    /// `urgency` 0 calm .. 1 frantic; `size` scales the pitch for a big or small animal
    /// (1 typical; a lamb ~1.5, a big dog ~0.8).
    pub fn new(fs: f32, species: &str, call: &str, urgency: f32, size: f32, seed: u64) -> Self {
        let (shape, species_pitch) = shape(species, call);
        let mut rng = Noise::new(seed);
        let u = urgency.clamp(0.0, 1.0);
        let (lo, hi) = shape.repeats;
        // Urgent animals call more times, with shorter gaps.
        let extra = (u * 2.0).round() as u32;
        let n = (lo + (rng.uniform() * (hi - lo + 1) as f32) as u32).min(hi) + extra;
        let individual = rng.range(0.92, 1.08) * species_pitch / size.clamp(0.3, 3.0);
        let mut utterances = Vec::with_capacity(n as usize);
        let mut at = 0.0f32;
        for i in 0..n {
            let len = rng.range(shape.secs.0, shape.secs.1) * (1.0 - 0.25 * u);
            utterances.push(Utterance {
                start: (at * fs) as u32,
                len: (len * fs).max(1.0) as u32,
                // Each in a string a little different; urgency pitches it up.
                pitch: individual
                    * (1.0 + 0.18 * u)
                    * rng.range(0.96, 1.04)
                    * (1.0 - shape.fall * 0.2).powi(i as i32),
                amp: (1.0 - shape.fall).powi(i as i32),
            });
            at += len;
            if i + 1 < n {
                at += rng.range(shape.gap.0, shape.gap.1) * (1.0 - 0.4 * u);
            }
        }
        let end = (at * fs) as u32 + (0.05 * fs) as u32;
        let formants = shape.formants.map(|(f, q, _)| {
            Biquad::bandpass(fs, (f * (0.7 + 0.3 * individual)).min(0.45 * fs), q)
        });
        Self {
            shape,
            fs,
            rng,
            utterances,
            end,
            t: 0,
            phase: 0.0,
            prev_pulse: 0.0,
            cycle_jitter: 1.0,
            formants,
            breath: Biquad::highpass(fs, 300.0, 0.7),
            urgency: u,
            gain: shape.level * (0.8 + 0.4 * u) * CALL_GAIN,
        }
    }

    pub fn shape(&self) -> &CallShape {
        &self.shape
    }

    /// Length, seconds.
    pub fn secs(&self) -> f32 {
        self.end as f32 / self.fs
    }

    /// Utterances in the call.
    pub fn utterances(&self) -> usize {
        self.utterances.len()
    }

    fn contour(&self, x: f32) -> f32 {
        let p = self.shape.pitch;
        let mut prev = p[0];
        for &q in p {
            if x <= q.0 {
                let span = (q.0 - prev.0).max(1e-6);
                let k = ((x - prev.0) / span).clamp(0.0, 1.0);
                // Glide on a log scale, as pitch is heard.
                return prev.1 * (q.1 / prev.1).powf(k);
            }
            prev = q;
        }
        prev.1
    }
}

/// A Rosenberg glottal pulse over one cycle (`p` 0..1): open, closing, closed.
fn pulse(p: f32) -> f32 {
    const OPEN: f32 = 0.55;
    const CLOSE: f32 = 0.2;
    if p < OPEN {
        0.5 * (1.0 - (std::f32::consts::PI * p / OPEN).cos())
    } else if p < OPEN + CLOSE {
        (std::f32::consts::FRAC_PI_2 * (p - OPEN) / CLOSE).cos()
    } else {
        0.0
    }
}

impl Sound for AnimalCallSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let s = self.shape;
        let mut done = 0;
        for o in out.iter_mut() {
            if self.t >= self.end {
                break;
            }
            let t = self.t;
            self.t += 1;
            done += 1;
            let Some(u) = self
                .utterances
                .iter()
                .find(|u| t >= u.start && t < u.start + u.len)
                .copied()
            else {
                // Between utterances: let the formants ring out.
                let mut y = 0.0;
                for (f, (_, _, g)) in self.formants.iter_mut().zip(s.formants) {
                    y += f.process(0.0) * g;
                }
                *o = y * self.gain;
                continue;
            };
            let i = t - u.start;
            let x = i as f32 / u.len as f32;
            let secs = i as f32 / fs;
            let left = (u.len - i) as f32 / fs;
            let env = (secs / s.attack.max(1e-4)).min(1.0) * (left / s.release.max(1e-4)).min(1.0);
            let trem = 1.0
                - s.tremolo.1 * 0.5 * (1.0 - (std::f32::consts::TAU * s.tremolo.0 * secs).cos());
            let vib = 1.0 + s.vibrato.1 * (std::f32::consts::TAU * s.vibrato.0 * secs).sin();
            let f0 = self.contour(x) * u.pitch * vib * self.cycle_jitter;
            self.phase += f0 / fs;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                // A new cycle: a new jitter, rougher when urgent.
                let j = s.jitter * (1.0 + self.urgency);
                self.cycle_jitter = 1.0 + j * self.rng.white() * 1.7;
            }
            // The pulse's slope is the source (as the glottal flow derivative excites the
            // tract); normalized so the level doesn't follow the pitch.
            let g = pulse(self.phase);
            let mut src = (g - self.prev_pulse) * fs / (4.0 * f0.max(40.0));
            self.prev_pulse = g;
            if s.sub > 0.0 {
                // Every other cycle weaker: a subharmonic rasp.
                let odd = (t as f32 * f0 / fs) as u32 % 2 == 1;
                if odd {
                    src *= 1.0 - s.sub * 0.8;
                }
            }
            let noise = self.breath.process(self.rng.white()) * (s.noise + 0.25 * self.urgency);
            let excite = (src * s.voiced + noise) * env * trem * u.amp;
            let mut y = 0.0;
            for (f, (_, _, g)) in self.formants.iter_mut().zip(s.formants) {
                y += f.process(excite) * g;
            }
            *o = crate::dsp::soft_clip(y * self.gain);
        }
        done
    }
}

#[derive(Default)]
pub(crate) struct AnimalVoices {
    /// Who is calling, the voice, and how loud it is where the listener is.
    playing: Vec<(Entity, VoiceId, f32)>,
    /// RMS of the synthesized call while it sounds, by (species, call): a recorded cut plays
    /// at this level.
    synth_rms: std::collections::HashMap<(String, String), f32>,
    /// The last cut played per species and call, so the same one doesn't come twice running.
    last_cut: std::collections::HashMap<(String, String), usize>,
}

/// RMS of `species`' `call` while it sounds (blocks of 10 ms quieter than 1/1000 of the peak
/// left out), averaged over a few renders.
pub fn sounding_rms(fs: f32, species: &str, call: &str) -> f32 {
    let mut sum = 0.0f64;
    let mut n = 0usize;
    for seed in 1..=4u64 {
        let mut s = AnimalCallSound::new(fs, species, call, 0.3, 1.0, seed * 7919);
        let mut out = vec![0.0; (s.secs() * fs) as usize + 1];
        let got = s.fill(&mut out);
        out.truncate(got);
        let peak = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        for b in out.chunks((fs * 0.01) as usize) {
            let e = b.iter().map(|v| v * v).sum::<f32>() / b.len() as f32;
            if e.sqrt() > peak * 1e-3 {
                sum += (e * b.len() as f32) as f64;
                n += b.len();
            }
        }
    }
    (sum / n.max(1) as f64).sqrt() as f32
}

/// A recorded cut of `species`' `call` when there is one and its file is loaded (a file not
/// loaded yet starts loading, and this call is synthesized). Plays at `level` RMS, pitched
/// up a little with urgency.
fn recorded_call(
    fs: f32,
    c: &AnimalCall,
    level: f32,
    seed: u64,
    recordings: &mut Recordings,
    last: &mut std::collections::HashMap<(String, String), usize>,
) -> Option<crate::animal_takes::TakeSound> {
    let cuts = crate::animal_takes::cuts_for(&c.species, &c.call);
    if cuts.is_empty() {
        return None;
    }
    // Start every file of the call loading, so the next call has its pick of them.
    let mut ready = Vec::new();
    for (i, (file, _)) in cuts.iter().enumerate() {
        if let Some(Some(rec)) = recordings.get(&file.path()) {
            ready.push((i, rec));
        }
    }
    if ready.is_empty() {
        return None;
    }
    let key = (c.species.to_ascii_lowercase(), c.call.to_ascii_lowercase());
    let prev = last.get(&key).copied();
    let mut k = (seed % ready.len() as u64) as usize;
    if ready.len() > 1 && Some(ready[k].0) == prev {
        k = (k + 1) % ready.len();
    }
    let (i, rec) = &ready[k];
    last.insert(key, *i);
    let cut = cuts[*i].1;
    // The recording's RMS was measured over all its channels; folded to mono, a stereo pair
    // that is mostly the same in both keeps it.
    let pitch = 1.0 + 0.06 * c.urgency.clamp(0.0, 1.0) + ((seed >> 8) % 100) as f32 * 0.0006;
    let file = cuts[*i].0;
    crate::animal_takes::TakeSound::filtered(
        fs,
        rec,
        cut,
        pitch,
        level / cut.rms.max(1e-5),
        file.highpass_hz,
    )
}

/// One of `species`' `call`, close up and unplaced (a picked building's animals): a
/// recording when one is loaded (offline, waited for), else the synthesized call.
pub(crate) fn close_call(
    fs: f32,
    species: &str,
    call: &str,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Box<dyn Sound> {
    let level = sounding_rms(fs, species, call);
    let cuts = crate::animal_takes::cuts_for(species, call);
    if !cuts.is_empty() {
        let (file, cut) = cuts[(seed % cuts.len() as u64) as usize];
        let rec = if wait {
            recordings.wait(&file.path(), 5.0)
        } else {
            recordings.get(&file.path()).flatten()
        };
        let pitch = 1.0 + ((seed >> 8) % 100) as f32 * 0.0006;
        if let Some(take) = rec.and_then(|rec| {
            crate::animal_takes::TakeSound::filtered(
                fs,
                &rec,
                cut,
                pitch,
                level / cut.rms.max(1e-5),
                file.highpass_hz,
            )
        }) {
            return Box::new(take);
        }
    }
    Box::new(AnimalCallSound::new(fs, species, call, 0.1, 1.0, seed))
}

/// Voice every [`AnimalCall`] within its reach, placed on the animal (or where it called
/// when the animal is gone). A new call from the same animal cuts its last one.
pub(crate) fn animal_calls(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut calls: MessageReader<AnimalCall>,
    alive: Query<(), With<GlobalTransform>>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<AnimalVoices>,
    mut recordings: ResMut<Recordings>,
) {
    if !audio.is_running() || !settings.animals {
        calls.clear();
        return;
    }
    state.playing.retain(|(_, id, _)| audio.is_playing(*id));
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    for c in calls.read() {
        // A rabbit's thump, a boar's wallow: not voices (`doings.rs`).
        if crate::doings::Doing::of(&c.species, &c.call).is_some() {
            continue;
        }
        let (shape, _) = shape(&c.species, &c.call);
        let d = c.position.distance(listener) as f32;
        if d > shape.range_m {
            continue;
        }
        // How loud here (inverse distance from 1 m): the quietest give way when full.
        let heard = shape.level / d.max(1.0);
        if let Some(i) = state.playing.iter().position(|p| p.0 == c.entity) {
            audio.stop(state.playing[i].1, 0.05);
            state.playing.swap_remove(i);
        }
        if state.playing.len() >= MAX_CALLS {
            let (i, quietest) = state
                .playing
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.2.total_cmp(&b.1.2))
                .map(|(i, p)| (i, p.2))
                .unwrap_or((0, 0.0));
            if quietest >= heard {
                continue;
            }
            audio.stop(state.playing[i].1, 0.1);
            state.playing.swap_remove(i);
        }
        let seed = audio.next_seed();
        let AnimalVoices {
            synth_rms,
            last_cut,
            ..
        } = &mut *state;
        let level = *synth_rms
            .entry((c.species.to_ascii_lowercase(), c.call.to_ascii_lowercase()))
            .or_insert_with(|| sounding_rms(fs, &c.species, &c.call));
        let recorded = settings
            .animal_recordings
            .then(|| recorded_call(fs, c, level, seed, &mut recordings, last_cut))
            .flatten();
        let sound: Box<dyn Sound> = match recorded {
            Some(take) => Box::new(take),
            None => Box::new(AnimalCallSound::new(
                fs, &c.species, &c.call, c.urgency, 1.0, seed,
            )),
        };
        let mut opts = PlayOptions::at(c.position)
            .range(1.0, shape.range_m)
            .reverb(0.3);
        if alive.contains(c.entity) {
            opts = opts.follow(c.entity);
        }
        let id = audio.play_boxed(sound, opts);
        if id.is_none() {
            continue;
        }
        state.playing.push((c.entity, id, heard));
        cues.write(AudioCue {
            voice: id,
            position: Some(c.position),
            name: format!("animal.{}.{}", c.species, c.call),
            loudness: (shape.level * 4.0).min(1.0),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(s: &mut AnimalCallSound) -> Vec<f32> {
        let mut out = vec![0.0; (s.secs() * FS) as usize + 4_800];
        let n = s.fill(&mut out);
        out.truncate(n);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// Pitch from zero crossings of the signal low-passed at `below` Hz, Hz.
    fn pitch(x: &[f32], below: f32) -> f32 {
        let mut lp = [Biquad::lowpass(FS, below, 0.7); 3];
        let y: Vec<f32> = x
            .iter()
            .map(|v| lp.iter_mut().fold(*v, |a, f| f.process(a)))
            .collect();
        let crossings = y.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        crossings as f32 / (x.len() as f32 / FS)
    }

    #[test]
    fn calls_are_as_long_and_as_many_as_the_animal_makes_them() {
        let mut howl = AnimalCallSound::new(FS, "wolf", "howl", 0.0, 1.0, 1);
        assert!((2.8..6.0).contains(&howl.secs()), "{}", howl.secs());
        assert_eq!(howl.utterances(), 1);
        let mut barks = AnimalCallSound::new(FS, "dog", "bark", 0.0, 1.0, 2);
        assert!((2..=4).contains(&barks.utterances()));
        let alarm = AnimalCallSound::new(FS, "dog", "bark", 1.0, 1.0, 2);
        assert!(
            alarm.utterances() > barks.utterances(),
            "an alarm barks more"
        );
        for s in [&mut howl, &mut barks] {
            let x = render(s);
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(x.iter().all(|v| v.is_finite()));
            assert!(peak > 0.01 && peak < 0.9, "peak {peak}");
        }
    }

    #[test]
    fn a_howl_is_high_and_a_growl_is_low() {
        let howl = render(&mut AnimalCallSound::new(FS, "wolf", "howl", 0.0, 1.0, 3));
        let growl = render(&mut AnimalCallSound::new(FS, "wolf", "growl", 0.0, 1.0, 3));
        // The middle of the howl sits on its plateau.
        let mid = &howl[howl.len() / 3..howl.len() * 2 / 3];
        let (ph, pg) = (pitch(mid, 900.0), pitch(&growl, 160.0));
        assert!((380.0..760.0).contains(&ph), "howl at {ph} Hz");
        assert!(pg < ph * 0.6, "growl {pg} vs howl {ph}");
        let bear = render(&mut AnimalCallSound::new(FS, "bear", "growl", 0.0, 1.0, 3));
        assert!(
            pitch(&bear, 160.0) < pg * 1.05,
            "a bear growls deeper than a wolf"
        );
    }

    #[test]
    fn a_bleat_quavers() {
        let x = render(&mut AnimalCallSound::new(FS, "sheep", "bleat", 0.0, 1.0, 4));
        // Its envelope swings at ~18 Hz: compare the level in 5 ms windows.
        let w = (0.005 * FS) as usize;
        let mid = &x[x.len() / 4..x.len() * 3 / 4];
        let levels: Vec<f32> = mid.chunks(w).map(rms).collect();
        let max = levels.iter().fold(0.0f32, |m, v| m.max(*v));
        let min = levels.iter().fold(f32::MAX, |m, v| m.min(*v));
        assert!(max > min * 2.0, "quaver {min}..{max}");
        // And a snort is breath, with no pitch to it.
        let snort = render(&mut AnimalCallSound::new(FS, "deer", "snort", 0.0, 1.0, 5));
        assert!(rms(&snort) > 1e-3);
    }

    /// The NPC AI's horses, foxes, rabbits and the farmyard's birds each get their own call,
    /// not the bark unknown calls fall back on (a fox's bark is a high one); all are sane, and
    /// a horse's nicker is a low rumble.
    #[test]
    fn horses_foxes_and_the_farmyard_call_as_themselves() {
        let calls = [
            ("horse", "nicker"),
            ("horse", "snort"),
            ("horse", "whinny"),
            ("horse", "squeal"),
            ("fox", "scream"),
            ("rabbit", "scream"),
            ("rooster", "crow"),
            ("hen", "cluck"),
            ("hen", "cackle"),
        ];
        for (species, call) in calls {
            let (shape, _) = shape(species, call);
            let bark = shape.pitch == BARK.pitch && shape.formants == BARK.formants;
            assert!(!bark, "{species} {call} is a bark");
            let x = render(&mut AnimalCallSound::new(FS, species, call, 0.5, 1.0, 13));
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(x.iter().all(|v| v.is_finite()));
            assert!(peak > 0.005 && peak < 0.95, "{species} {call}: peak {peak}");
        }
        let (_, fox) = shape("fox", "bark");
        assert!(fox > 1.3, "a fox barks high: {fox}");
        let nicker = render(&mut AnimalCallSound::new(
            FS, "horse", "nicker", 0.0, 1.0, 14,
        ));
        let whinny = render(&mut AnimalCallSound::new(
            FS, "horse", "whinny", 0.0, 1.0, 14,
        ));
        assert!(pitch(&nicker, 300.0) < pitch(&whinny, 2_000.0) * 0.3);
    }

    /// Every bird's alarm is its own call, not the bark unknown calls fall back on; a duck's
    /// quacks die away; a raven calls lower than a gull; all of them are sane.
    #[test]
    fn birds_call_as_birds() {
        let calls = [
            ("rook", "caw"),
            ("raven", "kronk"),
            ("mallard", "quack"),
            ("gull", "kek"),
            ("heron", "croak"),
            ("grouse", "go_back"),
        ];
        for (species, call) in calls {
            let (shape, _) = shape(species, call);
            let bark = shape.pitch == BARK.pitch && shape.formants == BARK.formants;
            assert!(!bark, "{species} {call} is a bark");
            let mut s = AnimalCallSound::new(FS, species, call, 0.5, 1.0, 11);
            let x = render(&mut s);
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(x.iter().all(|v| v.is_finite()));
            assert!(peak > 0.01 && peak < 0.95, "{species} {call}: peak {peak}");
            assert!(shape.range_m >= 300.0, "{species} carries");
        }
        // The heron's croak is the heron's, the raven's croak the raven's.
        assert_eq!(shape("raven", "croak").0.pitch, KRONK.pitch);
        // The quacks die away: the last is well under the first.
        let mut duck = AnimalCallSound::new(FS, "mallard", "quack", 0.0, 1.0, 5);
        let n = duck.utterances();
        assert!(n >= 3);
        let amps: Vec<f32> = duck.utterances.iter().map(|u| u.amp).collect();
        assert!(amps[n - 1] < amps[0] * 0.75, "{amps:?}");
        let x = render(&mut duck);
        let first = duck.utterances[0];
        let last = duck.utterances[n - 1];
        let level = |u: Utterance| rms(&x[u.start as usize..(u.start + u.len) as usize]);
        assert!(level(last) < level(first) * 0.8);
        // Deep raven, high gull.
        let raven = render(&mut AnimalCallSound::new(FS, "raven", "kronk", 0.0, 1.0, 6));
        let gull = render(&mut AnimalCallSound::new(FS, "gull", "kek", 0.0, 1.0, 6));
        assert!(pitch(&raven, 600.0) < pitch(&gull, 1_100.0) * 0.8);
    }
}
