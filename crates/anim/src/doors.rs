//! At a door ([`crate::build::humanoid`]'s door clips): `knock_door`, `unlock_door` and
//! `open_door` played over the body on the game's triggers, and the key drawn in the right
//! hand through an unlock.
//!
//! * Stand the person square to the shut door,
//!   [`DOOR_AHEAD`](crate::build::humanoid::DOOR_AHEAD) from its face, the hinge on the left.
//! * `knock_door` raises a `knock` event at each knock (for its sound); `unlock_door` raises
//!   `unlocked` when the key turns home, the key in hand from
//!   [`KEY_TAKEN_AT`](crate::build::humanoid::KEY_TAKEN_AT) to
//!   [`KEY_STOWED_AT`](crate::build::humanoid::KEY_STOWED_AT).
//! * `open_door`: the game turns its door about the hinge by
//!   [`door_swing`](crate::build::humanoid::door_swing) of the clip's time (the latch lifts
//!   at the `latch` event), then walks the person through.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{KEY_STOWED_AT, KEY_TAKEN_AT, KNOCK_DOOR, OPEN_DOOR, UNLOCK_DOOR};

/// This module's: a door key in the right hand (0 or 1).
pub const KEY_IN_HAND: &str = "key_in_hand";

/// Play the door clips over the body on the game's triggers.
pub(crate) fn play_door(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        let name = t.name.as_str();
        if ![KNOCK_DOOR, UNLOCK_DOOR, OPEN_DOOR].contains(&name) {
            continue;
        }
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(name) {
            animator.play_over(clip, 0.25, 0.35);
        }
    }
}

/// The key in the right hand through an unlock.
pub(crate) fn show_key(mut q: Query<(&Animator, &mut AnimationParams)>) {
    for (animator, mut params) in &mut q {
        let held = animator.overlay().is_some_and(|o| {
            o.clip.name == UNLOCK_DOOR && (KEY_TAKEN_AT..KEY_STOWED_AT).contains(&o.time)
        });
        let v = if held { 1.0 } else { 0.0 };
        if params.get(KEY_IN_HAND) != v {
            params.set(KEY_IN_HAND, v);
        }
    }
}
