//! An orbit flown by Rapier physics through the real-scale Solar System's turning and fixed
//! frames and through time warp on the rails, checked against Kepler's exact answer.

use engine::prelude::*;
use engine::world::physics::{Collider, RigidBody, Velocity};
use engine::world::{Gravity, SimulationFocus};
use engine_space::{Conic, SpaceClock, SpaceFrame, SpaceState, rails::OnRails};
use rocket_range::sim_app;

/// Position and velocity against Earth's center, inertial axes.
fn inertial(app: &App, e: Entity) -> (DVec3, DVec3) {
    let s = app.world.resource::<SpaceState>();
    let g = app.world.resource::<Gravity>();
    let earth = s.body("Earth").unwrap();
    let p = app.world.get::<Transform>(e).unwrap().translation;
    let v = app.world.get::<Velocity>(e).unwrap().linear;
    let r = s.to_inertial(p) - earth.inertial_position;
    let v = s.world_from_inertial.0.inverse() * g.inertial_velocity(p, v);
    (r, v)
}

fn clock(app: &App) -> f64 {
    app.world.resource::<SpaceClock>().seconds
}

fn turning(app: &App) -> bool {
    app.world.resource::<SpaceFrame>().rotating
}

/// The worst miss against the exact path so far.
#[derive(Default, Debug)]
struct Miss {
    position_m: f64,
    velocity_ms: f64,
    /// Every check, as CSV rows (for the proof page, `ROCKET_PROOF_DIR`).
    rows: Vec<String>,
}

impl Miss {
    fn check(&mut self, app: &App, ship: Entity, kepler: &Conic, label: &str) {
        let (r, v) = inertial(app, ship);
        let (kr, kv) = kepler.state_at(clock(app));
        let (dp, dv) = ((r - kr).length(), (v - kv).length());
        self.position_m = self.position_m.max(dp);
        self.velocity_ms = self.velocity_ms.max(dv);
        self.rows.push(format!(
            "{:.1},\"{label}\",{:.1},{},{:.3},{:.5}",
            clock(app) - kepler.epoch,
            r.length() - 6_371_000.0,
            app.world.get::<OnRails>(ship).is_some(),
            dp,
            dv
        ));
        println!(
            "{label:<34} t {:7.0} s  alt {:7.1} km  turning {:5}  rails {:5}  off by {:7.2} m  {:.4} m/s",
            clock(app) - kepler.epoch,
            (r.length() - 6_371_000.0) / 1e3,
            turning(app),
            app.world.get::<OnRails>(ship).is_some(),
            dp,
            dv
        );
    }
}

/// A 300 × 3 000 km orbit (Earth's turning frame reaches about 1 000 km): flown by physics
/// in the turning frame, warped on the rails up through the limit to apogee, flown by
/// physics in the fixed frame there, warped back down into the turning frame and flown by
/// physics again. Its inertial state vector stays on the one Kepler ellipse it started on:
/// within 10 m and 1 cm/s over the whole orbit (2 h; it measured 4 m and 4.5 mm/s). Before
/// physics kept fast bodies' velocities in `f64` and the rails took a ship up as of the
/// moment physics left it, it was 16 km and 16 m/s off.
#[test]
fn an_orbit_stays_on_kepler_across_frames_and_rails() {
    let mut app = sim_app();
    let (mu, center, spin) = {
        let s = app.world.resource::<SpaceState>();
        let g = app.world.resource::<Gravity>();
        (s.body("Earth").unwrap().mu, g.frame_pivot, g.frame_spin)
    };
    assert!(turning(&app), "the pad's frame turns with Earth");
    let (rp, ra) = (6_371_000.0 + 300_000.0, 6_371_000.0 + 3_000_000.0);
    let a = 0.5 * (rp + ra);
    let vp = (mu * (2.0 / rp - 1.0 / a)).sqrt();
    // Straight above the pad, moving east against the stars.
    let up = (DVec3::ZERO - center).normalize();
    let p = center + up * rp;
    let east = spin.as_dvec3().cross(up).normalize();
    let world_v = east * vp - spin.as_dvec3().cross(p - center);
    let ship = app
        .world
        .spawn((
            Transform::from_translation(p),
            Velocity {
                linear: world_v.as_vec3(),
                angular: Vec3::ZERO,
            },
            RigidBody::dynamic(),
            Collider::sphere(1.0),
            SimulationFocus::default(),
        ))
        .id();
    app.update();
    let (r0, v0) = inertial(&app, ship);
    let kepler = Conic::new(r0, v0, mu, clock(&app));
    println!(
        "start: {:.1} × {:.1} km, period {:.0} s",
        (kepler.periapsis() - 6_371_000.0) / 1e3,
        (kepler.apoapsis() - 6_371_000.0) / 1e3,
        kepler.period().unwrap()
    );
    let mut miss = Miss::default();
    let alt = |app: &App| inertial(app, ship).0.length() - 6_371_000.0;

    // 1. Physics, real time, turning frame.
    for i in 0..120 * 60 {
        app.update();
        if i % 1_800 == 0 {
            miss.check(&app, ship, &kepler, "physics, turning frame");
        }
    }
    assert!(turning(&app));
    miss.check(&app, ship, &kepler, "physics, turning frame");

    // 2. Time warp on the rails, up through the turning limit to near apogee.
    app.world.resource_mut::<SpaceClock>().warp = 100.0;
    let apogee_at = kepler.epoch + 0.5 * kepler.period().unwrap();
    // (Its first frames on the rails: the hand-over itself.)
    for _ in 0..3 {
        app.update();
        miss.check(&app, ship, &kepler, "rails, first frames");
    }
    while clock(&app) < apogee_at - 200.0 {
        app.update();
    }
    assert!(app.world.get::<OnRails>(ship).is_some(), "on the rails");
    miss.check(&app, ship, &kepler, "rails, high");

    // 3. Physics again, real time, high up: the world has stopped turning.
    app.world.resource_mut::<SpaceClock>().warp = 1.0;
    for i in 0..120 * 60 {
        app.update();
        if i % 1_800 == 0 {
            miss.check(&app, ship, &kepler, "physics, fixed frame");
        }
    }
    assert!(!turning(&app), "fixed frame at {:.0} km", alt(&app) / 1e3);
    assert!(app.world.get::<OnRails>(ship).is_none());
    miss.check(&app, ship, &kepler, "physics, fixed frame");

    // 4. Rails back down into the turning frame.
    app.world.resource_mut::<SpaceClock>().warp = 100.0;
    let perigee_at = kepler.epoch + kepler.period().unwrap();
    while clock(&app) < perigee_at - 300.0 {
        app.update();
    }
    miss.check(&app, ship, &kepler, "rails, low");

    // 5. Physics through perigee, turning frame.
    app.world.resource_mut::<SpaceClock>().warp = 1.0;
    for i in 0..120 * 60 {
        app.update();
        if i % 1_800 == 0 {
            miss.check(&app, ship, &kepler, "physics, turning frame again");
        }
    }
    assert!(turning(&app), "turning again at {:.0} km", alt(&app) / 1e3);
    miss.check(&app, ship, &kepler, "physics, turning frame again");
    println!(
        "worst: {:.2} m, {:.4} m/s",
        miss.position_m, miss.velocity_ms
    );
    if let Ok(dir) = std::env::var("ROCKET_PROOF_DIR") {
        let _ = std::fs::create_dir_all(&dir);
        let csv = String::from("t,phase,altitude_m,rails,miss_m,miss_ms\n") + &miss.rows.join("\n");
        let _ = std::fs::write(format!("{dir}/orbit.csv"), csv + "\n");
    }
    assert!(miss.position_m < 10.0, "{:.2} m", miss.position_m);
    assert!(miss.velocity_ms < 0.01, "{:.4} m/s", miss.velocity_ms);
}
