//! Starship's fifth flight test (13 October 2024) flown on the range: Super Heavy lifts the
//! ship off the launch mount beside its tower, the ship lights its six Raptors while still on
//! the booster (hot staging) and goes on round the world on a suborbital path; the booster
//! burns back to the launch site and the tower's two arms catch it out of the air. The ship
//! comes back into the air belly first an hour later, falls flat on its flaps, flips upright
//! on its engines and comes down standing on the sea.
//!
//! The range's pad is LC-39A at the Cape, where SpaceX is building Starship's Florida tower;
//! the fifth flight flew from Starbase in Texas, two and a half degrees further south. The
//! engine's Earth is not the real one's geography, so the ship comes down in the engine's
//! ocean where its path takes it.

use engine::prelude::*;
use engine::world::SimulationFocus;
use engine::world::physics::{BodyKind, Collider, RigidBody, Velocity};
use engine_vehicles::rocket::{
    AscentGuidance, AscentPhase, BellyflopGuidance, DecouplerSpec, EngineSpec, FinSpec,
    LandingGuidance, LandingPhase, PartKind, PartSpec, Propellant, RcsSpec, Rocket, RocketDesign,
    StageEvent, TankSpec,
};

/// Part numbers of Starship's design.
pub mod part {
    pub const SHIP_AVIONICS: u32 = 200;
    pub const SHIP_TANK: u32 = 201;
    pub const SHIP_NOSE: u32 = 202;
    pub const FORWARD_FLAPS: u32 = 203;
    pub const AFT_FLAPS: u32 = 204;
    pub const SHIP_RSL: u32 = 205;
    pub const SHIP_RVAC: u32 = 206;
    pub const HOT_STAGE: u32 = 207;
    pub const HOT_STAGE_JETTISON: u32 = 208;
    pub const BOOSTER_TANK: u32 = 209;
    pub const BOOSTER_AVIONICS: u32 = 210;
    pub const GRID_FINS: u32 = 211;
    pub const BOOSTER_RAPTORS: u32 = 212;
    pub const CLAMPS: u32 = 213;
}

/// The vehicles' numbers (Wikipedia's Super Heavy and Raptor articles; Everyday Astronaut's
/// Flight 5 preview). The ship's empty mass is not published: about 115 t is assumed.
pub mod vehicle {
    /// Raptor 2: 2 256 kN at sea level, 2 530 kN in vacuum, Isp 327 / 347 s, 1 630 kg,
    /// throttles to 40 %.
    pub const RAPTOR_SL_N: f32 = 2_256_000.0;
    pub const RAPTOR_VAC_N: f32 = 2_530_000.0;
    pub const RAPTOR_ISP_SL_S: f32 = 327.0;
    pub const RAPTOR_ISP_VAC_S: f32 = 347.0;
    pub const RAPTOR_KG: f32 = 1_630.0;
    pub const RAPTOR_MIN: f32 = 0.4;
    /// Raptor Vacuum: about 2.6 MN and Isp 380 s in vacuum (its big bell cannot run at sea
    /// level for long).
    pub const RVAC_N: f32 = 2_600_000.0;
    pub const RVAC_ISP_S: f32 = 380.0;
    pub const RVAC_KG: f32 = 2_000.0;
    /// Super Heavy: 9 m across, 71 m tall with the hot-staging ring (1.8 m), 275 t empty,
    /// 3 400 t of methane and oxygen, 33 Raptors (the inner 13 gimbal and relight), four
    /// grid fins of about 3 t each.
    pub const RADIUS_M: f32 = 4.5;
    pub const BOOSTER_LENGTH_M: f32 = 69.0;
    pub const BOOSTER_DRY_KG: f32 = 275_000.0;
    pub const BOOSTER_PROPELLANT_KG: f32 = 3_400_000.0;
    pub const GRID_FIN_KG: f32 = 3_000.0;
    pub const HOT_STAGE_LENGTH_M: f32 = 1.8;
    /// The hot-staging ring's mass is not published: about 9 t.
    pub const HOT_STAGE_KG: f32 = 9_000.0;
    /// The ship: 50 m tall, 1 200 t of propellant, three sea-level Raptors and three
    /// Raptor Vacuums, two forward and two aft flaps.
    pub const SHIP_LENGTH_M: f32 = 50.0;
    pub const SHIP_DRY_KG: f32 = 115_000.0;
    pub const SHIP_PROPELLANT_KG: f32 = 1_200_000.0;
    /// The hardpoints the tower's arms catch the booster by, from its engines' plane, m:
    /// just under the grid fins.
    pub const PINS_Y: f32 = 63.5;
}

/// Flight 5 as flown (Wikipedia's timeline; times after liftoff, s).
pub mod flight {
    /// Liftoff, 13 October 2024 at 12:25:00 UTC.
    pub const LAUNCH_UTC: (i64, i64, i64, i64, i64) = (2024, 10, 13, 12, 25);
    pub const MAX_Q_S: f64 = 62.0;
    pub const MECO_S: f64 = 155.0;
    pub const HOT_STAGING_S: f64 = 160.0;
    pub const BOOSTBACK_START_S: f64 = 165.0;
    pub const BOOSTBACK_END_S: f64 = 221.0;
    pub const RING_AWAY_S: f64 = 223.0;
    pub const BOOSTER_TRANSONIC_S: f64 = 368.0;
    pub const LANDING_BURN_S: f64 = 390.0;
    pub const CATCH_S: f64 = 414.0;
    pub const SECO_S: f64 = 507.0;
    pub const ENTRY_S: f64 = 2_883.0;
    pub const SHIP_MAX_Q_S: f64 = 3_650.0;
    pub const SHIP_TRANSONIC_S: f64 = 3_754.0;
    pub const SHIP_SUBSONIC_S: f64 = 3_823.0;
    pub const FLIP_S: f64 = 3_915.0;
    pub const SHIP_LANDING_BURN_S: f64 = 3_920.0;
    pub const SPLASHDOWN_S: f64 = 3_940.0;
    /// Staging about 69 km up; the ship's apogee 212 km.
    pub const STAGING_ALT_M: f64 = 69_000.0;
    pub const APOGEE_M: f64 = 212_000.0;
    /// Launch azimuth from Starbase, degrees (east, a little south of it).
    pub const AZIMUTH_DEG: f32 = 97.0;
}

/// The launch mount and the tower beside it (range axes at the pad: +Y up, north −Z).
pub mod site {
    use engine::prelude::DVec3;
    /// The launch mount's table: the booster stands on it this high, m.
    pub const MOUNT_TOP_M: f64 = 19.0;
    /// Where the ship comes down: open sea on the game's Earth (its own lands and seas, not
    /// ours), where Flight 5 came down in the Indian Ocean. The cut-off's perigee puts the end
    /// of its path near here and the entry banks to come down on it.
    pub const SPLASH_LAT_DEG: f64 = -28.0;
    pub const SPLASH_LON_DEG: f64 = 56.0;
    /// The tower: 146 m tall, its middle this far north of the rocket's axis, 12 m square.
    pub const TOWER_HEIGHT_M: f64 = 146.0;
    pub const TOWER_AT: DVec3 = DVec3::new(0.0, 0.0, -24.0);
    pub const TOWER_HALF_M: f32 = 6.0;
    /// The booster comes to rest with its engines this far over the mount's table, m.
    pub const CATCH_CLEARANCE_M: f64 = 14.0;
    /// The arms' top over the ground at the catch, m.
    pub const ARMS_TOP_M: f64 = MOUNT_TOP_M + CATCH_CLEARANCE_M + super::vehicle::PINS_Y as f64;
}

fn add(
    parts: &mut Vec<PartSpec>,
    id: u32,
    name: &str,
    kind: PartKind,
    parent: u32,
    y: f32,
    (radius, length, kg): (f32, f32, f32),
) -> usize {
    parts.push(PartSpec {
        part: id,
        name: name.into(),
        kind,
        parent: Some(parent),
        position: Vec3::new(0.0, y, 0.0),
        radius_m: radius,
        length_m: length,
        dry_mass_kg: kg,
        ..Default::default()
    });
    parts.len() - 1
}

/// Nozzles on a ring of `n` at radius `r`, starting at angle `from` (degrees), at height `y`
/// under their part's centre.
fn ring(n: usize, r: f32, from: f32, y: f32) -> Vec<Vec3> {
    (0..n)
        .map(|k| {
            let a = (from + 360.0 * k as f32 / n as f32).to_radians();
            Vec3::new(r * a.cos(), y, r * a.sin())
        })
        .collect()
}

/// Raptors as one cluster of `nozzles`, sea-level ones or vacuum ones. They wind down in
/// about a second, so the ship's cut-off leaves little tail to guess.
fn raptors(nozzles: Vec<Vec3>, vacuum: bool) -> EngineSpec {
    use vehicle as v;
    let n = nozzles.len() as f32;
    if vacuum {
        EngineSpec {
            thrust_vac_n: v::RVAC_N * n,
            thrust_sl_n: 0.4 * v::RVAC_N * n,
            isp_vac_s: v::RVAC_ISP_S,
            isp_sl_s: 0.4 * v::RVAC_ISP_S,
            gimbal_deg: 0.0,
            throttle_min: v::RAPTOR_MIN,
            propellant: Propellant::Methalox,
            ignitions: 4,
            spool_s: 1.0,
            axis: Vec3::Y,
            nozzle_radius_m: 1.15,
            nozzles,
        }
    } else {
        EngineSpec {
            thrust_vac_n: v::RAPTOR_VAC_N * n,
            thrust_sl_n: v::RAPTOR_SL_N * n,
            isp_vac_s: v::RAPTOR_ISP_VAC_S,
            isp_sl_s: v::RAPTOR_ISP_SL_S,
            gimbal_deg: 15.0,
            throttle_min: v::RAPTOR_MIN,
            propellant: Propellant::Methalox,
            ignitions: 4,
            spool_s: 1.0,
            axis: Vec3::Y,
            nozzle_radius_m: 0.65,
            nozzles,
        }
    }
}

/// Super Heavy and the ship stacked on the launch mount (+Y up; y = 0 at the booster's
/// engine exits). The ship is the root, so the booster is the piece that drops.
///
/// Staging: 33 Raptors lit; liftoff; hot staging (the ship's six Raptors light as the ring
/// lets go of it). The booster's own: the hot-staging ring away after the boostback.
pub fn starship_design() -> RocketDesign {
    use vehicle as v;
    let r = v::RADIUS_M;
    let mut parts = Vec::new();
    // --- The ship.
    let ship_bottom = v::BOOSTER_LENGTH_M + v::HOT_STAGE_LENGTH_M;
    let skirt = 3.6;
    let nose_len = 8.8;
    let tank_bottom = ship_bottom + skirt;
    let tank_top = ship_bottom + v::SHIP_LENGTH_M - nose_len;
    parts.push(PartSpec {
        part: part::SHIP_AVIONICS,
        name: "Ship avionics".into(),
        kind: PartKind::Probe,
        parent: None,
        position: Vec3::new(0.0, tank_top - 2.0, 0.0),
        radius_m: 0.5,
        length_m: 1.0,
        dry_mass_kg: 1_000.0,
        tank: Some(TankSpec::full(Propellant::Monoprop, 2_000.0)),
        rcs: Some(RcsSpec {
            thrust_n: 12_000.0,
            nozzles: 12,
            isp_s: 70.0,
            propellant: Propellant::Monoprop,
        }),
        ..Default::default()
    });
    let engines_kg = 3.0 * v::RAPTOR_KG + 3.0 * v::RVAC_KG;
    let flaps_kg = 4_000.0 + 8_000.0;
    let nose_kg = 8_000.0;
    let i = add(
        &mut parts,
        part::SHIP_TANK,
        "Ship",
        PartKind::Tank,
        part::SHIP_AVIONICS,
        0.5 * (tank_bottom + tank_top),
        (
            r,
            tank_top - tank_bottom,
            v::SHIP_DRY_KG - engines_kg - flaps_kg - nose_kg - 1_000.0,
        ),
    );
    parts[i].tank = Some(TankSpec::full(Propellant::Methalox, v::SHIP_PROPELLANT_KG));
    let i = add(
        &mut parts,
        part::SHIP_NOSE,
        "Nose",
        PartKind::NoseCone,
        part::SHIP_TANK,
        tank_top + 0.5 * nose_len,
        (r, nose_len, nose_kg),
    );
    parts[i].top_radius_m = 0.7;
    let i = add(
        &mut parts,
        part::FORWARD_FLAPS,
        "Forward flaps",
        PartKind::Fin,
        part::SHIP_NOSE,
        tank_top + 3.0,
        (0.3, 6.0, 4_000.0),
    );
    parts[i].fins = Some(FinSpec {
        area_m2: 18.0,
        count: 2,
        span_m: 3.4,
        steerable: true,
        max_deflection_deg: 35.0,
        deploys: false,
    });
    let i = add(
        &mut parts,
        part::AFT_FLAPS,
        "Aft flaps",
        PartKind::Fin,
        part::SHIP_TANK,
        tank_bottom + 4.5,
        (0.3, 9.0, 8_000.0),
    );
    parts[i].fins = Some(FinSpec {
        area_m2: 36.0,
        count: 2,
        span_m: 4.2,
        steerable: true,
        max_deflection_deg: 35.0,
        deploys: false,
    });
    let i = add(
        &mut parts,
        part::SHIP_RSL,
        "Raptors (sea level)",
        PartKind::Engine,
        part::SHIP_TANK,
        ship_bottom + 1.6,
        (1.9, 3.2, 3.0 * v::RAPTOR_KG),
    );
    parts[i].engine = Some(raptors(ring(3, 1.15, 90.0, -1.6), false));
    parts[i].stage = 2;
    let i = add(
        &mut parts,
        part::SHIP_RVAC,
        "Raptor Vacuums",
        PartKind::Engine,
        part::SHIP_TANK,
        ship_bottom + 2.0,
        (r, 4.0, 3.0 * v::RVAC_KG),
    );
    parts[i].engine = Some(raptors(ring(3, 3.1, 30.0, -2.0), true));
    parts[i].stage = 2;
    // --- The hot-staging ring: lets go of the ship; later the booster lets go of it.
    let i = add(
        &mut parts,
        part::HOT_STAGE,
        "Hot-staging ring",
        PartKind::Decoupler,
        part::SHIP_TANK,
        v::BOOSTER_LENGTH_M + 0.5 * v::HOT_STAGE_LENGTH_M,
        (r, v::HOT_STAGE_LENGTH_M, v::HOT_STAGE_KG),
    );
    parts[i].decoupler = Some(DecouplerSpec {
        impulse_ns: 400_000.0,
        cut_parent: true,
    });
    parts[i].stage = 2;
    let i = add(
        &mut parts,
        part::HOT_STAGE_JETTISON,
        "Ring release",
        PartKind::Decoupler,
        part::HOT_STAGE,
        v::BOOSTER_LENGTH_M - 0.05,
        (r, 0.1, 100.0),
    );
    parts[i].decoupler = Some(DecouplerSpec {
        impulse_ns: 60_000.0,
        cut_parent: true,
    });
    parts[i].stage = 3;
    // --- Super Heavy.
    let booster_engines_kg = 33.0 * v::RAPTOR_KG;
    let fins_kg = 4.0 * v::GRID_FIN_KG;
    let i = add(
        &mut parts,
        part::BOOSTER_TANK,
        "Super Heavy",
        PartKind::Tank,
        part::HOT_STAGE_JETTISON,
        0.5 * (3.2 + v::BOOSTER_LENGTH_M),
        (
            r,
            v::BOOSTER_LENGTH_M - 3.2,
            v::BOOSTER_DRY_KG - booster_engines_kg - fins_kg - 1_000.0 - 100.0,
        ),
    );
    parts[i].tank = Some(TankSpec::full(
        Propellant::Methalox,
        v::BOOSTER_PROPELLANT_KG,
    ));
    let i = add(
        &mut parts,
        part::BOOSTER_AVIONICS,
        "Booster avionics",
        PartKind::Probe,
        part::BOOSTER_TANK,
        v::BOOSTER_LENGTH_M - 6.0,
        (0.5, 1.0, 1_000.0),
    );
    // Cold-gas thrusters (nitrogen) turn the booster between its burns.
    parts[i].tank = Some(TankSpec::full(Propellant::Monoprop, 3_000.0));
    parts[i].rcs = Some(RcsSpec {
        thrust_n: 30_000.0,
        nozzles: 12,
        isp_s: 70.0,
        propellant: Propellant::Monoprop,
    });
    let i = add(
        &mut parts,
        part::GRID_FINS,
        "Grid fins",
        PartKind::Fin,
        part::BOOSTER_TANK,
        v::BOOSTER_LENGTH_M - 2.6,
        (0.3, 4.0, fins_kg),
    );
    parts[i].fins = Some(FinSpec {
        area_m2: 16.0,
        count: 4,
        span_m: 4.0,
        steerable: true,
        max_deflection_deg: 30.0,
        deploys: false,
    });
    // 33 Raptors: the centre 3 first, the inner ring of 10, the outer 20 (`burn_nozzles(n)`
    // burns the first n).
    let mut nozzles = ring(3, 0.85, 90.0, -1.6);
    nozzles.extend(ring(10, 2.45, 0.0, -1.6));
    nozzles.extend(ring(20, 3.85, 9.0, -1.6));
    let i = add(
        &mut parts,
        part::BOOSTER_RAPTORS,
        "33 Raptors",
        PartKind::Engine,
        part::BOOSTER_TANK,
        1.6,
        (r, 3.2, booster_engines_kg),
    );
    // (The booster's landing is tuned to a slower-answering engine model.)
    let mut cluster = raptors(nozzles, false);
    cluster.spool_s = 2.5;
    parts[i].engine = Some(cluster);
    parts[i].stage = 0;
    let i = add(
        &mut parts,
        part::CLAMPS,
        "Launch mount clamps",
        PartKind::LaunchClamp,
        part::BOOSTER_TANK,
        4.0,
        (0.4, 2.0, 1.0),
    );
    parts[i].position.x = 4.2;
    parts[i].stage = 1;
    for p in parts.iter_mut() {
        let name = match p.part {
            part::SHIP_AVIONICS => "avionics",
            part::SHIP_TANK => "ship",
            part::SHIP_NOSE => "nose",
            part::FORWARD_FLAPS => "fwdflap",
            part::AFT_FLAPS => "aftflap",
            part::SHIP_RSL => "rsl",
            part::SHIP_RVAC => "rvac",
            part::HOT_STAGE => "hsr",
            part::HOT_STAGE_JETTISON => "hsrsep",
            part::BOOSTER_TANK => "booster",
            part::BOOSTER_AVIONICS => "bavionics",
            part::GRID_FINS => "gridfins",
            part::BOOSTER_RAPTORS => "raptors",
            _ => continue,
        };
        p.catalog = format!("starship:{name}");
    }
    let event = |name: &str, activate: Vec<u32>| StageEvent {
        name: name.into(),
        activate,
    };
    RocketDesign {
        name: "Starship (Flight 5)".into(),
        parts,
        stages: vec![
            event("33 Raptors ignition", vec![part::BOOSTER_RAPTORS]),
            event("Liftoff", vec![part::CLAMPS]),
            event(
                "Hot staging",
                vec![part::SHIP_RSL, part::SHIP_RVAC, part::HOT_STAGE],
            ),
        ],
    }
}

/// The climb: a suborbital path whose apogee is Flight 5's 212 km, cut off 150 km up on the
/// way to it, its perigee under the ground (it comes back into the air an hour later,
/// two-thirds of the way round the world). The booster is cut off with enough propellant
/// kept to fly home and be caught.
pub fn starship_ascent() -> AscentGuidance {
    AscentGuidance {
        periapsis_m: PERIGEE_M,
        apoapsis_m: flight::APOGEE_M,
        cutoff_m: 150_000.0,
        reserve_kg: BOOSTER_RESERVE_KG,
        max_accel_g: 3.0,
        max_q_pa: 22_000.0,
        // (Planned for 31.5°, flown at 34°: Super Heavy stages at 67 km, high and steep
        // enough to fly home on its 430 t.)
        handover_gamma_deg: 31.5,
        release_twr: 1.2,
        tower_clear_m: 160.0,
        ..AscentGuidance::circular(150_000.0, flight::AZIMUTH_DEG)
    }
}

/// The suborbital path's perigee, m over sea level: well under it, so the ship comes down
/// on its first pass and meets the air steeply enough that where it does barely moves with
/// the cut-off (a path grazing the air at sea level swung the entry by 1,800 km on a few
/// metres a second).
pub const PERIGEE_M: f64 = -55_000.0;
/// Propellant Super Heavy keeps for the boostback and the landing burn, kg.
pub const BOOSTER_RESERVE_KG: f32 = 430_000.0;

/// Where the booster's catch is aimed: between the arms at their top, over the mount.
pub fn catch_point() -> DVec3 {
    DVec3::new(0.0, site::ARMS_TOP_M, 0.0)
}

/// The booster's way home: the boostback on the inner 13, no entry burn, the landing burn on
/// the inner 13 down to the centre 3, the hardpoints onto the tower's arms.
pub fn booster_landing(target: DVec3) -> LandingGuidance {
    LandingGuidance {
        boostback_nozzles: 13,
        flip_throttle: 0.45,
        entry_nozzles: 3,
        entry_dv_ms: 0.0,
        entry_start_m: 45_000.0,
        landing_nozzles: 3,
        landing_heavy_nozzles: 13,
        landing_throttle: 0.75,
        touchdown_ms: 0.6,
        // The grid fins lean it up to 20° through the glide: at 10° they sat at the limit
        // the whole way down and a breeze threw the touchdown 150 m.
        glide_lean_deg: 20.0,
        burn_lean_deg: 25.0,
        catch_pins_y: Some(vehicle::PINS_Y),
        ..LandingGuidance::home(target)
    }
}

/// The ship's way home.
pub fn ship_return(target: DVec3) -> BellyflopGuidance {
    BellyflopGuidance {
        target,
        steer_entry: target != DVec3::ZERO,
        landing_engines: vec![part::SHIP_RSL],
        ..Default::default()
    }
}

/// The world point at sea level under a latitude and longitude on Earth.
pub fn splash_point(space: &engine_space::SpaceState, lat_deg: f64, lon_deg: f64) -> Option<DVec3> {
    space.surface_point("Earth", lat_deg, lon_deg, 0.0)
}

/// A Starship flight on the range: which body is which, and the catch.
#[derive(Component, Debug, Clone, Default)]
pub struct StarshipFlight {
    /// The booster's body once it has dropped.
    pub booster: Option<Entity>,
    /// The tower's arms closed on the booster: seconds after liftoff, and how far its axis
    /// was from the arms' middle, m.
    pub caught: Option<(f64, f64)>,
    /// The hot-staging ring let go of after the boostback.
    pub ring_away: bool,
    /// The ring's own body, once away.
    pub ring: Option<Entity>,
    /// The space clock at liftoff, s.
    pub liftoff_s: Option<f64>,
    /// Seconds after liftoff the booster dropped (its own guidance clock starts there).
    pub booster_from_s: Option<f64>,
    /// Where the ship came down: latitude and longitude, degrees.
    pub splash_at: Option<(f64, f64)>,
}

/// The launch mount and tower, bodies and looks: there while Starship is on the range.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct StarshipSite;

/// The booster held in the tower's arms.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Caught;

/// The tower and launch mount, as bodies: the mount's table the booster stands on, the
/// tower beside it. Ground at y = 0 (the range's pad).
pub fn spawn_tower(commands: &mut Commands) -> Entity {
    let half = site::MOUNT_TOP_M as f32 * 0.5;
    commands.spawn((
        Transform::from_xyz(0.0, site::MOUNT_TOP_M * 0.5, 0.0),
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(7.0, half, 7.0)),
        Name::new("Launch mount"),
        StarshipSite,
    ));
    let h = site::TOWER_HEIGHT_M as f32 * 0.5;
    commands
        .spawn((
            Transform::from_translation(site::TOWER_AT + DVec3::new(0.0, h as f64, 0.0)),
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(site::TOWER_HALF_M, h, site::TOWER_HALF_M)),
            Name::new("Launch tower"),
            StarshipSite,
        ))
        .id()
}

/// Where the rocket stands on the mount.
pub fn on_mount() -> Transform {
    Transform::from_xyz(0.0, site::MOUNT_TOP_M + 0.05, 0.0)
}

/// Gives the dropped booster its way home, the ship its return after cut-off, lets the ring
/// go after the boostback and holds the booster once the arms have it.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn fly_starship(
    mut commands: Commands,
    mut flights: Query<(Entity, &mut StarshipFlight, &AscentGuidance, &Transform)>,
    mut rockets: Query<(Entity, &mut Rocket), Without<StarshipFlight>>,
    landings: Query<&LandingGuidance>,
    has_return: Query<&BellyflopGuidance>,
    mut bodies: Query<(&mut RigidBody, &mut Velocity)>,
    clock: Res<engine_space::SpaceClock>,
    space: Option<Res<engine_space::SpaceState>>,
) {
    for (ship, mut m, ascent, tf) in &mut flights {
        if m.liftoff_s.is_none() && ascent.event("liftoff").is_some() {
            m.liftoff_s = Some(clock.seconds - ascent.elapsed_s);
        }
        // The booster: the dropped piece with the booster's avionics.
        if m.booster.is_none() {
            for (e, rocket) in &rockets {
                let has = rocket
                    .parts
                    .iter()
                    .any(|&i| rocket.design.parts[i].part == part::BOOSTER_AVIONICS);
                if has && rocket.controlled {
                    m.booster = Some(e);
                    m.booster_from_s = m.liftoff_s.map(|at| clock.seconds - at);
                    let pad = ascent.pad;
                    commands.entity(e).insert((
                        booster_landing(pad + catch_point()),
                        SimulationFocus { priority: 5 },
                    ));
                }
            }
        }
        if let Some(b) = m.booster {
            let Ok(l) = landings.get(b) else {
                continue;
            };
            // The ring away once the boostback is done.
            if !m.ring_away
                && l.event("boostback end").is_some()
                && let Ok((_, mut rocket)) = rockets.get_mut(b)
            {
                engine_vehicles::rocket::flight::own_sequence(&mut rocket);
                rocket.stage_requests += 1;
                m.ring_away = true;
            }
            if m.caught.is_none() && l.phase == LandingPhase::Landed {
                if let Some(t) = l.touchdown {
                    let t0 = m.liftoff_s.unwrap_or(clock.seconds);
                    m.caught = Some((clock.seconds - t0, t.miss_m));
                }
                if let Ok((mut body, mut v)) = bodies.get_mut(b) {
                    body.kind = BodyKind::Kinematic;
                    v.linear = Vec3::ZERO;
                    v.angular = Vec3::ZERO;
                }
                commands
                    .entity(b)
                    .insert(Caught)
                    .remove::<SimulationFocus>();
            }
        }
        // The ship's way home once its engines are off.
        if ascent.phase == AscentPhase::Orbit && !has_return.contains(ship) {
            let target = space
                .as_deref()
                .and_then(|s| splash_point(s, site::SPLASH_LAT_DEG, site::SPLASH_LON_DEG))
                .unwrap_or(DVec3::ZERO);
            commands.entity(ship).insert(ship_return(target));
        }
        // Where on Earth the ship came down.
        if m.splash_at.is_none()
            && let Ok(b) = has_return.get(ship)
            && b.splash.is_some()
            && let Some((lat, lon, _)) = space
                .as_deref()
                .and_then(|s| s.lat_lon_height("Earth", tf.translation))
        {
            engine::core::log::info!("Starship's ship down at {lat:.2}, {lon:.2}");
            m.splash_at = Some((lat, lon));
        }
    }
}

/// Starship's rules on the range ([`fly_starship`]).
pub struct StarshipPlugin;

impl Plugin for StarshipPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            fly_starship
                .in_set(engine_vehicles::VehicleSet::Controls)
                .after(engine_vehicles::rocket::guidance::ascent_system)
                .before(engine_vehicles::rocket::landing::landing_system),
        );
    }
}
