//! A rover landed on Mars the way Curiosity came down in Gale crater on 6 August 2012
//! (Mars Science Laboratory): from the entry interface 132 km up at 5.8 km/s, guided by its
//! lift through the plunge (its centre of mass held off its axis by tungsten balance masses,
//! so the 4.5 m aeroshell trims at a lift-to-drag of 0.24 and banks to steer, as Apollo's
//! command module did), the masses thrown off to fly straight before the 21.5 m disk-gap-band
//! parachute opens at Mach 1.75, the heat shield let go below Mach 0.7, the descent stage
//! dropping out of the backshell 1.7 km up and flying itself down on eight throttled
//! hydrazine engines, slowing to 0.75 m/s 18 m up, and the sky crane: the rover lowered on
//! three 7.5 m bridles, its wheels swinging down as it goes, set on the ground at walking
//! pace; the bridles cut and the descent stage flies off to crash out of the way.
//!
//! Checked against the flight's reconstruction (Way et al., "Mars Science Laboratory Entry,
//! Descent, and Landing System Performance", AAS 13-420; Karlgaard et al., AAS 13-307): the
//! numbers are in [`msl`], and `tests/mars_landing.rs` flies the whole landing against them.
//!
//! The lander is a plain [`RocketDesign`] ([`msl_design`]) staged by [`MarsLanding`]:
//! entry guidance is [`crate::entry`]'s, given Mars and told to aim at where the parachute
//! will open; the powered descent and the bridles are this module's.

use engine::prelude::*;
use engine::world::physics::{Collider, RigidBody, Velocity};
use engine::world::{Gravity, Ground, SimulationFocus, VehicleControls};
use engine_space::{SpaceState, dir_from_lat_lon, travel_to};
use engine_vehicles::VehicleForces;
use engine_vehicles::rocket::{
    DecouplerSpec, EngineSpec, HeatShieldSpec, LegSpec, ParachuteSpec, PartKind, PartSpec,
    Propellant, RcsSpec, Rocket, RocketDesign, StageEvent, Steer, TankSpec, spawn,
};

use crate::entry::{BankPlan, EntryGuidance, EntryModel, EntrySample, model_for};

/// What Mars Science Laboratory did, from its flight reconstruction (AAS 13-420, AAS 13-307)
/// and NASA's landing press kit.
pub mod msl {
    /// Entry interface: 3 522.02 km from Mars's centre (132.5 km over the datum this Mars
    /// has, 3 389.5 km), 5 845.4 m/s against the planet, 15.47° below the horizon.
    pub const EI_RADIUS_M: f64 = 3_522_020.0;
    pub const EI_SPEED_MPS: f64 = 5_845.4;
    pub const EI_FPA_DEG: f64 = -15.474;
    /// Bank before the plunge: lift mostly sideways, deg.
    pub const PREBANK_DEG: f64 = 80.3;
    /// The way it flew over the ground, degrees from north: in from the west-north-west,
    /// across the crater toward Mount Sharp (the press kit's ground track; approximate).
    pub const EI_HEADING_DEG: f64 = 105.0;
    pub const ENTRY_MASS_KG: f64 = 3_257.0;
    pub const LIFT_TO_DRAG: f64 = 0.24;
    pub const PEAK_G: f64 = 12.61;
    pub const BANK_REVERSALS: u32 = 3;
    /// The parachute: from the entry interface, Mach, dynamic pressure, height over the
    /// datum, and the speed it opened at and had slowed to by the backshell's separation.
    pub const CHUTE_S: f64 = 259.0;
    pub const CHUTE_MACH: f64 = 1.757;
    pub const CHUTE_Q_PA: f64 = 494.0;
    pub const CHUTE_ALT_M: f64 = 7_540.0;
    pub const CHUTE_SPEED_MPS: f64 = 406.0;
    pub const CHUTE_DIAMETER_M: f32 = 21.5;
    /// The heat shield let go at Mach 0.62, 5.36 km over the datum.
    pub const HEAT_SHIELD_MACH: f64 = 0.62;
    pub const HEAT_SHIELD_ALT_M: f64 = 5_360.0;
    /// The descent stage left the backshell 1 674 m over the ground at 78.6 m/s, 376 s in.
    pub const BACKSHELL_AGL_M: f64 = 1_674.0;
    pub const BACKSHELL_SPEED_MPS: f64 = 78.6;
    pub const BACKSHELL_S: f64 = 376.0;
    /// Powered descent: 55.6 s from the backshell to the sky crane, 32 m/s steady down the
    /// middle of it, 270 kg of hydrazine burned to touchdown.
    pub const POWERED_S: f64 = 55.6;
    pub const CONSTANT_VELOCITY_MPS: f64 = 32.0;
    pub const PROPELLANT_USED_KG: f64 = 270.0;
    /// Sky crane: the rover let go 18.6 m up, sinking 0.75 m/s, on bridles of 7.5 m.
    pub const SKY_CRANE_AGL_M: f64 = 18.6;
    pub const SKY_CRANE_MPS: f64 = 0.75;
    pub const BRIDLE_M: f32 = 7.5;
    /// Touchdown: 0.6 m/s down and 0.12 m/s across.
    pub const TOUCHDOWN_MPS: f64 = 0.6;
    pub const TOUCHDOWN_ACROSS_MPS: f64 = 0.12;
    /// Where it was sent and where it came down (Bradbury Landing), degrees, and the miss.
    pub const TARGET: (f64, f64) = (-4.5965, 137.4019);
    pub const LANDED: (f64, f64) = (-4.5895, 137.4417);
    pub const MISS_M: f64 = 2_385.0;
    /// The crater floor there, 4.5 km under the datum.
    pub const SITE_HEIGHT_M: f64 = -4_501.0;
    pub const ROVER_KG: f32 = 899.0;
}

/// Part numbers of [`msl_design`].
pub mod part {
    pub const DESCENT_STAGE: u32 = 0;
    pub const TANKS: u32 = 1;
    /// The four pairs of Mars landing engines.
    pub const ENGINES: [u32; 4] = [2, 3, 4, 5];
    /// The bridle and umbilical device (it lets the rover go on its bridles).
    pub const BRIDLES: u32 = 6;
    pub const ROVER: u32 = 7;
    pub const WHEELS: [u32; 6] = [8, 9, 10, 11, 12, 13];
    pub const SHIELD_SEP: u32 = 14;
    pub const HEAT_SHIELD: u32 = 15;
    pub const BACKSHELL_SEP: u32 = 16;
    pub const BACKSHELL: u32 = 17;
    pub const PARACHUTE: u32 = 18;
    pub const RCS: [u32; 2] = [19, 20];
    pub const BALANCE_MASSES: u32 = 21;
}

/// The rover's wheels, deployed: centres from the rover's body centre, m (Curiosity's
/// six 0.5 m wheels on its rocker-bogies, 2.8 m across and 3 m long).
pub const WHEEL_AT: [[f32; 3]; 6] = [
    [-1.36, -0.6, -1.08],
    [1.36, -0.6, -1.08],
    [-1.40, -0.6, 0.02],
    [1.40, -0.6, 0.02],
    [-1.36, -0.6, 1.12],
    [1.36, -0.6, 1.12],
];
pub const WHEEL_RADIUS_M: f32 = 0.25;
/// The wheels folded up under the body inside the aeroshell, from the body centre, m.
pub const WHEEL_STOWED: [[f32; 3]; 6] = [
    [-1.12, -0.1, -0.98],
    [1.12, -0.1, -0.98],
    [-1.16, -0.1, 0.02],
    [1.16, -0.1, 0.02],
    [-1.12, -0.1, 1.02],
    [1.12, -0.1, 1.02],
];
/// The rover's body centre over the heat shield's nose, m (craft axes, +Y up: the heat
/// shield faces down).
const ROVER_Y: f32 = 0.85;
/// Where the three bridles hold the rover's deck (from its body centre) and meet at the
/// descent stage's bridle device (from the device's centre), m.
pub const DECK_ANCHORS: [[f32; 3]; 3] =
    [[0.0, 0.32, -0.72], [-0.62, 0.32, 0.36], [0.62, 0.32, 0.36]];
pub const DEVICE_ANCHORS: [[f32; 3]; 3] = [
    [0.0, -0.06, -0.16],
    [-0.14, -0.06, 0.08],
    [0.14, -0.06, 0.08],
];

fn spec(part: u32, name: &str, catalog: &str, kind: PartKind, parent: Option<u32>) -> PartSpec {
    PartSpec {
        part,
        catalog: format!("msl:{catalog}"),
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

/// Mars Science Laboratory at the entry interface, 3 257 kg: the descent stage (the root,
/// which flies the rest) with its hydrazine and eight landing engines in four pairs; the
/// rover under it on the bridle device; the heat shield under the rover; the backshell over
/// it all with the parachute, its thrusters and the 150 kg of entry balance masses.
///
/// Staging: balance masses away, parachute, heat shield away, backshell away with the
/// engines lit, rover lowered on its bridles.
pub fn msl_design() -> RocketDesign {
    use part::*;
    let mut parts = Vec::new();
    let mut ds = at(
        spec(
            DESCENT_STAGE,
            "Descent stage",
            "descent",
            PartKind::Probe,
            None,
        ),
        [0.0, 1.55, 0.0],
        1.35,
        0.6,
        692.0,
    );
    // A lateral nudge that, with the balance masses, trims the aeroshell at the flight's
    // lift-to-drag (the descent stage's mass sits off centre with its tanks' lines).
    ds.mass_offset_m = Vec3::new(DS_OFFSET_M, 0.0, 0.0);
    parts.push(ds);
    let mut tanks = at(
        spec(
            TANKS,
            "Propellant tanks",
            "tanks",
            PartKind::Tank,
            Some(DESCENT_STAGE),
        ),
        [0.0, 1.92, 0.0],
        0.9,
        0.5,
        60.0,
    );
    tanks.tank = Some(TankSpec {
        propellant: Propellant::Monoprop,
        capacity_kg: 400.0,
        loaded_kg: 390.0,
    });
    parts.push(tanks);
    // MLE: 3.06 kN each in vacuum, throttled down to 4%, Isp 221 s (monopropellant
    // hydrazine over a catalyst bed). Their swivel stands in for steering by throttling them
    // apart, as the real ones did.
    for (k, &id) in ENGINES.iter().enumerate() {
        let (sx, sz) = ([1.0, -1.0, -1.0, 1.0][k], [1.0, 1.0, -1.0, -1.0][k]);
        let mut e = at(
            spec(
                id,
                "Landing engine pair",
                "mle",
                PartKind::Engine,
                Some(DESCENT_STAGE),
            ),
            [sx * 0.95, 1.38, sz * 0.95],
            0.18,
            0.45,
            18.0,
        );
        let out = Vec3::new(sx, 0.0, sz).normalize() * 0.13;
        let across = Vec3::new(-sz, 0.0, sx).normalize() * 0.13;
        e.engine = Some(EngineSpec {
            thrust_vac_n: 2.0 * 3_060.0,
            thrust_sl_n: 2.0 * 2_500.0,
            isp_vac_s: 221.0,
            isp_sl_s: 180.0,
            gimbal_deg: 5.0,
            throttle_min: 0.04,
            propellant: Propellant::Monoprop,
            ignitions: 0,
            spool_s: 0.3,
            axis: Vec3::Y,
            nozzle_radius_m: 0.09,
            nozzles: vec![
                out * 0.3 + across - Vec3::Y * 0.25,
                out * 0.3 - across - Vec3::Y * 0.25,
            ],
        });
        e.stage = 3;
        parts.push(e);
    }
    let mut bud = at(
        spec(
            BRIDLES,
            "Bridle device",
            "bridles",
            PartKind::Decoupler,
            Some(DESCENT_STAGE),
        ),
        [0.0, 1.22, 0.0],
        0.28,
        0.1,
        5.0,
    );
    bud.decoupler = Some(DecouplerSpec {
        impulse_ns: 0.0,
        cut_parent: true,
    });
    bud.stage = 4;
    parts.push(bud);
    parts.push(at(
        spec(ROVER, "Rover", "rover", PartKind::Structure, Some(BRIDLES)),
        [0.0, ROVER_Y, 0.0],
        0.95,
        0.7,
        msl::ROVER_KG - 6.0 * 20.0,
    ));
    for (k, &id) in WHEELS.iter().enumerate() {
        let s = Vec3::from(WHEEL_STOWED[k]);
        let d = Vec3::from(WHEEL_AT[k]);
        let mut w = at(
            spec(id, "Wheel", "wheel", PartKind::Legs, Some(ROVER)),
            (Vec3::Y * ROVER_Y + s).to_array(),
            WHEEL_RADIUS_M,
            0.4,
            20.0,
        );
        w.legs = Some(LegSpec {
            foot_m: d - s - Vec3::Y * WHEEL_RADIUS_M,
            pad_radius_m: 0.2,
            folds: true,
            deploy_s: 5.0,
        });
        parts.push(w);
    }
    let mut ss = at(
        spec(
            SHIELD_SEP,
            "Heat shield separation",
            "shieldsep",
            PartKind::Decoupler,
            Some(ROVER),
        ),
        [0.0, 0.82, 0.0],
        2.0,
        0.04,
        10.0,
    );
    ss.decoupler = Some(DecouplerSpec {
        impulse_ns: 450.0,
        cut_parent: true,
    });
    ss.stage = 2;
    parts.push(ss);
    // The heat shield: a 70° sphere-cone 4.5 m across under PICA tiles. Its face is drawn
    // as one spherical cap for the air (the cone's flanks lean 20° off the axis everywhere,
    // as a cap of that radius does at its rim).
    let mut hs = at(
        spec(
            HEAT_SHIELD,
            "Heat shield",
            "heatshield",
            PartKind::HeatShield,
            Some(SHIELD_SEP),
        ),
        [0.0, 0.4, 0.0],
        2.25,
        0.8,
        375.0,
    );
    hs.heat_shield = Some(HeatShieldSpec {
        max_temperature_k: 2_900.0,
        heat_capacity_j_k: 2.0e5 * 2.25 * 2.25,
        nose_radius_m: 2.25 / 20f32.to_radians().sin(),
        emissivity: 0.9,
    });
    parts.push(hs);
    let mut bs_sep = at(
        spec(
            BACKSHELL_SEP,
            "Backshell separation",
            "bssep",
            PartKind::Decoupler,
            Some(DESCENT_STAGE),
        ),
        [0.0, 2.2, 0.0],
        0.8,
        0.06,
        10.0,
    );
    bs_sep.decoupler = Some(DecouplerSpec {
        impulse_ns: 600.0,
        cut_parent: true,
    });
    bs_sep.stage = 3;
    parts.push(bs_sep);
    let mut bs = at(
        spec(
            BACKSHELL,
            "Backshell",
            "backshell",
            PartKind::Command,
            Some(BACKSHELL_SEP),
        ),
        [0.0, 1.875, 0.0],
        2.25,
        2.15,
        514.0,
    );
    bs.top_radius_m = 0.78;
    bs.heat_shield = Some(HeatShieldSpec {
        max_temperature_k: 1_800.0,
        heat_capacity_j_k: 6.0e5,
        nose_radius_m: 4.7,
        emissivity: 0.85,
    });
    parts.push(bs);
    let mut chute = at(
        spec(
            PARACHUTE,
            "Parachute",
            "chute",
            PartKind::Parachute,
            Some(BACKSHELL),
        ),
        [0.0, 2.65, 0.0],
        0.55,
        0.4,
        60.0,
    );
    let d = msl::CHUTE_DIAMETER_M;
    chute.parachute = Some(ParachuteSpec {
        area_m2: std::f32::consts::PI * d * d * 0.25,
        // A disk-gap-band canopy: about 0.6 supersonic, nearer 0.5 subsonic, where it spends
        // most of its two minutes (MSL's reconstructed drag).
        cd: 0.52,
        deploy_altitude_m: 40_000.0,
        max_q_pa: 1_200.0,
        open_s: 1.0,
    });
    chute.stage = 1;
    parts.push(chute);
    for (k, &id) in RCS.iter().enumerate() {
        let side = if k == 0 { 1.0 } else { -1.0 };
        let mut r = at(
            spec(id, "Thrusters", "rcs", PartKind::Rcs, Some(BACKSHELL)),
            [0.0, 1.3, side * 1.8],
            0.14,
            0.3,
            10.0,
        );
        r.rcs = Some(RcsSpec {
            thrust_n: 300.0,
            nozzles: 4,
            isp_s: 220.0,
            propellant: Propellant::Monoprop,
        });
        parts.push(r);
    }
    let mut ebm = at(
        spec(
            BALANCE_MASSES,
            "Entry balance masses",
            "ebm",
            PartKind::RadialDecoupler,
            Some(BACKSHELL),
        ),
        EBM_AT,
        0.12,
        0.3,
        150.0,
    );
    ebm.decoupler = Some(DecouplerSpec {
        impulse_ns: 300.0,
        cut_parent: true,
    });
    ebm.stage = 0;
    parts.push(ebm);
    let event = |name: &str, activate: &[u32]| StageEvent {
        name: name.into(),
        activate: activate.to_vec(),
    };
    let mut lit = vec![BACKSHELL_SEP];
    lit.extend(ENGINES);
    RocketDesign {
        name: "Mars Science Laboratory".into(),
        parts,
        stages: vec![
            event("Entry balance masses away", &[BALANCE_MASSES]),
            event("Parachute", &[PARACHUTE]),
            event("Heat shield away", &[SHIELD_SEP]),
            event("Backshell away, landing engines", &lit),
            event("Sky crane: rover on its bridles", &[BRIDLES]),
        ],
    }
}

/// Where the entry balance masses' mass sits (craft axes, m): inside the backshell, off the
/// axis by what trims the aeroshell at the flight's lift-to-drag.
pub const EBM_AT: [f32; 3] = [1.63, 1.0, 0.0];

/// The descent stage's mass off its axis, m (see [`msl_design`]).
pub const DS_OFFSET_M: f32 = 0.0;

// ---------------------------------------------------------------- the landing

/// Seconds after the parachute opens that the heat shield goes at the latest.
const SHIELD_LATEST_S: f64 = 40.0;
/// The balance masses go at this speed, m/s, some ten seconds before the parachute should
/// open (as MSL's "straighten up and fly right" did, rolling to fly straight first).
const SUFR_MPS: f64 = 540.0;
/// About how high over the datum the parachute opens, m (for its Mach number in this air).
const CHUTE_NEAR_M: f64 = 9_000.0;
/// The guidance aims the parachute's opening this far short of the site along the track,
/// m: how far the lander drifts on under it and down on its engines.
pub const CHUTE_LEAD_M: f64 = 3_500.0;
/// Entry guidance's crossrange corridor, widened for an entry from Mars orbit.
const CORRIDOR_SCALE: f64 = 2.5;
/// Powered descent: the steady speed down, the deceleration from it to the sky crane's speed,
/// and how far aside it flies from under the backshell, m.
const DECEL_MPS2: f64 = 2.4;
const DIVERT_M: f64 = 300.0;
/// Fastest it flies across toward its touchdown spot, m/s, and the most it tilts, degrees
/// (high up, and in the last 60 m).
const ACROSS_MAX_MPS: f64 = 25.0;
const ACROSS_GAIN: f64 = 0.06;
const ACROSS_ACCEL: f64 = 2.5;
const TILT_HIGH_DEG: f64 = 30.0;
/// The least throttle in powered descent, so the gimbals keep their hold.
const THROTTLE_FLOOR: f64 = 0.12;
/// The share of each landing engine's thrust it throttles apart from the others to steer.
const THROTTLE_STEER: f32 = 0.3;
const TILT_LOW_DEG: f64 = 14.0;
/// Bridles: paid out at this speed, m/s, each this stiff (N/m) and damped (N·s/m).
const PAYOUT_MPS: f32 = 1.0;
const BRIDLE_K: f32 = 25_000.0;
const BRIDLE_C: f32 = 2_400.0;
/// The bridles are cut once they have carried less than this share of the rover's weight
/// for this long, s (MSL's touchdown logic watched the throttle fall the same way).
const SLACK_SHARE: f32 = 0.35;
const SLACK_S: f64 = 0.6;
const CUT_DELAY_S: f64 = 0.5;
/// Flyaway: tilt, throttle and how long, s.
const FLYAWAY_TILT_DEG: f64 = 45.0;
const FLYAWAY_THROTTLE: f32 = 0.42;
const FLYAWAY_S: f64 = 5.0;

/// Where the landing is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MarsPhase {
    /// Guided entry through the plunge.
    #[default]
    Entry,
    /// Balance masses thrown off; flying straight for the parachute.
    Straighten,
    /// Under the parachute, heat shield on and then off.
    Parachute,
    /// On the landing engines.
    Powered,
    /// The rover on its bridles.
    SkyCrane,
    /// Bridles cut, the descent stage flying off.
    Flyaway,
    Down,
}

/// Half a second of the landing, for charts and tests.
#[derive(Debug, Clone, Copy, Default)]
pub struct MarsSample {
    pub t: f64,
    /// Over the datum, and over the ground, m.
    pub altitude_m: f64,
    pub agl_m: f64,
    /// Against the ground, m/s; and down (positive sinking).
    pub speed_mps: f64,
    pub sink_mps: f64,
    pub mach: f64,
    pub q_pa: f64,
    /// Felt (thrust, air and bridles), g.
    pub g: f64,
    pub bank_deg: f64,
    pub throttle: f64,
    pub propellant_kg: f64,
    /// The site off the lander's track: along (to go) and across, m.
    pub to_go_m: f64,
    pub phase: u8,
    /// The bridles' pull, N, and how far the rover hangs, m.
    pub tension_n: f64,
    pub bridle_m: f64,
    /// The lander's lean off the vertical, and how far it is from where it is steered, degrees.
    pub tilt_deg: f64,
    pub point_err_deg: f64,
}

/// Lands an [`msl_design`] lander: put on its body at the entry interface with
/// [`EntryGuidance`] (see [`spawn_at_entry`]).
#[derive(Component, Debug, Clone)]
pub struct MarsLanding {
    pub site_lat_deg: f64,
    pub site_lon_deg: f64,
    /// The ground's height over the datum at the site, m.
    pub site_height_m: f64,
    pub phase: MarsPhase,
    /// Seconds since the entry interface.
    pub t: f64,
    pub events: Vec<(f64, String)>,
    pub notes: Vec<(f64, String)>,
    pub log: Vec<MarsSample>,
    pub entry_log: Vec<EntrySample>,
    pub peak_g: f64,
    pub reversals: u32,
    /// The parachute: Mach, dynamic pressure, height over the datum, speed; time.
    pub chute: (f64, f64, f64, f64, f64),
    pub shield_off: (f64, f64, f64),
    /// Backshell away: over the ground, speed, time.
    pub backshell: (f64, f64, f64),
    pub sky_crane: (f64, f64, f64),
    /// The rover: touchdown sink and across speeds, m/s; where it came to rest; the miss
    /// from the site, m; time.
    pub touchdown: (f64, f64),
    pub landed: (f64, f64),
    pub miss_m: f64,
    pub landed_s: f64,
    pub propellant_used_kg: f64,
    /// Where the descent stage came down from the rover, m.
    pub flyaway_m: f64,
    pub rover: Option<Entity>,
    pub descent_stage: Option<Entity>,
    /// Bridle paid out, m; their pull, N; the rover hanging (s since let go).
    pub bridle_m: f32,
    pub tension_n: f32,
    /// The touchdown spot the descent stage flies to (planet axes, on the ground).
    aim: Option<DVec3>,
    rest: [f32; 3],
    next_log: f64,
    pub propellant_at_powered: f64,
    slack_s: f64,
    point_err_deg: f64,
    phase_t: f64,
    rover_down: bool,
    /// The way it flew over the ground at the backshell (planet axes).
    track: DVec3,
    felt: Vec3,
    prev_v: Option<DVec3>,
}

impl MarsLanding {
    pub fn new(site_lat_deg: f64, site_lon_deg: f64, site_height_m: f64) -> Self {
        Self {
            site_lat_deg,
            site_lon_deg,
            site_height_m,
            phase: MarsPhase::Entry,
            t: 0.0,
            events: Vec::new(),
            notes: Vec::new(),
            log: Vec::new(),
            entry_log: Vec::new(),
            peak_g: 0.0,
            reversals: 0,
            chute: (0.0, 0.0, 0.0, 0.0, 0.0),
            shield_off: (0.0, 0.0, 0.0),
            backshell: (0.0, 0.0, 0.0),
            sky_crane: (0.0, 0.0, 0.0),
            touchdown: (0.0, 0.0),
            landed: (0.0, 0.0),
            miss_m: 0.0,
            landed_s: 0.0,
            propellant_used_kg: 0.0,
            flyaway_m: 0.0,
            rover: None,
            descent_stage: None,
            bridle_m: 0.0,
            tension_n: 0.0,
            aim: None,
            rest: [0.0; 3],
            next_log: 0.0,
            propellant_at_powered: 0.0,
            slack_s: 0.0,
            point_err_deg: 0.0,
            phase_t: 0.0,
            rover_down: false,
            track: DVec3::X,
            felt: Vec3::ZERO,
            prev_v: None,
        }
    }

    /// Where powered descent is flying to (Mars-fixed, unit), once the backshell is away.
    pub fn aim(&self) -> Option<DVec3> {
        self.aim
    }

    pub fn event(&mut self, t: f64, what: &str) {
        self.events.push((t, what.into()));
    }

    pub fn note(&mut self, t: f64, what: String) {
        engine::core::log::info!("mars: {t:6.1} s  {what}");
        self.notes.push((t, what));
    }

    pub fn since(&self, what: &str) -> Option<f64> {
        self.events
            .iter()
            .find(|(_, w)| w == what)
            .map(|(t, _)| self.t - t)
    }

    pub fn at(&self, what: &str) -> Option<f64> {
        self.events.iter().find(|(_, w)| w == what).map(|(t, _)| *t)
    }
}

/// The landing's systems, in the fixed step with the vehicle controls (after entry guidance).
pub struct MarsPlugin;

impl Plugin for MarsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            (
                start_entry.before(engine_vehicles::VehicleSet::Controls),
                land_on_mars
                    .in_set(engine_vehicles::VehicleSet::Controls)
                    .after(crate::entry::entry_system)
                    .after(engine_vehicles::chassis::prepare_frames),
            ),
        );
    }
}

/// The plain of Gale crater as a flat slab under the touchdown spot, for a simulation with no
/// terrain (tests and proof runs): the rover's wheels and the descent stage need something
/// to come down on. Laid once powered descent knows where it is flying to.
pub struct PlainPlugin;

impl Plugin for PlainPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, keep_plain);
    }
}

/// The slab: where on Mars it lies (Mars-fixed, unit) and how high over the datum, m.
#[derive(Component, Debug, Clone, Copy)]
pub struct Plain {
    pub at: DVec3,
    pub height_m: f64,
}

/// Half the slab's width, m.
const PLAIN_HALF_M: f32 = 3_000.0;

fn keep_plain(
    mut commands: Commands,
    space: Option<Res<SpaceState>>,
    landers: Query<&MarsLanding>,
    mut plains: Query<(&mut Transform, &Plain)>,
) {
    let Some(mars) = space.as_ref().and_then(|s| s.body("Mars")) else {
        return;
    };
    if plains.is_empty() {
        if let Some((at, height_m)) = landers
            .iter()
            .find_map(|m| m.aim().map(|a| (a, m.site_height_m)))
        {
            commands.spawn((
                Transform::default(),
                RigidBody::fixed(),
                Collider::cuboid(Vec3::new(PLAIN_HALF_M, 1.0, PLAIN_HALF_M)),
                Plain { at, height_m },
            ));
        }
        return;
    }
    for (mut tf, plain) in &mut plains {
        let up = mars.world_rotation * plain.at;
        tf.translation = mars.world_position + up * (mars.radius_m + plain.height_m - 1.0);
        tf.rotation = Quat::from_rotation_arc(Vec3::Y, up.as_vec3());
    }
}

/// The lander's state against Mars: centre of mass, velocity against the ground (world axes),
/// and up.
fn ground_state(
    space: &SpaceState,
    gravity: &Gravity,
    f: &engine_vehicles::chassis::VehicleFrame,
) -> Option<(DVec3, DVec3, DVec3)> {
    let b = space.body("Mars")?;
    let spin_w = space.world_from_inertial.0 * b.spin;
    let v = gravity.inertial_velocity(f.com, f.linear) - spin_w.cross(f.com - b.world_position);
    let up = (f.com - b.world_position).normalize();
    Some((f.com, v, up))
}

/// Height of a world point over the ground, m: the world's ground straight under it near the
/// surface (where world +Y is the place's up), else over the site's level on the sphere.
fn height_over_ground(
    ground: Option<&Ground>,
    space: &SpaceState,
    site_height_m: f64,
    p: DVec3,
) -> f64 {
    let Some(b) = space.body("Mars") else {
        return 1e9;
    };
    let up = (p - b.world_position).normalize();
    let sphere = (p - b.world_position).length() - b.radius_m - site_height_m;
    match ground.and_then(|g| g.0.height(p)) {
        Some(g) if up.y > 0.999 && sphere < 20_000.0 => p.y - g,
        _ => sphere,
    }
}

/// The lowest point of the parts a body carries (the rover's folded wheels, until it goes),
/// in the body's axes.
fn lowest_point(rocket: &Rocket) -> Vec3 {
    let d = &rocket.design;
    rocket
        .parts
        .iter()
        .map(|&i| {
            let p = &d.parts[i];
            let half = p.rotation * Vec3::Y * (0.5 * p.length_m);
            if p.kind == PartKind::Legs && rocket.legs >= 1.0 {
                p.position + p.legs.as_ref().map_or(Vec3::ZERO, |l| l.foot_m)
            } else {
                p.position - half.abs()
            }
        })
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap_or(Vec3::ZERO)
}

fn slot_of(rocket: &Rocket, id: u32) -> Option<usize> {
    rocket.design.slot(id)
}

type LanderItems<'a> = (
    Entity,
    &'a mut MarsLanding,
    &'a mut Rocket,
    &'a mut VehicleControls,
    &'a mut VehicleForces,
    &'a Transform,
    Option<&'a mut EntryGuidance>,
);

/// Flies the landing after entry guidance: the staging by Mach number and height, the
/// powered descent, the bridles and the flyaway (fixed step, with the vehicle controls).
#[allow(clippy::type_complexity)]
pub fn land_on_mars(
    mut commands: Commands,
    space: Option<Res<SpaceState>>,
    gravity: Res<Gravity>,
    ground: Option<Res<Ground>>,
    mut landers: Query<LanderItems>,
    mut others: Query<(Entity, &mut Rocket, &mut VehicleForces, &Transform), Without<MarsLanding>>,
) {
    let Some(space) = space.as_deref() else {
        return;
    };
    let Some(mars) = space.body("Mars") else {
        return;
    };
    let to_body = mars.world_rotation.inverse();
    for (entity, mut m, mut rocket, mut controls, mut forces, tf, eg) in &mut landers {
        let m = &mut *m;
        let f = forces.frame;
        let dt = f.dt as f64;
        if dt <= 0.0 || m.phase == MarsPhase::Down {
            continue;
        }
        m.t += dt;
        m.phase_t += dt;
        m.descent_stage = Some(entity);
        let t = m.t;
        let Some((com, v, up)) = ground_state(space, &gravity, &f) else {
            continue;
        };
        // What the crew would feel (if it had one): the change in velocity less gravity.
        if let Some(pv) = m.prev_v {
            let a = ((v - pv) / dt).as_vec3() - f.gravity;
            // (Not a jump: the lander put somewhere new.)
            if a.length() < 400.0 {
                m.felt = m.felt.lerp(a, 0.2);
            }
        }
        m.prev_v = Some(v);
        let low_w = tf.translation + (tf.rotation * lowest_point(&rocket)).as_dvec3();
        let agl = height_over_ground(ground.as_deref(), space, m.site_height_m, low_w);
        let altitude = (com - mars.world_position).length() - mars.radius_m;
        let sink = -v.dot(up);
        let speed = v.length();
        let mach = rocket.telemetry.mach as f64;
        let q = rocket.telemetry.q_pa as f64;
        let site = dir_from_lat_lon(m.site_lat_deg, m.site_lon_deg);
        let here = (to_body * (com - mars.world_position)).normalize();
        let horizontal = v - up * v.dot(up);
        let along_dir = (to_body * horizontal).normalize_or(DVec3::X);
        let to_site = (site - here * site.dot(here)) * mars.radius_m;
        let to_go = to_site.dot(along_dir);
        let fuel = rocket.propellant_kg(Propellant::Monoprop) as f64;
        let tilt_now = (f.rotation * Vec3::Y)
            .as_dvec3()
            .angle_between(up)
            .to_degrees();

        // Guidance's record while it flies.
        if let Some(eg) = eg.as_deref() {
            m.peak_g = eg.peak_g();
            m.entry_log = eg.log.clone();
            if let Some(g) = eg.guide.as_ref() {
                m.reversals = g.reversals;
            }
        }
        let bank = eg
            .as_deref()
            .and_then(|e| e.guide.as_ref())
            .map_or(0.0, |g| g.bank.to_degrees());

        match m.phase {
            MarsPhase::Entry => {
                if m.peak_g > 3.0 && speed < SUFR_MPS && sink > 0.0 {
                    rocket.stage_requests += 1;
                    m.phase = MarsPhase::Straighten;
                    m.phase_t = 0.0;
                    m.event(t, "balance masses away");
                    m.note(
                        t,
                        format!(
                            "straighten up and fly right: 150 kg of tungsten thrown off at Mach {mach:.2}, {:.1} km up; peak {:.2} g, {} bank reversals",
                            altitude / 1e3,
                            m.peak_g,
                            m.reversals
                        ),
                    );
                    commands.entity(entity).remove::<EntryGuidance>();
                }
            }
            MarsPhase::Straighten => {
                // Heat shield into the wind, rolled still.
                let wind = (-v).normalize().as_vec3();
                rocket.steer = Steer::Point {
                    direction: wind,
                    up: (f.rotation * Vec3::Z)
                        .reject_from(wind)
                        .normalize_or(Vec3::X),
                };
                rocket.sas = false;
                if speed < msl::CHUTE_SPEED_MPS && m.phase_t > 2.0 {
                    rocket.stage_requests += 1;
                    m.phase = MarsPhase::Parachute;
                    m.phase_t = 0.0;
                    m.chute = (mach, q, altitude, speed, t);
                    m.event(t, "parachute");
                    m.note(
                        t,
                        format!(
                            "parachute at Mach {mach:.2}, q {q:.0} Pa, {:.2} km over the datum, {speed:.0} m/s, {:.1} km to go",
                            altitude / 1e3,
                            to_go / 1e3
                        ),
                    );
                }
            }
            MarsPhase::Parachute => {
                rocket.steer = Steer::Free;
                if m.shield_off.2 == 0.0
                    && m.phase_t > 3.0
                    && (mach < msl::HEAT_SHIELD_MACH + 0.08 || m.phase_t > SHIELD_LATEST_S)
                {
                    rocket.stage_requests += 1;
                    m.shield_off = (mach, altitude, t);
                    m.event(t, "heat shield away");
                    m.note(
                        t,
                        format!(
                            "heat shield away at Mach {mach:.2}, {:.2} km over the datum, {:.2} km over the ground",
                            altitude / 1e3,
                            agl / 1e3
                        ),
                    );
                }
                if m.shield_off.2 > 0.0 && t - m.shield_off.2 > 2.0 && agl < msl::BACKSHELL_AGL_M {
                    rocket.stage_requests += 1;
                    m.phase = MarsPhase::Powered;
                    m.phase_t = 0.0;
                    m.backshell = (agl, speed, t);
                    m.propellant_at_powered = fuel;
                    controls.throttle = 0.3;
                    // Down where it would come down, moved aside from under the backshell.
                    let side = (to_body * up.cross(horizontal)).normalize_or(DVec3::Z);
                    let carry = (to_body * horizontal) * 12.0;
                    let spot = (here * mars.radius_m + carry + side * DIVERT_M).normalize();
                    m.aim = Some(spot);
                    m.track = along_dir;
                    m.event(t, "backshell away");
                    m.note(
                        t,
                        format!(
                            "backshell away {agl:.0} m over the ground at {speed:.1} m/s ({sink:.1} down); landing engines lit, {fuel:.0} kg of hydrazine"
                        ),
                    );
                }
            }
            MarsPhase::Powered | MarsPhase::SkyCrane => {
                // The bridles: the rover's body (once let go) and their pull.
                let mut pull = Vec3::ZERO;
                if m.phase == MarsPhase::SkyCrane
                    && let Some(rover) = m.rover
                    && let Ok((_, rr, mut rf, rtf)) = others.get_mut(rover)
                {
                    let paid = (m.bridle_m + PAYOUT_MPS * dt as f32).min(msl::BRIDLE_M);
                    // Ease the last half metre (the device's brake).
                    let left = msl::BRIDLE_M - m.bridle_m;
                    let rate = PAYOUT_MPS * (left / 0.5).clamp(0.15, 1.0);
                    m.bridle_m = (m.bridle_m + rate * dt as f32).min(paid);
                    let (dev, deck) = bridle_anchors(&rocket, &rr);
                    let mut total = 0.0;
                    for k in 0..3 {
                        let a = tf.translation + (tf.rotation * dev[k]).as_dvec3();
                        let b = rtf.translation + (rtf.rotation * deck[k]).as_dvec3();
                        let d = (a - b).as_vec3();
                        let len = d.length();
                        let dir = d / len.max(1e-6);
                        let rest = m.rest[k] + m.bridle_m;
                        if len > rest {
                            let rel = f.point_velocity(a) - rf.frame.point_velocity(b);
                            let tension =
                                (BRIDLE_K * (len - rest) + BRIDLE_C * rel.dot(dir)).max(0.0);
                            rf.add_at(dir * tension, b);
                            forces.add_at(-dir * tension, a);
                            pull -= dir * tension;
                            total += tension;
                        }
                    }
                    m.tension_n = total;
                    let weight = rr.mass_properties().0 * f.gravity.length();
                    // Touchdown: the rover's feet on the ground.
                    let feet = rr.feet(false);
                    let low = feet
                        .iter()
                        .map(|(p, _)| rtf.translation + (rtf.rotation * *p).as_dvec3())
                        .map(|p| height_over_ground(ground.as_deref(), space, m.site_height_m, p))
                        .fold(f64::MAX, f64::min);
                    let spin_w = space.world_from_inertial.0 * mars.spin;
                    let rcom = rf.frame.com;
                    let rv = gravity.inertial_velocity(rcom, rf.frame.linear)
                        - spin_w.cross(rcom - mars.world_position);
                    let rsink = -rv.dot(up);
                    if !m.rover_down && !feet.is_empty() && low < 0.03 {
                        m.rover_down = true;
                        let across = (rv - up * rv.dot(up)).length();
                        m.touchdown = (rsink, across);
                        m.event(t, "touchdown");
                        m.note(
                            t,
                            format!(
                                "rover touchdown at {rsink:.2} m/s down, {across:.2} m/s across; descent stage {agl:.1} m up"
                            ),
                        );
                    }
                    if m.rover_down && total < SLACK_SHARE * weight {
                        m.slack_s += dt;
                    } else {
                        m.slack_s = 0.0;
                    }
                    if m.slack_s > SLACK_S + CUT_DELAY_S {
                        m.phase = MarsPhase::Flyaway;
                        m.phase_t = 0.0;
                        m.tension_n = 0.0;
                        m.propellant_used_kg = m.propellant_at_powered - fuel;
                        m.event(t, "bridles cut");
                        m.note(
                            t,
                            format!(
                                "bridles cut; {:.0} kg of hydrazine burned since the backshell; flyaway",
                                m.propellant_used_kg
                            ),
                        );
                    }
                }
                let mass = rocket.mass_properties().0 as f64;
                let tmax = rocket.running_thrust_full(rocket.telemetry.pressure_pa) as f64;
                // Where to: the spot, and how fast to come down to it.
                let aim = m.aim.unwrap_or(here);
                let aim_w = mars.world_rotation * aim;
                let off = aim_w * mars.radius_m - (com - mars.world_position);
                let off_h = off - up * off.dot(up);
                let sky = m.phase == MarsPhase::SkyCrane;
                let v_down = if agl <= msl::SKY_CRANE_AGL_M || sky {
                    msl::SKY_CRANE_MPS
                } else {
                    (msl::SKY_CRANE_MPS.powi(2) + 2.0 * DECEL_MPS2 * (agl - msl::SKY_CRANE_AGL_M))
                        .sqrt()
                        .min(msl::CONSTANT_VELOCITY_MPS)
                };
                // Steady down, with the profile's own slowing fed forward.
                let decel_ff = if !sky && v_down < msl::CONSTANT_VELOCITY_MPS - 0.5 {
                    DECEL_MPS2
                } else {
                    0.0
                };
                let a_up = (sink - v_down) * 1.2 + decel_ff;
                let reach = if agl < 60.0 || sky { 0.0 } else { 1.0 };
                let v_h_want = (off_h * ACROSS_GAIN).clamp_length_max(ACROSS_MAX_MPS) * reach;
                let a_h = ((v_h_want - horizontal) / 3.0).clamp_length_max(ACROSS_ACCEL);
                let g_vec = f.gravity.as_dvec3();
                let mut need = (a_h + up * a_up - g_vec) * mass - pull.as_dvec3();
                let tilt_max = if agl < 60.0 || sky {
                    TILT_LOW_DEG
                } else {
                    TILT_HIGH_DEG
                }
                .to_radians();
                let n_up = need.dot(up).max(1.0);
                let n_h = need - up * need.dot(up);
                if n_h.length() > n_up * tilt_max.tan() {
                    need = up * n_up + n_h.normalize() * n_up * tilt_max.tan();
                }
                let dir = need.normalize().as_vec3();
                let body_up = f.rotation * Vec3::Y;
                rocket.steer = Steer::Point {
                    direction: dir,
                    up: (f.rotation * Vec3::Z)
                        .reject_from(dir)
                        .normalize_or(Vec3::X),
                };
                rocket.max_rate_deg_s = 30.0;
                rocket.throttle_steer = THROTTLE_STEER;
                rocket.sas = false;
                m.point_err_deg = body_up.angle_between(dir).to_degrees() as f64;
                // Thrust along the lander's own axis; never so little that the gimbals lose
                // their grip on the attitude (MSL steered by throttling its engines apart).
                let along = need.dot(body_up.as_dvec3()).max(0.0);
                controls.throttle = if tmax > 0.0 {
                    (along / tmax).clamp(THROTTLE_FLOOR, 1.0) as f32
                } else {
                    0.3
                };
                if m.phase == MarsPhase::Powered && agl < 0.3 {
                    m.phase = MarsPhase::Down;
                    m.event(t, "impact");
                    m.note(
                        t,
                        format!("the descent stage hit the ground at {sink:.1} m/s"),
                    );
                }
                // The sky crane: let the rover go on its bridles.
                if m.phase == MarsPhase::Powered
                    && agl <= msl::SKY_CRANE_AGL_M
                    && (sink - msl::SKY_CRANE_MPS).abs() < 0.3
                {
                    rocket.legs_down = true;
                    rocket.stage_requests += 1;
                    m.phase = MarsPhase::SkyCrane;
                    m.phase_t = 0.0;
                    m.sky_crane = (agl, sink, t);
                    m.event(t, "sky crane");
                    m.note(
                        t,
                        format!(
                            "sky crane: rover let go on its bridles {agl:.1} m up, sinking {sink:.2} m/s, {:.0} kg of hydrazine left",
                            fuel
                        ),
                    );
                }
            }
            MarsPhase::Flyaway => {
                // Up and away at 45°, off the way the rover is not.
                let track = mars.world_rotation * m.track;
                let away = (track - up * track.dot(up)).normalize_or(DVec3::X);
                let tilt = FLYAWAY_TILT_DEG.to_radians();
                let dir = (up * tilt.cos() + away * tilt.sin()).as_vec3();
                rocket.steer = Steer::Point {
                    direction: dir,
                    up: (f.rotation * Vec3::Z)
                        .reject_from(dir)
                        .normalize_or(Vec3::X),
                };
                controls.throttle = if m.phase_t < FLYAWAY_S {
                    FLYAWAY_THROTTLE
                } else {
                    0.0
                };
                if m.phase_t > FLYAWAY_S + 1.0 && agl < 3.0 && speed < 2.0 || m.phase_t > 90.0 {
                    m.phase = MarsPhase::Down;
                    if let Some(rover) = m.rover
                        && let Ok((_, _, _, rtf)) = others.get(rover)
                    {
                        m.flyaway_m = (com - rtf.translation).length();
                        let d = (to_body * (rtf.translation - mars.world_position)).normalize();
                        m.landed = (
                            d.y.clamp(-1.0, 1.0).asin().to_degrees(),
                            d.x.atan2(d.z).to_degrees(),
                        );
                        m.miss_m = d.angle_between(site) * mars.radius_m;
                    }
                    m.landed_s = t;
                    m.event(t, "down");
                    let (lat, lon) = m.landed;
                    m.note(
                        t,
                        format!(
                            "rover at rest {:.4}° S {lon:.4}° E, {:.2} km from the site; the descent stage came down {:.0} m away",
                            -lat,
                            m.miss_m / 1e3,
                            m.flyaway_m
                        ),
                    );
                }
            }
            MarsPhase::Down => {}
        }

        // The rover's body, once the bridles have let it go: the piece with the rover.
        if m.phase == MarsPhase::SkyCrane && m.rover.is_none() {
            let rover_slot = slot_of(&rocket, part::ROVER);
            if rover_slot.is_some_and(|s| !rocket.parts.contains(&s)) {
                for (e, rr, _, rtf) in &others {
                    if rover_slot.is_some_and(|s| rr.parts.contains(&s)) {
                        m.rover = Some(e);
                        let (dev, deck) = bridle_anchors(&rocket, rr);
                        for k in 0..3 {
                            let a = tf.translation + (tf.rotation * dev[k]).as_dvec3();
                            let b = rtf.translation + (rtf.rotation * deck[k]).as_dvec3();
                            m.rest[k] = (a - b).length() as f32;
                        }
                    }
                }
            }
        }

        if t >= m.next_log {
            m.next_log = t + 0.5;
            m.log.push(MarsSample {
                t,
                altitude_m: altitude,
                agl_m: agl,
                speed_mps: speed,
                sink_mps: sink,
                mach,
                q_pa: q,
                g: m.felt.length() as f64 / 9.80665,
                bank_deg: bank,
                throttle: controls.throttle as f64,
                propellant_kg: fuel,
                to_go_m: to_go,
                phase: m.phase as u8,
                tension_n: m.tension_n as f64,
                bridle_m: m.bridle_m as f64,
                tilt_deg: tilt_now,
                point_err_deg: m.point_err_deg,
            });
        }
    }
}

/// The bridles' ends: at the descent stage's bridle device (in its body's axes) and on the
/// rover's deck (in the rover's).
pub fn bridle_anchors(ds: &Rocket, rover: &Rocket) -> ([Vec3; 3], [Vec3; 3]) {
    // The device itself leaves with the rover (a decoupler goes with its lower side); its
    // place in the descent stage's own copy of the design is where the bridles come out.
    let dev = slot_of(ds, part::BRIDLES)
        .map(|s| ds.design.parts[s].position)
        .unwrap_or(Vec3::new(0.0, -0.55, 0.0));
    let body = slot_of(rover, part::ROVER)
        .map(|s| rover.design.parts[s].position)
        .unwrap_or(Vec3::ZERO);
    let mut a = [Vec3::ZERO; 3];
    let mut b = [Vec3::ZERO; 3];
    for k in 0..3 {
        a[k] = dev + Vec3::from(DEVICE_ANCHORS[k]);
        b[k] = body + Vec3::from(DECK_ANCHORS[k]);
    }
    (a, b)
}

// ---------------------------------------------------------------- the entry interface

/// The entry state for a site: where to cross the entry interface (planet axes, m) and how
/// fast (against the planet), so that the lander, holding a middling bank, reaches Mach
/// [`msl::CHUTE_SPEED_MPS`] [`CHUTE_LEAD_M`] short of the site along a track that runs
/// [`msl::EI_HEADING_DEG`] over it.
pub fn entry_state(model: &EntryModel, site: DVec3, aim_lead_m: f64) -> (DVec3, DVec3) {
    let s = site.normalize();
    let pole = DVec3::Y;
    let east = pole.cross(s).normalize();
    let north = s.cross(east);
    let psi = msl::EI_HEADING_DEG.to_radians();
    let t_s = east * psi.sin() + north * psi.cos();
    let gamma = msl::EI_FPA_DEG.to_radians();
    let radius = model.radius;
    let aim_angle = aim_lead_m / radius;
    let state = |theta: f64| {
        let e = s * theta.cos() - t_s * theta.sin();
        let t_e = s * theta.sin() + t_s * theta.cos();
        let r = e * msl::EI_RADIUS_M;
        let v = (t_e * gamma.cos() + e * gamma.sin()) * msl::EI_SPEED_MPS;
        (r, v)
    };
    // Downrange of where it ends past the aim point, radians (positive: over).
    let over = |theta: f64| {
        let (r, v) = state(theta);
        let p = model.predict(r, v, BankPlan::hold(55f64.to_radians()));
        let end = p.end.normalize();
        let e = r.normalize();
        let flown = e.angle_between(end);
        flown - (theta - aim_angle)
    };
    let (mut a, mut b) = (300_000.0 / radius, 1_200_000.0 / radius);
    let (mut fa, mut fb) = (over(a), over(b));
    for _ in 0..30 {
        let c = if (fb - fa).abs() > 1e-12 {
            b - fb * (b - a) / (fb - fa)
        } else {
            0.5 * (a + b)
        };
        let fc = over(c);
        (a, fa, b, fb) = (b, fb, c, fc);
        if fc.abs() * radius < 50.0 {
            break;
        }
    }
    state(b)
}

/// Entry guidance's model of the lander (as [`msl_design`] comes in) and Mars's air, ending
/// where the parachute should open: MSL opened it on speed (Mars 2020 on range), so the Mach
/// number that speed is in this air at [`CHUTE_NEAR_M`].
pub fn entry_model(
    space: &SpaceState,
    atmospheres: &engine::world::Atmospheres,
    weather: &engine::world::WeatherState,
) -> Option<EntryModel> {
    let design = msl_design();
    let n = design.parts.len();
    let mut rocket = Rocket::default();
    rocket.fuel = design.parts.iter().map(|p| p.loaded_kg()).collect();
    rocket.parts = (0..n).collect();
    rocket.design = design;
    let (mut model, _, _) = model_for(&rocket, &rocket.parts, space, "Mars", atmospheres, weather)?;
    model.end_mach = model.mach(CHUTE_NEAR_M, DVec3::X * msl::CHUTE_SPEED_MPS);
    Some(model)
}

/// Where guidance aims the parachute's opening for the site `site` (Mars axes, unit), on a
/// track that runs `along` over it (unit, level): [`CHUTE_LEAD_M`] short of it.
pub fn chute_aim(site: DVec3, along: DVec3, radius: f64) -> DVec3 {
    let theta = CHUTE_LEAD_M / radius;
    site * theta.cos() - along * theta.sin()
}

/// Spawn the lander at its entry interface for Gale crater and fly it down: the world taken
/// to Mars, the lander moving as MSL did against the planet, in focus, with entry guidance
/// aimed at where its parachute should open. Returns its body.
pub fn spawn_at_entry(world: &mut World) -> Option<Entity> {
    let design = msl_design();
    let (site_lat, site_lon) = msl::TARGET;
    let site = dir_from_lat_lon(site_lat, site_lon);
    let body = {
        let mut commands = world.commands();
        let s = spawn(&mut commands, &design, Transform::default());
        commands.entity(s.body).insert(SimulationFocus::default());
        s.body
    };
    world.flush();
    // The guidance's own model of the lander and the air, to place the entry interface.
    let model = (|| {
        let space = world.get_resource::<SpaceState>()?.clone();
        let atm = world.get_resource::<engine::world::Atmospheres>()?.clone();
        let weather = world
            .get_resource::<engine::world::WeatherState>()
            .cloned()
            .unwrap_or_default();
        entry_model(&space, &atm, &weather)
    })();
    let Some(model) = model else {
        world.despawn(body);
        return None;
    };
    let (r, v_rel) = entry_state(&model, site, CHUTE_LEAD_M);
    let d = r.normalize();
    let (lat, lon) = (d.y.asin().to_degrees(), d.x.atan2(d.z).to_degrees());
    if travel_to(world, "Mars", lat, lon, r.length() - model.radius).is_err() {
        world.despawn(body);
        return None;
    }
    // The parachute's opening, aimed short of the site along the track.
    let east = DVec3::Y.cross(site).normalize();
    let north = site.cross(east);
    let psi = msl::EI_HEADING_DEG.to_radians();
    let along = east * psi.sin() + north * psi.cos();
    let theta = CHUTE_LEAD_M / model.radius;
    let aim = site * theta.cos() - along * theta.sin();
    world.entity_mut(body).insert(EntryStart {
        v_rel,
        aim: (aim.y.asin().to_degrees(), aim.x.atan2(aim.z).to_degrees()),
        end_mach: model.end_mach,
        steps: 0,
    });
    Some(body)
}

/// A lander placed at its entry interface, set moving once physics has its body (a few steps
/// on: a velocity given before then is lost).
#[derive(Component, Debug, Clone)]
pub struct EntryStart {
    /// Against the planet, its axes, m/s.
    pub v_rel: DVec3,
    /// Where guidance aims the parachute's opening.
    pub aim: (f64, f64),
    /// Where guidance's predictions end: the parachute's Mach number.
    end_mach: f64,
    steps: u32,
}

/// What flies the lander down from the entry interface: entry guidance aiming the
/// parachute's opening at `aim` (latitude, longitude), its predictions ending at `end_mach`
/// ([`entry_model`]), and the landing at Gale's touchdown target.
pub fn landing_guidance(aim: (f64, f64), end_mach: f64) -> (EntryGuidance, MarsLanding) {
    let mut eg = EntryGuidance::new("Mars", aim.0, aim.1);
    eg.arm_chutes = false;
    eg.on_land = true;
    eg.chutes_below_m = f64::MIN;
    eg.end_mach = end_mach;
    eg.prebank = msl::PREBANK_DEG.to_radians();
    eg.corridor_scale = CORRIDOR_SCALE;
    let (lat, lon) = msl::TARGET;
    (eg, MarsLanding::new(lat, lon, msl::SITE_HEIGHT_M))
}

/// Sets an [`EntryStart`] lander moving and hands it to entry guidance and [`MarsLanding`].
pub fn start_entry(
    mut commands: Commands,
    space: Option<Res<SpaceState>>,
    gravity: Res<Gravity>,
    mut q: Query<(Entity, &mut EntryStart, &mut Transform)>,
) {
    let Some(space) = space.as_deref() else {
        return;
    };
    let Some(mars) = space.body("Mars") else {
        return;
    };
    for (e, mut s, mut tf) in &mut q {
        s.steps += 1;
        if s.steps < 4 {
            continue;
        }
        let p = tf.translation;
        let v_rel_w = mars.world_rotation * s.v_rel;
        let spin_w = space.world_from_inertial.0 * mars.spin;
        let v_inertial = v_rel_w + spin_w.cross(p - mars.world_position);
        let v = v_inertial - gravity.frame_spin.as_dvec3().cross(p - gravity.frame_pivot);
        // Heat shield (−Y) into the wind.
        tf.rotation = Quat::from_rotation_arc(Vec3::Y, -v_rel_w.normalize().as_vec3());
        commands
            .entity(e)
            .insert((
                Velocity {
                    linear: v.as_vec3(),
                    angular: Vec3::ZERO,
                },
                landing_guidance(s.aim, s.end_mach),
            ))
            .remove::<EntryStart>();
    }
}
