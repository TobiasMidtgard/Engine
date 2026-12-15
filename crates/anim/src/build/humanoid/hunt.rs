//! Out in the wilds ([`crate::hunt`] plays it): reading a track, skinning a kill and carrying
//! the hide home, and the cold and the weariness of a long day out.
//!
//! * The game's params (0..1): `chill` eases [`SHIVERING`] (the upper body hunched, the arms
//!   wrapped round the chest, each hand round the other arm, a shiver through it all; layered over
//!   whatever the legs do, so a cold walker shivers on); `warm_hands` eases [`WARMING_HANDS`]
//!   (the palms held out to a fire [`FIRE_AHEAD`] ahead, rubbed together now and then);
//!   `skin` eases [`SKINNING`] (kneeling at a body lying across the way [`CARCASS_AHEAD`]
//!   ahead, the left fist pulling the hide back and the knife working under it, event
//!   `knife_cut` each stroke); `carry_hide` eases [`CARRYING_HIDE`], the left arm only: the
//!   rolled hide over the left shoulder, held at its front.
//! * Triggers: `study_track` ([`STUDY_TRACK_SECS`]: down on the left knee, a finger to the
//!   print at [`TRACK_AT`], event `track_read` at [`TRACK_READ_AT`], then a look and a point
//!   ahead along the trail and up again), `yawn` ([`YAWN_SECS`], upper body: a stretch with
//!   the fists over the head, event `yawn` at [`YAWN_AT`]), `take_hide` ([`TAKE_HIDE_SECS`]:
//!   from the skinning kneel, the hide rolled up, taken onto the left shoulder at
//!   [`HIDE_UP_AT`] (event `hide_up`) and up onto the feet carrying it; the game sets `skin`
//!   to 0 and `carry_hide` to 1 as it sends it).
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::market::{REST_L, REST_R, UPPER, Waypoint, at, lean, reach};
use super::town::{ALL, kneeling};
use super::water::layer;
use super::*;

/// The game's params.
pub const CHILL: &str = "chill";
pub const WARM_HANDS: &str = "warm_hands";
pub const SKIN: &str = "skin";
pub const CARRY_HIDE: &str = "carry_hide";
/// Their layers' weights (this module's, eased toward the game's).
pub const SHIVERING: &str = "shivering";
pub const WARMING_HANDS: &str = "warming_hands";
pub const SKINNING: &str = "skinning";
pub const CARRYING_HIDE: &str = "carrying_hide";

pub const SHIVER_CLIP: &str = "shiver";
pub const SHIVER_SECS: f32 = 1.2;
pub const WARM_HANDS_CLIP: &str = "warm_hands_at_fire";
pub const WARM_HANDS_SECS: f32 = 6.0;
pub const SKIN_CLIP: &str = "skin_a_kill";
/// One loop of the skinning: three cuts under the hide as the left fist draws it back.
pub const SKIN_SECS: f32 = 4.0;
/// When in a loop each cut is at its deepest (s): event `knife_cut`.
pub const KNIFE_CUTS: [f32; 3] = [0.75, 2.0, 3.25];
pub const CARRY_HIDE_CLIP: &str = "carry_rolled_hide";
pub const STUDY_TRACK_CLIP: &str = "study_track";
pub const STUDY_TRACK_SECS: f32 = 4.4;
pub const TRACK_READ_AT: f32 = 1.6;
pub const YAWN_CLIP: &str = "yawn";
pub const YAWN_SECS: f32 = 3.2;
pub const YAWN_AT: f32 = 0.7;
pub const TAKE_HIDE_CLIP: &str = "take_hide";
pub const TAKE_HIDE_SECS: f32 = 2.8;
/// When the rolled hide leaves the ground in the left fist (the game hides its own then).
pub const HIDE_UP_AT: f32 = 1.3;

/// The fire's middle ahead of the warmer's root (m).
pub const FIRE_AHEAD: f32 = 0.9;
/// A kill lying across the way: its near flank this far ahead of the skinner's root, its
/// side's top this high (m).
pub const CARCASS_AHEAD: f32 = 0.42;
pub const CARCASS_TOP: f32 = 0.34;
/// The print a tracker touches, on the ground ahead and to the right.
pub const TRACK_AT: Vec3 = Vec3::new(0.2, 0.0, -0.5);
/// The rolled hide: its radius and length (m), and how far along it from the left fist its
/// middle is (toward the back, over the shoulder).
pub const HIDE_RADIUS: f32 = 0.08;
pub const HIDE_LENGTH: f32 = 0.72;
pub const HIDE_ALONG: f32 = 0.2;

fn fist(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    let pm = (palm - f * palm.dot(f)).normalize();
    (t, p - f * 0.085, f, pm)
}

fn mirror(v: Vec3) -> Vec3 {
    Vec3::new(-v.x, v.y, v.z)
}

/// `v` with its part along `u` taken out, normalized.
fn across(v: Vec3, u: Vec3) -> Vec3 {
    (v - u * v.dot(u)).normalize()
}

/// The right fist round a handle at `grip` running toward `u` out of the thumb side, the palm
/// toward `palm` (made square to it).
fn right_on(t: f32, grip: Vec3, u: Vec3, palm: Vec3) -> Waypoint {
    let u = u.normalize();
    let pr = across(palm, u);
    fist(t, grip, pr.cross(u), pr)
}

/// The left fist round something at `grip` running toward `u` out of the thumb side (the
/// left hand's thumb is palm × fingers).
fn left_on(t: f32, grip: Vec3, u: Vec3, palm: Vec3) -> Waypoint {
    let u = u.normalize();
    let pl = across(palm, u);
    fist(t, grip, u.cross(pl), pl)
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        shiver(s),
        warm_hands(s),
        skin(s),
        carry_hide(s),
        study_track(s),
        yawn(s),
        take_hide(s),
    ]
}

/// The shoulders up `elevate` degrees over a trunk bent by `spine`.
fn hunched(at: f32, spine: [f32; 4], elevate: f32) -> Key {
    let arm = Arm { elevate, ..RELAXED };
    Key {
        at,
        spine,
        arm: [arm, arm],
        ..Key::STAND
    }
}

/// Hunched against the cold, the arms wrapped round the chest with each hand round the other
/// arm, the shoulders up, a shiver running through it five times a second.
fn shiver(s: &Skeleton) -> AnimationClip {
    let secs = SHIVER_SECS;
    let n = 12;
    let shake = |i: usize| if i.is_multiple_of(2) { 1.0 } else { -1.0 };
    let left: Vec<Waypoint> = (0..=n)
        .map(|i| {
            let t = secs * i as f32 / n as f32;
            let d = if i == n { 1.0 } else { shake(i) };
            fist(
                t,
                Vec3::new(0.17 + 0.005 * d, 1.2, -0.21),
                Vec3::new(1.0, 0.1, 0.5),
                Vec3::Z,
            )
        })
        .collect();
    let right: Vec<Waypoint> = (0..=n)
        .map(|i| {
            let t = secs * i as f32 / n as f32;
            let d = if i == n { 1.0 } else { shake(i) };
            fist(
                t,
                Vec3::new(-0.16 - 0.005 * d, 1.15, -0.24),
                Vec3::new(-1.0, 0.1, 0.45),
                Vec3::Z,
            )
        })
        .collect();
    let keys: Vec<Key> = (0..=n)
        .map(|i| {
            let d = if i == n { 1.0 } else { shake(i) };
            // A slow breath under the shiver.
            let breath = (std::f32::consts::TAU * i as f32 / n as f32).sin();
            hunched(
                i as f32 / n as f32,
                [
                    -4.0 + 0.8 * d,
                    -7.0 - 0.8 * d + breath,
                    8.0,
                    -14.0 + 0.6 * d,
                ],
                14.0 + 2.5 * d,
            )
        })
        .collect();
    reach(
        s,
        SHIVER_CLIP,
        secs,
        true,
        keys,
        [Some(left), Some(right)],
        [Vec3::new(-0.5, -0.7, -0.5), Vec3::new(0.5, -0.7, -0.5)],
        &UPPER,
    )
    .with_curve("grip", 2, |_| 0.4)
    .with_curve("effort", 2, |_| 0.35)
}

/// The palms out to the fire, the fingers up a little apart, then brought together and rubbed
/// a few times, and out again.
fn warm_hands(s: &Skeleton) -> AnimationClip {
    let secs = WARM_HANDS_SECS;
    let k = |t: f32| t / secs;
    // Out to the fire: the palms forward and down toward the flames.
    let out = |t: f32, dy: f32| -> (Waypoint, Waypoint) {
        let fingers = Vec3::new(0.12, 0.8, -0.55);
        let palm = Vec3::new(0.0, -0.45, -0.9);
        (
            fist(
                t,
                Vec3::new(-0.14, 1.06 + dy, -0.47) + mirror(fingers).normalize() * 0.085,
                mirror(fingers),
                palm,
            ),
            fist(
                t,
                Vec3::new(0.14, 1.06 - dy, -0.47) + fingers.normalize() * 0.085,
                fingers,
                palm,
            ),
        )
    };
    // Together palm to palm before the chest, the left `rub` up the right.
    let together = |t: f32, rub: f32| -> (Waypoint, Waypoint) {
        let fingers = Vec3::new(-0.2, 0.55, -0.8);
        let up = fingers.normalize();
        (
            fist(
                t,
                Vec3::new(-0.03, 1.13, -0.3) + up * (0.085 + rub),
                mirror(fingers),
                Vec3::X,
            ),
            fist(
                t,
                Vec3::new(0.03, 1.13, -0.3) + mirror(up) * (0.085 - rub),
                fingers,
                Vec3::NEG_X,
            ),
        )
    };
    let mut path = vec![
        out(0.0, 0.0),
        out(0.8, 0.01),
        out(1.6, -0.01),
        out(2.4, 0.0),
        together(2.9, 0.0),
    ];
    for (i, t) in [3.15, 3.4, 3.65, 3.9, 4.15, 4.4].into_iter().enumerate() {
        path.push(together(t, if i % 2 == 0 { 0.04 } else { -0.04 }));
    }
    path.extend([together(4.7, 0.0), out(5.3, 0.0), out(secs, 0.0)]);
    let (l, r): (Vec<_>, Vec<_>) = path.into_iter().unzip();
    let to_fire = |at: f32| lean(at, [-3.0, -4.0, 0.0, -7.0]);
    reach(
        s,
        WARM_HANDS_CLIP,
        secs,
        true,
        vec![
            to_fire(0.0),
            to_fire(k(2.4)),
            lean(k(3.0), [-1.0, -2.0, 0.0, -4.0]),
            lean(k(4.6), [-1.0, -2.0, 0.0, -4.0]),
            to_fire(k(5.3)),
            to_fire(1.0),
        ],
        [Some(l), Some(r)],
        [Vec3::new(-0.6, -0.8, 0.2), Vec3::new(0.6, -0.8, 0.2)],
        &UPPER,
    )
    .with_curve("open", 2, move |ph| {
        // Open to the fire, flat together.
        let t = ph * secs;
        if (2.7..4.9).contains(&t) { 0.8 } else { 1.0 }
    })
}

/// Kneeling at the kill, the left fist drawing the hide back off it and the knife cutting
/// under it three times a loop.
fn skin(s: &Skeleton) -> AnimationClip {
    let secs = SKIN_SECS;
    let k = |t: f32| t / secs;
    let z = -CARCASS_AHEAD;
    let top = CARCASS_TOP;
    // The left fist on the hide's edge, drawn back and up as it comes away, `back` 0..1.
    let pull = |t: f32, back: f32| {
        left_on(
            t,
            Vec3::new(-0.12, top + 0.04 + 0.1 * back, z - 0.08 + 0.1 * back),
            Vec3::new(1.0, 0.0, 0.2),
            Vec3::new(0.0, -0.6, 0.8),
        )
    };
    let left: Vec<Waypoint> = vec![
        pull(0.0, 0.0),
        pull(1.3, 0.4),
        pull(2.6, 0.8),
        pull(3.2, 1.0),
        // Let go and take a fresh hold lower down.
        left_on(
            3.5,
            Vec3::new(-0.11, top + 0.12, z - 0.02),
            Vec3::new(1.0, 0.0, 0.2),
            Vec3::new(0.0, -1.0, 0.2),
        ),
        pull(secs, 0.0),
    ];
    // The knife under the hide, the blade forward and down, the edge toward the flesh.
    let blade = Vec3::new(-0.2, -0.55, -0.8);
    let knife = |t: f32, deep: f32| {
        right_on(
            t,
            Vec3::new(
                0.06 + 0.04 * deep,
                top + 0.1 - 0.06 * deep,
                z + 0.02 - 0.07 * deep,
            ),
            blade,
            Vec3::NEG_X,
        )
    };
    let mut right = vec![knife(0.0, 0.0)];
    for &c in &KNIFE_CUTS {
        right.push(knife(c - 0.3, 0.0));
        right.push(knife(c, 1.0));
        right.push(knife(c + 0.35, 0.2));
    }
    right.push(knife(secs, 0.0));
    let kneel = |at: f32, rub: f32| Key {
        hips: Vec3::new(0.0, 0.55, 0.16 + 0.015 * rub),
        pitch: -40.0 - 3.0 * rub,
        spine: [-8.0, -8.0, 4.0, -16.0],
        ..kneeling(at, rub)
    };
    let mut keys = vec![kneel(0.0, 0.0)];
    for &c in &KNIFE_CUTS {
        keys.push(kneel(k(c), 1.0));
        keys.push(kneel(k(c + 0.5), 0.0));
    }
    keys.push(kneel(1.0, 0.0));
    let mut clip = reach(
        s,
        SKIN_CLIP,
        secs,
        true,
        keys,
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.3, 0.4), Vec3::new(0.7, -0.3, 0.4)],
        &ALL,
    );
    for &c in &KNIFE_CUTS {
        clip = clip.with_event(k(c), "knife_cut", Some("hand_r"));
    }
    clip.with_curve("floor", 2, |_| 1.0)
        .with_curve("grip", 2, |_| 1.0)
        .with_curve("effort", 2, |_| 0.45)
}

/// The rolled hide's axis over the left shoulder, front to back and rising.
const HIDE_AXIS: Vec3 = Vec3::new(0.0, 0.22, 1.0);
/// Where the left fist holds the rolled hide, before the shoulder.
const HIDE_GRIP: Vec3 = Vec3::new(-0.16, 1.44, -0.17);

/// The left fist on the hide's front, over the shoulder; its palm down on the roll.
fn hide_on_shoulder(t: f32, dz: f32) -> Waypoint {
    left_on(
        t,
        HIDE_GRIP + Vec3::new(0.0, 0.0, dz),
        HIDE_AXIS,
        Vec3::new(0.0, -1.0, 0.3),
    )
}

/// The rolled hide on the left shoulder, the fist on its front, rocking a little with the
/// walk.
fn carry_hide(s: &Skeleton) -> AnimationClip {
    let secs = 1.0;
    reach(
        s,
        CARRY_HIDE_CLIP,
        secs,
        true,
        vec![
            lean(0.0, [1.0, 1.0, 0.0, -1.0]),
            lean(1.0, [1.0, 1.0, 0.0, -1.0]),
        ],
        [
            Some(vec![
                hide_on_shoulder(0.0, 0.01),
                hide_on_shoulder(0.5, -0.01),
                hide_on_shoulder(secs, 0.01),
            ]),
            None,
        ],
        [Vec3::new(-0.5, -0.8, -0.3), Vec3::new(0.5, -0.3, 1.0)],
        &UPPER,
    )
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("effort", 2, |_| 0.25)
}

/// Down on the left knee, the right foot planted ahead and the trunk leaned over it by
/// `lean` (0 upright on the knee, 1 right down to the ground).
pub(super) fn on_one_knee(at: f32, down: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.03 * down, 0.52 - 0.03 * down, 0.1),
        pitch: -14.0 - 40.0 * down,
        yaw: -8.0 * down,
        roll: -8.0 * down,
        spine: [-4.0 - 6.0 * down, -4.0 - 6.0 * down, 4.0, -6.0 - 8.0 * down],
        leg: [[-10.0, 6.0, 110.0, -40.0], [80.0, 8.0, 90.0, 0.0]],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.14, 0.08, 0.48)),
            Some(Vec3::new(0.16, 0.09, -0.3)),
        ],
        knee: [Vec3::new(0.0, -1.0, -0.3), Vec3::new(0.2, 0.3, -1.0)],
        effort: 0.3,
        ..Key::STAND
    }
}

fn stand(at: f32) -> Key {
    Key { at, ..Key::STAND }
}

/// Reading a track: down on the left knee, the right forefinger to the print and drawn along
/// it, then up on the knee looking ahead along the trail, pointing the way it went, and up.
fn study_track(s: &Skeleton) -> AnimationClip {
    let secs = STUDY_TRACK_SECS;
    let k = |t: f32| t / secs;
    // The forefinger on the print (`along` m further on), pointing down and ahead.
    let touch = |t: f32, along: f32| {
        let fingers = Vec3::new(0.1, -0.85, -0.5).normalize();
        let tip = TRACK_AT + Vec3::new(0.0, 0.01, -along);
        (
            t,
            tip - fingers * 0.17,
            fingers,
            Vec3::new(-0.6, -0.3, 0.75),
        )
    };
    let pointing = (
        Vec3::new(0.22, 1.0, -0.58),
        Vec3::new(0.1, -0.05, -1.0),
        Vec3::NEG_X,
    );
    let right: Vec<Waypoint> = vec![
        at(0.0, REST_R),
        touch(0.9, -0.03),
        touch(1.15, 0.0),
        touch(TRACK_READ_AT, 0.05),
        touch(1.9, 0.06),
        (
            2.3,
            Vec3::new(0.24, 0.55, -0.35),
            Vec3::new(0.1, -0.6, -0.8),
            Vec3::NEG_X,
        ),
        at(2.7, pointing),
        at(
            3.3,
            (
                pointing.0 + Vec3::new(0.02, 0.0, -0.02),
                pointing.1,
                pointing.2,
            ),
        ),
        (
            3.7,
            Vec3::new(0.22, 0.75, -0.2),
            Vec3::new(0.0, -1.0, -0.2),
            Vec3::NEG_X,
        ),
        at(secs, REST_R),
    ];
    // The left hand on the left thigh.
    let thigh = (
        Vec3::new(-0.2, 0.62, -0.12),
        Vec3::new(0.0, -0.5, -0.85),
        Vec3::NEG_Y,
    );
    let left: Vec<Waypoint> = vec![
        at(0.0, REST_L),
        at(0.8, thigh),
        at(3.6, thigh),
        at(secs, REST_L),
    ];
    let look_ahead = |at: f32| Key {
        spine: [0.0, 0.0, 6.0, 10.0],
        ..on_one_knee(at, 0.15)
    };
    reach(
        s,
        STUDY_TRACK_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            on_one_knee(k(0.9), 1.0),
            on_one_knee(k(1.9), 1.0),
            look_ahead(k(2.5)),
            look_ahead(k(3.4)),
            on_one_knee(k(3.75), 0.3),
            stand(1.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.6, -0.6, 0.4), Vec3::new(0.7, -0.4, 0.4)],
        &ALL,
    )
    .with_event(k(TRACK_READ_AT), "track_read", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("point_r", 2, move |ph| {
        let t = ph * secs;
        let up = |a: f32, b: f32| ((t - a) / (b - a)).clamp(0.0, 1.0);
        if t < 2.05 {
            up(0.4, 0.85)
        } else if t < 2.35 {
            1.0 - 0.6 * up(2.05, 2.25)
        } else {
            (0.4 + 0.6 * up(2.35, 2.6)) * (1.0 - up(3.4, 3.8))
        }
    })
}

/// A yawn: the fists up over the head in a long stretch, the head back and the mouth wide,
/// then the arms down again.
fn yawn(s: &Skeleton) -> AnimationClip {
    let secs = YAWN_SECS;
    let k = |t: f32| t / secs;
    let up = |t: f32, h: f32| -> (Waypoint, Waypoint) {
        let fingers = Vec3::new(0.15, 1.0, 0.1);
        (
            fist(t, Vec3::new(-0.27, h, 0.0), mirror(fingers), Vec3::Z),
            fist(t, Vec3::new(0.27, h, 0.0), fingers, Vec3::Z),
        )
    };
    let (a_l, a_r) = up(0.8, 1.98);
    let (b_l, b_r) = up(1.8, 2.02);
    let (c_l, c_r) = up(2.15, 1.85);
    let left: Vec<Waypoint> = vec![
        at(0.0, REST_L),
        at(0.3, REST_L),
        a_l,
        b_l,
        c_l,
        at(2.9, REST_L),
    ];
    let right: Vec<Waypoint> = vec![
        at(0.0, REST_R),
        at(0.3, REST_R),
        a_r,
        b_r,
        c_r,
        at(2.9, REST_R),
    ];
    reach(
        s,
        YAWN_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            hunched(k(0.9), [3.0, 4.0, 8.0, 14.0], 12.0),
            hunched(k(1.8), [4.0, 5.0, 10.0, 18.0], 14.0),
            hunched(k(2.5), [-2.0, -2.0, 2.0, -4.0], 2.0),
            stand(1.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-1.0, -0.2, 0.3), Vec3::new(1.0, -0.2, 0.3)],
        &UPPER,
    )
    .with_event(k(YAWN_AT), "yawn", Some("head"))
    .with_curve("jaw_open", 2, move |ph| {
        let t = ph * secs;
        let up = ((t - 0.4) / 0.4).clamp(0.0, 1.0);
        let down = ((t - 1.8) / 0.4).clamp(0.0, 1.0);
        up * (1.0 - down)
    })
    .with_curve("grip", 2, move |ph| {
        let t = ph * secs;
        if (0.6..2.3).contains(&t) { 1.0 } else { 0.3 }
    })
    .with_curve("effort", 2, move |ph| {
        let t = ph * secs;
        if (0.7..2.0).contains(&t) { 0.5 } else { 0.1 }
    })
}

/// Taking up the hide: from the skinning kneel, both hands roll it up toward the knees, the
/// left fist takes the roll and swings it onto the shoulder as the right foot comes forward
/// and the body rises onto its feet.
fn take_hide(s: &Skeleton) -> AnimationClip {
    let secs = TAKE_HIDE_SECS;
    let k = |t: f32| t / secs;
    let z = -CARCASS_AHEAD;
    let top = CARCASS_TOP;
    // Both hands flat on the roll, rolling it toward the knees (`roll` 0..1).
    let rolling = |t: f32, roll: f32| -> (Waypoint, Waypoint) {
        let p = Vec3::new(0.0, top + 0.02 - 0.04 * roll, z - 0.04 + 0.12 * roll);
        let fingers = Vec3::new(0.0, -0.6, -0.8);
        (
            fist(t, p + Vec3::new(-0.13, 0.0, 0.0), fingers, Vec3::NEG_Y),
            fist(t, p + Vec3::new(0.13, 0.0, 0.0), fingers, Vec3::NEG_Y),
        )
    };
    let (r0_l, r0_r) = rolling(0.0, 0.0);
    let (r1_l, r1_r) = rolling(0.45, 0.5);
    let (r2_l, r2_r) = rolling(0.6, 0.35);
    let (r3_l, r3_r) = rolling(1.05, 1.0);
    // The left fist round the roll's middle, the roll across.
    let roll_held = |t: f32, p: Vec3| left_on(t, p, Vec3::X, Vec3::new(0.0, -0.8, 0.6));
    let roll_at = Vec3::new(-0.05, top - 0.02, z + 0.1);
    let left: Vec<Waypoint> = vec![
        r0_l,
        r1_l,
        r2_l,
        r3_l,
        roll_held(HIDE_UP_AT, roll_at),
        roll_held(1.75, Vec3::new(-0.15, 1.05, -0.3)),
        // Swung round level (about the up axis) to lie back over the shoulder.
        left_on(
            1.98,
            Vec3::new(-0.17, 1.27, -0.27),
            Vec3::X + HIDE_AXIS.normalize(),
            Vec3::new(0.0, -1.0, 0.3),
        ),
        hide_on_shoulder(2.2, 0.0),
        hide_on_shoulder(secs, 0.0),
    ];
    let right: Vec<Waypoint> = vec![
        r0_r,
        r1_r,
        r2_r,
        r3_r,
        (
            1.4,
            Vec3::new(0.18, 0.62, z + 0.25),
            Vec3::new(0.0, -0.8, -0.6),
            Vec3::NEG_X,
        ),
        at(2.3, REST_R),
        at(secs, REST_R),
    ];
    let kneel = |at: f32| Key {
        hips: Vec3::new(0.0, 0.55, 0.16),
        pitch: -40.0,
        spine: [-8.0, -8.0, 4.0, -16.0],
        ..kneeling(at, 0.0)
    };
    reach(
        s,
        TAKE_HIDE_CLIP,
        secs,
        false,
        vec![
            kneel(0.0),
            kneel(k(1.1)),
            Key {
                plant: [
                    None,
                    None,
                    Some(Vec3::new(-0.14, 0.08, 0.5)),
                    Some(Vec3::new(0.15, 0.22, 0.2)),
                ],
                ..on_one_knee(k(1.5), 0.4)
            },
            on_one_knee(k(1.8), 0.2),
            stand(k(2.5)),
            stand(1.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.6, -0.6, 0.3), Vec3::new(0.7, -0.4, 0.4)],
        &ALL,
    )
    .with_event(k(HIDE_UP_AT), "hide_up", Some("hand_l"))
    .with_curve(
        "floor",
        2,
        move |ph| if ph * secs < 2.3 { 1.0 } else { 0.0 },
    )
    .with_curve("grip", 2, move |ph| if ph * secs > 1.2 { 1.0 } else { 0.2 })
    .with_curve("effort", 2, move |ph| {
        if (1.3..2.4).contains(&(ph * secs)) {
            0.55
        } else {
            0.25
        }
    })
}

/// The skinning kneels from the hips; the cold, the fire and the hide from the spine (the
/// hide on the left arm alone).
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let base = layer(base, SKIN_CLIP, &["hips"], SKINNING);
    let base = layer(base, WARM_HANDS_CLIP, &["spine"], WARMING_HANDS);
    let base = layer(base, SHIVER_CLIP, &["spine"], SHIVERING);
    layer(base, CARRY_HIDE_CLIP, &["clavicle_l"], CARRYING_HIDE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hands_hold_things_the_way_their_props_are_drawn() {
        // The left fist on the hide: its thumb (palm × fingers) runs back along the roll.
        let w = hide_on_shoulder(0.0, 0.0);
        let thumb = w.3.cross(w.2);
        assert!(thumb.dot(HIDE_AXIS.normalize()) > 0.99, "{thumb}");
        // The skinning knife's blade leaves the right thumb (fingers × palm) forward and down.
        let w = right_on(0.0, Vec3::ZERO, Vec3::new(-0.2, -0.55, -0.8), Vec3::NEG_X);
        let thumb = w.2.cross(w.3);
        assert!(thumb.z < -0.7 && thumb.y < -0.4, "{thumb}");
        // A cut is timed inside the loop.
        assert!(KNIFE_CUTS.iter().all(|&c| c > 0.0 && c + 0.35 < SKIN_SECS));
    }
}
