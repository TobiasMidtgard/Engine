//! Tending hurts and gear ([`crate::tend`] plays it): splinting a leg, a healer's hands laid
//! over a patient, and a blade honed on a whetstone. Each is a trigger played over whatever
//! the body is doing.
//!
//! * `splint` ([`SPLINT_SECS`], the whole body): down on the sound knee with the hurt leg's
//!   foot planted ahead, both hands working a binding round the shin under the knee, two
//!   pulls tight, and up. Which leg is the game's `splint_side` param (−1 left, +1 right,
//!   read as the trigger comes). Events: `splint_set` at [`SPLINT_SET_AT`] (the sticks are on
//!   the leg: the game spawns [`crate::props::spawn_splint`] then) and `splint_tied` at
//!   [`SPLINT_TIED_AT`].
//! * `lay_hands` ([`LAY_HANDS_SECS`], upper body): both palms raised toward a patient standing
//!   [`PATIENT_AHEAD`] ahead, held over the chest with a slow small circling, the head bowed,
//!   a last press toward them (event `healed` at [`HEALED_AT`]) and the hands down.
//! * `whetstone` ([`WHETSTONE_SECS`], upper body): a blade held across in front in the left
//!   fist, the stone in the right drawn along its edge from the hilt to the point four times
//!   (event `whet_stroke` at each of [`WHET_STROKES`]), then the blade turned up to look along
//!   it, and down. The blade and the stone are drawn in the hands while it plays.
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::market::{REST_L, REST_R, UPPER, Waypoint, at, reach};
use super::town::ALL;
use super::*;

pub const SPLINT_CLIPS: [&str; 2] = ["splint_left_leg", "splint_right_leg"];
pub const SPLINT_SECS: f32 = 3.8;
pub const SPLINT_SET_AT: f32 = 0.8;
pub const SPLINT_TIED_AT: f32 = 2.75;
pub const LAY_HANDS_CLIP: &str = "lay_hands";
pub const LAY_HANDS_SECS: f32 = 2.4;
pub const HEALED_AT: f32 = 1.9;
/// How far ahead the patient stands, m.
pub const PATIENT_AHEAD: f32 = 0.8;
pub const WHETSTONE_CLIP: &str = "whetstone";
pub const WHETSTONE_SECS: f32 = 4.0;
/// When each stroke of the stone is halfway along the edge, s.
pub const WHET_STROKES: [f32; 4] = [0.72, 1.32, 1.92, 2.52];
/// The honed blade: from the left fist out along the thumb, its length (m) and where the
/// left fist holds its hilt; the stone's size.
pub const WHET_BLADE: f32 = 0.55;
pub const WHET_STONE: Vec3 = Vec3::new(0.035, 0.022, 0.13);

fn fist(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    let pm = (palm - f * palm.dot(f)).normalize();
    (t, p - f * 0.085, f, pm)
}

/// `v` with its part along `u` taken out, normalized.
fn across(v: Vec3, u: Vec3) -> Vec3 {
    (v - u * v.dot(u)).normalize()
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![splint(s, -1.0), splint(s, 1.0), lay_hands(s), whetstone(s)]
}

fn stand(at: f32) -> Key {
    Key { at, ..Key::STAND }
}

/// Down on the knee away from `side` (+1: the left knee down, the right foot planted ahead
/// with its shin upright), leaned over the raised knee by `over` (0..1).
fn kneel_for(at: f32, side: f32, over: f32) -> Key {
    let m = |v: Vec3| Vec3::new(v.x * side, v.y, v.z);
    let down = m(Vec3::new(-0.14, 0.08, 0.46));
    let up = m(Vec3::new(0.17, 0.09, -0.32));
    let (plant_l, plant_r) = if side > 0.0 { (down, up) } else { (up, down) };
    let low = [-10.0, 6.0, 110.0, -40.0];
    let raised = [80.0, 8.0, 90.0, 0.0];
    let (leg_l, leg_r) = if side > 0.0 {
        (low, raised)
    } else {
        (raised, low)
    };
    let knee_down = Vec3::new(0.0, -1.0, -0.3);
    let knee_up = m(Vec3::new(0.2, 0.3, -1.0));
    let (knee_l, knee_r) = if side > 0.0 {
        (knee_down, knee_up)
    } else {
        (knee_up, knee_down)
    };
    Key {
        at,
        hips: Vec3::new(0.03 * side * over, 0.5, 0.1),
        pitch: -16.0 - 22.0 * over,
        yaw: -10.0 * side * over,
        roll: -6.0 * side * over,
        spine: [
            -4.0 - 6.0 * over,
            -4.0 - 6.0 * over,
            -4.0,
            -10.0 - 12.0 * over,
        ],
        leg: [leg_l, leg_r],
        plant: [None, None, Some(plant_l), Some(plant_r)],
        knee: [knee_l, knee_r],
        effort: 0.3,
        ..Key::STAND
    }
}

/// Splinting the leg on `side` (+1 right): kneel, the hands working a binding round the
/// shin under the knee, the near one round its outer half and the other round its inner
/// half by turns, then the ends pulled tight twice, and up.
fn splint(s: &Skeleton, side: f32) -> AnimationClip {
    let secs = SPLINT_SECS;
    let k = |t: f32| t / secs;
    // The shin's middle under the knee, where the binding goes round.
    let c = Vec3::new(0.17 * side, 0.4, -0.35);
    let r = 0.08;
    // A hand on the shin at angle `a` round it (0 the outer side, 90° toward the body), palm
    // in, fingers down and on round.
    let on = |t: f32, a: f32, y: f32| -> Waypoint {
        let a = a.to_radians();
        let out = Vec3::new(a.cos() * side, 0.0, a.sin());
        let p = c + out * r + Vec3::Y * y;
        let tangent = Vec3::Y.cross(out);
        fist(t, p, Vec3::new(0.0, -0.9, 0.0) + tangent * 0.4, -out)
    };
    // The outer hand is the one on `side`; it takes the outer half, the other the inner.
    let mut outer = vec![];
    let mut inner = vec![];
    let t0 = 1.0;
    let turns: u32 = 6;
    for i in 0..=turns {
        let t = t0 + 0.24 * i as f32;
        let swing = if i.is_multiple_of(2) { 55.0 } else { -55.0 };
        let y = 0.03 - 0.012 * i as f32;
        outer.push(on(t, swing, y));
        inner.push(on(t, 180.0 + swing, y));
    }
    // Pulled tight: the ends drawn out to the sides and up, twice.
    let pull = |t: f32, hand: f32, far: f32| -> Waypoint {
        let out = Vec3::new(hand * side, 0.0, 0.0);
        fist(
            t,
            c + out * (r + far) + Vec3::Y * (0.02 + 0.5 * far),
            Vec3::new(0.0, -0.4, -0.9),
            -out,
        )
    };
    outer.extend([
        pull(2.5, 1.0, 0.06),
        pull(2.6, 1.0, 0.02),
        pull(SPLINT_TIED_AT, 1.0, 0.09),
    ]);
    inner.extend([
        pull(2.5, -1.0, 0.06),
        pull(2.6, -1.0, 0.02),
        pull(SPLINT_TIED_AT, -1.0, 0.09),
    ]);
    // Patted flat on the knee, then off it rising.
    let knee_top = c + Vec3::new(0.0, 0.14, 0.0);
    let pat = |t: f32, dx: f32| {
        fist(
            t,
            knee_top + Vec3::new(dx, 0.0, 0.0),
            Vec3::NEG_Z,
            Vec3::NEG_Y,
        )
    };
    outer.push(pat(3.0, 0.03 * side));
    inner.push(pat(3.0, -0.07 * side));
    let (rest_out, rest_in) = if side > 0.0 {
        (REST_R, REST_L)
    } else {
        (REST_L, REST_R)
    };
    outer.insert(0, at(0.0, rest_out));
    inner.insert(0, at(0.0, rest_in));
    outer.push(at(secs, rest_out));
    inner.push(at(secs, rest_in));
    let (left, right) = if side > 0.0 {
        (inner, outer)
    } else {
        (outer, inner)
    };
    reach(
        s,
        SPLINT_CLIPS[(side > 0.0) as usize],
        secs,
        false,
        vec![
            stand(0.0),
            kneel_for(k(0.8), side, 0.6),
            kneel_for(k(1.0), side, 1.0),
            kneel_for(k(2.4), side, 1.0),
            kneel_for(k(2.75), side, 0.8),
            kneel_for(k(3.05), side, 0.5),
            stand(1.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.8, -0.3, 0.3), Vec3::new(0.8, -0.3, 0.3)],
        &ALL,
    )
    .with_event(k(SPLINT_SET_AT), "splint_set", Some("hand_r"))
    .with_event(k(SPLINT_TIED_AT), "splint_tied", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, move |ph| {
        let t = ph * secs;
        if (0.9..2.8).contains(&t) { 0.7 } else { 0.2 }
    })
    .with_curve("effort", 2, move |ph| {
        let t = ph * secs;
        if (2.45..2.8).contains(&t) { 0.6 } else { 0.3 }
    })
}

/// The healer's hands: raised, the palms toward the patient's chest, held there circling a
/// little while the head bows, pressed toward them once, and down.
fn lay_hands(s: &Skeleton) -> AnimationClip {
    let secs = LAY_HANDS_SECS;
    let k = |t: f32| t / secs;
    let palms = |t: f32, d: Vec3| -> (Waypoint, Waypoint) {
        let palm = Vec3::new(0.0, -0.15, -1.0);
        let f = |x: f32| Vec3::new(-0.15 * x, 0.85, -0.45);
        let w = |x: f32| Vec3::new(0.13 * x, 1.24, -0.44) + d;
        // Wrists: the fingers run on up from them, so the palm's middle is above.
        (
            (
                t,
                w(-1.0),
                f(-1.0).normalize(),
                across(palm, f(-1.0).normalize()),
            ),
            (
                t,
                w(1.0),
                f(1.0).normalize(),
                across(palm, f(1.0).normalize()),
            ),
        )
    };
    let mut l = vec![at(0.0, REST_L)];
    let mut r = vec![at(0.0, REST_R)];
    let circle = |i: usize| {
        let a = i as f32 * std::f32::consts::FRAC_PI_2;
        Vec3::new(a.cos() * 0.015, a.sin() * 0.015, 0.0)
    };
    for (i, t) in [0.55, 0.8, 1.05, 1.3, 1.55].into_iter().enumerate() {
        let (a, b) = palms(t, circle(i));
        l.push(a);
        r.push(b);
    }
    let (a, b) = palms(HEALED_AT, Vec3::new(0.0, 0.0, -0.06));
    l.push(a);
    r.push(b);
    l.push(at(secs, REST_L));
    r.push(at(secs, REST_R));
    let bowed = |at: f32| Key {
        spine: [-2.0, -4.0, -8.0, -16.0],
        ..stand(at)
    };
    reach(
        s,
        LAY_HANDS_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            bowed(k(0.6)),
            bowed(k(1.6)),
            Key {
                spine: [-3.0, -5.0, -2.0, -4.0],
                ..stand(k(HEALED_AT))
            },
            stand(1.0),
        ],
        [Some(l), Some(r)],
        [Vec3::new(-0.6, -0.8, 0.1), Vec3::new(0.6, -0.8, 0.1)],
        &UPPER,
    )
    .with_event(k(HEALED_AT), "healed", Some("hand_r"))
    .with_curve("open", 2, move |ph| {
        let t = ph * secs;
        if (0.4..2.1).contains(&t) { 1.0 } else { 0.4 }
    })
}

/// Where the left fist holds the honed blade's hilt, and the blade's way from it.
const HILT: Vec3 = Vec3::new(-0.17, 1.02, -0.33);
const BLADE_DIR: Vec3 = Vec3::new(0.95, 0.1, -0.25);

/// The left fist on the hilt: the blade on out of the thumb side (the left thumb is palm ×
/// fingers), the edge up, the palm back toward the body.
fn hilt_held(t: f32, tilt: f32) -> Waypoint {
    let u = (BLADE_DIR.normalize() + Vec3::Y * tilt).normalize();
    let pl = across(Vec3::new(0.0, -0.3, 1.0), u);
    fist(t, HILT, u.cross(pl), pl)
}

/// Honing: the blade across in front in the left fist, the stone in the right drawn along
/// its upper edge from the hilt to the point four times, lifted back between, then the blade
/// turned up to look along the edge.
fn whetstone(s: &Skeleton) -> AnimationClip {
    let secs = WHETSTONE_SECS;
    let k = |t: f32| t / secs;
    let u = BLADE_DIR.normalize();
    // The right hand over the blade `along` m from the hilt, the stone under the palm on the
    // edge, the fingers across the blade.
    let stone = |t: f32, along: f32, lift: f32| {
        let p = HILT + u * along + Vec3::Y * (0.05 + lift);
        fist(t, p, Vec3::new(-0.2, -0.35, -0.9), Vec3::NEG_Y)
    };
    let mut r = vec![at(0.0, REST_R), stone(0.4, 0.12, 0.04)];
    for &c in &WHET_STROKES {
        r.push(stone(c - 0.27, 0.12, 0.0));
        r.push(stone(c + 0.18, 0.5, 0.0));
        r.push(stone(c + 0.3, 0.32, 0.05));
    }
    // The stone off the blade and down by the side while the edge is looked along.
    r.push(stone(2.95, 0.25, 0.12));
    r.push(at(3.4, REST_R));
    r.push(at(secs, REST_R));
    let l = vec![
        at(0.0, REST_L),
        hilt_held(0.35, 0.0),
        hilt_held(2.85, 0.0),
        hilt_held(3.15, 0.55),
        hilt_held(3.45, 0.6),
        at(secs, REST_L),
    ];
    let over = |at: f32| Key {
        spine: [-2.0, -3.0, -8.0, -16.0],
        ..stand(at)
    };
    let mut clip = reach(
        s,
        WHETSTONE_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            over(k(0.4)),
            over(k(2.85)),
            Key {
                spine: [-1.0, -1.0, -6.0, -4.0],
                ..stand(k(3.45))
            },
            stand(1.0),
        ],
        [Some(l), Some(r)],
        [Vec3::new(-0.6, -0.8, 0.2), Vec3::new(0.7, -0.6, 0.3)],
        &UPPER,
    );
    for &c in &WHET_STROKES {
        clip = clip.with_event(k(c), "whet_stroke", Some("hand_r"));
    }
    clip.with_curve("grip", 2, |_| 1.0)
        .with_curve("effort", 2, |_| 0.3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blade_leaves_the_left_thumb_toward_the_right_and_the_cues_run_in_order() {
        let w = hilt_held(0.0, 0.0);
        let thumb = w.3.cross(w.2);
        assert!(thumb.dot(BLADE_DIR.normalize()) > 0.99, "{thumb}");
        const { assert!(SPLINT_SET_AT < SPLINT_TIED_AT && SPLINT_TIED_AT < SPLINT_SECS) };
        const { assert!(HEALED_AT < LAY_HANDS_SECS) };
        assert!(WHET_STROKES.windows(2).all(|w| w[0] < w[1]));
        const { assert!(WHET_STROKES[3] + 0.3 < WHETSTONE_SECS) };
    }
}
