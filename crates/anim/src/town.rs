//! Wash day and the town crier ([`crate::build::humanoid`]'s `wash`, `laundry`, `bell` and
//! `read`, and the `beat`, `hang`, `take_in`, `unroll` and `roll_up` triggers): the layers
//! ease in and out, each trigger plays its overlay, and the module keeps what is in hand.
//!
//! * **The washing on the hip.** A `laundry` basket rides on the left hip under the arm. So
//!   does a `basket` carried by one who has been at the washing in the last
//!   [`WASHER_SECS`]: the market's basket hangs on the forearm.
//! * **The linen.** Between the hands from taking it up out of the basket until it is pegged
//!   on the line ([`HANG_LINEN`]), and from unpegging it until it drops in the basket
//!   ([`TAKE_IN_LINEN`]).
//! * **The proclamation.** Rolled in the crier's left fist while the bell rings, open between
//!   the hands from partway through `unroll` until partway through `roll_up` (or whenever
//!   `read` is up without an `unroll` seen).

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    BASKET, BEAT_CLIP, BELL, CARRYING_LAUNDRY, HANG_CLIP, HANG_LINEN, HOLDING_LINEN,
    HOLDING_SCROLL, LAUNDRY, READ, ROLL_UP_CLIP, ROLL_UP_SECS, SCROLL_CLOSES, SCROLL_OPEN,
    SCROLL_OPENS, TAKE_IN_CLIP, TAKE_IN_LINEN, TOWN, UNROLL_CLIP, UNROLL_SECS, WASH, WASHER,
    WASHING,
};
use crate::merry::EASE;

/// One who has washed, beaten, hung out or taken in within this long is a washer (s): a
/// basket they carry is the washing.
pub const WASHER_SECS: f32 = 900.0;

/// What the town keeps between frames.
#[derive(Resource, Default)]
pub(crate) struct Town {
    /// Linen being hung out (false) or taken in (true), and for how long so far (s).
    linen: HashMap<Entity, (bool, f32)>,
    /// The proclamation being unrolled (true) or rolled up (false), and since when (s).
    scroll: HashMap<Entity, (bool, f32)>,
    /// How long since each washer was last at the washing (s).
    washers: HashMap<Entity, f32>,
}

/// Whether a basket on `p` is the washing, carried on the hip.
pub fn laundry_basket(p: &AnimationParams) -> bool {
    p.get(LAUNDRY) > 0.5 || (p.get(BASKET) > 0.5 && p.get(WASHER) > 0.5)
}

/// Whether the proclamation is open, given the last unroll or roll up (`opening`, s since)
/// and whether the game says it is being read.
pub fn scroll_open(last: Option<(bool, f32)>, reading: bool) -> bool {
    match last {
        Some((true, t)) => t >= SCROLL_OPENS,
        Some((false, t)) => t < SCROLL_CLOSES,
        None => reading,
    }
}

/// Play the town's overlays on the game's triggers.
pub(crate) fn play_town(
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &AnimationParams)>,
    mut town: ResMut<Town>,
) {
    let dt = time.delta_secs();
    town.linen.retain(|_, (taking, t)| {
        *t += dt;
        *t < if *taking {
            TAKE_IN_LINEN.1
        } else {
            HANG_LINEN.1
        }
    });
    town.scroll.retain(|_, (_, t)| {
        *t += dt;
        *t < 600.0
    });
    town.washers.retain(|_, t| {
        *t += dt;
        *t < WASHER_SECS
    });
    for t in triggers.read() {
        let Ok((mut animator, params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        let (clip, fade) = match t.name.as_str() {
            // Beaten kneeling at the water (the overlay is keyed over a kneeling trunk).
            "beat" if params.get(WASHING) > 0.3 || params.get(WASH) > 0.5 => {
                town.washers.insert(t.entity, 0.0);
                (BEAT_CLIP, 0.15)
            }
            "hang" => {
                town.washers.insert(t.entity, 0.0);
                town.linen.insert(t.entity, (false, 0.0));
                (HANG_CLIP, 0.25)
            }
            // With wares out on a shop's board, `take_in` is the board's ([`crate::shop`]).
            "take_in" if !crate::shop::taking_in(params) => {
                town.washers.insert(t.entity, 0.0);
                town.linen.insert(t.entity, (true, 0.0));
                (TAKE_IN_CLIP, 0.25)
            }
            "unroll" => {
                town.scroll.insert(t.entity, (true, 0.0));
                (UNROLL_CLIP, 0.2)
            }
            "roll_up" => {
                town.scroll.insert(t.entity, (false, 0.0));
                (ROLL_UP_CLIP, 0.2)
            }
            _ => continue,
        };
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, fade, 0.3);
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

/// Ease the town's layers toward the game's parameters and say what is in hand.
pub(crate) fn ease_town(
    time: Res<Time>,
    mut q: Query<(Entity, &mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
    mut town: ResMut<Town>,
) {
    for (e, mut params, local) in &mut q {
        let dt = time.delta_for(local);
        let k = 1.0 - (-dt / EASE).exp();
        for (game, eased) in TOWN {
            let want = params.get(game).clamp(0.0, 1.0);
            ease(&mut params, eased, want, k);
        }
        if params.get(WASH) > 0.5 {
            town.washers.insert(e, 0.0);
        }
        flag(&mut params, WASHER, town.washers.contains_key(&e));
        let hip = if laundry_basket(&params) { 1.0 } else { 0.0 };
        ease(&mut params, CARRYING_LAUNDRY, hip, k);
        let linen = town.linen.get(&e).is_some_and(|&(taking, t)| {
            let (from, to) = if taking { TAKE_IN_LINEN } else { HANG_LINEN };
            (from..to).contains(&t)
        });
        flag(&mut params, HOLDING_LINEN, linen);
        // The proclamation: an unroll the game never followed with reading is let go.
        let reading = params.get(READ) > 0.5;
        if let Some(&(true, t)) = town.scroll.get(&e)
            && !reading
            && t > UNROLL_SECS + 3.0
        {
            town.scroll.remove(&e);
        }
        let last = town.scroll.get(&e).copied();
        let open = scroll_open(last, reading);
        let rolled = !open
            && (params.get(BELL) > 0.5
                || matches!(last, Some((true, _)))
                || matches!(last, Some((false, t)) if t < ROLL_UP_SECS + 0.4));
        flag(&mut params, SCROLL_OPEN, open);
        flag(&mut params, HOLDING_SCROLL, rolled);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_proclamation_opens_partway_through_the_unroll_and_closes_partway_through_rolling_up() {
        assert!(!scroll_open(Some((true, SCROLL_OPENS - 0.1)), true));
        assert!(scroll_open(Some((true, SCROLL_OPENS + 0.1)), true));
        assert!(scroll_open(Some((false, SCROLL_CLOSES - 0.1)), false));
        assert!(!scroll_open(Some((false, SCROLL_CLOSES + 0.1)), true));
        assert!(scroll_open(None, true) && !scroll_open(None, false));
    }

    #[test]
    fn only_a_washers_basket_goes_on_the_hip() {
        let mut p = AnimationParams::default();
        p.set(BASKET, 1.0);
        assert!(!laundry_basket(&p), "a shopper's basket stays on the arm");
        p.set(WASHER, 1.0);
        assert!(laundry_basket(&p));
        let mut p = AnimationParams::default();
        p.set(LAUNDRY, 1.0);
        assert!(laundry_basket(&p));
    }
}
