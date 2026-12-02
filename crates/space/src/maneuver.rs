//! Planning orbits: the burns between them and the windows to fly them in.
//!
//! - [`hohmann`] and [`bi_elliptic`]: the classic transfers between circular orbits, and
//!   [`plane_change`] for turning one.
//! - [`lambert`]: the path that goes from one point to another in a given time (Lambert's
//!   problem, in universal variables after Curtis, *Orbital Mechanics for Engineering
//!   Students*, algorithm 5.2). Every transfer between moving targets is built on it.
//! - [`Node`]: a planned burn on a [`Conic`] in the craft's own prograde / normal / radial
//!   axes, the way a pilot lays one out on the map.
//! - [`porkchop`]: departure date against flight time for a trip between two bodies orbiting
//!   the same parent, with the excess speeds at each end, and [`best_window`] in it.
//! - [`closest_approach`]: when two craft (or a craft and a moon) on conics around the same
//!   body come nearest, and how near.
//!
//! Positions and velocities are relative to the central body, in fixed (non-turning) axes,
//! meters and seconds. The paths a ship will fly across several spheres of influence come from
//! [`crate::rails::predict`].

use engine_core::math::DVec3;
use std::f64::consts::{PI, TAU};

use crate::conic::{Conic, stumpff_c, stumpff_s};
use crate::orbit::Orbit;

/// The two burns of a Hohmann transfer between circular, coplanar orbits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transfer {
    /// Speed added (or taken off, if the target is lower) at the start, m/s.
    pub dv1: f64,
    /// At the end, m/s.
    pub dv2: f64,
    /// Coast between them, s.
    pub time_s: f64,
}

impl Transfer {
    pub fn total(&self) -> f64 {
        self.dv1.abs() + self.dv2.abs()
    }
}

/// Hohmann transfer from a circular orbit of radius `r1` to one of `r2` around `mu`.
pub fn hohmann(mu: f64, r1: f64, r2: f64) -> Transfer {
    let a = 0.5 * (r1 + r2);
    let dv1 = (mu / r1).sqrt() * ((2.0 * r2 / (r1 + r2)).sqrt() - 1.0);
    let dv2 = (mu / r2).sqrt() * (1.0 - (2.0 * r1 / (r1 + r2)).sqrt());
    Transfer {
        dv1,
        dv2,
        time_s: PI * (a * a * a / mu).sqrt(),
    }
}

/// Bi-elliptic transfer from `r1` to `r2` by way of a far point `rb`: three burns, cheaper than
/// Hohmann when r2 / r1 is over about 11.9. Returns the three burns' sizes and the coast time.
pub fn bi_elliptic(mu: f64, r1: f64, r2: f64, rb: f64) -> ([f64; 3], f64) {
    let vis = |r: f64, a: f64| (mu * (2.0 / r - 1.0 / a)).sqrt();
    let (a1, a2) = (0.5 * (r1 + rb), 0.5 * (r2 + rb));
    let dv = [
        vis(r1, a1) - (mu / r1).sqrt(),
        vis(rb, a2) - vis(rb, a1),
        vis(r2, a2) - (mu / r2).sqrt(),
    ];
    let t = PI * ((a1 * a1 * a1 / mu).sqrt() + (a2 * a2 * a2 / mu).sqrt());
    (dv.map(f64::abs), t)
}

/// The burn that turns an orbit's plane by `angle_rad` at speed `v` (without changing speed).
pub fn plane_change(v: f64, angle_rad: f64) -> f64 {
    2.0 * v * (0.5 * angle_rad).sin()
}

/// Angle (radians) the target must lead the craft by at departure for a Hohmann transfer
/// between circular coplanar orbits `r1` → `r2`, both going the same way around.
pub fn hohmann_phase(mu: f64, r1: f64, r2: f64) -> f64 {
    let t = hohmann(mu, r1, r2).time_s;
    let n2 = (mu / (r2 * r2 * r2)).sqrt();
    (PI - n2 * t).rem_euclid(TAU)
}

/// How often the same alignment of two circular orbits comes round, s.
pub fn synodic_period(mu: f64, r1: f64, r2: f64) -> f64 {
    let n = |r: f64| (mu / (r * r * r)).sqrt();
    TAU / (n(r1) - n(r2)).abs()
}

/// Lambert's problem: the velocities at `r1` and at `r2` of the free-fall path around `mu`
/// that goes from one to the other in `tof` seconds, the short way round (under one turn).
/// `normal` says which way round is forward: the path goes the way that keeps
/// `r1 × r2` on `normal`'s side (pass the departure orbit's angular momentum for a prograde
/// transfer). `None` if no such path exists (tof ≤ 0), or the points are in line through the
/// center (within 0.0006°, the plane of the path is unknown: tilt one of them a hair).
pub fn lambert(mu: f64, r1: DVec3, r2: DVec3, tof: f64, normal: DVec3) -> Option<(DVec3, DVec3)> {
    let (m1, m2) = (r1.length(), r2.length());
    if tof <= 0.0 || m1 <= 0.0 || m2 <= 0.0 {
        return None;
    }
    let cross = r1.cross(r2);
    let cos = (r1.dot(r2) / (m1 * m2)).clamp(-1.0, 1.0);
    let mut dtheta = cos.acos();
    if cross.dot(normal) < 0.0 {
        dtheta = TAU - dtheta;
    }
    // Within a few thousandths of a degree of straight across, the plane of the path is lost
    // in rounding (it is undefined at exactly 180°).
    if dtheta.sin().abs() < 1e-5 {
        return None;
    }
    let a = dtheta.sin() * (m1 * m2 / (1.0 - cos)).sqrt();
    if !a.is_finite() || a.abs() < 1e-12 {
        return None;
    }
    let y = |z: f64| m1 + m2 + a * (z * stumpff_s(z) - 1.0) / stumpff_c(z).sqrt();
    let sqmu = mu.sqrt();
    // Time of flight for a given z, minus the wanted one. It grows with z; where y < 0 no path
    // exists, and those z count as too short.
    let f = |z: f64| {
        let yz = y(z);
        if yz < 0.0 {
            return -f64::INFINITY;
        }
        let (c, s) = (stumpff_c(z), stumpff_s(z));
        ((yz / c).powf(1.5) * s + a * yz.sqrt()) / sqmu - tof
    };
    // Bracket the root: z below 4π² (one full turn; any closer and C(z) rounds to zero), and
    // as low as it takes.
    let mut hi = 4.0 * PI * PI * (1.0 - 1e-6);
    let mut lo = -4.0 * PI * PI;
    let mut tries = 0;
    while f(lo) > 0.0 {
        lo *= 2.0;
        tries += 1;
        if tries > 60 {
            return None;
        }
    }
    if f(hi) < 0.0 {
        return None;
    }
    // Bisection with secant steps (regula falsi, Illinois variant) for speed.
    let (mut flo, mut fhi) = (f(lo), f(hi));
    let mut z = 0.5 * (lo + hi);
    let mut side = 0;
    for _ in 0..200 {
        z = if flo.is_finite() && fhi.is_finite() {
            (lo * fhi - hi * flo) / (fhi - flo)
        } else {
            0.5 * (lo + hi)
        };
        if !(z > lo && z < hi) {
            z = 0.5 * (lo + hi);
        }
        let fz = f(z);
        if fz.abs() < 1e-9 * tof || hi - lo < 1e-14 {
            break;
        }
        if fz > 0.0 {
            hi = z;
            fhi = fz;
            if side == 1 && flo.is_finite() {
                flo *= 0.5;
            }
            side = 1;
        } else {
            lo = z;
            flo = fz;
            if side == -1 && fhi.is_finite() {
                fhi *= 0.5;
            }
            side = -1;
        }
    }
    let yz = y(z);
    if yz <= 0.0 {
        return None;
    }
    let f_l = 1.0 - yz / m1;
    let g = a * (yz / mu).sqrt();
    let gdot = 1.0 - yz / m2;
    let v1 = (r2 - r1 * f_l) / g;
    let v2 = (r2 * gdot - r1) / g;
    (v1.is_finite() && v2.is_finite()).then_some((v1, v2))
}

/// A planned burn at time `t` (space clock seconds), as speed changes along the craft's own
/// axes at that moment: prograde (along its velocity), normal (along its angular momentum,
/// "north" of the orbit) and radial (out from the body, square to the other two).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Node {
    pub t: f64,
    pub prograde: f64,
    pub normal: f64,
    pub radial: f64,
}

impl Node {
    /// The craft's prograde, normal and radial directions at a state.
    pub fn axes(position: DVec3, velocity: DVec3) -> (DVec3, DVec3, DVec3) {
        let pro = velocity.normalize_or_zero();
        let mut nor = position.cross(velocity).normalize_or_zero();
        if nor == DVec3::ZERO {
            nor = pro.any_orthonormal_vector();
        }
        let rad = pro.cross(nor);
        (pro, nor, rad)
    }

    /// The burn as a velocity change in the conic's axes.
    pub fn delta_v(&self, conic: &Conic) -> DVec3 {
        let (r, v) = conic.state_at(self.t);
        let (p, n, q) = Self::axes(r, v);
        p * self.prograde + n * self.normal + q * self.radial
    }

    /// The burn's size, m/s.
    pub fn size(&self) -> f64 {
        DVec3::new(self.prograde, self.normal, self.radial).length()
    }

    /// The node for a velocity change `dv` (conic axes) at time `t` on `conic`.
    pub fn from_delta_v(conic: &Conic, t: f64, dv: DVec3) -> Self {
        let (r, v) = conic.state_at(t);
        let (p, n, q) = Self::axes(r, v);
        Self {
            t,
            prograde: dv.dot(p),
            normal: dv.dot(n),
            radial: dv.dot(q),
        }
    }

    /// The conic after an instant burn.
    pub fn apply(&self, conic: &Conic) -> Conic {
        let (r, v) = conic.state_at(self.t);
        Conic::new(r, v + self.delta_v(conic), conic.mu, self.t)
    }

    /// How long an engine of `thrust_n` with exhaust speed `ve` (Isp · g0) takes to give this
    /// burn to a craft of `mass_kg` (the rocket equation), s. Start the burn half of it (by
    /// impulse, not time) before the node.
    pub fn burn_time(&self, mass_kg: f64, thrust_n: f64, ve: f64) -> f64 {
        let mdot = thrust_n / ve;
        mass_kg * (1.0 - (-self.size() / ve).exp()) / mdot
    }
}

/// One cell of a [`porkchop`] plot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    /// Departure, space clock seconds.
    pub depart: f64,
    /// Time of flight, s.
    pub tof: f64,
    /// Excess speed leaving the departure body (its √C3), m/s.
    pub v_inf_depart: f64,
    /// Excess speed arriving at the target, m/s.
    pub v_inf_arrive: f64,
    /// Velocities on the transfer at each end (parent axes).
    pub v1: DVec3,
    pub v2: DVec3,
}

impl Window {
    pub fn total(&self) -> f64 {
        self.v_inf_depart + self.v_inf_arrive
    }
}

/// Departure dates against flight times for a trip from body `from` to body `to`, both on
/// [`Orbit`]s around a parent of gravitational parameter `mu` (their own masses ignored):
/// rows are departures, columns flight times. Cells with no path are `None`.
pub fn porkchop(
    mu: f64,
    from: &Orbit,
    to: &Orbit,
    departures: &[f64],
    flight_times: &[f64],
) -> Vec<Vec<Option<Window>>> {
    departures
        .iter()
        .map(|&t0| {
            let (r1, vp1) = from.state_at(mu, t0);
            let normal = r1.cross(vp1);
            flight_times
                .iter()
                .map(|&tof| {
                    let (r2, vp2) = to.state_at(mu, t0 + tof);
                    let (v1, v2) = lambert(mu, r1, r2, tof, normal)?;
                    Some(Window {
                        depart: t0,
                        tof,
                        v_inf_depart: (v1 - vp1).length(),
                        v_inf_arrive: (v2 - vp2).length(),
                        v1,
                        v2,
                    })
                })
                .collect()
        })
        .collect()
}

/// The cheapest cell of a [`porkchop`] by total excess speed, polished by a few rounds of
/// local search around it.
pub fn best_window(
    mu: f64,
    from: &Orbit,
    to: &Orbit,
    departures: &[f64],
    flight_times: &[f64],
) -> Option<Window> {
    let grid = porkchop(mu, from, to, departures, flight_times);
    let mut best = grid
        .iter()
        .flatten()
        .flatten()
        .min_by(|a, b| a.total().total_cmp(&b.total()))
        .copied()?;
    let step = |v: &[f64]| {
        if v.len() > 1 {
            (v[v.len() - 1] - v[0]) / (v.len() - 1) as f64
        } else {
            0.0
        }
    };
    let (mut dt, mut dtof) = (step(departures), step(flight_times));
    for _ in 0..40 {
        let mut moved = false;
        for (a, b) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let t0 = best.depart + a * dt;
            let tof = best.tof + b * dtof;
            if tof <= 0.0 {
                continue;
            }
            if let Some(Some(w)) = porkchop(mu, from, to, &[t0], &[tof]).first().map(|r| r[0])
                && w.total() < best.total()
            {
                best = w;
                moved = true;
            }
        }
        if !moved {
            dt *= 0.5;
            dtof *= 0.5;
        }
    }
    Some(best)
}

/// The closest two conics around the same body come between `t0` and `t1`: the time and the
/// distance.
pub fn closest_approach(a: &Conic, b: &Conic, t0: f64, t1: f64) -> (f64, f64) {
    let dist = |t: f64| (a.state_at(t).0 - b.state_at(t).0).length();
    let span = (t1 - t0).max(0.0);
    let mut h = span;
    for c in [a, b] {
        if let Some(p) = c.period() {
            h = h.min(p / 64.0);
        }
    }
    let n = ((span / h.max(1e-6)).ceil() as usize).clamp(1, 1 << 16);
    let step = span / n as f64;
    let (mut best_t, mut best_d) = (t0, dist(t0));
    for i in 1..=n {
        let t = t0 + step * i as f64;
        let d = dist(t);
        if d < best_d {
            best_t = t;
            best_d = d;
        }
    }
    // Golden-section search around the best sample.
    let (mut lo, mut hi) = ((best_t - step).max(t0), (best_t + step).min(t1));
    let g = 0.5 * (5f64.sqrt() - 1.0);
    let mut x1 = hi - g * (hi - lo);
    let mut x2 = lo + g * (hi - lo);
    let (mut f1, mut f2) = (dist(x1), dist(x2));
    for _ in 0..100 {
        if hi - lo < 1e-4 {
            break;
        }
        if f1 < f2 {
            hi = x2;
            x2 = x1;
            f2 = f1;
            x1 = hi - g * (hi - lo);
            f1 = dist(x1);
        } else {
            lo = x1;
            x1 = x2;
            f1 = f2;
            x2 = lo + g * (hi - lo);
            f2 = dist(x2);
        }
    }
    let t = 0.5 * (lo + hi);
    let d = dist(t);
    if d < best_d { (t, d) } else { (best_t, best_d) }
}

/// The conic's state as classical [`Orbit`] elements (degrees, mean anomaly at space clock
/// zero), for display. Axes follow [`crate::orbit`] (+Y north). `None` unless it is an ellipse.
pub fn elements(conic: &Conic) -> Option<Orbit> {
    Orbit::from_state(conic.position, conic.velocity, conic.mu, conic.epoch)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MU_EARTH: f64 = 3.986_004_418e14;
    const MU_SUN: f64 = 1.327_124_400_18e20;
    const R_EARTH: f64 = 6_378_137.0;

    #[test]
    fn hohmann_leo_to_geo_matches_the_textbook() {
        // Curtis example 6.1-style: 300 km circular to geostationary.
        let t = hohmann(MU_EARTH, R_EARTH + 300e3, 42_164e3);
        assert!((t.dv1 - 2_425.7).abs() < 2.0, "dv1 {}", t.dv1);
        assert!((t.dv2 - 1_467.2).abs() < 2.0, "dv2 {}", t.dv2);
        assert!((t.total() - 3_893.0).abs() < 3.0, "total {}", t.total());
        assert!(
            (t.time_s / 3600.0 - 5.29).abs() < 0.02,
            "{} h",
            t.time_s / 3600.0
        );
    }

    #[test]
    fn bi_elliptic_beats_hohmann_only_for_far_targets() {
        let r1 = R_EARTH + 300e3;
        for (ratio, cheaper) in [(5.0, false), (20.0, true)] {
            let r2 = r1 * ratio;
            let (dv, _) = bi_elliptic(MU_EARTH, r1, r2, r2 * 4.0);
            let bi: f64 = dv.iter().sum();
            assert_eq!(
                bi < hohmann(MU_EARTH, r1, r2).total(),
                cheaper,
                "ratio {ratio}"
            );
        }
    }

    #[test]
    fn lambert_solves_curtis_example_5_2() {
        let km = 1e3;
        let r1 = DVec3::new(5_000.0, 10_000.0, 2_100.0) * km;
        let r2 = DVec3::new(-14_600.0, 2_500.0, 7_000.0) * km;
        let (v1, v2) = lambert(MU_EARTH, r1, r2, 3_600.0, DVec3::Z).expect("path");
        let want1 = DVec3::new(-5.9925, 1.9254, 3.2456) * km;
        let want2 = DVec3::new(-3.3125, -4.1966, -0.38529) * km;
        assert!((v1 - want1).length() < 1.0, "v1 {v1}");
        assert!((v2 - want2).length() < 1.0, "v2 {v2}");
        // And the path really gets there: fly v1 on a conic for an hour.
        let c = Conic::new(r1, v1, MU_EARTH, 0.0);
        let (r, v) = c.state_at(3_600.0);
        assert!(
            (r - r2).length() < 10.0,
            "missed by {} m",
            (r - r2).length()
        );
        assert!((v - v2).length() < 0.01);
    }

    #[test]
    fn lambert_round_trips_ellipses_and_hyperbolas() {
        let r = R_EARTH + 500e3;
        for (speed, tof) in [(7_600.0, 1_200.0), (9_000.0, 2_500.0), (12_000.0, 3_000.0)] {
            let c = Conic::new(
                DVec3::new(r, 0.0, 0.0),
                DVec3::new(0.0, 900.0, -speed),
                MU_EARTH,
                0.0,
            );
            let (r2, v2) = c.state_at(tof);
            let h = c.position.cross(c.velocity);
            let (v1, w2) = lambert(MU_EARTH, c.position, r2, tof, h).expect("path");
            assert!(
                (v1 - c.velocity).length() < 0.05,
                "{speed}: {v1} vs {}",
                c.velocity
            );
            assert!((w2 - v2).length() < 0.05);
        }
    }

    #[test]
    fn nodes_raise_the_far_side_of_the_orbit() {
        let r = R_EARTH + 300e3;
        let c = Conic::new(
            DVec3::new(r, 0.0, 0.0),
            DVec3::new(0.0, 0.0, -(MU_EARTH / r).sqrt()),
            MU_EARTH,
            0.0,
        );
        let t = hohmann(MU_EARTH, r, 42_164e3);
        let node = Node {
            t: 1_000.0,
            prograde: t.dv1,
            ..Default::default()
        };
        let after = node.apply(&c);
        assert!((after.periapsis() - r).abs() < 1.0);
        assert!(
            (after.apoapsis() - 42_164e3).abs() < 100.0,
            "{}",
            after.apoapsis()
        );
        // Normal burns tilt the plane without changing its size.
        let (v, turn) = ((MU_EARTH / r).sqrt(), 10f64.to_radians());
        let tilt = Node {
            t: 0.0,
            normal: v * turn.sin(),
            prograde: -v * (1.0 - turn.cos()),
            ..Default::default()
        };
        assert!((tilt.size() - plane_change(v, turn)).abs() < 1e-9);
        let tilted = tilt.apply(&c);
        let h0 = c.position.cross(c.velocity).normalize();
        let h1 = tilted.position.cross(tilted.velocity).normalize();
        assert!((h0.angle_between(h1).to_degrees() - 10.0).abs() < 1e-6);
        assert!((tilted.apoapsis() - r).abs() < 1.0 && (tilted.periapsis() - r).abs() < 1.0);
        // A node set from a velocity change gives the same change back.
        let dv = DVec3::new(10.0, -20.0, 5.0);
        let n = Node::from_delta_v(&c, 500.0, dv);
        assert!((n.delta_v(&c) - dv).length() < 1e-9);
    }

    #[test]
    fn porkchop_finds_hohmann_between_circular_planets() {
        // Earth and Mars on circles in one plane: the best window is the Hohmann transfer.
        let (a1, a2) = (crate::AU, 1.523_679 * crate::AU);
        let earth = Orbit {
            semi_major_axis_m: a1,
            ..Default::default()
        };
        let lead = hohmann_phase(MU_SUN, a1, a2).to_degrees();
        let mars = Orbit {
            semi_major_axis_m: a2,
            mean_anomaly_deg: lead,
            ..Default::default()
        };
        let days = |d: f64| d * crate::DAY;
        let deps: Vec<f64> = (-30..=30).map(|d| days(d as f64 * 2.0)).collect();
        let tofs: Vec<f64> = (0..=40).map(|d| days(180.0 + d as f64 * 4.0)).collect();
        let w = best_window(MU_SUN, &earth, &mars, &deps, &tofs).expect("window");
        let h = hohmann(MU_SUN, a1, a2);
        println!(
            "best: depart {:.1} d, {:.1} d, {:.0} + {:.0} m/s (Hohmann {:.1} d, {:.0} + {:.0})",
            w.depart / crate::DAY,
            w.tof / crate::DAY,
            w.v_inf_depart,
            w.v_inf_arrive,
            h.time_s / crate::DAY,
            h.dv1,
            h.dv2
        );
        // Lambert is singular exactly at 180°, so the optimum sits a hair off it.
        assert!(
            w.depart.abs() < days(3.0),
            "departs {} d",
            w.depart / crate::DAY
        );
        assert!(
            (w.tof - h.time_s).abs() < days(4.0),
            "{} d",
            w.tof / crate::DAY
        );
        assert!((w.v_inf_depart - h.dv1).abs() < 30.0, "{}", w.v_inf_depart);
        assert!((w.v_inf_arrive - h.dv2).abs() < 30.0, "{}", w.v_inf_arrive);
        assert!((synodic_period(MU_SUN, a1, a2) / crate::DAY - 780.0).abs() < 3.0);
    }

    #[test]
    fn closest_approach_finds_a_rendezvous() {
        let r = R_EARTH + 400e3;
        let v = (MU_EARTH / r).sqrt();
        let target = Conic::new(
            DVec3::new(r, 0.0, 0.0),
            DVec3::new(0.0, 0.0, -v),
            MU_EARTH,
            0.0,
        );
        // A chaser 2 km behind on a slightly lower orbit... found by Lambert to meet the
        // target in 40 minutes.
        let (tr, _) = target.state_at(-30.0);
        let start = tr * 0.999;
        let meet = 2_400.0;
        let (aim, _) = target.state_at(meet);
        let h = target.position.cross(target.velocity);
        let (v1, _) = lambert(MU_EARTH, start, aim, meet, h).unwrap();
        let chaser = Conic::new(start, v1, MU_EARTH, 0.0);
        let (t, d) = closest_approach(&chaser, &target, 0.0, 4_000.0);
        assert!((t - meet).abs() < 2.0, "meets at {t}");
        assert!(d < 1.0, "misses by {d} m");
    }

    #[test]
    fn predicted_path_reaches_the_moon() {
        use crate::rails::{LegEnd, predict};
        let bodies = crate::system::solar_system();
        let earth = bodies.iter().position(|b| b.name == "Earth").unwrap();
        let moon = bodies.iter().position(|b| b.name == "Moon").unwrap();
        let (mu_e, mu_m) = (bodies[earth].mu, bodies[moon].mu);
        // Aim at where the Moon will be in three days, from low orbit on the far side.
        let tof = 3.0 * crate::DAY;
        let (moon_then, _) = bodies[moon].orbit.state_at(mu_e + mu_m, tof);
        let north = DVec3::Y;
        let side = moon_then.cross(north).normalize();
        let dir = (-moon_then.normalize() * 0.985 + side * 0.17).normalize();
        let start = dir * (R_EARTH + 300e3);
        let (moon_now, _) = bodies[moon].orbit.state_at(mu_e + mu_m, 0.0);
        let h = start.cross(moon_then);
        let _ = moon_now;
        let (v1, _) = lambert(mu_e, start, moon_then, tof, h).expect("TLI");
        let leo = (mu_e / start.length()).sqrt();
        println!(
            "TLI {:.0} m/s from {:.0} m/s circular",
            v1.length() - leo,
            leo
        );
        assert!(
            (v1.length() - leo - 3_100.0).abs() < 150.0,
            "TLI speed {}",
            v1.length()
        );
        let legs = predict(
            &bodies,
            earth,
            Conic::new(start, v1, mu_e, 0.0),
            6.0 * crate::DAY,
            6,
        );
        for l in &legs {
            println!(
                "{:?} around {} from {:.2} d to {:.2} d",
                l.ends,
                bodies[l.body].name,
                l.start / crate::DAY,
                l.end / crate::DAY
            );
        }
        assert_eq!(legs[0].body, earth);
        assert_eq!(legs[0].ends, LegEnd::Enter(moon));
        assert!(legs[0].end < tof && legs[0].end > tof - 0.8 * crate::DAY);
        assert_eq!(legs[1].body, moon);
        // Aimed at its center: down on the Moon.
        assert_eq!(legs[1].ends, LegEnd::Floor);
        assert!((legs[1].end - tof).abs() < 0.2 * crate::DAY);
    }
}
