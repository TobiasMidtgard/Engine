//! Street hawkers ([`crate::hawk`] plays them): crying the wares at a stop, and serving a
//! buyer who has come out.
//!
//! * `cry_wares` throws the head back and shouts the cry ([`CRY_CLIPS`], the face's `shout`
//!   curve in two breaths, the `cry` event at [`CRY_AT`]): a free right hand cupped beside the
//!   mouth, or with the hands full (a load or the pails) the head and chest alone.
//! * `serve_wares` serves the buyer standing [`BUYER_AHEAD`] ahead over [`SERVE_SECS`], the
//!   ware handed at [`WARE_HANDED`] (the `ware_handed` event): the pie-man, a crate of pies on
//!   his arms, takes a pie out with the right hand and holds it out on the palm, the left arm
//!   keeping the crate ([`SERVE_CLIPS`]`[0]`); the milk-woman, her pails set down, dips a tin
//!   measure in the right one, stands, leans to the buyer's jug and tips the milk into it
//!   ([`SERVE_CLIPS`]`[1]`).
//!
//! The pie and the measure in hand are this crate's ([`crate::tools`]), in hand over
//! [`PIE_HELD`] and [`MEASURE_HELD`].

use super::market::{ELBOWS, REST_L, REST_R, UPPER, Waypoint, at, reach};
use super::town::ALL;
use super::*;

/// The cry, with a hand cupped at the mouth and with the hands full.
pub const CRY_CLIPS: [&str; 2] = ["cry_wares", "cry_wares_laden"];
pub const CRY_SECS: f32 = 2.4;
/// When the shout starts (s; the `cry` event).
pub const CRY_AT: f32 = 0.35;
/// Serving pies from the crate, and milk from the pails.
pub const SERVE_CLIPS: [&str; 2] = ["serve_pies", "serve_milk"];
pub const SERVE_SECS: f32 = 4.5;
/// When the ware is in the buyer's hands (s; the `ware_handed` event).
pub const WARE_HANDED: f32 = 2.7;
/// The buyer's place (character frame, m, before a 1.8 m hawker).
pub const BUYER_AHEAD: f32 = 1.05;
/// When the pie is in the right hand, and the measure (s into the serve).
pub const PIE_HELD: (f32, f32) = (0.95, 2.85);
pub const MEASURE_HELD: (f32, f32) = (0.55, 3.9);
/// The mouth of the buyer's jug the milk goes into: stood on an upturned crate (0.5 m) before
/// the hawker, a little to its left.
pub const MILK_INTO: Vec3 = Vec3::new(-0.12, 0.62, -0.62);

/// The trunk and head alone, and with the right arm.
static TRUNK: [&str; 4] = ["spine", "chest", "neck", "head"];
static TRUNK_AND_RIGHT_ARM: [&str; 8] = [
    "spine",
    "chest",
    "neck",
    "head",
    "clavicle_r",
    "upper_arm_r",
    "lower_arm_r",
    "hand_r",
];

/// A fist placed by where it closes, its thumb along `thumb`, the palm toward `palm`.
fn grip_r(t: f32, p: Vec3, thumb: Vec3, palm: Vec3) -> Waypoint {
    let th = thumb.normalize();
    let palm = (palm - th * palm.dot(th)).normalize();
    let fingers = palm.cross(th).normalize();
    (t, p - fingers * 0.085, fingers, palm)
}

/// An open hand placed by where its fist would close.
fn hand(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    let palm = (palm - f * palm.dot(f)).normalize();
    (t, p - f * 0.085, f, palm)
}

fn stand(at: f32) -> Key {
    Key { at, ..Key::STAND }
}

/// The trunk: bent forward `bow` degrees through the spine, the head up `head`.
fn trunk(at: f32, bow: f32, head: f32) -> Key {
    Key {
        at,
        spine: [-bow * 0.5, -bow * 0.35, head * 0.5, head * 0.5 - bow * 0.15],
        ..Key::STAND
    }
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![cry(s, false), cry(s, true), serve_pies(s), serve_milk(s)]
}

/// The shout's mouth: open for the first breath ("Hot pies!"), a catch, open for the second
/// ("hot!"), shut.
fn shout_curve(ph: f32) -> f32 {
    let t = ph * CRY_SECS;
    let keys = [
        (0.0, 0.0),
        (CRY_AT, 0.0),
        (CRY_AT + 0.12, 1.0),
        (0.95, 0.85),
        (1.08, 0.3),
        (1.2, 1.0),
        (1.75, 0.9),
        (1.95, 0.0),
        (CRY_SECS, 0.0),
    ];
    let i = keys.iter().rposition(|k| k.0 <= t).unwrap_or(0);
    let (a, b) = (keys[i], keys[(i + 1).min(keys.len() - 1)]);
    if b.0 <= a.0 {
        return a.1;
    }
    let u = ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    a.1 + (b.1 - a.1) * u * u * (3.0 - 2.0 * u)
}

/// Crying the wares: the breath drawn, the head thrown back and the cry sent down the street
/// in two breaths, the hand cupped at the mouth (not `laden`) beside it.
fn cry(s: &Skeleton, laden: bool) -> AnimationClip {
    let secs = CRY_SECS;
    let k = |t: f32| t / secs;
    let keys = vec![
        trunk(0.0, 0.0, 0.0),
        // The breath: chest up.
        trunk(k(0.25), -4.0, 4.0),
        // Head back, out over the street.
        trunk(k(CRY_AT + 0.15), -6.0, 12.0),
        trunk(k(1.05), -2.0, 6.0),
        trunk(k(1.3), -6.0, 13.0),
        trunk(k(1.85), -5.0, 10.0),
        trunk(1.0, 0.0, 0.0),
    ];
    let name = CRY_CLIPS[laden as usize];
    let clip = if laden {
        reach(s, name, secs, false, keys, [None, None], ELBOWS, &TRUNK)
    } else {
        // Beside the right of the mouth, fingers up, the palm turned toward it.
        let cupped = |t: f32| {
            hand(
                t,
                Vec3::new(0.1, 1.6, -0.17),
                Vec3::new(-0.1, 1.0, -0.3),
                Vec3::new(-0.85, 0.0, -0.5),
            )
        };
        let path = vec![at(0.0, REST_R), cupped(0.3), cupped(1.9), at(secs, REST_R)];
        reach(
            s,
            name,
            secs,
            false,
            keys,
            [None, Some(path)],
            [Vec3::new(-0.5, -0.9, 0.3), Vec3::new(0.9, -0.4, 0.1)],
            &TRUNK_AND_RIGHT_ARM,
        )
        .with_curve("open_r", 2, |_| 1.0)
    };
    clip.with_curve("shout", 37, shout_curve)
        .with_event(k(CRY_AT), "cry", Some("head"))
}

/// The crate's sides where the fists hold it carried (as [`super::haul`] has them).
fn crate_side(t: f32, right: bool) -> Waypoint {
    let x = CRATE.x * 0.5 + 0.02;
    let (x, fingers, palm) = if right {
        (x, Vec3::new(0.0, -0.35, -0.94), Vec3::NEG_X)
    } else {
        (-x, Vec3::new(0.0, -0.35, -0.94), Vec3::X)
    };
    let p = CRATE_CARRIED + Vec3::new(x, -0.05, 0.02);
    let f = fingers.normalize();
    (t, p - f * 0.085, f, palm)
}

/// The pie-man: the right hand off the crate's side, up over its rim and in for a pie, out to
/// the buyer on the palm, held while the buyer takes it, and back to the crate; the left hand
/// keeps the crate the while.
fn serve_pies(s: &Skeleton) -> AnimationClip {
    let secs = SERVE_SECS;
    let k = |t: f32| t / secs;
    let rim = CRATE_CARRIED.y + CRATE.y * 0.5;
    let right = vec![
        crate_side(0.0, true),
        hand(
            0.45,
            Vec3::new(0.2, rim + 0.12, -0.36),
            Vec3::new(-0.3, -0.5, -0.8),
            Vec3::NEG_Y,
        ),
        // Down onto the near right pie on top of the crate, fingers round its edge.
        hand(
            0.8,
            Vec3::new(0.12, rim + 0.05, -0.47),
            Vec3::new(-0.1, -0.85, -0.5),
            Vec3::NEG_Y,
        ),
        hand(
            1.0,
            Vec3::new(0.12, rim + 0.05, -0.47),
            Vec3::new(-0.1, -0.85, -0.5),
            Vec3::NEG_Y,
        ),
        // Up out of it with the pie on the palm.
        hand(
            1.45,
            Vec3::new(0.18, rim + 0.16, -0.42),
            Vec3::new(0.0, 0.1, -1.0),
            Vec3::Y,
        ),
        // Held out to the buyer.
        hand(
            2.2,
            Vec3::new(0.12, 1.4, -0.66),
            Vec3::new(-0.05, 0.05, -1.0),
            Vec3::Y,
        ),
        hand(
            WARE_HANDED + 0.15,
            Vec3::new(0.12, 1.4, -0.68),
            Vec3::new(-0.05, 0.05, -1.0),
            Vec3::Y,
        ),
        hand(
            3.5,
            Vec3::new(0.24, rim + 0.06, -0.34),
            Vec3::new(0.0, -0.4, -0.9),
            Vec3::NEG_X,
        ),
        crate_side(4.0, true),
        crate_side(secs, true),
    ];
    let left = vec![crate_side(0.0, false), crate_side(secs, false)];
    reach(
        s,
        SERVE_CLIPS[0],
        secs,
        false,
        vec![
            Key {
                at: 0.0,
                spine: [4.0, 3.0, 0.0, -2.0],
                ..Key::STAND
            },
            Key {
                at: k(0.9),
                spine: [2.0, 1.0, -4.0, -12.0],
                ..Key::STAND
            },
            Key {
                at: k(2.2),
                spine: [-5.0, -7.0, 4.0, 2.0],
                ..Key::STAND
            },
            Key {
                at: k(WARE_HANDED + 0.2),
                spine: [-6.0, -7.0, 4.0, 4.0],
                ..Key::STAND
            },
            Key {
                at: 1.0,
                spine: [4.0, 3.0, 0.0, -2.0],
                ..Key::STAND
            },
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.5, -0.9, 0.4), Vec3::new(0.7, -0.7, 0.3)],
        &UPPER,
    )
    .with_event(k(WARE_HANDED), "ware_handed", Some("hand_r"))
}

/// Squatting by the pails, the knees apart.
fn by_the_pails(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.6, 0.16),
        pitch: -28.0,
        spine: [-8.0, -6.0, 4.0, -6.0],
        leg: [[85.0, 14.0, 112.0, 0.0]; 2],
        // Feet together between the pails, the knees ahead, not out over them.
        plant: [
            None,
            None,
            Some(Vec3::new(-0.11, 0.08, -0.02)),
            Some(Vec3::new(0.11, 0.08, -0.02)),
        ],
        knee: [Vec3::new(-0.2, 0.0, -1.0), Vec3::new(0.2, 0.0, -1.0)],
        ..Key::STAND
    }
}

/// Leaning out to the buyer's jug.
fn leaning_out(at: f32) -> Key {
    Key {
        at,
        hips: Key::STAND.hips + Vec3::new(0.0, -0.12, 0.14),
        pitch: -32.0,
        spine: [-16.0, -10.0, 4.0, -4.0],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.14, 0.08, 0.02)),
            Some(Vec3::new(0.14, 0.08, -0.04)),
        ],
        ..Key::STAND
    }
}

/// The milk-woman: down to the right pail and the measure dipped, up with it full, leaned out
/// to the buyer's jug and tipped into it (palm turned down), and back.
fn serve_milk(s: &Skeleton) -> AnimationClip {
    let secs = SERVE_SECS;
    let k = |t: f32| t / secs;
    // The handle down into the pail, the cup at its end in the milk.
    let dip = |t: f32, up: f32| {
        grip_r(
            t,
            Vec3::new(0.3, 0.42 + up, -0.1),
            Vec3::new(0.0, -1.0, -0.1),
            Vec3::NEG_X,
        )
    };
    // Carried level (the cup up), thumb ahead.
    let level = |t: f32, p: Vec3| grip_r(t, p, Vec3::new(-0.1, 0.0, -1.0), Vec3::NEG_X);
    // The fist back up the handle from over the jug's mouth, so the cup at its end is over it.
    let over = MILK_INTO + Vec3::new(0.04, 0.1, 0.28);
    let right = vec![
        at(0.0, REST_R),
        dip(0.6, 0.04),
        dip(1.1, 0.0),
        dip(1.3, 0.06),
        level(1.8, Vec3::new(0.16, 1.0, -0.36)),
        level(2.35, over),
        // Tipped: the palm turned down rolls the cup over onto its left.
        grip_r(
            WARE_HANDED,
            over,
            Vec3::new(-0.1, 0.0, -1.0),
            Vec3::new(0.15, -1.0, 0.0),
        ),
        grip_r(
            WARE_HANDED + 0.35,
            over,
            Vec3::new(-0.1, 0.0, -1.0),
            Vec3::new(0.15, -1.0, 0.0),
        ),
        level(3.3, Vec3::new(0.15, 1.0, -0.34)),
        at(4.1, REST_R),
        at(secs, REST_R),
    ];
    let left = vec![
        at(0.0, REST_L),
        // On the left knee while down.
        hand(
            0.6,
            Vec3::new(-0.2, 0.62, -0.36),
            Vec3::new(0.1, -0.6, -0.8),
            Vec3::NEG_Y,
        ),
        hand(
            1.3,
            Vec3::new(-0.2, 0.62, -0.36),
            Vec3::new(0.1, -0.6, -0.8),
            Vec3::NEG_Y,
        ),
        at(1.9, REST_L),
        at(secs, REST_L),
    ];
    reach(
        s,
        SERVE_CLIPS[1],
        secs,
        false,
        vec![
            stand(0.0),
            by_the_pails(k(0.6)),
            by_the_pails(k(1.25)),
            stand(k(1.85)),
            leaning_out(k(2.4)),
            leaning_out(k(WARE_HANDED + 0.4)),
            stand(k(3.6)),
            stand(1.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.6, -0.6, 0.5), Vec3::new(0.6, -0.6, 0.5)],
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
    .with_event(k(WARE_HANDED), "ware_handed", Some("hand_r"))
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn the_cry_cups_the_mouth_and_the_serve_reaches_the_buyer() {
        let s = super::super::skeleton();
        let grip = Vec3::new(0.0, -0.085, 0.0);
        let fist = |p: &[Xf], b: &str| {
            let h = p[s.bone(b)];
            h.t + h.r * grip
        };
        // The cupped hand beside the mouth through the cry.
        let p = posed(&s, &clip(&s, CRY_CLIPS[0]), 1.0);
        let head = p[s.bone("head")].t;
        let r = fist(&p, "hand_r");
        assert!(
            r.distance(head) < 0.25,
            "the hand at {r}, the head at {head}"
        );
        // The pie held out to the buyer as it is taken.
        let p = posed(&s, &clip(&s, SERVE_CLIPS[0]), WARE_HANDED);
        let r = fist(&p, "hand_r");
        assert!(r.z < -0.58 && r.y > 1.0, "the pie at {r}");
        // The left hand still at the crate's side.
        let l = fist(&p, "hand_l");
        let side = CRATE_CARRIED + Vec3::new(-CRATE.x * 0.5, 0.0, 0.0);
        assert!(l.distance(side) < 0.12, "the left hand at {l}");
        // The measure down in the right pail, then over the buyer's.
        let p = posed(&s, &clip(&s, SERVE_CLIPS[1]), 1.1);
        let r = fist(&p, "hand_r");
        assert!(r.y < 0.6 && r.x > 0.15, "dipping at {r}");
        let p = posed(&s, &clip(&s, SERVE_CLIPS[1]), WARE_HANDED);
        let r = fist(&p, "hand_r");
        assert!(r.z < -0.28 && r.y > 0.6 && r.y < 0.8, "pouring at {r}");
    }
}
