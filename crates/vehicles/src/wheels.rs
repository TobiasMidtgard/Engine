//! Wheels: raycast suspension, steering with Ackermann geometry, brakes with ABS,
//! anti-roll bars and slip-based tires. Cars drive them through a [`Drivetrain`]; aircraft
//! use the same wheels as landing gear.
//!
//! Each physics step, every wheel casts a ray from its suspension mount down the body's
//! up axis. The spring and damper turn the compression into the tire's load; the tire turns
//! slip into forces (see [`crate::tire`]). The wheel's spin is integrated in substeps,
//! implicitly against the tire's stiffness, so the stiff tire never makes it oscillate.

use engine_core::math::{DVec3, Quat, Vec3, smoothstep};
use engine_core::prelude::*;
use engine_world::physics::{PhysicsQueries, QueryFilter};
use engine_world::{
    Gravity, Ground, SurfaceId, SurfaceLayers, SurfaceMaterials, VehicleControls, WeatherState,
};

use crate::carsim::{
    self, Alignment, BrakeSpec, BrakeState, TireLoad, TireState, camber_grip, camber_slip,
    damper_force, lean_right, spring_force,
};
use crate::chassis::{VehicleForces, VehicleSettings, VehicleTelemetry};
use crate::drivetrain::Drivetrain;
use crate::tire::{TireModel, sinkage_resistance};

/// The most wheels one vehicle can have.
pub const MAX_WHEELS: usize = 16;
/// Below this speed slip is measured against this speed instead (m/s), so it stays finite.
const V_LOW: f32 = 2.0;

/// Which control turns a wheel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SteerInput {
    /// Fixed straight ahead.
    #[default]
    None,
    /// `VehicleControls::steer` (cars).
    Steer,
    /// `VehicleControls::yaw` (an aircraft's nose wheel follows the rudder pedals).
    Yaw,
}

/// Spring and damper of one wheel.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Suspension {
    /// Travel from full droop to full compression, meters.
    pub travel_m: f32,
    /// Spring rate, N/m. Static sag ≈ corner weight / stiffness; aim for 30–50 % of travel.
    pub stiffness: f32,
    /// Damping while compressing, N·s/m.
    pub bump_damping: f32,
    /// Damping while extending, N·s/m (usually higher than bump).
    pub rebound_damping: f32,
    /// Spring force already pushing at full droop, N.
    pub preload_n: f32,
    /// Progressive rate: the spring is this much stiffer (fraction) at full compression.
    pub progression: f32,
    /// Damper knee, m/s: above it the damper is digressive (0 = linear throughout).
    pub damper_knee: f32,
    /// Damping above the knee as a fraction of the rate below it.
    pub damper_high: f32,
}

impl Default for Suspension {
    fn default() -> Self {
        Self {
            travel_m: 0.25,
            stiffness: 45_000.0,
            bump_damping: 3_200.0,
            rebound_damping: 4_500.0,
            preload_n: 0.0,
            progression: 0.0,
            damper_knee: 0.0,
            damper_high: 0.45,
        }
    }
}

impl Suspension {
    /// A spring that sags `sag` (0..1 of travel) under `corner_mass_kg`, damped to `zeta`
    /// of critical (0.3 comfortable, 0.5 sporty).
    pub fn tuned(travel_m: f32, corner_mass_kg: f32, sag: f32, zeta: f32) -> Self {
        let k = corner_mass_kg * 9.81 / (travel_m * sag).max(1e-3);
        let c = 2.0 * zeta * (k * corner_mass_kg).sqrt();
        Self {
            travel_m,
            stiffness: k,
            bump_damping: c * 0.8,
            rebound_damping: c * 1.2,
            ..Default::default()
        }
    }
}

/// Live state of one wheel (written every step).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WheelState {
    pub grounded: bool,
    /// Spring length from the mount to the wheel center, meters.
    pub spring_length: f32,
    /// 0 at full droop .. `travel_m` at full compression.
    pub compression: f32,
    /// m/s, + compressing.
    pub compression_speed: f32,
    /// How far the tire is squashed past full compression, m.
    pub squash: f32,
    /// Where the tire touches the ground, world.
    pub contact_point: DVec3,
    pub contact_normal: Vec3,
    #[serde(skip)]
    pub contact_entity: Option<Entity>,
    pub surface: Option<SurfaceId>,
    /// Vertical load on the tire, N.
    pub load_n: f32,
    /// Spin, rad/s (+ rolling forward).
    pub spin: f32,
    /// Accumulated spin angle for drawing, rad.
    pub angle: f32,
    /// Current steering angle, rad (+ = right).
    pub steer: f32,
    pub slip_ratio: f32,
    /// rad, + = contact patch sliding to the wheel's right.
    pub slip_angle: f32,
    /// Tire forces, N.
    pub longitudinal_force: f32,
    pub lateral_force: f32,
    /// Fraction of available grip used (> 1 sliding).
    pub grip_used: f32,
    /// Sliding hard enough to leave marks and squeal.
    pub skidding: bool,
    /// Speed of the contact patch over the ground, m/s.
    pub ground_speed: f32,
    /// Meters rolled since the last ground contact event.
    pub since_track_m: f32,
    /// Force this wheel pushed into whatever it stands on, N (world).
    pub reaction: Vec3,
    /// Cached tire curve peaks (slip ratio, slip angle).
    #[serde(skip)]
    pub peaks: Option<(f32, f32)>,
    /// Tire temperatures, pressure and tread.
    pub tire: TireState,
    /// Brake disc and fluid temperatures and pads.
    pub brake: BrakeState,
    /// Damper oil temperature, °C, and the damping it has lost to heat (0..1).
    pub damper_c: f32,
    pub damper_fade: f32,
    /// How far the tire's top leans toward the wheel's right, rad (camber, caster, roll).
    pub lean: f32,
    /// Toe and camber a crash has bent into the suspension, degrees.
    pub bent_toe_deg: f32,
    pub bent_camber_deg: f32,
}

/// One wheel. Positions are in the vehicle body's local space (meters, −Z forward).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wheel {
    pub name: String,
    /// Top of the suspension (where the ray starts), body local.
    pub mount: Vec3,
    pub radius: f32,
    pub width: f32,
    /// Spin inertia of wheel, tire and brake disc, kg·m² (a car wheel ≈ 1–1.5).
    pub inertia: f32,
    pub suspension: Suspension,
    pub tire: TireModel,
    pub steer: SteerInput,
    /// Steering lock at full input, degrees (negative steers opposite: rear-wheel steer).
    pub max_steer_deg: f32,
    /// Brake torque at full pedal, N·m.
    pub brake_nm: f32,
    /// Handbrake torque, N·m (usually rear wheels only).
    pub handbrake_nm: f32,
    /// Raise where tire forces act above the contact patch, meters (0 = realistic; a little
    /// makes arcade cars roll less).
    pub tire_force_height: f32,
    /// Camber, toe, caster and camber gain.
    pub alignment: Alignment,
    /// Pads, disc and fluid.
    pub brake: BrakeSpec,
    #[serde(skip)]
    pub state: WheelState,
}

impl Default for Wheel {
    fn default() -> Self {
        Self {
            name: "wheel".into(),
            mount: Vec3::ZERO,
            radius: 0.33,
            width: 0.24,
            inertia: 1.2,
            suspension: Suspension::default(),
            tire: TireModel::default(),
            steer: SteerInput::None,
            max_steer_deg: 0.0,
            brake_nm: 1_800.0,
            handbrake_nm: 0.0,
            tire_force_height: 0.0,
            alignment: Alignment::default(),
            brake: BrakeSpec::default(),
            state: WheelState::default(),
        }
    }
}

/// Couples the left and right suspension of an axle so the body rolls less in corners.
/// Stiffer at the front = more understeer; at the rear = more oversteer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AntiRollBar {
    pub left: usize,
    pub right: usize,
    /// N/m of compression difference.
    pub stiffness: f32,
}

/// Driver aids.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Assists {
    /// Anti-lock brakes: back off a wheel's brake when it starts to lock.
    pub abs: bool,
    /// Traction control: cut throttle while driven wheels spin.
    pub traction_control: bool,
    /// Never steer more than the front tires can use at this speed (0 off .. 1 strong).
    pub steering_limit: f32,
    /// Stability control: take power away while the car slides sideways past this body
    /// slip angle, degrees, and brake the outside front wheel from half of it while the tail
    /// swings out (0 = off; rally and drift cars turn it off).
    pub stability_deg: f32,
}

impl Default for Assists {
    fn default() -> Self {
        Self {
            abs: true,
            traction_control: true,
            steering_limit: 0.6,
            stability_deg: 5.0,
        }
    }
}

/// All wheels of a vehicle.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wheels {
    pub wheels: Vec<Wheel>,
    pub anti_roll: Vec<AntiRollBar>,
    /// How fast the steering turns, rad/s at the wheels.
    pub steer_rate: f32,
    /// Fraction of steering lock left at 40 m/s (speed-sensitive steering).
    pub steer_at_speed: f32,
    /// 0 parallel steering .. 1 full Ackermann (inside wheel turns more).
    pub ackermann: f32,
    pub assists: Assists,
}

impl Default for Wheels {
    fn default() -> Self {
        Self {
            wheels: Vec::new(),
            anti_roll: Vec::new(),
            steer_rate: 2.5,
            steer_at_speed: 0.35,
            ackermann: 0.8,
            assists: Assists::default(),
        }
    }
}

impl Wheels {
    /// Wheels touching the ground.
    pub fn grounded(&self) -> usize {
        self.wheels.iter().filter(|w| w.state.grounded).count()
    }

    /// Steering lock of the steered wheels at `forward_speed` (m/s), radians: full lock
    /// shrinks with speed (`steer_at_speed`), so a steering input of 1 turns the wheels this
    /// far.
    pub fn steer_lock(&self, forward_speed: f32) -> f32 {
        let speed_factor =
            1.0 - (1.0 - self.steer_at_speed) * (forward_speed.abs() / 40.0).min(1.0);
        let max = self
            .wheels
            .iter()
            .filter(|w| w.steer == SteerInput::Steer)
            .map(|w| w.max_steer_deg)
            .reduce(f32::max)
            .unwrap_or(30.0);
        max.to_radians() * speed_factor
    }

    /// Front-to-back distance between the steered and the fixed wheels, meters.
    pub fn wheelbase(&self) -> f32 {
        let zs = self.wheels.iter().map(|w| w.mount.z);
        let (min, max) = zs.fold((f32::MAX, f32::MIN), |(a, b), z| (a.min(z), b.max(z)));
        (max - min).max(0.5)
    }
}

/// Spin every wheel of vehicle `e` as if rolling at `forward_speed` (m/s) and put its
/// drivetrain in the matching gear: for a vehicle spawned or placed already moving, whose
/// wheels would otherwise start still and skid until the tires spin them up.
pub fn set_rolling(world: &mut World, e: Entity, forward_speed: f32) {
    let Some(mut wheels) = world.get_mut::<Wheels>(e) else {
        return;
    };
    let mut spin = [0.0f32; MAX_WHEELS];
    for (i, w) in wheels.wheels.iter_mut().enumerate() {
        w.state.spin = forward_speed / w.radius.max(0.05);
        if let Some(s) = spin.get_mut(i) {
            *s = w.state.spin;
        }
        w.state.slip_ratio = 0.0;
    }
    let n = wheels.wheels.len().min(MAX_WHEELS);
    if let Some(mut d) = world.get_mut::<Drivetrain>(e) {
        let driven = d.driven_speed(&spin[..n]);
        d.match_speed(driven);
    }
}

/// What a ray down from a wheel mount (or along an exhaust) found.
pub(crate) struct GroundHit {
    pub distance: f32,
    pub point: DVec3,
    normal: Vec3,
    surface: SurfaceId,
    entity: Option<Entity>,
}

pub(crate) fn cast_down(
    queries: &PhysicsQueries,
    ground: Option<&Ground>,
    origin: DVec3,
    down: Vec3,
    max: f32,
    filter: &QueryFilter,
) -> Option<GroundHit> {
    let mut best = queries
        .raycast(origin, down, max, filter)
        .map(|h| GroundHit {
            distance: h.distance,
            point: h.point,
            normal: h.normal,
            surface: h.surface,
            entity: Some(h.entity),
        });
    if let Some(ground) = ground
        && let Some(s) = ground.sample(origin)
    {
        let n = s.normal.normalize_or_zero();
        let denom = n.dot(down);
        if denom < -0.1 {
            let plane_point = DVec3::new(origin.x, s.height, origin.z);
            let t = (n.as_dvec3().dot(plane_point - origin) / denom as f64) as f32;
            // Colliders win ties: the ground query is the fallback for terrain without them.
            if (0.0..=max).contains(&t) && best.as_ref().is_none_or(|b| t < b.distance - 0.05) {
                best = Some(GroundHit {
                    distance: t,
                    point: origin + (down * t).as_dvec3(),
                    normal: n,
                    surface: s.surface,
                    entity: None,
                });
            }
        }
    }
    best
}

/// Steering angle for one wheel with Ackermann geometry. `center` is the angle of an
/// imaginary wheel on the centerline (rad, + right), `x` the wheel's lateral offset.
fn ackermann_angle(center: f32, x: f32, wheelbase: f32, amount: f32) -> f32 {
    if center.abs() < 1e-4 {
        return center;
    }
    let radius = wheelbase / center.tan(); // + = turning right, center to the right
    let exact = (wheelbase / (radius - x)).atan();
    let exact = if exact.signum() != center.signum() {
        center
    } else {
        exact
    };
    center + (exact - center) * amount
}

/// Simulate every vehicle's wheels for one physics step.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn wheels_system(
    settings: Res<VehicleSettings>,
    queries: Res<PhysicsQueries>,
    ground: Res<Ground>,
    gravity: Res<Gravity>,
    materials: Res<SurfaceMaterials>,
    surface_layers: Res<SurfaceLayers>,
    weather: Option<Res<WeatherState>>,
    mut q: Query<(
        Entity,
        &mut Wheels,
        Option<&mut Drivetrain>,
        &VehicleControls,
        &mut VehicleForces,
        &mut VehicleTelemetry,
    )>,
) {
    let use_ground = settings.use_ground_query && gravity.bodies.is_empty();
    let substeps = settings.wheel_substeps.clamp(1, 32);
    let air_c = weather.as_deref().map_or(15.0, |w| w.temperature_c);
    // One vehicle a piece on the leaf pool (`par_chunks_mut`): a compute-pool scope's waiting
    // thread ran whole other systems (4.3 ms worst at the fortress for a few vehicles, VM).
    let mut items: Vec<_> = q.iter_mut().map(Some).collect();
    engine_core::tasks::par_chunks_mut(&mut items, 1, |_, one| {
        let Some((entity, mut wheels, mut drivetrain, controls, mut forces, mut tel)) =
            one.first_mut().and_then(Option::take)
        else {
            return;
        };
        let wheels = &mut *wheels;
        let n = wheels.wheels.len().min(MAX_WHEELS);
        let frame = forces.frame;
        let dt = frame.dt;
        if n == 0 || dt <= 0.0 {
            return;
        }
        let up = frame.up();
        let down = -up;
        let filter = QueryFilter::excluding(entity);
        let forward_speed = frame.linear.dot(frame.forward());
        let wheelbase = wheels.wheelbase();

        // ---- steering (keep in step with `Wheels::steer_lock`)
        let speed_factor =
            1.0 - (1.0 - wheels.steer_at_speed) * (forward_speed.abs() / 40.0).min(1.0);
        let mut center_target = [0.0f32; MAX_WHEELS];
        for (i, w) in wheels.wheels.iter().take(n).enumerate() {
            let input = match w.steer {
                SteerInput::None => 0.0,
                SteerInput::Steer => controls.steer,
                SteerInput::Yaw => controls.yaw,
            }
            .clamp(-1.0, 1.0);
            let mut lock = w.max_steer_deg.to_radians() * speed_factor;
            // Don't steer past the slip angle the tire can use (steering limit assist).
            if wheels.assists.steering_limit > 0.0 && forward_speed.abs() > 8.0 {
                let (_, a_peak) = w.state.peaks.unwrap_or_else(|| w.tire.peaks());
                let yaw_lock =
                    (wheelbase * 1.5 / forward_speed.abs().max(1.0)).atan() + a_peak * 1.2;
                let limited = lock.abs().min(yaw_lock.max(a_peak));
                lock = lock.signum()
                    * (lock.abs() + (limited - lock.abs()) * wheels.assists.steering_limit);
            }
            center_target[i] = input * lock;
        }
        let max_step = wheels.steer_rate * dt;
        let ackermann = wheels.ackermann;
        for (i, w) in wheels.wheels.iter_mut().take(n).enumerate() {
            if w.steer == SteerInput::None {
                w.state.steer = 0.0;
                continue;
            }
            let target = ackermann_angle(center_target[i], w.mount.x, wheelbase, ackermann);
            let delta = (target - w.state.steer).clamp(-max_step, max_step);
            w.state.steer += delta;
        }

        // ---- suspension
        let mut spring = [0.0f32; MAX_WHEELS];
        let mut hits: [Option<GroundHit>; MAX_WHEELS] = Default::default();
        for (i, w) in wheels.wheels.iter_mut().take(n).enumerate() {
            let mount = frame.to_world(w.mount);
            let s = &w.suspension;
            let max = s.travel_m + w.radius;
            let hit = cast_down(
                &queries,
                use_ground.then_some(&*ground),
                mount,
                down,
                max,
                &filter,
            );
            let st = &mut w.state;
            if st.peaks.is_none() {
                st.peaks = Some(w.tire.peaks());
            }
            if !st.tire.ready {
                st.tire.start(&w.tire, air_c);
                st.damper_c = air_c;
            }
            if !st.brake.ready {
                st.brake.start(&w.brake, air_c);
            }
            match &hit {
                Some(h) => {
                    let spring_length = (h.distance - w.radius).clamp(0.0, s.travel_m);
                    let compression = s.travel_m - spring_length;
                    let speed = if st.grounded {
                        (compression - st.compression) / dt
                    } else {
                        0.0
                    };
                    let damping = if speed > 0.0 {
                        s.bump_damping
                    } else {
                        s.rebound_damping
                    };
                    let damper =
                        damper_force(damping, s.damper_knee, s.damper_high, speed, st.damper_fade);
                    // The damper's oil heats with the work it soaks up, and fades when hot.
                    st.damper_fade = carsim::damper_step(
                        &mut st.damper_c,
                        (damper * speed).abs(),
                        forward_speed,
                        air_c,
                        dt,
                    );
                    // Past full compression the tire itself squashes, hard, and soaks up
                    // the blow (its carcass and the bump stop's damping) rather than
                    // throwing the car back up.
                    let bottomed = (w.radius - h.distance).max(0.0);
                    let squash_speed = if st.grounded {
                        (bottomed - st.squash) / dt
                    } else {
                        0.0
                    };
                    let squash = if bottomed > 0.0 || st.squash > 0.0 {
                        bottomed * s.stiffness * 20.0 + squash_speed * s.bump_damping * 6.0
                    } else {
                        0.0
                    };
                    spring[i] = (spring_force(
                        s.stiffness,
                        s.preload_n,
                        s.progression,
                        s.travel_m,
                        compression,
                    ) + damper
                        + squash)
                        .max(0.0);
                    st.squash = bottomed;
                    st.grounded = true;
                    st.spring_length = spring_length;
                    st.compression = compression;
                    st.compression_speed = speed;
                    st.contact_point = h.point;
                    st.contact_normal = h.normal;
                    st.contact_entity = h.entity;
                    st.surface = Some(h.surface);
                }
                None => {
                    st.grounded = false;
                    st.spring_length = s.travel_m;
                    st.compression = 0.0;
                    st.squash = 0.0;
                    st.compression_speed = 0.0;
                    st.contact_entity = None;
                    st.surface = None;
                    st.load_n = 0.0;
                }
            }
            hits[i] = hit;
        }
        for bar in &wheels.anti_roll {
            let (l, r) = (bar.left, bar.right);
            if l >= n || r >= n {
                continue;
            }
            let (wl, wr) = (&wheels.wheels[l].state, &wheels.wheels[r].state);
            if !(wl.grounded && wr.grounded) {
                continue;
            }
            let f = bar.stiffness * (wl.compression - wr.compression);
            spring[l] = (spring[l] + f).max(0.0);
            spring[r] = (spring[r] - f).max(0.0);
        }

        // ---- pedals and gears
        let (mut throttle, mut brake) = (
            controls.throttle.clamp(0.0, 1.0),
            controls.brake.clamp(0.0, 1.0),
        );
        let mut omega = [0.0f32; MAX_WHEELS];
        for (i, w) in wheels.wheels.iter().take(n).enumerate() {
            omega[i] = w.state.spin;
        }
        if let Some(d) = drivetrain.as_deref_mut() {
            // Shift on road speed, not on a wheel spinning in the mud: a spinning wheel
            // would upshift, bog down and downshift again.
            let mut radius = [0.0f32; MAX_WHEELS];
            for (i, w) in wheels.wheels.iter().take(n).enumerate() {
                radius[i] = w.radius;
            }
            let r = d.driven_speed(&radius[..n]).max(0.05);
            let road = forward_speed / r;
            let spin = d.driven_speed(&omega[..n]);
            let driven = if spin.abs() > road.abs() * 1.15 + 2.0 {
                road * 1.15 + 2.0 * road.signum()
            } else {
                spin
            };
            (throttle, brake) = d.select_gear(throttle, brake, forward_speed, driven, dt);
        }
        // ---- stability control: no power while the tail is out
        if wheels.assists.stability_deg > 0.0 && forward_speed > 5.0 {
            let v_local = frame.rotation.inverse() * frame.linear;
            let beta = v_local.x.atan2(-v_local.z).abs().to_degrees();
            let over = (beta - wheels.assists.stability_deg) / 6.0;
            if over > 0.0 {
                throttle *= (1.0 - over).clamp(0.0, 1.0);
            }
        }
        let handbrake = if controls.handbrake { 1.0 } else { 0.0 };
        let total_load: f32 = spring[..n].iter().sum::<f32>().max(1.0);

        // ---- contact kinematics
        struct Patch {
            fwd: Vec3,
            right: Vec3,
            vx: f32,
            vy: f32,
            load: f32,
            grip: f32,
            rolling: f32,
            mu: f32,
            /// Camber thrust as a slip angle, rad.
            shift: f32,
        }
        let mut patches: [Option<Patch>; MAX_WHEELS] = Default::default();
        for (i, w) in wheels.wheels.iter_mut().take(n).enumerate() {
            let Some(h) = &hits[i] else { continue };
            let nrm = h.normal;
            // Toe (and any bend from a crash) turns each wheel a little off its steer.
            let side = if w.mount.x >= 0.0 { 1.0 } else { -1.0 };
            let toe = -(w.alignment.toe_deg + w.state.bent_toe_deg).to_radians() * side;
            let heading = w.state.steer + toe;
            let wheel_fwd = frame.rotation * (Quat::from_rotation_y(-heading) * Vec3::NEG_Z);
            let fwd = (wheel_fwd - nrm * wheel_fwd.dot(nrm)).normalize_or_zero();
            if fwd == Vec3::ZERO {
                continue;
            }
            let right = fwd.cross(nrm);
            let v = frame.point_velocity(h.point);
            let material = materials.get(h.surface);
            let cell = surface_layers.sample(h.point);
            let vx = v.dot(fwd);
            let vy = v.dot(right);
            let road = carsim::condition(material, &cell, w.tire.surface_sensitivity, air_c);
            // Camber: static, its gain with compression, caster with steer and body roll.
            let roll = up.dot(right).asin();
            let lean = lean_right(
                &w.alignment,
                side,
                w.state.compression - w.suspension.travel_m * 0.4,
                w.state.steer,
                roll,
                w.state.bent_camber_deg,
            );
            w.state.lean = lean;
            let grip = carsim::tire_grip(&w.tire, &road, &mut w.state.tire, vx) * camber_grip(lean);
            let rolling = w.tire.rolling_resistance + sinkage_resistance(material, &cell);
            let load = spring[i] * up.dot(nrm).max(0.2);
            w.state.load_n = load;
            w.state.ground_speed = (vx * vx + vy * vy).sqrt();
            patches[i] = Some(Patch {
                fwd,
                right,
                vx,
                vy,
                load,
                grip,
                rolling,
                mu: w.tire.mu_at_load(load) * grip,
                shift: camber_slip(lean),
            });
        }

        // ---- substeps: drivetrain + wheel spin + tire forces
        let h = dt / substeps as f32;
        let mut fx_sum = [0.0f32; MAX_WHEELS];
        let mut fy_sum = [0.0f32; MAX_WHEELS];
        let mut used_max = [0.0f32; MAX_WHEELS];
        // Spin gained by each wheel in the air: its reaction turns the body.
        let mut air_spin = [0.0f32; MAX_WHEELS];
        let mut esc = [0.0f32; MAX_WHEELS];
        // ---- stability control: brake the outside front wheel while the tail swings
        // out, turning the nose back toward the direction of travel (as a car's ESC
        // does). Off with the handbrake pulled: that slide is wanted.
        if wheels.assists.stability_deg > 0.0 && forward_speed > 8.0 && handbrake == 0.0 {
            let v_local = frame.rotation.inverse() * frame.linear;
            // Body slip angle: + = moving to the right of where the nose points.
            let beta = v_local.x.atan2(-v_local.z);
            let yaw_rate = frame.angular.dot(up); // + = turning left
            let start = (wheels.assists.stability_deg * 0.5).to_radians();
            // The tail is out when the car moves to the outside of the way it turns.
            let tail_out = beta * yaw_rate > 0.0;
            let over = ((beta.abs() - start) / start.max(1e-3)).clamp(0.0, 1.0);
            if tail_out && over > 0.0 {
                // The outside of a left turn is the right side (+x).
                let outside = yaw_rate.signum();
                let front = wheels
                    .wheels
                    .iter()
                    .take(n)
                    .map(|w| w.mount.z)
                    .fold(f32::MAX, f32::min);
                for (i, w) in wheels.wheels.iter().take(n).enumerate() {
                    let is_front = (w.mount.z - front).abs() < 0.3;
                    if is_front && w.mount.x * outside > 0.05 {
                        esc[i] = 0.6 * over;
                    }
                }
            }
        }
        let mut brake_torque = [0.0f32; MAX_WHEELS];
        for (i, w) in wheels.wheels.iter().take(n).enumerate() {
            let mut b = brake.max(esc[i]) * w.brake_nm;
            // ABS: back off when the wheel slips past the tire's peak.
            if wheels.assists.abs
                && let Some(p) = &patches[i]
                && p.vx.abs() > 3.0
            {
                let (k_peak, _) = w.state.peaks.unwrap_or((0.1, 0.1));
                let kappa = (w.state.spin * w.radius - p.vx) / p.vx.abs();
                if kappa * p.vx.signum() < -k_peak * 1.2 {
                    b *= 0.25;
                }
            }
            // Hot pads fade, boiling fluid goes spongy, worn pads stop biting.
            brake_torque[i] = (b + handbrake * w.handbrake_nm) * w.state.brake.factor;
        }
        for _ in 0..substeps {
            let mut drive = [0.0f32; MAX_WHEELS];
            let mut inertia = [0.0f32; MAX_WHEELS];
            let mut slope = [0.0f32; MAX_WHEELS];
            for (i, w) in wheels.wheels.iter().take(n).enumerate() {
                inertia[i] = w.inertia.max(0.05);
                if let Some(p) = &patches[i] {
                    let v_ref = p.vx.abs().max(V_LOW);
                    let kappa = (omega[i] * w.radius - p.vx) / v_ref;
                    let alpha = p.vy.atan2(p.vx.abs().max(V_LOW)) + p.shift;
                    let peaks = w.state.peaks.unwrap_or((0.1, 0.1));
                    let eps = 0.01;
                    let f1 = w
                        .tire
                        .forces(kappa + eps, alpha, p.load, p.grip, peaks)
                        .longitudinal;
                    let f0 = w
                        .tire
                        .forces(kappa - eps, alpha, p.load, p.grip, peaks)
                        .longitudinal;
                    slope[i] = ((f1 - f0) / (2.0 * eps)).max(0.0);
                    // Inertia the drivetrain feels: a gripping tire resists spinning up.
                    inertia[i] += h * w.radius * w.radius * slope[i] / v_ref;
                }
            }
            if let Some(d) = drivetrain.as_deref_mut() {
                // Traction control: no more drive torque than the driven tires can turn
                // into thrust (what's left after cornering, by the friction circle),
                // and less as soon as a wheel slips past the peak. With every driven wheel
                // in the air there is no slip to judge, and the engine revs them freely.
                let driven_down = d.axles.iter().any(|a| {
                    [a.left, a.right]
                        .iter()
                        .any(|&i| matches!(patches.get(i), Some(Some(_))))
                });
                let limit = (wheels.assists.traction_control && driven_down).then(|| {
                    let mut sum = 0.0;
                    let mut over: f32 = 0.0;
                    for a in &d.axles {
                        for i in [a.left, a.right] {
                            let (Some(Some(p)), Some(w)) = (patches.get(i), wheels.wheels.get(i))
                            else {
                                continue;
                            };
                            let full = p.mu * p.load;
                            let lat = w.state.lateral_force.abs().min(full);
                            let left = (full * full - lat * lat).sqrt().max(full * 0.15);
                            sum += left * w.radius;
                            let k_target = 0.8 * w.state.peaks.map_or(0.12, |pk| pk.0);
                            let kappa = (omega[i] * w.radius - p.vx) / p.vx.abs().max(V_LOW);
                            over = over.max((kappa - k_target) / k_target);
                        }
                    }
                    sum * 0.95 * (1.0 - over).clamp(0.25, 1.0)
                });
                d.substep(
                    throttle,
                    &omega[..n],
                    &inertia[..n],
                    h,
                    limit,
                    &mut drive[..n],
                );
            }
            for (i, w) in wheels.wheels.iter().take(n).enumerate() {
                let r = w.radius;
                let i_w = w.inertia.max(0.05);
                match &patches[i] {
                    Some(p) => {
                        let v_ref = p.vx.abs().max(V_LOW);
                        let alpha = p.vy.atan2(p.vx.abs().max(V_LOW)) + p.shift;
                        let peaks = w.state.peaks.unwrap_or((0.1, 0.1));
                        let kappa = (omega[i] * r - p.vx) / v_ref;
                        let f = w.tire.forces(kappa, alpha, p.load, p.grip, peaks);
                        // Implicit in the tire's stiffness: stable for any substep.
                        let denom = 1.0 + h * r * r * slope[i] / (i_w * v_ref);
                        let free = omega[i] + h * (drive[i] - f.longitudinal * r) / (i_w * denom);
                        let friction = brake_torque[i] + p.rolling * p.load * r;
                        let stop = friction * h / (i_w * denom);
                        omega[i] = if free.abs() <= stop {
                            0.0
                        } else {
                            free - free.signum() * stop
                        };
                        let kappa = (omega[i] * r - p.vx) / v_ref;
                        let f = w.tire.forces(kappa, alpha, p.load, p.grip, peaks);
                        fx_sum[i] += f.longitudinal;
                        fy_sum[i] += f.lateral;
                        used_max[i] = used_max[i].max(f.grip_used);
                    }
                    None => {
                        // In the air: driven wheels spin up, brakes stop them, bearings
                        // slowly slow them down.
                        let free = omega[i] + h * drive[i] / i_w;
                        let stop = (brake_torque[i] + 2.0) * h / i_w;
                        let before = omega[i];
                        omega[i] = if free.abs() <= stop {
                            0.0
                        } else {
                            free - free.signum() * stop
                        };
                        air_spin[i] += omega[i] - before;
                    }
                }
            }
        }

        // ---- forces on the body
        let inv = 1.0 / substeps as f32;
        let locked_count = (0..n)
            .filter(|&i| patches[i].is_some() && omega[i] == 0.0 && brake_torque[i] > 0.0)
            .count()
            .max(1) as f32;
        let mut grounded = 0;
        let mut skidding = false;
        for (i, w) in wheels.wheels.iter_mut().take(n).enumerate() {
            let st = &mut w.state;
            st.spin = omega[i];
            st.angle = (st.angle + omega[i] * dt).rem_euclid(std::f32::consts::TAU * 64.0);
            // Brakes heat with the power they turn into heat (a locked wheel's tire slides
            // instead) and cool in the air stream.
            let brake_power = if omega[i] != 0.0 {
                brake_torque[i] * omega[i].abs()
            } else {
                0.0
            };
            carsim::brake_step(
                &w.brake,
                &mut st.brake,
                w.brake_nm,
                brake_power,
                forward_speed,
                air_c,
                dt,
            );
            let Some(p) = &patches[i] else {
                carsim::tire_step(
                    &w.tire,
                    &mut st.tire,
                    TireLoad {
                        speed: forward_speed,
                        ..Default::default()
                    },
                    air_c,
                    dt,
                );
                st.longitudinal_force = 0.0;
                st.lateral_force = 0.0;
                st.slip_ratio = 0.0;
                st.slip_angle = 0.0;
                st.grip_used = 0.0;
                st.skidding = false;
                st.reaction = Vec3::ZERO;
                // In the air nothing else holds the wheel: the torque that spins it up or
                // brakes it turns the body the other way. A wheel rolling forward spins
                // about the body's −X, so throttle lifts the nose and braking drops it.
                let axle = frame.rotation * Vec3::X;
                forces.torque += axle * (w.inertia.max(0.05) * air_spin[i] / dt);
                continue;
            };
            grounded += 1;
            let mut fx = fx_sum[i] * inv;
            let mut fy = fy_sum[i] * inv;
            // Static friction at walking pace: hold the car still on slopes and stop
            // the last creep, which slip-based forces alone can't (they need slip to
            // push). Each tire cancels its share of the sliding velocity and of the
            // pull of gravity along the ground; braked wheels hold the whole car.
            let still = 1.0 - smoothstep(0.3, 2.5, st.ground_speed);
            if still > 0.0 {
                let share = p.load / total_load;
                let m_eff = frame.mass * share;
                let cap = p.mu * p.load;
                let g_y = frame.gravity.dot(p.right) * frame.mass * share;
                let stick_y = (-m_eff * p.vy / dt * 0.5 - g_y).clamp(-cap, cap);
                fy += (stick_y - fy) * still;
                let locked = omega[i] == 0.0 && brake_torque[i] > 0.0;
                if locked {
                    let g_x = frame.gravity.dot(p.fwd) * frame.mass / locked_count;
                    let stick_x = (-m_eff * p.vx / dt * 0.5 - g_x).clamp(-cap, cap);
                    fx += (stick_x - fx) * still;
                }
            }
            st.longitudinal_force = fx;
            st.lateral_force = fy;
            // The tire heats with the power sliding in its contact patch and with rolling.
            let slip_w = (fx * (omega[i] * w.radius - p.vx)).abs() + (fy * p.vy).abs();
            carsim::tire_step(
                &w.tire,
                &mut st.tire,
                TireLoad {
                    slip_w,
                    rolling_w: w.tire.rolling_resistance * p.load * p.vx.abs(),
                    speed: p.vx,
                    load_n: p.load,
                },
                air_c,
                dt,
            );
            st.slip_ratio = (omega[i] * w.radius - p.vx) / p.vx.abs().max(V_LOW);
            st.slip_angle = p.vy.atan2(p.vx.abs().max(V_LOW));
            st.grip_used = used_max[i];
            st.skidding = used_max[i] > 1.15 && st.ground_speed > 2.0;
            skidding |= st.skidding;
            let tire = p.fwd * fx + p.right * fy;
            let total = up * spring[i] + tire;
            let at = st.contact_point + (up * w.tire_force_height).as_dvec3();
            forces.add_at(total, at);
            st.reaction = -total;
            st.since_track_m += st.ground_speed * dt;
        }
        tel.wheels_grounded = grounded;
        tel.skidding = skidding;
        if let Some(d) = drivetrain.as_deref() {
            tel.rpm = d.state.rpm;
            tel.gear = d.state.gear;
            tel.throttle = d.state.throttle;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_wheel_steers_more() {
        let center = 0.3;
        let right = ackermann_angle(center, 0.8, 2.6, 1.0);
        let left = ackermann_angle(center, -0.8, 2.6, 1.0);
        assert!(right > center && left < center, "{left} {center} {right}");
        let parallel = ackermann_angle(center, 0.8, 2.6, 0.0);
        assert_eq!(parallel, center);
        let l = ackermann_angle(-center, -0.8, 2.6, 1.0);
        assert!(l < -center, "left turn: left wheel is inside");
    }

    #[test]
    fn tuned_suspension_sags_as_asked() {
        let s = Suspension::tuned(0.2, 350.0, 0.4, 0.4);
        let sag = 350.0 * 9.81 / s.stiffness;
        assert!((sag - 0.08).abs() < 1e-3);
        assert!(s.rebound_damping > s.bump_damping);
    }
}
