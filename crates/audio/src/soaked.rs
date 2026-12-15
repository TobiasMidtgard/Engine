//! Soaked through (the shared [`Statuses`] `wet`, written by whoever soaks a body: Magic's
//! rain soaking, a river, the RPG's weather): heard on the body.
//!
//! * **Squelching steps.** Each footfall of a body wetter than [`WET_STEP`] adds a squish of
//!   water pressed out of the shoes and cloth to its step (louder the wetter), unless it is
//!   wading (the water's own splash is the step then).
//! * **Dripping.** A body wetter than [`WET_DRIP`] drips from its hems and sleeves onto the
//!   ground: a few drops at a time, oftener the wetter it is and when it moves, the nearest
//!   [`MOST_DRIPPING`].
//!
//! Drying is silent; it only thins the drips out until they stop.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{ContactKind, Env, GroundContact, Statuses};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Recorded takes: `wet_shoe`, `cloth_drip`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/soaked.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/soaked.json: {e}");
                Vec::new()
            })
    })
}

/// Wetter than this squelches at each step (0 dry .. 1 wet through).
pub const WET_STEP: f32 = 0.35;
/// Wetter than this drips.
pub const WET_DRIP: f32 = 0.25;
/// Bodies heard dripping at once, the nearest.
pub const MOST_DRIPPING: usize = 4;
/// Squelches heard within this (m), drips within the shorter.
const STEP_REACH_M: f32 = 18.0;
const DRIP_REACH_M: f32 = 9.0;
/// Squelches started in one frame at most.
const MOST_STEPS: usize = 4;

/// The squish of water pressed out of a shoe at a footfall, `wet` 0..1.
pub(crate) fn squelch_sound(
    fs: f32,
    seed: u64,
    wet: f32,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x53));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x534f_414b),
    };
    let loud = 0.4 + 0.6 * wet.clamp(0.0, 1.0);
    if !rec.take(&mut f, "wet_shoe", 0.0, 0.014 * loud, 0.4) {
        // Water squeezed out under the heel, then sucked back as the foot rolls off.
        let b = f.burst(
            0.0,
            0.1,
            Biquad::lowpass(fs, 1_100.0, 0.8),
            0.05 * loud,
            0.015,
        );
        b.grains = 0.5;
        b.glide = Some((700.0, 1_300.0, 0.8));
        let b = f.burst(
            0.14,
            0.08,
            Biquad::bandpass(fs, 900.0, 1.2),
            0.03 * loud,
            0.01,
        );
        b.glide = Some((1_200.0, 600.0, 1.2));
    }
    // A bubble or two in the shoe.
    for _ in 0..(1 + (rng.next_u32() % 2) as usize) {
        let at = rng.range(0.03, 0.2);
        f.strike(
            at,
            0.0004,
            0.012 * loud,
            modes(fs, rng.range(450.0, 900.0), &[(1.0, 0.012, 1.0)]),
        );
    }
    f.last(0.45);
    f
}

/// A few drops falling off a soaked body onto the ground.
pub(crate) fn drip_sound(
    fs: f32,
    seed: u64,
    wet: f32,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x44));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4452_4950),
    };
    let wet = wet.clamp(0.0, 1.0);
    // Now and then a run of water off the hem, else single drops.
    if rng.range(0.0, 1.0) < 0.35 * wet
        && rec.take(&mut f, "cloth_drip", 0.0, 0.008 + 0.006 * wet, 0.9)
    {
        f.last(1.0);
        return f;
    }
    let drops = 1 + (rng.next_u32() % if wet > 0.6 { 3 } else { 2 }) as usize;
    let mut at = 0.0;
    for _ in 0..drops {
        let amp = rng.range(0.012, 0.03) * (0.5 + 0.5 * wet);
        f.strike(
            at,
            0.0002,
            amp,
            modes(
                fs,
                rng.range(1_400.0, 2_600.0),
                &[(1.0, 0.018, 1.0), (1.6, 0.01, 0.3)],
            ),
        );
        let b = f.burst(
            at,
            0.012,
            Biquad::highpass(fs, 3_000.0, 0.7),
            amp * 0.5,
            0.001,
        );
        b.grains = 0.4;
        at += rng.range(0.08, 0.3);
    }
    f.last(at + 0.1);
    f
}

/// Who is dripping, and when next.
#[derive(Resource, Default)]
pub struct Soakings {
    next: HashMap<Entity, f64>,
    was: HashMap<Entity, DVec3>,
    played: u64,
}

/// Soaked bodies heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn soaked_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    env: Env,
    mut contacts: MessageReader<GroundContact>,
    bodies: Query<(Entity, &GlobalTransform, &Statuses)>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Soakings>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.soaked {
        contacts.clear();
        return;
    }
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs_f64().max(1e-3);
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let ears = audio.listener_position();
    let st = &mut *state;
    // Squelching steps.
    let mut steps = 0;
    for c in contacts.read() {
        if c.kind != ContactKind::Foot || steps >= MOST_STEPS {
            continue;
        }
        let Some(wet) = c
            .entity
            .and_then(|e| bodies.get(e).ok())
            .map(|(_, _, s)| s.wet)
            .filter(|w| *w >= WET_STEP)
        else {
            continue;
        };
        if c.position.distance(ears) > f64::from(STEP_REACH_M) {
            continue;
        }
        let wading = env
            .water(c.position)
            .is_some_and(|w| w.surface_height > c.position.y + 0.02);
        if wading {
            continue;
        }
        steps += 1;
        st.played += 1;
        let seed = 0x534b_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let f = squelch_sound(fs, seed, wet, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(c.position + DVec3::Y * 0.05)
                .range(1.0, STEP_REACH_M)
                .gain_db(9.0)
                .reverb(0.1),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(c.position),
                name: "soaked.squelch".into(),
                loudness: 0.04,
            });
        }
    }
    // Dripping: the nearest few wet bodies.
    let mut wet: Vec<(f64, Entity, DVec3, f32, f64)> = bodies
        .iter()
        .filter(|(_, _, s)| s.wet >= WET_DRIP)
        .map(|(e, t, s)| {
            let p = t.translation();
            let moving = st.was.get(&e).map_or(0.0, |w| w.distance(p) / dt);
            (p.distance(ears), e, p, s.wet, moving)
        })
        .collect();
    st.was = bodies
        .iter()
        .filter(|(_, _, s)| s.wet >= WET_DRIP)
        .map(|(e, t, _)| (e, t.translation()))
        .collect();
    st.next.retain(|e, _| st.was.contains_key(e));
    wet.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    for (d, e, p, w, moving) in wet.into_iter().take(MOST_DRIPPING) {
        if d > f64::from(DRIP_REACH_M) {
            continue;
        }
        let next = st
            .next
            .entry(e)
            .or_insert(now + 0.2 + (e.to_bits() % 5) as f64 * 0.15);
        if now < *next {
            continue;
        }
        st.played += 1;
        let seed = 0x4452_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut rng = Noise::new(seed | 1);
        // Wet through and walking: a drop every quarter second or so; barely damp and still:
        // one every two or three.
        let wetness = f64::from((w - WET_DRIP) / (1.0 - WET_DRIP)).clamp(0.0, 1.0);
        let quick = 1.0 + (moving / 1.5).min(1.0);
        let gap = (2.6 - 2.1 * wetness) / quick;
        *next = now + gap * f64::from(rng.range(0.6, 1.4));
        let f = drip_sound(fs, seed, w, &mut recordings, wait);
        let at = p + DVec3::Y * 0.02;
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at)
                .range(0.8, DRIP_REACH_M)
                .gain_db(18.0)
                .reverb(0.1),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: "soaked.drip".into(),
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
    fn squelches_and_drips_are_heard_end_and_none_clip() {
        let mut rec = Recordings::default();
        for seed in [3, 8, 21, 40] {
            for wet in [0.4, 1.0] {
                for mut f in [
                    squelch_sound(FS, seed, wet, &mut rec, false),
                    drip_sound(FS, seed, wet, &mut rec, false),
                ] {
                    let mut buf = vec![0.0f32; (3.0 * FS) as usize];
                    let n = f.fill(&mut buf);
                    assert!(n < buf.len(), "never ends");
                    let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                    assert!(peak > 0.002 && peak < 0.99, "{seed} {wet} {peak}");
                }
            }
        }
    }
}
