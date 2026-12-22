//! Second looks and backing off ([`crate::wary`] plays the double take and eases the hands).
//!
//! * `double_take` ([`DOUBLE_TAKE_SECS`], played over the body): a glance off to the left
//!   that drifts on, the head snapping back (event `snapped` at [`SNAPPED_AT`]), a half step
//!   in on the right foot to peer, held, and back. The feet end where they started.
//! * `placate` (0..1, eased into [`PLACATING`] over whatever the legs do): both hands
//!   up and open before the chest, palms out, patting the air ("easy, easy"), the shoulders up
//!   and the head drawn back. Walking backward (the game moves the root back, `speed` up to
//!   [`BACK_AWAY_SPEED`]) it backs away; standing, it talks someone down. (Giving up is
//!   `surrender` or the cutpurse's `hands_up`: hands beside the head.)
//! * `menace` (0..1, eased into [`MENACING`]): the other side of it, coming on with a blade:
//!   leant in, the knife held out low ahead in the right fist, point up and forward, the left
//!   hand out open to fend and grab, the head down and the eyes up. Draw the dagger with the
//!   game's `dagger_drawn` ([`crate::takedown::DAGGER_DRAWN`]).
//! * Character frame, a 1.8 m body.

use super::merry::HandGoal;
use super::water::with_hands;
use super::*;

pub const DOUBLE_TAKE: &str = "double_take";
pub const DOUBLE_TAKE_SECS: f32 = 2.4;
/// The head is back on what it saw (event `snapped`), s.
pub const SNAPPED_AT: f32 = 0.78;
/// The game's param (0..1), the eased layer weight, and the layer's clip.
pub const PLACATE: &str = "placate";
pub const PLACATING: &str = "placating";
const EASY_NOW_CLIP: &str = "easy_now";
/// The game's param (0..1) and the eased layer weight for the knife held out.
pub const MENACE: &str = "menace";
pub const MENACING: &str = "menacing";
const KNIFE_OUT_CLIP: &str = "knife_out";
/// Where the knife fist and the fending hand are held, the character frame (m, × height / 1.8).
const KNIFE_AT: Vec3 = Vec3::new(0.19, 1.08, -0.4);
const FEND_AT: Vec3 = Vec3::new(-0.2, 1.2, -0.44);
/// A wary pace backward, m/s (×height/1.8).
pub const BACK_AWAY_SPEED: f32 = 0.8;

/// Where the wrists are held up, the character frame (m, × height / 1.8).
const HANDS_AT: [Vec3; 2] = [Vec3::new(-0.27, 1.36, -0.3), Vec3::new(0.27, 1.36, -0.3)];

const FEET: [Vec3; 2] = [
    Vec3::new(-0.117, 0.073, -0.03),
    Vec3::new(0.117, 0.073, -0.03),
];

/// Standing, the head and chest turned `turn` degrees (+ to the left), the feet set.
fn looking(at: f32, turn: f32) -> Key {
    Key {
        at,
        turn: [0.0, turn * 0.1, turn * 0.25, turn * 0.65],
        plant: [None, None, Some(FEET[0]), Some(FEET[1])],
        ..Key::STAND
    }
}

/// The half step in on the right foot, leant to peer, the head pushed forward.
fn peering(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.02, HIPS_HEIGHT - 0.03, -0.12),
        pitch: -7.0,
        // The chest in and the chin out, the eyes kept level on it.
        spine: [-3.0, -4.0, -3.0, 16.0],
        turn: [0.0, -1.0, -2.0, -3.0],
        arm: [
            Arm {
                flex: 8.0,
                elbow: 14.0,
                ..Arm::HANG
            },
            Arm {
                flex: 10.0,
                elbow: 18.0,
                ..Arm::HANG
            },
        ],
        plant: [
            None,
            None,
            Some(FEET[0]),
            Some(FEET[1] + Vec3::new(0.0, 0.0, -0.3)),
        ],
        effort: 0.3,
        ..Key::STAND
    }
}

/// A glance away, the snap back, the half step in, back.
fn double_take(s: &Skeleton) -> AnimationClip {
    let secs = DOUBLE_TAKE_SECS;
    let ph = |t: f32| t / secs;
    // The step's swing: the right foot up off the ground on the way in and out.
    let lifted = |at: f32| {
        let mut k = peering(at);
        k.hips.z = -0.06;
        k.pitch = -4.0;
        k.plant[3] = Some(FEET[1] + Vec3::new(0.0, 0.07, -0.15));
        k
    };
    let keys = vec![
        looking(0.0, 0.0),
        looking(ph(0.35), 48.0),
        // Drifting on, then the snap: a touch past, and settled.
        looking(ph(0.56), 55.0),
        looking(ph(SNAPPED_AT), -5.0),
        looking(ph(0.92), -2.0),
        lifted(ph(1.08)),
        peering(ph(1.25)),
        peering(ph(1.8)),
        lifted(ph(1.98)),
        looking(ph(2.15), 0.0),
        Key {
            at: 1.0,
            ..Key::STAND
        },
    ];
    let samples = (secs * 30.0) as usize + 1;
    let effort = keys.clone();
    AnimationClip::from_fn(DOUBLE_TAKE, secs, samples, false, move |p| {
        Key::sample(s, &keys, p).1
    })
    .with_curve("effort", samples, move |p| {
        Key::sample(s, &effort, p).0.effort
    })
    .with_event(ph(SNAPPED_AT), "snapped", Some("head"))
}

/// The upper body with both hands up and open, patting the air.
fn easy_now(s: &Skeleton) -> AnimationClip {
    const SECS: f32 = 2.4;
    let k = body_scale(s);
    AnimationClip::from_fn(EASY_NOW_CLIP, SECS, 49, true, move |ph| {
        let tau = std::f32::consts::TAU;
        let pat = (ph * tau * 2.0).sin();
        let breath = (1.0 - (ph * tau).cos()) * 0.5;
        let key = Key {
            at: 0.0,
            pitch: 3.0,
            spine: [2.0 + breath, 1.0 + breath, -2.0, 6.0],
            arm: [Arm {
                elevate: 8.0,
                ..Arm::HANG
            }; 2],
            ..Key::STAND
        };
        let pose = Key::sample(s, &[key], 0.0).1;
        with_hands(s, pose, |_| {
            [0, 1].map(|side| {
                let x = if side == 0 { -1.0 } else { 1.0 };
                // Each pat a little out and down, the palms toward the trouble.
                let wrist = (HANDS_AT[side] + Vec3::new(0.0, -0.02 * pat, -0.025 * pat)) * k;
                Some(HandGoal {
                    wrist,
                    fingers: Vec3::new(0.12 * x, 1.0, 0.12).normalize(),
                    palm: Vec3::new(0.15 * x, 0.1, -1.0).normalize(),
                    elbow: Vec3::new(0.8 * x, -1.0, 0.2).normalize(),
                })
            })
        })
    })
    .with_curve("effort", 2, |_| 0.3)
}

/// The upper body leant in with a knife held out low ahead, the left hand out to fend.
fn knife_out(s: &Skeleton) -> AnimationClip {
    const SECS: f32 = 2.0;
    let k = body_scale(s);
    AnimationClip::from_fn(KNIFE_OUT_CLIP, SECS, 41, true, move |ph| {
        let tau = std::f32::consts::TAU;
        // A slow weave of the point, side to side, and a breath.
        let weave = (ph * tau).sin();
        let breath = (1.0 - (ph * tau * 2.0).cos()) * 0.5;
        let key = Key {
            at: 0.0,
            pitch: -6.0,
            spine: [-4.0 - breath, -3.0, -2.0, 9.0],
            turn: [0.0, 3.0, 5.0, -6.0],
            arm: [Arm {
                elevate: 10.0,
                ..Arm::HANG
            }; 2],
            ..Key::STAND
        };
        let pose = Key::sample(s, &[key], 0.0).1;
        with_hands(s, pose, |_| {
            [
                Some(HandGoal {
                    wrist: (FEND_AT + Vec3::new(0.01 * weave, 0.0, 0.0)) * k,
                    fingers: Vec3::new(0.15, 0.25, -1.0).normalize(),
                    palm: Vec3::new(0.35, -0.9, -0.2).normalize(),
                    elbow: Vec3::new(-0.7, -1.0, 0.2).normalize(),
                }),
                Some(HandGoal {
                    wrist: (KNIFE_AT + Vec3::new(0.035 * weave, 0.01 * breath, 0.0)) * k,
                    fingers: Vec3::new(-0.05, -0.8, -0.6).normalize(),
                    palm: Vec3::NEG_X,
                    elbow: Vec3::new(0.6, -1.0, 0.3).normalize(),
                }),
            ]
        })
    })
    .with_curve("effort", 2, |_| 0.45)
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![double_take(s), easy_now(s), knife_out(s)]
}

/// The placating and menacing layers over whatever the legs do.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let layer = |base: NodeDef, clip: &str, weight: &str| NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(NodeDef::clip(clip)),
        mask: BoneMaskDef {
            bones: vec!["spine".into()],
            include_children: true,
        },
        weight: Weight::param(weight),
        additive: false,
    };
    layer(
        layer(base, KNIFE_OUT_CLIP, MENACING),
        EASY_NOW_CLIP,
        PLACATING,
    )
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

    #[test]
    fn the_head_snaps_back_and_the_feet_end_where_they_began() {
        let s = super::super::skeleton();
        let c = double_take(&s);
        let start = posed(&s, &c, 0.0);
        let away = posed(&s, &c, 0.5);
        let back = posed(&s, &c, SNAPPED_AT);
        let end = posed(&s, &c, DOUBLE_TAKE_SECS);
        // Looking off to the left, then ahead again.
        let ahead = |m: &[Xf]| m[s.bone("head")].r * Vec3::NEG_Z;
        let a = ahead(&away);
        assert!(a.x < -0.4, "glancing away {a}");
        let b = ahead(&back);
        assert!(b.x.abs() < 0.15 && b.z < -0.9, "snapped back {b}");
        for f in ["foot_l", "foot_r"] {
            let (p, q) = (start[s.bone(f)].t, end[s.bone(f)].t);
            assert!(p.distance(q) < 0.02, "{f} {p} vs {q}");
        }
        // The right foot steps in, the left stays.
        let mid = posed(&s, &c, 1.5);
        let step = start[s.bone("foot_r")].t.z - mid[s.bone("foot_r")].t.z;
        assert!(step > 0.22, "the half step {step}");
        let stay = start[s.bone("foot_l")].t.distance(mid[s.bone("foot_l")].t);
        assert!(stay < 0.03, "the left foot moved {stay}");
    }

    #[test]
    fn the_knife_is_held_out_ahead() {
        let s = super::super::skeleton();
        let c = knife_out(&s);
        for t in [0.0, 0.5, 1.0, 1.5] {
            let m = posed(&s, &c, t);
            let r = m[s.bone("hand_r")].t;
            assert!(r.distance(KNIFE_AT) < 0.07, "knife fist at {r}");
            let l = m[s.bone("hand_l")].t;
            assert!(l.distance(FEND_AT) < 0.06, "fending hand at {l}");
        }
    }

    #[test]
    fn the_hands_are_up_and_open() {
        let s = super::super::skeleton();
        let c = easy_now(&s);
        for t in [0.0, 0.6, 1.2] {
            let m = posed(&s, &c, t);
            for (side, h) in ["hand_l", "hand_r"].into_iter().enumerate() {
                let p = m[s.bone(h)].t;
                assert!(p.distance(HANDS_AT[side]) < 0.06, "{h} at {p}");
                // The palm out ahead.
                let palm = m[s.bone(h)].r * if side == 0 { Vec3::X } else { Vec3::NEG_X };
                assert!(palm.z < -0.6, "{h} palm {palm}");
            }
        }
    }
}
