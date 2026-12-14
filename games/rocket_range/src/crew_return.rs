//! The crew ship comes home from the station, as a Soyuz does (Soyuz MS-26, 19-20 April 2025:
//! undocked 21:57 UTC, deorbit burn 00:26, landed 01:20 UTC, 3 h 23 min later; ESA's account of
//! a Soyuz return, "The voyage home"):
//!
//! 1. **The day.** The ship waits at the station for a pass that brings it down by the range in
//!    daylight: the station's orbit is fixed among the stars and the Earth turns under it, so
//!    its ground track passes close enough to the landing site only on some orbits of some
//!    days. [`plan_return`] scans the coming weeks for those passes and works out each one's
//!    deorbit burn and landing in full (the burn, the coast, and the entry through the
//!    world's air, [`crate::entry::EntryModel`]); the first that lands within reach of the
//!    entry's steering, with the Sun up, is the one flown. The time warp runs the days by.
//! 2. **Undocking** at MS-26's time before the burn (2 h 29 min): the hooks open and the
//!    springs push the ship off at 0.1 m/s ([`Undock`]); six minutes on, some 20 m out, a
//!    15-second push on the thrusters takes it clear.
//! 3. **Deorbit burn** retrograde on the service module's engine, about 4½ minutes, planned
//!    again from where the ship really is five minutes before it, for the landing site.
//! 4. **Module separation** at 140 km, before the air: the service module is let go and burns
//!    up; the capsule turns its heat shield into the wind.
//! 5. **Guided entry** ([`crate::entry::EntryGuidance`]): the capsule's lift, rolled about the
//!    wind, steers it onto the landing site, 4 to 5 g at the peak.
//! 6. **Parachutes**: the drogue opens at 10.5 km and slows it from about 230 to 80 m/s; the
//!    main follows and lets it down at about 7 m/s.
//! 7. **Soft landing**: the motor in its base fires just over the ground (Soyuz's gamma-ray
//!    altimeter fires its six at about 0.7 m) and it touches down at 1.5 m/s or so.

use engine::prelude::*;
use engine::world::physics::Velocity;
use engine::world::{Atmospheres, Ground, VehicleControls, WeatherState, WindField};
use engine_space::{Conic, SpaceClock, SpaceState, dir_from_lat_lon};
use engine_vehicles::VehicleForces;
use engine_vehicles::rocket::docking::{Undock, Undocked};
use engine_vehicles::rocket::flight::piece_mass;
use engine_vehicles::rocket::rendezvous::HoldLvlh;
use engine_vehicles::rocket::{PartKind, Propellant, Rocket, Steer};

use crate::entry::{BankPlan, EntryGuidance, EntryModel, EntryPhase, EntrySample};
use crate::{PAD_LAT_DEG, PAD_LON_DEG};

const G0: f64 = 9.80665;
const EARTH_R: f64 = 6_371_000.0;

/// Soyuz MS-26's return and ESA's timeline of a Soyuz return, from undocking, s.
pub mod ms26 {
    /// The separation burn, 15 s on the thrusters about 20 m out.
    pub const SEPARATION_S: f64 = 6.0 * 60.0;
    pub const SEPARATION_BURN_S: f64 = 15.0;
    /// The deorbit burn starts (MS-26: undock 5:57 p.m. EDT, burn 8:26 p.m.), almost five
    /// minutes long, about 19 km from the station.
    pub const DEORBIT_S: f64 = 2.0 * 3600.0 + 29.0 * 60.0;
    pub const DEORBIT_BURN_S: f64 = 4.0 * 60.0 + 40.0;
    /// Module separation, and the entry interface 122 km up.
    pub const MODULE_SEPARATION_S: f64 = 2.0 * 3600.0 + 57.0 * 60.0;
    pub const ENTRY_S: f64 = 3.0 * 3600.0;
    pub const ENTRY_INTERFACE_M: f64 = 122_000.0;
    /// The parachute opens.
    pub const PARACHUTE_S: f64 = 3.0 * 3600.0 + 8.0 * 60.0;
    /// Touchdown (MS-26 landed at 9:20 p.m. EDT, 3 h 23 min after undocking).
    pub const LANDING_S: f64 = 3.0 * 3600.0 + 23.0 * 60.0;
    /// Peak deceleration on entry, g (ESA: four to five).
    pub const PEAK_G: (f64, f64) = (4.0, 5.0);
    /// The drogue slows the capsule from 230 to 80 m/s; the main to 7.2 m/s; the soft-landing
    /// motors to 1.5 m/s.
    pub const DROGUE_FROM_MS: f64 = 230.0;
    pub const DROGUE_TO_MS: f64 = 80.0;
    pub const MAIN_MS: f64 = 7.2;
    pub const TOUCHDOWN_MS: f64 = 1.5;
}

/// Where the capsule comes down: on the coastal plain 4 km west of the pad (inland; the sea is
/// to the east).
pub const LANDING_LAT_DEG: f64 = PAD_LAT_DEG + 0.004;
pub const LANDING_LON_DEG: f64 = PAD_LON_DEG - 0.041;

/// The deorbit burn's planned size, m/s (the figure usually given for a Soyuz from the
/// station's height; re-planned for the landing site before it is flown).
pub const DEORBIT_MS: f64 = 128.0;
/// The bank the plan assumes through the entry, radians: lift partly up, so the guidance can
/// stretch or shorten either way.
const PLAN_BANK_RAD: f64 = 0.95;
/// A pass is flown when its landing lies within this of the site across the track, m (the
/// rest is steered out on entry).
pub const CROSSRANGE_MAX_M: f64 = 55_000.0;
/// The Sun at least this high over the landing site, degrees.
const SUN_MIN_DEG: f64 = 12.0;
/// How far ahead to look for a pass, s.
const SEARCH_S: f64 = 60.0 * 86_400.0;
/// The service module is let go this high, m.
const MODULE_SEPARATION_M: f64 = 140_000.0;
/// The drogue: opens below this height, and only with the air pushing under this, Pa.
const DROGUE_OPEN_M: f32 = 10_500.0;
const DROGUE_MAX_Q_PA: f32 = 16_000.0;
/// The main: opens below this height once the drogue has slowed the capsule (the air under
/// this, Pa: about 100 m/s at 8 km, where the drogue has it; the main opens reefed).
const MAIN_OPEN_M: f32 = 8_000.0;
const MAIN_MAX_Q_PA: f32 = 4_000.0;
/// The mains fill held reefed, over this many seconds, s (all at once they pulled 6 g).
const MAIN_OPEN_S: f32 = 14.0;
/// The soft-landing motor is loaded for this much speed, m/s (from the mains' 7 or so to
/// about 1.5).
const SOFT_LANDING_MS: f64 = 6.0;
/// Turning before the deorbit burn, s, and the burn is planned again this long before that.
const TURN_S: f64 = 240.0;
const PLAN_AHEAD_S: f64 = 60.0;

/// One landing chance: the deorbit burn and where it brings the capsule down.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ReturnPlan {
    /// Space clock at the middle of the deorbit burn.
    pub burn_at: f64,
    /// Its size, m/s.
    pub dv_ms: f64,
    /// Predicted: down at 4 km this long after the burn, s; the miss along and across the track
    /// (positive: beyond, right), m.
    pub fall_s: f64,
    pub along_m: f64,
    pub cross_m: f64,
    /// The Sun's height over the site at landing, degrees.
    pub sun_deg: f64,
    /// How many passes were looked at.
    pub passes: usize,
}

/// The Earth as the plan sees it: its turn and the Sun's place, at the planning time.
#[derive(Debug, Clone)]
pub struct EarthNow {
    pub t0: f64,
    pub mu: f64,
    /// Body to inertial at `t0`, and the spin (inertial axes, rad/s).
    pub orientation: DQuat,
    pub spin: DVec3,
    /// Toward the Sun from Earth (inertial), and the pole of Earth's orbit, at `t0`.
    pub sun: DVec3,
    pub ecliptic_pole: DVec3,
    pub year_rate: f64,
}

impl EarthNow {
    pub fn from_space(space: &SpaceState, t0: f64) -> Option<Self> {
        let e = space.body("Earth")?;
        let s = space.body("Sun")?;
        let r = e.inertial_position - s.inertial_position;
        let v = e.inertial_velocity - s.inertial_velocity;
        let h = r.cross(v);
        Some(Self {
            t0,
            mu: e.mu,
            orientation: e.orientation,
            spin: e.spin,
            sun: -r.normalize(),
            ecliptic_pole: h.normalize(),
            year_rate: h.length() / r.length_squared(),
        })
    }

    /// Inertial to the planet's own axes at space clock `t`.
    pub fn to_body(&self, t: f64) -> DQuat {
        let w = self.spin.length();
        let turn = DQuat::from_axis_angle(self.spin.normalize_or(DVec3::Y), w * (t - self.t0));
        (turn * self.orientation).inverse()
    }

    /// The spin in the planet's own axes.
    pub fn omega_body(&self) -> DVec3 {
        self.orientation.inverse() * self.spin
    }

    /// The Sun's height over the place `site` (planet axes, unit) at `t`, degrees.
    pub fn sun_deg(&self, site: DVec3, t: f64) -> f64 {
        let sun =
            DQuat::from_axis_angle(self.ecliptic_pole, self.year_rate * (t - self.t0)) * self.sun;
        let up = self.to_body(t).inverse() * site;
        up.dot(sun).clamp(-1.0, 1.0).asin().to_degrees()
    }

    /// Whether a point (inertial, from Earth's center) is out of Earth's shadow at `t`.
    pub fn sunlit(&self, r: DVec3, t: f64) -> bool {
        let sun =
            DQuat::from_axis_angle(self.ecliptic_pole, self.year_rate * (t - self.t0)) * self.sun;
        r.dot(sun) > 0.0 || (r - sun * r.dot(sun)).length() > EARTH_R
    }

    /// An inertial state (from Earth's center) in the planet's turning axes.
    pub fn body_state(&self, t: f64, r: DVec3, v: DVec3) -> (DVec3, DVec3) {
        let q = self.to_body(t);
        let rb = q * r;
        (rb, q * v - self.omega_body().cross(rb))
    }
}

/// Where a deorbit burn of `dv` at `burn_at` (centre, impulsive, retrograde) from `station`'s
/// path brings the capsule down: (seconds to 4 km, along-track and cross-track miss, m).
pub fn predict_landing(
    earth: &EarthNow,
    model: &EntryModel,
    path: &Conic,
    burn_at: f64,
    dv: f64,
    target: DVec3,
) -> Option<(f64, f64, f64)> {
    let (r, v) = path.state_at(burn_at);
    let v = v - v.normalize() * dv;
    // Coast on the new conic down to the top of the air (the prediction takes a capsule
    // still climbing above 200 km as skipped out).
    let fall = Conic::new(r, v, earth.mu, burn_at);
    let top = model.radius + 150_000.0;
    let below = |k: f64| {
        let (rk, vk) = fall.state_at(burn_at + k);
        rk.length() < top && rk.dot(vk) < 0.0
    };
    let mut k = 0.0;
    while !below(k) {
        k += 30.0;
        if k > 6_000.0 {
            return None;
        }
    }
    let (mut lo, mut hi) = ((k - 30.0).max(0.0), k);
    for _ in 0..20 {
        let mid = 0.5 * (lo + hi);
        if below(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let (r0, v0) = fall.state_at(burn_at + hi);
    let (rb0, _) = earth.body_state(burn_at, r, v);
    let (rb, vb) = earth.body_state(burn_at + hi, r0, v0);
    let p = model.predict_lateral(rb, vb, BankPlan::hold(PLAN_BANK_RAD), 0.0);
    if p.skipped {
        return None;
    }
    let rb = rb0;
    let end = p.end.normalize();
    let tg = target.normalize();
    // Along and across the great circle from the burn's point through the landing.
    let n = rb.normalize().cross(end).normalize();
    let cross = tg.dot(n).clamp(-1.0, 1.0).asin();
    let tp = (tg - n * tg.dot(n)).normalize();
    let along = end.cross(tp).dot(n).atan2(end.dot(tp));
    Some((hi + p.seconds, along * model.radius, -cross * model.radius))
}

/// The first pass from `earliest` (space clock, the middle of the burn) that lands the capsule
/// within [`CROSSRANGE_MAX_M`] of `target` (planet axes) with the Sun up there, scanning
/// [`SEARCH_S`] ahead along the station's `path`.
pub fn plan_return(
    earth: &EarthNow,
    model: &EntryModel,
    path: &Conic,
    earliest: f64,
    target: DVec3,
) -> Option<ReturnPlan> {
    let site = target.normalize();
    // The ground track's closest passes over the site: where the angle to it stops falling.
    let angle_at = |t: f64| {
        let (r, _) = path.state_at(t);
        (earth.to_body(t) * r).normalize().angle_between(site)
    };
    // The capsule comes down some 50 minutes after the burn.
    const FALL_S: f64 = 3_200.0;
    let step = 20.0;
    let mut t = earliest + FALL_S;
    let (mut a0, mut a1) = (angle_at(t - step), angle_at(t));
    let mut passes = 0;
    while t < earliest + SEARCH_S {
        let a2 = angle_at(t + step);
        if a1 <= a0 && a1 < a2 && a1 < 0.04 {
            passes += 1;
            if let Some(plan) = shoot_pass(earth, model, path, t - FALL_S, target, passes)
                && plan.burn_at >= earliest
            {
                return Some(plan);
            }
        }
        (a0, a1, t) = (a1, a2, t + step);
    }
    None
}

/// The deorbit burn for the pass whose closest point comes `guess` + ~50 min: its time
/// found by the secant method on the along-track miss.
fn shoot_pass(
    earth: &EarthNow,
    model: &EntryModel,
    path: &Conic,
    guess: f64,
    target: DVec3,
    passes: usize,
) -> Option<ReturnPlan> {
    let mut at = guess;
    let mut last: Option<(f64, f64)> = None;
    for _ in 0..12 {
        let got = predict_landing(earth, model, path, at, DEORBIT_MS, target);
        let (fall, along, cross) = got?;
        if along.abs() < 100.0 {
            let sun = earth.sun_deg(target.normalize(), at + fall + 600.0);
            if cross.abs() > CROSSRANGE_MAX_M || sun < SUN_MIN_DEG {
                return None;
            }
            // The station in sunlight as the ship leaves, for the crew's view (and the
            // pictures). The burn comes half an orbit before a landing in daylight: at night.
            let undock = at - ms26::DEORBIT_BURN_S * 0.5 - ms26::DEORBIT_S;
            if [undock + 60.0, undock + ms26::SEPARATION_S]
                .into_iter()
                .any(|k| !earth.sunlit(path.state_at(k).0, k))
            {
                return None;
            }
            return Some(ReturnPlan {
                burn_at: at,
                dv_ms: DEORBIT_MS,
                fall_s: fall,
                along_m: along,
                cross_m: cross,
                sun_deg: sun,
                passes,
            });
        }
        // The ground track runs at about 7 km/s; later when short.
        let slope = match last {
            Some((t1, a1)) if (at - t1).abs() > 1e-3 && (along - a1).abs() > 1.0 => {
                ((a1 - along) / (at - t1)).clamp(3_000.0, 12_000.0)
            }
            _ => 7_000.0,
        };
        last = Some((at, along));
        at += (along / slope).clamp(-600.0, 600.0);
    }
    None
}

/// The deorbit burn's size for a burn at `burn_at` from `path` that lands on `target`: the
/// secant method on the along-track miss.
pub fn size_burn(
    earth: &EarthNow,
    model: &EntryModel,
    path: &Conic,
    burn_at: f64,
    target: DVec3,
    guess: f64,
) -> Option<(f64, f64, f64)> {
    let mut dv = guess;
    let mut last: Option<(f64, f64)> = None;
    for _ in 0..12 {
        let (_, along, cross) = predict_landing(earth, model, path, burn_at, dv, target)?;
        if along.abs() < 50.0 {
            return Some((dv, along, cross));
        }
        // More speed off lands it shorter: some 40 km per m/s.
        let slope = match last {
            Some((d1, a1)) if (dv - d1).abs() > 1e-4 && (along - a1).abs() > 1.0 => {
                ((a1 - along) / (dv - d1)).clamp(-400_000.0, -5_000.0)
            }
            _ => -40_000.0,
        };
        last = Some((dv, along));
        dv = (dv - along / slope).clamp(DEORBIT_MS - 40.0, DEORBIT_MS + 60.0);
    }
    None
}

/// The capsule's parts once it has left the station and let go of its service module: the
/// piece with the crew cabin when the links at `port` and the ship's decouplers are cut.
pub fn capsule_parts(rocket: &Rocket, port: Option<usize>) -> Vec<usize> {
    let d = &rocket.design;
    let mut asm = rocket.assembly.clone();
    if let Some(port) = port {
        for l in asm.link.iter_mut() {
            if *l == Some(port) {
                *l = None;
            }
        }
    }
    let cabin = rocket
        .parts
        .iter()
        .copied()
        .find(|&i| d.parts[i].kind == PartKind::Command);
    let Some(cabin) = cabin else {
        return Vec::new();
    };
    // The decouplers on the cabin's side of the port.
    let ship: Vec<usize> = asm
        .pieces(cabin)
        .into_iter()
        .next()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| rocket.parts.contains(i))
        .collect();
    for &i in &ship {
        if d.parts[i].decoupler.is_some() {
            asm.fire(d, i);
        }
    }
    asm.pieces(cabin)
        .into_iter()
        .next()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| rocket.parts.contains(i))
        .collect()
}

/// Tunes the crew ship's parachutes for its return: the smaller is the drogue, opening high
/// and fast; the larger the main, opening once the drogue has slowed the capsule; and loads
/// the soft-landing motor for [`SOFT_LANDING_MS`] on `mass_kg`.
pub fn ready_for_landing(rocket: &mut Rocket, mass_kg: f32) {
    let parts = rocket.parts.clone();
    let chutes: Vec<usize> = parts
        .iter()
        .copied()
        .filter(|&i| rocket.design.parts[i].parachute.is_some())
        .collect();
    let biggest = chutes
        .iter()
        .filter_map(|&i| rocket.design.parts[i].parachute.as_ref())
        .map(|c| c.area_m2)
        .fold(0.0f32, f32::max);
    for &i in &chutes {
        let c = rocket.design.parts[i]
            .parachute
            .as_mut()
            .expect("a parachute");
        if c.area_m2 < biggest {
            c.cd = 0.6;
            c.deploy_altitude_m = DROGUE_OPEN_M;
            c.max_q_pa = DROGUE_MAX_Q_PA;
        } else {
            c.deploy_altitude_m = MAIN_OPEN_M;
            c.max_q_pa = MAIN_MAX_Q_PA;
            c.open_s = MAIN_OPEN_S;
        }
    }
    for &i in &parts {
        let Some(e) = rocket.design.parts[i].engine.as_ref() else {
            continue;
        };
        if e.propellant != Propellant::Solid {
            continue;
        }
        // The motor burns against the weight too, less what the mains still hold up (all of
        // it at their sinking speed, none once stopped: about half on the way).
        let a = e.thrust_sl_n as f64 / mass_kg.max(1.0) as f64;
        let dv = SOFT_LANDING_MS * a / (a - 0.5 * G0).max(1.0);
        let kg = mass_kg as f64 * dv / (e.isp_sl_s as f64 * G0);
        rocket.fuel[i] = rocket.fuel[i].min(kg as f32);
    }
}

/// Where the cabin's own mass sits from its middle, m: off the axis and low, toward the
/// heat shield, the crew couches and equipment placed so, as in every lifting capsule
/// (Apollo's centre of mass 0.14 m off its axis on a 1.96 m radius; Soyuz trims about 25°
/// off the wind at a lift-to-drag near 0.25). This puts the whole capsule's 0.27 m off and
/// 1.0 m over its shield's face: it trims at 27° at a lift-to-drag of 0.23.
pub const BALLAST_OFFSET_M: Vec3 = Vec3::new(0.40, -0.60, 0.0);

/// Puts the crew capsule's (in `cabin`) centre of mass [`BALLAST_OFFSET_M`] off its axis, so
/// the air trims it at an angle and it flies on its lift.
pub fn trim_ballast(rocket: &mut Rocket, cabin: &[usize]) {
    for &i in cabin {
        let p = &mut rocket.design.parts[i];
        if p.kind == PartKind::Command && p.mass_offset_m == Vec3::ZERO {
            p.mass_offset_m = BALLAST_OFFSET_M;
        }
    }
}

/// What the wind carries the capsule (`rocket`) over the ground from its mains opening to
/// touchdown at the site (`target`, the planet's axes, m from its centre): the wind sampled
/// over the site every 250 m down, each slice at the time the capsule sinks through it (its
/// sink speed growing as the air thins), in the planet's axes, m, along the ground.
fn main_drift(
    rocket: &Rocket,
    earth: &engine_space::BodyState,
    wind: &WindField,
    target: DVec3,
) -> DVec3 {
    let d = &rocket.design;
    let mains: Vec<&engine_vehicles::rocket::ParachuteSpec> = rocket
        .parts
        .iter()
        .filter_map(|&i| d.parts[i].parachute.as_ref())
        .collect();
    let biggest = mains.iter().map(|c| c.area_m2).fold(0.0f32, f32::max);
    let drag: f64 = mains
        .iter()
        .filter(|c| c.area_m2 >= biggest)
        .map(|c| (c.area_m2 * c.cd) as f64)
        .sum();
    if drag <= 0.0 {
        return DVec3::ZERO;
    }
    let (mass, _, _) = piece_mass(d, &rocket.parts, &rocket.fuel);
    let sink_sl = (2.0 * mass as f64 * G0 / (1.225 * drag)).sqrt();
    let up = target.normalize();
    let step = 250.0;
    let mut drift_w = DVec3::ZERO;
    let mut h = MAIN_OPEN_M as f64;
    while h > 0.0 {
        let mid = h - 0.5 * step;
        let at = earth.world_position + earth.world_rotation * (up * (earth.radius_m + mid));
        let sink = sink_sl * (mid / 17_000.0).exp();
        drift_w += wind.sample(at).as_dvec3() * (step / sink);
        h -= step;
    }
    let drift = earth.world_rotation.inverse() * drift_w;
    drift - up * drift.dot(up)
}

/// Readies the ship's engine for the deorbit burn: lights it (throttle closed) when its
/// staging press is the next.
fn arm_engine(rocket: &mut Rocket) {
    let d = &rocket.design;
    let next_lights = d.sequence().get(rocket.next_stage).is_some_and(|e| {
        e.activate.iter().filter_map(|p| d.slot(*p)).all(|s| {
            d.parts[s]
                .engine
                .as_ref()
                .is_some_and(|e| e.propellant != Propellant::Solid)
        })
    });
    if next_lights {
        rocket.stage_requests += 1;
    }
}

/// Where the return is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReturnPhase {
    /// Docked, the day's pass not yet found.
    #[default]
    Planning,
    /// Docked, waiting for the undocking.
    Waiting,
    /// Hooks open; backing away.
    Undocking,
    /// Clear of the station, coasting to the deorbit burn.
    Coast,
    Deorbit,
    /// Burn done, falling to the air.
    Falling,
    /// Capsule alone, in the air.
    Entry,
    Parachutes,
    Down,
    Failed,
}

/// The return's state over time.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ReturnSample {
    /// Since undocking, s.
    pub t: f64,
    pub altitude_m: f64,
    /// Against the ground, m/s.
    pub speed_ms: f64,
    /// Felt, g.
    pub g: f64,
    pub range_station_m: f64,
    /// The orbit's lowest point over the sea, m.
    pub perigee_m: f64,
}

/// The return of the crew ship, flown by itself (see the module docs). On an entity of its own;
/// name the station (with the ship docked at `port`).
#[derive(Component, Debug, Clone)]
pub struct CrewReturn {
    pub station: Entity,
    pub port: usize,
    pub ship: Option<Entity>,
    pub phase: ReturnPhase,
    pub target_lat_deg: f64,
    pub target_lon_deg: f64,
    /// Earliest undocking (space clock).
    pub earliest: f64,
    pub plan: Option<ReturnPlan>,
    /// Space clock at undocking (planned, then flown).
    pub undock_at: f64,
    /// Since undocking, s: each event's time and a line about it.
    pub events: Vec<(f64, String)>,
    pub notes: Vec<String>,
    pub track: Vec<ReturnSample>,
    pub entry: Vec<EntrySample>,
    /// The deorbit burn: size as flown, m/s, its planned size, ignition and cut-off (since
    /// undocking), and the distance to the station at ignition, m.
    pub deorbit_ms: f64,
    pub deorbit_planned_ms: f64,
    pub deorbit_from: f64,
    pub deorbit_to: f64,
    pub deorbit_range_m: f64,
    pub separation_ms: f64,
    pub peak_g: f64,
    /// Under the drogue: speed when it opened and when the main took over, m/s; under the main
    /// just before the motor, m/s.
    pub drogue_from_ms: f64,
    pub drogue_to_ms: f64,
    pub main_ms: f64,
    /// Soft landing: the height it fired at, m, and the touchdown speed, m/s.
    pub motor_height_m: f64,
    pub touchdown_ms: f64,
    /// Down: where (degrees) and how far from the site, m, and when (since undocking).
    pub landed_lat_deg: f64,
    pub landed_lon_deg: f64,
    pub miss_m: f64,
    /// How far upwind of the site the entry was aimed for the drift under the mains, m.
    pub aim_off_m: f64,
    pub landed_s: f64,
    /// The next event's space clock time (the warp runs up to it).
    pub next_at: f64,
    /// Under the parachutes: the heat shield's height over the ground, m.
    pub height_m: f64,
    burn: Option<Burn>,
    seen: [bool; 8],
    sample_at: f64,
    speed_was: f64,
    down_for: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Burn {
    /// Inertial, m/s.
    dv: DVec3,
    ignite_at: f64,
    max_s: f64,
    lit: bool,
    flown: f64,
    cut: Option<f64>,
}

impl CrewReturn {
    pub fn new(station: Entity, port: usize, earliest: f64) -> Self {
        Self {
            station,
            port,
            ship: None,
            phase: ReturnPhase::Planning,
            target_lat_deg: LANDING_LAT_DEG,
            target_lon_deg: LANDING_LON_DEG,
            earliest,
            plan: None,
            undock_at: 0.0,
            events: Vec::new(),
            notes: Vec::new(),
            track: Vec::new(),
            entry: Vec::new(),
            deorbit_ms: 0.0,
            deorbit_planned_ms: 0.0,
            deorbit_from: 0.0,
            deorbit_to: 0.0,
            deorbit_range_m: 0.0,
            separation_ms: 0.0,
            peak_g: 0.0,
            drogue_from_ms: 0.0,
            drogue_to_ms: 0.0,
            main_ms: 0.0,
            motor_height_m: 0.0,
            touchdown_ms: 0.0,
            landed_lat_deg: 0.0,
            landed_lon_deg: 0.0,
            miss_m: 0.0,
            aim_off_m: 0.0,
            landed_s: 0.0,
            next_at: 0.0,
            height_m: f64::INFINITY,
            burn: None,
            seen: [false; 8],
            sample_at: 0.0,
            speed_was: 0.0,
            down_for: 0.0,
        }
    }

    fn note(&mut self, t: f64, s: String) {
        let line = if self.phase as u8 >= ReturnPhase::Undocking as u8 {
            format!(
                "U+{} {s}",
                crate::rendezvous::clock_text(t - self.undock_at)
            )
        } else {
            s
        };
        engine::core::log::info!("crew return: {line}");
        self.notes.push(line);
    }

    fn event(&mut self, t: f64, what: &str) {
        self.events.push((t - self.undock_at, what.to_string()));
    }

    /// The event named `what`, since undocking.
    pub fn event_at(&self, what: &str) -> Option<f64> {
        self.events.iter().find(|e| e.1 == what).map(|e| e.0)
    }

    /// Since undocking, s.
    pub fn since(&self, t: f64) -> f64 {
        t - self.undock_at
    }
}

/// The station: its parts that are the ship's (what hangs from the visitors' port).
fn station_state(
    space: &SpaceState,
    gravity: &engine::world::Gravity,
    forces: &VehicleForces,
) -> Option<(DVec3, DVec3)> {
    let e = space.body("Earth")?;
    let f = forces.frame;
    let r = space.world_from_inertial.0.inverse() * (f.com - e.world_position);
    let v = space.world_from_inertial.0.inverse() * gravity.inertial_velocity(f.com, f.linear);
    Some((r, v))
}

type ShipItems<'a> = (
    Entity,
    &'a mut Rocket,
    &'a mut VehicleControls,
    &'a VehicleForces,
    &'a Transform,
    &'a Velocity,
    Option<&'a mut EntryGuidance>,
    Option<&'a Undocked>,
);

/// Flies the return (fixed step, with the vehicle controls).
#[allow(clippy::too_many_arguments)]
fn fly_home(
    mut commands: Commands,
    clock: Res<SpaceClock>,
    space: Option<Res<SpaceState>>,
    gravity: Res<engine::world::Gravity>,
    atmospheres: Option<Res<Atmospheres>>,
    weather: Option<Res<WeatherState>>,
    ground: Option<Res<Ground>>,
    wind: Option<Res<WindField>>,
    mut missions: Query<&mut CrewReturn>,
    mut stations: Query<(&mut Rocket, &VehicleForces), With<HoldLvlh>>,
    mut ships: Query<ShipItems, Without<HoldLvlh>>,
) {
    let (Some(space), Some(atmospheres)) = (space.as_deref(), atmospheres) else {
        return;
    };
    let Some(earth_b) = space.body("Earth") else {
        return;
    };
    let weather = weather.map(|w| w.clone()).unwrap_or_default();
    let t = clock.seconds;
    let to_inertial = space.world_from_inertial.0.inverse();
    for mut m in &mut missions {
        let m = &mut *m;
        if matches!(m.phase, ReturnPhase::Down | ReturnPhase::Failed) {
            continue;
        }
        let station = stations
            .get(m.station)
            .ok()
            .and_then(|(_, f)| station_state(space, &gravity, f));
        let target = dir_from_lat_lon(m.target_lat_deg, m.target_lon_deg) * earth_b.radius_m;
        match m.phase {
            ReturnPhase::Planning => {
                let Ok((mut rocket, forces)) = stations.get_mut(m.station) else {
                    continue;
                };
                let cabin = capsule_parts(&rocket, Some(m.port));
                trim_ballast(&mut rocket, &cabin);
                let Some((r, v)) = station else { continue };
                let capsule = capsule_parts(&rocket, Some(m.port));
                let Some((model, _, _)) = crate::entry::model_for(
                    &rocket,
                    &capsule,
                    space,
                    "Earth",
                    &atmospheres,
                    &weather,
                ) else {
                    m.phase = ReturnPhase::Failed;
                    m.note(t, "no capsule to bring home".into());
                    continue;
                };
                let _ = forces;
                let Some(earth) = EarthNow::from_space(space, t) else {
                    continue;
                };
                let path = Conic::new(r, v, earth.mu, t);
                let earliest = m.earliest.max(t) + ms26::DEORBIT_S + ms26::DEORBIT_BURN_S * 0.5;
                match plan_return(&earth, &model, &path, earliest, target) {
                    Some(plan) => {
                        m.undock_at = plan.burn_at - ms26::DEORBIT_BURN_S * 0.5 - ms26::DEORBIT_S;
                        m.plan = Some(plan);
                        m.phase = ReturnPhase::Waiting;
                        m.next_at = m.undock_at;
                        m.note(
                            t,
                            format!(
                                "the pass home: undocking in {:.1} days ({} passes looked at), deorbit burn {:.1} m/s, landing {:.1} km across the track, the Sun {:.0}° up; capsule {:.2} t, lift-to-drag {:.2}",
                                (m.undock_at - t) / 86_400.0,
                                plan.passes,
                                plan.dv_ms,
                                plan.cross_m / 1e3,
                                plan.sun_deg,
                                model.mass_kg / 1e3,
                                model.lift_to_drag
                            ),
                        );
                    }
                    None => {
                        m.phase = ReturnPhase::Failed;
                        m.note(t, "no pass home in the weeks ahead".into());
                    }
                }
            }
            ReturnPhase::Waiting => {
                m.next_at = m.undock_at;
                if t < m.undock_at {
                    continue;
                }
                m.undock_at = t;
                m.phase = ReturnPhase::Undocking;
                commands.entity(m.station).insert(Undock {
                    port: m.port,
                    push_ms: 0.1,
                });
                m.event(t, "undocking");
                m.note(t, "hooks open: undocking".into());
            }
            _ => {}
        }
        if m.phase as u8 <= ReturnPhase::Waiting as u8 {
            continue;
        }
        // The ship, once it is away.
        if m.ship.is_none() {
            m.ship = ships
                .iter()
                .find(|s| s.7.is_some_and(|u| u.from == m.station))
                .map(|s| s.0);
            if let Some(e) = m.ship {
                commands
                    .entity(e)
                    .insert(engine::world::SimulationFocus::default());
                if let Ok((_, mut rocket, ..)) = ships.get_mut(e) {
                    let capsule = capsule_parts(&rocket, None);
                    let (mass, ..) = piece_mass(&rocket.design, &capsule, &rocket.fuel);
                    ready_for_landing(&mut rocket, mass);
                    arm_engine(&mut rocket);
                }
            }
            m.next_at = t;
            continue;
        }
        let ship_e = m.ship.expect("the ship");
        let Ok((_, mut rocket, mut controls, forces, tf, _vel, guidance, _)) =
            ships.get_mut(ship_e)
        else {
            m.phase = ReturnPhase::Failed;
            m.note(t, "the ship is gone".into());
            continue;
        };
        let f = forces.frame;
        let r = to_inertial * (f.com - earth_b.world_position);
        let v = to_inertial * gravity.inertial_velocity(f.com, f.linear);
        let o = Conic::new(r, v, earth_b.mu, t);
        let altitude = r.length() - earth_b.radius_m;
        let range = station.map_or(0.0, |s| (s.0 - r).length());
        let spin_w = space.world_from_inertial.0 * earth_b.spin;
        let v_ground = (gravity.inertial_velocity(f.com, f.linear)
            - spin_w.cross(f.com - earth_b.world_position))
        .length();
        let since = t - m.undock_at;
        // Felt: the entry guidance measures it from the change in velocity each second.
        let felt = guidance
            .as_deref()
            .and_then(|g| g.log.last())
            .map_or(0.0, |s| s.g);
        if t >= m.sample_at {
            let every = match m.phase {
                ReturnPhase::Entry | ReturnPhase::Parachutes | ReturnPhase::Deorbit => 1.0,
                _ => 20.0,
            };
            m.sample_at = t + every;
            m.track.push(ReturnSample {
                t: since,
                altitude_m: altitude,
                speed_ms: v_ground,
                g: felt,
                range_station_m: range,
                perigee_m: o.periapsis() - EARTH_R,
            });
        }
        // The peak through the air and under the chutes (not the touchdown's jolt).
        if matches!(m.phase, ReturnPhase::Entry | ReturnPhase::Parachutes) && altitude > 1_000.0 {
            m.peak_g = m.peak_g.max(felt);
        }
        match m.phase {
            ReturnPhase::Undocking => {
                m.next_at = t;
                rocket.steer = Steer::Free;
                if (ms26::SEPARATION_S..ms26::SEPARATION_S + ms26::SEPARATION_BURN_S)
                    .contains(&since)
                {
                    if !m.seen[0] {
                        m.seen[0] = true;
                        m.event(t, "separation burn");
                        m.note(t, format!("separation burn, {range:.0} m from the station"));
                    }
                    // Straight back off the port: the ship's nose (its port) faces the station.
                    rocket.translate_axes = Vec3::NEG_Y;
                    m.separation_ms += rocket.telemetry.rcs_push_n as f64
                        / rocket.telemetry.mass_kg.max(1.0) as f64
                        * f.dt as f64;
                } else if since >= ms26::SEPARATION_S + ms26::SEPARATION_BURN_S {
                    rocket.translate_axes = Vec3::ZERO;
                    m.phase = ReturnPhase::Coast;
                    let sep = m.separation_ms;
                    m.note(
                        t,
                        format!(
                            "clear of the station: {sep:.2} m/s on the thrusters, {range:.0} m out"
                        ),
                    );
                }
            }
            ReturnPhase::Coast => {
                let plan = m.plan.expect("a plan");
                let lead = TURN_S + PLAN_AHEAD_S + ms26::DEORBIT_BURN_S * 0.5;
                m.next_at = plan.burn_at - lead;
                rocket.steer = Steer::Free;
                if t < plan.burn_at - lead {
                    continue;
                }
                // Planned again from where the ship is.
                let Some(earth) = EarthNow::from_space(space, t) else {
                    continue;
                };
                let capsule = capsule_parts(&rocket, None);
                let Some((model, _, _)) = crate::entry::model_for(
                    &rocket,
                    &capsule,
                    space,
                    "Earth",
                    &atmospheres,
                    &weather,
                ) else {
                    continue;
                };
                let (dv, along, cross) =
                    size_burn(&earth, &model, &o, plan.burn_at, target, plan.dv_ms).unwrap_or((
                        plan.dv_ms,
                        0.0,
                        plan.cross_m,
                    ));
                let (_, v_then) = o.state_at(plan.burn_at);
                let thrust = main_thrust(&rocket).max(1.0);
                let burn_s = dv * rocket.telemetry.mass_kg as f64 / thrust;
                m.deorbit_planned_ms = dv;
                m.burn = Some(Burn {
                    dv: -v_then.normalize() * dv,
                    ignite_at: plan.burn_at - burn_s * 0.5,
                    max_s: burn_s * 1.3 + 20.0,
                    lit: false,
                    flown: 0.0,
                    cut: None,
                });
                m.phase = ReturnPhase::Deorbit;
                m.next_at = t;
                m.note(
                    t,
                    format!(
                        "deorbit burn planned: {dv:.2} m/s retrograde, {burn_s:.0} s on the engine from U+{}; lands {:.1} km {} of the site's track",
                        crate::rendezvous::clock_text(plan.burn_at - burn_s * 0.5 - m.undock_at),
                        cross.abs() / 1e3,
                        if cross > 0.0 { "right" } else { "left" }
                    ),
                );
                let _ = along;
            }
            ReturnPhase::Deorbit => {
                m.next_at = t;
                let Some(mut b) = m.burn else { continue };
                let dir = (space.world_from_inertial.0 * b.dv).normalize();
                rocket.steer = Steer::Point {
                    direction: dir.as_vec3(),
                    up: (f.com - earth_b.world_position).normalize().as_vec3(),
                };
                rocket.sas = false;
                let off = (f.rotation * Vec3::Y)
                    .as_dvec3()
                    .angle_between(dir)
                    .to_degrees();
                if !b.lit && t >= b.ignite_at && off < 5.0 {
                    b.lit = true;
                    m.deorbit_from = since;
                    m.deorbit_range_m = range;
                    m.event(t, "deorbit burn");
                    m.note(
                        t,
                        format!("deorbit burn: lit, {:.1} km from the station", range / 1e3),
                    );
                }
                let size = b.dv.length();
                if b.lit && b.cut.is_none() {
                    b.flown += rocket.telemetry.thrust_n as f64
                        / rocket.telemetry.mass_kg.max(1.0) as f64
                        * f.dt as f64;
                    let step = main_thrust(&rocket) / rocket.telemetry.mass_kg.max(1.0) as f64
                        * f.dt as f64;
                    if b.flown + step * 0.5 >= size || t - b.ignite_at > b.max_s {
                        b.cut = Some(t);
                        m.deorbit_to = since;
                        m.deorbit_ms = b.flown;
                        m.event(t, "deorbit burn done");
                        m.note(
                            t,
                            format!(
                                "deorbit burn done: {:.2} m/s over {:.0} s; orbit {:.0} × {:.0} km",
                                b.flown,
                                since - m.deorbit_from,
                                (o.periapsis() - EARTH_R) / 1e3,
                                (o.apoapsis() - EARTH_R) / 1e3
                            ),
                        );
                    }
                }
                controls.throttle = if b.lit && b.cut.is_none() { 1.0 } else { 0.0 };
                if b.cut.is_some_and(|c| t - c > 3.0) {
                    controls.throttle = 0.0;
                    rocket.steer = Steer::Free;
                    m.phase = ReturnPhase::Falling;
                }
                m.burn = Some(b);
            }
            ReturnPhase::Falling => {
                if o.periapsis() - EARTH_R > 100_000.0 {
                    m.phase = ReturnPhase::Failed;
                    m.note(t, "the deorbit burn left the ship in orbit".into());
                    continue;
                }
                // Warp down to the module separation (the drop takes some 25 minutes).
                m.next_at = if altitude > MODULE_SEPARATION_M + 40_000.0 {
                    t + (altitude - MODULE_SEPARATION_M - 20_000.0) / 120.0
                } else {
                    t
                };
                if altitude < MODULE_SEPARATION_M {
                    rocket.stage_requests += 1;
                    m.event(t, "module separation");
                    m.note(t, format!("module separation at {:.0} km", altitude / 1e3));
                    m.phase = ReturnPhase::Entry;
                    m.next_at = t;
                }
            }
            ReturnPhase::Entry | ReturnPhase::Parachutes => {
                m.next_at = t;
                // The guidance takes the capsule once the module has gone (it learns the
                // capsule's trim from its parts as it starts).
                let alone = rocket
                    .parts
                    .iter()
                    .all(|&i| rocket.design.parts[i].kind != PartKind::Tank);
                if guidance.is_none() && alone && !m.seen[6] {
                    m.seen[6] = true;
                    // Aimed upwind of the site by what the wind will carry it under the
                    // mains, as Soyuz's landing point is chosen with the day's winds.
                    let (aim_lat, aim_lon) = match wind.as_deref() {
                        Some(w) => {
                            let drift = main_drift(&rocket, earth_b, w, target);
                            let aim = (target - drift).normalize();
                            m.aim_off_m = drift.length();
                            m.note(
                                t,
                                format!(
                                    "aiming {:.1} km upwind of the site for the drift under the mains",
                                    drift.length() / 1e3
                                ),
                            );
                            (
                                aim.y.clamp(-1.0, 1.0).asin().to_degrees(),
                                aim.x.atan2(aim.z).to_degrees(),
                            )
                        }
                        None => (m.target_lat_deg, m.target_lon_deg),
                    };
                    let mut g = EntryGuidance::new("Earth", aim_lat, aim_lon);
                    g.on_land = true;
                    commands.entity(ship_e).insert(g);
                }
                if !m.seen[1] && altitude < ms26::ENTRY_INTERFACE_M {
                    m.seen[1] = true;
                    m.event(t, "entry interface");
                    m.note(t, format!("entry interface, 122 km: {v_ground:.0} m/s"));
                }
                let Some(mut eg) = guidance else { continue };
                if eg.log.len() > m.entry.len() {
                    let new = eg.log[m.entry.len()..].to_vec();
                    m.entry.extend(new);
                }
                // Parachutes.
                let mut drogue_open = false;
                let mut main_open = false;
                let biggest = rocket
                    .parts
                    .iter()
                    .filter_map(|&i| rocket.design.parts[i].parachute.as_ref())
                    .map(|c| c.area_m2)
                    .fold(0.0f32, f32::max);
                for &i in &rocket.parts {
                    if let Some(c) = rocket.design.parts[i].parachute.as_ref() {
                        let open = rocket.chutes[i].open > 0.0;
                        if c.area_m2 < biggest {
                            drogue_open |= open || rocket.chutes[i].cut;
                        } else {
                            main_open |= open;
                        }
                    }
                }
                if drogue_open && !m.seen[2] {
                    m.seen[2] = true;
                    m.drogue_from_ms = v_ground;
                    m.phase = ReturnPhase::Parachutes;
                    m.event(t, "drogue");
                    m.note(
                        t,
                        format!("drogue out at {:.1} km, {v_ground:.0} m/s", altitude / 1e3),
                    );
                }
                if main_open && !m.seen[3] {
                    m.seen[3] = true;
                    m.drogue_to_ms = v_ground;
                    m.event(t, "main parachute");
                    m.note(
                        t,
                        format!(
                            "main parachute out at {:.1} km, {v_ground:.0} m/s",
                            altitude / 1e3
                        ),
                    );
                }
                // The soft-landing motor: the height over the ground under the heat shield.
                let Some(ground) = ground.as_deref() else {
                    continue;
                };
                let shield =
                    engine_vehicles::rocket::flight::shield_part(&rocket.design, &rocket.parts);
                let bottom = shield.map_or(f.com, |i| {
                    let p = &rocket.design.parts[i];
                    tf.translation + (tf.rotation * (p.position - Vec3::Y * 0.1)).as_dvec3()
                });
                let up = (bottom - earth_b.world_position).normalize();
                // Over the sea level sphere; near the ground (where the world's up is the
                // place's up), over the ground under it.
                let sea = (bottom - earth_b.world_position).length() - earth_b.radius_m;
                let h = match ground.0.height(bottom) {
                    Some(g) if up.y > 0.999 && sea < 5_000.0 => bottom.y - g,
                    _ => sea,
                };
                m.height_m = h;
                let sink = -gravity.inertial_velocity(f.com, f.linear).dot(up)
                    + spin_w.cross(f.com - earth_b.world_position).dot(up);
                if m.seen[3] && !m.seen[4] && h < 50.0 {
                    m.main_ms = m.main_ms.max(sink);
                }
                if m.seen[3] && !m.seen[4] && h < 20.0 && fire_now(&rocket, h, sink) {
                    m.seen[4] = true;
                    m.motor_height_m = h;
                    rocket.stage_requests += 1;
                    m.event(t, "soft-landing motor");
                    m.note(
                        t,
                        format!("soft-landing motor at {h:.2} m, sinking {sink:.2} m/s"),
                    );
                }
                if !m.seen[5] && h < 0.15 {
                    m.seen[5] = true;
                    m.touchdown_ms = m.speed_was.max(sink);
                }
                m.speed_was = sink;
                if m.seen[5] {
                    m.down_for += f.dt as f64;
                }
                if m.seen[5] && (m.down_for > 3.0 || eg.landed.is_some()) {
                    let d = (earth_b.world_rotation.inverse() * (f.com - earth_b.world_position))
                        .normalize();
                    m.landed_lat_deg = d.y.clamp(-1.0, 1.0).asin().to_degrees();
                    m.landed_lon_deg = d.x.atan2(d.z).to_degrees();
                    m.miss_m = d.angle_between(target.normalize()) * earth_b.radius_m;
                    m.landed_s = since;
                    m.phase = ReturnPhase::Down;
                    m.event(t, "touchdown");
                    let (lat, lon, miss, td) =
                        (m.landed_lat_deg, m.landed_lon_deg, m.miss_m, m.touchdown_ms);
                    m.note(
                        t,
                        format!(
                            "touchdown at {td:.2} m/s, {lat:.4}° N {:.4}° W, {:.2} km from the site",
                            -lon,
                            miss / 1e3
                        ),
                    );
                    // The crew let the main go so the wind does not drag the capsule over.
                    for c in rocket.chutes.iter_mut().filter(|c| c.open > 0.0) {
                        c.open = 0.0;
                        c.armed = false;
                        c.cut = true;
                    }
                    let t_eg = eg.t;
                    eg.landed.get_or_insert(crate::entry::Landing {
                        t: t_eg,
                        lat_deg: lat,
                        lon_deg: lon,
                        miss_m: miss,
                        speed_mps: td,
                        altitude_m: altitude,
                    });
                    if let Some(g) = eg.guide.as_mut() {
                        g.phase = EntryPhase::Down;
                    }
                }
            }
            _ => {}
        }
    }
}

/// Whether to fire the soft-landing motor now, at `h` m over the ground sinking at `sink` m/s:
/// its burn (thrust building over its spool time, until its propellant is gone, the parachute
/// holding up the weight at the speed it sinks at now) followed through to the ground; fire
/// once the burn would end at the ground or just above it.
fn fire_now(rocket: &Rocket, h: f64, sink: f64) -> bool {
    let Some(i) = rocket.parts.iter().copied().find(|&i| {
        rocket.design.parts[i]
            .engine
            .as_ref()
            .is_some_and(|e| e.propellant == Propellant::Solid)
    }) else {
        return false;
    };
    let e = rocket.design.parts[i].engine.as_ref().expect("its engine");
    let mut fuel = rocket.fuel[i] as f64;
    if fuel <= 0.0 || sink <= 0.5 {
        return false;
    }
    let m = rocket.telemetry.mass_kg.max(1.0) as f64;
    let thrust = e.thrust_sl_n as f64;
    let flow = thrust / (e.isp_sl_s as f64 * G0);
    let spool = e.spool_s.max(0.01) as f64;
    let (mut y, mut v, mut level) = (h, sink, 0.0);
    let dt = 0.002;
    while y > 0.0 && fuel > 0.0 && v > 0.0 {
        level = (level + dt / spool).min(1.0);
        // The parachute: the weight at the speed it sinks at now, as the square of the speed.
        let chute = G0 * (v / sink).powi(2);
        let a = thrust * level / m + chute - G0;
        v -= a * dt;
        y -= v * dt;
        fuel -= flow * level * dt;
    }
    y <= 0.25
}

/// The ship's main engines (liquid) at full throttle in vacuum, N.
fn main_thrust(rocket: &Rocket) -> f64 {
    rocket
        .parts
        .iter()
        .filter_map(|&i| rocket.design.parts[i].engine.as_ref())
        .filter(|e| e.propellant != Propellant::Solid)
        .map(|e| e.thrust_at(0.0) as f64)
        .sum()
}

/// The warp steps the return picks from.
const WARPS: [f64; 8] = [1.0, 2.0, 5.0, 10.0, 50.0, 100.0, 1_000.0, 10_000.0];

/// Drives the time warp toward the return's next event (each frame).
pub fn return_warp(time: Res<Time>, mut clock: ResMut<SpaceClock>, q: Query<&CrewReturn>) {
    let Some(m) = q
        .iter()
        .find(|m| !matches!(m.phase, ReturnPhase::Down | ReturnPhase::Failed))
    else {
        return;
    };
    let dt = time.delta_secs_f64().max(1e-3);
    let left = m.next_at - 30.0 - clock.seconds;
    let mut w = 1.0;
    for &step in &WARPS {
        if step * dt * 4.0 <= left {
            w = step;
        }
    }
    if clock.warp != w {
        clock.warp = w;
    }
}

/// The return's systems (with [`crate::rendezvous::CrewMissionPlugin`] for the station's
/// attitude on the rails, and [`crate::entry::EntryPlugin`]).
pub struct CrewReturnPlugin;

impl Plugin for CrewReturnPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            fly_home
                .in_set(engine_vehicles::VehicleSet::Controls)
                .before(crate::entry::entry_system),
        )
        .add_systems(Update, return_warp);
    }
}

/// Spawns the station in orbit over the pad now (the pad under its plane, the station right
/// over it), flown by physics and in focus, and the crew ship a few centimetres off its
/// visitors' port, closing at 8 cm/s, so it docks within a second. With `drawn`, both with the
/// vehicle creator's models. Returns the station and its port.
pub fn spawn_docked(world: &mut World, drawn: bool) -> Option<(Entity, usize)> {
    use engine_vehicles::craft::{compile, presets, resolve};
    use engine_vehicles::rocket::docking::{Docking, port_in_world, ports};
    let station_craft = presets::orbital_station();
    let ship_craft = presets::crew_ship_alone();
    let station_d = compile::rocket_design(&station_craft, &resolve(&station_craft));
    let ship_d = compile::rocket_design(&ship_craft, &resolve(&ship_craft));
    let space = world.get_resource::<SpaceState>()?.clone();
    let gravity = world.resource::<engine::world::Gravity>().clone();
    let (tf, vel, hold, sport) =
        crate::rendezvous::station_pose(&space, &gravity, &station_d, DVec3::ZERO, 0.0)?;
    let tp = *ports(&station_d, &[sport]).first()?;
    let (tpos, taxis) = port_in_world(&tp, &tf);
    let all: Vec<usize> = (0..ship_d.parts.len()).collect();
    let cp = ports(&ship_d, &all).into_iter().find(|p| p.free)?;
    let q = Quat::from_rotation_arc(cp.axis, -taxis.as_vec3());
    let at = tpos + taxis * 0.04 - (q * cp.at).as_dvec3();
    let ship_tf = Transform::from_translation(at).with_rotation(q);
    let (station, ship) = {
        let mut commands = world.commands();
        let (station, ship) = if drawn {
            (
                compile::spawn(&mut commands, &station_craft, tf),
                compile::spawn(&mut commands, &ship_craft, ship_tf),
            )
        } else {
            (
                engine_vehicles::rocket::spawn(&mut commands, &station_d, tf).body,
                engine_vehicles::rocket::spawn(&mut commands, &ship_d, ship_tf).body,
            )
        };
        commands
            .entity(station)
            .insert((vel, hold, engine::world::SimulationFocus::default()));
        commands.entity(ship).insert((
            Velocity {
                linear: vel.linear - taxis.as_vec3() * 0.08,
                angular: Vec3::ZERO,
            },
            Docking {
                target: Some(station),
                port: cp.slot,
                target_port: sport,
                ..Default::default()
            },
        ));
        (station, ship)
    };
    world.flush();
    let _ = ship;
    Some((station, sport))
}
