//! Work on the quay ([`crate::build::humanoid`]'s coiling, line throwing, making fast and
//! fending off): the game's `coil_rope` param and its `throw_line`, `make_fast` and `fend_off`
//! triggers.
//!
//! * `coil_rope` (0..1) eases [`COILING`]; the coil hangs from the left fist and the rope runs
//!   from the right down to the ground ahead while it is on.
//! * `throw_line` heaves half the coil out [`THROW_REACH`] ahead (the game's [`LINE_REACH`]
//!   param, m, says otherwise when set), landing [`LINE_LANDS_BELOW`] under the feet (on a
//!   boat's deck below the quay; [`LINE_SIDE`] and [`LINE_DROP`] move it). The line flies out
//!   from the release, settles, and lies from the left fist (which keeps the rest of the coil)
//!   to where it landed until a `make_fast`, another `throw_line`, or `coil_rope` comes on.
//! * `make_fast` is a squat at a bollard [`crate::build::humanoid::BOLLARD_AHEAD`] ahead: the
//!   game draws the mooring rope and its turns (event `made_fast`).
//! * `fend_off` draws the boat hook in both hands while it plays.

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::build::humanoid::{
    COIL_LOOPS, COIL_RADIUS, COIL_ROPE, COIL_SPLIT_AT, COILING, FEND_OFF_CLIP, FEND_OFF_SECS,
    HOOK_BUTT, HOOK_LENGTH, LINE_THROWN_AT, MAKE_FAST_CLIP, THROW_LINE_CLIP,
};
use crate::crafts::eased;

/// How far ahead a thrown line lands unless the game's [`LINE_REACH`] says (m).
pub const THROW_REACH: f32 = 4.5;
/// The game's param: how far ahead the line lands (m; 0 for [`THROW_REACH`]).
pub const LINE_REACH: &str = "throw_reach";
/// How far below the thrower's feet the line lands (m).
pub const LINE_LANDS_BELOW: f32 = 0.6;
/// The game's params: how far to the right the line lands (m), and how far below the feet
/// (m; 0 for [`LINE_LANDS_BELOW`], a little above 0 for level ground). The game may change
/// them, and [`LINE_REACH`], each step to keep the line's end on a boat that moves.
pub const LINE_SIDE: &str = "throw_side";
pub const LINE_DROP: &str = "throw_drop";
/// This module's: the coil in the hands, the boat hook in the hands (0 or 1).
pub const COIL_IN_HAND: &str = "coil_in_hand";
pub const HOOK_IN_HAND: &str = "hook_in_hand";
/// How long since a `throw_line` began plus 1 (s; 0 when no line is out), this module's.
pub const THROW_T: &str = "throw_t";
/// How long a `fend_off` has run plus 1 (s; 0 when none is playing), this module's.
pub const FEND_T: &str = "fend_t";
/// The thrown line is drawn in this many straight pieces.
pub const LINE_SEGMENTS: usize = 18;
/// The line's flight from the hand to where it lands, and its settling after (s).
const LINE_FLIGHT: f32 = 0.8;
const LINE_SETTLE: f32 = 0.7;
/// How high over the straight way the thrown loops arc at the most (m).
const THROW_APEX: f32 = 1.1;
/// While a `fend_off` plays, when the hook is in both hands (s).
const HOOK_HELD: [f32; 2] = [0.32, 2.3];
/// Where the coiler's rope reaches the ground ahead from the right fist (m, model space).
pub const ROPE_TO: Vec3 = Vec3::new(0.3, 0.02, -1.3);

/// Play the line throwing, the making fast and the fending off on the game's triggers.
pub(crate) fn play_quay(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &mut AnimationParams)>,
) {
    for t in triggers.read() {
        let clip = match t.name.as_str() {
            "throw_line" => THROW_LINE_CLIP,
            "make_fast" => MAKE_FAST_CLIP,
            "fend_off" => FEND_OFF_CLIP,
            _ => continue,
        };
        let Ok((mut animator, mut params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        match clip {
            THROW_LINE_CLIP => params.set(THROW_T, 1.0),
            MAKE_FAST_CLIP => params.set(THROW_T, 0.0),
            _ => params.set(FEND_T, 1.0),
        }
        if let Some(clip) = library.clip(clip) {
            animator.play_over(clip, 0.25, 0.35);
        }
    }
}

/// How long since the line's `throw_line` began, while a line is out.
pub(crate) fn throw_clock(params: &AnimationParams) -> Option<f32> {
    let v = params.get(THROW_T);
    (v > 0.0).then_some(v - 1.0)
}

/// Run the clocks, ease the coiling and say what is in the hands.
pub(crate) fn ease_quay(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    const PARAMS: [&str; 6] = [
        COIL_ROPE,
        COILING,
        THROW_T,
        FEND_T,
        COIL_IN_HAND,
        HOOK_IN_HAND,
    ];
    for (mut params, local) in &mut q {
        if PARAMS.iter().all(|&p| params.get(p) == 0.0) {
            continue;
        }
        let dt = time.delta_for(local);
        let want = params.get(COIL_ROPE).clamp(0.0, 1.0);
        let now = params.get(COILING);
        if want != now {
            params.set(COILING, eased(now, want, dt));
        }
        if want > 0.5 {
            params.set(THROW_T, 0.0);
        } else if let Some(t) = throw_clock(&params) {
            params.set(THROW_T, (t + dt).min(600.0) + 1.0);
        }
        let v = params.get(FEND_T);
        if v > 0.0 {
            let t = v - 1.0 + dt;
            params.set(FEND_T, if t < FEND_OFF_SECS { t + 1.0 } else { 0.0 });
        }
        let (coil, hook) = in_hand(&params);
        for (name, on) in [(COIL_IN_HAND, coil), (HOOK_IN_HAND, hook)] {
            let v = if on { 1.0 } else { 0.0 };
            if params.get(name) != v {
                params.set(name, v);
            }
        }
    }
}

/// Whether the coil and the boat hook are in the hands.
pub(crate) fn in_hand(params: &AnimationParams) -> (bool, bool) {
    let fend = params.get(FEND_T) - 1.0;
    let hook = (HOOK_HELD[0]..HOOK_HELD[1]).contains(&fend);
    let coil = params.get(COILING) > 0.5 || throw_clock(params).is_some();
    (coil, hook)
}

/// A coil loop's radius (they differ a little).
pub(crate) fn loop_radius(k: usize) -> f32 {
    COIL_RADIUS * [1.0, 0.94, 1.04, 0.97, 1.02, 0.92][k % 6]
}

/// Which fist coil loop `k` hangs from (true: the right), or None once it has been thrown.
pub(crate) fn loop_hand(k: usize, params: &AnimationParams) -> Option<bool> {
    let upper = k >= COIL_LOOPS / 2;
    match throw_clock(params) {
        Some(t) if upper && t >= LINE_THROWN_AT => None,
        Some(t) => Some(upper && t >= COIL_SPLIT_AT),
        None => Some(false),
    }
}

/// Coil loop `k` hanging plumb from a fist at `fist` with the rope running through it along
/// `thumb`: its middle and the turn that takes a torus's axis (+Y) square to its ring.
pub(crate) fn coil_loop(k: usize, fist: Vec3, thumb: Vec3) -> (Vec3, Quat) {
    let a = Vec3::new(thumb.x, 0.0, thumb.z).normalize_or(Vec3::X);
    let n = a.cross(Vec3::Y);
    let off = (k as f32 - (COIL_LOOPS as f32 - 1.0) * 0.5) * 0.016;
    let swing = [0.0, 0.06, -0.05, 0.03, -0.07, 0.05][k % 6];
    let r = loop_radius(k);
    let hang = Quat::from_axis_angle(a, swing);
    let mid = fist + a * off + hang * (Vec3::NEG_Y * (r * 0.96));
    (mid, hang * Quat::from_rotation_arc(Vec3::Y, n))
}

/// A point `u` (0 at the right fist, 1 on the ground ahead) along the coiler's rope, hanging
/// in a slack curve that never goes through the ground (model space).
pub(crate) fn rope_tail(u: f32, fist_r: Vec3) -> Vec3 {
    let p = fist_r.lerp(ROPE_TO, u) - Vec3::Y * (0.5 * fist_r.y * 4.0 * u * (1.0 - u));
    Vec3::new(p.x, p.y.max(ROPE_TO.y), p.z)
}

/// Where the thrown line lands (model space).
pub(crate) fn line_lands(params: &AnimationParams) -> Vec3 {
    let reach = params.get(LINE_REACH);
    let reach = if reach > 0.5 { reach } else { THROW_REACH };
    let drop = params.get(LINE_DROP);
    let drop = if drop != 0.0 { drop } else { LINE_LANDS_BELOW };
    Vec3::new(0.15 + params.get(LINE_SIDE), -drop, -reach)
}

/// A point `u` (0 at the left fist, 1 at its far end) along the thrown line, `t` s after it
/// was let go, landing at `lands` (model space).
pub(crate) fn line_point(u: f32, fist_l: Vec3, t: f32, lands: Vec3) -> Vec3 {
    let from = fist_l + Vec3::new(0.33, 0.3, -0.32);
    let p = (t / LINE_FLIGHT).clamp(0.0, 1.0);
    let flight = |s: f32| from.lerp(lands, s) + Vec3::Y * (4.0 * s * (1.0 - s) * THROW_APEX);
    let flying = flight(u * p) + (fist_l - from) * (1.0 - u);
    let b = ((t - LINE_FLIGHT) / LINE_SETTLE).clamp(0.0, 1.0);
    if b <= 0.0 {
        return flying;
    }
    let b = b * b * (3.0 - 2.0 * b);
    let sag = 0.06 * fist_l.distance(lands);
    let lying = fist_l.lerp(lands, u) - Vec3::Y * (sag * 4.0 * u * (1.0 - u));
    flying.lerp(lying, b)
}

/// The boat hook from the fists (model space): its butt, its head and its way (butt to head).
pub(crate) fn hook_line(fist_r: Vec3, fist_l: Vec3) -> (Vec3, Vec3, Vec3) {
    let dir = (fist_l - fist_r).normalize_or(Vec3::NEG_Z);
    let butt = fist_r - dir * HOOK_BUTT;
    (butt, butt + dir * HOOK_LENGTH, dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_the_coil_goes_with_the_throw_and_the_line_lands_ahead() {
        let mut p = AnimationParams::default();
        assert_eq!(loop_hand(COIL_LOOPS - 1, &p), Some(false));
        p.set(THROW_T, 1.0 + COIL_SPLIT_AT + 0.1);
        assert_eq!(loop_hand(COIL_LOOPS - 1, &p), Some(true));
        assert_eq!(loop_hand(0, &p), Some(false));
        p.set(THROW_T, 1.0 + LINE_THROWN_AT + 0.1);
        assert_eq!(loop_hand(COIL_LOOPS - 1, &p), None);
        assert_eq!(loop_hand(0, &p), Some(false));
        let fist = Vec3::new(-0.2, 0.9, -0.1);
        let lands = line_lands(&p);
        assert!(line_point(0.0, fist, 0.3, lands).distance(fist) < 1e-4);
        assert!(line_point(1.0, fist, 5.0, lands).distance(lands) < 1e-4);
        // In flight it arcs above the straight way.
        assert!(line_point(0.5, fist, 0.5, lands).y > fist.y);
        p.set(LINE_REACH, 7.0);
        assert_eq!(line_lands(&p).z, -7.0);
        p.set(LINE_SIDE, -1.0);
        p.set(LINE_DROP, 0.01);
        assert!(line_lands(&p).distance(Vec3::new(-0.85, -0.01, -7.0)) < 1e-5);
    }

    #[test]
    fn the_hook_runs_from_the_upper_fist_through_the_lower() {
        let (butt, head, dir) = hook_line(Vec3::new(0.1, 1.4, -0.2), Vec3::new(0.05, 0.95, -0.45));
        assert!(head.y < 0.0 && butt.y > 1.4 && dir.y < -0.8);
        let (_, rot) = coil_loop(0, Vec3::ZERO, Vec3::X);
        // The ring stands upright under the fist.
        assert!((rot * Vec3::Y).y.abs() < 0.1);
    }
}
