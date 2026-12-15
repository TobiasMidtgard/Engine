//! A snow day ([`crate::snow`] plays it): a snowball rolled up big, snow packed onto a
//! snowman, snowballs scooped, packed and thrown, a hit brushed off, and a ball lifted onto a
//! snowman's base.
//!
//! * The game's params:
//!   - `roll_snow` (0..1) eases [`ROLLING_SNOW`] (the whole body): bent to a snowball rolled
//!     ahead with both hands flat on its back, walking with it in short shuffling steps (the
//!     game moves the body at [`ROLL_SPEED`]). The game's `ball_r` ([`BALL_R`], m) is its
//!     radius; its middle is at [`ball_middle`], so the deeper the stoop the smaller the ball
//!     (the rolls for [`ROLL_RADII`] blend by it).
//!   - `pack_snow` (0..1) eases [`PACKING_SNOW`] (the whole body): squatting, bent or standing
//!     at a snowman whose near side is [`PACK_AHEAD`] ahead, patting snow onto it with one
//!     hand and the other (event `pat_snow`) and smoothing it out with both, at the game's
//!     `pack_h` ([`PACK_H`], m; the packs for [`PACK_HEIGHTS`] blend by it).
//! * Triggers:
//!   - `snowball` ([`SNOWBALL_SECS`]): stoop and scoop snow in both hands (event
//!     `snow_scooped` at [`SCOOPED_AT`]), rise packing it round, wind the right arm back and
//!     throw it overarm ahead (event `snowball_release` at [`SNOWBALL_RELEASE`]); the ball
//!     is in the hands between and flies on as [`snowball_at`] says (the game turns the
//!     thrower to face what it is thrown at).
//!   - `hit_by_snowball` ([`HIT_SNOWBALL_SECS`], the upper body): a flinch from a ball on
//!     the left shoulder ([`HIT_ON`]), then the right hand brushes the snow off it twice
//!     (event `brushed`).
//!   - `lift_ball` ([`LIFT_BALL_SECS`], the clip of the nearest of [`LIFT_RADII`] to
//!     `ball_r`): squat to a ball on the ground ahead and to the right ([`PICK_UP_TURN`]), the
//!     hands on its sides (event
//!     `ball_gripped`), lift it to the chest, turn left and set it on a snowman's base whose
//!     top is at [`LIFT_BALL_ONTO`] (event `ball_set`), press it down and stand back; the
//!     game moves its ball along [`lift_ball_at`].
//! * Character frame, a 1.8 m body (the game scales by height / 1.8, `ball_r` and `pack_h`
//!   with it).

use super::market::{REST_L, REST_R, UPPER, Waypoint, at, reach};
use super::town::ALL;
use super::*;
use crate::graph::Blend1dChild;

/// The game's params.
pub const ROLL_SNOW: &str = "roll_snow";
pub const PACK_SNOW: &str = "pack_snow";
pub const BALL_R: &str = "ball_r";
pub const PACK_H: &str = "pack_h";
/// Their eased layer weights.
pub const ROLLING_SNOW: &str = "rolling_snow";
pub const PACKING_SNOW: &str = "packing_snow";
pub const ROLL_CLIPS: [&str; 3] = ["roll_snow_small", "roll_snow_mid", "roll_snow_big"];
/// The balls the rolls are made for (radius, m).
pub const ROLL_RADII: [f32; 3] = [0.15, 0.3, 0.45];
pub const ROLL_SECS: f32 = 1.2;
/// How far each foot goes back under the body while it is down (m), and for how much of
/// the cycle it is down.
pub const ROLL_STRIDE: f32 = 0.3;
const STANCE: f32 = 0.6;
/// How fast the game moves a body rolling a ball so its feet do not slide (m/s).
pub const ROLL_SPEED: f32 = ROLL_STRIDE / (STANCE * ROLL_SECS);
pub const PACK_CLIPS: [&str; 3] = ["pack_snow_low", "pack_snow_mid", "pack_snow_high"];
/// The heights the packs are made for (m).
pub const PACK_HEIGHTS: [f32; 3] = [0.35, 0.75, 1.2];
pub const PACK_SECS: f32 = 1.6;
/// How far ahead the snowman's near side is at the hands (m).
pub const PACK_AHEAD: f32 = 0.42;
pub const SNOWBALL_CLIP: &str = "snowball_throw";
pub const SNOWBALL_SECS: f32 = 2.4;
pub const SCOOPED_AT: f32 = 0.7;
pub const SNOWBALL_RELEASE: f32 = 1.75;
/// The snowball's radius (m).
pub const SNOWBALL_RADIUS: f32 = 0.04;
/// Where the snowball leaves the hand (its middle, m).
pub const RELEASE_FROM: Vec3 = Vec3::new(0.17, 1.61, -0.53);
/// Its speed along the ground (m/s), and the height it is aimed at (a chest, m).
pub const SNOWBALL_SPEED: f32 = 12.0;
pub const SNOWBALL_HITS_AT: f32 = 1.35;
pub const HIT_SNOWBALL_CLIP: &str = "hit_by_snowball";
pub const HIT_SNOWBALL_SECS: f32 = 1.8;
/// Where the ball hits: the top of the left shoulder (m).
pub const HIT_ON: Vec3 = Vec3::new(-0.17, 1.47, -0.03);
pub const LIFT_BALL_CLIPS: [&str; 3] = ["lift_ball_small", "lift_ball_mid", "lift_ball_big"];
/// The balls the lifts are made for (radius, m).
pub const LIFT_RADII: [f32; 3] = [0.15, 0.22, 0.3];
pub const LIFT_BALL_SECS: f32 = 3.2;
pub const BALL_GRIPPED_AT: f32 = 0.8;
pub const BALL_SET_AT: f32 = 2.1;
/// The top of the snowman's base a lifted ball is set on (m): ahead and to the left.
pub const LIFT_BALL_ONTO: Vec3 = Vec3::new(-0.4, 0.8, -0.4);
/// Which way the ball to be lifted lies (degrees left of ahead: it is ahead and to the right).
pub const PICK_UP_TURN: f32 = -35.0;

/// The middle of a ball of radius `r` being rolled ahead (m).
pub fn ball_middle(r: f32) -> Vec3 {
    Vec3::new(0.0, r, -(0.25 + r))
}

/// `v` with its part along `u` taken out, normalized.
fn across(v: Vec3, u: Vec3) -> Vec3 {
    (v - u * v.dot(u)).normalize()
}

/// An open hand, its palm's middle at `p`.
fn open(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    (t, p - f * 0.075, f, across(palm, f))
}

/// A hand flat on a surface at `c` whose outside faces `n`, the fingers toward `up`, lifted
/// `off` clear of it.
fn flat_on(t: f32, c: Vec3, n: Vec3, up: Vec3, off: f32) -> Waypoint {
    let n = n.normalize();
    open(t, c + n * (0.025 + off), across(up, n), -n)
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let mut v: Vec<AnimationClip> = ROLL_CLIPS
        .iter()
        .zip(ROLL_RADII)
        .map(|(&name, r)| rolling(s, name, r))
        .collect();
    v.extend(
        PACK_CLIPS
            .iter()
            .enumerate()
            .map(|(i, &name)| packing(s, name, i)),
    );
    v.extend(
        LIFT_BALL_CLIPS
            .iter()
            .zip(LIFT_RADII)
            .map(|(&name, r)| lift_ball(s, name, r)),
    );
    v.push(snowball(s));
    v.push(hit(s));
    v
}

/// The clips of `names` blended by `param` at `ats`.
fn blended(param: &str, names: &[&str; 3], ats: [f32; 3]) -> NodeDef {
    NodeDef::Blend1d {
        param: param.into(),
        children: names
            .iter()
            .zip(ats)
            .map(|(c, at)| Blend1dChild {
                at,
                node: NodeDef::clip(c),
            })
            .collect(),
        sync: false,
        match_speed: false,
    }
}

fn whole(base: NodeDef, overlay: NodeDef, weight: &str) -> NodeDef {
    NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(overlay),
        mask: BoneMaskDef {
            bones: vec!["hips".into()],
            include_children: true,
        },
        weight: Weight::param(weight),
        additive: false,
    }
}

pub(super) fn layers(base: NodeDef) -> NodeDef {
    let base = whole(base, blended(BALL_R, &ROLL_CLIPS, ROLL_RADII), ROLLING_SNOW);
    whole(
        base,
        blended(PACK_H, &PACK_CLIPS, PACK_HEIGHTS),
        PACKING_SNOW,
    )
}

/// Where a foot is `q` (0..1) into its step while rolling: down from the front of its stride
/// back to its end, then lifted and carried forward.
fn rolling_foot(q: f32, x: f32) -> Vec3 {
    let half = ROLL_STRIDE * 0.5;
    if q < STANCE {
        Vec3::new(x, 0.08, -half + ROLL_STRIDE * (q / STANCE) + 0.02)
    } else {
        let s = (q - STANCE) / (1.0 - STANCE);
        Vec3::new(
            x,
            0.08 + 0.07 * (std::f32::consts::PI * s).sin(),
            half - ROLL_STRIDE * smooth01(s) + 0.02,
        )
    }
}

/// Rolling a ball of radius `r` (looping): bent to it, both hands flat on its back, shuffling
/// after it, the right foot down at the start and the left half way.
fn rolling(s: &Skeleton, name: &str, r: f32) -> AnimationClip {
    let u = ((r - ROLL_RADII[0]) / (ROLL_RADII[2] - ROLL_RADII[0])).clamp(0.0, 1.0);
    let tau = std::f32::consts::TAU;
    let width = 0.16 - 0.02 * u;
    let keys: Vec<Key> = (0..=16)
        .map(|i| {
            let ph = i as f32 / 16.0;
            Key {
                at: ph,
                hips: Vec3::new(
                    0.012 * (tau * ph).sin(),
                    0.52 + 0.32 * u - 0.015 * (2.0 * tau * ph).cos(),
                    0.13 - 0.08 * u,
                ),
                pitch: -58.0 + 16.0 * u,
                roll: 2.5 * (tau * ph).sin(),
                spine: [
                    -10.0 + 2.0 * u,
                    -8.0 + 2.0 * u,
                    18.0 - 8.0 * u,
                    12.0 - 6.0 * u,
                ],
                leg: [[70.0 - 40.0 * u, 8.0, 100.0 - 60.0 * u, 0.0]; 2],
                plant: [
                    None,
                    None,
                    Some(rolling_foot((ph + 0.5).rem_euclid(1.0), -width)),
                    Some(rolling_foot(ph, width)),
                ],
                knee: [Vec3::new(-0.35, 0.0, -1.0), Vec3::new(0.35, 0.0, -1.0)],
                effort: 0.45 + 0.1 * u,
                ..Key::STAND
            }
        })
        .collect();
    let middle = ball_middle(r);
    let hand = |t: f32, side: f32, push: f32| {
        let n = Vec3::new(side * (0.3 + 0.6 * (0.45 - r)), 0.42, 0.85).normalize();
        flat_on(
            t,
            middle + n * r,
            n,
            Vec3::new(0.0, 1.0, -0.4),
            -0.005 * push,
        )
    };
    // A little shove as each foot comes down.
    let path = |side: f32| -> Vec<Waypoint> {
        vec![
            hand(0.0, side, 1.0),
            hand(ROLL_SECS * 0.25, side, 0.0),
            hand(ROLL_SECS * 0.5, side, 1.0),
            hand(ROLL_SECS * 0.75, side, 0.0),
            hand(ROLL_SECS, side, 1.0),
        ]
    };
    reach(
        s,
        name,
        ROLL_SECS,
        true,
        keys,
        [Some(path(-1.0)), Some(path(1.0))],
        [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.7, -0.6, 0.3)],
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
    .with_event(0.0, "footstep", Some("foot_r"))
    .with_event(0.5, "footstep", Some("foot_l"))
}

/// The body packing snow at the `i`th of [`PACK_HEIGHTS`]: squatting, bent, standing.
fn pack_body(i: usize, at: f32, lean: f32) -> Key {
    let feet = |w: f32, z: f32| {
        [
            None,
            None,
            Some(Vec3::new(-w, 0.08, z)),
            Some(Vec3::new(w, 0.08, z)),
        ]
    };
    match i {
        0 => Key {
            at,
            hips: Vec3::new(0.0, 0.48 - 0.02 * lean, 0.1),
            pitch: -36.0 - 6.0 * lean,
            spine: [-8.0, -6.0, 10.0, 0.0],
            leg: [[88.0, 12.0, 112.0, 0.0]; 2],
            plant: feet(0.17, 0.0),
            knee: [Vec3::new(-0.4, 0.0, -1.0), Vec3::new(0.4, 0.0, -1.0)],
            effort: 0.35,
            ..Key::STAND
        },
        1 => Key {
            at,
            hips: Vec3::new(0.0, 0.85 - 0.02 * lean, 0.08),
            pitch: -35.0 - 5.0 * lean,
            spine: [-8.0, -6.0, 10.0, -2.0],
            leg: [[40.0, 6.0, 40.0, 0.0]; 2],
            plant: feet(0.15, 0.0),
            knee: [Vec3::new(-0.2, 0.0, -1.0), Vec3::new(0.2, 0.0, -1.0)],
            effort: 0.3,
            ..Key::STAND
        },
        _ => Key {
            at,
            hips: Vec3::new(0.0, HIPS_HEIGHT - 0.01, 0.02),
            pitch: -3.0 - 3.0 * lean,
            spine: [-2.0, -2.0, 2.0, 4.0],
            plant: feet(0.13, 0.0),
            effort: 0.25,
            ..Key::STAND
        },
    }
}

/// The snowman's near side at `x` across at the height packed (curving away to the sides),
/// and which way it faces.
fn snowman_side(x: f32, h: f32) -> (Vec3, Vec3) {
    let c = Vec3::new(x, h, -(PACK_AHEAD + 1.3 * x * x));
    (c, Vec3::new(2.6 * x, 0.0, 1.0).normalize())
}

/// Packing snow (looping): a pat with the right hand and one with the left, then both hands
/// smoothing it out to the sides.
fn packing(s: &Skeleton, name: &str, i: usize) -> AnimationClip {
    let h = PACK_HEIGHTS[i];
    // Low down the fingers point more ahead than up.
    let up = Vec3::new(0.0, 1.0, -0.2 - 0.5 * (1.0 - i as f32 * 0.5));
    let hand = |t: f32, x: f32, off: f32| {
        let (c, n) = snowman_side(x, h);
        flat_on(t, c, n, up, off)
    };
    let pats = [0.3, 0.7];
    let right = vec![
        hand(0.0, 0.11, 0.09),
        hand(pats[0], 0.1, 0.0),
        hand(0.5, 0.12, 0.08),
        hand(0.9, 0.05, 0.0),
        hand(1.3, 0.21, 0.0),
        hand(PACK_SECS, 0.11, 0.09),
    ];
    let left = vec![
        hand(0.0, -0.12, 0.05),
        hand(0.45, -0.11, 0.09),
        hand(pats[1], -0.1, 0.0),
        hand(0.9, -0.05, 0.0),
        hand(1.3, -0.21, 0.0),
        hand(PACK_SECS, -0.12, 0.05),
    ];
    let k = |t: f32| t / PACK_SECS;
    reach(
        s,
        name,
        PACK_SECS,
        true,
        vec![
            pack_body(i, 0.0, 0.0),
            pack_body(i, k(pats[0]), 1.0),
            pack_body(i, k(0.5), 0.2),
            pack_body(i, k(pats[1]), 1.0),
            pack_body(i, k(1.1), 0.6),
            pack_body(i, 1.0, 0.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.8, -0.6, 0.2), Vec3::new(0.8, -0.6, 0.2)],
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
    .with_event(k(pats[0]), "pat_snow", Some("hand_r"))
    .with_event(k(pats[1]), "pat_snow", Some("hand_l"))
}

/// Feet for the snowball: square while stooping, the left foot ahead for the throw.
fn throw_feet(ahead: f32) -> [Option<Vec3>; 4] {
    [
        None,
        None,
        Some(Vec3::new(-0.15, 0.08, -0.02 - 0.28 * ahead)),
        Some(Vec3::new(0.16, 0.08, 0.0 + 0.12 * ahead)),
    ]
}

/// Where the snowball is packed, between the hands before the chest (m).
const PACKED_AT: Vec3 = Vec3::new(0.0, 1.12, -0.3);

/// Scooping, packing and throwing a snowball.
fn snowball(s: &Skeleton) -> AnimationClip {
    let secs = SNOWBALL_SECS;
    let k = |t: f32| t / secs;
    let stoop = |at: f32| Key {
        at,
        hips: Vec3::new(0.0, 0.72, 0.1),
        pitch: -46.0,
        spine: [-10.0, -8.0, 10.0, 2.0],
        leg: [[70.0, 8.0, 85.0, 0.0]; 2],
        plant: throw_feet(0.0),
        knee: [Vec3::new(-0.4, 0.0, -1.0), Vec3::new(0.4, 0.0, -1.0)],
        effort: 0.4,
        ..Key::STAND
    };
    let up = |at: f32, ahead: f32, yaw: f32, pitch: f32, effort: f32| Key {
        at,
        hips: Vec3::new(
            0.0,
            HIPS_HEIGHT - 0.04,
            0.02 - 0.08 * (pitch / -16.0).max(0.0),
        ),
        pitch,
        yaw,
        roll: yaw * -0.12,
        spine: [pitch * 0.3, pitch * 0.3, 2.0, 2.0],
        plant: throw_feet(ahead),
        knee: [Vec3::new(-0.2, 0.0, -1.0), Vec3::new(0.2, 0.0, -1.0)],
        effort,
        ..Key::STAND
    };
    let keys = vec![
        Key {
            plant: throw_feet(0.0),
            ..Key::STAND
        },
        stoop(k(0.45)),
        stoop(k(SCOOPED_AT)),
        up(k(1.2), 0.0, 0.0, -6.0, 0.25),
        up(k(1.55), 1.0, -32.0, 5.0, 0.5),
        up(k(SNOWBALL_RELEASE), 1.0, 16.0, -14.0, 0.9),
        up(k(2.0), 1.0, 24.0, -16.0, 0.4),
        Key {
            at: 1.0,
            plant: throw_feet(1.0),
            ..Key::STAND
        },
    ];
    let b = PACKED_AT;
    let right = vec![
        at(0.0, REST_R),
        open(
            0.45,
            Vec3::new(0.07, 0.07, -0.46),
            Vec3::new(-0.1, -0.3, -1.0),
            Vec3::new(-0.3, -1.0, 0.0),
        ),
        // Scooped up, cupped.
        open(
            SCOOPED_AT,
            Vec3::new(0.05, 0.2, -0.4),
            Vec3::new(-0.3, 0.2, -1.0),
            Vec3::new(-0.6, 0.8, 0.0),
        ),
        // Packed round between the palms, rolled over once.
        open(
            0.95,
            b + Vec3::new(0.055, 0.0, 0.0),
            Vec3::new(0.0, 0.3, -1.0),
            Vec3::NEG_X,
        ),
        open(
            1.08,
            b + Vec3::new(0.0, 0.055, 0.0),
            Vec3::new(0.0, 0.0, -1.0),
            Vec3::NEG_Y,
        ),
        open(
            1.2,
            b + Vec3::new(0.055, 0.0, 0.0),
            Vec3::new(0.0, 0.3, -1.0),
            Vec3::NEG_X,
        ),
        // Wound back behind the head, then over and through.
        open(
            1.55,
            Vec3::new(0.33, 1.74, 0.2),
            Vec3::new(0.1, 0.7, 0.7),
            Vec3::new(0.0, 0.7, -0.7),
        ),
        open(
            SNOWBALL_RELEASE,
            Vec3::new(0.17, 1.66, -0.5),
            Vec3::new(0.0, 0.6, -0.8),
            Vec3::new(0.0, -0.8, -0.6),
        ),
        open(
            2.0,
            Vec3::new(-0.08, 1.02, -0.46),
            Vec3::new(-0.2, -0.7, -0.7),
            Vec3::new(-0.6, 0.0, 0.8),
        ),
        at(secs, REST_R),
    ];
    let left = vec![
        at(0.0, REST_L),
        open(
            0.45,
            Vec3::new(-0.07, 0.07, -0.46),
            Vec3::new(0.1, -0.3, -1.0),
            Vec3::new(0.3, -1.0, 0.0),
        ),
        open(
            SCOOPED_AT,
            Vec3::new(-0.05, 0.2, -0.4),
            Vec3::new(0.3, 0.2, -1.0),
            Vec3::new(0.6, 0.8, 0.0),
        ),
        open(
            0.95,
            b + Vec3::new(-0.055, 0.0, 0.0),
            Vec3::new(0.0, 0.3, -1.0),
            Vec3::X,
        ),
        open(
            1.08,
            b + Vec3::new(0.0, -0.055, 0.0),
            Vec3::new(0.0, 0.0, -1.0),
            Vec3::Y,
        ),
        open(
            1.2,
            b + Vec3::new(-0.055, 0.0, 0.0),
            Vec3::new(0.0, 0.3, -1.0),
            Vec3::X,
        ),
        // Pointed at the target while the right winds back, pulled in as it throws.
        open(
            1.55,
            Vec3::new(-0.12, 1.5, -0.56),
            Vec3::new(0.1, 0.05, -1.0),
            Vec3::new(0.4, -1.0, 0.0),
        ),
        open(
            SNOWBALL_RELEASE,
            Vec3::new(-0.2, 1.16, -0.18),
            Vec3::new(0.3, -0.3, -0.9),
            Vec3::X,
        ),
        open(
            2.0,
            Vec3::new(-0.22, 1.0, -0.1),
            Vec3::new(0.1, -0.8, -0.5),
            Vec3::X,
        ),
        at(secs, REST_L),
    ];
    reach(
        s,
        SNOWBALL_CLIP,
        secs,
        false,
        keys,
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.8, -0.4, 0.3)],
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("effort", 25, move |ph| {
        let t = ph * secs;
        0.3 + 0.6 * (1.0 - ((t - SNOWBALL_RELEASE) / 0.25).powi(2)).max(0.0)
    })
    .with_event(k(SCOOPED_AT), "snow_scooped", Some("hand_r"))
    .with_event(k(SNOWBALL_RELEASE), "snowball_release", Some("hand_r"))
}

/// How long a snowball thrown at `to` (the thrower's frame) takes to get there (s), going
/// [`SNOWBALL_SPEED`] along the ground.
pub fn snowball_flight_secs(to: Vec3) -> f32 {
    (to - RELEASE_FROM).with_y(0.0).length().max(0.5) / SNOWBALL_SPEED
}

/// Where a snowball thrown at `to` (the thrower's frame: the game turns the thrower to face
/// it; a chest [`SNOWBALL_HITS_AT`] high, say) is `t` s after it left the hand (its middle,
/// m), falling under gravity to get there; None before it is thrown and once it is there.
pub fn snowball_at(t: f32, to: Vec3) -> Option<Vec3> {
    let secs = snowball_flight_secs(to);
    if !(0.0..=secs).contains(&t) {
        return None;
    }
    let g = 9.81;
    let rise = (to.y - RELEASE_FROM.y + 0.5 * g * secs * secs) / secs;
    let flat = RELEASE_FROM.lerp(to, t / secs);
    Some(Vec3::new(
        flat.x,
        RELEASE_FROM.y + rise * t - 0.5 * g * t * t,
        flat.z,
    ))
}

/// Hit on the left shoulder by a snowball: a flinch, a look at it, the snow brushed off it
/// twice with the right hand and a shake of that hand.
fn hit(s: &Skeleton) -> AnimationClip {
    let secs = HIT_SNOWBALL_SECS;
    let k = |t: f32| t / secs;
    let bend = |at: f32, spine: [f32; 4]| Key {
        at,
        spine,
        ..Key::STAND
    };
    let shoulder = HIT_ON;
    let brush = |t: f32, out: f32| {
        open(
            t,
            shoulder + Vec3::new(-0.11 * out, 0.035 - 0.07 * out, 0.0),
            Vec3::new(-1.0, -0.3 - 0.5 * out, -0.1),
            Vec3::new(0.2, -1.0, 0.1),
        )
    };
    let right = vec![
        at(0.0, REST_R),
        // Up before the face at the hit.
        open(
            0.14,
            Vec3::new(0.08, 1.5, -0.24),
            Vec3::new(-0.2, 1.0, -0.2),
            Vec3::new(-0.3, 0.0, -1.0),
        ),
        brush(0.5, 0.0),
        brush(0.7, 1.0),
        brush(0.85, 0.0),
        brush(1.02, 1.0),
        // A shake of the cold hand.
        open(
            1.2,
            Vec3::new(0.12, 1.15, -0.32),
            Vec3::new(0.2, -0.8, -0.5),
            Vec3::new(-1.0, 0.0, 0.0),
        ),
        open(
            1.3,
            Vec3::new(0.16, 1.12, -0.3),
            Vec3::new(0.5, -0.8, -0.2),
            Vec3::new(-1.0, 0.0, 0.0),
        ),
        at(secs, REST_R),
    ];
    let left = vec![
        at(0.0, REST_L),
        open(
            0.14,
            Vec3::new(-0.1, 1.46, -0.25),
            Vec3::new(0.2, 1.0, -0.2),
            Vec3::new(0.3, 0.0, -1.0),
        ),
        // Out of the way, a little forward and down.
        open(
            0.5,
            Vec3::new(-0.24, 0.98, -0.12),
            Vec3::new(0.1, -0.8, -0.5),
            Vec3::X,
        ),
        open(
            1.1,
            Vec3::new(-0.24, 0.98, -0.12),
            Vec3::new(0.1, -0.8, -0.5),
            Vec3::X,
        ),
        at(secs, REST_L),
    ];
    reach(
        s,
        HIT_SNOWBALL_CLIP,
        secs,
        false,
        vec![
            bend(0.0, Key::STAND.spine),
            // Ducked, the head down and away.
            bend(k(0.12), [4.0, 4.0, -12.0, -14.0]),
            bend(k(0.5), [-2.0, -4.0, -8.0, -18.0]),
            bend(k(1.0), [-2.0, -4.0, -6.0, -16.0]),
            bend(k(1.3), [-2.0, -2.0, 0.0, -4.0]),
            bend(1.0, Key::STAND.spine),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.3, -0.8, 0.5)],
        &UPPER,
    )
    .with_curve("effort", 2, |_| 0.35)
    .with_event(k(1.02), "brushed", Some("hand_r"))
}

/// The lifted ball's way: (s, its middle, how far the body has turned left, degrees).
fn lift_path(r: f32) -> [(f32, Vec3, f32); 6] {
    // On the ground ahead and to the right, clear of the base on the left.
    let a = PICK_UP_TURN.to_radians();
    let ground = Vec3::new(-a.sin(), 0.0, -a.cos()) * (0.3 + r) + Vec3::Y * r;
    let chest = Vec3::new(-0.04, 1.02, -(0.3 + 0.6 * r));
    let on = LIFT_BALL_ONTO + Vec3::Y * (r * 0.92);
    [
        (0.0, ground, PICK_UP_TURN),
        (BALL_GRIPPED_AT, ground, PICK_UP_TURN),
        (1.45, chest, 5.0),
        (BALL_SET_AT - 0.1, on + Vec3::Y * 0.03, 45.0),
        (BALL_SET_AT, on, 45.0),
        (LIFT_BALL_SECS, on, 45.0),
    ]
}

/// Where a lifted ball of radius `r` is `t` s into a `lift_ball` (its middle, m): on the
/// ground ahead until the hands have it, then in them to the base's top.
pub fn lift_ball_at(t: f32, r: f32) -> Vec3 {
    let p = lift_path(r);
    let i = p
        .iter()
        .rposition(|k| k.0 <= t)
        .unwrap_or(0)
        .min(p.len() - 2);
    let (a, b) = (p[i], p[i + 1]);
    a.1.lerp(b.1, smooth01(((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)))
}

/// Squatting to a ball on the ground, lifting it to the chest, turning left and setting it on
/// a snowman's base; pressed down, then hands off and stand.
fn lift_ball(s: &Skeleton, name: &str, r: f32) -> AnimationClip {
    let secs = LIFT_BALL_SECS;
    let k = |t: f32| t / secs;
    let path = lift_path(r);
    let feet = [
        None,
        None,
        Some(Vec3::new(-0.17, 0.08, 0.02)),
        Some(Vec3::new(0.17, 0.08, 0.02)),
    ];
    let squat = |at: f32| Key {
        at,
        yaw: PICK_UP_TURN * 0.85,
        hips: Vec3::new(0.0, 0.45 + 0.35 * (r - 0.15), 0.12),
        pitch: -50.0 + 70.0 * (r - 0.15),
        spine: [-8.0, -6.0, 8.0, -4.0],
        leg: [[90.0, 12.0, 112.0, 0.0]; 2],
        plant: feet,
        knee: [Vec3::new(-0.45, 0.0, -1.0), Vec3::new(0.45, 0.0, -1.0)],
        effort: 0.55,
        ..Key::STAND
    };
    let stood = |at: f32, yaw: f32, effort: f32| Key {
        at,
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.04, 0.04),
        pitch: -10.0 - 14.0 * (yaw / 45.0),
        yaw,
        spine: [-6.0, -4.0, 2.0, -6.0],
        plant: feet,
        knee: [Vec3::new(-0.2, 0.0, -1.0), Vec3::new(0.2, 0.0, -1.0)],
        effort,
        ..Key::STAND
    };
    // The hands on the ball's sides (across the body as it has turned), a little below its
    // middle, `off` clear of it.
    let hand = |t: f32, side: f32, off: f32| {
        let i = path
            .iter()
            .rposition(|p| p.0 <= t)
            .unwrap_or(0)
            .min(path.len() - 1);
        let (c, turn) = (lift_ball_at(t, r), path[i].2);
        let a = turn.to_radians();
        let across_body = Vec3::new(a.cos(), 0.0, -a.sin());
        let n = (across_body * side + Vec3::new(0.0, -0.1, 0.25)).normalize();
        let ahead = Vec3::new(-a.sin(), 0.0, -a.cos());
        flat_on(t, c + n * r, n, ahead + Vec3::new(0.0, 0.3, 0.0), off)
    };
    let side_path = |side: f32| -> Vec<Waypoint> {
        let rest = if side > 0.0 { REST_R } else { REST_L };
        vec![
            at(0.0, rest),
            hand(0.5, side, 0.06),
            hand(BALL_GRIPPED_AT, side, 0.0),
            hand(1.45, side, 0.0),
            hand(BALL_SET_AT - 0.1, side, 0.0),
            hand(BALL_SET_AT, side, 0.0),
            hand(2.45, side, 0.0),
            hand(2.7, side, 0.08),
            at(secs, rest),
        ]
    };
    reach(
        s,
        name,
        secs,
        false,
        vec![
            Key {
                plant: feet,
                ..Key::STAND
            },
            squat(k(0.5)),
            squat(k(BALL_GRIPPED_AT)),
            stood(k(1.45), 5.0, 0.6),
            stood(k(BALL_SET_AT), 45.0, 0.5),
            stood(k(2.45), 45.0, 0.4),
            stood(k(2.75), 32.0, 0.2),
            Key {
                at: 1.0,
                plant: feet,
                ..Key::STAND
            },
        ],
        [Some(side_path(-1.0)), Some(side_path(1.0))],
        [Vec3::new(-0.8, -0.5, 0.2), Vec3::new(0.8, -0.5, 0.2)],
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
    .with_event(k(BALL_GRIPPED_AT), "ball_gripped", Some("hand_r"))
    .with_event(k(BALL_SET_AT), "ball_set", Some("hand_r"))
}

#[cfg(test)]
mod tests {
    use super::super::super::weapons::GRIP;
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

    fn palm(p: &[Xf], s: &Skeleton, bone: &str) -> Vec3 {
        let h = p[s.bone(bone)];
        h.t + h.r * (GRIP * (0.075 / 0.085))
    }

    #[test]
    fn hands_on_the_ball_the_snowman_and_the_snowball_away() {
        let s = super::super::skeleton();
        // Rolling: both hands on the ball's back at every size.
        for (&name, r) in ROLL_CLIPS.iter().zip(ROLL_RADII) {
            let c = clip(&s, name);
            for t in [0.0, 0.3, 0.6, 0.9] {
                let p = posed(&s, &c, t);
                for bone in ["hand_l", "hand_r"] {
                    let d = palm(&p, &s, bone).distance(ball_middle(r));
                    assert!((d - r - 0.025).abs() < 0.06, "{name} {bone} {d} at {t}");
                }
            }
        }
        // Packing: the pats land on the snowman's side.
        for (i, &name) in PACK_CLIPS.iter().enumerate() {
            let p = posed(&s, &clip(&s, name), 0.3);
            let (c, _) = snowman_side(0.1, PACK_HEIGHTS[i]);
            let d = palm(&p, &s, "hand_r").distance(c);
            assert!(d < 0.05, "{name}: the pat {d} off");
        }
        // The throw lets go where the flight starts, and the flight gets there.
        let p = posed(&s, &clip(&s, SNOWBALL_CLIP), SNOWBALL_RELEASE);
        let d = palm(&p, &s, "hand_r").distance(RELEASE_FROM);
        assert!(d < 0.07, "the snowball leaves {d} from the palm");
        let to = Vec3::new(0.0, SNOWBALL_HITS_AT, -5.0);
        let end = snowball_at(snowball_flight_secs(to), to).unwrap();
        assert!(end.distance(to) < 0.01);
        assert!(snowball_at(0.0, to).unwrap().distance(RELEASE_FROM) < 1e-4);
        assert!(snowball_at(0.15, to).unwrap().y > RELEASE_FROM.y - 0.1);
        // Lifting: the hands on the ball's sides while it is lifted and set.
        for (&name, r) in LIFT_BALL_CLIPS.iter().zip(LIFT_RADII) {
            let c = clip(&s, name);
            for t in [BALL_GRIPPED_AT, 1.45, BALL_SET_AT] {
                let p = posed(&s, &c, t);
                let ball = lift_ball_at(t, r);
                for bone in ["hand_l", "hand_r"] {
                    let d = palm(&p, &s, bone).distance(ball);
                    assert!((d - r - 0.025).abs() < 0.07, "{name} {bone} {d} at {t}");
                }
            }
        }
        // The brushing hand on the shoulder.
        let p = posed(&s, &clip(&s, HIT_SNOWBALL_CLIP), 0.5);
        let d = palm(&p, &s, "hand_r").distance(HIT_ON + Vec3::Y * 0.035);
        assert!(d < 0.06, "the brush {d} off the shoulder");
    }
}
