//! Hauling goods ([`crate::haul`]): a crate carried before the chest in both hands, a barrel
//! hugged with the arms round it, a sack on the right shoulder steadied by the right hand
//! (`carry_load` with one of `carry_crate`, `carry_sack`, `carry_barrel`), each over the
//! legs' walk; lifting a load off the ground or the pile ([`LIFT_LOAD_CLIPS`], trigger
//! `lift_load`) and setting it down again ([`SET_DOWN_LOAD_CLIPS`], trigger
//! `set_down_load`).
//!
//! The game raises [`CARRY_LOAD`] and the kind's parameter (0 or 1); the module eases its own
//! copies and says what is in hand ([`HOLDING_LOAD`], [`LOAD_KIND`]).

use super::market::{REST_L, REST_R, UPPER, Waypoint, at, lean, reach};
use super::town::{ALL, mirrored};
use super::water::layer;
use super::*;

/// Carrying a load, and which (the game's, 0 or 1).
pub const CARRY_LOAD: &str = "carry_load";
pub const CARRY_CRATE: &str = "carry_crate";
pub const CARRY_SACK: &str = "carry_sack";
pub const CARRY_BARREL: &str = "carry_barrel";
/// The kinds' parameters in [`Load`] order.
pub const CARRY_KINDS: [&str; 3] = [CARRY_CRATE, CARRY_SACK, CARRY_BARREL];

/// The eased carrying layers, in [`Load`] order (this module's, 0..1).
pub const CARRYING_LOADS: [&str; 3] = ["carrying_crate", "carrying_sack", "carrying_barrel"];
/// The load in the hands (this module's, 0 or 1), and which ([`Load`] as 0, 1, 2).
pub const HOLDING_LOAD: &str = "holding_load";
pub const LOAD_KIND: &str = "load_kind";

/// Goods carried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    Crate,
    Sack,
    Barrel,
}

impl Load {
    pub const ALL: [Load; 3] = [Load::Crate, Load::Sack, Load::Barrel];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Load {
        Load::ALL[i.min(2)]
    }
}

/// Overlays ([`crate::haul`] plays them on the game's triggers), in [`Load`] order.
pub const LIFT_LOAD_CLIPS: [&str; 3] = ["lift_crate", "lift_sack", "lift_barrel"];
pub const SET_DOWN_LOAD_CLIPS: [&str; 3] = ["set_down_crate", "set_down_sack", "set_down_barrel"];
pub const LIFT_LOAD_SECS: f32 = 1.6;
pub const SET_DOWN_LOAD_SECS: f32 = 1.3;
/// The load is in the hands from this far into lifting it, and out of them this far into
/// setting it down (s).
pub const LOAD_GRIPPED: f32 = 0.55;
pub const LOAD_RELEASED: f32 = 0.85;

/// The goods' sizes (m): a crate (across, high, deep), a sack (radius, length: lying across),
/// a barrel (radius, height).
pub const CRATE: Vec3 = Vec3::new(0.52, 0.5, 0.52);
pub const SACK: Vec2 = Vec2::new(0.17, 0.8);
pub const BARREL: Vec2 = Vec2::new(0.26, 0.68);
/// Where each rides when carried (character frame, its middle): the crate before the chest,
/// the barrel hugged, the sack across the right shoulder.
pub const CRATE_CARRIED: Vec3 = Vec3::new(0.0, 1.02, -0.36);
pub const BARREL_CARRIED: Vec3 = Vec3::new(0.0, 0.95, -0.36);
pub const SACK_CARRIED: Vec3 = Vec3::new(0.17, 1.6, 0.02);
/// How far ahead of the feet a load lies to be lifted (its middle, m).
pub const LOAD_AHEAD: f32 = 0.76;

const CARRY_CLIPS: [&str; 3] = ["carry_crate_held", "carry_sack_held", "carry_barrel_held"];

/// A hand placed by where its fist closes (the wrist back up the fingers).
fn fist(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    (t, p - f * 0.085, f, palm)
}

/// The right fist's grip on each load while carried (the left mirrored, but the sack's).
fn carried_r(load: Load, t: f32) -> Waypoint {
    match load {
        // At the crate's sides a little below its middle, fingers ahead along them.
        Load::Crate => fist(
            t,
            CRATE_CARRIED + Vec3::new(CRATE.x * 0.5 + 0.02, -0.05, 0.02),
            Vec3::new(0.0, -0.35, -0.94),
            Vec3::NEG_X,
        ),
        // Round the barrel's front, the palms on it.
        Load::Barrel => fist(
            t,
            Vec3::new(0.17, 1.0, -0.58),
            Vec3::new(-0.75, -0.1, -0.65),
            Vec3::new(-0.62, 0.0, 0.78),
        ),
        // Over the front of the sack on the shoulder, fingers back over it, palm down.
        Load::Sack => fist(
            t,
            SACK_CARRIED + Vec3::new(0.12, 0.08, -0.17),
            Vec3::new(0.0, -0.35, 0.94),
            Vec3::NEG_Y,
        ),
    }
}

fn carried_l(load: Load, t: f32) -> Waypoint {
    match load {
        Load::Sack => at(t, REST_L),
        _ => mirrored(&[carried_r(load, t)])[0],
    }
}

/// The trunk carrying each: leaned back against a load before the chest, a little bowed under
/// the sack.
fn carry_spine(load: Load) -> [f32; 4] {
    match load {
        Load::Crate => [4.0, 3.0, 0.0, -2.0],
        Load::Barrel => [6.0, 5.0, 0.0, -4.0],
        Load::Sack => [-3.0, -2.0, 2.0, 2.0],
    }
}

fn carry_elbows(load: Load) -> [Vec3; 2] {
    match load {
        Load::Crate => [Vec3::new(-0.5, -0.9, 0.4), Vec3::new(0.5, -0.9, 0.4)],
        Load::Barrel => [Vec3::new(-1.0, -0.4, 0.2), Vec3::new(1.0, -0.4, 0.2)],
        Load::Sack => [Vec3::new(-0.5, -1.0, 0.3), Vec3::new(0.5, -0.7, -0.4)],
    }
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    Load::ALL
        .into_iter()
        .flat_map(|l| [carry(s, l), lift(s, l), set_down(s, l)])
        .collect()
}

/// Carrying over the walk: the hands on the load where it rides, the trunk set against it.
fn carry(s: &Skeleton, load: Load) -> AnimationClip {
    let secs = 1.0;
    let sp = carry_spine(load);
    reach(
        s,
        CARRY_CLIPS[load.index()],
        secs,
        true,
        vec![lean(0.0, sp), lean(1.0, sp)],
        [
            Some(vec![carried_l(load, 0.0), carried_l(load, secs)]),
            Some(vec![carried_r(load, 0.0), carried_r(load, secs)]),
        ],
        carry_elbows(load),
        &UPPER,
    )
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("effort", 2, move |_| match load {
        Load::Sack => 0.35,
        _ => 0.45,
    })
}

/// Squatting to the ground, knees out, the back bent over the load; over a barrel, which
/// stands as high as the squatting chest, the back stays up and the head lifts over its top.
fn squat(at: f32, load: Load) -> Key {
    let (hips, pitch, spine) = match load {
        Load::Barrel => (Vec3::new(0.0, 0.58, -0.04), -30.0, [-8.0, -4.0, 14.0, 16.0]),
        _ => (Vec3::new(0.0, 0.52, 0.06), -56.0, [-16.0, -12.0, 8.0, 6.0]),
    };
    Key {
        at,
        hips,
        pitch,
        spine,
        leg: [[95.0, 14.0, 120.0, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.2, 0.08, 0.0)),
            Some(Vec3::new(0.2, 0.08, 0.0)),
        ],
        knee: [Vec3::new(-0.5, 0.0, -1.0), Vec3::new(0.5, 0.0, -1.0)],
        effort: 0.6,
        ..Key::STAND
    }
}

/// Half way up, the load coming up with the legs.
fn half_up(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.8, 0.08),
        pitch: -22.0,
        spine: [-6.0, -4.0, 4.0, 0.0],
        leg: [[40.0, 10.0, 50.0, 0.0]; 2],
        plant: squat(0.0, Load::Crate).plant,
        knee: squat(0.0, Load::Crate).knee,
        effort: 0.8,
        ..Key::STAND
    }
}

/// Stood up straight, the trunk set for the carry.
fn stood(at: f32, load: Load) -> Key {
    Key {
        at,
        spine: carry_spine(load),
        ..Key::STAND
    }
}

/// The right fist on the load lying on the ground ahead (the left mirrored): at the crate's
/// and the barrel's sides, at the sack's end.
fn on_ground_r(load: Load, t: f32) -> Waypoint {
    match load {
        Load::Crate => fist(
            t,
            Vec3::new(CRATE.x * 0.5 + 0.02, 0.2, -LOAD_AHEAD),
            Vec3::new(0.0, -0.6, -0.8),
            Vec3::NEG_X,
        ),
        Load::Barrel => fist(
            t,
            Vec3::new(BARREL.x + 0.02, 0.5, -LOAD_AHEAD + 0.06),
            Vec3::new(0.0, -0.6, -0.8),
            Vec3::NEG_X,
        ),
        Load::Sack => fist(
            t,
            Vec3::new(SACK.y * 0.5 - 0.12, 0.2, -LOAD_AHEAD),
            Vec3::new(-0.2, -0.9, -0.3),
            Vec3::NEG_X,
        ),
    }
}

/// Partway up with it (the right fist; the left mirrored).
fn rising_r(load: Load, t: f32) -> Waypoint {
    let g = on_ground_r(load, t);
    let up = match load {
        Load::Sack => Vec3::new(-0.12, 0.85, 0.2),
        _ => Vec3::new(0.0, 0.42, 0.08),
    };
    (t, g.1 + up, g.2, g.3)
}

/// Lifting a load: a squat to it, the hands on it (in hand at [`LOAD_GRIPPED`]), up with the
/// legs, into the carry: a sack swung up onto the right shoulder, the left hand pushing it
/// up and then let fall.
fn lift(s: &Skeleton, load: Load) -> AnimationClip {
    let secs = LIFT_LOAD_SECS;
    let k_at = |t: f32| t / secs;
    let mut right: Vec<Waypoint> = vec![
        at(0.0, REST_R),
        on_ground_r(load, 0.5),
        on_ground_r(load, 0.62),
        rising_r(load, 1.1),
    ];
    let mut left: Vec<Waypoint> = mirrored(&right);
    match load {
        Load::Sack => {
            let push = fist(
                1.38,
                SACK_CARRIED + Vec3::new(-0.12, -0.18, -0.16),
                Vec3::new(0.3, 0.5, -0.8),
                Vec3::X,
            );
            right.push(carried_r(load, 1.38));
            right.push(carried_r(load, secs));
            left.push(push);
            left.push(at(secs, REST_L));
        }
        _ => {
            right.push(carried_r(load, 1.45));
            right.push(carried_r(load, secs));
            left.push(carried_l(load, 1.45));
            left.push(carried_l(load, secs));
        }
    }
    reach(
        s,
        LIFT_LOAD_CLIPS[load.index()],
        secs,
        false,
        vec![
            Key {
                at: 0.0,
                ..Key::STAND
            },
            squat(k_at(0.5), load),
            squat(k_at(0.62), load),
            half_up(k_at(1.1)),
            stood(k_at(1.45), load),
            stood(1.0, load),
        ],
        [Some(left), Some(right)],
        carry_elbows(load),
        &ALL,
    )
    .with_event(k_at(LOAD_GRIPPED), "load_gripped", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("effort", 41, move |ph| {
        0.3 + 0.6 * bump(ph, k_at(0.85), 0.2)
    })
    .with_curve("grip", 41, move |ph| {
        smooth01((ph * secs - LOAD_GRIPPED + 0.12) / 0.12)
    })
}

/// Setting a load down: from the carry down into a squat, the load on the ground ahead (let
/// go at [`LOAD_RELEASED`]), and up: a sack brought down off the shoulder in both hands
/// first.
fn set_down(s: &Skeleton, load: Load) -> AnimationClip {
    let secs = SET_DOWN_LOAD_SECS;
    let k_at = |t: f32| t / secs;
    let mut right: Vec<Waypoint> = vec![carried_r(load, 0.0)];
    let mut left: Vec<Waypoint> = vec![carried_l(load, 0.0)];
    if load == Load::Sack {
        let off = fist(
            0.35,
            Vec3::new(0.22, 1.3, -0.3),
            Vec3::new(-0.2, -0.6, -0.75),
            Vec3::NEG_X,
        );
        right.push(off);
        left.extend(mirrored(&[off]));
    } else {
        right.push(rising_r(load, 0.4));
        left.extend(mirrored(&[rising_r(load, 0.4)]));
    }
    right.push(on_ground_r(load, 0.75));
    right.push(on_ground_r(load, LOAD_RELEASED));
    right.push(at(secs, REST_R));
    left.extend(mirrored(&[
        on_ground_r(load, 0.75),
        on_ground_r(load, LOAD_RELEASED),
    ]));
    left.push(at(secs, REST_L));
    reach(
        s,
        SET_DOWN_LOAD_CLIPS[load.index()],
        secs,
        false,
        vec![
            stood(0.0, load),
            half_up(k_at(0.4)),
            squat(k_at(0.75), load),
            squat(k_at(LOAD_RELEASED), load),
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [Some(left), Some(right)],
        carry_elbows(load),
        &ALL,
    )
    .with_event(k_at(LOAD_RELEASED), "load_set_down", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("effort", 41, move |ph| {
        0.6 - 0.4 * smooth01((ph - k_at(0.9)) / 0.2)
    })
    .with_curve("grip", 41, move |ph| {
        1.0 - smooth01((ph * secs - LOAD_RELEASED + 0.02) / 0.12)
    })
}

/// The carrying layers over `base`, each over the upper body.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let mut base = base;
    for l in Load::ALL {
        base = layer(
            base,
            CARRY_CLIPS[l.index()],
            &["spine"],
            CARRYING_LOADS[l.index()],
        );
    }
    base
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

    #[test]
    fn a_crate_is_held_before_the_chest_and_a_sack_up_on_the_shoulder() {
        let s = super::super::skeleton();
        let m = posed(&s, &clip(&s, CARRY_CLIPS[0]), 0.0);
        let (l, r) = (m[s.bone("hand_l")].t, m[s.bone("hand_r")].t);
        assert!(
            r.x - l.x > 0.45 && l.z < -0.1 && (0.8..1.15).contains(&r.y),
            "both hands either side of the crate: {l} {r}"
        );
        let m = posed(&s, &clip(&s, CARRY_CLIPS[1]), 0.0);
        let r = m[s.bone("hand_r")].t;
        let head = m[s.bone("head")].t;
        assert!(r.y > head.y - 0.2, "the right hand up on the sack: {r}");
    }

    #[test]
    fn lifting_squats_to_the_ground_and_ends_in_the_carry() {
        let s = super::super::skeleton();
        for l in Load::ALL {
            let lift = clip(&s, LIFT_LOAD_CLIPS[l.index()]);
            let low = posed(&s, &lift, 0.55);
            let r = low[s.bone("hand_r")].t;
            // The hand on the load where it lies: within a hand of its hold (a barrel's high
            // on its sides, the others' low).
            let hold = on_ground_r(l, 0.0).1;
            assert!(
                r.y < hold.y + 0.1 && r.z < -0.3,
                "{l:?}: down at the load: {r} (hold {hold})"
            );
            let end = posed(&s, &lift, LIFT_LOAD_SECS)[s.bone("hand_r")].t;
            let carry = posed(&s, &clip(&s, CARRY_CLIPS[l.index()]), 0.0)[s.bone("hand_r")].t;
            assert!(
                end.distance(carry) < 0.12,
                "{l:?}: into the carry: {end} {carry}"
            );
            let down = clip(&s, SET_DOWN_LOAD_CLIPS[l.index()]);
            let w = posed(&s, &down, LOAD_RELEASED)[s.bone("hand_r")].t;
            assert!(
                w.y < hold.y + 0.1,
                "{l:?}: set on the ground: {w} (hold {hold})"
            );
        }
    }
}
