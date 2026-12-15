//! Traps and tinkering ([`crate::build::humanoid`]'s device, decoy, caught and caged clips):
//! the game's `set_device`, `take_device`, `wind_decoy`, `wrench` and `wrench_free` triggers
//! and its `caught_leg` and `caged` params.
//!
//! * `caught_leg` and `caged` (0..1) ease [`HELD_BY_LEG`] and [`IN_CAGE`]. The game keeps the
//!   body where the trap holds it, puts the jaws round [`CAUGHT_FOOT`] (or the body in the
//!   cage's middle facing its door), and plays `wrench` on each try at breaking free, or
//!   `wrench_free` (setting `caught_leg` to 0 with it) on the one that works.
//! * `set_device` and `take_device` play the trap's laying down and taking up: the trap is
//!   drawn in the fists ([`TRAP_IN_HAND`]) until `device_down`, and from `device_taken` until
//!   `device_stowed`. The game's own device lies at [`crate::build::humanoid::DEVICE_AT`].
//! * `wind_decoy` plays the decoy's winding: the walker is drawn in the hands
//!   ([`DECOY_IN_HAND`]) until `decoy_down`; the game's own stands there from then and walks
//!   off at `decoy_let_go`.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    CAGED, CAUGHT_LEG, DECOY_DOWN_AT, DEVICE_DOWN_AT, DEVICE_STOWED_AT, DEVICE_TAKEN_AT,
    HELD_BY_LEG, IN_CAGE, SET_DEVICE_CLIP, SET_DEVICE_SECS, TAKE_DEVICE_CLIP, TAKE_DEVICE_SECS,
    WIND_DECOY_CLIP, WIND_DECOY_SECS, WRENCH_CLIP, WRENCH_FREE_CLIP,
};
use crate::crafts::eased;

/// This module's: what is in the hands (0 or 1).
pub const TRAP_IN_HAND: &str = "trap_in_hand";
pub const DECOY_IN_HAND: &str = "decoy_in_hand";
/// How long a `set_device`, `take_device` or `wind_decoy` has run plus 1 (s; 0 when none
/// plays), this module's.
pub const SET_T: &str = "set_device_t";
pub const TAKE_T: &str = "take_device_t";
pub const WIND_T: &str = "wind_decoy_t";

/// Play the setting, taking, winding and wrenching on the game's triggers.
pub(crate) fn play_traps(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &mut AnimationParams)>,
) {
    for t in triggers.read() {
        let (clip, clock, fade) = match t.name.as_str() {
            "set_device" => (SET_DEVICE_CLIP, Some(SET_T), (0.25, 0.35)),
            "take_device" => (TAKE_DEVICE_CLIP, Some(TAKE_T), (0.25, 0.35)),
            "wind_decoy" => (WIND_DECOY_CLIP, Some(WIND_T), (0.25, 0.35)),
            "wrench" => (WRENCH_CLIP, None, (0.12, 0.25)),
            "wrench_free" => (WRENCH_FREE_CLIP, None, (0.12, 0.3)),
            _ => continue,
        };
        let Ok((mut animator, mut params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clock) = clock {
            params.set(clock, 1.0);
        }
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, fade.0, fade.1);
        }
    }
}

/// Ease the layers, run the clocks and say what is in the hands.
pub(crate) fn ease_traps(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    const PARAMS: [&str; 9] = [
        CAUGHT_LEG,
        CAGED,
        HELD_BY_LEG,
        IN_CAGE,
        SET_T,
        TAKE_T,
        WIND_T,
        TRAP_IN_HAND,
        DECOY_IN_HAND,
    ];
    for (mut params, local) in &mut q {
        if PARAMS.iter().all(|&p| params.get(p) == 0.0) {
            continue;
        }
        let dt = time.delta_for(local);
        for (want, weight) in [(CAUGHT_LEG, HELD_BY_LEG), (CAGED, IN_CAGE)] {
            let want = params.get(want).clamp(0.0, 1.0);
            let now = params.get(weight);
            if want != now {
                params.set(weight, eased(now, want, dt));
            }
        }
        for (clock, secs) in [
            (SET_T, SET_DEVICE_SECS),
            (TAKE_T, TAKE_DEVICE_SECS),
            (WIND_T, WIND_DECOY_SECS),
        ] {
            let v = params.get(clock);
            if v > 0.0 {
                let t = v - 1.0 + dt;
                params.set(clock, if t < secs { t + 1.0 } else { 0.0 });
            }
        }
        for (name, on) in in_hand(&params) {
            let v = if on { 1.0 } else { 0.0 };
            if params.get(name) != v {
                params.set(name, v);
            }
        }
    }
}

/// Whether the trap and the decoy are in the hands.
pub(crate) fn in_hand(params: &AnimationParams) -> [(&'static str, bool); 2] {
    let running = |clock: &str| {
        let v = params.get(clock);
        (v > 0.0).then_some(v - 1.0)
    };
    let set = running(SET_T).is_some_and(|t| t < DEVICE_DOWN_AT);
    let take = running(TAKE_T).is_some_and(|t| (DEVICE_TAKEN_AT..DEVICE_STOWED_AT).contains(&t));
    let wind = running(WIND_T).is_some_and(|t| t < DECOY_DOWN_AT);
    [(TRAP_IN_HAND, set || take), (DECOY_IN_HAND, wind)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trap_is_in_hand_until_it_is_down_and_from_taking_to_stowing() {
        let mut p = AnimationParams::default();
        assert!(in_hand(&p).iter().all(|(_, on)| !on));
        p.set(SET_T, 1.0);
        assert!(in_hand(&p)[0].1);
        p.set(SET_T, 1.0 + DEVICE_DOWN_AT + 0.01);
        assert!(!in_hand(&p)[0].1);
        p.set(SET_T, 0.0);
        p.set(TAKE_T, 1.0 + DEVICE_TAKEN_AT * 0.5);
        assert!(!in_hand(&p)[0].1);
        p.set(TAKE_T, 1.0 + (DEVICE_TAKEN_AT + DEVICE_STOWED_AT) * 0.5);
        assert!(in_hand(&p)[0].1);
        p.set(WIND_T, 1.0 + DECOY_DOWN_AT * 0.5);
        assert!(in_hand(&p)[1].1);
    }
}
