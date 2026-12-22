//! The James Webb Space Telescope's trip to the Sun–Earth L2 point (launched 25 December 2021
//! at 12:20 UTC, its orbit round L2 reached on 24 January 2022), flown on the engine's own
//! planets: the Ariane 5 ECA's climb straight onto the path out (no parking orbit: the
//! cryogenic upper stage burns sixteen minutes from just after the core stage's cut-off),
//! separation and the solar array, the three course corrections — aimed short on purpose, as
//! Webb's launch was, because its thrusters can only push it away from the Sun — the two weeks
//! of unfolding on the way (sunshield, secondary mirror, the primary mirror's wings), and the
//! orbit round L2, kept on station by a burn every three weeks, out to the first pictures on
//! 12 July 2022.
//!
//! Sources: NASA's Webb blog and deployment timeline, the course-correction paper (Dichmann
//! et al., NTRS 20220010207), Arianespace's VA256 launch kit, ESA's Ariane 5 user's manual.

use std::collections::VecDeque;

use crate::mars_trip::{
    BurnCtx, Flying, Seen, TripPlanets, Turn, add, against, clock_at, holding, seen_of, step_burn,
    turn_for,
};
use crate::mission::{Aim, BurnRecord, BurnSpec, Cutoff, TripBodies};
use engine::prelude::*;
use engine::world::physics::Velocity;
use engine::world::{Gravity, VehicleControls};
use engine_space::halo::{Turning, balance_push, insertion_push, station_keeping};
use engine_space::trip::{bodies_at, launch_plane};
use engine_space::{SpaceClock, SpaceState, dir_from_lat_lon};
use engine_vehicles::VehicleForces;
use engine_vehicles::rocket::{
    AscentGuidance, DecouplerSpec, EngineSpec, PartKind, PartSpec, Propellant, RcsSpec,
    ReactionWheelSpec, Rocket, RocketDesign, StageEvent, Steer, TankSpec,
};

// ---------------------------------------------------------------- the observatory

/// Webb's part numbers (the launcher's from 60).
pub mod part {
    pub const BUS: u32 = 1;
    pub const SCAT: u32 = 2;
    pub const SUNSHIELD: u32 = 3;
    pub const TELESCOPE: u32 = 4;
    pub const INSTRUMENTS: u32 = 5;
    pub const ARRAY: u32 = 6;
    pub const ANTENNA: u32 = 7;
    pub const SEP: u32 = 8;
}

/// What Webb was (NASA's Webb fact sheets).
pub mod spacecraft {
    /// 6 161.4 kg at launch (its own split here: the bus with its propellant, the sunshield,
    /// the telescope and the instrument module).
    pub const WET_KG: f32 = 6_161.4;
    /// Propellant for 20 years and more: hydrazine and dinitrogen tetroxide, enough for some
    /// 110 m/s beside the corrections (about 300 kg).
    pub const PROPELLANT_KG: f32 = 300.0;
    pub const BUS_DRY_KG: f32 = 1_350.0;
    pub const SUNSHIELD_KG: f32 = 1_000.0;
    pub const TELESCOPE_KG: f32 = 2_100.0;
    pub const INSTRUMENTS_KG: f32 = 1_261.4;
    pub const ARRAY_KG: f32 = 100.0;
    pub const ANTENNA_KG: f32 = 50.0;
    /// The secondary combustion augmented thrusters (SCATs) the course corrections fly on:
    /// MCC-1a gave 20 m/s in 65 minutes, about 32 N on 6.2 t.
    pub const SCAT_N: f32 = 32.0;
    pub const SCAT_ISP_S: f32 = 230.0;
    /// Folded for launch: 10.66 m tall and 4.47 m across (in the 5.4 m fairing).
    pub const STOWED_HEIGHT_M: f32 = 10.66;
    pub const STOWED_ACROSS_M: f32 = 4.47;
    /// Unfolded: the five-layer sunshield 21.197 × 14.162 m; the primary mirror 6.5 m across
    /// in 18 gold-coated beryllium hexagons, 1.32 m flat to flat; the secondary 0.74 m.
    pub const SUNSHIELD_LONG_M: f32 = 21.197;
    pub const SUNSHIELD_WIDE_M: f32 = 14.162;
    pub const PRIMARY_M: f32 = 6.5;
    pub const SEGMENT_FLAT_M: f32 = 1.32;
    pub const SECONDARY_M: f32 = 0.74;
    /// The bus: about 3 m square and 1.5 m deep, under the sunshield.
    pub const BUS_ACROSS_M: f32 = 3.0;
    pub const BUS_HEIGHT_M: f32 = 1.4;
    pub const BUS_BOTTOM_M: f32 = 0.25;
    /// Webb's attitude: its sunshield must keep the telescope in shade, so the side away
    /// from the Sun (+Y here, through the sunshield to the telescope) stays within 45° of
    /// straight away from it (the telescope looks 85° to 135° from the Sun).
    pub const SUN_PITCH_MAX_DEG: f64 = 45.0;
}

/// Webb in its own axes: +Y up from the separation ring through the bus (on the Sun side) and
/// the folded sunshield to the telescope (on the cold side). The thrusters on the bus's
/// underside push along +Y, away from the Sun. Its staging: separation.
pub fn webb_parts() -> Vec<PartSpec> {
    use spacecraft as s;
    let mut parts = Vec::new();
    let bus_mid = s::BUS_BOTTOM_M + 0.5 * s::BUS_HEIGHT_M;
    parts.push(PartSpec {
        part: part::BUS,
        name: "James Webb Space Telescope".into(),
        kind: PartKind::Probe,
        parent: None,
        position: Vec3::new(0.0, bus_mid, 0.0),
        radius_m: 0.5 * s::BUS_ACROSS_M,
        length_m: s::BUS_HEIGHT_M,
        dry_mass_kg: s::BUS_DRY_KG,
        tank: Some(TankSpec::full(
            Propellant::Hypergolic,
            s::PROPELLANT_KG - 40.0,
        )),
        // Six reaction wheels turn it; the momentum they soak up from sunlight on the
        // sunshield is let out on the thrusters.
        wheel: Some(ReactionWheelSpec { torque_nm: 40.0 }),
        ..Default::default()
    });
    let i = add(
        &mut parts,
        part::SCAT,
        "SCAT thrusters",
        PartKind::Engine,
        part::BUS,
        [0.0, s::BUS_BOTTOM_M + 0.1, 0.0],
        (0.1, 0.2, 6.0),
    );
    parts[i].engine = Some(EngineSpec {
        thrust_vac_n: s::SCAT_N,
        thrust_sl_n: 10.0,
        isp_vac_s: s::SCAT_ISP_S,
        isp_sl_s: 100.0,
        gimbal_deg: 0.0,
        throttle_min: 1.0,
        propellant: Propellant::Hypergolic,
        ignitions: 200,
        spool_s: 0.2,
        axis: Vec3::Y,
        nozzle_radius_m: 0.03,
        nozzles: vec![Vec3::new(0.6, 0.0, 0.6), Vec3::new(-0.6, 0.0, -0.6)],
    });
    // The attitude thrusters' hydrazine and the thrusters (sixteen small ones round the bus).
    let i = add(
        &mut parts,
        part::ANTENNA,
        "High-gain antenna",
        PartKind::Structure,
        part::BUS,
        [1.1, s::BUS_BOTTOM_M - 0.1, 0.0],
        (0.3, 0.3, s::ANTENNA_KG),
    );
    parts[i].tank = Some(TankSpec::full(Propellant::Monoprop, 40.0));
    parts[i].rcs = Some(RcsSpec {
        thrust_n: 1.0,
        nozzles: 16,
        isp_s: 220.0,
        propellant: Propellant::Monoprop,
    });
    add(
        &mut parts,
        part::ARRAY,
        "Solar array",
        PartKind::Structure,
        part::BUS,
        [-1.2, bus_mid, 0.0],
        (0.2, 1.2, s::ARRAY_KG),
    );
    let top = s::BUS_BOTTOM_M + s::BUS_HEIGHT_M;
    let i = add(
        &mut parts,
        part::SUNSHIELD,
        "Sunshield (folded on its pallets)",
        PartKind::Structure,
        part::BUS,
        [0.0, top + 1.5, 0.0],
        (2.2, 3.0, s::SUNSHIELD_KG),
    );
    parts[i].top_radius_m = 2.1;
    let i = add(
        &mut parts,
        part::TELESCOPE,
        "Telescope (mirror wings folded)",
        PartKind::Structure,
        part::SUNSHIELD,
        [0.0, top + 3.0 + 3.0, 0.0],
        (2.2, 6.0, s::TELESCOPE_KG),
    );
    parts[i].top_radius_m = 1.6;
    add(
        &mut parts,
        part::INSTRUMENTS,
        "Instrument module",
        PartKind::Structure,
        part::TELESCOPE,
        [0.0, top + 3.0 + 2.0, -0.9],
        (0.9, 2.2, s::INSTRUMENTS_KG),
    );
    let i = add(
        &mut parts,
        part::SEP,
        "Spacecraft separation",
        PartKind::Decoupler,
        part::BUS,
        [0.0, 0.05, 0.0],
        (0.8, 0.1, 30.0),
    );
    parts[i].decoupler = Some(DecouplerSpec {
        impulse_ns: 1_500.0,
        cut_parent: true,
    });
    for p in parts.iter_mut() {
        let name = match p.part {
            part::BUS => "bus",
            part::SCAT => "scat",
            part::SUNSHIELD => "sunshield",
            part::TELESCOPE => "telescope",
            part::INSTRUMENTS => "isim",
            part::ARRAY => "array",
            part::ANTENNA => "antenna",
            part::SEP => "sep",
            _ => continue,
        };
        p.catalog = format!("webb:{name}");
    }
    parts
}

// ---------------------------------------------------------------- the launcher

/// The Ariane 5 ECA's part numbers.
pub mod apart {
    pub const VEB: u32 = 60;
    pub const ESC: u32 = 61;
    pub const HM7B: u32 = 62;
    pub const INTERSTAGE: u32 = 63;
    pub const EPC: u32 = 64;
    pub const VULCAIN: u32 = 65;
    pub const EAP_SEP: [u32; 2] = [66, 67];
    pub const EAP: [u32; 2] = [68, 69];
    pub const CLAMPS: u32 = 70;
    pub const FAIRING: [u32; 2] = [71, 72];
}

/// What the Ariane 5 ECA was (ESA and Arianespace).
pub mod ariane {
    /// Two P241 solid boosters (EAP): 240 t of propellant each, 33 t empty, 31.6 m tall and
    /// 3.05 m across, burning about 130 s (some 5 MN each on average, 7 MN at most), Isp
    /// 274.5 s in vacuum.
    pub const EAP_PROPELLANT_KG: f32 = 240_000.0;
    pub const EAP_DRY_KG: f32 = 33_000.0;
    pub const EAP_BURN_S: f32 = 130.0;
    pub const EAP_ISP_VAC_S: f32 = 274.5;
    pub const EAP_ISP_SL_S: f32 = 250.0;
    pub const EAP_HEIGHT_M: f32 = 31.6;
    pub const EAP_RADIUS_M: f32 = 1.525;
    /// The cryogenic core stage (EPC): 175 t of hydrogen and oxygen, 14.7 t empty, 30.5 m
    /// tall, 5.4 m across; one Vulcain 2, 1 359 kN in vacuum (960 kN at sea level), Isp 434 s
    /// (318 s at sea level), lit seven seconds before the boosters.
    pub const EPC_PROPELLANT_KG: f32 = 175_000.0;
    pub const EPC_DRY_KG: f32 = 14_700.0;
    pub const VULCAIN_VAC_N: f32 = 1_359_000.0;
    pub const VULCAIN_SL_N: f32 = 960_000.0;
    pub const VULCAIN_ISP_VAC_S: f32 = 434.0;
    pub const VULCAIN_ISP_SL_S: f32 = 318.0;
    pub const VULCAIN_KG: f32 = 2_100.0;
    pub const EPC_HEIGHT_M: f32 = 30.5;
    pub const RADIUS_M: f32 = 2.7;
    /// The cryogenic upper stage (ESC-A): 14.9 t of hydrogen and oxygen, 4.54 t empty, one
    /// HM7B (67 kN, Isp 446 s, one start).
    pub const ESC_PROPELLANT_KG: f32 = 14_900.0;
    pub const ESC_DRY_KG: f32 = 4_540.0;
    pub const HM7B_N: f32 = 67_000.0;
    pub const HM7B_ISP_S: f32 = 446.0;
    pub const ESC_HEIGHT_M: f32 = 4.7;
    /// The vehicle equipment bay over it, with the guidance (950 kg, 1.56 m tall), and the
    /// long fairing (17 m, about 2.7 t).
    pub const VEB_KG: f32 = 950.0;
    pub const VEB_HEIGHT_M: f32 = 1.56;
    pub const FAIRING_KG: f32 = 2_700.0;
    pub const FAIRING_HEIGHT_M: f32 = 17.0;
    /// Liftoff: about 777 t.
    pub const LIFTOFF_KG: f64 = 777_000.0;
}

/// Where Webb's separation plane sits on the launcher (the top of the equipment bay), m.
pub const ARIANE_TOP_Y: f32 = ariane::EPC_HEIGHT_M + ariane::ESC_HEIGHT_M + ariane::VEB_HEIGHT_M;

/// The Ariane 5 ECA with Webb under its fairing on the pad.
///
/// Staging: Vulcain 2 and the boosters lit; liftoff; boosters away; fairing away; core stage
/// away and HM7B lit; Webb's separation (arming its thrusters).
pub fn ariane_webb_design() -> RocketDesign {
    use ariane as a;
    let lift = Vec3::new(0.0, ARIANE_TOP_Y, 0.0);
    let mut parts: Vec<PartSpec> = webb_parts()
        .into_iter()
        .map(|mut p| {
            p.position += lift;
            p
        })
        .collect();
    let veb_mid = ARIANE_TOP_Y - 0.5 * a::VEB_HEIGHT_M;
    let i = add(
        &mut parts,
        apart::VEB,
        "Vehicle equipment bay",
        PartKind::Structure,
        part::SEP,
        [0.0, veb_mid, 0.0],
        (a::RADIUS_M, a::VEB_HEIGHT_M, a::VEB_KG),
    );
    parts[i].top_radius_m = 1.3;
    // The stage's own hydrazine attitude thrusters hold and turn the stack once the core
    // stage is gone.
    parts[i].tank = Some(TankSpec::full(Propellant::Monoprop, 120.0));
    parts[i].rcs = Some(RcsSpec {
        thrust_n: 400.0,
        nozzles: 6,
        isp_s: 220.0,
        propellant: Propellant::Monoprop,
    });
    let esc_bottom = a::EPC_HEIGHT_M;
    let i = add(
        &mut parts,
        apart::ESC,
        "ESC-A upper stage",
        PartKind::Tank,
        apart::VEB,
        [0.0, esc_bottom + 0.5 * a::ESC_HEIGHT_M, 0.0],
        (a::RADIUS_M, a::ESC_HEIGHT_M, a::ESC_DRY_KG - 165.0),
    );
    parts[i].top_radius_m = 2.0;
    parts[i].tank = Some(TankSpec::full(Propellant::Hydrolox, a::ESC_PROPELLANT_KG));
    let i = add(
        &mut parts,
        apart::HM7B,
        "HM7B",
        PartKind::Engine,
        apart::ESC,
        [0.0, esc_bottom - 0.3, 0.0],
        (0.5, 2.0, 165.0),
    );
    parts[i].engine = Some(EngineSpec {
        thrust_vac_n: a::HM7B_N,
        thrust_sl_n: 25_000.0,
        isp_vac_s: a::HM7B_ISP_S,
        isp_sl_s: 200.0,
        gimbal_deg: 4.0,
        throttle_min: 1.0,
        propellant: Propellant::Hydrolox,
        ignitions: 1,
        spool_s: 2.0,
        axis: Vec3::Y,
        nozzle_radius_m: 0.495,
        nozzles: Vec::new(),
    });
    parts[i].stage = 4;
    // The interstage skirt goes with the core stage.
    let epc_top = a::EPC_HEIGHT_M;
    let i = add(
        &mut parts,
        apart::INTERSTAGE,
        "Interstage skirt",
        PartKind::Decoupler,
        apart::ESC,
        [0.0, epc_top - 1.0, 0.0],
        (a::RADIUS_M, 2.0, 700.0),
    );
    parts[i].decoupler = Some(DecouplerSpec {
        impulse_ns: 40_000.0,
        cut_parent: true,
    });
    parts[i].stage = 4;
    let tank_bottom = 3.0;
    let tank_top = epc_top - 2.0;
    let i = add(
        &mut parts,
        apart::EPC,
        "EPC core stage",
        PartKind::Tank,
        apart::INTERSTAGE,
        [0.0, 0.5 * (tank_bottom + tank_top), 0.0],
        (
            a::RADIUS_M,
            tank_top - tank_bottom,
            a::EPC_DRY_KG - a::VULCAIN_KG,
        ),
    );
    parts[i].tank = Some(TankSpec::full(Propellant::Hydrolox, a::EPC_PROPELLANT_KG));
    let i = add(
        &mut parts,
        apart::VULCAIN,
        "Vulcain 2",
        PartKind::Engine,
        apart::EPC,
        [0.0, 1.5, 0.0],
        (1.05, 3.0, a::VULCAIN_KG),
    );
    parts[i].engine = Some(EngineSpec {
        thrust_vac_n: a::VULCAIN_VAC_N,
        thrust_sl_n: a::VULCAIN_SL_N,
        isp_vac_s: a::VULCAIN_ISP_VAC_S,
        isp_sl_s: a::VULCAIN_ISP_SL_S,
        gimbal_deg: 6.0,
        throttle_min: 1.0,
        propellant: Propellant::Hydrolox,
        ignitions: 1,
        spool_s: 3.0,
        axis: Vec3::Y,
        nozzle_radius_m: 1.05,
        nozzles: Vec::new(),
    });
    parts[i].stage = 0;
    // The two boosters either side.
    let flow = a::EAP_PROPELLANT_KG / a::EAP_BURN_S;
    let eap_vac = flow * a::EAP_ISP_VAC_S * 9.806_65;
    let off = a::RADIUS_M + a::EAP_RADIUS_M + 0.35;
    for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
        let d = add(
            &mut parts,
            apart::EAP_SEP[k],
            "Booster attach",
            PartKind::RadialDecoupler,
            apart::EPC,
            [side * (a::RADIUS_M + 0.2), 22.0, 0.0],
            (0.25, 1.0, 150.0),
        );
        parts[d].decoupler = Some(DecouplerSpec {
            impulse_ns: 300_000.0,
            cut_parent: true,
        });
        parts[d].stage = 2;
        let i = add(
            &mut parts,
            apart::EAP[k],
            "EAP solid booster",
            PartKind::Booster,
            apart::EAP_SEP[k],
            [side * off, 0.5 * a::EAP_HEIGHT_M, 0.0],
            (a::EAP_RADIUS_M, a::EAP_HEIGHT_M, a::EAP_DRY_KG),
        );
        parts[i].top_radius_m = 0.3;
        parts[i].tank = Some(TankSpec::full(Propellant::Solid, a::EAP_PROPELLANT_KG));
        parts[i].engine = Some(EngineSpec {
            thrust_vac_n: eap_vac,
            thrust_sl_n: eap_vac * a::EAP_ISP_SL_S / a::EAP_ISP_VAC_S,
            isp_vac_s: a::EAP_ISP_VAC_S,
            isp_sl_s: a::EAP_ISP_SL_S,
            gimbal_deg: 6.0,
            throttle_min: 1.0,
            propellant: Propellant::Solid,
            ignitions: 1,
            spool_s: 0.3,
            axis: Vec3::Y,
            nozzle_radius_m: 1.5,
            nozzles: Vec::new(),
        });
        parts[i].stage = 0;
    }
    let i = add(
        &mut parts,
        apart::CLAMPS,
        "Launch table clamps",
        PartKind::LaunchClamp,
        apart::EPC,
        [0.0, 4.0, 3.2],
        (0.4, 4.0, 1.0),
    );
    parts[i].stage = 1;
    // The long fairing: two halves from the equipment bay's foot to over the telescope.
    let (f0, f1) = (
        esc_bottom + a::ESC_HEIGHT_M,
        esc_bottom + a::ESC_HEIGHT_M + a::FAIRING_HEIGHT_M,
    );
    for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
        let i = add(
            &mut parts,
            apart::FAIRING[k],
            "Fairing half",
            PartKind::Fairing,
            apart::VEB,
            [side * 1.35, 0.5 * (f0 + f1), 0.0],
            (a::RADIUS_M, f1 - f0, 0.5 * a::FAIRING_KG),
        );
        parts[i].top_radius_m = 0.3;
        parts[i].stage = 3;
    }
    let event = |name: &str, activate: Vec<u32>| StageEvent {
        name: name.into(),
        activate,
    };
    let mut lit = vec![apart::VULCAIN];
    lit.extend(apart::EAP);
    let stages = vec![
        event("Vulcain 2 and booster ignition", lit),
        event("Liftoff", vec![apart::CLAMPS]),
        event("Boosters away", apart::EAP_SEP.to_vec()),
        event("Fairing away", apart::FAIRING.to_vec()),
        event(
            "Core stage separation, HM7B ignition",
            vec![apart::INTERSTAGE, apart::HM7B],
        ),
        event("Webb separation", vec![part::SEP, part::SCAT]),
    ];
    for p in parts.iter_mut() {
        let name = match p.part {
            apart::VEB => "veb",
            apart::ESC => "esc",
            apart::HM7B => "hm7b",
            apart::INTERSTAGE => "isa",
            apart::EPC => "epc",
            apart::VULCAIN => "vulcain",
            x if apart::FAIRING.contains(&x) => "fairing",
            x if apart::EAP.contains(&x) => "eap",
            x if apart::EAP_SEP.contains(&x) => "eapsep",
            _ => continue,
        };
        p.catalog = format!("ariane:{name}");
    }
    RocketDesign {
        name: "Ariane 5 ECA with the James Webb Space Telescope".into(),
        parts,
        stages,
    }
}

// ---------------------------------------------------------------- the dates and numbers

/// Webb's flight as flown (UTC) and what it came to.
pub mod flight {
    /// Liftoff from Kourou's ELA-3, 25 December 2021 at 12:20 UTC (flight VA256).
    pub const LAUNCH_UTC: (i64, i64, i64, i64, i64) = (2021, 12, 25, 12, 20);
    /// Seconds after liftoff (VA256): boosters away, fairing away, core stage cut-off, the
    /// upper stage lit, its cut-off, Webb's separation, its solar array out.
    pub const EAP_AWAY_S: f64 = 141.0;
    pub const FAIRING_S: f64 = 199.0;
    pub const EPC_CUTOFF_S: f64 = 515.0;
    pub const HM7B_S: f64 = 525.0;
    pub const HM7B_CUTOFF_S: f64 = 1_485.0;
    pub const SEPARATION_S: f64 = 1_656.0;
    pub const ARRAY_S: f64 = 1_980.0;
    /// The three course corrections: MCC-1a at L+12.5 h (20.0 m/s, 65 minutes), MCC-1b at
    /// L+2.5 days (2.77 m/s, 9.5 minutes), MCC-2 at L+30.3 days (1.46 m/s, 5 minutes) on 24
    /// January 2022 at 19:00 UTC, the last putting it into its orbit round L2.
    pub const MCCS: [(&str, f64, f64); 3] = [
        ("MCC-1a", 12.5 * 3_600.0, 20.0),
        ("MCC-1b", 2.5 * 86_400.0, 2.77),
        ("MCC-2", 30.3 * 86_400.0, 1.46),
    ];
    /// Station-keeping: a burn about every 21 days, some 2.5 m/s a year.
    pub const STATION_KEEPING_DAYS: f64 = 21.0;
    pub const STATION_KEEPING_MS_YEAR: f64 = 2.5;
    /// The unfolding, days after liftoff (NASA's deployment timeline): the high-gain antenna,
    /// the sunshield's pallets down, its tower out, the momentum flap, the covers off and its
    /// booms out, its five layers drawn tight, the secondary mirror, the instrument radiator,
    /// the primary mirror's two wings.
    pub const DEPLOY: [(&str, f64); 11] = [
        ("high-gain antenna out", 1.1),
        ("sunshield pallets down", 3.0),
        ("tower extended", 4.0),
        ("momentum flap out", 4.9),
        ("sunshield covers off", 5.4),
        ("sunshield booms out", 6.1),
        ("sunshield tensioned", 9.9),
        ("secondary mirror out", 11.0),
        ("instrument radiator out", 12.0),
        ("port mirror wing in place", 13.0),
        ("starboard mirror wing in place", 14.0),
    ];
    /// The first full-colour pictures, 12 July 2022 (the trip here ends with them).
    pub const FIRST_IMAGES_UTC: (i64, i64, i64, i64, i64) = (2022, 7, 12, 14, 30);
    /// The orbit round L2: about six months round; at most some 832 000 km across the Sun
    /// line and 520 000 km out of the ecliptic.
    pub const HALO_PERIOD_DAYS: f64 = 180.0;
    pub const HALO_Y_MAX_M: f64 = 832_000e3;
    pub const HALO_Z_MAX_M: f64 = 520_000e3;
}

/// Liftoff on Webb's day and time (space clock).
pub fn launch_t() -> f64 {
    let (y, mo, d, h, mi) = flight::LAUNCH_UTC;
    clock_at(y, mo, d, h, mi, 0.0)
}

fn clock5(d: (i64, i64, i64, i64, i64)) -> f64 {
    clock_at(d.0, d.1, d.2, d.3, d.4, 0.0)
}

// ---------------------------------------------------------------- the plan

/// The height of the path's lowest point (the injection), m.
pub const PERIGEE_M: f64 = 250_000.0;
/// The launch azimuth when no plan is at hand: due east, as Webb's from Kourou.
pub const AZIMUTH_DEG: f64 = 90.0;
/// The azimuths the plan may fly, degrees: due east to the range's southern limit. From
/// Kourou, at 5° N, a due-east climb puts the path's far end close enough to the ecliptic for
/// a small orbit round L2. From the range's pad at 28.6° N the same climb sends the far end
/// 18° south of the equator while the point opposite the Sun in December is 23° north of it,
/// and the orbit round L2 comes out 880,000 km out of the ecliptic, far past Webb's limit: a
/// climb to the south-east tilts the far end north.
pub const AZIMUTHS_DEG: [f64; 4] = [90.0, 100.0, 110.0, 120.0];
/// Where the path out has its lowest point, as this ascent flies it from the range's pad
/// (passed during the upper stage's burn, which cuts off 1 000 km up and climbing, at
/// L+1 507 s): this long after liftoff, this far round from the pad along the launch plane
/// (measured from the flown climb: see the ascent test).
pub const INJECTION_S: f64 = 1_081.0;
pub const INJECTION_DEG: f64 = 50.73;
/// The burn aimed short: the climb leaves the path out this much short of the speed the
/// way to L2 needs at the injection, m/s, so that MCC-1a adds what the aim held back (Webb's
/// launch was aimed short so its thrusters, which can only push it away from the Sun, need
/// never brake an overshoot).
pub const AIM_SHORT_MS: f64 = 3.5;
/// The climb's apoapsis when no plan is at hand (flown by hand off Webb's day), m.
pub const DEFAULT_APOAPSIS_M: f64 = 1.1e9;

/// The launch: liftoff, the climb's target (the lowest and highest heights of the path out)
/// and the path's lowest point and speed as planned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WebbLaunch {
    pub launch: f64,
    /// The injection as planned: place and velocity against Earth (inertial), its time.
    pub r: DVec3,
    pub v: DVec3,
    pub t: f64,
    /// The push along the injection's velocity that balances the path at L2 (the speed it
    /// was aimed short by, with the sign turned).
    pub short_ms: f64,
    /// The climb's azimuth, degrees.
    pub azimuth_deg: f64,
    /// Apoapsis height the climb is guided to, m.
    pub apoapsis_m: f64,
    /// Days to L2's neighbourhood and the orbit's reach across the Sun line and out of the
    /// ecliptic as planned, m.
    pub arrive_days: f64,
    pub y_max: f64,
    pub z_max: f64,
}

/// The injection as the ascent flies it for liftoff at `launch`: the pad carried round by
/// Earth's turn, along the launch plane by [`INJECTION_DEG`], moving along it horizontally at
/// the speed of a path with its high point `ra` from Earth's centre, for a climb toward
/// azimuth `az` (degrees).
pub fn injection(p: &TripPlanets, launch: f64, ra: f64, az: f64) -> (DVec3, DVec3, f64) {
    let e = p.earth;
    let mu = p.list[e].mu;
    let turn = bodies_at(&p.list, launch)[e].orientation;
    let up = turn * dir_from_lat_lon(crate::PAD_LAT_DEG, crate::PAD_LON_DEG);
    let n = launch_plane(
        &p.list,
        e,
        crate::PAD_LAT_DEG,
        crate::PAD_LON_DEG,
        az,
        launch,
    );
    let along = |a: f64| DQuat::from_axis_angle(n, a) * up;
    let th = INJECTION_DEG.to_radians();
    let d = along(th);
    let fwd = (along(th + 1e-4) - d).normalize();
    let rp = p.list[e].radius_m + PERIGEE_M;
    let vp = (mu * (2.0 / rp - 2.0 / (rp + ra))).sqrt();
    (d * rp, fwd * vp, launch + INJECTION_S)
}

/// Webb's halo limits: the orbit round L2 may reach this far across the Sun line and out of
/// the ecliptic, m (the sunshield keeps the Sun, Earth and Moon behind it).
pub const HALO_LIMIT_Y_M: f64 = 832e6;
pub const HALO_LIMIT_Z_M: f64 = 520e6;

impl WebbLaunch {
    /// How full the orbit round L2 fills Webb's limits (1 at the edge of the worse one).
    pub fn fill(&self) -> f64 {
        (self.y_max / HALO_LIMIT_Y_M).max(self.z_max / HALO_LIMIT_Z_M)
    }
}

/// Webb's launch on its day, from the range's pad: of liftoffs round the clock (every hour,
/// toward each of [`AZIMUTHS_DEG`], then every ten minutes about the best), the one whose path
/// out comes to L2 in three to six weeks into the orbit that fills
/// [Webb's limits](WebbLaunch::fill) least; the climb's target aimed [`AIM_SHORT_MS`] short of
/// the balance. (From Kourou, Webb's geometry put liftoff at 12:20 UTC.)
pub fn webb_launch(p: &TripPlanets) -> Option<WebbLaunch> {
    let (y, mo, d, _, _) = flight::LAUNCH_UTC;
    let start = clock_at(y, mo, d, 0, 0, 0.0);
    let ra0 = 1.4e9;
    let mut best: Option<WebbLaunch> = None;
    let consider = |launch: f64, az: f64, best: &mut Option<WebbLaunch>| {
        if let Some(l) = launch_at(p, launch, ra0, az)
            && (21.0..42.0).contains(&l.arrive_days)
            && best.as_ref().is_none_or(|b| l.fill() < b.fill())
        {
            *best = Some(l);
        }
    };
    for az in AZIMUTHS_DEG {
        for k in 0..24 {
            consider(start + 3_600.0 * k as f64, az, &mut best);
        }
    }
    let (mid, az) = best.as_ref().map(|b| (b.launch, b.azimuth_deg))?;
    for k in -5..=5 {
        if k != 0 {
            consider(mid + 600.0 * k as f64, az, &mut best);
        }
    }
    best
}

/// The plan for liftoff at `launch` toward azimuth `az` (see [`webb_launch`]).
pub fn launch_at(p: &TripPlanets, launch: f64, ra0: f64, az: f64) -> Option<WebbLaunch> {
    let e = p.earth;
    let day = 86_400.0;
    let mu = p.list[e].mu;
    let (r, v, t) = injection(p, launch, ra0, az);
    let fwd = v.normalize();
    let k = balance_push(&p.list, e, e, r, v, t, fwd, 30.0 * day, 200.0 * day)?;
    let v_bal = v + fwd * k;
    let track = engine_space::halo::turning_track(&p.list, e, e, r, v_bal, t, t + 200.0 * day, day);
    let f0 = Turning::of(&p.list, e, t)?;
    let (mut y_max, mut z_max) = (0.0f64, 0.0f64);
    let mut arrive_days = f64::NAN;
    for (tt, at) in &track {
        let off = *at - DVec3::X * f0.l2;
        if arrive_days.is_nan() && off.x > -0.3e9 {
            arrive_days = (tt - t) / day;
        }
        if tt - t > 40.0 * day {
            y_max = y_max.max(off.y.abs());
            z_max = z_max.max(off.z.abs());
        }
    }
    // The climb's target: the balance's speed less the aim short.
    let vp = v_bal.length() - AIM_SHORT_MS;
    let rp = r.length();
    let a = 1.0 / (2.0 / rp - vp * vp / mu);
    let ra = 2.0 * a - rp;
    Some(WebbLaunch {
        launch,
        r,
        v: v_bal,
        t,
        short_ms: AIM_SHORT_MS,
        azimuth_deg: az,
        apoapsis_m: ra - p.list[e].radius_m,
        arrive_days,
        y_max,
        z_max,
    })
}

/// The Ariane 5 ECA's climb straight onto the path out: the boosters' turn hands over to the
/// closed-loop guidance as they go, which steers the core stage and then the upper stage to
/// the injection at the path's lowest point.
pub fn webb_ascent(apoapsis_m: f64, azimuth_deg: f64) -> AscentGuidance {
    AscentGuidance {
        periapsis_m: PERIGEE_M,
        apoapsis_m,
        cutoff_m: CUTOFF_M,
        azimuth_deg: azimuth_deg as f32,
        max_accel_g: 4.5,
        handover_gamma_deg: HANDOVER_GAMMA_DEG,
        guided_from_press: Some(2),
        ..AscentGuidance::circular(PERIGEE_M, azimuth_deg as f32)
    }
}

/// The upper stage cuts off on the way up from the path's lowest point, this high, m: its
/// 0.26 g can't hold a heavy stack down at the lowest point for sixteen minutes (a cut-off
/// there, held level, ends some 600 m/s short of even a transfer to geostationary orbit), so
/// it burns on, climbing. Cut off lower, at 700 km, the guidance's best path dived back into
/// the air at 8 km/s after the core stage's arc; at 1 000 km it bottoms out at 100 km.
pub const CUTOFF_M: f64 = 1_000_000.0;

/// The climb angle the boosters hand over at, degrees: a lofted climb, as Ariane 5 flies,
/// for its core stage (0.8 g once the boosters are gone) to arc up to some 230 km.
pub const HANDOVER_GAMMA_DEG: f32 = 40.0;

// ---------------------------------------------------------------- the trip

/// Where the trip is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WebbPhase {
    /// On the path out with the upper stage, waiting for separation.
    #[default]
    Injected,
    /// Free, on the way out to L2, unfolding.
    Cruise,
    /// In orbit round L2 (MCC-2 flown), kept on station.
    Orbit,
    /// The first pictures' day reached: the trip is flown.
    Done,
    Failed,
}

/// A course correction or station-keeping burn as planned (and flown).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WebbBurn {
    pub name: String,
    pub t: f64,
    /// The push planned, m/s, and its angle from straight away from the Sun, degrees.
    pub planned_ms: f64,
    pub sun_deg: f64,
    pub flown_ms: f64,
    /// Webb's own for the course corrections, m/s.
    pub webb_ms: f64,
    /// Not flown (the push would have been toward the Sun, or too small).
    pub waived: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum Task {
    Burn(BurnSpec),
    Separate {
        at: f64,
    },
    Array {
        at: f64,
    },
    Deploy {
        at: f64,
        what: &'static str,
    },
    /// A course correction toward L2 (MCC-1a, MCC-1b).
    Correct {
        at: f64,
        k: usize,
    },
    /// MCC-2 (k = 2) and the station-keeping burns after it: along the Sun line.
    Station {
        at: f64,
        k: usize,
    },
    Done {
        at: f64,
    },
}

impl Task {
    fn at(&self) -> f64 {
        match self {
            Task::Burn(b) => b.ignite,
            Task::Separate { at }
            | Task::Array { at }
            | Task::Deploy { at, .. }
            | Task::Correct { at, .. }
            | Task::Station { at, .. }
            | Task::Done { at } => *at,
        }
    }

    fn what(&self) -> String {
        match self {
            Task::Burn(b) => b.name.into(),
            Task::Separate { .. } => "separation".into(),
            Task::Array { .. } => "solar array out".into(),
            Task::Deploy { what, .. } => (*what).into(),
            Task::Correct { k, .. } => flight::MCCS[*k].0.into(),
            Task::Station { k: 2, .. } => "MCC-2".into(),
            Task::Station { .. } => "station-keeping".into(),
            Task::Done { .. } => "the first pictures".into(),
        }
    }
}

/// The orbit round L2 as flown: its reach from L2 along the Sun line, across it (in the
/// ecliptic) and out of the ecliptic, m.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Reach {
    pub x_min: f64,
    pub x_max: f64,
    pub y_max: f64,
    pub z_max: f64,
}

/// Put on the launcher on its path out (with the simulation focus) to fly Webb to L2.
#[derive(Component, Debug, Clone)]
pub struct WebbTrip {
    pub phase: WebbPhase,
    pub launch_t: f64,
    pub burns: Vec<BurnRecord>,
    pub planned: Vec<WebbBurn>,
    pub notes: Vec<String>,
    pub next_at: f64,
    /// Samples: space clock, the place in the turning frame against Earth (x out along the
    /// Sun line, z out of the ecliptic), the place against the Sun.
    pub track: Vec<(f64, DVec3, DVec3)>,
    /// The moments that matter, as they came.
    pub marks: Vec<(&'static str, f64)>,
    /// The orbit round L2 since MCC-2.
    pub reach: Reach,
    /// Distance from Earth now, m, and the farthest yet.
    pub from_earth_m: f64,
    pub farthest_m: f64,
    queue: VecDeque<Task>,
    active: Option<Flying>,
    seen: Option<Seen>,
    mapped_at: f64,
    held: Option<&'static str>,
    sk_count: usize,
}

/// Station-keeping burns lean the orbit this far back toward the Sun, m/s, so each pushes it
/// away from the Sun (see [`engine_space::halo::station_keeping`]).
pub const LEAN_MS: f64 = 0.02;
/// The balance is judged over this long ahead, s.
pub const HORIZON_S: f64 = 300.0 * 86_400.0;
/// Below this a burn is not flown, m/s.
const WAIVE_BELOW_MS: f64 = 0.002;

impl WebbTrip {
    pub fn new(launch_t: f64) -> Self {
        let mut queue = VecDeque::new();
        queue.push_back(Task::Separate {
            at: launch_t + flight::SEPARATION_S,
        });
        queue.push_back(Task::Array {
            at: launch_t + flight::ARRAY_S,
        });
        for (what, d) in flight::DEPLOY {
            queue.push_back(Task::Deploy {
                at: launch_t + d * 86_400.0,
                what,
            });
        }
        for k in 0..2 {
            queue.push_back(Task::Correct {
                at: launch_t + flight::MCCS[k].1,
                k,
            });
        }
        queue.push_back(Task::Station {
            at: launch_t + flight::MCCS[2].1,
            k: 2,
        });
        queue.push_back(Task::Done {
            at: clock5(flight::FIRST_IMAGES_UTC),
        });
        let mut m = Self {
            phase: WebbPhase::Injected,
            launch_t,
            burns: Vec::new(),
            planned: Vec::new(),
            notes: Vec::new(),
            next_at: 0.0,
            track: Vec::new(),
            marks: Vec::new(),
            reach: Reach::default(),
            from_earth_m: 0.0,
            farthest_m: 0.0,
            queue,
            active: None,
            seen: None,
            mapped_at: 0.0,
            held: None,
            sk_count: 0,
        };
        m.sort();
        m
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

    /// Station-keeping burns flown (and waived) so far.
    pub fn station_keeping(&self) -> impl Iterator<Item = &WebbBurn> {
        self.planned.iter().filter(|b| b.name.starts_with("SK-"))
    }

    fn note(&mut self, t: f64, s: String) {
        let d = (t - self.launch_t) / 86_400.0;
        engine::core::log::info!("webb trip, L+{d:.3} d: {s}");
        self.notes.push(format!("L+{d:.3} d: {s}"));
    }

    fn fail(&mut self, t: f64, s: String) {
        self.note(t, format!("failed: {s}"));
        self.phase = WebbPhase::Failed;
        self.queue.clear();
        self.active = None;
    }

    fn sort(&mut self) {
        self.queue
            .make_contiguous()
            .sort_by(|a, b| a.at().total_cmp(&b.at()));
    }
}

/// Put on a launcher on the pad with its ascent guidance: on the path out, [`WebbTrip`] takes
/// over.
#[derive(Component, Debug, Clone, Copy)]
pub struct WebbAfterOrbit {
    pub launch_t: f64,
}

fn after_orbit(mut commands: Commands, q: Query<(Entity, &AscentGuidance, &WebbAfterOrbit)>) {
    for (e, g, a) in &q {
        if g.phase == engine_vehicles::rocket::AscentPhase::Orbit {
            commands
                .entity(e)
                .insert(WebbTrip::new(a.launch_t))
                .remove::<WebbAfterOrbit>();
        }
    }
}

pub struct WebbPlugin;

impl Plugin for WebbPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            fly_webb
                .in_set(engine_vehicles::VehicleSet::Controls)
                .after(engine_vehicles::rocket::guidance::ascent_system),
        )
        .add_systems(
            Update,
            (warp_webb, after_orbit, crate::mars_trip::insert_planets),
        )
        .add_systems(PostUpdate, observe_webb.after(engine_space::SpacePlaced));
    }
}

fn observe_webb(
    clock: Res<SpaceClock>,
    space: Option<Res<SpaceState>>,
    planets: Option<Res<TripPlanets>>,
    gravity: Res<Gravity>,
    mut q: Query<(&mut WebbTrip, &Transform, &Velocity)>,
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
        m.from_earth_m = seen.earth.0.length();
        m.farthest_m = m.farthest_m.max(m.from_earth_m);
        if let Some(f) = Turning::of(&p.list, p.earth, t) {
            let (rr, _) = f.to_turning(seen.earth.0, seen.earth.1);
            let gap = if m.phase == WebbPhase::Orbit {
                86_400.0
            } else if t - m.launch_t < 2.0 * 86_400.0 {
                1_800.0
            } else {
                6.0 * 3_600.0
            };
            if m.track.last().is_none_or(|l| t - l.0 >= gap) {
                m.track.push((t, rr, seen.sun.0));
            }
            if m.phase == WebbPhase::Orbit {
                let off = rr - DVec3::X * f.l2;
                let first = m.reach == Reach::default();
                let x = &mut m.reach;
                x.x_min = if first { off.x } else { x.x_min.min(off.x) };
                x.x_max = if first { off.x } else { x.x_max.max(off.x) };
                x.y_max = x.y_max.max(off.y.abs());
                x.z_max = x.z_max.max(off.z.abs());
            }
        }
        m.seen = Some(seen);
        m.mapped_at = clock.seconds;
    }
}

/// Drives the time warp toward the next event that wants real time (a burn, or a film's
/// picture through [`crate::juno::WarpTo`]).
pub fn warp_webb(
    time: Res<Time>,
    mut clock: ResMut<SpaceClock>,
    q: Query<&WebbTrip>,
    to: Option<Res<crate::juno::WarpTo>>,
) {
    let Some(m) = q
        .iter()
        .find(|m| !matches!(m.phase, WebbPhase::Done | WebbPhase::Failed))
    else {
        return;
    };
    let dt = time.delta_secs_f64().max(1e-3);
    let mut next = m.next_at;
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

/// The way Webb may push nearest `want` (inertial, unit): within
/// [`spacecraft::SUN_PITCH_MAX_DEG`] of straight away from the Sun (`away`, unit).
pub fn allowed(want: DVec3, away: DVec3) -> DVec3 {
    let max = spacecraft::SUN_PITCH_MAX_DEG.to_radians();
    let off = want.angle_between(away);
    if off <= max {
        return want;
    }
    let side = (want - away * want.dot(away)).normalize_or(away.any_orthonormal_vector());
    away * max.cos() + side * max.sin()
}

type WebbShip<'a> = (
    Entity,
    &'a mut WebbTrip,
    &'a mut Rocket,
    &'a mut VehicleControls,
    &'a VehicleForces,
    Has<AscentGuidance>,
);

#[allow(clippy::too_many_arguments)]
fn fly_webb(
    mut commands: Commands,
    space: Option<Res<SpaceState>>,
    gravity: Res<Gravity>,
    planets: Option<Res<TripPlanets>>,
    bodies: Option<Res<TripBodies>>,
    mut q: Query<WebbShip>,
) {
    let (Some(space), Some(p), Some(tb)) = (space, planets, bodies) else {
        return;
    };
    for (e, mut m, mut rocket, mut controls, forces, guided) in &mut q {
        let m = &mut *m;
        if matches!(m.phase, WebbPhase::Done | WebbPhase::Failed) {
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
                if let Some(c) = m.planned.iter_mut().rev().find(|c| c.name == name) {
                    c.flown_ms = record.flown_dv;
                }
                m.burns.push(record);
                if name == "MCC-2" {
                    m.phase = WebbPhase::Orbit;
                    m.marks.push(("in orbit round L2", t));
                    m.note(
                        t,
                        format!(
                            "in orbit round L2: {:.0} km from Earth",
                            seen.earth.0.length() / 1e3
                        ),
                    );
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
        if let Task::Burn(spec) = &task {
            m.next_at = m
                .next_at
                .min(spec.ignite - (crate::mission::TURN_S - crate::mission::LEAD_S));
            if t >= spec.ignite - crate::mission::TURN_S {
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
                        "{} ignition; {:.1} kg of propellant aboard",
                        spec.name, rocket.telemetry.propellant_kg
                    ),
                );
                m.active = Some(Flying::new(spec, t));
            }
            continue;
        }
        // Between events: free, the sunshield to the Sun (the telescope's side away from it).
        let body = holding(&seen, &p, t);
        if m.since("separation", t).is_some() {
            let (r, _) = against(&seen, &p, body);
            crate::mission::point(
                &mut rocket,
                &space,
                &tb,
                seen.sun.0.normalize(),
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
            Task::Separate { .. } => {
                rocket.own_axes_on_release = true;
                rocket.stage_requests += 1;
                m.marks.push(("separation", t));
                m.phase = WebbPhase::Cruise;
                m.note(
                    t,
                    format!(
                        "Webb separates from the upper stage, {:.0} km up, {:.0} m/s from \
                         Earth's centre",
                        (seen.earth.0.length() - p.list[p.earth].radius_m) / 1e3,
                        seen.earth.1.length()
                    ),
                );
            }
            Task::Array { .. } => {
                m.marks.push(("solar array out", t));
                m.note(
                    t,
                    "the solar array unfolds: Webb makes its own power".into(),
                );
            }
            Task::Deploy { what, .. } => {
                m.marks.push((what, t));
                m.note(
                    t,
                    format!("{what}, {:.0} km out", seen.earth.0.length() / 1e3),
                );
            }
            Task::Correct { k, .. } => {
                let (name, _, webb_ms) = flight::MCCS[k];
                let (r, v) = against(&seen, &p, body);
                let away = seen.sun.0.normalize();
                let dir = allowed(seen.earth.1.normalize(), away);
                // Balanced at L2 from a month after liftoff on, for the horizon.
                let after = (m.launch_t + 30.0 * 86_400.0 - t).max(0.0);
                // MCC-1a balances the path; MCC-1b leaves Webb's 1.46 m/s for MCC-2, so that
                // one also pushes away from the Sun whatever this one's error.
                let push = if k == 0 {
                    balance_push(&p.list, p.earth, body, r, v, t, dir, after, HORIZON_S)
                } else {
                    let at = m.launch_t + flight::MCCS[2].1;
                    let then = flight::MCCS[2].2 + LEAN_MS;
                    insertion_push(&p.list, p.earth, body, r, v, t, dir, at, then, HORIZON_S)
                };
                let mut rec = WebbBurn {
                    name: name.into(),
                    t,
                    webb_ms,
                    sun_deg: dir.angle_between(away).to_degrees(),
                    ..Default::default()
                };
                match push {
                    Some(k) if k > WAIVE_BELOW_MS => {
                        rec.planned_ms = k;
                        m.note(
                            t,
                            format!(
                                "{name}: {k:.2} m/s (Webb's: {webb_ms:.2}), {:.0}° from straight \
                                 away from the Sun",
                                rec.sun_deg
                            ),
                        );
                        m.planned.push(rec);
                        m.queue.push_front(Task::Burn(BurnSpec {
                            name,
                            ignite: t + crate::mission::TURN_S,
                            aim: Aim::Gain { body, dv: dir * k },
                            cutoff: Cutoff::Flown,
                            planned_dv: k,
                            rcs: false,
                        }));
                    }
                    Some(k) => {
                        rec.planned_ms = k;
                        rec.waived = true;
                        m.planned.push(rec);
                        m.note(
                            t,
                            format!("{name} waived: {k:.3} m/s would do (Webb's: {webb_ms:.2})"),
                        );
                    }
                    None => m.fail(t, format!("{name}: no push balances the path at L2")),
                }
            }
            Task::Station { k, .. } => {
                let name: &'static str = if k == 2 {
                    "MCC-2"
                } else {
                    m.sk_count += 1;
                    leak_name(format!("SK-{}", m.sk_count))
                };
                let (r, v) = against(&seen, &p, body);
                let Some(fr) = Turning::of(&p.list, p.earth, t) else {
                    continue;
                };
                let push = station_keeping(&p.list, p.earth, body, r, v, t, HORIZON_S, LEAN_MS);
                let mut rec = WebbBurn {
                    name: name.into(),
                    t,
                    webb_ms: if k == 2 { flight::MCCS[2].2 } else { 0.0 },
                    ..Default::default()
                };
                let next = t + flight::STATION_KEEPING_DAYS * 86_400.0;
                m.queue.push_back(Task::Station { at: next, k: 3 });
                m.sort();
                match push {
                    Some(k) if k > WAIVE_BELOW_MS => {
                        rec.planned_ms = k;
                        m.note(t, format!("{name}: {k:.3} m/s away from the Sun"));
                        m.planned.push(rec);
                        m.queue.push_front(Task::Burn(BurnSpec {
                            name,
                            ignite: t + crate::mission::TURN_S,
                            aim: Aim::Gain { body, dv: fr.x * k },
                            cutoff: Cutoff::Flown,
                            planned_dv: k,
                            rcs: false,
                        }));
                    }
                    Some(k) => {
                        rec.planned_ms = k;
                        rec.waived = true;
                        m.planned.push(rec);
                        m.note(
                            t,
                            format!(
                                "{name} waived: {k:.3} m/s (it would push toward the Sun, \
                                 or is too small to fly)"
                            ),
                        );
                    }
                    None => m.fail(t, format!("{name}: no burn keeps the orbit round L2")),
                }
                if name == "MCC-2" && push.is_some_and(|x| x <= WAIVE_BELOW_MS) {
                    m.phase = WebbPhase::Orbit;
                    m.marks.push(("in orbit round L2", t));
                }
            }
            Task::Done { .. } => {
                m.phase = WebbPhase::Done;
                m.marks.push(("first pictures", t));
                let sk: Vec<f64> = m
                    .station_keeping()
                    .filter(|b| !b.waived)
                    .map(|b| b.flown_ms)
                    .collect();
                let x = m.reach;
                m.note(
                    t,
                    format!(
                        "the first pictures' day: {} station-keeping burns, {:.3} m/s in all; \
                         the orbit reaches {:.0} km across the Sun line and {:.0} km out of \
                         the ecliptic, {:.0} to {:.0} km along it from L2",
                        sk.len(),
                        sk.iter().sum::<f64>(),
                        x.y_max / 1e3,
                        x.z_max / 1e3,
                        x.x_min / 1e3,
                        x.x_max / 1e3
                    ),
                );
            }
            Task::Burn(_) => {}
        }
    }
}

/// A burn's name for its record (station-keeping burns are numbered as they come; a trip has
/// a few dozen at most).
fn leak_name(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}
