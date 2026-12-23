//! Talking gestures ([`crate::gestures`] plays and eases them): short one-shots played over
//! whatever the body is doing, and two stances held as layers while a parameter is on.
//!
//! * `point_at` ([`POINT_AT_SECS`]): the right arm out ahead and to the right, the forefinger
//!   pointing (the `point_r` curve), a jab, and down; the head looks along it.
//! * `beckon` ([`BECKON_SECS`]): the right hand up palm up, the fingers curling in three
//!   times: come here.
//! * `shrug` ([`SHRUG_SECS`]): the shoulders up, the forearms out, palms up, the head tipped.
//! * `nod_yes` ([`NOD_SECS`]) and `shake_head` ([`SHAKE_HEAD_SECS`]): the neck and head only,
//!   so they play over anything (talking, walking, working).
//! * `scratch_head` ([`SCRATCH_SECS`]): the right hand up to the side of the head, a scratch,
//!   the head tipped toward it.
//! * `cross_arms` and `hands_on_hips` (0..1, the game's) ease [`CROSSING_ARMS`] and
//!   [`AKIMBO`]: the arms folded across the chest, or the hands on the hips, elbows out, over
//!   standing and walking.
//! * Character frame, a 1.8 m body.

use super::market::{REST_L, REST_R, Waypoint, at, only, reach};
use super::search::{across, open};
use super::town::ALL;
use super::*;

pub const POINT_AT: &str = "point_at";
pub const BECKON: &str = "beckon";
pub const SHRUG: &str = "shrug";
pub const NOD_YES: &str = "nod_yes";
pub const SHAKE_HEAD: &str = "shake_head";
pub const SCRATCH_HEAD: &str = "scratch_head";
pub const GESTURES: [&str; 6] = [POINT_AT, BECKON, SHRUG, NOD_YES, SHAKE_HEAD, SCRATCH_HEAD];
pub const POINT_AT_SECS: f32 = 2.4;
pub const BECKON_SECS: f32 = 2.2;
pub const SHRUG_SECS: f32 = 1.7;
pub const NOD_SECS: f32 = 1.2;
pub const SHAKE_HEAD_SECS: f32 = 1.4;
pub const SCRATCH_SECS: f32 = 2.4;
/// The game's: arms folded, hands on the hips (0..1).
pub const CROSS_ARMS: &str = "cross_arms";
pub const HANDS_ON_HIPS: &str = "hands_on_hips";
/// Their eased layer weights.
pub const CROSSING_ARMS: &str = "crossing_arms";
pub const AKIMBO: &str = "akimbo";
const ARMS_CROSSED_CLIP: &str = "arms_crossed";
const HANDS_ON_HIPS_CLIP: &str = "hands_on_hips_pose";
/// Where the forefinger points from (the wrist, held out) and along.
pub const POINTING: Vec3 = Vec3::new(0.35, 0.06, -1.0);
const HEAD: [&str; 2] = ["neck", "head"];
const ARMS: [&str; 8] = [
    "clavicle_l",
    "clavicle_r",
    "upper_arm_l",
    "upper_arm_r",
    "lower_arm_l",
    "lower_arm_r",
    "hand_l",
    "hand_r",
];

fn stand(at: f32) -> Key {
    Key { at, ..Key::STAND }
}

/// A curve stepping between `(t, value)` keys (s), eased between them.
fn stepped(secs: f32, keys: &'static [(f32, f32)]) -> impl Fn(f32) -> f32 {
    move |ph| {
        let t = ph * secs;
        let i = keys.iter().rposition(|k| k.0 <= t).unwrap_or(0);
        let (a, b) = (keys[i], keys[(i + 1).min(keys.len() - 1)]);
        if b.0 <= a.0 {
            return a.1;
        }
        let u = ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
        a.1 + (b.1 - a.1) * u * u * (3.0 - 2.0 * u)
    }
}

/// The right hand held out pointing, `jab` m further along.
fn pointing(t: f32, jab: f32) -> Waypoint {
    let f = POINTING.normalize();
    open(
        t,
        Vec3::new(0.3, 1.36, -0.5) + f * jab,
        f,
        Vec3::new(-0.4, -1.0, 0.0),
    )
}

fn point_at(s: &Skeleton) -> AnimationClip {
    let secs = POINT_AT_SECS;
    let k = |t: f32| t / secs;
    let look = |at: f32, w: f32| Key {
        at,
        yaw: -6.0 * w,
        spine: [0.0, -w, 0.0, -3.0 * w],
        turn: [0.0, 3.0 * w, 6.0 * w, 14.0 * w],
        ..Key::STAND
    };
    let right = vec![
        at(0.0, REST_R),
        pointing(0.55, 0.0),
        pointing(0.95, 0.0),
        pointing(1.1, 0.05),
        pointing(1.3, 0.0),
        pointing(1.75, 0.0),
        at(2.25, REST_R),
        at(secs, REST_R),
    ];
    reach(
        s,
        POINT_AT,
        secs,
        false,
        vec![
            stand(0.0),
            look(k(0.5), 1.0),
            look(k(1.8), 1.0),
            look(k(2.3), 0.0),
            stand(1.0),
        ],
        [None, Some(right)],
        [Vec3::new(-0.5, -1.0, 0.3), Vec3::new(0.7, -1.0, 0.0)],
        &ALL,
    )
    .with_curve(
        "point_r",
        (secs * 30.0) as usize + 1,
        stepped(secs, &[(0.25, 0.0), (0.5, 1.0), (1.85, 1.0), (2.2, 0.0)]),
    )
}

/// The right hand up before the chest, palm up, drawn `curl` (0..1) back toward the body.
fn beckoning(t: f32, curl: f32) -> Waypoint {
    let f = Vec3::new(-0.2, 0.2 + 0.8 * curl, -1.0).normalize();
    (
        t,
        Vec3::new(0.22, 1.2, -0.42 + 0.08 * curl),
        f,
        across(Vec3::Y, f),
    )
}

fn beckon(s: &Skeleton) -> AnimationClip {
    let secs = BECKON_SECS;
    let k = |t: f32| t / secs;
    let mut right = vec![at(0.0, REST_R), beckoning(0.5, 0.0)];
    for t in [0.75, 1.15, 1.55] {
        right.push(beckoning(t, 1.0));
        right.push(beckoning(t + 0.2, 0.0));
    }
    right.extend([at(2.1, REST_R), at(secs, REST_R)]);
    let lean = |at: f32, w: f32| Key {
        at,
        spine: [0.0, 0.0, -w, -4.0 * w],
        tilt: [0.0, 0.0, 1.0 * w, 6.0 * w],
        ..Key::STAND
    };
    reach(
        s,
        BECKON,
        secs,
        false,
        vec![stand(0.0), lean(k(0.5), 1.0), lean(k(1.8), 1.0), stand(1.0)],
        [None, Some(right)],
        [Vec3::new(-0.5, -1.0, 0.3), Vec3::new(0.6, -1.0, 0.1)],
        &ALL,
    )
    .with_curve(
        "grip",
        (secs * 30.0) as usize + 1,
        stepped(
            secs,
            &[
                (0.5, 0.0),
                (0.75, 0.85),
                (0.95, 0.05),
                (1.15, 0.85),
                (1.35, 0.05),
                (1.55, 0.85),
                (1.75, 0.0),
            ],
        ),
    )
}

/// A forearm out to the side, palm up (`side` −1 left, 1 right).
fn palm_up(t: f32, side: f32) -> Waypoint {
    let f = Vec3::new(0.55 * side, 0.1, -0.8).normalize();
    (t, Vec3::new(0.3 * side, 0.98, -0.2), f, across(Vec3::Y, f))
}

fn shrug(s: &Skeleton) -> AnimationClip {
    let secs = SHRUG_SECS;
    let k = |t: f32| t / secs;
    let up = |at: f32, w: f32| {
        let mut key = Key {
            at,
            spine: [0.0, 1.0 * w, 2.0 * w, 4.0 * w],
            tilt: [0.0, 0.0, -2.0 * w, -12.0 * w],
            ..Key::STAND
        };
        for a in &mut key.arm {
            a.elevate += 16.0 * w;
        }
        key
    };
    let hands = |side: f32, rest| {
        vec![
            at(0.0, rest),
            palm_up(0.4, side),
            palm_up(1.05, side),
            at(1.55, rest),
            at(secs, rest),
        ]
    };
    reach(
        s,
        SHRUG,
        secs,
        false,
        vec![
            stand(0.0),
            up(k(0.4), 1.0),
            up(k(0.9), 1.0),
            up(k(1.3), 0.2),
            stand(1.0),
        ],
        [Some(hands(-1.0, REST_L)), Some(hands(1.0, REST_R))],
        [Vec3::new(-0.3, -1.0, 0.4), Vec3::new(0.3, -1.0, 0.4)],
        &ALL,
    )
    .with_curve("open", 2, |_| 0.8)
}

/// A clip of the neck and head only through `keys` (head spine/turn/tilt as given).
fn head_only(s: &Skeleton, name: &str, secs: f32, keys: Vec<Key>) -> AnimationClip {
    let samples = (secs * 30.0) as usize + 1;
    AnimationClip::from_fn(name, secs, samples, false, move |ph| {
        only(Key::sample(s, &keys, ph).1, &HEAD)
    })
}

fn nod(s: &Skeleton) -> AnimationClip {
    let secs = NOD_SECS;
    let k = |t: f32| t / secs;
    let head = |at: f32, down: f32| Key {
        at,
        spine: [0.0, 0.0, -0.3 * down, -down],
        ..Key::STAND
    };
    head_only(
        s,
        NOD_YES,
        secs,
        vec![
            head(0.0, 0.0),
            head(k(0.25), 16.0),
            head(k(0.45), -3.0),
            head(k(0.7), 13.0),
            head(k(0.92), 0.0),
            head(1.0, 0.0),
        ],
    )
}

fn shake_head(s: &Skeleton) -> AnimationClip {
    let secs = SHAKE_HEAD_SECS;
    let k = |t: f32| t / secs;
    let head = |at: f32, turn: f32| Key {
        at,
        spine: [0.0, 0.0, 0.0, -4.0],
        turn: [0.0, 0.0, 0.3 * turn, turn],
        ..Key::STAND
    };
    head_only(
        s,
        SHAKE_HEAD,
        secs,
        vec![
            head(0.0, 0.0),
            head(k(0.2), 24.0),
            head(k(0.45), -24.0),
            head(k(0.7), 20.0),
            head(k(0.95), -14.0),
            head(k(1.2), 0.0),
            head(1.0, 0.0),
        ],
    )
}

/// The right fingertips on the side of the head, behind the ear, rubbed `dx` m along.
fn scratching(t: f32, dy: f32) -> Waypoint {
    let f = Vec3::new(-0.55, 0.75, 0.25).normalize();
    let tip = Vec3::new(0.08, 1.71 + dy, 0.03);
    (t, tip - f * 0.17, f, across(Vec3::new(-1.0, 0.0, 0.2), f))
}

fn scratch_head(s: &Skeleton) -> AnimationClip {
    let secs = SCRATCH_SECS;
    let k = |t: f32| t / secs;
    let mut right = vec![at(0.0, REST_R), scratching(0.6, 0.0)];
    for i in 0..5 {
        let t = 0.75 + i as f32 * 0.18;
        right.push(scratching(t, 0.025));
        right.push(scratching(t + 0.09, -0.015));
    }
    right.extend([scratching(1.8, 0.0), at(2.3, REST_R), at(secs, REST_R)]);
    let tipped = |at: f32, w: f32| Key {
        at,
        spine: [0.0, 0.0, -w, -8.0 * w],
        tilt: [0.0, 0.0, 2.0 * w, 10.0 * w],
        turn: [0.0, 0.0, -2.0 * w, -8.0 * w],
        ..Key::STAND
    };
    reach(
        s,
        SCRATCH_HEAD,
        secs,
        false,
        vec![
            stand(0.0),
            tipped(k(0.6), 1.0),
            tipped(k(1.8), 1.0),
            stand(1.0),
        ],
        [None, Some(right)],
        [Vec3::new(-0.5, -1.0, 0.3), Vec3::new(1.0, 0.2, 0.1)],
        &ALL,
    )
    .with_curve("grip", 2, |_| 0.35)
}

/// The arms folded across the chest: the right hand tucked under the left upper arm, the
/// left over the right forearm, its fingers round the right upper arm.
fn arms_crossed(s: &Skeleton) -> AnimationClip {
    let right = |t: f32| {
        open(
            t,
            Vec3::new(-0.12, 1.2, -0.17),
            Vec3::new(-0.8, 0.05, 0.6),
            Vec3::Z,
        )
    };
    let left = |t: f32| {
        open(
            t,
            Vec3::new(0.12, 1.25, -0.21),
            Vec3::new(0.75, 0.0, 0.65),
            Vec3::Z,
        )
    };
    let breathe = |at: f32, w: f32| Key {
        at,
        spine: [0.0, 0.5 * w, 1.0 * w, 0.0],
        ..Key::STAND
    };
    reach(
        s,
        ARMS_CROSSED_CLIP,
        3.0,
        true,
        vec![breathe(0.0, 0.0), breathe(0.5, 1.0), breathe(1.0, 0.0)],
        [
            Some(vec![left(0.0), left(3.0)]),
            Some(vec![right(0.0), right(3.0)]),
        ],
        [Vec3::new(-0.6, -1.0, 0.2), Vec3::new(0.6, -1.0, 0.2)],
        &ARMS,
    )
}

/// The hands on the hips, the thumbs back and the fingers forward, the elbows out.
fn hands_on_hips(s: &Skeleton) -> AnimationClip {
    let hand = |t: f32, side: f32| {
        open(
            t,
            Vec3::new(0.2 * side, 1.07, 0.02),
            Vec3::new(-0.2 * side, -0.55, -0.8),
            Vec3::new(-side, 0.0, 0.0),
        )
    };
    reach(
        s,
        HANDS_ON_HIPS_CLIP,
        3.0,
        true,
        vec![stand(0.0), stand(1.0)],
        [
            Some(vec![hand(0.0, -1.0), hand(3.0, -1.0)]),
            Some(vec![hand(0.0, 1.0), hand(3.0, 1.0)]),
        ],
        [Vec3::new(-1.0, -0.1, 0.4), Vec3::new(1.0, -0.1, 0.4)],
        &ARMS,
    )
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        point_at(s),
        beckon(s),
        shrug(s),
        nod(s),
        shake_head(s),
        scratch_head(s),
        arms_crossed(s),
        hands_on_hips(s),
    ]
}

/// The stances over whatever the body does in `move` (standing and walking).
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let layer = |base: NodeDef, clip: &str, weight: &str| NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(NodeDef::clip(clip)),
        mask: BoneMaskDef {
            bones: CLAVICLE.iter().map(|b| b.to_string()).collect(),
            include_children: true,
        },
        weight: Weight::param(weight),
        additive: false,
    };
    let crossed = layer(base, ARMS_CROSSED_CLIP, CROSSING_ARMS);
    layer(crossed, HANDS_ON_HIPS_CLIP, AKIMBO)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;

    fn posed(s: &Skeleton, clip: &AnimationClip, t: f32) -> Vec<Xf> {
        let mut local = s.rest.clone();
        clip.sample(t, &ClipBinding::new(clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    #[test]
    fn the_hands_reach_their_marks_and_the_head_moves_alone() {
        let s = super::super::skeleton();
        let cs = clips(&s);
        let clip = |n: &str| cs.iter().find(|c| c.name == n).unwrap();
        let k = super::super::body_scale(&s);
        let near = |c: &AnimationClip, bone: &str, t: f32, want: Vec3| {
            let got = posed(&s, c, t)[s.bone(bone)].t;
            assert!(
                got.distance(want * k) < 0.05,
                "{} {bone} at {t}: {got} for {want}",
                c.name
            );
        };
        near(clip(POINT_AT), "hand_r", 1.5, pointing(0.0, 0.0).1);
        near(clip(BECKON), "hand_r", 0.75, beckoning(0.0, 1.0).1);
        near(clip(SHRUG), "hand_l", 0.8, palm_up(0.0, -1.0).1);
        near(clip(SCRATCH_HEAD), "hand_r", 1.8, scratching(0.0, 0.0).1);
        // The nod and the shake move only the neck and head.
        for name in [NOD_YES, SHAKE_HEAD] {
            let c = clip(name);
            let bones: Vec<&str> = c.tracks.iter().map(|t| t.bone.as_str()).collect();
            assert!(bones.iter().all(|b| HEAD.contains(b)), "{name}: {bones:?}");
            let a = posed(&s, c, 0.0)[s.bone("head")].r;
            let most = (1..12)
                .map(|i| {
                    let b = posed(&s, c, c.duration * i as f32 / 12.0)[s.bone("head")].r;
                    a.angle_between(b)
                })
                .fold(0.0, f32::max);
            assert!(most > 0.2, "{name} barely moves: {most}");
        }
        // The stances keep the hands off the body's middle line and above the hips.
        let crossed = posed(&s, clip(ARMS_CROSSED_CLIP), 0.0);
        let hips = posed(&s, clip(HANDS_ON_HIPS_CLIP), 0.0);
        for side in ["hand_l", "hand_r"] {
            assert!(crossed[s.bone(side)].t.y > 1.0 * k, "{side} crossed");
            let h = hips[s.bone(side)].t;
            assert!(
                h.x.abs() > 0.15 * k && (0.95 * k..1.15 * k).contains(&h.y),
                "{side}: {h}"
            );
        }
    }
}
