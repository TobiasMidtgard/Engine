//! Dragging a body clear by the armpits ([`crate::build::humanoid`]'s drag clips): the
//! dragger's `grab_to_drag` and `let_go_drag` triggers and its `dragging_body` param. The
//! body's own `grabbed_to_drag` and `dropped_from_drag` triggers go to its graph.
//!
//! * The game stands the dragger at [`DRAG_FROM`](crate::build::humanoid::DRAG_FROM) of a
//!   body lying on its face (one of [`DRAG_LIES`](crate::build::humanoid::DRAG_LIES)), turned
//!   [`DRAG_TURN`](crate::build::humanoid::DRAG_TURN) from it, fires `grab_to_drag` on the
//!   dragger and `grabbed_to_drag` on the body together and sets `dragging_body` to 1.
//! * While it drags, the game moves the dragger backward (`speed` up to
//!   [`DRAG_SPEED`](crate::build::humanoid::DRAG_SPEED)) and keeps the body's root at the same
//!   place and turn from the dragger's.
//! * `let_go_drag` with `dropped_from_drag` (and `dragging_body` to 0) lowers the body where
//!   it is.

use engine_core::prelude::*;
use engine_world::animation::AnimationTrigger;

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{GRAB_TO_DRAG, LET_GO_DRAG};

/// Play the dragger's grab and let-go on the game's triggers.
pub(crate) fn play_drag(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        let (clip, fade) = match t.name.as_str() {
            GRAB_TO_DRAG => (GRAB_TO_DRAG, (0.25, 0.3)),
            LET_GO_DRAG => (LET_GO_DRAG, (0.15, 0.35)),
            _ => continue,
        };
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, fade.0, fade.1);
        }
    }
}
