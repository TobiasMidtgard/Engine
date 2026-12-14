//! The town's dog (the NPC AI's `town_dog`): what it sounds like on its rounds, beyond its
//! bark (an [`engine_world::AnimalCall`], voiced in `animal.rs`).
//!
//! * **Begging** (trigger `beg`, every few seconds as it sits by a food stall): a thin,
//!   pleading whine.
//! * **The scrap**: the stallholder clicks its tongue to it as it tosses a scrap (the person's
//!   trigger `toss_scrap`); the dog's jaws snap shut on it and it chomps (trigger `catch`).
//! * **Its nose** (trigger `sniff`): quick snuffles at the stones as it ambles.
//! * **Greeting** someone (trigger `wag`): a happy pant as it comes up; their hand patting
//!   its side (the person's trigger `pat_dog`).
//! * **Play** with the children (trigger `play_bow`): a yip or two, down on its elbows.
//!
//! From recordings where the takes are in (`assets/audio/town_dog.json`), synthesized
//! otherwise. Heard within [`HEAR_M`] of the ears.

use std::sync::OnceLock;

use engine_core::prelude::*;
use engine_world::animation::{AnimationTrigger, BodyRequest};

use crate::animal::AnimalCallSound;
use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::Foley;
use crate::mixer::Sound;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// The dog's small sounds are heard within this of the ears, m.
pub const HEAR_M: f32 = 40.0;

/// Recorded takes: `dog_whine` (begging), `dog_sniff` (snuffling), `dog_pant` (panting),
/// `dog_yip` (play barks), `dog_snap` (jaws on a treat, chewing), `dog_pat` (a hand patting a
/// dog).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/town_dog.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/town_dog.json: {e}");
                Vec::new()
            })
    })
}

/// What the dog (or someone with it) does that is heard: a trigger's name, and whether it
/// is the dog's own (else a person's, with the dog).
pub fn moment(trigger: &str) -> Option<(&'static str, bool)> {
    Some(match trigger {
        "beg" => ("whine", true),
        "catch" => ("catch", true),
        "sniff" => ("sniff", true),
        "wag" => ("wag", true),
        "play_bow" => ("play", true),
        "toss_scrap" => ("toss", false),
        "pat_dog" => ("pat", false),
        _ => return None,
    })
}

/// How each moment carries: (near, far) m, and how loud it reads in the mix (cue loudness).
fn reach(what: &str) -> (f32, f32, f32) {
    match what {
        "play" => (3.0, HEAR_M, 0.45),
        "whine" => (1.5, 22.0, 0.25),
        "catch" => (1.5, 16.0, 0.25),
        "toss" => (1.5, 14.0, 0.15),
        _ => (1.0, 12.0, 0.15),
    }
}

/// One moment of the dog's, `what` as [`moment`] names it.
pub(crate) fn dog_sound(
    fs: f32,
    what: &str,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Box<dyn Sound> {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x444f_4721));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5441_4b45),
    };
    match what {
        "whine" => {
            if !rec.take(&mut f, "dog_whine", 0.0, 0.022, 2.2) {
                // A whine: a thin nasal tone sliding up and falling away, once or twice.
                let n = 1 + (rng.next_u32() % 2) as usize;
                let mut t = 0.0;
                for _ in 0..n {
                    let len = rng.range(0.45, 0.8);
                    let top = rng.range(950.0, 1_250.0);
                    let b = f.burst(t, len, Biquad::bandpass(fs, 700.0, 30.0), 0.9, 0.25);
                    b.glide = Some((top * 0.75, top, 30.0));
                    let b = f.burst(t, len, Biquad::bandpass(fs, 1_400.0, 30.0), 0.35, 0.25);
                    b.glide = Some((top * 1.5, top * 2.0, 30.0));
                    t += len + rng.range(0.15, 0.3);
                }
            }
            f.last(2.4);
        }
        "sniff" => {
            if !rec.take(&mut f, "dog_sniff", 0.0, 0.02, 1.8) {
                // Snuffles: quick sharp breaths in through the nose, in a run.
                let n = 4 + (rng.next_u32() % 4) as usize;
                for k in 0..n {
                    let at = k as f32 * rng.range(0.11, 0.15);
                    let s = f.burst(
                        at,
                        0.06,
                        Biquad::bandpass(fs, rng.range(2_400.0, 3_600.0), 1.4),
                        0.22,
                        0.3,
                    );
                    s.grains = 0.3;
                }
            }
            f.last(2.0);
        }
        "catch" => {
            if !rec.take(&mut f, "dog_snap", 0.0, 0.03, 2.6) {
                // The jaws: a hard click of teeth, then the chomps on the scrap.
                f.burst(0.0, 0.012, Biquad::bandpass(fs, 2_600.0, 1.5), 0.7, 0.02);
                f.burst(0.0, 0.03, Biquad::lowpass(fs, 500.0, 0.8), 0.4, 0.05);
                let mut t = 0.35;
                for _ in 0..5 {
                    let s = f.burst(t, 0.09, Biquad::bandpass(fs, 900.0, 0.9), 0.2, 0.2);
                    s.grains = 0.6;
                    f.burst(t, 0.012, Biquad::bandpass(fs, 2_200.0, 1.5), 0.25, 0.05);
                    t += rng.range(0.25, 0.34);
                }
            }
            f.last(2.8);
        }
        "wag" => {
            if !rec.take(&mut f, "dog_pant", 0.0, 0.025, 2.2) {
                // Panting: breaths out and in, quick and even.
                let mut t = 0.0;
                while t < 1.8 {
                    let s = f.burst(t, 0.12, Biquad::bandpass(fs, 1_300.0, 0.8), 0.16, 0.3);
                    s.grains = 0.2;
                    f.burst(t + 0.14, 0.1, Biquad::bandpass(fs, 1_800.0, 0.8), 0.09, 0.3);
                    t += 0.28;
                }
            }
            f.last(2.4);
        }
        "play" => {
            if rec.take(&mut f, "dog_yip", 0.0, 0.07, 1.6) {
                f.last(1.8);
            } else {
                return Box::new(AnimalCallSound::new(fs, "dog", "bark", 0.0, 1.0, seed));
            }
        }
        "pat" => {
            if !rec.take(&mut f, "dog_pat", 0.0, 0.03, 1.8) {
                // A hand on its side: soft thumps on the barrel of its chest, the fur rubbed.
                for k in 0..3 {
                    let at = k as f32 * rng.range(0.3, 0.38);
                    f.burst(at, 0.05, Biquad::lowpass(fs, 320.0, 0.9), 0.55, 0.06);
                    let s = f.burst(at, 0.14, Biquad::bandpass(fs, 2_400.0, 0.7), 0.06, 0.2);
                    s.grains = 0.8;
                }
            }
            f.last(2.0);
        }
        _ => {
            // The stallholder's tongue clicked twice to the dog: "tch-tch, here".
            for k in 0..2 {
                let at = k as f32 * 0.15;
                f.burst(at, 0.008, Biquad::bandpass(fs, 2_300.0, 2.0), 0.5, 0.02);
            }
            f.last(0.6);
        }
    }
    Box::new(f)
}

/// Counts the dog's sounds, for their seeds (its own, so other sounds' seeds don't shift).
#[derive(Resource, Debug, Default)]
pub struct TownDogSounds {
    played: u64,
}

/// Voice the town dog's moments (and the people's with it) near the ears.
#[allow(clippy::too_many_arguments)]
pub(crate) fn town_dog_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut triggers: MessageReader<AnimationTrigger>,
    places: Query<(&GlobalTransform, Option<&BodyRequest>)>,
    mut state: ResMut<TownDogSounds>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let running = audio.is_running() && settings.dogs;
    if !running {
        triggers.clear();
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for t in triggers.read() {
        let Some((what, own)) = moment(&t.name) else {
            continue;
        };
        let Ok((place, body)) = places.get(t.entity) else {
            continue;
        };
        // The dog's own triggers only from a dog (a body of another kind may share a name).
        if own && body.is_some_and(|b| b.kind != "dog") {
            continue;
        }
        let mut p = place.translation();
        if p.distance(ears) > HEAR_M as f64 {
            continue;
        }
        // Its mouth and nose are low; a person's hands at their waist.
        p.y += if own { 0.5 } else { 0.9 };
        state.played += 1;
        let seed = 0x7d06_0000_u64 ^ state.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let sound = dog_sound(fs, what, seed, &mut recordings, wait);
        let (near, far, loudness) = reach(what);
        let id = audio.play_boxed(
            sound,
            PlayOptions::at(p)
                .range(near, far)
                .reverb(0.2)
                .outdoors()
                .follow(t.entity),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: format!("dog.{what}"),
                loudness,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    /// The loudest 50 ms, dB RMS.
    fn loudest_db(mut s: Box<dyn Sound>, secs: f32) -> f32 {
        let mut buf = vec![0.0f32; (secs * FS) as usize];
        let n = s.fill(&mut buf);
        buf.chunks((0.05 * FS) as usize)
            .take(n / (0.05 * FS) as usize + 1)
            .map(|c| {
                10.0 * (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32)
                    .max(1e-12)
                    .log10()
            })
            .fold(-120.0, f32::max)
    }

    #[test]
    fn the_dogs_moments_are_known_by_their_triggers() {
        assert_eq!(moment("beg"), Some(("whine", true)));
        assert_eq!(moment("pat_dog"), Some(("pat", false)));
        assert_eq!(moment("toss_scrap"), Some(("toss", false)));
        assert_eq!(moment("howl"), None);
    }

    #[test]
    fn every_moment_sounds_synthesized() {
        let mut rec = Recordings::default();
        for what in ["whine", "sniff", "catch", "wag", "play", "pat", "toss"] {
            let db = loudest_db(dog_sound(FS, what, 7, &mut rec, false), 2.0);
            assert!((-40.0..-3.0).contains(&db), "{what}: {db:.1} dB");
        }
    }
}
