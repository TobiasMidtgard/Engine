//! At the water's edge ([`crate::stream`] plays it): down on the knees at a stream or a
//! pond, a drink scooped up in cupped hands, water splashed on the face, and up again.
//!
//! * The game raises [`KNEEL_WATER`] (0 or 1) with the person standing at the edge, facing
//!   the water: the body goes down on one knee and then the other (`kneel_down`,
//!   [`KNEEL_DOWN_SECS`]), stays kneeling up with the hands on the thighs (`at_water`), and
//!   when it drops gets up the other way (`kneel_up`, [`KNEEL_UP_SECS`]). The root doesn't
//!   move: the knees come down a little behind the spot and the water is [`WATER_AT`] ahead,
//!   a hand's depth below the bank.
//! * While kneeling, fire [`DRINK_FROM_HANDS`] (lean down, scoop with both hands cupped
//!   together, lift them to the mouth and drink, the head tipped into them, then shake the
//!   hands off) or [`SPLASH_FACE`] (two scoops thrown up into the face, then both hands drawn
//!   down it). Events: `scoop` as the hands go into the water, `splash` as the water hits the
//!   face, for the game's ripples and drops.
//! * Character frame, a 1.8 m body.

use super::camp::through;
use super::market::{Waypoint, reach};
use super::search::across;
use super::town::ALL;
use super::*;

pub const KNEEL_WATER: &str = "kneel_water";
pub const KNEEL_DOWN: &str = "kneel_down";
pub const AT_WATER: &str = "at_water";
pub const KNEEL_UP: &str = "kneel_up";
pub const DRINK_FROM_HANDS: &str = "drink_from_hands";
pub const SPLASH_FACE: &str = "splash_face";
/// The overlays [`crate::stream`] plays on the game's triggers.
pub const STREAM: [&str; 2] = [DRINK_FROM_HANDS, SPLASH_FACE];
pub const KNEEL_DOWN_SECS: f32 = 1.8;
pub const KNEEL_UP_SECS: f32 = 1.7;
pub const DRINK_HANDS_SECS: f32 = 4.4;
pub const SPLASH_SECS: f32 = 4.0;
/// Where the cupped hands dip, ahead of the kneeler's spot (m): the water's edge is a
/// little nearer, its surface just above this.
pub const WATER_AT: Vec3 = Vec3::new(0.0, -0.04, -0.5);
/// When the hands go into the water (s into each clip): the drink's scoop, the splash's two.
pub const DRINK_SCOOP_AT: f32 = 1.0;
pub const SPLASH_SCOOPS_AT: [f32; 2] = [0.9, 2.0];
/// When the water hits the face (s into [`SPLASH_FACE`]).
pub const SPLASHES_AT: [f32; 2] = [1.45, 2.55];
const FIST: f32 = 0.085;
/// The cupped hands at the mouth, and the face the splashed hands meet (kneeling, bowed
/// a little over the hands).
const MOUTH_AT: Vec3 = Vec3::new(0.0, 0.9, -0.37);
const FACE_AT: Vec3 = Vec3::new(0.0, 1.06, -0.17);
const STAND_FEET: [Vec3; 2] = [Vec3::new(-0.11, 0.07, 0.0), Vec3::new(0.11, 0.07, 0.0)];
/// Kneeling: the feet behind on their toes, the knees down.
const KNELT_FEET: [Vec3; 2] = [Vec3::new(-0.13, 0.08, 0.58), Vec3::new(0.13, 0.08, 0.58)];
const KNEES_DOWN: [Vec3; 2] = [Vec3::new(-0.1, -1.0, -0.4), Vec3::new(0.1, -1.0, -0.4)];
const KNEES_UP: [Vec3; 2] = [Vec3::new(-0.2, 0.3, -1.0), Vec3::new(0.2, 0.3, -1.0)];
const ELBOWS: [Vec3; 2] = [Vec3::new(-0.7, -1.0, 0.2), Vec3::new(0.7, -1.0, 0.2)];

fn standing(at: f32) -> Key {
    Key {
        at,
        plant: [None, None, Some(STAND_FEET[0]), Some(STAND_FEET[1])],
        ..Key::STAND
    }
}

/// Kneeling up at the water, the hands on the thighs, breathing (`breath` 0..1).
fn kneeling(at: f32, breath: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.5, 0.2),
        pitch: -10.0,
        spine: [-6.0 - 2.0 * breath, -4.0, 2.0 + 2.0 * breath, -10.0],
        arm: [Arm {
            flex: 20.0,
            elbow: 40.0,
            ..RELAXED
        }; 2],
        leg: [[10.0, 6.0, 110.0, -40.0]; 2],
        plant: [
            Some(Vec3::new(-0.15, 0.42, -0.02)),
            Some(Vec3::new(0.15, 0.42, -0.02)),
            Some(KNELT_FEET[0]),
            Some(KNELT_FEET[1]),
        ],
        knee: KNEES_DOWN,
        elbow: Key::ELBOWS_BACK,
        effort: 0.0,
        ..Key::STAND
    }
}

/// Leant down over the water from the knees (`w` 0 kneeling up .. 1 right down).
fn leant(at: f32, w: f32) -> Key {
    let k = kneeling(at, 0.0);
    Key {
        hips: k.hips + Vec3::new(0.0, 0.02, -0.12) * w,
        pitch: k.pitch - 58.0 * w,
        spine: [-6.0 - 25.0 * w, -4.0 - 21.0 * w, 2.0, -10.0 + 18.0 * w],
        plant: [None, None, k.plant[2], k.plant[3]],
        effort: 0.3 * w,
        ..k
    }
}

/// Up at the cupped hands, bowed over them (`w` 0 upright .. 1 the head tipped into them).
fn over_hands(at: f32, w: f32) -> Key {
    let k = kneeling(at, 0.0);
    Key {
        pitch: k.pitch - 8.0 * w,
        spine: [
            -8.0 - 4.0 * w,
            -6.0 - 4.0 * w,
            2.0 - 6.0 * w,
            -10.0 - 14.0 * w,
        ],
        plant: [None, None, k.plant[2], k.plant[3]],
        ..k
    }
}

fn kneel_down(s: &Skeleton) -> AnimationClip {
    let crouch = Key {
        at: 0.3,
        hips: Vec3::new(0.0, 0.72, 0.1),
        pitch: -22.0,
        spine: [-6.0, -2.0, 2.0, 0.0],
        plant: [None, None, Some(STAND_FEET[0]), Some(STAND_FEET[1])],
        knee: KNEES_UP,
        effort: 0.4,
        ..Key::STAND
    };
    // The right foot back and its knee down: half kneeling on it, the left knee up.
    let half = Key {
        at: 0.62,
        hips: Vec3::new(0.0, 0.55, 0.16),
        pitch: -12.0,
        spine: [-4.0, -2.0, 2.0, -4.0],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.12, 0.07, -0.18)),
            Some(KNELT_FEET[1]),
        ],
        knee: [KNEES_UP[0], KNEES_DOWN[1]],
        effort: 0.5,
        ..Key::STAND
    };
    through(
        s,
        KNEEL_DOWN,
        KNEEL_DOWN_SECS,
        false,
        vec![standing(0.0), crouch, half, kneeling(1.0, 0.0)],
        0.55,
        1.0,
    )
}

fn kneel_up(s: &Skeleton) -> AnimationClip {
    // The left foot forward, then up off it.
    let half = Key {
        at: 0.35,
        hips: Vec3::new(0.0, 0.55, 0.16),
        pitch: -14.0,
        spine: [-4.0, -2.0, 2.0, -4.0],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.12, 0.07, -0.18)),
            Some(KNELT_FEET[1]),
        ],
        knee: [KNEES_UP[0], KNEES_DOWN[1]],
        effort: 0.5,
        ..Key::STAND
    };
    let push = Key {
        at: 0.65,
        hips: Vec3::new(0.0, 0.78, 0.02),
        pitch: -24.0,
        spine: [-6.0, -2.0, 2.0, 0.0],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.12, 0.07, -0.12)),
            Some(Vec3::new(0.12, 0.07, 0.25)),
        ],
        knee: KNEES_UP,
        effort: 0.8,
        ..Key::STAND
    };
    through(
        s,
        KNEEL_UP,
        KNEEL_UP_SECS,
        false,
        vec![kneeling(0.0, 0.0), half, push, standing(1.0)],
        0.0,
        0.45,
    )
}

/// A hand on its thigh (`side` −1 left, 1 right), as kneeling.
fn on_thigh(t: f32, side: f32) -> Waypoint {
    let f = Vec3::new(0.1 * side, -0.35, -1.0).normalize();
    (
        t,
        Vec3::new(0.15 * side, 0.42, -0.02),
        f,
        across(Vec3::NEG_Y, f),
    )
}

/// A cupped hand (`side` −1 left, 1 right), palm up, the little fingers together at `p`,
/// the fingers `down` toward the water (0 level).
fn cupped(t: f32, side: f32, p: Vec3, down: f32) -> Waypoint {
    let f = Vec3::new(-0.1 * side, -down, -1.0).normalize();
    (
        t,
        p + Vec3::new(0.04 * side, -0.01, 0.0) - f * FIST,
        f,
        across(Vec3::new(-0.3 * side, 1.0, 0.0), f),
    )
}

/// A wet hand on the face (`side` −1 left, 1 right), fingers up, palm to it, `dy` m below
/// the eyes.
fn on_face(t: f32, side: f32, dy: f32) -> Waypoint {
    let f = Vec3::new(-0.05 * side, 1.0, 0.1).normalize();
    let tip = FACE_AT + Vec3::new(0.025 * side, 0.06 - dy, 0.0);
    (t, tip - f * FIST * 1.6, f, across(Vec3::Z, f))
}

fn drink_from_hands(s: &Skeleton) -> AnimationClip {
    let secs = DRINK_HANDS_SECS;
    let k = |t: f32| t / secs;
    let path = |side: f32| {
        vec![
            on_thigh(0.0, side),
            cupped(0.7, side, WATER_AT + Vec3::new(0.0, 0.12, 0.05), 0.4),
            cupped(DRINK_SCOOP_AT, side, WATER_AT, 0.6),
            cupped(1.3, side, WATER_AT + Vec3::new(0.0, 0.03, 0.02), 0.1),
            cupped(2.0, side, MOUTH_AT + Vec3::new(0.0, -0.03, -0.04), 0.0),
            cupped(2.4, side, MOUTH_AT, -0.25),
            cupped(3.1, side, MOUTH_AT + Vec3::new(0.0, 0.01, 0.0), -0.35),
            cupped(3.5, side, MOUTH_AT + Vec3::new(0.0, -0.25, -0.1), 0.3),
            on_thigh(secs, side),
        ]
    };
    reach(
        s,
        DRINK_FROM_HANDS,
        secs,
        false,
        vec![
            kneeling(0.0, 0.0),
            leant(k(0.75), 1.0),
            leant(k(1.3), 0.9),
            over_hands(k(2.0), 0.3),
            over_hands(k(2.4), 1.0),
            // Drinking: the head tips back a little as the hands come up.
            Key {
                spine: [-8.0, -6.0, 0.0, 4.0],
                ..over_hands(k(3.1), 0.4)
            },
            over_hands(k(3.5), 0.0),
            kneeling(1.0, 0.0),
        ],
        [Some(path(-1.0)), Some(path(1.0))],
        ELBOWS,
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("open", 2, |_| 0.55)
    .with_event(DRINK_SCOOP_AT / secs, "scoop", None)
}

fn splash_face(s: &Skeleton) -> AnimationClip {
    let secs = SPLASH_SECS;
    let k = |t: f32| t / secs;
    let path = |side: f32| {
        let mut p = vec![on_thigh(0.0, side)];
        for (&scoop, &hit) in SPLASH_SCOOPS_AT.iter().zip(&SPLASHES_AT) {
            p.extend([
                cupped(
                    scoop - 0.25,
                    side,
                    WATER_AT + Vec3::new(0.0, 0.12, 0.05),
                    0.4,
                ),
                cupped(scoop, side, WATER_AT, 0.6),
                cupped(
                    scoop + 0.2,
                    side,
                    WATER_AT + Vec3::new(0.0, 0.04, 0.02),
                    0.1,
                ),
                on_face(hit - 0.08, side, 0.06),
                on_face(hit + 0.12, side, 0.0),
            ]);
        }
        // Both hands drawn down the face, then shaken off.
        p.extend([
            on_face(3.0, side, -0.02),
            on_face(3.35, side, 0.12),
            on_thigh(secs, side),
        ]);
        p
    };
    let mut keys = vec![kneeling(0.0, 0.0)];
    for (&scoop, &hit) in SPLASH_SCOOPS_AT.iter().zip(&SPLASHES_AT) {
        keys.extend([
            leant(k(scoop), 1.0),
            over_hands(k(hit - 0.1), 0.25),
            // The face screwed up into the splash, the head back.
            Key {
                spine: [-8.0, -6.0, 2.0, -4.0],
                ..over_hands(k(hit + 0.15), 0.0)
            },
        ]);
    }
    keys.extend([
        over_hands(k(3.0), 0.3),
        Key {
            spine: [-6.0, -4.0, 4.0, 6.0],
            ..over_hands(k(3.5), 0.0)
        },
        kneeling(1.0, 0.0),
    ]);
    let mut clip = reach(
        s,
        SPLASH_FACE,
        secs,
        false,
        keys,
        [Some(path(-1.0)), Some(path(1.0))],
        ELBOWS,
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("open", 2, |_| 0.6);
    for (&scoop, &hit) in SPLASH_SCOOPS_AT.iter().zip(&SPLASHES_AT) {
        clip = clip
            .with_event(scoop / secs, "scoop", None)
            .with_event(hit / secs, "splash", None);
    }
    clip
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        kneel_down(s),
        kneel_up(s),
        through(
            s,
            AT_WATER,
            4.0,
            true,
            vec![kneeling(0.0, 0.0), kneeling(0.5, 1.0), kneeling(1.0, 0.0)],
            0.0,
            1.0,
        ),
        drink_from_hands(s),
        splash_face(s),
    ]
}

pub(super) fn states() -> Vec<StateDef> {
    let state = |name: &str, node: NodeDef| StateDef {
        name: name.into(),
        node,
        speed: 1.0,
        speed_param: None,
    };
    vec![
        state(KNEEL_DOWN, NodeDef::one_shot(KNEEL_DOWN)),
        state(AT_WATER, NodeDef::clip(AT_WATER)),
        state(KNEEL_UP, NodeDef::one_shot(KNEEL_UP)),
    ]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    let up = Condition::param(KNEEL_WATER, Cmp::Gt, 0.5);
    let down = Condition::param(KNEEL_WATER, Cmp::Lt, 0.5);
    vec![
        TransitionDef::new("move", KNEEL_DOWN, up, 0.3),
        TransitionDef::new(KNEEL_DOWN, AT_WATER, Condition::Finished, 0.3),
        TransitionDef::new(AT_WATER, KNEEL_UP, down, 0.4),
        TransitionDef::new(KNEEL_UP, "move", Condition::Finished, 0.35).inertialize(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;
    use crate::xform::Xf;

    fn posed(s: &Skeleton, clip: &AnimationClip, t: f32) -> Vec<Xf> {
        let mut local = s.rest.clone();
        clip.sample(t, &ClipBinding::new(clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    #[test]
    fn kneeling_the_hands_reach_the_water_and_come_up_to_the_face() {
        let s = super::super::skeleton();
        let cs = clips(&s);
        let clip = |n: &str| cs.iter().find(|c| c.name == n).unwrap();
        let k = super::super::body_scale(&s);
        let at = |m: &[Xf], b: &str| m[s.bone(b)].t;
        let knelt = posed(&s, clip(AT_WATER), 0.0);
        for knee in ["lower_leg_l", "lower_leg_r"] {
            let y = at(&knelt, knee).y;
            assert!(y < 0.14 * k && y > 0.0, "{knee} down at {y}");
        }
        // Never through the ground, going down or getting up.
        for c in [clip(KNEEL_DOWN), clip(KNEEL_UP), clip(DRINK_FROM_HANDS)] {
            for i in 0..=24 {
                let m = posed(&s, c, c.duration * i as f32 / 24.0);
                let low = m.iter().map(|x| x.t.y).fold(f32::MAX, f32::min);
                assert!(low > -0.08 * k, "{} at {i}/24: {low}", c.name);
            }
        }
        // The scoop: the hands down in the water.
        let scoop = posed(&s, clip(DRINK_FROM_HANDS), DRINK_SCOOP_AT);
        let want = cupped(DRINK_SCOOP_AT, 1.0, WATER_AT, 0.6).1 * k;
        let got = at(&scoop, "hand_r");
        assert!(got.distance(want) < 0.06, "scooping {got} for {want}");
        // Drinking: the hands up under the face.
        let drink = posed(&s, clip(DRINK_FROM_HANDS), 2.4);
        let (head, hands) = (
            at(&drink, "head"),
            (at(&drink, "hand_l") + at(&drink, "hand_r")) * 0.5,
        );
        assert!(hands.y > head.y - 0.3 * k, "up to the mouth {hands} {head}");
        // The cupped hands' wrists come up in front of the chin, not beside the head.
        assert!(
            hands.z < head.z - 0.1 * k && hands.z > head.z - 0.3 * k && hands.x.abs() < 0.02,
            "under the face {hands} {head}"
        );
        // Splashing: both palms on the face, in front of it and close together, not over
        // the ears.
        let splash = posed(&s, clip(SPLASH_FACE), SPLASHES_AT[0]);
        let head = at(&splash, "head");
        for hand in ["hand_l", "hand_r"] {
            let h = at(&splash, hand);
            assert!(
                h.z < head.z - 0.08 * k && h.x.abs() < 0.06 * k && h.y > head.y - 0.2 * k,
                "{hand} on the face at {h}, the head at {head}"
            );
        }
    }
}
