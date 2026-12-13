//! The farming year and fetching water ([`crate::build::humanoid`]'s `sow`, `reap`, `bind`,
//! `draw`, `dip` and `carry_water`, the chores' `hoe`, and the `bind` and `set_down_pails`
//! triggers): the layers ease in and out, each trigger plays its overlay, and the module keeps
//! what is in hand.
//!
//! * **The step on.** The game drops `reap`, `bind` and `hoe` for the short step between
//!   bouts. The legs walk it, but a reaper or binder stays stooped over the corn and keeps the
//!   sickle, and a hoer keeps the hoe, while the work was up within [`HELD_SECS`].
//! * **The sheaf.** Between the hands from gathering it up until it is laid down
//!   ([`BIND_SHEAF`]).
//! * **The pails.** In the hands while dipping, carrying the water, and setting them down
//!   until they are let go ([`PAILS_LET_GO`]); full except while dipping.

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    BIND, BIND_CLIP, BIND_HELD, BIND_SHEAF, CARRY_WATER, DIP, DIPPING, FIELDS, FIELDS_QUICK, HOE,
    HOE_HELD, HOLDING_PAILS, HOLDING_SHEAF, PAILS_FULL, PAILS_LET_GO, REAP, REAP_HELD,
    SET_DOWN_PAILS_CLIP, STOOPED_STEP,
};
use crate::merry::EASE;

/// The work counts as still in hand this long after the game last had it up (s): longer than
/// the step on.
pub const HELD_SECS: f32 = 1.2;
/// The reaping and binding layers ease this quickly (s), so the legs take the step promptly.
pub const QUICK_EASE: f32 = 0.12;

/// What the fields keep between frames.
#[derive(Resource, Default)]
pub(crate) struct Fields {
    /// How long since each was last reaping, binding, hoeing (s; absent: not lately).
    held: HashMap<Entity, [Option<f32>; 3]>,
    /// How long since a sheaf was begun (s).
    sheaf: HashMap<Entity, f32>,
    /// How long since the pails were begun to be set down (s).
    pails_down: HashMap<Entity, f32>,
}

/// Whether the work is still in hand, `since` seconds after the game last had it up.
pub fn still_held(since: Option<f32>) -> bool {
    since.is_some_and(|t| t < HELD_SECS)
}

/// Play the fields' overlays on the game's triggers.
pub(crate) fn play_fields(
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
    mut fields: ResMut<Fields>,
) {
    let dt = time.delta_secs();
    fields.sheaf.retain(|_, t| {
        *t += dt;
        *t < BIND_SHEAF.1
    });
    fields.pails_down.retain(|_, t| {
        *t += dt;
        *t < PAILS_LET_GO
    });
    for t in triggers.read() {
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        let clip = match t.name.as_str() {
            "bind" => {
                fields.sheaf.insert(t.entity, 0.0);
                BIND_CLIP
            }
            "set_down_pails" => {
                fields.pails_down.insert(t.entity, 0.0);
                SET_DOWN_PAILS_CLIP
            }
            _ => continue,
        };
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, 0.25, 0.35);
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

fn flag(params: &mut Mut<AnimationParams>, name: &str, on: bool) {
    let want = if on { 1.0 } else { 0.0 };
    if params.get(name) != want {
        params.set(name, want);
    }
}

/// Ease the fields' layers toward the game's parameters and say what is in hand.
pub(crate) fn ease_fields(
    time: Res<Time>,
    mut q: Query<(Entity, &mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
    mut fields: ResMut<Fields>,
) {
    let dt_all = time.delta_secs();
    fields.held.retain(|_, held| {
        for t in held.iter_mut() {
            *t = t.map(|t| t + dt_all).filter(|&t| t < HELD_SECS);
        }
        held.iter().any(Option::is_some)
    });
    for (e, mut params, local) in &mut q {
        let dt = time.delta_for(local);
        let k = 1.0 - (-dt / EASE).exp();
        let quick = 1.0 - (-dt / QUICK_EASE).exp();
        for (game, eased) in FIELDS {
            let want = params.get(game).clamp(0.0, 1.0);
            ease(&mut params, eased, want, k);
        }
        for (game, eased) in FIELDS_QUICK {
            let want = params.get(game).clamp(0.0, 1.0);
            ease(&mut params, eased, want, quick);
        }
        let up = [REAP, BIND, HOE].map(|p| params.get(p) > 0.5);
        if up.iter().any(|&u| u) {
            let held = fields.held.entry(e).or_default();
            for (h, u) in held.iter_mut().zip(up) {
                if u {
                    *h = Some(0.0);
                }
            }
        }
        let held = fields.held.get(&e).copied().unwrap_or_default();
        let [reap, bind, hoe] = held.map(still_held);
        flag(&mut params, REAP_HELD, reap);
        flag(&mut params, BIND_HELD, bind);
        flag(&mut params, HOE_HELD, hoe);
        let stepping = (reap || bind) && !up[0] && !up[1];
        ease(
            &mut params,
            STOOPED_STEP,
            if stepping { 1.0 } else { 0.0 },
            quick,
        );
        let sheaf = fields
            .sheaf
            .get(&e)
            .is_some_and(|&t| (BIND_SHEAF.0..BIND_SHEAF.1).contains(&t));
        flag(&mut params, HOLDING_SHEAF, sheaf);
        let setting_down = fields.pails_down.contains_key(&e);
        let carrying = params.get(CARRY_WATER) > 0.5;
        let dipping = params.get(DIP) > 0.5 || params.get(DIPPING) > 0.5;
        flag(
            &mut params,
            HOLDING_PAILS,
            carrying || setting_down || dipping,
        );
        flag(&mut params, PAILS_FULL, carrying || setting_down);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_work_stays_in_hand_through_the_step_on() {
        assert!(still_held(Some(0.0)));
        assert!(still_held(Some(0.8)), "the 0.8 s step");
        assert!(!still_held(Some(HELD_SECS + 0.1)));
        assert!(!still_held(None));
    }
}
