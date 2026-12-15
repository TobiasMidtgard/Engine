//! Juno's trip from the Cape to Jupiter (launched 5 August 2011, into orbit round Jupiter on
//! 5 July 2016 UTC), flown on the engine's own planets: the Atlas V 551 into a parking orbit,
//! the Centaur's second burn out of it, a year out past Mars's orbit, two deep space burns
//! that bend the path back to Earth, a flyby of Earth two years after launch that throws the
//! craft on to Jupiter, corrections on the way, and the 35-minute burn that brakes it into
//! a 53-day polar orbit round Jupiter.
//!
//! Sources: the JPL Juno launch press kit, JPL's launch milestones, NAIF's Juno mission
//! catalogue, Spaceflight Now's AV-029 launch log.

use std::collections::VecDeque;

use crate::mars_trip::{
    BurnCtx, CENTAUR_TOP_Y, Correction, Flying, Seen, TMI_AIM_S, TripPlanets, Turn, add, against,
    ahead, atlas_ascent_into, atlas_stack, b_axes, clock_at, holding, injection_point,
    launch_azimuth, periapsis_time, seen_of, step_burn, turn_for,
};
use crate::mission::{Aim, BurnRecord, BurnSpec, Cutoff, TripBodies};
use engine::prelude::*;
use engine::world::physics::Velocity;
use engine::world::{Gravity, VehicleControls};
use engine_space::maneuver::lambert;
use engine_space::trip::{bodies_at, leg_state_at};
use engine_space::{CelestialBody, Conic, Leg, SpaceClock, SpaceState};
use engine_vehicles::VehicleForces;
use engine_vehicles::rocket::{
    AscentGuidance, DecouplerSpec, EngineSpec, PartKind, PartSpec, Propellant, RcsSpec, Rocket,
    RocketDesign, StageEvent, Steer, TankSpec,
};

// ---------------------------------------------------------------- the spacecraft

/// Juno's part numbers (the launcher's are [`crate::mars_trip::part`]'s, from 22).
pub mod part {
    pub const BUS: u32 = 1;
    pub const LEROS: u32 = 2;
    /// The three solar wings, at 120° round the bus; the first carries the magnetometer
    /// boom at its tip in place of a fourth panel.
    pub const WINGS: [u32; 3] = [3, 4, 5];
    pub const HGA: u32 = 6;
    pub const VAULT: u32 = 7;
}

/// What Juno was (the JPL launch press kit).
pub mod spacecraft {
    /// 3 625 kg at launch: 1 593 kg dry, 1 280 kg of hydrazine and 752 kg of nitrogen
    /// tetroxide.
    pub const WET_KG: f32 = 3_625.0;
    pub const DRY_KG: f32 = 1_593.0;
    pub const PROPELLANT_KG: f32 = 2_032.0;
    /// Hydrazine kept for the attitude thrusters (they and the main engine share it).
    pub const RCS_HYDRAZINE_KG: f32 = 80.0;
    /// The Leros-1b main engine: 645 N, hydrazine and nitrogen tetroxide.
    pub const LEROS_N: f32 = 645.0;
    pub const LEROS_ISP_S: f32 = 317.0;
    /// Twelve attitude thrusters on four rocket engine modules.
    pub const RCS_NOZZLES: u32 = 12;
    pub const RCS_N: f32 = 4.5;
    /// Each solar wing: four panels 2.65 m wide, 8.9 m long in all (the boom wing three
    /// panels and the magnetometer boom); more than 20 m across with all three out.
    pub const WING_WIDTH_M: f32 = 2.65;
    pub const WING_LENGTH_M: f32 = 8.9;
    pub const WING_KG: f32 = 110.0;
    /// The radiation vault on the deck: titanium walls round the electronics, about 200 kg.
    pub const VAULT_KG: f32 = 200.0;
    /// The 2.5 m high-gain antenna on top.
    pub const HGA_KG: f32 = 60.0;
    /// The hexagonal bus, 3.5 m across.
    pub const BUS_ACROSS_M: f32 = 3.5;
    pub const BUS_HEIGHT_M: f32 = 2.0;
    /// The bottom of the bus over the separation plane, m.
    pub const BUS_BOTTOM_M: f32 = 0.45;
}

/// Juno in its own axes (+Y up through the high-gain antenna, the main engine firing along
/// it from underneath; the separation plane at y = 0). Its staging: separation from the
/// Centaur. The wings are carried folded against the bus (their deployment is drawn).
pub fn juno_parts() -> Vec<PartSpec> {
    use spacecraft as s;
    let mut parts = Vec::new();
    let bus_mid = s::BUS_BOTTOM_M + 0.5 * s::BUS_HEIGHT_M;
    let bus_dry = s::DRY_KG - s::VAULT_KG - s::HGA_KG - 3.0 * s::WING_KG - 4.5;
    parts.push(PartSpec {
        part: part::BUS,
        name: "Juno".into(),
        kind: PartKind::Probe,
        parent: None,
        position: Vec3::new(0.0, bus_mid, 0.0),
        radius_m: 0.5 * s::BUS_ACROSS_M,
        length_m: s::BUS_HEIGHT_M,
        dry_mass_kg: bus_dry,
        tank: Some(TankSpec::full(
            Propellant::Hypergolic,
            s::PROPELLANT_KG - s::RCS_HYDRAZINE_KG,
        )),
        ..Default::default()
    });
    let i = add(
        &mut parts,
        part::LEROS,
        "Leros-1b",
        PartKind::Engine,
        part::BUS,
        [0.0, s::BUS_BOTTOM_M - 0.2, 0.0],
        (0.12, 0.4, 4.5),
    );
    parts[i].engine = Some(EngineSpec {
        thrust_vac_n: s::LEROS_N,
        thrust_sl_n: 300.0,
        isp_vac_s: s::LEROS_ISP_S,
        isp_sl_s: 150.0,
        gimbal_deg: 0.0,
        throttle_min: 1.0,
        propellant: Propellant::Hypergolic,
        ignitions: 30,
        spool_s: 0.5,
        axis: Vec3::Y,
        nozzle_radius_m: 0.09,
        nozzles: Vec::new(),
    });
    // The hydrazine the attitude thrusters fly on, in the bus.
    let i = add(
        &mut parts,
        part::VAULT,
        "Radiation vault",
        PartKind::Structure,
        part::BUS,
        [0.0, s::BUS_BOTTOM_M + s::BUS_HEIGHT_M + 0.4, 0.0],
        (0.55, 0.8, s::VAULT_KG),
    );
    parts[i].tank = Some(TankSpec::full(Propellant::Monoprop, s::RCS_HYDRAZINE_KG));
    parts[i].rcs = Some(RcsSpec {
        thrust_n: s::RCS_N,
        nozzles: s::RCS_NOZZLES,
        isp_s: 220.0,
        propellant: Propellant::Monoprop,
    });
    add(
        &mut parts,
        part::HGA,
        "High-gain antenna",
        PartKind::Structure,
        part::VAULT,
        [0.0, s::BUS_BOTTOM_M + s::BUS_HEIGHT_M + 1.05, 0.0],
        (1.25, 0.5, s::HGA_KG),
    );
    // The wings folded against three of the bus's six faces.
    for (k, &w) in part::WINGS.iter().enumerate() {
        let a = wing_angle(k);
        let d = 0.5 * s::BUS_ACROSS_M + 0.25;
        add(
            &mut parts,
            w,
            "Solar wing",
            PartKind::Structure,
            part::BUS,
            [d * a.cos(), bus_mid, d * a.sin()],
            (0.2, 2.3, s::WING_KG),
        );
    }
    let i = add(
        &mut parts,
        crate::mars_trip::part::SPACECRAFT_SEP,
        "Spacecraft separation",
        PartKind::Decoupler,
        part::BUS,
        [0.0, 0.05, 0.0],
        (0.8, 0.1, 30.0),
    );
    parts[i].decoupler = Some(DecouplerSpec {
        impulse_ns: 1_200.0,
        cut_parent: true,
    });
    for p in parts.iter_mut() {
        let name = match p.part {
            part::BUS => "bus",
            part::LEROS => "leros",
            part::VAULT => "vault",
            part::HGA => "hga",
            x if part::WINGS.contains(&x) => "wing",
            crate::mars_trip::part::SPACECRAFT_SEP => "sep",
            _ => continue,
        };
        p.catalog = format!("juno:{name}");
    }
    parts
}

/// The direction of wing `k` round the bus (radians from +X toward +Z).
pub fn wing_angle(k: usize) -> f32 {
    (90.0 + 120.0 * k as f32).to_radians()
}

/// The Atlas V 551 with Juno under its fairing on the pad.
///
/// Staging: RD-180 and the five solids lit; liftoff; solids away; fairing away; booster away
/// and Centaur lit; spacecraft separation.
pub fn atlas_juno_design() -> RocketDesign {
    let lift = Vec3::new(0.0, CENTAUR_TOP_Y, 0.0);
    let parts: Vec<PartSpec> = juno_parts()
        .into_iter()
        .map(|mut p| {
            p.position += lift;
            p
        })
        .collect();
    // The main engine is armed as the spacecraft goes (lit only for its burns).
    let presses = vec![StageEvent {
        name: "Spacecraft separation".into(),
        activate: vec![crate::mars_trip::part::SPACECRAFT_SEP, part::LEROS],
    }];
    atlas_stack("Atlas V 551 with Juno", parts, presses, 5)
}

// ---------------------------------------------------------------- the dates and numbers

/// Juno's flight as flown (UTC) and what it came to.
pub mod flight {
    /// Liftoff from Cape Canaveral's SLC-41, 5 August 2011 at 16:25:00 UTC.
    pub const LAUNCH_UTC: (i64, i64, i64, i64, i64) = (2011, 8, 5, 16, 25);
    /// The parking orbit: about 169 × 226 km (105 statute miles by 122 nautical), 28.8°.
    pub const PARK_LOW_M: f64 = 169_000.0;
    pub const PARK_HIGH_M: f64 = 226_000.0;
    /// Seconds after liftoff (Spaceflight Now's log): solids burnt out, the last away,
    /// fairing, booster engine cut-off, Centaur's first burn (MES-1 to MECO-1), its second
    /// (MES-2 to MECO-2), spacecraft separation.
    pub const SRB_BURNOUT_S: f64 = 94.0;
    pub const SRB_AWAY_S: f64 = 108.0;
    pub const FAIRING_S: f64 = 218.0;
    pub const BECO_S: f64 = 272.0;
    pub const MES1_S: f64 = 292.0;
    pub const MECO1_S: f64 = 649.0;
    pub const MES2_S: f64 = 2_447.0;
    pub const MECO2_S: f64 = 2_999.0;
    pub const SEPARATION_S: f64 = 3_194.0;
    /// The solar wings out after separation (modelled: ten minutes).
    pub const ARRAYS_AFTER_SEPARATION_S: f64 = 600.0;
    /// A day and hour (UTC).
    pub type DayHour = (i64, i64, i64, i64);
    /// The two deep space burns on the main engine, about half an hour each, a year out
    /// beyond Mars's orbit: 30 August and 14 September 2012 (about 344 and 388 m/s).
    pub const DSMS: [(&str, DayHour, f64); 2] = [
        ("DSM-1", (2012, 8, 30, 22), 344.0),
        ("DSM-2", (2012, 9, 14, 22), 388.0),
    ];
    /// The Earth flyby: closest 9 October 2013 at 19:21 UTC, 559 km up, behind Earth as
    /// seen from the Sun (some 20 minutes in its shadow); 7.3 km/s of velocity change.
    pub const FLYBY_UTC: (i64, i64, i64, i64, i64) = (2013, 10, 9, 19, 21);
    pub const FLYBY_HEIGHT_M: f64 = 559_000.0;
    pub const FLYBY_GAIN_MS: f64 = 7_300.0;
    /// The corrections planned (dates of this model's, not Juno's own list): each aimed at
    /// the next encounter.
    pub const TCMS: [(&str, DayHour); 9] = [
        ("TCM-1", (2012, 10, 3, 18)),
        ("TCM-2", (2013, 8, 1, 18)),
        ("TCM-3", (2013, 9, 11, 18)),
        ("TCM-4", (2013, 10, 1, 18)),
        ("TCM-5", (2013, 11, 1, 18)),
        ("TCM-6", (2014, 8, 1, 18)),
        ("TCM-7", (2015, 8, 1, 18)),
        ("TCM-8", (2016, 2, 3, 18)),
        ("TCM-9", (2016, 5, 31, 18)),
    ];
    /// The ones aimed at the Earth flyby (the rest at Jupiter).
    pub const TCMS_TO_EARTH: usize = 4;
    /// Perijove 0, at 02:47:32 UTC on 5 July 2016 (spacecraft time; the burn was seen on
    /// Earth 48 minutes later, 03:18 to 03:53 UTC): Jupiter orbit insertion, 2 102 s on the
    /// main engine, 542 m/s, 4 200 km over the cloud tops.
    pub const PJ0_UTC: (i64, i64, i64, i64, i64, f64) = (2016, 7, 5, 2, 47, 32.0);
    pub const JOI_S: f64 = 2_102.0;
    pub const JOI_MS: f64 = 542.0;
    /// Perijove's distance from Jupiter's centre: 4 200 km over the 71 492 km cloud tops
    /// at the equator.
    pub const PERIJOVE_R_M: f64 = 71_492e3 + 4_200e3;
    /// The capture orbit: 53.5 days.
    pub const CAPTURE_DAYS: f64 = 53.5;
    /// Perijove 1, 27 August 2016 at 12:50:44 UTC.
    pub const PJ1_UTC: (i64, i64, i64, i64, i64, f64) = (2016, 8, 27, 12, 50, 44.0);
    /// 2.8 billion km launch to orbit insertion.
    pub const TRAVELLED_M: f64 = 2.8e12;
    /// The light time to Earth at insertion, about 48 minutes.
    pub const LIGHT_TIME_S: f64 = 48.3 * 60.0;
}

fn clock(d: (i64, i64, i64, i64, i64, f64)) -> f64 {
    clock_at(d.0, d.1, d.2, d.3, d.4, d.5)
}

fn clock_dh(d: flight::DayHour) -> f64 {
    clock_at(d.0, d.1, d.2, d.3, 0, 0.0)
}

/// Liftoff (space clock).
pub fn launch_t() -> f64 {
    let (y, mo, d, h, mi) = flight::LAUNCH_UTC;
    clock_at(y, mo, d, h, mi, 0.0)
}

// ---------------------------------------------------------------- the plan

/// The trip on two-body arcs round the Sun: Earth to the deep space burn's point, on to the
/// Earth flyby, on to Jupiter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JunoPlan {
    /// Leaving the parking orbit (space clock) and the excess velocity leaving Earth.
    pub depart: f64,
    pub v_inf_out: DVec3,
    /// The deep space burn: when (the first of the two), where (against the Sun) and how
    /// big if it were one, m/s.
    pub dsm_t: f64,
    pub dsm_point: DVec3,
    pub dsm_ms: f64,
    /// The Earth flyby: closest approach, excess velocities in and out, the low point's
    /// distance from Earth's centre and the aim across the approach (B-plane).
    pub flyby_t: f64,
    pub flyby_in: DVec3,
    pub flyby_out: DVec3,
    pub flyby_r: f64,
    pub flyby_b: DVec3,
    /// Perijove 0, the excess velocity at Jupiter and the aim for a polar orbit.
    pub pj0_t: f64,
    pub jupiter_in: DVec3,
    pub jupiter_b: DVec3,
    /// Jupiter's north pole then.
    pub jupiter_pole: DVec3,
}

impl JunoPlan {
    /// Launch energy, km²/s².
    pub fn c3(&self) -> f64 {
        self.v_inf_out.length_squared() / 1e6
    }
}

/// A body's state against the Sun.
fn helio(bodies: &[CelestialBody], sun: usize, i: usize, t: f64) -> (DVec3, DVec3) {
    let s = bodies_at(bodies, t);
    (
        s[i].inertial_position - s[sun].inertial_position,
        s[i].inertial_velocity - s[sun].inertial_velocity,
    )
}

/// Nelder–Mead over three numbers.
fn minimise(f: &dyn Fn(DVec3) -> f64, x0: DVec3, step: f64, iterations: usize) -> DVec3 {
    let mut s = [
        x0,
        x0 + DVec3::X * step,
        x0 + DVec3::Y * step,
        x0 + DVec3::Z * step,
    ];
    let mut v = s.map(f);
    for _ in 0..iterations {
        let mut idx = [0usize, 1, 2, 3];
        idx.sort_by(|&a, &b| v[a].total_cmp(&v[b]));
        s = idx.map(|i| s[i]);
        v = idx.map(|i| v[i]);
        let c = (s[0] + s[1] + s[2]) / 3.0;
        let xr = c + (c - s[3]);
        let fr = f(xr);
        if fr < v[0] {
            let xe = c + (c - s[3]) * 2.0;
            let fe = f(xe);
            (s[3], v[3]) = if fe < fr { (xe, fe) } else { (xr, fr) };
        } else if fr < v[2] {
            (s[3], v[3]) = (xr, fr);
        } else {
            let xc = c + (s[3] - c) * 0.5;
            let fc = f(xc);
            if fc < v[3] {
                (s[3], v[3]) = (xc, fc);
            } else {
                for i in 1..4 {
                    s[i] = s[0] + (s[i] - s[0]) * 0.5;
                    v[i] = f(s[i]);
                }
            }
        }
    }
    s[0]
}

/// Juno's trip on the engine's planets, on its own dates: the deep space burn's point that
/// makes the smallest burn whose path meets Earth on the flyby's day coming in as fast as the
/// way on to Jupiter needs going out, turned by a flyby leaning toward Juno's 559 km.
pub fn juno_plan(p: &TripPlanets) -> Option<JunoPlan> {
    let jup = p.jupiter?;
    let bodies = &p.list;
    let (sun, earth) = (p.sun, p.earth);
    let mu = bodies[sun].mu;
    let depart = launch_t() + flight::MES2_S;
    let dsm_t = clock_dh(flight::DSMS[0].1);
    let flyby_t = {
        let (y, mo, d, h, mi) = flight::FLYBY_UTC;
        clock_at(y, mo, d, h, mi, 0.0)
    };
    let pj0_t = clock(flight::PJ0_UTC);
    let (re0, ve0) = helio(bodies, sun, earth, depart);
    let (re2, ve2) = helio(bodies, sun, earth, flyby_t);
    let (rj3, vj3) = helio(bodies, sun, jup, pj0_t);
    let (vc1, vc2) = lambert(mu, re2, rj3, pj0_t - flyby_t, re2.cross(ve2))?;
    let flyby_out = vc1 - ve2;
    let jupiter_in = vc2 - vj3;
    let mu_e = bodies[earth].mu;
    let r_want = bodies[earth].radius_m + flight::FLYBY_HEIGHT_M;
    let normal = re0.cross(ve0);
    // (burn, launch excess, flyby excess in, flyby low point)
    let legs = |x: DVec3| -> Option<(f64, DVec3, DVec3, f64)> {
        let (va1, va2) = lambert(mu, re0, x, dsm_t - depart, normal)?;
        let (vb1, vb2) = lambert(mu, x, re2, flyby_t - dsm_t, normal)?;
        let vin = vb2 - ve2;
        let turn = vin.angle_between(flyby_out);
        let vi2 = vin.length_squared();
        let rp = (1.0 / (0.5 * turn).sin() - 1.0) * mu_e / vi2;
        Some(((vb1 - va2).length(), va1 - ve0, vin, rp))
    };
    let cost = |x: DVec3| {
        legs(x).map_or(1e12, |(dsm, _, vin, rp)| {
            dsm + 40.0 * (vin.length() - flyby_out.length()).abs()
                + 0.5 * ((rp - r_want) / 1e3).abs()
        })
    };
    let au = engine_space::AU;
    let x = minimise(&cost, -re0.normalize() * 2.2 * au, 2e10, 4_000);
    let (dsm_ms, v_inf_out, flyby_in, flyby_r) = legs(x)?;
    // The flyby's aim: across its approach, on the side away from the way it turns to.
    let s = flyby_in.normalize();
    let out = flyby_out.normalize();
    let side = -(out - s * out.dot(s)).normalize();
    let vi2 = flyby_in.length_squared();
    let flyby_b = side * flyby_r * (1.0 + 2.0 * mu_e / (flyby_r * vi2)).sqrt();
    // Jupiter: a polar orbit, coming in over the north pole and south through perijove.
    let mu_j = bodies[jup].mu;
    let pole = bodies_at(bodies, pj0_t)[jup].orientation * DVec3::Y;
    let jupiter_b = polar_b(mu_j, flight::PERIJOVE_R_M, pole, jupiter_in);
    Some(JunoPlan {
        depart,
        v_inf_out,
        dsm_t,
        dsm_point: x,
        dsm_ms,
        flyby_t,
        flyby_in,
        flyby_out,
        flyby_r,
        flyby_b,
        pj0_t,
        jupiter_in,
        jupiter_b,
        jupiter_pole: pole,
    })
}

/// Juno's launch: liftoff and the azimuth from the range's pad that lays the parking orbit's
/// plane through the way out.
pub fn juno_launch(p: &TripPlanets) -> Option<(f64, f32, JunoPlan)> {
    let plan = juno_plan(p)?;
    let launch = launch_t();
    let az = launch_azimuth(
        &p.list,
        p.earth,
        crate::PAD_LAT_DEG,
        crate::PAD_LON_DEG,
        launch,
        plan.v_inf_out,
    )?;
    Some((launch, az as f32, plan))
}

/// The Atlas V 551's climb into Juno's parking orbit: with five solids it climbs faster
/// than the 541, so the gravity turn hands over to the closed-loop guidance climbing at 30°
/// (at 45°, as the 541, it lofted: MECO-1 at L+698 s, and the Centaur ran dry 275 m/s short
/// of the injection; at 30°, MECO-1 L+624 s against Juno's 649 s, 1.6 t more left).
pub fn juno_ascent(azimuth_deg: f32) -> AscentGuidance {
    AscentGuidance {
        handover_gamma_deg: HANDOVER_GAMMA_DEG,
        ..atlas_ascent_into(azimuth_deg, flight::PARK_LOW_M, flight::PARK_HIGH_M)
    }
}

/// See [`juno_ascent`].
pub const HANDOVER_GAMMA_DEG: f32 = 30.0;

/// Where a predicted path is against the Sun at `t`.
fn helio_at(sun: usize, legs: &[Leg], t: f64) -> Option<DVec3> {
    let leg = legs
        .iter()
        .find(|l| l.body == sun && l.start <= t && t <= l.end)?;
    Some(leg_state_at(leg, t).0)
}

/// How a predicted path passes `body`: its aim across the approach (B-plane) and the time of
/// closest approach, read from the conic the path is on at its low point (inside the body's
/// sphere of influence), or (not reaching it) its nearest pass on a straight line.
///
/// Not the conic it enters the sphere on: Jupiter's sphere is 48 million km across, the
/// ship is in it 12 weeks, and the Sun's pull across it (as strong as Jupiter's out there)
/// moved perijove's aim 74 000 km and 7 hours off the entry conic's; corrections aimed by
/// the entry conic left 75 m/s for the last one.
pub fn pass_of(bodies: &[CelestialBody], body: usize, legs: &[Leg]) -> Option<(DVec3, f64, DVec3)> {
    match crate::mars_trip::approach(bodies, body, legs)? {
        crate::mars_trip::Approach::Pass { b, t, v_inf } => Some((b, t, v_inf)),
        crate::mars_trip::Approach::Entry { .. } => None,
    }
}

/// An encounter aimed at: across the approach (`b`, against the excess velocity `v_inf`) and
/// the time of closest approach.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aimed {
    pub body: usize,
    pub b: DVec3,
    pub v_inf: DVec3,
    pub t: f64,
    /// Aimed at a low point this far from the body's centre, over its pole (`Some`, with
    /// the pole): the aim across the approach is worked out afresh from the path's own excess
    /// velocity, so a path coming in slower than planned is not aimed low. (Aimed by the
    /// plan's B alone, Juno came in at 5.17 km/s, not the plan's 5.47, and perijove was
    /// 2 600 km low.)
    pub over_pole: Option<(f64, DVec3)>,
}

/// The aim across an approach at `v_inf` for a low point `rp` from the centre of a body of
/// pull `mu`, on the side of `pole`: coming in over it.
pub fn polar_b(mu: f64, rp: f64, pole: DVec3, v_inf: DVec3) -> DVec3 {
    let s = v_inf.normalize();
    let north = (pole - s * pole.dot(s)).normalize();
    north * rp * (1.0 + 2.0 * mu / (rp * v_inf.length_squared())).sqrt()
}

/// How far a path misses `aim`: the B-plane's two parts (m) and the time (s).
pub fn pass_miss(bodies: &[CelestialBody], aim: &Aimed, legs: &[Leg]) -> Option<Vec<f64>> {
    let (b, t, v_inf) = pass_of(bodies, aim.body, legs)?;
    let (ta, ra) = b_axes(aim.v_inf, DVec3::Z);
    let want = match aim.over_pole {
        Some((rp, pole)) => polar_b(bodies[aim.body].mu, rp, pole, v_inf),
        None => aim.b,
    };
    let d = b - want;
    Some(vec![d.dot(ta), d.dot(ra), t - aim.t])
}

/// What the corrections solve for: [`pass_miss`], less the time at Jupiter. The time Juno
/// comes to Jupiter hangs on how fast it leaves Earth's flyby, which the corrections before
/// it cannot set as well as the aim across the flyby (three numbers for three): held to
/// Jupiter's time, each correction moved the flyby 80 s and the next chased it back, growing
/// from 0.2 to 3.6 m/s. Perijove comes when it comes; the insertion is planned on it.
fn solve_miss(bodies: &[CelestialBody], aim: &Aimed, legs: &[Leg]) -> Option<Vec<f64>> {
    let mut m = pass_miss(bodies, aim, legs)?;
    if aim.over_pole.is_some() {
        m.truncate(2);
    }
    Some(m)
}

impl JunoPlan {
    pub fn flyby_aim(&self, p: &TripPlanets) -> Aimed {
        Aimed {
            body: p.earth,
            b: self.flyby_b,
            v_inf: self.flyby_in,
            t: self.flyby_t,
            over_pole: None,
        }
    }

    pub fn jupiter_aim(&self, p: &TripPlanets) -> Option<Aimed> {
        Some(Aimed {
            body: p.jupiter?,
            b: self.jupiter_b,
            v_inf: self.jupiter_in,
            t: self.pj0_t,
            over_pole: Some((flight::PERIJOVE_R_M, self.jupiter_pole)),
        })
    }
}

// ---------------------------------------------------------------- the trip, flown

/// Where the trip is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JunoPhase {
    /// In the parking orbit, the injection planned and waited for.
    #[default]
    Parking,
    /// The Centaur's second burn.
    Injection,
    /// Out round the Sun, the deep space burns, back to Earth.
    Cruise,
    /// In Earth's sphere of influence for the flyby.
    Flyby,
    /// On to Jupiter.
    ToJupiter,
    /// In Jupiter's sphere of influence, coming in.
    Arrival,
    /// Round Jupiter.
    Orbit,
    /// Perijove 1 passed: the trip is flown.
    Done,
    Failed,
}

/// A low point passed.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LowPoint {
    pub t: f64,
    /// Over the body's mean radius, m; distance from its centre, m; speed against it, m/s.
    pub height_m: f64,
    pub r_m: f64,
    pub speed: f64,
    /// Latitude over the body's equator, degrees.
    pub lat_deg: f64,
}

/// The Earth flyby as flown.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Flyby {
    pub low: LowPoint,
    /// Speed against the Sun going into and out of Earth's sphere of influence, m/s, and the
    /// velocity change across it (vector), m/s.
    pub sun_speed_in: f64,
    pub sun_speed_out: f64,
    pub gain_ms: f64,
    /// Minutes in Earth's shadow.
    pub shadow_min: f64,
}

/// The orbit round Jupiter after the insertion.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct JupiterOrbit {
    pub period_days: f64,
    pub perijove_r_m: f64,
    pub apojove_r_m: f64,
    /// Against Jupiter's equator, degrees.
    pub inclination_deg: f64,
}

#[derive(Debug, Clone, PartialEq)]
enum Task {
    PlanInjection,
    Burn(BurnSpec),
    Separate {
        at: f64,
    },
    Arrays {
        at: f64,
    },
    /// A deep space burn: planned whole at the flyby, `share` of it flown now.
    Dsm {
        at: f64,
        name: &'static str,
        share: f64,
        juno_ms: f64,
    },
    Correct {
        at: f64,
        name: &'static str,
        to_earth: bool,
    },
    PlanJoi {
        at: f64,
    },
    /// Wait for perijove 1.
    Pj1 {
        at: f64,
    },
}

impl Task {
    fn at(&self) -> f64 {
        match self {
            Task::PlanInjection => f64::NEG_INFINITY,
            Task::Burn(b) => b.ignite,
            Task::Separate { at }
            | Task::Arrays { at }
            | Task::Dsm { at, .. }
            | Task::Correct { at, .. }
            | Task::PlanJoi { at }
            | Task::Pj1 { at } => *at,
        }
    }

    fn what(&self) -> String {
        match self {
            Task::PlanInjection => "the burn out of Earth orbit".into(),
            Task::Burn(b) => b.name.into(),
            Task::Separate { .. } => "spacecraft separation".into(),
            Task::Arrays { .. } => "solar arrays out".into(),
            Task::Dsm { name, .. } | Task::Correct { name, .. } => (*name).into(),
            Task::PlanJoi { .. } => "Jupiter orbit insertion".into(),
            Task::Pj1 { .. } => "perijove 1".into(),
        }
    }
}

/// Watching for a low point: the conic it is on and when it comes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Coming {
    body: usize,
    conic: Conic,
    t: f64,
}

/// Put on the launcher in its parking orbit (with the simulation focus) to fly Juno to
/// Jupiter.
#[derive(Component, Debug, Clone)]
pub struct JunoTrip {
    pub phase: JunoPhase,
    pub launch_t: f64,
    pub plan: Option<JunoPlan>,
    pub burns: Vec<BurnRecord>,
    pub corrections: Vec<Correction>,
    pub flyby: Option<Flyby>,
    /// Perijoves passed (0: the insertion's, 1: the first orbit's).
    pub perijoves: Vec<LowPoint>,
    pub orbit: Option<JupiterOrbit>,
    pub notes: Vec<String>,
    pub travelled_m: f64,
    pub next_at: f64,
    /// Samples for charts: space clock, the ship's, Earth's and Jupiter's places against
    /// the Sun.
    pub track: Vec<(f64, DVec3, DVec3, DVec3)>,
    /// The moments that matter, as they came.
    pub marks: Vec<(&'static str, f64)>,
    queue: VecDeque<Task>,
    active: Option<Flying>,
    seen: Option<Seen>,
    mapped_at: f64,
    held: Option<&'static str>,
    last_sun: Option<DVec3>,
    coming: Option<Coming>,
    in_soi: Option<usize>,
    soi_speed_in: f64,
    flyby_v_in: DVec3,
}

impl JunoTrip {
    pub fn new(launch_t: f64) -> Self {
        Self {
            phase: JunoPhase::Parking,
            launch_t,
            plan: None,
            burns: Vec::new(),
            corrections: Vec::new(),
            flyby: None,
            perijoves: Vec::new(),
            orbit: None,
            notes: Vec::new(),
            travelled_m: 0.0,
            next_at: 0.0,
            track: Vec::new(),
            marks: Vec::new(),
            queue: VecDeque::from([Task::PlanInjection]),
            active: None,
            seen: None,
            mapped_at: 0.0,
            held: None,
            last_sun: None,
            coming: None,
            in_soi: None,
            soi_speed_in: 0.0,
            flyby_v_in: DVec3::ZERO,
        }
    }

    /// When the coming low point (the Earth flyby or a perijove) is due as the path now goes,
    /// space clock, once inside that body's sphere of influence.
    pub fn low_point_due(&self) -> Option<f64> {
        self.coming.map(|c| c.t)
    }

    /// Seconds since the moment `what` came, at space clock `t`.
    pub fn since(&self, what: &str, t: f64) -> Option<f64> {
        self.marks
            .iter()
            .find(|(w, _)| *w == what)
            .map(|(_, at)| t - at)
    }

    pub fn burn(&self, name: &str) -> Option<&BurnRecord> {
        self.burns
            .iter()
            .find(|b| b.name == name)
            .or_else(|| self.burn_progress().filter(|b| b.name == name))
    }

    pub fn burn_progress(&self) -> Option<&BurnRecord> {
        self.active.as_ref().map(|a| &a.record)
    }

    /// What comes next and when (space clock).
    pub fn next_event(&self) -> Option<(String, f64)> {
        self.queue.front().map(|t| (t.what(), t.at()))
    }

    /// Distances from the Sun, Earth and Jupiter, m (as last seen).
    pub fn distances(&self, p: &TripPlanets) -> Option<(f64, f64, f64)> {
        let s = self.seen.as_ref()?;
        let j = p
            .jupiter
            .and_then(|j| s.of.get(j))
            .map_or(0.0, |x| x.0.length());
        Some((s.sun.0.length(), s.earth.0.length(), j))
    }

    /// Speeds against the Sun, Earth and Jupiter, m/s.
    pub fn speeds(&self, p: &TripPlanets) -> Option<(f64, f64, f64)> {
        let s = self.seen.as_ref()?;
        let j = p
            .jupiter
            .and_then(|j| s.of.get(j))
            .map_or(0.0, |x| x.1.length());
        Some((s.sun.1.length(), s.earth.1.length(), j))
    }

    fn note(&mut self, t: f64, s: String) {
        let d = (t - self.launch_t) / 86_400.0;
        engine::core::log::info!("juno trip, L+{d:.3} d: {s}");
        self.notes.push(format!("L+{d:.3} d: {s}"));
    }

    fn fail(&mut self, t: f64, s: String) {
        self.note(t, format!("failed: {s}"));
        self.phase = JunoPhase::Failed;
        self.queue.clear();
        self.active = None;
    }

    fn sort(&mut self) {
        self.queue
            .make_contiguous()
            .sort_by(|a, b| a.at().total_cmp(&b.at()));
    }
}

/// Put on a launcher on the pad with its ascent guidance: in orbit, [`JunoTrip`] takes over.
#[derive(Component, Debug, Clone, Copy)]
pub struct JunoAfterOrbit {
    pub launch_t: f64,
}

fn after_orbit(mut commands: Commands, q: Query<(Entity, &AscentGuidance, &JunoAfterOrbit)>) {
    for (e, g, a) in &q {
        if g.phase == engine_vehicles::rocket::AscentPhase::Orbit {
            commands
                .entity(e)
                .insert(JunoTrip::new(a.launch_t))
                .remove::<JunoAfterOrbit>();
        }
    }
}

pub struct JunoPlugin;

impl Plugin for JunoPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            fly_juno
                .in_set(engine_vehicles::VehicleSet::Controls)
                .after(engine_vehicles::rocket::guidance::ascent_system),
        )
        .add_systems(
            Update,
            (warp_juno, after_orbit, crate::mars_trip::insert_planets),
        )
        .add_systems(PostUpdate, observe_juno.after(engine_space::SpacePlaced));
    }
}

/// The next low point on `c` from its epoch (periapsis), for an orbit or a hyperbola still
/// coming in.
fn next_low(c: &Conic) -> Option<f64> {
    let (r, v) = (c.position, c.velocity);
    if r.dot(v) >= 0.0 {
        return None;
    }
    if c.energy() >= 0.0 {
        return Some(periapsis_time(c));
    }
    let mu = c.mu;
    let a = -mu / (2.0 * c.energy());
    let e_vec = ((v.length_squared() - mu / r.length()) * r - r.dot(v) * v) / mu;
    let e = e_vec.length().max(1e-9);
    let cos_nu = (e_vec.dot(r) / (e * r.length())).clamp(-1.0, 1.0);
    // Coming in: the true anomaly is past 180°.
    let nu = std::f64::consts::TAU - cos_nu.acos();
    let ea = 2.0 * (((1.0 - e) / (1.0 + e)).sqrt() * (0.5 * nu).tan()).atan();
    let ea = ea.rem_euclid(std::f64::consts::TAU);
    let m = ea - e * ea.sin();
    let n = (mu / a.powi(3)).sqrt();
    Some(c.epoch + (std::f64::consts::TAU - m) / n)
}

fn low_point(bodies: &[CelestialBody], body: usize, c: &Conic, t: f64) -> LowPoint {
    let (r, v) = c.state_at(t);
    let pole = bodies_at(bodies, t)[body].orientation * DVec3::Y;
    LowPoint {
        t,
        height_m: r.length() - bodies[body].radius_m,
        r_m: r.length(),
        speed: v.length(),
        lat_deg: (r.normalize().dot(pole)).asin().to_degrees(),
    }
}

/// Minutes a hyperbola round Earth (`c`, closest at `t`) spends in its shadow, with the Sun
/// along `sun` from Earth.
fn shadow_minutes(c: &Conic, t: f64, sun: DVec3, radius: f64) -> f64 {
    let s = sun.normalize();
    let step = 10.0;
    let mut n = 0;
    let mut k = -4.0 * 3_600.0;
    while k <= 4.0 * 3_600.0 {
        let r = c.state_at(t + k).0;
        let along = r.dot(s);
        if along < 0.0 && (r - s * along).length() < radius {
            n += 1;
        }
        k += step;
    }
    n as f64 * step / 60.0
}

fn observe_juno(
    clock: Res<SpaceClock>,
    space: Option<Res<SpaceState>>,
    planets: Option<Res<TripPlanets>>,
    gravity: Res<Gravity>,
    mut q: Query<(&mut JunoTrip, &Transform, &Velocity)>,
) {
    let (Some(space), Some(p)) = (space, planets) else {
        return;
    };
    let Some(anchor) = space.anchor.map(|i| &space.bodies[i]) else {
        return;
    };
    for (mut m, tf, vel) in &mut q {
        let m = &mut *m;
        let pos = tf.translation;
        let r = space.to_inertial(pos);
        let v = space.world_from_inertial.0.inverse() * gravity.inertial_velocity(pos, vel.linear)
            + anchor.inertial_velocity;
        let of = seen_of(&space, &p, r, v);
        let seen = Seen {
            t: clock.seconds,
            earth: of[p.earth],
            sun: of[p.sun],
            mars: of[p.mars],
            of,
        };
        let t = seen.t;
        if let Some(last) = m.last_sun {
            m.travelled_m += (seen.sun.0 - last).length();
        }
        m.last_sun = Some(seen.sun.0);
        let gap = if matches!(m.phase, JunoPhase::Cruise | JunoPhase::ToJupiter) {
            86_400.0
        } else {
            1_800.0
        };
        if m.track.last().is_none_or(|l| t - l.0 >= gap) {
            let jup = p.jupiter.map_or(DVec3::ZERO, |j| seen.sun.0 - seen.of[j].0);
            m.track
                .push((t, seen.sun.0, seen.sun.0 - seen.earth.0, jup));
        }
        // Spheres of influence: the flyby's speed change, the arrival.
        if m.phase as u8 >= JunoPhase::Cruise as u8 && m.phase != JunoPhase::Failed {
            let inside = holding(&seen, &p, t);
            let now = (inside != p.sun).then_some(inside);
            if now != m.in_soi {
                if now == Some(p.earth) && t > m.launch_t + 30.0 * 86_400.0 {
                    m.soi_speed_in = seen.sun.1.length();
                    m.flyby_v_in = seen.sun.1;
                    m.phase = JunoPhase::Flyby;
                    m.note(t, "into Earth's sphere of influence for the flyby".into());
                } else if m.in_soi == Some(p.earth) && m.phase == JunoPhase::Flyby {
                    let out = seen.sun.1.length();
                    if let Some(f) = m.flyby.as_mut() {
                        f.sun_speed_in = m.soi_speed_in;
                        f.sun_speed_out = out;
                        f.gain_ms = (seen.sun.1 - m.flyby_v_in).length();
                    }
                    let gain = m.flyby.map_or(0.0, |f| f.gain_ms);
                    m.phase = JunoPhase::ToJupiter;
                    m.note(
                        t,
                        format!(
                            "out of Earth's sphere: {:.2} km/s round the Sun (in at {:.2}), \
                             velocity changed {:.2} km/s (Juno: 7.3)",
                            out / 1e3,
                            m.soi_speed_in / 1e3,
                            gain / 1e3
                        ),
                    );
                } else if now.is_some() && now == p.jupiter {
                    m.phase = JunoPhase::Arrival;
                    m.note(
                        t,
                        format!(
                            "into Jupiter's sphere of influence, {:.1} million km out",
                            seen.of[inside].0.length() / 1e9
                        ),
                    );
                }
                m.in_soi = now;
            }
        }
        // Low points: watch the conic round Earth (the flyby) or Jupiter.
        let watch = [Some(p.earth), p.jupiter]
            .into_iter()
            .flatten()
            .find(|&b| m.in_soi == Some(b));
        if let Some(body) = watch {
            let (rb, vb) = seen.of[body];
            let c = Conic::new(rb, vb, p.list[body].mu, t);
            // Passed: its time came, or the path turned outward (a burn through the low point,
            // as the insertion is, leaves the conic's time for it meaningless as the orbit goes
            // from open to closed; the place this frame is within a frame's flight of it).
            let turned =
                |d: &Coming| d.conic.position.dot(d.conic.velocity) < 0.0 && rb.dot(vb) >= 0.0;
            if let Some(mut due) = m.coming
                && due.body == body
                && (t >= due.t || turned(&due))
            {
                if t < due.t {
                    (due.conic, due.t) = (c, t);
                }
                let low = low_point(&p.list, body, &due.conic, due.t);
                m.coming = None;
                if body == p.earth && m.flyby.is_none() {
                    let sun = -(seen.sun.0 - seen.earth.0);
                    let shadow = shadow_minutes(&due.conic, due.t, sun, p.list[body].radius_m);
                    m.flyby = Some(Flyby {
                        low,
                        shadow_min: shadow,
                        ..Default::default()
                    });
                    m.marks.push(("Earth flyby", due.t));
                    m.note(
                        due.t,
                        format!(
                            "Earth flyby: closest {:.0} km up (Juno: 559) at {:.2} km/s, \
                             {:.1}° latitude; {shadow:.0} min in Earth's shadow",
                            low.height_m / 1e3,
                            low.speed / 1e3,
                            low.lat_deg
                        ),
                    );
                } else if Some(body) == p.jupiter {
                    let k = m.perijoves.len();
                    m.perijoves.push(low);
                    m.marks
                        .push((if k == 0 { "perijove 0" } else { "perijove 1" }, due.t));
                    m.note(
                        due.t,
                        format!(
                            "perijove {k}: {:.0} km from Jupiter's centre ({:.0} km over the \
                             equator's cloud tops), {:.1} km/s, {:.1}° latitude",
                            low.r_m / 1e3,
                            (low.r_m - 71_492e3) / 1e3,
                            low.speed / 1e3,
                            low.lat_deg
                        ),
                    );
                }
            }
            if m.coming.is_none_or(|d| d.body != body)
                && let Some(tp) = next_low(&c)
                && tp >= t
            {
                m.coming = Some(Coming {
                    body,
                    conic: c,
                    t: tp,
                });
            } else if let Some(d) = m.coming.as_mut()
                && d.body == body
                && let Some(tp) = next_low(&c)
            {
                // Keep the latest conic (burns change it).
                d.conic = c;
                d.t = tp;
            }
        }
        m.seen = Some(seen);
        m.mapped_at = clock.seconds;
    }
}

/// Holds the time warp down to arrive at this space clock moment (a film's picture) at
/// real time.
#[derive(Resource, Debug, Clone, Copy)]
pub struct WarpTo(pub f64);

/// Drives the time warp toward the next real-time event.
pub fn warp_juno(
    time: Res<Time>,
    mut clock: ResMut<SpaceClock>,
    q: Query<&JunoTrip>,
    to: Option<Res<WarpTo>>,
) {
    let Some(m) = q
        .iter()
        .find(|m| !matches!(m.phase, JunoPhase::Done | JunoPhase::Failed))
    else {
        return;
    };
    let dt = time.delta_secs_f64().max(1e-3);
    let mut next = m.next_at;
    if let Some(c) = m.coming {
        next = next.min(c.t);
    }
    if let Some(to) = to {
        next = next.min(to.0 + crate::mission::LEAD_S);
    }
    let left = next - crate::mission::LEAD_S - clock.seconds;
    let mut w = 1.0;
    for step in [1.0, 2.0, 5.0, 10.0, 50.0, 100.0, 1e3, 1e4, 1e5, 1e6] {
        if step * dt * 4.0 <= left {
            w = step;
        }
    }
    if clock.warp != w {
        clock.warp = w;
    }
}

type JunoShip<'a> = (
    Entity,
    &'a mut JunoTrip,
    &'a mut Rocket,
    &'a mut VehicleControls,
    &'a VehicleForces,
    Has<AscentGuidance>,
);

/// Below this a correction is flown on the attitude thrusters, m/s.
const RCS_BELOW_MS: f64 = 2.0;
/// Below this a correction is not flown, m/s.
const WAIVE_BELOW_MS: f64 = 0.01;

#[allow(clippy::too_many_arguments)]
fn fly_juno(
    mut commands: Commands,
    space: Option<Res<SpaceState>>,
    gravity: Res<Gravity>,
    planets: Option<Res<TripPlanets>>,
    bodies: Option<Res<TripBodies>>,
    mut q: Query<JunoShip>,
) {
    let (Some(space), Some(p), Some(tb)) = (space, planets, bodies) else {
        return;
    };
    for (e, mut m, mut rocket, mut controls, forces, guided) in &mut q {
        let m = &mut *m;
        if matches!(m.phase, JunoPhase::Done | JunoPhase::Failed) {
            continue;
        }
        let Some(seen) = m.seen.clone() else {
            continue;
        };
        let f = forces.frame;
        let dt = f.dt as f64;
        let t = seen.t;
        if guided {
            commands.entity(e).remove::<AscentGuidance>();
        }
        let cx = BurnCtx {
            space: &space,
            tb: &tb,
            gravity: &gravity,
            mapped_at: m.mapped_at,
        };

        // A burn in progress.
        if let Some(mut a) = m.active.take() {
            let body = a.spec.aim.body();
            let (r, v) = against(&seen, &p, body);
            let mut notes = Vec::new();
            let done = step_burn(
                &mut a,
                (r, v, p.list[body].mu, p.list[body].radius_m),
                (t, dt),
                &mut rocket,
                &mut controls,
                &cx,
                &mut notes,
            );
            for (tt, s) in notes {
                m.note(tt, s);
            }
            if let Some(record) = done {
                let name = record.name;
                if let Some(c) = m.corrections.iter_mut().rev().find(|c| c.name == name) {
                    c.flown_ms = record.flown_dv;
                }
                m.burns.push(record);
                match name {
                    "TMI" => after_injection(m, t),
                    "JOI" => {
                        let jup = p.jupiter.unwrap_or(p.sun);
                        let (r, v) = against(&seen, &p, jup);
                        let o = Conic::new(r, v, p.list[jup].mu, t);
                        let pole = bodies_at(&p.list, t)[jup].orientation * DVec3::Y;
                        let orbit = JupiterOrbit {
                            period_days: o.period().unwrap_or(f64::INFINITY) / 86_400.0,
                            perijove_r_m: o.periapsis(),
                            apojove_r_m: o.apoapsis(),
                            inclination_deg: r
                                .cross(v)
                                .normalize()
                                .angle_between(pole)
                                .to_degrees(),
                        };
                        m.orbit = Some(orbit);
                        m.phase = JunoPhase::Orbit;
                        m.marks.push(("in orbit", t));
                        m.note(
                            t,
                            format!(
                                "in orbit round Jupiter: {:.1} days round (Juno: 53.5), \
                                 {:.2} million km out at apojove, {:.1}° to the equator",
                                orbit.period_days,
                                orbit.apojove_r_m / 1e9,
                                orbit.inclination_deg
                            ),
                        );
                        if let Some(period) = o.period() {
                            m.queue.push_back(Task::Pj1 {
                                at: t + 0.9 * period,
                            });
                        }
                    }
                    _ => {}
                }
            } else {
                m.active = Some(a);
            }
            m.next_at = t;
            continue;
        }
        controls.throttle = 0.0;
        rocket.translate = 0.0;
        let Some(task) = m.queue.front().cloned() else {
            continue;
        };
        m.next_at = task.at();
        if rocket.telemetry.thrust_n > 0.0 {
            m.next_at = t;
            if !matches!(task, Task::Burn(_)) {
                continue;
            }
        }
        let turning = matches!(&task, Task::Burn(s) if t >= s.ignite - crate::mission::TURN_S);
        if let Task::Burn(spec) = &task {
            m.next_at = m
                .next_at
                .min(spec.ignite - (crate::mission::TURN_S - crate::mission::LEAD_S));
            if turning {
                let body = spec.aim.body();
                let (r, v) = against(&seen, &p, body);
                match turn_for(
                    spec,
                    (r, v, p.list[body].mu),
                    t,
                    f.rotation,
                    &mut rocket,
                    &cx,
                ) {
                    Turn::Held(off) => {
                        if m.held != Some(spec.name) {
                            m.held = Some(spec.name);
                            m.note(
                                t,
                                format!("{}: held, still turning ({off:.0}° off)", spec.name),
                            );
                        }
                        m.next_at = t;
                        continue;
                    }
                    Turn::Lost(off) => {
                        m.fail(
                            t,
                            format!("{} could not turn to its burn: {off:.0}° off", spec.name),
                        );
                        continue;
                    }
                    Turn::Turning | Turn::Ready => {}
                }
            }
            if t >= spec.ignite {
                m.queue.pop_front();
                m.note(
                    t,
                    format!(
                        "{} {}; {:.0} kg of propellant aboard",
                        spec.name,
                        if spec.rcs {
                            "on the thrusters"
                        } else {
                            "ignition"
                        },
                        rocket.telemetry.propellant_kg
                    ),
                );
                if spec.name == "TMI" {
                    m.phase = JunoPhase::Injection;
                }
                m.active = Some(Flying::new(spec, t));
            }
            continue;
        }
        // Between events: the high-gain antenna and the wings toward the Sun once free.
        if m.phase as u8 >= JunoPhase::Cruise as u8 && m.since("separation", t).is_some() {
            let body = holding(&seen, &p, t);
            let (r, _) = against(&seen, &p, body);
            crate::mission::point(
                &mut rocket,
                &space,
                &tb,
                -seen.sun.0.normalize(),
                r,
                body,
                t,
                m.mapped_at,
                &gravity,
            );
        } else if !matches!(rocket.steer, Steer::Free) {
            rocket.steer = Steer::Free;
            rocket.sas = false;
        }
        if t < task.at() {
            continue;
        }
        m.queue.pop_front();
        match task {
            Task::PlanInjection => match plan_injection(m, &seen, &p, &rocket, t) {
                Ok(spec) => {
                    m.queue.push_front(Task::Burn(spec));
                }
                Err(why) => m.fail(t, why),
            },
            Task::Separate { .. } => {
                rocket.own_axes_on_release = true;
                rocket.stage_requests += 1;
                m.marks.push(("separation", t));
                m.phase = JunoPhase::Cruise;
                m.note(
                    t,
                    format!(
                        "spacecraft separation, {:.0} m/s from Earth's centre, {:.0} km up",
                        seen.earth.1.length(),
                        (seen.earth.0.length() - p.list[p.earth].radius_m) / 1e3
                    ),
                );
            }
            Task::Arrays { .. } => {
                m.marks.push(("solar arrays out", t));
                m.note(t, "the three solar wings unfold, 20 m across".into());
            }
            Task::Dsm {
                name,
                share,
                juno_ms,
                ..
            } => {
                let Some(plan) = m.plan else {
                    m.fail(t, "no plan".into());
                    continue;
                };
                let aim = plan.flyby_aim(&p);
                let half = 0.5 * crate::mission::burn_time(&rocket, juno_ms.max(0.5 * plan.dsm_ms));
                let to_jupiter = plan.jupiter_aim(&p);
                match plan_to(
                    &p,
                    &seen,
                    t,
                    half,
                    &aim,
                    to_jupiter.as_ref(),
                    &[50e3, 50e3, 120.0],
                ) {
                    Some((ignite, dv, miss)) => {
                        let fly = dv * share;
                        m.note(
                            t,
                            format!(
                                "{name}: {:.1} m/s of {:.1} still needed for the flyby \
                                 (Juno's: {juno_ms:.0}); miss before {:.0}, {:.0} km, {:.1} h",
                                fly.length(),
                                dv.length(),
                                miss[0] / 1e3,
                                miss[1] / 1e3,
                                miss[2] / 3_600.0
                            ),
                        );
                        m.queue.push_front(Task::Burn(BurnSpec {
                            name,
                            ignite: ignite - 0.5 * crate::mission::burn_time(&rocket, fly.length()),
                            aim: Aim::Gain {
                                body: holding(&seen, &p, t),
                                dv: fly,
                            },
                            cutoff: Cutoff::Gained,
                            planned_dv: fly.length(),
                            rcs: false,
                        }));
                    }
                    None => m.fail(t, format!("{name}: no burn found to the Earth flyby")),
                }
            }
            Task::Correct { name, to_earth, .. } => {
                let Some(plan) = m.plan else {
                    m.fail(t, "no plan".into());
                    continue;
                };
                let (aim, tol) = if to_earth {
                    (Some(plan.flyby_aim(&p)), [1e3, 1e3, 5.0])
                } else {
                    (plan.jupiter_aim(&p), [20e3, 20e3, 20.0])
                };
                let Some(aim) = aim else {
                    m.fail(t, "no Jupiter".into());
                    continue;
                };
                // Looser far out (a year from the flyby a cm/s swings it hundreds of km; the
                // later corrections close it): the tolerances grow a step a month to go.
                let months = ((aim.t - t) / (30.0 * 86_400.0)).max(1.0);
                let tol = tol.map(|x| x * months);
                let mut rec = Correction {
                    name,
                    t,
                    ..Default::default()
                };
                let then = if to_earth { plan.jupiter_aim(&p) } else { None };
                match plan_to(&p, &seen, t, 600.0, &aim, then.as_ref(), &tol) {
                    Some((ignite, dv, miss)) => {
                        // Perijove comes when the path has it (the corrections hold the aim
                        // across Jupiter, not the day): the insertion is planned two days
                        // before it.
                        if !to_earth && miss[2].is_finite() {
                            let due = aim.t + miss[2] - 2.0 * 86_400.0;
                            for task in m.queue.iter_mut() {
                                if let Task::PlanJoi { at } = task {
                                    *at = due;
                                }
                            }
                            m.sort();
                        }
                        rec.miss_before = [miss[0], miss[1], miss[2]];
                        rec.planned_ms = dv.length();
                        let to = if to_earth {
                            "the Earth flyby"
                        } else {
                            "Jupiter"
                        };
                        if dv.length() < WAIVE_BELOW_MS {
                            rec.waived = true;
                            m.note(
                                t,
                                format!(
                                    "{name} waived: {:.3} m/s would do; miss {:.1}, {:.1} km, \
                                     {:.0} s at {to}",
                                    dv.length(),
                                    miss[0] / 1e3,
                                    miss[1] / 1e3,
                                    miss[2]
                                ),
                            );
                            m.corrections.push(rec);
                            continue;
                        }
                        m.note(
                            t,
                            format!(
                                "{name}: {:.3} m/s; miss before {:.1}, {:.1} km, {:.0} s at {to}",
                                dv.length(),
                                miss[0] / 1e3,
                                miss[1] / 1e3,
                                miss[2]
                            ),
                        );
                        m.corrections.push(rec);
                        let rcs = dv.length() < RCS_BELOW_MS;
                        let secs = if rcs {
                            0.0
                        } else {
                            crate::mission::burn_time(&rocket, dv.length())
                        };
                        m.queue.push_front(Task::Burn(BurnSpec {
                            name,
                            ignite: ignite - 0.5 * secs,
                            aim: Aim::Gain {
                                body: holding(&seen, &p, t),
                                dv,
                            },
                            cutoff: Cutoff::Gained,
                            planned_dv: dv.length(),
                            rcs,
                        }));
                    }
                    None => {
                        rec.waived = true;
                        m.corrections.push(rec);
                        m.note(t, format!("{name}: no correction found; flying on"));
                    }
                }
            }
            Task::PlanJoi { .. } => match plan_joi(m, &seen, &p, &rocket, t) {
                Ok(spec) => m.queue.push_front(Task::Burn(spec)),
                Err(why) => m.fail(t, why),
            },
            Task::Pj1 { at } => {
                if m.perijoves.len() >= 2 {
                    m.phase = JunoPhase::Done;
                    let pj1 = m.perijoves[1];
                    m.note(
                        t,
                        format!(
                            "the trip is flown: perijove 1 {:+.2} days from Juno's, {:.1} days \
                             after perijove 0; {:.2} billion km from the Cape to orbit",
                            (pj1.t - clock(flight::PJ1_UTC)) / 86_400.0,
                            (pj1.t - m.perijoves[0].t) / 86_400.0,
                            m.marks
                                .iter()
                                .find(|(w, _)| *w == "in orbit")
                                .map_or(m.travelled_m, |_| m.travelled_m)
                                / 1e12
                        ),
                    );
                } else {
                    // Wait for the coming low point (polling hourly holds the clock near real
                    // time: each wait is inside the warp's lead).
                    let next = m.coming.map_or(at + 86_400.0, |c| c.t.max(at) + 60.0);
                    m.queue.push_front(Task::Pj1 { at: next });
                }
            }
            Task::Burn(_) => {}
        }
    }
}

/// The Earth flyby's aim that sends the ship on to Jupiter's aim, worked out from the path as
/// it now comes in (as mission design does it, from the encounter after): a small push where
/// the predicted path enters Earth's sphere of influence, a day out, that puts the path after
/// the flyby on Jupiter's aim, read back as the aim across the approach and the time of
/// closest approach. A push there moves the aim by only ~0.9 km per cm/s, so Newton's method
/// is well behaved, where a push at the correction itself, a year out, would swing the flyby
/// hundreds of km per cm/s. `None` when the path does not enter Earth's sphere.
pub fn through_aim(p: &TripPlanets, legs: &[Leg], to: &Aimed) -> Option<Aimed> {
    let earth = p.earth;
    let leg = legs.iter().find(|l| l.body == earth)?;
    let (r, v) = leg_state_at(leg, leg.start);
    let mu = p.list[earth].mu;
    let entry = Conic::new(r, v, mu, leg.start);
    let push = engine_space::trip::plan_correction(
        &p.list,
        earth,
        &entry,
        to.t + 2.0 * 86_400.0,
        4,
        DVec3::ZERO,
        &|legs| solve_miss(&p.list, to, legs),
        &[2e3, 2e3],
    )?;
    // Read back the way the misses are read (the conic at the low point), so the correction
    // is not chasing the entry conic's 70 s and 10 km.
    let c = Conic::new(r, v + push.dv, mu, leg.start);
    let pushed = engine_space::predict(&p.list, earth, c, to.t + 2.0 * 86_400.0, 2);
    let (b, t, v_inf) = pass_of(&p.list, earth, &pushed)?;
    Some(Aimed {
        body: earth,
        b,
        v_inf,
        t,
        over_pole: None,
    })
}

/// A correction toward `aim` from the ship as seen at `t`: when its burn would go (after the
/// turn, and `half` more, half the burn's length, so it is centred there), the burn, and the
/// miss without it.
fn plan_to(
    p: &TripPlanets,
    seen: &Seen,
    t: f64,
    half: f64,
    aim: &Aimed,
    then: Option<&Aimed>,
    tol: &[f64],
) -> Option<(f64, DVec3, Vec<f64>)> {
    let ignite = t + crate::mission::LEAD_S + crate::mission::TURN_S + half;
    let body = holding(seen, p, t);
    let (r, v) = against(seen, p, body);
    let legs = ahead(p, body, r, v, t, ignite);
    let l = legs.last()?;
    let (body, (r, v)) = (l.body, l.end_state());
    let coast = Conic::new(r, v, p.list[body].mu, ignite);
    let until = aim.t + 2.0 * 86_400.0;
    let before = ahead(p, body, r, v, ignite, until);
    // Toward Earth with Jupiter given as `then`: the flyby's aim, worked out afresh.
    let refreshed = then.and_then(|to| through_aim(p, &before, to));
    let fallback = aim;
    let aim = refreshed.as_ref().unwrap_or(aim);
    let miss = pass_miss(&p.list, aim, &before).unwrap_or_else(|| vec![f64::NAN; 3]);
    // A first guess: none if the path already meets the body; else the two-body path to
    // the body's centre at the aim's time (Newton's method cannot find an encounter the path
    // does not come near). The other is tried if the first fails.
    let lambert_guess = if body == p.sun {
        let st = bodies_at(&p.list, aim.t);
        let target = st[aim.body].inertial_position - st[p.sun].inertial_position;
        lambert(p.list[p.sun].mu, r, target, aim.t - ignite, r.cross(v))
            .map_or(DVec3::ZERO, |(v1, _)| v1 - v)
    } else {
        DVec3::ZERO
    };
    let meets = before.iter().any(|l| l.body == aim.body);
    let guesses = if meets {
        [DVec3::ZERO, lambert_guess]
    } else {
        [lambert_guess, DVec3::ZERO]
    };
    let solve_from = |aim: &Aimed, guesses: &[DVec3]| {
        guesses.iter().find_map(|&guess| {
            engine_space::trip::plan_correction(
                &p.list,
                body,
                &coast,
                until,
                4,
                guess,
                &|legs| solve_miss(&p.list, aim, legs),
                tol,
            )
        })
    };
    let solve = |aim: &Aimed| solve_from(aim, &guesses);
    // The plan's own aim if the fresh one finds no burn.
    let mut burn = solve(aim).or_else(|| refreshed.and(Some(fallback)).and_then(solve))?;
    // The fresh aim hangs on the path coming in, which the correction itself changes: work
    // it out again from the corrected path and correct for that, until it holds.
    if let (Some(to), Some(_)) = (then, refreshed) {
        for _ in 0..4 {
            let Some(next) = through_aim(p, &burn.legs, to) else {
                break;
            };
            let Some(m) = pass_miss(&p.list, &next, &burn.legs) else {
                break;
            };
            if m.iter().zip(tol).all(|(x, t)| x.abs() <= *t) {
                break;
            }
            match solve_from(&next, &[burn.dv]) {
                Some(b) => burn = b,
                None => break,
            }
        }
    }
    Some((ignite, burn.dv, miss))
}

/// Plans the burn out of the parking orbit onto the way to the deep space burn's point.
fn plan_injection(
    m: &mut JunoTrip,
    seen: &Seen,
    p: &TripPlanets,
    rocket: &Rocket,
    t: f64,
) -> Result<BurnSpec, String> {
    let plan = juno_plan(p).ok_or("no plan to Jupiter")?;
    let (r, v) = seen.earth;
    let mu = p.list[p.earth].mu;
    let park = Conic::new(r, v, mu, t);
    let (t_b, guess) = injection_point(mu, &park, t + crate::mission::TURN_S, plan.v_inf_out)
        .ok_or("no injection point")?;
    let (r0, v0) = park.state_at(t_b);
    let coast = Conic::new(r0, v0, mu, t_b);
    let sun = p.sun;
    let burn = engine_space::trip::plan_correction(
        &p.list,
        p.earth,
        &coast,
        plan.dsm_t + 86_400.0,
        4,
        guess,
        &|legs| {
            let at = helio_at(sun, legs, plan.dsm_t)?;
            let d = at - plan.dsm_point;
            Some(vec![d.x, d.y, d.z])
        },
        &[20e6, 20e6, 20e6],
    )
    .ok_or("no injection found")?;
    let dv = burn.dv.length();
    let secs = crate::mission::burn_time(rocket, dv);
    let v1 = v0 + burn.dv;
    let after = Conic::new(r0, v1, mu, t_b);
    let arrive = t_b + TMI_AIM_S;
    let point = after.state_at(arrive).0;
    m.plan = Some(plan);
    m.note(
        t,
        format!(
            "plan: C3 {:.2} km²/s² (Juno's about 31); deep space burns {:.0} m/s in all (Juno: \
             344 + 388); Earth flyby {:.0} km up at {:.2} km/s; Jupiter at {:.2} km/s",
            plan.c3(),
            plan.dsm_ms,
            (plan.flyby_r - p.list[p.earth].radius_m) / 1e3,
            plan.flyby_in.length() / 1e3,
            plan.jupiter_in.length() / 1e3
        ),
    );
    m.note(
        t,
        format!(
            "TMI planned: {dv:.0} m/s in {:.0} min ({secs:.0} s burn)",
            (t_b - t) / 60.0
        ),
    );
    Ok(BurnSpec {
        name: "TMI",
        ignite: t_b - 0.5 * secs,
        aim: Aim::Lambert {
            body: p.earth,
            point,
            arrive,
            normal: r0.cross(v1),
        },
        cutoff: Cutoff::Gained,
        planned_dv: dv,
        rcs: false,
    })
}

/// What follows the burn out of Earth orbit.
fn after_injection(m: &mut JunoTrip, t: f64) {
    m.phase = JunoPhase::Cruise;
    let sep = t + (flight::SEPARATION_S - flight::MECO2_S);
    m.queue.push_back(Task::Separate { at: sep });
    m.queue.push_back(Task::Arrays {
        at: sep + flight::ARRAYS_AFTER_SEPARATION_S,
    });
    for (k, (name, when, juno_ms)) in flight::DSMS.into_iter().enumerate() {
        m.queue.push_back(Task::Dsm {
            at: clock_dh(when),
            name,
            share: if k == 0 { 0.5 } else { 1.0 },
            juno_ms,
        });
    }
    for (k, (name, when)) in flight::TCMS.into_iter().enumerate() {
        m.queue.push_back(Task::Correct {
            at: clock_dh(when),
            name,
            to_earth: k < flight::TCMS_TO_EARTH,
        });
    }
    m.queue.push_back(Task::PlanJoi {
        at: clock(flight::PJ0_UTC) - 2.0 * 86_400.0,
    });
    m.sort();
}

/// The orbit insertion: retrograde round perijove on the main engine until the orbit closes
/// to the capture period.
fn plan_joi(
    m: &mut JunoTrip,
    seen: &Seen,
    p: &TripPlanets,
    rocket: &Rocket,
    t: f64,
) -> Result<BurnSpec, String> {
    let jup = p.jupiter.ok_or("no Jupiter")?;
    let (r, v) = against(seen, p, jup);
    let mu = p.list[jup].mu;
    let c = Conic::new(r, v, mu, t);
    if c.energy() <= 0.0 {
        return Err("already bound to Jupiter".into());
    }
    let tp = periapsis_time(&c);
    let rp = c.periapsis();
    let vp = (2.0 * c.energy() + 2.0 * mu / rp).sqrt();
    let period = flight::CAPTURE_DAYS * 86_400.0;
    let a = (mu * (period / std::f64::consts::TAU).powi(2)).cbrt();
    let v_cap = (mu * (2.0 / rp - 1.0 / a)).sqrt();
    let dv = vp - v_cap;
    let secs = crate::mission::burn_time(rocket, dv);
    let ra = 2.0 * a - rp;
    m.note(
        t,
        format!(
            "JOI planned: perijove {:.0} km from the centre at {:.1} km/s, {dv:.0} m/s \
             (Juno: 542) in a {secs:.0} s burn (Juno: 2 102) centred on it",
            rp / 1e3,
            vp / 1e3
        ),
    );
    Ok(BurnSpec {
        name: "JOI",
        ignite: tp - 0.5 * secs,
        aim: Aim::Along {
            body: jup,
            sign: -1.0,
        },
        cutoff: Cutoff::ApoapsisBelow(ra),
        planned_dv: dv,
        rcs: false,
    })
}
