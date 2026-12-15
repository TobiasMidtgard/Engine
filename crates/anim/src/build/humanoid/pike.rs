//! Pike poles ([`crate::pike`] eases the params and plays the heave): a long pole held in
//! both hands, its butt low behind the right hip and its spike up ahead, for shoving a timber
//! frame's bent upright at a house raising (or a wall, a cart, anything high to be pushed).
//!
//! * The game's `pike_push` param (0/1) eases [`PIKE_HELD`] (from the spine up, so the legs
//!   can walk in under the rising bent) and, while the body stands still, [`PIKE_BRACED`] (the
//!   whole body: feet staggered, the left ahead).
//! * `pike_angle` (degrees above level, [`PIKE_ANGLE_RANGE`]; 0 or unset holds it at
//!   [`PIKE_ANGLE_DEFAULT`]) tilts the pole: [`pike_tip`] says where its spike is for an angle
//!   and [`pike_angle_to`] the angle that puts it at a height, so the game can stand the
//!   pusher where the tip meets the timber.
//! * The `heave` trigger is one shove ([`HEAVE_SECS`]): a gather (the hands drawn back and the
//!   knees bent), then a drive up the pole's own line, the spike [`HEAVE_REACH`] on at
//!   [`HEAVE_AT`] and held a moment, then eased back.
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::market::{Waypoint, at, reach};
use super::town::ALL;
use super::*;

/// The game's param and the eased weights.
pub const PIKE_PUSH: &str = "pike_push";
pub const PIKE_HELD: &str = "pike_held";
pub const PIKE_BRACED: &str = "pike_braced";
/// The game's angle param (degrees above level) and its eased value, which the clips blend
/// on.
pub const PIKE_ANGLE: &str = "pike_angle";
pub const PIKE_TILT: &str = "pike_tilt";
pub const PIKE_ANGLE_RANGE: [f32; 2] = [10.0, 70.0];
pub const PIKE_ANGLE_DEFAULT: f32 = 45.0;
/// How far a heave has the hands up the pole (−0.4 gathered … 1 driven home), this module's.
pub const PIKE_THRUST: &str = "pike_thrust";
/// The pole: its length and where the hands hold it, from the butt (m).
pub const PIKE_LENGTH: f32 = 3.4;
pub const PIKE_RIGHT_AT: f32 = 0.5;
pub const PIKE_LEFT_AT: f32 = 1.1;
/// The heave trigger: its length, when the spike is driven home (s), and how far it goes on
/// up the pole's line then (m).
pub const HEAVE: &str = "heave";
pub const HEAVE_SECS: f32 = 1.6;
pub const HEAVE_AT: f32 = 0.65;
pub const HEAVE_REACH: f32 = 0.26;
/// The thrust through a heave, (s, thrust) eased between.
pub const HEAVE_THRUST: [(f32, f32); 5] = [
    (0.0, 0.0),
    (0.3, -0.4),
    (HEAVE_AT, 1.0),
    (0.9, 1.0),
    (HEAVE_SECS, 0.0),
];

/// The angles and thrusts the clips are made at.
const TILTS: [f32; 4] = [10.0, 30.0, 50.0, 70.0];
const THRUSTS: [f32; 3] = [-0.4, 0.0, 1.0];

fn clip_name(tilt: usize, thrust: usize) -> String {
    format!("pike_{}_{}", TILTS[tilt] as i32, thrust)
}

/// 0 at 25 degrees, 1 at 65: the left hand higher and the trunk more upright as it steepens.
fn steepness(angle: f32) -> f32 {
    (angle - 25.0) / 40.0
}

/// The pole's line at `angle` degrees: (butt, unit direction toward the spike), the hands at
/// rest on it (no thrust).
fn pole(angle: f32) -> (Vec3, Vec3) {
    let a = angle.to_radians();
    let u = Vec3::new(0.0, a.sin(), -a.cos());
    let up = steepness(angle);
    let left = Vec3::new(0.08, 1.15 + 0.35 * up, -0.36 - 0.06 * up);
    (left - u * PIKE_LEFT_AT, u)
}

/// Where the spike is at `angle` degrees and `thrust` (character frame, m): 0 at rest, 1
/// driven home by a heave.
pub fn pike_tip(angle: f32, thrust: f32) -> Vec3 {
    let (butt, u) = pole(angle.clamp(PIKE_ANGLE_RANGE[0], PIKE_ANGLE_RANGE[1]));
    butt + u * (PIKE_LENGTH + HEAVE_REACH * thrust)
}

/// The angle (degrees) that puts the spike at rest `up` m high (clamped to the range): its
/// distance ahead is then `-pike_tip(angle, 0.0).z`.
pub fn pike_angle_to(up: f32) -> f32 {
    let (mut lo, mut hi) = (PIKE_ANGLE_RANGE[0], PIKE_ANGLE_RANGE[1]);
    for _ in 0..30 {
        let mid = (lo + hi) * 0.5;
        if pike_tip(mid, 0.0).y < up {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) * 0.5
}

/// A fist on the pole running `dir` (both thumbs toward the spike), the right hand's palm up
/// under it, the left's over it.
fn on_pole(p: Vec3, dir: Vec3, right: bool) -> Waypoint {
    let fingers = if right {
        Vec3::new(-0.9, -0.3, 0.2)
    } else {
        Vec3::new(0.9, -0.6, 0.0)
    };
    let u = dir.normalize();
    let f = (fingers - u * fingers.dot(u)).normalize();
    let palm = if right { u.cross(f) } else { f.cross(u) };
    (0.0, p - f * 0.085, f, palm)
}

/// The stance: feet staggered (the left ahead), knees bent by the gather, the hips driven on
/// by the thrust, the lean all in the spine (the hips stay level so the upper body sits over
/// walking legs as well).
fn stance(at: f32, angle: f32, thrust: f32) -> Key {
    let gather = (-thrust).max(0.0) / 0.4;
    let drive = thrust.max(0.0);
    let steep = steepness(angle);
    Key {
        at,
        hips: Vec3::new(
            0.03,
            HIPS_HEIGHT - 0.05 - 0.07 * gather - 0.02 * drive,
            0.04 * gather - 0.16 * drive,
        ),
        yaw: 8.0,
        spine: [
            -4.0 - 3.0 * drive,
            -6.0 - 5.0 * drive + 3.0 * steep,
            -4.0 - 3.0 * drive + 4.0 * steep,
            -6.0 + 6.0 * steep,
        ],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.12, 0.08, -0.3)),
            Some(Vec3::new(0.17, 0.08, 0.26)),
        ],
        effort: 0.4 + 0.5 * drive + 0.3 * gather,
        ..Key::STAND
    }
}

fn hold(s: &Skeleton, tilt: usize, thrust: usize) -> AnimationClip {
    let (angle, th) = (TILTS[tilt], THRUSTS[thrust]);
    let (butt, u) = pole(angle);
    let slide = u * HEAVE_REACH * th;
    let r = on_pole(butt + u * PIKE_RIGHT_AT + slide, u, true);
    let l = on_pole(butt + u * PIKE_LEFT_AT + slide, u, false);
    let path = |w: Waypoint| Some(vec![at(0.0, (w.1, w.2, w.3)), at(1.0, (w.1, w.2, w.3))]);
    reach(
        s,
        &clip_name(tilt, thrust),
        1.0,
        true,
        vec![stance(0.0, angle, th), stance(1.0, angle, th)],
        [path(l), path(r)],
        [Vec3::new(-0.6, -0.8, 0.3), Vec3::new(0.8, -0.6, 0.3)],
        &ALL,
    )
    .with_curve("grip", 2, |_| 1.0)
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    (0..TILTS.len())
        .flat_map(|a| (0..THRUSTS.len()).map(move |t| (a, t)))
        .map(|(a, t)| hold(s, a, t))
        .collect()
}

/// The pole held at the eased angle and thrust.
fn held() -> NodeDef {
    NodeDef::Blend1d {
        param: PIKE_THRUST.into(),
        children: (0..THRUSTS.len())
            .map(|t| Blend1dChild {
                at: THRUSTS[t],
                node: NodeDef::Blend1d {
                    param: PIKE_TILT.into(),
                    children: (0..TILTS.len())
                        .map(|a| Blend1dChild {
                            at: TILTS[a],
                            node: NodeDef::clip(&clip_name(a, t)),
                        })
                        .collect(),
                    sync: false,
                    match_speed: false,
                },
            })
            .collect(),
        sync: false,
        match_speed: false,
    }
}

/// Braced (the whole body, standing still), then held (the spine up) over `base`.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let layer = |base: NodeDef, bones: &str, weight: &str| NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(held()),
        mask: BoneMaskDef {
            bones: vec![bones.into()],
            include_children: true,
        },
        weight: Weight::param(weight),
        additive: false,
    };
    layer(layer(base, "hips", PIKE_BRACED), "spine", PIKE_HELD)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;

    fn fist(s: &Skeleton, clip: &AnimationClip, bone: &str) -> Vec3 {
        let mut local = s.rest.clone();
        clip.sample(0.0, &ClipBinding::new(clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        let h = model[s.bone(bone)];
        h.t + h.r * Vec3::new(0.0, -0.085, 0.0)
    }

    #[test]
    fn both_fists_on_the_pole_at_every_angle_and_thrust() {
        let s = super::super::skeleton();
        let all = clips(&s);
        for (a, &tilt) in TILTS.iter().enumerate() {
            for (t, &thrust) in THRUSTS.iter().enumerate() {
                let c = all.iter().find(|c| c.name == clip_name(a, t)).unwrap();
                let (butt, u) = pole(tilt);
                let slide = HEAVE_REACH * thrust;
                for (bone, along) in [("hand_r", PIKE_RIGHT_AT), ("hand_l", PIKE_LEFT_AT)] {
                    let want = butt + u * (along + slide);
                    let d = fist(&s, c, bone).distance(want);
                    assert!(d < 0.03, "{} {bone} {d} off the pole", c.name);
                }
            }
        }
    }

    #[test]
    fn the_spike_goes_where_the_angle_says() {
        // Tip 1.5-3 m up somewhere 2.5-3 m ahead (the house raising's ask), and steeper is
        // higher and nearer.
        let low = pike_tip(PIKE_ANGLE_RANGE[0], 0.0);
        assert!(low.y > 1.3 && low.y < 1.6 && -low.z > 2.5, "{low}");
        let mid = pike_tip(PIKE_ANGLE_DEFAULT, 0.0);
        assert!(mid.y > 2.7 && -mid.z > 1.8 && -mid.z < 2.2, "{mid}");
        for up in [1.5, 2.4, 2.8, 3.2] {
            let a = pike_angle_to(up);
            assert!((pike_tip(a, 0.0).y - up).abs() < 0.01, "{up}: {a}");
        }
        let home = pike_tip(PIKE_ANGLE_DEFAULT, 1.0) - mid;
        assert!((home.length() - HEAVE_REACH).abs() < 1e-4);
    }
}
