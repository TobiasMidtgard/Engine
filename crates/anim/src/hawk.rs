//! Street hawkers ([`crate::build::humanoid`]'s cry and serve): the game's `cry_wares` and
//! `serve_wares` triggers play over whatever the body is doing.
//!
//! * **The cry.** `cry_wares` cups the right hand at the mouth and shouts, or with the hands
//!   full (a load held, the pails, a yoke of water) throws the head back alone.
//! * **The serve.** `serve_wares` serves a buyer standing [`BUYER_AHEAD`] ahead: pies from
//!   a crate held in the arms (`holding_load`), milk from the pails set down otherwise. The
//!   ware is in the buyer's hands at [`WARE_HANDED`] (the `ware_handed` event).
//! * **In hand.** [`HOLDING_PIE`] and [`HOLDING_MEASURE`] say what [`crate::tools`] draws:
//!   the pie on the palm from out of the crate till it is taken, the tin measure from the
//!   dip till it is back at the side. A crate the game marks [`PIE_CRATE`] shows its pies.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    CARRYING_WATER, CRY_CLIPS, HOLDING_LOAD, HOLDING_PAILS, MEASURE_HELD, PIE_HELD, SERVE_CLIPS,
    SERVE_SECS,
};

/// The game's: the crate carried is full of pies (shown on it).
pub const PIE_CRATE: &str = "pie_crate";
/// What is in the right hand (0 or 1, this module's).
pub const HOLDING_PIE: &str = "holding_pie";
pub const HOLDING_MEASURE: &str = "holding_measure";
/// The serve under way (1 pies, 2 milk; 0 none) and how long it has run (s): kept on the
/// person, this module's.
pub const HAWK_SERVE: &str = "hawk_serve";
pub const HAWK_SERVE_T: &str = "hawk_serve_t";

/// What is served.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Serve {
    Pies = 1,
    Milk = 2,
}

impl Serve {
    fn playing(params: &AnimationParams) -> Option<(Serve, f32)> {
        let serve = match params.get(HAWK_SERVE).round() as i32 {
            1 => Serve::Pies,
            2 => Serve::Milk,
            _ => return None,
        };
        Some((serve, params.get(HAWK_SERVE_T)))
    }

    /// Pies from a crate in the arms, milk otherwise.
    pub(crate) fn for_person(params: &AnimationParams) -> Serve {
        if params.get(HOLDING_LOAD) > 0.5 {
            Serve::Pies
        } else {
            Serve::Milk
        }
    }
}

/// Whether the hands are too full to cup one at the mouth.
pub fn hands_full(params: &AnimationParams) -> bool {
    [HOLDING_LOAD, HOLDING_PAILS, CARRYING_WATER]
        .iter()
        .any(|&p| params.get(p) > 0.5)
}

/// What the right hand holds a serve `t` seconds in: the pie, the measure.
pub(crate) fn in_hand(playing: Option<(Serve, f32)>) -> [bool; 2] {
    let within = |t: f32, (a, b): (f32, f32)| t >= a && t < b;
    match playing {
        Some((Serve::Pies, t)) => [within(t, PIE_HELD), false],
        Some((Serve::Milk, t)) => [false, within(t, MEASURE_HELD)],
        None => [false, false],
    }
}

/// Play the cry and the serve on the game's triggers.
pub(crate) fn play_hawk(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, Option<&mut AnimationParams>)>,
) {
    for t in triggers.read() {
        let serving = match t.name.as_str() {
            "cry_wares" => false,
            "serve_wares" => true,
            _ => continue,
        };
        let Ok((mut animator, mut params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        let (clip, fade) = if serving {
            let serve = params.as_deref().map_or(Serve::Milk, Serve::for_person);
            if let Some(params) = params.as_mut() {
                params.set(HAWK_SERVE, serve as i32 as f32);
                params.set(HAWK_SERVE_T, 0.0);
            }
            let clip = match serve {
                Serve::Pies => SERVE_CLIPS[0],
                Serve::Milk => SERVE_CLIPS[1],
            };
            (clip, (0.3, 0.45))
        } else {
            let laden = params.as_deref().is_some_and(hands_full);
            (CRY_CLIPS[laden as usize], (0.2, 0.4))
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

/// Run the serve's clock and say what is in hand.
pub(crate) fn ease_hawk(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let playing = Serve::playing(&params);
        if playing.is_none() && params.get(HOLDING_PIE) == 0.0 && params.get(HOLDING_MEASURE) == 0.0
        {
            continue;
        }
        let dt = time.delta_for(local);
        let playing = playing.and_then(|(serve, t)| {
            let t = t + dt;
            if t < SERVE_SECS {
                set(&mut params, HAWK_SERVE_T, t);
                Some((serve, t))
            } else {
                set(&mut params, HAWK_SERVE, 0.0);
                set(&mut params, HAWK_SERVE_T, 0.0);
                None
            }
        });
        let [pie, measure] = in_hand(playing);
        set(&mut params, HOLDING_PIE, if pie { 1.0 } else { 0.0 });
        set(
            &mut params,
            HOLDING_MEASURE,
            if measure { 1.0 } else { 0.0 },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::humanoid::WARE_HANDED;

    #[test]
    fn the_pie_is_in_hand_from_the_crate_till_the_buyer_takes_it() {
        let mut p = AnimationParams::default();
        assert_eq!(Serve::for_person(&p), Serve::Milk);
        assert!(!hands_full(&p));
        p.set(HOLDING_LOAD, 1.0);
        assert_eq!(Serve::for_person(&p), Serve::Pies);
        assert!(hands_full(&p));
        assert_eq!(in_hand(Some((Serve::Pies, 0.2))), [false, false]);
        assert_eq!(in_hand(Some((Serve::Pies, WARE_HANDED))), [true, false]);
        assert_eq!(in_hand(Some((Serve::Pies, 3.2))), [false, false]);
        assert_eq!(in_hand(Some((Serve::Milk, 2.0))), [false, true]);
        assert_eq!(in_hand(None), [false, false]);
    }
}
