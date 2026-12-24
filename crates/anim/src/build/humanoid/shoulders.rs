//! A child riding on a grown-up's shoulders ([`crate::shoulders`] eases the carrier's side): the
//! child sits astride the neck, its shins down the carrier's chest and its hands on the
//! carrier's head; the carrier holds its shins and walks (or wades) on under it.
//!
//! * **Carrier**: the game's [`CHILD_ON_SHOULDERS`] (0/1) eases [`SHOULDER_RIDE`], a layer
//!   over the arms: both hands up at the chest holding the child's shins, over whatever the
//!   legs do.
//! * **Child**: the game's [`ON_SHOULDERS`] (0/1) takes it from moving to `riding_shoulders`
//!   and back. While it rides, the game puts its root at [`ride_root`] in the carrier's frame
//!   each frame (same yaw), which seats its hips on the carrier's shoulders whatever their
//!   heights.
//! * **Up and down**: fire [`LIFT_CHILD`] on the carrier and [`LIFTED_UP`] on the child
//!   together, standing [`CHILD_LIFT_FROM`] ahead of the carrier facing the same way (and set both
//!   params to 1): the carrier bends, takes it under the arms, swings it up over its head and
//!   down astride the neck, its hands sliding down to the shins ([`LIFT_CHILD_SECS`], event
//!   `child_up` at [`CHILD_UP_AT`]). While it plays the game moves the child's root along
//!   [`lift_root`] (phase 0..1; at 1 it is [`ride_root`]). [`SET_DOWN_CHILD`] with
//!   [`SET_DOWN`] is the same backwards ([`set_down_root`]; `child_down` at
//!   [`CHILD_DOWN_AT`]): drop both params when it ends.
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::camp::through;
use super::*;

/// The carrier's triggers (overlays) and the child's (states) that lift it up and set it down.
pub const LIFT_CHILD: &str = "lift_child";
pub const SET_DOWN_CHILD: &str = "set_down_child";
pub const LIFTED_UP: &str = "lifted_onto_shoulders";
pub const SET_DOWN: &str = "set_down_from_shoulders";
pub const LIFT_CHILD_SECS: f32 = 2.4;
/// When the child sits down on the shoulders (s into the lift), and when its feet touch the
/// ground again (s into the set-down).
pub const CHILD_UP_AT: f32 = 2.1;
pub const CHILD_DOWN_AT: f32 = 2.1;
/// Where the child stands to be lifted (and is set down), ahead of the carrier (its frame,
/// a 1.8 m carrier; scale by its height / 1.8).
pub const CHILD_LIFT_FROM: Vec3 = Vec3::new(0.0, 0.0, -0.34);
/// The overlays [`crate::shoulders`] plays on the carrier's triggers.
pub const SHOULDER_LIFTS: [&str; 2] = [LIFT_CHILD, SET_DOWN_CHILD];
/// The carrier's param (0/1) and its eased layer weight.
pub const CHILD_ON_SHOULDERS: &str = "child_on_shoulders";
pub const SHOULDER_RIDE: &str = "shoulder_ride";
const CARRY_CHILD_CLIP: &str = "carrying_child_loop";
/// The child's param (0/1) and state.
pub const ON_SHOULDERS: &str = "on_shoulders";
pub const RIDING_SHOULDERS: &str = "riding_shoulders";
/// Where the rider's hips sit on a 1.8 m carrier, its frame (m): just above the base of the
/// neck.
const SEAT: Vec3 = Vec3::new(0.0, 1.56, 0.05);
/// The rider's hips in its own clip, its frame (1.8 m body).
pub(super) const RIDER_HIPS: Vec3 = Vec3::new(0.0, 0.9, 0.0);
/// How much bigger the carrier is than the rider, as the rider's pose is made for (a 1.8 m
/// grown-up and a 1.3 m child): its shins and hands reach this far on the carrier.
const NOMINAL: f32 = 1.8 / 1.3;

/// The rider's root while it rides, in the carrier's frame (m), for a carrier and a rider of
/// these standing heights: its hips on the carrier's shoulders.
pub fn ride_root(carrier_height: f32, rider_height: f32) -> Vec3 {
    let (a, c) = (carrier_height / 1.8, rider_height / 1.8);
    SEAT * a - RIDER_HIPS * c
}

/// The child's root while it is lifted (`phase` 0..1 through [`LIFT_CHILD_SECS`]), the
/// carrier's frame (m): standing at [`CHILD_LIFT_FROM`], then up in the carrier's hands, over its
/// head and down onto the shoulders at [`ride_root`].
pub fn lift_root(phase: f32, carrier_height: f32, rider_height: f32) -> Vec3 {
    let a = carrier_height / 1.8;
    let (start, end) = (CHILD_LIFT_FROM * a, ride_root(carrier_height, rider_height));
    let keys = [
        (0.0, start),
        (0.25, start),
        (0.55, Vec3::new(0.0, end.y * 0.55, -0.24 * a)),
        (0.78, Vec3::new(0.0, end.y + 0.12 * a, -0.05 * a)),
        (0.92, end + Vec3::new(0.0, 0.02 * a, 0.0)),
        (1.0, end),
    ];
    keyed_path(phase, &keys)
}

/// The child's root while it is set down: the lift backwards.
pub fn set_down_root(phase: f32, carrier_height: f32, rider_height: f32) -> Vec3 {
    lift_root(1.0 - phase, carrier_height, rider_height)
}

pub(super) fn keyed_path(phase: f32, keys: &[(f32, Vec3)]) -> Vec3 {
    for w in keys.windows(2) {
        let (a, b) = (w[0], w[1]);
        if phase <= b.0 {
            let u = ((phase - a.0) / (b.0 - a.0).max(1e-6)).clamp(0.0, 1.0);
            return a.1.lerp(b.1, u * u * (3.0 - 2.0 * u));
        }
    }
    keys.last().map_or(Vec3::ZERO, |k| k.1)
}

/// The nominal rider's height for the lift's hands (the carrier's are made for it).
const NOMINAL_RIDER: f32 = 1.3;
const LIFT_KEYS: usize = 25;
pub(super) const STAND_FEET: [Vec3; 2] = [Vec3::new(-0.12, 0.07, 0.0), Vec3::new(0.12, 0.07, 0.0)];

pub(super) fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// How far `phase` is from `a` to `b`, eased.
pub(super) fn between(phase: f32, a: f32, b: f32) -> f32 {
    smooth((phase - a) / (b - a))
}

/// The carrier lifting the child (`phase` 0..1).
fn lifting(phase: f32) -> Key {
    let c = NOMINAL_RIDER / 1.8;
    let root = lift_root(phase, 1.8, NOMINAL_RIDER);
    // Bent at the start of the grip, up again with the child in the air.
    let bend = between(phase, 0.05, 0.25) * (1.0 - between(phase, 0.3, 0.55));
    let up = between(phase, 0.45, 0.78) * (1.0 - between(phase, 0.82, 1.0));
    // The hands: from hanging, under the child's arms (its ribs), then down to its shins.
    let ribs = |side: f32| root + Vec3::new(0.14 * side, 1.2 * c, 0.03);
    let hand = |i: usize, side: f32| {
        let rest = Vec3::new(0.2 * side, 0.85, -0.05);
        let to_ribs = between(phase, 0.04, 0.24);
        let to_shins = between(phase, 0.8, 0.97);
        rest.lerp(ribs(side), to_ribs).lerp(GRIPS[i], to_shins)
    };
    Key {
        at: phase,
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.008 - 0.22 * bend, 0.1 * bend),
        pitch: -26.0 * bend + 4.0 * up,
        spine: [
            -1.0 - 8.0 * bend,
            -4.0 * bend,
            1.0 + 3.0 * bend,
            -1.0 + 10.0 * bend - 12.0 * up,
        ],
        plant: [
            Some(hand(0, -1.0)),
            Some(hand(1, 1.0)),
            Some(STAND_FEET[0]),
            Some(STAND_FEET[1]),
        ],
        knee: [Vec3::new(-0.2, 0.2, -1.0), Vec3::new(0.2, 0.2, -1.0)],
        elbow: [Vec3::new(-0.6, -1.0, 0.2), Vec3::new(0.6, -1.0, 0.2)],
        effort: 0.3 + 0.6 * between(phase, 0.25, 0.5) * (1.0 - between(phase, 0.85, 1.0)),
        ..Key::STAND
    }
}

/// The child being lifted (`phase` 0..1): standing, its arms a little up, then lifted with
/// its knees tucked, spread over the head and seated as [`riding`].
fn lifted(phase: f32) -> Key {
    let ride = riding(phase, 0.0, 0.0);
    let seat = between(phase, 0.86, 1.0);
    let off = between(phase, 0.24, 0.32);
    let tuck = between(phase, 0.28, 0.5) * (1.0 - between(phase, 0.6, 0.8));
    let spread = between(phase, 0.55, 0.8);
    let arms = between(phase, 0.05, 0.24);
    let stand_hips = Vec3::new(0.0, HIPS_HEIGHT - 0.008, 0.0);
    let k = Key {
        at: phase,
        hips: stand_hips.lerp(RIDER_HIPS, off),
        pitch: -6.0 * tuck,
        spine: [-1.0 - 4.0 * tuck, -2.0 * tuck, 1.0, -1.0 + 4.0 * spread],
        arm: [
            Arm {
                abduct: -15.0 + 22.0 * arms,
                flex: 25.0 * arms,
                elbow: 10.0 + 55.0 * arms,
                ..RELAXED
            },
            Arm {
                abduct: -15.0 + 22.0 * arms,
                flex: 25.0 * arms,
                elbow: 10.0 + 55.0 * arms,
                ..RELAXED
            },
        ],
        leg: [
            [
                55.0 * tuck + 80.0 * spread,
                35.0 * spread,
                75.0 * tuck + 70.0 * spread,
                10.0,
            ],
            [
                55.0 * tuck + 80.0 * spread,
                35.0 * spread,
                75.0 * tuck + 70.0 * spread,
                10.0,
            ],
        ],
        // On its feet until the hands take it.
        plant: if off < 0.5 {
            [None, None, Some(STAND_FEET[0]), Some(STAND_FEET[1])]
        } else {
            [None; 4]
        },
        effort: 0.2,
        ..Key::STAND
    };
    if seat <= 0.0 {
        return k;
    }
    // Into the seat: the riding pose (with its plants) once there.
    if seat >= 0.999 {
        return Key { at: phase, ..ride };
    }
    Key {
        at: phase,
        hips: k.hips.lerp(ride.hips, seat),
        spine: std::array::from_fn(|i| k.spine[i] + (ride.spine[i] - k.spine[i]) * seat),
        plant: if seat > 0.5 { ride.plant } else { k.plant },
        knee: ride.knee,
        elbow: ride.elbow,
        ..k
    }
}

fn keys_of(f: impl Fn(f32) -> Key, backwards: bool) -> Vec<Key> {
    (0..LIFT_KEYS)
        .map(|i| {
            let at = i as f32 / (LIFT_KEYS - 1) as f32;
            let k = f(if backwards { 1.0 - at } else { at });
            Key { at, ..k }
        })
        .collect()
}

/// On the carrier, in the rider's frame (1.8 m body) for the nominal pair.
fn on_carrier(p: Vec3) -> Vec3 {
    RIDER_HIPS + (p - SEAT) * NOMINAL
}

/// Where the rider's ankles hang, on the carrier (its frame, a 1.8 m carrier).
const ANKLES: [Vec3; 2] = [Vec3::new(-0.15, 1.23, -0.15), Vec3::new(0.15, 1.23, -0.15)];
/// Where the carrier holds the rider's shins, just above the ankles.
const GRIPS: [Vec3; 2] = [Vec3::new(-0.15, 1.38, -0.17), Vec3::new(0.15, 1.38, -0.17)];

/// The rider astride the neck (`sway` −1..1 a little side to side, `look` −1..1 the head
/// turning about).
fn riding(at: f32, sway: f32, look: f32) -> Key {
    let hand = |side: f32| on_carrier(Vec3::new(0.065 * side, 1.73, -0.06));
    let ankle = |i: usize| on_carrier(ANKLES[i]);
    Key {
        at,
        hips: RIDER_HIPS + Vec3::new(0.01 * sway, 0.0, 0.0),
        pitch: 2.0,
        roll: 2.0 * sway,
        spine: [-2.0, -2.0, 2.0, -4.0],
        turn: [0.0, 2.0 * look, 6.0 * look, 14.0 * look],
        tilt: [-sway, -sway, 0.0, 2.0 * sway],
        plant: [
            Some(hand(-1.0)),
            Some(hand(1.0)),
            Some(ankle(0)),
            Some(ankle(1)),
        ],
        // The knees forward and out round the carrier's head.
        knee: [Vec3::new(-0.5, 0.2, -1.0), Vec3::new(0.5, 0.2, -1.0)],
        // The elbows out to the sides.
        elbow: [Vec3::new(-1.0, -0.4, 0.2), Vec3::new(1.0, -0.4, 0.2)],
        effort: 0.1,
        ..Key::STAND
    }
}

/// The carrier holding the rider's shins (`breath` 0..1).
fn carrying(at: f32, breath: f32) -> Key {
    let grip = |i: usize| GRIPS[i] + Vec3::new(0.0, 0.005 * breath, 0.0);
    Key {
        at,
        plant: [Some(grip(0)), Some(grip(1)), None, None],
        // The elbows down and a little out under the grips.
        elbow: [Vec3::new(-0.5, -1.0, 0.1), Vec3::new(0.5, -1.0, 0.1)],
        effort: 0.35,
        ..Key::STAND
    }
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        through(
            s,
            RIDING_SHOULDERS,
            4.0,
            true,
            vec![
                riding(0.0, 0.0, 0.0),
                riding(0.25, 1.0, 0.6),
                riding(0.5, 0.0, 0.0),
                riding(0.75, -1.0, -0.5),
                riding(1.0, 0.0, 0.0),
            ],
            0.0,
            1.0,
        ),
        through(
            s,
            LIFT_CHILD,
            LIFT_CHILD_SECS,
            false,
            keys_of(lifting, false),
            2.0,
            2.0,
        )
        .with_event(CHILD_UP_AT / LIFT_CHILD_SECS, "child_up", None),
        through(
            s,
            SET_DOWN_CHILD,
            LIFT_CHILD_SECS,
            false,
            keys_of(lifting, true),
            2.0,
            2.0,
        )
        .with_event(CHILD_DOWN_AT / LIFT_CHILD_SECS, "child_down", None),
        through(
            s,
            LIFTED_UP,
            LIFT_CHILD_SECS,
            false,
            keys_of(lifted, false),
            0.28,
            1.0,
        ),
        through(
            s,
            SET_DOWN,
            LIFT_CHILD_SECS,
            false,
            keys_of(lifted, true),
            0.0,
            0.72,
        ),
        through(
            s,
            CARRY_CHILD_CLIP,
            3.0,
            true,
            vec![carrying(0.0, 0.0), carrying(0.5, 1.0), carrying(1.0, 0.0)],
            2.0,
            2.0,
        ),
    ]
}

/// The carrier's arms over the locomotion.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(NodeDef::clip(CARRY_CHILD_CLIP)),
        mask: BoneMaskDef {
            bones: CLAVICLE.iter().map(|b| b.to_string()).collect(),
            include_children: true,
        },
        weight: Weight::param(SHOULDER_RIDE),
        additive: false,
    }
}

pub(super) fn states() -> Vec<StateDef> {
    let state = |name: &str, node: NodeDef| StateDef {
        name: name.into(),
        node,
        speed: 1.0,
        speed_param: None,
    };
    vec![
        state(RIDING_SHOULDERS, NodeDef::clip(RIDING_SHOULDERS)),
        state(LIFTED_UP, NodeDef::one_shot(LIFTED_UP)),
        state(SET_DOWN, NodeDef::one_shot(SET_DOWN)),
    ]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    vec![
        // (The lift's trigger first: the game raises `on_shoulders` as it fires it.)
        TransitionDef::new("move", LIFTED_UP, Condition::trigger(LIFTED_UP), 0.15),
        TransitionDef::new(
            "move",
            RIDING_SHOULDERS,
            Condition::param(ON_SHOULDERS, Cmp::Gt, 0.5),
            0.3,
        ),
        TransitionDef::new(
            RIDING_SHOULDERS,
            "move",
            Condition::param(ON_SHOULDERS, Cmp::Lt, 0.5),
            0.3,
        )
        .inertialize(),
        TransitionDef::new(LIFTED_UP, RIDING_SHOULDERS, Condition::Finished, 0.1),
        TransitionDef::new(
            RIDING_SHOULDERS,
            SET_DOWN,
            Condition::trigger(SET_DOWN),
            0.1,
        ),
        TransitionDef::new(SET_DOWN, "move", Condition::Finished, 0.2).inertialize(),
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
    fn a_child_sits_on_the_shoulders_its_shins_in_the_carriers_hands() {
        let s = super::super::skeleton();
        let k = super::super::body_scale(&s);
        let cs = clips(&s);
        let clip = |n: &str| cs.iter().find(|c| c.name == n).unwrap();
        let at = |m: &[Xf], b: &str| m[s.bone(b)].t;
        // A 1.8 m carrier and a 1.3 m rider, both from the test body scaled.
        let (a, c) = (1.8 / 1.8, 1.3 / 1.8);
        let carrier = posed(&s, clip(CARRY_CHILD_CLIP), 0.0);
        let rider = posed(&s, clip(RIDING_SHOULDERS), 0.0);
        let root = ride_root(1.8, 1.3) * k;
        let on = |b: &str| root + at(&rider, b) * c;
        // Its hips sit on the carrier's shoulders, above the neck's base and behind the head.
        let (hips, neck, head) = (
            on("hips"),
            at(&carrier, "neck") * a,
            at(&carrier, "head") * a,
        );
        assert!(
            hips.y > neck.y && hips.y < head.y + 0.1 * k && (hips.z - neck.z).abs() < 0.08 * k,
            "hips {hips}, the carrier's neck {neck} and head {head}"
        );
        // Its feet hang in front of the carrier's chest, the carrier's hands just above them.
        for (foot, hand) in [("foot_l", "hand_l"), ("foot_r", "hand_r")] {
            let (f, h) = (on(foot), at(&carrier, hand) * a);
            assert!(f.z < neck.z - 0.08 * k, "{foot} in front at {f}");
            assert!(
                f.distance(h) < 0.2 * k,
                "{hand} at {h} holds the shin above {f}"
            );
        }
        // Lifting: the carrier's feet stay put and its hands keep hold of the child's ribs
        // while it is in the air; the child's root ends where it rides.
        let lift = clip(LIFT_CHILD);
        for i in 0..=20 {
            let ph = i as f32 / 20.0;
            let m = posed(&s, lift, ph * LIFT_CHILD_SECS);
            for foot in ["foot_l", "foot_r"] {
                let f = at(&m, foot);
                assert!(
                    f.y < 0.12 * k && f.z.abs() < 0.08 * k,
                    "{foot} at {f} ({ph})"
                );
            }
            if (0.3..0.75).contains(&ph) {
                let root = lift_root(ph, 1.8, 1.3) * k;
                for (hand, side) in [("hand_l", -1.0), ("hand_r", 1.0)] {
                    let want = root + Vec3::new(0.14 * side, 1.2 * c, 0.03) * k;
                    let got = at(&m, hand);
                    assert!(
                        got.distance(want) < 0.08 * k,
                        "{hand} at {got} for {want} ({ph})"
                    );
                }
            }
        }
        assert!(lift_root(1.0, 1.75, 1.2).distance(ride_root(1.75, 1.2)) < 1e-5);
        assert!(set_down_root(1.0, 1.75, 1.2).distance(CHILD_LIFT_FROM * 1.75 / 1.8) < 1e-5);
        // Its hands on the carrier's head.
        for hand in ["hand_l", "hand_r"] {
            let h = on(hand);
            assert!(h.distance(head) < 0.2 * k, "{hand} at {h}, the head {head}");
        }
    }
}
