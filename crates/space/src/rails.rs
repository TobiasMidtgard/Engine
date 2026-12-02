//! Coasting through time warp. While the space clock runs faster than real time, physics
//! can't keep up with a ship in orbit, so the space module flies every free physics body that
//! is out in space on its path instead ([`OnRails`]): around the body whose sphere of
//! influence holds it, on its exact Kepler path where the other bodies' pull is negligible
//! and integrated through all of their pulls where it is not (see [`crate::nbody`]: a ship
//! sent toward the Moon feels Earth, Moon and Sun the whole way), switching its origin to the
//! next body where it crosses a sphere's edge, and handing it back to physics, with the same
//! position and motion, when the warp drops.
//!
//! A ship that coasts down into a body's air (or into low space over an airless body) drops the
//! warp back to real time there, so physics flies the reentry or the landing.
//!
//! Engines still work on the rails: a railed ship's `ExternalForce` (over its mass) bends its
//! path through the sped-up time, in short steps, and turning the ship (its `Transform`)
//! points the burn, so a game can fly maneuvers at any warp.

use std::collections::HashSet;

use engine_core::math::{DQuat, DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_world::SimulationFocus;
use engine_world::physics::{
    BodyKind as Motion, ExternalForce, MassProperties, RigidBody, Velocity,
};

use crate::conic::Conic;
use crate::nbody::{Coast, Progress, closest};
use crate::orbit::Orbit;
use crate::{
    BodyKind, BodyState, CelestialBody, FrameRef, Parked, SpaceClock, SpaceFrame, SpaceSettings,
    SpaceState, anchor_index, collect_bodies, frame_for, propagate,
};

/// A ship (or any free body) the space module is flying on its path through time warp. The
/// module puts it on and takes it off; read it for maps and flight displays.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct OnRails {
    /// The body it falls around.
    pub around: String,
    /// Its osculating path around that body (the Kepler path through where it is now and how
    /// it moves), in inertial axes (see [`SpaceState::to_inertial`]).
    pub conic: Conic,
    /// Its attitude in inertial axes, held while it coasts.
    pub attitude: DQuat,
    /// Space clock time it has been flown to.
    checked: f64,
    /// The world-from-inertial turn it was placed with, and the rotation it was given, so a
    /// turn the game makes between frames is kept.
    placed: (DQuat, Quat),
    /// How it is being flown (on its conic or integrated), carried from frame to frame so the
    /// path doesn't depend on the frames.
    coast: Coast,
}

/// Keeps a body off the rails (something the game moves itself while time is sped up).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct NoRails;

/// How coasting went (for tests, tools and flight displays).
#[derive(Resource, Debug, Clone, Default)]
pub struct RailsLog {
    /// Times a coasting ship reached air or low space and dropped the warp to real time.
    pub warp_drops: u64,
    /// Switches from one body's sphere of influence to another's.
    pub handoffs: u64,
    /// Space clock rate seen last frame (space seconds per world second).
    pub rate: f64,
    /// Last frame: integrator steps taken for coasting ships, ships flown on their exact
    /// conics and integrated, and integrated ships shown a little ahead of where their
    /// integration had got to (out of steps for the frame; see [`STEPS_PER_FRAME`]).
    pub steps: u64,
    pub on_conics: u32,
    pub integrated: u32,
    pub behind: u32,
    /// Last frame's time flying ships on rails, ms.
    pub cost_ms: f64,
    last_clock: Option<f64>,
}

/// Integrator steps a frame for coasting ships, the ship in focus and burning ships aside:
/// about 0.5 ms on the VM (a step of a ship around Earth or the Moon costs about 4 µs). At
/// 100,000x that integrates ~50 ships on their way to the Moon or in high Earth orbit, or 9
/// in low lunar orbit, every frame; ships on exact conics (low orbits, ~0.1 µs) don't count.
/// Ships past the budget are shown on their osculating conic from where their integration
/// has got to (tens of meters off at most over a frame) and catch up in the frames after:
/// the integration itself never depends on the frames.
pub const STEPS_PER_FRAME: usize = 120;

/// One body as the rails see it.
pub(crate) struct Body {
    pub name: String,
    pub mu: f64,
    pub soi: f64,
    /// Distance from the center below which coasting stops (top of the air, or low space).
    pub floor: f64,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub orbit: Orbit,
    pub star: bool,
}

impl Body {
    /// Position and velocity relative to its parent at `t` (as [`propagate`] has it).
    pub fn relative(&self, parent_mu: f64, t: f64) -> (DVec3, DVec3) {
        self.orbit.state_at(parent_mu + self.mu, t)
    }
}

/// The rails' table of `bodies` (spheres of influence as of time `t`).
pub(crate) fn table_of(bodies: &[CelestialBody], t: f64) -> Vec<Body> {
    let list: Vec<(Entity, CelestialBody)> = bodies
        .iter()
        .map(|b| (Entity::PLACEHOLDER, b.clone()))
        .collect();
    let states = propagate(&list, t);
    table(&list, &states)
}

fn table(bodies: &[(Entity, CelestialBody)], states: &[BodyState]) -> Vec<Body> {
    let mut list: Vec<Body> = bodies
        .iter()
        .zip(states)
        .map(|((_, b), s)| {
            let air = b
                .air
                .map_or(0.0, |a| a.top_m as f64)
                .max(b.atmosphere.map_or(0.0, |a| a.thickness_m as f64));
            let floor = if b.kind == BodyKind::Star {
                b.radius_m * 2.0
            } else {
                b.radius_m + air.max(b.radius_m * 0.008)
            };
            Body {
                name: b.name.clone(),
                mu: b.mu,
                soi: s.soi_m,
                floor,
                parent: s.parent,
                children: Vec::new(),
                orbit: b.orbit,
                star: b.kind == BodyKind::Star,
            }
        })
        .collect();
    for i in 0..list.len() {
        if let Some(p) = list[i].parent {
            list[p].children.push(i);
        }
    }
    list
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Event {
    /// Down into the air or low space.
    Floor,
    /// Out of the body's sphere of influence, into its parent's.
    Leave,
    /// Into a moon's (or planet's) sphere of influence.
    Enter(usize),
}

/// A sphere of influence is entered a little inside its edge, so a ship that just left one
/// doesn't fall straight back in.
pub(crate) const ENTER: f64 = 0.995;

/// The first time in `lo..hi` where `hit` holds (it doesn't at `lo` and does at `hi`).
pub(crate) fn bisect(mut lo: f64, mut hi: f64, hit: impl Fn(f64) -> bool) -> f64 {
    for _ in 0..80 {
        if hi - lo <= 1e-3 {
            break;
        }
        let mid = 0.5 * (lo + hi);
        if hit(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    hi
}

/// The first event on `conic` around body `p` after `t0`, up to `t1`.
pub(crate) fn next_event(
    conic: &Conic,
    p: usize,
    bodies: &[Body],
    t0: f64,
    t1: f64,
) -> Option<(f64, Event)> {
    let b = &bodies[p];
    let (rp, ra) = (conic.periapsis(), conic.apoapsis());
    let floor = rp < b.floor;
    let leave = b.soi.is_finite() && ra > b.soi;
    let moons: Vec<usize> = b
        .children
        .iter()
        .copied()
        .filter(|&c| {
            let o = &bodies[c].orbit;
            let reach = bodies[c].soi;
            let (near, far) = (
                o.semi_major_axis_m * (1.0 - o.eccentricity),
                o.semi_major_axis_m * (1.0 + o.eccentricity),
            );
            ra >= near - reach && rp <= far + reach
        })
        .collect();
    if !floor && !leave && moons.is_empty() || t1 <= t0 {
        return None;
    }
    // Steps short enough that each holds at most one turn point of the distance, and that the
    // ship moves no more than a quarter of a moon's sphere against it.
    let mut h = t1 - t0;
    if let Some(period) = conic.period() {
        h = h.min(period / 8.0);
    }
    let fastest = conic.max_speed();
    for &c in &moons {
        let o = &bodies[c].orbit;
        let near = (o.semi_major_axis_m * (1.0 - o.eccentricity)).max(1.0);
        let speed = (b.mu * (2.0 / near - 1.0 / o.semi_major_axis_m))
            .max(0.0)
            .sqrt();
        h = h.min(0.25 * bodies[c].soi / (fastest + speed).max(1.0));
    }
    let n = ((t1 - t0) / h).ceil().clamp(1.0, 4096.0) as usize;
    let step = (t1 - t0) / n as f64;
    let at = |t: f64| conic.state_at(t);
    let radial = |t: f64| {
        let (r, v) = at(t);
        r.dot(v)
    };
    let dist = |t: f64| at(t).0.length();
    let moon_dist = |c: usize, t: f64| {
        let (r, _) = bodies[c].relative(b.mu, t);
        (at(t).0 - r).length()
    };
    let mut a = t0;
    let mut radial_a = radial(a);
    for i in 1..=n {
        let e = if i == n { t1 } else { t0 + step * i as f64 };
        let radial_e = radial(e);
        let mut found: Option<(f64, Event)> = None;
        let mut take = |t: f64, ev: Event| {
            if found.as_ref().is_none_or(|(f, _)| t < *f) {
                found = Some((t, ev));
            }
        };
        if floor {
            // Lowest point of this step: its periapsis, if it passes one.
            let low = if radial_a < 0.0 && radial_e >= 0.0 {
                bisect(a, e, |t| radial(t) >= 0.0)
            } else {
                e
            };
            if dist(low) < b.floor {
                take(bisect(a, low, |t| dist(t) < b.floor), Event::Floor);
            }
        }
        if leave {
            let high = if radial_a > 0.0 && radial_e <= 0.0 {
                bisect(a, e, |t| radial(t) <= 0.0)
            } else {
                e
            };
            if dist(high) > b.soi {
                take(bisect(a, high, |t| dist(t) > b.soi), Event::Leave);
            }
        }
        for &c in &moons {
            let edge = bodies[c].soi * ENTER;
            if moon_dist(c, e) < edge {
                take(bisect(a, e, |t| moon_dist(c, t) < edge), Event::Enter(c));
            }
        }
        if found.is_some() {
            return found;
        }
        a = e;
        radial_a = radial_e;
    }
    None
}

/// Why a [`Leg`] of a predicted path ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegEnd {
    /// The time asked for ran out.
    Horizon,
    /// Down into the body's air (or low space over an airless body): physics takes over.
    Floor,
    /// Out of the body's sphere of influence into its parent's.
    Leave,
    /// Into the sphere of influence of the body with this index.
    Enter(usize),
}

/// One piece of a predicted path: free fall around one body.
#[derive(Debug, Clone, PartialEq)]
pub struct Leg {
    /// Index of the body (in the list given to [`predict`]).
    pub body: usize,
    /// The osculating path where the leg starts, relative to that body (inertial axes): the
    /// whole leg when it is flown on its exact conic ([`Leg::kepler`]).
    pub conic: Conic,
    pub start: f64,
    pub end: f64,
    pub ends: LegEnd,
    /// Points along the leg, from its start to its end: (time, position, velocity) relative
    /// to the body. The integrator's own steps, or samples of the conic.
    pub points: Vec<(f64, DVec3, DVec3)>,
    /// The closest pass to the body's center along the leg: (time, distance in meters).
    pub lowest: (f64, f64),
    /// Flown on the exact conic (the other bodies' pull negligible along it).
    pub kepler: bool,
}

impl Leg {
    /// Position and velocity relative to the body where the leg ends.
    pub fn end_state(&self) -> (DVec3, DVec3) {
        self.points
            .last()
            .map_or_else(|| self.conic.state_at(self.end), |p| (p.1, p.2))
    }
}

/// A leg being drawn up while [`predict`] coasts along it.
struct Draft {
    body: usize,
    conic: Conic,
    start: f64,
    points: Vec<(f64, DVec3, DVec3)>,
    lowest: (f64, f64),
    kepler: bool,
}

impl Draft {
    fn new(coast: &Coast, table: &[Body], t: f64) -> Self {
        let (r, v) = coast.state(t);
        Self {
            body: coast.body,
            conic: Conic::new(r, v, table[coast.body].mu, t),
            start: t,
            points: vec![(t, r, v)],
            lowest: (t, r.length()),
            kepler: coast.is_kepler(),
        }
    }

    fn low(&mut self, l: Option<(f64, f64)>) {
        if let Some(l) = l
            && l.1 < self.lowest.1
        {
            self.lowest = l;
        }
    }

    fn point(&mut self, t: f64, (r, v): (DVec3, DVec3)) {
        self.low(Some((t, r.length())));
        self.points.push((t, r, v));
    }

    fn finish(mut self, end: f64, last: (DVec3, DVec3), ends: LegEnd) -> Leg {
        if self.kepler {
            // Samples of the conic, and its lowest point.
            let span = end - self.start;
            let period = self.conic.period();
            let n = period.map_or(128.0, |p| span / p * 128.0).clamp(2.0, 512.0) as usize;
            self.points.truncate(1);
            for i in 1..n {
                let t = self.start + span * i as f64 / n as f64;
                let (r, v) = self.conic.state_at(t);
                self.points.push((t, r, v));
            }
            let piece = period.map_or(span, |p| p / 8.0);
            let conic = self.conic;
            self.low(Some(closest(|t| conic.state_at(t), self.start, end, piece)));
        }
        self.point(end, last);
        Leg {
            body: self.body,
            conic: self.conic,
            start: self.start,
            end,
            ends,
            points: self.points,
            lowest: self.lowest,
            kepler: self.kepler,
        }
    }
}

/// The path a craft coasting on `conic` around `bodies[body]` from `conic.epoch` will fly up
/// to `until` (space clock seconds), leg by leg from one sphere of influence to the next,
/// with exactly the code the rails fly it with: what a map draws ahead of a ship, and what
/// transfer planning checks against (at most `max_legs` legs).
pub fn predict(
    bodies: &[CelestialBody],
    body: usize,
    conic: Conic,
    until: f64,
    max_legs: usize,
) -> Vec<Leg> {
    let table = table_of(bodies, conic.epoch);
    let mut legs = Vec::new();
    let mut coast = Coast::start(&table, body, conic.position, conic.velocity, conic.epoch);
    let mut leg = Draft::new(&coast, &table, conic.epoch);
    for _ in 0..1_000_000 {
        match coast.next(&table, until) {
            Progress::Step { t1, lowest, .. } => {
                leg.low(lowest);
                leg.point(t1, coast.state(t1));
            }
            Progress::Reached => {
                let from = leg.points.last().map_or(leg.start, |p| p.0);
                let c = &coast;
                leg.low(Some(closest(|t| c.state(t), from, until, until - from)));
                legs.push(leg.finish(until, coast.state(until), LegEnd::Horizon));
                return legs;
            }
            Progress::Floor(at) => {
                legs.push(leg.finish(at, coast.state(at), LegEnd::Floor));
                return legs;
            }
            Progress::Handoff {
                at,
                before,
                ends,
                lowest,
                ..
            } => {
                leg.low(lowest);
                let ends = match ends {
                    Event::Enter(c) => LegEnd::Enter(c),
                    _ => LegEnd::Leave,
                };
                let next = Draft::new(&coast, &table, at);
                legs.push(std::mem::replace(&mut leg, next).finish(at, before, ends));
                if legs.len() >= max_legs.max(1) {
                    return legs;
                }
            }
        }
    }
    legs
}

/// World seconds physics has stepped since [`fly`] last ran (summed in `FixedUpdate`): how
/// far a ship physics flew this frame has got, whatever the warp was when the clock ran.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub(crate) struct SteppedSinceRails(pub f64);

pub(crate) fn count_step(time: Res<Time>, mut stepped: ResMut<SteppedSinceRails>) {
    stepped.0 += time.delta_secs_f64();
}

/// After the space module has placed the bodies (`PostUpdate`): fly coasting ships on rails
/// while the clock runs fast, put free bodies out in space on rails, and hand them back to
/// physics when it slows to real time.
pub fn fly(world: &mut World) {
    let clock = *world.resource::<SpaceClock>();
    let settings = world.resource::<SpaceSettings>().clone();
    let t = clock.seconds;
    let dt = world.resource::<Time>().delta_secs_f64();
    let physics_stepped = std::mem::take(&mut world.resource_mut::<SteppedSinceRails>().0);
    let mut log = world.resource::<RailsLog>().clone();
    let last = log.last_clock.replace(t).unwrap_or(t);
    // Space seconds per world second. The clock's own warp unless it follows the weather's
    // time, whose rate is measured (smoothed: the clock ticks in fixed steps).
    log.rate = if clock.paused {
        0.0
    } else if settings.follow_world_clock {
        let seen = if dt > 0.0 { (t - last) / dt } else { 1.0 };
        let k = (dt / 0.5).clamp(0.0, 1.0);
        log.rate + (seen - log.rate) * k
    } else {
        clock.warp
    };
    let fast = log.rate > settings.rails_above_warp;

    let mut on_rails = world.query::<(Entity, &OnRails)>();
    let railed: Vec<(Entity, OnRails)> =
        on_rails.iter(world).map(|(e, r)| (e, r.clone())).collect();
    // Real time again: each ship is placed where its path has it now, and physics carries on
    // from there. This frame's clock already ran at the old warp, so a ship handed back where
    // the rails left it last frame was that much behind its path: dropping from 100 000x to
    // real time in one go put a ship bound for the Moon 28 min behind it, and it missed.
    let leaving = !fast;
    if leaving && railed.is_empty() {
        *world.resource_mut::<RailsLog>() = log;
        return;
    }

    let bodies = collect_bodies(world);
    if bodies.is_empty() {
        *world.resource_mut::<RailsLog>() = log;
        return;
    }
    let frame = world.resource::<SpaceFrame>().clone();
    let states = propagate(&bodies, t);
    let table = table(&bodies, &states);
    let anchor = anchor_index(&states, &frame);
    let map = frame_for(&states[anchor], &frame);
    let here = FrameRef {
        anchor: &states[anchor],
        rotating: frame.rotating,
        map,
    };

    // Free bodies out in space go on rails, from where physics has them now.
    let parked: HashSet<Entity> = world
        .resource::<Parked>()
        .bodies
        .values()
        .flatten()
        .map(|p| p.entity)
        .collect();
    let mut free = world.query_filtered::<(Entity, &Transform, &Velocity, &RigidBody), (
        Without<ChildOf>,
        Without<CelestialBody>,
        Without<NoRails>,
        Without<OnRails>,
    )>();
    let candidates: Vec<(Entity, Transform, Velocity)> = free
        .iter(world)
        .filter(|(e, _, _, rb)| rb.kind == Motion::Dynamic && !parked.contains(e))
        .map(|(e, tf, v, _)| (e, *tf, *v))
        .collect();
    let mut flights = railed;
    if !candidates.is_empty() && !leaving {
        // Physics has already stepped them this frame, in world seconds: their state is of
        // that much space time after the last frame, and the rails go on from there (taken as
        // of the last frame, a ship in low orbit started its rails a step behind: 130 m and
        // 0.14 m/s off its orbit).
        // (Counted step by step, not the clock's span over the warp: the warp may have been
        // raised after the clock ran this frame.)
        let stepped = if log.rate > 0.0 {
            physics_stepped.clamp(0.0, (t - last).max(0.0))
        } else {
            0.0
        };
        let last = last + stepped;
        let then = if last != t {
            propagate(&bodies, last)
        } else {
            states.clone()
        };
        let then_anchor = anchor_index(&then, &frame);
        let then_map = frame_for(&then[then_anchor], &frame);
        let was = FrameRef {
            anchor: &then[then_anchor],
            rotating: frame.rotating,
            map: then_map,
        };
        let probe = SpaceState {
            bodies: then.clone(),
            ..Default::default()
        };
        for (e, tf, v) in candidates {
            let r = then_map.0.inverse() * (tf.translation - then_map.1);
            let vel = then_map.0.inverse() * v.linear.as_dvec3() + was.velocity_at(r);
            let Some(p) = probe.dominant(r) else {
                continue;
            };
            let rel = r - then[p].inertial_position;
            if rel.length() < table[p].floor {
                continue;
            }
            let rel_v = vel - then[p].inertial_velocity;
            let rails = OnRails {
                around: table[p].name.clone(),
                conic: Conic::new(rel, rel_v, table[p].mu, last),
                attitude: (then_map.0.inverse() * tf.rotation.as_dquat()).normalize(),
                checked: last,
                placed: (then_map.0, tf.rotation),
                coast: Coast::start(&table, p, rel, rel_v, last),
            };
            flights.push((e, rails));
        }
    }

    // The ship in focus first, then the ships furthest behind.
    let started = std::time::Instant::now();
    let focus: HashSet<Entity> = {
        let mut q = world.query_filtered::<Entity, With<SimulationFocus>>();
        q.iter(world).collect()
    };
    flights.sort_by(|a, b| {
        let key = |f: &(Entity, OnRails)| (!focus.contains(&f.0), f.1.coast.valid_until());
        key(a)
            .partial_cmp(&key(b))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.0.cmp(&b.0))
    });
    let mut budget = STEPS_PER_FRAME;
    (log.steps, log.on_conics, log.integrated, log.behind) = (0, 0, 0, 0);
    for (e, mut rails) in flights {
        let Some(p) = table.iter().position(|b| b.name == rails.around) else {
            world.entity_mut(e).remove::<OnRails>();
            continue;
        };
        let mut coast = rails.coast.clone();
        if coast.body != p || !coast.fits(&table) {
            // The bodies changed: start again from where it is.
            let c = rails.conic.at(rails.checked);
            coast = Coast::start(&table, p, c.position, c.velocity, rails.checked);
        }
        let entity = world.entity(e);
        // The game turned the ship since it was placed: hold the new attitude.
        if let Some(tf) = entity.get::<Transform>()
            && tf.rotation.angle_between(rails.placed.1) > 1e-5
        {
            rails.attitude = (rails.placed.0.inverse() * tf.rotation.as_dquat()).normalize();
        }
        // Its engines: thrust over mass, turned from the world's axes into inertial ones.
        let mass = entity
            .get::<MassProperties>()
            .map(|m| m.mass_kg)
            .filter(|m| *m > 0.0)
            .or_else(|| entity.get::<RigidBody>().and_then(|rb| rb.mass_kg));
        let accel = entity
            .get::<ExternalForce>()
            .zip(mass)
            .map(|(f, m)| map.0.inverse() * (f.force / m).as_dvec3())
            .filter(|a| a.length_squared() > 0.0);
        // Coasting goes on along the integrator's own steps; a burn is flown through the
        // frame's span with its push in the equations of motion.
        let mut steps = if focus.contains(&e) || accel.is_some() {
            usize::MAX
        } else {
            budget
        };
        let had = steps;
        let landed = match accel {
            None => coast.advance_within(&table, t, &mut log.handoffs, &mut steps),
            Some(a) => {
                // A burn starts from where it is now: catch up first.
                coast.advance(&table, rails.checked, &mut log.handoffs);
                coast.burn(&table, rails.checked, t, a, &mut log.handoffs)
            }
        };
        if had != usize::MAX {
            log.steps += (had - steps) as u64;
            budget = steps;
        }
        if coast.is_kepler() {
            log.on_conics += 1;
        } else {
            log.integrated += 1;
        }
        let p = coast.body;
        // Where it is now, around where its body is now (ahead of its integration on its
        // conic, if out of steps).
        let reached = coast.valid_until();
        let (r, v) = match landed {
            Some(at) => coast.state(at),
            None if reached < t => {
                log.behind += 1;
                let (r, v) = coast.state(reached);
                Conic::new(r, v, table[p].mu, reached).state_at(t)
            }
            None => coast.state(t),
        };
        let inertial = states[p].inertial_position + r;
        let velocity = states[p].inertial_velocity + v;
        let position = map.0 * inertial + map.1;
        let linear = map.0 * (velocity - here.velocity_at(inertial));
        let mut entity = world.entity_mut(e);
        let rotation = (map.0 * rails.attitude).normalize().as_quat();
        if let Some(mut tf) = entity.get_mut::<Transform>() {
            tf.translation = position;
            tf.rotation = rotation;
        }
        if let Some(mut vel) = entity.get_mut::<Velocity>() {
            vel.linear = linear.as_vec3();
            vel.angular = Vec3::ZERO;
        }
        if let Some(mut i) = entity.get_mut::<TransformInterpolation>() {
            i.reset();
        }
        if leaving {
            entity.remove::<OnRails>();
        } else if landed.is_some() {
            entity.remove::<OnRails>();
            log.warp_drops += 1;
            if !settings.follow_world_clock {
                world.resource_mut::<SpaceClock>().warp = 1.0;
            }
        } else {
            rails.around = table[p].name.clone();
            rails.conic = Conic::new(r, v, table[p].mu, t);
            rails.checked = t;
            rails.coast = coast;
            rails.placed = (map.0, rotation);
            entity.insert(rails);
        }
    }
    log.cost_ms = started.elapsed().as_secs_f64() * 1e3;
    *world.resource_mut::<RailsLog>() = log;
}
