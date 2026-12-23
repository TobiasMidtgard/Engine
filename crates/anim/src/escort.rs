//! Hauling a tied captive up and marching it off ([`crate::build::humanoid`]'s escort
//! clips): the captor's `haul_up` played over its body, and the two layers eased.
//!
//! * The game stands the captor at [`HAULER_AT`](crate::build::humanoid::HAULER_AT) of a
//!   captive lying tied on its face, turned
//!   [`HAUL_TURN`](crate::build::humanoid::HAUL_TURN), fires `haul_up` on the captor and
//!   `hauled_up` on the captive together, sets the captor's `escorting` to 1, and moves and
//!   turns the captive's root ([`HAULED_TO`](crate::build::humanoid::HAULED_TO),
//!   [`HAULED_TURN`](crate::build::humanoid::HAULED_TURN)). The captor's hold comes on with
//!   the trigger, so its clip runs on into it.
//! * While they march the game keeps the captive's root at
//!   [`ESCORT_AT`](crate::build::humanoid::ESCORT_AT) from the captor's; setting `escorting`
//!   back to 0 lets go where they stand. Anyone with `wrists_bound` at 1 keeps its arms tied
//!   behind it walking and standing ([`HANDS_BOUND`], eased).

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{ESCORT_HOLD, ESCORTING, HANDS_BOUND, HAUL_UP};
use crate::crafts::eased;
use crate::tie::WRISTS_BOUND;

/// Play the captor's haul over its body and put its hold on.
pub(crate) fn play_escort(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &mut AnimationParams)>,
) {
    for t in triggers.read() {
        if t.name != HAUL_UP {
            continue;
        }
        let Ok((mut animator, mut params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        params.set(ESCORT_HOLD, 1.0);
        if let Some(clip) = library.clip(HAUL_UP) {
            animator.play_over(clip, 0.25, 0.0);
        }
    }
}

/// Ease the captor's hold toward `escorting`, the tied arms toward `wrists_bound`.
pub(crate) fn ease_escort(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        for (param, weight) in [(ESCORTING, ESCORT_HOLD), (WRISTS_BOUND, HANDS_BOUND)] {
            let want = params.get(param).clamp(0.0, 1.0);
            let now = params.get(weight);
            if want != now {
                let dt = time.delta_for(local);
                params.set(weight, eased(now, want, dt));
            }
        }
    }
}
