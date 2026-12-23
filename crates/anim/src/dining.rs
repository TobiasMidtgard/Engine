//! A meal at a table ([`crate::build::humanoid`]'s dining clips): the forearms laid on the
//! table while the game's `at_table` is up on someone seated, eating, drinking and a toast
//! across the table played over the seat on the game's triggers, and the spoon and tankard
//! put in the right hand while they are held.
//!
//! * Raise [`AT_TABLE`](crate::build::humanoid::AT_TABLE) with `sit`;
//!   [`DINING`](crate::build::humanoid::DINING) follows it, eased.
//! * Fire `eat`, `drink_seated` or `toast_seated`. [`SPOON_IN_HAND`] and [`TANKARD_IN_HAND`]
//!   are 1 while the spoon or the tankard is in the hand (draw the table's tankard only while
//!   [`TANKARD_IN_HAND`] is 0).

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    AT_TABLE, DINING, DRINK_SEATED, DRINK_SET_DOWN_AT, EAT, MEALS, SPOON_LAID_AT, SPOON_TAKEN_AT,
    TANKARD_TAKEN_AT, TOAST_SEATED, TOAST_SET_DOWN_AT,
};
use crate::crafts::eased;

/// 1 while a spoon or a tankard is in the right hand (this module's).
pub const SPOON_IN_HAND: &str = "spoon_in_hand";
pub const TANKARD_IN_HAND: &str = "tankard_in_hand";

/// Play the meals over the seated body on the game's triggers.
pub(crate) fn play_meals(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        let name = t.name.as_str();
        if !MEALS.contains(&name) {
            continue;
        }
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(name) {
            animator.play_over(clip, 0.3, 0.35);
        }
    }
}

/// Ease the forearms onto the table, and put the spoon or the tankard in the hand while a
/// meal's clip holds it.
pub(crate) fn dine(
    time: Res<Time>,
    mut q: Query<(&Animator, &mut AnimationParams, Option<&LocalTimeScale>)>,
) {
    for (animator, mut params, local) in &mut q {
        let want = params.get(AT_TABLE).clamp(0.0, 1.0);
        let now = params.get(DINING);
        if want != now {
            let dt = time.delta_for(local);
            params.set(DINING, eased(now, want, dt));
        }
        let (mut spoon, mut tankard) = (0.0, 0.0);
        if let Some(o) = animator.overlay() {
            let t = o.time;
            if o.clip.name == EAT && (SPOON_TAKEN_AT..SPOON_LAID_AT).contains(&t) {
                spoon = 1.0;
            }
            let down = match o.clip.name.as_str() {
                DRINK_SEATED => DRINK_SET_DOWN_AT,
                TOAST_SEATED => TOAST_SET_DOWN_AT,
                _ => 0.0,
            };
            if (TANKARD_TAKEN_AT..down).contains(&t) {
                tankard = 1.0;
            }
        }
        for (p, v) in [(SPOON_IN_HAND, spoon), (TANKARD_IN_HAND, tankard)] {
            if params.get(p) != v {
                params.set(p, v);
            }
        }
    }
}
