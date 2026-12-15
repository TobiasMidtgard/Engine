//! Crafts out of doors ([`crate::build::humanoid`]'s craft layers and overlays): each of the
//! game's craft params eases its layer in and out, and `set_out`, `pack_in`, `set_aside` and
//! `set_aside_left` play over whatever the body is doing.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{CRAFT_LAYERS, PACK_IN_CLIP, SET_ASIDE_CLIPS, SET_OUT_CLIP};

/// How long a craft takes to take up or put down (s).
const CRAFT_EASE: f32 = 0.35;

/// Play the craft overlays on the game's triggers.
pub(crate) fn play_crafts(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        let (clip, fade) = match t.name.as_str() {
            "set_out" => (SET_OUT_CLIP, (0.3, 0.35)),
            "pack_in" => (PACK_IN_CLIP, (0.3, 0.35)),
            "set_aside" => (SET_ASIDE_CLIPS[0], (0.3, 0.4)),
            "set_aside_left" => (SET_ASIDE_CLIPS[1], (0.3, 0.4)),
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

/// Where a craft layer's weight goes next from `now` toward `want` over `dt`.
pub(crate) fn eased(now: f32, want: f32, dt: f32) -> f32 {
    if (want - now).abs() < 0.002 {
        return want;
    }
    now + (want - now) * (1.0 - (-dt / CRAFT_EASE).exp())
}

/// Ease each craft's layer toward its game param.
pub(crate) fn ease_crafts(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let dt = time.delta_for(local);
        for (param, weight, _) in CRAFT_LAYERS {
            let want = params.get(param).clamp(0.0, 1.0);
            let now = params.get(weight);
            if want != now {
                params.set(weight, eased(now, want, dt));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_craft_is_taken_up_within_a_second() {
        let mut v = 0.0;
        for _ in 0..60 {
            v = eased(v, 1.0, 1.0 / 60.0);
        }
        assert!(v > 0.9 && v < 1.0, "a second in: {v}");
        for _ in 0..300 {
            v = eased(v, 1.0, 1.0 / 60.0);
        }
        assert_eq!(v, 1.0);
    }
}
