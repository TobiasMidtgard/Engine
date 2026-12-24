//! A grown-up swinging a child round by the hands: the grown-up spins on the spot, leaning
//! back with its arms out, stepping round; the child faces it holding on, skipping round at
//! first and then lifted off its feet and flying out as the spin quickens.
//!
//! * Both: the game's [`SWING_SPEED`] (0..1) is how fast the spin is (ease it up from 0 and
//!   back down: the blend between the slow and the fast pose follows it).
//! * **Grown-up**: the game's [`SWINGING_CHILD`] (0/1) takes it from moving to
//!   [`SWINGING`] and back. While it swings, the game turns it on the spot to its left at
//!   [`swing_rate`] (radians a second) for the speed.
//! * **Child**: the game's [`SWUNG`] (0/1) takes it from moving to [`SWUNG_ROUND`] and back.
//!   While it is swung, the game puts its root at [`swung_root`] in the grown-up's frame each
//!   frame, turned to face it ([`SWUNG_FACING`]).
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::camp::through;
use super::shoulders::{STAND_FEET, smooth};
use super::*;
use crate::graph::Blend1dChild;

/// The spin's speed (0..1), on both.
pub const SWING_SPEED: &str = "swing_speed";
/// The grown-up's param (0/1) and state.
pub const SWINGING_CHILD: &str = "swinging_child";
pub const SWINGING: &str = "swinging_child_round";
/// The child's param (0/1) and state.
pub const SWUNG: &str = "swung";
pub const SWUNG_ROUND: &str = "swung_round";
const SWING_SLOW: &str = "swinging_slow_loop";
const SWING_FAST: &str = "swinging_fast_loop";
const SWUNG_SLOW: &str = "swung_slow_loop";
const SWUNG_FAST: &str = "swung_fast_loop";
/// The child's yaw from the grown-up's while it is swung (degrees): facing it.
pub const SWUNG_FACING: f32 = 180.0;
/// How fast the grown-up turns at full speed (turns a second).
pub const SWING_TURNS: f32 = 0.85;
/// One step round and back (s): the stepping loops' length.
const STEP_SECS: f32 = 0.6;

/// How fast the grown-up turns to its left (radians a second) at this speed (0..1).
pub fn swing_rate(speed: f32) -> f32 {
    speed.clamp(0.0, 1.0) * SWING_TURNS * std::f32::consts::TAU
}

/// Where the child's root is, ahead of the grown-up in its frame (1.8 m grown-up).
const ROOT: Vec3 = Vec3::new(0.0, 0.0, -0.7);
/// The child the poses are made for (m), and how much bigger the grown-up is.
const NOMINAL_CHILD: f32 = 1.25;
const NOMINAL: f32 = 1.8 / NOMINAL_CHILD;

/// The child's root while it is swung, in the grown-up's frame (m), for these standing
/// heights (turn it [`SWUNG_FACING`]).
pub fn swung_root(carrier_height: f32, child_height: f32) -> Vec3 {
    let _ = child_height;
    ROOT * (carrier_height / 1.8)
}

/// A point in the grown-up's frame (1.8 m) in the child's frame (1.8 m body), for the
/// nominal pair.
fn on_grown_up(p: Vec3) -> Vec3 {
    let into = Quat::from_rotation_y((-SWUNG_FACING).to_radians());
    into * ((p - ROOT) * NOMINAL)
}

/// Where the hands meet (the grown-up's frame): low and close when slow, out and up when
/// fast (the grown-up's left hand holds the child's right).
fn hands(fast: f32) -> [Vec3; 2] {
    let y = 1.1 + 0.1 * fast;
    let z = -0.33 - 0.02 * fast;
    [Vec3::new(-0.11, y, z), Vec3::new(0.11, y, z)]
}

/// The grown-up stepping round (`step` 0..1 through a step, `fast` 0..1).
fn swinging(at: f32, step: f32, fast: f32) -> Key {
    let h = hands(fast);
    // One foot up at a time: the left on the first half, the right on the second.
    let lift = |side: usize| {
        let u = (step * 2.0 - side as f32).clamp(0.0, 1.0);
        (u * std::f32::consts::PI).sin()
    };
    let foot = |side: usize| {
        if lift(side) > 0.05 {
            None
        } else {
            Some(STAND_FEET[side] * Vec3::new(1.5, 1.0, 1.0))
        }
    };
    let leg = |side: usize| {
        let l = lift(side);
        [30.0 * l, 6.0, 45.0 * l, 10.0 * l]
    };
    Key {
        at,
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.02 - 0.03 * fast, 0.03 + 0.03 * fast),
        pitch: 2.0 + 4.0 * fast,
        spine: [2.0, 1.0, -2.0, -8.0 - 6.0 * fast],
        leg: [leg(0), leg(1)],
        plant: [Some(h[0]), Some(h[1]), foot(0), foot(1)],
        knee: [Vec3::new(-0.2, 0.2, -1.0), Vec3::new(0.2, 0.2, -1.0)],
        elbow: [Vec3::new(-0.6, -1.0, 0.1), Vec3::new(0.6, -1.0, 0.1)],
        effort: 0.4 + 0.4 * fast,
        ..Key::STAND
    }
}

/// The child: skipping round on its feet, leaning back on the hands (`fast` 0), or lifted
/// and flying out, its legs trailing (`fast` 1); `step` 0..1 through a step.
fn swung(at: f32, step: f32, fast: f32) -> Key {
    let h = hands(fast);
    // Its right hand in the grown-up's left.
    let grip = |p: Vec3| on_grown_up(p);
    let wave = (step * std::f32::consts::TAU).sin();
    if fast < 0.5 {
        // Skipping sideways, a foot up at a time.
        let lift = |side: usize| {
            let u = (step * 2.0 - side as f32).clamp(0.0, 1.0);
            (u * std::f32::consts::PI).sin()
        };
        let foot = |side: usize| {
            (lift(side) <= 0.05).then_some(STAND_FEET[side] * Vec3::new(1.4, 1.0, 1.0))
        };
        let leg = |side: usize| {
            let l = lift(side);
            [35.0 * l, 10.0 + 8.0 * l, 55.0 * l, 15.0 * l]
        };
        return Key {
            at,
            hips: Vec3::new(
                0.0,
                HIPS_HEIGHT - 0.03 + 0.03 * smooth(1.0 - wave.abs()),
                0.0,
            ),
            pitch: 6.0,
            spine: [-2.0, -2.0, 1.0, -6.0],
            leg: [leg(0), leg(1)],
            plant: [Some(grip(h[1])), Some(grip(h[0])), foot(0), foot(1)],
            knee: [Vec3::new(-0.2, 0.2, -1.0), Vec3::new(0.2, 0.2, -1.0)],
            elbow: [Vec3::new(-0.6, -1.0, 0.2), Vec3::new(0.6, -1.0, 0.2)],
            effort: 0.3,
            ..Key::STAND
        };
    }
    // Flying out: its body along the arms, head toward the grown-up, legs out behind, a
    // little lower than the hands; the legs kick a little.
    let hips_on = Vec3::new(0.0, h[0].y - 0.24, ROOT.z - 0.31);
    Key {
        at,
        hips: on_grown_up(hips_on),
        pitch: -68.0,
        spine: [4.0, 4.0, 8.0, 22.0],
        leg: [
            [8.0 + 10.0 * wave, 14.0, 20.0 + 15.0 * wave, 20.0],
            [8.0 - 10.0 * wave, 14.0, 20.0 - 15.0 * wave, 20.0],
        ],
        plant: [Some(grip(h[1])), Some(grip(h[0])), None, None],
        elbow: [Vec3::new(-1.0, -0.6, 0.0), Vec3::new(1.0, -0.6, 0.0)],
        effort: 0.5,
        ..Key::STAND
    }
}

fn steps(f: impl Fn(f32, f32) -> Key) -> Vec<Key> {
    (0..=8)
        .map(|i| {
            let at = i as f32 / 8.0;
            f(at, at)
        })
        .collect()
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        through(
            s,
            SWING_SLOW,
            STEP_SECS,
            true,
            steps(|at, st| swinging(at, st, 0.0)),
            2.0,
            2.0,
        ),
        through(
            s,
            SWING_FAST,
            STEP_SECS,
            true,
            steps(|at, st| swinging(at, st, 1.0)),
            2.0,
            2.0,
        ),
        through(
            s,
            SWUNG_SLOW,
            STEP_SECS,
            true,
            steps(|at, st| swung(at, st, 0.0)),
            2.0,
            2.0,
        ),
        // (Off its feet: the floor curve keeps foot IK off.)
        through(
            s,
            SWUNG_FAST,
            STEP_SECS,
            true,
            steps(|at, st| swung(at, st, 1.0)),
            0.0,
            1.0,
        ),
    ]
}

pub(super) fn states() -> Vec<StateDef> {
    let state = |name: &str, slow: &str, fast: &str, from: f32| StateDef {
        name: name.into(),
        node: NodeDef::Blend1d {
            param: SWING_SPEED.into(),
            children: vec![
                Blend1dChild {
                    at: from,
                    node: NodeDef::clip(slow),
                },
                Blend1dChild {
                    at: 1.0,
                    node: NodeDef::clip(fast),
                },
            ],
            sync: true,
            match_speed: false,
        },
        speed: 1.0,
        speed_param: None,
    };
    vec![
        state(SWINGING, SWING_SLOW, SWING_FAST, 0.2),
        // The child stays on its feet until the spin is under way.
        state(SWUNG_ROUND, SWUNG_SLOW, SWUNG_FAST, 0.45),
    ]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    let param = |p: &str, on: bool| {
        if on {
            Condition::param(p, Cmp::Gt, 0.5)
        } else {
            Condition::param(p, Cmp::Lt, 0.5)
        }
    };
    vec![
        TransitionDef::new("move", SWINGING, param(SWINGING_CHILD, true), 0.3),
        TransitionDef::new(SWINGING, "move", param(SWINGING_CHILD, false), 0.4).inertialize(),
        TransitionDef::new("move", SWUNG_ROUND, param(SWUNG, true), 0.3),
        TransitionDef::new(SWUNG_ROUND, "move", param(SWUNG, false), 0.4).inertialize(),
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
    fn a_child_swung_round_holds_on_and_flies_out() {
        let s = super::super::skeleton();
        let k = super::super::body_scale(&s);
        let cs = clips(&s);
        let clip = |n: &str| cs.iter().find(|c| c.name == n).unwrap();
        let at = |m: &[Xf], b: &str| m[s.bone(b)].t;
        let c = NOMINAL_CHILD / 1.8;
        let root = swung_root(1.8, NOMINAL_CHILD) * k;
        let turn = Quat::from_rotation_y(SWUNG_FACING.to_radians());
        for (grown, child, fast) in [
            (SWING_SLOW, SWUNG_SLOW, false),
            (SWING_FAST, SWUNG_FAST, true),
        ] {
            for i in 0..4 {
                let t = i as f32 / 4.0 * STEP_SECS;
                let g = posed(&s, clip(grown), t);
                let m = posed(&s, clip(child), t);
                let on = |b: &str| root + turn * (at(&m, b) * c);
                // Hands in hands: its right in the grown-up's left.
                for (mine, theirs) in [("hand_r", "hand_l"), ("hand_l", "hand_r")] {
                    let (a, b) = (on(mine), at(&g, theirs));
                    assert!(a.distance(b) < 0.08 * k, "{mine} {a} in {theirs} {b} ({t})");
                }
                let (hips, feet) = (on("hips"), on("foot_l").min(on("foot_r")));
                if fast {
                    // Off the ground, out beyond its root, the feet furthest out.
                    assert!(feet.y > 0.25 * k, "feet up at {feet}");
                    assert!(hips.z < root.z, "hips {hips} out past {root}");
                    assert!(on("foot_l").z < hips.z, "legs out behind");
                } else {
                    assert!(feet.y < 0.1 * k, "on its feet at {feet}");
                }
            }
        }
        assert!(swing_rate(1.0) > swing_rate(0.5) && swing_rate(0.0) == 0.0);
    }
}
