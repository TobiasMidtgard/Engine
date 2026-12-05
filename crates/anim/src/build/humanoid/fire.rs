//! People in a fire (the tavern burning, NPC AI's flee, fetch-water and watch roles):
//!
//! - `smoke` (0..1): the left forearm held across the mouth and nose, the head down, over
//!   walking and running: getting out through smoke.
//! - `cough` (trigger): a coughing fit, bent over a fist at the mouth, three coughs (the
//!   `cough` event at each), the legs walking on under it.
//! - `aghast` (0 or 1): watching it burn: the hands go to the head, then one over the mouth
//!   and the other arm across the belly, then the hands clasped before it, the head shaking, the
//!   eyes wide (the `fear` curve). A loop.
//! - `draw_water` (0 or 1): hauling a bucket up a well hand over hand, braced and leaning back
//!   (before `carry` and `throw`, [`super::acts`]).

use engine_core::prelude::*;

use super::cast::{DOWN, Hand, clip, key, stand};
use super::trades::{at_work, clasped, looped, pose};
use super::{Arm, Key};
use crate::build::keyed;
use crate::clip::AnimationClip;
use crate::graph::{BoneMaskDef, Cmp, Condition, NodeDef, StateDef, TransitionDef, Weight};
use crate::skeleton::Skeleton;

/// Covering the mouth and nose from smoke (0..1).
pub const SMOKE: &str = "smoke";
/// A coughing fit (trigger).
pub const COUGH: &str = "cough";
/// Watching in horror (0 or 1).
pub const AGHAST: &str = "aghast";
/// Hauling a bucket up a well (0 or 1).
pub const DRAW_WATER: &str = "draw_water";

/// The states.
pub const COUGHING: &str = "coughing";
pub const AGHAST_WATCHING: &str = "aghast_watching";
pub const DRAWING_WATER: &str = "drawing_water";

const COUGH_SECS: f32 = 1.8;
/// When each cough comes, s.
pub const COUGHS: [f32; 3] = [0.35, 0.8, 1.2];
const AGHAST_SECS: f32 = 10.0;
const DRAW_SECS: f32 = 2.4;

/// Where the left wrist is held with the forearm across the face, from the feet, standing.
const SMOKE_WRIST: Vec3 = Vec3::new(0.1, 1.55, -0.13);

/// The smoke arm: the forearm across before the mouth and nose, the elbow out to the left.
fn smoke_arm(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn("smoke_arm", 1.0, 2, true, move |_| {
        let k = Key {
            arm: [
                Arm {
                    flex: 75.0,
                    twist: 30.0,
                    abduct: 30.0,
                    elbow: 135.0,
                    wrist: 0.0,
                    protract: 8.0,
                    elevate: 6.0,
                },
                super::RELAXED,
            ],
            plant: [Some(SMOKE_WRIST), None, None, None],
            // The elbow out to the left and a little down, the forearm level across the face.
            elbow: [Vec3::new(-1.0, -0.3, -0.3), Key::ELBOWS_BACK[1]],
            ..Key::STAND
        };
        pose(s, k, 0.0)
    })
}

/// Head down and shoulders in, added over the walk.
fn smoke_hunch(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn("smoke_hunch", 1.0, 2, true, move |_| {
        let mut p = super::PoseBuilder::new(s);
        super::spine(&mut p, [-6.0, -6.0, -4.0, -10.0], [0.0; 4], [0.0; 4]);
        p.take()
    })
}

/// A fist at the mouth (the right hand).
fn at_mouth() -> Hand {
    Hand {
        arm: Arm {
            flex: 60.0,
            twist: 20.0,
            abduct: -10.0,
            elbow: 130.0,
            wrist: 0.0,
            protract: 6.0,
            elevate: 4.0,
        },
        turn: 0.0,
        bend: 0.0,
    }
}

fn coughing(s: &Skeleton) -> AnimationClip {
    let bent = |at: f32, jolt: f32| {
        let bow = 30.0 + 14.0 * jolt;
        let lean = bow.to_radians();
        // The mouth comes forward and down as the trunk bows.
        let mouth = Vec3::new(
            0.03,
            1.5 - 0.5 * (1.0 - lean.cos()) - 0.08,
            -0.12 - 0.45 * lean.sin(),
        );
        key(
            at,
            Key {
                pitch: -0.4 * bow,
                spine: [-0.3 * bow, -0.3 * bow, -0.1 * bow, -0.2 * bow],
                plant: [None, Some(mouth), None, None],
                // The elbow down under the fist.
                elbow: [Key::ELBOWS_BACK[0], Vec3::new(0.3, -1.0, -0.4)],
                effort: 0.5 + 0.5 * jolt,
                ..Key::STAND
            },
            [DOWN, at_mouth()],
        )
    };
    let mut keys = vec![stand(0.0), bent(0.15, 0.0)];
    for c in COUGHS {
        let ph = c / COUGH_SECS;
        keys.push(bent(ph - 0.03, 0.0));
        keys.push(bent(ph + 0.02, 1.0));
        keys.push(bent(ph + 0.1, 0.2));
    }
    keys.push(stand(1.0));
    let mouth: Vec<(f32, f32)> = COUGHS
        .iter()
        .flat_map(|c| {
            let ph = c / COUGH_SECS;
            [(ph - 0.02, 0.0), (ph + 0.02, 0.45), (ph + 0.09, 0.0)]
        })
        .collect();
    let mut clip = clip(s, COUGHING, COUGH_SECS, false, keys)
        .with_curve("shout", 55, move |ph| keyed(ph, &mouth));
    for c in COUGHS {
        clip = clip.with_event(c / COUGH_SECS, "cough", Some("head"));
    }
    clip
}

/// The right hand over the mouth: the palm on the lips, the fingers across toward the left
/// cheek (found by search: `tests::probe_mouth_arm`).
const MOUTH_ARM: Arm = Arm {
    flex: 1.0,
    twist: 36.0,
    abduct: 51.0,
    elbow: 145.0,
    wrist: 10.0,
    protract: 4.0,
    elevate: 6.0,
};

/// The aghast watcher's pose `t` seconds into the loop, with `mouth` the right arm's joint
/// angles while its hand is over the mouth.
fn aghast_key(t: f32, mouth: Arm) -> Key {
    // Each pose's wrists (left, right) from the feet.
    let head = [Vec3::new(-0.11, 1.74, 0.0), Vec3::new(0.11, 1.74, 0.0)];
    let at_mouth = [Vec3::new(0.1, 1.06, -0.15), MOUTH_WRIST];
    let wring = [Vec3::new(-0.035, 1.36, -0.2), Vec3::new(0.035, 1.36, -0.2)];
    let down = [Vec3::new(-0.24, 0.9, -0.02), Vec3::new(0.24, 0.9, -0.02)];
    // Where each pose's elbows point (chest frame): back and out at rest, out to the sides
    // with the hands on the head, down under the hand at the mouth (the other at the side of
    // the arm across the belly), down with the hands clasped before the mouth.
    let back = Key::ELBOWS_BACK;
    let out = [Vec3::new(-1.0, 0.2, -0.3), Vec3::new(1.0, 0.2, -0.3)];
    let under = [Vec3::new(-1.0, -0.6, 0.3), MOUTH_ELBOW];
    let tucked = [Vec3::new(-0.4, -1.0, 0.0), Vec3::new(0.4, -1.0, 0.0)];
    let poses = [
        (0.0, down, back),
        (0.9, head, out),
        (3.2, head, out),
        (3.9, at_mouth, under),
        (6.4, at_mouth, under),
        (7.0, wring, tucked),
        (9.3, wring, tucked),
        (AGHAST_SECS, down, back),
    ];
    let i = poses
        .windows(2)
        .position(|w| t <= w[1].0)
        .unwrap_or(poses.len() - 2);
    let (a, b) = (poses[i], poses[i + 1]);
    let u = ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    let u = u * u * (3.0 - 2.0 * u);
    let wrists = [a.1[0].lerp(b.1[0], u), a.1[1].lerp(b.1[1], u)];
    let elbow = [a.2[0].lerp(b.2[0], u), a.2[1].lerp(b.2[1], u)];
    // The joint angles the hands are held at: the prayer clasp at the end, the right hand
    // turned onto the mouth.
    let clasp = keyed(t, &[(6.4, 0.0), (7.0, 1.0), (9.3, 1.0), (AGHAST_SECS, 0.0)]);
    let over = keyed(t, &[(3.2, 0.0), (3.9, 1.0), (6.4, 1.0), (7.0, 0.0)]);
    let ph = t / AGHAST_SECS;
    let sway = (std::f32::consts::TAU * ph * 2.0).sin();
    let raised = Arm {
        flex: 50.0,
        twist: -20.0,
        abduct: 40.0,
        elbow: 120.0,
        wrist: 0.0,
        protract: 4.0,
        elevate: 6.0,
    };
    let held = raised.lerp(&clasped(), clasp);
    Key {
        elbow,
        arm: [held, held.lerp(&mouth, over)],
        spine: [-2.0, -3.0, 2.0, 3.0 + 2.0 * sway],
        hips: Vec3::new(0.012 * sway, 0.975, 0.0),
        ..at_work(
            0.0,
            [Vec3::new(-0.13, 0.08, 0.0), Vec3::new(0.14, 0.08, 0.04)],
            wrists,
            0.15,
        )
    }
}

/// The right wrist with the hand over the mouth, and where its elbow points (chest frame).
const MOUTH_WRIST: Vec3 = Vec3::new(0.07, 1.64, -0.17);
const MOUTH_ELBOW: Vec3 = Vec3::new(0.3, -1.0, -0.4);

/// Watching it burn: hands to the head, a hand over the mouth, the hands clasped.
fn aghast(s: &Skeleton) -> AnimationClip {
    let key = move |ph: f32| aghast_key(ph * AGHAST_SECS, MOUTH_ARM);
    // The head shaking slowly, "no", behind the hand.
    let look = |ph: f32| {
        let t = ph * AGHAST_SECS;
        let shake = keyed(t, &[(3.9, 0.0), (4.3, 1.0), (6.0, 1.0), (6.4, 0.0)]);
        14.0 * shake * (std::f32::consts::TAU * t / 1.3).sin()
    };
    // Hands flat on the head, then the right flat over the mouth.
    let head_open = |t: f32| keyed(t, &[(0.3, 0.0), (0.9, 0.8), (3.2, 0.8), (3.9, 0.0)]);
    let mouth_open = |t: f32| keyed(t, &[(3.2, 0.0), (3.9, 0.8), (6.4, 0.8), (7.0, 0.0)]);
    let keys = (AGHAST_SECS * 10.0) as usize + 1;
    looped(s, AGHAST_WATCHING, AGHAST_SECS, key, look)
        .with_curve("fear", 2, |_| 0.7)
        .with_curve("open", keys, move |ph| head_open(ph * AGHAST_SECS))
        .with_curve("open_r", keys, move |ph| mouth_open(ph * AGHAST_SECS))
}

/// Hauling a well rope hand over hand: one hand reaches up the rope as the other pulls down.
fn drawing_water(s: &Skeleton) -> AnimationClip {
    let up = Vec3::new(0.0, 1.55, -0.4);
    let low = Vec3::new(0.0, 1.05, -0.24);
    let key = move |ph: f32| {
        // Two hauls a round, one with each hand.
        let pull = |offset: f32| {
            let x = (ph + offset).fract();
            // Pulled down over most of it, reaching back up quickly.
            if x < 0.7 {
                let u = x / 0.7;
                up.lerp(low, u * u * (3.0 - 2.0 * u))
            } else {
                let u = (x - 0.7) / 0.3;
                low.lerp(up, u * u * (3.0 - 2.0 * u))
            }
        };
        let side = Vec3::X * 0.03;
        let (l, r) = (pull(0.5) - side, pull(0.0) + side);
        let heave = (std::f32::consts::TAU * ph * 2.0).sin();
        Key {
            spine: [3.0 + 2.0 * heave, 2.0, 0.0, -6.0],
            ..at_work(
                -4.0,
                [Vec3::new(-0.16, 0.08, -0.12), Vec3::new(0.16, 0.08, 0.14)],
                [l, r],
                0.55 + 0.2 * heave,
            )
        }
    };
    looped(s, DRAWING_WATER, DRAW_SECS, key, |_| 0.0)
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        smoke_arm(s),
        smoke_hunch(s),
        coughing(s),
        aghast(s),
        drawing_water(s),
    ]
}

/// The states; `legs` puts the walking legs under the cough.
pub(super) fn states(legs: impl Fn(NodeDef) -> NodeDef) -> Vec<StateDef> {
    let state = |name: &str, node: NodeDef| StateDef {
        name: name.into(),
        node,
        speed: 1.0,
        speed_param: None,
    };
    vec![
        state(COUGHING, legs(NodeDef::one_shot(COUGHING))),
        state(AGHAST_WATCHING, NodeDef::clip(AGHAST_WATCHING)),
        state(DRAWING_WATER, NodeDef::clip(DRAWING_WATER)),
    ]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    let up = |p: &str| Condition::param(p, Cmp::Gt, 0.5);
    let down = |p: &str| Condition::param(p, Cmp::Lt, 0.5);
    let mut all = vec![
        TransitionDef::new("move", COUGHING, Condition::trigger(COUGH), 0.15),
        TransitionDef::new(COUGHING, "move", Condition::Finished, 0.35).inertialize(),
    ];
    for (param, state) in [(AGHAST, AGHAST_WATCHING), (DRAW_WATER, DRAWING_WATER)] {
        all.push(TransitionDef::new("move", state, up(param), 0.5));
        all.push(TransitionDef::new(state, "move", down(param), 0.5));
        all.push(TransitionDef::new(
            state,
            COUGHING,
            Condition::trigger(COUGH),
            0.15,
        ));
    }
    for from in [COUGHING, AGHAST_WATCHING, DRAWING_WATER] {
        all.push(TransitionDef::new(
            from,
            super::COLLAPSE,
            Condition::param("downed", Cmp::Gt, 0.5),
            0.2,
        ));
    }
    all
}

/// The smoke arm and hunch over walking and running (`move`), by `smoke`.
pub(super) fn through_smoke(base: NodeDef) -> NodeDef {
    NodeDef::Layer {
        base: Box::new(NodeDef::Additive {
            base: Box::new(base),
            additive: Box::new(NodeDef::clip("smoke_hunch")),
            weight: Weight::param(SMOKE),
        }),
        overlay: Box::new(NodeDef::clip("smoke_arm")),
        mask: BoneMaskDef {
            bones: vec![
                super::UPPER_ARM[0].to_string(),
                super::CLAVICLE[0].to_string(),
            ],
            include_children: true,
        },
        weight: Weight::param(SMOKE),
        additive: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;
    use crate::xform::Xf;

    fn model_at(s: &Skeleton, name: &str, secs: f32) -> Vec<Xf> {
        let clips = clips(s);
        let clip = clips.iter().find(|c| c.name == name).expect(name);
        let mut local = s.rest.clone();
        clip.sample(secs, &ClipBinding::new(clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    fn at(s: &Skeleton, m: &[Xf], bone: &str) -> Vec3 {
        m[s.index_of(bone).unwrap()].t
    }

    #[test]
    fn the_hand_over_the_mouth_lies_across_it() {
        let s = super::super::skeleton();
        let m = model_at(&s, AGHAST_WATCHING, 5.0);
        let hand = s.index_of("hand_r").unwrap();
        let fingers = m[hand].r * Vec3::NEG_Y;
        assert!(fingers.x < -0.8, "across toward the left cheek: {fingers}");
        let palm = m[hand].r * crate::grip::PALM[1];
        assert!(palm.z > 0.5, "the palm toward the face: {palm}");
    }

    /// Search for the right arm's joint angles that lay the palm on the mouth with the
    /// fingers across toward the left cheek. Run with `--ignored --nocapture`.
    #[test]
    #[ignore]
    fn probe_mouth_arm() {
        let s = super::super::skeleton();
        let hand = s.index_of("hand_r").unwrap();
        let fore = s.index_of("lower_arm_r").unwrap();
        let rest_dir = (s.rest_model[hand].t - s.rest_model[fore].t).normalize();
        let finger_local = s.rest_model[hand].r.conjugate() * rest_dir;
        println!(
            "fingers in the hand frame (from rest): {finger_local}; rest hand r {:?}",
            s.rest_model[hand].r
        );
        let score = |arm: Arm| {
            let k = aghast_key(5.0, arm);
            let clip = AnimationClip::from_fn("probe", 1.0, 2, false, |_| pose(&s, k, 0.0));
            let mut l = s.rest.clone();
            clip.sample(0.0, &ClipBinding::new(&clip, &s), &mut l);
            let mut m = s.rest_model.clone();
            s.to_model(&l, &mut m);
            let r = m[hand].r;
            let fingers = r * finger_local;
            let palm = r * crate::grip::PALM[1];
            // Across toward the left (−X) and a little down; the palm toward the face (+Z).
            let want = Vec3::new(-0.95, -0.3, 0.0).normalize();
            (
                fingers.dot(want) + palm.dot(Vec3::Z),
                fingers,
                palm,
                m[hand].t,
            )
        };
        let mut best = (f32::MIN, MOUTH_ARM);
        let mut seed = 7u64;
        let mut rnd = |lo: f32, hi: f32| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            lo + (hi - lo) * ((seed >> 33) as f32 / (1u64 << 31) as f32)
        };
        for _ in 0..4000 {
            let arm = Arm {
                flex: rnd(0.0, 130.0),
                twist: rnd(-40.0, 40.0),
                abduct: rnd(-40.0, 90.0),
                elbow: rnd(60.0, 150.0),
                wrist: rnd(-45.0, 45.0),
                protract: 4.0,
                elevate: 6.0,
            };
            let (v, ..) = score(arm);
            if v > best.0 {
                best = (v, arm);
            }
        }
        let (v, f, p, t) = score(best.1);
        println!("best {v} fingers {f} palm {p} wrist {t}");
        let a = best.1;
        println!(
            "flex {} twist {} abduct {} elbow {} wrist {}",
            a.flex, a.twist, a.abduct, a.elbow, a.wrist
        );
        let (v0, f0, p0, _) = score(MOUTH_ARM);
        println!("now {v0} fingers {f0} palm {p0}");
    }

    #[test]
    fn the_hands_go_to_the_face_the_head_and_the_rope() {
        let s = super::super::skeleton();
        let m = model_at(&s, "smoke_arm", 0.0);
        let (hand, head) = (at(&s, &m, "hand_l"), at(&s, &m, "head"));
        assert!(
            hand.x > -0.05 && (hand.y - head.y).abs() < 0.2,
            "across the face: {hand} {head}"
        );
        // Coughing into a fist.
        let m = model_at(&s, COUGHING, COUGHS[1]);
        let (fist, head) = (at(&s, &m, "hand_r"), at(&s, &m, "head"));
        assert!(
            fist.distance(head) < 0.3,
            "the fist at the mouth: {fist} {head}"
        );
        // Hands on the head, then one over the mouth.
        let m = model_at(&s, AGHAST_WATCHING, 2.0);
        let head = at(&s, &m, "head");
        for h in ["hand_l", "hand_r"] {
            assert!(at(&s, &m, h).y > head.y, "{h} on the head");
        }
        let m = model_at(&s, AGHAST_WATCHING, 5.0);
        assert!(
            at(&s, &m, "hand_r").distance(at(&s, &m, "head")) < 0.25,
            "over the mouth"
        );
        // Hand over hand on the rope: one high while the other is low.
        let m = model_at(&s, DRAWING_WATER, 0.4);
        let (l, r) = (at(&s, &m, "hand_l"), at(&s, &m, "hand_r"));
        assert!((l.y - r.y).abs() > 0.2, "one up, one down: {l} {r}");
    }
}
