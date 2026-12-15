//! Shop fronts ([`crate::build::humanoid`]'s shutter, board and carrying home): the game's
//! `open_shutter`, `lay_out`, `serve_board`, `take_in_ware` and `close_shutter` triggers play over
//! whatever the keeper is doing, and its `carry_loaf` and `carry_parcel` ease the buyers'
//! carrying layers in and out.
//!
//! * **The board.** [`SHOP_LAID`] counts the pieces out on the board (0 to 3): opening the
//!   shutter clears it, each `lay_out` sets the next piece at the next of
//!   [`crate::build::humanoid::BOARD_SPOTS`], each `serve_board` sells the last one laid and
//!   each `take_in_ware` takes the last one back (`take_in` too while there are pieces out;
//!   otherwise that takes the washing off the line).
//! * **In hand.** [`HOLDING_BOARD_WARE`] says when [`crate::tools`] draws a loaf on the
//!   keeper's right palm: from the arms till it is down on the board, from the board till it
//!   is back in the arms, and from the board till the buyer takes it.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    BOARD_PIECE_HELD, CARRY_LOAF, CARRY_PARCEL, CARRYING_LOAF, CARRYING_PARCEL, LAID, LAY_CLIPS,
    LAY_SECS, SERVE_BOARD_CLIPS, SERVE_BOARD_SECS, SHUTTER_CLIPS, SHUTTER_SECS, TAKE_CLIPS,
};
use crate::shower::eased;

/// How many pieces are out on the board (0 to 3, this module's; the game may read it).
pub const SHOP_LAID: &str = "shop_laid";
/// A loaf on the keeper's right palm (0 or 1, this module's).
pub const HOLDING_BOARD_WARE: &str = "holding_board_ware";
/// What the keeper is doing at the board (a [`Act`]; 0 nothing) and how long it has run (s):
/// kept on the person, this module's.
pub const SHOP_ACT: &str = "shop_act";
pub const SHOP_ACT_T: &str = "shop_act_t";

/// A piece of the keeper's work at the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Act {
    Shutter = 1,
    Lay = 2,
    Take = 3,
    Serve = 4,
}

impl Act {
    fn from_param(v: f32) -> Option<Act> {
        Some(match v.round() as i32 {
            1 => Act::Shutter,
            2 => Act::Lay,
            3 => Act::Take,
            4 => Act::Serve,
            _ => return None,
        })
    }

    fn secs(self) -> f32 {
        match self {
            Act::Shutter => SHUTTER_SECS,
            Act::Lay | Act::Take => LAY_SECS,
            Act::Serve => SERVE_BOARD_SECS,
        }
    }

    /// Whether the right hand holds a piece `t` seconds in.
    pub(crate) fn holding(self, t: f32) -> bool {
        match self {
            Act::Shutter => false,
            Act::Lay => t < LAID,
            // Back in the arms a little before the clip ends.
            Act::Take => (LAID..LAY_SECS - 0.25).contains(&t),
            Act::Serve => (BOARD_PIECE_HELD.0..BOARD_PIECE_HELD.1).contains(&t),
        }
    }
}

/// The clip a trigger plays, the act it starts and the board's count after it, given
/// `laid` pieces out now.
pub(crate) fn on_trigger(name: &str, laid: usize) -> Option<(&'static str, Act, usize)> {
    Some(match name {
        "open_shutter" => (SHUTTER_CLIPS[0], Act::Shutter, 0),
        "close_shutter" => (SHUTTER_CLIPS[1], Act::Shutter, 0),
        "lay_out" => {
            let k = laid.min(2);
            (LAY_CLIPS[k], Act::Lay, (k + 1).min(3))
        }
        // The townsfolk's `take_in` too while the board has pieces on it (with none it takes
        // the washing in, [`crate::town`]).
        "take_in_ware" | "take_in" if name == "take_in_ware" || laid > 0 => {
            let k = laid.clamp(1, 3) - 1;
            (TAKE_CLIPS[k], Act::Take, k)
        }
        // The last piece laid, so what is left stays together from the near end.
        "serve_board" => {
            let k = laid.clamp(1, 3) - 1;
            (SERVE_BOARD_CLIPS[k], Act::Serve, k)
        }
        _ => return None,
    })
}

/// Whether a `take_in` this frame is the board's: pieces still out, or the last just taken
/// up (whichever of this module and [`crate::town`] reads the trigger first).
pub(crate) fn taking_in(params: &AnimationParams) -> bool {
    params.get(SHOP_LAID) > 0.5
        || (Act::from_param(params.get(SHOP_ACT)) == Some(Act::Take)
            && params.get(SHOP_ACT_T) == 0.0)
}

/// Play the keeper's work at the board on the game's triggers.
pub(crate) fn play_shop(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, Option<&mut AnimationParams>)>,
) {
    for t in triggers.read() {
        let Ok((mut animator, mut params)) = q.get_mut(t.entity) else {
            continue;
        };
        let laid = params
            .as_deref()
            .map_or(0, |p| p.get(SHOP_LAID).round().clamp(0.0, 3.0) as usize);
        let Some((clip, act, after)) = on_trigger(t.name.as_str(), laid) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(params) = params.as_mut() {
            params.set(SHOP_LAID, after as f32);
            params.set(SHOP_ACT, act as i32 as f32);
            params.set(SHOP_ACT_T, 0.0);
        }
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, 0.25, 0.4);
        }
    }
}

fn set(params: &mut Mut<AnimationParams>, name: &str, v: f32) {
    if params.get(name) != v {
        params.set(name, v);
    }
}

/// Run the keeper's clock, say what is in hand, and ease the buyers' carrying.
pub(crate) fn ease_shop(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let dt = time.delta_for(local);
        for (want, now) in [(CARRY_LOAF, CARRYING_LOAF), (CARRY_PARCEL, CARRYING_PARCEL)] {
            let want = params.get(want).clamp(0.0, 1.0);
            let v = params.get(now);
            if want != v {
                set(&mut params, now, eased(v, want, dt * 0.35));
            }
        }
        let act = Act::from_param(params.get(SHOP_ACT));
        if act.is_none() && params.get(HOLDING_BOARD_WARE) == 0.0 {
            continue;
        }
        let holding = act.is_some_and(|act| {
            let t = params.get(SHOP_ACT_T) + dt;
            if t < act.secs() {
                set(&mut params, SHOP_ACT_T, t);
                act.holding(t)
            } else {
                set(&mut params, SHOP_ACT, 0.0);
                set(&mut params, SHOP_ACT_T, 0.0);
                false
            }
        });
        set(
            &mut params,
            HOLDING_BOARD_WARE,
            if holding { 1.0 } else { 0.0 },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::humanoid::BOARD_HANDED;

    #[test]
    fn the_board_fills_from_the_near_end_and_empties_from_the_far() {
        let (clip, _, n) = on_trigger("open_shutter", 2).unwrap();
        assert_eq!((clip, n), (SHUTTER_CLIPS[0], 0));
        let mut laid = 0;
        for want in LAY_CLIPS {
            let (clip, act, n) = on_trigger("lay_out", laid).unwrap();
            assert_eq!((clip, act), (want, Act::Lay));
            laid = n;
        }
        assert_eq!(laid, 3);
        // A fourth piece goes on the last spot again, the board stays full.
        assert_eq!(on_trigger("lay_out", 3).unwrap().2, 3);
        for k in (0..3).rev() {
            let (clip, _, n) = on_trigger("take_in_ware", laid).unwrap();
            assert_eq!(clip, TAKE_CLIPS[k]);
            laid = n;
        }
        assert_eq!(laid, 0);
        assert!(on_trigger("cry_wares", 0).is_none());
        // `take_in` is the washing's with the board bare, the board's with pieces on it.
        assert!(on_trigger("take_in", 0).is_none());
        assert_eq!(on_trigger("take_in", 2).unwrap().0, TAKE_CLIPS[1]);
        // Serving sells the last piece laid.
        let (clip, act, n) = on_trigger("serve_board", 2).unwrap();
        assert_eq!((clip, act, n), (SERVE_BOARD_CLIPS[1], Act::Serve, 1));
        // The piece is in hand on the way to the board, from it, and till the buyer has it.
        assert!(Act::Lay.holding(0.2) && !Act::Lay.holding(LAID + 0.1));
        assert!(!Act::Take.holding(0.2) && Act::Take.holding(LAID + 0.1));
        assert!(Act::Serve.holding(BOARD_HANDED) && !Act::Serve.holding(0.3));
        assert!(!Act::Shutter.holding(0.7));
    }
}
