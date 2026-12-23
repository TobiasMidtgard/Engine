//! Patting down someone lying on its back and taking the purse from its belt
//! ([`crate::frisk`] plays the thief's side and draws the purse).
//!
//! * Lay the body on its back. Kneel the thief at its right hip ([`FRISKER_AT`], turned
//!   [`FRISK_TURN`]) and fire `pat_down` on the thief and `patted_down` on the body in the
//!   same frame ([`PAT_DOWN_SECS`]): both hands pat down the chest, the right slips in under
//!   the coat, both pat the hips, find the purse on the far (left) hip; the left holds the
//!   belt while the right tugs it free (event `purse_taken` at [`PURSE_TAKEN_AT`]: the body
//!   rocks toward the thief, its `purse_on_belt` drops to 0 and the thief's `holding_purse`
//!   goes to 1), the thief weighs it in the hand and stands.
//! * The body's root stays where it is; it lies on in `on_stretcher`. Character frame, a
//!   1.8 m body.

use super::first_aid::{kneel_through, leant, window};
use super::takedown::{Grip, Hand, Pair, on, pair_clips_rerooted, turned};
use super::*;

pub const PAT_DOWN: &str = "pat_down";
pub const PATTED_DOWN: &str = "patted_down";
pub const PAT_DOWN_SECS: f32 = 7.6;
/// The purse comes off the belt (event `purse_taken`), s.
pub const PURSE_TAKEN_AT: f32 = 5.4;
/// Curves: on the body's clip 1 from [`PURSE_TAKEN_AT`] (the purse gone from its belt); on
/// the thief's, 1 from then (the purse in the right hand).
pub const PURSE_OFF: &str = "purse_off";
pub const PURSE_GRABBED: &str = "purse_grabbed";
/// Where the thief kneels (body frame, m, × height / 1.8): by the right hip, turned this far
/// from the body's facing (degrees about up).
pub const FRISKER_AT: Vec3 = Vec3::new(0.5, 0.0, 0.1);
pub const FRISK_TURN: f32 = 90.0;

/// The lying body's root in the thief's frame.
fn body_from() -> (f32, Vec3) {
    (-FRISK_TURN, Vec3::new(FRISKER_AT.z, 0.0, -FRISKER_AT.x))
}

/// On its back, rocked `roll` degrees toward its right (−) as the purse is tugged.
fn lying(at: f32, roll: f32) -> Key {
    let flat = super::stretcher::flat_on_back();
    Key {
        at,
        roll,
        hips: flat.hips + Vec3::Y * (roll.abs() * 0.002),
        ..flat
    }
}

fn thief_keys() -> Vec<Key> {
    let ph = |t: f32| t / PAT_DOWN_SECS;
    kneel_through(
        PAT_DOWN_SECS,
        vec![
            // Patting down the chest.
            leant(ph(1.3), -52.0, 0.48, -0.04, 0.4),
            leant(ph(2.4), -56.0, 0.48, -0.07, 0.4),
            // In under the coat.
            leant(ph(3.0), -56.0, 0.48, -0.06, 0.4),
            // The hips, then out over the far one for the purse.
            leant(ph(3.9), -58.0, 0.48, -0.08, 0.4),
            leant(ph(4.7), -62.0, 0.48, -0.12, 0.5),
            // Tugged free.
            leant(ph(5.3), -54.0, 0.49, -0.06, 0.9),
            // Weighed in the hand, held up before the chest.
            weighing(ph(6.0)),
        ],
        6.5,
    )
}

/// Sitting up on the heel, the purse held up in the right hand to weigh it.
fn weighing(at: f32) -> Key {
    let mut k = leant(at, -30.0, 0.5, 0.0, 0.3);
    k.arm[1].flex += 40.0;
    k.arm[1].elbow += 55.0;
    k
}

fn body_keys() -> Vec<Key> {
    let ph = |t: f32| t / PAT_DOWN_SECS;
    vec![
        lying(0.0, 0.0),
        lying(ph(4.9), 0.0),
        lying(ph(5.3), -9.0),
        lying(ph(5.8), 0.0),
        lying(1.0, 0.0),
    ]
}

type Target = (Vec3, Vec3, Vec3);

/// A pat on the chest (`side` 0 its left), lifted `lift` off it.
fn chest(s: &Skeleton, m: &[Xf], side: usize, lift: f32) -> Target {
    let x = if side == 0 { -0.08 } else { 0.08 };
    (
        on(s, m, "chest", Vec3::new(x, 0.06, -0.13)) + Vec3::Y * lift,
        turned(s, m, "chest", Vec3::new(-1.0, 0.3, 0.0)).normalize(),
        turned(s, m, "chest", Vec3::Z),
    )
}

/// A pat on the front of the hip (`side` 0 its left), lifted `lift` off it.
fn hip(s: &Skeleton, m: &[Xf], side: usize, lift: f32) -> Target {
    let x = if side == 0 { -0.12 } else { 0.1 };
    (
        on(s, m, "hips", Vec3::new(x, 0.0, -0.13)) + Vec3::Y * lift,
        turned(s, m, "hips", Vec3::new(-1.0, -0.2, 0.0)).normalize(),
        turned(s, m, "hips", Vec3::Z),
    )
}

/// The purse at the left hip, the fingers round it.
fn purse(s: &Skeleton, m: &[Xf]) -> Target {
    (
        on(s, m, "hips", Vec3::new(-0.15, -0.06, -0.11)),
        turned(s, m, "hips", Vec3::new(-0.3, -1.0, 0.0)).normalize(),
        turned(s, m, "hips", Vec3::new(-1.0, 0.0, 0.3)).normalize(),
    )
}

/// The belt over the belly, held down.
fn belt(s: &Skeleton, m: &[Xf]) -> Target {
    (
        on(s, m, "hips", Vec3::new(-0.03, 0.04, -0.14)),
        turned(s, m, "hips", Vec3::new(-1.0, 0.0, 0.0)),
        turned(s, m, "hips", Vec3::Z),
    )
}

/// Under the coat's front at the left breast, the back of the hand up.
fn under_coat(s: &Skeleton, m: &[Xf]) -> Target {
    (
        on(s, m, "chest", Vec3::new(-0.1, 0.04, -0.1)),
        turned(s, m, "chest", Vec3::new(-1.0, 0.4, 0.0)).normalize(),
        turned(s, m, "chest", Vec3::Z),
    )
}

/// The coat's edge at the right breast, lifted open.
fn coat_edge(s: &Skeleton, m: &[Xf]) -> Target {
    (
        on(s, m, "chest", Vec3::new(0.05, 0.02, -0.13)) + Vec3::Y * 0.05,
        turned(s, m, "chest", Vec3::new(-1.0, 0.0, 0.0)),
        turned(s, m, "chest", Vec3::new(1.0, 0.0, 0.5)).normalize(),
    )
}

/// A pat's lift at `t` for a hand (`side`): the two hands in turn, five pats a second
/// between them.
fn pat(t: f32, side: usize) -> f32 {
    let w = (t * std::f32::consts::TAU * 2.5).sin();
    0.045 * if side == 0 { w.max(0.0) } else { (-w).max(0.0) }
}

fn mix(a: Target, b: Target, u: f32) -> Target {
    let u = u * u * (3.0 - 2.0 * u);
    (
        a.0.lerp(b.0, u),
        a.1.lerp(b.1, u).normalize_or_zero(),
        a.2.lerp(b.2, u).normalize_or_zero(),
    )
}

/// Where a hand (`side`) is at `t`: each mark from its time, moving on to the next over the
/// last quarter second before it.
fn marks(s: &Skeleton, m: &[Xf], t: f32, side: usize) -> Target {
    let at = |i: usize, t: f32| -> Target {
        match (side, i) {
            (_, 0) => chest(s, m, side, pat(t, side)),
            (0, 1) => coat_edge(s, m),
            (1, 1) => under_coat(s, m),
            (_, 2) => hip(s, m, side, pat(t, side)),
            (0, 3) => belt(s, m),
            (1, 3) => purse(s, m),
            _ => unreachable!(),
        }
    };
    const FROM: [f32; 4] = [0.0, 2.6, 3.5, 4.5];
    const MOVE: f32 = 0.25;
    let i = FROM.iter().rposition(|&f| t >= f).unwrap_or(0);
    let here = at(i, t);
    match FROM.get(i + 1) {
        Some(&next) if t > next - MOVE => mix(here, at(i + 1, t), (t - (next - MOVE)) / MOVE),
        _ => here,
    }
}

fn left(s: &Skeleton, m: &[Xf], t: f32) -> Target {
    marks(s, m, t, 0)
}

fn right(s: &Skeleton, m: &[Xf], t: f32) -> Target {
    marks(s, m, t, 1)
}

fn pair() -> Pair {
    let hand = |grip: Grip, side: usize, off: f32| Hand {
        own: None,
        grip: Some(grip),
        hold: vec![(0.9, 0.0), (1.25, 1.0), (off, 1.0), (off + 0.35, 0.0)],
        elbow: Vec3::new(if side == 0 { -0.7 } else { 0.7 }, -0.6, 0.2),
    };
    Pair {
        secs: PAT_DOWN_SECS,
        attacker: thief_keys(),
        victim: body_keys(),
        attacker_hands: [hand(left, 0, 5.5), hand(right, 1, PURSE_TAKEN_AT)],
        victim_hands: [Hand::free(), Hand::free()],
        attacker_floor: vec![(0.0, 0.0)],
        victim_floor: vec![(0.0, 1.0)],
        events: vec![(PURSE_TAKEN_AT, "purse_taken")],
        victim_at: body_from(),
    }
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let [thief, body] = pair_clips_rerooted(s, &pair(), PAT_DOWN, PATTED_DOWN, (0.0, Vec3::ZERO));
    let after = (PURSE_TAKEN_AT, PAT_DOWN_SECS + 1.0);
    vec![
        window(thief, PURSE_GRABBED, PAT_DOWN_SECS, after),
        window(body, PURSE_OFF, PAT_DOWN_SECS, after),
    ]
}

pub(super) fn states() -> Vec<StateDef> {
    vec![StateDef {
        name: PATTED_DOWN.into(),
        node: NodeDef::one_shot(PATTED_DOWN),
        speed: 1.0,
        speed_param: None,
    }]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    vec![
        TransitionDef::new("*", PATTED_DOWN, Condition::trigger(PATTED_DOWN), 0.25),
        TransitionDef::new(PATTED_DOWN, ON_STRETCHER, Condition::Finished, 0.0),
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

    fn clip(s: &Skeleton, name: &str) -> AnimationClip {
        super::super::clips(s)
            .into_iter()
            .find(|c| c.name == name)
            .unwrap()
    }

    fn lowest(m: &[Xf]) -> (f32, usize) {
        m.iter()
            .enumerate()
            .map(|(i, x)| (x.t.y, i))
            .fold((f32::MAX, 0), |a, b| if b.0 < a.0 { b } else { a })
    }

    #[test]
    fn the_hands_pat_him_down_and_take_the_purse() {
        let s = super::super::skeleton();
        let (thief, body) = (clip(&s, PAT_DOWN), clip(&s, PATTED_DOWN));
        let flat = posed(&s, &clip(&s, ON_STRETCHER), 0.0);
        for t in [0.0, PAT_DOWN_SECS] {
            let m = posed(&s, &body, t);
            for b in ["hips", "head", "foot_r", "hand_r"] {
                let (p, q) = (m[s.bone(b)].t, flat[s.bone(b)].t);
                assert!(p.distance(q) < 0.04, "{b} at {t}: {p}, flat {q}");
            }
        }
        // Rocked toward the thief as the purse comes away.
        let rocked = posed(&s, &body, 5.3);
        assert!(rocked[s.bone("upper_arm_l")].t.y > flat[s.bone("upper_arm_l")].t.y + 0.015);
        let r = Quat::from_rotation_y(FRISK_TURN.to_radians());
        let mut misses = vec![];
        for t in [1.5, 2.0, 3.0, 3.8, 4.9, 5.3] {
            let b = posed(&s, &body, t);
            let m = posed(&s, &thief, t);
            for (side, grip) in [(0, left as Grip), (1, right as Grip)] {
                let (want, ..) = grip(&s, &b, t);
                let got = r * m[s.bone(HAND[side])].t + FRISKER_AT;
                if got.distance(want) >= 0.08 {
                    misses.push(format!("hand {side} at {t}: {got} for {want}"));
                }
            }
        }
        assert!(misses.is_empty(), "{misses:#?}");
        let flat_low = lowest(&flat).0;
        for i in 0..=(PAT_DOWN_SECS * 10.0) as usize {
            let t = i as f32 * 0.1;
            for (c, floor) in [(&body, flat_low - 0.015), (&thief, -0.02)] {
                let (low, at) = lowest(&posed(&s, c, t));
                assert!(low > floor, "{} at {t}: {} at {low}", c.name, s.names[at]);
            }
        }
        let curve = |c: &AnimationClip, name: &str, t: f32| {
            c.curves
                .iter()
                .find(|k| k.name == name)
                .and_then(|k| k.track.sample(t))
                .unwrap_or(-1.0)
        };
        assert_eq!(curve(&body, PURSE_OFF, 5.0), 0.0);
        assert_eq!(curve(&body, PURSE_OFF, 6.0), 1.0);
        assert_eq!(curve(&thief, PURSE_GRABBED, 6.0), 1.0);
    }
}
