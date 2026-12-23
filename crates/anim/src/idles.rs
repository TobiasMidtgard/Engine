//! Idle fidgets ([`crate::build::humanoid`]'s idle clips): someone standing about with the
//! game's `fidget` up looks around, rolls their shoulders, rubs their hands, shades their eyes,
//! brushes off a sleeve or yawns now and then, a different one each time, at their own
//! pace, so a crowd doesn't stand like statues.
//!
//! * Raise [`FIDGET`] (0 or 1) on ambient people. A fidget starts only while the person is
//!   standing (`move` state, `speed` under [`STILL_SPEED`]) and nothing else plays over them;
//!   the next comes [`FIDGET_EVERY`] seconds later, give or take.
//! * Or fire any of [`FIDGETS`](crate::build::humanoid::FIDGETS) to play one now.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::FIDGETS;

/// The game's: fidget now and then while standing about (0 or 1).
pub const FIDGET: &str = "fidget";
/// Seconds until the next fidget, and how many have been played (this module's).
pub const FIDGET_CLOCK: &str = "fidget_clock";
pub const FIDGET_COUNT: &str = "fidget_count";
/// Which of [`FIDGETS`] played last (this module's).
pub const FIDGET_LAST: &str = "fidget_last";
/// How long between fidgets (s): from the first to the second.
pub const FIDGET_EVERY: (f32, f32) = (5.0, 13.0);
/// Slower than this (m/s) counts as standing still.
pub const STILL_SPEED: f32 = 0.2;

/// A number in 0..1 from an entity and a count, the same each run.
fn hashed(e: Entity, n: u32) -> f32 {
    let mut x = (e.to_bits() as u32) ^ n.wrapping_mul(0x9e37_79b9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x & 0xff_ffff) as f32 / 16_777_216.0
}

fn play(animator: &mut Animator, library: &AnimationLibrary, name: &str) {
    if let Some(clip) = library.clip(name) {
        animator.play_over(clip, 0.4, 0.5);
    }
}

/// Play a fidget on the game's trigger.
pub(crate) fn play_fidgets(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        let name = t.name.as_str();
        if !FIDGETS.contains(&name) {
            continue;
        }
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        play(&mut animator, &library, name);
    }
}

/// Count down to each standing person's next fidget and play it, never the same one twice
/// running.
pub(crate) fn fidget(
    time: Res<Time>,
    library: Res<AnimationLibrary>,
    mut q: Query<(
        Entity,
        &mut Animator,
        &mut AnimationParams,
        Option<&LocalTimeScale>,
    )>,
) {
    for (e, mut animator, mut params, local) in &mut q {
        if params.get(FIDGET) < 0.5 {
            continue;
        }
        let n = params.get(FIDGET_COUNT) as u32;
        let mut clock = params.get(FIDGET_CLOCK);
        if n == 0 && clock == 0.0 {
            // A first wait of its own, so a crowd doesn't fidget in step.
            clock = 1.0 + hashed(e, 7919) * (FIDGET_EVERY.1 - 1.0);
        }
        let standing = animator.graph().is_some_and(|g| g.in_state("move"))
            && params.get("speed").abs() < STILL_SPEED
            && animator.overlay().is_none()
            && animator.skeleton.index_of("upper_arm_r").is_some();
        if standing {
            clock -= time.delta_for(local);
        }
        if standing && clock <= 0.0 {
            // Any but the last one played, in hashed order.
            let last = params.get(FIDGET_LAST) as usize;
            let choices: Vec<usize> = (0..FIDGETS.len())
                .filter(|&i| n == 0 || i != last)
                .collect();
            let choice =
                choices[((hashed(e, n) * choices.len() as f32) as usize).min(choices.len() - 1)];
            play(&mut animator, &library, FIDGETS[choice]);
            params.set(FIDGET_LAST, choice as f32);
            params.set(FIDGET_COUNT, (n + 1) as f32);
            let (lo, hi) = FIDGET_EVERY;
            clock = lo + hashed(e, n + 1000) * (hi - lo);
        }
        params.set(FIDGET_CLOCK, clock);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_spread_and_repeat() {
        let e = Entity::from_bits(42 | (1 << 32));
        let a: Vec<f32> = (0..64).map(|n| hashed(e, n)).collect();
        assert!(a.iter().all(|v| (0.0..1.0).contains(v)));
        assert_eq!(a[3], hashed(e, 3));
        let low = a.iter().filter(|v| **v < 0.5).count();
        assert!((16..48).contains(&low), "{low} of 64 low");
    }
}
