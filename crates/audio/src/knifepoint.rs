//! Your purse or your life, heard: the RPG's threatening with a knife (`games/rpg/src/
//! threaten.rs`), its story events at the one threatened.
//!
//! * **Cowed** (`threatened`, item `cowed`): Animation's `surrender_down` from standing (no
//!   weapon to lay down): a sharp breath in, the sleeves as the hands go up, one knee down
//!   ([`FIRST_KNEE_AT`]) and the other ([`SECOND_KNEE_AT`]), then quick shallow breaths, the
//!   kneeling clip's four a loop.
//! * **The purse handed over** (`robbed`, item `purse`, the chits as its amount): fumbling
//!   fingers at the belt, the thong tugged loose, the purse held out shaking so the coins chink
//!   in it, more the fuller it is, and slapped into the hand.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::rescue::{kneel, sleeve};
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::winded::breath_sound;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// The RPG's story events and items (`games/rpg/src/threaten.rs`).
pub const THREATENED: &str = "threatened";
pub const COWED: &str = "cowed";
pub const ROBBED: &str = "robbed";
pub const PURSE: &str = "purse";
/// Animation's `surrender_down` (3 s): one knee at 0.6 of it, the other at 0.86.
pub const FIRST_KNEE_AT: f32 = 1.75;
pub const SECOND_KNEE_AT: f32 = 2.55;
/// The kneeling clip's breaths (s apart).
const SHALLOW_S: f32 = 0.75;
/// The purse slapped into the hand.
pub const HANDED_AT: f32 = 1.3;
/// Heard within this, m.
pub const KNIFEPOINT_M: f32 = 14.0;

/// A moment at knifepoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knifepoint {
    Cowed,
    /// The purse handed over, with this many chits in it.
    Purse(u32),
}

impl Knifepoint {
    pub fn of(kind: &str, item: &str, amount: f64) -> Option<Self> {
        match (kind, item) {
            (THREATENED, COWED) => Some(Self::Cowed),
            (ROBBED, PURSE) => Some(Self::Purse(amount.max(0.0) as u32)),
            _ => None,
        }
    }

    pub fn cue(self) -> &'static str {
        match self {
            Self::Cowed => "knifepoint.cowed",
            Self::Purse(_) => "knifepoint.purse",
        }
    }
}

/// A coin chinking against others in the leather.
fn chink(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0015,
        force,
        modes(
            fs,
            rng.range(2_500.0, 3_500.0),
            &[(1.0, 0.03, 1.0), (2.71, 0.014, 0.45), (4.1, 0.008, 0.2)],
        ),
    );
}

/// One moment.
pub(crate) fn knifepoint_sound(
    fs: f32,
    what: Knifepoint,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let (throat, high) = Throat::of_look(seed, look);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4b4e_4946),
    };
    m.len = match what {
        Knifepoint::Cowed => {
            // A sharp breath in.
            if !rec.take(&mut m.foley, "gasp", 0.0, 0.03, 0.6) {
                let b = m
                    .foley
                    .burst(0.0, 0.22, Biquad::bandpass(fs, 1_600.0, 0.9), 0.03, 0.03);
                b.glide = Some((1_300.0, 2_000.0, 0.22));
            }
            sleeve(&mut m.foley, &mut rec, 0.25);
            kneel(&mut m.foley, &mut rec, &mut rng, FIRST_KNEE_AT);
            kneel(&mut m.foley, &mut rec, &mut rng, SECOND_KNEE_AT);
            for at in [FIRST_KNEE_AT, SECOND_KNEE_AT] {
                m.foley.strike(
                    at + 0.02,
                    0.004,
                    0.07,
                    modes(
                        fs,
                        rng.range(110.0, 150.0),
                        &[(1.0, 0.04, 1.0), (2.4, 0.02, 0.4)],
                    ),
                );
            }
            // Kneeling, afraid: quick shallow breaths, a whimper in one.
            let from = SECOND_KNEE_AT + 0.45;
            let breaths = breath_sound(
                fs,
                seed ^ 0x4252,
                rec.recordings,
                wait,
                !high,
                0.5,
                SHALLOW_S,
            );
            let base = if high { 260.0 } else { 140.0 };
            m.lay(from, 0.8, Box::new(breaths));
            m.voice(
                throat,
                base,
                Some(base * 0.85),
                "uh",
                0.2,
                from + 2.0 * SHALLOW_S,
                0.05,
                from + 2.0 * SHALLOW_S + 0.3,
                0.12,
                0.35,
            );
            from + 4.0 * SHALLOW_S
        }
        Knifepoint::Purse(chits) => {
            // Fingers fumbling at the belt, the thong tugged twice and loose.
            sleeve(&mut m.foley, &mut rec, 0.0);
            for at in [0.3, 0.55] {
                let b = m
                    .foley
                    .burst(at, 0.09, Biquad::bandpass(fs, 900.0, 1.1), 0.05, 0.01);
                b.grains = 0.5;
                m.foley
                    .burst(at + 0.06, 0.04, Biquad::lowpass(fs, 500.0, 0.8), 0.1, 0.005);
            }
            // Held out shaking: the coins chink, more the fuller it is.
            let shakes = 3 + (chits as usize).min(30) / 6;
            for k in 0..shakes {
                let at = 0.7 + 0.5 * k as f32 / shakes as f32 + rng.range(0.0, 0.03);
                let force = rng.range(0.05, 0.1);
                chink(&mut m.foley, &mut rng, at, force);
            }
            // Slapped into the hand: the palm, and the coins settling.
            m.foley.strike(
                HANDED_AT,
                0.003,
                0.08,
                modes(
                    fs,
                    rng.range(170.0, 230.0),
                    &[(1.0, 0.035, 1.0), (2.5, 0.015, 0.35)],
                ),
            );
            let b = m.foley.burst(
                HANDED_AT,
                0.06,
                Biquad::lowpass(fs, 1_400.0, 0.7),
                0.035,
                0.003,
            );
            b.grains = 0.4;
            for k in 0..(2 + (chits as usize).min(20) / 5) {
                let at = HANDED_AT + 0.015 + 0.03 * k as f32 + rng.range(0.0, 0.015);
                let force = rng.range(0.08, 0.14);
                chink(&mut m.foley, &mut rng, at, force);
            }
            HANDED_AT + 0.6
        }
    } + 0.3;
    m
}

/// Moments at knifepoint, heard.
#[derive(Resource, Default)]
pub struct Knifepoints {
    played: u64,
    heard: Vec<Knifepoint>,
}

impl Knifepoints {
    /// What has been heard (tests).
    pub fn heard(&self) -> &[Knifepoint] {
        &self.heard
    }
}

/// The one threatened cowed, and the purse handed over (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn knifepoint_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    bodies: Query<&GlobalTransform>,
    looks: Looks,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Knifepoints>,
    mut cues: MessageWriter<AudioCue>,
) {
    let found: Vec<(Entity, Knifepoint)> = stories
        .read()
        .filter_map(|s| Some((s.target?, Knifepoint::of(&s.kind, &s.item, s.amount)?)))
        .collect();
    if found.is_empty() || !audio.is_running() || !settings.cutpurse {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (who, what) in found {
        let Ok(gt) = bodies.get(who) else {
            continue;
        };
        let feet = gt.translation();
        if feet.distance(ears) > f64::from(KNIFEPOINT_M) {
            continue;
        }
        state.played += 1;
        let seed = 0x4b4e_0000 ^ state.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let look = look_of(&looks, who);
        let m = knifepoint_sound(fs, what, seed, look, &mut recordings, wait);
        let at = feet + DVec3::Y * if what == Knifepoint::Cowed { 0.8 } else { 1.05 };
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(at)
                .range(1.0, KNIFEPOINT_M)
                .gain_db(5.0)
                .reverb(0.12),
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
    fn the_knees_go_down_and_the_purse_chinks_into_the_hand() {
        let mut rec = Recordings::default();
        for (what, at) in [
            (Knifepoint::Cowed, FIRST_KNEE_AT),
            (Knifepoint::Purse(12), HANDED_AT),
        ] {
            let mut m = knifepoint_sound(FS, what, 9, Some((1.0, 40.0)), &mut rec, false);
            let mut buf = vec![0.0f32; (8.0 * FS) as usize];
            let n = m.fill(&mut buf);
            assert!(n < buf.len(), "{what:?} never ends");
            let peak = |a: f32, b: f32| {
                buf[(a * FS) as usize..(b * FS) as usize]
                    .iter()
                    .fold(0.0f32, |x, v| x.max(v.abs()))
            };
            let all = peak(0.0, n as f32 / FS);
            assert!(all > 0.003 && all < 0.99, "{what:?} {all}");
            assert!(peak(at, at + 0.1) > 0.002, "{what:?} nothing at {at}");
        }
        assert_eq!(Knifepoint::of("robbed", "", 20.0), None);
    }
}
