//! Small moments the story tells that had no sound of their own:
//!
//! * **A letter opened** (story `letter_opened`, the reader the actor): the wax seal cracked,
//!   the folded sheet opened out with a crackle of paper, and a little shake to flatten it.
//! * **A book read** (story `read`): the cover opened with a soft thump of its boards and a
//!   page or two turned.
//! * **A horse bought** (story `horse_bought`, the buyer the actor): the price counted out in
//!   coin, the horse led up blowing a snort through its nose, and its halter's rings clinking
//!   as the rope is handed over.
//! * **Food gone off** (story `spoiled`, the one carrying it the actor): a wary sniff and a
//!   wordless "eugh" of disgust, a woman's or a man's.
//! * **A loaded die noticed** (story `dice_noticed`, the one who saw it the actor and the
//!   cheat the target): a flat hand slapped down on the table and the cheat's bench scraped
//!   back.
//! * **Loaded dice told** (story `dice_loaded`, when the stake is paid): those round the
//!   table grumbling, if there are a few.
//! * **Searched in vain** (story `searched`, the searcher the actor: an errand that found
//!   nothing): a "tch" and a long breath out.
//!
//! * **A bargain struck** (story `haggled`, the haggler the actor and the merchant the target):
//!   hands clasped on the deal with a smack, and the merchant's grudging "hmph" when it gave a
//!   good deal away.
//! * **A pelt judged** (story `graded`, the skinner the actor, `place` its grade): the hide
//!   shaken out and held up; a fine one gets an approving "mm", a masterwork a low whistle.
//!
//! The rest of these moments (the spoken lines, the coins of a paid stake, the screens) are
//! others'.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{Appearance, StoryEvent};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Recorded takes: `wax_seal`, `letter_unfold`, `disgust_m`, `disgust_f`, `horse_snort` (and
/// others' `hmph` and `hide_flop`).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/trifles.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/trifles.json: {e}");
                Vec::new()
            })
    })
}

/// Recorded takes for moments first made from scratch: `handshake`, `whistle_impressed`,
/// `hum_approve_m` (a man's approving "mm-hm"), `wood_floats` (net floats clacking) and
/// `wet_net` (a soaked net slapped down).
pub fn moment_takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/moments.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/moments.json: {e}");
                Vec::new()
            })
    })
}

/// One body's same moment is heard at most once in this long (s): `spoiled` for a pack of
/// food, `searched` for one errand.
const SAME_EVERY_S: f64 = 20.0;
/// Those round a dice table within this grumble at loaded dice (m).
const TABLE_M: f64 = 6.0;

/// A small moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trifle {
    Letter,
    Read,
    HorseBought,
    Spoiled,
    DiceNoticed,
    DiceLoaded,
    Searched,
    Haggled,
    Graded(Grade),
}

/// A pelt's grade (the RPG's `graded` story's `place`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
    Common,
    Fine,
    Masterwork,
}

impl Grade {
    pub fn of(place: &str) -> Grade {
        match place {
            "masterwork" => Grade::Masterwork,
            "fine" => Grade::Fine,
            _ => Grade::Common,
        }
    }
}

/// A haggle that saved at least this many chits off the asking price gets the merchant's
/// grudging "hmph".
const HMPH_SAVED: f64 = 3.0;

impl Trifle {
    /// Every one, for tests and tools.
    pub const ALL: [Trifle; 11] = [
        Trifle::Letter,
        Trifle::Read,
        Trifle::HorseBought,
        Trifle::Spoiled,
        Trifle::DiceNoticed,
        Trifle::DiceLoaded,
        Trifle::Searched,
        Trifle::Haggled,
        Trifle::Graded(Grade::Common),
        Trifle::Graded(Grade::Fine),
        Trifle::Graded(Grade::Masterwork),
    ];

    /// The story word it is heard on.
    pub fn of_story(kind: &str) -> Option<Trifle> {
        Some(match kind {
            "letter_opened" => Trifle::Letter,
            "read" => Trifle::Read,
            "horse_bought" => Trifle::HorseBought,
            "spoiled" => Trifle::Spoiled,
            "dice_noticed" => Trifle::DiceNoticed,
            "dice_loaded" => Trifle::DiceLoaded,
            "searched" => Trifle::Searched,
            "haggled" => Trifle::Haggled,
            "graded" => Trifle::Graded(Grade::Common),
            _ => return None,
        })
    }

    fn cue(self) -> &'static str {
        match self {
            Trifle::Letter => "trifles.letter",
            Trifle::Read => "trifles.read",
            Trifle::HorseBought => "trifles.horse_bought",
            Trifle::Spoiled => "trifles.spoiled",
            Trifle::DiceNoticed => "trifles.dice_noticed",
            Trifle::DiceLoaded => "trifles.dice_loaded",
            Trifle::Searched => "trifles.searched",
            Trifle::Haggled => "trifles.haggled",
            Trifle::Graded(_) => "trifles.graded",
        }
    }

    /// Heard within this, m.
    pub fn reach(self) -> f32 {
        match self {
            Trifle::HorseBought => 18.0,
            Trifle::DiceNoticed | Trifle::DiceLoaded => 16.0,
            Trifle::Searched => 10.0,
            _ => 12.0,
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Trifle::Letter | Trifle::Read => 5.0,
            Trifle::DiceLoaded => 2.0,
            _ => 4.0,
        }
    }

    /// Where on the body (m above its feet).
    fn height(self) -> f64 {
        match self {
            Trifle::Letter
            | Trifle::Read
            | Trifle::DiceNoticed
            | Trifle::DiceLoaded
            | Trifle::Haggled => 1.0,
            Trifle::Graded(_) => 1.2,
            Trifle::HorseBought => 1.3,
            _ => 1.6,
        }
    }
}

/// Paper crackled: `n` small crisp ticks over `len` s.
fn crackle(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, amp: f32) {
    let fs = f.fs;
    let b = f.burst(
        at,
        len,
        Biquad::bandpass(fs, rng.range(3_000.0, 4_200.0), 0.7),
        amp,
        0.05,
    );
    b.grains = 0.85;
    b.wobble = 3.0;
}

/// A flat hand slapped down on a table.
fn slap(f: &mut Foley, rng: &mut Noise, at: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.002,
        0.35,
        modes(
            fs,
            rng.range(180.0, 240.0),
            &[(1.0, 0.08, 1.0), (2.3, 0.04, 0.4), (3.9, 0.02, 0.2)],
        ),
    );
    let b = f.burst(at, 0.05, Biquad::bandpass(fs, 1_600.0, 0.8), 0.15, 0.002);
    b.grains = 0.6;
}

/// One moment; `look` the one it comes from (sex 0 female .. 1 male, age), `many` the people
/// near.
pub(crate) fn trifle_sound(
    fs: f32,
    what: Trifle,
    seed: u64,
    look: Option<(f32, f32)>,
    many: usize,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(200.0, 240.0)
    } else {
        rng.range(100.0, 125.0)
    };
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5452_4946),
    };
    m.len = match what {
        Trifle::Letter => {
            let f = &mut m.foley;
            if !rec.take(f, "wax_seal", 0.0, 0.015, 0.35) {
                f.strike(
                    0.0,
                    0.0003,
                    0.08,
                    modes(fs, rng.range(2_400.0, 3_000.0), &[(1.0, 0.01, 1.0)]),
                );
            }
            if !rec.take(f, "letter_unfold", 0.35, 0.018, 1.6) {
                crackle(f, &mut rng, 0.35, 0.6, 0.03);
                crackle(f, &mut rng, 1.05, 0.5, 0.025);
            }
            // The sheet given a flick to flatten it.
            crackle(f, &mut rng, 2.1, 0.12, 0.03);
            2.6
        }
        Trifle::Read => {
            let f = &mut m.foley;
            if !rec.take(f, "book", 0.0, 0.03, 0.8) {
                f.strike(
                    0.0,
                    0.004,
                    0.12,
                    modes(fs, rng.range(140.0, 180.0), &[(1.0, 0.05, 1.0)]),
                );
            }
            for at in [1.1, 2.5] {
                if !rec.take(f, "page", at, 0.02, 0.8) {
                    crackle(f, &mut rng, at, 0.35, 0.02);
                }
            }
            3.4
        }
        Trifle::HorseBought => {
            let f = &mut m.foley;
            for at in [0.0, 0.55] {
                if !rec.take(f, "coins", at, 0.04, 0.6) {
                    for k in 0..3 {
                        f.strike(
                            at + k as f32 * 0.07,
                            0.0002,
                            0.05,
                            modes(fs, rng.range(3_500.0, 4_800.0), &[(1.0, 0.15, 1.0)]),
                        );
                    }
                }
            }
            if !rec.take(f, "horse_snort", 1.5, 0.04, 1.4) {
                let b = f.burst(1.5, 0.5, Biquad::bandpass(fs, 700.0, 0.6), 0.08, 0.02);
                b.wobble = 30.0;
            }
            if !rec.take(f, "tack_jingle", 2.7, 0.03, 0.7) {
                for k in 0..3 {
                    f.strike(
                        2.7 + k as f32 * 0.09,
                        0.0002,
                        0.04,
                        modes(fs, rng.range(2_200.0, 2_900.0), &[(1.0, 0.2, 1.0)]),
                    );
                }
            }
            3.6
        }
        Trifle::Spoiled => {
            if !rec.take(&mut m.foley, "sniff", 0.0, 0.03, 0.6) {
                let b = m
                    .foley
                    .burst(0.0, 0.3, Biquad::bandpass(fs, 2_200.0, 1.0), 0.03, 0.1);
                b.glide = Some((1_800.0, 2_600.0, 1.0));
            }
            let species = if high { "disgust_f" } else { "disgust_m" };
            if !rec.take(&mut m.foley, species, 0.6, 0.035, 1.0) {
                m.voice(
                    throat,
                    base * 1.05,
                    Some(base * 0.8),
                    "uh",
                    0.4,
                    0.6,
                    0.03,
                    1.1,
                    0.15,
                    0.6,
                );
            }
            1.8
        }
        Trifle::DiceNoticed => {
            if !rec.take(&mut m.foley, "table_slap", 0.0, 0.035, 0.5) {
                slap(&mut m.foley, &mut rng, 0.0);
            }
            if !rec.take(&mut m.foley, "bench_scrape", 0.35, 0.04, 0.8) {
                let b = m
                    .foley
                    .burst(0.35, 0.4, Biquad::bandpass(fs, 600.0, 1.5), 0.05, 0.03);
                b.grains = 0.7;
                b.glide = Some((500.0, 750.0, 1.5));
            }
            1.4
        }
        Trifle::DiceLoaded => {
            let rms = (0.012 + 0.004 * many as f32).min(0.035);
            if !rec.take(&mut m.foley, "crowd_grumble", 0.2, rms, 3.0) {
                let b = m
                    .foley
                    .burst(0.2, 2.5, Biquad::bandpass(fs, 350.0, 0.8), 0.03, 0.6);
                b.wobble = 3.0;
            }
            3.4
        }
        Trifle::Haggled => {
            // Palms clasped on it: a fleshy smack and a firm shake.
            let f = &mut m.foley;
            if !rec.take(f, "handshake", 0.0, 0.025, 0.9) {
                f.burst(0.0, 0.03, Biquad::bandpass(fs, 1_300.0, 0.7), 0.3, 0.002);
                f.strike(
                    0.0,
                    0.003,
                    0.12,
                    modes(
                        fs,
                        rng.range(150.0, 200.0),
                        &[(1.0, 0.05, 1.0), (2.4, 0.02, 0.3)],
                    ),
                );
                let b = f.burst(0.08, 0.45, Biquad::bandpass(fs, 2_400.0, 0.8), 0.012, 0.2);
                b.grains = 0.5;
                b.wobble = 4.0;
            }
            // `many` here: 1 when the merchant gave a good deal away.
            if many > 0 {
                if !rec.take(&mut m.foley, "hmph", 0.75, 0.03, 0.7) {
                    m.voice(
                        throat,
                        base,
                        Some(base * 0.85),
                        "hm",
                        0.35,
                        0.75,
                        0.02,
                        0.3,
                        0.1,
                        0.6,
                    );
                }
                1.6
            } else {
                0.9
            }
        }
        Trifle::Graded(grade) => {
            // The hide shaken out and held up to the light.
            if !rec.take(&mut m.foley, "hide_flop", 0.0, 0.03, 0.8) {
                let b = m
                    .foley
                    .burst(0.0, 0.25, Biquad::bandpass(fs, 500.0, 0.6), 0.08, 0.05);
                b.grains = 0.4;
            }
            let shake = m
                .foley
                .burst(0.55, 0.3, Biquad::bandpass(fs, 900.0, 0.7), 0.04, 0.1);
            shake.wobble = 9.0;
            match grade {
                Grade::Common => 1.2,
                Grade::Fine => {
                    // An approving "mm-hm" (a recorded man's, else made, rising).
                    if high || !rec.take(&mut m.foley, "hum_approve_m", 1.1, 0.02, 1.6) {
                        m.voice(
                            throat,
                            base * 0.95,
                            Some(base * 1.2),
                            "mm",
                            0.35,
                            1.1,
                            0.04,
                            1.5,
                            0.15,
                            1.5,
                        );
                    }
                    1.9
                }
                Grade::Masterwork => {
                    // A low whistle: up, then a long fall.
                    if !rec.take(&mut m.foley, "whistle_impressed", 1.1, 0.04, 1.0) {
                        let up =
                            m.foley
                                .burst(1.1, 0.22, Biquad::bandpass(fs, 1_000.0, 30.0), 1.6, 0.5);
                        up.glide = Some((900.0, 1_500.0, 30.0));
                        let down = m.foley.burst(
                            1.32,
                            0.55,
                            Biquad::bandpass(fs, 1_400.0, 30.0),
                            1.6,
                            0.1,
                        );
                        down.glide = Some((1_450.0, 820.0, 30.0));
                    }
                    2.2
                }
            }
        }
        Trifle::Searched => {
            if !rec.take(&mut m.foley, "tut", 0.0, 0.02, 0.6) {
                m.foley.strike(
                    0.0,
                    0.0004,
                    0.05,
                    modes(fs, rng.range(2_800.0, 3_600.0), &[(1.0, 0.006, 1.0)]),
                );
            }
            if !rec.take(&mut m.foley, "exhale", 0.5, 0.03, 1.2) {
                let b = m
                    .foley
                    .burst(0.5, 0.9, Biquad::bandpass(fs, 900.0, 0.7), 0.04, 0.2);
                b.glide = Some((1_000.0, 700.0, 0.7));
            }
            1.9
        }
    };
    m.foley.last(m.len);
    m
}

/// What has been heard, so one pack's spoiling or one errand isn't heard over and over.
#[derive(Resource, Default)]
pub struct Trifles {
    heard: HashMap<(Entity, &'static str), f64>,
    played: u64,
}

/// The small moments, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn trifle_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    people: Query<(Entity, &GlobalTransform), With<Appearance>>,
    looks: Looks,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Trifles>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.trifles {
        stories.clear();
        return;
    }
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    st.heard.retain(|_, t| now - *t < SAME_EVERY_S);
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let ears = audio.listener_position();
    for ev in stories.read() {
        let Some(mut what) = Trifle::of_story(&ev.kind) else {
            continue;
        };
        if let Trifle::Graded(_) = what {
            what = Trifle::Graded(Grade::of(&ev.place));
        }
        let Some(who) = ev.actor else {
            continue;
        };
        if matches!(what, Trifle::Spoiled | Trifle::Searched) {
            let key = (who, what.cue());
            if st.heard.contains_key(&key) {
                continue;
            }
            st.heard.insert(key, now);
        }
        let Ok(t) = places.get(who) else {
            continue;
        };
        let at = t.translation();
        if at.distance(ears) > f64::from(what.reach()) {
            continue;
        }
        let many = people
            .iter()
            .filter(|(e, t)| {
                Some(*e) != ev.actor
                    && Some(*e) != ev.target
                    && t.translation().distance(at) < TABLE_M
            })
            .count();
        if what == Trifle::DiceLoaded && many < 2 {
            continue;
        }
        st.played += 1;
        let seed = 0x5452_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        // A bargain's "hmph" is the merchant's.
        let (look, many) = match what {
            Trifle::Haggled => (
                look_of(&looks, ev.target.unwrap_or(who)),
                usize::from(ev.amount >= HMPH_SAVED),
            ),
            _ => (look_of(&looks, who), many),
        };
        let sound = trifle_sound(fs, what, seed, look, many, &mut recordings, wait);
        let p = at + DVec3::Y * what.height();
        let id = audio.play_boxed(
            Box::new(sound),
            PlayOptions::at(p)
                .range(1.2, what.reach())
                .follow(who)
                .gain_db(what.gain_db())
                .reverb(0.2),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.1,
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
    fn the_moment_takes_load_with_every_species() {
        let files = moment_takes();
        for species in [
            "handshake",
            "whistle_impressed",
            "hum_approve_m",
            "wood_floats",
            "wet_net",
        ] {
            assert!(
                files
                    .iter()
                    .any(|t| t.species == species && !t.cuts.is_empty()),
                "{species}"
            );
        }
    }

    #[test]
    fn every_small_moment_sounds_and_ends() {
        let mut rec = Recordings::default();
        for what in Trifle::ALL {
            for (seed, look, many) in [
                (3, None, 0),
                (8, Some((0.0, 0.4)), 3),
                (21, Some((1.0, 0.7)), 6),
            ] {
                let mut m = trifle_sound(FS, what, seed, look, many, &mut rec, false);
                let mut buf = vec![0.0f32; (8.0 * FS) as usize];
                let n = m.fill(&mut buf);
                assert!(n < buf.len(), "{what:?} never ends");
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(peak > 0.003 && peak < 0.99, "{what:?} {peak}");
            }
        }
    }

    #[test]
    fn the_story_words_are_these() {
        assert_eq!(Trifle::of_story("letter_opened"), Some(Trifle::Letter));
        assert_eq!(Trifle::of_story("dice_noticed"), Some(Trifle::DiceNoticed));
        assert_eq!(Trifle::of_story("gear_worn"), None);
        assert_eq!(Trifle::of_story("haggled"), Some(Trifle::Haggled));
        assert_eq!(Grade::of("masterwork"), Grade::Masterwork);
        assert_eq!(Grade::of("fine"), Grade::Fine);
        assert_eq!(Grade::of(""), Grade::Common);
    }
}
