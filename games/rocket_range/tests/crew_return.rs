//! The crew ship comes home from the station: undocking, the deorbit burn, module separation,
//! guided entry, parachutes and the soft landing by the range, checked against Soyuz MS-26's
//! return (April 2025) and ESA's timeline of a Soyuz return.

use engine::prelude::*;
use engine_space::SpaceClock;
use engine_vehicles::craft::{compile, presets, resolve};
use engine_vehicles::rocket::docking::Docked;
use engine_vehicles::rocket::{Rocket, RocketDesign};
use rocket_range::crew_return::{CrewReturn, CrewReturnPlugin, ReturnPhase, ms26};
use rocket_range::sim_app;

fn design(craft: &engine_vehicles::craft::CraftDesign) -> RocketDesign {
    compile::rocket_design(craft, &resolve(craft))
}

fn clock(app: &App) -> f64 {
    app.world.resource::<SpaceClock>().seconds
}

/// The crew ship's own staging after it leaves: the service module let go, the parachutes, the
/// soft-landing motor, in that order.
#[test]
fn the_crew_ship_carries_what_it_needs_to_come_home() {
    let d = design(&presets::crew_ship_alone());
    let seq = d.sequence();
    let kinds: Vec<Vec<engine_vehicles::rocket::PartKind>> = seq
        .iter()
        .map(|e| {
            e.activate
                .iter()
                .filter_map(|p| d.slot(*p))
                .map(|s| d.parts[s].kind)
                .collect()
        })
        .collect();
    println!("{kinds:?}");
    use engine_vehicles::rocket::PartKind as K;
    let at = |k: K| kinds.iter().position(|e| e.contains(&k)).expect("staged");
    assert!(at(K::Engine) < at(K::Decoupler));
    assert!(at(K::Decoupler) < at(K::Parachute));
    let chutes: Vec<f32> = d
        .parts
        .iter()
        .filter_map(|p| p.parachute.as_ref())
        .map(|c| c.area_m2)
        .collect();
    assert_eq!(chutes.len(), 4, "a drogue and three mains");
    let main = chutes.iter().copied().fold(0.0f32, f32::max);
    assert!(
        (800.0..1_200.0).contains(&main),
        "35.7 m mains, Orion's size: {main}"
    );
    assert!(
        d.parts.iter().any(|p| p
            .engine
            .as_ref()
            .is_some_and(|e| e.propellant == engine_vehicles::rocket::Propellant::Solid)),
        "a soft-landing motor"
    );
}

/// The station in orbit and the crew ship docked at its visitors' port.
fn docked_stack(app: &mut App) -> (Entity, usize) {
    let (station, port) =
        rocket_range::crew_return::spawn_docked(&mut app.world, false).expect("spawned");
    for _ in 0..240 {
        app.update();
        if app.world.get::<Docked>(station).is_some() {
            break;
        }
    }
    assert!(app.world.get::<Docked>(station).is_some(), "docked");
    (station, port)
}

/// The whole return, from docked at the station to standing on the ground by the range.
#[test]
#[ignore = "flies the return, days of waiting at the station warped by (minutes): cargo test --release -p rocket_range --test crew_return -- --ignored"]
fn the_crew_ship_comes_home_and_lands_by_the_range() {
    let wall = std::time::Instant::now();
    let mut app = sim_app();
    app.add_plugins((
        rocket_range::rendezvous::CrewMissionPlugin,
        rocket_range::entry::EntryPlugin,
        CrewReturnPlugin,
    ));
    let (station, port) = docked_stack(&mut app);
    let now = clock(&app);
    let mission = app.world.spawn(CrewReturn::new(station, port, now)).id();
    let mut seen = 0;
    let mut frames = 0u64;
    loop {
        app.update();
        frames += 1;
        let m = app.world.get::<CrewReturn>(mission).unwrap();
        for n in &m.notes[seen..] {
            println!("{n}   ({:.0} s wall)", wall.elapsed().as_secs_f64());
        }
        seen = m.notes.len();
        if frames.is_multiple_of(1_800)
            && let Some(s) = m.track.last()
        {
            println!(
                "  U+{:6.0} s {:?}: {:8.2} km up, {:7.1} m/s, {:4.2} g, station {:8.2} km, perigee {:6.1} km, warp {}   ({:.0} s wall)",
                s.t,
                m.phase,
                s.altitude_m / 1e3,
                s.speed_ms,
                s.g,
                s.range_station_m / 1e3,
                s.perigee_m / 1e3,
                app.world.resource::<SpaceClock>().warp,
                wall.elapsed().as_secs_f64()
            );
        }
        if matches!(m.phase, ReturnPhase::Down | ReturnPhase::Failed) || frames > 3_000_000 {
            break;
        }
    }
    let m = app.world.get::<CrewReturn>(mission).unwrap().clone();
    for (t, e) in &m.events {
        println!("U+{} {e}", rocket_range::rendezvous::clock_text(*t));
    }
    println!(
        "deorbit {:.2} m/s (planned {:.2}); peak {:.2} g; drogue {:.0} → {:.0} m/s; main {:.2} m/s; motor at {:.2} m; touchdown {:.2} m/s, {:.2} km from the site, U+{}",
        m.deorbit_ms,
        m.deorbit_planned_ms,
        m.peak_g,
        m.drogue_from_ms,
        m.drogue_to_ms,
        m.main_ms,
        m.motor_height_m,
        m.touchdown_ms,
        m.miss_m / 1e3,
        rocket_range::rendezvous::clock_text(m.landed_s)
    );
    write_proof(&m);
    assert_eq!(m.phase, ReturnPhase::Down, "{:?}", m.notes);
    // ESA's timeline: the deorbit burn at U+2:29, almost five minutes; module separation
    // U+2:57, entry interface U+3:00, parachute U+3:08, touchdown U+3:23.
    let near = |what: &str, want: f64, within: f64| {
        let at = m.event_at(what).unwrap_or(f64::NAN);
        assert!(
            (at - want).abs() < within,
            "{what} at U+{} (Soyuz U+{})",
            rocket_range::rendezvous::clock_text(at),
            rocket_range::rendezvous::clock_text(want)
        );
    };
    near("deorbit burn", ms26::DEORBIT_S, 120.0);
    near("module separation", ms26::MODULE_SEPARATION_S, 600.0);
    near("entry interface", ms26::ENTRY_S, 600.0);
    near("drogue", ms26::PARACHUTE_S, 600.0);
    near("touchdown", ms26::LANDING_S, 900.0);
    assert!(
        (m.deorbit_ms - m.deorbit_planned_ms).abs() < 1.0,
        "{} of {}",
        m.deorbit_ms,
        m.deorbit_planned_ms
    );
    assert!((100.0..160.0).contains(&m.deorbit_ms), "{}", m.deorbit_ms);
    // Four to five g at the peak (a little either way).
    assert!((3.0..6.0).contains(&m.peak_g), "peak {:.2} g", m.peak_g);
    // The drogue from about 230 to about 80 m/s; the main near 7 m/s; touchdown soft.
    assert!(
        (150.0..320.0).contains(&m.drogue_from_ms),
        "{}",
        m.drogue_from_ms
    );
    assert!(
        (50.0..120.0).contains(&m.drogue_to_ms),
        "{}",
        m.drogue_to_ms
    );
    assert!((5.5..9.5).contains(&m.main_ms), "{}", m.main_ms);
    assert!(m.touchdown_ms < 3.0, "touchdown {:.2} m/s", m.touchdown_ms);
    // On the plain by the range.
    assert!(m.miss_m < 5_000.0, "{:.0} m from the site", m.miss_m);
    let ship = m.ship.expect("the ship");
    let r = app.world.get::<Rocket>(ship).unwrap();
    assert!(
        r.parts
            .iter()
            .all(|&i| r.design.parts[i].kind != engine_vehicles::rocket::PartKind::Tank),
        "the service module left behind"
    );
}

/// The return's record for the proof page (`ROCKET_PROOF_DIR`).
fn write_proof(m: &CrewReturn) {
    let Ok(dir) = std::env::var("ROCKET_PROOF_DIR") else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let mut csv = String::from("t,altitude_m,speed_ms,g,range_station_m,perigee_m\n");
    for s in &m.track {
        csv += &format!(
            "{:.1},{:.1},{:.2},{:.3},{:.1},{:.1}\n",
            s.t, s.altitude_m, s.speed_ms, s.g, s.range_station_m, s.perigee_m
        );
    }
    let _ = std::fs::write(format!("{dir}/return_track.csv"), csv);
    let mut csv =
        String::from("t,altitude_m,speed_ms,g,bank_deg,range_to_go_m,crossrange_m,flux_w_m2\n");
    for s in &m.entry {
        csv += &format!(
            "{:.1},{:.1},{:.2},{:.3},{:.1},{:.1},{:.1},{:.0}\n",
            s.t,
            s.altitude_m,
            s.speed_mps,
            s.g,
            s.bank_deg,
            s.range_to_go_m,
            s.crossrange_m,
            s.flux_w_m2
        );
    }
    let _ = std::fs::write(format!("{dir}/return_entry.csv"), csv);
    let mut csv = String::from("what,t\n");
    for (t, e) in &m.events {
        csv += &format!("{e},{t:.1}\n");
    }
    let _ = std::fs::write(format!("{dir}/return_events.csv"), csv);
    let p = m.plan.unwrap_or_default();
    let csv = format!(
        "days_docked,passes,deorbit_ms,deorbit_planned_ms,deorbit_from_s,deorbit_to_s,deorbit_range_m,separation_ms,peak_g,drogue_from_ms,drogue_to_ms,main_ms,motor_height_m,touchdown_ms,miss_m,landed_s,lat,lon,sun_deg,cross_m,aim_off_m\n\
         {:.2},{},{:.3},{:.3},{:.1},{:.1},{:.1},{:.3},{:.3},{:.2},{:.2},{:.3},{:.3},{:.3},{:.1},{:.1},{:.5},{:.5},{:.1},{:.1},{:.1}\n",
        (m.undock_at - m.earliest) / 86_400.0,
        p.passes,
        m.deorbit_ms,
        m.deorbit_planned_ms,
        m.deorbit_from,
        m.deorbit_to,
        m.deorbit_range_m,
        m.separation_ms,
        m.peak_g,
        m.drogue_from_ms,
        m.drogue_to_ms,
        m.main_ms,
        m.motor_height_m,
        m.touchdown_ms,
        m.miss_m,
        m.landed_s,
        m.landed_lat_deg,
        m.landed_lon_deg,
        p.sun_deg,
        p.cross_m,
        m.aim_off_m
    );
    let _ = std::fs::write(format!("{dir}/return_summary.csv"), csv);
    let _ = std::fs::write(format!("{dir}/return_notes.txt"), m.notes.join("\n"));
}

/// The return's plan turns the planet forward in time as the space module does.
#[test]
fn the_plan_turns_the_earth_as_the_world_does() {
    use rocket_range::crew_return::EarthNow;
    let mut app = sim_app();
    let t0 = clock(&app);
    let now = EarthNow::from_space(app.world.resource::<engine_space::SpaceState>(), t0).unwrap();
    app.world.resource_mut::<SpaceClock>().warp = 1_000.0;
    for _ in 0..120 {
        app.update();
    }
    let t1 = clock(&app);
    let space = app.world.resource::<engine_space::SpaceState>();
    let e = space.body("Earth").unwrap();
    let actual = e.orientation.inverse();
    let planned = now.to_body(t1);
    let p = DVec3::new(0.3, 0.5, 0.8).normalize();
    let err = (actual * p).angle_between(planned * p).to_degrees();
    println!("{:.0} s on: planned against actual {err:.4}°", t1 - t0);
    assert!(err < 0.05, "{err}°");
}

/// The capsule after module separation: its heat shield is its bottom (so the air works on
/// the shield's face) and it trims at an angle with lift.
#[test]
fn the_capsule_alone_trims_with_lift() {
    use engine_vehicles::rocket::PartKind as K;
    let d = design(&presets::crew_ship_alone());
    let n = d.parts.len();
    let mut r = Rocket::default();
    r.parts = (0..n).collect();
    r.assembly = engine_vehicles::rocket::design::Assembly::new(&d);
    r.fuel = vec![0.0; n];
    r.engines = vec![Default::default(); n];
    r.chutes = vec![Default::default(); n];
    r.part_entities = vec![None; n];
    r.design = d;
    let cabin = rocket_range::crew_return::capsule_parts(&r, None);
    rocket_range::crew_return::trim_ballast(&mut r, &cabin);
    let d = &r.design;
    let bottom = |j: usize| d.parts[j].position.y - 0.5 * d.parts[j].length_m;
    let shield = engine_vehicles::rocket::flight::shield_part(d, &cabin).expect("shield");
    for &i in &cabin {
        let p = &d.parts[i];
        println!(
            "{:?} {} at {:?} bottom {:.2} r {:.2} top r {:.2} len {:.2} shield {:?}",
            p.kind,
            p.name,
            p.position,
            bottom(i),
            p.radius_m,
            p.top_radius(),
            p.length_m,
            p.heat_shield.as_ref().map(|h| h.nose_radius_m)
        );
    }
    for &i in &cabin {
        assert!(
            i == shield || bottom(i) > bottom(shield) - 0.01,
            "{:?} hangs below the shield",
            d.parts[i].kind
        );
    }
    assert!(!cabin.iter().any(|&i| d.parts[i].kind == K::Tank));
    let (_, com, _) = engine_vehicles::rocket::flight::piece_mass(d, &cabin, &r.fuel);
    let p = &d.parts[shield];
    let com_part = p.rotation.inverse() * (com - p.position);
    let (_, above, panels) = engine_vehicles::rocket::shield::of_piece(d, &cabin).unwrap();
    assert!(above.is_some(), "the capsule's cone over its shield");
    let trim = engine_vehicles::rocket::shield::trim(&panels, com_part).expect("trims");
    println!(
        "com {com_part:?} {trim:?} alpha {:.1}°",
        trim.alpha.to_degrees()
    );
    assert!(
        (15.0..35.0).contains(&trim.alpha.to_degrees()),
        "Soyuz trims about 25° off the wind: {trim:?}"
    );
    assert!((0.2..0.35).contains(&trim.lift_to_drag), "{trim:?}");
}
