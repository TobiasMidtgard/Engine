//! Fright and watchfulness (the Burnt Mill's bandits running when their leader gives up, an
//! archer put to flight, villagers from a raid or a fire, the gang's lookout at the trough):
//!
//! - `afraid` (0..1): over walking and running, hunched and glancing back over one shoulder
//!   and then the other at whatever is behind, the eyes wide (the `fear` curve).
//! - `cower` (0 or 1): down on bent knees with the hands over the back of the head, the
//!   elbows round the face, trembling, peeking out between the forearms now and then; up again
//!   when it drops.
//! - `lookout` (0 or 1): keeping watch: a hand shading the eyes and the other on the hip while
//!   the head turns slowly across the view, then both hands on the hips, the weight shifting
//!   from foot to foot. A loop.

use engine_core::prelude::*;

use super::trades::looped;
use super::{Arm, Key};
use crate::build::keyed;
use crate::clip::AnimationClip;
use crate::graph::{Cmp, Condition, NodeDef, StateDef, TransitionDef, Weight};
use crate::skeleton::Skeleton;

/// Running scared (0..1).
pub const AFRAID: &str = "afraid";
/// Cowering (0 or 1).
pub const COWER: &str = "cower";
/// Keeping watch (0 or 1).
pub const LOOKOUT: &str = "lookout";

/// The states.
pub const COWERING: &str = "cowering";
pub const LOOKING_OUT: &str = "looking_out";

/// One round of glances back while running, s.
const GLANCE_SECS: f32 = 3.2;
/// When the glances back are, as phases of [`GLANCE_SECS`] (left shoulder, then right):
/// (turning, looking, back).
const GLANCES: [[f32; 3]; 2] = [[0.18, 0.28, 0.42], [0.66, 0.74, 0.86]];
const COWER_SECS: f32 = 4.0;
const LOOKOUT_SECS: f32 = 12.0;

/// How far back over the shoulder a glance looks, at its most (0..1 through `ph`), signed:
/// + left, − right.
fn glance(ph: f32) -> f32 {
    let one = |g: [f32; 3]| {
        keyed(
            ph,
            &[(g[0], 0.0), (g[1], 1.0), (g[1] + 0.04, 1.0), (g[2], 0.0)],
        )
    };
    one(GLANCES[0]) - one(GLANCES[1])
}

/// Hunched and glancing back, added over the run: the turn spread from the hips' spine up to
/// the head, about 95 degrees in all.
fn afraid_glance(s: &Skeleton) -> AnimationClip {
    let samples = (GLANCE_SECS * 30.0) as usize + 1;
    AnimationClip::from_fn("afraid_glance", GLANCE_SECS, samples, true, move |ph| {
        let g = glance(ph);
        let mut p = super::PoseBuilder::new(s);
        super::spine(
            &mut p,
            // Hunched, the head kept low; it lifts a little to look back.
            [-7.0, -6.0, 2.0, -6.0 + 6.0 * g.abs()],
            [12.0 * g, 18.0 * g, 30.0 * g, 35.0 * g],
            // The shoulders drop toward the side looked back over.
            [4.0 * g, 3.0 * g, 0.0, 0.0],
        );
        p.take()
    })
    .with_curve("fear", 2, |_| 1.0)
}

/// Down on the heels with the hands over the back of the head, trembling; `peek` (0..1) lifts
/// the head to look out between the arms.
fn cower_key(t: f32) -> Key {
    let peek = keyed(t, &[(1.6, 0.0), (1.9, 1.0), (2.5, 1.0), (2.8, 0.0)]);
    // A fast shiver, stronger with the head down.
    let shiver = (std::f32::consts::TAU * t * 7.0).sin() * (1.0 - 0.6 * peek);
    let hips = Vec3::new(0.0, 0.5 + 0.004 * shiver, 0.12);
    // The hands clasped on the back of the head, the elbows forward round the face; the wrists
    // rise a little as the head comes up to peek between the forearms.
    let over = |side: f32| {
        Vec3::new(
            side * (0.07 + 0.02 * peek),
            0.9 + 0.1 * peek,
            -0.34 + 0.04 * peek,
        )
    };
    Key {
        hips,
        pitch: -40.0 + 2.0 * shiver,
        yaw: 0.0,
        roll: 0.0,
        spine: [
            -12.0,
            -12.0 + shiver,
            -10.0 + 20.0 * peek,
            -16.0 + 22.0 * peek,
        ],
        arm: [Arm {
            flex: 110.0,
            twist: 20.0,
            abduct: 20.0,
            elbow: 120.0,
            // The hands bent down over the head.
            wrist: 70.0,
            protract: 12.0,
            elevate: 14.0,
        }; 2],
        leg: [[100.0, 14.0, 130.0, 30.0]; 2],
        plant: [
            Some(over(-1.0)),
            Some(over(1.0)),
            Some(Vec3::new(-0.16, 0.09, -0.12)),
            Some(Vec3::new(0.16, 0.09, -0.1)),
        ],
        knee: [Vec3::new(-0.3, 0.2, -1.0), Vec3::new(0.3, 0.2, -1.0)],
        // The elbows forward round the face: up the bowed spine and out, in the chest's frame.
        elbow: [Vec3::new(-0.4, 1.0, -0.4), Vec3::new(0.4, 1.0, -0.4)],
        effort: 0.4,
        ..Key::STAND
    }
}

fn cowering(s: &Skeleton) -> AnimationClip {
    looped(
        s,
        COWERING,
        COWER_SECS,
        |ph| cower_key(ph * COWER_SECS),
        |ph| {
            // A quick look left as the head comes up.
            let t = ph * COWER_SECS;
            20.0 * keyed(t, &[(1.9, 0.0), (2.2, 1.0), (2.5, 0.0)])
        },
    )
    .with_curve("fear", 2, |_| 1.0)
    // The hands spread over the back of the head.
    .with_curve("open", 2, |_| 0.7)
}

/// The lookout's loop: shading the eyes and scanning (0 to 6 s), then hands on the hips.
fn looking_out(s: &Skeleton) -> AnimationClip {
    let shade = |t: f32| {
        keyed(
            t,
            &[
                (0.0, 0.0),
                (0.6, 1.0),
                (5.6, 1.0),
                (6.4, 0.0),
                (11.4, 0.0),
                (12.0, 0.0),
            ],
        )
    };
    let key = move |ph: f32| {
        let t = ph * LOOKOUT_SECS;
        let s = shade(t);
        // The weight moving from foot to foot through the hands-on-hips half.
        let shift = (1.0 - s) * (std::f32::consts::TAU * (t - 6.0) / 6.0).sin();
        // Hands on the hips: the backs of the wrists on the hip bones, elbows out.
        let hip = |side: f32| Vec3::new(side * 0.19, 1.0, 0.0);
        // The right hand flat over the brow, the elbow up and out.
        let brow = Vec3::new(0.08, 1.74, -0.22);
        let on_hip = Arm {
            flex: 20.0,
            twist: -30.0,
            abduct: 30.0,
            elbow: 100.0,
            wrist: 30.0,
            protract: 0.0,
            elevate: 4.0,
        };
        Key {
            hips: Vec3::new(0.035 * shift, 0.965, 0.0),
            roll: -2.0 * shift,
            spine: [-1.0, 0.0, 1.0 - 2.0 * s, 2.0 - 4.0 * s],
            arm: [
                on_hip,
                // The shading arm: up and out to the side, the forearm level across the brow
                // and the hand flat over the eyes, its fingers to the left.
                on_hip.lerp(
                    &Arm {
                        flex: 40.0,
                        twist: -60.0,
                        abduct: 85.0,
                        elbow: 120.0,
                        wrist: 0.0,
                        protract: 6.0,
                        elevate: 14.0,
                    },
                    s,
                ),
            ],
            leg: [
                [4.0 + 3.0 * shift, 4.0, 4.0 + 6.0 * shift.max(0.0), 0.0],
                [4.0 - 3.0 * shift, 4.0, 4.0 + 6.0 * (-shift).max(0.0), 0.0],
            ],
            plant: [Some(hip(-1.0)), Some(hip(1.0).lerp(brow, s)), None, None],
            elbow: [
                Vec3::new(-1.0, 0.0, 0.3),
                Vec3::new(1.0, 0.0, 0.3).lerp(Vec3::new(1.0, 0.0, 0.0), s),
            ],
            effort: 0.05,
            ..Key::STAND
        }
    };
    // The head: a slow scan across the view under the hand, then idler looks about.
    let look = move |ph: f32| {
        let t = ph * LOOKOUT_SECS;
        let s = shade(t);
        let scan = 38.0 * (std::f32::consts::TAU * t / 5.0 - 0.6).sin();
        let about = 25.0
            * keyed(
                t,
                &[
                    (7.0, 0.0),
                    (7.6, 1.0),
                    (8.6, 1.0),
                    (9.2, -1.0),
                    (10.4, -1.0),
                    (11.2, 0.0),
                ],
            );
        s * scan + (1.0 - s) * about
    };
    // The shading hand held flat.
    looped(s, LOOKING_OUT, LOOKOUT_SECS, key, look).with_curve(
        "open_r",
        (LOOKOUT_SECS * 10.0) as usize + 1,
        move |ph| shade(ph * LOOKOUT_SECS),
    )
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![afraid_glance(s), cowering(s), looking_out(s)]
}

pub(super) fn states() -> Vec<StateDef> {
    let state = |name: &str| StateDef {
        name: name.into(),
        node: NodeDef::clip(name),
        speed: 1.0,
        speed_param: None,
    };
    vec![state(COWERING), state(LOOKING_OUT)]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    let up = |p: &str| Condition::param(p, Cmp::Gt, 0.5);
    let down = |p: &str| Condition::param(p, Cmp::Lt, 0.5);
    let mut all = vec![];
    // Down onto the heels quickly, up again slower; the lookout settles in and out.
    for (param, state, into, out) in [
        (COWER, COWERING, 0.35, 0.7),
        (LOOKOUT, LOOKING_OUT, 0.6, 0.5),
    ] {
        all.push(TransitionDef::new("move", state, up(param), into).inertialize());
        all.push(TransitionDef::new(state, "move", down(param), out).inertialize());
        all.push(TransitionDef::new(
            state,
            super::COLLAPSE,
            Condition::param("downed", Cmp::Gt, 0.5),
            0.2,
        ));
    }
    all
}

/// The hunch and the glances back over walking and running (`move`), by `afraid`.
pub(super) fn afraid(base: NodeDef) -> NodeDef {
    NodeDef::Additive {
        base: Box::new(base),
        additive: Box::new(NodeDef::clip("afraid_glance")),
        weight: Weight::param(AFRAID),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glances_go_both_ways_and_rest_between() {
        assert!(glance(GLANCES[0][1] + 0.02) > 0.99);
        assert!(glance(GLANCES[1][1] + 0.02) < -0.99);
        assert!(glance(0.05).abs() < 1e-3);
        assert!(glance(0.55).abs() < 1e-3);
        // The cower peeks once a loop and the lookout's hand comes down.
        let k = cower_key(0.5);
        let p = cower_key(2.2);
        assert!(p.spine[3] > k.spine[3] + 15.0, "the head comes up to peek");
    }
}
