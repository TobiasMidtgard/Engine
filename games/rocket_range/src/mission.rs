//! The trip to the Moon and back, flown by itself the way Apollo flew it, with the range's
//! heavy rocket: after the third stage's translunar injection the command and service
//! modules go on alone (Apollo 8's mission; the lander's mass stays with the spent stage).
//!
//! 1. **Parking orbit.** The translunar injection is planned out of it
//!    ([`engine_space::trip::plan_moon_transfer`]): the cheapest burn to the Moon in the next
//!    two turns, aimed off the Moon's center so the pass comes down to 111 km, going round
//!    the Moon retrograde.
//! 2. **TLI** on the third stage's second ignition, steered all the way by the velocity still
//!    to be gained toward the two-body (Lambert) path to the planned aim point and arrival
//!    time, cut off when that is gone (less the tail of the engine's spool-down).
//! 3. **Separation** of the capsule and service module from the spent stage.
//! 4. **Midcourse corrections** a day out and 8 hours before the Moon, each the smallest burn
//!    that puts the predicted pass back at 111 km over the planned point
//!    ([`engine_space::trip::plan_correction`]); skipped when under 1 m/s.
//! 5. **Lunar orbit insertion**, retrograde, centred on the pass, until the orbit's high point
//!    is down to 312 km (Apollo 8's 60 × 168 nmi); two turns later, at the low point, down
//!    to a circle at 111 km.
//! 6. **Trans-Earth injection** after two more turns: prograde, planned to bring the craft to
//!    the top of Earth's air in 60 hours with its vacuum perigee 39 km up (the −6.5° entry
//!    at 122 km), cut off at the planned energy. Corrections 15 hours out and 6 hours before
//!    the air.
//! 7. **Entry interface** at 122 km: the trip's end here (the lifting entry is next).
//!
//! The time warp is driven too: each event is reached at the highest warp that leaves a few
//! frames before it, and flown at real time from two minutes before (burns turn the ship
//! first). Every burn is flown by physics with the rocket's own engines; coasts go on the
//! rails, which feel Earth, Moon and Sun together.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use crate::artemis::{self, DroRef, a1};
use crate::entry::EntryGuidance;
use engine::prelude::*;
use engine::world::Gravity;
use engine::world::VehicleControls;
use engine::world::physics::Velocity;
use engine_space::rails::{Leg, predict};
use engine_space::trip::{
    self, MoonTransfer, Pass, pass_of, perigee_height, plan_correction, plan_moon_transfer,
    plan_trans_earth,
};
use engine_space::{CelestialBody, Conic, SpaceClock, SpaceState};
use engine_terrain::PlanetTerrain;
use engine_vehicles::VehicleForces;
use engine_vehicles::rocket::{AscentGuidance, Rocket, Steer};

/// How far off its burn's direction a ship may be to light its engine, degrees.
const IGNITE_OFF_DEG: f64 = 10.0;
/// How long past its time a burn waits for the ship to turn to it, s.
const HOLD_S: f64 = 120.0;

/// Real-time lead before each event: the ship turns to its burn attitude in it.
pub const LEAD_S: f64 = 120.0;
/// Real time before each burn to turn the ship to its attitude, s (the stack with the third
/// stage turns at a few tenths of a degree per second² on its attitude thrusters).
pub const TURN_S: f64 = 300.0;
/// Corrections smaller than this are flown on the attitude thrusters, m/s: the service
/// module's engine gives about 1 m/s just spooling up and down, so Apollo trimmed less than
/// that on the thrusters.
pub const SKIP_BELOW_MS: f64 = 1.0;
/// Corrections smaller than this are not flown at all, m/s.
pub const TRIM_BELOW_MS: f64 = 0.03;
const G0: f64 = 9.80665;

/// The warp steps the mission picks from.
const WARPS: [f64; 10] = [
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

/// How a burn is pointed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Aim {
    /// Along the velocity still to be gained toward the two-body path round `body` that
    /// reaches `point` at `arrive` (going round the way of `normal`).
    Lambert {
        body: usize,
        point: DVec3,
        arrive: f64,
        normal: DVec3,
    },
    /// Along the velocity against `body` (`sign` 1) or against it (−1).
    Along { body: usize, sign: f64 },
    /// Gain `dv` (inertial) against `body`, from the velocity at ignition.
    Gain { body: usize, dv: DVec3 },
    /// Push along `dv`'s direction, held fixed (inertial), for its size (with
    /// [`Cutoff::Flown`]): a burn through a close pass, where the velocity turns by degrees
    /// while it lasts and a gain measured from the velocity at ignition would chase the
    /// Moon's pull, or a small burn far out where no one body's conic holds the coast.
    Hold { body: usize, dv: DVec3 },
}

impl Aim {
    /// The body the burn is aimed against.
    pub fn body(&self) -> usize {
        match *self {
            Aim::Lambert { body, .. }
            | Aim::Along { body, .. }
            | Aim::Gain { body, .. }
            | Aim::Hold { body, .. } => body,
        }
    }
}

/// When a burn stops.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cutoff {
    /// The velocity to be gained is gone.
    Gained,
    /// The orbit round the body is bound with its high point at most this far from the center.
    ApoapsisBelow(f64),
    /// The orbit's low point is at least this far from the center.
    PeriapsisAbove(f64),
    /// The orbital energy against the body reaches this, J/kg.
    EnergyAbove(f64),
    /// The engines have given the planned speed (thrust over mass, summed), held along the
    /// aim's first direction: for small burns far from any one body, where the coast a
    /// [`Aim::Gain`] is measured against (a conic round one body) leaves out pulls as big as
    /// the burn's (Earth pulls 1.8e-4 m/s² at L2, a third of a 1.5 m/s burn over five minutes).
    Flown,
}

/// A planned burn.
#[derive(Debug, Clone, PartialEq)]
pub struct BurnSpec {
    pub name: &'static str,
    pub ignite: f64,
    pub aim: Aim,
    pub cutoff: Cutoff,
    /// The impulsive plan's size, m/s.
    pub planned_dv: f64,
    /// Flown on the attitude thrusters, pushing along the nose, not on the engine.
    pub rcs: bool,
}

/// What a burn did.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BurnRecord {
    pub name: &'static str,
    pub planned_dv: f64,
    /// Space clock at ignition and cut-off.
    pub ignite: f64,
    pub cutoff: f64,
    /// Speed the engines gave (thrust over mass, summed), m/s.
    pub flown_dv: f64,
    /// Velocity still to be gained at cut-off (Lambert and gain burns), m/s.
    pub left_ms: f64,
    /// The orbit round the burn's body after it: lowest and highest height over its surface,
    /// m (the highest infinite on an escape path).
    pub low_m: f64,
    pub high_m: f64,
}

/// Where the ship came in at the top of Earth's air.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EntryInterface {
    pub t: f64,
    pub height_m: f64,
    /// Inertial speed, m/s, and flight-path angle, degrees (negative: descending).
    pub speed_ms: f64,
    pub gamma_deg: f64,
}

/// What comes next.
#[derive(Debug, Clone, PartialEq)]
enum Task {
    /// Plan the translunar injection from the parking orbit.
    PlanTli,
    /// Fly a planned burn.
    Burn(BurnSpec),
    /// Drop the spent stage and light the service module's engine.
    Separate { at: f64 },
    /// Plan a correction toward the Moon at `at` (its ignition a few minutes on).
    CorrectToMoon { at: f64, name: &'static str },
    /// Plan the lunar orbit insertion an hour before the pass.
    PlanLoi { at: f64 },
    /// Plan the circularization at the low point after two turns.
    PlanLoi2 { at: f64 },
    /// Plan the trans-Earth injection.
    PlanTei { at: f64 },
    /// Plan a correction on the way home.
    CorrectHome { at: f64, name: &'static str },
    /// Leave the service module behind (a quarter of an hour before the air).
    SeparateSm { at: f64 },
    /// Wait for the top of the air.
    Entry { at: f64 },
    /// Artemis: drop the core stage and arm the upper stage's engine.
    SeparateCore { at: f64 },
    /// Artemis: plan the perigee raise at the first orbit's high point.
    PlanPrm { at: f64 },
    /// Artemis: plan the way out to the DRO (the translunar injection for the flyby that
    /// leads there).
    PlanWayOut { at: f64 },
    /// Artemis: plan the outbound powered flyby before the pass.
    PlanOpf { at: f64 },
    /// Artemis: a correction toward the DRO's insertion point.
    CorrectToDri { at: f64, name: &'static str },
    /// Artemis: plan the DRO insertion.
    PlanDri { at: f64 },
    /// Artemis: plan the way home (the departure from the DRO and the return flyby).
    PlanDrd { at: f64 },
    /// Artemis: plan the return powered flyby before the pass.
    PlanRpf { at: f64 },
}

impl Task {
    /// Planning it takes seconds to a minute and more (the searches round the flybys and the
    /// DRO): done off the frame, the ship coasting at real time till it is ready.
    fn heavy(&self) -> bool {
        matches!(
            self,
            Task::PlanWayOut { .. }
                | Task::PlanOpf { .. }
                | Task::CorrectToDri { .. }
                | Task::PlanDri { .. }
                | Task::PlanDrd { .. }
                | Task::PlanRpf { .. }
        )
    }

    /// When it comes due (space clock).
    fn at(&self) -> f64 {
        match self {
            Task::PlanTli => f64::NEG_INFINITY,
            Task::Burn(b) => b.ignite,
            Task::Separate { at }
            | Task::CorrectToMoon { at, .. }
            | Task::PlanLoi { at }
            | Task::PlanLoi2 { at }
            | Task::PlanTei { at }
            | Task::CorrectHome { at, .. }
            | Task::SeparateSm { at }
            | Task::Entry { at }
            | Task::SeparateCore { at }
            | Task::PlanPrm { at }
            | Task::PlanWayOut { at }
            | Task::PlanOpf { at }
            | Task::CorrectToDri { at, .. }
            | Task::PlanDri { at }
            | Task::PlanDrd { at }
            | Task::PlanRpf { at } => *at,
        }
    }
}

/// Where the trip is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MoonPhase {
    #[default]
    Parking,
    ToMoon,
    LunarOrbit,
    /// Artemis: in the distant retrograde orbit round the Moon.
    Dro,
    Home,
    /// Through Earth's air, the capsule flying its lift to the splash point
    /// ([`crate::entry::EntryGuidance`]).
    Entry,
    /// Down in the sea: the trip is done.
    Arrived,
    Failed,
}

/// A burn being flown.
#[derive(Debug, Clone, PartialEq)]
struct Active {
    spec: BurnSpec,
    record: BurnRecord,
    /// Velocity at ignition, inertial against the aim's body (gain burns).
    start_v: Option<DVec3>,
    /// Last thrust direction (inertial), held through the last few m/s.
    last_dir: DVec3,
    cut: bool,
    cut_at: f64,
    /// Nose off the wanted thrust direction while burning: sum and count (mean), and most,
    /// degrees.
    off: (f64, f64, f64),
}

/// Put this on a rocket in its parking orbit (with the simulation focus) to fly it to the
/// Moon and back.
#[derive(Component, Debug, Clone)]
pub struct MoonMission {
    pub perilune_m: f64,
    pub capture_apolune_m: f64,
    pub entry_perigee_m: f64,
    pub home_in_s: f64,
    /// Turns in the circular lunar orbit before the burn home.
    pub turns: u32,
    pub phase: MoonPhase,
    pub tli: Option<MoonTransfer>,
    /// The pass as planned now (after corrections), and as flown (predicted an hour out
    /// from the real state, when the insertion is planned).
    pub planned_pass: Option<Pass>,
    pub flown_pass: Option<Pass>,
    /// The way home as planned after the burn home: entry time and vacuum perigee.
    pub planned_entry: Option<(f64, f64)>,
    pub entry: Option<EntryInterface>,
    /// The splash point the entry guidance aims at (latitude, longitude, degrees).
    pub entry_target: Option<(f64, f64)>,
    /// The entry as it goes (the guidance's latest second), the parachutes, and the landing.
    pub entry_now: Option<crate::entry::EntrySample>,
    pub chutes_open: bool,
    /// The first parachute is out (noted with how far the guidance left it from the target).
    pub chutes_out: bool,
    pub landing: Option<crate::entry::Landing>,
    pub burns: Vec<BurnRecord>,
    pub notes: Vec<String>,
    /// When each note was made (space clock).
    pub noted_at: Vec<f64>,
    /// When the next real-time event is (the warp slows down for it).
    pub next_at: f64,
    queue: VecDeque<Task>,
    active: Option<Active>,
    /// Space clock time of the last space-state update (the world ↔ inertial mapping).
    mapped_at: f64,
    /// The perilune's position across the Moon's orbit plane (from the TLI plan) and that
    /// plane's normal there.
    pass_side: Option<(f64, DVec3)>,
    seen: Option<Seen>,
    /// The burn held at ignition until the ship has turned to it.
    held: Option<&'static str>,
    /// Artemis I's way, when this is that flight (else Apollo 8's).
    pub artemis: Option<ArtemisTrip>,
    /// How far from the entry interface to come down, m, and the ranges the entry guidance
    /// may pick from to put the splash in open sea.
    pub entry_range_m: (f64, f64, f64),
    /// Plan on the frame, however long it takes (tests: the same flight every run), instead
    /// of on a thread beside it.
    pub wait_for_plans: bool,
    /// A plan being worked out on a thread.
    pending: Option<Pending>,
}

/// What Artemis I's planning keeps between its steps.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ArtemisTrip {
    /// The DRO aimed at.
    pub dro: Option<DroRef>,
    /// When the insertion comes (as now planned), and the departure.
    pub t_dri: f64,
    pub t_drd: f64,
    /// The entry interface aimed at (the flight's own).
    pub t_ei: f64,
}

/// A plan worked out on a thread: the mission as the planner left it, and the tasks after.
type Planned = (MoonMission, Result<Vec<Task>, String>);

#[derive(Clone)]
struct Pending {
    what: String,
    slot: Arc<Mutex<Option<Planned>>>,
}

impl std::fmt::Debug for Pending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pending({})", self.what)
    }
}

impl Default for MoonMission {
    fn default() -> Self {
        Self {
            perilune_m: 111e3,
            capture_apolune_m: 312e3,
            entry_perigee_m: 39e3,
            home_in_s: 60.0 * 3600.0,
            turns: 2,
            phase: MoonPhase::Parking,
            tli: None,
            planned_pass: None,
            flown_pass: None,
            planned_entry: None,
            entry: None,
            entry_target: None,
            entry_now: None,
            chutes_open: false,
            chutes_out: false,
            landing: None,
            burns: Vec::new(),
            notes: Vec::new(),
            noted_at: Vec::new(),
            next_at: f64::NEG_INFINITY,
            queue: VecDeque::from([Task::PlanTli]),
            active: None,
            mapped_at: f64::NAN,
            pass_side: None,
            seen: None,
            held: None,
            artemis: None,
            entry_range_m: (ENTRY_RANGE_M, ENTRY_RANGES_M.0, ENTRY_RANGES_M.1),
            wait_for_plans: false,
            pending: None,
        }
    }
}

impl MoonMission {
    /// Artemis I from its first orbit (the core stage still on, its engines just cut off):
    /// the core stage's separation, the perigee raise, the translunar injection, the
    /// outbound flyby, the DRO, the way home past the Moon and the skip entry.
    pub fn artemis_i() -> Self {
        Self {
            perilune_m: a1::OPF_HEIGHT_M,
            // Worked out for the flight's entry at the way home's plan.
            entry_perigee_m: 57.7e3,
            entry_range_m: (a1::EI_RANGE_M, 2_900.0 * 1_852.0, 3_500.0 * 1_852.0),
            artemis: Some(ArtemisTrip {
                t_ei: artemis::utc(a1::EI_UTC),
                ..Default::default()
            }),
            queue: VecDeque::from([Task::SeparateCore {
                at: f64::NEG_INFINITY,
            }]),
            ..Default::default()
        }
    }

    /// A plan is being worked out (what).
    pub fn planning(&self) -> Option<&str> {
        self.pending.as_ref().map(|p| p.what.as_str())
    }

    /// The burn being flown now: its name and when it lit.
    pub fn burning(&self) -> Option<(&'static str, f64)> {
        self.active.as_ref().map(|a| (a.spec.name, a.record.ignite))
    }

    /// The burn being flown, as far as it has got (the orbit it would leave now included).
    pub fn burn_progress(&self) -> Option<&BurnRecord> {
        self.active.as_ref().map(|a| &a.record)
    }

    /// The ship as last seen: time, and position and velocity against the Moon.
    pub fn seen_moon(&self) -> Option<(f64, DVec3, DVec3)> {
        self.seen.map(|s| (s.t, s.moon.0, s.moon.1))
    }

    /// The ship as last seen against Earth: space clock, position and velocity (inertial).
    pub fn seen_earth(&self) -> Option<(f64, DVec3, DVec3)> {
        self.seen.map(|s| (s.t, s.earth.0, s.earth.1))
    }

    /// What comes next and when (space clock).
    pub fn next_event(&self) -> Option<(String, f64)> {
        if let Some(p) = &self.pending {
            return Some((format!("{} (working it out)", p.what), self.next_at));
        }
        let task = self.queue.front()?;
        Some((self.next_event_of(task), task.at()))
    }

    fn next_event_of(&self, task: &Task) -> String {
        match task {
            Task::PlanTli => "plan the translunar injection".to_string(),
            Task::Burn(b) => b.name.to_string(),
            Task::Separate { .. } => "separation".into(),
            Task::CorrectToMoon { name, .. } | Task::CorrectHome { name, .. } => {
                format!("{name} (correction)")
            }
            Task::PlanLoi { .. } => "plan the lunar orbit insertion".into(),
            Task::PlanLoi2 { .. } => "plan the circularization".into(),
            Task::PlanTei { .. } => "plan the burn home".into(),
            Task::SeparateSm { .. } => "service module separation".into(),
            Task::Entry { .. } => "entry interface".into(),
            Task::SeparateCore { .. } => "core stage separation".into(),
            Task::PlanPrm { .. } => "plan the perigee raise".into(),
            Task::PlanWayOut { .. } => "plan the way out to the DRO".into(),
            Task::PlanOpf { .. } => "plan the outbound powered flyby".into(),
            Task::CorrectToDri { name, .. } => format!("{name} (correction)"),
            Task::PlanDri { .. } => "plan the DRO insertion".into(),
            Task::PlanDrd { .. } => "plan the way home".into(),
            Task::PlanRpf { .. } => "plan the return powered flyby".into(),
        }
    }

    /// Seconds since the first note that says `what` was made, at `t`.
    pub fn since_note(&self, what: &str, t: f64) -> Option<f64> {
        self.notes
            .iter()
            .zip(&self.noted_at)
            .find(|(n, _)| n.contains(what))
            .map(|(_, at)| t - at)
    }

    fn note(&mut self, t: f64, s: String) {
        engine::core::log::info!("moon trip, {:.2} d: {s}", t / engine_space::DAY);
        self.noted_at.push(t);
        self.notes
            .push(format!("{:.4} d: {s}", t / engine_space::DAY));
    }

    fn fail(&mut self, t: f64, s: String) {
        self.note(t, format!("failed: {s}"));
        self.phase = MoonPhase::Failed;
        self.queue.clear();
        self.active = None;
    }
}

/// The bodies as the planners take them, kept once.
#[derive(Resource, Clone)]
pub struct TripBodies {
    pub list: Vec<CelestialBody>,
    pub earth: usize,
    pub moon: usize,
}

impl TripBodies {
    pub fn from_world(world: &mut World) -> Option<Self> {
        let mut q = world.query::<&CelestialBody>();
        let list: Vec<CelestialBody> = q.iter(world).cloned().collect();
        let earth = list.iter().position(|b| b.name == "Earth")?;
        let moon = list.iter().position(|b| b.name == "Moon")?;
        Some(Self { list, earth, moon })
    }
}

/// Put this on a rocket on the pad with its ascent guidance: once in orbit, it flies on to
/// the Moon ([`MoonMission`] takes over).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct MoonAfterOrbit {
    /// Fly Artemis I's way ([`MoonMission::artemis_i`]) instead of Apollo 8's.
    pub artemis: bool,
}

fn after_orbit(mut commands: Commands, q: Query<(Entity, &AscentGuidance, &MoonAfterOrbit)>) {
    for (e, g, after) in &q {
        if g.phase == engine_vehicles::rocket::AscentPhase::Orbit {
            commands
                .entity(e)
                .remove::<MoonAfterOrbit>()
                .insert(if after.artemis {
                    MoonMission::artemis_i()
                } else {
                    MoonMission::default()
                });
        }
    }
}

/// The next time from `from` to launch from the pad (`lat_deg`, `lon_deg`) toward
/// `azimuth_deg` for the Moon: when the ascent's plane holds where the Moon will be on
/// arrival (about two and a half hours in the parking orbit and three days out).
pub fn moon_window(
    b: &TripBodies,
    lat_deg: f64,
    lon_deg: f64,
    azimuth_deg: f64,
    from: f64,
) -> Option<f64> {
    let lead = 2.5 * 3600.0 + 3.0 * 86_400.0;
    trip::launch_windows(
        &b.list,
        b.earth,
        b.moon,
        lat_deg,
        lon_deg,
        azimuth_deg,
        from,
        lead,
        2.0,
    )
    .first()
    .copied()
}

/// Puts [`TripBodies`] in the world once the bodies are there (add after they are spawned).
pub fn insert_trip_bodies(world: &mut World) {
    if world.get_resource::<TripBodies>().is_none()
        && let Some(b) = TripBodies::from_world(world)
    {
        world.insert_resource(b);
    }
}

/// The mission's systems: planning and burns in the fixed step beside the ascent guidance,
/// the warp each frame, and the time of the world ↔ inertial mapping after the space module
/// has placed the bodies.
pub struct MoonMissionPlugin;

impl Plugin for MoonMissionPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            fly.in_set(engine_vehicles::VehicleSet::Controls)
                .after(engine_vehicles::rocket::guidance::ascent_system),
        )
        .add_systems(Update, (warp, after_orbit, insert_trip_bodies))
        .add_systems(PostUpdate, observe.after(engine_space::SpacePlaced));
    }
}

/// The ship's state as of the last frame: its position and velocity against Earth and
/// against the Moon (inertial axes), read after the space module has placed the bodies and
/// the rails the ships, so the world state and the mapping to inertial space are of the
/// same moment.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Seen {
    t: f64,
    earth: (DVec3, DVec3),
    moon: (DVec3, DVec3),
}

fn observe(
    clock: Res<SpaceClock>,
    space: Option<Res<SpaceState>>,
    gravity: Res<Gravity>,
    mut q: Query<(&mut MoonMission, &Transform, &Velocity)>,
) {
    let Some(space) = space else {
        return;
    };
    let (Some(anchor), Some(earth), Some(moon)) = (
        space.anchor.map(|i| &space.bodies[i]),
        space.body("Earth"),
        space.body("Moon"),
    ) else {
        return;
    };
    for (mut m, tf, vel) in &mut q {
        let p = tf.translation;
        let r = space.to_inertial(p);
        // Against the anchor, inertial axes; then against the stars.
        let v = space.world_from_inertial.0.inverse() * gravity.inertial_velocity(p, vel.linear)
            + anchor.inertial_velocity;
        m.seen = Some(Seen {
            t: clock.seconds,
            earth: (r - earth.inertial_position, v - earth.inertial_velocity),
            moon: (r - moon.inertial_position, v - moon.inertial_velocity),
        });
        m.mapped_at = clock.seconds;
    }
}

/// The engines that will burn next: thrust (N) and exhaust speed (m/s).
pub(crate) fn engines(rocket: &Rocket) -> (f64, f64) {
    let (mut thrust, mut flow) = (0.0, 0.0);
    for &i in &rocket.parts {
        let (Some(e), Some(run)) = (&rocket.design.parts[i].engine, rocket.engines.get(i)) else {
            continue;
        };
        let can = e.ignitions == 0 || run.ignitions_used < e.ignitions || run.running;
        if run.lit && can && !run.flamed_out {
            thrust += e.thrust_vac_n as f64;
            flow += e.thrust_vac_n as f64 / (e.isp_vac_s as f64 * G0);
        }
    }
    (thrust, if flow > 0.0 { thrust / flow } else { 3_000.0 })
}

/// Seconds to give `dv` at full thrust (the rocket equation).
pub(crate) fn burn_time(rocket: &Rocket, dv: f64) -> f64 {
    let (thrust, ve) = engines(rocket);
    let m = rocket.telemetry.mass_kg as f64;
    if thrust <= 0.0 {
        return 0.0;
    }
    m * ve / thrust * (1.0 - (-dv / ve).exp())
}

/// The coast from `t` (state `r`, `v` round `body`) predicted to `until`.
fn ahead(b: &TripBodies, body: usize, r: DVec3, v: DVec3, t: f64, until: f64) -> Vec<Leg> {
    predict(
        &b.list,
        body,
        Conic::new(r, v, b.list[body].mu, t),
        until,
        4,
    )
}

/// The state a predicted coast reaches at its end (and the body it is round).
fn end_of(legs: &[Leg]) -> Option<(usize, DVec3, DVec3, f64)> {
    let l = legs.last()?;
    let (r, v) = l.end_state();
    Some((l.body, r, v, l.end))
}

/// The body to reckon a coast from: the Moon inside its sphere of influence, else Earth.
fn near(
    b: &TripBodies,
    t: f64,
    earth_rv: (DVec3, DVec3),
    moon_rv: (DVec3, DVec3),
) -> (usize, (DVec3, DVec3)) {
    if moon_rv.0.length() < trip::bodies_at(&b.list, t)[b.moon].soi_m {
        (b.moon, moon_rv)
    } else {
        (b.earth, earth_rv)
    }
}

/// The translunar injection's burn for `plan` out of `park`, `burn` seconds long, steered
/// at the point `round` degrees on along the planned path.
fn tli_spec(b: &TripBodies, park: &Conic, plan: &MoonTransfer, burn: f64) -> BurnSpec {
    // Steer at a point most of the way out along the planned path, not at the Moon: the
    // Moon lies nearly straight across Earth from the burn, where Lambert's path loses its
    // plane (a few degrees before 180°, the Moon a quarter degree out of the parking orbit's
    // plane asked for 6.7 km/s instead of 3.2). Apollo's point is 160° round from the
    // burn's middle.
    let (r1, v0) = park.state_at(plan.burn.at);
    let v1 = v0 + plan.burn.dv;
    let after = Conic::new(r1, v1, b.list[b.earth].mu, plan.burn.at);
    let mut arrive = plan.burn.at;
    let mut point = r1;
    while r1.angle_between(point) < 160f64.to_radians() && arrive < plan.arrive {
        arrive += 30.0;
        point = after.state_at(arrive).0;
    }
    BurnSpec {
        name: "TLI",
        ignite: plan.burn.at - 0.5 * burn,
        aim: Aim::Lambert {
            body: b.earth,
            point,
            arrive,
            normal: r1.cross(v1),
        },
        cutoff: Cutoff::Gained,
        planned_dv: plan.burn.dv.length(),
        rcs: false,
    }
}

/// Artemis I's translunar injection: along the velocity, centred on the planned point, until
/// the orbit holds the planned energy. The upper stage pushes 0.19 g, so the burn lasts
/// some 19 minutes and sweeps 60° round Earth; a Lambert aim chased from ignition tipped the
/// push under the horizon in the burn's second half (the perigee fell to 28 km) and ran
/// the stage dry 300 m/s short. Along the velocity loses least to gravity, and the
/// corrections on the way out put the pass back where it was planned.
fn artemis_tli_spec(b: &TripBodies, park: &Conic, plan: &MoonTransfer, burn: f64) -> BurnSpec {
    let mu = b.list[b.earth].mu;
    let (r1, v0) = park.state_at(plan.burn.at);
    let v1 = v0 + plan.burn.dv;
    BurnSpec {
        name: "TLI",
        ignite: plan.burn.at - 0.5 * burn,
        aim: Aim::Along {
            body: b.earth,
            sign: 1.0,
        },
        cutoff: Cutoff::EnergyAbove(0.5 * v1.length_squared() - mu / r1.length()),
        planned_dv: plan.burn.dv.length(),
        rcs: false,
    }
}

/// Plans the next task when it comes due. Returns the tasks to queue after it.
#[allow(clippy::too_many_arguments)]
fn plan(
    m: &mut MoonMission,
    task: &Task,
    b: &TripBodies,
    rocket: &Rocket,
    t: f64,
    earth_rv: (DVec3, DVec3),
    moon_rv: (DVec3, DVec3),
) -> Result<Vec<Task>, String> {
    let (earth, moon) = (b.earth, b.moon);
    let mu_m = b.list[moon].mu;
    let r_moon = b.list[moon].radius_m;
    match task {
        Task::PlanTli => {
            let (r, v) = earth_rv;
            let park = Conic::new(r, v, b.list[earth].mu, t);
            let plan = plan_moon_transfer(
                &b.list,
                earth,
                moon,
                &park,
                t + 2.0 * LEAD_S,
                m.perilune_m,
                true,
            )
            .ok_or("no transfer to the Moon")?;
            let dv = plan.burn.dv.length();
            let burn = burn_time(rocket, dv);
            let (mp, mv) = trip::moon_state(&b.list, earth, moon, plan.perilune.t);
            let n = mp.cross(mv).normalize();
            m.pass_side = Some((plan.perilune.position.dot(n), n));
            m.planned_pass = Some(plan.perilune);
            m.note(
                t,
                format!(
                    "TLI planned: {dv:.0} m/s at {:.0} s ({burn:.0} s burn), pass {:.1} km \
                     in {:.1} h",
                    plan.burn.at - t,
                    plan.perilune.height_m / 1e3,
                    (plan.perilune.t - plan.burn.at) / 3600.0
                ),
            );
            let spec = tli_spec(b, &park, &plan, burn);
            m.tli = Some(plan);
            Ok(vec![Task::Burn(spec)])
        }
        Task::PlanPrm { .. } => {
            let (r, v) = earth_rv;
            let mu = b.list[earth].mu;
            let o = Conic::new(r, v, mu, t);
            let period = o.period().ok_or("not in orbit")?;
            let high = next_apsis(&o, t + LEAD_S, period, false);
            let (ra, va) = o.state_at(high);
            let ra = ra.length();
            let rp = b.list[earth].radius_m + a1::RAISED_LOW_M;
            let want = (mu * (2.0 / ra - 2.0 / (ra + rp))).sqrt();
            let dv = (want - va.length()).max(0.0);
            let burn = burn_time(rocket, dv);
            m.note(
                t,
                format!(
                    "perigee raise planned: {dv:.1} m/s ({burn:.0} s) at the high point, {:.0} km \
                     up, in {:.0} min",
                    (ra - b.list[earth].radius_m) / 1e3,
                    (high - t) / 60.0
                ),
            );
            Ok(vec![Task::Burn(BurnSpec {
                name: "PRM",
                ignite: high - 0.5 * burn,
                aim: Aim::Along {
                    body: earth,
                    sign: 1.0,
                },
                cutoff: Cutoff::PeriapsisAbove(rp),
                planned_dv: dv,
                rcs: false,
            })])
        }
        Task::PlanWayOut { .. } => {
            let mut art = m.artemis.clone().ok_or("not Artemis")?;
            let (r, v) = earth_rv;
            let park = Conic::new(r, v, b.list[earth].mu, t);
            let (t_dri, t_drd) = (artemis::utc(a1::DRI_UTC), artemis::utc(a1::DRD_UTC));
            let dro = artemis::dro_reference(
                &b.list,
                earth,
                moon,
                0.5 * (t_dri + t_drd),
                a1::FARTHEST_M,
                0.5 * (t_drd - t_dri),
            )
            .ok_or("no DRO")?;
            let lead = 0.5 * burn_time(rocket, 3_000.0) + LEAD_S + 300.0;
            let out = artemis::plan_way_out(
                &b.list,
                earth,
                moon,
                &park,
                t + lead,
                artemis::utc(a1::OPF_PASS_UTC),
                m.perilune_m,
                &dro,
            )
            .ok_or("no way out to the DRO")?;
            let plan = out.tli.clone();
            let dv = plan.burn.dv.length();
            let burn = burn_time(rocket, dv);
            let (mp, mv) = trip::moon_state(&b.list, earth, moon, plan.perilune.t);
            let n = mp.cross(mv).normalize();
            m.pass_side = Some((plan.perilune.position.dot(n), n));
            m.planned_pass = Some(plan.perilune);
            m.note(
                t,
                format!(
                    "TLI planned: {dv:.0} m/s at {:.0} s ({burn:.0} s burn), pass {:.1} km in \
                     {:.1} d, turned {:.0}° from retrograde; flyby burn {:.0} m/s, DRO \
                     insertion {:.0} m/s {:.1} d after it",
                    plan.burn.at - t,
                    plan.perilune.height_m / 1e3,
                    (plan.perilune.t - plan.burn.at) / 86_400.0,
                    out.turn.to_degrees(),
                    out.opf.dv.length(),
                    out.dri.dv.length(),
                    (out.t_dri - plan.perilune.t) / 86_400.0
                ),
            );
            let spec = artemis_tli_spec(b, &park, &plan, burn);
            if spec.ignite < t + LEAD_S {
                return Err("the translunar injection's time has gone by".into());
            }
            art.dro = Some(dro);
            art.t_dri = out.t_dri;
            art.t_drd = dro.drd.0;
            m.artemis = Some(art);
            m.tli = Some(plan);
            Ok(vec![Task::Burn(spec)])
        }
        Task::PlanOpf { .. } => {
            let mut art = m.artemis.clone().ok_or("not Artemis")?;
            let dro = art.dro.ok_or("no DRO")?;
            let tp0 = m.planned_pass.map(|p| p.t).ok_or("no planned pass")?;
            let (body, (r, v)) = near(b, t, earth_rv, moon_rv);
            let from = Conic::new(r, v, b.list[body].mu, t);
            let (tp, rp, vp) = artemis::pass_state(&b.list, earth, moon, body, &from, tp0)
                .ok_or("no pass of the Moon")?;
            let pass = Pass {
                t: tp,
                height_m: rp.length() - r_moon,
                position: rp,
                floor: false,
            };
            m.flown_pass = Some(pass);
            let coast = Conic::new(rp, vp, mu_m, tp);
            let opf = artemis::plan_opf(&b.list, earth, moon, &coast, &dro)
                .ok_or("no flyby burn to the DRO")?;
            let aim = artemis::dri_aim(&b.list, moon, &dro).ok_or("no DRO aim")?;
            if let Some((t_dri, _)) = artemis::nearest_in_turning(
                &b.list,
                earth,
                moon,
                &opf.legs,
                aim,
                dro.dri.0,
                artemis::DRI_SLACK_S,
            ) {
                art.t_dri = t_dri;
            }
            let dv = opf.dv.length();
            let burn = burn_time(rocket, dv);
            m.note(
                t,
                format!(
                    "arriving {:.1} km over the Moon in {:.0} min at {:.0} m/s; outbound \
                     powered flyby {dv:.1} m/s ({burn:.0} s), {:.0}° off the velocity; DRO \
                     insertion in {:.2} d",
                    pass.height_m / 1e3,
                    (tp - t) / 60.0,
                    vp.length(),
                    opf.dv.angle_between(vp).to_degrees(),
                    (art.t_dri - tp) / 86_400.0
                ),
            );
            m.artemis = Some(art);
            Ok(vec![Task::Burn(BurnSpec {
                name: "OPF",
                ignite: tp - 0.5 * burn,
                aim: Aim::Hold {
                    body: moon,
                    dv: opf.dv,
                },
                cutoff: Cutoff::Flown,
                planned_dv: dv,
                rcs: false,
            })])
        }
        Task::CorrectToDri { name, .. } => {
            let mut art = m.artemis.clone().ok_or("not Artemis")?;
            let dro = art.dro.ok_or("no DRO")?;
            let ignite = t + LEAD_S;
            let (body0, (r, v)) = near(b, t, earth_rv, moon_rv);
            let legs = ahead(b, body0, r, v, t, ignite);
            let (body, r, v, _) = end_of(&legs).ok_or("no coast")?;
            let coast = Conic::new(r, v, b.list[body].mu, ignite);
            let Some(fix) =
                artemis::plan_to_dri(&b.list, earth, moon, &coast, body, &dro, art.t_dri)
            else {
                m.note(
                    t,
                    format!("{name}: no correction found; left to the insertion"),
                );
                return Ok(vec![]);
            };
            let aim = artemis::dri_aim(&b.list, moon, &dro).ok_or("no DRO aim")?;
            let near_at = artemis::nearest_in_turning(
                &b.list,
                earth,
                moon,
                &fix.legs,
                aim,
                art.t_dri,
                artemis::DRI_SLACK_S,
            );
            let dv = fix.dv.length();
            m.note(
                t,
                format!(
                    "{name}: {dv:.2} m/s{}{}",
                    near_at.map_or(String::new(), |(_, d)| format!(
                        ", passing {:.0} km from the insertion point",
                        d.length() / 1e3
                    )),
                    if dv < TRIM_BELOW_MS {
                        " (skipped)"
                    } else if dv < SKIP_BELOW_MS {
                        " (on the attitude thrusters)"
                    } else {
                        ""
                    }
                ),
            );
            if let Some((t_dri, _)) = near_at {
                art.t_dri = t_dri;
            }
            m.artemis = Some(art);
            retime(m);
            if dv < TRIM_BELOW_MS {
                return Ok(vec![]);
            }
            Ok(vec![Task::Burn(BurnSpec {
                name,
                ignite,
                aim: Aim::Hold { body, dv: fix.dv },
                cutoff: Cutoff::Flown,
                planned_dv: dv,
                rcs: dv < SKIP_BELOW_MS,
            })])
        }
        Task::PlanDri { .. } => {
            let art = m.artemis.clone().ok_or("not Artemis")?;
            let dro = art.dro.ok_or("no DRO")?;
            let (body, (r, v)) = near(b, t, earth_rv, moon_rv);
            let from = Conic::new(r, v, b.list[body].mu, t);
            let legs = predict(
                &b.list,
                body,
                from,
                art.t_dri + artemis::DRI_SLACK_S + 3_600.0,
                6,
            );
            let aim = artemis::dri_aim(&b.list, moon, &dro).ok_or("no DRO aim")?;
            let (t_at, off) = artemis::nearest_in_turning(
                &b.list,
                earth,
                moon,
                &legs,
                aim,
                art.t_dri,
                artemis::DRI_SLACK_S,
            )
            .ok_or("no way to the DRO")?;
            let t_at = t_at.max(t + LEAD_S + 600.0);
            let (ra, va) = artemis::moon_state_on(&b.list, earth, moon, body, &from, t_at)
                .ok_or("no state at the insertion")?;
            let push = artemis::plan_dri(&b.list, moon, ra, va, t_at, Some(&dro))
                .ok_or("no DRO insertion")?;
            let dv = push.dv.length();
            let burn = burn_time(rocket, dv);
            m.note(
                t,
                format!(
                    "DRO insertion planned: {dv:.1} m/s ({burn:.0} s) in {:.0} min, {:.0} km \
                     from the Moon and {:.0} km off the reference point; the far crossing \
                     {:.0} km out",
                    (t_at - t) / 60.0,
                    ra.length() / 1e3,
                    off.length() / 1e3,
                    push.crossing.r.length() / 1e3
                ),
            );
            Ok(vec![Task::Burn(BurnSpec {
                name: "DRI",
                ignite: (t_at - 0.5 * burn).max(t + LEAD_S),
                aim: Aim::Hold {
                    body: moon,
                    dv: push.dv,
                },
                cutoff: Cutoff::Flown,
                planned_dv: dv,
                rcs: dv < SKIP_BELOW_MS,
            })])
        }
        Task::PlanDrd { .. } => {
            let mut art = m.artemis.clone().ok_or("not Artemis")?;
            let dro = art.dro.ok_or("no DRO")?;
            let (body, (r, v)) = near(b, t, earth_rv, moon_rv);
            let from = Conic::new(r, v, b.list[body].mu, t);
            // Leave where the reference orbit leaves (in the frame turning with the Moon),
            // not at its time: the orbit flown runs ahead of it or behind.
            let t_drd = artemis::drd_time(&b.list, earth, moon, body, &from, &dro)
                .unwrap_or(art.t_drd)
                .max(t + LEAD_S + 900.0);
            art.t_drd = t_drd;
            m.artemis = Some(art.clone());
            let (rq, vq) = artemis::moon_state_on(&b.list, earth, moon, body, &from, t_drd)
                .ok_or("no state at the departure")?;
            let coast = Conic::new(rq, vq, mu_m, t_drd);
            if std::env::var_os("ARTEMIS_DUMP_DRD").is_some() {
                eprintln!(
                    "DRD_STATE={:.6e},{:.6e},{:.6e},{:.9e},{:.9e},{:.9e},{:.3}",
                    rq.x, rq.y, rq.z, vq.x, vq.y, vq.z, t_drd
                );
            }
            let perigee = artemis::perigee_for(
                b.list[earth].mu,
                b.list[earth].radius_m,
                a1::EI_HEIGHT_M,
                a1::EI_SPEED_MPS,
                a1::EI_GAMMA_DEG,
            );
            let home = artemis::plan_way_home(
                &b.list,
                earth,
                moon,
                &coast,
                moon,
                artemis::utc(a1::RPF_UTC) + 0.5 * a1::RPF_BURN_S,
                a1::RPF_HEIGHT_M,
                perigee,
                art.t_ei,
                None,
            )
            .ok_or("no way home from the DRO")?;
            let (tp, rp, _) = home.pass;
            let (mp, mv) = trip::moon_state(&b.list, earth, moon, tp);
            let n = mp.cross(mv).normalize();
            m.perilune_m = a1::RPF_HEIGHT_M;
            m.entry_perigee_m = perigee;
            m.pass_side = Some((rp.dot(n), n));
            m.planned_pass = Some(Pass {
                t: tp,
                height_m: rp.length() - r_moon,
                position: rp,
                floor: false,
            });
            if let Some(l) = home.rpf.legs.last() {
                m.planned_entry = Some((l.end, perigee));
            }
            let dv = home.drd.dv.length();
            let burn = burn_time(rocket, dv);
            m.note(
                t,
                format!(
                    "way home planned: DRO departure {dv:.1} m/s ({burn:.0} s) in {:.0} min; \
                     past the Moon {:.0} km up in {:.1} d; return powered flyby {:.0} m/s; \
                     home with the vacuum perigee {:.1} km up",
                    (t_drd - t) / 60.0,
                    (rp.length() - r_moon) / 1e3,
                    (tp - t_drd) / 86_400.0,
                    home.rpf.dv.length(),
                    perigee / 1e3
                ),
            );
            Ok(vec![Task::Burn(BurnSpec {
                name: "DRD",
                ignite: (t_drd - 0.5 * burn).max(t + LEAD_S),
                aim: Aim::Hold {
                    body: moon,
                    dv: home.drd.dv,
                },
                cutoff: Cutoff::Flown,
                planned_dv: dv,
                rcs: dv < SKIP_BELOW_MS,
            })])
        }
        Task::PlanRpf { .. } => {
            let art = m.artemis.clone().ok_or("not Artemis")?;
            let tp0 = m.planned_pass.map(|p| p.t).ok_or("no planned pass")?;
            let (body, (r, v)) = near(b, t, earth_rv, moon_rv);
            let from = Conic::new(r, v, b.list[body].mu, t);
            let (tp, rp, vp) = artemis::pass_state(&b.list, earth, moon, body, &from, tp0)
                .ok_or("no pass of the Moon")?;
            let pass = Pass {
                t: tp,
                height_m: rp.length() - r_moon,
                position: rp,
                floor: false,
            };
            m.flown_pass = Some(pass);
            let coast = Conic::new(rp, vp, mu_m, tp);
            let rpf = artemis::plan_rpf(
                &b.list,
                earth,
                moon,
                &coast,
                m.entry_perigee_m,
                art.t_ei,
                None,
            )
            .ok_or("no return flyby burn")?;
            if let Some(l) = rpf.legs.last() {
                m.planned_entry = Some((l.end, m.entry_perigee_m));
            }
            let dv = rpf.dv.length();
            let burn = burn_time(rocket, dv);
            m.note(
                t,
                format!(
                    "arriving {:.1} km over the Moon in {:.0} min at {:.0} m/s; return powered \
                     flyby {dv:.1} m/s ({burn:.0} s), home in {:.2} d",
                    pass.height_m / 1e3,
                    (tp - t) / 60.0,
                    vp.length(),
                    m.planned_entry.map_or(0.0, |e| (e.0 - tp) / 86_400.0)
                ),
            );
            Ok(vec![Task::Burn(BurnSpec {
                name: "RPF",
                ignite: tp - 0.5 * burn,
                aim: Aim::Hold {
                    body: moon,
                    dv: rpf.dv,
                },
                cutoff: Cutoff::Flown,
                planned_dv: dv,
                rcs: false,
            })])
        }
        Task::CorrectToMoon { name, .. } => {
            let (r, v) = earth_rv;
            let (side, n) = m.pass_side.ok_or("no planned pass")?;
            let ignite = t + LEAD_S;
            let legs = ahead(b, earth, r, v, t, ignite);
            // Round Earth or, late on, already round the Moon.
            let (body, r, v, _) = end_of(&legs).ok_or("no coast")?;
            let coast = Conic::new(r, v, b.list[body].mu, ignite);
            let until = m.planned_pass.map_or(ignite + 3.0 * 86_400.0, |p| p.t) + 6.0 * 3600.0;
            let before = ahead(b, body, r, v, ignite, until);
            if let Some(p) = pass_of(&b.list, &before, moon) {
                m.note(
                    t,
                    format!(
                        "{name}: passing {:.1} km over the Moon as things stand, {:.0} km across",
                        p.height_m / 1e3,
                        (p.position.dot(n) - side) / 1e3
                    ),
                );
            }
            let target = m.perilune_m;
            let miss = |legs: &[Leg]| {
                let p = pass_of(&b.list, legs, moon)?;
                Some(vec![p.height_m - target, p.position.dot(n) - side])
            };
            let fix = plan_correction(
                &b.list,
                body,
                &coast,
                until,
                3,
                DVec3::ZERO,
                &miss,
                &[20.0, 500.0],
            )
            .ok_or("no correction")?;
            let pass = pass_of(&b.list, &fix.legs, moon);
            let dv = fix.dv.length();
            m.note(
                t,
                format!(
                    "{name}: {dv:.2} m/s{}",
                    if dv < TRIM_BELOW_MS {
                        " (skipped)"
                    } else if dv < SKIP_BELOW_MS {
                        " (on the attitude thrusters)"
                    } else {
                        ""
                    }
                ),
            );
            if dv < TRIM_BELOW_MS {
                return Ok(vec![]);
            }
            m.planned_pass = pass;
            retime(m);
            Ok(vec![Task::Burn(BurnSpec {
                name,
                ignite,
                aim: Aim::Gain { body, dv: fix.dv },
                cutoff: Cutoff::Gained,
                planned_dv: dv,
                rcs: dv < SKIP_BELOW_MS,
            })])
        }
        Task::PlanLoi { .. } => {
            let (r, v) = moon_rv;
            let legs = ahead(b, moon, r, v, t, t + 4.0 * 3600.0);
            let pass = pass_of(&b.list, &legs, moon).ok_or("no pass of the Moon")?;
            m.flown_pass = Some(pass);
            let leg = legs.iter().find(|l| l.body == moon).ok_or("no Moon leg")?;
            let (rp, vp) = trip::leg_state_at(leg, pass.t);
            let (rp, ra) = (rp.length(), r_moon + m.capture_apolune_m);
            let want = (mu_m * (2.0 / rp - 2.0 / (rp + ra))).sqrt();
            let dv = vp.length() - want;
            let burn = burn_time(rocket, dv);
            m.note(
                t,
                format!(
                    "arriving {:.1} km over the Moon in {:.0} min; LOI {dv:.0} m/s, {burn:.0} s",
                    pass.height_m / 1e3,
                    (pass.t - t) / 60.0
                ),
            );
            Ok(vec![Task::Burn(BurnSpec {
                name: "LOI-1",
                ignite: pass.t - 0.5 * burn,
                aim: Aim::Along {
                    body: moon,
                    sign: -1.0,
                },
                cutoff: Cutoff::ApoapsisBelow(ra),
                planned_dv: dv,
                rcs: false,
            })])
        }
        Task::PlanLoi2 { .. } => {
            let (r, v) = moon_rv;
            let o = Conic::new(r, v, mu_m, t);
            let period = o.period().ok_or("not in orbit round the Moon")?;
            // The next low point at least the lead away.
            let low = next_periapsis(&o, t + LEAD_S, period);
            let (rp, vp) = o.state_at(low);
            let want = (mu_m / rp.length()).sqrt();
            let dv = vp.length() - want;
            let burn = burn_time(rocket, dv);
            Ok(vec![Task::Burn(BurnSpec {
                name: "LOI-2",
                ignite: low - 0.5 * burn,
                aim: Aim::Along {
                    body: moon,
                    sign: -1.0,
                },
                cutoff: Cutoff::ApoapsisBelow(o.periapsis() + 2_000.0),
                planned_dv: dv,
                rcs: false,
            })])
        }
        Task::PlanTei { .. } => {
            let (r, v) = moon_rv;
            let o = Conic::new(r, v, mu_m, t);
            let burn = plan_trans_earth(
                &b.list,
                earth,
                moon,
                &o,
                t + LEAD_S,
                m.entry_perigee_m,
                m.home_in_s,
            )
            .ok_or("no way home")?;
            let (rb, vb) = o.state_at(burn.at);
            let after = vb + burn.dv;
            let energy = 0.5 * after.length_squared() - mu_m / rb.length();
            let dv = burn.dv.length();
            let secs = burn_time(rocket, dv);
            let home = burn.legs.last().map_or(0.0, |l| l.end);
            m.planned_entry = Some((
                home,
                perigee_height(&b.list, &burn.legs, earth).unwrap_or(f64::NAN),
            ));
            m.note(
                t,
                format!(
                    "TEI planned: {dv:.0} m/s ({secs:.0} s burn), home in {:.1} h",
                    (home - burn.at) / 3600.0
                ),
            );
            Ok(vec![Task::Burn(BurnSpec {
                name: "TEI",
                ignite: burn.at - 0.5 * secs,
                aim: Aim::Along {
                    body: moon,
                    sign: 1.0,
                },
                cutoff: Cutoff::EnergyAbove(energy),
                planned_dv: dv,
                rcs: false,
            })])
        }
        Task::CorrectHome { name, .. } => {
            let ignite = t + LEAD_S;
            let start = if m.phase == MoonPhase::Home
                && moon_rv.0.length() < trip::bodies_at(&b.list, t)[moon].soi_m
            {
                (moon, moon_rv)
            } else {
                (earth, earth_rv)
            };
            let legs = ahead(b, start.0, start.1.0, start.1.1, t, ignite);
            let (body, r, v, _) = end_of(&legs).ok_or("no coast")?;
            let coast = Conic::new(r, v, b.list[body].mu, ignite);
            let until = m.planned_entry.map_or(ignite + 3.0 * 86_400.0, |e| e.0) + 6.0 * 3600.0;
            let target = m.entry_perigee_m;
            let fix = plan_correction(
                &b.list,
                body,
                &coast,
                until,
                3,
                DVec3::ZERO,
                &|legs| perigee_height(&b.list, legs, earth).map(|h| vec![h - target]),
                &[200.0],
            )
            .ok_or("no correction home")?;
            let dv = fix.dv.length();
            m.note(
                t,
                format!(
                    "{name}: {dv:.2} m/s{}",
                    if dv < TRIM_BELOW_MS {
                        " (skipped)"
                    } else if dv < SKIP_BELOW_MS {
                        " (on the attitude thrusters)"
                    } else {
                        ""
                    }
                ),
            );
            // The arrival as now foreseen, with the separation and the entry moved to it: a
            // correction of a couple of m/s two days out moves it by tens of minutes, and
            // Artemis's crew module once met the air before the entry was due.
            if let Some(l) = fix.legs.last() {
                let shift = m.planned_entry.map_or(0.0, |e| l.end - e.0);
                m.planned_entry = Some((l.end, target));
                for task in m.queue.iter_mut() {
                    if let Task::SeparateSm { at } | Task::Entry { at } = task {
                        *at += shift;
                    }
                }
            }
            if dv < TRIM_BELOW_MS {
                return Ok(vec![]);
            }
            Ok(vec![Task::Burn(BurnSpec {
                name,
                ignite,
                aim: Aim::Gain { body, dv: fix.dv },
                cutoff: Cutoff::Gained,
                planned_dv: dv,
                rcs: dv < SKIP_BELOW_MS,
            })])
        }
        Task::Burn(_)
        | Task::Separate { .. }
        | Task::SeparateSm { .. }
        | Task::Entry { .. }
        | Task::SeparateCore { .. } => Ok(vec![]),
    }
}

/// Moves the tasks timed from the Moon pass (the last correction and the insertion's plan)
/// to the pass as now planned.
fn retime(m: &mut MoonMission) {
    let Some(p) = m.planned_pass else {
        return;
    };
    let t_dri = m.artemis.as_ref().map(|a| a.t_dri);
    for task in m.queue.iter_mut() {
        match task {
            Task::PlanLoi { at } => *at = p.t - 3600.0,
            Task::CorrectToMoon { at, name: "MCC-2" } => *at = p.t - 8.0 * 3600.0,
            Task::CorrectToMoon {
                at,
                name: "OTC-3" | "RTC-2",
            } => *at = p.t - 10.0 * 3600.0,
            Task::PlanOpf { at } | Task::PlanRpf { at } => *at = p.t - 1.5 * 3600.0,
            Task::PlanDri { at } => *at = t_dri.unwrap_or(*at) - 1.5 * 3600.0,
            Task::CorrectToDri { at, name: "OTC-5" } => *at = t_dri.unwrap_or(*at) - 12.0 * 3600.0,
            _ => {}
        }
    }
    sort(&mut m.queue);
}

/// The first periapsis passage of `o` at or after `t`.
fn next_periapsis(o: &Conic, t: f64, period: f64) -> f64 {
    next_apsis(o, t, period, true)
}

/// The first periapsis (`low`) or apoapsis passage of `o` at or after `t`.
fn next_apsis(o: &Conic, t: f64, period: f64, low: bool) -> f64 {
    let sign = if low { 1.0 } else { -1.0 };
    // Radial speed goes from negative to positive at the low point.
    let radial = |s: f64| {
        let (r, v) = o.state_at(s);
        sign * r.dot(v)
    };
    let n = 64;
    let mut a = t;
    let mut ra = radial(a);
    for i in 1..=n {
        let b = t + period * i as f64 / n as f64;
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

/// What follows a burn's cut-off.
fn after_burn(m: &mut MoonMission, name: &str, t: f64, b: &TripBodies) -> Vec<Task> {
    match name {
        "PRM" => vec![Task::PlanWayOut { at: t + 120.0 }],
        "TLI" if m.artemis.is_some() => {
            m.phase = MoonPhase::ToMoon;
            let pass = m.planned_pass.map_or(t + 5.0 * 86_400.0, |p| p.t);
            vec![
                // Orion away from the spent stage, then its engine armed.
                Task::Separate { at: t + 600.0 },
                Task::CorrectToMoon {
                    at: t + 6.0 * 3600.0,
                    name: "OTC-1",
                },
                Task::CorrectToMoon {
                    at: t + 2.0 * 86_400.0,
                    name: "OTC-2",
                },
                Task::CorrectToMoon {
                    at: pass - 10.0 * 3600.0,
                    name: "OTC-3",
                },
                Task::PlanOpf {
                    at: pass - 1.5 * 3600.0,
                },
            ]
        }
        "OPF" => {
            let t_dri = m.artemis.as_ref().map_or(t + 4.0 * 86_400.0, |a| a.t_dri);
            vec![
                Task::CorrectToDri {
                    at: t + 86_400.0,
                    name: "OTC-4",
                },
                Task::CorrectToDri {
                    at: t_dri - 12.0 * 3600.0,
                    name: "OTC-5",
                },
                Task::PlanDri {
                    at: t_dri - 1.5 * 3600.0,
                },
            ]
        }
        "DRI" => {
            m.phase = MoonPhase::Dro;
            let t_drd = m.artemis.as_ref().map_or(t + 6.0 * 86_400.0, |a| a.t_drd);
            vec![Task::PlanDrd {
                at: (t_drd - 1.5 * 3600.0).max(t + 600.0),
            }]
        }
        "DRD" => {
            m.phase = MoonPhase::Home;
            let pass = m.planned_pass.map_or(t + 4.0 * 86_400.0, |p| p.t);
            vec![
                Task::CorrectToMoon {
                    at: t + 1.5 * 86_400.0,
                    name: "RTC-1",
                },
                Task::CorrectToMoon {
                    at: pass - 10.0 * 3600.0,
                    name: "RTC-2",
                },
                Task::PlanRpf {
                    at: pass - 1.5 * 3600.0,
                },
            ]
        }
        "RPF" => {
            let home = m.planned_entry.map_or(t + 6.0 * 86_400.0, |e| e.0);
            vec![
                Task::CorrectHome {
                    at: t + 1.5 * 86_400.0,
                    name: "RTC-3",
                },
                Task::CorrectHome {
                    at: t + 4.0 * 86_400.0,
                    name: "RTC-4",
                },
                Task::CorrectHome {
                    at: home - 6.0 * 3600.0,
                    name: "RTC-5",
                },
                // The crew module leaves the service module 20 minutes before the air.
                Task::SeparateSm { at: home - 1_200.0 },
                Task::Entry { at: home - 600.0 },
            ]
        }
        "TLI" => {
            m.phase = MoonPhase::ToMoon;
            let pass = m.planned_pass.map_or(t + 3.0 * 86_400.0, |p| p.t);
            let _ = b;
            vec![
                Task::Separate { at: t + 30.0 },
                Task::CorrectToMoon {
                    at: t + 86_400.0,
                    name: "MCC-1",
                },
                Task::CorrectToMoon {
                    at: pass - 8.0 * 3600.0,
                    name: "MCC-2",
                },
                Task::PlanLoi { at: pass - 3600.0 },
            ]
        }
        "LOI-1" => {
            m.phase = MoonPhase::LunarOrbit;
            // Two turns of about two hours, then the low point.
            vec![Task::PlanLoi2 {
                at: t + 1.6 * 2.0 * 7_200.0,
            }]
        }
        "LOI-2" => vec![Task::PlanTei {
            at: t + m.turns as f64 * 7_100.0,
        }],
        "TEI" => {
            m.phase = MoonPhase::Home;
            let home = m.planned_entry.map_or(t + m.home_in_s, |e| e.0);
            vec![
                Task::CorrectHome {
                    at: t + 15.0 * 3600.0,
                    name: "MCC-5",
                },
                Task::CorrectHome {
                    at: home - 6.0 * 3600.0,
                    name: "MCC-7",
                },
                Task::SeparateSm { at: home - 900.0 },
                Task::Entry { at: home - 600.0 },
            ]
        }
        _ => vec![],
    }
}

/// How far from the entry interface the capsule comes down, m: Apollo 8's 1 292 nmi.
const ENTRY_RANGE_M: f64 = 1_292.0 * 1_852.0;
/// The ranges the entry guidance can fly without skipping out of the air, m: from Apollo 10's
/// 1 150 nmi to 1 650 nmi (Apollo 11 flew 1 497).
const ENTRY_RANGES_M: (f64, f64) = (1_150.0 * 1_852.0, 1_650.0 * 1_852.0);
/// Deep enough to splash into, m under sea level, for [`SEA_AROUND_M`] all round.
const SEA_DEPTH_M: f64 = 30.0;
const SEA_AROUND_M: f64 = 15_000.0;

/// How far along the track to come down (planet-local `up` at the entry interface, `along`
/// the track): Apollo 8's range when the planet has no ground drawn, else the range nearest
/// to it that puts the splash point in open sea, and Apollo 8's when none does.
fn splash_range(
    up: DVec3,
    along: DVec3,
    radius: f64,
    ground: Option<&PlanetTerrain>,
    ranges: (f64, f64, f64),
) -> f64 {
    let (nominal, lo, hi) = ranges;
    let Some(ground) = ground else {
        return nominal;
    };
    let side = up.cross(along).normalize();
    let at = |range: f64| {
        let a = range / radius;
        let d = up * a.cos() + along * a.sin();
        let fwd = along * a.cos() - up * a.sin();
        let k = SEA_AROUND_M / radius;
        [DVec3::ZERO, fwd * k, -fwd * k, side * k, -side * k]
            .iter()
            .all(|o| ground.shape.sample((d + *o).normalize(), 1_000.0).height < -SEA_DEPTH_M)
    };
    let step = 5.0 * 1_852.0;
    for k in 0..200 {
        for range in [nominal + k as f64 * step, nominal - k as f64 * step] {
            if (lo..=hi).contains(&range) && at(range) {
                return range;
            }
        }
    }
    nominal
}

/// The ships on a trip, as [`fly`] steers them.
type Flying<'a> = (
    Entity,
    &'a mut MoonMission,
    &'a mut Rocket,
    &'a mut VehicleControls,
    &'a VehicleForces,
    Has<AscentGuidance>,
    Option<&'a EntryGuidance>,
);

/// Flies the mission: plans, burns, staging (fixed step, before the engines).
fn fly(
    mut commands: Commands,
    space: Option<Res<SpaceState>>,
    gravity: Res<Gravity>,
    bodies: Option<Res<TripBodies>>,
    terrain: Query<(&Name, &PlanetTerrain)>,
    mut q: Query<Flying>,
) {
    let (Some(space), Some(b)) = (space, bodies) else {
        return;
    };
    for (e, mut m, mut rocket, mut controls, forces, guided, entry) in &mut q {
        if matches!(m.phase, MoonPhase::Arrived | MoonPhase::Failed) {
            continue;
        }
        if m.phase == MoonPhase::Entry {
            // The entry guidance flies it now; follow it down.
            let t = m.seen.map_or(m.next_at, |s| s.t);
            m.next_at = t;
            m.chutes_open = rocket.chutes.iter().any(|c| c.open >= 1.0);
            if let Some(eg) = entry {
                m.entry_now = eg.log.last().copied();
                if !m.chutes_out
                    && rocket.chutes.iter().any(|c| c.open > 0.0)
                    && let Some(s) = m.entry_now
                {
                    m.chutes_out = true;
                    m.note(
                        t,
                        format!(
                            "drogues out at {:.1} km, {:.0} m/s: {:.2} nmi short of the target, {:.2} across",
                            s.altitude_m / 1e3,
                            s.speed_mps,
                            s.range_to_go_m / 1_852.0,
                            s.crossrange_m / 1_852.0
                        ),
                    );
                }
                if let Some(l) = eg.landed {
                    m.landing = Some(l);
                    m.note(
                        t,
                        format!(
                            "splashdown at {:.2}°, {:.2}°, {:.1} nmi from the target, {:.0} s after the entry interface (peak {:.2} g), at {:.1} m/s",
                            l.lat_deg,
                            l.lon_deg,
                            l.miss_m / 1_852.0,
                            l.t,
                            eg.peak_g(),
                            l.speed_mps
                        ),
                    );
                    m.phase = MoonPhase::Arrived;
                }
            }
            continue;
        }
        // The state of the last frame (physics steps the ship on after this).
        let Some(seen) = m.seen else {
            continue;
        };
        let f = forces.frame;
        let dt = f.dt as f64;
        let t = seen.t;
        let (earth_rv, moon_rv) = (seen.earth, seen.moon);
        if guided {
            commands.entity(e).remove::<AscentGuidance>();
        }
        let m = &mut *m;

        // A plan being worked out beside the frame: coast at real time till it is ready, then
        // take the mission as the planner left it (but for what the frames since have seen).
        if let Some(p) = &m.pending {
            let done = p.slot.lock().ok().and_then(|mut s| s.take());
            controls.throttle = 0.0;
            rocket.translate = 0.0;
            let Some((mut copy, result)) = done else {
                m.next_at = t;
                continue;
            };
            copy.seen = m.seen;
            copy.mapped_at = m.mapped_at;
            copy.pending = None;
            *m = copy;
            match result {
                Ok(next) => {
                    for n in next.into_iter().rev() {
                        m.queue.push_front(n);
                    }
                    sort(&mut m.queue);
                }
                Err(why) => m.fail(t, why),
            }
            continue;
        }

        // A burn in progress.
        if let Some(mut a) = m.active.take() {
            let (body, rv) = match a.spec.aim {
                Aim::Lambert { body, .. }
                | Aim::Along { body, .. }
                | Aim::Gain { body, .. }
                | Aim::Hold { body, .. } => (body, if body == b.moon { moon_rv } else { earth_rv }),
            };
            let (r, v) = rv;
            let mu = b.list[body].mu;
            let mass = rocket.telemetry.mass_kg.max(1.0) as f64;
            let pushing = rocket.telemetry.thrust_n + rocket.telemetry.rcs_push_n;
            a.record.flown_dv += pushing as f64 / mass * dt;
            let rcs = a.spec.rcs;
            let push_max = rocket.rcs_push().0 as f64;
            let (_, ve) = engines(&rocket);
            let full = engines(&rocket).0 / rocket.telemetry.mass_kg.max(1.0) as f64;
            let spool = 0.5 * spool_of(&rocket) * full;
            let _ = ve;
            // Where to point and how much is left.
            let (dir, left) = match a.spec.aim {
                Aim::Lambert {
                    point,
                    arrive,
                    normal,
                    ..
                } => {
                    let need = engine_space::maneuver::lambert(mu, r, point, arrive - t, normal)
                        .map(|(v1, _)| v1 - v);
                    match need {
                        Some(g) => (g.normalize_or(a.last_dir), g.length()),
                        None => (a.last_dir, 0.0),
                    }
                }
                Aim::Along { sign, .. } => (v.normalize() * sign, f64::INFINITY),
                Aim::Hold { dv, .. } => (
                    dv.normalize(),
                    (a.spec.planned_dv - a.record.flown_dv).max(0.0),
                ),
                Aim::Gain { dv, .. } => {
                    let start = *a.start_v.get_or_insert(v);
                    let g = start + dv - v;
                    // Past the point of the gain: done.
                    if g.dot(dv) <= 0.0 {
                        (a.last_dir, 0.0)
                    } else {
                        (g.normalize_or(a.last_dir), g.length())
                    }
                }
            };
            // Held through the last few m/s, where the direction to go wanders.
            let dir = if left < 20.0 && a.last_dir != DVec3::ZERO {
                a.last_dir
            } else {
                dir
            };
            a.last_dir = dir;
            a.record.left_ms = left;
            let o = Conic::new(r, v, mu, t);
            a.record.low_m = o.periapsis() - b.list[body].radius_m;
            a.record.high_m = o.apoapsis() - b.list[body].radius_m;
            let done = match a.spec.cutoff {
                // The thrusters stop at once: flown to the last few mm/s.
                Cutoff::Gained if rcs => left <= 0.002,
                Cutoff::Gained => left <= spool,
                Cutoff::ApoapsisBelow(ra) => o.energy() < 0.0 && o.apoapsis() <= ra,
                Cutoff::PeriapsisAbove(rp) => o.periapsis() >= rp,
                Cutoff::Flown if rcs => a.spec.planned_dv - a.record.flown_dv <= 0.002,
                Cutoff::EnergyAbove(en) => o.energy() >= en,
                Cutoff::Flown => a.spec.planned_dv - a.record.flown_dv <= spool,
            };
            // An engine that will not light, or runs dry, ends the burn too (the orbit it
            // left is planned from), as does one burning twice as long as it should.
            let lit_for = t - a.record.ignite;
            let starved = if rcs {
                push_max <= 0.0
                    || rocket.propellant_kg(engine_vehicles::rocket::Propellant::Monoprop) <= 0.0
            } else {
                lit_for > spool_of(&rocket) + 5.0 && full <= 0.0
            };
            let should = if rcs {
                a.spec.planned_dv * mass / push_max.max(1.0)
            } else {
                burn_time(&rocket, a.spec.planned_dv)
            };
            let overlong =
                lit_for > 2.0 * should.max(10.0) + 60.0 && a.spec.cutoff == Cutoff::Gained;
            if !a.cut && (starved || overlong) {
                m.note(
                    t,
                    format!(
                        "{} cut short after {lit_for:.0} s: {}",
                        a.spec.name,
                        if starved { "no thrust" } else { "too long" }
                    ),
                );
            }
            if !a.cut && (done || starved || overlong) {
                a.cut = true;
                a.cut_at = t;
                a.record.cutoff = t;
            }
            let want = point(
                &mut rocket,
                &space,
                &b,
                dir,
                r,
                body,
                t,
                m.mapped_at,
                &gravity,
            );
            if !a.cut && pushing > 0.0 {
                let off = (f.rotation * Vec3::Y)
                    .as_dvec3()
                    .angle_between(want)
                    .to_degrees();
                a.off.0 += off;
                a.off.1 += 1.0;
                a.off.2 = a.off.2.max(off);
            }
            controls.throttle = if a.cut || rcs { 0.0 } else { 1.0 };
            // On the thrusters, eased off over the last step's worth of push.
            rocket.translate = if rcs && !a.cut && push_max > 0.0 {
                (left * mass / (push_max * dt.max(1e-3))).min(1.0) as f32
            } else {
                0.0
            };
            // A few seconds for the engine to wind down, then the orbit it left.
            if a.cut && t - a.cut_at > spool_of(&rocket) + 1.0 {
                a.record.low_m = o.periapsis() - b.list[body].radius_m;
                a.record.high_m = o.apoapsis() - b.list[body].radius_m;
                let name = a.spec.name;
                m.note(
                    t,
                    format!(
                        "{name} done: {:.1} m/s flown ({:.1} planned) over {:.0} s{}; \
                         {:.0} × {:.0} km; pointing {:.1}° off on average, {:.1}° at most",
                        a.record.flown_dv,
                        a.record.planned_dv,
                        a.record.cutoff - a.record.ignite,
                        if a.record.left_ms.is_finite() {
                            format!(", {:.1} m/s left", a.record.left_ms)
                        } else {
                            String::new()
                        },
                        a.record.low_m / 1e3,
                        a.record.high_m / 1e3,
                        a.off.0 / a.off.1.max(1.0),
                        a.off.2
                    ),
                );
                m.burns.push(a.record.clone());
                // Coasting, the ship lets go of its attitude. Held at a world direction, its
                // thrusters fired every step of each warped coast against the rails, which
                // hold its attitude and take its spin away: the 600 kg in the capsule was
                // gone before the first correction on the way home.
                rocket.steer = Steer::Free;
                rocket.sas = false;
                let next = after_burn(m, name, t, &b);
                for task in next.into_iter().rev() {
                    m.queue.push_front(task);
                }
                sort(&mut m.queue);
            } else {
                m.active = Some(a);
            }
            m.next_at = t;
            continue;
        }
        controls.throttle = 0.0;
        rocket.translate = 0.0;
        let Some(task) = m.queue.front().cloned() else {
            continue;
        };
        m.next_at = task.at();
        // No warp while an engine still pushes (winding down after a cut-off): the rails fly
        // the push over the whole warped frame, and the engine's spool-down runs in real
        // time. Warping straight after orbit insertion carried the J-2's tail-off through
        // 900 s of space time: 2 200 km higher and 5.3 km/s off the parking orbit.
        if rocket.telemetry.thrust_n > 0.0 {
            m.next_at = t;
            // And no plans made from a state the tail-off is still changing.
            if !matches!(task, Task::Burn(_)) {
                continue;
            }
        }
        // Turn toward the next burn in the lead before it; till then, let go (see above).
        let turning = matches!(&task, Task::Burn(spec) if t >= spec.ignite - TURN_S);
        if !turning && !matches!(rocket.steer, Steer::Free) {
            rocket.steer = Steer::Free;
            rocket.sas = false;
        }
        if let Task::Burn(spec) = &task {
            m.next_at = m.next_at.min(spec.ignite - (TURN_S - LEAD_S));
            if turning {
                let (body, (r, v)) = match spec.aim {
                    Aim::Lambert { body, .. }
                    | Aim::Along { body, .. }
                    | Aim::Gain { body, .. }
                    | Aim::Hold { body, .. } => {
                        (body, if body == b.moon { moon_rv } else { earth_rv })
                    }
                };
                let dir = match spec.aim {
                    Aim::Lambert {
                        point,
                        arrive,
                        normal,
                        ..
                    } => engine_space::maneuver::lambert(
                        b.list[body].mu,
                        r,
                        point,
                        arrive - t,
                        normal,
                    )
                    .map_or(v.normalize(), |(v1, _)| (v1 - v).normalize()),
                    Aim::Along { sign, .. } => v.normalize() * sign,
                    Aim::Gain { dv, .. } | Aim::Hold { dv, .. } => dv.normalize(),
                };
                let want = point(
                    &mut rocket,
                    &space,
                    &b,
                    dir,
                    r,
                    body,
                    t,
                    m.mapped_at,
                    &gravity,
                );
                if t >= spec.ignite {
                    let off = (f.rotation * Vec3::Y)
                        .as_dvec3()
                        .angle_between(want)
                        .to_degrees();
                    // Not lit pointing the wrong way: held while the ship turns, and given up
                    // when it can't (lit 140° off with its thrusters dry, a 2 m/s correction
                    // flew 257 m/s).
                    if off > IGNITE_OFF_DEG {
                        let mono =
                            rocket.propellant_kg(engine_vehicles::rocket::Propellant::Monoprop);
                        if t < spec.ignite + HOLD_S {
                            if m.held != Some(spec.name) {
                                m.held = Some(spec.name);
                                m.note(
                                    t,
                                    format!("{}: held, still turning ({off:.0}° off)", spec.name),
                                );
                            }
                            m.next_at = t;
                        } else {
                            m.fail(
                                t,
                                format!(
                                    "{} could not turn to its burn: {off:.0}° off after {HOLD_S:.0} s, \
                                     {mono:.0} kg left for the attitude thrusters",
                                    spec.name
                                ),
                            );
                        }
                        continue;
                    }
                    let world = space
                        .body("Moon")
                        .map_or(0.0, |mo| (f.com - mo.world_position).length());
                    let anchor = space.anchor.map_or("?", |i| space.bodies[i].name.as_str());
                    m.note(
                        t,
                        format!(
                            "{}: pointing {off:.1}° off at ignition; {:.0} km from the Moon \
                             ({:.0} in the world, anchored on {anchor}), {:.1} m/s against it",
                            spec.name,
                            moon_rv.0.length() / 1e3,
                            world / 1e3,
                            moon_rv.1.length()
                        ),
                    );
                }
            }
            if t >= spec.ignite {
                m.queue.pop_front();
                m.note(
                    t,
                    format!(
                        "{} {}; {:.0} kg left for the attitude thrusters",
                        spec.name,
                        if spec.rcs {
                            "on the attitude thrusters"
                        } else {
                            "ignition"
                        },
                        rocket.propellant_kg(engine_vehicles::rocket::Propellant::Monoprop)
                    ),
                );
                m.active = Some(Active {
                    record: BurnRecord {
                        name: spec.name,
                        planned_dv: spec.planned_dv,
                        ignite: t,
                        ..Default::default()
                    },
                    spec: spec.clone(),
                    start_v: None,
                    last_dir: DVec3::ZERO,
                    cut: false,
                    cut_at: 0.0,
                    off: (0.0, 0.0, 0.0),
                });
            }
            continue;
        }
        if t < task.at() {
            continue;
        }
        m.queue.pop_front();
        match &task {
            Task::Separate { .. } => {
                // The separator, then the service module's engine (lit, at zero throttle).
                rocket.stage_requests += 2;
                m.note(
                    t,
                    if m.artemis.is_some() {
                        "Orion away from the upper stage".into()
                    } else {
                        "capsule and service module away from the third stage".into()
                    },
                );
            }
            Task::SeparateSm { .. } => {
                rocket.stage_requests += 1;
                m.note(
                    t,
                    if m.artemis.is_some() {
                        "crew module away from the service module".into()
                    } else {
                        "service module away from the capsule".into()
                    },
                );
            }
            Task::SeparateCore { .. } => {
                rocket.stage_requests += 1;
                m.note(t, "core stage away; the upper stage's engine armed".into());
                m.queue.push_front(Task::PlanPrm { at: t + 30.0 });
                sort(&mut m.queue);
            }
            Task::Entry { .. } => {
                let (r, v) = earth_rv;
                let h = r.length() - b.list[b.earth].radius_m;
                if h <= 122e3 {
                    let gamma = (r.dot(v) / (r.length() * v.length())).asin().to_degrees();
                    m.entry = Some(EntryInterface {
                        t,
                        height_m: h,
                        speed_ms: v.length(),
                        gamma_deg: gamma,
                    });
                    m.note(
                        t,
                        format!(
                            "entry interface: {:.1} km, {:.0} m/s, {gamma:.2}°",
                            h / 1e3,
                            v.length()
                        ),
                    );
                    // Aim the splash the flight's range on (Apollo 8's 1 292 nmi over the
                    // ground, Artemis I's skip 3 177) along the track the capsule is on over
                    // the turning Earth.
                    if let Some(earth) = space.body("Earth") {
                        let to_body = earth.orientation.inverse();
                        let re = to_body * r;
                        let ve = to_body * (v - earth.spin.cross(r));
                        let up = re.normalize();
                        let along = (ve - up * ve.dot(up)).normalize();
                        let ground = terrain
                            .iter()
                            .find(|(n, _)| n.as_str() == "Earth")
                            .map(|(_, g)| g);
                        let range =
                            splash_range(up, along, earth.radius_m, ground, m.entry_range_m);
                        let reach = range / earth.radius_m;
                        let d = up * reach.cos() + along * reach.sin();
                        let (lat, lon) = (d.y.asin().to_degrees(), d.x.atan2(d.z).to_degrees());
                        m.entry_target = Some((lat, lon));
                        let mut guidance = EntryGuidance::new("Earth", lat, lon);
                        // Orion's skip steers from the first touch of the air.
                        guidance.steer_from_air = m.artemis.is_some();
                        commands.entity(e).insert(guidance);
                        m.note(
                            t,
                            format!(
                                "entry guidance on: splash point {lat:.2}°, {lon:.2}°, {:.0} nmi on{}",
                                range / 1_852.0,
                                if ground.is_some() { ", in the sea" } else { "" }
                            ),
                        );
                    }
                    m.phase = MoonPhase::Entry;
                } else {
                    // Keep watching, step by step.
                    m.queue.push_front(task.clone());
                    // Point the heat shield along the way (the capsule's base forward).
                    point(
                        &mut rocket,
                        &space,
                        &b,
                        -v.normalize(),
                        r,
                        b.earth,
                        t,
                        m.mapped_at,
                        &gravity,
                    );
                }
            }
            task if task.heavy() && !m.wait_for_plans => {
                let mut copy = m.clone();
                copy.pending = None;
                let slot: Arc<Mutex<Option<Planned>>> = Arc::new(Mutex::new(None));
                let out = slot.clone();
                let (bodies, ship, job) = ((*b).clone(), rocket.clone(), task.clone());
                std::thread::spawn(move || {
                    let r = plan(&mut copy, &job, &bodies, &ship, t, earth_rv, moon_rv);
                    if let Ok(mut s) = out.lock() {
                        *s = Some((copy, r));
                    }
                });
                let what = m.next_event_of(task);
                m.pending = Some(Pending { what, slot });
                m.next_at = t;
            }
            task => match plan(m, task, &b, &rocket, t, earth_rv, moon_rv) {
                Ok(next) => {
                    for n in next.into_iter().rev() {
                        m.queue.push_front(n);
                    }
                    sort(&mut m.queue);
                }
                Err(why) => m.fail(t, why),
            },
        }
    }
}

/// Keeps the queue in time order.
fn sort(q: &mut VecDeque<Task>) {
    q.make_contiguous().sort_by(|a, b| {
        a.at()
            .partial_cmp(&b.at())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

/// The spool time of the engines that will burn, s.
pub(crate) fn spool_of(rocket: &Rocket) -> f64 {
    rocket
        .parts
        .iter()
        .filter_map(|&i| {
            let e = rocket.design.parts[i].engine.as_ref()?;
            rocket
                .engines
                .get(i)
                .filter(|r| r.lit)
                .map(|_| e.spool_s as f64)
        })
        .fold(0.0, f64::max)
}

/// Points the nose along `dir` (inertial), its top away from the body.
#[allow(clippy::too_many_arguments)]
pub(crate) fn point(
    rocket: &mut Rocket,
    space: &SpaceState,
    _b: &TripBodies,
    dir: DVec3,
    r: DVec3,
    _body: usize,
    t: f64,
    mapped_at: f64,
    gravity: &Gravity,
) -> DVec3 {
    let Some(anchor) = space.anchor.map(|i| &space.bodies[i]) else {
        return DVec3::Y;
    };
    let turned = if gravity.frame_spin != Vec3::ZERO {
        DQuat::from_scaled_axis(anchor.spin * (t - mapped_at))
    } else {
        DQuat::IDENTITY
    };
    let to_world = space.world_from_inertial.0 * turned.inverse();
    let d = (to_world * dir).normalize_or(DVec3::Y);
    let up = (to_world * r).normalize_or(DVec3::Y);
    rocket.steer = Steer::Point {
        direction: d.as_vec3(),
        up: up.as_vec3(),
    };
    rocket.sas = false;
    d
}

/// Drives the time warp toward the next real-time event (each frame).
pub fn warp(time: Res<Time>, mut clock: ResMut<SpaceClock>, q: Query<&MoonMission>) {
    let Some(m) = q
        .iter()
        .find(|m| !matches!(m.phase, MoonPhase::Arrived | MoonPhase::Failed))
    else {
        return;
    };
    let dt = time.delta_secs_f64().max(1e-3);
    let left = m.next_at - LEAD_S - clock.seconds;
    let mut w = 1.0;
    for &step in &WARPS {
        if step * dt * 4.0 <= left {
            w = step;
        }
    }
    if clock.warp != w {
        clock.warp = w;
    }
}
