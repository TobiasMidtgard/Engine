//! Greetings ([`crate::build::humanoid`]'s greet clips): `shake_hands` and `embrace` played
//! over the body on the game's triggers.
//!
//! * Stand the two face to face,
//!   [`SHAKE_APART`](crate::build::humanoid::SHAKE_APART) apart for a handshake or
//!   [`EMBRACE_APART`](crate::build::humanoid::EMBRACE_APART) for an embrace (root to root,
//!   × height / 1.8), and fire the same trigger on both in the same frame. `shake_hands`
//!   raises `clasp` as the hands close; `embrace` raises `pat` at each pat on the back.

use engine_core::prelude::*;
use engine_world::animation::AnimationTrigger;

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{EMBRACE, SHAKE_HANDS};

/// Play the greetings over the body on the game's triggers.
pub(crate) fn play_greet(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        let name = t.name.as_str();
        if name != SHAKE_HANDS && name != EMBRACE {
            continue;
        }
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(name) {
            animator.play_over(clip, 0.3, 0.4);
        }
    }
}
