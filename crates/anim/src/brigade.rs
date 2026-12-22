//! Fighting a fire ([`crate::build::humanoid`]'s brigade clips): the bucket chain's hand-on
//! (`hand_on_bucket` on the giver, `take_bucket` on the taker, the same frame), the game's
//! `beat_flames` easing the bough's layer, and which hand the bucket is in.
//!
//! * NPC AI's `carry` (a bucket in the right hand) now draws the bucket ([`crate::tools`]):
//!   [`BUCKET_IN_HAND`] is 1 while it is up, except in a hand-on: the giver's goes at
//!   [`BUCKET_HANDED_AT`], the taker's comes then.
//! * While `beat_flames` is up [`BOUGH_IN_HAND`] is 1 and the green bough is drawn in the fists.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    BEAT_FLAMES, BEATING_FLAMES, BUCKET_HANDED_AT, CARRY, HAND_ON_BUCKET, TAKE_BUCKET,
};
use crate::crafts::eased;

/// This module's: the bucket in the right fist (0 or 1).
pub const BUCKET_IN_HAND: &str = "bucket_in_hand";
/// This module's: the green bough in the fists (0 or 1).
pub const BOUGH_IN_HAND: &str = "bough_in_hand";

/// Play the hand-on's two sides over the bodies.
pub(crate) fn play_brigade(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        if t.name != HAND_ON_BUCKET && t.name != TAKE_BUCKET {
            continue;
        }
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(&t.name) {
            animator.play_over(clip, 0.12, 0.2);
        }
    }
}

/// Ease the bough's layer; say whether the bucket and the bough are in hand.
pub(crate) fn ease_brigade(
    time: Res<Time>,
    mut q: Query<(&Animator, &mut AnimationParams, Option<&LocalTimeScale>)>,
) {
    for (animator, mut params, local) in &mut q {
        let want = params.get(BEAT_FLAMES).clamp(0.0, 1.0);
        let now = params.get(BEATING_FLAMES);
        if want != now {
            let dt = time.delta_for(local);
            params.set(BEATING_FLAMES, eased(now, want, dt));
        }
        // The game's `hide_props` (a cutscene, a body it draws itself) hides the bucket too.
        let carried = params.get(CARRY) > 0.5 && params.get("hide_props") == 0.0;
        let bucket = match animator.overlay() {
            Some(o) if o.clip.name == HAND_ON_BUCKET => carried && o.time < BUCKET_HANDED_AT,
            Some(o) if o.clip.name == TAKE_BUCKET => carried && o.time >= BUCKET_HANDED_AT,
            _ => carried,
        };
        let bough = params.get(BEATING_FLAMES) > 0.3;
        for (name, on) in [(BUCKET_IN_HAND, bucket), (BOUGH_IN_HAND, bough)] {
            let v = if on { 1.0 } else { 0.0 };
            if params.get(name) != v {
                params.set(name, v);
            }
        }
    }
}
