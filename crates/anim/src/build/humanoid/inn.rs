//! An evening at the inn ([`crate::inn`]): a cup held, a toast with it raised high, singing
//! along, cheering a fight on, a drunk's lolling sway, and a punch landing in a brawl.
//!
//! The game raises [`TOAST`], [`SING`], [`CHEER`] (0 or 1) and [`DRUNK`] (0..1); the module
//! eases its own copies and decides when a cup is in hand ([`HOLDING_CUP`]). A brawler's
//! `brawl` puts it in the boxer's guard and its `punch` and `flinch` triggers play a punch
//! and [`FLINCH_CLIP`] over it; `knocked_down` drops it to the floor.

use super::merry::{HandGoal, from_head, head_dir, solved};
use super::*;

/// Raising a cup in a toast, 0 or 1 (the game's).
pub const TOAST: &str = "toast";
/// Singing along, 0 or 1 (the game's).
pub const SING: &str = "sing";
/// How drunk, 0 (sober) to 1 (very), the game's.
pub const DRUNK: &str = "drunk";
/// Fighting in a brawl, 0 or 1 (the game's): the boxer's guard.
pub const BRAWL: &str = "brawl";
/// Cheering a fight on, 0 or 1 (the game's).
pub const CHEER: &str = "cheer";
/// Knocked down in a brawl, 0 or 1 (the game's): down on the floor.
pub const KNOCKED_DOWN: &str = "knocked_down";
/// The eased copies the layers follow (this module's), 0..1.
pub const TOASTING: &str = "toasting";
pub const SINGING: &str = "singing";
pub const SWAYING: &str = "swaying";
pub const CHEERING: &str = "cheering";
/// A cup in the right hand (drinking at the inn: drunk at all, toasting or singing, and
/// neither fighting, cheering a fight nor down), eased.
pub const HOLDING_CUP: &str = "holding_cup";

/// The game's parameter and the eased copy for those eased straight across.
pub const INN: [(&str, &str); 4] = [
    (TOAST, TOASTING),
    (SING, SINGING),
    (DRUNK, SWAYING),
    (CHEER, CHEERING),
];

/// A punch landing on the face, played over the guard ([`crate::inn`] plays it on `flinch`).
pub const FLINCH_CLIP: &str = "inn_flinch";
/// The punches a brawler throws in turn on `punch`.
pub const PUNCHES: [&str; 4] = ["jab", "cross", "hook", "uppercut"];

const CUP_CLIP: &str = "inn_cup";
const TOAST_CLIP: &str = "inn_toast";
const SING_CLIP: &str = "inn_sing";
const SING_ARM_CLIP: &str = "inn_sing_arm";
const SWAY_CLIP: &str = "inn_sway";
const CHEER_CLIP: &str = "inn_cheer";

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        cup(s),
        toast(s),
        sing(s),
        sing_arm(s),
        sway(s),
        cheer(s),
        flinch(s),
    ]
}

/// The right hand round a cup's handle in front of the belly, thumb up so the cup stands
/// upright, breathing a little.
fn cup(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn(CUP_CLIP, 3.0, 31, true, |ph| {
        let d = cycle_sin(ph);
        let mut p = PoseBuilder::new(s);
        solved(s, &mut p, |model| {
            let k = body_scale(s);
            let chest = model[s.bone("chest")];
            let fwd = chest.r * Vec3::NEG_Z;
            [
                None,
                Some(HandGoal {
                    wrist: chest.transform_point(Vec3::new(0.13, -0.13 + 0.008 * d, -0.27) * k),
                    fingers: fwd,
                    palm: chest.r * Vec3::NEG_X,
                    elbow: (chest.r * Vec3::new(0.35, -1.0, 0.25)).normalize(),
                }),
            ]
        })
    })
    .with_curve("grip", 2, |_| 1.0)
}

/// A toast: the cup up high ahead and to the right, the trunk leaning back a little and the
/// head up, a shout (the face opens its mouth).
fn toast(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn(TOAST_CLIP, 1.6, 33, true, |ph| {
        let lift = 0.5 + 0.5 * cycle_sin(ph);
        let mut p = PoseBuilder::new(s);
        spine(
            &mut p,
            [3.0, 4.0, 2.0, 8.0],
            [0.0; 4],
            [-2.0, -2.0, 0.0, 0.0],
        );
        arm(&mut p, 0, RELAXED);
        solved(s, &mut p, |model| {
            let k = body_scale(s);
            let head = from_head(s, model, Vec3::ZERO);
            let fwd = head_dir(s, model, Vec3::NEG_Z);
            [
                None,
                Some(HandGoal {
                    wrist: head + Vec3::new(0.2, 0.3 + 0.03 * lift, 0.0) * k + fwd * 0.22 * k,
                    fingers: (fwd + Vec3::Y * 0.3).normalize(),
                    palm: Vec3::NEG_X,
                    elbow: Vec3::new(0.9, -0.2, 0.3).normalize(),
                }),
            ]
        })
    })
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("shout", 2, |_| 0.6)
}

/// Singing (added over the trunk): a slow sway side to side, the chin up.
fn sing(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn(SING_CLIP, 3.0, 61, true, |ph| {
        let sway = cycle_sin(ph);
        let mut p = PoseBuilder::new(s);
        spine(
            &mut p,
            [1.0, 1.5, 4.0, 10.0 + 3.0 * cycle(ph * 2.0)],
            [2.0 * sway, 2.0 * sway, 0.0, 0.0],
            [3.0 * sway, 3.0 * sway, 4.0 * sway, 5.0 * sway],
        );
        p.take()
    })
}

/// Singing: the free (left) hand out to the side, open and palm up, sweeping with the tune;
/// the mouth working.
fn sing_arm(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn(SING_ARM_CLIP, 3.0, 61, true, |ph| {
        let sway = cycle_sin(ph);
        let lift = cycle(ph * 2.0);
        let mut p = PoseBuilder::new(s);
        solved(s, &mut p, |model| {
            let k = body_scale(s);
            let chest = model[s.bone("chest")];
            let (out, up, fwd) = (
                chest.r * Vec3::X * S[0],
                chest.r * Vec3::Y,
                chest.r * Vec3::NEG_Z,
            );
            let wrist =
                chest.t + (out * (0.36 + 0.06 * sway) + up * (-0.02 + 0.03 * lift) + fwd * 0.3) * k;
            [
                Some(HandGoal {
                    wrist,
                    fingers: (out * 0.55 + fwd * 0.75 + up * 0.15).normalize(),
                    palm: (up * 0.8 + fwd * 0.2 - out * 0.2).normalize(),
                    elbow: (out * 0.45 + Vec3::NEG_Y * 0.85 + fwd * 0.1).normalize(),
                }),
                None,
            ]
        })
    })
    .with_curve("open", 2, |_| 0.8)
    .with_curve("shout", 2, |ph| 0.3 + 0.25 * bump(ph * 6.0, 0.3, 0.2))
}

/// A drunk's sway (added over everything above the hips): a slow lean round in a loop, the
/// head lolling a beat behind and the shoulders slack.
fn sway(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn(SWAY_CLIP, 3.4, 69, true, |ph| {
        let (x, z) = (cycle(ph), cycle_sin(ph));
        let (hx, hz) = (cycle(ph - 0.15), cycle_sin(ph - 0.15));
        let mut p = PoseBuilder::new(s);
        spine(
            &mut p,
            [
                -2.0 + 2.5 * x,
                -2.0 + 2.0 * x,
                -3.0 + 3.0 * hx,
                -8.0 + 7.0 * hx,
            ],
            [2.0 * z, 0.0, 0.0, 5.0 * hz],
            [4.0 * z, 3.0 * z, 5.0 * hz, 8.0 * hz],
        );
        for side in 0..2 {
            p.rot(CLAVICLE[side], 0.0, 0.0, -4.0 * S[side]);
        }
        p.take()
    })
}

/// Cheering a fight on: both fists up over the shoulders, pumping in turn, shouting.
fn cheer(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn(CHEER_CLIP, 1.2, 37, true, |ph| {
        let mut p = PoseBuilder::new(s);
        let beat = cycle(ph * 2.0);
        spine(
            &mut p,
            [-3.0, -3.0 - 2.0 * beat, 2.0, 4.0 + 3.0 * beat],
            [0.0; 4],
            [0.0; 4],
        );
        solved(s, &mut p, |model| {
            let k = body_scale(s);
            let chest = model[s.bone("chest")];
            let (up, fwd) = (chest.r * Vec3::Y, chest.r * Vec3::NEG_Z);
            [0, 1].map(|side| {
                let pump = 0.5 + 0.5 * cycle(ph + 0.5 * side as f32);
                let out = chest.r * Vec3::X * S[side];
                let shoulder = model[s.bone(UPPER_ARM[side])].t;
                Some(HandGoal {
                    wrist: shoulder
                        + (out * (0.15 + 0.03 * pump) + up * (0.3 + 0.16 * pump) + fwd * 0.12) * k,
                    fingers: (up * 0.9 + fwd * 0.3 - out * 0.15).normalize(),
                    palm: (-out * 0.8 + fwd * 0.4).normalize(),
                    elbow: (out * 0.85 + fwd * 0.35 + Vec3::NEG_Y * 0.25).normalize(),
                })
            })
        })
    })
    .with_curve("fist", 2, |_| 1.0)
    .with_curve("shout", 2, |_| 0.85)
}

/// The bones the flinch keys (the whole guard, so it plays over it as one pose).
const BODY: [&str; 24] = [
    "hips",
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
    "upper_leg_l",
    "upper_leg_r",
    "lower_leg_l",
    "lower_leg_r",
    "foot_l",
    "foot_r",
    "toe_l",
    "toe_r",
    "ponytail_1",
    "ponytail_2",
    "ponytail_3",
];

/// A punch landing on the face, out of the guard: the head snaps back and away, the trunk
/// rocks back over the hips with them sinking a little, the guard flies open, and it all
/// comes back into the guard.
fn flinch(s: &Skeleton) -> AnimationClip {
    let guard = super::guard(s);
    let binding = crate::clip::ClipBinding::new(&guard, s);
    AnimationClip::from_fn(FLINCH_CLIP, 0.8, 25, false, move |ph| {
        let mut local = s.rest.clone();
        guard.sample(ph * 0.8, &binding, &mut local);
        let snap = keyed(ph, &[(0.0, 0.0), (0.12, 1.0), (0.35, 0.7), (1.0, 0.0)]);
        let q = |x: f32, y: f32, z: f32| {
            Quat::from_euler(
                EulerRot::ZXY,
                z.to_radians(),
                x.to_radians(),
                y.to_radians(),
            )
        };
        let turn = |bone: &str, r: Quat, local: &mut Vec<Xf>| {
            if let Some(i) = s.index_of(bone) {
                local[i].r *= r;
            }
        };
        turn("spine", q(6.0 * snap, 0.0, 0.0), &mut local);
        turn("chest", q(8.0 * snap, -6.0 * snap, 0.0), &mut local);
        turn("neck", q(12.0 * snap, -10.0 * snap, 4.0 * snap), &mut local);
        turn("head", q(16.0 * snap, -16.0 * snap, 6.0 * snap), &mut local);
        for side in 0..2 {
            turn(
                UPPER_ARM[side],
                q(-25.0 * snap, 0.0, 12.0 * snap * S[side]),
                &mut local,
            );
            turn(LOWER_ARM[side], q(-30.0 * snap, 0.0, 0.0), &mut local);
        }
        if let Some(h) = s.index_of("hips") {
            local[h].t.y -= 0.03 * snap * body_scale(s);
            local[h].t.z += 0.04 * snap * body_scale(s);
        }
        BODY.iter()
            .filter_map(|&name| {
                let i = s.index_of(name)?;
                let mut x = local[i];
                if name != "hips" {
                    x.t = Vec3::ZERO;
                }
                Some((name, x))
            })
            .collect()
    })
    .with_curve("fist", 2, |_| 1.0)
    .with_curve("effort", 2, |ph| bump(ph, 0.15, 0.15))
}

fn layer(base: NodeDef, clip: &str, bones: &[&str], weight: &str, additive: bool) -> NodeDef {
    NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(NodeDef::clip(clip)),
        mask: BoneMaskDef {
            bones: bones.iter().map(|b| b.to_string()).collect(),
            include_children: true,
        },
        weight: Weight::param(weight),
        additive,
    }
}

/// The inn's layers over `base`: a drunk's sway added over the trunk, a cup in the right
/// hand, singing (the sway added, the free hand out), cheering, and a toast over all.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let base = layer(base, SWAY_CLIP, &["spine"], SWAYING, true);
    let base = layer(base, CUP_CLIP, &[CLAVICLE[1]], HOLDING_CUP, false);
    let base = layer(base, SING_CLIP, &["spine"], SINGING, true);
    let base = layer(base, SING_ARM_CLIP, &[CLAVICLE[0]], SINGING, false);
    let base = layer(base, CHEER_CLIP, &["spine"], CHEERING, false);
    layer(base, TOAST_CLIP, &["spine"], TOASTING, false)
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
    fn a_toast_raises_the_cup_over_the_head_and_a_held_cup_stands_upright() {
        let s = super::super::skeleton();
        let m = posed(&s, &toast(&s), 0.4);
        let (hand, head) = (m[s.bone("hand_r")].t, m[s.bone("head")].t);
        assert!(hand.y > head.y + 0.15, "cup up: hand {hand}, head {head}");
        assert!(hand.z < head.z, "ahead of the head: {hand}");
        // The thumb (the hand's −Z, along the cup) points up when the cup is held.
        let m = posed(&s, &cup(&s), 1.0);
        let thumb = m[s.bone("hand_r")].r * Vec3::NEG_Z;
        assert!(thumb.y > 0.8, "cup upright: thumb {thumb}");
        let chest = m[s.bone("chest")].t;
        assert!(m[s.bone("hand_r")].t.z < chest.z - 0.15, "held ahead");
    }

    #[test]
    fn a_cheer_raises_both_fists_over_the_shoulders() {
        let s = super::super::skeleton();
        for secs in [0.0, 0.3, 0.6, 0.9] {
            let m = posed(&s, &cheer(&s), secs);
            for side in 0..2 {
                let hand = m[s.bone(HAND[side])].t;
                let shoulder = m[s.bone(UPPER_ARM[side])].t;
                assert!(hand.y > shoulder.y + 0.1, "fist {side} up: {hand}");
                let chest = m[s.bone("chest")].t;
                assert!(
                    (hand.x - chest.x) * S[side] > 0.1,
                    "fist {side} on its side: {hand}"
                );
            }
        }
    }

    #[test]
    fn a_flinch_snaps_the_head_back_out_of_the_guard_and_returns() {
        let s = super::super::skeleton();
        let guard = posed(&s, &super::super::guard(&s), 0.1);
        let hit = posed(&s, &flinch(&s), 0.1);
        let end = posed(&s, &flinch(&s), 0.8);
        let h = s.bone("head");
        let nose = |m: &[Xf]| m[h].transform_point(Vec3::new(0.0, 0.08, -0.1));
        assert!(nose(&hit).z > nose(&guard).z + 0.04, "head back");
        let back = (nose(&end) - nose(&posed(&s, &super::super::guard(&s), 0.8))).length();
        assert!(back < 0.02, "back in the guard: {back}");
    }
}
