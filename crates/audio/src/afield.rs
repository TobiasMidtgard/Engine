//! Out in the wilds (Animation's hunting and weather layers, `anim/src/hunt.rs`): the game's
//! params and triggers for reading a track, skinning a kill, taking up its hide, warming the
//! hands at a fire and the cold, heard on whoever does them.
//!
//! * **Skinning** (param `skin`): knelt at the kill, the knife working under the hide in
//!   strokes (three to the animation's four-second round, at its `knife_cut` marks), each a
//!   sticky slicing tear, the fist peeling the hide back off the flesh with a wet pull, now and
//!   then the edge scraping the membrane.
//! * **The hide taken up** (trigger `take_hide`): the hide rolled up in heavy flops of leather
//!   and fur, heaved onto the shoulder with a grunt and a slap, and up onto the feet.
//! * **A coat taken off the fallen** (the same kneel and take-up, the RPG's `strip.rs`, at a
//!   person lying there rather than a kill): the coat tugged loose, buttons slipped, the body
//!   rolled a little to pull an arm out of its sleeve; then pulled free, shaken out and
//!   bundled, and up onto the feet. No knife, no hide.
//! * **A track read** (trigger `study_track`): down on a knee in the grass and leaves, a finger
//!   brushing the print's crumbs of earth, a sniff, a thoughtful "hm", and up again.
//! * **Warming the hands** (param `warm_hands`): the palms rubbed briskly together, and now
//!   and then a long warm breath blown into the cupped hands.
//! * **The cold** (param `chill`, 0..1): a shivering breath through the teeth now and then,
//!   the teeth chattering when it is bitter, oftener the colder (the player's own cold is the
//!   RPG's need, `needs.rs`, so one it has told of is left to that).
//! * **A yawn** (trigger `yawn`): the stretch's long yawn (again, not on the player).
//!
//! Recorded takes where loaded (`assets/audio/afield.json`, and the shivers, yawns, flesh and
//! cloth of other files), synthesized otherwise.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{Appearance, StoryEvent};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// Recorded takes: `rub_hands`, `blow_hands`, `skinning`, `hide_flop`, `kneel`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/afield.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/afield.json: {e}");
                Vec::new()
            })
    })
}

/// Stretches heard at once, the nearest.
const MOST_AT_ONCE: usize = 4;
/// `chill` under this is not cold enough to be heard.
const CHILL_HEARD: f32 = 0.15;
/// The animation's skinning round (s) and its knife strokes in it (`anim`'s `SKIN_SECS`,
/// `KNIFE_CUTS`).
const SKIN_ROUND_S: f32 = 4.0;
/// A person this near the kneeler's hands is who is knelt at, not a kill (m; the RPG kneels the
/// hero at a fallen one's chest, whose root is at its feet 1.1 m down the body).
pub const PERSON_KNELT_AT_M: f64 = 1.5;
const KNIFE_CUTS: [f32; 3] = [0.75, 2.0, 3.25];
/// When in its clip the yawn opens the mouth (s, `anim`'s `YAWN_AT`), less the breath in.
const YAWN_DELAY_S: f32 = 0.45;
/// When in its clip the hide goes onto the shoulder (s, `anim`'s `HIDE_UP_AT`).
const HIDE_UP_S: f32 = 1.3;
/// When the finger meets the print (s, `anim`'s `TRACK_READ_AT`).
const TRACK_READ_S: f32 = 1.6;
/// One told of by the RPG's needs is the player for this long (s).
const PLAYER_HELD_S: f64 = 900.0;

/// One stretch of work, or one moment, heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Afield {
    /// A round of skinning: three knife strokes and the hide pulled back.
    Skin,
    /// The hide rolled up and taken onto the shoulder.
    TakeHide,
    /// A track read, knelt to.
    StudyTrack,
    /// The hands rubbed together, perhaps blown into.
    WarmHands,
    /// A shiver, 2 (chilly) .. 5 (bitter).
    Shiver(u8),
    /// A yawn.
    Yawn,
    /// Knelt at a fallen person, not a kill (the RPG takes coats off the fallen with the
    /// skinning kneel): the coat worked loose, buttons undone, the arms pulled out of it.
    Unbutton,
    /// The coat pulled free and bundled up, not a hide rolled.
    CoatTaken,
}

impl Afield {
    pub const ALL: [Afield; 9] = [
        Afield::Skin,
        Afield::TakeHide,
        Afield::StudyTrack,
        Afield::WarmHands,
        Afield::Shiver(2),
        Afield::Shiver(5),
        Afield::Yawn,
        Afield::Unbutton,
        Afield::CoatTaken,
    ];

    /// What it is when the one knelt at is a person, not a kill.
    fn at_a_person(self) -> Self {
        match self {
            Afield::Skin => Afield::Unbutton,
            Afield::TakeHide => Afield::CoatTaken,
            x => x,
        }
    }

    fn cue(self) -> &'static str {
        match self {
            Afield::Skin => "afield.skin",
            Afield::TakeHide => "afield.take_hide",
            Afield::StudyTrack => "afield.study_track",
            Afield::WarmHands => "afield.warm_hands",
            Afield::Shiver(_) => "afield.shiver",
            Afield::Yawn => "afield.yawn",
            Afield::Unbutton => "afield.unbutton",
            Afield::CoatTaken => "afield.coat_taken",
        }
    }

    /// Its level in the mix, dB.
    fn gain_db(self) -> f32 {
        match self {
            Afield::Skin => 5.0,
            Afield::TakeHide => 5.0,
            Afield::StudyTrack => 6.0,
            Afield::WarmHands => 7.0,
            Afield::Shiver(_) | Afield::Yawn => 3.0,
            Afield::Unbutton | Afield::CoatTaken => 5.0,
        }
    }

    /// Heard within this, m.
    pub fn reach(self) -> f32 {
        match self {
            Afield::Skin | Afield::TakeHide | Afield::Unbutton | Afield::CoatTaken => 14.0,
            Afield::StudyTrack => 10.0,
            Afield::WarmHands => 9.0,
            Afield::Shiver(_) => 10.0,
            Afield::Yawn => 12.0,
        }
    }

    /// Where on the body it is heard, above the feet (m).
    fn height(self) -> f64 {
        match self {
            Afield::Skin | Afield::StudyTrack | Afield::Unbutton => 0.4,
            Afield::TakeHide | Afield::CoatTaken => 0.9,
            Afield::WarmHands => 1.1,
            Afield::Shiver(_) | Afield::Yawn => 1.6,
        }
    }
}

/// Clothes moving: a soft rustle of wool and leather.
fn rustle(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, len: f32, amp: f32) {
    if rec.take(f, "cloth", at, amp * 0.3, len) {
        return;
    }
    let fs = f.fs;
    let b = f.burst(
        at,
        len,
        Biquad::bandpass(fs, rng.range(1_800.0, 2_600.0), 0.6),
        amp,
        0.3,
    );
    b.grains = 0.45;
    b.wobble = 4.0;
}

/// Grass and dead leaves pressed and stirred.
fn leaves(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, amp: f32) {
    let fs = f.fs;
    let b = f.burst(at, len, Biquad::highpass(fs, 2_400.0, 0.7), amp, 0.15);
    b.grains = 0.9;
    let b = f.burst(
        at + 0.02,
        len * 0.7,
        Biquad::bandpass(fs, rng.range(900.0, 1_300.0), 0.8),
        amp * 0.5,
        0.1,
    );
    b.grains = 0.8;
}

/// A knee down on the ground: a soft dull thump.
fn knee(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.006,
        force,
        modes(
            fs,
            rng.range(80.0, 110.0),
            &[(1.0, 0.05, 1.0), (2.4, 0.03, 0.3)],
        ),
    );
}

/// A breath through the nose or mouth: noise round `hz`.
fn breath(f: &mut Foley, at: f32, len: f32, hz: f32, q: f32, amp: f32, attack: f32) {
    let fs = f.fs;
    let b = f.burst(at, len, Biquad::bandpass(fs, hz, q), amp, attack);
    b.wobble = 2.0;
}

/// A sniff: a short sharp breath in through the nose.
fn sniff(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, amp: f32) {
    if rec.take(f, "sniff", at, amp * 0.4, 0.8) {
        return;
    }
    let fs = f.fs;
    let b = f.burst(
        at,
        rng.range(0.14, 0.22),
        Biquad::bandpass(fs, rng.range(2_200.0, 3_200.0), 1.5),
        amp,
        0.6,
    );
    b.glide = Some((2_000.0, 3_400.0, 1.5));
}

/// The knife's stroke under the hide: a sticky slicing tear.
fn slice(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32) {
    if rec.take(f, "skinning", at, 0.012, 0.6) || rec.take(f, "flesh", at, 0.02, 0.5) {
        return;
    }
    let fs = f.fs;
    let len = rng.range(0.28, 0.42);
    let hz = rng.range(1_300.0, 1_700.0);
    let b = f.burst(at, len, Biquad::bandpass(fs, hz, 0.9), 0.05, 0.06);
    b.grains = 0.5;
    b.glide = Some((hz, hz * 1.5, 0.9));
    b.wobble = 3.0;
    // The fibres parting under the edge: a fine crackle.
    let b = f.burst(
        at + 0.03,
        len * 0.8,
        Biquad::highpass(fs, 3_500.0, 0.7),
        0.008,
        0.05,
    );
    b.grains = 0.8;
}

/// The hide peeled back off the flesh in the fist: a wet sucking pull.
fn peel(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32) {
    if rec.take(f, "flesh", at, 0.01, 0.6) {
        return;
    }
    let fs = f.fs;
    let len = rng.range(0.4, 0.6);
    let b = f.burst(
        at,
        len,
        Biquad::bandpass(fs, rng.range(420.0, 620.0), 0.8),
        0.04,
        0.2,
    );
    b.grains = 0.75;
    b.wobble = 9.0;
    b.glide = Some((450.0, 800.0, 0.8));
}

/// The edge scraping the membrane: a short thin rasp.
fn scrape(f: &mut Foley, rng: &mut Noise, at: f32) {
    let fs = f.fs;
    let b = f.burst(
        at,
        rng.range(0.12, 0.2),
        Biquad::bandpass(fs, rng.range(3_800.0, 4_800.0), 2.5),
        0.025,
        0.02,
    );
    b.grains = 0.4;
}

/// A heavy flop of rolled leather and fur.
fn flop(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, amp: f32) {
    if rec.take(f, "hide_flop", at, amp * 0.4, 0.5) {
        return;
    }
    let fs = f.fs;
    let b = f.burst(
        at,
        rng.range(0.1, 0.15),
        Biquad::bandpass(fs, rng.range(280.0, 420.0), 0.9),
        amp,
        0.01,
    );
    b.grains = 0.5;
    // The fur brushing on it.
    let b = f.burst(
        at,
        0.25,
        Biquad::highpass(fs, 3_000.0, 0.7),
        amp * 0.25,
        0.1,
    );
    b.grains = 0.8;
}

/// A round of skinning: the three strokes, each with the hide pulled back after it.
fn skin(m: &mut MomentSound, rng: &mut Noise, rec: &mut Rec) -> f32 {
    for (k, cut) in KNIFE_CUTS.into_iter().enumerate() {
        let t = cut + rng.range(-0.04, 0.04);
        slice(&mut m.foley, rng, rec, t);
        let at = t + rng.range(0.3, 0.45);
        peel(&mut m.foley, rng, rec, at);
        if rng.chance(0.4) {
            let at = t + rng.range(0.7, 0.9);
            scrape(&mut m.foley, rng, at);
        }
        // A breath of effort on a stiff one now and then.
        if k == 1 && rng.chance(0.35) {
            breath(&mut m.foley, t + 0.1, 0.5, 900.0, 0.8, 0.02, 0.1);
        }
    }
    // The knees shifting on the ground.
    if rng.chance(0.3) {
        let at = rng.range(0.1, 0.4);
        leaves(&mut m.foley, rng, at, 0.3, 0.02);
    }
    SKIN_ROUND_S
}

/// The hide rolled up, heaved onto the shoulder with a grunt and a slap, up onto the feet.
fn take_hide(m: &mut MomentSound, rng: &mut Noise, rec: &mut Rec, throat: Throat, base: f32) {
    for (k, t) in [0.1, 0.45, 0.8].into_iter().enumerate() {
        let at = t + rng.range(0.0, 0.06);
        flop(&mut m.foley, rng, rec, at, 0.06 + 0.01 * k as f32);
    }
    // The heave ...
    let up = HIDE_UP_S;
    if !rec.take(&mut m.foley, "effort", up - 0.15, 0.025, 0.6) {
        m.voice(
            throat,
            base * 1.1,
            Some(base * 0.9),
            "uh",
            0.3,
            up - 0.15,
            0.03,
            up + 0.1,
            0.08,
            0.25,
        );
    }
    // ... and the slap of it onto the shoulder.
    let fs = m.fs;
    m.foley.strike(
        up,
        0.004,
        0.15,
        modes(fs, 150.0, &[(1.0, 0.04, 1.0), (2.2, 0.025, 0.4)]),
    );
    flop(&mut m.foley, rng, rec, up + 0.01, 0.09);
    // Up onto the feet.
    rustle(&mut m.foley, rng, rec, 1.7, 0.7, 0.03);
    leaves(&mut m.foley, rng, 1.75, 0.35, 0.02);
    m.len = 2.8;
}

/// A round of working a coat off a body: tugs at the cloth, the buttons, the body's weight
/// shifted to pull an arm free of its sleeve.
fn unbutton(m: &mut MomentSound, rng: &mut Noise, rec: &mut Rec) -> f32 {
    let fs = m.fs;
    for (k, t) in [0.3, 1.4, 2.6].into_iter().enumerate() {
        let t = t + rng.range(-0.08, 0.08);
        if !rec.take(&mut m.foley, "cloth", t, 0.02, 0.7) {
            rustle(&mut m.foley, rng, rec, t, 0.5, 0.03);
        }
        // Buttons slipped: little horn or brass ticks.
        for b in 0..2 {
            m.foley.strike(
                t + 0.35 + 0.18 * b as f32 + rng.range(0.0, 0.05),
                0.0006,
                rng.range(0.03, 0.06),
                modes(fs, rng.range(2_400.0, 3_400.0), &[(1.0, 0.012, 1.0)]),
            );
        }
        // The body rolled a little to pull an arm out: its weight on the ground.
        if k == 1 {
            m.foley
                .burst(t + 0.8, 0.2, Biquad::lowpass(fs, 220.0, 0.7), 0.12, 0.04);
            let _ = rec.take(&mut m.foley, "cloth", t + 0.85, 0.025, 0.6);
            breath(&mut m.foley, t + 0.6, 0.5, 900.0, 0.8, 0.02, 0.1);
        }
    }
    SKIN_ROUND_S
}

/// The coat pulled free with a long drag of cloth, shaken out, bundled under the arm.
fn coat_taken(m: &mut MomentSound, rng: &mut Noise, rec: &mut Rec) {
    if !rec.take(&mut m.foley, "cloth", 0.1, 0.03, 0.9) {
        rustle(&mut m.foley, rng, rec, 0.1, 0.8, 0.04);
    }
    let fs = m.fs;
    // Shaken out once: a flap.
    m.foley.whoosh(HIDE_UP_S - 0.2, 0.25, 300.0, 140.0, 0.12);
    let _ = rec.take(&mut m.foley, "cloth", HIDE_UP_S, 0.025, 0.5);
    // A button knocking on the buckle as it is folded.
    m.foley.strike(
        HIDE_UP_S + 0.3,
        0.0006,
        0.05,
        modes(fs, rng.range(1_800.0, 2_600.0), &[(1.0, 0.015, 1.0)]),
    );
    // Up onto the feet.
    rustle(&mut m.foley, rng, rec, 1.7, 0.7, 0.03);
    leaves(&mut m.foley, rng, 1.75, 0.35, 0.02);
    m.len = 2.8;
}

/// A track read: knelt to, the print touched, a sniff and a "hm", up again.
fn study_track(m: &mut MomentSound, rng: &mut Noise, rec: &mut Rec, throat: Throat, base: f32) {
    // Down on the left knee ...
    if !rec.take(&mut m.foley, "kneel", 0.3, 0.02, 0.8) {
        rustle(&mut m.foley, rng, rec, 0.25, 0.5, 0.03);
        leaves(&mut m.foley, rng, 0.55, 0.4, 0.04);
        knee(&mut m.foley, rng, 0.6, 0.12);
    }
    // ... a finger brushing the crumbs of earth in the print ...
    let fs = m.fs;
    let t = TRACK_READ_S;
    for k in 0..3 {
        let b = m.foley.burst(
            t + k as f32 * 0.16,
            0.12,
            Biquad::bandpass(fs, rng.range(2_600.0, 3_600.0), 1.0),
            0.03,
            0.05,
        );
        b.grains = 0.97;
    }
    // ... a sniff at the air ...
    sniff(&mut m.foley, rng, rec, 2.25, 0.05);
    // ... a thoughtful "hm" ...
    m.voice(
        throat,
        base,
        Some(base * 0.88),
        "hm",
        0.25,
        2.75,
        0.06,
        3.15,
        0.12,
        0.3,
    );
    // ... and up.
    rustle(&mut m.foley, rng, rec, 3.75, 0.5, 0.025);
    leaves(&mut m.foley, rng, 3.8, 0.3, 0.02);
    m.len = 4.4;
}

/// The palms rubbed briskly; perhaps blown into, cupped. How long with its pause (s).
fn warm_hands(m: &mut MomentSound, rng: &mut Noise, rec: &mut Rec) -> f32 {
    let fs = m.fs;
    let mut t = 0.0;
    let rub = |m: &mut MomentSound, rng: &mut Noise, rec: &mut Rec, t: f32| -> f32 {
        let n = 5 + (rng.next_u32() % 5) as usize;
        let len = n as f32 * 0.19;
        if rec.take(&mut m.foley, "rub_hands", t, 0.03, len) {
            return len;
        }
        let k = rng.range(0.9, 1.1);
        let mut s = t;
        for i in 0..n {
            let d = rng.range(0.16, 0.21);
            let (a, b) = if i % 2 == 0 {
                (2_400.0, 3_200.0)
            } else {
                (3_100.0, 2_400.0)
            };
            let w = m
                .foley
                .burst(s, d * 0.9, Biquad::bandpass(fs, a * k, 0.6), 0.05, 0.35);
            w.grains = 0.25;
            w.glide = Some((a * k, b * k, 0.6));
            let p = m
                .foley
                .burst(s, d * 0.9, Biquad::bandpass(fs, 700.0, 0.8), 0.015, 0.35);
            p.grains = 0.3;
            s += d;
        }
        s - t
    };
    t += rub(m, rng, rec, t);
    if rng.chance(0.55) {
        // The hands cupped to the mouth and a long warm breath blown into them.
        t += rng.range(0.2, 0.35);
        if !rec.take(&mut m.foley, "blow_hands", t, 0.03, 1.4) {
            breath(&mut m.foley, t, 0.35, 1_300.0, 0.8, 0.02, 0.6);
            let at = t + 0.45;
            let len = rng.range(0.8, 1.1);
            breath(
                &mut m.foley,
                at,
                len,
                rng.range(420.0, 520.0),
                1.4,
                0.07,
                0.12,
            );
            breath(&mut m.foley, at, len, 1_150.0, 2.0, 0.03, 0.12);
        }
        t += 1.6;
        if rng.chance(0.5) {
            t += rub(m, rng, rec, t) + 0.1;
        }
    }
    m.len = t + 0.3;
    t + rng.range(1.8, 4.0)
}

/// One stretch or moment; `look` the body's (sex 0 female .. 1 male, age). How long before the
/// next stretch (s).
pub(crate) fn afield_sound(
    fs: f32,
    what: Afield,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> (MomentSound, f32) {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(200.0, 240.0)
    } else {
        rng.range(105.0, 130.0)
    };
    let male = !high;
    let next = {
        let mut rec = Rec {
            recordings: &mut *recordings,
            wait,
            rng: Noise::new(seed ^ 0x4146_4945),
        };
        match what {
            Afield::Skin => {
                let n = skin(&mut m, &mut rng, &mut rec);
                m.len = n + 0.6;
                n
            }
            Afield::TakeHide => {
                take_hide(&mut m, &mut rng, &mut rec, throat, base);
                m.len
            }
            Afield::StudyTrack => {
                study_track(&mut m, &mut rng, &mut rec, throat, base);
                m.len
            }
            Afield::WarmHands => warm_hands(&mut m, &mut rng, &mut rec),
            Afield::Unbutton => {
                let n = unbutton(&mut m, &mut rng, &mut rec);
                m.len = n + 0.6;
                n
            }
            Afield::CoatTaken => {
                coat_taken(&mut m, &mut rng, &mut rec);
                m.len
            }
            Afield::Shiver(_) | Afield::Yawn => 0.0,
        }
    };
    let next = match what {
        Afield::Shiver(level) => {
            let s = crate::needs::shiver_sound(fs, seed, recordings, wait, level, male);
            m.lay(0.0, 1.0, Box::new(s));
            m.len = 3.0;
            // Oftener the colder: every 9 s or so when chilly, every 3 s when bitter.
            let level = f32::from(level.clamp(2, 5));
            let every = 9.0 - (level - 2.0) * 2.0;
            every * rng.range(0.8, 1.3)
        }
        Afield::Yawn => {
            let s = crate::needs::yawn_sound(fs, seed, recordings, wait, male);
            m.lay(0.0, 1.0, Box::new(s));
            m.len = 4.0;
            m.len
        }
        _ => next,
    };
    m.foley.last(m.len);
    (m, next)
}

/// Those out in the wilds: when each one's next stretch starts, and who is the player.
#[derive(Resource, Default)]
pub struct Afielders {
    next: HashMap<(Entity, u8), f64>,
    /// Bodies the RPG's needs speak for (real s when last told).
    players: HashMap<Entity, f64>,
    /// The stretch each body is in now, to be cut short when the work stops.
    playing: HashMap<(Entity, u8), VoiceId>,
    played: u64,
}

/// What each kind of stretch keys its timer by.
fn slot(what: Afield) -> u8 {
    match what {
        Afield::Skin | Afield::Unbutton => 0,
        Afield::WarmHands => 1,
        Afield::Shiver(_) => 2,
        _ => 3,
    }
}

/// Where a sound of `what` is, for a body standing at `t`.
fn place(t: &GlobalTransform, what: Afield) -> DVec3 {
    let mut ahead = t.forward().as_dvec3();
    ahead.y = 0.0;
    let ahead = ahead.normalize_or_zero();
    let reach = match what {
        // The kill before the knees, the hands held out to the fire.
        Afield::Skin | Afield::Unbutton => 0.45,
        Afield::WarmHands => 0.35,
        Afield::StudyTrack => 0.4,
        _ => 0.0,
    };
    t.translation() + ahead * reach + DVec3::Y * what.height()
}

/// The wilds heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn afield_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    mut stories: MessageReader<StoryEvent>,
    bodies: Query<(Entity, &GlobalTransform, &AnimationParams)>,
    people: Query<(Entity, &GlobalTransform), With<Appearance>>,
    looks: Looks,
    mut state: ResMut<Afielders>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    for s in stories.read() {
        if s.kind == "need"
            && let Some(who) = s.actor
        {
            st.players.insert(who, now);
        }
    }
    st.players.retain(|_, t| now - *t < PLAYER_HELD_S);
    let player = |e: Entity| st.players.contains_key(&e);
    // Knelt at a person lying there (within [`PERSON_KNELT_AT_M`] of the hands), not a kill.
    let at_a_person = |who: Entity, p: DVec3| {
        people.iter().any(|(e, t)| {
            e != who && (t.translation() - p).with_y(0.0).length() < PERSON_KNELT_AT_M
        })
    };
    let as_knelt = |who: Entity, t: &GlobalTransform, what: Afield| {
        let p = place(t, Afield::Skin);
        if matches!(what, Afield::Skin | Afield::TakeHide) && at_a_person(who, p) {
            what.at_a_person()
        } else {
            what
        }
    };
    // What is heard: where, what, the body, whether a stretch (timed) and its delay.
    let mut moments: Vec<(DVec3, Afield, Entity, bool, f32)> = Vec::new();
    for t in triggers.read() {
        let (what, delay) = match t.name.as_str() {
            "take_hide" => (Afield::TakeHide, 0.0),
            "study_track" => (Afield::StudyTrack, 0.0),
            "yawn" if !player(t.entity) => (Afield::Yawn, YAWN_DELAY_S),
            _ => continue,
        };
        if let Ok((e, at, _)) = bodies.get(t.entity) {
            let what = as_knelt(e, at, what);
            moments.push((place(at, what), what, e, false, delay));
            // The skinning is over once the hide is taken up.
            if matches!(what, Afield::TakeHide | Afield::CoatTaken) {
                st.next.remove(&(e, slot(Afield::Skin)));
            }
        }
    }
    let mut live: HashSet<(Entity, u8)> = HashSet::new();
    for (e, t, p) in bodies.iter() {
        let chill = p.get("chill");
        let doing = [
            (p.get("skin") > 0.5).then_some(Afield::Skin),
            (p.get("warm_hands") > 0.5).then_some(Afield::WarmHands),
            (chill >= CHILL_HEARD && !player(e))
                .then(|| Afield::Shiver(2 + (chill.clamp(0.0, 1.0) * 3.0).round() as u8)),
        ];
        for what in doing.into_iter().flatten() {
            let key = (e, slot(what));
            live.insert(key);
            let first = match what {
                // The knife's first stroke is the round's; the hands go out before they rub.
                Afield::Skin => 0.0,
                Afield::WarmHands => 0.6,
                _ => 0.3 + (e.to_bits() % 7) as f64 * 0.4,
            };
            let next = st.next.entry(key).or_insert(now + first);
            if now < *next {
                continue;
            }
            // Until its length is known, below.
            *next = now + 3.0;
            let what = as_knelt(e, t, what);
            moments.push((place(t, what), what, e, true, 0.0));
        }
    }
    st.next.retain(|k, _| live.contains(k));
    // A stretch of skinning or rubbing stops with the work (the shivers die away by themselves).
    st.playing.retain(|k, id| {
        let on = live.contains(k);
        if !on {
            audio.stop(*id, 0.2);
        }
        on
    });
    if !audio.is_running() || !settings.afield {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    // The nearest few stretches; the moments always.
    let near = |m: &(DVec3, Afield, Entity, bool, f32)| m.0.distance(ears);
    moments.sort_by(|a, b| {
        (a.3, near(a))
            .partial_cmp(&(b.3, near(b)))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut stretches = 0;
    for (p, what, e, timed, delay) in moments {
        if p.distance(ears) > f64::from(what.reach()) {
            continue;
        }
        if timed {
            stretches += 1;
            if stretches > MOST_AT_ONCE {
                continue;
            }
        }
        st.played += 1;
        let seed = 0x4146_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let look = look_of(&looks, e);
        let (m, next) = afield_sound(fs, what, seed, look, &mut recordings, wait);
        if timed && let Some(n) = st.next.get_mut(&(e, slot(what))) {
            *n = now + f64::from(next);
        }
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(p)
                .range(1.2, what.reach())
                .delay(delay)
                .follow(e)
                .gain_db(what.gain_db())
                .reverb(0.15)
                .outdoors(),
        );
        if timed && !id.is_none() && !matches!(what, Afield::Shiver(_)) {
            st.playing.insert((e, slot(what)), id);
        }
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.07,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    #[test]
    fn every_moment_afield_is_heard_ends_and_none_clip() {
        let mut rec = Recordings::default();
        for what in Afield::ALL {
            for (seed, look) in [(3, None), (8, Some((0.0, 0.4))), (21, Some((1.0, 0.7)))] {
                let (mut m, next) = afield_sound(FS, what, seed, look, &mut rec, false);
                assert!(next > 0.5 && next < 12.0, "{what:?} {next}");
                let mut buf = vec![0.0f32; (8.0 * FS) as usize];
                let n = m.fill(&mut buf);
                assert!(n < buf.len(), "{what:?} never ends");
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(peak > 0.003 && peak < 0.99, "{what:?} {peak}");
            }
        }
    }

    #[test]
    fn the_bitter_cold_shivers_oftener_than_a_chill() {
        let mut rec = Recordings::default();
        let mut every = |level| {
            (0..8)
                .map(|s| afield_sound(FS, Afield::Shiver(level), s, None, &mut rec, false).1)
                .sum::<f32>()
        };
        assert!(every(5) < every(2) * 0.6);
    }

    #[test]
    fn the_kill_is_heard_low_before_the_knees_and_a_yawn_at_the_head() {
        let t = GlobalTransform::from(Transform::from_translation(DVec3::new(1.0, 0.0, 2.0)));
        assert!(place(&t, Afield::Yawn).y > place(&t, Afield::Skin).y + 1.0);
        assert!(place(&t, Afield::Skin).distance(t.translation()) > 0.4);
    }
}
