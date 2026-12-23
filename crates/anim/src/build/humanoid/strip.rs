//! Taking the cloak off a body on its back ([`crate::strip`] plays the stripper's side and
//! draws the cloak): the stripper kneels at the body's right shoulder, slips a hand under the
//! shoulder and lifts it, draws the right arm out of the cloak, rolls the body away onto its
//! left side and tugs the cloak free from under it, lays it back, reaches across, draws the
//! left arm out and stands with the cloak bundled in the right hand.
//!
//! * **Where.** The body lies on its back, head toward +Z of its frame (as `on_stretcher`
//!   lays it). The stripper kneels at [`STRIPPER_AT`] (body frame, × height / 1.8) turned
//!   [`STRIPPER_TURN`] to face it, the body's head to the stripper's left.
//! * **When.** Fire `strip_cloak` on the stripper and `cloak_stripped` on the body in the same
//!   frame ([`STRIP_SECS`]); the body's root stays where it is. It lies on in `on_stretcher`
//!   (on its back, arms along its sides). At [`CLOAK_TAKEN_AT`] (event `cloak_off`) the cloak
//!   leaves the body (its `cloaked` param drops to 0) and is in the stripper's right hand
//!   (`holding_cloak` goes to 1, until the game sets it back).
//! * Character frame, a 1.8 m body.

use super::takedown::{Grip, Hand, Pair, kneeling, on, pair_clips_rerooted, turned};
use super::*;

pub const STRIP_CLOAK: &str = "strip_cloak";
pub const CLOAK_STRIPPED: &str = "cloak_stripped";
pub const STRIP_SECS: f32 = 8.6;
/// The cloak comes away from the body into the stripper's hand (event `cloak_off`), s.
pub const CLOAK_TAKEN_AT: f32 = 7.3;
/// Curves: on the stripper's clip from [`CLOAK_TAKEN_AT`] (the cloak in hand), on the body's
/// (the cloak gone).
pub const CLOAK_TAKEN: &str = "cloak_taken";
pub const CLOAK_OFF: &str = "cloak_off";
/// Where the stripper kneels (body frame, m, × height / 1.8): by the right shoulder; and how
/// far turned from the body's facing (degrees about up): facing across it.
pub const STRIPPER_AT: Vec3 = Vec3::new(0.5, 0.0, 0.3);
pub const STRIPPER_TURN: f32 = 90.0;

/// The lying body's root in the stripper's frame.
fn body_from() -> (f32, Vec3) {
    let p = STRIPPER_AT;
    (-STRIPPER_TURN, Vec3::new(p.z, 0.0, -p.x))
}

/// On its back, rolled `roll` degrees about its length (+ the right side up), the arms
/// `[left, right]` as given (None: along the side).
fn lying(at: f32, roll: f32, arms: [Option<Arm>; 2]) -> Key {
    let flat = super::stretcher::flat_on_back();
    let u = (roll / 66.0).clamp(0.0, 1.0);
    let mut arm = flat.arm;
    // Rolled up onto the left side, the left arm out ahead along the floor and the right
    // fallen forward over the chest.
    arm[0].flex += 70.0 * u;
    arm[0].elbow += 24.0 * u;
    arm[1].flex += 46.0 * u;
    arm[1].elbow += 34.0 * u;
    arm[1].abduct -= 14.0 * u;
    for side in 0..2 {
        if let Some(a) = arms[side] {
            arm[side] = a;
        }
    }
    let mut leg = flat.leg;
    // The top (right) leg comes over bent, the bottom one a little bent.
    leg[1][0] += 26.0 * u;
    leg[1][2] += 34.0 * u;
    leg[0][0] += 10.0 * u;
    leg[0][2] += 14.0 * u;
    Key {
        at,
        hips: flat.hips + Vec3::new(0.0, 0.07 * u + 0.02 * (roll.abs() / 20.0).min(1.0), 0.0),
        roll,
        spine: [
            flat.spine[0],
            flat.spine[1] + 6.0 * u,
            flat.spine[2] + 6.0 * u,
            flat.spine[3] + 10.0 * u,
        ],
        arm,
        leg,
        ..flat
    }
}

/// The right arm drawn up out of its sleeve toward the stripper.
const SLEEVE_R: Arm = Arm {
    flex: 52.0,
    abduct: 34.0,
    elbow: 6.0,
    ..Arm::HANG
};
/// The left arm lifted straight up, then drawn across the chest toward the stripper.
const UP_L: Arm = Arm {
    flex: 88.0,
    abduct: 4.0,
    elbow: 12.0,
    ..Arm::HANG
};
const ACROSS_L: Arm = Arm {
    flex: 84.0,
    abduct: -46.0,
    elbow: 10.0,
    ..Arm::HANG
};

fn body_keys() -> Vec<Key> {
    let ph = |t: f32| t / STRIP_SECS;
    vec![
        lying(0.0, 0.0, [None, None]),
        lying(ph(1.4), 0.0, [None, None]),
        // The right shoulder lifted off the ground.
        lying(ph(2.0), 16.0, [None, None]),
        // The right arm drawn up out of the sleeve, and let fall.
        lying(ph(2.9), 12.0, [None, Some(SLEEVE_R)]),
        lying(ph(3.5), 6.0, [None, None]),
        // Rolled away onto its left side, held there while the cloak is tugged from under.
        lying(ph(3.9), 8.0, [None, None]),
        lying(ph(4.7), 66.0, [None, None]),
        lying(ph(5.4), 62.0, [None, None]),
        // Laid back.
        lying(ph(6.1), 0.0, [None, None]),
        // The left arm lifted and drawn across, out of the other sleeve, and dropped.
        lying(ph(6.7), 0.0, [Some(UP_L), None]),
        lying(ph(CLOAK_TAKEN_AT), 6.0, [Some(ACROSS_L), None]),
        lying(ph(7.8), 0.0, [None, None]),
        lying(1.0, 0.0, [None, None]),
    ]
}

/// The stripper kneeling, leant `pitch` over the body, the hips `z` forward (−) or back.
fn leant(at: f32, pitch: f32, y: f32, z: f32, effort: f32) -> Key {
    let mut k = kneeling(at, effort);
    let bend = (pitch * 0.2).min(0.0);
    // Sat lower toward the heel, the front ankle bends so its toes stay up.
    let low = (0.55 - y).max(0.0);
    let fore = (-z - 0.1).max(0.0);
    k.leg[0][3] += (low * 500.0 + fore * 120.0).max(40.0);
    // And the front foot sits a little further out.
    k.plant[2] = Some(Vec3::new(
        -0.22,
        0.08 + low * 0.1,
        -0.12 - low * 0.8 - fore * 0.8,
    ));
    Key {
        hips: Vec3::new(0.06, y, z),
        pitch,
        spine: [bend, bend, bend * 0.6, 8.0],
        ..k
    }
}

/// Half down, the right foot lifted back to go down onto that knee (or coming up off it).
fn stepping_back(at: f32) -> Key {
    let k = kneeling(at, 0.2);
    Key {
        hips: Vec3::new(0.04, 0.78, 0.04),
        pitch: -10.0,
        leg: [[40.0, 4.0, 46.0, 18.0], [-4.0, 4.0, 60.0, 14.0]],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.21, 0.08, -0.08)),
            Some(Vec3::new(0.22, 0.22, 0.32)),
        ],
        ..k
    }
}

fn stripper_keys() -> Vec<Key> {
    let ph = |t: f32| t / STRIP_SECS;
    vec![
        Key {
            at: 0.0,
            ..Key::STAND
        },
        stepping_back(ph(0.4)),
        kneeling(ph(0.8), 0.3),
        // Hands under the shoulder and on the wrist.
        leant(ph(1.3), -60.0, 0.48, -0.06, 0.4),
        leant(ph(2.0), -56.0, 0.48, -0.04, 0.7),
        // Leaning back, drawing the arm out.
        leant(ph(2.9), -56.0, 0.48, -0.02, 0.8),
        // In again, a hand on the shoulder and one on the hip; the roll.
        leant(ph(3.8), -58.0, 0.48, -0.06, 0.5),
        leant(ph(4.7), -52.0, 0.49, -0.12, 0.9),
        leant(ph(5.4), -50.0, 0.49, -0.1, 0.8),
        leant(ph(6.1), -58.0, 0.48, -0.08, 0.5),
        // Up on the knees, reaching across for the far arm, then leaning back with it.
        leant(ph(6.7), -64.0, 0.52, -0.14, 0.6),
        leant(ph(CLOAK_TAKEN_AT), -30.0, 0.52, -0.04, 0.9),
        kneeling(ph(7.9), 0.3),
        stepping_back(ph(8.05)),
        // Up, the right foot set down beside the left.
        Key {
            at: 1.0,
            plant: [
                None,
                None,
                Some(Vec3::new(-0.117, 0.073, -0.03)),
                Some(Vec3::new(0.117, 0.073, -0.03)),
            ],
            ..Key::STAND
        },
    ]
}

/// Under the body's right shoulder blade, the fingers in under it, the palm up against it.
fn under_shoulder(s: &Skeleton, m: &[Xf]) -> (Vec3, Vec3, Vec3) {
    let k = body_scale(s);
    let point = on(s, m, "chest", Vec3::new(0.15, 0.1, 0.08));
    let fingers = turned(s, m, "chest", Vec3::new(-1.0, 0.0, 0.5)).normalize();
    let palm = turned(s, m, "chest", Vec3::NEG_Z).normalize();
    (point - fingers * 0.05 * k, fingers, palm)
}

/// On the side of the right hip, the palm into it.
fn on_hip(s: &Skeleton, m: &[Xf]) -> (Vec3, Vec3, Vec3) {
    (
        on(s, m, "hips", Vec3::new(0.16, -0.02, 0.04)),
        turned(s, m, "hips", Vec3::new(0.0, 0.0, 1.0)),
        turned(s, m, "hips", Vec3::NEG_X),
    )
}

/// Round a wrist (`side` 0 left), the fingers over it.
fn wrist(s: &Skeleton, m: &[Xf], side: usize) -> (Vec3, Vec3, Vec3) {
    let x = if side == 0 { -1.0 } else { 1.0 };
    (
        on(s, m, HAND[side], Vec3::new(0.0, 0.03, 0.0)),
        turned(s, m, HAND[side], Vec3::NEG_Y),
        turned(s, m, HAND[side], Vec3::new(-x, 0.0, 0.0)),
    )
}

/// The cloak's edge at the far (left) shoulder, gathered in the fist.
fn far_shoulder(s: &Skeleton, m: &[Xf]) -> (Vec3, Vec3, Vec3) {
    (
        on(s, m, "chest", Vec3::new(-0.16, 0.1, -0.04)),
        turned(s, m, "chest", Vec3::new(-0.3, 0.0, 1.0)),
        turned(s, m, "chest", Vec3::X),
    )
}

/// The left hand: under the shoulder (lifting, then rolling), then the far wrist.
fn left_grip(s: &Skeleton, m: &[Xf], t: f32) -> (Vec3, Vec3, Vec3) {
    if t < 6.25 {
        under_shoulder(s, m)
    } else {
        wrist(s, m, 0)
    }
}

/// The right hand: the near wrist, then the hip, then the cloak at the far shoulder.
fn right_grip(s: &Skeleton, m: &[Xf], t: f32) -> (Vec3, Vec3, Vec3) {
    if t < 3.5 {
        wrist(s, m, 1)
    } else if t < 6.25 {
        on_hip(s, m)
    } else {
        far_shoulder(s, m)
    }
}

const LEFT_HOLD: [(f32, f32); 7] = [
    (0.9, 0.0),
    (1.3, 1.0),
    (5.9, 1.0),
    (6.25, 0.0),
    (6.6, 1.0),
    (7.5, 1.0),
    (7.9, 0.0),
];
const RIGHT_HOLD: [(f32, f32); 9] = [
    (1.0, 0.0),
    (1.4, 1.0),
    (3.2, 1.0),
    (3.5, 0.0),
    (3.8, 1.0),
    (5.9, 1.0),
    (6.25, 0.0),
    (6.6, 1.0),
    (CLOAK_TAKEN_AT, 1.0),
];

fn strip() -> Pair {
    let mut right_hold = RIGHT_HOLD.to_vec();
    right_hold.push((CLOAK_TAKEN_AT + 0.35, 0.0));
    Pair {
        secs: STRIP_SECS,
        attacker: stripper_keys(),
        victim: body_keys(),
        attacker_hands: [
            Hand {
                own: None,
                grip: Some(left_grip as Grip),
                hold: LEFT_HOLD.to_vec(),
                elbow: Vec3::new(-0.7, -0.6, 0.2),
            },
            Hand {
                own: None,
                grip: Some(right_grip as Grip),
                hold: right_hold,
                elbow: Vec3::new(0.7, -0.6, 0.2),
            },
        ],
        victim_hands: [Hand::free(), Hand::free()],
        attacker_floor: vec![(0.0, 0.0)],
        victim_floor: vec![(0.0, 1.0)],
        events: vec![(CLOAK_TAKEN_AT, "cloak_off")],
        victim_at: body_from(),
    }
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let [stripper, body] =
        pair_clips_rerooted(s, &strip(), STRIP_CLOAK, CLOAK_STRIPPED, (0.0, Vec3::ZERO));
    let from = CLOAK_TAKEN_AT / STRIP_SECS;
    let samples = (STRIP_SECS * 30.0) as usize + 1;
    let step = move |ph: f32| if ph >= from { 1.0 } else { 0.0 };
    vec![
        stripper.with_curve(CLOAK_TAKEN, samples, step),
        body.with_curve(CLOAK_OFF, samples, step),
    ]
}

pub(super) fn states() -> Vec<StateDef> {
    vec![StateDef {
        name: CLOAK_STRIPPED.into(),
        node: NodeDef::one_shot(CLOAK_STRIPPED),
        speed: 1.0,
        speed_param: None,
    }]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    vec![
        TransitionDef::new(
            "*",
            CLOAK_STRIPPED,
            Condition::trigger(CLOAK_STRIPPED),
            0.25,
        ),
        TransitionDef::new(CLOAK_STRIPPED, ON_STRETCHER, Condition::Finished, 0.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;

    fn posed(s: &Skeleton, clip: &AnimationClip, t: f32) -> Vec<Xf> {
        let mut local = s.rest.clone();
        clip.sample(t, &ClipBinding::new(clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    fn clip(s: &Skeleton, name: &str) -> AnimationClip {
        super::super::clips(s)
            .into_iter()
            .find(|c| c.name == name)
            .unwrap()
    }

    /// `m` (the stripper's model frames) in the body's frame.
    fn in_body_frame(mut m: Vec<Xf>) -> Vec<Xf> {
        let r = Quat::from_rotation_y(STRIPPER_TURN.to_radians());
        for x in &mut m {
            x.t = r * x.t + STRIPPER_AT;
            x.r = r * x.r;
        }
        m
    }

    #[test]
    fn the_hands_hold_the_body_and_it_ends_on_its_back() {
        let s = super::super::skeleton();
        let body = clip(&s, CLOAK_STRIPPED);
        let stripper = clip(&s, STRIP_CLOAK);
        let flat = posed(&s, &clip(&s, ON_STRETCHER), 0.0);
        for t in [0.0, STRIP_SECS] {
            let m = posed(&s, &body, t);
            for b in ["hips", "head", "foot_l", "hand_r", "hand_l"] {
                let (p, q) = (m[s.bone(b)].t, flat[s.bone(b)].t);
                assert!(p.distance(q) < 0.04, "{b} at {t}: {p}, flat {q}");
            }
        }
        // Rolled, the right shoulder is well up.
        let rolled = posed(&s, &body, 4.9);
        assert!(rolled[s.bone("upper_arm_r")].t.y > 0.3, "not rolled");
        let mut misses = vec![];
        for (t, side, grip) in [
            (1.6, 0, left_grip as Grip),
            (2.9, 0, left_grip),
            (4.7, 0, left_grip),
            (6.9, 0, left_grip),
            (1.6, 1, right_grip as Grip),
            (2.9, 1, right_grip),
            (4.7, 1, right_grip),
            (6.9, 1, right_grip),
        ] {
            let m = in_body_frame(posed(&s, &stripper, t));
            let b = posed(&s, &body, t);
            let (want, ..) = grip(&s, &b, t);
            let got = m[s.bone(HAND[side])].t;
            if got.distance(want) >= 0.08 {
                misses.push(format!("hand {side} at {t}: {got} for {want}"));
            }
        }
        assert!(misses.is_empty(), "{misses:#?}");
        // Nothing through the ground (lower than the body lies flat, its heels a little in).
        let lowest = |m: Vec<Xf>| m.iter().map(|x| x.t.y).fold(f32::MAX, f32::min);
        let flat_low = lowest(posed(&s, &body, 0.0));
        for i in 0..=86 {
            let t = i as f32 * 0.1;
            for (c, floor) in [(&body, flat_low - 0.015), (&stripper, -0.02)] {
                let m = posed(&s, c, t);
                let low = lowest(m.clone());
                let at = m.iter().position(|x| x.t.y == low).unwrap();
                assert!(low > floor, "{} at {t}: {} at {low}", c.name, s.names[at]);
            }
        }
        // The cloak changes hands at its moment.
        let curve = |c: &AnimationClip, name: &str, t: f32| {
            c.curves
                .iter()
                .find(|k| k.name == name)
                .and_then(|k| k.track.sample(t))
                .unwrap_or(0.0)
        };
        assert_eq!(curve(&stripper, CLOAK_TAKEN, 7.0), 0.0);
        assert_eq!(curve(&stripper, CLOAK_TAKEN, 7.6), 1.0);
        assert_eq!(curve(&body, CLOAK_OFF, 7.6), 1.0);
    }
}
