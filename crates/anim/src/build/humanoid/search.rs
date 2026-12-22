//! Searching after a noise ([`crate::search`] plays it): a guard who heard something stops to
//! listen, looks all round, peeks round a corner, gets down to look under a cot, prods the
//! hay, and gives it up.
//!
//! * The game's param `search` (0..1) eases [`SEARCHING`]: the trunk and head only, over
//!   whatever the legs and arms do (a weapon, a torch): hunched a little forward, the head
//!   low and sweeping slowly from side to side.
//! * Triggers (overlays, standing where it is):
//!   - `listen` ([`LISTEN_SECS`]): stock still, the head turned and cocked, the left hand
//!     cupped behind the left ear; event `listened` at [`LISTENED_AT`].
//!   - `look_round` ([`LOOK_ROUND_SECS`]): the feet planted, the trunk and head wound round
//!     far to the left, held, swept round far to the right, held, and back; the arms stay
//!     what the graph has them doing. Events `looked_left`, `looked_right`.
//!   - `peek_left` / `peek_right` ([`PEEK_SECS`]): standing with a wall's end at the
//!     shoulder ([`PEEK_CORNER`], mirrored for the left), the near hand flat on the wall,
//!     a step out and a lean round the end, the head level, held, and back; event `peeked` at
//!     [`PEEKED_AT`] (the game looks from the head then).
//!   - `check_under` ([`CHECK_UNDER_SECS`]): down on the knees before a cot or table whose
//!     edge is [`UNDER_AHEAD`] ahead, the hands on the floor, the head down low and tipped to
//!     look under it; event `looked_under` at [`LOOKED_UNDER_AT`]; and up.
//!   - `prod` ([`PROD_SECS`]): a step in with the left foot and two thrusts of the right fist
//!     (whatever it holds) down into the hay or the bushes at [`PROD_AT`]; events `prod`
//!     at [`PRODS`].
//!   - `give_up_search` ([`GIVE_UP_SECS`]): a shrug with the palms up, a shake of the head,
//!     a wave of the right hand: nothing there.
//! * While a torch is carried ([`crate::delve`]'s `carrying_torch`), the clips that use the
//!   left hand play their `_torch` versions, which leave the left arm to the torch.
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::market::{REST_L, REST_R, Waypoint, at, reach};
use super::town::ALL;
use super::*;

/// The game's param, and its layer's weight (this module's, eased toward it).
pub const SEARCH: &str = "search";
pub const SEARCHING: &str = "searching";
pub const SEARCH_CLIP: &str = "search_wary";
pub const SEARCH_SECS: f32 = 4.8;

pub const LISTEN_CLIP: &str = "listen";
pub const LISTEN_SECS: f32 = 2.6;
pub const LISTENED_AT: f32 = 1.3;
pub const LOOK_ROUND_CLIP: &str = "look_round";
pub const LOOK_ROUND_SECS: f32 = 4.2;
pub const LOOKED_LEFT_AT: f32 = 1.2;
pub const LOOKED_RIGHT_AT: f32 = 2.7;
pub const PEEK_LEFT_CLIP: &str = "peek_left";
pub const PEEK_RIGHT_CLIP: &str = "peek_right";
pub const PEEK_SECS: f32 = 3.2;
pub const PEEKED_AT: f32 = 1.3;
pub const CHECK_UNDER_CLIP: &str = "check_under";
pub const CHECK_UNDER_SECS: f32 = 4.6;
pub const LOOKED_UNDER_AT: f32 = 2.3;
pub const PROD_CLIP: &str = "prod";
pub const PROD_SECS: f32 = 3.0;
pub const PRODS: [f32; 2] = [1.0, 1.9];
pub const GIVE_UP_CLIP: &str = "give_up_search";
pub const GIVE_UP_SECS: f32 = 2.8;

/// The clips that use the left hand have a version that leaves it to a carried torch, named
/// with this after.
pub const TORCH_SUFFIX: &str = "_torch";
/// The overlays by trigger, and whether each has a `_torch` version.
pub const SEARCH_TRIGGERS: [(&str, &str, bool); 7] = [
    ("listen", LISTEN_CLIP, true),
    ("look_round", LOOK_ROUND_CLIP, false),
    ("peek_left", PEEK_LEFT_CLIP, true),
    ("peek_right", PEEK_RIGHT_CLIP, false),
    ("check_under", CHECK_UNDER_CLIP, true),
    ("prod", PROD_CLIP, false),
    ("give_up_search", GIVE_UP_CLIP, true),
];

/// The wall's end at a `peek_right` (character frame: the wall runs back from it along the
/// right side, its face toward the peeker; mirror x for `peek_left`).
pub const PEEK_CORNER: Vec3 = Vec3::new(0.3, 0.0, -0.22);
/// How far ahead of the root the edge of the cot or table is at a `check_under` (m).
pub const UNDER_AHEAD: f32 = 0.85;
/// Where the right fist drives at a `prod` (character frame).
pub const PROD_AT: Vec3 = Vec3::new(0.14, 0.45, -0.9);

/// The trunk and head without the arms, and everything but the left arm.
const TRUNK_AND_LEGS: [&str; 13] = [
    "hips",
    "spine",
    "chest",
    "neck",
    "head",
    "upper_leg_l",
    "upper_leg_r",
    "lower_leg_l",
    "lower_leg_r",
    "foot_l",
    "foot_r",
    "toe_l",
    "toe_r",
];
pub(super) const BUT_LEFT_ARM: [&str; 17] = [
    "hips",
    "spine",
    "chest",
    "neck",
    "head",
    "clavicle_r",
    "upper_arm_r",
    "lower_arm_r",
    "hand_r",
    "upper_leg_l",
    "upper_leg_r",
    "lower_leg_l",
    "lower_leg_r",
    "foot_l",
    "foot_r",
    "toe_l",
    "toe_r",
];
const BUT_ARMS: [&str; 13] = TRUNK_AND_LEGS;

pub(super) fn stand(at: f32) -> Key {
    Key { at, ..Key::STAND }
}

/// Both feet where they stand (planted).
pub(super) const FEET: [Option<Vec3>; 4] = [
    None,
    None,
    Some(Vec3::new(-0.1, 0.08, 0.0)),
    Some(Vec3::new(0.1, 0.08, 0.0)),
];

pub(super) fn across(v: Vec3, u: Vec3) -> Vec3 {
    (v - u * v.dot(u)).normalize()
}

/// An open hand: the wrist at `p`, the fingers toward `fingers`, the palm toward `palm`
/// (made square to them).
pub(super) fn open(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    (t, p, f, across(palm, f))
}

pub(super) fn mirror(w: Waypoint) -> Waypoint {
    let m = |v: Vec3| Vec3::new(-v.x, v.y, v.z);
    (w.0, m(w.1), m(w.2), m(w.3))
}

fn mirror_key(k: Key) -> Key {
    let mut m = k;
    m.hips.x = -k.hips.x;
    m.yaw = -k.yaw;
    m.roll = -k.roll;
    m.turn = k.turn.map(|a| -a);
    m.tilt = k.tilt.map(|a| -a);
    m.arm = [k.arm[1], k.arm[0]];
    m.leg = [k.leg[1], k.leg[0]];
    let mp = |p: Option<Vec3>| p.map(|v| Vec3::new(-v.x, v.y, v.z));
    m.plant = [
        mp(k.plant[1]),
        mp(k.plant[0]),
        mp(k.plant[3]),
        mp(k.plant[2]),
    ];
    let mv = |v: Vec3| Vec3::new(-v.x, v.y, v.z);
    m.knee = [mv(k.knee[1]), mv(k.knee[0])];
    m.elbow = [mv(k.elbow[1]), mv(k.elbow[0])];
    m
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let mut out = vec![wary(s), look_round(s), peek(s, false, false), prod(s)];
    for torch in [false, true] {
        out.push(listen(s, torch));
        out.push(peek(s, true, torch));
        out.push(check_under(s, torch));
        out.push(give_up(s, torch));
    }
    out
}

fn named(name: &str, torch: bool) -> String {
    if torch {
        format!("{name}{TORCH_SUFFIX}")
    } else {
        name.to_string()
    }
}

fn bones(torch: bool) -> &'static [&'static str] {
    if torch { &BUT_LEFT_ARM } else { &ALL }
}

/// Wary on the move: the trunk a little forward and the shoulders drawn in, the head low and
/// sweeping slowly left and right (the trunk only: a layer from the spine up).
fn wary(s: &Skeleton) -> AnimationClip {
    let secs = SEARCH_SECS;
    let key = |ph: f32, look: f32| Key {
        at: ph,
        spine: [-6.0, -4.0, -6.0, -4.0],
        turn: [2.0 * look, 6.0 * look, 12.0 * look, 18.0 * look],
        tilt: [0.0, 0.0, -2.0 * look, -3.0 * look],
        ..Key::STAND
    };
    reach(
        s,
        SEARCH_CLIP,
        secs,
        true,
        vec![
            key(0.0, 0.0),
            key(0.2, 1.0),
            key(0.32, 1.0),
            key(0.5, 0.0),
            key(0.7, -1.0),
            key(0.82, -1.0),
            key(1.0, 0.0),
        ],
        [None, None],
        [Vec3::new(-0.6, -0.6, 0.4), Vec3::new(0.6, -0.6, 0.4)],
        &["spine", "chest", "neck", "head"],
    )
}

/// Listening: stock still, a little forward, the head turned left and cocked, the left hand
/// cupped behind the left ear.
fn listen(s: &Skeleton, torch: bool) -> AnimationClip {
    let secs = LISTEN_SECS;
    let k = |t: f32| t / secs;
    let hark = |at: f32, w: f32| Key {
        at,
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.03 * w, 0.01 * w),
        pitch: -3.0 * w,
        spine: [-1.0 - 3.0 * w, -2.0 * w, 1.0 - 4.0 * w, -1.0 + 6.0 * w],
        turn: [4.0 * w, 8.0 * w, 16.0 * w, 30.0 * w],
        tilt: [0.0, 2.0 * w, 8.0 * w, 18.0 * w],
        leg: [[8.0 * w + 4.0, 1.5, 10.0 * w + 4.0, 0.0]; 2],
        plant: FEET,
        effort: 0.2 * w,
        ..Key::STAND
    };
    let cupped = open(
        0.0,
        Vec3::new(-0.13, 1.5, 0.06),
        Vec3::new(0.15, 1.0, -0.05),
        Vec3::new(0.35, 0.0, -1.0),
    );
    let left = vec![
        at(0.0, REST_L),
        (0.6, cupped.1, cupped.2, cupped.3),
        (2.0, cupped.1, cupped.2, cupped.3),
        at(secs, REST_L),
    ];
    reach(
        s,
        &named(LISTEN_CLIP, torch),
        secs,
        false,
        vec![
            stand(0.0),
            hark(k(0.45), 1.0),
            hark(k(2.0), 1.0),
            stand(1.0),
        ],
        [(!torch).then_some(left), None],
        [Vec3::new(-0.8, -0.5, 0.2), Vec3::new(0.6, -0.6, 0.4)],
        bones(torch),
    )
    .with_event(k(LISTENED_AT), "listened", Some("head"))
}

/// Looking all round: the feet planted, the hips and trunk wound round far to the left,
/// held, swept far to the right, held, and back. The arms are left to the graph.
fn look_round(s: &Skeleton) -> AnimationClip {
    let secs = LOOK_ROUND_SECS;
    let k = |t: f32| t / secs;
    // `w` from -1 (right) to 1 (left).
    let round = |at: f32, w: f32| Key {
        at,
        hips: Vec3::new(0.02 * w, HIPS_HEIGHT - 0.02 * w.abs(), 0.0),
        yaw: 22.0 * w,
        roll: 2.0 * w,
        spine: [-1.0, 0.0, 2.0, 1.0],
        turn: [8.0 * w, 14.0 * w, 14.0 * w, 26.0 * w],
        tilt: [0.0, -2.0 * w, -2.0 * w, -2.0 * w],
        leg: [
            [4.0 + 4.0 * w.max(0.0), 1.5, 4.0 + 10.0 * w.max(0.0), 0.0],
            [
                4.0 + 4.0 * (-w).max(0.0),
                1.5,
                4.0 + 10.0 * (-w).max(0.0),
                0.0,
            ],
        ],
        plant: FEET,
        effort: 0.3 * w.abs(),
        ..Key::STAND
    };
    reach(
        s,
        LOOK_ROUND_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            round(k(0.9), 1.0),
            round(k(1.55), 1.0),
            round(k(2.45), -1.0),
            round(k(3.15), -1.0),
            stand(1.0),
        ],
        [None, None],
        [Vec3::new(-0.6, -0.6, 0.4), Vec3::new(0.6, -0.6, 0.4)],
        &BUT_ARMS,
    )
    .with_event(k(LOOKED_LEFT_AT), "looked_left", Some("head"))
    .with_event(k(LOOKED_RIGHT_AT), "looked_right", Some("head"))
}

/// Peeking round a wall's end at the right shoulder (`left`: the left, mirrored): the right
/// hand flat on the wall's face by its end, a step out on the right foot and a lean out and
/// forward round the end, the head held level and turned to look along the far side; held,
/// and back.
fn peek(s: &Skeleton, left: bool, torch: bool) -> AnimationClip {
    let secs = PEEK_SECS;
    let k = |t: f32| t / secs;
    // Forward and out to the right round the wall's end: the head past it, level.
    let out = |at: f32, w: f32| Key {
        at,
        hips: Vec3::new(0.06 * w, HIPS_HEIGHT - 0.07 * w, -0.1 * w),
        pitch: -14.0 * w,
        roll: -12.0 * w,
        spine: [-2.0 * w - 1.0, -6.0 * w, 2.0 + 4.0 * w, -1.0 + 8.0 * w],
        turn: [-4.0 * w, -8.0 * w, -12.0 * w, -22.0 * w],
        tilt: [-4.0 * w, -8.0 * w, 8.0 * w, 12.0 * w],
        leg: [
            [6.0 + 4.0 * w, 1.5, 6.0 + 10.0 * w, 0.0],
            [4.0 + 22.0 * w, 1.5, 4.0 + 30.0 * w, 0.0],
        ],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.1, 0.08, 0.06 * w)),
            Some(Vec3::new(0.1 + 0.06 * w, 0.08, -0.3 * w)),
        ],
        knee: [Vec3::NEG_Z, Vec3::new(0.3, 0.0, -1.0)],
        effort: 0.4 * w,
        ..Key::STAND
    };
    // The palm flat on the wall's face just short of its end, the fingers up and forward.
    let wall = |t: f32, dz: f32| {
        open(
            t,
            Vec3::new(PEEK_CORNER.x - 0.035, 1.3, PEEK_CORNER.z + 0.17 + dz),
            Vec3::new(0.0, 0.35, -1.0),
            Vec3::X,
        )
    };
    let right = vec![
        at(0.0, REST_R),
        wall(0.55, 0.02),
        wall(1.0, 0.0),
        wall(2.25, 0.0),
        wall(2.55, 0.02),
        at(secs, REST_R),
    ];
    let keys = vec![
        stand(0.0),
        out(k(0.5), 0.15),
        out(k(1.05), 1.0),
        out(k(2.2), 1.0),
        out(k(2.65), 0.15),
        stand(1.0),
    ];
    let (keys, hands) = if left {
        (
            keys.into_iter().map(mirror_key).collect(),
            [
                (!torch).then(|| right.iter().copied().map(mirror).collect()),
                None,
            ],
        )
    } else {
        (keys, [None, Some(right)])
    };
    let name = if left {
        PEEK_LEFT_CLIP
    } else {
        PEEK_RIGHT_CLIP
    };
    reach(
        s,
        &named(name, torch),
        secs,
        false,
        keys,
        hands,
        [Vec3::new(-0.8, -0.6, 0.2), Vec3::new(0.8, -0.6, 0.2)],
        bones(torch),
    )
    .with_event(k(PEEKED_AT), "peeked", Some("head"))
}

/// Down on both knees, the trunk forward over them; `low` brings it down level, the elbows
/// bent and the head low and tipped.
fn knelt(at: f32, low: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.55 - 0.15 * low, 0.2 + 0.16 * low),
        pitch: -40.0 - 62.0 * low,
        spine: [
            -6.0 + 4.0 * low,
            -4.0 + 4.0 * low,
            4.0 + 30.0 * low,
            2.0 + 20.0 * low,
        ],
        turn: [0.0, 0.0, 0.0, 12.0 * low],
        tilt: [0.0, 0.0, 8.0 * low, 26.0 * low],
        leg: [[30.0 + 30.0 * low, 6.0, 112.0 + 14.0 * low, -40.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.13, 0.08, 0.62)),
            Some(Vec3::new(0.13, 0.08, 0.62)),
        ],
        knee: [Vec3::new(0.0, -1.0, -0.4); 2],
        effort: 0.4 + 0.3 * low,
        ..Key::STAND
    }
}

/// Looking under a cot or table: down on the knees, the hands on the floor and the head
/// brought down low, tipped to see under the edge; held, and up.
fn check_under(s: &Skeleton, torch: bool) -> AnimationClip {
    let secs = CHECK_UNDER_SECS;
    let k = |t: f32| t / secs;
    let floor = |t: f32, x: f32| {
        open(
            t,
            Vec3::new(x, 0.06, 0.42 - UNDER_AHEAD),
            Vec3::new(0.0, -0.15, -1.0),
            Vec3::NEG_Y,
        )
    };
    let knee_l = open(
        0.0,
        Vec3::new(-0.16, 0.62, 0.0),
        Vec3::new(0.0, -0.3, -1.0),
        Vec3::NEG_Y,
    );
    let knee_r = mirror(knee_l);
    let right = vec![
        at(0.0, REST_R),
        (0.8, knee_r.1, knee_r.2, knee_r.3),
        floor(1.5, 0.24),
        floor(3.1, 0.24),
        (3.7, knee_r.1, knee_r.2, knee_r.3),
        at(secs, REST_R),
    ];
    let left: Vec<Waypoint> = right.iter().copied().map(mirror).collect();
    let left = vec![at(0.0, REST_L)]
        .into_iter()
        .chain(left[1..left.len() - 1].iter().copied())
        .chain([at(secs, REST_L)])
        .collect();
    reach(
        s,
        &named(CHECK_UNDER_CLIP, torch),
        secs,
        false,
        vec![
            stand(0.0),
            knelt(k(0.9), 0.0),
            knelt(k(1.6), 1.0),
            knelt(k(3.0), 1.0),
            knelt(k(3.6), 0.0),
            stand(1.0),
        ],
        [(!torch).then_some(left), Some(right)],
        [Vec3::new(-1.0, 0.3, 0.0), Vec3::new(1.0, 0.3, 0.0)],
        bones(torch),
    )
    .with_event(k(LOOKED_UNDER_AT), "looked_under", Some("head"))
    .with_curve("floor", 2, |_| 1.0)
}

/// Prodding the hay: a step in with the left foot, the right fist (whatever it holds) driven
/// down into it twice, and back.
fn prod(s: &Skeleton) -> AnimationClip {
    let secs = PROD_SECS;
    let k = |t: f32| t / secs;
    let lunge = |at: f32, w: f32, drive: f32| Key {
        at,
        hips: Vec3::new(
            0.0,
            HIPS_HEIGHT - 0.08 * w - 0.04 * drive,
            -0.16 * w - 0.06 * drive,
        ),
        pitch: -10.0 * w - 12.0 * drive,
        yaw: -8.0 * w - 6.0 * drive,
        spine: [
            -4.0 * w - 4.0 * drive,
            -4.0 * w - 4.0 * drive,
            -2.0,
            -4.0 * w,
        ],
        leg: [
            [30.0 * w + 4.0, 3.0, 30.0 * w + 4.0, 0.0],
            [4.0, 3.0, 10.0 * w + 4.0, 0.0],
        ],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.12, 0.08, -0.42 * w)),
            Some(Vec3::new(0.12, 0.08, 0.04 * w)),
        ],
        effort: 0.4 * w + 0.6 * drive,
        ..Key::STAND
    };
    // The fist drawn back at the hip, or driven in to `PROD_AT`, the thumb (and the blade)
    // down along the thrust.
    let fist = |t: f32, home: f32| {
        let p = PROD_AT.lerp(Vec3::new(0.26, 1.0, -0.12), home);
        let thrust = (PROD_AT - Vec3::new(0.26, 1.15, 0.0)).normalize();
        let palm = across(Vec3::NEG_X, thrust);
        let fingers = palm.cross(thrust);
        (t, p - fingers * 0.085, fingers, palm)
    };
    let right = vec![
        at(0.0, REST_R),
        fist(0.6, 1.0),
        fist(PRODS[0], 0.0),
        fist(1.35, 0.9),
        fist(PRODS[1], 0.05),
        fist(2.3, 0.9),
        at(secs, REST_R),
    ];
    reach(
        s,
        PROD_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            lunge(k(0.6), 1.0, 0.0),
            lunge(k(PRODS[0]), 1.0, 1.0),
            lunge(k(1.35), 1.0, 0.1),
            lunge(k(PRODS[1]), 1.0, 1.0),
            lunge(k(2.35), 0.8, 0.0),
            stand(1.0),
        ],
        [None, Some(right)],
        [Vec3::new(-0.6, -0.6, 0.4), Vec3::new(0.7, -0.4, 0.4)],
        &BUT_LEFT_ARM,
    )
    .with_event(k(PRODS[0]), "prod", Some("hand_r"))
    .with_event(k(PRODS[1]), "prod", Some("hand_r"))
}

/// Giving it up: a shrug with both palms up, a shake of the head, then the right hand
/// waved down and away: nothing there.
fn give_up(s: &Skeleton, torch: bool) -> AnimationClip {
    let secs = GIVE_UP_SECS;
    let k = |t: f32| t / secs;
    let shrug = |at: f32, w: f32, shake: f32| Key {
        at,
        spine: [-1.0, 2.0 * w, 1.0 + 2.0 * w, -1.0 - 6.0 * w],
        turn: [0.0, 0.0, 6.0 * shake, 14.0 * shake],
        tilt: [0.0, 0.0, 0.0, 4.0 * w],
        arm: [
            Arm {
                elevate: 14.0 * w,
                ..RELAXED
            },
            Arm {
                elevate: 14.0 * w,
                ..RELAXED
            },
        ],
        plant: FEET,
        effort: 0.2 * w,
        ..Key::STAND
    };
    let palm_up = |t: f32, x: f32, lift: f32| {
        open(
            t,
            Vec3::new(0.3 * x, 0.98 + lift, -0.24),
            Vec3::new(0.35 * x, 0.1, -1.0),
            Vec3::Y,
        )
    };
    let right = vec![
        at(0.0, REST_R),
        palm_up(0.45, 1.0, 0.06),
        palm_up(0.75, 1.0, 0.1),
        palm_up(1.2, 1.0, 0.04),
        // A flick down and out: nothing.
        open(
            1.7,
            Vec3::new(0.34, 1.02, -0.3),
            Vec3::new(0.3, 0.2, -1.0),
            Vec3::new(0.0, -1.0, 0.0),
        ),
        open(
            2.05,
            Vec3::new(0.4, 0.86, -0.12),
            Vec3::new(0.5, -0.6, -0.5),
            Vec3::new(0.3, 0.0, 1.0),
        ),
        at(secs, REST_R),
    ];
    let left = vec![
        at(0.0, REST_L),
        palm_up(0.45, -1.0, 0.06),
        palm_up(0.75, -1.0, 0.1),
        palm_up(1.2, -1.0, 0.04),
        at(1.9, REST_L),
        at(secs, REST_L),
    ];
    reach(
        s,
        &named(GIVE_UP_CLIP, torch),
        secs,
        false,
        vec![
            stand(0.0),
            shrug(k(0.5), 1.0, 0.0),
            shrug(k(0.8), 1.0, 1.0),
            shrug(k(1.05), 0.8, -1.0),
            shrug(k(1.3), 0.6, 0.8),
            shrug(k(1.55), 0.3, -0.4),
            stand(k(2.2)),
            stand(1.0),
        ],
        [(!torch).then_some(left), Some(right)],
        [Vec3::new(-0.6, -0.6, 0.4), Vec3::new(0.6, -0.6, 0.4)],
        bones(torch),
    )
}

/// The wary layer: the trunk's and head's own bones only, so the arms keep what the layers
/// under it give them (a torch, a pole).
pub(super) fn layers(base: NodeDef) -> NodeDef {
    NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(NodeDef::clip(SEARCH_CLIP)),
        mask: BoneMaskDef {
            bones: ["spine", "chest", "neck", "head"]
                .map(String::from)
                .to_vec(),
            include_children: false,
        },
        weight: Weight::param(SEARCHING),
        additive: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_trigger_has_its_clips() {
        let s = super::super::skeleton();
        let names: Vec<String> = clips(&s).iter().map(|c| c.name.clone()).collect();
        for (_, clip, torch) in SEARCH_TRIGGERS {
            assert!(names.iter().any(|n| n == clip), "{clip}");
            assert_eq!(
                names.iter().any(|n| *n == format!("{clip}{TORCH_SUFFIX}")),
                torch,
                "{clip}{TORCH_SUFFIX}"
            );
        }
        // A torch version leaves the left arm alone.
        let c = clips(&s);
        let lt = c.iter().find(|c| c.name == "listen_torch").unwrap();
        assert!(
            lt.tracks
                .iter()
                .all(|t| !t.bone.ends_with("arm_l") && t.bone != "hand_l")
        );
    }
}
