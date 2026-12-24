//! At the water's edge ([`crate::build::humanoid`]'s stream clips): a drink from cupped
//! hands and water splashed on the face, played on the game's triggers while kneeling there.
//!
//! * Raise [`KNEEL_WATER`](crate::build::humanoid::KNEEL_WATER) with the body standing at a
//!   stream or a pond, facing the water, to kneel down at it (and drop it to get up).
//! * Fire `drink_from_hands` or `splash_face` while kneeling; they are ignored until the body
//!   is down. Listen for the clips' `scoop` and `splash` events for the ripples and drops.

use engine_core::prelude::*;
use engine_world::animation::AnimationTrigger;

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{AT_WATER, STREAM};

/// Play the stream clips over the kneeling body on the game's triggers.
pub(crate) fn play_stream(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        let name = t.name.as_str();
        if !STREAM.contains(&name) {
            continue;
        }
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if !animator.graph().is_some_and(|g| g.in_state(AT_WATER)) {
            continue;
        }
        if let Some(clip) = library.clip(name) {
            animator.play_over(clip, 0.35, 0.45);
        }
    }
}
