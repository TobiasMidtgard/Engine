//! A small child on a grown-up's hip ([`crate::build::humanoid`]'s hip clips): the carrier's
//! `child_on_hip` eased into its left arm's layer, and its `pick_up_child` and
//! `put_down_child` played on the game's triggers.
//!
//! * On the carrier, set [`CHILD_ON_HIP`](crate::build::humanoid::CHILD_ON_HIP) to 1 while
//!   a child rides: its left arm comes round under the child.
//! * On the child, set [`ON_CARRIER_HIP`](crate::build::humanoid::ON_CARRIER_HIP) to 1 and
//!   put its root at [`hip_root`](crate::build::humanoid::hip_root) in the carrier's frame each
//!   frame, turned [`HIP_FACING`](crate::build::humanoid::HIP_FACING) from the carrier.
//! * To pick it up, fire `pick_up_child` on the carrier and `picked_up_onto_hip` on the child
//!   together (and move its root along
//!   [`pick_up_root`](crate::build::humanoid::pick_up_root)); `put_down_child` with
//!   `put_down_from_hip` puts it down.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{CHILD_ON_HIP, HIP_CARRY, HIP_MOVES};
use crate::crafts::eased;

/// Ease the carrier's left arm round under the child and away again.
pub(crate) fn ease_hip(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let want = params.get(CHILD_ON_HIP).clamp(0.0, 1.0);
        let now = params.get(HIP_CARRY);
        if want != now {
            let dt = time.delta_for(local);
            params.set(HIP_CARRY, eased(now, want, dt));
        }
    }
}

/// Play the carrier's pick-up and put-down over its body on the game's triggers.
pub(crate) fn play_hip(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        let name = t.name.as_str();
        if !HIP_MOVES.contains(&name) {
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
