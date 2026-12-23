//! Tying the wrists of someone lying on its face ([`crate::tie`] plays the captor's side and
//! draws the rope).
//!
//! * The body lies on its face (`out_cold_front`, its hips at `KO_LIES_AT`). Kneel the
//!   captor at its right hip ([`TIER_AT`], turned [`TIE_TURN`]) and fire `tie_wrists` on the
//!   captor and `wrists_tied` on the body in the same frame ([`TIE_SECS`]): the captor takes
//!   both wrists and draws them up behind the back, crosses them under the left hand, winds
//!   the rope round them with the right, knots it and pulls it tight (event `bound` at
//!   [`BOUND_TIGHT_AT`]: the body's `wrists_bound` goes to 1 and the rope shows), and stands.
//! * The body's root stays where it is; it lies on in [`TIED_FACE_DOWN`] (on its face, the
//!   wrists crossed on the small of the back, breathing). Firing `tied_face_down` puts any
//!   body straight there (set its `wrists_bound` too). Character frame, a 1.8 m body.

use super::first_aid::{kneel_through, leant, window};
use super::takedown::{Grip, Hand, Pair, face_down, on, pair_clips_rerooted, turned};
use super::*;

pub const TIE_WRISTS: &str = "tie_wrists";
pub const WRISTS_TIED: &str = "wrists_tied";
/// Lying on the face, tied (a state and its looping clip).
pub const TIED_FACE_DOWN: &str = "tied_face_down";
pub const TIE_SECS: f32 = 7.4;
/// The knot pulled tight (event `bound`), s.
pub const BOUND_TIGHT_AT: f32 = 5.4;
/// Curves: the coil of rope in the captor's right hand while it winds; the body's rope on
/// (from [`BOUND_TIGHT_AT`]).
pub const ROPE_IN_HAND: &str = "rope_in_hand";
pub const WRISTS_ROPED: &str = "wrists_roped";
/// Where the captor kneels (body frame, m, × height / 1.8): by the right hip of a body lying
/// on its face, turned this far from the body's facing (degrees about up).
pub const TIER_AT: Vec3 = Vec3::new(0.5, 0.0, -0.86);
pub const TIE_TURN: f32 = 90.0;

/// The lying body's root in the captor's frame.
fn body_from() -> (f32, Vec3) {
    (-TIE_TURN, Vec3::new(TIER_AT.z, 0.0, -TIER_AT.x))
}

/// An arm drawn back, the wrists crossed on the small of the back (the same on its face or on
/// its feet).
pub(super) const TIED_ARM: Arm = Arm {
    flex: -40.0,
    abduct: -20.0,
    twist: 80.0,
    elbow: 80.0,
    wrist: 0.0,
    ..Arm::HANG
};

/// On its face, the arms drawn `u` (0..1) of the way from its sides to crossed on the small
/// of its back.
pub(super) fn face_down_tied(at: f32, u: f32) -> Key {
    let mut k = face_down(at);
    let tied = TIED_ARM;
    let free = k.arm[0];
    let lerp = |a: f32, b: f32| a + (b - a) * u;
    // On the way up the arms swing out a little to clear the hips.
    let out = 18.0 * (u * std::f32::consts::PI).sin();
    let arm = Arm {
        flex: lerp(free.flex, tied.flex),
        abduct: lerp(free.abduct, tied.abduct) + out,
        twist: lerp(free.twist, tied.twist),
        elbow: lerp(free.elbow, tied.elbow),
        wrist: lerp(free.wrist, tied.wrist),
        ..free
    };
    k.arm = [arm; 2];
    k
}

fn captor_keys() -> Vec<Key> {
    let ph = |t: f32| t / TIE_SECS;
    kneel_through(
        TIE_SECS,
        vec![
            // Reaching for the wrists at its sides.
            leant(ph(1.2), -58.0, 0.48, -0.08, 0.4),
            // Drawn up behind the back.
            leant(ph(1.9), -58.0, 0.48, -0.08, 0.6),
            leant(ph(2.4), -52.0, 0.49, -0.05, 0.7),
            // Winding.
            leant(ph(3.4), -44.0, 0.5, -0.02, 0.5),
            leant(ph(4.6), -46.0, 0.5, -0.02, 0.5),
            // The knot pulled tight.
            leant(ph(BOUND_TIGHT_AT), -36.0, 0.51, 0.02, 0.9),
            leant(ph(5.8), -44.0, 0.5, -0.02, 0.3),
        ],
        6.3,
    )
}

fn body_keys() -> Vec<Key> {
    let ph = |t: f32| t / TIE_SECS;
    vec![
        face_down_tied(0.0, 0.0),
        face_down_tied(ph(1.2), 0.0),
        face_down_tied(ph(1.8), 0.5),
        face_down_tied(ph(2.4), 1.0),
        face_down_tied(1.0, 1.0),
    ]
}

type Target = (Vec3, Vec3, Vec3);

/// Round a wrist of the body (`side` 0 its left), the fingers over it.
fn wrist(s: &Skeleton, m: &[Xf], side: usize) -> Target {
    let x = if side == 0 { -1.0 } else { 1.0 };
    (
        on(s, m, HAND[side], Vec3::new(0.0, 0.03, 0.0)),
        turned(s, m, HAND[side], Vec3::new(-x, 0.0, 0.0)),
        turned(s, m, HAND[side], Vec3::Z),
    )
}

/// Where the crossed wrists are, and the way across them (the body's own right).
fn crossed(s: &Skeleton, m: &[Xf]) -> (Vec3, Vec3) {
    let l = on(s, m, HAND[0], Vec3::new(0.0, 0.03, 0.0));
    let r = on(s, m, HAND[1], Vec3::new(0.0, 0.03, 0.0));
    ((l + r) * 0.5, turned(s, m, "hips", Vec3::X))
}

/// Holding the crossed wrists down from above.
fn holding(s: &Skeleton, m: &[Xf]) -> Target {
    let (c, across) = crossed(s, m);
    (c + Vec3::Y * 0.035, across * -1.0, Vec3::NEG_Y)
}

/// The winding hand at `t`: three turns round the crossed wrists from [`WIND`], over,
/// out past the near side, under and back.
const WIND: (f32, f32) = (2.9, 4.8);
fn winding(s: &Skeleton, m: &[Xf], t: f32) -> Target {
    let (c, across) = crossed(s, m);
    let u = ((t - WIND.0) / (WIND.1 - WIND.0)).clamp(0.0, 1.0);
    let a = u * std::f32::consts::TAU * 3.0;
    let r = 0.07;
    // Round the axis along the wrists (across the back), the circle in the plane of up and
    // along the body.
    let along = across.cross(Vec3::Y).normalize_or_zero();
    let point = c + (Vec3::Y * a.cos() + along * a.sin()) * r + across * 0.06;
    (point, across * -1.0, (c - point).normalize_or_zero())
}

/// The knot on top of the wrists (`side` 0 the captor's left hand, nearer the body's feet).
fn knot(s: &Skeleton, m: &[Xf], side: usize) -> Target {
    let (c, across) = crossed(s, m);
    let along = across.cross(Vec3::Y).normalize_or_zero();
    let d = if side == 0 { 0.04 } else { -0.04 };
    (c + Vec3::Y * 0.04 + along * d, across * -1.0, Vec3::NEG_Y)
}

fn mix(a: Target, b: Target, u: f32) -> Target {
    let u = u.clamp(0.0, 1.0);
    let u = u * u * (3.0 - 2.0 * u);
    (
        a.0.lerp(b.0, u),
        a.1.lerp(b.1, u).normalize_or_zero(),
        a.2.lerp(b.2, u).normalize_or_zero(),
    )
}

/// The captor's left hand: the body's near (right) wrist, then both held crossed, then the
/// knot.
fn left(s: &Skeleton, m: &[Xf], t: f32) -> Target {
    if t < 2.5 {
        wrist(s, m, 1)
    } else if t < 5.0 {
        mix(wrist(s, m, 1), holding(s, m), (t - 2.5) / 0.3)
    } else {
        mix(holding(s, m), knot(s, m, 0), (t - 5.0) / 0.25)
    }
}

/// The right hand: the far (left) wrist, then winding, then the knot.
fn right(s: &Skeleton, m: &[Xf], t: f32) -> Target {
    if t < 2.6 {
        wrist(s, m, 0)
    } else if t < 5.0 {
        mix(wrist(s, m, 0), winding(s, m, t), (t - 2.6) / 0.3)
    } else {
        mix(winding(s, m, t), knot(s, m, 1), (t - 5.0) / 0.25)
    }
}

fn pair() -> Pair {
    let hand = |grip: Grip, side: usize| Hand {
        own: None,
        grip: Some(grip),
        hold: vec![(1.1, 0.0), (1.9, 1.0), (5.7, 1.0), (6.1, 0.0)],
        elbow: Vec3::new(if side == 0 { -0.7 } else { 0.7 }, -0.6, 0.2),
    };
    Pair {
        secs: TIE_SECS,
        attacker: captor_keys(),
        victim: body_keys(),
        attacker_hands: [hand(left, 0), hand(right, 1)],
        victim_hands: [Hand::free(), Hand::free()],
        attacker_floor: vec![(0.0, 0.0)],
        victim_floor: vec![(0.0, 1.0)],
        events: vec![(BOUND_TIGHT_AT, "bound")],
        victim_at: body_from(),
    }
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let [captor, body] =
        pair_clips_rerooted(s, &pair(), TIE_WRISTS, WRISTS_TIED, (0.0, Vec3::ZERO));
    vec![
        window(captor, ROPE_IN_HAND, TIE_SECS, (2.6, BOUND_TIGHT_AT)),
        window(
            body,
            WRISTS_ROPED,
            TIE_SECS,
            (BOUND_TIGHT_AT, TIE_SECS + 1.0),
        ),
        super::takedown::lying(s, TIED_FACE_DOWN, face_down_tied(1.0, 1.0), true),
    ]
}

pub(super) fn states() -> Vec<StateDef> {
    vec![
        StateDef {
            name: WRISTS_TIED.into(),
            node: NodeDef::one_shot(WRISTS_TIED),
            speed: 1.0,
            speed_param: None,
        },
        StateDef {
            name: TIED_FACE_DOWN.into(),
            node: NodeDef::clip(TIED_FACE_DOWN),
            speed: 1.0,
            speed_param: None,
        },
    ]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    vec![
        TransitionDef::new("*", WRISTS_TIED, Condition::trigger(WRISTS_TIED), 0.25),
        // Put down already tied (a captive found so, or loaded in).
        TransitionDef::new(
            "*",
            TIED_FACE_DOWN,
            Condition::trigger(TIED_FACE_DOWN),
            0.25,
        ),
        TransitionDef::new(WRISTS_TIED, TIED_FACE_DOWN, Condition::Finished, 0.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::takedown::KO_LIES_AT;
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
    fn the_wrists_are_drawn_back_wound_and_knotted() {
        let s = super::super::skeleton();
        let (captor, body) = (clip(&s, TIE_WRISTS), clip(&s, WRISTS_TIED));
        let front = posed(&s, &clip(&s, OUT_COLD_FRONT), 0.0);
        let tied = posed(&s, &clip(&s, TIED_FACE_DOWN), 0.0);
        let start = posed(&s, &body, 0.0);
        let end = posed(&s, &body, TIE_SECS);
        for b in ["hips", "head", "foot_r", "hand_r", "hand_l"] {
            let i = s.bone(b);
            assert!(start[i].t.distance(front[i].t) < 0.04, "{b} at the start");
            assert!(end[i].t.distance(tied[i].t) < 0.04, "{b} at the end");
        }
        // The wrists crossed on the small of the back.
        let (l, r) = (tied[s.bone("hand_l")].t, tied[s.bone("hand_r")].t);
        assert!(l.distance(r) < 0.1, "wrists apart: {l} {r}");
        assert!(
            l.y > 0.24 && (l.z - KO_LIES_AT.z).abs() < 0.25,
            "wrists at {l}"
        );
        let rot = Quat::from_rotation_y(TIE_TURN.to_radians());
        let mut misses = vec![];
        for t in [2.0, 2.4, 3.0, 3.6, 4.2, BOUND_TIGHT_AT] {
            let b = posed(&s, &body, t);
            let m = posed(&s, &captor, t);
            for (side, grip) in [(0, left as Grip), (1, right as Grip)] {
                let (want, ..) = grip(&s, &b, t);
                let got = rot * m[s.bone(HAND[side])].t + TIER_AT;
                if got.distance(want) >= 0.08 {
                    misses.push(format!("hand {side} at {t}: {got} for {want}"));
                }
            }
        }
        assert!(misses.is_empty(), "{misses:#?}");
        let flat_low = lowest(&front).0;
        for i in 0..=(TIE_SECS * 10.0) as usize {
            let t = i as f32 * 0.1;
            for (c, floor) in [(&body, flat_low - 0.015), (&captor, -0.02)] {
                let (low, at) = lowest(&posed(&s, c, t));
                assert!(low > floor, "{} at {t}: {} at {low}", c.name, s.names[at]);
            }
        }
    }
}
