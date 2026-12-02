//! Fast bodies keep their velocity in `f64` between substeps.
//!
//! Rapier keeps velocities in `f32`. At orbital speed an `f32` velocity has steps of about
//! 0.5 mm/s (6 km/s) to 1 mm/s (8 km/s), and gravity's push in one of Rapier's solver
//! substeps (a quarter of a 60 Hz step) is only a few of them: each push is rounded to whole
//! steps, the same way every time. A ship coasting at 3 000 km fell at 0.9375 m/s² instead
//! of 0.9046 (3.6% too fast), and its orbit was 15 km off within the hour, where it should
//! have stayed within meters of Kepler's answer.
//!
//! So for every awake dynamic body faster than [`FAST_MS`] against its region, touching
//! nothing and held by no joint, the substep works out the velocity Rapier should have
//! reached in `f64` (gravity, the forces on it and its damping, from the true velocity of the
//! substep before) and gives Rapier that. Rounding then costs half a step once, instead of
//! piling up. Its path is put where the mean of its velocities across the substep takes it,
//! so its velocity and position are of the same moment. A body that hit something, was pushed by a joint or had its velocity set by
//! gameplay (Rapier's differs from the one this left) starts again from Rapier's.

use std::collections::HashMap;

use engine_core::math::{DVec3, Vec3};
use rapier3d::prelude::RigidBodyHandle;

use crate::sim::Region;

/// Speed against the region from which a body's velocity is kept in `f64`, m/s. Below this an
/// `f32` step is under 0.03 mm/s, and gravity's push in a substep thousands of them.
pub(crate) const FAST_MS: f32 = 256.0;

/// A fast body as a substep began.
pub(crate) struct Fast {
    handle: RigidBodyHandle,
    /// Its true velocity.
    velocity: DVec3,
    /// Its center of mass (region-local).
    com: Vec3,
    /// Gravity and the forces on it, over its mass.
    accel: DVec3,
    damping: f64,
}

/// The fast free bodies as the substep begins (before Rapier's step), leaving out the bodies
/// in `skip` (their time is scaled around the step).
pub(crate) fn before(r: &Region, skip: &[RigidBodyHandle]) -> Vec<Fast> {
    let world = &r.world;
    let fast2 = FAST_MS * FAST_MS;
    world
        .islands
        .active_bodies()
        .filter(|h| !skip.contains(h))
        .filter_map(|h| {
            let rb = world.bodies.get(h)?;
            let v = rb.linvel();
            if !rb.is_dynamic() || v.length_squared() < fast2 || rb.mass() <= 0.0 {
                return None;
            }
            if world.impulse_joints.attached_joints(h).next().is_some()
                || world.multibody_joints.rigid_body_link(h).is_some()
            {
                return None;
            }
            // Carried on from the substep before when Rapier still has what this gave it.
            let velocity = match r.precise.get(&h) {
                Some(&(given, true_v)) if given == v => true_v,
                _ => v.as_dvec3(),
            };
            let g = world.gravity.as_dvec3() * rb.gravity_scale() as f64;
            Some(Fast {
                handle: h,
                velocity,
                com: rb.center_of_mass(),
                accel: g + rb.user_force().as_dvec3() / rb.mass() as f64,
                damping: rb.linear_damping() as f64,
            })
        })
        .collect()
}

/// After Rapier's step of `dt` seconds: give each body of [`before`] that met nothing the
/// velocity it should have, and keep it for the next substep.
pub(crate) fn after(r: &mut Region, fast: Vec<Fast>, dt: f32) {
    let iterations = r.world.integration_parameters.num_solver_iterations.max(1) as f32;
    let dt = dt as f64;
    let mut kept: HashMap<RigidBodyHandle, (Vec3, DVec3)> = HashMap::with_capacity(fast.len());
    for f in fast {
        let touching = {
            let world = &r.world;
            let Some(rb) = world.bodies.get(f.handle) else {
                continue;
            };
            rb.colliders().iter().any(|&c| {
                world
                    .narrow_phase
                    .contact_pairs_with(c)
                    .any(|p| p.has_any_active_contact())
            })
        };
        let Some(rb) = r.world.bodies.get_mut(f.handle) else {
            continue;
        };
        if touching || !rb.is_dynamic() || rb.is_sleeping() {
            continue;
        }
        let should = (f.velocity + f.accel * dt) / (1.0 + dt * f.damping);
        let got = rb.linvel();
        // Rounding moves it by a few `f32` steps a solver substep; anything more is a push this
        // doesn't know of (it starts again from Rapier's next substep).
        let step = got.length().max(should.length() as f32) * f32::EPSILON;
        let slack = 8.0 * iterations * step + 1.0e-5;
        if (got.as_dvec3() - should).length() as f32 > slack {
            continue;
        }
        // And it moves at the mean of its velocities across the substep (the trapezoid rule),
        // so its velocity is the one its path has at the same moment. Rapier's own substeps
        // carry it `Δv·dt/16` further: at 300 km it moved 9 mm/s off its velocity, toward
        // the planet, and a ship handed to the rails from physics took an orbit that far off.
        // Anything more than that is something stopping it short (a sweep that caught it
        // before a wall): it is left where it is, and from Rapier's velocity.
        let moved = (f.velocity + should) * (0.5 * dt);
        let off = f.com.as_dvec3() + moved - rb.center_of_mass().as_dvec3();
        let expected = (should - f.velocity).length() * dt * 0.25 + 1.0e-3;
        if off.length() > expected {
            continue;
        }
        let given = should.as_vec3();
        if given != got {
            rb.set_linvel(given, false);
        }
        let off = off.as_vec3();
        if off != Vec3::ZERO {
            let t = rb.translation();
            rb.set_translation(t + off, false);
        }
        kept.insert(f.handle, (given, should));
    }
    r.precise = kept;
}
