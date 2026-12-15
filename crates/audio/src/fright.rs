//! Fright, heard: the moment someone sees a wolf or a bear among the houses, or a fight breaks
//! out (NPC AI's `danger`, the villager the target), they cry out before they run: a sharp
//! gasp, a cry rising out of the throat ("ah!", "oh!"), or a warning shouted twice ("hey!
//! hey!"), each in the villager's own register (a woman's, a child's, a man's, by how they
//! look). And when the RPG's werewolf is seen (`beast_seen`, the beast the actor, how many saw
//! it), the people round about scream and shout, one after another.
//! A body found (the RPG's `found_body`, the finder the target): the dead screamed or cried
//! at, someone out cold called at ("hey! hey!"), a pool of blood gasped at.
//!
//! The words they shout after ("Run!") are their barks, voiced by [`crate::speech`]; this is
//! only the cry itself.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A cry is heard this far, m (a scream further).
pub const CRY_M: f32 = 45.0;
pub const SCREAM_M: f32 = 90.0;
/// A villager cries out once for a fright this soon after the last (s).
const AGAIN_S: f64 = 25.0;
/// Loudness (rms) of a recorded scream and gasp.
const SCREAM_RMS: f32 = 0.12;
const GASP_RMS: f32 = 0.08;
/// At most this many scream when a beast is seen.
pub const MAX_SCREAMS: usize = 4;

/// A cry of fright.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cry {
    /// A sharp breath in, a little voice in it.
    Gasp,
    /// A cry rising out of the throat.
    Cry,
    /// A warning, shouted twice.
    Warn,
    /// A scream, long and falling.
    Scream,
}

impl Cry {
    fn cue(self) -> &'static str {
        match self {
            Cry::Gasp => "fright.gasp",
            Cry::Cry => "fright.cry",
            Cry::Warn => "fright.warn",
            Cry::Scream => "fright.scream",
        }
    }
}

/// Recorded takes: `scream_f` (a woman's scream), `scream_m` (a man's), `gasp`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/fright.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/fright.json: {e}");
                Vec::new()
            })
    })
}

/// One cry, in a throat picked from `seed` and `look` (sex 0 female .. 1 male, age).
/// Screams and gasps are recorded ones where there are, else voiced.
pub(crate) fn cry_sound(
    fs: f32,
    what: Cry,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4352_5953),
    };
    let (mut throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(330.0, 420.0)
    } else {
        rng.range(170.0, 230.0)
    };
    let mut m = MomentSound::new(fs, seed);
    let fsr = m.fs;
    m.len = match what {
        Cry::Gasp if rec.take(&mut m.foley, "gasp", 0.0, GASP_RMS, 0.8) => 0.9,
        Cry::Gasp => {
            let b = m
                .foley
                .burst(0.0, 0.32, Biquad::bandpass(fsr, 1_100.0, 1.0), 0.09, 0.35);
            b.glide = Some((800.0, 2_000.0, 1.0));
            m.foley
                .burst(0.0, 0.3, Biquad::highpass(fsr, 3_000.0, 0.7), 0.025, 0.35);
            throat.breath = 0.7;
            throat.press = 0.4;
            m.voice(
                throat,
                base * 1.1,
                Some(base * 1.35),
                "ah",
                0.45,
                0.04,
                0.03,
                0.26,
                0.08,
                0.5,
            );
            0.6
        }
        Cry::Cry => {
            throat.press = 0.9;
            throat.rough = (throat.rough + 0.2).min(1.0);
            let vowel = if rng.chance(0.5) { "ah" } else { "oh" };
            m.voice(
                throat,
                base * 1.15,
                Some(base * 1.5),
                vowel,
                0.9,
                0.0,
                0.03,
                rng.range(0.32, 0.5),
                0.12,
                0.35,
            );
            0.8
        }
        Cry::Warn => {
            throat.press = 0.95;
            let first = rng.range(0.3, 0.4);
            for (k, at) in [0.0, first + 0.12].into_iter().enumerate() {
                let hz = base * (1.25 - 0.08 * k as f32);
                m.voice(
                    throat,
                    hz,
                    Some(hz * 0.8),
                    "eh",
                    1.0,
                    at,
                    0.02,
                    at + first,
                    0.08,
                    0.45,
                );
            }
            2.0 * first + 0.5
        }
        // A child's scream is a woman's take: there are no children's recorded.
        Cry::Scream
            if rec.take(
                &mut m.foley,
                if high { "scream_f" } else { "scream_m" },
                0.0,
                SCREAM_RMS,
                1.8,
            ) =>
        {
            1.9
        }
        Cry::Scream => {
            throat.press = 1.0;
            throat.rough = (throat.rough + 0.35).min(1.0);
            let hz = base * rng.range(1.5, 1.8);
            let len = rng.range(0.8, 1.2);
            m.voice(
                throat,
                hz,
                Some(hz * 0.72),
                "ah",
                1.0,
                0.0,
                0.05,
                len,
                0.25,
                0.3,
            );
            len + 0.4
        }
    };
    m.foley.last(m.len);
    m
}

/// A cry to come: when (real s), where, what, the seed, the look.
type Waiting = (f64, DVec3, Cry, u64, Option<(f32, f32)>);

/// Who cried out lately.
#[derive(Resource, Default)]
pub struct Frights {
    cried: HashMap<Entity, f64>,
    /// Cries to come: when (real s), where, what, the seed, the look.
    waiting: Vec<Waiting>,
    rng: Option<Noise>,
    played: u64,
}

/// The cries of fright, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn fright_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    looks: crate::speech::Looks,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Frights>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !settings.fright {
        stories.clear();
        return;
    }
    let now = time.real_elapsed_secs_f64();
    let st = &mut *state;
    let rng = st.rng.get_or_insert_with(|| Noise::new(0x4652_4947_4854));
    let at_of = |e: Entity| places.get(e).ok().map(|t| t.translation());
    for ev in stories.read() {
        match ev.kind.as_str() {
            "danger" => {
                let Some(who) = ev.target else { continue };
                let Some(at) = at_of(who) else { continue };
                if st.cried.get(&who).is_some_and(|t| now - t < AGAIN_S) {
                    continue;
                }
                st.cried.insert(who, now);
                let look = crate::speech::look_of(&looks, who);
                let grown_man = look.is_some_and(|(sex, age)| sex >= 0.5 && age >= 16.0);
                let roll = rng.uniform();
                let what = if roll < 0.35 {
                    Cry::Gasp
                } else if roll < 0.7 || !grown_man && roll < 0.9 {
                    Cry::Cry
                } else {
                    Cry::Warn
                };
                let seed = who.to_bits();
                let after = rng.range(0.0, 0.25) as f64;
                st.waiting.push((now + after, at, what, seed, look));
            }
            "found_body" => {
                // The RPG's body found (the finder the target): a dead one screamed or cried
                // at, one out cold called at, a pool of blood gasped at.
                let Some(who) = ev.target else { continue };
                let Some(at) = at_of(who) else { continue };
                if st.cried.get(&who).is_some_and(|t| now - t < AGAIN_S) {
                    continue;
                }
                st.cried.insert(who, now);
                let look = crate::speech::look_of(&looks, who);
                let grown_man = look.is_some_and(|(sex, age)| sex >= 0.5 && age >= 16.0);
                let roll = rng.uniform();
                let what = match ev.item.as_str() {
                    "blood" => Cry::Gasp,
                    "out_cold" if roll < 0.6 => Cry::Warn,
                    "out_cold" => Cry::Cry,
                    _ if !grown_man && roll < 0.6 || roll < 0.25 => Cry::Scream,
                    _ => Cry::Cry,
                };
                let seed = who.to_bits() ^ 0x0f0d;
                st.waiting
                    .push((now + rng.range(0.1, 0.35) as f64, at, what, seed, look));
            }
            "beast_seen" => {
                let Some(beast) = ev.actor else { continue };
                let Some(at) = at_of(beast) else { continue };
                let n = (ev.amount.round().max(1.0) as usize).min(MAX_SCREAMS);
                for k in 0..n {
                    let a = rng.range(0.0, std::f32::consts::TAU) as f64;
                    let d = rng.range(6.0, 14.0) as f64;
                    let p = at + DVec3::new(a.cos() * d, 0.0, a.sin() * d);
                    let what = if k == 0 || rng.chance(0.6) {
                        Cry::Scream
                    } else {
                        Cry::Warn
                    };
                    let seed = (rng.next_u32() as u64) << 8 | k as u64;
                    let after = k as f64 * rng.range(0.3, 0.7) as f64;
                    st.waiting.push((now + after, p, what, seed, None));
                }
            }
            _ => {}
        }
    }
    st.cried.retain(|_, t| now - *t < AGAIN_S);
    if !audio.is_running() {
        st.waiting.clear();
        return;
    }
    let (due, later): (Vec<_>, Vec<_>) = st.waiting.drain(..).partition(|w| w.0 <= now);
    st.waiting = later;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (_, at, what, seed, look) in due {
        let reach = if what == Cry::Scream { SCREAM_M } else { CRY_M };
        if at.distance(ears) > reach as f64 {
            continue;
        }
        st.played += 1;
        let sound = cry_sound(fs, what, seed, look, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(sound),
            PlayOptions::at(at + DVec3::Y * 1.55)
                .range(2.0, reach)
                .gain_db(6.0)
                .reverb(0.3)
                .outdoors(),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.7,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn every_cry_sounds_and_ends() {
        let mut recordings = Recordings::default();
        for what in [Cry::Gasp, Cry::Cry, Cry::Warn, Cry::Scream] {
            for look in [None, Some((0.0, 30.0)), Some((1.0, 40.0)), Some((0.5, 8.0))] {
                let mut s = cry_sound(48_000.0, what, 11, look, &mut recordings, false);
                let mut x = Vec::new();
                let mut buf = vec![0.0; 1024];
                loop {
                    let n = s.fill(&mut buf);
                    x.extend_from_slice(&buf[..n]);
                    if n < buf.len() {
                        break;
                    }
                }
                let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
                if std::env::var("FRIGHT_LEVELS").is_ok() {
                    eprintln!("L {what:?} {look:?} peak {peak:.3} rms {rms:.4}");
                }
                assert!(peak > 0.01 && peak < 1.0, "{what:?} {look:?} peak {peak}");
            }
        }
    }
}
