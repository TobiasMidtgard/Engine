//! Legs that can't hold, heard: a knee wounded past bearing, or a leg cut off, drops the body
//! onto that knee (Animation's `wounds.rs`, from the combat module's [`BodyInjuries`]), and it
//! goes on dragging itself along on it, or walking on both knees with both legs gone.
//!
//! * **The leg giving out**: the knee knocking down hard under the body's weight, the gear on
//!   it rattling, the clothes; a hamstrung fighter's cry is the fight voices'.
//! * **Dragging on one knee**: a hitch every [`LEG_DRAG_STRIDE`] it goes, the knee thumping
//!   down and the dead leg scraping after it, now and then a grunt of effort.
//! * **On both knees**: a pair of knee steps every [`KNEE_WALK_STRIDE`].
//!
//! Its pace is Animation's `speed` parameter where there is one, else how fast it moves.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, Ragdoll};
use engine_world::combat::{BodyInjuries, BodyZone};

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::modes;
use crate::recordings::Recordings;
use crate::rescue::scuff;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A knee wound this bad can't hold the leg (Animation's `wounds::LEG_GIVES_OUT`, the combat
/// module's `rules::LEG_GIVES_OUT`).
pub const LEG_GIVES_OUT: f32 = 0.6;
/// One hitch of the knee drag every this far, and a pair of knee steps every this far (m,
/// Animation's `build/humanoid.rs`).
pub const LEG_DRAG_STRIDE: f64 = 0.35;
pub const KNEE_WALK_STRIDE: f64 = 0.4;
/// Heard within this, m.
pub const HOBBLED_M: f32 = 25.0;
/// Faster than this is a body carried or flung, not dragging itself (m/s).
const MOST_MPS: f64 = 3.0;

/// A moment heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hobbled {
    /// A leg gone out from under it.
    GivesOut,
    /// One hitch along on a knee; `strain` with a grunt.
    Hitch { strain: bool },
    /// A pair of steps on both knees.
    KneeSteps,
}

impl Hobbled {
    pub fn cue(self) -> &'static str {
        match self {
            Self::GivesOut => "hobbled.gives_out",
            Self::Hitch { .. } => "hobbled.hitch",
            Self::KneeSteps => "hobbled.knee_steps",
        }
    }
}

/// Which legs can't hold (left, right).
pub fn legs_out(inj: &BodyInjuries) -> [bool; 2] {
    use BodyZone::*;
    let legs = [[ThighL, KneeL, ShinL], [ThighR, KneeR, ShinR]];
    legs.map(|[thigh, knee, shin]| {
        [thigh, knee, shin].iter().any(|z| inj.get(*z).severed)
            || inj.get(knee).wound >= LEG_GIVES_OUT
    })
}

/// One moment.
pub(crate) fn hobbled_sound(
    fs: f32,
    what: Hobbled,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x484f_4242),
    };
    let knee = |m: &mut MomentSound, rng: &mut Noise, at: f32, force: f32| {
        m.foley.strike(
            at,
            0.006,
            force,
            modes(
                fs,
                rng.range(95.0, 135.0),
                &[(1.0, 0.06, 1.0), (2.4, 0.03, 0.4)],
            ),
        );
        let b = m.foley.burst(
            at,
            0.08,
            Biquad::lowpass(fs, 900.0, 0.7),
            force * 0.3,
            0.004,
        );
        b.grains = 0.5;
    };
    m.len = match what {
        Hobbled::GivesOut => {
            if !rec.take(&mut m.foley, "kneel", 0.0, 0.03, 0.5) {
                knee(&mut m, &mut rng, 0.02, 0.3);
            }
            knee(&mut m, &mut rng, 0.02, 0.18);
            // Buckles and gear jolted.
            for _ in 0..(3 + (rng.next_u32() % 3) as usize) {
                let at = rng.range(0.03, 0.2);
                m.foley.strike(
                    at,
                    0.0004,
                    rng.range(0.01, 0.022),
                    modes(
                        fs,
                        rng.range(2_200.0, 4_200.0),
                        &[(1.0, 0.04, 1.0), (2.7, 0.02, 0.4)],
                    ),
                );
            }
            rec.take(&mut m.foley, "cloth", 0.02, 0.014, 0.5);
            scuff(&mut m.foley, &mut rec, 0.12, 0.7);
            0.9
        }
        Hobbled::Hitch { strain } => {
            knee(&mut m, &mut rng, 0.0, 0.16);
            // The dead leg scraping after it.
            let b = m.foley.burst(
                0.05,
                0.26,
                Biquad::bandpass(fs, rng.range(1_200.0, 1_700.0), 0.7),
                0.045,
                0.06,
            );
            b.grains = 0.8;
            if strain {
                rec.take(&mut m.foley, "effort", 0.0, 0.012, 0.5);
            }
            0.6
        }
        Hobbled::KneeSteps => {
            for (k, at) in [0.0, 0.2].into_iter().enumerate() {
                knee(&mut m, &mut rng, at, 0.13 / (1.0 + 0.3 * k as f32));
            }
            rec.take(&mut m.foley, "cloth", 0.05, 0.008, 0.4);
            0.6
        }
    };
    m
}

/// A body with a leg out: which, how far it has gone since the last hitch, where it was.
struct Hobble {
    out: [bool; 2],
    gone: f64,
    last: DVec3,
    hitches: u32,
}

/// Bodies hobbled, followed.
#[derive(Resource, Default)]
pub struct Hobblings {
    bodies: HashMap<Entity, Hobble>,
    running: bool,
    played: u64,
    heard: Vec<Hobbled>,
}

impl Hobblings {
    /// What has been heard (tests).
    pub fn heard(&self) -> &[Hobbled] {
        &self.heard
    }
}

/// Legs giving out and bodies dragging themselves on, heard (`Update`).
#[allow(clippy::type_complexity)]
pub(crate) fn hobbled_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    bodies: Query<(
        Entity,
        &BodyInjuries,
        &GlobalTransform,
        Option<&AnimationParams>,
        Option<&Ragdoll>,
    )>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Hobblings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let dt = time.delta_secs_f64();
    let st = &mut *state;
    let mut moments: Vec<(DVec3, Hobbled)> = Vec::new();
    let mut seen: std::collections::HashSet<Entity> = Default::default();
    for (e, inj, gt, params, ragdoll) in &bodies {
        seen.insert(e);
        let out = legs_out(inj);
        let p = gt.translation();
        let limp = ragdoll.is_some_and(|r| r.weight >= 0.5);
        let Some(h) = st.bodies.get_mut(&e) else {
            st.bodies.insert(
                e,
                Hobble {
                    out,
                    gone: 0.0,
                    last: p,
                    hitches: 0,
                },
            );
            continue;
        };
        let newly = (0..2).any(|s| out[s] && !h.out[s]);
        h.out = out;
        let step = (p - h.last).with_y(0.0).length();
        h.last = p;
        if !st.running || limp || !out.iter().any(|o| *o) {
            h.gone = 0.0;
            continue;
        }
        if newly {
            h.gone = 0.0;
            moments.push((p, Hobbled::GivesOut));
            continue;
        }
        let speed = params
            .map(|a| f64::from(a.get("speed")))
            .filter(|s| *s > 0.0)
            .unwrap_or(if dt > 0.0 { step / dt } else { 0.0 });
        if speed > MOST_MPS {
            continue;
        }
        h.gone += speed * dt;
        let both = out[0] && out[1];
        let stride = if both {
            KNEE_WALK_STRIDE
        } else {
            LEG_DRAG_STRIDE
        };
        if h.gone >= stride {
            h.gone -= stride;
            h.hitches += 1;
            moments.push((
                p,
                if both {
                    Hobbled::KneeSteps
                } else {
                    Hobbled::Hitch {
                        strain: h.hitches % 4 == 2,
                    }
                },
            ));
        }
    }
    st.running = true;
    st.bodies.retain(|e, _| seen.contains(e));
    if moments.is_empty() || !audio.is_running() || !settings.combat {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (feet, what) in moments {
        if feet.distance(ears) > f64::from(HOBBLED_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x484f_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = hobbled_sound(fs, what, seed, &mut recordings, wait);
        let at = feet + DVec3::Y * 0.3;
        let gain = if what == Hobbled::GivesOut { 6.0 } else { 7.0 };
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(at)
                .range(1.0, HOBBLED_M)
                .gain_db(gain)
                .reverb(0.15),
        );
        if !id.is_none() {
            st.heard.push(what);
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.05,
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
    fn a_knee_going_down_and_dragging_are_heard_and_end() {
        let mut rec = Recordings::default();
        for what in [
            Hobbled::GivesOut,
            Hobbled::Hitch { strain: true },
            Hobbled::KneeSteps,
        ] {
            let mut m = hobbled_sound(FS, what, 6, &mut rec, false);
            let mut buf = vec![0.0f32; (3.0 * FS) as usize];
            let n = m.fill(&mut buf);
            assert!(n < buf.len(), "{what:?} never ends");
            let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert!(peak > 0.005 && peak < 0.99, "{what:?} {peak}");
        }
    }

    #[test]
    fn a_cut_knee_or_a_lost_leg_cannot_hold() {
        let mut inj = BodyInjuries::default();
        assert_eq!(legs_out(&inj), [false, false]);
        inj.get_mut(BodyZone::KneeR).wound = 0.7;
        assert_eq!(legs_out(&inj), [false, true]);
        inj.get_mut(BodyZone::ShinL).severed = true;
        assert_eq!(legs_out(&inj), [true, true]);
        // A thigh wound limps; it doesn't drop the body.
        let mut thigh = BodyInjuries::default();
        thigh.get_mut(BodyZone::ThighL).wound = 0.9;
        assert_eq!(legs_out(&thigh), [false, false]);
    }
}
