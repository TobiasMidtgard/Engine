//! Curiosity's trip from the Cape to Mars (Mars Science Laboratory, 26 November 2011 to
//! 6 August 2012): planning on the engine's own planets.

use std::collections::VecDeque;

use crate::mission::{Aim, BurnRecord, BurnSpec, Cutoff, TripBodies};
use engine::prelude::*;
use engine::world::physics::Velocity;
use engine::world::{Gravity, VehicleControls};
use engine_space::maneuver::lambert;
use engine_space::trip::bodies_at;
use engine_space::{CelestialBody, Leg, LegEnd, SpaceClock, SpaceState};
use engine_vehicles::VehicleForces;
use engine_vehicles::rocket::{
    AscentGuidance, DecouplerSpec, EngineSpec, PartKind, PartSpec, Propellant, RcsSpec, Rocket,
    RocketDesign, StageEvent, Steer, TankSpec,
};

/// Space clock seconds (from 2000-01-01 12:00) of a UTC date and time. The engine's Earth
/// turns on the clock as on universal time.
pub fn clock_at(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: f64) -> f64 {
    // Days from 1970-01-01 (Howard Hinnant's days_from_civil).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    // 2000-01-01 is day 10 957.
    ((days - 10_957) as f64) * 86_400.0 + ((hour - 12) * 3_600 + minute * 60) as f64 + second
}

/// A heliocentric transfer from one planet to another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transfer {
    pub depart: f64,
    pub arrive: f64,
    /// Leaving and arriving velocities against each planet (inertial axes), m/s.
    pub v_inf_out: DVec3,
    pub v_inf_in: DVec3,
}

impl Transfer {
    /// Launch energy, km²/s².
    pub fn c3(&self) -> f64 {
        self.v_inf_out.length_squared() / 1e6
    }
}

/// The two-body (Lambert) path round the Sun from `from` at `depart` to `to` at `arrive`,
/// prograde.
pub fn transfer(
    bodies: &[CelestialBody],
    from: usize,
    to: usize,
    depart: f64,
    arrive: f64,
) -> Option<Transfer> {
    let sun = bodies.iter().position(|b| b.parent.is_none())?;
    let s0 = bodies_at(bodies, depart);
    let s1 = bodies_at(bodies, arrive);
    let (r1, vp1) = (
        s0[from].inertial_position - s0[sun].inertial_position,
        s0[from].inertial_velocity - s0[sun].inertial_velocity,
    );
    let (r2, vp2) = (
        s1[to].inertial_position - s1[sun].inertial_position,
        s1[to].inertial_velocity - s1[sun].inertial_velocity,
    );
    let (v1, v2) = lambert(bodies[sun].mu, r1, r2, arrive - depart, r1.cross(vp1))?;
    Some(Transfer {
        depart,
        arrive,
        v_inf_out: v1 - vp1,
        v_inf_in: v2 - vp2,
    })
}

// ---------------------------------------------------------------- the launcher

/// Part numbers of the launch stack past [`crate::mars::part`]'s: the cruise stage, then the
/// launcher.
pub mod part {
    pub const CRUISE_SEP: u32 = 22;
    pub const CRUISE_STAGE: u32 = 23;
    pub const CRUISE_BALANCE: u32 = 24;
    pub const SPACECRAFT_SEP: u32 = 25;
    pub const CENTAUR_FORWARD: u32 = 26;
    pub const CENTAUR: u32 = 27;
    pub const RL10: u32 = 28;
    pub const INTERSTAGE: u32 = 29;
    pub const BOOSTER: u32 = 30;
    pub const RD180: u32 = 31;
    /// Up to five solids (the 551's fifth after the rest of the numbers).
    pub const SRB_SEP: [u32; 5] = [32, 33, 34, 35, 43];
    pub const SRB: [u32; 5] = [36, 37, 38, 39, 44];
    pub const CLAMPS: u32 = 40;
    pub const FAIRING: [u32; 2] = [FAIRING_0, FAIRING_1];
    pub const FAIRING_0: u32 = 41;
    pub const FAIRING_1: u32 = 42;
}

/// What the Atlas V 541 that launched MSL was (ULA's mission booklet and the MSL launch press
/// kit): the common core booster's RD-180, four solid motors, the Centaur upper stage with
/// one RL10, the 5.4 m fairing; and the cruise stage.
pub mod atlas {
    /// RD-180: 3 827 kN at sea level, 4 152 kN in vacuum, Isp 311.3 / 337.8 s; 5 480 kg.
    pub const RD180_SL_N: f32 = 3_827_000.0;
    pub const RD180_VAC_N: f32 = 4_152_000.0;
    /// Common core booster: 284 089 kg of kerosene and oxygen, 21 054 kg empty (engine in).
    pub const CCB_PROPELLANT_KG: f32 = 284_089.0;
    pub const CCB_DRY_KG: f32 = 21_054.0;
    /// AJ-60A solid motor: 46 697 kg, 42 630 kg of it propellant, burning about 94 s.
    pub const SRB_PROPELLANT_KG: f32 = 42_630.0;
    pub const SRB_DRY_KG: f32 = 4_067.0;
    pub const SRB_BURN_S: f32 = 94.0;
    pub const SRB_ISP_VAC_S: f32 = 279.3;
    /// Centaur: 20 830 kg of hydrogen and oxygen, 2 247 kg empty; RL10A-4-2 99.2 kN, Isp 451 s.
    pub const CENTAUR_PROPELLANT_KG: f32 = 20_830.0;
    pub const CENTAUR_DRY_KG: f32 = 2_247.0;
    pub const RL10_N: f32 = 99_200.0;
    pub const RL10_ISP_S: f32 = 451.0;
    /// The 5 m fairing (5.4 m across), about 4 t.
    pub const FAIRING_KG: f32 = 4_000.0;
    /// Liftoff: 531 t.
    pub const LIFTOFF_KG: f64 = 531_000.0;
    /// The cruise stage: 539 kg with 70 kg of hydrazine; its eight 4.4 N thrusters in two
    /// clusters; the solar array round its 4 m disk.
    pub const CRUISE_STAGE_KG: f32 = 539.0;
    pub const CRUISE_HYDRAZINE_KG: f32 = 70.0;
    pub const CRUISE_THRUSTER_N: f32 = 4.4;
    /// The two cruise balance masses (2 × 75 kg of tungsten), thrown off after the cruise
    /// stage to put the centre of mass off the axis for the entry's lift.
    pub const CRUISE_BALANCE_KG: f32 = 145.0;
    /// MSL at launch, 3 893 kg.
    pub const SPACECRAFT_KG: f64 = 3_893.0;
}

/// Where the spacecraft's attach ring sits in its own axes (the top of the cruise stage), m.
const SPACECRAFT_TOP_Y: f32 = 3.8;
/// The top of the Centaur's forward adapter in the launcher's axes, m.
pub const CENTAUR_TOP_Y: f32 = 52.0;

/// The cruise balance masses' place, craft axes: across the axis from the entry balance
/// masses, so that the two together balance the capsule for its cruise; thrown off, they
/// leave the centre of mass where the entry balance masses' side pulls it.
pub fn cruise_balance_at() -> Vec3 {
    let ebm = Vec3::from(crate::mars::EBM_AT);
    let ebm_kg = 150.0;
    Vec3::new(-ebm.x * ebm_kg / atlas::CRUISE_BALANCE_KG, ebm.y, 0.0)
}

pub(crate) fn add(
    parts: &mut Vec<PartSpec>,
    id: u32,
    name: &str,
    kind: PartKind,
    parent: u32,
    pos: [f32; 3],
    (radius, length, kg): (f32, f32, f32),
) -> usize {
    parts.push(PartSpec {
        part: id,
        name: name.into(),
        kind,
        parent: Some(parent),
        position: Vec3::from(pos),
        radius_m: radius,
        length_m: length,
        dry_mass_kg: kg,
        ..Default::default()
    });
    parts.len() - 1
}

/// MSL as it cruises to Mars: [`crate::mars::msl_design`] with the cruise stage on its
/// backshell and the cruise balance masses (in its own axes). Its staging: cruise stage away,
/// cruise balance masses away, then the landing's.
pub fn msl_cruise_parts() -> Vec<PartSpec> {
    use crate::mars::part as m;
    let mut parts = crate::mars::msl_design().parts;
    // The entry thrusters are armed once the cruise stage has gone (they are put back then:
    // see [`arm_entry`]); the cruise stage's own small thrusters fly the cruise.
    for p in parts.iter_mut() {
        if m::RCS.contains(&p.part) {
            p.rcs = None;
        }
    }
    let i = add(
        &mut parts,
        part::CRUISE_SEP,
        "Cruise stage separation",
        PartKind::Decoupler,
        m::BACKSHELL,
        [0.0, 3.0, 0.0],
        (0.8, 0.06, 12.0),
    );
    parts[i].decoupler = Some(DecouplerSpec {
        impulse_ns: 500.0,
        cut_parent: true,
    });
    let i = add(
        &mut parts,
        part::CRUISE_STAGE,
        "Cruise stage",
        PartKind::Structure,
        part::CRUISE_SEP,
        [0.0, 3.35, 0.0],
        (
            2.0,
            0.6,
            atlas::CRUISE_STAGE_KG - atlas::CRUISE_HYDRAZINE_KG - 12.0,
        ),
    );
    parts[i].tank = Some(TankSpec::full(
        Propellant::Monoprop,
        atlas::CRUISE_HYDRAZINE_KG,
    ));
    parts[i].rcs = Some(RcsSpec {
        thrust_n: atlas::CRUISE_THRUSTER_N,
        nozzles: 8,
        isp_s: 220.0,
        propellant: Propellant::Monoprop,
    });
    parts[i].top_radius_m = 0.9;
    let i = add(
        &mut parts,
        part::CRUISE_BALANCE,
        "Cruise balance masses",
        PartKind::RadialDecoupler,
        m::BACKSHELL,
        cruise_balance_at().to_array(),
        (0.12, 0.3, atlas::CRUISE_BALANCE_KG),
    );
    parts[i].decoupler = Some(DecouplerSpec {
        impulse_ns: 300.0,
        cut_parent: true,
    });
    let i = add(
        &mut parts,
        part::SPACECRAFT_SEP,
        "Spacecraft separation",
        PartKind::Decoupler,
        part::CRUISE_STAGE,
        [0.0, SPACECRAFT_TOP_Y - 0.05, 0.0],
        (0.8, 0.1, 30.0),
    );
    parts[i].decoupler = Some(DecouplerSpec {
        impulse_ns: 1_200.0,
        cut_parent: true,
    });
    for p in parts.iter_mut() {
        let name = match p.part {
            part::CRUISE_SEP => "cruisesep",
            part::CRUISE_STAGE => "cruise",
            part::CRUISE_BALANCE => "cbm",
            part::SPACECRAFT_SEP => "scsep",
            _ => continue,
        };
        p.catalog = format!("msl:{name}");
    }
    parts
}

/// The staging presses of the spacecraft after it has left the launcher.
fn msl_presses() -> Vec<StageEvent> {
    use crate::mars::part as m;
    let event = |name: &str, activate: &[u32]| StageEvent {
        name: name.into(),
        activate: activate.to_vec(),
    };
    let mut out = vec![
        event("Spacecraft separation", &[part::SPACECRAFT_SEP]),
        event("Cruise stage separation", &[part::CRUISE_SEP]),
        event("Cruise balance masses away", &[part::CRUISE_BALANCE]),
    ];
    out.extend(crate::mars::msl_design().stages);
    let _ = m::DESCENT_STAGE;
    out
}

/// The Atlas V 541 with MSL under its fairing, standing on the pad (y = 0 at the bottom of the
/// RD-180's bells). The spacecraft rides turned over, its cruise stage on the Centaur and its
/// heat shield up; it takes its own axes again when it is let go
/// ([`Rocket::own_axes_on_release`]).
///
/// Staging: RD-180 and solids lit; liftoff; solids away; fairing away; booster away and
/// Centaur lit; then the spacecraft's (see [`msl_presses`]).
pub fn atlas_msl_design() -> RocketDesign {
    let flip = Quat::from_rotation_x(std::f32::consts::PI);
    let lift = Vec3::new(0.0, CENTAUR_TOP_Y + SPACECRAFT_TOP_Y, 0.0);
    let parts: Vec<PartSpec> = msl_cruise_parts()
        .into_iter()
        .map(|mut p| {
            p.position = flip * p.position + lift;
            p.rotation = (flip * p.rotation).normalize();
            p
        })
        .collect();
    atlas_stack(
        "Atlas V 541 with Mars Science Laboratory",
        parts,
        msl_presses(),
        4,
    )
}

/// An Atlas V with `solids` solid motors (4 for the 541, 5 for the 551) under a spacecraft
/// whose parts (`payload`, in the launcher's axes, its root first) end in a separation ring
/// numbered [`part::SPACECRAFT_SEP`] at the Centaur's top ([`CENTAUR_TOP_Y`]); `presses` are
/// the spacecraft's own staging after the launcher's.
pub fn atlas_stack(
    name: &str,
    payload: Vec<PartSpec>,
    presses: Vec<StageEvent>,
    solids: usize,
) -> RocketDesign {
    let mut parts = payload;
    // Centaur.
    let i = add(
        &mut parts,
        part::CENTAUR_FORWARD,
        "Centaur forward adapter",
        PartKind::Structure,
        part::SPACECRAFT_SEP,
        [0.0, CENTAUR_TOP_Y - 0.4, 0.0],
        (1.525, 0.8, 300.0),
    );
    parts[i].top_radius_m = 0.9;
    // The Centaur's own hydrazine and thrusters, to hold and turn the stack in its coasts.
    parts[i].tank = Some(TankSpec::full(Propellant::Monoprop, 150.0));
    parts[i].rcs = Some(RcsSpec {
        thrust_n: 40.0,
        nozzles: 12,
        isp_s: 220.0,
        propellant: Propellant::Monoprop,
    });
    let i = add(
        &mut parts,
        part::CENTAUR,
        "Centaur",
        PartKind::Tank,
        part::CENTAUR_FORWARD,
        [0.0, CENTAUR_TOP_Y - 0.8 - 6.34, 0.0],
        (1.525, 12.68, atlas::CENTAUR_DRY_KG - 168.0 - 300.0),
    );
    parts[i].tank = Some(TankSpec::full(
        Propellant::Hydrolox,
        atlas::CENTAUR_PROPELLANT_KG,
    ));
    let centaur_bottom = CENTAUR_TOP_Y - 0.8 - 12.68;
    let i = add(
        &mut parts,
        part::RL10,
        "RL10",
        PartKind::Engine,
        part::CENTAUR,
        [0.0, centaur_bottom - 1.1, 0.0],
        (0.6, 2.3, 168.0),
    );
    parts[i].engine = Some(EngineSpec {
        thrust_vac_n: atlas::RL10_N,
        thrust_sl_n: 40_000.0,
        isp_vac_s: atlas::RL10_ISP_S,
        isp_sl_s: 180.0,
        gimbal_deg: 4.0,
        throttle_min: 1.0,
        propellant: Propellant::Hydrolox,
        ignitions: 3,
        spool_s: 2.0,
        axis: Vec3::Y,
        nozzle_radius_m: 0.585,
        nozzles: Vec::new(),
    });
    parts[i].stage = 4;
    // The interstage adapter goes with the booster.
    let ccb_top = centaur_bottom - 2.6;
    let i = add(
        &mut parts,
        part::INTERSTAGE,
        "Interstage adapter",
        PartKind::Decoupler,
        part::CENTAUR,
        [0.0, ccb_top + 1.3, 0.0],
        (1.905, 2.6, 1_000.0),
    );
    parts[i].top_radius_m = 1.525;
    parts[i].decoupler = Some(DecouplerSpec {
        impulse_ns: 30_000.0,
        cut_parent: true,
    });
    parts[i].stage = 4;
    // The common core booster.
    let ccb_bottom = 3.6;
    let ccb_len = ccb_top - ccb_bottom;
    let i = add(
        &mut parts,
        part::BOOSTER,
        "Common core booster",
        PartKind::Tank,
        part::INTERSTAGE,
        [0.0, 0.5 * (ccb_top + ccb_bottom), 0.0],
        (1.905, ccb_len, atlas::CCB_DRY_KG - 5_480.0),
    );
    parts[i].tank = Some(TankSpec::full(
        Propellant::Kerolox,
        atlas::CCB_PROPELLANT_KG,
    ));
    let i = add(
        &mut parts,
        part::RD180,
        "RD-180",
        PartKind::Engine,
        part::BOOSTER,
        [0.0, 1.8, 0.0],
        (1.6, 3.6, 5_480.0),
    );
    parts[i].engine = Some(EngineSpec {
        thrust_vac_n: atlas::RD180_VAC_N,
        thrust_sl_n: atlas::RD180_SL_N,
        isp_vac_s: 337.8,
        isp_sl_s: 311.3,
        gimbal_deg: 8.0,
        throttle_min: 0.47,
        propellant: Propellant::Kerolox,
        ignitions: 1,
        spool_s: 3.0,
        axis: Vec3::Y,
        nozzle_radius_m: 0.71,
        nozzles: vec![Vec3::new(0.78, -1.8, 0.0), Vec3::new(-0.78, -1.8, 0.0)],
    });
    parts[i].stage = 0;
    // The solids round the booster: four at the quarters, or five in six places with the
    // one over the booster's cable raceway left empty (the 551's).
    let flow = atlas::SRB_PROPELLANT_KG / atlas::SRB_BURN_S;
    let srb_vac = flow * atlas::SRB_ISP_VAC_S * 9.806_65;
    let solids = solids.clamp(1, 5);
    for k in 0..solids {
        let deg = if solids == 4 {
            45.0 + 90.0 * k as f32
        } else {
            // The raceway runs down the booster's −Z side (270°).
            [30.0, 90.0, 150.0, 210.0, 330.0][k]
        };
        let a = deg.to_radians();
        let (c, s) = (a.cos(), a.sin());
        let d = add(
            &mut parts,
            part::SRB_SEP[k],
            "Solid motor attach",
            PartKind::RadialDecoupler,
            part::BOOSTER,
            [2.1 * c, 12.0, 2.1 * s],
            (0.2, 1.0, 60.0),
        );
        parts[d].decoupler = Some(DecouplerSpec {
            impulse_ns: 40_000.0,
            cut_parent: true,
        });
        parts[d].stage = 2;
        let i = add(
            &mut parts,
            part::SRB[k],
            "Solid rocket motor",
            PartKind::Booster,
            part::SRB_SEP[k],
            [2.7 * c, 10.3, 2.7 * s],
            (0.79, 19.0, atlas::SRB_DRY_KG),
        );
        parts[i].top_radius_m = 0.25;
        parts[i].tank = Some(TankSpec::full(Propellant::Solid, atlas::SRB_PROPELLANT_KG));
        parts[i].engine = Some(EngineSpec {
            thrust_vac_n: srb_vac,
            thrust_sl_n: srb_vac * 250.0 / atlas::SRB_ISP_VAC_S,
            isp_vac_s: atlas::SRB_ISP_VAC_S,
            isp_sl_s: 250.0,
            gimbal_deg: 0.0,
            throttle_min: 1.0,
            propellant: Propellant::Solid,
            ignitions: 1,
            spool_s: 0.3,
            axis: Vec3::Y,
            nozzle_radius_m: 0.6,
            nozzles: Vec::new(),
        });
        parts[i].stage = 0;
    }
    let i = add(
        &mut parts,
        part::CLAMPS,
        "Hold-down posts",
        PartKind::LaunchClamp,
        part::BOOSTER,
        [4.5, 4.0, 0.0],
        (0.4, 4.0, 1.0),
    );
    parts[i].stage = 1;
    // The fairing: two halves from the booster's top to over the heat shield.
    let (f0, f1) = (ccb_top - 0.4, CENTAUR_TOP_Y + SPACECRAFT_TOP_Y + 5.6);
    for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
        let i = add(
            &mut parts,
            part::FAIRING[k],
            "Fairing half",
            PartKind::Fairing,
            part::CENTAUR_FORWARD,
            [side * 1.35, 0.5 * (f0 + f1), 0.0],
            (1.35, f1 - f0, 0.5 * atlas::FAIRING_KG),
        );
        parts[i].top_radius_m = 0.25;
        parts[i].stage = 3;
    }
    let event = |name: &str, activate: Vec<u32>| StageEvent {
        name: name.into(),
        activate,
    };
    let mut lit = vec![part::RD180];
    lit.extend(&part::SRB[..solids]);
    let mut stages = vec![
        event("RD-180 and solid motors ignition", lit),
        event("Liftoff", vec![part::CLAMPS]),
        event("Solid motors away", part::SRB_SEP[..solids].to_vec()),
        event("Fairing away", part::FAIRING.to_vec()),
        event(
            "Booster separation, Centaur ignition",
            vec![part::INTERSTAGE, part::RL10],
        ),
    ];
    stages.extend(presses);
    // Drawn by the range's own Atlas pieces.
    for p in parts.iter_mut() {
        let name = match p.part {
            part::CENTAUR_FORWARD => "forward",
            part::CENTAUR => "centaur",
            part::RL10 => "rl10",
            part::INTERSTAGE => "isa",
            part::BOOSTER => "ccb",
            part::RD180 => "rd180",
            part::FAIRING_0 | part::FAIRING_1 => "fairing",
            x if part::SRB.contains(&x) => "srb",
            x if part::SRB_SEP.contains(&x) => "srbsep",
            _ => continue,
        };
        p.catalog = format!("atlas:{name}");
    }
    RocketDesign {
        name: name.into(),
        parts,
        stages,
    }
}

// ---------------------------------------------------------------- the arrival

/// The path into Mars's air: the incoming hyperbola (its excess velocity and B-plane aim, both
/// inertial against Mars) and where it crosses the entry interface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arrival {
    /// Entry interface time (space clock).
    pub t: f64,
    pub v_inf: DVec3,
    /// From Mars's centre to where the incoming asymptote pierces the plane square to it, m.
    pub b: DVec3,
    /// The entry interface state, inertial against Mars.
    pub r: DVec3,
    pub v: DVec3,
    /// In Mars's air: where (degrees), heading (degrees clockwise from north), speed (m/s)
    /// and flight-path angle (degrees).
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub heading_deg: f64,
    pub speed_rel: f64,
    pub gamma_rel_deg: f64,
    /// Local solar time at the site then, hours.
    pub site_hour: f64,
    /// Where the parachute opening is aimed (latitude, longitude).
    pub aim: (f64, f64),
}

/// The hyperbola with excess velocity `v_inf` and aim `b` (square to it): its state where it
/// comes in through radius `r_ei`, and the time from there to its low point, s.
pub fn hyperbola_at(mu: f64, v_inf: DVec3, b: DVec3, r_ei: f64) -> Option<(DVec3, DVec3, f64)> {
    let vi = v_inf.length();
    let s = v_inf / vi;
    let bm = b.length();
    if bm <= 0.0 {
        return None;
    }
    let bh = b / bm;
    let h_dir = bh.cross(s);
    let a = mu / (vi * vi);
    let e = (1.0 + (bm / a).powi(2)).sqrt();
    let rp = a * (e - 1.0);
    if rp >= r_ei {
        return None;
    }
    let vp = (vi * vi + 2.0 * mu / rp).sqrt();
    let ecc = (s + bh * (e * e - 1.0).sqrt()) / e;
    let conic = engine_space::Conic::new(ecc * rp, h_dir.cross(ecc) * vp, mu, 0.0);
    // Back from the low point to the interface (radius grows going back).
    let (mut lo, mut hi) = (-1.0, 0.0);
    while conic.state_at(lo).0.length() < r_ei {
        lo *= 2.0;
        if lo < -1e7 {
            return None;
        }
    }
    for _ in 0..80 {
        let m = 0.5 * (lo + hi);
        if conic.state_at(m).0.length() < r_ei {
            hi = m;
        } else {
            lo = m;
        }
    }
    let t = 0.5 * (lo + hi);
    let (r, v) = conic.state_at(t);
    Some((r, v, -t))
}

/// The aim off Mars's centre that comes in through `r_ei` at the inertial flight-path angle
/// `gamma_deg`, m.
pub fn b_for(mu: f64, v_inf: f64, r_ei: f64, gamma_deg: f64) -> f64 {
    let v = (v_inf * v_inf + 2.0 * mu / r_ei).sqrt();
    r_ei * v * gamma_deg.to_radians().cos() / v_inf
}

/// A unit vector's latitude and longitude, degrees.
pub(crate) fn lat_lon(d: DVec3) -> (f64, f64) {
    let d = d.normalize();
    (
        d.y.clamp(-1.0, 1.0).asin().to_degrees(),
        d.x.atan2(d.z).to_degrees(),
    )
}

/// The arrival with excess velocity `v_inf`, aim `b` and entry interface time `t`, seen in
/// Mars's air, with the parachute's aim on its track for `site` (latitude, longitude).
pub fn arrival(
    bodies: &[CelestialBody],
    mars: usize,
    v_inf: DVec3,
    b: DVec3,
    t: f64,
    site: (f64, f64),
) -> Option<Arrival> {
    let mu = bodies[mars].mu;
    let r_ei = crate::mars::msl::EI_RADIUS_M;
    let (r, v, _) = hyperbola_at(mu, v_inf, b, r_ei)?;
    let s = bodies_at(bodies, t);
    let turn = s[mars].orientation;
    let rf = turn.inverse() * r;
    let vf = turn.inverse() * (v - s[mars].spin.cross(r));
    let up = rf.normalize();
    let east = DVec3::Y.cross(up).normalize();
    let north = up.cross(east);
    let level = vf - up * vf.dot(up);
    let heading = level
        .dot(east)
        .atan2(level.dot(north))
        .to_degrees()
        .rem_euclid(360.0);
    let (lat, lon) = lat_lon(rf);
    let site_dir = engine_space::dir_from_lat_lon(site.0, site.1);
    // Along the great circle from the interface over the site.
    let n = rf.cross(vf).normalize();
    let along = n.cross(site_dir).normalize();
    let aim = crate::mars::chute_aim(site_dir, along, bodies[mars].radius_m);
    // Local solar time at the site: the Sun's hour angle there.
    let sun = bodies.iter().position(|x| x.parent.is_none())?;
    let to_sun = turn.inverse() * (s[sun].inertial_position - s[mars].inertial_position);
    let flat = |d: DVec3| DVec3::new(d.x, 0.0, d.z).normalize();
    let (g, su) = (flat(site_dir), flat(to_sun));
    let hour_angle = su.cross(g).y.atan2(su.dot(g));
    Some(Arrival {
        t,
        v_inf,
        b,
        r,
        v,
        lat_deg: lat,
        lon_deg: lon,
        heading_deg: heading,
        speed_rel: vf.length(),
        gamma_rel_deg: (vf.dot(up) / vf.length()).asin().to_degrees(),
        site_hour: (12.0 + hour_angle.to_degrees() / 15.0).rem_euclid(24.0),
        aim: lat_lon(aim),
    })
}

/// The arrivals that put the parachute's opening on its aim short of `site`: the entry
/// interface at `gamma_deg` (inertial), the aim's direction round the incoming asymptote and
/// the entry time free (within half a sol of `t_guess`), checked with entry guidance's own
/// model (`model`, holding a middling bank). Best first: the one coming in nearest MSL's
/// heading.
pub fn aim_arrivals(
    bodies: &[CelestialBody],
    mars: usize,
    model: &crate::entry::EntryModel,
    v_inf: DVec3,
    t_guess: f64,
    site: (f64, f64),
    gamma_deg: f64,
) -> Vec<Arrival> {
    use crate::entry::BankPlan;
    let mu = bodies[mars].mu;
    let r_ei = crate::mars::msl::EI_RADIUS_M;
    let bm = b_for(mu, v_inf.length(), r_ei, gamma_deg);
    let s = v_inf.normalize();
    let pole = bodies_at(bodies, t_guess)[mars].orientation * DVec3::Y;
    let t_axis = s.cross(pole).normalize();
    let r_axis = s.cross(t_axis);
    let b_at = |theta: f64| (t_axis * theta.cos() + r_axis * theta.sin()) * bm;
    let site_dir = engine_space::dir_from_lat_lon(site.0, site.1);
    // Where the guidance's model ends against where it is aimed: along and across the track,
    // m (Mars axes).
    let miss = |theta: f64, t: f64| -> Option<(f64, f64, Arrival)> {
        let a = arrival(bodies, mars, v_inf, b_at(theta), t, site)?;
        let st = bodies_at(bodies, t);
        let turn = st[mars].orientation;
        let rf = turn.inverse() * a.r;
        let vf = turn.inverse() * (a.v - st[mars].spin.cross(a.r));
        let p = model.predict_lateral(rf, vf, BankPlan::hold(55f64.to_radians()), 0.0);
        let aim = engine_space::dir_from_lat_lon(a.aim.0, a.aim.1);
        let end = p.end.normalize();
        let n = rf.cross(vf).normalize();
        let along = n.cross(aim).normalize();
        let d = end - aim;
        let radius = bodies[mars].radius_m;
        Some((d.dot(along) * radius, d.dot(n) * radius, a))
    };
    // A coarse look first: the interface states round the asymptote (fixed in space), turned
    // into Mars's axes over the half sol either side, against the site moved back by how far
    // the entry flies.
    let reach = {
        let Some(a) = arrival(bodies, mars, v_inf, b_at(0.0), t_guess, site) else {
            return Vec::new();
        };
        let st = bodies_at(bodies, t_guess);
        let turn = st[mars].orientation;
        let rf = turn.inverse() * a.r;
        let vf = turn.inverse() * (a.v - st[mars].spin.cross(a.r));
        let p = model.predict_lateral(rf, vf, BankPlan::hold(55f64.to_radians()), 0.0);
        rf.normalize().angle_between(p.end.normalize())
    };
    let sol = bodies[mars].rotation_period_s.abs().max(1.0);
    let mut coarse: Vec<(f64, f64, f64)> = Vec::new();
    let steps_t = 240;
    for k in 0..72 {
        let theta = (k as f64 * 5.0).to_radians();
        let Some((r, v, _)) = hyperbola_at(mu, v_inf, b_at(theta), r_ei) else {
            continue;
        };
        let n = r.cross(v).normalize();
        // Where it comes down, inertial: the interface carried on round its plane.
        let down = r.normalize() * reach.cos() + n.cross(r.normalize()) * reach.sin();
        let mut best = (f64::INFINITY, 0.0);
        for j in 0..=steps_t {
            let t = t_guess + sol * (j as f64 / steps_t as f64 - 0.5);
            let turn = bodies_at(bodies, t)[mars].orientation;
            let d = (turn.inverse() * down).angle_between(site_dir);
            if d < best.0 {
                best = (d, t);
            }
        }
        coarse.push((best.0, theta, best.1));
    }
    // Local best aims round the circle.
    let n = coarse.len();
    let mut seeds: Vec<(f64, f64)> = (0..n)
        .filter(|&i| {
            let (p, q) = (coarse[(i + n - 1) % n].0, coarse[(i + 1) % n].0);
            coarse[i].0 <= p && coarse[i].0 <= q && coarse[i].0 < 0.05
        })
        .map(|i| (coarse[i].1, coarse[i].2))
        .collect();
    seeds.truncate(4);
    // Newton on (aim angle, time) against the model's miss.
    let mut out: Vec<Arrival> = Vec::new();
    for (mut theta, mut t) in seeds {
        let mut done = None;
        for _ in 0..20 {
            let Some((fa, fc, a)) = miss(theta, t) else {
                break;
            };
            if fa.abs() < 50.0 && fc.abs() < 50.0 {
                done = Some(a);
                break;
            }
            let (dth, dt) = (1e-4, 2.0);
            let (Some((fa1, fc1, _)), Some((fa2, fc2, _))) =
                (miss(theta + dth, t), miss(theta, t + dt))
            else {
                break;
            };
            let j = [
                [(fa1 - fa) / dth, (fa2 - fa) / dt],
                [(fc1 - fc) / dth, (fc2 - fc) / dt],
            ];
            let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
            if det.abs() < 1e-12 {
                break;
            }
            let step_th = (-fa * j[1][1] + fc * j[0][1]) / det;
            let step_t = (-fc * j[0][0] + fa * j[1][0]) / det;
            theta += step_th.clamp(-0.2, 0.2);
            t += step_t.clamp(-3_600.0, 3_600.0);
        }
        if let Some(a) = done
            && !out
                .iter()
                .any(|o| (o.t - a.t).abs() < 60.0 && o.b.distance(a.b) < 1e4)
        {
            out.push(a);
        }
    }
    let msl_heading = crate::mars::msl::EI_HEADING_DEG;
    let off = |a: &Arrival| {
        let d = (a.heading_deg - msl_heading).rem_euclid(360.0);
        d.min(360.0 - d)
    };
    out.sort_by(|a, b| off(a).total_cmp(&off(b)));
    out
}

// ---------------------------------------------------------------- MSL's flight

/// What MSL's launch and cruise did (the launch press kit; Martin-Mur et al., "Mars Science
/// Laboratory Interplanetary Navigation Performance", and Abilleira et al., "MSL Trajectory
/// Correction Maneuvers", ISSFD 2012).
pub mod flight {
    /// Liftoff from Cape Canaveral's SLC-41, 26 November 2011 at 15:02:00 UTC.
    pub const LAUNCH_UTC: (i64, i64, i64, i64, i64) = (2011, 11, 26, 15, 2);
    /// Its pad (the range's pad is LC-39A, 3 km north).
    pub const PAD_LAT_DEG: f64 = 28.583;
    pub const PAD_LON_DEG: f64 = -80.583;
    /// The parking orbit: 165 × 324 km.
    pub const PARK_LOW_M: f64 = 165_000.0;
    pub const PARK_HIGH_M: f64 = 324_000.0;
    /// Seconds after liftoff: solids away, fairing away, booster engine cut-off, Centaur's
    /// first burn out (MECO-1), its second burn (MES-2 to MECO-2), spacecraft separation.
    pub const SRB_AWAY_S: f64 = 112.0;
    pub const FAIRING_S: f64 = 204.0;
    pub const BECO_S: f64 = 273.0;
    pub const MECO1_S: f64 = 690.0;
    pub const MES2_S: f64 = 1_865.0;
    pub const MECO2_S: f64 = 2_345.0;
    /// The Atlas V steers its booster closed-loop from the solids' jettison (press 2) on,
    /// the gravity turn handing it over climbing at 45°: MECO-1 at L+715 s into 165 km
    /// (MSL's L+690 s).
    pub const GUIDED_FROM_PRESS: usize = 2;
    pub const HANDOVER_GAMMA_DEG: f32 = 45.0;
    pub const SEPARATION_S: f64 = 2_568.0;
    /// Trajectory corrections: name, date (UTC), size m/s (0: planned and waived, the
    /// delivery already good enough).
    /// A day and hour (UTC): year, month, day, hour.
    pub type DayHour = (i64, i64, i64, i64);
    pub const TCMS: [(&str, DayHour, f64); 6] = [
        ("TCM-1", (2012, 1, 11, 18), 5.50),
        ("TCM-2", (2012, 3, 26, 18), 0.71),
        ("TCM-3", (2012, 6, 26, 18), 0.041),
        ("TCM-4", (2012, 7, 28, 18), 0.011),
        ("TCM-5", (2012, 8, 3, 18), 0.0),
        ("TCM-6", (2012, 8, 5, 20), 0.0),
    ];
    /// Hydrazine the corrections used, kg.
    pub const TCM_HYDRAZINE_KG: f64 = 21.2;
    /// The design entry interface: 6 August 2012, 05:10:45.56 UTC, 3 522.2 km from Mars's
    /// centre, 15.5° below the horizon (inertial); delivered 0.013° shallow.
    pub const EI_UTC: (i64, i64, i64, i64, i64, f64) = (2012, 8, 6, 5, 10, 45.56);
    pub const EI_GAMMA_DEG: f64 = -15.5;
    pub const EI_GAMMA_DELIVERED_ERR_DEG: f64 = 0.013;
    /// Cruise stage away 10 minutes before the entry interface, the cruise balance masses
    /// about two minutes later.
    pub const CRUISE_STAGE_BEFORE_S: f64 = 600.0;
    pub const BALANCE_BEFORE_S: f64 = 480.0;
    /// 567 million km flown; Earth 248 million km away at landing (13.8 light minutes).
    pub const TRAVELLED_M: f64 = 567e9;
    pub const EARTH_AT_LANDING_M: f64 = 248e9;
}

/// The injection is aimed off Mars by this much across its approach, m, so the spent Centaur
/// (left on the injection's path) could never hit it; the first correction takes the aim off
/// (planetary protection, as every Mars lander flies).
pub const INJECTION_BIAS_M: f64 = 60_000e3;

/// Where an arrival is aimed in the plane square to its approach (unit axes: across, with
/// Mars's equator, and the third).
pub(crate) fn b_axes(v_inf: DVec3, pole: DVec3) -> (DVec3, DVec3) {
    let s = v_inf.normalize();
    let t = s.cross(pole).normalize();
    (t, s.cross(t))
}

/// The time the hyperbola of `conic` (round Mars) passes its low point.
pub(crate) fn periapsis_time(conic: &engine_space::Conic) -> f64 {
    let (r, v) = (conic.position, conic.velocity);
    let mu = conic.mu;
    let e_vec = ((v.length_squared() - mu / r.length()) * r - r.dot(v) * v) / mu;
    let e = e_vec.length();
    let a = -mu / (2.0 * conic.energy());
    if e <= 1.0 || a >= 0.0 {
        return conic.epoch;
    }
    let cos_nu = (e_vec.dot(r) / (e * r.length())).clamp(-1.0, 1.0);
    let nu = if r.dot(v) >= 0.0 {
        cos_nu.acos()
    } else {
        -cos_nu.acos()
    };
    let f = 2.0 * (((e - 1.0) / (e + 1.0)).sqrt() * (0.5 * nu).tan()).atanh();
    let n = (mu / (-a).powi(3)).sqrt();
    conic.epoch - (e * f.sinh() - f) / n
}

/// The B-plane aim of an osculating hyperbola round Mars, and its excess velocity.
pub(crate) fn b_of(conic: &engine_space::Conic) -> Option<(DVec3, DVec3)> {
    let (r, v) = (conic.position, conic.velocity);
    let mu = conic.mu;
    let energy = conic.energy();
    if energy <= 0.0 {
        return None;
    }
    let vi = (2.0 * energy).sqrt();
    let h = r.cross(v);
    let hh = h.normalize();
    let e_vec = ((v.length_squared() - mu / r.length()) * r - r.dot(v) * v) / mu;
    let e = e_vec.length();
    let ee = e_vec / e;
    let s = ee / e + hh.cross(ee) * ((e * e - 1.0).sqrt() / e);
    Some((s.cross(hh) * (h.length() / vi), s * vi))
}

/// How a predicted path comes to Mars.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Approach {
    /// Down into the air: the entry interface (time, inertial state against Mars).
    Entry { t: f64, r: DVec3, v: DVec3 },
    /// Past it: the B-plane aim, the excess velocity and when it passes nearest.
    Pass { b: DVec3, v_inf: DVec3, t: f64 },
}

/// How the path `legs` comes to Mars (`bodies[mars]`): into its air, or past it (inside its
/// sphere of influence or, nearest, outside).
pub fn approach(bodies: &[CelestialBody], mars: usize, legs: &[Leg]) -> Option<Approach> {
    let mu = bodies[mars].mu;
    if let Some(leg) = legs.iter().find(|l| l.body == mars) {
        if leg.ends == LegEnd::Floor {
            // On down from the floor to the entry interface on its conic (the air above it is
            // next to nothing).
            let (r1, v1) = leg.end_state();
            let c = engine_space::Conic::new(r1, v1, mu, leg.end);
            let r_ei = crate::mars::msl::EI_RADIUS_M;
            if r1.length() <= r_ei {
                return Some(Approach::Entry {
                    t: leg.end,
                    r: r1,
                    v: v1,
                });
            }
            let (mut lo, mut hi) = (leg.end, leg.end + 1.0);
            while c.state_at(hi).0.length() > r_ei {
                hi = lo + 2.0 * (hi - lo);
                if hi - leg.end > 3_600.0 {
                    return None;
                }
            }
            for _ in 0..60 {
                let m = 0.5 * (lo + hi);
                if c.state_at(m).0.length() > r_ei {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            let t = 0.5 * (lo + hi);
            let (r, v) = c.state_at(t);
            return Some(Approach::Entry { t, r, v });
        }
        let (t, _) = leg.lowest;
        let (r, v) = engine_space::trip::leg_state_at(leg, t);
        let c = engine_space::Conic::new(r, v, mu, t);
        let (b, v_inf) = b_of(&c)?;
        return Some(Approach::Pass {
            b,
            v_inf,
            t: periapsis_time(&c),
        });
    }
    // Outside its reach: the nearest pass along the last leg round the Sun (after any
    // flyby), as a straight line.
    let sun = bodies.iter().position(|b| b.parent.is_none())?;
    let leg = legs.iter().rev().find(|l| l.body == sun)?;
    let rel = |t: f64| {
        let (r, v) = engine_space::trip::leg_state_at(leg, t);
        let s = bodies_at(bodies, t);
        (
            r - (s[mars].inertial_position - s[sun].inertial_position),
            v - (s[mars].inertial_velocity - s[sun].inertial_velocity),
        )
    };
    let n = 400;
    let (t0, t1) = (leg.start, leg.end);
    let mut best = (f64::INFINITY, t0);
    for i in 0..=n {
        let t = t0 + (t1 - t0) * i as f64 / n as f64;
        let d = rel(t).0.length();
        if d < best.0 {
            best = (d, t);
        }
    }
    let span = (t1 - t0) / n as f64;
    let (mut a, mut b) = ((best.1 - span).max(t0), (best.1 + span).min(t1));
    for _ in 0..60 {
        let m1 = a + (b - a) / 3.0;
        let m2 = b - (b - a) / 3.0;
        if rel(m1).0.length() < rel(m2).0.length() {
            b = m2;
        } else {
            a = m1;
        }
    }
    let t = 0.5 * (a + b);
    let (r, v) = rel(t);
    let s = v.normalize();
    Some(Approach::Pass {
        b: r - s * r.dot(s),
        v_inf: v,
        t,
    })
}

/// How far a predicted path misses the arrival aimed at (`target`), for the corrections:
/// once it comes down into the air, the entry interface's flight-path angle (as the across
/// aim it takes to fix it, m) and where it is in Mars's axes, along and across the target's
/// track (m); short of that, the B-plane aim's two parts and the time (s), against the target
/// with `bias` added to its aim.
pub fn arrival_miss(
    bodies: &[CelestialBody],
    mars: usize,
    target: &Arrival,
    bias: DVec3,
    legs: &[Leg],
) -> Option<Vec<f64>> {
    let mu = bodies[mars].mu;
    let r_ei = crate::mars::msl::EI_RADIUS_M;
    let st = bodies_at(bodies, target.t);
    let (t_axis, r_axis) = b_axes(target.v_inf, st[mars].orientation * DVec3::Y);
    let (_, _, to_low) = hyperbola_at(mu, target.v_inf, target.b, r_ei)?;
    match approach(bodies, mars, legs)? {
        Approach::Entry { t, r, v } if bias == DVec3::ZERO => {
            let gamma = (r.dot(v) / (r.length() * v.length())).asin();
            let gamma_t = (target.r.dot(target.v) / (target.r.length() * target.v.length())).asin();
            // The aim's slope against the angle there.
            let vi = target.v_inf.length();
            let db_dgamma = r_ei * target.v.length() * gamma_t.sin() / vi;
            let fixed = |tt: f64, x: DVec3| bodies_at(bodies, tt)[mars].orientation.inverse() * x;
            let at = fixed(t, r);
            let want = fixed(target.t, target.r);
            let vf = fixed(target.t, target.v);
            let up = want.normalize();
            let along = (vf - up * vf.dot(up)).normalize();
            let across = up.cross(along);
            let d = at - want;
            Some(vec![
                (gamma - gamma_t) * db_dgamma,
                d.dot(along),
                d.dot(across),
            ])
        }
        Approach::Entry { t, r, v } => {
            let c = engine_space::Conic::new(r, v, mu, t);
            let (b, _) = b_of(&c)?;
            let want = target.b + bias;
            Some(vec![
                (b - want).dot(t_axis),
                (b - want).dot(r_axis),
                periapsis_time(&c) - (target.t + to_low),
            ])
        }
        Approach::Pass { b, t, .. } => {
            let want = target.b + bias;
            Some(vec![
                (b - want).dot(t_axis),
                (b - want).dot(r_axis),
                t - (target.t + to_low),
            ])
        }
    }
}

/// The launch azimuth from the pad at `t` whose plane holds the departure's direction
/// `v_inf_out` (so the injection needs no turn of plane), within 30° of due east.
pub fn launch_azimuth(
    bodies: &[CelestialBody],
    earth: usize,
    lat_deg: f64,
    lon_deg: f64,
    t: f64,
    v_inf_out: DVec3,
) -> Option<f64> {
    let s = v_inf_out.normalize();
    let side =
        |az: f64| engine_space::trip::launch_plane(bodies, earth, lat_deg, lon_deg, az, t).dot(s);
    let mut best: Option<f64> = None;
    let mut prev = (60.0, side(60.0));
    for k in 1..=60 {
        let az = 60.0 + k as f64;
        let f = side(az);
        if f.signum() != prev.1.signum() {
            let (mut a, mut fa, mut b) = (prev.0, prev.1, az);
            for _ in 0..50 {
                let m = 0.5 * (a + b);
                let fm = side(m);
                if fm.signum() == fa.signum() {
                    (a, fa) = (m, fm);
                } else {
                    b = m;
                }
            }
            let root = 0.5 * (a + b);
            if best.is_none_or(|x| (root - 90.0).abs() < (x - 90.0).abs()) {
                best = Some(root);
            }
        }
        prev = (az, f);
    }
    best
}

/// Where in the parking orbit `park` (round a body of `mu`) after `from` an impulsive burn
/// puts the ship on the hyperbola leaving along `v_inf_out` with its low point there, and that
/// burn (clock, inertial velocity change).
pub fn injection_point(
    mu: f64,
    park: &engine_space::Conic,
    from: f64,
    v_inf_out: DVec3,
) -> Option<(f64, DVec3)> {
    let n = park.position.cross(park.velocity).normalize();
    let s = v_inf_out.normalize();
    let s_p = (s - n * s.dot(n)).normalize();
    let vi = v_inf_out.length();
    // Where in the turn the burn should be: its low point that far back round from the way
    // out (the hyperbola's turn: acos(−1/e)).
    let off = |t: f64| {
        let (r, _) = park.state_at(t);
        let e = 1.0 + r.length() * vi * vi / mu;
        let nu = (-1.0 / e).acos();
        let want = DQuat::from_axis_angle(n, -nu) * s_p;
        let rh = r.normalize();
        // Signed angle from the wanted point to where the ship is, round the plane.
        want.cross(rh).dot(n).atan2(want.dot(rh))
    };
    let period = park.period()?;
    let mut t_b = None;
    let step = 10.0;
    let mut prev = (from, off(from));
    let mut t = from + step;
    while t < from + 1.5 * period {
        let f = off(t);
        if prev.1 < 0.0 && f >= 0.0 && (f - prev.1).abs() < 1.0 {
            let (mut a, mut b) = (prev.0, t);
            for _ in 0..50 {
                let m = 0.5 * (a + b);
                if off(m) < 0.0 {
                    a = m;
                } else {
                    b = m;
                }
            }
            t_b = Some(0.5 * (a + b));
            break;
        }
        prev = (t, f);
        t += step;
    }
    let t_b = t_b?;
    let (r, v) = park.state_at(t_b);
    let w = n.cross(r.normalize());
    let v_after = w * (vi * vi + 2.0 * mu / r.length()).sqrt();
    Some((t_b, v_after - v))
}

/// The trans-Mars injection out of `park` (a conic round Earth): the impulsive burn at its
/// best point after `from`, onto the hyperbola leaving along `v_inf_out` with its low point
/// there, then corrected on the predicted path to Mars (Earth, Sun and Mars all pulling) to
/// arrive on `target`'s aim moved by `bias`.
#[allow(clippy::too_many_arguments)]
pub fn plan_injection(
    bodies: &[CelestialBody],
    earth: usize,
    mars: usize,
    park: &engine_space::Conic,
    from: f64,
    v_inf_out: DVec3,
    target: &Arrival,
    bias: DVec3,
) -> Option<engine_space::trip::Burn> {
    let mu = bodies[earth].mu;
    let (t_b, guess) = injection_point(mu, park, from, v_inf_out)?;
    let (r, v) = park.state_at(t_b);
    let coast = engine_space::Conic::new(r, v, mu, t_b);
    let until = target.t + 2.0 * 86_400.0;
    engine_space::trip::plan_correction(
        bodies,
        earth,
        &coast,
        until,
        4,
        guess,
        &|legs| arrival_miss(bodies, mars, target, bias, legs),
        &[3_000e3, 3_000e3, 3_600.0],
    )
}

// ---------------------------------------------------------------- the trip, flown

/// Where the trip is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TripPhase {
    /// In the parking orbit, the injection planned and waited for.
    #[default]
    Parking,
    /// The Centaur's second burn.
    Injection,
    /// On the way: eight and a half months round the Sun.
    Cruise,
    /// The last hours: cruise stage away, balance masses away, the turn to entry.
    Approach,
    /// Into the air: the landing ([`crate::mars::MarsLanding`]) flies it now.
    Landing,
    /// The rover on the ground.
    Landed,
    Failed,
}

/// A trajectory correction as flown (or waived).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Correction {
    pub name: &'static str,
    pub t: f64,
    /// The miss it was planned against (see [`arrival_miss`]): across aim, along, across, m
    /// (or the B-plane's two and the time).
    pub miss_before: [f64; 3],
    pub planned_ms: f64,
    pub flown_ms: f64,
    pub waived: bool,
    /// MSL's own, m/s.
    pub msl_ms: f64,
}

/// Where the lander came into the air.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Interface {
    pub t: f64,
    /// Over the datum, m; against the air, m/s; below the horizon, deg (inertial too).
    pub height_m: f64,
    pub speed_rel: f64,
    pub gamma_rel_deg: f64,
    pub gamma_deg: f64,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub heading_deg: f64,
}

/// What comes next.
#[derive(Debug, Clone, PartialEq)]
enum TripTask {
    PlanInjection,
    Burn(BurnSpec),
    /// Let the spacecraft go from the Centaur.
    Separate {
        at: f64,
    },
    Correct {
        at: f64,
        name: &'static str,
        msl_ms: f64,
    },
    CruiseStage {
        at: f64,
    },
    Balance {
        at: f64,
    },
    /// Wait for the entry interface.
    Interface {
        at: f64,
    },
}

impl TripTask {
    fn at(&self) -> f64 {
        match self {
            TripTask::PlanInjection => f64::NEG_INFINITY,
            TripTask::Burn(b) => b.ignite,
            TripTask::Separate { at }
            | TripTask::Correct { at, .. }
            | TripTask::CruiseStage { at }
            | TripTask::Balance { at }
            | TripTask::Interface { at } => *at,
        }
    }

    fn what(&self) -> String {
        match self {
            TripTask::PlanInjection => "plan the trans-Mars injection".into(),
            TripTask::Burn(b) => b.name.into(),
            TripTask::Separate { .. } => "spacecraft separation".into(),
            TripTask::Correct { name, .. } => (*name).into(),
            TripTask::CruiseStage { .. } => "cruise stage separation".into(),
            TripTask::Balance { .. } => "cruise balance masses away".into(),
            TripTask::Interface { .. } => "entry interface".into(),
        }
    }
}

/// A burn being flown.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Flying {
    pub spec: BurnSpec,
    pub record: BurnRecord,
    /// Where the burn began (position, velocity, clock): a [`Aim::Gain`] is gained against
    /// the coast from there, not against the velocity at the start, which the Sun's pull
    /// alone changes by 7 m/s over a twenty-minute correction on the thrusters.
    start: Option<(DVec3, DVec3, f64)>,
    last_dir: DVec3,
    cut: bool,
    cut_at: f64,
    /// How long the whole burn should take, s, judged at its first step (judged again as it
    /// burns, at the lighter mass, the Centaur's 7-minute injection looked twice too long
    /// in its last minute and was cut 73 m/s short).
    should_s: Option<f64>,
}

/// The ship as of the last frame, against Earth, the Sun and Mars (inertial axes).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Seen {
    pub t: f64,
    pub earth: (DVec3, DVec3),
    pub sun: (DVec3, DVec3),
    pub mars: (DVec3, DVec3),
    /// Against every body of [`TripPlanets::list`], by its place there.
    pub of: Vec<(DVec3, DVec3)>,
}

/// Put on the launcher in its parking orbit (with the simulation focus) to fly MSL to Mars:
/// the injection, the separation, the corrections on the way, the cruise stage and balance
/// masses at the end, and the hand-over to the landing at the entry interface.
#[derive(Component, Debug, Clone)]
pub struct MarsTrip {
    pub phase: TripPhase,
    /// Liftoff (space clock).
    pub launch_t: f64,
    pub transfer: Option<Transfer>,
    /// The arrival aimed at (fixed at the injection's planning).
    pub target: Option<Arrival>,
    /// The injection's aim off Mars (see [`INJECTION_BIAS_M`]).
    pub bias: DVec3,
    pub burns: Vec<BurnRecord>,
    pub corrections: Vec<Correction>,
    pub entry: Option<Interface>,
    pub notes: Vec<String>,
    /// The path flown round the Sun, m.
    pub travelled_m: f64,
    /// When the next real-time event is.
    pub next_at: f64,
    /// Samples of the trip for charts: space clock, position against the Sun, Earth's and
    /// Mars's (every few hours of the cruise).
    pub track: Vec<(f64, DVec3, DVec3, DVec3)>,
    /// The moments that matter, as they came: what (`"separation"`, `"cruise stage away"`,
    /// `"cruise balance masses away"`, `"entry interface"`) and when (space clock).
    pub marks: Vec<(&'static str, f64)>,
    queue: VecDeque<TripTask>,
    active: Option<Flying>,
    seen: Option<Seen>,
    mapped_at: f64,
    held: Option<&'static str>,
    last_sun: Option<DVec3>,
}

impl MarsTrip {
    pub fn new(launch_t: f64) -> Self {
        Self {
            phase: TripPhase::Parking,
            launch_t,
            transfer: None,
            target: None,
            bias: DVec3::ZERO,
            burns: Vec::new(),
            corrections: Vec::new(),
            entry: None,
            notes: Vec::new(),
            travelled_m: 0.0,
            next_at: f64::NEG_INFINITY,
            track: Vec::new(),
            marks: Vec::new(),
            queue: VecDeque::from([TripTask::PlanInjection]),
            active: None,
            seen: None,
            mapped_at: f64::NAN,
            held: None,
            last_sun: None,
        }
    }

    /// Moves the queued cruise stage, balance mass and interface events onto a newly
    /// predicted entry interface time `ei` (space clock).
    fn retime_entry(&mut self, ei: f64) {
        for task in self.queue.iter_mut() {
            match task {
                TripTask::CruiseStage { at } => *at = ei - flight::CRUISE_STAGE_BEFORE_S,
                TripTask::Balance { at } => *at = ei - flight::BALANCE_BEFORE_S,
                TripTask::Interface { at } => *at = ei - 30.0,
                _ => {}
            }
        }
    }

    /// Seconds since the moment `what` came ([`MarsTrip::marks`]), at space clock `t`.
    pub fn since(&self, what: &str, t: f64) -> Option<f64> {
        self.marks
            .iter()
            .find(|(w, _)| *w == what)
            .map(|(_, at)| t - at)
    }

    /// The burn called `name`, flown or flying.
    pub fn burn(&self, name: &str) -> Option<&BurnRecord> {
        self.burns
            .iter()
            .find(|b| b.name == name)
            .or_else(|| self.burn_progress().filter(|b| b.name == name))
    }

    /// What comes next and when (space clock).
    pub fn next_event(&self) -> Option<(String, f64)> {
        self.queue.front().map(|t| (t.what(), t.at()))
    }

    /// The burn being flown, as far as it has got.
    pub fn burn_progress(&self) -> Option<&BurnRecord> {
        self.active.as_ref().map(|a| &a.record)
    }

    /// The ship as last seen: space clock and positions against the Sun, Earth and Mars.
    pub fn seen(&self) -> Option<(f64, DVec3, DVec3, DVec3)> {
        self.seen
            .as_ref()
            .map(|s| (s.t, s.sun.0, s.earth.0, s.mars.0))
    }

    /// Velocity against Earth, the Sun and Mars as last seen.
    pub fn speeds(&self) -> Option<(f64, f64, f64)> {
        self.seen
            .as_ref()
            .map(|s| (s.earth.1.length(), s.sun.1.length(), s.mars.1.length()))
    }

    fn note(&mut self, t: f64, s: String) {
        let d = (t - self.launch_t) / 86_400.0;
        engine::core::log::info!("mars trip, L+{d:.3} d: {s}");
        self.notes.push(format!("L+{d:.3} d: {s}"));
    }

    fn fail(&mut self, t: f64, s: String) {
        self.note(t, format!("failed: {s}"));
        self.phase = TripPhase::Failed;
        self.queue.clear();
        self.active = None;
    }
}

/// The trip's bodies: Earth's, the Sun's and Mars's places in the list.
#[derive(Resource, Clone)]
pub struct TripPlanets {
    pub list: Vec<CelestialBody>,
    pub earth: usize,
    pub sun: usize,
    pub mars: usize,
    pub jupiter: Option<usize>,
}

impl TripPlanets {
    pub fn from_world(world: &mut World) -> Option<Self> {
        let mut q = world.query::<&CelestialBody>();
        let list: Vec<CelestialBody> = q.iter(world).cloned().collect();
        let earth = list.iter().position(|b| b.name == "Earth")?;
        let mars = list.iter().position(|b| b.name == "Mars")?;
        let sun = list.iter().position(|b| b.parent.is_none())?;
        let jupiter = list.iter().position(|b| b.name == "Jupiter");
        Some(Self {
            list,
            earth,
            sun,
            mars,
            jupiter,
        })
    }
}

pub(crate) fn insert_planets(world: &mut World) {
    if world.get_resource::<TripPlanets>().is_none()
        && let Some(p) = TripPlanets::from_world(world)
    {
        world.insert_resource(p);
    }
    crate::mission::insert_trip_bodies(world);
}

/// Put on a launcher on the pad with its ascent guidance: in orbit, [`MarsTrip`] takes over.
#[derive(Component, Debug, Clone, Copy)]
pub struct MarsAfterOrbit {
    pub launch_t: f64,
}

fn after_orbit(mut commands: Commands, q: Query<(Entity, &AscentGuidance, &MarsAfterOrbit)>) {
    for (e, g, a) in &q {
        if g.phase == engine_vehicles::rocket::AscentPhase::Orbit {
            commands
                .entity(e)
                .remove::<MarsAfterOrbit>()
                .insert(MarsTrip::new(a.launch_t));
        }
    }
}

/// The trip's systems: planning and burns in the fixed step, the warp each frame, and the
/// ship's state read once the space module has placed the bodies.
pub struct MarsTripPlugin;

impl Plugin for MarsTripPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            fly_trip
                .in_set(engine_vehicles::VehicleSet::Controls)
                .after(engine_vehicles::rocket::guidance::ascent_system)
                .before(crate::entry::entry_system),
        )
        .add_systems(Update, (warp_trip, after_orbit, insert_planets))
        .add_systems(PostUpdate, observe_trip.after(engine_space::SpacePlaced));
    }
}

fn observe_trip(
    clock: Res<SpaceClock>,
    space: Option<Res<SpaceState>>,
    planets: Option<Res<TripPlanets>>,
    gravity: Res<Gravity>,
    mut q: Query<(&mut MarsTrip, &Transform, &Velocity)>,
) {
    let (Some(space), Some(planets)) = (space, planets) else {
        return;
    };
    let (Some(anchor), Some(earth), Some(mars)) = (
        space.anchor.map(|i| &space.bodies[i]),
        space.body("Earth"),
        space.body("Mars"),
    ) else {
        return;
    };
    let Some(sun) = space.bodies.iter().find(|b| b.parent.is_none()) else {
        return;
    };
    for (mut m, tf, vel) in &mut q {
        let p = tf.translation;
        let r = space.to_inertial(p);
        let v = space.world_from_inertial.0.inverse() * gravity.inertial_velocity(p, vel.linear)
            + anchor.inertial_velocity;
        let seen = Seen {
            t: clock.seconds,
            earth: (r - earth.inertial_position, v - earth.inertial_velocity),
            sun: (r - sun.inertial_position, v - sun.inertial_velocity),
            mars: (r - mars.inertial_position, v - mars.inertial_velocity),
            of: seen_of(&space, &planets, r, v),
        };
        if let Some(last) = m.last_sun {
            m.travelled_m += (seen.sun.0 - last).length();
        }
        m.last_sun = Some(seen.sun.0);
        let gap = if m.phase == TripPhase::Cruise {
            6.0 * 3_600.0
        } else {
            600.0
        };
        if m.track.last().is_none_or(|l| seen.t - l.0 >= gap) {
            m.track.push((
                seen.t,
                seen.sun.0,
                earth.inertial_position - sun.inertial_position,
                mars.inertial_position - sun.inertial_position,
            ));
        }
        m.seen = Some(seen);
        m.mapped_at = clock.seconds;
    }
}

/// Drives the time warp toward the next real-time event.
pub fn warp_trip(time: Res<Time>, mut clock: ResMut<SpaceClock>, q: Query<&MarsTrip>) {
    let Some(m) = q.iter().find(|m| {
        !matches!(
            m.phase,
            TripPhase::Landing | TripPhase::Landed | TripPhase::Failed
        )
    }) else {
        return;
    };
    let dt = time.delta_secs_f64().max(1e-3);
    let left = m.next_at - crate::mission::LEAD_S - clock.seconds;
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

/// The ship (inertial `r`, `v`) against every body of `p`'s list.
pub(crate) fn seen_of(
    space: &SpaceState,
    p: &TripPlanets,
    r: DVec3,
    v: DVec3,
) -> Vec<(DVec3, DVec3)> {
    p.list
        .iter()
        .map(|b| {
            space.body(&b.name).map_or((DVec3::ZERO, DVec3::ZERO), |s| {
                (r - s.inertial_position, v - s.inertial_velocity)
            })
        })
        .collect()
}

/// The state against body `i` of the list.
pub(crate) fn against(seen: &Seen, p: &TripPlanets, i: usize) -> (DVec3, DVec3) {
    if i == p.earth {
        seen.earth
    } else if i == p.mars {
        seen.mars
    } else if i == p.sun {
        seen.sun
    } else {
        seen.of.get(i).copied().unwrap_or(seen.sun)
    }
}

/// Which body's sphere of influence holds the ship: the smallest that does.
pub(crate) fn holding(seen: &Seen, p: &TripPlanets, t: f64) -> usize {
    let s = bodies_at(&p.list, t);
    let mut best = (p.sun, f64::INFINITY);
    for (i, b) in s.iter().enumerate() {
        if i == p.sun {
            continue;
        }
        let d = against(seen, p, i).0.length();
        if d < b.soi_m && b.soi_m < best.1 {
            best = (i, b.soi_m);
        }
    }
    best.0
}

/// The coast from `t` (state `r`, `v` round `body`) predicted to `until`.
pub(crate) fn ahead(
    p: &TripPlanets,
    body: usize,
    r: DVec3,
    v: DVec3,
    t: f64,
    until: f64,
) -> Vec<Leg> {
    engine_space::predict(
        &p.list,
        body,
        engine_space::Conic::new(r, v, p.list[body].mu, t),
        until,
        4,
    )
}

/// What a burn needs from the world to steer.
pub(crate) struct BurnCtx<'a> {
    pub space: &'a SpaceState,
    pub tb: &'a TripBodies,
    pub gravity: &'a Gravity,
    pub mapped_at: f64,
}

impl Flying {
    pub(crate) fn new(spec: &BurnSpec, t: f64) -> Self {
        Flying {
            record: BurnRecord {
                name: spec.name,
                planned_dv: spec.planned_dv,
                ignite: t,
                ..Default::default()
            },
            spec: spec.clone(),
            start: None,
            last_dir: DVec3::ZERO,
            cut: false,
            cut_at: 0.0,
            should_s: None,
        }
    }
}

/// The way a burn's aim points now, against its body (state `r`, `v`), and the speed still
/// to gain along it (infinite for a burn cut by its orbit).
fn burn_direction(a: &mut Flying, r: DVec3, v: DVec3, mu: f64, t: f64) -> (DVec3, f64) {
    match a.spec.aim {
        Aim::Lambert {
            point,
            arrive,
            normal,
            ..
        } => match engine_space::maneuver::lambert(mu, r, point, arrive - t, normal) {
            Some((v1, _)) => {
                let g = v1 - v;
                (g.normalize_or(a.last_dir), g.length())
            }
            None => (a.last_dir, 0.0),
        },
        Aim::Along { sign, .. } => (v.normalize() * sign, f64::INFINITY),
        Aim::Hold { dv, .. } => (
            dv.normalize_or(a.last_dir),
            (a.spec.planned_dv - a.record.flown_dv).max(0.0),
        ),
        Aim::Gain { dv, .. } if a.spec.cutoff == Cutoff::Flown => (
            dv.normalize_or(a.last_dir),
            (a.spec.planned_dv - a.record.flown_dv).max(0.0),
        ),
        Aim::Gain { dv, .. } => {
            let (r0, v0, t0) = *a.start.get_or_insert((r, v, t));
            let coast = engine_space::Conic::new(r0, v0, mu, t0).state_at(t).1;
            let g = coast + dv - v;
            if g.dot(dv) <= 0.0 {
                (a.last_dir, 0.0)
            } else {
                (g.normalize_or(a.last_dir), g.length())
            }
        }
    }
}

/// One step of a burn in progress (`body` = (state against the burn's body, its mu and
/// radius), `clock` = (time, step)): steers, throttles, cuts it when done, and gives its
/// record once the engine has spooled down. Notes go to `notes`.
pub(crate) fn step_burn(
    a: &mut Flying,
    (r, v, mu, radius): (DVec3, DVec3, f64, f64),
    (t, dt): (f64, f64),
    rocket: &mut Rocket,
    controls: &mut VehicleControls,
    cx: &BurnCtx,
    notes: &mut Vec<(f64, String)>,
) -> Option<BurnRecord> {
    let body = a.spec.aim.body();
    let mass = rocket.telemetry.mass_kg.max(1.0) as f64;
    let pushing = rocket.telemetry.thrust_n + rocket.telemetry.rcs_push_n;
    a.record.flown_dv += pushing as f64 / mass * dt;
    let rcs = a.spec.rcs;
    let push_max = rocket.rcs_push().0 as f64;
    let full = crate::mission::engines(rocket).0 / mass;
    let spool = 0.5 * crate::mission::spool_of(rocket) * full;
    let (dir, left) = burn_direction(a, r, v, mu, t);
    let hold_below = if rcs { 0.0 } else { 20.0 };
    let dir = if left < hold_below && a.last_dir != DVec3::ZERO {
        a.last_dir
    } else {
        dir
    };
    a.last_dir = dir;
    a.record.left_ms = left;
    let o = engine_space::Conic::new(r, v, mu, t);
    a.record.low_m = o.periapsis() - radius;
    a.record.high_m = o.apoapsis() - radius;
    let done = match a.spec.cutoff {
        Cutoff::Gained if rcs => left <= 0.0005,
        Cutoff::Gained => left <= spool,
        Cutoff::ApoapsisBelow(ra) => o.energy() < 0.0 && o.apoapsis() <= ra,
        Cutoff::PeriapsisAbove(rp) => o.periapsis() >= rp,
        Cutoff::EnergyAbove(en) => o.energy() >= en,
        Cutoff::Flown => left <= spool,
    };
    let lit_for = t - a.record.ignite;
    let should = *a.should_s.get_or_insert_with(|| {
        if rcs {
            a.spec.planned_dv * mass / push_max.max(1e-3)
        } else {
            crate::mission::burn_time(rocket, a.spec.planned_dv)
        }
    });
    let starved = if rcs {
        push_max <= 0.0 || rocket.rcs_propellant_kg() <= 0.0
    } else {
        lit_for > crate::mission::spool_of(rocket) + 5.0 && full <= 0.0
    };
    let overlong = lit_for > 2.0 * should.max(10.0) + 60.0;
    if !a.cut && (starved || overlong) {
        notes.push((
            t,
            format!(
                "{} cut short after {lit_for:.0} s: {}",
                a.spec.name,
                if starved { "no thrust" } else { "too long" }
            ),
        ));
    }
    if !a.cut && (done || starved || overlong) {
        a.cut = true;
        a.cut_at = t;
        a.record.cutoff = t;
    }
    crate::mission::point(
        rocket,
        cx.space,
        cx.tb,
        dir,
        r,
        body,
        t,
        cx.mapped_at,
        cx.gravity,
    );
    controls.throttle = if a.cut || rcs { 0.0 } else { 1.0 };
    rocket.translate = if rcs && !a.cut && push_max > 0.0 {
        (left * mass / (push_max * dt.max(1e-3))).min(1.0) as f32
    } else {
        0.0
    };
    if a.cut && t - a.cut_at > crate::mission::spool_of(rocket) + 1.0 {
        notes.push((
            t,
            format!(
                "{} done: {:.3} m/s flown ({:.3} planned) over {:.0} s, {:.3} m/s left",
                a.spec.name,
                a.record.flown_dv,
                a.record.planned_dv,
                a.record.cutoff - a.record.ignite,
                a.record.left_ms
            ),
        ));
        rocket.steer = Steer::Free;
        rocket.sas = false;
        return Some(a.record.clone());
    }
    None
}

/// How the turn to a burn stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Turn {
    /// Turning, ignition not come yet.
    Turning,
    /// Ignition come and the nose on its way: light it.
    Ready,
    /// Ignition come but the nose still this many degrees off: wait.
    Held(f64),
    /// Ten minutes past ignition and still this far off.
    Lost(f64),
}

/// Turns the ship toward `spec`'s burn (`body` = state against its body and its mu);
/// `rotation` is the ship's attitude in the world.
pub(crate) fn turn_for(
    spec: &BurnSpec,
    (r, v, mu): (DVec3, DVec3, f64),
    t: f64,
    rotation: Quat,
    rocket: &mut Rocket,
    cx: &BurnCtx,
) -> Turn {
    let dir = match spec.aim {
        Aim::Lambert {
            point,
            arrive,
            normal,
            ..
        } => engine_space::maneuver::lambert(mu, r, point, arrive - t, normal)
            .map_or(v.normalize(), |(v1, _)| (v1 - v).normalize()),
        Aim::Along { sign, .. } => v.normalize() * sign,
        Aim::Gain { dv, .. } | Aim::Hold { dv, .. } => dv.normalize(),
    };
    let want = crate::mission::point(
        rocket,
        cx.space,
        cx.tb,
        dir,
        r,
        spec.aim.body(),
        t,
        cx.mapped_at,
        cx.gravity,
    );
    if t < spec.ignite {
        return Turn::Turning;
    }
    let off = (rotation * Vec3::Y)
        .as_dvec3()
        .angle_between(want)
        .to_degrees();
    if off <= 5.0 {
        Turn::Ready
    } else if t < spec.ignite + 600.0 {
        Turn::Held(off)
    } else {
        Turn::Lost(off)
    }
}

type TripShip<'a> = (
    Entity,
    &'a mut MarsTrip,
    &'a mut Rocket,
    &'a mut VehicleControls,
    &'a VehicleForces,
    Has<AscentGuidance>,
    Option<&'a crate::mars::MarsLanding>,
);

#[allow(clippy::too_many_arguments)]
fn fly_trip(
    mut commands: Commands,
    space: Option<Res<SpaceState>>,
    gravity: Res<Gravity>,
    planets: Option<Res<TripPlanets>>,
    bodies: Option<Res<TripBodies>>,
    atmospheres: Option<Res<engine::world::Atmospheres>>,
    weather: Option<Res<engine::world::WeatherState>>,
    mut q: Query<TripShip>,
) {
    let (Some(space), Some(p), Some(tb)) = (space, planets, bodies) else {
        return;
    };
    for (e, mut m, mut rocket, mut controls, forces, guided, landing) in &mut q {
        let m = &mut *m;
        match m.phase {
            TripPhase::Landed | TripPhase::Failed => continue,
            TripPhase::Landing => {
                if let Some(l) = landing
                    && l.phase == crate::mars::MarsPhase::Down
                    && l.landed_s > 0.0
                {
                    let t = m.seen.as_ref().map_or(0.0, |s| s.t);
                    m.note(
                        t,
                        format!(
                            "Curiosity is down in Gale crater, {:.2} km from the target, \
                             {:.1} days after liftoff",
                            l.miss_m / 1e3,
                            (t - m.launch_t) / 86_400.0
                        ),
                    );
                    m.phase = TripPhase::Landed;
                }
                continue;
            }
            _ => {}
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

        // A burn in progress.
        if let Some(mut a) = m.active.take() {
            let body = a.spec.aim.body();
            let (r, v) = against(&seen, &p, body);
            let cx = BurnCtx {
                space: &space,
                tb: &tb,
                gravity: &gravity,
                mapped_at: m.mapped_at,
            };
            let mu = p.list[body].mu;
            let radius = p.list[body].radius_m;
            let done = {
                let mut notes = Vec::new();
                let out = step_burn(
                    &mut a,
                    (r, v, mu, radius),
                    (t, dt),
                    &mut rocket,
                    &mut controls,
                    &cx,
                    &mut notes,
                );
                for (tt, s) in notes {
                    m.note(tt, s);
                }
                out
            };
            if let Some(record) = done {
                let name = record.name;
                if let Some(c) = m.corrections.iter_mut().rev().find(|c| c.name == name) {
                    c.flown_ms = record.flown_dv;
                }
                m.burns.push(record);
                if name == "TMI" {
                    after_injection(m, t);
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
            if !matches!(task, TripTask::Burn(_)) {
                continue;
            }
        }
        // From the cruise stage's going on, the heat shield into the coming air.
        let entry_attitude =
            matches!(m.phase, TripPhase::Approach) && !matches!(task, TripTask::Burn(_));
        let turning = matches!(&task, TripTask::Burn(s) if t >= s.ignite - crate::mission::TURN_S);
        if entry_attitude {
            let (r, v) = seen.mars;
            crate::mission::point(
                &mut rocket,
                &space,
                &tb,
                -v.normalize(),
                r,
                p.mars,
                t,
                m.mapped_at,
                &gravity,
            );
        } else if !turning && !matches!(rocket.steer, Steer::Free) {
            rocket.steer = Steer::Free;
            rocket.sas = false;
        }
        if let TripTask::Burn(spec) = &task {
            m.next_at = m
                .next_at
                .min(spec.ignite - (crate::mission::TURN_S - crate::mission::LEAD_S));
            if turning {
                let body = spec.aim.body();
                let (r, v) = against(&seen, &p, body);
                let cx = BurnCtx {
                    space: &space,
                    tb: &tb,
                    gravity: &gravity,
                    mapped_at: m.mapped_at,
                };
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
                        "{} {}; {:.1} kg of hydrazine for the thrusters",
                        spec.name,
                        if spec.rcs {
                            "on the thrusters"
                        } else {
                            "ignition"
                        },
                        rocket.rcs_propellant_kg()
                    ),
                );
                if spec.name == "TMI" {
                    m.phase = TripPhase::Injection;
                }
                m.active = Some(Flying::new(spec, t));
            }
            continue;
        }
        if t < task.at() {
            continue;
        }
        m.queue.pop_front();
        match task {
            TripTask::Separate { .. } => {
                // The spacecraft takes its own axes as it is let go (not at the clamps,
                // solids or fairing: the launcher flies on its own axes until here).
                rocket.own_axes_on_release = true;
                rocket.stage_requests += 1;
                m.marks.push(("separation", t));
                m.phase = TripPhase::Cruise;
                m.note(
                    t,
                    format!(
                        "spacecraft separation, {:.0} m/s from Earth's centre, {:.0} km up",
                        seen.earth.1.length(),
                        (seen.earth.0.length() - p.list[p.earth].radius_m) / 1e3
                    ),
                );
            }
            TripTask::CruiseStage { .. } => {
                rocket.stage_requests += 1;
                m.marks.push(("cruise stage away", t));
                arm_entry(&mut rocket);
                m.phase = TripPhase::Approach;
                m.note(
                    t,
                    format!(
                        "cruise stage away, {:.0} km from Mars at {:.0} m/s; entry thrusters armed",
                        seen.mars.0.length() / 1e3,
                        seen.mars.1.length()
                    ),
                );
            }
            TripTask::Balance { .. } => {
                rocket.stage_requests += 1;
                m.marks.push(("cruise balance masses away", t));
                m.note(
                    t,
                    "cruise balance masses away: the capsule trims off its axis".into(),
                );
            }
            TripTask::Interface { .. } => {
                let (r, v) = seen.mars;
                if r.length() > crate::mars::msl::EI_RADIUS_M {
                    m.queue.push_front(task.clone());
                    m.next_at = t;
                    continue;
                }
                let st = bodies_at(&p.list, t);
                let turn = st[p.mars].orientation;
                let rf = turn.inverse() * r;
                let vf = turn.inverse() * (v - st[p.mars].spin.cross(r));
                let up = rf.normalize();
                let east = DVec3::Y.cross(up).normalize();
                let north = up.cross(east);
                let level = vf - up * vf.dot(up);
                let (lat, lon) = lat_lon(rf);
                let gamma_rel = (vf.dot(up) / vf.length()).asin().to_degrees();
                let interface = Interface {
                    t,
                    height_m: r.length() - p.list[p.mars].radius_m,
                    speed_rel: vf.length(),
                    gamma_rel_deg: gamma_rel,
                    gamma_deg: (r.dot(v) / (r.length() * v.length())).asin().to_degrees(),
                    lat_deg: lat,
                    lon_deg: lon,
                    heading_deg: level
                        .dot(east)
                        .atan2(level.dot(north))
                        .to_degrees()
                        .rem_euclid(360.0),
                };
                m.entry = Some(interface);
                m.marks.push(("entry interface", t));
                // The parachute's aim on the track it is on over the site.
                let site = crate::mars::msl::TARGET;
                let site_dir = engine_space::dir_from_lat_lon(site.0, site.1);
                let n = rf.cross(vf).normalize();
                let along = n.cross(site_dir).normalize();
                let aim = lat_lon(crate::mars::chute_aim(
                    site_dir,
                    along,
                    p.list[p.mars].radius_m,
                ));
                let end_mach = match (atmospheres.as_deref(), weather.as_deref()) {
                    (Some(a), w) => {
                        crate::mars::entry_model(&space, a, &w.cloned().unwrap_or_default())
                            .map_or(1.4, |m| m.end_mach)
                    }
                    _ => 1.4,
                };
                commands
                    .entity(e)
                    .insert(crate::mars::landing_guidance(aim, end_mach));
                m.phase = TripPhase::Landing;
                m.note(
                    t,
                    format!(
                        "entry interface: {:.1} km up at {:.0} m/s, {gamma_rel:.2}° ({:.2}° inertial; \
                         MSL {:.2}°), heading {:.0}°; {:.0} million km flown",
                        interface.height_m / 1e3,
                        interface.speed_rel,
                        interface.gamma_deg,
                        flight::EI_GAMMA_DEG + flight::EI_GAMMA_DELIVERED_ERR_DEG,
                        interface.heading_deg,
                        m.travelled_m / 1e9
                    ),
                );
            }
            TripTask::Correct { name, msl_ms, .. } => {
                let Some(target) = m.target else {
                    m.fail(t, "no arrival planned".into());
                    continue;
                };
                let ignite = t + crate::mission::LEAD_S + crate::mission::TURN_S;
                let body = holding(&seen, &p, t);
                let (r, v) = against(&seen, &p, body);
                let legs = ahead(&p, body, r, v, t, ignite);
                let Some(l) = legs.last() else {
                    m.fail(t, format!("{name}: no coast"));
                    continue;
                };
                let (body, (r, v)) = (l.body, l.end_state());
                let coast = engine_space::Conic::new(r, v, p.list[body].mu, ignite);
                let until = target.t + 86_400.0;
                let before = ahead(&p, body, r, v, ignite, until);
                let miss_now = arrival_miss(&p.list, p.mars, &target, DVec3::ZERO, &before)
                    .unwrap_or_else(|| vec![f64::NAN; 3]);
                let mut rec = Correction {
                    name,
                    t,
                    miss_before: [miss_now[0], miss_now[1], miss_now[2]],
                    msl_ms,
                    ..Default::default()
                };
                // MSL waived its last ones: the delivery was good enough (an entry angle
                // within 0.05°, the interface within 10 km).
                let predicted = approach(&p.list, p.mars, &before);
                let entering = matches!(predicted, Some(Approach::Entry { .. }));
                // Hang the last events on the predicted entry, not the planned one: MSL
                // dropped its cruise stage 10 minutes before the interface it would really hit.
                if let Some(Approach::Entry { t: ei, .. }) = predicted {
                    m.retime_entry(ei);
                }
                let good = entering
                    && miss_now[0].abs() < 1_400.0
                    && miss_now[1].abs() < 10e3
                    && miss_now[2].abs() < 10e3;
                if good && msl_ms == 0.0 {
                    rec.waived = true;
                    m.note(
                        t,
                        format!(
                            "{name} waived: entry angle off by {:.3}°, interface {:.1} km along and \
                             {:.1} km across",
                            miss_now[0] / 28e3,
                            miss_now[1] / 1e3,
                            miss_now[2] / 1e3
                        ),
                    );
                    m.corrections.push(rec);
                    continue;
                }
                let fix = engine_space::trip::plan_correction(
                    &p.list,
                    body,
                    &coast,
                    until,
                    4,
                    DVec3::ZERO,
                    &|legs| arrival_miss(&p.list, p.mars, &target, DVec3::ZERO, legs),
                    &[150.0, 500.0, 500.0],
                );
                let Some(fix) = fix else {
                    m.note(t, format!("{name}: no correction found; flying on"));
                    rec.waived = true;
                    m.corrections.push(rec);
                    continue;
                };
                let dv = fix.dv.length();
                rec.planned_ms = dv;
                m.note(
                    t,
                    format!(
                        "{name}: {dv:.3} m/s (MSL's {msl_ms:.3}); miss before {:.1}, {:.1}, {:.1} km",
                        miss_now[0] / 1e3,
                        miss_now[1] / 1e3,
                        miss_now[2] / 1e3
                    ),
                );
                m.corrections.push(rec);
                if dv < 0.002 {
                    continue;
                }
                m.queue.push_front(TripTask::Burn(BurnSpec {
                    name,
                    ignite,
                    aim: Aim::Gain { body, dv: fix.dv },
                    cutoff: Cutoff::Gained,
                    planned_dv: dv,
                    rcs: true,
                }));
                sort(&mut m.queue);
            }
            TripTask::PlanInjection => {
                match plan_trip(m, &p, &rocket, &space, t, seen, &atmospheres, &weather) {
                    Ok(spec) => {
                        m.queue.push_front(TripTask::Burn(spec));
                        sort(&mut m.queue);
                    }
                    Err(why) => m.fail(t, why),
                }
            }
            TripTask::Burn(_) => {}
        }
    }
}

/// Plans the trans-Mars injection out of the parking orbit: the transfer on the planets'
/// own paths, the arrival over Gale it is aimed at, and the burn.
#[allow(clippy::too_many_arguments)]
fn plan_trip(
    m: &mut MarsTrip,
    p: &TripPlanets,
    rocket: &Rocket,
    space: &SpaceState,
    t: f64,
    seen: Seen,
    atmospheres: &Option<Res<engine::world::Atmospheres>>,
    weather: &Option<Res<engine::world::WeatherState>>,
) -> Result<BurnSpec, String> {
    let (r, v) = seen.earth;
    let park = engine_space::Conic::new(r, v, p.list[p.earth].mu, t);
    let (y, mo, d, h, mi, s) = flight::EI_UTC;
    let ei = clock_at(y, mo, d, h, mi, s);
    let depart = t + 1_200.0;
    let tr = transfer(&p.list, p.earth, p.mars, depart, ei).ok_or("no transfer to Mars")?;
    let atm = atmospheres.as_deref().ok_or("no air table")?;
    let model =
        crate::mars::entry_model(space, atm, &weather.as_deref().cloned().unwrap_or_default())
            .ok_or("no entry model")?;
    let site = crate::mars::msl::TARGET;
    // Aimed at the angle MSL came in at against the air (the landing is flown on that), set
    // by the angle against the stars that gives it on this approach.
    let mut gamma = flight::EI_GAMMA_DEG;
    let mut arrivals = Vec::new();
    for _ in 0..3 {
        arrivals = aim_arrivals(&p.list, p.mars, &model, tr.v_inf_in, ei, site, gamma);
        let Some(a) = arrivals.first() else {
            break;
        };
        gamma += crate::mars::msl::EI_FPA_DEG - a.gamma_rel_deg;
    }
    let target = *arrivals.first().ok_or("no arrival over Gale")?;
    // The transfer again to the arrival's own time.
    let tr = transfer(&p.list, p.earth, p.mars, depart, target.t).ok_or("no transfer to Mars")?;
    let (t_axis, _) = b_axes(
        target.v_inf,
        bodies_at(&p.list, target.t)[p.mars].orientation * DVec3::Y,
    );
    m.bias = t_axis * INJECTION_BIAS_M;
    m.note(
        t,
        format!(
            "transfer: C3 {:.2} km²/s², arriving at {:.2} km/s; entry {:+.2} h from MSL's at {:.2}°, \
             {:.2}°, heading {:.0}°, {:.0} m/s; Gale at {:.1} h local time ({} solutions)",
            tr.c3(),
            tr.v_inf_in.length() / 1e3,
            (target.t - ei) / 3_600.0,
            target.lat_deg,
            target.lon_deg,
            target.heading_deg,
            target.speed_rel,
            target.site_hour,
            arrivals.len()
        ),
    );
    let burn = plan_injection(
        &p.list,
        p.earth,
        p.mars,
        &park,
        t + crate::mission::TURN_S,
        tr.v_inf_out,
        &target,
        m.bias,
    )
    .ok_or("no injection found")?;
    let dv = burn.dv.length();
    let secs = crate::mission::burn_time(rocket, dv);
    // Steer at where the planned hyperbola is two days out, 600 000 km away and near its
    // asymptote: a seven-minute burn steered at a point 120° round (an hour out) met the
    // point but not the way on past it, and TCM-1 came to 28 m/s (MSL's 5.5).
    let (r1, v0) = park.state_at(burn.at);
    let v1 = v0 + burn.dv;
    let after = engine_space::Conic::new(r1, v1, p.list[p.earth].mu, burn.at);
    let arrive = burn.at + TMI_AIM_S;
    let point = after.state_at(arrive).0;
    m.transfer = Some(tr);
    m.target = Some(target);
    m.note(
        t,
        format!(
            "TMI planned: {dv:.0} m/s in {:.0} min ({secs:.0} s burn)",
            (burn.at - t) / 60.0
        ),
    );
    Ok(BurnSpec {
        name: "TMI",
        ignite: burn.at - 0.5 * secs,
        aim: Aim::Lambert {
            body: p.earth,
            point,
            arrive,
            normal: r1.cross(v1),
        },
        cutoff: Cutoff::Gained,
        planned_dv: dv,
        rcs: false,
    })
}

/// How far along the planned hyperbola the injection steers at, s.
pub(crate) const TMI_AIM_S: f64 = 2.0 * 86_400.0;

/// What follows the injection: the separation, the corrections, the last hours.
fn after_injection(m: &mut MarsTrip, t: f64) {
    m.phase = TripPhase::Cruise;
    m.queue.push_back(TripTask::Separate {
        at: t + (flight::SEPARATION_S - flight::MECO2_S),
    });
    for (name, (y, mo, d, h), msl_ms) in flight::TCMS {
        m.queue.push_back(TripTask::Correct {
            at: clock_at(y, mo, d, h, 0, 0.0),
            name,
            msl_ms,
        });
    }
    if let Some(a) = m.target {
        m.queue.push_back(TripTask::CruiseStage {
            at: a.t - flight::CRUISE_STAGE_BEFORE_S,
        });
        m.queue.push_back(TripTask::Balance {
            at: a.t - flight::BALANCE_BEFORE_S,
        });
        m.queue.push_back(TripTask::Interface { at: a.t - 30.0 });
    }
    sort(&mut m.queue);
}

/// Puts the entry thrusters back (the cruise had them off: [`msl_cruise_parts`]) and opens the
/// descent stage's propellant to them.
pub fn arm_entry(rocket: &mut Rocket) {
    let msl = crate::mars::msl_design();
    for p in msl.parts.iter().filter(|p| p.rcs.is_some()) {
        if let Some(s) = rocket.design.slot(p.part) {
            rocket.design.parts[s].rcs = p.rcs.clone();
        }
    }
    rocket.rcs_sealed.clear();
}

fn sort(q: &mut VecDeque<TripTask>) {
    q.make_contiguous().sort_by(|a, b| {
        a.at()
            .partial_cmp(&b.at())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

/// Readies the launcher for the trip: the descent stage's propellant stays sealed from the
/// thrusters (the spacecraft takes its own axes at separation, [`TripTask`]).
pub fn ready_launcher(rocket: &mut Rocket) {
    rocket.rcs_sealed = vec![crate::mars::part::TANKS];
}

/// The Atlas V's climb into MSL's parking orbit (165 × 324 km) at launch azimuth
/// `azimuth_deg`: the gravity turn on the solids, the booster steered closed-loop from their
/// jettison, the Centaur's first burn into the orbit.
pub fn atlas_ascent(azimuth_deg: f32) -> AscentGuidance {
    atlas_ascent_into(azimuth_deg, flight::PARK_LOW_M, flight::PARK_HIGH_M)
}

/// An Atlas V's climb into a `low_m` × `high_m` parking orbit at launch azimuth
/// `azimuth_deg`.
pub fn atlas_ascent_into(azimuth_deg: f32, low_m: f64, high_m: f64) -> AscentGuidance {
    AscentGuidance {
        periapsis_m: low_m,
        apoapsis_m: high_m,
        max_accel_g: 5.0,
        handover_gamma_deg: flight::HANDOVER_GAMMA_DEG,
        guided_from_press: Some(flight::GUIDED_FROM_PRESS),
        ..AscentGuidance::circular(low_m, azimuth_deg)
    }
}

/// MSL's launch: liftoff (space clock, 26 November 2011 15:02 UTC) and the azimuth from the
/// range's pad that lays the parking orbit's plane through the way out to Mars.
pub fn msl_launch(p: &TripPlanets) -> Option<(f64, f32)> {
    let (y, mo, d, h, mi) = flight::LAUNCH_UTC;
    let launch = clock_at(y, mo, d, h, mi, 0.0);
    let (y, mo, d, h, mi, s) = flight::EI_UTC;
    let ei = clock_at(y, mo, d, h, mi, s);
    let tr = transfer(&p.list, p.earth, p.mars, launch + flight::MES2_S, ei)?;
    let azimuth = launch_azimuth(
        &p.list,
        p.earth,
        crate::PAD_LAT_DEG,
        crate::PAD_LON_DEG,
        launch,
        tr.v_inf_out,
    )?;
    Some((launch, azimuth as f32))
}
