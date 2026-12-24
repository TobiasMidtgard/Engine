//! Two children on a seesaw: each sits astride its end facing the other, holding the handle;
//! at the bottom its feet come down, it squats and pushes off, and at the top it rides up
//! with its legs dangling, leaning into the fall.
//!
//! * The seesaw is the game's prop, made to [`SEESAW_PIVOT_HEIGHT`], [`SEESAW_HALF`] and with
//!   the seats [`SEESAW_SEAT`] from the pivot (a seesaw for children about
//!   [`SEESAW_CHILD`] tall). Its plank tilts by [`seesaw_tilt`] (radians, end A down
//!   positive) at the time since the children got on; turn it so each frame.
//! * **Children**: the game's [`ON_SEESAW`] is 1 for the child at end A (it starts at the
//!   bottom) and 2 for the child at end B (it starts at the top), set both in the same
//!   frame, and 0 to get off. Put each one's root on the ground under its seat
//!   ([`seesaw_root`]), facing the pivot; the clip puts its hips on the seat.
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::camp::through;
use super::shoulders::smooth;
use super::*;

/// The children's param: 1 at end A, 2 at end B, 0 off.
pub const ON_SEESAW: &str = "on_seesaw";
/// Their states.
pub const SEESAW_LOW: &str = "seesaw_low_first";
pub const SEESAW_HIGH: &str = "seesaw_high_first";
/// The prop: the pivot's height to the plank's middle, half the plank's length, and where
/// the seats are from the pivot (m).
pub const SEESAW_PIVOT_HEIGHT: f32 = 0.45;
pub const SEESAW_HALF: f32 = 1.5;
pub const SEESAW_SEAT: f32 = 1.35;
/// The plank's thickness (m): the seats are on top of it.
pub const SEESAW_PLANK: f32 = 0.06;
/// The children the seesaw and the poses are made for (m).
pub const SEESAW_CHILD: f32 = 1.25;
/// Down and up again at one end (s).
pub const SEESAW_SECS: f32 = 2.8;
/// How far the plank tilts each way: its low end on the ground (radians).
pub fn seesaw_max_tilt() -> f32 {
    ((SEESAW_PIVOT_HEIGHT - SEESAW_PLANK * 0.5) / SEESAW_HALF).asin()
}

/// The plank's tilt (radians, end A down positive) `t` seconds after the children got on:
/// end A starts down; each end lingers a little at the bottom, as the child pushes off.
pub fn seesaw_tilt(t: f32) -> f32 {
    tilt_at((t / SEESAW_SECS).rem_euclid(1.0))
}

fn tilt_at(phase: f32) -> f32 {
    let c = (phase * std::f32::consts::TAU).cos();
    seesaw_max_tilt() * c.signum() * c.abs().powf(0.6)
}

/// Where a child's root goes, in the seesaw's frame (its plank along x, end A at −x, the
/// pivot's foot at the origin): on the ground under its seat. Face it toward the pivot.
pub fn seesaw_root(end_b: bool) -> Vec3 {
    Vec3::new(if end_b { SEESAW_SEAT } else { -SEESAW_SEAT }, 0.0, 0.0)
}

/// From meters on the nominal child to its frame (1.8 m body).
const TO_BODY: f32 = 1.8 / SEESAW_CHILD;
/// The hips above the seat's top (m, nominal child).
const SIT: f32 = 0.08;

/// A child at `phase` of its own cycle (0 at the bottom).
fn riding(at: f32, phase: f32) -> Key {
    // Its end of the plank goes down by the tilt (its own end down positive).
    let tilt = tilt_at(phase);
    let seat = SEESAW_PIVOT_HEIGHT + SEESAW_PLANK * 0.5 - SEESAW_SEAT * tilt.sin();
    let hips_y = (seat + SIT) * TO_BODY;
    // Low: feet on the ground, squatting; pushing off just after; high: legs dangling.
    let low = smooth((0.4 - seat) / 0.15);
    let push = smooth(1.0 - ((phase - 0.08).abs() / 0.1).min(1.0));
    // Upright whatever the plank's slope, leaning into the handle, more as it pushes off
    // and a little as it rides up.
    let pitch = -4.0 - 8.0 * push + tilt.to_degrees() * 0.2;
    let feet = |side: f32| Vec3::new(0.12 * side, 0.07, -0.3) * TO_BODY;
    let dangle = [62.0, 14.0, 38.0, 25.0];
    let hand = |side: f32| {
        // The handle, a little ahead on the plank and up.
        let ahead = Vec3::new(0.09 * side, 0.3, -0.24);
        Vec3::new(0.0, hips_y, 0.0) + ahead * TO_BODY
    };
    Key {
        at,
        hips: Vec3::new(0.0, hips_y, 0.0),
        pitch,
        spine: [-3.0 - 4.0 * push, -2.0, 2.0, 6.0 + tilt.to_degrees() * 0.4],
        leg: [dangle, dangle],
        plant: [
            Some(hand(-1.0)),
            Some(hand(1.0)),
            (low > 0.5).then(|| feet(-1.0)),
            (low > 0.5).then(|| feet(1.0)),
        ],
        // Knees out round the plank.
        knee: [Vec3::new(-0.6, 0.2, -1.0), Vec3::new(0.6, 0.2, -1.0)],
        elbow: [Vec3::new(-0.5, -1.0, 0.2), Vec3::new(0.5, -1.0, 0.2)],
        effort: 0.2 + 0.5 * push,
        ..Key::STAND
    }
}

fn cycle(offset: f32) -> Vec<Key> {
    (0..=24)
        .map(|i| {
            let at = i as f32 / 24.0;
            riding(at, (at + offset).rem_euclid(1.0))
        })
        .collect()
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        through(s, SEESAW_LOW, SEESAW_SECS, true, cycle(0.0), 0.0, 1.0),
        through(s, SEESAW_HIGH, SEESAW_SECS, true, cycle(0.5), 0.0, 1.0),
    ]
}

pub(super) fn states() -> Vec<StateDef> {
    [SEESAW_LOW, SEESAW_HIGH]
        .into_iter()
        .map(|name| StateDef {
            name: name.into(),
            node: NodeDef::clip(name),
            speed: 1.0,
            speed_param: None,
        })
        .collect()
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    vec![
        TransitionDef::new(
            "move",
            SEESAW_LOW,
            Condition::All(vec![
                Condition::param(ON_SEESAW, Cmp::Gt, 0.5),
                Condition::param(ON_SEESAW, Cmp::Lt, 1.5),
            ]),
            0.2,
        ),
        TransitionDef::new(
            "move",
            SEESAW_HIGH,
            Condition::param(ON_SEESAW, Cmp::Gt, 1.5),
            0.2,
        ),
        TransitionDef::new(
            SEESAW_LOW,
            "move",
            Condition::param(ON_SEESAW, Cmp::Lt, 0.5),
            0.4,
        )
        .inertialize(),
        TransitionDef::new(
            SEESAW_HIGH,
            "move",
            Condition::param(ON_SEESAW, Cmp::Lt, 0.5),
            0.4,
        )
        .inertialize(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;
    use crate::xform::Xf;

    fn posed(s: &Skeleton, clip: &AnimationClip, t: f32) -> Vec<Xf> {
        let mut local = s.rest.clone();
        clip.sample(t, &ClipBinding::new(clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    #[test]
    fn children_on_a_seesaw_sit_on_its_ends_as_it_tilts() {
        let s = super::super::skeleton();
        let k = super::super::body_scale(&s);
        let cs = clips(&s);
        let clip = |n: &str| cs.iter().find(|c| c.name == n).unwrap();
        let at = |m: &[Xf], b: &str| m[s.bone(b)].t;
        let c = SEESAW_CHILD / 1.8;
        for i in 0..12 {
            let t = i as f32 / 12.0 * SEESAW_SECS;
            let tilt = seesaw_tilt(t);
            for (name, end_down) in [(SEESAW_LOW, tilt), (SEESAW_HIGH, -tilt)] {
                let m = posed(&s, clip(name), t);
                let seat = SEESAW_PIVOT_HEIGHT + SEESAW_PLANK * 0.5 - SEESAW_SEAT * end_down.sin();
                let hips = at(&m, "hips") * c / k;
                assert!(
                    (hips.y - seat - SIT).abs() < 0.03,
                    "{name} hips {hips} on the seat at {seat} ({t})"
                );
                let foot = (at(&m, "foot_l").y.min(at(&m, "foot_r").y)) * c / k;
                assert!(foot > -0.02, "{name} feet above the ground ({foot}, {t})");
                if seat < 0.2 {
                    assert!(foot < 0.12, "{name} feet down at the bottom ({foot}, {t})");
                }
            }
        }
        // The low end rests on the ground.
        let low = SEESAW_PIVOT_HEIGHT - SEESAW_HALF * seesaw_max_tilt().sin();
        assert!((low - SEESAW_PLANK * 0.5).abs() < 1e-4);
        assert!(seesaw_tilt(0.0) > 0.2 && seesaw_tilt(SEESAW_SECS * 0.5) < -0.2);
    }
}
