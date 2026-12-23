//! Sitting round a campfire, heard: Animation's camp clips (`build/humanoid/camp.rs`), on the
//! game's `sit_ground` and its `poke_fire` and `warm_hands_seated` triggers. The fire itself
//! is [`crate::hearths`]'; this is the people by it.
//!
//! * **Sitting down** (`sit_ground` up): the feet as the body squats, a hand back onto the
//!   ground ([`HAND_DOWN_AT`]), the seat settling on the earth ([`SEAT_DOWN_AT`]) and the legs
//!   crossed under the clothes.
//! * **Getting up** (`sit_ground` down): a hand pushed into the ground, a breath of effort as
//!   the weight rocks over the feet ([`PUSH_AT`]), the feet set, the clothes.
//! * **Poking the fire** (`poke_fire`): the stick picked up from beside the hip
//!   ([`STICK_TAKEN_AT`]), five stirs of the embers ([`STIRS`]): each a crunch of coals, the
//!   fire flaring and popping as it is turned; the stick laid down again ([`STICK_LAID_AT`]).
//! * **Warming the hands** (`warm_hands_seated`): the sleeves as the palms go out to the fire,
//!   a long contented breath out, the palms chafed together once warm, the sleeves back.
//!
//! Recorded grit, cloth, a body settling, firewood and a campfire's crackle where there are
//! takes, synthesis under them.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::rescue::{body_down, scuff, sleeve};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Animation's names and times (s) in its clips (`build/humanoid/camp.rs`).
pub const SIT_GROUND: &str = "sit_ground";
pub const POKE_FIRE: &str = "poke_fire";
pub const WARM_HANDS_SEATED: &str = "warm_hands_seated";
pub const SIT_TO_GROUND_SECS: f32 = 2.6;
pub const STAND_FROM_GROUND_SECS: f32 = 2.4;
pub const POKE_FIRE_SECS: f32 = 4.4;
pub const WARM_HANDS_SEATED_SECS: f32 = 4.0;
pub const STICK_TAKEN_AT: f32 = 0.5;
pub const STICK_LAID_AT: f32 = 3.9;
/// The stick's tip in the embers.
pub const STIRS: [f32; 5] = [1.2, 1.7, 2.2, 2.7, 3.1];
/// Sitting down: the squat, the right hand back on the ground, the seat down (0.3, 0.55 and
/// 0.75 of the clip).
const SQUAT_AT: f32 = 0.3 * SIT_TO_GROUND_SECS;
pub const HAND_DOWN_AT: f32 = 0.55 * SIT_TO_GROUND_SECS;
pub const SEAT_DOWN_AT: f32 = 0.75 * SIT_TO_GROUND_SECS;
/// Getting up: the hand gathered under, rocked over the feet, risen (0.3, 0.55, 0.8).
const GATHER_AT: f32 = 0.3 * STAND_FROM_GROUND_SECS;
pub const PUSH_AT: f32 = 0.55 * STAND_FROM_GROUND_SECS;
const RISEN_AT: f32 = 0.8 * STAND_FROM_GROUND_SECS;
const _: () = assert!(STIRS[4] < STICK_LAID_AT && SQUAT_AT < HAND_DOWN_AT && GATHER_AT < PUSH_AT);
/// Heard within this, m.
pub const CAMP_M: f32 = 10.0;

/// A moment by the fire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Camp {
    SitDown,
    GetUp,
    PokeFire,
    WarmHands,
}

impl Camp {
    pub fn of(name: &str) -> Option<Self> {
        Some(match name {
            POKE_FIRE => Self::PokeFire,
            WARM_HANDS_SEATED => Self::WarmHands,
            _ => return None,
        })
    }

    pub fn cue(self) -> &'static str {
        match self {
            Self::SitDown => "camp.sit_down",
            Self::GetUp => "camp.get_up",
            Self::PokeFire => "camp.poke_fire",
            Self::WarmHands => "camp.warm_hands",
        }
    }
}

/// The stick picked up or laid down: dry wood knocking on the ground.
fn stick(f: &mut Foley, rec: &mut Rec, rng: &mut Noise, at: f32) {
    if !rec.take(f, "firewood", at, 0.005, 0.3) {
        let fs = f.fs;
        f.strike(
            at,
            0.002,
            0.05,
            modes(
                fs,
                rng.range(650.0, 950.0),
                &[(1.0, 0.03, 1.0), (2.7, 0.015, 0.4)],
            ),
        );
    }
    scuff(f, rec, at + 0.02, 0.35);
}

/// The stick turning the embers at `at`: the coals crunching, the fire flaring and popping.
fn stir(f: &mut Foley, rec: &mut Rec, rng: &mut Noise, at: f32) {
    let fs = f.fs;
    let c = f.burst(
        at,
        rng.range(0.08, 0.14),
        Biquad::bandpass(fs, rng.range(1_500.0, 2_200.0), 0.8),
        0.025,
        0.1,
    );
    c.grains = 0.9;
    if !rec.take(f, "fire_camp", at + 0.03, 0.02, 0.45) {
        let w = f.burst(at + 0.03, 0.4, Biquad::lowpass(fs, 900.0, 0.7), 0.03, 0.3);
        w.grains = 0.3;
    }
    for _ in 0..(3 + rng.next_u32() % 4) {
        let t = at + rng.range(0.02, 0.5);
        f.strike(
            t,
            0.0004,
            rng.range(0.01, 0.03),
            modes(fs, rng.range(2_000.0, 5_000.0), &[(1.0, 0.004, 1.0)]),
        );
    }
}

/// A breath let out: `len` s of air through the lips.
fn breath(f: &mut Foley, at: f32, len: f32, amp: f32) {
    let fs = f.fs;
    let b = f.burst(at, len, Biquad::bandpass(fs, 1_000.0, 0.7), amp, 0.15);
    b.glide = Some((1_150.0, 750.0, 0.7));
}

/// One moment by the fire.
pub(crate) fn camp_sound(
    fs: f32,
    what: Camp,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4341_4d50),
    };
    let f = &mut m.foley;
    let len = match what {
        Camp::SitDown => {
            sleeve(f, &mut rec, 0.15);
            scuff(f, &mut rec, SQUAT_AT - 0.1, 0.6);
            scuff(f, &mut rec, HAND_DOWN_AT, 0.6);
            body_down(f, &mut rec, &mut rng, SEAT_DOWN_AT, 0.3);
            // The legs crossed under the clothes.
            rec.take(f, "cloth", SEAT_DOWN_AT + 0.2, 0.01, 0.5);
            scuff(f, &mut rec, SEAT_DOWN_AT + 0.4, 0.3);
            SIT_TO_GROUND_SECS + 0.3
        }
        Camp::GetUp => {
            sleeve(f, &mut rec, 0.1);
            scuff(f, &mut rec, GATHER_AT, 0.6);
            rec.take(f, "cloth", GATHER_AT + 0.2, 0.01, 0.5);
            scuff(f, &mut rec, PUSH_AT, 0.7);
            breath(f, PUSH_AT - 0.05, 0.3, 0.008);
            scuff(f, &mut rec, RISEN_AT, 0.45);
            sleeve(f, &mut rec, RISEN_AT + 0.1);
            STAND_FROM_GROUND_SECS + 0.3
        }
        Camp::PokeFire => {
            sleeve(f, &mut rec, 0.1);
            stick(f, &mut rec, &mut rng, STICK_TAKEN_AT);
            for at in STIRS {
                stir(f, &mut rec, &mut rng, at);
            }
            stick(f, &mut rec, &mut rng, STICK_LAID_AT);
            POKE_FIRE_SECS + 0.3
        }
        Camp::WarmHands => {
            // The palms held out and drawn back: softer than an arm swung out of a sleeve.
            rec.take(f, "cloth", 0.1, 0.006, 0.5);
            breath(f, 1.0, 1.1, 0.12);
            // The palms turned and chafed together once they have the heat.
            rec.take(f, "rub_hands", 2.3, 0.016, 0.7);
            rec.take(f, "cloth", 3.2, 0.006, 0.5);
            WARM_HANDS_SEATED_SECS + 0.2
        }
    };
    m.len = len;
    m.foley.last(len);
    m
}

/// The people by the fire, heard.
#[derive(Resource, Default)]
pub struct Camps {
    /// Each one's `sit_ground` last frame.
    sitting: HashMap<Entity, f32>,
    running: bool,
    played: u64,
    heard: Vec<Camp>,
}

impl Camps {
    /// What has been heard (tests).
    pub fn heard(&self) -> &[Camp] {
        &self.heard
    }
}

/// Sitting down by the fire, poking it, warming the hands, getting up (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn camp_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut triggers: MessageReader<AnimationTrigger>,
    people: Query<(Entity, &AnimationParams)>,
    bodies: Query<&GlobalTransform>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Camps>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    let mut found: Vec<(Entity, Camp)> = triggers
        .read()
        .filter_map(|t| Camp::of(&t.name).map(|c| (t.entity, c)))
        .collect();
    let mut seen: std::collections::HashSet<Entity> = Default::default();
    for (e, params) in &people {
        let v = params.get(SIT_GROUND);
        let was = st.sitting.get(&e).copied().unwrap_or(0.0);
        if v != 0.0 || was != 0.0 {
            seen.insert(e);
            st.sitting.insert(e, v);
        }
        if !st.running {
            continue;
        }
        if was <= 0.5 && v > 0.5 {
            found.push((e, Camp::SitDown));
        } else if was > 0.5 && v <= 0.5 {
            found.push((e, Camp::GetUp));
        }
    }
    st.running = true;
    st.sitting.retain(|e, _| seen.contains(e));
    if found.is_empty() || !audio.is_running() || !settings.hearths {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (who, what) in found {
        let Ok(gt) = bodies.get(who) else {
            continue;
        };
        let at = gt.translation() + DVec3::Y * 0.4;
        if at.distance(ears) > f64::from(CAMP_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x4341_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = camp_sound(fs, what, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(at)
                .range(1.0, CAMP_M)
                .gain_db(3.0)
                .reverb(0.15),
        );
        if !id.is_none() {
            st.heard.push(what);
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.02,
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
    fn each_moment_by_the_fire_is_heard_on_its_clip_and_ends() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        for wait in [false, true] {
            let mut rec = if wait {
                Recordings::with_root(root.clone())
            } else {
                Recordings::default()
            };
            for (what, at) in [
                (Camp::SitDown, SEAT_DOWN_AT),
                (Camp::GetUp, PUSH_AT),
                (Camp::PokeFire, STIRS[0]),
                (Camp::WarmHands, 1.2),
            ] {
                let mut m = camp_sound(FS, what, 5, &mut rec, wait);
                let mut buf = vec![0.0f32; (6.0 * FS) as usize];
                let n = m.fill(&mut buf);
                assert!(n < buf.len(), "{what:?} never ends");
                let peak = |a: f32, b: f32| {
                    buf[(a * FS) as usize..(b * FS) as usize]
                        .iter()
                        .fold(0.0f32, |x, v| x.max(v.abs()))
                };
                let all = peak(0.0, n as f32 / FS);
                assert!(all > 0.002 && all < 0.99, "{what:?} {all}");
                assert!(
                    peak(at, at + 0.15) > 0.1 * all,
                    "{what:?} quiet at {at}: {} of {all} wait {wait}",
                    peak(at, at + 0.15)
                );
            }
        }
    }
}
