//! Takedowns dropped from above ([`crate::takedown`] plays the attacker's side): paired
//! clips made like [`super::takedown`]'s, each hand solved onto the other body as it is posed.
//!
//! * The pair: the attacker falls (off a ledge, a roof, a beam) onto an unaware victim. The
//!   game puts the attacker's root on the ground [`DROP_FROM`] from the victim's (its frame, ×
//!   height / 1.8: behind it, both facing the same way) in the last fraction of a second of the
//!   fall, and starts both clips on the same frame; the attacker's hips begin
//!   [`DROP_HEIGHT`] above where they hit, so the clip carries the end of the fall.
//! * `takedown_drop` ([`DROP_SECS`]) with `dropped_on`: the knees come down on the victim's
//!   upper back and the hands on its shoulders (event `drop_hit` at [`DROP_HIT_AT`]); the
//!   victim buckles under the weight onto its knees and forward onto its face (event
//!   `drop_down` at [`DROP_DOWN_AT`]), the attacker riding it down to crouch astride its legs,
//!   both hands pinning its back; then stands astride it.
//! * `takedown_drop_lethal` ([`DROP_LETHAL_SECS`]) with `stabbed_from_above`: the same fall
//!   with the dagger raised in the right fist, driven down into the top of the victim's right
//!   shoulder by the neck on landing (event `stab` at [`DROP_STAB_AT`]), held in as it
//!   buckles, drawn out as it pitches over, and wiped back to the belt ([`DROP_SHEATHED_AT`]).
//! * The victim lies after in [`OUT_COLD_FRONT`] (the knockout's, breathing) or
//!   [`DEAD_FACE_DOWN`], its hips at [`KO_LIES_AT`] like the knockout's. The attacker ends
//!   standing [`DROP_ENDS_AT`] from where its root was (its frame, × height / 1.8): when its
//!   clip ends the game moves the root there.

use super::market::{REST_L, REST_R, at};
use super::takedown::{Hand, Pair, face_down, hand, on, pair_clips, turned};
use super::*;

pub const TAKEDOWN_DROP: &str = "takedown_drop";
pub const DROPPED_ON: &str = "dropped_on";
pub const DROP_SECS: f32 = 2.4;
/// The knees land on the back (event `drop_hit`), and the body lies on its face (event
/// `drop_down`), s.
pub const DROP_HIT_AT: f32 = 0.18;
pub const DROP_DOWN_AT: f32 = 0.95;

pub const TAKEDOWN_DROP_LETHAL: &str = "takedown_drop_lethal";
pub const STABBED_FROM_ABOVE: &str = "stabbed_from_above";
pub const DEAD_FACE_DOWN: &str = "dead_face_down";
pub const DROP_LETHAL_SECS: f32 = 2.6;
/// The blade goes in (event `stab`), and it is back at the belt, s.
pub const DROP_STAB_AT: f32 = 0.2;
pub const DROP_SHEATHED_AT: f32 = 1.95;

/// Where the attacker's root is put at the moment of the drop, in the victim's frame (m, ×
/// height / 1.8): behind it, both facing the same way.
pub const DROP_FROM: Vec3 = Vec3::new(0.0, 0.0, 0.3);
/// How far above where they land the attacker's hips start (m, × height / 1.8).
pub const DROP_HEIGHT: f32 = 1.0;
/// Where the attacker ends standing, from where its root was (its frame, m, × height / 1.8):
/// astride the fallen victim's legs.
pub const DROP_ENDS_AT: Vec3 = Vec3::new(0.0, 0.0, -0.72);

/// The pairs here: (attacker clip, victim clip, length).
pub const PAIRS: [(&str, &str, f32); 2] = [
    (TAKEDOWN_DROP, DROPPED_ON, DROP_SECS),
    (TAKEDOWN_DROP_LETHAL, STABBED_FROM_ABOVE, DROP_LETHAL_SECS),
];

/// The victim's root in the attacker's frame.
const VICTIM_AT: (f32, Vec3) = (0.0, Vec3::new(-DROP_FROM.x, 0.0, -DROP_FROM.z));

/// Where the attacker's hips are as its knees land on the victim's back.
const HIT_HIPS: Vec3 = Vec3::new(0.0, 1.62, 0.08);

/// The victim crushed down onto its knees and over onto its face by the weight on its back.
fn victim_keys(secs: f32, lethal: bool) -> Vec<Key> {
    let ph = |t: f32| t / secs;
    let kneel_feet = [
        Some(Vec3::new(-0.11, 0.07, 0.05)),
        Some(Vec3::new(0.11, 0.07, 0.07)),
    ];
    // The arms flung out as it goes, reaching to catch itself.
    let flung = |flex: f32, abduct: f32| Arm {
        flex,
        abduct,
        elbow: 24.0,
        ..Arm::HANG
    };
    // A stabbed body arches against the blade before it folds.
    let jolt = if lethal { 8.0 } else { 0.0 };
    vec![
        Key {
            at: 0.0,
            ..Key::STAND
        },
        Key {
            at: ph(DROP_HIT_AT),
            spine: [0.0, 0.0, 2.0, 4.0],
            ..Key::STAND
        },
        // Crushed: the knees buckling, the trunk bent over, the head driven down.
        Key {
            at: ph(0.34),
            hips: Vec3::new(0.0, 0.8, 0.0),
            pitch: -14.0 + jolt,
            spine: [-6.0, -6.0, -16.0 + jolt, -22.0],
            arm: [flung(24.0, 26.0); 2],
            leg: [[30.0, 4.0, 52.0, 8.0], [26.0, 4.0, 48.0, 8.0]],
            knee: [Vec3::NEG_Z; 2],
            effort: 0.8,
            ..Key::STAND
        },
        // Down on the knees, pitching forward.
        Key {
            at: ph(0.56),
            hips: Vec3::new(0.0, 0.5, -0.21),
            pitch: -22.0,
            spine: [-8.0, -8.0, -14.0, -18.0],
            arm: [flung(44.0, 14.0); 2],
            leg: [[-4.0, 6.0, 98.0, -40.0]; 2],
            plant: [None, None, kneel_feet[0], kneel_feet[1]],
            knee: [Vec3::new(0.0, -1.0, -0.3); 2],
            effort: 0.3,
            ..Key::STAND
        },
        // Over onto the face.
        Key {
            at: ph(0.76),
            hips: Vec3::new(0.0, 0.3, -0.5),
            pitch: -62.0,
            spine: [-4.0, -4.0, -6.0, -6.0],
            arm: [flung(60.0, 10.0); 2],
            leg: [[40.0, 6.0, 70.0, -40.0]; 2],
            plant: [None, None, kneel_feet[0], kneel_feet[1]],
            knee: [Vec3::new(0.0, -1.0, -0.3); 2],
            effort: 0.0,
            ..Key::STAND
        },
        face_down(ph(DROP_DOWN_AT)),
        face_down(1.0),
    ]
}

/// The attacker: falling with the knees tucked, landing on the back, riding it down to
/// crouch astride the fallen legs, holding it there, then standing astride it.
fn attacker_keys(secs: f32, stand_from: f32) -> Vec<Key> {
    let ph = |t: f32| t / secs;
    let feet = |z: f32| {
        [
            None,
            None,
            Some(Vec3::new(-0.3, 0.08, z)),
            Some(Vec3::new(0.3, 0.08, z)),
        ]
    };
    let crouch = |t: f32, effort: f32, breath: f32| Key {
        at: ph(t),
        hips: Vec3::new(0.0, 0.6 + breath, -0.66),
        pitch: -40.0,
        spine: [-10.0, -10.0, -12.0, -6.0],
        leg: [[96.0, 18.0, 118.0, 18.0]; 2],
        plant: feet(-0.74),
        knee: [Vec3::new(0.0, 0.3, -1.0); 2],
        effort,
        ..Key::STAND
    };
    vec![
        // In the air above and behind the victim's shoulders, the knees tucked under.
        Key {
            at: 0.0,
            hips: HIT_HIPS + Vec3::new(0.0, DROP_HEIGHT, 0.04),
            pitch: -12.0,
            spine: [-4.0, -4.0, -6.0, -4.0],
            leg: [[48.0, 8.0, 96.0, 10.0], [44.0, 8.0, 92.0, 10.0]],
            knee: [Vec3::new(0.0, 0.0, -1.0); 2],
            effort: 0.9,
            ..Key::STAND
        },
        // The knees on the upper back.
        Key {
            at: ph(DROP_HIT_AT),
            hips: HIT_HIPS,
            pitch: -24.0,
            spine: [-6.0, -6.0, -8.0, -6.0],
            leg: [[62.0, 6.0, 108.0, 20.0]; 2],
            knee: [Vec3::new(0.0, 0.0, -1.0); 2],
            effort: 1.0,
            ..Key::STAND
        },
        // Riding it down as it buckles.
        Key {
            at: ph(0.4),
            hips: Vec3::new(0.0, 1.22, -0.08),
            pitch: -30.0,
            spine: [-8.0, -8.0, -10.0, -6.0],
            leg: [[64.0, 8.0, 112.0, 20.0]; 2],
            knee: [Vec3::new(0.0, 0.0, -1.0); 2],
            effort: 1.0,
            ..Key::STAND
        },
        // The feet down on the floor either side of its legs.
        Key {
            at: ph(0.62),
            hips: Vec3::new(0.0, 0.84, -0.34),
            pitch: -34.0,
            spine: [-8.0, -8.0, -12.0, -6.0],
            leg: [[60.0, 16.0, 100.0, 18.0]; 2],
            plant: feet(-0.5),
            knee: [Vec3::new(0.0, 0.3, -1.0); 2],
            effort: 1.0,
            ..Key::STAND
        },
        crouch(0.82, 1.0, 0.0),
        crouch(DROP_DOWN_AT + 0.05, 0.8, -0.02),
        crouch(stand_from - 0.4, 0.5, 0.0),
        crouch(stand_from, 0.4, -0.01),
        // Standing astride it.
        Key {
            at: 1.0,
            hips: Vec3::new(0.0, 0.94, DROP_ENDS_AT.z),
            pitch: -6.0,
            spine: [-2.0, -2.0, -6.0, -10.0],
            leg: [[0.0, 10.0, 4.0, 2.0]; 2],
            plant: feet(-0.74),
            effort: 0.1,
            ..Key::STAND
        },
    ]
}

/// The hand's goal moving from `a` to `b` between `t0` and `t1`.
fn shifted(
    t: f32,
    t0: f32,
    t1: f32,
    a: (Vec3, Vec3, Vec3),
    b: (Vec3, Vec3, Vec3),
) -> (Vec3, Vec3, Vec3) {
    let u = smooth01(((t - t0) / (t1 - t0)).clamp(0.0, 1.0));
    (
        a.0.lerp(b.0, u),
        a.1.lerp(b.1, u).normalize_or(b.1),
        a.2.lerp(b.2, u).normalize_or(b.2),
    )
}

/// The left hand on top of the victim's left shoulder as it lands, then flat on its back
/// below the shoulder blade as it lies.
fn left_on(s: &Skeleton, v: &[Xf], t: f32) -> (Vec3, Vec3, Vec3) {
    let shoulder = (
        on(s, v, "upper_arm_l", Vec3::new(0.02, 0.08, 0.06)),
        turned(s, v, "chest", Vec3::new(0.0, -0.5, -1.0)),
        turned(s, v, "chest", Vec3::new(0.0, -1.0, 0.5)),
    );
    let back = (
        on(s, v, "spine", Vec3::new(-0.08, 0.14, 0.13)),
        turned(s, v, "chest", Vec3::new(0.2, 1.0, 0.0)),
        turned(s, v, "chest", Vec3::NEG_Z),
    );
    shifted(t, 0.6, 0.9, shoulder, back)
}

/// The right hand the same on the right.
fn right_on(s: &Skeleton, v: &[Xf], t: f32) -> (Vec3, Vec3, Vec3) {
    let shoulder = (
        on(s, v, "upper_arm_r", Vec3::new(-0.02, 0.08, 0.06)),
        turned(s, v, "chest", Vec3::new(0.0, -0.5, -1.0)),
        turned(s, v, "chest", Vec3::new(0.0, -1.0, 0.5)),
    );
    let back = (
        on(s, v, "chest", Vec3::new(0.08, 0.02, 0.13)),
        turned(s, v, "chest", Vec3::new(-0.2, 1.0, 0.0)),
        turned(s, v, "chest", Vec3::NEG_Z),
    );
    shifted(t, 0.6, 0.9, shoulder, back)
}

/// The blade's line as it goes in (victim's chest frame, as at rest): down into the top of
/// the right shoulder by the neck, toward the heart.
pub(super) const DROP_STAB_LINE: Vec3 = Vec3::new(-0.25, -0.85, -0.45);
/// Where its point ends, on the victim's chest bone (as at rest).
const DROP_STAB_TIP: Vec3 = Vec3::new(0.04, 0.06, 0.0);

/// A fist driving a blade along `d`: the thumb (and the blade) along it.
fn dagger_fist(d: Vec3) -> (Vec3, Vec3) {
    let d = d.normalize();
    let palm = (Vec3::NEG_X - d * d.dot(Vec3::NEG_X)).normalize();
    (palm.cross(d), palm)
}

/// The dagger in the top of the right shoulder.
fn in_shoulder(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    let d = turned(s, v, "chest", DROP_STAB_LINE).normalize();
    let tip = on(s, v, "chest", DROP_STAB_TIP);
    let (fingers, palm) = dagger_fist(d);
    let wrist = tip - (d * (DAGGER_BLADE + 0.03) + fingers * 0.085) * body_scale(s);
    (wrist, fingers, palm)
}

/// Both hands reaching down for the shoulders as it falls (attacker's frame).
fn reaching(side: usize) -> (Vec3, Vec3, Vec3) {
    let x = if side == 0 { -0.24 } else { 0.24 };
    (
        Vec3::new(x, HIT_HIPS.y + DROP_HEIGHT + 0.1, -0.32),
        Vec3::new(0.0, -0.5, -1.0),
        Vec3::new(0.0, -1.0, 0.5),
    )
}

fn dropped() -> Pair {
    let secs = DROP_SECS;
    let stand_from = 1.85;
    let free = stand_from + 0.05;
    let open = |side: usize| Hand {
        own: Some(vec![
            at(0.0, reaching(side)),
            at(free + 0.3, if side == 0 { REST_L } else { REST_R }),
            at(secs, if side == 0 { REST_L } else { REST_R }),
        ]),
        grip: Some(if side == 0 { left_on } else { right_on }),
        hold: vec![
            (0.0, 0.3),
            (DROP_HIT_AT, 1.0),
            (free, 1.0),
            (free + 0.3, 0.0),
        ],
        elbow: Vec3::new(if side == 0 { -1.0 } else { 1.0 }, -0.6, 0.4),
    };
    Pair {
        secs,
        attacker: attacker_keys(secs, stand_from),
        victim: victim_keys(secs, false),
        attacker_hands: [open(0), open(1)],
        victim_hands: [Hand::free(), Hand::free()],
        attacker_floor: vec![(0.5, 0.0), (0.62, 1.0)],
        victim_floor: vec![(0.48, 0.0), (0.6, 1.0)],
        events: vec![(DROP_HIT_AT, "drop_hit"), (DROP_DOWN_AT, "drop_down")],
        victim_at: VICTIM_AT,
    }
}

fn drop_lethal() -> Pair {
    let secs = DROP_LETHAL_SECS;
    let stand_from = 2.05;
    let free = stand_from + 0.05;
    let left = Hand {
        own: Some(vec![
            at(0.0, reaching(0)),
            at(free + 0.3, REST_L),
            at(secs, REST_L),
        ]),
        grip: Some(left_on),
        hold: vec![
            (0.0, 0.3),
            (DROP_HIT_AT, 1.0),
            (free, 1.0),
            (free + 0.3, 0.0),
        ],
        elbow: Vec3::new(-1.0, -0.6, 0.4),
    };
    // Raised over the head point down; driven in; drawn out as it pitches over, the blade
    // wiped low, and back into the sheath at the right hip.
    let (up_f, up_p) = dagger_fist(Vec3::new(0.0, -1.0, -0.25));
    let (out_f, out_p) = dagger_fist(Vec3::new(0.0, -0.3, -1.0));
    let (sheath_f, sheath_p) = dagger_fist(Vec3::new(0.0, -1.0, 0.1));
    let top = HIT_HIPS.y + DROP_HEIGHT;
    let right = Hand {
        own: Some(vec![
            hand(0.0, Vec3::new(0.22, top + 0.62, -0.02), up_f, up_p),
            hand(0.1, Vec3::new(0.22, top + 0.1, -0.2), up_f, up_p),
            hand(1.0, Vec3::new(0.3, 0.74, -1.0), out_f, out_p),
            hand(1.5, Vec3::new(0.34, 0.62, -0.84), out_f, out_p),
            hand(
                DROP_SHEATHED_AT,
                Vec3::new(0.24, 0.66, -0.5),
                sheath_f,
                sheath_p,
            ),
            at(free + 0.3, REST_R),
            at(secs, REST_R),
        ]),
        grip: Some(in_shoulder),
        hold: vec![(0.06, 0.0), (DROP_STAB_AT, 1.0), (0.7, 1.0), (0.95, 0.0)],
        elbow: Vec3::new(1.0, -0.2, 0.6),
    };
    Pair {
        secs,
        attacker: attacker_keys(secs, stand_from),
        victim: victim_keys(secs, true),
        attacker_hands: [left, right],
        victim_hands: [Hand::free(), Hand::free()],
        attacker_floor: vec![(0.5, 0.0), (0.62, 1.0)],
        victim_floor: vec![(0.48, 0.0), (0.6, 1.0)],
        events: vec![(DROP_STAB_AT, "stab"), (DROP_DOWN_AT, "drop_down")],
        victim_at: VICTIM_AT,
    }
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let mut out: Vec<AnimationClip> = [dropped(), drop_lethal()]
        .iter()
        .zip(PAIRS)
        .flat_map(|(p, (a, v, _))| pair_clips(s, p, a, v))
        .collect();
    out.push(
        AnimationClip::from_fn(DEAD_FACE_DOWN, 4.0, 2, true, |_| {
            Key::sample(s, &[face_down(0.0), face_down(1.0)], 0.0).1
        })
        .with_curve("floor", 2, |_| 1.0),
    );
    out
}

/// The victims' graph states: each clip, then the dead lying (the knocked-out lie in the
/// knockout's [`OUT_COLD_FRONT`]).
pub(super) fn states() -> Vec<StateDef> {
    let state = |name: &str, node: NodeDef| StateDef {
        name: name.into(),
        node,
        speed: 1.0,
        speed_param: None,
    };
    PAIRS
        .iter()
        .map(|&(_, v, _)| state(v, NodeDef::one_shot(v)))
        .chain([state(DEAD_FACE_DOWN, NodeDef::clip(DEAD_FACE_DOWN))])
        .collect()
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    let after = [OUT_COLD_FRONT, DEAD_FACE_DOWN];
    PAIRS
        .iter()
        .zip(after)
        .flat_map(|(&(_, v, _), then)| {
            [
                TransitionDef::new("*", v, Condition::trigger(v), 0.1),
                TransitionDef::new(v, then, Condition::Finished, 0.0),
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;

    fn posed(s: &Skeleton, name: &str, t: f32) -> Vec<Xf> {
        let clip = clips(s)
            .into_iter()
            .chain(super::super::takedown::lying_clips(s))
            .find(|c| c.name == name)
            .unwrap();
        let mut local = s.rest.clone();
        clip.sample(t, &ClipBinding::new(&clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    /// Both bodies at `t`, the victim moved into the attacker's frame.
    fn both(s: &Skeleton, k: usize, t: f32) -> (Vec<Xf>, Vec<Xf>) {
        let a = posed(s, PAIRS[k].0, t);
        let mut v = posed(s, PAIRS[k].1, t);
        for x in &mut v {
            x.t -= DROP_FROM;
        }
        (a, v)
    }

    fn at(s: &Skeleton, m: &[Xf], bone: &str) -> Vec3 {
        m[s.bone(bone)].t
    }

    #[test]
    fn the_knees_land_on_the_back_and_the_blade_in_the_shoulder() {
        let s = super::super::skeleton();
        for (k, pair) in PAIRS.iter().enumerate() {
            let (a, v) = both(&s, k, DROP_HIT_AT);
            let back = on(&s, &v, "chest", Vec3::new(0.0, 0.0, 0.12));
            for knee in ["lower_leg_l", "lower_leg_r"] {
                let p = at(&s, &a, knee);
                let d = p.distance(back);
                assert!(
                    d < 0.2,
                    "pair {k} {knee} at {p} is {d} from the back {back}"
                );
                assert!(
                    p.z > back.z - 0.08,
                    "pair {k} {knee} at {p} through the back {back}"
                );
            }
            // Fallen from above: the hips a metre higher at the start.
            let start = posed(&s, pair.0, 0.0);
            let fall = at(&s, &start, "hips").y - at(&s, &a, "hips").y;
            assert!((fall - DROP_HEIGHT).abs() < 0.05, "pair {k} falls {fall}");
            if k == 0 {
                for (hand, off) in [("hand_l", -1.0), ("hand_r", 1.0)] {
                    let shoulder = on(
                        &s,
                        &v,
                        if off < 0.0 {
                            "upper_arm_l"
                        } else {
                            "upper_arm_r"
                        },
                        Vec3::new(0.02 * -off, 0.08, 0.06),
                    );
                    let d = at(&s, &a, hand).distance(shoulder);
                    assert!(d < 0.06, "{hand} {d} off the shoulder");
                }
            }
        }
        for t in [DROP_STAB_AT + 0.05, 0.45, 0.68] {
            let (a, v) = both(&s, 1, t);
            let h = a[s.bone("hand_r")];
            let tip = h.t + h.r * Vec3::new(0.0, -0.085, -(DAGGER_BLADE + 0.03));
            let want = on(&s, &v, "chest", DROP_STAB_TIP);
            assert!(
                tip.distance(want) < 0.06,
                "blade tip {tip} vs {want} at {t}"
            );
        }
    }

    #[test]
    fn down_on_its_face_with_the_attacker_astride() {
        let s = super::super::skeleton();
        for (k, lying) in [(0, OUT_COLD_FRONT), (1, DEAD_FACE_DOWN)] {
            let secs = PAIRS[k].2;
            let end = posed(&s, PAIRS[k].1, secs);
            let lie = posed(&s, lying, 0.0);
            for b in ["hips", "head", "hand_l", "hand_r", "foot_l", "foot_r"] {
                let (p, q) = (at(&s, &end, b), at(&s, &lie, b));
                assert!(p.distance(q) < 0.02, "pair {k} {b} {p} vs {q}");
            }
            // Crouched over it and standing astride it after: the feet clear of its body,
            // the hips over the place the game moves the root to.
            for t in [DROP_DOWN_AT + 0.2, secs] {
                let (a, v) = both(&s, k, t);
                for b in ["foot_l", "foot_r"] {
                    let foot = at(&s, &a, b);
                    assert!(foot.y < 0.14, "pair {k} {b} off the floor at {foot}, {t}");
                    for vb in [
                        "hips",
                        "spine",
                        "upper_leg_l",
                        "upper_leg_r",
                        "lower_leg_l",
                        "lower_leg_r",
                        "foot_l",
                        "foot_r",
                    ] {
                        let d = foot.distance(at(&s, &v, vb));
                        assert!(d > 0.12, "pair {k} {b} {d} from the victim's {vb} at {t}");
                    }
                }
            }
            let a = posed(&s, PAIRS[k].0, secs);
            let hips = at(&s, &a, "hips");
            assert!(
                (hips.z - DROP_ENDS_AT.z).abs() < 0.03 && hips.x.abs() < 0.03,
                "pair {k} ends with the hips at {hips}"
            );
        }
    }
}
