//! What the flight screen's orbit map shows (engine_ui's `flight_orbit_map` painter, under
//! `flight.map`): Earth and the Moon, the ship, its predicted path leg by leg with the high
//! and low points of each, the Moon as the target and the test pilot's next burn, with the
//! path after that burn too. All in metres, in inertial axes centred on the body the ship
//! is flying at.
//!
//! A drag on one of the burn's handles comes back as `fl.node:<burn>:<axis>:<m/s>` and
//! moves the planned burn ([`nudge`]), as long as it has not been lit yet.

use engine::prelude::*;
use engine_space::rails::{Leg, predict};
use engine_space::{CelestialBody, Conic, DAY};
use serde_json::{Value, json};

use crate::moon_pilot::{self, Burn, MoonPilot};

/// Most points sent for one leg (the painter draws a polyline through them).
const LEG_POINTS: usize = 240;

/// The longest stretch of path predicted, s.
const AHEAD_S: f64 = 4.0 * DAY;

fn v3(v: DVec3) -> Value {
    json!([v.x, v.y, v.z])
}

/// Where body `i` is against body `centre` at `t` (inertial axes, on their Kepler orbits,
/// as [`predict`] sees them): only a body and its parent or child are known to each other.
fn offset(list: &[CelestialBody], centre: usize, i: usize, t: f64) -> Option<DVec3> {
    if i == centre {
        return Some(DVec3::ZERO);
    }
    let around = |child: &CelestialBody, parent: &CelestialBody| {
        child.orbit.state_at(parent.mu + child.mu, t).0
    };
    let (c, b) = (&list[centre], &list[i]);
    if b.parent.as_deref() == Some(c.name.as_str()) {
        Some(around(b, c))
    } else if c.parent.as_deref() == Some(b.name.as_str()) {
        Some(-around(c, b))
    } else {
        None
    }
}

/// One leg as the painter reads it.
fn leg_value(list: &[CelestialBody], centre: usize, leg: &Leg, now: f64) -> Option<Value> {
    let body = &list[leg.body];
    let at = |t: f64, r: DVec3| offset(list, centre, leg.body, t).map(|o| o + r);
    let stride = leg.points.len().div_ceil(LEG_POINTS).max(1);
    let mut points: Vec<Value> = Vec::new();
    for (k, p) in leg.points.iter().enumerate() {
        if k % stride == 0 || k + 1 == leg.points.len() {
            points.push(v3(at(p.0, p.1)?));
        }
    }
    let apsis = |t: f64| -> Option<Value> {
        if !(leg.start..=leg.end).contains(&t) {
            return None;
        }
        let (r, _) = engine_space::trip::leg_state_at(leg, t);
        Some(json!({
            "pos": v3(at(t, r)?),
            "height": r.length() - body.radius_m,
            "in": t - now,
        }))
    };
    // The lowest pass is the leg's own (exact on a perturbed leg); the high point only on a
    // closed path that turns back inside the leg.
    let (t_low, _) = leg.lowest;
    let interior = |t: f64| t > leg.start + 1.0 && t < leg.end - 1.0;
    let closed = leg.conic.eccentricity() < 1.0;
    let pe = if interior(t_low) {
        apsis(t_low)
    } else {
        // A leg flown on its conic may keep its lowest at an end: the turn itself then.
        closed
            .then(|| moon_pilot::next_low_point(&leg.conic, leg.start))
            .filter(|t| interior(*t))
            .and_then(apsis)
    };
    let ap = closed
        .then(|| moon_pilot::next_high_point(&leg.conic, leg.start))
        .filter(|t| interior(*t))
        .and_then(apsis);
    let mut v = json!({ "body": body.name, "points": points });
    if let Some(pe) = pe {
        v["pe"] = pe;
    }
    if let Some(ap) = ap {
        v["ap"] = ap;
    }
    Some(v)
}

/// How far ahead to look from `o`: one turn of a closed orbit well inside the body's reach,
/// else [`AHEAD_S`].
fn horizon_of(o: &Conic, reach_m: f64) -> f64 {
    match o.period() {
        Some(p) if o.apoapsis() < 0.9 * reach_m => p.min(AHEAD_S),
        _ => AHEAD_S,
    }
}

/// The map's data for a ship at `r`, `v` (inertial, against `centre_name`) at `now`, with the
/// test pilot's planned burn.
pub fn data(
    list: &[CelestialBody],
    centre_name: &str,
    reach_m: f64,
    r: DVec3,
    v: DVec3,
    now: f64,
    plan: Option<&Burn>,
) -> Option<Value> {
    let centre = list.iter().position(|b| b.name == centre_name)?;
    let c = &list[centre];
    let o = Conic::new(r, v, c.mu, now);
    // A burn still to come: the path up to it, then the path it makes.
    let burn = plan.filter(|b| b.done.is_none() && b.at > now && b.body == c.name);
    let mut legs: Vec<Value> = Vec::new();
    let mut leaves = false;
    let mut burns: Vec<Value> = Vec::new();
    let until = burn.map_or(now + horizon_of(&o, reach_m), |b| b.at);
    for leg in predict(list, centre, o, until, 4) {
        leaves |= leg.body != centre;
        legs.extend(leg_value(list, centre, &leg, now));
    }
    if let Some(b) = burn {
        let (rb, vb) = o.state_at(b.at);
        let after = Conic::new(rb, vb + b.dv, c.mu, b.at);
        for leg in predict(list, centre, after, b.at + horizon_of(&after, reach_m), 4) {
            leaves |= leg.body != centre;
            legs.extend(leg_value(list, centre, &leg, now));
        }
        burns.push(json!({
            "at": b.at - now,
            "pos": v3(rb),
            "dv": v3(b.dv),
            "name": b.name,
        }));
    }
    let bodies: Vec<Value> = (0..list.len())
        .filter_map(|i| {
            let b = &list[i];
            // The body this one circles shows only when the path goes out to it (else the
            // map would fit a lunar orbit and Earth 384 000 km off).
            let near = i == centre
                || b.parent.as_deref() == Some(c.name.as_str())
                || (c.parent.as_deref() == Some(b.name.as_str()) && leaves);
            if !near || b.radius_m <= 0.0 || b.mu > 1e19 {
                return None;
            }
            let kind = if b.parent.as_deref().is_some_and(|p| p != "Sun") {
                "moon"
            } else {
                "planet"
            };
            Some(json!({
                "name": b.name,
                "pos": v3(offset(list, centre, i, now)?),
                "radius": b.radius_m,
                "kind": kind,
            }))
        })
        .collect();
    let target = list
        .iter()
        .find(|b| b.name == "Moon" && c.name != "Moon")
        .map_or(Value::Null, |m| json!({ "name": m.name }));
    Some(json!({
        "bodies": bodies,
        "ship": { "pos": v3(r), "vel": v3(v) },
        "legs": legs,
        "target": target,
        "burns": burns,
    }))
}

/// The burn's frame at its moment, from the ship's path now: prograde, normal, radial out.
fn burn_axes(r: DVec3, v: DVec3, mu: f64, now: f64, at: f64) -> [DVec3; 3] {
    let (rb, vb) = Conic::new(r, v, mu, now).state_at(at);
    let pro = vb.normalize_or(DVec3::X);
    let normal = rb.cross(vb).normalize_or(DVec3::Y);
    [pro, normal, pro.cross(normal)]
}

/// A handle dragged on the map: moves the test pilot's planned burn (index 0, the only one
/// shown) by `delta` m/s along `axis`, while it is still to come.
pub fn nudge(pilot: &mut MoonPilot, r: DVec3, v: DVec3, mu: f64, now: f64, axis: &str, delta: f64) {
    let Some(at) = pilot
        .plan
        .as_ref()
        .filter(|b| b.done.is_none())
        .map(|b| b.at)
    else {
        return;
    };
    let [pro, normal, radial] = burn_axes(r, v, mu, now, at);
    let d = match axis {
        "prograde" => pro,
        "normal" => normal,
        "radial" => radial,
        _ => return,
    } * delta;
    if let Some(b) = pilot.plan.as_mut() {
        b.dv += d;
    }
    if let moon_pilot::Step::Burn(b) = &mut pilot.step
        && b.done.is_none()
    {
        b.dv += d;
    }
}
