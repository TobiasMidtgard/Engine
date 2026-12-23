//! Apollo 11's lunar module Eagle, from powered descent to Tranquility Base, on the timeline
//! it flew on 20 July 1969:
//!
//! 1. **Braking (P63).** Powered descent initiation at the low point of the 108 × 14.5 km
//!    descent orbit, 480 km east of the site, flying west at 1,696 m/s. Half a minute at
//!    ten per cent throttle to settle the engine's gimbal on the centre of mass, then the
//!    descent engine at its fixed full throttle, braking the orbital speed away. Guidance is
//!    Apollo's own law (Klumpp, "Apollo Lunar Descent Guidance", 1974): the acceleration
//!    that brings position, velocity and acceleration to a target together, a quartic in
//!    time, with the time to go chosen so the downrange jerk ends as targeted. When the
//!    law asks for less than 57 % of full thrust the engine comes off its fixed throttle and
//!    follows it (Eagle's throttle-down came at 6:29). Five minutes in the crew yaw from
//!    windows down to windows up so the landing radar sees the ground.
//! 2. **Approach (P64)** from "high gate", 2.2 km up and 8 km out at 8:27: a new target at
//!    the site the computer has chosen, the lander pitching upright so the crew can see it.
//!    The computer's site lies on the rim of West crater, among boulders the size of cars.
//! 3. **Landing (P66)** from 150 m: the commander takes over the rate of descent and flies
//!    on past the crater, slowing over a clear patch 400 m beyond it. This pilot flies the
//!    heights and speeds Aldrin called out as Armstrong flew them.
//! 4. **Contact.** The 1.7 m probes under the foot pads touch, the contact light comes on and
//!    the engine is stopped; Eagle settles on its legs.
//!
//! The numbers flown against are in [`a11`]; `tests/apollo_landing.rs` flies the whole
//! descent and checks them.

use engine::prelude::*;
use engine::world::physics::{Collider, RigidBody, Velocity};
use engine::world::{Gravity, Ground, SimulationFocus, VehicleControls};
use engine_space::{SpaceClock, SpaceState, dir_from_lat_lon, travel_to};
use engine_vehicles::VehicleForces;
use engine_vehicles::rocket::{
    DecouplerSpec, EngineSpec, LegSpec, PartKind, PartSpec, Propellant, RcsSpec, Rocket,
    RocketDesign, StageEvent, Steer, TankSpec, spawn,
};

use crate::mars_trip::clock_at;

/// Ground elapsed time (hours, minutes, seconds) in seconds.
pub const fn get(h: u32, m: u32, s: f64) -> f64 {
    (h * 3_600 + m * 60) as f64 + s
}

const FT: f64 = 0.3048;
const NMI: f64 = 1_852.0;

/// What Apollo 11 flew (SP-4029 "Apollo by the Numbers", lunar orbit phase; the Apollo Lunar
/// Surface Journal's landing commentary; the mission report, MSC-00171).
pub mod a11 {
    use super::{FT, NMI, get};

    /// Liftoff from the Cape, 16 July 1969, 13:32:00 UTC: ground elapsed time starts here.
    pub const LAUNCH_UTC: (i64, i64, i64, i64, i64) = (1969, 7, 16, 13, 32);
    /// Tranquility Base, where Eagle came down.
    pub const SITE: (f64, f64) = (0.67409, 23.47298);
    /// The ground there lies 1,935 m under the Moon's mean radius (1,737.4 km).
    pub const SITE_HEIGHT_M: f64 = -1_930.0;
    /// Apollo measured altitudes over a 1,738.09 km sphere.
    pub const APOLLO_RADIUS_M: f64 = 1_738_090.0;

    /// Powered descent initiation: 102:33:05.01, 6.4 nmi up (Apollo's altitudes) at
    /// 5,564.9 ft/s, the low point of the descent orbit with its high point 58.5 nmi up.
    pub const PDI_S: f64 = get(102, 33, 5.01);
    pub const PDI_ALTITUDE_M: f64 = 6.4 * NMI;
    pub const PDI_APOLUNE_M: f64 = 58.5 * NMI;
    pub const PDI_SPEED_MPS: f64 = 5_564.9 * FT;
    /// The engine at ten per cent for its first 26 s.
    pub const TRIM_S: f64 = 26.0;
    /// The crew yaw to windows up (102:38:20); landing radar data accepted (102:38:04).
    pub const YAW_S: f64 = get(102, 38, 20.0);
    pub const RADAR_S: f64 = get(102, 38, 4.0);
    /// Throttle-down off the fixed full throttle.
    pub const THROTTLE_DOWN_S: f64 = get(102, 39, 34.0);
    /// High gate: approach phase (P64) begins; about 7,200 ft up.
    pub const P64_S: f64 = get(102, 41, 32.0);
    pub const P64_ALTITUDE_M: f64 = 7_200.0 * FT;
    /// The program alarms that the computer rode through.
    pub const ALARM_1202_S: f64 = get(102, 38, 26.0);
    pub const ALARM_1201_S: f64 = get(102, 42, 19.0);
    /// Landing phase (P66, the rate of descent flown by hand) from about 500 ft.
    pub const P66_S: f64 = get(102, 43, 22.0);
    pub const P66_ALTITUDE_M: f64 = 500.0 * FT;
    /// "60 seconds" and "30 seconds" of propellant left, called by mission control.
    pub const BINGO_60_S: f64 = get(102, 45, 2.0);
    pub const BINGO_30_S: f64 = get(102, 45, 31.0);
    /// "Contact light", and the engine stopped.
    pub const CONTACT_S: f64 = get(102, 45, 40.0);
    pub const ENGINE_STOP_S: f64 = get(102, 45, 43.0);
    /// About 770 lb of descent propellant left at touchdown (100 lb of it unusable).
    pub const PROPELLANT_LEFT_KG: f64 = 770.0 * 0.453_592;

    /// Aldrin's calls in the landing phase: time from P66, height (ft) and forward speed
    /// (ft/s), as Armstrong flew past West crater (ALSJ, 102:43:22 to 102:45:40).
    pub const P66_HEIGHTS: [(f64, f64); 14] = [
        (0.0, 500.0),
        (4.0, 400.0),
        (11.0, 350.0),
        (24.0, 300.0),
        (45.0, 250.0),
        (54.0, 220.0),
        (62.0, 200.0),
        (69.0, 160.0),
        (78.0, 120.0),
        (83.0, 100.0),
        (92.0, 75.0),
        (115.0, 40.0),
        (123.0, 20.0),
        (138.0, 5.7),
    ];
    pub const P66_SPEEDS: [(f64, f64); 11] = [
        (0.0, 59.0),
        (4.0, 58.0),
        (24.0, 47.0),
        (45.0, 19.0),
        (54.0, 13.0),
        (61.0, 11.0),
        (71.0, 9.0),
        (83.0, 9.0),
        (92.0, 6.0),
        (123.0, 4.0),
        (138.0, 1.0),
    ];

    /// Eagle's masses (mission report, table 7-II): descent stage dry 2,034 kg; its propellant
    /// at powered descent (8,248 kg loaded, less what the descent orbit burn and trims used);
    /// ascent stage with its crew 2,245 kg dry, 2,376 kg of ascent propellant, 270 kg for
    /// its thrusters.
    pub const DESCENT_DRY_KG: f32 = 2_034.0;
    pub const DESCENT_LOADED_KG: f32 = 8_248.0;
    pub const DESCENT_AT_PDI_KG: f32 = 8_060.0;
    pub const ASCENT_DRY_KG: f32 = 2_245.0;
    pub const ASCENT_PROPELLANT_KG: f32 = 2_376.0;
    pub const RCS_PROPELLANT_KG: f32 = 270.0;
    /// The descent engine: 45.04 kN at its fixed full throttle, continuously throttleable from
    /// 10 to 65 %, Isp 311 s; the ascent engine: 15.57 kN, Isp 311 s, not throttleable.
    pub const DPS_N: f32 = 45_040.0;
    pub const DPS_ISP_S: f32 = 311.0;
    pub const DPS_MIN: f32 = 0.10;
    pub const DPS_CONTINUOUS_MAX: f32 = 0.65;
    pub const APS_N: f32 = 15_570.0;
    pub const APS_ISP_S: f32 = 311.0;
    /// Under each foot pad a 1.73 m probe lights the contact light.
    pub const PROBE_M: f32 = 1.73;
}

/// Eagle's parts, by [`PartSpec::part`].
pub mod part {
    pub const ASCENT: u32 = 0;
    pub const APS_TANKS: u32 = 1;
    pub const APS: u32 = 2;
    pub const RCS: u32 = 3;
    pub const PORT: u32 = 4;
    pub const STAGING: u32 = 5;
    pub const DESCENT: u32 = 6;
    pub const DPS: u32 = 7;
    /// Forward (+Z, under the hatch and its ladder), left, aft and right.
    pub const LEGS: [u32; 4] = [8, 9, 10, 11];
}

/// The lander's sizes, m, with y = 0 at the bottom of the foot pads.
pub mod lm {
    /// Descent stage: the octagonal box 4.2 m across between the legs, from 1.5 to 3.15 m.
    pub const DESCENT_BOTTOM_M: f32 = 1.5;
    pub const DESCENT_TOP_M: f32 = 3.15;
    pub const DESCENT_ACROSS_M: f32 = 4.22;
    /// The foot pads' centres, from the middle, on the diagonal of a 9.4 m spread; their
    /// radius.
    pub const FOOT_OUT_M: f32 = 4.25;
    pub const PAD_RADIUS_M: f32 = 0.47;
    /// The descent engine's nozzle exit, under the stage.
    pub const DPS_EXIT_M: f32 = 1.35;
    pub const DPS_EXIT_RADIUS_M: f32 = 0.76;
    /// Ascent stage: from the descent stage's top to the docking tunnel's rim, 7.04 m.
    pub const ASCENT_BOTTOM_M: f32 = 3.15;
    pub const ASCENT_TOP_M: f32 = 6.62;
    pub const TOP_M: f32 = 7.04;
    pub const ASCENT_ACROSS_M: f32 = 4.29;
}

fn spec(part: u32, name: &str, catalog: &str, kind: PartKind, parent: Option<u32>) -> PartSpec {
    PartSpec {
        part,
        catalog: if catalog.is_empty() {
            String::new()
        } else {
            format!("lm:{catalog}")
        },
        name: name.into(),
        kind,
        parent,
        ..Default::default()
    }
}

fn at(mut p: PartSpec, pos: [f32; 3], radius: f32, length: f32, kg: f32) -> PartSpec {
    p.position = Vec3::from(pos);
    p.radius_m = radius;
    p.length_m = length;
    p.dry_mass_kg = kg;
    p
}

/// Eagle at powered descent, 14,985 kg: the ascent stage (the root, with the crew, the
/// ascent engine and its propellant, the attitude thrusters and the docking tunnel) on the
/// descent stage (its engine, propellant and four legs, down since lunar orbit).
///
/// Staging: descent engine lit; descent stage let go with the ascent engine lit ("fire in
/// the hole": the ascent engine lights against the descent stage it leaves).
pub fn lm_design() -> RocketDesign {
    use part::*;
    let mut parts = Vec::new();
    let mid = 0.5 * (lm::ASCENT_BOTTOM_M + lm::ASCENT_TOP_M);
    let mut a = at(
        spec(
            ASCENT,
            "Lunar module Eagle",
            "ascent",
            PartKind::Command,
            None,
        ),
        [0.0, mid + 0.25, 0.0],
        0.5 * lm::ASCENT_ACROSS_M,
        lm::ASCENT_TOP_M - lm::ASCENT_BOTTOM_M,
        // Less what its other parts weigh (tanks, engine, thrusters, tunnel, interstage).
        a11::ASCENT_DRY_KG - 320.0,
    );
    a.wheel = None;
    parts.push(a);
    let mut t = at(
        spec(
            APS_TANKS,
            "Ascent propellant tanks",
            "",
            PartKind::Tank,
            Some(ASCENT),
        ),
        [0.0, lm::ASCENT_BOTTOM_M + 0.9, 0.0],
        1.2,
        1.0,
        60.0,
    );
    t.tank = Some(TankSpec::full(
        Propellant::Hypergolic,
        a11::ASCENT_PROPELLANT_KG,
    ));
    parts.push(t);
    let mut e = at(
        spec(APS, "Ascent engine", "", PartKind::Engine, Some(ASCENT)),
        // Clear of the descent stage's top (the nozzle's cavity there is the model's).
        [0.0, lm::ASCENT_BOTTOM_M + 0.75, 0.0],
        0.45,
        0.9,
        90.0,
    );
    e.engine = Some(EngineSpec {
        thrust_vac_n: a11::APS_N,
        thrust_sl_n: a11::APS_N * 0.5,
        isp_vac_s: a11::APS_ISP_S,
        isp_sl_s: 200.0,
        // Fixed: the attitude thrusters steer.
        gimbal_deg: 0.0,
        throttle_min: 1.0,
        propellant: Propellant::Hypergolic,
        ignitions: 35,
        spool_s: 0.3,
        axis: Vec3::Y,
        nozzle_radius_m: 0.43,
        nozzles: Vec::new(),
    });
    e.stage = 1;
    parts.push(e);
    let mut r = at(
        spec(
            RCS,
            "Reaction control thrusters",
            "",
            PartKind::Rcs,
            Some(ASCENT),
        ),
        [0.0, mid + 0.4, 0.0],
        0.3,
        0.5,
        120.0,
    );
    r.rcs = Some(RcsSpec {
        thrust_n: 445.0,
        nozzles: 16,
        isp_s: 290.0,
        propellant: Propellant::Monoprop,
    });
    r.tank = Some(TankSpec {
        propellant: Propellant::Monoprop,
        capacity_kg: 287.0,
        loaded_kg: a11::RCS_PROPELLANT_KG,
    });
    parts.push(r);
    let mut p = at(
        spec(
            PORT,
            "Docking tunnel",
            "",
            PartKind::Structure,
            Some(ASCENT),
        ),
        [0.0, lm::TOP_M - 0.2, 0.0],
        0.45,
        0.4,
        30.0,
    );
    p.catalog = engine_vehicles::rocket::docking::PORT_CATALOG.into();
    parts.push(p);
    let mut s = at(
        spec(STAGING, "Interstage", "", PartKind::Decoupler, Some(ASCENT)),
        [0.0, lm::ASCENT_BOTTOM_M, 0.0],
        1.0,
        0.1,
        20.0,
    );
    s.decoupler = Some(DecouplerSpec {
        impulse_ns: 600.0,
        cut_parent: true,
    });
    s.stage = 1;
    parts.push(s);
    let legs_kg = 4.0 * 55.0;
    let dps_kg = 180.0;
    let mut d = at(
        spec(
            DESCENT,
            "Descent stage",
            "descent",
            PartKind::Tank,
            Some(STAGING),
        ),
        [0.0, 0.5 * (lm::DESCENT_BOTTOM_M + lm::DESCENT_TOP_M), 0.0],
        0.5 * lm::DESCENT_ACROSS_M,
        lm::DESCENT_TOP_M - lm::DESCENT_BOTTOM_M,
        a11::DESCENT_DRY_KG - legs_kg - dps_kg,
    );
    d.tank = Some(TankSpec {
        propellant: Propellant::Hypergolic,
        capacity_kg: a11::DESCENT_LOADED_KG,
        loaded_kg: a11::DESCENT_AT_PDI_KG,
    });
    parts.push(d);
    let mut e = at(
        spec(DPS, "Descent engine", "", PartKind::Engine, Some(DESCENT)),
        [0.0, lm::DPS_EXIT_M + 0.6, 0.0],
        lm::DPS_EXIT_RADIUS_M,
        1.2,
        dps_kg,
    );
    e.engine = Some(EngineSpec {
        thrust_vac_n: a11::DPS_N,
        thrust_sl_n: a11::DPS_N * 0.6,
        isp_vac_s: a11::DPS_ISP_S,
        isp_sl_s: 200.0,
        gimbal_deg: 6.0,
        throttle_min: a11::DPS_MIN,
        propellant: Propellant::Hypergolic,
        ignitions: 2,
        spool_s: 0.6,
        axis: Vec3::Y,
        nozzle_radius_m: lm::DPS_EXIT_RADIUS_M,
        nozzles: Vec::new(),
    });
    e.stage = 0;
    parts.push(e);
    let mid_y = 0.5 * (lm::DESCENT_BOTTOM_M + lm::DESCENT_TOP_M);
    for (k, id) in LEGS.into_iter().enumerate() {
        let ang = k as f32 * std::f32::consts::FRAC_PI_2;
        let out = Vec3::new(ang.sin(), 0.0, ang.cos());
        let mount = out * (0.5 * lm::DESCENT_ACROSS_M) + Vec3::Y * mid_y;
        let mut l = at(
            spec(id, "Landing leg", "", PartKind::Legs, Some(DESCENT)),
            mount.to_array(),
            0.15,
            1.0,
            55.0,
        );
        l.legs = Some(LegSpec {
            foot_m: out * (lm::FOOT_OUT_M - 0.5 * lm::DESCENT_ACROSS_M) - Vec3::Y * mid_y,
            pad_radius_m: lm::PAD_RADIUS_M,
            folds: false,
            deploy_s: 1.0,
        });
        parts.push(l);
    }
    let event = |name: &str, activate: Vec<u32>| StageEvent {
        name: name.into(),
        activate,
    };
    // Every part is drawn by the model ([`crate`]'s `lm_mesh` in the game): none of the
    // range's plain shapes.
    for p in &mut parts {
        if p.catalog.is_empty() {
            p.catalog = "lm:inner".into();
        }
    }
    RocketDesign {
        name: "Apollo 11 lunar module Eagle".into(),
        parts,
        stages: vec![
            event("Descent engine", vec![DPS]),
            event("Ascent: staging, ascent engine", vec![STAGING, APS]),
        ],
    }
}

// ---------------------------------------------------------------- descent guidance

/// A target of Apollo's descent law, in the guidance frame at the site the computer flies to
/// (x up, y across, z downrange; the site at the origin): position, velocity, acceleration
/// and the downrange jerk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub r: DVec3,
    pub v: DVec3,
    pub a: DVec3,
    pub jerk_z: f64,
}

/// Braking phase (P63): aimed past high gate so the lander turns smoothly; the phase ends
/// at [`P63_END_S`] to go. Tuned so the phase ends at Eagle's time, height and speed at high
/// gate, with the throttle-down at Eagle's time.
pub const P63: Target = Target {
    r: DVec3::new(1_423.53, 0.0, -5_075.75),
    v: DVec3::new(-37.609, 0.0, 124.512),
    a: DVec3::new(0.1153, 0.0, -1.4068),
    jerk_z: 0.0038,
};
pub const P63_END_S: f64 = 20.45;
/// Approach phase (P64): to 34 m over the computer's site, sinking at 1.5 m/s.
pub const P64: Target = Target {
    r: DVec3::new(33.64, 0.0, 0.0),
    v: DVec3::new(-1.527, 0.0, 0.0),
    a: DVec3::new(0.0, 0.0, -0.338),
    jerk_z: 0.0,
};
/// Where powered descent starts: this far uprange (east) of the computer's site, degrees of
/// arc.
pub const PDI_ARC_DEG: f64 = 15.4867;
/// How far the computer's site (P64's target, on West crater's near rim) lies short of where
/// Eagle came down: Armstrong flew on past the crater, m.
pub const LONG_M: f64 = 430.0;
/// West crater's middle, past the computer's site, m; its width.
pub const WEST_CRATER_M: f64 = 50.0;
pub const WEST_CRATER_WIDTH_M: f64 = 190.0;
/// The way Eagle flew over the ground, degrees from north: due west.
pub const HEADING_DEG: f64 = 270.0;
/// The engine comes off its fixed full throttle when the law asks for less than this.
pub const THROTTLE_DOWN_BELOW: f64 = 0.57;
/// The landing phase takes over below this height over the ground.
pub const P66_BELOW_M: f64 = 152.4;
/// The pilot leans the lander no more than this off upright in the landing phase.
const P66_TILT_MAX_DEG: f64 = 20.0;

/// The law's time to go: the downrange jerk at the target equal to `t.jerk_z`, by Newton's
/// method from `guess`.
pub fn time_to_go(r: DVec3, v: DVec3, t: &Target, guess: f64) -> f64 {
    let f = |tau: f64| {
        let e = v.z - t.v.z + t.a.z * tau;
        let d = r.z - t.r.z + t.v.z * tau - 0.5 * t.a.z * tau * tau;
        -6.0 * e / (tau * tau) - 24.0 * d / (tau * tau * tau) - t.jerk_z
    };
    let mut tau = guess.max(1.0);
    for _ in 0..30 {
        let h = 1e-3 * tau.max(1.0);
        let fp = (f(tau + h) - f(tau - h)) / (2.0 * h);
        if fp == 0.0 || !fp.is_finite() {
            break;
        }
        let step = (f(tau) / fp).clamp(-0.5 * tau, 0.5 * tau);
        tau = (tau - step).max(1.0);
        if step.abs() < 1e-4 {
            break;
        }
    }
    tau
}

/// The law's acceleration now (guidance frame), `tau` seconds from the target.
pub fn descent_acceleration(r: DVec3, v: DVec3, t: &Target, tau: f64) -> DVec3 {
    let e = v - t.v + t.a * tau;
    let d = r - t.r + t.v * tau - t.a * (0.5 * tau * tau);
    t.a - e * (6.0 / tau) - d * (12.0 / (tau * tau))
}

/// A table's value at `x` (straight lines between its points, held past its ends).
pub fn lerp_table(table: &[(f64, f64)], x: f64) -> f64 {
    let Some(first) = table.first() else {
        return 0.0;
    };
    if x <= first.0 {
        return first.1;
    }
    for w in table.windows(2) {
        let (a, b) = (w[0], w[1]);
        if x <= b.0 {
            return a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0).max(1e-9);
        }
    }
    table.last().map_or(0.0, |l| l.1)
}

/// Powered descent initiation's time on the space clock.
pub fn pdi_t() -> f64 {
    let (y, mo, d, h, mi) = a11::LAUNCH_UTC;
    clock_at(y, mo, d, h, mi, 0.0) + a11::PDI_S
}

/// Where the landing is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LmPhase {
    /// Powered descent's first half minute at ten per cent, then the braking phase.
    #[default]
    Braking,
    Approach,
    Landing,
    /// The probes touched: the engine stops in a moment.
    Contact,
    /// Standing on its legs.
    Down,
    /// Hit the ground hard or ran dry.
    Failed,
}

/// Half a second of the descent, for charts and tests.
#[derive(Debug, Clone, Copy, Default)]
pub struct LmSample {
    /// Seconds from powered descent initiation.
    pub t: f64,
    /// Over the site's level, m; downrange to go to the computer's site, m.
    pub altitude_m: f64,
    pub to_go_m: f64,
    /// Against the ground: forward and up, m/s.
    pub forward_mps: f64,
    pub climb_mps: f64,
    pub throttle: f64,
    pub propellant_kg: f64,
    /// The thrust axis's lean back off upright, degrees.
    pub pitch_deg: f64,
    pub phase: u8,
}

/// Flies an [`lm_design`] lander from powered descent to the ground (see [`spawn_at_pdi`]).
#[derive(Component, Debug, Clone)]
pub struct LunarLanding {
    pub phase: LmPhase,
    /// Seconds since powered descent initiation.
    pub t: f64,
    pub events: Vec<(f64, String)>,
    pub notes: Vec<(f64, String)>,
    pub log: Vec<LmSample>,
    /// The computer's site and where the commander lands (Moon axes, unit), and the way the
    /// approach runs over the ground (Moon axes, horizontal at the site).
    pub auto_site: DVec3,
    pub landing_site: DVec3,
    pub track: DVec3,
    /// The site's height over the mean radius, m.
    pub site_height_m: f64,
    /// Law's time to go, s.
    pub tau: f64,
    /// On the fixed full throttle.
    pub fixed: bool,
    /// At high gate and at P66: time, height, forward and climb speeds, distance to go.
    pub high_gate: (f64, f64, f64, f64, f64),
    pub low_gate: (f64, f64, f64, f64, f64),
    /// The touchdown: down and sideways speeds, m/s; the probe contact and engine stop times;
    /// where it stands against Tranquility Base, m; propellant left, kg.
    pub touchdown: (f64, f64),
    pub contact_t: f64,
    pub stop_t: f64,
    pub miss_m: f64,
    pub propellant_left_kg: f64,
    pub peak_tilt_deg: f64,
    next_log: f64,
    p66_t0: f64,
}

impl LunarLanding {
    pub fn new(auto_site: DVec3, track: DVec3) -> Self {
        let landing_site = (auto_site + track * (LONG_M / 1_735_000.0)).normalize();
        Self {
            phase: LmPhase::Braking,
            t: 0.0,
            events: Vec::new(),
            notes: Vec::new(),
            log: Vec::new(),
            auto_site,
            landing_site,
            track,
            site_height_m: a11::SITE_HEIGHT_M,
            tau: 600.0,
            fixed: false,
            high_gate: (0.0, 0.0, 0.0, 0.0, 0.0),
            low_gate: (0.0, 0.0, 0.0, 0.0, 0.0),
            touchdown: (0.0, 0.0),
            contact_t: 0.0,
            stop_t: 0.0,
            miss_m: 0.0,
            propellant_left_kg: 0.0,
            peak_tilt_deg: 0.0,
            next_log: 0.0,
            p66_t0: 0.0,
        }
    }

    pub fn event(&mut self, t: f64, what: &str) {
        self.events.push((t, what.into()));
    }

    pub fn note(&mut self, t: f64, what: String) {
        engine::core::log::info!("eagle: {} ({t:6.1} s)  {what}", clock_text(a11::PDI_S + t));
        self.notes.push((t, what));
    }

    pub fn at(&self, what: &str) -> Option<f64> {
        self.events.iter().find(|(_, w)| w == what).map(|(t, _)| *t)
    }
}

/// Ground elapsed time as h:mm:ss.
pub fn clock_text(s: f64) -> String {
    let s = s.max(0.0);
    let h = (s / 3_600.0).floor();
    let m = ((s - h * 3_600.0) / 60.0).floor();
    let sec = s - h * 3_600.0 - m * 60.0;
    format!("{h:.0}:{m:02.0}:{sec:02.0}")
}

/// The site Tranquility Base and, from it, where the computer aims (Moon axes, unit) and the
/// track over the ground, westward.
pub fn sites() -> (DVec3, DVec3, DVec3) {
    let (lat, lon) = a11::SITE;
    let base = dir_from_lat_lon(lat, lon);
    let east = DVec3::Y.cross(base).normalize();
    let north = base.cross(east);
    let h = HEADING_DEG.to_radians();
    let track = east * h.sin() + north * h.cos();
    let auto = (base - track * (LONG_M / (1_737_400.0 + a11::SITE_HEIGHT_M))).normalize();
    // Track again at the computer's site.
    let track = (track - auto * track.dot(auto)).normalize();
    (base, auto, track)
}

/// Puts an Eagle at powered descent initiation (the clock must read [`pdi_t`]): on its way
/// round the Moon at the low point of its descent orbit, [`PDI_ARC_DEG`] east of the site.
pub fn spawn_at_pdi(world: &mut World) -> Option<Entity> {
    let space = world.get_resource::<SpaceState>()?.clone();
    let moon = space.body("Moon")?.clone();
    let (_, auto, track) = sites();
    let arc = PDI_ARC_DEG.to_radians();
    let r_dir = auto * arc.cos() - track * arc.sin();
    let v_dir = auto * arc.sin() + track * arc.cos();
    let radius = a11::APOLLO_RADIUS_M + a11::PDI_ALTITUDE_M;
    let lat = r_dir.y.asin().to_degrees();
    let lon = r_dir.x.atan2(r_dir.z).to_degrees();
    let design = lm_design();
    let body = {
        let mut commands = world.commands();
        let s = spawn(&mut commands, &design, Transform::default());
        commands.entity(s.body).insert(SimulationFocus::default());
        s.body
    };
    world.flush();
    if travel_to(world, "Moon", lat, lon, radius - moon.radius_m).is_err() {
        world.despawn(body);
        return None;
    }
    // Inertial velocity in Moon axes: the descent orbit's speed at its low point.
    let v_inertial = v_dir * a11::PDI_SPEED_MPS;
    world.entity_mut(body).insert(PdiStart {
        v_moon_axes: v_inertial,
        r_moon_axes: r_dir * radius,
        steps: 0,
    });
    world
        .entity_mut(body)
        .insert(LunarLanding::new(auto, track));
    Some(body)
}

/// An Eagle placed at powered descent initiation, set moving once physics has its body.
#[derive(Component, Debug, Clone)]
pub struct PdiStart {
    /// Inertial velocity, Moon (body-fixed) axes, m/s.
    pub v_moon_axes: DVec3,
    /// Where its centre of mass starts, from the Moon's centre, Moon axes, m.
    pub r_moon_axes: DVec3,
    steps: u32,
}

/// Sets a [`PdiStart`] lander moving, its engine lit at ten per cent.
pub fn start_pdi(
    mut commands: Commands,
    space: Option<Res<SpaceState>>,
    gravity: Res<Gravity>,
    mut q: Query<(
        Entity,
        &mut PdiStart,
        &mut Transform,
        &mut Rocket,
        &mut VehicleControls,
        &RigidBody,
    )>,
) {
    let Some(space) = space.as_deref() else {
        return;
    };
    let Some(moon) = space.body("Moon") else {
        return;
    };
    for (e, mut s, mut tf, mut rocket, mut controls, rb) in &mut q {
        s.steps += 1;
        if s.steps < 4 {
            continue;
        }
        // Exactly on the descent orbit's low point (the trip lands the focus near it).
        let p = moon.world_position + moon.world_rotation * s.r_moon_axes;
        let v_inertial = moon.world_rotation * s.v_moon_axes;
        let v = v_inertial - gravity.frame_spin.as_dvec3().cross(p - gravity.frame_pivot);
        let up = (p - moon.world_position).normalize();
        // Engine against the way it flies (+Y back along the track), windows down.
        let back = -v_inertial.normalize();
        tf.rotation = Quat::from_rotation_arc(Vec3::Y, back.as_vec3());
        let z_now = tf.rotation * Vec3::Z;
        let want = (-up.as_vec3())
            .reject_from(back.as_vec3())
            .normalize_or(z_now);
        let turn = Quat::from_rotation_arc(z_now, want);
        tf.rotation = turn * tf.rotation;
        let com = rb.center_of_mass.unwrap_or(Vec3::ZERO);
        tf.translation = p - (tf.rotation * com).as_dvec3();
        rocket.stage();
        rocket.sas = false;
        controls.throttle = a11::DPS_MIN;
        commands
            .entity(e)
            .insert(Velocity {
                linear: v.as_vec3(),
                angular: Vec3::ZERO,
            })
            .remove::<PdiStart>();
    }
}

/// The foot pads, in the craft's own axes.
fn pads(rocket: &Rocket) -> Vec<Vec3> {
    rocket.feet(true).into_iter().map(|(p, _)| p).collect()
}

/// Height of a world point over the site's level (the sphere at the site's height), or the
/// world's ground straight under it near the surface.
fn height_over(ground: Option<&Ground>, center: DVec3, level_r: f64, p: DVec3) -> f64 {
    let up = (p - center).normalize();
    let sphere = (p - center).length() - level_r;
    match ground.and_then(|g| g.0.height(p)) {
        Some(g) if up.y > 0.999 && sphere < 5_000.0 => p.y - g,
        _ => sphere,
    }
}

type EagleItems<'a> = (
    &'a mut LunarLanding,
    &'a mut Rocket,
    &'a mut VehicleControls,
    &'a VehicleForces,
    &'a Transform,
);

/// Flies the descent (fixed step, with the vehicle controls).
pub fn fly_descent(
    space: Option<Res<SpaceState>>,
    gravity: Res<Gravity>,
    ground: Option<Res<Ground>>,
    mut q: Query<EagleItems, Without<PdiStart>>,
) {
    let Some(space) = space.as_deref() else {
        return;
    };
    let Some(moon) = space.body("Moon") else {
        return;
    };
    let spin_w = space.world_from_inertial.0 * moon.spin;
    for (mut m, mut rocket, mut controls, forces, tf) in &mut q {
        let m = &mut *m;
        let f = forces.frame;
        let dt = f.dt as f64;
        if dt <= 0.0 {
            continue;
        }
        // The clock runs on once she is down (for whatever times things after it).
        m.t += dt;
        if matches!(m.phase, LmPhase::Down | LmPhase::Failed) {
            continue;
        }
        let t = m.t;
        let center = moon.world_position;
        let rot = moon.world_rotation;
        let level_r = moon.radius_m + m.site_height_m;
        let com = f.com;
        let rc = com - center;
        // Against the ground (the Moon turning under it).
        let v = gravity.inertial_velocity(com, f.linear) - spin_w.cross(rc);
        let up_here = rc.normalize();
        // The guidance frame at the site flown to.
        let site_dir = if m.phase == LmPhase::Landing || m.phase == LmPhase::Contact {
            m.landing_site
        } else {
            m.auto_site
        };
        let x = rot * site_dir;
        let z = (rot * m.track - x * (rot * m.track).dot(x)).normalize();
        let y = x.cross(z);
        let site_w = center + x * level_r;
        let to_frame = |w: DVec3| DVec3::new(w.dot(x), w.dot(y), w.dot(z));
        let from_frame = |g: DVec3| x * g.x + y * g.y + z * g.z;
        let r_g = to_frame(com - site_w);
        let v_g = to_frame(v);
        // What the lander's own acceleration has to make up: gravity, and the turning frame's
        // Coriolis and centrifugal pulls.
        let g_eff = f.gravity.as_dvec3() - 2.0 * spin_w.cross(v) - spin_w.cross(spin_w.cross(rc));
        let mass = f.mass as f64;
        let fuel = rocket.propellant_kg(Propellant::Hypergolic) as f64
            - rocket
                .parts
                .iter()
                .filter(|&&i| rocket.design.parts[i].part == part::APS_TANKS)
                .map(|&i| rocket.fuel[i] as f64)
                .sum::<f64>();
        let thrust_max = a11::DPS_N as f64;
        let low_pad = pads(&rocket)
            .into_iter()
            .map(|p| tf.translation + (tf.rotation * p).as_dvec3())
            .map(|p| height_over(ground.as_deref(), center, level_r, p))
            .fold(f64::MAX, f64::min);
        let altitude = rc.length() - level_r;
        let climb = v.dot(up_here);
        let forward = (v - up_here * climb).length();
        let axis = (f.rotation * Vec3::Y).as_dvec3();
        let pitch = axis.angle_between(up_here).to_degrees();

        // The acceleration wanted (world), and whether it is flown on the fixed throttle.
        let mut want: Option<DVec3> = None;
        match m.phase {
            LmPhase::Braking | LmPhase::Approach => {
                let target = if m.phase == LmPhase::Braking {
                    &P63
                } else {
                    &P64
                };
                m.tau = time_to_go(r_g, v_g, target, m.tau - dt);
                if m.phase == LmPhase::Braking && m.tau < P63_END_S {
                    m.phase = LmPhase::Approach;
                    m.tau = 120.0;
                    m.high_gate = (t, altitude, forward, climb, -r_g.z);
                    m.event(t, "high gate");
                    m.note(
                        t,
                        format!(
                            "high gate: approach phase (P64), {altitude:.0} m up, {:.1} km to go, {forward:.0} m/s forward, {:.0} m/s down; {fuel:.0} kg of descent propellant",
                            -r_g.z / 1e3,
                            -climb
                        ),
                    );
                    m.tau = time_to_go(r_g, v_g, &P64, m.tau);
                }
                if m.phase == LmPhase::Approach && low_pad < P66_BELOW_M {
                    m.phase = LmPhase::Landing;
                    m.p66_t0 = t;
                    m.low_gate = (t, low_pad, forward, climb, -r_g.z);
                    m.event(t, "P66");
                    m.note(
                        t,
                        format!(
                            "landing phase (P66) at {low_pad:.0} m: the commander flies the rate of descent, on past West crater; {forward:.1} m/s forward, {:.1} m/s down, {:.0} m short of the computer's site",
                            -climb, -r_g.z
                        ),
                    );
                } else {
                    let target = if m.phase == LmPhase::Braking {
                        &P63
                    } else {
                        &P64
                    };
                    want = Some(from_frame(descent_acceleration(r_g, v_g, target, m.tau)));
                }
            }
            _ => {}
        }
        if m.phase == LmPhase::Landing {
            // Aldrin's calls: the height wanted now, and the forward speed toward the spot.
            let tp = t - m.p66_t0;
            let ft = |x: f64| x * FT;
            let h_want = ft(lerp_table(&a11::P66_HEIGHTS, tp));
            let h_next = ft(lerp_table(&a11::P66_HEIGHTS, tp + 1.0));
            let sink_want = (h_next - h_want) + 0.35 * (h_want - low_pad);
            let climb_want = sink_want.clamp(-8.0, 1.0);
            let to_spot = {
                let d = -DVec3::new(0.0, r_g.y, r_g.z);
                from_frame(d)
            };
            let dist = to_spot.length();
            let speed_want = ft(lerp_table(&a11::P66_SPEEDS, tp)).min((0.6 * dist).sqrt() * 1.0);
            let horiz_v = v - up_here * climb;
            let v_want = to_spot.normalize_or(z) * speed_want;
            let a_h = ((v_want - horiz_v) * 0.5).clamp_length_max(1.2);
            let a_v = up_here * ((climb_want - climb) * 1.2);
            want = Some(a_h + a_v);
            if low_pad < a11::PROBE_M as f64 {
                m.phase = LmPhase::Contact;
                m.contact_t = t;
                m.event(t, "contact light");
                m.note(
                    t,
                    format!(
                        "contact light: the probes touch, {:.2} m/s down, {:.2} m/s across; {fuel:.0} kg of descent propellant left",
                        -climb, forward
                    ),
                );
            }
        }
        if m.phase == LmPhase::Contact {
            if t - m.contact_t < a11::ENGINE_STOP_S - a11::CONTACT_S {
                // Hold it as it was, settling at the same slow rate.
                let a_v = up_here * ((-0.5 - climb) * 1.2);
                let horiz_v = v - up_here * climb;
                want = Some(a_v - horiz_v * 0.5);
            } else {
                if m.stop_t == 0.0 {
                    m.stop_t = t;
                    m.event(t, "engine stop");
                    m.note(t, format!("engine stop, {low_pad:.2} m over the ground"));
                    m.propellant_left_kg = fuel;
                }
                controls.throttle = 0.0;
                rocket.steer = Steer::Point {
                    direction: up_here.as_vec3(),
                    up: (f.rotation * Vec3::Z)
                        .reject_from(up_here.as_vec3())
                        .normalize_or(Vec3::X),
                };
                let still = v.length() < 0.05 && t - m.stop_t > 3.0;
                if low_pad < 0.3 && m.touchdown == (0.0, 0.0) {
                    m.touchdown = (-climb, forward);
                }
                if still {
                    m.phase = LmPhase::Down;
                    let here = (rot.inverse() * rc).normalize();
                    let (base, ..) = sites();
                    m.miss_m = here.angle_between(base) * level_r;
                    m.event(t, "down");
                    m.note(
                        t,
                        format!(
                            "Tranquility Base here, the Eagle has landed: {:.0} m from where Eagle stood, tilted {pitch:.1}°",
                            m.miss_m
                        ),
                    );
                }
            }
        }

        if let Some(a) = want {
            let thrust_acc = a - g_eff;
            let mut dir = thrust_acc.normalize_or(up_here);
            if m.phase == LmPhase::Landing || m.phase == LmPhase::Contact {
                let lean = dir.angle_between(up_here);
                let max = P66_TILT_MAX_DEG.to_radians();
                if lean > max {
                    let side = (dir - up_here * dir.dot(up_here)).normalize_or(z);
                    dir = up_here * max.cos() + side * max.sin();
                }
            }
            let need = mass * thrust_acc.dot(dir).max(0.0) / thrust_max;
            let tsec = t;
            let throttle = if tsec < a11::TRIM_S {
                a11::DPS_MIN as f64
            } else {
                if !m.fixed && m.at("throttle-down").is_none() {
                    m.fixed = true;
                    m.event(t, "full throttle");
                }
                if m.fixed && need < THROTTLE_DOWN_BELOW {
                    m.fixed = false;
                    m.event(t, "throttle-down");
                    m.note(
                        t,
                        format!(
                            "throttle-down: guidance asks for {:.0} %, the engine leaves its fixed full throttle; {altitude:.0} m up",
                            need * 100.0
                        ),
                    );
                }
                if m.fixed {
                    1.0
                } else {
                    need.clamp(a11::DPS_MIN as f64, a11::DPS_CONTINUOUS_MAX as f64)
                }
            };
            controls.throttle = throttle as f32;
            // Windows down until the yaw (the crew sighting landmarks), then up, so the
            // landing radar sees the ground; the windows forward once upright.
            let yawed = a11::PDI_S + t >= a11::YAW_S;
            if yawed && m.at("windows up").is_none() {
                m.event(t, "windows up");
                m.note(
                    t,
                    "yaw to windows up: the landing radar looks at the ground".into(),
                );
            }
            let hint = if yawed { x + z * 0.6 } else { -x + z * 0.05 };
            let up_hint = (hint - dir * hint.dot(dir)).normalize_or(z);
            // In the trim half minute the engine burns along the way it is pointed, against
            // the flight.
            let dir = if tsec < a11::TRIM_S {
                -(v + spin_w.cross(rc)).normalize()
            } else {
                dir
            };
            rocket.steer = Steer::Point {
                direction: dir.as_vec3(),
                up: up_hint.as_vec3(),
            };
            rocket.max_rate_deg_s = 6.0;
        }
        if m.phase != LmPhase::Contact && m.phase != LmPhase::Down && fuel <= 1.0 {
            m.phase = LmPhase::Failed;
            m.note(t, "out of descent propellant".into());
        }
        m.peak_tilt_deg = if matches!(m.phase, LmPhase::Landing) {
            m.peak_tilt_deg.max(pitch)
        } else {
            m.peak_tilt_deg
        };
        if t >= m.next_log {
            m.next_log = t + 0.5;
            m.log.push(LmSample {
                t,
                altitude_m: altitude,
                to_go_m: -r_g.z,
                forward_mps: forward,
                climb_mps: climb,
                throttle: controls.throttle as f64,
                propellant_kg: fuel,
                pitch_deg: pitch,
                phase: m.phase as u8,
            });
        }
    }
}

/// The plain of Tranquility as a flat slab under the landing site, for a simulation with no
/// terrain (tests and proof runs).
#[derive(Component, Debug, Clone, Copy)]
pub struct LunarPlain;

const PLAIN_HALF_M: f32 = 2_000.0;

#[allow(clippy::type_complexity)]
fn keep_plain(
    mut commands: Commands,
    space: Option<Res<SpaceState>>,
    mut plains: Query<&mut Transform, With<LunarPlain>>,
    landers: Query<(), Or<(With<LunarLanding>, With<LunarAscent>)>>,
) {
    let Some(moon) = space.as_ref().and_then(|s| s.body("Moon")) else {
        return;
    };
    if landers.is_empty() {
        return;
    }
    if plains.is_empty() {
        commands.spawn((
            Transform::default(),
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(PLAIN_HALF_M, 1.0, PLAIN_HALF_M)),
            LunarPlain,
        ));
        return;
    }
    let (base, auto, _) = sites();
    let mid = (base + auto).normalize();
    for mut tf in &mut plains {
        let up = moon.world_rotation * mid;
        tf.translation = moon.world_position + up * (moon.radius_m + a11::SITE_HEIGHT_M - 1.0);
        tf.rotation = Quat::from_rotation_arc(Vec3::Y, up.as_vec3());
    }
}

/// A flat slab under the landing site for simulations with no terrain.
pub struct LunarPlainPlugin;

impl Plugin for LunarPlainPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, keep_plain);
    }
}

/// The descent's systems.
pub struct ApolloPlugin;

impl Plugin for ApolloPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            (
                start_pdi.before(engine_vehicles::VehicleSet::Controls),
                fly_descent
                    .in_set(engine_vehicles::VehicleSet::Controls)
                    .after(engine_vehicles::chassis::prepare_frames),
            ),
        );
    }
}

/// The time on the space clock at a ground elapsed time.
pub fn clock_at_get(get_s: f64) -> f64 {
    let (y, mo, d, h, mi) = a11::LAUNCH_UTC;
    clock_at(y, mo, d, h, mi, 0.0) + get_s
}

/// Seconds of the space clock to ground elapsed time.
pub fn get_at(clock: &SpaceClock) -> f64 {
    let (y, mo, d, h, mi) = a11::LAUNCH_UTC;
    clock.seconds - clock_at(y, mo, d, h, mi, 0.0)
}

// ---------------------------------------------------------------- back up to Columbia

/// What Apollo 11 flew from the Moon back to the command module (SP-4029).
pub mod a11_up {
    use super::{FT, NMI, get};

    /// Liftoff from Tranquility Base, 124:22:00.79; the ascent engine's cut-off 434.88 s on,
    /// 10.0 nmi up at 5,537.9 ft/s in a 48.0 × 9.4 nmi orbit, 6,070.1 ft/s given.
    pub const LIFTOFF_S: f64 = get(124, 22, 0.79);
    pub const ASCENT_BURN_S: f64 = 434.88;
    pub const INSERTION_ALTITUDE_M: f64 = 10.0 * NMI;
    pub const INSERTION_SPEED_MPS: f64 = 5_537.9 * FT;
    pub const INSERTION_APOLUNE_M: f64 = 48.0 * NMI;
    pub const INSERTION_PERILUNE_M: f64 = 9.4 * NMI;
    pub const ASCENT_DV_MPS: f64 = 6_070.1 * FT;
    /// The ascent's aim (P12): 60,000 ft up, climbing at 32 ft/s, 5,535 ft/s across the
    /// ground; ten seconds straight up first, clear of the descent stage.
    pub const AIM_ALTITUDE_M: f64 = 60_000.0 * FT;
    pub const AIM_CLIMB_MPS: f64 = 32.0 * FT;
    pub const AIM_SPEED_MPS: f64 = 5_534.9 * FT;
    pub const VERTICAL_S: f64 = 10.0;
    /// The coelliptic sequence on the thrusters: concentric sequence initiation (CSI) at
    /// 125:19:35, constant delta height (CDH) at 126:17:49.6, terminal phase initiation
    /// (TPI) at 127:03:51.8 with Columbia 26.6° over the horizon ahead, two corrections, and
    /// braking from 127:36:57; docked at 128:03:00.
    pub const CSI_S: f64 = get(125, 19, 35.0);
    pub const CSI_DV_MPS: f64 = 51.5 * FT;
    pub const CDH_S: f64 = get(126, 17, 49.6);
    pub const CDH_DV_MPS: f64 = 19.9 * FT;
    pub const TPI_S: f64 = get(127, 3, 51.8);
    pub const TPI_DV_MPS: f64 = 25.3 * FT;
    pub const TPI_ELEVATION_DEG: f64 = 26.6;
    /// The transfer from TPI covers 130° of Columbia's orbit.
    pub const TRANSFER_DEG: f64 = 130.0;
    pub const MCC1_S: f64 = get(127, 18, 30.8);
    pub const MCC1_DV_MPS: f64 = 1.0 * FT;
    pub const MCC2_S: f64 = get(127, 33, 30.8);
    pub const MCC2_DV_MPS: f64 = 1.5 * FT;
    pub const BRAKING_S: f64 = get(127, 36, 57.3);
    pub const BRAKING_DV_MPS: f64 = 31.4 * FT;
    pub const DOCKED_S: f64 = get(128, 3, 0.0);
    /// Columbia's orbit then: 62.6 × 56.8 nmi; the coelliptic orbit 15 nmi under it.
    pub const CSM_HIGH_M: f64 = 62.6 * NMI;
    pub const CSM_LOW_M: f64 = 56.8 * NMI;
    pub const DELTA_H_M: f64 = 15.0 * NMI;
    /// Where Columbia's low point lay, degrees round from the site (ahead positive): chosen
    /// so the coelliptic orbit after CDH sits Apollo 11's 15 nmi under it.
    pub const CSM_PERI_DEG: f64 = 125.0;
    /// The command and service module's mass then, kg.
    pub const CSM_KG: f32 = 16_520.0;
}

/// Columbia's parts.
pub mod csm_part {
    pub const CM: u32 = 0;
    pub const SM: u32 = 1;
    pub const SPS: u32 = 2;
    pub const PROBE: u32 = 3;
}

/// Columbia in lunar orbit, 16.5 t: the command module (the root) with the docking probe on
/// its nose, the service module and its engine. Only the docking needs it to fly; its looks
/// are drawn over these parts.
pub fn csm_design() -> RocketDesign {
    use csm_part::*;
    let cm = |p: PartSpec| PartSpec {
        catalog: p.catalog.replace("lm:", "csm:"),
        ..p
    };
    let mut parts = Vec::new();
    let mut c = at(
        cm(spec(
            CM,
            "Command module Columbia",
            "cm",
            PartKind::Command,
            None,
        )),
        [0.0, 8.6, 0.0],
        1.96,
        3.2,
        5_560.0,
    );
    c.top_radius_m = 0.4;
    c.wheel = Some(engine_vehicles::rocket::ReactionWheelSpec { torque_nm: 2_000.0 });
    parts.push(c);
    let mut s = at(
        cm(spec(SM, "Service module", "sm", PartKind::Tank, Some(CM))),
        [0.0, 3.7, 0.0],
        1.96,
        7.5,
        6_100.0,
    );
    s.tank = Some(TankSpec::full(Propellant::Hypergolic, 4_400.0));
    s.rcs = Some(RcsSpec {
        thrust_n: 445.0,
        nozzles: 16,
        isp_s: 290.0,
        propellant: Propellant::Hypergolic,
    });
    parts.push(s);
    let mut e = at(
        cm(spec(
            SPS,
            "Service propulsion engine",
            "sps",
            PartKind::Engine,
            Some(SM),
        )),
        [0.0, -0.9, 0.0],
        1.25,
        2.8,
        300.0,
    );
    e.engine = Some(EngineSpec {
        thrust_vac_n: 91_190.0,
        thrust_sl_n: 50_000.0,
        isp_vac_s: 314.0,
        isp_sl_s: 200.0,
        gimbal_deg: 6.0,
        throttle_min: 1.0,
        propellant: Propellant::Hypergolic,
        ignitions: 36,
        spool_s: 0.5,
        axis: Vec3::Y,
        nozzle_radius_m: 1.25,
        nozzles: Vec::new(),
    });
    parts.push(e);
    let mut p = at(
        spec(PROBE, "Docking probe", "", PartKind::Structure, Some(CM)),
        [0.0, 10.35, 0.0],
        0.45,
        0.3,
        60.0,
    );
    p.catalog = engine_vehicles::rocket::docking::PORT_CATALOG.into();
    parts.push(p);
    RocketDesign {
        name: "Apollo 11 command and service module Columbia".into(),
        parts,
        stages: Vec::new(),
    }
}

/// The ascent's steering (P12, Apollo's explicit ascent guidance): the thrust direction
/// (Moon-centred inertial axes) that brings the radius and climb rate to the aim together
/// as the horizontal speed reaches its own, the climb's acceleration a straight line in
/// time; whatever thrust is left goes along the flight, and the plane is steered onto
/// Columbia's. `n` is that plane's normal. Returns the direction, the time to go and whether
/// the horizontal speed is there (cut-off).
pub fn p12(
    r: DVec3,
    v: DVec3,
    mu: f64,
    n: DVec3,
    accel: f64,
    ve: f64,
    tau_floor: f64,
) -> (DVec3, f64, bool) {
    use a11_up::*;
    let up = r.normalize();
    let d = n.cross(up).normalize();
    let rad = r.length();
    let climb = v.dot(up);
    let vh = v.dot(d);
    let vc = v.dot(n);
    let y = r.dot(n);
    let r_aim = a11::APOLLO_RADIUS_M + AIM_ALTITUDE_M;
    let dv_go = ((AIM_SPEED_MPS - vh).powi(2) + (AIM_CLIMB_MPS - climb).powi(2) + vc * vc).sqrt();
    // Time to go on the rocket equation (thrust steady, mass falling).
    let m_over_mdot = ve / accel.max(1e-6);
    let tau = (m_over_mdot * (1.0 - (-dv_go / ve).exp())).max(tau_floor);
    let dr = r_aim - rad - climb * tau;
    let dvr = AIM_CLIMB_MPS - climb;
    let a_r = 6.0 * dr / (tau * tau) - 2.0 * dvr / tau + mu / (rad * rad) - vh * vh / rad;
    let a_c = 6.0 * (-y - vc * tau) / (tau * tau) + 2.0 * vc / tau;
    let a_r = a_r.clamp(-0.6 * accel, 0.9 * accel);
    let a_c = a_c.clamp(-0.2 * accel, 0.2 * accel);
    let a_h = (accel * accel - a_r * a_r - a_c * a_c).max(0.0).sqrt();
    let dir = (up * a_r + n * a_c + d * a_h).normalize_or(up);
    (dir, tau, vh >= AIM_SPEED_MPS)
}

/// The ascent flown ahead on a point mass (two-body, from the surface): where and when it
/// reaches orbit, for planning the rendezvous before liftoff. `r0`/`v0` Moon-centred
/// inertial, `n` Columbia's plane normal. Returns the state at cut-off and the burn time.
pub fn predict_ascent(r0: DVec3, v0: DVec3, mu: f64, n: DVec3, mass0: f64) -> (DVec3, DVec3, f64) {
    let thrust = a11::APS_N as f64;
    let ve = a11::APS_ISP_S as f64 * 9.806_65;
    let mdot = thrust / ve;
    let (mut r, mut v, mut m, mut t) = (r0, v0, mass0, 0.0);
    let dt = 0.1;
    while t < 900.0 {
        let accel = thrust / m;
        let up = r.normalize();
        let dir = if t < a11_up::VERTICAL_S {
            up
        } else {
            let (d, _, done) = p12(r, v, mu, n, accel, ve, 8.0);
            if done {
                break;
            }
            d
        };
        let g = -r * (mu / r.length().powi(3));
        let a = dir * accel + g;
        // Midpoint step.
        let rm = r + v * (0.5 * dt);
        let vm = v + a * (0.5 * dt);
        let gm = -rm * (mu / rm.length().powi(3));
        r += vm * dt;
        v += (dir * accel + gm) * dt;
        m -= mdot * dt;
        t += dt;
    }
    (r, v, t)
}

/// Coasts a Moon-centred state by `dt` on its conic.
fn coast(mu: f64, s: (DVec3, DVec3), dt: f64) -> (DVec3, DVec3) {
    engine_space::Conic::new(s.0, s.1, mu, 0.0).state_at(dt)
}

/// The velocity change at `lm` that makes its orbit coelliptic with `csm`'s (Moon-centred,
/// both now): its line of apsides along Columbia's and its height under Columbia's the same
/// all the way round (constant delta height).
pub fn coelliptic(mu: f64, lm: (DVec3, DVec3), csm: (DVec3, DVec3)) -> DVec3 {
    let c = engine_space::Conic::new(csm.0, csm.1, mu, 0.0);
    let h = csm.0.cross(csm.1).normalize();
    let ev =
        (csm.0 * (csm.1.length_squared() - mu / csm.0.length()) - csm.1 * csm.0.dot(csm.1)) / mu;
    let e_c = ev.length();
    let e_dir = if e_c > 1e-9 {
        ev / e_c
    } else {
        csm.0.normalize()
    };
    let rl = lm.0;
    let rhat = rl.normalize();
    let theta = e_dir.cross(rhat).dot(h).atan2(e_dir.dot(rhat));
    let (rp, ra) = (c.periapsis(), c.apoapsis());
    let p_c = 0.5 * (rp + ra) * (1.0 - e_c * e_c);
    let r_c = p_c / (1.0 + e_c * theta.cos());
    let dh = r_c - rl.length();
    let (rp_l, ra_l) = (rp - dh, ra - dh);
    let e_l = (ra_l - rp_l) / (ra_l + rp_l);
    let p_l = 0.5 * (rp_l + ra_l) * (1.0 - e_l * e_l);
    let k = (mu / p_l).sqrt();
    let v_new = rhat * (k * e_l * theta.sin()) + h.cross(rhat) * (k * (1.0 + e_l * theta.cos()));
    v_new - lm.1
}

/// Columbia's elevation seen from the lander, over its local horizontal, degrees.
pub fn elevation_deg(lm: DVec3, csm: DVec3) -> f64 {
    let d = csm - lm;
    (d.dot(lm.normalize()) / d.length()).asin().to_degrees()
}

/// The coelliptic sequence planned from one moment: the lander's and Columbia's states
/// (Moon-centred), and when (seconds on) CSI fires and how big. What comes of it: CDH's time
/// and velocity change, and when Columbia stands at TPI's elevation (all seconds on).
#[derive(Debug, Clone, Copy)]
pub struct Sequence {
    pub csi_dv: DVec3,
    pub cdh_t: f64,
    pub cdh_dv: DVec3,
    pub tpi_t: f64,
}

pub fn plan_sequence(
    mu: f64,
    lm: (DVec3, DVec3),
    csm: (DVec3, DVec3),
    csi_t: f64,
    csi_ms: f64,
) -> Option<Sequence> {
    let at_csi = coast(mu, lm, csi_t);
    let h = csm.0.cross(csm.1).normalize();
    let along = h.cross(at_csi.0.normalize());
    let csi_dv = along * csi_ms;
    let after = (at_csi.0, at_csi.1 + csi_dv);
    // Half a turn on: CSI is made at the high point, CDH at the low point after it.
    let half = 0.5
        * engine_space::Conic::new(after.0, after.1, mu, 0.0)
            .period()
            .unwrap_or(7_000.0);
    let cdh_t = csi_t + half;
    let at_cdh = coast(mu, after, cdh_t - csi_t);
    let csm_cdh = coast(mu, csm, cdh_t);
    let cdh_dv = coelliptic(mu, at_cdh, csm_cdh);
    let co = (at_cdh.0, at_cdh.1 + cdh_dv);
    // Columbia rising to TPI's elevation ahead.
    let el = |t: f64| {
        let (l, _) = coast(mu, co, t - cdh_t);
        let (c, _) = coast(mu, csm, t);
        elevation_deg(l, c) - a11_up::TPI_ELEVATION_DEG
    };
    let mut t = cdh_t + 300.0;
    let mut prev = el(t);
    while t < cdh_t + 10_000.0 {
        let t2 = t + 20.0;
        let e2 = el(t2);
        if prev < 0.0 && e2 >= 0.0 {
            let (mut a, mut b) = (t, t2);
            for _ in 0..40 {
                let m = 0.5 * (a + b);
                if el(m) < 0.0 {
                    a = m;
                } else {
                    b = m;
                }
            }
            return Some(Sequence {
                csi_dv,
                cdh_t,
                cdh_dv,
                tpi_t: 0.5 * (a + b),
            });
        }
        prev = e2;
        t = t2;
    }
    None
}

/// The size of CSI that puts TPI at `tpi_t` (seconds on), by the secant method from Apollo
/// 11's own CSI.
pub fn solve_csi(
    mu: f64,
    lm: (DVec3, DVec3),
    csm: (DVec3, DVec3),
    csi_t: f64,
    tpi_t: f64,
) -> Option<(f64, Sequence)> {
    let f = |dv: f64| plan_sequence(mu, lm, csm, csi_t, dv).map(|s| (s.tpi_t - tpi_t, s));
    let (mut x0, mut x1) = (a11_up::CSI_DV_MPS, a11_up::CSI_DV_MPS + 1.0);
    let (mut f0, _) = f(x0)?;
    for _ in 0..30 {
        let (f1, s1) = f(x1)?;
        if f1.abs() < 1.0 {
            return Some((x1, s1));
        }
        let step = f1 * (x1 - x0) / (f1 - f0);
        if !step.is_finite() {
            return None;
        }
        x0 = x1;
        f0 = f1;
        x1 = (x1 - step.clamp(-10.0, 10.0)).clamp(0.0, 60.0);
    }
    None
}

/// Columbia's orbit at liftoff (Moon-centred inertial): 62.6 × 56.8 nmi in the plane through
/// the site and the westward track, its low point over the site, `u_deg` round from the site
/// (ahead positive).
pub fn csm_state(site: DVec3, track: DVec3, mu: f64, u_deg: f64) -> (DVec3, DVec3) {
    csm_state_peri(site, track, mu, u_deg, a11_up::CSM_PERI_DEG)
}

/// [`csm_state`] with the orbit's low point `peri_deg` round from the site (ahead positive).
pub fn csm_state_peri(
    site: DVec3,
    track: DVec3,
    mu: f64,
    u_deg: f64,
    peri_deg: f64,
) -> (DVec3, DVec3) {
    use a11_up::*;
    let x = site.normalize();
    let y = (track - x * track.dot(x)).normalize();
    let rp = a11::APOLLO_RADIUS_M + CSM_LOW_M;
    let ra = a11::APOLLO_RADIUS_M + CSM_HIGH_M;
    let e = (ra - rp) / (ra + rp);
    let p = 0.5 * (ra + rp) * (1.0 - e * e);
    let u = u_deg.to_radians();
    let nu = u - peri_deg.to_radians();
    let rad = p / (1.0 + e * nu.cos());
    let k = (mu / p).sqrt();
    let rhat = x * u.cos() + y * u.sin();
    let that = -x * u.sin() + y * u.cos();
    (
        rad * rhat,
        rhat * (k * e * nu.sin()) + that * (k * (1.0 + e * nu.cos())),
    )
}

/// The plan made before liftoff: where Columbia has to be for the sequence to run on Apollo
/// 11's times (CSI of its size at its time putting TPI at its time), from the ascent flown
/// ahead.
#[derive(Debug, Clone, Copy)]
pub struct LiftoffPlan {
    /// Columbia's angle round from the site at liftoff, degrees (ahead positive).
    pub csm_u_deg: f64,
    /// Predicted cut-off: seconds after liftoff, and the state then.
    pub burn_s: f64,
    pub insertion: (DVec3, DVec3),
}

/// See [`LiftoffPlan`]: `site_i` the site now (Moon-centred inertial), `spin` the Moon's
/// spin, `track` the westward way over the ground (inertial).
pub fn plan_liftoff(
    site_i: DVec3,
    track: DVec3,
    spin: DVec3,
    mu: f64,
    mass0: f64,
) -> Option<LiftoffPlan> {
    plan_liftoff_peri(site_i, track, spin, mu, mass0, a11_up::CSM_PERI_DEG)
}

/// [`plan_liftoff`] with Columbia's low point `peri_deg` round from the site.
pub fn plan_liftoff_peri(
    site_i: DVec3,
    track: DVec3,
    spin: DVec3,
    mu: f64,
    mass0: f64,
    peri_deg: f64,
) -> Option<LiftoffPlan> {
    let n = site_i.cross(track).normalize();
    let v0 = spin.cross(site_i);
    let (ri, vi, burn) = predict_ascent(site_i, v0, mu, n, mass0);
    let csi_t = a11_up::CSI_S - a11_up::LIFTOFF_S - burn;
    let tpi_want = a11_up::TPI_S - a11_up::LIFTOFF_S - burn;
    let miss = |u: f64| {
        let (cr, cv) = csm_state_peri(site_i, track, mu, u, peri_deg);
        // Columbia coasted to the lander's cut-off.
        let csm = coast(mu, (cr, cv), burn);
        plan_sequence(mu, (ri, vi), csm, csi_t, a11_up::CSI_DV_MPS).map(|s| s.tpi_t - tpi_want)
    };
    // Scan for the crossing, then bisect.
    let mut best: Option<(f64, f64)> = None;
    let mut prev: Option<(f64, f64)> = None;
    let mut u = -40.0;
    while u <= 120.0 {
        if let Some(m) = miss(u) {
            if let Some((pu, pm)) = prev
                && pm.signum() != m.signum()
                && (pm - m).abs() < 3_000.0
            {
                let (mut a, mut b, mut fa) = (pu, u, pm);
                for _ in 0..40 {
                    let mid = 0.5 * (a + b);
                    let Some(fm) = miss(mid) else { break };
                    if fm.signum() == fa.signum() {
                        a = mid;
                        fa = fm;
                    } else {
                        b = mid;
                    }
                }
                let at = 0.5 * (a + b);
                if best.is_none_or(|(bu, _)| at.abs() < bu.abs()) {
                    best = Some((at, 0.0));
                }
            }
            prev = Some((u, m));
        } else {
            prev = None;
        }
        u += 1.0;
    }
    best.map(|(u, _)| LiftoffPlan {
        csm_u_deg: u,
        burn_s: burn,
        insertion: (ri, vi),
    })
}

// ---------------------------------------------------------------- the flight back up

/// A body flown on its exact Kepler path round the Moon by the game while far from the
/// lander (physics rests regions far past the focus): Columbia until Eagle closes on it.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct OnMoonConic {
    /// Its centre of mass against the Moon's centre, inertial axes, space clock epoch.
    pub conic: engine_space::Conic,
}

#[allow(clippy::type_complexity)]
fn fly_on_moon_conics(
    clock: Res<SpaceClock>,
    space: Option<Res<SpaceState>>,
    gravity: Res<Gravity>,
    mut q: Query<(
        &OnMoonConic,
        Option<&engine_vehicles::rocket::rendezvous::HoldLvlh>,
        &mut RigidBody,
        &mut Rocket,
        &mut Transform,
        &mut Velocity,
    )>,
) {
    let Some(space) = space else {
        return;
    };
    let Some(moon) = space.body("Moon") else {
        return;
    };
    for (on, hold, mut rb, mut rocket, mut tf, mut vel) in &mut q {
        rocket.clamped = true;
        if rb.kind != engine::world::physics::BodyKind::Kinematic {
            rb.kind = engine::world::physics::BodyKind::Kinematic;
        }
        let (r, v) = on.conic.state_at(clock.seconds);
        let p = space.to_world(moon.inertial_position + r);
        let v_w = space.world_from_inertial.0 * v;
        let rot = match hold {
            Some(h) => {
                let up = (space.world_from_inertial.0 * r).normalize();
                let fwd = v_w.normalize();
                let fwd = (fwd - up * fwd.dot(up)).normalize();
                engine_vehicles::rocket::rendezvous::lvlh_attitude(
                    h.along,
                    h.up,
                    fwd.as_vec3(),
                    up.as_vec3(),
                )
            }
            None => tf.rotation,
        };
        let com = rb.center_of_mass.unwrap_or(Vec3::ZERO);
        tf.translation = p - (rot * com).as_dvec3();
        tf.rotation = rot;
        vel.linear = (v_w - gravity.frame_spin.as_dvec3().cross(p - gravity.frame_pivot)).as_vec3();
        vel.angular = Vec3::ZERO;
    }
}

/// Where the flight back up is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UpPhase {
    /// On the descent stage at Tranquility Base, waiting for the liftoff time.
    #[default]
    Surface,
    /// On the ascent engine (P12).
    Ascent,
    /// In orbit: the coelliptic sequence's burns on the thrusters.
    Coast,
    /// Braking and docking with Columbia.
    Approach,
    Docked,
    Failed,
}

/// A burn of the rendezvous.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UpBurn {
    #[default]
    Csi,
    Cdh,
    Tpi,
    Mcc1,
    Mcc2,
}

impl UpBurn {
    pub fn name(self) -> &'static str {
        match self {
            UpBurn::Csi => "CSI",
            UpBurn::Cdh => "CDH",
            UpBurn::Tpi => "TPI",
            UpBurn::Mcc1 => "MCC-1",
            UpBurn::Mcc2 => "MCC-2",
        }
    }

    /// Apollo 11's time for it and its size.
    pub fn apollo(self) -> (f64, f64) {
        use a11_up::*;
        match self {
            UpBurn::Csi => (CSI_S, CSI_DV_MPS),
            UpBurn::Cdh => (CDH_S, CDH_DV_MPS),
            UpBurn::Tpi => (TPI_S, TPI_DV_MPS),
            UpBurn::Mcc1 => (MCC1_S, MCC1_DV_MPS),
            UpBurn::Mcc2 => (MCC2_S, MCC2_DV_MPS),
        }
    }
}

/// What a burn did.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UpBurnRecord {
    pub burn: UpBurn,
    pub name: &'static str,
    /// Ground elapsed time at ignition and cut-off.
    pub ignite: f64,
    pub cutoff: f64,
    pub planned_ms: f64,
    pub flown_ms: f64,
    /// Distance to Columbia at ignition, m.
    pub range_m: f64,
}

/// The flight's state over time, for charts.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UpSample {
    /// Ground elapsed time.
    pub get: f64,
    /// Over Apollo's 1,738.09 km sphere, m.
    pub altitude_m: f64,
    /// Columbia's: height over the lander's, along ahead of it, across (see
    /// [`crate::rendezvous::relative`], from Columbia), m; and the distance.
    pub rel: DVec3,
    pub range_m: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct UpActive {
    burn: UpBurn,
    dv: DVec3,
    ignite_at: f64,
    lit: bool,
    cut: bool,
    cut_at: f64,
}

/// The flight from Tranquility Base back to Columbia (on an entity of its own: the lander is
/// gone once docked).
#[derive(Component, Debug, Clone, PartialEq)]
pub struct LunarAscent {
    pub lm: Entity,
    pub csm: Entity,
    pub csm_port: usize,
    pub phase: UpPhase,
    /// Space clock at ground elapsed time 0.
    pub epoch: f64,
    pub queue: Vec<(f64, UpBurn)>,
    active: Option<UpActive>,
    pub burns: Vec<UpBurnRecord>,
    pub events: Vec<(f64, String)>,
    pub notes: Vec<(f64, String)>,
    pub log: Vec<UpSample>,
    /// Insertion: ground elapsed time, height (Apollo's), speed, high and low points (Apollo's).
    pub insertion: (f64, f64, f64, f64, f64),
    pub liftoff_get: f64,
    pub docked_get: f64,
    /// TPI's aim point against Columbia (height, along) and when it is reached (GET).
    aim: DVec2,
    arrive_get: f64,
    pub next_at: f64,
    next_log: f64,
    /// The lander's propellant (ascent engine and thrusters) at liftoff, kg.
    pub propellant_at_liftoff: (f64, f64),
    /// Distance to Columbia now, m.
    pub range_m: f64,
}

impl LunarAscent {
    pub fn get(&self, clock: f64) -> f64 {
        clock - self.epoch
    }

    pub fn event(&mut self, get: f64, what: &str) {
        self.events.push((get, what.into()));
    }

    pub fn note(&mut self, get: f64, what: String) {
        engine::core::log::info!("eagle: {}  {what}", clock_text(get));
        self.notes.push((get, what));
    }

    pub fn at(&self, what: &str) -> Option<f64> {
        self.events.iter().find(|(_, w)| w == what).map(|(t, _)| *t)
    }

    pub fn burning(&self) -> Option<&'static str> {
        self.active
            .filter(|a| a.lit && !a.cut)
            .map(|a| a.burn.name())
    }
}

/// How far below Columbia TPI aims the lander's arrival, m: braking takes over before.
const TPI_AIM_BELOW_M: f64 = 100.0;
/// A burn is planned this long before its time, s.
const PLAN_AHEAD_S: f64 = 90.0;
/// Within this distance of the lander Columbia flies by physics, m.
const CSM_PHYSICS_NEAR_M: f64 = 8_000.0;

/// Moon-centred inertial position and velocity of a world point moving at `v` (world).
fn moon_state(space: &SpaceState, gravity: &Gravity, p: DVec3, v: Vec3) -> Option<(DVec3, DVec3)> {
    let moon = space.body("Moon")?;
    let r = space.to_inertial(p) - moon.inertial_position;
    let vi = space.world_from_inertial.0.inverse() * gravity.inertial_velocity(p, v);
    Some((r, vi))
}

/// Puts Eagle on its descent stage at Tranquility Base and Columbia overhead on the orbit
/// the plan made (the clock should read a little before liftoff). Returns the mission.
pub fn spawn_on_surface(world: &mut World) -> Option<Entity> {
    let space = world.get_resource::<SpaceState>()?.clone();
    let clock = world.resource::<SpaceClock>().seconds;
    let moon = space.body("Moon")?.clone();
    let (base, _, track_body) = sites();
    let epoch = clock_at_get(0.0);
    let to_liftoff = epoch + a11_up::LIFTOFF_S - clock;
    let turn = DQuat::from_axis_angle(
        moon.spin.normalize_or(DVec3::Y),
        moon.spin.length() * to_liftoff,
    );
    let level = moon.radius_m + a11::SITE_HEIGHT_M;
    let site_i = turn * (moon.orientation * base) * level;
    let track_i = turn * (moon.orientation * track_body);
    let mass0 = 4_885.0;
    let plan = plan_liftoff(site_i, track_i, moon.spin, moon.mu, mass0)?;
    let (cr, cv) = csm_state(site_i, track_i, moon.mu, plan.csm_u_deg);
    let csm_now = coast(moon.mu, (cr, cv), -to_liftoff);
    // Eagle: the descent stage as it stood after landing.
    let mut design = lm_design();
    for p in &mut design.parts {
        if p.part == part::DESCENT
            && let Some(t) = p.tank.as_mut()
        {
            t.loaded_kg = 480.0;
        }
    }
    let (lm, csm) = {
        let mut commands = world.commands();
        let l = spawn(&mut commands, &design, Transform::default());
        commands.entity(l.body).insert(SimulationFocus::default());
        let c = spawn(&mut commands, &csm_design(), Transform::default());
        commands.entity(c.body).insert((
            OnMoonConic {
                conic: engine_space::Conic::new(csm_now.0, csm_now.1, moon.mu, clock),
            },
            engine_vehicles::rocket::rendezvous::HoldLvlh {
                along: Vec3::Z,
                up: Vec3::NEG_Y,
            },
        ));
        (l.body, c.body)
    };
    world.flush();
    if let Some(mut r) = world.get_mut::<Rocket>(lm) {
        // The descent engine's press is spent: the next makes the ascent.
        r.next_stage = 1;
    }
    let (lat, lon) = a11::SITE;
    if travel_to(world, "Moon", lat, lon, a11::SITE_HEIGHT_M + 0.05).is_err() {
        return None;
    }
    // Stand her on her foot pads (travel put her centre at the ground).
    let low = world
        .get::<Rocket>(lm)
        .map(|r| pads(r).iter().map(|p| p.y).fold(0.0_f32, f32::min))
        .unwrap_or(0.0);
    if let (Some(moon_at), Some(mut tf)) = (
        world
            .get_resource::<SpaceState>()
            .and_then(|s| s.body("Moon").map(|b| b.world_position)),
        world.get_mut::<Transform>(lm),
    ) {
        // Upright on the radial (the trip turned her with the frame).
        let up = (tf.translation - moon_at).normalize();
        tf.translation += up * (0.02 - 0.05 - low as f64);
        let heading = tf.rotation * Vec3::Z;
        let upright = Quat::from_rotation_arc(Vec3::Y, up.as_vec3());
        let z_now = upright * Vec3::Z;
        let z_want = heading.reject_from(up.as_vec3()).normalize_or(z_now);
        let yaw = Quat::from_axis_angle(
            up.as_vec3(),
            z_now
                .cross(z_want)
                .dot(up.as_vec3())
                .atan2(z_now.dot(z_want)),
        );
        tf.rotation = (yaw * upright).normalize();
    }
    if let Some(mut v) = world.get_mut::<Velocity>(lm) {
        v.angular = Vec3::ZERO;
    }
    let csm_port = csm_design().slot(csm_part::PROBE)?;
    let mission = world
        .spawn(LunarAscent {
            lm,
            csm,
            csm_port,
            phase: UpPhase::Surface,
            epoch,
            queue: Vec::new(),
            active: None,
            burns: Vec::new(),
            events: Vec::new(),
            notes: Vec::new(),
            log: Vec::new(),
            insertion: (0.0, 0.0, 0.0, 0.0, 0.0),
            liftoff_get: 0.0,
            docked_get: 0.0,
            aim: DVec2::new(-TPI_AIM_BELOW_M, 0.0),
            arrive_get: 0.0,
            next_at: epoch + a11_up::LIFTOFF_S,
            next_log: 0.0,
            propellant_at_liftoff: (0.0, 0.0),
            range_m: f64::MAX,
        })
        .id();
    if let Some(mut m) = world.get_mut::<LunarAscent>(mission) {
        m.note(
            clock - epoch,
            format!(
                "Columbia {:.1}° {} of Tranquility Base at liftoff, as the plan has it; the climb flown ahead reaches orbit in {:.1} s",
                plan.csm_u_deg.abs(),
                if plan.csm_u_deg >= 0.0 { "west" } else { "east" },
                plan.burn_s
            ),
        );
    }
    Some(mission)
}

type ShipItems<'a> = (
    &'a mut Rocket,
    &'a mut VehicleControls,
    &'a VehicleForces,
    &'a Transform,
    &'a RigidBody,
);

/// Flies the ascent, the rendezvous burns and hands the last metres to the docking
/// guidance (fixed step, with the vehicle controls).
#[allow(clippy::too_many_arguments)]
#[allow(clippy::type_complexity)]
pub fn fly_up(
    mut commands: Commands,
    clock: Res<SpaceClock>,
    space: Option<Res<SpaceState>>,
    gravity: Res<Gravity>,
    mut missions: Query<&mut LunarAscent>,
    mut ships: Query<ShipItems, Without<OnMoonConic>>,
    csms: Query<(
        &Transform,
        &Velocity,
        &RigidBody,
        Option<&OnMoonConic>,
        Option<&engine_vehicles::rocket::docking::Docked>,
    )>,
) {
    let Some(space) = space.as_deref() else {
        return;
    };
    let Some(moon) = space.body("Moon") else {
        return;
    };
    let mu = moon.mu;
    let wfi = space.world_from_inertial.0;
    for mut m in &mut missions {
        let m = &mut *m;
        if matches!(m.phase, UpPhase::Docked | UpPhase::Failed) {
            continue;
        }
        let get = m.get(clock.seconds);
        // Columbia now (Moon-centred).
        let Ok((ctf, cvel, crb, on, docked)) = csms.get(m.csm) else {
            continue;
        };
        if docked.is_some() && m.phase == UpPhase::Approach {
            m.phase = UpPhase::Docked;
            m.docked_get = get;
            m.event(get, "docked");
            m.note(get, "hard dock: Eagle and Columbia joined".into());
            continue;
        }
        let csm = match on {
            Some(o) => o.conic.state_at(clock.seconds),
            None => {
                let p = ctf.translation
                    + (ctf.rotation * crb.center_of_mass.unwrap_or(Vec3::ZERO)).as_dvec3();
                let Some(s) = moon_state(space, &gravity, p, cvel.linear) else {
                    continue;
                };
                s
            }
        };
        let Ok((mut rocket, mut controls, forces, tf, _rb)) = ships.get_mut(m.lm) else {
            if m.phase == UpPhase::Approach {
                // Merged into Columbia.
                continue;
            }
            continue;
        };
        let f = forces.frame;
        let Some(lm) = moon_state(space, &gravity, f.com, f.linear) else {
            continue;
        };
        let range = (csm.0 - lm.0).length();
        m.range_m = range;
        let rel = crate::rendezvous::relative(lm, csm.0);
        if get >= m.next_log {
            m.next_log = get
                + if m.phase == UpPhase::Ascent {
                    2.0
                } else {
                    20.0
                };
            m.log.push(UpSample {
                get,
                altitude_m: lm.0.length() - a11::APOLLO_RADIUS_M,
                rel,
                range_m: range,
            });
        }
        // Columbia to physics once near.
        if on.is_some() && range < CSM_PHYSICS_NEAR_M {
            let csm_e = m.csm;
            commands.queue(move |world: &mut World| {
                let mut e = world.entity_mut(csm_e);
                if e.take::<OnMoonConic>().is_none() {
                    return;
                }
                if let Some(mut r) = e.get_mut::<Rocket>() {
                    r.clamped = false;
                }
                if let Some(mut rb) = e.get_mut::<RigidBody>() {
                    rb.kind = engine::world::physics::BodyKind::Dynamic;
                }
                // Physics rests bodies past its range from a focus: Columbia is one too
                // (second to Eagle) until they join.
                e.insert(SimulationFocus { priority: -1 });
            });
        }
        let mass = (f.mass as f64).max(1.0);
        match m.phase {
            UpPhase::Surface => {
                // Stand her upright on her pads until shortly before liftoff (the trip to
                // the Moon's frame turns everything with it the frame after it is made).
                if get < a11_up::LIFTOFF_S - 20.0 {
                    let up = (wfi * lm.0.normalize()).as_vec3();
                    let axis = f.rotation * Vec3::Y;
                    if axis.angle_between(up) > 0.002 {
                        let low = rocket
                            .design
                            .parts
                            .iter()
                            .filter_map(|p| {
                                p.legs
                                    .as_ref()
                                    .map(|l| (p.position + p.rotation * l.foot_m).y)
                            })
                            .fold(0.0_f32, f32::min);
                        let level = moon.radius_m + a11::SITE_HEIGHT_M;
                        let rot = (Quat::from_rotation_arc(axis, up) * f.rotation).normalize();
                        let origin =
                            moon.world_position + up.as_dvec3() * (level + 0.01 - low as f64);
                        commands.entity(m.lm).insert((
                            Transform {
                                translation: origin,
                                rotation: rot,
                                ..*tf
                            },
                            Velocity::default(),
                        ));
                    }
                }
                controls.throttle = 0.0;
                m.next_at = m.epoch + a11_up::LIFTOFF_S;
                if get >= a11_up::LIFTOFF_S {
                    rocket.stage();
                    rocket.sas = false;
                    controls.throttle = 1.0;
                    m.phase = UpPhase::Ascent;
                    m.liftoff_get = get;
                    m.propellant_at_liftoff = (
                        rocket.propellant_kg(Propellant::Hypergolic) as f64,
                        rocket.rcs_propellant_kg() as f64,
                    );
                    m.event(get, "liftoff");
                    m.note(
                        get,
                        format!(
                            "liftoff: the ascent engine lights, the descent stage stays behind as a launch pad; Columbia {:.0} km away",
                            range / 1e3
                        ),
                    );
                }
            }
            UpPhase::Ascent => {
                m.next_at = clock.seconds;
                let since = get - m.liftoff_get;
                let accel = rocket.telemetry.thrust_n.max(1.0) as f64 / mass;
                let ve = a11::APS_ISP_S as f64 * 9.806_65;
                let n = csm.0.cross(csm.1).normalize();
                let up = lm.0.normalize();
                let (dir, _, done) = if since < a11_up::VERTICAL_S {
                    (up, 0.0, false)
                } else {
                    p12(lm.0, lm.1, mu, n, accel.max(2.0), ve, 8.0)
                };
                let d = n.cross(up).normalize();
                rocket.steer = Steer::Point {
                    direction: (wfi * dir).as_vec3(),
                    up: (wfi * d).as_vec3(),
                };
                rocket.max_rate_deg_s = 12.0;
                controls.throttle = 1.0;
                if done && since > 60.0 {
                    controls.throttle = 0.0;
                    rocket.steer = Steer::Free;
                    let c = engine_space::Conic::new(lm.0, lm.1, mu, 0.0);
                    let nmi = |x: f64| (x - a11::APOLLO_RADIUS_M) / NMI;
                    m.insertion = (
                        get,
                        lm.0.length() - a11::APOLLO_RADIUS_M,
                        lm.1.length(),
                        c.apoapsis() - a11::APOLLO_RADIUS_M,
                        c.periapsis() - a11::APOLLO_RADIUS_M,
                    );
                    m.event(get, "insertion");
                    m.note(
                        get,
                        format!(
                            "orbit insertion after {:.1} s: {:.1} nmi up at {:.0} ft/s, {:.1} × {:.1} nmi; Columbia {:.0} km away",
                            since,
                            nmi(lm.0.length()),
                            lm.1.length() / FT,
                            nmi(c.apoapsis()),
                            nmi(c.periapsis()),
                            range / 1e3
                        ),
                    );
                    // The sequence from here, on Apollo 11's times.
                    let csi_t = a11_up::CSI_S - get;
                    match solve_csi(mu, lm, csm, csi_t, a11_up::TPI_S - get) {
                        Some((dv, s)) => {
                            m.queue = vec![
                                (a11_up::CSI_S, UpBurn::Csi),
                                (get + s.cdh_t, UpBurn::Cdh),
                                (get + s.tpi_t, UpBurn::Tpi),
                                (get + s.tpi_t + a11_up::MCC1_S - a11_up::TPI_S, UpBurn::Mcc1),
                                (get + s.tpi_t + a11_up::MCC2_S - a11_up::TPI_S, UpBurn::Mcc2),
                            ];
                            m.note(
                                get,
                                format!(
                                    "sequence planned: CSI {dv:.2} m/s at {}, CDH {:.2} m/s at {}, TPI at {}",
                                    clock_text(a11_up::CSI_S),
                                    s.cdh_dv.length(),
                                    clock_text(get + s.cdh_t),
                                    clock_text(get + s.tpi_t)
                                ),
                            );
                            m.phase = UpPhase::Coast;
                        }
                        None => {
                            m.phase = UpPhase::Failed;
                            m.note(get, "no rendezvous plan".into());
                        }
                    }
                }
            }
            UpPhase::Coast => {
                let push = rocket.rcs_push().0 as f64;
                if let Some(mut a) = m.active.take() {
                    let size = a.dv.length();
                    let dir = (wfi * a.dv).normalize_or(DVec3::Y);
                    let rec = m.burns.last_mut().expect("the burn's record");
                    let step = push / mass * f.dt as f64;
                    if a.lit {
                        rec.flown_ms += (rocket.telemetry.rcs_push_n as f64) / mass * f.dt as f64;
                    }
                    if a.lit && !a.cut && rec.flown_ms + 0.5 * step >= size {
                        a.cut = true;
                        a.cut_at = clock.seconds;
                        rec.cutoff = get;
                    }
                    rocket.steer = Steer::Point {
                        direction: dir.as_vec3(),
                        up: (wfi * lm.0).normalize().as_vec3(),
                    };
                    controls.throttle = 0.0;
                    if !a.lit && clock.seconds >= a.ignite_at {
                        a.lit = true;
                        rec.ignite = get;
                        rec.range_m = range;
                    }
                    if a.lit && !a.cut {
                        let left = (size - rec.flown_ms).max(0.0);
                        let local = f.rotation.inverse().as_dquat() * dir;
                        let k = (left / step.max(1e-6)).min(1.0);
                        rocket.translate_axes = (local * k).as_vec3();
                    } else {
                        rocket.translate_axes = Vec3::ZERO;
                    }
                    m.next_at = clock.seconds;
                    if a.cut && clock.seconds - a.cut_at > 2.0 {
                        let r = rec.clone();
                        let (at, apollo) = a.burn.apollo();
                        m.event(get, r.name);
                        m.note(
                            get,
                            format!(
                                "{} done: {:.2} m/s over {:.0} s on the thrusters (Eagle's {:.2} m/s at {}), {:.1} km from Columbia",
                                r.name,
                                r.flown_ms,
                                r.cutoff - r.ignite,
                                apollo,
                                clock_text(at),
                                range / 1e3
                            ),
                        );
                        rocket.translate_axes = Vec3::ZERO;
                        rocket.steer = Steer::Free;
                    } else {
                        m.active = Some(a);
                    }
                    continue;
                }
                rocket.translate_axes = Vec3::ZERO;
                let Some(&(at, burn)) = m.queue.first() else {
                    // Braking next, on the docking guidance.
                    m.next_at = m.epoch + a11_up::BRAKING_S;
                    if get >= a11_up::BRAKING_S {
                        let Some(port) =
                            engine_vehicles::rocket::rendezvous::free_port(&rocket, Vec3::Y)
                        else {
                            m.phase = UpPhase::Failed;
                            m.note(get, "no free docking port".into());
                            continue;
                        };
                        let port = port.slot;
                        let mut g = engine_vehicles::rocket::rendezvous::ProximityGuidance::new(
                            m.csm, port, m.csm_port,
                        );
                        g.braking_s = 700.0;
                        g.hold_m = 25.0;
                        g.hold_s = 120.0;
                        commands.entity(m.lm).insert((
                            g,
                            engine_vehicles::rocket::docking::Docking {
                                target: Some(m.csm),
                                port,
                                target_port: m.csm_port,
                                ..Default::default()
                            },
                        ));
                        m.phase = UpPhase::Approach;
                        m.event(get, "braking");
                        m.note(
                            get,
                            format!(
                                "braking from {:.2} km: {:.0} m under Columbia, {:.0} m behind, {:.0} m across",
                                range / 1e3,
                                rel.x,
                                -rel.y,
                                rel.z
                            ),
                        );
                    }
                    continue;
                };
                m.next_at = m.epoch + at - PLAN_AHEAD_S - 60.0;
                if get < at - PLAN_AHEAD_S {
                    continue;
                }
                m.queue.remove(0);
                let k = (at - get).max(0.0);
                let lm_then = coast(mu, lm, k);
                let csm_then = coast(mu, csm, k);
                let dv = match burn {
                    UpBurn::Csi => {
                        solve_csi(mu, lm, csm, k, a11_up::TPI_S - get).map(|(_, s)| s.csi_dv)
                    }
                    UpBurn::Cdh => Some(coelliptic(mu, lm_then, csm_then)),
                    UpBurn::Tpi | UpBurn::Mcc1 | UpBurn::Mcc2 => {
                        if burn == UpBurn::Tpi {
                            let period = engine_space::Conic::new(csm.0, csm.1, mu, 0.0)
                                .period()
                                .unwrap_or(7_100.0);
                            m.arrive_get = at + a11_up::TRANSFER_DEG / 360.0 * period;
                        }
                        let dt = m.arrive_get - at;
                        crate::rendezvous::shoot(
                            mu,
                            lm_then,
                            csm_then,
                            dt,
                            m.aim,
                            DVec2::ZERO,
                            true,
                        )
                        .map(|(dv, _)| dv)
                    }
                };
                let Some(dv) = dv else {
                    m.phase = UpPhase::Failed;
                    m.note(get, format!("{}: no solution", burn.name()));
                    continue;
                };
                let size = dv.length();
                let dur = size / (push / mass).max(1e-6);
                m.burns.push(UpBurnRecord {
                    burn,
                    name: burn.name(),
                    planned_ms: size,
                    ..Default::default()
                });
                m.note(
                    get,
                    format!(
                        "{} planned: {size:.2} m/s at {} ({:.0} s on the thrusters)",
                        burn.name(),
                        clock_text(at),
                        dur
                    ),
                );
                m.active = Some(UpActive {
                    burn,
                    dv,
                    ignite_at: m.epoch + at - 0.5 * dur,
                    lit: false,
                    cut: false,
                    cut_at: 0.0,
                });
            }
            UpPhase::Approach => {
                m.next_at = clock.seconds;
            }
            _ => {}
        }
    }
}

/// The warp steps the flight picks from.
const UP_WARPS: [f64; 6] = [1.0, 2.0, 5.0, 10.0, 50.0, 100.0];

/// Drives the time warp toward the flight's next event (each frame).
pub fn warp_up(
    time: Res<Time>,
    mut clock: ResMut<SpaceClock>,
    q: Query<&LunarAscent>,
    rockets: Query<&Rocket>,
) {
    let Some(m) = q
        .iter()
        .find(|m| !matches!(m.phase, UpPhase::Docked | UpPhase::Failed))
    else {
        return;
    };
    let dt = time.delta_secs_f64().max(1e-3);
    // Real time while anything still pushes (an engine tailing off, a thruster firing).
    let pushing = rockets
        .get(m.lm)
        .is_ok_and(|r| r.telemetry.thrust_n > 0.0 || r.telemetry.rcs_push_n > 1.0);
    // And once close: Columbia flies on physics beside Eagle from there, and the warp's
    // rails would part them.
    let close = m.log.last().is_some_and(|s| s.range_m < 20_000.0);
    let left = if pushing || close {
        0.0
    } else {
        m.next_at - 20.0 - clock.seconds
    };
    let mut w = 1.0;
    for &step in &UP_WARPS {
        if step * dt * 4.0 <= left {
            w = step;
        }
    }
    if clock.warp != w {
        clock.warp = w;
    }
}

/// The flight back up's systems.
pub struct ApolloUpPlugin;

/// The descent stage Eagle leaves behind stands as the launch pad it was: fixed to the ground
/// from the moment the stages part.
fn pad_stays(
    missions: Query<&LunarAscent>,
    mut new: Query<(&Rocket, &mut RigidBody, &mut Velocity), Added<Rocket>>,
) {
    if !missions.iter().any(|m| m.phase == UpPhase::Ascent) {
        return;
    }
    for (rocket, mut rb, mut v) in &mut new {
        let descent = rocket.parts.iter().any(|&i| {
            rocket.design.parts[i].part == part::DESCENT && rocket.design.name.contains("Eagle")
        });
        if descent {
            rb.kind = engine::world::physics::BodyKind::Static;
            v.linear = Vec3::ZERO;
            v.angular = Vec3::ZERO;
        }
    }
}

impl Plugin for ApolloUpPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            pad_stays
                .after(engine_vehicles::VehicleSet::Events)
                .before(SimSet::Physics),
        )
        .add_systems(
            FixedUpdate,
            fly_up
                .in_set(engine_vehicles::VehicleSet::Controls)
                .after(engine_vehicles::chassis::prepare_frames)
                .before(engine_vehicles::rocket::rendezvous::proximity_system),
        )
        .add_systems(Update, warp_up)
        .add_systems(
            PostUpdate,
            fly_on_moon_conics.after(engine_space::SpacePlaced),
        );
    }
}

// ---------------------------------------------------------------- Tranquility Base's ground

/// A bowl crater: `d` across, its middle at (`x`, `z`); depth a sixth of its width, a rim a
/// twenty-fifth of it falling away outside.
fn crater(px: f64, pz: f64, x: f64, z: f64, d: f64) -> f64 {
    let r = 0.5 * d;
    let q = ((px - x).powi(2) + (pz - z).powi(2)).sqrt() / r;
    let (depth, rim) = (d / 6.0, d / 25.0);
    if q < 1.0 {
        // Bowl, its rim crest a little inside the edge.
        rim - (depth + rim) * (1.0 - q * q).powf(1.3)
    } else {
        rim * (-(q - 1.0) * 3.0).exp()
    }
}

/// A cheap repeatable hash of a cell to 0..1.
fn cell_hash(i: i64, j: i64, k: u64) -> f64 {
    let mut h = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ k.wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// The ground round Tranquility Base over its level, m, in the terrain's frame there (Eagle's
/// spot at the origin, east +X, north −Z), the Moon's curve included: West crater 190 m
/// across with its middle 380 m east (the computer's site was on its near rim, and Armstrong
/// flew on over it), Little West 30 m across 60 m east, the double crater behind Eagle, and
/// a scatter of small craters, none within 25 m of where Eagle stands.
pub fn tranquility_height(x: f64, z: f64) -> f64 {
    let curve = -(x * x + z * z) / (2.0 * (1_737_400.0 + a11::SITE_HEIGHT_M));
    let mut h = curve
        + crater(x, z, LONG_M - WEST_CRATER_M, 0.0, WEST_CRATER_WIDTH_M)
        + crater(x, z, 60.0, -8.0, 30.0)
        + crater(x, z, -14.0, 9.0, 6.5)
        + crater(x, z, -19.0, 12.0, 5.5);
    // Gentle swells of the mare.
    h += 0.6 * (x * 0.011 + 0.4).sin() * (z * 0.008 + 1.1).cos()
        + 0.25 * (x * 0.037 - z * 0.029).sin();
    // Small craters: one chance per cell, at three sizes.
    for (cell, k, lo, hi) in [
        (160.0, 1_u64, 12.0, 45.0),
        (55.0, 2, 4.0, 14.0),
        (22.0, 3, 1.5, 5.0),
    ] {
        let (ci, cj) = ((x / cell).floor() as i64, (z / cell).floor() as i64);
        for di in -1..=1 {
            for dj in -1..=1 {
                let (i, j) = (ci + di, cj + dj);
                if cell_hash(i, j, k) > 0.55 {
                    continue;
                }
                let cx = (i as f64 + cell_hash(i, j, k + 10)) * cell;
                let cz = (j as f64 + cell_hash(i, j, k + 20)) * cell;
                let d = lo + (hi - lo) * cell_hash(i, j, k + 30);
                if (cx * cx + cz * cz).sqrt() < 25.0 + 0.5 * d {
                    continue;
                }
                h += crater(x, z, cx, cz, d);
            }
        }
    }
    h
}
