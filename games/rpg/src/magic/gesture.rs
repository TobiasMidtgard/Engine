//! The hero's casting arm. While a spell gathers, while its key is held and for a moment after
//! it leaves, the casting hand is out toward what is aimed at (the right hand; the left for a
//! cast asked of the off hand); a spell cast on oneself brings the hand in to the chest. The
//! body turns to the aim while the arm is out.
//!
//! The hero's pose is the movement module's (its own rig writes the `SkeletonPose` every
//! `Update`); this bends one arm of that pose afterwards (`PostUpdate`), eased in and out, and
//! the character module reaches the person's own arm to where the pose's hand is. The spell
//! leaves the raised palm: magic sends an off-hand cast from the pose's left hand, and the
//! caster's own hand ([`MagicCaster::hand`]) is kept where the right palm is held out.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::animation::SkeletonPose;
use engine_magic::player::{CastInput, SpellBar};
use engine_magic::{CastOutcome, CastType, Casting, MagicCaster, SpellCast};

use crate::flow::{self, hero};

/// Seconds the arm stays out after a cast has left the hand.
const LINGER_SECS: f32 = 0.45;
/// How fast the arm goes out and comes back, a second.
const OUT_RATE: f32 = 11.0;
const BACK_RATE: f32 = 5.0;
/// How far out the hand is held, as a share of the arm's length (short of straight).
const REACH: f32 = 0.9;
/// The palm, past the wrist along the forearm, m.
const PALM_M: f32 = 0.09;

/// The casting arm's state, on the hero.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
pub struct CastArm {
    /// 0: at rest; 1: out.
    pub weight: f32,
    /// Seconds it still stays out.
    pub linger: f32,
    /// The hand is at the chest (a spell on oneself), not out at the aim.
    pub inward: bool,
    /// The left arm (the off hand), not the right.
    pub left: bool,
}

/// Where the hand goes, in the body's own frame (facing −Z, +X to its right): out from the
/// shoulder along the aim (kept from pointing at the sky or the feet), or in front of the
/// breastbone.
fn hand_target(shoulder: Vec3, aim: Vec3, arm_m: f32, left: bool, inward: bool) -> Vec3 {
    // Toward the body's middle from this shoulder.
    let mid = if left { Vec3::X } else { Vec3::NEG_X };
    if inward {
        return shoulder + mid * 0.17 + Vec3::NEG_Z * 0.2 - Vec3::Y * 0.16;
    }
    let flat = aim.with_y(0.0).normalize_or(Vec3::NEG_Z);
    // An aim behind the body is not reached for: the arm goes out ahead.
    let flat = if flat.z > -0.2 { Vec3::NEG_Z } else { flat };
    let up = aim.normalize_or(flat).y.clamp(-0.45, 0.6);
    let aim = (flat + Vec3::Y * up).normalize_or(flat);
    shoulder + aim * arm_m * REACH + mid * 0.05
}

/// A two-bone reach from `a` toward `c` with bones `l1` and `l2`: where the middle joint and
/// the end come to, the middle joint bent toward `pole`.
fn two_bone(a: Vec3, c: Vec3, l1: f32, l2: f32, pole: Vec3) -> (Vec3, Vec3) {
    let to = c - a;
    let d = to.length().clamp((l1 - l2).abs() + 1e-4, l1 + l2 - 1e-4);
    let axis = to.normalize_or(Vec3::NEG_Z);
    let along = (l1 * l1 - l2 * l2 + d * d) / (2.0 * d);
    let out = (l1 * l1 - along * along).max(0.0).sqrt();
    let perp = (pole - axis * pole.dot(axis)).normalize_or(Vec3::NEG_Y);
    (a + axis * along + perp * out, a + axis * d)
}

/// One arm's bones in a pose: upper arm, forearm, hand.
fn arm_bones(pose: &SkeletonPose, left: bool) -> Option<(usize, usize, usize)> {
    let s = if left { "l" } else { "r" };
    let (u, f, h) = (
        pose.index_of(&format!("upper_arm_{s}"))?,
        pose.index_of(&format!("lower_arm_{s}"))?,
        pose.index_of(&format!("hand_{s}"))?,
    );
    let n = pose.bones.len();
    (u < n && f < n && h < n).then_some((u, f, h))
}

/// Where the right palm is when it is held out straight ahead, in the body's own frame: where
/// a spell leaves the hand.
pub fn palm_out(pose: &SkeletonPose) -> Option<Vec3> {
    let (u, f, h) = arm_bones(pose, false)?;
    let b = &pose.bones;
    let shoulder = b[u].translation;
    let arm =
        (b[f].translation - shoulder).length() + (b[h].translation - b[f].translation).length();
    (arm > 1e-3)
        .then(|| hand_target(shoulder, Vec3::NEG_Z, arm, false, false) + Vec3::NEG_Z * PALM_M)
}

/// Bends one arm of `pose` toward the casting gesture by `weight` (0: as it was; 1: the hand
/// at its place). False when the pose has no such arm.
pub fn raise(pose: &mut SkeletonPose, left: bool, aim: Vec3, inward: bool, weight: f32) -> bool {
    let Some((u, f, h)) = arm_bones(pose, left) else {
        return false;
    };
    let (shoulder, elbow, wrist) = (
        pose.bones[u].translation,
        pose.bones[f].translation,
        pose.bones[h].translation,
    );
    let (l1, l2) = ((elbow - shoulder).length(), (wrist - elbow).length());
    if l1 < 1e-3 || l2 < 1e-3 {
        return false;
    }
    let w = weight.clamp(0.0, 1.0);
    // Eased both ends: the hand neither jumps off the hip nor stops dead.
    let w = w * w * (3.0 - 2.0 * w);
    let target = hand_target(shoulder, aim, l1 + l2, left, inward);
    // The elbow down and a little out, behind the hand.
    let pole = Vec3::new(if left { -0.45 } else { 0.45 }, -0.85, 0.3);
    let (new_elbow, new_wrist) = two_bone(shoulder, target, l1, l2, pole);
    let swing = |from: Vec3, to: Vec3| {
        Quat::from_rotation_arc(from.normalize_or(Vec3::NEG_Y), to.normalize_or(Vec3::NEG_Y))
    };
    let upper = swing(elbow - shoulder, new_elbow - shoulder);
    let lower = swing(wrist - elbow, new_wrist - new_elbow);
    let b = &mut pose.bones;
    b[u].rotation = b[u].rotation.slerp(upper * b[u].rotation, w);
    b[f].rotation = b[f].rotation.slerp(lower * b[f].rotation, w);
    b[f].translation = elbow.lerp(new_elbow, w);
    // The hand goes with the forearm.
    b[h].rotation = b[h].rotation.slerp(lower * b[h].rotation, w);
    b[h].translation = wrist.lerp(new_wrist, w);
    true
}

/// The arm's weight a step on: out fast, back slower.
fn eased(weight: f32, out: bool, dt: f32) -> f32 {
    let (goal, rate) = if out {
        (1.0, OUT_RATE)
    } else {
        (0.0, BACK_RATE)
    };
    let k = 1.0 - (-rate * dt.max(0.0)).exp();
    let w = weight + (goal - weight) * k;
    if (w - goal).abs() < 0.01 { goal } else { w }
}

/// Moves the hero's casting arm (`PostUpdate`, over the pose the movement module wrote).
pub fn cast_arm(world: &mut World, mut casts: Local<MessageCursor<SpellCast>>) {
    let Some(h) = hero(world) else { return };
    // A cast that just left keeps the arm out a moment.
    let mut released = None;
    if let Some(m) = world.get_resource::<Messages<SpellCast>>() {
        for c in casts.read(m) {
            if c.caster == h && c.outcome == CastOutcome::Released {
                released = Some(c.spell.cast == CastType::OnSelf);
            }
        }
    }
    let Some(caster) = world.get::<MagicCaster>(h) else {
        return;
    };
    // The spell leaves where the right palm is held out.
    let hand = caster.hand;
    if let Some(palm) = world.get::<SkeletonPose>(h).and_then(palm_out)
        && palm.distance(hand) > 0.01
        && let Some(mut c) = world.get_mut::<MagicCaster>(h)
    {
        c.hand = palm;
    }
    let Some(caster) = world.get::<MagicCaster>(h) else {
        return;
    };
    let mut left = caster.off_hand;
    // (out, inward) while a spell gathers or its key is held.
    let mut want = None;
    if let Some(c) = world.get::<Casting>(h) {
        left |= c.off_hand;
        want = Some(c.spell.cast == CastType::OnSelf);
    } else if let Some(known) = world.get::<SpellBar>(h).and_then(|b| {
        let slot = b.held?.slot;
        b.slots.get(slot).copied().flatten()
    }) {
        want = Some(
            caster
                .grimoire
                .get(known)
                .is_some_and(|k| k.design.cast == CastType::OnSelf),
        );
    }
    let dt = world.resource::<Time>().delta_secs();
    let was = world.get::<CastArm>(h).copied();
    let mut arm = was.unwrap_or_default();
    if let Some(inward) = released {
        arm.linger = LINGER_SECS;
        arm.inward = inward;
        arm.left = left;
    }
    match want {
        // A new gesture takes the arm over once the last has come most of the way back.
        Some(inward) if arm.weight < 0.35 || arm.left == left => {
            arm.inward = inward;
            arm.left = left;
        }
        Some(_) => {}
        None => arm.linger = (arm.linger - dt).max(0.0),
    }
    let out = want.is_some() || arm.linger > 0.0;
    arm.weight = eased(arm.weight, out, dt);
    if was != Some(arm) && (arm.weight > 0.0 || was.is_some()) {
        world.entity_mut(h).insert(arm);
    }
    if arm.weight <= 0.0 {
        return;
    }

    let aim = world
        .get::<CastInput>(h)
        .and_then(|i| i.ray)
        .map(|(_, d)| d)
        .unwrap_or_else(|| flow::facing(world, h));
    // The body turns to what it casts at.
    if out && !arm.inward && aim.with_y(0.0).length() > 0.2 {
        flow::face(world, h, aim);
    }
    // The aim in the body's own frame.
    let turn = world
        .get::<Transform>(h)
        .map_or(Quat::IDENTITY, |t| t.rotation);
    let aim = turn.inverse() * aim;
    if let Some(mut pose) = world.get_mut::<SkeletonPose>(h) {
        raise(&mut pose, arm.left, aim, arm.inward, arm.weight);
    }
}

pub fn register(app: &mut App) {
    app.add_systems(PostUpdate, cast_arm);
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use engine::world::animation::BonePose;

    use super::*;

    /// A left arm hanging at the side: shoulder, elbow 0.3 m under it, wrist 0.26 m further.
    fn hanging() -> SkeletonPose {
        arms(&["l"])
    }

    fn arms(sides: &[&str]) -> SkeletonPose {
        let mut names = Vec::new();
        let mut parents = Vec::new();
        let mut bones = Vec::new();
        for s in sides {
            let x = if *s == "l" { -0.2 } else { 0.2 };
            let first = bones.len() as u16;
            for (i, (name, y)) in [("upper_arm", 1.4), ("lower_arm", 1.1), ("hand", 0.84)]
                .into_iter()
                .enumerate()
            {
                names.push(format!("{name}_{s}"));
                parents.push((i > 0).then(|| first + i as u16 - 1));
                bones.push(BonePose {
                    translation: Vec3::new(x, y, 0.0),
                    ..Default::default()
                });
            }
        }
        SkeletonPose {
            names: Arc::from(names),
            parents: Arc::from(parents),
            bones,
        }
    }

    #[test]
    fn a_spell_leaves_where_the_raised_right_palm_is() {
        let mut pose = arms(&["l", "r"]);
        let palm = palm_out(&pose).expect("a right arm");
        assert!(raise(&mut pose, false, Vec3::NEG_Z, false, 1.0));
        let wrist = pose.bones[5].translation;
        // The palm is a hand's length past the raised wrist, ahead of the right shoulder.
        assert!((palm - wrist).length() < PALM_M + 0.01, "{palm} {wrist}");
        assert!(palm.z < wrist.z && palm.x > 0.1, "{palm}");
        // The left arm was left alone, and a pose with no right arm has no palm.
        assert_eq!(pose.bones[2].translation, Vec3::new(-0.2, 0.84, 0.0));
        assert!(palm_out(&hanging()).is_none());
    }

    #[test]
    fn the_hand_goes_out_at_the_aim_and_in_to_the_chest() {
        let shoulder = Vec3::new(-0.2, 1.4, 0.0);
        // Out ahead, a little toward the middle, most of an arm's length from the shoulder.
        let d = hand_target(shoulder, Vec3::NEG_Z, 0.56, true, false) - shoulder;
        assert!(d.z < -0.45 && d.x > 0.0 && d.x < 0.1, "{d}");
        assert!((d.length() - 0.56 * REACH).abs() < 0.03);
        // The right arm mirrors it.
        let r = hand_target(-shoulder.with_y(-1.4), Vec3::NEG_Z, 0.56, false, false);
        assert!((r.x - 0.2 + d.x).abs() < 1e-6, "{r}");
        // Aimed at the sky, the feet or behind, the arm stays within what a shoulder does.
        let up = (hand_target(shoulder, Vec3::Y, 0.56, true, false) - shoulder).normalize();
        assert!(up.y < 0.6 && up.z < -0.5, "{up}");
        let back = (hand_target(shoulder, Vec3::Z, 0.56, true, false) - shoulder).normalize();
        assert!(back.z < -0.9, "{back}");
        // On oneself: in front of the breastbone, below the shoulder.
        let c = hand_target(shoulder, Vec3::NEG_Z, 0.56, true, true) - shoulder;
        assert!(
            c.x > 0.1 && c.y < -0.1 && c.z < -0.1 && c.length() < 0.35,
            "{c}"
        );
    }

    #[test]
    fn a_raised_arm_keeps_its_bones_lengths_and_points_them_down_the_limb() {
        let mut pose = hanging();
        assert!(raise(&mut pose, true, Vec3::NEG_Z, false, 1.0));
        let (s, e, w) = (
            pose.bones[0].translation,
            pose.bones[1].translation,
            pose.bones[2].translation,
        );
        assert!(
            ((e - s).length() - 0.3).abs() < 1e-3,
            "upper arm {}",
            (e - s).length()
        );
        assert!(
            ((w - e).length() - 0.26).abs() < 1e-3,
            "forearm {}",
            (w - e).length()
        );
        // The hand is out ahead at shoulder height, the elbow under and behind it.
        assert!(w.z < -0.45 && (w.y - 1.4).abs() < 0.05, "{w}");
        assert!(e.y < w.y && e.z > w.z, "elbow {e}, wrist {w}");
        // Each bone's −Y runs down its limb, as the skeleton has it.
        let down = |i: usize| pose.bones[i].rotation * Vec3::NEG_Y;
        assert!(down(0).dot((e - s).normalize()) > 0.999);
        assert!(down(1).dot((w - e).normalize()) > 0.999);
        assert!(
            down(2).dot((w - e).normalize()) > 0.999,
            "the hand goes with the forearm"
        );
        // No weight: untouched. The right arm of a pose without one: nothing.
        let mut rest = hanging();
        assert!(raise(&mut rest, true, Vec3::NEG_Z, false, 0.0));
        assert_eq!(rest.bones[2].translation, hanging().bones[2].translation);
        assert!(!raise(&mut rest, false, Vec3::NEG_Z, false, 1.0));
    }

    #[test]
    fn the_arm_goes_out_fast_and_comes_back_slower() {
        let mut out = 0.0;
        let mut steps_out = 0;
        while out < 1.0 {
            out = eased(out, true, 1.0 / 60.0);
            steps_out += 1;
        }
        let mut back = 1.0;
        let mut steps_back = 0;
        while back > 0.0 {
            back = eased(back, false, 1.0 / 60.0);
            steps_back += 1;
        }
        assert!(steps_out < 30, "out in under half a second: {steps_out}");
        assert!(steps_back > steps_out && steps_back < 70, "{steps_back}");
    }
}
