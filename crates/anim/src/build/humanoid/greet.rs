//! Greetings between two people standing face to face ([`crate::greet`] plays them): a
//! handshake and an embrace. Both play the same clip, so each is one clip for either side.
//!
//! * `shake_hands` ([`HANDSHAKE_SECS`]): stood [`SHAKE_APART`] apart (root to root, × height /
//!   1.8), facing each other; the right hands come out and clasp (event `clasp` at
//!   [`CLASP_AT`]) where they meet between them, pump three times together, a nod, and let go.
//! * `embrace` ([`EMBRACE_SECS`]): stood [`EMBRACE_APART`] apart; the arms open and close
//!   round the other, the right over the other's left shoulder, the left under its right arm,
//!   the heads past each other to the right; two pats on the back (event `pat` at each of
//!   [`PATS`]), and they let go.
//! * Character frame, a 1.8 m body. The other stands at (0, 0, -apart), turned round.

use super::market::{REST_L, REST_R, Waypoint, at, reach};
use super::search::{across, open};
use super::town::ALL;
use super::*;

pub const SHAKE_HANDS: &str = "shake_hands";
pub const EMBRACE: &str = "embrace";
pub const HANDSHAKE_SECS: f32 = 3.0;
pub const EMBRACE_SECS: f32 = 3.8;
pub const SHAKE_APART: f32 = 0.95;
pub const EMBRACE_APART: f32 = 0.36;
/// The right hands close on each other (event `clasp`), s.
pub const CLASP_AT: f32 = 0.75;
/// The pats on the back (event `pat`), s.
pub const PATS: [f32; 2] = [1.75, 2.2];

/// Where the right hands meet: halfway between, on the line between the two.
const MEET: Vec3 = Vec3::new(0.0, 1.0, -SHAKE_APART * 0.5);

/// The right hand clasping the other's at [`MEET`] raised `dy`: the palm square to the
/// other's (its middle a hand's thickness to the right of the line), the fingers on past.
fn clasp(t: f32, dy: f32, back: f32) -> Waypoint {
    let fingers = Vec3::new(-0.1, -0.25, -1.0).normalize();
    let palm = across(Vec3::NEG_X, fingers);
    let mid = MEET + Vec3::new(0.0, dy, back) - palm * 0.022;
    (t, mid - fingers * 0.075, fingers, palm)
}

/// Standing, leaning in by `lean` and nodding the head down `nod` degrees.
fn standing(at: f32, lean: f32, nod: f32) -> Key {
    Key {
        at,
        hips: Key::STAND.hips + Vec3::new(0.0, -0.01 * lean, -0.05 * lean),
        pitch: -6.0 * lean,
        spine: [-lean, -2.0 * lean, 0.0, -2.0 - nod],
        plant: FEET,
        ..Key::STAND
    }
}

const FEET: [Option<Vec3>; 4] = [
    None,
    None,
    Some(Vec3::new(-0.117, 0.073, -0.03)),
    Some(Vec3::new(0.117, 0.073, -0.03)),
];

fn shake(s: &Skeleton) -> AnimationClip {
    let secs = HANDSHAKE_SECS;
    let k = |t: f32| t / secs;
    let mut right = vec![
        at(0.0, REST_R),
        clasp(0.55, 0.02, 0.1),
        clasp(CLASP_AT, 0.0, 0.0),
    ];
    for (i, t) in [1.0, 1.25, 1.5].into_iter().enumerate() {
        right.push(clasp(t - 0.12, 0.04, 0.0));
        right.push(clasp(t, -0.035, 0.0));
        if i == 2 {
            right.push(clasp(t + 0.14, 0.0, 0.0));
        }
    }
    right.extend([
        clasp(2.05, 0.0, 0.0),
        clasp(2.3, 0.02, 0.1),
        at(2.75, REST_R),
        at(secs, REST_R),
    ]);
    reach(
        s,
        SHAKE_HANDS,
        secs,
        false,
        vec![
            standing(0.0, 0.0, 0.0),
            standing(k(CLASP_AT), 0.6, 4.0),
            standing(k(1.1), 0.6, 12.0),
            standing(k(1.6), 0.5, 4.0),
            standing(k(2.2), 0.3, 0.0),
            standing(1.0, 0.0, 0.0),
        ],
        [None, Some(right)],
        [Vec3::new(-0.5, -1.0, 0.3), Vec3::new(0.6, -1.0, 0.2)],
        &ALL,
    )
    .with_event(k(CLASP_AT), "clasp", Some("hand_r"))
    .with_curve("grip", (secs * 30.0) as usize + 1, move |ph| {
        let t = ph * secs;
        if (CLASP_AT - 0.1..2.15).contains(&t) {
            0.75
        } else {
            0.1
        }
    })
}

/// The right hand flat on the other's back over its left shoulder blade, `lift` m off it.
fn over_shoulder(t: f32, lift: f32) -> Waypoint {
    let fingers = Vec3::new(-0.75, -0.55, 0.15).normalize();
    let palm = across(Vec3::Z, fingers);
    let back = -EMBRACE_APART - 0.13;
    let mid = Vec3::new(0.09, 1.36, back - lift);
    (t, mid - fingers * 0.08, fingers, palm)
}

/// The left hand flat on the other's back low down, in under its right arm.
fn under_arm(t: f32) -> Waypoint {
    let fingers = Vec3::new(0.9, 0.1, 0.1).normalize();
    let palm = across(Vec3::Z, fingers);
    let mid = Vec3::new(-0.05, 1.1, -EMBRACE_APART - 0.13);
    (t, mid - fingers * 0.08, fingers, palm)
}

/// Arms opening out in front, a hand on each side.
fn opening(t: f32, side: f32) -> Waypoint {
    open(
        t,
        Vec3::new(0.34 * side, 1.22, -0.3),
        Vec3::new(0.2 * side, 0.3, -1.0),
        Vec3::new(-side, 0.0, -0.2),
    )
}

/// Leaning into the embrace, the head past the other's to the right.
fn hugging(at: f32, lean: f32, sway: f32) -> Key {
    Key {
        at,
        hips: Key::STAND.hips + Vec3::new(0.04 * lean, -0.01 * lean, -0.04 * lean),
        pitch: -5.0 * lean,
        roll: sway,
        spine: [-2.0 * lean, -4.0 * lean, -4.0 * lean, -16.0 * lean],
        turn: [0.0, 4.0 * lean, 10.0 * lean, 34.0 * lean],
        tilt: [0.0, -12.0 * lean, -12.0 * lean, -2.0 * lean],
        plant: FEET,
        ..Key::STAND
    }
}

fn embrace(s: &Skeleton) -> AnimationClip {
    let secs = EMBRACE_SECS;
    let k = |t: f32| t / secs;
    let mut right = vec![
        at(0.0, REST_R),
        opening(0.55, 1.0),
        over_shoulder(1.05, 0.0),
    ];
    for t in PATS {
        right.push(over_shoulder(t - 0.12, 0.06));
        right.push(over_shoulder(t, 0.0));
    }
    right.extend([
        over_shoulder(2.75, 0.0),
        opening(3.15, 1.0),
        at(3.6, REST_R),
        at(secs, REST_R),
    ]);
    let left = vec![
        at(0.0, REST_L),
        opening(0.55, -1.0),
        under_arm(1.05),
        under_arm(2.75),
        opening(3.15, -1.0),
        at(3.6, REST_L),
        at(secs, REST_L),
    ];
    let mut clip = reach(
        s,
        EMBRACE,
        secs,
        false,
        vec![
            hugging(0.0, 0.0, 0.0),
            hugging(k(0.55), 0.3, 0.0),
            hugging(k(1.1), 1.0, 0.0),
            hugging(k(1.6), 1.0, 1.0),
            hugging(k(2.2), 1.0, -1.0),
            hugging(k(2.75), 1.0, 0.0),
            hugging(k(3.2), 0.3, 0.0),
            hugging(1.0, 0.0, 0.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-1.0, -0.4, 0.1), Vec3::new(0.7, 0.7, 0.0)],
        &ALL,
    )
    .with_curve("grip", 2, |_| 0.15);
    for t in PATS {
        clip = clip.with_event(k(t), "pat", Some("hand_r"));
    }
    clip
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![shake(s), embrace(s)]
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

    /// `m` (the other's frames) seen from this one: stood `apart` ahead, turned round.
    fn facing(mut m: Vec<Xf>, apart: f32) -> Vec<Xf> {
        let r = Quat::from_rotation_y(std::f32::consts::PI);
        for x in &mut m {
            x.t = r * x.t + Vec3::new(0.0, 0.0, -apart);
            x.r = r * x.r;
        }
        m
    }

    #[test]
    fn the_hands_meet_and_pump_together_and_the_arms_go_round_the_back() {
        let s = super::super::skeleton();
        let shake = shake(&s);
        let r = s.bone("hand_r");
        // Palm to palm while clasped: the wrists a hand's thickness apart either side of the
        // line, level, the fingers past each other.
        for t in [CLASP_AT, 1.0, 1.13, 1.25, 1.5, 2.0] {
            let a = posed(&s, &shake, t);
            let b = facing(a.clone(), SHAKE_APART);
            let (pa, pb) = (a[r].t, b[r].t);
            assert!((pa.y - pb.y).abs() < 0.01, "{t}: {pa} {pb}");
            assert!((0.02..0.11).contains(&(pa.x - pb.x)), "{t}: {pa} {pb}");
            assert!(pa.distance(clasp(t, 0.0, 0.0).1) < 0.06, "{t}: {pa}");
        }
        let hug = embrace(&s);
        for t in [1.1, 1.75, 2.5] {
            let a = posed(&s, &hug, t);
            for (side, want) in [(1, over_shoulder(t, 0.0)), (0, under_arm(t))] {
                let got = a[s.bone(["hand_l", "hand_r"][side])].t;
                assert!(
                    got.distance(want.1) < 0.05,
                    "{side} at {t}: {got} for {}",
                    want.1
                );
            }
            // The heads pass each other.
            let b = facing(a.clone(), EMBRACE_APART);
            let h = s.bone("head");
            assert!(
                a[h].t.distance(b[h].t) > 0.14,
                "{t}: heads {} {}",
                a[h].t,
                b[h].t
            );
        }
        for c in [&shake, &hug] {
            for i in 0..=(c.duration * 10.0) as usize {
                let m = posed(&s, c, i as f32 * 0.1);
                let low = m.iter().map(|x| x.t.y).fold(f32::MAX, f32::min);
                assert!(low > -0.02, "{} at {i}: {low}", c.name);
            }
        }
    }
}
