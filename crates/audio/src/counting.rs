//! A child counting at hide and seek, heard: NPC AI's `count` (the seeker at the base with its
//! hands over its eyes, [`COUNT_S`]; Animation's `merry_count`). Aloud, sing-song, muffled by
//! the hands: "one, two, three, … twenty", a number every [`NUMBER_S`], the last called out.
//! Stopped where it is if the counting stops. The rest of the game (the giggles, "Ready or
//! not!", the squeals) is `play.rs` and the barks.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationParams;

use crate::dsp::{Biquad, Noise};
use crate::play::{Step, Voice};
use crate::singing::{Throat, syllable};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// NPC AI's parameter (0 or 1) and how long the seeker counts (`crates/npc/src/play.rs`).
pub const COUNT: &str = "count";
pub const COUNT_S: f32 = 12.0;
/// The numbers, a breath apart.
pub const NUMBERS: usize = 20;
pub const NUMBER_S: f32 = COUNT_S / NUMBERS as f32;
/// Each number's syllables, as the sung voice says them.
const SAID: [&[&str]; NUMBERS] = [
    &["wun"],
    &["too"],
    &["three"],
    &["for"],
    &["five"],
    &["six"],
    &["sev", "en"],
    &["ate"],
    &["nine"],
    &["ten"],
    &["e", "lev", "en"],
    &["twelve"],
    &["thir", "teen"],
    &["for", "teen"],
    &["fif", "teen"],
    &["six", "teen"],
    &["sev", "en", "teen"],
    &["ay", "teen"],
    &["nine", "teen"],
    &["twen", "tee"],
];
/// Heard within this, m.
pub const COUNTING_M: f32 = 22.0;

/// The counting voice through the hands.
pub(crate) struct Counting {
    voice: Voice,
    hands: Biquad,
    left: usize,
}

impl Sound for Counting {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = out.len().min(self.left);
        for o in &mut out[..n] {
            *o = self.hands.process(self.voice.sample());
        }
        self.left -= n;
        n
    }
}

/// One count to twenty, from `seed`'s child.
pub(crate) fn counting_sound(fs: f32, seed: u64) -> Counting {
    let mut rng = Noise::new(seed | 1);
    let throat = Throat {
        tract: rng.range(1.28, 1.4),
        breath: 0.3,
        rough: rng.range(0.05, 0.15),
        press: 0.2,
    };
    let mut voice = Voice::with_throat(fs, throat, seed);
    let hz = rng.range(280.0, 330.0);
    for (k, word) in SAID.iter().enumerate() {
        let at = 0.1 + k as f32 * NUMBER_S;
        let last = k + 1 == NUMBERS;
        // Sing-song: up on the odd, down on the even; the last called out and held.
        let pitch = hz
            * if last {
                1.25
            } else if k % 2 == 0 {
                1.06
            } else {
                0.95
            };
        let loud = if last { 0.7 } else { 0.45 };
        let len = if last { 0.5 } else { 0.32 };
        let each = len / word.len() as f32;
        for (s, syl) in word.iter().enumerate() {
            let t = at + s as f32 * each;
            let p = pitch * (1.0 - 0.04 * s as f32);
            voice.steps.push((t, Step::Sing(p, syllable(syl), loud)));
            voice.steps.push((t + each * 0.7, Step::Bend(p * 0.94)));
        }
        voice.steps.push((at + len, Step::Hush));
    }
    voice.gain = 0.6;
    Counting {
        voice,
        hands: Biquad::lowpass(fs, 1_800.0, 0.7),
        left: ((COUNT_S + 0.9) * fs) as usize,
    }
}

/// Seekers counting, heard.
#[derive(Resource, Default)]
pub struct Counts {
    /// Each child's `count` last frame, and its voice while it counts.
    kids: HashMap<Entity, (f32, Option<VoiceId>)>,
    running: bool,
    played: u64,
    heard: u32,
}

impl Counts {
    /// Counts begun (tests).
    pub fn heard(&self) -> u32 {
        self.heard
    }
}

/// The seeker counting aloud (`Update`).
pub(crate) fn counting_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    kids: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    mut state: ResMut<Counts>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    let mut begun: Vec<(Entity, DVec3)> = Vec::new();
    for (e, params, gt) in &kids {
        let c = params.get(COUNT);
        // (Never counted yet reads as not counting.)
        let was = st.kids.get(&e).map_or(0.0, |k| k.0);
        if c == was {
            continue;
        }
        let entry = st.kids.entry(e).or_insert((0.0, None));
        entry.0 = c;
        if st.running && was <= 0.5 && c > 0.5 {
            begun.push((e, gt.translation()));
        } else if was > 0.5
            && c <= 0.5
            && let Some(id) = entry.1.take()
        {
            // Stopped counting: stopped mid-word.
            audio.stop(id, 0.08);
        }
    }
    st.running = true;
    st.kids
        .retain(|e, k| (k.0 != 0.0 || k.1.is_some()) && kids.get(*e).is_ok());
    if begun.is_empty() || !audio.is_running() || !settings.play {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    for (who, p) in begun {
        if p.distance(ears) > f64::from(COUNTING_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x434e_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let at = p + DVec3::Y * 1.2;
        let id = audio.play_boxed(
            Box::new(counting_sound(fs, seed)),
            PlayOptions::at(at)
                .range(1.5, COUNTING_M)
                .gain_db(2.0)
                .reverb(0.2),
        );
        if !id.is_none() {
            st.heard += 1;
            if let Some(k) = st.kids.get_mut(&who) {
                k.1 = Some(id);
            }
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: "play.counting".into(),
                loudness: 0.05,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    #[test]
    fn twenty_numbers_are_counted_and_the_count_ends() {
        let mut c = counting_sound(FS, 7);
        let mut buf = vec![0.0f32; (14.0 * FS) as usize];
        let n = c.fill(&mut buf);
        assert!(n < buf.len(), "never ends");
        // Voiced in each number's slot and quiet between.
        let rms = |a: f32, b: f32| {
            let s = &buf[(a * FS) as usize..(b * FS) as usize];
            (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
        };
        for k in [0usize, 9, 19] {
            let at = 0.1 + k as f32 * NUMBER_S;
            assert!(rms(at, at + 0.25) > 0.003, "number {} silent", k + 1);
        }
        assert!(rms(0.1 + 0.42, 0.1 + 0.58) < 0.3 * rms(0.1, 0.35));
    }
}
