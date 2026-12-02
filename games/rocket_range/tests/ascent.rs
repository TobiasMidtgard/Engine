//! Launches flown end to end on Rapier physics and the real-scale Solar System, checked
//! against analytic answers and against a measured flight.

use engine::prelude::*;
use engine_vehicles::rocket::{AscentGuidance, AscentPhase, AscentSample, Rocket, presets};
use rocket_range::{SIM_HZ, sim_app, spawn_on_pad};

const FT: f64 = 0.3048;
const NMI: f64 = 1852.0;

/// Fly an ascent until orbit (or failure) and return the guidance's record.
fn fly(app: &mut App, body: Entity, max_s: f64) -> AscentGuidance {
    let steps = (max_s * SIM_HZ) as usize;
    let wall = std::time::Instant::now();
    for i in 0..steps {
        app.update();
        let g = app.world.get::<AscentGuidance>(body).expect("guidance");
        if i % (30.0 * SIM_HZ) as usize == 0
            && let Some(s) = g.track.last()
        {
            eprintln!(
                "{:?} t {:.0} s: alt {:.1} km, v {:.0} m/s, γ {:.1}°, m {:.0} t ({:.0} s wall)",
                g.phase,
                s.t,
                s.altitude_m / 1e3,
                s.inertial_speed,
                s.flight_path_deg,
                s.mass_kg / 1e3,
                wall.elapsed().as_secs_f64()
            );
        }
        if matches!(g.phase, AscentPhase::Orbit | AscentPhase::Failed) {
            break;
        }
        if g.elapsed_s > 60.0 && g.track.last().is_some_and(|s| s.altitude_m < 2_000.0) {
            eprintln!("came down");
            break;
        }
    }
    // A few seconds for the engines to wind down.
    for _ in 0..(3.0 * SIM_HZ) as usize {
        app.update();
    }
    app.world.get::<AscentGuidance>(body).unwrap().clone()
}

fn row(name: &str, s: &AscentSample) -> String {
    format!(
        "{name:<34} t {:7.1} s  alt {:7.1} km  range {:7.1} km  v {:7.1} m/s  γ {:6.2}°  q {:6.0} Pa  m {:8.0} kg",
        s.t,
        s.altitude_m / 1e3,
        s.downrange_m / 1e3,
        s.inertial_speed,
        s.flight_path_deg,
        s.q_pa,
        s.mass_kg
    )
}

/// Write the flight's track as CSV when `ROCKET_PROOF_DIR` is set (the proof page's charts).
fn save_track(name: &str, g: &AscentGuidance) {
    let Ok(dir) = std::env::var("ROCKET_PROOF_DIR") else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let mut csv = String::from(
        "t,altitude_m,downrange_m,inertial_speed,surface_speed,flight_path_deg,q_pa,mach,mass_kg,thrust_n,axial_g,stage\n",
    );
    for s in &g.track {
        csv += &format!(
            "{:.1},{:.1},{:.1},{:.2},{:.2},{:.3},{:.1},{:.3},{:.0},{:.0},{:.3},{}\n",
            s.t,
            s.altitude_m,
            s.downrange_m,
            s.inertial_speed,
            s.surface_speed,
            s.flight_path_deg,
            s.q_pa,
            s.mach,
            s.mass_kg,
            s.thrust_n,
            s.axial_g,
            s.stage
        );
    }
    std::fs::write(format!("{dir}/{name}_track.csv"), csv).unwrap();
    let mut ev =
        String::from("what,t,altitude_m,downrange_m,inertial_speed,flight_path_deg,q_pa,mass_kg\n");
    for e in &g.events {
        let s = &e.sample;
        ev += &format!(
            "{},{:.2},{:.1},{:.1},{:.2},{:.3},{:.1},{:.0}\n",
            e.what,
            s.t,
            s.altitude_m,
            s.downrange_m,
            s.inertial_speed,
            s.flight_path_deg,
            s.q_pa,
            s.mass_kg
        );
    }
    std::fs::write(format!("{dir}/{name}_events.csv"), ev).unwrap();
}

/// The heavy reference launcher (Saturn V masses and engines) flown by the engine's own
/// guidance from the Cape along Apollo 11's azimuth, against Apollo 11's measured ascent
/// (NASA SP-4029, "Apollo 11 Ascent Phase"; times from liftoff, which came 0.63 s after
/// range zero).
#[test]
fn heavy_reference_flies_apollo_11s_ascent() {
    let mut app = sim_app();
    let body = spawn_on_pad(&mut app, &presets::heavy_reference());
    app.world.entity_mut(body).insert(AscentGuidance {
        handover_gamma_deg: 19.1,
        max_accel_g: 4.0,
        ..AscentGuidance::circular(190_000.0, 72.06)
    });
    let g = fly(&mut app, body, 900.0);
    for e in &g.events {
        println!("{}", row(&e.what, &e.sample));
    }
    save_track("heavy_reference", &g);
    assert_eq!(
        g.phase,
        AscentPhase::Orbit,
        "did not reach orbit: {:#?}",
        g.events
    );

    // First stage burnout (the press that drops it comes half a second later).
    let s1 = &g.event("stage 3").expect("first stage separation").sample;
    let apollo_s1 = (161.63 - 0.63, 35.701 * NMI, 9_068.6 * FT, 19.114);
    println!(
        "first stage: Apollo 11 t {:.1} s, {:.1} km, {:.0} m/s, γ {:.1}°",
        apollo_s1.0,
        apollo_s1.1 / 1e3,
        apollo_s1.2,
        apollo_s1.3
    );
    assert!(
        (s1.t - apollo_s1.0).abs() < 12.0,
        "first stage burned {:.1} s",
        s1.t
    );
    assert!(
        (s1.altitude_m - apollo_s1.1).abs() < 0.12 * apollo_s1.1,
        "first stage out at {:.1} km",
        s1.altitude_m / 1e3
    );
    assert!(
        (s1.inertial_speed - apollo_s1.2).abs() < 0.06 * apollo_s1.2,
        "first stage out at {:.0} m/s",
        s1.inertial_speed
    );

    // Orbit insertion: Apollo 11's S-IVB cut off 698.7 s after liftoff at 191.1 km and
    // 7 791 m/s against the stars.
    let ins = &g.event("orbit insertion").expect("insertion").sample;
    let apollo_ins = (699.33 - 0.63, 103.202 * NMI, 25_561.6 * FT);
    println!(
        "insertion: Apollo 11 t {:.1} s, {:.0} m/s; here t {:.1} s, {:.1} m/s, {:.1} t on board",
        apollo_ins.0,
        apollo_ins.2,
        ins.t,
        ins.inertial_speed,
        ins.mass_kg / 1e3
    );
    // The burn comes out about a minute short: the reference launcher keeps every engine
    // lit, where Saturn V shut its center engines down early on the first and second
    // stages and shifted the second stage's mixture (its thrust fell), so it reached the
    // same speed later. Within 10 %.
    assert!(
        (ins.t - apollo_ins.0).abs() < 0.10 * apollo_ins.0,
        "insertion after {:.1} s",
        ins.t
    );
    assert!(
        (ins.inertial_speed - apollo_ins.2).abs() < 30.0,
        "insertion at {:.1} m/s",
        ins.inertial_speed
    );
    // And the orbit it is in, from the telemetry (against the stars).
    let tel = *app
        .world
        .get::<engine_vehicles::VehicleTelemetry>(body)
        .unwrap();
    println!(
        "orbit {:.1} × {:.1} km",
        tel.periapsis_m / 1e3,
        tel.apoapsis_m / 1e3
    );
    assert!(
        (tel.periapsis_m - 190_000.0).abs() < 8_000.0
            && (tel.apoapsis_m - 190_000.0).abs() < 8_000.0,
        "orbit {:.1} × {:.1} km",
        tel.periapsis_m / 1e3,
        tel.apoapsis_m / 1e3
    );
    let rocket = app.world.get::<Rocket>(body).unwrap();
    println!(
        "left in the third stage: {:.0} kg",
        rocket.telemetry.propellant_kg
    );
}
