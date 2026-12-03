//! Designs from the vehicle creator (`engine_vehicles::craft`) drive and fly through the
//! vehicle module on the stand-in solver: the coupe accelerates and stays upright, the airship
//! holds its height on its gas, the propeller plane takes off.

mod support;

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_vehicles::craft::{self, presets};
use support::*;

fn app() -> App {
    let mut app = vehicle_app();
    calm(&mut app);
    ground(&mut app, DVec3::ZERO, 3_000.0, "concrete");
    app
}

/// Spawn a preset standing on the ground (its lowest point at y = 0), `up` metres higher.
fn spawn_preset(app: &mut App, name: &str, up: f64) -> Entity {
    let design = presets::by_name(name).expect(name);
    let (lo, _) = craft::resolve::bounds(&craft::resolve(&design));
    let t = Transform::from_translation(DVec3::new(0.0, -lo.y as f64 + 0.05 + up, 0.0));
    spawn_with(app, |c| craft::compile::spawn(c, &design, t))
}

fn height(app: &App, e: Entity) -> f64 {
    transform(app, e).translation.y
}

fn up_axis(app: &App, e: Entity) -> Vec3 {
    transform(app, e).rotation * Vec3::Y
}

#[test]
fn coupe_accelerates_and_stays_upright() {
    let mut app = app();
    let car = spawn_preset(&mut app, "coupe", 0.0);
    run_for(&mut app, 1.0);
    let settled = height(&app, car);
    controls(&mut app, car, |c| c.throttle = 1.0);
    run_for(&mut app, 6.0);
    let v = velocity(&app, car).linear;
    println!(
        "coupe: {:.1} m/s after 6 s, height {settled:.2} m",
        v.length()
    );
    assert!(
        v.length() > 15.0,
        "coupe only reached {:.1} m/s",
        v.length()
    );
    assert!(v.z < 0.0, "drives forward (−Z), not {v:?}");
    assert!(up_axis(&app, car).y > 0.95, "stays upright");
    assert!(
        (height(&app, car) - settled).abs() < 0.3,
        "stays on its wheels"
    );
}

#[test]
fn airship_holds_its_height() {
    let mut app = app();
    let ship = spawn_preset(&mut app, "airship", 60.0);
    let start = height(&app, ship);
    run_for(&mut app, 20.0);
    let drift = height(&app, ship) - start;
    println!("airship: drifted {drift:+.2} m in 20 s");
    assert!(drift.abs() < 6.0, "airship drifted {drift:+.2} m in 20 s");
    assert!(up_axis(&app, ship).y > 0.97, "stays level");
}

#[test]
fn prop_plane_takes_off() {
    let mut app = app();
    let plane = spawn_preset(&mut app, "prop_plane", 0.0);
    run_for(&mut app, 1.0);
    let ground_h = height(&app, plane);
    controls(&mut app, plane, |c| c.throttle = 1.0);
    let mut rotated = false;
    let mut n = 0;
    let took_off = run_until(&mut app, 60.0, |app| {
        let v = velocity(app, plane).linear.length();
        n += 1;
        if n % 300 == 0 {
            let fwd = transform(app, plane).rotation * Vec3::NEG_Z;
            println!(
                "t {:.0} v {v:.1} h {:.2} nose {:.1} deg",
                n as f32 / 60.0,
                height(app, plane) - ground_h,
                fwd.y.asin().to_degrees()
            );
        }
        if v > 30.0 && !rotated {
            rotated = true;
        }
        if rotated {
            controls(app, plane, |c| c.pitch = 0.5);
        }
        height(app, plane) - ground_h > 15.0
    });
    let v = velocity(&app, plane).linear.length();
    println!("prop plane: {took_off:?} s to 15 m, {v:.1} m/s");
    assert!(took_off.is_some(), "never climbed 15 m (at {v:.1} m/s)");
    // Stick right rolls right: the right wing (+X) drops.
    controls(&mut app, plane, |c| {
        c.pitch = 0.1;
        c.steer = 0.6;
    });
    run_for(&mut app, 1.5);
    let right = transform(&app, plane).rotation * Vec3::X;
    println!(
        "prop plane: right wing at {:.1} deg after 1.5 s of right stick",
        right.y.asin().to_degrees()
    );
    assert!(
        right.y < -0.1,
        "right stick rolled the wrong way: right wing {right:?}"
    );
}

/// The airliner, with its cabin load, still takes off on a runway's length and climbs out
/// with the nose held about 8 degrees up.
#[test]
fn twin_jet_takes_off() {
    let mut app = app();
    let jet = spawn_preset(&mut app, "twin_jet", 0.0);
    run_for(&mut app, 1.0);
    let start = transform(&app, jet).translation;
    let ground_h = height(&app, jet);
    controls(&mut app, jet, |c| c.throttle = 1.0);
    let mut rotated = false;
    let mut n = 0;
    let took_off = run_until(&mut app, 90.0, |app| {
        let v = velocity(app, jet).linear.length();
        let tf = transform(app, jet);
        let nose = (tf.rotation * Vec3::NEG_Z).y.asin().to_degrees();
        n += 1;
        if n % 600 == 0 {
            println!(
                "t {:.0} v {v:.1} h {:.2} nose {nose:.1} deg",
                n as f32 / 60.0,
                height(app, jet) - ground_h
            );
        }
        rotated |= v > 70.0;
        if rotated {
            controls(app, jet, |c| {
                c.pitch = ((8.0 - nose) * 0.15).clamp(-0.5, 1.0)
            });
        }
        height(app, jet) - ground_h > 30.0
    });
    let tf = transform(&app, jet);
    let run = (tf.translation - start).length();
    let v = velocity(&app, jet).linear.length();
    println!("twin jet: {took_off:?} s to 30 m, {v:.1} m/s, {run:.0} m from brake release");
    assert!(took_off.is_some(), "never climbed 30 m (at {v:.1} m/s)");
    assert!(run < 2_600.0, "needed {run:.0} m to climb 30 m");
}

#[test]
fn airship_climbs_when_it_drops_ballast() {
    let mut app = app();
    let ship = spawn_preset(&mut app, "airship", 60.0);
    run_for(&mut app, 1.0);
    let start = height(&app, ship);
    controls(&mut app, ship, |c| c.lift = 1.0);
    run_for(&mut app, 8.0);
    controls(&mut app, ship, |c| c.lift = 0.0);
    run_for(&mut app, 8.0);
    let climb = height(&app, ship) - start;
    println!("airship: climbed {climb:+.1} m after dropping ballast");
    assert!(climb > 3.0, "only climbed {climb:+.1} m");
    assert!(up_axis(&app, ship).y > 0.95, "stays level");
}

#[test]
fn heavy_launcher_lifts_off_and_drops_its_boosters() {
    let mut app = app();
    let rocket = spawn_preset(&mut app, "heavy_launcher", 0.0);
    run_for(&mut app, 1.0);
    let pad = height(&app, rocket);
    let stage = |app: &mut App| {
        app.world
            .get_mut::<engine_vehicles::rocket::Rocket>(rocket)
            .expect("flies as a rocket")
            .stage();
    };
    controls(&mut app, rocket, |c| c.throttle = 1.0);
    stage(&mut app);
    run_for(&mut app, 20.0);
    let climb = height(&app, rocket) - pad;
    let t = app
        .world
        .get::<engine_vehicles::rocket::Rocket>(rocket)
        .unwrap()
        .telemetry;
    println!(
        "heavy launcher: {climb:.0} m up after 20 s, TWR {:.2}, {:.0} t",
        t.twr,
        t.mass_kg / 1e3
    );
    assert!(climb > 300.0, "only climbed {climb:.0} m in 20 s");
    assert!(up_axis(&app, rocket).y > 0.9, "flies upright");
    // Press on until the solid boosters fall away as bodies of their own.
    let bodies = |app: &mut App| {
        let mut q = app.world.query::<&engine_vehicles::rocket::Rocket>();
        q.iter(&app.world).count()
    };
    let before = bodies(&mut app);
    for _ in 0..3 {
        if bodies(&mut app) > before {
            break;
        }
        stage(&mut app);
        run_for(&mut app, 2.0);
    }
    let after = {
        let mut q = app.world.query::<&engine_world::physics::RigidBody>();
        q.iter(&app.world).count()
    };
    println!("heavy launcher: {after} bodies after staging");
    // The ground, the core and both boosters.
    assert!(after >= 4, "boosters did not separate ({after} bodies)");
}

#[test]
fn jet_fighter_takes_off_short_and_climbs_steeply() {
    let mut app = app();
    let jet = spawn_preset(&mut app, "jet_fighter", 0.0);
    run_for(&mut app, 1.0);
    let start = transform(&app, jet).translation;
    let ground_h = height(&app, jet);
    controls(&mut app, jet, |c| c.throttle = 1.0);
    let mut rotated = false;
    let mut n = 0;
    let took_off = run_until(&mut app, 60.0, |app| {
        let v = velocity(app, jet).linear.length();
        let tf = transform(app, jet);
        let nose = (tf.rotation * Vec3::NEG_Z).y.asin().to_degrees();
        n += 1;
        if n % 120 == 0 {
            println!(
                "t {:.0} v {v:.1} h {:.2} nose {nose:.1} deg",
                n as f32 / 60.0,
                height(app, jet) - ground_h
            );
        }
        rotated |= v > 75.0;
        if rotated {
            controls(app, jet, |c| {
                c.pitch = ((12.0 - nose) * 0.12).clamp(-0.5, 1.0)
            });
        }
        height(app, jet) - ground_h > 60.0
    });
    let tf = transform(&app, jet);
    let run = (tf.translation - start).length();
    let v = velocity(&app, jet).linear.length();
    let up = up_axis(&app, jet);
    println!("jet fighter: {took_off:?} s to 60 m, {v:.1} m/s, {run:.0} m from brake release");
    assert!(took_off.is_some(), "never climbed 60 m (at {v:.1} m/s)");
    assert!(run < 2_000.0, "needed {run:.0} m to climb 60 m");
    assert!(up.y > 0.9, "not upright: {up}");
}
