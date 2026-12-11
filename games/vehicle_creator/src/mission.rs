//! The Mission tab: where the craft can go on the delta-v it carries, and when to leave.
//!
//! - The delta-v ladder to each destination, from physics rather than a table: the climb to
//!   low Earth orbit (orbital speed plus gravity and drag losses), the departure burn from
//!   a 200 km parking orbit to the trip's excess speed (√(v∞² + 2μ/r) − √(μ/r)), capture
//!   into a low orbit at the far end the same way, and a powered landing where there is no
//!   air to brake in.
//! - Launch windows from a porkchop plot: Lambert transfers between the planets' real (J2000)
//!   orbits over a spread of departure dates and flight times (`engine_space::maneuver`),
//!   each cell coloured by the delta-v it costs; the cheapest cells are the windows.

use engine_space::maneuver::{self, Window};
use engine_space::orbit::DAY;
use engine_space::{CelestialBody, system};

/// Seconds from the space clock's epoch (2000-01-01 12:00) to a calendar year's start.
pub fn year_start(year: i32) -> f64 {
    days_from_civil(year, 1, 1) as f64 * DAY - 0.5 * DAY
}

/// Days from 2000-01-01 to a date (proleptic Gregorian).
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468 - 10_957
}

/// A space clock time as a date, "2026-11-08".
pub fn date(t: f64) -> String {
    let z = ((t + 0.5 * DAY) / DAY).floor() as i64 + 10_957 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y}-{m:02}-{d:02}")
}

/// Where a mission can go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub name: &'static str,
    /// Flight times searched, days.
    pub tof_days: (f64, f64),
    /// Low orbit height at the target, m.
    pub orbit_alt_m: f64,
    /// Powered descent from low orbit to the ground, m/s (0: air or no surface does it).
    pub landing_ms: f64,
}

pub const TARGETS: [Target; 6] = [
    Target {
        name: "Moon",
        tof_days: (3.0, 5.0),
        orbit_alt_m: 100e3,
        // Apollo LM descent ≈ 1.9 km/s from a 110 km orbit, with hover margin.
        landing_ms: 1_900.0,
    },
    Target {
        name: "Mars",
        tof_days: (110.0, 400.0),
        orbit_alt_m: 300e3,
        // Aerobraking does most of it; the last ≈ 0.7 km/s is engines (Viking, Starship).
        landing_ms: 700.0,
    },
    Target {
        name: "Venus",
        tof_days: (80.0, 220.0),
        orbit_alt_m: 300e3,
        landing_ms: 0.0,
    },
    Target {
        name: "Mercury",
        tof_days: (70.0, 180.0),
        orbit_alt_m: 200e3,
        landing_ms: 3_100.0,
    },
    Target {
        name: "Jupiter",
        tof_days: (600.0, 1_300.0),
        orbit_alt_m: 4_000e3,
        landing_ms: 0.0,
    },
    Target {
        name: "Saturn",
        tof_days: (1_800.0, 3_000.0),
        orbit_alt_m: 8_000e3,
        landing_ms: 0.0,
    },
];

/// The climb to a 200 km orbit from Earth's surface, m/s: 7.8 km/s orbital speed plus about
/// 1.5 km/s of gravity and drag losses (less the 0.4 km/s Earth's spin gives at the
/// equator).
pub const LEO_MS: f64 = 9_400.0;
const PARKING_ALT: f64 = 200e3;

/// A burn from a circular orbit of radius `r` around `mu` to an excess speed `v_inf`, or
/// the capture from it, m/s.
pub fn hyperbolic_burn(mu: f64, r: f64, v_inf: f64) -> f64 {
    (v_inf * v_inf + 2.0 * mu / r).sqrt() - (mu / r).sqrt()
}

/// One step on the way.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub name: String,
    pub dv: f64,
}

/// A planned trip.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    pub target: usize,
    /// Departure dates searched (space clock s) and flight times (s).
    pub departures: Vec<f64>,
    pub flight_times: Vec<f64>,
    /// The whole trip's delta-v from low Earth orbit to low orbit at the target, per cell
    /// (rows departures, columns flight times), m/s.
    pub grid: Vec<Vec<Option<f64>>>,
    /// The cheapest departures, a synodic period apart, cheapest first in time order.
    pub windows: Vec<(Window, f64)>,
    /// The ladder from the ground, for the first window.
    pub steps: Vec<Step>,
}

fn body<'a>(bodies: &'a [CelestialBody], name: &str) -> &'a CelestialBody {
    bodies.iter().find(|b| b.name == name).unwrap_or(&bodies[0])
}

/// Plan a trip to `TARGETS[target]` leaving on or after `from` (space clock s).
pub fn plan(target: usize, from: f64) -> Plan {
    let t = TARGETS[target.min(TARGETS.len() - 1)];
    let bodies = system::solar_system();
    let earth = body(&bodies, "Earth");
    let r_park = earth.radius_m + PARKING_ALT;
    let mut out = Plan {
        target,
        ..Default::default()
    };
    if t.name == "Moon" {
        // Patched conics: a Hohmann ellipse from the parking orbit to the Moon's distance;
        // the Moon's own speed minus the ellipse's at apogee is the arrival excess speed.
        let moon = body(&bodies, "Moon");
        let a_moon = moon.orbit.semi_major_axis_m;
        let h = maneuver::hohmann(earth.mu, r_park, a_moon);
        let v_moon = (earth.mu / a_moon).sqrt();
        let a = 0.5 * (r_park + a_moon);
        let v_apo = (earth.mu * (2.0 / a_moon - 1.0 / a)).sqrt();
        let v_inf = v_moon - v_apo;
        let capture = hyperbolic_burn(moon.mu, moon.radius_m + t.orbit_alt_m, v_inf);
        out.steps = vec![
            Step {
                name: "Earth orbit".into(),
                dv: LEO_MS,
            },
            Step {
                name: "To the Moon".into(),
                dv: h.dv1,
            },
            Step {
                name: "Moon orbit".into(),
                dv: capture,
            },
            Step {
                name: "Landing".into(),
                dv: t.landing_ms,
            },
        ];
        // The Moon comes round every month; any day works for a free-return-less trip, so
        // windows are daily. Show the departures over a month by the trip's cost alone.
        let dep: Vec<f64> = (0..28).map(|k| from + k as f64 * DAY).collect();
        out.departures = dep.clone();
        out.flight_times = vec![h.time_s];
        out.grid = dep.iter().map(|_| vec![Some(h.dv1 + capture)]).collect();
        return out;
    }
    let sun = body(&bodies, "Sun");
    let dest = body(&bodies, t.name);
    let r_dest = dest.radius_m + t.orbit_alt_m;
    // A search across one and a half synodic periods from `from`.
    let n_e = (sun.mu / earth.orbit.semi_major_axis_m.powi(3)).sqrt();
    let n_d = (sun.mu / dest.orbit.semi_major_axis_m.powi(3)).sqrt();
    let synodic = std::f64::consts::TAU / (n_e - n_d).abs();
    let span = (synodic * 1.5).min(3.2 * 365.25 * DAY);
    let (nd, nt) = (44usize, 26usize);
    out.departures = (0..nd)
        .map(|k| from + span * k as f64 / (nd - 1) as f64)
        .collect();
    out.flight_times = (0..nt)
        .map(|k| {
            let f = k as f64 / (nt - 1) as f64;
            (t.tof_days.0 + (t.tof_days.1 - t.tof_days.0) * f) * DAY
        })
        .collect();
    let cells = maneuver::porkchop(
        sun.mu,
        &earth.orbit,
        &dest.orbit,
        &out.departures,
        &out.flight_times,
    );
    let cost = |w: &Window| {
        hyperbolic_burn(earth.mu, r_park, w.v_inf_depart)
            + hyperbolic_burn(dest.mu, r_dest, w.v_inf_arrive)
    };
    out.grid = cells
        .iter()
        .map(|row| row.iter().map(|c| c.as_ref().map(cost)).collect())
        .collect();
    // The cheapest cell of each departure row; windows are rows cheaper than their
    // neighbours a third of a synodic period either side.
    let row_best: Vec<Option<(Window, f64)>> = cells
        .iter()
        .map(|row| {
            row.iter()
                .flatten()
                .map(|w| (*w, cost(w)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
        })
        .collect();
    let reach = ((synodic / 3.0) / (span / (nd - 1) as f64)).ceil() as usize;
    for (i, rb) in row_best.iter().enumerate() {
        let Some((w, c)) = rb else { continue };
        let lo = i.saturating_sub(reach);
        let hi = (i + reach).min(nd - 1);
        let best_near = (lo..=hi)
            .filter_map(|j| row_best[j].as_ref().map(|x| x.1))
            .fold(f64::INFINITY, f64::min);
        if *c <= best_near {
            out.windows.push((*w, *c));
        }
    }
    let first = out.windows.first().copied();
    let (dep, cap) = first.map_or((0.0, 0.0), |(w, _)| {
        (
            hyperbolic_burn(earth.mu, r_park, w.v_inf_depart),
            hyperbolic_burn(dest.mu, r_dest, w.v_inf_arrive),
        )
    });
    out.steps = vec![
        Step {
            name: "Earth orbit".into(),
            dv: LEO_MS,
        },
        Step {
            name: format!("To {}", t.name),
            dv: dep,
        },
        Step {
            name: format!("{} orbit", t.name),
            dv: cap,
        },
    ];
    if t.landing_ms > 0.0 {
        out.steps.push(Step {
            name: "Landing".into(),
            dv: t.landing_ms,
        });
    }
    out
}

/// The cheapest and dearest cells of a plan, for its colour scale.
pub fn range(plan: &Plan) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi: f64 = 0.0;
    for v in plan.grid.iter().flatten().flatten() {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    (lo, hi.max(lo + 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip() {
        assert_eq!(date(year_start(2026) + 0.6 * DAY), "2026-01-01");
        assert_eq!(date(0.0), "2000-01-01");
        assert_eq!(
            date(year_start(2029) + 59.0 * DAY + 0.6 * DAY),
            "2029-03-01"
        );
    }

    #[test]
    fn moon_trip_matches_apollo() {
        let p = plan(0, year_start(2027));
        // TLI ≈ 3.1 km/s, lunar orbit insertion ≈ 0.8-0.9 km/s.
        assert!((p.steps[1].dv - 3_130.0).abs() < 150.0, "{}", p.steps[1].dv);
        assert!(
            p.steps[2].dv > 650.0 && p.steps[2].dv < 1_000.0,
            "{}",
            p.steps[2].dv
        );
    }

    #[test]
    fn mars_windows_come_every_26_months() {
        let p = plan(1, year_start(2026) + 150.0 * DAY);
        assert!(!p.windows.is_empty());
        let (w, c) = p.windows[0];
        // The late-2026 window: TMI ≈ 3.6 km/s from LEO, capture to low orbit ≈ 2 km/s.
        let d = date(w.depart);
        assert!(d.starts_with("2026-1") || d.starts_with("2027-0"), "{d}");
        assert!(c > 4_800.0 && c < 7_500.0, "{c}");
        if p.windows.len() > 1 {
            let gap = (p.windows[1].0.depart - w.depart) / DAY;
            assert!(gap > 700.0 && gap < 860.0, "{gap}");
        }
    }
}
