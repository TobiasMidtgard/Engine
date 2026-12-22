//! The badly hurt: sitting slumped against something behind ([`SLUMPED`]: a log, a wall, a
//! cart wheel) with a hand pressed to the wound and the head hanging, breathing hard; and an
//! arm carried in a sling ([`SLING`], either side), whatever the rest of the body does.
//!
//! `slumped` (0 or 1, from NPC AI or a scene) lowers the person to the ground with a hand
//! behind, holds it there, and brings it up again when it drops (a body created with it up
//! sits down at once). Where things are, from where the person stood (facing −Z): the thing
//! leant on [`SLUMP_BACK`] behind. `sling_l` / `sling_r` (0..1) carry that forearm across
//! the belly, the hand at the far side of the chest. A lame leg (`lame_l` / `lame_r`) is
//! [`crate::wounds`]'s limp and stiff knee without a wound.
//!
//! Dying of a wound (Kit Fenn with a bolt in his side): `clutch` (0..1) walks hunched toward
//! the left side with the right hand pressed to it (with `lame_l` it staggers). With `dying`
//! up (0 or 1) the person sits down slumped as for `slumped` (if not already), and there the
//! breaths slow and grow shallow, one last deep breath (the `last_breath` event), and they go:
//! the head rolls and drops, the hand slides off the wound, the eyes half close (the `slack`
//! curve). Then they stay dead ([`DEAD_SLUMPED`]); dropping `dying` before the last breath
//! keeps them alive and slumped.
//!
//! Binding a wound (the bite from the sheepfold's wolves): the trigger `bandage` lifts the
//! left forearm across the front, the head bowed over it, and the right hand winds a bandage
//! round it four times, working toward the wrist, then pulls the end tight twice (the
//! `bandage_tied` event at [`BANDAGE_TIED`]: the game puts [`crate::props::spawn_bandage`] on
//! the arm) and the arm comes down, the hand flexed once to try it. Standing, the feet set.

use engine_core::prelude::*;

use super::{Arm, Key, RELAXED};
use crate::build::keyed;
use crate::clip::AnimationClip;
use crate::graph::{BoneMaskDef, Cmp, Condition, NodeDef, StateDef, TransitionDef, Weight};
use crate::skeleton::Skeleton;
use crate::xform::Xf;

/// Sitting slumped on the ground while up (0 or 1).
pub const SLUMPED: &str = "slumped";
/// Carrying the left or right arm in a sling (0..1).
pub const SLING: [&str; 2] = ["sling_l", "sling_r"];
/// Limping on a lame left or right leg (0..1): the wound pass's limp and a stiff knee.
pub const LAME: [&str; 2] = ["lame_l", "lame_r"];

/// Walking hunched with a hand pressed to the left side (0..1).
pub const CLUTCH: &str = "clutch";
/// Dying where they sit slumped (0 or 1).
pub const DYING: &str = "dying";
/// The states of a death: the breaths running out, and dead.
pub const DYING_SLUMPED: &str = "dying_slumped";
pub const DEAD_SLUMPED: &str = "dead_slumped";
/// How long the dying takes, and when the last breath is drawn, s.
pub const DYING_SECS: f32 = 8.0;
pub const LAST_BREATH: f32 = 5.9;
/// From the last breath until still, s.
const GOING: f32 = 1.3;
/// How far the dead head rolls toward the right shoulder, degrees.
const HEAD_ROLL: f32 = 26.0;

/// The states: getting down, sitting slumped, getting up again.
pub const SLUMP_DOWN: &str = "slump_down";
pub const SLUMPED_SITTING: &str = "slumped_sitting";
pub const SLUMP_UP: &str = "slump_up";
/// How far behind the spot the slumped back rests (the face of a log, a wall), m.
pub const SLUMP_BACK: f32 = 0.36;

/// Binding a bite on the left forearm (a trigger), and its state.
pub const BANDAGE: &str = "bandage";
pub const BANDAGING: &str = "bandaging";
/// How long it takes, and when the knot is pulled tight (the `bandage_tied` event), s.
pub const BANDAGE_SECS: f32 = 4.6;
pub const BANDAGE_TIED: f32 = 3.75;
/// Where the left wrist is held across the front while it's bound (character frame, m).
const BANDAGE_WRIST: Vec3 = Vec3::new(0.06, 1.2, -0.42);
/// Where the winding hand's wrist is from the forearm's line: out from it (the palm on the
/// bandage) and back along the way the hand goes round (the fingers lead), m.
const WRAP_OUT: f32 = 0.045;
const WRAP_BEHIND: f32 = 0.075;
/// The turns of the bandage, and when they start and end, s.
const WRAPS: f32 = 4.0;
const WRAP_FROM: f32 = 0.7;
const WRAP_TO: f32 = 3.0;

/// The sling clips (in [`SLING`] order).
const SLING_CLIPS: [&str; 2] = ["sling_arm_l", "sling_arm_r"];

/// The pose of one key on its own: joint angles, with planted hands and feet held by IK.
fn pose(s: &Skeleton, k: Key) -> Vec<(&'static str, Xf)> {
    Key::sample(s, &[Key { at: 0.0, ..k }, Key { at: 1.0, ..k }], 0.0).1
}

/// The model-space pose of `posed` (local transforms of the bones it names).
fn model_of(s: &Skeleton, posed: &[(&'static str, Xf)]) -> Vec<Xf> {
    let mut local = s.rest.clone();
    for (b, x) in posed {
        let k = s.bone(b);
        local[k].r = x.r;
        if x.t != Vec3::ZERO {
            local[k].t = x.t;
        }
    }
    let mut model = s.rest_model.clone();
    s.to_model(&local, &mut model);
    model
}

/// The forearm held up to be bound: the left wrist across the front, the elbow out to the
/// side and down, the head bowed over it.
fn held_out() -> Key {
    Key {
        hips: Key::STAND.hips - Vec3::new(0.0, 0.012, 0.0),
        pitch: -2.0,
        spine: [-3.0, -5.0, -14.0, -24.0],
        plant: [Some(BANDAGE_WRIST), None, None, None],
        elbow: [Vec3::new(-1.0, -0.6, 0.15), Vec3::new(1.0, -0.6, 0.3)],
        effort: 0.15,
        ..Key::STAND
    }
}

/// Where the bite is bound (character frame, m): the middle of the held forearm, its line
/// (elbow to wrist) and two directions square to it (up, and toward the body).
fn forearm(s: &Skeleton) -> (Vec3, Vec3, Vec3, Vec3) {
    let k = super::body_scale(s);
    let m = model_of(s, &pose(s, held_out()));
    let elbow = m[s.bone("lower_arm_l")].t / k;
    let wrist = m[s.bone("hand_l")].t / k;
    let along = (wrist - elbow).normalize();
    let up = (Vec3::Y - along * along.y).normalize();
    let mid = elbow + (wrist - elbow) * 0.55;
    (mid, along, up, along.cross(up))
}

/// The pose `t` seconds into binding the forearm.
fn bandaging_at(s: &Skeleton, t: f32, bite: (Vec3, Vec3, Vec3, Vec3)) -> Vec<(&'static str, Xf)> {
    let (mid, along, up, toward) = bite;
    let k = super::body_scale(s);
    let rest = model_of(s, &pose(s, Key::STAND));
    let hang = |side: usize| rest[s.bone(["hand_l", "hand_r"][side])].t / k;
    let smooth = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    // Up, held, and down again at the end.
    let lift = smooth(t / 0.55) * (1.0 - smooth((t - 4.0) / 0.6));
    // Round the forearm, a little further toward the wrist each turn; over the top first.
    let wrap = ((t - WRAP_FROM) / (WRAP_TO - WRAP_FROM)).clamp(0.0, 1.0);
    // Out from the forearm and the way round, `u` through the winding.
    let dirs = |u: f32| {
        let a = std::f32::consts::TAU * WRAPS * u;
        let out = up * a.cos() + toward * a.sin();
        (out, along.cross(out))
    };
    let round = |u: f32| {
        let (out, ahead) = dirs(u);
        mid + along * (-0.035 + 0.07 * u) + out * WRAP_OUT - ahead * WRAP_BEHIND
    };
    // The end pulled tight out to the right, twice.
    let tug = keyed(
        t,
        &[
            (WRAP_TO, 0.0),
            (3.3, 0.15),
            (3.45, 1.0),
            (3.6, 0.45),
            (BANDAGE_TIED, 1.0),
            (3.95, 0.5),
        ],
    );
    let pulled = round(1.0).lerp(mid + Vec3::new(0.17, 0.07, -0.03), tug);
    let right = if t < WRAP_FROM {
        hang(1).lerp(round(0.0), smooth(t / WRAP_FROM))
    } else if t < WRAP_TO {
        round(wrap)
    } else if t < 4.0 {
        pulled
    } else {
        pulled.lerp(hang(1), smooth((t - 4.0) / 0.6))
    };
    let mut key = Key::STAND.lerp(&held_out(), lift);
    key.plant = [
        Some(hang(0).lerp(BANDAGE_WRIST, lift)),
        Some(right),
        None,
        None,
    ];
    // Bowed lower over the knot.
    key.spine[3] -= 6.0 * tug;
    key.yaw = -6.0 * lift;
    key.effort = 0.15 * lift + 0.45 * tug;
    let mut posed = pose(s, key);
    // The winding hand's palm on the bandage, its fingers leading round the forearm.
    let winding = smooth((t - (WRAP_FROM - 0.25)) / 0.25) * (1.0 - smooth((t - WRAP_TO) / 0.3));
    if winding > 0.0 {
        let (out, ahead) = dirs(wrap);
        // The hand's own frame: the fingers down its −Y, the palm toward its −X (the right
        // hand hangs palm in).
        let want = Quat::from_mat3(&Mat3::from_cols(out, -ahead, out.cross(-ahead)));
        let want = if want.is_finite() {
            want.normalize()
        } else {
            Quat::IDENTITY
        };
        let model = model_of(s, &posed);
        let (hand, arm) = (s.bone("hand_r"), s.bone("lower_arm_r"));
        let now = model[hand].r;
        let turned = now.slerp(want, winding);
        let local = model[arm].r.inverse() * turned;
        match posed.iter_mut().find(|(b, _)| *b == "hand_r") {
            Some((_, x)) => x.r = local,
            None => posed.push(("hand_r", Xf::from_tr(Vec3::ZERO, local))),
        }
    }
    posed
}

fn bandaging(s: &Skeleton) -> AnimationClip {
    let bite = forearm(s);
    let samples = (BANDAGE_SECS * 30.0) as usize + 1;
    AnimationClip::from_fn(BANDAGING, BANDAGE_SECS, samples, false, move |ph| {
        bandaging_at(s, ph * BANDAGE_SECS, bite)
    })
    .with_curve("effort", samples, |ph| {
        let t = ph * BANDAGE_SECS;
        keyed(
            t,
            &[
                (0.0, 0.0),
                (0.6, 0.15),
                (WRAP_TO, 0.15),
                (3.45, 0.6),
                (3.6, 0.3),
                (BANDAGE_TIED, 0.6),
                (4.1, 0.1),
                (BANDAGE_SECS, 0.0),
            ],
        )
    })
    // The held hand loose and open; it closes once, trying the binding, as it comes down.
    .with_curve("open_l", samples, |ph| {
        keyed(
            ph * BANDAGE_SECS,
            &[(0.0, 0.0), (0.6, 0.4), (4.0, 0.4), (4.2, 0.0)],
        )
    })
    .with_curve("fist", samples, |ph| {
        keyed(ph * BANDAGE_SECS, &[(4.1, 0.0), (4.3, 0.8), (4.5, 0.0)])
    })
    .with_event(BANDAGE_TIED / BANDAGE_SECS, "bandage_tied", Some("hand_r"))
}

/// A clip through `keys` (sorted by phase), with their effort.
fn through(s: &Skeleton, name: &str, secs: f32, looping: bool, keys: &[Key]) -> AnimationClip {
    let samples = (secs * 30.0) as usize + 1;
    AnimationClip::from_fn(name, secs, samples, looping, |ph| {
        Key::sample(s, keys, ph).1
    })
    .with_curve("effort", samples, |ph| Key::sample(s, keys, ph).0.effort)
}

/// The good foot (right) drawn up, the other leg out long.
const FEET: [Vec3; 2] = [Vec3::new(-0.2, 0.08, -0.78), Vec3::new(0.17, 0.08, -0.38)];

/// Slumped: the back on what is behind, the hips on the ground, the head hanging, the right
/// hand pressed under the left ribs and the left arm loose on the ground. `breath` −1..1.
pub(super) fn slumped_key(at: f32, breath: f32) -> Key {
    let b = breath;
    Key {
        at,
        hips: Vec3::new(0.0, 0.13, SLUMP_BACK - 0.2),
        pitch: 24.0 + 2.0 * b,
        yaw: 6.0,
        roll: -4.0,
        spine: [-14.0 + 3.0 * b, -12.0 + 4.0 * b, -16.0, -24.0 - b],
        turn: [0.0; 4],
        tilt: [0.0; 4],
        arm: [
            Arm {
                flex: 12.0,
                twist: -10.0,
                abduct: -5.0,
                elbow: 18.0,
                wrist: 10.0,
                protract: 2.0,
                elevate: 1.0 + 2.0 * b,
            },
            Arm {
                flex: 30.0,
                twist: 60.0,
                abduct: -24.0,
                elbow: 112.0,
                wrist: 14.0,
                protract: 8.0,
                elevate: 3.0 + 3.0 * b,
            },
        ],
        leg: [[76.0, 8.0, 14.0, 6.0], [98.0, 12.0, 104.0, 8.0]],
        plant: [
            Some(Vec3::new(-0.3, 0.05, 0.04)),
            Some(Vec3::new(-0.05, 0.36 + 0.008 * b, -0.02)),
            Some(FEET[0]),
            Some(FEET[1]),
        ],
        knee: [Vec3::new(-0.2, 1.0, -0.3), Vec3::new(0.3, 1.0, -0.4)],
        elbow: Key::ELBOWS_BACK,
        effort: 0.3,
    }
}

/// Halfway down: crouched over the good foot, a hand back on the ground.
fn crouch_key(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.46, SLUMP_BACK - 0.3),
        pitch: -18.0,
        yaw: 4.0,
        roll: -3.0,
        spine: [-10.0, -6.0, 0.0, -6.0],
        turn: [0.0; 4],
        tilt: [0.0; 4],
        arm: [
            Arm {
                flex: -30.0,
                twist: 0.0,
                abduct: -10.0,
                elbow: 10.0,
                wrist: 40.0,
                protract: -4.0,
                elevate: 4.0,
            },
            Arm {
                flex: 30.0,
                twist: 60.0,
                abduct: -24.0,
                elbow: 110.0,
                wrist: 14.0,
                protract: 8.0,
                elevate: 3.0,
            },
        ],
        leg: [[60.0, 8.0, 110.0, 20.0], [70.0, 10.0, 120.0, 30.0]],
        plant: [
            Some(Vec3::new(-0.26, 0.05, SLUMP_BACK - 0.08)),
            Some(Vec3::new(-0.05, 0.75, -0.14)),
            Some(Vec3::new(-0.14, 0.08, -0.22)),
            Some(Vec3::new(0.16, 0.08, -0.26)),
        ],
        knee: [Vec3::new(-0.2, 0.3, -1.0), Vec3::new(0.2, 0.3, -1.0)],
        elbow: Key::ELBOWS_BACK,
        effort: 0.7,
    }
}

/// Standing, holding the wound.
fn stand_key(at: f32) -> Key {
    Key {
        at,
        spine: [-6.0, -4.0, 0.0, -4.0],
        arm: [
            RELAXED,
            Arm {
                flex: 30.0,
                twist: 60.0,
                abduct: -24.0,
                elbow: 112.0,
                wrist: 14.0,
                protract: 8.0,
                elevate: 3.0,
            },
        ],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.12, 0.08, -0.05)),
            Some(Vec3::new(0.12, 0.08, -0.05)),
        ],
        effort: 0.3,
        ..Key::STAND
    }
}

/// Dead where they sat: sunk a little lower, the head hanging forward and over, the right
/// hand fallen from the wound to the ground beside the hip, both arms slack.
fn dead_key(at: f32) -> Key {
    Key {
        hips: Vec3::new(0.0, 0.12, SLUMP_BACK - 0.17),
        pitch: 28.0,
        yaw: 4.0,
        roll: 3.0,
        spine: [-16.0, -14.0, -26.0, -44.0],
        arm: [
            Arm {
                flex: 8.0,
                twist: -14.0,
                abduct: -4.0,
                elbow: 14.0,
                wrist: 14.0,
                protract: 0.0,
                elevate: -2.0,
            },
            Arm {
                flex: 14.0,
                twist: 10.0,
                abduct: -8.0,
                elbow: 30.0,
                wrist: 20.0,
                protract: 2.0,
                elevate: -2.0,
            },
        ],
        plant: [
            Some(Vec3::new(-0.3, 0.04, 0.05)),
            Some(Vec3::new(0.26, 0.04, -0.04)),
            Some(FEET[0]),
            Some(FEET[1] + Vec3::new(0.03, 0.0, -0.06)),
        ],
        effort: 0.0,
        ..slumped_key(at, -1.0)
    }
}

/// The last breaths: from slumped breathing hard (the time `t` into [`DYING_SLUMPED`]),
/// slower and shallower, one deep breath at [`LAST_BREATH`], out, gone.
fn dying_at(s: &Skeleton, t: f32) -> Vec<(&'static str, Xf)> {
    let mut posed = if t < LAST_BREATH - 0.7 {
        // Half a breath a second slowing to a quarter, each shallower than the last.
        let phase = 0.5 * t - 0.025 * t * t;
        let depth = 1.0 - 0.1 * t;
        pose(
            s,
            slumped_key(0.0, depth * (std::f32::consts::TAU * phase).sin()),
        )
    } else if t < LAST_BREATH {
        // The last breath: drawn deep, the chest lifting and the head coming up a little.
        let x = (t - (LAST_BREATH - 0.7)) / 0.7;
        let b = -0.4 + 2.0 * (x * std::f32::consts::FRAC_PI_2).sin();
        let mut k = slumped_key(0.0, b);
        k.spine[3] += 8.0 * x;
        pose(s, k)
    } else {
        let u = ((t - LAST_BREATH) / GOING).clamp(0.0, 1.0);
        let u = u * u * (3.0 - 2.0 * u);
        let mut first = slumped_key(0.0, 1.6);
        first.spine[3] += 8.0;
        Key::sample(s, &[first, dead_key(1.0)], u).1
    };
    let roll = HEAD_ROLL * dead_share(t);
    roll_head(&mut posed, roll);
    posed
}

/// How far into being dead at `t` into the dying, 0..1.
fn dead_share(t: f32) -> f32 {
    let u = ((t - LAST_BREATH) / GOING).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Tip the head over toward the right shoulder by `deg`.
fn roll_head(posed: &mut [(&'static str, Xf)], deg: f32) {
    for (name, x) in posed.iter_mut() {
        match *name {
            "head" => x.r *= Quat::from_rotation_z(-(deg * 0.6).to_radians()),
            "neck" => x.r *= Quat::from_rotation_z(-(deg * 0.4).to_radians()),
            _ => {}
        }
    }
}

/// Where the right wrist is held while clutching, from the feet (standing): before the belly,
/// the hand reaching on to the left side under the ribs.
const CLUTCH_WRIST: Vec3 = Vec3::new(-0.04, 1.11, -0.17);

/// The right arm of someone holding a wound in the left side as they walk.
fn clutch_arm() -> Arm {
    Arm {
        flex: 4.0,
        twist: 80.0,
        abduct: -18.0,
        elbow: 84.0,
        wrist: 16.0,
        protract: 10.0,
        elevate: 2.0,
    }
}

/// The forearm across the belly in a sling, the shoulder drawn up a little to hold it.
fn sling_arm() -> (Arm, f32) {
    (
        Arm {
            flex: 18.0,
            twist: 62.0,
            abduct: -20.0,
            elbow: 94.0,
            wrist: 6.0,
            protract: 6.0,
            elevate: 4.0,
        },
        // Thumb up, palm to the body.
        -20.0,
    )
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    // Breathing hard and shallow: a short in, a long out.
    let breathing = |ph: f32| {
        let x = (ph * 3.0).fract();
        if x < 0.35 {
            -1.0 + 2.0 * (x / 0.35)
        } else {
            1.0 - 2.0 * ((x - 0.35) / 0.65)
        }
    };
    let slumped = AnimationClip::from_fn(SLUMPED_SITTING, 6.0, 121, true, |ph| {
        pose(s, slumped_key(0.0, breathing(ph)))
    })
    .with_curve("effort", 2, |_| 0.3)
    .with_curve("floor", 2, |_| 1.0);
    let down = through(
        s,
        SLUMP_DOWN,
        1.8,
        false,
        &[stand_key(0.0), crouch_key(0.45), slumped_key(1.0, 0.0)],
    )
    .with_curve("floor", 2, |_| 1.0);
    let up = through(
        s,
        SLUMP_UP,
        2.2,
        false,
        &[slumped_key(0.0, 0.0), crouch_key(0.55), stand_key(1.0)],
    )
    .with_curve("floor", 2, |_| 1.0);
    let sling = (0..2).map(|side| {
        let (a, supinate) = sling_arm();
        AnimationClip::from_fn(SLING_CLIPS[side], 1.0, 2, true, move |_| {
            let mut p = super::PoseBuilder::new(s);
            super::arm(&mut p, side, a);
            let sgn = super::S[side];
            p.rot(super::LOWER_ARM[side], a.elbow, supinate * sgn, 0.0);
            p.take()
        })
    });
    // Dying: the breaths running out, then still.
    let samples = (DYING_SECS * 30.0) as usize + 1;
    let dying = AnimationClip::from_fn(DYING_SLUMPED, DYING_SECS, samples, false, |ph| {
        dying_at(s, ph * DYING_SECS)
    })
    .with_curve("effort", samples, |ph| {
        let t = ph * DYING_SECS;
        let gasp = if (LAST_BREATH - 0.7..LAST_BREATH).contains(&t) {
            0.3
        } else {
            0.0
        };
        ((0.35 - 0.03 * t).max(0.1) + gasp) * (1.0 - dead_share(t))
    })
    .with_curve("slack", samples, |ph| dead_share(ph * DYING_SECS))
    .with_curve("floor", 2, |_| 1.0)
    .with_event(LAST_BREATH / DYING_SECS, "last_breath", Some("chest"));
    let dead = AnimationClip::from_fn(DEAD_SLUMPED, 2.0, 2, true, |_| dying_at(s, DYING_SECS))
        .with_curve("slack", 2, |_| 1.0)
        .with_curve("floor", 2, |_| 1.0);
    // Clutching the wound on the move: the right arm (over the walk's), and a hunch toward the
    // left side added to it.
    // (The wrist held by IK in front of the belly, the hand flat on the left side under the
    // ribs; only the arm's bones are layered, so it rides on whatever the trunk does.)
    let clutch_arm = AnimationClip::from_fn("clutch_arm", 1.0, 2, true, |_| {
        let mut k = stand_key(0.0);
        k.arm[1] = clutch_arm();
        k.plant[1] = Some(CLUTCH_WRIST);
        pose(s, k)
    });
    let hunch = AnimationClip::from_fn("clutch_hunch", 1.0, 2, true, |_| {
        let mut p = super::PoseBuilder::new(s);
        super::spine(
            &mut p,
            [-7.0, -7.0, -2.0, 6.0],
            [0.0, -2.0, -2.0, 0.0],
            [5.0, 4.0, -3.0, -4.0],
        );
        p.take()
    });
    [
        slumped,
        down,
        up,
        dying,
        dead,
        clutch_arm,
        hunch,
        bandaging(s),
    ]
    .into_iter()
    .chain(sling)
    .collect()
}

pub(super) fn states() -> Vec<StateDef> {
    let state = |name: &str, node: NodeDef| StateDef {
        name: name.into(),
        node,
        speed: 1.0,
        speed_param: None,
    };
    vec![
        state(SLUMP_DOWN, NodeDef::one_shot(SLUMP_DOWN)),
        state(SLUMPED_SITTING, NodeDef::clip(SLUMPED_SITTING)),
        state(SLUMP_UP, NodeDef::one_shot(SLUMP_UP)),
        state(DYING_SLUMPED, NodeDef::one_shot(DYING_SLUMPED)),
        state(DEAD_SLUMPED, NodeDef::clip(DEAD_SLUMPED)),
        state(BANDAGING, NodeDef::one_shot(BANDAGING)),
    ]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    // Down for either; up again only when neither is up.
    let up = Condition::Any(vec![
        Condition::param(SLUMPED, Cmp::Gt, 0.5),
        Condition::param(DYING, Cmp::Gt, 0.5),
    ]);
    let down = Condition::All(vec![
        Condition::param(SLUMPED, Cmp::Lt, 0.5),
        Condition::param(DYING, Cmp::Lt, 0.5),
    ]);
    vec![
        TransitionDef::new("move", SLUMP_DOWN, up, 0.35),
        TransitionDef::new(SLUMP_DOWN, SLUMPED_SITTING, Condition::Finished, 0.3),
        TransitionDef::new(SLUMP_DOWN, SLUMP_UP, down.clone(), 0.4),
        TransitionDef::new(
            SLUMPED_SITTING,
            DYING_SLUMPED,
            Condition::param(DYING, Cmp::Gt, 0.5),
            0.4,
        ),
        TransitionDef::new(SLUMPED_SITTING, SLUMP_UP, down, 0.4),
        TransitionDef::new(DYING_SLUMPED, DEAD_SLUMPED, Condition::Finished, 0.2),
        TransitionDef::new(
            DYING_SLUMPED,
            SLUMPED_SITTING,
            Condition::param(DYING, Cmp::Lt, 0.5),
            0.6,
        ),
        TransitionDef::new(SLUMP_UP, "move", Condition::Finished, 0.35).inertialize(),
        TransitionDef::new("move", BANDAGING, Condition::trigger(BANDAGE), 0.3),
        TransitionDef::new(BANDAGING, "move", Condition::Finished, 0.35).inertialize(),
        TransitionDef::new(
            BANDAGING,
            super::COLLAPSE,
            Condition::param("downed", Cmp::Gt, 0.5),
            0.2,
        ),
    ]
}

/// Walking or standing with a hand on the wound, hunched over it, by `clutch`.
pub(super) fn clutching(base: NodeDef) -> NodeDef {
    NodeDef::Layer {
        base: Box::new(NodeDef::Additive {
            base: Box::new(base),
            additive: Box::new(NodeDef::clip("clutch_hunch")),
            weight: Weight::param(CLUTCH),
        }),
        overlay: Box::new(NodeDef::clip("clutch_arm")),
        mask: BoneMaskDef {
            bones: vec![
                super::UPPER_ARM[1].to_string(),
                super::CLAVICLE[1].to_string(),
            ],
            include_children: true,
        },
        weight: Weight::param(CLUTCH),
        additive: false,
    }
}

/// The sling arms over whatever the body does (the whole graph: standing, sitting, slumped).
pub(super) fn layer(base: NodeDef) -> NodeDef {
    (0..2).fold(base, |base, side| NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(NodeDef::clip(SLING_CLIPS[side])),
        mask: BoneMaskDef {
            bones: vec![
                super::UPPER_ARM[side].to_string(),
                super::CLAVICLE[side].to_string(),
            ],
            include_children: true,
        },
        weight: Weight::param(SLING[side]),
        additive: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bandage_is_wound_round_the_held_forearm_and_tied() {
        let s = super::super::skeleton();
        let clip = bandaging(&s);
        let (mid, along, up, toward) = forearm(&s);
        let at = |t: f32| model_of(&s, &bandaging_at(&s, t, (mid, along, up, toward)));
        // The forearm is held up across the front.
        let m = at(2.0);
        let wrist = m[s.bone("hand_l")].t;
        assert!(
            wrist.distance(BANDAGE_WRIST) < 0.02,
            "the left wrist at {wrist}"
        );
        // The winding hand stays at the forearm and goes round it: over and under, four
        // times.
        let mut sides = Vec::new();
        let n = 80;
        for i in 0..=n {
            let t = WRAP_FROM + (WRAP_TO - WRAP_FROM) * i as f32 / n as f32;
            let m = at(t);
            let hand = m[s.bone("hand_r")];
            // The palm's middle, a little down the hand.
            let palm = hand.transform_point(Vec3::new(0.0, -0.07, 0.0));
            let off = palm - mid;
            let across = off - along * off.dot(along);
            assert!(
                across.length() < 0.1,
                "the hand {across} from the forearm at {t}"
            );
            sides.push(across.dot(up) > 0.0);
        }
        let changes = sides.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(changes >= 7, "over and under {changes} times");
        let _ = toward;
        assert!(
            clip.events
                .iter()
                .any(|e| e.name == "bandage_tied" && (e.time - BANDAGE_TIED).abs() < 0.02),
            "the knot's event"
        );
    }
}
