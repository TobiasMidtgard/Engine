//! Dragging a body clear by the shoulders ([`crate::drag`] plays the dragger's side): the
//! dragger squats at the head of a body lying on its face, works both hands in under its
//! armpits, lifts its chest off the ground and walks backward bent low, the body sliding
//! after it face down, the head hanging and the legs trailing; then lowers it again. Paired
//! clips made like [`super::takedown`]'s, each hand solved onto the other body as it is posed.
//!
//! * **Frames.** The dragger stands at [`DRAG_FROM`] in the body's frame, turned
//!   [`DRAG_TURN`] (facing along it from the head end); while it is dragged the game keeps the
//!   body's root there relative to the dragger's, moving both together.
//! * **Dragger.** `grab_to_drag` ([`GRAB_SECS`], played over the body): down into a squat over
//!   the head, the hands in under the armpits (event `grabbed` at [`GRABBED_AT`]), and up into
//!   the drag. The game's `dragging_body` param (0/1) holds the graph in its dragging state:
//!   bent low, both hands under the armpits, standing or stepping backward by `speed`
//!   ([`DRAG_SPEED`] for the steps; the game moves the root, backward). `let_go_drag`
//!   ([`LET_GO_SECS`]) lowers it and stands (event `let_go` at [`LET_GO_AT`]); the game sets
//!   `dragging_body` to 0 with it.
//! * **Body** (graph states, from [`DRAG_LIES`]: knocked out or dead on its face): on the
//!   game's `grabbed_to_drag` its chest is lifted, then it lies `dragged` (the same clip for
//!   both); on `dropped_from_drag` it is lowered back onto its face and lies as before.
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::market::{REST_L, REST_R, at};
use super::merry::HandGoal;
use super::takedown::{Hand, Pair, face_down, model_of, on, pair_clips, turned};
use super::water::with_hands;
use super::*;

pub const GRAB_TO_DRAG: &str = "grab_to_drag";
pub const GRAB_SECS: f32 = 1.8;
/// The hands are under the armpits (event `grabbed`), s.
pub const GRABBED_AT: f32 = 0.6;
pub const LET_GO_DRAG: &str = "let_go_drag";
pub const LET_GO_SECS: f32 = 1.3;
/// The chest is down and the hands come out (event `let_go`), s.
pub const LET_GO_AT: f32 = 0.8;
/// The game's param on the dragger (0/1), and the graph state it holds.
pub const DRAGGING_BODY: &str = "dragging_body";
pub const DRAGGING: &str = "dragging";
/// How fast the dragging steps go backward, m/s (×height/1.8).
pub const DRAG_SPEED: f32 = 0.7;
/// The dragger's clips in its dragging state: standing, stepping back, and its upper body.
pub const DRAG_HOLD: &str = "drag_hold";
pub const DRAG_BACK: &str = "drag_back";
pub const DRAG_UPPER: &str = "drag_upper";

/// The body's triggers, clips and states.
pub const GRABBED_TO_DRAG: &str = "grabbed_to_drag";
pub const DRAGGED: &str = "dragged";
pub const DROPPED_FROM_DRAG: &str = "dropped_from_drag";
/// The lying states a body can be dragged from, and its states for each.
pub const DRAG_LIES: [&str; 2] = [OUT_COLD_FRONT, DEAD_FACE_DOWN];
const GRABBED_STATES: [&str; 2] = ["grabbed_front", "grabbed_dead"];
const DRAGGED_STATES: [&str; 2] = ["dragged_front", "dragged_dead"];
const DROPPED_STATES: [&str; 2] = ["dropped_front", "dropped_dead"];

/// Where the dragger stands, in the body's frame (m, ×height/1.8), and how it is turned
/// from the body (degrees about up): at the head of a body lying on its face, facing along it.
pub const DRAG_FROM: Vec3 = Vec3::new(0.0, 0.0, -1.85);
pub const DRAG_TURN: f32 = 180.0;

/// The body's root in the dragger's frame.
fn body_at() -> (f32, Vec3) {
    let r = Quat::from_rotation_y(-DRAG_TURN.to_radians());
    (-DRAG_TURN, r * -DRAG_FROM)
}

/// The dragged body: the chest lifted off the ground by the armpits, the head hanging, the
/// arms dangling and the legs trailing on the ground behind.
fn dragged(at: f32, sway: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.02 * sway, 0.2, KO_LIES_AT.z - 0.12),
        pitch: -53.0,
        roll: 2.0 * sway,
        spine: [8.0, 8.0, 2.0, -24.0],
        tilt: [0.0, 1.5 * sway, 2.0 * sway, 3.0 * sway],
        arm: [Arm {
            flex: 56.0,
            abduct: -4.0,
            elbow: 18.0,
            twist: 20.0,
            ..Arm::HANG
        }; 2],
        leg: [[-8.0, 4.0, 12.0, -40.0], [-6.0, 6.0, 16.0, -40.0]],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.12, 0.06, 0.1)),
            Some(Vec3::new(0.12, 0.06, 0.12)),
        ],
        knee: [Vec3::NEG_Y; 2],
        elbow: Key::ELBOWS_BACK,
        effort: 0.0,
        ..Key::STAND
    }
}

/// Under the armpit (`side` 0 left, 1 right) of a body lying on its face, the hand slid in
/// from its head end: the fingers along its side toward the hips, the palm up into it.
fn armpit(s: &Skeleton, v: &[Xf], side: usize) -> (Vec3, Vec3, Vec3) {
    let x = if side == 0 { 0.03 } else { -0.03 };
    (
        on(s, v, UPPER_ARM[side], Vec3::new(x, -0.03, -0.07)),
        turned(s, v, "chest", Vec3::new(0.0, -1.0, -0.3)),
        turned(s, v, "chest", Vec3::new(0.0, -0.3, 1.0)),
    )
}

/// The dragger's left hand under the body's right armpit (facing each other, they swap).
fn armpit_l(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    armpit(s, v, 1)
}

fn armpit_r(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    armpit(s, v, 0)
}

/// The legs of the dragging state: standing low with the left foot back, or stepping
/// backward.
fn drag_legs(s: &Skeleton, moving: bool) -> AnimationClip {
    let low = Gait {
        pitch: CROUCH_PITCH - 8.0,
        sink: CROUCH_SINK * 0.7,
        lean: CROUCH_LEAN,
        ..Gait::STILL
    };
    if moving {
        step_cycle(
            s,
            DRAG_BACK,
            Gait {
                dir: -Vec2::Y,
                speed: DRAG_SPEED,
                secs: 1.15,
                stance: 0.66,
                lift: 0.05,
                ..low
            },
        )
    } else {
        step_cycle(
            s,
            DRAG_HOLD,
            Gait {
                secs: 2.4,
                stagger: 0.12,
                ..low
            },
        )
    }
}

/// The dragger bent low over the body (its hips as the dragging legs hold them).
fn drag_key(at: f32, breath: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, HIPS_HEIGHT - CROUCH_SINK * 0.7 - 0.03, 0.0),
        pitch: CROUCH_PITCH - 8.0,
        spine: [-22.0 - breath, -20.0, -12.0, 16.0],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.13, 0.08, -0.12)),
            Some(Vec3::new(0.13, 0.08, 0.12)),
        ],
        knee: [Vec3::NEG_Z; 2],
        effort: 0.8,
        ..Key::STAND
    }
}

/// The dragger's upper body while dragging: the hands under the dragged body's armpits.
fn drag_upper(s: &Skeleton) -> AnimationClip {
    let legs = drag_legs(s, false);
    let binding = crate::clip::ClipBinding::new(&legs, s);
    let body = placed(s, model_of(s, &Key::sample(s, &[dragged(0.0, 0.0)], 0.0).1));
    AnimationClip::from_fn(DRAG_UPPER, 2.4, 25, true, move |ph| {
        let mut local = s.rest.clone();
        legs.sample(ph * legs.duration, &binding, &mut local);
        let hips = local[s.bone("hips")];
        let breath = (1.0 - (ph * std::f32::consts::TAU).cos()) * 1.5;
        let mut pose = Key::sample(s, &[drag_key(0.0, breath)], 0.0).1;
        for (b, x) in &mut pose {
            if *b == "hips" {
                *x = hips;
            }
        }
        with_hands(s, pose, |_| {
            [0, 1].map(|side| {
                let (wrist, fingers, palm) = armpit(s, &body, 1 - side);
                Some(HandGoal {
                    wrist,
                    fingers,
                    palm,
                    elbow: Vec3::new(if side == 0 { -1.0 } else { 1.0 }, -0.3, 0.2),
                })
            })
        })
    })
}

/// The body's model frames `m` in the dragger's frame.
fn placed(s: &Skeleton, mut m: Vec<Xf>) -> Vec<Xf> {
    let (turn, d) = body_at();
    let r = Quat::from_rotation_y(turn.to_radians());
    let d = d * body_scale(s);
    for x in &mut m {
        x.t = r * x.t + d;
        x.r = r * x.r;
    }
    m
}

/// Squatting over the head, then up into the drag.
fn grab() -> Pair {
    let secs = GRAB_SECS;
    let ph = |t: f32| t / secs;
    let squat = |t: f32, effort: f32| Key {
        at: ph(t),
        hips: Vec3::new(0.0, 0.42, -0.02),
        pitch: -46.0,
        spine: [-20.0, -18.0, -10.0, 12.0],
        leg: [[100.0, 14.0, 120.0, 20.0], [96.0, 14.0, 116.0, 20.0]],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.3, 0.08, -0.12)),
            Some(Vec3::new(0.3, 0.08, 0.0)),
        ],
        // The knees wide, the head between them.
        knee: [Vec3::new(-0.8, 0.2, -1.0), Vec3::new(0.8, 0.2, -1.0)],
        effort,
        ..Key::STAND
    };
    let attacker = vec![
        Key {
            at: 0.0,
            ..Key::STAND
        },
        squat(0.5, 0.4),
        squat(GRABBED_AT + 0.1, 0.8),
        drag_key(ph(1.5), 0.0),
        drag_key(1.0, 0.0),
    ];
    let victim = vec![
        face_down(0.0),
        face_down(ph(GRABBED_AT + 0.05)),
        dragged(ph(1.5), 0.0),
        dragged(1.0, 0.0),
    ];
    let under = |side: usize| Hand {
        own: Some(vec![
            at(0.0, if side == 0 { REST_L } else { REST_R }),
            at(secs, if side == 0 { REST_L } else { REST_R }),
        ]),
        grip: Some(if side == 0 { armpit_l } else { armpit_r }),
        hold: vec![(0.2, 0.0), (GRABBED_AT, 1.0)],
        elbow: Vec3::new(if side == 0 { -1.0 } else { 1.0 }, -0.3, 0.2),
    };
    Pair {
        secs,
        attacker,
        victim,
        attacker_hands: [under(0), under(1)],
        victim_hands: [Hand::free(), Hand::free()],
        attacker_floor: vec![],
        victim_floor: vec![(0.0, 1.0)],
        events: vec![(GRABBED_AT, "grabbed")],
        victim_at: body_at(),
    }
}

/// Lowered back onto its face; the hands out and up.
fn let_go() -> Pair {
    let secs = LET_GO_SECS;
    let ph = |t: f32| t / secs;
    let low = Key {
        at: ph(LET_GO_AT),
        hips: Vec3::new(0.0, 0.42, -0.02),
        pitch: -46.0,
        spine: [-20.0, -18.0, -10.0, 12.0],
        leg: [[96.0, 14.0, 116.0, 20.0], [92.0, 14.0, 112.0, 20.0]],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.3, 0.08, -0.12)),
            Some(Vec3::new(0.3, 0.08, 0.0)),
        ],
        // The knees wide, the head between them.
        knee: [Vec3::new(-0.8, 0.2, -1.0), Vec3::new(0.8, 0.2, -1.0)],
        effort: 0.5,
        ..Key::STAND
    };
    let attacker = vec![
        drag_key(0.0, 0.0),
        low,
        Key {
            at: 1.0,
            ..Key::STAND
        },
    ];
    let victim = vec![dragged(0.0, 0.0), face_down(ph(LET_GO_AT)), face_down(1.0)];
    let under = |side: usize| Hand {
        own: Some(vec![
            at(0.0, if side == 0 { REST_L } else { REST_R }),
            at(secs, if side == 0 { REST_L } else { REST_R }),
        ]),
        grip: Some(if side == 0 { armpit_l } else { armpit_r }),
        hold: vec![(0.0, 1.0), (LET_GO_AT, 1.0), (LET_GO_AT + 0.25, 0.0)],
        elbow: Vec3::new(if side == 0 { -1.0 } else { 1.0 }, -0.3, 0.2),
    };
    Pair {
        secs,
        attacker,
        victim,
        attacker_hands: [under(0), under(1)],
        victim_hands: [Hand::free(), Hand::free()],
        attacker_floor: vec![],
        victim_floor: vec![(0.0, 1.0)],
        events: vec![(LET_GO_AT, "let_go")],
        victim_at: body_at(),
    }
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let mut out: Vec<AnimationClip> = pair_clips(s, &grab(), GRAB_TO_DRAG, GRABBED_TO_DRAG)
        .into_iter()
        .chain(pair_clips(s, &let_go(), LET_GO_DRAG, DROPPED_FROM_DRAG))
        .collect();
    out.push(drag_legs(s, false));
    out.push(drag_legs(s, true));
    out.push(drag_upper(s));
    // The dragged body, swaying a little as it is hauled along.
    out.push(
        AnimationClip::from_fn(DRAGGED, 1.15, 25, true, |ph| {
            let sway = (ph * std::f32::consts::TAU).sin();
            Key::sample(s, &[dragged(0.0, sway)], 0.0).1
        })
        .with_curve("floor", 2, |_| 1.0),
    );
    out
}

/// The dragger's dragging state: its legs by `speed` (standing, or stepping back), its upper
/// body bent over the body with the hands under the armpits.
fn dragging_node() -> NodeDef {
    NodeDef::Layer {
        base: Box::new(NodeDef::Blend1d {
            param: "speed".into(),
            children: vec![
                Blend1dChild {
                    at: 0.0,
                    node: NodeDef::clip(DRAG_HOLD),
                },
                Blend1dChild {
                    at: DRAG_SPEED,
                    node: NodeDef::clip(DRAG_BACK),
                },
            ],
            sync: true,
            match_speed: true,
        }),
        overlay: Box::new(NodeDef::clip(DRAG_UPPER)),
        mask: BoneMaskDef {
            bones: vec!["spine".into()],
            include_children: true,
        },
        weight: Weight::default(),
        additive: false,
    }
}

pub(super) fn states() -> Vec<StateDef> {
    let state = |name: &str, node: NodeDef| StateDef {
        name: name.into(),
        node,
        speed: 1.0,
        speed_param: None,
    };
    let mut v = vec![state(DRAGGING, dragging_node())];
    for i in 0..DRAG_LIES.len() {
        v.push(state(GRABBED_STATES[i], NodeDef::one_shot(GRABBED_TO_DRAG)));
        v.push(state(DRAGGED_STATES[i], NodeDef::clip(DRAGGED)));
        v.push(state(
            DROPPED_STATES[i],
            NodeDef::one_shot(DROPPED_FROM_DRAG),
        ));
    }
    v
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    let mut v = vec![
        TransitionDef::new(
            "move",
            DRAGGING,
            Condition::param(DRAGGING_BODY, Cmp::Gt, 0.5),
            0.3,
        ),
        TransitionDef::new(
            DRAGGING,
            "move",
            Condition::param(DRAGGING_BODY, Cmp::Lt, 0.5),
            0.35,
        ),
    ];
    for (i, lie) in DRAG_LIES.iter().enumerate() {
        v.extend([
            TransitionDef::new(
                lie,
                GRABBED_STATES[i],
                Condition::trigger(GRABBED_TO_DRAG),
                0.0,
            ),
            TransitionDef::new(
                GRABBED_STATES[i],
                DRAGGED_STATES[i],
                Condition::Finished,
                0.0,
            ),
            TransitionDef::new(
                DRAGGED_STATES[i],
                DROPPED_STATES[i],
                Condition::trigger(DROPPED_FROM_DRAG),
                0.0,
            ),
            TransitionDef::new(DROPPED_STATES[i], lie, Condition::Finished, 0.0),
        ]);
    }
    v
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
        clips(s).into_iter().find(|c| c.name == name).unwrap()
    }

    /// The dragging state's pose: the standing legs with the upper body laid over them.
    fn dragging_pose(s: &Skeleton) -> Vec<Xf> {
        let (legs, upper) = (clip(s, DRAG_HOLD), clip(s, DRAG_UPPER));
        let mut local = s.rest.clone();
        legs.sample(0.0, &ClipBinding::new(&legs, s), &mut local);
        let mut top = s.rest.clone();
        upper.sample(0.0, &ClipBinding::new(&upper, s), &mut top);
        let spine = s.bone("spine");
        for i in 0..local.len() {
            let mut b = Some(i);
            while let Some(j) = b {
                if j == spine {
                    local[i] = top[i];
                    break;
                }
                b = s.parents[j].map(|p| p as usize);
            }
        }
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    #[test]
    fn the_hands_stay_under_the_armpits() {
        let s = super::super::skeleton();
        // The dragging state and the grab's and let-go's ends agree, hands on the body.
        let body = placed(&s, posed(&s, &clip(&s, DRAGGED), 0.0));
        let held = dragging_pose(&s);
        for side in 0..2 {
            let want = armpit(&s, &body, 1 - side).0;
            let got = held[s.bone(HAND[side])].t;
            assert!(
                got.distance(want) < 0.05,
                "dragging hand {side} {got} vs {want}"
            );
            // Within the dragger's reach, ahead and low.
            assert!(want.z < -0.25 && want.y < 0.75, "armpit {side} at {want}");
        }
        for (name, body_clip, t) in [
            (GRAB_TO_DRAG, GRABBED_TO_DRAG, GRABBED_AT),
            (GRAB_TO_DRAG, GRABBED_TO_DRAG, GRAB_SECS),
            (LET_GO_DRAG, DROPPED_FROM_DRAG, 0.0),
            (LET_GO_DRAG, DROPPED_FROM_DRAG, LET_GO_AT),
        ] {
            let a = posed(&s, &clip(&s, name), t);
            let v = placed(&s, posed(&s, &clip(&s, body_clip), t));
            for side in 0..2 {
                let want = armpit(&s, &v, 1 - side).0;
                let got = a[s.bone(HAND[side])].t;
                assert!(
                    got.distance(want) < 0.05,
                    "{name} hand {side} at {t}: {got} vs {want}"
                );
            }
        }
        // The grab ends as the dragging state holds the body.
        let end = posed(&s, &clip(&s, GRAB_TO_DRAG), GRAB_SECS);
        for b in ["head", "hand_l", "hand_r"] {
            let (p, q) = (end[s.bone(b)].t, held[s.bone(b)].t);
            assert!(p.distance(q) < 0.08, "grab end {b} {p} vs dragging {q}");
        }
    }

    #[test]
    fn the_body_slides_along_the_ground() {
        let s = super::super::skeleton();
        let v = posed(&s, &clip(&s, DRAGGED), 0.0);
        for b in ["foot_l", "foot_r", "lower_leg_l", "lower_leg_r", "hips"] {
            let y = v[s.bone(b)].t.y;
            assert!(y < 0.3, "dragged {b} {y} up off the ground");
        }
        let chest = v[s.bone("chest")].t.y;
        assert!(chest > 0.25, "the chest {chest} not lifted");
        // Back on its face where it lay once let go.
        let down = posed(&s, &clip(&s, DROPPED_FROM_DRAG), LET_GO_SECS);
        let lie = model_of(&s, &Key::sample(&s, &[face_down(0.0)], 0.0).1);
        for b in ["hips", "head", "hand_l", "foot_r"] {
            let (p, q) = (down[s.bone(b)].t, lie[s.bone(b)].t);
            assert!(p.distance(q) < 0.02, "let go {b} {p} vs lying {q}");
        }
    }
}
