//! Caught in the rain: as the rain comes on, the market crowd makes for the doorways with a
//! hand over the head (the NPC thread's `cover_head`), and some of them cry out about it: a
//! gasp at the first cold drops, a dismayed "ohh", a laugh as they run for it, or a call to
//! whoever they're with to come on.
//!
//! Each body that puts a hand over its head may react once ([`REACT_CHANCE`]), a little after,
//! so a crowd caught together is a scatter of voices, not a chorus: at most [`MOST_AT_ONCE`] in
//! any few seconds. Children giggle (the recorded children's giggles, where fetched); grown-ups
//! laugh in short breathy "ha"s. Bodies already covering when first seen (a game loaded in
//! the rain) don't react.

use std::collections::{HashMap, VecDeque};

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationParams;

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::fright::{Cry, cry_sound};
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// How likely one body is to cry out as it covers its head.
pub const REACT_CHANCE: f32 = 0.5;
/// Most reactions in [`BUSY_S`].
pub const MOST_AT_ONCE: usize = 5;
const BUSY_S: f64 = 3.0;
/// Shortest gap between two reactions, s.
const GAP_S: f64 = 0.35;
/// How far off a reaction is heard (and bothered with), m.
const REACT_M: f32 = 40.0;
const LAUGH_RMS: f32 = 0.03;
const GROAN_RMS: f32 = 0.03;

/// What a body caught in the rain says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caught {
    /// A sharp breath at the first cold drops.
    Gasp,
    /// A dismayed "ohh", falling.
    Groan,
    /// Laughing as they run for it.
    Laugh,
    /// "Come on!" to whoever they're with.
    Call,
}

impl Caught {
    pub fn cue(self) -> &'static str {
        match self {
            Caught::Gasp => "rain.gasp",
            Caught::Groan => "rain.groan",
            Caught::Laugh => "rain.laugh",
            Caught::Call => "rain.call",
        }
    }
}

/// One reaction in a throat from `seed` and `look` (sex 0..1, age).
pub(crate) fn caught_sound(
    fs: f32,
    what: Caught,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    if what == Caught::Gasp {
        return cry_sound(fs, Cry::Gasp, seed, look, recordings, wait);
    }
    let mut rng = Noise::new(seed | 1);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5241_494e),
    };
    let child = look.is_some_and(|(_, age)| age < 14.0);
    let (mut throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(260.0, 330.0)
    } else {
        rng.range(120.0, 165.0)
    };
    let mut m = MomentSound::new(fs, seed);
    let fsr = m.fs;
    m.len = match what {
        Caught::Gasp => unreachable!(),
        Caught::Groan
            if rec.take(
                &mut m.foley,
                if high { "groan_f" } else { "groan_m" },
                0.0,
                GROAN_RMS,
                2.0,
            ) =>
        {
            2.1
        }
        Caught::Groan => {
            throat.breath = 0.6;
            throat.press = 0.35;
            let len = rng.range(0.45, 0.65);
            m.foley
                .burst(0.0, 0.12, Biquad::bandpass(fsr, 900.0, 0.8), 0.02, 0.4);
            m.voice(
                throat,
                base * 1.2,
                Some(base * 0.9),
                "oh",
                0.55,
                0.05,
                0.06,
                0.05 + len,
                0.15,
                0.55,
            );
            len + 0.35
        }
        Caught::Laugh if child && rec.take(&mut m.foley, "giggle", 0.0, LAUGH_RMS, 1.4) => 1.5,
        Caught::Laugh
            if !child
                && rec.take(
                    &mut m.foley,
                    if high { "laugh_f" } else { "laugh_m" },
                    0.0,
                    LAUGH_RMS,
                    2.4,
                ) =>
        {
            2.5
        }
        Caught::Laugh => {
            throat.breath = 0.75;
            throat.press = 0.45;
            let n = 3 + (rng.uniform() * 3.0) as usize;
            let gap = rng.range(0.15, 0.2);
            for k in 0..n {
                let at = 0.02 + k as f32 * gap;
                let hz = base * (1.35 - 0.06 * k as f32);
                // The "h" of each "ha": a puff of breath.
                m.foley.burst(
                    at,
                    0.05,
                    Biquad::bandpass(fsr, 1_400.0, 0.7),
                    0.025 * (1.0 - 0.1 * k as f32),
                    0.3,
                );
                m.voice(
                    throat,
                    hz,
                    Some(hz * 0.93),
                    "ah",
                    0.5 * (1.0 - 0.08 * k as f32),
                    at + 0.02,
                    0.015,
                    at + 0.02 + 0.55 * gap,
                    0.04,
                    0.5,
                );
            }
            0.02 + n as f32 * gap + 0.3
        }
        Caught::Call => {
            // "Come ON!": a short low syllable, then a loud one rising and falling.
            throat.press = 0.85;
            let first = rng.range(0.11, 0.15);
            m.voice(
                throat,
                base * 1.15,
                Some(base * 1.2),
                "uh",
                0.75,
                0.0,
                0.02,
                first,
                0.03,
                0.5,
            );
            let at = first + 0.04;
            let len = rng.range(0.28, 0.38);
            m.voice(
                throat,
                base * 1.55,
                Some(base * 1.25),
                "ah",
                1.0,
                at,
                0.03,
                at + len,
                0.1,
                0.5,
            );
            at + len + 0.3
        }
    };
    m.foley.last(m.len);
    m
}

/// Who is covering their head, and the reactions to come.
#[derive(Resource, Default)]
pub struct Drenched {
    covered: HashMap<Entity, bool>,
    /// When (real s), who, what, the seed.
    waiting: Vec<(f64, Entity, Caught, u64)>,
    recent: VecDeque<f64>,
    last_at: f64,
    rng: Option<Noise>,
}

/// Bodies caught in the rain, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn drenched_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    bodies: Query<(Entity, &GlobalTransform, &AnimationParams)>,
    places: Query<&GlobalTransform>,
    looks: Looks,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Drenched>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    if !settings.caught_in_rain || !audio.is_running() {
        st.waiting.clear();
        st.covered.clear();
        return;
    }
    let now = time.real_elapsed_secs_f64();
    let ears = audio.listener_position();
    let rng = st.rng.get_or_insert_with(|| Noise::new(0x4452_454e));
    let mut seen: std::collections::HashSet<Entity> = Default::default();
    for (e, tf, params) in &bodies {
        let covering = params.get("cover_head") > 0.5;
        seen.insert(e);
        let Some(was) = st.covered.insert(e, covering) else {
            // First seen already covering: it was raining before we looked.
            continue;
        };
        if !covering || was {
            continue;
        }
        if tf.translation().distance(ears) > f64::from(REACT_M) || !rng.chance(REACT_CHANCE) {
            continue;
        }
        while st.recent.front().is_some_and(|t| now - t > BUSY_S) {
            st.recent.pop_front();
        }
        if st.recent.len() >= MOST_AT_ONCE {
            continue;
        }
        let look = look_of(&looks, e);
        let young = look.is_some_and(|(_, age)| age < 25.0);
        let roll =
            Noise::new(e.to_bits().wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x4c41_5547).uniform();
        let what = if roll < 0.22 {
            Caught::Gasp
        } else if roll < if young { 0.32 } else { 0.45 } {
            Caught::Groan
        } else if roll < if young { 0.82 } else { 0.75 } {
            Caught::Laugh
        } else {
            Caught::Call
        };
        let at = (now + f64::from(rng.range(0.1, 0.9))).max(st.last_at + GAP_S);
        st.last_at = at;
        st.recent.push_back(at);
        st.waiting
            .push((at, e, what, e.to_bits() ^ (now * 1000.0) as u64));
    }
    st.covered.retain(|e, _| seen.contains(e));
    let (due, later): (Vec<_>, Vec<_>) = st.waiting.drain(..).partition(|w| w.0 <= now);
    st.waiting = later;
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (_, who, what, seed) in due {
        let Ok(tf) = places.get(who) else { continue };
        let at: DVec3 = tf.translation() + DVec3::Y * 1.55;
        let look = look_of(&looks, who);
        let sound = caught_sound(fs, what, seed, look, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(sound),
            PlayOptions::at(at)
                .range(2.0, REACT_M)
                .gain_db(4.0)
                .reverb(0.25)
                .outdoors(),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.5,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn every_reaction_sounds_and_ends() {
        let mut rec = Recordings::default();
        for what in [Caught::Gasp, Caught::Groan, Caught::Laugh, Caught::Call] {
            for look in [Some((0.0, 30.0)), Some((1.0, 50.0)), Some((0.5, 9.0)), None] {
                let mut s = caught_sound(48_000.0, what, 7, look, &mut rec, false);
                let mut buf = vec![0.0f32; 48_000 * 4];
                let n = s.fill(&mut buf);
                assert!(n < buf.len(), "{what:?} never ends");
                let peak = buf[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
                assert!(peak > 0.02 && peak < 1.0, "{what:?} {look:?} {peak}");
            }
        }
    }
}
