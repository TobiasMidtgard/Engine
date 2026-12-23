//! Greetings heard: Animation's `shake_hands` and `embrace` (`build/humanoid/greet.rs`), fired
//! on both people in the same frame, heard once for the pair between them.
//!
//! * **A handshake** ([`HANDSHAKE_S`]): the sleeve as the hand comes out, the palms meeting
//!   ([`CLASP_AT`]), the three pumps ([`PUMPS`]) as a grip rubbing and the cuffs shaking, and
//!   the sleeve as it comes back ([`LET_GO_AT`]).
//! * **An embrace** ([`EMBRACE_S`]): the coats rustling as the arms open and close round, the
//!   chests meeting, two pats on the back ([`PATS`]) through the cloth, a breath out, and the
//!   clothes as they let go.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationTrigger;

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::rescue::sleeve;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Animation's triggers and times (s) in its clips (`build/humanoid/greet.rs`).
pub const SHAKE_HANDS: &str = "shake_hands";
pub const EMBRACE: &str = "embrace";
pub const HANDSHAKE_S: f32 = 3.0;
pub const EMBRACE_S: f32 = 3.8;
pub const CLASP_AT: f32 = 0.75;
pub const PUMPS: [f32; 3] = [1.0, 1.25, 1.5];
pub const LET_GO_AT: f32 = 2.3;
pub const PATS: [f32; 2] = [1.75, 2.2];
/// The arms closed round, and opening again (s).
const HELD_AT: f32 = 1.05;
const OPEN_AT: f32 = 2.75;
/// Two people this close greeting in the same frame are one greeting (m).
const PAIR_M: f64 = 1.6;
/// Heard within this, m.
pub const GREET_M: f32 = 14.0;

/// A greeting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Greeting {
    Handshake,
    Embrace,
}

impl Greeting {
    pub fn of(name: &str) -> Option<Self> {
        match name {
            SHAKE_HANDS => Some(Self::Handshake),
            EMBRACE => Some(Self::Embrace),
            _ => None,
        }
    }

    pub fn cue(self) -> &'static str {
        match self {
            Self::Handshake => "greet.handshake",
            Self::Embrace => "greet.embrace",
        }
    }
}

/// Hands on cloth: a pat or a palm laid on a back.
fn pat(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.004,
        force,
        modes(
            fs,
            rng.range(140.0, 190.0),
            &[(1.0, 0.05, 1.0), (2.3, 0.02, 0.35)],
        ),
    );
    let b = f.burst(
        at,
        0.07,
        Biquad::lowpass(fs, 1_100.0, 0.7),
        0.5 * force,
        0.003,
    );
    b.grains = 0.3;
}

/// One greeting.
pub(crate) fn greet_sound(
    fs: f32,
    what: Greeting,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4752_4545),
    };
    m.len = match what {
        Greeting::Handshake => {
            sleeve(&mut m.foley, &mut rec, 0.2);
            // The palms meeting: a soft smack and the fingers closing.
            m.foley.strike(
                CLASP_AT,
                0.0015,
                0.06,
                modes(
                    fs,
                    rng.range(320.0, 420.0),
                    &[(1.0, 0.02, 1.0), (2.4, 0.01, 0.4)],
                ),
            );
            let b = m.foley.burst(
                CLASP_AT,
                0.06,
                Biquad::bandpass(fs, 1_800.0, 0.9),
                0.03,
                0.002,
            );
            b.grains = 0.4;
            // The pumps: the grip rubbing, the cuffs shaking.
            for at in PUMPS {
                let b = m.foley.burst(
                    at - 0.1,
                    0.16,
                    Biquad::bandpass(fs, rng.range(1_900.0, 2_600.0), 0.7),
                    0.012,
                    0.06,
                );
                b.grains = 0.5;
                pat(&mut m.foley, &mut rng, at, 0.012);
            }
            sleeve(&mut m.foley, &mut rec, LET_GO_AT);
            HANDSHAKE_S + 0.3
        }
        Greeting::Embrace => {
            // The arms opening and closing round: both coats.
            sleeve(&mut m.foley, &mut rec, 0.35);
            sleeve(&mut m.foley, &mut rec, 0.7);
            // The chests meeting.
            m.foley.strike(
                HELD_AT,
                0.01,
                0.05,
                modes(
                    fs,
                    rng.range(85.0, 110.0),
                    &[(1.0, 0.06, 1.0), (2.1, 0.03, 0.3)],
                ),
            );
            rec.take(&mut m.foley, "cloth", HELD_AT - 0.05, 0.012, 0.6);
            for at in PATS {
                pat(&mut m.foley, &mut rng, at, 0.09);
            }
            // A breath out, glad of it.
            if !rec.take(&mut m.foley, "exhale", 2.35, 0.01, 0.8) {
                let b = m
                    .foley
                    .burst(2.35, 0.6, Biquad::bandpass(fs, 900.0, 0.8), 0.02, 0.15);
                b.glide = Some((950.0, 700.0, 0.8));
            }
            sleeve(&mut m.foley, &mut rec, OPEN_AT);
            EMBRACE_S + 0.3
        }
    };
    m
}

/// Greetings heard.
#[derive(Resource, Default)]
pub struct Greetings {
    played: u64,
    heard: Vec<Greeting>,
}

impl Greetings {
    /// What has been heard (tests).
    pub fn heard(&self) -> &[Greeting] {
        &self.heard
    }
}

/// Handshakes and embraces, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn greet_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<&GlobalTransform>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Greetings>,
    mut cues: MessageWriter<AudioCue>,
) {
    // This frame's greetings, the pair's sides joined.
    let mut found: Vec<(Greeting, DVec3, u32)> = Vec::new();
    for t in triggers.read() {
        let Some(what) = Greeting::of(&t.name) else {
            continue;
        };
        let Ok(gt) = bodies.get(t.entity) else {
            continue;
        };
        let p = gt.translation();
        match found
            .iter_mut()
            .find(|(w, at, n)| *w == what && *n == 1 && at.distance(p) <= PAIR_M)
        {
            Some((_, at, n)) => {
                *at = (*at + p) * 0.5;
                *n = 2;
            }
            None => found.push((what, p, 1)),
        }
    }
    if found.is_empty() || !audio.is_running() || !settings.talk {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (what, feet, _) in found {
        if feet.distance(ears) > f64::from(GREET_M) {
            continue;
        }
        state.played += 1;
        let seed = 0x4752_0000 ^ state.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = greet_sound(fs, what, seed, &mut recordings, wait);
        let at = feet + DVec3::Y * 1.15;
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(at)
                .range(1.0, GREET_M)
                .gain_db(6.0)
                .reverb(0.15),
        );
        if !id.is_none() {
            state.heard.push(what);
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.03,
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
    fn a_handshake_claps_and_an_embrace_pats_and_both_end() {
        let mut rec = Recordings::default();
        for (what, at) in [
            (Greeting::Handshake, CLASP_AT),
            (Greeting::Embrace, PATS[0]),
        ] {
            let mut m = greet_sound(FS, what, 4, &mut rec, false);
            let mut buf = vec![0.0f32; (6.0 * FS) as usize];
            let n = m.fill(&mut buf);
            assert!(n < buf.len(), "{what:?} never ends");
            let peak = |a: f32, b: f32| {
                buf[(a * FS) as usize..(b * FS) as usize]
                    .iter()
                    .fold(0.0f32, |x, v| x.max(v.abs()))
            };
            let all = peak(0.0, n as f32 / FS);
            assert!(all > 0.003 && all < 0.99, "{what:?} {all}");
            assert!(peak(at, at + 0.08) > 0.003, "{what:?} nothing at {at}");
        }
    }
}
