//! James Webb from the pad to its orbit round the Sun–Earth L2 point, flown end to end.

use engine::prelude::*;
use engine::world::Gravity;
use engine::world::physics::Velocity;
use engine_space::trip::bodies_at;
use engine_space::{SpaceClock, SpaceState, dir_from_lat_lon};
use engine_vehicles::rocket::{AscentGuidance, AscentPhase};
use rocket_range::mars_trip::TripPlanets;
use rocket_range::webb::{ariane_webb_design, launch_at, launch_t, webb_ascent, webb_launch};
use rocket_range::{SIM_HZ, sim_app, spawn_on_pad};

fn clock(app: &App) -> f64 {
    app.world.resource::<SpaceClock>().seconds
}

/// The ship's state against Earth (inertial axes).
fn earth_state(app: &mut App, ship: Entity, p: &TripPlanets) -> (DVec3, DVec3) {
    let space = app.world.resource::<SpaceState>().clone();
    let gravity = app.world.resource::<Gravity>().clone();
    let tf = *app.world.get::<Transform>(ship).unwrap();
    let vel = *app.world.get::<Velocity>(ship).unwrap();
    let anchor = &space.bodies[space.anchor.unwrap()];
    let r = space.to_inertial(tf.translation);
    let v = space.world_from_inertial.0.inverse()
        * gravity.inertial_velocity(tf.translation, vel.linear)
        + anchor.inertial_velocity;
    let e = space.body(&p.list[p.earth].name).unwrap();
    (r - e.inertial_position, v - e.inertial_velocity)
}

#[test]
#[ignore = "flies the Ariane 5 ECA's climb onto the path out (a minute): cargo test --release -p rocket_range --test webb_trip ascent -- --ignored --nocapture"]
fn ascent_onto_the_path_out() {
    let mut app = sim_app();
    let launch = std::env::var("WEBB_LAUNCH_H")
        .ok()
        .and_then(|h| h.parse::<f64>().ok())
        .map_or(launch_t(), |h| launch_t() - 12.333 * 3_600.0 + h * 3_600.0);
    app.world.resource_mut::<SpaceClock>().seconds = launch;
    app.update();
    let p = TripPlanets::from_world(&mut app.world).expect("planets");
    let plan = webb_launch(&p);
    println!("plan {plan:?}");
    let env = |k: &str| std::env::var(k).ok().and_then(|s| s.parse::<f64>().ok());
    let apo = env("WEBB_APO").unwrap_or(plan.map_or(1.3e9, |l| l.apoapsis_m));
    for st in engine_vehicles::rocket::stage_stats(&ariane_webb_design(), 9.81, 0.0) {
        println!(
            "  stage {} {:.0} t -> {:.0} t, {:.0} s, {:.0} kN, dv vac {:.0}, twr {:.2}-{:.2}",
            st.stage,
            st.mass_start_kg / 1e3,
            st.mass_end_kg / 1e3,
            st.burn_time_s,
            st.thrust_n / 1e3,
            st.delta_v_vac_mps,
            st.twr_start,
            st.twr_end
        );
    }
    let ship = spawn_on_pad(&mut app, &ariane_webb_design());
    let az = env("WEBB_AZ").unwrap_or(plan.map_or(90.0, |l| l.azimuth_deg));
    let mut g = webb_ascent(apo, az);
    if let Some(x) = env("WEBB_CUT") {
        g.cutoff_m = x;
    }
    if let Some(x) = env("WEBB_GAMMA") {
        g.handover_gamma_deg = x as f32;
    }
    app.world.entity_mut(ship).insert(g);
    let t0 = clock(&app);
    let mut seen = 0;
    let mut traced = 0;
    for _ in 0..(2_000.0 * SIM_HZ) as usize {
        app.update();
        let g = app.world.get::<AscentGuidance>(ship).unwrap();
        for e in &g.events[seen..] {
            println!(
                "  L+{:6.1} s {:<36} {:7.1} km {:6.0} m/s  {:5.2} g  stage {}",
                e.sample.t,
                e.what,
                e.sample.altitude_m / 1e3,
                e.sample.inertial_speed,
                e.sample.axial_g,
                e.sample.stage
            );
        }
        seen = g.events.len();
        if std::env::var("WEBB_TRACE").is_ok()
            && g.track.len().is_multiple_of(20)
            && g.track.len() != traced
            && let Some(sm) = g.track.last()
        {
            traced = g.track.len();
            println!(
                "    t {:5.0} alt {:6.1} km v {:5.0} fpa {:5.1} steer a {:+.3} b {:+.5} tgo {:4.0} conv {} miss {:?}",
                sm.t,
                sm.altitude_m / 1e3,
                sm.inertial_speed,
                sm.flight_path_deg,
                g.steering.a,
                g.steering.b,
                g.steering.t_go,
                g.steering.converged,
                g.steering.miss
            );
        }
        if matches!(g.phase, AscentPhase::Orbit | AscentPhase::Failed) {
            println!("phase {:?} at L+{:.0} s", g.phase, clock(&app) - t0);
            break;
        }
    }
    let (r, v) = earth_state(&mut app, ship, &p);
    let e = p.earth;
    let mu = p.list[e].mu;
    let c = engine_space::Conic::new(r, v, mu, clock(&app));
    let turn = bodies_at(&p.list, t0)[e].orientation;
    let up = turn * dir_from_lat_lon(rocket_range::PAD_LAT_DEG, rocket_range::PAD_LON_DEG);
    println!(
        "cut-off L+{:.0} s: {:.1} km up, {:.1} m/s, perigee {:.1} km, apogee {:.0} km, \
         {:.2}° round from the pad, climbing {:.3}°",
        clock(&app) - t0,
        (r.length() - p.list[e].radius_m) / 1e3,
        v.length(),
        (c.periapsis() - p.list[e].radius_m) / 1e3,
        (c.apoapsis() - p.list[e].radius_m) / 1e3,
        up.angle_between(r).to_degrees(),
        (r.normalize().dot(v.normalize())).asin().to_degrees()
    );
    // The path's lowest point (passed in the burn): its angle from the pad, its time.
    let t = clock(&app);
    let rl = r.length();
    let ev = ((v.length_squared() - mu / rl) * r - r.dot(v) * v) / mu;
    let ecc = ev.length();
    let a = -mu / (2.0 * (0.5 * v.length_squared() - mu / rl));
    let nu = (ev.dot(r) / (ecc * rl)).clamp(-1.0, 1.0).acos();
    let ea = 2.0 * (((1.0 - ecc) / (1.0 + ecc)).sqrt() * (0.5 * nu).tan()).atan();
    let since = (ea - ecc * ea.sin()) / (mu / a.powi(3)).sqrt();
    println!(
        "lowest point: {:.3}° from the pad, L+{:.1} s, {:.1} km up, {:.2} m/s",
        up.angle_between(ev).to_degrees(),
        t - since - t0,
        (c.periapsis() - p.list[e].radius_m) / 1e3,
        (mu * (2.0 / c.periapsis() - 1.0 / a)).sqrt()
    );
    let r = app
        .world
        .get::<engine_vehicles::rocket::Rocket>(ship)
        .unwrap();
    println!(
        "left: {:.0} kg propellant, {:.0} kg",
        r.telemetry.propellant_kg, r.telemetry.mass_kg
    );
}

#[test]
#[ignore = "plans liftoffs round the clock on Webb's day (a minute): cargo test --release -p rocket_range --test webb_trip launch_hours -- --ignored --nocapture"]
fn launch_hours() {
    let mut app = sim_app();
    app.world.resource_mut::<SpaceClock>().seconds = launch_t();
    app.update();
    let p = TripPlanets::from_world(&mut app.world).expect("planets");
    let day0 = launch_t() - 12.333 * 3_600.0;
    for (k, az) in (0..24).flat_map(|k| rocket_range::webb::AZIMUTHS_DEG.map(|a| (k, a))) {
        let at = day0 + 3_600.0 * k as f64;
        match launch_at(&p, at, 1.4e9, az) {
            Some(l) => println!(
                "{k:02} h UTC az {az:3.0}: arrive {:4.1} d, across {:7.0} km, out {:7.0} km, fill {:.2}",
                l.arrive_days,
                l.y_max / 1e3,
                l.z_max / 1e3,
                l.fill()
            ),
            None => println!("{k:02} h UTC az {az:3.0}: no balance"),
        }
    }
    println!("chosen: {:?}", webb_launch(&p));
}

#[test]
#[ignore = "flies Webb from the pad to its orbit round L2 and on to the first pictures (minutes): cargo test --release -p rocket_range --test webb_trip flies -- --ignored --nocapture"]
fn webb_flies_from_the_pad_to_its_orbit_round_l2() {
    use rocket_range::webb::{WebbAfterOrbit, WebbPhase, WebbPlugin, WebbTrip};
    let wall = std::time::Instant::now();
    let mut app = sim_app();
    app.add_plugins(WebbPlugin);
    app.world.resource_mut::<SpaceClock>().seconds = launch_t() - 3.0 * 3_600.0;
    app.update();
    let p = TripPlanets::from_world(&mut app.world).expect("planets");
    let plan = webb_launch(&p).expect("a launch");
    println!(
        "launch {:+.0} min from Webb's 12:20 UTC toward {:.0}°, apoapsis target {:.0} km, \
         arrive ~{:.0} d, orbit ±{:.0} km across, ±{:.0} km out of the ecliptic (planned)",
        (plan.launch - launch_t()) / 60.0,
        plan.azimuth_deg,
        plan.apoapsis_m / 1e3,
        plan.arrive_days,
        plan.y_max / 1e3,
        plan.z_max / 1e3
    );
    app.world.resource_mut::<SpaceClock>().seconds = plan.launch;
    app.update();
    let ship = spawn_on_pad(&mut app, &ariane_webb_design());
    app.world.entity_mut(ship).insert((
        webb_ascent(plan.apoapsis_m, plan.azimuth_deg),
        WebbAfterOrbit {
            launch_t: plan.launch,
        },
    ));
    let mut events_seen = 0;
    let mut ascent = format!(
        "what,t,altitude_m,speed_ms\nlaunch from 12:20 UTC,{:.0},0,0\nazimuth,{:.1},0,0\n",
        plan.launch - launch_t(),
        plan.azimuth_deg
    );
    for _ in 0..(2_000.0 * SIM_HZ) as usize {
        app.update();
        let Some(g) = app.world.get::<AscentGuidance>(ship) else {
            break;
        };
        for e in &g.events[events_seen..] {
            ascent += &format!(
                "{},{:.1},{:.0},{:.0}\n",
                e.what, e.sample.t, e.sample.altitude_m, e.sample.inertial_speed
            );
            println!(
                "  L+{:6.1} s {:<36} {:7.1} km {:6.0} m/s  {:5.2} g",
                e.sample.t,
                e.what,
                e.sample.altitude_m / 1e3,
                e.sample.inertial_speed,
                e.sample.axial_g
            );
        }
        events_seen = g.events.len();
        if matches!(g.phase, AscentPhase::Orbit | AscentPhase::Failed) {
            write_proof_file("webb_ascent.csv", &ascent);
            assert_eq!(g.phase, AscentPhase::Orbit, "not onto the path out");
            break;
        }
    }
    let mut seen = 0;
    let mut frames = 0u64;
    loop {
        app.update();
        frames += 1;
        let Some(m) = app.world.get::<WebbTrip>(ship) else {
            if frames > 600 {
                panic!("no trip");
            }
            continue;
        };
        for n in &m.notes[seen..] {
            println!("{n}   ({:.0} s wall)", wall.elapsed().as_secs_f64());
        }
        seen = m.notes.len();
        if frames.is_multiple_of(100_000) {
            let c = app.world.resource::<SpaceClock>();
            println!(
                "  heartbeat: L+{:.3} d, warp {}, {:?}, {:.0} km from Earth",
                (c.seconds - plan.launch) / 86_400.0,
                c.warp,
                m.phase,
                m.from_earth_m / 1e3
            );
        }
        if matches!(m.phase, WebbPhase::Done | WebbPhase::Failed) || frames > 3_000_000 {
            break;
        }
    }
    let m = app.world.get::<WebbTrip>(ship).unwrap().clone();
    println!(
        "{:.0} s wall, {frames} frames",
        wall.elapsed().as_secs_f64()
    );
    write_proof(&m);
    assert_eq!(m.phase, WebbPhase::Done, "the trip did not finish");
    let mcc1a = m
        .planned
        .iter()
        .find(|b| b.name == "MCC-1a")
        .expect("MCC-1a");
    assert!(
        (5.0..40.0).contains(&mcc1a.planned_ms),
        "MCC-1a {}",
        mcc1a.planned_ms
    );
    for b in &m.planned {
        assert!(
            b.waived || b.planned_ms > 0.0,
            "{} pushes toward the Sun",
            b.name
        );
        // Every burn flies what was planned (an overflown MCC-2 once threw the orbit off).
        assert!(
            b.waived || (b.flown_ms - b.planned_ms).abs() < 0.01,
            "{b:?}"
        );
    }
    // Station-keeping holds the orbit: no turn needs a push toward the Sun to stay.
    let sk_waived = m.station_keeping().filter(|b| b.waived).count();
    assert!(sk_waived <= 1, "{sk_waived} station-keeping burns waived");
    let sk: f64 = m.station_keeping().map(|b| b.flown_ms).sum();
    let years = (m.track.last().unwrap().0 - m.launch_t - 30.0 * 86_400.0) / (365.25 * 86_400.0);
    assert!(
        sk / years < 3.0,
        "station-keeping {sk} m/s over {years} years"
    );
    // Inside Webb's limits, with a little room for the rails' rounding.
    use rocket_range::webb::{HALO_LIMIT_Y_M, HALO_LIMIT_Z_M};
    assert!(
        m.reach.y_max > 100e6 && m.reach.y_max < 1.02 * HALO_LIMIT_Y_M,
        "{:?}",
        m.reach
    );
    assert!(m.reach.z_max < 1.02 * HALO_LIMIT_Z_M, "{:?}", m.reach);
    assert!(
        m.reach.x_min > -0.7e9 && m.reach.x_max < 0.7e9,
        "{:?}",
        m.reach
    );
}

/// Where the rocketry page's numbers go (target/proof, or `ROCKET_PROOF_DIR`).
fn proof_dir() -> std::path::PathBuf {
    std::env::var("ROCKET_PROOF_DIR").map_or_else(
        |_| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/proof"),
        std::path::PathBuf::from,
    )
}

fn write_proof_file(name: &str, text: &str) {
    let dir = proof_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(name), text);
}

/// The run's numbers for the rocketry page (target/proof/webb_*).
fn write_proof(m: &rocket_range::webb::WebbTrip) {
    use std::fmt::Write;
    let dir = proof_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut tr = String::from("t,x,y,z,sx,sy,sz\n");
    for (t, r, s) in &m.track {
        let _ = writeln!(
            tr,
            "{:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{:.0}",
            t - m.launch_t,
            r.x,
            r.y,
            r.z,
            s.x,
            s.y,
            s.z
        );
    }
    let _ = std::fs::write(dir.join("webb_track.csv"), tr);
    let mut b = String::from("name,t,planned_ms,flown_ms,sun_deg,webb_ms,waived\n");
    for r in &m.planned {
        let _ = writeln!(
            b,
            "{},{:.0},{:.4},{:.4},{:.1},{:.2},{}",
            r.name,
            r.t - m.launch_t,
            r.planned_ms,
            r.flown_ms,
            r.sun_deg,
            r.webb_ms,
            r.waived
        );
    }
    let _ = std::fs::write(dir.join("webb_burns.csv"), b);
    let mut sum = String::from("key,value\n");
    let x = m.reach;
    for (k, v) in [
        ("reach_x_min_m", x.x_min),
        ("reach_x_max_m", x.x_max),
        ("reach_y_max_m", x.y_max),
        ("reach_z_max_m", x.z_max),
        ("farthest_m", m.farthest_m),
    ] {
        let _ = writeln!(sum, "{k},{v:.0}");
    }
    for (w, t) in &m.marks {
        let _ = writeln!(sum, "mark {w},{:.1}", t - m.launch_t);
    }
    let _ = std::fs::write(dir.join("webb_summary.csv"), sum);
    let _ = std::fs::write(dir.join("webb_notes.txt"), m.notes.join("\n"));
}
