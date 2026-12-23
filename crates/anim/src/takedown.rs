//! Stealth takedowns from behind ([`crate::build::humanoid`]'s paired clips): the game's
//! `takedown_choke`, `takedown_knockout` and `takedown_lethal` triggers on the attacker
//! (played over its whole body), and `choked`, `knocked_out_from_behind` and
//! `stabbed_from_behind` on its victim (graph states that leave the body lying).
//!
//! The game stands the victim [`TAKEDOWN_BEHIND`] ahead of the attacker (× height / 1.8),
//! both facing the same way, and sends both triggers on the same frame. A victim's trigger
//! also stops whatever it was playing over its body. During `takedown_lethal` a dagger is
//! drawn in the attacker's right fist until it is sheathed at [`DAGGER_SHEATHED_AT`]. The
//! missed takedowns, the sleepers' and the drops from above (`takedown_drop`,
//! `takedown_drop_lethal` with `dropped_on`, `stabbed_from_above`) play the same way.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
pub use crate::build::humanoid::TAKEDOWN_BEHIND;
use crate::build::humanoid::{CUT_ROPE, DROP_PAIRS, KNIFE_AWAY_AT, MISSED_PAIRS};
use crate::build::humanoid::{
    DAGGER_DROPPED_AT, DAGGER_SHEATHED_AT, DROP_SHEATHED_AT, SLEEPER_SHEATHED_AT,
    TAKEDOWN_DROP_LETHAL, TAKEDOWN_KNIFE_TWISTED, TAKEDOWN_LETHAL, TAKEDOWN_SLEEPER_LETHAL,
    Takedown,
};

/// This module's: the dagger in the right fist (0 or 1).
pub const DAGGER_IN_HAND: &str = "dagger_in_hand";
/// The game's: a dagger drawn and held in the right fist outside a takedown (0 or 1; a
/// searching guard's, say).
pub const DAGGER_DRAWN: &str = "dagger_drawn";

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
        let attacker = Takedown::ALL
            .iter()
            .map(|k| k.attacker_clip())
            .chain(MISSED_PAIRS.iter().map(|p| p.0))
            .chain(DROP_PAIRS.iter().map(|p| p.0))
            .find(|&a| a == t.name);
        if let Some(name) = attacker {
            if let Some(clip) = library.clip(name) {
                animator.play_over(clip, 0.15, 0.3);
            }
        } else if Takedown::ALL
            .iter()
            .map(|k| k.victim_clip())
            .chain(MISSED_PAIRS.iter().map(|p| p.1))
            .chain(DROP_PAIRS.iter().map(|p| p.1))
            .any(|v| v == t.name)
        {
            animator.stop_overlay(0.1);
        }
    }
}

/// Say whether the dagger is out.
pub(crate) fn show_dagger(mut q: Query<(&Animator, &mut AnimationParams)>) {
    for (animator, mut params) in &mut q {
        let drawn = params.get(DAGGER_DRAWN) > 0.5;
        let out = drawn
            || animator.overlay().is_some_and(|o| {
                let until = match o.clip.name.as_str() {
                    TAKEDOWN_LETHAL => DAGGER_SHEATHED_AT,
                    TAKEDOWN_KNIFE_TWISTED => DAGGER_DROPPED_AT,
                    TAKEDOWN_SLEEPER_LETHAL => SLEEPER_SHEATHED_AT,
                    TAKEDOWN_DROP_LETHAL => DROP_SHEATHED_AT,
                    // Cutting a captive free.
                    CUT_ROPE => KNIFE_AWAY_AT,
                    _ => return false,
                };
                o.time < until
            });
        let v = if out { 1.0 } else { 0.0 };
        if params.get(DAGGER_IN_HAND) != v {
            params.set(DAGGER_IN_HAND, v);
        }
    }
}
