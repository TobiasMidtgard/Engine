//! Carrying a body over the shoulder ([`crate::carry`] plays the carrier's side): paired clips
//! made on one clock, the carrier's hands solved onto the body's posed belt and thighs, the
//! body draped over the carrier's right shoulder and moved with it.
//!
//! * **Frames.** While it is lifted, carried, put down or dumped the body's root is the
//!   carrier's root (same place, same yaw: [`CARRIED_AT`] is zero). Before a lift the carrier
//!   stands at [`lift_from`] of the lying body (its frame) turned [`lift_turn`]; the game moves
//!   the body's root onto the carrier's as both triggers fire, and the body's clip begins lying
//!   exactly where it lay.
//! * **Carrier** (triggers, played over the body): `lift_body` ([`LIFT_BODY_SECS`]): down into
//!   a squat behind it, both fists in its belt, hauled up and over the right shoulder (event
//!   `body_up` at [`BODY_UP_AT`], off the ground), the right arm round its thighs, and up.
//!   `put_down_body` ([`PUT_DOWN_SECS`]): down again, tipped off the shoulder and laid on its
//!   side (event `body_down` at [`BODY_DOWN_AT`]), and up. `dump_body` ([`DUMP_SECS`]): bent
//!   forward and shrugged off into whatever lies [`DUMP_AHEAD`] ahead (event `body_dumped` at
//!   [`BODY_DUMPED_AT`]). The game's `carrying_body` param (0/1) eases [`BODY_ON_SHOULDER`], a
//!   layer over the spine and up: the right arm round the thighs, leaned a little under the
//!   load, while the legs walk.
//! * **Body** (graph states): `lifted` from `out_cold_side`, `out_cold_front` or
//!   `dead_on_side` (one clip each, the same length as `lift_body`), then `carried` (draped,
//!   limp, swaying a little); `put_down` lays it on its left side (`out_cold_side`) or, with the
//!   game's `dead` param at 1, its right (`dead_on_side`): when the clip ends the game moves
//!   its root to [`put_down_root`] (carrier frame). `dumped` slides it off into
//!   [`DUMPED_HIPS`]; the game hides it after.
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::market::{REST_L, REST_R, Waypoint, at};
use super::takedown::{Hand, along, eased_at, face_down, goal, model_of, on, side_lying, turned};
use super::water::with_hands;
use super::*;

pub const LIFT_BODY: &str = "lift_body";
/// The carrier's lift clips, one for each lying state in [`LIES`] order: the game's
/// [`LIFT_FROM`] param (0, 1 or 2) on the carrier says which `lift_body` plays.
pub const LIFT_BODY_CLIPS: [&str; 3] = ["lift_body_side", "lift_body_front", "lift_body_dead"];
pub const LIFT_FROM: &str = "lift_from";
pub const LIFT_BODY_SECS: f32 = 2.2;
pub const BODY_UP_AT: f32 = 1.0;
pub const PUT_DOWN_BODY: &str = "put_down_body";
pub const PUT_DOWN_SECS: f32 = 1.9;
pub const BODY_DOWN_AT: f32 = 1.35;
pub const DUMP_BODY: &str = "dump_body";
pub const DUMP_SECS: f32 = 1.3;
pub const BODY_DUMPED_AT: f32 = 0.8;
/// The game's param (0/1) and its eased layer weight.
pub const CARRYING_BODY: &str = "carrying_body";
pub const BODY_ON_SHOULDER: &str = "body_on_shoulder";
pub const CARRY_BODY_CLIP: &str = "carrying_body_loop";
/// The body's states and triggers.
pub const LIFTED: &str = "lifted";
pub const LIFTED_CLIPS: [&str; 3] = ["lifted_side", "lifted_front", "lifted_dead"];
pub const CARRIED: &str = "carried";
pub const PUT_DOWN: &str = "put_down";
pub const PUT_DOWN_CLIPS: [&str; 2] = ["put_down_out_cold", "put_down_dead"];
pub const DUMPED: &str = "dumped";
/// The game's param on the body (0/1): put down dead (on the right side) or out cold.
pub const DEAD: &str = "dead";
/// The body's root while lifted, carried, put down or dumped, from the carrier's (its frame).
pub const CARRIED_AT: Vec3 = Vec3::ZERO;
/// What a body is dumped onto (a cart, a pit's edge) lies this far ahead of the carrier, m:
/// the body's hips end there, on its back, head away, at [`DUMPED_HIPS`] (0.42 m up: a cart
/// bed or a heap about 0.3 m high).
pub const DUMP_AHEAD: f32 = 1.0;
pub const DUMPED_HIPS: Vec3 = Vec3::new(0.04, 0.42, -DUMP_AHEAD);

/// The lying states a body is lifted from, in [`LIFTED_CLIPS`] order.
pub const LIES: [&str; 3] = [
    super::takedown::OUT_COLD_SIDE,
    super::takedown::OUT_COLD_FRONT,
    super::takedown::DEAD_ON_SIDE,
];

/// Where the carrier stands to lift a body lying in `LIES[i]` (the body's frame, m): behind
/// the back of one lying on its side, beside the hips of one face down.
pub const fn lift_from(i: usize) -> Vec3 {
    match i {
        0 => Vec3::new(-0.1, 0.0, 0.52),
        1 => Vec3::new(0.36, 0.0, -0.8),
        _ => Vec3::new(0.1, 0.0, 0.52),
    }
}

/// How the carrier is turned from the lying body, degrees about up (+ to its left): facing
/// the same way for a body on its side, across one face down.
pub const fn lift_turn(i: usize) -> f32 {
    if i == 1 { 90.0 } else { 0.0 }
}

/// Where the game puts the body's root when a `put_down` ends (carrier frame): the lying
/// state's own root, from the carrier's (0: out cold, 1: dead).
pub fn put_down_root(dead: bool) -> Vec3 {
    -lift_from(if dead { 2 } else { 0 })
}

/// The lying key of `LIES[i]`.
fn lying_key(i: usize) -> Key {
    match i {
        0 => side_lying(0, 0.0, 0.08),
        1 => face_down(0.0),
        _ => side_lying(1, 0.0, 0.08),
    }
}

/// A pose (as [`Key::sample`] gives it) with its root moved by `r` then `t` (model metres).
fn re_rooted(mut pose: Vec<(&'static str, Xf)>, r: Quat, t: Vec3) -> Vec<(&'static str, Xf)> {
    for (b, x) in &mut pose {
        if *b == "hips" {
            x.r = r * x.r;
            x.t = r * x.t + t;
        }
    }
    pose
}

/// The body lying in `LIES[i]`, in the carrier's frame.
fn lying_for_carrier(s: &Skeleton, i: usize) -> Vec<(&'static str, Xf)> {
    let k = body_scale(s);
    let pose = Key::sample(
        s,
        &[
            lying_key(i),
            Key {
                at: 1.0,
                ..lying_key(i)
            },
        ],
        0.0,
    )
    .1;
    let turn = Quat::from_rotation_y(-lift_turn(i).to_radians());
    re_rooted(pose, turn, -(turn * lift_from(i)) * k)
}

/// Blend two poses bone by bone (`w` 0: `a`).
fn blend(a: &[(&'static str, Xf)], b: &[(&'static str, Xf)], w: f32) -> Vec<(&'static str, Xf)> {
    a.iter()
        .zip(b)
        .map(|((n, x), (_, y))| (*n, x.lerp(y, w)))
        .collect()
}

// ------------------------------------------------------------------------- the carrier

fn stand(at: f32) -> Key {
    Key { at, ..Key::STAND }
}

/// Squatting low behind the body, leaned in by `down` (0..1), the right shoulder dipped by
/// `dip` (degrees, to get under it).
fn squat(at: f32, down: f32, dip: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.02, 0.6 - 0.1 * down, 0.14),
        pitch: -22.0 - 33.0 * down,
        roll: -dip,
        spine: [-6.0 * down, -6.0 * down, 2.0, -6.0],
        leg: [[85.0, 14.0, 110.0, 10.0], [85.0, 14.0, 110.0, 10.0]],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.19, 0.08, -0.02)),
            Some(Vec3::new(0.19, 0.08, 0.02)),
        ],
        knee: [Vec3::new(-0.4, 0.2, -1.0), Vec3::new(0.4, 0.2, -1.0)],
        effort: 0.6,
        ..Key::STAND
    }
}

/// Standing under the load: a little forward and leaned left against the weight on the
/// right shoulder.
fn loaded(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.95, 0.02),
        pitch: -6.0,
        roll: 3.0,
        spine: [-3.0, -3.0, -2.0, -6.0],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.12, 0.08, 0.0)),
            Some(Vec3::new(0.12, 0.08, 0.0)),
        ],
        effort: 0.6,
        ..Key::STAND
    }
}

/// Bent forward to tip the body off the shoulder.
fn tipping(at: f32, over: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.92 - 0.06 * over, 0.04 + 0.06 * over),
        pitch: -6.0 - 42.0 * over,
        roll: 3.0 + 8.0 * over,
        spine: [-3.0 - 6.0 * over, -3.0 - 6.0 * over, -2.0, -6.0],
        leg: [[10.0 * over, 4.0, 20.0 * over, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.13, 0.08, 0.0)),
            Some(Vec3::new(0.13, 0.08, 0.0)),
        ],
        effort: 0.7,
        ..Key::STAND
    }
}

/// The carrier's chest as `keys` pose it at `t` (no hands).
fn chest_at(s: &Skeleton, keys: &[Key], secs: f32, t: f32) -> Xf {
    model_of(s, &Key::sample(s, keys, t / secs).1)[s.bone("chest")]
}

/// The reference the draped body is made against: the carrier standing loaded.
fn reference(s: &Skeleton) -> Xf {
    chest_at(s, &[loaded(0.0), loaded(1.0)], 1.0, 0.0)
}

// ------------------------------------------------------------------------- the body

/// Draped limp over the right shoulder of a carrier standing [`loaded`]: the belly on the
/// shoulder, the trunk hanging down the carrier's back, the arms dangling, the legs hanging
/// over its chest; `sway` (−1..1) swings the hanging parts a little.
fn draped(at: f32, sway: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.17, 1.6, 0.04),
        pitch: 26.0 + 2.0 * sway,
        yaw: 0.0,
        roll: 180.0,
        spine: [-10.0, -10.0, -14.0 + 3.0 * sway, -18.0],
        turn: [0.0; 4],
        tilt: [0.0; 4],
        arm: [Arm::HANG; 2],
        // Folded over the shoulder: the thighs down the carrier's chest, the shins hanging.
        leg: [
            [148.0, 4.0, 26.0 + 6.0 * sway, -24.0],
            [142.0, -4.0, 34.0 - 6.0 * sway, -24.0],
        ],
        plant: [
            Some(Vec3::new(0.0 + 0.02 * sway, 0.7, 0.36)),
            Some(Vec3::new(0.3 + 0.02 * sway, 0.66, 0.32)),
            None,
            None,
        ],
        knee: [Vec3::NEG_Z; 2],
        elbow: [Vec3::new(-0.3, 0.0, 1.0), Vec3::new(0.3, 0.0, 1.0)],
        effort: 0.0,
    }
}

/// The draped body moved with the carrier's chest at `chest` (from [`reference`]).
fn draped_on(s: &Skeleton, chest: Xf, sway: f32) -> Vec<(&'static str, Xf)> {
    let pose = Key::sample(s, &[draped(0.0, sway), draped(1.0, sway)], 0.0).1;
    let r0 = reference(s);
    let turn = chest.r * r0.r.inverse();
    // Each point p goes to turn·(p − r0.t) + chest.t.
    re_rooted(pose, turn, chest.t - turn * r0.t)
}

/// Sprawled where it was dumped: flung on its back, the head away from the carrier, the
/// knees up and fallen apart, the arms thrown out.
fn in_heap(at: f32) -> Key {
    Key {
        at,
        hips: DUMPED_HIPS,
        pitch: -84.0,
        yaw: 180.0,
        roll: 8.0,
        spine: [4.0, 4.0, 6.0, 10.0],
        turn: [0.0; 4],
        tilt: [0.0; 4],
        arm: [
            Arm {
                abduct: 70.0,
                flex: 20.0,
                elbow: 40.0,
                ..Arm::HANG
            },
            Arm {
                abduct: 40.0,
                flex: -10.0,
                elbow: 20.0,
                ..Arm::HANG
            },
        ],
        leg: [[40.0, 18.0, 70.0, -20.0], [26.0, 12.0, 50.0, -20.0]],
        plant: [None; 4],
        knee: [Vec3::Y; 2],
        elbow: [Vec3::new(0.0, -1.0, 0.3); 2],
        effort: 0.0,
    }
}

// ------------------------------------------------------------------------- the grips

/// A fist in the body's belt at its back, `x` across (body frame), the fingers in under it.
fn belt(s: &Skeleton, b: &[Xf], x: f32) -> (Vec3, Vec3, Vec3) {
    let fingers = turned(s, b, "hips", Vec3::new(0.0, -0.6, -0.8)).normalize();
    let palm = turned(s, b, "hips", Vec3::new(0.0, 0.8, -0.6)).normalize();
    let p = on(s, b, "hips", Vec3::new(x, 0.06, 0.13));
    (p - fingers * 0.085 * body_scale(s), fingers, palm)
}

fn belt_l(s: &Skeleton, b: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    belt(s, b, -0.1)
}

fn belt_r(s: &Skeleton, b: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    belt(s, b, 0.1)
}

/// The right arm round the hanging thighs from in front, the palm pressing them back
/// against the chest, the fingers across them.
fn thighs(s: &Skeleton, b: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    let l = along(s, b, "upper_leg_l", "lower_leg_l", 0.55);
    let r = along(s, b, "upper_leg_r", "lower_leg_r", 0.55);
    let mid = (l + r) * 0.5;
    let fingers = Vec3::new(-0.9, 0.1, 0.3).normalize();
    let palm = Vec3::new(0.0, -0.1, 1.0).normalize();
    let p = mid + Vec3::new(0.04, 0.0, -0.09) * body_scale(s);
    (p - fingers * 0.085 * body_scale(s), fingers, palm)
}

/// A carrier's or body's clip: `body` the body's pose at t (carrier frame), `keys` the
/// carrier's, its hands.
struct Carry {
    secs: f32,
    keys: Vec<Key>,
    hands: [Hand; 2],
}

fn carrier_pose(
    s: &Skeleton,
    c: &Carry,
    body: &dyn Fn(f32) -> Vec<(&'static str, Xf)>,
    t: f32,
) -> Vec<(&'static str, Xf)> {
    let b = model_of(s, &body(t));
    let pose = Key::sample(s, &c.keys, t / c.secs).1;
    with_hands(s, pose, |own| {
        [0, 1].map(|side| goal(s, side, &c.hands[side], own, &b, t))
    })
}

fn hand(
    own: Vec<Waypoint>,
    grip: Option<super::takedown::Grip>,
    hold: Vec<(f32, f32)>,
    elbow: Vec3,
) -> Hand {
    Hand {
        own: Some(own),
        grip,
        hold,
        elbow,
    }
}

// ------------------------------------------------------------------------- the clips

fn lift(_i: usize) -> Carry {
    let secs = LIFT_BODY_SECS;
    let ph = |t: f32| t / secs;
    Carry {
        secs,
        keys: vec![
            stand(0.0),
            squat(ph(0.45), 1.0, 0.0),
            squat(ph(0.75), 0.9, 4.0),
            squat(ph(BODY_UP_AT), 0.85, 10.0),
            Key {
                hips: Vec3::new(0.02, 0.78, 0.08),
                pitch: -26.0,
                ..squat(ph(1.45), 0.5, 6.0)
            },
            loaded(ph(1.9)),
            loaded(1.0),
        ],
        hands: [
            hand(
                vec![
                    at(0.0, REST_L),
                    at(0.3, REST_L),
                    at(1.5, REST_L),
                    at(secs, REST_L),
                ],
                Some(belt_l),
                vec![(0.2, 0.0), (0.45, 1.0), (1.0, 1.0), (1.35, 0.0)],
                Vec3::new(-0.8, -0.4, 0.4),
            ),
            hand(
                vec![at(0.0, REST_R), at(0.3, REST_R), at(secs, REST_R)],
                Some(belt_r),
                vec![(0.2, 0.0), (0.45, 1.0), (0.95, 1.0)],
                Vec3::new(0.8, -0.4, 0.4),
            ),
        ],
    }
}

/// How far the body has gone from lying to draped at `t` in a lift.
fn lift_w(t: f32) -> f32 {
    eased_at(t, &[(0.45, 0.0), (BODY_UP_AT, 1.0)])
}

fn put_down() -> Carry {
    let secs = PUT_DOWN_SECS;
    let ph = |t: f32| t / secs;
    Carry {
        secs,
        keys: vec![
            loaded(0.0),
            squat(ph(0.6), 0.6, 8.0),
            squat(ph(1.0), 0.9, 4.0),
            squat(ph(BODY_DOWN_AT), 1.0, 0.0),
            squat(ph(1.5), 0.9, 0.0),
            stand(1.0),
        ],
        hands: [
            hand(
                vec![at(0.0, REST_L), at(0.3, REST_L), at(secs, REST_L)],
                Some(belt_l),
                vec![(0.4, 0.0), (0.7, 1.0), (BODY_DOWN_AT, 1.0), (1.6, 0.0)],
                Vec3::new(-0.8, -0.4, 0.4),
            ),
            hand(
                vec![at(0.0, REST_R), at(secs, REST_R)],
                Some(thighs),
                vec![(0.0, 1.0), (0.55, 1.0), (0.8, 0.0)],
                Vec3::new(0.8, -0.4, 0.4),
            ),
        ],
    }
}

fn put_down_w(t: f32) -> f32 {
    eased_at(t, &[(0.55, 0.0), (BODY_DOWN_AT, 1.0)])
}

fn dump() -> Carry {
    let secs = DUMP_SECS;
    let ph = |t: f32| t / secs;
    Carry {
        secs,
        keys: vec![
            loaded(0.0),
            tipping(ph(0.45), 1.0),
            tipping(ph(BODY_DUMPED_AT), 0.8),
            stand(1.0),
        ],
        hands: [
            Hand::free(),
            hand(
                vec![at(0.0, REST_R), at(secs, REST_R)],
                Some(thighs),
                vec![(0.0, 1.0), (0.3, 1.0), (0.5, 0.0)],
                Vec3::new(0.8, -0.4, 0.4),
            ),
        ],
    }
}

fn dump_w(t: f32) -> f32 {
    eased_at(t, &[(0.3, 0.0), (BODY_DUMPED_AT, 1.0)])
}

/// The carrying layer: the carrier standing loaded, the right arm round the thighs, the left
/// at its side.
fn carrying() -> Carry {
    Carry {
        secs: 1.0,
        keys: vec![loaded(0.0), loaded(1.0)],
        hands: [
            Hand::free(),
            hand(
                vec![at(0.0, REST_R), at(1.0, REST_R)],
                Some(thighs),
                vec![(0.0, 1.0)],
                Vec3::new(0.8, -0.4, 0.4),
            ),
        ],
    }
}

/// The body's pose at `t` of a lift from `LIES[i]`.
fn lifted_body(s: &Skeleton, i: usize, t: f32) -> Vec<(&'static str, Xf)> {
    let c = lift(i);
    let draped = draped_on(s, chest_at(s, &c.keys, c.secs, t), 0.0);
    blend(&lying_for_carrier(s, i), &draped, lift_w(t))
}

fn put_down_body(s: &Skeleton, dead: bool, t: f32) -> Vec<(&'static str, Xf)> {
    let c = put_down();
    let draped = draped_on(s, chest_at(s, &c.keys, c.secs, t), 0.0);
    blend(
        &draped,
        &lying_for_carrier(s, if dead { 2 } else { 0 }),
        put_down_w(t),
    )
}

/// How far a dumped body turns over the shoulder about the carrier's side axis, degrees: the
/// trunk swings up behind, over the top and down ahead (the short way round would stand it on
/// its head).
const DUMP_TURN: f32 = 244.0;

fn dumped_body(s: &Skeleton, t: f32) -> Vec<(&'static str, Xf)> {
    let c = dump();
    let draped = draped_on(s, chest_at(s, &c.keys, c.secs, t), 0.0);
    let heap = Key::sample(s, &[in_heap(0.0), in_heap(1.0)], 0.0).1;
    let w = dump_w(t);
    let mut pose = blend(&draped, &heap, w);
    let (d, h) = (hips_of(&draped), hips_of(&heap));
    if let Some((_, x)) = pose.iter_mut().find(|(b, _)| *b == "hips") {
        let over = Quat::from_rotation_x(-DUMP_TURN.to_radians() * w) * d.r;
        x.r = over.slerp(h.r, w * w);
        // Up over the shoulder and down onto the cart.
        x.t = d.t.lerp(h.t, w) + Vec3::Y * (0.3 * (w * std::f32::consts::PI).sin());
    }
    pose
}

fn hips_of(pose: &[(&'static str, Xf)]) -> Xf {
    pose.iter().find(|(b, _)| *b == "hips").unwrap().1
}

fn clip_of(
    name: &str,
    secs: f32,
    looping: bool,
    pose: impl Fn(f32) -> Vec<(&'static str, Xf)>,
) -> AnimationClip {
    let samples = (secs * 30.0) as usize + 1;
    AnimationClip::from_fn(name, secs, samples, looping, move |ph| pose(ph * secs)).with_curve(
        "floor",
        2,
        |_| 1.0,
    )
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let mut out = vec![];
    // The carrier's.
    for (i, name) in LIFT_BODY_CLIPS.into_iter().enumerate() {
        let c = lift(i);
        let carrier = clip_of(name, c.secs, false, |t| {
            carrier_pose(s, &c, &|t| lifted_body(s, i, t), t)
        })
        .with_event(BODY_UP_AT / c.secs, "body_up", Some("hand_r"))
        .with_curve("effort", 23, |ph| {
            if (0.2..0.8).contains(&ph) { 0.9 } else { 0.5 }
        });
        out.push(carrier);
    }
    let c = put_down();
    out.push(
        clip_of(PUT_DOWN_BODY, c.secs, false, |t| {
            carrier_pose(s, &c, &|t| put_down_body(s, false, t), t)
        })
        .with_event(BODY_DOWN_AT / c.secs, "body_down", Some("hand_r"))
        .with_curve("effort", 2, |_| 0.6),
    );
    let c = dump();
    out.push(
        clip_of(DUMP_BODY, c.secs, false, |t| {
            carrier_pose(s, &c, &|t| dumped_body(s, t), t)
        })
        .with_event(BODY_DUMPED_AT / c.secs, "body_dumped", Some("hand_r"))
        .with_curve("effort", 2, |_| 0.7),
    );
    let c = carrying();
    out.push(
        clip_of(CARRY_BODY_CLIP, 1.0, true, |t| {
            carrier_pose(s, &c, &|_| draped_on(s, reference(s), 0.0), t)
        })
        .with_curve("effort", 2, |_| 0.5),
    );
    // The body's.
    for (i, name) in LIFTED_CLIPS.into_iter().enumerate() {
        out.push(
            clip_of(name, LIFT_BODY_SECS, false, move |t| lifted_body(s, i, t)).with_event(
                BODY_UP_AT / LIFT_BODY_SECS,
                "body_up",
                Some("hips"),
            ),
        );
    }
    out.push(clip_of(CARRIED, 3.0, true, |t| {
        let sway = (t / 3.0 * std::f32::consts::TAU).sin();
        draped_on(s, reference(s), sway)
    }));
    for (dead, name) in [(false, PUT_DOWN_CLIPS[0]), (true, PUT_DOWN_CLIPS[1])] {
        out.push(
            clip_of(name, PUT_DOWN_SECS, false, move |t| {
                put_down_body(s, dead, t)
            })
            .with_event(BODY_DOWN_AT / PUT_DOWN_SECS, "body_down", Some("hips")),
        );
    }
    out.push(
        clip_of(DUMPED, DUMP_SECS, false, |t| dumped_body(s, t)).with_event(
            BODY_DUMPED_AT / DUMP_SECS,
            "body_dumped",
            Some("hips"),
        ),
    );
    out
}

pub(super) fn layers(base: NodeDef) -> NodeDef {
    NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(NodeDef::clip(CARRY_BODY_CLIP)),
        mask: BoneMaskDef {
            bones: vec!["spine".into()],
            include_children: true,
        },
        weight: Weight::param(BODY_ON_SHOULDER),
        additive: false,
    }
}

/// The body's graph states.
pub(super) fn states() -> Vec<StateDef> {
    let state = |name: &str, node: NodeDef| StateDef {
        name: name.into(),
        node,
        speed: 1.0,
        speed_param: None,
    };
    let mut v: Vec<StateDef> = LIFTED_CLIPS
        .iter()
        .chain(PUT_DOWN_CLIPS.iter())
        .chain([DUMPED].iter())
        .map(|&n| state(n, NodeDef::one_shot(n)))
        .collect();
    v.push(state(CARRIED, NodeDef::clip(CARRIED)));
    v
}

/// Lifted from each lying state, carried after; put down onto the side its `dead` param
/// says, or dumped.
pub(super) fn transitions() -> Vec<TransitionDef> {
    let mut v = vec![];
    // Dead on its face (dropped from above, rolled over, let go after a drag) it is lifted
    // as one out cold on its face is (`lift_from` 1).
    v.push(TransitionDef::new(
        super::from_above::DEAD_FACE_DOWN,
        LIFTED_CLIPS[1],
        Condition::trigger(LIFTED),
        0.0,
    ));
    for (i, lie) in LIES.iter().enumerate() {
        v.push(TransitionDef::new(
            lie,
            LIFTED_CLIPS[i],
            Condition::trigger(LIFTED),
            0.0,
        ));
        v.push(TransitionDef::new(
            LIFTED_CLIPS[i],
            CARRIED,
            Condition::Finished,
            0.0,
        ));
    }
    for (dead, clip, lie) in [
        (false, PUT_DOWN_CLIPS[0], LIES[0]),
        (true, PUT_DOWN_CLIPS[1], LIES[2]),
    ] {
        let side = if dead {
            Condition::param(DEAD, Cmp::Ge, 0.5)
        } else {
            Condition::param(DEAD, Cmp::Lt, 0.5)
        };
        v.push(TransitionDef::new(
            CARRIED,
            clip,
            Condition::All(vec![Condition::trigger(PUT_DOWN), side]),
            0.0,
        ));
        v.push(TransitionDef::new(clip, lie, Condition::Finished, 0.0));
    }
    v.push(TransitionDef::new(
        CARRIED,
        DUMPED,
        Condition::trigger(DUMPED),
        0.0,
    ));
    v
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

    fn at(s: &Skeleton, m: &[Xf], bone: &str) -> Vec3 {
        m[s.bone(bone)].t
    }

    fn fist(s: &Skeleton, m: &[Xf], bone: &str) -> Vec3 {
        let h = m[s.bone(bone)];
        h.t + h.r * Vec3::new(0.0, -0.085, 0.0)
    }

    #[test]
    fn lifted_from_where_it_lay_onto_the_shoulder() {
        let s = super::super::skeleton();
        let lying = super::super::takedown::lying_clips(&s);
        for (i, name) in LIFTED_CLIPS.into_iter().enumerate() {
            // It begins where it lay: the lying state's pose, moved into the carrier's frame.
            let start = posed(&s, &clip(&s, name), 0.0);
            let lie = posed(&s, &lying[i], 0.0);
            let turn = Quat::from_rotation_y(-lift_turn(i).to_radians());
            for b in ["hips", "head", "hand_l", "foot_r"] {
                let want = turn * (at(&s, &lie, b) - lift_from(i));
                let d = at(&s, &start, b).distance(want);
                assert!(d < 0.02, "{name} {b} starts {d} from where it lay");
            }
            // Both fists in its belt as it comes up.
            let carrier = posed(&s, &clip(&s, LIFT_BODY_CLIPS[i]), 0.6);
            let body = posed(&s, &clip(&s, name), 0.6);
            for (side, x) in [("hand_l", -0.1), ("hand_r", 0.1)] {
                let b = on(&s, &body, "hips", Vec3::new(x, 0.06, 0.13));
                let d = fist(&s, &carrier, side).distance(b);
                assert!(d < 0.06, "{name} {side} {d} off the belt");
            }
            // Off the ground at body_up; draped over the right shoulder at the end.
            let up = posed(&s, &clip(&s, name), BODY_UP_AT + 0.05);
            for b in ["hips", "head", "foot_l", "foot_r"] {
                assert!(at(&s, &up, b).y > 0.15, "{name} {b} still down at body_up");
            }
        }
        let end = posed(&s, &clip(&s, LIFTED_CLIPS[0]), LIFT_BODY_SECS);
        let carried = posed(&s, &clip(&s, CARRIED), 0.0);
        for b in ["hips", "head", "hand_l", "foot_r"] {
            let d = at(&s, &end, b).distance(at(&s, &carried, b));
            assert!(
                d < 0.03,
                "{b} {d} from the carried pose at the end of the lift"
            );
        }
        let carrier = posed(&s, &clip(&s, CARRY_BODY_CLIP), 0.0);
        let shoulder = at(&s, &carrier, "upper_arm_r");
        let belly = on(&s, &carried, "hips", Vec3::new(0.0, 0.0, -0.13));
        let d = belly.distance(shoulder);
        assert!(
            d < 0.16,
            "belly {d} from the shoulder ({belly} vs {shoulder})"
        );
        // The head hangs behind, the feet in front.
        assert!(at(&s, &carried, "head").z > 0.1, "head not down the back");
        assert!(at(&s, &carried, "foot_l").z < -0.2, "feet not in front");
        // The right arm round the thighs.
        let l = at(&s, &carried, "upper_leg_l").lerp(at(&s, &carried, "lower_leg_l"), 0.55);
        let d = fist(&s, &carrier, "hand_r").distance(l);
        assert!(d < 0.16, "right fist {d} off the thighs");
    }

    #[test]
    fn put_down_where_the_lying_state_lies_and_dumped_ahead() {
        let s = super::super::skeleton();
        let lying = super::super::takedown::lying_clips(&s);
        for (dead, name, i) in [(false, PUT_DOWN_CLIPS[0], 0), (true, PUT_DOWN_CLIPS[1], 2)] {
            let end = posed(&s, &clip(&s, name), PUT_DOWN_SECS);
            let lie = posed(&s, &lying[i], 0.0);
            let root = put_down_root(dead);
            for b in ["hips", "head", "hand_r", "foot_l"] {
                let d = at(&s, &end, b).distance(at(&s, &lie, b) + root);
                assert!(d < 0.02, "{name} {b} ends {d} off the lying pose");
            }
            let start = posed(&s, &clip(&s, name), 0.0);
            let carried = posed(&s, &clip(&s, CARRIED), 0.0);
            let d = at(&s, &start, "head").distance(at(&s, &carried, "head"));
            assert!(d < 0.03, "{name} starts {d} from carried");
        }
        // The turn over the shoulder lands it close to the sprawl, so the last blend is small.
        let draped = draped_on(&s, reference(&s), 0.0);
        let heap = Key::sample(&s, &[in_heap(0.0), in_heap(1.0)], 0.0).1;
        let over = Quat::from_rotation_x(-DUMP_TURN.to_radians()) * hips_of(&draped).r;
        let left = over.angle_between(hips_of(&heap).r).to_degrees();
        assert!(left < 40.0, "{left} degrees left after the turn over");
        let end = posed(&s, &clip(&s, DUMPED), DUMP_SECS);
        assert!(at(&s, &end, "hips").distance(DUMPED_HIPS) < 0.02);
        // The carrier ends standing where it began, for each of its clips.
        for (name, secs) in [
            (LIFT_BODY_CLIPS[0], LIFT_BODY_SECS),
            (LIFT_BODY_CLIPS[1], LIFT_BODY_SECS),
            (LIFT_BODY_CLIPS[2], LIFT_BODY_SECS),
            (PUT_DOWN_BODY, PUT_DOWN_SECS),
            (DUMP_BODY, DUMP_SECS),
        ] {
            let m = posed(&s, &clip(&s, name), secs);
            for b in ["foot_l", "foot_r"] {
                let y = at(&s, &m, b).y;
                assert!(y < 0.12 && y > 0.04, "{name} {b} at {y}");
            }
        }
    }
}
