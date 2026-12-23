//! Fear in the body, heard: NPC AI's `cower` and `afraid` (danger, crowds), Animation's
//! cowering and running scared (`build/humanoid/fright.rs`). The cry when they first see it is
//! `fright.rs`; this is what follows.
//!
//! * **Cowering** (`cower` up): ducking down on bent knees, the soles scuffing and the sleeves
//!   as the arms go over the head, a whimper; while down, shaking breaths every
//!   [`SHAKING_S`]; up again, the clothes.
//! * **Running scared** (`afraid` up while they run): frightened breaths, in and out quick
//!   through the mouth, every [`PANT_S`], now and then a whimper. Only the [`MOST_AFRAID`]
//!   nearest are heard.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationParams;
use engine_world::{Appearance, AppearanceRequest};

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::Foley;
use crate::recordings::Recordings;
use crate::rescue::{scuff, sleeve};
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// NPC AI's parameters (0..1).
pub const COWER: &str = "cower";
pub const AFRAID: &str = "afraid";
/// Between shaking breaths while cowering, and frightened breaths running (s).
pub const SHAKING_S: f64 = 0.8;
pub const PANT_S: f64 = 0.5;
/// Running: the game's `speed` past this, or moved this fast (m/s).
const RUNNING: f64 = 1.6;
/// At most this many running scared are heard at once.
pub const MOST_AFRAID: usize = 3;
/// Heard within this, m.
pub const COWER_M: f32 = 18.0;

/// A moment of fear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fear {
    Down,
    /// A shaking breath while down; the whimper on some.
    Shaking {
        whimper: bool,
    },
    Up,
    /// A frightened breath running.
    Pant {
        whimper: bool,
    },
}

impl Fear {
    pub fn cue(self) -> &'static str {
        match self {
            Self::Down => "cower.down",
            Self::Shaking { .. } => "cower.shaking",
            Self::Up => "cower.up",
            Self::Pant { .. } => "cower.pant",
        }
    }

    fn height(self) -> f64 {
        match self {
            Self::Pant { .. } => 1.55,
            Self::Shaking { .. } => 0.9,
            _ => 1.0,
        }
    }
}

/// A breath through the mouth: in (rising) or out (falling), trembling.
fn breath(f: &mut Foley, at: f32, len: f32, inward: bool, amp: f32) {
    let fs = f.fs;
    let (a, b) = if inward {
        (1_200.0, 1_900.0)
    } else {
        (1_500.0, 1_000.0)
    };
    let s = f.burst(at, len, Biquad::bandpass(fs, a, 0.8), amp, 0.35 * len);
    s.glide = Some((a, b, len));
    s.grains = 0.85;
}

/// One moment.
pub(crate) fn fear_sound(
    fs: f32,
    what: Fear,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(290.0, 340.0)
    } else {
        rng.range(165.0, 195.0)
    };
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4645_4152),
    };
    let whimper = |m: &mut MomentSound, at: f32, len: f32| {
        m.voice(
            throat,
            base,
            Some(base * 0.8),
            "uh",
            0.4,
            at,
            0.04,
            at + len,
            0.1,
            0.3,
        );
    };
    m.len = match what {
        Fear::Down => {
            sleeve(&mut m.foley, &mut rec, 0.0);
            scuff(&mut m.foley, &mut rec, 0.15, 0.8);
            sleeve(&mut m.foley, &mut rec, 0.3);
            whimper(&mut m, 0.25, 0.35);
            1.0
        }
        Fear::Shaking { whimper: w } => {
            // In with a shudder, out shaky.
            breath(&mut m.foley, 0.0, 0.12, true, 0.03);
            breath(&mut m.foley, 0.13, 0.1, true, 0.025);
            breath(&mut m.foley, 0.3, 0.3, false, 0.028);
            if w {
                whimper(&mut m, 0.3, 0.3);
            }
            0.8
        }
        Fear::Up => {
            sleeve(&mut m.foley, &mut rec, 0.0);
            scuff(&mut m.foley, &mut rec, 0.2, 0.6);
            0.8
        }
        Fear::Pant { whimper: w } => {
            breath(&mut m.foley, 0.0, 0.16, true, 0.06);
            breath(&mut m.foley, 0.2, 0.2, false, 0.05);
            if w {
                whimper(&mut m, 0.22, 0.25);
            }
            0.6
        }
    } + 0.2;
    m
}

/// One frightened person, followed.
#[derive(Default)]
struct Afraid {
    cower: f32,
    next_shake: f64,
    shakes: u32,
    next_pant: f64,
    pants: u32,
    was: Option<DVec3>,
}

/// Fear heard.
#[derive(Resource, Default)]
pub struct Fears {
    people: HashMap<Entity, Afraid>,
    running: bool,
    played: u64,
    heard: Vec<Fear>,
}

impl Fears {
    /// What has been heard (tests).
    pub fn heard(&self) -> &[Fear] {
        &self.heard
    }
}

type People<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static AnimationParams, &'static GlobalTransform),
    Or<(With<Appearance>, With<AppearanceRequest>)>,
>;

/// Cowering and running scared, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn fear_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    people: People,
    looks: Looks,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Fears>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let dt = f64::from(time.delta_secs()).max(1e-3);
    let ears = audio.listener_position();
    let st = &mut *state;
    let mut found: Vec<(Entity, Fear, DVec3)> = Vec::new();
    let mut panting: Vec<(f64, Entity, DVec3)> = Vec::new();
    let mut seen: std::collections::HashSet<Entity> = Default::default();
    for (e, params, gt) in &people {
        seen.insert(e);
        let p = gt.translation();
        let cower = params.get(COWER);
        let first = !st.people.contains_key(&e);
        let a = st.people.entry(e).or_default();
        let moved = a.was.map_or(0.0, |w| (p - w).length() / dt);
        a.was = Some(p);
        let was = std::mem::replace(&mut a.cower, cower);
        if first || !st.running {
            continue;
        }
        if was <= 0.5 && cower > 0.5 {
            found.push((e, Fear::Down, p));
            a.next_shake = now + 0.9;
        } else if was > 0.5 && cower <= 0.5 {
            found.push((e, Fear::Up, p));
        } else if cower > 0.5 && now >= a.next_shake {
            a.next_shake = (a.next_shake + SHAKING_S).max(now);
            a.shakes += 1;
            found.push((
                e,
                Fear::Shaking {
                    whimper: a.shakes % 3 == 2,
                },
                p,
            ));
        }
        let speed = f64::from(params.get("speed")).max(moved);
        if params.get(AFRAID) > 0.5 && cower <= 0.5 && speed > RUNNING {
            if now >= a.next_pant {
                panting.push((p.distance(ears), e, p));
            }
        } else {
            a.next_pant = now + 0.3;
        }
    }
    st.running = true;
    st.people.retain(|e, _| seen.contains(e));
    // The nearest few running scared: one breath each when due.
    panting.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, e, p) in panting.into_iter().take(MOST_AFRAID) {
        if let Some(a) = st.people.get_mut(&e) {
            a.next_pant = (a.next_pant + PANT_S).max(now);
            a.pants += 1;
            found.push((
                e,
                Fear::Pant {
                    whimper: a.pants % 5 == 3,
                },
                p,
            ));
        }
    }
    if found.is_empty() || !audio.is_running() || !settings.fright {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (who, what, feet) in found {
        if feet.distance(ears) > f64::from(COWER_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x4645_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let look = look_of(&looks, who);
        let m = fear_sound(fs, what, seed, look, &mut recordings, wait);
        let at = feet + DVec3::Y * what.height();
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(at)
                .range(1.0, COWER_M)
                .gain_db(if matches!(what, Fear::Pant { .. }) {
                    8.0
                } else {
                    5.0
                })
                .reverb(0.12),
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
    fn cowering_and_running_scared_are_heard_and_end() {
        let mut rec = Recordings::default();
        for what in [
            Fear::Down,
            Fear::Shaking { whimper: true },
            Fear::Up,
            Fear::Pant { whimper: false },
        ] {
            let mut m = fear_sound(FS, what, 2, Some((0.0, 30.0)), &mut rec, false);
            let mut buf = vec![0.0f32; (3.0 * FS) as usize];
            let n = m.fill(&mut buf);
            assert!(n < buf.len(), "{what:?} never ends");
            let all = buf[..n].iter().fold(0.0f32, |x, v| x.max(v.abs()));
            assert!(all > 0.002 && all < 0.99, "{what:?} {all}");
        }
    }
}
