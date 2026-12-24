//! A child on a grown-up's back ([`crate::build::humanoid`]'s piggyback clips): the
//! carrier's `child_on_back` eased into its upper body's layer, and its `stoop_for_rider` and
//! `let_down_rider` played on the game's triggers.
//!
//! * On the carrier, set [`CHILD_ON_BACK`](crate::build::humanoid::CHILD_ON_BACK) to 1 while
//!   a child rides: it leans a little and its hands go back under the child's knees.
//! * On the child, set [`ON_CARRIER_BACK`](crate::build::humanoid::ON_CARRIER_BACK) to 1 and
//!   put its root at [`back_root`](crate::build::humanoid::back_root) in the carrier's frame
//!   each frame, turned as the carrier is.
//! * To get it on, fire `stoop_for_rider` on the carrier and `climb_on_back` on the child
//!   together (and move its root along [`climb_root`](crate::build::humanoid::climb_root));
//!   `let_down_rider` with `slide_off_back` gets it off.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{CHILD_ON_BACK, PIGGYBACK, PIGGYBACK_MOVES};
use crate::crafts::eased;

/// Ease the carrier's lean and hands in under the child's knees and out again.
pub(crate) fn ease_piggyback(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let want = params.get(CHILD_ON_BACK).clamp(0.0, 1.0);
        let now = params.get(PIGGYBACK);
        if want != now {
            let dt = time.delta_for(local);
            params.set(PIGGYBACK, eased(now, want, dt));
        }
    }
}

/// Play the carrier's stoop to take the child on, and to let it off, on the game's triggers.
pub(crate) fn play_piggyback(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        let name = t.name.as_str();
        if !PIGGYBACK_MOVES.contains(&name) {
            continue;
        }
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(name) {
            animator.play_over(clip, 0.2, 0.3);
        }
    }
}
