//! Work at the spots that had none: stirring a pot at a hearth ([`COOK`]), chopping at a
//! kitchen bench ([`CHOP`]), polishing a tankard behind a counter ([`SERVE`]), leaning on a
//! market stall and calling out to passers-by ([`SELL`]), kneeling in prayer at an altar
//! ([`PRAY`]) and keeping watch at a post with a staff ([`WATCH`]). Like the chores
//! ([`super::chores`]), NPC schedules raise the parameter of the spot's action (0 or 1) while
//! it is used; [`crate::tools`] puts a ladle, a knife, a tankard and cloth, or a staff in the
//! hands for them.
//!
//! Where things are, from the spot (on the floor where the person stands, facing −Z): the pot
//! over the fire at [`POT`]; a bench or counter top [`BENCH_HEIGHT`] / [`COUNTER_HEIGHT`] high,
//! its near edge [`BENCH_AHEAD`] ahead; a stall's front edge at [`STALL_EDGE`]; an altar
//! ahead of a kneeling person.

use engine_core::prelude::*;

use super::{Arm, Key, RELAXED};
use crate::build::{cycle_sin, keyed};
use crate::clip::AnimationClip;
use crate::graph::{Cmp, Condition, NodeDef, StateDef, TransitionDef};
use crate::skeleton::Skeleton;
use crate::xform::Xf;

/// The parameters spots raise (0 or 1).
pub const COOK: &str = "cook";
pub const CHOP: &str = "chop";
pub const SERVE: &str = "serve";
pub const SELL: &str = "sell";
pub const PRAY: &str = "pray";
pub const WATCH: &str = "watch";
/// Kneeling by the dead: down on one knee beside a body, leaning over it, the right hand
/// laid on it at [`MOURN_HAND`], the left forearm on the left knee, the head bowed low.
pub const MOURN: &str = "mourn";

/// The clips (and graph states of the same names).
pub const COOKING: &str = "cooking";
pub const CHOPPING: &str = "chopping";
pub const SERVING: &str = "serving";
pub const SELLING: &str = "selling";
pub const KNEEL_TO_PRAY: &str = "kneel_to_pray";
pub const PRAYING: &str = "praying";
pub const RISE_FROM_PRAYER: &str = "rise_from_prayer";
pub const WATCHING: &str = "watching";
pub const KNEEL_TO_MOURN: &str = "kneel_to_mourn";
pub const MOURNING: &str = "mourning";
pub const RISE_FROM_MOURNING: &str = "rise_from_mourning";

/// The middle of the pot a cook stirs, from the spot, meters.
pub const POT: Vec3 = Vec3::new(0.06, 0.9, -0.44);
/// A kitchen bench's and a counter's top, and how far ahead their near edge is, meters.
pub const BENCH_HEIGHT: f32 = 0.86;
pub const COUNTER_HEIGHT: f32 = 1.0;
pub const BENCH_AHEAD: f32 = 0.3;
/// Where a stall's front edge is (height, ahead), meters.
pub const STALL_EDGE: Vec2 = Vec2::new(0.9, 0.42);
/// Where [`MOURN`] lays the right hand (the wrist), from the spot: on the near side of a
/// body lying on the ground ahead.
pub const MOURN_HAND: Vec3 = Vec3::new(0.04, 0.24, -0.52);

const COOK_SECS: f32 = 6.0;
const CHOP_SECS: f32 = 2.4;
const CHOPS: usize = 6;
const SERVE_SECS: f32 = 6.0;
const SELL_SECS: f32 = 8.0;
const PRAY_SECS: f32 = 5.0;
const KNEEL_SECS: f32 = 2.0;
const WATCH_SECS: f32 = 10.0;
const MOURN_SECS: f32 = 8.0;

/// The pose of `k`, with the neck and head turned `look` degrees to the left.
pub(super) fn pose(s: &Skeleton, k: Key, look: f32) -> Vec<(&'static str, Xf)> {
    let mut out = Key::sample(s, &[Key { at: 0.0, ..k }, Key { at: 1.0, ..k }], 0.0).1;
    if look != 0.0 {
        for (bone, share) in [("neck", 0.4), ("head", 0.6)] {
            if let Some(x) = out.iter_mut().find(|(n, _)| *n == bone) {
                x.1.r = (x.1.r * Quat::from_rotation_y((look * share).to_radians())).normalize();
            }
        }
    }
    out
}

/// A looping clip of `key(phase)` with the head turned by `look(phase)`, and its effort.
pub(super) fn looped(
    s: &Skeleton,
    name: &str,
    secs: f32,
    key: impl Fn(f32) -> Key + Clone + Send + Sync + 'static,
    look: impl Fn(f32) -> f32 + Send + Sync + 'static,
) -> AnimationClip {
    let samples = (secs * 30.0) as usize + 1;
    let k = key.clone();
    AnimationClip::from_fn(name, secs, samples, true, move |ph| {
        pose(s, key(ph), look(ph))
    })
    .with_curve("effort", samples, move |ph| k(ph).effort)
}

/// Standing at work: feet apart, knees soft, bowed `bow` degrees over what is ahead.
pub(super) fn at_work(bow: f32, feet: [Vec3; 2], wrists: [Vec3; 2], effort: f32) -> Key {
    Key {
        hips: Vec3::new(0.0, 0.95 - 0.001 * bow, 0.02),
        pitch: -bow,
        spine: [-0.4 * bow, -0.5 * bow, 3.0, 0.5 * bow],
        arm: [Arm {
            flex: 45.0,
            twist: -10.0,
            abduct: -12.0,
            elbow: 80.0,
            wrist: 0.0,
            protract: 6.0,
            elevate: 0.0,
        }; 2],
        leg: [[6.0, 4.0, 8.0, 0.0]; 2],
        plant: [
            Some(wrists[0]),
            Some(wrists[1]),
            Some(feet[0]),
            Some(feet[1]),
        ],
        knee: [Vec3::NEG_Z; 2],
        effort,
        ..Key::STAND
    }
}

/// Stirring the pot: three slow rounds of the ladle, then a taste, the free hand on the hip.
fn cooking(s: &Skeleton) -> AnimationClip {
    let key = |ph: f32| {
        let t = ph * COOK_SECS;
        let taste = keyed(t, &[(4.0, 0.0), (4.6, 1.0), (5.1, 1.0), (5.7, 0.0)]);
        let a = std::f32::consts::TAU * (t / 4.0 * 3.0).min(3.0);
        let round = Vec3::new(0.07 * a.cos(), 0.06, -0.07 * a.sin());
        let stir = POT + round;
        // Lifting the ladle out to let it pour back and look at what it brings up.
        let mouth = POT + Vec3::new(0.02, 0.3, 0.06);
        at_work(
            10.0 + 6.0 * taste,
            [Vec3::new(-0.15, 0.08, -0.08), Vec3::new(0.15, 0.08, 0.08)],
            [Vec3::new(-0.24, 1.0, -0.02), stir.lerp(mouth, taste)],
            0.25,
        )
    };
    let look = |ph: f32| keyed(ph * COOK_SECS, &[(0.0, 0.0), (2.0, 6.0), (4.0, 0.0)]);
    looped(s, COOKING, COOK_SECS, key, look)
}

/// Chopping on a board: the left hand holds what is cut, the knife comes down six times a
/// round, working left along it.
fn chopping(s: &Skeleton) -> AnimationClip {
    let key = |ph: f32| {
        let x = (ph * CHOPS as f32).fract();
        let up = if x < 0.65 {
            (std::f32::consts::PI * x / 0.65).sin()
        } else {
            0.0
        };
        let along = ph;
        let top = BENCH_HEIGHT + 0.06;
        at_work(
            14.0,
            [Vec3::new(-0.13, 0.08, -0.02), Vec3::new(0.13, 0.08, 0.02)],
            [
                Vec3::new(-0.1, top, -BENCH_AHEAD - 0.12),
                Vec3::new(0.1 - 0.06 * along, top + 0.08 * up, -BENCH_AHEAD - 0.1),
            ],
            0.3 + 0.2 * up,
        )
    };
    let mut clip = looped(s, CHOPPING, CHOP_SECS, key, |_| 0.0);
    for i in 0..CHOPS {
        clip = clip.with_event((i as f32 + 0.65) / CHOPS as f32, "chop", Some("hand_r"));
    }
    clip
}

/// Behind the counter, polishing a tankard with a cloth, four rounds, then holding it up to
/// the light.
fn serving(s: &Skeleton) -> AnimationClip {
    let key = |ph: f32| {
        let t = ph * SERVE_SECS;
        let lift = keyed(t, &[(4.0, 0.0), (4.5, 1.0), (5.3, 1.0), (5.8, 0.0)]);
        let a = std::f32::consts::TAU * (t / 4.0 * 4.0).min(4.0);
        let mug = Vec3::new(-0.06, COUNTER_HEIGHT + 0.12 + 0.18 * lift, -0.3);
        let cloth = mug + Vec3::new(0.09 + 0.02 * a.cos(), 0.03 * a.sin(), 0.02);
        Key {
            spine: [-2.0, -3.0, 2.0, 2.0 - 10.0 * lift],
            ..at_work(
                4.0,
                [Vec3::new(-0.13, 0.08, 0.0), Vec3::new(0.13, 0.08, 0.0)],
                [mug, cloth.lerp(mug + Vec3::new(0.12, -0.08, 0.06), lift)],
                0.15,
            )
        }
    };
    let look = |ph: f32| {
        keyed(
            ph * SERVE_SECS,
            &[(0.0, 0.0), (1.5, -20.0), (2.5, -20.0), (3.5, 0.0)],
        )
    };
    looped(s, SERVING, SERVE_SECS, key, look)
}

/// Leaning on the stall's front edge on both hands, then a hand out over the goods, calling
/// to whoever passes, and a beckon.
fn selling(s: &Skeleton) -> AnimationClip {
    let key = |ph: f32| {
        let t = ph * SELL_SECS;
        let offer = keyed(t, &[(3.0, 0.0), (3.6, 1.0), (4.8, 1.0), (5.4, 0.0)]);
        let beckon = keyed(t, &[(6.0, 0.0), (6.3, 1.0), (7.2, 1.0), (7.6, 0.0)]);
        let wave = 0.06 * (std::f32::consts::TAU * 2.5 * (t - 6.3)).sin() * beckon;
        let edge = |x: f32| Vec3::new(x, STALL_EDGE.x + 0.03, -STALL_EDGE.y);
        let lean = 1.0 - 0.2 * offer - 0.6 * beckon;
        Key {
            yaw: 10.0 * offer - 8.0 * beckon,
            ..at_work(
                6.0 + 10.0 * lean,
                [Vec3::new(-0.15, 0.08, 0.04), Vec3::new(0.13, 0.08, -0.04)],
                [
                    edge(-0.26).lerp(Vec3::new(-0.36, 1.45 + wave, -0.36), beckon),
                    edge(0.26).lerp(Vec3::new(0.24, 1.0, -0.66), offer),
                ],
                0.1 + 0.3 * offer,
            )
        }
    };
    let look = |ph: f32| {
        keyed(
            ph * SELL_SECS,
            &[
                (0.0, 0.0),
                (1.5, 18.0),
                (2.5, 18.0),
                (3.6, -14.0),
                (5.0, -14.0),
                (6.3, 16.0),
                (7.6, 0.0),
            ],
        )
    };
    let call = |ph: f32| {
        keyed(
            ph * SELL_SECS,
            &[(3.4, 0.0), (3.7, 0.5), (4.5, 0.5), (4.8, 0.0)],
        )
    };
    looped(s, SELLING, SELL_SECS, key, look).with_curve("shout", 49, call)
}

/// The hands clasped before the chest, the head bowed.
pub(super) fn clasped() -> Arm {
    Arm {
        flex: 15.0,
        twist: 0.0,
        abduct: 6.0,
        elbow: 130.0,
        wrist: 0.0,
        protract: 4.0,
        elevate: 0.0,
    }
}

/// Kneeling up on both knees, the shins flat behind, hands together, head bowed; `breath`
/// −1..1.
fn kneeling(at: f32, breath: f32) -> Key {
    let hips = Vec3::new(0.0, 0.56, 0.16);
    Key {
        at,
        hips,
        pitch: -2.0,
        spine: [-4.0 + breath, -6.0 + 1.5 * breath, -10.0, -22.0],
        arm: [clasped(); 2],
        leg: [[0.0, 6.0, 95.0, -40.0]; 2],
        plant: [
            Some(Vec3::new(-0.035, hips.y + 0.4 + 0.004 * breath, -0.1)),
            Some(Vec3::new(0.035, hips.y + 0.4 + 0.004 * breath, -0.1)),
            Some(Vec3::new(-0.14, 0.09, 0.6)),
            Some(Vec3::new(0.14, 0.09, 0.6)),
        ],
        knee: [Vec3::new(0.0, -1.0, -0.4); 2],
        effort: 0.1,
        ..Key::STAND
    }
}

/// Down on the right knee, the left foot ahead, the hands coming together.
fn one_knee(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.55, 0.3),
        pitch: -8.0,
        spine: [-4.0, -4.0, -4.0, -10.0],
        arm: [clasped(); 2],
        leg: [[90.0, 6.0, 90.0, 2.0], [-4.0, 4.0, 96.0, -40.0]],
        plant: [
            Some(Vec3::new(-0.03, 0.98, -0.14)),
            Some(Vec3::new(0.03, 0.98, -0.14)),
            Some(Vec3::new(-0.13, 0.08, -0.14)),
            Some(Vec3::new(0.13, 0.1, 0.76)),
        ],
        knee: [Vec3::NEG_Z, Vec3::new(0.0, -1.0, -0.4)],
        effort: 0.5,
        ..Key::STAND
    }
}

/// The left leg swinging back under the body.
fn tucking(at: f32) -> Key {
    Key {
        hips: Vec3::new(0.0, 0.53, 0.24),
        plant: [
            Some(Vec3::new(-0.03, 0.99, -0.16)),
            Some(Vec3::new(0.03, 0.99, -0.16)),
            Some(Vec3::new(-0.14, 0.2, 0.28)),
            Some(Vec3::new(0.13, 0.1, 0.7)),
        ],
        knee: [Vec3::new(0.0, -1.0, -0.4); 2],
        ..one_knee(at)
    }
}

fn stand(at: f32) -> Key {
    Key {
        at,
        arm: [RELAXED; 2],
        ..Key::STAND
    }
}

fn through(s: &Skeleton, name: &str, keys: Vec<Key>, floor: [(f32, f32); 3]) -> AnimationClip {
    let samples = (KNEEL_SECS * 30.0) as usize + 1;
    let k = keys.clone();
    AnimationClip::from_fn(name, KNEEL_SECS, samples, false, move |ph| {
        Key::sample(s, &keys, ph).1
    })
    .with_curve("effort", samples, move |ph| Key::sample(s, &k, ph).0.effort)
    .with_curve("floor", 31, move |ph| keyed(ph, &floor))
}

fn praying(s: &Skeleton) -> Vec<AnimationClip> {
    let down = through(
        s,
        KNEEL_TO_PRAY,
        vec![
            stand(0.0),
            one_knee(0.42),
            tucking(0.62),
            kneeling(0.86, 0.0),
            kneeling(1.0, 0.0),
        ],
        [(0.0, 0.0), (0.3, 0.0), (0.42, 1.0)],
    );
    let up = through(
        s,
        RISE_FROM_PRAYER,
        vec![
            kneeling(0.0, 0.0),
            tucking(0.18),
            one_knee(0.38),
            Key {
                at: 0.66,
                hips: Vec3::new(0.0, 0.82, 0.08),
                pitch: -12.0,
                spine: [-6.0, -4.0, 0.0, -6.0],
                arm: [RELAXED; 2],
                leg: [[50.0, 4.0, 64.0, 8.0], [30.0, 4.0, 80.0, 14.0]],
                plant: [
                    None,
                    None,
                    Some(Vec3::new(-0.13, 0.08, -0.12)),
                    Some(Vec3::new(0.13, 0.08, 0.18)),
                ],
                knee: [Vec3::NEG_Z; 2],
                effort: 0.7,
                ..Key::STAND
            },
            stand(1.0),
        ],
        [(0.0, 1.0), (0.5, 1.0), (0.66, 0.0)],
    );
    // Slow breaths, a little sway; the lips move (the `talk` of a murmured prayer is the
    // game's to give).
    let hold = AnimationClip::from_fn(PRAYING, PRAY_SECS, 76, true, move |ph| {
        let k = kneeling(0.0, cycle_sin(ph));
        pose(s, k, 0.0)
    })
    .with_curve("effort", 2, |_| 0.1)
    .with_curve("floor", 2, |_| 1.0);
    vec![down, hold, up]
}

/// Down on the right knee by a body, leaning over it: the right hand laid on it (moved
/// `stroke` along it, m), the left forearm across the left knee, the head bowed low; `breath`
/// −1..1, `bow` more degrees of the head.
fn by_the_dead(at: f32, breath: f32, stroke: f32, bow: f32) -> Key {
    let hips = Vec3::new(0.0, 0.5 + 0.004 * breath, 0.06);
    Key {
        at,
        hips,
        pitch: -38.0,
        spine: [-10.0 + breath, -8.0 + 1.5 * breath, -2.0, -22.0 - bow],
        arm: [
            Arm {
                flex: 40.0,
                twist: 10.0,
                abduct: -10.0,
                elbow: 70.0,
                wrist: 10.0,
                protract: 8.0,
                elevate: 0.0,
            },
            Arm {
                flex: 70.0,
                twist: 0.0,
                abduct: -4.0,
                elbow: 10.0,
                wrist: -20.0,
                protract: 12.0,
                elevate: 0.0,
            },
        ],
        leg: [[90.0, 6.0, 90.0, 2.0], [-4.0, 4.0, 96.0, -40.0]],
        plant: [
            Some(Vec3::new(-0.11, 0.58, -0.24)),
            Some(MOURN_HAND + Vec3::new(stroke, 0.004 * breath, 0.3 * stroke)),
            Some(Vec3::new(-0.14, 0.08, -0.3)),
            Some(Vec3::new(0.13, 0.1, 0.56)),
        ],
        knee: [Vec3::NEG_Z, Vec3::new(0.0, -1.0, -0.4)],
        effort: 0.15,
        ..Key::STAND
    }
}

/// Lunging down onto the right knee, the left foot out ahead.
fn lunging(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.62, 0.12),
        pitch: -14.0,
        spine: [-6.0, -4.0, -2.0, -14.0],
        arm: [RELAXED; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.14, 0.08, -0.3)),
            Some(Vec3::new(0.13, 0.1, 0.5)),
        ],
        effort: 0.6,
        ..one_knee(at)
    }
}

fn mourning(s: &Skeleton) -> Vec<AnimationClip> {
    let still = |at| by_the_dead(at, 0.0, 0.0, 0.0);
    let down = through(
        s,
        KNEEL_TO_MOURN,
        vec![stand(0.0), lunging(0.42), still(0.82), still(1.0)],
        [(0.0, 0.0), (0.3, 0.0), (0.42, 1.0)],
    );
    let up = through(
        s,
        RISE_FROM_MOURNING,
        vec![
            still(0.0),
            Key {
                at: 0.3,
                ..lunging(0.0)
            },
            Key {
                at: 0.66,
                hips: Vec3::new(0.0, 0.84, 0.04),
                pitch: -10.0,
                spine: [-6.0, -4.0, 0.0, -10.0],
                arm: [RELAXED; 2],
                leg: [[50.0, 4.0, 64.0, 8.0], [30.0, 4.0, 80.0, 14.0]],
                plant: [
                    None,
                    None,
                    Some(Vec3::new(-0.13, 0.08, -0.2)),
                    Some(Vec3::new(0.13, 0.08, 0.14)),
                ],
                knee: [Vec3::NEG_Z; 2],
                effort: 0.7,
                ..Key::STAND
            },
            stand(1.0),
        ],
        [(0.0, 1.0), (0.4, 1.0), (0.66, 0.0)],
    );
    // Slow breaths; the hand strokes the body twice and rests, and the head sinks lower
    // between.
    let hold = AnimationClip::from_fn(MOURNING, MOURN_SECS, 121, true, move |ph| {
        let t = ph * MOURN_SECS;
        let stroke = keyed(
            t,
            &[
                (0.0, 0.0),
                (1.0, 0.0),
                (1.8, 0.05),
                (2.6, 0.0),
                (3.4, 0.05),
                (4.2, 0.0),
            ],
        );
        let bow = keyed(t, &[(4.4, 0.0), (5.4, 12.0), (7.2, 12.0), (8.0, 0.0)]);
        let k = by_the_dead(0.0, cycle_sin(ph * 2.0), stroke, bow);
        pose(s, k, 0.0)
    })
    .with_curve("effort", 2, |_| 0.15)
    .with_curve("floor", 2, |_| 1.0);
    vec![down, hold, up]
}

/// Keeping watch with a staff: the right hand high on it, planted at the side, the left
/// thumb in the belt, weight shifting, the head turning slowly to look about.
fn watching(s: &Skeleton) -> AnimationClip {
    let key = |ph: f32| {
        let shift = cycle_sin(ph);
        Key {
            hips: Vec3::new(0.025 * shift, 0.96, 0.0),
            roll: 2.5 * shift,
            spine: [0.0, -1.0, 2.0, -2.0 * shift],
            plant: [
                Some(Vec3::new(-0.2, 0.98, -0.06)),
                Some(Vec3::new(0.27, 1.2, -0.14)),
                Some(Vec3::new(-0.16, 0.08, -0.03)),
                Some(Vec3::new(0.16, 0.08, 0.03)),
            ],
            arm: [
                Arm {
                    flex: -10.0,
                    twist: 40.0,
                    abduct: 20.0,
                    elbow: 95.0,
                    wrist: 0.0,
                    protract: 0.0,
                    elevate: 0.0,
                },
                Arm {
                    flex: 30.0,
                    twist: -20.0,
                    abduct: 20.0,
                    elbow: 100.0,
                    wrist: 0.0,
                    protract: 2.0,
                    elevate: 4.0,
                },
            ],
            leg: [[2.0, 4.0, 4.0, 0.0]; 2],
            effort: 0.05,
            ..Key::STAND
        }
    };
    let look = |ph: f32| {
        keyed(
            ph * WATCH_SECS,
            &[
                (0.0, 0.0),
                (1.5, -35.0),
                (3.5, -35.0),
                (5.0, 30.0),
                (7.5, 30.0),
                (9.0, 0.0),
            ],
        )
    };
    looped(s, WATCHING, WATCH_SECS, key, look)
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    [cooking(s), chopping(s), serving(s), selling(s), watching(s)]
        .into_iter()
        .chain(praying(s))
        .chain(mourning(s))
        .collect()
}

pub(super) fn states() -> Vec<StateDef> {
    let state = |name: &str, node: NodeDef| StateDef {
        name: name.into(),
        node,
        speed: 1.0,
        speed_param: None,
    };
    vec![
        state(COOKING, NodeDef::clip(COOKING)),
        state(CHOPPING, NodeDef::clip(CHOPPING)),
        state(SERVING, NodeDef::clip(SERVING)),
        state(SELLING, NodeDef::clip(SELLING)),
        state(WATCHING, NodeDef::clip(WATCHING)),
        state(KNEEL_TO_PRAY, NodeDef::one_shot(KNEEL_TO_PRAY)),
        state(PRAYING, NodeDef::clip(PRAYING)),
        state(RISE_FROM_PRAYER, NodeDef::one_shot(RISE_FROM_PRAYER)),
        state(KNEEL_TO_MOURN, NodeDef::one_shot(KNEEL_TO_MOURN)),
        state(MOURNING, NodeDef::clip(MOURNING)),
        state(RISE_FROM_MOURNING, NodeDef::one_shot(RISE_FROM_MOURNING)),
    ]
}

/// Into each from `move` while its parameter is up, back when it drops.
pub(super) fn transitions() -> Vec<TransitionDef> {
    let up = |p: &str| Condition::param(p, Cmp::Gt, 0.5);
    let down = |p: &str| Condition::param(p, Cmp::Lt, 0.5);
    let mut all = vec![
        TransitionDef::new("move", KNEEL_TO_PRAY, up(PRAY), 0.35),
        TransitionDef::new(KNEEL_TO_PRAY, PRAYING, Condition::Finished, 0.3),
        TransitionDef::new(KNEEL_TO_PRAY, RISE_FROM_PRAYER, down(PRAY), 0.4),
        TransitionDef::new(PRAYING, RISE_FROM_PRAYER, down(PRAY), 0.4),
        TransitionDef::new(RISE_FROM_PRAYER, "move", Condition::Finished, 0.35).inertialize(),
        TransitionDef::new("move", KNEEL_TO_MOURN, up(MOURN), 0.35),
        TransitionDef::new(KNEEL_TO_MOURN, MOURNING, Condition::Finished, 0.3),
        TransitionDef::new(KNEEL_TO_MOURN, RISE_FROM_MOURNING, down(MOURN), 0.4),
        TransitionDef::new(MOURNING, RISE_FROM_MOURNING, down(MOURN), 0.4),
        TransitionDef::new(RISE_FROM_MOURNING, "move", Condition::Finished, 0.35).inertialize(),
    ];
    for (param, state) in [
        (COOK, COOKING),
        (CHOP, CHOPPING),
        (SERVE, SERVING),
        (SELL, SELLING),
        (WATCH, WATCHING),
    ] {
        all.push(TransitionDef::new("move", state, up(param), 0.5));
        all.push(TransitionDef::new(state, "move", down(param), 0.5));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;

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
        m[s.bone(bone)].t
    }

    #[test]
    fn the_hands_go_where_the_work_is() {
        let s = super::super::skeleton();
        // The ladle round the pot.
        let m = model_at(&s, COOKING, 1.0);
        let ladle = at(&s, &m, "hand_r");
        assert!((ladle - POT).length() < 0.2, "at the pot: {ladle}");
        // The knife down on the board at a chop, up between.
        let low = model_at(&s, CHOPPING, 0.65 / CHOPS as f32 * CHOP_SECS - 0.01);
        let high = model_at(&s, CHOPPING, 0.32 / CHOPS as f32 * CHOP_SECS);
        assert!(
            at(&s, &high, "hand_r").y > at(&s, &low, "hand_r").y + 0.05,
            "chops"
        );
        assert!(
            at(&s, &low, "hand_r").y < BENCH_HEIGHT + 0.12,
            "on the board"
        );
        // Both hands over the counter, polishing.
        let m = model_at(&s, SERVING, 1.0);
        for h in ["hand_l", "hand_r"] {
            assert!(
                at(&s, &m, h).y > COUNTER_HEIGHT + 0.05,
                "{h} over the counter"
            );
        }
        // Leaning on the stall, then a hand out over it.
        let m = model_at(&s, SELLING, 1.0);
        assert!(
            (at(&s, &m, "hand_r").y - STALL_EDGE.x).abs() < 0.1,
            "on the edge"
        );
        let edge = at(&s, &m, "hand_r");
        let m = model_at(&s, SELLING, 4.2);
        let offer = at(&s, &m, "hand_r");
        assert!(
            offer.z < edge.z - 0.15,
            "out over the goods: {offer} from {edge}"
        );
    }

    #[test]
    fn prayer_kneels_with_the_hands_together_and_head_bowed() {
        let s = super::super::skeleton();
        let m = model_at(&s, PRAYING, 1.0);
        let (l, r) = (at(&s, &m, "hand_l"), at(&s, &m, "hand_r"));
        assert!(l.distance(r) < 0.12, "together: {l} {r}");
        for knee in ["lower_leg_l", "lower_leg_r"] {
            assert!(at(&s, &m, knee).y < 0.15, "{knee} down");
        }
        assert!(at(&s, &m, "head").z < at(&s, &m, "neck").z, "bowed");
        let m = model_at(&s, RISE_FROM_PRAYER, KNEEL_SECS);
        assert!(at(&s, &m, "hips").y > 0.9, "up again");
    }

    #[test]
    fn a_mourner_kneels_on_one_knee_with_a_hand_on_the_body() {
        let s = super::super::skeleton();
        for t in [0.5, 2.2, 6.0] {
            let m = model_at(&s, MOURNING, t);
            let hand = at(&s, &m, "hand_r");
            assert!(
                hand.distance(MOURN_HAND) < 0.08,
                "on the body at {t}: {hand}"
            );
            assert!(at(&s, &m, "lower_leg_r").y < 0.15, "right knee down");
            assert!(at(&s, &m, "lower_leg_l").y > 0.3, "left knee up");
            assert!(
                at(&s, &m, "head").y < 1.0 && at(&s, &m, "head").z < -0.1,
                "over the body: {}",
                at(&s, &m, "head")
            );
        }
        let m = model_at(&s, MOURNING, 0.5);
        let l = at(&s, &m, "hand_l");
        assert!(l.y > 0.45 && l.z < -0.1, "on the left knee: {l}");
        let m = model_at(&s, KNEEL_TO_MOURN, KNEEL_SECS);
        assert!(at(&s, &m, "hand_r").distance(MOURN_HAND) < 0.08, "down");
        let m = model_at(&s, RISE_FROM_MOURNING, KNEEL_SECS);
        assert!(at(&s, &m, "hips").y > 0.9, "up again");
    }

    #[test]
    fn a_watchman_looks_about() {
        let s = super::super::skeleton();
        let ahead = |t: f32| {
            let m = model_at(&s, WATCHING, t);
            (m[s.bone("head")].r * Vec3::NEG_Z).x
        };
        assert!(
            ahead(2.5) * ahead(6.0) < 0.0,
            "left then right: {} {}",
            ahead(2.5),
            ahead(6.0)
        );
    }
}
