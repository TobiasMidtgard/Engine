//! Weddings and funerals ([`crate::build::humanoid`]'s `carry_coffin`, `bow`, `arm_in_arm` and
//! `hold_hands`, and the `lift`, `set_down`, `lower`, `give_ring`, `cheer`, `toast` and grain
//! `throw` triggers): the layers ease in and out, each trigger plays its overlay, and the
//! module works out the sides the game does not say.
//!
//! * **Which shoulder.** Four bearers stand round the coffin, so its middle is the middle of
//!   the bearers near one another: a bearer with that middle on its right carries on the right
//!   shoulder. The bearers lifting together on one frame are grouped the same way.
//! * **Arm in arm.** Two walking arm in arm within reach: the one with the other on its right
//!   slips its right hand through their arm; the other crooks its left arm for it.
//! * **The ring.** On `give_ring` the giver's right hand and the other's left meet between
//!   them at the chest for [`RING_SECS`], a ring in the giver's fingers; the hands held
//!   otherwise are placed in [`crate::merry`].

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    ARM_IN_ARM, BEARING_LEFT, BEARING_RIGHT, CARRY, CARRY_COFFIN, CHEER, CHEER_ONCE_CLIP,
    GRAIN_CLIP, HOLDING_RING, LIFT_LEFT_CLIP, LIFT_RIGHT_CLIP, LINKED_LEFT, LINKED_RIGHT,
    LOWER_CLIP, RAISING_CUP, RING_SECS, RITES, SET_DOWN_LEFT_CLIP, SET_DOWN_RIGHT_CLIP, SKIP,
    TOAST_ONCE_CLIP, TOAST_SECS,
};
use crate::ik::{Limb, rest_hinge, to_model, two_bone_live};
use crate::market::throws_a_pelt;
use crate::merry::EASE;

/// Bearers this near one another carry the same coffin (m).
pub const BEARERS_M: f64 = 2.6;
/// Two arm in arm this near walk together (m).
pub const LINK_M: f64 = 1.2;

/// What the rites keep between frames: things in hand, the side each bearer carries on, and
/// the rings being given.
#[derive(Resource, Default)]
pub(crate) struct Rites {
    /// A cup raised for a toast (true) or a ring (false), and for how long so far (s).
    held: HashMap<Entity, (bool, f32)>,
    coffin_left: HashMap<Entity, bool>,
    rings: HashMap<Entity, f32>,
}

impl Rites {
    /// How far into giving a ring `e` is (s), if it is.
    pub(crate) fn ring(&self, e: Entity) -> Option<f32> {
        self.rings.get(&e).copied()
    }
}

/// Whether a `throw` casts grain: from empty hands, not jeering at the stocks, not a bucket
/// or a skipped stone.
pub fn casts_grain(p: &AnimationParams) -> bool {
    !throws_a_pelt(p) && p.get(CARRY) < 0.05 && p.get(SKIP) < 0.5
}

/// Which side the middle of `group` (positions) lies from one at `at` facing with `right`
/// its right: `Some(true)` the left; `None` if no one else is near.
pub fn coffin_on_left(at: DVec3, right: DVec3, group: &[DVec3]) -> Option<bool> {
    let near: Vec<DVec3> = group
        .iter()
        .copied()
        .filter(|p| flat(*p - at).length() < BEARERS_M)
        .collect();
    if near.len() < 2 {
        return None;
    }
    let mid = near.iter().copied().sum::<DVec3>() / near.len() as f64;
    let x = flat(mid - at).dot(flat(right));
    (x.abs() > 0.05).then_some(x < 0.0)
}

fn flat(v: DVec3) -> DVec3 {
    DVec3::new(v.x, 0.0, v.z)
}

/// Play the rites' overlays on the game's triggers.
pub(crate) fn play_rites(
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(Entity, &mut Animator, &AnimationParams, &GlobalTransform)>,
    mut rites: ResMut<Rites>,
) {
    let dt = time.delta_secs();
    rites.held.retain(|_, (cup, t)| {
        *t += dt;
        *t < if *cup { TOAST_SECS - 0.1 } else { RING_SECS }
    });
    rites.rings.retain(|_, t| {
        *t += dt;
        *t < RING_SECS
    });
    let fired: Vec<(Entity, String)> = triggers
        .read()
        .map(|t| (t.entity, t.name.clone()))
        .collect();
    if fired.is_empty() {
        return;
    }
    // Everyone who lifts or sets down now, and everyone bearing: the coffins' corners.
    let corners: Vec<DVec3> = q
        .iter()
        .filter(|(e, _, p, _)| {
            p.get(CARRY_COFFIN) > 0.5
                || fired
                    .iter()
                    .any(|(f, n)| f == e && (n == "lift" || n == "set_down"))
        })
        .map(|(_, _, _, gt)| gt.translation())
        .collect();
    for (e, name) in fired {
        let Ok((_, mut animator, params, gt)) = q.get_mut(e) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        let clip = match name.as_str() {
            "lift" | "set_down" => {
                let right = (gt.rotation() * Vec3::X).as_dvec3();
                let left = coffin_on_left(gt.translation(), right, &corners)
                    .or_else(|| rites.coffin_left.get(&e).copied())
                    .unwrap_or(false);
                rites.coffin_left.insert(e, left);
                match (name.as_str(), left) {
                    ("lift", false) => LIFT_RIGHT_CLIP,
                    ("lift", true) => LIFT_LEFT_CLIP,
                    (_, false) => SET_DOWN_RIGHT_CLIP,
                    (_, true) => SET_DOWN_LEFT_CLIP,
                }
            }
            "lower" => LOWER_CLIP,
            "throw" if casts_grain(params) => GRAIN_CLIP,
            // A cheer as a held mood is the inn's; as a trigger, one cheer.
            "cheer" if params.get(CHEER) < 0.5 => CHEER_ONCE_CLIP,
            "toast" => {
                rites.held.insert(e, (true, 0.0));
                TOAST_ONCE_CLIP
            }
            "give_ring" => {
                rites.held.insert(e, (false, 0.0));
                rites.rings.insert(e, 0.0);
                continue;
            }
            _ => continue,
        };
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, 0.2, 0.3);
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

/// Ease the rites' layers toward the game's parameters, on the side each bearer's coffin and
/// each arm in arm partner is, and say what is in hand.
pub(crate) fn ease_rites(
    time: Res<Time>,
    mut q: Query<
        (
            Entity,
            &mut AnimationParams,
            &GlobalTransform,
            Option<&LocalTimeScale>,
        ),
        With<Animator>,
    >,
    mut rites: ResMut<Rites>,
) {
    let bearers: Vec<DVec3> = q
        .iter()
        .filter(|(_, p, _, _)| p.get(CARRY_COFFIN) > 0.5)
        .map(|(_, _, gt, _)| gt.translation())
        .collect();
    let linked: Vec<(Entity, DVec3)> = q
        .iter()
        .filter(|(_, p, _, _)| p.get(ARM_IN_ARM) > 0.5)
        .map(|(e, _, gt, _)| (e, gt.translation()))
        .collect();
    for (e, mut params, gt, local) in &mut q {
        let dt = time.delta_for(local);
        let k = 1.0 - (-dt / EASE).exp();
        for (game, eased) in RITES {
            let want = params.get(game).clamp(0.0, 1.0);
            ease(&mut params, eased, want, k);
        }
        let at = gt.translation();
        let right = (gt.rotation() * Vec3::X).as_dvec3();
        // The coffin's side.
        let bearing = params.get(CARRY_COFFIN).clamp(0.0, 1.0);
        let left = if bearing > 0.5 {
            let side = coffin_on_left(at, right, &bearers)
                .or_else(|| rites.coffin_left.get(&e).copied())
                .unwrap_or(false);
            rites.coffin_left.insert(e, side);
            side
        } else {
            rites.coffin_left.get(&e).copied().unwrap_or(false)
        };
        let (r, l) = if left { (0.0, bearing) } else { (bearing, 0.0) };
        ease(&mut params, BEARING_RIGHT, r, k);
        ease(&mut params, BEARING_LEFT, l, k);
        // The partner's side.
        let mut want = (0.0, 0.0);
        if params.get(ARM_IN_ARM) > 0.5 {
            let partner = linked
                .iter()
                .filter(|(o, p)| *o != e && flat(*p - at).length() < LINK_M)
                .min_by(|a, b| flat(a.1 - at).length().total_cmp(&flat(b.1 - at).length()));
            if let Some((_, p)) = partner {
                want = if flat(*p - at).dot(flat(right)) >= 0.0 {
                    (1.0, 0.0)
                } else {
                    (0.0, 1.0)
                };
            }
        }
        ease(&mut params, LINKED_RIGHT, want.0, k);
        ease(&mut params, LINKED_LEFT, want.1, k);
        // In hand.
        let held = rites.held.get(&e).copied();
        for (cup, name) in [(true, RAISING_CUP), (false, HOLDING_RING)] {
            let on = held.is_some_and(|(c, _)| c == cup);
            let want = if on { 1.0 } else { 0.0 };
            if params.get(name) != want {
                params.set(name, want);
            }
        }
    }
}

/// Arm in arm, on the live bodies: the slipped right hand onto the partner's crooked left
/// forearm, wherever their build puts it (after the clips, with the other IK).
pub(crate) fn link_arms(mut q: Query<(Entity, &mut Animator, &GlobalTransform, &AnimationParams)>) {
    let mut crooks: Vec<(Entity, DVec3)> = Vec::new();
    for (e, mut animator, gt, params) in &mut q {
        if params.get(LINKED_LEFT) <= 0.01 || !animator.posed() {
            continue;
        }
        let s = animator.skeleton.clone();
        let (Some(l), Some(h)) = (s.index_of("lower_arm_l"), s.index_of("hand_l")) else {
            continue;
        };
        animator.refresh_model();
        let (elbow, wrist) = (animator.bone_world(gt, l).0, animator.bone_world(gt, h).0);
        let up = (elbow - wrist).length() * 0.12;
        crooks.push((e, elbow.lerp(wrist, 0.5) + DVec3::Y * up));
    }
    if crooks.is_empty() {
        return;
    }
    for (e, mut animator, gt, params) in &mut q {
        let w = params.get(LINKED_RIGHT);
        if w <= 0.01 || !animator.posed() {
            continue;
        }
        let at = gt.translation();
        let Some(&(_, goal)) = crooks
            .iter()
            .filter(|c| c.0 != e && flat(c.1 - at).length() < LINK_M)
            .min_by(|a, b| flat(a.1 - at).length().total_cmp(&flat(b.1 - at).length()))
        else {
            continue;
        };
        let s = animator.skeleton.clone();
        let (Some(u), Some(l), Some(h)) = (
            s.index_of("upper_arm_r"),
            s.index_of("lower_arm_r"),
            s.index_of("hand_r"),
        ) else {
            continue;
        };
        animator.refresh_model();
        let mut edit = animator.edit();
        let limb = Limb {
            weight: w,
            hinge: rest_hinge(&s, u, l, Vec3::Z),
            ..Limb::animated(Vec3::new(0.8, -0.5, 0.4))
        };
        two_bone_live(&mut edit, u, l, h, to_model(gt, goal), limb);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_bearer_carries_on_the_shoulder_toward_the_coffin() {
        // Four round a coffin along +Z at the origin, all facing -Z (right is +X).
        let corners = [
            DVec3::new(-0.42, 0.0, -0.8),
            DVec3::new(0.42, 0.0, -0.8),
            DVec3::new(-0.42, 0.0, 0.8),
            DVec3::new(0.42, 0.0, 0.8),
        ];
        for c in corners {
            let left = coffin_on_left(c, DVec3::X, &corners).unwrap();
            assert_eq!(left, c.x > 0.0, "{c}");
        }
        // Alone: no say.
        assert_eq!(coffin_on_left(corners[0], DVec3::X, &corners[..1]), None);
    }

    #[test]
    fn grain_from_empty_hands_not_jeering() {
        let mut p = AnimationParams::default();
        assert!(casts_grain(&p));
        p.set("jeer", 1.0);
        assert!(!casts_grain(&p));
        p.set("jeer", 0.0);
        p.set(CARRY, 1.0);
        assert!(!casts_grain(&p));
    }
}
