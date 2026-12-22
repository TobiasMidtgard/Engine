//! Helping the hurt along ([`crate::support`] plays the helper's side): a helper gets one
//! sitting slumped ([`SLUMPED_SITTING`]) up with its arm over the helper's shoulders, and the
//! two walk on together, the hurt one leaning on the helper. Paired clips made like
//! [`super::takedown`]'s, each hand solved onto the other body as it is posed.
//!
//! * **Frames.** The helper stands at [`HELPER_AT`] in the hurt one's frame (at its right
//!   side, facing the same way); once up, the game keeps the hurt one's root at
//!   [`SUPPORTED_AT`] in the helper's frame, moving both together (walking pace,
//!   [`SUPPORT_SPEED`]).
//! * **Getting up.** The game fires `help_up` on the helper ([`HELP_UP_SECS`], played over its
//!   body) and `helped_up` on the hurt one together, and sets `slumped` to 0 and `supported`
//!   and `supporting` to 1. The helper squats beside it, takes its right wrist and draws the
//!   arm over its own shoulders, gets the left hand under it, and they rise together (event
//!   `on_feet` at [`ON_FEET_AT`]).
//! * **Walking on.** `supporting` (0..1, on the helper) eases [`HOLDING_UP`]: the helper's
//!   upper body with its left arm round the hurt one's waist and its right hand on the wrist
//!   at its shoulder. `supported` (on the hurt one) eases [`LEANING_ON`]: the right arm over
//!   the helper's shoulders, leaning into it, the head down, the other arm hanging. Both over
//!   whatever the legs do; a lame leg (`lame_l` / `lame_r`) limps under it. Setting both back
//!   to 0 lets go where they stand.
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::takedown::{Hand, Pair, on, pair_clips, turned};
use super::wounded::slumped_key;
use super::*;

pub const HELP_UP: &str = "help_up";
pub const HELPED_UP: &str = "helped_up";
pub const HELP_UP_SECS: f32 = 2.8;
/// Both standing (event `on_feet`), s.
pub const ON_FEET_AT: f32 = 2.3;
/// The game's params, on the helper and on the hurt one (0/1).
pub const SUPPORTING: &str = "supporting";
pub const SUPPORTED: &str = "supported";
/// Their eased layer weights ([`crate::support`] eases them).
pub const HOLDING_UP: &str = "holding_up";
pub const LEANING_ON: &str = "leaning_on";
/// The layers' clips.
pub const HOLD_UP_CLIP: &str = "hold_up";
pub const LEAN_ON_CLIP: &str = "lean_on";
/// A good pace for the two together, m/s (×height/1.8).
pub const SUPPORT_SPEED: f32 = 0.6;

/// Where the helper stands in the hurt one's frame (m, ×height/1.8), facing the same way: at
/// its right side.
pub const HELPER_AT: Vec3 = Vec3::new(0.44, 0.0, -0.06);
/// The hurt one's root in the helper's frame while they walk.
pub const SUPPORTED_AT: Vec3 = Vec3::new(-HELPER_AT.x, 0.0, -HELPER_AT.z);

const HOLD_SECS: f32 = 3.0;

/// Standing hunched and leaning on the helper, the head down, the left arm hanging.
fn leaning(at: f32, breath: f32) -> Key {
    Key {
        at,
        spine: [-8.0 - breath, -6.0, -4.0, -18.0],
        tilt: [-6.0, -6.0, -4.0, -2.0],
        arm: [
            Arm {
                flex: 8.0,
                abduct: -4.0,
                elbow: 22.0,
                twist: 10.0,
                ..Arm::HANG
            },
            Arm::HANG,
        ],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.12, 0.08, -0.04)),
            Some(Vec3::new(0.12, 0.08, -0.02)),
        ],
        effort: 0.4,
        ..Key::STAND
    }
}

/// The helper standing under the weight, a little bent toward it.
fn holding(at: f32, breath: f32) -> Key {
    Key {
        at,
        spine: [-4.0 - 0.5 * breath, -2.0, 0.0, -4.0],
        tilt: [2.0, 2.0, 1.0, 0.0],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.13, 0.08, -0.02)),
            Some(Vec3::new(0.13, 0.08, -0.04)),
        ],
        effort: 0.6,
        ..Key::STAND
    }
}

/// The hurt one's right hand over the helper's right shoulder (the helper's body `h`, in the
/// hurt one's frame), the arm round behind its neck.
fn over_shoulder(s: &Skeleton, h: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    (
        // On the chest's frame (the upper arm turns with the helper's own reach): over the
        // top of the shoulder, the hand hanging down its front.
        on(s, h, "chest", Vec3::new(0.15, 0.2, -0.07)),
        turned(s, h, "chest", Vec3::new(0.15, -1.0, -0.35)),
        turned(s, h, "chest", Vec3::new(0.0, -0.3, 1.0)),
    )
}

/// The helper's left hand on the hurt one's far (left) side of the waist, the arm round
/// behind its back.
fn round_waist(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    (
        on(s, v, "spine", Vec3::new(-0.13, -0.02, 0.03)),
        turned(s, v, "spine", Vec3::new(0.25, -0.3, -1.0)),
        turned(s, v, "spine", Vec3::X),
    )
}

/// Under the hurt one's right arm, a hand on its ribs, while it is still sitting.
fn under_arm(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    (
        on(s, v, "chest", Vec3::new(0.1, 0.0, 0.05)),
        turned(s, v, "chest", Vec3::new(-0.3, 0.2, 1.0)),
        turned(s, v, "chest", Vec3::new(-1.0, 0.0, 0.0)),
    )
}

/// Under the arm while they get up, then round the waist once off the ground.
fn under_then_round(s: &Skeleton, v: &[Xf], t: f32) -> (Vec3, Vec3, Vec3) {
    let (a, b) = (under_arm(s, v, t), round_waist(s, v, t));
    let u = smooth01(((t - 1.1) / 0.7).clamp(0.0, 1.0));
    (
        a.0.lerp(b.0, u),
        a.1.lerp(b.1, u).normalize_or(b.1),
        a.2.lerp(b.2, u).normalize_or(b.2),
    )
}

/// The helper's right hand on the hurt one's wrist at its shoulder.
fn on_wrist(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    (
        on(s, v, "hand_r", Vec3::new(0.0, 0.02, -0.06)),
        // Across the front of the chest, wrapped over the wrist.
        turned(s, v, "chest", Vec3::new(-1.0, 0.3, 0.0)),
        turned(s, v, "chest", Vec3::new(0.0, 0.0, 1.0)),
    )
}

/// The hurt one's root as [`Pair::victim_at`] has it: the helper in its frame.
const HELPER_FRAME: (f32, Vec3) = (0.0, HELPER_AT);

fn hands(
    grip_l: super::takedown::Grip,
    hurt_hold: Vec<(f32, f32)>,
    helper_l: Vec<(f32, f32)>,
    helper_r: Vec<(f32, f32)>,
) -> ([Hand; 2], [Hand; 2]) {
    let hurt = [
        Hand::free(),
        Hand {
            own: None,
            grip: Some(over_shoulder),
            hold: hurt_hold,
            elbow: Vec3::new(0.2, 0.6, 1.0),
        },
    ];
    let helper = [
        Hand {
            own: None,
            grip: Some(grip_l),
            hold: helper_l,
            elbow: Vec3::new(-0.4, -0.5, 1.0),
        },
        Hand {
            own: None,
            grip: Some(on_wrist),
            hold: helper_r,
            elbow: Vec3::new(0.6, -1.0, 0.1),
        },
    ];
    (hurt, helper)
}

/// Standing together, the one leaning on the other, breathing.
fn hold() -> Pair {
    let secs = HOLD_SECS;
    let breath = |ph: f32| (1.0 - (ph * std::f32::consts::TAU * 2.0).cos()) * 0.5;
    let n = 8;
    let hurt = (0..=n)
        .map(|i| {
            let ph = i as f32 / n as f32;
            leaning(ph, 2.0 * breath(ph))
        })
        .collect();
    let helper = (0..=n)
        .map(|i| {
            let ph = i as f32 / n as f32;
            holding(ph, breath(ph))
        })
        .collect();
    let (hurt_hands, helper_hands) = hands(
        round_waist,
        vec![(0.0, 1.0)],
        vec![(0.0, 1.0)],
        vec![(0.0, 1.0)],
    );
    Pair {
        secs,
        attacker: hurt,
        victim: helper,
        attacker_hands: hurt_hands,
        victim_hands: helper_hands,
        attacker_floor: vec![(0.0, 1.0)],
        victim_floor: vec![(0.0, 1.0)],
        events: vec![],
        victim_at: HELPER_FRAME,
    }
}

/// From slumped on the ground up onto the feet, the arm over the helper's shoulders.
fn rise() -> Pair {
    let secs = HELP_UP_SECS;
    let ph = |t: f32| t / secs;
    // The hurt one: drawn forward off what it leant on, onto its feet.
    let hurt = vec![
        slumped_key(0.0, 0.0),
        Key {
            at: ph(0.6),
            ..slumped_key(0.0, 0.0)
        },
        Key {
            at: ph(1.15),
            hips: Vec3::new(0.0, 0.2, 0.1),
            pitch: 2.0,
            spine: [-14.0, -12.0, -10.0, -20.0],
            arm: [Arm::HANG; 2],
            leg: [[90.0, 8.0, 110.0, 10.0], [96.0, 10.0, 118.0, 10.0]],
            plant: [
                Some(Vec3::new(-0.3, 0.05, 0.1)),
                None,
                Some(Vec3::new(-0.14, 0.08, -0.3)),
                Some(Vec3::new(0.14, 0.08, -0.24)),
            ],
            knee: [Vec3::new(-0.2, 0.6, -1.0), Vec3::new(0.2, 0.6, -1.0)],
            effort: 0.8,
            ..Key::STAND
        },
        Key {
            at: ph(1.7),
            hips: Vec3::new(0.0, 0.58, -0.08),
            pitch: -30.0,
            spine: [-12.0, -10.0, -6.0, -16.0],
            arm: [Arm::HANG; 2],
            leg: [[70.0, 8.0, 100.0, 20.0], [74.0, 10.0, 104.0, 20.0]],
            plant: [
                None,
                None,
                Some(Vec3::new(-0.13, 0.08, -0.12)),
                Some(Vec3::new(0.13, 0.08, -0.06)),
            ],
            knee: [Vec3::new(-0.1, 0.3, -1.0), Vec3::new(0.1, 0.3, -1.0)],
            effort: 1.0,
            ..Key::STAND
        },
        leaning(ph(ON_FEET_AT), 0.0),
        leaning(1.0, 0.0),
    ];
    // The helper: down into a squat beside it, up with it.
    let squat = |t: f32, y: f32, z: f32, pitch: f32, effort: f32| Key {
        at: ph(t),
        hips: Vec3::new(0.0, y, z),
        pitch,
        spine: [-12.0, -10.0, -6.0, 6.0],
        leg: [[96.0, 12.0, 116.0, 20.0], [92.0, 12.0, 112.0, 20.0]],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.12, 0.08, -0.06)),
            Some(Vec3::new(0.18, 0.08, 0.06)),
        ],
        knee: [Vec3::new(-0.3, 0.2, -1.0), Vec3::new(0.3, 0.2, -1.0)],
        effort,
        ..Key::STAND
    };
    let helper = vec![
        holding(0.0, 0.0),
        squat(0.55, 0.5, 0.16, -26.0, 0.4),
        squat(1.15, 0.48, 0.18, -28.0, 0.9),
        squat(1.7, 0.72, 0.08, -18.0, 1.0),
        holding(ph(ON_FEET_AT), 0.0),
        holding(1.0, 0.0),
    ];
    let (hurt_hands, helper_hands) = hands(
        under_then_round,
        vec![(0.35, 0.0), (0.95, 1.0)],
        vec![(0.3, 0.0), (0.75, 1.0)],
        vec![(0.25, 0.0), (0.7, 0.6), (1.0, 1.0)],
    );
    Pair {
        secs,
        attacker: hurt,
        victim: helper,
        attacker_hands: hurt_hands,
        victim_hands: helper_hands,
        attacker_floor: vec![(0.0, 1.0)],
        victim_floor: vec![(0.0, 1.0)],
        events: vec![(ON_FEET_AT, "on_feet")],
        victim_at: HELPER_FRAME,
    }
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let [mut lean, mut holding] = pair_clips(s, &hold(), LEAN_ON_CLIP, HOLD_UP_CLIP);
    lean.looping = true;
    holding.looping = true;
    let [helped, help] = pair_clips(s, &rise(), HELPED_UP, HELP_UP);
    vec![lean, holding, helped, help]
}

/// The two layers over whatever the legs do (the move state's).
pub(super) fn layers(base: NodeDef) -> NodeDef {
    [(LEAN_ON_CLIP, LEANING_ON), (HOLD_UP_CLIP, HOLDING_UP)]
        .into_iter()
        .fold(base, |base, (clip, weight)| NodeDef::Layer {
            base: Box::new(base),
            overlay: Box::new(NodeDef::clip(clip)),
            mask: BoneMaskDef {
                bones: vec!["spine".into()],
                include_children: true,
            },
            weight: Weight::param(weight),
            additive: false,
        })
}

/// The hurt one's getting up.
pub(super) fn states() -> Vec<StateDef> {
    vec![StateDef {
        name: HELPED_UP.into(),
        node: NodeDef::one_shot(HELPED_UP),
        speed: 1.0,
        speed_param: None,
    }]
}

/// Before the wounded ones: on the same frame `slumped` drops, the trigger wins.
pub(super) fn transitions() -> Vec<TransitionDef> {
    vec![
        TransitionDef::new(
            SLUMPED_SITTING,
            HELPED_UP,
            Condition::trigger(HELPED_UP),
            0.3,
        ),
        TransitionDef::new(HELPED_UP, "move", Condition::Finished, 0.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;

    fn posed(s: &Skeleton, name: &str, t: f32) -> Vec<Xf> {
        let clip = clips(s)
            .into_iter()
            .chain(super::super::wounded::clips(s))
            .find(|c| c.name == name)
            .unwrap();
        let mut local = s.rest.clone();
        clip.sample(t, &ClipBinding::new(&clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    /// The helper's model frames moved into the hurt one's frame.
    fn helper_in_hurt(s: &Skeleton, mut m: Vec<Xf>) -> Vec<Xf> {
        for x in &mut m {
            x.t += HELPER_AT * body_scale(s);
        }
        m
    }

    #[test]
    fn the_arm_is_over_the_shoulders_and_the_hands_hold() {
        let s = super::super::skeleton();
        for (hurt, helper, t) in [
            (LEAN_ON_CLIP, HOLD_UP_CLIP, 0.0),
            (LEAN_ON_CLIP, HOLD_UP_CLIP, 1.3),
            (HELPED_UP, HELP_UP, 1.0),
            (HELPED_UP, HELP_UP, 1.9),
            (HELPED_UP, HELP_UP, HELP_UP_SECS),
        ] {
            let a = posed(&s, hurt, t);
            let h = helper_in_hurt(&s, posed(&s, helper, t));
            let want = over_shoulder(&s, &h, t).0;
            let got = a[s.bone("hand_r")].t;
            assert!(
                got.distance(want) < 0.06,
                "{hurt} at {t}: hand {got} vs shoulder {want}"
            );
            // The helper's hands on the hurt one, in the helper's frame.
            let mut v = a.clone();
            for x in &mut v {
                x.t -= HELPER_AT * body_scale(&s);
            }
            let hp = posed(&s, helper, t);
            let grips: [(&str, (Vec3, Vec3, Vec3)); 2] = [
                (
                    "hand_l",
                    under_then_round(&s, &v, if hurt == HELPED_UP { t } else { 9.0 }),
                ),
                ("hand_r", on_wrist(&s, &v, t)),
            ];
            for (hand, (want, ..)) in grips {
                if hurt == HELPED_UP && t < 1.5 && hand == "hand_l" {
                    continue;
                }
                let got = hp[s.bone(hand)].t;
                assert!(
                    got.distance(want) < 0.06,
                    "{helper} at {t}: {hand} {got} vs {want}"
                );
            }
        }
        // Leaning into the helper (+X), the head down.
        let a = posed(&s, LEAN_ON_CLIP, 0.0);
        let head = a[s.bone("head")].t;
        assert!(
            head.x > 0.03,
            "the head at {head} not leaning toward the helper"
        );
    }

    #[test]
    fn it_starts_sitting_and_ends_as_they_walk() {
        let s = super::super::skeleton();
        let start = posed(&s, HELPED_UP, 0.0);
        let sitting = posed(&s, SLUMPED_SITTING, 0.0);
        for b in ["hips", "head", "foot_l"] {
            let (p, q) = (start[s.bone(b)].t, sitting[s.bone(b)].t);
            // (The sitting clip breathes ±0.04 about the rise's first pose; the change fades.)
            assert!(p.distance(q) < 0.08, "start {b} {p} vs sitting {q}");
        }
        for (rise, hold) in [(HELPED_UP, LEAN_ON_CLIP), (HELP_UP, HOLD_UP_CLIP)] {
            let (end, held) = (posed(&s, rise, HELP_UP_SECS), posed(&s, hold, 0.0));
            for b in ["head", "hand_l", "hand_r"] {
                let (p, q) = (end[s.bone(b)].t, held[s.bone(b)].t);
                assert!(p.distance(q) < 0.06, "{rise} end {b} {p} vs {hold} {q}");
            }
        }
    }
}
