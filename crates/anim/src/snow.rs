//! A snow day ([`crate::build::humanoid`]'s rolling, packing, throwing, hit and lifting
//! clips): the game's `roll_snow` and `pack_snow` params (with `ball_r` and `pack_h`) and its
//! `snowball`, `hit_by_snowball` and `lift_ball` triggers.
//!
//! * `roll_snow` and `pack_snow` (0..1) ease [`ROLLING_SNOW`] and [`PACKING_SNOW`]; the rolls
//!   and packs blend by `ball_r` and `pack_h` themselves.
//! * `snowball` plays the throw and draws the snowball in the hands from the scoop to the
//!   release (the game draws its flight from [`crate::build::humanoid::snowball_at`]).
//! * `lift_ball` plays the lift made for the nearest of
//!   [`crate::build::humanoid::LIFT_RADII`] to `ball_r` (the game draws its ball along
//!   [`crate::build::humanoid::lift_ball_at`]).

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    BALL_R, HIT_SNOWBALL_CLIP, LIFT_BALL_CLIPS, LIFT_BALL_SECS, LIFT_RADII, PACK_SNOW,
    PACKING_SNOW, ROLL_SNOW, ROLLING_SNOW, SCOOPED_AT, SNOWBALL_CLIP, SNOWBALL_RELEASE,
    SNOWBALL_SECS,
};
use crate::crafts::eased;

/// This module's: the snowball in the hands (0 or 1).
pub const SNOWBALL_IN_HAND: &str = "snowball_in_hand";
/// How long a `snowball` or a `lift_ball` has run plus 1 (s; 0 when none plays).
pub const SNOWBALL_T: &str = "snowball_t";
pub const LIFT_T: &str = "lift_ball_t";

/// The lift made for the ball nearest `r` in size.
pub fn lift_clip(r: f32) -> &'static str {
    let i = LIFT_RADII
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - r).abs().total_cmp(&(b.1 - r).abs()))
        .map_or(0, |(i, _)| i);
    LIFT_BALL_CLIPS[i]
}

/// Play the throw, the hit and the lift on the game's triggers.
pub(crate) fn play_snow(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &mut AnimationParams)>,
) {
    for t in triggers.read() {
        let Ok((mut animator, mut params)) = q.get_mut(t.entity) else {
            continue;
        };
        let (clip, clock, fade) = match t.name.as_str() {
            "snowball" => (SNOWBALL_CLIP, Some(SNOWBALL_T), (0.25, 0.35)),
            "hit_by_snowball" => (HIT_SNOWBALL_CLIP, None, (0.06, 0.3)),
            "lift_ball" => (lift_clip(params.get(BALL_R)), Some(LIFT_T), (0.3, 0.35)),
            _ => continue,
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

/// Ease the layers, run the clocks and say whether the snowball is in the hands.
pub(crate) fn ease_snow(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    const PARAMS: [&str; 7] = [
        ROLL_SNOW,
        PACK_SNOW,
        ROLLING_SNOW,
        PACKING_SNOW,
        SNOWBALL_T,
        LIFT_T,
        SNOWBALL_IN_HAND,
    ];
    for (mut params, local) in &mut q {
        if PARAMS.iter().all(|&p| params.get(p) == 0.0) {
            continue;
        }
        let dt = time.delta_for(local);
        for (want, weight) in [(ROLL_SNOW, ROLLING_SNOW), (PACK_SNOW, PACKING_SNOW)] {
            let want = params.get(want).clamp(0.0, 1.0);
            let now = params.get(weight);
            if want != now {
                params.set(weight, eased(now, want, dt));
            }
        }
        for (clock, secs) in [(SNOWBALL_T, SNOWBALL_SECS), (LIFT_T, LIFT_BALL_SECS)] {
            let v = params.get(clock);
            if v > 0.0 {
                let t = v - 1.0 + dt;
                params.set(clock, if t < secs { t + 1.0 } else { 0.0 });
            }
        }
        let held = (SCOOPED_AT..SNOWBALL_RELEASE).contains(&(params.get(SNOWBALL_T) - 1.0));
        let v = if held { 1.0 } else { 0.0 };
        if params.get(SNOWBALL_IN_HAND) != v {
            params.set(SNOWBALL_IN_HAND, v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lift_fits_the_ball() {
        assert_eq!(lift_clip(0.1), LIFT_BALL_CLIPS[0]);
        assert_eq!(lift_clip(0.21), LIFT_BALL_CLIPS[1]);
        assert_eq!(lift_clip(0.5), LIFT_BALL_CLIPS[2]);
    }
}
