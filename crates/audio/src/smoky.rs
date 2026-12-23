//! Getting out through smoke, heard: NPC AI's fleeing from a fire (the tavern burning) and
//! Animation's people in a fire (`build/humanoid/fire.rs`).
//!
//! * **A coughing fit** (trigger `cough`): three hacking coughs in time with the clip
//!   ([`COUGHS`]), raw from the smoke, muffled by the forearm when it is over the mouth
//!   (`smoke` up), then a wheezing breath drawn in.
//! * **Through the sleeve** (`smoke` up while they move): rasping breaths through the cloth
//!   every [`SLEEVE_BREATH_S`], for the [`MOST_SMOKY`] nearest.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Animation's trigger and parameter (`build/humanoid/fire.rs`).
pub const COUGH: &str = "cough";
pub const SMOKE: &str = "smoke";
/// When each cough comes in the clip (s).
pub const COUGHS: [f32; 3] = [0.35, 0.8, 1.2];
/// Between breaths through the sleeve (s).
pub const SLEEVE_BREATH_S: f64 = 1.1;
/// At most this many heard breathing through their sleeves at once.
pub const MOST_SMOKY: usize = 3;
/// Moving at least this fast (m/s) with the arm up: getting out.
const MOVING: f64 = 0.8;
/// Heard within this, m.
pub const SMOKY_M: f32 = 30.0;

/// A moment in the smoke.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Smoky {
    /// A coughing fit; `sleeve` when the arm is over the mouth.
    Fit { sleeve: bool },
    /// A breath through the sleeve.
    Sleeve,
}

impl Smoky {
    pub fn cue(self) -> &'static str {
        match self {
            Self::Fit { .. } => "smoky.cough",
            Self::Sleeve => "smoky.sleeve",
        }
    }
}

/// One cough: the chest's thump, the throat's rasp, the breath.
fn hack(f: &mut Foley, rng: &mut Noise, at: f32, chest: f32, amp: f32, sleeve: bool) {
    let fs = f.fs;
    let len = rng.range(0.15, 0.22);
    f.strike(
        at,
        0.004,
        0.35 * amp,
        modes(fs, chest * 0.22, &[(1.0, 0.05, 1.0)]),
    );
    // Through the sleeve the throat is dull and the air hardly hisses.
    let (body, hiss) = if sleeve { (0.4, 0.02) } else { (0.55, 0.08) };
    let b = f.burst(at, len, Biquad::bandpass(fs, chest, 1.4), body * amp, 0.03);
    b.glide = Some((chest * 1.1, chest * 0.8, 1.4));
    b.grains = 0.55;
    let b = f.burst(
        at + 0.01,
        len * 0.8,
        Biquad::bandpass(fs, chest * if sleeve { 1.6 } else { 2.6 }, 1.8),
        0.25 * amp,
        0.05,
    );
    b.grains = 0.4;
    f.burst(
        at + 0.02,
        len * 1.2,
        Biquad::highpass(fs, 2_500.0, 0.7),
        hiss * amp,
        0.1,
    );
}

/// One moment.
pub(crate) fn smoky_sound(
    fs: f32,
    what: Smoky,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    // Lower in a man's chest, higher in a woman's or a child's.
    let high = look.is_some_and(|(sex, age)| sex < 0.5 || age < 14.0);
    let chest = if high {
        rng.range(750.0, 1_000.0)
    } else {
        rng.range(450.0, 650.0)
    };
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x534d_4f4b),
    };
    m.len = match what {
        Smoky::Fit { sleeve } => {
            for (k, at) in COUGHS.into_iter().enumerate() {
                let amp = if k == 0 { 1.0 } else { rng.range(0.7, 0.9) };
                if !rec.take(&mut m.foley, "cough", at, 0.05 * amp, 0.4) {
                    hack(&mut m.foley, &mut rng, at, chest, amp, sleeve);
                }
            }
            // A wheeze drawn in after.
            let b = m
                .foley
                .burst(1.55, 0.5, Biquad::bandpass(fs, 1_900.0, 2.2), 0.05, 0.35);
            b.glide = Some((1_600.0, 2_400.0, 0.5));
            b.grains = 0.5;
            2.3
        }
        Smoky::Sleeve => {
            // In and out through the cloth: a dull rasp.
            for (at, len, a, b) in [(0.0, 0.3, 900.0, 1_300.0), (0.38, 0.35, 1_100.0, 750.0)] {
                let s = m
                    .foley
                    .burst(at, len, Biquad::bandpass(fs, a, 0.9), 0.035, 0.35 * len);
                s.glide = Some((a, b, len));
                s.grains = 0.8;
            }
            1.0
        }
    };
    m
}

/// Getting out through smoke, heard.
#[derive(Resource, Default)]
pub struct Smokes {
    /// Each one with the arm up: where it was, and its next breath.
    sleeves: HashMap<Entity, (DVec3, f64)>,
    played: u64,
    heard: Vec<Smoky>,
}

impl Smokes {
    /// What has been heard (tests).
    pub fn heard(&self) -> &[Smoky] {
        &self.heard
    }
}

/// Coughs and breaths through the sleeve (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn smoky_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    people: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    bodies: Query<&GlobalTransform>,
    looks: Looks,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Smokes>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let dt = f64::from(time.delta_secs()).max(1e-3);
    let ears = audio.listener_position();
    let st = &mut *state;
    let mut found: Vec<(Entity, Smoky, DVec3)> = Vec::new();
    for t in triggers.read() {
        if t.name != COUGH {
            continue;
        }
        let Ok(gt) = bodies.get(t.entity) else {
            continue;
        };
        let sleeve = people
            .get(t.entity)
            .is_ok_and(|(_, p, _)| p.get(SMOKE) > 0.5);
        found.push((t.entity, Smoky::Fit { sleeve }, gt.translation()));
    }
    let mut due: Vec<(f64, Entity, DVec3)> = Vec::new();
    let mut seen: std::collections::HashSet<Entity> = Default::default();
    for (e, params, gt) in &people {
        if params.get(SMOKE) <= 0.5 {
            continue;
        }
        seen.insert(e);
        let p = gt.translation();
        let s = st.sleeves.entry(e).or_insert((p, now + 0.6));
        let moved = (p - s.0).length() / dt;
        s.0 = p;
        // No breath through the sleeve over a coughing fit.
        if found.iter().any(|f| f.0 == e) {
            s.1 = now + 2.4;
        }
        if moved >= MOVING && now >= s.1 {
            due.push((p.distance(ears), e, p));
        }
    }
    st.sleeves.retain(|e, _| seen.contains(e));
    due.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, e, p) in due.into_iter().take(MOST_SMOKY) {
        if let Some(s) = st.sleeves.get_mut(&e) {
            s.1 = (s.1 + SLEEVE_BREATH_S).max(now);
        }
        found.push((e, Smoky::Sleeve, p));
    }
    if found.is_empty() || !audio.is_running() || !settings.fright {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (who, what, feet) in found {
        if feet.distance(ears) > f64::from(SMOKY_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x534d_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let look = look_of(&looks, who);
        let m = smoky_sound(fs, what, seed, look, &mut recordings, wait);
        let at = feet + DVec3::Y * 1.5;
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(at)
                .range(1.5, SMOKY_M)
                .gain_db(if what == Smoky::Sleeve { 2.0 } else { 4.0 })
                .reverb(0.15),
        );
        if !id.is_none() {
            st.heard.push(what);
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: if what == Smoky::Sleeve { 0.02 } else { 0.15 },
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
    fn three_coughs_in_time_with_the_clip_and_a_breath_through_the_sleeve() {
        let mut rec = Recordings::default();
        let mut m = smoky_sound(FS, Smoky::Fit { sleeve: false }, 4, None, &mut rec, false);
        let mut buf = vec![0.0f32; (4.0 * FS) as usize];
        let n = m.fill(&mut buf);
        assert!(n < buf.len(), "never ends");
        let peak = |a: f32, b: f32| {
            buf[(a * FS) as usize..(b * FS) as usize]
                .iter()
                .fold(0.0f32, |x, v| x.max(v.abs()))
        };
        let all = peak(0.0, n as f32 / FS);
        assert!(all > 0.02 && all < 0.99, "{all}");
        for at in COUGHS {
            assert!(peak(at, at + 0.1) > 0.3 * all, "no cough at {at}");
        }
        assert!(peak(0.0, 0.3) < 0.1 * all, "a cough before the first");
        let mut m = smoky_sound(FS, Smoky::Sleeve, 4, None, &mut rec, false);
        let mut buf = vec![0.0f32; (2.0 * FS) as usize];
        let n = m.fill(&mut buf);
        assert!(n < buf.len() && buf[..n].iter().any(|v| v.abs() > 0.003));
    }
}
