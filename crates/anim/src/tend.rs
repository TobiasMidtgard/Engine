//! Tending hurts and gear ([`crate::build::humanoid`]'s splint, healer's hands and whetstone):
//! the game's `splint`, `lay_hands` and `whetstone` triggers play over whatever the body is
//! doing.
//!
//! * `splint` binds the leg the game's `splint_side` names as it comes (−1 left, else
//!   right). The sticks are the game's to put on at the clip's `splint_set` event, with
//!   [`crate::props::spawn_splint`].
//! * **In hand.** [`WHET_IN_HAND`] says [`crate::tools`] draws the blade and the stone while
//!   a `whetstone` plays.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{LAY_HANDS_CLIP, SPLINT_CLIPS, WHETSTONE_CLIP, WHETSTONE_SECS};

/// The game's param: which leg a `splint` binds (−1 left, +1 right).
pub const SPLINT_SIDE: &str = "splint_side";
/// The blade and stone in the hands (0 or 1, this module's).
pub const WHET_IN_HAND: &str = "whet_in_hand";
/// How long a `whetstone` has run plus 1 (s; 0 when none is playing), this module's.
pub const WHET_T: &str = "whet_t";

/// The splint clip for the game's `splint_side`.
pub(crate) fn splint_clip(params: &AnimationParams) -> &'static str {
    SPLINT_CLIPS[(params.get(SPLINT_SIDE) >= 0.0) as usize]
}

/// Play the splinting, the healer's hands and the honing on the game's triggers.
pub(crate) fn play_tend(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &mut AnimationParams)>,
) {
    for t in triggers.read() {
        if !matches!(t.name.as_str(), "splint" | "lay_hands" | "whetstone") {
            continue;
        }
        let Ok((mut animator, mut params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        let (clip, fade) = match t.name.as_str() {
            "splint" => (splint_clip(&params), (0.3, 0.35)),
            "lay_hands" => (LAY_HANDS_CLIP, (0.3, 0.35)),
            _ => {
                params.set(WHET_T, 1.0);
                params.set(WHET_IN_HAND, 1.0);
                (WHETSTONE_CLIP, (0.3, 0.35))
            }
        };
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, fade.0, fade.1);
        }
    }
}

/// Run the honing's clock and put the blade and stone away when it ends.
pub(crate) fn ease_tend(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let v = params.get(WHET_T);
        if v <= 0.0 {
            continue;
        }
        let t = v - 1.0 + time.delta_for(local);
        if t < WHETSTONE_SECS {
            params.set(WHET_T, t + 1.0);
        } else {
            params.set(WHET_T, 0.0);
            params.set(WHET_IN_HAND, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_splint_binds_the_leg_the_game_names() {
        let mut p = AnimationParams::default();
        p.set(SPLINT_SIDE, -1.0);
        assert_eq!(splint_clip(&p), SPLINT_CLIPS[0]);
        p.set(SPLINT_SIDE, 1.0);
        assert_eq!(splint_clip(&p), SPLINT_CLIPS[1]);
    }
}
