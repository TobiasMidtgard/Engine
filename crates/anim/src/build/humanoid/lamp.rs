//! The lamplighter ([`crate::lamp`]): the long pole carried upright in the right hand over the
//! walk (`lamp_pole`); at a lamp, the pole taken in both hands and raised to the lantern over
//! the head, its tip put in at the lantern's door and turned to light the wick ([`LIGHT_CLIP`],
//! trigger `light_lamp`) or held there to cap the flame ([`SNUFF_CLIP`], trigger
//! `snuff_lamp`), and brought down again; reaching up held (`light_lamp` up with no trigger
//! seen).
//!
//! The pole runs along the right fist's thumb out of its top, the left fist on it lower down
//! while both hold it ([`POLE_UP`] to the tip, [`POLE_BUTT`] to the foot).

use super::market::{REST_L, UPPER, Waypoint, at, lean, reach};
use super::water::layer;
use super::*;

/// The game's: the pole carried (0 or 1), and reaching up to a lamp with it (0 or 1, up for
/// the [`TEND_SECS`] at each lamp).
pub const LAMP_POLE: &str = "lamp_pole";
pub const LIGHT_LAMP: &str = "light_lamp";
/// The game's, if it says: a flame on the pole's tip (the dusk round, 0 or 1). Without it the
/// last trigger decides (lit after `light_lamp`, out after `snuff_lamp`).
pub const POLE_FLAME: &str = "pole_flame";

/// The eased layers (this module's, 0..1): the pole carried, reaching up held.
pub const CARRYING_POLE: &str = "carrying_pole";
pub const TENDING_LAMP: &str = "tending_lamp";
/// The pole in hand, and its flame (this module's, 0 or 1).
pub const HOLDING_POLE: &str = "holding_pole";
pub const POLE_LIT: &str = "pole_lit";

/// Overlays ([`crate::lamp`] plays them on the game's triggers), as long as the game stays at
/// each lamp; the lamp changes this far in (the tip in the lantern then).
pub const LIGHT_CLIP: &str = "light_lamp_reach";
pub const SNUFF_CLIP: &str = "snuff_lamp_reach";
pub const TEND_SECS: f32 = 3.4;
pub const LAMP_CHANGES: f32 = 2.1;

/// The lantern's middle in the lamplighter's frame (it stands facing the post), and the
/// pole's reach from the upper fist to its tip and down to its foot (m).
pub const LANTERN: Vec3 = Vec3::new(0.0, 2.75, -0.65);
pub const POLE_UP: f32 = 1.1;
pub const POLE_BUTT: f32 = 1.0;
/// The fists apart along the pole while both hold it (m).
const HANDS_APART: f32 = 0.5;

const CARRY_CLIP: &str = "pole_carried";
const HELD_CLIP: &str = "lamp_reached";
const RIGHT_ARM: [&str; 4] = ["clavicle_r", "upper_arm_r", "lower_arm_r", "hand_r"];

/// Where the tip goes in: the lantern's door, low on its near side, for lighting; a little
/// higher and further in to cap the flame.
fn tip_at(lighting: bool) -> Vec3 {
    if lighting {
        LANTERN + Vec3::new(0.0, -0.11, 0.09)
    } else {
        LANTERN + Vec3::new(0.0, -0.05, 0.07)
    }
}

/// The two fists on the pole (right upper, left lower) and the pole's line up to its tip at
/// `tip`, the pole leaning out from before the chest.
pub fn pole_grips(tip: Vec3) -> (Vec3, Vec3, Vec3) {
    let from = Vec3::new(0.06, 1.2, -0.32);
    let axis = (tip - from).normalize();
    let r = tip - axis * POLE_UP;
    (r, r - axis * HANDS_APART, axis)
}

/// A fist round the pole, thumb up along `axis`, the back of the hand out ahead; fingers
/// across (right fist to the left, left fist to the right) turned by `twist` (radians) about
/// the pole.
fn on_pole(t: f32, fist: Vec3, axis: Vec3, right: bool, twist: f32) -> Waypoint {
    let across = if right { Vec3::NEG_X } else { Vec3::X };
    let f = (across - axis * across.dot(axis)).normalize();
    let f = Quat::from_axis_angle(axis, twist) * f;
    let palm = if right { axis.cross(f) } else { f.cross(axis) };
    (t, fist - f * 0.085, f, palm)
}

/// The pole carried upright in the right fist before the hip, leaning a little forward.
const CARRIED_FIST: Vec3 = Vec3::new(0.22, 1.05, -0.26);
fn carried_axis() -> Vec3 {
    Vec3::new(0.0, 0.966, -0.259).normalize()
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        carried(s),
        held(s),
        tend(s, LIGHT_CLIP, true),
        tend(s, SNUFF_CLIP, false),
    ]
}

/// Over the walk: the pole in the right fist (only the right arm is keyed; the left swings).
fn carried(s: &Skeleton) -> AnimationClip {
    let a = carried_axis();
    reach(
        s,
        CARRY_CLIP,
        1.0,
        true,
        vec![lean(0.0, [0.0; 4]), lean(1.0, [0.0; 4])],
        [
            None,
            Some(vec![
                on_pole(0.0, CARRIED_FIST, a, true, 0.0),
                on_pole(1.0, CARRIED_FIST, a, true, 0.0),
            ]),
        ],
        ELBOWS,
        &RIGHT_ARM,
    )
    .with_curve("grip", 2, |_| 1.0)
}

const ELBOWS: [Vec3; 2] = [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.7, -0.6, 0.3)];
/// Looking up at the lantern.
const LOOKING_UP: [f32; 4] = [3.0, 4.0, 14.0, 20.0];

/// Reaching up held: the tip at the lantern, swaying a little.
fn held(s: &Skeleton) -> AnimationClip {
    let secs = 2.4;
    let (r, l, a) = pole_grips(tip_at(true));
    let sway = Vec3::new(0.015, 0.0, 0.01);
    reach(
        s,
        HELD_CLIP,
        secs,
        true,
        vec![
            lean(0.0, LOOKING_UP),
            lean(0.5, LOOKING_UP),
            lean(1.0, LOOKING_UP),
        ],
        [
            Some(vec![
                on_pole(0.0, l, a, false, 0.0),
                on_pole(secs * 0.5, l + sway, a, false, 0.0),
                on_pole(secs, l, a, false, 0.0),
            ]),
            Some(vec![
                on_pole(0.0, r, a, true, 0.0),
                on_pole(secs * 0.5, r + sway, a, true, 0.0),
                on_pole(secs, r, a, true, 0.0),
            ]),
        ],
        ELBOWS,
        &UPPER,
    )
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("effort", 2, |_| 0.35)
}

/// At a lamp: the left hand to the pole, both raise it till its tip is under the lantern's
/// door, put it in (at [`LAMP_CHANGES`] the wick is lit with a turn of the pole, or the flame
/// capped and held), draw it out and bring it down into the carry.
fn tend(s: &Skeleton, name: &'static str, lighting: bool) -> AnimationClip {
    let secs = TEND_SECS;
    let k = |t: f32| t / secs;
    let ca = carried_axis();
    let low_l = CARRIED_FIST - ca * 0.3;
    let tip = tip_at(lighting);
    let (r_in, l_in, a_in) = pole_grips(tip);
    let (r_short, l_short, a_short) = pole_grips(tip + Vec3::new(0.0, -0.2, 0.06));
    // Turning the wick to the flame, or pressing the cap on.
    let (t1, t2, nudge) = if lighting {
        (0.45, -0.4, Vec3::ZERO)
    } else {
        (0.0, 0.0, a_in * 0.025)
    };
    let right = vec![
        on_pole(0.0, CARRIED_FIST, ca, true, 0.0),
        on_pole(0.45, CARRIED_FIST, ca, true, 0.0),
        on_pole(1.25, r_short, a_short, true, 0.0),
        on_pole(1.6, r_in, a_in, true, 0.0),
        on_pole(1.85, r_in + nudge, a_in, true, t1),
        on_pole(LAMP_CHANGES, r_in + nudge, a_in, true, t2),
        on_pole(2.25, r_in, a_in, true, 0.0),
        on_pole(2.5, r_short, a_short, true, 0.0),
        on_pole(3.05, CARRIED_FIST, ca, true, 0.0),
        on_pole(secs, CARRIED_FIST, ca, true, 0.0),
    ];
    let left = vec![
        at(0.0, REST_L),
        on_pole(0.45, low_l, ca, false, 0.0),
        on_pole(1.25, l_short, a_short, false, 0.0),
        on_pole(1.6, l_in, a_in, false, 0.0),
        on_pole(1.85, l_in + nudge, a_in, false, t1),
        on_pole(LAMP_CHANGES, l_in + nudge, a_in, false, t2),
        on_pole(2.25, l_in, a_in, false, 0.0),
        on_pole(2.5, l_short, a_short, false, 0.0),
        on_pole(3.05, low_l, ca, false, 0.0),
        at(secs, REST_L),
    ];
    reach(
        s,
        name,
        secs,
        false,
        vec![
            lean(0.0, [0.0; 4]),
            lean(k(0.45), [0.0, 0.0, 4.0, 6.0]),
            lean(k(1.25), LOOKING_UP),
            lean(k(2.5), LOOKING_UP),
            lean(k(3.05), [0.0, 0.0, 2.0, 2.0]),
            lean(1.0, [0.0; 4]),
        ],
        [Some(left), Some(right)],
        ELBOWS,
        &UPPER,
    )
    .with_event(
        k(LAMP_CHANGES),
        if lighting { "lamp_lit" } else { "lamp_snuffed" },
        Some("hand_r"),
    )
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("effort", 41, move |ph| {
        let t = ph * secs;
        0.2 + 0.25 * smooth01((t - 0.8) / 0.4) * (1.0 - smooth01((t - 2.5) / 0.4))
    })
}

fn smooth01(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The pole carried over the right arm, and reaching up held over the upper body.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let base = layer(base, CARRY_CLIP, &["clavicle_r"], CARRYING_POLE);
    layer(base, HELD_CLIP, &["spine"], TENDING_LAMP)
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

    fn clip(s: &Skeleton, name: &str) -> AnimationClip {
        clips(s).into_iter().find(|c| c.name == name).unwrap()
    }

    /// The fist (not the wrist) of a hand.
    fn fist(pose: &[Xf], s: &Skeleton, bone: &str) -> Vec3 {
        let h = pose[s.bone(bone)];
        h.t + h.r * Vec3::new(0.0, -0.085, 0.0)
    }

    #[test]
    fn the_pole_reaches_the_lantern_when_the_lamp_changes() {
        let s = super::super::skeleton();
        for (name, lighting) in [(LIGHT_CLIP, true), (SNUFF_CLIP, false)] {
            let pose = posed(&s, &clip(&s, name), LAMP_CHANGES);
            let r = fist(&pose, &s, "hand_r");
            let l = fist(&pose, &s, "hand_l");
            // The pole's line through both fists reaches the lantern's door.
            let axis = (r - l).normalize();
            let tip = r + axis * POLE_UP;
            let want = tip_at(lighting);
            assert!(
                tip.distance(want) < 0.12,
                "{name}: tip {tip} wants {want} (fists {r} {l})"
            );
            // Both hands are on it.
            assert!(
                (r.distance(l) - HANDS_APART).abs() < 0.08,
                "{name}: {r} {l}"
            );
        }
    }

    #[test]
    fn the_tend_ends_in_the_carry() {
        let s = super::super::skeleton();
        let end = fist(&posed(&s, &clip(&s, LIGHT_CLIP), TEND_SECS), &s, "hand_r");
        let carry = fist(&posed(&s, &clip(&s, CARRY_CLIP), 0.0), &s, "hand_r");
        assert!(end.distance(carry) < 0.06, "{end} {carry}");
        assert!(carry.distance(CARRIED_FIST) < 0.08, "{carry}");
    }
}
