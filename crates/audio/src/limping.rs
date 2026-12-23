//! Limping heard: a leg that can't take its share (Animation's `wounds.rs`: a knee locked by a
//! blunt blow, a thigh or a shin wounded to [`LIMP_AT`], from the combat module's
//! [`BodyInjuries`]; or `lame_l` / `lame_r`, an old wound or a bad hip, the hurt helped home)
//! swings through stiff, round the side, and the foot scuffs the ground as it comes.
//!
//! * **Each step of the bad leg** (Animation's `footstep` event on that foot): the toe dragged
//!   and scraping before it lands, under the footstep itself (`footstep.rs`), and the clothes.
//! * **Now and then** ([`WINCE_EVERY`] steps of the bad leg): a sharp breath through the teeth
//!   as the weight comes onto it.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationEvent, AnimationParams};
use engine_world::combat::{BodyInjuries, BodyZone};

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A thigh or shin wounded this much limps (Animation's `wounds::LEG_GIVES_OUT`).
pub const LIMP_AT: f32 = 0.6;
/// A wince every this many steps of the bad leg.
pub const WINCE_EVERY: u32 = 5;
/// Heard within this, m.
pub const LIMP_M: f32 = 15.0;

/// Which legs limp (left, right): a locked knee, a thigh or shin wounded past [`LIMP_AT`], or
/// lame by Animation's parameters; not a leg that can't hold at all (that kneels, see
/// `hobbled.rs`).
pub fn limping(inj: Option<&BodyInjuries>, params: Option<&AnimationParams>) -> [bool; 2] {
    use BodyZone::*;
    let legs = [[ThighL, KneeL, ShinL], [ThighR, KneeR, ShinR]];
    let lame = ["lame_l", "lame_r"];
    std::array::from_fn(|side| {
        let [thigh, knee, shin] = legs[side];
        let hurt = inj.is_some_and(|i| {
            let out = [thigh, knee, shin].iter().any(|z| i.get(*z).severed)
                || i.get(knee).wound >= crate::hobbled::LEG_GIVES_OUT;
            !out && (i.get(knee).joint_locked
                || i.get(thigh).wound >= LIMP_AT
                || i.get(shin).wound >= LIMP_AT)
        });
        hurt || params.is_some_and(|p| p.get(lame[side]) > 0.5)
    })
}

/// One step of the bad leg; `wince` with a breath through the teeth.
pub(crate) fn limp_sound(
    fs: f32,
    wince: bool,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4c49_4d50),
    };
    // The toe dragged round: a short scrape that ends as the foot lands.
    let b = m.foley.burst(
        0.0,
        0.2,
        Biquad::bandpass(fs, rng.range(1_200.0, 1_800.0), 0.7),
        0.08,
        0.13,
    );
    b.grains = 0.85;
    rec.take(&mut m.foley, "cloth", 0.0, 0.01, 0.3);
    if wince {
        let b = m
            .foley
            .burst(0.05, 0.28, Biquad::bandpass(fs, 3_300.0, 1.3), 0.018, 0.06);
        b.grains = 0.05;
    }
    m.len = if wince { 0.5 } else { 0.3 };
    m
}

/// Bad legs' steps, counted.
#[derive(Resource, Default)]
pub struct Limps {
    steps: HashMap<Entity, u32>,
    played: u64,
    heard: u32,
}

impl Limps {
    /// Steps of a bad leg heard (tests).
    pub fn heard(&self) -> u32 {
        self.heard
    }
}

/// Limping steps, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn limp_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut events: MessageReader<AnimationEvent>,
    bodies: Query<(
        &GlobalTransform,
        Option<&BodyInjuries>,
        Option<&AnimationParams>,
    )>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Limps>,
    mut cues: MessageWriter<AudioCue>,
) {
    let mut steps: Vec<(DVec3, bool)> = Vec::new();
    for ev in events.read() {
        // Animation's `footstep`, or NPC AI's fallback mover's `footstep_left` / `_right`.
        if !ev.name.starts_with("footstep") {
            continue;
        }
        let side = match ev.bone.as_deref() {
            Some(b) if b.ends_with("_l") || b.ends_with("left") => 0,
            Some(b) if b.ends_with("_r") || b.ends_with("right") => 1,
            _ => continue,
        };
        let Ok((gt, inj, params)) = bodies.get(ev.entity) else {
            continue;
        };
        if !limping(inj, params)[side] {
            continue;
        }
        let n = state.steps.entry(ev.entity).or_insert(0);
        *n += 1;
        steps.push((gt.translation(), *n % WINCE_EVERY == 2));
    }
    if steps.is_empty() || !audio.is_running() || !settings.rescue {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (feet, wince) in steps {
        if feet.distance(ears) > f64::from(LIMP_M) {
            continue;
        }
        state.played += 1;
        let seed = 0x4c49_0000 ^ state.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = limp_sound(fs, wince, seed, &mut recordings, wait);
        let at = feet + DVec3::Y * 0.1;
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(at)
                .range(1.0, LIMP_M)
                .gain_db(6.0)
                .reverb(0.1),
        );
        if !id.is_none() {
            state.heard += 1;
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: "limping.step".into(),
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
    fn a_limping_step_scrapes_and_ends() {
        let mut rec = Recordings::default();
        for wince in [false, true] {
            let mut m = limp_sound(FS, wince, 3, &mut rec, false);
            let mut buf = vec![0.0f32; FS as usize];
            let n = m.fill(&mut buf);
            assert!(n < buf.len());
            let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert!(peak > 0.003 && peak < 0.99, "{peak}");
        }
    }

    #[test]
    fn a_locked_knee_or_a_lame_param_limps_and_a_leg_that_cannot_hold_does_not() {
        let mut inj = BodyInjuries::default();
        inj.get_mut(BodyZone::KneeL).joint_locked = true;
        assert_eq!(limping(Some(&inj), None), [true, false]);
        let mut p = AnimationParams::default();
        p.set("lame_r", 1.0);
        assert_eq!(limping(None, Some(&p)), [false, true]);
        let mut out = BodyInjuries::default();
        out.get_mut(BodyZone::KneeR).wound = 0.9;
        out.get_mut(BodyZone::ShinR).wound = 0.9;
        assert_eq!(limping(Some(&out), None), [false, false]);
    }
}
