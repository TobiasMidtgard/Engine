//! A child riding piggyback ([`crate::piggyback`] eases the carrier's side): on a grown-up's
//! back, its arms round the carrier's neck and its legs round the waist, the carrier leaning a
//! little forward with its hands under the child's knees.
//!
//! * **Carrier**: the game's [`CHILD_ON_BACK`] (0/1) eases [`PIGGYBACK`], a layer over the
//!   upper body (spine, arms and head): the lean and the hands behind, over whatever the legs
//!   do.
//! * **Child**: the game's [`ON_CARRIER_BACK`] (0/1) takes it from moving to
//!   [`RIDING_PIGGYBACK`] and back. While it rides, the game puts its root at [`back_root`] in
//!   the carrier's frame each frame (same yaw).
//! * **On and off**: stand the child at [`CLIMB_FROM`] behind the carrier, facing the same way,
//!   fire [`STOOP_FOR_RIDER`] on the carrier and [`CLIMB_ON_BACK`] on the child together (and
//!   set both params to 1): the carrier bends its knees and reaches back, the child jumps up
//!   onto its back and the carrier stands with it ([`PIGGYBACK_ON_SECS`], event `on_back` at
//!   [`ON_BACK_AT`]). While it plays the game moves the child's root along [`climb_root`]
//!   (phase 0..1; at 1 it is [`back_root`]). [`LET_DOWN_RIDER`] with [`SLIDE_OFF_BACK`] is the
//!   same backwards ([`slide_off_root`]; `off_back` at [`OFF_BACK_AT`]): drop both params when
//!   it ends.
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::camp::through;
use super::shoulders::{RIDER_HIPS, STAND_FEET, between};
use super::*;

/// The carrier's param (0/1) and its eased layer weight.
pub const CHILD_ON_BACK: &str = "child_on_back";
pub const PIGGYBACK: &str = "piggyback";
const PIGGYBACK_CLIP: &str = "piggyback_carry_loop";
/// The child's param (0/1) and state.
pub const ON_CARRIER_BACK: &str = "on_carrier_back";
pub const RIDING_PIGGYBACK: &str = "riding_piggyback";
/// The carrier's triggers (overlays) and the child's (states) that get it on and off.
pub const STOOP_FOR_RIDER: &str = "stoop_for_rider";
pub const LET_DOWN_RIDER: &str = "let_down_rider";
pub const CLIMB_ON_BACK: &str = "climb_on_back";
pub const SLIDE_OFF_BACK: &str = "slide_off_back";
pub const PIGGYBACK_ON_SECS: f32 = 2.2;
/// When the child is up on the back (s into getting on), and when its feet touch the ground
/// (s into getting off).
pub const ON_BACK_AT: f32 = 1.2;
pub const OFF_BACK_AT: f32 = 1.2;
/// The overlays [`crate::piggyback`] plays on the carrier's triggers.
pub const PIGGYBACK_MOVES: [&str; 2] = [STOOP_FOR_RIDER, LET_DOWN_RIDER];
/// Where the child stands to climb on (and lands getting off), behind the carrier (its frame,
/// a 1.8 m carrier; scale by its height / 1.8).
pub const CLIMB_FROM: Vec3 = Vec3::new(0.0, 0.0, 0.42);

/// Where the rider's hips sit on a 1.8 m carrier, its frame (m): at the small of the back, on its hands.
const BACK_SEAT: Vec3 = Vec3::new(0.0, 1.1, 0.24);
/// How much bigger the carrier is than the rider, as the rider's pose is made for.
const NOMINAL: f32 = 1.8 / 1.3;
/// How far the carrier's hips drop as it bends its knees for the child (1.8 m carrier).
const DIP: f32 = 0.17;

/// The rider's root while it rides piggyback, in the carrier's frame (m), for a carrier and a
/// rider of these standing heights: its hips at the small of the carrier's back.
pub fn back_root(carrier_height: f32, rider_height: f32) -> Vec3 {
    let (a, c) = (carrier_height / 1.8, rider_height / 1.8);
    BACK_SEAT * a - RIDER_HIPS * c
}

/// How far the carrier has bent its knees (0..1) at `phase` of getting the child on.
fn dip(phase: f32) -> f32 {
    between(phase, 0.06, 0.34) * (1.0 - between(phase, 0.6, 0.95))
}

/// The child's root while it climbs on (`phase` 0..1 through [`PIGGYBACK_ON_SECS`]), the
/// carrier's frame (m): standing at [`CLIMB_FROM`], then a jump up onto the bent carrier's
/// back, riding up with it as it stands to [`back_root`].
pub fn climb_root(phase: f32, carrier_height: f32, rider_height: f32) -> Vec3 {
    let a = carrier_height / 1.8;
    let start = CLIMB_FROM * a;
    let on = back_root(carrier_height, rider_height) - Vec3::Y * DIP * a * dip(phase);
    let (jump, land) = (0.34, 0.5);
    if phase <= jump {
        return start;
    }
    if phase >= land {
        return on;
    }
    let u = between(phase, jump, land);
    start.lerp(on, u) + Vec3::Y * 0.07 * a * (u * std::f32::consts::PI).sin()
}

/// The child's root while it slides off: getting on backwards.
pub fn slide_off_root(phase: f32, carrier_height: f32, rider_height: f32) -> Vec3 {
    climb_root(1.0 - phase, carrier_height, rider_height)
}

/// On the carrier, in the rider's frame (1.8 m body) for the nominal pair.
fn on_carrier(p: Vec3) -> Vec3 {
    RIDER_HIPS + (p - BACK_SEAT) * NOMINAL
}

/// Where the carrier holds the rider's legs, under the knees (its frame, a 1.8 m carrier).
const GRIPS: [Vec3; 2] = [Vec3::new(-0.23, 1.05, 0.1), Vec3::new(0.23, 1.05, 0.1)];
/// Where the rider's ankles come round the carrier's waist.
const ANKLES: [Vec3; 2] = [Vec3::new(-0.19, 0.86, -0.06), Vec3::new(0.19, 0.86, -0.06)];
/// Where the rider's hands meet in front of the carrier's neck.
const HANDS: [Vec3; 2] = [Vec3::new(-0.04, 1.43, -0.09), Vec3::new(0.06, 1.43, -0.09)];

/// The rider on the back (`bob` −1..1 a little up and down with the carrier's steps, `look`
/// −1..1 the head turning about).
fn riding(at: f32, bob: f32, look: f32) -> Key {
    Key {
        at,
        hips: RIDER_HIPS + Vec3::new(0.05, 0.006 * bob, 0.0),
        pitch: -14.0,
        spine: [-2.0, -2.0, 2.0, 8.0 + bob],
        // Its head by the carrier's, over the right shoulder, looking about.
        turn: [0.0, 2.0 * look, 4.0 * look, -8.0 + 16.0 * look],
        tilt: [0.0, -8.0, -4.0, 6.0],
        plant: [
            Some(on_carrier(HANDS[0])),
            Some(on_carrier(HANDS[1])),
            Some(on_carrier(ANKLES[0])),
            Some(on_carrier(ANKLES[1])),
        ],
        // The knees forward and out round the carrier's waist.
        knee: [Vec3::new(-0.7, 0.1, -1.0), Vec3::new(0.7, 0.1, -1.0)],
        // The elbows up and out over the carrier's shoulders.
        elbow: [Vec3::new(-1.0, 0.6, -0.2), Vec3::new(1.0, 0.6, -0.2)],
        effort: 0.15,
        ..Key::STAND
    }
}

/// The carrier's lean (spine, negative forward) with the child on its back, more as it bends.
fn lean(more: f32) -> [f32; 4] {
    [-5.0 - 8.0 * more, -4.0 - 5.0 * more, -2.0, 7.0 + 8.0 * more]
}

/// The carrier with the child on its back (`breath` 0..1).
fn carrying(at: f32, breath: f32) -> Key {
    let grip = |i: usize| GRIPS[i] + Vec3::new(0.0, 0.006 * breath, 0.0);
    Key {
        at,
        spine: lean(0.0),
        plant: [Some(grip(0)), Some(grip(1)), None, None],
        // The elbows back and out behind the grips.
        elbow: [Vec3::new(-0.6, -0.3, 1.0), Vec3::new(0.6, -0.3, 1.0)],
        effort: 0.4,
        ..Key::STAND
    }
}

/// The carrier getting the child on (`phase` 0..1): bending its knees, reaching back, and
/// standing up with it.
fn stooping(phase: f32) -> Key {
    let d = dip(phase);
    let drop = Vec3::Y * DIP * d;
    // The hands from hanging to behind, then under the child's knees once it is up.
    let reach = between(phase, 0.04, 0.3);
    let hold = between(phase, 0.44, 0.56);
    let hand = |i: usize, side: f32| {
        let rest = Vec3::new(0.2 * side, 0.85, -0.04);
        let back = Vec3::new(0.26 * side, 0.92, 0.16) - drop;
        rest.lerp(back, reach).lerp(GRIPS[i] - drop, hold)
    };
    Key {
        at: phase,
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.008 - DIP * d, 0.02 * d),
        spine: lean(d),
        plant: [
            Some(hand(0, -1.0)),
            Some(hand(1, 1.0)),
            Some(STAND_FEET[0]),
            Some(STAND_FEET[1]),
        ],
        knee: [Vec3::new(-0.2, 0.2, -1.0), Vec3::new(0.2, 0.2, -1.0)],
        elbow: [Vec3::new(-0.6, -0.3, 1.0), Vec3::new(0.6, -0.3, 1.0)],
        effort: 0.3 + 0.6 * between(phase, 0.5, 0.65) * (1.0 - between(phase, 0.9, 1.0)),
        ..Key::STAND
    }
}

/// The child getting on (`phase` 0..1): reaching for the shoulders, a crouch and a jump, its
/// legs coming round the waist and its arms round the neck.
fn climbing(phase: f32) -> Key {
    let ride = riding(phase, 0.0, 0.0);
    let seat = between(phase, 0.46, 0.66);
    let reach = between(phase, 0.08, 0.3);
    let crouch = between(phase, 0.18, 0.32) * (1.0 - between(phase, 0.32, 0.4));
    let off = between(phase, 0.33, 0.42);
    let tuck = between(phase, 0.36, 0.5);
    let stand_hips = Vec3::new(0.0, HIPS_HEIGHT - 0.008, 0.0);
    let arm = Arm {
        flex: 15.0 + 75.0 * reach,
        abduct: -10.0 + 25.0 * reach,
        elbow: 15.0 + 25.0 * reach,
        ..RELAXED
    };
    let leg = [
        70.0 * crouch + 85.0 * tuck,
        25.0 * tuck,
        120.0 * crouch + 80.0 * tuck,
        25.0 * crouch,
    ];
    let k = Key {
        at: phase,
        hips: stand_hips.lerp(RIDER_HIPS, off) - Vec3::new(0.0, 0.2 * crouch, -0.04 * crouch),
        pitch: -10.0 * reach - 12.0 * crouch,
        spine: [-2.0 - 4.0 * crouch, -2.0, 1.0, 4.0 * reach],
        arm: [arm, arm],
        leg: [leg, leg],
        // On its feet until it jumps.
        plant: if off < 0.5 {
            [None, None, Some(STAND_FEET[0]), Some(STAND_FEET[1])]
        } else {
            [None; 4]
        },
        effort: 0.2 + 0.6 * crouch,
        ..Key::STAND
    };
    if seat <= 0.0 {
        return k;
    }
    if seat >= 0.999 {
        return Key { at: phase, ..ride };
    }
    Key {
        at: phase,
        hips: k.hips.lerp(ride.hips, seat),
        pitch: k.pitch + (ride.pitch - k.pitch) * seat,
        spine: std::array::from_fn(|i| k.spine[i] + (ride.spine[i] - k.spine[i]) * seat),
        turn: std::array::from_fn(|i| ride.turn[i] * seat),
        plant: if seat > 0.5 { ride.plant } else { k.plant },
        knee: ride.knee,
        elbow: ride.elbow,
        ..k
    }
}

const MOVE_KEYS: usize = 25;

fn keys_of(f: impl Fn(f32) -> Key, backwards: bool) -> Vec<Key> {
    (0..MOVE_KEYS)
        .map(|i| {
            let at = i as f32 / (MOVE_KEYS - 1) as f32;
            let k = f(if backwards { 1.0 - at } else { at });
            Key { at, ..k }
        })
        .collect()
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        through(
            s,
            RIDING_PIGGYBACK,
            1.2,
            true,
            vec![
                riding(0.0, 0.0, 0.0),
                riding(0.25, 1.0, 0.3),
                riding(0.5, 0.0, 0.0),
                riding(0.75, -1.0, -0.3),
                riding(1.0, 0.0, 0.0),
            ],
            0.0,
            1.0,
        ),
        through(
            s,
            PIGGYBACK_CLIP,
            3.0,
            true,
            vec![carrying(0.0, 0.0), carrying(0.5, 1.0), carrying(1.0, 0.0)],
            2.0,
            2.0,
        ),
        through(
            s,
            STOOP_FOR_RIDER,
            PIGGYBACK_ON_SECS,
            false,
            keys_of(stooping, false),
            2.0,
            2.0,
        )
        .with_event(ON_BACK_AT / PIGGYBACK_ON_SECS, "on_back", None),
        through(
            s,
            LET_DOWN_RIDER,
            PIGGYBACK_ON_SECS,
            false,
            keys_of(stooping, true),
            2.0,
            2.0,
        )
        .with_event(OFF_BACK_AT / PIGGYBACK_ON_SECS, "off_back", None),
        through(
            s,
            CLIMB_ON_BACK,
            PIGGYBACK_ON_SECS,
            false,
            keys_of(climbing, false),
            0.38,
            1.0,
        ),
        through(
            s,
            SLIDE_OFF_BACK,
            PIGGYBACK_ON_SECS,
            false,
            keys_of(climbing, true),
            0.0,
            0.62,
        ),
    ]
}

/// The carrier's upper body over the locomotion.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(NodeDef::clip(PIGGYBACK_CLIP)),
        mask: BoneMaskDef {
            bones: vec!["spine".into()],
            include_children: true,
        },
        weight: Weight::param(PIGGYBACK),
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
        state(RIDING_PIGGYBACK, NodeDef::clip(RIDING_PIGGYBACK)),
        state(CLIMB_ON_BACK, NodeDef::one_shot(CLIMB_ON_BACK)),
        state(SLIDE_OFF_BACK, NodeDef::one_shot(SLIDE_OFF_BACK)),
    ]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    vec![
        // (The climb's trigger first: the game raises `on_carrier_back` as it fires it.)
        TransitionDef::new(
            "move",
            CLIMB_ON_BACK,
            Condition::trigger(CLIMB_ON_BACK),
            0.15,
        ),
        TransitionDef::new(
            "move",
            RIDING_PIGGYBACK,
            Condition::param(ON_CARRIER_BACK, Cmp::Gt, 0.5),
            0.3,
        ),
        TransitionDef::new(
            RIDING_PIGGYBACK,
            "move",
            Condition::param(ON_CARRIER_BACK, Cmp::Lt, 0.5),
            0.3,
        )
        .inertialize(),
        TransitionDef::new(CLIMB_ON_BACK, RIDING_PIGGYBACK, Condition::Finished, 0.1),
        TransitionDef::new(
            RIDING_PIGGYBACK,
            SLIDE_OFF_BACK,
            Condition::trigger(SLIDE_OFF_BACK),
            0.1,
        ),
        TransitionDef::new(SLIDE_OFF_BACK, "move", Condition::Finished, 0.2).inertialize(),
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
    fn a_child_rides_piggyback_its_legs_in_the_carriers_hands() {
        let s = super::super::skeleton();
        let k = super::super::body_scale(&s);
        let cs = clips(&s);
        let clip = |n: &str| cs.iter().find(|c| c.name == n).unwrap();
        let at = |m: &[Xf], b: &str| m[s.bone(b)].t;
        let c = 1.3 / 1.8;
        let carrier = posed(&s, clip(PIGGYBACK_CLIP), 0.0);
        let rider = posed(&s, clip(RIDING_PIGGYBACK), 0.0);
        let root = back_root(1.8, 1.3) * k;
        let on = |b: &str| root + at(&rider, b) * c;
        // Its hips behind the carrier's, its chest behind the carrier's back.
        let (hips, chest) = (on("hips"), on("chest"));
        let (c_hips, c_chest) = (at(&carrier, "hips"), at(&carrier, "chest"));
        assert!(
            hips.z > c_hips.z + 0.12 * k && hips.y > c_hips.y && hips.y < c_chest.y,
            "hips {hips} behind the carrier's {c_hips}"
        );
        assert!(
            chest.z > c_chest.z + 0.1 * k,
            "chest {chest} behind {c_chest}"
        );
        // Its head beside the carrier's, a little lower.
        let (head, c_head) = (on("head"), at(&carrier, "head"));
        assert!(
            head.y < c_head.y && head.y > c_head.y - 0.3 * k,
            "head {head} by the carrier's {c_head}"
        );
        // Its hands at the front of the carrier's neck; its knees by the carrier's hands.
        for (hand, calf, ankle) in [
            ("hand_l", "lower_leg_l", "foot_l"),
            ("hand_r", "lower_leg_r", "foot_r"),
        ] {
            let h = on(hand);
            assert!(h.z < c_chest.z + 0.02 * k, "{hand} round the neck at {h}");
            let (knee, grip) = (on(calf), at(&carrier, hand));
            assert!(
                knee.distance(grip) < 0.2 * k,
                "{calf} at {knee} by the carrier's {hand} at {grip}"
            );
            assert!(on(ankle).z < hips.z, "{ankle} forward round the waist");
        }
        // Getting on: the carrier's feet stay put; the child's root ends where it rides.
        let stoop = clip(STOOP_FOR_RIDER);
        for i in 0..=20 {
            let ph = i as f32 / 20.0;
            let m = posed(&s, stoop, ph * PIGGYBACK_ON_SECS);
            for foot in ["foot_l", "foot_r"] {
                let f = at(&m, foot);
                assert!(
                    f.y < 0.12 * k && f.z.abs() < 0.08 * k,
                    "{foot} at {f} ({ph})"
                );
            }
        }
        assert!(climb_root(0.0, 1.8, 1.3).distance(CLIMB_FROM) < 1e-4);
        assert!(climb_root(1.0, 1.8, 1.3).distance(back_root(1.8, 1.3)) < 1e-4);
        assert!(slide_off_root(1.0, 1.8, 1.3).distance(CLIMB_FROM) < 1e-4);
    }
}
