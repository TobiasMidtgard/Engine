//! Weapons let fall, heard: a weapon arm ruined or cut off lets go (the combat module empties
//! that hand of the body's [`Loadout`] when the forearm or the hand is wounded to
//! [`DISARMED_AT`] or severed), and what was in it hits the ground.
//!
//! * **A blade, an axe or a mace**: a recorded drop where there is one (`weapon_drop`), else
//!   the steel ringing as it strikes and bounces, a heavy head thudding first.
//! * **A dagger**: lighter and higher, a skitter.
//! * **A spear, a bow or a gun**: the wood clattering, a gun's iron knocking with it.
//! * **A shield**: a hollow thump on its rim, and its wobble settling.
//! * **A torch**: a dull knock and a spit of the flame.
//!
//! A weapon put away (the arm whole) is not dropped.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::combat::{BodyInjuries, BodyZone, ItemClass, Loadout};

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A weapon arm this wounded lets go (the combat module's `rules::DISARMED_AT`).
pub const DISARMED_AT: f32 = 0.6;
/// Heard within this, m.
pub const DROPPED_M: f32 = 30.0;
/// A recorded drop's level.
const DROP_RMS: f32 = 0.035;

/// Whether the arm on `side` (0 left, 1 right) can't hold a weapon.
pub fn arm_ruined(inj: &BodyInjuries, side: usize) -> bool {
    let zones = if side == 0 {
        [BodyZone::ForearmL, BodyZone::HandL]
    } else {
        [BodyZone::ForearmR, BodyZone::HandR]
    };
    zones.iter().any(|z| {
        let z = inj.get(*z);
        z.severed || z.wound >= DISARMED_AT
    })
}

/// What fell, by how it sounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fell {
    Steel { heavy: bool },
    Dagger,
    Wood { iron: bool },
    Shield,
    Torch,
}

impl Fell {
    pub fn of(class: ItemClass) -> Option<Self> {
        Some(match class {
            ItemClass::None | ItemClass::SpellFocus => return None,
            ItemClass::OneHandedBlade | ItemClass::TwoHandedBlade => Self::Steel { heavy: false },
            ItemClass::Axe | ItemClass::Mace | ItemClass::TwoHandedAxe => {
                Self::Steel { heavy: true }
            }
            ItemClass::Dagger => Self::Dagger,
            ItemClass::Spear | ItemClass::Bow => Self::Wood { iron: false },
            ItemClass::Firearm => Self::Wood { iron: true },
            ItemClass::Shield => Self::Shield,
            ItemClass::Torch => Self::Torch,
        })
    }

    pub fn cue(self) -> &'static str {
        match self {
            Self::Steel { .. } => "dropped.steel",
            Self::Dagger => "dropped.dagger",
            Self::Wood { .. } => "dropped.wood",
            Self::Shield => "dropped.shield",
            Self::Torch => "dropped.torch",
        }
    }
}

/// Steel striking the ground and bouncing: `hz` its ring, `force` the first strike.
fn ring(f: &mut Foley, rng: &mut Noise, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    for (k, (dt, share)) in [(0.0, 1.0), (0.15, 0.5), (0.26, 0.28), (0.33, 0.12)]
        .into_iter()
        .enumerate()
    {
        let t = at + dt * rng.range(0.85, 1.15);
        f.strike(
            t,
            0.0004,
            force * share,
            modes(
                fs,
                hz * (1.0 + k as f32 * 0.012),
                &[(1.0, 0.3, 1.0), (2.76, 0.18, 0.6), (5.4, 0.09, 0.3)],
            ),
        );
        let b = f.burst(
            t,
            0.05,
            Biquad::bandpass(fs, 700.0, 0.8),
            0.15 * force * share,
            0.004,
        );
        b.grains = 0.4;
    }
}

/// Wood clattering down: a shaft's two ends and a roll.
fn wood(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    for (dt, share) in [(0.0, 1.0), (0.09, 0.8), (0.24, 0.4), (0.34, 0.2)] {
        f.strike(
            at + dt * rng.range(0.85, 1.15),
            0.002,
            force * share,
            modes(
                fs,
                rng.range(380.0, 520.0),
                &[(1.0, 0.04, 1.0), (2.3, 0.025, 0.5), (4.1, 0.012, 0.25)],
            ),
        );
    }
}

/// What fell hitting the ground.
pub(crate) fn dropped_sound(
    fs: f32,
    what: Fell,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4452_4f50),
    };
    m.len = match what {
        Fell::Steel { heavy } => {
            if heavy {
                // The head lands first.
                m.foley.strike(
                    0.0,
                    0.006,
                    0.25,
                    modes(
                        fs,
                        rng.range(140.0, 190.0),
                        &[(1.0, 0.06, 1.0), (2.6, 0.03, 0.4)],
                    ),
                );
            }
            if !rec.take(&mut m.foley, "weapon_drop", 0.0, DROP_RMS, 1.2) {
                let hz = rng.range(850.0, 1_300.0) * if heavy { 0.8 } else { 1.0 };
                ring(&mut m.foley, &mut rng, 0.02, hz, 0.45);
            }
            1.3
        }
        Fell::Dagger => {
            let hz = rng.range(1_700.0, 2_300.0);
            ring(&mut m.foley, &mut rng, 0.0, hz, 0.3);
            let b = m
                .foley
                .burst(0.3, 0.15, Biquad::bandpass(fs, 2_200.0, 0.8), 0.015, 0.02);
            b.grains = 0.8;
            0.8
        }
        Fell::Wood { iron } => {
            wood(&mut m.foley, &mut rng, 0.0, 0.5);
            if iron {
                for at in [0.02, 0.11] {
                    m.foley.strike(
                        at,
                        0.0008,
                        0.3,
                        modes(
                            fs,
                            rng.range(600.0, 800.0),
                            &[(1.0, 0.08, 1.0), (3.1, 0.04, 0.4)],
                        ),
                    );
                }
            }
            0.9
        }
        Fell::Shield => {
            // The rim, then the face, then rocking still.
            m.foley.strike(
                0.0,
                0.006,
                0.9,
                modes(
                    fs,
                    rng.range(170.0, 220.0),
                    &[(1.0, 0.09, 1.0), (1.9, 0.05, 0.5), (3.3, 0.03, 0.2)],
                ),
            );
            let b = m
                .foley
                .burst(0.0, 0.12, Biquad::lowpass(fs, 600.0, 0.7), 0.15, 0.003);
            b.grains = 0.3;
            let mut t = 0.22;
            let mut force = 0.35;
            while force > 0.03 {
                m.foley.strike(
                    t,
                    0.004,
                    force,
                    modes(
                        fs,
                        rng.range(200.0, 260.0),
                        &[(1.0, 0.05, 1.0), (2.2, 0.03, 0.4)],
                    ),
                );
                t += 0.11 * (force / 0.35).sqrt() + 0.04;
                force *= 0.6;
            }
            1.4
        }
        Fell::Torch => {
            wood(&mut m.foley, &mut rng, 0.0, 0.35);
            let b = m
                .foley
                .burst(0.05, 0.5, Biquad::bandpass(fs, 2_500.0, 0.6), 0.03, 0.03);
            b.grains = 0.9;
            0.9
        }
    };
    m
}

/// Bodies' hands, followed.
#[derive(Resource, Default)]
pub struct Drops {
    held: HashMap<Entity, Loadout>,
    played: u64,
    heard: Vec<Fell>,
}

impl Drops {
    /// What has been heard (tests).
    pub fn heard(&self) -> &[Fell] {
        &self.heard
    }
}

/// Weapons let fall from ruined arms, heard (`Update`).
pub(crate) fn dropped_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    bodies: Query<(Entity, &Loadout, &BodyInjuries, &GlobalTransform)>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Drops>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    let mut moments: Vec<(DVec3, Fell)> = Vec::new();
    let mut seen: std::collections::HashSet<Entity> = Default::default();
    for (e, load, inj, gt) in &bodies {
        seen.insert(e);
        let Some(was) = st.held.insert(e, *load) else {
            continue;
        };
        if was == *load {
            continue;
        }
        let both = was.two_handed || was.main.needs_both_hands();
        // The main hand is the right; a two-handed weapon falls from either.
        if was.main != ItemClass::None
            && load.main == ItemClass::None
            && (arm_ruined(inj, 1) || (both && arm_ruined(inj, 0)))
            && let Some(f) = Fell::of(was.main)
        {
            moments.push((gt.translation(), f));
        }
        if was.off != ItemClass::None
            && load.off == ItemClass::None
            && arm_ruined(inj, 0)
            && let Some(f) = Fell::of(was.off)
        {
            moments.push((gt.translation(), f));
        }
    }
    st.held.retain(|e, _| seen.contains(e));
    if moments.is_empty() || !audio.is_running() || !settings.combat {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (feet, what) in moments {
        if feet.distance(ears) > f64::from(DROPPED_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x4452_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = dropped_sound(fs, what, seed, &mut recordings, wait);
        // It falls from the hand: heard as it lands, at the feet and a little out.
        let at = feet + DVec3::Y * 0.1;
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(at)
                .range(1.0, DROPPED_M)
                .gain_db(6.0)
                .delay(0.3)
                .reverb(0.2),
        );
        if !id.is_none() {
            st.heard.push(what);
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.1,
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
    fn everything_dropped_lands_and_ends() {
        let mut rec = Recordings::default();
        for what in [
            Fell::Steel { heavy: false },
            Fell::Steel { heavy: true },
            Fell::Dagger,
            Fell::Wood { iron: false },
            Fell::Wood { iron: true },
            Fell::Shield,
            Fell::Torch,
        ] {
            let mut m = dropped_sound(FS, what, 9, &mut rec, false);
            let mut buf = vec![0.0f32; (3.0 * FS) as usize];
            let n = m.fill(&mut buf);
            assert!(n < buf.len(), "{what:?} never ends");
            let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert!(peak > 0.01 && peak < 0.99, "{what:?} {peak}");
        }
    }
}
