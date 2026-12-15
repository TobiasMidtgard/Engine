//! Work in caves and dungeons ([`crate::delve`] plays it): a torch carried ahead, a seam of
//! ore mined with a pick, a lock picked on one knee, a chest opened and a lever hauled down.
//!
//! * The game's params (0..1):
//!   - `carry_torch` eases [`CARRYING_TORCH`], the left arm only (over whatever the rest
//!     does): the torch held up ahead at the shoulder, its flame by the head, lighting the way.
//!   - `mine` eases [`MINING`] (the whole body): squared up to a rock face [`SEAM_AHEAD`]
//!     ahead, the pick swung up over the right shoulder and down into it [`SEAM_HEIGHT`] high,
//!     once every [`MINE_SECS`] (event `pick_strike` at [`MINE_HIT`]), wrenched free.
//!   - `pick_lock` eases [`PICKING_LOCK`] (the whole body): down on the left knee at a door,
//!     the left hand's tension wrench and the right hand's pick in the keyhole at [`LOCK_AT`],
//!     the pick raking the pins (event `pick_rake` each stroke), a pause to feel.
//! * Triggers:
//!   - `pick_snap` ([`PICK_SNAP_SECS`], from the lock kneel): the pick breaks, the right hand
//!     jerks back at [`PICK_SNAPPED_AT`] (event `pick_snapped`), shaken, looked at, and back to
//!     the lock.
//!   - `open_chest` ([`OPEN_CHEST_SECS`]): down on the left knee at a chest [`CHEST_AHEAD`]
//!     ahead, the fingers under the lid's lip, heaved up and over ([`chest_lid`] gives the lid's
//!     angle through the clip; it is let go at [`LID_LET_GO`], event `lid_up`, and falls back
//!     open on its own), the right hand in to take something out at [`LOOT_TAKEN_AT`] (event
//!     `loot_taken`), looked at, put in the belt at [`LOOT_STOWED_AT`] (event `loot_stowed`),
//!     and up.
//!   - `pull_lever` ([`PULL_LEVER_SECS`]): both hands up on the cross handle of a lever on a
//!     wall ahead (its pivot at [`LEVER_PIVOT`]), hauled down through its arc with the knees
//!     giving ([`lever_angle`] gives its angle through the clip), down at [`LEVER_DOWN_AT`]
//!     (event `lever_down`: the game lifts its gate), let go.
//! * The torch, the pick, the lock picks and the loot are drawn in the hands by
//!   [`crate::tools`].
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::hunt::on_one_knee;
use super::market::{REST_L, REST_R, UPPER, Waypoint, at, reach};
use super::town::ALL;
use super::water::layer;
use super::*;

/// The game's params.
pub const CARRY_TORCH: &str = "carry_torch";
pub const MINE: &str = "mine";
pub const PICK_LOCK: &str = "pick_lock";
/// Their eased layer weights.
pub const CARRYING_TORCH: &str = "carrying_torch";
pub const MINING: &str = "mining";
pub const PICKING_LOCK: &str = "picking_lock";
pub const TORCH_CLIP: &str = "torch_carried";
pub const MINE_CLIP: &str = "mine_swing";
pub const MINE_SECS: f32 = 1.7;
/// When the pick bites the rock, s into each swing (the `pick_strike` event).
pub const MINE_HIT: f32 = 0.85;
/// The rock face: how far ahead of the feet, and how high the pick strikes it (m).
pub const SEAM_AHEAD: f32 = 1.0;
pub const SEAM_HEIGHT: f32 = 1.2;
/// The pick: from the right fist along the thumb to the middle of its head, back past the
/// fist to the handle's end, and from the head's middle out to its point (on the palm's side,
/// the hand's -X; the flat chisel end on the back's) (m).
pub const PICK_REACH: f32 = 0.62;
pub const PICK_BUTT: f32 = 0.14;
pub const PICK_POINT: f32 = 0.22;
pub const PICK_LOCK_CLIP: &str = "pick_lock_loop";
pub const PICK_LOCK_SECS: f32 = 2.4;
/// The keyhole on the door's face (character frame, m).
pub const LOCK_AT: Vec3 = Vec3::new(0.0, 0.98, -0.62);
/// How far the pick and the tension wrench reach from the fist to their tips (m).
pub const LOCKPICK_LENGTH: f32 = 0.11;
/// When each rake of the pick goes in, s into [`PICK_LOCK_CLIP`] (the `pick_rake` events).
pub const PICK_RAKES: [f32; 4] = [0.25, 0.55, 0.85, 1.75];
pub const PICK_SNAP_CLIP: &str = "pick_snap";
pub const PICK_SNAP_SECS: f32 = 1.8;
pub const PICK_SNAPPED_AT: f32 = 0.2;
pub const OPEN_CHEST_CLIP: &str = "open_chest";
pub const OPEN_CHEST_SECS: f32 = 4.4;
/// The chest: its middle this far ahead; its width and depth, the height of its rim (the
/// lid's hinge at the back of the rim) and the lid's thickness on top of it (m).
pub const CHEST_AHEAD: f32 = 0.74;
pub const CHEST_WIDTH: f32 = 0.72;
pub const CHEST_DEPTH: f32 = 0.42;
pub const CHEST_RIM: f32 = 0.4;
pub const CHEST_LID: f32 = 0.1;
/// When the hands start to lift the lid, and let it go to fall open (s into the clip).
pub const LID_LIFT_FROM: f32 = 0.95;
pub const LID_LET_GO: f32 = 1.6;
/// How far the hands lift the lid (degrees from shut), and where it falls back to.
pub const LID_LIFTED: f32 = 70.0;
pub const LID_OPEN: f32 = 105.0;
pub const LOOT_TAKEN_AT: f32 = 2.45;
pub const LOOT_STOWED_AT: f32 = 3.5;
pub const PULL_LEVER_CLIP: &str = "pull_lever";
pub const PULL_LEVER_SECS: f32 = 2.8;
pub const LEVER_DOWN_AT: f32 = 1.45;
/// When the hands take the lever and start hauling it down.
pub const LEVER_FROM: f32 = 0.7;
/// The lever's pivot on the wall (the wall's face 0.06 behind it), its length to the middle
/// of its cross handle, and the handle's width (m).
pub const LEVER_PIVOT: Vec3 = Vec3::new(0.0, 1.05, -0.7);
pub const LEVER_LENGTH: f32 = 0.5;
pub const LEVER_HANDLE: f32 = 0.24;
/// The lever's angle up from straight out of the wall toward the person, before and after
/// the haul (degrees).
pub const LEVER_UP: f32 = 65.0;
pub const LEVER_DOWN: f32 = -45.0;

/// `v` with its part along `u` taken out, normalized.
fn across(v: Vec3, u: Vec3) -> Vec3 {
    (v - u * v.dot(u)).normalize()
}

/// A fist round something running along `thumb` at `p`, the fingers as near `fingers` as
/// that allows (the right thumb is fingers × palm, the left palm × fingers).
fn grip(t: f32, p: Vec3, thumb: Vec3, fingers: Vec3, right: bool) -> Waypoint {
    let u = thumb.normalize();
    let f = across(fingers, u);
    let palm = if right { u.cross(f) } else { f.cross(u) };
    (t, p - f * 0.085, f, palm)
}

/// An open hand placed by where its fist would close.
fn open(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    (t, p - f * 0.085, f, across(palm, f))
}

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// The chest lid's angle up from shut (degrees) `t` s into an `open_chest`: lifted by the
/// hands to [`LID_LIFTED`] by [`LID_LET_GO`], then falling back on its hinge to [`LID_OPEN`]
/// (and left open).
pub fn chest_lid(t: f32) -> f32 {
    if t < LID_LET_GO {
        LID_LIFTED * smooth((t - LID_LIFT_FROM) / (LID_LET_GO - LID_LIFT_FROM))
    } else {
        let u = ((t - LID_LET_GO) / 0.3).min(1.0);
        LID_LIFTED + (LID_OPEN - LID_LIFTED) * u * u
    }
}

/// The lever's angle up from straight out of the wall (degrees) `t` s into a `pull_lever`
/// (left down after).
pub fn lever_angle(t: f32) -> f32 {
    LEVER_UP + (LEVER_DOWN - LEVER_UP) * smooth((t - LEVER_FROM) / (LEVER_DOWN_AT - LEVER_FROM))
}

/// The middle of the lever's cross handle at angle `a` (degrees).
pub fn lever_handle(a: f32) -> Vec3 {
    let a = a.to_radians();
    LEVER_PIVOT + Vec3::new(0.0, a.sin(), a.cos()) * LEVER_LENGTH
}

/// The chest lid's hinge (character frame).
pub fn chest_hinge() -> Vec3 {
    Vec3::new(0.0, CHEST_RIM, -CHEST_AHEAD - CHEST_DEPTH * 0.5)
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        torch(s),
        mine(s),
        pick_lock(s),
        pick_snap(s),
        open_chest(s),
        pull_lever(s),
    ]
}

pub(super) fn layers(base: NodeDef) -> NodeDef {
    let base = layer(base, MINE_CLIP, &["hips"], MINING);
    let base = layer(base, PICK_LOCK_CLIP, &["hips"], PICKING_LOCK);
    layer(base, TORCH_CLIP, &["clavicle_l"], CARRYING_TORCH)
}

fn stand(at: f32) -> Key {
    Key { at, ..Key::STAND }
}

/// The left fist on the torch, held up ahead at the shoulder, its shaft up and a little out
/// ahead; `bob` lifts it.
fn torch_held(t: f32, bob: f32) -> Waypoint {
    grip(
        t,
        Vec3::new(-0.27, 1.24 + bob, -0.34),
        Vec3::new(-0.04, 1.0, -0.22),
        Vec3::new(0.4, 0.0, -1.0),
        false,
    )
}

/// Carrying the torch: the left arm only, rocking a little.
fn torch(s: &Skeleton) -> AnimationClip {
    let secs = 1.2;
    reach(
        s,
        TORCH_CLIP,
        secs,
        true,
        vec![stand(0.0), stand(1.0)],
        [
            Some(vec![
                torch_held(0.0, 0.0),
                torch_held(0.6, 0.012),
                torch_held(secs, 0.0),
            ]),
            None,
        ],
        [Vec3::new(-0.6, -0.8, 0.1), Vec3::new(0.5, -0.8, 0.2)],
        &UPPER,
    )
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("effort", 2, |_| 0.2)
}

/// The pick's head middle at `head`, its handle back along `back` to the hands: the right fist
/// [`PICK_REACH`] back from the head, the left at the handle's end, both thumbs toward the
/// head, the palms (and the point) the way `point` says.
fn on_pick(t: f32, head: Vec3, back: Vec3, point: Vec3) -> (Waypoint, Waypoint) {
    let b = back.normalize();
    let r = head + b * PICK_REACH;
    let l = r + b * (PICK_BUTT - 0.04);
    let p = across(point, b);
    // The right palm toward the point; the left's the same way round the handle.
    let fr = p.cross(-b);
    let fl = (-b).cross(p);
    (grip(t, l, -b, fl, false), grip(t, r, -b, fr, true))
}

/// Squared up to the rock face, the left foot a little ahead; bent over by `bend`, up on the
/// toes by `rise`.
fn at_face(at: f32, bend: f32, rise: f32) -> Key {
    Key {
        at,
        hips: Key::STAND.hips + Vec3::new(0.0, -0.06 * bend + 0.01 * rise, 0.05 * bend),
        pitch: -22.0 * bend + 4.0 * rise,
        yaw: 6.0 * rise - 4.0 * bend,
        spine: [
            -6.0 * bend + 4.0 * rise,
            -4.0 * bend + 2.0 * rise,
            2.0,
            -8.0 * bend,
        ],
        leg: [[20.0 * bend, 4.0, 28.0 * bend, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.17, 0.08, -0.12)),
            Some(Vec3::new(0.19, 0.08, 0.12)),
        ],
        effort: 0.3 + 0.5 * bend,
        ..Key::STAND
    }
}

/// Where the pick's point strikes the face, and the way it points as it bites (down and in).
pub const STRIKE: Vec3 = Vec3::new(0.05, SEAM_HEIGHT, -SEAM_AHEAD);
const BITE: Vec3 = Vec3::new(0.0, -0.6, -0.8);

/// One swing (looping): drawn back from the face, up past the right shoulder, over the head
/// and down, the point into the rock at [`MINE_HIT`] with the knees giving, a wrench to free
/// it, and drawn back again.
fn mine(s: &Skeleton) -> AnimationClip {
    let secs = MINE_SECS;
    let k = |t: f32| t / secs;
    let bite = BITE.normalize();
    // The handle at the bite: square to the point, back down toward the hands.
    let handle = Vec3::new(0.0, bite.z, -bite.y);
    let head_in = STRIKE - bite * PICK_POINT;
    // Drawn back out of the rock, the point still toward it.
    let drawn = (
        head_in + Vec3::new(0.0, 0.06, 0.2),
        Vec3::new(0.04, -0.72, 0.69),
        bite,
    );
    let poses: [(f32, (Vec3, Vec3, Vec3)); 8] = [
        (0.0, drawn),
        // Up past the right shoulder, the head trailing behind and the point up.
        (
            0.32,
            (
                Vec3::new(0.34, 1.45, 0.28),
                Vec3::new(-0.2, -0.3, -0.93),
                Vec3::Y,
            ),
        ),
        // Over the head, the head of the pick behind it, the point back.
        (
            0.58,
            (
                Vec3::new(0.08, 2.3, 0.28),
                Vec3::new(-0.02, -0.85, -0.5),
                Vec3::Z,
            ),
        ),
        // Coming over and down, the point ahead.
        (
            0.72,
            (
                Vec3::new(0.05, 1.98, -0.6),
                Vec3::new(0.0, -0.32, 0.95),
                Vec3::NEG_Z,
            ),
        ),
        (MINE_HIT, (head_in, handle, bite)),
        (MINE_HIT + 0.17, (head_in, handle, bite)),
        // The wrench: the handle levered up to free the point.
        (
            MINE_HIT + 0.35,
            (
                head_in + Vec3::new(0.0, 0.04, 0.06),
                Vec3::new(0.02, -0.86, 0.51),
                bite,
            ),
        ),
        (secs, drawn),
    ];
    let mut l = Vec::new();
    let mut r = Vec::new();
    for (t, (head, back, point)) in poses {
        let (a, b) = on_pick(t, head, back, point);
        l.push(a);
        r.push(b);
    }
    reach(
        s,
        MINE_CLIP,
        secs,
        true,
        vec![
            at_face(0.0, 0.6, 0.0),
            at_face(k(0.58), 0.0, 1.0),
            at_face(k(MINE_HIT), 1.0, 0.0),
            at_face(k(MINE_HIT + 0.3), 1.0, 0.0),
            at_face(1.0, 0.6, 0.0),
        ],
        [Some(l), Some(r)],
        [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.7, -0.6, 0.3)],
        &ALL,
    )
    .with_event(k(MINE_HIT), "pick_strike", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("effort", 31, |ph| {
        let t = ph * MINE_SECS;
        (1.0 - ((t - MINE_HIT) / 0.28).powi(2)).max(0.3)
    })
}

/// The ways the pick and the wrench come into the keyhole from the fists.
const PICK_IN: Vec3 = Vec3::new(-0.35, 0.05, -1.0);
const WRENCH_IN: Vec3 = Vec3::new(0.45, 0.25, -1.0);

/// The right fist with the pick's tip in the keyhole, its handle tipped up by `lift` (the
/// pick pivoting in the lock as it rakes the pins).
fn pick_in(t: f32, lift: f32) -> Waypoint {
    let u = (PICK_IN + Vec3::Y * lift).normalize();
    grip(
        t,
        LOCK_AT - u * LOCKPICK_LENGTH,
        u,
        Vec3::new(-0.2, -1.0, 0.0),
        true,
    )
}

/// The left fist with the tension wrench in the keyhole, turned a little (`turn`).
fn wrench_in(t: f32, turn: f32) -> Waypoint {
    let u = WRENCH_IN.normalize();
    grip(
        t,
        LOCK_AT - u * LOCKPICK_LENGTH,
        u,
        Vec3::new(0.2 + turn, -1.0, 0.0),
        false,
    )
}

/// Down on the left knee at the door, leaned in to the lock; `peer` leans the head nearer.
fn at_lock(at: f32, peer: f32) -> Key {
    let k = on_one_knee(at, 0.05);
    Key {
        spine: [
            k.spine[0],
            k.spine[1],
            k.spine[2] - 4.0 * peer,
            k.spine[3] - 6.0 * peer,
        ],
        roll: k.roll + 5.0 * peer,
        ..k
    }
}

/// Picking the lock (looping): three quick rakes, a pause with the head in to feel the pins,
/// a slow one.
fn pick_lock(s: &Skeleton) -> AnimationClip {
    let secs = PICK_LOCK_SECS;
    let k = |t: f32| t / secs;
    let mut right = vec![pick_in(0.0, 0.0)];
    for &t in &PICK_RAKES {
        right.push(pick_in(t - 0.1, -0.1));
        right.push(pick_in(t, 0.12));
        right.push(pick_in(t + 0.12, 0.0));
    }
    right.push(pick_in(secs, 0.0));
    let left = vec![
        wrench_in(0.0, 0.0),
        wrench_in(1.1, 0.0),
        wrench_in(1.3, 0.25),
        wrench_in(1.6, 0.25),
        wrench_in(1.9, 0.0),
        wrench_in(secs, 0.0),
    ];
    let clip = reach(
        s,
        PICK_LOCK_CLIP,
        secs,
        true,
        vec![
            at_lock(0.0, 0.0),
            at_lock(k(1.0), 0.0),
            at_lock(k(1.3), 1.0),
            at_lock(k(1.6), 1.0),
            at_lock(k(1.9), 0.0),
            at_lock(1.0, 0.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.8, -0.6, 0.2), Vec3::new(0.8, -0.6, 0.2)],
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, |_| 0.8)
    .with_curve("effort", 2, |_| 0.25);
    PICK_RAKES.iter().fold(clip, |c, &t| {
        c.with_event(k(t), "pick_rake", Some("hand_r"))
    })
}

/// The pick breaking: the right hand jerked back, shaken twice, held up to the eyes to look
/// at the stub, and back to the lock.
fn pick_snap(s: &Skeleton) -> AnimationClip {
    let secs = PICK_SNAP_SECS;
    let k = |t: f32| t / secs;
    let shake = |t: f32, y: f32| {
        grip(
            t,
            Vec3::new(0.22, 0.98 + y, -0.36),
            Vec3::new(-0.3, 0.2, -1.0),
            Vec3::new(-0.2, -1.0, 0.0),
            true,
        )
    };
    let right = vec![
        pick_in(0.0, 0.0),
        pick_in(0.12, 0.14),
        shake(0.32, 0.0),
        shake(0.45, 0.05),
        shake(0.58, -0.03),
        shake(0.7, 0.04),
        // Up to the eyes, the stub of the pick toward the face.
        grip(
            1.0,
            Vec3::new(0.1, 1.05, -0.42),
            Vec3::new(-0.6, 0.6, 0.4),
            Vec3::new(0.0, -1.0, 0.0),
            true,
        ),
        grip(
            1.25,
            Vec3::new(0.1, 1.05, -0.42),
            Vec3::new(-0.6, 0.6, 0.4),
            Vec3::new(0.0, -1.0, 0.0),
            true,
        ),
        pick_in(1.6, 0.0),
        pick_in(secs, 0.0),
    ];
    let left = vec![wrench_in(0.0, 0.0), wrench_in(secs, 0.0)];
    reach(
        s,
        PICK_SNAP_CLIP,
        secs,
        false,
        vec![
            at_lock(0.0, 0.0),
            Key {
                pitch: on_one_knee(0.0, 0.05).pitch + 6.0,
                ..at_lock(k(0.3), 0.0)
            },
            at_lock(k(0.75), 0.0),
            at_lock(k(1.05), 0.6),
            at_lock(k(1.3), 0.6),
            at_lock(1.0, 0.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.8, -0.6, 0.2), Vec3::new(0.8, -0.6, 0.2)],
        &ALL,
    )
    .with_event(k(PICK_SNAPPED_AT), "pick_snapped", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, |_| 0.8)
    .with_curve("effort", 2, move |ph| {
        let t = ph * secs;
        if (0.1..0.5).contains(&t) { 0.7 } else { 0.25 }
    })
}

/// A hand under (then against) the lid at `deg` up from shut, `x` across: palm to the lid's
/// underside, the fingers in under the lip at first and turning up along the lid as it rises.
fn on_lid(t: f32, deg: f32, x: f32, right: bool) -> Waypoint {
    let a = deg.to_radians();
    let out = Vec3::new(0.0, a.sin(), a.cos());
    let up = Vec3::new(0.0, a.cos(), -a.sin());
    let lip = chest_hinge() + out * CHEST_DEPTH + Vec3::X * x;
    let inward = if right { Vec3::NEG_X } else { Vec3::X };
    let turn = (deg / LID_LIFTED).clamp(0.0, 1.0) * std::f32::consts::PI;
    let fingers = -out * turn.cos() + inward * turn.sin() * 0.9;
    let p = lip - up * 0.03 - out * 0.05 * (turn * 0.5).sin();
    open(t, p, fingers, up)
}

/// Kneeling at the chest, leaned over it by `over` (0..1).
fn at_chest(at: f32, over: f32) -> Key {
    on_one_knee(at, 0.35 + 0.35 * over)
}

/// Opening a chest: down on the knee, the lid heaved up and let fall open, the right hand in
/// for what lies inside, a look at it, into the belt, and up.
fn open_chest(s: &Skeleton) -> AnimationClip {
    let secs = OPEN_CHEST_SECS;
    let k = |t: f32| t / secs;
    let side = CHEST_WIDTH * 0.5 - 0.12;
    let mut left = vec![at(0.0, REST_L)];
    let mut right = vec![at(0.0, REST_R)];
    left.push(on_lid(0.7, 0.0, -side, false));
    right.push(on_lid(0.7, 0.0, side, true));
    for i in 0..=4 {
        let t = LID_LIFT_FROM + (LID_LET_GO - LID_LIFT_FROM) * i as f32 / 4.0;
        left.push(on_lid(t, chest_lid(t), -side, false));
        right.push(on_lid(t, chest_lid(t), side, true));
    }
    // The left hand down onto the front of the rim to lean on, palm down.
    let rim = Vec3::new(
        -side,
        CHEST_RIM + 0.02,
        -CHEST_AHEAD + CHEST_DEPTH * 0.5 + 0.02,
    );
    let lean = |t: f32| open(t, rim, Vec3::new(0.1, -0.3, -1.0), Vec3::NEG_Y);
    left.extend([lean(1.95), lean(3.6), at(secs, REST_L)]);
    // The right in to the bottom, taking it, up to the eyes on the palm, and into the belt.
    let inside = Vec3::new(0.06, 0.2, -CHEST_AHEAD);
    right.extend([
        open(
            2.1,
            inside + Vec3::Y * 0.2,
            Vec3::new(0.0, -1.0, -0.2),
            Vec3::NEG_X,
        ),
        open(
            LOOT_TAKEN_AT - 0.1,
            inside,
            Vec3::new(0.0, -1.0, -0.2),
            Vec3::NEG_X,
        ),
        open(
            LOOT_TAKEN_AT,
            inside,
            Vec3::new(0.0, -1.0, -0.2),
            Vec3::NEG_X,
        ),
        open(
            2.85,
            Vec3::new(0.1, 0.84, -0.5),
            Vec3::new(-0.3, 0.1, -1.0),
            Vec3::Y,
        ),
        open(
            3.15,
            Vec3::new(0.1, 0.85, -0.49),
            Vec3::new(-0.3, 0.1, -1.0),
            Vec3::Y,
        ),
        open(
            LOOT_STOWED_AT,
            Vec3::new(0.22, 0.88, 0.0),
            Vec3::new(0.0, -1.0, 0.1),
            Vec3::NEG_X,
        ),
        at(3.85, REST_R),
        at(secs, REST_R),
    ]);
    reach(
        s,
        OPEN_CHEST_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            at_chest(k(0.6), 0.2),
            at_chest(k(LID_LIFT_FROM), 0.3),
            at_chest(k(LID_LET_GO), 0.9),
            at_chest(k(1.95), 0.4),
            at_chest(k(LOOT_TAKEN_AT), 1.0),
            at_chest(k(2.9), 0.0),
            at_chest(k(3.6), 0.1),
            stand(1.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.8, -0.5, 0.3), Vec3::new(0.8, -0.5, 0.3)],
        &ALL,
    )
    .with_event(k(LID_LET_GO), "lid_up", Some("hand_r"))
    .with_event(k(LOOT_TAKEN_AT), "loot_taken", Some("hand_r"))
    .with_event(k(LOOT_STOWED_AT), "loot_stowed", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, move |ph| {
        let t = ph * secs;
        if (LOOT_TAKEN_AT..LOOT_STOWED_AT).contains(&t) {
            0.85
        } else if (0.7..LID_LET_GO).contains(&t) {
            0.4
        } else {
            0.15
        }
    })
    .with_curve("effort", 2, move |ph| {
        let t = ph * secs;
        if (LID_LIFT_FROM..LID_LET_GO).contains(&t) {
            0.7
        } else {
            0.3
        }
    })
}

/// A fist on the lever's cross handle at angle `deg`, `x` across, the thumb in along it.
fn on_lever(t: f32, deg: f32, x: f32) -> Waypoint {
    let right = x > 0.0;
    let thumb = if right { Vec3::NEG_X } else { Vec3::X };
    let a = deg.to_radians();
    // The knuckles over the handle's far side, toward the wall and down as it comes down.
    let fingers = Vec3::new(0.0, -0.4 - 0.5 * a.cos(), -0.9 + 0.4 * (-a.sin()).max(0.0));
    grip(t, lever_handle(deg) + Vec3::X * x, thumb, fingers, right)
}

/// Facing the lever, the knees giving and the hips sinking by `down` as it is hauled.
fn hauling(at: f32, down: f32, reach_up: f32) -> Key {
    Key {
        at,
        hips: Key::STAND.hips + Vec3::new(0.0, -0.16 * down + 0.02 * reach_up, 0.06 * down),
        pitch: -14.0 * down + 3.0 * reach_up,
        spine: [-4.0 * down + 3.0 * reach_up, -3.0 * down, 2.0, -6.0 * down],
        leg: [[34.0 * down, 4.0, 52.0 * down, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.15, 0.08, -0.04)),
            Some(Vec3::new(0.16, 0.08, 0.06)),
        ],
        effort: 0.3 + 0.6 * down,
        ..Key::STAND
    }
}

/// Hauling the lever down: both hands up on its cross handle, down through its arc with the
/// body's weight, held a moment, let go.
fn pull_lever(s: &Skeleton) -> AnimationClip {
    let secs = PULL_LEVER_SECS;
    let k = |t: f32| t / secs;
    let x = LEVER_HANDLE * 0.5 - 0.05;
    let mut left = vec![at(0.0, REST_L)];
    let mut right = vec![at(0.0, REST_R)];
    left.push(on_lever(0.5, LEVER_UP, -x));
    right.push(on_lever(0.5, LEVER_UP, x));
    for i in 0..=5 {
        let t = LEVER_FROM + (LEVER_DOWN_AT - LEVER_FROM) * i as f32 / 5.0;
        left.push(on_lever(t, lever_angle(t), -x));
        right.push(on_lever(t, lever_angle(t), x));
    }
    left.push(on_lever(1.85, LEVER_DOWN, -x));
    right.push(on_lever(1.85, LEVER_DOWN, x));
    left.extend([at(2.4, REST_L), at(secs, REST_L)]);
    right.extend([at(2.4, REST_R), at(secs, REST_R)]);
    reach(
        s,
        PULL_LEVER_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            hauling(k(0.5), 0.0, 1.0),
            hauling(k(LEVER_FROM), 0.05, 1.0),
            hauling(k(LEVER_DOWN_AT), 1.0, 0.0),
            hauling(k(1.85), 0.9, 0.0),
            hauling(k(2.4), 0.2, 0.0),
            stand(1.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.7, 0.2), Vec3::new(0.7, -0.7, 0.2)],
        &ALL,
    )
    .with_event(k(LEVER_DOWN_AT), "lever_down", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, move |ph| {
        let t = ph * secs;
        if (0.45..2.0).contains(&t) { 1.0 } else { 0.2 }
    })
    .with_curve("effort", 2, move |ph| {
        let t = ph * secs;
        if (LEVER_FROM..LEVER_DOWN_AT + 0.2).contains(&t) {
            0.9
        } else {
            0.3
        }
    })
}

#[cfg(test)]
mod tests {
    use super::super::super::weapons::{GRIP, HANDLE_AXIS};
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

    /// The fist of `bone` and the way its thumb points.
    fn fist(p: &[Xf], s: &Skeleton, bone: &str) -> (Vec3, Vec3, Quat) {
        let h = p[s.bone(bone)];
        (h.t + h.r * GRIP, h.r * HANDLE_AXIS, h.r)
    }

    #[test]
    fn the_pick_bites_the_face_and_the_picks_meet_the_keyhole() {
        let s = super::super::skeleton();
        let p = posed(&s, &clip(&s, MINE_CLIP), MINE_HIT + 0.05);
        let (r, thumb, rot) = fist(&p, &s, "hand_r");
        let point = r + thumb * PICK_REACH + rot * Vec3::NEG_X * PICK_POINT;
        assert!(point.distance(STRIKE) < 0.12, "the pick's point at {point}");
        // Raised over the head before it.
        let p = posed(&s, &clip(&s, MINE_CLIP), 0.58);
        assert!(fist(&p, &s, "hand_r").0.y > 1.7);
        for t in [0.0, 0.3, 1.5] {
            let p = posed(&s, &clip(&s, PICK_LOCK_CLIP), t);
            for bone in ["hand_l", "hand_r"] {
                let (f, thumb, _) = fist(&p, &s, bone);
                let tip = f + thumb * LOCKPICK_LENGTH;
                assert!(tip.distance(LOCK_AT) < 0.06, "{bone} at {t}: {tip}");
            }
        }
    }

    #[test]
    fn the_hands_follow_the_lid_and_the_lever() {
        let s = super::super::skeleton();
        let open = clip(&s, OPEN_CHEST_CLIP);
        for t in [LID_LIFT_FROM, 1.3, LID_LET_GO - 0.02] {
            let p = posed(&s, &open, t);
            let a = chest_lid(t).to_radians();
            let lip = chest_hinge() + Vec3::new(0.0, a.sin(), a.cos()) * CHEST_DEPTH;
            for bone in ["hand_l", "hand_r"] {
                let h = p[s.bone(bone)];
                let palm = h.t + h.r * Vec3::new(0.0, -0.06, 0.0);
                let off = palm - lip;
                assert!(
                    Vec3::new(0.0, off.y, off.z).length() < 0.14,
                    "{bone} at {t}: {palm} (lip {lip})"
                );
            }
        }
        let pull = clip(&s, PULL_LEVER_CLIP);
        for t in [LEVER_FROM, 1.1, LEVER_DOWN_AT] {
            let p = posed(&s, &pull, t);
            let handle = lever_handle(lever_angle(t));
            for bone in ["hand_l", "hand_r"] {
                let (f, thumb, _) = fist(&p, &s, bone);
                assert!(thumb.x.abs() > 0.8, "{bone} thumb {thumb}");
                let off = f - handle;
                assert!(
                    Vec3::new(0.0, off.y, off.z).length() < 0.06,
                    "{bone} at {t}: {f} (handle {handle})"
                );
            }
        }
        const { assert!(LID_LIFT_FROM < LID_LET_GO && LID_LET_GO < LOOT_TAKEN_AT) };
        const { assert!(LOOT_STOWED_AT < OPEN_CHEST_SECS && LEVER_DOWN_AT < PULL_LEVER_SECS) };
        assert_eq!(chest_lid(OPEN_CHEST_SECS), LID_OPEN);
        assert_eq!(lever_angle(PULL_LEVER_SECS), LEVER_DOWN);
    }
}
