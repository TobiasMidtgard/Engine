//! Casting spells with the hands, on the magic module's triggers (`engine_magic::runtime::
//! cast_gesture`): [`CAST_ONE_HAND`] draws the right hand back by the ear and throws it open
//! at the target (bolts, lobs, chains, touches), [`CAST_TWO_HAND`] gathers both hands low
//! before the belly and heaves them up and out (areas, walls, waves, rain), and
//! [`CHANNEL`] raises both open hands forward and holds them there, trembling, for a beam or
//! an aura (held on while `channeling` is up, [`CHANNELING`]). The legs go on walking under
//! them; the release comes at [`CAST_RELEASE`] into each.

use engine_core::prelude::*;

use super::{Arm, Key, RELAXED};
use crate::clip::AnimationClip;
use crate::graph::{Cmp, Condition, NodeDef, StateDef, TransitionDef};
use crate::skeleton::Skeleton;
use crate::xform::Xf;

/// The triggers (and states) of the three casts.
pub const CAST_ONE_HAND: &str = "cast_one_hand";
pub const CAST_TWO_HAND: &str = "cast_two_hand";
pub const CHANNEL: &str = "channel";
/// Holding a channel open while this parameter is up (0 or 1).
pub const CHANNELING_PARAM: &str = "channeling";
/// The state that holds it.
pub const CHANNELING: &str = "channeling_hold";
/// When each throws (s into it): the hand opens at the target, the heave tops out.
pub const CAST_RELEASE: [f32; 2] = [0.55, 0.85];

const ONE_SECS: f32 = 1.3;
const TWO_SECS: f32 = 1.75;
const CHANNEL_SECS: f32 = 2.2;
/// Which way about the hand's own z a wrist bends back.
const BEND_SIGN: f32 = 1.0;

/// An arm angle set with the forearm turned (`turn` degrees: − palm down, + palm up) and the
/// wrist bent back (`bend` degrees, the back of the hand toward the forearm) after posing.
/// (The arm's own `wrist` angle tips the hand toward the thumb or the little finger.)
#[derive(Clone, Copy)]
pub(super) struct Hand {
    pub(super) arm: Arm,
    pub(super) turn: f32,
    pub(super) bend: f32,
}

pub(super) const DOWN: Hand = Hand {
    arm: RELAXED,
    turn: 0.0,
    bend: 0.0,
};

/// A key's pose with the forearms turned.
pub(super) fn posed(
    s: &Skeleton,
    keys: &[(Key, [Hand; 2])],
    phase: f32,
) -> Vec<(&'static str, Xf)> {
    let bare: Vec<Key> = keys.iter().map(|k| k.0).collect();
    let (_, mut out) = Key::sample(s, &bare, phase);
    // The turn between the two keys about it.
    let i = bare
        .windows(2)
        .position(|w| phase <= w[1].at)
        .unwrap_or(bare.len().saturating_sub(2));
    let (a, b) = (&keys[i], &keys[(i + 1).min(keys.len() - 1)]);
    let t = ((phase - a.0.at) / (b.0.at - a.0.at).max(1e-6)).clamp(0.0, 1.0);
    let w = t * t * (3.0 - 2.0 * t);
    for side in 0..2 {
        let (ha, hb) = (a.1[side], b.1[side]);
        let turn = ha.turn + (hb.turn - ha.turn) * w;
        let bend = ha.bend + (hb.bend - ha.bend) * w;
        let sgn = super::S[side];
        for (bone, q) in [
            (
                super::LOWER_ARM[side],
                Quat::from_rotation_y((-turn * sgn).to_radians()),
            ),
            (
                super::HAND[side],
                Quat::from_rotation_z((BEND_SIGN * bend * sgn).to_radians()),
            ),
        ] {
            if let Some(x) = out.iter_mut().find(|(n, _)| *n == bone) {
                x.1.r = (x.1.r * q).normalize();
            }
        }
    }
    out
}

pub(super) fn key(at: f32, body: Key, hands: [Hand; 2]) -> (Key, [Hand; 2]) {
    let mut k = body;
    k.at = at;
    k.arm = [hands[0].arm, hands[1].arm];
    (k, hands)
}

pub(super) fn clip(
    s: &Skeleton,
    name: &str,
    secs: f32,
    looping: bool,
    keys: Vec<(Key, [Hand; 2])>,
) -> AnimationClip {
    let samples = (secs * 30.0) as usize + 1;
    let effort: Vec<(f32, f32)> = keys.iter().map(|k| (k.0.at, k.0.effort)).collect();
    AnimationClip::from_fn(name, secs, samples, looping, move |ph| posed(s, &keys, ph)).with_curve(
        "effort",
        samples,
        move |ph| crate::build::keyed(ph, &effort),
    )
}

/// Standing square with the hands down.
pub(super) fn stand(at: f32) -> (Key, [Hand; 2]) {
    key(at, Key::STAND, [DOWN, DOWN])
}

/// The trunk: `yaw` degrees to the left (+), `pitch` back (+), the hips `drop` m lower.
pub(super) fn trunk(
    yaw: f32,
    pitch: f32,
    drop: f32,
    wrists: [Option<Vec3>; 2],
    effort: f32,
) -> Key {
    Key {
        hips: Vec3::new(0.0, super::HIPS_HEIGHT - 0.008 - drop, 0.0),
        spine: [pitch * 0.4, pitch * 0.4, 0.0, -pitch * 0.5],
        yaw,
        plant: [wrists[0], wrists[1], None, None],
        effort,
        ..Key::STAND
    }
}

/// Open hand pushed at the target: palm forward (forearm turned down, wrist back).
fn thrust(flex: f32, elbow: f32) -> Hand {
    Hand {
        arm: Arm {
            flex,
            twist: -8.0,
            abduct: -6.0,
            elbow,
            wrist: 0.0,
            protract: 10.0,
            elevate: 4.0,
        },
        turn: -85.0,
        bend: 70.0,
    }
}

fn one_hand(s: &Skeleton) -> AnimationClip {
    let r = CAST_RELEASE[0] / ONE_SECS;
    // Gathering: the right hand back beside the ear, palm forward; the left out ahead.
    let back = Hand {
        arm: Arm {
            flex: 40.0,
            twist: -60.0,
            abduct: 40.0,
            elbow: 120.0,
            wrist: 0.0,
            protract: -6.0,
            elevate: 8.0,
        },
        turn: -60.0,
        bend: 60.0,
    };
    let guide = Hand {
        arm: Arm {
            flex: 45.0,
            twist: -10.0,
            abduct: -10.0,
            elbow: 40.0,
            wrist: 0.0,
            protract: 6.0,
            elevate: 2.0,
        },
        turn: -40.0,
        bend: 20.0,
    };
    let pulled = Hand {
        arm: Arm {
            flex: 10.0,
            twist: -10.0,
            abduct: -12.0,
            elbow: 70.0,
            wrist: 0.0,
            protract: -4.0,
            elevate: 0.0,
        },
        turn: 0.0,
        bend: 0.0,
    };
    let keys = vec![
        stand(0.0),
        key(
            r - 0.2,
            trunk(
                -16.0,
                4.0,
                0.02,
                [
                    Some(Vec3::new(-0.12, 1.22, -0.36)),
                    Some(Vec3::new(0.26, 1.44, 0.06)),
                ],
                0.5,
            ),
            [guide, back],
        ),
        key(
            r,
            trunk(
                12.0,
                -6.0,
                0.03,
                [
                    Some(Vec3::new(-0.2, 1.02, -0.06)),
                    Some(Vec3::new(0.1, 1.42, -0.62)),
                ],
                0.9,
            ),
            [pulled, thrust(80.0, 8.0)],
        ),
        key(
            r + 0.16,
            trunk(
                10.0,
                -5.0,
                0.03,
                [
                    Some(Vec3::new(-0.2, 1.02, -0.06)),
                    Some(Vec3::new(0.1, 1.4, -0.6)),
                ],
                0.4,
            ),
            [pulled, thrust(78.0, 10.0)],
        ),
        stand(1.0),
    ];
    clip(s, CAST_ONE_HAND, ONE_SECS, false, keys)
}

fn two_hand(s: &Skeleton) -> AnimationClip {
    let r = CAST_RELEASE[1] / TWO_SECS;
    // Gathered: the hands low before the belly, palms to each other round what they hold.
    let low = Hand {
        arm: Arm {
            flex: 25.0,
            twist: 20.0,
            abduct: -14.0,
            elbow: 70.0,
            wrist: 0.0,
            protract: 6.0,
            elevate: 0.0,
        },
        turn: 0.0,
        bend: 0.0,
    };
    let keys = vec![
        stand(0.0),
        key(
            r - 0.28,
            trunk(
                0.0,
                -14.0,
                0.08,
                [
                    Some(Vec3::new(-0.13, 0.98, -0.3)),
                    Some(Vec3::new(0.13, 0.98, -0.3)),
                ],
                0.6,
            ),
            [low, low],
        ),
        key(
            r,
            trunk(
                0.0,
                6.0,
                0.0,
                [
                    Some(Vec3::new(-0.2, 1.5, -0.52)),
                    Some(Vec3::new(0.2, 1.5, -0.52)),
                ],
                1.0,
            ),
            [thrust(95.0, 15.0), thrust(95.0, 15.0)],
        ),
        key(
            r + 0.18,
            trunk(
                0.0,
                4.0,
                0.0,
                [
                    Some(Vec3::new(-0.22, 1.46, -0.5)),
                    Some(Vec3::new(0.22, 1.46, -0.5)),
                ],
                0.5,
            ),
            [thrust(92.0, 18.0), thrust(92.0, 18.0)],
        ),
        stand(1.0),
    ];
    clip(s, CAST_TWO_HAND, TWO_SECS, false, keys)
}

/// Both open hands held forward, trembling with the strain (`ph` through the hold).
fn held(at: f32, ph: f32) -> (Key, [Hand; 2]) {
    let shake = |f: f32, p: f32| 0.006 * (std::f32::consts::TAU * (f * ph + p)).sin();
    key(
        at,
        trunk(
            0.0,
            -4.0,
            0.03,
            [
                Some(Vec3::new(
                    -0.17 + shake(7.0, 0.1),
                    1.38 + shake(9.0, 0.3),
                    -0.56,
                )),
                Some(Vec3::new(
                    0.17 + shake(8.0, 0.6),
                    1.38 + shake(6.0, 0.2),
                    -0.56,
                )),
            ],
            0.8,
        ),
        [thrust(85.0, 12.0), thrust(85.0, 12.0)],
    )
}

fn channel(s: &Skeleton) -> Vec<AnimationClip> {
    // Raised, held, lowered.
    let mut keys = vec![stand(0.0)];
    let n = 12;
    for i in 0..=n {
        let at = 0.2 + 0.6 * i as f32 / n as f32;
        keys.push(held(at, i as f32 / n as f32));
    }
    keys.push(stand(1.0));
    let once = clip(s, CHANNEL, CHANNEL_SECS, false, keys);
    let hold = AnimationClip::from_fn(CHANNELING, 2.0, 61, true, |ph| {
        let (k, h) = held(0.0, ph * 2.0);
        posed(s, &[(k, h), (Key { at: 1.0, ..k }, h)], 0.0)
    })
    .with_curve("effort", 2, |_| 0.8);
    vec![once, hold]
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    [one_hand(s), two_hand(s)]
        .into_iter()
        .chain(channel(s))
        .collect()
}

/// The states, each with the legs from `legs` (the locomotion) under it.
pub(super) fn states(legs: impl Fn(NodeDef) -> NodeDef) -> Vec<StateDef> {
    let state = |name: &str, node: NodeDef| StateDef {
        name: name.into(),
        node: legs(node),
        speed: 1.0,
        speed_param: None,
    };
    vec![
        state(CAST_ONE_HAND, NodeDef::one_shot(CAST_ONE_HAND)),
        state(CAST_TWO_HAND, NodeDef::one_shot(CAST_TWO_HAND)),
        state(CHANNEL, NodeDef::one_shot(CHANNEL)),
        state(CHANNELING, NodeDef::clip(CHANNELING)),
    ]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    let on = |p: &str| Condition::trigger(p);
    let mut all = Vec::new();
    for c in [CAST_ONE_HAND, CAST_TWO_HAND, CHANNEL] {
        all.push(TransitionDef::new("move", c, on(c), 0.12));
        all.push(TransitionDef::new(c, "move", Condition::Finished, 0.3).inertialize());
        // A new cast cuts the last one's recovery short.
        for other in [CAST_ONE_HAND, CAST_TWO_HAND, CHANNEL] {
            if other != c {
                all.push(TransitionDef::new(c, other, on(other), 0.15));
            }
        }
    }
    let up = Condition::param(CHANNELING_PARAM, Cmp::Gt, 0.5);
    all.push(TransitionDef::new("move", CHANNELING, up.clone(), 0.25));
    all.push(TransitionDef::new(CHANNEL, CHANNELING, up, 0.25));
    all.push(
        TransitionDef::new(
            CHANNELING,
            "move",
            Condition::param(CHANNELING_PARAM, Cmp::Lt, 0.5),
            0.4,
        )
        .inertialize(),
    );
    all
}
