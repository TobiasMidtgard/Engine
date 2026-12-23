//! First aid for someone lying hurt on their back ([`crate::first_aid`] plays the helper's
//! side and draws the bandage, its roll and the flask).
//!
//! * **Binding a thigh.** The helper kneels at the hurt one's right thigh ([`BINDER_AT`],
//!   turned [`AID_TURN`]) and fires `bind_leg` with `leg_bound` on the body ([`BIND_LEG_SECS`]):
//!   both hands press on the wound, then the left lifts the knee while the right winds a
//!   bandage twice round the thigh, both tie it off on top (event `bound` at [`BOUND_AT`]: the
//!   body's `bandaged_leg` goes to 1 and the bandage shows), the knee is let down and the
//!   helper stands.
//! * **Giving water.** The helper kneels at the head ([`WATERER_AT`], turned [`AID_TURN`]) and
//!   fires `give_drink` with `drink_given` on the body ([`DRINK_SECS`]): the left hand slides
//!   under the head and raises it and the shoulders, the right brings a flask to the lips and
//!   tips it (event `drank` at [`DRANK_AT`]), the head is laid down and the helper stands.
//! * The body's root stays where it is; it lies on in `on_stretcher` (on its back).
//! * **Where it fell.** On a body lying in `downed_back` (after a collapse or a knockout),
//!   fire `leg_bound_downed` or `drink_given_downed` on the body instead, with the helper at
//!   [`BINDER_AT_DOWNED`] or [`WATERER_AT_DOWNED`] (the same helper clips): the root stays put
//!   (no slide), the arms come in from where they lay to the sides and go back out after,
//!   and the body lies on in `downed_back`, ready for `get_up_back`.
//!   Character frame, a 1.8 m body.

use super::takedown::{Grip, Hand, Pair, kneeling, on, pair_clips_rerooted, turned};
use super::*;

pub const BIND_LEG: &str = "bind_leg";
pub const LEG_BOUND: &str = "leg_bound";
pub const BIND_LEG_SECS: f32 = 7.6;
/// The bandage is tied (event `bound`), s.
pub const BOUND_AT: f32 = 5.6;
pub const GIVE_DRINK: &str = "give_drink";
pub const DRINK_GIVEN: &str = "drink_given";
pub const DRINK_SECS: f32 = 6.8;
/// The flask tipped at the lips (event `drank`), s.
pub const DRANK_AT: f32 = 3.6;
/// Curves on the helper's clips: the bandage roll and the flask in the right hand; on the
/// body's: the bandage on (from [`BOUND_AT`]).
pub const BANDAGE_ROLL: &str = "bandage_roll";
pub const AID_FLASK: &str = "aid_flask";
pub const THIGH_BOUND: &str = "thigh_bound";
/// Where the helper kneels (body frame, m, × height / 1.8): by the right thigh to bind it,
/// by the head to give water; turned this far from the body's facing (degrees about up).
pub const BINDER_AT: Vec3 = Vec3::new(0.5, 0.0, -0.36);
pub const WATERER_AT: Vec3 = Vec3::new(0.56, 0.0, 0.5);
pub const AID_TURN: f32 = 90.0;
/// The same on a body lying where it fell (`downed_back`, hips [`DOWNED_AID_SHIFT`] further
/// back from its root than `on_stretcher`'s).
pub const LEG_BOUND_DOWNED: &str = "leg_bound_downed";
pub const DRINK_GIVEN_DOWNED: &str = "drink_given_downed";
pub const DOWNED_AID_SHIFT: f32 = GET_UP_BACK_HIPS.z - FLAT_HIPS_Z;
pub const BINDER_AT_DOWNED: Vec3 = Vec3::new(BINDER_AT.x, 0.0, BINDER_AT.z + DOWNED_AID_SHIFT);
pub const WATERER_AT_DOWNED: Vec3 = Vec3::new(WATERER_AT.x, 0.0, WATERER_AT.z + DOWNED_AID_SHIFT);
/// `on_stretcher`'s hips, back from the root (m).
const FLAT_HIPS_Z: f32 = -0.1;
/// How long the arms take to come in from where they lay, and to go back out (s).
const ARMS_IN: f32 = 0.8;

/// The lying body's root in the helper's frame.
fn body_from(at: Vec3) -> (f32, Vec3) {
    (-AID_TURN, Vec3::new(at.z, 0.0, -at.x))
}

/// On its back, the right knee raised `knee` (0..1) and the head and shoulders `head` (0..1).
fn lying(at: f32, knee: f32, head: f32) -> Key {
    let flat = super::stretcher::flat_on_back();
    let mut leg = flat.leg;
    leg[1][0] += 38.0 * knee;
    leg[1][2] += 70.0 * knee;
    let mut spine = flat.spine;
    for (i, d) in [-14.0, -16.0, -16.0, -18.0].into_iter().enumerate() {
        spine[i] += d * head;
    }
    let mut arm = flat.arm;
    // Raised, the arms hang back a little toward the ground.
    for a in &mut arm {
        a.flex -= 14.0 * head;
        a.elbow += 16.0 * head;
    }
    Key {
        at,
        leg,
        spine,
        arm,
        ..flat
    }
}

/// The helper kneeling, leant `pitch` over the body, the hips `y` high and `z` forward (−).
pub(super) fn leant(at: f32, pitch: f32, y: f32, z: f32, effort: f32) -> Key {
    let mut k = kneeling(at, effort);
    let bend = (pitch * 0.2).min(0.0);
    // Sat lower toward the heel or leant out over the body, the front ankle bends so its toes
    // stay up, and the front foot sits a little further out.
    let low = (0.55 - y).max(0.0);
    let fore = (-z - 0.1).max(0.0);
    k.leg[0][3] += (low * 500.0 + fore * 120.0).max(40.0);
    k.plant[2] = Some(Vec3::new(
        -0.22,
        0.08 + low * 0.1,
        -0.12 - low * 0.8 - fore * 0.8,
    ));
    Key {
        hips: Vec3::new(0.06, y, z),
        pitch,
        spine: [bend, bend, bend * 0.6, 8.0],
        ..k
    }
}

/// Half down, the right foot lifted back to go down onto that knee (or coming up off it).
fn stepping_back(at: f32) -> Key {
    let k = kneeling(at, 0.2);
    Key {
        hips: Vec3::new(0.04, 0.78, 0.04),
        pitch: -10.0,
        leg: [[40.0, 4.0, 46.0, 18.0], [-4.0, 4.0, 60.0, 14.0]],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.21, 0.08, -0.08)),
            Some(Vec3::new(0.22, 0.22, 0.32)),
        ],
        ..k
    }
}

/// Up, the right foot set down beside the left.
fn standing(at: f32) -> Key {
    Key {
        at,
        plant: [
            None,
            None,
            Some(Vec3::new(-0.117, 0.073, -0.03)),
            Some(Vec3::new(0.117, 0.073, -0.03)),
        ],
        ..Key::STAND
    }
}

/// Down onto one knee, the keys between (s, as phases of `secs`), and up again.
pub(super) fn kneel_through(secs: f32, between: Vec<Key>, up_from: f32) -> Vec<Key> {
    let ph = |t: f32| t / secs;
    let mut keys = vec![
        Key {
            at: 0.0,
            ..Key::STAND
        },
        stepping_back(ph(0.4)),
        kneeling(ph(0.8), 0.3),
    ];
    keys.extend(between);
    keys.push(kneeling(ph(up_from), 0.3));
    keys.push(stepping_back(ph(up_from + 0.4)));
    keys.push(standing(1.0));
    keys
}

// Binding the thigh.

fn binder_keys() -> Vec<Key> {
    let ph = |t: f32| t / BIND_LEG_SECS;
    kneel_through(
        BIND_LEG_SECS,
        vec![
            // Both hands on the wound, leaning their weight on it.
            leant(ph(1.3), -58.0, 0.48, -0.06, 0.6),
            leant(ph(2.3), -60.0, 0.48, -0.08, 0.9),
            // The knee lifted, winding.
            leant(ph(2.8), -50.0, 0.5, -0.04, 0.5),
            leant(ph(4.0), -52.0, 0.5, -0.06, 0.6),
            leant(ph(5.2), -50.0, 0.5, -0.04, 0.6),
            // Tied off, pulled tight.
            leant(ph(BOUND_AT), -46.0, 0.5, 0.0, 0.9),
            leant(ph(6.2), -50.0, 0.5, -0.04, 0.4),
        ],
        6.7,
    )
}

fn bound_keys() -> Vec<Key> {
    let ph = |t: f32| t / BIND_LEG_SECS;
    vec![
        lying(0.0, 0.0, 0.0),
        lying(ph(2.4), 0.0, 0.0),
        lying(ph(2.9), 1.0, 0.0),
        lying(ph(5.8), 1.0, 0.0),
        lying(ph(6.4), 0.0, 0.0),
        lying(1.0, 0.0, 0.0),
    ]
}

/// The wound on the front of the right thigh, two hands' width above the knee: a hand
/// pressed on it (`side` 0 the left hand, toward the hip), the fingers across the thigh.
fn wound(s: &Skeleton, m: &[Xf], side: usize) -> (Vec3, Vec3, Vec3) {
    let y = if side == 0 { -0.16 } else { -0.27 };
    (
        on(s, m, UPPER_LEG[1], Vec3::new(0.0, y, -0.1)),
        turned(s, m, UPPER_LEG[1], Vec3::new(-1.0, 0.0, 0.0)),
        turned(s, m, UPPER_LEG[1], Vec3::Z),
    )
}

/// Under the raised knee, holding it up.
fn under_knee(s: &Skeleton, m: &[Xf]) -> (Vec3, Vec3, Vec3) {
    (
        on(s, m, LOWER_LEG[1], Vec3::new(0.0, -0.06, 0.07)),
        turned(s, m, LOWER_LEG[1], Vec3::new(-1.0, 0.0, 0.0)),
        turned(s, m, LOWER_LEG[1], Vec3::NEG_Z),
    )
}

/// Where the winding hand is round the thigh at `t`: two turns from [`WIND`], over the top,
/// out, under (as the knee holds the thigh up) and in.
const WIND: (f32, f32) = (2.9, 5.1);
fn round_thigh(s: &Skeleton, m: &[Xf], t: f32) -> (Vec3, Vec3, Vec3) {
    let u = ((t - WIND.0) / (WIND.1 - WIND.0)).clamp(0.0, 1.0);
    let a = u * std::f32::consts::TAU * 2.0;
    // Round the thigh's own axis (down it, as at rest), from its front.
    let r = 0.1;
    let off = Vec3::new(r * a.sin(), -0.27, -r * a.cos());
    let point = on(s, m, UPPER_LEG[1], off);
    let centre = on(s, m, UPPER_LEG[1], Vec3::new(0.0, -0.27, 0.0));
    (
        point,
        turned(s, m, UPPER_LEG[1], Vec3::new(a.cos(), 0.0, a.sin())),
        (centre - point).normalize_or_zero(),
    )
}

/// Tying off on top of the thigh.
fn tie(s: &Skeleton, m: &[Xf], side: usize) -> (Vec3, Vec3, Vec3) {
    let x = if side == 0 { -0.05 } else { 0.05 };
    (
        on(s, m, UPPER_LEG[1], Vec3::new(x, -0.27, -0.12)),
        turned(s, m, UPPER_LEG[1], Vec3::new(x.signum(), -0.3, 0.0)),
        turned(s, m, UPPER_LEG[1], Vec3::Z),
    )
}

fn binder_left(s: &Skeleton, m: &[Xf], t: f32) -> (Vec3, Vec3, Vec3) {
    if t < 2.5 {
        wound(s, m, 0)
    } else if t < 5.25 {
        under_knee(s, m)
    } else {
        tie(s, m, 0)
    }
}

fn binder_right(s: &Skeleton, m: &[Xf], t: f32) -> (Vec3, Vec3, Vec3) {
    if t < 2.6 {
        wound(s, m, 1)
    } else if t < 5.2 {
        round_thigh(s, m, t)
    } else {
        tie(s, m, 1)
    }
}

const BIND_HOLD: [[(f32, f32); 4]; 2] = [
    [(0.9, 0.0), (1.3, 1.0), (6.0, 1.0), (6.4, 0.0)],
    [(0.9, 0.0), (1.3, 1.0), (6.0, 1.0), (6.4, 0.0)],
];

fn bind() -> Pair {
    let hand = |grip: Grip, side: usize| Hand {
        own: None,
        grip: Some(grip),
        hold: BIND_HOLD[side].to_vec(),
        elbow: Vec3::new(if side == 0 { -0.7 } else { 0.7 }, -0.6, 0.2),
    };
    Pair {
        secs: BIND_LEG_SECS,
        attacker: binder_keys(),
        victim: bound_keys(),
        attacker_hands: [hand(binder_left, 0), hand(binder_right, 1)],
        victim_hands: [Hand::free(), Hand::free()],
        attacker_floor: vec![(0.0, 0.0)],
        victim_floor: vec![(0.0, 1.0)],
        events: vec![(BOUND_AT, "bound")],
        victim_at: body_from(BINDER_AT),
    }
}

// Giving water.

fn waterer_keys() -> Vec<Key> {
    let ph = |t: f32| t / DRINK_SECS;
    kneel_through(
        DRINK_SECS,
        vec![
            // The left hand in under the head.
            leant(ph(1.4), -56.0, 0.48, -0.06, 0.4),
            // Raising it, the flask to the lips.
            leant(ph(2.2), -48.0, 0.47, -0.04, 0.6),
            leant(ph(DRANK_AT), -46.0, 0.47, -0.04, 0.5),
            leant(ph(4.4), -48.0, 0.47, -0.04, 0.5),
            // Laying it down.
            leant(ph(5.0), -54.0, 0.48, -0.06, 0.4),
        ],
        5.8,
    )
}

fn given_keys() -> Vec<Key> {
    let ph = |t: f32| t / DRINK_SECS;
    vec![
        lying(0.0, 0.0, 0.0),
        lying(ph(1.5), 0.0, 0.0),
        lying(ph(2.3), 0.0, 1.0),
        lying(ph(4.5), 0.0, 1.0),
        lying(ph(5.1), 0.0, 0.0),
        lying(1.0, 0.0, 0.0),
    ]
}

/// Under the back of the head, cupping it.
fn under_head(s: &Skeleton, m: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    (
        on(s, m, "neck", Vec3::new(0.02, 0.06, 0.08)),
        turned(s, m, "neck", Vec3::new(-1.0, 0.3, 0.0)),
        turned(s, m, "neck", Vec3::NEG_Z),
    )
}

/// The flask's fist before the mouth, tipped to it.
fn at_lips(s: &Skeleton, m: &[Xf], t: f32) -> (Vec3, Vec3, Vec3) {
    // Coming in from beside the face, then right at the lips.
    let u = ((t - 2.2) / (DRANK_AT - 2.2)).clamp(0.0, 1.0);
    let off = Vec3::new(0.1 - 0.06 * u, 0.0, -0.2 + 0.04 * u);
    (
        on(s, m, "head", off),
        turned(s, m, "head", Vec3::new(-0.6, 0.6, 0.0)),
        turned(s, m, "head", Vec3::new(-1.0, 0.0, 0.0)),
    )
}

fn give() -> Pair {
    Pair {
        secs: DRINK_SECS,
        attacker: waterer_keys(),
        victim: given_keys(),
        attacker_hands: [
            Hand {
                own: None,
                grip: Some(under_head as Grip),
                hold: vec![(1.0, 0.0), (1.4, 1.0), (5.1, 1.0), (5.5, 0.0)],
                elbow: Vec3::new(-0.7, -0.6, 0.2),
            },
            Hand {
                own: None,
                grip: Some(at_lips as Grip),
                hold: vec![(1.9, 0.0), (2.6, 1.0), (4.3, 1.0), (4.9, 0.0)],
                elbow: Vec3::new(0.7, -0.6, 0.2),
            },
        ],
        victim_hands: [Hand::free(), Hand::free()],
        attacker_floor: vec![(0.0, 0.0)],
        victim_floor: vec![(0.0, 1.0)],
        events: vec![(DRANK_AT, "drank")],
        victim_at: body_from(WATERER_AT),
    }
}

/// `keys` (on `on_stretcher`'s root) begun and ended with the arms as they lie in
/// `downed_back`, brought in to the sides over [`ARMS_IN`] and back out at the end.
fn from_downed(keys: Vec<Key>, secs: f32) -> Vec<Key> {
    let [down, ..] = get_up_back_keys();
    let back = Vec3::new(0.0, 0.0, DOWNED_AID_SHIFT);
    let out = |k: Key, at: f32| Key {
        at,
        arm: down.arm,
        elbow: down.elbow,
        plant: [
            down.plant[0].map(|p| p - back),
            down.plant[1].map(|p| p - back),
            None,
            None,
        ],
        ..k
    };
    let (first, last) = (keys[0], keys[keys.len() - 1]);
    let (a, b) = (ARMS_IN / secs, 1.0 - ARMS_IN / secs);
    let mut v = vec![out(first, 0.0), Key { at: a, ..first }];
    v.extend(keys.into_iter().filter(|k| k.at > a && k.at < b));
    v.extend([Key { at: b, ..last }, out(last, 1.0)]);
    v
}

/// A pair's body clip on a body lying where it fell: the keys from [`from_downed`], the root
/// where `downed_back` has it.
fn downed_pair(p: Pair) -> Pair {
    Pair {
        victim: from_downed(p.victim, p.secs),
        ..p
    }
}

/// A curve 1 from `on` to `off` (s) of a clip `secs` long.
pub(super) fn window(
    c: AnimationClip,
    name: &str,
    secs: f32,
    (from, to): (f32, f32),
) -> AnimationClip {
    let samples = (secs * 30.0) as usize + 1;
    c.with_curve(name, samples, move |ph| {
        let t = ph * secs;
        if (from..to).contains(&t) { 1.0 } else { 0.0 }
    })
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let [binder, bound] = pair_clips_rerooted(s, &bind(), BIND_LEG, LEG_BOUND, (0.0, Vec3::ZERO));
    let [waterer, given] =
        pair_clips_rerooted(s, &give(), GIVE_DRINK, DRINK_GIVEN, (0.0, Vec3::ZERO));
    let down = (0.0, Vec3::new(0.0, 0.0, -DOWNED_AID_SHIFT));
    let [_, bound_down] =
        pair_clips_rerooted(s, &downed_pair(bind()), BIND_LEG, LEG_BOUND_DOWNED, down);
    let [_, given_down] = pair_clips_rerooted(
        s,
        &downed_pair(give()),
        GIVE_DRINK,
        DRINK_GIVEN_DOWNED,
        down,
    );
    vec![
        window(
            bound_down,
            THIGH_BOUND,
            BIND_LEG_SECS,
            (BOUND_AT, BIND_LEG_SECS + 1.0),
        ),
        given_down,
        window(binder, BANDAGE_ROLL, BIND_LEG_SECS, (2.6, BOUND_AT)),
        window(
            bound,
            THIGH_BOUND,
            BIND_LEG_SECS,
            (BOUND_AT, BIND_LEG_SECS + 1.0),
        ),
        window(waterer, AID_FLASK, DRINK_SECS, (1.8, 5.2)),
        given,
    ]
}

pub(super) fn states() -> Vec<StateDef> {
    [LEG_BOUND, DRINK_GIVEN, LEG_BOUND_DOWNED, DRINK_GIVEN_DOWNED]
        .into_iter()
        .map(|name| StateDef {
            name: name.into(),
            node: NodeDef::one_shot(name),
            speed: 1.0,
            speed_param: None,
        })
        .collect()
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    [
        (LEG_BOUND, ON_STRETCHER),
        (DRINK_GIVEN, ON_STRETCHER),
        (LEG_BOUND_DOWNED, DOWNED),
        (DRINK_GIVEN_DOWNED, DOWNED),
    ]
    .into_iter()
    .flat_map(|(name, then)| {
        [
            TransitionDef::new("*", name, Condition::trigger(name), 0.25),
            TransitionDef::new(name, then, Condition::Finished, 0.0),
        ]
    })
    .collect()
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

    /// `m` (the helper's model frames, kneeling at `at`) in the body's frame.
    fn in_body_frame(mut m: Vec<Xf>, at: Vec3) -> Vec<Xf> {
        let r = Quat::from_rotation_y(AID_TURN.to_radians());
        for x in &mut m {
            x.t = r * x.t + at;
            x.r = r * x.r;
        }
        m
    }

    fn lowest(m: &[Xf]) -> f32 {
        m.iter().map(|x| x.t.y).fold(f32::MAX, f32::min)
    }

    /// The hands on their marks at `times`, the body flat at both ends, nothing in the ground.
    fn check(helper: &str, body: &str, secs: f32, at: Vec3, grips: [Grip; 2], times: &[f32]) {
        let s = super::super::skeleton();
        let rest = if body.ends_with("_downed") {
            DOWNED
        } else {
            ON_STRETCHER
        };
        let (helper, body) = (clip(&s, helper), clip(&s, body));
        let flat = posed(&s, &clip(&s, rest), 0.0);
        for t in [0.0, secs] {
            let m = posed(&s, &body, t);
            for b in ["hips", "head", "foot_r", "hand_r"] {
                let (p, q) = (m[s.bone(b)].t, flat[s.bone(b)].t);
                assert!(p.distance(q) < 0.04, "{b} at {t}: {p}, flat {q}");
            }
        }
        let mut misses = vec![];
        for &t in times {
            let m = in_body_frame(posed(&s, &helper, t), at);
            let b = posed(&s, &body, t);
            for side in 0..2 {
                let (want, ..) = grips[side](&s, &b, t);
                let got = m[s.bone(HAND[side])].t;
                if got.distance(want) >= 0.08 {
                    misses.push(format!("hand {side} at {t}: {got} for {want}"));
                }
            }
        }
        assert!(misses.is_empty(), "{}: {misses:#?}", helper.name);
        let flat_low = lowest(&posed(&s, &body, 0.0));
        for i in 0..=(secs * 10.0) as usize {
            let t = i as f32 * 0.1;
            for (c, floor) in [(&body, flat_low - 0.015), (&helper, -0.02)] {
                let m = posed(&s, c, t);
                let low = lowest(&m);
                let at = m.iter().position(|x| x.t.y == low).unwrap();
                assert!(low > floor, "{} at {t}: {} at {low}", c.name, s.names[at]);
            }
        }
    }

    #[test]
    fn the_thigh_is_pressed_wound_and_tied() {
        check(
            BIND_LEG,
            LEG_BOUND,
            BIND_LEG_SECS,
            BINDER_AT,
            [binder_left, binder_right],
            &[1.6, 2.2, 3.2, 3.5, 4.0, 4.6, BOUND_AT],
        );
    }

    #[test]
    fn the_head_is_raised_and_the_flask_held_to_the_lips() {
        check(
            GIVE_DRINK,
            DRINK_GIVEN,
            DRINK_SECS,
            WATERER_AT,
            [under_head, at_lips],
            &[2.8, 3.2, DRANK_AT, 4.0],
        );
    }

    #[test]
    fn where_it_fell_the_root_stays_and_the_arms_come_in_and_go_back_out() {
        assert_eq!(super::super::stretcher::flat_on_back().hips.z, FLAT_HIPS_Z);
        check(
            BIND_LEG,
            LEG_BOUND_DOWNED,
            BIND_LEG_SECS,
            BINDER_AT_DOWNED,
            [binder_left, binder_right],
            &[1.6, 2.2, 3.2, 4.0, BOUND_AT],
        );
        check(
            GIVE_DRINK,
            DRINK_GIVEN_DOWNED,
            DRINK_SECS,
            WATERER_AT_DOWNED,
            [under_head, at_lips],
            &[2.8, DRANK_AT, 4.0],
        );
    }

    #[test]
    fn the_roll_the_bandage_and_the_flask_come_and_go() {
        let s = super::super::skeleton();
        let at = |name: &str, curve: &str, t: f32| {
            let c = clip(&s, name);
            c.curves
                .iter()
                .find(|k| k.name == curve)
                .and_then(|k| k.track.sample(t))
                .unwrap_or(-1.0)
        };
        assert_eq!(at(BIND_LEG, BANDAGE_ROLL, 1.0), 0.0);
        assert_eq!(at(BIND_LEG, BANDAGE_ROLL, 4.0), 1.0);
        assert_eq!(at(BIND_LEG, BANDAGE_ROLL, 6.5), 0.0);
        assert_eq!(at(LEG_BOUND, THIGH_BOUND, 5.0), 0.0);
        assert_eq!(at(LEG_BOUND, THIGH_BOUND, 6.0), 1.0);
        assert_eq!(at(GIVE_DRINK, AID_FLASK, 1.0), 0.0);
        assert_eq!(at(GIVE_DRINK, AID_FLASK, 3.0), 1.0);
    }
}
