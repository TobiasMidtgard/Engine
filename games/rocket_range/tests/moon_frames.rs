//! A ship flown by physics down past the Moon or Earth, through the height where the world
//! starts and stops turning with that body, stays on its Kepler hyperbola.

use engine::prelude::*;
use engine::world::physics::{Collider, RigidBody, Velocity};
use engine::world::{Gravity, SimulationFocus};
use engine_space::{Conic, SpaceClock, SpaceFrame, SpaceState};
use rocket_range::sim_app;

fn against(app: &App, e: Entity, body: &str) -> (DVec3, DVec3) {
    let s = app.world.resource::<SpaceState>();
    let g = app.world.resource::<Gravity>();
    let anchor = &s.bodies[s.anchor.unwrap()];
    let moon = s.body(body).unwrap();
    let p = app.world.get::<Transform>(e).unwrap().translation;
    let v = app.world.get::<Velocity>(e).unwrap().linear;
    let r = s.to_inertial(p) - moon.inertial_position;
    let v = s.world_from_inertial.0.inverse() * g.inertial_velocity(p, v)
        + anchor.inertial_velocity
        - moon.inertial_velocity;
    (r, v)
}

#[test]
fn a_pass_low_over_the_moon_stays_on_its_hyperbola_through_the_turning_frame() {
    pass("Moon", 3_000e3, 111e3, 1_000.0, 2_400.0);
}

/// Home from the Moon: the world comes back to turning with Earth (and the launch site's
/// things come back with it) under a ship falling in at 10 km/s.
#[test]
fn a_fall_home_to_earth_stays_on_its_hyperbola_through_the_turning_frame() {
    pass("Earth", 3_000e3, 200e3, 1_000.0, 500.0);
}

/// A sphere on a hyperbola with `vinf` at infinity, started `start` over `body` and coming
/// down to `pe`, flown for `seconds` and checked against Kepler every frame.
fn pass(body: &str, start: f64, pe: f64, vinf: f64, seconds: f64) {
    let mut app = sim_app();
    engine_space::travel_to(&mut app.world, body, 0.0, 0.0, start).unwrap();
    for _ in 0..5 {
        app.update();
    }
    let (mu, radius, moon_p, w) = {
        let s = app.world.resource::<SpaceState>();
        let m = s.body(body).unwrap();
        (m.mu, m.radius_m, m.inertial_position, s.world_from_inertial)
    };
    assert_eq!(s_anchor(&app), body, "anchored on {body} after the trip");
    let rp = radius + pe;
    let a = -mu / (vinf * vinf);
    let e = 1.0 - rp / a;
    let p = a * (1.0 - e * e);
    let r0 = radius + start;
    // True anomaly where r = r0, coming in (negative).
    let nu = -((p / r0 - 1.0) / e).acos();
    let (x, y) = (r0 * nu.cos(), r0 * nu.sin());
    let h = (mu * p).sqrt();
    let (vx, vy) = (-mu / h * nu.sin(), mu / h * (e + nu.cos()));
    let r = DVec3::new(x, 0.0, y);
    let v = DVec3::new(vx, 0.0, vy);
    let t0 = app.world.resource::<SpaceClock>().seconds;
    let conic = Conic::new(r, v, mu, t0);
    println!(
        "hyperbola: pe {:.1} km, e {:.3}",
        (conic.periapsis() - radius) / 1e3,
        conic.eccentricity()
    );
    let (gs, gp) = {
        let g = app.world.resource::<Gravity>();
        (g.frame_spin, g.frame_pivot)
    };
    let anchor_v = {
        let s = app.world.resource::<SpaceState>();
        s.bodies[s.anchor.unwrap()].inertial_velocity
    };
    let moon_v = app
        .world
        .resource::<SpaceState>()
        .body(body)
        .unwrap()
        .inertial_velocity;
    let world_p = w.0 * (moon_p + r) + w.1;
    let world_v = w.0 * (v + moon_v - anchor_v) - gs.as_dvec3().cross(world_p - gp);
    let ship = app
        .world
        .spawn((
            Transform::from_translation(world_p),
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
    let (r1, v1) = against(&app, ship, body);
    let kepler = Conic::new(r1, v1, mu, app.world.resource::<SpaceClock>().seconds);
    let mut worst = (0.0f64, 0.0f64);
    let mut was = app.world.resource::<SpaceFrame>().rotating;
    for i in 0..(seconds * 60.0) as usize {
        app.update();
        let t = app.world.resource::<SpaceClock>().seconds;
        let (r, v) = against(&app, ship, body);
        let (kr, kv) = kepler.state_at(t);
        let (dp, dv) = ((r - kr).length(), (v - kv).length());
        worst = (worst.0.max(dp), worst.1.max(dv));
        let now = app.world.resource::<SpaceFrame>().rotating;
        if now != was || i % 600 == 0 {
            println!(
                "t {:6.0} s  alt {:7.1} km  turning {now:5}  off {:9.1} m {:8.3} m/s",
                t - t0,
                (r.length() - radius) / 1e3,
                dp,
                dv
            );
            was = now;
        }
    }
    println!("worst {:.1} m, {:.3} m/s", worst.0, worst.1);
    assert!(worst.0 < 1_000.0 && worst.1 < 1.0, "off by {worst:?}");
}

fn s_anchor(app: &App) -> String {
    let s = app.world.resource::<SpaceState>();
    s.bodies[s.anchor.unwrap()].name.clone()
}
