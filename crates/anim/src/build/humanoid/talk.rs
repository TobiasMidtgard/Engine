//! Talking with the hands ([`crate::talk`]): arm poses a speaker holds through a phrase, over
//! whatever the body does below the shoulders. `talk_gesture` (0..1) raises them;
//! `talk_gesture_kind` picks which ([`crate::talk::Gesture`]: open palms, an offered hand,
//! a hand on the chest, a shrug, hands together, pointing). Each breathes and drifts a little
//! so a held gesture doesn't freeze.

use super::*;

/// Raises the talking hands, 0..1 (written by the talk system).
pub const TALK_GESTURE: &str = "talk_gesture";
/// Which gesture (a [`crate::talk::Gesture`] as a number).
pub const TALK_GESTURE_KIND: &str = "talk_gesture_kind";

/// The gesture clips, in `talk_gesture_kind` order.
const CLIPS: [&str; 6] = [
    "talk_open",
    "talk_offer",
    "talk_own",
    "talk_shrug",
    "talk_together",
    "talk_point",
];

/// An arm with the forearm turned palm up (`supinate`, degrees) and the hand's side bend.
#[derive(Clone, Copy)]
struct TalkArm {
    arm: Arm,
    supinate: f32,
    deviate: f32,
}

fn talk_arm(p: &mut PoseBuilder, side: usize, a: TalkArm) {
    let s = S[side];
    arm(p, side, a.arm);
    // (About the forearm's own axis a turn of −s is palm up on either side.)
    p.rot(LOWER_ARM[side], a.arm.elbow, -a.supinate * s, 0.0)
        .rot(HAND[side], a.arm.wrist, 0.0, a.deviate * s);
}

fn relaxed() -> TalkArm {
    TalkArm {
        arm: RELAXED,
        supinate: 0.0,
        deviate: 0.0,
    }
}

fn gesture(s: &Skeleton, name: &str, arms: impl Fn(f32) -> [TalkArm; 2]) -> AnimationClip {
    AnimationClip::from_fn(name, 3.0, 31, true, |ph| {
        let mut p = PoseBuilder::new(s);
        let [l, r] = arms(ph);
        talk_arm(&mut p, 0, l);
        talk_arm(&mut p, 1, r);
        p.take()
    })
}

/// How each gesture holds its hands (in [`CLIPS`] order): the curve and how far. Open palms
/// and an offered hand are flat, a hand on the chest lies flat on it, a shrug turns the palms
/// up half open, hands together stay as they are, and the pointing hand points.
const HANDS: [&[(&str, f32)]; 6] = [
    &[("open", 1.0)],
    &[("open_r", 1.0)],
    &[("open_r", 0.9)],
    &[("open", 0.7)],
    &[],
    &[("point_r", 1.0)],
];

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    shaped_clips(s)
        .into_iter()
        .zip(HANDS)
        .map(|(clip, hands)| {
            hands
                .iter()
                .fold(clip, |c, &(name, v)| c.with_curve(name, 2, move |_| v))
        })
        .collect()
}

fn shaped_clips(s: &Skeleton) -> Vec<AnimationClip> {
    let drift = |ph: f32| crate::build::cycle_sin(ph);
    let open = |ph: f32, spread: f32| {
        let d = drift(ph);
        TalkArm {
            arm: Arm {
                flex: 28.0 + 3.0 * d,
                twist: -20.0,
                abduct: -8.0 + spread,
                elbow: 78.0 - 4.0 * d,
                wrist: -12.0,
                protract: 4.0,
                elevate: 1.0,
            },
            supinate: 70.0,
            deviate: 6.0,
        }
    };
    vec![
        gesture(s, CLIPS[0], |ph| [open(ph, 10.0), open(ph + 0.25, 10.0)]),
        gesture(s, CLIPS[1], |ph| {
            let d = drift(ph);
            [
                relaxed(),
                TalkArm {
                    arm: Arm {
                        flex: 26.0 + 3.0 * d,
                        twist: -15.0,
                        abduct: 0.0,
                        elbow: 80.0 - 4.0 * d,
                        wrist: -6.0,
                        protract: 5.0,
                        elevate: 2.0,
                    },
                    supinate: 75.0,
                    deviate: 8.0,
                },
            ]
        }),
        gesture(s, CLIPS[2], |ph| {
            let d = drift(ph);
            [
                relaxed(),
                TalkArm {
                    arm: Arm {
                        flex: 32.0 + 2.0 * d,
                        twist: 55.0,
                        abduct: -28.0,
                        elbow: 118.0,
                        wrist: 10.0,
                        protract: 6.0,
                        elevate: 1.0,
                    },
                    supinate: -10.0,
                    deviate: 0.0,
                },
            ]
        }),
        gesture(s, CLIPS[3], |ph| {
            let d = drift(ph);
            let a = TalkArm {
                arm: Arm {
                    flex: 18.0,
                    twist: -35.0,
                    abduct: 4.0,
                    elbow: 88.0 + 3.0 * d,
                    wrist: -18.0,
                    protract: -2.0,
                    elevate: 12.0 + 2.0 * d,
                },
                supinate: 85.0,
                deviate: 10.0,
            };
            [a, a]
        }),
        gesture(s, CLIPS[4], |ph| {
            let d = drift(ph);
            let a = TalkArm {
                arm: Arm {
                    flex: 26.0 + 1.5 * d,
                    twist: 40.0,
                    abduct: -20.0,
                    elbow: 92.0,
                    wrist: 5.0,
                    protract: 6.0,
                    elevate: 0.0,
                },
                supinate: 10.0,
                deviate: 0.0,
            };
            [a, a]
        }),
        gesture(s, CLIPS[5], |ph| {
            let d = drift(ph);
            [
                relaxed(),
                TalkArm {
                    arm: Arm {
                        flex: 62.0 + 2.0 * d,
                        twist: 10.0,
                        abduct: -2.0,
                        elbow: 22.0,
                        wrist: -4.0,
                        protract: 10.0,
                        elevate: 3.0,
                    },
                    supinate: 20.0,
                    deviate: 0.0,
                },
            ]
        }),
    ]
}

/// The talking arms over `base`, weighted by [`TALK_GESTURE`].
pub(super) fn layer(base: NodeDef) -> NodeDef {
    NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(NodeDef::Blend1d {
            param: TALK_GESTURE_KIND.into(),
            children: CLIPS
                .iter()
                .enumerate()
                .map(|(i, c)| Blend1dChild {
                    at: i as f32,
                    node: NodeDef::clip(c),
                })
                .collect(),
            sync: false,
            match_speed: false,
        }),
        mask: BoneMaskDef {
            bones: CLAVICLE.iter().map(|b| b.to_string()).collect(),
            include_children: true,
        },
        weight: Weight::param(TALK_GESTURE),
        additive: false,
    }
}
