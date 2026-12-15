//! Juno from the Cape to Jupiter orbit, flown end to end: the Atlas V 551 launched on
//! 5 August 2011 at 16:25 UTC by its own ascent guidance into the parking orbit, then
//! [`JunoTrip`]: the Centaur's second burn, separation and the solar wings, two deep space
//! burns a year out, the Earth flyby two years after launch, corrections on the way, the
//! orbit insertion at Jupiter and the first orbit to perijove 1. Checked against Juno's own
//! flight.

use engine::prelude::*;
use engine_space::SpaceClock;
use engine_vehicles::rocket::{AscentGuidance, AscentPhase, Rocket};
use rocket_range::juno::{
    JunoAfterOrbit, JunoPhase, JunoPlugin, JunoTrip, atlas_juno_design, flight, juno_ascent,
    juno_launch, launch_t,
};
use rocket_range::mars_trip::TripPlanets;
use rocket_range::{SIM_HZ, sim_app, spawn_on_pad};

fn clock(app: &App) -> f64 {
    app.world.resource::<SpaceClock>().seconds
}

#[test]
#[ignore = "flies Juno from the pad to Jupiter orbit (minutes): cargo test --release -p rocket_range --test juno_trip -- --ignored --nocapture"]
fn juno_flies_from_the_cape_to_jupiter_orbit() {
    let wall = std::time::Instant::now();
    let mut app = sim_app();
    app.add_plugins(JunoPlugin);
    let launch = launch_t();
    app.world.resource_mut::<SpaceClock>().seconds = launch;
    app.update();
    let p = TripPlanets::from_world(&mut app.world).expect("planets");
    let (_, azimuth, plan) = juno_launch(&p).expect("a launch");
    println!("launch azimuth {azimuth:.2}°, C3 {:.2}", plan.c3());

    let ship = spawn_on_pad(&mut app, &atlas_juno_design());
    app.world
        .entity_mut(ship)
        .insert((juno_ascent(azimuth), JunoAfterOrbit { launch_t: launch }));
    let mut events_seen = 0;
    for _ in 0..(1_200.0 * SIM_HZ) as usize {
        app.update();
        let Some(g) = app.world.get::<AscentGuidance>(ship) else {
            break;
        };
        for e in &g.events[events_seen..] {
            println!(
                "  L+{:6.1} s {:<28} {:7.1} km {:6.0} m/s  {:5.2} g  stage {}",
                e.sample.t,
                e.what,
                e.sample.altitude_m / 1e3,
                e.sample.inertial_speed,
                e.sample.axial_g,
                e.sample.stage
            );
        }
        events_seen = g.events.len();
        if matches!(g.phase, AscentPhase::Orbit | AscentPhase::Failed) {
            assert_eq!(g.phase, AscentPhase::Orbit, "no parking orbit");
            break;
        }
    }
    println!(
        "parking orbit at L+{:.0} s ({:.0} s wall)",
        clock(&app) - launch,
        wall.elapsed().as_secs_f64()
    );

    let mut seen = 0;
    let mut frames = 0u64;
    let give_up = launch + 5.2 * 365.25 * 86_400.0;
    loop {
        app.update();
        frames += 1;
        let Some(m) = app.world.get::<JunoTrip>(ship) else {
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
                "  heartbeat: L+{:.3} d, warp {}, {:?}, next {:.3} d",
                (c.seconds - launch) / 86_400.0,
                c.warp,
                m.phase,
                (m.next_at - launch) / 86_400.0
            );
        }
        if frames.is_multiple_of(7_200)
            && let Some(b) = m.burn_progress()
        {
            let r = app.world.get::<Rocket>(ship).unwrap();
            println!(
                "  {}: {:.2} m/s flown, {:.2} left, thrust {:.0} N, mass {:.0} kg",
                b.name,
                b.flown_dv,
                b.left_ms,
                r.telemetry.thrust_n + r.telemetry.rcs_push_n,
                r.telemetry.mass_kg
            );
        }
        if matches!(m.phase, JunoPhase::Done | JunoPhase::Failed)
            || clock(&app) > give_up
            || frames > 4_000_000
        {
            break;
        }
    }
    let m = app.world.get::<JunoTrip>(ship).unwrap().clone();
    println!(
        "{:.0} s wall, {frames} frames",
        wall.elapsed().as_secs_f64()
    );
    write_proof(&m);
    assert_eq!(m.phase, JunoPhase::Done, "the trip did not finish");
    let dsm: f64 = ["DSM-1", "DSM-2"]
        .iter()
        .filter_map(|n| m.burn(n))
        .map(|b| b.flown_dv)
        .sum();
    assert!((600.0..900.0).contains(&dsm), "deep space burns {dsm}");
    let f = m.flyby.expect("an Earth flyby");
    assert!(
        (200e3..2_500e3).contains(&f.low.height_m),
        "flyby {}",
        f.low.height_m
    );
    let joi = m.burn("JOI").expect("JOI");
    assert!(
        (joi.flown_dv - flight::JOI_MS).abs() < 120.0,
        "JOI {}",
        joi.flown_dv
    );
    let o = m.orbit.expect("an orbit");
    assert!((o.period_days - flight::CAPTURE_DAYS).abs() < 2.0, "{o:?}");
    assert!((o.inclination_deg - 90.0).abs() < 15.0, "{o:?}");
    assert!(m.perijoves.len() >= 2);
    // Perijove 0 where Juno's was, about 4 200 km over the cloud tops.
    let pj0 = m.perijoves[0];
    assert!(
        (pj0.r_m - flight::PERIJOVE_R_M).abs() < 2_000e3,
        "perijove {}",
        pj0.r_m
    );
    // The flyby aimed by the way on: the corrections after it small (Juno's were too).
    let after: f64 = m
        .corrections
        .iter()
        .filter(|c| !c.waived && c.t > f.low.t)
        .map(|c| c.planned_ms)
        .sum();
    assert!(after < 30.0, "corrections after the flyby {after} m/s");
}

/// The run's numbers for the rocketry page (target/proof/juno_*).
fn write_proof(m: &JunoTrip) {
    use std::fmt::Write;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/proof");
    let _ = std::fs::create_dir_all(&dir);
    let mut tr = String::from("t,x,y,z,ex,ey,ez,jx,jy,jz\n");
    for (t, ship, earth, jupiter) in &m.track {
        let _ = writeln!(
            tr,
            "{:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{:.0}",
            t - m.launch_t,
            ship.x,
            ship.y,
            ship.z,
            earth.x,
            earth.y,
            earth.z,
            jupiter.x,
            jupiter.y,
            jupiter.z
        );
    }
    let _ = std::fs::write(dir.join("juno_track.csv"), tr);
    let mut b = String::from("name,ignite,cutoff,planned_dv,flown_dv,left_ms\n");
    for r in &m.burns {
        let _ = writeln!(
            b,
            "{},{:.1},{:.1},{:.4},{:.4},{:.4}",
            r.name,
            r.ignite - m.launch_t,
            r.cutoff - m.launch_t,
            r.planned_dv,
            r.flown_dv,
            r.left_ms
        );
    }
    let _ = std::fs::write(dir.join("juno_burns.csv"), b);
    let mut c = String::from("name,t,planned_ms,waived,miss0,miss1,miss2\n");
    for k in &m.corrections {
        let _ = writeln!(
            c,
            "{},{:.0},{:.4},{},{:.0},{:.0},{:.0}",
            k.name,
            k.t - m.launch_t,
            k.planned_ms,
            k.waived,
            k.miss_before[0],
            k.miss_before[1],
            k.miss_before[2]
        );
    }
    let _ = std::fs::write(dir.join("juno_corrections.csv"), c);
    let mut sum = String::from("key,value\n");
    if let Some(p) = m.plan {
        let _ = writeln!(sum, "c3,{:.4}", p.c3());
        let _ = writeln!(sum, "plan_dsm_ms,{:.1}", p.dsm_ms);
    }
    if let Some(f) = m.flyby {
        for (k, v) in [
            ("flyby_t", f.low.t - m.launch_t),
            ("flyby_height_m", f.low.height_m),
            ("flyby_speed", f.low.speed),
            ("flyby_lat_deg", f.low.lat_deg),
            ("flyby_sun_in", f.sun_speed_in),
            ("flyby_sun_out", f.sun_speed_out),
            ("flyby_gain_ms", f.gain_ms),
            ("flyby_shadow_min", f.shadow_min),
        ] {
            let _ = writeln!(sum, "{k},{v:.4}");
        }
    }
    for (i, l) in m.perijoves.iter().enumerate() {
        let _ = writeln!(sum, "pj{i}_t,{:.1}", l.t - m.launch_t);
        let _ = writeln!(sum, "pj{i}_r_m,{:.0}", l.r_m);
        let _ = writeln!(sum, "pj{i}_speed,{:.1}", l.speed);
        let _ = writeln!(sum, "pj{i}_lat_deg,{:.2}", l.lat_deg);
    }
    if let Some(o) = m.orbit {
        let _ = writeln!(sum, "period_days,{:.3}", o.period_days);
        let _ = writeln!(sum, "apojove_r_m,{:.0}", o.apojove_r_m);
        let _ = writeln!(sum, "inclination_deg,{:.2}", o.inclination_deg);
    }
    let _ = writeln!(sum, "travelled_m,{:.0}", m.travelled_m);
    for (w, t) in &m.marks {
        let _ = writeln!(sum, "mark {w},{:.1}", t - m.launch_t);
    }
    let _ = std::fs::write(dir.join("juno_summary.csv"), sum);
    let _ = std::fs::write(dir.join("juno_notes.txt"), m.notes.join("\n"));
}
