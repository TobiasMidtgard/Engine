//! Second looks and backing off ([`crate::build::humanoid`]'s wary clips): the `double_take`
//! trigger, played over the body, and the game's `placate` param eased into its layer.
//!
//! * `double_take` when something catches the eye a second time: the head snaps back to it
//!   (event `snapped` at [`SNAPPED_AT`](crate::build::humanoid::SNAPPED_AT)) and the body
//!   leans in on a half step, then settles where it stood. Face the thing first.
//! * `placate` 1 raises both hands open before the chest, palms out ("easy, easy"); move the
//!   root backward (up to [`BACK_AWAY_SPEED`](crate::build::humanoid::BACK_AWAY_SPEED)) to back
//!   away, or stand to talk someone down. 0 lowers them, eased either way.
//! * `menace` 1 leans in with the knife held out low ahead and the left hand out (draw the
//!   dagger with `dagger_drawn`); walk the root on at a stalk to come on.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{DOUBLE_TAKE, MENACE, MENACING, PLACATE, PLACATING};
use crate::crafts::eased;

/// Play the double take over the body.
pub(crate) fn play_wary(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        if t.name != DOUBLE_TAKE {
            continue;
        }
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(DOUBLE_TAKE) {
            animator.play_over(clip, 0.15, 0.3);
        }
    }
}

/// Ease the placating and menacing layers toward the game's `placate` and `menace`.
pub(crate) fn ease_wary(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        for (param, layer) in [(PLACATE, PLACATING), (MENACE, MENACING)] {
            let want = params.get(param).clamp(0.0, 1.0);
            let now = params.get(layer);
            if want != now {
                let dt = time.delta_for(local);
                params.set(layer, eased(now, want, dt));
            }
        }
    }
}
