//! Crafts out of doors ([`crate::crafts`] plays them): the tanner scraping a hide over the
//! fleshing beam, the net maker knotting a net hung on poles, the potter throwing at the wheel
//! and the spinner with distaff and spindle (both seated), the boatwright planing a hull on
//! trestles, the joiner sawing a plank, the ropemaker paying out yarn walking backward from
//! the wheel; setting the work out, putting a finished piece by, and packing it in.
//!
//! * The game's params (0 or 1, one at a time) each ease a layer over whatever the body does
//!   (the bent crafts from the hips, standing; the rest from the spine up, seated with `sit`
//!   or walking backward):
//!   `scrape`, `mend`, `throw_pot`, `spin`, `plane`, `saw`, `twist_rope` ([`CRAFT_LAYERS`]).
//!   The cooper's `hammer` is the smith's ([`super::chores`]: the cask's rim is at its anvil
//!   face).
//! * Triggers: `set_out` (bend and set the work down ahead, [`SET_OUT_SECS`]), `pack_in` (pick
//!   it up again), `set_aside` / `set_aside_left` (lift a finished piece from ahead and set it
//!   down by the wall behind to the right or left, [`SET_ASIDE_SECS`], event `set_down` at
//!   [`SET_DOWN_AT`]).
//! * Where the work is (character frame, a 1.8 m body; the game scales by height / 1.8):
//!   [`HIDE_AT`] over the fleshing beam, [`NET_AT`] on the poles, [`POT_AT`] on the wheel ahead
//!   of the seated potter's spot, [`HULL_AT`] the hull's near edge, [`PLANK_AT`] the plank's
//!   near edge where it is sawn, [`YARN_AT`] where the ropemaker holds the yarn.
//!
//! The tools in hand are this crate's ([`crate::tools`]): the flesher across both fists, the
//! netting needle, the spindle, the plane, the saw. The rest (beam and hide, net, wheel and
//! pot, distaff, hull, plank, wheel and yarn) are the game's.

use super::market::{REST_L, REST_R, UPPER, Waypoint, at, lean, reach};
use super::town::ALL;
use super::water::layer;
use super::*;

/// The game's params (0 or 1).
pub const SCRAPE: &str = "scrape";
pub const MEND: &str = "mend";
pub const THROW_POT: &str = "throw_pot";
pub const SPIN: &str = "spin";
pub const PLANE: &str = "plane";
pub const SAW: &str = "saw";
pub const TWIST_ROPE: &str = "twist_rope";
/// (game param, eased layer weight, looping clip), in that order.
pub const CRAFT_LAYERS: [(&str, &str, &str); 7] = [
    (SCRAPE, "scraping", "scrape_hide"),
    (MEND, "mending", "mend_net"),
    (THROW_POT, "throwing_pot", "throw_pot_wheel"),
    (SPIN, "spinning", "spin_spindle"),
    (PLANE, "planing", "plane_hull"),
    (SAW, "sawing", "saw_plank"),
    (TWIST_ROPE, "twisting_rope", "twist_rope_walk"),
];
/// One stroke or loop of each (s).
pub const SCRAPE_SECS: f32 = 2.0;
pub const MEND_SECS: f32 = 2.4;
pub const THROW_SECS: f32 = 3.2;
pub const SPIN_SECS: f32 = 1.8;
pub const PLANE_SECS: f32 = 1.8;
pub const SAW_SECS: f32 = 0.9;
pub const TWIST_SECS: f32 = 1.2;
/// The overlays the triggers play.
pub const SET_OUT_CLIP: &str = "set_out_work";
pub const PACK_IN_CLIP: &str = "pack_in_work";
pub const SET_OUT_SECS: f32 = 2.2;
pub const SET_ASIDE_CLIPS: [&str; 2] = ["set_aside_right", "set_aside_left"];
pub const SET_ASIDE_SECS: f32 = 3.0;
pub const SET_DOWN_AT: f32 = 1.9;

/// The hide's top over the beam where the flesher works, its near and far end of a stroke.
pub const HIDE_AT: [Vec3; 2] = [Vec3::new(0.0, 0.92, -0.44), Vec3::new(0.0, 0.84, -0.72)];
/// The net's middle where the hands work, on the poles ahead.
pub const NET_AT: Vec3 = Vec3::new(0.0, 1.22, -0.68);
/// The pot's middle on the wheel just ahead of the seated potter's spot, between the knees
/// (the stool's middle is [`super::SEAT_BACK`] behind the spot), and its height; the wheel's
/// head is under the pot at knee height (`POT_AT.y - POT_TALL / 2`), radius under 0.2.
pub const POT_AT: Vec3 = Vec3::new(0.0, 0.6, -0.2);
pub const POT_TALL: f32 = 0.2;
/// Where the plane's sole runs along the top of the hull's near side, from right to left of
/// the body.
pub const HULL_AT: [Vec3; 2] = [Vec3::new(0.22, 0.88, -0.46), Vec3::new(-0.34, 0.88, -0.5)];
/// The plank's near edge where the saw cuts it (its top).
pub const PLANK_AT: Vec3 = Vec3::new(0.16, 0.66, -0.6);
/// Where the seated spinner's left hand draws the fibre from the distaff (its top just above,
/// on the left).
pub const DISTAFF_AT: Vec3 = Vec3::new(-0.2, 1.0, 0.08);
/// Where the ropemaker holds the yarn, toward the wheel ahead.
pub const YARN_AT: Vec3 = Vec3::new(0.0, 1.0, -0.36);
/// The flesher's blade between the fists (m), the saw's blade from the fist, the plane's sole.
pub const FLESHER_WIDTH: f32 = 0.42;
pub const SAW_LENGTH: f32 = 0.55;
pub const PLANE_LENGTH: f32 = 0.36;

/// A fist at `p` (the middle of the grip), its fingers along `fingers`, the palm toward `palm`.
fn fist(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    let pm = (palm - f * palm.dot(f)).normalize();
    (t, p - f * 0.085, f, pm)
}

fn mirror(v: Vec3) -> Vec3 {
    Vec3::new(-v.x, v.y, v.z)
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        scrape(s),
        mend(s),
        throw_pot(s),
        spin(s),
        plane(s),
        saw(s),
        twist(s),
        set_out(s, false),
        set_out(s, true),
        set_aside(s, false),
        set_aside(s, true),
    ]
}

/// Bent over the work from the hips, the seat back over the heels and the knees a little
/// soft, the feet planted where they stand: the bent crafts' layers start at the hips so their
/// hands reach work at waist height ahead.
fn bend(at: f32, pitch: f32, spine: [f32; 4]) -> Key {
    let back = 0.06 * (-pitch / 30.0);
    Key {
        at,
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.04 * (-pitch / 30.0), back),
        pitch,
        spine,
        leg: [[18.0, 6.0, 22.0, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.13, 0.08, 0.02)),
            Some(Vec3::new(0.13, 0.08, 0.02)),
        ],
        knee: [Vec3::new(-0.1, 0.0, -1.0), Vec3::new(0.1, 0.0, -1.0)],
        ..Key::STAND
    }
}

/// The flesher's two handles in the fists, palms down, pushed down the hide over the beam
/// and drawn back up, bending over it with the push.
fn scrape(s: &Skeleton) -> AnimationClip {
    let secs = SCRAPE_SECS;
    let k = |t: f32| t / secs;
    let half = FLESHER_WIDTH * 0.5;
    let on = |t: f32, c: Vec3| -> (Waypoint, Waypoint) {
        // Fingers forward and down, round the handle; thumbs toward each other.
        let f = Vec3::new(0.0, -0.55, -0.83);
        (
            fist(t, c + Vec3::new(-half, 0.06, 0.0), mirror(f), Vec3::NEG_Y),
            fist(t, c + Vec3::new(half, 0.06, 0.0), f, Vec3::NEG_Y),
        )
    };
    let path = [
        (0.0, HIDE_AT[0]),
        (0.95, HIDE_AT[1]),
        (1.25, HIDE_AT[1] + Vec3::new(0.0, 0.07, 0.04)),
        (secs, HIDE_AT[0]),
    ];
    let (l, r): (Vec<_>, Vec<_>) = path.iter().map(|&(t, c)| on(t, c)).unzip();
    reach(
        s,
        CRAFT_LAYERS[0].2,
        secs,
        true,
        vec![
            bend(0.0, -16.0, [-10.0, -6.0, 0.0, -8.0]),
            bend(k(0.95), -28.0, [-16.0, -8.0, 0.0, -12.0]),
            bend(k(1.25), -26.0, [-14.0, -8.0, 0.0, -10.0]),
            bend(1.0, -16.0, [-10.0, -6.0, 0.0, -8.0]),
        ],
        [Some(l), Some(r)],
        [Vec3::new(-0.8, -0.5, 0.3), Vec3::new(0.8, -0.5, 0.3)],
        &ALL,
    )
    .with_curve("effort", 21, |ph| {
        let t = ph * SCRAPE_SECS;
        if t < 0.95 { 0.6 } else { 0.1 }
    })
}

/// The left hand holding the mesh open, the right passing the netting needle through and
/// round in two knots, the head down to the work.
fn mend(s: &Skeleton) -> AnimationClip {
    let secs = MEND_SECS;
    let hold = NET_AT + Vec3::new(-0.12, 0.0, 0.04);
    let left = vec![
        fist(0.0, hold, Vec3::new(0.2, 0.3, -0.93), Vec3::X),
        fist(
            1.2,
            hold + Vec3::new(0.0, 0.02, 0.0),
            Vec3::new(0.2, 0.3, -0.93),
            Vec3::X,
        ),
        fist(secs, hold, Vec3::new(0.2, 0.3, -0.93), Vec3::X),
    ];
    let knot = |t0: f32| {
        let c = NET_AT + Vec3::new(0.06, 0.0, 0.06);
        let f = Vec3::new(-0.6, 0.1, -0.8);
        [
            fist(t0, c, f, Vec3::new(-0.3, -1.0, 0.0)),
            fist(
                t0 + 0.35,
                c + Vec3::new(0.0, 0.0, -0.06),
                f,
                Vec3::new(-0.3, -1.0, 0.0),
            ),
            fist(
                t0 + 0.6,
                c + Vec3::new(0.08, 0.1, -0.02),
                Vec3::new(0.2, 0.4, -0.9),
                Vec3::NEG_X,
            ),
            fist(
                t0 + 0.9,
                c + Vec3::new(0.05, -0.1, 0.0),
                Vec3::new(0.0, -0.4, -0.9),
                Vec3::NEG_X,
            ),
        ]
    };
    let mut right: Vec<Waypoint> = knot(0.0).into();
    right.extend(knot(1.2));
    right.push(right[0]);
    right.last_mut().unwrap().0 = secs;
    reach(
        s,
        CRAFT_LAYERS[1].2,
        secs,
        true,
        vec![
            lean(0.0, [-2.0, -2.0, -2.0, -10.0]),
            lean(0.5, [-2.0, -2.0, -2.0, -12.0]),
            lean(1.0, [-2.0, -2.0, -2.0, -10.0]),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.7, 0.2), Vec3::new(0.7, -0.7, 0.2)],
        &UPPER,
    )
}

/// Seated at the wheel, leant over it, both hands cupped round the pot drawing its wall up
/// and easing back down.
fn throw_pot(s: &Skeleton) -> AnimationClip {
    let secs = THROW_SECS;
    let k = |t: f32| t / secs;
    let cup = |t: f32, up: f32, squeeze: f32| -> (Waypoint, Waypoint) {
        let c = POT_AT + Vec3::new(0.0, (up - 0.5) * POT_TALL, 0.0);
        let x = 0.1 - 0.025 * squeeze;
        let f = Vec3::new(0.25, -0.55, -0.8);
        (
            fist(t, c + Vec3::new(-x, 0.0, 0.01), mirror(f), Vec3::X),
            fist(t, c + Vec3::new(x, 0.0, 0.01), f, Vec3::NEG_X),
        )
    };
    let path = [
        (0.0, 0.1, 0.0),
        (0.6, 0.15, 1.0),
        (1.8, 0.95, 1.0),
        (2.2, 0.9, 0.2),
        (secs, 0.1, 0.0),
    ];
    let (l, r): (Vec<_>, Vec<_>) = path.iter().map(|&(t, u, q)| cup(t, u, q)).unzip();
    let bent = |at: f32, more: f32| seat(at, [-20.0 - more, -14.0, -2.0, -12.0 - more]);
    reach(
        s,
        CRAFT_LAYERS[2].2,
        secs,
        true,
        vec![
            bent(0.0, 4.0),
            bent(k(0.6), 4.0),
            bent(k(1.8), 0.0),
            bent(1.0, 4.0),
        ],
        [Some(l), Some(r)],
        [Vec3::new(-0.8, -0.6, 0.0), Vec3::new(0.8, -0.6, 0.0)],
        &UPPER,
    )
}

/// A seated key: the hips on the stool, so the hands' goals (where the seated work is) come
/// out right when the layer's spine and arms go over the sitting body.
fn seat(at: f32, spine: [f32; 4]) -> Key {
    Key {
        hips: Vec3::new(0.0, SEAT_HEIGHT + 0.075, SEAT_BACK),
        ..lean(at, spine)
    }
}

/// Seated, the left hand up by the distaff drawing the fibre out, the right giving the
/// spindle a twirl below and then pinching the new yarn up to the left.
fn spin(s: &Skeleton) -> AnimationClip {
    let secs = SPIN_SECS;
    let fibre = DISTAFF_AT;
    let left = vec![
        fist(0.0, fibre, Vec3::new(0.3, 0.6, -0.75), Vec3::X),
        fist(
            0.9,
            fibre + Vec3::new(0.02, -0.06, -0.02),
            Vec3::new(0.3, 0.6, -0.75),
            Vec3::X,
        ),
        fist(secs, fibre, Vec3::new(0.3, 0.6, -0.75), Vec3::X),
    ];
    let twirl = Vec3::new(0.24, 0.66, 0.04);
    let pinch = Vec3::new(-0.04, 0.86, 0.08);
    let right = vec![
        fist(0.0, twirl, Vec3::new(-0.3, -0.2, -0.93), Vec3::Y),
        fist(
            0.3,
            twirl + Vec3::new(-0.05, 0.0, -0.03),
            Vec3::new(-0.6, 0.1, -0.8),
            Vec3::Z,
        ),
        fist(
            0.55,
            twirl + Vec3::new(-0.02, 0.02, 0.0),
            Vec3::new(-0.3, -0.2, -0.93),
            Vec3::Y,
        ),
        fist(1.05, pinch, Vec3::new(-0.4, 0.5, -0.75), Vec3::NEG_X),
        fist(
            1.35,
            pinch + Vec3::new(0.0, 0.04, 0.0),
            Vec3::new(-0.4, 0.5, -0.75),
            Vec3::NEG_X,
        ),
        fist(secs, twirl, Vec3::new(-0.3, -0.2, -0.93), Vec3::Y),
    ];
    reach(
        s,
        CRAFT_LAYERS[3].2,
        secs,
        true,
        vec![
            seat(0.0, [-4.0, -4.0, 0.0, -10.0]),
            seat(0.5, [-4.0, -4.0, 0.0, -6.0]),
            seat(1.0, [-4.0, -4.0, 0.0, -10.0]),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.7, -0.6, 0.3)],
        &UPPER,
    )
}

/// The plane in both hands on the hull's near edge: pushed along it to the left with the
/// shoulders behind it, lifted and brought back.
fn plane(s: &Skeleton) -> AnimationClip {
    let secs = PLANE_SECS;
    let k = |t: f32| t / secs;
    // The right hand on the tote at the plane's heel, the left on the toe; the push is
    // along the hull (to the body's left).
    let on = |t: f32, heel: Vec3, lift: f32| -> (Waypoint, Waypoint) {
        let dir = (HULL_AT[1] - HULL_AT[0]).normalize();
        let heel = heel + Vec3::Y * lift;
        let toe = heel + dir * (PLANE_LENGTH * 0.75) + Vec3::Y * 0.02;
        (
            fist(
                t,
                toe + Vec3::Y * 0.09,
                dir + Vec3::new(0.0, -0.8, 0.0),
                Vec3::NEG_Y,
            ),
            fist(
                t,
                heel + Vec3::Y * 0.12,
                dir + Vec3::new(0.0, -0.3, 0.0),
                Vec3::NEG_Y,
            ),
        )
    };
    let path = [
        (0.0, HULL_AT[0], 0.0),
        (0.85, HULL_AT[1] + Vec3::new(0.2, 0.0, 0.02), 0.0),
        (1.05, HULL_AT[1] + Vec3::new(0.2, 0.0, 0.02), 0.06),
        (1.6, HULL_AT[0], 0.05),
        (secs, HULL_AT[0], 0.0),
    ];
    let (l, r): (Vec<_>, Vec<_>) = path.iter().map(|&(t, h, u)| on(t, h, u)).unzip();
    // Bent from the hips, a little turned toward the push.
    let push = |at: f32, bow: f32| Key {
        yaw: 8.0 * (bow - 16.0) / 8.0,
        ..bend(at, -bow, [-bow * 0.5, -bow * 0.3, 0.0, -10.0])
    };
    reach(
        s,
        CRAFT_LAYERS[4].2,
        secs,
        true,
        vec![
            push(0.0, 16.0),
            push(k(0.85), 24.0),
            push(k(1.05), 20.0),
            push(1.0, 16.0),
        ],
        [Some(l), Some(r)],
        [Vec3::new(-0.6, -0.7, 0.4), Vec3::new(0.8, -0.6, 0.3)],
        &ALL,
    )
}

/// The saw in the right fist cutting down through the plank's edge, the left hand holding
/// the plank down beside the cut; long strokes, bent over it.
fn saw(s: &Skeleton) -> AnimationClip {
    let secs = SAW_SECS;
    let k = |t: f32| t / secs;
    // Thumb along the blade (forward and down through the cut), the palm to the left.
    let blade = Vec3::new(0.0, -0.6, -0.8);
    let fingers = Vec3::new(0.0, -0.8, 0.6);
    let back = PLANK_AT + Vec3::new(0.02, 0.3, 0.3);
    let thrust = PLANK_AT + Vec3::new(0.02, 0.14, 0.06);
    let _ = blade;
    let right = vec![
        fist(0.0, back, fingers, Vec3::NEG_X),
        fist(0.42, thrust, fingers, Vec3::NEG_X),
        fist(secs, back, fingers, Vec3::NEG_X),
    ];
    let hold = PLANK_AT + Vec3::new(-0.36, 0.05, 0.0);
    let left = vec![
        fist(0.0, hold, Vec3::new(0.3, -0.6, -0.75), Vec3::NEG_Y),
        fist(secs, hold, Vec3::new(0.3, -0.6, -0.75), Vec3::NEG_Y),
    ];
    reach(
        s,
        CRAFT_LAYERS[5].2,
        secs,
        true,
        vec![
            bend(0.0, -24.0, [-12.0, -8.0, 0.0, -10.0]),
            bend(k(0.42), -30.0, [-16.0, -10.0, 0.0, -12.0]),
            bend(1.0, -24.0, [-12.0, -8.0, 0.0, -10.0]),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.9, -0.5, 0.2)],
        &ALL,
    )
    .with_event(k(0.42), "saw_stroke", Some("hand_r"))
}

/// Walking backward from the wheel, the yarn held out toward it in both hands at the waist,
/// fed through them hand over hand.
fn twist(s: &Skeleton) -> AnimationClip {
    let secs = TWIST_SECS;
    let f = Vec3::new(0.0, -0.3, -0.95);
    let lead = |t: f32, d: f32| fist(t, YARN_AT + Vec3::new(-0.02, 0.0, d), mirror(f), Vec3::X);
    let follow = |t: f32, d: f32| {
        fist(
            t,
            YARN_AT + Vec3::new(0.05, -0.03, 0.16 + d),
            f,
            Vec3::NEG_X,
        )
    };
    reach(
        s,
        CRAFT_LAYERS[6].2,
        secs,
        true,
        vec![
            lean(0.0, [-2.0, -2.0, 0.0, -4.0]),
            lean(1.0, [-2.0, -2.0, 0.0, -4.0]),
        ],
        [
            Some(vec![lead(0.0, 0.0), lead(0.6, -0.05), lead(secs, 0.0)]),
            Some(vec![
                follow(0.0, -0.05),
                follow(0.6, 0.0),
                follow(secs, -0.05),
            ]),
        ],
        [Vec3::new(-0.6, -0.8, 0.2), Vec3::new(0.6, -0.8, 0.2)],
        &UPPER,
    )
}

/// Both hands under a load before the chest, palms up (or set down on the ground ahead).
fn load_at(t: f32, c: Vec3) -> (Waypoint, Waypoint) {
    let f = Vec3::new(0.2, 0.1, -0.97);
    (
        fist(
            t,
            c + Vec3::new(-0.17, 0.0, 0.0),
            mirror(f),
            Vec3::new(0.6, 0.8, 0.0),
        ),
        fist(
            t,
            c + Vec3::new(0.17, 0.0, 0.0),
            f,
            Vec3::new(-0.6, 0.8, 0.0),
        ),
    )
}

/// The work set down on the ground ahead from before the chest (`pack`: picked up again).
fn set_out(s: &Skeleton, pack: bool) -> AnimationClip {
    let secs = SET_OUT_SECS;
    let k = |t: f32| t / secs;
    let carried = Vec3::new(0.0, 1.0, -0.3);
    let down = Vec3::new(0.0, 0.32, -0.5);
    let (from, to) = if pack {
        (None, Some(carried))
    } else {
        (Some(carried), None)
    };
    let mut l = Vec::new();
    let mut r = Vec::new();
    let mut push = |t: f32, c: Option<Vec3>| {
        let (a, b) = match c {
            Some(c) => load_at(t, c),
            None => (at(t, REST_L), at(t, REST_R)),
        };
        l.push(a);
        r.push(b);
    };
    push(0.0, from);
    push(0.85, Some(down));
    push(1.25, Some(down));
    push(secs, to);
    let squat = |at: f32, d: f32| Key {
        at,
        hips: Key::STAND.hips + Vec3::new(0.0, -0.3 * d, 0.06 * d),
        pitch: -20.0 * d,
        spine: [-22.0 * d, -10.0 * d, 0.0, -6.0 * d],
        knee: [Vec3::new(-0.3, 0.0, -1.0), Vec3::new(0.3, 0.0, -1.0)],
        ..Key::STAND
    };
    reach(
        s,
        if pack { PACK_IN_CLIP } else { SET_OUT_CLIP },
        secs,
        false,
        vec![
            squat(0.0, 0.0),
            squat(k(0.85), 1.0),
            squat(k(1.25), 1.0),
            squat(1.0, 0.0),
        ],
        [Some(l), Some(r)],
        [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.7, -0.6, 0.3)],
        &ALL,
    )
    .with_curve("effort", 23, |ph| {
        let t = ph * SET_OUT_SECS;
        (1.0 - ((t - 1.05) / 0.5).powi(2)).max(0.0)
    })
}

/// A finished piece lifted from the work ahead, carried round with a step to the wall behind
/// on the right (`left`: the left) and set down there.
fn set_aside(s: &Skeleton, left: bool) -> AnimationClip {
    let secs = SET_ASIDE_SECS;
    let k = |t: f32| t / secs;
    let side = if left { -1.0 } else { 1.0 };
    let pick = Vec3::new(0.0, 0.5, -0.5);
    let carried = Vec3::new(0.0, 1.0, -0.3);
    // Behind and out to the side, low, the body turned to it.
    let down = Vec3::new(0.62 * side, 0.36, 0.12);
    let mut l = Vec::new();
    let mut r = Vec::new();
    let mut push = |t: f32, c: Option<Vec3>| {
        let (a, b) = match c {
            Some(c) => load_at(t, c),
            None => (at(t, REST_L), at(t, REST_R)),
        };
        l.push(a);
        r.push(b);
    };
    push(0.0, None);
    push(0.6, Some(pick));
    push(0.85, Some(pick));
    push(1.3, Some(carried));
    push(SET_DOWN_AT, Some(down));
    push(2.15, Some(down));
    push(secs, None);
    let foot = if left { 2 } else { 3 };
    let pose = |at: f32, d: f32, yaw: f32, step: f32| {
        let mut key = Key {
            at,
            hips: Key::STAND.hips + Vec3::new(0.12 * side * step, -0.26 * d, 0.05 * d),
            pitch: -18.0 * d,
            yaw: -yaw * side,
            spine: [-20.0 * d - 0.3 * yaw * side, -10.0 * d, 0.0, -6.0 * d],
            knee: [Vec3::new(-0.3, 0.0, -1.0), Vec3::new(0.3, 0.0, -1.0)],
            ..Key::STAND
        };
        if step > 0.0 {
            key.plant[foot] = Some(Vec3::new(0.32 * side * step, 0.08, 0.12 * step));
        }
        key
    };
    reach(
        s,
        SET_ASIDE_CLIPS[left as usize],
        secs,
        false,
        vec![
            pose(0.0, 0.0, 0.0, 0.0),
            pose(k(0.6), 1.0, 0.0, 0.0),
            pose(k(0.85), 1.0, 0.0, 0.0),
            pose(k(1.3), 0.2, 40.0, 0.6),
            pose(k(SET_DOWN_AT), 1.0, 80.0, 1.0),
            pose(k(2.15), 1.0, 80.0, 1.0),
            pose(1.0, 0.0, 0.0, 0.0),
        ],
        [Some(l), Some(r)],
        [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.7, -0.6, 0.3)],
        &ALL,
    )
    .with_event(k(SET_DOWN_AT), "set_down", Some("hand_r"))
}

/// The craft layers from the spine up, each weighted by its eased param.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    CRAFT_LAYERS
        .iter()
        .filter(|(param, ..)| !SEATED_CRAFTS.contains(param))
        .fold(base, |b, &(param, weight, clip)| {
            // Bent work leans from the hips, so its layer starts there.
            let root = if BENT_CRAFTS.contains(&param) {
                "hips"
            } else {
                "spine"
            };
            layer(b, clip, &[root], weight)
        })
}

/// Seated crafts layer over the whole state machine, so they play on the stool.
pub(super) fn seated_layers(base: NodeDef) -> NodeDef {
    CRAFT_LAYERS
        .iter()
        .filter(|(param, ..)| SEATED_CRAFTS.contains(param))
        .fold(base, |b, &(_, weight, clip)| {
            layer(b, clip, &["spine"], weight)
        })
}

const SEATED_CRAFTS: [&str; 2] = [THROW_POT, SPIN];
const BENT_CRAFTS: [&str; 3] = [SCRAPE, PLANE, SAW];
