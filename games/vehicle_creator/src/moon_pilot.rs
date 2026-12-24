//! Flying a rocket in space flight: the attitude holds you pick on the navball (SAS: hold,
//! prograde, retrograde, normal, radial, toward the Moon, along the planned burn), the time
//! warp, and the test pilot that flies a design from the pad to the Moon's surface by itself.
//!
//! The test pilot's program, each step planned against the paths the space module's rails
//! really fly (every body pulling):
//!
//! 1. **Ascent** to a 185 km parking orbit due east, by the rocketry module's closed-loop
//!    ascent guidance (it stages the lower stages too). The flight starts at a launch window,
//!    so the orbit's plane holds where the Moon will be when the craft gets there.
//! 2. **Translunar injection**: the cheapest burn to the Moon in the next two orbits
//!    ([`engine_space::trip::plan_moon_transfer`]), aimed to pass 100 km over it.
//! 3. **Coast** three days on the rails at high warp; one **correction** halfway when the
//!    predicted pass is more than 25 km off.
//! 4. **Lunar orbit insertion** at the low point of the pass, down to a circle.
//! 5. **Descent**: braking from orbit, retrograde to the ground track, holding the sink rate
//!    to a profile that comes down to about 2 km as the forward speed dies, then straight
//!    down at a rate that shrinks with height, legs out, to touch down at under 2 m/s.
//!
//! Every burn is flown by physics with the craft's own engines; spent stages are dropped when
//! their engines run dry. A design without the propellant (or engines) for the next step
//! stops the program with a note saying why.

use engine::prelude::*;
use engine::world::physics::Velocity;
use engine::world::{Gravity, Ground, VehicleControls};
use engine_space::rails::predict;
use engine_space::trip::{self, pass_of};
use engine_space::{CelestialBody, Conic, SpaceClock, SpaceState};
use engine_vehicles::rocket::{AscentGuidance, AscentPhase, Rocket, Steer};

use crate::space_flight::{SITE_LAT_DEG, SITE_LON_DEG, SpaceFlight};

/// Parking orbit, m, and the launch azimuth, degrees (due east).
pub const PARKING_M: f64 = 185_000.0;
pub const AZIMUTH_DEG: f64 = 90.0;
/// How high over the Moon the transfer is aimed to pass, m.
pub const PERILUNE_M: f64 = 100_000.0;
/// Real seconds before a burn's ignition the ship stops warping and turns to it.
const TURN_LEAD_S: f64 = 300.0;
/// A burn lights once the nose is this close to its direction, degrees.
const IGNITE_OFF_DEG: f64 = 8.0;
/// The Moon's sphere of influence, m.
const MOON_SOI_M: f64 = 66_100_000.0;
/// Warps the clock steps through (the rails fly the ship above 1.5×).
pub const WARPS: [f64; 10] = [
    1.0,
    2.0,
    5.0,
    10.0,
    50.0,
    100.0,
    1_000.0,
    10_000.0,
    100_000.0,
    1_000_000.0,
];

/// What the nose is held to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sas {
    /// No hold: the stick turns the craft and it keeps turning.
    Off,
    /// Hold the attitude it has when the stick is let go.
    #[default]
    Hold,
    Prograde,
    Retrograde,
    Normal,
    AntiNormal,
    RadialOut,
    RadialIn,
    /// Toward the Moon (or away from it).
    Target,
    AntiTarget,
    /// Along the planned burn.
    Maneuver,
}

impl Sas {
    pub const ALL: [Sas; 11] = [
        Sas::Off,
        Sas::Hold,
        Sas::Prograde,
        Sas::Retrograde,
        Sas::Normal,
        Sas::AntiNormal,
        Sas::RadialOut,
        Sas::RadialIn,
        Sas::Target,
        Sas::AntiTarget,
        Sas::Maneuver,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Sas::Off => "Off",
            Sas::Hold => "Hold",
            Sas::Prograde => "Prograde",
            Sas::Retrograde => "Retrograde",
            Sas::Normal => "Normal",
            Sas::AntiNormal => "Anti-normal",
            Sas::RadialOut => "Radial out",
            Sas::RadialIn => "Radial in",
            Sas::Target => "Moon",
            Sas::AntiTarget => "Away from Moon",
            Sas::Maneuver => "Burn",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Sas::Off => "off",
            Sas::Hold => "hold",
            Sas::Prograde => "pro",
            Sas::Retrograde => "retro",
            Sas::Normal => "normal",
            Sas::AntiNormal => "anti",
            Sas::RadialOut => "out",
            Sas::RadialIn => "in",
            Sas::Target => "target",
            Sas::AntiTarget => "untarget",
            Sas::Maneuver => "burn",
        }
    }

    pub fn from_key(k: &str) -> Option<Sas> {
        Sas::ALL.into_iter().find(|s| s.key() == k)
    }
}

/// A burn planned as instant at `at` (space clock), changing the velocity against `body` by
/// `dv` (inertial axes).
#[derive(Debug, Clone, PartialEq)]
pub struct Burn {
    pub name: &'static str,
    pub body: String,
    pub at: f64,
    pub dv: DVec3,
    /// Lit at (space clock).
    pub ignite: f64,
    /// Once lit: the change of velocity the engines have given so far (inertial). The burn
    /// ends when it matches `dv`, which keeps gravity out of the count and so lands a long
    /// burn centred on its planned moment like the impulse the planner meant.
    pub done: Option<DVec3>,
}

/// Where the test pilot's program is.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Step {
    #[default]
    Idle,
    Ascent,
    PlanTli,
    Burn(Burn),
    /// Out to the Moon; a correction once at `fix_at` if needed.
    Coast {
        fix_at: f64,
        fixed: bool,
    },
    PlanLoi,
    /// In orbit round the Moon: at `at` the descent orbit burn (until `lowered`), then the
    /// braking for the descent near the low point.
    Orbiting {
        at: f64,
        lowered: bool,
    },
    Descent,
    Landed,
    Stopped(String),
}

/// The flight's attitude hold, warp and test pilot.
#[derive(Resource, Debug, Default)]
pub struct MoonPilot {
    pub body: Option<Entity>,
    /// The test pilot flies (otherwise you do, with the holds to help).
    pub auto: bool,
    pub step: Step,
    pub sas: Sas,
    /// The burn shown on the navball (the test pilot's next, or none).
    pub plan: Option<Burn>,
    /// What happened, newest last.
    pub log: Vec<String>,
    /// The held attitude for [`Sas::Hold`].
    hold: Option<Quat>,
    /// The flight screen asked the test pilot to take over or hand back.
    pub toggle: bool,
    /// Pass over the Moon predicted after the last burn, m.
    pub pass_m: Option<f64>,
    /// Seconds the program has spent in its descent.
    descent_s: f32,
    /// The program wants this throttle (it owns the throttle while auto).
    throttle: f32,
    /// The space clock at the start of the flight (mission time zero).
    pub t0: f64,
    /// When the engines were last lit or staged (space clock), so a stage is not dropped
    /// before its engines have spooled up.
    lit_at: f64,
    /// Course corrections flown on the way out.
    corrections: u32,
    /// Notes made in all (the log keeps the last few).
    pub notes: usize,
}

impl MoonPilot {
    pub fn clear(&mut self) {
        *self = MoonPilot::default();
    }

    /// Hold the nose to `s` (picking Hold again lets go).
    pub fn choose(&mut self, s: Sas) {
        self.sas = if self.sas == s && s == Sas::Hold {
            Sas::Off
        } else {
            s
        };
        self.hold = None;
    }

    /// The mission clock at space clock `t` ("T+1d 02:13:44"), or "" before lift-off.
    pub fn mission_time(&self, t: f64) -> String {
        if self.t0 == 0.0 {
            String::new()
        } else {
            mission_clock(t - self.t0)
        }
    }

    fn note(&mut self, t: f64, s: impl Into<String>) {
        let s = s.into();
        engine::core::log::info!("moon pilot: {s}");
        if self.t0 == 0.0 {
            self.t0 = t;
        }
        self.log
            .push(format!("{}  {s}", mission_clock(t - self.t0)));
        self.notes += 1;
        if self.log.len() > 6 {
            self.log.remove(0);
        }
    }

    /// What the test pilot is doing, in words.
    pub fn doing(&self) -> String {
        match &self.step {
            Step::Idle => String::new(),
            Step::Ascent => "Ascent to a 185 km parking orbit".into(),
            Step::PlanTli => "Planning the burn to the Moon".into(),
            Step::Burn(b) if b.done.is_some() => format!("Burning: {}", b.name),
            Step::Burn(b) => format!("Turning for the {}", b.name),
            Step::Coast { .. } => "Coasting to the Moon".into(),
            Step::PlanLoi => "Planning the lunar orbit insertion".into(),
            Step::Orbiting { lowered: false, .. } => "In lunar orbit".into(),
            Step::Orbiting { lowered: true, .. } => "Falling toward the low point to brake".into(),
            Step::Descent => "Powered descent".into(),
            Step::Landed => "Landed on the Moon".into(),
            Step::Stopped(why) => format!("Stopped: {why}"),
        }
    }
}

/// Mission time as T+ days, hours, minutes and seconds.
pub fn mission_clock(s: f64) -> String {
    let s = s.max(0.0);
    let (d, h, m, sec) = (
        (s / 86_400.0).floor(),
        ((s % 86_400.0) / 3_600.0).floor(),
        ((s % 3_600.0) / 60.0).floor(),
        (s % 60.0).floor(),
    );
    if d > 0.0 {
        format!("T+{d:.0}d {h:02.0}:{m:02.0}:{sec:02.0}")
    } else {
        format!("T+{h:02.0}:{m:02.0}:{sec:02.0}")
    }
}

/// Start the flight's pilot: the ascent guidance when the test pilot flies.
pub fn begin(world: &mut World, body: Entity, manual: bool) {
    let mut ap = MoonPilot {
        body: Some(body),
        auto: !manual,
        t0: world.resource::<SpaceClock>().seconds,
        ..Default::default()
    };
    if !manual {
        world
            .entity_mut(body)
            .insert(AscentGuidance::circular(PARKING_M, AZIMUTH_DEG as f32));
        ap.step = Step::Ascent;
        let t = world.resource::<SpaceClock>().seconds;
        ap.note(
            t,
            "Lift-off sequence started: ascent to a 185 km parking orbit due east",
        );
    }
    world.insert_resource(ap);
}

/// The next launch window to the Moon from the site due east, from `from` (space clock),
/// in daylight there if one comes within a fortnight.
pub fn daylight_window(bodies: &[CelestialBody], from: f64) -> Option<f64> {
    let earth = bodies.iter().position(|b| b.name == "Earth")?;
    let moon = bodies.iter().position(|b| b.name == "Moon")?;
    let lead = 2.0 * 3600.0 + 3.0 * engine_space::DAY;
    let all = trip::launch_windows(
        bodies,
        earth,
        moon,
        SITE_LAT_DEG,
        SITE_LON_DEG,
        AZIMUTH_DEG,
        from,
        lead,
        14.0,
    );
    let local = |t: f64| (t / 3600.0 + 12.0 + SITE_LON_DEG / 15.0).rem_euclid(24.0);
    all.iter()
        .copied()
        .find(|&t| (8.0..15.0).contains(&local(t)))
        .or(all.first().copied())
}

/// The ship as the planners see it: (position, velocity) against `body`, inertial axes.
pub(crate) fn rv_against(
    space: &SpaceState,
    gravity: &Gravity,
    p: DVec3,
    v: Vec3,
    body: &str,
) -> Option<(DVec3, DVec3)> {
    let anchor = &space.bodies[space.anchor?];
    let b = space.body(body)?;
    let r = space.to_inertial(p) - b.inertial_position;
    let v = space.world_from_inertial.0.inverse() * gravity.inertial_velocity(p, v)
        + anchor.inertial_velocity
        - b.inertial_velocity;
    Some((r, v))
}

/// The steering's roll reference for a craft whose sky is `up`: creator rockets fly with
/// their +Z side (the belly) toward the ground, as the ascent guidance turns them over
/// (`roll_ref`), so their top (-Z, up on the navball) faces the sky in every phase and the
/// ball reads sky over ground.
fn belly_down(up: DVec3) -> Vec3 {
    -up.as_vec3()
}

/// The next time warp up or down the steps.
pub fn step_warp(warp: f64, up: bool) -> f64 {
    if up {
        WARPS
            .iter()
            .copied()
            .find(|&w| w > warp + 1e-6)
            .unwrap_or(warp)
    } else {
        WARPS
            .iter()
            .rev()
            .copied()
            .find(|&w| w < warp - 1e-6)
            .unwrap_or(1.0)
    }
}

/// Warp to use with `left` seconds to the next event: the highest that leaves a few frames.
fn warp_for(left: f64) -> f64 {
    let mut w = 1.0;
    for &k in &WARPS {
        if left > k * 1.5 + TURN_LEAD_S {
            w = k;
        }
    }
    w
}

/// Time warp coasting toward a boundary `left` seconds away: as high as still lands near it
/// (about three real seconds out), never below 10 while short of it.
fn coast_warp(left: f64) -> f64 {
    let mut w: f64 = 10.0;
    for &k in &WARPS {
        if left > k * 3.0 {
            w = w.max(k);
        }
    }
    w.min(100_000.0)
}

/// The planners' list of bodies and the indices of Earth and the Moon.
pub(crate) fn bodies_of(world: &mut World) -> Option<(Vec<CelestialBody>, usize, usize)> {
    let mut q = world.query::<&CelestialBody>();
    let list: Vec<CelestialBody> = q.iter(world).cloned().collect();
    let earth = list.iter().position(|b| b.name == "Earth")?;
    let moon = list.iter().position(|b| b.name == "Moon")?;
    Some((list, earth, moon))
}

/// Vacuum thrust of the engines staged and not run dry (burning or not), N, and their
/// thrust-weighted vacuum Isp, s.
pub fn available_thrust(rocket: &Rocket) -> (f32, f32) {
    let (mut f, mut flow) = (0.0f32, 0.0f32);
    for &i in &rocket.parts {
        let run = &rocket.engines[i];
        let Some(e) = rocket.design.parts[i].engine.as_ref() else {
            continue;
        };
        if run.lit && !run.flamed_out {
            let t = e.thrust_vac_n * e.share(run.nozzles);
            f += t;
            flow += t / e.isp_vac_s.max(1.0);
        }
    }
    (f, if flow > 0.0 { f / flow } else { 320.0 })
}

/// How far the craft reaches below its origin, nose up: its leg pads when it has legs, else
/// its lowest part, m.
fn bottom_m(rocket: &Rocket) -> f64 {
    let mut low = 0.0f32;
    let mut feet = None::<f32>;
    for &i in &rocket.parts {
        let p = &rocket.design.parts[i];
        if let Some(l) = &p.legs {
            let y = (p.position + p.rotation * l.foot_m).y;
            feet = Some(feet.map_or(y, |f| f.min(y)));
        }
        let axis = p.rotation * Vec3::Y;
        let side = (1.0 - axis.y * axis.y).max(0.0).sqrt();
        low = low.min(p.position.y - 0.5 * p.length_m * axis.y.abs() - p.radius_m * side);
    }
    -feet.unwrap_or(low) as f64
}

/// The lowest throttle the lit engines run at (0 with none).
fn lowest_throttle(rocket: &Rocket) -> f32 {
    rocket
        .parts
        .iter()
        .filter(|&&i| rocket.engines[i].lit && !rocket.engines[i].flamed_out)
        .filter_map(|&i| rocket.design.parts[i].engine.as_ref())
        .map(|e| e.throttle_min)
        .fold(0.0, f32::max)
}

/// Can the craft turn without its engines (attitude thrusters or reaction wheels)?
fn attitude_control(rocket: &Rocket) -> bool {
    rocket.parts.iter().any(|&i| {
        let p = &rocket.design.parts[i];
        p.rcs.is_some() || p.wheel.is_some()
    })
}

/// Acceleration at full thrust now, m/s².
fn full_accel(rocket: &Rocket) -> f64 {
    let (f, _) = available_thrust(rocket);
    (f / rocket.telemetry.mass_kg.max(1.0)).max(0.01) as f64
}

/// Seconds to burn `dv` with the engines staged now, at full throttle.
fn burn_time(rocket: &Rocket, dv: f64) -> f64 {
    let (m, ..) = rocket.mass_properties();
    let (f, isp_s) = available_thrust(rocket);
    let f = f.max(1.0) as f64;
    let isp = isp_s as f64 * 9.80665;
    // Rocket equation for the mass burned, at an assumed vacuum exhaust speed.
    let burned = m as f64 * (1.0 - (-dv / isp).exp());
    burned * isp / f
}

/// The program's planning steps, which need the whole world (`World` for the planners).
pub fn plan(world: &mut World) {
    if !world.resource::<SpaceFlight>().on() {
        return;
    }
    let (body, step) = {
        let p = world.resource::<MoonPilot>();
        (p.body, p.step.clone())
    };
    let Some(body) = body else { return };
    if !matches!(step, Step::PlanTli | Step::PlanLoi | Step::Coast { .. }) {
        return;
    }
    let t = world.resource::<SpaceClock>().seconds;
    let Some((list, earth, moon)) = bodies_of(world) else {
        return;
    };
    let (Some(tf), Some(vel)) = (
        world.get::<Transform>(body).copied(),
        world.get::<Velocity>(body).copied(),
    ) else {
        return;
    };
    let space = world.resource::<SpaceState>().clone();
    let gravity = world.resource::<Gravity>().clone();
    let rocket = world.get::<Rocket>(body).cloned();
    let Some(rocket) = rocket else { return };
    let mut pilot = world.resource_mut::<MoonPilot>();
    match step {
        Step::PlanTli => {
            let Some((r, v)) = rv_against(&space, &gravity, tf.translation, vel.linear, "Earth")
            else {
                return;
            };
            let park = Conic::new(r, v, list[earth].mu, t);
            let Some(plan) = trip::plan_moon_transfer(
                &list,
                earth,
                moon,
                &park,
                t + 2.0 * TURN_LEAD_S,
                PERILUNE_M,
                false,
            ) else {
                pilot.step = Step::Stopped("no transfer to the Moon from this orbit".into());
                return;
            };
            let dv = plan.burn.dv.length();
            if (rocket.telemetry.total_delta_v_mps as f64) < dv {
                pilot.note(
                    t,
                    format!(
                        "Not enough Δv to reach the Moon: {:.0} m/s needed, {:.0} left",
                        dv, rocket.telemetry.total_delta_v_mps
                    ),
                );
            }
            let bt = burn_time(&rocket, dv);
            pilot.pass_m = Some(plan.perilune.height_m);
            pilot.note(
                t,
                format!(
                    "Transfer planned: {:.0} m/s in {:.0} min, a {:.1} day trip passing {:.0} km over the Moon",
                    dv,
                    (plan.burn.at - t) / 60.0,
                    (plan.arrive - plan.burn.at) / engine_space::DAY,
                    plan.perilune.height_m / 1e3
                ),
            );
            let burn = Burn {
                name: "translunar injection",
                body: "Earth".into(),
                at: plan.burn.at,
                dv: plan.burn.dv,
                ignite: plan.burn.at - 0.5 * bt,
                done: None,
            };
            pilot.plan = Some(burn.clone());
            pilot.step = Step::Burn(burn);
        }
        Step::Coast { fix_at, fixed } => {
            // Into the Moon's sphere: plan the insertion.
            if space.anchor.map(|i| space.bodies[i].name.as_str()) == Some("Moon") {
                pilot.step = Step::PlanLoi;
                return;
            }
            if fixed || t < fix_at {
                return;
            }
            let Some((r, v)) = rv_against(&space, &gravity, tf.translation, vel.linear, "Earth")
            else {
                return;
            };
            // Where the ship will be when it burns (two-body for those few minutes).
            let (re, ve) = Conic::new(r, v, list[earth].mu, t).state_at(t + TURN_LEAD_S);
            let coast = Conic::new(re, ve, list[earth].mu, t + TURN_LEAD_S);
            let until = t + 3.0 * engine_space::DAY;
            let legs = predict(&list, earth, coast, until, 4);
            let pass = pass_of(&list, &legs, moon);
            let off = pass
                .as_ref()
                .map_or(f64::INFINITY, |p| (p.height_m - PERILUNE_M).abs());
            if off < 25_000.0 {
                pilot.note(
                    t,
                    format!(
                        "Midcourse: on course, passing {:.0} km up; no correction",
                        pass.map_or(0.0, |p| p.height_m) / 1e3
                    ),
                );
                pilot.step = Step::Coast {
                    fix_at,
                    fixed: true,
                };
                return;
            }
            let miss = |legs: &[engine_space::rails::Leg]| -> Option<Vec<f64>> {
                pass_of(&list, legs, moon).map(|p| vec![(p.height_m - PERILUNE_M) / 1_000.0])
            };
            let fix =
                trip::plan_correction(&list, earth, &coast, until, 4, DVec3::ZERO, &miss, &[2.0]);
            match fix {
                Some(b) if b.dv.length() > 0.2 => {
                    let bt = burn_time(&rocket, b.dv.length());
                    pilot.note(
                        t,
                        format!("Midcourse correction planned: {:.1} m/s", b.dv.length()),
                    );
                    let burn = Burn {
                        name: "midcourse correction",
                        body: "Earth".into(),
                        at: coast.epoch,
                        dv: b.dv,
                        ignite: coast.epoch - 0.5 * bt,
                        done: None,
                    };
                    pilot.plan = Some(burn.clone());
                    pilot.step = Step::Burn(burn);
                }
                _ => {
                    pilot.step = Step::Coast {
                        fix_at,
                        fixed: true,
                    };
                }
            }
        }
        Step::PlanLoi => {
            let Some((r, v)) = rv_against(&space, &gravity, tf.translation, vel.linear, "Moon")
            else {
                return;
            };
            let mu = list[moon].mu;
            let o = Conic::new(r, v, mu, t);
            if r.dot(v) >= 0.0 {
                pilot.step = Step::Stopped("already past the Moon's low point".into());
                return;
            }
            // The pass as the rails will fly it: near the edge of the Moon's sphere Earth still
            // pulls hard enough to move the low point by hundreds of km over the hours down.
            let e = t + TURN_LEAD_S;
            let (re, ve) = o.state_at(e);
            let coast = Conic::new(re, ve, mu, e);
            let until = t + 2.0 * engine_space::DAY;
            let legs = predict(&list, moon, coast, until, 3);
            let Some(pass) = pass_of(&list, &legs, moon) else {
                pilot.step = Step::Stopped("no pass of the Moon ahead".into());
                return;
            };
            let off = pass.height_m - PERILUNE_M;
            if off.abs() > 20_000.0 && pass.t - t > 3_600.0 && pilot.corrections < 6 {
                // Trim it, starting from a push sideways to the path (toward the Moon lowers
                // the pass) sized on the two-body orbit.
                let inward = (-re).reject_from(ve).normalize_or_zero();
                let h0 = re.cross(ve);
                let low = |k: f64| {
                    let c = Conic::new(re, ve + inward * k, mu, e);
                    c.periapsis() * re.cross(c.velocity).dot(h0).signum() - o.periapsis() + off
                };
                let (mut a, mut b) = if off > 0.0 {
                    (0.0, 3_000.0)
                } else {
                    (-3_000.0, 0.0)
                };
                for _ in 0..60 {
                    let m = 0.5 * (a + b);
                    if low(m) > 0.0 {
                        a = m;
                    } else {
                        b = m;
                    }
                }
                let guess = inward * 0.5 * (a + b);
                let miss = |legs: &[engine_space::rails::Leg]| -> Option<Vec<f64>> {
                    pass_of(&list, legs, moon).map(|p| vec![(p.height_m - PERILUNE_M) / 1_000.0])
                };
                let dv = trip::plan_correction(&list, moon, &coast, until, 3, guess, &miss, &[2.0])
                    .map_or(guess, |b| b.dv);
                let bt = burn_time(&rocket, dv.length());
                pilot.note(
                    t,
                    format!(
                        "Approach correction planned: {:.0} m/s, the pass was {:.0} km up",
                        dv.length(),
                        pass.height_m / 1e3
                    ),
                );
                let burn = Burn {
                    name: "approach correction",
                    body: "Moon".into(),
                    at: e,
                    dv,
                    ignite: e - 0.5 * bt,
                    done: None,
                };
                pilot.plan = Some(burn.clone());
                pilot.step = Step::Burn(burn);
                return;
            }
            // Into a circle at the low point.
            let Some(leg) = legs.iter().find(|l| l.body == moon) else {
                return;
            };
            let at = pass.t;
            let (rp, vp) = trip::leg_state_at(leg, at);
            let want = (mu / rp.length()).sqrt();
            let dv = vp.normalize() * (want - vp.length());
            let bt = burn_time(&rocket, dv.length());
            pilot.note(
                t,
                format!(
                    "Lunar orbit insertion planned: {:.0} m/s at {:.0} km up",
                    dv.length(),
                    pass.height_m / 1e3
                ),
            );
            let burn = Burn {
                name: "lunar orbit insertion",
                body: "Moon".into(),
                at,
                dv,
                ignite: at - 0.5 * bt,
                done: None,
            };
            pilot.plan = Some(burn.clone());
            pilot.step = Step::Burn(burn);
        }
        _ => {}
    }
}

/// Keys for the holds and the warp, and the test pilot's flying: burns, staging and the
/// descent. Runs each frame after the flight's own pilot (which reads your stick).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fly(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    time: Res<Time>,
    flight: Res<SpaceFlight>,
    space: Res<SpaceState>,
    gravity: Res<Gravity>,
    ground: Res<Ground>,
    mut clock: ResMut<SpaceClock>,
    mut pilot: ResMut<MoonPilot>,
    mut commands: Commands,
    mut ships: Query<(
        &Transform,
        &Velocity,
        &mut Rocket,
        &mut VehicleControls,
        Option<&AscentGuidance>,
    )>,
) {
    if !flight.on() {
        return;
    }
    let Some(body) = pilot.body else { return };
    let Ok((tf, vel, mut rocket, mut c, ascent)) = ships.get_mut(body) else {
        return;
    };
    let t = clock.seconds;
    let pressed = |k: KeyCode| keys.as_ref().is_some_and(|i| i.just_pressed(k));
    // Time warp: `.` faster, `,` slower (and the test pilot's own, below).
    if pressed(KeyCode::Period) {
        clock.warp = step_warp(clock.warp, true);
    }
    if pressed(KeyCode::Comma) {
        clock.warp = step_warp(clock.warp, false);
    }
    // P: the test pilot takes over (from orbit or the pad) or hands back.
    if pressed(KeyCode::P) || std::mem::take(&mut pilot.toggle) {
        pilot.auto = !pilot.auto;
        if pilot.auto && matches!(pilot.step, Step::Idle | Step::Stopped(_)) {
            pilot.step = if rocket.clamped {
                commands
                    .entity(body)
                    .insert(AscentGuidance::circular(PARKING_M, AZIMUTH_DEG as f32));
                Step::Ascent
            } else {
                Step::PlanTli
            };
        }
        let s = if pilot.auto {
            "Test pilot flying"
        } else {
            "You fly"
        };
        pilot.note(t, s);
    }
    // T: hold; the number keys pick the holds on the navball.
    for (k, s) in [
        (KeyCode::T, Sas::Hold),
        (KeyCode::Digit1, Sas::Prograde),
        (KeyCode::Digit2, Sas::Retrograde),
        (KeyCode::Digit3, Sas::Normal),
        (KeyCode::Digit4, Sas::AntiNormal),
        (KeyCode::Digit5, Sas::RadialOut),
        (KeyCode::Digit6, Sas::RadialIn),
        (KeyCode::Digit7, Sas::Target),
        (KeyCode::Digit8, Sas::Maneuver),
    ] {
        if pressed(k) {
            pilot.choose(s);
        }
    }
    let p = tf.translation;
    let anchor = space.anchor.map(|i| &space.bodies[i]);
    let up = anchor.map_or(DVec3::Y, |b| (p - b.world_position).normalize_or(DVec3::Y));
    // Orbital velocity in world axes (against the anchor, without the frame's turn).
    let v_orbit = gravity.inertial_velocity(p, vel.linear);
    let nose = (tf.rotation * Vec3::Y).as_dvec3();

    if !pilot.auto {
        // Your stick drops a direction hold back to a plain hold.
        let stick = c.pitch.abs() + c.yaw.abs() + c.steer.abs() > 0.05;
        if stick && !matches!(pilot.sas, Sas::Off | Sas::Hold) {
            pilot.sas = Sas::Hold;
        }
        if stick || pilot.sas == Sas::Off {
            pilot.hold = None;
            rocket.steer = Steer::Manual;
            rocket.sas = pilot.sas != Sas::Off;
            return;
        }
        let want = match pilot.sas {
            Sas::Hold => {
                let q = *pilot.hold.get_or_insert(tf.rotation);
                Some((q * Vec3::Y).as_dvec3())
            }
            s => hold_direction(s, p, v_orbit, up, &space, pilot.plan.as_ref()),
        };
        if let Some(d) = want {
            rocket.steer = Steer::Point {
                direction: d.as_vec3(),
                up: belly_down(up),
            };
        }
        // Burning while warped flies nothing: back to real time.
        if c.throttle > 0.0 && clock.warp > 1.0 && !rocket.clamped {
            clock.warp = 1.0;
        }
        return;
    }

    // The test pilot.
    let dt = time.delta_secs();
    let step = pilot.step.clone();
    match step {
        Step::Ascent => {
            if let Some(g) = ascent {
                match g.phase {
                    AscentPhase::Orbit => {
                        commands.entity(body).remove::<AscentGuidance>();
                        c.throttle = 0.0;
                        pilot.note(
                            t,
                            format!(
                                "In orbit at {:.0} km",
                                rocket.telemetry.altitude_m.max(0.0) / 1e3
                            ),
                        );
                        pilot.step = Step::PlanTli;
                    }
                    AscentPhase::Failed => {
                        commands.entity(body).remove::<AscentGuidance>();
                        pilot.step = Step::Stopped("ran out of propellant before orbit".into());
                    }
                    _ => {}
                }
            }
        }
        Step::Burn(mut b) => {
            let to_world = space.world_from_inertial.0;
            match b.done {
                None => {
                    let dir = (to_world * b.dv).normalize_or(nose);
                    rocket.steer = Steer::Point {
                        direction: dir.as_vec3(),
                        up: belly_down(up),
                    };
                    c.throttle = 0.0;
                    let left = b.ignite - t;
                    clock.warp = warp_for(left);
                    let off = nose.angle_between(dir).to_degrees();
                    // A craft with no thrusters or wheels cannot turn coasting: it lights on
                    // time and its engines' swivel turns it (at low thrust until it points).
                    let can_turn = attitude_control(&rocket);
                    if left <= 0.0 && (off < IGNITE_OFF_DEG || !can_turn || left < -120.0) {
                        clock.warp = 1.0;
                        b.done = Some(DVec3::ZERO);
                        pilot.lit_at = t;
                        pilot.note(t, format!("Ignition: {}", b.name));
                    }
                    pilot.step = Step::Burn(b);
                }
                Some(done) => {
                    clock.warp = 1.0;
                    // What the engines gave this frame, from thrust over mass along the nose.
                    let push =
                        (rocket.telemetry.thrust_n / rocket.telemetry.mass_kg.max(1.0)) as f64;
                    let done = done + to_world.inverse() * (nose * push * dt as f64);
                    b.done = Some(done);
                    let left = to_world * (b.dv - done);
                    let dir = left;
                    let accel = full_accel(&rocket);
                    // Past the target (the remaining change points back): cut off.
                    let past = (b.dv - done).dot(b.dv) <= 0.0;
                    if left.length() < 0.3 || past {
                        c.throttle = 0.0;
                        pilot.plan = None;
                        pilot.note(
                            t,
                            format!("Cut-off: {}, {:.1} m/s left over", b.name, left.length()),
                        );
                        pilot.step = match b.name {
                            // A while in the circle, then down to the low pass.
                            "lunar orbit insertion" => Step::Orbiting {
                                at: t + 1_200.0,
                                lowered: false,
                            },
                            "descent orbit insertion" => {
                                // Brake so the forward speed is gone about at the low point.
                                let mu = anchor.map_or(4.9e12, |a| a.mu);
                                let (r, v) = rv_against(&space, &gravity, p, vel.linear, "Moon")
                                    .unwrap_or((DVec3::Y, DVec3::X));
                                let o = Conic::new(r, v, mu, t);
                                let low = next_low_point(&o, t);
                                let (_, vp) = o.state_at(low);
                                let accel = full_accel(&rocket);
                                let t_brake = vp.length() / (0.85 * accel);
                                Step::Orbiting {
                                    at: low - 0.55 * t_brake,
                                    lowered: true,
                                }
                            }
                            _ => {
                                // Look again a while later: each correction is smaller, and a
                                // third one is the last on the way out.
                                if b.name.ends_with("correction") {
                                    pilot.corrections += 1;
                                }
                                let wait = if pilot.corrections == 0 { 0.4 } else { 0.5 };
                                Step::Coast {
                                    fix_at: t + wait * engine_space::DAY,
                                    fixed: pilot.corrections >= 3,
                                }
                            }
                        };
                        return;
                    }
                    rocket.steer = Steer::Point {
                        direction: dir.normalize().as_vec3(),
                        up: belly_down(up),
                    };
                    // Ease off over the last second so the cut-off lands close, and burn
                    // gently while the nose is still coming round to the burn.
                    let off = nose.angle_between(dir).to_degrees();
                    let align = (1.0 - (off - 5.0) / 15.0).clamp(0.15, 1.0);
                    c.throttle = ((left.length() / accel).clamp(0.05, 1.0) * align) as f32;
                    stage_when_spent(&mut rocket, &mut pilot, t);
                    if available_thrust(&rocket).0 < 1.0
                        && t - pilot.lit_at > 5.0
                        && rocket.next_stage >= rocket.design.sequence().len()
                    {
                        c.throttle = 0.0;
                        pilot.step = Step::Stopped(format!(
                            "out of propellant {:.0} m/s short in the {}",
                            (b.dv - done).length(),
                            b.name
                        ));
                        return;
                    }
                    pilot.step = Step::Burn(b);
                }
            }
        }
        Step::Coast { fix_at, fixed } => {
            c.throttle = 0.0;
            rocket.steer = Steer::Point {
                direction: v_orbit.normalize_or(nose).as_vec3(),
                up: belly_down(up),
            };
            // Out to the correction, then to the edge of the Moon's sphere of influence (the
            // world re-anchors on the Moon there and the planner takes over).
            let to_soi = space
                .body("Moon")
                .map(|m| {
                    let d = (m.world_position - p).length() - 0.97 * MOON_SOI_M;
                    d / (v_orbit.length() + 1.0)
                })
                .unwrap_or(f64::INFINITY);
            if fixed || to_soi < fix_at - t {
                // Straight on to the sphere: real time is only needed at the switch itself.
                clock.warp = coast_warp(to_soi);
            } else {
                clock.warp = warp_for((fix_at - t).max(0.0)).min(100_000.0);
            }
        }
        Step::Orbiting { at, lowered } => {
            c.throttle = 0.0;
            let left = at - t;
            clock.warp = warp_for(left).min(100.0);
            rocket.steer = Steer::Point {
                direction: (-vel.linear.as_dvec3()).normalize_or(-nose).as_vec3(),
                up: belly_down(up),
            };
            if left <= TURN_LEAD_S + 60.0 && !lowered {
                // The lander flies its own way down: a stage left over under it (the one that
                // brought it here) goes now, a minute before the burn.
                let left_stages = rocket.design.sequence().len();
                if rocket.next_stage + 1 == left_stages && rocket.stage_requests == 0 {
                    let (f, _) = available_thrust(&rocket);
                    if f > 0.0 {
                        rocket.stage();
                        pilot.lit_at = t;
                        pilot.note(t, "Lander away from the stage that brought it");
                    }
                }
            }
            if left <= TURN_LEAD_S && !lowered {
                // Down from the circle to a low point 15 km over the ground, half a turn on:
                // the start of a Hohmann transfer, retrograde.
                // Burned at the orbit's high point, so the low point lands where it is meant.
                if let (Some((r0, v0)), Some(a)) =
                    (rv_against(&space, &gravity, p, vel.linear, "Moon"), anchor)
                {
                    let o = Conic::new(r0, v0, a.mu, t);
                    let at = next_high_point(&o, t + TURN_LEAD_S);
                    let at = if at <= t + TURN_LEAD_S {
                        t + TURN_LEAD_S
                    } else {
                        at
                    };
                    let (r, v) = o.state_at(at);
                    let rp = a.radius_m + 15_000.0;
                    let ra = r.length();
                    let v_now = v.length();
                    let v_want = (a.mu * 2.0 * rp / (ra * (ra + rp))).sqrt();
                    let dv = -v.normalize() * (v_now - v_want).max(0.0);
                    let bt = burn_time(&rocket, dv.length());
                    pilot.note(
                        t,
                        format!("Descent orbit burn planned: {:.0} m/s", dv.length()),
                    );
                    let burn = Burn {
                        name: "descent orbit insertion",
                        body: "Moon".into(),
                        at,
                        dv,
                        ignite: at - 0.5 * bt,
                        done: None,
                    };
                    pilot.plan = Some(burn.clone());
                    pilot.step = Step::Burn(burn);
                }
            } else if left <= 0.0 && lowered {
                clock.warp = 1.0;
                pilot.descent_s = 0.0;
                pilot.note(t, "Braking for the descent");
                pilot.step = Step::Descent;
            }
        }
        Step::Descent => {
            clock.warp = 1.0;
            pilot.descent_s += dt;
            // From the feet (the craft's origin sits up in its cabin).
            let height = ground
                .0
                .height(p)
                .map(|h| p.y - h)
                .filter(|h| *h < 30_000.0)
                .unwrap_or(rocket.telemetry.altitude_m)
                - bottom_m(&rocket);
            let (dir, throttle, done) = descent(
                &rocket,
                vel.linear.as_dvec3(),
                up,
                height,
                anchor.map_or(1.62, |b| b.mu / (p - b.world_position).length_squared()),
                anchor.map_or(1_737_400.0, |b| (p - b.world_position).length()),
            );
            rocket.legs_down = height < 3_000.0;
            rocket.steer = Steer::Point {
                direction: dir.as_vec3(),
                up: belly_down(up),
            };
            c.throttle = throttle;
            stage_when_spent(&mut rocket, &mut pilot, t);
            let speed = vel.linear.length();
            if done {
                c.throttle = 0.0;
                pilot.note(t, format!("Touchdown at {speed:.1} m/s"));
                pilot.step = Step::Landed;
            } else if height < 3.0 && speed > 6.0 {
                c.throttle = 0.0;
                pilot.step = Step::Stopped(format!("hit the ground at {speed:.0} m/s"));
            } else if available_thrust(&rocket).0 < 1.0 && t - pilot.lit_at > 5.0 && height > 5.0 {
                pilot.step = Step::Stopped(format!(
                    "out of propellant {:.1} km up at {speed:.0} m/s",
                    height / 1e3
                ));
            }
        }
        Step::Landed => {
            c.throttle = 0.0;
            rocket.steer = Steer::Point {
                direction: up.as_vec3(),
                up: belly_down(up),
            };
        }
        Step::Stopped(_) | Step::Idle | Step::PlanTli | Step::PlanLoi => {
            c.throttle = 0.0;
            if matches!(step, Step::PlanTli | Step::PlanLoi) {
                clock.warp = 1.0;
            }
        }
    }
    // The rails (above 1.5×) fly a ship on its orbit, but forces still on it are applied for
    // the warped time: an engine spooling down or thrusters turning it would add their push
    // many times over. Real time until the engines are quiet and the ship is still.
    let still = rocket.telemetry.thrust_n < 1.0 && c.throttle == 0.0;
    if !still && clock.warp > 1.0 {
        clock.warp = 1.0;
    }
    pilot.throttle = c.throttle;
}

/// The next low point of a path round a body after `t` (radial speed going from in to out).
pub fn next_low_point(o: &Conic, t: f64) -> f64 {
    next_turn(o, t, 1.0)
}

/// When the orbit next passes its highest point (now if it never does).
pub fn next_high_point(o: &Conic, t: f64) -> f64 {
    next_turn(o, t, -1.0)
}

/// When the radial speed next turns from against `sign` to with it: from in to out for a low
/// point (`sign` 1), from out to in for a high point (-1).
fn next_turn(o: &Conic, t: f64, sign: f64) -> f64 {
    let radial = |s: f64| {
        let (r, v) = o.state_at(s);
        r.dot(v) * sign
    };
    let span = o.period().unwrap_or(2.0 * engine_space::DAY);
    let n = 128;
    let mut a = t;
    let mut ra = radial(a);
    for i in 1..=n {
        let b = t + span * i as f64 / n as f64;
        let rb = radial(b);
        if ra < 0.0 && rb >= 0.0 {
            let (mut lo, mut hi) = (a, b);
            for _ in 0..60 {
                let mid = 0.5 * (lo + hi);
                if radial(mid) < 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            return 0.5 * (lo + hi);
        }
        (a, ra) = (b, rb);
    }
    t
}

/// Press the next stage when the engines lit have run dry (with stages left): the craft drops
/// what is spent and lights what is next, as the test pilot on the test ground does.
fn stage_when_spent(rocket: &mut Rocket, pilot: &mut MoonPilot, t: f64) {
    let left = rocket.design.sequence().len();
    let (staged, _) = available_thrust(rocket);
    let burning = rocket.telemetry.thrust_n;
    if t - pilot.lit_at > 2.0
        && (staged < 1.0 || burning < 1.0)
        && rocket.next_stage < left
        && rocket.stage_requests == 0
    {
        rocket.stage();
        pilot.lit_at = t;
        pilot.note(
            t,
            format!(
                "Stage spent: next stage (thrust {:.0} kN, {:.0} kg propellant aboard)",
                burning / 1e3,
                rocket.telemetry.propellant_kg
            ),
        );
    }
}

/// The descent's guidance: the nose's direction, the throttle, and whether it is down.
///
/// Braking kills the speed along the ground with the sink rate held to a profile that comes
/// down to about 2 km as the forward speed dies; then straight down, the rate shrinking with
/// the height, to touch down at under 2 m/s.
fn descent(
    rocket: &Rocket,
    v: DVec3,
    up: DVec3,
    height: f64,
    g: f64,
    r: f64,
) -> (DVec3, f32, bool) {
    let a_max = full_accel(rocket);
    let vz = v.dot(up);
    let vh = v - up * vz;
    let speed_h = vh.length();
    // Gravity less what the forward speed holds up.
    let g_eff = (g - speed_h * speed_h / r).max(0.0);
    let down = height < 1.5 && v.length() < 2.5;
    if down {
        return (up, 0.0, true);
    }
    let low = lowest_throttle(rocket);
    if speed_h <= 40.0 {
        // Straight down, slower near the ground; stopping on a third of the spare thrust
        // leaves room for the engines' lag. The nose stays within 20° of straight up, leaning
        // only to kill the drift, so a pulse of thrust always pushes mostly upward.
        let want_vz =
            -(1.5 + 0.06 * height).min((2.0 * 0.3 * (a_max - g).max(0.2) * height).sqrt().max(1.5));
        let a_v = (g + 1.2 * (want_vz - vz)).max(0.0);
        let a_h = (0.4 * speed_h).min(0.3 * a_max);
        let lean = (a_h / g.max(0.1)).atan().min(20f64.to_radians());
        let across = -vh.normalize_or(DVec3::ZERO);
        let dir = (up * lean.cos() + across * lean.sin()).normalize_or(up);
        let mut throttle = (a_v / (a_max * lean.cos())).clamp(0.0, 1.0) as f32;
        // Engines that cannot throttle as low as wanted pulse: at their lowest while falling
        // faster than wanted, off otherwise.
        if throttle < low {
            throttle = if vz < want_vz { low } else { 0.0 };
        }
        return (dir, throttle, false);
    }
    // Braking: sink toward 2 km as the speed along the ground goes.
    let t_brake = speed_h / (0.85 * a_max).max(0.1);
    let want_vz = ((2_000.0 - height) / t_brake.max(20.0)).clamp(-60.0, 15.0);
    // Vertical acceleration to hold the sink rate, the rest of the thrust against the speed
    // along the ground. Never downward: an engine cannot pull down.
    let a_v = (g_eff + 1.2 * (want_vz - vz)).max(0.0).min(a_max);
    let a_h = (a_max * a_max - a_v * a_v).max(0.0).sqrt().min(speed_h);
    let a = up * a_v - vh.normalize_or(DVec3::ZERO) * a_h;
    let mut throttle = (a.length() / a_max).clamp(0.0, 1.0) as f32;
    if throttle < low {
        throttle = if vz < want_vz { low } else { 0.0 };
    }
    // Not below the ground with the nose: keep it in the upper half.
    let mut dir = a.normalize_or(up);
    if dir.dot(up) < 0.05 {
        dir = (dir + up * (0.05 - dir.dot(up))).normalize();
    }
    (dir, throttle, false)
}

/// The direction a hold points the nose: world axes.
pub fn hold_direction(
    sas: Sas,
    p: DVec3,
    v_orbit: DVec3,
    up: DVec3,
    space: &SpaceState,
    plan: Option<&Burn>,
) -> Option<DVec3> {
    let pro = v_orbit.normalize_or(DVec3::ZERO);
    let normal = up.cross(v_orbit).normalize_or(DVec3::ZERO);
    let radial = normal.cross(pro).normalize_or(up);
    let moon = space
        .body("Moon")
        .map(|b| (b.world_position - p).normalize_or(DVec3::ZERO));
    let d = match sas {
        Sas::Off | Sas::Hold => return None,
        Sas::Prograde => pro,
        Sas::Retrograde => -pro,
        Sas::Normal => normal,
        Sas::AntiNormal => -normal,
        Sas::RadialOut => radial,
        Sas::RadialIn => -radial,
        Sas::Target => moon?,
        Sas::AntiTarget => -moon?,
        Sas::Maneuver => (space.world_from_inertial.0 * plan?.dv).normalize_or(DVec3::ZERO),
    };
    (d.length_squared() > 0.5).then_some(d)
}

#[cfg(test)]
mod tests {
    use engine::core::time::{FixedTime, TimeSource};
    use engine::world::physics::{Collider, RigidBody};

    use super::*;
    use crate::space_flight::{Phase, SpaceFlight};

    /// The space flight's simulation: world, physics, vehicles, the space and terrain modules
    /// and the flight's own systems, stepped at 60 Hz, with the field's ground and the pad.
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(engine::world::WorldPlugin);
        app.add_plugins((
            engine_physics::PhysicsPlugin,
            engine_vehicles::VehiclesPlugin,
            engine_space::SpacePlugin,
            engine_terrain::TerrainPlugin,
        ));
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.world.resource_mut::<FixedTime>().set_hz(60.0);
        app.init_resource::<SpaceFlight>()
            .init_resource::<MoonPilot>()
            .add_systems(
                First,
                (
                    crate::space_flight::keep_ground,
                    crate::space_flight::water_near_ground,
                ),
            )
            .add_systems(
                Update,
                (fly, plan, crate::space_flight::leave_system).chain(),
            );
        app.world.spawn((
            Transform::from_xyz(0.0, -1.0, 0.0),
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(3000.0, 1.0, 3000.0)),
        ));
        let pad = crate::ground::PAD_CENTER;
        let top = crate::ground::PAD_TOP as f64;
        app.world.spawn((
            Transform::from_xyz(pad.x as f64, top * 0.5, pad.y as f64),
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(16.0, top as f32 * 0.5, 16.0)),
        ));
        app
    }

    fn launch(app: &mut App, preset: &str, manual: bool) -> Entity {
        crate::space_flight::enter(&mut app.world);
        let ed = crate::editor::Editor::new(preset);
        let at =
            crate::ground::start_of(&ed.design).as_dvec3() + DVec3::Y * (ed.lift as f64 + 0.02);
        let body = {
            let mut commands = app.world.commands();
            engine_vehicles::craft::compile::spawn(
                &mut commands,
                &ed.design,
                Transform::from_translation(at),
            )
        };
        app.world.flush();
        crate::space_flight::focus(&mut app.world, body);
        begin(&mut app.world, body, manual);
        body
    }

    #[test]
    fn a_space_flight_starts_at_a_window_and_goes_home_after() {
        let mut app = app();
        let body = launch(&mut app, "heavy_launcher", true);
        for _ in 0..30 {
            app.update();
        }
        let space = app.world.resource::<SpaceState>().clone();
        assert!(space.anchor.is_some(), "the space module anchors on Earth");
        assert!(space.at_home);
        let g = app.world.resource::<Gravity>().clone();
        assert!(!g.bodies.is_empty(), "gravity comes from the bodies");
        // The rocket stands on the pad (its origin is at its root part, high up the stack).
        let y = app.world.get::<Transform>(body).unwrap().translation.y;
        let v = app.world.get::<Velocity>(body).unwrap().linear.length();
        assert!(
            y > 1.0 && y < 120.0 && v < 0.5,
            "rocket at {y} m moving {v} m/s"
        );
        app.world.despawn(body);
        crate::space_flight::leave(&mut app.world);
        for _ in 0..10 {
            app.update();
        }
        assert_eq!(app.world.resource::<SpaceFlight>().phase, Phase::Off);
        assert!(
            app.world.resource::<Gravity>().bodies.is_empty(),
            "the field's gravity is back"
        );
    }

    /// Fly `preset` with the test pilot until `stop` says so or `frames` pass; prints the
    /// pilot's log as it goes. Returns the body.
    fn trip(app: &mut App, preset: &str, frames: usize, stop: impl Fn(&Step) -> bool) -> Entity {
        let body = launch(app, preset, false);
        let mut last = String::new();
        let mut logged = 0;
        for i in 0..frames {
            app.update();
            let p = app.world.resource::<MoonPilot>();
            let d = p.doing();
            if d != last {
                let alt = app
                    .world
                    .get::<Rocket>(body)
                    .map_or(0.0, |r| r.telemetry.altitude_m);
                let t = app.world.resource::<SpaceClock>().seconds - p.t0;
                eprintln!(
                    "frame {i} {}: {d} ({:.1} km up)",
                    mission_clock(t),
                    alt / 1e3
                );
                last = d;
            }
            let new = (p.notes - logged).min(p.log.len());
            for line in &p.log[p.log.len() - new..] {
                eprintln!("  {line}");
            }
            logged = p.notes;
            if i % 3000 == 0 {
                let clock = app.world.resource::<SpaceClock>();
                let space = app.world.resource::<SpaceState>();
                let tel = app.world.get::<engine_vehicles::VehicleTelemetry>(body);
                eprintln!(
                    "    frame {i}: {} warp {} anchor {:?} alt {:.0} km ap {:.0} pe {:.0} km rails {} spin {:.4} thrust {:.1} rcs {:.1} ground {:?} y {:.0}",
                    mission_clock(clock.seconds - p.t0),
                    clock.warp,
                    space.anchor.map(|a| space.bodies[a].name.clone()),
                    tel.map_or(0.0, |t| t.altitude_m) / 1e3,
                    tel.map_or(0.0, |t| t.apoapsis_m) / 1e3,
                    tel.map_or(0.0, |t| t.periapsis_m) / 1e3,
                    app.world
                        .get::<engine_space::rails::OnRails>(body)
                        .is_some(),
                    app.world
                        .get::<Velocity>(body)
                        .map_or(0.0, |v| v.angular.length()),
                    app.world
                        .get::<Rocket>(body)
                        .map_or(0.0, |r| r.telemetry.thrust_n),
                    app.world
                        .get::<Rocket>(body)
                        .map_or(0.0, |r| r.telemetry.rcs_push_n),
                    app.world.get::<Transform>(body).and_then(|t| app
                        .world
                        .resource::<Ground>()
                        .0
                        .height(t.translation)),
                    app.world
                        .get::<Transform>(body)
                        .map_or(0.0, |t| t.translation.y),
                );
            }
            if stop(&p.step) {
                break;
            }
        }
        body
    }

    /// The test pilot flies the heavy launcher into its parking orbit and plans the transfer.
    /// Long (a minute in release): `cargo test --release -p vehicle_creator -- --ignored`.
    #[test]
    #[ignore]
    fn the_test_pilot_reaches_orbit_and_plans_the_moon() {
        let mut app = app();
        let body = trip(&mut app, "heavy_launcher", 60 * 900, |s| {
            matches!(s, Step::Burn(_) | Step::Stopped(_))
        });
        let p = app.world.resource::<MoonPilot>();
        let alt = app
            .world
            .get::<Rocket>(body)
            .map_or(0.0, |r| r.telemetry.altitude_m);
        assert!(matches!(p.step, Step::Burn(_)), "{:?} at {alt} m", p.step);
    }

    /// The whole trip to the Moon's surface. Long: run by hand with `--ignored --nocapture`.
    #[test]
    #[ignore]
    fn the_test_pilot_flies_to_the_moon() {
        let preset = std::env::var("MOON_PRESET").unwrap_or_else(|_| "heavy_launcher".into());
        let mut app = app();
        trip(&mut app, &preset, 60 * 10_000, |s| {
            matches!(s, Step::Landed | Step::Stopped(_))
        });
        let p = app.world.resource::<MoonPilot>();
        assert!(matches!(p.step, Step::Landed), "{:?}", p.step);
    }
}
