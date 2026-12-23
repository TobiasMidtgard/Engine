//! Space Shuttle Discovery's last flight, STS-133: the climb from pad 39A to orbit, and landing
//! day from the deorbit burn to wheel stop on runway 15 at the Kennedy Space Center, checked
//! against the flight's timeline.

use std::io::Write;

use engine::prelude::*;
use engine_space::SpaceClock;
use engine_vehicles::rocket::{AscentGuidance, GlideGuidance, GlidePhase, Rocket, stage_stats};
use rocket_range::shuttle::{
    DownPhase, ShuttleFlight, ShuttlePlugin, ShuttleReturn, UpPhase, launch_t, met_text,
    shuttle_ascent, shuttle_design, spawn_last_orbit, sts133, utc, utc_text,
};
use rocket_range::{SIM_HZ, SeaLevel, sim_app, spawn_on_pad};

fn proof_dir() -> std::path::PathBuf {
    let d = std::env::var("ROCKET_PROOF_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("rocket_proof"));
    let _ = std::fs::create_dir_all(&d);
    d
}

fn clock(app: &App) -> f64 {
    app.world.resource::<SpaceClock>().seconds
}

/// The stack's stages, as the design works them out.
#[test]
fn the_stack_has_the_shuttles_stages() {
    let d = shuttle_design();
    for st in stage_stats(&d, 9.81, 101_325.0) {
        println!(
            "  press {}: {:.0} t -> {:.0} t, {:.0} s, {:.0} kN, dv {:.0} (vac {:.0}), twr {:.2}-{:.2}",
            st.stage,
            st.mass_start_kg / 1e3,
            st.mass_end_kg / 1e3,
            st.burn_time_s,
            st.thrust_n / 1e3,
            st.delta_v_mps,
            st.delta_v_vac_mps,
            st.twr_start,
            st.twr_end
        );
    }
    let stats = stage_stats(&d, 9.81, 101_325.0);
    // Liftoff on the boosters and main engines: thrust-to-weight over 1.2.
    let lift = stats.iter().find(|s| s.stage == 1).unwrap();
    assert!(lift.twr_start > 1.2, "{}", lift.twr_start);
}

/// From the pad to orbit: liftoff, max-Q, booster separation, heads up, MECO, the tank away,
/// OMS-2.
#[test]
#[ignore = "flies the climb and the coast to OMS-2 (a few minutes): cargo test --release -p rocket_range --test shuttle_flight ascent -- --ignored --nocapture"]
fn ascent_to_orbit() {
    let mut app = sim_app();
    app.add_plugins(ShuttlePlugin);
    app.world.resource_mut::<SpaceClock>().seconds = launch_t() - 6.6;
    app.update();
    let ship = spawn_on_pad(&mut app, &shuttle_design());
    app.world
        .entity_mut(ship)
        .insert((shuttle_ascent(), ShuttleFlight::default()));
    let mut seen = 0;
    let mut notes = 0;
    let mut rows = Vec::new();
    let mut next_row = 0.0;
    let mut next_print = 0.0;
    for _ in 0..(4_000.0 * SIM_HZ) as usize {
        app.update();
        let g = app.world.get::<AscentGuidance>(ship).unwrap().clone();
        for e in &g.events[seen..] {
            println!(
                "  T+{:6.1} s {:<36} {:7.1} km {:6.0} m/s  q {:5.1} kPa  {:4.2} g",
                e.sample.t,
                e.what,
                e.sample.altitude_m / 1e3,
                e.sample.inertial_speed,
                e.sample.q_pa / 1e3,
                e.sample.axial_g,
            );
        }
        seen = g.events.len();
        let s = app.world.get::<ShuttleFlight>(ship).unwrap().clone();
        for (t, n) in &s.notes[notes..] {
            println!("  T+{t:6.1} s {n}");
        }
        notes = s.notes.len();
        let r = app.world.get::<Rocket>(ship).unwrap();
        if let Some(x) = g.track.last()
            && x.t >= next_print
        {
            next_print = x.t + 10.0;
            println!(
                "    T+{:5.0} {:6.1} km  vi {:5.0}  vs {:5.0}  gamma {:5.1}  q {:5.1} kPa  {:4.2} g  {:?}",
                x.t,
                x.altitude_m / 1e3,
                x.inertial_speed,
                x.surface_speed,
                x.flight_path_deg,
                x.q_pa / 1e3,
                x.axial_g,
                x.phase
            );
        }
        if let Some(c) = s.liftoff_clock {
            let t = clock(&app) - c;
            if t >= next_row && t < 900.0 {
                next_row = t + 1.0;
                rows.push(format!(
                    "{t:.1},{:.1},{:.1},{:.0},{:.3},{:.0},{:.0},{:.1}",
                    r.telemetry.altitude_m / 1e3,
                    g.track.last().map_or(0.0, |x| x.inertial_speed),
                    r.telemetry.q_pa,
                    r.telemetry.axial_g,
                    r.telemetry.thrust_n / 1e3,
                    r.telemetry.mass_kg / 1e3,
                    g.track.last().map_or(0.0, |x| x.downrange_m / 1e3),
                ));
            }
        }
        // Coast to apogee on rails.
        app.world.resource_mut::<SpaceClock>().warp =
            if s.phase == UpPhase::ToApogee && s.t_phase > 30.0 && r.telemetry.thrust_n == 0.0 {
                10.0
            } else {
                1.0
            };
        if matches!(s.phase, UpPhase::Orbit | UpPhase::Failed) {
            break;
        }
    }
    let s = app.world.get::<ShuttleFlight>(ship).unwrap().clone();
    let g = app.world.get::<AscentGuidance>(ship).unwrap().clone();
    let dir = proof_dir();
    if let Ok(mut f) = std::fs::File::create(dir.join("shuttle_ascent.csv")) {
        let _ = writeln!(
            f,
            "t_s,altitude_km,speed_ms,q_pa,axial_g,thrust_kn,mass_t,downrange_km"
        );
        for r in &rows {
            let _ = writeln!(f, "{r}");
        }
    }
    if let Ok(mut f) = std::fs::File::create(dir.join("shuttle_ascent_events.csv")) {
        let _ = writeln!(f, "t_s,event,altitude_km,speed_ms");
        for e in &g.events {
            let _ = writeln!(
                f,
                "{:.1},{},{:.2},{:.0}",
                e.sample.t,
                e.what.replace(',', ";"),
                e.sample.altitude_m / 1e3,
                e.sample.inertial_speed
            );
        }
        for (t, n) in &s.notes {
            let _ = writeln!(f, "{t:.1},{},,", n.replace(',', ";"));
        }
    }
    assert_eq!(s.phase, UpPhase::Orbit, "reached orbit");
    let near = |what: &str, got: f64, want: f64, tol: f64| {
        println!("{what}: {got:.1} (STS-133's {want:.1})");
        assert!(
            (got - want).abs() < tol,
            "{what}: {got:.1} against {want:.1}"
        );
    };
    let sep = g
        .events
        .iter()
        .find(|e| e.what.contains("stage 3"))
        .map_or(0.0, |e| e.sample.t);
    near("booster separation, s", sep, sts133::SRB_SEP_S, 12.0);
    near("MECO, s", s.at("MECO").unwrap(), sts133::MECO_S, 40.0);
    let (lo, hi) = s.orbit.unwrap();
    println!("orbit {:.0} × {:.0} km", lo / 1e3, hi / 1e3);
    assert!(lo > 190_000.0 && hi < 260_000.0);
}

/// Landing day: on the last orbit five minutes before the burn, down to wheel stop.
#[test]
#[ignore = "flies landing day (deorbit burn to wheel stop, several minutes): cargo test --release -p rocket_range --test shuttle_flight landing -- --ignored --nocapture"]
fn landing_day() {
    let mut app = sim_app();
    app.add_plugins(ShuttlePlugin);
    app.world
        .resource::<SeaLevel>()
        .set_body("Earth", sts133::RUNWAY_M);
    let tig = utc(sts133::DEORBIT_UTC);
    app.world.resource_mut::<SpaceClock>().seconds =
        tig - rocket_range::shuttle::LANDING_DAY_LEAD_S;
    for _ in 0..3 {
        app.update();
    }
    let ship = spawn_last_orbit(&mut app.world).expect("on the last orbit");
    {
        let s = app.world.get::<ShuttleReturn>(ship).unwrap();
        let p = s.plan.unwrap();
        println!(
            "plan: node {:.2}°, place {:.2}°, miss {:.1} km; EI at {} ({:.0} km to TAEM), TAEM at {}",
            p.node.to_degrees(),
            p.arg_lat.to_degrees(),
            p.miss_m / 1e3,
            utc_text(p.predicted.t_ei),
            p.predicted.ei_range_m / 1e3,
            utc_text(p.predicted.t_end)
        );
    }
    let mut notes = 0;
    let mut last_print = 0.0;
    let mut dbg_t = 0.0;
    for _ in 0..(6_000.0 * SIM_HZ) as usize {
        app.update();
        let now = clock(&app);
        let s = app.world.get::<ShuttleReturn>(ship).unwrap().clone();
        for (t, n) in &s.notes[notes..] {
            println!("{}  {}", utc_text(*t), n);
        }
        if std::env::var("DBG_MONO").is_ok() && now - dbg_t >= 10.0 {
            dbg_t = now;
            if let Some(r) = app.world.get::<Rocket>(ship) {
                let vf = app
                    .world
                    .get::<engine_vehicles::VehicleForces>(ship)
                    .unwrap();
                let nose = vf.frame.rotation * Vec3::Y;
                let off = match r.steer {
                    engine_vehicles::rocket::Steer::Point { direction, .. } => {
                        nose.angle_between(direction).to_degrees()
                    }
                    _ => -1.0,
                };
                println!(
                    "  mono {:.0}  {:?}  off {:.2}  w {:?}  steer {:?}",
                    r.rcs_propellant_kg(),
                    s.phase,
                    off,
                    (vf.frame.rotation.inverse() * vf.frame.angular) * 57.3,
                    r.steer
                );
                let grav = app.world.resource::<engine::world::Gravity>();
                let b = grav.bodies.first().map(|b| (b.center, b.radius));
                let sf = app.world.resource::<engine_space::SpaceFrame>();
                let tf = app.world.get::<Transform>(ship).unwrap().translation;
                println!(
                    "    alt {:.0}  com {:?} tf {:?} body {:?}  rot {} origin {:?} anchor {} warp {} dt {}",
                    r.telemetry.altitude_m,
                    vf.frame.com,
                    tf,
                    b,
                    sf.rotating,
                    sf.origin_m,
                    sf.anchor,
                    app.world.resource::<SpaceClock>().warp,
                    vf.frame.dt
                );
            }
        }
        notes = s.notes.len();
        let glide = app.world.get::<GlideGuidance>(ship).cloned();
        if std::env::var("DBG_ROLL").is_ok()
            && let Some(g) = &glide
            && let Some(l) = &g.landing
            && g.elapsed_s - l.t < 4.0
            && let (Some(r), Some(vf)) = (
                app.world.get::<Rocket>(ship),
                app.world.get::<engine_vehicles::VehicleForces>(ship),
            )
        {
            let f = vf.frame;
            println!(
                "  roll t {:.3} h {:.2} v {:?} w {:?} nose {:?} comp {:?} mains {} nosegear {} brakes {:.2}",
                g.elapsed_s - l.t,
                g.track.last().map_or(0.0, |x| x.height_m),
                f.linear,
                f.angular,
                f.rotation * Vec3::Y,
                r.wing.compression,
                r.wing.mains_down,
                r.wing.nose_down,
                r.wing.brakes
            );
        }
        if let Some(g) = &glide
            && let Some(x) = g.track.last()
            && now - last_print
                >= if x.altitude_m > 30_000.0 {
                    60.0
                } else if x.altitude_m > 5_000.0 {
                    10.0
                } else {
                    2.0
                }
        {
            last_print = now;
            println!(
                "    {} {:?} h {:7.1} km  range {:7.1} km  v {:6.0}  M {:5.2}  {:4.0} kt  a {:5.1}  bank {:6.1}  daz {:6.1}  D {:5.1}  ref {:6.0} sb {:.2}",
                utc_text(now),
                x.phase,
                x.altitude_m / 1e3,
                x.range_m / 1e3,
                x.speed,
                x.mach,
                x.eas_kt,
                x.alpha_deg,
                x.bank_deg,
                x.delta_az_deg,
                x.drag_ms2,
                x.ref_m,
                x.speedbrake
            );
            if let (true, Some(r), Some(vf)) = (
                std::env::var("DBG_CTL").is_ok(),
                app.world.get::<Rocket>(ship),
                app.world.get::<engine_vehicles::VehicleForces>(ship),
            ) {
                let nose = vf.frame.rotation * Vec3::Y;
                let top = vf.frame.rotation * Vec3::Z;
                let (off, roll_off) = match r.steer {
                    engine_vehicles::rocket::Steer::Point { direction, up } => (
                        nose.angle_between(direction).to_degrees(),
                        top.angle_between(up).to_degrees(),
                    ),
                    _ => (-1.0, -1.0),
                };
                println!(
                    "        ctl {} mono {:.0} kg  off {:.1}° top off {:.1}°  rate {:.2}°/s  warp {}",
                    r.controlled,
                    r.rcs_propellant_kg(),
                    off,
                    roll_off,
                    vf.frame.angular.length().to_degrees(),
                    app.world.resource::<SpaceClock>().warp
                );
            }
        }
        // Coast on rails above the air.
        let high = app
            .world
            .get::<Rocket>(ship)
            .is_some_and(|r| r.telemetry.altitude_m > 140_000.0 && r.telemetry.thrust_n == 0.0);
        let coasting = matches!(s.phase, DownPhase::Glide)
            && glide
                .as_ref()
                .is_some_and(|g| g.phase == GlidePhase::Coast && g.elapsed_s > 60.0);
        // DBG_FILM_WARP: also wait for the burn at ten times, as the film does.
        let waiting = std::env::var("DBG_FILM_WARP").is_ok()
            && matches!(s.phase, DownPhase::Wait)
            && app
                .world
                .get::<rocket_range::shuttle::OrbitStart>(ship)
                .is_none()
            && now < tig - 40.0;
        app.world.resource_mut::<SpaceClock>().warp = if high && (coasting || waiting) {
            10.0
        } else {
            1.0
        };
        if matches!(s.phase, DownPhase::Stopped | DownPhase::Failed) {
            break;
        }
    }
    let s = app.world.get::<ShuttleReturn>(ship).unwrap().clone();
    let g = app.world.get::<GlideGuidance>(ship).unwrap().clone();
    write_entry_proof(&s, &g);
    let l = g.landing.expect("touched down");
    println!(
        "main gear {:.0} m past the threshold, {:.1} m off the line, {:.0} kt, sink {:.2} m/s, pitch {:.1}°; nose gear at {:.0} kt; stopped {:.0} m past the threshold {:.0} s later",
        l.past_threshold_m,
        l.off_centre_m,
        l.eas_kt,
        l.sink_ms,
        l.pitch_deg,
        l.nose_eas_kt,
        l.stop_past_threshold_m,
        l.stop_after_s
    );
    assert_eq!(s.phase, DownPhase::Stopped, "wheel stop");
    let near = |what: &str, got: f64, want: f64, tol: f64| {
        println!("{what}: {} (STS-133's {})", utc_text(got), utc_text(want));
        assert!(
            (got - want).abs() < tol,
            "{what}: {got:.0} against {want:.0}"
        );
    };
    near(
        "entry interface",
        ei_time(&g, &s),
        utc(sts133::EI_UTC),
        240.0,
    );
    near(
        "main gear touchdown",
        s.at("main gear touchdown").unwrap(),
        utc(sts133::MAIN_GEAR_UTC),
        240.0,
    );
    assert!((200.0..1_500.0).contains(&l.past_threshold_m));
    assert!(l.off_centre_m.abs() < 25.0);
    assert!(l.sink_ms < 3.0);
    assert!((170.0..225.0).contains(&l.eas_kt));
    assert!(l.stop_past_threshold_m < sts133::RUNWAY_LENGTH_M);
    let _ = met_text(0.0);
}

/// When the entry crossed 400 000 ft (from the track), clock seconds.
fn ei_time(g: &GlideGuidance, _s: &ShuttleReturn) -> f64 {
    g.track
        .iter()
        .find(|x| x.altitude_m < 121_920.0)
        .map_or(0.0, |x| x.clock_s)
}

fn write_entry_proof(s: &ShuttleReturn, g: &GlideGuidance) {
    let dir = proof_dir();
    if let Ok(mut f) = std::fs::File::create(dir.join("shuttle_entry.csv")) {
        let _ = writeln!(
            f,
            "clock_s,altitude_km,height_m,range_km,to_go_km,cross_m,along_m,speed_ms,climb_ms,mach,eas_kt,q_pa,alpha_deg,bank_deg,delta_az_deg,drag_ms2,g_load,lift_drag,heat_kw_m2,speedbrake,ref_m,phase"
        );
        for x in &g.track {
            let _ = writeln!(
                f,
                "{:.1},{:.3},{:.1},{:.3},{:.3},{:.1},{:.1},{:.1},{:.2},{:.3},{:.1},{:.0},{:.2},{:.2},{:.2},{:.3},{:.3},{:.3},{:.1},{:.3},{:.0},{:?}",
                x.clock_s,
                x.altitude_m / 1e3,
                x.height_m,
                x.range_m / 1e3,
                x.to_go_m / 1e3,
                x.cross_m,
                x.along_m,
                x.speed,
                x.climb,
                x.mach,
                x.eas_kt,
                x.q_pa,
                x.alpha_deg,
                x.bank_deg,
                x.delta_az_deg,
                x.drag_ms2,
                x.g_load,
                x.lift_drag,
                x.heat_w_m2 / 1e3,
                x.speedbrake,
                x.ref_m,
                x.phase
            );
        }
    }
    if let Ok(mut f) = std::fs::File::create(dir.join("shuttle_entry_events.csv")) {
        let _ = writeln!(f, "clock_s,utc,event");
        for (t, n) in &s.events {
            let _ = writeln!(f, "{t:.1},{},{}", utc_text(*t), n.replace(',', ";"));
        }
    }
}
