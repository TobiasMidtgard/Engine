//! Second looks and backing off, heard from Animation's wary clips (`anim::wary`):
//!
//! * **A double take** (`double_take`, [`DOUBLE_TAKE_S`]): a glance away (the clothes as the
//!   shoulders turn), the head snapping back at [`SNAPPED_AT`] with a sharp "hm?" through the
//!   nose, a half step in to peer at [`STEP_IN_AT`] and back at [`STEP_BACK_AT`].
//! * **Placating** (the param `placate` up past [`ON`]): hands up and open, patting the air,
//!   and the voice going with them, low and slow: "easy... easy now", again every
//!   [`EASY_EVERY_S`] while it lasts, a soft "shh" between.
//! * **Menacing** (the param `menace` up past [`ON`]): coming on with a knife held out low,
//!   breath hissed in through the teeth and let out in a low growl, again every
//!   [`MENACE_EVERY_S`] while it lasts, heavier the first time.
//! * **Heard something** (the RPG's story event `heard_noise`, actor the listener: a footstep,
//!   a creak, a stone): a breath caught short, the shoulders turning, a quiet rising "hm?".
//!   Once per listener in [`HEARD_AGAIN_S`].
//! * **Nothing there** (`looked_about`: they went to look and found no one): a breath let out
//!   through the nose, a low falling "hm", and a foot turning to go back.
//!
//! Heard within [`WARY_M`]; the nearest [`MOST_GOING`] placating or menacing.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::babble::{Babble, VoiceProfile};
use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Animation's double take (`build/humanoid/wary.rs`), s: the head back on what it saw at
/// [`SNAPPED_AT`], the right foot down from its half step in at [`STEP_IN_AT`] and back at
/// [`STEP_BACK_AT`] (the keys' lifted foot at 1.08 and 1.98, planted at 1.25 and 2.15).
pub const DOUBLE_TAKE_S: f32 = 2.4;
pub const SNAPPED_AT: f32 = 0.78;
pub const STEP_IN_AT: f32 = 1.22;
pub const STEP_BACK_AT: f32 = 2.12;
const _: () = assert!(SNAPPED_AT < STEP_IN_AT && STEP_IN_AT < STEP_BACK_AT);
const _: () = assert!(STEP_BACK_AT < DOUBLE_TAKE_S);

/// The game's params (0..1) for the placating and the menacing layers.
pub const PLACATE: &str = "placate";
pub const MENACE: &str = "menace";
/// Up past this a layer is on; back under [`OFF`] it is off.
pub const ON: f32 = 0.5;
pub const OFF: f32 = 0.3;
/// While placating, "easy" again this often, s; while menacing, a growl this often.
pub const EASY_EVERY_S: f64 = 3.4;
pub const MENACE_EVERY_S: f64 = 3.8;
/// A listener who heard something is heard catching it again only after this, s.
pub const HEARD_AGAIN_S: f64 = 6.0;
/// Heard within this, m.
pub const WARY_M: f32 = 25.0;
/// The nearest this many placating or menacing are heard.
pub const MOST_GOING: usize = 3;

const CLOTH_RMS: f32 = 0.014;

/// What is heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wary {
    DoubleTake,
    /// "Easy, easy"; `first`: the hands just came up.
    Placate {
        first: bool,
    },
    /// A growl over a knife; `first`: it just came out.
    Menace {
        first: bool,
    },
    /// Something heard (the RPG's `heard_noise`): a breath caught, the head turning, "hm?".
    Heard,
    /// Gone to look and found nothing (`looked_about`): a breath out through the nose, a low
    /// "hmph", and the turn back.
    NothingThere,
}

impl Wary {
    pub fn cue(self) -> &'static str {
        match self {
            Wary::DoubleTake => "wary.double_take",
            Wary::Placate { .. } => "wary.placate",
            Wary::Menace { .. } => "wary.menace",
            Wary::Heard => "wary.heard",
            Wary::NothingThere => "wary.nothing_there",
        }
    }
}

/// What soothes: the first when the hands come up, the others after.
const EASY: [&str; 4] = [
    "Easy... easy now.",
    "Easy.",
    "Steady... steady.",
    "Easy, easy.",
];

/// A foot set down on the ground in a half step: a soft scuff.
fn scuff(m: &mut MomentSound, rng: &mut Noise, at: f32) {
    let fs = m.fs;
    m.foley.burst(
        at,
        0.05,
        Biquad::lowpass(fs, rng.range(500.0, 800.0), 0.8),
        0.12,
        0.08,
    );
    let g = m.foley.burst(
        at,
        0.09,
        Biquad::bandpass(fs, rng.range(1_800.0, 2_800.0), 0.8),
        0.025,
        0.1,
    );
    g.grains = 0.5;
}

pub(crate) fn wary_sound(
    fs: f32,
    what: Wary,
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
        rng: Noise::new(seed ^ 0x5741_5259),
    };
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(200.0, 240.0)
    } else {
        rng.range(100.0, 125.0)
    };
    match what {
        Wary::DoubleTake => {
            // The glance off: the shoulders turning in the coat.
            rec.take(&mut m.foley, "cloth", 0.2, CLOTH_RMS * 0.6, 0.3);
            // The snap back, and "hm?" through the nose, rising.
            rec.take(&mut m.foley, "cloth", SNAPPED_AT - 0.08, CLOTH_RMS, 0.2);
            m.voice(
                throat,
                base,
                Some(base * 1.5),
                "hm",
                0.5,
                SNAPPED_AT + 0.04,
                0.02,
                SNAPPED_AT + 0.26,
                0.07,
                0.55,
            );
            // The half step in to peer, held; and back.
            scuff(&mut m, &mut rng, STEP_IN_AT);
            scuff(&mut m, &mut rng, STEP_BACK_AT);
            m.len = DOUBLE_TAKE_S + 0.3;
        }
        Wary::Placate { first } => {
            // The hands coming up, a soft "shh" first time; then the words, low and slow.
            let mut at = 0.0;
            if first {
                rec.take(&mut m.foley, "cloth", 0.0, CLOTH_RMS, 0.35);
                let s = m
                    .foley
                    .burst(0.25, 0.5, Biquad::bandpass(fs, 3_200.0, 1.4), 0.03, 0.3);
                s.grains = 0.05;
                at = 0.9;
            }
            let k = if first {
                0
            } else {
                1 + (rng.next_u32() as usize) % (EASY.len() - 1)
            };
            let (sex, age) = look.unwrap_or((if high { 0.0 } else { 1.0 }, 35.0));
            let profile = VoiceProfile::from_look(&format!("wary{seed}"), sex, age);
            let words = Babble::new(fs, EASY[k], profile, "sad", seed | 1);
            let secs = words.secs();
            m.lay(at, 0.55, Box::new(words));
            m.len = at + secs + 0.3;
        }
        Wary::Menace { first } => {
            // Breath hissed in through the teeth, and out in a low growl.
            let loud = if first { 1.0 } else { 0.7 };
            let h = m.foley.burst(
                0.0,
                0.45,
                Biquad::bandpass(fs, 4_200.0, 1.6),
                0.035 * loud,
                0.5,
            );
            h.grains = 0.05;
            m.voice(
                throat,
                base * 0.82,
                Some(base * 0.72),
                "uh",
                0.4 * loud,
                0.5,
                0.12,
                1.25,
                0.25,
                0.5,
            );
            let b = m.foley.burst(
                0.55,
                0.8,
                Biquad::bandpass(fs, 700.0, 0.7),
                0.03 * loud,
                0.2,
            );
            b.grains = 0.1;
            if first {
                // The weight going forward onto the front foot.
                scuff(&mut m, &mut rng, 0.15);
            }
            m.len = 1.8;
        }
        Wary::Heard => {
            // Breath caught short through the nose; the head and shoulders turning to it.
            let b = m
                .foley
                .burst(0.0, 0.16, Biquad::bandpass(fs, 1_900.0, 1.1), 0.02, 0.05);
            b.glide = Some((1_500.0, 2_300.0, 1.1));
            b.grains = 0.1;
            rec.take(&mut m.foley, "cloth", 0.12, CLOTH_RMS * 0.7, 0.3);
            // "Hm?", rising, quieter and slower than a double take's: listening.
            m.voice(
                throat,
                base * 0.95,
                Some(base * 1.35),
                "hm",
                0.28,
                0.42,
                0.04,
                0.72,
                0.1,
                0.5,
            );
            m.len = 1.1;
        }
        Wary::NothingThere => {
            // Breath let out through the nose, a low "hmph", and a foot turning to go back.
            let b = m
                .foley
                .burst(0.0, 0.55, Biquad::bandpass(fs, 1_100.0, 0.8), 0.018, 0.3);
            b.glide = Some((1_300.0, 800.0, 0.8));
            b.grains = 0.1;
            m.voice(
                throat,
                base * 1.05,
                Some(base * 0.8),
                "hm",
                0.3,
                0.5,
                0.03,
                0.7,
                0.08,
                0.5,
            );
            scuff(&mut m, &mut rng, 1.0);
            m.len = 1.5;
        }
    }
    // The foley (cloth, breath, steps) plays as long as the moment.
    let len = m.len;
    m.foley.last(len);
    m
}

/// Who is placating or menacing, and when they are next heard.
#[derive(Resource, Default)]
pub struct Wariness {
    placating: HashMap<Entity, f64>,
    menacing: HashMap<Entity, f64>,
    /// When each listener last caught a noise.
    heard: HashMap<Entity, f64>,
    played: u64,
}

/// Every double take near the listener, and the nearest placating and menacing.
#[allow(clippy::too_many_arguments)]
pub(crate) fn wary_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    mut stories: MessageReader<StoryEvent>,
    people: Query<(Entity, &GlobalTransform, Option<&AnimationParams>)>,
    looks: Looks,
    mut state: ResMut<Wariness>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    let running = audio.is_running() && settings.stealthy;
    let ears = audio.listener_position();
    let mut moments: Vec<(Entity, Wary, DVec3)> = Vec::new();
    for t in triggers.read() {
        if t.name != "double_take" {
            continue;
        }
        if let Ok((e, at, _)) = people.get(t.entity) {
            moments.push((e, Wary::DoubleTake, at.translation() + DVec3::Y * 1.5));
        }
    }
    // Heard the hero, and gone to look and found nothing.
    for s in stories.read() {
        let what = match s.kind.as_str() {
            "heard_noise" => Wary::Heard,
            "looked_about" => Wary::NothingThere,
            _ => continue,
        };
        if let Some(e) = s.actor
            && let Ok((e, at, _)) = people.get(e)
        {
            if what == Wary::Heard {
                if st.heard.get(&e).is_some_and(|t| now - t < HEARD_AGAIN_S) {
                    continue;
                }
                st.heard.insert(e, now);
            }
            moments.push((e, what, at.translation() + DVec3::Y * 1.5));
        }
    }
    // The layers: on past ON, off under OFF; heard while on, the nearest few.
    let mut on: [Vec<(f64, Entity, DVec3)>; 2] = Default::default();
    for (e, t, p) in &people {
        let Some(p) = p else { continue };
        for (k, (param, going)) in [(PLACATE, &mut st.placating), (MENACE, &mut st.menacing)]
            .into_iter()
            .enumerate()
        {
            let v = p.get(param);
            let was = going.contains_key(&e);
            if v >= ON || (was && v > OFF) {
                let at = t.translation() + DVec3::Y * 1.5;
                on[k].push((at.distance(ears), e, at));
            } else if was {
                going.remove(&e);
            }
        }
    }
    for (k, mut list) in on.into_iter().enumerate() {
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (going, every) = if k == 0 {
            (&mut st.placating, EASY_EVERY_S)
        } else {
            (&mut st.menacing, MENACE_EVERY_S)
        };
        for (i, (_, e, at)) in list.into_iter().enumerate() {
            match going.get(&e).copied() {
                None => {
                    going.insert(e, now + every);
                    if i < MOST_GOING {
                        moments.push((
                            e,
                            if k == 0 {
                                Wary::Placate { first: true }
                            } else {
                                Wary::Menace { first: true }
                            },
                            at,
                        ));
                    }
                }
                Some(next) if now >= next => {
                    going.insert(e, now + every);
                    if i < MOST_GOING {
                        moments.push((
                            e,
                            if k == 0 {
                                Wary::Placate { first: false }
                            } else {
                                Wary::Menace { first: false }
                            },
                            at,
                        ));
                    }
                }
                _ => {}
            }
        }
    }
    if !running {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (e, what, p) in moments {
        if p.distance(ears) > f64::from(WARY_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x5741_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = wary_sound(fs, what, seed, look_of(&looks, e), &mut recordings, wait);
        let id = audio.play(m, PlayOptions::at(p).range(1.5, WARY_M).reverb(0.25));
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.4,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    fn render(what: Wary) -> (f32, f32, f32) {
        let mut recordings = Recordings::default();
        let mut m = wary_sound(FS, what, 9, None, &mut recordings, false);
        let len = m.len;
        let mut buf = vec![0.0; (len * FS) as usize + 4_800];
        let n = m.fill(&mut buf);
        buf.truncate(n);
        let rms = (buf.iter().map(|v| v * v).sum::<f32>() / buf.len().max(1) as f32).sqrt();
        let peak = buf.iter().fold(0.0f32, |p, v| p.max(v.abs()));
        (rms, peak, len)
    }

    #[test]
    fn the_steps_of_a_double_take_are_heard_not_only_the_voice() {
        let mut recordings = Recordings::default();
        let mut m = wary_sound(FS, Wary::DoubleTake, 9, None, &mut recordings, false);
        let mut buf = vec![0.0; (DOUBLE_TAKE_S * FS) as usize];
        let n = m.fill(&mut buf);
        let at = (STEP_BACK_AT * FS) as usize;
        let step = &buf[at.min(n)..(at + (0.1 * FS) as usize).min(n)];
        let rms = (step.iter().map(|v| v * v).sum::<f32>() / step.len().max(1) as f32).sqrt();
        assert!(rms > 1e-4, "the step back is silent: {rms}");
    }

    #[test]
    fn every_wary_moment_sounds_without_recordings_and_fits() {
        for what in [
            Wary::DoubleTake,
            Wary::Placate { first: true },
            Wary::Placate { first: false },
            Wary::Menace { first: true },
            Wary::Menace { first: false },
            Wary::Heard,
            Wary::NothingThere,
        ] {
            let (rms, peak, len) = render(what);
            assert!(rms > 1e-3 && peak < 0.99, "{what:?}: {rms} {peak}");
            let most = match what {
                Wary::DoubleTake => DOUBLE_TAKE_S + 0.5,
                Wary::Placate { .. } => EASY_EVERY_S as f32,
                Wary::Menace { .. } => MENACE_EVERY_S as f32,
                Wary::Heard | Wary::NothingThere => 2.0,
            };
            assert!(len <= most, "{what:?}: {len}");
        }
    }
}
