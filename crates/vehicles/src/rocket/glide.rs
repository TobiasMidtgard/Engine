//! Winged craft that come home to a runway, as the Space Shuttle did: a [`WingSpec`] on a part
//! gives it an orbiter's aerodynamics and its landing gear, and [`GlideGuidance`] flies it
//! from the top of the air to a stop on the centreline.
//!
//! **The wing.** Carried alone (lighter than [`WingSpec::flies_below_kg`]: on a launch stack
//! the stack's own shape flies it), a winged piece's air comes from the orbiter's lift and
//! drag curves instead of the rocket's shape model: thin-wing lift with a finite-wing slope
//! and induced drag at low speed, Ackeret's supersonic slope, and modified Newtonian flow
//! over the belly in hypersonic flight (lift and drag from the share of the air that strikes
//! it: at 40° that is a lift-to-drag ratio a little over 1, as the orbiter flew). The
//! speedbrake, the gear and the drag chute add their drag. The elevons and rudder trim the
//! craft about its centre of mass (the pitching moment is taken as trimmed) and add their
//! turning to the steering, the rudder only under Mach 5, as the orbiter's did; the rest is
//! the attitude thrusters'.
//!
//! **The gear** ([`runway_gear_system`]): struts with springs and dampers, rolling tyres with
//! a cornering stiffness and a friction limit, brakes on the mains and a steerable nose wheel.
//!
//! **The guidance**, in the Shuttle's phases:
//!
//! 1. **Coast** out of the air, nose up 40°, wings level.
//! 2. **Entry** from 0.132 g of drag (the orbiter's closed-loop start): the angle of attack
//!    follows the Shuttle's schedule by Mach number (40° to Mach 12, down to about 10° by
//!    Mach 1.5); the bank rolls the lift out of the vertical to spend the right amount of
//!    energy, picked every second by a predictor that flies the rest of the entry ahead to
//!    the TAEM interface (Mach 2.5) and a bisection on the bank that ends it the TAEM range
//!    short of the runway. The bank's side follows the heading error to the runway, rolled
//!    over (a *roll reversal*) when it passes the deadband: 10.5° before the first, 17.5°
//!    after, narrowing to 10° from Mach 4 to 3.
//! 3. **TAEM** (terminal area energy management) from Mach 2.5: it turns for the heading
//!    alignment cone (the HAC, a circle the craft spirals round onto the runway's line),
//!    holds an altitude reference that runs down the steep outer glide slope's line, and
//!    opens the speedbrake to bleed off what energy it has over the reference; with too much
//!    even so it flies S-turns.
//! 4. **Approach** from the HAC's exit: down the outer glide slope (−20°, aimed 7 500 ft short
//!    of the threshold) at 300 knots on the speedbrake, the bank holding the centreline.
//! 5. **Flare**: a pull-up at 2 000 ft onto the inner glide slope (−1.5°, aimed 1 000 ft past
//!    the threshold), gear down at 300 ft, the final flare to a gentle sink.
//! 6. **Rollout**: main gear down at about 195 knots, the drag chute out and the nose lowered
//!    at 2°/s from 185 knots (the chute's moment), nose gear at about 160, nose wheel
//!    steering on the centreline, brakes under 140, the chute let go at 30, wheel stop.

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::physics::{PhysicsQueries, QueryFilter};
use engine_world::shift::{FollowsWorldShift, WorldShift};
use engine_world::{Gravity, Ground, VehicleControls};

use super::design::RocketDesign;
use super::flight::{Rocket, Steer};
use super::guidance::around;
use crate::chassis::{VehicleForces, VehicleFrame};

const G: f64 = 9.806_65;
/// Sea-level density, kg/m³ (equivalent airspeed is referred to it).
const RHO0: f64 = 1.225;
/// m/s per knot.
const KT: f64 = 0.514_444;
/// m per foot.
const FT: f64 = 0.3048;

// ---------------------------------------------------------------- the wing

/// One landing gear leg.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GearSpec {
    pub name: String,
    /// The tyre's bottom with the strut fully out, in the part's axes, m.
    pub at_m: Vec3,
    /// How far the strut can close, m.
    pub travel_m: f32,
    /// Spring and damper of the strut, N/m and N·s/m.
    pub spring_n_m: f32,
    pub damper_n_s_m: f32,
    /// Tyre radius, m (for the drawing; the ground is met at `at_m`).
    pub radius_m: f32,
    /// The nose wheel: it steers and has no brakes.
    pub nose: bool,
}

impl Default for GearSpec {
    fn default() -> Self {
        Self {
            name: "gear".into(),
            at_m: Vec3::new(0.0, 0.0, -2.0),
            travel_m: 0.4,
            spring_n_m: 1.0e6,
            damper_n_s_m: 1.5e5,
            radius_m: 0.6,
            nose: false,
        }
    }
}

/// An orbiter's wing on this part: its lift and drag, control power and landing gear.
///
/// The part's axes: the nose along +Y (the rocket's axis) and the belly toward −Z.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WingSpec {
    /// Reference area, span and mean chord, m² and m.
    pub area_m2: f32,
    pub span_m: f32,
    pub chord_m: f32,
    /// Lift slope at low speed, per radian (finite wing).
    pub lift_slope: f32,
    /// Oswald efficiency of the induced drag.
    pub oswald: f32,
    /// Drag at zero lift, low speed and hypersonic.
    pub cd0: f32,
    pub cd0_hypersonic: f32,
    /// Share of the modified-Newtonian pressure coefficient (2.0 · this) the belly feels.
    pub newtonian: f32,
    /// Drag added by the speedbrake fully open, the gear down and the drag chute's area times
    /// its drag coefficient (m²).
    pub speedbrake_cd: f32,
    pub gear_cd: f32,
    pub chute_cda_m2: f32,
    /// Control power at full deflection, as coefficients of `q·S·c` (pitch) and `q·S·b` (roll,
    /// yaw).
    pub pitch_cm: f32,
    pub roll_cl: f32,
    pub yaw_cn: f32,
    /// The wing flies the piece only when it weighs less than this, kg.
    pub flies_below_kg: f32,
    pub gear: Vec<GearSpec>,
}

impl Default for WingSpec {
    fn default() -> Self {
        // The orbiter (NASA's Shuttle Orbiter aerodynamic reference).
        Self {
            area_m2: 249.9,
            span_m: 23.79,
            chord_m: 12.06,
            lift_slope: 2.8,
            oswald: 0.8,
            cd0: 0.06,
            cd0_hypersonic: 0.05,
            newtonian: 1.1,
            speedbrake_cd: 0.07,
            gear_cd: 0.025,
            chute_cda_m2: 65.0,
            pitch_cm: 0.12,
            roll_cl: 0.02,
            yaw_cn: 0.015,
            flies_below_kg: 150_000.0,
            gear: Vec::new(),
        }
    }
}

/// How fast the speedbrake swings, the gear drops and the chute opens.
const SPEEDBRAKE_RATE: f32 = 0.2;
const GEAR_DROP_S: f32 = 6.0;
const CHUTE_OPEN_S: f32 = 3.0;

/// A wing's controls and state, on the [`Rocket`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WingRun {
    /// Speedbrake asked for and where it is, 0 to 1.
    pub speedbrake_cmd: f32,
    pub speedbrake: f32,
    /// Gear asked down, and how far down, 0 to 1 (it bears weight at 1).
    pub gear_down: bool,
    pub gear: f32,
    /// Drag chute asked out, how far open (0 to 1) and let go.
    pub chute_out: bool,
    pub chute: f32,
    pub chute_gone: bool,
    /// Brakes 0 to 1, nose wheel steering −1 to 1 (+: right).
    pub brakes: f32,
    pub nose_steer: f32,
    /// The wing is flying the piece this step.
    pub flying: bool,
    /// Angle of attack and sideslip, degrees; lift and drag, N.
    pub alpha_deg: f32,
    pub beta_deg: f32,
    pub lift_n: f32,
    pub drag_n: f32,
    /// Main and nose gear carrying weight, and each leg's compression (m).
    pub mains_down: bool,
    pub nose_down: bool,
    pub compression: Vec<f32>,
}

/// Lift and drag coefficients at angle of attack `alpha` (radians) and Mach `mach`, without
/// the speedbrake, gear or chute.
pub fn coefficients(w: &WingSpec, alpha: f32, mach: f32) -> (f32, f32) {
    let m = mach.max(0.0);
    // Linear (attached-flow) lift slope: the finite wing's below Mach 0.9, Ackeret's 4/√(M²−1)
    // above 1.2 (never above the low-speed slope), fading out by Mach 8 where the belly's
    // Newtonian flow carries everything.
    let sup = |m: f32| (4.0 / (m * m - 1.0).max(1e-3).sqrt()).min(w.lift_slope);
    let slope = if m < 0.9 {
        w.lift_slope
    } else if m < 1.2 {
        let s = (m - 0.9) / 0.3;
        w.lift_slope * (1.0 - s) + sup(1.2) * s
    } else {
        sup(m)
    } * (1.0 - ((m - 3.0) / 5.0).clamp(0.0, 1.0));
    let newton = w.newtonian * ((m - 1.0) / 3.0).clamp(0.0, 1.0);
    let (sa, ca) = alpha.sin_cos();
    let cn_newton = 2.0 * newton * sa * sa.abs();
    // Attached flow stalls past about 30°: the linear part fades into the flat plate's 1.2.
    let a_abs = alpha.abs();
    let lin = if a_abs < 0.5 {
        slope * alpha
    } else {
        let fade = ((a_abs - 0.5) / 0.3).clamp(0.0, 1.0);
        (slope * 0.5 * (1.0 - fade)
            + 1.2 * sa.abs() * fade * (1.0 - newton / w.newtonian.max(1e-3)))
            * alpha.signum()
    };
    let cl = lin * ca + cn_newton * ca;
    // Zero-lift drag: the transonic rise peaks just past Mach 1.
    let cd0 = if m < 0.85 {
        w.cd0
    } else if m < 1.1 {
        w.cd0 + (m - 0.85) / 0.25 * 0.08
    } else if m < 5.0 {
        let s = (m - 1.1) / 3.9;
        (w.cd0 + 0.08) * (1.0 - s) + w.cd0_hypersonic * s
    } else {
        w.cd0_hypersonic
    };
    // Drag due to lift: induced (1/(πeA)·CL²) at low speed, CL·tan α (the lift leaning back)
    // in supersonic flow, and the Newtonian normal force's rearward share.
    let aspect = w.span_m * w.span_m / w.area_m2.max(1.0);
    let k = 1.0 / (std::f32::consts::PI * w.oswald * aspect);
    let subsonic = (1.0 - (m - 0.8) / 0.4).clamp(0.0, 1.0);
    let cl_lin = lin * ca;
    let cd_lift = subsonic * k * cl_lin * cl_lin + (1.0 - subsonic) * (lin * sa).abs();
    let cd = cd0 + cd_lift + cn_newton.abs() * sa.abs();
    (cl, cd)
}

/// The angle of attack of the best lift to drag at `mach` (clean), radians.
pub fn best_glide_alpha(w: &WingSpec, mach: f32) -> f32 {
    (0..=50)
        .map(|k| (k as f32 * 0.5).to_radians())
        .map(|a| {
            let (cl, cd) = coefficients(w, a, mach);
            (a, cl / cd.max(1e-4))
        })
        .fold((0.0, f32::MIN), |b, x| if x.1 > b.1 { x } else { b })
        .0
}

/// The angle of attack giving lift coefficient `cl` at `mach` (bisection up to 40°), radians.
pub fn alpha_for_cl(w: &WingSpec, cl: f32, mach: f32) -> f32 {
    let (mut lo, mut hi) = (-0.1f32, 0.7f32);
    if coefficients(w, hi, mach).0 <= cl {
        return hi;
    }
    if coefficients(w, lo, mach).0 >= cl {
        return lo;
    }
    for _ in 0..24 {
        let mid = 0.5 * (lo + hi);
        if coefficients(w, mid, mach).0 < cl {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// The wing part this piece carries, if it is light enough for the wing to fly it.
pub fn wing_of(rocket: &Rocket) -> Option<usize> {
    let design = &rocket.design;
    let i = *rocket
        .parts
        .iter()
        .find(|&&i| design.parts[i].wing.is_some())?;
    let w = design.parts[i].wing.as_ref()?;
    (rocket.telemetry.mass_kg > 0.0 && rocket.telemetry.mass_kg < w.flies_below_kg).then_some(i)
}

/// The wing's belly and nose, world.
fn wing_axes(design: &RocketDesign, i: usize, f: &VehicleFrame) -> (Vec3, Vec3) {
    let r = f.rotation * design.parts[i].rotation;
    (
        (r * Vec3::NEG_Z).normalize_or(Vec3::NEG_Z),
        (r * Vec3::Y).normalize_or(Vec3::Y),
    )
}

/// The wing's air on its piece this step (called from the rocket's own forces when
/// [`wing_of`] finds one); returns the elevons' and rudder's turning capacity, N·m per body
/// axis.
pub(super) fn wing_air(
    rocket: &mut Rocket,
    i: usize,
    f: &VehicleFrame,
    forces: &mut VehicleForces,
) -> Vec3 {
    let dt = f.dt;
    let run = &mut rocket.wing;
    run.flying = true;
    run.speedbrake += (run.speedbrake_cmd.clamp(0.0, 1.0) - run.speedbrake)
        .clamp(-SPEEDBRAKE_RATE * dt, SPEEDBRAKE_RATE * dt);
    let target = if run.gear_down { 1.0 } else { 0.0 };
    run.gear += (target - run.gear).clamp(-dt / GEAR_DROP_S, dt / GEAR_DROP_S);
    if run.chute_out && !run.chute_gone {
        run.chute = (run.chute + dt / CHUTE_OPEN_S).min(1.0);
    } else if run.chute_gone {
        run.chute = 0.0;
    }
    let design = &rocket.design;
    let w = design.parts[i].wing.as_ref().expect("wing part");
    let (belly, nose) = wing_axes(design, i, f);
    let up = -belly;
    let v = f.airspeed_vector();
    let speed = v.length();
    let air = f.air;
    let q = 0.5 * air.density.max(0.0) * speed * speed;
    let mach = if air.speed_of_sound > 1.0 {
        speed / air.speed_of_sound
    } else {
        0.0
    };
    if speed < 0.5 || q < 1e-3 {
        run.alpha_deg = 0.0;
        run.beta_deg = 0.0;
        run.lift_n = 0.0;
        run.drag_n = 0.0;
        return Vec3::ZERO;
    }
    let vd = v / speed;
    let side = nose.cross(up);
    let alpha = vd.dot(belly).atan2(vd.dot(nose));
    let beta = vd.dot(side).clamp(-1.0, 1.0).asin();
    let (cl, mut cd) = coefficients(w, alpha, mach);
    cd += w.speedbrake_cd * run.speedbrake + w.gear_cd * run.gear;
    let lift_dir = (up - vd * up.dot(vd)).normalize_or(up);
    let side_dir = (side - vd * side.dot(vd)).normalize_or(side);
    let s = w.area_m2;
    let lift = q * s * cl;
    let mut drag = q * s * cd;
    if run.chute > 0.0 {
        drag += q * w.chute_cda_m2 * run.chute;
    }
    let cy = -0.6 * beta;
    let force = lift_dir * lift - vd * drag + side_dir * (q * s * cy);
    forces.add_at(force, f.com);
    // A little of the wing's damping of any turn (pitch, roll and yaw damping derivatives).
    let omega = f.angular;
    let damp = q * s * w.chord_m * w.chord_m / (2.0 * speed.max(30.0)) * 2.0;
    forces.add_torque(-omega * damp);
    run.alpha_deg = alpha.to_degrees();
    run.beta_deg = beta.to_degrees();
    run.lift_n = lift;
    run.drag_n = drag;
    // Turning capacity, body axes: pitch about the wing's side axis, roll about the nose,
    // yaw about the belly (the rudder only under Mach 5).
    let inv = f.rotation.inverse();
    let (side_b, nose_b, belly_b) = (inv * side, inv * nose, inv * belly);
    let pitch = q * s * w.chord_m * w.pitch_cm;
    let roll = q * s * w.span_m * w.roll_cl;
    let yaw = if mach < 5.0 {
        q * s * w.span_m * w.yaw_cn
    } else {
        0.0
    };
    side_b.abs() * pitch + nose_b.abs() * roll + belly_b.abs() * yaw
}

// ---------------------------------------------------------------- the gear

/// The main gear's tyres under the centre of mass with the gear down, m (for the flare).
const GEAR_BELOW_M: f64 = 4.0;

/// Rolling resistance and the brakes' and tyres' grip.
const ROLLING: f32 = 0.015;
const BRAKE_MU: f32 = 0.3;
const TYRE_MU: f32 = 0.7;
/// Cornering stiffness, N of side force per (m/s of side slip) per N of load.
const CORNERING: f32 = 0.4;
/// Nose wheel steering at full input, degrees.
const NOSE_STEER_DEG: f32 = 8.0;

/// Pushes every winged rocket's gear on the ground under it.
pub fn runway_gear_system(
    queries: Res<PhysicsQueries>,
    ground: Option<Res<Ground>>,
    mut q: Query<(Entity, &mut Rocket, &mut VehicleForces)>,
) {
    for (entity, mut rocket, mut forces) in &mut q {
        let rocket = &mut *rocket;
        let Some(i) = rocket
            .parts
            .iter()
            .copied()
            .find(|&i| rocket.design.parts[i].wing.is_some())
        else {
            continue;
        };
        let f = forces.frame;
        let dt = f.dt;
        let n = rocket.design.parts[i]
            .wing
            .as_ref()
            .map_or(0, |w| w.gear.len());
        if rocket.wing.compression.len() != n {
            rocket.wing.compression = vec![0.0; n];
        }
        rocket.wing.mains_down = false;
        rocket.wing.nose_down = false;
        if dt <= 0.0 || n == 0 || rocket.wing.gear < 0.999 {
            rocket.wing.compression.iter_mut().for_each(|c| *c = 0.0);
            continue;
        }
        let part = &rocket.design.parts[i];
        let w = part.wing.as_ref().unwrap();
        let (belly, nose) = wing_axes(&rocket.design, i, &f);
        let filter = QueryFilter::excluding(entity);
        for (k, g) in w.gear.iter().enumerate() {
            let up_part = Vec3::Z;
            // The ray starts 2 m above the strut's top, so a strut closed past its travel
            // still finds the ground under it (from the top itself the nose gear, slammed
            // shut, looked from under the runway, lost it, and the nose went through).
            const ABOVE: f32 = 2.0;
            let top = part.position + part.rotation * (g.at_m + up_part * (g.travel_m + ABOVE));
            let from = f.to_world(top);
            let reach = g.travel_m + ABOVE + 0.5;
            let last = rocket.wing.compression[k];
            // The ground's colliders, or else the world's ground query (straight down the
            // world's column, where world +Y is up).
            let found = queries
                .0
                .raycast(from, belly, reach, &filter)
                .map(|h| (h.distance, h.normal, h.point))
                .or_else(|| {
                    let s = ground.as_deref()?.0.sample(from)?;
                    if belly.y > -0.5 {
                        return None;
                    }
                    let dist = ((from.y - s.height) / (-belly.y as f64)) as f32;
                    (dist >= 0.0 && dist <= reach)
                        .then(|| (dist, s.normal, from + (belly * dist).as_dvec3()))
                });
            let Some((distance, hit_normal, hit_point)) = found else {
                rocket.wing.compression[k] = 0.0;
                continue;
            };
            let c = (g.travel_m + ABOVE - distance).max(0.0);
            rocket.wing.compression[k] = c;
            if c <= 0.0 {
                continue;
            }
            let rate = (c - last) / dt;
            // Past its travel the strut is shut: a stiff stop (the tyre and the structure).
            let stop = (c - g.travel_m).max(0.0) * g.spring_n_m * 30.0;
            let load = (g.spring_n_m * c.min(g.travel_m) + stop + g.damper_n_s_m * rate).max(0.0);
            let normal = hit_normal.normalize_or(-belly);
            let at = hit_point;
            let v = f.point_velocity(at);
            let v_t = v - normal * v.dot(normal);
            // The wheel rolls along the nose (turned by the steering on the nose wheel).
            let mut fwd = nose - normal * nose.dot(normal);
            fwd = fwd.normalize_or(nose);
            if g.nose {
                let a = (rocket.wing.nose_steer.clamp(-1.0, 1.0) * NOSE_STEER_DEG).to_radians();
                fwd = engine_core::math::Quat::from_axis_angle(normal, -a) * fwd;
            }
            let lat = normal.cross(fwd).normalize_or(Vec3::X);
            let along = v_t.dot(fwd);
            let across = v_t.dot(lat);
            let mut push_along = -along.signum() * ROLLING * load;
            if !g.nose {
                let brake = rocket.wing.brakes.clamp(0.0, 1.0) * BRAKE_MU * load;
                push_along -= along.signum() * brake;
            }
            // Near a stop the friction would chatter: let it fade with the speed.
            push_along *= (along.abs() / 0.5).min(1.0);
            let push_across = (-across * CORNERING * load).clamp(-TYRE_MU * load, TYRE_MU * load);
            let force = normal * load + fwd * push_along + lat * push_across;
            forces.add_at(force, at);
            if g.nose {
                rocket.wing.nose_down = true;
            } else {
                rocket.wing.mains_down = true;
            }
        }
    }
}

// ---------------------------------------------------------------- the guidance

/// Where a winged craft coming home is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GlidePhase {
    /// Out of the air, nose up for the entry.
    #[default]
    Coast,
    Entry,
    /// Terminal area energy management: onto the heading alignment cone and round it.
    Taem,
    /// Down the outer glide slope.
    Approach,
    /// Pull-up, inner glide slope and the final flare.
    Flare,
    /// On the runway.
    Rollout,
    Stopped,
    Failed,
}

/// One second of the way home, for charts and tests.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GlideSample {
    pub t: f64,
    /// [`GlideGuidance::clock_s`] when it was taken.
    pub clock_s: f64,
    /// Over sea level and over the runway, m.
    pub altitude_m: f64,
    pub height_m: f64,
    /// Straight-line distance over the ground to the runway's threshold, m, and what the
    /// guidance counts still to fly to its aim point.
    pub range_m: f64,
    pub to_go_m: f64,
    /// Off the runway's line (+: left of it, landing), m, and along it past the threshold
    /// (−: short of it), m.
    pub cross_m: f64,
    pub along_m: f64,
    pub speed: f64,
    pub climb: f64,
    pub mach: f32,
    pub eas_kt: f32,
    pub q_pa: f32,
    pub alpha_deg: f32,
    pub bank_deg: f32,
    /// Heading error to the runway, degrees (+: runway to the right).
    pub delta_az_deg: f32,
    pub drag_ms2: f32,
    pub g_load: f32,
    pub lift_drag: f32,
    /// Heating at a 1 m nose radius (Sutton–Graves), W/m².
    pub heat_w_m2: f64,
    pub speedbrake: f32,
    /// Altitude reference in TAEM and on the glide slopes, m (0 elsewhere).
    pub ref_m: f64,
    pub mass_kg: f32,
    pub phase: GlidePhase,
}

/// Something that happened on the way home.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GlideEvent {
    pub what: String,
    pub sample: GlideSample,
}

/// How it met the runway.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Landing {
    pub t: f64,
    /// Main gear: past the threshold and off the centreline, m; airspeed (knots equivalent)
    /// and sink rate, m/s; pitch over the runway, degrees.
    pub past_threshold_m: f64,
    pub off_centre_m: f64,
    pub eas_kt: f32,
    pub sink_ms: f32,
    pub pitch_deg: f32,
    /// Nose gear down, and the stop: past the threshold, s after the main gear.
    pub nose_eas_kt: f32,
    pub stop_past_threshold_m: f64,
    pub stop_after_s: f64,
}

/// Fly a winged craft home to a runway (see the module docs). Put it on the craft's body next
/// to its [`Rocket`] (whose piece carries a [`WingSpec`]) once its engines are done.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GlideGuidance {
    /// The mission clock, s, set by the game each step (the guidance's own `elapsed_s` counts
    /// physics steps, which time warp does not stretch); stamped on every sample.
    pub clock_s: f64,
    /// The runway's threshold (world, follows the world's shifts), its direction of landing
    /// (world, level there) and its height over sea level, m.
    pub threshold: DVec3,
    pub heading: Vec3,
    pub runway_m: f64,
    pub runway_length_m: f64,
    /// The heading alignment cone: turn round it to the left (an overhead approach from the
    /// right of the runway's line ends in a left turn), its radius at the exit and how much it
    /// grows per radian still to turn (a spiral), m. Its exit on the runway's line is
    /// `hac_exit_m` short of the threshold.
    pub hac_left: bool,
    pub hac_radius_m: f64,
    pub hac_spiral_m: f64,
    pub hac_exit_m: f64,
    /// The outer glide slope and its aim point short of the threshold, and its speed.
    pub ogs_deg: f64,
    pub ogs_aim_m: f64,
    pub ogs_keas: f64,
    /// Preflare height; inner glide slope and its aim point past the threshold.
    pub preflare_m: f64,
    pub igs_deg: f64,
    pub igs_aim_m: f64,
    pub gear_down_m: f64,
    /// Distance still to fly at the TAEM interface, m, and the speed it starts under, m/s.
    pub taem_to_go_m: f64,
    pub taem_speed: f64,
    /// The entry's angle of attack against Mach number (pairs, falling Mach).
    pub alpha_schedule: Vec<[f32; 2]>,
    pub max_bank_deg: f32,
    pub phase: GlidePhase,
    pub elapsed_s: f64,
    pub landing: Option<Landing>,
    pub reversals: u32,
    pub track: Vec<GlideSample>,
    pub events: Vec<GlideEvent>,
    #[serde(skip)]
    pub work: GlideWork,
}

/// [`GlideGuidance`]'s working state.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GlideWork {
    started: bool,
    phase_time: f64,
    sample: f64,
    next_predict: f64,
    /// Bank asked for and flown (radians, +: right wing down), and the entry's magnitude.
    pub bank: f64,
    bank_flown: f64,
    bank_mag: f64,
    bank_side: f64,
    /// The lift coefficient asked for (glide phases) and the angle of attack, radians.
    alpha: f64,
    /// Entry predictor: range to go and what it predicts, m.
    pub range_to_go_m: f64,
    pub predicted_m: f64,
    pub to_go_m: f64,
    pub ref_m: f64,
    on_hac: bool,
    last_turn: f64,
    s_turn: f64,
    flare_pulled: bool,
    pitch_hold: f64,
    peak_heat: f64,
    /// Drag felt over the standard atmosphere's, filtered (0: not measured yet).
    air_scale: f64,
    /// Angle of attack added for what the flown one lags the asked one (an integral trim).
    alpha_trim: f64,
    /// TAEM: energy height over the reference, m.
    pub energy_over_m: f64,
    /// Rollout: how long the nose wheel has been on the runway, s.
    nose_on_s: f64,
    peak_g: f32,
    gear_called: bool,
    chute_called: bool,
    sonic: bool,
}

impl Default for GlideGuidance {
    fn default() -> Self {
        Self {
            clock_s: 0.0,
            threshold: DVec3::ZERO,
            heading: Vec3::NEG_Z,
            runway_m: 0.0,
            runway_length_m: 4_572.0,
            hac_left: true,
            hac_radius_m: 14_000.0 * FT,
            hac_spiral_m: 1_200.0 * FT,
            hac_exit_m: 7.0 * 1_852.0,
            ogs_deg: 20.0,
            ogs_aim_m: 7_500.0 * FT,
            ogs_keas: 300.0,
            preflare_m: 2_000.0 * FT,
            igs_deg: 1.5,
            igs_aim_m: 1_000.0 * FT,
            gear_down_m: 300.0 * FT,
            taem_to_go_m: 52.0 * 1_852.0,
            taem_speed: 2_500.0 * FT,
            alpha_schedule: vec![
                [25.0, 40.0],
                [12.0, 40.0],
                [8.0, 33.0],
                [4.5, 22.0],
                [2.5, 12.0],
            ],
            max_bank_deg: 80.0,
            phase: GlidePhase::Coast,
            elapsed_s: 0.0,
            landing: None,
            reversals: 0,
            track: Vec::new(),
            events: Vec::new(),
            work: GlideWork::default(),
        }
    }
}

impl FollowsWorldShift for GlideGuidance {
    fn follow(&mut self, s: &WorldShift) {
        self.threshold.follow(s);
        self.heading = (s.rotation * self.heading.as_dvec3()).as_vec3();
    }
}

impl GlideGuidance {
    /// The first event named `what`.
    pub fn event(&self, what: &str) -> Option<&GlideEvent> {
        self.events.iter().find(|e| e.what == what)
    }

    /// Flying round the heading alignment cone.
    pub fn on_hac(&self) -> bool {
        self.work.on_hac
    }

    /// The entry's angle of attack at `mach`, degrees.
    pub fn scheduled_alpha(&self, mach: f32) -> f32 {
        let s = &self.alpha_schedule;
        if s.is_empty() {
            return 40.0;
        }
        if mach >= s[0][0] {
            return s[0][1];
        }
        for pair in s.windows(2) {
            let ([m0, a0], [m1, a1]) = (pair[0], pair[1]);
            if mach >= m1 {
                let t = (mach - m1) / (m0 - m1).max(1e-3);
                return a1 + (a0 - a1) * t;
            }
        }
        s[s.len() - 1][1]
    }

    /// The heading alignment cone's centre and its exit on the runway's line (world, at the
    /// runway's height).
    pub fn hac(&self, up: DVec3) -> (DVec3, DVec3) {
        let d = self.heading.as_dvec3();
        let exit = self.threshold - d * self.hac_exit_m;
        let left = up.cross(d).normalize_or(DVec3::X);
        let side = if self.hac_left { left } else { -left };
        (exit + side * self.hac_radius_m, exit)
    }
}

/// Sutton–Graves stagnation heating at a 1 m nose, W/m².
pub fn heating(density: f64, speed: f64) -> f64 {
    1.7415e-4 * density.max(0.0).sqrt() * speed.powi(3)
}

/// Where an entry is, for its predictor.
#[derive(Debug, Clone, Copy)]
pub struct EntryState {
    pub altitude_m: f64,
    pub speed: f64,
    pub gamma: f64,
    pub radius: f64,
    pub mu: f64,
    pub mass_kg: f64,
    /// The turning planet's pull up (Coriolis) at this speed, m/s²; it scales with speed.
    pub coriolis_up: f64,
    /// The air's push measured against the standard atmosphere's (drag felt over drag
    /// modelled here); the prediction's air is scaled by it.
    pub air_scale: f64,
}

/// Range over the ground flown from `e` until the speed falls under `end_speed`, with the
/// lift's vertical share `bank_cos` held and the angle of attack on `g`'s schedule (Mach from
/// a 300 m/s speed of sound). Air from the standard atmosphere.
pub fn entry_range(
    w: &WingSpec,
    g: &GlideGuidance,
    e: &EntryState,
    bank_cos: f64,
    end_speed: f64,
) -> f64 {
    let s = w.area_m2 as f64;
    let rates = |h: f64, v: f64, gamma: f64| {
        let r = e.radius + h;
        let grav = e.mu / (r * r);
        let rho = engine_world::air::standard_atmosphere(h, 288.15, 101_325.0).2 as f64
            * e.air_scale.clamp(0.2, 5.0);
        let mach = (v / 300.0) as f32;
        let a = g.scheduled_alpha(mach).to_radians();
        let (cl, cd) = coefficients(w, a, mach);
        let q = 0.5 * rho * v * v;
        let lift = q * s * cl as f64 / e.mass_kg;
        let drag = q * s * cd as f64 / e.mass_kg;
        (
            v * gamma.sin(),
            -drag - grav * gamma.sin(),
            (lift * bank_cos) / v + e.coriolis_up / e.speed.max(1.0)
                - (grav / v - v / r) * gamma.cos(),
            v * gamma.cos() * e.radius / r,
        )
    };
    let (mut h, mut v, mut gamma, mut dist) = (e.altitude_m, e.speed, e.gamma, 0.0);
    let dt = 2.0;
    for _ in 0..3_000 {
        if v < end_speed || h < 0.0 {
            break;
        }
        let (dh, dv, dg, _) = rates(h, v, gamma);
        let (hm, vm, gm) = (h + dh * dt * 0.5, v + dv * dt * 0.5, gamma + dg * dt * 0.5);
        let (dh, dv, dg, ds) = rates(hm, vm.max(1.0), gm);
        h += dh * dt;
        v += dv * dt;
        gamma += dg * dt;
        dist += ds * dt;
    }
    dist
}

/// The lift's vertical share (from `lowest` to 1) that ends the entry `range_m` on.
pub fn solve_bank(
    w: &WingSpec,
    g: &GlideGuidance,
    e: &EntryState,
    range_m: f64,
    lowest: f64,
) -> (f64, f64) {
    let end = g.taem_speed;
    let (mut lo, mut hi) = (lowest, 1.0);
    let far = entry_range(w, g, e, hi, end);
    if far <= range_m {
        return (hi, far);
    }
    let near = entry_range(w, g, e, lo, end);
    if near >= range_m {
        return (lo, near);
    }
    for _ in 0..12 {
        let mid = 0.5 * (lo + hi);
        if entry_range(w, g, e, mid, end) > range_m {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let c = 0.5 * (lo + hi);
    (c, entry_range(w, g, e, c, end))
}

/// The geometry of the way in from here: distance still to fly to the outer glide slope's
/// aim point (straight to the HAC, round it, down the final), and the point to steer for.
struct Way {
    to_go: f64,
    /// Where to point over the ground (world, flat at the craft).
    steer_to: DVec3,
    /// On the circle: its centre and radius now.
    on_hac: bool,
    centre: DVec3,
    radius: f64,
    turn_left: f64,
}

fn way_in(g: &GlideGuidance, p: DVec3, up: DVec3, on_hac: bool) -> Way {
    let d = g.heading.as_dvec3();
    let (centre, exit) = g.hac(up);
    let flat = |x: DVec3| x - up * x.dot(up);
    let final_len = g.hac_exit_m - g.ogs_aim_m;
    // Angles round the centre, in the plane: x along the runway, y to its left.
    let left = up.cross(d).normalize_or(DVec3::X);
    let ang = |x: DVec3| {
        let r = flat(x - centre);
        r.dot(left).atan2(r.dot(d))
    };
    let sense = if g.hac_left { 1.0 } else { -1.0 };
    let exit_ang = ang(exit);
    // Turn still to make from angle `a` to the exit, in the circle's own direction.
    let turn_from = |a: f64| -> f64 {
        let mut t = (exit_ang - a) * sense;
        while t < 0.0 {
            t += std::f64::consts::TAU;
        }
        while t >= std::f64::consts::TAU {
            t -= std::f64::consts::TAU;
        }
        t
    };
    let rel = flat(p - centre);
    let dist = rel.length();
    if on_hac {
        let a = ang(p);
        let turn = turn_from(a);
        let radius = g.hac_radius_m + g.hac_spiral_m * turn;
        // Aim a little round the circle ahead.
        let lead = 0.15;
        let a2 = a + lead * sense;
        let ahead = centre + (d * a2.cos() + left * a2.sin()) * radius;
        return Way {
            to_go: radius * turn + final_len,
            steer_to: ahead,
            on_hac: true,
            centre,
            radius,
            turn_left: turn,
        };
    }
    // Off the circle: the tangent point reached turning the circle's way.
    let mut best: Option<(f64, DVec3, f64)> = None;
    for k in [-1.0, 1.0] {
        // Iterate the spiral's radius at the tangent point.
        let mut radius = g.hac_radius_m + g.hac_spiral_m * std::f64::consts::PI;
        let mut q = exit;
        for _ in 0..4 {
            let r = radius.min(dist * 0.999);
            let theta = (r / dist.max(1.0)).acos();
            let base = rel.dot(left).atan2(rel.dot(d));
            let a = base + k * theta;
            q = centre + (d * a.cos() + left * a.sin()) * r;
            let turn = turn_from(a);
            radius = g.hac_radius_m + g.hac_spiral_m * turn;
        }
        let a = ang(q);
        let r_vec = flat(q - centre).normalize_or(d);
        let tangent = up.cross(r_vec) * sense;
        let to_q = flat(q - p);
        if to_q.dot(tangent) <= 0.0 {
            continue;
        }
        let turn = turn_from(a);
        let len = to_q.length() + radius * turn;
        if best.is_none_or(|b| len < b.0) {
            best = Some((len, q, turn));
        }
    }
    let (len, q, turn) = best.unwrap_or((dist + final_len, exit, 0.0));
    Way {
        to_go: len + final_len,
        steer_to: q,
        on_hac: false,
        centre,
        radius: g.hac_radius_m + g.hac_spiral_m * turn,
        turn_left: turn,
    }
}

/// Energy height (h + v²/2g) the TAEM flies to at `to_go` m still to fly, m.
fn taem_energy_reference(to_go: f64) -> f64 {
    let ogs = 20f64.to_radians().tan();
    let v = 300.0 * KT;
    let near = v * v / (2.0 * G);
    if to_go <= 30_000.0 {
        near + to_go * ogs
    } else {
        near + 30_000.0 * ogs + (to_go - 30_000.0) * 0.54
    }
}

/// The TAEM altitude reference over the runway at `to_go` m still to fly: down the outer glide
/// slope's line close in, flattening farther out (where the craft still flies supersonic).
fn taem_reference(g: &GlideGuidance, to_go: f64) -> f64 {
    let steep = g.ogs_deg.to_radians().tan();
    let knee = 30_000.0;
    if to_go <= knee {
        to_go * steep
    } else {
        knee * steep + (to_go - knee) * 0.17
    }
}

/// Steers every winged craft with [`GlideGuidance`].
pub fn glide_system(
    gravity: Res<Gravity>,
    mut q: Query<(
        &mut GlideGuidance,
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
        let Some(wi) = rocket
            .parts
            .iter()
            .copied()
            .find(|&i| rocket.design.parts[i].wing.is_some())
        else {
            continue;
        };
        let wing = rocket.design.parts[wi].wing.clone().unwrap_or_default();
        let g = &mut *g;
        let rocket = &mut *rocket;
        g.elapsed_s += dt;
        g.work.phase_time += dt;
        if !g.work.started {
            g.work.started = true;
            rocket.sas = false;
            rocket.max_rate_deg_s = rocket.max_rate_deg_s.max(5.0);
            controls.throttle = 0.0;
            g.work.alpha = 40f64.to_radians();
            log(g, "coast", rocket, &f, &body.center, body.radius, 0.0);
        }
        let r = f.com - body.center;
        let up = r.normalize();
        let alt = r.length() - body.radius;
        let height = alt - g.runway_m;
        let v = f.airspeed_vector().as_dvec3();
        let speed = v.length();
        let climb = v.dot(up);
        let vdir = v.normalize_or(-up);
        let rho = f.air.density as f64;
        let eas = speed * (rho / RHO0).sqrt();
        let mach = rocket.telemetry.mach;
        let mass = (rocket.telemetry.mass_kg as f64).max(1.0);
        let heat = heating(rho, speed);
        g.work.peak_heat = g.work.peak_heat.max(heat);
        let (belly, nose) = wing_axes(&rocket.design, wi, &f);
        let (belly, nose) = (belly.as_dvec3(), nose.as_dvec3());
        // The runway, from here.
        let d = g.heading.as_dvec3();
        let to_thr = g.threshold - f.com;
        let to_thr_flat = to_thr - up * to_thr.dot(up);
        // Over the ground, not through the air: the wind is in the air's (the orbiter stood
        // still on the runway with 3 m/s of breeze over it and never came to a stop).
        let v_ground = f.linear.as_dvec3();
        let ground_v = v_ground - up * v_ground.dot(up);
        let heading_v = ground_v.normalize_or(d);
        let left_of = up.cross(d).normalize_or(DVec3::X);
        let cross = (-to_thr).dot(left_of);
        let along_rwy = (-to_thr).dot(d);
        // Heading error to the runway (+: runway to the right).
        let bearing = to_thr_flat.normalize_or(heading_v);
        let delta_az = {
            let s = heading_v.cross(bearing).dot(up);
            -(s.atan2(heading_v.dot(bearing)))
        };
        let drag_acc = rocket.wing.drag_n as f64 / mass;
        let lift_acc = rocket.wing.lift_n as f64 / mass;
        g.work.peak_g = g.work.peak_g.max((lift_acc.hypot(drag_acc) / G) as f32);
        let mut speedbrake = rocket.wing.speedbrake_cmd as f64;
        let mut want_alpha = g.work.alpha;
        let mut want_bank = g.work.bank;
        match g.phase {
            GlidePhase::Coast => {
                want_alpha = 40f64.to_radians();
                want_bank = 0.0;
                // Closed loop from 0.132 g of drag, or sooner where the wings level would lift
                // it back out: this air thins faster above 80 km than the 1976 standard's, and
                // the orbiter levelled off at 81 km on 0.05 g, skipped up to 97 km and flew
                // 3 800 km past Florida.
                let levelling = alt < 95_000.0 && climb > -15.0 && drag_acc > 0.01 * G;
                if drag_acc >= 0.132 * G || levelling {
                    let name = if levelling {
                        format!("closed-loop entry ({:.3} g, levelling off)", drag_acc / G)
                    } else {
                        "closed-loop entry (0.132 g)".to_string()
                    };
                    enter(
                        g,
                        GlidePhase::Entry,
                        &name,
                        rocket,
                        &f,
                        &body.center,
                        body.radius,
                    );
                }
            }
            GlidePhase::Entry => {
                want_alpha = (g.scheduled_alpha(mach) as f64).to_radians();
                // The air as felt: the drag measured over what the predictor's standard
                // atmosphere gives here. Predicted in the standard air alone, the entry came
                // into Florida at Mach 8 200 km out and crossed the runway's TAEM point 70 km
                // inside it.
                {
                    let m_model = (speed / 300.0) as f32;
                    let a = g.scheduled_alpha(m_model).to_radians();
                    let (_, cd) = coefficients(&wing, a, m_model);
                    let rho_std =
                        engine_world::air::standard_atmosphere(alt, 288.15, 101_325.0).2 as f64;
                    let d_model =
                        0.5 * rho_std * speed * speed * wing.area_m2 as f64 * cd as f64 / mass;
                    if d_model > 0.3 {
                        let ratio = (drag_acc / d_model).clamp(0.3, 3.0);
                        if g.work.air_scale <= 0.0 {
                            g.work.air_scale = ratio;
                        } else {
                            g.work.air_scale += (ratio - g.work.air_scale) * (dt / 5.0).min(1.0);
                        }
                    }
                }
                if g.elapsed_s >= g.work.next_predict {
                    g.work.next_predict = g.elapsed_s + 1.0;
                    let gamma = (climb / speed.max(1.0)).clamp(-1.0, 1.0).asin();
                    let spin = gravity.frame_spin.as_dvec3();
                    let coriolis_up = (-2.0 * spin.cross(v)).dot(up);
                    let e = EntryState {
                        altitude_m: alt,
                        speed,
                        gamma,
                        radius: body.radius,
                        mu: body.mu,
                        mass_kg: mass,
                        coriolis_up,
                        air_scale: if g.work.air_scale > 0.0 {
                            g.work.air_scale
                        } else {
                            1.0
                        },
                    };
                    // Over the curve of the ground, not across the plane under the craft
                    // (5 000 km out the flat distance comes 10 % short).
                    let arc = r.angle_between(g.threshold - body.center) * body.radius;
                    let togo = (arc - g.taem_to_go_m).max(0.0);
                    let lowest = (g.max_bank_deg as f64).to_radians().cos();
                    let (c, got) = solve_bank(&wing, g, &e, togo, lowest);
                    g.work.bank_mag = c.clamp(-1.0, 1.0).acos();
                    g.work.range_to_go_m = togo;
                    g.work.predicted_m = got;
                }
                // The side: toward the runway; over the deadband, roll over.
                let deadband = {
                    let base = if g.reversals == 0 { 10.5 } else { 17.5 };
                    let m = mach as f64;
                    if m < 4.0 {
                        base + (10.0 - base) * ((4.0 - m) / 1.0).clamp(0.0, 1.0)
                    } else {
                        base
                    }
                }
                .to_radians();
                // Heading error to the heading alignment circle's centre, as the Shuttle's
                // entry guidance steered (aimed at the threshold itself, it came out of the
                // entry 30 km from the runway and 90° off it, and spent its energy turning).
                let az_hac = {
                    let (hc, _) = g.hac(up);
                    let to_c = hc - f.com;
                    let to_c = (to_c - up * to_c.dot(up)).normalize_or(heading_v);
                    let s = heading_v.cross(to_c).dot(up);
                    -(s.atan2(heading_v.dot(to_c)))
                };
                if g.work.bank_side == 0.0 {
                    g.work.bank_side = if az_hac >= 0.0 { 1.0 } else { -1.0 };
                    let name = if g.work.bank_side > 0.0 {
                        "first bank, right"
                    } else {
                        "first bank, left"
                    };
                    log(g, name, rocket, &f, &body.center, body.radius, delta_az);
                } else if az_hac * g.work.bank_side < -deadband {
                    g.work.bank_side = -g.work.bank_side;
                    g.reversals += 1;
                    let name = format!("roll reversal {}", g.reversals);
                    log(g, &name, rocket, &f, &body.center, body.radius, delta_az);
                }
                want_bank = g.work.bank_mag * g.work.bank_side;
                speedbrake = 0.0;
                // Into TAEM at 2,500 ft/s, or once close in below Mach 6: the predictor's
                // roll reversals thrash there (the bearing swings fast this near), and the
                // orbiter came out of the entry 45 km from the runway flying 80° off it.
                let close_in = g.work.range_to_go_m < 0.6 * g.taem_to_go_m && mach < 6.0;
                if speed < g.taem_speed || close_in {
                    enter(
                        g,
                        GlidePhase::Taem,
                        "TAEM interface",
                        rocket,
                        &f,
                        &body.center,
                        body.radius,
                    );
                }
            }
            GlidePhase::Taem | GlidePhase::Approach | GlidePhase::Flare => {
                let way = way_in(g, f.com, up, g.work.on_hac);
                let mut to_go = way.to_go;
                if g.phase != GlidePhase::Taem {
                    to_go = (-along_rwy - g.ogs_aim_m).max(0.0);
                }
                g.work.to_go_m = to_go;
                // ---- lateral ----
                let max_bank = match g.phase {
                    GlidePhase::Taem if way.on_hac => 60f64,
                    GlidePhase::Taem => 50.0,
                    // Down the 20° slope the wings carry only about half a g, so a 30° bank
                    // turned the orbiter at half a degree a second and it swung 800 m off the
                    // line.
                    GlidePhase::Approach => 45.0,
                    _ if height > 50.0 => 25.0,
                    _ => 8.0,
                }
                .to_radians();
                let gs = ground_v.length().max(50.0);
                if g.phase == GlidePhase::Taem && way.on_hac {
                    // Round the circle: the bank that turns at this radius, plus a correction
                    // for being off it.
                    let rel = f.com - way.centre;
                    let rel = rel - up * rel.dot(up);
                    let off = rel.length() - way.radius;
                    let out_rate = ground_v.dot(rel.normalize_or(d));
                    let sense = if g.hac_left { -1.0 } else { 1.0 };
                    let base = (gs * gs / (G * way.radius)).atan();
                    let fix = (0.002 * off + 0.04 * out_rate).clamp(-0.5, 0.5);
                    want_bank = sense * (base + fix);
                    // Past the exit the turn left wraps round to a whole circle.
                    let wrapped = g.work.last_turn < 1.0 && way.turn_left > 5.0;
                    g.work.last_turn = way.turn_left;
                    if way.turn_left < 0.02 || wrapped {
                        enter(
                            g,
                            GlidePhase::Approach,
                            "HAC exit, outer glide slope",
                            rocket,
                            &f,
                            &body.center,
                            body.radius,
                        );
                    }
                } else if g.phase == GlidePhase::Taem {
                    let to = way.steer_to - f.com;
                    let to = (to - up * to.dot(up)).normalize_or(heading_v);
                    let mut err = {
                        let s = heading_v.cross(to).dot(up);
                        -(s.atan2(heading_v.dot(to)))
                    };
                    // Facing nearly away, keep turning the way the wings already bank: the
                    // error's sign flips across 180°, and the orbiter rocked ±50° for ten
                    // minutes without turning round.
                    if err.abs() > 150f64.to_radians()
                        && g.work.bank_flown.abs() > 0.1
                        && err.signum() != g.work.bank_flown.signum()
                    {
                        err = err.abs() * g.work.bank_flown.signum();
                    }
                    want_bank = (err * 2.0).clamp(-max_bank, max_bank);
                    // S-turn away while far over the energy reference.
                    if g.work.s_turn != 0.0 {
                        want_bank =
                            g.work.s_turn * (if mach > 1.0 { 30f64 } else { 50.0 }).to_radians();
                    }
                    let rel = f.com - way.centre;
                    let rel = rel - up * rel.dot(up);
                    if rel.length() <= way.radius * 1.03 && g.work.s_turn == 0.0 {
                        g.work.on_hac = true;
                        g.work.last_turn = way.turn_left;
                        let name =
                            format!("on the HAC, {:.0}° to turn", way.turn_left.to_degrees());
                        log(g, &name, rocket, &f, &body.center, body.radius, delta_az);
                    }
                } else {
                    // Hold the runway's centreline: drift back toward it at up to 20 m/s, the
                    // sideways speed set in about 4 s by the bank that gives that push.
                    let side_v = ground_v.dot(left_of);
                    let v_want = (-cross / 12.0).clamp(-20.0, 20.0);
                    let push = (v_want - side_v) / 4.0;
                    // The bank that gives that push on the lift the wings carry now (about
                    // half a g down the 20° slope; taken as a whole g the turn came 2.5 times
                    // slow and swung 650 m past the line).
                    let lift_g = (rocket.wing.lift_n as f64 / mass / G).clamp(0.4, 2.0);
                    want_bank =
                        (-(push / (lift_g * G)).clamp(-1.0, 1.0).asin()).clamp(-max_bank, max_bank);
                }
                // ---- vertical ----
                let (h_ref, gamma_ref) = match g.phase {
                    GlidePhase::Taem => {
                        let h = taem_reference(g, to_go);
                        let slope = (taem_reference(g, to_go + 100.0) - h) / 100.0;
                        (h, -slope.atan())
                    }
                    GlidePhase::Approach => (
                        to_go * g.ogs_deg.to_radians().tan(),
                        -g.ogs_deg.to_radians(),
                    ),
                    _ => {
                        let igs = g.igs_deg.to_radians();
                        let dist = (g.igs_aim_m - along_rwy).max(0.0);
                        (dist * igs.tan(), -igs)
                    }
                };
                g.work.ref_m = h_ref;
                let gamma_now = (climb / speed.max(1.0)).clamp(-1.0, 1.0).asin();
                let mut gamma_c =
                    gamma_ref + ((h_ref - height) / gs.max(80.0) * 0.25).clamp(-0.12, 0.12);
                let mut pull = None;
                if g.phase == GlidePhase::Flare {
                    if !g.work.flare_pulled {
                        // The pull-up onto the inner glide slope: the circle that meets it in
                        // the height left, less what sinks away while the nose comes up (about
                        // 3 s). (A fixed 1.5 g, reached 4 s late, met the grass 2 km short
                        // still sinking 10 m/s.)
                        // Worked out afresh every step, so the lag eats into it only while it
                        // lasts. (With a 0.3 g floor the pull ran on past what the slope
                        // needed and levelled the orbiter 130 m over it.)
                        let room = (height - 0.7 * h_ref - 1.0 * (-climb).max(0.0)).max(15.0);
                        let a = speed * speed * (gamma_ref.cos() - gamma_now.cos()).max(0.0) / room;
                        pull = Some(a.clamp(0.03 * G, 0.9 * G) / speed.max(50.0));
                        if gamma_now >= gamma_ref - 0.005 {
                            g.work.flare_pulled = true;
                            pull = None;
                            log(
                                g,
                                "on the inner glide slope",
                                rocket,
                                &f,
                                &body.center,
                                body.radius,
                                delta_az,
                            );
                        }
                    }
                    // The final flare: the sink eased off close over the runway.
                    let wheels = height - GEAR_BELOW_M;
                    if wheels < 25.0 {
                        let sink = -(0.6 + 0.09 * wheels.max(0.0));
                        gamma_c = (sink / speed.max(50.0)).asin().max(gamma_c);
                        pull = None;
                    }
                }
                // Lift to bend the path to gamma_c in a few seconds.
                let bank_cos = g.work.bank_flown.cos().max(0.3);
                let gdot = pull.unwrap_or(((gamma_c - gamma_now) / 3.0).clamp(-0.08, 0.08));
                let n_req = (G * gamma_now.cos() + speed * gdot) / bank_cos;
                let q = 0.5 * rho * speed * speed;
                let cl = if q > 1.0 {
                    (mass * n_req / (q * wing.area_m2 as f64)) as f32
                } else {
                    1.0
                };
                want_alpha = alpha_for_cl(&wing, cl, mach) as f64;
                // Never past the supersonic limit or the tail's scrape (14.6°) near the ground.
                let a_max: f64 = if height < 50.0 { 14.0 } else { 20.0 };
                want_alpha = want_alpha.clamp(-2f64.to_radians(), a_max.to_radians());
                // Under the energy line, stretch the glide: never past the best lift to drag
                // (at 20° the orbiter came down at 150 knots and a 1:4 glide, 320 km short).
                if g.phase == GlidePhase::Taem && h_ref - height > 500.0 {
                    want_alpha = want_alpha.min(best_glide_alpha(&wing, mach) as f64);
                }
                // Trim out what the flown angle lags the asked one: in the flare the elevons
                // held it 1.5 to 3° short (1.2 g for the 1.5 g asked) and the orbiter met the
                // ground 2 km short still sinking at 47 m/s.
                let flown = (rocket.wing.alpha_deg as f64).to_radians();
                // (Slow, 0.25 /s: at 0.8 /s it wound up through every pull and push and the
                // orbiter rode the outer glide slope between 0.5 and 1.6 g.)
                g.work.alpha_trim = (g.work.alpha_trim + (want_alpha - flown) * 0.25 * dt)
                    .clamp(-4f64.to_radians(), 6f64.to_radians());
                want_alpha = (want_alpha + g.work.alpha_trim).clamp(
                    -2f64.to_radians(),
                    (a_max + if height < 50.0 { 0.0 } else { 2.0 }).to_radians(),
                );
                // ---- speed ----
                let keas = eas / KT;
                speedbrake = match g.phase {
                    GlidePhase::Taem => {
                        // Energy (as height: h + v²/2g) over the Shuttle's reference for the
                        // distance still to fly: the outer glide slope's line at 300 KEAS out to
                        // 30 km, then 0.54 m of energy height a metre, which puts the TAEM
                        // interface (2,500 ft/s at 82,000 ft, about 110 km to fly) on it. (A
                        // reference flown at 330 KEAS all the way out called the orbiter 27 km
                        // short when it was 16 km over, and it came down the glide slope 3 km
                        // high.)
                        let e_ref = taem_energy_reference(to_go);
                        let e = height + speed * speed / (2.0 * G);
                        let over = e - e_ref;
                        g.work.energy_over_m = over;
                        // Far too much energy: S-turn.
                        if over > 5_000.0
                            && to_go > 30_000.0
                            && g.work.s_turn == 0.0
                            && !g.work.on_hac
                        {
                            g.work.s_turn = if delta_az >= 0.0 { -1.0 } else { 1.0 };
                            log(g, "S-turn", rocket, &f, &body.center, body.radius, delta_az);
                        } else if g.work.s_turn != 0.0 && over < 2_000.0 {
                            g.work.s_turn = 0.0;
                        }
                        (0.3 + over / 2_000.0).clamp(0.0, if mach > 0.95 { 0.65 } else { 1.0 })
                    }
                    GlidePhase::Approach => (0.4 + 0.03 * (keas - g.ogs_keas)).clamp(0.0, 1.0),
                    _ => {
                        // From 300 knots at the preflare toward 255 at 150 m, then shut: the
                        // float down the inner glide slope and the final flare costs some 60
                        // knots, which leaves the Shuttle's 195 at the wheels. (A brake held at
                        // 0.28 met the runway at 183 knots out of lift and sinking 5 m/s; one
                        // aimed at 235 knots, at 170 and 3.8 m/s.)
                        let want_kt =
                            255.0 + (g.ogs_keas - 255.0) * (height / g.preflare_m).clamp(0.0, 1.0);
                        if height < 150.0 {
                            0.0
                        } else {
                            (0.2 + 0.02 * (keas - want_kt)).clamp(0.0, 0.5)
                        }
                    }
                };
                // ---- changes of phase ----
                // The preflare at 2,000 ft, or higher when steep or fast: once the pull onto the
                // inner glide slope would need 1.45 g (with 3 s of sink while the nose comes
                // up). (At 25° and 300 knots a pull begun at 2,000 ft met the ground short.)
                let pull_room =
                    speed * speed * ((g.igs_deg.to_radians()).cos() - gamma_now.cos()).max(0.0)
                        / (0.45 * G)
                        + 70.0
                        + 3.0 * (-climb).max(0.0);
                if g.phase == GlidePhase::Approach && (height < g.preflare_m || height < pull_room)
                {
                    enter(
                        g,
                        GlidePhase::Flare,
                        "preflare",
                        rocket,
                        &f,
                        &body.center,
                        body.radius,
                    );
                }
                if g.phase == GlidePhase::Flare && height < g.gear_down_m && !g.work.gear_called {
                    g.work.gear_called = true;
                    rocket.wing.gear_down = true;
                    log(
                        g,
                        "gear down",
                        rocket,
                        &f,
                        &body.center,
                        body.radius,
                        delta_az,
                    );
                }
                if !g.work.sonic && mach < 1.0 {
                    g.work.sonic = true;
                    log(
                        g,
                        "subsonic",
                        rocket,
                        &f,
                        &body.center,
                        body.radius,
                        delta_az,
                    );
                }
                if rocket.wing.mains_down {
                    let pitch = (nose.dot(up)).clamp(-1.0, 1.0).asin();
                    g.landing = Some(Landing {
                        t: g.elapsed_s,
                        past_threshold_m: along_rwy,
                        off_centre_m: cross,
                        eas_kt: keas as f32,
                        sink_ms: (-climb) as f32,
                        pitch_deg: pitch.to_degrees() as f32,
                        ..Default::default()
                    });
                    g.work.pitch_hold = pitch;
                    enter(
                        g,
                        GlidePhase::Rollout,
                        "main gear touchdown",
                        rocket,
                        &f,
                        &body.center,
                        body.radius,
                    );
                }
            }
            GlidePhase::Rollout => {
                speedbrake = 1.0;
                let keas = eas / KT;
                if !g.work.chute_called && keas < 185.0 {
                    g.work.chute_called = true;
                    rocket.wing.chute_out = true;
                    log(
                        g,
                        "drag chute out",
                        rocket,
                        &f,
                        &body.center,
                        body.radius,
                        0.0,
                    );
                }
                if rocket.wing.chute_out && !rocket.wing.chute_gone && keas < 30.0 {
                    rocket.wing.chute_gone = true;
                    log(
                        g,
                        "drag chute let go",
                        rocket,
                        &f,
                        &body.center,
                        body.radius,
                        0.0,
                    );
                }
                g.work.nose_on_s = if rocket.wing.nose_down {
                    g.work.nose_on_s + dt
                } else {
                    0.0
                };
                if rocket.wing.nose_down
                    && let Some(l) = g.landing.as_mut()
                    && l.nose_eas_kt == 0.0
                {
                    l.nose_eas_kt = keas as f32;
                    log(
                        g,
                        "nose gear touchdown",
                        rocket,
                        &f,
                        &body.center,
                        body.radius,
                        0.0,
                    );
                }
                // The elevons hold the nose until its wheel has stayed down a second (let go at
                // the first touch, the nose bounced, came down unheld and slammed shut).
                if g.work.nose_on_s > 1.0 {
                    rocket.steer = Steer::Free;
                    if keas < 140.0 {
                        rocket.wing.brakes = 0.6;
                    }
                    let side_v = ground_v.dot(left_of);
                    rocket.wing.nose_steer = (0.08 * cross + 0.5 * side_v).clamp(-1.0, 1.0) as f32;
                } else {
                    // Derotate at 2°/s from 185 knots.
                    if keas < 185.0 {
                        g.work.pitch_hold = (g.work.pitch_hold - 2f64.to_radians() * dt).max(-0.02);
                    }
                    let flat_d = (d - up * d.dot(up)).normalize_or(d);
                    let dir = flat_d * g.work.pitch_hold.cos() + up * g.work.pitch_hold.sin();
                    let top = up * g.work.pitch_hold.cos() - flat_d * g.work.pitch_hold.sin();
                    rocket.steer = Steer::Point {
                        direction: dir.as_vec3(),
                        up: top.as_vec3(),
                    };
                }
                if ground_v.length() < 0.3 && rocket.wing.nose_down {
                    if let Some(l) = g.landing.as_mut() {
                        l.stop_past_threshold_m = along_rwy;
                        l.stop_after_s = g.elapsed_s - l.t;
                    }
                    rocket.wing.brakes = 1.0;
                    enter(
                        g,
                        GlidePhase::Stopped,
                        "wheel stop",
                        rocket,
                        &f,
                        &body.center,
                        body.radius,
                    );
                }
            }
            GlidePhase::Stopped | GlidePhase::Failed => {
                rocket.wing.brakes = 1.0;
                rocket.steer = Steer::Free;
            }
        }
        let stuck = speed < 20.0 && g.elapsed_s > 60.0;
        if (height < -5.0 || stuck)
            && !matches!(
                g.phase,
                GlidePhase::Rollout | GlidePhase::Stopped | GlidePhase::Failed
            )
        {
            enter(
                g,
                GlidePhase::Failed,
                "hit the ground short",
                rocket,
                &f,
                &body.center,
                body.radius,
            );
        }
        // Rolled off the runway, or never came to a stop: three minutes after the wheels.
        if g.phase == GlidePhase::Rollout
            && g.landing
                .as_ref()
                .is_some_and(|l| g.elapsed_s - l.t > 180.0)
        {
            enter(
                g,
                GlidePhase::Failed,
                "never stopped on the runway",
                rocket,
                &f,
                &body.center,
                body.radius,
            );
        }
        // Fly the attitude: the bank rolled toward the asked one at 5°/s, the angle of attack
        // at 2°/s.
        if !matches!(
            g.phase,
            GlidePhase::Rollout | GlidePhase::Stopped | GlidePhase::Failed
        ) {
            let rate = if matches!(g.phase, GlidePhase::Coast | GlidePhase::Entry) {
                5f64.to_radians()
            } else {
                12f64.to_radians()
            };
            // The orbiter rolled at up to 5°/s in entry and faster low down.
            rocket.max_rate_deg_s = if matches!(g.phase, GlidePhase::Coast | GlidePhase::Entry) {
                5.0
            } else {
                10.0
            };
            g.work.bank_flown += (want_bank - g.work.bank_flown).clamp(-rate * dt, rate * dt);
            g.work.bank = want_bank;
            let arate = if g.phase == GlidePhase::Flare {
                4f64
            } else {
                2.0
            }
            .to_radians();
            g.work.alpha += (want_alpha - g.work.alpha).clamp(-arate * dt, arate * dt);
            let (nose_w, top_w) = attitude(vdir, up, g.work.alpha, g.work.bank_flown);
            rocket.steer = Steer::Point {
                direction: nose_w.as_vec3(),
                up: top_w.as_vec3(),
            };
        }
        rocket.wing.speedbrake_cmd = speedbrake as f32;
        let _ = belly;
        // Samples once a second.
        if g.elapsed_s >= g.work.sample {
            g.work.sample = g.elapsed_s + 1.0;
            let s = sample(g, rocket, &f, &body.center, body.radius, delta_az);
            g.track.push(s);
        }
    }
}

/// The craft's nose and top (−belly) for flying at angle of attack `alpha` and bank `bank`
/// (+: right wing down) along `vdir`.
pub fn attitude(vdir: DVec3, up: DVec3, alpha: f64, bank: f64) -> (DVec3, DVec3) {
    let l0 = (up - vdir * up.dot(vdir)).normalize_or(up);
    // Forward × up is the right wing's side (up × forward, the left's, banked the orbiter
    // away from every turn it asked for).
    let right = vdir.cross(l0);
    let lift = l0 * bank.cos() + right * bank.sin();
    let nose = vdir * alpha.cos() + lift * alpha.sin();
    let top = lift * alpha.cos() - vdir * alpha.sin();
    (nose, top)
}

fn sample(
    g: &GlideGuidance,
    rocket: &Rocket,
    f: &VehicleFrame,
    center: &DVec3,
    radius: f64,
    delta_az: f64,
) -> GlideSample {
    let r = f.com - *center;
    let up = r.normalize();
    let alt = r.length() - radius;
    let v = f.airspeed_vector().as_dvec3();
    let speed = v.length();
    let rho = f.air.density as f64;
    let to_thr = g.threshold - f.com;
    let flat = to_thr - up * to_thr.dot(up);
    let d = g.heading.as_dvec3();
    let left_of = up.cross(d).normalize_or(DVec3::X);
    let mass = (rocket.telemetry.mass_kg as f64).max(1.0);
    let drag = rocket.wing.drag_n as f64 / mass;
    let lift = rocket.wing.lift_n as f64 / mass;
    GlideSample {
        t: g.elapsed_s,
        clock_s: g.clock_s,
        altitude_m: alt,
        height_m: alt - g.runway_m,
        range_m: flat.length(),
        to_go_m: g.work.to_go_m,
        cross_m: (-to_thr).dot(left_of),
        along_m: (-to_thr).dot(d),
        speed,
        climb: v.dot(up),
        mach: rocket.telemetry.mach,
        eas_kt: (speed * (rho / RHO0).sqrt() / KT) as f32,
        q_pa: rocket.telemetry.q_pa,
        alpha_deg: rocket.wing.alpha_deg,
        bank_deg: g.work.bank_flown.to_degrees() as f32,
        delta_az_deg: delta_az.to_degrees() as f32,
        drag_ms2: drag as f32,
        g_load: (lift.hypot(drag) / G) as f32,
        lift_drag: if drag > 1e-4 {
            (lift / drag) as f32
        } else {
            0.0
        },
        heat_w_m2: heating(rho, speed),
        speedbrake: rocket.wing.speedbrake,
        ref_m: g.work.ref_m,
        mass_kg: rocket.telemetry.mass_kg,
        phase: g.phase,
    }
}

fn log(
    g: &mut GlideGuidance,
    what: &str,
    rocket: &Rocket,
    f: &VehicleFrame,
    center: &DVec3,
    radius: f64,
    delta_az: f64,
) {
    let sample = sample(g, rocket, f, center, radius, delta_az);
    g.events.push(GlideEvent {
        what: what.into(),
        sample,
    });
}

fn enter(
    g: &mut GlideGuidance,
    phase: GlidePhase,
    what: &str,
    rocket: &Rocket,
    f: &VehicleFrame,
    center: &DVec3,
    radius: f64,
) {
    if g.phase == phase {
        return;
    }
    g.phase = phase;
    g.work.phase_time = 0.0;
    log(g, what, rocket, f, center, radius, 0.0);
}

impl GlideGuidance {
    /// The hottest and hardest moments so far: heating (W/m² at a 1 m nose) and g.
    pub fn peaks(&self) -> (f64, f32) {
        (self.work.peak_heat, self.work.peak_g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbiter_lift_to_drag_matches_the_shuttle() {
        let w = WingSpec::default();
        // Hypersonic at 40°: a little over 1.
        let (cl, cd) = coefficients(&w, 40f32.to_radians(), 20.0);
        let ld = cl / cd;
        assert!(
            (0.9..1.3).contains(&ld),
            "hypersonic L/D {ld} (CL {cl} CD {cd})"
        );
        // Subsonic, clean: best about 4.5 to 5.
        let best = (0..30)
            .map(|a| {
                let (cl, cd) = coefficients(&w, (a as f32).to_radians(), 0.4);
                cl / cd
            })
            .fold(0.0f32, f32::max);
        assert!((4.0..5.5).contains(&best), "subsonic best L/D {best}");
        // Supersonic at Mach 2.5, 10°: about 2.
        let (cl, cd) = coefficients(&w, 10f32.to_radians(), 2.5);
        assert!((1.5..2.6).contains(&(cl / cd)), "Mach 2.5 L/D {}", cl / cd);
    }

    #[test]
    fn alpha_for_cl_inverts_the_lift_curve() {
        let w = WingSpec::default();
        let a = alpha_for_cl(&w, 0.5, 0.4);
        let (cl, _) = coefficients(&w, a, 0.4);
        assert!((cl - 0.5).abs() < 1e-3);
    }

    #[test]
    fn attitude_puts_the_nose_above_the_flight_path() {
        let v = DVec3::X;
        let up = DVec3::Y;
        let (nose, top) = attitude(v, up, 40f64.to_radians(), 0.0);
        assert!((nose.dot(up) - 40f64.to_radians().sin()).abs() < 1e-9);
        assert!(top.dot(up) > 0.7);
        // Banked right: the lift leans right (toward +Z, flying along +X with +Y up; flying
        // north, −Z, the right is east, +X).
        let (_, top) = attitude(v, up, 0.0, 30f64.to_radians());
        assert!(top.dot(DVec3::Z) > 0.4, "{top:?}");
        let (_, top) = attitude(DVec3::NEG_Z, up, 0.0, 30f64.to_radians());
        assert!(top.dot(DVec3::X) > 0.4, "{top:?}");
    }
}
