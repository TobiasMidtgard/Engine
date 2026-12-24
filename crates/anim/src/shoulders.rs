//! A child on a grown-up's shoulders ([`crate::build::humanoid`]'s shoulder clips): the
//! carrier's `child_on_shoulders` eased into its arms' layer, and its `lift_child` and
//! `set_down_child` played on the game's triggers.
//!
//! * On the carrier, set [`CHILD_ON_SHOULDERS`](crate::build::humanoid::CHILD_ON_SHOULDERS)
//!   to 1 while a child rides: the hands come up to hold its shins.
//! * On the child, set [`ON_SHOULDERS`](crate::build::humanoid::ON_SHOULDERS) to 1 and put
//!   its root at [`ride_root`](crate::build::humanoid::ride_root) in the carrier's frame each
//!   frame, turned as the carrier is.
//! * To lift it up there, fire `lift_child` on the carrier and `lifted_onto_shoulders` on the
//!   child together (and move its root along
//!   [`lift_root`](crate::build::humanoid::lift_root)); `set_down_child` with
//!   `set_down_from_shoulders` sets it down.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{CHILD_ON_SHOULDERS, SHOULDER_LIFTS, SHOULDER_RIDE};
use crate::crafts::eased;

/// Ease the carrier's arms up to the child's shins and down again.
pub(crate) fn ease_shoulders(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let want = params.get(CHILD_ON_SHOULDERS).clamp(0.0, 1.0);
        let now = params.get(SHOULDER_RIDE);
        if want != now {
            let dt = time.delta_for(local);
            params.set(SHOULDER_RIDE, eased(now, want, dt));
        }
    }
}

/// Play the carrier's lift and set-down over its body on the game's triggers.
pub(crate) fn play_shoulders(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        let name = t.name.as_str();
        if !SHOULDER_LIFTS.contains(&name) {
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
