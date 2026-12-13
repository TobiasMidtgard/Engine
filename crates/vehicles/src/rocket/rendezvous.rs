//! The last kilometres to another ship, on the attitude thrusters, and holding a station in
//! its orbit's own axes.
//!
//! [`ProximityGuidance`] takes a chaser from a few kilometres behind and below a target to
//! contact at one of its docking ports, the way crewed ships close on the International
//! Space Station:
//!
//! 1. **Braking.** Hill's equations ([`hill::transfer`]; the space module's
//!    `engine_space::relative` holds the same with its checks against exact orbits) give the
//!    relative velocity that coasts to a hold point on the port's axis, `hold_m` out, in the
//!    time set for it; the thrusters keep the ship on that velocity, solved again every step
//!    against where it really is.
//! 2. **Hold.** Station-keeping at the hold point while the crew (here, the guidance) checks
//!    the line-up.
//! 3. **Final approach.** Straight in along the port's axis, slowing with the distance left
//!    (half a metre a second far out, a tenth of one at the end), the sideways error steered
//!    out on the way; the thrusters also cancel the orbit's own pull across the line (a ship
//!    holding a straight line in a target's turning axes has to push against the Coriolis and
//!    tidal accelerations).
//!
//! The thrusters translate the ship along its own axes ([`Rocket::translate_axes`]) while it
//! points its port at the target's. Contact and capture are [`super::docking`]'s.
//!
//! [`HoldLvlh`] turns a ship (a station) to face along its orbit and keep doing so, as the
//! International Space Station flies, so its ports stay put in the frame a visitor
//! approaches in.

use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_world::Gravity;
use engine_world::physics::{RigidBody, Velocity};

use super::docking::{Port, port_in_world, ports};
use super::flight::{Rocket, Steer};
use super::guidance::around;
use crate::chassis::VehicleForces;

/// Where the approach is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ApproachPhase {
    #[default]
    Braking,
    Hold,
    Final,
    /// Joined to the target (the guidance's ship is gone; read [`super::docking::Docked`]).
    Docked,
    /// Out of propellant or lost the target.
    Aborted,
}

/// One second of the approach, for charts and tests.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApproachSample {
    pub t: f64,
    /// Distance between the two ports' faces, m, and how fast it closes, m/s.
    pub range_m: f64,
    pub closing_ms: f64,
    /// Chaser port against the target port in the target's orbit axes (up, along the flight,
    /// across), m.
    pub lvlh: [f64; 3],
    /// Off the port's axis, m.
    pub offset_m: f64,
    /// Speed given by the thrusters so far, m/s.
    pub dv_ms: f64,
}

/// Something that happened on the way in.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApproachEvent {
    pub what: String,
    pub sample: ApproachSample,
}

/// Close on a target's docking port and touch it (see the module docs). Put it, with a
/// [`super::docking::Docking`] naming the same ports, on a ship a few kilometres from its
/// target.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProximityGuidance {
    #[serde(skip)]
    pub target: Option<Entity>,
    /// Our port's part slot and the target's.
    pub port: usize,
    pub target_port: usize,
    /// The hold point's distance out along the port's axis, m.
    pub hold_m: f64,
    /// Time to coast from where braking starts to the hold point, s.
    pub braking_s: f64,
    /// Station-keeping at the hold point, s.
    pub hold_s: f64,
    /// Closing speed far out and at contact, m/s, and the distance over which it slows, m.
    pub approach_ms: f64,
    pub contact_ms: f64,
    pub slow_over_m: f64,
    pub phase: ApproachPhase,
    pub elapsed_s: f64,
    pub phase_s: f64,
    pub dv_ms: f64,
    pub track: Vec<ApproachSample>,
    pub events: Vec<ApproachEvent>,
    /// When (of `elapsed_s`) braking was planned to reach the hold point.
    #[serde(skip)]
    arrive_s: f64,
    #[serde(skip)]
    sample_s: f64,
}

impl Default for ProximityGuidance {
    fn default() -> Self {
        Self {
            target: None,
            port: 0,
            target_port: 0,
            hold_m: 200.0,
            braking_s: 900.0,
            hold_s: 240.0,
            approach_ms: 0.5,
            contact_ms: 0.1,
            slow_over_m: 120.0,
            phase: ApproachPhase::Braking,
            elapsed_s: 0.0,
            phase_s: 0.0,
            dv_ms: 0.0,
            track: Vec::new(),
            events: Vec::new(),
            arrive_s: f64::NAN,
            sample_s: 0.0,
        }
    }
}

impl ProximityGuidance {
    pub fn new(target: Entity, port: usize, target_port: usize) -> Self {
        Self {
            target: Some(target),
            port,
            target_port,
            ..Default::default()
        }
    }

    /// The first event named `what`.
    pub fn event(&self, what: &str) -> Option<&ApproachEvent> {
        self.events.iter().find(|e| e.what == what)
    }

    /// The closing speed wanted `range_m` from the port.
    pub fn closing_at(&self, range_m: f64) -> f64 {
        (range_m / self.slow_over_m * self.approach_ms).clamp(self.contact_ms, self.approach_ms)
    }

    fn note(&mut self, what: &str, s: ApproachSample) {
        engine_core::log::info!(
            "approach: {what} at {:.0} s, {:.1} m from the port, closing {:.3} m/s",
            s.t,
            s.range_m,
            s.closing_ms
        );
        self.events.push(ApproachEvent {
            what: what.into(),
            sample: s,
        });
    }
}

/// Keep a ship facing along its orbit: its body axis `along` on the flight direction (the
/// local horizontal), `up` away from the planet.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HoldLvlh {
    pub along: Vec3,
    pub up: Vec3,
}

impl Default for HoldLvlh {
    fn default() -> Self {
        Self {
            along: Vec3::Y,
            up: Vec3::Z,
        }
    }
}

/// The rotation (body to world) that puts body axes `along` and `up` on world directions
/// `fwd` and `zenith`.
pub fn lvlh_attitude(along: Vec3, up: Vec3, fwd: Vec3, zenith: Vec3) -> Quat {
    // Body frame from its two axes, world frame from the two directions; R = W * B⁻¹.
    let frame = |a: Vec3, u: Vec3| {
        let a = a.normalize();
        let u = (u - a * u.dot(a)).normalize();
        Quat::from_mat3(&engine_core::math::Mat3::from_cols(a, u, a.cross(u)))
    };
    (frame(fwd, zenith) * frame(along, up).inverse()).normalize()
}

/// The ship's inertial position against the planet and velocity, from its frame.
fn inertial(gravity: &Gravity, center: DVec3, p: DVec3, v: Vec3) -> (DVec3, DVec3) {
    (p - center, gravity.inertial_velocity(p, v))
}

/// Turns every [`HoldLvlh`] ship to face along its orbit.
pub fn hold_lvlh_system(
    gravity: Res<Gravity>,
    mut q: Query<(&HoldLvlh, &mut Rocket, &VehicleForces)>,
) {
    for (hold, mut rocket, forces) in &mut q {
        let f = forces.frame;
        let Some(body) = around(&gravity, f.com) else {
            continue;
        };
        let (r, v) = inertial(&gravity, body.center, f.com, f.linear);
        let l = hill::Lvlh::new(r, v);
        let q = lvlh_attitude(hold.along, hold.up, l.y.as_vec3(), l.x.as_vec3());
        rocket.steer = Steer::Point {
            direction: q * Vec3::Y,
            up: q * Vec3::Z,
        };
    }
}

/// Flies every [`ProximityGuidance`] ship.
#[allow(clippy::type_complexity)]
pub fn proximity_system(
    gravity: Res<Gravity>,
    mut q: Query<(
        &mut ProximityGuidance,
        &mut Rocket,
        &VehicleForces,
        &Transform,
    )>,
    targets: Query<(&Rocket, &Transform, &Velocity, &RigidBody), Without<ProximityGuidance>>,
) {
    for (mut g, mut rocket, forces, tf) in &mut q {
        let f = forces.frame;
        let dt = f.dt as f64;
        if dt <= 0.0 || matches!(g.phase, ApproachPhase::Docked | ApproachPhase::Aborted) {
            continue;
        }
        let Some((trocket, ttf, tvel, tbody)) = g.target.and_then(|e| targets.get(e).ok()) else {
            rocket.translate_axes = Vec3::ZERO;
            continue;
        };
        let (Some(tp), Some(cp)) = (
            ports(&trocket.design, &[g.target_port]).first().copied(),
            ports(&rocket.design, &[g.port]).first().copied(),
        ) else {
            continue;
        };
        let Some(body) = around(&gravity, f.com) else {
            continue;
        };
        g.elapsed_s += dt;
        g.phase_s += dt;
        let now = g.elapsed_s;
        let g = &mut *g;
        let rocket = &mut *rocket;

        // The target's orbit axes, from its centre of mass.
        let tcom = ttf.translation
            + (ttf.rotation * tbody.center_of_mass.unwrap_or(Vec3::ZERO)).as_dvec3();
        let (tr, tv) = inertial(&gravity, body.center, tcom, tvel.linear);
        let lv = hill::Lvlh::new(tr, tv);
        let n = lv.rate;
        // Ports in the world, and our port's place and motion in the target's axes.
        let (tface, taxis) = port_in_world(&tp, ttf);
        let (cface, _) = port_in_world(&cp, tf);
        let tface_v = gravity.inertial_velocity(tface, Vec3::ZERO)
            + tvel.linear.as_dvec3()
            + tvel.angular.as_dvec3().cross(tface - tcom);
        let cface_v = gravity.inertial_velocity(cface, Vec3::ZERO)
            + f.linear.as_dvec3()
            + f.angular.as_dvec3().cross(cface - f.com);
        let rel_p = lv.to_local(cface - tface);
        // Relative velocity in the turning axes (the target's own turn taken out).
        let rel_v = lv.to_local(cface_v - tface_v - (lv.z * n).cross(cface - tface));
        let axis = lv.to_local(taxis);
        let along = rel_p.dot(axis);
        let off = rel_p - axis * along;
        let range = rel_p.length();
        let closing = -rel_v.dot(rel_p / range.max(1e-6));

        // Point our port at theirs, our top away from the planet.
        let face = -taxis.as_vec3();
        let want = if (cp.axis - Vec3::Y).length() < 1e-3 {
            face
        } else {
            // A port off the nose: turn the ship so that port faces the target's.
            (Quat::from_rotation_arc(cp.axis, Vec3::Y) * face).normalize()
        };
        rocket.steer = Steer::Point {
            direction: want,
            up: lv.x.as_vec3(),
        };
        rocket.sas = false;

        // What the orbit does to a ship held still in the target's axes, to push against.
        let natural = DVec3::new(
            3.0 * n * n * rel_p.x + 2.0 * n * rel_v.y,
            -2.0 * n * rel_v.x,
            -n * n * rel_p.z,
        );
        let hold_point = axis * g.hold_m;
        let (v_want, tau) = match g.phase {
            ApproachPhase::Braking => {
                if g.arrive_s.is_nan() {
                    g.arrive_s = now + g.braking_s;
                    let s = sample(g, range, closing, rel_p, off.length());
                    g.note("braking", s);
                }
                let left = (g.arrive_s - now).max(120.0);
                let v =
                    hill::transfer(n, rel_p, hold_point, left).map_or(DVec3::ZERO, |(v0, _)| v0);
                if (rel_p - hold_point).length() < 15.0 || now > g.arrive_s + 300.0 {
                    g.phase = ApproachPhase::Hold;
                    g.phase_s = 0.0;
                    let s = sample(g, range, closing, rel_p, off.length());
                    g.note("holding", s);
                }
                (v, 30.0)
            }
            ApproachPhase::Hold => {
                let v = (hold_point - rel_p) * 0.01;
                if g.phase_s > g.hold_s && rel_v.length() < 0.05 {
                    g.phase = ApproachPhase::Final;
                    g.phase_s = 0.0;
                    let s = sample(g, range, closing, rel_p, off.length());
                    g.note("final approach", s);
                }
                (v.clamp_length_max(0.3), 20.0)
            }
            ApproachPhase::Final => {
                let speed = g.closing_at(along.max(0.0));
                // Sideways error out well before the end.
                let k = (0.03_f64).max(speed / along.max(1.0));
                let lateral = (-off * k).clamp_length_max(0.15);
                (
                    -axis * speed + lateral,
                    if along < 30.0 { 4.0 } else { 10.0 },
                )
            }
            _ => (DVec3::ZERO, 10.0),
        };
        let accel = (v_want - rel_v) / tau - natural;
        // Thrusters along the ship's own axes.
        let (push_max, _) = rocket.rcs_push();
        let mass = (rocket.telemetry.mass_kg as f64).max(1.0);
        let world = lv.to_fixed(accel * mass).as_vec3();
        let local = f.rotation.inverse() * world;
        let cmd = if push_max > 0.0 {
            (local / push_max).clamp(Vec3::splat(-1.0), Vec3::splat(1.0))
        } else {
            Vec3::ZERO
        };
        // A deadband, as real thrusters fire in pulses: no fuel spent holding millimetres.
        rocket.translate_axes = if (cmd.abs().max_element() as f64) * push_max as f64 / mass < 2e-4
        {
            Vec3::ZERO
        } else {
            cmd
        };
        g.dv_ms += rocket.telemetry.rcs_push_n as f64 / mass * dt;
        if rocket.propellant_kg(super::design::Propellant::Monoprop) <= 0.0 {
            g.phase = ApproachPhase::Aborted;
            let s = sample(g, range, closing, rel_p, off.length());
            g.note("out of propellant", s);
        }
        g.sample_s += dt;
        if g.sample_s >= 1.0 {
            g.sample_s = 0.0;
            let s = sample(g, range, closing, rel_p, off.length());
            g.track.push(s);
        }
    }
}

fn sample(g: &ProximityGuidance, range: f64, closing: f64, rel: DVec3, off: f64) -> ApproachSample {
    ApproachSample {
        t: g.elapsed_s,
        range_m: range,
        closing_ms: closing,
        lvlh: [rel.x, rel.y, rel.z],
        offset_m: off,
        dv_ms: g.dv_ms,
    }
}

/// A port of `rocket` that is free, the one facing most along `prefer` (body axes) first.
pub fn free_port(rocket: &Rocket, prefer: Vec3) -> Option<Port> {
    ports(&rocket.design, &rocket.parts)
        .into_iter()
        .filter(|p| p.free)
        .max_by(|a, b| a.axis.dot(prefer).total_cmp(&b.axis.dot(prefer)))
}

/// Hill's (Clohessy-Wiltshire) relative motion, as the guidance needs it: a module may not
/// depend on another's crate, so this is the space module's `relative` again in brief.
pub mod hill {
    use engine_core::math::DVec3;

    /// A target's orbit axes: x up, y along the flight, z across (the orbit's normal), turning
    /// at `rate`.
    #[derive(Debug, Clone, Copy)]
    pub struct Lvlh {
        pub x: DVec3,
        pub y: DVec3,
        pub z: DVec3,
        pub rate: f64,
    }

    impl Lvlh {
        pub fn new(pos: DVec3, vel: DVec3) -> Self {
            let h = pos.cross(vel);
            let x = pos.normalize();
            let z = h.normalize();
            Self {
                x,
                y: z.cross(x),
                z,
                rate: h.length() / pos.length_squared(),
            }
        }
        pub fn to_local(&self, v: DVec3) -> DVec3 {
            DVec3::new(v.dot(self.x), v.dot(self.y), v.dot(self.z))
        }
        pub fn to_fixed(&self, v: DVec3) -> DVec3 {
            self.x * v.x + self.y * v.y + self.z * v.z
        }
    }

    /// The relative velocity that coasts from `from` to `to` in `t` s (target turning at `n`).
    pub fn transfer(n: f64, from: DVec3, to: DVec3, t: f64) -> Option<(DVec3, DVec3)> {
        let (s, c) = (n * t).sin_cos();
        let nt = n * t;
        let (a, b) = (s / n, 2.0 * (1.0 - c) / n);
        let (cc, d) = (-2.0 * (1.0 - c) / n, (4.0 * s - 3.0 * nt) / n);
        let det = a * d - b * cc;
        if det.abs() < 1e-9 / (n * n) || s.abs() < 1e-9 {
            return None;
        }
        let ex = to.x - (4.0 - 3.0 * c) * from.x;
        let ey = to.y - (6.0 * (s - nt) * from.x + from.y);
        let v0 = DVec3::new(
            (d * ex - b * ey) / det,
            (-cc * ex + a * ey) / det,
            (to.z - c * from.z) * n / s,
        );
        let v1 = DVec3::new(
            3.0 * n * s * from.x + c * v0.x + 2.0 * s * v0.y,
            -6.0 * n * (1.0 - c) * from.x - 2.0 * s * v0.x + (4.0 * c - 3.0) * v0.y,
            -n * s * from.z + c * v0.z,
        );
        Some((v0, v1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lvlh_attitude_puts_the_axes_where_asked() {
        let along = Vec3::NEG_Z;
        let up = Vec3::Y;
        let fwd = Vec3::new(0.0, 0.0, 1.0);
        let zen = Vec3::new(1.0, 0.0, 0.0);
        let q = lvlh_attitude(along, up, fwd, zen);
        assert!((q * along - fwd).length() < 1e-5, "{}", q * along);
        assert!((q * up - zen).length() < 1e-5, "{}", q * up);
    }

    #[test]
    fn a_hill_transfer_coasts_to_its_point() {
        // Coast it with Hill's equations stepped finely and see it arrive.
        let n = 0.001_13;
        let from = DVec3::new(-300.0, -2_000.0, 40.0);
        let to = DVec3::new(0.0, -200.0, 0.0);
        let (mut v, _) = hill::transfer(n, from, to, 900.0).unwrap();
        let mut p = from;
        let dt = 0.01;
        for _ in 0..90_000 {
            let a = DVec3::new(
                3.0 * n * n * p.x + 2.0 * n * v.y,
                -2.0 * n * v.x,
                -n * n * p.z,
            );
            v += a * dt;
            p += v * dt;
        }
        assert!((p - to).length() < 0.5, "arrived at {p}");
    }

    #[test]
    fn the_approach_slows_with_the_distance_left() {
        let g = ProximityGuidance::default();
        assert!((g.closing_at(400.0) - 0.5).abs() < 1e-9);
        assert!((g.closing_at(60.0) - 0.25).abs() < 1e-9);
        assert!((g.closing_at(5.0) - 0.1).abs() < 1e-9);
    }
}
