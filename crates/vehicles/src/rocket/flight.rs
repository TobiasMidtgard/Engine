//! A rocket in flight: one physics body per connected piece of a [`RocketDesign`], its
//! engines, tanks, steering, aerodynamics, parachutes and staging.
//!
//! Each step, for every piece:
//!
//! - **Engines** spool toward the throttle (never below their floor while lit; solid motors
//!   burn flat out), give thrust and Isp for the air pressure at the rocket, and burn the
//!   tanks of their propellant in their fuel section. An engine that runs dry flames out;
//!   relighting one with a limited number of ignitions uses one.
//! - **Steering** turns the wanted rotation into torque from reaction wheels first, then
//!   engine gimbals (each nozzle swivels within its range), steerable fins and last RCS
//!   (which burns monopropellant).
//! - **Air**: drag along the axis by Mach number (the transonic rise; lower with the engines
//!   lit, which fill the base), the normal force of every nose, shoulder and boat-tail
//!   (Barrowman), the crossflow drag of the sides and the lift of fins, each at its own part
//!   and with that part's own airspeed, so fins behind the centre of mass weathervane the
//!   rocket and spin is damped by the air.
//! - **Staging**: a press lights engines, opens parachutes and fires decouplers, fairings and
//!   clamps; every piece that loses its link to the root flies off as a new body with its
//!   parts, its own propellant and its motion at that moment, pushed apart by the
//!   decoupler.

use std::collections::BTreeMap;

use engine_core::math::{Mat3, Quat, Vec3};
use engine_core::prelude::*;
use engine_world::physics::{ApplyImpulse, BodyKind, Collider, ColliderShape, RigidBody, Velocity};
use engine_world::shift::{FollowsWorldShift, WorldShift};
use engine_world::{
    EngineKind, EngineState, Exhaust, ExhaustKind, Exhausts, SurfaceId, VehicleControls,
};

use super::RocketPart;
use super::design::{
    Assembly, G0, PartKind, Propellant, RocketDesign, StageEvent, burn_plan, drain, section_fuel,
};
use crate::chassis::{Vehicle, VehicleForces, VehicleKind};
use crate::ship::HeatShield;

/// One engine's state in flight.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineRun {
    /// A staging press has activated it.
    pub lit: bool,
    /// Burning (it may be spooling up or down).
    pub running: bool,
    /// Thrust fraction now, 0..1.
    pub level: f32,
    pub ignitions_used: u32,
    /// Thrust now, N.
    pub thrust_n: f32,
    /// Nozzle swivel now, as a share of its range along body X and Z (−1..1).
    pub gimbal: [f32; 2],
    /// It ran dry.
    pub flamed_out: bool,
    /// How many of a cluster's nozzles burn (0 = all of them): a booster flies back on three
    /// of its nine and lands on one. See [`EngineSpec::nozzles`] for which.
    pub nozzles: u32,
}

/// One parachute's state.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChuteRun {
    pub armed: bool,
    /// How far open, 0..1.
    pub open: f32,
    /// Let go: a drogue is cut away once a canopy [`CUT_AWAY_RATIO`] times its size opens
    /// (Apollo's drogues were released as the pilot chutes pulled the mains out).
    pub cut: bool,
}

/// How far out a canopy rides on its lines, in diameters of all its canopies' area.
const CHUTE_LINES: f32 = 1.0;

/// A parachute this many times smaller than one opening above it is cut away.
pub const CUT_AWAY_RATIO: f32 = 4.0;

/// How the rocket steers.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum Steer {
    /// Stick rates from `VehicleControls` (pitch about body X, yaw about body Z, `steer`
    /// rolls about the nose); with `sas` on, attitude is held when the stick is let go.
    #[default]
    Manual,
    /// Point the nose along `direction` (world, unit) with the craft's +Z leaning toward
    /// `up` (world): what autopilots and guidance use.
    Point { direction: Vec3, up: Vec3 },
    /// No steering torque at all (a spent stage tumbling, a dead probe).
    Free,
}

impl FollowsWorldShift for Steer {
    fn follow(&mut self, s: &WorldShift) {
        if let Steer::Point { direction, up } = self {
            *direction = (s.rotation * direction.as_dvec3()).as_vec3();
            *up = (s.rotation * up.as_dvec3()).as_vec3();
        }
    }
}

/// Gauges for the HUD, autopilots and tests, written every step.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RocketTelemetry {
    /// Staging presses made / in the sequence.
    pub stage: usize,
    pub stages: usize,
    pub mass_kg: f32,
    /// Thrust of every engine now, N.
    pub thrust_n: f32,
    /// Thrust over local weight.
    pub twr: f32,
    pub mach: f32,
    /// Dynamic pressure ½ρv², and the most seen so far, Pa.
    pub q_pa: f32,
    pub max_q_pa: f32,
    /// Angle between the nose and the airflow, degrees.
    pub alpha_deg: f32,
    /// Acceleration along the nose from thrust and air (what the crew feels), g.
    pub axial_g: f32,
    /// Ambient pressure, Pa.
    pub pressure_pa: f32,
    /// Propellant on board (all kinds), kg.
    pub propellant_kg: f32,
    /// Delta-v left in the stage burning now and in all stages, at the pressure here, m/s.
    pub stage_delta_v_mps: f32,
    pub total_delta_v_mps: f32,
    /// Seconds of burn left in this stage at full throttle.
    pub stage_burn_s: f32,
    /// Altitude over the dominant body's sea level, m.
    pub altitude_m: f64,
    /// Every parachute open.
    pub chutes_open: bool,
    /// The attitude thrusters' push along the nose, N ([`Rocket::translate`]).
    pub rcs_push_n: f32,
}

/// A flying rocket or a piece dropped from one, on its physics body. Spawn with
/// [`spawn`]; stage with [`Rocket::stage`] (the `rocket.stage` API, Space in games).
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Rocket {
    pub design: RocketDesign,
    /// Part slots (indices into `design.parts`) this body carries.
    pub parts: Vec<usize>,
    /// Links between parts, with fired decouplers cut (shared by every piece).
    pub assembly: Assembly,
    /// Propellant per part slot, kg (each piece only changes its own parts').
    pub fuel: Vec<f32>,
    pub engines: Vec<EngineRun>,
    pub chutes: Vec<ChuteRun>,
    /// Next staging press (index into `design.sequence()`).
    pub next_stage: usize,
    /// This piece holds the root part (the one that is flown and staged).
    pub controlled: bool,
    /// Still held by launch clamps.
    pub clamped: bool,
    /// Staging presses asked for and not made yet.
    pub stage_requests: u32,
    pub steer: Steer,
    /// Hold attitude when the stick is let go (manual steering).
    pub sas: bool,
    /// Fastest turn steering asks for, degrees per second.
    pub max_rate_deg_s: f32,
    /// Steer by throttling engines apart as well: each burning engine may run this share of
    /// its thrust above or below the rest (0 = never). Engines clustered level with the centre
    /// of mass cannot turn it by swivelling, as MSL's descent stage could not: its eight
    /// landing engines held its attitude by throttling against one another.
    pub throttle_steer: f32,
    /// Parts (by `PartSpec::part`) whose monopropellant tanks the attitude thrusters may not
    /// draw on: a lander's descent propellant, shut off behind its valves until it is armed
    /// (MSL's stayed sealed through launch and cruise; the cruise stage's own tanks fed the
    /// trajectory corrections). Its engines still burn it.
    pub rcs_sealed: Vec<u32>,
    /// When a staging press leaves the root's piece on its own, it takes its root part's own
    /// axes: a payload carried turned round under a fairing (MSL rode with its heat shield
    /// up, its cruise stage on the launcher) has its nose, and the line its engines push
    /// along, back where its own design has them.
    pub own_axes_on_release: bool,
    /// The attitude thrusters pushing along the nose, 0 to 1 of what they can (the quarter
    /// of their nozzles that face aft): small trims a main engine can't fly, as Apollo's
    /// crews made their last corrections home on the service module's thrusters.
    pub translate: f32,
    /// The attitude thrusters translating along the craft's own axes (X, Y = nose, Z), each
    /// -1 to 1 of what a quarter of their nozzles push: how a ship closes on a docking port,
    /// sideways and backwards as well as forwards, without turning. Adds to `translate`.
    pub translate_axes: Vec3,
    /// Folding landing legs asked down; `legs` is how far they have swung, 0 to 1 (they carry
    /// weight once locked at 1).
    pub legs_down: bool,
    pub legs: f32,
    /// Folding fins asked out, and how far out they are, 0 to 1.
    pub fins_out: bool,
    pub fins: f32,
    /// A winged piece's speedbrake, gear and drag chute, and what its wing does
    /// ([`super::glide`]).
    pub wing: super::glide::WingRun,
    pub telemetry: RocketTelemetry,
    /// Attitude SAS holds (world).
    #[serde(skip)]
    pub hold: Option<Quat>,
    /// Part entities by slot.
    #[serde(skip)]
    pub part_entities: Vec<Option<Entity>>,
    /// Seconds until the stage numbers are worked out again.
    #[serde(skip)]
    plan_timer: f32,
    /// The collider already has the folding legs' feet.
    #[serde(skip)]
    feet_out: bool,
}

impl FollowsWorldShift for Rocket {
    fn follow(&mut self, s: &WorldShift) {
        self.steer.follow(s);
        if let Some(h) = &mut self.hold {
            *h = (s.rotation.as_quat() * *h).normalize();
        }
    }
}

impl Rocket {
    /// Ask for the next staging press (made at the start of the next step).
    pub fn stage(&mut self) {
        self.stage_requests += 1;
    }

    /// The slots of parts this body carries, as a mask over all of the design's parts.
    pub fn mask(&self) -> Vec<bool> {
        let mut m = vec![false; self.design.parts.len()];
        for &i in &self.parts {
            m[i] = true;
        }
        m
    }

    /// Mass (kg), centre of mass and principal inertia (kg·m², body axes) of this piece now.
    pub fn mass_properties(&self) -> (f32, Vec3, Vec3) {
        piece_mass(&self.design, &self.parts, &self.fuel)
    }

    /// Burn only `n` nozzles of every engine cluster on this piece (0 = all).
    pub fn burn_nozzles(&mut self, n: u32) {
        for &i in &self.parts {
            if self.design.parts[i].engine.is_some() {
                self.engines[i].nozzles = n;
            }
        }
    }

    /// Full-throttle thrust of the engines running now with the nozzles they burn, at ambient
    /// pressure `pressure_pa`, N.
    pub fn running_thrust_full(&self, pressure_pa: f32) -> f32 {
        self.parts
            .iter()
            .filter(|&&i| self.engines[i].running)
            .filter_map(|&i| {
                let e = self.design.parts[i].engine.as_ref()?;
                Some(e.thrust_at(pressure_pa) * e.share(self.engines[i].nozzles))
            })
            .sum()
    }

    /// Where the feet of the legs that are down touch the ground, in the body's axes, m, with
    /// each pad's radius (folding legs count once they are locked, or with `planned` always).
    pub fn feet(&self, planned: bool) -> Vec<(Vec3, f32)> {
        leg_feet(&self.design, &self.parts, planned || self.legs >= 1.0)
    }

    /// Propellant of one kind this piece holds, kg.
    /// Monopropellant the attitude thrusters can draw on (not behind [`Rocket::rcs_sealed`]
    /// valves), kg.
    pub fn rcs_propellant_kg(&self) -> f32 {
        self.parts
            .iter()
            .filter(|&&i| {
                let p = &self.design.parts[i];
                !self.rcs_sealed.contains(&p.part)
                    && p.tank
                        .as_ref()
                        .is_some_and(|t| t.propellant == Propellant::Monoprop)
            })
            .map(|&i| self.fuel[i])
            .sum()
    }

    pub fn propellant_kg(&self, prop: Propellant) -> f32 {
        self.parts
            .iter()
            .filter(|&&i| {
                self.design.parts[i]
                    .tank
                    .as_ref()
                    .is_some_and(|t| t.propellant == prop)
            })
            .map(|&i| self.fuel[i])
            .sum()
    }
}

/// Mass, centre of mass and inertia of a set of parts (solid frustums about their own axes,
/// taken to the common centre by parallel axes; the diagonal in craft axes).
pub fn piece_mass(design: &RocketDesign, parts: &[usize], fuel: &[f32]) -> (f32, Vec3, Vec3) {
    let mut m = 0.0f32;
    let mut first = Vec3::ZERO;
    for &i in parts {
        let p = &design.parts[i];
        let mi = p.dry_mass_kg + fuel.get(i).copied().unwrap_or(0.0);
        m += mi;
        first += p.mass_center() * mi;
    }
    let m = m.max(1e-3);
    let com = first / m;
    let mut inertia = Vec3::ZERO;
    for &i in parts {
        let p = &design.parts[i];
        let mi = p.dry_mass_kg + fuel.get(i).copied().unwrap_or(0.0);
        let r = 0.5 * (p.radius_m + p.top_radius());
        let l = p.length_m;
        // About the part's own axes (its Y is its axis), then into craft axes.
        let own = Vec3::new(
            mi * (3.0 * r * r + l * l) / 12.0,
            0.5 * mi * r * r,
            mi * (3.0 * r * r + l * l) / 12.0,
        );
        let rot = Mat3::from_quat(p.rotation);
        let local = rot * Mat3::from_diagonal(own) * rot.transpose();
        let d = p.mass_center() - com;
        let parallel = Vec3::new(
            mi * (d.y * d.y + d.z * d.z),
            mi * (d.x * d.x + d.z * d.z),
            mi * (d.x * d.x + d.y * d.y),
        );
        inertia += Vec3::new(local.x_axis.x, local.y_axis.y, local.z_axis.z) + parallel;
    }
    (m, com, inertia.max(Vec3::splat(1.0)))
}

/// Where the feet of a set of parts' landing legs touch the ground (the middle of each pad's
/// underside), in the design's axes, with each pad's radius: fixed legs always, folding ones
/// when `down`.
pub fn leg_feet(design: &RocketDesign, parts: &[usize], down: bool) -> Vec<(Vec3, f32)> {
    parts
        .iter()
        .filter_map(|&i| {
            let p = &design.parts[i];
            let leg = p.legs.as_ref()?;
            (down || !leg.folds).then(|| (p.position + p.rotation * leg.foot_m, leg.pad_radius_m))
        })
        .collect()
}

/// Half the thickness of a landing leg's foot pad, m.
const FOOT_HALF_M: f32 = 0.12;

/// Collision shape of a set of parts: a frustum per part (cylinders where both ends match),
/// a centimetre short at each end so stacked parts never start in contact with each other,
/// and a pad under every landing leg that is down (`legs_down` for the folding ones).
pub fn piece_collider(design: &RocketDesign, parts: &[usize], legs_down: bool) -> Collider {
    let mut shapes = Vec::new();
    for (at, radius) in leg_feet(design, parts, legs_down) {
        shapes.push((
            at + Vec3::Y * FOOT_HALF_M,
            Quat::IDENTITY,
            ColliderShape::Cylinder {
                radius: radius.max(0.05),
                half_height: FOOT_HALF_M,
            },
        ));
    }
    for &i in parts {
        let p = &design.parts[i];
        if matches!(p.kind, PartKind::Fin | PartKind::Legs) || p.radius_m <= 0.0 {
            continue;
        }
        let half = (p.length_m * 0.5 - 0.01).max(0.02);
        let (rb, rt) = (p.radius_m, p.top_radius());
        let shape = if (rb - rt).abs() < 0.01 {
            ColliderShape::Cylinder {
                radius: rb,
                half_height: half,
            }
        } else {
            let mut pts = Vec::with_capacity(24);
            for k in 0..12 {
                let a = k as f32 / 12.0 * std::f32::consts::TAU;
                let (s, c) = a.sin_cos();
                pts.push(Vec3::new(c * rb, -half, s * rb));
                pts.push(Vec3::new(c * rt.max(0.02), half, s * rt.max(0.02)));
            }
            ColliderShape::ConvexHull { points: pts.into() }
        };
        shapes.push((p.position, p.rotation, shape));
    }
    if shapes.is_empty() {
        shapes.push((
            Vec3::ZERO,
            Quat::IDENTITY,
            ColliderShape::Sphere { radius: 0.5 },
        ));
    }
    Collider {
        shape: ColliderShape::Compound(shapes),
        surface: SurfaceId(11),
        layers: ROCKET_LAYERS,
        ..Default::default()
    }
}

/// Rocket pieces are in a group of their own that doesn't collide with itself: a stage
/// drops away from the one it was bolted to by its separation push alone, instead of the two
/// touching faces crashing into each other the moment they become separate bodies. They
/// still hit the ground, the pad and everything else.
pub const ROCKET_LAYERS: engine_world::physics::CollisionLayers =
    engine_world::physics::CollisionLayers {
        member: 1 << 20,
        collides_with: !(1 << 20),
    };

/// What [`spawn`] made.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnedRocket {
    /// The physics body (with [`Rocket`], `Vehicle`, `RigidBody`, `Collider`).
    pub body: Entity,
    /// Each part's entity (a child of the body carrying [`RocketPart`]) by its
    /// `PartSpec::part` index: parent drawn models under these.
    pub parts: BTreeMap<u32, Entity>,
}

/// Spawn a rocket standing as designed (craft axes: Y up) at `transform`. Engines are cold
/// until the first staging press; with launch clamps it is held until they let go.
pub fn spawn(
    commands: &mut Commands,
    design: &RocketDesign,
    transform: Transform,
) -> SpawnedRocket {
    let n = design.parts.len();
    let fuel: Vec<f32> = design.parts.iter().map(|p| p.loaded_kg()).collect();
    let assembly = Assembly::new(design);
    let root = design.root();
    let parts = assembly.pieces(root).into_iter().next().unwrap_or_default();
    let clamped = parts
        .iter()
        .any(|&i| design.parts[i].kind == PartKind::LaunchClamp);
    let mut rocket = Rocket {
        design: design.clone(),
        parts: parts.clone(),
        assembly,
        fuel,
        engines: vec![EngineRun::default(); n],
        chutes: vec![ChuteRun::default(); n],
        next_stage: 0,
        controlled: true,
        clamped,
        sas: true,
        max_rate_deg_s: 6.0,
        telemetry: RocketTelemetry {
            stages: design.sequence().len(),
            ..Default::default()
        },
        ..Default::default()
    };
    let (mass, com, inertia) = rocket.mass_properties();
    let body = commands
        .spawn((
            transform,
            TransformInterpolation::default(),
            Vehicle {
                name: design.name.clone(),
                kind: VehicleKind::Spacecraft,
                mass_kg: mass,
                inertia,
                center_of_mass: com,
            },
            rigid_body(clamped, mass, com, inertia),
            piece_collider(design, &parts, false),
            Velocity::default(),
            VehicleControls::default(),
            Exhausts(Vec::new()),
            EngineState {
                kind: EngineKind::Rocket,
                ..Default::default()
            },
        ))
        .id();
    if let Some(shield) = piece_heat_shield(design, &parts) {
        commands.entity(body).insert(shield);
    }
    let mut out = SpawnedRocket {
        body,
        parts: BTreeMap::new(),
    };
    rocket.part_entities = vec![None; n];
    for &i in &parts {
        let p = &design.parts[i];
        let e = commands
            .spawn((
                Transform {
                    translation: p.position.as_dvec3(),
                    rotation: p.rotation,
                    ..Default::default()
                },
                RocketPart {
                    index: p.part,
                    stage: p.stage,
                },
                ChildOf(body),
            ))
            .id();
        rocket.part_entities[i] = Some(e);
        out.parts.insert(p.part, e);
    }
    commands.entity(body).insert(rocket);
    out
}

fn rigid_body(held: bool, mass: f32, com: Vec3, inertia: Vec3) -> RigidBody {
    RigidBody {
        kind: if held {
            BodyKind::Kinematic
        } else {
            BodyKind::Dynamic
        },
        ccd: true,
        can_sleep: false,
        angular_damping: 0.0,
        linear_damping: 0.0,
        ..RigidBody::dynamic().with_mass_properties(mass, com, inertia)
    }
}

/// The heat shield of a piece (the one it flies on, else its largest), sized for the
/// shield's face.
fn piece_heat_shield(design: &RocketDesign, parts: &[usize]) -> Option<HeatShield> {
    let flies_on = shield_part(design, parts)
        .and_then(|i| design.parts[i].heat_shield.as_ref().map(|h| (i, h)));
    flies_on
        .or_else(|| {
            parts
                .iter()
                .filter_map(|&i| design.parts[i].heat_shield.as_ref().map(|h| (i, h)))
                .max_by(|a, b| {
                    design.parts[a.0]
                        .radius_m
                        .total_cmp(&design.parts[b.0].radius_m)
                })
        })
        .map(|(i, h)| {
            let r = super::shield::base_radius(&design.parts[i]);
            HeatShield {
                area_m2: std::f32::consts::PI * r * r,
                // The convective heating's radius: a truncated sphere heats as a smaller one.
                nose_radius_m: super::shield::effective_radius(h.nose_radius_m, r),
                heat_capacity_j_k: h.heat_capacity_j_k,
                emissivity: h.emissivity,
                max_temperature_k: h.max_temperature_k,
                ..Default::default()
            }
        })
}

/// A rocket's heat shield also takes the light of the glowing shock layer in front of it
/// ([`super::shield::radiative_flux`]), on top of the convective heating
/// `ship::heating_system` works out: at Apollo's 11 km/s it is near half the heat.
pub fn radiative_heating_system(mut q: Query<(&mut HeatShield, &VehicleForces), With<Rocket>>) {
    for (mut shield, forces) in &mut q {
        let f = forces.frame;
        if f.dt <= 0.0 {
            continue;
        }
        let v = f.airspeed_vector().length();
        let base = (shield.area_m2 / std::f32::consts::PI).sqrt();
        let flux = super::shield::radiative_flux(
            f.air.density.max(0.0),
            v,
            base * super::shield::RADIATING_RADIUS_OF_BASE,
        );
        if flux <= 0.0 {
            continue;
        }
        shield.heat_flux_w_m2 += flux;
        // Onto the half of the face that takes the heat, as the convective heating is.
        let heat_in = flux * shield.area_m2 * 0.5;
        let rise = heat_in * f.dt / shield.heat_capacity_j_k.max(1.0);
        shield.temperature_k += rise.min(2_000.0);
    }
}

/// Make the staging presses asked for: light engines, arm parachutes, fire decouplers,
/// fairings and clamps, and fly every piece cut loose as a body of its own.
#[allow(clippy::type_complexity)]
pub fn staging_system(
    mut commands: Commands,
    mut impulses: MessageWriter<ApplyImpulse>,
    mut q: Query<(
        Entity,
        &mut Rocket,
        &Transform,
        Option<&Velocity>,
        &VehicleForces,
        &mut RigidBody,
    )>,
) {
    for (entity, mut rocket, transform, vel, forces, mut body) in &mut q {
        if rocket.stage_requests == 0 {
            continue;
        }
        rocket.stage_requests -= 1;
        if !rocket.controlled {
            continue;
        }
        let seq = rocket.design.sequence();
        let Some(event) = seq.get(rocket.next_stage).cloned() else {
            continue;
        };
        rocket.next_stage += 1;
        rocket.telemetry.stage = rocket.next_stage;
        let mask = rocket.mask();
        let mut separations: Vec<(usize, f32)> = Vec::new();
        let slots: Vec<usize> = event
            .activate
            .iter()
            .filter_map(|i| rocket.design.slot(*i))
            .filter(|&i| mask[i])
            .collect();
        for slot in slots {
            let design = rocket.design.clone();
            let p = &design.parts[slot];
            if let Some(e) = &p.engine {
                let run = &mut rocket.engines[slot];
                if !run.lit && (e.ignitions == 0 || run.ignitions_used < e.ignitions) {
                    run.lit = true;
                    run.running = true;
                    run.ignitions_used += 1;
                }
            }
            if p.parachute.is_some() {
                rocket.chutes[slot].armed = true;
            }
            if p.decoupler.is_some() || matches!(p.kind, PartKind::Fairing | PartKind::LaunchClamp)
            {
                rocket.assembly.fire(&design, slot);
                let push = p.decoupler.as_ref().map_or(
                    if p.kind == PartKind::Fairing {
                        400.0
                    } else {
                        0.0
                    },
                    |d| d.impulse_ns,
                );
                separations.push((slot, push));
            }
        }
        if rocket.clamped
            && !rocket.parts.iter().any(|&i| {
                rocket.design.parts[i].kind == PartKind::LaunchClamp
                    && rocket.assembly.link[i].is_some()
            })
        {
            rocket.clamped = false;
        }
        split_pieces(
            &mut commands,
            &mut impulses,
            entity,
            &mut rocket,
            transform,
            vel,
            forces,
            &mut body,
            &separations,
            false,
        );
    }
}

/// After links were cut: fly every piece of `rocket` that is no longer joined to the one it
/// keeps as a body of its own (pushed apart by `separations`: part slot and impulse, N·s),
/// and give the kept piece its new mass, collider and origin. The kept piece holds the design's
/// root, else a crew cabin, else a probe core (a ship undocked from a station has the
/// station's root in its design). With `own_staging`, each new body stages only its own parts
/// ([`own_sequence`]). Returns the new bodies and their parts.
#[allow(clippy::too_many_arguments)]
pub(super) fn split_pieces(
    commands: &mut Commands,
    impulses: &mut MessageWriter<ApplyImpulse>,
    entity: Entity,
    rocket: &mut Rocket,
    transform: &Transform,
    vel: Option<&Velocity>,
    forces: &VehicleForces,
    body: &mut Mut<RigidBody>,
    separations: &[(usize, f32)],
    own_staging: bool,
) -> Vec<(Entity, Vec<usize>)> {
    let mask = rocket.mask();
    let mut spawned = Vec::new();

    // Which pieces this body now falls into.
    let root = rocket.design.root();
    let pieces: Vec<Vec<usize>> = rocket
        .assembly
        .pieces(root)
        .into_iter()
        .map(|g| g.into_iter().filter(|&i| mask[i]).collect::<Vec<_>>())
        .filter(|g: &Vec<usize>| !g.is_empty())
        .collect();
    if pieces.len() <= 1 {
        apply_mass(rocket, body);
        return spawned;
    }
    let has =
        |g: &Vec<usize>, kind: PartKind| g.iter().any(|&i| rocket.design.parts[i].kind == kind);
    let keep = pieces
        .iter()
        .position(|g| g.contains(&root))
        .or_else(|| pieces.iter().position(|g| has(g, PartKind::Command)))
        .or_else(|| pieces.iter().position(|g| has(g, PartKind::Probe)))
        .unwrap_or(0);
    let f = forces.frame;
    let v = vel.copied().unwrap_or_default();
    let (_, kept_com, _) = piece_mass(&rocket.design, &pieces[keep], &rocket.fuel);
    let mut kept_push = Vec3::ZERO;
    for (k, piece) in pieces.iter().enumerate() {
        if k == keep {
            continue;
        }
        let (m, com, inertia) = piece_mass(&rocket.design, piece, &rocket.fuel);
        let world_com = transform.translation + (transform.rotation * com).as_dvec3();
        let mut linear = f.point_velocity(world_com);
        // The decouplers that let this piece go push it away from the rest.
        let push: f32 = separations
            .iter()
            .filter(|(slot, _)| {
                piece.contains(slot)
                    || rocket.design.parts[*slot]
                        .parent
                        .and_then(|p| rocket.design.slot(p))
                        .is_some_and(|p| piece.contains(&p))
                    || piece
                        .iter()
                        .any(|&i| rocket.assembly_parent(i) == Some(*slot))
            })
            .map(|(_, j)| *j)
            .sum();
        // A fairing half opens sideways, nose first, clear of what it covered; everything
        // else leaves along the line between the two centres of mass.
        let off = com - kept_com;
        let side = Vec3::new(off.x, 0.0, off.z);
        let shell = side.length() > 0.05
            && piece
                .iter()
                .all(|&i| rocket.design.parts[i].kind == PartKind::Fairing);
        let away = transform.rotation
            * if shell {
                side.normalize()
            } else {
                off.normalize_or(Vec3::NEG_Y)
            };
        let mut spin = v.angular;
        if push > 0.0 {
            linear += away * (push / m);
            kept_push -= away * push;
            if shell {
                let nose = transform.rotation * Vec3::Y;
                spin += nose.cross(away) * FAIRING_SPIN;
            }
        }
        let fixed = piece
            .iter()
            .all(|&i| rocket.design.parts[i].kind == PartKind::LaunchClamp);
        // A piece with a control core and engines of its own goes on flying itself (a
        // booster coming home): it keeps steering, attitude thrusters and fins.
        let flies = piece.iter().any(|&i| {
            matches!(
                rocket.design.parts[i].kind,
                PartKind::Probe | PartKind::Command
            )
        }) && piece
            .iter()
            .any(|&i| rocket.design.parts[i].engine.is_some());
        let mut dropped = Rocket {
            parts: piece.clone(),
            controlled: flies,
            clamped: false,
            steer: Steer::Free,
            sas: false,
            stage_requests: 0,
            hold: None,
            translate: 0.0,
            translate_axes: Vec3::ZERO,
            part_entities: rocket.part_entities.clone(),
            ..rocket.clone()
        };
        dropped.telemetry = RocketTelemetry::default();
        // A ship leaving a station takes its own axes again: its parts were placed in the
        // station's, where its nose (and the line its engine pushes along) points any way.
        let mut turn = Quat::IDENTITY;
        let (mut com, mut inertia) = (com, inertia);
        if own_staging {
            own_sequence(&mut dropped);
            if let Some(&c) = piece
                .iter()
                .find(|&&i| dropped.design.parts[i].kind == PartKind::Command)
            {
                turn = dropped.design.parts[c].rotation.normalize();
                let back = turn.inverse();
                for &i in piece {
                    let p = &mut dropped.design.parts[i];
                    p.position = back * p.position;
                    p.rotation = (back * p.rotation).normalize();
                }
                (_, com, inertia) = piece_mass(&dropped.design, piece, &dropped.fuel);
            }
        }
        let name = format!(
            "{} ({})",
            rocket.design.name,
            piece_name(&rocket.design, piece)
        );
        let rotation = (transform.rotation * turn).normalize();
        // Its origin at its centre of mass (see [`REBASE_M`]).
        let shift = rebase_shift(com);
        rebase(&mut dropped.design, shift);
        let (com, piece_at) = (
            com - shift,
            Transform {
                translation: transform.translation + (rotation * shift).as_dvec3(),
                rotation,
                ..*transform
            },
        );
        let mut rb = rigid_body(false, m, com, inertia);
        if fixed {
            rb.kind = BodyKind::Static;
        }
        let new_body = commands
            .spawn((
                piece_at,
                TransformInterpolation::default(),
                Vehicle {
                    name,
                    kind: VehicleKind::Spacecraft,
                    mass_kg: m,
                    inertia,
                    center_of_mass: com,
                },
                rb,
                piece_collider(&dropped.design, piece, rocket.legs >= 1.0),
                Velocity {
                    linear,
                    angular: spin,
                },
                Exhausts(Vec::new()),
                EngineState {
                    kind: EngineKind::Rocket,
                    ..Default::default()
                },
            ))
            .id();
        if let Some(shield) = piece_heat_shield(&rocket.design, piece) {
            commands.entity(new_body).insert(shield);
        }
        for &i in piece {
            if let Some(e) = rocket.part_entities[i] {
                commands
                    .entity(e)
                    .insert((ChildOf(new_body), part_transform(&dropped.design, i)));
            }
        }
        commands.entity(new_body).insert(dropped);
        spawned.push((new_body, piece.clone()));
    }
    rocket.parts = pieces[keep].clone();
    let mut kept_com = kept_com;
    let mut kept_rotation = transform.rotation;
    let turn = rocket.design.parts[root].rotation.normalize();
    let reaxe = rocket.own_axes_on_release
        && pieces[keep].contains(&root)
        && turn.angle_between(Quat::IDENTITY) > 1e-4;
    if reaxe {
        let back = turn.inverse();
        for &i in &rocket.parts {
            let p = &mut rocket.design.parts[i];
            p.position = back * p.position;
            p.rotation = (back * p.rotation).normalize();
        }
        kept_com = back * kept_com;
        kept_rotation = (transform.rotation * turn).normalize();
        rocket.own_axes_on_release = false;
    }
    let shift = rebase_shift(kept_com);
    if shift != Vec3::ZERO || reaxe {
        rebase(&mut rocket.design, shift);
        // Through commands, with the new collider below: the schedule keeps the systems
        // writing Transform in the fixed step few.
        commands.entity(entity).insert(Transform {
            translation: transform.translation + (kept_rotation * shift).as_dvec3(),
            rotation: kept_rotation,
            ..*transform
        });
        for &i in &rocket.parts {
            if let Some(e) = rocket.part_entities[i] {
                commands.entity(e).insert(part_transform(&rocket.design, i));
            }
        }
    }
    commands.entity(entity).insert(piece_collider(
        &rocket.design,
        &rocket.parts,
        rocket.legs >= 1.0,
    ));
    apply_mass(rocket, body);
    if kept_push != Vec3::ZERO {
        impulses.write(ApplyImpulse {
            entity,
            impulse: kept_push,
            at: None,
            angular: Vec3::ZERO,
        });
    }
    if !rocket.clamped && body.kind == BodyKind::Kinematic {
        body.kind = BodyKind::Dynamic;
    }
    spawned
}

/// Give a rocket a staging sequence of its own parts alone, by their stage numbers, and start
/// it at the first press with something left to do (an engine not yet lit, a decoupler,
/// a parachute not yet armed): a ship that docked brings its parts' stage numbers into the
/// station's design and leaves with them.
pub fn own_sequence(rocket: &mut Rocket) {
    let mut by: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &i in &rocket.parts {
        let p = &rocket.design.parts[i];
        if p.activatable() {
            by.entry(p.stage).or_default().push(p.part);
        }
    }
    let seq: Vec<StageEvent> = by
        .into_iter()
        .map(|(n, activate)| StageEvent {
            name: format!("Stage {}", n + 1),
            activate,
        })
        .collect();
    let spent = |e: &StageEvent| {
        e.activate.iter().all(|part| {
            let Some(s) = rocket.design.slot(*part) else {
                return true;
            };
            let p = &rocket.design.parts[s];
            if p.engine.is_some() {
                rocket.engines[s].ignitions_used > 0
            } else if p.parachute.is_some() {
                rocket.chutes[s].armed
            } else {
                // A decoupler still here has not fired; anything else is spent.
                p.decoupler.is_none()
            }
        })
    };
    rocket.next_stage = seq.iter().position(|e| !spent(e)).unwrap_or(seq.len());
    rocket.telemetry.stage = rocket.next_stage;
    rocket.telemetry.stages = seq.len();
    rocket.design.stages = seq;
}

/// How fast a fairing half tips outward as it is pushed off, rad/s.
const FAIRING_SPIN: f32 = 0.12;

/// A piece whose centre of mass lies farther than this from its body's origin, after a
/// separation, gets its origin moved there, m. Each piece keeps the design's frame otherwise,
/// so the command module coming home from the Moon had its origin where the launcher's base
/// was, 108 m below it: the physics' check for bodies fallen out of the world looks at a
/// body's origin, and held the capsule asleep 66 m over the sea once that point went under it.
pub const REBASE_M: f32 = 1.0;

/// How far to move a piece's origin, in its own axes: to its centre of mass when that is
/// past [`REBASE_M`].
pub(super) fn rebase_shift(com: Vec3) -> Vec3 {
    if com.length() > REBASE_M {
        com
    } else {
        Vec3::ZERO
    }
}

/// Move every part of a design by `-shift`, so that its frame's origin is where `shift` was.
pub(super) fn rebase(design: &mut RocketDesign, shift: Vec3) {
    if shift == Vec3::ZERO {
        return;
    }
    for p in &mut design.parts {
        p.position -= shift;
    }
}

/// A part's place on its body.
pub(super) fn part_transform(design: &RocketDesign, slot: usize) -> Transform {
    let p = &design.parts[slot];
    Transform {
        translation: p.position.as_dvec3(),
        rotation: p.rotation,
        ..Default::default()
    }
}

/// Burn `kg` of the attitude thrusters' propellant (`mono` on board). A capsule's own
/// tanks (the part with the heat shield) are kept for its entry while there is any elsewhere,
/// as Apollo's command module kept its thrusters sealed until it left the service module:
/// the other tanks give first, alike, then the capsule's.
fn burn_monoprop(
    fuel: &mut [f32],
    parts: &[usize],
    design: &RocketDesign,
    sealed: &[u32],
    mono: f32,
    kg: f32,
) {
    if mono <= 0.0 {
        return;
    }
    let mut left = kg;
    for capsule in [false, true] {
        let tanks: Vec<usize> = parts
            .iter()
            .copied()
            .filter(|&i| {
                let p = &design.parts[i];
                p.heat_shield.is_some() == capsule
                    && !sealed.contains(&p.part)
                    && p.tank
                        .as_ref()
                        .is_some_and(|t| t.propellant == Propellant::Monoprop)
            })
            .collect();
        let have: f32 = tanks.iter().map(|&i| fuel[i]).sum();
        if have <= 0.0 || left <= 0.0 {
            continue;
        }
        let share = (left / have).min(1.0);
        for i in tanks {
            fuel[i] *= 1.0 - share;
        }
        left -= have * share;
    }
}

impl Rocket {
    /// What the attitude thrusters can push along the nose ([`Rocket::translate`] 1), N, and
    /// their specific impulse, s.
    pub fn rcs_push(&self) -> (f32, f32) {
        self.parts
            .iter()
            .filter_map(|&i| self.design.parts[i].rcs.as_ref())
            .fold((0.0f32, 0.0f32), |(f, isp), r| {
                (f + r.thrust_n * r.nozzles as f32 * 0.25, isp.max(r.isp_s))
            })
    }

    /// The part a part hangs from while its link holds.
    fn assembly_parent(&self, slot: usize) -> Option<usize> {
        self.assembly.link.get(slot).copied().flatten()
    }
}

/// A short name for a dropped piece from its biggest part.
fn piece_name(design: &RocketDesign, piece: &[usize]) -> String {
    let kind = piece
        .iter()
        .max_by(|a, b| {
            let m = |i: usize| design.parts[i].dry_mass_kg + design.parts[i].loaded_kg();
            m(**a).total_cmp(&m(**b))
        })
        .map(|&i| design.parts[i].kind);
    match kind {
        Some(PartKind::Booster) => "booster".into(),
        Some(PartKind::Fairing) => "fairing".into(),
        Some(PartKind::LaunchClamp) => "clamp".into(),
        _ => "spent stage".into(),
    }
}

/// Write a piece's mass properties to its body when they have moved.
pub(super) fn apply_mass(rocket: &Rocket, body: &mut Mut<RigidBody>) {
    let (m, com, inertia) = rocket.mass_properties();
    let old = body.mass_kg.unwrap_or(0.0);
    let old_com = body.center_of_mass.unwrap_or(Vec3::ZERO);
    if (m - old).abs() > old.max(1.0) * 0.002 || (com - old_com).length() > 0.02 {
        body.mass_kg = Some(m);
        body.center_of_mass = Some(com);
        body.inertia = Some(inertia);
    }
}

/// Seconds folding fins take to swing out.
pub const FIN_DEPLOY_S: f32 = 2.0;

/// Axial drag coefficient of a slender rocket with a pointed nose, by Mach number (the
/// transonic rise and supersonic fall of measured launch-vehicle curves, Saturn V and
/// sounding rockets), referenced to the largest cross-section.
pub fn axial_cd(mach: f32) -> f32 {
    const TABLE: [(f32, f32); 11] = [
        (0.0, 0.30),
        (0.6, 0.30),
        (0.8, 0.33),
        (0.95, 0.45),
        (1.05, 0.56),
        (1.2, 0.58),
        (1.5, 0.52),
        (2.0, 0.45),
        (3.0, 0.36),
        (5.0, 0.28),
        (10.0, 0.24),
    ];
    lerp_table(&TABLE, mach)
}

fn lerp_table(table: &[(f32, f32)], x: f32) -> f32 {
    if x <= table[0].0 {
        return table[0].1;
    }
    for w in table.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if x <= x1 {
            return y0 + (y1 - y0) * (x - x0) / (x1 - x0);
        }
    }
    table[table.len() - 1].1
}

/// Normal-force slope of a set of fins per unit planform area, per radian: Helmbold's
/// low-aspect-ratio lift slope below Mach 0.9, Ackeret's 4/√(M²−1) above 1.3, blended
/// between.
pub fn fin_lift_slope(aspect_ratio: f32, mach: f32) -> f32 {
    let ar = aspect_ratio.max(0.1);
    let sub = std::f32::consts::TAU * ar / (2.0 + (4.0 + ar * ar).sqrt());
    let sup = |m: f32| 4.0 / (m * m - 1.0).max(1e-3).sqrt();
    if mach <= 0.9 {
        sub
    } else if mach >= 1.3 {
        sup(mach).min(sub * 1.2)
    } else {
        let t = (mach - 0.9) / 0.4;
        sub + (sup(1.3).min(sub * 1.2) - sub) * t
    }
}

/// Engines, steering, air and parachutes for every rocket piece: forces into
/// `VehicleForces`, propellant out of the tanks, gauges into `Rocket::telemetry`.
pub fn rocket_forces_system(mut q: Query<(&mut Rocket, &mut VehicleForces, &VehicleControls)>) {
    q.iter_mut().for_each(|(mut rocket, mut forces, controls)| {
        let rocket = &mut *rocket;
        fly(rocket, &mut forces, controls);
    });
}

fn fly(rocket: &mut Rocket, forces: &mut VehicleForces, controls: &VehicleControls) {
    let f = forces.frame;
    let dt = f.dt;
    if dt <= 0.0 {
        return;
    }
    // A winged piece light enough for its wing flies on the wing's air, not its shape's.
    let wing_part = super::glide::wing_of(rocket);
    let wing_cap = match wing_part {
        Some(i) => super::glide::wing_air(rocket, i, &f, forces),
        None => {
            rocket.wing.flying = false;
            Vec3::ZERO
        }
    };
    let design = &rocket.design;
    let n = design.parts.len();
    let mask = rocket.mask();
    let sections = rocket.assembly.sections(design);
    let inv = f.rotation.inverse();
    let com_local = inv * (f.com - f.position).as_vec3();
    let air = f.air;
    let pressure = air.pressure_pa.max(0.0);
    let airspeed = f.airspeed_vector();
    let speed = airspeed.length();
    let mach = if air.speed_of_sound > 1.0 {
        speed / air.speed_of_sound
    } else {
        0.0
    };
    let q = 0.5 * air.density.max(0.0) * speed * speed;
    let axis = f.rotation * Vec3::Y;

    // --- Engines: throttle, spool, propellant ---
    let throttle = controls.throttle.clamp(0.0, 1.0);
    let mut flows: BTreeMap<(usize, Propellant), f32> = BTreeMap::new();
    let mut engines_on = false;
    for &i in &rocket.parts {
        let Some(e) = design.parts[i].engine.as_ref() else {
            continue;
        };
        let run = &mut rocket.engines[i];
        run.thrust_n = 0.0;
        if !run.lit {
            continue;
        }
        // A solid motor burns out once lit; a liquid engine that can't throttle (the J-2,
        // a service module's engine) still shuts down when the throttle is closed.
        let solid = e.propellant == Propellant::Solid;
        let has_fuel = section_fuel(
            design,
            &sections,
            &mask,
            &rocket.fuel,
            sections[i],
            e.propellant,
        ) > 0.0;
        if !has_fuel {
            if run.running {
                run.flamed_out = true;
            }
            run.running = false;
            run.level = 0.0;
            continue;
        }
        let wanted = if solid {
            1.0
        } else if throttle < 0.005 {
            0.0
        } else {
            throttle.max(e.throttle_min)
        };
        if !run.running && wanted > 0.0 && !solid {
            // Relight.
            if e.ignitions == 0 || run.ignitions_used < e.ignitions {
                run.running = true;
                run.ignitions_used += 1;
            }
        }
        if !run.running {
            run.level = 0.0;
            continue;
        }
        let rate = dt / e.spool_s.max(0.01);
        run.level += (wanted - run.level).clamp(-rate, rate);
        if wanted == 0.0 && run.level <= 0.0 {
            run.running = false;
            run.level = 0.0;
            continue;
        }
        if solid {
            run.level = run.level.max(0.0);
        }
        let share = e.share(run.nozzles);
        run.thrust_n = e.thrust_at(pressure) * run.level * share;
        *flows.entry((sections[i], e.propellant)).or_default() +=
            e.mass_flow() * run.level * share * dt;
        engines_on |= run.thrust_n > 0.0;
    }
    for ((s, prop), kg) in &flows {
        drain(design, &sections, &mask, &mut rocket.fuel, *s, *prop, *kg);
    }

    // --- Folding legs and fins swing out ---
    if rocket.legs_down && rocket.legs < 1.0 {
        let t = rocket
            .parts
            .iter()
            .filter_map(|&i| design.parts[i].legs.as_ref())
            .filter(|l| l.folds)
            .map(|l| l.deploy_s)
            .fold(0.5f32, f32::max);
        rocket.legs = (rocket.legs + dt / t).min(1.0);
    }
    let fin_step = dt / FIN_DEPLOY_S;
    rocket.fins = if rocket.fins_out {
        (rocket.fins + fin_step).min(1.0)
    } else {
        (rocket.fins - fin_step).max(0.0)
    };
    let fins = rocket.fins;
    // How much of a fin set meets the air.
    let fin_out = move |fin: &super::design::FinSpec| if fin.deploys { fins } else { 1.0 };

    // --- Steering: wanted torque, then wheels, gimbals, fins, RCS ---
    let omega_b = inv * f.angular;
    // The rocket's own inertia, in its own axes: the physics backend reports principal
    // moments in whatever order its solver sorts them (a slender stage's small roll moment
    // came back first, as if about X), which would turn the steering's torques about the
    // wrong axes weak or wild.
    let inertia = rocket.mass_properties().2.max(Vec3::splat(1.0));
    let max_rate = rocket.max_rate_deg_s.to_radians();
    let manual_input = Vec3::new(controls.pitch, controls.steer, controls.yaw);
    let target_rate: Option<Vec3> = match rocket.steer {
        Steer::Free => None,
        Steer::Manual => {
            if manual_input.length_squared() > 1e-4 {
                rocket.hold = None;
                Some(manual_input.clamp(Vec3::splat(-1.0), Vec3::splat(1.0)) * max_rate)
            } else if rocket.sas && rocket.controlled {
                let hold = *rocket.hold.get_or_insert(f.rotation);
                Some(rate_toward(
                    f.rotation,
                    hold,
                    max_rate,
                    inertia,
                    forces_authority(rocket, &f, com_local, q, mach),
                ))
            } else {
                None
            }
        }
        Steer::Point { direction, up } => {
            // The nose first, the roll about it on top: worked as one turn, a roll the craft
            // can hardly fly (a long stack, a lone nozzle) took the pointing down with it.
            let target = point_rotation(direction, up, f.rotation);
            let nose = f.rotation * Vec3::Y;
            let swing = (Quat::from_rotation_arc(nose, direction.normalize_or(nose)) * f.rotation)
                .normalize();
            // A wing's elevons and rudder turn it too: without them the rate profile planned
            // on the thrusters alone rolled the gliding orbiter at 1.4°/s, and its bank
            // trailed the asked one by 50 to 78° all down the outer glide slope.
            let authority = forces_authority(rocket, &f, com_local, q, mach);
            let point = rate_toward(
                f.rotation,
                swing,
                max_rate,
                inertia,
                authority + wing_cap.x.min(wing_cap.z),
            );
            let roll = rate_toward(swing, target, max_rate, inertia, authority + wing_cap.y);
            Some(point + Vec3::Y * roll.y)
        }
    };
    let mut want = match target_rate {
        Some(w) if rocket.controlled || matches!(rocket.steer, Steer::Point { .. }) => {
            (w - omega_b) * inertia / 0.25
        }
        _ => Vec3::ZERO,
    };
    let mut torque_b = Vec3::ZERO;
    let mut force_b = Vec3::ZERO;
    // Reaction wheels.
    let wheel: f32 = rocket
        .parts
        .iter()
        .filter_map(|&i| design.parts[i].wheel.as_ref())
        .map(|w| w.torque_nm)
        .sum();
    if wheel > 0.0 {
        let t = want.clamp(Vec3::splat(-wheel), Vec3::splat(wheel));
        torque_b += t;
        want -= t;
    }
    // A wing's elevons and rudder.
    if wing_cap != Vec3::ZERO && rocket.controlled {
        let t = want.clamp(-wing_cap, wing_cap);
        torque_b += t;
        want -= t;
    }
    // Gimbals: each burning nozzle swivels in proportion to the push it can give.
    let mut gimbal_cap = 0.0;
    for &i in &rocket.parts {
        let p = &design.parts[i];
        if let Some(e) = &p.engine
            && rocket.engines[i].thrust_n > 0.0
        {
            let r = (p.position - com_local).length();
            gimbal_cap += rocket.engines[i].thrust_n * e.gimbal_deg.to_radians().sin() * r;
        }
    }
    let wanted_g = want;
    let mut got_g = Vec3::ZERO;
    for &i in &rocket.parts {
        let p = &design.parts[i];
        let Some(e) = &p.engine else { continue };
        let run = &mut rocket.engines[i];
        if run.thrust_n <= 0.0 {
            continue;
        }
        let ax = (p.rotation * e.axis).normalize_or(Vec3::Y);
        let r = p.position - com_local;
        let side_max = run.thrust_n * e.gimbal_deg.to_radians().sin();
        let mut lateral = Vec3::ZERO;
        if gimbal_cap > 0.0 && side_max > 0.0 && r.length_squared() > 1e-4 {
            let share = side_max * r.length() / gimbal_cap;
            lateral = wanted_g.cross(r) / r.length_squared() * share;
            lateral -= ax * lateral.dot(ax);
            lateral = lateral.clamp_length_max(side_max);
        }
        let along = (run.thrust_n * run.thrust_n - lateral.length_squared())
            .max(0.0)
            .sqrt();
        let thrust = ax * along + lateral;
        force_b += thrust;
        got_g += r.cross(lateral);
        torque_b += r.cross(ax * along);
        let gx = if side_max > 0.0 {
            lateral.x / side_max
        } else {
            0.0
        };
        let gz = if side_max > 0.0 {
            lateral.z / side_max
        } else {
            0.0
        };
        run.gimbal = [gx.clamp(-1.0, 1.0), gz.clamp(-1.0, 1.0)];
    }
    torque_b += got_g;
    want -= got_g;
    // Roll from a cluster's nozzles swivelling apart (the RD-180's two chambers, a ring of
    // nine): pushes round the axis that sum to nothing sideways. A single nozzle on the
    // axis has no roll at all, and an Atlas V on its four solids drifted into a roll its
    // pointing could not get out from under (the turn came out a third of what it planned).
    if want.y.abs() > 1e-3 {
        let roll_nozzles = || {
            rocket.parts.iter().flat_map(|&i| {
                let p = &design.parts[i];
                let run = &rocket.engines[i];
                let lit = match p.engine.as_ref() {
                    Some(e) if run.thrust_n > 0.0 && e.gimbal_deg > 0.0 => {
                        let n = if run.nozzles == 0 {
                            e.nozzles.len()
                        } else {
                            (run.nozzles as usize).min(e.nozzles.len())
                        };
                        if n >= 2 { n } else { 0 }
                    }
                    _ => 0,
                };
                (0..lit).map(move |k| {
                    let e = p.engine.as_ref().unwrap();
                    let ax = (p.rotation * e.axis).normalize_or(Vec3::Y);
                    let at = p.position + p.rotation * e.nozzles[k];
                    let d = at - p.position;
                    let d = d - ax * d.dot(ax);
                    // Half of each nozzle's swing is kept for pointing.
                    let side = 0.5 * run.thrust_n / lit as f32 * e.gimbal_deg.to_radians().sin();
                    (at - com_local, ax, d, side)
                })
            })
        };
        let cap: f32 = roll_nozzles()
            .map(|(_, ax, d, side)| side * d.length() * ax.y.abs())
            .sum();
        if cap > 1e-3 {
            let k = (want.y / cap).clamp(-1.0, 1.0);
            let mut got = Vec3::ZERO;
            for (r, ax, d, side) in roll_nozzles() {
                if d.length_squared() < 1e-6 {
                    continue;
                }
                // Pushed along ax × d, a nozzle turns the craft about ax by |d| × push.
                let t = ax.cross(d).normalize();
                let push = t * side * k * ax.y.signum();
                force_b += push;
                got += r.cross(push);
            }
            torque_b += got;
            want -= got;
        }
    }
    // Throttling apart: each engine's push changed along its own axis, the changes summing
    // to nothing over a symmetric cluster (so the propellant flow is the same).
    if rocket.throttle_steer > 0.0 && want.length_squared() > 1e-6 {
        let burning = || {
            rocket.parts.iter().filter_map(|&i| {
                let p = &design.parts[i];
                let e = p.engine.as_ref()?;
                let thrust = rocket.engines[i].thrust_n;
                (thrust > 0.0).then(|| {
                    let ax = (p.rotation * e.axis).normalize_or(Vec3::Y);
                    ((p.position - com_local).cross(ax), ax, thrust)
                })
            })
        };
        let s: f32 = burning().map(|(c, _, _)| c.length_squared()).sum();
        if s > 1e-6 {
            let mut got = Vec3::ZERO;
            for (c, ax, thrust) in burning() {
                let room = thrust * rocket.throttle_steer;
                let d = (2.0 * want.dot(c) / s).clamp(-room, room);
                force_b += ax * d;
                got += c * d;
            }
            torque_b += got;
            want -= got;
        }
    }
    // RCS from any monopropellant on board.
    let rcs_cap: f32 = rocket
        .parts
        .iter()
        .filter_map(|&i| {
            let p = &design.parts[i];
            p.rcs.as_ref().map(|r| {
                let lever = (p.position - com_local).length().max(p.radius_m).max(0.5);
                r.thrust_n * r.nozzles as f32 * 0.25 * lever
            })
        })
        .sum();
    if rcs_cap > 0.0 && want.length_squared() > 1.0 && rocket.controlled {
        let mono = rocket.rcs_propellant_kg();
        if mono > 0.0 {
            // Jets fire only for a turn rate off by more than a deadband (the Shuttle's
            // autopilot held 0.2°/s in orbit). Without one they answered every step's
            // rounding: the orbiter's 1.6 t of RCS propellant went in 4 minutes of holding
            // still for its deorbit burn (the pointing loop chattering ±0.1°/s about its
            // pitch axis), and it fell into the air tail first.
            let band = inertia * (RCS_RATE_DEADBAND_DEG_S.to_radians() / 0.25);
            let fire = |w: f32, b: f32| if w.abs() > b { w } else { 0.0 };
            let want_rcs = Vec3::new(
                fire(want.x, band.x),
                fire(want.y, band.y),
                fire(want.z, band.z),
            );
            let t = want_rcs.clamp(Vec3::splat(-rcs_cap), Vec3::splat(rcs_cap));
            torque_b += t;
            want -= t;
            // Propellant for that torque: force = torque / lever, burned at the RCS Isp.
            let isp = rocket
                .parts
                .iter()
                .find_map(|&i| design.parts[i].rcs.as_ref().map(|r| r.isp_s))
                .unwrap_or(220.0);
            let lever = rcs_cap
                / rocket
                    .parts
                    .iter()
                    .filter_map(|&i| design.parts[i].rcs.as_ref())
                    .map(|r| r.thrust_n * r.nozzles as f32 * 0.25)
                    .sum::<f32>()
                    .max(1.0);
            let kg = (t.x.abs() + t.y.abs() + t.z.abs()) / lever / (isp * G0) * dt;
            burn_monoprop(
                &mut rocket.fuel,
                &rocket.parts,
                design,
                &rocket.rcs_sealed,
                mono,
                kg,
            );
        }
    }
    // Translation on the same thrusters: along the nose, and along any of the craft's axes.
    let along = Vec3::Y * rocket.translate.clamp(0.0, 1.0)
        + rocket
            .translate_axes
            .clamp(Vec3::splat(-1.0), Vec3::splat(1.0));
    if along != Vec3::ZERO && rocket.controlled {
        let (push_max, isp) = rocket.rcs_push();
        let mono = rocket.rcs_propellant_kg();
        if push_max > 0.0 && mono > 0.0 {
            let push = along.clamp(Vec3::splat(-1.0), Vec3::splat(1.0)) * push_max;
            force_b += push;
            rocket.telemetry.rcs_push_n = push.length();
            // Each axis on its own nozzles.
            let kg = (push.x.abs() + push.y.abs() + push.z.abs()) / (isp.max(1.0) * G0) * dt;
            burn_monoprop(
                &mut rocket.fuel,
                &rocket.parts,
                design,
                &rocket.rcs_sealed,
                mono,
                kg,
            );
        } else {
            rocket.telemetry.rcs_push_n = 0.0;
        }
    } else {
        rocket.telemetry.rcs_push_n = 0.0;
    }

    // --- Air ---
    let a_ref = rocket
        .parts
        .iter()
        .map(|&i| {
            let p = &design.parts[i];
            let r = p.radius_m.max(p.top_radius());
            std::f32::consts::PI * r * r
        })
        .fold(0.0f32, f32::max)
        .max(0.01);
    let mut alpha_deg = 0.0;
    if wing_part.is_none() && q > 0.01 && speed > 0.5 {
        let cos_a = (airspeed.dot(axis) / speed).clamp(-1.0, 1.0);
        alpha_deg = cos_a.acos().to_degrees();
        let nose_first = cos_a >= 0.0;
        // A capsule alone, heat shield first: the air's pressure over its face and cone,
        // panel by panel (`super::shield`), gives its drag, lift and trim.
        let shield = super::shield::of_piece(design, &rocket.parts).filter(|(i, _, _)| {
            let p = &design.parts[*i];
            (f.rotation * (p.rotation * Vec3::NEG_Y)).dot(airspeed) > 0.0
        });
        if let Some((i, _, panels)) = &shield {
            let p = &design.parts[*i];
            let to_part = (f.rotation * p.rotation).inverse();
            let dir = (to_part * airspeed / speed).normalize_or(Vec3::NEG_Y);
            let scale = blunt_cd(mach) / super::shield::axial_coefficient(panels, a_ref);
            let part_rot = f.rotation * p.rotation;
            for (at, df) in super::shield::panel_forces(panels, dir) {
                let world_at = f.to_world(p.position + p.rotation * at);
                forces.add_at(part_rot * df * (q * scale), world_at);
            }
        }
        // The shape that meets the air: a pointed nose, a capsule's cone, or a blunt face (a
        // heat shield or a flat base, which has a curve of its own: highest just past Mach 1
        // and nearly flat in hypersonic flight).
        let mut cd = match nose_first.then(|| front_of(design, &rocket.parts)) {
            Some(Front::Pointed) => axial_cd(mach),
            Some(Front::Cone) => axial_cd(mach) * 1.35,
            Some(Front::Blunt) | None => blunt_cd(mach),
        };
        if engines_on && nose_first {
            // The plume fills the base: no base drag.
            cd -= 0.08;
        }
        if shield.is_none() {
            let axial = -axis * (q * a_ref * cd.max(0.05) * cos_a * cos_a.abs());
            forces.add_force(axial);
        }
        // Normal forces part by part, at each part with its own airspeed (so spin damps).
        for &i in &rocket.parts {
            if shield
                .as_ref()
                .is_some_and(|(s, above, _)| *s == i || *above == Some(i))
            {
                continue;
            }
            let p = &design.parts[i];
            let at = f.to_world(p.position);
            let v = f.point_velocity(at) - air.wind;
            let vs = v.length();
            if vs < 0.5 {
                continue;
            }
            let a_p = f.rotation * (p.rotation * Vec3::Y);
            let along = v.dot(a_p);
            let cross = v - a_p * along;
            let cl = cross.length();
            if cl < 1e-3 {
                continue;
            }
            let push_dir = -cross / cl;
            let sin_a = cl / vs;
            let cos_a = along.abs() / vs;
            let qp = 0.5 * air.density * vs * vs;
            // Barrowman: a section widening toward the back lifts (CNα = 2ΔA/A_ref), at
            // its centroid of pressure.
            let (front, back) = if along >= 0.0 {
                (p.top_radius(), p.radius_m)
            } else {
                (p.radius_m, p.top_radius())
            };
            let pi = std::f32::consts::PI;
            let cn_alpha = 2.0 * pi * (back * back - front * front) / a_ref;
            let mut f_n = qp * a_ref * cn_alpha * sin_a * cos_a;
            // Crossflow drag of the sides.
            let side_area = p.length_m * (p.radius_m + p.top_radius());
            f_n += qp * 1.2 * side_area * sin_a * sin_a;
            // Fins.
            if let Some(fin) = &p.fins {
                let pair = (fin.count as f32 * 0.5).max(1.0);
                let area = fin.area_m2 * pair * fin_out(fin);
                let ar = 2.0 * fin.span_m * fin.span_m / fin.area_m2.max(1e-3);
                let slope = fin_lift_slope(ar, mach);
                let stall = 0.3;
                let cn = if sin_a.asin() < stall {
                    slope * sin_a
                } else {
                    (slope * stall.sin()).max(1.28 * sin_a)
                };
                f_n += qp * area * cn;
            }
            let force = push_dir * f_n;
            // Where it acts: a cone's lift sits 2/3 of the way back; the rest at the centre.
            let offset = if cn_alpha.abs() > 1e-4 && front < back * 0.5 {
                a_p * (p.length_m * (1.0 / 6.0)) * if along >= 0.0 { -1.0 } else { 1.0 }
            } else {
                Vec3::ZERO
            };
            forces.add_at(force, at + offset.as_dvec3());
        }
        // Steerable fins.
        let steer_area: Vec<(usize, f32)> = rocket
            .parts
            .iter()
            .filter_map(|&i| {
                let p = &design.parts[i];
                p.fins.as_ref().filter(|f| f.steerable).map(|fin| {
                    let ar = 2.0 * fin.span_m * fin.span_m / fin.area_m2.max(1e-3);
                    (
                        i,
                        q * fin.area_m2
                            * fin_out(fin)
                            * (fin.count as f32 * 0.5).max(1.0)
                            * fin_lift_slope(ar, mach)
                            * fin.max_deflection_deg.to_radians(),
                    )
                })
            })
            .collect();
        if rocket.controlled && !steer_area.is_empty() && want.length_squared() > 1.0 {
            let wanted_f = want;
            let mut got = Vec3::ZERO;
            let cap: f32 = steer_area
                .iter()
                .map(|&(i, f_max)| f_max * (design.parts[i].position - com_local).length())
                .sum();
            for (i, f_max) in steer_area {
                let r = design.parts[i].position - com_local;
                if r.length_squared() < 1e-4 || cap <= 0.0 {
                    continue;
                }
                let share = f_max * r.length() / cap;
                let mut lat = wanted_f.cross(r) / r.length_squared() * share;
                lat -= Vec3::Y * lat.y;
                let lat = lat.clamp_length_max(f_max);
                force_b += lat;
                got += r.cross(lat);
            }
            torque_b += got;
        }
    }

    // --- Parachutes ---
    let mut all_open = true;
    let mut any_chute = false;
    let biggest_open = rocket
        .parts
        .iter()
        .filter(|&&i| rocket.chutes[i].open > 0.0)
        .filter_map(|&i| design.parts[i].parachute.as_ref())
        .map(|c| c.area_m2)
        .fold(0.0f32, f32::max);
    for &i in &rocket.parts {
        let Some(c) = design.parts[i].parachute.as_ref() else {
            continue;
        };
        any_chute = true;
        let run = &mut rocket.chutes[i];
        if run.open > 0.0 && c.area_m2 * CUT_AWAY_RATIO < biggest_open {
            *run = ChuteRun {
                cut: true,
                ..ChuteRun::default()
            };
        }
        if run.cut {
            continue;
        }
        if run.armed
            && run.open == 0.0
            && (air.altitude_m as f32) < c.deploy_altitude_m
            && q < c.max_q_pa
            && air.density > 0.0
        {
            run.open = 0.01;
        }
        if run.open > 0.0 {
            // Reefed for a moment, then fully open over a few seconds.
            run.open = (run.open + dt / c.open_s.max(0.1)).min(1.0);
            if speed > 0.5 {
                let area = c.area_m2 * run.open * run.open;
                let pull = q * c.cd * area;
                let drag = -airspeed / speed * pull;
                let at = f.to_world(
                    design.parts[i].position + Vec3::Y * (design.parts[i].length_m + 2.0),
                );
                forces.add_at(drag, at);
                // The canopy rides its lines' length out, so the capsule swinging under it
                // drags it sideways through the air: a damping torque of pull × lines² /
                // speed against the swing (a pendulum in air). Without it the pull at a
                // point fixed on the capsule undamped let it swing over and tumble under its
                // mains. Kept to what one step can take.
                let lines = CHUTE_LINES * (4.0 * c.area_m2 / std::f32::consts::PI).sqrt();
                let swing = omega_b - Vec3::Y * omega_b.y;
                let most = 0.5 * inertia.x.min(inertia.z) / dt.max(1e-4);
                let damping = (pull * lines * lines / speed).min(most);
                torque_b -= swing * damping;
            }
        }
        all_open &= run.open >= 1.0;
    }

    // --- Into the world ---
    let force_w = f.rotation * force_b;
    let torque_w = f.rotation * torque_b;
    forces.add_force(force_w);
    forces.add_torque(torque_w);

    // --- Gauges ---
    let (mass, _, _) = rocket.mass_properties();
    let thrust: f32 = rocket
        .parts
        .iter()
        .map(|&i| rocket.engines[i].thrust_n)
        .sum();
    let wing_alpha = rocket.wing.alpha_deg;
    let t = &mut rocket.telemetry;
    t.mass_kg = mass;
    t.thrust_n = thrust;
    t.twr = thrust / (mass * f.gravity.length().max(1e-3));
    t.mach = mach;
    t.q_pa = q;
    t.max_q_pa = t.max_q_pa.max(q);
    t.alpha_deg = if wing_part.is_some() {
        wing_alpha
    } else {
        alpha_deg
    };
    t.pressure_pa = pressure;
    t.altitude_m = air.altitude_m;
    t.axial_g = forces.force.dot(axis) / mass / G0;
    t.chutes_open = any_chute && all_open;
    t.propellant_kg = rocket.parts.iter().map(|&i| rocket.fuel[i]).sum();
    rocket.plan_timer -= dt;
    if rocket.plan_timer <= 0.0 && rocket.controlled {
        rocket.plan_timer = 0.5;
        let lit: Vec<bool> = (0..n)
            .map(|i| rocket.engines[i].lit && rocket.engines[i].running)
            .collect();
        let mut fuel = rocket.fuel.clone();
        for (i, fl) in fuel.iter_mut().enumerate() {
            if !mask[i] {
                *fl = 0.0;
            }
        }
        let plan = burn_plan(
            design,
            rocket.assembly.clone(),
            fuel,
            lit,
            rocket.next_stage,
            true,
            f.gravity.length().max(1e-3),
            pressure,
        );
        let t = &mut rocket.telemetry;
        t.stage_delta_v_mps = plan.first().map_or(0.0, |s| s.delta_v_mps);
        t.stage_burn_s = plan.first().map_or(0.0, |s| s.burn_time_s);
        t.total_delta_v_mps = plan.iter().map(|s| s.delta_v_mps).sum();
    }
}

/// How much torque steering can count on now (for its turn-rate profile), N·m per axis.
fn forces_authority(
    rocket: &Rocket,
    f: &crate::chassis::VehicleFrame,
    com_local: Vec3,
    q: f32,
    _mach: f32,
) -> f32 {
    let d = &rocket.design;
    let mut cap = 0.0;
    for &i in &rocket.parts {
        let p = &d.parts[i];
        let r = (p.position - com_local).length();
        if let Some(w) = &p.wheel {
            cap += w.torque_nm;
        }
        if let Some(e) = &p.engine {
            let thrust = rocket.engines[i].thrust_n;
            cap += thrust * e.gimbal_deg.to_radians().sin() * r;
            if rocket.throttle_steer > 0.0 {
                let ax = (p.rotation * e.axis).normalize_or(Vec3::Y);
                cap += thrust * rocket.throttle_steer * (p.position - com_local).cross(ax).length();
            }
        }
        if let Some(rcs) = &p.rcs {
            cap += rcs.thrust_n * rcs.nozzles as f32 * 0.25 * r.max(p.radius_m).max(0.5);
        }
        if let Some(fin) = p.fins.as_ref().filter(|f| f.steerable) {
            let out = if fin.deploys { rocket.fins } else { 1.0 };
            cap += q * fin.area_m2 * out * fin.max_deflection_deg.to_radians() * 3.0 * r;
        }
    }
    let _ = f;
    cap
}

/// The craft rotation that points its nose (+Y) along `direction` with +Z leaning toward
/// `up` (any `up` along the nose falls back to the current roll).
pub fn point_rotation(direction: Vec3, up: Vec3, current: Quat) -> Quat {
    let y = direction.normalize_or(current * Vec3::Y);
    let mut z = up - y * up.dot(y);
    if z.length_squared() < 1e-6 {
        let cz = current * Vec3::Z;
        z = cz - y * cz.dot(y);
    }
    let z = z.normalize_or(Vec3::Z);
    let x = y.cross(z);
    Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize()
}

/// Turn-rate error the attitude jets let pass, °/s.
const RCS_RATE_DEADBAND_DEG_S: f32 = 0.2;

/// Body-axis turn rate that brings `current` to `target`: as fast as the torque on hand can
/// stop it again (a bang-bang profile), at most `max_rate`.
fn rate_toward(current: Quat, target: Quat, max_rate: f32, inertia: Vec3, authority: f32) -> Vec3 {
    let mut err = target * current.inverse();
    if err.w < 0.0 {
        err = -err;
    }
    let (axis, angle) = err.to_axis_angle();
    if angle < 1e-5 {
        return Vec3::ZERO;
    }
    let axis_b = current.inverse() * axis;
    let i_axis = (axis_b.abs() * inertia).element_sum().max(1.0);
    let accel = (authority / i_axis).max(1e-4) * 0.6;
    let rate = (2.0 * accel * angle).sqrt().min(max_rate).min(angle * 4.0);
    axis_b * rate
}

/// What the rocket's front meets the air with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Front {
    /// A nose cone or fairing.
    Pointed,
    /// A capsule's blunted cone.
    Cone,
    /// A flat top.
    Blunt,
}

/// The part with a heat shield, when it is the piece's bottom: nothing reaches past its face
/// along the way it faces (a capsule on its own, not one still on its service module). A
/// capsule carrying its own shield under a separate heat-shield part flies on the lowest of
/// them. Measured along the shield's own axis, so it holds in any piece's axes (a ship docked
/// to a station is drawn in the station's).
pub fn shield_part(design: &RocketDesign, parts: &[usize]) -> Option<usize> {
    let first = parts
        .iter()
        .copied()
        .find(|&i| design.parts[i].heat_shield.is_some())?;
    let down = design.parts[first].rotation * Vec3::NEG_Y;
    // How far each part reaches along `down`.
    let reach = |j: usize| {
        let q = &design.parts[j];
        let c = (q.rotation * Vec3::Y).dot(down).abs();
        let r = q.radius_m.max(q.top_radius());
        q.position.dot(down) + 0.5 * q.length_m * c + r * (1.0 - c * c).max(0.0).sqrt()
    };
    let i = parts
        .iter()
        .copied()
        .filter(|&i| design.parts[i].heat_shield.is_some())
        .max_by(|&a, &b| reach(a).total_cmp(&reach(b)))?;
    let face = reach(i) + 0.01;
    parts
        .iter()
        .all(|&j| j == i || reach(j) < face)
        .then_some(i)
}

fn front_of(design: &RocketDesign, parts: &[usize]) -> Front {
    let top = parts.iter().max_by(|a, b| {
        let y = |i: usize| design.parts[i].position.y + design.parts[i].length_m * 0.5;
        y(**a).total_cmp(&y(**b))
    });
    match top.map(|&i| &design.parts[i]) {
        Some(p)
            if matches!(
                p.kind,
                PartKind::NoseCone | PartKind::Fairing | PartKind::Seeker
            ) =>
        {
            Front::Pointed
        }
        Some(p) if p.top_radius() < p.radius_m * 0.6 => Front::Cone,
        _ => Front::Blunt,
    }
}

/// Axial drag coefficient of a blunt face meeting the air (a capsule heat shield first, a
/// flat base, a stage falling tail first), by Mach number, referenced to the largest
/// cross-section. Capsules' wind-tunnel and flight values: about 0.8 subsonic, a peak near
/// 1.45 at Mach 1.5 to 2, and 1.3 hypersonic (Apollo, Orion and Soyuz descent modules;
/// modified Newtonian theory gives 1.5 to 1.7 for a sphere-cap face, which the expansion
/// around the shoulder lowers). Hypersonic, it gives a ballistic coefficient of about
/// 350 kg/m² for Apollo's command module, as flown.
pub fn blunt_cd(mach: f32) -> f32 {
    const TABLE: [(f32, f32); 9] = [
        (0.0, 0.80),
        (0.6, 0.85),
        (0.9, 1.00),
        (1.2, 1.25),
        (1.5, 1.40),
        (2.0, 1.45),
        (3.0, 1.40),
        (5.0, 1.33),
        (10.0, 1.30),
    ];
    lerp_table(&TABLE, mach)
}

/// Air thinner than this (kg/m³, about 85 km up on Earth) counts as vacuum for the look of
/// the exhaust.
const VACUUM_KG_M3: f32 = 1.0e-5;

/// Mass properties to the physics body and nozzles to the effects.
#[allow(clippy::type_complexity)]
pub fn rocket_mass_system(
    mut q: Query<(
        &mut Rocket,
        &mut RigidBody,
        &mut Vehicle,
        &mut Exhausts,
        &mut EngineState,
        &mut Collider,
        Option<&VehicleForces>,
    )>,
) {
    for (mut rocket, mut body, mut vehicle, mut exhausts, mut engine, mut collider, forces) in
        &mut q
    {
        // Folding legs carry weight from the moment they lock.
        if rocket.legs >= 1.0 && !rocket.feet_out {
            rocket.feet_out = true;
            *collider = piece_collider(&rocket.design, &rocket.parts, true);
        }
        let rocket = &*rocket;
        let (m, com, inertia) = rocket.mass_properties();
        let old = body.mass_kg.unwrap_or(0.0);
        let old_com = body.center_of_mass.unwrap_or(Vec3::ZERO);
        if (m - old).abs() > old.max(1.0) * 0.002 || (com - old_com).length() > 0.02 {
            body.mass_kg = Some(m);
            body.center_of_mass = Some(com);
            body.inertia = Some(inertia);
            vehicle.mass_kg = m;
            vehicle.center_of_mass = com;
            vehicle.inertia = inertia;
        }
        if !rocket.clamped && body.kind == BodyKind::Kinematic {
            body.kind = BodyKind::Dynamic;
        }
        // Every nozzle of every engine on this piece, in part order.
        let d = &rocket.design;
        let nozzles: usize = rocket
            .parts
            .iter()
            .filter_map(|&i| d.parts[i].engine.as_ref())
            .map(|e| e.nozzle_count() as usize)
            .sum();
        if exhausts.0.len() != nozzles {
            exhausts.0.clear();
            for &i in &rocket.parts {
                let p = &d.parts[i];
                if let Some(e) = &p.engine {
                    let ax = (p.rotation * e.axis).normalize_or(Vec3::Y);
                    if e.nozzles.is_empty() {
                        let exit = p.position - ax * (p.length_m * 0.5);
                        exhausts.0.push(Exhaust::new(
                            ExhaustKind::Rocket,
                            exit,
                            -ax,
                            e.nozzle_radius_m,
                        ));
                    }
                    for at in &e.nozzles {
                        exhausts.0.push(Exhaust::new(
                            ExhaustKind::Rocket,
                            p.position + p.rotation * *at,
                            -ax,
                            e.nozzle_radius_m,
                        ));
                    }
                }
            }
        }
        // In vacuum the plume balloons into a faint bell and leaves no smoke behind: no
        // billowing cloud hanging over the Moon or trailing a spacecraft through space.
        let kind = if forces.is_some_and(|f| f.frame.air.density < VACUUM_KG_M3) {
            ExhaustKind::Thruster
        } else {
            ExhaustKind::Rocket
        };
        for x in exhausts.0.iter_mut() {
            if x.kind != kind {
                x.kind = kind;
            }
        }
        let mut k = 0;
        let (mut thrust, mut max_thrust, mut running) = (0.0, 0.0, false);
        for &i in &rocket.parts {
            let p = &d.parts[i];
            let Some(e) = &p.engine else { continue };
            let run = &rocket.engines[i];
            // Swivelled nozzles blow off-axis.
            let ax = (p.rotation * e.axis).normalize_or(Vec3::Y);
            let g = e.gimbal_deg.to_radians().sin();
            let side = Vec3::new(run.gimbal[0] * g, 0.0, run.gimbal[1] * g);
            let count = e.nozzle_count();
            let burning = if run.nozzles == 0 {
                count
            } else {
                run.nozzles.min(count)
            };
            for j in 0..count {
                if let Some(x) = exhausts.0.get_mut(k) {
                    x.direction = -(ax + side).normalize_or(ax);
                    x.level = if j < burning { run.level } else { 0.0 };
                }
                k += 1;
            }
            thrust += run.thrust_n;
            max_thrust += e.thrust_vac_n;
            running |= run.running;
        }
        engine.running = running;
        engine.thrust_n = thrust;
        engine.load = if max_thrust > 0.0 {
            thrust / max_thrust
        } else {
            0.0
        };
        engine.throttle = engine.load;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transonic_drag_peaks_past_mach_one() {
        assert!(axial_cd(1.15) > axial_cd(0.5) * 1.7);
        assert!(axial_cd(6.0) < axial_cd(1.15) * 0.5);
    }

    #[test]
    fn point_rotation_puts_the_nose_on_the_direction() {
        let d = Vec3::new(1.0, 1.0, 0.0).normalize();
        let q = point_rotation(d, Vec3::Y, Quat::IDENTITY);
        assert!((q * Vec3::Y - d).length() < 1e-5);
    }

    #[test]
    fn a_solid_cylinder_has_the_textbook_inertia() {
        let d = RocketDesign {
            parts: vec![super::super::PartSpec {
                radius_m: 1.0,
                length_m: 10.0,
                dry_mass_kg: 1_200.0,
                ..Default::default()
            }],
            ..Default::default()
        };
        let (m, com, i) = piece_mass(&d, &[0], &[0.0]);
        assert_eq!(m, 1_200.0);
        assert_eq!(com, Vec3::ZERO);
        assert!((i.y - 600.0).abs() < 1e-2);
        assert!((i.x - 1_200.0 * (3.0 + 100.0) / 12.0).abs() < 1e-1);
    }
}
