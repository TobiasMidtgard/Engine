//! Fighting a fire ([`crate::brigade`] plays it): the bucket chain's hand-on, from one in the
//! line to the next, and beating flames out with a green bough.
//!
//! * `hand_on_bucket` ([`PASS_SECS`]) on one holding a full bucket, with `take_bucket` on the
//!   next in line on the same frame: they stand [`PASS_GAP`] apart facing each other (× each
//!   one's height / 1.8; NPC AI's bucket chains space them 1.3 to 1.9 m). Each steps in with
//!   the left foot and leans; the giver swings the bucket up by its bail, the taker's right
//!   fist closes on the bail beside the giver's, the giver lets go at [`BUCKET_HANDED_AT`]
//!   (event `handed`) and both step back, the taker with the bucket hanging at its side. The
//!   bucket ([`crate::tools`]) hangs from whichever fist has it.
//! * `beat_flames` (0 or 1, eased into [`BEATING_FLAMES`]): braced, a green bough swung up
//!   over the right shoulder in both hands and brought down on the ground [`BOUGH_AHEAD`] ahead,
//!   again and again (event `beat` at [`BOUGH_BEAT_AT`] of each [`BOUGH_SECS`]).
//! * Character frame, a 1.8 m body.

use super::market::{REST_L, REST_R, Waypoint, at, reach};
use super::search::{FEET, across, open, stand};
use super::town::ALL;
use super::water::layer;
use super::*;

pub const HAND_ON_BUCKET: &str = "hand_on_bucket";
pub const TAKE_BUCKET: &str = "take_bucket";
pub const PASS_SECS: f32 = 1.1;
pub const BUCKET_HANDED_AT: f32 = 0.52;
/// Between the two in a hand-on (m, × height / 1.8).
pub const PASS_GAP: f32 = 1.5;

pub const BEAT_FLAMES: &str = "beat_flames";
pub const BEATING_FLAMES: &str = "beating_flames";
pub const BOUGH_CLIP: &str = "beat_flames_loop";
pub const BOUGH_SECS: f32 = 1.25;
pub const BOUGH_BEAT_AT: f32 = 0.62;
/// Where the bough comes down (m ahead, on the ground).
pub const BOUGH_AHEAD: f32 = 1.15;

/// The hand-on's triggers: (the giver's, the taker's).
pub const PASS_TRIGGERS: (&str, &str) = (HAND_ON_BUCKET, TAKE_BUCKET);

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![hand_on(s), take(s), beat(s)]
}

/// A fist closed round something along `thumb`, the fingers toward `fingers`.
fn fist(t: f32, p: Vec3, thumb: Vec3, fingers: Vec3) -> Waypoint {
    let u = thumb.normalize();
    let f = across(fingers, u);
    (t, p - f * 0.085, f, u.cross(f))
}

/// The right fist round the bail of a bucket carried at the side (as `carry` holds it).
fn carried(t: f32) -> Waypoint {
    fist(
        t,
        Vec3::new(0.2, 0.83, -0.01),
        Vec3::new(0.0, 0.0, -1.0),
        Vec3::new(0.0, -1.0, 0.1),
    )
}

/// Where the giver's fist meets the taker's over the middle, in the giver's frame: the
/// giver's on the bail, and the taker's beside it (toward the giver's left).
const BAIL_AT: Vec3 = Vec3::new(0.06, 0.97, -0.75);
const BAIL_SIDE: f32 = 0.1;

/// The point `p` of the giver's frame in the taker's (facing it [`PASS_GAP`] away).
fn to_taker(p: Vec3) -> Vec3 {
    Vec3::new(-p.x, p.y, -(p.z + PASS_GAP))
}

/// Stepping in with the left foot by `w` (0..1), the right staying, the hips going forward
/// and the body leaning in; `lift` raises the stepping foot.
fn lunge(at: f32, w: f32, lift: f32, effort: f32) -> Key {
    let step = 0.34 * w;
    Key {
        at,
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.06 * w, -0.2 * w),
        pitch: -12.0 * w,
        spine: [-3.0 * w, -3.0 * w, -w, 2.0 * w],
        turn: [0.0, 4.0 * w, 4.0 * w, 2.0 * w],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.11, 0.08 + lift, -step)),
            Some(Vec3::new(0.11, 0.08, 0.02 * w)),
        ],
        effort,
        ..Key::STAND
    }
}

/// Handing a full bucket on: step in, swing it up and over, let go, step back.
fn hand_on(s: &Skeleton) -> AnimationClip {
    let secs = PASS_SECS;
    let ph = |t: f32| t / secs;
    let bail = fist(
        0.0,
        BAIL_AT,
        Vec3::new(-1.0, 0.0, 0.0),
        Vec3::new(0.0, -1.0, 0.35),
    );
    let right = vec![
        carried(0.0),
        fist(
            0.22,
            Vec3::new(0.16, 0.88, -0.34),
            Vec3::new(-0.6, 0.0, -0.8),
            Vec3::new(0.0, -1.0, 0.2),
        ),
        (0.4, bail.1, bail.2, bail.3),
        (BUCKET_HANDED_AT + 0.04, bail.1, bail.2, bail.3),
        // Let go: the hand opens and drops back to the side.
        open(
            0.75,
            Vec3::new(0.16, 0.95, -0.42),
            Vec3::new(0.0, -0.5, -1.0),
            Vec3::new(-0.6, -0.6, 0.0),
        ),
        at(secs, REST_R),
    ];
    reach(
        s,
        HAND_ON_BUCKET,
        secs,
        false,
        vec![
            stand(0.0),
            lunge(ph(0.18), 0.5, 0.08, 0.5),
            lunge(ph(0.38), 1.0, 0.0, 0.8),
            lunge(ph(0.6), 1.0, 0.0, 0.6),
            lunge(ph(0.85), 0.4, 0.07, 0.3),
            stand(1.0),
        ],
        [None, Some(right)],
        [Vec3::new(-0.8, -0.6, 0.0), Vec3::new(0.7, -0.7, 0.2)],
        &ALL,
    )
    .with_event(ph(BUCKET_HANDED_AT), "handed", Some("hand_r"))
}

/// Taking it: step in, the right hand reaching for the bail beside the giver's, close on it,
/// step back with it hanging at the side.
fn take(s: &Skeleton) -> AnimationClip {
    let secs = PASS_SECS;
    let ph = |t: f32| t / secs;
    let p = to_taker(BAIL_AT + Vec3::new(-BAIL_SIDE, 0.0, 0.0));
    let bail = fist(
        0.0,
        p,
        Vec3::new(-1.0, 0.0, 0.0),
        Vec3::new(0.0, -1.0, 0.35),
    );
    let right = vec![
        at(0.0, REST_R),
        open(
            0.3,
            p + Vec3::new(0.06, 0.08, 0.12),
            Vec3::new(0.0, -0.3, -1.0),
            Vec3::new(-0.7, -0.7, 0.0),
        ),
        (0.44, bail.1, bail.2, bail.3),
        (BUCKET_HANDED_AT + 0.06, bail.1, bail.2, bail.3),
        fist(
            0.82,
            Vec3::new(0.18, 0.88, -0.3),
            Vec3::new(-0.3, 0.0, -1.0),
            Vec3::new(0.0, -1.0, 0.2),
        ),
        carried(secs),
    ];
    reach(
        s,
        TAKE_BUCKET,
        secs,
        false,
        vec![
            stand(0.0),
            lunge(ph(0.16), 0.5, 0.08, 0.4),
            lunge(ph(0.4), 1.0, 0.0, 0.6),
            lunge(ph(0.62), 1.0, 0.0, 0.9),
            lunge(ph(0.88), 0.35, 0.07, 0.6),
            Key {
                effort: 0.4,
                plant: FEET,
                ..stand(1.0)
            },
        ],
        [None, Some(right)],
        [Vec3::new(-0.8, -0.6, 0.0), Vec3::new(0.7, -0.7, 0.2)],
        &ALL,
    )
    .with_event(ph(BUCKET_HANDED_AT), "handed", Some("hand_r"))
}

// ------------------------------------------------------------------------------ the bough

/// Beating at flames with a green bough: braced, raised over the right shoulder in both fists
/// (the right above, at the stick's middle), swung down so its leaves hit the ground ahead.
fn beat(s: &Skeleton) -> AnimationClip {
    let secs = BOUGH_SECS;
    let ph = |t: f32| t / secs;
    let braced = |at: f32, down: f32| Key {
        at,
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.1 - 0.12 * down, 0.04),
        pitch: -10.0 - 26.0 * down,
        spine: [
            2.0 - 6.0 * down,
            2.0 - 6.0 * down,
            3.0 - 4.0 * down,
            6.0 - 4.0 * down,
        ],
        turn: [0.0, -10.0 * (1.0 - down), -8.0 * (1.0 - down), 4.0 * down],
        leg: [[22.0, 8.0, 32.0, 0.0], [16.0, 8.0, 24.0, 0.0]],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.18, 0.08, -0.22)),
            Some(Vec3::new(0.18, 0.08, 0.14)),
        ],
        effort: 0.5 + 0.5 * down,
        ..Key::STAND
    };
    // The fists on the stick, thumbs along it toward the leaves: up over the right shoulder
    // (the leaves high behind), and down ahead (the leaves on the ground).
    let (up_l_at, up_r_at) = (Vec3::new(0.14, 1.4, -0.02), Vec3::new(0.22, 1.62, 0.08));
    let (down_l_at, down_r_at) = (Vec3::new(0.0, 0.82, -0.42), Vec3::new(0.04, 0.62, -0.62));
    let up = (up_r_at - up_l_at).normalize();
    let down = (down_r_at - down_l_at).normalize();
    let up_r = fist(0.0, up_r_at, up, Vec3::NEG_X);
    let up_l = fist(0.0, up_l_at, up, Vec3::X);
    let down_r = fist(0.0, down_r_at, down, Vec3::NEG_X);
    let down_l = fist(0.0, down_l_at, down, Vec3::X);
    let left_palm = |w: Waypoint| (w.0, w.1, w.2, -w.3);
    let path = |up: Waypoint, down: Waypoint, left: bool| {
        let fix = |w: Waypoint| if left { left_palm(w) } else { w };
        vec![
            fix((0.0, up.1, up.2, up.3)),
            fix((0.38, up.1, up.2, up.3)),
            fix((BOUGH_BEAT_AT, down.1, down.2, down.3)),
            fix((0.82, down.1, down.2, down.3)),
            fix((secs, up.1, up.2, up.3)),
        ]
    };
    let keys = vec![
        braced(0.0, 0.0),
        braced(ph(0.38), 0.0),
        braced(ph(BOUGH_BEAT_AT), 1.0),
        braced(ph(0.82), 0.9),
        braced(1.0, 0.0),
    ];
    let _ = (REST_L, REST_R);
    reach(
        s,
        BOUGH_CLIP,
        secs,
        true,
        keys,
        [
            Some(path(up_l, down_l, true)),
            Some(path(up_r, down_r, false)),
        ],
        [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.8, -0.5, 0.2)],
        &ALL,
    )
    .with_event(ph(BOUGH_BEAT_AT), "beat", Some("hand_r"))
}

/// Beating the flames over everything else the body does.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    layer(base, BOUGH_CLIP, &["hips"], BEATING_FLAMES)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;

    fn posed(s: &Skeleton, name: &str, t: f32) -> Vec<Xf> {
        let clip = clips(s).into_iter().find(|c| c.name == name).unwrap();
        let mut local = s.rest.clone();
        clip.sample(t, &ClipBinding::new(&clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    fn fist_of(s: &Skeleton, m: &[Xf]) -> Vec3 {
        let h = m[s.bone("hand_r")];
        h.t + h.r * Vec3::new(0.0, -0.085, 0.0)
    }

    #[test]
    fn both_fists_meet_on_the_bail() {
        let s = super::super::skeleton();
        let t = BUCKET_HANDED_AT;
        let giver = fist_of(&s, &posed(&s, HAND_ON_BUCKET, t));
        let taker = fist_of(&s, &posed(&s, TAKE_BUCKET, t));
        // The taker's fist in the giver's frame.
        let taker = Vec3::new(-taker.x, taker.y, -taker.z - PASS_GAP);
        assert!(giver.distance(BAIL_AT) < 0.07, "giver's fist {giver}");
        let want = BAIL_AT - Vec3::X * BAIL_SIDE;
        assert!(taker.distance(want) < 0.07, "taker's fist {taker}");
    }

    #[test]
    fn the_bough_comes_down_ahead() {
        let s = super::super::skeleton();
        let low = fist_of(&s, &posed(&s, BOUGH_CLIP, BOUGH_BEAT_AT));
        let high = fist_of(&s, &posed(&s, BOUGH_CLIP, 0.2));
        assert!(low.z < -0.5 && low.y < 0.8, "down at {low}");
        assert!(high.y > 1.5, "up at {high}");
    }
}
