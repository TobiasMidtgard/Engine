//! The map: the rocket's path ahead, patched across spheres of influence exactly as the
//! rails will fly it (`engine_space::rails::predict`), with its highest and lowest points
//! marked, and the Moon's orbit for reference.

use engine::debug::Color;
use engine::debug::color::rgba;
use engine::prelude::*;
use engine_space::rails::{LegEnd, predict};
use engine_space::{CelestialBody, Conic, SpaceClock, SpaceState};

const PATH: Color = rgba(0.35, 0.85, 1.0, 1.0);
const AFTER: Color = rgba(1.0, 0.75, 0.3, 1.0);
const MOON: Color = rgba(0.6, 0.6, 0.66, 0.6);
const MARK: Color = rgba(1.0, 1.0, 1.0, 1.0);

#[allow(clippy::too_many_arguments)]
pub fn draw(
    view: Res<crate::camera::ViewState>,
    range: Res<crate::Range>,
    clock: Res<SpaceClock>,
    space: Option<Res<SpaceState>>,
    gravity: Res<engine::world::Gravity>,
    mut lines: ResMut<DebugDraw>,
    ships: Query<(&Transform, &engine::world::physics::Velocity)>,
    bodies: Query<&CelestialBody>,
) {
    let (true, Some(space), Some(ship)) = (view.map, space, range.ship) else {
        return;
    };
    let Ok((t, v)) = ships.get(ship) else {
        return;
    };
    // Round the body the world is anchored on (Earth, or the Moon once there).
    let Some(earth_i) = space
        .anchor
        .or_else(|| space.bodies.iter().position(|b| b.name == "Earth"))
    else {
        return;
    };
    let earth = &space.bodies[earth_i];
    let r = space.to_inertial(t.translation) - earth.inertial_position;
    let vi =
        space.world_from_inertial.0.inverse() * gravity.inertial_velocity(t.translation, v.linear);
    let now = clock.seconds;
    let conic = Conic::new(r, vi, earth.mu, now);
    let list: Vec<CelestialBody> = space
        .bodies
        .iter()
        .filter_map(|b| bodies.get(b.entity).ok().cloned())
        .collect();
    if list.len() != space.bodies.len() {
        return;
    }
    let span = conic
        .period()
        .unwrap_or(4.0 * 86_400.0)
        .min(30.0 * 86_400.0);
    let legs = predict(&list, earth_i, conic, now + span, 6);
    for (k, leg) in legs.iter().enumerate() {
        let around = &space.bodies[leg.body];
        let n = 360;
        let pts = (0..=n).map(|i| {
            let tt = leg.start + (leg.end - leg.start) * i as f64 / n as f64;
            let (p, _) = leg.conic.state_at(tt);
            // Where the body it falls around will be then, against where it is now: drawn
            // around the body as it stands now.
            space.to_world(around.inertial_position + p)
        });
        lines.polyline(pts, if k == 0 { PATH } else { AFTER });
        if leg.ends == LegEnd::Horizon && leg.body == earth_i && leg.conic.period().is_some() {
            // Apsides of the orbit it ends in.
            let (rp, ra) = (leg.conic.periapsis(), leg.conic.apoapsis());
            let size = 0.02 * ra;
            for (radius, tt) in apsis_times(&leg.conic, rp, ra) {
                let (p, _) = leg.conic.state_at(tt);
                let at = space.to_world(around.inertial_position + p);
                lines.line(at - DVec3::X * size, at + DVec3::X * size, MARK);
                lines.line(at - DVec3::Y * size, at + DVec3::Y * size, MARK);
                let _ = radius;
            }
        }
    }
    // The Moon's path, a month round.
    if let (Some(moon), Some(earth)) = (space.body("Moon"), space.body("Earth")) {
        let rel = moon.inertial_position - earth.inertial_position;
        let relv = moon.inertial_velocity - earth.inertial_velocity;
        let c = Conic::new(rel, relv, earth.mu + moon.mu, now);
        let period = c.period().unwrap_or(27.3 * 86_400.0);
        let pts = (0..=240).map(|i| {
            let (p, _) = c.state_at(now + period * i as f64 / 240.0);
            space.to_world(earth.inertial_position + p)
        });
        lines.polyline(pts, MOON);
    }
}

/// When over one turn from the conic's epoch it is at its lowest and highest.
fn apsis_times(c: &Conic, rp: f64, ra: f64) -> Vec<(f64, f64)> {
    let Some(period) = c.period() else {
        return Vec::new();
    };
    let n = 256;
    let mut out = Vec::new();
    let radial = |t: f64| {
        let (r, v) = c.state_at(t);
        r.dot(v)
    };
    let mut a = c.epoch;
    let mut ra_ = radial(a);
    for i in 1..=n {
        let b = c.epoch + period * i as f64 / n as f64;
        let rb = radial(b);
        if ra_.signum() != rb.signum() {
            let (mut lo, mut hi) = (a, b);
            for _ in 0..40 {
                let mid = 0.5 * (lo + hi);
                if radial(mid).signum() == ra_.signum() {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            out.push((if ra_ < 0.0 { rp } else { ra }, 0.5 * (lo + hi)));
        }
        a = b;
        ra_ = rb;
    }
    out
}
