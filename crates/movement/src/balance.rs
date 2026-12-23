//! Lines to walk with balance: beams, railings, tightropes, branches (Tomb Raider's rope walks,
//! Assassin's Creed's beams).
//!
//! - **Getting on**: a targeted leap (a rope at the head over a crow's nest), falling onto
//!   the line within [`CAPTURE`] of it, or walking onto it where it leaves the floor: from
//!   its end at a roof's edge (a step beside it will do), or where a rope made fast in a
//!   roof comes up out of the slope.
//! - **Walking**: the stick along the line walks it; across does nothing. The speed is
//!   capped by how narrow it is ([`speed_cap`]): a beam is run, a railing walked briskly, a
//!   rope stepped carefully (sprint held a little faster).
//! - **Balance**: an inverted pendulum ([`LineWalk::lean`]) disturbed by speed, landing and
//!   how narrow the line is, kept up by an automatic controller (research §5: cosmetic by
//!   default): the arms go out and correct, the hips counter the lean.
//! - **The line moves**: a cable or a branch gives under the walker and bounces on landing
//!   ([`LineWalk::load`]), the cable sagging where the walker stands.
//! - **Exits**: jump leaps (to a target, or on along the line), crouch drops to hang from it
//!   (a bar: see [`crate::bar`]), walking off an end onto ground steps off, off an end over a
//!   floor (a crow's nest under the mast the rope is made fast to) steps down onto it, and
//!   on into a house the rope is made fast in steps up onto its roof, pulls up onto it or
//!   takes hold of its wall.

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::LocomotionMode;

use crate::impact::ImpactKind;
use crate::locomotion::{Body, Outputs, Probe};
use crate::mover::{Mover, flat};
use crate::profile::MovementProfile;
use crate::traverse::{Element, ElementKind, Input, follow, nearest_on_segment};

/// Falling onto a line within this of it (horizontally) lands on it, m.
pub const CAPTURE: f32 = 0.4;
/// How quickly the walking speed changes, m/s².
const ACCEL: f32 = 9.0;
/// A line is stepped onto from the floor its end is made fast to from this far beside the
/// end, m.
const STEP_ON: f32 = 0.6;
/// A line that leaves the floor is walked onto from this far beside it, m.
const BESIDE: f32 = 0.3;
/// Walking a line into a wall or a roof's edge, the walker deals with it from this far
/// before the body touches it, m.
const MET: f32 = 0.25;
/// ... when the line goes on this far into it, m.
const MET_DEEP: f32 = 0.4;
/// Walking off the end of a line steps down onto a floor up to this far below it, m.
const STEP_DOWN: f32 = 2.4;
/// A free run leaps off a line with its stick this much or less along it (of 1).
const FREE_ACROSS: f32 = 0.5;
/// How long the stick is held so before the leap, s.
const FREE_OFF_SECS: f32 = 0.25;
/// A free run this near the end it walks toward, m, with its stick turned off the line and
/// not straight back, stops and looks that way for the next line from there.
const TURN_NEAR: f32 = 2.0;
/// The stick's part against the way walked from which it says back along the line.
const TURN_BACK: f32 = 0.9;
/// How long a step down off the end is not steered by a stick that points another way, s.
const STEP_DOWN_SECS: f32 = 0.8;
/// `LineWalk::off` of one who looked that way and found nothing: back along the line.
const LOOKED: f32 = -1.0;
/// `LineWalk::off` of one who found nothing that way but a floor under the end: on to it.
const TO_THE_END: f32 = -2.0;

/// Fastest along a line of this kind and width (sprint held: `sprint`), m/s.
pub fn speed_cap(kind: ElementKind, width: f32, sprint: bool) -> f32 {
    match kind {
        ElementKind::Tightrope => {
            if sprint {
                3.5
            } else {
                2.0
            }
        }
        ElementKind::Branch => 3.0,
        _ if width >= 0.25 => {
            if sprint {
                6.5
            } else {
                5.0
            }
        }
        _ => {
            if sprint {
                4.5
            } else {
                3.5
            }
        }
    }
}

/// How hard a line of this kind is to balance on, 0 (a wide beam) .. 1 (a rope).
pub fn narrowness(kind: ElementKind, width: f32) -> f32 {
    match kind {
        ElementKind::Tightrope => 1.0,
        ElementKind::Branch => 0.6,
        _ => (1.0 - (width - 0.05) / 0.3).clamp(0.0, 0.8),
    }
}

/// Walking a line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineWalk {
    pub element: Entity,
    /// The feet this far along from the line's `a` end, m.
    pub s: f32,
    /// Speed along it, m/s (+ toward `b`).
    pub speed: f32,
    /// The body's lean, rad (+ toward the right of `a`→`b`), and its rate.
    pub lean: f32,
    pub lean_v: f32,
    /// How far the line is pressed down under the feet beyond its rest sag, m, and how fast.
    pub load: f32,
    pub load_v: f32,
    pub secs: f32,
    /// Narrowness 0..1 (see [`narrowness`]).
    pub narrow: f32,
    /// The way the walker faces along the line (+1 toward `b`).
    pub heading: f32,
    /// How long a free run has been held that the line does not take the way its stick
    /// points, s.
    pub off: f32,
}

impl LineWalk {
    /// Where the feet are on `e`.
    pub fn feet(&self, e: &Element, up: Vec3) -> DVec3 {
        e.top_at(self.s, e.rest_sag(self.s) + self.load, up)
    }
}

/// Lands on the line `e`, `s` m along it.
pub(crate) fn land(
    m: &mut Mover,
    b: &Body,
    e: &Element,
    s: f32,
    v: Vec3,
    out: &mut Outputs,
) -> Vec3 {
    let up = b.up;
    let dir = e.dir(Vec3::X);
    let along = v.dot(dir);
    let narrow = narrowness(e.kind, e.width);
    let heading = if along.abs() > 0.5 {
        along.signum()
    } else if m.facing.dot(dir) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let down = (-v.dot(up)).max(0.0);
    // Landing tips the body a little (the side it came from) and presses the line down.
    let right = dir.cross(up);
    let lean_v = -v.dot(right) * 0.4 + if down > 2.0 { 0.15 * narrow } else { 0.0 };
    let gives = matches!(e.kind, ElementKind::Tightrope | ElementKind::Branch);
    m.leave_elements();
    m.line = Some(LineWalk {
        element: e.entity,
        s: s.clamp(0.0, e.length()),
        speed: along.clamp(-3.0, 3.0),
        lean: 0.0,
        lean_v,
        load: 0.0,
        load_v: if gives { down * 0.09 } else { 0.0 },
        secs: 0.0,
        narrow,
        heading,
        off: 0.0,
    });
    m.air_secs = 0.0;
    m.fall_speed = 0.0;
    m.grounded = true;
    m.air_jumps_left = 0;
    m.set_mode(LocomotionMode::Walk);
    out.trigger(b.entity, "line_land");
    out.impact(
        b.entity,
        ImpactKind::Perch,
        e.at(s),
        up,
        down.max(v.length() * 0.3),
    );
    dir * along.clamp(-3.0, 3.0)
}

/// Falling onto a line under the feet, or walking onto one from its end, gets on it.
pub(crate) fn capture(
    m: &mut Mover,
    b: &Body,
    probe: &Probe,
    v: Vec3,
    wish: Vec3,
    grounded: bool,
    out: &mut Outputs,
) -> Option<Vec3> {
    let up = b.up;
    let feet = b.feet();
    if !grounded && v.dot(up) > 0.5 {
        return None;
    }
    for e in probe.elements_near(feet, 1.2) {
        if !e.kind.is_walkable_line() || Some(e.entity) == m.elem_last {
            continue;
        }
        let (on, t) = nearest_on_segment(e.a, e.b, feet);
        let len = e.length();
        let s = t * len;
        let top = e.top_at(s, e.rest_sag(s), up);
        let d = (feet - top).as_vec3();
        let above = d.dot(up);
        let side = flat(d, up).length();
        let _ = on;
        if grounded {
            // Walking onto it where it leaves the floor walked (from its end at a roof's
            // edge, or where a rope made fast in a roof comes up out of the slope): in line
            // with it or a step beside its end, going out along it, the floor falling away
            // under it a step on.
            let dir = e.dir(Vec3::X);
            let along = flat(wish, up).dot(dir);
            let at_end = (s < 0.6 && along > 0.0) || (s > len - 0.6 && along < 0.0);
            let leaves = || {
                let ahead = s + along.signum() * 1.0f32.min(len * 0.5);
                let at = e.top_at(ahead, e.rest_sag(ahead), up);
                probe.ray(at + (up * 0.3).as_dvec3(), -up, 0.9).is_none()
            };
            if above.abs() < 0.35
                && along.abs() > 0.7
                && (side < BESIDE || (at_end && side < STEP_ON))
                && leaves()
            {
                return Some(land(m, b, &e, s, flat(v, up), out));
            }
        } else if side < CAPTURE && (-0.25..0.5).contains(&above) {
            // (One who has just stepped down off a line's end is not put on the next line
            // made fast to the same post.)
            if m.grab_cooldown > 0.0 && (s < 0.6 || s > len - 0.6) {
                continue;
            }
            return Some(land(m, b, &e, s, v, out));
        }
    }
    None
}

/// Whether there is a floor to stand on a step down from `at` (a rope made fast over a
/// crow's nest, a beam let into a wall over a gallery).
fn floor_under(probe: &Probe, up: Vec3, at: DVec3) -> bool {
    probe
        .ray(at + (up * 0.3).as_dvec3(), -up, STEP_DOWN + 0.3)
        .is_some_and(|h| h.normal.dot(up) > 0.7)
}

/// One step on the line walked.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    input: &Input,
    v: Vec3,
    dt: f32,
    out: &mut Outputs,
) -> Vec3 {
    let up = b.up;
    let Some(mut w) = m.line else {
        return v;
    };
    let Some(e) = probe.element(w.element) else {
        crate::traverse::let_go(m, None, 0.0);
        return v;
    };
    w.secs += dt;
    let dir = e.dir(Vec3::X);
    let len = e.length();
    let moving = dir * w.speed;
    if input.knocked || w.lean.abs() > 0.6 {
        // Knocked or toppled: fall off (the ledge and bar catches may save it).
        crate::traverse::let_go(m, Some(w.element), 0.5);
        out.trigger(b.entity, "let_go");
        return moving + dir.cross(up) * w.lean.signum() * 1.5;
    }
    if input.jump_pressed {
        // Without a target: on along the line (or the way the stick says).
        let ahead = if input.wish.length() > 0.3 {
            input.wish.normalize()
        } else {
            dir * w.heading
        };
        let fallback =
            ahead * w.speed.abs().max(p.run_speed * 0.7) + up * p.jump_speed(p.jump_height, b.g);
        return crate::target::jump_off(
            m,
            p,
            b,
            probe,
            input,
            Some(w.element),
            moving,
            fallback,
            out,
        );
    }
    if input.crouch_pressed && w.secs > 0.2 {
        // Drop to hang from it.
        out.trigger(b.entity, "drop_hang");
        let s = w.s;
        return crate::bar::catch(m, b, &e, s, moving, out);
    }
    // Walk along it: only the stick's part along the line counts.
    let push = flat(input.wish, up).dot(dir);
    // A free run (sprint and jump held) that the line does not take the way its stick
    // points, the stick across it or its end reached with nothing to step off onto: a leap
    // off it at what is that way, an element or a floor to land on. With nothing there it
    // stays on the line.
    let ended = w.speed == 0.0 && ((w.s <= 0.0 && push < -0.5) || (w.s >= len && push > 0.5));
    let held = p.free_run
        && input.jump
        && input.sprint
        && !input.crouch
        && flat(input.wish, up).length() > 0.3;
    // Near the end walked toward, the stick turned off the line but not straight back: it
    // asks for what leaves that way from there (the next rope from the same mast). The
    // walker stops and leaps at it; with nothing there the stick's part along the line
    // counts again and it walks back; unless there is a floor under the end (a mast's nest):
    // then it walks on to the end and steps down, to go on that way from there.
    let left = if w.heading > 0.0 { len - w.s } else { w.s };
    let against = -push * w.heading;
    let turned = held && left < TURN_NEAR && (FREE_ACROSS..TURN_BACK).contains(&against);
    let free = held && (push.abs() < FREE_ACROSS || ended || turned);
    w.off = match free {
        false => 0.0,
        true if w.off < 0.0 => w.off,
        true => w.off + dt,
    };
    if w.off >= FREE_OFF_SECS && w.secs > 0.3 {
        w.off = 0.0;
        if let Some(l) = crate::freerun::off_line(m, p, b, probe, input, w.element, moving, !turned)
        {
            crate::traverse::let_go(m, Some(w.element), 0.35);
            m.jump_buffer = 0.0;
            out.impact(b.entity, ImpactKind::Launch, b.feet(), up, 0.0);
            return crate::target::launch(m, b, l, out);
        }
        if turned {
            let end = if w.heading > 0.0 { e.b } else { e.a };
            let beyond = end + (dir * w.heading * 0.4).as_dvec3();
            w.off = if floor_under(probe, up, beyond) {
                TO_THE_END
            } else {
                LOOKED
            };
        }
    }
    let on = turned && w.off < (LOOKED + TO_THE_END) * 0.5;
    let cap = speed_cap(e.kind, e.width, input.sprint);
    let want = if turned && w.off >= 0.0 {
        0.0
    } else if on {
        cap * w.heading
    } else if push.abs() > 0.2 {
        cap * push.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    w.speed += (want - w.speed).clamp(-ACCEL * dt, ACCEL * dt);
    if w.speed.abs() > 0.3 {
        w.heading = w.speed.signum();
    }
    // The line runs into something (the house it is made fast in, a wall under the eaves):
    // one who walks on into it steps onto what is over it, pulls up onto it or takes hold
    // of it; a roof met with the feet is walked.
    if push * w.speed.signum() > 0.5 && w.speed.abs() > 0.3 && w.secs > 0.3 {
        let toward = flat(dir * w.speed.signum(), up).normalize_or_zero();
        let look = b.radius + MET;
        let left = if w.speed > 0.0 { len - w.s } else { w.s };
        let met = [0.25 - b.height * 0.5, 0.0, b.height * 0.5 - 0.2]
            .into_iter()
            .filter_map(|h| Some((h, probe.ray(b.pos + (up * h).as_dvec3(), toward, look)?)))
            .filter(|(_, h)| h.distance > 0.0 && h.normal.dot(toward) < -0.2)
            // (Not the post the line is made fast to at its end: there it is stepped off.)
            .filter(|(_, h)| h.distance + MET_DEEP < left)
            .min_by(|a, c| a.1.distance.total_cmp(&c.1.distance));
        if let Some((height, hit)) = met {
            let floor = if probe.built(&hit) {
                p.max_slope_deg.to_radians().cos() + 0.007
            } else {
                b.stands()
            };
            let (line, last, cooldown) = (m.line, m.elem_last, m.elem_cooldown);
            crate::traverse::let_go(m, Some(w.element), 0.6);
            if hit.normal.dot(up) >= floor && height < 0.0 {
                m.set_mode(LocomotionMode::Walk);
                return moving;
            }
            m.grab_cooldown = 0.0;
            if let Some(v) = crate::locomotion::onto_met(m, p, b, probe, &hit, toward, moving, out)
            {
                out.trigger(b.entity, "step_off");
                return v;
            }
            // Nothing to be had of it: stopped before it, still on the line.
            (m.line, m.elem_last, m.elem_cooldown) = (line, last, cooldown);
            m.set_mode(LocomotionMode::Walk);
            w.speed = 0.0;
        }
    }
    w.s += w.speed * dt;
    if w.s < 0.0 || w.s > len {
        // Off an end: onto ground there, else stop at the end.
        let end = if w.s < 0.0 { e.a } else { e.b };
        let beyond = end + (dir * w.speed.signum() * 0.4).as_dvec3();
        // (A step past the end, or right behind it: the short board a rope is made fast
        // over, with a roof too steep to stand on behind it.)
        let ground = [0.4, 0.15].into_iter().any(|d| {
            let at = end + (dir * w.speed.signum() * d + up * 0.5).as_dvec3();
            probe
                .ray(at, -up, 1.0)
                .is_some_and(|h| h.normal.dot(up) > 0.7)
        });
        if ground {
            crate::traverse::let_go(m, Some(w.element), 0.6);
            m.set_mode(LocomotionMode::Walk);
            return moving;
        }
        // A free run goes on from the end at what is the way its stick points (the next
        // rope from the same mast, over the mast's top), before a step down to the floor
        // under the end.
        if held
            && push * w.speed.signum() > 0.5
            && let Some(l) =
                crate::freerun::off_line(m, p, b, probe, input, w.element, moving, false)
        {
            crate::traverse::let_go(m, Some(w.element), 0.35);
            m.jump_buffer = 0.0;
            out.impact(b.entity, ImpactKind::Launch, b.feet(), up, 0.0);
            return crate::target::launch(m, b, l, out);
        }
        // A floor a step down from the end (a rope made fast over a crow's nest, a beam
        // let into a wall over a gallery): step off down onto it, still asked to go on.
        let ahead = floor_under(probe, up, beyond);
        let under = floor_under(probe, up, b.feet());
        if (on || push * w.speed.signum() > 0.5) && (ahead || under) {
            crate::traverse::let_go(m, Some(w.element), 0.8);
            // (Down onto the floor, not onto whatever the line is made fast to.)
            m.grab_cooldown = m.grab_cooldown.max(0.5);
            out.trigger(b.entity, "step_down");
            if on {
                // (The stick points another way: it does not steer the step past the floor.)
                m.drop_held = STEP_DOWN_SECS;
            }
            return if ahead && !(on && under) {
                dir * w.speed.signum() * 1.5
            } else {
                Vec3::ZERO
            };
        }
        w.s = w.s.clamp(0.0, len);
        w.speed = 0.0;
        if on {
            w.off = LOOKED;
        }
    }
    // Balance: an inverted pendulum pushed about by speed and the line, held up by an
    // automatic controller.
    let t = w.secs;
    let noise = ((t * 2.3).sin() * 0.6 + (t * 3.7 + 1.3).sin() * 0.4) * (0.4 + w.speed.abs() * 0.5);
    let acc = 6.0 * w.lean + noise * (0.5 + 2.5 * w.narrow) - 28.0 * w.lean - 7.0 * w.lean_v;
    w.lean_v += acc * dt;
    w.lean += w.lean_v * dt;
    // A cable or a branch gives under the weight (more mid-span, at a branch's tip) and
    // bounces.
    let gives = matches!(e.kind, ElementKind::Tightrope | ElementKind::Branch);
    if gives {
        let u = (w.s / len.max(0.1)).clamp(0.0, 1.0);
        let rest = match e.kind {
            ElementKind::Branch => 0.2 * u * u,
            _ => 0.22 * 4.0 * u * (1.0 - u),
        };
        let step = (w.secs * 6.0).sin() * 0.01 * w.speed.abs();
        let a = -80.0 * (w.load - rest - step) - 2.0 * 0.22 * 9.0 * w.load_v;
        w.load_v += a * dt;
        w.load += w.load_v * dt;
    }
    m.line = Some(w);
    m.trav_face = Some(dir * w.heading);
    m.grounded = true;
    m.air_secs = 0.0;
    m.set_mode(if w.speed.abs() > 3.6 {
        LocomotionMode::Run
    } else if w.speed.abs() > 0.2 {
        LocomotionMode::Walk
    } else {
        LocomotionMode::Idle
    });
    if (w.secs * w.speed.abs() / 0.55).fract() < (w.speed.abs() * dt / 0.55) {
        out.trigger(b.entity, "line_step");
    }
    let want = w.feet(&e, up) + (up * b.height * 0.5).as_dvec3();
    let moving = dir * w.speed + up * -w.load_v;
    follow(b.pos, want, moving, 6.0, dt)
}
