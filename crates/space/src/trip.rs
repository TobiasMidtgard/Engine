//! Planning a trip to a moon and back the way Apollo flew it, against the paths the rails
//! will really fly (every body pulling: [`crate::rails::predict`]):
//!
//! - [`launch_windows`]: when a launch from a pad toward a set azimuth puts the parking orbit's
//!   plane through where the moon will be on arrival (twice a day, at most).
//! - [`plan_moon_transfer`]: the translunar injection out of a parking orbit. A grid over the
//!   burn's place in the orbit and the flight time finds the cheapest two-body (Lambert)
//!   transfer to the moon; then the point it is aimed at is moved off the moon's center,
//!   across the arrival, until the predicted pass comes down to the height asked for, with
//!   the orbit going the way asked for (Apollo's ran retrograde, east to west).
//! - [`plan_correction`]: the smallest burn that puts a predicted path back on target
//!   (the midcourse corrections), by Newton's method on the predicted misses.
//! - [`plan_trans_earth`]: the burn out of the moon's orbit that brings the craft home with
//!   its lowest point at the height that makes the right entry angle.
//!
//! Positions and velocities are relative to a body, in inertial axes; times are space clock
//! seconds.

use engine_core::math::DVec3;
use engine_core::prelude::Entity;

use crate::conic::Conic;
use crate::maneuver::lambert;
use crate::rails::{Leg, LegEnd, predict};
use crate::{BodyState, CelestialBody, dir_from_lat_lon, propagate};

/// Every body's state at space clock time `t` (positions, velocities, turn, spheres of
/// influence), for planning ahead.
pub fn bodies_at(bodies: &[CelestialBody], t: f64) -> Vec<BodyState> {
    let list: Vec<(Entity, CelestialBody)> = bodies
        .iter()
        .map(|b| (Entity::PLACEHOLDER, b.clone()))
        .collect();
    propagate(&list, t)
}

/// Where `moon` is against `planet` (its parent) at `t`, and how it moves.
pub fn moon_state(bodies: &[CelestialBody], planet: usize, moon: usize, t: f64) -> (DVec3, DVec3) {
    bodies[moon]
        .orbit
        .state_at(bodies[planet].mu + bodies[moon].mu, t)
}

/// The plane a rocket launched at `t` from `lat_deg`, `lon_deg` on `planet` toward
/// `azimuth_deg` (clockwise from north) flies in: its normal, inertial axes.
pub fn launch_plane(
    bodies: &[CelestialBody],
    planet: usize,
    lat_deg: f64,
    lon_deg: f64,
    azimuth_deg: f64,
    t: f64,
) -> DVec3 {
    let turn = bodies_at(bodies, t)[planet].orientation;
    let up = turn * dir_from_lat_lon(lat_deg, lon_deg);
    let pole = turn * DVec3::Y;
    let north = (pole - up * pole.dot(up)).normalize();
    let east = north.cross(up);
    let az = azimuth_deg.to_radians();
    up.cross(north * az.cos() + east * az.sin()).normalize()
}

/// Launch times in `from .. from + days` when a rocket launched from the pad toward
/// `azimuth_deg` flies in a plane through where `moon` will be `lead_s` later (the time to
/// the arrival: parking orbit plus transfer).
#[allow(clippy::too_many_arguments)]
pub fn launch_windows(
    bodies: &[CelestialBody],
    planet: usize,
    moon: usize,
    lat_deg: f64,
    lon_deg: f64,
    azimuth_deg: f64,
    from: f64,
    lead_s: f64,
    days: f64,
) -> Vec<f64> {
    let side = |t: f64| {
        let n = launch_plane(bodies, planet, lat_deg, lon_deg, azimuth_deg, t);
        n.dot(moon_state(bodies, planet, moon, t + lead_s).0.normalize())
    };
    let step = 120.0;
    let n = (days * crate::DAY / step).ceil() as usize;
    let mut out = Vec::new();
    let (mut t0, mut f0) = (from, side(from));
    for i in 1..=n {
        let t1 = from + step * i as f64;
        let f1 = side(t1);
        if f0 == 0.0 || f0.signum() != f1.signum() {
            let (mut a, mut b, mut fa) = (t0, t1, f0);
            for _ in 0..40 {
                let m = 0.5 * (a + b);
                let fm = side(m);
                if fm.signum() == fa.signum() {
                    (a, fa) = (m, fm);
                } else {
                    b = m;
                }
            }
            out.push(0.5 * (a + b));
        }
        (t0, f0) = (t1, f1);
    }
    out
}

/// A burn planned as instant: when, around which body, the change in velocity (inertial
/// axes), and the path after it.
#[derive(Debug, Clone)]
pub struct Burn {
    pub at: f64,
    pub body: usize,
    pub dv: DVec3,
    pub legs: Vec<Leg>,
}

/// A translunar injection: the burn, the point its two-body path is aimed at (against the
/// planet) and when it gets there (steer a finite burn at it with [`lambert`]), and the pass
/// it makes: when, and how high over the moon's surface.
#[derive(Debug, Clone)]
pub struct MoonTransfer {
    pub burn: Burn,
    pub aim: DVec3,
    pub arrive: f64,
    pub perilune: Pass,
}

/// The closest pass of a body on a predicted path: when, how high over its surface, and
/// where (against the body).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pass {
    pub t: f64,
    pub height_m: f64,
    pub position: DVec3,
    /// The path came down into the body's air (or low space) instead.
    pub floor: bool,
}

/// Position and velocity on a leg at `t` (from the nearest point before it, on its conic).
pub fn leg_state_at(leg: &Leg, t: f64) -> (DVec3, DVec3) {
    let p = leg
        .points
        .iter()
        .rev()
        .find(|p| p.0 <= t)
        .or(leg.points.first())
        .copied()
        .unwrap_or((leg.start, leg.conic.position, leg.conic.velocity));
    Conic::new(p.1, p.2, leg.conic.mu, p.0).state_at(t)
}

/// The first pass of `body` on `legs`.
pub fn pass_of(bodies: &[CelestialBody], legs: &[Leg], body: usize) -> Option<Pass> {
    let leg = legs.iter().find(|l| l.body == body)?;
    let (t, _) = leg.lowest;
    let floor = leg.ends == LegEnd::Floor && (leg.end - t).abs() < 1e-6;
    let (r, v) = if floor {
        leg.end_state()
    } else {
        leg_state_at(leg, t)
    };
    // Coming down into the air: the lowest point of the path through it (vacuum).
    let lowest = if floor {
        Conic::new(r, v, leg.conic.mu, t).periapsis()
    } else {
        r.length()
    };
    Some(Pass {
        t,
        height_m: lowest - bodies[body].radius_m,
        position: r,
        floor: leg.ends == LegEnd::Floor,
    })
}

/// The cheapest translunar injection out of `parking` (a conic around `planet`) at or after
/// `from`, arriving over `moon` at `height_m`, its orbit there retrograde (against the moon's
/// own motion round the planet) or not. Flight times of 2.9 to 3.2 days (Apollo's 73 hours).
pub fn plan_moon_transfer(
    bodies: &[CelestialBody],
    planet: usize,
    moon: usize,
    parking: &Conic,
    from: f64,
    height_m: f64,
    retrograde: bool,
) -> Option<MoonTransfer> {
    plan_moon_transfer_in(
        bodies,
        planet,
        moon,
        parking,
        from,
        height_m,
        retrograde,
        (2.9 * crate::DAY, 3.2 * crate::DAY),
    )
}

/// As [`plan_moon_transfer`], with flight times from `tof.0` to `tof.1` seconds (Artemis I
/// took five days: a slower, cheaper way out than Apollo's).
#[allow(clippy::too_many_arguments)]
pub fn plan_moon_transfer_in(
    bodies: &[CelestialBody],
    planet: usize,
    moon: usize,
    parking: &Conic,
    from: f64,
    height_m: f64,
    retrograde: bool,
    tof: (f64, f64),
) -> Option<MoonTransfer> {
    let mu = bodies[planet].mu;
    let period = parking.period()?;
    let normal = parking.position.cross(parking.velocity);
    let cost = |t: f64, tof: f64| -> f64 {
        let (r1, v0) = parking.state_at(t);
        let (aim, _) = moon_state(bodies, planet, moon, t + tof);
        lambert(mu, r1, aim, tof, normal).map_or(f64::INFINITY, |(v1, _)| (v1 - v0).length())
    };
    // Grid, then a pattern search narrowing round the best.
    let (tof_lo, tof_hi) = tof;
    let mut best = (f64::INFINITY, from, tof_lo);
    for i in 0..240 {
        let t = from + 2.0 * period * i as f64 / 240.0;
        for j in 0..=12 {
            let tof = tof_lo + (tof_hi - tof_lo) * j as f64 / 12.0;
            let c = cost(t, tof);
            if c < best.0 {
                best = (c, t, tof);
            }
        }
    }
    let (mut dt, mut dtof) = (period / 240.0, (tof_hi - tof_lo) / 12.0);
    while dt > 0.5 {
        let mut moved = false;
        for (a, b) in [(dt, 0.0), (-dt, 0.0), (0.0, dtof), (0.0, -dtof)] {
            let (t, tof) = (best.1 + a, (best.2 + b).clamp(tof_lo, tof_hi));
            if t < from {
                continue;
            }
            let c = cost(t, tof);
            if c < best.0 {
                best = (c, t, tof);
                moved = true;
            }
        }
        if !moved {
            dt *= 0.5;
            dtof *= 0.5;
        }
    }
    let (_, at, tof) = best;
    let arrive = at + tof;
    let (r1, v0) = parking.state_at(at);
    let (moon_then, moon_v) = moon_state(bodies, planet, moon, arrive);
    let (_, v_arrive) = lambert(mu, r1, moon_then, tof, normal)?;
    // Aim off the moon's center across the arrival, on the side that makes the orbit go the
    // way asked for: the pass's turn is (offset × arrival speed against the moon).
    let rel = v_arrive - moon_v;
    let moon_normal = moon_then.cross(moon_v).normalize();
    let across = rel.cross(moon_normal).normalize() * if retrograde { -1.0 } else { 1.0 };
    let shoot = |offset: f64| {
        let aim = moon_then + across * offset;
        let (v1, _) = lambert(mu, r1, aim, tof, normal)?;
        let legs = predict(
            bodies,
            planet,
            Conic::new(r1, v1, mu, at),
            arrive + crate::DAY,
            3,
        );
        let pass = pass_of(bodies, &legs, moon);
        Some((aim, v1, legs, pass))
    };
    // The height of the pass against the offset: low (or into the ground) near the center,
    // missing the moon's sphere far off. Bracket, then regula falsi (Illinois).
    let height = |offset: f64| -> f64 {
        match shoot(offset) {
            Some((_, _, _, Some(p))) => p.height_m - height_m,
            _ => f64::INFINITY,
        }
    };
    let (mut a, mut b) = (0.0, 4_000e3);
    let (mut fa, mut fb) = (height(a), height(b));
    while fb < 0.0 && b < 60_000e3 {
        (a, fa) = (b, fb);
        b *= 1.5;
        fb = height(b);
    }
    if fa > 0.0 || fb < 0.0 {
        return None;
    }
    let mut side = 0;
    for _ in 0..60 {
        let m = if fb.is_finite() {
            (a * fb - b * fa) / (fb - fa)
        } else {
            0.5 * (a + b)
        };
        let fm = height(m);
        if fm.abs() < 1.0 || (b - a) < 0.01 {
            a = m;
            break;
        }
        if fm < 0.0 {
            (a, fa) = (m, fm);
            if side == -1 {
                fb *= 0.5;
            }
            side = -1;
        } else {
            (b, fb) = (m, fm);
            if side == 1 {
                fa *= 0.5;
            }
            side = 1;
        }
    }
    let (aim, v1, legs, pass) = shoot(a)?;
    Some(MoonTransfer {
        burn: Burn {
            at,
            body: planet,
            dv: v1 - v0,
            legs,
        },
        aim,
        arrive,
        perilune: pass?,
    })
}

/// A translunar injection out of `parking` (round `planet`) at or after `from` that passes
/// `moon` at `height_m` at about `arrive`, the pass turned `turn` radians round the way in
/// from the retrograde one in the moon's orbit plane (π: prograde; ±π/2: over a pole): for
/// a flyby aimed somewhere beyond the moon, where the side it passes on counts. The burn is
/// the cheapest two-body (Lambert) one to the moon's center for that arrival in the next
/// two turns; then the aim moves off the center until the pass comes down to the height.
#[allow(clippy::too_many_arguments)]
pub fn plan_moon_flyby(
    bodies: &[CelestialBody],
    planet: usize,
    moon: usize,
    parking: &Conic,
    from: f64,
    arrive: f64,
    height_m: f64,
    turn: f64,
) -> Option<MoonTransfer> {
    let mu = bodies[planet].mu;
    let period = parking.period()?;
    let normal = parking.position.cross(parking.velocity);
    let (moon_then, moon_v) = moon_state(bodies, planet, moon, arrive);
    let cost = |t: f64| -> f64 {
        let (r1, v0) = parking.state_at(t);
        lambert(mu, r1, moon_then, arrive - t, normal)
            .map_or(f64::INFINITY, |(v1, _)| (v1 - v0).length())
    };
    let mut best = (f64::INFINITY, from);
    for i in 0..480 {
        let t = from + 2.0 * period * i as f64 / 480.0;
        let c = cost(t);
        if c < best.0 {
            best = (c, t);
        }
    }
    let mut dt = period / 480.0;
    while dt > 0.5 {
        let mut moved = false;
        for a in [dt, -dt] {
            let t = best.1 + a;
            if t < from {
                continue;
            }
            let c = cost(t);
            if c < best.0 {
                best = (c, t);
                moved = true;
            }
        }
        if !moved {
            dt *= 0.5;
        }
    }
    let at = best.1;
    let tof = arrive - at;
    let (r1, _) = parking.state_at(at);
    let (_, v_arrive) = lambert(mu, r1, moon_then, tof, normal)?;
    let rel = (v_arrive - moon_v).normalize();
    let moon_normal = moon_then.cross(moon_v).normalize();
    let retro = -rel.cross(moon_normal).normalize();
    let across = retro * turn.cos() + rel.cross(retro) * turn.sin();
    aim_off_moon(
        bodies, planet, moon, parking, at, arrive, moon_then, across, height_m,
    )
}

/// The translunar injection at `at` from `parking` aimed `offset` meters along `across` off
/// the moon's center at `arrive` that passes it `height_m` up.
#[allow(clippy::too_many_arguments)]
fn aim_off_moon(
    bodies: &[CelestialBody],
    planet: usize,
    moon: usize,
    parking: &Conic,
    at: f64,
    arrive: f64,
    moon_then: DVec3,
    across: DVec3,
    height_m: f64,
) -> Option<MoonTransfer> {
    let mu = bodies[planet].mu;
    let normal = parking.position.cross(parking.velocity);
    let tof = arrive - at;
    let (r1, v0) = parking.state_at(at);
    let shoot = |offset: f64| {
        let aim = moon_then + across * offset;
        let (v1, _) = lambert(mu, r1, aim, tof, normal)?;
        let legs = predict(
            bodies,
            planet,
            Conic::new(r1, v1, mu, at),
            arrive + crate::DAY,
            3,
        );
        let pass = pass_of(bodies, &legs, moon);
        Some((aim, v1, legs, pass))
    };
    let height = |offset: f64| -> f64 {
        match shoot(offset) {
            Some((_, _, _, Some(p))) => p.height_m - height_m,
            _ => f64::INFINITY,
        }
    };
    let (mut a, mut b) = (0.0, 4_000e3);
    let (mut fa, mut fb) = (height(a), height(b));
    while fb < 0.0 && b < 60_000e3 {
        (a, fa) = (b, fb);
        b *= 1.5;
        fb = height(b);
    }
    if fa > 0.0 || fb < 0.0 {
        return None;
    }
    let mut side = 0;
    for _ in 0..60 {
        let m = if fb.is_finite() {
            (a * fb - b * fa) / (fb - fa)
        } else {
            0.5 * (a + b)
        };
        let fm = height(m);
        if fm.abs() < 1.0 || (b - a) < 0.01 {
            a = m;
            break;
        }
        if fm < 0.0 {
            (a, fa) = (m, fm);
            if side == -1 {
                fb *= 0.5;
            }
            side = -1;
        } else {
            (b, fb) = (m, fm);
            if side == 1 {
                fa *= 0.5;
            }
            side = 1;
        }
    }
    let (aim, v1, legs, pass) = shoot(a)?;
    Some(MoonTransfer {
        burn: Burn {
            at,
            body: planet,
            dv: v1 - v0,
            legs,
        },
        aim,
        arrive,
        perilune: pass?,
    })
}

/// The smallest burn at the start of `coast` (a conic around `bodies[body]`) that zeroes
/// `miss` on the path after it (one to three residuals, each within its `tolerance`: three
/// fix the burn outright, such as an arrival's aim across its approach and its time), by
/// Newton's method on predicted paths (to `until`, at most `max_legs` legs), starting from
/// `guess`.
#[allow(clippy::too_many_arguments)]
pub fn plan_correction(
    bodies: &[CelestialBody],
    body: usize,
    coast: &Conic,
    until: f64,
    max_legs: usize,
    guess: DVec3,
    miss: &dyn Fn(&[Leg]) -> Option<Vec<f64>>,
    tolerance: &[f64],
) -> Option<Burn> {
    let fly = |dv: DVec3| {
        let legs = predict(
            bodies,
            body,
            Conic::new(coast.position, coast.velocity + dv, coast.mu, coast.epoch),
            until,
            max_legs,
        );
        let f = miss(&legs);
        (legs, f)
    };
    let norm = |f: &[f64]| {
        f.iter()
            .zip(tolerance)
            .map(|(x, t)| (x / t).powi(2))
            .sum::<f64>()
    };
    let mut dv = guess;
    let (mut legs, f) = fly(dv);
    let mut f = f?;
    for _ in 0..16 {
        if f.iter().zip(tolerance).all(|(x, t)| x.abs() <= *t) {
            return Some(Burn {
                at: coast.epoch,
                body,
                dv,
                legs,
            });
        }
        // The misses' slopes against each axis of the burn.
        let h = 0.01;
        let mut jac = [[0.0; 3]; 3];
        for (k, axis) in [DVec3::X, DVec3::Y, DVec3::Z].into_iter().enumerate() {
            let (_, fk) = fly(dv + axis * h);
            let fk = fk?;
            for i in 0..f.len().min(3) {
                jac[i][k] = (fk[i] - f[i]) / h;
            }
        }
        // The smallest step that zeroes the misses: Jᵀ (J Jᵀ)⁻¹ (−f).
        let row = |i: usize| DVec3::from_array(jac[i]);
        let step = if f.len() >= 3 {
            let m = engine_core::math::DMat3::from_cols(row(0), row(1), row(2)).transpose();
            if m.determinant().abs() < 1e-30 {
                return None;
            }
            m.inverse() * DVec3::new(-f[0], -f[1], -f[2])
        } else if f.len() == 1 {
            let j = row(0);
            j * (-f[0] / j.length_squared().max(1e-30))
        } else {
            let (j0, j1) = (row(0), row(1));
            let (a, b, c) = (j0.dot(j0), j0.dot(j1), j1.dot(j1));
            let det = a * c - b * b;
            if det.abs() < 1e-30 {
                return None;
            }
            let y0 = (-f[0] * c + f[1] * b) / det;
            let y1 = (-f[1] * a + f[0] * b) / det;
            j0 * y0 + j1 * y1
        };
        // Halve it while it makes things worse (the misses bend far from the start).
        let mut k = 1.0;
        loop {
            let (l, fk) = fly(dv + step * k);
            if let Some(fk) = fk
                && (norm(&fk) < norm(&f) || k < 1.0 / 64.0)
            {
                dv += step * k;
                (legs, f) = (l, fk);
                break;
            }
            k *= 0.5;
            if k < 1.0 / 256.0 {
                return None;
            }
        }
    }
    None
}

/// The lowest point of the way home: how high over `planet` the path's vacuum perigee is (a
/// path that comes down into the air is followed through it on its conic).
pub fn perigee_height(bodies: &[CelestialBody], legs: &[Leg], planet: usize) -> Option<f64> {
    let leg = legs.iter().rev().find(|l| l.body == planet)?;
    let lowest = if leg.ends == LegEnd::Floor {
        let (r, v) = leg.end_state();
        Conic::new(r, v, leg.conic.mu, leg.end).periapsis()
    } else {
        leg.lowest.1
    };
    Some(lowest - bodies[planet].radius_m)
}

/// The burn out of `orbit` (a conic around `moon`) in the turn after `from` that brings the
/// craft home to `planet` in `home_in_s` (to the top of the air) with its vacuum perigee
/// `perigee_m` over the surface (39 km makes the −6.5° entry at 122 km Apollo flew), coming
/// in the way the moon goes round (prograde, as Apollo did).
///
/// The burn's size sets the speed the craft leaves at, so how long the way home takes; where
/// in the orbit it is made turns the way out, so how near the planet the path passes. For a
/// size, the place where the perigee comes out right is found round the orbit; the size is
/// then corrected for the time, and the burn finished by Newton's method on both.
pub fn plan_trans_earth(
    bodies: &[CelestialBody],
    planet: usize,
    moon: usize,
    orbit: &Conic,
    from: f64,
    perigee_m: f64,
    home_in_s: f64,
) -> Option<Burn> {
    let period = orbit.period()?;
    let until = |t: f64| t + home_in_s * 1.6;
    let fly = |t: f64, size: f64| {
        let (r, v) = orbit.state_at(t);
        predict(
            bodies,
            moon,
            Conic::new(r, v + v.normalize() * size, orbit.mu, t),
            until(t),
            3,
        )
    };
    let (m, mv) = moon_state(bodies, planet, moon, from);
    let moon_turn = m.cross(mv);
    // How far the perigee is from the height asked for (and whether the way home is
    // prograde); NaN when the path doesn't come home.
    let perigee = |t: f64, size: f64| -> (f64, bool, Vec<Leg>) {
        let legs = fly(t, size);
        let home = legs.last().filter(|l| l.body == planet);
        match (home, perigee_height(bodies, &legs, planet)) {
            (Some(l), Some(h)) => {
                let prograde = l.conic.position.cross(l.conic.velocity).dot(moon_turn) > 0.0;
                (h - perigee_m, prograde, legs)
            }
            _ => (f64::NAN, false, legs),
        }
    };
    // For a burn size: the place round the orbit that brings the perigee right, and the
    // time home from there.
    let place = |size: f64| -> Option<(f64, f64)> {
        let n = 72;
        let mut prev: Option<(f64, f64, bool)> = None;
        for i in 0..=n {
            let t = from + period * i as f64 / n as f64;
            let (f, prograde, _) = perigee(t, size);
            if let Some((t0, f0, p0)) = prev
                && f.is_finite()
                && f0.is_finite()
                && f0.signum() != f.signum()
                && p0
                && prograde
            {
                let (mut a, mut b, mut fa) = (t0, t, f0);
                for _ in 0..40 {
                    let mid = 0.5 * (a + b);
                    let (fm, _, _) = perigee(mid, size);
                    if !fm.is_finite() {
                        break;
                    }
                    if fm.signum() == fa.signum() {
                        (a, fa) = (mid, fm);
                    } else {
                        b = mid;
                    }
                    if b - a < 0.05 {
                        break;
                    }
                }
                let t = 0.5 * (a + b);
                let legs = fly(t, size);
                let home = legs.last()?;
                return Some((t, home.end - t));
            }
            prev = Some((t, f, prograde));
        }
        None
    };
    // Secant on the size for the time home.
    let (mut a, mut b) = (900.0, 1_100.0);
    let (ta, tb) = (place(a)?, place(b)?);
    let (mut fa, mut fb) = (ta.1 - home_in_s, tb.1 - home_in_s);
    let mut at = tb.0;
    for _ in 0..20 {
        if fb.abs() < 60.0 || fa == fb {
            break;
        }
        let c = (b - fb * (b - a) / (fb - fa)).clamp(500.0, 3_000.0);
        let (tc, home) = place(c)?;
        (a, fa, b, fb, at) = (b, fb, c, home - home_in_s, tc);
    }
    let (r, v) = orbit.state_at(at);
    let coast = Conic::new(r, v, orbit.mu, at);
    plan_correction(
        bodies,
        moon,
        &coast,
        until(at),
        3,
        v.normalize() * b,
        &|legs| {
            let home = legs.last().filter(|l| l.body == planet)?;
            let h = perigee_height(bodies, legs, planet)?;
            Some(vec![h - perigee_m, home.end - at - home_in_s])
        },
        &[20.0, 60.0],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DAY;

    fn earth_moon() -> (Vec<CelestialBody>, usize, usize) {
        let bodies = crate::system::solar_system();
        let earth = bodies.iter().position(|b| b.name == "Earth").unwrap();
        let moon = bodies.iter().position(|b| b.name == "Moon").unwrap();
        (bodies, earth, moon)
    }

    /// A circular parking orbit 190 km up in the plane through the Moon at `t + lead`.
    fn parking(bodies: &[CelestialBody], earth: usize, moon: usize, t: f64) -> Conic {
        let mu = bodies[earth].mu;
        let (m, _) = moon_state(bodies, earth, moon, t + 3.1 * DAY);
        let (_, mv) = moon_state(bodies, earth, moon, t);
        let normal = m.cross(mv).normalize();
        let r = 6_371e3 + 190e3;
        let start = -m.normalize().cross(normal).normalize() * r;
        let v = normal.cross(start).normalize() * (mu / r).sqrt();
        Conic::new(start, v, mu, t)
    }

    #[test]
    fn windows_put_the_parking_orbit_through_the_moon() {
        let (bodies, earth, moon) = earth_moon();
        let lead = 3.2 * DAY;
        let w = launch_windows(&bodies, earth, moon, 28.608, -80.604, 72.0, 0.0, lead, 2.0);
        assert!(
            (2..=5).contains(&w.len()),
            "{} windows in two days",
            w.len()
        );
        for t in w {
            let n = launch_plane(&bodies, earth, 28.608, -80.604, 72.0, t);
            let m = moon_state(&bodies, earth, moon, t + lead).0.normalize();
            assert!(n.dot(m).abs() < 1e-6);
        }
    }

    #[test]
    fn a_transfer_to_the_moon_arrives_at_the_height_asked_for() {
        let (bodies, earth, moon) = earth_moon();
        let park = parking(&bodies, earth, moon, 1_000.0);
        let plan = plan_moon_transfer(&bodies, earth, moon, &park, 1_000.0, 111e3, true)
            .expect("a transfer");
        let dv = plan.burn.dv.length();
        println!(
            "TLI {dv:.0} m/s at {:.0} s, pass {:.1} km at {:.2} d",
            plan.burn.at,
            plan.perilune.height_m / 1e3,
            (plan.perilune.t - plan.burn.at) / DAY
        );
        // Apollo 11: 3,182 m/s from a 190 km orbit (10,834 m/s at cut-off, 7,793 before).
        assert!((3_000.0..3_250.0).contains(&dv), "{dv} m/s");
        assert!((plan.perilune.height_m - 111e3).abs() < 100.0);
        assert!(!plan.perilune.floor);
        // Retrograde: the orbit at the Moon turns against the Moon's own motion.
        let leg = plan.burn.legs.iter().find(|l| l.body == moon).unwrap();
        let h = leg.conic.position.cross(leg.conic.velocity);
        let (m, mv) = moon_state(&bodies, earth, moon, leg.start);
        assert!(h.dot(m.cross(mv)) < 0.0);
    }

    #[test]
    fn a_midcourse_correction_puts_a_missed_pass_back() {
        let (bodies, earth, moon) = earth_moon();
        let park = parking(&bodies, earth, moon, 1_000.0);
        let plan = plan_moon_transfer(&bodies, earth, moon, &park, 1_000.0, 111e3, true).unwrap();
        // The burn ends 1 m/s long.
        let (r, v) = park.state_at(plan.burn.at);
        let dv = plan.burn.dv;
        let off = Conic::new(r, v + dv + dv.normalize(), park.mu, plan.burn.at);
        let day = plan.burn.at + DAY;
        let legs = predict(&bodies, earth, off, day, 2);
        assert_eq!(legs.len(), 1);
        let (r, v) = legs[0].end_state();
        let coast = Conic::new(r, v, park.mu, day);
        let missed = pass_of(
            &bodies,
            &predict(&bodies, earth, coast, plan.arrive + DAY, 3),
            moon,
        );
        let n = moon_state(&bodies, earth, moon, plan.perilune.t);
        let n = n.0.cross(n.1).normalize();
        let want_z = plan.perilune.position.dot(n);
        let miss = |legs: &[Leg]| {
            let p = pass_of(&bodies, legs, moon)?;
            Some(vec![p.height_m - 111e3, p.position.dot(n) - want_z])
        };
        let fix = plan_correction(
            &bodies,
            earth,
            &coast,
            plan.arrive + DAY,
            3,
            DVec3::ZERO,
            &miss,
            &[10.0, 100.0],
        )
        .expect("a correction");
        let p = pass_of(&bodies, &fix.legs, moon).unwrap();
        println!(
            "missed by {:?} km; corrected with {:.2} m/s to {:.3} km",
            missed.map(|m| m.height_m / 1e3),
            fix.dv.length(),
            p.height_m / 1e3
        );
        assert!((p.height_m - 111e3).abs() <= 10.0);
        assert!(fix.dv.length() < 10.0, "{} m/s", fix.dv.length());
    }

    #[test]
    fn the_burn_home_brings_the_perigee_to_the_entry_corridor() {
        let (bodies, earth, moon) = earth_moon();
        let mu = bodies[moon].mu;
        let t = 4.0 * DAY;
        let (m, mv) = moon_state(&bodies, earth, moon, t);
        // Retrograde round the Moon, 111 km up, in the Moon's orbital plane.
        let normal = -m.cross(mv).normalize();
        let r = bodies[moon].radius_m + 111e3;
        let start = m.normalize().cross(normal) * r;
        let orbit = Conic::new(
            start,
            normal.cross(start).normalize() * (mu / r).sqrt(),
            mu,
            t,
        );
        let burn = plan_trans_earth(&bodies, earth, moon, &orbit, t, 39e3, 60.0 * 3600.0)
            .expect("a way home");
        let h = perigee_height(&bodies, &burn.legs, earth).unwrap();
        let home = burn.legs.last().unwrap();
        println!(
            "TEI {:.0} m/s, perigee {:.1} km, {:.1} h home",
            burn.dv.length(),
            h / 1e3,
            (home.end - burn.at) / 3600.0
        );
        assert!((h - 39e3).abs() <= 20.0);
        assert!((home.end - burn.at - 60.0 * 3600.0).abs() <= 60.0);
        // Apollo 11: 999 m/s, about 60 hours to the air; Apollo 8: 1,074 m/s, 57 hours.
        assert!((900.0..1_150.0).contains(&burn.dv.length()));
        assert_eq!(home.ends, LegEnd::Floor);
    }
}
