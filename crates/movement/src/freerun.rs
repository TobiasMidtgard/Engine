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
/// The furthest floor leapt to, from the edge, m.
const REACH: f32 = 8.0;
/// The highest floor leapt up to, over the edge, m.
const RISE: f32 = 1.0;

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
        || m.roll.is_some()
        || m.leap.is_some()
        || m.runup.is_some()
        || m.zip.is_some()
        || m.rope.is_some()
        || m.ladder.is_some()
        || m.grapple.is_some()
        || m.pole.is_some()
        || m.bar.is_some()
        || m.line.is_some()
        || m.recover.0 > 0.0
        || m.hang.is_some_and(|h| h.transit);
    if grounded || holding {
        m.free_fly = false;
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
            Some(Edge::Leap(_, o, d)) if m.free_wait > 0.0 => {
                free.stop = Some((o, d));
                return free;
            }
            Some(Edge::Leap(leap, ..)) => {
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
    Leap(Option<Leap>, Vec3, f32),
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
    let low = probe
        .ray(lip + upd * 0.2, -up, 0.2 + RUN_OFF)
        .is_some_and(|h| h.normal.dot(up) >= b.stands());
    let pace = dir * speed.max(0.1);
    if low && falls(p, b, probe, lip, pace, v.dot(up).min(0.0), false).is_some() {
        return None;
    }
    // (Not before the edge is in a stride's reach: the look ahead is for the stop. Till
    // then the leap is judged from where the feet will be: down a roof that is higher up
    // than its edge.)
    let near_d = (0.45 + speed * 0.05).max(0.5);
    let near = d <= near_d;
    if target::pick(m, p, b, probe, v, target::Want::ground(wish, intent))
        .is_some_and(|l| takes(b, &l))
    {
        return near.then_some(Edge::Leap(None, dir, d));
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
    // (A floor a little to the side of the way will do: the nearer the way the better.)
    let floor = FAN
        .into_iter()
        .filter_map(|deg| {
            let to = engine_core::math::Quat::from_axis_angle(up, deg.to_radians()) * dir;
            landing(p, b, probe, from, lip, to, speed).map(|(off, l)| (off + deg.abs() * SIDE, l))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let leap = match floor {
        Some((_, l)) => Some(Some(l)),
        None => falls(p, b, probe, from - half, pace, full, true).map(|(at, wall)| {
            let (_, extra, arc) = Some(at)
                .filter(|at| flat((*at - from).as_vec3(), up).length() >= WALL_LEAP)
                .and_then(|at| arc_to(p, b, probe, from, at, speed))?;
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
        return near.then_some(Edge::Leap(leap, dir, d));
    }
    Some(Edge::Stop(dir, d))
}

/// The floor past the edge at `lip` to leap to going `dir` from `from` (the body's center
/// at the takeoff): one the feet reach within a drop the legs take, that goes on past the
/// landing, by an arc nothing stands in. Of all such the one a leap at the run's own pace
/// comes down on.
fn landing(
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    from: DVec3,
    lip: DVec3,
    dir: Vec3,
    speed: f32,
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
            .ray(over + upd * top as f64, -up, top + FREE_DROP)
            .filter(|h| h.distance > 0.0 && h.normal.dot(up) >= b.stands())
            // (With room to stand up in.)
            .filter(|h| probe.ray(h.point + upd * 0.1, up, b.height).is_none())
        else {
            continue;
        };
        let room = room(b, probe, h.point, dir);
        if !room {
            continue;
        }
        let to = h.point + half;
        let Some((need, extra, arc)) = arc_to(p, b, probe, from, to, speed) else {
            continue;
        };
        let off = (need - speed).abs();
        if best.is_none_or(|(o, _)| off < o) {
            best = Some((
                off,
                Leap {
                    element: h.entity,
                    aim: Aim::Floor,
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
            && target::open(probe, from, arc, up, g_up, g_down))
        .then_some((need, base + raise, arc))
    })
}

/// Whether a floor has room to land on at `at` going `dir`: it goes on past where the feet
/// come down (followed down a roof that slopes), came before it, and is there to both
/// sides.
fn room(b: &Body, probe: &Probe, at: DVec3, dir: Vec3) -> bool {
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
        && (0..(ROOM / STEP).ceil() as usize).all(|_| {
            floor_at(on + (dir * STEP).as_dvec3())
                .map(|f| on = f.point)
                .is_some()
        })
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
                    h.normal.dot(up) >= b.stands() && room(b, probe, h.point, along)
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
