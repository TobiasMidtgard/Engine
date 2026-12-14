//! Street players ([`crate::build::humanoid`]'s `juggle` and `puppets`, and the `lay_hat`,
//! `bow`, `toss_coin`, `lift_hat`, `laugh` and `gasp` triggers): the juggling and the
//! puppets' layers ease in with the game's parameters, each trigger plays its overlay, and
//! the juggler's balls keep time with its hands.
//!
//! * **The balls.** [`crate::tools`] draws three while the juggling is up, placed each frame
//!   by [`ball_at`] from the cascade's clock ([`JUGGLE_CLOCK`], in beats), which runs with the
//!   animation and is set right again by each throw's event.
//! * **The puppets.** [`crate::tools`] draws a glove puppet on each hand while the puppets
//!   are worked.

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    BUSK_TRIGGERS, JUGGLE, JUGGLE_BEAT, JUGGLE_HANDS, JUGGLE_INSIDE, JUGGLE_OUTSIDE, JUGGLE_PEAK,
    JUGGLE_THROWS, JUGGLING, PUPPETEERING, PUPPETS, PUPPETS_EVENT, PUPPETS_EVENT_AT, PUPPETS_SECS,
    THROW_EVENT_BEAT, juggling_fist,
};
use crate::merry::EASE;

/// The cascade's clock (beats, 0..[`CYCLE`]): the right hand throws on the even beats.
pub const JUGGLE_CLOCK: &str = "juggle_clock";
/// Where the puppet show's loop is (s, 0..[`PUPPETS_SECS`]): the sound's slapstick keeps time
/// with it.
pub const PUPPETS_CLOCK: &str = "puppets_clock";
/// The balls juggled, and how many beats each takes round both hands.
pub const BALLS: usize = 3;
pub const CYCLE: f32 = 6.0;
/// A ball's radius, and how far over the fist's grip it sits in the palm (m).
pub const BALL_RADIUS: f32 = 0.034;
const IN_PALM: f32 = 0.045;

/// What the street players keep between frames: who is playing an overlay, and how long it
/// has left (s).
#[derive(Resource, Default)]
pub(crate) struct Busking {
    playing: HashMap<Entity, f32>,
}

/// Play the hat, the bow, the coin and the crowd's laughs and gasps on the game's triggers.
pub(crate) fn play_busk(
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
    mut state: ResMut<Busking>,
) {
    let dt = time.delta_secs();
    state.playing.retain(|_, t| {
        *t -= dt;
        *t > 0.0
    });
    for t in triggers.read() {
        let Some(&(_, clip)) = BUSK_TRIGGERS.iter().find(|(n, _)| *n == t.name) else {
            continue;
        };
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(clip) {
            state.playing.insert(t.entity, clip.duration);
            animator.play_over(clip, 0.2, 0.3);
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

/// Ease the juggling and the puppets toward the game's parameters (put down while an overlay
/// plays, so a bow isn't made with the hands still up).
pub(crate) fn ease_busk(
    time: Res<Time>,
    mut q: Query<(Entity, &mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
    state: Res<Busking>,
) {
    for (e, mut params, local) in &mut q {
        let dt = time.delta_for(local);
        let k = 1.0 - (-dt / EASE).exp();
        let free = !state.playing.contains_key(&e);
        for (game, layer) in [(JUGGLE, JUGGLING), (PUPPETS, PUPPETEERING)] {
            let want = params.get(game) > 0.5 && free;
            if want || params.get(layer) != 0.0 {
                ease(&mut params, layer, if want { 1.0 } else { 0.0 }, k);
            }
        }
    }
}

/// The cascade's clock after a frame `dt` animation seconds long that fired `fired` (whether
/// the right hand's throw, and the left's, came): on by the frame, and set right on a throw
/// (the event came somewhere in the frame, so half of it back).
pub fn beat_on(clock: f32, dt: f32, fired: [bool; 2]) -> f32 {
    let mut c = clock + dt / JUGGLE_BEAT;
    for (hand, came) in fired.into_iter().enumerate() {
        if !came {
            continue;
        }
        let at = c - THROW_EVENT_BEAT - 0.5 * dt / JUGGLE_BEAT;
        // The nearest beat of the hand's parity: even for the right, odd for the left.
        let beat = ((at - hand as f32) * 0.5).round() * 2.0 + hand as f32;
        c = beat + THROW_EVENT_BEAT + 0.5 * dt / JUGGLE_BEAT;
    }
    c.rem_euclid(CYCLE)
}

/// The puppet show's clock after a frame `dt` animation seconds long, set right when the
/// loop's event `came` (somewhere in the frame, so half of it back).
pub fn puppets_on(clock: f32, dt: f32, came: bool) -> f32 {
    let c = if came {
        PUPPETS_EVENT_AT + 0.5 * dt
    } else {
        clock + dt
    };
    c.rem_euclid(PUPPETS_SECS)
}

/// Run each juggler's clock with its animation (after the graph, which fires the throws), and
/// each puppeteer's.
pub(crate) fn keep_the_beat(mut q: Query<(&Animator, &mut AnimationParams)>) {
    for (animator, mut params) in &mut q {
        if params.get(PUPPETEERING) > 0.0 || params.values.contains_key(PUPPETS_CLOCK) {
            let came = animator.events.iter().any(|e| e.name == PUPPETS_EVENT);
            let c = puppets_on(params.get(PUPPETS_CLOCK), animator.dt, came);
            params.set(PUPPETS_CLOCK, c);
        }
        if params.get(JUGGLING) <= 0.0 && !params.values.contains_key(JUGGLE_CLOCK) {
            continue;
        }
        let fired = JUGGLE_THROWS.map(|n| animator.events.iter().any(|e| e.name == n));
        let c = beat_on(params.get(JUGGLE_CLOCK), animator.dt, fired);
        params.set(JUGGLE_CLOCK, c);
    }
}

fn mirror(v: Vec3) -> Vec3 {
    Vec3::new(-v.x, v.y, v.z)
}

/// Where the hands are by the cascade `clock` beats in (character frame, the fists' grip).
pub fn juggling_fists(clock: f32) -> [Vec3; 2] {
    [mirror(juggling_fist(clock - 1.0)), juggling_fist(clock)]
}

/// Where ball `k` is `clock` beats into the cascade, from where the fists are (`fists`, left
/// and right, in the frame the hands' path is in): thrown from the right hand's inside on an
/// even beat, caught at the left's outside two beats later and carried in to be thrown back
/// on the next beat, and the same way back. In flight it follows the arc between where the
/// hands throw and catch, carried along with how far the fists are off their path (the body
/// swaying, the layer easing in), so it leaves one fist and lands in the other.
pub fn ball_at(k: usize, clock: f32, fists: [Vec3; 2]) -> Vec3 {
    let u = (clock + 2.0 * k as f32).rem_euclid(CYCLE);
    let path = juggling_fists(clock);
    let off = [fists[0] - path[0], fists[1] - path[1]];
    let palm = Vec3::Y * IN_PALM;
    let (y, z) = (JUGGLE_HANDS.x, JUGGLE_HANDS.y);
    let fly = |s: f32, from_x: f32, to_x: f32, from: usize| {
        let arc = Vec3::new(from_x + (to_x - from_x) * s, y, z)
            + Vec3::Y * (4.0 * JUGGLE_PEAK * s * (1.0 - s));
        arc + off[from].lerp(off[1 - from], s) + palm
    };
    match u {
        // Right to left, held in the left, left to right, held in the right.
        u if u < 2.0 => fly(u * 0.5, JUGGLE_INSIDE, -JUGGLE_OUTSIDE, 1),
        u if u < 3.0 => fists[0] + palm,
        u if u < 5.0 => fly((u - 3.0) * 0.5, -JUGGLE_INSIDE, JUGGLE_OUTSIDE, 0),
        _ => fists[1] + palm,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_is_set_right_by_the_throws() {
        // A right throw puts the clock just past an even beat, a left one past an odd one.
        let c = beat_on(1.7, 0.016, [true, false]);
        let half = 0.5 * 0.016 / JUGGLE_BEAT;
        assert!((c - (2.0 + THROW_EVENT_BEAT + half)).abs() < 1e-4, "{c}");
        let c = beat_on(5.2, 0.016, [false, true]);
        assert!((c - (5.0 + THROW_EVENT_BEAT + half)).abs() < 1e-4, "{c}");
        // Otherwise it runs with the animation, round the cycle.
        let c = beat_on(5.9, JUGGLE_BEAT * 0.5, [false; 2]);
        assert!((c - 0.4).abs() < 1e-4, "{c}");
    }

    #[test]
    fn the_puppets_clock_runs_and_is_set_right() {
        assert!((puppets_on(9.99, 0.02, false) - 0.01).abs() < 1e-4);
        assert!((puppets_on(4.0, 0.02, true) - (PUPPETS_EVENT_AT + 0.01)).abs() < 1e-4);
    }

    #[test]
    fn each_ball_leaves_one_hand_and_lands_in_the_other() {
        for k in 0..BALLS {
            let mut last = None::<Vec3>;
            for i in 0..600 {
                let clock = i as f32 * 0.01;
                let fists = juggling_fists(clock);
                let at = ball_at(k, clock, fists);
                // No jumps between frames.
                if let Some(l) = last {
                    assert!(at.distance(l) < 0.05, "ball {k} at {clock}: {l} to {at}");
                }
                last = Some(at);
                // Never two balls in one place.
                for j in (k + 1)..BALLS {
                    let other = ball_at(j, clock, fists);
                    assert!(
                        at.distance(other) > 2.0 * BALL_RADIUS,
                        "{k} and {j} at {clock}"
                    );
                }
            }
        }
        // Up to the peak between the hands.
        let top = ball_at(0, 1.0, juggling_fists(1.0));
        assert!(
            (top.y - (JUGGLE_HANDS.x + JUGGLE_PEAK + IN_PALM)).abs() < 0.03,
            "{top}"
        );
    }
}
