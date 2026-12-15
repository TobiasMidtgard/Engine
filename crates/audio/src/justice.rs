//! Bouts and the law, heard. The story's bouts (`engine_script::bout`), cases
//! (`engine_script::case`) and purgation (`engine_script::purge`) say their moments as story
//! words; the referee's calls, the reeve's sentence and the oaths are said by
//! [`crate::speech`], and this is everything around them:
//!
//! * **bout_start**: the referee's staff knocked twice on the ground, and the onlookers round
//!   the ring (people standing near) go "ooh" and cheer the fighters on.
//! * **bout_over** (the item `bout.<how>`): a staff knock, then the onlookers: a cheer and
//!   applause for a fair win, laughter at one who ran or stepped out, booing at a foul, a gasp
//!   at a death.
//! * **accused**: the one named, put in the lockup: the iron door slammed, the key turned in it,
//!   the keys jingling away.
//! * **released**: the keys, the lock drawn, the door creaking open.
//! * **punished** (the item the crime, sentenced as `case.rs` sentences it): the stocks or the
//!   pillory clapped shut on the neck and wrists with the onlookers jeering and a cabbage or two
//!   thrown (the pillory with the false wares burning before it); a flogging, lash after lash;
//!   a fine counted out in coins; a hanging, a chapel bell tolling over a hushed crowd.
//! * **purged**: a chapel bell struck once and a murmur of relief; **purge_failed** the reeve's
//!   staff knocked once and a grumble;
//!   **penance** (the slanderer unsaying the word in church) a hush and a soft bell.
//!
//! The onlookers are only heard where there are people to be them (more louder).

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{Appearance, StoryEvent};

use crate::bells::{Bell, BellSound, Ringing};
use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// These moments are heard this far, m.
pub const HEARD_M: f32 = 50.0;
/// People this near count as onlookers, m.
pub const ONLOOK_M: f64 = 16.0;

/// How a bout ended, as the onlookers take it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoutEnd {
    /// A fair win.
    Won,
    /// One ran, or stepped out of the ring.
    Ran,
    /// A foul.
    Foul,
    /// A fighter killed.
    Killed,
    /// Stopped.
    Stopped,
}

impl BoutEnd {
    fn of(item: &str) -> Self {
        let how = item.strip_prefix("bout.").unwrap_or(item);
        match how {
            "fled" | "left" => BoutEnd::Ran,
            h if h.starts_with("foul") => BoutEnd::Foul,
            "killed" => BoutEnd::Killed,
            "stopped" => BoutEnd::Stopped,
            _ => BoutEnd::Won,
        }
    }
}

/// A sentence, as `case.rs` passes it for the crime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sentence {
    Stocks,
    /// The pillory, the false wares burnt before it.
    Pillory,
    Flogged,
    Fined,
    Hanged,
}

impl Sentence {
    fn of(crime: &str) -> Self {
        match crime {
            "murder" => Sentence::Hanged,
            "assault" => Sentence::Flogged,
            "trespass" => Sentence::Fined,
            "false_wares" => Sentence::Pillory,
            _ => Sentence::Stocks,
        }
    }
}

/// A moment of a bout or the law.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Justice {
    BoutStart,
    BoutOver(BoutEnd),
    Accused,
    Released,
    Punished(Sentence),
    Purged,
    PurgeFailed,
    Penance,
}

impl Justice {
    pub fn of_story(kind: &str, item: &str) -> Option<Self> {
        Some(match kind {
            "bout_start" => Justice::BoutStart,
            "bout_over" => Justice::BoutOver(BoutEnd::of(item)),
            "accused" => Justice::Accused,
            "released" => Justice::Released,
            "punished" => Justice::Punished(Sentence::of(item)),
            "purged" => Justice::Purged,
            "purge_failed" => Justice::PurgeFailed,
            "penance" => Justice::Penance,
            _ => return None,
        })
    }

    fn cue(self) -> &'static str {
        match self {
            Justice::BoutStart => "justice.bout_start",
            Justice::BoutOver(_) => "justice.bout_over",
            Justice::Accused => "justice.accused",
            Justice::Released => "justice.released",
            Justice::Punished(_) => "justice.punished",
            Justice::Purged => "justice.purged",
            Justice::PurgeFailed => "justice.purge_failed",
            Justice::Penance => "justice.penance",
        }
    }
}

/// The referee's staff knocked on the ground.
fn staff(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.006,
        0.5 * force,
        modes(
            fs,
            rng.range(95.0, 120.0),
            &[(1.0, 0.08, 1.0), (2.2, 0.04, 0.3)],
        ),
    );
    f.strike(
        at,
        0.001,
        0.12 * force,
        modes(
            fs,
            rng.range(650.0, 850.0),
            &[(1.0, 0.03, 1.0), (2.6, 0.015, 0.3)],
        ),
    );
    let b = f.burst(
        at,
        0.05,
        Biquad::bandpass(fs, 1_200.0, 0.7),
        0.04 * force,
        0.05,
    );
    b.grains = 0.5;
}

/// A lash: the whistle of it coming down and its crack.
fn lash(f: &mut Foley, rng: &mut Noise, at: f32) {
    let fs = f.fs;
    f.whoosh(at - 0.16, 0.16, 500.0, 2_400.0, 0.06);
    let b = f.burst(
        at,
        0.02,
        Biquad::bandpass(fs, rng.range(2_200.0, 3_200.0), 0.8),
        0.3,
        0.02,
    );
    b.grains = 0.3;
    f.strike(
        at + 0.002,
        0.004,
        0.25,
        modes(fs, rng.range(160.0, 220.0), &[(1.0, 0.05, 1.0)]),
    );
}

/// Something soft and rotten thrown, landing.
fn splat(f: &mut Foley, rng: &mut Noise, at: f32) {
    let fs = f.fs;
    f.whoosh(at - 0.25, 0.25, 300.0, 900.0, 0.02);
    f.strike(
        at,
        0.012,
        0.35,
        modes(
            fs,
            rng.range(120.0, 170.0),
            &[(1.0, 0.04, 1.0), (1.7, 0.03, 0.4)],
        ),
    );
    let b = f.burst(at, 0.12, Biquad::lowpass(fs, 1_400.0, 0.8), 0.12, 0.03);
    b.grains = 0.6;
}

/// The heavy board of the stocks or the pillory let down and pinned.
fn clapped_shut(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32) {
    let fs = f.fs;
    crate::shops::hinge(f, rng, at - 0.5, 0.45, 0.04);
    f.strike(
        at,
        0.005,
        0.8,
        modes(
            fs,
            rng.range(150.0, 190.0),
            &[(1.0, 0.12, 1.0), (2.3, 0.06, 0.4), (4.1, 0.03, 0.15)],
        ),
    );
    if !rec.take(f, "lock", at + 0.4, 0.06, 0.6) {
        crate::shops::tap(f, rng, at + 0.4, 1.0);
    }
}

/// The onlookers: a recorded crowd `species` at `at`, louder for more, else nothing.
fn crowd(f: &mut Foley, rec: &mut Rec, species: &str, at: f32, many: f32, max_s: f32) {
    let rms = (0.012 + 0.005 * many).min(0.06);
    rec.take(f, species, at, rms, max_s);
}

/// One moment, put together; `many` the onlookers near.
pub(crate) fn justice_sound(
    fs: f32,
    what: Justice,
    many: usize,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4a55_5354),
    };
    let crowded = many >= 2;
    let n = many as f32;
    let f = &mut m.foley;
    let len = match what {
        Justice::BoutStart => {
            staff(f, &mut rng, 0.0, 1.0);
            staff(f, &mut rng, 0.45, 0.9);
            if crowded {
                crowd(f, &mut rec, "crowd_ooh", 0.7, n, 2.0);
                crowd(f, &mut rec, "crowd_cheer", 1.6, n, 3.0);
                4.8
            } else {
                1.2
            }
        }
        Justice::BoutOver(end) => {
            staff(f, &mut rng, 0.0, 0.9);
            if crowded {
                match end {
                    BoutEnd::Won => {
                        crowd(f, &mut rec, "crowd_cheer", 0.2, n, 3.0);
                        crowd(f, &mut rec, "applause", 0.6, n * 0.8, 4.5);
                    }
                    BoutEnd::Ran => {
                        crowd(f, &mut rec, "crowd_laugh", 0.2, n, 3.0);
                        crowd(f, &mut rec, "applause", 1.4, n * 0.4, 2.5);
                    }
                    BoutEnd::Foul => crowd(f, &mut rec, "crowd_grumble", 0.2, n * 1.2, 3.5),
                    BoutEnd::Killed => crowd(f, &mut rec, "crowd_gasp", 0.1, n, 2.5),
                    BoutEnd::Stopped => crowd(f, &mut rec, "crowd_murmur", 0.2, n, 3.0),
                }
                5.4
            } else {
                1.0
            }
        }
        Justice::Accused => {
            if !rec.take(f, "gate_slam", 0.0, 0.07, 1.6) {
                f.strike(
                    0.0,
                    0.004,
                    0.7,
                    modes(
                        fs,
                        rng.range(140.0, 170.0),
                        &[(1.0, 0.5, 1.0), (2.7, 0.3, 0.5), (5.2, 0.2, 0.3)],
                    ),
                );
            }
            if !rec.take(f, "lock", 1.0, 0.06, 0.6) {
                crate::shops::tap(f, &mut rng, 1.0, 1.0);
            }
            rec.take(f, "key_jingle", 1.6, 0.04, 1.0);
            2.8
        }
        Justice::Released => {
            rec.take(f, "key_jingle", 0.0, 0.04, 0.9);
            if !rec.take(f, "unlock", 0.6, 0.04, 1.0) {
                crate::shops::tap(f, &mut rng, 0.7, 1.0);
            }
            crate::shops::hinge(f, &mut rng, 1.5, 1.2, 0.05);
            3.0
        }
        Justice::Punished(s) => match s {
            Sentence::Stocks | Sentence::Pillory => {
                clapped_shut(f, &mut rng, &mut rec, 0.6);
                let mut end = 2.0;
                if s == Sentence::Pillory {
                    rec.take(f, "fire", 1.2, 0.02, 4.0);
                    end = 5.4;
                }
                if crowded {
                    crowd(f, &mut rec, "crowd_laugh", 1.4, n, 3.0);
                    crowd(f, &mut rec, "crowd_grumble", 2.2, n, 3.0);
                    splat(f, &mut rng, 2.6);
                    if many >= 4 {
                        splat(f, &mut rng, 3.7);
                    }
                    end = 5.6;
                }
                end
            }
            Sentence::Flogged => {
                let mut t = 0.4;
                for _ in 0..6 {
                    lash(f, &mut rng, t);
                    t += rng.range(0.9, 1.2);
                }
                if crowded {
                    crowd(f, &mut rec, "crowd_ooh", 0.5, n, 2.0);
                    crowd(f, &mut rec, "crowd_murmur", 3.0, n * 0.6, 3.0);
                }
                t + 0.6
            }
            Sentence::Fined => {
                if !rec.take(f, "coins", 0.0, 0.04, 2.5) {
                    for k in 0..6 {
                        f.strike(
                            0.15 * k as f32,
                            0.0005,
                            0.08,
                            modes(
                                fs,
                                rng.range(3_000.0, 4_200.0),
                                &[(1.0, 0.12, 1.0), (2.7, 0.06, 0.4)],
                            ),
                        );
                    }
                }
                2.6
            }
            Sentence::Hanged => {
                if crowded {
                    crowd(f, &mut rec, "crowd_murmur", 0.0, n * 0.5, 6.0);
                }
                m.lay(
                    0.5,
                    0.8,
                    Box::new(BellSound::new(fs, Bell::CHAPEL, Ringing::Toll(3), seed)),
                );
                9.0
            }
        },
        Justice::Purged => {
            if crowded {
                crowd(f, &mut rec, "crowd_murmur", 0.6, n, 3.0);
            }
            m.lay(
                0.0,
                0.7,
                Box::new(BellSound::new(fs, Bell::CHAPEL, Ringing::Once, seed)),
            );
            4.5
        }
        Justice::PurgeFailed => {
            // The reeve's staff knocked once: it holds.
            staff(f, &mut rng, 0.0, 0.8);
            if crowded {
                crowd(f, &mut rec, "crowd_grumble", 0.3, n, 3.0);
                3.6
            } else {
                1.0
            }
        }
        Justice::Penance => {
            if crowded {
                crowd(f, &mut rec, "crowd_murmur", 0.0, n * 0.4, 2.5);
            }
            m.lay(
                1.2,
                0.35,
                Box::new(BellSound::new(fs, Bell::CHAPEL, Ringing::Once, seed)),
            );
            4.2
        }
    };
    m.len = len;
    m.foley.last(len);
    m
}

/// Bouts and the law lately heard.
#[derive(Resource, Default)]
pub struct Justices {
    played: u64,
}

/// Bouts and the law, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn justice_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    people: Query<(Entity, &GlobalTransform), With<Appearance>>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Justices>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.justice {
        stories.clear();
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let ears = audio.listener_position();
    let mut heard: Vec<Justice> = Vec::new();
    for ev in stories.read() {
        let Some(what) = Justice::of_story(&ev.kind, &ev.item) else {
            continue;
        };
        if heard.contains(&what) {
            continue;
        }
        let Some(at) = ev
            .actor
            .and_then(|e| places.get(e).ok())
            .map(|t| t.translation())
        else {
            continue;
        };
        if at.distance(ears) > HEARD_M as f64 {
            continue;
        }
        heard.push(what);
        let many = people
            .iter()
            .filter(|(e, t)| {
                Some(*e) != ev.actor
                    && Some(*e) != ev.target
                    && t.translation().distance(at) < ONLOOK_M
            })
            .count();
        state.played += 1;
        let seed = 0x4a55_0000 ^ state.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let sound = justice_sound(fs, what, many, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(sound),
            PlayOptions::at(at + DVec3::Y)
                .range(3.0, HEARD_M)
                .gain_db(3.0)
                .reverb(0.3),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.6,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn every_moment_of_bouts_and_the_law_sounds_and_ends() {
        let mut recordings = Recordings::default();
        let all = [
            Justice::BoutStart,
            Justice::BoutOver(BoutEnd::Won),
            Justice::BoutOver(BoutEnd::Foul),
            Justice::Accused,
            Justice::Released,
            Justice::Punished(Sentence::Stocks),
            Justice::Punished(Sentence::Pillory),
            Justice::Punished(Sentence::Flogged),
            Justice::Punished(Sentence::Fined),
            Justice::Punished(Sentence::Hanged),
            Justice::Purged,
            Justice::PurgeFailed,
            Justice::Penance,
        ];
        for what in all {
            for many in [0, 5] {
                let mut s = justice_sound(48_000.0, what, many, 3, &mut recordings, false);
                let mut x = Vec::new();
                let mut buf = vec![0.0; 1024];
                loop {
                    let n = s.fill(&mut buf);
                    x.extend_from_slice(&buf[..n]);
                    if n < buf.len() {
                        break;
                    }
                }
                let secs = x.len() as f32 / 48_000.0;
                let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                assert!((0.5..10.0).contains(&secs), "{what:?} {secs}");
                assert!(peak > 0.005 && peak < 1.0, "{what:?} {many} peak {peak}");
            }
        }
    }

    #[test]
    fn the_story_words_name_the_moments() {
        assert_eq!(
            Justice::of_story("bout_over", "bout.foul_blade"),
            Some(Justice::BoutOver(BoutEnd::Foul))
        );
        assert_eq!(
            Justice::of_story("bout_over", "bout.yielded"),
            Some(Justice::BoutOver(BoutEnd::Won))
        );
        assert_eq!(
            Justice::of_story("bout_over", "bout.left"),
            Some(Justice::BoutOver(BoutEnd::Ran))
        );
        assert_eq!(
            Justice::of_story("punished", "false_wares"),
            Some(Justice::Punished(Sentence::Pillory))
        );
        assert_eq!(
            Justice::of_story("punished", "theft"),
            Some(Justice::Punished(Sentence::Stocks))
        );
        assert_eq!(Justice::of_story("danger", ""), None);
    }
}
