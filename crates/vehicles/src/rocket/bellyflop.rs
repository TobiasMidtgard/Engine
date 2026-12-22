//! Bring a winged upper stage home belly first and stand it up on its engines at the end:
//! [`BellyflopGuidance`] flies a ship the way Starship comes back from space.
//!
//! The flight, in order:
//!
//! 1. **Coast.** Out of the air, the ship turns belly to the way it is going, nose up by the
//!    entry's angle of attack, and holds it on its attitude thrusters.
//! 2. **Entry.** It meets the air belly first at a high angle of attack (Starship flies
//!    about 60–70°): the broad belly takes the heat and the drag, the flaps keep it there.
//! 3. **Belly flop.** Slowed below the speed of sound it falls flat, belly down, the
//!    flaps holding it level like a skydiver: the drag of the whole side brings it down to
//!    about a hundred metres a second.
//! 4. **Flip.** At the height the landing needs, its sea-level engines light and swing it
//!    tail down in a few seconds.
//! 5. **Landing burn.** The engines bring it down standing up (the hoverslam: they cannot
//!    throttle low enough to hover), and cut as it meets the surface.
//!
//! Through the entry it steers for [`BellyflopGuidance::target`] the way the Space Shuttle
//! did: rolling about the airflow tips its lift out of the vertical, and less lift held up
//! means a steeper, shorter way down. Every second a numerical predictor flies the rest of
//! the entry ahead (point mass over a round planet, the drag and lift it has just measured,
//! an exponential atmosphere fitted to the air here) and a bisection picks the roll that
//! ends it over the target; the roll's side follows the target, reversing when it drifts
//! too far off the track.
//!
//! The flip's height is the one from which the landing burn, flown ahead through the air
//! ([`super::landing::burn_drop`]), stops it at the surface, plus the height the flip itself
//! falls through.

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::shift::{FollowsWorldShift, WorldShift};
use engine_world::{Gravity, VehicleControls};

use super::flight::{Rocket, Steer};
use super::guidance::{Around, around};
use super::landing::{StageModel, burn_drop, hoverslam_throttle};
use crate::chassis::VehicleForces;

/// Where a ship coming home belly first is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BellyflopPhase {
    /// Out of the air, turned for the entry.
    #[default]
    Coast,
    Entry,
    BellyFlop,
    Flip,
    LandingBurn,
    /// At the surface.
    Down,
    /// Hit the surface hard, or ran dry on the way.
    Failed,
}

/// One second of the way home, for charts and tests.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BellyflopSample {
    /// Seconds since the guidance took over.
    pub t: f64,
    /// Altitude over sea level, m, and the engines' bottom over the surface, m.
    pub altitude_m: f64,
    pub height_m: f64,
    /// Distance along the ground to the target, m.
    pub range_m: f64,
    pub speed: f64,
    pub climb: f64,
    pub q_pa: f32,
    pub mach: f32,
    /// Angle between the nose and the way it flies, degrees (90: flat, belly first).
    pub aoa_deg: f32,
    /// Lean of the nose from straight up, degrees.
    pub tilt_deg: f32,
    /// Heating at a 4.5 m nose radius (Sutton–Graves), W/m².
    pub heat_w_m2: f64,
    /// What the ship feels, g.
    pub g_load: f32,
    pub mass_kg: f32,
    pub thrust_n: f32,
    pub phase: BellyflopPhase,
}

/// Something that happened on the way home.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BellyflopEvent {
    pub what: String,
    pub sample: BellyflopSample,
}

/// How the ship met the surface.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Splash {
    pub t: f64,
    /// Sink rate and speed across the surface, m/s; lean from straight up, degrees.
    pub sink_ms: f64,
    pub slide_ms: f64,
    pub tilt_deg: f32,
    /// From the target, m.
    pub miss_m: f64,
    /// Main propellant left, kg.
    pub propellant_kg: f32,
}

/// Fly a ship home belly first (see the module docs). Put it on the ship's body next to its
/// [`Rocket`] once it is on its way down (after its engines have cut off); it writes the
/// steering, the throttle and which engines may burn.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BellyflopGuidance {
    /// Where it should come down, on the surface (world; follows the world's shifts). The
    /// entry rolls to come down there when [`Self::steer_entry`] is set; otherwise it is the
    /// miss only and the ship comes down where its path takes it.
    pub target: DVec3,
    /// Roll through the entry to come down at [`Self::target`].
    pub steer_entry: bool,
    /// The drag and lift it expects through the entry per unit ρv², m²/kg (Cd·A/2m and
    /// Cl·A/2m), until the air is thick enough to measure them.
    pub drag_m2_kg: f64,
    pub lift_m2_kg: f64,
    /// The most the entry rolls its lift from straight up, degrees.
    pub max_bank_deg: f32,
    /// Angle of attack through the entry and in the belly flop, degrees.
    pub entry_aoa_deg: f32,
    pub flop_aoa_deg: f32,
    /// The belly flop starts under this Mach number.
    pub flop_below_mach: f32,
    /// The entry starts falling through this altitude, m.
    pub entry_below_m: f64,
    /// Parts (`PartSpec::part`) whose engines light for the flip and landing; every other
    /// engine stays out.
    pub landing_engines: Vec<u32>,
    pub landing_throttle: f32,
    /// Sink rate to meet the surface with, m/s.
    pub touchdown_ms: f64,
    /// Seconds the flip takes, falling all the while.
    pub flip_s: f64,
    pub phase: BellyflopPhase,
    pub elapsed_s: f64,
    pub splash: Option<Splash>,
    pub track: Vec<BellyflopSample>,
    pub events: Vec<BellyflopEvent>,
    #[serde(skip)]
    pub work: BellyflopWork,
}

/// [`BellyflopGuidance`]'s working state.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BellyflopWork {
    phase_time: f32,
    sample: f64,
    started: bool,
    /// The heading the nose holds in the belly flop (world, flat).
    heading: Vec3,
    /// The angle of attack asked for now, degrees (eased from the entry's to the flop's).
    aoa: f32,
    max_q: f32,
    max_heat: f64,
    transonic: bool,
    subsonic: bool,
    level: f32,
    /// Seconds spent all but still before the landing burn (resting on ground over sea level).
    still_s: f32,
    /// The velocity last step (world, the planet's frame), for the measured air's push.
    last_v: Option<DVec3>,
    last_t: f64,
    /// Drag and lift per unit ρv² (m²/kg), measured and smoothed.
    pub k_drag: f64,
    pub k_lift: f64,
    /// The entry's roll: its cosine and which side (+1 tips the lift to the left of the
    /// track), and when the predictor runs next.
    pub bank_cos: f64,
    pub bank_sign: f64,
    next_predict: f64,
    /// The range left to the target and the range the predictor sees, m.
    pub range_to_go_m: f64,
    pub predicted_m: f64,
}

impl Default for BellyflopGuidance {
    fn default() -> Self {
        Self {
            target: DVec3::ZERO,
            steer_entry: false,
            drag_m2_kg: 1.2e-3,
            lift_m2_kg: 3.0e-4,
            max_bank_deg: 150.0,
            entry_aoa_deg: 65.0,
            flop_aoa_deg: 88.0,
            flop_below_mach: 1.0,
            entry_below_m: 120_000.0,
            landing_engines: Vec::new(),
            landing_throttle: 0.75,
            touchdown_ms: 1.0,
            flip_s: 6.0,
            phase: BellyflopPhase::Coast,
            elapsed_s: 0.0,
            splash: None,
            track: Vec::new(),
            events: Vec::new(),
            work: BellyflopWork::default(),
        }
    }
}

impl FollowsWorldShift for BellyflopGuidance {
    fn follow(&mut self, s: &WorldShift) {
        self.target.follow(s);
        self.work.heading = (s.rotation * self.work.heading.as_dvec3()).as_vec3();
        self.work.last_v = self.work.last_v.map(|v| s.rotation * v);
    }
}

impl BellyflopGuidance {
    /// The first event named `what`.
    pub fn event(&self, what: &str) -> Option<&BellyflopEvent> {
        self.events.iter().find(|e| e.what == what)
    }
}

/// Stagnation heating on a nose of radius `nose_m` (Sutton–Graves, Earth's air), W/m².
pub fn sutton_graves(density: f64, speed: f64, nose_m: f64) -> f64 {
    1.7415e-4 * (density.max(0.0) / nose_m.max(0.01)).sqrt() * speed.powi(3)
}

/// Nose radius the heating is quoted at, m (the ship's own radius).
const HEAT_NOSE_M: f64 = 4.5;

/// Thrust and flow of the landing engines alone, as a stage model of one nozzle.
fn landing_model(rocket: &Rocket, engines: &[u32], com_local: Vec3) -> StageModel {
    let mut m = StageModel::of(rocket, com_local);
    let (mut vac, mut sl, mut flow) = (0.0, 0.0, 0.0);
    for &i in &rocket.parts {
        let p = &rocket.design.parts[i];
        if let Some(e) = p.engine.as_ref().filter(|_| engines.contains(&p.part)) {
            vac += e.thrust_vac_n as f64;
            sl += e.thrust_at(super::design::SEA_LEVEL_PA) as f64;
            flow += e.mass_flow() as f64;
            m.throttle_min = e.throttle_min as f64;
            m.spool_s = e.spool_s as f64;
        }
    }
    m.thrust_vac_n = vac;
    m.thrust_sl_n = sl;
    m.flow_kg_s = flow;
    m.nozzles = 1;
    m
}

/// Where the entry is, for its predictor.
#[derive(Debug, Clone, Copy)]
struct EntryState {
    altitude_m: f64,
    /// Through the air, m/s, and the flight path angle, rad.
    speed: f64,
    gamma: f64,
    radius: f64,
    mu: f64,
    /// Air density here, kg/m³.
    rho_here: f64,
    /// Drag and lift per unit ρv², m²/kg.
    k_drag: f64,
    k_lift: f64,
    /// The turning planet's pull up (Coriolis) at this speed, m/s²; it scales with speed.
    coriolis_up: f64,
}

/// The air's density scale height for the predictor, m.
const PREDICT_SCALE_M: f64 = 7_200.0;

/// Range flown over the ground from `e` to a hundred metres a second or the surface, m, with
/// the lift's vertical share `bank_cos` held.
fn entry_range(e: &EntryState, bank_cos: f64) -> f64 {
    // (height, speed, flight path angle) → their rates and the ground covered (midpoint
    // steps of a second: the thick air near the end is stiff for anything coarser).
    let rates = |h: f64, v: f64, gamma: f64| {
        let r = e.radius + h;
        let g = e.mu / (r * r);
        let rho = e.rho_here * (-(h - e.altitude_m) / PREDICT_SCALE_M).exp();
        let q = rho * v * v;
        (
            v * gamma.sin(),
            -e.k_drag * q - g * gamma.sin(),
            (e.k_lift * q * bank_cos) / v + e.coriolis_up / e.speed - (g / v - v / r) * gamma.cos(),
            v * gamma.cos() * e.radius / r,
        )
    };
    let (mut h, mut v, mut gamma, mut s) = (e.altitude_m, e.speed, e.gamma, 0.0);
    let dt = 1.0;
    for _ in 0..6_000 {
        if v < 300.0 || h < 0.0 {
            break;
        }
        let (dh, dv, dg, _) = rates(h, v, gamma);
        let (hm, vm, gm) = (h + dh * dt * 0.5, v + dv * dt * 0.5, gamma + dg * dt * 0.5);
        let (dh, dv, dg, ds) = rates(hm, vm.max(1.0), gm);
        h += dh * dt;
        v += dv * dt;
        gamma += dg * dt;
        s += ds * dt;
    }
    s
}

/// The lift's vertical share (cosine of the roll, from `lowest` to 1) whose way down ends
/// `range_m` on, and the range it gives.
fn solve_bank(e: &EntryState, range_m: f64, lowest: f64) -> (f64, f64) {
    let (mut lo, mut hi) = (lowest, 1.0);
    let far = entry_range(e, hi);
    if far <= range_m {
        return (hi, far);
    }
    let near = entry_range(e, lo);
    if near >= range_m {
        return (lo, near);
    }
    for _ in 0..14 {
        let mid = 0.5 * (lo + hi);
        if entry_range(e, mid) > range_m {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let c = 0.5 * (lo + hi);
    (c, entry_range(e, c))
}

/// The landing burn lights with this much height to spare.
const FLIP_MARGIN: f64 = 1.05;

/// Under this height the landing burn's throttle goes by the sink rate and the metres left.
const TERMINAL_M: f64 = 120.0;

/// Steers and throttles every ship with [`BellyflopGuidance`].
pub fn bellyflop_system(
    gravity: Res<Gravity>,
    mut q: Query<(
        &mut BellyflopGuidance,
        &mut Rocket,
        &mut VehicleControls,
        &VehicleForces,
    )>,
) {
    for (mut g, mut rocket, mut controls, forces) in &mut q {
        let f = forces.frame;
        let dt = f.dt as f64;
        if dt <= 0.0 {
            continue;
        }
        let Some(body) = around(&gravity, f.com) else {
            continue;
        };
        let g = &mut *g;
        let rocket = &mut *rocket;
        g.elapsed_s += dt;
        g.work.phase_time += dt as f32;
        let r = f.com - body.center;
        let up = r.normalize();
        let alt = r.length() - body.radius;
        // The air's way past the ship (the world turns with the planet).
        let v = f.linear.as_dvec3() - f.air.wind.as_dvec3();
        let speed = v.length();
        let climb = v.dot(up);
        let nose = (f.rotation * Vec3::Y).as_dvec3();
        let com_local = f.rotation.inverse() * (f.com - f.position).as_vec3();
        let model = landing_model(rocket, &g.landing_engines, com_local);
        let height = alt - model.feet_m * nose.dot(up).max(0.0);
        let mass = (rocket.telemetry.mass_kg as f64).max(1.0);
        let mach = rocket.telemetry.mach;
        if !g.work.started {
            g.work.started = true;
            g.work.aoa = g.entry_aoa_deg;
            rocket.sas = false;
            rocket.max_rate_deg_s = rocket.max_rate_deg_s.max(20.0);
            controls.throttle = 0.0;
            log(g, "coast", rocket, &f, &body, height);
        }
        g.work.max_q = g.work.max_q.max(rocket.telemetry.q_pa);
        let heat = sutton_graves(f.air.density as f64, speed, HEAT_NOSE_M);
        g.work.max_heat = g.work.max_heat.max(heat);
        // Belly first: the nose up from the way it flies by the angle of attack, the belly
        // (the craft's −Z) to the air.
        let vdir = v.normalize_or(-up);
        let side = (up - vdir * up.dot(vdir)).normalize_or(nose);
        // The air's push, measured: what moved the ship beyond gravity and the turning
        // frame's own pulls (no engines burn before the flip).
        // Over half a second at a time: the body's velocity is stored in single precision,
        // too coarse at 7 km/s to read a thin air's push from one step to the next.
        let vel = f.linear.as_dvec3();
        let span = g.elapsed_s - g.work.last_t;
        if g.phase != BellyflopPhase::Entry {
            g.work.last_v = None;
        } else if let Some(last) = g.work.last_v
            && span >= 0.5
        {
            let spin = gravity.frame_spin.as_dvec3();
            let rel = f.com - gravity.frame_pivot;
            let mid = 0.5 * (vel + last);
            let accel = (vel - last) / span - f.gravity.as_dvec3()
                + 2.0 * spin.cross(mid)
                + spin.cross(spin.cross(rel));
            let rho_v2 = f.air.density as f64 * speed * speed;
            if rho_v2 > 2.0 * 100.0 {
                let drag = -accel.dot(vdir);
                let lift = (accel + vdir * drag).length();
                let w = (span / 4.0).min(1.0);
                let (kd, kl) = (drag / rho_v2, lift / rho_v2);
                g.work.k_drag += (kd - g.work.k_drag) * w;
                g.work.k_lift += (kl - g.work.k_lift) * w;
            }
            g.work.last_v = Some(vel);
            g.work.last_t = g.elapsed_s;
        } else if g.work.last_v.is_none() {
            g.work.last_v = Some(vel);
            g.work.last_t = g.elapsed_s;
        }
        // Roll for the target through the entry, once the air's push can be read.
        if g.phase != BellyflopPhase::Entry {
            (g.work.k_drag, g.work.k_lift) = (g.drag_m2_kg, g.lift_m2_kg);
        }
        if g.steer_entry && g.phase == BellyflopPhase::Entry && g.work.k_drag > 0.0 {
            if g.elapsed_s >= g.work.next_predict {
                g.work.next_predict = g.elapsed_s + 1.0;
                let to = (g.target - body.center).normalize_or(up);
                // Along the ground, negative once the target is behind.
                let ahead = to.dot(vdir - up * vdir.dot(up));
                let togo = up.angle_between(to) * body.radius * ahead.signum();
                let gamma = (climb / speed.max(1.0)).clamp(-1.0, 1.0).asin();
                // The turning planet's sideways pull on a ship crossing it (Coriolis), up or
                // down: flying east it holds the ship up like lift.
                let spin = gravity.frame_spin.as_dvec3();
                let coriolis_up = (-2.0 * spin.cross(v)).dot(up);
                let entry = EntryState {
                    altitude_m: alt,
                    speed,
                    gamma,
                    radius: body.radius,
                    mu: body.mu,
                    rho_here: f.air.density as f64,
                    k_drag: g.work.k_drag,
                    k_lift: g.work.k_lift,
                    coriolis_up,
                };
                let lowest = (g.max_bank_deg as f64).to_radians().cos();
                let (c, got) = solve_bank(&entry, togo, lowest);
                g.work.bank_cos = c;
                g.work.range_to_go_m = togo;
                g.work.predicted_m = got;
                // The side: toward the target, reversing once it is 2° of the way off.
                let normal = up.cross(vdir).normalize_or(side);
                let off = to.dot(normal);
                let lean = (togo / body.radius).max(1e-3);
                if g.work.bank_sign == 0.0 || off * g.work.bank_sign < -0.035 * lean.min(1.0) {
                    g.work.bank_sign = if off >= 0.0 { 1.0 } else { -1.0 };
                }
            }
        } else if g.phase != BellyflopPhase::Entry {
            g.work.bank_cos = 1.0;
        }
        let c = if g.work.bank_cos == 0.0 && g.work.bank_sign == 0.0 {
            1.0
        } else {
            g.work.bank_cos
        };
        let bank_sin = (1.0 - c * c).max(0.0).sqrt() * g.work.bank_sign;
        let normal = up.cross(vdir).normalize_or(side);
        let side = if g.phase == BellyflopPhase::Entry {
            (side * c + normal * bank_sin).normalize_or(side)
        } else {
            side
        };
        let belly_first = |aoa_deg: f32| {
            let a = (aoa_deg as f64).to_radians();
            (vdir * a.cos() + side * a.sin(), -vdir)
        };
        match g.phase {
            BellyflopPhase::Coast | BellyflopPhase::Entry => {
                controls.throttle = 0.0;
                let (dir, belly) = belly_first(g.work.aoa);
                rocket.steer = Steer::Point {
                    direction: dir.as_vec3(),
                    up: belly.as_vec3(),
                };
                if g.phase == BellyflopPhase::Coast && climb < 0.0 && alt < g.entry_below_m {
                    enter(
                        g,
                        BellyflopPhase::Entry,
                        "entry interface",
                        rocket,
                        &f,
                        &body,
                        height,
                    );
                }
                if g.phase == BellyflopPhase::Entry && mach < g.flop_below_mach && alt < 40_000.0 {
                    let flat = (vdir - up * vdir.dot(up)).normalize_or(nose);
                    g.work.heading = flat.as_vec3();
                    enter(
                        g,
                        BellyflopPhase::BellyFlop,
                        "belly flop",
                        rocket,
                        &f,
                        &body,
                        height,
                    );
                }
            }
            BellyflopPhase::BellyFlop => {
                controls.throttle = 0.0;
                // Ease from the entry's angle of attack to lying flat.
                let step = 4.0 * dt as f32;
                g.work.aoa += (g.flop_aoa_deg - g.work.aoa).clamp(-step, step);
                let (dir, belly) = belly_first(g.work.aoa);
                rocket.steer = Steer::Point {
                    direction: dir.as_vec3(),
                    up: belly.as_vec3(),
                };
                // Light when the height left is what the burn needs, with the flip's fall.
                let sink = -climb;
                let need = burn_drop(
                    &body,
                    &model,
                    1,
                    g.landing_throttle as f64,
                    g.touchdown_ms,
                    alt,
                    sink,
                    mass,
                    0.0,
                ) * FLIP_MARGIN
                    + sink * g.flip_s * 0.75;
                if sink > 0.0 && height <= need {
                    for &i in &rocket.parts.clone() {
                        let p = &rocket.design.parts[i];
                        if p.engine.is_some() {
                            rocket.engines[i].lit = g.landing_engines.contains(&p.part);
                        }
                    }
                    rocket.burn_nozzles(0);
                    rocket.max_rate_deg_s = rocket.max_rate_deg_s.max(35.0);
                    enter(g, BellyflopPhase::Flip, "flip", rocket, &f, &body, height);
                }
            }
            BellyflopPhase::Flip | BellyflopPhase::LandingBurn => {
                let sink = -climb;
                // Stand up over the way it falls, leaning against the speed across.
                let vh = v - up * climb;
                let lean = (-vh * 0.02).clamp_length_max(0.2);
                let want = (up + lean).normalize();
                let belly = (-g.work.heading).as_dvec3();
                rocket.steer = Steer::Point {
                    direction: want.as_vec3(),
                    up: belly.as_vec3(),
                };
                if g.phase == BellyflopPhase::Flip {
                    controls.throttle = g.landing_throttle;
                    if nose.dot(up) > 0.97 {
                        enter(
                            g,
                            BellyflopPhase::LandingBurn,
                            "landing burn",
                            rocket,
                            &f,
                            &body,
                            height,
                        );
                    }
                } else {
                    let (full, _) = model.thrust(1, 1.0, f.air.pressure_pa as f64);
                    controls.throttle = if height > TERMINAL_M {
                        hoverslam_throttle(
                            &body,
                            &model,
                            1,
                            g.touchdown_ms,
                            alt,
                            height,
                            sink,
                            mass,
                            g.work.level as f64,
                        ) as f32
                    } else {
                        let ahead = (height - sink.max(0.0) * 0.15).max(0.25);
                        let net = (sink * sink - g.touchdown_ms * g.touchdown_ms) / (2.0 * ahead);
                        let grav = f.gravity.length() as f64;
                        let along = nose.dot(up).max(0.3);
                        (((net + grav) * mass / full.max(1.0) / along) as f32)
                            .clamp(model.throttle_min as f32, 1.0)
                    };
                }
                g.work.level = controls.throttle;
                if height <= 0.3 || (g.phase == BellyflopPhase::LandingBurn && sink <= 0.0) {
                    controls.throttle = 0.0;
                    let tilt = nose.dot(up).clamp(-1.0, 1.0).acos().to_degrees() as f32;
                    let to = g.target - body.center;
                    g.splash = Some(Splash {
                        t: g.elapsed_s,
                        sink_ms: sink,
                        slide_ms: vh.length(),
                        tilt_deg: tilt,
                        miss_m: up.dot(to.normalize_or(up)).clamp(-1.0, 1.0).acos() * body.radius,
                        propellant_kg: rocket.telemetry.propellant_kg,
                    });
                    enter(
                        g,
                        BellyflopPhase::Down,
                        "splashdown",
                        rocket,
                        &f,
                        &body,
                        height,
                    );
                }
            }
            BellyflopPhase::Down | BellyflopPhase::Failed => {
                controls.throttle = 0.0;
                rocket.steer = Steer::Free;
            }
        }
        // The marks the flight is told by.
        if !g.work.transonic && mach < 1.2 && g.phase != BellyflopPhase::Coast && alt < 60_000.0 {
            g.work.transonic = true;
            log(g, "transonic", rocket, &f, &body, height);
        }
        if !g.work.subsonic && mach < 0.8 && g.work.transonic {
            g.work.subsonic = true;
            log(g, "subsonic", rocket, &f, &body, height);
        }
        // Come to rest before the landing burn: down on land, higher than the sea it expects.
        let early = !matches!(
            g.phase,
            BellyflopPhase::LandingBurn | BellyflopPhase::Down | BellyflopPhase::Failed
        );
        g.work.still_s = if early && speed < 2.0 && g.work.subsonic {
            g.work.still_s + dt as f32
        } else {
            0.0
        };
        if g.work.still_s > 5.0 {
            enter(
                g,
                BellyflopPhase::Failed,
                "came down on land",
                rocket,
                &f,
                &body,
                height,
            );
        }
        if height <= 0.0
            && !matches!(
                g.phase,
                BellyflopPhase::LandingBurn | BellyflopPhase::Down | BellyflopPhase::Failed
            )
        {
            enter(
                g,
                BellyflopPhase::Failed,
                "impact",
                rocket,
                &f,
                &body,
                height,
            );
        }
        if g.elapsed_s >= g.work.sample {
            g.work.sample = g.elapsed_s.floor() + 1.0;
            let s = sample(g, rocket, &f, &body, height);
            g.track.push(s);
        }
    }
}

impl BellyflopGuidance {
    /// Highest dynamic pressure (Pa) and heating (W/m²) met so far.
    pub fn peaks(&self) -> (f32, f64) {
        (self.work.max_q, self.work.max_heat)
    }
}

fn enter(
    g: &mut BellyflopGuidance,
    phase: BellyflopPhase,
    what: &str,
    rocket: &Rocket,
    f: &crate::chassis::VehicleFrame,
    body: &Around,
    height: f64,
) {
    g.phase = phase;
    g.work.phase_time = 0.0;
    log(g, what, rocket, f, body, height);
}

fn log(
    g: &mut BellyflopGuidance,
    what: &str,
    rocket: &Rocket,
    f: &crate::chassis::VehicleFrame,
    body: &Around,
    height: f64,
) {
    let sample = sample(g, rocket, f, body, height);
    g.events.push(BellyflopEvent {
        what: what.into(),
        sample,
    });
}

fn sample(
    g: &BellyflopGuidance,
    rocket: &Rocket,
    f: &crate::chassis::VehicleFrame,
    body: &Around,
    height: f64,
) -> BellyflopSample {
    let r = f.com - body.center;
    let up = r.normalize();
    let to = (g.target - body.center).normalize_or(up);
    let t = &rocket.telemetry;
    let v = f.linear.as_dvec3() - f.air.wind.as_dvec3();
    let nose = (f.rotation * Vec3::Y).as_dvec3();
    let speed = v.length();
    let aoa = if speed > 1.0 {
        nose.dot(v / speed).clamp(-1.0, 1.0).acos().to_degrees() as f32
    } else {
        0.0
    };
    BellyflopSample {
        t: g.elapsed_s,
        altitude_m: r.length() - body.radius,
        height_m: height,
        range_m: up.dot(to).clamp(-1.0, 1.0).acos() * body.radius,
        speed,
        climb: v.dot(up),
        q_pa: t.q_pa,
        mach: t.mach,
        aoa_deg: aoa,
        tilt_deg: nose.dot(up).clamp(-1.0, 1.0).acos().to_degrees() as f32,
        heat_w_m2: sutton_graves(f.air.density as f64, speed, HEAT_NOSE_M),
        g_load: t.axial_g,
        mass_kg: t.mass_kg,
        thrust_n: t.thrust_n,
        phase: g.phase,
    }
}
