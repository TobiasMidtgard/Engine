//! Stealth takedowns from behind (Animation's paired clips: the victim's triggers `choked`,
//! `knocked_out_from_behind` and `stabbed_from_behind`, the attacker's `takedown_choke`,
//! `takedown_knockout` and `takedown_lethal`), heard on the victim, timed to the clips:
//!
//! * **A choke** ([`CHOKE_SECS`]): the arm locked round the throat with a jerk of cloth, then
//!   strangled gags and a wet gurgle through a crushed windpipe, the heels kicking and
//!   scraping at the ground and the hands clawing at the sleeve, weaker and weaker until the
//!   body goes limp ([`CHOKE_LIMP_AT`]) with a last breath out, and is lowered to the ground
//!   ([`CHOKE_DOWN_AT`]).
//! * **A knockout** ([`KO_SECS`]): a hammer fist to the back of the head ([`KO_HIT_AT`]), a
//!   dull knock on the skull and a grunt cut short, the knees hitting the ground and the body
//!   falling flat on its face ([`KO_DOWN_AT`]).
//! * **A dagger** ([`LETHAL_SECS`]): a hand clapped over the mouth, the blade driven in under
//!   the ribs ([`STAB_AT`]) with a wet thud, a cry smothered in the hand, breaths sagging to
//!   nothing, the body laid down ([`LETHAL_DOWN_AT`]); the attacker's dagger slid back into its
//!   sheath ([`SHEATHED_AT`]).
//!
//! The attacker's trigger alone (no victim's) plays its own part: the breath of the effort,
//! and the sheath. Quiet on purpose: a takedown is meant not to carry, so it is heard only
//! close ([`TAKEDOWN_M`]).

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationTrigger;

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::modes;
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Animation's clip times (s): `build/humanoid/takedown.rs`.
pub const CHOKE_SECS: f32 = 4.2;
pub const CHOKE_LIMP_AT: f32 = 2.8;
pub const CHOKE_DOWN_AT: f32 = 3.6;
pub const KO_SECS: f32 = 1.6;
pub const KO_HIT_AT: f32 = 0.45;
pub const KO_DOWN_AT: f32 = 1.2;
pub const LETHAL_SECS: f32 = 2.6;
pub const STAB_AT: f32 = 0.6;
pub const LETHAL_DOWN_AT: f32 = 2.0;
pub const SHEATHED_AT: f32 = 2.35;
/// Heard within (m).
pub const TAKEDOWN_M: f32 = 22.0;
/// An attacker's trigger this soon after (or before) a victim's within [`PAIR_M`] is that
/// takedown's (s, m).
const PAIR_S: f64 = 0.3;
const PAIR_M: f64 = 1.5;

/// Which takedown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Takedown {
    Choke,
    Knockout,
    Lethal,
}

impl Takedown {
    /// From the victim's trigger.
    pub fn of_victim(name: &str) -> Option<Self> {
        Some(match name {
            "choked" => Takedown::Choke,
            "knocked_out_from_behind" => Takedown::Knockout,
            "stabbed_from_behind" => Takedown::Lethal,
            _ => return None,
        })
    }

    /// From the attacker's trigger.
    pub fn of_attacker(name: &str) -> Option<Self> {
        Some(match name {
            "takedown_choke" => Takedown::Choke,
            "takedown_knockout" => Takedown::Knockout,
            "takedown_lethal" => Takedown::Lethal,
            _ => return None,
        })
    }

    pub fn cue(self, victim: bool) -> &'static str {
        match (self, victim) {
            (Takedown::Choke, true) => "takedown.choked",
            (Takedown::Knockout, true) => "takedown.knocked_out",
            (Takedown::Lethal, true) => "takedown.stabbed",
            (Takedown::Choke, false) => "takedown.choke",
            (Takedown::Knockout, false) => "takedown.knockout",
            (Takedown::Lethal, false) => "takedown.lethal",
        }
    }
}

/// A body lowered or falling onto the ground: a soft heavy thump, the clothes, a buckle.
fn down(m: &mut MomentSound, rec: &mut Rec, rng: &mut Noise, at: f32, hard: f32) {
    let fs = m.fs;
    let tr = crate::traversal::takes();
    if !rec.take_in(tr, &mut m.foley, "land", at, 0.035 * hard, 0.8) {
        m.foley.strike(
            at,
            0.01,
            0.3 * hard,
            modes(
                fs,
                rng.range(70.0, 90.0),
                &[(1.0, 0.08, 1.0), (2.2, 0.04, 0.3)],
            ),
        );
        let b = m
            .foley
            .burst(at, 0.2, Biquad::lowpass(fs, 600.0, 0.7), 0.06 * hard, 0.01);
        b.grains = 0.4;
    }
    rec.take(&mut m.foley, "cloth", at + 0.03, 0.01, 0.5);
    for _ in 0..2 {
        m.foley.strike(
            at + rng.range(0.02, 0.2),
            0.0004,
            rng.range(0.008, 0.016) * hard,
            modes(
                fs,
                rng.range(2_300.0, 4_000.0),
                &[(1.0, 0.04, 1.0), (2.7, 0.02, 0.4)],
            ),
        );
    }
}

/// Heels scraping at the ground.
fn kick(m: &mut MomentSound, rec: &mut Rec, rng: &mut Noise, at: f32, amp: f32) {
    let fs = m.fs;
    if !rec.take(&mut m.foley, "grit", at, 0.012 * amp, 0.25) {
        let b = m.foley.burst(
            at,
            rng.range(0.1, 0.2),
            Biquad::bandpass(fs, rng.range(1_200.0, 2_000.0), 0.7),
            0.04 * amp,
            0.01,
        );
        b.grains = 0.75;
    }
    m.foley.strike(
        at,
        0.004,
        0.05 * amp,
        modes(fs, rng.range(110.0, 160.0), &[(1.0, 0.03, 1.0)]),
    );
}

/// The victim's side of a takedown; `look` its (sex, age).
pub(crate) fn victim_sound(
    fs: f32,
    what: Takedown,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(210.0, 250.0)
    } else {
        rng.range(105.0, 130.0)
    };
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5441_4b45),
    };
    let tr = crate::traversal::takes();
    m.len = match what {
        Takedown::Choke => {
            // The arm thrown round and locked: a jerk of cloth, a gasp cut off.
            if !rec.take_in(tr, &mut m.foley, "whoosh", 0.0, 0.01, 0.3) {
                let w = m
                    .foley
                    .burst(0.0, 0.2, Biquad::bandpass(fs, 900.0, 0.8), 0.03, 0.06);
                w.glide = Some((600.0, 1_300.0, 0.8));
            }
            rec.take(&mut m.foley, "cloth", 0.08, 0.016, 0.4);
            m.voice(
                throat,
                base * 1.5,
                None,
                "ah",
                0.4,
                0.12,
                0.01,
                0.2,
                0.03,
                0.5,
            );
            // Strangled gags, weaker as the breath goes; a gurgle under them.
            let mut t = 0.35;
            while t < CHOKE_LIMP_AT - 0.2 {
                let left = 1.0 - t / CHOKE_LIMP_AT;
                let len = rng.range(0.12, 0.26);
                let hz = base * rng.range(1.25, 1.7);
                m.voice(
                    throat,
                    hz,
                    Some(hz * rng.range(0.8, 1.15)),
                    if rng.chance(0.5) { "eh" } else { "uh" },
                    0.25 + 0.3 * left,
                    t,
                    0.02,
                    t + len,
                    0.04,
                    0.4,
                );
                let g = m.foley.burst(
                    t + 0.02,
                    len,
                    Biquad::bandpass(fs, rng.range(260.0, 420.0), 1.4),
                    0.05 * left,
                    0.02,
                );
                g.grains = 0.92;
                t += len + rng.range(0.1, 0.3);
            }
            // The heels kicking, the hands clawing at the sleeve.
            let mut t = 0.5;
            while t < CHOKE_LIMP_AT - 0.1 {
                let left = 1.0 - t / CHOKE_LIMP_AT;
                kick(&mut m, &mut rec, &mut rng, t, 0.5 + 0.7 * left);
                t += rng.range(0.22, 0.45) / left.max(0.4);
            }
            for at in [0.45, 1.1, 1.75] {
                if !rec.take(&mut m.foley, "cloth", at, 0.01, 0.3) {
                    let c = m
                        .foley
                        .burst(at, 0.15, Biquad::bandpass(fs, 3_000.0, 0.8), 0.03, 0.03);
                    c.grains = 0.7;
                }
            }
            // Limp: the last breath out.
            let b = m.foley.burst(
                CHOKE_LIMP_AT,
                0.5,
                Biquad::bandpass(fs, 900.0, 0.6),
                0.025,
                0.1,
            );
            b.grains = 0.3;
            down(&mut m, &mut rec, &mut rng, CHOKE_DOWN_AT, 0.6);
            CHOKE_SECS + 0.4
        }
        Takedown::Knockout => {
            // The fist on the back of the skull: a dull knock, bone under it.
            m.foley.strike(
                KO_HIT_AT,
                0.003,
                0.5,
                modes(
                    fs,
                    rng.range(160.0, 210.0),
                    &[(1.0, 0.05, 1.0), (2.6, 0.025, 0.4), (5.1, 0.01, 0.2)],
                ),
            );
            let c = m.foley.burst(
                KO_HIT_AT,
                0.02,
                Biquad::bandpass(fs, 1_400.0, 1.0),
                0.12,
                0.0005,
            );
            c.grains = 0.2;
            rec.take(&mut m.foley, "cloth", KO_HIT_AT - 0.15, 0.012, 0.3);
            // A grunt knocked out of it, cut short.
            m.voice(
                throat,
                base * 1.1,
                Some(base * 0.8),
                "uh",
                0.4,
                KO_HIT_AT + 0.02,
                0.01,
                KO_HIT_AT + 0.14,
                0.05,
                0.5,
            );
            // Onto the knees, then flat on the face.
            if !rec.take(&mut m.foley, "kneel", 0.82, 0.02, 0.4) {
                kick(&mut m, &mut rec, &mut rng, 0.82, 0.8);
            }
            down(&mut m, &mut rec, &mut rng, KO_DOWN_AT, 1.0);
            KO_SECS + 0.6
        }
        Takedown::Lethal => {
            // A hand clapped over the mouth.
            let s = m
                .foley
                .burst(0.2, 0.03, Biquad::lowpass(fs, 1_500.0, 0.7), 0.08, 0.001);
            s.grains = 0.3;
            rec.take(&mut m.foley, "cloth", 0.1, 0.012, 0.35);
            // The blade in under the ribs: a wet thud.
            if !rec.take(&mut m.foley, "skinning", STAB_AT, 0.014, 0.25) {
                let w = m
                    .foley
                    .burst(STAB_AT, 0.12, Biquad::bandpass(fs, 700.0, 1.0), 0.06, 0.004);
                w.grains = 0.85;
            }
            m.foley.strike(
                STAB_AT,
                0.004,
                0.18,
                modes(fs, rng.range(110.0, 140.0), &[(1.0, 0.04, 1.0)]),
            );
            // The cry smothered in the hand, and the breaths sagging to nothing.
            m.voice(
                throat,
                base * 1.45,
                Some(base * 1.1),
                "mm",
                0.6,
                STAB_AT + 0.04,
                0.03,
                STAB_AT + 0.75,
                0.15,
                0.7,
            );
            let mut t = STAB_AT + 1.0;
            let mut loud = 0.35;
            while t < LETHAL_DOWN_AT {
                m.voice(
                    throat,
                    base * 0.95,
                    Some(base * 0.8),
                    "mm",
                    loud,
                    t,
                    0.05,
                    t + 0.25,
                    0.12,
                    0.6,
                );
                loud *= 0.55;
                t += rng.range(0.35, 0.5);
            }
            kick(&mut m, &mut rec, &mut rng, STAB_AT + 0.35, 0.6);
            down(&mut m, &mut rec, &mut rng, LETHAL_DOWN_AT, 0.55);
            LETHAL_SECS + 0.4
        }
    };
    m.foley.last(m.len);
    m
}

/// The attacker's side: the breath of the effort; the dagger drawn and sheathed.
pub(crate) fn attacker_sound(
    fs: f32,
    what: Takedown,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4154_4b52),
    };
    let fs_ = m.fs;
    // Breath through the nose, held, let out.
    let (at, len) = match what {
        Takedown::Choke => (0.2, CHOKE_LIMP_AT),
        Takedown::Knockout => (KO_HIT_AT - 0.1, 0.4),
        Takedown::Lethal => (STAB_AT - 0.05, 0.6),
    };
    let b = m
        .foley
        .burst(at, len, Biquad::bandpass(fs_, 1_100.0, 0.6), 0.012, 0.1);
    b.grains = 0.25;
    m.len = match what {
        Takedown::Lethal => {
            if !rec.take(&mut m.foley, "draw", 0.0, 0.012, 0.5) {
                let d = m
                    .foley
                    .burst(0.0, 0.25, Biquad::bandpass(fs_, 3_500.0, 1.5), 0.02, 0.05);
                d.glide = Some((2_800.0, 4_200.0, 1.5));
            }
            if !rec.take(&mut m.foley, "sheath", SHEATHED_AT - 0.2, 0.014, 0.5) {
                let d = m.foley.burst(
                    SHEATHED_AT - 0.2,
                    0.22,
                    Biquad::bandpass(fs_, 3_200.0, 1.5),
                    0.02,
                    0.05,
                );
                d.glide = Some((4_000.0, 2_600.0, 1.5));
                m.foley.strike(
                    SHEATHED_AT,
                    0.0005,
                    0.03,
                    modes(fs_, rng.range(1_800.0, 2_400.0), &[(1.0, 0.02, 1.0)]),
                );
            }
            LETHAL_SECS
        }
        Takedown::Choke => CHOKE_SECS,
        Takedown::Knockout => KO_SECS,
    };
    m.foley.last(m.len);
    m
}

/// Takedowns lately heard on victims: (where, when), so the attacker's own part is not
/// doubled.
#[derive(Resource, Default)]
pub struct Takedowns {
    victims: Vec<(DVec3, f64)>,
    attackers: Vec<(DVec3, f64, Takedown, Entity)>,
    played: u64,
}

/// Takedowns heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn takedown_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<&GlobalTransform>,
    looks: Looks,
    mut state: ResMut<Takedowns>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    // (who, what, where, victim)
    let mut moments: Vec<(Entity, Takedown, DVec3, bool)> = Vec::new();
    let mut fresh_attackers: HashMap<Entity, (Takedown, DVec3)> = HashMap::new();
    for t in triggers.read() {
        let Ok(at) = bodies.get(t.entity) else {
            continue;
        };
        let p = at.translation();
        if let Some(k) = Takedown::of_victim(&t.name) {
            moments.push((t.entity, k, p, true));
            st.victims.push((p, now));
        } else if let Some(k) = Takedown::of_attacker(&t.name) {
            if k == Takedown::Lethal {
                // The dagger is the attacker's own: heard at once.
                moments.push((t.entity, k, p, false));
            } else {
                fresh_attackers.insert(t.entity, (k, p));
            }
        }
    }
    // An attacker's breath waits a moment for its victim's struggle, which carries it.
    for (e, (k, p)) in fresh_attackers {
        st.attackers.push((p, now, k, e));
    }
    st.victims.retain(|v| now - v.1 < 2.0 * PAIR_S);
    let victims = st.victims.clone();
    st.attackers.retain(|&(p, when, k, e)| {
        if now - when < PAIR_S {
            return true;
        }
        let paired = victims
            .iter()
            .any(|v| (v.1 - when).abs() <= PAIR_S && v.0.distance(p) < PAIR_M);
        if !paired {
            moments.push((e, k, p, false));
        }
        false
    });
    if !audio.is_running() || !settings.takedowns {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (e, what, p, victim) in moments {
        if p.distance(ears) > f64::from(TAKEDOWN_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x5444_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = if victim {
            victim_sound(fs, what, seed, look_of(&looks, e), &mut recordings, wait)
        } else {
            attacker_sound(fs, what, seed, &mut recordings, wait)
        };
        let at = p + DVec3::Y * if victim { 1.0 } else { 1.4 };
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(at)
                .range(1.0, TAKEDOWN_M)
                .gain_db(if victim { 10.0 } else { 5.0 })
                .reverb(0.15)
                .follow(e),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue(victim).into(),
                loudness: 0.04,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn every_takedown_is_heard_ends_and_none_clip() {
        let mut rec = Recordings::default();
        for what in [Takedown::Choke, Takedown::Knockout, Takedown::Lethal] {
            for (seed, look) in [(3, None), (8, Some((1.0, 30.0)))] {
                for victim in [true, false] {
                    let mut m = if victim {
                        victim_sound(48_000.0, what, seed, look, &mut rec, false)
                    } else {
                        attacker_sound(48_000.0, what, seed, &mut rec, false)
                    };
                    let mut buf = vec![0.0f32; 48_000 * 6];
                    let n = m.fill(&mut buf);
                    let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                    assert!(n > 0 && n < buf.len(), "{what:?} {victim} ends");
                    assert!(peak > 0.003 && peak < 1.0, "{what:?} {victim} peak {peak}");
                }
            }
        }
    }

    #[test]
    fn takedowns_are_known_by_either_trigger() {
        assert_eq!(Takedown::of_victim("choked"), Some(Takedown::Choke));
        assert_eq!(
            Takedown::of_attacker("takedown_lethal"),
            Some(Takedown::Lethal)
        );
        assert_eq!(Takedown::of_victim("takedown_choke"), None);
    }
}
