//! Merrymaking on a rest day ([`crate::merry`]): dancing in a ring, piping for it, clapping
//! along, and a child counting at hide and seek with its hands over its eyes. Each is the
//! body above the hips, over whatever the legs do (standing, or the ring's side steps).
//!
//! The game raises [`DANCE`], [`PIPE`], [`CLAP`] and [`COUNT`] as 0 or 1; the module eases
//! its own copies ([`DANCING`], [`PIPING`], [`CLAPPING`], [`COUNTING`]) toward them and the
//! layers follow those. Dancers next to each other in a ring take hands
//! ([`crate::merry::join_hands`]); a piper gets a pipe at the lips ([`crate::tools`]).

use super::*;
use crate::animator::PoseEdit;
use crate::ik::{Limb, rest_hinge, two_bone_live};

/// In a ring dance, 0 or 1 (the game's).
pub const DANCE: &str = "dance";
/// Piping for a dance, 0 or 1 (the game's).
pub const PIPE: &str = "pipe";
/// Clapping along, 0 or 1 (the game's).
pub const CLAP: &str = "clap";
/// Counting at hide and seek, hands over the eyes, 0 or 1 (the game's).
pub const COUNT: &str = "count";
/// The eased copies the layers follow, 0..1 (this module's).
pub const DANCING: &str = "dancing";
pub const PIPING: &str = "piping";
pub const CLAPPING: &str = "clapping";
pub const COUNTING: &str = "counting";

/// The game's parameters and the eased copies, in layer order.
pub const MERRY: [(&str, &str); 4] = [
    (DANCE, DANCING),
    (PIPE, PIPING),
    (CLAP, CLAPPING),
    (COUNT, COUNTING),
];

const CLIPS: [&str; 4] = ["merry_dance", "merry_pipe", "merry_clap", "merry_count"];

/// The lips and the eyes (between them) in the head bone's frame, m, for a body of the
/// humanoid's size.
pub const MOUTH: Vec3 = Vec3::new(0.0, 0.035, -0.105);
pub const EYES: Vec3 = Vec3::new(0.0, 0.095, -0.115);
/// The pipe in the head's frame: from the lips, down and ahead (a recorder's angle), and its
/// length, m.
pub const PIPE_DIR: Vec3 = Vec3::new(0.0, -0.62, -0.785);
pub const PIPE_LENGTH: f32 = 0.32;
/// Where along the pipe each hand holds it (left above, right below), m from the lips.
const PIPE_HANDS: [f32; 2] = [0.11, 0.21];

/// A hand to put somewhere: its wrist (model space), the way its fingers point and its palm
/// faces (model space, unit, square to each other), and the way its elbow points.
#[derive(Clone, Copy)]
pub(super) struct HandGoal {
    pub(super) wrist: Vec3,
    pub(super) fingers: Vec3,
    pub(super) palm: Vec3,
    pub(super) elbow: Vec3,
}

/// The `side` hand bone's model rotation for fingers along `fingers` and the palm facing
/// `palm` (the bone runs down its −Y to the fingers; the left palm faces its +X, the right
/// its −X, as a fist holds a tankard).
pub(super) fn hand_frame(side: usize, fingers: Vec3, palm: Vec3) -> Quat {
    let f = fingers.normalize();
    let p = (palm - f * f.dot(palm)).normalize();
    let x = -p * S[side];
    Quat::from_mat3(&Mat3::from_cols(x, -f, x.cross(-f))).normalize()
}

/// The pose from `p` (rotations of the trunk, head and arms), with each arm of `goals` put
/// where it says by IK (given the posed bones' model frames): the local transforms of the
/// bones from the spine up.
pub(super) fn solved(
    s: &Skeleton,
    p: &mut PoseBuilder,
    goals: impl Fn(&[Xf]) -> [Option<HandGoal>; 2],
) -> Vec<(&'static str, Xf)> {
    let out = p.take();
    let mut local = s.rest.clone();
    for (bone, x) in &out {
        let i = s.bone(bone);
        local[i].r = x.r;
        if x.t != Vec3::ZERO {
            local[i].t = x.t;
        }
    }
    ik_arms(s, &mut local, goals);
    BONES
        .iter()
        .map(|&name| {
            let mut x = local[s.bone(name)];
            x.t = Vec3::ZERO;
            (name, x)
        })
        .collect()
}

/// Put each arm of `goals` (given the model frames of `local`) where it says by IK, in place.
pub(super) fn ik_arms(
    s: &Skeleton,
    local: &mut [Xf],
    goals: impl Fn(&[Xf]) -> [Option<HandGoal>; 2],
) {
    let mut model = s.rest_model.clone();
    s.to_model(local, &mut model);
    let goals = goals(&model);
    let mut edit = PoseEdit {
        skeleton: s,
        local,
        model: &mut model,
    };
    for (side, goal) in goals.into_iter().enumerate() {
        let Some(g) = goal else { continue };
        let (upper, lower, hand) = (
            s.bone(UPPER_ARM[side]),
            s.bone(LOWER_ARM[side]),
            s.bone(HAND[side]),
        );
        let hinge = rest_hinge(s, upper, lower, Vec3::Z);
        two_bone_live(
            &mut edit,
            upper,
            lower,
            hand,
            g.wrist,
            Limb::posed(g.elbow, hinge),
        );
        edit.set_model_rotation(hand, hand_frame(side, g.fingers, g.palm));
    }
}

/// The bones the clips key.
const BONES: [&str; 12] = [
    "spine",
    "chest",
    "neck",
    "head",
    "clavicle_l",
    "clavicle_r",
    "upper_arm_l",
    "upper_arm_r",
    "lower_arm_l",
    "lower_arm_r",
    "hand_l",
    "hand_r",
];

/// A point and a direction in the head bone's frame, to model space.
pub(super) fn from_head(s: &Skeleton, model: &[Xf], p: Vec3) -> Vec3 {
    let k = body_scale(s);
    model[s.bone("head")].transform_point(p * k)
}

pub(super) fn head_dir(s: &Skeleton, model: &[Xf], d: Vec3) -> Vec3 {
    model[s.bone("head")].r * d
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![dance(s), pipe(s), clap(s), count(s)]
}

/// Dancing a branle: the arms down and out to the sides for the neighbours' hands, the hands
/// half closed, the chest lifting and the head bobbing with each step (two a second).
fn dance(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn(CLIPS[0], 1.0, 31, true, |ph| {
        let beat = cycle(ph * 2.0);
        let mut p = PoseBuilder::new(s);
        spine(
            &mut p,
            [-1.0 - 1.5 * beat, -1.0 - 1.0 * beat, 1.0, -4.0 + 3.0 * beat],
            [0.0; 4],
            [0.0, 0.0, 0.0, 2.0 * cycle_sin(ph)],
        );
        for side in 0..2 {
            arm(
                &mut p,
                side,
                Arm {
                    flex: 10.0,
                    twist: -10.0,
                    abduct: 22.0 + 2.0 * beat,
                    elbow: 22.0 - 4.0 * beat,
                    wrist: -6.0,
                    protract: 2.0,
                    elevate: 1.0 * beat,
                },
            );
        }
        p.take()
    })
    .with_curve("grip", 2, |_| 0.55)
}

/// Piping: the pipe at the lips held in both hands (left above), the elbows out, the head
/// bobbing gently on the beat and the trunk swaying slowly side to side.
fn pipe(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn(CLIPS[1], 2.0, 61, true, |ph| {
        let beat = cycle(ph * 4.0);
        let sway = cycle_sin(ph);
        let mut p = PoseBuilder::new(s);
        spine(
            &mut p,
            [1.0, 2.0, -4.0, -6.0 - 2.5 * beat],
            [3.0 * sway, 3.0 * sway, 0.0, 0.0],
            [2.0 * sway, 2.0 * sway, -sway, 0.0],
        );
        solved(s, &mut p, |model| {
            let lips = from_head(s, model, MOUTH);
            let along = head_dir(s, model, PIPE_DIR).normalize();
            let up = head_dir(s, model, Vec3::Y);
            let over = (up - along * along.dot(up)).normalize();
            let k = body_scale(s);
            [0, 1].map(|side| {
                let out = head_dir(s, model, Vec3::X * S[side]);
                let grip = lips + along * PIPE_HANDS[side] * k;
                // From the side, the palm toward the pipe and the fingers across the top of it.
                let fingers = (-out * 0.85 + over * 0.25 + along * 0.2).normalize();
                Some(HandGoal {
                    wrist: grip + (out * 0.07 - over * 0.03) * k,
                    fingers,
                    palm: (-out * 0.4 + over).normalize(),
                    elbow: (out * 0.8 + Vec3::NEG_Y * 0.6).normalize(),
                })
            })
        })
    })
    .with_curve("grip", 2, |_| 0.25)
}

/// How far apart the wrists are through a clap (`ph` over one clap), m: together at 0,
/// apart between.
fn clap_gap(ph: f32) -> f32 {
    let together = bump(ph, 0.0, 0.11);
    0.05 + 0.2 * (1.0 - together)
}

/// Clapping along, twice a second: the hands meet palm to palm in front of the chest, the
/// head nodding with them.
fn clap(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn(CLIPS[2], 1.0, 61, true, |ph| {
        let beat = bump(ph * 2.0, 0.0, 0.15);
        let mut p = PoseBuilder::new(s);
        spine(
            &mut p,
            [0.0, -2.0 * beat, -2.0, -3.0 - 5.0 * beat],
            [0.0; 4],
            [0.0; 4],
        );
        solved(s, &mut p, |model| {
            let k = body_scale(s);
            let chest = model[s.bone("chest")];
            let gap = clap_gap(ph * 2.0);
            let meet = chest.transform_point(Vec3::new(0.0, 0.05 + 0.02 * beat, -0.3) * k);
            let fingers = (chest.r * Vec3::new(0.0, 0.55, -0.83)).normalize();
            [0, 1].map(|side| {
                let out = chest.r * Vec3::X * S[side];
                Some(HandGoal {
                    wrist: meet + out * gap * 0.5 * k - fingers * 0.06 * k,
                    fingers,
                    palm: -out,
                    elbow: (out * 0.75 + Vec3::NEG_Y * 0.65).normalize(),
                })
            })
        })
    })
    .with_curve("open", 2, |_| 1.0)
}

/// Counting at hide and seek: the head bowed, a hand flat over each eye, the head nodding
/// once a count.
fn count(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn(CLIPS[3], 2.0, 61, true, |ph| {
        let nod = bump(ph * 2.0, 0.2, 0.12);
        let mut p = PoseBuilder::new(s);
        spine(
            &mut p,
            [-6.0, -6.0, -8.0, -12.0 - 6.0 * nod],
            [0.0; 4],
            [0.0; 4],
        );
        solved(s, &mut p, |model| {
            let k = body_scale(s);
            let up = head_dir(s, model, Vec3::Y);
            let back = head_dir(s, model, Vec3::Z);
            [0, 1].map(|side| {
                let out = head_dir(s, model, Vec3::X * S[side]);
                let eye = from_head(s, model, EYES + Vec3::X * S[side] * 0.015);
                // Fingers up and a little in across the brow, the palm on the eye.
                let fingers = (up - out * 0.45).normalize();
                Some(HandGoal {
                    wrist: eye - back * 0.05 * k - fingers * 0.085 * k,
                    fingers,
                    palm: back,
                    elbow: (out * 0.5 + Vec3::NEG_Y * 0.8 + Vec3::NEG_Z * 0.3).normalize(),
                })
            })
        })
    })
    .with_curve("open", 2, |_| 1.0)
}

/// The merrymaking over `base`, each weighted by its eased parameter: everything above the
/// hips.
pub(super) fn layer(base: NodeDef) -> NodeDef {
    MERRY
        .iter()
        .zip(CLIPS)
        .fold(base, |base, (&(_, eased), clip)| NodeDef::Layer {
            base: Box::new(base),
            overlay: Box::new(NodeDef::clip(clip)),
            mask: BoneMaskDef {
                bones: vec!["spine".into()],
                include_children: true,
            },
            weight: Weight::param(eased),
            additive: false,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;

    fn posed(s: &Skeleton, clip: &AnimationClip, secs: f32) -> Vec<Xf> {
        let mut local = s.rest.clone();
        clip.sample(secs, &ClipBinding::new(clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    #[test]
    fn clapping_hands_meet_in_front_of_the_chest_twice_a_second_and_part_between() {
        let s = super::super::skeleton();
        let clip = clap(&s);
        let (l, r) = (s.bone("hand_l"), s.bone("hand_r"));
        for (secs, near) in [(0.0, true), (0.25, false), (0.5, true), (0.75, false)] {
            let m = posed(&s, &clip, secs);
            let gap = (m[l].t - m[r].t).length();
            if near {
                assert!(gap < 0.08, "together at {secs} s: {gap} m");
                let chest = m[s.bone("chest")].t;
                assert!(m[r].t.z < chest.z - 0.15, "in front: {}", m[r].t);
            } else {
                assert!(gap > 0.18, "apart at {secs} s: {gap} m");
            }
        }
    }

    #[test]
    fn a_piper_holds_the_pipe_at_the_lips_in_both_hands() {
        let s = super::super::skeleton();
        let clip = pipe(&s);
        for secs in [0.0, 0.6, 1.3] {
            let m = posed(&s, &clip, secs);
            let lips = from_head(&s, &m, MOUTH);
            let along = head_dir(&s, &m, PIPE_DIR).normalize();
            for side in 0..2 {
                let w = m[s.bone(HAND[side])].t;
                let d = w - lips;
                let off_axis = (d - along * along.dot(d)).length();
                assert!(off_axis < 0.09, "wrist {side} {off_axis} m off the pipe");
                assert!(
                    along.dot(d) > 0.03 && along.dot(d) < PIPE_LENGTH,
                    "wrist {side} along the pipe: {}",
                    along.dot(d)
                );
            }
        }
    }

    #[test]
    fn a_counting_child_covers_its_eyes_with_its_hands() {
        let s = super::super::skeleton();
        let clip = count(&s);
        let m = posed(&s, &clip, 0.4);
        let eyes = from_head(&s, &m, EYES);
        for side in 0..2 {
            let w = m[s.bone(HAND[side])].t;
            // The wrist below and before the eye, the fingers up over it.
            let tip = m[s.bone(HAND[side])].transform_point(Vec3::new(0.0, -0.17, 0.0));
            assert!(
                (w - eyes).length() < 0.16,
                "wrist {side} at {w}, eyes {eyes}"
            );
            assert!(tip.y > w.y + 0.08, "fingers up: {tip} from {w}");
            assert!(
                tip.z < eyes.z,
                "fingers before the face: {tip}, eyes {eyes}"
            );
        }
    }
}
