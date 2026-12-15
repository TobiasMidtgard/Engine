//! Wild animals' moments (NPC AI's wildlife): a fox's pounce, a deer rearing, a kill dragged.
//!
//! * **A fox's pounce** (trigger `pounce`): it crouches listening, a whisper of grass as it
//!   gathers itself, then springs (1.3 s on), sails a metre and comes down nose first into the
//!   grass with a thump and a thrash of stems (1.9 s); now and then a vole squeaks under it.
//! * **A deer rearing** (trigger `rear`, startled close): the hind hooves stamping as it
//!   rears, and the brush crashing as it whirls away.
//! * **A kill dragged** (param `drag` on a wolf or bear, while it moves): the carcass scraping
//!   and rustling over the ground behind it, in heaves.
//!
//! From the recorded takes of other modules where in (`grass_scurry` and `ground_thump` of
//! the doings, `bush` of the hunt), synthesized otherwise.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::Foley;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// When a pounce leaves the ground and lands, s after its trigger (NPC AI's `POUNCE_LEAP_S`,
/// `POUNCE_LAND_S`).
pub const POUNCE_LEAP_S: f32 = 1.32;
pub const POUNCE_LAND_S: f32 = 1.88;
/// A drag's heave, s.
const HEAVE_S: f64 = 0.7;

/// One wild moment heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wild {
    /// A fox's pounce; whether it catches a vole.
    Pounce {
        caught: bool,
    },
    Rear,
    /// One heave of a kill dragged, how fast (m/s).
    Drag(f32),
}

impl Wild {
    fn cue(self) -> &'static str {
        match self {
            Wild::Pounce { .. } => "wild.pounce",
            Wild::Rear => "wild.rear",
            Wild::Drag(_) => "wild.drag",
        }
    }

    /// Heard within this, m.
    pub fn reach(self) -> f32 {
        match self {
            Wild::Pounce { .. } => 20.0,
            Wild::Rear => 35.0,
            Wild::Drag(_) => 22.0,
        }
    }
}

/// Grass thrashed: stems swished and snapping.
fn grass(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, len: f32, amp: f32) {
    if rec.take(f, "grass_scurry", at, 0.04 * amp, len) {
        return;
    }
    let fs = f.fs;
    let s = f.burst(
        at,
        len,
        Biquad::bandpass(fs, rng.range(2_500.0, 4_000.0), 0.8),
        0.05 * amp,
        len * 0.2,
    );
    s.grains = 0.8;
}

/// A body coming down on the ground.
fn thump(f: &mut Foley, rec: &mut Rec, at: f32, amp: f32) {
    if rec.take(f, "ground_thump", at, 0.09 * amp, 0.35) {
        return;
    }
    let fs = f.fs;
    f.burst(at, 0.06, Biquad::lowpass(fs, 200.0, 0.8), 0.3 * amp, 0.004);
}

/// A vole's squeak: a few thin chirps.
fn squeak(f: &mut Foley, rng: &mut Noise, at: f32) {
    let fs = f.fs;
    let mut t = at;
    for _ in 0..2 + (rng.next_u32() % 3) as usize {
        let hz = rng.range(5_000.0, 7_000.0);
        let s = f.burst(t, 0.04, Biquad::bandpass(fs, hz, 25.0), 0.15, 0.005);
        s.glide = Some((hz, hz * 1.2, 25.0));
        t += rng.range(0.06, 0.1);
    }
}

/// One wild moment, and how long it lasts (s).
pub(crate) fn wild_sound(
    fs: f32,
    wild: Wild,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> (Foley, f32) {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5749_4c44));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x464f_5845),
    };
    let len = match wild {
        Wild::Pounce { caught } => {
            // Crouching, the grass stirring at its belly ...
            grass(&mut f, &mut rng, &mut rec, 0.3, 0.25, 0.2);
            // ... gathered and away ...
            grass(&mut f, &mut rng, &mut rec, POUNCE_LEAP_S - 0.08, 0.2, 0.5);
            f.whoosh(
                POUNCE_LEAP_S,
                POUNCE_LAND_S - POUNCE_LEAP_S,
                600.0,
                1_200.0,
                0.01,
            );
            // ... and down nose first into the grass.
            thump(&mut f, &mut rec, POUNCE_LAND_S, 0.6);
            grass(&mut f, &mut rng, &mut rec, POUNCE_LAND_S, 0.5, 1.0);
            if caught {
                squeak(&mut f, &mut rng, POUNCE_LAND_S + 0.12);
            }
            POUNCE_LAND_S + 0.7
        }
        Wild::Rear => {
            // The hind hooves stamping as it goes up ...
            thump(&mut f, &mut rec, 0.0, 0.8);
            thump(&mut f, &mut rec, rng.range(0.08, 0.14), 0.6);
            // ... and the brush crashing as it whirls away.
            if !rec.take(&mut f, "bush", 0.35, 0.12, 0.9) {
                grass(&mut f, &mut rng, &mut rec, 0.35, 0.8, 1.2);
            }
            thump(&mut f, &mut rec, 0.5, 0.7);
            1.3
        }
        Wild::Drag(speed) => {
            let amp = (speed / 2.0).clamp(0.4, 1.2);
            // Scraping over the ground, in a heave ...
            let s = f.burst(
                0.0,
                HEAVE_S as f32 * 0.8,
                Biquad::lowpass(fs, rng.range(500.0, 800.0), 0.7),
                0.25 * amp,
                0.1,
            );
            s.grains = 0.6;
            // ... and the grass and leaves rustling with it.
            grass(
                &mut f,
                &mut rng,
                &mut rec,
                0.05,
                HEAVE_S as f32 * 0.7,
                0.6 * amp,
            );
            HEAVE_S as f32
        }
    };
    f.last(len + 0.1);
    (f, len)
}

/// A kill being dragged: where the dragger was, how fast, and the next heave.
struct Dragging {
    at: DVec3,
    speed: f32,
    next: f64,
}

/// What the wild animals are doing that is heard.
#[derive(Resource, Default)]
pub struct WildMoments {
    dragging: HashMap<Entity, Dragging>,
    played: u64,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn wild_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<(Entity, &GlobalTransform, Option<&AnimationParams>)>,
    mut state: ResMut<WildMoments>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs().max(1e-4);
    let st = &mut *state;
    let mut moments: Vec<(DVec3, Wild)> = Vec::new();
    for t in triggers.read() {
        let wild = match t.name.as_str() {
            "pounce" => {
                st.played += 1;
                let mut rng = Noise::new(t.entity.to_bits() ^ st.played);
                Wild::Pounce {
                    caught: rng.next_u32().is_multiple_of(3),
                }
            }
            "rear" => Wild::Rear,
            _ => continue,
        };
        let Ok((_, at, _)) = bodies.get(t.entity) else {
            continue;
        };
        moments.push((at.translation(), wild));
    }
    // Kills dragged: a heave at a time while the dragger moves.
    for (e, t, p) in &bodies {
        if !p.is_some_and(|p| p.get("drag") > 0.5) {
            st.dragging.remove(&e);
            continue;
        }
        let at = t.translation();
        let d = st.dragging.entry(e).or_insert(Dragging {
            at,
            speed: 0.0,
            next: now,
        });
        let v = (DVec3::new(at.x - d.at.x, 0.0, at.z - d.at.z).length() as f32 / dt).min(15.0);
        d.speed += (v - d.speed) * (dt / 0.3).min(1.0);
        d.at = at;
        if d.speed > 0.3 && now >= d.next {
            d.next = now + HEAVE_S;
            // Behind it, where the carcass is.
            let back = -t.forward().as_dvec3();
            moments.push((
                at + DVec3::new(back.x, 0.0, back.z) * 0.8,
                Wild::Drag(d.speed),
            ));
        }
    }
    st.dragging.retain(|e, _| bodies.contains(*e));
    if !audio.is_running() || !settings.animals || !settings.wild {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (at, wild) in moments {
        if at.distance(ears) > f64::from(wild.reach()) {
            continue;
        }
        st.played += 1;
        let seed = 0x574c_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (f, _) = wild_sound(fs, wild, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at)
                .range(1.0, wild.reach())
                .gain_db(6.0)
                .reverb(0.15)
                .outdoors(),
        );
        if !id.is_none() && !matches!(wild, Wild::Drag(_)) {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: wild.cue().into(),
                loudness: 0.08,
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
    fn every_moment_is_heard_none_clip_and_the_pounce_lands_late() {
        let mut rec = Recordings::default();
        for w in [
            Wild::Pounce { caught: true },
            Wild::Pounce { caught: false },
            Wild::Rear,
            Wild::Drag(1.5),
        ] {
            let (mut f, _) = wild_sound(FS, w, 2, &mut rec, false);
            let mut buf = vec![0.0f32; (3.0 * FS) as usize];
            let n = f.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.005 && peak < 0.99, "{w:?} {peak}");
            if let Wild::Pounce { .. } = w {
                // Loudest where it lands, not where it crouches.
                let i = buf[..n]
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
                    .map_or(0, |(i, _)| i);
                assert!(
                    i as f32 / FS > POUNCE_LEAP_S,
                    "{w:?} peak at {}",
                    i as f32 / FS
                );
            }
        }
    }
}
