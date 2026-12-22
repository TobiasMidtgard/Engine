//! Bring a booster home and stand it on its legs: [`LandingGuidance`] flies a stage that has
//! been dropped with propellant still in it back to a pad, the way Falcon 9's first stage
//! returns to its launch site.
//!
//! The flight, in order:
//!
//! 1. **Flip.** Cold-gas thrusters turn the stage round until its engines face the way it
//!    is going.
//! 2. **Boostback.** A few engines of the cluster burn flat against the downrange speed
//!    until the stage's fall, as predicted, ends on the pad. The burn finishes on one
//!    engine at low throttle, so the cut can be made to a few hundred metres.
//! 3. **Coast.** The fins swing out; the stage turns engines-first to where the air will
//!    come from and goes over the top.
//! 4. **Entry burn.** Falling back into the air, engines burn against the fall to take the
//!    worst of the speed off before the air thickens.
//! 5. **Glide.** The stage falls tail first on its fins. Leaning the body into the airflow
//!    gives lift, and guidance leans it so the predicted touchdown slides onto the pad.
//! 6. **Landing burn (the hoverslam).** One engine at its lowest throttle still pushes harder
//!    than the nearly empty stage weighs, so it cannot hover: the burn starts at the one
//!    height from which a steady deceleration reaches zero speed at zero height
//!    ([`stopping_distance`]), and the throttle closes the loop on the way down. The legs
//!    swing down in the last seconds, and the engine cuts as the feet touch.
//!
//! Everything steers on one prediction ([`predict`]): the rest of the flight flown ahead in
//! time by the same rules, in the planet's turning frame, with the standard atmosphere and
//! the stage's drag. Where the prediction ends is where the stage will stand; boostback and
//! glide both work to put that point on the pad.

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::shift::{FollowsWorldShift, WorldShift};
use engine_world::{Gravity, VehicleControls, WindField};

use super::design::SEA_LEVEL_PA;
use super::flight::{Rocket, Steer, blunt_cd, fin_lift_slope};
use super::guidance::{Around, around};
use crate::chassis::VehicleForces;

/// Where a landing is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LandingPhase {
    /// Just dropped: drifting clear of the stage above.
    #[default]
    Separation,
    Flip,
    Boostback,
    Coast,
    EntryBurn,
    Glide,
    LandingBurn,
    Landed,
    /// Hit the ground hard, fell over or ran dry on the way.
    Failed,
}

/// One second of the way home, for charts and tests.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LandingSample {
    /// Seconds since the stage was dropped.
    pub t: f64,
    /// Height of the feet over the pad, m.
    pub height_m: f64,
    /// Altitude over sea level, m.
    pub altitude_m: f64,
    /// Distance along the ground to the pad, m.
    pub range_m: f64,
    /// Speed over the ground, and its upward part, m/s.
    pub speed: f64,
    pub climb: f64,
    pub q_pa: f32,
    pub mach: f32,
    pub mass_kg: f32,
    pub thrust_n: f32,
    /// What the stage feels along its axis, g.
    pub axial_g: f32,
    pub throttle: f32,
    /// Lean of the axis from straight up, degrees.
    pub tilt_deg: f32,
    /// Where the prediction says it will stand, from the pad, m.
    pub predicted_miss_m: f64,
    pub phase: LandingPhase,
}

/// Something that happened on the way home.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LandingEvent {
    pub what: String,
    pub sample: LandingSample,
}

/// How a stage touched down.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Touchdown {
    /// Seconds since the stage was dropped.
    pub t: f64,
    /// Sink rate and speed across the ground as the feet met the pad, m/s.
    pub sink_ms: f64,
    pub slide_ms: f64,
    /// Lean from straight up, degrees.
    pub tilt_deg: f32,
    /// From the pad's centre to the stage's axis, m.
    pub miss_m: f64,
    /// Main propellant left, kg.
    pub propellant_kg: f32,
}

/// Fly a dropped stage back to `target` and land it on its legs (see the module docs). Put
/// it on the stage's body next to its [`Rocket`]; it writes `Rocket::steer`, the throttle, the
/// nozzles that burn, the fins and the legs.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LandingGuidance {
    /// The middle of the pad's surface (world; follows the world's shifts).
    pub target: DVec3,
    /// Nozzles of the cluster that burn for the boostback, the entry and the landing.
    pub boostback_nozzles: u32,
    /// Throttle the boostback engines already burn at through the flip, once the nose is
    /// past side-on (0: dark until it faces the way). Super Heavy flips on its gimballing
    /// engines, in seconds rather than the half-minute its thrusters would take.
    pub flip_throttle: f32,
    pub entry_nozzles: u32,
    pub landing_nozzles: u32,
    /// More nozzles the landing burn starts on (0: none), handing over to
    /// `landing_nozzles` once those alone can stop the stage in the height left: Super
    /// Heavy lights its inner 13 and finishes on the centre 3.
    pub landing_heavy_nozzles: u32,
    /// Caught, not landed: the height (body axes, m) of the hardpoints that come to rest on
    /// a tower's arms, `target` being the middle between the arms at their top. None: the
    /// stage stands on its legs or its engines.
    pub catch_pins_y: Option<f32>,
    /// The entry burn starts falling through this altitude, m …
    pub entry_start_m: f64,
    /// … at this throttle, and takes this much speed off, m/s.
    pub entry_throttle: f32,
    pub entry_dv_ms: f64,
    /// Throttle the landing burn is planned at (between the engine's lowest and full, so
    /// the loop can both ease off and push harder).
    pub landing_throttle: f32,
    /// Sink rate to meet the pad with, m/s.
    pub touchdown_ms: f64,
    /// Most the body leans into the airflow to glide, degrees.
    pub glide_lean_deg: f32,
    /// Most the landing burn leans from its path to slide onto the pad, degrees.
    pub burn_lean_deg: f32,
    pub phase: LandingPhase,
    /// Seconds since the stage was dropped.
    pub elapsed_s: f64,
    /// Where the prediction says the stage will stand, from the pad, m.
    pub predicted_miss_m: f64,
    pub touchdown: Option<Touchdown>,
    pub track: Vec<LandingSample>,
    pub events: Vec<LandingEvent>,
    /// Guidance's own working state (leave at its default).
    #[serde(skip)]
    pub work: LandingWork,
}

/// [`LandingGuidance`]'s working state.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LandingWork {
    phase_time: f32,
    sample: f64,
    /// Seconds until the next prediction.
    predict: f32,
    /// The last prediction: where it ends from the pad (world axes, m), the air's velocity
    /// there relative to the stage at the entry burn's start, and seconds to go.
    miss: DVec3,
    entry_velocity: DVec3,
    t_go: f64,
    /// Boostback: the way it pushes (world, flat), how far the touchdown moves per m/s of it
    /// (s), the speed pushed since the last prediction and whether it is on its last engine.
    push: Vec3,
    reach_s: f64,
    pushed_ms: f64,
    trimming: bool,
    /// Entry: speed taken off so far, m/s.
    entry_done_ms: f64,
    entry_over: bool,
    /// A heading square to the nose to hold the roll on (world).
    roll: Vec3,
    /// Glide: the lean now (world, the nose's offset from head-on into the air).
    lean: Vec3,
    /// Landing burn: the throttle asked for last.
    throttle: f32,
    /// Landed: seconds at rest.
    still: f32,
    /// The landing burn is still on its bigger set of nozzles.
    heavy: bool,
    started: bool,
}

impl Default for LandingGuidance {
    fn default() -> Self {
        Self {
            target: DVec3::ZERO,
            boostback_nozzles: 3,
            flip_throttle: 0.0,
            entry_nozzles: 3,
            landing_nozzles: 1,
            landing_heavy_nozzles: 0,
            catch_pins_y: None,
            entry_start_m: 62_000.0,
            entry_throttle: 0.5,
            entry_dv_ms: 450.0,
            landing_throttle: 0.7,
            touchdown_ms: 1.5,
            glide_lean_deg: 12.0,
            burn_lean_deg: 14.0,
            phase: LandingPhase::Separation,
            elapsed_s: 0.0,
            predicted_miss_m: 0.0,
            touchdown: None,
            track: Vec::new(),
            events: Vec::new(),
            work: LandingWork::default(),
        }
    }
}

impl FollowsWorldShift for LandingGuidance {
    fn follow(&mut self, s: &WorldShift) {
        self.target.follow(s);
        let turn = |v: &mut Vec3| *v = (s.rotation * v.as_dvec3()).as_vec3();
        turn(&mut self.work.push);
        turn(&mut self.work.roll);
        turn(&mut self.work.lean);
        self.work.miss = s.rotation * self.work.miss;
        self.work.entry_velocity = s.rotation * self.work.entry_velocity;
    }
}

impl LandingGuidance {
    /// Home to the pad whose surface's middle is at `target` (world).
    pub fn home(target: DVec3) -> Self {
        Self {
            target,
            ..Default::default()
        }
    }

    /// The first event named `what`.
    pub fn event(&self, what: &str) -> Option<&LandingEvent> {
        self.events.iter().find(|e| e.what == what)
    }
}

/// What the prediction needs to know about the stage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageModel {
    /// Reference area of its drag, m².
    pub area_m2: f64,
    /// The whole cluster at full throttle: thrust in vacuum and at sea level, N, and
    /// propellant flow, kg/s.
    pub thrust_vac_n: f64,
    pub thrust_sl_n: f64,
    pub flow_kg_s: f64,
    pub nozzles: u32,
    pub throttle_min: f64,
    /// Seconds from lighting to full thrust.
    pub spool_s: f64,
    /// Mass with no main propellant left, kg.
    pub empty_kg: f64,
    /// From the centre of mass down to the feet, m.
    pub feet_m: f64,
}

impl StageModel {
    /// The stage as it is now.
    pub fn of(rocket: &Rocket, com_local: Vec3) -> Self {
        let d = &rocket.design;
        let mut m = StageModel {
            area_m2: 0.01,
            thrust_vac_n: 0.0,
            thrust_sl_n: 0.0,
            flow_kg_s: 0.0,
            nozzles: 1,
            throttle_min: 0.4,
            spool_s: 1.5,
            empty_kg: 0.0,
            feet_m: 0.0,
        };
        let mut lowest = f32::MAX;
        for &i in &rocket.parts {
            let p = &d.parts[i];
            let r = p.radius_m.max(p.top_radius()) as f64;
            m.area_m2 = m.area_m2.max(std::f64::consts::PI * r * r);
            m.empty_kg += p.dry_mass_kg as f64;
            match &p.tank {
                Some(t) if t.propellant == super::design::Propellant::Monoprop => {
                    m.empty_kg += rocket.fuel[i] as f64;
                }
                _ => {}
            }
            if let Some(e) = &p.engine {
                m.thrust_vac_n += e.thrust_vac_n as f64;
                m.thrust_sl_n += e.thrust_at(SEA_LEVEL_PA) as f64;
                m.flow_kg_s += e.mass_flow() as f64;
                m.nozzles = m.nozzles.max(e.nozzle_count());
                m.throttle_min = e.throttle_min as f64;
                m.spool_s = e.spool_s as f64;
            }
            if !matches!(
                p.kind,
                super::design::PartKind::Fin | super::design::PartKind::Legs
            ) {
                lowest = lowest.min(p.position.y - 0.5 * p.length_m);
            }
        }
        for (at, _) in rocket.feet(true) {
            lowest = lowest.min(at.y);
        }
        if lowest < f32::MAX {
            m.feet_m = (com_local.y - lowest) as f64;
        }
        m
    }

    /// Thrust (N) and propellant flow (kg/s) of `nozzles` of the cluster at `throttle`, at
    /// ambient pressure `pressure_pa`.
    pub fn thrust(&self, nozzles: u32, throttle: f64, pressure_pa: f64) -> (f64, f64) {
        let share = nozzles.min(self.nozzles) as f64 / self.nozzles.max(1) as f64;
        let full = (self.thrust_vac_n
            + (self.thrust_sl_n - self.thrust_vac_n) * pressure_pa / SEA_LEVEL_PA as f64)
            .max(0.0);
        (full * share * throttle, self.flow_kg_s * share * throttle)
    }
}

/// The plan a prediction flies: what a [`LandingGuidance`] is set to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LandingPlan {
    pub entry_nozzles: u32,
    pub entry_start_m: f64,
    pub entry_throttle: f64,
    /// Speed the entry burn still has to take off, m/s (0: done).
    pub entry_left_ms: f64,
    /// The entry burn is running now.
    pub entry_on: bool,
    pub landing_nozzles: u32,
    pub landing_throttle: f64,
    /// The landing burn is running now.
    pub landing_on: bool,
    pub touchdown_ms: f64,
    /// The wind, world axes, m/s: the prediction blows it through the lower air (under
    /// [`WIND_TOP_M`], where the weather has it), so a stage still high up already aims off
    /// for the drift it will meet coming down.
    pub wind: DVec3,
}

/// Height the weather's wind reaches to, m (as `engine_world`'s air has it).
pub const WIND_TOP_M: f64 = 20_000.0;

/// Where a prediction ends.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Predicted {
    /// From the planet's centre, world axes, m.
    pub end: DVec3,
    /// Seconds from now.
    pub t: f64,
    /// Speed at the end, m/s (the landing burn's residual, or the impact speed).
    pub speed: f64,
    pub mass_kg: f64,
    /// Velocity as the entry burn starts (zero when it is past), and the altitude and time
    /// the entry and landing burns start at (from now).
    pub entry_velocity: DVec3,
    pub entry_at_s: f64,
    pub landing_at_s: f64,
    pub landing_height_m: f64,
    pub landing_speed: f64,
    /// Highest point on the way, m over sea level, and the hardest the air presses, Pa.
    pub apogee_m: f64,
    pub max_q_pa: f64,
}

/// Air at an altitude over sea level: density (kg/m³), pressure (Pa), speed of sound (m/s).
fn air(alt_m: f64) -> (f64, f64, f64) {
    if alt_m > 150_000.0 {
        return (0.0, 0.0, 300.0);
    }
    let (t, p, rho) = engine_world::air::standard_atmosphere(alt_m, 288.15, SEA_LEVEL_PA);
    (
        rho as f64,
        p as f64,
        (1.4 * 287.05 * t.max(1.0) as f64).sqrt(),
    )
}

/// Drag of a stage falling tail first, N per kg·m/s… as an acceleration's size for a body of
/// `mass` at `speed` in air of `rho`: ½ρv²·Cd·A / m.
fn drag_accel(model: &StageModel, rho: f64, sound: f64, speed: f64, mass: f64) -> f64 {
    let mach = (speed / sound.max(1.0)) as f32;
    0.5 * rho * speed * speed * blunt_cd(mach) as f64 * model.area_m2 / mass.max(1.0)
}

/// Height a landing burn needs: from sink rate `sink` (m/s, down positive) to
/// `touchdown_ms` at a steady thrust acceleration `thrust_accel` (m/s²) against gravity `g`,
/// with drag now giving `drag` (m/s²). The suicide-burn height v²/2a, with the engine's
/// spool-up flown at the old speed, and a third of today's drag counted on average (drag
/// falls with the square of a speed that falls about evenly).
pub fn stopping_distance(
    sink: f64,
    touchdown_ms: f64,
    thrust_accel: f64,
    g: f64,
    drag: f64,
    spool_s: f64,
) -> f64 {
    let a = (thrust_accel - g + drag / 3.0).max(0.1);
    (sink * sink - touchdown_ms * touchdown_ms).max(0.0) / (2.0 * a) + sink * spool_s * 0.5
}

/// Thrust acceleration (m/s², along the path, against the fall) the landing burn asks for
/// with the feet `height` over the pad, sinking at `sink`: what brings the sink rate to
/// `touchdown_ms` exactly at the pad, less what drag gives. The height counts as what it
/// will be [`THROTTLE_LAG_S`] from now, when the engine has answered.
fn landing_thrust_accel(height: f64, sink: f64, touchdown_ms: f64, g: f64, drag: f64) -> f64 {
    let ahead = (height - sink.max(0.0) * THROTTLE_LAG_S).max(0.25);
    // (Rising, the sign stays: a stage going up wants less push, not more.)
    let net = (sink * sink.abs() - touchdown_ms * touchdown_ms) / (2.0 * ahead);
    net + g - drag
}

/// Seconds the landing burn's throttle looks ahead: about what the engine takes to answer a
/// small change.
const THROTTLE_LAG_S: f64 = 0.15;

/// Height a landing burn takes with the air's help: flown ahead straight down from
/// altitude `alt` (over sea level, m) at `sink` (m/s) with `mass`, `nozzles` going from
/// throttle `level` to `throttle` as fast as the engine spools, until the sink rate is down
/// to `touchdown_ms`. Where the air is thin and the
/// stage slow this is [`stopping_distance`]; high up, where the stage is still faster than
/// the thickening air will let it stay, the air does most of the stopping and this says so.
#[allow(clippy::too_many_arguments)]
pub fn burn_drop(
    body: &Around,
    model: &StageModel,
    nozzles: u32,
    throttle: f64,
    touchdown_ms: f64,
    alt: f64,
    sink: f64,
    mass: f64,
    level: f64,
) -> f64 {
    const H: f64 = 0.2;
    let (mut y, mut v, mut m, mut level) = (alt, sink, mass, level);
    let mut t = 0.0;
    while v > touchdown_ms && t < 120.0 && y > -5_000.0 {
        let (rho, pressure, sound) = air(y);
        let r = body.radius + y;
        let spool = H / model.spool_s.max(0.05);
        level += (throttle - level).clamp(-spool, spool);
        let (thrust, flow) = model.thrust(nozzles, level, pressure);
        let a = thrust / m + drag_accel(model, rho, sound, v, m) - body.mu / (r * r);
        y -= (v - 0.5 * a * H) * H;
        v -= a * H;
        m = (m - flow * H).max(model.empty_kg);
        t += H;
    }
    alt - y
}

/// The hoverslam's throttle: the one setting that, held from now, brings the sink rate to
/// `touchdown_ms` exactly as the feet (`height` up) reach the pad. Found by halving between
/// the engine's lowest throttle and full; at either end when the answer lies outside.
#[allow(clippy::too_many_arguments)]
pub fn hoverslam_throttle(
    body: &Around,
    model: &StageModel,
    nozzles: u32,
    touchdown_ms: f64,
    alt: f64,
    height: f64,
    sink: f64,
    mass: f64,
    level: f64,
) -> f64 {
    let drop = |throttle: f64| {
        burn_drop(
            body,
            model,
            nozzles,
            throttle,
            touchdown_ms,
            alt,
            sink,
            mass,
            level,
        )
    };
    let (mut lo, mut hi) = (model.throttle_min, 1.0);
    if drop(hi) >= height {
        return hi;
    }
    if drop(lo) <= height {
        return lo;
    }
    for _ in 0..7 {
        let mid = 0.5 * (lo + hi);
        if drop(mid) > height {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

#[derive(Debug, Clone, Copy)]
struct State {
    r: DVec3,
    v: DVec3,
    m: f64,
}

/// Fly the rest of the way ahead in time (see the module docs): from `r` (from the planet's
/// centre) and `v` in the world's turning axes with mass `mass`, by `plan`, to the pad at
/// radius `pad_radius`. No lift: the stage keeps its engines to the airflow all the way.
pub fn predict(
    body: &Around,
    model: &StageModel,
    plan: &LandingPlan,
    r: DVec3,
    v: DVec3,
    mass: f64,
    pad_radius: f64,
) -> Predicted {
    let w = body.spin;
    let mut s = State { r, v, m: mass };
    let mut out = Predicted {
        landing_at_s: -1.0,
        entry_at_s: -1.0,
        ..Default::default()
    };
    let mut entry_left = plan.entry_left_ms;
    let mut entry_on = plan.entry_on && entry_left > 0.0;
    let mut landing_on = plan.landing_on;
    if landing_on {
        out.landing_at_s = 0.0;
    }
    let mut t = 0.0;
    for _ in 0..6_000 {
        let rl = s.r.length();
        let up = s.r / rl;
        let alt = rl - body.radius;
        let height = rl - pad_radius - model.feet_m;
        let (rho, pressure, _) = air(alt);
        let speed = s.v.length();
        let climb = s.v.dot(up);
        out.apogee_m = out.apogee_m.max(alt);
        out.max_q_pa = out.max_q_pa.max(0.5 * rho * speed * speed);
        // What burns over this step.
        let fuel = s.m > model.empty_kg + 1.0;
        let mut thrust = (0.0, 0.0);
        if !landing_on && fuel {
            if entry_left > 0.0 && (entry_on || (climb < 0.0 && alt < plan.entry_start_m)) {
                if !entry_on {
                    out.entry_velocity = s.v;
                    out.entry_at_s = t;
                }
                entry_on = true;
                thrust = model.thrust(plan.entry_nozzles, plan.entry_throttle, pressure);
            } else if climb < 0.0 && alt < LANDING_BURN_BELOW_M {
                let need = burn_drop(
                    body,
                    model,
                    plan.landing_nozzles,
                    plan.landing_throttle,
                    plan.touchdown_ms,
                    alt,
                    -climb,
                    s.m,
                    0.0,
                );
                if height <= need * LANDING_BURN_MARGIN {
                    landing_on = true;
                    out.landing_at_s = t;
                    out.landing_height_m = height;
                    out.landing_speed = speed;
                }
            }
        }
        if landing_on && fuel {
            // (Held at the planned throttle: the hoverslam's own loop trims it, which moves
            // where the burn ends by metres.)
            thrust = model.thrust(plan.landing_nozzles, plan.landing_throttle, pressure);
        }
        // Step: long in the vacuum, short in a burn and near the ground.
        let mut h: f64 = if thrust.0 > 0.0 {
            0.25
        } else if alt > 75_000.0 {
            2.0
        } else {
            0.5
        };
        if climb < -1.0 && height > 0.0 {
            h = h.min((height / -climb * 0.5).max(0.02));
        }
        let rate = |x: State| -> State {
            let rl = x.r.length();
            let up = x.r / rl;
            let (rho, _, sound) = air(rl - body.radius);
            // Drag through the air, which the wind moves in the lower part of it; the
            // engines against the path over the ground (the guidance steers them there: kept
            // to the airflow, a 3 m/s breeze turned a slow last burn's thrust a sixth sideways
            // and threw the touchdown 250 m).
            let flow = if rl - body.radius < WIND_TOP_M {
                x.v - plan.wind
            } else {
                x.v
            };
            let speed = flow.length().max(1e-6);
            let back = -x.v / x.v.length().max(1e-6);
            let a = -up * (body.mu / (rl * rl))
                - 2.0 * w.cross(x.v)
                - w.cross(w.cross(x.r))
                - flow / speed * drag_accel(model, rho, sound, speed, x.m)
                + back * (thrust.0 / x.m.max(1.0));
            State {
                r: x.v,
                v: a,
                m: -thrust.1,
            }
        };
        let add = |x: State, k: State, h: f64| State {
            r: x.r + k.r * h,
            v: x.v + k.v * h,
            m: x.m + k.m * h,
        };
        let k1 = rate(s);
        let k2 = rate(add(s, k1, h * 0.5));
        let k3 = rate(add(s, k2, h * 0.5));
        let k4 = rate(add(s, k3, h));
        s = State {
            r: s.r + (k1.r + 2.0 * k2.r + 2.0 * k3.r + k4.r) * (h / 6.0),
            v: s.v + (k1.v + 2.0 * k2.v + 2.0 * k3.v + k4.v) * (h / 6.0),
            m: s.m + (k1.m + 2.0 * k2.m + 2.0 * k3.m + k4.m) * (h / 6.0),
        };
        t += h;
        if entry_on {
            entry_left -= thrust.0 / s.m.max(1.0) * h;
            if entry_left <= 0.0 {
                entry_on = false;
                entry_left = 0.0;
            }
        }
        let rl = s.r.length();
        let height = rl - pad_radius - model.feet_m;
        let climb = s.v.dot(s.r / rl);
        if height <= 0.0 || (landing_on && climb >= -plan.touchdown_ms) || t > 3_000.0 {
            break;
        }
    }
    out.end = s.r;
    out.t = t;
    out.speed = s.v.length();
    out.mass_kg = s.m;
    out
}

/// The part of `v` flat on the ground at `up`.
fn flat(v: DVec3, up: DVec3) -> DVec3 {
    v - up * v.dot(up)
}

/// Flies every dropped stage that has [`LandingGuidance`].
pub fn landing_system(
    gravity: Res<Gravity>,
    weather_wind: Option<Res<WindField>>,
    mut q: Query<(
        &mut LandingGuidance,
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
        let v = f.linear.as_dvec3();
        // The way the air comes at the stage (the wind blows only low down).
        let airflow = v - f.air.wind.as_dvec3();
        let speed = v.length();
        let climb = v.dot(up);
        let pad = g.target - body.center;
        let pad_radius = pad.length();
        let com_local = f.rotation.inverse() * (f.com - f.position).as_vec3();
        let mut model = StageModel::of(rocket, com_local);
        // The lowest foot over the pad (a leaning stage's low foot touches first), or the
        // hardpoints over the tower's arms.
        let height = if let Some(pins) = g.catch_pins_y {
            model.feet_m = (com_local.y - pins) as f64;
            (f.position + (f.rotation * Vec3::new(0.0, pins, 0.0)).as_dvec3() - body.center)
                .length()
                - pad_radius
        } else {
            rocket
                .feet(true)
                .iter()
                .map(|(at, _)| {
                    (f.position + (f.rotation * *at).as_dvec3() - body.center).length() - pad_radius
                })
                .fold(r.length() - pad_radius - model.feet_m, f64::min)
        };
        let alt = r.length() - body.radius;
        let mass = (rocket.telemetry.mass_kg as f64).max(1.0);
        let grav = f.gravity.length() as f64;
        let nose = (f.rotation * Vec3::Y).as_dvec3();
        let pressure = f.air.pressure_pa.max(0.0) as f64;
        let q_pa = rocket.telemetry.q_pa as f64;
        let drag = drag_accel(
            &model,
            f.air.density.max(0.0) as f64,
            f.air.speed_of_sound.max(1.0) as f64,
            speed,
            mass,
        );
        if !g.work.started {
            g.work.started = true;
            // Square to the plane the whole flight lies in (up and the way it is going), so
            // no heading the stage ever points along comes near it.
            g.work.roll = up
                .cross(flat(v, up).normalize_or(DVec3::X))
                .normalize_or(DVec3::Z)
                .as_vec3();
            rocket.max_rate_deg_s = rocket.max_rate_deg_s.max(14.0);
            rocket.sas = false;
            controls.throttle = 0.0;
            log(g, "separation", rocket, &f, &body, height);
        }
        let plan = LandingPlan {
            entry_nozzles: g.entry_nozzles,
            entry_start_m: g.entry_start_m,
            entry_throttle: g.entry_throttle as f64,
            entry_left_ms: if g.work.entry_over {
                0.0
            } else {
                (g.entry_dv_ms - g.work.entry_done_ms).max(0.0)
            },
            entry_on: g.phase == LandingPhase::EntryBurn,
            landing_nozzles: g.landing_nozzles,
            landing_throttle: if g.phase == LandingPhase::LandingBurn && g.work.throttle > 0.0 {
                g.work.throttle as f64
            } else {
                g.landing_throttle as f64
            },
            landing_on: g.phase == LandingPhase::LandingBurn,
            touchdown_ms: g.touchdown_ms,
            // (The weather's wind where the stage is, as it will meet it lower down.)
            wind: weather_wind
                .as_deref()
                .map_or(f.air.wind, |w| w.sample(f.com))
                .as_dvec3(),
        };
        // The prediction, as often as the phase needs it.
        g.work.predict -= dt as f32;
        let flying = !matches!(g.phase, LandingPhase::Landed | LandingPhase::Failed);
        let every = match g.phase {
            LandingPhase::Boostback if g.work.trimming => 0.0,
            LandingPhase::Boostback => 0.1,
            LandingPhase::Glide | LandingPhase::EntryBurn | LandingPhase::LandingBurn => 0.2,
            _ => 0.5,
        };
        if flying && g.work.predict <= 0.0 && height > 2.0 {
            g.work.predict = every;
            let p = predict(&body, &model, &plan, r, v, mass, pad_radius);
            let end_up = p.end.normalize();
            let miss = flat(pad - p.end, end_up);
            // Boostback: how far the end moves per m/s pushed, from the last two.
            if g.phase == LandingPhase::Boostback && g.work.pushed_ms > 0.5 {
                let moved = (g.work.miss - miss).dot(g.work.push.as_dvec3());
                let reach = moved / g.work.pushed_ms;
                if reach > 10.0 {
                    g.work.reach_s = if g.work.reach_s > 0.0 {
                        0.5 * g.work.reach_s + 0.5 * reach
                    } else {
                        reach
                    };
                }
            }
            g.work.pushed_ms = 0.0;
            g.work.miss = miss;
            g.work.t_go = p.t;
            if p.entry_velocity != DVec3::ZERO {
                g.work.entry_velocity = p.entry_velocity;
            }
            g.predicted_miss_m = miss.length();
        }
        let roll = g.work.roll;
        let point = |rocket: &mut Rocket, direction: DVec3| {
            rocket.steer = Steer::Point {
                direction: direction.normalize_or(up).as_vec3(),
                up: roll,
            };
        };
        match g.phase {
            LandingPhase::Separation => {
                controls.throttle = 0.0;
                rocket.steer = Steer::Free;
                if g.work.phase_time > 2.5 {
                    enter(g, LandingPhase::Flip, "flip", rocket, &f, &body, height);
                }
            }
            LandingPhase::Flip | LandingPhase::Boostback => {
                // Push flat, the way the predicted touchdown has to move.
                let miss = g.work.miss;
                let way = flat(miss, up).normalize_or(-flat(v, up).normalize_or(DVec3::X));
                if g.work.push == Vec3::ZERO {
                    g.work.push = way.as_vec3();
                } else if miss.length() > 30_000.0 && !g.work.trimming {
                    // Follow the miss, but never faster than the stage can turn with it: near
                    // the end the miss's direction swings quickly, and chasing it would
                    // throw the thrust sideways.
                    let now = g.work.push.as_dvec3();
                    let step = (way - now).clamp_length_max(PUSH_TURN_RAD_S * dt);
                    g.work.push = flat(now + step, up).normalize_or(now).as_vec3();
                }
                let push = g.work.push.as_dvec3();
                point(rocket, push);
                if g.phase == LandingPhase::Flip {
                    controls.throttle = 0.0;
                    rocket.burn_nozzles(g.boostback_nozzles);
                    if g.flip_throttle > 0.0 && nose.dot(push) > -0.5 {
                        controls.throttle = g.flip_throttle;
                    }
                    // Light once the engines nearly face the way.
                    if nose.dot(push) > 0.94 {
                        controls.throttle = 1.0;
                        enter(
                            g,
                            LandingPhase::Boostback,
                            "boostback start",
                            rocket,
                            &f,
                            &body,
                            height,
                        );
                    }
                } else {
                    // What the thrust has pushed since the prediction, and what the engines
                    // will still give while they wind down after the cut.
                    let accel = rocket.telemetry.thrust_n as f64 / mass;
                    g.work.pushed_ms += accel * nose.dot(push).max(0.0) * dt;
                    let reach = if g.work.reach_s > 0.0 {
                        g.work.reach_s
                    } else {
                        g.work.t_go.max(60.0)
                    };
                    let left = miss.dot(push) - reach * g.work.pushed_ms;
                    let level = engine_level(rocket);
                    let tail_ms = accel * 0.5 * model.spool_s * level;
                    if !g.work.trimming {
                        // Down to one engine at its lowest for the last of it.
                        if left <= reach * (tail_ms + 12.0) {
                            g.work.trimming = true;
                            rocket.burn_nozzles(1);
                            controls.throttle = model.throttle_min as f32;
                        }
                    } else if left <= reach * tail_ms || g.work.phase_time > 240.0 {
                        controls.throttle = 0.0;
                        rocket.fins_out = true;
                        enter(
                            g,
                            LandingPhase::Coast,
                            "boostback end",
                            rocket,
                            &f,
                            &body,
                            height,
                        );
                    }
                }
            }
            LandingPhase::Coast => {
                controls.throttle = 0.0;
                rocket.fins_out = true;
                // (Only once the boostback's last engine is out: more nozzles on a dying
                // flame would push the touchdown on past the pad.)
                if rocket.telemetry.thrust_n <= 0.0 {
                    rocket.burn_nozzles(g.entry_nozzles);
                }
                // Engines to where the air will come from at the entry burn; then to where
                // it does.
                let back = if climb > 0.0 || alt > g.entry_start_m + 15_000.0 {
                    -g.work.entry_velocity.normalize_or(-up)
                } else {
                    -v.normalize_or(-up)
                };
                point(rocket, back);
                if g.work.entry_over || g.entry_dv_ms <= 0.0 {
                    if climb < 0.0 && alt < g.entry_start_m {
                        g.work.entry_over = true;
                        enter(g, LandingPhase::Glide, "glide", rocket, &f, &body, height);
                    }
                } else if climb < 0.0 && alt < g.entry_start_m {
                    controls.throttle = g.entry_throttle;
                    enter(
                        g,
                        LandingPhase::EntryBurn,
                        "entry burn start",
                        rocket,
                        &f,
                        &body,
                        height,
                    );
                }
            }
            LandingPhase::EntryBurn => {
                point(rocket, -v.normalize_or(-up));
                controls.throttle = g.entry_throttle;
                g.work.entry_done_ms += rocket.telemetry.thrust_n as f64 / mass * dt;
                // The engines give a little more as they wind down.
                let tail = rocket.telemetry.thrust_n as f64 / mass
                    * 0.5
                    * model.spool_s
                    * g.entry_throttle as f64;
                if g.work.entry_done_ms + tail >= g.entry_dv_ms
                    || rocket.telemetry.thrust_n <= 0.0 && g.work.phase_time > 4.0
                {
                    controls.throttle = 0.0;
                    g.work.entry_over = true;
                    enter(
                        g,
                        LandingPhase::Glide,
                        "entry burn end",
                        rocket,
                        &f,
                        &body,
                        height,
                    );
                }
            }
            LandingPhase::Glide => {
                controls.throttle = 0.0;
                let first = if g.landing_heavy_nozzles > g.landing_nozzles {
                    g.landing_heavy_nozzles
                } else {
                    g.landing_nozzles
                };
                rocket.burn_nozzles(first);
                // Lean the body so its lift slides the predicted touchdown onto the pad.
                // Falling tail first, lift pushes the stage away from the side its nose
                // leans to, so the nose leans away from where the touchdown must go.
                let back = -airflow.normalize_or(-up);
                let lift = lift_area(rocket, rocket.telemetry.mach) * q_pa / mass;
                let miss = flat(g.work.miss, up);
                let t_go = g.work.t_go.max(3.0);
                let lean_max = (g.glide_lean_deg as f64).to_radians();
                let want = if lift > 0.3 {
                    let size = (miss.length() / (GLIDE_SETTLE_S * lift * t_go)).min(lean_max);
                    let side = miss - back * miss.dot(back);
                    -side.normalize_or(DVec3::ZERO) * size
                } else {
                    DVec3::ZERO
                };
                // Ease toward it: the lean follows a miss that moves as the stage does.
                let now = g.work.lean.as_dvec3();
                let step = (want - now).clamp_length_max(lean_max * dt / 1.5);
                g.work.lean = (now + step).as_vec3();
                point(rocket, back + g.work.lean.as_dvec3());
                // Light when the height left is what the burn needs.
                let heavy = first != g.landing_nozzles;
                let (hand_m, hand_ms) = if heavy {
                    (HEAVY_HAND_M, HEAVY_HAND_MS)
                } else {
                    (0.0, g.touchdown_ms)
                };
                let need = if alt < LANDING_BURN_BELOW_M {
                    burn_drop(
                        &body,
                        &model,
                        first,
                        if heavy {
                            1.0
                        } else {
                            g.landing_throttle as f64
                        },
                        hand_ms,
                        alt - hand_m,
                        -climb,
                        mass,
                        0.0,
                    ) * LANDING_BURN_MARGIN
                        + hand_m
                } else {
                    0.0
                };
                if climb < 0.0 && height <= need {
                    controls.throttle = g.landing_throttle;
                    g.work.heavy = first != g.landing_nozzles;
                    enter(
                        g,
                        LandingPhase::LandingBurn,
                        "landing burn start",
                        rocket,
                        &f,
                        &body,
                        height,
                    );
                }
            }
            LandingPhase::LandingBurn => {
                let sink = -climb;
                let (full, _) = model.thrust(g.landing_nozzles, 1.0, pressure);
                // The stage's own lift against its thrust: while the air is the stronger,
                // keep the engines to the airflow; once thrust is, lean it to slide onto
                // the pad and arrive standing straight.
                let lift = lift_area(rocket, rocket.telemetry.mach) * q_pa;
                let thrust_now = rocket.telemetry.thrust_n as f64;
                let back = -airflow.normalize_or(-up);
                let t_go = if g.work.heavy && height > HEAVY_HAND_M && sink > 0.5 {
                    // Down to the hand-over on the big set, then the slow last of it.
                    // (Over the point by then: the last engines alone turn the stage too
                    // slowly to move it far, their gimbals first shoving it the wrong way.)
                    2.0 * (height - HEAVY_HAND_M) / (sink + HEAVY_HAND_MS)
                } else if sink > 0.5 {
                    (2.0 * height.max(0.0) / (sink + g.touchdown_ms)).max(1.5)
                } else {
                    1.5
                };
                // Caught by the tower's arms, the stage has to be over the pad's point to the
                // end, not just upright on any spot of a pad.
                let catch = g.catch_pins_y.is_some();
                let want = landing_thrust_accel(height, sink, g.touchdown_ms, grav, drag);
                // A lean of the nose lets the thrust push the stage along the lean and the
                // fins' lift push it away from it, whichever is the stronger.
                let off = flat(pad - r, up);
                // The speed across the pad is read at the gimbals' centre of percussion: a
                // swivel of the engine shoves the centre of mass one way and turns the body
                // the other, and the point this far above the centre of mass feels neither.
                // What moves there is what the lean itself did, so steering on it does not
                // chase its own corrections round in circles.
                let arm = rocket
                    .parts
                    .iter()
                    .filter(|&&i| rocket.design.parts[i].engine.is_some())
                    .map(|&i| com_local.y - rocket.design.parts[i].position.y)
                    .fold(0.0f32, f32::max) as f64;
                let still = if arm > 1.0 {
                    rocket.mass_properties().2.x as f64 / (mass * arm)
                } else {
                    0.0
                };
                let vh = flat(v + f.angular.as_dvec3().cross(nose * still), up);
                let per_rad = (thrust_now - lift) / mass;
                let (base, across, lean_max) = if thrust_now > 2.0 * lift {
                    // On the engine: stand over the pad with no speed across it when the
                    // feet touch (the push that zeroes both the miss and the slide in the
                    // time left, 6·Δr/t² − 4·v/t). The pad is let go of in the last metres:
                    // only the slide matters there.
                    // The horizon never shortens under what the body can follow: a
                    // shorter one asks for leans faster than the stage can turn.
                    let t = t_go.max(if g.work.heavy {
                        HEAVY_HORIZON_S
                    } else {
                        BURN_HORIZON_S
                    });
                    let (hold, most) = if catch {
                        let most = if g.work.heavy {
                            g.burn_lean_deg
                        } else {
                            g.burn_lean_deg.min(CATCH_LAST_LEAN_DEG)
                        };
                        (
                            1.0,
                            (most as f64).to_radians() * (height / 25.0).clamp(0.25, 1.0),
                        )
                    } else {
                        (
                            ((height - 20.0) / 60.0).clamp(0.0, 1.0),
                            (g.burn_lean_deg as f64).to_radians()
                                * (height / 100.0).clamp(0.1, 1.0),
                        )
                    };
                    let across = if catch && g.work.heavy {
                        catch_approach(off, vh, t_go, per_rad * most)
                    } else {
                        off * (6.0 * hold / (t * t)) - vh * (4.0 / t)
                    };
                    (up, across, most)
                } else {
                    // Still mostly on the fins, engines to the airflow: the prediction
                    // knows where that path ends.
                    let end = flat(g.work.miss, up);
                    (
                        back,
                        end / (GLIDE_SETTLE_S * t_go.max(2.0)),
                        (g.glide_lean_deg as f64).to_radians(),
                    )
                };
                let lean = if per_rad.abs() > 2.0 {
                    (across / per_rad).clamp_length_max(lean_max)
                } else {
                    DVec3::ZERO
                };
                let lean = lean - base * lean.dot(base);
                let now = g.work.lean.as_dvec3();
                let rate = if catch && g.work.heavy {
                    CATCH_LEAN_RATE_RAD_S
                } else {
                    LEAN_RATE_RAD_S
                };
                let step = (lean - now).clamp_length_max(rate * dt);
                g.work.lean = (now + step).as_vec3();
                let direction = base + g.work.lean.as_dvec3();
                point(rocket, direction);
                // High up the air still does much of the stopping: hold the throttle that,
                // kept to the ground, lands it. Near the pad it is the engine against
                // gravity alone, on the sink rate and the metres left.
                if g.work.heavy {
                    // On the big set until the small one alone can stop the stage in the
                    // height left.
                    let light = burn_drop(
                        &body,
                        &model,
                        g.landing_nozzles,
                        g.landing_throttle as f64,
                        g.touchdown_ms,
                        alt,
                        sink,
                        mass,
                        0.0,
                    ) * LANDING_BURN_MARGIN;
                    if light <= height {
                        g.work.heavy = false;
                        rocket.burn_nozzles(g.landing_nozzles);
                        log(
                            g,
                            "landing burn on its last engines",
                            rocket,
                            &f,
                            &body,
                            height,
                        );
                    }
                }
                let burning = if g.work.heavy {
                    g.landing_heavy_nozzles
                } else {
                    g.landing_nozzles
                };
                controls.throttle = if g.work.heavy {
                    // The big set flies down to a hand-over point over the pad, slow enough
                    // for the last engines to take it from there.
                    hoverslam_throttle(
                        &body,
                        &model,
                        burning,
                        HEAVY_HAND_MS,
                        alt - HEAVY_HAND_M,
                        height - HEAVY_HAND_M,
                        speed,
                        mass,
                        engine_level(rocket),
                    ) as f32
                } else if height > TERMINAL_M {
                    hoverslam_throttle(
                        &body,
                        &model,
                        burning,
                        g.touchdown_ms,
                        alt,
                        height,
                        speed,
                        mass,
                        engine_level(rocket),
                    ) as f32
                } else {
                    let along = nose.dot(up).max(0.3);
                    ((want * mass / full.max(1.0) / along) as f32)
                        .clamp(model.throttle_min as f32, 1.0)
                };
                g.work.throttle = controls.throttle;
                // Legs out for the last seconds.
                let leg_s = rocket
                    .parts
                    .iter()
                    .filter_map(|&i| rocket.design.parts[i].legs.as_ref())
                    .map(|l| l.deploy_s)
                    .fold(0.0f32, f32::max) as f64;
                if !rocket.legs_down && leg_s > 0.0 && t_go <= leg_s + 2.0 {
                    rocket.legs_down = true;
                    log(g, "legs down", rocket, &f, &body, height);
                }
                // (A stage caught on a tower's arms comes to rest only on them.)
                if catch && height <= 0.25 && flat(pad - r, up).length() > CATCH_REACH_M {
                    // At the arms' height but not between them: nothing holds it up.
                    controls.throttle = 0.0;
                    enter(
                        g,
                        LandingPhase::Failed,
                        "missed the arms",
                        rocket,
                        &f,
                        &body,
                        height,
                    );
                } else if height <= 0.25
                    || (g.catch_pins_y.is_none() && sink <= 0.0 && height < 30.0)
                {
                    controls.throttle = 0.0;
                    rocket.legs_down = true;
                    let caught = g.catch_pins_y.is_some();
                    let tilt = nose.dot(up).clamp(-1.0, 1.0).acos().to_degrees() as f32;
                    g.touchdown = Some(Touchdown {
                        t: g.elapsed_s,
                        sink_ms: sink,
                        slide_ms: flat(v, up).length(),
                        tilt_deg: tilt,
                        miss_m: flat(pad - r, up).length(),
                        propellant_kg: main_propellant(rocket),
                    });
                    enter(
                        g,
                        LandingPhase::Landed,
                        if caught { "caught" } else { "touchdown" },
                        rocket,
                        &f,
                        &body,
                        height,
                    );
                } else if main_propellant(rocket) <= 0.0 && rocket.telemetry.thrust_n <= 0.0 {
                    enter(
                        g,
                        LandingPhase::Failed,
                        "out of propellant",
                        rocket,
                        &f,
                        &body,
                        height,
                    );
                }
            }
            LandingPhase::Landed => {
                controls.throttle = 0.0;
                rocket.steer = Steer::Free;
                if speed < 0.2 {
                    g.work.still += dt as f32;
                } else {
                    g.work.still = 0.0;
                }
                // Over on its side is not landed.
                if nose.dot(up) < 0.7 {
                    enter(
                        g,
                        LandingPhase::Failed,
                        "fell over",
                        rocket,
                        &f,
                        &body,
                        height,
                    );
                }
            }
            LandingPhase::Failed => {
                controls.throttle = 0.0;
                rocket.steer = Steer::Free;
            }
        }
        // Down before the burn could stop it.
        if flying
            && g.phase != LandingPhase::LandingBurn
            && g.phase != LandingPhase::Landed
            && g.elapsed_s > 20.0
            && height <= 0.0
        {
            enter(g, LandingPhase::Failed, "impact", rocket, &f, &body, height);
        }
        if g.elapsed_s >= g.work.sample {
            g.work.sample = g.elapsed_s.floor() + 1.0;
            let s = sample(g, rocket, &f, &body, height);
            g.track.push(s);
        }
    }
}

/// The landing burn is only thought about under this altitude, m (above it the air has most
/// of the stopping still to do), and lights with this much height to spare.
const LANDING_BURN_BELOW_M: f64 = 15_000.0;
const LANDING_BURN_MARGIN: f64 = 1.04;

/// Under this height the landing burn's throttle goes by the sink rate and the metres left
/// alone, m.
const TERMINAL_M: f64 = 150.0;
/// Height over the pad and sink rate the big set of a two-set landing burn hands over to
/// the last engines at, m and m/s.
const HEAVY_HAND_M: f64 = 80.0;
const HEAVY_HAND_MS: f64 = 15.0;
/// Shortest horizon the big set steers onto the hand-over point over, s: thirteen engines
/// turn the stage far quicker than one.
const HEAVY_HORIZON_S: f64 = 3.0;
/// Farthest the booster's axis may be from the arms' middle for them to close on it, m.
const CATCH_REACH_M: f64 = 4.0;
/// Most lean on the last engines of a catch, degrees.
const CATCH_LAST_LEAN_DEG: f32 = 10.0;

/// How long before the hand-over the big set of a catch means to be over the arms with no
/// speed across them, s: the last engines can only hold it there, not bring it in.
const CATCH_EARLY_S: f64 = 2.0;
/// Share of its sideways push the big set plans its approach to the arms on, keeping the
/// rest for what the air and its own turning do on the way.
const CATCH_PLAN_SHARE: f64 = 0.5;
/// Share of its sideways push it may brake on to be still across the arms by the hand-over.
const CATCH_LATE_SHARE: f64 = 0.7;
/// How long the stage takes to swing its lean round from pushing in to braking, s.
const CATCH_SWING_S: f64 = 1.0;
/// How fast the big set of a catch may change its lean, rad/s: thirteen gimballing engines
/// turn the stage about as fast as it is allowed to turn at all (14°/s).
const CATCH_LEAN_RATE_RAD_S: f64 = 0.22;
/// How quickly the big set closes on the speed across it plans for, s.
const CATCH_CLOSE_S: f64 = 0.8;

/// The push across (m/s², flat) that brings a catch's big set over the arms (`off` from the
/// stage to them, m, flat) with no speed across them (`vh`, m/s) by a little before the
/// hand-over (`t_go`, s), when it can push sideways at most `push` m/s².
///
/// The burn's usual law (6·Δr/t² − 4·v/t, the least push that zeroes both by the end) leaves
/// its hardest braking for the last moment, and a lean that turns at 8°/s cannot give it
/// then: in a film it came in 27 m/s too fast across and the last three engines, which lean
/// only 10° and turn the stage slowly, slid 46 m past the arms stopping it; behind its plan
/// it even sped up toward the arms (75 m/s across at the hand-over in a 3 m/s wind). Here
/// the speed it closes at is the least of what reaches the point early at a steady braking,
/// what it can still stop in from there (allowing for the lean's swing) and what it can
/// still brake away before the hand-over, so any braking comes early, while thirteen engines
/// can give it. Caught within 3 m in winds from calm to 12 m/s from any side.
fn catch_approach(off: DVec3, vh: DVec3, t_go: f64, push: f64) -> DVec3 {
    let d = off.length();
    let a = (CATCH_PLAN_SHARE * push).max(0.0);
    let lag = a * CATCH_SWING_S;
    let stop = (lag * lag + 2.0 * a * d).sqrt() - lag;
    // Still able to brake to nothing by the hand-over: sliding across then is what the last
    // engines cannot mend, where a few metres short they can.
    let in_time = (CATCH_LATE_SHARE * push).max(0.0) * (t_go - CATCH_SWING_S).max(0.0);
    let left = (t_go - CATCH_EARLY_S).max(0.5);
    let speed = stop.min(in_time).min(2.0 * d / left);
    let want = off.normalize_or(DVec3::ZERO) * speed;
    (want - vh) / CATCH_CLOSE_S
}

/// Shortest time the landing burn plans its sideways moves over, s.
const BURN_HORIZON_S: f64 = 6.0;

/// How fast the landing burn's lean may change, rad/s.
const LEAN_RATE_RAD_S: f64 = 0.14;

/// Fastest the boostback's heading follows the predicted miss, rad/s.
const PUSH_TURN_RAD_S: f64 = 0.02;

/// Seconds the glide takes to steer a miss out: slower than the body can turn.
const GLIDE_SETTLE_S: f64 = 2.0;

/// Lifting area of a stage leaning into the airflow, m² per radian of lean: its fins that
/// are out, and its sides.
fn lift_area(rocket: &Rocket, mach: f32) -> f64 {
    let d = &rocket.design;
    let mut area = 0.0f64;
    for &i in &rocket.parts {
        let p = &d.parts[i];
        if let Some(fin) = &p.fins {
            let out = if fin.deploys { rocket.fins } else { 1.0 };
            let ar = 2.0 * fin.span_m * fin.span_m / fin.area_m2.max(1e-3);
            area +=
                (fin.area_m2 * (fin.count as f32 * 0.5).max(1.0) * out * fin_lift_slope(ar, mach))
                    as f64;
        }
    }
    area
}

/// How far up its engines are spooled (the most of any), 0 to 1.
fn engine_level(rocket: &Rocket) -> f64 {
    rocket
        .parts
        .iter()
        .map(|&i| rocket.engines[i].level)
        .fold(0.0f32, f32::max) as f64
}

/// Main-engine propellant on board, kg.
fn main_propellant(rocket: &Rocket) -> f32 {
    rocket
        .parts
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

fn enter(
    g: &mut LandingGuidance,
    phase: LandingPhase,
    what: &str,
    rocket: &Rocket,
    f: &crate::chassis::VehicleFrame,
    body: &Around,
    height: f64,
) {
    g.phase = phase;
    g.work.phase_time = 0.0;
    g.work.predict = 0.0;
    log(g, what, rocket, f, body, height);
}

fn log(
    g: &mut LandingGuidance,
    what: &str,
    rocket: &Rocket,
    f: &crate::chassis::VehicleFrame,
    body: &Around,
    height: f64,
) {
    let sample = sample(g, rocket, f, body, height);
    g.events.push(LandingEvent {
        what: what.into(),
        sample,
    });
}

fn sample(
    g: &LandingGuidance,
    rocket: &Rocket,
    f: &crate::chassis::VehicleFrame,
    body: &Around,
    height: f64,
) -> LandingSample {
    let r = f.com - body.center;
    let up = r.normalize();
    let pad = (g.target - body.center).normalize_or(up);
    let t = &rocket.telemetry;
    let v = f.linear.as_dvec3();
    let full: f32 = rocket.running_thrust_full(t.pressure_pa);
    LandingSample {
        t: g.elapsed_s,
        height_m: height,
        altitude_m: r.length() - body.radius,
        range_m: pad.dot(up).clamp(-1.0, 1.0).acos() * body.radius,
        speed: v.length(),
        climb: v.dot(up),
        q_pa: t.q_pa,
        mach: t.mach,
        mass_kg: t.mass_kg,
        thrust_n: t.thrust_n,
        axial_g: t.axial_g,
        throttle: if full > 0.0 { t.thrust_n / full } else { 0.0 },
        tilt_deg: (f.rotation * Vec3::Y)
            .as_dvec3()
            .dot(up)
            .clamp(-1.0, 1.0)
            .acos()
            .to_degrees() as f32,
        predicted_miss_m: g.predicted_miss_m,
        phase: g.phase,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MU: f64 = 3.986_004_418e14;
    const RE: f64 = 6_371_000.0;

    fn earth() -> Around {
        Around {
            center: DVec3::ZERO,
            mu: MU,
            radius: RE,
            spin: DVec3::ZERO,
        }
    }

    fn stage() -> StageModel {
        StageModel {
            area_m2: 38.5,
            thrust_vac_n: 27.0e6,
            thrust_sl_n: 25.3e6,
            flow_kg_s: 8_070.0,
            nozzles: 9,
            throttle_min: 0.4,
            spool_s: 1.5,
            empty_kg: 74_000.0,
            feet_m: 20.0,
        }
    }

    fn plan() -> LandingPlan {
        LandingPlan {
            entry_nozzles: 3,
            entry_start_m: 62_000.0,
            entry_throttle: 0.5,
            entry_left_ms: 0.0,
            entry_on: false,
            landing_nozzles: 1,
            landing_throttle: 0.7,
            landing_on: false,
            touchdown_ms: 1.5,
            wind: DVec3::ZERO,
        }
    }

    /// With no air to speak of and nothing burning, the prediction is a fall under gravity.
    #[test]
    fn a_coast_in_vacuum_is_a_free_fall() {
        let body = earth();
        let mut m = stage();
        m.feet_m = 0.0;
        let mut p = plan();
        // Never light: the landing burn only arms under half the entry altitude.
        p.entry_start_m = 0.0;
        let r0 = DVec3::new(0.0, RE + 200_000.0, 0.0);
        let out = predict(&body, &m, &p, r0, DVec3::ZERO, 100_000.0, RE + 150_000.0);
        // 50 km from rest under g(r): energy gives the speed.
        let v = (2.0 * MU * (1.0 / (RE + 150_000.0) - 1.0 / (RE + 200_000.0))).sqrt();
        assert!((out.speed - v).abs() < 0.01 * v, "{} vs {v}", out.speed);
        assert!(out.end.x.abs() < 1.0 && out.end.z.abs() < 1.0);
    }

    /// Fall, light at the height the burn needs, hold the hoverslam's throttle: the stage
    /// meets the pad at the touchdown speed, and could not have hovered.
    #[test]
    fn the_hoverslam_closes_at_the_pad() {
        let body = earth();
        let m = stage();
        let (td, planned) = (1.5, 0.7);
        // The feet 9 km over a pad at sea level, falling at 300 m/s, 12 t of propellant.
        let (mut y, mut v, mut mass, mut level) = (9_000.0f64, 300.0f64, 86_000.0f64, 0.0f64);
        let (mut lit, mut lit_at, mut throttle) = (false, 0.0, 0.0);
        let dt = 1.0 / 60.0;
        let mut t = 0.0;
        while y > 0.0 && t < 200.0 {
            let (rho, pressure, sound) = air(y);
            let g = MU / ((RE + y) * (RE + y));
            if !lit {
                let need = burn_drop(&body, &m, 1, planned, td, y, v, mass, 0.0);
                if y <= need * LANDING_BURN_MARGIN {
                    lit = true;
                    lit_at = y;
                }
            }
            if lit {
                throttle = hoverslam_throttle(&body, &m, 1, td, y, y, v, mass, level);
                let spool = dt / m.spool_s;
                level += (throttle - level).clamp(-spool, spool);
            }
            let (thrust, flow) = m.thrust(1, level, pressure);
            v -= (thrust / mass + drag_accel(&m, rho, sound, v, mass) - g) * dt;
            y -= v * dt;
            mass -= flow * dt;
            t += dt;
            if lit && v <= td {
                break;
            }
        }
        assert!(lit, "the burn never lit");
        assert!(y.abs() < 2.0, "stopped {y:.1} m over the pad");
        assert!((v - td).abs() < 0.5, "arrived at {v:.2} m/s");
        assert!(mass > m.empty_kg, "ran dry");
        // The throttle stayed inside the engine's range to the end: room both ways.
        assert!(
            throttle > m.throttle_min + 0.02 && throttle < 0.98,
            "throttle {throttle:.2}"
        );
        assert!((1_000.0..6_000.0).contains(&lit_at), "lit at {lit_at:.0} m");
        // One engine at its lowest still out-pushes the stage's weight: it could not hover.
        let (least, _) = m.thrust(1, m.throttle_min, SEA_LEVEL_PA as f64);
        assert!(least > mass * 9.81 * 1.1);
    }

    /// With no air, the burn's height is the suicide burn's: [`stopping_distance`].
    #[test]
    fn a_burn_in_vacuum_takes_the_suicide_burn_s_height() {
        let body = earth();
        let m = stage();
        // 200 km up there is no air to speak of. Three engines at full, already lit.
        let alt = 200_000.0;
        let (thrust, _) = m.thrust(3, 1.0, 0.0);
        let mass = 120_000.0;
        let drop = burn_drop(&body, &m, 3, 1.0, 0.0, alt, 400.0, mass, 1.0);
        let g = MU / ((RE + alt) * (RE + alt));
        // The mass falls as it burns, so the real burn is a little shorter than the one at
        // the starting mass and longer than at the final one.
        let burned = m.flow_kg_s / 3.0 * (400.0 / (thrust / mass - g));
        let hi = stopping_distance(400.0, 0.0, thrust / mass, g, 0.0, 0.0);
        let lo = stopping_distance(400.0, 0.0, thrust / (mass - burned), g, 0.0, 0.0);
        assert!(
            drop < hi * 1.01 && drop > lo * 0.99,
            "{lo:.0} < {drop:.0} < {hi:.0}"
        );
    }

    /// The height asked for is the suicide burn's v²/2a.
    #[test]
    fn stopping_distance_is_the_suicide_burn_height() {
        // 200 m/s against a 25 m/s² engine under 9.81: 200² / (2 × 15.19) = 1 316.7 m.
        let d = stopping_distance(200.0, 0.0, 25.0, 9.81, 0.0, 0.0);
        assert!((d - 200.0 * 200.0 / (2.0 * 15.19)).abs() < 0.01, "{d}");
        // Spool-up adds its half second at the old speed.
        let s = stopping_distance(200.0, 0.0, 25.0, 9.81, 0.0, 1.0);
        assert!((s - d - 100.0).abs() < 1e-6);
    }
}
