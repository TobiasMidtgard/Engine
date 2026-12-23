//! Wading ([`crate::build::humanoid`]'s wading steps): the game's [`WADE`] (the water's depth
//! at the feet over the body's height) eased into [`WADING`], which the walk blends by, and
//! [`WADE_ARMS`], the arms held up out of deep water.
//!
//! [`WADING`] follows the depth only while the body walks straight ahead (or stands): the
//! wading steps go forward, so a sidestep or a step back through water keeps its own steps.

use engine_core::prelude::*;
use engine_world::animation::AnimationParams;

use crate::animator::Animator;
use crate::build::humanoid::{ARMS_FROM, ARMS_UP, WADE, WADE_ARMS, WADING};
use crate::crafts::eased;

/// How much of the wading a walk in direction `heading` (radians from straight ahead) takes:
/// all of it within 45 degrees, none past 75.
fn ahead(heading: f32) -> f32 {
    let u = ((heading.cos() - 0.26) / (0.71 - 0.26)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Ease the wading and the arms toward the game's depth.
pub(crate) fn wade(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let depth = params.get(WADE).max(0.0);
        let (now, arms) = (params.get(WADING), params.get(WADE_ARMS));
        if depth == 0.0 && now == 0.0 && arms == 0.0 {
            continue;
        }
        let dt = time.delta_for(local);
        let moving = params.get("speed") > 0.2;
        let want = depth
            * if moving {
                ahead(params.get("heading"))
            } else {
                1.0
            };
        let u = ((depth - ARMS_FROM) / (ARMS_UP - ARMS_FROM)).clamp(0.0, 1.0);
        let lift = u * u * (3.0 - 2.0 * u);
        for (name, now, want) in [(WADING, now, want), (WADE_ARMS, arms, lift)] {
            if now != want {
                params.set(name, eased(now, want, dt));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_ahead_wades_and_sideways_steps_as_on_land() {
        assert_eq!(ahead(0.0), 1.0);
        assert_eq!(ahead(0.6), 1.0);
        assert_eq!(ahead(std::f32::consts::FRAC_PI_2), 0.0);
        assert_eq!(ahead(std::f32::consts::PI), 0.0);
        let half = ahead(1.1);
        assert!(half > 0.1 && half < 0.9, "{half}");
    }
}
