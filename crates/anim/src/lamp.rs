//! The lamplighter ([`crate::build::humanoid`]'s `lamp_pole` and `light_lamp`, and the
//! `light_lamp` and `snuff_lamp` triggers): the pole's carrying layer eases in with the game's
//! parameter, each trigger plays the reach up to the lantern, and reaching up held stands in
//! while the game's `light_lamp` is up with no reach playing.
//!
//! * **In hand.** The pole is in the right hand while `lamp_pole` is up or a reach plays;
//!   [`crate::tools`] draws it.
//! * **Its flame.** The game's `pole_flame` if it sets one; otherwise lit after `light_lamp`
//!   and out after `snuff_lamp`, lit until either comes (the round forgotten when the pole is
//!   put away).

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    CARRYING_POLE, HOLDING_POLE, LAMP_POLE, LIGHT_CLIP, LIGHT_LAMP, POLE_FLAME, POLE_LIT,
    SNUFF_CLIP, TEND_SECS, TENDING_LAMP,
};
use crate::merry::EASE;

/// What the lamplighting keeps between frames.
#[derive(Resource, Default)]
pub(crate) struct Lamplighting {
    /// A reach under way, and how long so far (s).
    reaching: HashMap<Entity, f32>,
    /// The round each lamplighter is on: lighting (true) or putting out.
    lighting: HashMap<Entity, bool>,
}

/// Play the reach up to the lantern on the game's triggers.
pub(crate) fn play_lamp(
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
    mut state: ResMut<Lamplighting>,
) {
    let dt = time.delta_secs();
    state.reaching.retain(|_, t| {
        *t += dt;
        *t < TEND_SECS
    });
    for t in triggers.read() {
        let lighting = match t.name.as_str() {
            "light_lamp" => true,
            "snuff_lamp" => false,
            _ => continue,
        };
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        state.reaching.insert(t.entity, 0.0);
        state.lighting.insert(t.entity, lighting);
        let clip = if lighting { LIGHT_CLIP } else { SNUFF_CLIP };
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, 0.25, 0.35);
        }
    }
}

/// Whether the pole's tip burns: the game's word if it gives one, else the round's.
pub fn pole_lit(params: &AnimationParams, lighting: Option<bool>) -> bool {
    match params.values.get(POLE_FLAME) {
        Some(&v) => v > 0.5,
        None => lighting.unwrap_or(true),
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

/// Ease the pole's layers toward the game's parameters and say whether it is in hand and lit.
pub(crate) fn ease_lamp(
    time: Res<Time>,
    mut q: Query<(Entity, &mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
    mut state: ResMut<Lamplighting>,
) {
    for (e, mut params, local) in &mut q {
        let dt = time.delta_for(local);
        let k = 1.0 - (-dt / EASE).exp();
        let pole = params.get(LAMP_POLE) > 0.5;
        let reaching = state.reaching.contains_key(&e);
        if !pole && !reaching {
            state.lighting.remove(&e);
        }
        ease(&mut params, CARRYING_POLE, if pole { 1.0 } else { 0.0 }, k);
        let held = params.get(LIGHT_LAMP) > 0.5 && !reaching;
        ease(&mut params, TENDING_LAMP, if held { 1.0 } else { 0.0 }, k);
        let in_hand = pole || reaching || held;
        set(&mut params, HOLDING_POLE, if in_hand { 1.0 } else { 0.0 });
        let lit = pole_lit(&params, state.lighting.get(&e).copied());
        set(&mut params, POLE_LIT, if lit { 1.0 } else { 0.0 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flame_follows_the_game_or_the_round() {
        let mut p = AnimationParams::default();
        assert!(pole_lit(&p, None));
        assert!(!pole_lit(&p, Some(false)));
        p.set(POLE_FLAME, 0.0);
        assert!(!pole_lit(&p, Some(true)));
        p.set(POLE_FLAME, 1.0);
        assert!(pole_lit(&p, Some(false)));
    }
}
