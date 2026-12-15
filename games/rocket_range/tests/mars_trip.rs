//! Curiosity from the Cape to Gale crater, flown end to end: the Atlas V 541 launched on
//! 26 November 2011 at 15:02 UTC by its own ascent guidance into a 165 × 324 km parking
//! orbit, then [`MarsTrip`]: the Centaur's second burn out of Earth's reach, the spacecraft
//! let go, eight months round the Sun on the rails (Sun, Earth and Mars all pulling) with
//! the trajectory corrections planned on the predicted path, the cruise stage and the cruise
//! balance masses thrown off in the last ten minutes, and the landing from the entry
//! interface ([`MarsLanding`], round 8's). Checked against MSL's own flight.

use engine::prelude::*;
use engine_space::SpaceClock;
use engine_vehicles::rocket::{AscentGuidance, AscentPhase, Rocket};
use rocket_range::entry::EntryPlugin;
use rocket_range::mars::{MarsLanding, MarsPlugin, PlainPlugin, msl};
use rocket_range::mars_trip::{
    MarsAfterOrbit, MarsTrip, MarsTripPlugin, TripPhase, TripPlanets, atlas_ascent,
    atlas_msl_design, clock_at, flight, launch_azimuth, ready_launcher, transfer,
};
use rocket_range::{PAD_LAT_DEG, PAD_LON_DEG, SIM_HZ, SeaLevel, sim_app, spawn_on_pad};

fn clock(app: &App) -> f64 {
    app.world.resource::<SpaceClock>().seconds
}

#[test]
#[ignore = "flies MSL from the pad to Gale crater (minutes): cargo test --release -p rocket_range --test mars_trip -- --ignored --nocapture"]
fn curiosity_flies_from_the_cape_to_gale_crater() {
    let wall = std::time::Instant::now();
    let mut app = sim_app();
    app.add_plugins((MarsTripPlugin, EntryPlugin, MarsPlugin, PlainPlugin));
    let (y, mo, d, h, mi) = flight::LAUNCH_UTC;
    let launch = clock_at(y, mo, d, h, mi, 0.0);
    app.world.resource_mut::<SpaceClock>().seconds = launch;
    app.update();
    let p = TripPlanets::from_world(&mut app.world).expect("planets");
    let (y, mo, d, h, mi, s) = flight::EI_UTC;
    let ei = clock_at(y, mo, d, h, mi, s);
    let tr = transfer(&p.list, p.earth, p.mars, launch + flight::MES2_S, ei).expect("transfer");
    let azimuth = launch_azimuth(
        &p.list,
        p.earth,
        PAD_LAT_DEG,
        PAD_LON_DEG,
        launch,
        tr.v_inf_out,
    )
    .expect("a launch azimuth");
    println!("launch azimuth {azimuth:.2}°, C3 {:.2}", tr.c3());

    let ship = spawn_on_pad(&mut app, &atlas_msl_design());
    {
        let mut r = app.world.get_mut::<Rocket>(ship).unwrap();
        ready_launcher(&mut r);
    }
    app.world.entity_mut(ship).insert((
        atlas_ascent(azimuth as f32),
        MarsAfterOrbit { launch_t: launch },
    ));
    let mut events_seen = 0;
    let mut ascent: Option<AscentGuidance> = None;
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
            ascent = Some(g.clone());
            break;
        }
    }
    println!(
        "parking orbit at L+{:.0} s ({:.0} s wall)",
        clock(&app) - launch,
        wall.elapsed().as_secs_f64()
    );

    let mut seen = 0;
    let mut landing_seen = 0;
    let mut frames = 0u64;
    let give_up = ei + 2.0 * 86_400.0;
    loop {
        app.update();
        frames += 1;
        let Some(m) = app.world.get::<MarsTrip>(ship) else {
            if frames > 600 {
                panic!("no trip");
            }
            continue;
        };
        for n in &m.notes[seen..] {
            println!("{n}   ({:.0} s wall)", wall.elapsed().as_secs_f64());
        }
        seen = m.notes.len();
        if frames.is_multiple_of(3_600)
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
        let phase = m.phase;
        if phase == TripPhase::Landing
            && let Some(l) = app.world.get::<MarsLanding>(ship)
        {
            for (t, n) in &l.notes[landing_seen..] {
                println!("  EI+{t:6.1} s  {n}");
            }
            landing_seen = l.notes.len();
        }
        if phase == TripPhase::Approach {
            app.world
                .resource::<SeaLevel>()
                .set_body("Mars", msl::SITE_HEIGHT_M);
        }
        if matches!(phase, TripPhase::Landed | TripPhase::Failed)
            || clock(&app) > give_up
            || frames > 3_000_000
        {
            break;
        }
    }
    let m = app.world.get::<MarsTrip>(ship).unwrap().clone();
    println!(
        "{frames} frames, {:.1} days, {:.0} s wall",
        (clock(&app) - launch) / 86_400.0,
        wall.elapsed().as_secs_f64()
    );
    for c in &m.corrections {
        println!(
            "{:<6} planned {:7.3} m/s flown {:7.3} (MSL {:6.3}) waived {}  miss before {:8.1} {:8.1} {:8.1} km",
            c.name,
            c.planned_ms,
            c.flown_ms,
            c.msl_ms,
            c.waived,
            c.miss_before[0] / 1e3,
            c.miss_before[1] / 1e3,
            c.miss_before[2] / 1e3
        );
    }
    let landing = app.world.get::<MarsLanding>(ship).cloned().or_else(|| {
        let mut q = app.world.query::<&MarsLanding>();
        q.iter(&app.world).next().cloned()
    });
    write_proof(ascent.as_ref(), &m, landing.as_ref());
    assert_eq!(m.phase, TripPhase::Landed, "not landed");
}

/// The run's numbers for the rocketry page (target/proof/trip_*).
fn write_proof(g: Option<&AscentGuidance>, m: &MarsTrip, l: Option<&MarsLanding>) {
    use std::fmt::Write;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/proof");
    let _ = std::fs::create_dir_all(&dir);
    if let Some(g) = g {
        let mut csv = String::from(
            "t,altitude_m,downrange_m,inertial_speed,flight_path_deg,q_pa,mass_kg,thrust_n,axial_g,stage\n",
        );
        for s in &g.track {
            let _ = writeln!(
                csv,
                "{:.1},{:.0},{:.0},{:.1},{:.2},{:.0},{:.0},{:.0},{:.3},{}",
                s.t,
                s.altitude_m,
                s.downrange_m,
                s.inertial_speed,
                s.flight_path_deg,
                s.q_pa,
                s.mass_kg,
                s.thrust_n,
                s.axial_g,
                s.stage
            );
        }
        let _ = std::fs::write(dir.join("trip_ascent.csv"), csv);
        let mut ev = String::from("what,t,altitude_m,inertial_speed,axial_g\n");
        for e in &g.events {
            let _ = writeln!(
                ev,
                "{},{:.1},{:.0},{:.1},{:.3}",
                e.what, e.sample.t, e.sample.altitude_m, e.sample.inertial_speed, e.sample.axial_g
            );
        }
        let _ = std::fs::write(dir.join("trip_ascent_events.csv"), ev);
    }
    // The ship and the planets round the Sun (the planets from where the ship was against
    // them), Mars-relative distance.
    let mut tr = String::from("t,x,y,z,ex,ey,ez,mx,my,mz,mars_m,earth_m\n");
    for (t, sun, earth, mars) in &m.track {
        let e = *sun - *earth;
        let mm = *sun - *mars;
        let _ = writeln!(
            tr,
            "{:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{:.0}",
            t - m.launch_t,
            sun.x,
            sun.y,
            sun.z,
            e.x,
            e.y,
            e.z,
            mm.x,
            mm.y,
            mm.z,
            mars.length(),
            earth.length()
        );
    }
    let _ = std::fs::write(dir.join("trip_track.csv"), tr);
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
    let _ = std::fs::write(dir.join("trip_burns.csv"), b);
    let mut c = String::from("name,t,planned_ms,flown_ms,msl_ms,waived,miss0,miss1,miss2\n");
    for k in &m.corrections {
        let _ = writeln!(
            c,
            "{},{:.0},{:.4},{:.4},{:.3},{},{:.0},{:.0},{:.0}",
            k.name,
            k.t - m.launch_t,
            k.planned_ms,
            k.flown_ms,
            k.msl_ms,
            k.waived,
            k.miss_before[0],
            k.miss_before[1],
            k.miss_before[2]
        );
    }
    let _ = std::fs::write(dir.join("trip_corrections.csv"), c);
    let mut sum = String::from("key,value\n");
    if let Some(e) = m.entry {
        for (k, v) in [
            ("ei_t", e.t - m.launch_t),
            ("ei_height_m", e.height_m),
            ("ei_speed_rel", e.speed_rel),
            ("ei_gamma_rel_deg", e.gamma_rel_deg),
            ("ei_gamma_deg", e.gamma_deg),
            ("ei_lat_deg", e.lat_deg),
            ("ei_lon_deg", e.lon_deg),
            ("ei_heading_deg", e.heading_deg),
        ] {
            let _ = writeln!(sum, "{k},{v:.4}");
        }
    }
    if let Some(a) = m.target {
        let _ = writeln!(sum, "target_t,{:.1}", a.t - m.launch_t);
        let _ = writeln!(sum, "target_site_hour,{:.3}", a.site_hour);
    }
    if let Some(tr) = m.transfer {
        let _ = writeln!(sum, "c3,{:.4}", tr.c3());
        let _ = writeln!(sum, "v_inf_in,{:.1}", tr.v_inf_in.length());
    }
    let _ = writeln!(sum, "travelled_m,{:.0}", m.travelled_m);
    for (w, t) in &m.marks {
        let _ = writeln!(sum, "mark {w},{:.1}", t - m.launch_t);
    }
    if let Some(l) = l {
        let _ = writeln!(sum, "touchdown_mps,{:.3}", l.touchdown.0);
        let _ = writeln!(sum, "miss_m,{:.0}", l.miss_m);
        let _ = writeln!(sum, "peak_g,{:.2}", l.peak_g);
        let _ = writeln!(sum, "landed_ei_s,{:.1}", l.t);
    }
    let _ = std::fs::write(dir.join("trip_summary.csv"), sum);
    let _ = std::fs::write(dir.join("trip_notes.txt"), m.notes.join("\n"));
}
