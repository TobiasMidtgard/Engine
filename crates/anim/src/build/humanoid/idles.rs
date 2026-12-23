//! Idle fidgets ([`crate::idles`] plays them): what people stood about do now and then so a
//! crowd doesn't stand like statues. Each is short and keys the upper body only, played over
//! the standing idle.
//!
//! * `look_around` ([`LOOK_AROUND_SECS`]): the head and shoulders turn to look one way, then
//!   the other, then back.
//! * `roll_shoulders` ([`ROLL_SHOULDERS_SECS`]): the shoulders rolled up, back and down twice,
//!   the head tipped side to side.
//! * `rub_hands` ([`RUB_HANDS_SECS`]): the palms together before the chest, rubbed.
//! * `shade_eyes` ([`SHADE_EYES_SECS`]): the right hand flat over the brow, the head scanning
//!   the distance.
//! * `brush_sleeve` ([`BRUSH_SLEEVE_SECS`]): the left forearm across the body, the right hand
//!   brushing dust off it twice.
//! * With the hunter's `yawn` they make [`FIDGETS`], which [`crate::idles`] picks from.
//! * Character frame, a 1.8 m body.

use super::market::{REST_L, REST_R, Waypoint, at, reach};
use super::search::{across, open};
use super::*;

pub const LOOK_AROUND: &str = "look_around";
pub const ROLL_SHOULDERS: &str = "roll_shoulders";
pub const RUB_HANDS: &str = "rub_hands";
pub const SHADE_EYES: &str = "shade_eyes";
pub const BRUSH_SLEEVE: &str = "brush_sleeve";
pub const LOOK_AROUND_SECS: f32 = 4.2;
pub const ROLL_SHOULDERS_SECS: f32 = 2.8;
pub const RUB_HANDS_SECS: f32 = 3.0;
pub const SHADE_EYES_SECS: f32 = 4.0;
pub const BRUSH_SLEEVE_SECS: f32 = 3.0;
/// The fidgets an idle person picks from (the hunter's yawn among them).
pub const FIDGETS: [&str; 6] = [
    LOOK_AROUND,
    ROLL_SHOULDERS,
    RUB_HANDS,
    SHADE_EYES,
    BRUSH_SLEEVE,
    YAWN_CLIP,
];
const TRUNK: [&str; 4] = ["spine", "chest", "neck", "head"];
const SHOULDERS: [&str; 6] = ["spine", "chest", "neck", "head", "clavicle_l", "clavicle_r"];
const UPPER: [&str; 12] = super::market::UPPER;

fn stand(at: f32) -> Key {
    Key { at, ..Key::STAND }
}

fn look_around(s: &Skeleton) -> AnimationClip {
    let secs = LOOK_AROUND_SECS;
    let k = |t: f32| t / secs;
    // `w` of a look to the head's right (negative: its left).
    let look = |at: f32, w: f32| Key {
        at,
        yaw: 4.0 * w,
        spine: [0.0, 0.0, -1.0, -3.0 + 2.0 * w.abs()],
        turn: [0.0, 6.0 * w, 12.0 * w, 42.0 * w],
        tilt: [0.0, 0.0, 0.0, -4.0 * w],
        ..Key::STAND
    };
    reach(
        s,
        LOOK_AROUND,
        secs,
        false,
        vec![
            stand(0.0),
            look(k(0.8), -1.0),
            look(k(1.6), -1.0),
            look(k(2.5), 0.9),
            look(k(3.3), 0.9),
            stand(1.0),
        ],
        [None, None],
        [Vec3::new(-0.5, -1.0, 0.3), Vec3::new(0.5, -1.0, 0.3)],
        &TRUNK,
    )
}

fn roll_shoulders(s: &Skeleton) -> AnimationClip {
    let secs = ROLL_SHOULDERS_SECS;
    let k = |t: f32| t / secs;
    // Up (`up` 0..1), back (`back`) and the head tipped `tip` degrees to its right.
    let rolled = |at: f32, up: f32, back: f32, tip: f32| {
        let mut key = Key {
            at,
            spine: [0.0, back, 2.0 * back, -2.0],
            tilt: [0.0, 0.0, 0.0, -tip],
            ..Key::STAND
        };
        for a in &mut key.arm {
            a.elevate += 12.0 * up;
            a.protract -= 10.0 * back;
        }
        key
    };
    let mut keys = vec![stand(0.0)];
    for (i, start) in [0.2f32, 1.2].into_iter().enumerate() {
        let tip = if i == 0 { 10.0 } else { -10.0 };
        keys.extend([
            rolled(k(start + 0.3), 1.0, 0.0, tip * 0.5),
            rolled(k(start + 0.55), 0.8, 1.0, tip),
            rolled(k(start + 0.85), 0.0, 0.6, tip * 0.5),
        ]);
    }
    keys.push(stand(1.0));
    reach(
        s,
        ROLL_SHOULDERS,
        secs,
        false,
        keys,
        [None, None],
        [Vec3::new(-0.5, -1.0, 0.3), Vec3::new(0.5, -1.0, 0.3)],
        &SHOULDERS,
    )
}

/// A palm pressed to the other's before the chest (`side` −1 left, 1 right), slid `along` m
/// up the fingers.
fn rubbing(t: f32, side: f32, along: f32) -> Waypoint {
    let f = Vec3::new(0.0, 0.45, -1.0).normalize();
    open(
        t,
        Vec3::new(0.034 * side, 1.04, -0.2) + f * along,
        f,
        Vec3::new(-side, 0.0, 0.0),
    )
}

fn rub_hands(s: &Skeleton) -> AnimationClip {
    let secs = RUB_HANDS_SECS;
    let k = |t: f32| t / secs;
    let mut paths = [vec![at(0.0, REST_L)], vec![at(0.0, REST_R)]];
    for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        paths[i].push(rubbing(0.55, side, 0.0));
        for n in 0..6 {
            let t = 0.75 + n as f32 * 0.25;
            let along = if (n % 2 == 0) == (side > 0.0) {
                0.04
            } else {
                -0.03
            };
            paths[i].push(rubbing(t, side, along));
        }
        paths[i].push(rubbing(2.35, side, 0.0));
        paths[i].push(at(secs, if side < 0.0 { REST_L } else { REST_R }));
    }
    let hunched = |at: f32, w: f32| Key {
        at,
        spine: [0.0, -w, -2.0 * w, -10.0 * w],
        ..Key::STAND
    };
    let [l, r] = paths;
    reach(
        s,
        RUB_HANDS,
        secs,
        false,
        vec![
            stand(0.0),
            hunched(k(0.6), 1.0),
            hunched(k(2.3), 1.0),
            stand(1.0),
        ],
        [Some(l), Some(r)],
        [Vec3::new(-0.6, -1.0, 0.2), Vec3::new(0.6, -1.0, 0.2)],
        &UPPER,
    )
}

/// The right hand flat over the brow, palm down, fingers across toward the left.
fn shading(t: f32) -> Waypoint {
    let f = Vec3::new(-1.0, 0.05, -0.35).normalize();
    (
        t,
        Vec3::new(0.1, 1.76, -0.16),
        f,
        across(Vec3::new(0.0, -1.0, 0.3), f),
    )
}

fn shade_eyes(s: &Skeleton) -> AnimationClip {
    let secs = SHADE_EYES_SECS;
    let k = |t: f32| t / secs;
    let scan = |at: f32, w: f32| Key {
        at,
        spine: [0.0, 1.0, 2.0, 4.0],
        turn: [0.0, 3.0 * w, 5.0 * w, 12.0 * w],
        ..Key::STAND
    };
    reach(
        s,
        SHADE_EYES,
        secs,
        false,
        vec![
            stand(0.0),
            scan(k(0.7), 0.6),
            scan(k(1.8), -0.6),
            scan(k(2.9), 0.3),
            stand(1.0),
        ],
        [
            None,
            Some(vec![
                at(0.0, REST_R),
                shading(0.7),
                shading(3.3),
                at(secs, REST_R),
            ]),
        ],
        [Vec3::new(-0.5, -1.0, 0.3), Vec3::new(1.0, -0.3, 0.2)],
        &UPPER,
    )
}

/// The left forearm across the body, the hand loose at the right.
fn held_across(t: f32) -> Waypoint {
    let f = Vec3::new(1.0, -0.1, -0.25).normalize();
    open(t, Vec3::new(0.06, 1.08, -0.27), f, across(Vec3::NEG_Y, f))
}

/// The right hand palm down on the left forearm, `x` along it (from the elbow, about −0.15,
/// to the wrist, about 0.08), lifted `up` m off it.
fn brushing(t: f32, x: f32, up: f32) -> Waypoint {
    let f = Vec3::new(-0.2, -0.25, -1.0).normalize();
    open(
        t,
        Vec3::new(x, 1.15 + up, -0.17),
        f,
        across(Vec3::new(0.0, -1.0, -0.2), f),
    )
}

fn brush_sleeve(s: &Skeleton) -> AnimationClip {
    let secs = BRUSH_SLEEVE_SECS;
    let k = |t: f32| t / secs;
    let mut right = vec![at(0.0, REST_R)];
    for start in [0.6f32, 1.35] {
        right.extend([
            brushing(start, -0.12, 0.04),
            brushing(start + 0.1, -0.12, 0.0),
            brushing(start + 0.4, 0.1, 0.0),
            brushing(start + 0.55, 0.12, 0.05),
        ]);
    }
    right.push(at(secs, REST_R));
    let looking = |at: f32, w: f32| Key {
        at,
        spine: [0.0, -w, -3.0 * w, -18.0 * w],
        turn: [0.0, 0.0, -2.0 * w, -6.0 * w],
        ..Key::STAND
    };
    reach(
        s,
        BRUSH_SLEEVE,
        secs,
        false,
        vec![
            stand(0.0),
            looking(k(0.5), 1.0),
            looking(k(2.1), 1.0),
            stand(1.0),
        ],
        [
            Some(vec![
                at(0.0, REST_L),
                held_across(0.5),
                held_across(2.2),
                at(secs, REST_L),
            ]),
            Some(right),
        ],
        [Vec3::new(-0.8, -1.0, 0.1), Vec3::new(0.7, -0.6, 0.3)],
        &UPPER,
    )
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        look_around(s),
        roll_shoulders(s),
        rub_hands(s),
        shade_eyes(s),
        brush_sleeve(s),
    ]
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
    fn the_fidgets_reach_their_marks_and_keep_off_the_legs() {
        let s = super::super::skeleton();
        let cs = clips(&s);
        let clip = |n: &str| cs.iter().find(|c| c.name == n).unwrap();
        let near = |c: &AnimationClip, bone: &str, t: f32, want: Vec3| {
            let got = posed(&s, c, t)[s.bone(bone)].t;
            assert!(
                got.distance(want) < 0.05,
                "{} {bone} at {t}: {got} for {want}",
                c.name
            );
        };
        near(clip(SHADE_EYES), "hand_r", 2.0, shading(0.0).1);
        near(clip(RUB_HANDS), "hand_l", 0.55, rubbing(0.0, -1.0, 0.0).1);
        near(clip(RUB_HANDS), "hand_r", 0.55, rubbing(0.0, 1.0, 0.0).1);
        near(clip(BRUSH_SLEEVE), "hand_l", 1.5, held_across(0.0).1);
        near(
            clip(BRUSH_SLEEVE),
            "hand_r",
            0.7,
            brushing(0.0, -0.12, 0.0).1,
        );
        // The head turns well each way while looking around.
        let fwd = |t: f32| {
            let r = posed(&s, clip(LOOK_AROUND), t)[s.bone("head")].r;
            r * Vec3::NEG_Z
        };
        let (a, b) = (fwd(1.2), fwd(2.9));
        assert!(
            a.x * b.x < 0.0 && a.x.abs() > 0.4 && b.x.abs() > 0.4,
            "{a} {b}"
        );
        // The shoulders rise in the roll.
        let up = posed(&s, clip(ROLL_SHOULDERS), 0.5)[s.bone("upper_arm_r")]
            .t
            .y
            - posed(&s, clip(ROLL_SHOULDERS), 0.0)[s.bone("upper_arm_r")]
                .t
                .y;
        assert!(up > 0.02, "shoulders up {up}");
        // None of them keys the hips or the legs.
        for c in &cs {
            assert!(
                c.tracks.iter().all(|t| UPPER.contains(&t.bone.as_str())),
                "{}",
                c.name
            );
        }
    }
}
