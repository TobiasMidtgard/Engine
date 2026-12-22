//! Helping the hurt along ([`crate::build::humanoid`]'s support clips): the helper's
//! `help_up` trigger, and the `supporting` / `supported` params eased into their layers.
//!
//! * The game stands the helper at [`HELPER_AT`](crate::build::humanoid::HELPER_AT) of one
//!   sitting `slumped`, facing the same way, fires `help_up` on the helper and `helped_up` on
//!   the hurt one together, and sets `slumped` to 0 and `supporting` (helper) and `supported`
//!   (hurt one) to 1. Both layers come on at once with the trigger, so the clips run on into
//!   them.
//! * While they walk the game keeps the hurt one's root at
//!   [`SUPPORTED_AT`](crate::build::humanoid::SUPPORTED_AT) from the helper's; setting the two
//!   params back to 0 eases both layers off where they stand.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{HELP_UP, HELPED_UP, HOLDING_UP, LEANING_ON, SUPPORTED, SUPPORTING};
use crate::crafts::eased;

/// Play the helper's getting-up over its body; put both layers on with the triggers.
pub(crate) fn play_support(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &mut AnimationParams)>,
) {
    for t in triggers.read() {
        let Ok((mut animator, mut params)) = q.get_mut(t.entity) else {
            continue;
        };
        match t.name.as_str() {
            HELP_UP => {
                params.set(HOLDING_UP, 1.0);
                if animator.skeleton.index_of("upper_arm_r").is_none() {
                    continue;
                }
                if let Some(clip) = library.clip(HELP_UP) {
                    animator.play_over(clip, 0.25, 0.0);
                }
            }
            HELPED_UP => params.set(LEANING_ON, 1.0),
            _ => {}
        }
    }
}

/// Ease the two layers toward the game's `supporting` and `supported`.
pub(crate) fn ease_support(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        for (param, weight) in [(SUPPORTING, HOLDING_UP), (SUPPORTED, LEANING_ON)] {
            let want = params.get(param).clamp(0.0, 1.0);
            let now = params.get(weight);
            if want != now {
                let dt = time.delta_for(local);
                params.set(weight, eased(now, want, dt));
            }
        }
    }
}
