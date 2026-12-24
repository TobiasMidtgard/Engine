//! Flying a rocket to orbit by itself: [`AscentGuidance`].
//!
//! The ascent runs like a real launch vehicle's:
//!
//! 1. **Ignition and release.** The first staging press lights the first stage; launch
//!    clamps let go once thrust is up (thrust-to-weight `release_twr`).
//! 2. **Vertical rise** until the rocket clears the tower and climbs at `kick_speed_ms`,
//!    rolling to the launch azimuth.
//! 3. **Pitch kick** of `kick_deg` toward the azimuth. The climb rate it starts at is tuned
//!    before launch when 0: a quick simulation of the first stages finds the one that leaves
//!    them climbing at `handover_gamma_deg` when they burn out.
//! 4. **Gravity turn** at zero angle of attack (the nose along the airflow), so the air never
//!    pushes the stack sideways through max-Q. It never turns back past the kick: the planet
//!    turning under a rising rocket drifts the flow, and a turn that followed it back would
//!    fall the wrong way.
//! 5. **Closed-loop guidance** from the first upper-stage ignition: every half second it
//!    solves for the linear-tangent steering law (the thrust's radial share `A + B·t`) and the
//!    burn time `T` that end the burn at the target radius, climbing at zero and at the
//!    target orbit's speed, by predicting the rest of the flight (every remaining stage,
//!    thrust and mass flow from the design) and correcting with Newton's method. This is
//!    the family of the Saturn V's iterative guidance mode and the Space Shuttle's powered
//!    explicit guidance. Out-of-plane drift is steered out toward the target plane.
//! 6. **Cut-off** when the orbit's energy reaches the target's.
//!
//! Staging is automatic: the next press comes once the engines it would drop have burned
//! out (a press that drops nothing burning waits for every engine to burn out), a press that
//! only drops fairings waits until the air is thin, and an upper stage lights a moment after
//! the stage below has gone.
//!
//! Everything works against the stars (inertial positions and velocities): in a world that
//! turns with its planet the frame's spin comes from `Gravity::frame_spin`.

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::shift::{FollowsWorldShift, WorldShift};
use engine_world::{Gravity, VehicleControls};

use super::design::{G0, PartKind, RocketDesign, SEA_LEVEL_PA, StageStats, burn_plan};
use super::flight::{Rocket, Steer, axial_cd};
use crate::chassis::VehicleForces;

/// Where an ascent is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AscentPhase {
    /// On the pad, before the first press.
    #[default]
    Prelaunch,
    /// Engines lit, waiting for thrust to build before the clamps let go.
    Ignition,
    /// Straight up until clear of the tower.
    Vertical,
    /// Pitching over toward the azimuth.
    Kick,
    /// Nose along the airflow.
    GravityTurn,
    /// Closed-loop guidance to the target orbit.
    Guided,
    /// Engines cut off in the target orbit.
    Orbit,
    /// Out of propellant before reaching orbit.
    Failed,
}

/// The closed-loop guidance's current solution.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Steering {
    /// Radial share of thrust now, and its rate per second.
    pub a: f64,
    pub b: f64,
    /// Seconds of burning left to cut-off.
    pub t_go: f64,
    /// The last solve met the target within tolerance.
    pub converged: bool,
    /// Miss of the last solve: radius (m), climb rate (m/s), speed (m/s).
    pub miss: [f64; 3],
}

/// One second of an ascent, for charts and tests.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AscentSample {
    /// Seconds since liftoff.
    pub t: f64,
    pub altitude_m: f64,
    /// Distance along the ground from the pad, m.
    pub downrange_m: f64,
    /// Speed against the stars and against the ground, m/s.
    pub inertial_speed: f64,
    pub surface_speed: f64,
    /// Climb angle of the inertial velocity over the horizon, degrees.
    pub flight_path_deg: f64,
    pub q_pa: f32,
    pub mach: f32,
    pub mass_kg: f32,
    pub thrust_n: f32,
    pub axial_g: f32,
    pub stage: usize,
    pub phase: AscentPhase,
}

/// Something that happened on the way up, for charts and tests.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AscentEvent {
    pub what: String,
    pub sample: AscentSample,
}

/// Fly a rocket from the pad into orbit (see the module docs). Put it on the rocket's body
/// next to [`Rocket`]; it writes `Rocket::steer`, the throttle and staging presses.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AscentGuidance {
    /// Target orbit: lowest and highest altitude over sea level, m (insertion at the lowest,
    /// unless `cutoff_m` says otherwise).
    pub periapsis_m: f64,
    pub apoapsis_m: f64,
    /// Cut off on the way up the target orbit, this high over sea level, m (0: at its
    /// periapsis). A suborbital path, its periapsis under the ground, is flown into this way:
    /// Starship's ship cuts off climbing toward an apogee it passes later.
    pub cutoff_m: f64,
    /// Launch azimuth, degrees clockwise from north (90 = due east).
    pub azimuth_deg: f32,
    /// Pitch kick, degrees.
    pub kick_deg: f32,
    /// Climb rate the pitch kick starts at, m/s (0 = tune it before launch, so the lower
    /// stages hand over at `handover_gamma_deg`). A later kick flies a loftier climb.
    pub kick_speed_ms: f32,
    /// Climb angle of the flight path the lower stages hand over at, degrees.
    pub handover_gamma_deg: f32,
    /// Throttle back so the crew never feels more than this, g.
    pub max_accel_g: f32,
    /// Throttle the lower stages down through max-Q so the dynamic pressure stays near
    /// this, Pa (0: never). Super Heavy throttles back through max-Q and so stages later,
    /// slower and lower, with its boostback reserve still on board.
    pub max_q_pa: f32,
    /// Thrust-to-weight at which launch clamps let go.
    pub release_twr: f32,
    /// Rise straight up until this high over the pad, m.
    pub tower_clear_m: f32,
    /// Cut the last lower stage off with this much propellant still in it, kg, for it to fly
    /// itself back and land on (0: burn it dry). See [`super::landing`].
    pub reserve_kg: f32,
    /// Staging press closed-loop guidance takes over at (None: the second press that lights
    /// an engine, the upper stage's). An Atlas V steers its booster closed-loop from the
    /// solids' jettison on.
    pub guided_from_press: Option<usize>,
    /// Make the press that lets the clamps go this many seconds after the first, whatever
    /// the thrust (0: when the thrust is up). The Shuttle's main engines lit 6.6 s before its
    /// solid boosters, which lit with the hold-down release: alone they could never lift it.
    pub ignition_hold_s: f32,
    /// Roll over to fly the other side up this long after liftoff, s (0: never). The Shuttle
    /// climbed heads down, the orbiter under its tank, and rolled heads up at about 5:47 for
    /// the tracking stations' antennas.
    pub heads_up_s: f64,
    pub phase: AscentPhase,
    pub steering: Steering,
    /// Seconds since liftoff.
    pub elapsed_s: f64,
    /// Normal of the target orbit's plane (world, unit; follows the world's turn).
    pub plane_normal: Vec3,
    /// Pad position (world) for the downrange distance.
    pub pad: DVec3,
    /// Samples once a second from liftoff.
    pub track: Vec<AscentSample>,
    pub events: Vec<AscentEvent>,
    /// The gravity turn's planned tilt from vertical (radians) against airspeed (m/s),
    /// worked out before launch with the kick; the turn holds the flight to it.
    #[serde(skip)]
    pub turn_profile: Vec<[f32; 2]>,
    /// Guidance's own clocks (leave at their default).
    #[serde(skip)]
    pub timers: GuidanceTimers,
}

/// [`AscentGuidance`]'s clocks.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GuidanceTimers {
    solve: f32,
    sample: f64,
    /// Seconds since the last press.
    since_press: f32,
    phase_time: f32,
    /// Index of the press closed-loop guidance starts at.
    guided_from: Option<usize>,
}

impl Default for AscentGuidance {
    fn default() -> Self {
        Self {
            periapsis_m: 185_000.0,
            apoapsis_m: 185_000.0,
            cutoff_m: 0.0,
            azimuth_deg: 90.0,
            kick_deg: 1.5,
            kick_speed_ms: 0.0,
            handover_gamma_deg: 20.0,
            max_accel_g: 4.5,
            max_q_pa: 0.0,
            release_twr: 1.15,
            tower_clear_m: 130.0,
            reserve_kg: 0.0,
            guided_from_press: None,
            ignition_hold_s: 0.0,
            heads_up_s: 0.0,
            phase: AscentPhase::Prelaunch,
            steering: Steering::default(),
            elapsed_s: 0.0,
            plane_normal: Vec3::ZERO,
            pad: DVec3::ZERO,
            track: Vec::new(),
            events: Vec::new(),
            turn_profile: Vec::new(),
            timers: GuidanceTimers::default(),
        }
    }
}

impl FollowsWorldShift for AscentGuidance {
    fn follow(&mut self, s: &WorldShift) {
        self.plane_normal = (s.rotation * self.plane_normal.as_dvec3()).as_vec3();
        self.pad.follow(s);
    }
}

impl AscentGuidance {
    /// To a circular orbit `altitude_m` up, launching along `azimuth_deg`.
    pub fn circular(altitude_m: f64, azimuth_deg: f32) -> Self {
        Self {
            periapsis_m: altitude_m,
            apoapsis_m: altitude_m,
            azimuth_deg,
            ..Default::default()
        }
    }

    /// The first event named `what`.
    pub fn event(&self, what: &str) -> Option<&AscentEvent> {
        self.events.iter().find(|e| e.what == what)
    }
}

/// The press index closed-loop guidance starts at: the first press after the first one
/// that lights an engine.
pub fn guided_from(design: &RocketDesign) -> usize {
    let seq = design.sequence();
    let lights: Vec<usize> = seq
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            e.activate.iter().any(|i| {
                design
                    .slot(*i)
                    .is_some_and(|s| design.parts[s].engine.is_some())
            })
        })
        .map(|(k, _)| k)
        .collect();
    lights.get(1).copied().unwrap_or(seq.len())
}

/// Planet and frame around the rocket, as guidance sees them.
#[derive(Debug, Clone, Copy)]
pub struct Around {
    pub center: DVec3,
    pub mu: f64,
    pub radius: f64,
    /// Planet spin, rad/s (world axes).
    pub spin: DVec3,
}

pub(super) fn around(gravity: &Gravity, p: DVec3) -> Option<Around> {
    let (_, i) = engine_world::air::altitude(gravity, p);
    let b = gravity.bodies.get(i?)?;
    Some(Around {
        center: b.center,
        mu: b.mu,
        radius: b.radius,
        spin: gravity.frame_spin.as_dvec3(),
    })
}

/// Flies every rocket that has [`AscentGuidance`].
pub fn ascent_system(
    gravity: Res<Gravity>,
    mut q: Query<(
        &mut AscentGuidance,
        &mut Rocket,
        &mut VehicleControls,
        &VehicleForces,
    )>,
) {
    for (mut g, mut rocket, mut controls, forces) in &mut q {
        if !rocket.controlled {
            continue;
        }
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
        g.timers.since_press += dt as f32;
        g.timers.phase_time += dt as f32;
        let r = f.com - body.center;
        let up = r.normalize();
        let v_i = gravity.inertial_velocity(f.com, f.linear);
        // The target plane turns with the world (it is fixed among the stars).
        if body.spin != DVec3::ZERO && g.plane_normal != Vec3::ZERO {
            let w = body.spin;
            let n = g.plane_normal.as_dvec3();
            let turned = n - w.cross(n) * dt;
            g.plane_normal = turned.normalize().as_vec3();
        }
        let chosen = g.guided_from_press;
        let guided_from = *g
            .timers
            .guided_from
            .get_or_insert_with(|| chosen.unwrap_or_else(|| guided_from(&rocket.design)));
        let seq_len = rocket.design.sequence().len();
        let weight = rocket.telemetry.mass_kg * f.gravity.length();
        let phase = g.phase;
        let mut press = false;
        match phase {
            AscentPhase::Prelaunch => {
                g.pad = f.com;
                let north = north_at(up, body.spin);
                let az = (g.azimuth_deg as f64).to_radians();
                let east = north.cross(up);
                let heading = north * az.cos() + east * az.sin();
                g.plane_normal = up.cross(heading).normalize().as_vec3();
                if g.kick_deg <= 0.0 {
                    g.kick_deg = 1.5;
                }
                if g.kick_speed_ms <= 0.0 || g.turn_profile.is_empty() {
                    let (mut speed, mut profile) =
                        tune_kick(&rocket.design, guided_from, g, &body, f.com, v_i);
                    // A stack too strong to fall over to the handover angle even from the
                    // earliest kick (an Atlas V with four solids lifts off near 1.7 g) kicks
                    // harder: from 1.5° it would still climb at 60° when its booster burns out.
                    let want_tilt = (90.0 - g.handover_gamma_deg).to_radians();
                    while g.kick_speed_ms <= 0.0
                        && speed < KICK_SPEED_MIN_MS + 0.5
                        && g.kick_deg < KICK_MAX_DEG
                        && profile.last().is_some_and(|p| p[1] < want_tilt - 0.03)
                    {
                        g.kick_deg = (g.kick_deg * 1.3).min(KICK_MAX_DEG);
                        (speed, profile) =
                            tune_kick(&rocket.design, guided_from, g, &body, f.com, v_i);
                    }
                    if g.kick_speed_ms <= 0.0 {
                        g.kick_speed_ms = speed;
                    }
                    g.turn_profile = profile;
                }
                controls.throttle = 1.0;
                press = true;
                g.phase = AscentPhase::Ignition;
                g.timers.phase_time = 0.0;
            }
            AscentPhase::Ignition => {
                controls.throttle = 1.0;
                let next_has_clamp = next_press_has(rocket, PartKind::LaunchClamp);
                if rocket.clamped && next_has_clamp {
                    let held = g.ignition_hold_s > 0.0;
                    if (!held && rocket.telemetry.thrust_n >= weight * g.release_twr)
                        || (held && g.timers.phase_time >= g.ignition_hold_s)
                    {
                        press = true;
                    }
                } else if rocket.telemetry.thrust_n > weight {
                    g.phase = AscentPhase::Vertical;
                    g.timers.phase_time = 0.0;
                    g.elapsed_s = 0.0;
                    log_event(g, "liftoff", rocket, &f, &body, &gravity);
                }
                if rocket.telemetry.thrust_n <= 0.0 && g.timers.phase_time > 10.0 {
                    g.phase = AscentPhase::Failed;
                }
            }
            _ => {}
        }
        if matches!(
            g.phase,
            AscentPhase::Vertical
                | AscentPhase::Kick
                | AscentPhase::GravityTurn
                | AscentPhase::Guided
        ) {
            g.elapsed_s += dt;
            // Throttle: full, but never past the acceleration limit.
            let limit = g.max_accel_g * G0 * rocket.telemetry.mass_kg;
            let full = burning_thrust_full(rocket);
            controls.throttle = if full > 0.0 {
                (limit / full).min(1.0)
            } else {
                1.0
            };
            if rocket.next_stage <= guided_from {
                controls.throttle = controls
                    .throttle
                    .min(q_throttle(rocket.telemetry.q_pa as f64, g.max_q_pa as f64) as f32);
            }
            // The stage that hands over to closed-loop guidance stops with its reserve on
            // board; the press below drops it once its engines have wound down.
            if g.reserve_kg > 0.0
                && rocket.next_stage == guided_from
                && g.timers.since_press > 1.0
                && dropped_propellant(rocket) <= g.reserve_kg
            {
                if controls.throttle > 0.0 && g.event("main engine cut-off").is_none() {
                    log_event(g, "main engine cut-off", rocket, &f, &body, &gravity);
                }
                controls.throttle = 0.0;
            }
            // Staging, unless what is left is only the spacecraft's own engine: then the climb
            // ends on the spent stage, and the craft's engine makes up the rest at apogee. (The
            // Shuttle's tank ran dry 14 m/s short and the climb went on 90 s on the OMS,
            // dropping the tank on the way.)
            if auto_stage_due(rocket, g.timers.since_press) {
                if g.phase == AscentPhase::Guided
                    && remaining_stages(rocket, f.gravity.length()).is_empty()
                {
                    controls.throttle = 0.0;
                    g.phase = AscentPhase::Orbit;
                    log_event(g, "cut-off, propellant spent", rocket, &f, &body, &gravity);
                    rocket.steer = Steer::Manual;
                    rocket.hold = None;
                } else {
                    press = true;
                }
            }
        }
        let alt_over_pad = (f.com - g.pad).dot(up);
        let north = north_at(up, body.spin);
        let n = g.plane_normal.as_dvec3();
        // The heading the climb (kick and gravity turn) flies: along the speed still to gain,
        // so the velocity the planet's turn lends across the plane is taken out on the way up
        // (the dog-leg every launch to a tilted orbit flies). Toward 51.6° from Florida the
        // ground under the pad carries the rocket 290 m/s across its plane; flown along the
        // plane itself the booster handed the upper stage all of it, 41 km off the plane, and
        // the upper stage, steering it out, put the crew ship in 2.6° off the station's plane.
        let prograde_dir = n.cross(up).normalize();
        let downrange_dir = {
            // Across, also the drift already flown off the plane, taken back over the climb
            // still to fly (its speed still to gain at the push it has now).
            let along = target_state(g, &body).vt - v_i.dot(prograde_dir);
            let push = (rocket.telemetry.thrust_n / rocket.telemetry.mass_kg.max(1.0)) as f64;
            let rest_s = (along / push.max(5.0)).clamp(60.0, 600.0);
            let to_gain = prograde_dir * along - n * (v_i.dot(n) + r.dot(n) / rest_s);
            let h = to_gain - up * to_gain.dot(up);
            if h.length_squared() > 1.0 && h.dot(prograde_dir) > 0.0 {
                h.normalize()
            } else {
                prograde_dir
            }
        };
        let _ = north;
        match g.phase {
            AscentPhase::Vertical => {
                rocket.steer = Steer::Point {
                    direction: up.as_vec3(),
                    up: roll_ref(n, up),
                };
                let climb = f.linear.as_dvec3().dot(up);
                if alt_over_pad > g.tower_clear_m as f64 && climb >= g.kick_speed_ms as f64 {
                    g.phase = AscentPhase::Kick;
                    g.timers.phase_time = 0.0;
                    log_event(g, "pitch kick", rocket, &f, &body, &gravity);
                }
            }
            AscentPhase::Kick => {
                let k =
                    (g.kick_deg as f64).to_radians() * (g.timers.phase_time as f64 / 4.0).min(1.0);
                let dir = up * k.cos() + downrange_dir * k.sin();
                rocket.steer = Steer::Point {
                    direction: dir.as_vec3(),
                    up: roll_ref(n, dir),
                };
                // Once the path over the ground has come round to the nose, follow it.
                let air = f.linear.as_dvec3();
                let flow_angle = air.normalize_or_zero().dot(up).clamp(-1.0, 1.0).acos();
                if g.timers.phase_time > 4.0
                    && flow_angle >= (g.kick_deg as f64).to_radians() * 0.98
                {
                    g.phase = AscentPhase::GravityTurn;
                    g.timers.phase_time = 0.0;
                    log_event(g, "gravity turn", rocket, &f, &body, &gravity);
                }
            }
            AscentPhase::GravityTurn => {
                // Along the path over the ground seen in the plane, so the air meets the nose
                // head on but for the wind. The wind only puts an angle of attack on the
                // stack (3 m/s is under half a degree by max q): turning with the airflow
                // instead, the slow first half-minute let a breeze steer the whole flight,
                // and 2 m/s more or less of it moved Starship's staging from 65 to 57 km
                // and left Super Heavy short of propellant to come home.
                // Never back past the kick: the planet turning under a rising rocket
                // (Coriolis) drifts the flow off the plane, and a turn that followed it back
                // would fall the wrong way.
                //
                // The flow lags the nose a little (the engines swing to hold an unstable stack
                // straight, and the planet turns under it), so on its own the turn comes out
                // slower than planned: lean the nose a degree or so off the flow, toward the
                // planned tilt for this speed, less where the air presses harder.
                let air = f.linear.as_dvec3();
                let kick = (g.kick_deg as f64).to_radians();
                let flow = air.dot(downrange_dir).atan2(air.dot(up)).max(kick);
                let planned =
                    profile_tilt(&g.turn_profile, air.length() as f32).map_or(flow, |p| p as f64);
                let q = rocket.telemetry.q_pa as f64;
                let lean_max =
                    (3f64.to_radians() * 8_000.0 / q.max(8_000.0)).max(0.6f64.to_radians());
                let lean = (2.0 * (planned - flow)).clamp(-lean_max, lean_max);
                let tilt = (flow + lean).clamp(kick, std::f64::consts::FRAC_PI_2);
                let in_plane = up * tilt.cos() + downrange_dir * tilt.sin();
                rocket.steer = Steer::Point {
                    direction: in_plane.as_vec3(),
                    up: roll_ref(n, in_plane),
                };
                if rocket.next_stage > guided_from {
                    g.phase = AscentPhase::Guided;
                    g.timers.phase_time = 0.0;
                    g.timers.solve = 0.0;
                    log_event(g, "closed-loop guidance", rocket, &f, &body, &gravity);
                }
            }
            AscentPhase::Guided => {
                g.timers.solve -= dt as f32;
                let target = target_state(g, &body);
                let solve_now = g.timers.solve <= 0.0;
                let mut advance = true;
                if solve_now {
                    g.timers.solve = 0.5;
                    let stages = remaining_stages(rocket, f.gravity.length());
                    let s = solve_steering(&body, r, v_i, n, &stages, target, g.steering);
                    // Keep the old solution through the last seconds (a solve only gets
                    // worse as the burn time left goes to zero).
                    if !(g.steering.converged && g.steering.t_go > 0.0 && g.steering.t_go < 8.0) {
                        g.steering = s;
                        advance = false;
                    }
                }
                if advance && g.steering.converged {
                    g.steering.a += g.steering.b * dt;
                    g.steering.t_go = (g.steering.t_go - dt).max(0.0);
                }
                let fr = g.steering.a.clamp(-0.95, 0.95);
                let ft = (1.0 - fr * fr).sqrt();
                let prograde = n.cross(up).normalize();
                // Steer out of the plane back into it, both the distance off it and the drift
                // (constant push over the time to go that brings both to zero at cut-off:
                // a = -(6 z / t² + 4 ż / t)). Nulling the drift alone, a crew ship went in 74 km
                // off the station's plane; now 0.2 km, turned 0.014° from it.
                let out = v_i.dot(n);
                let off = r.dot(n);
                let accel = (rocket.telemetry.thrust_n / rocket.telemetry.mass_kg.max(1.0)) as f64;
                let t = g.steering.t_go.max(20.0);
                let want = -(6.0 * off / (t * t) + 4.0 * out / t);
                let fn_ = (want / accel.max(0.5)).clamp(-0.35, 0.35);
                let dir = (up * fr + prograde * ft + n * fn_).normalize();
                rocket.steer = Steer::Point {
                    direction: dir.as_vec3(),
                    up: roll_ref(n, dir),
                };
                // Cut-off: the orbit's energy will reach the target's once the engines have
                // wound down. Their level falls at one full throttle per spool time after the
                // cut, so from level L it takes L spools at half the thrust on average: the
                // J-2 class engine's 3 s added 11 m/s, 75 km of apoapsis, cut at the target
                // itself (flight guidance leads the cut-off by the engines' tail-off impulse
                // the same way). Throttled back to the crew's 4 g, an engine at 43 % gave
                // 12 m/s of the 29 m/s counted at full level, and the ship went in 30 m/s
                // short, 184 × 201 km for 200 × 242.
                let tail_dv: f64 = rocket
                    .parts
                    .iter()
                    .filter_map(|&i| {
                        let e = rocket.design.parts[i].engine.as_ref()?;
                        let run = &rocket.engines[i];
                        run.running.then(|| {
                            (run.thrust_n * run.level.clamp(0.0, 1.0) * 0.5 * e.spool_s.max(0.0))
                                as f64
                        })
                    })
                    .sum::<f64>()
                    / rocket.telemetry.mass_kg.max(1.0) as f64;
                let energy = v_i.length_squared() * 0.5 - body.mu / r.length();
                let after = energy + v_i.length() * tail_dv;
                if after >= target.energy && (v_i.dot(up) - target.vr).abs() < 100.0 {
                    controls.throttle = 0.0;
                    g.phase = AscentPhase::Orbit;
                    log_event(g, "orbit insertion", rocket, &f, &body, &gravity);
                    rocket.steer = Steer::Manual;
                    rocket.hold = None;
                } else if rocket.telemetry.thrust_n <= 0.0
                    && rocket.next_stage >= seq_len
                    && g.timers.since_press > 3.0
                {
                    g.phase = AscentPhase::Failed;
                    log_event(g, "out of propellant", rocket, &f, &body, &gravity);
                }
            }
            AscentPhase::Orbit | AscentPhase::Failed => {
                controls.throttle = 0.0;
            }
            _ => {}
        }
        // Heads up: the same pointing, rolled over.
        if g.heads_up_s > 0.0
            && g.elapsed_s >= g.heads_up_s
            && matches!(g.phase, AscentPhase::GravityTurn | AscentPhase::Guided)
            && let Steer::Point { up, .. } = &mut rocket.steer
        {
            *up = -*up;
        }
        if press {
            rocket.stage();
            g.timers.since_press = 0.0;
            let what = format!("stage {}", rocket.next_stage + 1);
            log_event(g, &what, rocket, &f, &body, &gravity);
        }
        // Samples once a second from liftoff.
        if g.elapsed_s > 0.0 && g.elapsed_s >= g.timers.sample {
            g.timers.sample = g.elapsed_s.floor() + 1.0;
            let s = sample(g, rocket, &f, &body, &gravity);
            g.track.push(s);
        }
    }
}

fn log_event(
    g: &mut AscentGuidance,
    what: &str,
    rocket: &Rocket,
    f: &crate::chassis::VehicleFrame,
    body: &Around,
    gravity: &Gravity,
) {
    let sample = sample(g, rocket, f, body, gravity);
    g.events.push(AscentEvent {
        what: what.into(),
        sample,
    });
}

fn sample(
    g: &AscentGuidance,
    rocket: &Rocket,
    f: &crate::chassis::VehicleFrame,
    body: &Around,
    gravity: &Gravity,
) -> AscentSample {
    let r = f.com - body.center;
    let up = r.normalize();
    let v_i = gravity.inertial_velocity(f.com, f.linear);
    let pad = (g.pad - body.center).normalize_or(up);
    let t = &rocket.telemetry;
    AscentSample {
        t: g.elapsed_s,
        altitude_m: r.length() - body.radius,
        downrange_m: pad.dot(up).clamp(-1.0, 1.0).acos() * body.radius,
        inertial_speed: v_i.length(),
        surface_speed: f.linear.length() as f64,
        flight_path_deg: (v_i.dot(up) / v_i.length().max(1e-6))
            .clamp(-1.0, 1.0)
            .asin()
            .to_degrees(),
        q_pa: t.q_pa,
        mach: t.mach,
        mass_kg: t.mass_kg,
        thrust_n: t.thrust_n,
        axial_g: t.axial_g,
        stage: rocket.next_stage,
        phase: g.phase,
    }
}

/// The roll the stack holds in every phase: body +Z square to the nose in the orbit's
/// plane, on the downrange-and-down side (heads down under the flight path, as crewed
/// launches fly). One rule from the pad to orbit, so the stack never rolls between phases,
/// and never the local vertical, which a nose pointing straight up would make meaningless.
fn roll_ref(plane_normal: DVec3, nose: DVec3) -> Vec3 {
    plane_normal.cross(nose).as_vec3()
}

/// North on the horizon at `up` (along the spin axis), or world −Z when the planet doesn't
/// turn (the space module's home frame: north is −Z).
fn north_at(up: DVec3, spin: DVec3) -> DVec3 {
    let axis = if spin.length_squared() > 0.0 {
        spin.normalize()
    } else {
        DVec3::NEG_Z
    };
    let n = axis - up * axis.dot(up);
    if n.length_squared() < 1e-9 {
        let z = DVec3::NEG_Z - up * up.z * -1.0;
        return z.normalize_or(DVec3::X);
    }
    n.normalize()
}

fn next_press_has(rocket: &Rocket, kind: PartKind) -> bool {
    rocket
        .design
        .sequence()
        .get(rocket.next_stage)
        .is_some_and(|e| {
            e.activate.iter().any(|i| {
                rocket
                    .design
                    .slot(*i)
                    .is_some_and(|s| rocket.design.parts[s].kind == kind)
            })
        })
}

/// Full-throttle thrust of the engines burning now, N.
fn burning_thrust_full(rocket: &Rocket) -> f32 {
    rocket.running_thrust_full(rocket.telemetry.pressure_pa)
}

/// The parts of this rocket the next staging press activates, and those it would drop.
fn next_press(rocket: &Rocket) -> Option<(Vec<usize>, Vec<usize>)> {
    let seq = rocket.design.sequence();
    let next = seq.get(rocket.next_stage)?;
    let d = &rocket.design;
    let slots: Vec<usize> = next
        .activate
        .iter()
        .filter_map(|i| d.slot(*i))
        .filter(|s| rocket.parts.contains(s))
        .collect();
    let mut asm = rocket.assembly.clone();
    for &s in &slots {
        asm.fire(d, s);
    }
    let kept = asm.pieces(d.root()).into_iter().next().unwrap_or_default();
    let dropped: Vec<usize> = rocket
        .parts
        .iter()
        .copied()
        .filter(|i| !kept.contains(i))
        .collect();
    Some((slots, dropped))
}

/// Main-engine propellant in what the next press would drop, kg.
fn dropped_propellant(rocket: &Rocket) -> f32 {
    let Some((_, dropped)) = next_press(rocket) else {
        return 0.0;
    };
    dropped
        .iter()
        .filter(|&&i| {
            rocket.design.parts[i]
                .tank
                .as_ref()
                .is_some_and(|t| t.propellant != super::design::Propellant::Monoprop)
        })
        .map(|&i| rocket.fuel[i])
        .sum()
}

/// Whether the next staging press is due.
fn auto_stage_due(rocket: &Rocket, since_press: f32) -> bool {
    let Some((slots, dropped)) = next_press(rocket) else {
        return false;
    };
    let d = &rocket.design;
    if slots.is_empty() {
        // Parts already gone: nothing to wait for.
        return since_press > 0.5;
    }
    let burning = |i: usize| rocket.engines[i].running && rocket.engines[i].thrust_n > 0.0;
    let drops_burning = dropped
        .iter()
        .any(|&i| d.parts[i].engine.is_some() && burning(i));
    let any_burning = rocket.parts.iter().any(|&i| burning(i));
    let drops_engines = dropped.iter().any(|&i| d.parts[i].engine.is_some());
    // A tank still feeding the engines that burn (the Shuttle's external tank) goes only
    // once they have stopped.
    let feeding = dropped
        .iter()
        .any(|&i| d.parts[i].tank.is_some() && rocket.fuel.get(i).is_some_and(|&f| f > 1.0));
    if feeding && any_burning {
        return false;
    }
    let lights = slots.iter().any(|&s| d.parts[s].engine.is_some());
    if !drops_engines && !lights {
        // A payload is let go when its flight plan says, not on the way up.
        if dropped.iter().any(|&i| d.parts[i].kind.is_payload()) {
            return false;
        }
        // Fairings, an escape tower: let go once the air is thin.
        return rocket.telemetry.q_pa < 50.0 && rocket.telemetry.altitude_m > 60_000.0;
    }
    if drops_engines {
        // Drop spent engines once none of them burns.
        !drops_burning && since_press > 0.5
    } else {
        // Light the next stage a moment after everything has burned out (or the stage
        // below has gone).
        !any_burning && since_press > 1.0
    }
}

/// The target at cut-off: radius, climb rate, horizontal speed and orbital energy.
#[derive(Debug, Clone, Copy)]
struct Target {
    radius: f64,
    vr: f64,
    vt: f64,
    energy: f64,
}

fn target_state(g: &AscentGuidance, body: &Around) -> Target {
    let rp = body.radius + g.periapsis_m;
    let ra = body.radius + g.apoapsis_m.max(g.periapsis_m);
    let a = 0.5 * (rp + ra);
    let energy = -body.mu / (2.0 * a);
    let rc = body.radius + g.cutoff_m;
    if g.cutoff_m > 0.0 && rc > rp && rc < ra {
        // On the way up from periapsis to apoapsis at radius rc: the angular momentum gives
        // the speed across, the energy the rest.
        let h = (body.mu * 2.0 * rp * ra / (rp + ra)).sqrt();
        let v2 = body.mu * (2.0 / rc - 1.0 / a);
        let vt = h / rc;
        return Target {
            radius: rc,
            vr: (v2 - vt * vt).max(0.0).sqrt(),
            vt,
            energy,
        };
    }
    let vp = (body.mu * (2.0 / rp - 1.0 / a)).sqrt();
    Target {
        radius: rp,
        vr: 0.0,
        vt: vp,
        energy,
    }
}

/// A stage still to burn, in vacuum: thrust (N), mass flow (kg/s), seconds, and its mass when
/// it lights (kg).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BurnStage {
    pub thrust_n: f64,
    pub flow_kg_s: f64,
    pub burn_s: f64,
    pub mass_kg: f64,
}

fn remaining_stages(rocket: &Rocket, g: f32) -> Vec<BurnStage> {
    let d = &rocket.design;
    let n = d.parts.len();
    let mask = rocket.mask();
    let lit: Vec<bool> = (0..n)
        .map(|i| rocket.engines[i].lit && rocket.engines[i].running)
        .collect();
    let fuel: Vec<f32> = (0..n)
        .map(|i| if mask[i] { rocket.fuel[i] } else { 0.0 })
        .collect();
    let plan = burn_plan(
        d,
        rocket.assembly.clone(),
        fuel,
        lit,
        rocket.next_stage,
        true,
        g.max(0.1),
        0.0,
    );
    stages_from(&plan)
}

/// Below this thrust over mass a stage is a spacecraft's own engine (a crew ship's 3 kN on
/// its 8 t, 0.4 m/s²), not one that flies to orbit: the ascent plans without it and those
/// after it. Planned with it, the burn to orbit counted on a 40-minute last stage, never cut
/// off and climbed to a 6 000 km apoapsis. The Shuttle's two OMS engines push its 106 t at
/// 0.5 m/s²: counted, the solver planned 300 s of them after main engine cut-off, could not
/// meet the target and stood the stack on its tail.
const ASCENT_STAGE_MIN_ACCEL: f64 = 1.0;

fn stages_from(plan: &[StageStats]) -> Vec<BurnStage> {
    plan.iter()
        .filter(|s| s.burn_time_s > 0.05 && s.thrust_n > 0.0)
        .take_while(|s| (s.thrust_n / s.mass_start_kg.max(1.0)) as f64 >= ASCENT_STAGE_MIN_ACCEL)
        .map(|s| BurnStage {
            thrust_n: s.thrust_n as f64,
            flow_kg_s: ((s.mass_start_kg - s.mass_end_kg) / s.burn_time_s) as f64,
            burn_s: s.burn_time_s as f64,
            mass_kg: s.mass_start_kg as f64,
        })
        .collect()
}

/// Plane-polar state for predictions: radius, angle, climb rate, horizontal speed, mass.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Polar {
    r: f64,
    th: f64,
    vr: f64,
    vt: f64,
    m: f64,
}

impl Polar {
    fn add(self, k: Polar, h: f64) -> Polar {
        Polar {
            r: self.r + k.r * h,
            th: self.th + k.th * h,
            vr: self.vr + k.vr * h,
            vt: self.vt + k.vt * h,
            m: self.m + k.m * h,
        }
    }
}

/// d/dt of a polar state with thrust `thrust` (N) at radial share `fr`, losing `flow`
/// (kg/s), plus an extra acceleration `drag` (m/s², radial and horizontal).
fn polar_rate(s: Polar, mu: f64, thrust: f64, fr: f64, flow: f64, drag: (f64, f64)) -> Polar {
    let fr = fr.clamp(-1.0, 1.0);
    let ft = (1.0 - fr * fr).sqrt();
    let a = thrust / s.m.max(1.0);
    Polar {
        r: s.vr,
        th: s.vt / s.r,
        vr: s.vt * s.vt / s.r - mu / (s.r * s.r) + a * fr + drag.0,
        vt: -s.vr * s.vt / s.r + a * ft + drag.1,
        m: -flow,
    }
}

fn rk4(s: Polar, h: f64, rate: impl Fn(Polar, f64) -> Polar, t: f64) -> Polar {
    let k1 = rate(s, t);
    let k2 = rate(s.add(k1, h * 0.5), t + h * 0.5);
    let k3 = rate(s.add(k2, h * 0.5), t + h * 0.5);
    let k4 = rate(s.add(k3, h), t + h);
    Polar {
        r: s.r + h / 6.0 * (k1.r + 2.0 * k2.r + 2.0 * k3.r + k4.r),
        th: s.th + h / 6.0 * (k1.th + 2.0 * k2.th + 2.0 * k3.th + k4.th),
        vr: s.vr + h / 6.0 * (k1.vr + 2.0 * k2.vr + 2.0 * k3.vr + k4.vr),
        vt: s.vt + h / 6.0 * (k1.vt + 2.0 * k2.vt + 2.0 * k3.vt + k4.vt),
        m: s.m + h / 6.0 * (k1.m + 2.0 * k2.m + 2.0 * k3.m + k4.m),
    }
}

/// Fly the rest of the burn with steering `fr = a + b·t` for `t_go` seconds through the
/// stages, in vacuum. Returns the state at cut-off (or when the propellant runs out).
fn predict(start: Polar, mu: f64, stages: &[BurnStage], a: f64, b: f64, t_go: f64) -> Polar {
    let mut s = start;
    let mut t = 0.0;
    for (k, st) in stages.iter().enumerate() {
        if t >= t_go {
            break;
        }
        if k > 0 {
            s.m = st.mass_kg;
        }
        let burn = st.burn_s.min(t_go - t);
        let steps = (burn / 2.0).ceil().max(1.0) as usize;
        let h = burn / steps as f64;
        for _ in 0..steps {
            s = rk4(
                s,
                h,
                |x, tt| polar_rate(x, mu, st.thrust_n, a + b * tt, st.flow_kg_s, (0.0, 0.0)),
                t,
            );
            t += h;
        }
    }
    s
}

/// Solve the linear-tangent steering law and burn time that meet `target` from inertial
/// state `r`, `v` (relative to the planet) in the plane with normal `n`.
fn solve_steering(
    body: &Around,
    r: DVec3,
    v: DVec3,
    n: DVec3,
    stages: &[BurnStage],
    target: Target,
    warm: Steering,
) -> Steering {
    if stages.is_empty() {
        return Steering {
            converged: false,
            ..warm
        };
    }
    let up = r.normalize();
    let prograde = n.cross(up).normalize();
    let start = Polar {
        r: r.length(),
        th: 0.0,
        vr: v.dot(up),
        vt: v.dot(prograde),
        m: stages[0].mass_kg,
    };
    let total: f64 = stages.iter().map(|s| s.burn_s).sum();
    let scale = [1_000.0, 10.0, 10.0];
    let miss = |x: [f64; 3]| -> [f64; 3] {
        let end = predict(start, body.mu, stages, x[0], x[1], x[2]);
        [
            (end.r - target.radius) / scale[0],
            (end.vr - target.vr) / scale[1],
            (end.vt - target.vt) / scale[2],
        ]
    };
    let newton = |mut x: [f64; 3]| -> ([f64; 3], [f64; 3]) {
        let mut m = miss(x);
        for _ in 0..12 {
            let norm = m.iter().map(|v| v * v).sum::<f64>().sqrt();
            if norm < 0.05 {
                break;
            }
            let steps = [1e-4, 1e-6, 0.25];
            let mut jac = [[0.0; 3]; 3];
            for j in 0..3 {
                let mut xp = x;
                xp[j] += steps[j];
                let mp = miss(xp);
                for i in 0..3 {
                    jac[i][j] = (mp[i] - m[i]) / steps[j];
                }
            }
            let Some(dx) = solve3(jac, [-m[0], -m[1], -m[2]]) else {
                break;
            };
            // Damped step: shrink until the miss gets smaller.
            let mut lambda = 1.0;
            let mut improved = false;
            for _ in 0..6 {
                let mut xn = [
                    x[0] + dx[0] * lambda,
                    x[1] + dx[1] * lambda,
                    x[2] + dx[2] * lambda,
                ];
                xn[2] = xn[2].clamp(1.0, total);
                xn[0] = xn[0].clamp(-2.0, 2.0);
                xn[1] = xn[1].clamp(-0.05, 0.05);
                let mn = miss(xn);
                if mn.iter().map(|v| v * v).sum::<f64>().sqrt() < norm {
                    x = xn;
                    m = mn;
                    improved = true;
                    break;
                }
                lambda *= 0.5;
            }
            if !improved {
                break;
            }
        }
        (x, m)
    };
    let size = |m: &[f64; 3]| m.iter().map(|v| v * v).sum::<f64>().sqrt();
    let (x, m) = if warm.t_go > 0.0 && warm.converged {
        newton([warm.a, warm.b, warm.t_go])
    } else {
        // Cold: from flying near level and the time the speed still to gain would take,
        // and from steeper starts too: a stage that pushes little more than its weight
        // (SLS's core after the boosters go, 1.06 g) has to climb hard first, and Newton's
        // method from level never finds that.
        let dv = (target.vt - start.vt).max(10.0);
        let a0 = stages[0].thrust_n / start.m;
        let t0 = (dv / a0).min(total * 0.98).max(5.0);
        let mut best = newton([0.1, -0.001, t0]);
        if size(&best.1) >= 0.05 {
            for (a, b, f) in [
                (0.3, -0.001, 0.9),
                (0.5, -0.002, 0.9),
                (0.7, -0.003, 0.9),
                (0.5, -0.001, 1.0),
                (0.9, -0.004, 0.95),
            ] {
                let tried = newton([a, b, (t0 * f).min(total * 0.98)]);
                if size(&tried.1) < size(&best.1) {
                    best = tried;
                }
            }
        }
        best
    };
    let norm = m.iter().map(|v| v * v).sum::<f64>().sqrt();
    Steering {
        a: x[0],
        b: x[1],
        t_go: x[2],
        converged: norm < 0.5,
        miss: [m[0] * scale[0], m[1] * scale[1], m[2] * scale[2]],
    }
}

fn solve3(a: [[f64; 3]; 3], b: [f64; 3]) -> Option<[f64; 3]> {
    let det = |m: [[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(a);
    if d.abs() < 1e-14 {
        return None;
    }
    let mut out = [0.0; 3];
    for (c, o) in out.iter_mut().enumerate() {
        let mut m = a;
        for r in 0..3 {
            m[r][c] = b[r];
        }
        *o = det(m) / d;
    }
    Some(out)
}

/// Throttle that holds the dynamic pressure `q` near `max_q` (Pa; 0: full throttle).
fn q_throttle(q: f64, max_q: f64) -> f64 {
    if max_q <= 0.0 {
        return 1.0;
    }
    (1.0 - 4.0 * (q / max_q - 0.9)).clamp(0.55, 1.0)
}

/// Earliest climb rate the pitch kick is tuned to start at, m/s.
const KICK_SPEED_MIN_MS: f32 = 5.0;
/// Hardest pitch kick the tuning goes to, degrees.
const KICK_MAX_DEG: f32 = 12.0;

/// Find the climb rate to start the pitch kick at that leaves the lower stages climbing at
/// the handover angle, by flying them in a quick simulation (plane-polar, standard
/// atmosphere, the design's drag) and bisecting on it. A zero-lift turn started slow falls
/// over fast, so a heavy, low thrust-to-weight rocket kicks late.
fn tune_kick(
    design: &RocketDesign,
    guided_from: usize,
    g: &AscentGuidance,
    body: &Around,
    com: DVec3,
    v_i: DVec3,
) -> (f32, Vec<[f32; 2]>) {
    let lower = lower_stages(
        design,
        guided_from,
        body.mu / (body.radius * body.radius),
        g.reserve_kg as f64,
    );
    if lower.is_empty() {
        return (30.0, Vec::new());
    }
    let r0 = (com - body.center).length();
    let up = (com - body.center).normalize();
    let n = g.plane_normal.as_dvec3();
    let prograde = n.cross(up).normalize();
    // The air turns with the planet: its speed along the plane at this radius.
    let air_rate = body.spin.dot(n);
    let start = Polar {
        r: r0,
        th: 0.0,
        vr: v_i.dot(up),
        vt: v_i.dot(prograde),
        m: lower[0].0.mass_kg,
    };
    let a_ref = a_ref(design);
    let front = 1.0;
    let kick = (g.kick_deg.max(0.1) as f64).to_radians();
    let record = std::cell::RefCell::new(Vec::new());
    let gamma_at = |kick_speed: f64, keep: bool| -> f64 {
        let mut s = start;
        let mut t = 0.0;
        let (mut started, mut kicked) = (false, false);
        for (k, (st, sl_thrust)) in lower.iter().enumerate() {
            if k > 0 {
                s.m = st.mass_kg;
            }
            // Throttled through max-Q, the stage burns longer: fly its propellant out.
            let m_end = st.mass_kg - st.flow_kg_s * st.burn_s;
            let steps = if g.max_q_pa > 0.0 {
                (3.0 * st.burn_s / 0.5).ceil() as usize
            } else {
                (st.burn_s / 0.5).ceil().max(1.0) as usize
            };
            let h_full = if g.max_q_pa > 0.0 {
                0.5
            } else {
                st.burn_s / steps as f64
            };
            for _ in 0..steps {
                if g.max_q_pa > 0.0 && s.m <= m_end + 1e-3 {
                    break;
                }
                let alt = s.r - body.radius;
                let (temp, p, rho) =
                    engine_world::air::standard_atmosphere(alt, 288.15, SEA_LEVEL_PA);
                let thrust = st.thrust_n + (sl_thrust - st.thrust_n) * (p / SEA_LEVEL_PA) as f64;
                // Air-relative velocity (the air moves with the ground).
                let (avr, avt) = (s.vr, s.vt - air_rate * s.r);
                let va = (avr * avr + avt * avt).sqrt();
                let mach = va / (1.4 * 287.05 * temp.max(1.0) as f64).sqrt();
                let dq = 0.5 * rho as f64 * va * va;
                let drag = dq * a_ref * axial_cd(mach as f32) as f64 * front / s.m.max(1.0);
                let (dr, dt_) = if va > 1e-3 {
                    (-drag * avr / va, -drag * avt / va)
                } else {
                    (0.0, 0.0)
                };
                // Vertical, then the kick, then along the airflow.
                if !started
                    && alt - (r0 - body.radius) >= g.tower_clear_m as f64
                    && avr >= kick_speed
                {
                    started = true;
                }
                let fr = if !started {
                    1.0
                } else if !kicked {
                    let along = avr / va.max(1e-3);
                    if along <= kick.cos() {
                        kicked = true;
                    }
                    kick.cos()
                } else {
                    (avr / va.max(1e-3)).min(kick.cos())
                };
                if keep && kicked {
                    record.borrow_mut().push([va as f32, avt.atan2(avr) as f32]);
                }
                let accel_cap = g.max_accel_g as f64 * G0 as f64 * s.m;
                let thrust = thrust.min(accel_cap) * q_throttle(dq, g.max_q_pa as f64);
                let flow = st.flow_kg_s * thrust / st.thrust_n.max(1.0);
                let h = if g.max_q_pa > 0.0 {
                    h_full.min((s.m - m_end) / flow.max(1e-6)).max(1e-3)
                } else {
                    h_full
                };
                s = rk4(
                    s,
                    h,
                    |x, _| polar_rate(x, body.mu, thrust, fr, flow, (dr, dt_)),
                    t,
                );
                t += h;
                if s.r < body.radius {
                    return -90.0;
                }
            }
        }
        (s.vr / (s.vr * s.vr + s.vt * s.vt).sqrt())
            .asin()
            .to_degrees()
    };
    let want = g.handover_gamma_deg as f64;
    let (mut lo, mut hi) = (KICK_SPEED_MIN_MS as f64, 600.0f64);
    // A later kick, loftier at burnout.
    for _ in 0..30 {
        let mid = 0.5 * (lo + hi);
        if gamma_at(mid, false) > want {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let speed = 0.5 * (lo + hi);
    gamma_at(speed, true);
    (speed as f32, record.into_inner())
}

/// The planned tilt at airspeed `v`, from a profile of rising speeds.
fn profile_tilt(profile: &[[f32; 2]], v: f32) -> Option<f32> {
    let first = profile.first()?;
    if v <= first[0] {
        return Some(first[1]);
    }
    for w in profile.windows(2) {
        let ([v0, a0], [v1, a1]) = (w[0], w[1]);
        if v >= v0 && v <= v1 {
            let k = if v1 > v0 { (v - v0) / (v1 - v0) } else { 0.0 };
            return Some(a0 + (a1 - a0) * k);
        }
    }
    profile.last().map(|p| p[1])
}

/// The stages that burn before closed-loop guidance takes over, each with its vacuum burn
/// numbers and its sea-level thrust.
fn lower_stages(
    design: &RocketDesign,
    guided_from: usize,
    g: f64,
    reserve_kg: f64,
) -> Vec<(BurnStage, f64)> {
    let vac = super::design::stage_stats(design, g as f32, 0.0);
    let sl = super::design::stage_stats(design, g as f32, SEA_LEVEL_PA);
    let mut out: Vec<(BurnStage, f64)> = vac
        .iter()
        .zip(&sl)
        .filter(|(v, _)| v.stage < guided_from)
        .filter(|(v, _)| v.burn_time_s > 0.05 && v.thrust_n > 0.0)
        .map(|(v, s)| {
            (
                BurnStage {
                    thrust_n: v.thrust_n as f64,
                    flow_kg_s: ((v.mass_start_kg - v.mass_end_kg) / v.burn_time_s) as f64,
                    burn_s: v.burn_time_s as f64,
                    mass_kg: v.mass_start_kg as f64,
                },
                s.thrust_n as f64,
            )
        })
        .collect();
    // Engines lit on the pad that keep burning when the next press lights more (the
    // Shuttle's main engines, lit before its boosters): stage_stats burns them one press after
    // another, but they fly together from liftoff, on the first press's mass, for as long as
    // the second burns.
    let mut k = 0;
    while k + 1 < out.len() {
        let (a, b) = (out[k].0, out[k + 1].0);
        let a_end = a.mass_kg - a.flow_kg_s * a.burn_s;
        if (a_end - b.mass_kg).abs() < 1.0 && a.burn_s > b.burn_s {
            let sl = out[k].1 + out[k + 1].1;
            out[k] = (
                BurnStage {
                    thrust_n: a.thrust_n + b.thrust_n,
                    flow_kg_s: a.flow_kg_s + b.flow_kg_s,
                    burn_s: b.burn_s,
                    mass_kg: a.mass_kg,
                },
                sl,
            );
            out.remove(k + 1);
        } else {
            k += 1;
        }
    }
    // The last of them stops with its reserve on board.
    if let Some((last, _)) = out.last_mut()
        && reserve_kg > 0.0
        && last.flow_kg_s > 0.0
    {
        last.burn_s = (last.burn_s - reserve_kg / last.flow_kg_s).max(1.0);
    }
    out
}

/// Largest cross-section of the design, m².
fn a_ref(design: &RocketDesign) -> f64 {
    design
        .parts
        .iter()
        .map(|p| {
            let r = p.radius_m.max(p.top_radius()) as f64;
            std::f64::consts::PI * r * r
        })
        .fold(0.0, f64::max)
        .max(0.01)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MU: f64 = 3.986_004_418e14;
    const R: f64 = 6_371_000.0;

    /// From a state low and slow, the solver finds a steering law that lands the predicted
    /// burn on the target radius, level, at circular speed.
    #[test]
    fn steering_solve_meets_the_target() {
        let body = Around {
            center: DVec3::ZERO,
            mu: MU,
            radius: R,
            spin: DVec3::ZERO,
        };
        let r = DVec3::new(0.0, R + 70_000.0, 0.0);
        let v = DVec3::new(2_500.0, 800.0, 0.0);
        let n = DVec3::new(0.0, 0.0, -1.0);
        // Two upper stages, Saturn V-like (S-II then S-IVB).
        let stages = [
            BurnStage {
                thrust_n: 5.1e6,
                flow_kg_s: 1_230.0,
                burn_s: 360.0,
                mass_kg: 660_000.0,
            },
            BurnStage {
                thrust_n: 1.0e6,
                flow_kg_s: 240.0,
                burn_s: 400.0,
                mass_kg: 165_000.0,
            },
        ];
        let rt = R + 190_000.0;
        let target = Target {
            radius: rt,
            vr: 0.0,
            vt: (MU / rt).sqrt(),
            energy: -MU / (2.0 * rt),
        };
        let s = solve_steering(&body, r, v, n, &stages, target, Steering::default());
        assert!(s.converged, "{s:?}");
        assert!(
            s.miss[0].abs() < 500.0 && s.miss[1].abs() < 5.0 && s.miss[2].abs() < 5.0,
            "{s:?}"
        );
        assert!(s.t_go > 300.0 && s.t_go < 760.0, "{s:?}");
    }
}
