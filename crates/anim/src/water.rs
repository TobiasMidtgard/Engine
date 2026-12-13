//! By the water ([`crate::build::humanoid`]'s `fish`, `sit_edge`, `skip`, `row`, `haul` and
//! `in_boat`, and the `reel` and `throw` triggers): the layers ease in and out, fishing splits
//! into standing at the bank and seated in a boat, a bite is reeled in over the rod, and a
//! child skipping stones throws one, empty-handed until it stoops for the next.

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    FISH, FISHING_SEATED, FISHING_STANDING, HAUL, HAULING, HOLDING_STONE, IN_BOAT, REEL_CLIP, ROW,
    ROWING, SIT_EDGE, SITTING, SITTING_EDGE, SKIP, SKIP_PICKED, SKIP_RELEASE, SKIP_THROW_CLIP,
    SKIPPING,
};
use crate::merry::EASE;

/// What each eased layer wants (0 or 1) from the game's parameters: fishing standing at the
/// bank or seated in a boat, sitting in a boat doing nothing else, rowing (seated too),
/// sitting on the bank's edge, skipping stones, hauling a ferry.
pub fn water_targets(p: &AnimationParams) -> [(&'static str, f32); 7] {
    let on = |name: &str| p.get(name) > 0.5;
    let b = |x: bool| if x { 1.0 } else { 0.0 };
    let (fish, boat, row) = (on(FISH), on(IN_BOAT), on(ROW));
    [
        (FISHING_STANDING, b(fish && !boat && !row)),
        (FISHING_SEATED, b(fish && boat && !row)),
        (SITTING, b(boat && !fish && !row)),
        (ROWING, b(row)),
        (SITTING_EDGE, b(on(SIT_EDGE) && !fish && !row)),
        (SKIPPING, b(on(SKIP))),
        (HAULING, b(on(HAUL) && !row)),
    ]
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

/// Ease the waterside layers toward the game's parameters, and keep a stone in a skipper's
/// hand except between a throw's release and stooping for the next.
pub(crate) fn ease_water(
    time: Res<Time>,
    mut q: Query<(Entity, &mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
    throwing: Res<Throws>,
) {
    for (e, mut params, local) in &mut q {
        let dt = time.delta_for(local);
        let k = 1.0 - (-dt / EASE).exp();
        for (eased, want) in water_targets(&params) {
            ease(&mut params, eased, want, k);
        }
        let empty = throwing
            .0
            .get(&e)
            .is_some_and(|t| (SKIP_RELEASE..SKIP_PICKED).contains(t));
        let stone = params.get(SKIP) > 0.5 && !empty;
        let want = if stone { 1.0 } else { 0.0 };
        if params.get(HOLDING_STONE) != want {
            params.set(HOLDING_STONE, want);
        }
    }
}

/// How far each skipper is through its throw, s.
#[derive(Resource, Default)]
pub(crate) struct Throws(HashMap<Entity, f32>);

/// Reel in a bite over anyone fishing, on `reel`, and throw a stone for anyone skipping, on
/// `throw` (the game's triggers).
pub(crate) fn play_water(
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &AnimationParams)>,
    mut throws: ResMut<Throws>,
) {
    let dt = time.delta_secs();
    throws.0.retain(|_, t| {
        *t += dt;
        *t < SKIP_PICKED
    });
    for t in triggers.read() {
        let Ok((mut animator, params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        let (clip, fade_in, fade_out) = match t.name.as_str() {
            "reel" if params.get(FISH) > 0.5 => (REEL_CLIP, 0.15, 0.4),
            "throw" if params.get(SKIP) > 0.5 => {
                throws.0.insert(t.entity, 0.0);
                (SKIP_THROW_CLIP, 0.12, 0.3)
            }
            _ => continue,
        };
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, fade_in, fade_out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want(p: &AnimationParams, name: &str) -> f32 {
        water_targets(p).iter().find(|(n, _)| *n == name).unwrap().1
    }

    #[test]
    fn fishing_stands_at_the_bank_and_sits_in_a_boat() {
        let mut p = AnimationParams::default();
        p.set(FISH, 1.0);
        assert_eq!(want(&p, FISHING_STANDING), 1.0);
        assert_eq!(want(&p, FISHING_SEATED), 0.0);
        p.set(IN_BOAT, 1.0);
        assert_eq!(want(&p, FISHING_STANDING), 0.0);
        assert_eq!(want(&p, FISHING_SEATED), 1.0);
        assert_eq!(want(&p, SITTING), 0.0);
        p.set(FISH, 0.0);
        assert_eq!(want(&p, SITTING), 1.0);
        p.set(ROW, 1.0);
        assert_eq!(want(&p, SITTING), 0.0);
        assert_eq!(want(&p, ROWING), 1.0);
    }
}
