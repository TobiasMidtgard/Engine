//! Work on the quay ([`crate::quay`] plays it): coiling a rope, throwing a line to a boat,
//! making it fast round a bollard, and fending a boat off the quay with a boat hook.
//!
//! * The game's param `coil_rope` (0..1) eases [`COILING`] (upper body, so a coiler can walk
//!   along the rope): the coil hangs from the left fist in front of the belly, the right hand
//!   reaches ahead for the rope, draws an arm's length back and lays the loop over the left
//!   hand, once every [`COIL_SECS`].
//! * Triggers:
//!   - `throw_line` ([`THROW_LINE_SECS`], the whole body, the left foot ahead): the right hand
//!     takes half the coil off the left, swings it back low and heaves it out underarm, the
//!     loops going at [`LINE_THROWN_AT`] (event `line_thrown`); the left keeps the rest and
//!     the line's end. The line flies [`crate::quay::THROW_REACH`] ahead (the game's
//!     `throw_reach` param says otherwise) and lies there until a `make_fast`.
//!   - `make_fast` ([`MAKE_FAST_SECS`]): down in a squat at a bollard [`BOLLARD_AHEAD`]
//!     ahead, the hands passing the rope round it in turns, a hitch over its head, two pulls
//!     back tight (event `made_fast` at [`MADE_FAST_AT`]), and up.
//!   - `fend_off` ([`FEND_OFF_SECS`]): a boat hook taken up in both hands, the right high and
//!     the left low ahead, its head set on a hull below the quay edge ([`BOAT_HULL_AT`]) and the
//!     body leaned into one long push (event `fended` at [`FENDED_AT`]), then lifted clear.
//! * The coil, the thrown line and the boat hook are drawn in the hands by [`crate::tools`].
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::market::{REST_L, REST_R, UPPER, Waypoint, at, reach};
use super::town::ALL;
use super::water::layer;
use super::*;

/// The game's param.
pub const COIL_ROPE: &str = "coil_rope";
/// Its eased layer weight.
pub const COILING: &str = "coiling";
pub const COIL_CLIP: &str = "coil_rope_loop";
pub const COIL_SECS: f32 = 2.0;
pub const THROW_LINE_CLIP: &str = "throw_line";
pub const THROW_LINE_SECS: f32 = 2.6;
pub const LINE_THROWN_AT: f32 = 1.35;
/// When the right hand has half the coil off the left, s into a `throw_line`.
pub const COIL_SPLIT_AT: f32 = 0.45;
pub const MAKE_FAST_CLIP: &str = "make_fast";
pub const MAKE_FAST_SECS: f32 = 4.4;
pub const MADE_FAST_AT: f32 = 3.45;
/// The bollard: how far ahead its middle stands, its height and radius (m).
pub const BOLLARD_AHEAD: f32 = 0.5;
pub const BOLLARD_HEIGHT: f32 = 0.5;
pub const BOLLARD_RADIUS: f32 = 0.11;
pub const FEND_OFF_CLIP: &str = "fend_off";
pub const FEND_OFF_SECS: f32 = 2.8;
pub const FENDED_AT: f32 = 1.35;
/// Where the boat hook's head meets the hull: below and ahead of the feet, the quay's edge
/// between (m).
pub const BOAT_HULL_AT: Vec3 = Vec3::new(-0.08, -0.5, -1.15);
/// How far the push moves the hook's head (and the hull with it).
pub const PUSHED: Vec3 = Vec3::new(-0.01, -0.06, -0.2);
/// The boat hook's length, and how far its butt runs back past the upper (right) fist (m).
pub const HOOK_LENGTH: f32 = 2.4;
pub const HOOK_BUTT: f32 = 0.3;
/// The coil: how many loops, their size (the radius they hang in, m) and the rope's.
pub const COIL_LOOPS: usize = 6;
pub const COIL_RADIUS: f32 = 0.2;
pub const ROPE_RADIUS: f32 = 0.011;
/// Where the left fist holds the coil while coiling and before a throw, and the way the
/// rope runs through it (the left thumb's way, palm × fingers).
pub const COIL_AT: Vec3 = Vec3::new(-0.13, 1.02, -0.3);
pub const COIL_THUMB: Vec3 = Vec3::new(1.0, 0.12, -0.3);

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

/// The left fist holding the coil at `p`.
fn coil_held(t: f32, p: Vec3) -> Waypoint {
    grip(t, p, COIL_THUMB, Vec3::new(0.0, -0.75, -0.65), false)
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![coil(s), throw_line(s), make_fast(s), fend_off(s)]
}

pub(super) fn layers(base: NodeDef) -> NodeDef {
    layer(base, COIL_CLIP, &["spine"], COILING)
}

fn stand(at: f32) -> Key {
    Key { at, ..Key::STAND }
}

/// Coiling: the right hand ahead on the rope, an arm's length drawn back out to the side,
/// over to the left fist to lay the loop on it, and ahead again.
fn coil(s: &Skeleton) -> AnimationClip {
    let secs = COIL_SECS;
    let k = |t: f32| t / secs;
    // The right fist on the rope: it runs through the fist forward and down to the ground.
    let on_rope = |t: f32, p: Vec3, run: Vec3| grip(t, p, run, Vec3::new(-0.3, -0.6, -0.2), true);
    let ahead = on_rope(
        0.0,
        Vec3::new(0.2, 0.98, -0.55),
        Vec3::new(-0.1, -0.5, -1.0),
    );
    let right = vec![
        ahead,
        on_rope(
            0.55,
            Vec3::new(0.38, 1.04, -0.12),
            Vec3::new(-0.4, -0.3, -1.0),
        ),
        on_rope(0.85, Vec3::new(0.2, 1.1, -0.3), Vec3::new(-1.0, -0.2, -0.4)),
        // Laid over the left fist, the rope across it.
        on_rope(
            1.1,
            Vec3::new(0.0, 1.05, -0.36),
            Vec3::new(-1.0, -0.1, -0.3),
        ),
        on_rope(
            1.35,
            Vec3::new(0.02, 1.03, -0.38),
            Vec3::new(-1.0, -0.2, -0.4),
        ),
        (secs, ahead.1, ahead.2, ahead.3),
    ];
    let left = vec![
        coil_held(0.0, COIL_AT),
        coil_held(0.95, COIL_AT + Vec3::new(0.0, 0.0, -0.02)),
        coil_held(1.15, COIL_AT + Vec3::new(0.02, 0.03, -0.04)),
        coil_held(1.4, COIL_AT + Vec3::new(0.0, 0.01, -0.02)),
        coil_held(secs, COIL_AT),
    ];
    let bent = |at: f32, yaw: f32| Key {
        yaw,
        spine: [-2.0, -4.0, -4.0, -18.0],
        ..stand(at)
    };
    reach(
        s,
        COIL_CLIP,
        secs,
        true,
        vec![
            bent(0.0, 4.0),
            bent(k(0.55), -6.0),
            bent(k(1.1), 6.0),
            bent(1.0, 4.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.6, -0.8, 0.2), Vec3::new(0.7, -0.7, 0.2)],
        &UPPER,
    )
    .with_curve("grip", 2, |_| 0.9)
}

/// The throwing stance: the left foot ahead, the weight `fore` (−1 back on the right foot,
/// +1 over the left), turned by `yaw` (negative: the right shoulder back).
fn throwing(at: f32, fore: f32, yaw: f32, pitch: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.05, -0.07 * fore),
        pitch,
        yaw,
        spine: [-2.0, -2.0, 2.0, -6.0],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.13, 0.08, -0.24)),
            Some(Vec3::new(0.17, 0.08, 0.14)),
        ],
        effort: 0.3,
        ..Key::STAND
    }
}

/// Throwing the line: half the coil into the right hand, swung back low and heaved out and
/// up underarm, the loops let go at [`LINE_THROWN_AT`]; the left keeps the rest.
fn throw_line(s: &Skeleton) -> AnimationClip {
    let secs = THROW_LINE_SECS;
    let k = |t: f32| t / secs;
    // The right fist on its half of the coil: the rope through it the same way as the left.
    let half = |t: f32, p: Vec3, fingers: Vec3| grip(t, p, COIL_THUMB, fingers, true);
    let down = Vec3::new(0.0, -0.75, -0.65);
    let right = vec![
        at(0.0, REST_R),
        half(0.3, COIL_AT + Vec3::new(0.11, 0.01, -0.02), down),
        half(COIL_SPLIT_AT + 0.1, Vec3::new(0.24, 1.0, -0.3), down),
        // Swung back low past the hip, then forward and up to let go ahead at shoulder height.
        half(1.0, Vec3::new(0.3, 0.86, 0.2), Vec3::new(0.0, -1.0, 0.4)),
        half(
            1.18,
            Vec3::new(0.27, 0.92, -0.2),
            Vec3::new(0.0, -0.8, -0.5),
        ),
        half(
            LINE_THROWN_AT,
            Vec3::new(0.2, 1.3, -0.62),
            Vec3::new(0.0, 0.2, -1.0),
        ),
        half(1.6, Vec3::new(0.16, 1.5, -0.62), Vec3::new(0.0, 0.7, -0.7)),
        at(2.2, REST_R),
        at(secs, REST_R),
    ];
    let left = vec![
        at(0.0, REST_L),
        coil_held(0.3, COIL_AT),
        coil_held(1.0, COIL_AT + Vec3::new(0.02, 0.0, 0.02)),
        // Paying out after the throw: held a little forward and up.
        coil_held(1.6, COIL_AT + Vec3::new(0.02, 0.06, -0.08)),
        coil_held(2.2, COIL_AT + Vec3::new(0.0, 0.0, -0.04)),
        at(secs, REST_L),
    ];
    reach(
        s,
        THROW_LINE_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            throwing(k(0.35), 0.0, 0.0, -4.0),
            throwing(k(0.6), -0.2, -6.0, -4.0),
            throwing(k(1.0), -1.0, -20.0, -2.0),
            throwing(k(LINE_THROWN_AT), 0.9, 8.0, -10.0),
            throwing(k(1.65), 1.0, 12.0, -8.0),
            throwing(k(2.2), 0.4, 2.0, -3.0),
            stand(1.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.6, -0.8, 0.2), Vec3::new(0.7, -0.8, 0.0)],
        &ALL,
    )
    .with_event(k(LINE_THROWN_AT), "line_thrown", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("open", 2, move |ph| {
        let t = ph * secs;
        if (LINE_THROWN_AT..2.0).contains(&t) {
            1.0
        } else {
            0.2
        }
    })
    .with_curve("grip", 2, move |ph| {
        let t = ph * secs;
        if (0.3..LINE_THROWN_AT).contains(&t) {
            0.9
        } else {
            0.4
        }
    })
    .with_curve("effort", 2, move |ph| {
        let t = ph * secs;
        if (0.9..1.5).contains(&t) { 0.8 } else { 0.3 }
    })
}

/// Down in a squat facing the bollard, leaned in by `over` (0..1).
fn squat_at(at: f32, over: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.62 - 0.1 * over, 0.12),
        pitch: -26.0 - 14.0 * over,
        spine: [-6.0, -6.0, 2.0, -10.0 - 8.0 * over],
        leg: [[85.0, 12.0, 112.0, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.19, 0.08, -0.02)),
            Some(Vec3::new(0.19, 0.08, -0.02)),
        ],
        knee: [Vec3::new(-0.45, 0.0, -1.0), Vec3::new(0.45, 0.0, -1.0)],
        effort: 0.4,
        ..Key::STAND
    }
}

/// The bollard's middle at the height the rope goes round it.
const POST: Vec3 = Vec3::new(0.0, 0.4, -BOLLARD_AHEAD);

/// Making fast: squat at the bollard, the hands passing the rope round it in turns (the
/// right round its right side and back, the left round its left), a hitch over its head, two
/// pulls back tight, and up.
fn make_fast(s: &Skeleton) -> AnimationClip {
    let secs = MAKE_FAST_SECS;
    let k = |t: f32| t / secs;
    let r = BOLLARD_RADIUS + 0.04;
    // A hand on the rope round the post at angle `a` (0 its right side, 90° its far side),
    // palm in toward it, fingers down and on round.
    let on = |t: f32, a: f32, y: f32| -> Waypoint {
        let a = a.to_radians();
        let out = Vec3::new(a.cos(), 0.0, -a.sin());
        let p = POST + out * r + Vec3::Y * y;
        let tangent = Vec3::Y.cross(out);
        let f = (Vec3::new(0.0, -0.8, 0.0) + tangent * 0.5).normalize();
        (t, p - f * 0.085, f, across(-out, f))
    };
    let mut right = vec![at(0.0, REST_R)];
    let mut left = vec![at(0.0, REST_L)];
    let t0 = 1.0;
    let turns: u32 = 6;
    for i in 0..=turns {
        let t = t0 + 0.27 * i as f32;
        let swing = if i.is_multiple_of(2) { -35.0 } else { 70.0 };
        // Up and down by turns: the rope crossing over itself, figure-of-eight.
        let y = if i.is_multiple_of(2) { -0.03 } else { 0.05 };
        right.push(on(t, swing, y));
        left.push(on(t, 180.0 - swing, -y));
    }
    // The hitch over the head: the right twists a loop on top, the left holds the standing
    // part to the near side.
    let top = POST + Vec3::Y * (BOLLARD_HEIGHT - POST.y + 0.06);
    right.push((
        2.95,
        top + Vec3::new(0.06, 0.0, 0.03),
        Vec3::new(-0.3, -0.5, -0.8).normalize(),
        across(Vec3::NEG_Y, Vec3::new(-0.3, -0.5, -0.8).normalize()),
    ));
    left.push(on(2.95, 200.0, 0.0));
    // Pulled back tight toward the body twice.
    let pull = |t: f32, x: f32, back: f32, right_hand: bool| {
        grip(
            t,
            Vec3::new(x, 0.48 + back * 0.3, -BOLLARD_AHEAD + 0.12 + back),
            Vec3::new(0.0, 0.25, 1.0),
            Vec3::new(-x.signum(), -0.6, 0.0),
            right_hand,
        )
    };
    right.extend([
        pull(3.15, 0.07, 0.1, true),
        pull(3.3, 0.07, 0.04, true),
        pull(MADE_FAST_AT, 0.08, 0.18, true),
    ]);
    left.extend([
        pull(3.15, -0.07, 0.1, false),
        pull(3.3, -0.07, 0.04, false),
        pull(MADE_FAST_AT, -0.08, 0.18, false),
    ]);
    right.push(at(secs, REST_R));
    left.push(at(secs, REST_L));
    reach(
        s,
        MAKE_FAST_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            squat_at(k(0.8), 0.6),
            squat_at(k(1.0), 1.0),
            squat_at(k(2.9), 1.0),
            Key {
                pitch: -24.0,
                ..squat_at(k(MADE_FAST_AT), 0.7)
            },
            squat_at(k(3.75), 0.4),
            stand(1.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.8, -0.3, 0.3), Vec3::new(0.8, -0.3, 0.3)],
        &ALL,
    )
    .with_event(k(MADE_FAST_AT), "made_fast", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, move |ph| {
        let t = ph * secs;
        if (0.9..3.6).contains(&t) { 0.85 } else { 0.2 }
    })
    .with_curve("effort", 2, move |ph| {
        let t = ph * secs;
        if (3.1..3.55).contains(&t) { 0.8 } else { 0.35 }
    })
}

/// The boat hook from the upper (right) fist through the lower (left) to its head at `head`:
/// where each fist holds it, `along` m apart on the shaft, the lower `low` m from the head.
pub(crate) fn hook_fists(head: Vec3, low: f32, along: f32, lift: Vec3) -> (Vec3, Vec3, Vec3) {
    let below = Vec3::new(0.08, 0.92, -0.45) + lift;
    let dir = (head - below).normalize();
    let l = head - dir * low;
    (l, l - dir * along, dir)
}

/// A fist on the hook's shaft running `dir` (the thumbs both toward its head).
fn on_shaft(t: f32, p: Vec3, dir: Vec3, right: bool) -> Waypoint {
    let fingers = if right {
        Vec3::new(-1.0, -0.2, 0.2)
    } else {
        Vec3::new(1.0, -0.4, 0.2)
    };
    grip(t, p, dir, fingers, right)
}

/// The stance for the push: the left foot ahead at the edge, leaned in by `push` (0..1).
fn fending(at: f32, push: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.02, HIPS_HEIGHT - 0.06 - 0.04 * push, -0.02 - 0.1 * push),
        pitch: -10.0 - 14.0 * push,
        yaw: 4.0,
        spine: [-3.0, -3.0, 0.0, -12.0 - 4.0 * push],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.12, 0.08, -0.26)),
            Some(Vec3::new(0.18, 0.08, 0.16)),
        ],
        effort: 0.3 + 0.5 * push,
        ..Key::STAND
    }
}

/// Fending off: the hook taken up in both hands, its head lowered onto the hull below the
/// edge, one long push leaning in, held, and lifted clear.
fn fend_off(s: &Skeleton) -> AnimationClip {
    let secs = FEND_OFF_SECS;
    let k = |t: f32| t / secs;
    // Held with its head out ahead above the water before it goes down onto the hull.
    let ready_head = Vec3::new(-0.05, 0.35, -1.75);
    let set = |t: f32, head: Vec3, lift: Vec3| {
        let (l, r, dir) = hook_fists(head, 1.55, 0.5, lift);
        (on_shaft(t, l, dir, false), on_shaft(t, r, dir, true))
    };
    let mut left = vec![at(0.0, REST_L)];
    let mut right = vec![at(0.0, REST_R)];
    for (t, head, lift) in [
        (0.4, ready_head, Vec3::ZERO),
        (0.95, BOAT_HULL_AT, Vec3::ZERO),
        // The push: the hands drive the hook on down its own line, the boat giving way.
        (FENDED_AT, BOAT_HULL_AT + PUSHED, Vec3::ZERO),
        (1.75, BOAT_HULL_AT + PUSHED, Vec3::ZERO),
        (2.2, ready_head + Vec3::Y * 0.2, Vec3::ZERO),
    ] {
        let (l, r) = set(t, head, lift);
        left.push(l);
        right.push(r);
    }
    left.push(at(secs, REST_L));
    right.push(at(secs, REST_R));
    reach(
        s,
        FEND_OFF_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            fending(k(0.4), 0.0),
            fending(k(0.95), 0.2),
            fending(k(FENDED_AT), 1.0),
            fending(k(1.75), 0.9),
            fending(k(2.2), 0.0),
            stand(1.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.7, 0.2), Vec3::new(0.7, -0.7, 0.2)],
        &ALL,
    )
    .with_event(k(FENDED_AT), "fended", Some("hand_l"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, move |ph| {
        let t = ph * secs;
        if (0.3..2.4).contains(&t) { 1.0 } else { 0.3 }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fists_hold_the_rope_and_the_hook_along_their_thumbs() {
        let w = coil_held(0.0, COIL_AT);
        let thumb = w.3.cross(w.2);
        assert!(thumb.dot(COIL_THUMB.normalize()) > 0.99, "{thumb}");
        let (l, r, dir) = hook_fists(BOAT_HULL_AT, 1.55, 0.5, Vec3::ZERO);
        let wl = on_shaft(0.0, l, dir, false);
        let wr = on_shaft(0.0, r, dir, true);
        assert!(wl.3.cross(wl.2).dot(dir) > 0.99);
        assert!(wr.2.cross(wr.3).dot(dir) > 0.99);
        // The upper fist is above the lower, both within reach of the shoulders.
        assert!(r.y > l.y + 0.3 && r.y < 1.5 && l.y > 0.75, "{l} {r}");
        const { assert!(COIL_SPLIT_AT < LINE_THROWN_AT && LINE_THROWN_AT < THROW_LINE_SECS) };
        const { assert!(MADE_FAST_AT < MAKE_FAST_SECS && FENDED_AT < FEND_OFF_SECS) };
    }
}
