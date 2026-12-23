//! Captives, heard from Animation's escort and cut-free clips (`anim::escort`,
//! `anim::cut_free`):
//!
//! * **Hauled to its feet** (the captor's `haul_up`, [`HAUL_S`]): the captor stoops, fists the
//!   collar ([`COLLAR_AT`]) and takes the rope at the wrists (it creaks), and heaves with a
//!   grunt; again as the captive gets a foot under it ([`FOOT_AT`]), then a hand closes on the
//!   arm. The captive's own `hauled_up` is a protesting groan as it is dragged up, its knees
//!   thudding down ([`KNEES_AT`]), a boot planted, a gasp, and two scuffing steps as it is
//!   stood and turned ([`STOOD_AT`]).
//! * **Marched off**: while the captor's `escorting` is on, every [`MARCH_EVERY_S`] the rope
//!   at the wrists creaks in its fist and the sleeve it grips rubs; now and then the captive
//!   stumbles, or is shoved on with a grunt.
//! * **Cut free** (the rescuer's `cut_rope`, [`CUT_S`]): a dagger drawn, the rope taken at
//!   the wrist, sawn through in short rasping strokes ([`SAW`]) with its fibres popping
//!   faster as it goes, until it parts with a snap at [`CUT_THROUGH_AT`] and drops; the
//!   dagger sheathed ([`KNIFE_AWAY_AT`]). The captive's `cut_free`: a sharp breath as it
//!   looks round, a held strain while the blade works, a gasp of relief as its arms spring
//!   apart, the rope-burned wrist rubbed, the hands shaken out, a long breath.
//!
//! Heard within [`CAPTIVES_M`] (setting `rescue`); the nearest [`MOST_MARCHING`] escorts.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::rescue::{CLOTH_RMS, EFFORT_RMS, GROAN_RMS, kneel, rope_rasp, scuff, sleeve, tug};
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Hauling a tied captive up off its face (`build/humanoid/escort.rs`), [`HAUL_S`] long: the
/// collar fisted at [`COLLAR_AT`], hauled onto its knees by [`KNEES_AT`], a foot forward at
/// [`FOOT_AT`], the captor's hand to the arm through [`TO_ARM`], stood at [`STOOD_AT`].
pub const HAUL_S: f32 = 4.6;
pub const COLLAR_AT: f32 = 0.7;
pub const KNEES_AT: f32 = 1.3;
pub const FOOT_AT: f32 = 2.8;
pub const TO_ARM: (f32, f32) = (3.0, 3.5);
pub const STOOD_AT: f32 = 4.1;
/// Cutting a captive free (`build/humanoid/cut_free.rs`), [`CUT_S`] long: the rope sawn
/// through [`SAW`], parting at [`CUT_THROUGH_AT`]; the dagger away at [`KNIFE_AWAY_AT`].
pub const CUT_S: f32 = 6.6;
pub const SAW: (f32, f32) = (1.7, CUT_THROUGH_AT);
pub const CUT_THROUGH_AT: f32 = 3.4;
pub const KNIFE_AWAY_AT: f32 = 4.6;
/// The captive's rubbing of its wrist, and its hands shaken out (from the cut-free keys).
pub const RUB: (f32, f32) = (4.3, 5.6);
pub const SHAKEN_AT: f32 = 6.1;

// Each event inside its clip (copied from `anim::build::humanoid`: audio can't depend on anim).
const _: () = assert!(COLLAR_AT < KNEES_AT && KNEES_AT < FOOT_AT && FOOT_AT < STOOD_AT);
const _: () = assert!(TO_ARM.0 > FOOT_AT && TO_ARM.1 < STOOD_AT && STOOD_AT < HAUL_S);
const _: () = assert!(SAW.0 < SAW.1 && CUT_THROUGH_AT < KNIFE_AWAY_AT && KNIFE_AWAY_AT < CUT_S);
const _: () = assert!(RUB.0 > CUT_THROUGH_AT && RUB.1 < SHAKEN_AT && SHAKEN_AT < CUT_S);

/// How often a march is heard, s.
pub const MARCH_EVERY_S: f64 = 2.8;
/// How far captives are heard, m.
pub const CAPTIVES_M: f32 = 28.0;
pub const MOST_MARCHING: usize = 3;

/// What is heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Captive {
    /// The captor hauling one up.
    HaulUp,
    /// The one hauled up.
    HauledUp,
    /// The captor marching one along; `shove`: with a push and a grunt, `stumble`: the
    /// captive's foot catching.
    Marched { shove: bool, stumble: bool },
    /// The rescuer sawing the rope.
    CutRope,
    /// The one cut free.
    CutFree,
}

impl Captive {
    pub fn cue(self) -> &'static str {
        match self {
            Captive::HaulUp => "captive.haul_up",
            Captive::HauledUp => "captive.hauled_up",
            Captive::Marched { .. } => "captive.marched",
            Captive::CutRope => "captive.cut_rope",
            Captive::CutFree => "captive.cut_free",
        }
    }
}

/// Rope taking a strain in a fist: its fibres creaking.
fn rope_creak(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    let rate = rng.range(70.0, 110.0);
    f.squeal(
        at,
        (rng.range(0.12, 0.22) * rate) as u32,
        rate,
        0.04 * amp,
        modes(
            fs,
            rng.range(650.0, 900.0),
            &[(1.0, 0.02, 1.0), (2.2, 0.012, 0.4), (3.4, 0.008, 0.2)],
        ),
    );
}

/// One stroke of a blade through rope: a short grainy rasp, and fibres popping under it
/// (`popping` 0..1, more as the rope thins).
fn saw_stroke(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, up: bool, popping: f32) {
    let fs = f.fs;
    let hz = rng.range(2_300.0, 2_900.0) * if up { 1.15 } else { 1.0 };
    let b = f.burst(at, len, Biquad::bandpass(fs, hz, 1.1), 0.045, len * 0.35);
    b.grains = 0.85;
    b.glide = Some(if up {
        (hz * 0.9, hz * 1.15, 1.1)
    } else {
        (hz * 1.15, hz * 0.9, 1.1)
    });
    rope_rasp(f, rng, at + len * 0.1, len * 0.8, 1_200.0, 0.02);
    let pops = (popping * 4.0).round() as usize;
    for _ in 0..pops {
        let t = at + rng.range(0.1, 0.9) * len;
        f.strike(
            t,
            0.0004,
            rng.range(0.04, 0.08),
            modes(fs, rng.range(2_500.0, 4_000.0), &[(1.0, 0.004, 1.0)]),
        );
    }
}

/// One of the sounds above; `look` is the one heard's (sex, age) where it has one.
pub(crate) fn captive_sound(
    fs: f32,
    what: Captive,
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
        rng: Noise::new(seed ^ 0x4341_5054),
    };
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(210.0, 250.0)
    } else {
        rng.range(105.0, 130.0)
    };
    let grunt = |m: &mut MomentSound, rec: &mut Rec, at: f32, len: f32, loud: f32| {
        let played = if high {
            rec.take(
                &mut m.foley,
                "effort_f",
                at,
                EFFORT_RMS * loud * 1.6,
                len + 0.2,
            )
        } else {
            Rec::take_in(
                rec,
                crate::traversal::takes(),
                &mut m.foley,
                "effort",
                at,
                EFFORT_RMS * loud * 1.6,
                len + 0.2,
            )
        };
        if !played {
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
        }
    };
    let breath = |m: &mut MomentSound, at: f32, len: f32, amp: f32| {
        let b = m
            .foley
            .burst(at, len, Biquad::bandpass(fs, 950.0, 0.6), amp, len * 0.3);
        b.grains = 0.1;
    };
    // Breath drawn in sharp through the mouth.
    let gasp = |m: &mut MomentSound, at: f32, amp: f32| {
        let b = m
            .foley
            .burst(at, 0.22, Biquad::bandpass(fs, 1_800.0, 0.8), amp, 0.05);
        b.grains = 0.15;
        b.glide = Some((1_500.0, 2_300.0, 0.8));
    };
    let len = match what {
        Captive::HaulUp => {
            // Stooping over it; the collar fisted, the rope at the wrists taken.
            rec.take(&mut m.foley, "cloth", 0.25, CLOTH_RMS * 0.7, 0.4);
            if !rec.take(&mut m.foley, "cloth", COLLAR_AT, CLOTH_RMS * 1.2, 0.4) {
                tug(&mut m.foley, &mut rng, COLLAR_AT, 1.2);
            }
            rope_creak(&mut m.foley, &mut rng, COLLAR_AT + 0.18, 0.7);
            // Hauled up onto its knees: the heave, the rope taking the weight.
            grunt(&mut m, &mut rec, COLLAR_AT + 0.3, 0.45, 0.55);
            rope_creak(&mut m.foley, &mut rng, COLLAR_AT + 0.4, 1.0);
            tug(&mut m.foley, &mut rng, COLLAR_AT + 0.45, 1.0);
            scuff(&mut m.foley, &mut rec, KNEES_AT + 0.2, 0.35);
            // Up onto its feet: the second heave.
            grunt(&mut m, &mut rec, FOOT_AT - 0.1, 0.5, 0.65);
            rope_creak(&mut m.foley, &mut rng, FOOT_AT, 1.1);
            scuff(&mut m.foley, &mut rec, FOOT_AT + 0.2, 0.45);
            // The hand from the collar to the arm, gripping the sleeve.
            rec.take(&mut m.foley, "cloth", TO_ARM.1 - 0.1, CLOTH_RMS, 0.4);
            tug(&mut m.foley, &mut rng, TO_ARM.1, 0.8);
            // Turned by the rope; a breath out.
            scuff(&mut m.foley, &mut rec, STOOD_AT - 0.1, 0.4);
            breath(&mut m, STOOD_AT + 0.1, 0.5, 0.02);
            HAUL_S + 0.6
        }
        Captive::HauledUp => {
            // Dragged up by the collar: the clothes and a protesting groan.
            rec.take(&mut m.foley, "cloth", COLLAR_AT + 0.25, CLOTH_RMS, 0.5);
            let species = if high { "groan_f" } else { "groan_m" };
            if !rec.take(&mut m.foley, species, COLLAR_AT + 0.3, GROAN_RMS * 0.7, 1.0) {
                m.voice(
                    throat,
                    base * 1.25,
                    Some(base * 0.95),
                    "oh",
                    0.3,
                    COLLAR_AT + 0.3,
                    0.08,
                    COLLAR_AT + 0.9,
                    0.2,
                    0.5,
                );
            }
            // The knees thudding down, one and the other.
            kneel(&mut m.foley, &mut rec, &mut rng, KNEES_AT - 0.08);
            kneel(&mut m.foley, &mut rec, &mut rng, KNEES_AT + 0.1);
            // A boot planted, a gasp as it is heaved up, the feet found.
            scuff(&mut m.foley, &mut rec, FOOT_AT, 0.5);
            gasp(&mut m, FOOT_AT + 0.05, 0.03);
            rec.take(&mut m.foley, "cloth", FOOT_AT + 0.3, CLOTH_RMS * 0.8, 0.5);
            scuff(&mut m.foley, &mut rec, STOOD_AT - 0.35, 0.4);
            scuff(&mut m.foley, &mut rec, STOOD_AT, 0.45);
            breath(&mut m, STOOD_AT + 0.2, 0.55, 0.022);
            HAUL_S + 0.7
        }
        Captive::Marched { shove, stumble } => {
            // The rope at the wrists creaking in the fist, the gripped sleeve rubbing.
            let a = rng.range(0.5, 0.8);
            rope_creak(&mut m.foley, &mut rng, 0.05, a);
            rec.take(&mut m.foley, "cloth", 0.3, CLOTH_RMS * 0.6, 0.35);
            let mut len = 1.0;
            if stumble {
                // A foot catches: a scuffing lurch, held up by the rope.
                scuff(&mut m.foley, &mut rec, 0.7, 0.55);
                scuff(&mut m.foley, &mut rec, 0.9, 0.4);
                rope_creak(&mut m.foley, &mut rng, 0.85, 1.2);
                gasp(&mut m, 0.75, 0.022);
                len = 1.5;
            }
            if shove {
                // Shoved on: a thump in the back, a grunt.
                m.foley
                    .burst(1.1, 0.06, Biquad::lowpass(fs, 380.0, 0.9), 0.25, 0.02);
                tug(&mut m.foley, &mut rng, 1.12, 1.0);
                grunt(&mut m, &mut rec, 1.05, 0.25, 0.35);
                scuff(&mut m.foley, &mut rec, 1.3, 0.4);
                len = 1.9;
            }
            len
        }
        Captive::CutRope => {
            // The dagger drawn.
            if !rec.take(&mut m.foley, "draw", 0.3, 0.012, 0.5) {
                let d = m
                    .foley
                    .burst(0.3, 0.25, Biquad::bandpass(fs, 3_500.0, 1.5), 0.02, 0.05);
                d.glide = Some((2_800.0, 4_200.0, 1.5));
            }
            // The rope taken at the wrist.
            rec.take(&mut m.foley, "cloth", 1.2, CLOTH_RMS * 0.6, 0.3);
            rope_creak(&mut m.foley, &mut rng, 1.35, 0.6);
            // Sawn: strokes back and forth, quicker and popping more as it thins.
            let mut t = SAW.0;
            let mut up = false;
            while t < SAW.1 - 0.1 {
                let u = (t - SAW.0) / (SAW.1 - SAW.0);
                let d = rng.range(0.2, 0.26) * (1.0 - 0.3 * u);
                saw_stroke(&mut m.foley, &mut rng, t, d.min(SAW.1 - t), up, u);
                up = !up;
                t += d + 0.03;
            }
            // It parts: a sharp snap and the rope's ends whipping free.
            m.foley.strike(
                CUT_THROUGH_AT,
                0.0006,
                0.22,
                modes(
                    fs,
                    rng.range(1_700.0, 2_300.0),
                    &[(1.0, 0.006, 1.0), (2.4, 0.004, 0.5)],
                ),
            );
            rope_rasp(
                &mut m.foley,
                &mut rng,
                CUT_THROUGH_AT + 0.02,
                0.12,
                1_800.0,
                0.035,
            );
            // The cut rope dropping on the ground.
            m.foley.burst(
                CUT_THROUGH_AT + 0.45,
                0.12,
                Biquad::lowpass(fs, 600.0, 0.7),
                0.06,
                0.02,
            );
            // The dagger sheathed.
            if !rec.take(&mut m.foley, "sheath", KNIFE_AWAY_AT - 0.2, 0.005, 0.5) {
                let d = m.foley.burst(
                    KNIFE_AWAY_AT - 0.2,
                    0.22,
                    Biquad::bandpass(fs, 3_200.0, 1.5),
                    0.02,
                    0.05,
                );
                d.glide = Some((4_000.0, 2_600.0, 1.5));
                m.foley.strike(
                    KNIFE_AWAY_AT,
                    0.0005,
                    0.03,
                    modes(fs, rng.range(1_800.0, 2_400.0), &[(1.0, 0.02, 1.0)]),
                );
            }
            CUT_S + 0.3
        }
        Captive::CutFree => {
            // Looking round sharp at the one behind.
            gasp(&mut m, 0.85, 0.022);
            rec.take(&mut m.foley, "cloth", 0.9, CLOTH_RMS * 0.5, 0.3);
            // Holding still while the blade works, breath through the nose.
            breath(&mut m, SAW.0 + 0.3, 0.9, 0.009);
            // Straining as it goes; the arms spring apart, a gasp of relief.
            grunt(&mut m, &mut rec, CUT_THROUGH_AT - 0.25, 0.2, 0.2);
            sleeve(&mut m.foley, &mut rec, CUT_THROUGH_AT + 0.05);
            m.voice(
                throat,
                base * 1.35,
                Some(base * 1.0),
                "ah",
                0.28,
                CUT_THROUGH_AT + 0.12,
                0.04,
                CUT_THROUGH_AT + 0.6,
                0.3,
                0.5,
            );
            // The rope-burned wrist rubbed: skin on skin, back and forth.
            let mut t = RUB.0;
            while t < RUB.1 - 0.1 {
                let d = rng.range(0.22, 0.3);
                let hz = rng.range(1_100.0, 1_500.0);
                let b = m
                    .foley
                    .burst(t, d, Biquad::bandpass(fs, hz, 0.9), 0.014, d * 0.4);
                b.grains = 0.5;
                t += d + 0.04;
            }
            // The hands shaken out: sleeves flapping quick.
            for k in 0..4 {
                let at = SHAKEN_AT - 0.35 + 0.11 * k as f32;
                let b = m.foley.burst(
                    at,
                    0.07,
                    Biquad::bandpass(fs, rng.range(1_800.0, 2_600.0), 0.8),
                    0.03,
                    0.02,
                );
                b.grains = 0.6;
            }
            breath(&mut m, SHAKEN_AT + 0.1, 0.7, 0.02);
            // Stepping clear.
            scuff(&mut m.foley, &mut rec, CUT_S - 0.2, 0.3);
            CUT_S + 0.6
        }
    };
    m.len = len;
    m.foley.last(len);
    m
}

/// When each escort's march is next heard.
#[derive(Resource, Default)]
pub struct Captives {
    next: HashMap<Entity, f64>,
    played: u64,
}

/// Captives hauled up, marched and cut free, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn captive_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    people: Query<(Entity, &GlobalTransform, Option<&AnimationParams>)>,
    looks: Looks,
    mut state: ResMut<Captives>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    let mut moments: Vec<(Entity, Captive, DVec3)> = Vec::new();
    for t in triggers.read() {
        let what = match t.name.as_str() {
            "haul_up" => Captive::HaulUp,
            "hauled_up" => Captive::HauledUp,
            "cut_rope" => Captive::CutRope,
            "cut_free" => Captive::CutFree,
            _ => continue,
        };
        let Ok((e, at, _)) = people.get(t.entity) else {
            continue;
        };
        if what == Captive::HaulUp {
            // The march begins once it is up.
            st.next.insert(e, now + f64::from(HAUL_S) + 0.8);
        }
        moments.push((e, what, at.translation() + DVec3::Y * 0.9));
    }
    let ears = audio.listener_position();
    let mut marching: Vec<(f64, Entity, DVec3)> = people
        .iter()
        .filter(|(_, _, p)| p.is_some_and(|p| p.get("escorting") > 0.5))
        .map(|(e, t, _)| {
            let at = t.translation();
            (at.distance(ears), e, at + DVec3::Y * 1.0)
        })
        .collect();
    marching.sort_by(|a, b| a.0.total_cmp(&b.0));
    marching.truncate(MOST_MARCHING);
    let on: Vec<Entity> = marching.iter().map(|m| m.1).collect();
    for (_, e, at) in marching {
        let next = st.next.entry(e).or_insert(now + 0.5);
        if now < *next {
            continue;
        }
        st.played += 1;
        let roll = st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32;
        let what = Captive::Marched {
            shove: roll.is_multiple_of(5),
            stumble: roll % 7 == 3,
        };
        *next = now + MARCH_EVERY_S * (0.8 + 0.4 * ((roll % 100) as f64 / 100.0));
        moments.push((e, what, at));
    }
    st.next.retain(|e, t| on.contains(e) || *t > now);
    if !(audio.is_running() && settings.rescue) {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (e, what, p) in moments {
        if p.distance(ears) > f64::from(CAPTIVES_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x4341_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = captive_sound(fs, what, seed, look_of(&looks, e), &mut recordings, wait);
        let id = audio.play(m, PlayOptions::at(p).range(1.5, CAPTIVES_M).reverb(0.25));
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

    fn rms(what: Captive) -> (f32, f32) {
        let fs = 48_000.0;
        let mut recordings = Recordings::default();
        let mut m = captive_sound(fs, what, 7, None, &mut recordings, false);
        let len = m.len;
        let mut buf = vec![0.0; (len * fs) as usize + 4_800];
        let n = m.fill(&mut buf);
        let x = &buf[..n];
        (
            (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt(),
            len,
        )
    }

    #[test]
    fn every_captive_moment_sounds_without_recordings_and_fits_its_clip() {
        for (what, clip) in [
            (Captive::HaulUp, HAUL_S),
            (Captive::HauledUp, HAUL_S),
            (Captive::CutRope, CUT_S),
            (Captive::CutFree, CUT_S),
            (
                Captive::Marched {
                    shove: true,
                    stumble: true,
                },
                1.0,
            ),
        ] {
            let (r, len) = rms(what);
            assert!(r > 1e-4, "{what:?} silent ({r})");
            assert!(len >= clip && len < clip + 1.5, "{what:?} {len} for {clip}");
        }
    }
}
