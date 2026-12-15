//! Sitting out of an evening ([`crate::build::humanoid`]'s stool and call): the game's
//! `carry_stool` eases [`CARRYING_STOOL`] in and out (and [`crate::tools`] draws the stool
//! under the arm), and its `call_out` trigger plays over whatever the body is doing.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{CALL_OUT_CLIP, CARRY_STOOL, CARRYING_STOOL};

/// How long the stool takes to come up under the arm or go down (s).
const STOOL_EASE: f32 = 0.3;

/// Play the call on the game's trigger.
pub(crate) fn play_evening(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        if t.name != "call_out" {
            continue;
        }
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(CALL_OUT_CLIP) {
            animator.play_over(clip, 0.25, 0.4);
        }
    }
}

/// Where the stool's weight goes next from `now` toward `want` over `dt`.
pub(crate) fn eased(now: f32, want: f32, dt: f32) -> f32 {
    if (want - now).abs() < 0.002 {
        return want;
    }
    now + (want - now) * (1.0 - (-dt / STOOL_EASE).exp())
}

/// Ease the stool under the arm toward the game's `carry_stool`.
pub(crate) fn ease_evening(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let want = params.get(CARRY_STOOL).clamp(0.0, 1.0);
        let now = params.get(CARRYING_STOOL);
        if want == now {
            continue;
        }
        let next = eased(now, want, time.delta_for(local));
        params.set(CARRYING_STOOL, next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stool_comes_up_under_the_arm_and_settles() {
        let mut v = 0.0;
        for _ in 0..30 {
            v = eased(v, 1.0, 1.0 / 60.0);
        }
        assert!(v > 0.75 && v < 1.0, "half a second in: {v}");
        for _ in 0..300 {
            v = eased(v, 1.0, 1.0 / 60.0);
        }
        assert_eq!(v, 1.0);
    }
}
