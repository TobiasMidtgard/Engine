//! An evening at the inn ([`crate::build::humanoid`]'s `toast`, `sing`, `drunk`, `cheer`,
//! `brawl` and `knocked_down`, and the `punch` and `flinch` triggers): the layers ease in and
//! out, a cup comes into the hand of anyone drinking, a brawler takes the boxer's guard and
//! throws punches in turn (jab, cross, hook, uppercut), takes a punch on the face, and goes
//! down when knocked down.

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    BRAWL, CHEER, DRUNK, FLINCH_CLIP, HOLDING_CUP, INN, KNOCKED_DOWN, KNOCKED_OUT, PUNCHES, SING,
    STOCKS, STOCKS_FLINCH_CLIP, TOAST,
};
use crate::merry::EASE;

/// The parameters a brawl's own ones raise while they are up: the guard (`guarding`), and the
/// floor (`downed`) gone down to by a knockout ([`KNOCKED_OUT`]) rather than the collapse.
const MIRRORS: [(&str, &str); 3] = [
    (BRAWL, "guarding"),
    (KNOCKED_DOWN, "downed"),
    (KNOCKED_DOWN, KNOCKED_OUT),
];

/// Whether someone at the inn has a cup in hand: drinking (drunk at all), toasting or
/// singing, and not fighting, cheering a fight or down.
pub fn holds_cup(p: &AnimationParams) -> bool {
    (p.get(DRUNK) > 0.05 || p.get(TOAST) > 0.5 || p.get(SING) > 0.5)
        && p.get(BRAWL) < 0.5
        && p.get(CHEER) < 0.5
        && p.get(KNOCKED_DOWN) < 0.5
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

/// Ease the inn's layers toward the game's parameters, and raise the guard and the floor
/// while a brawl's are up (set as they change, so others may still set them).
pub(crate) fn ease_inn(
    time: Res<Time>,
    mut q: Query<(Entity, &mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
    mut last: Local<HashMap<Entity, [bool; 3]>>,
) {
    for (e, mut params, local) in &mut q {
        let dt = time.delta_for(local);
        let k = 1.0 - (-dt / EASE).exp();
        for (game, eased) in INN {
            let want = params.get(game).clamp(0.0, 1.0);
            ease(&mut params, eased, want, k);
        }
        let cup = if holds_cup(&params) { 1.0 } else { 0.0 };
        ease(&mut params, HOLDING_CUP, cup, k);
        let on = MIRRORS.map(|(game, _)| params.get(game) > 0.5);
        let was = last.get(&e).copied().unwrap_or([false; 3]);
        if on != was {
            for (i, (_, mirror)) in MIRRORS.iter().enumerate() {
                if on[i] != was[i] {
                    params.set(mirror, if on[i] { 1.0 } else { 0.0 });
                }
            }
            if on == [false; 3] {
                last.remove(&e);
            } else {
                last.insert(e, on);
            }
        }
    }
}

/// How long after the swing starts a punch lands, s: a `flinch` (sent with the other's
/// `punch`) waits this long.
pub const LANDS_AFTER: f32 = 0.18;

/// Play a brawler's punches (one after another of [`PUNCHES`]) and, as it lands, the punch it
/// takes ([`FLINCH_CLIP`]) over its graph.
pub(crate) fn play_brawls(
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, Option<&AnimationParams>)>,
    mut thrown: Local<HashMap<Entity, usize>>,
    mut landing: Local<Vec<(Entity, f32)>>,
) {
    let dt = time.delta_secs();
    let mut play: Vec<(Entity, &str, f32, f32)> = Vec::new();
    landing.retain_mut(|(e, left)| {
        *left -= dt;
        if *left <= 0.0 {
            play.push((*e, FLINCH_CLIP, 0.03, 0.2));
        }
        *left > 0.0
    });
    for t in triggers.read() {
        match t.name.as_str() {
            "punch" => {
                let n = thrown.entry(t.entity).or_default();
                *n += 1;
                play.push((t.entity, PUNCHES[(*n - 1) % PUNCHES.len()], 0.06, 0.2));
            }
            "flinch" => landing.push((t.entity, LANDS_AFTER)),
            _ => {}
        }
    }
    for (e, clip, fade_in, fade_out) in play {
        let Ok((mut animator, params)) = q.get_mut(e) else {
            continue;
        };
        // In the stocks only the face can turn from it.
        let clip = if clip == FLINCH_CLIP && params.is_some_and(|p| p.get(STOCKS) > 0.5) {
            STOCKS_FLINCH_CLIP
        } else {
            clip
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, fade_in, fade_out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cup_is_in_hand_while_drinking_but_not_in_a_fight() {
        let mut p = AnimationParams::default();
        assert!(!holds_cup(&p));
        p.set(DRUNK, 0.3);
        assert!(holds_cup(&p));
        p.set(BRAWL, 1.0);
        assert!(!holds_cup(&p));
        p.set(BRAWL, 0.0);
        p.set(CHEER, 1.0);
        assert!(!holds_cup(&p));
        let mut p = AnimationParams::default();
        p.set(SING, 1.0);
        assert!(holds_cup(&p));
    }
}
