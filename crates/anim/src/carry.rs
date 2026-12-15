//! Carrying a body over the shoulder ([`crate::build::humanoid`]'s carry clips): the
//! carrier's `lift_body`, `put_down_body` and `dump_body` triggers and its `carrying_body`
//! param. The body's own `lifted`, `put_down` and `dumped` triggers go to its graph.
//!
//! * The game stands the carrier at [`lift_from`](crate::build::humanoid::lift_from) of the
//!   lying body turned [`lift_turn`](crate::build::humanoid::lift_turn), fires `lift_body` on
//!   the carrier and `lifted` on the body together, moves the body's root onto the carrier's
//!   and sets `carrying_body` to 1 (the carrier's `lift_from` param, 0..2, names the lying
//!   state first, in [`LIES`](crate::build::humanoid::LIES) order); the body follows the carrier's root while carried.
//! * `put_down_body` with `put_down` (and `carrying_body` to 0): when the body's clip ends the
//!   game moves its root to [`put_down_root`](crate::build::humanoid::put_down_root). The same
//!   for `dump_body` with `dumped`.
//! * `carrying_body` (0..1) eases [`BODY_ON_SHOULDER`]: the carrying layer over the spine.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    BODY_ON_SHOULDER, CARRYING_BODY, DUMP_BODY, LIFT_BODY_CLIPS, LIFT_FROM, PUT_DOWN_BODY,
};
use crate::crafts::eased;

/// Play the carrier's lift, put-down and dump on the game's triggers.
pub(crate) fn play_carry(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &AnimationParams)>,
) {
    for t in triggers.read() {
        let Ok((mut animator, params)) = q.get_mut(t.entity) else {
            continue;
        };
        let from = (params.get(LIFT_FROM).round() as usize).min(2);
        let (clip, fade) = match t.name.as_str() {
            "lift_body" => (LIFT_BODY_CLIPS[from], (0.25, 0.3)),
            "put_down_body" => (PUT_DOWN_BODY, (0.2, 0.35)),
            "dump_body" => (DUMP_BODY, (0.15, 0.3)),
            _ => continue,
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, fade.0, fade.1);
        }
    }
}

/// Ease the carrying layer toward the game's `carrying_body`.
pub(crate) fn ease_carry(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let want = params.get(CARRYING_BODY).clamp(0.0, 1.0);
        let now = params.get(BODY_ON_SHOULDER);
        if want != now {
            let dt = time.delta_for(local);
            params.set(BODY_ON_SHOULDER, eased(now, want, dt));
        }
    }
}
