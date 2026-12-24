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
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::camp::through;
use super::*;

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
const RIDER_HIPS: Vec3 = Vec3::new(0.0, 0.9, 0.0);
/// How much bigger the carrier is than the rider, as the rider's pose is made for (a 1.8 m
/// grown-up and a 1.3 m child): its shins and hands reach this far on the carrier.
const NOMINAL: f32 = 1.8 / 1.3;

/// The rider's root while it rides, in the carrier's frame (m), for a carrier and a rider of
/// these standing heights: its hips on the carrier's shoulders.
pub fn ride_root(carrier_height: f32, rider_height: f32) -> Vec3 {
    let (a, c) = (carrier_height / 1.8, rider_height / 1.8);
    SEAT * a - RIDER_HIPS * c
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
    vec![StateDef {
        name: RIDING_SHOULDERS.into(),
        node: NodeDef::clip(RIDING_SHOULDERS),
        speed: 1.0,
        speed_param: None,
    }]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    vec![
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
        // Its hands on the carrier's head.
        for hand in ["hand_l", "hand_r"] {
            let h = on(hand);
            assert!(h.distance(head) < 0.2 * k, "{hand} at {h}, the head {head}");
        }
    }
}
