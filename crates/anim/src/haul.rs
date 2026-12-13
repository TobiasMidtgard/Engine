//! Hauling goods ([`crate::build::humanoid`]'s `carry_load` with `carry_crate`, `carry_sack`
//! or `carry_barrel`, and the `lift_load` and `set_down_load` triggers): the carrying layer of
//! the kind eases in and out, each trigger plays the kind's overlay, and the module says when
//! the load is in the hands.
//!
//! * **The kind.** Whichever kind's parameter is up when the trigger comes (a crate if none
//!   is yet), kept through the lift or the setting down.
//! * **In hand.** While the kind's parameter is up, except early in a lift (before
//!   [`LOAD_GRIPPED`], the load still on the ground or the pile) and late in setting it down
//!   (after [`LOAD_RELEASED`], on the ground again). [`crate::tools`] draws it in the hands.

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    CARRY_KINDS, CARRYING_LOADS, HOLDING_LOAD, LIFT_LOAD_CLIPS, LIFT_LOAD_SECS, LOAD_GRIPPED,
    LOAD_KIND, LOAD_RELEASED, Load, SET_DOWN_LOAD_CLIPS, SET_DOWN_LOAD_SECS,
};
use crate::merry::EASE;

/// What the hauling keeps between frames.
#[derive(Resource, Default)]
pub(crate) struct Hauling {
    /// A lift (true) or a setting down (false) under way: the kind and how long so far (s).
    moving: HashMap<Entity, (bool, Load, f32)>,
}

/// The kind of load the game says `p` carries, if any.
pub fn carried(p: &AnimationParams) -> Option<Load> {
    CARRY_KINDS
        .iter()
        .position(|k| p.get(k) > 0.5)
        .map(Load::from_index)
}

/// Whether the load is in the hands: the game's kind up, and not before the grip in a lift
/// nor after letting go in a setting down (`moving`: lifting or not, and for how long).
pub fn in_hand(kind_up: bool, moving: Option<(bool, f32)>) -> bool {
    match moving {
        Some((true, t)) => kind_up && t >= LOAD_GRIPPED,
        Some((false, t)) => t < LOAD_RELEASED,
        None => kind_up,
    }
}

/// Play the hauling overlays on the game's triggers.
pub(crate) fn play_haul(
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &AnimationParams)>,
    mut hauling: ResMut<Hauling>,
) {
    let dt = time.delta_secs();
    hauling.moving.retain(|_, (lifting, _, t)| {
        *t += dt;
        *t < if *lifting {
            LIFT_LOAD_SECS
        } else {
            SET_DOWN_LOAD_SECS
        }
    });
    for t in triggers.read() {
        let lifting = match t.name.as_str() {
            "lift_load" => true,
            "set_down_load" => false,
            _ => continue,
        };
        let Ok((mut animator, params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        let kind = carried(params)
            .or_else(|| {
                // Setting down what was being carried a moment ago.
                (params.get(HOLDING_LOAD) > 0.5)
                    .then(|| Load::from_index(params.get(LOAD_KIND).round() as usize))
            })
            .unwrap_or(Load::Crate);
        hauling.moving.insert(t.entity, (lifting, kind, 0.0));
        let clip = if lifting {
            LIFT_LOAD_CLIPS[kind.index()]
        } else {
            SET_DOWN_LOAD_CLIPS[kind.index()]
        };
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, 0.25, 0.3);
        }
    }
}

fn ease(params: &mut Mut<AnimationParams>, name: &str, want: f32, k: f32) {
    let now = params.get(name);
    if want == now {
        return;
    }
    let next = if (want - now).abs() < 0.002 {
        want
    } else {
        now + (want - now) * k
    };
    params.set(name, next);
}

fn set(params: &mut Mut<AnimationParams>, name: &str, v: f32) {
    if params.get(name) != v {
        params.set(name, v);
    }
}

/// Ease the carrying layers toward the game's parameters and say what is in hand.
pub(crate) fn ease_haul(
    time: Res<Time>,
    mut q: Query<(Entity, &mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
    hauling: Res<Hauling>,
) {
    for (e, mut params, local) in &mut q {
        let dt = time.delta_for(local);
        let k = 1.0 - (-dt / EASE).exp();
        let game = carried(&params);
        let moving = hauling.moving.get(&e).copied();
        for l in Load::ALL {
            let want = if game == Some(l) { 1.0 } else { 0.0 };
            ease(&mut params, CARRYING_LOADS[l.index()], want, k);
        }
        let kind = moving.map(|m| m.1).or(game);
        let held = in_hand(game.is_some(), moving.map(|(lifting, _, t)| (lifting, t)));
        set(&mut params, HOLDING_LOAD, if held { 1.0 } else { 0.0 });
        if let Some(kind) = kind {
            set(&mut params, LOAD_KIND, kind.index() as f32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_load_is_in_hand_from_the_grip_until_it_is_let_go() {
        assert!(!in_hand(true, Some((true, LOAD_GRIPPED - 0.1))));
        assert!(in_hand(true, Some((true, LOAD_GRIPPED + 0.1))));
        assert!(in_hand(false, Some((false, LOAD_RELEASED - 0.1))));
        assert!(!in_hand(true, Some((false, LOAD_RELEASED + 0.1))));
        assert!(in_hand(true, None) && !in_hand(false, None));
        let mut p = AnimationParams::default();
        p.set(crate::build::humanoid::CARRY_LOAD, 1.0);
        p.set("carry_sack", 1.0);
        assert_eq!(carried(&p), Some(Load::Sack));
    }
}
