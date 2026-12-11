//! Each part's physical numbers at its size: dry mass, propellant, centre of mass and
//! inertia, and the engine models (a rocket engine from its cycle, propellants and nozzle; jets,
//! propellers and ship screws from the designed engine, see [`engine`]).
//!
//! Masses come from what the parts are made of: tank walls scale with area and with radius
//! (a wider tank at the same pressure needs a thicker wall), engines from thrust-to-weight
//! ratios of real engines of their cycle, wings from area and span. Sources for the numbers in
//! the comments.

use std::f32::consts::{PI, TAU};

use engine_core::math::{Vec2, Vec3};

use super::catalog::PartKind;
use super::geometry::{Form, envelope_stations};
use super::{Params, engine};
use crate::rocket::Propellant;

/// Standard gravity, m/s².
pub const G0: f32 = 9.80665;
/// Sea-level air pressure, Pa.
pub const SEA_LEVEL_PA: f32 = 101_325.0;
/// Sea-level air density, kg/m³.
pub const SEA_LEVEL_RHO: f32 = 1.225;

/// The tank or engine's propellant choice as the rocket module's type.
pub fn propellant(choice: usize) -> Propellant {
    match choice {
        1 => Propellant::Methalox,
        2 => Propellant::Hydrolox,
        3 => Propellant::Hypergolic,
        _ => Propellant::Kerolox,
    }
}

/// A liquid rocket engine (or a cluster of identical ones) designed from its parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct RocketEngineModel {
    /// One engine.
    pub thrust_vac_n: f32,
    pub thrust_sl_n: f32,
    pub isp_vac_s: f32,
    pub isp_sl_s: f32,
    /// The whole cluster.
    pub mass_kg: f32,
    pub count: usize,
    pub chamber_pa: f32,
    pub throat_radius: f32,
    pub exit_radius: f32,
    pub chamber_radius: f32,
    /// Top of the engine to the nozzle exit, m.
    pub length: f32,
    /// Throat to exit, m.
    pub bell_length: f32,
    /// Mount plate to the chamber's top (turbopumps and valves), m.
    pub powerhead: f32,
    /// Radius of the thrust plate the cluster sits under, m.
    pub cluster_radius: f32,
    /// Where each engine sits under the plate (x, z), m.
    pub layout: Vec<Vec2>,
    pub propellant: Propellant,
    pub gimbal_deg: f32,
    pub cycle: usize,
    /// The nozzle is so wide that the flow separates at sea level (Summerfield: exit pressure
    /// under ~40 % of the ambient): sea-level numbers are those of the separated flow.
    pub separates_at_sea_level: bool,
}

/// c* (characteristic velocity, m/s) and γ of the hot gas, by propellant (CEA-like values at
/// the usual mixture ratios).
fn combustion(prop: Propellant) -> (f32, f32) {
    match prop {
        Propellant::Methalox => (1_855.0, 1.20),
        Propellant::Hydrolox => (2_330.0, 1.21),
        Propellant::Hypergolic => (1_720.0, 1.24),
        _ => (1_800.0, 1.22),
    }
}

/// Chamber pressure (Pa) and engine thrust-to-weight by cycle: Merlin 1D (gas generator,
/// 9.7 MPa, ~180), RD-180 / RS-25 (staged, 26 / 20 MPa, ~75–80), Raptor 2 (full flow, 30 MPa,
/// ~145), pressure-fed (Aestus-like, 1–2 MPa, ~40), RL10 (expander, 4.4 MPa, ~40).
fn cycle_numbers(cycle: usize) -> (f32, f32) {
    match cycle {
        1 => (25.0e6, 85.0),
        2 => (30.0e6, 140.0),
        3 => (1.5e6, 40.0),
        4 => (5.0e6, 45.0),
        _ => (9.7e6, 150.0),
    }
}

/// Area ratio of a nozzle at exit Mach `m` (isentropic).
fn area_ratio(m: f32, g: f32) -> f32 {
    let k = (g + 1.0) / (2.0 * (g - 1.0));
    (1.0 / m) * ((2.0 / (g + 1.0)) * (1.0 + 0.5 * (g - 1.0) * m * m)).powf(k)
}

/// Exit Mach for supersonic area ratio `eps`.
pub fn exit_mach(eps: f32, g: f32) -> f32 {
    let (mut lo, mut hi) = (1.0f32, 12.0f32);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if area_ratio(mid, g) < eps {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// Vacuum thrust coefficient and exit-to-chamber pressure ratio for area ratio `eps`.
pub fn thrust_coefficient(eps: f32, g: f32) -> (f32, f32) {
    let me = exit_mach(eps.max(1.01), g);
    let pr = (1.0 + 0.5 * (g - 1.0) * me * me).powf(-g / (g - 1.0));
    let mom = (2.0 * g * g / (g - 1.0)
        * (2.0 / (g + 1.0)).powf((g + 1.0) / (g - 1.0))
        * (1.0 - pr.powf((g - 1.0) / g)))
    .sqrt();
    (mom + pr * eps, pr)
}

/// Design a liquid engine from its part parameters.
pub fn rocket_engine(p: &Params) -> RocketEngineModel {
    let thrust = p.get("thrust_kn") * 1_000.0;
    let eps = p.get("expansion");
    let cycle = p.choice("cycle");
    let prop = propellant(p.choice("propellant"));
    let count = p.get("count").round().max(1.0) as usize;
    let (c_star, g) = combustion(prop);
    let (pc, tw) = cycle_numbers(cycle);
    // Combustion and nozzle losses.
    let eta = 0.965;
    let (cf_vac, pr) = thrust_coefficient(eps, g);
    let isp_vac = eta * c_star * cf_vac / G0;
    // Sea level: the exit pushes back against the air; if the exit pressure falls under
    // ~40 % of ambient the flow separates and the nozzle acts as if it ended where the
    // pressure is 40 % of ambient (Summerfield criterion).
    let pe = pr * pc;
    let separates = pe < 0.4 * SEA_LEVEL_PA;
    let cf_sl = if separates {
        // Find the area ratio where the exit pressure is 0.4 × ambient.
        let (mut lo, mut hi) = (1.01f32, eps);
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            if thrust_coefficient(mid, g).1 * pc > 0.4 * SEA_LEVEL_PA {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let eps_s = 0.5 * (lo + hi);
        let (cf_s, _) = thrust_coefficient(eps_s, g);
        // The separated part of the bell still feels about the separation pressure.
        cf_s - SEA_LEVEL_PA / pc * eps_s - 0.6 * SEA_LEVEL_PA / pc * (eps - eps_s)
    } else {
        cf_vac - SEA_LEVEL_PA / pc * eps
    };
    let cf_sl = cf_sl.max(0.0);
    let isp_sl = eta * c_star * cf_sl / G0;
    // Geometry: throat from thrust, exit from the area ratio, an 80 % bell.
    let throat_area = thrust / (pc * cf_vac);
    let rt = (throat_area / PI).sqrt();
    let re = rt * eps.sqrt();
    let bell = 0.8 * (re - rt) / 15f32.to_radians().tan() + rt * 0.4;
    let rc = rt * 1.9;
    let chamber_len = rc * 2.4;
    let powerhead = match cycle {
        3 => rc * 0.6,
        _ => rc * 2.2,
    };
    let length = powerhead + chamber_len + bell;
    // Mass: the cycle's thrust-to-weight at sea-level-ish thrust, plus the bell's own sheet
    // metal (big vacuum bells are heavy).
    let bell_area = PI * (re + rt) * ((re - rt).powi(2) + bell * bell).sqrt();
    let one = thrust / (G0 * tw) + bell_area * 9.0;
    let mut layout = cluster_layout(count, re * 2.0 + 0.12 * re.max(0.1));
    let mut cluster_r =
        layout.iter().map(|v| v.length()).fold(0.0, f32::max) + re.max(rc * 1.4) * 1.05;
    // A thrust skirt as wide as the stage above: the engines spread out under it (an outer
    // ring just inside its edge), and it carries a heat shield between them.
    let skirt = p.get("skirt");
    let mut skirt_kg = 0.0;
    if skirt > cluster_r {
        let outer = layout.iter().map(|v| v.length()).fold(0.0, f32::max);
        if outer > 1e-3 {
            let k = (skirt - re * 1.08) / outer;
            if k > 1.0 {
                for v in &mut layout {
                    *v *= k;
                }
            }
        }
        // Aluminium skirt and a thin ablative-faced shield, ~25 kg/m².
        skirt_kg = PI * skirt * skirt * 25.0;
        cluster_r = skirt;
    }
    RocketEngineModel {
        thrust_vac_n: thrust,
        thrust_sl_n: eta * c_star * cf_sl * thrust / (eta * c_star * cf_vac),
        isp_vac_s: isp_vac,
        isp_sl_s: isp_sl,
        mass_kg: one * count as f32
            + skirt_kg
            + if count > 1 {
                cluster_r * cluster_r * 120.0
            } else {
                0.0
            },
        count,
        chamber_pa: pc,
        throat_radius: rt,
        exit_radius: re,
        chamber_radius: rc,
        length,
        bell_length: bell,
        powerhead,
        cluster_radius: cluster_r,
        layout,
        propellant: prop,
        gimbal_deg: p.get("gimbal_deg"),
        cycle,
        separates_at_sea_level: separates,
    }
}

/// Engine positions for a cluster of `n` with centres at least `spacing` apart: one ring up
/// to eight, a centre engine and a ring up to thirteen, then rings of three, then more.
pub fn cluster_layout(n: usize, spacing: f32) -> Vec<Vec2> {
    let ring = |count: usize, radius: f32, phase: f32| -> Vec<Vec2> {
        (0..count)
            .map(|k| {
                let a = phase + k as f32 / count as f32 * TAU;
                Vec2::new(a.cos(), a.sin()) * radius
            })
            .collect()
    };
    // A ring of `count` whose neighbours are `spacing` apart.
    let fit = |count: usize| spacing / (2.0 * (std::f32::consts::PI / count.max(2) as f32).sin());
    match n {
        0 | 1 => vec![Vec2::ZERO],
        2..=8 => ring(n, fit(n), 0.0),
        9..=13 => {
            let mut v = vec![Vec2::ZERO];
            v.extend(ring(n - 1, fit(n - 1).max(spacing), 0.0));
            v
        }
        _ => {
            let inner = 3;
            let rest = n - inner;
            let mid = (rest as f32 / 3.0).round() as usize;
            let outer = rest - mid;
            let r1 = spacing * 0.6;
            let r2 = fit(mid).max(r1 + spacing);
            let r3 = fit(outer).max(r2 + spacing);
            let mut v = ring(inner, r1, 0.3);
            v.extend(ring(mid, r2, 0.0));
            v.extend(ring(outer, r3, 0.1));
            v
        }
    }
}

/// A nozzle's length and exit radius.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Nozzle {
    pub length: f32,
    pub exit_radius: f32,
}

/// A solid booster's nozzle (expansion ≈ 10 at ~7 MPa).
pub fn booster_nozzle(p: &Params) -> Nozzle {
    let thrust = p.get("thrust_kn") * 1_000.0;
    let pc = 7.0e6;
    let (cf, _) = thrust_coefficient(10.0, 1.18);
    let rt = (thrust / (pc * cf) / PI).sqrt();
    let re = (rt * 10f32.sqrt()).min(p.get("radius") * 0.92);
    Nozzle {
        length: (re - rt) * 2.6 + rt,
        exit_radius: re,
    }
}

/// Solid motor numbers: vacuum and sea-level Isp (HTPB composite, ε ≈ 10), s.
pub const SOLID_ISP: (f32, f32) = (268.0, 242.0);

/// A turbofan's size and mass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JetModel {
    pub thrust_n: f32,
    pub fan_radius: f32,
    /// Nacelle radius.
    pub radius: f32,
    pub length: f32,
    pub mass_kg: f32,
    pub afterburner: bool,
}

/// A jet's size and mass from its designed cycle ([`engine::model`]): the face diameter from
/// its airflow, the nacelle around it, the length from its stages and afterburner.
pub fn jet(p: &Params) -> JetModel {
    let m = engine::model(PartKind::Jet, p);
    let face = match engine::design(PartKind::Jet, p) {
        Some(engine::Design::Turbine(t)) => t.face_diameter(),
        _ => 1.0,
    };
    let fan_r = face * 0.5;
    JetModel {
        thrust_n: m.thrust_n,
        fan_radius: fan_r,
        radius: fan_r * 1.14,
        length: m.size.z,
        mass_kg: m.mass_kg,
        afterburner: p.flag("afterburner"),
    }
}

/// The cowling radius of a propeller engine: round enough for the engine inside (a flat four
/// ≈ 0.45 m, a nine-cylinder radial ≈ 0.75 m).
pub fn propeller_cowl_radius(p: &Params) -> f32 {
    let m = engine::model(PartKind::Propeller, p);
    let s = m.size;
    let r = match engine::design(PartKind::Propeller, p) {
        Some(engine::Design::Piston(e)) if e.layout == engine::Layout::Radial => s.x * 0.53,
        Some(engine::Design::Piston(e)) if e.layout == engine::Layout::Flat => {
            0.5 * s.x.max(s.y) * 0.98
        }
        // Inline and V engines stand tall in a round cowl (their exhaust stubs poke through).
        Some(engine::Design::Piston(_)) => 0.5 * s.x.max(s.y) * 1.25,
        _ => 0.5 * s.x.max(s.y) * 1.05,
    };
    r.clamp(0.12, p.get("diameter") * 0.42)
}

/// A propeller's or screw's static thrust (N) from momentum theory with a figure of merit,
/// and the speed (m/s) its thrust falls to nothing at.
pub fn screw_thrust(power_w: f32, diameter: f32, rho: f32) -> (f32, f32) {
    let disc = PI * diameter * diameter * 0.25;
    let fm = 0.72;
    let t = (2.0 * rho * disc).powf(1.0 / 3.0) * (fm * power_w).powf(2.0 / 3.0);
    // Thrust falls about linearly to zero a bit above the speed where power = thrust × v
    // at an 80 % efficiency.
    let v0 = 1.9 * 0.8 * power_w / t.max(1.0);
    (t, v0)
}

/// The powertrain's size inside a car body (engine and gearbox, or motor and inverter), m:
/// width, height, length.
pub fn motor_size(p: &Params) -> Vec3 {
    let m = engine::model(PartKind::Motor, p);
    match m.family {
        engine::Family::Electric => Vec3::new(m.size.x * 2.2, m.size.y, m.size.z * 1.3),
        _ => m.size,
    }
}

/// Dry and propellant mass, centre of mass and inertia of one part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MassInfo {
    pub dry_kg: f32,
    pub propellant_kg: f32,
    /// What the propellant is (`None` without one).
    pub propellant: Option<Propellant>,
    /// Part local.
    pub com: Vec3,
    /// Principal moments about `com` in the part's axes, kg·m² (dry + propellant).
    pub inertia: Vec3,
}

/// Material factor for a structural finish.
fn finish_factor(p: &Params) -> f32 {
    match p.choice("finish") {
        // Stainless steel: heavier skin, but no insulation or paint needed.
        1 => 1.35,
        // Spray-on foam over aluminium.
        2 => 1.08,
        3 => 0.97,
        // Carbon composite.
        4 => 0.62,
        _ => 1.0,
    }
}

/// Usable volume of a tank (domed bulkheads at both ends, 3 % ullage), m³.
pub fn tank_volume(length: f32, radius: f32) -> f32 {
    let cyl = PI * radius * radius * length;
    // Each 2:1-ish dome gives up a third of the cylinder it would fill.
    let dome_h = (0.7 * radius).min(length * 0.5);
    let loss = 2.0 * PI * radius * radius * dome_h / 3.0;
    ((cyl - loss) * 0.97).max(0.0)
}

pub fn mass(kind: PartKind, p: &Params) -> MassInfo {
    let form = Form::of(kind, p);
    let area = form.area();
    let mut com = form.centroid();
    let mut propellant_kg = 0.0;
    let mut prop = None;
    let dry = match kind {
        // Dragon 2 / Orion: ≈ 1 300 kg per m² of base radius squared, plus crew and seats.
        PartKind::Capsule => {
            com.y -= 0.12 * p.get("height");
            1_300.0 * p.get("radius").powi(2) + p.get("crew") * 110.0
        }
        PartKind::Probe => 30.0 + 180.0 * p.get("radius").powi(2) * (p.get("height") + 0.2),
        PartKind::Cockpit => {
            220.0 * (p.get("radius") / 0.75).powi(2) * (p.get("length") / 3.6) + 90.0
        }
        PartKind::Tube => {
            let r = 0.5 * (p.get("radius_top") + p.get("radius_bottom"));
            let shell = area * (5.0 + 8.0 * r) * finish_factor(p) * 0.9;
            // A passenger cabin (it has windows) carries its floor, seats, galleys, systems,
            // passengers, bags and the fuel they fly on: an A320 is about 2 t per metre of
            // its 3.95 m fuselage at take-off, so ≈ 1.1 t per metre per metre of radius.
            let cabin = if p.choice("windows") > 0 {
                1_100.0 * p.get("length") * r
            } else {
                0.0
            };
            shell + cabin
        }
        PartKind::Nose => area * (4.0 + 1.5 * p.get("radius")) * finish_factor(p),
        PartKind::Fuselage => fuselage_mass(p),
        // Wall areal mass grows with radius (hoop stress at the same pressure): a Falcon 9
        // first stage's tanks (r 1.83 m, 41 m) come out near 9 t of structure for ~430 t of
        // kerolox.
        PartKind::Tank => {
            let (l, r) = (p.get("length"), p.get("radius"));
            let pr = propellant(p.choice("propellant"));
            prop = Some(pr);
            propellant_kg = tank_volume(l, r) * pr.density_kg_m3() * p.get("fill");
            // Hydrogen tanks are bulky and need heavy insulation for their mass.
            let insul = if pr == Propellant::Hydrolox { 1.3 } else { 1.0 };
            area * (6.0 + 5.0 * r) * finish_factor(p) * insul
        }
        // Steel or composite case, ~82 % of the volume grain (a star-shaped bore).
        PartKind::Booster => {
            let (l, r) = (p.get("length"), p.get("radius"));
            prop = Some(Propellant::Solid);
            propellant_kg = PI * r * r * l * 0.82 * Propellant::Solid.density_kg_m3();
            area * (10.0 + 9.0 * r) + p.get("thrust_kn") * 0.35
        }
        PartKind::RocketEngine => {
            let e = rocket_engine(p);
            com.y = -e.powerhead * 0.8;
            e.mass_kg
        }
        PartKind::Jet => jet(p).mass_kg,
        PartKind::Propeller => {
            com.y = propeller_cowl_radius(p) * 1.2;
            engine::model(kind, p).mass_kg + 6.0 * p.get("diameter").powi(2) * p.get("blades")
        }
        // The engine sits in the hull ahead of its shaft; screw, shaft and strut.
        PartKind::Screw => engine::model(kind, p).mass_kg + 70.0 * p.get("diameter").powi(2) + 15.0,
        PartKind::Wing => {
            let span = p.get("span");
            let area_plan = span * 0.5 * (p.get("root_chord") + p.get("tip_chord"));
            area_plan * (7.0 + 0.9 * span) * (p.get("thickness") / 0.12).powf(0.3)
        }
        PartKind::Fin => p.get("span") * 0.5 * (p.get("root_chord") + p.get("tip_chord")) * 22.0,
        PartKind::Wheel => {
            let (r, w) = (p.get("radius"), p.get("width"));
            8.0 + 130.0 * r * r * (w / 0.25)
        }
        PartKind::Gear => {
            let (h, r) = (p.get("height"), p.get("wheel_radius"));
            com = Vec3::new(0.0, -h * 0.7, 0.0);
            20.0 * h * (r / 0.3).powi(2) + 140.0 * r * r + 6.0
        }
        PartKind::CarBody => {
            // Steel unibody with doors, glass, seats and trim.
            let style = p.choice("style");
            let k = match style {
                4 => 0.55,
                2 => 1.12,
                3 => 0.95,
                _ => 1.0,
            };
            // A van's box is mostly thin panels over a heavy floor and frame: its mass sits
            // low, about a third of the way up (an empty van's rollover threshold is ≈ 1.1 g).
            if style == 3 {
                com.y -= 0.15 * p.get("height");
            }
            (area * 29.0 + 160.0) * k
        }
        PartKind::Motor => {
            let m = engine::model(kind, p);
            let kw = m.peak_power_w * 1e-3;
            match m.family {
                // Motor, inverter and the battery pack under the floor.
                engine::Family::Electric => {
                    com.y = -motor_size(p).y * 0.9;
                    m.mass_kg + 0.15 * kw
                }
                // Engine plus gearbox, clutch and cooling (≈ 40 kg + 0.15 kg per kW).
                _ => m.mass_kg + 40.0 + 0.15 * kw,
            }
        }
        PartKind::Hull => {
            let h = super::geometry::HullShape::of(p);
            // Composite planing hulls are light; steel displacement hulls are not.
            let k = if h.planing { 16.0 } else { 34.0 };
            com = Vec3::new(0.0, h.depth * 0.42, h.length * 0.06);
            area * k * (1.0 + h.length / 40.0)
        }
        PartKind::Rudder => p.get("span") * p.get("chord") * 40.0,
        // Fabric (and on big ships the rigid frame): a 75 m blimp's envelope ≈ 2.4 t, a
        // 245 m rigid's ≈ 160 t.
        PartKind::Envelope => {
            let l = p.get("length");
            area * (0.3 + 0.0001 * l * l)
        }
        PartKind::Gondola => {
            let (l, w, h) = (p.get("length"), p.get("width"), p.get("height"));
            area * 14.0 + l * w * 25.0 + h * 10.0
        }
        PartKind::Decoupler => {
            260.0 * p.get("radius").powi(2) * (p.get("height") / 0.4).sqrt() + 10.0
        }
        PartKind::RadialDecoupler => 30.0 + 400.0 * p.get("size").powi(2),
        PartKind::Parachute => 0.12 * p.get("canopy_m").powi(2) + 8.0,
        PartKind::Leg => 65.0 * p.get("length"),
        // Carbon shell, telescoping strut and foot: a Falcon 9's four 10 m legs weigh about
        // 2 t together, and a longer leg carries more.
        PartKind::BoosterLeg => {
            let l = p.get("length");
            com = Vec3::new(0.2, l * 0.45, 0.0);
            45.0 * l * (0.4 + l / 12.0)
        }
        // Titanium lattice and its hinge actuator.
        PartKind::GridFin => {
            com = Vec3::new(0.1, -p.get("size") * 0.5, 0.0);
            90.0 * p.get("size") * p.get("width") + 40.0
        }
        // Carbon sandwich with acoustic blankets: about 16 kg per m² of shell.
        PartKind::Fairing => {
            let (r, l) = (p.get("radius"), p.get("length"));
            let nose = p.get("nose");
            com = Vec3::new(-r * 0.36, l * 0.45, 0.0);
            16.0 * PI * r * l * (1.0 - nose * 0.35) * finish_factor(p)
        }
        PartKind::Satellite => p.get("mass_kg"),
        // A carrier structure (≈ 60 kg/m², honeycomb or a titanium skeleton) under the
        // ablator at its density and thickness: Orion's 5 m shield is ≈ 1.4 t of 4 cm Avcoat.
        PartKind::HeatShield => {
            let r = p.get("radius");
            let a = PI * r * r * 1.1;
            let rho = p.material.as_ref().map_or(510.0, |m| m.density);
            a * (60.0 + rho * p.get("thickness_cm") * 0.01)
        }
        PartKind::ReactionWheel => {
            25.0 + 110.0 * p.get("radius").powi(3) + p.get("torque_knm") * 1.5
        }
        PartKind::Rcs => {
            prop = Some(Propellant::Monoprop);
            propellant_kg = p.get("propellant_kg");
            6.0 + p.get("thrust_n") / 45.0 + 0.08 * propellant_kg
        }
        PartKind::Warhead => p.get("mass_kg"),
        PartKind::Seeker => 8.0 + 90.0 * p.get("radius").powi(2),
        // ISS arrays ≈ 3.5 kg/m² of cells with their blanket and mast, Juno's ≈ 3.8 (rigid
        // triple junction), roll-out arrays ≈ 2.6; plus the boom and its drive.
        PartKind::SolarPanel => {
            let (_, kg_m2) = super::systems::solar_cells(p.choice("cells"));
            p.get("area") * kg_m2 + 6.0 + 0.4 * p.get("area").sqrt()
        }
        PartKind::Battery => {
            let (wh_kg, _) = super::systems::battery_chemistry(p.choice("chemistry"));
            p.get("capacity_kwh") * 1000.0 / wh_kg * 1.15 + 2.0
        }
        PartKind::PowerPlant => {
            let kw = p.get("power_kw");
            match p.choice("kind") {
                // MMRTG: 110 W from 45 kg, 2.4 W/kg.
                0 => kw * 1000.0 / 2.45,
                // Shuttle fuel cell: 7 kW from 116 kg (60 W/kg).
                1 => kw * 1000.0 / 60.0 + 10.0,
                // Kilopower-class reactor with its shield and converters.
                _ => 400.0 + 110.0 * kw.powf(0.9),
            }
        }
        PartKind::Antenna => {
            let d = p.get("diameter");
            let base = match p.choice("kind") {
                0 => 0.3 + 2.0 * d,
                // A graphite dish ≈ 8 kg/m² with its feed and gimbal (MRO's 3 m is ≈ 60 kg).
                1 => 8.0 * PI * (d * 0.5).powi(2) + 3.0,
                2 => 25.0 * d * d,
                _ => 6.0 + 120.0 * d * d,
            };
            base + 0.05 * p.get("power_w")
        }
        // ISS radiators ≈ 5 kg/m² of panel with fluid.
        PartKind::Radiator => 5.0 * p.get("area") + 10.0,
        PartKind::Habitat => {
            let form = Form::of(kind, p);
            let (a, v) = if p.choice("kind") == 3 {
                let (rr, t) = (
                    super::systems::ring_radius(p),
                    super::systems::ring_tube_radius(p),
                );
                (4.0 * PI * PI * rr * t, 2.0 * PI * PI * rr * t * t)
            } else {
                (area, form.volume())
            };
            // Destiny: 14.5 t for 106 m³ under 120 m² of skin, outfitted (skin + racks).
            let shell = match p.choice("kind") {
                1 => a * 15.0 + v * 40.0,
                2 => a * 60.0,
                _ => a * 35.0 + v * 70.0,
            };
            shell + p.get("crew") * 90.0
        }
        PartKind::LifeSupport => {
            let e = super::systems::eclss(p.choice("kind"));
            let crew = p.get("crew");
            let stores = e.makeup_kg_day * crew * p.get("days");
            e.hardware_kg.0 + e.hardware_kg.1 * crew + stores
        }
        // The NASA Docking System ≈ 340 kg at 0.8 m.
        PartKind::DockingPort => 330.0 * (p.get("radius") / 0.8).powi(2),
        // ISS integrated truss ≈ 1.5 t per metre at 4.6 m wide with everything on it; a bare
        // lattice ≈ 40 kg/m per metre of width.
        PartKind::Truss => 40.0 * p.get("length") * p.get("width"),
        // An open aluminium thrust structure and a fitting per mount.
        PartKind::EngineMount => {
            let r = p.get("radius");
            PI * r * r * p.get("depth") * 150.0 + super::mounts::mount_count(p) as f32 * 60.0
        }
        PartKind::Float => {
            let (l, r) = (p.get("length"), p.get("radius"));
            match p.choice("kind") {
                // Aluminium pontoon ≈ 8 kg/m² of skin plus struts.
                0 => 2.0 * PI * r * l * 8.0 + 4.0 * l,
                // Coated fabric bag with its gas bottle.
                1 => 4.0 * PI * r * r * 1.2 + 6.0 + 2.0 * r * r * r,
                _ => 4.0 * PI * r * r * 12.0,
            }
        }
        PartKind::Custom => custom_mass(p, &mut propellant_kg, &mut prop),
    };
    // The structure scales with what it is made of (custom parts and shields already
    // weigh their own material).
    let dry = match &p.material {
        Some(m) => {
            let s = super::materials::structural_share(kind);
            dry * (1.0 - s + s * m.structure_factor())
        }
        None => dry,
    };
    let total = dry + propellant_kg;
    MassInfo {
        dry_kg: dry,
        propellant_kg,
        propellant: prop,
        com,
        inertia: inertia_of(&form, kind, total),
    }
}

/// A custom part's mass: its wall at its material's density, with frames and fittings, plus
/// what it holds.
pub fn custom_mass(p: &Params, propellant_kg: &mut f32, prop: &mut Option<Propellant>) -> f32 {
    let (vol, area) = super::systems::custom_volume_area(p);
    let rho = p.material.as_ref().map_or(2_840.0, |m| m.density);
    let shell = area * p.get("wall_mm") * 1e-3 * rho * 1.25;
    let inside = match p.choice("function") {
        1 => {
            let pr = propellant(p.choice("propellant"));
            *prop = Some(pr);
            *propellant_kg = vol * 0.94 * pr.density_kg_m3();
            0.0
        }
        // Racks, floor and crew (see the habitat).
        2 => vol * 70.0 + p.get("crew") * 90.0,
        // Cells at 250 Wh/L and 160 Wh/kg.
        3 => vol * 250_000.0 / 160.0,
        4 => area * 2.0,
        // Ballast: packed with the material itself.
        6 => vol * rho,
        _ => 0.0,
    };
    shell + inside
}

/// A shaped fuselage's mass from its skin: metal panels at their thickness and material,
/// with frames, stringers and floor (about as much again: a light aircraft's aluminium
/// fuselage is ≈ 5 kg per m² of skin with its structure, Raymer table 15.2), acrylic glazing
/// and what it carries inside.
pub fn fuselage_mass(p: &Params) -> f32 {
    let l = p.loft();
    let (metal, glass, _) = l.skin_areas();
    // Density, kg/m³, and structure over skin.
    let (rho, structure) = match p.choice("material") {
        1 => (1_600.0, 1.7),
        2 => (7_850.0, 1.9),
        // Spruce frames under doped fabric: the skin carries little.
        3 => (550.0, 2.6),
        _ => (2_700.0, 2.0),
    };
    let skin = metal * p.get("skin_mm") * 1e-3 * rho * structure;
    let glazing = glass * 0.005 * 1_190.0 * 1.4;
    let (_, top) = l.end_radii();
    let r = (l.volume_centroid().0 / l.length().max(0.1) / std::f32::consts::PI)
        .sqrt()
        .max(top);
    let inside = match p.choice("cabin") {
        // Seats, panel, controls and a 90 kg pilot.
        1 => 160.0,
        // An airliner's floor, seats, galleys, people and bags (see the tube's cabin).
        2 => 1_100.0 * l.length() * r,
        _ => 0.0,
    };
    skin + glazing + inside
}

/// Principal inertia of `mass` spread through `form` (solid for tanks and dense parts, a
/// shell for hollow structure).
fn inertia_of(form: &Form, kind: PartKind, mass: f32) -> Vec3 {
    let (lo, hi) = form.bounds();
    let size = hi - lo;
    match form {
        Form::Lathe { stations, .. } => {
            let r = stations.iter().map(|s| s.1).fold(0.0, f32::max) * 0.85;
            let l = size.y;
            let shell = matches!(
                kind,
                PartKind::Tube
                    | PartKind::Nose
                    | PartKind::Envelope
                    | PartKind::Decoupler
                    | PartKind::Cockpit
            );
            let k = if shell { 1.0 } else { 0.5 };
            let side = mass * (k * 0.5 * r * r * 2.0 * 0.5 + r * r * 0.25 + l * l / 12.0);
            Vec3::new(side, mass * k * r * r, side)
        }
        Form::Wheel { radius, width } => {
            let axle = 0.6 * mass * radius * radius;
            let other = mass * (3.0 * radius * radius + width * width) / 12.0;
            Vec3::new(axle, other, other)
        }
        _ => crate::chassis::box_inertia(mass, size * 0.85),
    }
}

/// How hard the gas in an envelope lifts per cubic metre at sea level, kg/m³ (air 1.225
/// minus the gas: helium 0.179 at 98 % purity ≈ 1.02, hydrogen 0.090 ≈ 1.10, hot air at
/// 100 °C ≈ 0.27).
pub fn gas_lift_per_m3(gas: usize) -> f32 {
    match gas {
        1 => 1.10,
        2 => 0.27,
        _ => 1.02,
    }
}

/// Density of the lifting gas at sea level, kg/m³.
pub fn gas_density(gas: usize) -> f32 {
    SEA_LEVEL_RHO - gas_lift_per_m3(gas)
}

/// Gas volume of an envelope, m³.
pub fn envelope_volume(p: &Params) -> f32 {
    let st = envelope_stations(p.get("length"), p.get("diameter") * 0.5);
    Form::Lathe {
        stations: st,
        square: 0.0,
    }
    .volume()
        * p.get("fill")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Part;

    fn engine(thrust: f32, eps: f32, cycle: f32, prop: f32) -> RocketEngineModel {
        rocket_engine(
            &Part::new(PartKind::RocketEngine)
                .with("thrust_kn", thrust)
                .with("expansion", eps)
                .with("cycle", cycle)
                .with("propellant", prop)
                .all_params(),
        )
    }

    #[test]
    fn a_merlin_like_engine_has_merlin_numbers() {
        // Merlin 1D: 914 kN vacuum, ε 16, 9.7 MPa, kerolox: 282 s SL, 311 s vac, ~0.46 m
        // exit radius, ~470 kg.
        let e = engine(914.0, 16.0, 0.0, 0.0);
        assert!((295.0..330.0).contains(&e.isp_vac_s), "{}", e.isp_vac_s);
        assert!((265.0..300.0).contains(&e.isp_sl_s), "{}", e.isp_sl_s);
        assert!((0.38..0.6).contains(&e.exit_radius), "{}", e.exit_radius);
        assert!((400.0..800.0).contains(&e.mass_kg), "{}", e.mass_kg);
        assert!(!e.separates_at_sea_level);
    }

    #[test]
    fn a_bigger_bell_trades_sea_level_for_vacuum() {
        let small = engine(1000.0, 15.0, 1.0, 1.0);
        let big = engine(1000.0, 90.0, 1.0, 1.0);
        assert!(big.isp_vac_s > small.isp_vac_s + 15.0);
        assert!(big.isp_sl_s < small.isp_sl_s);
        assert!(big.exit_radius > small.exit_radius * 2.0);
        // Hydrolox beats kerolox in vacuum by ~100 s.
        let h = engine(1000.0, 60.0, 1.0, 2.0);
        let k = engine(1000.0, 60.0, 1.0, 0.0);
        assert!(
            h.isp_vac_s > k.isp_vac_s + 80.0,
            "{} {}",
            h.isp_vac_s,
            k.isp_vac_s
        );
    }

    #[test]
    fn a_falcon_sized_tank_holds_about_its_propellant() {
        let p = Part::new(PartKind::Tank)
            .with("length", 41.0)
            .with("radius", 1.83)
            .all_params();
        let m = mass(PartKind::Tank, &p);
        assert!(
            (380_000.0..460_000.0).contains(&m.propellant_kg),
            "{}",
            m.propellant_kg
        );
        assert!((6_000.0..16_000.0).contains(&m.dry_kg), "{}", m.dry_kg);
    }

    #[test]
    fn clusters_keep_their_engines_apart() {
        for n in [1, 3, 5, 9, 13, 20, 33] {
            let l = cluster_layout(n, 1.0);
            assert_eq!(l.len(), n);
            for i in 0..n {
                for j in i + 1..n {
                    assert!((l[i] - l[j]).length() > 0.95, "{n}: {i} {j}");
                }
            }
        }
    }

    #[test]
    fn envelope_gas_lifts_like_a_real_airship() {
        // Hindenburg: 245 m × 41 m, 200 000 m³ of hydrogen, ~230 t gross lift.
        let p = Part::new(PartKind::Envelope)
            .with("length", 245.0)
            .with("diameter", 41.0)
            .with("gas", 1.0)
            .with("fill", 1.0)
            .all_params();
        let v = envelope_volume(&p);
        assert!((160_000.0..240_000.0).contains(&v), "{v}");
        let lift = v * gas_lift_per_m3(1);
        assert!((180_000.0..260_000.0).contains(&lift), "{lift}");
        let dry = mass(PartKind::Envelope, &p).dry_kg;
        assert!(dry < lift * 0.8, "{dry}");
    }
}
