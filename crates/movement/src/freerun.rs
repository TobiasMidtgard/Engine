//! Free run: sprint and jump held all the way.
//!
//! With both held and the stick pushed the pilot finds its own moments, as a player does
//! who presses jump at each of them: a leap at an edge where there is something to land on
//! (an element in the stick's way, a floor past the gap that the leap is flown to, a wall
//! to catch), a jump again where it is stopped (at the foot of a wall, on a hold with no
//! way on by hand). Where a roof ends over a drop with nothing to leap to, a held jump is
//! not a leap into the street: the run stops at the edge. (Crouch held is the way down
//! from there, [`crate::wallclimb::over_edge`]; a jump pressed is still a jump.)

use crate::locomotion::{Body, Probe};
use crate::mover::{Mover, flat};
use crate::profile::MovementProfile;
use crate::target::{self, Aim, Leap};
use bevy_ecs::entity::Entity;
use engine_core::math::{DVec3, Vec3};
use engine_world::locomotion::MoveIntent;

/// A drop the legs take out of a run with no stagger, m (under
/// [`HARD_LAND`](crate::locomotion::HARD_LAND)).
const FREE_DROP: f32 = 3.5;
/// The deepest drop a leap is flown down, m: onto a floor that goes on for [`DEEP_ROOM`],
/// where the landing is rolled out of (a roof a storey lower along a row is run on to,
/// not stopped over).
const DEEP_DROP: f32 = 4.6;
const DEEP_ROOM: f32 = 3.6;
/// A floor that ends over a drop at least this deep is an edge to think at, m (less is
/// stepped down in the stride with the feet on the ground).
const EDGE_DROP: f32 = 0.4;
/// Off a drop under this the run goes on without a jump where that lands, m.
const RUN_OFF: f32 = 1.2;
/// Braking to a stop at an edge, m/s².
const BRAKE: f32 = 32.0;
/// A stop at an edge is this far short of it, m.
const SHORT: f32 = 0.4;
/// Going nowhere: under [`STALL_M`] for this long, s.
const STALL_SECS: f32 = 0.45;
const STALL_M: f64 = 0.35;
/// No jump of its own sooner than this after the last, s.
const AGAIN_SECS: f32 = 0.5;
/// The ways a leap's landing is looked for, degrees to the side of the run's.
const FAN: [f32; 5] = [0.0, -14.0, 14.0, -28.0, 28.0];
/// What a degree to the side counts as against a landing, m/s off the run's pace.
const SIDE: f32 = 0.12;
/// The furthest down from the takeoff a wall is jumped at, m (lower, the fall is too fast
/// for the hands to catch it).
const WALL_DROP: f32 = 1.5;
/// A wall nearer than this is jumped at as a jump pressed is, m.
const WALL_LEAP: f32 = 1.2;
/// How long the feet are on the floor a leap came down on before the next one.
const LAND_SECS: f32 = 0.12;
/// A floor to leap to goes on this far past where the feet come down, m (what it takes to
/// stop again from a sprint).
const ROOM: f32 = 2.1;
/// A landing that comes down faster than this is rolled out of, m/s (a margin under
/// [`HARD_LAND`](crate::locomotion::HARD_LAND): the flight is not the arc to the last).
const ROLL_FROM: f32 = crate::locomotion::HARD_LAND - 1.0;
/// The fastest landing a leap is flown to, m/s (a fall of 6.5 m from the leap's top).
const ROLL_TO: f32 = 16.0;
/// What a landing that is rolled out of counts as against one that is not, m/s off the
/// run's pace.
const ROLLED: f32 = 2.0;
/// The furthest floor leapt to, from the edge, m.
const REACH: f32 = 8.0;
/// The highest floor leapt up to, over the edge, m.
const RISE: f32 = 1.0;
/// A spot to land and stay on goes on this far past where the feet come down, m.
const SPOT_ROOM: f32 = 0.3;
/// A zip line is taken that is ridden this much the way the stick points.
const ZIP_WAY: f32 = 0.5;

/// What a free run does this step.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Free {
    /// A jump of its own (as if pressed).
    pub press: bool,
    /// That jump is a leap flown to a floor past the gap.
    pub leap: Option<Leap>,
    /// An edge with nothing to leap to: the way not to go on, and how far off it is, m.
    pub stop: Option<(Vec3, f32)>,
}

impl Free {
    /// `v` and `wish` held short of the edge.
    pub(crate) fn hold(&self, p: &MovementProfile, v: Vec3, wish: Vec3) -> (Vec3, Vec3) {
        let Some((o, d)) = self.stop else {
            return (v, wish);
        };
        // (The edge is found to a tenth of a meter.)
        let allowed = (2.0 * BRAKE * (d - SHORT - 0.1).max(0.0)).sqrt();
        let (fast, want) = (v.dot(o), wish.dot(o));
        let wanted = (allowed / p.sprint_speed.max(0.1)).min(1.0);
        (
            v - o * (fast - allowed).max(0.0),
            wish - o * (want - wanted).max(0.0),
        )
    }
}

/// One step of the free run: whether it is held, and what it does of its own.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    intent: &MoveIntent,
    v: Vec3,
    grounded: bool,
    dt: f32,
) -> Free {
    let up = b.up;
    m.free_press = false;
    m.free_wait = (m.free_wait - dt).max(0.0);
    m.free_spot = (m.free_spot - dt).max(0.0);
    let wish = flat(intent.direction, up);
    let holding = m.face.is_some() || m.hang.is_some() || m.perch.is_some();
    let held = p.free_run
        && intent.jump
        && !intent.crouch
        && !m.disabled
        && wish.length() > 0.3
        && (intent.sprint || holding);
    let busy = m.mantle.is_some()
        || m.vault.is_some()
        || m.dash.is_some()
        || m.leap.is_some()
        || m.runup.is_some()
        || m.zip.is_some()
        || m.rope.is_some()
        || m.ladder.is_some()
        || m.grapple.is_some()
        || m.pole.is_some()
        || m.bar.is_some()
        || m.line.is_some()
        || m.hang.is_some_and(|h| h.transit);
    // (Reeling from a hard landing, or rolling out of one: no leap, but not off an edge
    // either.)
    let reeling = m.recover.0 > 0.0 || m.roll.is_some();
    // (A foot that only touches a lip on the way down has not landed.)
    if holding || grounded {
        m.drop_held = 0.0;
    }
    if holding || (grounded && m.free_wait <= 0.0) {
        m.free_fly = false;
        m.free_wall = false;
        m.free_into = None;
    }
    if !held {
        m.free_wall = false;
        m.free_into = None;
    }
    if !held || busy || !(grounded || holding) {
        m.free_from = b.pos;
        m.free_secs = 0.0;
        // (Come down, the feet are on the floor a stride before the next leap.)
        if held && !(grounded || holding) {
            m.free_wait = m.free_wait.max(LAND_SECS);
        }
        return Free::default();
    }
    let mut free = Free::default();
    if grounded && !holding {
        match edge(m, p, b, probe, intent, v, wish) {
            Some(Edge::Leap(_, o, d, _, _)) if m.free_wait > 0.0 || reeling => {
                free.stop = Some((o, d));
                return free;
            }
            Some(Edge::Leap(leap, _, _, wall, into)) => {
                m.free_wall = wall;
                m.free_into = into;
                free.press = true;
                free.leap = leap;
                m.free_press = true;
                m.free_fly = true;
                m.free_wait = AGAIN_SECS;
                m.free_secs = 0.0;
                return free;
            }
            Some(Edge::Stop(o, d)) => {
                free.stop = Some((o, d));
                m.free_from = b.pos;
                m.free_secs = 0.0;
                return free;
            }
            None => {}
        }
    }
    if reeling {
        return free;
    }
    // Stopped by something: a jump again (on a post only at something to leap to).
    if b.pos.distance(m.free_from) > STALL_M {
        m.free_from = b.pos;
        m.free_secs = 0.0;
    } else {
        m.free_secs += dt;
    }
    if m.free_secs >= STALL_SECS && m.free_wait <= 0.0 {
        m.free_secs = 0.0;
        let on = m.perch.map(|h| h.element);
        // (On foot only at what stands in the way, where the jump ends at a wall or on a
        // floor: a jump where the feet are only slow, on a steep roof, at an edge, over a
        // parapet with the street behind it, goes off it.)
        let to = if let Some(on) = on {
            target::pick(
                m,
                p,
                b,
                probe,
                Vec3::ZERO,
                target::Want {
                    wish,
                    look: intent.look,
                    down: false,
                    from: Some(on),
                    sprung: true,
                    cone: target::CONE,
                },
            )
            .is_some_and(|l| takes(b, &l))
        } else {
            holding || {
                let to = wish.normalize();
                let pace = to * v.dot(to).max(0.5);
                let full = p.held_jump_speed(p.jump_height, b.g);
                [-0.5, 0.0, 0.6].into_iter().any(|h| {
                    probe
                        .ray(b.pos + (up * h).as_dvec3(), to, b.radius + 0.6)
                        .is_some_and(|w| w.normal.dot(up).abs() < 0.7)
                }) && [true, false]
                    .into_iter()
                    .any(|wall| falls(p, b, probe, b.feet(), pace, full, wall).is_some())
            }
        };
        if to {
            free.press = true;
            m.free_press = true;
            m.free_fly = true;
            m.free_wait = AGAIN_SECS;
        }
    }
    free
}

/// How fast a free run comes up onto a narrow top, m/s.
pub(crate) const TOP_SPEED: f32 = 1.0;

/// Whether the free run is asked for: sprint and jump held, not crouch.
pub(crate) fn wanted(p: &MovementProfile, intent: &MoveIntent) -> bool {
    p.free_run && intent.jump && intent.sprint && !intent.crouch
}

/// Whether the floor at `on` ends in a drop within the way it takes to come down on it and
/// stop from `speed` going `forward` (a wall's top, a ridge, a crest near the eaves): a
/// mantle's or a vault's own pace would carry a free run over it.
pub(crate) fn ends(b: &Body, probe: &Probe, on: DVec3, forward: Vec3, speed: f32) -> bool {
    let ahead = 1.0 + speed * 0.3 + speed * speed / (2.0 * BRAKE);
    let (up, upd) = (b.up, b.up.as_dvec3());
    let mut on = on;
    (1..=(ahead / 0.2).ceil() as usize).any(|_| {
        let over = on + (forward * 0.2).as_dvec3();
        match probe
            .ray(over + upd * 0.5, -up, 0.5 + RUN_OFF)
            .filter(|h| h.normal.dot(up) >= b.stands())
        {
            Some(h) => {
                on = h.point;
                false
            }
            None => true,
        }
    })
}

/// Whether a free run's own jump takes a leap: not one down further than the legs take
/// (a leap from a roof at a post in the street is for a jump that is pressed).
pub(crate) fn takes(b: &Body, l: &Leap) -> bool {
    (l.to - b.pos).dot(b.up.as_dvec3()) as f32 >= -FREE_DROP
}

enum Edge {
    /// Something to land on: jump (a leap flown to a floor or a wall's face, else a jump as
    /// pressed: at an element), and the way out over the edge and how far off it is.
    /// Whether the leap is at a wall to run along.
    Leap(Option<Leap>, Vec3, f32, bool, Option<Vec3>),
    /// Nothing: stop short (the way out over the edge, how far off it is).
    Stop(Vec3, f32),
}

/// The edge the run comes to, if any, and what to do at it.
fn edge(
    m: &Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    intent: &MoveIntent,
    v: Vec3,
    wish: Vec3,
) -> Option<Edge> {
    let up = b.up;
    let upd = up.as_dvec3();
    // The way the body goes (a steep roof carries a run across it down its fall), else the
    // stick's.
    let (to, vh) = (wish.normalize(), flat(v, up));
    let dir = vh
        .try_normalize()
        .filter(|d| vh.length() > 2.0 && d.dot(to) > 0.5)
        .unwrap_or(to);
    let feet = b.feet();
    let speed = vh.dot(dir).max(0.0);
    // What the feet are on (on a steep roof the capsule's foot is well clear of it; on the
    // verge of one the roof is beside the body's middle, and at the very lip of one behind
    // it).
    let side = dir.cross(up);
    let (feet, back, under) = [
        (0.0, 0.0),
        (0.25, 0.0),
        (-0.25, 0.0),
        (0.0, 0.25),
        (0.4, 0.0),
        (-0.4, 0.0),
    ]
    .into_iter()
    .find_map(|(by, back)| {
        let feet = feet + (side * by - dir * back).as_dvec3();
        probe
            .ray(feet + upd * 0.3, -up, 1.2)
            .map(|h| (feet, back, h))
    })?;
    // Where the floor ahead ends (followed down a roof that slopes): as far ahead as it
    // takes to stop short of it.
    let look = SHORT + 0.3 + speed * speed / (2.0 * BRAKE) + speed / 60.0;
    let (mut last, mut gone) = (under.point, None);
    let mut floor = vec![under.point];
    for k in 1..=((look + back) / 0.1).ceil() as usize {
        let over = feet + (dir * (k as f32 * 0.1)).as_dvec3();
        let from = over + upd * ((last - over).dot(upd) + 0.3);
        // (Where it is too steep to stand on, the floor has ended.)
        match probe
            .ray(from, -up, 0.3 + EDGE_DROP)
            .filter(|h| h.normal.dot(up) >= b.stands())
        {
            Some(h) => {
                last = h.point;
                floor.push(last);
            }
            None => {
                gone = Some((k as f32 * 0.1 - back).max(0.0));
                break;
            }
        }
    }
    let d = gone?;
    let lip = last + (dir * 0.15).as_dvec3() + upd * 0.05;
    // A little way down that the run off the edge lands on: on with no jump.
    // (One that goes on as far as the fastest run off the edge flies and stops again: a
    // run down a roof gathers pace, and over a narrow one it would fly.)
    let far = speed.max(p.sprint_speed) * 0.45 + ROOM;
    let low = probe
        .ray(lip + upd * 0.2, -up, 0.2 + RUN_OFF)
        .filter(|h| h.normal.dot(up) >= b.stands())
        .is_some_and(|h| {
            let mut on = h.point;
            (0..(far / 0.3).ceil() as usize).all(|_| {
                probe
                    .ray(on + (dir * 0.3 + up * 0.9).as_dvec3(), -up, 0.9 + 0.8)
                    .filter(|f| f.distance > 0.0 && f.normal.dot(up) >= b.stands())
                    .map(|f| on = f.point)
                    .is_some()
            })
        });
    let pace = dir * speed.max(0.1);
    if low && falls(p, b, probe, lip, pace, v.dot(up).min(0.0), false).is_some() {
        return None;
    }
    // (Not before the edge is in a stride's reach: the look ahead is for the stop. Till
    // then the leap is judged from where the feet will be: down a roof that is higher up
    // than its edge.)
    let near_d = (0.45 + speed * 0.05).max(0.5);
    let near = d <= near_d;
    // A zip line in a hop's reach that is ridden down the way the stick points: a jump
    // as pressed, which goes up into it. (Not one a run's pace would carry a way up.)
    if crate::zipline::hop_way(m, p, b, probe, v, to)
        .is_some_and(|way| way.dot(up) < 0.0 && flat(way, up).normalize_or_zero().dot(to) > ZIP_WAY)
    {
        return near.then_some(Edge::Leap(None, dir, d, false, None));
    }
    if target::pick(m, p, b, probe, v, target::Want::ground(wish, intent))
        .is_some_and(|l| takes(b, &l))
    {
        return near.then_some(Edge::Leap(None, dir, d, false, None));
    }
    let half = upd * (b.height as f64 * 0.5);
    let from = if near {
        b.pos
    } else {
        floor[floor.len().saturating_sub(1 + (near_d / 0.1) as usize)] + half + upd * 0.05
    };
    // A wall met head on in a jump's flight: a leap at it (the hands catch it); one a
    // stride off, a jump as pressed.
    let full = p.held_jump_speed(p.jump_height, b.g);
    let past = flat((lip - from).as_vec3(), up).length() + 0.35;
    // (A floor a little to the side of the way will do: the nearer the way the better.)
    // (No floor: a ladder across the gap, caught by its rungs.)
    // (Or a ladder in the way, nearer than the floor past it: the stick is held at it.)
    let rungs = rungs(p, b, probe, from, lip, dir, speed);
    let floor = match (fan(p, b, probe, from, lip, dir, speed), rungs) {
        (Some((_, f)), Some(r)) => {
            let far = |l: &Leap| flat((l.to - from).as_vec3(), up).length();
            Some(if far(&r) + RUNGS_NEARER < far(&f) {
                r
            } else {
                f
            })
        }
        (f, r) => f.map(|(_, l)| l).or(r),
    };
    let at_wall = floor.is_none();
    let leap = match floor {
        Some(l) => Some(Some(l)),
        None => falls(p, b, probe, from - half, pace, full, true).map(|(at, wall)| {
            let (_, extra, arc) = Some(at)
                .filter(|at| flat((*at - from).as_vec3(), up).length() >= WALL_LEAP)
                .and_then(|at| arc_to(p, b, probe, from, at, speed, past))?;
            Some(Leap {
                element: wall,
                aim: Aim::Floor,
                to: at,
                secs: 0.0,
                total: arc.total,
                g_up: b.g * p.rise_gravity,
                g_down: b.g * p.fall_gravity,
                extra,
            })
        }),
    };
    if let Some(leap) = leap {
        return near.then_some(Edge::Leap(leap, dir, d, false, at_wall.then_some(dir)));
    }
    // A wall beside the way that goes on over the gap to a floor: a leap at it, and along
    // it (Titanfall's way over a street).
    if let Some(leap) = wall_way(p, b, probe, from, lip, dir, speed) {
        return near.then_some(Edge::Leap(Some(leap), dir, d, true, None));
    }
    Some(Edge::Stop(dir, d))
}

/// The floor past the edge at `lip` to leap to going `dir` from `from` (the body's center
/// at the takeoff): one the feet reach within a drop the legs take, that goes on past the
/// landing, by an arc nothing stands in. Of all such the one a leap at the run's own pace
/// comes down on.
#[allow(clippy::too_many_arguments)]
fn landing(
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    from: DVec3,
    lip: DVec3,
    dir: Vec3,
    speed: f32,
    spot: bool,
) -> Option<(f32, Leap)> {
    let up = b.up;
    let upd = up.as_dvec3();
    let half = upd * (b.height as f64 * 0.5);
    let (g_up, g_down) = (b.g * p.rise_gravity, b.g * p.fall_gravity);
    let mut best: Option<(f32, Leap)> = None;
    // (Looked for from over the takeoff, which a roof run down to its eaves is above the
    // lip of: a column begun lower starts inside a house that is as high as the takeoff.)
    let top = ((from - half - lip).dot(upd) as f32).max(0.0) + RISE + 0.6;
    for i in 0..=((REACH - 0.8) / 0.4) as usize {
        let over = lip + (dir * (0.8 + 0.4 * i as f32)).as_dvec3();
        let Some(h) = probe
            .ray(
                over + upd * top as f64,
                -up,
                top + if spot { FREE_DROP } else { DEEP_DROP },
            )
            .filter(|h| h.distance > 0.0 && h.normal.dot(up) >= b.stands())
            // (With room to stand up in.)
            .filter(|h| probe.ray(h.point + upd * 0.1, up, b.height).is_none())
        else {
            continue;
        };
        // (Deeper than the legs take: a floor broad enough to roll out on.)
        let deep = (lip - h.point).dot(upd) as f32 > FREE_DROP;
        let far = match (spot, deep) {
            (true, _) => SPOT_ROOM,
            (false, true) => DEEP_ROOM,
            (false, false) => ROOM,
        };
        if !room(b, probe, h.point, dir, far) {
            continue;
        }
        let to = h.point + half;
        let past = flat((lip - from).as_vec3(), up).length() + 0.35;
        let Some((need, extra, arc)) = arc_to(p, b, probe, from, to, speed, past) else {
            continue;
        };
        // (Not one the fall from its top ends in a stagger: that has no feet to stop at
        // the next edge with.)
        // (A fall from its top that the legs do not take is rolled out of, and the roll
        // stops short of the next edge as the feet do. One the legs take is the better.)
        let rise = arc.v0.dot(up).max(0.0).powi(2) / (2.0 * g_up);
        let fall = rise + (from - to).dot(upd) as f32;
        let hits = (2.0 * g_down * fall.max(0.0)).sqrt();
        let hard = hits > ROLL_FROM;
        // (A roll does not stay on a spot.)
        if hits > ROLL_TO || (spot && hard) {
            continue;
        }
        let off = (need - speed).abs() + if hard { ROLLED } else { 0.0 };
        if best.is_none_or(|(o, _)| off < o) {
            best = Some((
                off,
                Leap {
                    element: h.entity,
                    aim: if spot { Aim::Spot } else { Aim::Floor },
                    to,
                    secs: 0.0,
                    total: arc.total,
                    g_up,
                    g_down,
                    extra,
                },
            ));
        }
    }
    best
}

/// The best [`landing`] a little to either side of the way `dir`: a floor to run on from,
/// else a spot to stand on (the nearer the way the better).
fn fan(
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    from: DVec3,
    lip: DVec3,
    dir: Vec3,
    speed: f32,
) -> Option<(f32, Leap)> {
    [false, true].into_iter().find_map(|spot| {
        FAN.into_iter()
            .filter_map(|deg| {
                let to = engine_core::math::Quat::from_axis_angle(b.up, deg.to_radians()) * dir;
                landing(p, b, probe, from, lip, to, speed, spot)
                    .map(|(off, l)| (off + deg.abs() * SIDE, l))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    })
}

/// A ladder is leapt at across a gap that is upright, faces the leap this much (the
/// cosine) and is no further to a side of the way than this much of how far ahead it is.
const RUNGS_FACE: f32 = 0.5;
const RUNGS_SIDE: f32 = 0.45;
/// Its rungs are caught with the feet this far under the takeoff's, m (the first of these
/// an arc reaches), no nearer its top than [`RUNGS_HEAD`] m, the body's middle
/// [`RUNGS_OFF`] m out from them.
const RUNGS_DOWN: [f32; 4] = [0.4, 1.0, 1.8, 2.6];
const RUNGS_HEAD: f32 = 0.5;
const RUNGS_OFF: f32 = 0.4;
/// A ladder in the way is leapt to before a floor this much further off than it, m.
const RUNGS_NEARER: f32 = 1.0;

/// The ladder past the edge at `lip` to leap at going `dir` from `from` (the body's center
/// at the takeoff): an upright one that faces the leap, its rungs caught a little under the
/// takeoff by an arc nothing stands in. Of all such the one nearest the way and the run's
/// own pace.
fn rungs(
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    from: DVec3,
    lip: DVec3,
    dir: Vec3,
    speed: f32,
) -> Option<Leap> {
    let (up, upd) = (b.up, b.up.as_dvec3());
    let half = upd * (b.height as f64 * 0.5);
    let feet = (from - half).dot(upd);
    let past = flat((lip - from).as_vec3(), up).length() + 0.35;
    let (g_up, g_down) = (b.g * p.rise_gravity, b.g * p.fall_gravity);
    let mut best: Option<(f32, Leap)> = None;
    for (e, line) in probe.climb_lines() {
        let Some(facing) = flat(line.facing, up).try_normalize() else {
            continue;
        };
        let rise = (line.top - line.bottom).as_vec3();
        let len = rise.length();
        if rise.dot(up) < crate::ladder::UPRIGHT * len || facing.dot(dir) < RUNGS_FACE {
            continue;
        }
        let gap = flat((line.bottom - lip).as_vec3(), up);
        let ahead = gap.dot(dir);
        let aside = (gap - dir * ahead).length();
        if !(0.8..=REACH).contains(&ahead) || aside > ahead * RUNGS_SIDE {
            continue;
        }
        let (low, high) = (line.bottom.dot(upd), line.top.dot(upd) - RUNGS_HEAD as f64);
        for down in RUNGS_DOWN {
            let y = (feet - down as f64).clamp(low, high.max(low));
            // (Not one whose foot is over the leap, nor a catch lower than the legs
            // would take the drop to.)
            if y > feet + 0.5 || feet - y > FREE_DROP as f64 {
                continue;
            }
            let t = ((y - low) / (len as f64).max(1e-6)).clamp(0.0, 1.0);
            let to = line.at(t) - (facing * RUNGS_OFF).as_dvec3() + half;
            let Some((need, extra, arc)) = arc_to(p, b, probe, from, to, speed, past) else {
                continue;
            };
            let off = (need - speed).abs() + 2.0 * aside / ahead;
            if best.is_none_or(|(o, _)| off < o) {
                best = Some((
                    off,
                    Leap {
                        element: e,
                        aim: Aim::Ladder,
                        to,
                        secs: 0.0,
                        total: arc.total,
                        g_up,
                        g_down,
                        extra,
                    },
                ));
            }
            break;
        }
    }
    best.map(|(_, l)| l)
}

/// A fall this close over a roof is down the roof, m.
const SLOPE_UNDER: f32 = 2.5;
/// How long a free run's own wall run goes before it looks for a floor to leap off to, s.
pub(crate) const WALL_STRIDE: f32 = 0.25;
/// The furthest to the side a wall to run along is leapt at, m.
const WALL_SIDE: f32 = 2.4;
/// The furthest ahead of the edge a wall to run along is met, m.
const WALL_AHEAD: f32 = 5.0;
/// The ways a leap off a wall run is looked for, degrees out from the wall.
const WALL_FAN: [f32; 4] = [0.0, 15.0, 30.0, 45.0];

/// A wall beside the way past the edge at `lip` (going `dir` from `from`, the body's
/// center at the takeoff) that a wall run along goes over the gap on, to where a leap off
/// it comes down on a floor: the leap to it.
fn wall_way(
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    from: DVec3,
    lip: DVec3,
    dir: Vec3,
    speed: f32,
) -> Option<Leap> {
    if !p.wallrun || speed < p.wallrun_min_speed {
        return None;
    }
    let up = b.up;
    let upd = up.as_dvec3();
    let half = upd * (b.height as f64 * 0.5);
    // (The hands and feet meet it a little above the takeoff.)
    let high = ((from - half - lip).dot(upd) as f32).max(0.0) + 0.4;
    for k in 0..=((WALL_AHEAD - 1.0) / 0.4) as usize {
        let ahead = 1.0 + 0.4 * k as f32;
        let at = lip + half + (dir * ahead + up * high).as_dvec3();
        for side in [dir.cross(up), -dir.cross(up)] {
            let Some(w) = probe.wall(at, side, WALL_SIDE, up) else {
                continue;
            };
            let n = w.normal;
            let off = (w.point - at).as_vec3().length();
            // (Met at a slant: one met square on is caught with the hands.)
            if n.dot(dir).abs() > 0.5 || ahead < 1.2 * off {
                continue;
            }
            let to = w.point + (n * (b.radius + 0.15)).as_dvec3();
            let along = (dir - n * dir.dot(n)).normalize_or_zero();
            // (The same wall for the last of the way to it: the run along it begins where
            // the leap comes within reach of it.)
            let reach = b.radius + p.wall_reach + 0.25;
            if ![0.3, 0.6, 0.9, 1.2].into_iter().all(|back| {
                probe
                    .wall(to - (along * back).as_dvec3(), -n, reach, up)
                    .is_some_and(|w| w.normal.dot(n) > 0.95)
            }) {
                continue;
            }
            // (Over a drop: a wall run is not begun a step above a floor.)
            if probe
                .ray(to - half, -up, p.wallrun_min_height + 0.6)
                .is_some()
            {
                continue;
            }
            let past = flat((lip - from).as_vec3(), up).length() + 0.35;
            let Some((_, extra, arc)) = arc_to(p, b, probe, from, to, speed, past) else {
                continue;
            };
            // (Fast enough along it where the flight meets it, from where the body is: a
            // way tried to one side meets the wall more squarely than the stick's own.)
            let vh = flat(arc.v0, up);
            if (vh - n * vh.dot(n)).length() < p.wallrun_min_speed {
                continue;
            }
            if !runs_to_a_floor(p, b, probe, to, along, n, speed) {
                continue;
            }
            return Some(Leap {
                element: w.entity.unwrap_or(b.entity),
                aim: Aim::Floor,
                to,
                secs: 0.0,
                total: arc.total,
                g_up: b.g * p.rise_gravity,
                g_down: b.g * p.fall_gravity,
                extra,
            });
        }
    }
    None
}

/// Whether a wall run begun at `at` (the body's center) going `along` the wall of normal
/// `n` comes to where a leap off it lands on a floor, the wall going on till then.
fn runs_to_a_floor(
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    at: DVec3,
    along: Vec3,
    n: Vec3,
    speed: f32,
) -> bool {
    const DT: f32 = 1.0 / 30.0;
    let up = b.up;
    let reach = b.radius + p.wall_reach + 0.25;
    let (mut at, mut pace, mut vv) = (at, speed, p.wallrun_lift);
    // (Not to the last of the run: the leap off it is found a moment late.)
    for k in 0..((p.wallrun_max_secs - 0.3) / DT) as usize {
        let secs = k as f32 * DT;
        if probe.wall(at, -n, reach, up).is_none() || probe.ray(at, along, b.radius + 0.3).is_some()
        {
            return false;
        }
        if secs >= WALL_STRIDE && k % 3 == 0 && off_wall(p, b, probe, at, along, n, pace).is_some()
        {
            return true;
        }
        pace = crate::locomotion::wallrun_pace(p, pace, DT);
        vv = crate::locomotion::wallrun_fall(p, b.g, secs, vv, DT);
        at += ((along * pace + up * vv) * DT).as_dvec3();
    }
    false
}

/// The leap off a wall run at `at` (the body's center) going `along` the wall of normal
/// `n` at `pace`, to a floor it lands on.
pub(crate) fn off_wall(
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    at: DVec3,
    along: Vec3,
    n: Vec3,
    pace: f32,
) -> Option<Leap> {
    let feet = at - b.up.as_dvec3() * (b.height as f64 * 0.5);
    WALL_FAN
        .into_iter()
        .filter_map(|deg| {
            let (sin, cos) = deg.to_radians().sin_cos();
            let to = (along * cos + n * sin).normalize_or_zero();
            landing(p, b, probe, at, feet, to, pace, false).map(|(off, l)| (off + deg * SIDE, l))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, l)| l)
}

/// A free run's leap off a line walked that does not take it the way `to` its stick
/// points (the stick across it, or its end with nothing to step off onto): at an element
/// that way, else (with `floors`) to a floor it lands on. `moving`: how the body goes on
/// the line.
#[allow(clippy::too_many_arguments)]
pub(crate) fn off_line(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    input: &crate::traverse::Input,
    line: Entity,
    moving: Vec3,
    floors: bool,
) -> Option<Leap> {
    let to = flat(input.wish, b.up).try_normalize()?;
    let pace = moving.dot(to).max(0.0);
    let leap = target::pick(m, p, b, probe, moving, target::Want::off(input, Some(line)))
        .filter(|l| takes(b, l))
        .or_else(|| {
            floors
                .then(|| fan(p, b, probe, b.pos, b.feet(), to, pace))
                .flatten()
                .map(|(_, l)| l)
        })?;
    m.free_press = true;
    m.free_fly = true;
    m.free_wait = AGAIN_SECS;
    m.free_secs = 0.0;
    if leap.aim == Aim::Floor {
        // (A landing harder than the legs take is rolled out of.)
        m.crouch_buffer = leap.total + 0.5;
    }
    Some(leap)
}

/// The arc of a leap from `from` to `to` (body centers) that the feet and the body pass
/// along clear of everything (raised over what stands at the far side's edge), at a pace
/// a run at `speed` has: the pace it takes, its peak, the arc.
fn arc_to(
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    from: DVec3,
    to: DVec3,
    speed: f32,
    past: f32,
) -> Option<(f32, f32, target::Arc)> {
    let up = b.up;
    let (g_up, g_down) = (b.g * p.rise_gravity, b.g * p.fall_gravity);
    let vmax = speed.max(p.run_speed) * target::SPEED_SLACK;
    let vy_max = p.held_jump_speed(p.jump_height * 1.35, b.g);
    let gap = (to - from).as_vec3();
    let base = target::extra_for(flat(gap, up).length(), gap.dot(up));
    [0.0, 0.3, 0.6, 1.0].into_iter().find_map(|raise| {
        let arc = target::solve(from, to, up, g_up, g_down, base + raise);
        let need = flat(arc.v0, up).length();
        (need <= vmax
            && arc.v0.dot(up) <= vy_max
            && target::clears(probe, from, arc, up, g_up, g_down)
            && sides_clear(probe, from, arc, up, g_up, g_down, past)
            && target::open(probe, from, arc, up, g_up, g_down))
        .then_some((need, base + raise, arc))
    })
}

/// Whether the body's sides pass clear of what is under an arc from `past` m out on (short
/// of that the floor of the takeoff is under them, which may rise to one side: a pitched
/// roof run along), up to the last stretch where it meets its target: a roof that rises
/// to one side of the way catches the feet.
fn sides_clear(
    probe: &Probe,
    from: DVec3,
    arc: target::Arc,
    up: Vec3,
    g_up: f32,
    g_down: f32,
    past: f32,
) -> bool {
    const STEPS: usize = 12;
    let along = flat(arc.v0, up).normalize_or_zero();
    // (Where the round foot of the body is a quarter of a meter out to the side.)
    let side = along.cross(up) * 0.25;
    [side, -side].into_iter().all(|side| {
        let mut last: Option<DVec3> = None;
        (1..=STEPS * 4 / 5).all(|i| {
            let t = arc.total * i as f32 / STEPS as f32;
            let at =
                target::arc_at(from, arc.v0, up, g_up, g_down, t) + (side - up * 0.85).as_dvec3();
            if flat((at - from).as_vec3(), up).length() < past {
                return true;
            }
            let clear = last.is_none_or(|l| {
                let d = (at - l).as_vec3();
                probe.ray(l, d.normalize_or_zero(), d.length()).is_none()
            });
            last = Some(at);
            clear
        })
    })
}

/// Whether a floor has room to land on at `at` going `dir`: it goes on past where the feet
/// come down (followed down a roof that slopes), came before it, and is there to both
/// sides.
fn room(b: &Body, probe: &Probe, at: DVec3, dir: Vec3, far: f32) -> bool {
    const STEP: f32 = 0.3;
    let (up, upd) = (b.up, b.up.as_dvec3());
    // (A ray begun inside a house, where the floor rises faster than a roof does, is of
    // no floor.)
    let floor_at = |at: DVec3| {
        probe
            .ray(at + upd * 0.9, -up, 0.9 + 0.8)
            .filter(|h| h.distance > 0.0 && h.normal.dot(up) >= b.stands())
    };
    let mut on = at;
    // (And to both sides of it: the verge of a roof is no landing.)
    let side = dir.cross(up) * (b.radius + 0.1);
    floor_at(at - (dir * STEP).as_dvec3()).is_some()
        && floor_at(at + side.as_dvec3()).is_some()
        && floor_at(at - side.as_dvec3()).is_some()
        && (0..(far / STEP).ceil() as usize).all(|_| {
            floor_at(on + (dir * STEP).as_dvec3())
                .map(|f| on = f.point)
                .is_some()
        })
}

/// Whether a fall of the feet from `from` (going `vh` level and `vv` up, the stick held)
/// meets anything within `most` m below where it began, or goes down close over
/// something (a roof too steep to stand on, slid down).
pub(crate) fn meets(
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    from: DVec3,
    vh: Vec3,
    vv: f32,
    most: f32,
) -> bool {
    const DT: f32 = 1.0 / 20.0;
    let (up, upd) = (b.up, b.up.as_dvec3());
    let along = vh.normalize_or_zero();
    let (mut pace, cap) = (vh.length(), vh.length().max(p.air_speed));
    let (mut at, mut vv) = (from, vv);
    for _ in 0..80 {
        let scale = if vv > 0.0 {
            p.rise_gravity
        } else {
            p.fall_gravity
        };
        vv = (vv - b.g * scale * DT).max(-p.max_fall_speed);
        pace = (pace + p.air_accel * DT).min(cap);
        let step = (along * pace + up * vv) * DT;
        if probe
            .ray(at, step.normalize_or_zero(), step.length())
            .is_some()
        {
            return true;
        }
        at += step.as_dvec3();
        if (from - at).dot(upd) as f32 > most {
            return probe.ray(at, -up, SLOPE_UNDER).is_some();
        }
    }
    false
}

/// Where a fall of the feet from `from` (going `vh` level and `vv` up) brings the body's
/// middle, if it comes down within a drop the legs take as it is meant to: a run off an
/// edge on a floor with room, a `jump` at a wall met head on (one hands and feet take: the
/// place is short of it). The flight is the air's own ([`crate::locomotion::air_gravity`]:
/// the hang at a held jump's top).
fn falls(
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    from: DVec3,
    vh: Vec3,
    vv: f32,
    jump: bool,
) -> Option<(DVec3, Entity)> {
    const DT: f32 = 1.0 / 60.0;
    const BAND: f32 = MovementProfile::APEX_BAND;
    let up = b.up;
    let upd = up.as_dvec3();
    let chest = upd * (b.height as f64 * 0.5);
    let along = vh.normalize_or_zero();
    // (A wall met head on: one met at a slant is run along, off over what is past it.)
    let wall = |h: &engine_world::physics::Hit| {
        h.normal.dot(up).abs() < 0.7 && h.normal.dot(along) < -0.7 && probe.climbable(h)
    };
    // (The stick held, the air brings a slow start up to a jog.)
    let (mut pace, cap) = (vh.length(), vh.length().max(p.air_speed));
    let (mut at, mut vv, mut last) = (from, vv, from);
    for k in 1..=200 {
        let soft = jump && (-BAND..BAND).contains(&vv);
        let scale = match (vv > 0.0, soft) {
            (_, true) => p.rise_gravity * p.apex_gravity,
            (true, false) => p.rise_gravity,
            (false, false) => p.fall_gravity,
        };
        vv = (vv - b.g * scale * DT).max(-p.max_fall_speed);
        pace = (pace + p.air_accel * DT).min(cap);
        at += ((along * pace + up * vv) * DT).as_dvec3();
        if k % 3 != 0 {
            continue;
        }
        let seg = (at - last).as_vec3();
        let (way, len) = (seg.normalize_or_zero(), seg.length());
        let fell = ((from - at).dot(upd) as f32).max(0.0);
        // (Short of a wall by more than the body is round.)
        let short = |h: &engine_world::physics::Hit| {
            h.point
                - (along * (b.radius + 0.25)).as_dvec3()
                - upd * (h.point - last - chest).dot(upd)
        };
        if let Some(h) = probe.ray(last, way, len) {
            let drop = (from - h.point).dot(upd) as f32;
            let good = drop <= if jump { WALL_DROP } else { FREE_DROP }
                && if jump {
                    wall(&h)
                } else {
                    h.normal.dot(up) >= b.stands() && room(b, probe, h.point, along, ROOM)
                };
            return good.then(|| (if jump { short(&h) } else { h.point + chest }, h.entity));
        }
        if let Some(h) = probe.ray(last + chest, way, len) {
            return (jump && fell <= WALL_DROP && wall(&h)).then(|| (short(&h), h.entity));
        }
        if fell > FREE_DROP {
            return None;
        }
        last = at;
    }
    None
}
