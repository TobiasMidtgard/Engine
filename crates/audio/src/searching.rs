//! Guards searching after a noise (Animation's `build/humanoid/search.rs`, the RPG's
//! `searches.rs`): the overlays were silent. Each is heard from the searcher, timed to its
//! clip:
//!
//! * **Listening** (`listen`, [`LISTEN_S`]): the hand cupped to the ear brushing the hood, a
//!   breath drawn in and held, and let out once nothing comes ([`LISTENED_AT`]). Heard only
//!   close ([`LISTEN_M`]).
//! * **Looking all round** (`look_round`, [`LOOK_ROUND_S`]): the boots grinding as the body
//!   winds round to the left, the coat and gear swinging; held; swept round to the right;
//!   and back.
//! * **Peeking round a corner** (`peek_left`, `peek_right`, [`PEEK_S`]): a palm laid flat on
//!   the wall, a step out, the shoulder brushing along it as the head goes round
//!   ([`PEEKED_AT`]), and back.
//! * **Looking under a cot** (`check_under`, [`CHECK_UNDER_S`]): down on the knees with a
//!   grunt, the knees knocking on the boards and the gear clinking, the hands flat on the
//!   floor, a sniff as the head goes down ([`LOOKED_UNDER_AT`]), and up again with an effort.
//! * **Prodding the hay** (`prod`, [`PROD_S`]): a step in, and a fist (or what it holds)
//!   driven down into the heap twice ([`PRODS`]) with a grunt, the straw crunching.
//! * **Giving it up** (`give_up_search`, [`GIVE_UP_S`]): a shrug in the coat, a breath puffed
//!   out through the lips, a shake of the head and a wave of the hand. (The words "must have
//!   been the wind" are NPC AI's barks.)
//!
//! A carried torch's versions (`..._torch`) sound the same. Heard within [`SEARCH_M`].

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationTrigger;

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::modes;
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Animation's clips (`build/humanoid/search.rs`), s, and the moments in them.
pub const LISTEN_S: f32 = 2.6;
pub const LISTENED_AT: f32 = 1.3;
pub const LOOK_ROUND_S: f32 = 4.2;
/// Wound round to the left over this, s; swept to the right; back.
const ROUND_LEFT: (f32, f32) = (0.25, 0.9);
const ROUND_RIGHT: (f32, f32) = (1.55, 2.45);
const ROUND_BACK: (f32, f32) = (3.15, 3.9);
pub const PEEK_S: f32 = 3.2;
pub const PEEKED_AT: f32 = 1.3;
pub const CHECK_UNDER_S: f32 = 4.6;
/// Down on the knees by this, s; the hands on the floor; looking under; the hands up; up.
const KNEES_DOWN_AT: f32 = 0.85;
const HANDS_DOWN_AT: f32 = 1.5;
pub const LOOKED_UNDER_AT: f32 = 2.3;
const HANDS_UP_AT: f32 = 3.1;
const KNEES_UP_AT: f32 = 3.6;
pub const PROD_S: f32 = 3.0;
pub const PRODS: [f32; 2] = [1.0, 1.9];
const PROD_STEP_AT: f32 = 0.6;
pub const GIVE_UP_S: f32 = 2.8;
const _: () = assert!(LISTENED_AT < LISTEN_S && ROUND_BACK.1 < LOOK_ROUND_S);
const _: () = assert!(ROUND_LEFT.1 < ROUND_RIGHT.0 && ROUND_RIGHT.1 < ROUND_BACK.0);
const _: () = assert!(PEEKED_AT < PEEK_S && KNEES_DOWN_AT < HANDS_DOWN_AT);
const _: () = assert!(HANDS_DOWN_AT < LOOKED_UNDER_AT && LOOKED_UNDER_AT < HANDS_UP_AT);
const _: () = assert!(HANDS_UP_AT < KNEES_UP_AT && KNEES_UP_AT < CHECK_UNDER_S);
const _: () = assert!(PROD_STEP_AT < PRODS[0] && PRODS[0] < PRODS[1] && PRODS[1] < PROD_S);

/// Heard within this, m; listening only within [`LISTEN_M`].
pub const SEARCH_M: f32 = 22.0;
pub const LISTEN_M: f32 = 9.0;

const CLOTH_RMS: f32 = 0.014;

/// What is heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Search {
    Listen,
    LookRound,
    Peek,
    CheckUnder,
    Prod,
    GiveUp,
}

impl Search {
    /// The search a trigger names (its torch version too).
    pub fn of(trigger: &str) -> Option<Search> {
        Some(match trigger.strip_suffix("_torch").unwrap_or(trigger) {
            "listen" => Search::Listen,
            "look_round" => Search::LookRound,
            "peek_left" | "peek_right" => Search::Peek,
            "check_under" => Search::CheckUnder,
            "prod" => Search::Prod,
            "give_up_search" => Search::GiveUp,
            _ => return None,
        })
    }

    pub fn cue(self) -> &'static str {
        match self {
            Search::Listen => "search.listen",
            Search::LookRound => "search.look_round",
            Search::Peek => "search.peek",
            Search::CheckUnder => "search.check_under",
            Search::Prod => "search.prod",
            Search::GiveUp => "search.give_up",
        }
    }

    fn reach(self) -> f32 {
        if self == Search::Listen {
            LISTEN_M
        } else {
            SEARCH_M
        }
    }

    /// Where on the body, m above the feet.
    fn height(self) -> f64 {
        match self {
            Search::CheckUnder => 0.4,
            Search::Prod => 0.8,
            _ => 1.3,
        }
    }
}

/// A boot turning or stepping: a dull scuff and grit.
fn boot(m: &mut MomentSound, rec: &mut Rec, rng: &mut Noise, at: f32, len: f32, amp: f32) {
    let fs = m.fs;
    m.foley.burst(
        at,
        0.05,
        Biquad::lowpass(fs, rng.range(450.0, 700.0), 0.8),
        0.1 * amp,
        0.1,
    );
    if !rec.take(&mut m.foley, "grit", at + 0.01, 0.006 * amp, len) {
        let g = m.foley.burst(
            at,
            len,
            Biquad::bandpass(fs, rng.range(1_800.0, 2_800.0), 0.7),
            0.03 * amp,
            0.3,
        );
        g.grains = 0.7;
    }
}

/// Gear on the belt clinking: a buckle, a scabbard's chape, a few links.
fn gear(m: &mut MomentSound, rng: &mut Noise, at: f32, n: usize, amp: f32) {
    let fs = m.fs;
    for i in 0..n {
        m.foley.strike(
            at + i as f32 * rng.range(0.03, 0.07),
            0.0006,
            0.06 * amp * rng.range(0.6, 1.0),
            modes(
                fs,
                rng.range(2_400.0, 3_600.0),
                &[(1.0, 0.04, 1.0), (2.7, 0.025, 0.4)],
            ),
        );
    }
}

/// A breath through the nose or lips: noise round `hz`, from `at` for `len`.
fn breath(m: &mut MomentSound, at: f32, len: f32, hz: f32, amp: f32) {
    let fs = m.fs;
    let b = m
        .foley
        .burst(at, len, Biquad::bandpass(fs, hz, 1.0), amp, len * 0.4);
    b.grains = 0.04;
}

/// One search moment heard, and how long it lasts, s.
pub(crate) fn search_sound(
    fs: f32,
    what: Search,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> (MomentSound, f32) {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5345_4152),
    };
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(190.0, 230.0)
    } else {
        rng.range(95.0, 120.0)
    };
    let len = match what {
        Search::Listen => {
            // The hand coming up to the ear, against the hood; a breath drawn in and held.
            rec.take(&mut m.foley, "cloth", 0.2, CLOTH_RMS * 0.6, 0.3);
            breath(&mut m, 0.35, 0.3, 1_400.0, 0.02);
            // Nothing: let out slow.
            breath(&mut m, LISTENED_AT + 0.9, 0.55, 900.0, 0.022);
            rec.take(&mut m.foley, "cloth", LISTEN_S - 0.4, CLOTH_RMS * 0.4, 0.25);
            LISTEN_S
        }
        Search::LookRound => {
            for (k, (from, to)) in [ROUND_LEFT, ROUND_RIGHT, ROUND_BACK]
                .into_iter()
                .enumerate()
            {
                let span = to - from;
                // The boots grinding round on the ground, the coat and gear swinging.
                boot(&mut m, &mut rec, &mut rng, from + 0.05, span * 0.6, 0.8);
                if k == 1 {
                    boot(
                        &mut m,
                        &mut rec,
                        &mut rng,
                        from + span * 0.55,
                        span * 0.4,
                        0.6,
                    );
                }
                if !rec.take(&mut m.foley, "cloth", from, CLOTH_RMS, span) {
                    m.foley.whoosh(from, span, 300.0, 700.0, 0.04);
                }
                gear(&mut m, &mut rng, from + span * 0.7, 2, 0.8);
            }
            LOOK_ROUND_S
        }
        Search::Peek => {
            // A palm laid flat on the wall.
            m.foley.burst(
                0.35,
                0.04,
                Biquad::bandpass(fs, rng.range(500.0, 800.0), 0.9),
                0.1,
                0.05,
            );
            rec.take(&mut m.foley, "cloth", 0.5, CLOTH_RMS * 0.6, 0.25);
            // A step out, and the shoulder brushing along the wall as the head goes round.
            boot(&mut m, &mut rec, &mut rng, 0.8, 0.08, 0.8);
            let s = m.foley.burst(
                0.9,
                0.45,
                Biquad::bandpass(fs, rng.range(1_300.0, 1_900.0), 0.7),
                0.025,
                0.35,
            );
            s.grains = 0.6;
            breath(&mut m, PEEKED_AT - 0.15, 0.2, 1_500.0, 0.012);
            // Back.
            rec.take(&mut m.foley, "cloth", 2.3, CLOTH_RMS * 0.6, 0.3);
            boot(&mut m, &mut rec, &mut rng, 2.5, 0.08, 0.7);
            PEEK_S
        }
        Search::CheckUnder => {
            // Down on the knees with a grunt, the knees knocking on the boards, the gear.
            m.voice(
                throat,
                base,
                Some(base * 0.85),
                "uh",
                0.3,
                KNEES_DOWN_AT - 0.3,
                0.05,
                KNEES_DOWN_AT - 0.05,
                0.12,
                0.4,
            );
            rec.take(&mut m.foley, "cloth", KNEES_DOWN_AT - 0.35, CLOTH_RMS, 0.4);
            for (k, at) in [KNEES_DOWN_AT, KNEES_DOWN_AT + 0.16]
                .into_iter()
                .enumerate()
            {
                if !rec.take(&mut m.foley, "kneel", at, 0.016, 0.3) {
                    m.foley.strike(
                        at,
                        0.006,
                        0.3,
                        modes(
                            fs,
                            rng.range(150.0, 230.0),
                            &[(1.0, 0.05, 1.0), (2.6, 0.03, 0.4)],
                        ),
                    );
                }
                if k == 0 {
                    gear(&mut m, &mut rng, at + 0.02, 3, 1.0);
                }
            }
            // The hands flat on the floor.
            for at in [HANDS_DOWN_AT, HANDS_DOWN_AT + 0.09] {
                m.foley.burst(
                    at,
                    0.035,
                    Biquad::bandpass(fs, rng.range(600.0, 900.0), 0.9),
                    0.09,
                    0.05,
                );
            }
            // The head down to look under: a sniff.
            breath(&mut m, LOOKED_UNDER_AT - 0.1, 0.18, 2_200.0, 0.016);
            // The hands up, and up off the knees with an effort.
            rec.take(&mut m.foley, "cloth", HANDS_UP_AT, CLOTH_RMS * 0.7, 0.3);
            m.voice(
                throat,
                base * 1.05,
                Some(base * 0.9),
                "uh",
                0.35,
                KNEES_UP_AT + 0.05,
                0.05,
                KNEES_UP_AT + 0.35,
                0.15,
                0.45,
            );
            gear(&mut m, &mut rng, KNEES_UP_AT + 0.2, 2, 0.8);
            boot(&mut m, &mut rec, &mut rng, KNEES_UP_AT + 0.35, 0.08, 0.8);
            CHECK_UNDER_S
        }
        Search::Prod => {
            boot(&mut m, &mut rec, &mut rng, PROD_STEP_AT, 0.08, 0.9);
            for (k, at) in PRODS.into_iter().enumerate() {
                // The fist driven down into the heap, with a grunt; the straw crunching.
                m.voice(
                    throat,
                    base * 1.1,
                    Some(base * 0.95),
                    "uh",
                    0.3 + 0.05 * k as f32,
                    at - 0.06,
                    0.02,
                    at + 0.08,
                    0.08,
                    0.4,
                );
                m.foley.whoosh(at - 0.15, 0.15, 400.0, 1_000.0, 0.04);
                if !rec.take(&mut m.foley, "hay", at, 0.035, 0.5)
                    && !rec.take(&mut m.foley, "straw", at, 0.035, 0.5)
                {
                    let s = m.foley.burst(
                        at,
                        0.45,
                        Biquad::bandpass(fs, rng.range(2_200.0, 3_400.0), 0.6),
                        0.09,
                        0.05,
                    );
                    s.grains = 0.85;
                }
            }
            PROD_S
        }
        Search::GiveUp => {
            // A shrug in the coat, a breath puffed out through the lips.
            if !rec.take(&mut m.foley, "cloth", 0.45, CLOTH_RMS, 0.4) {
                m.foley.whoosh(0.45, 0.35, 300.0, 600.0, 0.04);
            }
            breath(&mut m, 0.6, 0.35, 750.0, 0.035);
            m.voice(
                throat,
                base * 0.95,
                Some(base * 0.8),
                "hm",
                0.25,
                0.62,
                0.03,
                0.85,
                0.1,
                0.35,
            );
            // A shake of the head (the gear stirring), and the hand waved down and away.
            gear(&mut m, &mut rng, 1.1, 2, 0.6);
            m.foley.whoosh(1.55, 0.25, 350.0, 900.0, 0.045);
            rec.take(&mut m.foley, "cloth", 2.1, CLOTH_RMS * 0.5, 0.3);
            GIVE_UP_S
        }
    };
    let len = len + 0.3;
    m.len = len;
    m.foley.last(len);
    (m, len)
}

/// How many have been heard (for seeds).
#[derive(Resource, Default)]
pub struct Searches {
    played: u64,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn search_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut triggers: MessageReader<AnimationTrigger>,
    people: Query<&GlobalTransform>,
    looks: Looks,
    mut state: ResMut<Searches>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let running = audio.is_running() && settings.stealthy;
    let ears = audio.listener_position();
    let moments: Vec<(Entity, Search, DVec3)> = triggers
        .read()
        .filter_map(|t| {
            let what = Search::of(&t.name)?;
            let at = people.get(t.entity).ok()?.translation();
            Some((t.entity, what, at + DVec3::Y * what.height()))
        })
        .collect();
    if !running {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (e, what, p) in moments {
        if p.distance(ears) > f64::from(what.reach()) {
            continue;
        }
        state.played += 1;
        let seed = 0x5345_0000 ^ state.played.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ e.to_bits();
        let (m, _) = search_sound(fs, what, seed, look_of(&looks, e), &mut recordings, wait);
        let id = audio.play(m, PlayOptions::at(p).range(1.5, what.reach()).reverb(0.3));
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
    fn every_search_sounds_without_recordings_and_fits_its_clip() {
        for (what, clip) in [
            (Search::Listen, LISTEN_S),
            (Search::LookRound, LOOK_ROUND_S),
            (Search::Peek, PEEK_S),
            (Search::CheckUnder, CHECK_UNDER_S),
            (Search::Prod, PROD_S),
            (Search::GiveUp, GIVE_UP_S),
        ] {
            let mut recordings = Recordings::default();
            let (mut m, len) = search_sound(FS, what, 7, None, &mut recordings, false);
            let mut buf = vec![0.0; (6.0 * FS) as usize];
            let n = m.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |p, v| p.max(v.abs()));
            assert!(peak > 0.005 && peak < 0.95, "{what:?} {peak}");
            assert!(len >= clip && len < clip + 0.6, "{what:?} {len}");
        }
    }

    #[test]
    fn torch_versions_are_the_same_search() {
        assert_eq!(Search::of("listen_torch"), Some(Search::Listen));
        assert_eq!(Search::of("check_under_torch"), Some(Search::CheckUnder));
        assert_eq!(Search::of("peek_left"), Search::of("peek_right_torch"));
        assert_eq!(Search::of("prod"), Some(Search::Prod));
        assert_eq!(Search::of("search_wary"), None);
    }
}
