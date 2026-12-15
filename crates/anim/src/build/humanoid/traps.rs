//! Traps and tinkering ([`crate::traps`] plays them): setting a device down and taking it
//! back, winding a clockwork decoy and letting it go, a foot caught in a trap's jaws, and
//! crouched in a cage.
//!
//! * `set_device` ([`SET_DEVICE_SECS`], the whole body): a stride in, down on the left knee,
//!   the trap held by its jaws in both fists and laid on the ground [`DEVICE_AHEAD`] ahead
//!   (event `device_down` at [`DEVICE_DOWN_AT`]), the springs pressed flat with both palms
//!   twice to lay the jaws open (event `device_armed` at [`DEVICE_ARMED_AT`]), and back up
//!   and back. The trap is drawn in the fists until it is down.
//! * `take_device` ([`TAKE_DEVICE_SECS`]): the same stride and kneel, the jaws taken in both
//!   fists (event `device_taken` at [`DEVICE_TAKEN_AT`]: the game takes its own away), lifted
//!   and carried up to the belly, and put away at the right hip (event `device_stowed` at
//!   [`DEVICE_STOWED_AT`]).
//! * `wind_decoy` ([`WIND_DECOY_SECS`]): the brass walker carried in both hands, set down on
//!   its wheels [`DEVICE_AHEAD`] ahead (event `decoy_down` at [`DECOY_DOWN_AT`]), steadied by
//!   the left palm on its head while the right turns the key in its back four times (event
//!   `wind_turn` at each of [`WIND_TURNS`]), let go (event `decoy_let_go` at
//!   [`DECOY_LET_GO_AT`]: the game starts it walking), and up.
//! * `caught_by_the_leg` ([`CAUGHT_SECS`], looping, a layer over everything by
//!   [`HELD_BY_LEG`]): the left foot held fast at [`CAUGHT_FOOT`], the hands round the thigh
//!   hauling at it, then down over it prying at the jaws, and up again.
//! * `wrench` ([`WRENCH_SECS`]): a try at breaking free, crouched and heaving up and back
//!   against the held foot (event `wrench` at [`WRENCH_AT`]); it ends where the caught loop
//!   starts. `wrench_free` ([`WRENCH_FREE_SECS`]): the same heave, but the foot comes out
//!   (event `wrenched_free` at [`WRENCH_AT`]), the knee snatched up, a stagger and a step
//!   back under the body.
//! * `caged` ([`CAGED_SECS`], looping, a layer by [`IN_CAGE`]): sat on the heels, hunched
//!   under a roof [`CAGE_ROOF`] high, both fists on the bars [`CAGE_BARS_AHEAD`] ahead,
//!   shaking them, then slumping back and looking out.
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::market::{REST_L, REST_R, Waypoint, at, reach};
use super::town::ALL;
use super::water::layer;
use super::*;

pub const SET_DEVICE_CLIP: &str = "set_device";
pub const SET_DEVICE_SECS: f32 = 3.6;
pub const DEVICE_DOWN_AT: f32 = 1.3;
pub const DEVICE_ARMED_AT: f32 = 2.05;
pub const TAKE_DEVICE_CLIP: &str = "take_device";
pub const TAKE_DEVICE_SECS: f32 = 3.4;
pub const DEVICE_TAKEN_AT: f32 = 1.3;
pub const DEVICE_STOWED_AT: f32 = 2.95;
/// How far ahead a device is set down (and taken up), m: the middle of its plate.
pub const DEVICE_AHEAD: f32 = 0.92;
/// The trap's jaws as the fists hold them (a ring of this radius, lying flat), m.
pub const TRAP_JAWS: f32 = 0.18;
pub const WIND_DECOY_CLIP: &str = "wind_decoy";
pub const WIND_DECOY_SECS: f32 = 4.6;
pub const DECOY_DOWN_AT: f32 = 1.2;
/// Each turn of the key at its furthest, s.
pub const WIND_TURNS: [f32; 4] = [1.75, 2.1, 2.45, 2.8];
pub const DECOY_LET_GO_AT: f32 = 3.05;
/// The decoy: its body's middle above its wheels' feet, its body's radius, and the key in
/// its back (from the middle of its feet, the walker facing away), m.
pub const DECOY_MIDDLE: f32 = 0.26;
pub const DECOY_RADIUS: f32 = 0.11;
pub const DECOY_KEY: Vec3 = Vec3::new(0.0, 0.32, 0.14);
pub const DECOY_HEAD_TOP: f32 = 0.54;
/// The game's param (0 or 1): a foot held in a trap's jaws.
pub const CAUGHT_LEG: &str = "caught_leg";
/// Its eased layer weight.
pub const HELD_BY_LEG: &str = "held_by_leg";
pub const CAUGHT_CLIP: &str = "caught_by_the_leg";
pub const CAUGHT_SECS: f32 = 3.2;
/// The held ankle (character frame, m): the game puts the trap's jaws round it.
pub const CAUGHT_FOOT: Vec3 = Vec3::new(-0.11, 0.08, -0.02);
pub const WRENCH_CLIP: &str = "wrench";
pub const WRENCH_SECS: f32 = 1.0;
pub const WRENCH_FREE_CLIP: &str = "wrench_free";
pub const WRENCH_FREE_SECS: f32 = 1.6;
pub const WRENCH_AT: f32 = 0.45;
/// The game's param (0 or 1): shut in a cage.
pub const CAGED: &str = "caged";
pub const IN_CAGE: &str = "in_cage";
pub const CAGED_CLIP: &str = "caged_loop";
pub const CAGED_SECS: f32 = 4.0;
/// The cage's door bars ahead of the body (the cage's middle) and its roof, m.
pub const CAGE_BARS_AHEAD: f32 = 0.56;
pub const CAGE_ROOF: f32 = 0.8;

/// Where the device's plate lies (character frame).
pub const DEVICE_AT: Vec3 = Vec3::new(0.0, 0.0, -DEVICE_AHEAD);

/// The stride in: the kneel and its feet are this much further ahead than standing.
const IN: f32 = 0.55;

/// `v` with its part along `u` taken out, normalized.
fn across(v: Vec3, u: Vec3) -> Vec3 {
    (v - u * v.dot(u)).normalize()
}

/// A fist round something running along `thumb` at `p`, the fingers as near `fingers` as
/// that allows (the right thumb is fingers × palm, the left palm × fingers).
fn grip(t: f32, p: Vec3, thumb: Vec3, fingers: Vec3, right: bool) -> Waypoint {
    let u = thumb.normalize();
    let f = across(fingers, u);
    let palm = if right { u.cross(f) } else { f.cross(u) };
    (t, p - f * 0.085, f, palm)
}

/// An open hand placed by its palm's middle.
fn open(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    (t, p - f * 0.085, f, across(palm, f))
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        set_device(s),
        take_device(s),
        wind_decoy(s),
        caught(s),
        wrench(s, false),
        wrench(s, true),
        caged(s),
    ]
}

pub(super) fn layers(base: NodeDef) -> NodeDef {
    let base = layer(base, CAUGHT_CLIP, &["hips"], HELD_BY_LEG);
    layer(base, CAGED_CLIP, &["hips"], IN_CAGE)
}

fn stand(at: f32) -> Key {
    Key { at, ..Key::STAND }
}

/// The right foot swinging forward (`back`: back again), the left planted.
fn stepping(at: f32, back: bool) -> Key {
    let z = if back { -IN * 0.8 } else { -IN * 0.6 };
    Key {
        at,
        hips: Vec3::new(0.0, 0.94, -0.14),
        pitch: -4.0,
        spine: [-2.0, -2.0, -2.0, -6.0],
        leg: [[-6.0, 4.0, 10.0, 6.0], [40.0, 6.0, 60.0, 0.0]],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.11, 0.08, 0.0)),
            Some(Vec3::new(0.15, 0.2, z)),
        ],
        knee: [Vec3::NEG_Z, Vec3::new(0.1, 0.3, -1.0)],
        effort: 0.3,
        ..Key::STAND
    }
}

/// Lunged: the right foot planted ahead where it will kneel by, the left heel lifting.
fn lunged(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.02, 0.8, -0.3),
        pitch: -12.0,
        spine: [-4.0, -4.0, -4.0, -10.0],
        leg: [[-20.0, 4.0, 30.0, 20.0], [55.0, 6.0, 70.0, 0.0]],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.11, 0.1, 0.02)),
            Some(Vec3::new(0.16, 0.09, -0.3 - IN)),
        ],
        knee: [Vec3::new(0.0, -0.4, -1.0), Vec3::new(0.2, 0.3, -1.0)],
        effort: 0.4,
        ..Key::STAND
    }
}

/// Down on the left knee, the right foot planted ahead, the whole kneel [`IN`] further on
/// than standing, leaned over by `down` (0..1.2).
fn kneel(at: f32, down: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.03 * down, 0.52 - 0.03 * down, 0.1 - IN),
        pitch: -14.0 - 40.0 * down,
        yaw: -8.0 * down,
        roll: -6.0 * down,
        spine: [-4.0 - 6.0 * down, -4.0 - 6.0 * down, 4.0, -6.0 - 8.0 * down],
        leg: [[-10.0, 6.0, 110.0, -40.0], [80.0, 8.0, 90.0, 0.0]],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.14, 0.08, 0.48 - IN)),
            Some(Vec3::new(0.16, 0.09, -0.3 - IN)),
        ],
        knee: [Vec3::new(0.0, -1.0, -0.3), Vec3::new(0.2, 0.3, -1.0)],
        effort: 0.3,
        ..Key::STAND
    }
}

/// The fists on the trap's jaws either side, its middle at `c`.
fn on_jaws(t: f32, c: Vec3) -> [Waypoint; 2] {
    [
        grip(
            t,
            c - Vec3::X * TRAP_JAWS,
            Vec3::NEG_Z,
            Vec3::new(0.35, -1.0, 0.0),
            false,
        ),
        grip(
            t,
            c + Vec3::X * TRAP_JAWS,
            Vec3::NEG_Z,
            Vec3::new(-0.35, -1.0, 0.0),
            true,
        ),
    ]
}

/// How far out from the middle the palms press the springs, m.
const SPRING_PRESS: f32 = 0.22;

/// The palms flat on the springs' ends, `lift` m off them.
fn on_springs(t: f32, lift: f32) -> [Waypoint; 2] {
    let c = DEVICE_AT + Vec3::Y * (0.06 + lift);
    [
        open(
            t,
            c - Vec3::X * SPRING_PRESS,
            Vec3::new(0.25, -0.15, -1.0),
            Vec3::NEG_Y,
        ),
        open(
            t,
            c + Vec3::X * SPRING_PRESS,
            Vec3::new(-0.25, -0.15, -1.0),
            Vec3::NEG_Y,
        ),
    ]
}

/// Paths for both hands from a list of moments, each one waypoint per hand.
fn paths(list: Vec<[Waypoint; 2]>) -> [Option<Vec<Waypoint>>; 2] {
    let (l, r): (Vec<_>, Vec<_>) = list.into_iter().map(|[l, r]| (l, r)).unzip();
    [Some(l), Some(r)]
}

fn rest(t: f32) -> [Waypoint; 2] {
    [at(t, REST_L), at(t, REST_R)]
}

/// Where the fists hold the trap's middle while it is carried at the belly.
const CARRIED: Vec3 = Vec3::new(0.0, 0.92, -0.3);
/// The trap's middle in the fists as it lies down (just above the plate).
const TRAP_DOWN: Vec3 = Vec3::new(0.0, 0.05, -DEVICE_AHEAD);

const KNEEL_ELBOWS: [Vec3; 2] = [Vec3::new(-0.8, -0.5, 0.3), Vec3::new(0.8, -0.5, 0.3)];

/// Setting a trap: carried in, laid down, its springs pressed flat to open the jaws, and up.
fn set_device(s: &Skeleton) -> AnimationClip {
    let secs = SET_DEVICE_SECS;
    let k = |t: f32| t / secs;
    let hands = vec![
        rest(0.0),
        on_jaws(0.3, CARRIED),
        on_jaws(0.6, Vec3::new(0.0, 0.62, -0.6)),
        on_jaws(0.95, Vec3::new(0.0, 0.3, -0.88)),
        on_jaws(DEVICE_DOWN_AT, TRAP_DOWN),
        on_springs(1.5, 0.06),
        on_springs(1.68, 0.0),
        on_springs(1.85, 0.05),
        on_springs(DEVICE_ARMED_AT, 0.0),
        on_springs(2.3, 0.14),
        rest(2.9),
        rest(secs),
    ];
    reach(
        s,
        SET_DEVICE_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            stepping(k(0.3), false),
            lunged(k(0.6)),
            kneel(k(0.95), 0.6),
            kneel(k(DEVICE_DOWN_AT), 1.0),
            kneel(k(1.68), 1.15),
            kneel(k(2.1), 1.15),
            kneel(k(2.35), 0.6),
            lunged(k(2.7)),
            stepping(k(3.0), true),
            stand(k(3.35)),
            stand(1.0),
        ],
        paths(hands),
        KNEEL_ELBOWS,
        &ALL,
    )
    .with_event(k(DEVICE_DOWN_AT), "device_down", Some("hand_r"))
    .with_event(k(DEVICE_ARMED_AT), "device_armed", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, move |ph| {
        if ph * secs < DEVICE_DOWN_AT {
            0.85
        } else {
            0.1
        }
    })
    .with_curve("effort", 2, move |ph| {
        let t = ph * secs;
        if (1.55..2.1).contains(&t) { 0.8 } else { 0.35 }
    })
}

/// Taking a trap back: in and down, the jaws taken up, carried up to the belly and put away
/// at the right hip.
fn take_device(s: &Skeleton) -> AnimationClip {
    let secs = TAKE_DEVICE_SECS;
    let k = |t: f32| t / secs;
    // At the right hip, the trap hung from both fists against the thigh.
    let hip = Vec3::new(0.2, 0.86, -0.08);
    let hands = vec![
        rest(0.0),
        rest(0.4),
        on_jaws(1.05, TRAP_DOWN + Vec3::new(0.0, 0.1, 0.0)),
        on_jaws(DEVICE_TAKEN_AT, TRAP_DOWN),
        on_jaws(1.65, Vec3::new(0.0, 0.3, -0.88)),
        on_jaws(2.0, Vec3::new(0.0, 0.62, -0.6)),
        on_jaws(2.35, CARRIED),
        on_jaws(2.65, CARRIED),
        on_jaws(DEVICE_STOWED_AT, hip),
        rest(3.3),
        rest(secs),
    ];
    reach(
        s,
        TAKE_DEVICE_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            stepping(k(0.3), false),
            lunged(k(0.6)),
            kneel(k(0.95), 0.7),
            kneel(k(DEVICE_TAKEN_AT), 1.0),
            kneel(k(1.6), 0.6),
            lunged(k(1.95)),
            stepping(k(2.25), true),
            stand(k(2.6)),
            stand(1.0),
        ],
        paths(hands),
        KNEEL_ELBOWS,
        &ALL,
    )
    .with_event(k(DEVICE_TAKEN_AT), "device_taken", Some("hand_r"))
    .with_event(k(DEVICE_STOWED_AT), "device_stowed", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, move |ph| {
        let t = ph * secs;
        if (DEVICE_TAKEN_AT..DEVICE_STOWED_AT).contains(&t) {
            0.85
        } else {
            0.15
        }
    })
    .with_curve("effort", 2, |_| 0.35)
}

/// The fists either side of the decoy's body, its feet at `feet`.
fn on_decoy(t: f32, feet: Vec3) -> [Waypoint; 2] {
    let c = feet + Vec3::Y * DECOY_MIDDLE;
    let x = DECOY_RADIUS + 0.035;
    [
        grip(
            t,
            c - Vec3::X * x,
            Vec3::new(0.0, 0.3, -1.0),
            Vec3::new(0.5, -1.0, 0.0),
            false,
        ),
        grip(
            t,
            c + Vec3::X * x,
            Vec3::new(0.0, 0.3, -1.0),
            Vec3::new(-0.5, -1.0, 0.0),
            true,
        ),
    ]
}

/// The left palm on the decoy's head, steadying it.
fn on_head(t: f32) -> Waypoint {
    open(
        t,
        DEVICE_AT + Vec3::new(0.0, DECOY_HEAD_TOP + 0.03, -0.01),
        Vec3::new(0.2, -0.3, -1.0),
        Vec3::NEG_Y,
    )
}

/// The right fingers pinching the key, turned `deg` round its shaft (clockwise from the
/// winder's side, thumb up at 0).
fn on_key(t: f32, deg: f32) -> Waypoint {
    let a = deg.to_radians();
    let f = Vec3::NEG_Z;
    let palm = Vec3::new(-a.cos(), -a.sin(), 0.0);
    let p = DEVICE_AT + DECOY_KEY + Vec3::new(0.0, 0.0, 0.025);
    (t, p - f * 0.085, f, palm)
}

/// Winding the clockwork decoy: carried in, set on its wheels, the key turned four times, let
/// go, and up.
fn wind_decoy(s: &Skeleton) -> AnimationClip {
    let secs = WIND_DECOY_SECS;
    let k = |t: f32| t / secs;
    let carried = Vec3::new(0.0, 0.76, -0.32);
    let mut left = vec![];
    let mut right = vec![];
    for [l, r] in [
        rest(0.0),
        on_decoy(0.3, carried),
        on_decoy(0.6, Vec3::new(0.0, 0.5, -0.6)),
        on_decoy(0.95, Vec3::new(0.0, 0.12, -0.9)),
        on_decoy(DECOY_DOWN_AT, DEVICE_AT),
    ] {
        left.push(l);
        right.push(r);
    }
    left.extend([on_head(1.45), on_head(DECOY_LET_GO_AT)]);
    right.push(on_key(1.55, 0.0));
    for &c in &WIND_TURNS {
        right.push(on_key(c - 0.17, 0.0));
        right.push(on_key(c, 80.0));
    }
    right.push(on_key(2.95, 0.0));
    right.push(on_key(DECOY_LET_GO_AT, 0.0));
    // Let go: both hands lifted back off it.
    let off = |t: f32| -> [Waypoint; 2] {
        [
            open(
                t,
                Vec3::new(-0.16, 0.66, -0.72),
                Vec3::new(0.1, -0.4, -1.0),
                Vec3::NEG_Y,
            ),
            open(
                t,
                Vec3::new(0.16, 0.6, -0.68),
                Vec3::new(-0.1, -0.4, -1.0),
                Vec3::NEG_Y,
            ),
        ]
    };
    for [l, r] in [off(3.35), rest(3.95), rest(secs)] {
        left.push(l);
        right.push(r);
    }
    let mut clip = reach(
        s,
        WIND_DECOY_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            stepping(k(0.3), false),
            lunged(k(0.6)),
            kneel(k(0.95), 0.5),
            kneel(k(DECOY_DOWN_AT), 0.8),
            kneel(k(1.55), 0.6),
            kneel(k(DECOY_LET_GO_AT), 0.6),
            kneel(k(3.35), 0.3),
            lunged(k(3.7)),
            stepping(k(4.0), true),
            stand(k(4.35)),
            stand(1.0),
        ],
        [Some(left), Some(right)],
        KNEEL_ELBOWS,
        &ALL,
    )
    .with_event(k(DECOY_DOWN_AT), "decoy_down", Some("hand_r"))
    .with_event(k(DECOY_LET_GO_AT), "decoy_let_go", Some("hand_r"));
    for &c in &WIND_TURNS {
        clip = clip.with_event(k(c), "wind_turn", Some("hand_r"));
    }
    clip.with_curve("floor", 2, |_| 1.0)
        .with_curve("grip", 2, move |ph| {
            let t = ph * secs;
            if t < DECOY_DOWN_AT {
                0.85
            } else if (1.5..DECOY_LET_GO_AT).contains(&t) {
                0.6
            } else {
                0.15
            }
        })
        .with_curve("effort", 2, |_| 0.3)
}

/// Where the right foot stands while the left is held: a little behind and out, braced.
const BRACED_FOOT: Vec3 = Vec3::new(0.17, 0.08, 0.16);

/// Caught by the left leg, the hips at `hips`, the trunk pitched `pitch`, the right foot at
/// `right` (planted, or `None` for the joint angles' own).
fn held(at: f32, hips: Vec3, pitch: f32, spine: [f32; 4], effort: f32) -> Key {
    let bend = ((0.9 - hips.y) / 0.35).clamp(0.0, 1.0);
    Key {
        at,
        hips,
        pitch,
        roll: 4.0,
        yaw: 6.0,
        spine,
        leg: [
            [10.0, 4.0, 10.0, 0.0],
            [20.0 + 60.0 * bend, 8.0, 30.0 + 80.0 * bend, 0.0],
        ],
        plant: [None, None, Some(CAUGHT_FOOT), Some(BRACED_FOOT)],
        knee: [Vec3::new(-0.2, 0.0, -1.0), Vec3::new(0.3, 0.2, -1.0)],
        effort,
        ..Key::STAND
    }
}

/// A point on the held thigh, `u` of the way from the hip down to the ankle.
fn thigh(hips: Vec3, u: f32) -> Vec3 {
    let hip = hips + Vec3::new(-0.09, -0.04, 0.0);
    hip.lerp(CAUGHT_FOOT, u)
}

/// How far down the thigh the hands hold it (0 the hip, 1 the ankle).
const THIGH_GRIP: f32 = 0.24;

/// Both hands round the held thigh above the knee: the left round its outside, the right
/// across its front.
fn on_thigh(t: f32, hips: Vec3) -> [Waypoint; 2] {
    let p = thigh(hips, THIGH_GRIP);
    [
        open(
            t,
            p + Vec3::new(-0.075, 0.0, 0.01),
            Vec3::new(0.25, -0.45, -0.85),
            Vec3::X,
        ),
        open(
            t,
            p + Vec3::new(0.02, 0.06, -0.075),
            Vec3::new(-0.6, -0.75, 0.1),
            Vec3::new(-0.2, 0.0, 1.0),
        ),
    ]
}

/// The fists on the jaws' tops round the shin, `spread` m further apart than shut.
fn on_trap(t: f32, spread: f32) -> [Waypoint; 2] {
    let j = CAUGHT_FOOT + Vec3::new(0.0, 0.2, -0.02);
    let x = 0.055 + spread;
    [
        grip(
            t,
            j - Vec3::X * x,
            Vec3::NEG_Z,
            Vec3::new(0.4, -1.0, 0.0),
            false,
        ),
        grip(
            t,
            j + Vec3::X * x,
            Vec3::NEG_Z,
            Vec3::new(-0.4, -1.0, 0.0),
            true,
        ),
    ]
}

const UPRIGHT: Vec3 = Vec3::new(0.02, 0.88, 0.1);
const UPRIGHT_SPINE: [f32; 4] = [-8.0, -8.0, -6.0, -6.0];
const HEAVED: Vec3 = Vec3::new(0.03, 0.9, 0.2);
const HEAVED_SPINE: [f32; 4] = [2.0, 4.0, 8.0, 12.0];
const CROUCHED: Vec3 = Vec3::new(0.06, 0.56, 0.14);
const CROUCHED_SPINE: [f32; 4] = [-14.0, -14.0, -6.0, 6.0];

/// The caught loop: hauling at the thigh, heaving back against it, then down over the trap
/// prying at its jaws, and up again.
fn caught(s: &Skeleton) -> AnimationClip {
    let secs = CAUGHT_SECS;
    let k = |t: f32| t / secs;
    let hands = vec![
        on_thigh(0.0, UPRIGHT),
        on_thigh(0.5, HEAVED),
        on_thigh(0.75, HEAVED),
        on_thigh(1.05, UPRIGHT),
        on_trap(1.45, 0.0),
        on_trap(1.7, 0.03),
        on_trap(1.9, 0.0),
        on_trap(2.15, 0.035),
        on_trap(2.4, 0.0),
        on_thigh(2.85, UPRIGHT),
        on_thigh(secs, UPRIGHT),
    ];
    reach(
        s,
        CAUGHT_CLIP,
        secs,
        true,
        vec![
            held(0.0, UPRIGHT, -42.0, UPRIGHT_SPINE, 0.5),
            held(k(0.5), HEAVED, -14.0, HEAVED_SPINE, 0.9),
            held(k(0.75), HEAVED, -14.0, HEAVED_SPINE, 0.9),
            held(k(1.05), UPRIGHT, -42.0, UPRIGHT_SPINE, 0.5),
            held(k(1.45), CROUCHED, -58.0, CROUCHED_SPINE, 0.5),
            held(k(1.7), CROUCHED, -60.0, CROUCHED_SPINE, 0.9),
            held(k(1.9), CROUCHED, -58.0, CROUCHED_SPINE, 0.5),
            held(k(2.15), CROUCHED, -60.0, CROUCHED_SPINE, 0.9),
            held(k(2.4), CROUCHED, -58.0, CROUCHED_SPINE, 0.5),
            held(k(2.85), UPRIGHT, -42.0, UPRIGHT_SPINE, 0.5),
            held(1.0, UPRIGHT, -42.0, UPRIGHT_SPINE, 0.5),
        ],
        paths(hands),
        [Vec3::new(-0.8, -0.4, 0.4), Vec3::new(0.6, -0.6, 0.4)],
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, |_| 0.8)
    .with_curve("effort", 2, move |ph| {
        let t = ph * secs;
        if (0.35..0.85).contains(&t) || (1.6..2.25).contains(&t) {
            0.9
        } else {
            0.5
        }
    })
}

/// A try at breaking free: crouched, then a heave up and back against the held foot. With
/// `free` the foot comes out: the knee snatched up, a stagger back and a step under.
fn wrench(s: &Skeleton, free: bool) -> AnimationClip {
    let secs = if free { WRENCH_FREE_SECS } else { WRENCH_SECS };
    let k = |t: f32| t / secs;
    let low = Vec3::new(0.03, 0.78, 0.12);
    let up = Vec3::new(0.03, 0.92, 0.22);
    let mut keys = vec![
        held(0.0, UPRIGHT, -42.0, UPRIGHT_SPINE, 0.5),
        held(k(0.25), low, -36.0, [-10.0, -10.0, -8.0, -4.0], 0.8),
        held(k(WRENCH_AT), up, -6.0, [4.0, 6.0, 10.0, 14.0], 1.0),
    ];
    // Arms flung back and out by the heave.
    let flung = |t: f32| -> [Waypoint; 2] {
        [
            open(
                t,
                Vec3::new(-0.42, 1.0, 0.12),
                Vec3::new(-0.7, -0.6, 0.3),
                Vec3::new(0.0, -0.3, -1.0),
            ),
            open(
                t,
                Vec3::new(0.44, 1.02, 0.1),
                Vec3::new(0.7, -0.6, 0.3),
                Vec3::new(0.0, -0.3, -1.0),
            ),
        ]
    };
    let hands = if free {
        // The left foot out of the jaws and the knee up, landing back by the right; then the
        // right foot stepped forward under the body and the left after it, home.
        let free_key = |at: f32, hips: Vec3, pitch: f32, left: Option<Vec3>, right: Vec3| Key {
            at,
            hips,
            pitch,
            spine: [2.0, 2.0, 4.0, 4.0],
            leg: [[70.0, 8.0, 90.0, 10.0], [8.0, 4.0, 14.0, 0.0]],
            plant: [None, None, left, Some(right)],
            knee: [Vec3::new(-0.1, 0.3, -1.0), Vec3::new(0.2, 0.0, -1.0)],
            effort: 0.7,
            ..Key::STAND
        };
        keys.extend([
            free_key(
                k(0.62),
                Vec3::new(0.02, 0.93, 0.22),
                0.0,
                Some(Vec3::new(-0.12, 0.34, 0.1)),
                BRACED_FOOT,
            ),
            free_key(
                k(0.85),
                Vec3::new(0.0, 0.9, 0.24),
                -4.0,
                Some(Vec3::new(-0.13, 0.08, 0.26)),
                BRACED_FOOT,
            ),
            free_key(
                k(1.1),
                Vec3::new(0.0, 0.94, 0.12),
                -2.0,
                Some(Vec3::new(-0.13, 0.08, 0.26)),
                Vec3::new(0.14, 0.2, 0.06),
            ),
            free_key(
                k(1.3),
                Vec3::new(0.0, 0.95, 0.04),
                0.0,
                Some(Vec3::new(-0.12, 0.18, 0.1)),
                Vec3::new(0.12, 0.08, -0.02),
            ),
            stand(1.0),
        ]);
        vec![
            on_thigh(0.0, UPRIGHT),
            on_thigh(0.25, low),
            on_thigh(0.4, up),
            flung(0.62),
            flung(0.85),
            rest(1.3),
            rest(secs),
        ]
    } else {
        keys.extend([
            held(k(0.7), HEAVED, -16.0, HEAVED_SPINE, 0.7),
            held(1.0, UPRIGHT, -42.0, UPRIGHT_SPINE, 0.5),
        ]);
        vec![
            on_thigh(0.0, UPRIGHT),
            on_thigh(0.25, low),
            on_thigh(WRENCH_AT, up),
            on_thigh(0.7, HEAVED),
            on_thigh(secs, UPRIGHT),
        ]
    };
    let (name, event) = if free {
        (WRENCH_FREE_CLIP, "wrenched_free")
    } else {
        (WRENCH_CLIP, "wrench")
    };
    reach(
        s,
        name,
        secs,
        false,
        keys,
        paths(hands),
        [Vec3::new(-0.8, -0.4, 0.4), Vec3::new(0.6, -0.6, 0.4)],
        &ALL,
    )
    .with_event(k(WRENCH_AT), event, Some("foot_l"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve(
        "grip",
        2,
        move |ph| if ph * secs < 0.5 { 0.85 } else { 0.2 },
    )
    .with_curve("effort", 2, move |ph| {
        let t = ph * secs;
        if (0.2..0.6).contains(&t) { 1.0 } else { 0.5 }
    })
}

/// Sat back on the heels under the cage's roof, hunched by `hunch` (0..1), the head lifted
/// `look` degrees to look out.
fn on_heels(at: f32, hunch: f32, look: f32, effort: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.27 + 0.02 * hunch, 0.2 - 0.06 * hunch),
        pitch: -34.0 - 18.0 * hunch,
        spine: [
            -10.0 - 6.0 * hunch,
            -10.0 - 6.0 * hunch,
            8.0 + look * 0.4,
            10.0 + look,
        ],
        leg: [[110.0, 10.0, 150.0, -40.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.12, 0.08, 0.22)),
            Some(Vec3::new(0.12, 0.08, 0.22)),
        ],
        knee: [Vec3::new(-0.15, 0.0, -1.0), Vec3::new(0.15, 0.0, -1.0)],
        effort,
        ..Key::STAND
    }
}

/// Both fists round the door's bars, `pull` m back toward the body.
fn on_bars(t: f32, pull: f32) -> [Waypoint; 2] {
    let z = -CAGE_BARS_AHEAD + pull;
    [
        grip(t, Vec3::new(-0.17, 0.44, z), Vec3::Y, Vec3::NEG_Z, false),
        grip(t, Vec3::new(0.2, 0.42, z), Vec3::Y, Vec3::NEG_Z, true),
    ]
}

/// The caged loop: the bars shaken hard three times, then slumped back on the heels, still
/// holding them, looking out.
fn caged(s: &Skeleton) -> AnimationClip {
    let secs = CAGED_SECS;
    let k = |t: f32| t / secs;
    let mut hands = vec![on_bars(0.0, 0.03), on_bars(0.4, 0.03)];
    let mut keys = vec![
        on_heels(0.0, 0.6, 10.0, 0.3),
        on_heels(k(0.4), 0.9, 4.0, 0.5),
    ];
    for (i, t) in [0.6, 0.9, 1.2].into_iter().enumerate() {
        hands.push(on_bars(t, 0.07));
        hands.push(on_bars(t + 0.15, 0.0));
        keys.push(on_heels(k(t), 1.0 - 0.05 * i as f32, 0.0, 1.0));
        keys.push(on_heels(k(t + 0.15), 0.85, 6.0, 0.8));
    }
    hands.extend([on_bars(1.9, 0.08), on_bars(3.4, 0.08), on_bars(secs, 0.03)]);
    keys.extend([
        on_heels(k(1.9), 0.4, 16.0, 0.2),
        on_heels(k(3.4), 0.4, 18.0, 0.2),
        on_heels(1.0, 0.6, 10.0, 0.3),
    ]);
    reach(
        s,
        CAGED_CLIP,
        secs,
        true,
        keys,
        paths(hands),
        [Vec3::new(-0.9, -0.4, 0.0), Vec3::new(0.9, -0.4, 0.0)],
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, |_| 0.9)
    .with_curve("effort", 2, move |ph| {
        let t = ph * secs;
        if (0.5..1.5).contains(&t) { 0.9 } else { 0.3 }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;

    fn posed(s: &Skeleton, clip: &AnimationClip, secs: f32) -> Vec<Xf> {
        let mut local = s.rest.clone();
        clip.sample(secs, &ClipBinding::new(clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    fn clip(s: &Skeleton, name: &str) -> AnimationClip {
        clips(s).into_iter().find(|c| c.name == name).unwrap()
    }

    fn fist(s: &Skeleton, m: &[Xf], bone: &str) -> Vec3 {
        let h = m[s.bone(bone)];
        h.t + h.r * Vec3::new(0.0, -0.085, 0.0)
    }

    fn at(s: &Skeleton, m: &[Xf], bone: &str) -> Vec3 {
        m[s.bone(bone)].t
    }

    fn feet_on_the_ground(s: &Skeleton, name: &str, secs: f32) {
        let c = clip(s, name);
        for i in 0..=30 {
            let t = secs * i as f32 / 30.0;
            let m = posed(s, &c, t);
            for b in ["foot_l", "foot_r", "hand_l", "hand_r"] {
                let y = at(s, &m, b).y;
                assert!(y > 0.04, "{name} {b} at {y} under the ground at {t}");
            }
            // The knees may rest on it.
            for b in ["lower_leg_l", "lower_leg_r"] {
                let y = at(s, &m, b).y;
                assert!(y > 0.0, "{name} {b} at {y} under the ground at {t}");
            }
        }
    }

    #[test]
    fn the_trap_and_the_decoy_go_down_where_the_game_puts_them() {
        let s = super::super::skeleton();
        let set = clip(&s, SET_DEVICE_CLIP);
        let m = posed(&s, &set, DEVICE_DOWN_AT);
        let mid = (fist(&s, &m, "hand_l") + fist(&s, &m, "hand_r")) * 0.5;
        assert!(mid.distance(TRAP_DOWN) < 0.04, "trap down at {mid}");
        let gap = fist(&s, &m, "hand_l").distance(fist(&s, &m, "hand_r"));
        assert!((gap - 2.0 * TRAP_JAWS).abs() < 0.04, "fists {gap} apart");
        for t in [1.68, DEVICE_ARMED_AT] {
            let m = posed(&s, &set, t);
            for (b, x) in [("hand_l", -SPRING_PRESS), ("hand_r", SPRING_PRESS)] {
                let want = DEVICE_AT + Vec3::new(x, 0.06, 0.0);
                let d = fist(&s, &m, b).distance(want);
                assert!(d < 0.05, "{b} {d} off its spring at {t}");
            }
        }
        let take = clip(&s, TAKE_DEVICE_CLIP);
        let m = posed(&s, &take, DEVICE_TAKEN_AT);
        let mid = (fist(&s, &m, "hand_l") + fist(&s, &m, "hand_r")) * 0.5;
        assert!(mid.distance(TRAP_DOWN) < 0.04, "trap taken at {mid}");
        let wind = clip(&s, WIND_DECOY_CLIP);
        let m = posed(&s, &wind, DECOY_DOWN_AT);
        let mid = (fist(&s, &m, "hand_l") + fist(&s, &m, "hand_r")) * 0.5;
        let body = DEVICE_AT + Vec3::Y * DECOY_MIDDLE;
        assert!(mid.distance(body) < 0.04, "decoy down at {mid}");
        for t in [1.6, WIND_TURNS[0], WIND_TURNS[3], 2.95] {
            let m = posed(&s, &wind, t);
            let key = DEVICE_AT + DECOY_KEY;
            let d = fist(&s, &m, "hand_r").distance(key + Vec3::Z * 0.025);
            assert!(d < 0.04, "right fingers {d} off the key at {t}");
            let top = DEVICE_AT + Vec3::Y * DECOY_HEAD_TOP;
            let d = fist(&s, &m, "hand_l").distance(top + Vec3::new(0.0, 0.03, -0.01));
            assert!(d < 0.04, "left palm {d} off its head at {t}");
        }
        for (name, secs) in [
            (SET_DEVICE_CLIP, SET_DEVICE_SECS),
            (TAKE_DEVICE_CLIP, TAKE_DEVICE_SECS),
            (WIND_DECOY_CLIP, WIND_DECOY_SECS),
        ] {
            feet_on_the_ground(&s, name, secs);
            // Back where it started.
            let c = clip(&s, name);
            let (a, b) = (posed(&s, &c, 0.0), posed(&s, &c, secs));
            for bone in ["hips", "foot_l", "foot_r", "hand_l", "hand_r"] {
                let d = at(&s, &a, bone).distance(at(&s, &b, bone));
                assert!(d < 0.02, "{name} {bone} ends {d} from where it began");
            }
        }
    }

    #[test]
    fn the_held_foot_stays_in_the_jaws_and_the_loops_close() {
        let s = super::super::skeleton();
        for (name, secs) in [(CAUGHT_CLIP, CAUGHT_SECS), (WRENCH_CLIP, WRENCH_SECS)] {
            let c = clip(&s, name);
            for i in 0..=32 {
                let t = secs * i as f32 / 32.0;
                let m = posed(&s, &c, t);
                let d = at(&s, &m, "foot_l").distance(CAUGHT_FOOT);
                assert!(d < 0.02, "{name} held foot {d} out at {t}");
                let d = at(&s, &m, "foot_r").distance(BRACED_FOOT);
                assert!(d < 0.02, "{name} braced foot {d} off at {t}");
            }
        }
        // The hands on the thigh, then on the jaws.
        let c = clip(&s, CAUGHT_CLIP);
        let m = posed(&s, &c, 0.0);
        let p = thigh(UPRIGHT, THIGH_GRIP);
        for b in ["hand_l", "hand_r"] {
            let d = fist(&s, &m, b).distance(p);
            assert!(d < 0.11, "{b} {d} off the thigh");
        }
        for t in [1.45, 1.9, 2.4] {
            let m = posed(&s, &c, t);
            let j = CAUGHT_FOOT + Vec3::new(0.0, 0.2, -0.02);
            for (b, x) in [("hand_l", -0.055), ("hand_r", 0.055)] {
                let d = fist(&s, &m, b).distance(j + Vec3::X * x);
                assert!(d < 0.04, "{b} {d} off the jaws at {t}");
            }
        }
        // The loops and the wrench's ends meet.
        for (name, secs, other) in [
            (CAUGHT_CLIP, CAUGHT_SECS, None),
            (CAGED_CLIP, CAGED_SECS, None),
            (WRENCH_CLIP, WRENCH_SECS, Some(CAUGHT_CLIP)),
        ] {
            let c = clip(&s, name);
            let a = posed(&s, &c, 0.0);
            let b = posed(&s, &c, secs);
            let o = other.map(|n| posed(&s, &clip(&s, n), 0.0));
            for bone in ["hips", "head", "hand_l", "hand_r", "foot_l", "foot_r"] {
                let d = at(&s, &a, bone).distance(at(&s, &b, bone));
                assert!(d < 0.02, "{name} {bone} {d} apart at the loop");
                if let Some(o) = &o {
                    let d = at(&s, &a, bone).distance(at(&s, o, bone));
                    assert!(d < 0.02, "{name} {bone} {d} from the loop's start");
                }
            }
        }
        // Free: the foot out of the jaws and home under the body at the end.
        let c = clip(&s, WRENCH_FREE_CLIP);
        let m = posed(&s, &c, 0.62);
        assert!(at(&s, &m, "foot_l").y > 0.25, "the knee snatched up");
        feet_on_the_ground(&s, WRENCH_FREE_CLIP, WRENCH_FREE_SECS);
        let end = posed(&s, &c, WRENCH_FREE_SECS);
        let stand = posed(&s, &clip(&s, SET_DEVICE_CLIP), 0.0);
        for bone in ["hips", "foot_l", "foot_r"] {
            let d = at(&s, &end, bone).distance(at(&s, &stand, bone));
            assert!(d < 0.02, "wrench_free {bone} ends {d} from standing");
        }
    }

    #[test]
    fn hunched_under_the_cage_roof_with_both_fists_on_the_bars() {
        let s = super::super::skeleton();
        let c = clip(&s, CAGED_CLIP);
        for i in 0..=40 {
            let t = CAGED_SECS * i as f32 / 40.0;
            let m = posed(&s, &c, t);
            let head = at(&s, &m, "head").y;
            assert!(
                head + 0.13 < CAGE_ROOF,
                "head {head} through the roof at {t}"
            );
            for (b, x) in [("hand_l", -0.2), ("hand_r", 0.2)] {
                let f = fist(&s, &m, b);
                assert!(
                    (f.x - x).abs() < 0.04 && (f.z + CAGE_BARS_AHEAD).abs() < 0.1,
                    "{b} {f} off the bars at {t}"
                );
            }
            for b in ["foot_l", "foot_r", "lower_leg_l", "lower_leg_r", "hips"] {
                let y = at(&s, &m, b).y;
                assert!(y > 0.03, "{b} at {y} under the floor at {t}");
            }
        }
        feet_on_the_ground(&s, CAUGHT_CLIP, CAUGHT_SECS);
    }
}
