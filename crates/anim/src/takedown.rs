//! Stealth takedowns from behind ([`crate::build::humanoid`]'s paired clips): the game's
//! `takedown_choke`, `takedown_knockout` and `takedown_lethal` triggers on the attacker
//! (played over its whole body), and `choked`, `knocked_out_from_behind` and
//! `stabbed_from_behind` on its victim (graph states that leave the body lying).
//!
//! The game stands the victim [`TAKEDOWN_BEHIND`] ahead of the attacker (× height / 1.8),
//! both facing the same way, and sends both triggers on the same frame. A victim's trigger
//! also stops whatever it was playing over its body. During `takedown_lethal` a dagger is
//! drawn in the attacker's right fist until it is sheathed at [`DAGGER_SHEATHED_AT`].

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
pub use crate::build::humanoid::TAKEDOWN_BEHIND;
use crate::build::humanoid::{DAGGER_SHEATHED_AT, TAKEDOWN_LETHAL, Takedown};

/// This module's: the dagger in the right fist (0 or 1).
pub const DAGGER_IN_HAND: &str = "dagger_in_hand";

/// Play the attacker's side over its body; clear the victim's for its graph state.
pub(crate) fn play_takedown(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(kind) = Takedown::ALL.iter().find(|k| k.attacker_clip() == t.name) {
            if let Some(clip) = library.clip(kind.attacker_clip()) {
                animator.play_over(clip, 0.15, 0.3);
            }
        } else if Takedown::ALL.iter().any(|k| k.victim_clip() == t.name) {
            animator.stop_overlay(0.1);
        }
    }
}

/// Say whether the dagger is out.
pub(crate) fn show_dagger(mut q: Query<(&Animator, &mut AnimationParams)>) {
    for (animator, mut params) in &mut q {
        let out = animator
            .overlay()
            .is_some_and(|o| o.clip.name == TAKEDOWN_LETHAL && o.time < DAGGER_SHEATHED_AT);
        let v = if out { 1.0 } else { 0.0 };
        if params.get(DAGGER_IN_HAND) != v {
            params.set(DAGGER_IN_HAND, v);
        }
    }
}
