//! The cutpurse ([`crate::build::humanoid`]'s lift, the `hands_up` parameter, and the
//! `cut_purse`, `give_up` and `pat_purse` triggers): the lift plays toward the side the
//! game's `pick_side` gives and the patting of the belt plays over whatever the body is
//! doing; the hands held up ease in with `hands_up`, and `give_up` throws them up at once
//! (and lets them down again slowly unless `hands_up` holds them).
//!
//! * **In hand.** The little knife is in the right hand through the lift ([`KNIFE_OUT`]), the
//!   cut purse in the left from the cut to tucking it away ([`PURSE_CUT`], [`PURSE_TUCKED`]);
//!   [`crate::tools`] draws them.

use std::collections::{HashMap, HashSet};

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    CAUGHT_HANDS_UP, CUT_CLIPS, CUT_SECS, HANDS_RAISED, KNIFE_OUT, PAT_PURSE_CLIP, PICK_SIDE,
    PURSE_CUT, PURSE_TUCKED,
};
use crate::merry::EASE;

/// How quick the hands go up on `give_up` (the ease's time constant, s).
const THROWN: f32 = 0.06;

/// The cutpurse's knife and the cut purse in hand (0 or 1, this module's).
pub const HOLDING_NIP_KNIFE: &str = "holding_nip_knife";
pub const HOLDING_CUT_PURSE: &str = "holding_cut_purse";

/// What the cutpurses keep between frames: a lift under way, and how long so far (s); the
/// hands thrown up and not yet all the way.
#[derive(Resource, Default)]
pub(crate) struct Nipping {
    lifting: HashMap<Entity, f32>,
    thrown: HashSet<Entity>,
}

/// The lift's clip for the purse's side: ahead on the left (`pick_side` below 0) or on the
/// right (the default).
pub fn cut_clip(params: &AnimationParams) -> &'static str {
    if params.values.get(PICK_SIDE).is_some_and(|&v| v < 0.0) {
        CUT_CLIPS[0]
    } else {
        CUT_CLIPS[1]
    }
}

/// What is in the hands `t` s into a lift: the knife, the purse.
pub fn in_hands(t: f32) -> (bool, bool) {
    (
        (KNIFE_OUT[0]..KNIFE_OUT[1]).contains(&t),
        (PURSE_CUT..PURSE_TUCKED).contains(&t),
    )
}

/// Play the lift, the hands thrown up and the patting on the game's triggers.
pub(crate) fn play_nip(
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, Option<&AnimationParams>)>,
    mut state: ResMut<Nipping>,
) {
    let dt = time.delta_secs();
    state.lifting.retain(|_, t| {
        *t += dt;
        *t < CUT_SECS
    });
    for t in triggers.read() {
        let (clip, fade) = match t.name.as_str() {
            "cut_purse" => ("", (0.2, 0.3)),
            "pat_purse" => (PAT_PURSE_CLIP, (0.15, 0.3)),
            "give_up" => ("give_up", (0.0, 0.0)),
            _ => continue,
        };
        let Ok((mut animator, params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if clip == "give_up" {
            state.thrown.insert(t.entity);
            continue;
        }
        let clip = if clip.is_empty() {
            state.lifting.insert(t.entity, 0.0);
            params.map_or(CUT_CLIPS[1], cut_clip)
        } else {
            clip
        };
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, fade.0, fade.1);
        }
    }
}

fn set(params: &mut Mut<AnimationParams>, name: &str, v: f32) {
    if params.get(name) != v {
        params.set(name, v);
    }
}

/// Ease the hands held up toward the game's `hands_up` and say what the lift has in hand.
pub(crate) fn ease_nip(
    time: Res<Time>,
    mut q: Query<(Entity, &mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
    mut state: ResMut<Nipping>,
) {
    for (e, mut params, local) in &mut q {
        let lift = state.lifting.get(&e).copied();
        let thrown = state.thrown.contains(&e);
        let up = thrown || params.get(CAUGHT_HANDS_UP) > 0.5;
        if !up && params.get(HANDS_RAISED) == 0.0 && lift.is_none() {
            if params.get(HOLDING_NIP_KNIFE) != 0.0 || params.get(HOLDING_CUT_PURSE) != 0.0 {
                set(&mut params, HOLDING_NIP_KNIFE, 0.0);
                set(&mut params, HOLDING_CUT_PURSE, 0.0);
            }
            continue;
        }
        let dt = time.delta_for(local);
        // Thrown up in a moment, raised quick, let down slower.
        let rate = if thrown {
            THROWN
        } else if up {
            EASE * 0.5
        } else {
            EASE
        };
        let k = 1.0 - (-dt / rate).exp();
        let now = params.get(HANDS_RAISED);
        let want = if up { 1.0 } else { 0.0 };
        let next = if (want - now).abs() < 0.002 {
            want
        } else {
            now + (want - now) * k
        };
        set(&mut params, HANDS_RAISED, next);
        if thrown && next > 0.97 {
            state.thrown.remove(&e);
        }
        let (knife, purse) = lift.map_or((false, false), in_hands);
        set(
            &mut params,
            HOLDING_NIP_KNIFE,
            if knife { 1.0 } else { 0.0 },
        );
        set(
            &mut params,
            HOLDING_CUT_PURSE,
            if purse { 1.0 } else { 0.0 },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lift_goes_to_the_purse_side() {
        let mut p = AnimationParams::default();
        assert_eq!(cut_clip(&p), CUT_CLIPS[1]);
        p.set(PICK_SIDE, -1.0);
        assert_eq!(cut_clip(&p), CUT_CLIPS[0]);
        assert_eq!(in_hands(0.5), (true, false));
        assert_eq!(in_hands(PURSE_CUT + 0.1), (true, true));
        assert_eq!(in_hands(PURSE_TUCKED + 0.1), (false, false));
    }
}
