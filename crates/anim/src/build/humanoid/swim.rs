//! Swimming ([`crate::swim`] sets these from the movement contract): treading water upright,
//! breaststroke and the front crawl, each a loop of the whole body.
//!
//! * [`SWIM`] (0 or 1; set from a [`LocomotionMode::Swim`](engine_world::LocomotionMode)
//!   state, or by the game for a body it moves itself) puts the body in the water (`swim`)
//!   from whatever it was doing, and dropping it walks again.
//! * In the water, `speed` (m/s) picks the stroke: treading water still, breaststroke from
//!   [`BREASTSTROKE_FROM`], the crawl from [`CRAWL_FROM`] (a sprint).
//! * The root is where the movement module floats it: the waterline [`WATERLINE`] above it
//!   (the body's middle [`FLOAT_DEPTH`] of its height under the surface). Treading, the
//!   shoulders are at the surface; swimming, the body lies along it just under, ahead of the
//!   root, the head up out of it to breathe.
//! * Character frame, a 1.8 m body.

use super::market::{Waypoint, at, reach};
use super::town::ALL;
use super::*;

pub const SWIM: &str = "swim";
/// The swimming state.
pub const SWIMMING: &str = "swimming";
pub const TREAD_WATER: &str = "tread_water";
pub const BREASTSTROKE: &str = "breaststroke";
pub const FRONT_CRAWL: &str = "front_crawl";
pub const TREAD_WATER_SECS: f32 = 1.6;
pub const BREASTSTROKE_SECS: f32 = 1.5;
pub const FRONT_CRAWL_SECS: f32 = 1.3;
/// Speeds (m/s) the strokes start at.
pub const BREASTSTROKE_FROM: f32 = 0.5;
pub const CRAWL_FROM: f32 = 2.4;
/// The body's middle under the surface as a share of its height (the movement module's).
pub const FLOAT_DEPTH: f32 = 0.12;
/// The surface above the root for a 1.8 m body, m.
pub const WATERLINE: f32 = 0.9 + FLOAT_DEPTH * 1.8;

const SAMPLES: usize = 24;
/// Swimming, the hips lie this far behind the root (the body along the surface over it).
const LYING_HIPS_Z: f32 = 0.22;
const TAU: f32 = std::f32::consts::TAU;

/// A smooth 0..1..0 bump between `a` and `b` (phases), peaking halfway.
fn hump(u: f32, a: f32, b: f32) -> f32 {
    if u <= a || u >= b {
        return 0.0;
    }
    (std::f32::consts::PI * (u - a) / (b - a)).sin().powi(2)
}

/// Linear through `(phase, value)` points (a loop: the last should equal the first).
fn through(u: f32, pts: &[(f32, f32)]) -> f32 {
    for w in pts.windows(2) {
        let ((a, va), (b, vb)) = (w[0], w[1]);
        if u <= b {
            let t = ((u - a) / (b - a).max(1e-4)).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            return va + (vb - va) * t;
        }
    }
    pts.last().map_or(0.0, |p| p.1)
}

fn through3(u: f32, pts: &[(f32, Vec3)]) -> Vec3 {
    Vec3::new(
        through(u, &pts.iter().map(|p| (p.0, p.1.x)).collect::<Vec<_>>()),
        through(u, &pts.iter().map(|p| (p.0, p.1.y)).collect::<Vec<_>>()),
        through(u, &pts.iter().map(|p| (p.0, p.1.z)).collect::<Vec<_>>()),
    )
}

/// A hand at `p` with its fingers along `f` and palm facing `palm` (made square to `f`),
/// mirrored for the left hand (`side` −1).
fn hand(t: f32, side: f32, p: Vec3, f: Vec3, palm: Vec3) -> Waypoint {
    let m = Vec3::new(side, 1.0, 1.0);
    let f = (f * m).normalize();
    let palm = palm * m;
    let palm = (palm - f * palm.dot(f)).normalize();
    at(t, (p * m, f, palm))
}

/// Sample a loop of `secs` from a key at phase `u` and the right hand's waypoint at `u` (the
/// left the same half a loop on, or mirrored at once when `together`).
#[allow(clippy::too_many_arguments)]
fn stroke(
    s: &Skeleton,
    name: &str,
    secs: f32,
    key: impl Fn(f32) -> Key,
    right: impl Fn(f32) -> (Vec3, Vec3, Vec3),
    together: bool,
    elbows: [Vec3; 2],
) -> AnimationClip {
    let n = SAMPLES;
    let keys = (0..=n)
        .map(|i| {
            let u = i as f32 / n as f32;
            Key {
                at: u,
                ..key(u % 1.0)
            }
        })
        .collect();
    let path = |side: f32| {
        (0..=n)
            .map(|i| {
                let u = i as f32 / n as f32;
                let v = if together || side > 0.0 {
                    u
                } else {
                    (u + 0.5) % 1.0
                };
                let (p, f, palm) = right(v % 1.0);
                hand(u * secs, side, p, f, palm)
            })
            .collect::<Vec<_>>()
    };
    reach(
        s,
        name,
        secs,
        true,
        keys,
        [Some(path(-1.0)), Some(path(1.0))],
        elbows,
        &ALL,
    )
    // Afloat, not standing: the feet aren't put on whatever ground is under them.
    .with_curve("floor", 2, |_| 1.0)
}

/// Upright with the shoulders at the surface: the legs pedalling in turn (an eggbeater), the
/// hands sculling flat just under the water before the chest, the head up.
fn tread_water(s: &Skeleton) -> AnimationClip {
    let key = |u: f32| {
        let c = (TAU * u).sin();
        let c2 = (TAU * u + std::f32::consts::PI).sin();
        Key {
            // Sat back in the water as in a chair, the knees up and wide, each shin circling.
            hips: Vec3::new(0.0, WATERLINE - 0.36 + 0.015 * (TAU * 2.0 * u).sin(), 0.04),
            pitch: 10.0,
            spine: [-6.0, -6.0, 2.0, 4.0],
            leg: [
                [78.0 + 12.0 * c, 28.0 + 6.0 * c2, 88.0 + 28.0 * c, 14.0],
                [78.0 + 12.0 * c2, 28.0 + 6.0 * c, 88.0 + 28.0 * c2, 14.0],
            ],
            plant: [None; 4],
            knee: [Vec3::new(-0.6, 0.0, -1.0), Vec3::new(0.6, 0.0, -1.0)],
            effort: 0.35,
            ..Key::STAND
        }
    };
    let right = |u: f32| {
        // A flat figure of eight, in and out, the palm tilting to press the water each way.
        let a = TAU * u;
        let p = Vec3::new(
            0.33 + 0.09 * a.sin(),
            WATERLINE - 0.12 + 0.02 * (2.0 * a).sin(),
            -0.3 + 0.05 * (2.0 * a).cos(),
        );
        let tilt = a.cos();
        (
            p,
            Vec3::new(0.5, -0.1, -1.0),
            Vec3::new(-0.45 * tilt, -1.0, 0.0),
        )
    };
    stroke(
        s,
        TREAD_WATER,
        TREAD_WATER_SECS,
        key,
        right,
        false,
        [Vec3::new(-1.0, -0.4, 0.2), Vec3::new(1.0, -0.4, 0.2)],
    )
}

/// Breaststroke: a glide with the arms out ahead, then the hands sweep out and in under the
/// chest as the head and shoulders rise to breathe, the heels draw up with the knees apart
/// and whip round and together as the hands shoot forward again.
fn breaststroke(s: &Skeleton) -> AnimationClip {
    let key = |u: f32| {
        // How far up the shoulders come to breathe, and the kick's draw and whip.
        let breathe = hump(u, 0.08, 0.6);
        let draw = through(
            u,
            &[
                (0.0, 0.0),
                (0.3, 0.0),
                (0.5, 1.0),
                (0.58, 0.55),
                (0.66, 0.0),
                (1.0, 0.0),
            ],
        );
        let wide = through(
            u,
            &[
                (0.0, 0.0),
                (0.38, 0.3),
                (0.52, 1.0),
                (0.6, 0.8),
                (0.68, 0.0),
                (1.0, 0.0),
            ],
        );
        Key {
            hips: Vec3::new(0.0, WATERLINE - 0.1 - 0.03 * breathe, LYING_HIPS_Z),
            pitch: -84.0 + 16.0 * breathe,
            spine: [
                4.0 + 4.0 * breathe,
                4.0 + 6.0 * breathe,
                10.0 + 22.0 * breathe,
                8.0 + 18.0 * breathe,
            ],
            leg: [
                [
                    6.0 + 60.0 * draw,
                    6.0 + 30.0 * wide,
                    6.0 + 104.0 * draw,
                    -30.0 + 45.0 * draw,
                ],
                [
                    6.0 + 60.0 * draw,
                    6.0 + 30.0 * wide,
                    6.0 + 104.0 * draw,
                    -30.0 + 45.0 * draw,
                ],
            ],
            plant: [None; 4],
            knee: [Vec3::new(-0.4, -1.0, 0.0), Vec3::new(0.4, -1.0, 0.0)],
            effort: 0.3 + 0.4 * breathe,
            ..Key::STAND
        }
    };
    let right = |u: f32| {
        let (w, sz) = (WATERLINE, LYING_HIPS_Z - 0.46);
        let p = through3(
            u,
            &[
                (0.0, Vec3::new(0.1, w - 0.07, sz - 0.56)),
                (0.12, Vec3::new(0.2, w - 0.08, sz - 0.54)),
                (0.26, Vec3::new(0.45, w - 0.16, sz - 0.36)),
                (0.4, Vec3::new(0.15, w - 0.26, sz - 0.08)),
                (0.5, Vec3::new(0.06, w - 0.1, sz - 0.14)),
                (0.62, Vec3::new(0.08, w - 0.05, sz - 0.46)),
                (0.75, Vec3::new(0.1, w - 0.07, sz - 0.56)),
                (1.0, Vec3::new(0.1, w - 0.07, sz - 0.56)),
            ],
        );
        // Palms down in the glide, turned out to sweep, back and in to scoop, together to
        // shoot forward.
        let palm = through3(
            u,
            &[
                (0.0, Vec3::new(0.0, -1.0, 0.0)),
                (0.14, Vec3::new(1.0, -0.6, 0.2)),
                (0.28, Vec3::new(0.6, -0.4, 1.0)),
                (0.4, Vec3::new(-0.8, -0.2, 0.6)),
                (0.5, Vec3::new(-1.0, 0.0, 0.0)),
                (0.62, Vec3::new(-0.4, -1.0, 0.0)),
                (0.75, Vec3::new(0.0, -1.0, 0.0)),
                (1.0, Vec3::new(0.0, -1.0, 0.0)),
            ],
        );
        let f = through3(
            u,
            &[
                (0.0, Vec3::new(0.0, 0.0, -1.0)),
                (0.26, Vec3::new(0.3, -0.3, -1.0)),
                (0.4, Vec3::new(-0.3, -0.2, -1.0)),
                (0.5, Vec3::new(0.0, 0.2, -1.0)),
                (0.75, Vec3::new(0.0, 0.0, -1.0)),
                (1.0, Vec3::new(0.0, 0.0, -1.0)),
            ],
        );
        (p, f, palm)
    };
    stroke(
        s,
        BREASTSTROKE,
        BREASTSTROKE_SECS,
        key,
        right,
        true,
        [Vec3::new(-1.0, 0.0, -0.4), Vec3::new(1.0, 0.0, -0.4)],
    )
}

/// The crawl: each arm in turn reaches in ahead, pulls down and back under the body past the
/// hip and comes forward over the water elbow high; the body rolls toward the pulling arm,
/// the legs flutter six beats a stroke and the head turns to the right for a breath as the
/// right arm comes out.
fn front_crawl(s: &Skeleton) -> AnimationClip {
    let key = |u: f32| {
        // Rolled toward the arm under the body: the right pulls in the loop's first half.
        let roll = (TAU * u).sin();
        let breathe = hump(u, 0.32, 0.72);
        let beat = |off: f32| (TAU * 3.0 * u + off).sin();
        Key {
            hips: Vec3::new(0.0, WATERLINE - 0.08, LYING_HIPS_Z),
            pitch: -86.0,
            roll: -14.0 * roll,
            spine: [2.0, 2.0, 6.0 + 6.0 * breathe, 4.0],
            turn: [-6.0 * roll, -8.0 * roll, -20.0 * breathe, -55.0 * breathe],
            leg: [
                [
                    4.0 + 12.0 * beat(0.0),
                    4.0,
                    12.0 + 14.0 * beat(0.6).max(0.0),
                    -40.0,
                ],
                [
                    4.0 + 12.0 * beat(std::f32::consts::PI),
                    4.0,
                    12.0 + 14.0 * beat(std::f32::consts::PI + 0.6).max(0.0),
                    -40.0,
                ],
            ],
            plant: [None; 4],
            knee: [Vec3::new(0.0, -1.0, 0.0), Vec3::new(0.0, -1.0, 0.0)],
            effort: 0.55,
            ..Key::STAND
        }
    };
    let right = |u: f32| {
        let (w, sz) = (WATERLINE, LYING_HIPS_Z - 0.46);
        let p = through3(
            u,
            &[
                (0.0, Vec3::new(0.12, w - 0.08, sz - 0.56)),
                (0.14, Vec3::new(0.1, w - 0.3, sz - 0.42)),
                (0.3, Vec3::new(0.06, w - 0.44, sz - 0.08)),
                (0.46, Vec3::new(0.2, w - 0.22, sz + 0.42)),
                (0.56, Vec3::new(0.3, w + 0.06, sz + 0.36)),
                (0.72, Vec3::new(0.36, w + 0.26, sz - 0.02)),
                (0.88, Vec3::new(0.2, w + 0.12, sz - 0.42)),
                (1.0, Vec3::new(0.12, w - 0.08, sz - 0.56)),
            ],
        );
        let palm = through3(
            u,
            &[
                (0.0, Vec3::new(0.3, -1.0, 0.0)),
                (0.14, Vec3::new(0.0, -0.8, 0.6)),
                (0.3, Vec3::new(0.0, 0.0, 1.0)),
                (0.46, Vec3::new(0.3, 0.4, 1.0)),
                (0.56, Vec3::new(-0.6, 0.4, 0.6)),
                (0.72, Vec3::new(-0.6, -0.6, 0.2)),
                (0.88, Vec3::new(0.3, -1.0, -0.2)),
                (1.0, Vec3::new(0.3, -1.0, 0.0)),
            ],
        );
        let f = through3(
            u,
            &[
                (0.0, Vec3::new(0.0, -0.2, -1.0)),
                (0.14, Vec3::new(0.0, -0.8, -0.6)),
                (0.3, Vec3::new(0.0, -1.0, 0.0)),
                (0.46, Vec3::new(0.2, -0.6, 0.8)),
                (0.56, Vec3::new(0.2, -1.0, 0.0)),
                (0.72, Vec3::new(0.2, -0.8, -0.6)),
                (0.88, Vec3::new(0.0, -0.4, -1.0)),
                (1.0, Vec3::new(0.0, -0.2, -1.0)),
            ],
        );
        (p, f, palm)
    };
    stroke(
        s,
        FRONT_CRAWL,
        FRONT_CRAWL_SECS,
        key,
        right,
        false,
        [Vec3::new(-0.7, -0.2, 0.7), Vec3::new(0.7, -0.2, 0.7)],
    )
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![tread_water(s), breaststroke(s), front_crawl(s)]
}

pub(super) fn states() -> Vec<StateDef> {
    let child = |at: f32, clip: &str| Blend1dChild {
        at,
        node: NodeDef::clip(clip),
    };
    vec![StateDef {
        name: SWIMMING.into(),
        node: NodeDef::Blend1d {
            param: "speed".into(),
            children: vec![
                child(0.0, TREAD_WATER),
                child(BREASTSTROKE_FROM, BREASTSTROKE),
                child(CRAWL_FROM - 0.3, BREASTSTROKE),
                child(CRAWL_FROM, FRONT_CRAWL),
            ],
            sync: false,
            match_speed: false,
        },
        speed: 1.0,
        speed_param: None,
    }]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    vec![
        TransitionDef::new("*", SWIMMING, Condition::param(SWIM, Cmp::Gt, 0.5), 0.45),
        TransitionDef::new(SWIMMING, "move", Condition::param(SWIM, Cmp::Lt, 0.5), 0.45)
            .inertialize(),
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
    fn the_head_stays_out_and_the_strokes_reach_ahead_and_pull_under() {
        let s = super::super::skeleton();
        let cs = clips(&s);
        let clip = |n: &str| cs.iter().find(|c| c.name == n).unwrap();
        let k = super::super::body_scale(&s);
        let w = WATERLINE * k;
        for c in [clip(TREAD_WATER), clip(BREASTSTROKE), clip(FRONT_CRAWL)] {
            let (mut lo_hand, mut ahead, mut head_hi) = (f32::MAX, f32::MAX, f32::MIN);
            for i in 0..48 {
                let m = posed(&s, c, c.duration * i as f32 / 48.0);
                let head = m[s.bone("head")].t;
                head_hi = head_hi.max(head.y);
                for h in ["hand_l", "hand_r"] {
                    lo_hand = lo_hand.min(m[s.bone(h)].t.y);
                    ahead = ahead.min(m[s.bone(h)].t.z);
                }
                // Nothing sinks to the bottom: the whole body within 1.45 m of the surface.
                for (j, x) in m.iter().enumerate() {
                    assert!(x.t.y > w - 1.45, "{}: {} at {}", c.name, s.names[j], x.t);
                }
            }
            // The head comes out to breathe (the crawl turns it to the side instead).
            assert!(
                c.name == FRONT_CRAWL || head_hi > w + 0.05,
                "{}: head up to {head_hi} (surface {w})",
                c.name
            );
            if c.name != TREAD_WATER {
                // The arms reach out ahead and pull down through the water.
                assert!(
                    ahead < (LYING_HIPS_Z - 0.95) * k,
                    "{}: hands reach {ahead}",
                    c.name
                );
                assert!(lo_hand < w - 0.12, "{}: hands down to {lo_hand}", c.name);
            }
        }
        // Treading, the shoulders sit at the surface.
        let m = posed(&s, clip(TREAD_WATER), 0.0);
        let sh = m[s.bone("upper_arm_r")].t.y;
        assert!(
            (sh - w).abs() < 0.12,
            "treading shoulders at {sh}, surface {w}"
        );
    }
}
