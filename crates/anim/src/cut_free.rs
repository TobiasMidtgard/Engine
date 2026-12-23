//! Cutting a captive free ([`crate::build::humanoid`]'s cut-free clips): the rescuer's
//! `cut_rope` played over its body (the dagger out until
//! [`KNIFE_AWAY_AT`](crate::build::humanoid::KNIFE_AWAY_AT)), and the captive's rope taken
//! off when it parts.
//!
//! * The captive stands with `wrists_bound` 1. Stand the rescuer at
//!   [`CUTTER_AT`](crate::build::humanoid::CUTTER_AT) behind it, facing the same way, and fire
//!   `cut_rope` on the rescuer and `cut_free` on the captive together. At
//!   [`CUT_THROUGH_AT`](crate::build::humanoid::CUT_THROUGH_AT) the captive's `wrists_bound`
//!   drops to 0 (its rope is gone, its arms come free of the tied layer).

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{CUT_ROPE, WRISTS_CUT};
use crate::tie::WRISTS_BOUND;

/// Play the rescuer's side over its body.
pub(crate) fn play_cut(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        if t.name != CUT_ROPE {
            continue;
        }
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(CUT_ROPE) {
            animator.play_over(clip, 0.25, 0.3);
        }
    }
}

/// The rope comes off when it parts.
pub(crate) fn note_cut(mut q: Query<(&Animator, &mut AnimationParams)>) {
    for (animator, mut params) in &mut q {
        if animator.curve(WRISTS_CUT) > 0.5 && params.get(WRISTS_BOUND) > 0.5 {
            params.set(WRISTS_BOUND, 0.0);
        }
    }
}
