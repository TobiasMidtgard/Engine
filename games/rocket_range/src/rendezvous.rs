//! A crew ship flies up to the orbital station and docks with it, on the two-orbit "express"
//! profile Soyuz MS-27 flew to the International Space Station on 8 April 2025 (launch 08:47:15
//! Moscow time, docked 11:57:45; Anatoly Zak's flight log at russianspaceweb.com and
//! spaceflight101's account):
//!
//! 1. **Launch into the station's plane.** The pad passes under the station's orbit plane at
//!    liftoff; the ascent climbs on a dog-leg up the plane (51.6°, 45° east of north from the
//!    Cape: the ground carries the rocket 290 m/s across the plane, which it flies out on the
//!    way up) and puts the ship into a 200 × 242 km orbit 14.6° behind the station. The
//!    reusable booster is quicker than a Soyuz: insertion comes at 6 min 6 s, not 8 min 50 s,
//!    and the station is placed for that.
//! 2. **Phasing.** Two burns of the service module's engine half an orbit apart, at MS-27's
//!    times (SB1 at L+1:14:27, 51.7 m/s; SB2 at L+1:59:45, 31.5 m/s), raise the ship to a
//!    point 2 km behind and 300 m below the station at L+2:45:00. They are planned together
//!    at insertion for the least speed between them and the braking left on arrival: each is
//!    the velocity change that coasts the ship, on its exact Kepler path, to its point in the
//!    station's orbit axes at its time, found by Newton's method. Five minutes before each
//!    burn it is solved again from where the ship really is, then flown on that heading among
//!    the stars for its size, centred on its time. A small sideways burn where the ship first
//!    crosses the station's plane (MS-27's "bok", 1.05 m/s at L+1:39:55, here before SB1)
//!    turns its plane onto the station's; SB2 takes out what is left.
//! 3. **Close approach** ([`ProximityGuidance`]) on the thrusters, from about 3 km: braking to a
//!    point 200 m out on the station's port axis, station-keeping, and the final approach
//!    straight in at half a metre a second slowing to a tenth.
//! 4. **Capture** ([`Docking`]) within the docking system's limits; the ship becomes part of
//!    the station.
//!
//! The station holds its orbit's axes ([`HoldLvlh`]) with its visitors' port facing back
//! along its flight. The time warp is driven between events, as on the Moon trip.

use engine::prelude::*;
use engine::world::VehicleControls;
use engine::world::physics::Velocity;
use engine_space::rails::OnRails;
use engine_space::{Conic, SpaceClock, SpaceState};
use engine_vehicles::VehicleForces;
use engine_vehicles::rocket::docking::{Docked, Docking, ports};
use engine_vehicles::rocket::rendezvous::{
    ApproachPhase, ApproachSample, HoldLvlh, ProximityGuidance, free_port, lvlh_attitude,
};
use engine_vehicles::rocket::{AscentGuidance, AscentPhase, Rocket, Steer};

/// Soyuz MS-27's flight, from liftoff, s (and the sizes of its burns, m/s).
pub mod ms27 {
    /// Orbit insertion, and the 200 × 242 km orbit, 14.6° behind the station.
    pub const INSERTION_S: f64 = 529.5;
    pub const INSERTION_LOW_M: f64 = 200_000.0;
    pub const INSERTION_HIGH_M: f64 = 242_000.0;
    pub const PHASE_DEG: f64 = 14.6;
    /// First phasing burn: 51.74 m/s at 410 km range.
    pub const SB1_S: f64 = 4_467.0;
    pub const SB1_MS: f64 = 51.74;
    /// The sideways burn: 1.05 m/s.
    pub const BOK_S: f64 = 5_995.0;
    pub const BOK_MS: f64 = 1.05;
    /// Second phasing burn: 31.51 m/s at 52 km.
    pub const SB2_S: f64 = 7_185.0;
    pub const SB2_MS: f64 = 31.51;
    /// The approach starts 2.07 km out (SB3-1); 12.8 m/s in its three braking burns.
    pub const APPROACH_S: f64 = 9_900.0;
    pub const BRAKING_MS: f64 = 12.79;
    /// Docked.
    pub const DOCKED_S: f64 = 11_430.0;
    /// The station's orbit then: 415 × 438 km, 51.67°.
    pub const STATION_INCLINATION_DEG: f64 = 51.67;
}

/// Where the approach starts, in the station's orbit axes (up, along, across), m.
pub const APPROACH_FROM: DVec3 = DVec3::new(-300.0, -2_000.0, 0.0);
/// The station's orbit: circular, this high, m.
pub const STATION_ALTITUDE_M: f64 = 420_000.0;
/// Launch azimuth for the station's 51.6° plane from the Cape, degrees from north.
pub const AZIMUTH_DEG: f64 = 45.02;
/// The ascent's reach round the station's plane (against the stars) at insertion, less the
/// planet's turn under it, degrees: fitted on the flight, so the ship reaches orbit 14.6°
/// behind the station (it sets where the station is at liftoff).
pub const INSERTION_ARC_DEG: f64 = 9.70;
/// When the crew launcher puts the ship in orbit, s after liftoff (measured on the flight: the
/// engine cuts off at 5 min 40 s; the Soyuz takes [`ms27::INSERTION_S`]).
pub const INSERTION_AT_S: f64 = 340.0;

/// How far ahead of the pad (round its orbit, against the stars) the station is at liftoff
/// for the ship to reach orbit [`ms27::PHASE_DEG`] behind it, degrees.
pub fn station_lead_deg(mu: f64) -> f64 {
    let r = 6_371_000.0 + STATION_ALTITUDE_M;
    let n = (mu / (r * r * r)).sqrt();
    ms27::PHASE_DEG + INSERTION_ARC_DEG - (n * INSERTION_AT_S).to_degrees()
}

/// The ascent the crew launcher flies: up the station's plane to MS-27's 200 × 242 km orbit,
/// its booster let go with propellant kept to fly home.
pub fn crew_ascent() -> AscentGuidance {
    AscentGuidance {
        periapsis_m: ms27::INSERTION_LOW_M,
        apoapsis_m: ms27::INSERTION_HIGH_M,
        azimuth_deg: AZIMUTH_DEG as f32,
        reserve_kg: 110_000.0,
        // A light crew ship on the big reusable booster climbs steeply whatever the kick
        // speed (the tune bottoms out at its floor): an 8° kick lays the climb over, handing
        // over at 47° instead of 61°, and the upper stage reaches 200 × 242 km in time.
        kick_deg: 8.0,
        max_accel_g: 4.0,
        ..Default::default()
    }
}

/// Earth's center (world), μ, and spin (world axes, rad/s; the space module keeps it in
/// inertial axes).
fn earth(space: &SpaceState) -> Option<(DVec3, f64, DVec3)> {
    let e = space.body("Earth")?;
    Some((e.world_position, e.mu, space.world_from_inertial.0 * e.spin))
}

/// The station's orbit for a launch from `pad` (world) now toward [`AZIMUTH_DEG`]: its plane
/// holds the pad and the launch heading, and it is `lead_deg` round the orbit ahead of the pad.
/// Position and velocity (inertial, against Earth's center, world axes) and the plane's normal.
pub fn station_orbit(
    space: &SpaceState,
    pad: DVec3,
    lead_deg: f64,
) -> Option<(DVec3, DVec3, DVec3)> {
    let (center, mu, spin) = earth(space)?;
    Some(orbit_over(pad - center, mu, spin, lead_deg))
}

/// [`station_orbit`] for a pad at `pad` from Earth's center, Earth turning at `spin`.
fn orbit_over(pad: DVec3, mu: f64, spin: DVec3, lead_deg: f64) -> (DVec3, DVec3, DVec3) {
    let up = pad.normalize();
    let axis = spin.normalize_or(DVec3::Y);
    let north = (axis - up * axis.dot(up)).normalize();
    let east = north.cross(up);
    let az = AZIMUTH_DEG.to_radians();
    let heading = north * az.cos() + east * az.sin();
    let normal = up.cross(heading).normalize();
    let r = 6_371_000.0 + STATION_ALTITUDE_M;
    let lead = lead_deg.to_radians();
    let dir = up * lead.cos() + heading * lead.sin();
    let along = normal.cross(dir);
    (dir * r, along * (mu / r).sqrt(), normal)
}

/// The first launch time from `from` (space clock, within a day) with the Sun at least 20°
/// over the pad at liftoff and on the station through the last half hour before docking, for
/// pictures. The pad is the world's origin.
pub fn sunlit_launch(space: &SpaceState, now: f64, from: f64) -> Option<f64> {
    let (center, mu, spin) = earth(space)?;
    let sun = (space.body("Sun")?.world_position - center).normalize();
    let w = spin.length();
    let axis = spin.normalize_or(DVec3::Y);
    let r = 6_371_000.0 + STATION_ALTITUDE_M;
    let n = (mu / (r * r * r)).sqrt();
    let lit = |p: DVec3| p.dot(sun) > 0.0 || (p - sun * p.dot(sun)).length() > 6_371_000.0;
    (0..288).map(|k| from + k as f64 * 300.0).find(|&t| {
        let pad = DQuat::from_axis_angle(axis, w * (t - now)) * -center;
        if pad.normalize().dot(sun) < 0.34 {
            return false;
        }
        let (p, v, _) = orbit_over(pad, mu, spin, station_lead_deg(mu));
        let x = p.normalize();
        let y = v.normalize();
        [9_900.0, 10_600.0, 11_000.0, 11_430.0, 11_700.0]
            .into_iter()
            .all(|s: f64| lit((x * (n * s).cos() + y * (n * s).sin()) * r))
    })
}

/// Where to spawn the station (see [`station_orbit`]) for a launch from `pad` now: its pose
/// and motion, holding its orbit's axes with its visitors' port facing back, and that port's
/// slot. Spawn it there (a body spawned elsewhere and moved keeps its first place in physics
/// for a step: at the pad, inside the rocket standing there).
pub fn station_pose(
    space: &SpaceState,
    gravity: &engine::world::Gravity,
    design: &engine_vehicles::rocket::RocketDesign,
    pad: DVec3,
    lead_deg: f64,
) -> Option<(Transform, Velocity, HoldLvlh, usize)> {
    let (r, v, _) = station_orbit(space, pad, lead_deg)?;
    let (center, _, _) = earth(space)?;
    let all: Vec<usize> = (0..design.parts.len()).collect();
    let port = ports(design, &all)
        .into_iter()
        .filter(|p| p.free)
        .max_by(|a, b| (-a.axis.z).total_cmp(&-b.axis.z))?;
    let along = -port.axis;
    let up = if port.axis.dot(Vec3::Y).abs() < 0.9 {
        Vec3::Y
    } else {
        Vec3::X
    };
    let p = center + r;
    let q = lvlh_attitude(along, up, v.normalize().as_vec3(), r.normalize().as_vec3());
    let world_v = v - gravity.frame_spin.as_dvec3().cross(p - gravity.frame_pivot);
    Some((
        Transform::from_translation(p).with_rotation(q),
        Velocity {
            linear: world_v.as_vec3(),
            angular: Vec3::ZERO,
        },
        HoldLvlh { along, up },
        port.slot,
    ))
}

/// A body flown on its exact Kepler path round Earth by the game while it is far from the
/// ship in focus: physics rests regions far past the focus, and a station 500 km off stood
/// still in the sky. Held kinematic (its rocket "clamped") and placed every frame, turned to
/// its orbit's axes; let go to physics, as it is, once the ship comes close.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct OnConic {
    /// Its centre of mass against Earth's center, inertial axes.
    pub conic: Conic,
}

/// Puts the spawned `station` (its pose, velocity and [`HoldLvlh`] set) on its conic.
pub fn put_on_conic(world: &mut World, station: Entity) -> Option<()> {
    let space = world.get_resource::<SpaceState>()?.clone();
    let gravity = world.resource::<engine::world::Gravity>().clone();
    let clock = world.resource::<SpaceClock>().seconds;
    let (center, mu, _) = earth(&space)?;
    let tf = *world.get::<Transform>(station)?;
    let vel = *world.get::<Velocity>(station)?;
    let com = world
        .get::<engine::world::physics::RigidBody>(station)?
        .center_of_mass
        .unwrap_or(Vec3::ZERO);
    let p = tf.translation + (tf.rotation * com).as_dvec3();
    let to_inertial = space.world_from_inertial.0.inverse();
    let r = to_inertial * (p - center);
    let v = to_inertial * gravity.inertial_velocity(p, vel.linear);
    let mut e = world.entity_mut(station);
    if let Some(mut rocket) = e.get_mut::<Rocket>() {
        rocket.clamped = true;
    }
    if let Some(mut rb) = e.get_mut::<engine::world::physics::RigidBody>() {
        rb.kind = engine::world::physics::BodyKind::Kinematic;
    }
    e.insert(OnConic {
        conic: Conic::new(r, v, mu, clock),
    });
    Some(())
}

/// Places every [`OnConic`] body where its path has it now (after the space module has
/// placed the bodies, so world and inertial axes are of this moment).
fn fly_on_conics(
    clock: Res<SpaceClock>,
    space: Option<Res<SpaceState>>,
    gravity: Res<engine::world::Gravity>,
    mut q: Query<(
        &OnConic,
        Option<&HoldLvlh>,
        &engine::world::physics::RigidBody,
        &mut Transform,
        &mut Velocity,
    )>,
) {
    let Some(space) = space else {
        return;
    };
    let Some(earth_now) = space.body("Earth") else {
        return;
    };
    for (on, hold, rb, mut tf, mut vel) in &mut q {
        let (r, v) = on.conic.state_at(clock.seconds);
        let p = space.to_world(earth_now.inertial_position + r);
        let v_w = space.world_from_inertial.0 * v;
        let rot = match hold {
            Some(h) => {
                let fwd = v_w.normalize();
                let up = (space.world_from_inertial.0 * r).normalize();
                let fwd = (fwd - up * fwd.dot(up)).normalize();
                lvlh_attitude(h.along, h.up, fwd.as_vec3(), up.as_vec3())
            }
            None => tf.rotation,
        };
        let com = rb.center_of_mass.unwrap_or(Vec3::ZERO);
        tf.translation = p - (rot * com).as_dvec3();
        tf.rotation = rot;
        vel.linear = (v_w - gravity.frame_spin.as_dvec3().cross(p - gravity.frame_pivot)).as_vec3();
        vel.angular = Vec3::ZERO;
    }
}

/// Hands an [`OnConic`] station to physics (as it moves now).
fn let_go(commands: &mut Commands, station: Entity) {
    commands.queue(move |world: &mut World| {
        let mut e = world.entity_mut(station);
        if e.take::<OnConic>().is_none() {
            return;
        }
        if let Some(mut rocket) = e.get_mut::<Rocket>() {
            rocket.clamped = false;
        }
        if let Some(mut rb) = e.get_mut::<engine::world::physics::RigidBody>() {
            rb.kind = engine::world::physics::BodyKind::Dynamic;
        }
    });
}

/// Within this distance of the ship the station flies by physics, m.
const PHYSICS_NEAR_M: f64 = 8_000.0;

/// The ship against the station in the station's orbit axes, curved round the orbit: height
/// over the station's radius, distance along the orbit at its radius (ahead positive), and
/// distance off its plane, m.
pub fn relative(station: (DVec3, DVec3), ship: DVec3) -> DVec3 {
    let (rs, vs) = station;
    let z = rs.cross(vs).normalize();
    let a = rs.cross(ship).dot(z).atan2(rs.dot(ship));
    DVec3::new(ship.length() - rs.length(), rs.length() * a, ship.dot(z))
}

/// The ship's own axes for a burn: out from the planet and along its flight in its plane.
fn ship_axes(r: DVec3, v: DVec3) -> (DVec3, DVec3) {
    let x = r.normalize();
    let h = r.cross(v).normalize();
    (x, h.cross(x))
}

/// The in-plane velocity change (up, along the ship's flight) that coasts the ship from `ship`
/// to `aim` (height and along-track against the station; see [`relative`]) `dt` seconds on,
/// found by Newton's method from `guess`; its motion across the station's plane taken out
/// too if `null_across`. The whole change (inertial), or None if it does not converge.
pub fn shoot(
    mu: f64,
    ship: (DVec3, DVec3),
    station: (DVec3, DVec3),
    dt: f64,
    aim: DVec2,
    guess: DVec2,
    null_across: bool,
) -> Option<(DVec3, DVec2)> {
    let (x, y) = ship_axes(ship.0, ship.1);
    let normal = station.0.cross(station.1).normalize();
    let across = if null_across {
        -normal * ship.1.dot(normal)
    } else {
        DVec3::ZERO
    };
    let st = Conic::new(station.0, station.1, mu, 0.0).state_at(dt);
    let miss = |dv: DVec2| -> DVec2 {
        let v = ship.1 + x * dv.x + y * dv.y + across;
        let (p, _) = Conic::new(ship.0, v, mu, 0.0).state_at(dt);
        let rel = relative(st, p);
        DVec2::new(rel.x, rel.y) - aim
    };
    let mut dv = guess;
    for _ in 0..12 {
        let f = miss(dv);
        if f.length() < 0.05 {
            return Some((x * dv.x + y * dv.y + across, dv));
        }
        let h = 0.01;
        let jx = (miss(dv + DVec2::X * h) - f) / h;
        let jy = (miss(dv + DVec2::Y * h) - f) / h;
        let det = jx.x * jy.y - jy.x * jx.y;
        if det.abs() < 1e-12 {
            return None;
        }
        let step = DVec2::new(jy.y * f.x - jy.x * f.y, -jx.y * f.x + jx.x * f.y) / det;
        dv -= step.clamp_length_max(200.0);
    }
    let f = miss(dv);
    (f.length() < 1.0).then_some((x * dv.x + y * dv.y + across, dv))
}

/// Coasts `s` (position, velocity) by `dt`.
fn coast(mu: f64, s: (DVec3, DVec3), dt: f64) -> (DVec3, DVec3) {
    Conic::new(s.0, s.1, mu, 0.0).state_at(dt)
}

/// The two phasing burns planned together: SB1 at `t1` (from the ship's state then) aimed at
/// a point at `t2` chosen so SB1 and SB2 (from there to `aim3` at `t3`) take the least speed
/// between them and the braking left on arrival. Times are from `ship`'s and `station`'s
/// epoch. Returns SB1's aim point and
/// the two sizes, m/s.
pub fn plan_phasing(
    mu: f64,
    ship: (DVec3, DVec3),
    station: (DVec3, DVec3),
    t1: f64,
    t2: f64,
    t3: f64,
    aim3: DVec2,
) -> Option<(DVec2, f64, f64)> {
    let ship1 = coast(mu, ship, t1);
    let st1 = coast(mu, station, t1);
    let (x1, y1) = ship_axes(ship1.0, ship1.1);
    let cost = |dv: DVec2| -> Option<(f64, f64, f64, DVec2)> {
        let v = ship1.1 + x1 * dv.x + y1 * dv.y;
        let after = (ship1.0, v);
        let s2 = coast(mu, after, t2 - t1);
        let st2 = coast(mu, st1, t2 - t1);
        let rel = relative(st2, s2.0);
        let (b2, _) = shoot(mu, s2, st2, t3 - t2, aim3, DVec2::new(0.0, 20.0), false)?;
        let b1 = dv.length();
        // What the approach must then take off: the ship's speed against the station seen in
        // the station's turning axes when it arrives (left out, the cheapest pair of burns
        // had it arrive on a 395 × 465 km orbit, swinging past at 40 m/s).
        let s3 = coast(mu, (s2.0, s2.1 + b2), t3 - t2);
        let st3 = coast(mu, st2, t3 - t2);
        let w = st3.0.cross(st3.1) / st3.0.length_squared();
        let b3 = (s3.1 - st3.1 - w.cross(s3.0 - st3.0)).length();
        Some((
            b1 + b2.length() + b3,
            b1,
            b2.length(),
            DVec2::new(rel.x, rel.y),
        ))
    };
    // A coarse search over the first burn, then pattern search down to 1 cm/s.
    let mut best: Option<(f64, DVec2)> = None;
    for up in [-10.0, -5.0, 0.0, 5.0, 10.0] {
        for along in (0..=16).map(|k| k as f64 * 6.0) {
            let dv = DVec2::new(up, along);
            if let Some((c, ..)) = cost(dv)
                && best.is_none_or(|b| c < b.0)
            {
                best = Some((c, dv));
            }
        }
    }
    let (mut c, mut dv) = best?;
    let mut step = 4.0;
    while step > 0.01 {
        let mut moved = false;
        for d in [DVec2::X, -DVec2::X, DVec2::Y, -DVec2::Y] {
            if let Some((cc, ..)) = cost(dv + d * step)
                && cc < c - 1e-6
            {
                c = cc;
                dv += d * step;
                moved = true;
            }
        }
        if !moved {
            step *= 0.5;
        }
    }
    let (_, b1, b2, aim2) = cost(dv)?;
    Some((aim2, b1, b2))
}

/// Where the trip is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CrewPhase {
    /// On the way up.
    #[default]
    Ascent,
    /// In orbit, the crew ship let go of the upper stage; the phasing burns next.
    Phasing,
    /// Closing on the station on the thrusters.
    Approach,
    Docked,
    Failed,
}

/// A burn of the trip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CrewBurn {
    Sb1,
    Bok,
    Sb2,
}

impl CrewBurn {
    pub fn name(self) -> &'static str {
        match self {
            CrewBurn::Sb1 => "SB1",
            CrewBurn::Bok => "sideways burn",
            CrewBurn::Sb2 => "SB2",
        }
    }

    /// MS-27's time for it, from liftoff, s, and its size, m/s.
    pub fn ms27(self) -> (f64, f64) {
        match self {
            CrewBurn::Sb1 => (ms27::SB1_S, ms27::SB1_MS),
            CrewBurn::Bok => (ms27::BOK_S, ms27::BOK_MS),
            CrewBurn::Sb2 => (ms27::SB2_S, ms27::SB2_MS),
        }
    }
}

/// What a burn did.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CrewBurnRecord {
    pub name: &'static str,
    /// Its size as planned at orbit insertion, m/s.
    pub planned_ms: f64,
    /// Space clock at ignition and cut-off.
    pub ignite: f64,
    pub cutoff: f64,
    /// Speed given (thrust over mass, summed), m/s.
    pub flown_ms: f64,
    /// Distance to the station at ignition, m.
    pub range_m: f64,
}

/// The trip's state over time, once a minute (and every few seconds in a burn).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CrewSample {
    /// Since liftoff, s.
    pub t: f64,
    /// The ship against the station (see [`relative`]), m, and the straight-line distance.
    pub rel: DVec3,
    pub range_m: f64,
    /// The ship's orbit: lowest and highest over the sea, m.
    pub low_m: f64,
    pub high_m: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Active {
    burn: CrewBurn,
    /// Flown on the attitude thrusters (else the engine).
    thrusters: bool,
    /// The velocity change to give, inertial axes (fixed among the stars), m/s.
    dv: DVec3,
    /// Space clock to light at: half the burn before its planned time, so it is centred there.
    ignite_at: f64,
    /// Longest it may run, s.
    max_s: f64,
    lit: bool,
    cut: bool,
    cut_at: f64,
}

/// The crew ship's trip, flown by itself (see the module docs). On an entity of its own (the
/// ship is gone once it docks): name the ship and the station.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct CrewMission {
    pub ship: Entity,
    pub station: Entity,
    /// The station's visitors' port.
    pub station_port: usize,
    pub phase: CrewPhase,
    /// Space clock at liftoff.
    pub launch_t: Option<f64>,
    /// Since liftoff, s: orbit insertion, and the orbit and phase behind the station there
    /// (degrees round the station's orbit).
    pub insertion_s: f64,
    pub insertion_low_m: f64,
    pub insertion_high_m: f64,
    pub insertion_phase_deg: f64,
    /// SB1's aim at SB2's time (height, along the orbit against the station), m, and the burns'
    /// planned sizes, m/s.
    pub aim2: DVec2,
    pub planned: [f64; 3],
    pub burns: Vec<CrewBurnRecord>,
    pub track: Vec<CrewSample>,
    /// The approach, from the guidance (copied: it goes with the ship at capture).
    pub approach: Vec<ApproachSample>,
    pub approach_events: Vec<(String, ApproachSample)>,
    pub approach_dv_ms: f64,
    /// Since liftoff, s.
    pub approach_s: f64,
    pub docked_s: f64,
    pub notes: Vec<String>,
    /// The next event's space clock time (the warp runs up to it).
    pub next_at: f64,
    /// Real time wanted from (space clock); `f64::INFINITY` when none is.
    queue: Vec<(f64, CrewBurn)>,
    active: Option<Active>,
    separated_at: Option<f64>,
    cut_at: Option<f64>,
    sample_at: f64,
}

impl CrewMission {
    pub fn new(ship: Entity, station: Entity, station_port: usize) -> Self {
        Self {
            ship,
            station,
            station_port,
            phase: CrewPhase::Ascent,
            launch_t: None,
            insertion_s: 0.0,
            insertion_low_m: 0.0,
            insertion_high_m: 0.0,
            insertion_phase_deg: 0.0,
            aim2: DVec2::ZERO,
            planned: [0.0; 3],
            burns: Vec::new(),
            track: Vec::new(),
            approach: Vec::new(),
            approach_events: Vec::new(),
            approach_dv_ms: 0.0,
            approach_s: 0.0,
            docked_s: 0.0,
            notes: Vec::new(),
            next_at: 0.0,
            queue: Vec::new(),
            active: None,
            separated_at: None,
            cut_at: None,
            sample_at: 0.0,
        }
    }

    fn note(&mut self, t: f64, s: String) {
        let since = self.launch_t.map_or(0.0, |l| t - l);
        let line = format!("L+{} {s}", clock_text(since));
        engine::core::log::info!("crew flight: {line}");
        self.notes.push(line);
    }

    /// The burn under way, if any.
    pub fn burning(&self) -> Option<&'static str> {
        self.active.map(|a| a.burn.name())
    }

    /// The next burn and its time since liftoff.
    pub fn next_burn(&self) -> Option<(&'static str, f64)> {
        let l = self.launch_t?;
        self.queue.first().map(|(t, b)| (b.name(), t - l))
    }
}

/// `h:mm:ss`.
pub fn clock_text(s: f64) -> String {
    let s = s.max(0.0).round() as i64;
    format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

/// The upper stage is let go this long after cut-off, s.
const SEPARATE_AFTER_S: f64 = 4.0;
/// Seconds of turning before each burn.
const TURN_S: f64 = 240.0;
/// Pointing needed to light the engine, degrees.
const IGNITE_OFF_DEG: f64 = 5.0;
/// Each burn is planned this long before its turn starts, s.
const PLAN_AHEAD_S: f64 = 60.0;
/// Burns up to this size go on the attitude thrusters, m/s.
const THRUSTER_BURN_MAX_MS: f64 = 3.0;

/// The first time, between `from` and `to` seconds on, that the ship (coasting) crosses the
/// station's plane, s.
fn plane_crossing(
    mu: f64,
    ship: (DVec3, DVec3),
    station: (DVec3, DVec3),
    from: f64,
    to: f64,
) -> Option<f64> {
    let z = |k: f64| {
        let s = coast(mu, ship, k);
        let st = coast(mu, station, k);
        s.0.dot(st.0.cross(st.1).normalize())
    };
    let step = 20.0;
    let mut a = from;
    let mut za = z(a);
    while a < to {
        let b = (a + step).min(to);
        let zb = z(b);
        if za.signum() != zb.signum() {
            let (mut lo, mut hi, mut zl) = (a, b, za);
            for _ in 0..40 {
                let mid = 0.5 * (lo + hi);
                let zm = z(mid);
                if zm.signum() == zl.signum() {
                    (lo, zl) = (mid, zm);
                } else {
                    hi = mid;
                }
            }
            return Some(0.5 * (lo + hi));
        }
        (a, za) = (b, zb);
    }
    None
}

type ShipQuery<'a> = (
    &'a mut Rocket,
    &'a mut VehicleControls,
    &'a VehicleForces,
    Option<&'a AscentGuidance>,
    Option<&'a ProximityGuidance>,
);

/// Flies the trip (fixed step, beside the other guidance).
#[allow(clippy::too_many_arguments)]
fn fly(
    mut commands: Commands,
    clock: Res<SpaceClock>,
    space: Option<Res<SpaceState>>,
    gravity: Res<engine::world::Gravity>,
    mut missions: Query<&mut CrewMission>,
    mut ships: Query<ShipQuery, Without<HoldLvlh>>,
    stations: Query<(&Rocket, &VehicleForces, Option<&Docked>), With<HoldLvlh>>,
    on_conic: Query<(), With<OnConic>>,
) {
    let Some((center, mu, _)) = space.as_deref().and_then(earth) else {
        return;
    };
    let t = clock.seconds;
    for mut m in &mut missions {
        let m = &mut *m;
        if matches!(m.phase, CrewPhase::Docked | CrewPhase::Failed) {
            continue;
        }
        let Ok((_, sforces, docked)) = stations.get(m.station) else {
            continue;
        };
        let sf = sforces.frame;
        let st = (
            sf.com - center,
            gravity.inertial_velocity(sf.com, sf.linear),
        );
        if let Some(d) = docked
            && let Some(c) = d.contacts.last()
            && m.phase == CrewPhase::Approach
        {
            m.phase = CrewPhase::Docked;
            m.docked_s = t - m.launch_t.unwrap_or(t);
            m.note(
                t,
                format!(
                    "docked: contact at {:.3} m/s, {:.3} m off the axis, {:.2}° off, {:.3} m/s sideways",
                    c.closing_ms, c.offset_m, c.angle_deg, c.lateral_speed_ms
                ),
            );
            m.next_at = t;
            continue;
        }
        let Ok((mut rocket, mut controls, forces, ascent, prox)) = ships.get_mut(m.ship) else {
            if m.phase == CrewPhase::Approach {
                // Gone in the capture this step: the station's record comes next step.
                continue;
            }
            m.phase = CrewPhase::Failed;
            m.note(t, "the ship is gone".into());
            continue;
        };
        let f = forces.frame;
        let ship = (f.com - center, gravity.inertial_velocity(f.com, f.linear));
        let rel = relative(st, ship.0);
        let range = (ship.0 - st.0).length();
        if range < PHYSICS_NEAR_M && on_conic.contains(m.station) {
            let_go(&mut commands, m.station);
            m.note(
                t,
                format!("station flown by physics from {:.1} km", range / 1e3),
            );
        }
        if m.launch_t.is_none()
            && ascent.is_some_and(|a| a.phase != AscentPhase::Prelaunch && a.elapsed_s > 0.0)
        {
            m.launch_t = Some(t - ascent.map_or(0.0, |a| a.elapsed_s));
        }
        let since = t - m.launch_t.unwrap_or(t);
        let o = Conic::new(ship.0, ship.1, mu, 0.0);
        let every = if m.active.is_some() { 5.0 } else { 60.0 };
        if m.launch_t.is_some() && t >= m.sample_at {
            m.sample_at = t + every;
            m.track.push(CrewSample {
                t: since,
                rel,
                range_m: range,
                low_m: o.periapsis() - 6_371_000.0,
                high_m: o.apoapsis() - 6_371_000.0,
            });
        }
        match m.phase {
            CrewPhase::Ascent => {
                m.next_at = t;
                let Some(a) = ascent else {
                    continue;
                };
                if a.phase == AscentPhase::Failed {
                    m.phase = CrewPhase::Failed;
                    m.note(t, "the ascent failed".into());
                    continue;
                }
                if a.phase != AscentPhase::Orbit {
                    continue;
                }
                // In orbit: let go of the upper stage once its engine has wound down (its
                // tail-off is part of the insertion), then plan the phasing.
                let cut = *m.cut_at.get_or_insert(t);
                if t - cut < SEPARATE_AFTER_S {
                    continue;
                }
                let sep = *m.separated_at.get_or_insert_with(|| {
                    rocket.stage_requests += 1;
                    t
                });
                if t - sep < 10.0 {
                    continue;
                }
                // What is left is the crew ship (the launcher's name stayed with it).
                rocket.design.name = "Crew ship".into();
                // Measured once the engines have wound down and the stage is away.
                m.insertion_s = cut - m.launch_t.unwrap_or(cut);
                m.insertion_low_m = o.periapsis() - 6_371_000.0;
                m.insertion_high_m = o.apoapsis() - 6_371_000.0;
                m.insertion_phase_deg = -rel.y / st.0.length() * 180.0 / std::f64::consts::PI;
                let (lo, hi, ph) = (m.insertion_low_m, m.insertion_high_m, m.insertion_phase_deg);
                m.note(
                    cut,
                    format!(
                        "orbit: {:.1} × {:.1} km, {ph:.2}° behind the station, {:.1} km off its plane and turned {:.3}° from it",
                        lo / 1e3,
                        hi / 1e3,
                        rel.z / 1e3,
                        ship.0
                            .cross(ship.1)
                            .angle_between(st.0.cross(st.1))
                            .to_degrees()
                    ),
                );
                commands.entity(m.ship).remove::<AscentGuidance>();
                controls.throttle = 0.0;
                rocket.steer = Steer::Free;
                rocket.sas = false;
                let l = m.launch_t.unwrap_or(t);
                let (t1, t2, t3) = (
                    l + ms27::SB1_S - t,
                    l + ms27::SB2_S - t,
                    l + ms27::APPROACH_S - t,
                );
                let aim3 = DVec2::new(APPROACH_FROM.x, APPROACH_FROM.y);
                match plan_phasing(mu, ship, st, t1, t2, t3, aim3) {
                    Some((aim2, b1, b2)) => {
                        m.aim2 = aim2;
                        m.planned = [b1, 0.0, b2];
                        // The sideways burn where the ship crosses the station's plane, the
                        // first time before SB1: there one push turns its plane onto the
                        // station's (anywhere else it would swing across and back).
                        let lead = TURN_S + PLAN_AHEAD_S;
                        let node = plane_crossing(mu, ship, st, lead + 120.0, t1 - lead - 400.0)
                            .map_or(l + ms27::BOK_S, |k| t + k);
                        m.queue = vec![
                            (l + ms27::SB1_S, CrewBurn::Sb1),
                            (node, CrewBurn::Bok),
                            (l + ms27::SB2_S, CrewBurn::Sb2),
                        ];
                        m.queue.sort_by(|a, b| a.0.total_cmp(&b.0));
                        m.phase = CrewPhase::Phasing;
                        m.note(
                            t,
                            format!(
                                "phasing planned: SB1 {b1:.1} m/s to {:.1} km below and {:.0} km behind at SB2, SB2 {b2:.1} m/s",
                                -aim2.x / 1e3,
                                -aim2.y / 1e3
                            ),
                        );
                    }
                    None => {
                        m.phase = CrewPhase::Failed;
                        m.note(t, "no phasing plan".into());
                    }
                }
            }
            CrewPhase::Phasing => {
                let push_max = rocket.rcs_push().0 as f64;
                let mass = (rocket.telemetry.mass_kg as f64).max(1.0);
                let world_from_inertial = space
                    .as_deref()
                    .map_or(DQuat::IDENTITY, |s| s.world_from_inertial.0);
                let l = m.launch_t.unwrap_or(t);
                if let Some(mut a) = m.active.take() {
                    let thrusters = a.thrusters;
                    let size = a.dv.length();
                    let dir = (world_from_inertial * a.dv).normalize_or(DVec3::Y);
                    let rec = m.burns.last_mut().expect("the burn's record");
                    if a.lit {
                        rec.flown_ms +=
                            (rocket.telemetry.thrust_n + rocket.telemetry.rcs_push_n) as f64 / mass
                                * f.dt as f64;
                    }
                    let accel = if thrusters {
                        push_max / mass
                    } else {
                        main_thrust(&rocket) / mass
                    };
                    let step = accel * f.dt as f64;
                    if a.lit
                        && !a.cut
                        && (rec.flown_ms + step * 0.5 >= size || t - rec.ignite > a.max_s)
                    {
                        a.cut = true;
                        a.cut_at = t;
                        rec.cutoff = t;
                    }
                    rocket.steer = Steer::Point {
                        direction: dir.as_vec3(),
                        up: ship.0.normalize().as_vec3(),
                    };
                    rocket.sas = false;
                    let off = (f.rotation * Vec3::Y)
                        .as_dvec3()
                        .angle_between(dir)
                        .to_degrees();
                    // The thrusters push any way: they need no turn.
                    if !a.lit && t >= a.ignite_at && (thrusters || off < IGNITE_OFF_DEG) {
                        a.lit = true;
                        rec.ignite = t;
                        rec.range_m = range;
                    }
                    let burning = a.lit && !a.cut;
                    controls.throttle = if burning && !thrusters { 1.0 } else { 0.0 };
                    if burning && thrusters && push_max > 0.0 {
                        let left = (size - rec.flown_ms).max(0.0);
                        // Thruster axes: the ship's own (x right, y nose, z belly).
                        let local = f.rotation.inverse().as_dquat() * dir;
                        let k = (left / step.max(1e-6)).min(1.0);
                        rocket.translate_axes = (local * k).as_vec3();
                    } else {
                        rocket.translate_axes = Vec3::ZERO;
                    }
                    rocket.translate = 0.0;
                    m.next_at = t;
                    if a.cut && t - a.cut_at > 3.0 {
                        let r = rec.clone();
                        m.note(
                            t,
                            format!(
                                "{} done: {:.2} m/s over {:.0} s ({:.2} planned at insertion), {:.0} × {:.0} km, {:.1} km from the station",
                                r.name,
                                r.flown_ms,
                                r.cutoff - r.ignite,
                                r.planned_ms,
                                (o.periapsis() - 6_371_000.0) / 1e3,
                                (o.apoapsis() - 6_371_000.0) / 1e3,
                                range / 1e3
                            ),
                        );
                        rocket.steer = Steer::Free;
                        controls.throttle = 0.0;
                        rocket.translate_axes = Vec3::ZERO;
                    } else {
                        m.active = Some(a);
                    }
                    continue;
                }
                controls.throttle = 0.0;
                rocket.translate = 0.0;
                rocket.translate_axes = Vec3::ZERO;
                let Some(&(at, burn)) = m.queue.first() else {
                    // The approach next.
                    let start = l + ms27::APPROACH_S;
                    m.next_at = start;
                    if t >= start {
                        // The port on its nose.
                        let port = free_port(&rocket, Vec3::Y).map(|p| p.slot);
                        let Some(port) = port else {
                            m.phase = CrewPhase::Failed;
                            m.note(t, "the ship has no free port".into());
                            continue;
                        };
                        let mut guidance = ProximityGuidance::new(m.station, port, m.station_port);
                        // MS-27's pace: about 25 minutes from 2 km to contact.
                        guidance.braking_s = 600.0;
                        guidance.hold_s = 150.0;
                        commands.entity(m.ship).insert((
                            guidance,
                            Docking {
                                target: Some(m.station),
                                port,
                                target_port: m.station_port,
                                ..Default::default()
                            },
                        ));
                        m.phase = CrewPhase::Approach;
                        m.approach_s = since;
                        m.note(
                            t,
                            format!(
                                "approach from {:.2} km: {:.0} m up, {:.0} m along, {:.0} m across",
                                range / 1e3,
                                rel.x,
                                rel.y,
                                rel.z
                            ),
                        );
                    }
                    continue;
                };
                // Planned once, a few minutes ahead: the burn as one kick at its time (both
                // coasted there), then flown on that heading among the stars for its size.
                let lead = TURN_S + PLAN_AHEAD_S;
                m.next_at = at - lead;
                if t < at - lead {
                    if !matches!(rocket.steer, Steer::Free) {
                        rocket.steer = Steer::Free;
                        rocket.sas = false;
                    }
                    continue;
                }
                m.queue.remove(0);
                let k = (at - t).max(0.0);
                let ship_then = coast(mu, ship, k);
                let st_then = coast(mu, st, k);
                let need = match burn {
                    CrewBurn::Sb1 => shoot(
                        mu,
                        ship_then,
                        st_then,
                        l + ms27::SB2_S - at,
                        m.aim2,
                        DVec2::new(0.0, m.planned[0]),
                        false,
                    )
                    .map(|(d, _)| d),
                    CrewBurn::Sb2 => shoot(
                        mu,
                        ship_then,
                        st_then,
                        l + ms27::APPROACH_S - at,
                        DVec2::new(APPROACH_FROM.x, APPROACH_FROM.y),
                        DVec2::new(0.0, m.planned[2]),
                        true,
                    )
                    .map(|(d, _)| d),
                    CrewBurn::Bok => {
                        let n = st_then.0.cross(st_then.1).normalize();
                        Some(-n * ship_then.1.dot(n))
                    }
                };
                let Some(dv) = need else {
                    m.note(t, format!("{}: no solution, left out", burn.name()));
                    continue;
                };
                // A small push on the thrusters; a bigger one on the engine (the thrusters'
                // propellant is kept for the approach).
                let thrusters = burn == CrewBurn::Bok && dv.length() < THRUSTER_BURN_MAX_MS;
                let accel = if thrusters {
                    push_max / mass
                } else {
                    main_thrust(&rocket) / mass
                }
                .max(1e-3);
                let burn_s = dv.length() / accel;
                let planned = match burn {
                    CrewBurn::Sb1 => m.planned[0],
                    CrewBurn::Bok => dv.length(),
                    CrewBurn::Sb2 => m.planned[2],
                };
                if burn == CrewBurn::Bok {
                    m.planned[1] = planned;
                }
                let ignite_at = at - burn_s * 0.5;
                m.burns.push(CrewBurnRecord {
                    name: burn.name(),
                    planned_ms: planned,
                    ignite: ignite_at,
                    cutoff: ignite_at,
                    flown_ms: 0.0,
                    range_m: range,
                });
                m.active = Some(Active {
                    burn,
                    thrusters,
                    dv: world_from_inertial.inverse() * dv,
                    ignite_at,
                    max_s: burn_s * 1.5 + 10.0,
                    lit: false,
                    cut: false,
                    cut_at: t,
                });
                m.next_at = t;
                m.note(
                    t,
                    format!(
                        "{}: {:.2} m/s at L+{}, {:.0} s on the {}, {:.1} km from the station",
                        burn.name(),
                        dv.length(),
                        clock_text(at - l),
                        burn_s,
                        if thrusters { "thrusters" } else { "engine" },
                        range / 1e3
                    ),
                );
            }
            CrewPhase::Approach => {
                m.next_at = t;
                if let Some(g) = prox {
                    if let Some(s) = g.track.last()
                        && m.approach.last().is_none_or(|l| l.t < s.t)
                    {
                        m.approach.push(*s);
                    }
                    for e in &g.events[m.approach_events.len().min(g.events.len())..] {
                        m.approach_events.push((e.what.clone(), e.sample));
                    }
                    m.approach_dv_ms = g.dv_ms;
                    if g.phase == ApproachPhase::Aborted {
                        m.phase = CrewPhase::Failed;
                        m.note(t, "the approach was given up".into());
                    }
                }
            }
            CrewPhase::Docked | CrewPhase::Failed => {}
        }
    }
}

/// The ship's main engines at full throttle in vacuum, N (not the capsule's soft-landing
/// motor).
fn main_thrust(rocket: &Rocket) -> f64 {
    rocket
        .parts
        .iter()
        .filter_map(|&i| rocket.design.parts[i].engine.as_ref())
        .filter(|e| e.propellant != engine_vehicles::rocket::Propellant::Solid)
        .map(|e| e.thrust_at(0.0) as f64)
        .sum()
}

/// Holds the station's attitude while it is on the rails (physics, and with it the station's
/// gyros, wait there): turned to its orbit's axes every frame, as they would hold it.
fn hold_on_rails(
    space: Option<Res<SpaceState>>,
    gravity: Res<engine::world::Gravity>,
    mut q: Query<(&HoldLvlh, &mut Transform, &Velocity), With<OnRails>>,
) {
    let Some((center, _, _)) = space.as_deref().and_then(earth) else {
        return;
    };
    for (hold, mut tf, vel) in &mut q {
        let r = tf.translation - center;
        let v = gravity.inertial_velocity(tf.translation, vel.linear);
        let h = r.cross(v);
        let fwd = h.cross(r).normalize();
        tf.rotation = lvlh_attitude(hold.along, hold.up, fwd.as_vec3(), r.normalize().as_vec3());
    }
}

/// The warp steps the trip picks from.
const WARPS: [f64; 8] = [1.0, 2.0, 5.0, 10.0, 50.0, 100.0, 1_000.0, 10_000.0];

/// Drives the time warp toward the next event (each frame).
pub fn warp(time: Res<Time>, mut clock: ResMut<SpaceClock>, q: Query<&CrewMission>) {
    let Some(m) = q
        .iter()
        .find(|m| !matches!(m.phase, CrewPhase::Docked | CrewPhase::Failed))
    else {
        return;
    };
    let dt = time.delta_secs_f64().max(1e-3);
    let left = m.next_at - 30.0 - clock.seconds;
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

/// The trip's systems.
pub struct CrewMissionPlugin;

impl Plugin for CrewMissionPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            fly.in_set(engine_vehicles::VehicleSet::Controls)
                .after(engine_vehicles::rocket::guidance::ascent_system)
                .before(engine_vehicles::rocket::rendezvous::proximity_system),
        )
        .add_systems(Update, (warp, hold_on_rails))
        .add_systems(PostUpdate, fly_on_conics.after(engine_space::SpacePlaced));
    }
}
