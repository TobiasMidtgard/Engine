//! Searching after a noise ([`crate::build::humanoid`]'s search clips): the game's `search`
//! param eases the wary trunk and head over whatever the body does, and its `listen`,
//! `look_round`, `peek_left`, `peek_right`, `check_under`, `prod` and `give_up_search`
//! triggers play over it.
//!
//! * While a torch is carried ([`CARRYING_TORCH`] up), the clips that use the left hand play
//!   their `_torch` versions, which leave the left arm holding the torch.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{CARRYING_TORCH, SEARCH, SEARCH_TRIGGERS, SEARCHING, TORCH_SUFFIX};
use crate::crafts::eased;

/// Play the search overlays on the game's triggers.
pub(crate) fn play_search(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &AnimationParams)>,
) {
    for t in triggers.read() {
        let Some(&(_, clip, has_torch)) = SEARCH_TRIGGERS.iter().find(|x| x.0 == t.name) else {
            continue;
        };
        let Ok((mut animator, params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        let name = if has_torch && params.get(CARRYING_TORCH) > 0.5 {
            format!("{clip}{TORCH_SUFFIX}")
        } else {
            clip.to_string()
        };
        if let Some(clip) = library.clip(&name) {
            animator.play_over(clip, 0.3, 0.4);
        }
    }
}

/// Ease the wary layer toward the game's `search`.
pub(crate) fn ease_search(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let want = params.get(SEARCH).clamp(0.0, 1.0);
        let now = params.get(SEARCHING);
        if want != now {
            let dt = time.delta_for(local);
            params.set(SEARCHING, eased(now, want, dt));
        }
    }
}
