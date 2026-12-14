//! Chores at the door ([`crate::build::humanoid`]'s besom, cloth, axe and armful): the game's
//! `broom`, `sweep`, `lean`, `cloth`, `axe` and `carry_logs` ease their layers in and out, and
//! the `shake_cloth`, `chop`, `gather_logs` and `wave` triggers play over whatever the body
//! is doing.
//!
//! * **Leaning.** `lean` with the besom in hand leans on the besom ([`LEANING_ON_BROOM`]);
//!   without it the lean is still against a wall.
//! * **Waving.** `wave` waves hello with the right hand, or with the left while the right
//!   holds the besom or the axe; the game's own `wave` parameter is untouched.
//! * **In hand.** [`BROOM_IN_HAND`], [`CLOTH_IN_HAND`], [`AXE_IN_HAND`] and [`LOGS_IN_HAND`]
//!   say what [`crate::tools`] draws: the cloth and the axe also through a shake or a stroke
//!   the game sent without the parameter, the logs from when they are gathered up
//!   ([`GATHERED`]) until `carry_logs` drops.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    AXE, BROOM, CARRY_LOGS, CARRYING_LOGS, CHOP_CLIP, CHOP_SECS, CLOTH, GATHER_CLIP, GATHER_SECS,
    GATHERED, HOLDING_AXE, HOLDING_BROOM, HOLDING_CLOTH, LEANING_ON_BROOM, SHAKE_CLOTH_CLIP,
    SHAKE_SECS, SWEEP, SWEEPING, WAVE_HELLO_CLIPS,
};
use crate::merry::EASE;

/// The game's lean (shared with the wall lean).
const LEAN: &str = "lean";

/// What is in the hands (0 or 1, this module's).
pub const BROOM_IN_HAND: &str = "broom_in_hand";
pub const CLOTH_IN_HAND: &str = "cloth_in_hand";
pub const AXE_IN_HAND: &str = "axe_in_hand";
pub const LOGS_IN_HAND: &str = "logs_in_hand";

/// The chore played over the body (1 the shake, 2 the stroke, 3 the gathering; 0 none) and
/// how long it has run (s): kept on the person, this module's.
pub const YARD_CHORE: &str = "yard_chore";
pub const YARD_CHORE_T: &str = "yard_chore_t";

/// A chore played over the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Chore {
    Shake = 1,
    Chop = 2,
    Gather = 3,
}

impl Chore {
    fn secs(self) -> f32 {
        match self {
            Chore::Shake => SHAKE_SECS,
            Chore::Chop => CHOP_SECS,
            Chore::Gather => GATHER_SECS,
        }
    }

    /// The chore under way on a person, and how long so far.
    fn playing(params: &AnimationParams) -> Option<(Chore, f32)> {
        let chore = match params.get(YARD_CHORE).round() as i32 {
            1 => Chore::Shake,
            2 => Chore::Chop,
            3 => Chore::Gather,
            _ => return None,
        };
        Some((chore, params.get(YARD_CHORE_T)))
    }
}

/// Which hand waves: the left while the right is on the besom or the axe.
pub fn waving_hand(params: &AnimationParams) -> usize {
    if params.get(HOLDING_BROOM) > 0.5 || params.get(HOLDING_AXE) > 0.5 {
        0
    } else {
        1
    }
}

/// Play the shake, the stroke, the gathering and the hello on the game's triggers.
pub(crate) fn play_yardwork(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, Option<&mut AnimationParams>)>,
) {
    for t in triggers.read() {
        let chore = match t.name.as_str() {
            "shake_cloth" => Some(Chore::Shake),
            "chop" => Some(Chore::Chop),
            "gather_logs" => Some(Chore::Gather),
            "wave" => None,
            _ => continue,
        };
        let Ok((mut animator, mut params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        let (clip, fade) = match chore {
            Some(Chore::Shake) => (SHAKE_CLOTH_CLIP, (0.25, 0.35)),
            Some(Chore::Chop) => (CHOP_CLIP, (0.15, 0.25)),
            Some(Chore::Gather) => (GATHER_CLIP, (0.3, 0.45)),
            None => (
                WAVE_HELLO_CLIPS[params.as_deref().map_or(1, waving_hand)],
                (0.35, 0.5),
            ),
        };
        if let (Some(chore), Some(params)) = (chore, params.as_mut()) {
            params.set(YARD_CHORE, chore as i32 as f32);
            params.set(YARD_CHORE_T, 0.0);
        }
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, fade.0, fade.1);
        }
    }
}

fn ease(params: &mut Mut<AnimationParams>, name: &str, want: f32, k: f32) {
    let now = params.get(name);
    if want == now {
        return;
    }
    let next = if (want - now).abs() < 0.002 {
        want
    } else {
        now + (want - now) * k
    };
    params.set(name, next);
}

fn set(params: &mut Mut<AnimationParams>, name: &str, v: f32) {
    if params.get(name) != v {
        params.set(name, v);
    }
}

fn on(b: bool) -> f32 {
    if b { 1.0 } else { 0.0 }
}

/// What the hands hold, from the game's parameters and the chore under way.
pub(crate) fn in_hands(params: &AnimationParams, playing: Option<(Chore, f32)>) -> [bool; 4] {
    let up = |p: &str| params.get(p) > 0.5;
    let chore = playing.map(|(c, _)| c);
    [
        up(BROOM),
        up(CLOTH) || chore == Some(Chore::Shake),
        up(AXE) || chore == Some(Chore::Chop),
        up(CARRY_LOGS) || matches!(playing, Some((Chore::Gather, t)) if t >= GATHERED),
    ]
}

/// Ease the chores' layers toward the game's parameters and say what is in hand.
pub(crate) fn ease_yardwork(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    const LAYERS: [&str; 6] = [
        HOLDING_BROOM,
        SWEEPING,
        LEANING_ON_BROOM,
        HOLDING_CLOTH,
        HOLDING_AXE,
        CARRYING_LOGS,
    ];
    const IN_HAND: [&str; 4] = [BROOM_IN_HAND, CLOTH_IN_HAND, AXE_IN_HAND, LOGS_IN_HAND];
    for (mut params, local) in &mut q {
        let playing = Chore::playing(&params);
        let game = |p: &str| params.get(p);
        let idle = playing.is_none()
            && [BROOM, CLOTH, AXE, CARRY_LOGS]
                .iter()
                .all(|&p| game(p) == 0.0)
            && LAYERS.iter().chain(IN_HAND.iter()).all(|&p| game(p) == 0.0);
        if idle {
            continue;
        }
        let broom = game(BROOM).clamp(0.0, 1.0);
        let wants = [
            broom,
            broom * game(SWEEP).clamp(0.0, 1.0),
            broom * game(LEAN).clamp(0.0, 1.0),
            game(CLOTH).clamp(0.0, 1.0),
            game(AXE).clamp(0.0, 1.0),
            game(CARRY_LOGS).clamp(0.0, 1.0),
        ];
        let dt = time.delta_for(local);
        let k = 1.0 - (-dt / EASE).exp();
        // The chore's clock: on with the overlay, cleared at its end.
        let playing = playing.and_then(|(chore, t)| {
            let t = t + dt;
            if t < chore.secs() {
                set(&mut params, YARD_CHORE_T, t);
                Some((chore, t))
            } else {
                set(&mut params, YARD_CHORE, 0.0);
                set(&mut params, YARD_CHORE_T, 0.0);
                None
            }
        });
        for (name, want) in LAYERS.into_iter().zip(wants) {
            ease(&mut params, name, want, k);
        }
        let held = in_hands(&params, playing);
        for (name, h) in IN_HAND.into_iter().zip(held) {
            set(&mut params, name, on(h));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logs_come_into_the_arms_as_they_are_gathered() {
        let mut p = AnimationParams::default();
        assert_eq!(in_hands(&p, None), [false; 4]);
        assert!(!in_hands(&p, Some((Chore::Gather, 0.5)))[3]);
        assert!(in_hands(&p, Some((Chore::Gather, GATHERED + 0.1)))[3]);
        assert!(in_hands(&p, Some((Chore::Chop, 0.1)))[2]);
        p.set(CARRY_LOGS, 1.0);
        assert!(in_hands(&p, None)[3]);
        p.set(HOLDING_BROOM, 0.9);
        assert_eq!(waving_hand(&p), 0);
    }
}
