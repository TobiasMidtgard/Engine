//! Knocked down and getting up: a body going limp ([`Ragdoll`] `weight` to 1: a knockdown in
//! a fight, the stunt yard's fall, a body thrown by a cataclysm), heard as it goes, lands and
//! rises.
//!
//! * **Going.** Feet scuffing out from under it and its clothes swishing as it goes over.
//! * **Landing.** When the hips stop dropping (or [`LAND_AFTER_S`] on, with no pose to
//!   follow): the body hitting the ground with a thud, buckles and gear rattling, the breath
//!   knocked out of it; a groan now and then if it lies a while.
//! * **Getting up** (`weight` back to 0): hands slapped down on the ground and pushing, the
//!   clothes rustling, a grunt of effort and a foot scraping under it.
//!
//! A death is the aftermath's (`aftermath.rs`: the body falling) and a beaten player's the
//! daze's (`daze.rs`): neither is heard here.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{Ragdoll, SkeletonPose};
use engine_world::{Died, StoryEvent};

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::modes;
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// With no pose to follow, the body lands this long after going limp (s).
pub const LAND_AFTER_S: f64 = 0.6;
/// Landed by now whatever the hips do (s).
const MOST_FALL_S: f64 = 2.5;
/// Falls heard within this far, m.
pub const REACH_M: f32 = 30.0;
/// A death or a defeat this recent keeps a body's fall out of here (s).
const QUIET_S: f64 = 3.0;
/// A defeat this near the ears is the daze's (`daze.rs`), m.
const DAZE_M: f64 = 8.0;
/// Hips dropping faster than this are falling (m/s, down).
const FALLING_MS: f64 = 1.2;
/// And slower than this have stopped.
const STOPPED_MS: f64 = 0.35;

/// A moment of a fall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Floored {
    Going,
    Landed,
    Groan,
    Up,
}

impl Floored {
    pub const ALL: [Floored; 4] = [Self::Going, Self::Landed, Self::Groan, Self::Up];

    pub fn cue(self) -> &'static str {
        match self {
            Self::Going => "floored.going",
            Self::Landed => "floored.landed",
            Self::Groan => "floored.groan",
            Self::Up => "floored.up",
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Self::Landed => 8.0,
            Self::Going => 8.0,
            Self::Up => 10.0,
            Self::Groan => 10.0,
        }
    }

    /// Up from the body's feet (m).
    fn height(self) -> f64 {
        match self {
            Self::Going => 0.8,
            Self::Landed | Self::Up => 0.25,
            Self::Groan => 0.3,
        }
    }
}

/// One moment of a fall; `look` the body's (sex, age), `hard` 0..1 how hard it landed.
pub(crate) fn floored_sound(
    fs: f32,
    what: Floored,
    seed: u64,
    look: Option<(f32, f32)>,
    hard: f32,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(200.0, 240.0)
    } else {
        rng.range(100.0, 125.0)
    };
    let hard = hard.clamp(0.0, 1.0);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x464c_4f4f),
    };
    let tr = crate::traversal::takes();
    m.len = match what {
        Floored::Going => {
            // The feet going out: a scuff and scrape of soles.
            if !rec.take(&mut m.foley, "grit", 0.0, 0.012, 0.3) {
                let b = m
                    .foley
                    .burst(0.0, 0.18, Biquad::bandpass(fs, 1_800.0, 0.7), 0.03, 0.01);
                b.grains = 0.7;
            }
            // The clothes swishing as it goes over.
            if !rec.take_in(tr, &mut m.foley, "whoosh", 0.08, 0.016, 0.45) {
                let b = m
                    .foley
                    .burst(0.08, 0.35, Biquad::bandpass(fs, 900.0, 0.6), 0.03, 0.12);
                b.glide = Some((600.0, 1_400.0, 0.6));
            }
            m.foley.last(0.7);
            0.7
        }
        Floored::Landed => {
            let loud = 0.6 + 0.4 * hard;
            // The body on the ground.
            if !rec.take_in(tr, &mut m.foley, "land", 0.0, 0.06 * loud, 0.9) {
                m.foley.strike(
                    0.0,
                    0.008,
                    0.35 * loud,
                    modes(
                        fs,
                        rng.range(70.0, 95.0),
                        &[(1.0, 0.09, 1.0), (2.3, 0.05, 0.35)],
                    ),
                );
                let b = m.foley.burst(
                    0.0,
                    0.25,
                    Biquad::lowpass(fs, 700.0, 0.7),
                    0.08 * loud,
                    0.004,
                );
                b.grains = 0.4;
            }
            // An arm or a knee a beat after.
            m.foley.strike(
                rng.range(0.1, 0.18),
                0.005,
                0.12 * loud,
                modes(fs, rng.range(110.0, 150.0), &[(1.0, 0.05, 1.0)]),
            );
            // Buckles and gear rattling.
            for _ in 0..(3 + (rng.next_u32() % 3) as usize) {
                let at = rng.range(0.02, 0.3);
                m.foley.strike(
                    at,
                    0.0004,
                    rng.range(0.01, 0.025) * loud,
                    modes(
                        fs,
                        rng.range(2_200.0, 4_200.0),
                        &[(1.0, 0.04, 1.0), (2.7, 0.02, 0.4)],
                    ),
                );
            }
            rec.take(&mut m.foley, "cloth", 0.05, 0.012, 0.5);
            // The breath knocked out.
            let winded = if high { "winded_f" } else { "winded_m" };
            if !rec.take(&mut m.foley, winded, 0.12, 0.03, 0.7) {
                m.voice(
                    throat,
                    base * 0.95,
                    Some(base * 0.75),
                    "uh",
                    0.35,
                    0.12,
                    0.02,
                    0.45,
                    0.15,
                    0.5,
                );
            }
            1.3
        }
        Floored::Groan => {
            let groan = if high { "winded_f" } else { "groan_m" };
            if !rec.take(&mut m.foley, groan, 0.0, 0.028, 1.4) {
                m.voice(
                    throat,
                    base,
                    Some(base * 0.8),
                    "uh",
                    0.3,
                    0.0,
                    0.2,
                    1.0,
                    0.35,
                    0.45,
                );
            }
            1.6
        }
        Floored::Up => {
            // Hands slapped down on the ground, then pushing.
            for (k, at) in [0.0f32, rng.range(0.15, 0.3)].into_iter().enumerate() {
                let b = m
                    .foley
                    .burst(at, 0.05, Biquad::lowpass(fs, 1_400.0, 0.7), 0.06, 0.002);
                b.grains = 0.3;
                m.foley.strike(
                    at,
                    0.003,
                    0.05 / (k + 1) as f32,
                    modes(fs, rng.range(160.0, 230.0), &[(1.0, 0.03, 1.0)]),
                );
            }
            rec.take(&mut m.foley, "cloth", 0.25, 0.014, 0.6);
            // A knee under it.
            if !rec.take(&mut m.foley, "kneel", 0.45, 0.02, 0.5) {
                m.foley.strike(
                    0.45,
                    0.006,
                    0.08,
                    modes(fs, rng.range(90.0, 120.0), &[(1.0, 0.05, 1.0)]),
                );
            }
            // The effort of it.
            if high || !rec.take_in(tr, &mut m.foley, "effort", 0.6, 0.025, 0.6) {
                m.voice(
                    throat,
                    base * 1.05,
                    Some(base * 0.9),
                    "uh",
                    0.3,
                    0.6,
                    0.04,
                    0.95,
                    0.12,
                    0.45,
                );
            }
            // A foot scraping under it, and its weight back on it.
            if !rec.take(&mut m.foley, "grit", 1.0, 0.01, 0.3) {
                let b = m
                    .foley
                    .burst(1.0, 0.15, Biquad::bandpass(fs, 1_600.0, 0.7), 0.025, 0.01);
                b.grains = 0.7;
            }
            m.foley.strike(
                1.35,
                0.006,
                0.06,
                modes(fs, rng.range(100.0, 140.0), &[(1.0, 0.04, 1.0)]),
            );
            1.9
        }
    };
    m
}

/// A body on its way down or lying.
struct Fall {
    since: f64,
    landed: bool,
    groaned: bool,
    hips: Option<(f64, f64)>,
    falling: f64,
}

/// Falls being followed.
#[derive(Resource, Default)]
pub struct Floorings {
    weight: HashMap<Entity, f32>,
    falls: HashMap<Entity, Fall>,
    quiet: HashMap<Entity, f64>,
    /// Past the first frame: ragdolls there at the start were not just knocked down.
    running: bool,
    played: u64,
}

/// Bodies knocked down and getting up, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn floored_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut died: MessageReader<Died>,
    mut stories: MessageReader<StoryEvent>,
    bodies: Query<(
        Entity,
        Ref<Ragdoll>,
        &GlobalTransform,
        Option<&SkeletonPose>,
    )>,
    looks: Looks,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Floorings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs_f64().max(1e-3);
    let st = &mut *state;
    for d in died.read() {
        st.quiet.insert(d.entity, now);
    }
    let ears = audio.listener_position();
    for ev in stories.read() {
        let who = match ev.kind.as_str() {
            // A beaten player's fall is the daze's.
            "defeated" => ev.target.filter(|t| {
                bodies
                    .get(*t)
                    .is_ok_and(|b| b.2.translation().distance(ears) <= DAZE_M)
            }),
            // A sleeper's slump is the brews'.
            "fell_asleep" => ev.actor,
            _ => None,
        };
        if let Some(t) = who {
            st.quiet.insert(t, now);
        }
    }
    st.quiet.retain(|_, t| now - *t < QUIET_S);
    let mut moments: Vec<(DVec3, Floored, Entity, f32)> = Vec::new();
    let mut seen: std::collections::HashSet<Entity> = Default::default();
    for (e, ragdoll, gt, pose) in &bodies {
        seen.insert(e);
        let w = ragdoll.weight;
        // A ragdoll put on limp (the game's `down::limp`) went from standing.
        let was = st
            .weight
            .insert(e, w)
            .or((ragdoll.is_added() && st.running).then_some(0.0));
        let feet = gt.translation();
        let quiet = st.quiet.contains_key(&e);
        // Gone limp: the body going over.
        if let Some(was) = was
            && was < 0.5
            && w >= 0.9
        {
            st.falls.remove(&e);
            if !quiet {
                st.falls.insert(
                    e,
                    Fall {
                        since: now,
                        landed: false,
                        groaned: false,
                        hips: None,
                        falling: 0.0,
                    },
                );
                moments.push((feet, Floored::Going, e, 0.0));
            }
            continue;
        }
        let Some(fall) = st.falls.get_mut(&e) else {
            continue;
        };
        if quiet {
            st.falls.remove(&e);
            continue;
        }
        if w < 0.1 {
            // Back on its feet: the get-up.
            if fall.landed {
                moments.push((feet, Floored::Up, e, 0.0));
            }
            st.falls.remove(&e);
            continue;
        }
        let hips = pose.and_then(|p| p.bone_world(gt, p.index_of("hips")?).map(|b| b.0));
        if !fall.landed {
            let t = now - fall.since;
            let mut land = None;
            match (hips, fall.hips) {
                (Some(h), Some((y, _))) => {
                    let vy = (h.y - y) / dt;
                    fall.falling = fall.falling.max(-vy);
                    if fall.falling > FALLING_MS && vy > -STOPPED_MS {
                        land = Some(h);
                    }
                }
                (None, _) if t >= LAND_AFTER_S => land = Some(feet),
                _ => {}
            }
            if land.is_none() && t >= MOST_FALL_S {
                land = Some(hips.unwrap_or(feet));
            }
            fall.hips = hips.map(|h| (h.y, now));
            if let Some(at) = land {
                fall.landed = true;
                fall.since = now;
                let hard = ((fall.falling - FALLING_MS) / 4.0).clamp(0.0, 1.0) as f32;
                let hard = if hips.is_none() { 0.5 } else { hard };
                moments.push((
                    DVec3::new(at.x, feet.y.min(at.y), at.z),
                    Floored::Landed,
                    e,
                    hard,
                ));
            }
        } else if !fall.groaned && now - fall.since > 1.6 {
            fall.groaned = true;
            // Now and then a groan from one lying a while.
            if (e.to_bits() ^ fall.since.to_bits()) % 3 == 0 {
                moments.push((hips.unwrap_or(feet), Floored::Groan, e, 0.0));
            }
        }
    }
    st.running = true;
    st.weight.retain(|e, _| seen.contains(e));
    st.falls.retain(|e, _| seen.contains(e));
    if !audio.is_running() || !settings.floored {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (p, what, who, hard) in moments {
        if p.distance(ears) > f64::from(REACH_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x464c_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let look = look_of(&looks, who);
        let m = floored_sound(fs, what, seed, look, hard, &mut recordings, wait);
        let at = p + DVec3::Y * what.height();
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(at)
                .range(1.0, REACH_M)
                .gain_db(what.gain_db())
                .reverb(0.2),
        );
        if !id.is_none() {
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
    fn every_moment_of_a_fall_is_heard_ends_and_none_clip() {
        let mut rec = Recordings::default();
        for what in Floored::ALL {
            for (seed, look) in [(3, None), (8, Some((0.0, 0.4))), (21, Some((1.0, 70.0)))] {
                for hard in [0.0, 1.0] {
                    let mut m = floored_sound(FS, what, seed, look, hard, &mut rec, false);
                    let mut buf = vec![0.0f32; (5.0 * FS) as usize];
                    let n = m.fill(&mut buf);
                    assert!(n < buf.len(), "{what:?} never ends");
                    let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                    assert!(peak > 0.003 && peak < 0.99, "{what:?} {peak}");
                }
            }
        }
    }
}
