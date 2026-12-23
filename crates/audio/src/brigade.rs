//! A bucket chain at a fire (NPC AI's fire errands: params `draw_water` and `carry`, trigger
//! `throw`; Animation's `bucket_throw`), heard bucket by bucket down the line:
//!
//! * **Drawn** (`draw_water` coming on, the first of the line at the well): the bucket
//!   plunged in, filled in a hurry and hauled out streaming ([`DRAW_S`]).
//! * **Taken** (`carry` coming on: a bucket handed on, or taken up): the bail swung up
//!   creaking, and the water slapping round in a full one or an empty knocking hollow. A
//!   bucket is full fresh from the well, or taken from a full one's hands: the one each turned
//!   to the moment before (within [`HAND_M`]); the empties go back down the other line, or
//!   are taken off the pile at the fire.
//! * **Carried**: while a full bucket is held, the water slops at every [`STRIDE_M`] walked.
//! * **Heaved** (`throw` from one holding a bucket, not a child skipping stones): swung back
//!   and flung at the fire at [`THROW_RELEASE`]; the fire's hiss is the douse's.

use std::collections::{HashMap, HashSet};

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// NPC AI's draw at the well (s).
pub const DRAW_S: f32 = 3.0;
/// When the water leaves the bucket, s into Animation's `bucket_throw`.
pub const THROW_RELEASE: f32 = 0.62;
/// A slop every this far walked with a full bucket (m).
pub const STRIDE_M: f64 = 0.75;
/// Heard within (m), and carriers heard at once.
pub const BRIGADE_M: f64 = 25.0;
pub const MOST_CARRIERS: usize = 4;
/// A bucket is taken from the hands of one within this (m), turned to.
pub const HAND_M: f64 = 2.6;

/// One moment of a bucket chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brigade {
    Drawn,
    Taken,
    Carried,
    Heaved,
}

impl Brigade {
    pub fn cue(self) -> &'static str {
        match self {
            Brigade::Drawn => "brigade.drawn",
            Brigade::Taken => "brigade.taken",
            Brigade::Carried => "brigade.carried",
            Brigade::Heaved => "brigade.heaved",
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Brigade::Heaved => 8.0,
            Brigade::Drawn => 6.0,
            Brigade::Taken | Brigade::Carried => 5.0,
        }
    }

    /// How high on the body (m).
    fn up(self) -> f64 {
        match self {
            Brigade::Heaved => 1.0,
            _ => 0.4,
        }
    }
}

/// What each body held last frame and which way it faced, whose buckets are full, who throws
/// (the end of the line, never handing on), and where each last slopped.
#[derive(Resource, Default)]
pub struct Brigades {
    was: HashMap<Entity, (bool, bool, Vec3)>,
    full: HashSet<Entity>,
    throwers: HashSet<Entity>,
    slopped: HashMap<Entity, DVec3>,
    played: u64,
}

impl Brigades {
    /// Whether `e` holds a full bucket.
    pub fn is_full(&self, e: Entity) -> bool {
        self.full.contains(&e)
    }
}

/// Bucket chains heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn brigade_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    mut state: ResMut<Brigades>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let ears = audio.listener_position();
    let st = &mut *state;
    let mut moments: Vec<(Entity, Brigade, DVec3, bool)> = Vec::new();
    for t in triggers.read() {
        let Ok((e, p, at)) = bodies.get(t.entity) else {
            continue;
        };
        if t.name == "throw" && p.get("carry") > 0.5 && p.get("skip") <= 0.5 {
            moments.push((e, Brigade::Heaved, at.translation(), true));
            st.full.remove(&e);
            st.throwers.insert(e);
        }
    }
    let mut carriers: Vec<(f64, Entity, DVec3)> = Vec::new();
    let mut seen: std::collections::HashSet<Entity> = Default::default();
    // Buckets coming into hands: who, where, which way it faced the moment before.
    let mut takes: Vec<(Entity, DVec3, Vec3)> = Vec::new();
    // The hands a bucket can be taken from: held last frame, or fresh from the well.
    let mut holding: Vec<(Entity, DVec3)> = Vec::new();
    for (e, p, at) in &bodies {
        let carry = p.get("carry") > 0.5;
        let draw = p.get("draw_water") > 0.5;
        let pos = at.translation();
        let mut ahead = at.forward();
        ahead.y = 0.0;
        let ahead = ahead.normalize_or_zero();
        seen.insert(e);
        let (was_carry, was_draw, was_ahead) = st
            .was
            .insert(e, (carry, draw, ahead))
            .unwrap_or((carry, draw, ahead));
        if draw && !was_draw {
            moments.push((e, Brigade::Drawn, pos, true));
        }
        if !carry {
            st.full.remove(&e);
        } else if !was_carry && was_draw && !draw {
            st.full.insert(e);
            moments.push((e, Brigade::Taken, pos, true));
            holding.push((e, pos));
            st.slopped.insert(e, pos);
        } else if !was_carry {
            takes.push((e, pos, was_ahead));
            st.slopped.insert(e, pos);
        } else {
            holding.push((e, pos));
        }
        if carry && pos.distance(ears) < BRIGADE_M {
            carriers.push((pos.distance(ears), e, pos));
        } else {
            st.slopped.remove(&e);
        }
    }
    // Each taken from the hands it was turned to, within reach: full from full ones.
    let mut now_full = Vec::new();
    for (e, pos, was_ahead) in takes {
        let giver = holding
            .iter()
            .filter(|(g, _)| !st.throwers.contains(g))
            .filter_map(|&(g, gp)| {
                let mut d = gp - pos;
                d.y = 0.0;
                let len = d.length();
                let toward = was_ahead.as_dvec3().dot(d / len.max(1e-6));
                (len < HAND_M && toward > 0.5).then_some((g, len - toward))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let full = giver.is_some_and(|(g, _)| st.full.contains(&g));
        if full {
            now_full.push(e);
        }
        moments.push((e, Brigade::Taken, pos, full));
    }
    st.full.extend(now_full);
    st.was.retain(|e, _| seen.contains(e));
    st.full.retain(|e| seen.contains(e));
    st.throwers.retain(|e| seen.contains(e));
    carriers.sort_by(|a, b| a.0.total_cmp(&b.0));
    carriers.truncate(MOST_CARRIERS);
    carriers.retain(|c| st.full.contains(&c.1));
    for (_, e, pos) in carriers {
        let last = st.slopped.entry(e).or_insert(pos);
        let mut d = pos - *last;
        d.y = 0.0;
        if d.length() >= STRIDE_M {
            *last = pos;
            moments.push((e, Brigade::Carried, pos, true));
        }
    }
    if !audio.is_running() || !settings.brigade {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (e, what, pos, full) in moments {
        if pos.distance(ears) > BRIGADE_M {
            continue;
        }
        st.played += 1;
        let seed = 0x4252_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let r = &mut *recordings;
        let sound = match what {
            Brigade::Drawn => crate::well::chain_draw_sound(fs, seed, r, wait),
            Brigade::Taken => crate::well::taken_sound(fs, seed, full, r, wait),
            Brigade::Carried => crate::well::step_sound(fs, seed, r, wait),
            Brigade::Heaved => crate::well::heave_sound(fs, seed, THROW_RELEASE, r, wait),
        };
        let p = pos + DVec3::Y * what.up();
        let id = audio.play_boxed(
            Box::new(sound),
            PlayOptions::at(p)
                .range(1.5, BRIGADE_M as f32)
                .gain_db(what.gain_db() - if full { 0.0 } else { 2.0 })
                .follow(e),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: if what == Brigade::Taken && !full {
                    "brigade.taken_empty".into()
                } else {
                    what.cue().into()
                },
                loudness: 0.06,
            });
        }
    }
}
