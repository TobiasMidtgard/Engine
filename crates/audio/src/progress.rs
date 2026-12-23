//! The hero getting better, heard (the role-playing game's `skill_up`, `learn`, `breakthrough`
//! and `level_up`, and the watchword and the tinker's patterns learned): until now these were
//! toasts in silence. Each is the player's own moment and plays on the UI bus, quietly, as
//! the toast comes up; only the player's character's (the body with
//! [`engine_world::Interactor`]) are heard.
//!
//! * **A skill up**: a quill's flick and two small bells a fourth apart, rising. It comes
//!   often, so it is the smallest.
//! * **Standing with a place rising** (`standing`, the tier above the last heard for it): a
//!   horn's warm fifth rising and a bell; **falling**: a muted low horn falling a minor third
//!   over a dull drum.
//! * **Something learned** (a skill or technique taught, the night's watchword, a pattern): a
//!   page turned and three bells climbing a major chord over a soft hum.
//! * **A guild rank earned** (`rank`): a drum's double stroke and a brass chord swelling
//!   with a bell over it.
//! * **A breakthrough** (a skill past its ceiling): a low gong, the air drawn up past you, two
//!   bells and a horn's fifth held.
//! * **A level up**: a timpani roll swelling into a bright brass chord, bells cascading up
//!   over it, and a shimmer.
//!
//! Several in one moment play only the greatest (a level up comes with the skill up that
//! brought it).

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_world::{Interactor, StoryEvent};

use crate::belongings::Rec;
use crate::beyond::{MomentSound, bell, gong};
use crate::dsp::{Biquad, Noise};
use crate::foley::modes;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// What is heard, least to greatest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Progress {
    SkillUp,
    StandingDown,
    StandingUp,
    Learned,
    Rank,
    Breakthrough,
    LevelUp,
}

/// The reputation tier a place's standing is at before it is first heard
/// (the RPG's `Tier::Unknown`, its third).
pub const UNKNOWN_TIER: f64 = 2.0;

impl Progress {
    pub fn of_story(kind: &str) -> Option<Self> {
        Some(match kind {
            "skill_up" => Progress::SkillUp,
            "learn" | "word_learned" | "pattern_learned" => Progress::Learned,
            "breakthrough" => Progress::Breakthrough,
            "rank" => Progress::Rank,
            "level_up" => Progress::LevelUp,
            _ => return None,
        })
    }

    pub fn cue(self) -> &'static str {
        match self {
            Progress::SkillUp => "progress.skill_up",
            Progress::Learned => "progress.learned",
            Progress::StandingUp => "progress.standing_up",
            Progress::StandingDown => "progress.standing_down",
            Progress::Rank => "progress.rank",
            Progress::Breakthrough => "progress.breakthrough",
            Progress::LevelUp => "progress.level_up",
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Progress::SkillUp => -6.0,
            Progress::Learned => -4.0,
            Progress::StandingUp => -5.0,
            Progress::StandingDown => -3.0,
            Progress::Rank => -2.0,
            Progress::Breakthrough => -1.5,
            Progress::LevelUp => 0.0,
        }
    }
}

/// The moment, put together.
pub(crate) fn progress_sound(
    fs: f32,
    what: Progress,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5052_4f47),
    };
    let mut m = MomentSound::new(fs, seed);
    // The key: around D or E, a little different each time.
    let r = rng.range(290.0, 330.0);
    m.len = match what {
        Progress::SkillUp => {
            // A quill's quick flick on the page.
            let q = m
                .foley
                .burst(0.0, 0.09, Biquad::bandpass(fs, 3_800.0, 1.0), 0.05, 0.15);
            q.grains = 0.5;
            q.glide = Some((3_200.0, 4_800.0, 1.0));
            bell(&mut m, 0.08, r * 2.0, 0.12, 0.9);
            bell(&mut m, 0.24, r * 2.0 * 4.0 / 3.0, 0.14, 1.1);
            1.7
        }
        Progress::Learned => {
            // A page turned: the sheet lifting, crackling over and laid down.
            let p = m
                .foley
                .burst(0.0, 0.32, Biquad::bandpass(fs, 2_400.0, 0.7), 0.04, 0.4);
            p.grains = 0.55;
            p.glide = Some((1_800.0, 3_200.0, 0.8));
            m.foley
                .burst(0.3, 0.05, Biquad::lowpass(fs, 900.0, 0.8), 0.05, 0.1);
            // Three bells up the chord over a soft hum.
            for (k, step) in [1.0f32, 1.25, 1.5].into_iter().enumerate() {
                bell(&mut m, 0.35 + 0.14 * k as f32, r * 2.0 * step, 0.13, 1.4);
            }
            m.sing(r, "oo", 0.35, 0.4, 0.5, 1.6, 0.9);
            m.sing(r * 1.5, "oo", 0.3, 0.45, 0.5, 1.6, 0.9);
            2.8
        }
        Progress::StandingUp => {
            m.horn(r, 0.0, 0.08, 0.45, 0.25, 0.05, 0.6);
            m.horn(r * 1.5, 0.4, 0.06, 1.1, 0.5, 0.055, 0.65);
            m.horn(r * 0.75, 0.4, 0.15, 1.1, 0.5, 0.03, 0.45);
            bell(&mut m, 0.42, r * 3.0, 0.1, 1.4);
            2.0
        }
        Progress::StandingDown => {
            // A dull drum, and a muted horn falling a minor third.
            m.foley.strike(
                0.0,
                0.02,
                0.35,
                modes(fs, r / 4.0, &[(1.0, 0.45, 1.0), (1.6, 0.25, 0.3)]),
            );
            let lo = r * 0.5;
            m.horn(lo * 1.2, 0.05, 0.1, 0.55, 0.2, 0.05, 0.3);
            m.horn(lo, 0.55, 0.08, 1.25, 0.55, 0.055, 0.25);
            1.9
        }
        Progress::Rank => {
            // A drum's double stroke ...
            for (at, force) in [(0.0, 0.45), (0.14, 0.7)] {
                m.foley.strike(
                    at,
                    0.015,
                    force,
                    modes(
                        fs,
                        r / 4.0,
                        &[(1.0, 1.0, 1.0), (1.5, 0.6, 0.4), (1.98, 0.4, 0.25)],
                    ),
                );
            }
            // ... and a brass chord swelling, a bell over it.
            for (step, amp, bright) in [
                (0.5, 0.045, 0.5),
                (1.0, 0.06, 0.75),
                (1.5, 0.055, 0.8),
                (2.0, 0.045, 0.85),
            ] {
                m.horn(r * step, 0.16, 0.35, 1.5, 0.7, amp, bright);
            }
            bell(&mut m, 0.5, r * 4.0, 0.13, 1.8);
            bell(&mut m, 0.75, r * 6.0, 0.1, 1.8);
            2.8
        }
        Progress::Breakthrough => {
            gong(&mut m, &mut rec, 0.0, r * 0.5, 0.7);
            // The air drawn up past you.
            let b = m
                .foley
                .burst(0.05, 1.3, Biquad::bandpass(fs, 300.0, 0.9), 0.04, 0.75);
            b.glide = Some((220.0, 2_800.0, 0.9));
            bell(&mut m, 0.9, r * 4.0, 0.14, 2.0);
            bell(&mut m, 1.15, r * 6.0, 0.11, 2.0);
            m.horn(r, 0.7, 0.4, 2.4, 0.9, 0.05, 0.55);
            m.horn(r * 1.5, 0.75, 0.4, 2.4, 0.9, 0.04, 0.6);
            3.6
        }
        Progress::LevelUp => {
            // A timpani roll swelling: strokes quickening and louder.
            let mut t = 0.0;
            let mut k = 0;
            while t < 0.62 {
                let x = t / 0.62;
                m.foley.strike(
                    t,
                    0.012,
                    0.12 + 0.35 * x,
                    modes(
                        fs,
                        r / 4.0,
                        &[(1.0, 0.9, 1.0), (1.5, 0.6, 0.4), (1.98, 0.4, 0.25)],
                    ),
                );
                t += 0.075 - 0.035 * x + if k % 2 == 0 { 0.004 } else { 0.0 };
                k += 1;
            }
            // The brass chord: root, third, fifth, the octave.
            let at = 0.66;
            for (step, amp, bright) in [
                (0.5, 0.05, 0.55),
                (1.0, 0.07, 0.8),
                (1.25, 0.05, 0.8),
                (1.5, 0.06, 0.85),
                (2.0, 0.05, 0.9),
            ] {
                m.horn(r * step, at, 0.04, at + 1.1, 0.7, amp, bright);
            }
            m.foley.strike(
                at,
                0.015,
                0.7,
                modes(
                    fs,
                    r / 4.0,
                    &[(1.0, 1.1, 1.0), (1.5, 0.7, 0.4), (1.98, 0.45, 0.25)],
                ),
            );
            // Bells cascading up over it, and a shimmer.
            for (k, step) in [1.0f32, 1.25, 1.5, 2.0].into_iter().enumerate() {
                bell(
                    &mut m,
                    at + 0.2 + 0.11 * k as f32,
                    r * 4.0 * step,
                    0.11,
                    1.6,
                );
            }
            let s = m.foley.burst(
                at + 0.2,
                1.4,
                Biquad::bandpass(fs, 6_000.0, 1.2),
                0.012,
                0.5,
            );
            s.grains = 0.9;
            3.6
        }
    };
    m.foley.last(m.len);
    m
}

#[derive(Resource, Default)]
pub struct Progressed {
    played: u64,
    /// The last tier heard of each place's standing (`standing.<place>`).
    standing: HashMap<String, f64>,
}

pub(crate) fn progress_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    players: Query<(), With<Interactor>>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Progressed>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.progress {
        stories.clear();
        return;
    }
    // The greatest of the player's own this frame; a standing by the way it went.
    let mut greatest: Option<Progress> = None;
    for ev in stories.read() {
        if !ev.actor.is_some_and(|a| players.contains(a)) {
            continue;
        }
        let what = if ev.kind == "standing" {
            let was = state
                .standing
                .insert(ev.item.clone(), ev.amount)
                .unwrap_or(UNKNOWN_TIER);
            if ev.amount > was {
                Some(Progress::StandingUp)
            } else if ev.amount < was {
                Some(Progress::StandingDown)
            } else {
                None
            }
        } else {
            Progress::of_story(&ev.kind)
        };
        greatest = greatest.max(what);
    }
    let Some(what) = greatest else {
        return;
    };
    state.played += 1;
    let seed = 0x5052_0000 ^ state.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let sound = progress_sound(fs, what, seed, &mut recordings, wait);
    let id = audio.play(sound, PlayOptions::ui().gain_db(what.gain_db()));
    if !id.is_none() {
        cues.write(AudioCue {
            voice: id,
            position: None,
            name: what.cue().into(),
            loudness: 0.5,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    #[test]
    fn every_moment_sounds_and_the_greater_ones_are_longer() {
        let mut last = 0.0;
        for what in [
            Progress::SkillUp,
            Progress::StandingDown,
            Progress::StandingUp,
            Progress::Learned,
            Progress::Rank,
            Progress::Breakthrough,
            Progress::LevelUp,
        ] {
            let mut recordings = Recordings::default();
            let mut m = progress_sound(FS, what, 3, &mut recordings, false);
            let mut buf = vec![0.0; (5.0 * FS) as usize];
            let n = m.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |p, v| p.max(v.abs()));
            let len = n as f32 / FS;
            assert!(peak > 0.02 && peak < 0.99, "{what:?} {peak}");
            assert!(len >= last && len < 4.0, "{what:?} {len}");
            last = len;
        }
    }

    #[test]
    fn story_kinds_name_moments() {
        assert_eq!(Progress::of_story("level_up"), Some(Progress::LevelUp));
        assert_eq!(Progress::of_story("word_learned"), Some(Progress::Learned));
        assert_eq!(Progress::of_story("take"), None);
        assert!(Progress::LevelUp > Progress::SkillUp);
    }
}
