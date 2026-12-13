//! Close to another craft: where a chaser is and how it drifts, seen from the target.
//!
//! - [`Lvlh`]: the target's local axes (local vertical, local horizontal): `x` up along the
//!   radius (R-bar), `y` along the flight (V-bar, roughly), `z` along the orbit's normal
//!   (H-bar). It turns once an orbit, so it takes the target's turning rate out of the
//!   relative velocity.
//! - [`cw_state`]: Hill's (Clohessy-Wiltshire) equations, the linear drift of a chaser near a
//!   target on a circular orbit, solved in closed form. Good to a few metres over an orbit for
//!   chasers within a few kilometres; farther out (or on eccentric orbits) the planner flies
//!   [`crate::maneuver::lambert`] instead and uses these only for the last kilometres.
//! - [`cw_transfer`]: the velocity that takes a chaser from one point to another in a given
//!   time (the two-impulse rendezvous of proximity operations).
//! - [`cw_safe_ellipse`]: the drift that keeps a chaser circling the target with no burn and
//!   no along-track creep (a passive safety ellipse, or the "football" of a fly-around).
//!
//! References: W. H. Clohessy and R. S. Wiltshire, "Terminal Guidance System for Satellite
//! Rendezvous", J. Aerospace Sci. 27 (1960); H. D. Curtis, *Orbital Mechanics for Engineering
//! Students*, chapter 7 (relative motion and rendezvous); D. A. Vallado, *Fundamentals of
//! Astrodynamics and Applications*, section 6.8.

use engine_core::math::DVec3;

/// The target's local orbital axes at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lvlh {
    /// Up: away from the body's centre through the target.
    pub x: DVec3,
    /// Along the flight: `z × x`.
    pub y: DVec3,
    /// The orbit's normal (angular momentum).
    pub z: DVec3,
    /// How fast the axes turn, rad/s (|h| / r²).
    pub rate: f64,
    pub target_pos: DVec3,
    pub target_vel: DVec3,
}

impl Lvlh {
    /// The axes of a target at `pos`, `vel` (relative to the central body, fixed axes).
    pub fn new(pos: DVec3, vel: DVec3) -> Self {
        let h = pos.cross(vel);
        let x = pos.normalize();
        let z = h.normalize();
        Self {
            x,
            y: z.cross(x),
            z,
            rate: h.length() / pos.length_squared(),
            target_pos: pos,
            target_vel: vel,
        }
    }

    /// A vector in fixed axes, expressed in these.
    pub fn to_local(&self, v: DVec3) -> DVec3 {
        DVec3::new(v.dot(self.x), v.dot(self.y), v.dot(self.z))
    }

    /// A vector in these axes, back in fixed axes.
    pub fn to_fixed(&self, v: DVec3) -> DVec3 {
        self.x * v.x + self.y * v.y + self.z * v.z
    }

    /// A chaser's position and velocity relative to the target, in these turning axes.
    pub fn relative(&self, pos: DVec3, vel: DVec3) -> (DVec3, DVec3) {
        let dr = pos - self.target_pos;
        let omega = self.z * self.rate;
        let dv = vel - self.target_vel - omega.cross(dr);
        (self.to_local(dr), self.to_local(dv))
    }

    /// The other way round: a relative state in these axes, as the chaser's absolute
    /// position and velocity.
    pub fn absolute(&self, rel_pos: DVec3, rel_vel: DVec3) -> (DVec3, DVec3) {
        let dr = self.to_fixed(rel_pos);
        let omega = self.z * self.rate;
        (
            self.target_pos + dr,
            self.target_vel + self.to_fixed(rel_vel) + omega.cross(dr),
        )
    }
}

/// Hill's equations solved: a chaser's relative state `t` seconds on, from `pos`, `vel` in
/// [`Lvlh`] axes, for a target on a circular orbit turning at `n` rad/s.
pub fn cw_state(n: f64, pos: DVec3, vel: DVec3, t: f64) -> (DVec3, DVec3) {
    let (s, c) = (n * t).sin_cos();
    let nt = n * t;
    let p = DVec3::new(
        (4.0 - 3.0 * c) * pos.x + s / n * vel.x + 2.0 * (1.0 - c) / n * vel.y,
        6.0 * (s - nt) * pos.x + pos.y - 2.0 * (1.0 - c) / n * vel.x
            + (4.0 * s - 3.0 * nt) / n * vel.y,
        c * pos.z + s / n * vel.z,
    );
    let v = DVec3::new(
        3.0 * n * s * pos.x + c * vel.x + 2.0 * s * vel.y,
        -6.0 * n * (1.0 - c) * pos.x - 2.0 * s * vel.x + (4.0 * c - 3.0) * vel.y,
        -n * s * pos.z + c * vel.z,
    );
    (p, v)
}

/// The velocity a chaser at `from` needs now to be at `to` after `t` seconds (both in
/// [`Lvlh`] axes, target turning at `n`), and the velocity it arrives with. `None` when the
/// time is a whole number of orbits in the plane (or half of one out of it), where the
/// transfer is undefined.
pub fn cw_transfer(n: f64, from: DVec3, to: DVec3, t: f64) -> Option<(DVec3, DVec3)> {
    let (s, c) = (n * t).sin_cos();
    let nt = n * t;
    // In-plane: [x; y] = Φrr r0 + Φrv [vx; vy].
    let rr_x = (4.0 - 3.0 * c) * from.x;
    let rr_y = 6.0 * (s - nt) * from.x + from.y;
    let (a, b) = (s / n, 2.0 * (1.0 - c) / n);
    let (cc, d) = (-2.0 * (1.0 - c) / n, (4.0 * s - 3.0 * nt) / n);
    let det = a * d - b * cc;
    if det.abs() < 1e-9 / (n * n) || s.abs() < 1e-9 {
        return None;
    }
    let (ex, ey) = (to.x - rr_x, to.y - rr_y);
    let vx = (d * ex - b * ey) / det;
    let vy = (-cc * ex + a * ey) / det;
    let vz = (to.z - c * from.z) * n / s;
    let v0 = DVec3::new(vx, vy, vz);
    let (_, v1) = cw_state(n, from, v0, t);
    Some((v0, v1))
}

/// The relative velocity at `pos` (in [`Lvlh`] axes) that keeps a chaser circling the target
/// on a closed ellipse, twice as long along the flight as up and down, with no along-track
/// creep: `vy = -2 n x`. The radial speed `vx` sets where on the ellipse it starts; this picks
/// the one that centres the ellipse on the target (`vx = n y / 2`).
pub fn cw_safe_ellipse(n: f64, pos: DVec3) -> DVec3 {
    DVec3::new(0.5 * n * pos.y, -2.0 * n * pos.x, 0.0)
}

/// The speed a chaser below (or above) the target creeps along the flight relative to it, per
/// metre of height difference, on a circular orbit: `-1.5 n` (lower is faster).
pub fn cw_drift_per_m(n: f64) -> f64 {
    -1.5 * n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conic::Conic;

    const MU: f64 = 3.986_004_418e14;
    const R: f64 = 6_378_137.0 + 420e3;

    fn circular() -> (DVec3, DVec3, f64) {
        let v = (MU / R).sqrt();
        (
            DVec3::new(R, 0.0, 0.0),
            DVec3::new(0.0, 0.0, v),
            (MU / R.powi(3)).sqrt(),
        )
    }

    /// Fly the chaser exactly (two-body) and compare with Hill's equations.
    fn exact(rel0: (DVec3, DVec3), t: f64) -> (DVec3, DVec3) {
        let (tp, tv, _) = circular();
        let f0 = Lvlh::new(tp, tv);
        let (cp, cv) = f0.absolute(rel0.0, rel0.1);
        let target = Conic::new(tp, tv, MU, 0.0);
        let chaser = Conic::new(cp, cv, MU, 0.0);
        let (tp1, tv1) = target.state_at(t);
        let (cp1, cv1) = chaser.state_at(t);
        Lvlh::new(tp1, tv1).relative(cp1, cv1)
    }

    #[test]
    fn local_axes_round_trip() {
        let (tp, tv, n) = circular();
        let f = Lvlh::new(tp, tv);
        assert!((f.rate - n).abs() < 1e-12);
        let rel = (DVec3::new(120.0, -900.0, 30.0), DVec3::new(0.3, -0.1, 0.05));
        let (p, v) = f.absolute(rel.0, rel.1);
        let back = f.relative(p, v);
        assert!((back.0 - rel.0).length() < 1e-6 && (back.1 - rel.1).length() < 1e-9);
    }

    #[test]
    fn hills_equations_follow_the_exact_orbit_near_the_target() {
        let (_, _, n) = circular();
        let rel = (
            DVec3::new(-200.0, -1_500.0, 50.0),
            DVec3::new(0.2, 0.6, -0.05),
        );
        let period = std::f64::consts::TAU / n;
        for frac in [0.1, 0.25, 0.5, 1.0] {
            let t = period * frac;
            let (cw, _) = cw_state(n, rel.0, rel.1, t);
            let (ex, _) = exact(rel, t);
            // Linearised: the error grows with distance squared over the radius, and with
            // time; here the chaser drifts to 4 km off and Hill is 8 m out after an orbit.
            let tol = 2.0 + 10.0 * frac;
            assert!(
                (cw - ex).length() < tol,
                "after {frac} orbit: {cw} vs exact {ex}"
            );
        }
    }

    #[test]
    fn a_lower_chaser_creeps_ahead_at_one_and_a_half_n_per_metre() {
        let (_, _, n) = circular();
        // 1 km below on a circular orbit of its own: vy = -1.5 n x (x = -1000 m).
        let x = -1_000.0;
        let rel = (
            DVec3::new(x, 0.0, 0.0),
            DVec3::new(0.0, cw_drift_per_m(n) * x, 0.0),
        );
        let t = 3_000.0;
        let (p, v) = cw_state(n, rel.0, rel.1, t);
        assert!((p.x - x).abs() < 1e-6, "height kept: {}", p.x);
        assert!((v.y - 1.5 * n * 1_000.0).abs() < 1e-9);
        assert!((p.y - 1.5 * n * 1_000.0 * t).abs() < 1e-6);
        // And against the exact orbits (two circles 1 km apart).
        let (ex, _) = exact(rel, t);
        assert!(
            (ex.y - p.y).abs() / p.y.abs() < 0.01,
            "exact {} vs Hill {}",
            ex.y,
            p.y
        );
    }

    #[test]
    fn a_two_impulse_transfer_arrives_where_it_was_sent() {
        let (_, _, n) = circular();
        let from = DVec3::new(-400.0, -3_000.0, 120.0);
        let to = DVec3::new(0.0, -200.0, 0.0);
        let t = 1_800.0;
        let (v0, v1) = cw_transfer(n, from, to, t).expect("transfer");
        let (p, v) = cw_state(n, from, v0, t);
        assert!((p - to).length() < 1e-6, "arrived at {p}");
        assert!((v - v1).length() < 1e-9);
        // The exact orbit lands within a few metres of the linear aim.
        let (ex, _) = exact((from, v0), t);
        assert!((ex - to).length() < 10.0, "exact arrival {ex}");
        // A whole orbit in the plane has no answer.
        assert!(cw_transfer(n, from, to, std::f64::consts::TAU / n).is_none());
    }

    #[test]
    fn the_safety_ellipse_closes_without_creeping() {
        let (_, _, n) = circular();
        let p0 = DVec3::new(100.0, 0.0, 0.0);
        let v0 = cw_safe_ellipse(n, p0);
        let period = std::f64::consts::TAU / n;
        let (half, _) = cw_state(n, p0, v0, period / 2.0);
        let (whole, _) = cw_state(n, p0, v0, period);
        assert!((whole - p0).length() < 1e-6, "closed: {whole}");
        // Opposite side, the same height below; centred on the target along the flight.
        assert!(
            (half.x + 100.0).abs() < 1e-6 && half.y.abs() < 1e-6,
            "half {half}"
        );
        let quarter = cw_state(n, p0, v0, period / 4.0).0;
        // Twice as long along the flight as up and down.
        assert!((quarter.y.abs() - 200.0).abs() < 1e-6, "quarter {quarter}");
    }
}
