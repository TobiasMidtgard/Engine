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

/// Knocked out by a punch (`knocked_out`, which [`crate::inn`] raises with `downed` while
/// the game's [`KNOCKED_DOWN`] is up): the head snaps back, the legs stagger back a step and
/// give, the body sits down hard and falls flat on its back, the head bouncing once,
/// ending on [`super::DOWNED`]'s pose (held there; the get-up plays out of it).
pub const KNOCKOUT: &str = "knockout";
/// The parameter that picks [`KNOCKOUT`] over the slower collapse.
pub const KNOCKED_OUT: &str = "knocked_out";
/// A drunk's walk (blended in by [`SWAYING`]): long lurching steps across the line and short
/// catching ones, the hips swinging wide, arms out from the sides for balance.
pub const DRUNK_WALK: &str = "drunk_walk";
/// The speed [`DRUNK_WALK`] covers, m/s.
pub const DRUNK_WALK_SPEED: f32 = 0.75;

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        cup(s),
        toast(s),
        sing(s),
        sing_arm(s),
        sway(s),
        cheer(s),
        flinch(s),
        knockout(s),
        drunk_walk(s),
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

/// Knocked out: the punch snaps the head back and opens the arms, the body reels back a step
/// on going legs, the knees give and it sits down hard, then tips back flat, the arms flung
/// out and the head bouncing off the floor, then still.
fn knockout(s: &Skeleton) -> AnimationClip {
    let secs = 1.45;
    let at = |t: f32| t / secs;
    let [lying, ..] = super::get_up_back_keys();
    let open = Arm {
        flex: 34.0,
        abduct: 22.0,
        elbow: 50.0,
        ..Arm::HANG
    };
    let limp = Arm {
        flex: 14.0,
        abduct: 4.0,
        elbow: 28.0,
        ..Arm::HANG
    };
    let flung = Arm {
        flex: 70.0,
        abduct: 38.0,
        elbow: 26.0,
        ..Arm::HANG
    };
    let hh = HIPS_HEIGHT;
    // The punch lands: head and chest thrown back, guard flying open, weight back.
    let hit = Key {
        at: at(0.12),
        hips: Vec3::new(0.0, hh - 0.025, 0.07),
        pitch: 9.0,
        yaw: 14.0,
        roll: -4.0,
        spine: [4.0, 7.0, 16.0, 24.0],
        turn: [0.0; 4],
        tilt: [0.0; 4],
        arm: [open; 2],
        leg: [[6.0, 2.0, 10.0, 2.0], [-4.0, 2.0, 8.0, 0.0]],
        plant: [None; 4],
        knee: [Vec3::NEG_Z; 2],
        elbow: Key::ELBOWS_BACK,
        effort: 1.0,
    };
    // Out on its feet: reeling back onto the right foot, the chin dropping, the arms
    // falling.
    let reel = Key {
        at: at(0.4),
        hips: Vec3::new(0.02, hh - 0.07, 0.2),
        pitch: 14.0,
        yaw: 18.0,
        roll: 3.0,
        spine: [2.0, 4.0, -6.0, -16.0],
        arm: [limp; 2],
        leg: [[22.0, 4.0, 24.0, 6.0], [-20.0, 6.0, 14.0, -4.0]],
        effort: 0.2,
        ..hit
    };
    let feet = [
        Some(Vec3::new(-0.13, 0.08, 0.04)),
        Some(Vec3::new(0.15, 0.08, 0.24)),
    ];
    // The knees go: dropping straight down over the heels, slumped.
    let buckled = Key {
        at: at(0.62),
        hips: Vec3::new(0.0, 0.52, 0.36),
        pitch: 22.0,
        yaw: 10.0,
        roll: 2.0,
        spine: [-6.0, -6.0, -10.0, -20.0],
        arm: [limp; 2],
        leg: [[70.0, 8.0, 100.0, 15.0], [50.0, 10.0, 110.0, 20.0]],
        plant: [None, None, feet[0], feet[1]],
        knee: [Vec3::NEG_Z; 2],
        effort: 0.0,
        ..hit
    };
    // Sat down hard, already tipping back, the feet sliding out ahead and the arms thrown
    // up by the jolt.
    let sat = Key {
        at: at(0.82),
        hips: Vec3::new(0.0, 0.14, 0.62),
        pitch: 48.0,
        yaw: 4.0,
        roll: 0.0,
        spine: [4.0, 4.0, 2.0, -6.0],
        arm: [flung; 2],
        leg: [[40.0, 8.0, 42.0, -5.0], [30.0, 10.0, 52.0, -5.0]],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.15, 0.08, -0.08)),
            Some(Vec3::new(0.16, 0.09, 0.02)),
        ],
        knee: [Vec3::Y; 2],
        ..buckled
    };
    // Flat on the back, the head bouncing off the floor.
    let landed = Key {
        at: at(1.0),
        spine: [0.0, 2.0, 8.0, 12.0],
        ..lying
    };
    let keys = [
        Key {
            at: 0.0,
            arm: [open; 2],
            ..Key::STAND
        },
        hit,
        reel,
        buckled,
        sat,
        landed,
        Key {
            at: at(1.16),
            spine: [0.0, 0.0, -6.0, -10.0],
            ..lying
        },
        Key { at: 1.0, ..lying },
    ];
    let samples = (secs * 30.0) as usize + 1;
    let floor = [(0.0, 0.0), (at(0.74), 0.0), (at(0.82), 1.0), (1.0, 1.0)];
    AnimationClip::from_fn(KNOCKOUT, secs, samples, false, move |ph| {
        Key::sample(s, &keys, ph).1
    })
    .with_curve("effort", samples, move |ph| {
        Key::sample(s, &keys, ph).0.effort
    })
    .with_curve("floor", 25, move |ph| keyed(ph, &floor))
    .with_curve("shout", 2, |ph| 0.5 * bump(ph, 0.08, 0.06))
}

/// A drunk's walk, two steps a loop: the right foot lurches long and lands across the line,
/// the left catches it short; the hips swing wide and roll, the trunk pitches forward as it
/// catches, the knees stay soft and the arms hang out from the sides, swinging late.
fn drunk_walk(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn(DRUNK_WALK, 1.3, 45, true, |ph| {
        let mut p = PoseBuilder::new(s);
        let c = cycle(ph);
        let catch = bump(ph, 0.56, 0.09);
        p.rot_move(
            "hips",
            Vec3::new(
                0.075 * cycle_sin(ph - 0.1),
                -0.05 - 0.02 * cycle((ph - 0.05) * 2.0) - 0.03 * catch,
                0.0,
            ),
            4.0 + 4.0 * catch,
            10.0 * c,
            10.0 * cycle_sin(ph - 0.08),
        );
        spine(
            &mut p,
            [-4.0 - 9.0 * catch, 1.0, 2.0, -6.0],
            [-4.0 * c, -6.0 * c, 2.0 * c, 3.0 * c],
            [
                -6.0 * cycle_sin(ph),
                -4.0 * cycle_sin(ph),
                3.0 * cycle_sin(ph),
                6.0 * cycle_sin(ph),
            ],
        );
        for side in 0..2 {
            // Right foot strikes at phase 0, left at 0.5.
            let q = (ph + if side == 1 { 0.0 } else { 0.5 }).rem_euclid(1.0);
            let cq = cycle(q);
            let stride = if side == 1 { 1.0 } else { 0.6 };
            let hip = 22.0 * stride * cq + 6.0;
            let knee = 10.0 + 18.0 * bump(q, 0.12, 0.1) + 55.0 * bump(q, 0.78, 0.14);
            let ankle =
                3.0 * bump(q, 0.0, 0.06) - 10.0 * bump(q, 0.55, 0.08) + 6.0 * bump(q, 0.8, 0.1);
            let toe = 18.0 * bump(q, 0.53, 0.07);
            // The lurching (right) foot comes in across the line, the catching one out wide.
            let across = if side == 1 {
                -8.0 - 3.0 * bump(q, 0.85, 0.15)
            } else {
                3.0 + 4.0 * bump(q, 0.85, 0.15)
            };
            leg(&mut p, side, hip, across, knee, ankle, toe);
            let fore = -cycle(q - 0.12) * 0.7;
            let thrown = bump(ph, if side == 1 { 0.55 } else { 0.05 }, 0.12);
            arm(
                &mut p,
                side,
                Arm {
                    flex: 4.0 + 18.0 * fore,
                    abduct: 2.0 + 14.0 * thrown,
                    elbow: 20.0 + 12.0 * fore.max(0.0),
                    wrist: 8.0,
                    protract: 3.0 * fore,
                    ..Arm::HANG
                },
            );
        }
        p.take()
    })
    .with_event(0.02, "footstep", Some("foot_r"))
    .with_event(0.52, "footstep", Some("foot_l"))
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
    fn a_knockout_reels_back_sits_down_and_lies_flat_on_the_back() {
        let s = super::super::skeleton();
        let clip = knockout(&s);
        let h = s.bone("hips");
        let head = s.bone("head");
        let start = posed(&s, &clip, 0.0);
        let reel = posed(&s, &clip, 0.4);
        assert!(
            reel[h].t.z > start[h].t.z + 0.1,
            "reels back: {}",
            reel[h].t
        );
        let sat = posed(&s, &clip, 0.82);
        assert!(sat[h].t.y < 0.3, "sat down: {}", sat[h].t);
        let end = posed(&s, &clip, clip.duration);
        assert!(end[head].t.y < 0.3, "lying: head at {}", end[head].t);
        assert!(
            end[head].t.z > end[h].t.z,
            "on the back, head behind: {}",
            end[head].t
        );
        let downed = posed(&s, &super::super::downed_back(&s), 0.0);
        assert!(
            (end[head].t - downed[head].t).length() < 0.02,
            "ends as downed"
        );
    }

    #[test]
    fn a_drunk_lurches_the_hips_wide_and_crosses_the_feet() {
        let s = super::super::skeleton();
        let clip = drunk_walk(&s);
        let walk = super::super::walk(&s);
        let (h, fr) = (s.bone("hips"), s.bone("foot_r"));
        let swing = |c: &AnimationClip| {
            let xs: Vec<f32> = (0..20)
                .map(|i| posed(&s, c, c.duration * i as f32 / 20.0)[h].t.x)
                .collect();
            xs.iter().cloned().fold(f32::MIN, f32::max)
                - xs.iter().cloned().fold(f32::MAX, f32::min)
        };
        assert!(swing(&clip) > 2.0 * swing(&walk), "hips swing wide");
        // The right foot lands nearer the middle than in a sober walk.
        let land = |c: &AnimationClip| posed(&s, c, 0.0)[fr].t.x;
        assert!(
            land(&clip) < land(&walk) - 0.02,
            "{} vs {}",
            land(&clip),
            land(&walk)
        );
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
