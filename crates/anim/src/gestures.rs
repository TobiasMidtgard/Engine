//! Talking gestures ([`crate::build::humanoid`]'s gesture clips): the one-shots played over
//! the body on the game's triggers, and the stances eased from the game's parameters.
//!
//! * Fire any of [`GESTURES`](crate::build::humanoid::GESTURES) (`point_at`, `beckon`,
//!   `shrug`, `nod_yes`, `shake_head`, `scratch_head`) to play it over what the body does
//!   (the nod and the head shake move only the neck and head).
//! * Set `cross_arms` or `hands_on_hips` (0 or 1) to fold the arms or put the hands on the
//!   hips while standing or walking; [`CROSSING_ARMS`](crate::build::humanoid::CROSSING_ARMS)
//!   and [`AKIMBO`](crate::build::humanoid::AKIMBO) follow them, eased.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{AKIMBO, CROSS_ARMS, CROSSING_ARMS, GESTURES, HANDS_ON_HIPS};
use crate::crafts::eased;

/// Play the gestures over the body on the game's triggers.
pub(crate) fn play_gestures(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        let name = t.name.as_str();
        if !GESTURES.contains(&name) {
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

/// Ease the stances toward the game's parameters.
pub(crate) fn ease_gestures(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        for (param, weight) in [(CROSS_ARMS, CROSSING_ARMS), (HANDS_ON_HIPS, AKIMBO)] {
            let want = params.get(param).clamp(0.0, 1.0);
            let now = params.get(weight);
            if want != now {
                let dt = time.delta_for(local);
                params.set(weight, eased(now, want, dt));
            }
        }
    }
}
