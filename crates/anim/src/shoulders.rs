//! A child on a grown-up's shoulders ([`crate::build::humanoid`]'s shoulder clips): the
//! carrier's `child_on_shoulders` eased into its arms' layer.
//!
//! * On the carrier, set [`CHILD_ON_SHOULDERS`](crate::build::humanoid::CHILD_ON_SHOULDERS)
//!   to 1 while a child rides: the hands come up to hold its shins.
//! * On the child, set [`ON_SHOULDERS`](crate::build::humanoid::ON_SHOULDERS) to 1 and put
//!   its root at [`ride_root`](crate::build::humanoid::ride_root) in the carrier's frame each
//!   frame, turned as the carrier is.

use engine_core::prelude::*;
use engine_world::animation::AnimationParams;

use crate::animator::Animator;
use crate::build::humanoid::{CHILD_ON_SHOULDERS, SHOULDER_RIDE};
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
