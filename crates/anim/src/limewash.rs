//! Limewashing a house front ([`crate::build::humanoid`]'s strokes, bucket and dips): the
//! game's `limewash` and `carry_bucket` ease their layers, and `set_down_bucket`,
//! `dip_brush`, `dip_brush_left` and `take_up_bucket` play over whatever the body is doing.
//!
//! * **In hand.** [`LIME_BRUSH_IN_HAND`] and [`LIME_BUCKET_IN_HAND`] say what
//!   [`crate::tools`] draws: the brush while `limewash` is up, through a dip, from when it is
//!   drawn out of the bucket in a set-down ([`BRUSH_OUT_AT`]) and until it is stood back in it
//!   in a take-up ([`BRUSH_IN_AT`]); the bucket (with the brush standing in it) while
//!   `carry_bucket` is up, until it is stood down ([`BUCKET_DOWN_AT`]) and from when it is
//!   lifted ([`BUCKET_UP_AT`]). The game draws the bucket while it stands on the ground.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    BRUSH_IN_AT, BRUSH_OUT_AT, BUCKET_DOWN_AT, BUCKET_UP_AT, CARRY_BUCKET, CARRYING_BUCKET,
    DIP_CLIPS, DIP_SECS, LIMEWASH, LIMEWASHING, SET_DOWN_BUCKET_CLIP, SET_DOWN_BUCKET_SECS,
    TAKE_UP_BUCKET_CLIP, TAKE_UP_BUCKET_SECS,
};
use crate::crafts::eased;

/// What is in the right hand (0 or 1, this module's).
pub const LIME_BRUSH_IN_HAND: &str = "lime_brush_in_hand";
pub const LIME_BUCKET_IN_HAND: &str = "lime_bucket_in_hand";

/// The bucket chore played over the body (1 set down, 2 a dip, 3 take up; 0 none) and how
/// long it has run (s): kept on the person, this module's.
pub const LIME_CHORE: &str = "lime_chore";
pub const LIME_CHORE_T: &str = "lime_chore_t";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LimeChore {
    SetDown = 1,
    Dip = 2,
    TakeUp = 3,
}

impl LimeChore {
    fn secs(self) -> f32 {
        match self {
            LimeChore::SetDown => SET_DOWN_BUCKET_SECS,
            LimeChore::Dip => DIP_SECS,
            LimeChore::TakeUp => TAKE_UP_BUCKET_SECS,
        }
    }

    fn playing(params: &AnimationParams) -> Option<(LimeChore, f32)> {
        let chore = match params.get(LIME_CHORE).round() as i32 {
            1 => LimeChore::SetDown,
            2 => LimeChore::Dip,
            3 => LimeChore::TakeUp,
            _ => return None,
        };
        Some((chore, params.get(LIME_CHORE_T)))
    }
}

/// Play the bucket's set-down, the dips and the take-up on the game's triggers.
pub(crate) fn play_limewash(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &mut AnimationParams)>,
) {
    for t in triggers.read() {
        let (chore, clip, fade) = match t.name.as_str() {
            "set_down_bucket" => (LimeChore::SetDown, SET_DOWN_BUCKET_CLIP, (0.25, 0.3)),
            "dip_brush" => (LimeChore::Dip, DIP_CLIPS[0], (0.25, 0.3)),
            "dip_brush_left" => (LimeChore::Dip, DIP_CLIPS[1], (0.25, 0.3)),
            "take_up_bucket" => (LimeChore::TakeUp, TAKE_UP_BUCKET_CLIP, (0.3, 0.3)),
            _ => continue,
        };
        let Ok((mut animator, mut params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        params.set(LIME_CHORE, chore as i32 as f32);
        params.set(LIME_CHORE_T, 0.0);
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, fade.0, fade.1);
        }
    }
}

/// What the right hand holds: (the brush, the bucket).
pub(crate) fn in_hand(params: &AnimationParams, playing: Option<(LimeChore, f32)>) -> (bool, bool) {
    let up = |p: &str| params.get(p) > 0.5;
    match playing {
        Some((LimeChore::SetDown, t)) => (t >= BRUSH_OUT_AT, t < BUCKET_DOWN_AT),
        Some((LimeChore::Dip, _)) => (true, false),
        Some((LimeChore::TakeUp, t)) => (t < BRUSH_IN_AT, t >= BUCKET_UP_AT),
        None => (up(LIMEWASH), !up(LIMEWASH) && up(CARRY_BUCKET)),
    }
}

/// Ease the layers toward the game's params, run the chore's clock and say what is in hand.
pub(crate) fn ease_limewash(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let playing = LimeChore::playing(&params);
        let idle = playing.is_none()
            && [
                LIMEWASH,
                CARRY_BUCKET,
                LIMEWASHING,
                CARRYING_BUCKET,
                LIME_BRUSH_IN_HAND,
                LIME_BUCKET_IN_HAND,
            ]
            .iter()
            .all(|&p| params.get(p) == 0.0);
        if idle {
            continue;
        }
        let dt = time.delta_for(local);
        let playing = playing.and_then(|(chore, t)| {
            let t = t + dt;
            if t < chore.secs() {
                params.set(LIME_CHORE_T, t);
                Some((chore, t))
            } else {
                params.set(LIME_CHORE, 0.0);
                params.set(LIME_CHORE_T, 0.0);
                None
            }
        });
        for (param, weight) in [(LIMEWASH, LIMEWASHING), (CARRY_BUCKET, CARRYING_BUCKET)] {
            let want = params.get(param).clamp(0.0, 1.0);
            let now = params.get(weight);
            if want != now {
                params.set(weight, eased(now, want, dt));
            }
        }
        let (brush, bucket) = in_hand(&params, playing);
        for (name, on) in [(LIME_BRUSH_IN_HAND, brush), (LIME_BUCKET_IN_HAND, bucket)] {
            let v = if on { 1.0 } else { 0.0 };
            if params.get(name) != v {
                params.set(name, v);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bucket_and_the_brush_change_hands_at_the_right_moments() {
        let mut p = AnimationParams::default();
        p.set(CARRY_BUCKET, 1.0);
        assert_eq!(in_hand(&p, None), (false, true));
        assert_eq!(in_hand(&p, Some((LimeChore::SetDown, 0.2))), (false, true));
        assert_eq!(
            in_hand(&p, Some((LimeChore::SetDown, BUCKET_DOWN_AT + 0.1))),
            (false, false)
        );
        assert_eq!(
            in_hand(&p, Some((LimeChore::SetDown, BRUSH_OUT_AT + 0.1))),
            (true, false)
        );
        p.set(CARRY_BUCKET, 0.0);
        p.set(LIMEWASH, 1.0);
        assert_eq!(in_hand(&p, None), (true, false));
        assert_eq!(in_hand(&p, Some((LimeChore::Dip, 1.0))), (true, false));
        assert_eq!(in_hand(&p, Some((LimeChore::TakeUp, 0.2))), (true, false));
        assert_eq!(
            in_hand(&p, Some((LimeChore::TakeUp, BUCKET_UP_AT + 0.1))),
            (false, true)
        );
    }
}
