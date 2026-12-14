//! Market day and the stocks ([`crate::build::humanoid`]'s `basket`, `stocks` and `jeer`, and
//! the `pay`, `hand_over`, `lock`, `unlock`, `give`, `drink` and `throw` triggers, and a dog's
//! people's `toss_scrap` and `pat_dog`): the layers ease in and out, and each trigger plays its
//! overlay, with what it holds in hand while it does (the ware handed over, the pelt until it
//! is thrown, the cup of water, the scrap until it is tossed).

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    CARRY, CARRYING_BASKET, GIVE_CLIP, GIVE_SECS, GIVING_WATER, HAND, HAND_OVER_CLIP, HOLDING_PELT,
    HOLDING_SCRAP, HOLDING_WARE, IN_STOCKS, JEER, LOCK_CLIP, LOWER_ARM, MARKET, PAT_DOG_CLIP,
    PAY_CLIP, PELT_CLIP, PELT_RELEASE, SCRAP_HELD, SKIP, STOCKS, STOCKS_DRINK_CLIP,
    TOSS_SCRAP_CLIP, UNLOCK_CLIP, UPPER_ARM, WARE_HELD,
};
use crate::ik::{Limb, rest_hinge, two_bone_live};
use crate::merry::EASE;

/// Something in hand for a while after a trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    Ware,
    Pelt,
    Water,
    Scrap,
}

impl Held {
    /// When it is in hand, s after its trigger, and the parameter that says so.
    fn span(self) -> (f32, f32, &'static str) {
        match self {
            Held::Ware => (WARE_HELD.0, WARE_HELD.1, HOLDING_WARE),
            Held::Pelt => (0.0, PELT_RELEASE, HOLDING_PELT),
            Held::Water => (0.0, GIVE_SECS - 0.2, GIVING_WATER),
            Held::Scrap => (SCRAP_HELD.0, SCRAP_HELD.1, HOLDING_SCRAP),
        }
    }
}

/// What each person has in hand and since when (s).
#[derive(Resource, Default)]
pub(crate) struct InHand(HashMap<Entity, (Held, f32)>);

/// Whether a `throw` is a pelt at the stocks: from one jeering there, not a bucket thrown at
/// a fire, nor a stone skipped (an empty-handed throw otherwise casts grain,
/// [`crate::rites`]).
pub fn throws_a_pelt(p: &AnimationParams) -> bool {
    p.get(JEER) > 0.5 && p.get(CARRY) < 0.05 && p.get(SKIP) < 0.5
}

/// Play the market's and the stocks' overlays on the game's triggers.
pub(crate) fn play_market(
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &AnimationParams)>,
    mut in_hand: ResMut<InHand>,
) {
    let dt = time.delta_secs();
    in_hand.0.retain(|_, (held, t)| {
        *t += dt;
        *t < held.span().1
    });
    for t in triggers.read() {
        let Ok((mut animator, params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        let (clip, held) = match t.name.as_str() {
            "pay" => (PAY_CLIP, None),
            "hand_over" => (HAND_OVER_CLIP, Some(Held::Ware)),
            "lock" => (LOCK_CLIP, None),
            "unlock" => (UNLOCK_CLIP, None),
            "give" => (GIVE_CLIP, Some(Held::Water)),
            "drink" if params.get(STOCKS) > 0.5 => (STOCKS_DRINK_CLIP, None),
            "throw" if throws_a_pelt(params) => (PELT_CLIP, Some(Held::Pelt)),
            "toss_scrap" => (TOSS_SCRAP_CLIP, Some(Held::Scrap)),
            "pat_dog" => (PAT_DOG_CLIP, None),
            _ => continue,
        };
        if let Some(h) = held {
            in_hand.0.insert(t.entity, (h, 0.0));
        }
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, 0.15, 0.3);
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

/// Ease the market's layers toward the game's parameters, and say what is in hand.
pub(crate) fn ease_market(
    time: Res<Time>,
    mut q: Query<(Entity, &mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
    in_hand: Res<InHand>,
) {
    for (e, mut params, local) in &mut q {
        let dt = time.delta_for(local);
        let k = 1.0 - (-dt / EASE).exp();
        for (game, eased) in MARKET {
            // The washing goes on the hip ([`crate::town`]), not over the forearm.
            let want = if eased == CARRYING_BASKET && crate::town::laundry_basket(&params) {
                0.0
            } else {
                params.get(game).clamp(0.0, 1.0)
            };
            ease(&mut params, eased, want, k);
        }
        let now = in_hand.0.get(&e).copied();
        for held in [Held::Ware, Held::Pelt, Held::Water, Held::Scrap] {
            let (from, to, name) = held.span();
            let on = now.is_some_and(|(h, t)| h == held && (from..to).contains(&t));
            let want = if on { 1.0 } else { 0.0 };
            if params.get(name) != want {
                params.set(name, want);
            }
        }
    }
}

/// Where a hand goes through the stocks beside the neck, as a share of the shoulders' span:
/// out to the side, down, ahead.
const HOLE: Vec3 = Vec3::new(0.7, -0.05, -0.17);

/// Keep the hands of anyone in the stocks through the holes beside their own neck, whatever
/// their build (the clip's hands are placed for a body of standard size).
pub(crate) fn stocks_hands(mut q: Query<(&mut Animator, &AnimationParams)>) {
    for (mut animator, params) in &mut q {
        let w = params.get(IN_STOCKS);
        if w <= 0.01 || !animator.posed() {
            continue;
        }
        let s = animator.skeleton.clone();
        let bones = |side: usize| {
            Some([
                s.index_of(UPPER_ARM[side])?,
                s.index_of(LOWER_ARM[side])?,
                s.index_of(HAND[side])?,
            ])
        };
        let (Some(arms), Some(neck)) = (bones(0).zip(bones(1)), s.index_of("neck")) else {
            continue;
        };
        animator.refresh_model();
        let span = (animator.model[arms.0[0]].t - animator.model[arms.1[0]].t).length();
        let neck = animator.model[neck].t;
        let mut edit = animator.edit();
        for (side, [u, l, h]) in [arms.0, arms.1].into_iter().enumerate() {
            let sign = [-1.0, 1.0][side];
            let goal = neck + Vec3::new(HOLE.x * sign, HOLE.y, HOLE.z) * span;
            let limb = Limb {
                weight: w,
                hinge: rest_hinge(&s, u, l, Vec3::Z),
                ..Limb::animated(Vec3::new(0.8 * sign, -0.4, 0.5))
            };
            two_bone_live(&mut edit, u, l, h, goal, limb);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_empty_handed_throw_from_the_crowd_is_a_pelt() {
        let mut p = AnimationParams::default();
        assert!(!throws_a_pelt(&p), "not jeering");
        p.set(JEER, 1.0);
        assert!(throws_a_pelt(&p));
        p.set(CARRY, 1.0);
        assert!(!throws_a_pelt(&p));
        let mut p = AnimationParams::default();
        p.set(JEER, 1.0);
        p.set(SKIP, 1.0);
        assert!(!throws_a_pelt(&p));
    }
}
