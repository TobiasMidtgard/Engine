//! A house frame raised by the neighbours (NPC AI's raising: story words `heave` and `raised`,
//! the master the actor), heard:
//!
//! * **A heave** (`heave`, one on each of the master's calls): the crew shouting together as
//!   they thrust, the bent's joints and timbers groaning as it comes up a little, the ropes
//!   creaking taut from the far side, the pikes biting the wood and boots scuffing for a grip.
//!   Later heaves (the bent nearer upright) groan less and the shout is surer.
//! * **The bent upright** (`raised`): the posts dropping onto the sills with a deep wooden
//!   thump, the joints settling, and a few of the crew calling out, pleased.
//!
//! The rest of the day is heard where it already was: carrying the timbers (`lift`,
//! `set_down`), hewing (`axe`, `chop`), pegging (`hammer`), the pikes (`fend_off`), the cheer
//! and the toast at the topping out, the master's calls as barks.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::modes;
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A raising is heard within this, m.
pub const RAISING_M: f64 = 70.0;
/// Heaves to bring a bent upright (NPC AI's `HEAVES`).
pub const HEAVES: u32 = 9;
/// Voices in the crew's shout.
const SHOUTERS: usize = 6;

/// A moment of a raising.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Raise {
    /// A heave, `up` 0..1 how far up the bent is already.
    Heave { up: f32 },
    /// The bent upright.
    Raised,
}

impl Raise {
    pub fn cue(self) -> &'static str {
        match self {
            Raise::Heave { .. } => "raising.heave",
            Raise::Raised => "raising.raised",
        }
    }
}

/// Timber groaning: a joint creaking under load.
fn groan(m: &mut MomentSound, rec: &mut Rec, rng: &mut Noise, at: f32, amp: f32) {
    let fs = m.fs;
    if !rec.take(&mut m.foley, "plank_creak", at, 0.02 * amp, 0.8) {
        let rate = rng.range(25.0, 40.0);
        m.foley.squeal(
            at,
            (0.6 * rate) as u32,
            rate,
            0.06 * amp,
            modes(
                fs,
                rng.range(140.0, 220.0),
                &[(1.0, 0.06, 1.0), (2.3, 0.04, 0.5), (3.9, 0.02, 0.2)],
            ),
        );
    }
}

/// A heavy knock of wood.
fn knock(m: &mut MomentSound, rng: &mut Noise, at: f32, hz: f32, force: f32) {
    let fs = m.fs;
    m.foley.strike(
        at,
        0.003,
        force,
        modes(
            fs,
            hz * rng.range(0.92, 1.08),
            &[(1.0, 0.08, 1.0), (2.2, 0.05, 0.5), (3.8, 0.025, 0.25)],
        ),
    );
}

/// A raising's moment.
pub(crate) fn raise_sound(
    fs: f32,
    what: Raise,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5241_4953),
    };
    let len = match what {
        Raise::Heave { up } => {
            // The crew shouting together as they thrust, a little ragged.
            let sure = 0.7 + 0.3 * up;
            for k in 0..SHOUTERS {
                let (throat, woman) = Throat::of(seed.wrapping_add(k as u64 * 6_007 + 1));
                let base = if woman && k % 3 == 0 {
                    rng.range(230.0, 270.0)
                } else {
                    rng.range(115.0, 145.0)
                };
                let late = rng.range(0.0, 0.09);
                let hz = base * rng.range(1.4, 1.7);
                m.voice(
                    throat,
                    hz,
                    Some(hz * 0.85),
                    if rng.chance(0.5) { "uh" } else { "ah" },
                    0.5 + 0.3 * sure,
                    late,
                    0.015,
                    late + rng.range(0.2, 0.3),
                    0.06,
                    0.6 / (SHOUTERS as f32).sqrt(),
                );
            }
            // The pikes biting the wood, the boots scuffing for a grip.
            for k in 0..3 {
                knock(&mut m, &mut rng, 0.03 + 0.04 * k as f32, 260.0, 0.08);
            }
            for k in 0..2 {
                rec.take(&mut m.foley, "grit", 0.05 + 0.1 * k as f32, 0.012, 0.25);
            }
            // The ropes creaking taut, the timbers groaning as it comes up.
            if !rec.take(&mut m.foley, "rope_creak", 0.1, 0.02, 0.9) {
                let rate = rng.range(50.0, 80.0);
                m.foley.squeal(
                    0.1,
                    (0.5 * rate) as u32,
                    rate,
                    0.03,
                    modes(fs, rng.range(500.0, 700.0), &[(1.0, 0.03, 1.0)]),
                );
            }
            groan(&mut m, &mut rec, &mut rng, 0.2, 1.2 - 0.6 * up);
            if up < 0.6 {
                groan(&mut m, &mut rec, &mut rng, 0.75, 0.8 - 0.6 * up);
            }
            1.9
        }
        Raise::Raised => {
            // The posts dropping onto the sills: a deep wooden thump, the joints settling.
            knock(&mut m, &mut rng, 0.0, 85.0, 0.5);
            knock(&mut m, &mut rng, 0.015, 240.0, 0.25);
            knock(&mut m, &mut rng, 0.09, 95.0, 0.3);
            let b = m
                .foley
                .burst(0.0, 0.25, Biquad::lowpass(fs, 700.0, 0.7), 0.06, 0.004);
            b.grains = 0.4;
            groan(&mut m, &mut rec, &mut rng, 0.25, 0.6);
            for k in 0..3 {
                let hz = rng.range(300.0, 420.0);
                knock(&mut m, &mut rng, 0.35 + 0.12 * k as f32, hz, 0.05);
            }
            // A few of the crew, pleased: "hey!", "there!".
            for k in 0..3 {
                let (throat, woman) = Throat::of(seed.wrapping_add(k as u64 * 4_001 + 9));
                let base = if woman {
                    rng.range(220.0, 260.0)
                } else {
                    rng.range(115.0, 140.0)
                };
                let at = 0.6 + rng.range(0.0, 0.5);
                let hz = base * rng.range(1.5, 1.8);
                m.voice(
                    throat,
                    hz,
                    Some(hz * rng.range(0.8, 1.15)),
                    if k == 1 { "eh" } else { "ah" },
                    0.6,
                    at,
                    0.02,
                    at + rng.range(0.25, 0.4),
                    0.1,
                    0.4,
                );
            }
            1.9
        }
    };
    m.len = len;
    m.foley.last(len);
    m
}

/// A raising heard.
#[derive(Resource, Default)]
pub struct Raisings {
    played: u64,
    /// Heaves of the bent going up so far (the bent, how many).
    heaves: Vec<(String, f64, u32)>,
}

/// A raising heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn raising_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<Raisings>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    let mut moments: Vec<(DVec3, Raise, Option<Entity>)> = Vec::new();
    for ev in stories.read() {
        let what = match ev.kind.as_str() {
            "heave" => {
                // Counted per plot and bent: how far up it is.
                let n = match st
                    .heaves
                    .iter_mut()
                    .find(|h| h.0 == ev.place && h.1 == ev.amount)
                {
                    Some(h) => {
                        h.2 += 1;
                        h.2
                    }
                    None => {
                        st.heaves.retain(|h| h.0 != ev.place);
                        st.heaves.push((ev.place.clone(), ev.amount, 1));
                        1
                    }
                };
                Raise::Heave {
                    up: (n.saturating_sub(1) as f32 / HEAVES as f32).min(1.0),
                }
            }
            "raised" => {
                st.heaves.retain(|h| h.0 != ev.place);
                Raise::Raised
            }
            _ => continue,
        };
        let Some(p) = ev.actor.and_then(|e| places.get(e).ok()) else {
            continue;
        };
        moments.push((p.translation(), what, ev.actor));
    }
    if !audio.is_running() || !settings.raising {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (p, what, who) in moments {
        if p.distance(ears) > RAISING_M {
            continue;
        }
        st.played += 1;
        let seed = 0x5249_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = raise_sound(fs, what, seed, &mut recordings, wait);
        let at = p + DVec3::Y * 1.2;
        let mut opts = PlayOptions::at(at)
            .range(3.0, RAISING_M as f32)
            .gain_db(6.0)
            .reverb(0.15);
        if let Some(e) = who {
            opts = opts.follow(e);
        }
        let id = audio.play_boxed(Box::new(m), opts);
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.3,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn every_raising_moment_is_heard_ends_and_none_clip() {
        let mut rec = Recordings::default();
        for what in [
            Raise::Heave { up: 0.0 },
            Raise::Heave { up: 0.9 },
            Raise::Raised,
        ] {
            for seed in [3, 8, 21] {
                let mut m = raise_sound(48_000.0, what, seed, &mut rec, false);
                let mut buf = vec![0.0f32; 48_000 * 5];
                let n = m.fill(&mut buf);
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(n > 0 && n < buf.len(), "{what:?} ends");
                assert!(peak > 0.01 && peak < 1.0, "{what:?} peak {peak}");
            }
        }
    }
}
