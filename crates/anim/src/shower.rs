//! Caught in a shower ([`crate::build::humanoid`]'s hand over the head, shaking off and
//! feeling for rain): the game's `cover_head` eases [`COVERING_HEAD`] in and out, and the
//! `shake_off` and `feel_rain` triggers play over whatever the body is doing.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{COVER_HEAD, COVERING_HEAD, FEEL_RAIN_CLIP, SHAKE_OFF_CLIP};

/// How fast the hand goes up over the head and comes down (s): quicker than most layers, as
/// the rain comes on.
const COVER_EASE: f32 = 0.12;

/// Play the shaking off and the hand held out on the game's triggers.
pub(crate) fn play_shower(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        let (clip, fade) = match t.name.as_str() {
            "shake_off" => (SHAKE_OFF_CLIP, (0.2, 0.35)),
            "feel_rain" => (FEEL_RAIN_CLIP, (0.3, 0.45)),
            _ => continue,
        };
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, fade.0, fade.1);
        }
    }
}

/// Where the cover goes next from `now` toward `want` over `dt`.
pub(crate) fn eased(now: f32, want: f32, dt: f32) -> f32 {
    if (want - now).abs() < 0.002 {
        return want;
    }
    now + (want - now) * (1.0 - (-dt / COVER_EASE).exp())
}

/// Ease the hand over the head toward the game's `cover_head`.
pub(crate) fn ease_shower(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let want = params.get(COVER_HEAD).clamp(0.0, 1.0);
        let now = params.get(COVERING_HEAD);
        if want == now {
            continue;
        }
        let next = eased(now, want, time.delta_for(local));
        params.set(COVERING_HEAD, next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hand_goes_up_quickly_and_settles() {
        let mut v = 0.0;
        for _ in 0..15 {
            v = eased(v, 1.0, 1.0 / 60.0);
        }
        assert!(v > 0.85, "a quarter second in: {v}");
        for _ in 0..120 {
            v = eased(v, 1.0, 1.0 / 60.0);
        }
        assert_eq!(v, 1.0);
    }
}
