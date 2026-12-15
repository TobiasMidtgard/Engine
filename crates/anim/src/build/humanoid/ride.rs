//! Riding a horse ([`crate::ride`] plays them): the rider's seat through the four gaits, a
//! lean into turns, mounting and dismounting from the horse's left, and a whistle.
//!
//! The rider's frame: the game places the rider's root at the saddle's seat point less
//! [`RIDE_HIPS`] (scaled by the rider's height / 1.8), so the hips joint is over the seat
//! while the clips move it off the seat (a rising trot, the gallop's two-point) with the
//! feet staying in the stirrups at [`STIRRUPS`] and the rein hands near [`REINS`].
//!
//! * `ride` (the game's, 0 or 1) eases [`RIDING`], the weight of the whole-body riding layer;
//!   under it `ride_gait` (0 stand, 1 walk, 2 trot, 3 canter, 4 gallop) blends the seats and
//!   `ride_turn` (−1 left to 1 right) leans the rider into the turn.
//! * `mount` (from the horse's left, [`MOUNT_SECS`]) starts standing on the ground
//!   [`MOUNT_DROP`] under the seat, [`MOUNT_SIDE`] to the left, and ends sitting astride;
//!   `dismount` ([`DISMOUNT_SECS`]) is the reverse, landing there. Events `mounted` and
//!   `landed` at their ends.
//! * `whistle` puts two fingers of the right hand to the mouth (upper body only, so it works
//!   astride or afoot; [`WHISTLE_SECS`], the `whistle` event at [`WHISTLE_AT`]).

use super::market::{REST_L, REST_R, Waypoint, at, reach};
use super::town::ALL;
use super::*;
use crate::build::cycle_sin;
use crate::graph::Blend1dChild;

/// The game's: astride (0 or 1), the gait (0 to 4) and the turn (−1 to 1).
pub const RIDE: &str = "ride";
pub const RIDE_GAIT: &str = "ride_gait";
pub const RIDE_TURN: &str = "ride_turn";
/// The riding layer's weight (this module's, eased from [`RIDE`]).
pub const RIDING: &str = "riding";
/// The gaits' seats, by `ride_gait`, and the leans by `ride_turn`.
pub const RIDE_CLIPS: [&str; 5] = [
    "ride_stand",
    "ride_walk",
    "ride_trot",
    "ride_canter",
    "ride_gallop",
];
pub const RIDE_LEAN_CLIPS: [&str; 2] = ["ride_lean_left", "ride_lean_right"];
/// One loop of each seat (s): a stride of the horse's gait at the game's speeds (walk 1.6,
/// trot 3.6, canter 6.5, gallop 10.5 m/s), the trot rising once a stride.
pub const RIDE_SECS: [f32; 5] = [4.0, 1.04, 0.82, 0.62, 0.47];
/// Where the hips joint is in the rider's frame (over the seat), before a 1.8 m rider (m).
pub const RIDE_HIPS: Vec3 = Vec3::new(0.0, HIPS_HEIGHT, 0.0);
/// The stirrups (where the ankles stay, left and right), and the rein hands at the withers.
pub const STIRRUPS: [Vec3; 2] = [
    Vec3::new(-0.3, HIPS_HEIGHT - 0.76, 0.05),
    Vec3::new(0.3, HIPS_HEIGHT - 0.76, 0.05),
];
/// (Low over the withers, a hand's breadth above them and ahead of the pommel.)
pub const REINS: [Vec3; 2] = [
    Vec3::new(-0.09, HIPS_HEIGHT + 0.06, -0.32),
    Vec3::new(0.09, HIPS_HEIGHT + 0.06, -0.32),
];
/// Where the hands take hold to mount and get down: the mane at the withers (left) and the
/// back of the saddle, then its front (right), in the seated rider's frame.
const WITHERS_HOLD: Vec3 = Vec3::new(-0.12, HIPS_HEIGHT - 0.04, -0.3);
const CANTLE_HOLD: Vec3 = Vec3::new(-0.12, HIPS_HEIGHT - 0.1, 0.24);
const POMMEL_HOLD: Vec3 = Vec3::new(0.0, HIPS_HEIGHT - 0.08, -0.2);
pub const MOUNT_CLIP: &str = "mount";
pub const DISMOUNT_CLIP: &str = "dismount";
pub const MOUNT_SECS: f32 = 0.9;
pub const DISMOUNT_SECS: f32 = 0.8;
/// How far under the hips over the seat the ground is, for a 1.8 m rider on a 1.6 m horse
/// (its seat 0.18 m over the back at 0.955 of the withers),
/// and how far left of the seat the rider stands to mount and lands (m).
pub const MOUNT_DROP: f32 = 1.7;
pub const MOUNT_SIDE: f32 = 0.55;
pub const WHISTLE_CLIP: &str = "whistle";
pub const WHISTLE_SECS: f32 = 1.6;
pub const WHISTLE_AT: f32 = 0.45;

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

/// A rein fist at `p`: the knuckles ahead, the thumb up on top, the palm in.
fn rein(t: f32, p: Vec3, right: bool) -> Waypoint {
    let fingers = Vec3::new(0.0, -0.85, -0.5).normalize();
    let palm = if right { Vec3::NEG_X } else { Vec3::X };
    (t, p - fingers * 0.085, fingers, palm)
}

/// Astride: the hips over the seat at `hips`, the thighs round the barrel, the knees out
/// and ahead, the feet in the stirrups.
fn astride(at: f32, hips: Vec3, pitch: f32, bow: f32) -> Key {
    Key {
        at,
        hips,
        pitch,
        spine: [-bow * 0.5, -bow * 0.35, bow * 0.3, bow * 0.1 - 2.0],
        leg: [[45.0, 24.0, 70.0, 5.0], [45.0, 24.0, 70.0, 5.0]],
        plant: [None, None, Some(STIRRUPS[0]), Some(STIRRUPS[1])],
        knee: [Vec3::new(-0.6, 0.0, -0.8), Vec3::new(0.6, 0.0, -0.8)],
        ..Key::STAND
    }
}

const ELBOWS: [Vec3; 2] = [Vec3::new(-0.4, -0.9, 0.3), Vec3::new(0.4, -0.9, 0.3)];

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let mut v: Vec<AnimationClip> = (0..5).map(|g| seat(s, g)).collect();
    v.push(lean(s, -1.0));
    v.push(lean(s, 1.0));
    v.push(mount(s));
    v.push(dismount(s));
    v.push(whistle(s));
    v
}

/// The seat at gait `g`, one loop: still at a stand; the hips swaying with the walk; rising
/// out of the saddle every other beat at the trot; rocking with the canter; up out of the
/// saddle and forward over the withers at the gallop, the hands forward along the neck.
fn seat(s: &Skeleton, g: usize) -> AnimationClip {
    let secs = RIDE_SECS[g];
    let n = 24;
    let keys: Vec<Key> = (0..=n)
        .map(|i| {
            let ph = i as f32 / n as f32;
            let w = cycle_sin(ph);
            let w2 = cycle_sin(ph * 2.0);
            match g {
                0 => {
                    let mut k = astride(ph, RIDE_HIPS, 0.0, 2.0 + w);
                    k.spine[3] -= 2.0 * w;
                    k
                }
                1 => {
                    let mut k = astride(ph, RIDE_HIPS + Vec3::new(0.0, 0.0, 0.012 * w2), 0.0, 3.0);
                    k.roll = 3.0 * w;
                    k.yaw = 2.5 * w;
                    k
                }
                2 => {
                    // Up through the first half (the outside diagonal's beat), down through
                    // the second.
                    let up = (ph * std::f32::consts::TAU).sin().max(0.0);
                    astride(
                        ph,
                        RIDE_HIPS + Vec3::new(0.0, 0.085 * up, -0.06 * up),
                        -10.0 * up,
                        4.0 + 4.0 * up,
                    )
                }
                3 => astride(
                    ph,
                    RIDE_HIPS + Vec3::new(0.0, 0.015 * w, 0.03 * w),
                    4.0 * w - 2.0,
                    5.0 - 3.0 * w,
                ),
                // Two-point: the seat up off the saddle over the stirrups, the shoulders
                // down over the withers.
                _ => astride(
                    ph,
                    RIDE_HIPS + Vec3::new(0.0, 0.15 + 0.015 * w2, 0.02),
                    -42.0,
                    16.0 + 2.0 * w2,
                ),
            }
        })
        .collect();
    let hands = |right: bool| {
        let i = right as usize;
        let p = if g == 4 {
            REINS[i] + Vec3::new(0.0, 0.0, -0.18)
        } else if g == 2 {
            REINS[i] + Vec3::new(0.0, 0.03, -0.02)
        } else {
            REINS[i]
        };
        vec![rein(0.0, p, right), rein(secs, p, right)]
    };
    reach(
        s,
        RIDE_CLIPS[g],
        secs,
        true,
        keys,
        [Some(hands(false)), Some(hands(true))],
        ELBOWS,
        &ALL,
    )
    // Off the ground: the feet stay in the stirrups, not on the ground under the horse.
    .with_curve("floor", 2, |_| 1.0)
}

/// Leaning into a turn (`side` −1 left, 1 right), seated, the outside hand a little out.
fn lean(s: &Skeleton, side: f32) -> AnimationClip {
    let mut k = astride(
        0.0,
        RIDE_HIPS + Vec3::new(0.04 * side, -0.01, 0.0),
        -3.0,
        5.0,
    );
    k.roll = -12.0 * side;
    k.yaw = -6.0 * side;
    k.spine[2] = 2.0;
    k.spine[3] = -4.0;
    let keys = vec![k, Key { at: 1.0, ..k }];
    let hands = |right: bool| {
        let i = right as usize;
        let p = REINS[i] + Vec3::new(0.06 * side, -0.02, 0.0);
        vec![rein(0.0, p, right), rein(1.0, p, right)]
    };
    reach(
        s,
        RIDE_LEAN_CLIPS[(side > 0.0) as usize],
        1.0,
        true,
        keys,
        [Some(hands(false)), Some(hands(true))],
        ELBOWS,
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
}

/// Standing on the ground beside the horse's left, facing its head.
fn afoot(at: f32, crouch: f32) -> Key {
    let ground = HIPS_HEIGHT - MOUNT_DROP;
    Key {
        at,
        hips: Vec3::new(-MOUNT_SIDE, ground + HIPS_HEIGHT - crouch, 0.04),
        pitch: -crouch * 40.0,
        plant: [
            None,
            None,
            Some(Vec3::new(-MOUNT_SIDE - 0.12, ground + 0.08, 0.0)),
            Some(Vec3::new(-MOUNT_SIDE + 0.12, ground + 0.08, 0.04)),
        ],
        ..Key::STAND
    }
}

/// The mount: the left foot up into the stirrup, the hands on the withers and the saddle,
/// a spring up off the right foot, standing in the stirrup over the saddle, the right leg
/// swung over the croup, and down into the seat.
fn mount(s: &Skeleton) -> AnimationClip {
    let secs = MOUNT_SECS;
    let k = |t: f32| t / secs;
    let ground = HIPS_HEIGHT - MOUNT_DROP;
    let stirrup_l = STIRRUPS[0] + Vec3::new(-0.04, 0.0, 0.0);
    let with = |key: Key, l: Option<Vec3>, r: Option<Vec3>| {
        let mut key = key;
        key.plant[2] = l;
        key.plant[3] = r;
        key
    };
    let keys = vec![
        afoot(0.0, 0.0),
        // The left foot in the stirrup, crouched on the right.
        with(
            Key {
                knee: [Vec3::new(-0.3, 0.0, -1.0), Vec3::NEG_Z],
                ..afoot(k(0.25), 0.12)
            },
            Some(stirrup_l),
            Some(Vec3::new(-MOUNT_SIDE + 0.1, ground + 0.08, 0.06)),
        ),
        // Up: standing in the stirrup, bent over the saddle, the right foot off the ground.
        with(
            Key {
                at: k(0.5),
                hips: Vec3::new(-0.3, HIPS_HEIGHT + 0.12, 0.06),
                pitch: -30.0,
                spine: [-10.0, -8.0, 4.0, 4.0],
                knee: [Vec3::new(-0.4, 0.0, -1.0), Vec3::new(0.0, 0.0, -1.0)],
                ..Key::STAND
            },
            Some(stirrup_l),
            Some(Vec3::new(-0.38, ground + 0.6, 0.3)),
        ),
        // The right leg over the croup.
        with(
            Key {
                at: k(0.7),
                hips: Vec3::new(-0.1, HIPS_HEIGHT + 0.1, 0.02),
                pitch: -24.0,
                spine: [-8.0, -6.0, 4.0, 2.0],
                knee: [Vec3::new(-0.5, 0.0, -0.9), Vec3::new(0.6, 0.3, 0.2)],
                ..Key::STAND
            },
            Some(stirrup_l),
            Some(Vec3::new(0.32, HIPS_HEIGHT - 0.05, 0.42)),
        ),
        astride(k(0.85), RIDE_HIPS + Vec3::new(0.0, 0.02, 0.0), -4.0, 6.0),
        astride(1.0, RIDE_HIPS, 0.0, 3.0),
    ];
    let left = vec![
        at(0.0, REST_L),
        // A fistful of mane at the withers, held through the spring.
        rein(0.22, WITHERS_HOLD, false),
        rein(0.6, WITHERS_HOLD + Vec3::new(0.02, 0.02, 0.0), false),
        rein(secs, REINS[0], false),
    ];
    let right = vec![
        at(0.0, REST_R),
        // On the cantle, pushing up off it, then over to the pommel as the leg swings.
        rein(0.25, CANTLE_HOLD, true),
        rein(0.45, CANTLE_HOLD + Vec3::new(0.04, 0.04, -0.04), true),
        rein(0.66, POMMEL_HOLD, true),
        rein(secs, REINS[1], true),
    ];
    reach(
        s,
        MOUNT_CLIP,
        secs,
        false,
        keys,
        [Some(left), Some(right)],
        ELBOWS,
        &ALL,
    )
    .with_curve("effort", 36, |ph| (ph * 2.0).min(1.0) * (1.0 - ph))
    // The clip keys its own feet, the ground [`MOUNT_DROP`] under the seat.
    .with_curve("floor", 2, |_| 1.0)
    .with_event(1.0, "mounted", Some("hips"))
}

/// The dismount: up in the left stirrup, the right leg back over the croup, down the
/// horse's left side onto both feet.
fn dismount(s: &Skeleton) -> AnimationClip {
    let secs = DISMOUNT_SECS;
    let k = |t: f32| t / secs;
    let stirrup_l = STIRRUPS[0] + Vec3::new(-0.04, 0.0, 0.0);
    let keys = vec![
        astride(0.0, RIDE_HIPS, 0.0, 3.0),
        Key {
            at: k(0.25),
            hips: Vec3::new(-0.1, HIPS_HEIGHT + 0.1, 0.02),
            pitch: -24.0,
            spine: [-8.0, -6.0, 4.0, 2.0],
            plant: [
                None,
                None,
                Some(stirrup_l),
                Some(Vec3::new(0.3, HIPS_HEIGHT - 0.05, 0.42)),
            ],
            knee: [Vec3::new(-0.5, 0.0, -0.9), Vec3::new(0.6, 0.3, 0.2)],
            ..Key::STAND
        },
        Key {
            at: k(0.5),
            hips: Vec3::new(-0.36, HIPS_HEIGHT - 0.05, 0.06),
            pitch: -16.0,
            spine: [-6.0, -4.0, 2.0, 2.0],
            plant: [
                None,
                None,
                Some(stirrup_l),
                Some(Vec3::new(-0.5, HIPS_HEIGHT - MOUNT_DROP + 0.3, 0.1)),
            ],
            knee: [Vec3::new(-0.4, 0.0, -1.0), Vec3::NEG_Z],
            ..Key::STAND
        },
        afoot(k(0.68), 0.16),
        afoot(1.0, 0.0),
    ];
    let left = vec![
        rein(0.0, REINS[0], false),
        rein(0.2, WITHERS_HOLD, false),
        rein(0.45, WITHERS_HOLD, false),
        at(secs, REST_L),
    ];
    let right = vec![
        rein(0.0, REINS[1], true),
        rein(0.25, POMMEL_HOLD, true),
        rein(0.45, POMMEL_HOLD + Vec3::new(-0.12, 0.0, 0.1), true),
        at(secs, REST_R),
    ];
    reach(
        s,
        DISMOUNT_CLIP,
        secs,
        false,
        keys,
        [Some(left), Some(right)],
        ELBOWS,
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
    .with_event(k(0.7), "landed", Some("foot_l"))
}

/// Two fingers of the right hand at the lips for a sharp whistle, then down.
fn whistle(s: &Skeleton) -> AnimationClip {
    let secs = WHISTLE_SECS;
    let k = |t: f32| t / secs;
    let lips = |t: f32| -> Waypoint {
        let fingers = Vec3::new(-0.35, 0.45, 0.82).normalize();
        let tips = Vec3::new(0.0, 1.585, -0.1);
        (
            t,
            tips - fingers * 0.17,
            fingers,
            Vec3::new(-0.6, -0.6, 0.0),
        )
    };
    let trunk = |at: f32, head: f32| Key {
        at,
        spine: [0.0, -1.0, head * 0.5, head * 0.5],
        ..Key::STAND
    };
    reach(
        s,
        WHISTLE_CLIP,
        secs,
        false,
        vec![
            trunk(0.0, 0.0),
            trunk(k(WHISTLE_AT), 6.0),
            trunk(k(1.0), 5.0),
            trunk(1.0, 0.0),
        ],
        [
            None,
            Some(vec![
                at(0.0, REST_R),
                lips(0.35),
                lips(1.05),
                at(secs, REST_R),
            ]),
        ],
        [Vec3::new(-0.5, -0.9, 0.3), Vec3::new(0.5, -0.8, 0.2)],
        &TRUNK_AND_RIGHT_ARM,
    )
    .with_curve("open_r", 2, |_| 0.7)
    .with_event(k(WHISTLE_AT), "whistle", Some("head"))
}

/// The riding layer over the whole body: the seats by gait, leaning with the turn.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let seats = NodeDef::Blend1d {
        param: RIDE_GAIT.into(),
        children: RIDE_CLIPS
            .iter()
            .enumerate()
            .map(|(i, c)| Blend1dChild {
                at: i as f32,
                node: NodeDef::clip(c),
            })
            .collect(),
        sync: false,
        match_speed: false,
    };
    let overlay = NodeDef::Blend1d {
        param: RIDE_TURN.into(),
        children: vec![
            Blend1dChild {
                at: -1.0,
                node: NodeDef::clip(RIDE_LEAN_CLIPS[0]),
            },
            Blend1dChild {
                at: 0.0,
                node: seats,
            },
            Blend1dChild {
                at: 1.0,
                node: NodeDef::clip(RIDE_LEAN_CLIPS[1]),
            },
        ],
        sync: false,
        match_speed: false,
    };
    NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(overlay),
        mask: BoneMaskDef {
            bones: vec!["hips".into()],
            include_children: true,
        },
        weight: Weight::param(RIDING),
        additive: false,
    }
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

    #[test]
    fn the_rider_sits_astride_with_feet_in_the_stirrups_and_rises_to_the_trot() {
        let s = super::super::skeleton();
        let all = clips(&s);
        let clip = |n: &str| all.iter().find(|c| c.name == n).unwrap();
        let at = |p: &[Xf], b: &str| p[s.bone(b)].t;
        let p = posed(&s, clip(RIDE_CLIPS[0]), 1.0);
        // Feet in the stirrups, knees out round the barrel, hips over the seat.
        for (side, foot) in ["foot_l", "foot_r"].iter().enumerate() {
            let f = at(&p, foot);
            assert!(f.distance(STIRRUPS[side]) < 0.08, "{foot} at {f}");
        }
        let knees = at(&p, "lower_leg_l").distance(at(&p, "lower_leg_r"));
        assert!(knees > 0.4 && knees < 0.7, "knees {knees} apart");
        assert!(at(&p, "hips").distance(RIDE_HIPS) < 0.03);
        // Up out of the saddle at the trot's rise, down again half a stride on.
        let c = clip(RIDE_CLIPS[2]);
        let up = at(&posed(&s, c, RIDE_SECS[2] * 0.25), "hips").y;
        let down = at(&posed(&s, c, RIDE_SECS[2] * 0.75), "hips").y;
        assert!(up - down > 0.06, "rise {up} over {down}");
        // Forward over the withers at the gallop.
        let p = posed(&s, clip(RIDE_CLIPS[4]), 0.1);
        assert!(at(&p, "head").z < -0.15, "head at {}", at(&p, "head"));
        // The mount ends seated, the whistle's fingers at the lips.
        let p = posed(&s, clip(MOUNT_CLIP), MOUNT_SECS);
        assert!(at(&p, "hips").distance(RIDE_HIPS) < 0.05);
        let p = posed(&s, clip(MOUNT_CLIP), 0.0);
        assert!(at(&p, "foot_l").y < HIPS_HEIGHT - MOUNT_DROP + 0.2);
        let p = posed(&s, clip(WHISTLE_CLIP), 0.7);
        let h = p[s.bone("hand_r")];
        assert!(
            h.t.distance(Vec3::new(0.0, 1.58, -0.1)) < 0.2,
            "hand at {}",
            h.t
        );
    }
}
