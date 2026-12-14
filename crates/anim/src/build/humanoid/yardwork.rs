//! Chores at the door ([`crate::yardwork`] plays them): sweeping the step with a besom, leaning
//! on it to talk, shaking a cloth out, and splitting firewood at a block, gathering the split
//! pieces and carrying the armful in.
//!
//! * `broom` (0 or 1) has the besom in the right hand, carried head down beside the body
//!   ([`HOLDING_BROOM`]); with `sweep` up as well it is swept in strokes across the ground
//!   ahead with both hands ([`SWEEPING`]), and with `lean` up as well it stands upright ahead
//!   and the person leans on its top, weight on one leg ([`LEANING_ON_BROOM`]: a lean with
//!   no broom is still against a wall).
//! * `cloth` (0 or 1) holds a cloth up by two corners ([`HOLDING_CLOTH`]); the `shake_cloth`
//!   trigger shakes it out twice, snapping it down ([`SHAKE_CLOTH_CLIP`]).
//! * `axe` (0 or 1) holds the axe in both hands, its head resting on the chopping block
//!   [`BLOCK_AHEAD`] ahead with its top [`BLOCK_TOP`] high ([`HOLDING_AXE`]); each `chop`
//!   trigger swings it up over the head and down into the block ([`CHOP_CLIP`], the `axe_hit`
//!   event at [`CHOP_HIT`]).
//! * `gather_logs` crouches and gathers the split pieces into the arms ([`GATHER_CLIP`]), and
//!   `carry_logs` (0 or 1) carries the armful against the chest ([`CARRYING_LOGS`]).
//!
//! The props in hand are this crate's ([`crate::tools`]): the besom's shaft and head run
//! through the fists; the axe is in the right fist; the cloth hangs from both; the logs lie
//! across the forearms.

use super::market::{REST_L, REST_R, UPPER, Waypoint, at, lean, reach};
use super::town::ALL;
use super::water::layer;
use super::*;

/// The game's (0 or 1).
pub const BROOM: &str = "broom";
pub const SWEEP: &str = "sweep";
pub const CLOTH: &str = "cloth";
pub const AXE: &str = "axe";
pub const CARRY_LOGS: &str = "carry_logs";
/// The eased layers (this crate's, 0..1).
pub const HOLDING_BROOM: &str = "holding_broom";
pub const SWEEPING: &str = "sweeping";
pub const LEANING_ON_BROOM: &str = "leaning_on_broom";
pub const HOLDING_CLOTH: &str = "holding_cloth";
pub const HOLDING_AXE: &str = "holding_axe";
pub const CARRYING_LOGS: &str = "carrying_logs";
/// The overlays the triggers play.
pub const SHAKE_CLOTH_CLIP: &str = "shake_cloth";
pub const SHAKE_SECS: f32 = 3.0;
pub const CHOP_CLIP: &str = "chop_wood";
pub const CHOP_SECS: f32 = 1.4;
/// When the axe bites the block, s into [`CHOP_CLIP`] (the `axe_hit` event).
pub const CHOP_HIT: f32 = 0.62;
pub const GATHER_CLIP: &str = "gather_logs";
pub const GATHER_SECS: f32 = 2.8;
/// The `wave` trigger's hello, with the right hand, or with the left while the right holds
/// the besom or the axe.
pub const WAVE_HELLO_CLIPS: [&str; 2] = ["wave_hello_left", "wave_hello"];
pub const WAVE_HELLO_SECS: f32 = 2.0;
/// When the gathered pieces are in the arms (s into [`GATHER_CLIP`]).
pub const GATHERED: f32 = 1.15;
/// Where the hands pick the split pieces up, either side of the block (character frame, m,
/// for a 1.8 m body): the left hand's two, then the right's three.
pub const GATHER_FROM: [Vec3; 5] = [
    Vec3::new(-0.36, 0.0, -0.42),
    Vec3::new(-0.28, 0.0, -0.34),
    Vec3::new(0.36, 0.0, -0.42),
    Vec3::new(0.3, 0.0, -0.32),
    Vec3::new(0.42, 0.0, -0.28),
];
/// The chopping block ahead of the person (its middle, m) and its top's height (character
/// frame, a 1.8 m body's).
pub const BLOCK_AHEAD: f32 = 0.72;
pub const BLOCK_TOP: f32 = 0.48;
/// The besom: from the lower (right) fist down to the end of its twigs as it is swept and
/// carried, and all of it from the twigs' end to the shaft's top (m). Stood on the ground,
/// its shaft slides through the fists ([`crate::tools`] stands it on the ground under them).
pub const BROOM_BELOW: f32 = 1.0;
pub const BROOM_LENGTH: f32 = 1.45;
/// The axe: from the right fist along the thumb to the middle of its head, and back to the
/// handle's end (m).
pub const AXE_REACH: f32 = 0.62;
pub const AXE_BUTT: f32 = 0.12;

const CARRY_BROOM_CLIP: &str = "broom_carried";
const SWEEP_CLIP: &str = "broom_sweeping";
const BROOM_LEAN_CLIP: &str = "broom_leaned_on";
const CLOTH_HELD_CLIP: &str = "cloth_held";
const AXE_HELD_CLIP: &str = "axe_held";
const LOGS_CARRIED_CLIP: &str = "logs_carried";

/// A fist placed by where it closes, its thumb along `thumb`, the palm toward `palm`
/// (the right hand: the fingers curl from the palm side round the thumb's line).
fn grip_r(t: f32, p: Vec3, thumb: Vec3, palm: Vec3) -> Waypoint {
    let th = thumb.normalize();
    let palm = (palm - th * palm.dot(th)).normalize();
    let fingers = palm.cross(th).normalize();
    (t, p - fingers * 0.085, fingers, palm)
}

fn grip_l(t: f32, p: Vec3, thumb: Vec3, palm: Vec3) -> Waypoint {
    let th = thumb.normalize();
    let palm = (palm - th * palm.dot(th)).normalize();
    let fingers = th.cross(palm).normalize();
    (t, p - fingers * 0.085, fingers, palm)
}

/// An open hand placed by where its fist would close.
fn fist(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    let p_ = (palm - f * palm.dot(f)).normalize();
    (t, p - f * 0.085, f, p_)
}

fn stand(at: f32) -> Key {
    Key { at, ..Key::STAND }
}

/// The besom's twigs on the ground at `head`, its shaft running up toward `pivot`: the fists
/// on it (right below, left `apart` above), both thumbs up the shaft.
fn on_broom(t: f32, head: Vec3, pivot: Vec3, apart: f32) -> (Waypoint, Waypoint) {
    let down = (head - pivot).normalize();
    let r = head - down * BROOM_BELOW;
    let l = r - down * apart;
    let side = down.cross(Vec3::Y).normalize_or(Vec3::X);
    (grip_l(t, l, -down, side), grip_r(t, r, -down, -side))
}

/// The axe's head at `head`, its handle back along `toward` the hands: the right fist
/// [`AXE_REACH`] back from the head, the left at the handle's end, thumbs toward the head.
fn on_axe(t: f32, head: Vec3, back: Vec3) -> (Waypoint, Waypoint) {
    let b = back.normalize();
    let r = head + b * AXE_REACH;
    let l = r + b * (AXE_BUTT - 0.03);
    let up = b.cross(Vec3::X).normalize_or(Vec3::Y);
    (grip_l(t, l, -b, up), grip_r(t, r, -b, -up))
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        carry_broom(s),
        sweep(s),
        broom_lean(s),
        cloth_held(s),
        shake_cloth(s),
        axe_held(s),
        chop(s),
        gather(s),
        logs_carried(s),
        wave_hello(s, 0),
        wave_hello(s, 1),
    ]
}

static ARMS: [[&str; 4]; 2] = [
    ["clavicle_l", "upper_arm_l", "lower_arm_l", "hand_l"],
    ["clavicle_r", "upper_arm_r", "lower_arm_r", "hand_r"],
];

/// A hello across the street: the hand up beside the head, palm out, swung from the elbow
/// three times, held a moment (the overlay fades it back to whatever the hand was doing).
fn wave_hello(s: &Skeleton, side: usize) -> AnimationClip {
    let sign = if side == 0 { -1.0 } else { 1.0 };
    let swings = [
        (0.0, 0.0),
        (0.25, 1.0),
        (0.5, -1.0),
        (0.75, 1.0),
        (1.0, -1.0),
        (1.25, 1.0),
        (1.5, 0.0),
        (WAVE_HELLO_SECS, 0.0),
    ];
    let path: Vec<Waypoint> = swings
        .iter()
        .map(|&(t, w)| {
            let p = Vec3::new(sign * (0.34 + 0.05 * w), 1.6 - 0.01 * w * w, -0.2);
            let fingers = Vec3::new(sign * 0.3 * w, 1.0, -0.12);
            (t, p, fingers.normalize(), Vec3::NEG_Z)
        })
        .collect();
    let mut paths = [None, None];
    paths[side] = Some(path);
    reach(
        s,
        WAVE_HELLO_CLIPS[side],
        WAVE_HELLO_SECS,
        false,
        vec![stand(0.0), stand(1.0)],
        paths,
        [Vec3::new(-0.8, -0.5, 0.2), Vec3::new(0.8, -0.5, 0.2)],
        &ARMS[side],
    )
    .with_curve(["open_l", "open_r"][side], 2, |_| 1.0)
}

/// The besom carried in the right hand, head down and trailing a little behind.
fn carry_broom(s: &Skeleton) -> AnimationClip {
    let head = Vec3::new(0.3, 0.05, 0.5);
    let pivot = Vec3::new(0.22, 1.5, -0.35);
    let (_, r) = on_broom(0.0, head, pivot, 0.4);
    let r2 = (2.0, r.1, r.2, r.3);
    reach(
        s,
        CARRY_BROOM_CLIP,
        2.0,
        true,
        vec![stand(0.0), stand(1.0)],
        [
            Some(vec![at(0.0, REST_L), at(2.0, REST_L)]),
            Some(vec![r, r2]),
        ],
        [Vec3::new(-0.5, -0.8, 0.3), Vec3::new(0.6, -0.6, 0.6)],
        &UPPER,
    )
}

/// Sweeping: the twigs drawn across the ground ahead from right to left in a stroke, lifted
/// and brought back, twice round a loop; leaning over it, the eyes on the step.
fn sweep(s: &Skeleton) -> AnimationClip {
    let secs = 2.4;
    let k = |t: f32| t / secs;
    // The left hand on the top of the shaft before the chest is the pivot the stroke swings
    // the twigs round.
    let pivot = Vec3::new(-0.04, 1.2, -0.22);
    let stroke = |t0: f32| {
        [
            (t0, Vec3::new(0.38, 0.03, -0.72)),
            (t0 + 0.55, Vec3::new(-0.22, 0.03, -0.88)),
            (t0 + 0.8, Vec3::new(-0.14, 0.14, -0.82)),
            (t0 + 1.2, Vec3::new(0.38, 0.03, -0.72)),
        ]
    };
    let mut l = Vec::new();
    let mut r = Vec::new();
    for (t, h) in stroke(0.0)
        .into_iter()
        .chain(stroke(1.2).into_iter().skip(1))
    {
        let (a, b) = on_broom(t, h, pivot, 0.36);
        l.push(a);
        r.push(b);
    }
    // Bent over it from the waist (the layer is from the spine up, so the bend is all
    // there: the hips stay the legs').
    let bent = |at: f32, twist: f32| Key {
        at,
        spine: [-20.0 + twist, -8.0, 2.0, -12.0],
        ..Key::STAND
    };
    reach(
        s,
        SWEEP_CLIP,
        secs,
        true,
        vec![
            bent(0.0, 0.0),
            bent(k(0.55), -2.0),
            bent(k(1.2), 0.0),
            bent(k(1.75), -2.0),
            bent(1.0, 0.0),
        ],
        [Some(l), Some(r)],
        [Vec3::new(-0.6, -0.7, 0.4), Vec3::new(0.7, -0.7, 0.2)],
        &UPPER,
    )
}

/// Leaning on the besom to talk: it stands upright ahead on the right, both hands on its top,
/// the weight on the right leg, the left knee easy.
fn broom_lean(s: &Skeleton) -> AnimationClip {
    let secs = 4.0;
    let k = |t: f32| t / secs;
    let head = Vec3::new(0.24, 0.03, -0.46);
    let pivot = Vec3::new(0.18, 1.3, -0.34);
    let easy = |at: f32, sway: f32| Key {
        at,
        hips: Key::STAND.hips + Vec3::new(0.035 + sway, -0.015, 0.0),
        pitch: -5.0,
        spine: [-2.0, -2.0, 2.0, 4.0],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.15, 0.08, -0.04)),
            Some(Vec3::new(0.1, 0.08, 0.02)),
        ],
        ..Key::STAND
    };
    // Both hands stacked on the shaft's top.
    let hands = |t: f32| {
        let down = (head - pivot).normalize();
        let r = head - down * (BROOM_LENGTH - 0.14);
        let side = down.cross(Vec3::Y).normalize_or(Vec3::X);
        (
            grip_l(t, r - down * 0.08, -down, side),
            grip_r(t, r, -down, -side),
        )
    };
    let (l0, r0) = hands(0.0);
    let (l1, r1) = hands(secs);
    reach(
        s,
        BROOM_LEAN_CLIP,
        secs,
        true,
        vec![easy(0.0, 0.0), easy(k(2.0), 0.01), easy(1.0, 0.0)],
        [Some(vec![l0, l1]), Some(vec![r0, r1])],
        [Vec3::new(-0.6, -0.8, 0.2), Vec3::new(0.7, -0.7, 0.2)],
        &ALL,
    )
}

/// Holding a cloth up by two corners before the chest, pinched between fingers and thumbs.
fn cloth_at(t: f32, y: f32, wide: f32, out: f32) -> (Waypoint, Waypoint) {
    let r = Vec3::new(wide, y, -out);
    (
        fist(t, mirror(r), Vec3::new(0.2, 0.9, -0.3), Vec3::NEG_Z),
        fist(t, r, Vec3::new(-0.2, 0.9, -0.3), Vec3::NEG_Z),
    )
}

fn mirror(v: Vec3) -> Vec3 {
    Vec3::new(-v.x, v.y, v.z)
}

fn cloth_held(s: &Skeleton) -> AnimationClip {
    let (l0, r0) = cloth_at(0.0, 1.22, 0.3, 0.36);
    let (l1, r1) = cloth_at(2.0, 1.22, 0.3, 0.36);
    reach(
        s,
        CLOTH_HELD_CLIP,
        2.0,
        true,
        vec![stand(0.0), stand(1.0)],
        [Some(vec![l0, l1]), Some(vec![r0, r1])],
        [Vec3::new(-0.7, -0.7, 0.2), Vec3::new(0.7, -0.7, 0.2)],
        &UPPER,
    )
}

/// Shaking it out: up high, a snap down, up, a snap; again; and back to holding it.
fn shake_cloth(s: &Skeleton) -> AnimationClip {
    let secs = SHAKE_SECS;
    let k = |t: f32| t / secs;
    let beats = [
        (0.0, 1.22, 0.3, 0.36),
        (0.4, 1.52, 0.34, 0.42),
        (0.56, 1.02, 0.32, 0.5),
        (0.74, 1.38, 0.33, 0.44),
        (0.9, 1.04, 0.32, 0.5),
        (1.25, 1.5, 0.34, 0.42),
        (1.41, 1.0, 0.32, 0.5),
        (1.59, 1.36, 0.33, 0.44),
        (1.75, 1.04, 0.32, 0.5),
        (2.3, 1.22, 0.3, 0.36),
        (secs, 1.22, 0.3, 0.36),
    ];
    let mut l = Vec::new();
    let mut r = Vec::new();
    for (t, y, w, o) in beats {
        let (a, b) = cloth_at(t, y, w, o);
        l.push(a);
        r.push(b);
    }
    let snap = |at: f32, d: f32| lean(at, [-4.0 * d, -3.0 * d, 2.0, -4.0 * d]);
    reach(
        s,
        SHAKE_CLOTH_CLIP,
        secs,
        false,
        vec![
            snap(0.0, 0.0),
            snap(k(0.4), -0.5),
            snap(k(0.56), 1.0),
            snap(k(0.9), 1.0),
            snap(k(1.25), -0.5),
            snap(k(1.41), 1.0),
            snap(k(1.75), 1.0),
            snap(k(2.3), 0.0),
            snap(1.0, 0.0),
        ],
        [Some(l), Some(r)],
        [Vec3::new(-0.7, -0.7, 0.2), Vec3::new(0.7, -0.7, 0.2)],
        &UPPER,
    )
}

/// The axe's head resting on the block between strokes.
fn axe_rest(t: f32) -> (Waypoint, Waypoint) {
    on_axe(
        t,
        Vec3::new(0.0, BLOCK_TOP + 0.04, -BLOCK_AHEAD + 0.04),
        Vec3::new(0.08, 0.6, 0.78),
    )
}

/// Squared up to the block, feet apart.
fn at_block(at: f32, bend: f32, rise: f32) -> Key {
    Key {
        at,
        hips: Key::STAND.hips + Vec3::new(0.0, -0.05 * bend + 0.01 * rise, 0.04 * bend),
        pitch: -14.0 * bend + 4.0 * rise,
        spine: [
            -6.0 * bend + 4.0 * rise,
            -4.0 * bend + 2.0 * rise,
            2.0,
            -10.0 * bend,
        ],
        leg: [[18.0 * bend, 4.0, 26.0 * bend, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.17, 0.08, 0.04)),
            Some(Vec3::new(0.17, 0.08, -0.02)),
        ],
        ..Key::STAND
    }
}

fn axe_held(s: &Skeleton) -> AnimationClip {
    let (l0, r0) = axe_rest(0.0);
    let (l1, r1) = axe_rest(2.0);
    // From the spine up only (a layer): the hips' pitch goes into the spine.
    let held = |at: f32| {
        let k = at_block(at, 0.5, 0.0);
        Key {
            at,
            spine: [k.spine[0] + k.pitch, k.spine[1], k.spine[2], k.spine[3]],
            ..Key::STAND
        }
    };
    reach(
        s,
        AXE_HELD_CLIP,
        2.0,
        true,
        vec![held(0.0), held(1.0)],
        [Some(vec![l0, l1]), Some(vec![r0, r1])],
        [Vec3::new(-0.6, -0.8, 0.2), Vec3::new(0.6, -0.8, 0.2)],
        &UPPER,
    )
}

/// One stroke: the axe swung up over the right shoulder and the head, down in an arc into the
/// block at [`CHOP_HIT`] with the knees giving, a wrench to free it, and back to rest.
fn chop(s: &Skeleton) -> AnimationClip {
    let secs = CHOP_SECS;
    let k = |t: f32| t / secs;
    let strike = Vec3::new(0.0, BLOCK_TOP + 0.03, -BLOCK_AHEAD + 0.02);
    let poses = [
        (0.0, None),
        // Up past the right shoulder, the head trailing behind.
        (
            0.25,
            Some((Vec3::new(0.32, 1.4, 0.3), Vec3::new(-0.2, -0.3, -0.93))),
        ),
        // Over the head, the head of the axe behind it.
        (
            0.45,
            Some((Vec3::new(0.05, 2.36, 0.3), Vec3::new(0.0, -0.85, -0.5))),
        ),
        // Coming over and down.
        (
            0.54,
            Some((Vec3::new(0.03, 1.98, -0.62), Vec3::new(0.0, -0.3, 0.95))),
        ),
        (CHOP_HIT, Some((strike, Vec3::new(0.06, 0.55, 0.83)))),
        (CHOP_HIT + 0.18, Some((strike, Vec3::new(0.06, 0.5, 0.86)))),
        (
            CHOP_HIT + 0.32,
            Some((strike + Vec3::Y * 0.03, Vec3::new(0.1, 0.62, 0.78))),
        ),
        (1.15, None),
        (secs, None),
    ];
    let mut l = Vec::new();
    let mut r = Vec::new();
    for (t, pose) in poses {
        let (a, b) = match pose {
            Some((head, back)) => on_axe(t, head, back),
            None => axe_rest(t),
        };
        l.push(a);
        r.push(b);
    }
    reach(
        s,
        CHOP_CLIP,
        secs,
        false,
        vec![
            at_block(0.0, 0.5, 0.0),
            at_block(k(0.45), 0.0, 1.0),
            at_block(k(CHOP_HIT), 1.0, 0.0),
            at_block(k(CHOP_HIT + 0.3), 1.0, 0.0),
            at_block(1.0, 0.5, 0.0),
        ],
        [Some(l), Some(r)],
        [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.7, -0.6, 0.3)],
        &ALL,
    )
    .with_event(k(CHOP_HIT), "axe_hit", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("effort", 31, |ph| {
        let t = ph * CHOP_SECS;
        (1.0 - ((t - CHOP_HIT) / 0.25).powi(2)).max(0.0)
    })
}

/// The armful: both forearms across before the chest, palms up, the logs lying on them.
fn armful(t: f32) -> (Waypoint, Waypoint) {
    let r = Vec3::new(0.16, 1.02, -0.3);
    (
        fist(t, mirror(r), Vec3::new(0.85, 0.15, -0.5), Vec3::Y),
        fist(t, r, Vec3::new(-0.85, 0.15, -0.5), Vec3::Y),
    )
}

fn logs_carried(s: &Skeleton) -> AnimationClip {
    let (l0, r0) = armful(0.0);
    let (l1, r1) = armful(2.0);
    reach(
        s,
        LOGS_CARRIED_CLIP,
        2.0,
        true,
        vec![
            lean(0.0, [2.0, 2.0, 0.0, -6.0]),
            lean(1.0, [2.0, 2.0, 0.0, -6.0]),
        ],
        [Some(vec![l0, l1]), Some(vec![r0, r1])],
        [Vec3::new(-0.8, -0.6, 0.3), Vec3::new(0.8, -0.6, 0.3)],
        &UPPER,
    )
}

/// Gathering the split pieces: down into a crouch, the right hand picking up on the right and
/// the left on the left (either side of the block, [`GATHER_FROM`]), into the arms, up with
/// the armful.
fn gather(s: &Skeleton) -> AnimationClip {
    let secs = GATHER_SECS;
    let k = |t: f32| t / secs;
    let ground = |t: f32, x: f32, z: f32, right: bool| {
        let p = Vec3::new(x, 0.12, z);
        if right {
            fist(t, p, Vec3::new(0.0, -0.8, -0.6), Vec3::NEG_X)
        } else {
            fist(t, p, Vec3::new(0.0, -0.8, -0.6), Vec3::X)
        }
    };
    let held = |t: f32| armful(t);
    let low = |t: f32| {
        // Low before the knees, squatting.
        let r = Vec3::new(0.15, 0.5, -0.3);
        (
            fist(t, mirror(r), Vec3::new(0.85, 0.15, -0.5), Vec3::Y),
            fist(t, r, Vec3::new(-0.85, 0.15, -0.5), Vec3::Y),
        )
    };
    reach(
        s,
        GATHER_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            squat(k(0.6)),
            squat(k(1.9)),
            Key {
                at: k(2.5),
                ..lean(0.0, [2.0, 2.0, 0.0, -6.0])
            },
            lean(1.0, [2.0, 2.0, 0.0, -6.0]),
        ],
        [
            Some(vec![
                at(0.0, REST_L),
                ground(0.6, -0.36, -0.42, false),
                ground(0.85, -0.28, -0.34, false),
                low(1.15).0,
                low(1.9).0,
                held(2.5).0,
                held(secs).0,
            ]),
            Some(vec![
                at(0.0, REST_R),
                ground(0.65, 0.36, -0.42, true),
                ground(0.9, 0.3, -0.32, true),
                ground(1.3, 0.42, -0.28, true),
                low(1.6).1,
                low(1.9).1,
                held(2.5).1,
                held(secs).1,
            ]),
        ],
        [Vec3::new(-0.6, -0.8, 0.3), Vec3::new(0.6, -0.8, 0.3)],
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
}

/// Down on the haunches by the block, sitting back so the head clears it, the knees apart.
fn squat(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.5, 0.2),
        pitch: -46.0,
        spine: [-10.0, -6.0, 6.0, 16.0],
        leg: [[95.0, 18.0, 120.0, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.2, 0.08, 0.02)),
            Some(Vec3::new(0.2, 0.08, 0.02)),
        ],
        knee: [Vec3::new(-0.7, 0.0, -0.7), Vec3::new(0.7, 0.0, -0.7)],
        ..Key::STAND
    }
}

/// The chores' layers over `base`: the besom carried on the right arm alone; sweeping, the
/// cloth, the axe and the armful over the upper body; leaning on the besom over the whole.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let base = layer(base, CARRY_BROOM_CLIP, &[UPPER_ARM[1]], HOLDING_BROOM);
    let base = layer(base, SWEEP_CLIP, &["spine"], SWEEPING);
    let base = layer(base, CLOTH_HELD_CLIP, &["spine"], HOLDING_CLOTH);
    let base = layer(base, AXE_HELD_CLIP, &["spine"], HOLDING_AXE);
    let base = layer(base, LOGS_CARRIED_CLIP, &["spine"], CARRYING_LOGS);
    layer(base, BROOM_LEAN_CLIP, &["hips"], LEANING_ON_BROOM)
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

    fn fist_of(pose: &[Xf], s: &Skeleton, bone: &str) -> Vec3 {
        let h = pose[s.bone(bone)];
        h.t + h.r * Vec3::new(0.0, -0.085, 0.0)
    }

    /// Along the right thumb from its fist (the besom's shaft is up it, the axe's head on).
    fn along_thumb(pose: &[Xf], s: &Skeleton, d: f32) -> Vec3 {
        let h = pose[s.bone("hand_r")];
        fist_of(pose, s, "hand_r") + h.r * Vec3::NEG_Z * d
    }

    fn clip(s: &Skeleton, name: &str) -> AnimationClip {
        clips(s).into_iter().find(|c| c.name == name).unwrap()
    }

    #[test]
    fn the_besom_sweeps_the_ground_and_the_axe_meets_the_block() {
        let s = super::super::skeleton();
        // The twigs on the ground ahead through the stroke: from the right fist down the line
        // from the left one.
        for t in [0.0, 0.55, 1.2] {
            let p = posed(&s, &clip(&s, SWEEP_CLIP), t);
            let head = along_thumb(&p, &s, -BROOM_BELOW);
            assert!(
                head.y.abs() < 0.15 && head.z < -0.5,
                "sweeping at {t}: {head}"
            );
            // The left hand up the shaft, before the chest.
            let (l, r) = (fist_of(&p, &s, "hand_l"), fist_of(&p, &s, "hand_r"));
            assert!(l.z < -0.15 && l.y > 1.05, "the left hand at {l}");
            let up = p[s.bone("hand_r")].r * Vec3::NEG_Z;
            let off = (l - r) - up * (l - r).dot(up);
            assert!(off.length() < 0.07, "the left hand {off} off the shaft");
        }
        // The axe's head at the block's top as it bites.
        let p = posed(&s, &clip(&s, CHOP_CLIP), CHOP_HIT + 0.05);
        let head = along_thumb(&p, &s, AXE_REACH);
        let block = Vec3::new(0.0, BLOCK_TOP, -BLOCK_AHEAD);
        assert!(head.distance(block) < 0.12, "the axe at {head}");
        // Up over the head before it.
        let p = posed(&s, &clip(&s, CHOP_CLIP), 0.45);
        let r = fist_of(&p, &s, "hand_r");
        assert!(r.y > 1.75, "raised to {r}");
        assert!(along_thumb(&p, &s, AXE_REACH).y > 2.1);
    }
}
