//! The smithy and the still room ([`crate::build::humanoid`]'s forging, bellows, quenching,
//! mortar and pouring clips): the game's `forge`, `bellows` and `mortar` params and its
//! `quench`, `heat_iron` and `pour_flask` triggers.
//!
//! * `forge`, `bellows` and `mortar` (0..1) ease [`FORGING`], [`BLOWING`] and
//!   [`GRINDING_HERBS`]. The tongs with the bar and the hammer are in the hands while forging or
//!   quenching, the pestle while grinding.
//! * The bar glows hot until a `quench` gets to `quenched`; it is hot again on `heat_iron` (the
//!   game put it back in the coals) or when `forge` comes on again.
//! * `pour_flask` draws the flask in the right hand and the vial in the left between taking them
//!   up and setting each back (the game hides the bench's own between).

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    BELLOWS, BLOWING, FLASK_DOWN_AT, FORGE, FORGING, GRINDING_HERBS, MORTAR, POUR_CLIP, POUR_SECS,
    QUENCH_CLIP, QUENCH_SECS, QUENCHED_AT, TAKEN_UP_AT, VIAL_DOWN_AT,
};
use crate::crafts::eased;

/// This module's: what is in the hands (0 or 1), and whether the bar has been quenched.
pub const SMITHING_IN_HAND: &str = "smithing_in_hand";
pub const PESTLE_IN_HAND: &str = "pestle_in_hand";
pub const FLASK_IN_HAND: &str = "flask_in_hand";
pub const VIAL_IN_HAND: &str = "vial_in_hand";
pub const IRON_COLD: &str = "iron_cold";
/// How long a `quench` or a `pour_flask` has run plus 1 (s; 0 when none plays).
pub const QUENCH_T: &str = "quench_t";
pub const POUR_T: &str = "pour_t";
/// Whether `forge` was on last frame (to bring hot iron when it comes on).
const FORGE_ON: &str = "smithy_forge_on";

/// Play the quench and the pouring on the game's triggers.
pub(crate) fn play_smithy(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &mut AnimationParams)>,
) {
    for t in triggers.read() {
        let Ok((mut animator, mut params)) = q.get_mut(t.entity) else {
            continue;
        };
        let clip = match t.name.as_str() {
            "quench" => QUENCH_CLIP,
            "pour_flask" => POUR_CLIP,
            "heat_iron" => {
                params.set(IRON_COLD, 0.0);
                continue;
            }
            _ => continue,
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        params.set(
            if clip == QUENCH_CLIP {
                QUENCH_T
            } else {
                POUR_T
            },
            1.0,
        );
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, 0.3, 0.35);
        }
    }
}

/// Ease the layers, run the clocks, cool the quenched bar and say what is in the hands.
pub(crate) fn ease_smithy(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    const PARAMS: [&str; 14] = [
        FORGE,
        BELLOWS,
        MORTAR,
        FORGING,
        BLOWING,
        GRINDING_HERBS,
        QUENCH_T,
        POUR_T,
        IRON_COLD,
        SMITHING_IN_HAND,
        PESTLE_IN_HAND,
        FLASK_IN_HAND,
        VIAL_IN_HAND,
        FORGE_ON,
    ];
    for (mut params, local) in &mut q {
        if PARAMS.iter().all(|&p| params.get(p) == 0.0) {
            continue;
        }
        let dt = time.delta_for(local);
        for (want, weight) in [
            (FORGE, FORGING),
            (BELLOWS, BLOWING),
            (MORTAR, GRINDING_HERBS),
        ] {
            let want = params.get(want).clamp(0.0, 1.0);
            let now = params.get(weight);
            if want != now {
                params.set(weight, eased(now, want, dt));
            }
        }
        // `forge` coming on again brings hot iron.
        let on = params.get(FORGE) > 0.5;
        if on != (params.get(FORGE_ON) > 0.5) {
            params.set(FORGE_ON, if on { 1.0 } else { 0.0 });
            if on {
                params.set(IRON_COLD, 0.0);
            }
        }
        for (clock, secs) in [(QUENCH_T, QUENCH_SECS), (POUR_T, POUR_SECS)] {
            let v = params.get(clock);
            if v > 0.0 {
                let t = v - 1.0 + dt;
                if clock == QUENCH_T && t >= QUENCHED_AT && v - 1.0 < QUENCHED_AT {
                    params.set(IRON_COLD, 1.0);
                }
                params.set(clock, if t < secs { t + 1.0 } else { 0.0 });
            }
        }
        for (name, on) in in_hand(&params) {
            let v = if on { 1.0 } else { 0.0 };
            if params.get(name) != v {
                params.set(name, v);
            }
        }
    }
}

/// Whether the smith's tools, the pestle, the flask and the vial are in the hands.
pub(crate) fn in_hand(params: &AnimationParams) -> [(&'static str, bool); 4] {
    let pour = params.get(POUR_T) - 1.0;
    let pouring = pour >= 0.0;
    [
        (
            SMITHING_IN_HAND,
            params.get(FORGING) > 0.3 || params.get(QUENCH_T) > 0.0,
        ),
        (PESTLE_IN_HAND, params.get(GRINDING_HERBS) > 0.3 && !pouring),
        (FLASK_IN_HAND, (TAKEN_UP_AT..FLASK_DOWN_AT).contains(&pour)),
        (VIAL_IN_HAND, (TAKEN_UP_AT..VIAL_DOWN_AT).contains(&pour)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flask_and_the_vial_are_in_hand_while_pouring() {
        let mut p = AnimationParams::default();
        p.set(GRINDING_HERBS, 1.0);
        assert!(in_hand(&p)[1].1);
        p.set(POUR_T, 1.0 + (FLASK_DOWN_AT + VIAL_DOWN_AT) * 0.5);
        let h = in_hand(&p);
        assert!(!h[1].1 && !h[2].1 && h[3].1);
        p.set(POUR_T, 1.0 + TAKEN_UP_AT + 0.1);
        assert!(in_hand(&p)[2].1);
    }
}
