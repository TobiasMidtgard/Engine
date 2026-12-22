//! Starship's fifth flight on the range: the booster flies back and is caught by the tower's
//! arms; the ship goes most of the way round the world, comes back belly first, flips and
//! comes down standing on the sea. Release build: `cargo test --release -p rocket_range
//! --test starship_flight -- --ignored --nocapture`.

use engine::prelude::*;
use engine_space::SpaceClock;
use engine_vehicles::rocket::{
    AscentGuidance, BellyflopGuidance, BellyflopPhase, LandingGuidance, LandingPhase, stage_stats,
};
use rocket_range::starship::{
    StarshipFlight, StarshipPlugin, flight, on_mount, spawn_tower, starship_ascent, starship_design,
};
use rocket_range::{SIM_HZ, sim_app};

#[test]
fn numbers() {
    let d = starship_design();
    println!("{:.0} t at liftoff", d.launch_mass_kg() / 1e3);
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
    let m = d.launch_mass_kg() / 1e3;
    assert!((4_900.0..5_100.0).contains(&m), "{m} t");
}

/// The game's Earth's ground, as `games/rocket_range` draws it: height over sea level at a
/// latitude and longitude, m.
fn ground_at(lat: f64, lon: f64) -> f64 {
    use std::sync::OnceLock;
    static EARTH: OnceLock<engine_terrain::PlanetTerrain> = OnceLock::new();
    let earth = EARTH.get_or_init(|| {
        engine_terrain::PlanetTerrain::earthlike(7)
            .with_radius(6_371_000.0)
            .with_pad(rocket_range::range_pad())
    });
    earth
        .shape
        .sample(engine_terrain::dir_from_lat_lon(lat, lon), 1_000.0)
        .height
}

/// Latitude, longitude and the game's ground under a world point.
fn under(space: &engine_space::SpaceState, p: DVec3) -> (f64, f64, f64) {
    let (lat, lon, _) = space.lat_lon_height("Earth", p).unwrap_or_default();
    (lat, lon, ground_at(lat, lon))
}

#[test]
#[ignore = "flies an hour of flight: about ten minutes in release"]
fn starship_flight_5() {
    let mut app = sim_app();
    app.add_plugins(StarshipPlugin);
    if let Ok(w) = std::env::var("STARSHIP_WIND") {
        let xz: Vec<f32> = w.split(',').filter_map(|p| p.parse().ok()).collect();
        app.world.resource_mut::<engine::world::WeatherState>().wind = Vec3::new(xz[0], 0.0, xz[1]);
    }
    let ship = {
        let mut commands = app.world.commands();
        spawn_tower(&mut commands);
        let s = engine_vehicles::rocket::spawn(&mut commands, &starship_design(), on_mount());
        commands.entity(s.body).insert((
            engine::world::SimulationFocus::default(),
            starship_ascent(),
            StarshipFlight::default(),
        ));
        s.body
    };
    app.world.flush();
    let t0 = app.world.resource::<SpaceClock>().seconds;
    let wall = std::time::Instant::now();
    let (mut shown_a, mut shown_l, mut shown_s) = (0, 0, 0);
    // Every booster and ship sample on the flight's clock (their own clocks skip the coast
    // flown on rails), for the proof page.
    let (mut booster_rows, mut ship_rows) = (String::new(), String::new());
    let (mut seen_l, mut seen_s) = (0, 0);
    let mut done_at = None;
    let mut sun_next = 0.0;
    for i in 0..(5_000.0 * SIM_HZ) as usize {
        app.update();
        let now = app.world.resource::<SpaceClock>().seconds - t0;
        // Where the ship is under the Sun (latitude, the local hour angle from noon, the Sun's
        // height there): the film picks its launch time from these.
        if now >= sun_next {
            sun_next += 100.0;
            if let (Some(space), Some(at)) = (
                app.world.get_resource::<engine_space::SpaceState>(),
                app.world.get::<Transform>(ship),
            ) && let (Some(e), Some(sun)) = (space.body("Earth"), space.body("Sun"))
            {
                let k = (space.world_from_inertial.0 * e.spin).normalize();
                let u = (at.translation - e.world_position).normalize();
                let s = (sun.world_position - e.world_position).normalize();
                let (up, sp) = (u - k * u.dot(k), s - k * s.dot(k));
                let h = k.dot(sp.cross(up)).atan2(sp.dot(up));
                let (lat, lon, ground) = under(space, at.translation);
                if let Some(bg) = app.world.get::<BellyflopGuidance>(ship) {
                    let w = &bg.work;
                    eprintln!(
                        "entry t {now:6.0} {:?} to go {:7.0} km predicted {:7.0} km bank cos {:5.2} side {:+.0} kD {:.2e} kL {:.2e}",
                        bg.phase,
                        w.range_to_go_m / 1e3,
                        w.predicted_m / 1e3,
                        w.bank_cos,
                        w.bank_sign,
                        w.k_drag,
                        w.k_lift
                    );
                }
                eprintln!(
                    "sun t {now:6.0} lat {:7.2} hour {:7.2} dec {:6.2} sin_el {:6.3}  over {lat:6.2}, {lon:7.2}: ground {ground:6.0} m",
                    u.dot(k).asin().to_degrees(),
                    h.to_degrees(),
                    s.dot(k).asin().to_degrees(),
                    u.dot(s)
                );
            }
        }
        let a = app
            .world
            .get::<AscentGuidance>(ship)
            .expect("ascent")
            .clone();
        let m = app.world.get::<StarshipFlight>(ship).unwrap().clone();
        while shown_a < a.events.len() {
            let e = &a.events[shown_a];
            eprintln!(
                "ascent  {:<28} T+{:6.1} s  alt {:6.1} km  v {:6.0} m/s  γ {:5.1}°  m {:6.0} t",
                e.what,
                e.sample.t,
                e.sample.altitude_m / 1e3,
                e.sample.inertial_speed,
                e.sample.flight_path_deg,
                e.sample.mass_kg / 1e3
            );
            shown_a += 1;
        }
        let l = m
            .booster
            .and_then(|b| app.world.get::<LandingGuidance>(b))
            .cloned();
        if let Some(l) = &l {
            while seen_l < l.track.len() {
                let s = &l.track[seen_l];
                booster_rows += &format!(
                    "{:.1},{:.1},{:.1},{:.1},{:.2},{:.2},{:.0},{:.3},{:.0},{:.3},{:.3},{:.2},{:.1},{:?}\n",
                    now - (l.elapsed_s - s.t),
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
                seen_l += 1;
            }
            while shown_l < l.events.len() {
                let e = &l.events[shown_l];
                let s = &e.sample;
                eprintln!(
                    "booster {:<28} T+{:6.1} s  alt {:7.2} km  h {:8.1} m  range {:6.2} km  v {:6.1} m/s  climb {:7.1}  m {:5.0} t  M {:4.2}  miss {:7.0} m",
                    e.what,
                    now - (l.elapsed_s - s.t),
                    s.altitude_m / 1e3,
                    s.height_m,
                    s.range_m / 1e3,
                    s.speed,
                    s.climb,
                    s.mass_kg / 1e3,
                    s.mach,
                    s.predicted_miss_m
                );
                shown_l += 1;
            }
        }
        let b = app.world.get::<BellyflopGuidance>(ship).cloned();
        if let Some(b) = &b {
            while seen_s < b.track.len() {
                let s = &b.track[seen_s];
                ship_rows += &format!(
                    "{:.1},{:.1},{:.1},{:.2},{:.2},{:.0},{:.3},{:.1},{:.1},{:.0},{:.3},{:.0},{:.0},{:?}\n",
                    now - (b.elapsed_s - s.t),
                    s.altitude_m,
                    s.height_m,
                    s.speed,
                    s.climb,
                    s.q_pa,
                    s.mach,
                    s.aoa_deg,
                    s.tilt_deg,
                    s.heat_w_m2,
                    s.g_load,
                    s.mass_kg,
                    s.thrust_n,
                    s.phase
                );
                seen_s += 1;
            }
            while shown_s < b.events.len() {
                let e = &b.events[shown_s];
                let s = &e.sample;
                eprintln!(
                    "ship    {:<28} T+{:6.1} s  alt {:7.2} km  h {:8.1} m  v {:6.0} m/s  climb {:7.1}  M {:5.2}  q {:6.0} Pa  aoa {:5.1}°  tilt {:5.1}°  m {:5.0} t",
                    e.what,
                    now - (b.elapsed_s - s.t),
                    s.altitude_m / 1e3,
                    s.height_m,
                    s.speed,
                    s.climb,
                    s.mach,
                    s.q_pa,
                    s.aoa_deg,
                    s.tilt_deg,
                    s.mass_kg / 1e3
                );
                shown_s += 1;
            }
        }
        if i % (20.0 * SIM_HZ) as usize == 0 {
            let warp = app.world.resource::<SpaceClock>().warp;
            if let Some(s) = a.track.last() {
                eprintln!(
                    "  T+{:5.0} s {:?}: alt {:6.1} km, v {:5.0} m/s, γ {:5.1}°, m {:5.0} t, warp {warp} ({:.0} s wall)",
                    now,
                    a.phase,
                    s.altitude_m / 1e3,
                    s.inertial_speed,
                    s.flight_path_deg,
                    s.mass_kg / 1e3,
                    wall.elapsed().as_secs_f64()
                );
            }
            if let Some(r) = app.world.get::<engine_vehicles::rocket::Rocket>(ship) {
                eprintln!(
                    "    q {:5.0} Pa (max {:5.0}), throttle {:.2}",
                    r.telemetry.q_pa,
                    r.telemetry.max_q_pa,
                    app.world
                        .get::<engine::world::VehicleControls>(ship)
                        .map_or(0.0, |c| c.throttle)
                );
            }
            if let Some(s) = l.as_ref().and_then(|l| l.track.last()) {
                eprintln!(
                    "    booster {:?}: alt {:6.2} km, range {:6.2} km, v {:5.0} m/s, miss {:7.0} m",
                    s.phase,
                    s.altitude_m / 1e3,
                    s.range_m / 1e3,
                    s.speed,
                    s.predicted_miss_m
                );
            }
        }
        // The long coast flown on rails once the booster is home: up to the entry.
        let booster_done = l
            .as_ref()
            .is_some_and(|l| matches!(l.phase, LandingPhase::Landed | LandingPhase::Failed));
        let coasting = b.as_ref().is_some_and(|b| b.phase == BellyflopPhase::Coast);
        let alt = a.track.last().map_or(0.0, |s| s.altitude_m);
        let climb_or_high =
            a.track.last().is_some_and(|s| s.flight_path_deg > 0.0) || alt > 140_000.0;
        let warp = if booster_done && coasting && alt > 125_000.0 && climb_or_high {
            100.0
        } else {
            1.0
        };
        if app.world.resource::<SpaceClock>().warp != warp {
            app.world.resource_mut::<SpaceClock>().warp = warp;
        }
        let ship_done = b
            .as_ref()
            .is_some_and(|b| matches!(b.phase, BellyflopPhase::Down | BellyflopPhase::Failed));
        if (ship_done && booster_done)
            || l.as_ref().is_some_and(|l| l.phase == LandingPhase::Failed)
        {
            let at = *done_at.get_or_insert(i);
            if i > at + (5.0 * SIM_HZ) as usize {
                break;
            }
        }
    }
    let m = app.world.get::<StarshipFlight>(ship).unwrap().clone();
    let l = m
        .booster
        .and_then(|b| app.world.get::<LandingGuidance>(b))
        .cloned()
        .expect("the booster never came home");
    let b = app
        .world
        .get::<BellyflopGuidance>(ship)
        .cloned()
        .expect("the ship never started home");
    for s in l
        .track
        .iter()
        .filter(|s| s.phase == LandingPhase::LandingBurn)
    {
        eprintln!(
            "  burn t {:6.1}  h {:7.1} m  range {:6.1} m  across {:5.1}  climb {:6.1}  v {:6.1}  thrust {:5.2} MN  throttle {:.2}  tilt {:4.1}°  m {:5.0} t",
            s.t,
            s.height_m,
            s.range_m,
            (s.speed * s.speed - s.climb * s.climb).max(0.0).sqrt(),
            s.climb,
            s.speed,
            s.thrust_n / 1e6,
            s.throttle,
            s.tilt_deg,
            s.mass_kg / 1e3
        );
    }
    eprintln!("caught: {:?}  touchdown {:?}", m.caught, l.touchdown);
    // The game's Earth has its own seas and lands: the ship must come down in open sea there.
    let space = app.world.resource::<engine_space::SpaceState>();
    let at = app.world.get::<Transform>(ship).unwrap().translation;
    let (lat, lon, ground) = under(space, at);
    eprintln!("splashdown over {lat:.2}, {lon:.2}: the game's ground {ground:.0} m");
    let deepest_near = [(-0.2, 0.0), (0.2, 0.0), (0.0, -0.2), (0.0, 0.2)]
        .iter()
        .map(|(a, b)| ground_at(lat + a, lon + b))
        .fold(ground, f64::max);
    assert!(
        deepest_near < -30.0,
        "the ship comes down on land in the game ({deepest_near:.0} m within 20 km)"
    );
    if let Ok(dir) = std::env::var("ROCKET_PROOF_DIR") {
        let _ = std::fs::create_dir_all(&dir);
        let a = app.world.get::<AscentGuidance>(ship).unwrap();
        let mut csv = String::from(
            "t,altitude_m,downrange_m,inertial_speed,surface_speed,flight_path_deg,q_pa,mach,mass_kg,thrust_n,g\n",
        );
        for s in &a.track {
            csv += &format!(
                "{:.1},{:.1},{:.1},{:.2},{:.2},{:.2},{:.0},{:.3},{:.0},{:.0},{:.3}\n",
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
                s.axial_g
            );
        }
        let _ = std::fs::write(format!("{dir}/starship_ascent.csv"), csv);
        let _ = std::fs::write(
            format!("{dir}/starship_booster.csv"),
            "t,altitude_m,height_m,range_m,speed,climb,q_pa,mach,mass_kg,throttle,g,tilt_deg,miss_m,phase\n"
                .to_string()
                + &booster_rows,
        );
        let _ = std::fs::write(
            format!("{dir}/starship_ship.csv"),
            "t,altitude_m,height_m,speed,climb,q_pa,mach,aoa_deg,tilt_deg,heat_w_m2,g,mass_kg,thrust_n,phase\n"
                .to_string()
                + &ship_rows,
        );
    }
    eprintln!("splash: {:?}  peaks {:?}", b.splash, b.peaks());
    eprintln!(
        "Flight 5: MECO {} s, catch {} s, SECO {} s, entry {} s, splashdown {} s",
        flight::MECO_S,
        flight::CATCH_S,
        flight::SECO_S,
        flight::ENTRY_S,
        flight::SPLASHDOWN_S
    );
    let (_, miss) = m.caught.expect("the arms never caught the booster");
    let t = l.touchdown.expect("no touchdown");
    assert!(miss < 2.5, "caught {miss:.2} m off the arms' middle");
    assert!(
        t.sink_ms < 2.0,
        "came onto the arms at {:.2} m/s",
        t.sink_ms
    );
    assert!(t.tilt_deg < 3.0, "leaning {:.1}°", t.tilt_deg);
    let s = b.splash.expect("the ship never came down");
    assert!(s.sink_ms < 3.0, "splashdown at {:.1} m/s", s.sink_ms);
    assert!(s.tilt_deg < 10.0, "splashdown leaning {:.1}°", s.tilt_deg);
}
