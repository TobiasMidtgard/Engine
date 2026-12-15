//! Limewashing a house front ([`crate::limewash`] plays it): a long-handled brush worked up and
//! down the wall from the knees to over the head, the bucket carried out and in on the right,
//! set down by the feet, the brush dipped in it and the bucket taken up again.
//!
//! * The game's params (0 or 1): `limewash` eases [`LIMEWASHING`], the strokes from the spine
//!   up over whatever the legs do (standing, or stepping slowly along the wall); the wall is
//!   [`WALL_OUT`] ahead. `carry_bucket` eases [`CARRYING_BUCKET`], the right arm only: the
//!   bucket at arm's length with the brush standing in it, the legs and the left arm walking.
//! * Triggers: `set_down_bucket` ([`SET_DOWN_BUCKET_SECS`]: squat and stand the bucket at
//!   [`BUCKET_AT`], event `bucket_down` at [`BUCKET_DOWN_AT`], then draw the brush out of it
//!   and come up ready), `dip_brush` / `dip_brush_left` ([`DIP_SECS`]: the bucket at
//!   [`DIP_BUCKET_AT`], to the right or mirrored to the left; event `brush_dipped` at
//!   [`DIPPED_AT`]), `take_up_bucket` ([`TAKE_UP_BUCKET_SECS`]: the brush stood back in the
//!   bucket at [`BUCKET_AT`], the bucket lifted by its bail, event `bucket_up` at
//!   [`BUCKET_UP_AT`]).
//! * Character frame, a 1.8 m body (the game scales by height / 1.8). The brush's head is
//!   [`BRUSH_REACH`] along the handle from the right fist; the bucket is the well's pail
//!   ([`super::PAIL_RADIUS`], [`super::PAIL_HEIGHT`]).

use super::market::{REST_L, UPPER, Waypoint, at, lean, reach};
use super::town::ALL;
use super::water::layer;
use super::*;

/// The game's params.
pub const LIMEWASH: &str = "limewash";
pub const CARRY_BUCKET: &str = "carry_bucket";
/// Their layers' weights (this module's, eased toward the game's).
pub const LIMEWASHING: &str = "limewashing";
pub const CARRYING_BUCKET: &str = "carrying_bucket";

pub const LIMEWASH_CLIP: &str = "limewash_strokes";
/// One loop of strokes: two up and down high on the wall, two at the middle, two low (s).
pub const LIMEWASH_SECS: f32 = 7.2;
pub const CARRY_BUCKET_CLIP: &str = "carry_lime_bucket";
pub const SET_DOWN_BUCKET_CLIP: &str = "set_down_bucket";
pub const SET_DOWN_BUCKET_SECS: f32 = 2.0;
/// When the bucket stands on the ground and is let go, and when the brush is in the hand.
pub const BUCKET_DOWN_AT: f32 = 0.8;
pub const BRUSH_OUT_AT: f32 = 1.2;
pub const DIP_CLIPS: [&str; 2] = ["dip_brush", "dip_brush_left"];
pub const DIP_SECS: f32 = 2.2;
pub const DIPPED_AT: f32 = 0.8;
pub const TAKE_UP_BUCKET_CLIP: &str = "take_up_bucket";
pub const TAKE_UP_BUCKET_SECS: f32 = 2.0;
/// When the brush is stood back in the bucket, and when the bucket leaves the ground.
pub const BRUSH_IN_AT: f32 = 0.55;
pub const BUCKET_UP_AT: f32 = 1.05;

/// How far ahead the wall is (from the root, m).
pub const WALL_OUT: f32 = 0.62;
/// From the right fist along the handle to the middle of the brush's head (m); the handle
/// runs on [`BRUSH_BUTT`] behind the fist.
pub const BRUSH_REACH: f32 = 0.7;
pub const BRUSH_BUTT: f32 = 0.1;
/// The head's width across the wall (m).
pub const BRUSH_WIDTH: f32 = 0.18;
/// The bucket's foot by the right foot (set down and taken up), and where it stands when the
/// brush is dipped (to the right; mirrored for `dip_brush_left`).
pub const BUCKET_AT: Vec3 = Vec3::new(0.3, 0.0, -0.1);
pub const DIP_BUCKET_AT: Vec3 = Vec3::new(0.55, 0.0, -0.32);

/// The left hand's grip, this far up the handle from the right.
const LEFT_ALONG: f32 = 0.3;
/// The head's middle off the wall (the bristles' half depth).
const OFF_WALL: f32 = 0.06;

fn fist(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    let pm = (palm - f * palm.dot(f)).normalize();
    (t, p - f * 0.085, f, pm)
}

/// `v` with its part along `u` taken out, normalized.
fn across(v: Vec3, u: Vec3) -> Vec3 {
    (v - u * v.dot(u)).normalize()
}

/// The right fist round the handle at `grip`, the handle running toward `u` (the head), and
/// the left fist [`LEFT_ALONG`] further up it. The right palm faces left and the left palm
/// right, the thumbs toward the head (the right hand's handle axis is its thumb).
fn hands_on(t: f32, grip: Vec3, u: Vec3) -> (Waypoint, Waypoint) {
    let u = u.normalize();
    let pr = across(Vec3::NEG_X, u);
    let pl = across(Vec3::X, u);
    (
        fist(t, grip + u * LEFT_ALONG, u.cross(pl), pl),
        fist(t, grip, pr.cross(u), pr),
    )
}

/// Both hands on the brush with its head on the wall at (`x`, `head_y`) and the right fist at
/// `grip_y`: the fist as far back from the wall as the handle's slope puts it.
fn on_wall(t: f32, x: f32, head_y: f32, grip_y: f32) -> (Waypoint, Waypoint) {
    let head = Vec3::new(x, head_y, -WALL_OUT + OFF_WALL);
    let rise = ((head_y - grip_y) / BRUSH_REACH).clamp(-1.0, 1.0);
    let back = (1.0 - rise * rise).max(0.0).sqrt();
    let grip = Vec3::new(x, grip_y, head.z + back * BRUSH_REACH);
    hands_on(t, grip, head - grip)
}

/// Where the brush's head is at the top of a high stroke, and the fist under it: the pose
/// the strokes start from, and the set-down and the dips end on.
const READY: (f32, f32, f32) = (0.18, 2.25, 1.6);

fn ready(t: f32) -> (Waypoint, Waypoint) {
    on_wall(t, READY.0, READY.1, READY.2)
}

/// The brush standing in the bucket at `foot` (its head in the lime, the handle up): where
/// the right fist takes it or lets it go.
fn brush_in_bucket(t: f32, foot: Vec3) -> Waypoint {
    let grip = foot + Vec3::new(0.0, 0.14 + BRUSH_REACH, 0.0);
    hands_on(t, grip, Vec3::NEG_Y).1
}

/// The bucket's bail in the right fist, the bucket standing at `foot` (wrist, fingers, palm).
fn bail_at(foot: Vec3) -> (Vec3, Vec3, Vec3) {
    (
        foot + Vec3::new(0.0, PAIL_HEIGHT + PAIL_BELOW_FIST + 0.085, 0.0),
        Vec3::NEG_Y,
        Vec3::NEG_X,
    )
}

/// The bucket at arm's length at the right side, a little out (wrist, fingers, palm).
const BUCKET_CARRIED: (Vec3, Vec3, Vec3) = (
    Vec3::new(0.27, 0.9, -0.02),
    Vec3::new(0.06, -1.0, 0.0),
    Vec3::NEG_X,
);

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        strokes(s),
        carry(s),
        set_down(s),
        dip(s, false),
        dip(s, true),
        take_up(s),
    ]
}

/// Up and down the wall in three bands: high with the handle sloping up from the fists, the
/// middle with the fists low at the hip, then low with the handle turned to slope down from
/// the fists, the brush swept back up the middle to start again. The head stays on the wall.
fn strokes(s: &Skeleton) -> AnimationClip {
    let secs = LIMEWASH_SECS;
    let k = |t: f32| t / secs;
    // (t, x, head height, fist height)
    let path: [(f32, f32, f32, f32); 15] = [
        (0.0, READY.0, READY.1, READY.2),
        (0.6, 0.18, 1.62, 1.15),
        (1.2, 0.22, 2.25, 1.6),
        (1.8, 0.22, 1.62, 1.15),
        (2.2, 0.26, 1.5, 1.0),
        (2.8, 0.26, 1.05, 0.75),
        (3.4, 0.3, 1.5, 1.0),
        (4.0, 0.3, 1.05, 0.75),
        // The handle level, the fists drawn back to the hip, and turned to slope down.
        (4.35, 0.28, 1.2, 1.2),
        (4.7, 0.24, 0.95, 1.2),
        (5.3, 0.24, 0.45, 0.92),
        (5.9, 0.2, 0.95, 1.2),
        (6.5, 0.2, 0.45, 0.92),
        (6.85, 0.2, 1.35, 1.35),
        (secs, READY.0, READY.1, READY.2),
    ];
    let (l, r): (Vec<_>, Vec<_>) = path.iter().map(|&(t, x, h, g)| on_wall(t, x, h, g)).unzip();
    let high = |at: f32| lean(at, [3.0, 3.0, 2.0, 8.0]);
    let mid = |at: f32| lean(at, [-4.0, -3.0, 0.0, -4.0]);
    let low = |at: f32| lean(at, [-18.0, -12.0, 0.0, -16.0]);
    reach(
        s,
        LIMEWASH_CLIP,
        secs,
        true,
        vec![
            high(0.0),
            high(k(1.9)),
            mid(k(2.4)),
            mid(k(4.0)),
            low(k(4.8)),
            low(k(6.5)),
            high(1.0),
        ],
        [Some(l), Some(r)],
        [Vec3::new(-0.6, -0.7, 0.3), Vec3::new(0.8, -0.6, 0.2)],
        &UPPER,
    )
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("effort", 37, move |ph| {
        // Pressing on the down strokes.
        let t = (ph * secs) % 1.2;
        if t < 0.6 { 0.25 } else { 0.45 }
    })
}

/// The bucket at arm's length on the right, swinging a little with the walk.
fn carry(s: &Skeleton) -> AnimationClip {
    let secs = 1.0;
    let swing = |t: f32, dz: f32| {
        (
            t,
            BUCKET_CARRIED.0 + Vec3::new(0.0, 0.0, dz),
            BUCKET_CARRIED.1,
            BUCKET_CARRIED.2,
        )
    };
    reach(
        s,
        CARRY_BUCKET_CLIP,
        secs,
        true,
        vec![
            lean(0.0, [1.0, 1.0, 0.0, -2.0]),
            lean(1.0, [1.0, 1.0, 0.0, -2.0]),
        ],
        [
            None,
            Some(vec![swing(0.0, 0.02), swing(0.5, -0.02), swing(secs, 0.02)]),
        ],
        [Vec3::new(-0.4, -0.3, 1.0), Vec3::new(0.5, -0.3, 1.0)],
        &UPPER,
    )
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("effort", 2, |_| 0.3)
}

/// Squatting, the knees apart, the trunk leaned toward `side` (+1 right).
fn squat(at: f32, side: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.04 * side, 0.6, 0.12),
        pitch: -30.0,
        yaw: -12.0 * side,
        spine: [-8.0, -6.0, 4.0, -10.0],
        leg: [[85.0, 12.0, 112.0, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.17, 0.08, -0.02)),
            Some(Vec3::new(0.17, 0.08, -0.02)),
        ],
        knee: [Vec3::new(-0.4, 0.0, -1.0), Vec3::new(0.4, 0.0, -1.0)],
        effort: 0.4,
        ..Key::STAND
    }
}

fn stand(at: f32) -> Key {
    Key { at, ..Key::STAND }
}

/// The left hand on the left knee while squatting.
const ON_KNEE: (Vec3, Vec3, Vec3) = (
    Vec3::new(-0.2, 0.62, -0.3),
    Vec3::new(0.0, -0.6, -0.8),
    Vec3::NEG_Y,
);

/// Setting the bucket down: squat and stand it by the right foot, let go, take the brush by
/// its handle out of it and come up with both hands on it, ready at the top of the wall.
fn set_down(s: &Skeleton) -> AnimationClip {
    let secs = SET_DOWN_BUCKET_SECS;
    let k = |t: f32| t / secs;
    let (ready_l, ready_r) = ready(secs);
    let right: Vec<Waypoint> = vec![
        at(0.0, BUCKET_CARRIED),
        at(0.7, bail_at(BUCKET_AT)),
        at(BUCKET_DOWN_AT + 0.1, bail_at(BUCKET_AT)),
        brush_in_bucket(BRUSH_OUT_AT, BUCKET_AT),
        brush_in_bucket(1.4, BUCKET_AT + Vec3::Y * 0.35),
        ready_r,
    ];
    let left: Vec<Waypoint> = vec![
        at(0.0, REST_L),
        at(0.7, ON_KNEE),
        at(BUCKET_DOWN_AT + 0.15, ON_KNEE),
        at(1.45, REST_L),
        ready_l,
    ];
    reach(
        s,
        SET_DOWN_BUCKET_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            squat(k(0.7), 1.0),
            squat(k(BUCKET_DOWN_AT + 0.1), 1.0),
            stand(k(1.35)),
            Key {
                spine: [3.0, 3.0, 2.0, 8.0],
                ..stand(1.0)
            },
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.6, -0.4, 0.6), Vec3::new(0.7, -0.4, 0.5)],
        &ALL,
    )
    .with_event(k(BUCKET_DOWN_AT), "bucket_down", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, |_| 1.0)
}

/// Leaned down toward the bucket at the side (`side` +1 right): to the right the trunk tips
/// over to that side, the right arm hanging down to it; to the left it turns and bends so the
/// right arm reaches across the body.
fn toward(at: f32, side: f32, deep: f32) -> Key {
    let (hips, pitch, yaw, roll) = if side > 0.0 {
        (Vec3::new(0.05, -0.04, 0.03), -14.0, -6.0, -16.0)
    } else {
        (Vec3::new(-0.03, -0.07, 0.07), -26.0, 32.0, 10.0)
    };
    Key {
        at,
        hips: Vec3::new(0.0, HIPS_HEIGHT, 0.0) + hips * deep,
        pitch: pitch * deep,
        yaw: yaw * deep,
        roll: roll * deep,
        spine: [-8.0 * deep, -6.0 * deep, 0.0, -14.0 * deep],
        leg: [[16.0, 6.0, 20.0, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.15, 0.08, 0.0)),
            Some(Vec3::new(0.15, 0.08, 0.0)),
        ],
        knee: [Vec3::new(-0.15, 0.0, -1.0), Vec3::new(0.15, 0.0, -1.0)],
        ..Key::STAND
    }
}

/// Dipping the brush: the left hand lets go, the right swings the head down into the bucket
/// standing beside the feet (to the right, or across to the left), works it in the lime,
/// wipes it on the rim and brings it back up to the top of the wall, both hands on.
fn dip(s: &Skeleton, left_side: bool) -> AnimationClip {
    let secs = DIP_SECS;
    let k = |t: f32| t / secs;
    let side = if left_side { -1.0 } else { 1.0 };
    let foot = Vec3::new(DIP_BUCKET_AT.x * side, DIP_BUCKET_AT.y, DIP_BUCKET_AT.z);
    // The fist over the bucket with the handle hanging down into it, its head `deep` above
    // the bucket's foot, leaned `lean` off the plumb toward the body.
    let over = |t: f32, deep: f32, lean: f32| {
        let head = foot + Vec3::new(0.0, deep, 0.0);
        let u = Vec3::new(lean * side, -1.0, 0.0).normalize();
        hands_on(t, head - u * BRUSH_REACH, u).1
    };
    let (ready_l, ready_r) = ready(secs);
    let (start_l, start_r) = ready(0.0);
    let right: Vec<Waypoint> = vec![
        start_r,
        over(0.5, PAIL_HEIGHT + 0.12, 0.1),
        over(DIPPED_AT, 0.12, 0.1),
        over(1.0, 0.15, -0.05),
        // Wiped on the far rim.
        over(1.25, PAIL_HEIGHT - 0.02, -0.18),
        over(1.45, PAIL_HEIGHT + 0.15, 0.05),
        ready_r,
    ];
    let mut left: Vec<Waypoint> = vec![start_l, at(0.4, REST_L), at(1.6, REST_L), ready_l];
    if left_side {
        // Across the body, so the left hand steadies on the left thigh.
        left[1] = at(0.4, ON_KNEE);
        left[2] = at(1.6, ON_KNEE);
    }
    reach(
        s,
        DIP_CLIPS[left_side as usize],
        secs,
        false,
        vec![
            stand(0.0),
            toward(k(0.5), side, 0.8),
            toward(k(DIPPED_AT), side, 1.0),
            toward(k(1.25), side, 1.0),
            toward(k(1.5), side, 0.7),
            Key {
                spine: [3.0, 3.0, 2.0, 8.0],
                ..stand(1.0)
            },
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.6, -0.5, 0.5), Vec3::new(0.8, -0.4, 0.3)],
        &ALL,
    )
    .with_event(k(DIPPED_AT), "brush_dipped", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, |_| 1.0)
}

/// Taking the bucket up: the brush stood back in the bucket by the right foot, a squat, the
/// bail taken in the right fist and the bucket lifted to the side.
fn take_up(s: &Skeleton) -> AnimationClip {
    let secs = TAKE_UP_BUCKET_SECS;
    let k = |t: f32| t / secs;
    let right: Vec<Waypoint> = vec![
        brush_in_bucket(0.0, BUCKET_AT + Vec3::new(-0.05, 0.3, -0.1)),
        brush_in_bucket(BRUSH_IN_AT, BUCKET_AT),
        at(BUCKET_UP_AT - 0.1, bail_at(BUCKET_AT)),
        at(BUCKET_UP_AT, bail_at(BUCKET_AT)),
        at(1.5, bail_at(BUCKET_AT + Vec3::new(-0.02, 0.35, 0.05))),
        at(secs, BUCKET_CARRIED),
    ];
    let left: Vec<Waypoint> = vec![
        at(0.0, REST_L),
        at(0.85, ON_KNEE),
        at(1.3, ON_KNEE),
        at(secs, REST_L),
    ];
    reach(
        s,
        TAKE_UP_BUCKET_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            toward(k(BRUSH_IN_AT), 1.0, 0.5),
            squat(k(BUCKET_UP_AT - 0.1), 1.0),
            squat(k(BUCKET_UP_AT + 0.05), 1.0),
            stand(1.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.6, -0.4, 0.6), Vec3::new(0.7, -0.4, 0.5)],
        &ALL,
    )
    .with_event(k(BUCKET_UP_AT), "bucket_up", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("effort", 21, move |ph| {
        if ph * secs > BUCKET_UP_AT { 0.5 } else { 0.2 }
    })
}

/// The strokes from the spine up and the bucket on the right arm alone.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let base = layer(base, LIMEWASH_CLIP, &["spine"], LIMEWASHING);
    layer(base, CARRY_BUCKET_CLIP, &["clavicle_r"], CARRYING_BUCKET)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_brush_reaches_from_the_knees_to_over_the_head_without_leaving_the_wall() {
        for &(x, h, g) in &[(0.2, 2.25, 1.6), (0.24, 1.05, 0.75), (0.2, 0.5, 1.05)] {
            let (_, r) = on_wall(0.0, x, h, g);
            // Back from the wrist to the fist's grip, then along the thumb to the head.
            let grip = r.1 + r.2 * 0.085;
            let thumb = r.2.cross(r.3);
            let head = grip + thumb * BRUSH_REACH;
            assert!((head.z - (-WALL_OUT + OFF_WALL)).abs() < 1e-3, "{head}");
            assert!((head.y - h).abs() < 1e-3, "{head}");
            // The fist stays where an arm can hold it.
            assert!(grip.z > -0.45 && grip.z < 0.2, "{grip}");
        }
    }
}
