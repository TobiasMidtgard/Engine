//! Riding a horse ([`crate::build::humanoid`]'s seats, mount and whistle): the game's `ride`
//! eases [`RIDING`] in and out, and its `mount`, `dismount` and `whistle` triggers play over
//! whatever the rider is doing. The game places the rider (see
//! [`crate::build::humanoid::RIDE_HIPS`]); `ride_gait` and `ride_turn` are read by the graph.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{DISMOUNT_CLIP, MOUNT_CLIP, RIDE, RIDING, WHISTLE_CLIP};

/// How fast the seat comes in and goes (s): quick, as the mount and dismount hand over to it.
const RIDE_EASE: f32 = 0.12;

/// Play the mount, the dismount and the whistle on the game's triggers.
pub(crate) fn play_ride(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        let (clip, fade) = match t.name.as_str() {
            // The game puts the rider's root on the seat as the mount starts and back on
            // the ground as the dismount ends: no fade across either jump.
            "mount" => (MOUNT_CLIP, (0.0, 0.12)),
            "dismount" => (DISMOUNT_CLIP, (0.12, 0.0)),
            "whistle" => (WHISTLE_CLIP, (0.2, 0.3)),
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

/// Where the seat's weight goes next from `now` toward `want` over `dt`.
pub(crate) fn eased(now: f32, want: f32, dt: f32) -> f32 {
    if (want - now).abs() < 0.002 {
        return want;
    }
    now + (want - now) * (1.0 - (-dt / RIDE_EASE).exp())
}

/// Ease the riding layer toward the game's `ride`.
pub(crate) fn ease_ride(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let want = params.get(RIDE).clamp(0.0, 1.0);
        let now = params.get(RIDING);
        if want == now {
            continue;
        }
        let next = eased(now, want, time.delta_for(local));
        params.set(RIDING, next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seat_comes_in_quickly_and_settles() {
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
