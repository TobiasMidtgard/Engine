//! Work in caves and dungeons ([`crate::build::humanoid`]'s torch, mining, lock picking,
//! chest and lever clips): the game's `carry_torch`, `mine` and `pick_lock` params and its
//! `open_chest`, `pull_lever` and `pick_snap` triggers.
//!
//! * `carry_torch`, `mine` and `pick_lock` (0..1) ease [`CARRYING_TORCH`], [`MINING`] and
//!   [`PICKING_LOCK`]; the torch (lit, with its light), the miner's pick and the lock picks
//!   are drawn in the hands while each is on (the pick and the lock picks before the torch:
//!   the game puts the torch down, or in a sconce, for two-handed work).
//! * `open_chest` plays the chest clip: the game turns the lid by
//!   [`crate::build::humanoid::chest_lid`] of the clip's time (or opens it at the `lid_up`
//!   event), and the loot is drawn in the right hand from `loot_taken` to `loot_stowed`.
//! * `pull_lever` plays the lever clip: the game turns the lever by
//!   [`crate::build::humanoid::lever_angle`] of the clip's time, and lifts its gate on
//!   `lever_down`.
//! * `pick_snap` plays the broken pick's start and look over the lock kneel.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    CARRY_TORCH, CARRYING_TORCH, LOOT_STOWED_AT, LOOT_TAKEN_AT, MINE, MINING, OPEN_CHEST_CLIP,
    OPEN_CHEST_SECS, PICK_LOCK, PICK_SNAP_CLIP, PICKING_LOCK, PULL_LEVER_CLIP,
};
use crate::crafts::eased;

/// This module's: what is in the hands (0 or 1).
pub const TORCH_IN_HAND: &str = "torch_in_hand";
pub const MINE_PICK_IN_HAND: &str = "mine_pick_in_hand";
pub const LOCKPICKS_IN_HAND: &str = "lockpicks_in_hand";
pub const LOOT_IN_HAND: &str = "loot_in_hand";
/// How long an `open_chest` has run plus 1 (s; 0 when none is playing), this module's.
pub const CHEST_T: &str = "chest_t";

/// Play the chest, the lever and the broken pick on the game's triggers.
pub(crate) fn play_delve(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &mut AnimationParams)>,
) {
    for t in triggers.read() {
        let (clip, fade_in, fade_out) = match t.name.as_str() {
            "open_chest" => (OPEN_CHEST_CLIP, 0.3, 0.4),
            "pull_lever" => (PULL_LEVER_CLIP, 0.3, 0.4),
            "pick_snap" => (PICK_SNAP_CLIP, 0.12, 0.2),
            _ => continue,
        };
        let Ok((mut animator, mut params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if clip == OPEN_CHEST_CLIP {
            params.set(CHEST_T, 1.0);
        }
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, fade_in, fade_out);
        }
    }
}

/// Ease the layers, run the chest's clock and say what is in the hands.
pub(crate) fn ease_delve(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    const PARAMS: [&str; 11] = [
        CARRY_TORCH,
        MINE,
        PICK_LOCK,
        CARRYING_TORCH,
        MINING,
        PICKING_LOCK,
        CHEST_T,
        TORCH_IN_HAND,
        MINE_PICK_IN_HAND,
        LOCKPICKS_IN_HAND,
        LOOT_IN_HAND,
    ];
    for (mut params, local) in &mut q {
        if PARAMS.iter().all(|&p| params.get(p) == 0.0) {
            continue;
        }
        let dt = time.delta_for(local);
        for (want, weight) in [
            (CARRY_TORCH, CARRYING_TORCH),
            (MINE, MINING),
            (PICK_LOCK, PICKING_LOCK),
        ] {
            let want = params.get(want).clamp(0.0, 1.0);
            let now = params.get(weight);
            if want != now {
                params.set(weight, eased(now, want, dt));
            }
        }
        let v = params.get(CHEST_T);
        if v > 0.0 {
            let t = v - 1.0 + dt;
            params.set(CHEST_T, if t < OPEN_CHEST_SECS { t + 1.0 } else { 0.0 });
        }
        for (name, on) in in_hand(&params) {
            let v = if on { 1.0 } else { 0.0 };
            if params.get(name) != v {
                params.set(name, v);
            }
        }
    }
}

/// Whether the torch, the miner's pick, the lock picks and the loot are in the hands.
pub(crate) fn in_hand(params: &AnimationParams) -> [(&'static str, bool); 4] {
    let chest = params.get(CHEST_T) - 1.0;
    [
        (TORCH_IN_HAND, params.get(CARRYING_TORCH) > 0.5),
        (MINE_PICK_IN_HAND, params.get(MINING) > 0.3),
        (LOCKPICKS_IN_HAND, params.get(PICKING_LOCK) > 0.3),
        (
            LOOT_IN_HAND,
            (LOOT_TAKEN_AT..LOOT_STOWED_AT).contains(&chest),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loot_is_in_hand_between_taking_and_stowing() {
        let mut p = AnimationParams::default();
        assert!(in_hand(&p).iter().all(|(_, on)| !on));
        p.set(CHEST_T, 1.0 + (LOOT_TAKEN_AT + LOOT_STOWED_AT) * 0.5);
        p.set(MINING, 0.6);
        let h = in_hand(&p);
        assert!(h[3].1 && h[1].1 && !h[0].1 && !h[2].1);
        p.set(CHEST_T, 1.0 + LOOT_STOWED_AT + 0.1);
        assert!(!in_hand(&p)[3].1);
    }
}
