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
