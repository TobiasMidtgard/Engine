//! Hauling a tied captive to its feet and marching it off ([`crate::escort`] plays the
//! captor's side and eases the layers). Paired clips made like [`super::takedown`]'s, each
//! hand solved onto the other body as it is posed.
//!
//! * **Hauling up.** The captive lies on its face with its wrists tied ([`TIED_FACE_DOWN`]).
//!   Stand the captor at [`HAULER_AT`] in the captive's frame (by its right shoulder), turned
//!   [`HAUL_TURN`] to face it, and fire `haul_up` on the captor ([`HAUL_SECS`], played over its
//!   body) and `hauled_up` on the captive in the same frame; set the captor's `escorting` to 1.
//!   In that frame the game turns the captive's root [`HAULED_TURN`] about up and moves it
//!   [`HAULED_TO`] (its frame before turning, × height / 1.8): the captive's clip is made
//!   from there. The captor stoops, takes the collar in its right fist and the rope at the
//!   wrists in its left, and hauls: the captive's knees come under it, it kneels up, gets a
//!   foot forward and stands (event `on_feet` at [`STOOD_AT`]), and is turned by the rope to
//!   face the way the captor faces; the captor's right hand goes to its upper arm.
//! * **Marching.** Then the captive walks ahead and a little to the captor's left: the game
//!   keeps its root at [`ESCORT_AT`] in the captor's frame (facing the same way), moving both
//!   together ([`ESCORT_SPEED`] is a good pace). `escorting` (on the captor) eases
//!   [`ESCORT_HOLD`]: its upper body with the right fist round the captive's right arm above
//!   the elbow and the left on the rope at the wrists. Anyone whose `wrists_bound` is 1 walks
//!   and stands with its arms behind it, the wrists crossed ([`HANDS_BOUND`], eased from it).
//!   Setting `escorting` back to 0 lets go where they stand.
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::takedown::{Grip, Hand, Pair, braced, model_of, on, pair_clips_rerooted, turned};
use super::tie::{TIED_ARM, face_down_tied};
use super::water::with_hands;
use super::*;

pub const HAUL_UP: &str = "haul_up";
pub const HAULED_UP: &str = "hauled_up";
pub const HAUL_SECS: f32 = 4.6;
/// The captive on its feet (event `on_feet`), s.
pub const STOOD_AT: f32 = 4.1;
/// Where the captor stands (the captive's frame, m, × height / 1.8): by the right shoulder of
/// a body on its face, turned this far from the body's facing (degrees about up).
pub const HAULER_AT: Vec3 = Vec3::new(0.45, 0.0, -1.0);
pub const HAUL_TURN: f32 = 90.0;
/// Where the captive stands up, and how far it turns (its frame as it lay; with the trigger).
pub const HAULED_TO: Vec3 = Vec3::new(-0.1, 0.0, -0.8);
pub const HAULED_TURN: f32 = 90.0;
/// The captive's root in the captor's frame once it is up, facing the same way.
pub const ESCORT_AT: Vec3 = Vec3::new(HAULER_AT.z - HAULED_TO.z, 0.0, HAULED_TO.x - HAULER_AT.x);
// Ahead of the captor and a little to its left.
const _: () = assert!(ESCORT_AT.z < -0.3 && ESCORT_AT.x < 0.0 && ESCORT_AT.x > -0.4);
/// A good marching pace for the two, m/s (× height / 1.8).
pub const ESCORT_SPEED: f32 = 1.0;
/// The game's param on the captor (0/1).
pub const ESCORTING: &str = "escorting";
/// The eased layer weights: the captor's hold, the captive's tied arms (from `wrists_bound`).
pub const ESCORT_HOLD: &str = "escort_hold";
pub const HANDS_BOUND: &str = "hands_bound";
/// The layers' clips.
pub const ESCORT_CLIP: &str = "escort";
pub const TIED_WALK_CLIP: &str = "tied_walk";

/// The captive's root, as [`pair_clips_rerooted`] takes it.
const REROOT: (f32, Vec3) = (HAULED_TURN, HAULED_TO);

/// The captive in the captor's frame as it lay.
fn captive_from() -> (f32, Vec3) {
    (-HAUL_TURN, Vec3::new(HAULER_AT.z, 0.0, -HAULER_AT.x))
}

/// Standing tied: the upper arms back a little and in, the elbows bent, the wrists crossed
/// on the small of the back (found by a search over the arm's angles).
pub(super) const STOOD_TIED_ARM: Arm = Arm {
    flex: -15.0,
    abduct: -25.0,
    twist: 100.0,
    elbow: 50.0,
    ..TIED_ARM
};

/// Standing, the wrists tied behind it.
pub(super) fn tied_standing(at: f32) -> Key {
    Key {
        at,
        arm: [STOOD_TIED_ARM; 2],
        ..Key::STAND
    }
}

/// Standing tied where it was hauled to, turned, the feet held where they stand.
fn stood(at: f32) -> Key {
    let r = Quat::from_rotation_y(HAULED_TURN.to_radians());
    let foot = |x: f32| Some(r * Vec3::new(x, 0.073, -0.03) + HAULED_TO);
    Key {
        hips: HAULED_TO + tied_standing(0.0).hips,
        yaw: HAULED_TURN,
        plant: [None, None, foot(-0.117), foot(0.117)],
        ..tied_standing(at)
    }
}

fn captive_keys() -> Vec<Key> {
    let ph = |t: f32| t / HAUL_SECS;
    let lying = face_down_tied(0.0, 1.0);
    let tied = |k: Key| Key {
        arm: [TIED_ARM; 2],
        ..k
    };
    // On its feet the tied arms settle lower.
    let settling = |k: Key, w: f32| Key {
        arm: [TIED_ARM.lerp(&STOOD_TIED_ARM, w); 2],
        ..k
    };
    let feet = |l: Vec3, r: Vec3| [None, None, Some(l), Some(r)];
    vec![
        lying,
        // The collar taken: the head comes up.
        Key {
            at: ph(0.9),
            spine: [2.0, 2.0, 14.0, 18.0],
            ..lying
        },
        // Hauled by the collar: the hips come up first, the toes dragging.
        tied(Key {
            at: ph(1.3),
            hips: Vec3::new(0.0, 0.34, -0.74),
            pitch: -80.0,
            spine: [4.0, 4.0, 12.0, 16.0],
            leg: [[40.0, 6.0, 60.0, -50.0]; 2],
            plant: feet(Vec3::new(-0.13, 0.12, 0.02), Vec3::new(0.13, 0.12, 0.02)),
            knee: [Vec3::new(0.0, -1.0, -0.3); 2],
            effort: 0.9,
            ..Key::STAND
        }),
        // The knees drawn up under it.
        tied(Key {
            at: ph(1.7),
            hips: Vec3::new(0.0, 0.5, -0.8),
            pitch: -60.0,
            spine: [4.0, 4.0, 10.0, 14.0],
            leg: [[100.0, 6.0, 115.0, -50.0]; 2],
            plant: feet(Vec3::new(-0.12, 0.08, -0.38), Vec3::new(0.12, 0.08, -0.38)),
            knee: [Vec3::new(0.0, -0.3, -1.0); 2],
            effort: 0.8,
            ..Key::STAND
        }),
        // Up on its knees.
        tied(Key {
            at: ph(2.4),
            hips: Vec3::new(0.0, 0.54, -0.74),
            pitch: -6.0,
            spine: [-4.0, -4.0, -2.0, -10.0],
            leg: [[4.0, 6.0, 95.0, -30.0]; 2],
            plant: feet(Vec3::new(-0.12, 0.07, -0.3), Vec3::new(0.12, 0.07, -0.3)),
            knee: [Vec3::new(0.0, -1.0, -0.2); 2],
            effort: 0.5,
            ..Key::STAND
        }),
        // The right foot swung up through (it leads: the turn is to the left).
        tied(Key {
            at: ph(2.7),
            hips: Vec3::new(0.0, 0.57, -0.77),
            pitch: -10.0,
            spine: [-5.0, -5.0, -3.0, -9.0],
            leg: [[-4.0, 4.0, 96.0, -36.0], [70.0, 6.0, 100.0, 10.0]],
            plant: feet(Vec3::new(-0.12, 0.1, -0.32), Vec3::new(0.12, 0.24, -0.82)),
            knee: [Vec3::new(0.0, -1.0, -0.3), Vec3::new(0.0, 0.2, -1.0)],
            effort: 0.6,
            ..Key::STAND
        }),
        // The right foot down ahead.
        settling(
            Key {
                at: ph(3.0),
                hips: Vec3::new(0.0, 0.6, -0.8),
                pitch: -14.0,
                spine: [-6.0, -6.0, -4.0, -8.0],
                leg: [[-6.0, 4.0, 98.0, -40.0], [96.0, 6.0, 92.0, 2.0]],
                plant: feet(Vec3::new(-0.12, 0.12, -0.34), Vec3::new(0.06, 0.095, -1.02)),
                knee: [Vec3::new(0.0, -1.0, -0.4), Vec3::NEG_Z],
                effort: 0.6,
                ..Key::STAND
            },
            0.3,
        ),
        // Up over it, turning to its left, the left foot coming round.
        settling(
            Key {
                at: ph(3.6),
                hips: Vec3::new(-0.06, 0.84, -0.86),
                pitch: -18.0,
                yaw: 35.0,
                spine: [-4.0, -4.0, -2.0, -6.0],
                leg: [[-12.0, 4.0, 46.0, 10.0], [30.0, 4.0, 40.0, 0.0]],
                plant: feet(Vec3::new(-0.12, 0.2, -0.62), Vec3::new(-0.06, 0.095, -0.98)),
                knee: [Vec3::new(0.0, -0.6, -1.0), Vec3::NEG_Z],
                effort: 0.8,
                ..Key::STAND
            },
            0.7,
        ),
        // Stood, facing the captor's way.
        stood(ph(STOOD_AT)),
        stood(1.0),
    ]
}

/// Stooped or rising over the captive, the feet planted, the trunk turned `yaw` to the left.
fn hauling(at: f32, hips: Vec3, pitch: f32, yaw: f32, effort: f32) -> Key {
    Key {
        yaw,
        // The soles flat as the trunk bends.
        leg: [
            [10.0, 4.0, 18.0, -pitch * 1.3],
            [-2.0, 4.0, 16.0, -pitch * 1.3],
        ],
        ..braced(
            at,
            hips,
            pitch,
            0.0,
            [
                Vec3::new(-0.13, 0.074, -0.03),
                Vec3::new(0.13, 0.074, -0.01),
            ],
            effort,
        )
    }
}

/// Standing, the feet held where they stand.
fn planted(at: f32) -> Key {
    Key {
        at,
        plant: [
            None,
            None,
            Some(Vec3::new(-0.117, 0.073, -0.03)),
            Some(Vec3::new(0.117, 0.073, -0.03)),
        ],
        ..Key::STAND
    }
}

fn captor_keys() -> Vec<Key> {
    let ph = |t: f32| t / HAUL_SECS;
    vec![
        planted(0.0),
        // Stooping to the collar and the rope.
        hauling(ph(0.55), Vec3::new(0.0, 0.8, 0.18), -55.0, 0.0, 0.3),
        hauling(ph(0.95), Vec3::new(0.0, 0.7, 0.26), -76.0, 4.0, 0.6),
        // Hauling, rising with it as its knees come under.
        hauling(ph(1.7), Vec3::new(-0.06, 0.8, 0.2), -48.0, 16.0, 1.0),
        hauling(ph(2.4), Vec3::new(-0.14, 0.82, 0.12), -36.0, 34.0, 0.8),
        hauling(ph(3.0), Vec3::new(-0.12, 0.85, 0.09), -30.0, 30.0, 0.6),
        // Turning it by the rope.
        hauling(ph(3.6), Vec3::new(-0.03, 0.96, 0.03), -6.0, 8.0, 0.7),
        planted(ph(STOOD_AT + 0.1)),
        planted(1.0),
    ]
}

pub(super) type Target = (Vec3, Vec3, Vec3);

/// The back of the collar, the fist hooked over it.
fn collar(s: &Skeleton, m: &[Xf]) -> Target {
    let fingers = turned(s, m, "neck", Vec3::Y);
    let palm = turned(s, m, "neck", Vec3::NEG_Z);
    let at = on(s, m, "neck", Vec3::new(0.0, 0.0, 0.07));
    (at - fingers * 0.05 - palm * 0.03, fingers, palm)
}

/// The rope at the crossed wrists, taken from behind.
pub(super) fn rope(s: &Skeleton, m: &[Xf]) -> Target {
    let l = on(s, m, HAND[0], Vec3::new(0.0, 0.03, 0.0));
    let r = on(s, m, HAND[1], Vec3::new(0.0, 0.03, 0.0));
    let back = turned(s, m, "hips", Vec3::Z);
    let fingers = turned(s, m, "hips", Vec3::NEG_Y);
    let at = (l + r) * 0.5;
    (at + back * 0.06 - fingers * 0.04, fingers, -back)
}

/// Round the right arm above the elbow, from outside and behind, the fingers forward.
fn arm(s: &Skeleton, m: &[Xf]) -> Target {
    let side = turned(s, m, "chest", Vec3::X);
    let fingers = turned(s, m, "chest", Vec3::NEG_Z);
    let at = m[s.bone(UPPER_ARM[1])]
        .t
        .lerp(m[s.bone(LOWER_ARM[1])].t, 0.6);
    (at + side * 0.06 - fingers * 0.05, fingers, -side)
}

fn mix(a: Target, b: Target, u: f32) -> Target {
    let u = u.clamp(0.0, 1.0);
    let u = u * u * (3.0 - 2.0 * u);
    (
        a.0.lerp(b.0, u),
        a.1.lerp(b.1, u).normalize_or_zero(),
        a.2.lerp(b.2, u).normalize_or_zero(),
    )
}

/// When the right hand goes from the collar to the arm, s.
const TO_ARM: (f32, f32) = (3.0, 3.5);

/// The captor's right hand: the collar, then the arm.
fn right(s: &Skeleton, m: &[Xf], t: f32) -> Target {
    if t < TO_ARM.0 {
        collar(s, m)
    } else {
        mix(
            collar(s, m),
            arm(s, m),
            (t - TO_ARM.0) / (TO_ARM.1 - TO_ARM.0),
        )
    }
}

/// The left hand: the rope throughout.
fn left(s: &Skeleton, m: &[Xf], _t: f32) -> Target {
    rope(s, m)
}

const ELBOWS: [Vec3; 2] = [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.7, -0.6, 0.2)];

fn pair() -> Pair {
    let hand = |grip: Grip, side: usize, from: f32| Hand {
        own: None,
        grip: Some(grip),
        hold: vec![(from, 0.0), (from + 0.45, 1.0)],
        elbow: ELBOWS[side],
    };
    Pair {
        secs: HAUL_SECS,
        attacker: captor_keys(),
        victim: captive_keys(),
        attacker_hands: [hand(left, 0, 0.5), hand(right, 1, 0.4)],
        victim_hands: [Hand::free(), Hand::free()],
        attacker_floor: vec![(0.0, 0.0)],
        victim_floor: vec![(0.0, 1.0), (1.4, 1.0), (2.4, 0.0)],
        events: vec![(STOOD_AT, "on_feet")],
        victim_at: captive_from(),
    }
}

/// The captor standing behind the captive (at [`ESCORT_AT`], standing tied), its hands on
/// it as the haul leaves them.
fn escort_pose(s: &Skeleton) -> Vec<(&'static str, Xf)> {
    let k = body_scale(s);
    let mut captive = model_of(s, &Key::sample(s, &[tied_standing(0.0)], 0.0).1);
    for x in &mut captive {
        x.t += ESCORT_AT * k;
    }
    let stand = Key::sample(
        s,
        &[Key {
            at: 0.0,
            ..Key::STAND
        }],
        0.0,
    )
    .1;
    with_hands(s, stand, |_| {
        [(rope(s, &captive), 0), (arm(s, &captive), 1)].map(|((wrist, fingers, palm), side)| {
            Some(super::merry::HandGoal {
                wrist,
                fingers,
                palm,
                elbow: ELBOWS[side].normalize(),
            })
        })
    })
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let [captor, captive] = pair_clips_rerooted(s, &pair(), HAUL_UP, HAULED_UP, REROOT);
    let hold = escort_pose(s);
    let tied = Key::sample(s, &[tied_standing(0.0)], 0.0).1;
    vec![
        captor,
        captive,
        AnimationClip::from_fn(ESCORT_CLIP, 1.0, 2, true, move |_| hold.clone()),
        AnimationClip::from_fn(TIED_WALK_CLIP, 1.0, 2, true, move |_| tied.clone()),
    ]
}

/// The captor's hold over its whole upper body; the captive's tied arms over whatever its
/// trunk does.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let layer = |base: NodeDef, clip: &str, weight: &str, bones: Vec<String>| NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(NodeDef::clip(clip)),
        mask: BoneMaskDef {
            bones,
            include_children: true,
        },
        weight: Weight::param(weight),
        additive: false,
    };
    let tied = layer(
        base,
        TIED_WALK_CLIP,
        HANDS_BOUND,
        CLAVICLE.iter().map(|b| b.to_string()).collect(),
    );
    layer(tied, ESCORT_CLIP, ESCORT_HOLD, vec!["spine".into()])
}

pub(super) fn states() -> Vec<StateDef> {
    vec![StateDef {
        name: HAULED_UP.into(),
        node: NodeDef::one_shot(HAULED_UP),
        speed: 1.0,
        speed_param: None,
    }]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    vec![
        TransitionDef::new(
            TIED_FACE_DOWN,
            HAULED_UP,
            Condition::trigger(HAULED_UP),
            0.25,
        ),
        TransitionDef::new(HAULED_UP, "move", Condition::Finished, 0.0),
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

    fn lowest(m: &[Xf]) -> (f32, usize) {
        m.iter()
            .enumerate()
            .map(|(i, x)| (x.t.y, i))
            .fold((f32::MAX, 0), |a, b| if b.0 < a.0 { b } else { a })
    }

    /// The captive's pose (from its moved root) back in its frame as it lay.
    fn as_lay(m: Vec<Xf>) -> Vec<Xf> {
        let r = Quat::from_rotation_y(HAULED_TURN.to_radians());
        m.into_iter()
            .map(|x| Xf {
                t: r * x.t + HAULED_TO,
                r: r * x.r,
                ..x
            })
            .collect()
    }

    #[test]
    fn the_captive_is_hauled_up_and_turned_to_march() {
        let s = super::super::skeleton();
        let (captor, captive) = (clip(&s, HAUL_UP), clip(&s, HAULED_UP));
        let lying = posed(&s, &clip(&s, TIED_FACE_DOWN), 0.0);
        let walking = posed(&s, &clip(&s, TIED_WALK_CLIP), 0.0);
        let start = as_lay(posed(&s, &captive, 0.0));
        let end = posed(&s, &captive, HAUL_SECS);
        let mut off = vec![];
        for b in ["hips", "head", "foot_l", "foot_r", "hand_r", "hand_l"] {
            let i = s.bone(b);
            if start[i].t.distance(lying[i].t) >= 0.04 {
                off.push(format!(
                    "{b} at the start: {} for {}",
                    start[i].t, lying[i].t
                ));
            }
            if end[i].t.distance(walking[i].t) >= 0.04 {
                off.push(format!("{b} at the end: {} for {}", end[i].t, walking[i].t));
            }
        }
        assert!(off.is_empty(), "{off:#?}");
        // Standing tied: the wrists together on the small of the back.
        let (l, r) = (walking[s.bone("hand_l")].t, walking[s.bone("hand_r")].t);
        let hips = walking[s.bone("hips")].t;
        assert!(l.distance(r) < 0.12, "wrists apart: {l} {r}");
        assert!(
            l.z > hips.z + 0.08 && (0.8..1.2).contains(&l.y),
            "wrists at {l}"
        );
        let rot = Quat::from_rotation_y(HAUL_TURN.to_radians());
        let mut misses = vec![];
        for t in [1.0, 1.4, 1.8, 2.2, 2.6, 3.0, 3.6, 4.0, HAUL_SECS] {
            let b = as_lay(posed(&s, &captive, t));
            let m = posed(&s, &captor, t);
            for (side, grip) in [(0, left as Grip), (1, right as Grip)] {
                let (want, ..) = grip(&s, &b, t);
                let got = rot * m[s.bone(HAND[side])].t + HAULER_AT;
                if got.distance(want) >= 0.08 {
                    misses.push(format!("hand {side} at {t}: {got} for {want}"));
                }
            }
        }
        assert!(misses.is_empty(), "{misses:#?}");
        let flat_low = lowest(&lying).0;
        for i in 0..=(HAUL_SECS * 10.0) as usize {
            let t = i as f32 * 0.1;
            for (c, floor) in [(&captive, flat_low - 0.015), (&captor, -0.02)] {
                let (low, at) = lowest(&posed(&s, c, t));
                assert!(low > floor, "{} at {t}: {} at {low}", c.name, s.names[at]);
            }
        }
    }

    #[test]
    fn the_hold_takes_up_where_the_haul_leaves_off() {
        let s = super::super::skeleton();
        let hold = posed(&s, &clip(&s, ESCORT_CLIP), 0.0);
        let end = posed(&s, &clip(&s, HAUL_UP), HAUL_SECS);
        for b in ["hand_l", "hand_r", "lower_arm_l", "lower_arm_r", "head"] {
            let i = s.bone(b);
            assert!(
                hold[i].t.distance(end[i].t) < 0.03,
                "{b}: {} for {}",
                hold[i].t,
                end[i].t
            );
        }
        // Its hands on the captive walking ahead.
        let mut captive = posed(&s, &clip(&s, TIED_WALK_CLIP), 0.0);
        for x in &mut captive {
            x.t += ESCORT_AT;
        }
        for (side, (want, ..)) in [(0, rope(&s, &captive)), (1, arm(&s, &captive))] {
            let got = hold[s.bone(HAND[side])].t;
            assert!(got.distance(want) < 0.05, "hand {side}: {got} for {want}");
        }
    }
}
