//! Sitting round a fire ([`crate::build::humanoid`]'s camp clips): how the body sits eased
//! from the game's `ground_pose`, the fire poked and the hands warmed on the game's
//! triggers, and the stick put in the hand while it is held.
//!
//! * Raise [`SIT_GROUND`](crate::build::humanoid::SIT_GROUND) to sit down on the spot (and
//!   drop it to get up); set [`GROUND_POSE`](crate::build::humanoid::GROUND_POSE) 0, 1 or 2.
//! * Fire `poke_fire` or `warm_hands_seated` while sitting. [`STICK_IN_HAND`] is 1 while the
//!   stick is in the hand (draw the one lying by the sitter only while it is 0).

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    CAMP, GROUND_POSE, GROUND_POSING, POKE_FIRE, STICK_LAID_AT, STICK_TAKEN_AT,
};
use crate::crafts::eased;

/// 1 while the poking stick is in the right hand (this module's).
pub const STICK_IN_HAND: &str = "stick_in_hand";

/// Play the camp clips over the sitting body on the game's triggers.
pub(crate) fn play_camp(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        let name = t.name.as_str();
        if !CAMP.contains(&name) {
            continue;
        }
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(name) {
            animator.play_over(clip, 0.35, 0.4);
        }
    }
}

/// Ease how the body sits toward the game's pose, and put the stick in the hand while
/// `poke_fire` holds it.
pub(crate) fn camp(
    time: Res<Time>,
    mut q: Query<(&Animator, &mut AnimationParams, Option<&LocalTimeScale>)>,
) {
    for (animator, mut params, local) in &mut q {
        let want = params.get(GROUND_POSE).clamp(0.0, 2.0);
        let now = params.get(GROUND_POSING);
        if want != now {
            let dt = time.delta_for(local);
            params.set(GROUND_POSING, eased(now, want, dt));
        }
        let held = animator.overlay().is_some_and(|o| {
            o.clip.name == POKE_FIRE && (STICK_TAKEN_AT..STICK_LAID_AT).contains(&o.time)
        });
        let v = if held { 1.0 } else { 0.0 };
        if params.get(STICK_IN_HAND) != v {
            params.set(STICK_IN_HAND, v);
        }
    }
}
