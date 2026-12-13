//! A design to a machine: the vehicle components a craft's parts add up to, and the
//! rocketry module's [`RocketDesign`] for anything with rocket stages.
//!
//! - Every craft: one rigid body with the parts' summed mass, centre of mass and inertia (no
//!   joints to wobble), a compound collider of the parts' outlines (wheels and propellers
//!   left out), body drag from the parts' projected areas.
//! - Wheels and a powertrain: [`Wheels`] (suspension tuned to each corner's load) and a
//!   [`Drivetrain`] (torque curve from the motor's power and type, gears spread to the top
//!   speed); landing gear becomes aircraft wheels.
//! - Wings, fins and rudders: [`AeroSurface`]s at their mean chords, with ailerons, elevators,
//!   rudders, elevons and flaps from their control choice; rudders on boats work in water.
//! - Jets, propellers and ship screws: [`Propulsor`]s.
//! - Envelopes: [`LiftingGas`]; exotic antigravity materials: [`Antigravity`].
//! - Rockets and missiles: [`rocket_design`] for `rocket::spawn` (staging, Isp by pressure,
//!   gimbals and guidance are the rocketry module's).

use engine_core::math::{Quat, Vec3};
use engine_core::prelude::*;
use engine_world::physics::{Collider, ColliderShape, RigidBody, Velocity};
use engine_world::{SurfaceId, VehicleControls};

use super::catalog::PartKind;
use super::engine;
use super::geometry::{BodyShape, Form, HullShape};
use super::physics::{self, G0};
use super::resolve::Placed;
use super::stats::{mass_props, panel_aero};
use super::{CraftDesign, CraftKind};
use crate::aero::{
    AeroSurface, Aircraft, ControlAxis, Propulsion, Propulsor, PropulsorKind, SurfaceControl,
};
use crate::carsim::{Alignment, BrakeSpec, Compound, Pad};
use crate::chassis::{AeroBody, Vehicle, VehicleKind};
use crate::drivetrain::{Differential, DriveAxle, Drivetrain, EngineSpec, Gearbox};
use crate::rocket::{self, RocketDesign};
use crate::tire::TireModel;
use crate::wheels::{AntiRollBar, Assists, SteerInput, Suspension, Wheel, Wheels};

/// Lifting gas in a craft's envelopes: pushes up by the air it displaces (Archimedes),
/// following the air's density, so an airship floats to the height where it balances.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LiftingGas {
    /// m³.
    pub volume_m3: f32,
    /// The gas's density as a share of the air's at the same pressure (helium 0.146,
    /// hydrogen 0.073, hot air 0.78).
    pub density_ratio: f32,
    /// Where it lifts, body local.
    pub center: Vec3,
    /// Water ballast the pilot can drop (kg), carried at the centre of mass;
    /// `VehicleControls::lift` > 0 drops it, < 0 vents gas.
    pub ballast_kg: f32,
    /// Fixed trim ballast (kg) and where it hangs, body local: placed by the trim so the
    /// craft's weight sits right under the gas's centre and it floats level.
    pub trim_kg: f32,
    pub trim_at: Vec3,
    /// At the first step, take on ballast so the craft floats neutrally and level where it
    /// starts (as a ground crew weighs off an airship before it casts off).
    pub trim: bool,
}

impl Default for LiftingGas {
    fn default() -> Self {
        Self {
            volume_m3: 0.0,
            density_ratio: 0.146,
            center: Vec3::ZERO,
            ballast_kg: 0.0,
            trim_kg: 0.0,
            trim_at: Vec3::ZERO,
            trim: true,
        }
    }
}

/// Push every [`LiftingGas`] body up by its buoyancy in the air at its centre, pull it down by
/// its ballast, and let the pilot drop ballast or vent gas.
pub fn lifting_gas_system(
    mut q: Query<(
        &mut LiftingGas,
        &mut crate::chassis::VehicleForces,
        Option<&VehicleControls>,
    )>,
) {
    /// Share of the ballast dropped, or of the gas vented, per second at full input.
    const RATE: f32 = 0.05;
    for (mut gas, mut forces, controls) in &mut q {
        let f = forces.frame;
        if f.air.density <= 0.0 || f.gravity.length_squared() < 1e-6 {
            continue;
        }
        let g = f.gravity.length();
        let up = -f.gravity / g;
        let lift = f.air.density * (1.0 - gas.density_ratio) * gas.volume_m3 * g;
        if gas.trim {
            gas.trim = false;
            let b = (lift / g - f.mass).max(0.0);
            // Up to 4% of the gross lift is water ballast at the centre of mass; the rest
            // trims. Moments about the gas centre balance when
            // (m + water)·(com − cob) + trim·(at − cob) = 0, sideways and fore and aft.
            let water = b.min(0.04 * lift / g);
            let trim = b - water;
            let com = f.rotation.inverse() * (f.com - f.position).as_vec3();
            let off = (gas.center - com) * (f.mass + water) / trim.max(1.0);
            let off = Vec3::new(off.x, 0.0, off.z).clamp_length_max(40.0);
            gas.ballast_kg = water;
            gas.trim_kg = trim;
            gas.trim_at = Vec3::new(gas.center.x, com.y, gas.center.z) + off;
        }
        let input = controls.map_or(0.0, |c| c.lift);
        if input > 0.0 {
            gas.ballast_kg *= 1.0 - (RATE * input * f.dt).min(1.0);
        } else if input < 0.0 {
            gas.volume_m3 *= 1.0 - (RATE * 0.2 * -input * f.dt).min(1.0);
        }
        let at = f.to_world(gas.center);
        forces.add_at(up * lift, at);
        forces.add_at(f.gravity * gas.ballast_kg, f.com);
        forces.add_at(f.gravity * gas.trim_kg, f.to_world(gas.trim_at));
    }
}

/// Exotic matter that pushes back against gravity (a material with the antigravity trait):
/// an upward force of `lift_kg` × g × `level` at `center`, in air or vacuum alike. The pilot
/// turns the field up and down with `VehicleControls::lift`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Antigravity {
    /// The weight the material cancels at full field, kg.
    pub lift_kg: f32,
    /// Where it pushes, body local.
    pub center: Vec3,
    /// Field strength, 0..1.
    pub level: f32,
    /// The field that balances the craft's weight (set by the trim; 1 when it can't).
    pub balance: f32,
    /// At the first step, set the field so the craft hangs weightless where it starts.
    pub trim: bool,
}

impl Default for Antigravity {
    fn default() -> Self {
        Self {
            lift_kg: 0.0,
            center: Vec3::ZERO,
            level: 1.0,
            balance: 1.0,
            trim: true,
        }
    }
}

/// Push every [`Antigravity`] body up by its field.
pub fn antigravity_system(
    mut q: Query<(
        &mut Antigravity,
        &mut crate::chassis::VehicleForces,
        Option<&VehicleControls>,
    )>,
) {
    /// Share of the full field the pilot can change per second.
    const RATE: f32 = 0.2;
    for (mut ag, mut forces, controls) in &mut q {
        let f = forces.frame;
        if f.gravity.length_squared() < 1e-6 || ag.lift_kg <= 0.0 {
            continue;
        }
        if ag.trim {
            ag.trim = false;
            ag.level = (f.mass / ag.lift_kg).min(1.0);
            ag.balance = ag.level;
            // Trim the field fore and aft and side to side (as a ship's ballast is trimmed)
            // so it pushes straight up through the centre of mass; its height stays, so a
            // field above the centre of mass hangs the craft below it like a pendulum.
            let com = f.rotation.inverse() * (f.com - f.position).as_vec3();
            ag.center = Vec3::new(com.x, ag.center.y.max(com.y), com.z);
        }
        let input = controls.map_or(0.0, |c| c.lift);
        ag.level = (ag.level + input * RATE * f.dt).clamp(0.0, 1.0);
        forces.add_at(-f.gravity * ag.lift_kg * ag.level, f.to_world(ag.center));
    }
}

/// The exotic lift of a craft's parts.
pub fn antigravity(placed: &[Placed]) -> Option<Antigravity> {
    let (mut kg, mut moment) = (0.0, Vec3::ZERO);
    for p in placed {
        let k = super::systems::antigravity_kg(p.kind, &p.params);
        if k > 0.0 {
            kg += k;
            moment += p.to_craft(p.form().centroid()) * k;
        }
    }
    (kg > 0.0).then(|| Antigravity {
        lift_kg: kg,
        center: moment / kg,
        ..Default::default()
    })
}

/// Marks a body spawned from a design (the design itself is the [`CraftDesign`] component
/// beside it).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Craft;

fn rocket_kind(kind: PartKind) -> rocket::PartKind {
    use rocket::PartKind as R;
    match kind {
        PartKind::Capsule => R::Command,
        PartKind::Probe => R::Probe,
        PartKind::Tank => R::Tank,
        PartKind::RocketEngine => R::Engine,
        PartKind::Booster => R::Booster,
        PartKind::Decoupler => R::Decoupler,
        PartKind::RadialDecoupler => R::RadialDecoupler,
        PartKind::Nose => R::NoseCone,
        PartKind::Fin => R::Fin,
        PartKind::Rcs => R::Rcs,
        PartKind::ReactionWheel => R::ReactionWheel,
        PartKind::HeatShield => R::HeatShield,
        PartKind::Parachute => R::Parachute,
        PartKind::Leg | PartKind::BoosterLeg => R::Legs,
        PartKind::GridFin => R::Fin,
        PartKind::Fairing => R::Fairing,
        // A satellite is a probe: the payload the rest is flown for.
        PartKind::Satellite => R::Probe,
        PartKind::Warhead => R::Warhead,
        PartKind::Seeker => R::Seeker,
        _ => R::Structure,
    }
}

/// The rocketry module's design for `placed` (one part per placed copy; `PartSpec::part` is
/// the placed part's stable `index`). Stage numbers count from 0 there, from 1 in designs.
pub fn rocket_design(design: &CraftDesign, placed: &[Placed]) -> RocketDesign {
    let mut parts = Vec::with_capacity(placed.len());
    // The lowest satellite of a stack: those above it are pushed off faster, so a stack
    // let go at once fans out into a train.
    let stack_base = placed
        .iter()
        .filter(|p| p.kind == PartKind::Satellite)
        .map(|p| p.position.y)
        .fold(f32::MAX, f32::min);
    for p in placed {
        let mi = physics::mass(p.kind, &p.params);
        let form = p.form();
        let (lo, hi) = form.bounds();
        let (radius, top, length) = match &form {
            Form::Lathe { stations, .. } => (
                stations[0].1.max(0.01),
                stations[stations.len() - 1].1,
                (hi.y - lo.y).max(0.01),
            ),
            _ => {
                let s = hi - lo;
                (s.x.max(s.z) * 0.5, 0.0, s.y.max(0.01))
            }
        };
        let mut spec = rocket::PartSpec {
            part: p.index,
            catalog: p.kind.id().into(),
            name: if p.copy == 0 {
                p.kind.name().into()
            } else {
                format!("{} {}", p.kind.name(), p.copy + 1)
            },
            kind: rocket_kind(p.kind),
            parent: p.parent.map(|i| placed[i].index),
            position: p.to_craft((lo + hi) * 0.5),
            rotation: p.rotation,
            radius_m: radius,
            top_radius_m: top,
            length_m: length,
            dry_mass_kg: mi.dry_kg,
            stage: p.stage.map(|s| s.saturating_sub(1)).unwrap_or(0),
            ..Default::default()
        };
        match p.kind {
            PartKind::Tank => {
                let pr = mi.propellant.unwrap_or_default();
                let cap = physics::tank_volume(p.params.get("length"), p.params.get("radius"))
                    * pr.density_kg_m3();
                spec.tank = Some(rocket::TankSpec {
                    propellant: pr,
                    capacity_kg: cap,
                    loaded_kg: mi.propellant_kg.min(cap),
                });
            }
            PartKind::RocketEngine => {
                let e = physics::rocket_engine(&p.params);
                let n = e.count as f32;
                spec.engine = Some(rocket::EngineSpec {
                    thrust_vac_n: e.thrust_vac_n * n,
                    thrust_sl_n: e.thrust_sl_n * n,
                    isp_vac_s: e.isp_vac_s,
                    isp_sl_s: e.isp_sl_s,
                    gimbal_deg: e.gimbal_deg,
                    throttle_min: if e.cycle == 3 { 1.0 } else { 0.4 },
                    propellant: e.propellant,
                    axis: Vec3::Y,
                    nozzle_radius_m: e.exit_radius,
                    nozzles: cluster_nozzles(&e.layout, e.length),
                    ..Default::default()
                });
            }
            PartKind::Booster => {
                let n = physics::booster_nozzle(&p.params);
                let t = p.params.get("thrust_kn") * 1000.0;
                let (vac, sl) = physics::SOLID_ISP;
                spec.engine = Some(rocket::EngineSpec {
                    thrust_vac_n: t * vac / sl,
                    thrust_sl_n: t,
                    isp_vac_s: vac,
                    isp_sl_s: sl,
                    gimbal_deg: 0.0,
                    throttle_min: 1.0,
                    propellant: rocket::Propellant::Solid,
                    ignitions: 1,
                    spool_s: 0.3,
                    axis: Vec3::Y,
                    nozzle_radius_m: n.exit_radius,
                    nozzles: Vec::new(),
                });
                spec.tank = Some(rocket::TankSpec::full(
                    rocket::Propellant::Solid,
                    mi.propellant_kg,
                ));
            }
            PartKind::Decoupler | PartKind::RadialDecoupler => {
                spec.decoupler = Some(rocket::DecouplerSpec {
                    impulse_ns: 400.0 + 1500.0 * radius * radius,
                    cut_parent: true,
                });
            }
            PartKind::Fin => {
                let a = panel_aero(p);
                spec.fins = Some(rocket::FinSpec {
                    area_m2: a.map(|a| a.area).unwrap_or(0.5),
                    count: 1,
                    span_m: p.params.get("span"),
                    steerable: p.params.flag("control"),
                    max_deflection_deg: 20.0,
                    deploys: false,
                });
            }
            PartKind::Rcs => {
                spec.rcs = Some(rocket::RcsSpec {
                    thrust_n: p.params.get("thrust_n"),
                    nozzles: 4,
                    ..Default::default()
                });
                if mi.propellant_kg > 0.0 {
                    spec.tank = Some(rocket::TankSpec::full(
                        rocket::Propellant::Monoprop,
                        mi.propellant_kg,
                    ));
                }
            }
            PartKind::Leg => {
                let l = p.params.get("length");
                let foot = Vec3::new(l * 0.48, -l * 0.74 - l * 0.024, 0.0);
                spec.legs = Some(rocket::LegSpec {
                    foot_m: side(p, foot) - side(p, (lo + hi) * 0.5),
                    pad_radius_m: l * 0.16,
                    folds: false,
                    deploy_s: 0.0,
                });
            }
            PartKind::BoosterLeg => {
                let l = p.params.get("length");
                let foot = super::geometry::booster_leg_foot(&p.params);
                spec.legs = Some(rocket::LegSpec {
                    foot_m: side(p, foot) - side(p, (lo + hi) * 0.5),
                    pad_radius_m: super::geometry::booster_leg_pad(l),
                    folds: true,
                    deploy_s: 2.5 + 0.15 * l,
                });
            }
            // A lattice lifts like a stack of short wings: against its outline it carries
            // about as much again as a flat plate of that size, and it turns to steer.
            PartKind::GridFin => {
                let (s, w) = (p.params.get("size"), p.params.get("width"));
                spec.fins = Some(rocket::FinSpec {
                    area_m2: s * w * 2.0,
                    count: 1,
                    span_m: s,
                    steerable: true,
                    max_deflection_deg: 20.0,
                    deploys: true,
                });
            }
            // Pushed off sideways at about 2.5 m/s.
            PartKind::Fairing => {
                spec.decoupler = Some(rocket::DecouplerSpec {
                    impulse_ns: mi.dry_kg * 2.5,
                    cut_parent: true,
                });
            }
            PartKind::Satellite => {
                let up = (p.position.y - stack_base).max(0.0);
                spec.decoupler = Some(rocket::DecouplerSpec {
                    impulse_ns: mi.dry_kg * (0.25 + 0.06 * up),
                    cut_parent: true,
                });
            }
            PartKind::ReactionWheel => {
                spec.wheel = Some(rocket::ReactionWheelSpec {
                    torque_nm: p.params.get("torque_knm") * 1000.0,
                });
            }
            PartKind::HeatShield => {
                // The shield's material sets how hot its face may run and how well it sheds
                // heat by radiation; its char layer holds more heat the higher its specific
                // heat (Avcoat ≈ 1 300 J/kg·K).
                let r = p.params.get("radius");
                let base = rocket::HeatShieldSpec::default();
                let (max_t, eps, cp) = p
                    .params
                    .material
                    .as_ref()
                    .map_or((base.max_temperature_k, base.emissivity, 1_300.0), |m| {
                        (m.max_temp_k, m.emissivity, m.specific_heat)
                    });
                spec.heat_shield = Some(rocket::HeatShieldSpec {
                    nose_radius_m: r * 1.2,
                    heat_capacity_j_k: 2.0e5 * r * r * (cp / 1_300.0),
                    max_temperature_k: max_t,
                    emissivity: eps,
                });
            }
            PartKind::Capsule => {
                // Capsules carry their own heat shield on the base.
                let r = p.params.get("radius");
                spec.heat_shield = Some(rocket::HeatShieldSpec {
                    nose_radius_m: r * 1.2,
                    heat_capacity_j_k: 2.0e5 * r * r,
                    ..Default::default()
                });
            }
            PartKind::Parachute => {
                let d = p.params.get("canopy_m");
                spec.parachute = Some(rocket::ParachuteSpec {
                    area_m2: std::f32::consts::PI * d * d * 0.25,
                    ..Default::default()
                });
            }
            PartKind::Seeker => {
                spec.guidance = Some(rocket::GuidanceSpec {
                    seeker_cone_deg: p.params.get("cone_deg") * 0.5,
                    nav_gain: p.params.get("nav_gain"),
                    ..Default::default()
                });
            }
            _ => {}
        }
        parts.push(spec);
    }
    RocketDesign {
        name: design.name.clone(),
        parts,
        stages: Vec::new(),
    }
}

/// A point in a placed part's own axes as the rocket module sees them (a mirrored copy's X
/// runs the other way).
fn side(p: &Placed, local: Vec3) -> Vec3 {
    if p.mirrored {
        Vec3::new(-local.x, local.y, local.z)
    } else {
        local
    }
}

/// The nozzle exits of an engine cluster for the rocket module, from the part's centre: the
/// centre engine first, then the ring in pairs across it, so the engines that stay lit when
/// only some burn push through the middle.
fn cluster_nozzles(layout: &[engine_core::math::Vec2], length: f32) -> Vec<Vec3> {
    if layout.len() < 2 {
        return Vec::new();
    }
    let mut at: Vec<engine_core::math::Vec2> = layout.to_vec();
    at.sort_by(|a, b| {
        let (ra, rb) = ((a.length() * 100.0).round(), (b.length() * 100.0).round());
        ra.total_cmp(&rb)
            .then(a.y.atan2(a.x).total_cmp(&b.y.atan2(b.x)))
    });
    // Rings of equal radius, each walked in pairs across the centre.
    let mut out: Vec<engine_core::math::Vec2> = Vec::with_capacity(at.len());
    let mut i = 0;
    while i < at.len() {
        let r = (at[i].length() * 100.0).round();
        let mut j = i;
        while j < at.len() && (at[j].length() * 100.0).round() == r {
            j += 1;
        }
        let ring = &at[i..j];
        let half = ring.len() / 2;
        if ring.len() > 2 && ring.len().is_multiple_of(2) {
            // 0, n/2, then the pair square to it, and so on.
            let mut order: Vec<usize> = Vec::with_capacity(ring.len());
            let mut step = half;
            let mut seen = vec![false; half];
            while step >= 1 {
                let mut k = 0;
                while k < half {
                    if !seen[k] {
                        seen[k] = true;
                        order.push(k);
                        order.push(k + half);
                    }
                    k += step;
                }
                step /= 2;
            }
            out.extend(order.into_iter().map(|k| ring[k]));
        } else {
            out.extend_from_slice(ring);
        }
        i = j;
    }
    out.into_iter()
        .map(|v| Vec3::new(v.x, -length * 0.5, v.y))
        .collect()
}

/// A part's outline as a collider in the craft's frame (`None` for wheels, propellers and
/// parts too small to matter).
pub fn part_collider(p: &Placed) -> Option<(Vec3, Quat, ColliderShape)> {
    match p.kind {
        PartKind::Wheel
        | PartKind::Propeller
        | PartKind::Screw
        | PartKind::Gear
        | PartKind::Rcs
        | PartKind::Parachute
        | PartKind::Motor => return None,
        // A stowed airbag is a flat pack.
        PartKind::Float if p.params.choice("kind") == 1 && !p.params.enabled => return None,
        _ => {}
    }
    let form = p.form();
    let mut pts: Vec<Vec3> = Vec::new();
    match &form {
        Form::Lathe { stations, square } => {
            let around = 12;
            for &(y, r) in stations.iter() {
                for k in 0..around {
                    let a = k as f32 / around as f32 * std::f32::consts::TAU;
                    let rr = r * super::geometry::square_radius(a, *square);
                    pts.push(Vec3::new(a.cos() * rr, y, -a.sin() * rr));
                }
            }
        }
        Form::Box { center, half } => {
            let h = *half * 0.98;
            for k in 0..8 {
                pts.push(
                    *center
                        + Vec3::new(
                            if k & 1 == 0 { -h.x } else { h.x },
                            if k & 2 == 0 { -h.y } else { h.y },
                            if k & 4 == 0 { -h.z } else { h.z },
                        ),
                );
            }
        }
        Form::Panel { .. } => {
            let t = form.panel_thickness().max(0.02) * 0.5;
            let c = form.panel_corners();
            let n = (c[2] - c[0]).cross(c[3] - c[1]).normalize_or(Vec3::Y);
            for q in c {
                pts.push(q + n * t);
                pts.push(q - n * t);
            }
        }
        Form::Hull(h) => {
            for k in 0..=12 {
                let s = k as f32 / 12.0;
                let z = h.z(s);
                for (x, y) in h.outline(s) {
                    pts.push(Vec3::new(x, y, z));
                    pts.push(Vec3::new(-x, y, z));
                }
            }
        }
        Form::Wheel { .. } => return None,
        Form::Loft(l) => {
            for row in l.sample(1, 1).rows {
                pts.extend(row);
            }
        }
    }
    let pts: Vec<Vec3> = pts.into_iter().map(|q| p.to_craft(q)).collect();
    Some((
        Vec3::ZERO,
        Quat::IDENTITY,
        ColliderShape::ConvexHull { points: pts.into() },
    ))
}

/// The compound collider of a craft.
pub fn collider(placed: &[Placed]) -> Collider {
    let shapes: Vec<(Vec3, Quat, ColliderShape)> =
        placed.iter().filter_map(part_collider).collect();
    Collider {
        shape: if shapes.is_empty() {
            ColliderShape::Sphere { radius: 0.5 }
        } else {
            ColliderShape::Compound(shapes)
        },
        surface: SurfaceId(11),
        ..Default::default()
    }
}

/// Wheels from wheel parts (cars) and landing gear (planes), front to back, left before right.
/// The centre of a wheel or landing-gear part's wheel (craft frame), if it is one.
fn wheel_center(p: &Placed) -> Option<Vec3> {
    match p.kind {
        PartKind::Wheel => Some(p.to_craft(Vec3::new(p.params.get("width") * 0.5, 0.0, 0.0))),
        PartKind::Gear => Some(p.to_craft(Vec3::new(0.0, -p.params.get("height"), 0.0))),
        _ => None,
    }
}

/// The placed parts that become wheels, in the order [`wheels`] lists them (front to back,
/// then left to right).
pub fn wheel_sources(placed: &[Placed]) -> Vec<usize> {
    let mut v: Vec<(usize, Vec3)> = placed
        .iter()
        .enumerate()
        .filter_map(|(i, p)| wheel_center(p).map(|c| (i, c)))
        .collect();
    v.sort_by(|a, b| a.1.z.total_cmp(&b.1.z).then(a.1.x.total_cmp(&b.1.x)));
    v.into_iter().map(|(i, _)| i).collect()
}

pub fn wheels(kind: CraftKind, placed: &[Placed], mass: f32, com: Vec3) -> Option<Wheels> {
    struct W {
        center: Vec3,
        radius: f32,
        width: f32,
        travel: f32,
        steer: bool,
        brake: bool,
        grip: f32,
        gear: bool,
        tune: Option<Tune>,
    }
    /// A car wheel's tyre, spring, damper, alignment and brake settings.
    struct Tune {
        compound: Compound,
        pressure: f32,
        ride_hz: f32,
        progression: f32,
        preload: f32,
        damping: f32,
        rebound: f32,
        knee: f32,
        arb: f32,
        alignment: Alignment,
        pad: Pad,
        vented: bool,
    }
    let mut ws: Vec<W> = Vec::new();
    for p in placed {
        match p.kind {
            PartKind::Wheel => ws.push(W {
                center: p.to_craft(Vec3::new(p.params.get("width") * 0.5, 0.0, 0.0)),
                radius: p.params.get("radius"),
                width: p.params.get("width"),
                travel: p.params.get("travel"),
                steer: p.params.flag("steer"),
                brake: p.params.flag("brake"),
                grip: Compound::from_index(p.params.choice("compound")).data().dry
                    * p.params.get("grip_trim"),
                gear: false,
                tune: Some(Tune {
                    compound: Compound::from_index(p.params.choice("compound")),
                    pressure: p.params.get("pressure"),
                    ride_hz: p.params.get("ride_hz"),
                    progression: p.params.get("progression"),
                    preload: p.params.get("preload"),
                    damping: p.params.get("damping"),
                    rebound: p.params.get("rebound"),
                    knee: p.params.get("damper_knee"),
                    arb: p.params.get("arb"),
                    alignment: Alignment {
                        camber_deg: p.params.get("camber"),
                        toe_deg: p.params.get("toe"),
                        caster_deg: if p.params.flag("steer") {
                            p.params.get("caster")
                        } else {
                            0.0
                        },
                        camber_gain: p.params.get("camber_gain"),
                    },
                    pad: Pad::from_index(p.params.choice("pads")),
                    vented: p.params.flag("vented"),
                }),
            }),
            PartKind::Gear => {
                let h = p.params.get("height");
                let r = p.params.get("wheel_radius");
                ws.push(W {
                    center: p.to_craft(Vec3::new(0.0, -h, 0.0)),
                    radius: r,
                    width: r * 0.55,
                    travel: (h * 0.2).clamp(0.08, 0.5),
                    steer: p.params.flag("steer"),
                    brake: !p.params.flag("steer"),
                    grip: 0.9,
                    gear: true,
                    tune: None,
                });
            }
            _ => {}
        }
    }
    if ws.is_empty() {
        return None;
    }
    ws.sort_by(|a, b| {
        a.center
            .z
            .total_cmp(&b.center.z)
            .then(a.center.x.total_cmp(&b.center.x))
    });
    // Static load per wheel: split between the front-most and rear-most axles by lever.
    let zf = ws.iter().map(|w| w.center.z).fold(f32::MAX, f32::min);
    let zr = ws.iter().map(|w| w.center.z).fold(f32::MIN, f32::max);
    let wb = (zr - zf).max(0.1);
    let front_share = ((zr - com.z) / wb).clamp(0.05, 0.95);
    let front_n = ws
        .iter()
        .filter(|w| w.center.z < zf + wb * 0.5)
        .count()
        .max(1);
    let rear_n = (ws.len() - front_n).max(1);
    let out: Vec<Wheel> = ws
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let front = w.center.z < zf + wb * 0.5;
            let corner = if front {
                mass * front_share / front_n as f32
            } else {
                mass * (1.0 - front_share) / rear_n as f32
            };
            let (susp, sag) = match &w.tune {
                // A car wheel: spring rate from its ride frequency (k = m·(2πf)²), damping
                // from its fraction of critical, digressive above the knee.
                Some(t) => {
                    let k = corner * (std::f32::consts::TAU * t.ride_hz).powi(2);
                    let c = 2.0 * t.damping * (k * corner).sqrt();
                    let sag = ((corner * G0 - t.preload).max(0.0) / k / w.travel).clamp(0.05, 0.85);
                    let s = Suspension {
                        travel_m: w.travel,
                        stiffness: k,
                        bump_damping: c * 0.8,
                        rebound_damping: c * 0.8 * t.rebound,
                        preload_n: t.preload,
                        progression: t.progression,
                        damper_knee: t.knee,
                        damper_high: 0.45,
                    };
                    (s, sag)
                }
                None => (
                    Suspension::tuned(w.travel, corner, 0.4, if w.gear { 0.5 } else { 0.42 }),
                    0.4,
                ),
            };
            // The ray starts above the wheel centre by the spring's length at rest.
            let mount = w.center + Vec3::Y * (w.travel * (1.0 - sag));
            let side = if w.center.x < -0.01 {
                "left"
            } else if w.center.x > 0.01 {
                "right"
            } else {
                "centre"
            };
            Wheel {
                name: format!("{} {side} {i}", if front { "front" } else { "rear" }),
                mount,
                radius: w.radius,
                width: w.width,
                inertia: 0.6
                    * (8.0 + 130.0 * w.radius * w.radius * (w.width / 0.25))
                    * w.radius
                    * w.radius,
                suspension: susp,
                tire: TireModel {
                    grip: w.grip,
                    rolling_resistance: if w.gear { 0.02 } else { 0.013 },
                    compound: w.tune.as_ref().map_or(Compound::Street, |t| t.compound),
                    pressure_bar: w.tune.as_ref().map_or(2.3, |t| t.pressure),
                    ..Default::default()
                },
                alignment: w
                    .tune
                    .as_ref()
                    .map_or_else(Alignment::default, |t| t.alignment),
                brake: BrakeSpec {
                    pad: w.tune.as_ref().map_or(Pad::Street, |t| t.pad),
                    vented: w.tune.as_ref().is_none_or(|t| t.vented),
                    ..Default::default()
                },
                steer: if w.steer {
                    if kind == CraftKind::Plane {
                        SteerInput::Yaw
                    } else {
                        SteerInput::Steer
                    }
                } else {
                    SteerInput::None
                },
                max_steer_deg: if w.steer {
                    if w.gear { 25.0 } else { 34.0 }
                } else {
                    0.0
                },
                // Brakes sized to the corner's load and the tyre: about 1 g of stopping.
                brake_nm: if w.brake {
                    corner * G0 * w.radius * if front { 1.4 } else { 1.0 }
                } else {
                    0.0
                },
                handbrake_nm: if !front && !w.gear {
                    corner * G0 * w.radius * 2.0
                } else {
                    0.0
                },
                ..Default::default()
            }
        })
        .collect();
    // Anti-roll bars and driven axles pair a left and a right wheel at the same z.
    let mut pairs = Vec::new();
    for i in 0..ws.len() {
        for j in 0..ws.len() {
            if ws[i].center.x < -0.05
                && ws[j].center.x > 0.05
                && (ws[i].center.z - ws[j].center.z).abs() < 0.15
            {
                pairs.push((i, j));
            }
        }
    }
    let anti_roll = if kind == CraftKind::Car {
        pairs
            .iter()
            .map(|&(l, r)| {
                let front = ws[l].center.z < zf + wb * 0.5;
                let arb = |i: usize| ws[i].tune.as_ref().map_or(1.0, |t| t.arb);
                AntiRollBar {
                    left: l,
                    right: r,
                    stiffness: mass * if front { 14.0 } else { 7.0 } * 0.5 * (arb(l) + arb(r)),
                }
            })
            .collect()
    } else {
        Vec::new()
    };
    Some(Wheels {
        wheels: out,
        anti_roll,
        assists: if kind == CraftKind::Car {
            Assists::default()
        } else {
            Assists {
                abs: true,
                traction_control: false,
                steering_limit: 0.0,
                stability_deg: 0.0,
            }
        },
        steer_at_speed: if kind == CraftKind::Car { 0.35 } else { 0.5 },
        ..Default::default()
    })
}

/// The drivetrain for a car's motor, driving the wheels marked Driven.
pub fn drivetrain(placed: &[Placed], wheels: &Wheels, mass: f32) -> Option<Drivetrain> {
    let motor = placed.iter().find(|p| p.kind == PartKind::Motor)?;
    let m = engine::model(PartKind::Motor, &motor.params);
    let power = m.peak_power_w.max(1_000.0);
    let gears = motor.params.get("gears").round().max(1.0) as usize;
    let rpm_to_rad = crate::drivetrain::RPM_TO_RAD;
    let (curve, idle, redline, sound) = (m.curve.clone(), m.idle_rpm, m.redline_rpm, m.sound);
    let electric = m.family == engine::Family::Electric;
    // Gearing: top gear reaches the estimated top speed at the redline.
    let r = wheels
        .wheels
        .iter()
        .map(|w| w.radius)
        .fold(0.0, f32::max)
        .max(0.2);
    let top = (power * 0.88 / (0.5 * 1.225 * 0.75)).cbrt().min(110.0);
    let top_ratio = if gears == 1 { 1.0 } else { 0.78f32 };
    let final_drive = redline * rpm_to_rad * r / (top * 1.02 * top_ratio);
    let peak_t = curve.iter().map(|c| c[1]).fold(0.0, f32::max).max(1.0);
    let ratios: Vec<f32> = if gears == 1 {
        vec![1.0]
    } else {
        // First gear: about the most the tyres can take at full torque.
        let first =
            (mass * G0 * 0.95 * r / (peak_t * final_drive * 0.9)).clamp(top_ratio * 1.6, 5.0);
        (0..gears)
            .map(|g| {
                let t = g as f32 / (gears - 1) as f32;
                first * (top_ratio / first).powf(t.powf(0.9))
            })
            .collect()
    };
    // Driven axles.
    let mut axles = Vec::new();
    let n = wheels.wheels.len();
    let driven: Vec<usize> = (0..n)
        .filter(|&i| {
            placed
                .iter()
                .filter(|p| p.kind == PartKind::Wheel && p.params.flag("drive"))
                .any(|p| {
                    let c = p.to_craft(Vec3::new(p.params.get("width") * 0.5, 0.0, 0.0));
                    let m = wheels.wheels[i].mount;
                    (c.x - m.x).abs() < 0.05 && (c.z - m.z).abs() < 0.05
                })
        })
        .collect();
    let mut used = vec![false; n];
    for &l in &driven {
        if used[l] || wheels.wheels[l].mount.x >= 0.0 {
            continue;
        }
        if let Some(&r) = driven.iter().find(|&&r| {
            !used[r]
                && wheels.wheels[r].mount.x > 0.0
                && (wheels.wheels[r].mount.z - wheels.wheels[l].mount.z).abs() < 0.15
        }) {
            used[l] = true;
            used[r] = true;
            axles.push(DriveAxle {
                left: l,
                right: r,
                split: 0.0,
                differential: Differential::Limited {
                    preload_nm: 60.0,
                    lock: 0.3,
                },
            });
        }
    }
    if axles.is_empty() {
        return None;
    }
    let share = 1.0 / axles.len() as f32;
    for a in &mut axles {
        a.split = share;
    }
    // Front axles of all-wheel drive cars get a little less (rear-biased AWD).
    if axles.len() == 2 {
        axles[0].split = 0.42;
        axles[1].split = 0.58;
    }
    Some(Drivetrain {
        engine: EngineSpec {
            torque_curve: curve,
            idle_rpm: idle,
            redline_rpm: redline,
            // Crank, flywheel and clutch grow with displacement; a motor's rotor is light.
            inertia: if electric {
                0.08
            } else {
                0.06 + 0.055 * m.litres
            },
            // Friction and pumping with the throttle shut.
            engine_brake_nm: if electric {
                30.0
            } else {
                0.16 * m.peak_torque_nm
            },
            sound,
            turbo: m.turbo,
        },
        gearbox: Gearbox {
            ratios,
            final_drive,
            ..Default::default()
        },
        axles,
        ..Default::default()
    })
}

/// Lifting surfaces from wings, fins and rudders.
/// Spanwise strips a wing panel flies as.
const WING_STRIPS: usize = 4;

pub fn aircraft(kind: CraftKind, placed: &[Placed]) -> Option<Aircraft> {
    let mut surfaces = Vec::new();
    let com = mass_props(placed).com;
    for p in placed {
        let control_choice = match p.kind {
            PartKind::Wing => p.params.choice("control"),
            PartKind::Fin => {
                if p.params.flag("control") {
                    6
                } else {
                    0
                }
            }
            PartKind::Rudder => 3,
            _ => continue,
        };
        let Some(a) = panel_aero(p) else {
            continue;
        };
        let f = p.form();
        let (root, tip, thick) = match f {
            Form::Panel {
                root,
                tip,
                thickness,
                ..
            } => (root, tip, thickness),
            _ => continue,
        };
        // Surface frame: chord −Z, span +X, lift +Y (the panel's).
        let c = f.panel_corners();
        let chord = ((c[0] - c[1]) + (c[3] - c[2])).normalize_or(Vec3::NEG_Z);
        let span = (c[3] + c[2] - c[0] - c[1]).normalize_or(Vec3::X);
        let fwd = p.dir_to_craft(chord);
        // The mean span line leans back with sweep; the surface frame needs the span
        // square to the chord, or its rotation is skewed (a swept fin read as yawed).
        let sp = p.dir_to_craft(span);
        let mut sp = (sp - fwd * sp.dot(fwd)).normalize_or(sp);
        let mut up = (-fwd).cross(sp).normalize_or(Vec3::Y);
        // Keep lift pointing up (or to the right for vertical ones).
        if up.y < -0.2 || (up.y.abs() <= 0.2 && up.x < 0.0) {
            up = -up;
            sp = -sp;
        }
        let rotation = Quat::from_mat3(&engine_core::math::Mat3::from_cols(sp, up, -fwd));
        let side = if a.ac.x < -0.05 { -1.0 } else { 1.0 };
        // Roll right (+) raises the left wing: more lift on the left, less on the right.
        let roll = -side;
        // Nose up (+) pushes a tail surface down (less lift) and a canard up.
        let pitch = if a.ac.z > com.z { -1.0 } else { 1.0 };
        let vertical = up.y.abs() < 0.5;
        let ctl = |axis: ControlAxis, gain: f32| SurfaceControl {
            axis,
            gain,
            max_deg: 25.0,
            rate_deg_s: 120.0,
        };
        let (control, control2) = match control_choice {
            // Ailerons droop together as flaps too (flaperons).
            1 => (
                Some(ctl(ControlAxis::Roll, roll)),
                Some(SurfaceControl {
                    max_deg: 20.0,
                    ..ctl(ControlAxis::Flaps, 1.0)
                }),
            ),
            2 => (Some(ctl(ControlAxis::Pitch, pitch)), None),
            3 => (
                Some(ctl(ControlAxis::Yaw, if up.x >= 0.0 { -1.0 } else { 1.0 })),
                None,
            ),
            4 => (
                Some(ctl(ControlAxis::Pitch, pitch)),
                Some(ctl(ControlAxis::Roll, roll * 0.8)),
            ),
            5 => (Some(ctl(ControlAxis::Flaps, 1.0)), None),
            6 => (
                Some(if vertical {
                    ctl(ControlAxis::Yaw, -1.0)
                } else {
                    ctl(ControlAxis::Pitch, pitch)
                }),
                None,
            ),
            _ => (None, None),
        };
        let flap_fraction = match p.kind {
            PartKind::Wing => p.params.get("flap"),
            PartKind::Rudder => 0.6,
            PartKind::Fin if control.is_some() => 0.35,
            _ => 0.0,
        };
        let camber = if p.kind == PartKind::Wing {
            p.params.get("camber")
        } else {
            0.0
        };
        let ar = 2.0 * a.span * a.span / a.area.max(1e-3);
        let base = AeroSurface {
            name: format!("{} {}", p.kind.name().to_lowercase(), p.index),
            position: a.ac,
            rotation,
            chord: a.mac,
            span: a.span,
            aspect_ratio: Some(if vertical { ar * 0.75 } else { ar }),
            lift_slope: std::f32::consts::TAU * a.sweep.cos().max(0.3),
            skin_friction: 0.008 + 0.06 * thick * thick,
            // Thin airfoil theory: α0 ≈ −2 × camber (radians) ⇒ ≈ −115° × camber.
            zero_lift_aoa_deg: -115.0 * camber,
            stall_high_deg: 14.0 + 30.0 * (thick - 0.12) + if tip < root * 0.5 { 1.0 } else { 0.0 },
            stall_low_deg: -12.0,
            flap_fraction,
            control,
            control2,
            water: kind == CraftKind::Boat && p.kind == PartKind::Rudder,
            ..Default::default()
        };
        // A wing of any size flies as spanwise strips, each at its own place, chord and
        // twist: roll damps itself (the down-going tip meets the air at a larger angle),
        // washout keeps the tips flying after the roots stall, and a sideslip meets the
        // swept, dihedralled panel strip by strip. Each strip keeps the whole wing's aspect
        // ratio, so the induced drag and lift slope stay the wing's.
        let strips = if p.kind == PartKind::Wing && a.span >= 1.0 && !base.water {
            WING_STRIPS
        } else {
            1
        };
        let washout = if p.kind == PartKind::Wing {
            p.params.get("washout_deg").to_radians()
        } else {
            0.0
        };
        if strips == 1 && washout == 0.0 {
            surfaces.push(base);
            continue;
        }
        for k in 0..strips {
            let (t0, t1) = (k as f32 / strips as f32, (k + 1) as f32 / strips as f32);
            let tm = 0.5 * (t0 + t1);
            let le = c[0].lerp(c[3], tm);
            let te = c[1].lerp(c[2], tm);
            // Nose-down twist about the span line (lift stays up: `sp` points so that
            // `up` is up, and a turn about +sp lifts the nose).
            let twist = Quat::from_axis_angle(sp, -washout * tm);
            surfaces.push(AeroSurface {
                name: format!("{} {}.{k}", p.kind.name().to_lowercase(), p.index),
                position: p.to_craft(le.lerp(te, 0.25)),
                rotation: twist * rotation,
                chord: le.distance(te),
                span: a.span * (t1 - t0),
                // Ailerons sit outboard, flaps inboard: each strip moves with its share.
                control: match control_choice {
                    1 if strips > 1 && tm < 0.5 => base.control2,
                    _ => base.control,
                },
                control2: match control_choice {
                    1 if strips > 1 => None,
                    _ => base.control2,
                },
                ..base.clone()
            });
        }
    }
    // A hull resists being pushed sideways through the water far more than a rudder does:
    // without it a boat slides round a turn like a dart (all its side force at the stern)
    // and needs hundreds of metres to come about. Its underwater body acts as a long, very
    // low-aspect keel just ahead of amidships (Gerr, "The Nature of Boats": the centre of
    // lateral resistance sits about 40-45 % of the waterline aft of the bow).
    if kind == CraftKind::Boat
        && let Some(h) = placed.iter().find(|p| p.kind == PartKind::Hull)
    {
        let shape = HullShape::of(&h.params);
        let draft = (shape.depth * 0.3).max(0.1);
        let chord = shape.length * 0.6;
        let area = draft * chord;
        // Against the surface the keel's image doubles its span.
        let aspect = 2.0 * (2.0 * draft).powi(2) / (2.0 * area);
        let sideways = Quat::from_mat3(&engine_core::math::Mat3::from_cols(
            Vec3::NEG_Y,
            Vec3::X,
            Vec3::Z,
        ));
        surfaces.push(AeroSurface {
            name: "hull keel".into(),
            position: h.to_craft(Vec3::new(0.0, draft * 0.45, -shape.length * 0.07)),
            rotation: h.rotation * sideways,
            chord,
            span: draft,
            aspect_ratio: Some(aspect),
            lift_slope: std::f32::consts::TAU,
            skin_friction: 0.0,
            zero_lift_aoa_deg: 0.0,
            // Low-aspect bodies keep lifting to large drift angles.
            stall_high_deg: 35.0,
            stall_low_deg: -35.0,
            water: true,
            ..Default::default()
        });
    }
    if surfaces.is_empty() {
        None
    } else {
        Some(Aircraft {
            surfaces,
            gear_down: true,
            gear: 1.0,
            ..Default::default()
        })
    }
}

/// The sound of an engine part's designed engine.
fn voice(p: &Placed) -> crate::aero::EngineVoice {
    let m = engine::model(p.kind, &p.params);
    crate::aero::EngineVoice {
        kind: m.sound,
        idle_rpm: m.idle_rpm,
        max_rpm: m.redline_rpm,
        turbo: m.turbo,
    }
}

/// Engines that push through the vehicle module (jets, propellers, ship screws; rocket
/// engines on planes and cars).
/// A propeller's or screw's rotor and the engine behind it, worked out in the fluid it
/// turns in: blades from the part's diameter and blade count, the pitch a fixed-pitch rotor
/// of its kind usually has, the engine model's power and output shaft speed.
pub fn rotor_drive(p: &Placed) -> crate::aero::RotorDrive {
    use crate::aero::{PowerLapse, RotorDrive};
    use crate::fluid::Medium;
    use crate::fluid::rotor::{Rotor, RotorMap};
    let m = engine::model(p.kind, &p.params);
    let blades = (p.params.get("blades").round() as u32).max(2);
    let screw = p.kind == PartKind::Screw;
    let rotor = Rotor {
        diameter: p.params.get("diameter").max(0.1),
        blades,
        pitch_ratio: if screw { 1.0 } else { 0.72 },
        // Blade area: slender propeller blades, broad screw blades.
        area_ratio: if screw {
            (0.18 * blades as f32).min(1.0)
        } else {
            0.042 * blades as f32
        },
        hub_ratio: if screw { 0.2 } else { 0.12 },
    };
    let medium = if screw {
        Medium::sea()
    } else {
        Medium::air_sea_level()
    };
    let max_rpm = m.output_rpm.max(100.0);
    let lapse = match m.family {
        engine::Family::Electric => PowerLapse::None,
        engine::Family::Turbine => PowerLapse::Turbine,
        engine::Family::Piston => PowerLapse::Piston {
            hold_to: if m.turbo { 0.6 } else { 1.0 },
        },
    };
    RotorDrive {
        map: RotorMap::new(rotor, &medium, max_rpm * 0.9),
        power_w: m.peak_power_w,
        max_rpm,
        lapse,
        rpm: 0.0,
    }
}

pub fn propulsion(placed: &[Placed]) -> Option<Propulsion> {
    let mut engines = Vec::new();
    for p in placed {
        let dir = p.dir_to_craft(Vec3::Y).normalize_or(Vec3::NEG_Z);
        let e = match p.kind {
            PartKind::Jet => {
                let j = physics::jet(&p.params);
                Propulsor {
                    name: format!("jet {}", p.index),
                    voice: Some(voice(p)),
                    position: p.to_craft(Vec3::ZERO),
                    direction: dir,
                    max_thrust_n: j.thrust_n,
                    kind: PropulsorKind::Jet,
                    spool_secs: 4.0,
                    idle: 0.06,
                    ..Default::default()
                }
            }
            PartKind::Propeller => {
                let (t, v0) = physics::screw_thrust(
                    engine::model(p.kind, &p.params).peak_power_w,
                    p.params.get("diameter"),
                    physics::SEA_LEVEL_RHO,
                );
                Propulsor {
                    name: format!("propeller {}", p.index),
                    voice: Some(voice(p)),
                    position: p.to_craft(Vec3::new(
                        0.0,
                        physics::propeller_cowl_radius(&p.params) * 3.4,
                        0.0,
                    )),
                    direction: dir,
                    max_thrust_n: t,
                    kind: PropulsorKind::Propeller {
                        zero_thrust_speed: v0,
                    },
                    spool_secs: 1.2,
                    idle: 0.04,
                    rotor: Some(rotor_drive(p)),
                    ..Default::default()
                }
            }
            PartKind::Screw => {
                let (t, v0) = physics::screw_thrust(
                    engine::model(p.kind, &p.params).peak_power_w,
                    p.params.get("diameter"),
                    1025.0,
                );
                Propulsor {
                    name: format!("screw {}", p.index),
                    voice: Some(voice(p)),
                    position: p.to_craft(Vec3::ZERO),
                    direction: dir,
                    max_thrust_n: t,
                    kind: PropulsorKind::Screw {
                        zero_thrust_speed: v0,
                        steer_deg: if p.params.choice("drive") == 1 {
                            30.0
                        } else {
                            0.0
                        },
                    },
                    spool_secs: 1.5,
                    idle: 0.0,
                    rotor: Some(rotor_drive(p)),
                    ..Default::default()
                }
            }
            PartKind::RocketEngine => {
                let m = physics::rocket_engine(&p.params);
                let n = m.count as f32;
                Propulsor {
                    name: format!("rocket {}", p.index),
                    position: p.to_craft(Vec3::new(0.0, -m.length, 0.0)),
                    direction: dir,
                    max_thrust_n: m.thrust_sl_n * n,
                    kind: PropulsorKind::Rocket {
                        vacuum_thrust_n: m.thrust_vac_n * n,
                    },
                    spool_secs: 1.0,
                    idle: 0.0,
                    ..Default::default()
                }
            }
            _ => continue,
        };
        engines.push(e);
    }
    if engines.is_empty() {
        None
    } else {
        Some(Propulsion { engines })
    }
}

/// A shaped fuselage's drag areas (Cd × area, m²) along its own axes: x pushed sideways,
/// y along its length, z up and down. Along the length: skin friction on the wetted area
/// times a form factor from its fineness (Raymer 12.31, FF = 1 + 60/f³ + f/400) with a
/// turbulent flat-plate Cf of 0.0035, plus the base of a blunt end and open panels (an open
/// cockpit is a scoop). Across: the side and plan areas at a cylinder's 0.9.
pub fn fuselage_drag_area(l: &super::loft::Loft) -> Vec3 {
    let (metal, glass, open) = l.skin_areas();
    let wet = metal + glass + open;
    let proj = l.projected();
    let front = proj.y.max(1e-4);
    let d = (front * 4.0 / std::f32::consts::PI).sqrt();
    let f = (l.length() / d.max(1e-3)).max(1.0);
    let ff = 1.0 + 60.0 / (f * f * f) + f / 400.0;
    let (rb, rt) = l.end_radii();
    let base = std::f32::consts::PI * (rb * rb + rt * rt) * 0.5 * 0.13;
    let along = 0.0035 * ff * wet + base + 0.5 * open;
    Vec3::new(proj.x * 0.9, along, proj.z * 0.9)
}

/// Body drag from the parts' projected areas, by craft axis (x side, y top, z front), m².
pub fn aero_body(kind: CraftKind, placed: &[Placed]) -> AeroBody {
    let mut a = Vec3::ZERO;
    // Drag areas worked out from a body's own shape (shaped fuselages), craft axes.
    let mut shaped = Vec3::ZERO;
    for p in placed {
        if matches!(p.kind, PartKind::Wing | PartKind::Fin | PartKind::Rudder) {
            continue;
        }
        if p.kind == PartKind::Fuselage {
            let local = fuselage_drag_area(&p.params.loft());
            let r = engine_core::math::Mat3::from_quat(p.rotation);
            let ax = |v: Vec3| Vec3::new(v.x.abs(), v.y.abs(), v.z.abs());
            shaped += ax(r.x_axis) * local.x + ax(r.y_axis) * local.y + ax(r.z_axis) * local.z;
            continue;
        }
        let pr = p.form().projected();
        // Projected areas turned into the craft's axes.
        let r = engine_core::math::Mat3::from_quat(p.rotation);
        let ax = |v: Vec3| Vec3::new(v.x.abs(), v.y.abs(), v.z.abs());
        let cx = ax(r.x_axis);
        let cy = ax(r.y_axis);
        let cz = ax(r.z_axis);
        a += cx * pr.x + cy * pr.y + cz * pr.z;
    }
    let (cd_front, cd_side) = match kind {
        CraftKind::Car => {
            let style = placed
                .iter()
                .find(|p| p.kind == PartKind::CarBody)
                .map(|p| BodyShape::of(&p.params).style)
                .unwrap_or(0);
            ([0.31, 0.29, 0.42, 0.36, 0.62][style.min(4)], 0.9)
        }
        CraftKind::Airship => (0.06, 0.6),
        CraftKind::Boat => (0.5, 0.9),
        _ => (0.12, 0.8),
    };
    AeroBody {
        drag_area: Vec3::new(a.x * cd_side, a.y * cd_side, a.z * cd_front) + shaped,
        downforce_area: if kind == CraftKind::Car { 0.2 } else { 0.0 },
        downforce_center: Vec3::ZERO,
        angular_drag: match kind {
            CraftKind::Airship => 40.0,
            CraftKind::Boat => 4.0,
            _ => 0.8,
        },
    }
}

/// The lifting gas of every envelope.
pub fn lifting_gas(placed: &[Placed]) -> Option<LiftingGas> {
    let (mut v, mut moment, mut ratio) = (0.0, Vec3::ZERO, 0.0);
    for p in placed.iter().filter(|p| p.kind == PartKind::Envelope) {
        let vol = physics::envelope_volume(&p.params);
        v += vol;
        moment += p.to_craft(p.form().centroid()) * vol;
        ratio += physics::gas_density(p.params.choice("gas")) / physics::SEA_LEVEL_RHO * vol;
    }
    (v > 0.0).then(|| LiftingGas {
        volume_m3: v,
        density_ratio: ratio / v,
        center: moment / v,
        ballast_kg: 0.0,
        trim_kg: 0.0,
        trim_at: Vec3::ZERO,
        trim: true,
    })
}

fn vehicle_kind(kind: CraftKind) -> VehicleKind {
    match kind {
        CraftKind::Car => VehicleKind::Car,
        CraftKind::Boat => VehicleKind::Boat,
        CraftKind::Plane | CraftKind::Airship => VehicleKind::Aircraft,
        _ => VehicleKind::Spacecraft,
    }
}

/// Spawn `design` as a vehicle at `transform` with its drawn parts. Cars, boats, planes and
/// airships drive and fly through the vehicle module; rockets, missiles and spaceships fly
/// through the rocketry module ([`rocket::spawn`]): staged, each part's pieces hung on its
/// part entity so they fall away with their stage.
pub fn spawn(commands: &mut Commands, design: &CraftDesign, transform: Transform) -> Entity {
    let placed = super::resolve(design);
    if design.kind.vertical() {
        let rd = rocket_design(design, &placed);
        let spawned = rocket::spawn(commands, &rd, transform);
        commands
            .entity(spawned.body)
            .insert((Craft, design.clone()));
        let anchors: Vec<super::mesh::Anchor> = rd
            .parts
            .iter()
            .map(|spec| {
                spawned
                    .parts
                    .get(&spec.part)
                    .map(|&e| (e, spec.position, spec.rotation))
            })
            .collect();
        // rocket_design lists one spec per placed part, in the same order.
        debug_assert_eq!(anchors.len(), placed.len());
        let (body, design) = (spawned.body, design.clone());
        commands.queue(move |world: &mut World| {
            super::mesh::spawn_anchored(world, body, &design, &placed, &anchors)
        });
        return spawned.body;
    }
    let mp = mass_props(&placed);
    let (lo, hi) = super::resolve::bounds(&placed);
    let mut vehicle = Vehicle::new(
        &design.name,
        vehicle_kind(design.kind),
        mp.mass.max(1.0),
        (hi - lo).max(Vec3::splat(0.1)),
    );
    vehicle.inertia = mp.inertia();
    vehicle.center_of_mass = mp.com;
    let body = commands
        .spawn((
            transform,
            TransformInterpolation::default(),
            vehicle,
            RigidBody {
                ccd: true,
                can_sleep: false,
                angular_damping: 0.05,
                linear_damping: 0.0,
                ..RigidBody::dynamic().with_mass_properties(mp.mass.max(1.0), mp.com, mp.inertia())
            },
            collider(&placed),
            Velocity::default(),
            VehicleControls::default(),
            aero_body(design.kind, &placed),
            Craft,
            design.clone(),
        ))
        .id();
    if let Some(w) = wheels(design.kind, &placed, mp.mass, mp.com) {
        if design.kind == CraftKind::Car
            && let Some(d) = drivetrain(&placed, &w, mp.mass)
        {
            commands.entity(body).insert(d);
        }
        commands.entity(body).insert(w);
        if design.kind == CraftKind::Car {
            commands
                .entity(body)
                .insert(crate::crash::CarDamage::for_car(mp.mass, lo.z, hi.z));
        }
    }
    if !design.kind.vertical() {
        if let Some(a) = aircraft(design.kind, &placed) {
            commands.entity(body).insert(a);
        }
        if let Some(p) = propulsion(&placed) {
            commands.entity(body).insert(p);
        }
    }
    if let Some(g) = lifting_gas(&placed) {
        commands.entity(body).insert(g);
    }
    if let Some(a) = antigravity(&placed) {
        commands.entity(body).insert(a);
    }
    if let Some(map) = measured_map(design) {
        commands.entity(body).insert(map);
    }
    super::mesh::spawn_visuals(commands, body, design, &placed);
    body
}

/// The design's wind-tunnel map, if it was measured on the shape the design has now (boats
/// keep their hull model: the towing tank only reports).
pub fn measured_map(design: &CraftDesign) -> Option<crate::aeromap::AeroMap> {
    let map = design.aero.as_ref()?;
    (map.is_valid()
        && map.flight_grade()
        && design.kind != CraftKind::Boat
        && map.shape_hash == super::tunnel::shape_hash(design))
    .then(|| map.clone())
}

/// Hull of a boat design, for tools.
pub fn hull_shape(placed: &[Placed]) -> Option<HullShape> {
    placed
        .iter()
        .find(|p| p.kind == PartKind::Hull)
        .map(|p| HullShape::of(&p.params))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::presets;

    #[test]
    fn every_preset_compiles_to_its_components() {
        for (name, d) in presets::all() {
            let placed = crate::craft::resolve(&d);
            let mp = mass_props(&placed);
            assert!(mp.mass > 0.0, "{name}");
            match d.kind {
                CraftKind::Car => {
                    let w = wheels(d.kind, &placed, mp.mass, mp.com).expect(name);
                    assert!(w.wheels.len() >= 4, "{name}");
                    let dt = drivetrain(&placed, &w, mp.mass).expect(name);
                    assert!(!dt.axles.is_empty(), "{name}");
                }
                CraftKind::Plane => {
                    let a = aircraft(d.kind, &placed).expect(name);
                    assert!(a.wing_area() > 5.0, "{name}: {}", a.wing_area());
                    assert!(propulsion(&placed).is_some(), "{name}");
                    // A floatplane stands on its floats instead of wheels.
                    let floats = placed.iter().any(|p| p.kind == PartKind::Float);
                    assert!(
                        floats || wheels(d.kind, &placed, mp.mass, mp.com).is_some(),
                        "{name}"
                    );
                }
                // A boat without screws (a capsule afloat) only has to float.
                CraftKind::Boat if !placed.iter().any(|p| p.kind == PartKind::Screw) => {
                    assert!(
                        matches!(collider(&placed).shape, ColliderShape::Compound(_)),
                        "{name}"
                    );
                }
                CraftKind::Boat => {
                    let p = propulsion(&placed).expect(name);
                    assert!(
                        p.engines
                            .iter()
                            .any(|e| matches!(e.kind, PropulsorKind::Screw { .. }))
                    );
                    let a = aircraft(d.kind, &placed).expect(name);
                    assert!(a.surfaces.iter().any(|s| s.water), "{name}");
                }
                CraftKind::Airship if lifting_gas(&placed).is_none() => {
                    // Exotic lift instead of gas: it carries the craft.
                    let a = antigravity(&placed).expect(name);
                    assert!(a.lift_kg > mp.mass, "{name}: {} vs {}", a.lift_kg, mp.mass);
                }
                CraftKind::Airship => {
                    let g = lifting_gas(&placed).expect(name);
                    // Floats: the gas lifts at least the mass at sea level.
                    let lift = 1.225 * (1.0 - g.density_ratio) * g.volume_m3;
                    assert!(lift > mp.mass, "{name}: {lift} vs {}", mp.mass);
                }
                CraftKind::Rocket | CraftKind::Missile | CraftKind::Spaceship => {
                    let rd = rocket_design(&d, &placed);
                    assert!(rd.check().is_empty(), "{name}: {:?}", rd.check());
                    let st = crate::rocket::stage_stats(&rd, G0, 0.0);
                    let engines = placed
                        .iter()
                        .any(|p| matches!(p.kind, PartKind::RocketEngine | PartKind::Booster));
                    assert!(!engines || !st.is_empty(), "{name}");
                }
            }
        }
    }
}
