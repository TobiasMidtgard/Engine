//! A stretcher carried by two ([`crate::stretcher`] plays the bearers' side and moves the
//! stretcher and the body on it): one bearer at each end, both facing the way they go, the
//! poles in their fists at their sides (the front one) or ahead of it (the back one).
//!
//! * **Bearers.** The game's `stretcher_end` param says which end (0 front, 1 back). The
//!   back one stands [`BEARER_SPAN`] behind the front one (× height / 1.8), both facing the
//!   same way, the stretcher between them on the ground. `lift_stretcher`
//!   ([`LIFT_STRETCHER_SECS`]): down into a squat, the hands on the handles (the clips'
//!   `stretcher_grip` curve comes up: [`crate::stretcher`] moves the stretcher with the fists
//!   from then on), up with it (event `stretcher_up` at [`STRETCHER_UP_AT`]). The game's
//!   `carrying_stretcher` (0/1) then holds the poles over whatever the legs do, walking or
//!   standing. `set_down_stretcher` ([`SET_DOWN_STRETCHER_SECS`], event `stretcher_down` at
//!   [`STRETCHER_DOWN_AT`]) lowers it to the ground and lets go; set `carrying_stretcher` to 0
//!   with it.
//! * **The body on it**: `on_stretcher` (a trigger, from any state) lies it on its back,
//!   still, its feet toward the front, its root on the stretcher's bed (moved there by
//!   [`crate::stretcher`]).

use super::merry::HandGoal;
use super::water::with_hands;
use super::*;

/// The bearer's end (0 front, 1 back).
pub const STRETCHER_END: &str = "stretcher_end";
pub const LIFT_STRETCHER: &str = "lift_stretcher";
/// Each end's lift, in end order.
pub const LIFT_STRETCHER_CLIPS: [&str; 2] = ["lift_stretcher_front", "lift_stretcher_back"];
pub const LIFT_STRETCHER_SECS: f32 = 1.9;
/// Standing with it (event `stretcher_up`), s.
pub const STRETCHER_UP_AT: f32 = 1.45;
pub const SET_DOWN_STRETCHER: &str = "set_down_stretcher";
pub const SET_DOWN_STRETCHER_CLIPS: [&str; 2] =
    ["set_down_stretcher_front", "set_down_stretcher_back"];
pub const SET_DOWN_STRETCHER_SECS: f32 = 1.7;
/// On the ground (event `stretcher_down`), s.
pub const STRETCHER_DOWN_AT: f32 = 0.95;
/// The game's param (0/1), and the eased weights of each end's holding layer.
pub const CARRYING_STRETCHER: &str = "carrying_stretcher";
pub const STRETCHER_HELD: [&str; 2] = ["stretcher_held_front", "stretcher_held_back"];
const HOLD_CLIPS: [&str; 2] = ["hold_stretcher_front", "hold_stretcher_back"];
/// The clips' curve: 1 while the fists hold the poles.
pub const STRETCHER_GRIP: &str = "stretcher_grip";
/// The body's trigger, state and clip.
pub const ON_STRETCHER: &str = "on_stretcher";

/// The stretcher (m): its poles' length, how far apart they are, how high the poles stand
/// off the ground on its feet, and how high the bearers carry them (× height / 1.8).
pub const STRETCHER_LENGTH: f32 = 2.2;
pub const STRETCHER_GAP: f32 = 0.56;
pub const POLE_DOWN: f32 = 0.26;
pub const POLE_HELD: f32 = 0.8;
/// Where each end's fists hold the poles along them, in its own frame (z): the front one's
/// just behind it, the back one's ahead of it at the handles' ends.
pub const GRIP_Z: [f32; 2] = [0.1, -0.3];
/// How far the back bearer stands behind the front one.
pub const BEARER_SPAN: f32 = STRETCHER_LENGTH + GRIP_Z[0] - GRIP_Z[1];

/// The fist's centre on the pole for `end` and `side` at `height`, and the hand's way:
/// fingers down round the pole, palm in toward the stretcher.
fn grip(end: usize, side: usize, height: f32) -> (Vec3, Vec3, Vec3) {
    let x = STRETCHER_GAP * 0.5 * if side == 0 { -1.0 } else { 1.0 };
    let fingers = Vec3::new(0.0, -1.0, if end == 0 { 0.15 } else { -0.15 }).normalize();
    let palm = Vec3::new(if side == 0 { 1.0 } else { -1.0 }, 0.0, 0.0);
    (Vec3::new(x, height, GRIP_Z[end]), fingers, palm)
}

/// The pose with both hands `w` of the way from where it holds them onto the poles at
/// `height`.
fn holding(
    s: &Skeleton,
    pose: Vec<(&'static str, Xf)>,
    end: usize,
    height: f32,
    w: f32,
) -> Vec<(&'static str, Xf)> {
    let k = body_scale(s);
    with_hands(s, pose, |own| {
        [0, 1].map(|side| {
            let h = own[s.bone(HAND[side])];
            let palm_axis = if side == 0 { Vec3::X } else { Vec3::NEG_X };
            let (pw, pf, pp) = (h.t, h.r * Vec3::NEG_Y, h.r * palm_axis);
            let (fist, gf, gp) = grip(end, side, height);
            // The wrist above the fist's centre, back along the fingers.
            let gw = fist * k - gf * 0.085 * k;
            Some(HandGoal {
                wrist: pw.lerp(gw, w),
                fingers: pf.lerp(gf, w).normalize_or(gf),
                palm: pp.lerp(gp, w).normalize_or(gp),
                elbow: Vec3::new(if side == 0 { -0.6 } else { 0.6 }, -0.3, 1.0),
            })
        })
    })
}

/// Standing with the poles: the front one upright with them at its sides, the back one
/// leaning a little over them ahead.
fn carrying(end: usize, at: f32, breath: f32) -> Key {
    let lean = if end == 0 { 0.0 } else { -14.0 };
    Key {
        at,
        pitch: lean * 0.5,
        spine: [-2.0 + lean - breath, -2.0, 0.0, -2.0 - lean],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.13, 0.08, -0.03)),
            Some(Vec3::new(0.13, 0.08, 0.0)),
        ],
        effort: 0.5,
        ..Key::STAND
    }
}

/// Squatting down to the handles on the ground.
fn squatting(end: usize, at: f32, effort: f32) -> Key {
    let (z, pitch, bend) = if end == 0 {
        (0.06, -20.0, -8.0)
    } else {
        (0.14, -32.0, -12.0)
    };
    Key {
        at,
        hips: Vec3::new(0.0, 0.4, z),
        pitch,
        spine: [bend, bend, -4.0, 8.0],
        leg: [[100.0, 14.0, 118.0, 20.0], [100.0, 14.0, 118.0, 20.0]],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.17, 0.08, -0.06)),
            Some(Vec3::new(0.17, 0.08, -0.04)),
        ],
        knee: [Vec3::new(-0.4, 0.2, -1.0), Vec3::new(0.4, 0.2, -1.0)],
        effort,
        ..Key::STAND
    }
}

fn standing(at: f32) -> Key {
    Key {
        at,
        plant: [
            None,
            None,
            Some(Vec3::new(-0.12, 0.08, -0.02)),
            Some(Vec3::new(0.12, 0.08, 0.0)),
        ],
        ..Key::STAND
    }
}

/// A clip through `keys` over `secs`, the hands on the poles by `on(t)` (0..1) at
/// `height(t)`, the grip curve on while they are.
fn through(
    s: &Skeleton,
    name: &str,
    end: usize,
    secs: f32,
    keys: Vec<Key>,
    on: impl Fn(f32) -> f32 + Copy,
    height: impl Fn(f32) -> f32 + Copy,
) -> AnimationClip {
    let samples = (secs * 30.0) as usize + 1;
    let keys2 = keys.clone();
    AnimationClip::from_fn(name, secs, samples, false, move |ph| {
        let t = ph * secs;
        holding(s, Key::sample(s, &keys, ph).1, end, height(t), on(t))
    })
    .with_curve("effort", samples, move |ph| {
        Key::sample(s, &keys2, ph).0.effort
    })
    .with_curve("floor", 2, |_| 1.0)
    .with_curve(STRETCHER_GRIP, samples, move |ph| {
        if on(ph * secs) > 0.97 { 1.0 } else { 0.0 }
    })
}

/// `t` eased from `t0` to `t1` (0..1).
fn ramp(t: f32, t0: f32, t1: f32) -> f32 {
    smooth01(((t - t0) / (t1 - t0)).clamp(0.0, 1.0))
}

fn lift(s: &Skeleton, end: usize) -> AnimationClip {
    let secs = LIFT_STRETCHER_SECS;
    let ph = |t: f32| t / secs;
    let keys = vec![
        standing(0.0),
        squatting(end, ph(0.5), 0.3),
        squatting(end, ph(0.72), 0.9),
        carrying(end, ph(STRETCHER_UP_AT), 0.0),
        carrying(end, 1.0, 0.0),
    ];
    through(
        s,
        LIFT_STRETCHER_CLIPS[end],
        end,
        secs,
        keys,
        |t| ramp(t, 0.15, 0.6),
        |t| POLE_DOWN + (POLE_HELD - POLE_DOWN) * ramp(t, 0.72, STRETCHER_UP_AT),
    )
}

fn set_down(s: &Skeleton, end: usize) -> AnimationClip {
    let secs = SET_DOWN_STRETCHER_SECS;
    let ph = |t: f32| t / secs;
    let keys = vec![
        carrying(end, 0.0, 0.0),
        squatting(end, ph(STRETCHER_DOWN_AT), 0.8),
        squatting(end, ph(1.1), 0.3),
        standing(1.0),
    ];
    through(
        s,
        SET_DOWN_STRETCHER_CLIPS[end],
        end,
        secs,
        keys,
        |t| 1.0 - ramp(t, 1.0, 1.4),
        |t| POLE_HELD - (POLE_HELD - POLE_DOWN) * ramp(t, 0.0, STRETCHER_DOWN_AT),
    )
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let mut out = Vec::new();
    for (end, hold) in HOLD_CLIPS.into_iter().enumerate() {
        out.push(lift(s, end));
        out.push(set_down(s, end));
        out.push(
            AnimationClip::from_fn(hold, 2.4, 25, true, move |ph| {
                let breath = (1.0 - (ph * std::f32::consts::TAU).cos()) * 0.5;
                holding(
                    s,
                    Key::sample(s, &[carrying(end, 0.0, breath)], 0.0).1,
                    end,
                    POLE_HELD,
                    1.0,
                )
            })
            .with_curve(STRETCHER_GRIP, 2, |_| 1.0),
        );
    }
    let flat = flat_on_back();
    out.push(
        AnimationClip::from_fn(ON_STRETCHER, 4.0, 2, true, move |_| {
            Key::sample(s, &[flat, Key { at: 1.0, ..flat }], 0.0).1
        })
        // On the bed, not on its feet: no foot reaching for the ground.
        .with_curve("floor", 2, |_| 1.0),
    );
    out
}

/// Lying on its back on the bed, still, the hips over the root.
pub(super) fn flat_on_back() -> Key {
    let [lying, ..] = get_up_back_keys();
    Key {
        at: 0.0,
        hips: Vec3::new(0.0, 0.11, -0.1),
        // The arms laid along the sides.
        arm: [Arm {
            flex: 4.0,
            elbow: 10.0,
            ..Arm::HANG
        }; 2],
        plant: [None; 4],
        ..lying
    }
}

/// The holding layers over whatever the legs do.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    (0..2).fold(base, |base, end| NodeDef::Layer {
        base: Box::new(base),
        overlay: Box::new(NodeDef::clip(HOLD_CLIPS[end])),
        mask: BoneMaskDef {
            bones: vec!["spine".into()],
            include_children: true,
        },
        weight: Weight::param(STRETCHER_HELD[end]),
        additive: false,
    })
}

pub(super) fn states() -> Vec<StateDef> {
    vec![StateDef {
        name: ON_STRETCHER.into(),
        node: NodeDef::clip(ON_STRETCHER),
        speed: 1.0,
        speed_param: None,
    }]
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    vec![TransitionDef::new(
        "*",
        ON_STRETCHER,
        Condition::trigger(ON_STRETCHER),
        0.2,
    )]
}

/// The fists' centres in `m` (model frames).
#[cfg(test)]
fn fists(s: &Skeleton, m: &[Xf]) -> [Vec3; 2] {
    [0, 1].map(|side| {
        let h = m[s.bone(HAND[side])];
        h.t + h.r * crate::build::weapons::GRIP
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;

    fn posed(s: &Skeleton, name: &str, t: f32) -> (Vec<Xf>, f32) {
        let clip = clips(s).into_iter().find(|c| c.name == name).unwrap();
        let mut local = s.rest.clone();
        clip.sample(t, &ClipBinding::new(&clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        let grip = clip
            .curves
            .iter()
            .find(|c| c.name == STRETCHER_GRIP)
            .and_then(|c| c.track.sample(t))
            .unwrap_or(0.0);
        (model, grip)
    }

    #[test]
    fn the_fists_hold_the_poles_where_the_stretcher_is() {
        let s = super::super::skeleton();
        for end in 0..2 {
            for (name, t, height) in [
                (HOLD_CLIPS[end], 0.0, POLE_HELD),
                (HOLD_CLIPS[end], 1.2, POLE_HELD),
                (LIFT_STRETCHER_CLIPS[end], 0.65, POLE_DOWN),
                (LIFT_STRETCHER_CLIPS[end], LIFT_STRETCHER_SECS, POLE_HELD),
                (SET_DOWN_STRETCHER_CLIPS[end], 0.0, POLE_HELD),
                (SET_DOWN_STRETCHER_CLIPS[end], STRETCHER_DOWN_AT, POLE_DOWN),
            ] {
                let (m, on) = posed(&s, name, t);
                assert!(on > 0.99, "{name} at {t}: grip curve {on}");
                for (side, got) in fists(&s, &m).into_iter().enumerate() {
                    let want = grip(end, side, height).0;
                    assert!(
                        got.distance(want) < 0.04,
                        "{name} at {t}: fist {side} {got} vs pole {want}"
                    );
                }
            }
            // Free hands before the lift and after the set-down.
            for (name, t) in [
                (LIFT_STRETCHER_CLIPS[end], 0.0),
                (SET_DOWN_STRETCHER_CLIPS[end], SET_DOWN_STRETCHER_SECS),
            ] {
                assert!(posed(&s, name, t).1 < 0.01, "{name} at {t} still holding");
            }
        }
    }

    #[test]
    fn the_body_lies_flat_on_the_bed() {
        let s = super::super::skeleton();
        let (m, _) = posed(&s, ON_STRETCHER, 0.0);
        let at = |b: &str| m[s.bone(b)].t;
        for b in [
            "hips", "chest", "head", "foot_l", "foot_r", "hand_l", "hand_r",
        ] {
            let p = at(b);
            assert!(p.y < 0.3, "{b} {p} up off the bed");
            assert!(
                p.x.abs() < STRETCHER_GAP * 0.5 + 0.08,
                "{b} {p} off the side"
            );
            assert!(p.z.abs() < STRETCHER_LENGTH * 0.5, "{b} {p} off the end");
        }
        // Feet toward the front (-Z), head toward the back.
        assert!(at("foot_l").z < at("head").z - 1.0);
    }
}
