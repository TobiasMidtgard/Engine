//! Turning the fallen over, and coming round ([`crate::build::humanoid`]'s fallen clips): the
//! roller's `roll_over` trigger. The body's own `rolled_over` and `come_to_sitting` triggers
//! go to its graph.
//!
//! * The game stands the roller at [`ROLL_FROM`](crate::build::humanoid::ROLL_FROM) of a body
//!   lying on its side (one of [`ROLL_LIES`](crate::build::humanoid::ROLL_LIES)), facing the
//!   same way, sets the roller's `roll_from` param to that index and fires `roll_over` on it
//!   with `rolled_over` on the body; in the same frame it turns the body's root
//!   [`ROLLED_TURN`](crate::build::humanoid::ROLLED_TURN) and moves it
//!   [`ROLLED_MOVE`](crate::build::humanoid::ROLLED_MOVE). The body ends on its face
//!   ([`ROLLED_TO`](crate::build::humanoid::ROLLED_TO)), ready to be dragged or lifted.
//! * `come_to_sitting` on a body out cold (with `slumped` set to 1 and the root moved
//!   [`SIT_UP_MOVE`](crate::build::humanoid::SIT_UP_MOVE)) sits it up slumped.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{ROLL_FROM_PARAM, ROLL_OVER, ROLL_OVER_CLIPS};

/// Play the roller's side of a roll, for the lying state its `roll_from` names.
pub(crate) fn play_roll_over(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &AnimationParams)>,
) {
    for t in triggers.read() {
        if t.name != ROLL_OVER {
            continue;
        }
        let Ok((mut animator, params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        let from = (params.get(ROLL_FROM_PARAM).round() as usize).min(1);
        if let Some(clip) = library.clip(ROLL_OVER_CLIPS[from]) {
            animator.play_over(clip, 0.25, 0.35);
        }
    }
}
