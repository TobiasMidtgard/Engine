//! A body carried over the shoulder, heard from Animation's carry clips (`anim::carry`):
//!
//! * **Lifted** (carrier's `lift_body`, [`LIFT_BODY_S`]): down into a squat, the fists in the
//!   body's belt (the leather creaking), the heave with a strained grunt, the body coming off
//!   the ground at [`BODY_UP_AT`] (its clothes, a limp arm flopping against a back, whatever
//!   hangs at its belt clinking), a breath out, and a boot planted as the carrier stands.
//! * **Carried** (param `carrying_body`): every [`CARRY_EVERY_S`] the carrier's laboured
//!   breath, the body's clothes rubbing and its hanging arms knocking as it sways. The nearest
//!   [`MOST_CARRYING`].
//! * **Put down** (`put_down_body`, [`PUT_DOWN_S`]): down again, a grunt, the body tipped off
//!   the shoulder and laid on its side at [`BODY_DOWN_AT`] with a heavy soft thump, its limbs
//!   settling, a breath out.
//! * **Dumped** (`dump_body`, [`DUMP_S`]): a shrug and a grunt, the body sliding off and
//!   landing at [`BODY_DUMPED_AT`] in a heavy heap. When the game also tells `hid_body` for the
//!   same hands ([`crate::delve`]'s chest), whichever is first is heard and the other leaves the
//!   landing out.
//!
//! The body's own `lifted`, `put_down` and `dumped` triggers are the same moments and are not
//! heard twice.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Animation's carry clips (s) and their events (`build/humanoid/carry.rs`).
pub const LIFT_BODY_S: f32 = 2.2;
pub const BODY_UP_AT: f32 = 1.0;
pub const PUT_DOWN_S: f32 = 1.9;
pub const BODY_DOWN_AT: f32 = 1.35;
pub const DUMP_S: f32 = 1.3;
pub const BODY_DUMPED_AT: f32 = 0.8;
/// A carried body's sway and the carrier's breath come this often, s.
pub const CARRY_EVERY_S: f64 = 2.6;
/// The nearest this many carriers are heard carrying.
pub const MOST_CARRYING: usize = 2;
/// Heard within this, m.
pub const SHOULDERED_M: f32 = 25.0;
/// A dump and a `hid_body` by the same hands this close together are one, s.
pub(crate) const SAME_DUMP_S: f64 = 3.0;

/// What is heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shouldered {
    Lift,
    Carry,
    PutDown,
    /// Dumped; `lands`: with the landing (not already heard as a body hidden).
    Dump {
        lands: bool,
    },
}

impl Shouldered {
    pub fn cue(self) -> &'static str {
        match self {
            Shouldered::Lift => "carry.lift_body",
            Shouldered::Carry => "carry.carrying_body",
            Shouldered::PutDown => "carry.put_down_body",
            Shouldered::Dump { .. } => "carry.dump_body",
        }
    }
}

/// A body coming down on the ground: a heavy soft thump, then its limbs settling.
fn body_lands(f: &mut Foley, rec: &mut Rec, rng: &mut Noise, at: f32, weight: f32) {
    let fs = f.fs;
    if !rec.take(f, "bodyfall", at - 0.01, 0.035 * weight, 0.9)
        && !rec.take(f, "sack_drop", at - 0.02, 0.04 * weight, 0.6)
    {
        f.burst(
            at,
            0.12,
            Biquad::lowpass(fs, 400.0, 0.7),
            0.12 * weight,
            0.004,
        );
    }
    f.strike(
        at,
        0.012,
        0.35 * weight,
        modes(
            fs,
            rng.range(65.0, 85.0),
            &[(1.0, 0.07, 1.0), (2.1, 0.04, 0.4)],
        ),
    );
    rec.take(f, "cloth", at + 0.02, 0.016 * weight, 0.4);
    for k in 0..3 {
        let t = at + 0.12 + k as f32 * rng.range(0.08, 0.15);
        f.strike(
            t,
            0.006,
            0.08 * weight / (k + 1) as f32,
            modes(
                fs,
                rng.range(110.0, 170.0),
                &[(1.0, 0.03, 1.0), (2.5, 0.02, 0.4)],
            ),
        );
    }
}

/// One of the sounds above; `look` is the carrier's (pitch, breath) where it has one.
pub(crate) fn shouldered_sound(
    fs: f32,
    what: Shouldered,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5348_4f55),
    };
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(210.0, 250.0)
    } else {
        rng.range(105.0, 130.0)
    };
    let grunt = |m: &mut MomentSound, at: f32, len: f32, loud: f32| {
        m.voice(
            throat,
            base * 1.2,
            Some(base),
            "uh",
            loud,
            at,
            0.04,
            at + len,
            0.1,
            0.5,
        );
    };
    let breath = |m: &mut MomentSound, at: f32, amp: f32| {
        let b = m
            .foley
            .burst(at, 0.4, Biquad::bandpass(fs, 950.0, 0.6), amp, 0.12);
        b.grains = 0.1;
    };
    let len = match what {
        Shouldered::Lift => {
            rec.take(&mut m.foley, "cloth", 0.1, 0.012, 0.4);
            // The fists in the belt: the leather creaks.
            let rate = rng.range(40.0, 70.0);
            m.foley.squeal(
                0.45,
                (0.25 * rate) as u32,
                rate,
                0.012,
                modes(
                    fs,
                    rng.range(380.0, 520.0),
                    &[(1.0, 0.03, 1.0), (2.4, 0.02, 0.5)],
                ),
            );
            // The heave.
            if !Rec::take_in(
                &mut rec,
                crate::traversal::takes(),
                &mut m.foley,
                "effort",
                0.6,
                0.024,
                0.6,
            ) {
                grunt(&mut m, 0.62, 0.45, 0.5);
            }
            // Off the ground: the clothes, a limp arm flopping against a back, the belt's
            // gear clinking.
            rec.take(&mut m.foley, "cloth", BODY_UP_AT - 0.05, 0.022, 0.5);
            if !rec.take(&mut m.foley, "sack_lift", BODY_UP_AT - 0.1, 0.02, 0.6) {
                m.foley.burst(
                    BODY_UP_AT,
                    0.2,
                    Biquad::bandpass(fs, 700.0, 0.6),
                    0.03,
                    0.05,
                );
            }
            m.foley.strike(
                BODY_UP_AT + 0.22,
                0.006,
                0.07,
                modes(
                    fs,
                    rng.range(120.0, 170.0),
                    &[(1.0, 0.03, 1.0), (2.4, 0.02, 0.4)],
                ),
            );
            if rng.chance(0.6) {
                for k in 0..3 {
                    let t = BODY_UP_AT + 0.08 + 0.07 * k as f32;
                    m.foley.strike(
                        t,
                        0.0004,
                        0.015,
                        modes(
                            fs,
                            rng.range(2_000.0, 3_000.0),
                            &[(1.0, 0.04, 1.0), (2.3, 0.02, 0.4)],
                        ),
                    );
                }
            }
            breath(&mut m, 1.3, 0.025);
            // Standing: a boot planted.
            if !rec.take(&mut m.foley, "grit", 1.95, 0.014, 0.3) {
                let b = m
                    .foley
                    .burst(1.95, 0.14, Biquad::bandpass(fs, 1_500.0, 0.7), 0.025, 0.01);
                b.grains = 0.8;
            }
            LIFT_BODY_S + 0.4
        }
        Shouldered::Carry => {
            // Laboured breath in and out.
            breath(&mut m, 0.0, 0.02);
            breath(&mut m, 0.75, 0.026);
            // The body swaying: its clothes rubbing, its hanging arms knocking.
            rec.take(&mut m.foley, "cloth", 0.3, 0.012, 0.6);
            for k in 0..2 {
                let t = 0.5 + 0.9 * k as f32 + rng.range(0.0, 0.2);
                m.foley.strike(
                    t,
                    0.006,
                    0.04,
                    modes(
                        fs,
                        rng.range(120.0, 180.0),
                        &[(1.0, 0.03, 1.0), (2.5, 0.02, 0.4)],
                    ),
                );
            }
            if rng.chance(0.3) {
                grunt(&mut m, 1.6, 0.3, 0.25);
            }
            CARRY_EVERY_S as f32
        }
        Shouldered::PutDown => {
            rec.take(&mut m.foley, "cloth", 0.2, 0.012, 0.4);
            grunt(&mut m, 0.8, 0.35, 0.4);
            // Tipped off the shoulder, laid down.
            rec.take(&mut m.foley, "cloth", 1.0, 0.02, 0.5);
            body_lands(&mut m.foley, &mut rec, &mut rng, BODY_DOWN_AT, 0.6);
            breath(&mut m, 1.6, 0.03);
            PUT_DOWN_S + 0.4
        }
        Shouldered::Dump { lands } => {
            // A shrug and a grunt, the body sliding off.
            grunt(&mut m, 0.35, 0.3, 0.45);
            rec.take(&mut m.foley, "cloth", 0.55, 0.022, 0.5);
            if lands {
                body_lands(&mut m.foley, &mut rec, &mut rng, BODY_DUMPED_AT, 1.0);
            }
            breath(&mut m, 1.05, 0.03);
            DUMP_S + 0.5
        }
    };
    m.len = len;
    m.foley.last(len);
    m
}

/// Carriers heard: when their next sway is due, and their dumps.
#[derive(Resource, Default)]
pub struct Shouldering {
    next: HashMap<Entity, f64>,
    /// Carriers that dumped a body, when.
    pub(crate) dumped: HashMap<Entity, f64>,
    played: u64,
}

/// Bodies lifted, carried, put down and dumped, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn shouldered_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<(Entity, &GlobalTransform, Option<&AnimationParams>)>,
    delving: Res<crate::delve::Delving>,
    looks: Looks,
    mut state: ResMut<Shouldering>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    st.dumped.retain(|_, t| now - *t < SAME_DUMP_S);
    let running = audio.is_running() && settings.shouldered;
    let mut moments: Vec<(Entity, Shouldered, DVec3)> = Vec::new();
    for t in triggers.read() {
        let what = match t.name.as_str() {
            "lift_body" => Shouldered::Lift,
            "put_down_body" => Shouldered::PutDown,
            "dump_body" => {
                let lands = !delving.hid_by(t.entity, now, SAME_DUMP_S);
                if running {
                    st.dumped.insert(t.entity, now);
                }
                Shouldered::Dump { lands }
            }
            _ => continue,
        };
        if let Ok((e, at, _)) = bodies.get(t.entity) {
            // The first sway a while after the lift.
            if what == Shouldered::Lift {
                st.next.insert(e, now + f64::from(LIFT_BODY_S) + 0.6);
            }
            moments.push((e, what, at.translation() + DVec3::Y * 1.2));
        }
    }
    let ears = audio.listener_position();
    let mut carrying: Vec<(f64, Entity, DVec3)> = Vec::new();
    for (e, t, p) in &bodies {
        if p.is_some_and(|p| p.get("carrying_body") > 0.5) {
            let at = t.translation() + DVec3::Y * 1.4;
            carrying.push((at.distance(ears), e, at));
        }
    }
    carrying.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    carrying.truncate(MOST_CARRYING);
    let on: Vec<Entity> = carrying.iter().map(|c| c.1).collect();
    for &(_, e, at) in &carrying {
        let next = st.next.entry(e).or_insert(now + 0.5);
        if now >= *next {
            *next = now + CARRY_EVERY_S;
            moments.push((e, Shouldered::Carry, at));
        }
    }
    st.next.retain(|e, t| on.contains(e) || *t > now);
    if !running {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (e, what, p) in moments {
        if p.distance(ears) > f64::from(SHOULDERED_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x5348_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = shouldered_sound(fs, what, seed, look_of(&looks, e), &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(p)
                .range(1.0, SHOULDERED_M)
                .gain_db(7.0)
                .reverb(0.15)
                .follow(e),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.12,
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
    fn every_carry_sound_is_heard_ends_and_none_clip() {
        let mut rec = Recordings::default();
        for what in [
            Shouldered::Lift,
            Shouldered::Carry,
            Shouldered::PutDown,
            Shouldered::Dump { lands: true },
            Shouldered::Dump { lands: false },
        ] {
            for seed in [3, 8, 21] {
                let mut m = shouldered_sound(FS, what, seed, None, &mut rec, false);
                let mut buf = vec![0.0f32; (5.0 * FS) as usize];
                let n = m.fill(&mut buf);
                assert!(n < buf.len(), "{what:?} never ends");
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(peak > 0.003 && peak < 0.99, "{what:?} {peak}");
            }
        }
    }

    #[test]
    fn the_timings_match_the_clips() {
        const { assert!(BODY_UP_AT < LIFT_BODY_S) };
        const { assert!(BODY_DOWN_AT < PUT_DOWN_S) };
        const { assert!(BODY_DUMPED_AT < DUMP_S) };
    }
}
