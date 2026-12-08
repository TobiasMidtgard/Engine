//! The reusable launcher: a ship built from the vehicle creator's parts whose booster flies
//! back and lands on its legs with a hoverslam while its upper stage carries a stack of
//! satellites to orbit.

use engine_vehicles::craft::{compile, presets, resolve};
use engine_vehicles::rocket::{RocketDesign, stage_stats};

fn design() -> RocketDesign {
    let craft = presets::reusable_launcher();
    compile::rocket_design(&craft, &resolve(&craft))
}

/// The numbers the ship is built to.
#[test]
fn numbers() {
    let d = design();
    println!(
        "{} parts, {:.1} t at liftoff",
        d.parts.len(),
        d.launch_mass_kg() / 1e3
    );
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for p in &d.parts {
        lo = lo.min(p.position.y - p.length_m * 0.5);
        hi = hi.max(p.position.y + p.length_m * 0.5);
    }
    println!("height {:.1} m (y {lo:.1} to {hi:.1})", hi - lo);
    let mut seen = std::collections::BTreeSet::new();
    for p in &d.parts {
        if !seen.insert((p.catalog.clone(), (p.dry_mass_kg * 10.0) as i64)) {
            continue;
        }
        println!(
            "  {:<22} y {:7.2}  r {:5.2}  l {:5.2}  dry {:8.0} kg  prop {:9.0} kg  stage {}",
            p.name,
            p.position.y,
            p.radius_m,
            p.length_m,
            p.dry_mass_kg,
            p.loaded_kg(),
            p.stage
        );
        if let Some(e) = &p.engine {
            println!(
                "      engine: {:.0} kN vac, {:.0} kN sl, Isp {:.0}/{:.0} s, {} nozzles, gimbal {}°, min throttle {}, nozzle r {:.2}",
                e.thrust_vac_n / 1e3,
                e.thrust_sl_n / 1e3,
                e.isp_vac_s,
                e.isp_sl_s,
                e.nozzle_count(),
                e.gimbal_deg,
                e.throttle_min,
                e.nozzle_radius_m
            );
            for n in &e.nozzles {
                println!("        nozzle at {n:.2}");
            }
        }
        if let Some(l) = &p.legs {
            println!(
                "      foot {:.2} (craft {:.2}), pad {:.2}",
                l.foot_m,
                p.position + p.rotation * l.foot_m,
                l.pad_radius_m
            );
        }
    }
    for s in stage_stats(&d, 9.81, 101_325.0) {
        println!(
            "stage {}: {:.0} → {:.0} t, {:.0} s, {:.0} kN, Δv {:.0} (vac {:.0}) m/s, TWR {:.2} → {:.2}",
            s.stage,
            s.mass_start_kg / 1e3,
            s.mass_end_kg / 1e3,
            s.burn_time_s,
            s.thrust_n / 1e3,
            s.delta_v_mps,
            s.delta_v_vac_mps,
            s.twr_start,
            s.twr_end
        );
    }
}

use engine::prelude::*;
use engine_vehicles::rocket::{
    AscentGuidance, AscentPhase, LandingGuidance, LandingPhase, LandingSample, Rocket,
};
use rocket_range::recovery::standing_height;
use rocket_range::{SIM_HZ, sim_app};

fn lrow(name: &str, s: &LandingSample) -> String {
    format!(
        "{name:<20} t {:6.1} s  alt {:7.2} km  h {:8.1} m  range {:7.2} km  v {:7.1} m/s  climb {:7.1}  q {:6.0} Pa  M {:4.2}  m {:6.1} t  thr {:4.2}  {:4.1} g  tilt {:5.1}°  miss {:8.1} m",
        s.t,
        s.altitude_m / 1e3,
        s.height_m,
        s.range_m / 1e3,
        s.speed,
        s.climb,
        s.q_pa,
        s.mach,
        s.mass_kg / 1e3,
        s.throttle,
        s.axial_g,
        s.tilt_deg,
        s.predicted_miss_m
    )
}

struct Flight {
    ascent: AscentGuidance,
    landing: LandingGuidance,
    booster: Entity,
}

/// Fly the ship from the pad until its booster has landed (or failed) and, with `to_orbit`,
/// its upper stage is in orbit.
fn fly(app: &mut App, to_orbit: bool) -> (Entity, Flight) {
    let d = design();
    let ship = {
        let mut commands = app.world.commands();
        let s = engine_vehicles::rocket::spawn(
            &mut commands,
            &d,
            Transform::from_xyz(0.0, standing_height(&d) + 0.05, 0.0),
        );
        commands.entity(s.body).insert((
            engine::world::SimulationFocus::default(),
            rocket_range::recovery::reusable_ascent(),
        ));
        s.body
    };
    app.world.flush();
    let wall = std::time::Instant::now();
    let mut booster = None;
    let mut done_at = None;
    let mut shown = (String::new(), 0usize);
    for i in 0..(1_500.0 * SIM_HZ) as usize {
        app.update();
        if booster.is_none() {
            let mut q = app.world.query_filtered::<Entity, With<LandingGuidance>>();
            booster = q.iter(&app.world).next();
        }
        let a = app.world.get::<AscentGuidance>(ship).expect("guidance");
        let l = booster.and_then(|b| app.world.get::<LandingGuidance>(b));
        if let Some(l) = l {
            while shown.1 < l.events.len() {
                let e = &l.events[shown.1];
                eprintln!("{}", lrow(&e.what, &e.sample));
                shown.1 += 1;
            }
        }
        if i % (10.0 * SIM_HZ) as usize == 0 {
            if let Some(s) = a.track.last() {
                eprintln!(
                    "  ship {:?} t {:.0} s: alt {:.1} km, v {:.0} m/s, γ {:.1}°, m {:.0} t ({:.0} s wall)",
                    a.phase,
                    s.t,
                    s.altitude_m / 1e3,
                    s.inertial_speed,
                    s.flight_path_deg,
                    s.mass_kg / 1e3,
                    wall.elapsed().as_secs_f64()
                );
            }
            if let Some(s) = l.and_then(|l| l.track.last()) {
                let line = lrow(&format!("  {:?}", s.phase), s);
                if line != shown.0 {
                    eprintln!("{line}");
                    shown.0 = line;
                }
            }
        }
        let landed =
            l.is_some_and(|l| matches!(l.phase, LandingPhase::Landed | LandingPhase::Failed));
        let orbit = matches!(a.phase, AscentPhase::Orbit | AscentPhase::Failed);
        if landed && (orbit || !to_orbit) {
            let at = *done_at.get_or_insert(i);
            // Ten seconds standing on the pad.
            if i > at + (10.0 * SIM_HZ) as usize {
                break;
            }
        }
        if a.elapsed_s > 60.0
            && booster.is_none()
            && a.track.last().is_some_and(|s| s.altitude_m < 2_000.0)
        {
            eprintln!("came down");
            break;
        }
    }
    let booster = booster.expect("the booster never separated with landing guidance");
    (
        ship,
        Flight {
            ascent: app.world.get::<AscentGuidance>(ship).unwrap().clone(),
            landing: app.world.get::<LandingGuidance>(booster).unwrap().clone(),
            booster,
        },
    )
}

/// The flight's record for the proof page (`ROCKET_PROOF_DIR`).
fn write_proof(f: &Flight) {
    let Ok(dir) = std::env::var("ROCKET_PROOF_DIR") else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let l = &f.landing;
    // The booster's clock starts when it is let go.
    let t0 = f.ascent.event("stage 2").map_or(0.0, |e| e.sample.t);
    let mut csv = String::from(
        "t,altitude_m,height_m,range_m,speed,climb,q_pa,mach,mass_kg,throttle,g,tilt_deg,miss_m,phase\n",
    );
    for s in &l.track {
        csv += &format!(
            "{:.1},{:.1},{:.1},{:.1},{:.2},{:.2},{:.0},{:.3},{:.0},{:.3},{:.3},{:.2},{:.1},{:?}\n",
            t0 + s.t,
            s.altitude_m,
            s.height_m,
            s.range_m,
            s.speed,
            s.climb,
            s.q_pa,
            s.mach,
            s.mass_kg,
            s.throttle,
            s.axial_g,
            s.tilt_deg,
            s.predicted_miss_m,
            s.phase
        );
    }
    let _ = std::fs::write(format!("{dir}/landing_track.csv"), csv);
    let mut csv = String::from("what,t,altitude_m,height_m,range_m,speed,climb,mass_kg\n");
    for e in &l.events {
        let s = &e.sample;
        csv += &format!(
            "{},{:.1},{:.1},{:.1},{:.1},{:.2},{:.2},{:.0}\n",
            e.what,
            t0 + s.t,
            s.altitude_m,
            s.height_m,
            s.range_m,
            s.speed,
            s.climb,
            s.mass_kg
        );
    }
    let _ = std::fs::write(format!("{dir}/landing_events.csv"), csv);
    let mut csv = String::from("t,altitude_m,downrange_m,inertial_speed,surface_speed,mass_kg,g\n");
    for s in &f.ascent.track {
        csv += &format!(
            "{:.1},{:.1},{:.1},{:.2},{:.2},{:.0},{:.3}\n",
            s.t,
            s.altitude_m,
            s.downrange_m,
            s.inertial_speed,
            s.surface_speed,
            s.mass_kg,
            s.axial_g
        );
    }
    let _ = std::fs::write(format!("{dir}/reusable_ascent.csv"), csv);
    let mut csv = String::from("what,t,altitude_m,inertial_speed,surface_speed,mass_kg\n");
    for e in &f.ascent.events {
        let s = &e.sample;
        csv += &format!(
            "{},{:.1},{:.1},{:.2},{:.2},{:.0}\n",
            e.what, s.t, s.altitude_m, s.inertial_speed, s.surface_speed, s.mass_kg
        );
    }
    let _ = std::fs::write(format!("{dir}/reusable_events.csv"), csv);
    if let Some(t) = l.touchdown {
        let _ = std::fs::write(
            format!("{dir}/touchdown.csv"),
            format!(
                "t,sink_ms,slide_ms,tilt_deg,miss_m,propellant_kg\n{:.1},{:.3},{:.3},{:.3},{:.2},{:.0}\n",
                t0 + t.t,
                t.sink_ms,
                t.slide_ms,
                t.tilt_deg,
                t.miss_m,
                t.propellant_kg
            ),
        );
    }
}

/// The whole flight, against Falcon 9's return-to-launch-site missions: the booster lets go
/// of the upper stage, flips, burns back, slows itself into the air, steers down on its
/// grid fins and stops on its legs with a hoverslam, while the upper stage carries on to a
/// 250 km orbit and lets its sixty satellites go.
#[test]
fn the_booster_lands_and_the_satellites_reach_orbit() {
    let mut app = sim_app();
    let (ship, f) = fly(&mut app, true);
    for e in &f.ascent.events {
        println!(
            "{:<24} t {:6.1} s  alt {:6.1} km  v {:7.1} m/s  γ {:5.1}°  m {:7.0} kg",
            e.what,
            e.sample.t,
            e.sample.altitude_m / 1e3,
            e.sample.inertial_speed,
            e.sample.flight_path_deg,
            e.sample.mass_kg
        );
    }
    for e in &f.landing.events {
        println!("{}", lrow(&e.what, &e.sample));
    }
    if std::env::var("HOVERSLAM_TRACK").is_ok() {
        for s in &f.landing.track {
            println!("{}", lrow(&format!("{:?}", s.phase), s));
        }
    }
    let l = &f.landing;
    println!("touchdown {:?}", l.touchdown);
    write_proof(&f);

    // --- The way up ---
    // Falcon 9 lets its booster go about 2 min 20 s up on a flight that comes back to the
    // launch site, some 65 km high at 1.6 km/s, steeper than a flight that lands at sea.
    let meco = &f
        .ascent
        .event("main engine cut-off")
        .expect("cut-off")
        .sample;
    assert!(
        (120.0..160.0).contains(&meco.t),
        "cut-off at {:.0} s",
        meco.t
    );
    assert!(
        (50e3..80e3).contains(&meco.altitude_m),
        "cut-off at {:.0} km",
        meco.altitude_m / 1e3
    );
    assert!(
        (1_200.0..1_800.0).contains(&meco.surface_speed),
        "cut-off at {:.0} m/s over the ground",
        meco.surface_speed
    );

    // --- The way home ---
    assert_eq!(l.phase, LandingPhase::Landed, "the booster did not land");
    let at = |what: &str| &l.event(what).unwrap_or_else(|| panic!("no {what}")).sample;
    let took = |a: &str, b: &str| at(b).t - at(a).t;
    // Three engines turn it round for the pad (Falcon: 35 to 45 s; this stage has more
    // thrust for its weight), high over the air.
    let boostback = took("boostback start", "boostback end");
    assert!(
        (15.0..50.0).contains(&boostback),
        "boostback {boostback:.0} s"
    );
    assert!(at("boostback start").altitude_m > 60e3);
    // Over the top at 120 to 140 km.
    let apogee = l.track.iter().map(|s| s.altitude_m).fold(0.0, f64::max);
    assert!(
        (100e3..150e3).contains(&apogee),
        "apogee {:.0} km",
        apogee / 1e3
    );
    // The entry burn takes the speed off before the thick air: lit about 60 to 70 km up.
    let entry = took("entry burn start", "entry burn end");
    assert!((8.0..30.0).contains(&entry), "entry burn {entry:.0} s");
    assert!((50e3..75e3).contains(&at("entry burn start").altitude_m));
    let shed = at("entry burn start").speed - at("entry burn end").speed;
    assert!(shed > 250.0, "the entry burn took off {shed:.0} m/s");
    // What the air then does to it stays inside what a stage is built for (Falcon peaks
    // near 5 g and 100 kPa on the way down).
    let glide: Vec<_> = l
        .track
        .iter()
        .filter(|s| s.phase == LandingPhase::Glide)
        .collect();
    let q_max = glide.iter().map(|s| s.q_pa).fold(0.0, f32::max);
    let g_max = glide.iter().map(|s| s.axial_g).fold(0.0, f32::max);
    println!("glide: peak {:.0} kPa, {g_max:.1} g", q_max / 1e3);
    assert!(q_max < 130e3 && g_max < 7.0);
    // The fins steer the fall onto the pad: the burn starts with the stage headed for it.
    let lit = at("landing burn start");
    assert!(
        lit.predicted_miss_m < 80.0,
        "headed {:.0} m off the pad at the landing burn",
        lit.predicted_miss_m
    );
    // The hoverslam: one engine at its lowest throttle still lifts the nearly empty stage,
    // so it cannot hover and must reach the pad and zero speed at the same moment. It lights
    // a few kilometres up (Falcon: about 30 s before touchdown) and never needs full
    // throttle or its lowest until the last metres.
    let d = design();
    let engine = d
        .parts
        .iter()
        .filter_map(|p| p.engine.as_ref())
        .find(|e| e.nozzle_count() > 1)
        .expect("the booster's engines");
    let least_n = engine.thrust_sl_n / engine.nozzle_count() as f32 * engine.throttle_min;
    let touch = l.touchdown.expect("a touchdown");
    let weight_n = at("touchdown").mass_kg * 9.81;
    println!(
        "one engine at its lowest: {:.0} kN, the stage weighs {:.0} kN",
        least_n / 1e3,
        weight_n / 1e3
    );
    assert!(least_n > 1.05 * weight_n, "this stage could hover");
    let burn = touch.t - lit.t;
    assert!((15.0..40.0).contains(&burn), "landing burn {burn:.0} s");
    assert!((1_500.0..6_000.0).contains(&lit.height_m));
    for s in l
        .track
        .iter()
        .filter(|s| s.phase == LandingPhase::LandingBurn && s.t > lit.t + 2.0 && s.height_m > 20.0)
    {
        assert!(
            (engine.throttle_min + 0.05..0.95).contains(&s.throttle),
            "throttle {:.2} at {:.0} m",
            s.throttle,
            s.height_m
        );
    }
    // Down: softly, upright, without sliding, near the middle of the pad (Falcon's legs
    // take about 6 m/s; its landings are within some ten metres), with propellant to spare.
    assert!(
        touch.sink_ms < 2.5,
        "touched down at {:.2} m/s",
        touch.sink_ms
    );
    assert!(touch.slide_ms < 1.0, "sliding at {:.2} m/s", touch.slide_ms);
    assert!(touch.tilt_deg < 2.0, "leaning {:.1}°", touch.tilt_deg);
    assert!(
        touch.miss_m < 12.0,
        "{:.1} m from the pad's centre",
        touch.miss_m
    );
    assert!(touch.propellant_kg > 5_000.0);
    // And it still stands there, legs down, when the upper stage is in orbit.
    let rocket = app.world.get::<Rocket>(f.booster).unwrap();
    assert!(rocket.legs >= 1.0, "legs {}", rocket.legs);
    let stands = *app.world.get::<Transform>(f.booster).unwrap();
    let speed = app
        .world
        .get::<engine::world::physics::Velocity>(f.booster)
        .unwrap()
        .linear
        .length();
    let lean = (stands.rotation * Vec3::Y)
        .angle_between(Vec3::Y)
        .to_degrees();
    println!("standing: lean {lean:.2}°, speed {speed:.3} m/s");
    assert!(
        lean < 2.0 && speed < 0.1,
        "lean {lean:.1}°, moving {speed:.2} m/s"
    );

    // --- The upper stage ---
    assert_eq!(f.ascent.phase, AscentPhase::Orbit, "no orbit");
    let tel = *app
        .world
        .get::<engine_vehicles::VehicleTelemetry>(ship)
        .unwrap();
    println!(
        "orbit {:.1} × {:.1} km",
        tel.periapsis_m / 1e3,
        tel.apoapsis_m / 1e3
    );
    assert!(
        (tel.periapsis_m - 250e3).abs() < 12e3 && (tel.apoapsis_m - 250e3).abs() < 12e3,
        "orbit {:.1} × {:.1} km",
        tel.periapsis_m / 1e3,
        tel.apoapsis_m / 1e3
    );
    // The fairing went on the way up, once out of the air; the satellites wait for orbit.
    let presses = d.sequence().len();
    {
        let mut rocket = app.world.get_mut::<Rocket>(ship).unwrap();
        assert_eq!(
            rocket.next_stage,
            presses - 1,
            "only the satellites' press is left"
        );
        rocket.stage();
    }
    for _ in 0..(120.0 * SIM_HZ) as usize {
        app.update();
    }
    let mut q = app
        .world
        .query::<(&Rocket, &Transform, &engine_vehicles::VehicleTelemetry)>();
    let sats: Vec<_> = q
        .iter(&app.world)
        .filter(|(r, ..)| {
            r.parts.len() == 1 && r.design.parts[r.parts[0]].name.contains("satellite")
        })
        .map(|(_, t, tel)| (t.translation, tel.periapsis_m, tel.apoapsis_m))
        .collect();
    assert_eq!(sats.len(), 60, "satellites flying free");
    let (mut near, mut far) = (f64::MAX, 0.0f64);
    for (i, a) in sats.iter().enumerate() {
        assert!(
            a.1 > 200e3 && a.2 < 300e3,
            "a satellite in {:.0} × {:.0} km",
            a.1 / 1e3,
            a.2 / 1e3
        );
        for b in &sats[i + 1..] {
            let d = a.0.distance(b.0);
            near = near.min(d);
            far = far.max(d);
        }
    }
    println!("two minutes after release: {near:.1} m to {far:.0} m apart");
    // A train drawing out, none still touching its neighbour.
    assert!(near > 1.0 && far > 40.0, "{near:.1} m to {far:.0} m apart");
}
