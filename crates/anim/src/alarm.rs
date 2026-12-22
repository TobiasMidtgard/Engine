//! Raising the alarm ([`crate::build::humanoid`]'s alarm clips): the game's `spot`,
//! `blow_horn`, `ring_alarm` and `wake_sleeper` triggers play over the body; `roused` and
//! `rouse` on a sleeper are graph states (they stop whatever plays over it), and the game's
//! `lantern` eases the lantern arm.
//!
//! * `spot` plays its `_torch` version while a torch is carried ([`CARRYING_TORCH`] up).
//! * While `blow_horn` holds the horn ([`HORN_SHOWN`]) [`HORN_IN_HAND`] is 1, and while
//!   `ring_alarm` plays [`BELL_ROPE_IN_HAND`] is 1: [`crate::tools`] draws the horn in the
//!   right fist and the bell's rope through both (and no lantern or torch meanwhile).
//! * `wake_sleeper` and `roused` go on the same frame, the waker standing at
//!   [`SLEEPER_FROM`] in the sleeper's frame turned [`SLEEPER_TURN`]; `roused` and `rouse`
//!   end with the sleeper standing [`ROUSED_TO`] from its bed spot turned [`ROUSED_TURN`]
//!   (the game moves its root there when the state ends, and sets `sleep` 0 with the trigger).

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    ALARM_TRIGGERS, CARRYING_TORCH, HAND_LANTERN, HORN_CLIP, HORN_SHOWN, LANTERN_HELD,
    RING_ALARM_CLIP, ROUSE, ROUSED, TORCH_SUFFIX,
};
pub use crate::build::humanoid::{ROUSED_TO, ROUSED_TURN, SLEEPER_FROM, SLEEPER_TURN};
use crate::crafts::eased;

/// This module's: the horn in the right fist (0 or 1).
pub const HORN_IN_HAND: &str = "horn_in_hand";
/// This module's: the bell's rope drawn through the fists (0 or 1).
pub const BELL_ROPE_IN_HAND: &str = "bell_rope_in_hand";

/// Play the alarm overlays on the game's triggers; clear a waking sleeper's.
pub(crate) fn play_alarm(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &AnimationParams)>,
) {
    for t in triggers.read() {
        let Ok((mut animator, params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if t.name == ROUSED || t.name == ROUSE {
            animator.stop_overlay(0.1);
            continue;
        }
        let Some(&(_, clip, has_torch)) = ALARM_TRIGGERS.iter().find(|x| x.0 == t.name) else {
            continue;
        };
        let name = if has_torch && params.get(CARRYING_TORCH) > 0.5 {
            format!("{clip}{TORCH_SUFFIX}")
        } else {
            clip.to_string()
        };
        if let Some(clip) = library.clip(&name) {
            animator.play_over(clip, 0.2, 0.35);
        }
    }
}

/// Say whether the horn and the bell's rope are in hand, from what plays over the body.
pub(crate) fn show_alarm(mut q: Query<(&Animator, &mut AnimationParams)>) {
    for (animator, mut params) in &mut q {
        let (horn, rope) = match animator.overlay() {
            Some(o) if o.clip.name == HORN_CLIP => {
                (HORN_SHOWN.0 <= o.time && o.time < HORN_SHOWN.1, false)
            }
            Some(o) if o.clip.name == RING_ALARM_CLIP => (false, o.time < o.clip.duration - 0.3),
            _ => (false, false),
        };
        for (name, on) in [(HORN_IN_HAND, horn), (BELL_ROPE_IN_HAND, rope)] {
            let v = if on { 1.0 } else { 0.0 };
            if params.get(name) != v {
                params.set(name, v);
            }
        }
    }
}

/// Ease the lantern arm toward the game's `lantern`.
pub(crate) fn ease_lantern(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let want = params.get(HAND_LANTERN).clamp(0.0, 1.0);
        let now = params.get(LANTERN_HELD);
        if want != now {
            let dt = time.delta_for(local);
            params.set(LANTERN_HELD, eased(now, want, dt));
        }
    }
}
