//! A small child carried on a grown-up's hip ([`crate::hip`] eases the carrier's side): it
//! sits on the carrier's left hip facing in, one leg round the front and one round the back,
//! its right arm round the carrier's neck and its left hand on its chest; the carrier's left
//! arm comes round under it, the right swinging free as it walks.
//!
//! * **Carrier**: the game's [`CHILD_ON_HIP`] (0/1) eases [`HIP_CARRY`], a layer over the left
//!   arm, over whatever the rest of the body does.
//! * **Child**: the game's [`ON_CARRIER_HIP`] (0/1) takes it from moving to [`RIDING_HIP`]
//!   and back. While it rides, the game puts its root at [`hip_root`] in the carrier's frame
//!   each frame, turned [`HIP_FACING`] degrees from the carrier (facing in).
//! * **Up and down**: stand the child at [`PICK_UP_FROM`] beside the carrier's left, facing it
//!   (turned [`HIP_FACING`]), fire [`PICK_UP_CHILD`] on the carrier and [`PICKED_UP`] on the
//!   child together (and set both params to 1): the carrier bends, takes it under the arms,
//!   lifts it onto its hip and brings its left arm round under it ([`PICK_UP_SECS`], event
//!   `child_on_hip` at [`ON_HIP_AT`]). While it plays the game moves the child's root along
//!   [`pick_up_root`] (phase 0..1; at 1 it is [`hip_root`]). [`PUT_DOWN_CHILD`] with
//!   [`PUT_DOWN_FROM_HIP`] is the same backwards ([`off_hip_root`]; `child_off_hip` at [`OFF_HIP_AT`]):
//!   drop both params when it ends.
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::camp::through;
use super::shoulders::{RIDER_HIPS, STAND_FEET, between, keyed_path};
use super::*;

/// The carrier's param (0/1) and its eased layer weight.
pub const CHILD_ON_HIP: &str = "child_on_hip";
pub const HIP_CARRY: &str = "hip_carry";
const HIP_CARRY_CLIP: &str = "hip_carry_loop";
/// The child's param (0/1) and state.
pub const ON_CARRIER_HIP: &str = "on_carrier_hip";
pub const RIDING_HIP: &str = "riding_hip";
/// The carrier's triggers (overlays) and the child's (states) that pick it up and put it down.
pub const PICK_UP_CHILD: &str = "pick_up_child";
pub const PUT_DOWN_CHILD: &str = "put_down_child";
pub const PICKED_UP: &str = "picked_up_onto_hip";
pub const PUT_DOWN_FROM_HIP: &str = "put_down_from_hip";
pub const PICK_UP_SECS: f32 = 2.0;
/// When the child is on the hip (s into the pick-up), and when its feet touch the ground
/// (s into the put-down).
pub const ON_HIP_AT: f32 = 1.5;
pub const OFF_HIP_AT: f32 = 1.5;
/// The overlays [`crate::hip`] plays on the carrier's triggers.
pub const HIP_MOVES: [&str; 2] = [PICK_UP_CHILD, PUT_DOWN_CHILD];
/// The child's yaw from the carrier's while on the hip and being picked up (degrees, positive
/// left): it faces in, toward the carrier's right.
pub const HIP_FACING: f32 = -90.0;
/// Where the child stands to be picked up (and is put down), by the carrier's left (its frame,
/// a 1.8 m carrier; scale by its height / 1.8).
pub const PICK_UP_FROM: Vec3 = Vec3::new(-0.36, 0.0, -0.1);

/// Where the child's hips sit on a 1.8 m carrier, its frame (m): on the left hip.
const SEAT: Vec3 = Vec3::new(-0.25, 1.05, 0.0);
/// The child the poses are made for (m), and how much bigger the carrier is.
const NOMINAL_CHILD: f32 = 1.0;
const NOMINAL: f32 = 1.8 / NOMINAL_CHILD;

/// The child's root while it rides on the hip, in the carrier's frame (m), for a carrier and
/// a child of these standing heights (turn it [`HIP_FACING`]).
pub fn hip_root(carrier_height: f32, child_height: f32) -> Vec3 {
    let (a, c) = (carrier_height / 1.8, child_height / 1.8);
    SEAT * a - RIDER_HIPS * c
}

/// The child's root while it is picked up (`phase` 0..1 through [`PICK_UP_SECS`]), the
/// carrier's frame (m): standing at [`PICK_UP_FROM`], then lifted up and in onto the hip at
/// [`hip_root`].
pub fn pick_up_root(phase: f32, carrier_height: f32, child_height: f32) -> Vec3 {
    let a = carrier_height / 1.8;
    let (start, end) = (PICK_UP_FROM * a, hip_root(carrier_height, child_height));
    let keys = [
        (0.0, start),
        (0.3, start),
        (0.55, start.lerp(end, 0.65) + Vec3::Y * 0.04 * a),
        (0.75, end + Vec3::new(-0.03, 0.06, 0.0) * a),
        (0.9, end),
        (1.0, end),
    ];
    keyed_path(phase, &keys)
}

/// The child's root while it is put down: the pick-up backwards.
pub fn off_hip_root(phase: f32, carrier_height: f32, child_height: f32) -> Vec3 {
    pick_up_root(1.0 - phase, carrier_height, child_height)
}

/// A point on the carrier (its frame, 1.8 m) in the child's frame (1.8 m body) for the
/// nominal pair, with the child seated and turned.
fn on_carrier(p: Vec3) -> Vec3 {
    let into = Quat::from_rotation_y((-HIP_FACING).to_radians());
    RIDER_HIPS + into * ((p - SEAT) * NOMINAL)
}

/// Where the carrier's left hand holds the child, under it at the front (its frame).
const HOLD: Vec3 = Vec3::new(-0.17, 0.99, -0.13);
/// Where the child's legs come round the carrier: the left in front, the right behind.
const ANKLES: [Vec3; 2] = [Vec3::new(-0.02, 0.86, -0.17), Vec3::new(-0.02, 0.88, 0.16)];
/// The child's right hand at the back of the carrier's neck, its left on its chest.
const HANDS: [Vec3; 2] = [Vec3::new(-0.1, 1.32, -0.14), Vec3::new(0.02, 1.5, 0.06)];

/// The child on the hip (`bob` −1..1 with the carrier's steps, `look` −1..1 the head turning
/// about).
fn riding(at: f32, bob: f32, look: f32) -> Key {
    Key {
        at,
        hips: RIDER_HIPS + Vec3::new(0.0, 0.006 * bob, 0.0),
        pitch: -4.0,
        spine: [-2.0, -1.0, 3.0, 4.0 + bob],
        // The head turned out to look ahead past the carrier's shoulder.
        turn: [0.0, 6.0, 10.0, 25.0 + 20.0 * look],
        tilt: [0.0, 0.0, 0.0, 4.0],
        plant: [
            Some(on_carrier(HANDS[0])),
            Some(on_carrier(HANDS[1])),
            Some(on_carrier(ANKLES[0])),
            Some(on_carrier(ANKLES[1])),
        ],
        // The knees out to the sides of the carrier's waist.
        knee: [Vec3::new(-1.0, 0.2, -0.6), Vec3::new(1.0, 0.2, -0.6)],
        elbow: [Vec3::new(-0.6, -1.0, 0.3), Vec3::new(1.0, 0.3, 0.0)],
        effort: 0.1,
        ..Key::STAND
    }
}

/// The carrier's left arm round under the child (`breath` 0..1).
fn carrying(at: f32, breath: f32) -> Key {
    Key {
        at,
        plant: [
            Some(HOLD + Vec3::new(0.0, 0.006 * breath, 0.0)),
            None,
            None,
            None,
        ],
        // The elbow out and back round the child's back.
        elbow: [Vec3::new(-1.0, -0.5, 0.5), Vec3::new(0.5, -1.0, 0.0)],
        effort: 0.35,
        ..Key::STAND
    }
}

/// How far the carrier bends (0..1) at `phase` of the pick-up.
fn bend(phase: f32) -> f32 {
    between(phase, 0.04, 0.28) * (1.0 - between(phase, 0.4, 0.75))
}

/// The child's ribs, either side (−1 its left, 1 its right), in the carrier's frame for the
/// nominal child with its root at `root`.
fn ribs(root: Vec3, side: f32) -> Vec3 {
    let c = NOMINAL_CHILD / 1.8;
    // Its left is toward the carrier's front (−Z) when it faces in.
    root + Vec3::new(0.0, 0.76 * c, 0.1 * side)
}

/// The carrier picking the child up (`phase` 0..1).
fn lifting(phase: f32) -> Key {
    let b = bend(phase);
    // Turned toward the child while both hands have it.
    let twist = between(phase, 0.04, 0.28) * (1.0 - between(phase, 0.72, 0.95));
    let root = pick_up_root(phase, 1.8, NOMINAL_CHILD);
    let take = between(phase, 0.06, 0.28);
    let hold = between(phase, 0.72, 0.92);
    let rest = [Vec3::new(-0.2, 0.85, -0.04), Vec3::new(0.2, 0.85, -0.04)];
    let left = rest[0].lerp(ribs(root, 1.0), take).lerp(HOLD, hold);
    let right = rest[1].lerp(ribs(root, -1.0), take).lerp(rest[1], hold);
    Key {
        at: phase,
        hips: Vec3::new(-0.06 * b, HIPS_HEIGHT - 0.008 - 0.4 * b, 0.12 * b),
        pitch: -26.0 * b,
        spine: [-2.0 - 14.0 * b, -8.0 * b, 1.0, 16.0 * b],
        turn: [12.0 * twist, 12.0 * twist, 0.0, 4.0 * b],
        tilt: [8.0 * b, 6.0 * b, 0.0, 0.0],
        plant: [
            Some(left),
            Some(right),
            Some(STAND_FEET[0]),
            Some(STAND_FEET[1]),
        ],
        knee: [Vec3::new(-0.4, 0.2, -1.0), Vec3::new(0.3, 0.2, -1.0)],
        elbow: [
            Vec3::new(-1.0, -0.6, 0.2).lerp(Vec3::new(-1.0, -0.5, 0.5), hold),
            Vec3::new(0.6, -1.0, 0.2),
        ],
        effort: 0.3 + 0.5 * between(phase, 0.3, 0.45) * (1.0 - between(phase, 0.75, 0.95)),
        ..Key::STAND
    }
}

/// The child being picked up (`phase` 0..1): standing with its arms up to be taken, lifted
/// with its legs dangling, and seated as [`riding`].
fn lifted(phase: f32) -> Key {
    let ride = riding(phase, 0.0, 0.0);
    let seat = between(phase, 0.72, 0.92);
    let off = between(phase, 0.28, 0.36);
    let arms = between(phase, 0.02, 0.2);
    let dangle = between(phase, 0.3, 0.5);
    let stand_hips = Vec3::new(0.0, HIPS_HEIGHT - 0.008, 0.0);
    let arm = Arm {
        flex: 10.0 + 60.0 * arms,
        abduct: -15.0 + 35.0 * arms,
        elbow: 15.0 + 25.0 * arms,
        ..RELAXED
    };
    let leg = [20.0 * dangle, 8.0 * dangle, 30.0 * dangle, 15.0 * dangle];
    let k = Key {
        at: phase,
        hips: stand_hips.lerp(RIDER_HIPS, off),
        spine: [-1.0, -1.0, 1.0, 6.0 * arms],
        arm: [arm, arm],
        leg: [leg, leg],
        plant: if off < 0.5 {
            [None, None, Some(STAND_FEET[0]), Some(STAND_FEET[1])]
        } else {
            [None; 4]
        },
        effort: 0.15,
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
        pitch: ride.pitch * seat,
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
            RIDING_HIP,
            2.4,
            true,
            vec![
                riding(0.0, 0.0, 0.0),
                riding(0.25, 1.0, 0.6),
                riding(0.5, 0.0, 0.0),
                riding(0.75, -1.0, -0.6),
                riding(1.0, 0.0, 0.0),
            ],
            0.0,
            1.0,
        ),
        through(
            s,
            HIP_CARRY_CLIP,
            3.0,
            true,
            vec![carrying(0.0, 0.0), carrying(0.5, 1.0), carrying(1.0, 0.0)],
            2.0,
            2.0,
        ),
        through(
            s,
            PICK_UP_CHILD,
            PICK_UP_SECS,
            false,
            keys_of(lifting, false),
            2.0,
            2.0,
        )
        .with_event(ON_HIP_AT / PICK_UP_SECS, "child_on_hip", None),
        through(
            s,
            PUT_DOWN_CHILD,
            PICK_UP_SECS,
            false,
            keys_of(lifting, true),
            2.0,
            2.0,
        )
        .with_event(OFF_HIP_AT / PICK_UP_SECS, "child_off_hip", None),
        through(
            s,
            PICKED_UP,
            PICK_UP_SECS,
            false,
            keys_of(lifted, false),
            0.32,
            1.0,
        ),
        through(
            s,
            PUT_DOWN_FROM_HIP,
            PICK_UP_SECS,
            false,
            keys_of(lifted, true),
            0.0,
            0.68,
        ),
    ]
}

/// The carrier's left arm over the rest of its body.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(NodeDef::clip(HIP_CARRY_CLIP)),
        mask: BoneMaskDef {
            bones: vec![CLAVICLE[0].into()],
            include_children: true,
        },
        weight: Weight::param(HIP_CARRY),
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
        state(RIDING_HIP, NodeDef::clip(RIDING_HIP)),
        state(PICKED_UP, NodeDef::one_shot(PICKED_UP)),
        state(PUT_DOWN_FROM_HIP, NodeDef::one_shot(PUT_DOWN_FROM_HIP)),
    ]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    vec![
        // (The pick-up's trigger first: the game raises `on_carrier_hip` as it fires it.)
        TransitionDef::new("move", PICKED_UP, Condition::trigger(PICKED_UP), 0.15),
        TransitionDef::new(
            "move",
            RIDING_HIP,
            Condition::param(ON_CARRIER_HIP, Cmp::Gt, 0.5),
            0.3,
        ),
        TransitionDef::new(
            RIDING_HIP,
            "move",
            Condition::param(ON_CARRIER_HIP, Cmp::Lt, 0.5),
            0.3,
        )
        .inertialize(),
        TransitionDef::new(PICKED_UP, RIDING_HIP, Condition::Finished, 0.1),
        TransitionDef::new(
            RIDING_HIP,
            PUT_DOWN_FROM_HIP,
            Condition::trigger(PUT_DOWN_FROM_HIP),
            0.1,
        ),
        TransitionDef::new(PUT_DOWN_FROM_HIP, "move", Condition::Finished, 0.2).inertialize(),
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
    fn a_small_child_sits_on_the_hip_held_by_the_left_arm() {
        let s = super::super::skeleton();
        let k = super::super::body_scale(&s);
        let cs = clips(&s);
        let clip = |n: &str| cs.iter().find(|c| c.name == n).unwrap();
        let at = |m: &[Xf], b: &str| m[s.bone(b)].t;
        let c = NOMINAL_CHILD / 1.8;
        let carrier = posed(&s, clip(HIP_CARRY_CLIP), 0.0);
        let child = posed(&s, clip(RIDING_HIP), 0.0);
        let root = hip_root(1.8, NOMINAL_CHILD) * k;
        let turn = Quat::from_rotation_y(HIP_FACING.to_radians());
        let on = |b: &str| root + turn * (at(&child, b) * c);
        // Its hips on the carrier's left hip, a little above it.
        let (hips, c_hips) = (on("hips"), at(&carrier, "hips"));
        assert!(
            hips.x < c_hips.x - 0.15 * k && hips.y > c_hips.y && hips.y < c_hips.y + 0.2 * k,
            "hips {hips} on the carrier's {c_hips}"
        );
        // Its left foot in front of the carrier, its right behind.
        let (fl, fr) = (on("foot_l"), on("foot_r"));
        assert!(fl.z < c_hips.z - 0.08 * k, "foot_l round the front at {fl}");
        assert!(fr.z > c_hips.z + 0.08 * k, "foot_r round the back at {fr}");
        // The carrier's left hand under it, its head by the carrier's shoulder.
        let hand = at(&carrier, "hand_l");
        assert!(
            hand.distance(hips) < 0.25 * k && hand.y < hips.y + 0.05 * k,
            "hand_l at {hand} under the child at {hips}"
        );
        let (head, shoulder) = (on("head"), at(&carrier, "upper_arm_l"));
        assert!(
            head.distance(shoulder) < 0.3 * k,
            "head {head} by the shoulder {shoulder}"
        );
        // Picking up: the carrier's feet stay put, its hands on the child's ribs while it is
        // lifted; the root ends on the hip.
        let lift = clip(PICK_UP_CHILD);
        for i in 0..=20 {
            let ph = i as f32 / 20.0;
            let m = posed(&s, lift, ph * PICK_UP_SECS);
            for foot in ["foot_l", "foot_r"] {
                let f = at(&m, foot);
                assert!(
                    f.y < 0.12 * k && (f.z.abs() < 0.08 * k),
                    "{foot} at {f} ({ph})"
                );
            }
            if (0.3..0.65).contains(&ph) {
                let root = pick_up_root(ph, 1.8, NOMINAL_CHILD) * k;
                for (hand, side) in [("hand_l", 1.0), ("hand_r", -1.0)] {
                    let want = ribs(root / k, side) * k;
                    let got = at(&m, hand);
                    assert!(
                        got.distance(want) < 0.1 * k,
                        "{hand} at {got} for {want} ({ph})"
                    );
                }
            }
        }
        assert!(pick_up_root(0.0, 1.8, 1.0).distance(PICK_UP_FROM) < 1e-4);
        assert!(pick_up_root(1.0, 1.8, 1.0).distance(hip_root(1.8, 1.0)) < 1e-4);
        assert!(off_hip_root(1.0, 1.8, 1.0).distance(PICK_UP_FROM) < 1e-4);
    }
}
