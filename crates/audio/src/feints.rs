//! Small moves heard from their animation triggers:
//!
//! * **A feint** (`feint`, the NPC AI pulling a strike back in its wind-up): the lead foot
//!   stamped down, the weapon jerked forward and checked with a short cut-off swish (a blade's
//!   grip rattling in the hand, a heavy head's swish lower and slower), the clothes flicking,
//!   and now and then a sharp "hah!" to sell it. Bare hands only stamp and flick.
//! * **A rat washing its face** (`groom`, a rat sat still): quick scritches of its paws through
//!   the fur in two or three bouts, a wet lick between them. Heard only close.
//! * **Getting up off the ground** (`get_up_front`, `get_up_back`: a body come round from a
//!   knockout, a choke or a fall): a groggy groan, the palms slapped down or the hands
//!   planted behind, the clothes, a knee knocking down and a boot scraping as a foot is
//!   planted, the grunt of pushing up, a breath out once standing; timed to Animation's clips
//!   ([`GET_UP_FRONT_S`], [`GET_UP_BACK_S`]).

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationTrigger;
use engine_world::{ItemClass, Loadout};

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::modes;
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A feint is heard within this, m.
pub const FEINT_M: f32 = 30.0;
/// A rat washing is heard within this, m.
pub const GROOM_M: f32 = 5.0;
/// Animation's get-up clips (s) and the times in them (fractions): palms down or sat up on
/// the hands, on all fours or tucked, a foot planted, a knee down, rising
/// (`build/humanoid.rs`).
pub const GET_UP_FRONT_S: f32 = 2.0;
pub const GET_UP_BACK_S: f32 = 2.4;
const FRONT_AT: [f32; 5] = [0.16, 0.52, 0.61, 0.7, 0.86];
const BACK_AT: [f32; 5] = [0.3, 0.5, 0.6, 0.68, 0.84];
/// A get-up is heard within this, m.
pub const GET_UP_M: f32 = 25.0;
/// One body's feints this close together are one (s): a fighter that feints every frame of
/// its wind-up stamps once.
const FEINT_EVERY_S: f64 = 0.5;

/// What is held in the feinting hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// Nothing: fists.
    Bare,
    /// A sword, dagger, spear or other light thing.
    Light,
    /// An axe, mace, hammer or two-handed blade.
    Heavy,
}

impl Held {
    pub fn of(class: ItemClass) -> Self {
        match class {
            ItemClass::None | ItemClass::Shield | ItemClass::SpellFocus => Held::Bare,
            ItemClass::Axe
            | ItemClass::Mace
            | ItemClass::TwoHandedBlade
            | ItemClass::TwoHandedAxe => Held::Heavy,
            _ => Held::Light,
        }
    }
}

/// A feint, by what is held.
pub(crate) fn feint_sound(
    fs: f32,
    held: Held,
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
        rng: Noise::new(seed ^ 0x4645_494e),
    };
    // The lead foot stamped down: a dull thud of the boot and its grit.
    m.foley.strike(
        0.0,
        0.004,
        0.22,
        modes(
            fs,
            rng.range(85.0, 110.0),
            &[(1.0, 0.06, 1.0), (2.3, 0.03, 0.4)],
        ),
    );
    let b = m
        .foley
        .burst(0.0, 0.07, Biquad::lowpass(fs, 900.0, 0.7), 0.05, 0.003);
    b.grains = 0.5;
    rec.take(&mut m.foley, "grit", 0.01, 0.01, 0.2);
    // The clothes flicking with the jerk of the shoulders.
    if !rec.take(&mut m.foley, "cloth", 0.0, 0.012, 0.3) {
        let c = m
            .foley
            .burst(0.0, 0.12, Biquad::bandpass(fs, 2_800.0, 0.8), 0.025, 0.02);
        c.grains = 0.7;
    }
    // The weapon thrust forward and checked: a swish cut off short.
    match held {
        Held::Bare => {}
        Held::Light => {
            let w = m
                .foley
                .burst(0.01, 0.1, Biquad::bandpass(fs, 1_300.0, 1.4), 0.07, 0.6);
            w.glide = Some((900.0, 2_200.0, 1.4));
            // The grip rattling in the hand as it stops.
            for k in 0..2 {
                m.foley.strike(
                    0.11 + 0.025 * k as f32,
                    0.0004,
                    0.012,
                    modes(
                        fs,
                        rng.range(2_600.0, 3_600.0),
                        &[(1.0, 0.03, 1.0), (2.6, 0.015, 0.4)],
                    ),
                );
            }
        }
        Held::Heavy => {
            let w = m
                .foley
                .burst(0.02, 0.16, Biquad::bandpass(fs, 600.0, 1.2), 0.09, 0.6);
            w.glide = Some((420.0, 1_000.0, 1.2));
            // The haft creaking in the grip as it is reined in.
            m.foley.strike(
                0.18,
                0.003,
                0.03,
                modes(
                    fs,
                    rng.range(260.0, 340.0),
                    &[(1.0, 0.05, 1.0), (2.5, 0.03, 0.4)],
                ),
            );
        }
    }
    // Now and then a sharp shout to sell it.
    if rng.chance(0.45) {
        let (throat, high) = Throat::of_look(seed, look);
        let base = if high {
            rng.range(230.0, 270.0)
        } else {
            rng.range(120.0, 145.0)
        };
        let vowel = if rng.chance(0.5) { "ah" } else { "uh" };
        m.voice(
            throat,
            base * 1.5,
            Some(base * 1.2),
            vowel,
            0.55,
            0.02,
            0.006,
            0.15,
            0.04,
            0.6,
        );
    }
    m.len = 0.6;
    m.foley.last(m.len);
    m
}

/// A rat washing its face.
pub(crate) fn groom_sound(fs: f32, seed: u64) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let bouts = if rng.chance(0.5) { 2 } else { 3 };
    let mut t = 0.02;
    for _ in 0..bouts {
        // Quick scritches of the forepaws through the fur.
        let n = 5 + (rng.range(0.0, 5.0) as usize);
        for _ in 0..n {
            let s = m.foley.burst(
                t,
                rng.range(0.018, 0.03),
                Biquad::bandpass(fs, rng.range(4_500.0, 7_000.0), 1.0),
                rng.range(0.012, 0.02),
                0.2,
            );
            s.grains = 0.85;
            t += rng.range(0.055, 0.075);
        }
        // A wet lick of the paws.
        m.foley.strike(
            t + 0.04,
            0.002,
            0.006,
            modes(
                fs,
                rng.range(1_500.0, 2_100.0),
                &[(1.0, 0.012, 1.0), (1.6, 0.008, 0.5)],
            ),
        );
        let l = m.foley.burst(
            t + 0.05,
            0.05,
            Biquad::bandpass(fs, 1_200.0, 1.5),
            0.006,
            0.3,
        );
        l.grains = 0.6;
        t += rng.range(0.2, 0.35);
    }
    m.len = t + 0.2;
    m.foley.last(m.len);
    m
}

/// A body getting up off the ground: `front` from lying on its face.
pub(crate) fn get_up_sound(
    fs: f32,
    front: bool,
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
        rng: Noise::new(seed ^ 0x4745_5455),
    };
    let (len, at) = if front {
        (GET_UP_FRONT_S, FRONT_AT)
    } else {
        (GET_UP_BACK_S, BACK_AT)
    };
    let [hands, fours, foot, knee, rise] = at.map(|a| a * len);
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(200.0, 240.0)
    } else {
        rng.range(100.0, 125.0)
    };
    // Coming round: a groggy groan.
    let groan = if high { "winded_f" } else { "groan_m" };
    if !rec.take(&mut m.foley, groan, 0.0, 0.025, 0.9) {
        m.voice(
            throat,
            base,
            Some(base * 0.8),
            "uh",
            0.35,
            0.0,
            0.12,
            0.6,
            0.2,
            0.5,
        );
    }
    // The hands: palms slapped down beside the chest, or planted behind.
    for k in 0..2 {
        let t = hands + 0.04 * k as f32;
        m.foley.strike(
            t,
            0.002,
            0.06,
            modes(
                fs,
                rng.range(180.0, 260.0),
                &[(1.0, 0.025, 1.0), (2.6, 0.012, 0.4)],
            ),
        );
        let s = m
            .foley
            .burst(t, 0.05, Biquad::bandpass(fs, 1_800.0, 0.8), 0.025, 0.004);
        s.grains = 0.6;
    }
    // The clothes all the way up.
    for t in [hands - 0.05, fours, rise - 0.05] {
        rec.take(&mut m.foley, "cloth", t.max(0.0), 0.012, 0.4);
    }
    // A boot scraping as the foot is planted, the knee knocking down.
    if !rec.take(&mut m.foley, "grit", foot, 0.012, 0.3) {
        let b = m
            .foley
            .burst(foot, 0.15, Biquad::bandpass(fs, 1_500.0, 0.7), 0.03, 0.01);
        b.grains = 0.8;
    }
    if !rec.take(&mut m.foley, "kneel", knee - 0.05, 0.015, 0.6) {
        m.foley.strike(
            knee,
            0.005,
            0.1,
            modes(
                fs,
                rng.range(110.0, 150.0),
                &[(1.0, 0.05, 1.0), (2.4, 0.03, 0.4)],
            ),
        );
    }
    // Pushing up: a grunt; standing: a breath out, now and then a cough or a sniff.
    if !rec.take(&mut m.foley, "effort", rise - 0.15, 0.02, 0.5) {
        m.voice(
            throat,
            base * 1.2,
            Some(base),
            "uh",
            0.45,
            rise - 0.15,
            0.02,
            rise + 0.1,
            0.08,
            0.5,
        );
    }
    let b = m
        .foley
        .burst(len - 0.1, 0.5, Biquad::bandpass(fs, 900.0, 0.6), 0.02, 0.15);
    b.grains = 0.1;
    let mut end = len + 0.5;
    if rng.chance(0.35) {
        rec.take(&mut m.foley, "cough", len + 0.3, 0.02, 0.9);
        end = len + 1.3;
    }
    m.len = end;
    m.foley.last(end);
    m
}

/// Feints and grooming heard.
#[derive(Resource, Default)]
pub struct Feints {
    last: HashMap<Entity, f64>,
    /// Bodies getting up, since.
    up: HashMap<Entity, f64>,
    played: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Little {
    Feint,
    Groom,
    GetUp { front: bool },
}

/// Feints, grooming and getting up heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn feint_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<(&GlobalTransform, Option<&Loadout>)>,
    looks: Looks,
    mut state: ResMut<Feints>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    st.last.retain(|_, t| now - *t < FEINT_EVERY_S);
    st.up.retain(|_, t| now - *t < f64::from(GET_UP_BACK_S));
    let mut moments: Vec<(Entity, Little, DVec3, Held)> = Vec::new();
    for t in triggers.read() {
        let what = match t.name.as_str() {
            "feint" => Little::Feint,
            "groom" => Little::Groom,
            "get_up_front" => Little::GetUp { front: true },
            "get_up_back" => Little::GetUp { front: false },
            _ => continue,
        };
        let Ok((at, load)) = bodies.get(t.entity) else {
            continue;
        };
        match what {
            Little::Feint => {
                if st.last.contains_key(&t.entity) {
                    continue;
                }
                st.last.insert(t.entity, now);
            }
            Little::GetUp { .. } => {
                if st.up.contains_key(&t.entity) {
                    continue;
                }
                st.up.insert(t.entity, now);
            }
            Little::Groom => {}
        }
        let held = Held::of(load.map_or(ItemClass::None, |l| l.main));
        moments.push((t.entity, what, at.translation(), held));
    }
    if !audio.is_running() {
        return;
    }
    moments.retain(|m| match m.1 {
        Little::GetUp { .. } => settings.get_ups,
        _ => settings.feints,
    });
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (e, what, p, held) in moments {
        let reach = match what {
            Little::Feint => FEINT_M,
            Little::Groom => GROOM_M,
            Little::GetUp { .. } => GET_UP_M,
        };
        if p.distance(ears) > f64::from(reach) {
            continue;
        }
        st.played += 1;
        let seed = 0x4645_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (m, at, gain, name) = match what {
            Little::Feint => {
                let m = feint_sound(fs, held, seed, look_of(&looks, e), &mut recordings, wait);
                (m, p + DVec3::Y * 0.6, 6.0, "feint")
            }
            Little::Groom => (groom_sound(fs, seed), p + DVec3::Y * 0.05, 0.0, "rat.groom"),
            Little::GetUp { front } => {
                let m = get_up_sound(fs, front, seed, look_of(&looks, e), &mut recordings, wait);
                (m, p + DVec3::Y * 0.4, 6.0, "get_up")
            }
        };
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(at)
                .range(1.0, reach)
                .gain_db(gain)
                .reverb(0.15)
                .follow(e),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: name.into(),
                loudness: if what == Little::Groom { 0.02 } else { 0.2 },
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    fn peak(mut m: MomentSound) -> (usize, f32) {
        let mut buf = vec![0.0f32; (5.0 * FS) as usize];
        let n = m.fill(&mut buf);
        (n, buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs())))
    }

    #[test]
    fn feints_and_grooming_are_heard_end_and_none_clip() {
        let mut rec = Recordings::default();
        for seed in [2, 9, 40] {
            for held in [Held::Bare, Held::Light, Held::Heavy] {
                let (n, p) = peak(feint_sound(FS, held, seed, None, &mut rec, false));
                assert!(n < (5.0 * FS) as usize, "{held:?} never ends");
                assert!(p > 0.01 && p < 0.99, "{held:?} {p} n {n}");
            }
            let (n, p) = peak(groom_sound(FS, seed));
            assert!(n < (5.0 * FS) as usize && p > 0.002 && p < 0.5, "{p}");
            for front in [true, false] {
                let look = (seed == 9).then_some((1.0, 30.0));
                let (n, p) = peak(get_up_sound(FS, front, seed, look, &mut rec, false));
                assert!(n < (5.0 * FS) as usize, "get up never ends");
                assert!(p > 0.01 && p < 0.99, "get up {front} {p}");
            }
        }
    }

    #[test]
    fn what_is_held_is_told_from_the_class() {
        assert_eq!(Held::of(ItemClass::None), Held::Bare);
        assert_eq!(Held::of(ItemClass::OneHandedBlade), Held::Light);
        assert_eq!(Held::of(ItemClass::TwoHandedAxe), Held::Heavy);
    }
}
