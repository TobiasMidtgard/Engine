//! Ladders: anything with a [`Climbable`](engine_world::locomotion::Climbable), placed by any
//! module (a ladder prop, rungs up a tower or a ship's side, a hatch). A `Climbable` is a climb
//! line: where a climber's feet are on its lowest and top rungs, which way the climber faces
//! and where it steps off at the top.
//!
//! * **Getting on.** Walking into the bottom of the line toward the ladder grabs it, and so
//!   does jumping or falling into it anywhere along it. Walking back over the top toward the
//!   ladder, from its exit, grabs it at the top (the climber turns to face it). Grabbing gives
//!   the air jump back.
//! * **Climbing.** Forward climbs and back climbs down (the [`MoveIntent`] direction against the
//!   way the ladder faces) at the profile's
//!   [`ladder_speed`](MovementProfile::ladder_speed), half as fast again sprinting. Holding
//!   crouch slides down with the hands and feet on the rails.
//! * **Getting off.** Climbing past the top rung steps over onto the exit (a short mantle);
//!   climbing below the lowest rung, or onto the ground, steps off. Jump kicks off backward,
//!   steered sideways by the stick; a dash or a hard hit throws the climber off. A ladder whose
//!   component goes (shot away, say) drops its climbers.
//!
//! The body is held on the line, so it moves and turns with the ladder's entity (a ladder on
//! a moving ship carries its climber). A rung [`GroundContact`](engine_world::GroundContact)
//! goes out every [`RUNG`] climbed, on the ladder's collider surface (else metal), so audio
//! can ring the rungs.
//!
//! [`MoveIntent`]: engine_world::locomotion::MoveIntent

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::locomotion::ClimbLine;
use engine_world::{ContactKind, GroundContact, LocomotionMode};

use crate::locomotion::{Body, Outputs, Probe};
use crate::mover::{Ladder, Mantle, Mover, flat};
use crate::profile::MovementProfile;

/// A fall caught this low on a ladder, m up it, is stopped by the catch.
const CAUGHT_LOW: f32 = 0.8;

/// Rung spacing the climb is counted in (rung contacts, the hands and feet of the demo's
/// fighters), m.
pub const RUNG: f32 = 0.3;
/// Rungs are this far in front of the climb line (toward the ladder), m.
pub const RUNG_AHEAD: f32 = 0.2;
/// Grabbing: how far in front of the climb line the capsule's front may be, m.
const GRAB_FRONT: f32 = 0.3;
/// Grabbing: how far past the line (into the ladder) the feet may be, m.
const GRAB_BEHIND: f32 = 0.3;
/// Grabbing: how far beyond the ladder's half width the body may be to the side, m.
const GRAB_SIDE: f32 = 0.15;
/// A free run (sprint and jump held) grabs an upright ladder from this much further to its
/// side, m (a stride across onto it), from this far in front of it, m, ...
const FREE_SIDE: f32 = 0.8;
const FREE_FRONT: f32 = 0.6;
/// ... and run at from its side, along its wall: the stick within 60 degrees of the way to
/// it, and not out from its wall by more than this (the cosine against the way it faces).
const FREE_AT: f32 = 0.5;
const FREE_OUT: f32 = -0.2;
/// A ladder is upright that rises this much of its length.
pub(crate) const UPRIGHT: f32 = 0.94;
/// A net is climbed no nearer its edge than this, m, ...
const NET_EDGE: f32 = 0.3;
/// ... and along it with the stick this fast, m/s.
const NET_SPEED: f32 = 1.6;
/// Something over the head: a way up round it is looked for this far to either side on a
/// net, m, then leaning this far out from the rungs, m (an eave, the edge of a deck) ...
const ROUND_SIDE: [f32; 16] = [
    0.15, 0.3, 0.45, 0.6, 0.75, 0.9, 1.05, 1.2, 1.35, 1.5, 1.65, 1.8, 1.95, 2.1, 2.25, 2.4,
];
const ROUND_LEAN: [f32; 2] = [0.2, 0.4];
/// A climber kept off its place on the rungs this long, s, looks for a way round what
/// keeps it off.
const KEPT_OFF_SECS: f32 = 0.6;
/// Room for a climber to go on up is looked for from this high over the feet, m.
const KNEE: f32 = 0.35;
/// Round something over one shoulder a climber hangs this far off the side of a ladder, m
/// (a deck's edge over half the rungs).
const SIDLE: f32 = 0.45;
/// The shoulders need room this far from the head's middle, m.
const SHOULDER: f32 = 0.45;
/// ... with this much clear over the head there, m. The climber goes there this fast, m/s.
const ROUND_UP: f32 = 0.8;
const ROUND_SPEED: f32 = 2.0;
/// Held back for this long with a way up by the look of it, s, the climber leans this much
/// further out, m, to no more than this, m.
const STUCK_SECS: f32 = 0.25;
const LEAN_TRY: f32 = 0.15;
const LEAN_MOST: f32 = 0.45;
/// Grabbing from the ground: the feet may be this far below the lowest rung, m (it is
/// usually a step up off the ground; a mast's is knee high over the piles it stands on).
const GRAB_BELOW: f32 = 0.75;
/// Grabbing out of the air: the feet may be this far below the lowest rung, m (the hands
/// catch it and pull up).
const AIR_GRAB_BELOW: f32 = 0.9;
/// Grabbing from the top: the feet within this of the top rung's height, m.
const TOP_GRAB: f32 = 0.35;
/// From its top a ladder is got onto at more than a run with the stick this much along the
/// way down it (the cosine: within 40 degrees; at a walk or a run within 60).
const TOP_TOWARD: f32 = 0.77;
/// How fast the climbing speed changes, m/s².
const ACCEL: f32 = 14.0;
/// Sliding down: fastest speed, m/s, and how fast it gets there, m/s².
const SLIDE_SPEED: f32 = 7.0;
const SLIDE_ACCEL: f32 = 24.0;
/// Sprinting climbs this much faster.
const SPRINT: f32 = 1.5;
/// Fastest pull onto the line after a grab (or a bump), m/s.
const SNAP_SPEED: f32 = 5.0;
/// No climbing while the body is further than this from the line across it (still being
/// pulled onto it, from the floor at the top, say), m.
const BOARDING: f32 = 0.15;
/// The ladder's own post or wall may hold the body this far short of the line, m (rungs
/// stapled to a mast: the line is at the rungs, the capsule stops at the mast).
const HELD_OFF: f32 = 0.4;
/// Held this far off the line (something is in the way): let go, m.
const TORN_OFF: f32 = 1.0;
/// Climbing up gets no further ahead of the body than this, m: with something in the way (a
/// closed hatch overhead, a beam) the climber waits on the ladder until it can move on.
const HELD_BACK: f32 = 0.1;
/// Climbing up stops with this much room over the head, m: a climber waits a rung or two below
/// a closed hatch, out of the way of whatever drops out of it when it is breached.
const HEADROOM: f32 = 0.45;
/// A hit pushing harder than this throws a climber off, m/s.
pub(crate) const KNOCKED_OFF: f32 = 5.0;
/// After letting go, no grabbing a ladder for this long, s.
const REGRAB_SECS: f32 = 0.35;
/// Kicking off: speed away from the ladder, m/s.
const KICK_SPEED: f32 = 4.0;

/// A climb line seen from a climber standing with `up` up.
#[derive(Debug, Clone, Copy)]
struct Frame {
    line: ClimbLine,
    /// Toward the ladder, horizontal unit.
    facing: Vec3,
    /// To the climber's right.
    right: Vec3,
    /// Lowest to top rung, m.
    len: f32,
}

impl Frame {
    fn new(line: ClimbLine, up: Vec3) -> Option<Self> {
        let facing = flat(line.facing, up).try_normalize()?;
        let len = (line.top - line.bottom).length() as f32;
        (len > 0.05).then_some(Self {
            line,
            facing,
            right: facing.cross(up),
            len,
        })
    }

    /// Where the feet are `climbed` meters up.
    fn feet(&self, climbed: f32) -> DVec3 {
        self.line.at((climbed / self.len) as f64)
    }

    /// Where the feet of the climber `l` are: on its rung, to the side of the middle it
    /// is at, leant out as it is.
    fn at(&self, l: &Ladder) -> DVec3 {
        self.feet(l.climbed) + (self.right * l.side - self.facing * l.lean).as_dvec3()
    }

    /// How far to either side of its middle the climb is climbed, m.
    fn room(&self) -> f32 {
        (self.line.half_width - NET_EDGE).max(0.0)
    }

    /// How far up the climb feet at `feet` are, m.
    fn climbed_at(&self, feet: DVec3) -> f32 {
        self.line.along(feet) as f32 * self.len
    }
}

/// Climbs the ladder held, or grabs one in reach. Returns the velocity to move with when the
/// character climbed (or just got off) a ladder this step; `None` leaves the step to the rest
/// of the locomotion.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    v: Vec3,
    wish: Vec3,
    held: Held,
    grounded: bool,
    dt: f32,
    out: &mut Outputs,
) -> Option<Vec3> {
    m.ladder_cooldown = (m.ladder_cooldown - dt).max(0.0);
    if grounded {
        m.ladder_last = None;
    }
    if m.ladder.is_none() {
        if !p.ladder || m.ladder_cooldown > 0.0 || m.grapple.is_some_and(|g| g.attached) {
            return None;
        }
        grab(m, p, b, probe, v, wish, held.free, grounded, out)?;
    }
    Some(climb(m, p, b, probe, v, wish, held, grounded, dt, out))
}

/// The buttons that matter on a ladder this step.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Held {
    pub jump_pressed: bool,
    pub crouch: bool,
    pub sprint: bool,
    /// Hit hard enough to be thrown off.
    pub knocked: bool,
    /// A free run is held (sprint and jump): a ladder is grabbed from further off and
    /// climbed whichever way the stick is held but back from it.
    pub free: bool,
}

/// Grabs the nearest ladder in reach. Returns `None` when there is none.
#[allow(clippy::too_many_arguments)]
fn grab(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    v: Vec3,
    wish: Vec3,
    free: bool,
    grounded: bool,
    out: &mut Outputs,
) -> Option<()> {
    let up = b.up;
    let feet = b.feet();
    let mut best: Option<(Entity, Frame, f32, f32, f32)> = None;
    for (e, line) in probe.climb_lines() {
        if m.ladder_last == Some(e) {
            continue;
        }
        let Some(f) = Frame::new(line, up) else {
            continue;
        };
        // (A free run strides across onto an upright ladder it comes by.)
        let free = free && (line.top - line.bottom).as_vec3().dot(up) > UPRIGHT * f.len;
        let (reach_side, reach_front) = if free {
            (line.half_width + FREE_SIDE, FREE_FRONT)
        } else {
            (line.half_width + GRAB_SIDE, GRAB_FRONT)
        };
        // Along the climb (from below or out of the air), walking or flying into it.
        let t = line.along(feet) as f32;
        let off = (feet - line.at(t as f64)).as_vec3();
        let (depth, side, rise) = (off.dot(f.facing), off.dot(f.right).abs(), off.dot(up));
        let at_it = free
            && wish.dot(f.facing) > FREE_OUT
            && flat(-off, up)
                .try_normalize()
                .is_some_and(|to| wish.dot(to) > FREE_AT);
        let toward = wish.dot(f.facing) > 0.5 || at_it || (!grounded && v.dot(f.facing) > 1.0);
        let below = if grounded { GRAB_BELOW } else { AIR_GRAB_BELOW };
        let height = if t <= 0.0 {
            rise >= -below
        } else {
            t < 1.0 || rise <= 0.1
        };
        // (Standing at its top there is nothing left of it to climb: rungs that end at a
        // floor are not grabbed again from that floor by walking at them.)
        let climbed_out = grounded && (line.top - feet).as_vec3().dot(up) < RUNG;
        let on_line = toward
            && height
            && !climbed_out
            && side <= reach_side
            && depth >= -(b.radius + reach_front)
            && depth <= GRAB_BEHIND;
        // From the top: on the floor by the exit, walking back to the ladder.
        let top = (feet - line.top).as_vec3();
        let exit = (line.exit - line.top).as_vec3().dot(f.facing).max(0.6);
        // (Walking at it, not sprinting past its top across it: a roof ladder askew under
        // a ridge that is run along.)
        let toward_top = if flat(v, up).length() > p.run_speed {
            TOP_TOWARD
        } else {
            0.5
        };
        let from_top = grounded
            && wish.dot(-f.facing) > toward_top
            && top.dot(f.right).abs() <= reach_side
            && (-0.1..=exit + 0.2).contains(&top.dot(f.facing))
            && top.dot(up).abs() <= TOP_GRAB
            // (Not where the floor goes on over its top, a net hung under a catwalk a
            // step in from its end: there the floor is walked.)
            && probe
                .ray(
                    line.top + (f.right * top.dot(f.right) + up * 0.3).as_dvec3(),
                    -up,
                    0.6,
                )
                .is_none_or(|h| h.entity == e);
        // (A net is as near wherever it is come at: only what is past its edge is a miss.)
        let wide = |across: f32| (across.abs() - f.room()).max(0.0);
        let (t, miss, across) = if on_line {
            (t, depth.abs() + wide(side), off.dot(f.right))
        } else if from_top {
            let across = top.dot(f.right);
            (1.0, top.dot(f.facing).abs() + wide(across), across)
        } else {
            continue;
        };
        if best.is_none_or(|(_, _, _, bm, _)| miss < bm) {
            best = Some((e, f, t, miss, across));
        }
    }
    let (e, f, t, _, across) = best?;
    // Out of the air, some of the jump's rise carries on up the ladder.
    // (A catch stops a fall where a free run holds on to climb, and at the lowest rungs,
    // which a fall carried on would be off the bottom of at once.)
    let speed = if grounded {
        0.0
    } else {
        let fall = v.dot(up).clamp(-p.ladder_speed, p.ladder_speed);
        if free || t * f.len < CAUGHT_LOW {
            fall.max(0.0)
        } else {
            fall
        }
    };
    hold(m, p, b, e, f, t, across, speed, out);
    Some(())
}

/// Takes hold of the ladder `e` with the feet `t` of the way up it and `across` m to the
/// right of its middle (as far as it is wide), climbing at `speed`.
#[allow(clippy::too_many_arguments)]
fn hold(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    e: Entity,
    f: Frame,
    t: f32,
    across: f32,
    speed: f32,
    out: &mut Outputs,
) {
    let climbed = t * f.len;
    m.ladder = Some(Ladder {
        entity: Some(e),
        t,
        climbed,
        speed,
        facing: f.facing,
        sliding: false,
        secs: 0.0,
        rung: (climbed / RUNG).round() as i32,
        side: across.clamp(-f.room(), f.room()),
        lean: 0.0,
        stuck: 0.0,
    });
    m.jump_buffer = 0.0;
    m.air_jumps_left = p.air_jumps;
    m.set_mode(LocomotionMode::Climb);
    out.trigger(b.entity, "ladder_grab");
    out.noise(b.entity, b.feet(), 4.0);
}

/// A leap flown at the ladder `e` meets it ([`crate::target::Aim::Ladder`]): the hands and
/// feet take the rungs where the body is. `false`: the ladder is gone.
pub(crate) fn catch(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    e: Entity,
    v: Vec3,
    out: &mut Outputs,
) -> bool {
    let Some(f) = probe.climb_line(e).and_then(|l| Frame::new(l, b.up)) else {
        return false;
    };
    let t = f.line.along(b.feet()) as f32;
    let across = (b.feet() - f.line.at(t as f64)).as_vec3().dot(f.right);
    let speed = v.dot(b.up).clamp(-p.ladder_speed, p.ladder_speed);
    hold(m, p, b, e, f, t, across, speed, out);
    true
}

/// Whether something other than the ladder is less than [`HEADROOM`] over the head.
fn no_headroom(probe: &Probe, b: &Body, ladder: Entity) -> bool {
    let head = b.pos + (b.up * b.height * 0.5).as_dvec3();
    probe
        .ray(head, b.up, HEADROOM)
        .is_some_and(|h| h.entity != ladder)
}

/// One step on the ladder held: get off, or climb. Returns the velocity.
#[allow(clippy::too_many_arguments)]
fn climb(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    v: Vec3,
    wish: Vec3,
    held: Held,
    grounded: bool,
    dt: f32,
    out: &mut Outputs,
) -> Vec3 {
    let up = b.up;
    let Some(mut l) = m.ladder else {
        return v;
    };
    let Some((e, f)) = l
        .entity
        .and_then(|e| Some((e, Frame::new(probe.climb_line(e)?, up)?)))
    else {
        // The ladder is gone: fall.
        let_go(m, b, out, "ladder_exit", false);
        return v;
    };
    if held.knocked {
        let_go(m, b, out, "ladder_exit", true);
        return v;
    }
    if held.jump_pressed {
        // Kick off backward, steered sideways by the stick.
        let_go(m, b, out, "jump", true);
        out.noise(b.entity, b.pos, 6.0);
        let side = wish.dot(f.right).clamp(-1.0, 1.0);
        let launch = p.jump_speed(p.wall_jump_height, b.g);
        return -f.facing * KICK_SPEED + f.right * (side * p.run_speed * 0.6) + up * launch;
    }

    // Forward climbs, back climbs down; crouch slides. Not before the body is on the line.
    let ask = wish.dot(f.facing).clamp(-1.0, 1.0);
    let ask = if ask.abs() < 0.2 { 0.0 } else { ask };
    // (A free run climbs with the stick held any way but back from the ladder.)
    let ask = if held.free && wish.length() > 0.3 && ask > -0.5 {
        1.0
    } else {
        ask
    };
    // (Rungs up a post: the post itself may hold the body a little off the line, on the
    // climber's side of it. That is on the ladder.)
    let off = flat((f.at(&l) - b.feet()).as_vec3(), up);
    let boarding =
        off.dot(f.right).abs() > BOARDING || !(-BOARDING..=HELD_OFF).contains(&off.dot(f.facing));
    // Along a net with the stick.
    let across = wish.dot(f.right);
    if !boarding && across.abs() > 0.3 {
        // (Not back in under what was gone round: see `way_round`.)
        let room = f.room();
        let to = (l.side + across * NET_SPEED * dt).clamp((-room).min(l.side), room.max(l.side));
        if clear(probe, b, e, &f, &l, to, l.lean) {
            l.side = to;
        }
    }
    // Asked on up under something over the head: to the side of it on a net, or leant out
    // round its edge.
    // (Or held back by it: what the head's middle passes may catch a shoulder.)
    let held_back = l.climbed - f.climbed_at(b.feet()) > HELD_BACK * 0.8;
    let mut rounding = false;
    // (Or kept off its place on the rungs by it for long.)
    let kept_off = boarding && l.secs > KEPT_OFF_SECS;
    if ask > 0.5 && (held_back || kept_off || no_headroom(probe, b, e)) {
        l.stuck += dt;
        if let Some((side, lean)) = way_round(probe, b, e, &f, &l) {
            let step = ROUND_SPEED * dt;
            // (The wait below counts from when the place got to is a free one.)
            if (side, lean) != (l.side, l.lean) {
                l.stuck = 0.0;
            }
            l.side += (side - l.side).clamp(-step, step);
            l.lean += (lean - l.lean).clamp(-step, step);
            // (Clear by the look of it and still held: something behind the shoulders,
            // the foot of a jetty on the ladder's wall. Out from it a little at a time.)
            // (Kept off its place and not held from above: something at its side, a post
            // at a net's edge, a deck's edge by the legs. It climbs where the body is.)
            if (side, lean) == (l.side, l.lean) && l.stuck > STUCK_SECS {
                if held_back && l.lean < LEAN_MOST {
                    l.lean += LEAN_TRY;
                    l.stuck = 0.0;
                } else if !held_back && kept_off {
                    let off = flat((b.feet() - f.feet(l.climbed)).as_vec3(), up);
                    let most = f.room() + SIDLE;
                    l.side = off.dot(f.right).clamp(-most, most);
                    l.lean = (-off.dot(f.facing)).clamp(0.0, LEAN_MOST);
                    l.stuck = 0.0;
                }
            }
            rounding = true;
        }
    } else {
        l.stuck = 0.0;
    }
    l.sliding = held.crouch && l.climbed > 0.0;
    let (target, accel) = if boarding {
        (0.0, ACCEL * 2.0)
    } else if l.sliding {
        (-SLIDE_SPEED, SLIDE_ACCEL)
    } else {
        let sprint = if held.sprint { SPRINT } else { 1.0 };
        (ask * p.ladder_speed * sprint, ACCEL)
    };
    l.speed += (target - l.speed).clamp(-accel * dt, accel * dt);
    let mut next = l.climbed + l.speed * dt;
    // Something overhead: wait below it, and for the body rather than climb on without it.
    if l.speed > 0.0
        && (no_headroom(probe, b, e) || next > f.climbed_at(b.feet()) + HELD_BACK + l.speed * dt)
    {
        l.speed = 0.0;
        next = l.climbed;
    }
    // Under an overhang whose edge is in reach behind (a mast's crow's nest over its rungs):
    // still asked to climb, reach back for the edge and go up round it.
    if ask > 0.5
        && !rounding
        && l.secs > 0.3
        && p.ledge_grab
        && no_headroom(probe, b, e)
        && let Some(h) = crate::locomotion::reach_around(b, probe, f.facing)
    {
        let_go(m, b, out, "ledge_hop", true);
        m.hang = Some(h);
        m.set_mode(LocomotionMode::Climb);
        m.mode_secs = 0.0;
        return Vec3::ZERO;
    }
    l.secs += dt;
    m.air_secs = 0.0;
    m.fall_speed = 0.0;

    if next >= f.len && l.speed > 0.0 {
        // Over the top: step off onto the exit.
        // (Off where it was climbed on a net; a ladder's own top from a hang off its side.)
        let exit = f.line.exit + (f.right * l.side.clamp(-f.room(), f.room())).as_dvec3();
        let_go(m, b, out, "ladder_exit", false);
        m.mantle = Some(Mantle {
            top: exit,
            forward: f.facing,
            rising: true,
            exit_speed: p.run_speed * 0.5,
            on: probe.ladder_pin(e, exit, f.facing),
        });
        m.set_mode(LocomotionMode::Mantle);
        return up * p.mantle_speed;
    }
    if l.speed < 0.0 && (next <= 0.0 || (grounded && l.secs > 0.2)) {
        // Off the bottom: step back onto the ground (or drop the last bit to it).
        let_go(m, b, out, "ladder_exit", false);
        let stick = if grounded { -up * 0.5 } else { Vec3::ZERO };
        return -f.facing * 0.8 + stick;
    }
    l.climbed = next.clamp(0.0, f.len);
    l.t = l.climbed / f.len;
    l.facing = f.facing;

    // A hand and a foot settle on a rung.
    let rung = (l.climbed / RUNG).round() as i32;
    if rung != l.rung {
        l.rung = rung;
        if !l.sliding && p.stride_footsteps {
            m.left_foot = !m.left_foot;
            let side = if m.left_foot { -0.12 } else { 0.12 };
            let at = f.feet(rung as f32 * RUNG)
                + (f.facing * RUNG_AHEAD + f.right * (side + l.side)).as_dvec3();
            out.contact(GroundContact {
                position: at,
                normal: up,
                size: [0.06, 0.1],
                yaw: GroundContact::yaw_of(f.facing),
                load_kg: p.mass_kg * 0.5,
                speed: 0.0,
                kind: ContactKind::Foot,
                surface: probe.ladder_surface(e),
                entity: Some(b.entity),
            });
            out.noise(b.entity, at, 3.0);
        }
    }

    // Held on the line, the feet on the rung reached.
    let want = f.at(&l) + (up * (b.height * 0.5)).as_dvec3();
    let gap = (want - b.pos).as_vec3();
    if l.secs > 0.3 && gap.length() > TORN_OFF {
        let_go(m, b, out, "ladder_exit", true);
        return v;
    }
    m.ladder = Some(l);
    m.set_mode(LocomotionMode::Climb);
    (gap / dt.max(1e-4)).clamp_length_max(SNAP_SPEED + l.speed.abs())
}

/// From under something over the head of the climber `l`: where it has a way on up, to a
/// side of where it is (on a net) or leant further out from the rungs, with nothing
/// between and room over the head and shoulders there (where it is, if it is on its way
/// to one already). `None`: none.
/// The head and shoulders of a climber at `side` and `lean` of the ladder have room to go
/// on up.
fn clear(probe: &Probe, b: &Body, e: Entity, f: &Frame, l: &Ladder, side: f32, lean: f32) -> bool {
    let up = b.up;
    // (From the knees: the head may be past the edge of what a shoulder or a hip is still
    // under.
    // Toward the rungs as far in as the body is, and no further in than the rungs: a
    // jetty's foot a hand in front of them is cleared by a lean of a body's half.)
    [
        (0.0, 0.0),
        (SHOULDER, 0.0),
        (-SHOULDER, 0.0),
        (0.0, -(b.radius - 0.05).min(lean)),
    ]
    .into_iter()
    .all(|(by, out)| {
        let knee = f.feet(l.climbed)
            + (f.right * (side + by) - f.facing * (lean + out) + up * KNEE).as_dvec3();
        !probe
            .ray(knee, up, b.height - KNEE + HEADROOM + ROUND_UP)
            .is_some_and(|h| h.entity != e)
    })
}

fn way_round(probe: &Probe, b: &Body, e: Entity, f: &Frame, l: &Ladder) -> Option<(f32, f32)> {
    let up = b.up;
    let head = |side: f32, lean: f32| {
        f.feet(l.climbed) + (f.right * side - f.facing * lean + up * (b.height - 0.3)).as_dvec3()
    };
    let free = |side: f32, lean: f32| clear(probe, b, e, f, l, side, lean);
    if free(l.side, l.lean) {
        return Some((l.side, l.lean));
    }
    let here = head(l.side, l.lean);
    let sides = ROUND_SIDE
        .into_iter()
        .flat_map(|d| [l.side - d, l.side + d])
        .filter(|s| s.abs() <= f.room() + SIDLE)
        .map(|s| (s, l.lean));
    let leans = ROUND_LEAN
        .into_iter()
        .map(|d| (l.side, d))
        .filter(|(_, n)| *n > l.lean);
    sides.chain(leans).find(|&(side, lean)| {
        let way = (head(side, lean) - here).as_vec3();
        !probe
            .ray(here, way.normalize_or_zero(), way.length() + b.radius * 0.5)
            .is_some_and(|h| h.entity != e)
            && free(side, lean)
    })
}

/// Lets go of the ladder held. `kicked`: not grabbed again before the feet touch the ground.
pub(crate) fn let_go(m: &mut Mover, b: &Body, out: &mut Outputs, trigger: &str, kicked: bool) {
    let l = m.ladder.take();
    if kicked {
        m.ladder_last = l.and_then(|l| l.entity);
    }
    m.ladder_cooldown = REGRAB_SECS;
    m.set_mode(LocomotionMode::Air);
    out.trigger(b.entity, trigger);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_measures_the_climb() {
        let line = ClimbLine {
            bottom: DVec3::new(2.0, 0.4, 5.0),
            top: DVec3::new(2.0, 5.5, 5.0),
            exit: DVec3::new(2.0, 5.5, 4.0),
            facing: Vec3::NEG_Z,
            half_width: 0.25,
        };
        let f = Frame::new(line, Vec3::Y).unwrap();
        assert!((f.len - 5.1).abs() < 1e-5);
        assert_eq!(f.facing, Vec3::NEG_Z);
        // Facing −Z, the right is +X.
        assert!(f.right.distance(Vec3::X) < 1e-6);
        assert!(f.feet(2.55).distance(DVec3::new(2.0, 2.95, 5.0)) < 1e-6);
        // A ladder facing straight up (or down) has no way to face.
        assert!(
            Frame::new(
                ClimbLine {
                    facing: Vec3::Y,
                    ..line
                },
                Vec3::Y
            )
            .is_none()
        );
    }
}
