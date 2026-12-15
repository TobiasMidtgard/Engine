//! Out in the wilds ([`crate::build::humanoid`]'s hunting and weather clips): the game's
//! `chill`, `warm_hands`, `skin` and `carry_hide` ease their layers, and `study_track`, `yawn`
//! and `take_hide` play over whatever the body is doing.
//!
//! * **Easing.** The cold, the fire and the hide take about a third of a second to come or
//!   go; the skinning kneel takes [`SKIN_EASE`], so the body goes down onto its knees rather
//!   than dropping. `chill` may sit anywhere between 0 and 1 (a little cold, a shiver at half
//!   strength).
//! * **In hand.** [`SKIN_KNIFE_IN_HAND`] and [`HIDE_IN_HAND`] say what [`crate::tools`] draws:
//!   the knife while the skinning is up, the rolled hide while `carry_hide` is up and from
//!   [`HIDE_UP_AT`] in a `take_hide`. The game draws the kill and the hide on the ground.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    CARRY_HIDE, CARRYING_HIDE, CHILL, HIDE_UP_AT, SHIVERING, SKIN, SKINNING, STUDY_TRACK_CLIP,
    TAKE_HIDE_CLIP, TAKE_HIDE_SECS, WARM_HANDS, WARMING_HANDS, YAWN_CLIP,
};
use crate::crafts::eased;

/// How long the skinning kneel takes to go down into or come up out of (s).
pub const SKIN_EASE: f32 = 0.55;

/// What is in the hands (0 or 1, this module's).
pub const SKIN_KNIFE_IN_HAND: &str = "skin_knife_in_hand";
pub const HIDE_IN_HAND: &str = "hide_in_hand";
/// How long a `take_hide` has run plus 1 (s; 0 when none is playing), this module's.
pub const TAKE_HIDE_T: &str = "take_hide_t";

/// Play the track reading, the yawn and the taking up of the hide on the game's triggers.
pub(crate) fn play_hunt(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &mut AnimationParams)>,
) {
    for t in triggers.read() {
        let (clip, fade) = match t.name.as_str() {
            "study_track" => (STUDY_TRACK_CLIP, (0.3, 0.35)),
            "yawn" => (YAWN_CLIP, (0.3, 0.4)),
            "take_hide" => (TAKE_HIDE_CLIP, (0.2, 0.3)),
            _ => continue,
        };
        let Ok((mut animator, mut params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if clip == TAKE_HIDE_CLIP {
            params.set(TAKE_HIDE_T, 1.0);
            // Under the overlay the kneel is gone at once (the overlay starts from it).
            params.set(SKINNING, 0.0);
        }
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, fade.0, fade.1);
        }
    }
}

/// What the hands hold: (the knife, the rolled hide). `take_hide` is how long one has run.
pub(crate) fn in_hand(params: &AnimationParams, take_hide: Option<f32>) -> (bool, bool) {
    match take_hide {
        Some(t) => (false, t >= HIDE_UP_AT),
        None => {
            let knife = params.get(SKIN) > 0.5 || params.get(SKINNING) > 0.5;
            (knife, !knife && params.get(CARRY_HIDE) > 0.5)
        }
    }
}

/// How long the take-up playing has run (s), if one is: [`TAKE_HIDE_T`] keeps `t + 1`.
fn take_hide_playing(params: &AnimationParams) -> Option<f32> {
    let v = params.get(TAKE_HIDE_T);
    (v > 0.0).then_some(v - 1.0)
}

/// Ease the layers toward the game's params, run the take-up's clock and say what is in hand.
pub(crate) fn ease_hunt(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    const PARAMS: [&str; 11] = [
        CHILL,
        WARM_HANDS,
        SKIN,
        CARRY_HIDE,
        SHIVERING,
        WARMING_HANDS,
        SKINNING,
        CARRYING_HIDE,
        SKIN_KNIFE_IN_HAND,
        HIDE_IN_HAND,
        TAKE_HIDE_T,
    ];
    for (mut params, local) in &mut q {
        if PARAMS.iter().all(|&p| params.get(p) == 0.0) {
            continue;
        }
        let dt = time.delta_for(local);
        let playing = take_hide_playing(&params).and_then(|t| {
            let t = t + dt;
            if t < TAKE_HIDE_SECS {
                params.set(TAKE_HIDE_T, t + 1.0);
                Some(t)
            } else {
                params.set(TAKE_HIDE_T, 0.0);
                None
            }
        });
        for (param, weight) in [
            (CHILL, SHIVERING),
            (WARM_HANDS, WARMING_HANDS),
            (CARRY_HIDE, CARRYING_HIDE),
        ] {
            let want = params.get(param).clamp(0.0, 1.0);
            let now = params.get(weight);
            if want != now {
                params.set(weight, eased(now, want, dt));
            }
        }
        let want = if playing.is_some() {
            0.0
        } else {
            params.get(SKIN).clamp(0.0, 1.0)
        };
        let now = params.get(SKINNING);
        if want != now {
            params.set(SKINNING, kneel_eased(now, want, dt));
        }
        let (knife, hide) = in_hand(&params, playing);
        for (name, on) in [(SKIN_KNIFE_IN_HAND, knife), (HIDE_IN_HAND, hide)] {
            let v = if on { 1.0 } else { 0.0 };
            if params.get(name) != v {
                params.set(name, v);
            }
        }
    }
}

/// The kneel's weight a step on toward `want`: at an even pace over [`SKIN_EASE`].
fn kneel_eased(now: f32, want: f32, dt: f32) -> f32 {
    let step = dt / SKIN_EASE;
    if (want - now).abs() <= step {
        want
    } else {
        now + step * (want - now).signum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_knife_and_the_hide_change_hands_at_the_right_moments() {
        let mut p = AnimationParams::default();
        p.set(SKIN, 1.0);
        assert_eq!(in_hand(&p, None), (true, false));
        // Taking up the hide: the knife is put away, the roll comes up at HIDE_UP_AT.
        p.set(SKIN, 0.0);
        p.set(CARRY_HIDE, 1.0);
        assert_eq!(in_hand(&p, Some(0.2)), (false, false));
        assert_eq!(in_hand(&p, Some(HIDE_UP_AT + 0.1)), (false, true));
        assert_eq!(in_hand(&p, None), (false, true));
    }

    #[test]
    fn the_kneel_goes_down_at_an_even_pace() {
        let mut v = 0.0;
        let mut frames = 0;
        while v < 1.0 {
            v = kneel_eased(v, 1.0, 1.0 / 60.0);
            frames += 1;
        }
        assert!((frames as f32 / 60.0 - SKIN_EASE).abs() < 0.03, "{frames}");
    }
}
