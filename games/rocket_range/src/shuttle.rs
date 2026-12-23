//! Space Shuttle Discovery's last flight, STS-133 (24 February to 9 March 2011): the launch
//! from pad 39A on two solid boosters and three main engines fed from the external tank, the
//! climb heads down and the roll heads up, main engine cut-off and the tank's separation,
//! OMS-2; and on landing day the deorbit burn over the Indian Ocean, the entry from the South
//! Pacific across Central America and the Gulf, the 250° left overhead turn round the heading
//! alignment cone onto runway 15 at the Kennedy Space Center's Shuttle Landing Facility, and
//! the rollout under the drag chute to wheel stop.
//!
//! The twelve days at the station between are skipped: the landing day picks Discovery up on
//! its last orbit, five minutes before the deorbit burn's real time, on the orbit that brings
//! an entry like its own to the runway (planned by [`plan_last_orbit`], which flies the burn,
//! the coast and the entry ahead on a model of the orbiter and turns the plane and the place
//! on it until the entry ends where it should).

use engine::prelude::*;
use engine::world::SimulationFocus;
use engine::world::physics::{RigidBody, Velocity};
use engine::world::{Gravity, VehicleControls};
use engine_space::{Conic, SpaceClock, SpaceState, dir_from_lat_lon, home_rotation};
use engine_vehicles::VehicleForces;
use engine_vehicles::rocket::{
    AscentGuidance, AscentPhase, DecouplerSpec, EngineSpec, GearSpec, GlideGuidance, GlidePhase,
    PartKind, PartSpec, Propellant, RcsSpec, Rocket, RocketDesign, StageEvent, Steer, TankSpec,
    WingSpec,
};

use crate::mars_trip::clock_at;

// ---------------------------------------------------------------- the numbers

/// The stack's part numbers.
pub mod part {
    pub const ORBITER: u32 = 80;
    pub const SSME: [u32; 3] = [81, 82, 83];
    pub const OMS: [u32; 2] = [84, 85];
    pub const ET_ATTACH: u32 = 86;
    pub const ET: u32 = 87;
    pub const SRB_SEP: [u32; 2] = [88, 89];
    pub const SRB: [u32; 2] = [90, 91];
    pub const CLAMPS: u32 = 92;
}

/// What the Space Transportation System was (NASA's Shuttle reference and press kits).
pub mod sts {
    /// Each solid rocket booster: 45.46 m long, 3.71 m across, 502 t of PBAN propellant
    /// burning about 123 s (Isp 242 s at sea level, 268 s in vacuum), 88 t empty with its
    /// recovery parachutes.
    pub const SRB_PROPELLANT_KG: f32 = 502_000.0;
    pub const SRB_DRY_KG: f32 = 88_000.0;
    pub const SRB_BURN_S: f32 = 123.0;
    pub const SRB_ISP_SL_S: f32 = 242.0;
    pub const SRB_ISP_VAC_S: f32 = 268.0;
    pub const SRB_LENGTH_M: f32 = 45.46;
    pub const SRB_RADIUS_M: f32 = 1.855;
    /// The super-lightweight external tank: 46.9 m long, 8.4 m across, 26.5 t empty, 629 t
    /// of liquid oxygen over 106 t of liquid hydrogen.
    pub const ET_PROPELLANT_KG: f32 = 735_600.0;
    pub const ET_DRY_KG: f32 = 26_500.0;
    pub const ET_LENGTH_M: f32 = 46.9;
    pub const ET_RADIUS_M: f32 = 4.2;
    /// The RS-25D main engine at 104.5 %: 2 279 kN in vacuum, 1 859 kN at sea level, Isp
    /// 452 s / 366 s, throttling down to 67 %; 3.18 t each.
    pub const SSME_VAC_N: f32 = 2_279_000.0;
    pub const SSME_SL_N: f32 = 1_859_000.0;
    pub const SSME_ISP_VAC_S: f32 = 452.3;
    pub const SSME_ISP_SL_S: f32 = 366.0;
    pub const SSME_KG: f32 = 3_177.0;
    /// 67 % of rated thrust, as a share of 104.5 %.
    pub const SSME_MIN: f32 = 0.67 / 1.045;
    /// Each orbital maneuvering system engine (AJ10-190): 26.7 kN, Isp 316 s; 10.8 t of
    /// propellant in the two pods.
    pub const OMS_N: f32 = 26_700.0;
    pub const OMS_ISP_S: f32 = 316.0;
    pub const OMS_PROPELLANT_KG: f32 = 10_800.0;
    /// The orbiter: 37.24 m long, 23.79 m span; Discovery with STS-133's cargo (the Leonardo
    /// module and an express logistics carrier) and her crew; 38 primary reaction control
    /// thrusters of 3.87 kN.
    pub const ORBITER_LENGTH_M: f32 = 37.24;
    pub const ORBITER_DRY_KG: f32 = 95_000.0;
    pub const RCS_N: f32 = 3_870.0;
    pub const RCS_KG: f32 = 3_400.0;
    /// On landing day: Discovery came down at 92 867 kg (STS-133 report). Empty of cargo,
    /// she carried the rest of her OMS and RCS propellant into the deorbit burn.
    pub const LANDING_DAY_DRY_KG: f32 = 88_900.0;
    pub const LANDING_DAY_OMS_KG: f32 = 4_800.0;
    pub const LANDING_DAY_RCS_KG: f32 = 1_600.0;
}

/// STS-133 as flown (UTC) and its ascent's timeline.
pub mod sts133 {
    /// Liftoff from pad 39A, 24 February 2011 at 21:53:24 UTC (4:53:24 pm EST).
    pub const LAUNCH_UTC: (i64, i64, i64, i64, i64, f64) = (2011, 2, 24, 21, 53, 24.0);
    /// Landing day, 9 March 2011: the deorbit burn at 15:52:04 UTC, 2 min 27 s on both OMS
    /// engines (about 200 mph off); entry interface at 16:25 UTC over the South Pacific, 5 055
    /// miles from the Kennedy Space Center; main gear on runway 15 at 16:57:17 UTC, wheel stop
    /// 57 s later (collectSPACE flight day 14).
    pub const DEORBIT_UTC: (i64, i64, i64, i64, i64, f64) = (2011, 3, 9, 15, 52, 4.0);
    pub const DEORBIT_S: f64 = 147.0;
    pub const DEORBIT_MS: f64 = 89.0;
    pub const EI_UTC: (i64, i64, i64, i64, i64, f64) = (2011, 3, 9, 16, 25, 0.0);
    pub const EI_RANGE_M: f64 = 5_055.0 * 1_609.344;
    pub const MAIN_GEAR_UTC: (i64, i64, i64, i64, i64, f64) = (2011, 3, 9, 16, 57, 17.0);
    pub const WHEEL_STOP_UTC: (i64, i64, i64, i64, i64, f64) = (2011, 3, 9, 16, 58, 14.0);
    /// The orbit at the station: 51.6°, about 208 × 232 km.
    pub const INCLINATION_DEG: f64 = 51.6;
    pub const ORBIT_LOW_M: f64 = 208_000.0;
    pub const ORBIT_HIGH_M: f64 = 232_000.0;
    /// Launch azimuth for the station's plane from 39A, degrees.
    pub const AZIMUTH_DEG: f32 = 44.0;
    /// The ascent (the flight data file's timeline for STS-119, the same profile), seconds
    /// after liftoff: roll program, throttle down to 72 % and back up to 104.5 %, max-Q at
    /// 722 psf, booster separation, negative return, roll heads up, press to MECO, MECO
    /// commanded and zero thrust at 344 652 ft and 25 818 ft/s.
    pub const ROLL_S: f64 = 10.0;
    pub const THROTTLE_DOWN_S: f64 = 36.0;
    pub const THROTTLE_UP_S: f64 = 48.0;
    pub const MAX_Q_S: f64 = 59.0;
    pub const MAX_Q_PA: f64 = 722.0 * 47.880_26;
    pub const SRB_SEP_S: f64 = 124.0;
    pub const NEGATIVE_RETURN_S: f64 = 234.0;
    pub const HEADS_UP_S: f64 = 347.0;
    pub const PRESS_TO_MECO_S: f64 = 374.0;
    pub const MECO_S: f64 = 503.0;
    pub const ZERO_THRUST_S: f64 = 514.0;
    pub const MECO_ALT_M: f64 = 344_652.0 * 0.3048;
    pub const MECO_SPEED_MS: f64 = 25_818.0 * 0.3048;
    /// The tank leaves 18 s after MECO; the orbiter backs off on its −Z thrusters.
    pub const ET_SEP_AFTER_S: f64 = 18.0;
    /// Kennedy's Shuttle Landing Facility, runway 15 (FAA): the threshold, the far end (33),
    /// 150° true, 15 001 × 300 ft, 2.5 m over the sea.
    pub const RWY15: (f64, f64) = (28.632_753, -80.706_062);
    pub const RWY33: (f64, f64) = (28.597_026, -80.682_680);
    pub const RUNWAY_M: f64 = 2.5;
    pub const RUNWAY_LENGTH_M: f64 = 4_572.0;
    pub const RUNWAY_WIDTH_M: f64 = 91.4;
}

/// Space clock seconds of a (y, mo, d, h, mi, s) UTC time.
pub fn utc(t: (i64, i64, i64, i64, i64, f64)) -> f64 {
    clock_at(t.0, t.1, t.2, t.3, t.4, t.5)
}

pub fn launch_t() -> f64 {
    utc(sts133::LAUNCH_UTC)
}

/// Clock as UTC h:mm:ss.
pub fn utc_text(clock_s: f64) -> String {
    let day = 86_400.0;
    // The clock's zero is noon.
    // Rounded to the second first (59.6 s printed as "60").
    let s = ((clock_s + 43_200.0).rem_euclid(day)).round() as i64 % 86_400;
    format!("{:02}:{:02}:{:02} UTC", s / 3_600, (s / 60) % 60, s % 60)
}

/// Mission elapsed time as d/hh:mm:ss.
pub fn met_text(clock_s: f64) -> String {
    let s = (clock_s - launch_t()).max(0.0);
    let d = (s / 86_400.0).floor();
    let r = s - d * 86_400.0;
    let h = (r / 3_600.0).floor();
    let m = ((r - h * 3_600.0) / 60.0).floor();
    let sec = r - h * 3_600.0 - m * 60.0;
    format!("MET {d:.0}/{h:02.0}:{m:02.0}:{sec:02.0}")
}

// ---------------------------------------------------------------- the stack

/// Where the stack's pieces sit (design frame: +Y up the stack, the tank on the axis, the
/// orbiter on its +Z side with its belly to the tank, the boosters at ±X; the boosters' feet
/// on the launch platform at y = 0).
pub mod at {
    /// The orbiter's fuselage centreline off the tank's axis, and its middle's height.
    pub const ORBITER_Z: f32 = 8.0;
    pub const ORBITER_Y: f32 = 21.0;
    /// The tank's middle, and the boosters' centrelines off the axis.
    pub const ET_Y: f32 = 2.9 + 0.5 * super::sts::ET_LENGTH_M;
    pub const SRB_X: f32 = super::sts::ET_RADIUS_M + super::sts::SRB_RADIUS_M + 0.75;
}

fn add(
    parts: &mut Vec<PartSpec>,
    part: u32,
    name: &str,
    kind: PartKind,
    parent: Option<u32>,
    pos: [f32; 3],
    (radius, length, dry): (f32, f32, f32),
) -> usize {
    parts.push(PartSpec {
        part,
        name: name.into(),
        kind,
        parent,
        position: Vec3::from_array(pos),
        radius_m: radius,
        length_m: length,
        dry_mass_kg: dry,
        ..Default::default()
    });
    parts.len() - 1
}

/// The orbiter's wing, its control power and its gear (part frame: the fuselage's middle at
/// the origin, nose +Y, belly −Z).
pub fn orbiter_wing() -> WingSpec {
    let half = 0.5 * sts::ORBITER_LENGTH_M;
    // Main gear 26.1 m behind the nose, 6.9 m apart; the nose gear 5.0 m behind it. The
    // tyres' bottoms 4.3 m under the fuselage's middle with the struts out.
    let main_y = half - 26.1;
    let nose_y = half - 5.0;
    let gear = |name: &str, x: f32, y: f32, nose: bool| GearSpec {
        name: name.into(),
        at_m: Vec3::new(x, y, -4.3),
        travel_m: if nose { 0.45 } else { 0.5 },
        spring_n_m: if nose { 0.8e6 } else { 1.8e6 },
        damper_n_s_m: if nose { 1.2e5 } else { 3.0e5 },
        radius_m: if nose { 0.45 } else { 0.56 },
        nose,
    };
    WingSpec {
        gear: vec![
            gear("left main gear", -3.45, main_y, false),
            gear("right main gear", 3.45, main_y, false),
            gear("nose gear", 0.0, nose_y, true),
        ],
        ..WingSpec::default()
    }
}

/// The orbiter's own parts: the airframe (crew, cargo and wings in one), its three main
/// engines, its two OMS engines. `y0` is the fuselage's middle in the design frame and `z0`
/// its centreline; `dry` its mass without the engines' and the propellant.
fn orbiter_parts(parts: &mut Vec<PartSpec>, y0: f32, z0: f32, dry: f32, oms_kg: f32, rcs_kg: f32) {
    let half = 0.5 * sts::ORBITER_LENGTH_M;
    let i = add(
        parts,
        part::ORBITER,
        "Orbiter Discovery",
        PartKind::Command,
        None,
        [0.0, y0, z0],
        (2.7, sts::ORBITER_LENGTH_M, dry),
    );
    // The centre of mass 21.4 m behind the nose (about 57 %, a landing orbiter's).
    parts[i].mass_offset_m = Vec3::new(0.0, half - 21.4, 0.2);
    parts[i].top_radius_m = 1.6;
    parts[i].wing = Some(orbiter_wing());
    parts[i].tank = Some(TankSpec::full(Propellant::Hypergolic, oms_kg));
    parts[i].catalog = "sts:orbiter".into();
    parts[i].rcs = Some(RcsSpec {
        thrust_n: sts::RCS_N,
        nozzles: 38,
        isp_s: 280.0,
        propellant: Propellant::Monoprop,
    });
    // Monopropellant stands for the RCS's own hypergolics (a separate supply from the OMS's).
    parts[i].heat_shield = Some(engine_vehicles::rocket::HeatShieldSpec {
        max_temperature_k: 1_900.0,
        heat_capacity_j_k: 4.0e6,
        nose_radius_m: 1.0,
        emissivity: 0.85,
    });
    let _ = rcs_kg;
    // The RCS propellant as its own small tank part riding in the airframe.
    let r = add(
        parts,
        part::ORBITER + 20,
        "Reaction control propellant",
        PartKind::Tank,
        Some(part::ORBITER),
        [0.0, y0 + half - 3.0, z0 + 0.5],
        (0.6, 1.0, 50.0),
    );
    parts[r].tank = Some(TankSpec::full(Propellant::Monoprop, rcs_kg));
    parts[r].catalog = "sts:hidden".into();
    // The three main engines in their triangle at the tail, canted so that the thrust runs
    // near the stack's centre of mass (the gimbals take the rest).
    let tail = y0 - half;
    let cant = 13f32.to_radians();
    let axis = Vec3::new(0.0, cant.cos(), -cant.sin());
    for (k, (x, dz)) in [(0.0f32, 1.55f32), (-1.35, -0.95), (1.35, -0.95)]
        .into_iter()
        .enumerate()
    {
        let e = add(
            parts,
            part::SSME[k],
            "RS-25 main engine",
            PartKind::Engine,
            Some(part::ORBITER),
            [x, tail + 1.4, z0 + dz],
            (1.15, 4.3, sts::SSME_KG),
        );
        parts[e].engine = Some(EngineSpec {
            thrust_vac_n: sts::SSME_VAC_N,
            thrust_sl_n: sts::SSME_SL_N,
            isp_vac_s: sts::SSME_ISP_VAC_S,
            isp_sl_s: sts::SSME_ISP_SL_S,
            gimbal_deg: 10.5,
            throttle_min: sts::SSME_MIN,
            propellant: Propellant::Hydrolox,
            ignitions: 1,
            spool_s: 3.0,
            axis,
            nozzle_radius_m: 1.15,
            nozzles: Vec::new(),
        });
        parts[e].catalog = "sts:ssme".into();
        parts[e].stage = 0;
    }
    // The OMS engines in their pods either side of the tail fin, aimed through the orbiter's
    // own centre of mass.
    let com = Vec3::new(0.0, y0 + half - 21.4, z0 + 0.2);
    for (k, x) in [-2.2f32, 2.2].into_iter().enumerate() {
        let pos = Vec3::new(x, tail + 2.6, z0 + 2.0);
        let e = add(
            parts,
            part::OMS[k],
            "OMS engine",
            PartKind::Engine,
            Some(part::ORBITER),
            pos.to_array(),
            (0.4, 1.9, 118.0),
        );
        parts[e].engine = Some(EngineSpec {
            thrust_vac_n: sts::OMS_N,
            thrust_sl_n: 10_000.0,
            isp_vac_s: sts::OMS_ISP_S,
            isp_sl_s: 120.0,
            gimbal_deg: 6.0,
            throttle_min: 1.0,
            propellant: Propellant::Hypergolic,
            ignitions: 20,
            spool_s: 0.5,
            axis: (com - pos).normalize(),
            nozzle_radius_m: 0.6,
            nozzles: Vec::new(),
        });
        parts[e].catalog = "sts:oms".into();
        parts[e].stage = 4;
    }
}

/// The Shuttle on the launch platform at 39A.
///
/// Staging: main engine start; booster ignition and liftoff; booster separation; external
/// tank separation; the OMS engines armed.
pub fn shuttle_design() -> RocketDesign {
    use sts as s;
    let mut parts = Vec::new();
    orbiter_parts(
        &mut parts,
        at::ORBITER_Y,
        at::ORBITER_Z,
        s::ORBITER_DRY_KG - 3.0 * s::SSME_KG - 236.0 - 50.0,
        s::OMS_PROPELLANT_KG,
        s::RCS_KG,
    );
    // The tank hangs off the orbiter at its forward bipod and aft attach points; the main
    // engines draw on it through the umbilicals until it goes.
    let i = add(
        &mut parts,
        part::ET_ATTACH,
        "Tank attach and umbilicals",
        PartKind::RadialDecoupler,
        Some(part::ORBITER),
        [0.0, 8.5, s::ET_RADIUS_M + 0.6],
        (0.4, 1.2, 400.0),
    );
    parts[i].decoupler = Some(DecouplerSpec {
        impulse_ns: 60_000.0,
        cut_parent: true,
    });
    parts[i].umbilical = true;
    parts[i].stage = 3;
    parts[i].catalog = "sts:hidden".into();
    let i = add(
        &mut parts,
        part::ET,
        "External tank",
        PartKind::Tank,
        Some(part::ET_ATTACH),
        [0.0, at::ET_Y, 0.0],
        (s::ET_RADIUS_M, s::ET_LENGTH_M, s::ET_DRY_KG),
    );
    parts[i].top_radius_m = 0.4;
    parts[i].tank = Some(TankSpec::full(Propellant::Hydrolox, s::ET_PROPELLANT_KG));
    // Oxygen (six times the hydrogen's mass) sits in the forward tank: the full tank's
    // centre of mass is high.
    parts[i].mass_offset_m = Vec3::new(0.0, 6.0, 0.0);
    parts[i].catalog = "sts:et".into();
    let flow = s::SRB_PROPELLANT_KG / s::SRB_BURN_S;
    let vac = flow * s::SRB_ISP_VAC_S * 9.806_65;
    for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
        let d = add(
            &mut parts,
            part::SRB_SEP[k],
            "Booster attach",
            PartKind::RadialDecoupler,
            Some(part::ET),
            [side * (s::ET_RADIUS_M + 0.3), 30.0, 0.0],
            (0.3, 1.0, 300.0),
        );
        parts[d].decoupler = Some(DecouplerSpec {
            impulse_ns: 900_000.0,
            cut_parent: true,
        });
        parts[d].stage = 2;
        parts[d].catalog = "sts:hidden".into();
        let b = add(
            &mut parts,
            part::SRB[k],
            "Solid rocket booster",
            PartKind::Booster,
            Some(part::SRB_SEP[k]),
            [side * at::SRB_X, 0.5 * s::SRB_LENGTH_M, 0.0],
            (s::SRB_RADIUS_M, s::SRB_LENGTH_M, s::SRB_DRY_KG),
        );
        parts[b].top_radius_m = 0.35;
        parts[b].tank = Some(TankSpec::full(Propellant::Solid, s::SRB_PROPELLANT_KG));
        parts[b].engine = Some(EngineSpec {
            thrust_vac_n: vac,
            thrust_sl_n: vac * s::SRB_ISP_SL_S / s::SRB_ISP_VAC_S,
            isp_vac_s: s::SRB_ISP_VAC_S,
            isp_sl_s: s::SRB_ISP_SL_S,
            gimbal_deg: 8.0,
            throttle_min: 1.0,
            propellant: Propellant::Solid,
            ignitions: 1,
            spool_s: 0.3,
            axis: Vec3::Y,
            nozzle_radius_m: 1.9,
            nozzles: Vec::new(),
        });
        parts[b].stage = 1;
        parts[b].catalog = "sts:srb".into();
    }
    let i = add(
        &mut parts,
        part::CLAMPS,
        "Hold-down posts",
        PartKind::LaunchClamp,
        Some(part::ET),
        [0.0, 3.0, -3.0],
        (0.4, 3.0, 1.0),
    );
    parts[i].stage = 1;
    parts[i].catalog = "sts:hidden".into();
    let event = |name: &str, activate: Vec<u32>| StageEvent {
        name: name.into(),
        activate,
    };
    let mut lit = part::SRB.to_vec();
    lit.push(part::CLAMPS);
    RocketDesign {
        name: "Space Shuttle Discovery, STS-133".into(),
        parts,
        stages: vec![
            event("Main engine start", part::SSME.to_vec()),
            event("Booster ignition, hold-down release, liftoff", lit),
            event("Booster separation", part::SRB_SEP.to_vec()),
            event("External tank separation", vec![part::ET_ATTACH]),
            event("OMS engines armed", part::OMS.to_vec()),
        ],
    }
}

/// Discovery alone on landing day: what was left of her OMS and RCS propellant, the OMS
/// armed by her one press.
pub fn orbiter_design() -> RocketDesign {
    use sts as s;
    let mut parts = Vec::new();
    orbiter_parts(
        &mut parts,
        0.0,
        0.0,
        s::LANDING_DAY_DRY_KG - 3.0 * s::SSME_KG - 236.0 - 50.0,
        s::LANDING_DAY_OMS_KG,
        s::LANDING_DAY_RCS_KG,
    );
    // The main engines are long dry: no press lights them.
    for p in parts.iter_mut() {
        if part::SSME.contains(&p.part) {
            p.stage = 9;
        }
        if part::OMS.contains(&p.part) {
            p.stage = 0;
        }
    }
    RocketDesign {
        name: "Orbiter Discovery, STS-133 landing day".into(),
        parts,
        stages: vec![StageEvent {
            name: "OMS engines armed".into(),
            activate: part::OMS.to_vec(),
        }],
    }
}

/// The ascent: heads down on the azimuth for the station's plane, throttling the main engines
/// through max-Q, closed-loop from booster separation, heads up at 5:47, main engine cut-off
/// on the way up to an apogee OMS-2 raises the perigee at.
pub fn shuttle_ascent() -> AscentGuidance {
    AscentGuidance {
        periapsis_m: 60_000.0,
        apoapsis_m: 226_000.0,
        cutoff_m: sts133::MECO_ALT_M,
        azimuth_deg: sts133::AZIMUTH_DEG,
        kick_deg: 2.5,
        kick_speed_ms: 35.0,
        // STS ascents' tilt from vertical against speed over the ground: 15° by T+30 s,
        // about 32° through max-Q, 60° (the flight 30° over the horizon) at booster
        // separation. Given, the guidance flies it instead of a turn worked out from the
        // stages (which burn the main engines before the boosters, not with them).
        // (Flown 5 to 8° steeper than this the climb came out at 40° at separation, too
        // lofted: the tank ran dry 14 m/s short of the cut-off.)
        turn_profile: vec![
            [0.0, 0.04],
            [60.0, 0.10],
            [150.0, 0.19],
            [250.0, 0.30],
            [350.0, 0.44],
            [450.0, 0.59],
            [600.0, 0.78],
            [800.0, 0.95],
            [1_000.0, 1.06],
            [1_300.0, 1.15],
            [1_600.0, 1.20],
        ],
        handover_gamma_deg: 28.0,
        max_accel_g: 3.0,
        max_q_pa: sts133::MAX_Q_PA as f32 * 0.97,
        release_twr: 1.1,
        tower_clear_m: 110.0,
        guided_from_press: Some(2),
        ignition_hold_s: 6.6,
        heads_up_s: sts133::HEADS_UP_S,
        ..Default::default()
    }
}

// ---------------------------------------------------------------- the runway

/// Runway 15's threshold (world), its landing direction (world, level) and the up there.
pub fn runway(space: &SpaceState) -> Option<(DVec3, DVec3, DVec3)> {
    let (la, lo) = sts133::RWY15;
    let (lb, lob) = sts133::RWY33;
    let a = space.surface_point("Earth", la, lo, sts133::RUNWAY_M)?;
    let b = space.surface_point("Earth", lb, lob, sts133::RUNWAY_M)?;
    let earth = space.body("Earth")?;
    let up = (a - earth.world_position).normalize();
    let d = b - a;
    let d = (d - up * d.dot(up)).normalize();
    Some((a, d, up))
}

/// A point at latitude/longitude and height over sea level in the range's home frame (the
/// pad at the origin, +Y up there, north −Z).
pub fn home_point(lat: f64, lon: f64, height_m: f64) -> DVec3 {
    let r = 6_371_000.0;
    let rot = home_rotation(crate::PAD_LAT_DEG, crate::PAD_LON_DEG);
    rot * (dir_from_lat_lon(lat, lon) * (r + height_m)) - DVec3::new(0.0, r, 0.0)
}

/// Runway 15's threshold, its far end and the runway's middle in the home frame, and the
/// landing direction (level at the middle) and up there.
pub fn runway_home() -> (DVec3, DVec3, DVec3, DVec3, DVec3) {
    let a = home_point(sts133::RWY15.0, sts133::RWY15.1, sts133::RUNWAY_M);
    let b = home_point(sts133::RWY33.0, sts133::RWY33.1, sts133::RUNWAY_M);
    let mid = 0.5 * (a + b);
    let up = (mid - DVec3::new(0.0, -6_371_000.0, 0.0)).normalize();
    let d = b - a;
    let d = (d - up * d.dot(up)).normalize();
    (a, b, mid, d, up)
}

/// The landing guidance for runway 15: the left overhead turn STS-133 flew round the HAC.
pub fn glide_for(space: &SpaceState) -> Option<GlideGuidance> {
    let (threshold, d, _) = runway(space)?;
    Some(GlideGuidance {
        threshold,
        heading: d.as_vec3(),
        runway_m: sts133::RUNWAY_M,
        runway_length_m: sts133::RUNWAY_LENGTH_M,
        hac_left: true,
        ..Default::default()
    })
}

// ---------------------------------------------------------------- the last orbit

/// Earth's spin axis and turn, and its orientation at a time, for planning ahead.
#[derive(Debug, Clone, Copy)]
pub struct EarthTurn {
    pub orientation: DQuat,
    pub spin: DVec3,
    pub epoch: f64,
    pub radius: f64,
    pub mu: f64,
}

impl EarthTurn {
    pub fn of(space: &SpaceState, clock: f64) -> Option<Self> {
        let e = space.body("Earth")?;
        Some(Self {
            orientation: e.orientation,
            spin: e.spin,
            epoch: clock,
            radius: e.radius_m,
            mu: e.mu,
        })
    }

    /// Body-fixed to inertial at time `t`.
    pub fn at(&self, t: f64) -> DQuat {
        let w = self.spin.length();
        if w < 1e-12 {
            return self.orientation;
        }
        (DQuat::from_axis_angle(self.spin / w, w * (t - self.epoch)) * self.orientation).normalize()
    }

    /// A surface point (Earth-centred inertial) at time `t`.
    pub fn site(&self, lat: f64, lon: f64, height: f64, t: f64) -> DVec3 {
        self.at(t) * (dir_from_lat_lon(lat, lon) * (self.radius + height))
    }
}

/// Where the planned entry ends: the TAEM interface, Earth-centred inertial, and when.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Predicted {
    pub end: DVec3,
    pub t_end: f64,
    pub t_ei: f64,
    /// Ground range from entry interface to the end, m.
    pub ei_range_m: f64,
}

/// Flies the deorbit burn (retrograde on the OMS, `dv` m/s), the coast and the entry ahead
/// from `(r, v)` (Earth-centred inertial) at `t0`, holding the lift's vertical share
/// `bank_cos` and the angle of attack on the schedule, until the speed over the turning
/// ground falls to the TAEM interface's.
pub fn predict_entry(
    earth: &EarthTurn,
    r0: DVec3,
    v0: DVec3,
    t0: f64,
    mass0: f64,
    dv: f64,
    bank_cos: f64,
) -> Predicted {
    let wing = orbiter_wing();
    let g = GlideGuidance::default();
    let s = wing.area_m2 as f64;
    let thrust = 2.0 * sts::OMS_N as f64;
    let flow = thrust / (sts::OMS_ISP_S as f64 * 9.806_65);
    let w = earth.spin;
    // Drag over mass, for the switch to the planned bank.
    let drag_at = |r: DVec3, v: DVec3, m: f64| -> f64 {
        let h = r.length() - earth.radius;
        if h >= 130_000.0 {
            return 0.0;
        }
        let rho = engine_world_density(h);
        let sp = (v - w.cross(r)).length();
        let mach = (sp / 300.0) as f32;
        let alpha = g.scheduled_alpha(mach).to_radians();
        let (_, cd) = engine_vehicles::rocket::glide::coefficients(&wing, alpha, mach);
        0.5 * rho * sp * sp * s * cd as f64 / m
    };
    let accel = |r: DVec3, v: DVec3, m: f64, burning: bool, bank_cos: f64| -> DVec3 {
        let rl = r.length();
        let mut a = -r * (earth.mu / (rl * rl * rl));
        if burning {
            a += -v.normalize() * (thrust / m);
        }
        let h = rl - earth.radius;
        if h < 130_000.0 {
            let rho = engine_world_density(h);
            let vrel = v - w.cross(r);
            let sp = vrel.length();
            if sp > 1.0 && rho > 0.0 {
                let mach = (sp / 300.0) as f32;
                let alpha = g.scheduled_alpha(mach).to_radians();
                let (cl, cd) = engine_vehicles::rocket::glide::coefficients(&wing, alpha, mach);
                let q = 0.5 * rho * sp * sp;
                let vd = vrel / sp;
                let up = r / rl;
                let lift_dir = (up - vd * up.dot(vd)).normalize_or(up);
                a += (-vd * (q * s * cd as f64) + lift_dir * (q * s * cl as f64 * bank_cos)) / m;
            }
        }
        a
    };
    let (mut r, mut v, mut t, mut m) = (r0, v0, t0, mass0);
    let mut burned = 0.0;
    // Wings level until the guidance closes its loop (as `GlideGuidance` does: at 0.132 g of
    // drag, or levelling off above 80 km); planned on the bank from EI, the entry came 1 500 km
    // long and the orbiter crossed Florida at Mach 17.
    let mut closed = false;
    let mut t_ei = 0.0;
    let mut ei_pos = DVec3::ZERO;
    for _ in 0..20_000 {
        let h = r.length() - earth.radius;
        let burning = burned < dv;
        let dt = if burning {
            1.0
        } else if h > 130_000.0 {
            5.0
        } else {
            1.0
        };
        if !closed && !burning {
            let d = drag_at(r, v, m);
            let up = r.normalize();
            let climb = (v - w.cross(r)).dot(up);
            closed = d >= 0.132 * 9.806_65 || (h < 95_000.0 && climb > -15.0 && d > 0.098);
        }
        let bc = if closed { bank_cos } else { 1.0 };
        // Midpoint (second-order) steps.
        let a1 = accel(r, v, m, burning, bc);
        let (rm, vm) = (r + v * (0.5 * dt), v + a1 * (0.5 * dt));
        let a2 = accel(rm, vm, m, burning, bc);
        r += vm * dt;
        v += a2 * dt;
        t += dt;
        if burning {
            burned += thrust / m * dt;
            m -= flow * dt;
        }
        let h = r.length() - earth.radius;
        if t_ei == 0.0 && h < 121_920.0 && !burning {
            t_ei = t;
            ei_pos = r;
        }
        let vrel = (v - w.cross(r)).length();
        if (t_ei > 0.0 && vrel < g.taem_speed) || h < 0.0 {
            break;
        }
    }
    let ei_range_m = if t_ei > 0.0 {
        let a = earth.at(t_ei).inverse() * ei_pos;
        let b = earth.at(t).inverse() * r;
        a.angle_between(b) * earth.radius
    } else {
        0.0
    };
    Predicted {
        end: r,
        t_end: t,
        t_ei,
        ei_range_m,
    }
}

fn engine_world_density(h: f64) -> f64 {
    engine::world::air::standard_atmosphere(h, 288.15, 101_325.0).2 as f64
}

/// The orbit on its last revolution: radius, inclination, plane and place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LastOrbit {
    /// Ascending node's angle in the equator from Earth's (0, 0) direction at the burn
    /// (radians), and the argument of latitude at the burn.
    pub node: f64,
    pub arg_lat: f64,
    /// State at the burn, Earth-centred inertial.
    pub r: DVec3,
    pub v: DVec3,
    pub tig: f64,
    pub predicted: Predicted,
    /// How far the planned entry's end missed its aim, m.
    pub miss_m: f64,
}

/// Bank the plan flies (its lift's vertical share): the guidance then has room to stretch and
/// to shorten.
pub const PLAN_BANK_COS: f64 = 0.45;
/// The orbit's height on the last revolution: the station's, about 350 km in March 2011,
/// where Discovery left it two days before landing. (From the 220 km of the first day the
/// same 89 m/s burn put the perigee 90 km under the ground: the entry came 15 minutes early
/// and steep.)
pub const LAST_ORBIT_M: f64 = 350_000.0;

/// Where the entry should end: the TAEM interface on the way in from the south-west, the
/// TAEM's distance short of runway 15's threshold (Earth-fixed unit direction).
pub fn taem_aim() -> DVec3 {
    let g = GlideGuidance::default();
    let thr = dir_from_lat_lon(sts133::RWY15.0, sts133::RWY15.1);
    let east = DVec3::Y.cross(thr).normalize();
    let north = thr.cross(east);
    // Back along the arrival: the ascending pass crosses Florida heading north-east.
    let back = -(east + north).normalize();
    let ang = g.taem_to_go_m / 6_371_000.0;
    (thr * ang.cos() + back * ang.sin()).normalize()
}

fn orbit_state(earth: &EarthTurn, node: f64, arg_lat: f64, tig: f64) -> (DVec3, DVec3) {
    let rot = earth.at(tig);
    let zn = earth.spin.normalize();
    // The equator's directions: Earth's (0, 0) at the burn, and 90° east of it.
    let e1 = rot * DVec3::Z;
    let e1 = (e1 - zn * e1.dot(zn)).normalize();
    let e2 = zn.cross(e1);
    let n = e1 * node.cos() + e2 * node.sin();
    let inc = sts133::INCLINATION_DEG.to_radians();
    let m = zn.cross(n) * inc.cos() + zn * inc.sin();
    let radius = earth.radius + LAST_ORBIT_M;
    let speed = (earth.mu / radius).sqrt();
    let r = (n * arg_lat.cos() + m * arg_lat.sin()) * radius;
    let v = (-n * arg_lat.sin() + m * arg_lat.cos()) * speed;
    (r, v)
}

/// Plans the last orbit (see the module docs): the plane and the place on it at the deorbit
/// burn's time that bring the planned entry to [`taem_aim`].
pub fn plan_last_orbit(earth: &EarthTurn, mass_kg: f64) -> LastOrbit {
    let tig = utc(sts133::DEORBIT_UTC);
    let aim = taem_aim();
    let miss = |node: f64, arg: f64| -> (DVec3, Predicted) {
        let (r, v) = orbit_state(earth, node, arg, tig);
        let p = predict_entry(earth, r, v, tig, mass_kg, sts133::DEORBIT_MS, PLAN_BANK_COS);
        let target = earth.at(p.t_end) * (aim * earth.radius);
        (p.end.normalize() * earth.radius - target, p)
    };
    // A first guess: the site under an ascending pass at the end's rough time, and the arc
    // flown from the burn to it.
    let t_guess = tig + 2_400.0;
    let site = earth.at(t_guess) * aim;
    let zn = earth.spin.normalize();
    let rot = earth.at(tig);
    let e1 = rot * DVec3::Z;
    let e1 = (e1 - zn * e1.dot(zn)).normalize();
    let e2 = zn.cross(e1);
    let inc = sts133::INCLINATION_DEG.to_radians();
    let lat = site.dot(zn).asin();
    let ra = site.dot(e2).atan2(site.dot(e1));
    let u_site = (lat.sin() / inc.sin()).clamp(-1.0, 1.0).asin();
    let dl = (inc.cos() * u_site.tan()).atan();
    let mut node = ra - dl;
    let mut arg = u_site - 150f64.to_radians();
    let mut best = miss(node, arg);
    // Re-aim the guess with what the prediction actually flew: its time to the end (the
    // ground turns under it) and the arc it swept from the burn. A first guess an hour and
    // 207° of arc out left the steps below 4 000 km off.
    for _ in 0..4 {
        let p = best.1;
        let (r0, v0) = orbit_state(earth, node, arg, tig);
        let h = r0.cross(v0).normalize();
        let swept = r0
            .cross(p.end)
            .dot(h)
            .atan2(r0.dot(p.end))
            .rem_euclid(std::f64::consts::TAU);
        let site = earth.at(p.t_end) * aim;
        let lat = site.dot(zn).asin();
        let ra = site.dot(e2).atan2(site.dot(e1));
        let u_site = (lat.sin() / inc.sin()).clamp(-1.0, 1.0).asin();
        let dl = (inc.cos() * u_site.tan()).atan();
        node = ra - dl;
        arg = u_site - swept;
        best = miss(node, arg);
    }
    for _ in 0..20 {
        let (e0, _) = best;
        let up = earth.at(best.1.t_end) * aim;
        let east = zn.cross(up).normalize();
        let north = up.cross(east);
        let f0 = [e0.dot(east), e0.dot(north)];
        if f0[0].hypot(f0[1]) < 500.0 {
            break;
        }
        let h = 1e-3;
        let (en, _) = miss(node + h, arg);
        let (ea, _) = miss(node, arg + h);
        let j = [
            [(en.dot(east) - f0[0]) / h, (ea.dot(east) - f0[0]) / h],
            [(en.dot(north) - f0[1]) / h, (ea.dot(north) - f0[1]) / h],
        ];
        let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
        if det.abs() < 1e-9 {
            break;
        }
        let dn = (f0[0] * j[1][1] - f0[1] * j[0][1]) / det;
        let da = (j[0][0] * f0[1] - j[1][0] * f0[0]) / det;
        // Damped: never more than 5° a step.
        let lim = 5f64.to_radians();
        node -= dn.clamp(-lim, lim);
        arg -= da.clamp(-lim, lim);
        best = miss(node, arg);
    }
    let (r, v) = orbit_state(earth, node, arg, tig);
    LastOrbit {
        node,
        arg_lat: arg,
        r,
        v,
        tig,
        predicted: best.1,
        miss_m: best.0.length(),
    }
}

/// How long before the deorbit burn landing day starts, s.
pub const LANDING_DAY_LEAD_S: f64 = 300.0;

/// Puts Discovery on her last orbit (the clock must read the deorbit burn's time less
/// [`LANDING_DAY_LEAD_S`], and Earth's state be current): planned, then set moving once
/// physics has her body.
pub fn spawn_last_orbit(world: &mut World) -> Option<Entity> {
    let space = world.get_resource::<SpaceState>()?.clone();
    let clock = world.get_resource::<SpaceClock>()?.seconds;
    let earth = EarthTurn::of(&space, clock)?;
    let design = orbiter_design();
    let mass =
        sts::LANDING_DAY_DRY_KG as f64 + (sts::LANDING_DAY_OMS_KG + sts::LANDING_DAY_RCS_KG) as f64;
    let plan = plan_last_orbit(&earth, mass);
    engine::core::log::info!(
        "sts-133: last orbit planned, entry end missed by {:.1} km, EI {:.0} s after the burn, \
         {:.0} km from EI to TAEM",
        plan.miss_m / 1_000.0,
        plan.predicted.t_ei - plan.tig,
        plan.predicted.ei_range_m / 1_000.0
    );
    let conic = Conic::new(plan.r, plan.v, earth.mu, plan.tig);
    let (r_now, _) = conic.state_at(clock);
    let fixed = earth.at(clock).inverse() * r_now;
    let d = fixed.normalize();
    let lat = d.y.asin().to_degrees();
    let lon = d.x.atan2(d.z).to_degrees();
    let alt = fixed.length() - earth.radius;
    let body = {
        let mut commands = world.commands();
        let s = engine_vehicles::rocket::spawn(&mut commands, &design, Transform::default());
        commands.entity(s.body).insert(SimulationFocus::default());
        s.body
    };
    world.flush();
    if engine_space::travel_to(world, "Earth", lat, lon, alt).is_err() {
        world.despawn(body);
        return None;
    }
    world.entity_mut(body).insert((
        OrbitStart { conic, steps: 0 },
        ShuttleReturn {
            plan: Some(plan),
            ..Default::default()
        },
    ));
    Some(body)
}

/// A craft placed on an orbit, set moving once physics has its body.
#[derive(Component, Debug, Clone)]
pub struct OrbitStart {
    /// Its centre of mass against Earth's centre, inertial axes, space clock epoch.
    pub conic: Conic,
    steps: u32,
}

/// Sets an [`OrbitStart`] craft moving: on its orbit, tail first and heads down for the
/// deorbit burn.
pub fn start_orbit(
    mut commands: Commands,
    clock: Res<SpaceClock>,
    space: Option<Res<SpaceState>>,
    gravity: Res<Gravity>,
    mut q: Query<(
        Entity,
        &mut OrbitStart,
        &mut Transform,
        &mut Rocket,
        &RigidBody,
    )>,
) {
    let Some(space) = space.as_deref() else {
        return;
    };
    let Some(earth) = space.body("Earth") else {
        return;
    };
    for (e, mut s, mut tf, mut rocket, rb) in &mut q {
        s.steps += 1;
        if s.steps < 4 {
            continue;
        }
        let (r, v) = s.conic.state_at(clock.seconds);
        let p = space.to_world(earth.inertial_position + r);
        let v_w = space.world_from_inertial.0 * v;
        let up = (space.world_from_inertial.0 * r).normalize();
        let back = -v_w.normalize();
        // Nose (+Y) back along the track, top (+Z) to the ground: heads down.
        let rot = Quat::from_rotation_arc(Vec3::Y, back.as_vec3());
        let z_now = rot * Vec3::Z;
        let want = (-up.as_vec3())
            .reject_from(back.as_vec3())
            .normalize_or(z_now);
        let rot = (Quat::from_rotation_arc(z_now, want) * rot).normalize();
        let com = rb.center_of_mass.unwrap_or(Vec3::ZERO);
        tf.rotation = rot;
        tf.translation = p - (rot * com).as_dvec3();
        let vel = v_w - gravity.frame_spin.as_dvec3().cross(p - gravity.frame_pivot);
        rocket.sas = false;
        rocket.steer = Steer::Point {
            direction: back.as_vec3(),
            up: (-up).as_vec3(),
        };
        commands
            .entity(e)
            .insert(Velocity {
                linear: vel.as_vec3(),
                angular: Vec3::ZERO,
            })
            .remove::<OrbitStart>();
    }
}

// ---------------------------------------------------------------- the flight up

/// Where the flight up is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UpPhase {
    #[default]
    Ascent,
    /// Main engines cut off, the tank still on.
    Meco,
    /// The tank gone, the orbiter backing off it.
    TankAway,
    /// Coasting up to apogee for OMS-2.
    ToApogee,
    Oms2,
    Orbit,
    Failed,
}

/// The flight from 39A to orbit: the ascent guidance flies the climb; this does the rest.
#[derive(Component, Debug, Clone, PartialEq, Default)]
pub struct ShuttleFlight {
    pub phase: UpPhase,
    pub t_phase: f64,
    /// Seconds after liftoff of the flight's moments, by name.
    pub events: Vec<(f64, String)>,
    pub notes: Vec<(f64, String)>,
    /// Liftoff's clock, once off.
    pub liftoff_clock: Option<f64>,
    pub oms2_dv: f64,
    /// The orbit at the end: low and high point over sea level, m.
    pub orbit: Option<(f64, f64)>,
}

impl ShuttleFlight {
    pub fn at(&self, what: &str) -> Option<f64> {
        self.events.iter().find(|(_, w)| w == what).map(|(t, _)| *t)
    }

    fn mark(&mut self, t: f64, what: &str) {
        engine::core::log::info!("sts-133: T+{t:6.1} s  {what}");
        self.events.push((t, what.into()));
        self.notes.push((t, what.into()));
    }
}

/// The body a world point is over.
fn planet(gravity: &Gravity, p: DVec3) -> Option<engine::world::GravityBody> {
    let (_, i) = engine::world::air::altitude(gravity, p);
    gravity.bodies.get(i?).copied()
}

/// Osculating low and high points over sea level of a world position and velocity.
fn apsides(
    gravity: &Gravity,
    p: DVec3,
    v: Vec3,
    center: DVec3,
    mu: f64,
    radius: f64,
) -> (f64, f64) {
    let vi = gravity.inertial_velocity(p, v);
    let c = Conic::new(p - center, vi, mu, 0.0);
    (c.periapsis() - radius, c.apoapsis() - radius)
}

type UpItems<'a> = (
    &'a mut ShuttleFlight,
    &'a mut Rocket,
    &'a mut VehicleControls,
    Option<&'a AscentGuidance>,
    &'a VehicleForces,
);

/// Flies [`ShuttleFlight`]: after the ascent's cut-off, the tank's separation, the coast and
/// OMS-2.
pub fn fly_shuttle(clock: Res<SpaceClock>, gravity: Res<Gravity>, mut q: Query<UpItems>) {
    for (mut s, mut rocket, mut controls, guidance, forces) in &mut q {
        let f = forces.frame;
        let dt = f.dt as f64;
        if dt <= 0.0 {
            continue;
        }
        let s = &mut *s;
        let rocket = &mut *rocket;
        s.t_phase += dt;
        let Some(g) = guidance else { continue };
        if s.liftoff_clock.is_none()
            && !matches!(g.phase, AscentPhase::Prelaunch | AscentPhase::Ignition)
        {
            s.liftoff_clock = Some(clock.seconds);
        }
        let t = s.liftoff_clock.map_or(0.0, |c| clock.seconds - c);
        let Some(earth) = planet(&gravity, f.com) else {
            continue;
        };
        let (peri, apo) = apsides(
            &gravity,
            f.com,
            f.linear,
            earth.center,
            earth.mu,
            earth.radius,
        );
        let r = f.com - earth.center;
        let up = r.normalize();
        let vi = gravity.inertial_velocity(f.com, f.linear);
        match s.phase {
            UpPhase::Ascent => {
                for e in &g.events {
                    if !s.events.iter().any(|(_, w)| *w == e.what) {
                        s.events.push((e.sample.t, e.what.clone()));
                    }
                }
                if g.phase == AscentPhase::Orbit {
                    s.mark(t, "MECO");
                    s.phase = UpPhase::Meco;
                    s.t_phase = 0.0;
                } else if g.phase == AscentPhase::Failed {
                    s.mark(t, "ascent failed");
                    s.phase = UpPhase::Failed;
                }
            }
            UpPhase::Meco => {
                controls.throttle = 0.0;
                if s.t_phase >= sts133::ET_SEP_AFTER_S {
                    rocket.stage();
                    s.mark(t, "external tank separation");
                    s.phase = UpPhase::TankAway;
                    s.t_phase = 0.0;
                }
            }
            UpPhase::TankAway => {
                // Back off the tank on the −Z thrusters (the orbiter's +Z, away from it).
                rocket.translate_axes = if s.t_phase < 6.0 { Vec3::Z } else { Vec3::ZERO };
                rocket.steer = Steer::Point {
                    direction: vi.normalize().as_vec3(),
                    up: up.as_vec3(),
                };
                if s.t_phase > 8.0 {
                    rocket.translate_axes = Vec3::ZERO;
                    rocket.stage();
                    s.phase = UpPhase::ToApogee;
                    s.t_phase = 0.0;
                }
            }
            UpPhase::ToApogee => {
                controls.throttle = 0.0;
                rocket.steer = Steer::Point {
                    direction: vi.normalize().as_vec3(),
                    up: up.as_vec3(),
                };
                // OMS-2 a minute before apogee: climbing slower than 6 m/s.
                if vi.dot(up) < 6.0 && s.t_phase > 60.0 {
                    s.mark(t, "OMS-2 ignition");
                    s.phase = UpPhase::Oms2;
                    s.t_phase = 0.0;
                }
            }
            UpPhase::Oms2 => {
                rocket.steer = Steer::Point {
                    direction: vi.normalize().as_vec3(),
                    up: up.as_vec3(),
                };
                controls.throttle = 1.0;
                s.oms2_dv += rocket.telemetry.thrust_n as f64
                    / (rocket.telemetry.mass_kg as f64).max(1.0)
                    * dt;
                if peri >= sts133::ORBIT_LOW_M || s.t_phase > 300.0 {
                    controls.throttle = 0.0;
                    s.orbit = Some((peri, apo));
                    s.mark(
                        t,
                        &format!(
                            "OMS-2 cut-off, {:.1} m/s: orbit {:.0} × {:.0} km",
                            s.oms2_dv,
                            peri / 1_000.0,
                            apo / 1_000.0
                        ),
                    );
                    s.phase = UpPhase::Orbit;
                    s.t_phase = 0.0;
                }
            }
            UpPhase::Orbit | UpPhase::Failed => {
                controls.throttle = 0.0;
            }
        }
    }
}

// ---------------------------------------------------------------- landing day

/// Where landing day is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DownPhase {
    /// Turned tail first, heads down, waiting for the burn's time.
    #[default]
    Wait,
    Deorbit,
    /// Glide guidance flies it from here.
    Glide,
    Stopped,
    Failed,
}

/// Landing day: the deorbit burn, then [`GlideGuidance`] home.
#[derive(Component, Debug, Clone, PartialEq, Default)]
pub struct ShuttleReturn {
    pub phase: DownPhase,
    pub plan: Option<LastOrbit>,
    pub burn_dv: f64,
    pub burn_s: f64,
    /// Clock times of the day's moments, by name.
    pub events: Vec<(f64, String)>,
    pub notes: Vec<(f64, String)>,
}

impl ShuttleReturn {
    pub fn at(&self, what: &str) -> Option<f64> {
        self.events.iter().find(|(_, w)| w == what).map(|(t, _)| *t)
    }

    fn mark(&mut self, clock: f64, what: &str) {
        engine::core::log::info!("sts-133: {}  {what}", utc_text(clock));
        self.events.push((clock, what.into()));
        self.notes.push((clock, what.into()));
    }
}

type DownItems<'a> = (
    Entity,
    &'a mut ShuttleReturn,
    &'a mut Rocket,
    &'a mut VehicleControls,
    &'a VehicleForces,
    Option<&'a GlideGuidance>,
);

/// Flies [`ShuttleReturn`].
pub fn fly_return(
    mut commands: Commands,
    clock: Res<SpaceClock>,
    space: Option<Res<SpaceState>>,
    gravity: Res<Gravity>,
    mut q: Query<DownItems>,
) {
    for (e, mut s, mut rocket, mut controls, forces, glide) in &mut q {
        let f = forces.frame;
        let dt = f.dt as f64;
        if dt <= 0.0 {
            continue;
        }
        let s = &mut *s;
        let rocket = &mut *rocket;
        let tig = utc(sts133::DEORBIT_UTC);
        let Some(earth) = planet(&gravity, f.com) else {
            continue;
        };
        let up = (f.com - earth.center).normalize();
        let vi = gravity.inertial_velocity(f.com, f.linear);
        match s.phase {
            DownPhase::Wait => {
                controls.throttle = 0.0;
                if rocket.next_stage == 0 {
                    rocket.stage();
                }
                rocket.steer = Steer::Point {
                    direction: (-vi.normalize()).as_vec3(),
                    up: (-up).as_vec3(),
                };
                if clock.seconds >= tig {
                    s.mark(clock.seconds, "deorbit burn ignition");
                    s.phase = DownPhase::Deorbit;
                }
            }
            DownPhase::Deorbit => {
                rocket.steer = Steer::Point {
                    direction: (-vi.normalize()).as_vec3(),
                    up: (-up).as_vec3(),
                };
                controls.throttle = 1.0;
                s.burn_s += dt;
                s.burn_dv += rocket.telemetry.thrust_n as f64
                    / (rocket.telemetry.mass_kg as f64).max(1.0)
                    * dt;
                if s.burn_dv >= sts133::DEORBIT_MS {
                    controls.throttle = 0.0;
                    let what = format!(
                        "deorbit burn cut-off: {:.0} s, {:.1} m/s",
                        s.burn_s, s.burn_dv
                    );
                    s.mark(clock.seconds, &what);
                    if let Some(g) = space.as_deref().and_then(glide_for) {
                        commands.entity(e).insert(g);
                    }
                    s.phase = DownPhase::Glide;
                }
            }
            DownPhase::Glide => {
                controls.throttle = 0.0;
                let Some(g) = glide else { continue };
                for ev in &g.events {
                    if !s.events.iter().any(|(_, w)| *w == ev.what) {
                        let at = clock.seconds - (g.elapsed_s - ev.sample.t);
                        s.events.push((at, ev.what.clone()));
                        s.notes.push((at, ev.what.clone()));
                    }
                }
                match g.phase {
                    GlidePhase::Stopped => s.phase = DownPhase::Stopped,
                    GlidePhase::Failed => s.phase = DownPhase::Failed,
                    _ => {}
                }
            }
            DownPhase::Stopped | DownPhase::Failed => {
                controls.throttle = 0.0;
            }
        }
    }
}

/// The Shuttle's systems.
pub struct ShuttlePlugin;

/// The returning orbiter while time is sped up on the rails.
type OnRailsReturning = (With<engine_space::rails::OnRails>, With<ShuttleReturn>);

/// Points the orbiter while time is sped up: on the rails physics (and with it the jets)
/// waits, so it is turned to its steering every frame, as its autopilot would hold it.
/// Left alone it kept its burn attitude through the coast while its jets burned all their
/// propellant chasing the entry attitude, and met the air 114° off it.
fn point_on_rails(mut q: Query<(&Rocket, &mut Transform), OnRailsReturning>) {
    for (rocket, mut tf) in &mut q {
        if let Steer::Point { direction, up } = rocket.steer {
            tf.rotation = engine_vehicles::rocket::point_rotation(direction, up, tf.rotation);
        }
    }
}

impl Plugin for ShuttlePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            (
                start_orbit.before(engine_vehicles::VehicleSet::Controls),
                (fly_shuttle, fly_return)
                    .chain()
                    .in_set(engine_vehicles::VehicleSet::Controls)
                    .after(engine_vehicles::chassis::prepare_frames),
            ),
        );
        app.add_systems(Update, point_on_rails).add_systems(
            FixedUpdate,
            glide_clock.before(engine_vehicles::VehicleSet::Controls),
        );
    }
}

/// The glide guidance's clock: the mission's, through time warp.
fn glide_clock(clock: Res<SpaceClock>, mut q: Query<&mut GlideGuidance>) {
    for mut g in &mut q {
        g.clock_s = clock.seconds;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stack_weighs_what_the_shuttle_did() {
        let d = shuttle_design();
        let total: f32 = d
            .parts
            .iter()
            .map(|p| p.dry_mass_kg + p.tank.as_ref().map_or(0.0, |t| t.loaded_kg))
            .sum();
        // About 2 040 t on the pad.
        assert!((1_980_000.0..2_100_000.0).contains(&total), "{total}");
    }

    #[test]
    fn runway_15_points_150_degrees_true() {
        let (_, _, _, d, up) = runway_home();
        // Home frame: north −Z, east +X.
        let north = DVec3::NEG_Z - up * up.dot(DVec3::NEG_Z);
        let east = DVec3::X - up * up.dot(DVec3::X);
        let hdg = d
            .dot(east)
            .atan2(d.dot(north))
            .to_degrees()
            .rem_euclid(360.0);
        assert!((hdg - 150.0).abs() < 1.0, "{hdg}");
    }
}
