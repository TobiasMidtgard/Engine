//! Sleepers heard through the walls at night: everyone abed (animation param `sleep`, NPC
//! AI's bed spots) breathes as the asleep do, and many snore, each in their own way; now and
//! then one sighs or turns over with the bed creaking under them. Walking down a street after
//! dark you hear the houses asleep, muffled by their walls (the room acoustics do that).
//!
//! * A sleeper's style is fixed by who they are: a deep rattling snore, a light one, a wheezy
//!   whistle on the breath in, or just slow heavy breathing.
//! * The nearest [`MOST_SLEEPERS`] within [`SLEEP_M`] are heard.
//! * Recorded snores (`snore_deep`, `snore_light`; 7 sleepers), else the synthesis: the
//!   soft palate fluttering at 25 to 45 Hz through the throat's and nose's resonances on the
//!   breath in, the breath out through the mouth.
//!
//! * **Put to sleep** where they stood ([`MindKind::Sleep`]: sleeping smoke, a drugged cup, a
//!   spell): from [`DROP_OFF_S`] after it takes they sleep the same way on the ground (a
//!   coat's rustle where a bed would creak) until it runs out, when they wake with a snort
//!   and a sniff, or until a blow ([`DamageEvent`]) jerks them awake with a snort and a gasp.
//!
//! * **Into bed and out of it** (`sleep` crossing a half within [`BED_M`]): lying down (anim
//!   `lie_down`, [`LIE_DOWN_S`]) is a weight dropped onto the straw tick, the frame taking it,
//!   the legs up, the blanket pulled over and a sigh, and the breathing of sleep only from
//!   [`ASLEEP_AFTER_S`] on; getting up (`get_out_of_bed`, [`OUT_OF_BED_S`]) is a snort and a
//!   sniff, the blanket thrown back, the frame as they come up and swing the legs out, bare
//!   feet on the boards, the bed let go and often a yawn. Shaken awake (the RPG's `woke`, item
//!   `shaken`: the hero or a villager rousing the house) it starts with the bed rocked under
//!   the waker's hands and a gasp, and ends in a hard breath, not a yawn.
//!
//! As the inns and cottages of Kingdom Come: Deliverance at night.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationParams;
use engine_world::{DamageEvent, MindEffect, MindKind, StoryEvent};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::farming::Laid;
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// Sleepers heard within this, m.
pub const SLEEP_M: f64 = 14.0;
/// One put to sleep starts sleeping this long after it takes (s): the slump is the potion's or
/// the spell's own sound.
pub const DROP_OFF_S: f64 = 2.5;
/// At most this many sleepers heard at once (the nearest).
pub const MOST_SLEEPERS: usize = 3;
/// Getting in and out of bed heard within this, m.
pub const BED_M: f64 = 12.0;
/// Getting out of bed (anim's `get_out_of_bed`, `OUT_OF_BED_SECS`), s.
pub const OUT_OF_BED_S: f32 = 2.0;
/// Lying down (anim's `lie_down`), s.
pub const LIE_DOWN_S: f32 = 2.4;
/// One just lain down is heard breathing as the asleep do from this long after, s.
pub const ASLEEP_AFTER_S: f64 = 3.4;
/// Getting up waits this long for the story event saying they were shaken, s.
const SHAKEN_WAIT_S: f64 = 0.12;
/// No second getting in or out of bed for the same one within this, s.
const BED_AGAIN_S: f64 = 3.0;
// Getting up within the clip: up on the elbows, sat with the legs over, the feet down.
const ON_ELBOWS_AT: f32 = 0.44;
const LEGS_OUT_AT: f32 = 1.15;
const FEET_DOWN_AT: [f32; 2] = [1.42, 1.62];
const _: () = assert!(ON_ELBOWS_AT < LEGS_OUT_AT && FEET_DOWN_AT[1] < OUT_OF_BED_S);
// Lying down: sat on the mattress (anim key 0.35 of 2.4 s), lying (2.4 s).
const SAT_ON_BED_AT: f32 = 0.84;
const _: () = assert!(SAT_ON_BED_AT < LIE_DOWN_S && (LIE_DOWN_S as f64) < ASLEEP_AFTER_S);

/// Laid out this long in one voice (another follows while they sleep on), s.
const LAID_S: f32 = 40.0;

/// Recorded takes: `snore_deep`, `snore_light`, `bed_turn` (the bedding), `bed_creak`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/sleepers.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/sleepers.json: {e}");
                Vec::new()
            })
    })
}

/// How one sleeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sleep {
    /// A deep rattling snore.
    Deep,
    /// A light snore.
    Light,
    /// A whistle in the nose on the breath in.
    Wheezy,
    /// Slow heavy breathing, no snore.
    Breathing,
}

impl Sleep {
    /// The style of the sleeper with `seed` (their entity): most snore.
    pub fn of(seed: u64) -> Self {
        let mut r = Noise::new(seed ^ 0x534c_4550);
        match (r.range(0.0, 1.0) * 10.0) as u32 {
            0..=2 => Self::Deep,
            3..=5 => Self::Light,
            6 => Self::Wheezy,
            _ => Self::Breathing,
        }
    }
}

/// The voice of one sleeper, from who they are: pitch of the flutter, the throat, the pace.
#[derive(Debug, Clone, Copy)]
struct Throat {
    /// Soft palate flutter, Hz.
    flutter: f32,
    /// Throat resonance, Hz.
    throat: f32,
    /// A breath every this long, s.
    breath: f32,
    /// Loudness.
    loud: f32,
}

impl Throat {
    fn of(sleep: Sleep, seed: u64) -> Self {
        let mut r = Noise::new(seed ^ 0x5448_524f);
        let (flutter, loud) = match sleep {
            Sleep::Deep => (r.range(24.0, 32.0), 1.0),
            Sleep::Light => (r.range(32.0, 45.0), 0.55),
            Sleep::Wheezy => (r.range(30.0, 40.0), 0.5),
            Sleep::Breathing => (0.0, 0.4),
        };
        Self {
            flutter,
            throat: r.range(150.0, 240.0),
            breath: r.range(3.8, 5.2),
            loud,
        }
    }
}

/// One snore on the breath in: the palate flutters, swelling and fading, under the air.
fn snore_in(f: &mut Foley, at: f32, len: f32, t: &Throat, rng: &mut Noise) {
    let fs = f.fs;
    // The flutter in a few runs, swelling to the middle of the breath and fading.
    let runs = 6;
    let step = len / runs as f32;
    for k in 0..runs {
        let x = (k as f32 + 0.5) / runs as f32;
        let swell = (std::f32::consts::PI * x).sin().powf(1.5);
        let rate = t.flutter * rng.range(0.94, 1.06);
        f.squeal(
            at + k as f32 * step,
            (step * rate) as u32,
            rate,
            0.22 * t.loud * swell,
            modes(
                fs,
                t.throat * rng.range(0.97, 1.03),
                &[
                    (1.0, 0.035, 1.0),
                    (2.9, 0.02, 0.55),
                    (5.6, 0.012, 0.3),
                    (9.0, 0.008, 0.15),
                ],
            ),
        );
    }
    // The air drawn in under it.
    let s = f.burst(
        at,
        len,
        Biquad::bandpass(fs, 1_100.0, 0.7),
        0.03 * t.loud,
        0.45,
    );
    s.wobble = 0.3;
}

/// A breath in through the nose, whistling for a wheezy sleeper.
fn breath_in(f: &mut Foley, at: f32, len: f32, t: &Throat, whistle: bool) {
    let fs = f.fs;
    let s = f.burst(at, len, Biquad::bandpass(fs, 1_400.0, 0.8), 0.05, 0.5);
    s.wobble = 0.2;
    if whistle {
        let s = f.burst(
            at + len * 0.2,
            len * 0.7,
            Biquad::bandpass(fs, 2_400.0, 9.0),
            0.06 * t.loud,
            0.5,
        );
        s.glide = Some((2_200.0, 2_700.0, 9.0));
    }
}

/// The breath let out through the mouth, the lips puffing a little at its start.
fn breath_out(f: &mut Foley, at: f32, len: f32, t: &Throat, puff: bool) {
    let fs = f.fs;
    if puff {
        f.burst(
            at,
            0.08,
            Biquad::lowpass(fs, 380.0, 0.8),
            0.18 * t.loud,
            0.2,
        );
    }
    let s = f.burst(at, len, Biquad::bandpass(fs, 650.0, 0.6), 0.045, 0.15);
    s.glide = Some((750.0, 480.0, 0.6));
}

/// A sigh in sleep: a long voiced breath out, falling.
fn sigh(f: &mut Foley, at: f32, t: &Throat) {
    let fs = f.fs;
    let s = f.burst(at, 1.3, Biquad::bandpass(fs, 600.0, 2.5), 0.07, 0.2);
    s.glide = Some((700.0, 380.0, 2.5));
    let rate = t.throat * 0.55;
    f.squeal(
        at + 0.1,
        (0.7 * rate) as u32,
        rate,
        0.02,
        modes(fs, 520.0, &[(1.0, 0.02, 1.0), (2.2, 0.015, 0.4)]),
    );
}

/// Turning over on the ground: the coat rustling, a boot scuffing.
fn shift(f: &mut Foley, at: f32, rng: &mut Noise) {
    let fs = f.fs;
    let s = f.burst(at, 0.9, Biquad::bandpass(fs, 1_500.0, 0.6), 0.035, 0.3);
    s.grains = 0.6;
    let b = f.burst(
        at + rng.range(0.3, 0.6),
        0.18,
        Biquad::bandpass(fs, 700.0, 0.9),
        0.03,
        0.05,
    );
    b.grains = 0.5;
}

/// Waking: a last snore cut off in a snort, then a sharp breath in (a gasp when jerked awake
/// by a blow, a sniff when it wore off), and a mumble.
pub(crate) fn waking_sound(fs: f32, who: u64, seed: u64, jerked: bool) -> Foley {
    let sleep = Sleep::of(who);
    let mut t = Throat::of(sleep, who);
    t.loud = t.loud.max(0.8);
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5741_4b45));
    snore_in(&mut f, 0.0, 0.3, &t, &mut rng);
    f.burst(0.28, 0.06, Biquad::lowpass(fs, 500.0, 0.8), 0.25, 0.005);
    if jerked {
        let g = f.burst(0.4, 0.35, Biquad::bandpass(fs, 1_600.0, 0.9), 0.14, 0.03);
        g.glide = Some((1_300.0, 2_000.0, 0.9));
    } else {
        for k in 0..2 {
            let s = f.burst(
                0.6 + k as f32 * 0.18,
                0.1,
                Biquad::bandpass(fs, 2_600.0, 1.2),
                0.05,
                0.02,
            );
            s.wobble = 0.2;
        }
    }
    // A mumble through closed lips.
    let rate = t.throat * 0.6;
    f.squeal(
        if jerked { 0.9 } else { 1.1 },
        (0.4 * rate) as u32,
        rate,
        0.03,
        modes(fs, 300.0, &[(1.0, 0.02, 1.0), (2.4, 0.015, 0.4)]),
    );
    f.last(1.8);
    f
}

/// A bed frame's joint creaking under a shift of weight, synthesized: `len` s, `amp` loud.
fn creak(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, amp: f32) {
    let fs = f.fs;
    let rate = rng.range(30.0, 55.0);
    f.squeal(
        at,
        ((len * rate) as u32).max(3),
        rate,
        amp,
        modes(
            fs,
            rng.range(240.0, 420.0),
            &[(1.0, 0.05, 1.0), (2.3, 0.03, 0.5)],
        ),
    );
}

/// The bedding: a recorded rustle, else straw and wool shoved about.
fn bedding(f: &mut Foley, rec: &mut Rec, at: f32, rms: f32, max_s: f32) {
    if !rec.take(f, "bed_turn", at, rms, max_s) {
        let fs = f.fs;
        let s = f.burst(
            at,
            max_s.min(1.0),
            Biquad::bandpass(fs, 1_700.0, 0.6),
            rms * 2.0,
            0.15,
        );
        s.grains = 0.65;
    }
}

/// The frame: a recorded creak, else a synthesized one.
fn frame(f: &mut Foley, rec: &mut Rec, rng: &mut Noise, at: f32, rms: f32, max_s: f32) {
    if !rec.take(f, "bed_creak", at, rms, max_s) {
        creak(f, rng, at, max_s.min(0.6), rms * 2.5);
    }
}

/// A bare foot set down on floorboards: a soft low thud and the board's tap.
fn foot_down(f: &mut Foley, at: f32, amp: f32) {
    let fs = f.fs;
    f.burst(at, 0.09, Biquad::lowpass(fs, 220.0, 0.8), amp, 0.004);
    f.burst(
        at,
        0.03,
        Biquad::bandpass(fs, 1_100.0, 1.0),
        amp * 0.15,
        0.002,
    );
}

/// Getting out of bed ([`OUT_OF_BED_S`] from `sleep` going down): woken of themselves, a snort
/// and a sniff, the blanket thrown back, the frame as they come up and swing the legs out,
/// bare feet on the boards, the bed let go, and often a yawn; `shaken` awake, the bed rocked
/// under the waker's hands and a gasp first, and a hard breath out at the end.
pub(crate) fn rise_sound(
    fs: f32,
    who: u64,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
    shaken: bool,
    male: bool,
) -> Foley {
    let sleep = Sleep::of(who);
    let mut t = Throat::of(sleep, who);
    t.loud = t.loud.max(0.7);
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5249_5345));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x6265_6473),
    };
    // A last snore cut off in a snort.
    snore_in(&mut f, 0.0, 0.25, &t, &mut rng);
    f.burst(0.24, 0.06, Biquad::lowpass(fs, 500.0, 0.8), 0.22, 0.005);
    if shaken {
        // Hands on the shoulder rocking it: the bedding shoved, the frame knocking.
        for k in 0..3 {
            let at = 0.05 + k as f32 * 0.2;
            let s = f.burst(at, 0.15, Biquad::bandpass(fs, 1_400.0, 0.7), 0.05, 0.03);
            s.grains = 0.6;
            creak(&mut f, &mut rng, at + 0.03, 0.12, 0.035);
        }
        if !rec.take(&mut f, "gasp", 0.36, 0.035, 0.8) {
            let g = f.burst(0.36, 0.35, Biquad::bandpass(fs, 1_600.0, 0.9), 0.14, 0.03);
            g.glide = Some((1_300.0, 2_000.0, 0.9));
        }
    } else {
        for k in 0..2 {
            let s = f.burst(
                0.45 + k as f32 * 0.17,
                0.1,
                Biquad::bandpass(fs, 2_600.0, 1.2),
                0.05,
                0.02,
            );
            s.wobble = 0.2;
        }
    }
    // The blanket thrown back, up on the elbows, the legs swung out over the side.
    bedding(&mut f, &mut rec, 0.15, 0.024, 1.1);
    frame(&mut f, &mut rec, &mut rng, ON_ELBOWS_AT, 0.02, 0.8);
    frame(&mut f, &mut rec, &mut rng, LEGS_OUT_AT, 0.016, 0.6);
    // Bare feet on the boards, and the bed let go as they stand.
    for at in FEET_DOWN_AT {
        foot_down(&mut f, at + rng.range(-0.03, 0.03), 0.11);
    }
    creak(&mut f, &mut rng, OUT_OF_BED_S - 0.1, 0.35, 0.04);
    if shaken {
        // A hard breath out, wide awake.
        let b = f.burst(
            OUT_OF_BED_S + 0.1,
            0.5,
            Biquad::bandpass(fs, 900.0, 0.8),
            0.05,
            0.05,
        );
        b.glide = Some((1_000.0, 700.0, 0.8));
        f.last(3.5);
    } else if rng.range(0.0, 1.0) < 0.75 {
        let at = OUT_OF_BED_S + 0.25;
        let (own, other) = if male {
            ("yawn_m", "yawn")
        } else {
            ("yawn", "yawn_f")
        };
        if !rec.take(&mut f, own, at, 0.026, 3.5) && !rec.take(&mut f, other, at, 0.026, 3.5) {
            let low = if male { 1.0 } else { 1.5 };
            let s = f.burst(at, 1.5, Biquad::bandpass(fs, 500.0 * low, 0.8), 0.045, 0.6);
            s.glide = Some((450.0 * low, 900.0 * low, 0.7));
            let s = f.burst(
                at + 1.4,
                1.1,
                Biquad::bandpass(fs, 700.0 * low, 0.8),
                0.035,
                0.15,
            );
            s.glide = Some((800.0 * low, 400.0 * low, 0.6));
        }
        f.last(6.0);
    } else {
        f.last(3.0);
    }
    f
}

/// Lying down ([`LIE_DOWN_S`] from `sleep` going up): sat down on the straw tick with the frame
/// taking the weight, the legs up and lying back, the blanket pulled over, and a sigh.
pub(crate) fn lie_sound(
    fs: f32,
    who: u64,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let t = Throat::of(Sleep::of(who), who);
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4c49_4544));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x7469_636b),
    };
    // Sat down: the weight on the tick, the straw crunching, the frame.
    f.burst(
        SAT_ON_BED_AT,
        0.14,
        Biquad::lowpass(fs, 200.0, 0.8),
        0.12,
        0.01,
    );
    bedding(&mut f, &mut rec, SAT_ON_BED_AT, 0.024, 0.9);
    frame(&mut f, &mut rec, &mut rng, SAT_ON_BED_AT + 0.05, 0.02, 0.9);
    // The legs up, lying back.
    creak(&mut f, &mut rng, 1.75, 0.4, 0.035);
    // The blanket pulled over, settled, and a sigh.
    bedding(&mut f, &mut rec, LIE_DOWN_S - 0.3, 0.018, 1.4);
    sigh(&mut f, LIE_DOWN_S + 0.4, &t);
    f.last(4.6);
    f
}

/// Turning over: the bed creaks, the bedding rustles.
fn turn(f: &mut Foley, rec: &mut Rec, at: f32, rng: &mut Noise) {
    let fs = f.fs;
    let rustled = rec.take(f, "bed_turn", at, 0.02, 3.0);
    if !rec.take(f, "bed_creak", at + 0.2, 0.02, 1.3) && !rec.take(f, "floorboard", at, 0.025, 1.0)
    {
        let rate = rng.range(35.0, 55.0);
        f.squeal(
            at,
            (0.5 * rate) as u32,
            rate,
            0.05,
            modes(
                fs,
                rng.range(260.0, 400.0),
                &[(1.0, 0.05, 1.0), (2.2, 0.03, 0.5)],
            ),
        );
    }
    if !rustled {
        let s = f.burst(at + 0.1, 1.1, Biquad::bandpass(fs, 1_800.0, 0.6), 0.04, 0.3);
        s.grains = 0.65;
    }
}

/// A sleeper's breathing laid out ahead: snores or breaths, with now and then a sigh or a turn.
pub(crate) fn sleeper_sound(
    fs: f32,
    who: u64,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
    abed: bool,
) -> (Laid, bool) {
    let sleep = Sleep::of(who);
    let t = Throat::of(sleep, who);
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x534e_4f52));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5a5a_5a5a),
    };
    // A recorded sleeper when there are takes of the style.
    let kind = match sleep {
        Sleep::Breathing => "sleep_breath",
        Sleep::Deep => "snore_deep",
        Sleep::Light | Sleep::Wheezy => "snore_light",
    };
    let rms = 0.07 * t.loud;
    let mut at = 0.0;
    while at < LAID_S && rec.take(&mut f, kind, at, rms, LAID_S - at) {
        at = (f.len as f32 / fs).max(at + 2.0);
        // Between one stretch of snoring and the next, now and then they turn over.
        if at < LAID_S - 4.0 && rng.range(0.0, 1.0) < 0.4 {
            if abed {
                turn(&mut f, &mut rec, at + 0.4, &mut rng);
            } else {
                shift(&mut f, at + 0.4, &mut rng);
            }
            at += rng.range(3.0, 5.0);
        }
    }
    if at > 0.0 {
        f.last(LAID_S.min(at));
        return (Laid::new(f), true);
    }
    let mut at = rng.range(0.0, t.breath);
    let mut next_aside = rng.range(12.0, 30.0);
    while at < LAID_S {
        let len_in = t.breath * rng.range(0.32, 0.4);
        let len_out = t.breath * rng.range(0.38, 0.46);
        match sleep {
            Sleep::Breathing => breath_in(&mut f, at, len_in, &t, false),
            Sleep::Wheezy => {
                breath_in(&mut f, at, len_in, &t, true);
                snore_in(&mut f, at, len_in, &t, &mut rng);
            }
            _ => snore_in(&mut f, at, len_in, &t, &mut rng),
        }
        let out = at + len_in + rng.range(0.05, 0.3);
        breath_out(
            &mut f,
            out,
            len_out,
            &t,
            sleep == Sleep::Deep && rng.range(0.0, 1.0) < 0.5,
        );
        at += t.breath * rng.range(0.92, 1.08);
        if at > next_aside && at < LAID_S - 4.0 {
            // A sigh, or turning over; a pause in the snoring after it.
            if rng.range(0.0, 1.0) < 0.5 {
                sigh(&mut f, at, &t);
            } else if abed {
                turn(&mut f, &mut rec, at, &mut rng);
            } else {
                shift(&mut f, at, &mut rng);
            }
            at += rng.range(2.5, 5.0);
            next_aside = at + rng.range(18.0, 40.0);
        }
    }
    f.last(LAID_S + 1.0);
    (Laid::new(f), false)
}

#[derive(Resource, Debug, Default)]
pub(crate) struct Sleepers {
    heard: Vec<(Entity, VoiceId)>,
    /// Those put to sleep: from when they sleep, and until when.
    spelled: Vec<(Entity, f64, f64)>,
    played: u64,
    /// Those near with a `sleep` parameter: abed by it, and since when.
    beds: Vec<(Entity, bool, f64)>,
    /// Out of bed: from when, waiting on word that they were shaken.
    rising: Vec<(Entity, f64)>,
    /// Shaken awake (the RPG's `woke`, item `shaken`): when.
    shaken: Vec<(Entity, f64)>,
    /// Just lain down: when.
    lain: Vec<(Entity, f64)>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sleeper_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut minds: MessageReader<MindEffect>,
    mut blows: MessageReader<DamageEvent>,
    mut stories: MessageReader<StoryEvent>,
    abed: Query<(Entity, Option<&AnimationParams>, &GlobalTransform)>,
    looks: crate::speech::Looks,
    mut state: ResMut<Sleepers>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.sleepers;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for m in minds.read() {
        if m.kind == MindKind::Sleep && m.secs > 0.0 {
            state.spelled.retain(|s| s.0 != m.target);
            state.spelled.push((
                m.target,
                now + DROP_OFF_S,
                now + f64::from(m.secs).max(DROP_OFF_S),
            ));
        }
    }
    // Waking: struck, or it wore off.
    let mut woken: Vec<(Entity, bool)> = Vec::new();
    for b in blows.read() {
        if let Some(i) = state.spelled.iter().position(|s| s.0 == b.target) {
            if now >= state.spelled[i].1 {
                woken.push((b.target, true));
            }
            state.spelled.swap_remove(i);
        }
    }
    state.spelled.retain(|s| {
        let on = now < s.2;
        if !on {
            woken.push((s.0, false));
        }
        on
    });
    let asleep = |who: Entity, p: Option<&AnimationParams>| {
        if p.is_some_and(|p| p.get("sleep") > 0.5) {
            Some(true)
        } else {
            state
                .spelled
                .iter()
                .any(|s| s.0 == who && now >= s.1)
                .then_some(false)
        }
    };
    let mut near: Vec<(f64, Entity, DVec3, bool)> = if running {
        abed.iter()
            .filter_map(|(who, p, t)| {
                let bed = asleep(who, p)?;
                let at = t.translation();
                let d = at.distance(ears);
                (d < SLEEP_M).then_some((d, who, at, bed))
            })
            .collect()
    } else {
        Vec::new()
    };
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(MOST_SLEEPERS);
    state.heard.retain(|&(who, v)| {
        let on = near.iter().any(|n| n.1 == who);
        if !on {
            audio.set_param(v, "stop", 1.0);
        }
        on && audio.is_playing(v)
    });
    for (who, jerked) in woken {
        let Ok((_, _, t)) = abed.get(who) else {
            continue;
        };
        let at = t.translation() + DVec3::Y * 0.4;
        if !running || at.distance(ears) > SLEEP_M {
            continue;
        }
        state.played += 1;
        let seed = 0x5741_0000 ^ state.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let id = audio.play_boxed(
            Box::new(waking_sound(fs, who.to_bits(), seed, jerked)),
            PlayOptions::at(at)
                .range(1.0, SLEEP_M as f32 * 1.2)
                .gain_db(4.0)
                .follow(who),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: if jerked {
                    "sleep.jerked_awake"
                } else {
                    "sleep.woke"
                }
                .into(),
                loudness: 0.1,
            });
        }
    }
    // Into bed and out of it.
    for s in stories.read() {
        if s.kind == "woke"
            && s.item == "shaken"
            && let Some(e) = s.target
        {
            state.shaken.push((e, now));
        }
    }
    state.shaken.retain(|s| now - s.1 < 1.5);
    state.lain.retain(|l| now - l.1 < ASLEEP_AFTER_S);
    let mut beds: Vec<(Entity, bool, f64)> = Vec::new();
    if running {
        for (who, p, t) in &abed {
            let Some(p) = p else { continue };
            if t.translation().distance(ears) > BED_M {
                continue;
            }
            let lying = p.get("sleep") > 0.5;
            let mut since = now - BED_AGAIN_S;
            if let Some(&(_, was, at)) = state.beds.iter().find(|b| b.0 == who) {
                since = at;
                if was != lying && now - at >= BED_AGAIN_S {
                    since = now;
                    if lying {
                        state.lain.push((who, now));
                        let seed = audio.next_seed();
                        let f = lie_sound(fs, who.to_bits(), seed, &mut recordings, wait);
                        let at = t.translation() + DVec3::Y * 0.5;
                        let id = audio.play_boxed(
                            Box::new(f),
                            PlayOptions::at(at)
                                .range(1.0, BED_M as f32 * 1.2)
                                .follow(who),
                        );
                        if !id.is_none() {
                            cues.write(AudioCue {
                                voice: id,
                                position: Some(at),
                                name: "sleep.lay_down".into(),
                                loudness: 0.08,
                            });
                        }
                    } else {
                        state.rising.push((who, now));
                    }
                } else if was != lying {
                    // Too soon again: taken as it is, heard next time.
                    since = at;
                }
            }
            beds.push((who, lying, since));
        }
    }
    state.beds = beds;
    let rising = std::mem::take(&mut state.rising);
    for (who, from) in rising {
        if now - from < SHAKEN_WAIT_S {
            state.rising.push((who, from));
            continue;
        }
        let Ok((_, _, t)) = abed.get(who) else {
            continue;
        };
        let shaken = state.shaken.iter().any(|s| s.0 == who);
        let male = crate::speech::look_of(&looks, who)
            .map_or(who.to_bits().is_multiple_of(2), |(sex, _)| sex >= 0.5);
        let seed = audio.next_seed();
        let f = rise_sound(fs, who.to_bits(), seed, &mut recordings, wait, shaken, male);
        let at = t.translation() + DVec3::Y * 0.5;
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at)
                .range(1.0, BED_M as f32 * 1.2)
                .gain_db(if shaken { 2.0 } else { 0.0 })
                .follow(who),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: if shaken {
                    "sleep.shaken_up"
                } else {
                    "sleep.got_up"
                }
                .into(),
                loudness: 0.08,
            });
        }
    }
    for (_, who, at, bed) in near {
        if state.heard.iter().any(|h| h.0 == who) || state.lain.iter().any(|l| l.0 == who) {
            continue;
        }
        let seed = audio.next_seed();
        let (sound, recorded) = sleeper_sound(fs, who.to_bits(), seed, &mut recordings, wait, bed);
        let id = audio.play_boxed(
            Box::new(sound),
            PlayOptions::at(at + DVec3::Y * if bed { 0.5 } else { 0.3 })
                .range(1.0, SLEEP_M as f32 * 1.2)
                .follow(who),
        );
        if !id.is_none() {
            state.heard.push((who, id));
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: if recorded {
                    "sleep.snore"
                } else {
                    "sleep.breath"
                }
                .into(),
                loudness: 0.05,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    fn render(s: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * FS) as usize];
        let got = s.fill(&mut out);
        out.truncate(got);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// A sleeper of each style.
    fn of(style: Sleep) -> u64 {
        (0..200u64).find(|&w| Sleep::of(w) == style).unwrap()
    }

    #[test]
    fn sleepers_breathe_in_a_slow_rhythm_and_snorers_are_louder() {
        let mut rec = Recordings::default();
        let mut level = Vec::new();
        for style in [Sleep::Deep, Sleep::Light, Sleep::Wheezy, Sleep::Breathing] {
            let x = render(
                &mut sleeper_sound(FS, of(style), 9, &mut rec, true, true).0,
                20.0,
            );
            assert!(x.iter().all(|v| v.is_finite()));
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.005 && peak < 0.9, "{style:?} peak {peak}");
            // Breaths: the level rises and falls every few seconds, it never drones.
            let w = (0.25 * FS) as usize;
            let env: Vec<f32> = x.chunks(w).map(rms).collect();
            let hi = env.iter().cloned().fold(0.0, f32::max);
            let quiet = env.iter().filter(|e| **e < hi * 0.25).count();
            assert!(
                quiet > env.len() / 6,
                "{style:?}: {quiet} quiet of {}",
                env.len()
            );
            level.push(rms(&x));
        }
        assert!(
            level[0] > level[3],
            "a deep snore is louder than breathing: {level:?}"
        );
    }
}
