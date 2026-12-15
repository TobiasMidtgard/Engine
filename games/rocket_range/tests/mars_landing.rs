//! A rover landed on Mars as Curiosity was in Gale crater (Mars Science Laboratory, 6 August
//! 2012): guided entry, the balance masses thrown off, the supersonic parachute, heat shield
//! and backshell away, powered descent and the sky crane, checked against the flight's
//! reconstruction (AAS 13-420, AAS 13-307).

use engine_vehicles::rocket::flight::piece_mass;
use engine_vehicles::rocket::{Rocket, shield};
use rocket_range::entry::EntryPlugin;
use rocket_range::mars::{MarsLanding, MarsPhase, MarsPlugin, msl, msl_design, part};
use rocket_range::{SeaLevel, sim_app};

/// The lander's parts all at once, as one rocket.
fn whole() -> Rocket {
    let d = msl_design();
    let n = d.parts.len();
    let mut r = Rocket::default();
    r.parts = (0..n).collect();
    r.assembly = engine_vehicles::rocket::design::Assembly::new(&d);
    r.fuel = d.parts.iter().map(|p| p.loaded_kg()).collect();
    r.engines = vec![Default::default(); n];
    r.chutes = vec![Default::default(); n];
    r.part_entities = vec![None; n];
    r.design = d;
    r
}

/// MSL's mass at entry, and its trim: the balance masses hold its centre of mass off the
/// axis so the aeroshell flies at the flight's lift-to-drag of 0.24; thrown off, it flies
/// straight.
#[test]
fn the_lander_weighs_and_trims_like_msl() {
    let r = whole();
    let d = &r.design;
    let (mass, com, _) = piece_mass(d, &r.parts, &r.fuel);
    println!("entry mass {mass:.0} kg, centre of mass {com:?}");
    assert!(
        (mass as f64 - msl::ENTRY_MASS_KG).abs() < 20.0,
        "{mass:.0} kg"
    );
    let (i, above, panels) = shield::of_piece(d, &r.parts).expect("aeroshell");
    assert_eq!(d.parts[i].part, part::HEAT_SHIELD);
    assert_eq!(above.map(|j| d.parts[j].part), Some(part::BACKSHELL));
    let p = &d.parts[i];
    let trim = shield::trim(&panels, p.rotation.inverse() * (com - p.position)).expect("trims");
    println!(
        "trim {:.1}° off the wind, lift-to-drag {:.3}, drag ratio {:.3}",
        trim.alpha.to_degrees(),
        trim.lift_to_drag,
        trim.drag_ratio
    );
    assert!(
        (trim.lift_to_drag as f64 - msl::LIFT_TO_DRAG).abs() < 0.03,
        "L/D {:.3}",
        trim.lift_to_drag
    );
    // Without the masses: straight into the wind.
    let ebm = d.slot(part::BALANCE_MASSES).unwrap();
    let rest: Vec<usize> = r.parts.iter().copied().filter(|&j| j != ebm).collect();
    let (_, com2, _) = piece_mass(d, &rest, &r.fuel);
    let lean = shield::trim(&panels, p.rotation.inverse() * (com2 - p.position));
    println!("without the masses: {lean:?}");
    assert!(lean.is_none_or(|t| t.lift_to_drag < 0.06));
}

/// From the entry interface to the rover standing in Gale crater.
#[test]
#[ignore = "flies the whole landing (a few minutes)"]
fn curiosity_lands_in_gale_crater() {
    let mut app = sim_app();
    app.add_plugins((EntryPlugin, MarsPlugin, rocket_range::mars::PlainPlugin));
    app.world
        .resource::<SeaLevel>()
        .set_body("Mars", msl::SITE_HEIGHT_M);
    app.update();
    let body = rocket_range::mars::spawn_at_entry(&mut app.world).expect("spawned at entry");
    let mut phase = MarsPhase::Entry;
    let mut last_note = 0;
    for _ in 0..(900.0 * rocket_range::SIM_HZ) as usize {
        app.update();
        let Some(m) = app.world.get::<MarsLanding>(body) else {
            continue;
        };
        for (t, n) in &m.notes[last_note..] {
            println!("{t:7.1} s  {n}");
        }
        last_note = m.notes.len();
        if m.phase != phase {
            phase = m.phase;
        }
        if phase == MarsPhase::Down {
            break;
        }
    }
    let m = app.world.get::<MarsLanding>(body).unwrap().clone();
    write_proof(&m);
    assert_eq!(m.phase, MarsPhase::Down, "the landing finished");
    let happened = |e: &str| m.events.iter().any(|(_, n)| n == e);
    assert!(!happened("impact"), "the descent stage hit the ground");
    for e in [
        "parachute",
        "heat shield away",
        "backshell away",
        "sky crane",
        "touchdown",
        "bridles cut",
    ] {
        assert!(happened(e), "no {e}");
    }
    // Against MSL's flight (AAS 13-420): a gentle touchdown, near the target, on about the
    // propellant it burned.
    let (down, across) = m.touchdown;
    assert!(
        down < 1.0 && across < 0.5,
        "touchdown {down:.2} down, {across:.2} across"
    );
    assert!(
        m.miss_m < 5_000.0,
        "landed {:.0} m from the target",
        m.miss_m
    );
    assert!(
        (150.0..360.0).contains(&m.propellant_used_kg),
        "burned {:.0} kg",
        m.propellant_used_kg
    );
    assert!(
        m.flyaway_m > 150.0,
        "the descent stage crashed {:.0} m away",
        m.flyaway_m
    );
}

fn write_proof(m: &MarsLanding) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/proof");
    let _ = std::fs::create_dir_all(&dir);
    let mut csv = String::from(
        "t,altitude_m,agl_m,speed_mps,sink_mps,mach,q_pa,g,bank_deg,throttle,propellant_kg,to_go_m,phase,tension_n,bridle_m,tilt_deg,point_err_deg\n",
    );
    for s in &m.log {
        csv.push_str(&format!(
            "{:.1},{:.1},{:.1},{:.2},{:.2},{:.3},{:.1},{:.3},{:.1},{:.3},{:.1},{:.0},{},{:.0},{:.2},{:.1},{:.1}\n",
            s.t,
            s.altitude_m,
            s.agl_m,
            s.speed_mps,
            s.sink_mps,
            s.mach,
            s.q_pa,
            s.g,
            s.bank_deg,
            s.throttle,
            s.propellant_kg,
            s.to_go_m,
            s.phase,
            s.tension_n,
            s.bridle_m,
            s.tilt_deg,
            s.point_err_deg
        ));
    }
    let _ = std::fs::write(dir.join("mars_log.csv"), csv);
    let at = |e: &str| {
        m.events
            .iter()
            .find(|(_, n)| n == e)
            .map_or(f64::NAN, |(t, _)| *t)
    };
    let summary = [
        ("peak_g", m.peak_g),
        ("reversals", m.reversals as f64),
        ("chute_s", m.chute.4),
        ("chute_mach", m.chute.0),
        ("chute_q_pa", m.chute.1),
        ("chute_alt_m", m.chute.2),
        ("chute_mps", m.chute.3),
        ("shield_s", at("heat shield away")),
        ("shield_mach", m.shield_off.0),
        ("shield_alt_m", m.shield_off.1),
        ("backshell_s", m.backshell.2),
        ("backshell_agl_m", m.backshell.0),
        ("backshell_mps", m.backshell.1),
        ("sky_crane_s", m.sky_crane.2),
        ("sky_crane_agl_m", m.sky_crane.0),
        ("sky_crane_mps", m.sky_crane.1),
        ("touchdown_s", at("touchdown")),
        ("touchdown_down_mps", m.touchdown.0),
        ("touchdown_across_mps", m.touchdown.1),
        ("propellant_kg", m.propellant_used_kg),
        ("landed_lat", m.landed.0),
        ("landed_lon", m.landed.1),
        ("miss_m", m.miss_m),
        ("flyaway_m", m.flyaway_m),
    ];
    let mut sum = String::from("key,value\n");
    for (k, v) in summary {
        sum.push_str(&format!("{k},{v:.4}\n"));
    }
    let _ = std::fs::write(dir.join("mars_summary.csv"), sum);
    let mut ev = String::from("t,event\n");
    for (t, e) in &m.events {
        ev.push_str(&format!("{t:.1},{e}\n"));
    }
    let _ = std::fs::write(dir.join("mars_events.csv"), ev);
    let mut notes = String::new();
    for (t, n) in &m.notes {
        notes.push_str(&format!("{t:.1}\t{n}\n"));
    }
    let _ = std::fs::write(dir.join("mars_notes.txt"), notes);
}
