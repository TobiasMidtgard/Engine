//! Apollo 11's lunar module Eagle from powered descent to Tranquility Base (20 July 1969):
//! braking, high gate, approach, the landing phase flown on past West crater, contact light,
//! checked against the flight's timeline (SP-4029; ALSJ).

use engine_space::SpaceClock;
use engine_vehicles::rocket::Rocket;
use engine_vehicles::rocket::flight::piece_mass;
use rocket_range::apollo::{
    ApolloPlugin, LmPhase, LunarLanding, LunarPlainPlugin, a11, clock_text, lm_design, pdi_t,
};
use rocket_range::{SeaLevel, sim_app};

/// Eagle's mass at powered descent and how its stages split.
#[test]
fn eagle_weighs_what_it_did() {
    let d = lm_design();
    let parts: Vec<usize> = (0..d.parts.len()).collect();
    let fuel: Vec<f32> = d.parts.iter().map(|p| p.loaded_kg()).collect();
    let (mass, com, _) = piece_mass(&d, &parts, &fuel);
    println!("at powered descent {mass:.0} kg, centre of mass {com:?}");
    assert!((mass - 14_985.0).abs() < 30.0, "{mass:.0} kg");
    let _ = Rocket::default();
}

/// From powered descent initiation to Eagle standing on its legs.
#[test]
#[ignore = "flies the whole descent (a few minutes)"]
fn eagle_lands_at_tranquility_base() {
    let mut app = sim_app();
    app.add_plugins((ApolloPlugin, LunarPlainPlugin));
    app.world
        .resource::<SeaLevel>()
        .set_body("Moon", a11::SITE_HEIGHT_M);
    app.world.resource_mut::<SpaceClock>().seconds = pdi_t();
    app.update();
    let body = rocket_range::apollo::spawn_at_pdi(&mut app.world).expect("spawned at PDI");
    let mut last_note = 0;
    let mut last_log = 0;
    for _ in 0..(1_000.0 * rocket_range::SIM_HZ) as usize {
        app.update();
        let Some(m) = app.world.get::<LunarLanding>(body) else {
            continue;
        };
        for (t, n) in &m.notes[last_note..] {
            println!("{} ({t:6.1} s)  {n}", clock_text(a11::PDI_S + t));
        }
        last_note = m.notes.len();
        if m.log.len() % 40 == 1 && m.log.len() != last_log {
            last_log = m.log.len();
            if let Some(s) = m.log.last() {
                println!(
                    "    t {:6.1}  h {:8.0}  to go {:9.0}  fwd {:7.1}  climb {:6.1}  thr {:.2}  pitch {:5.1}  prop {:6.0}",
                    s.t,
                    s.altitude_m,
                    s.to_go_m,
                    s.forward_mps,
                    s.climb_mps,
                    s.throttle,
                    s.pitch_deg,
                    s.propellant_kg
                );
            }
        }
        if matches!(m.phase, LmPhase::Down | LmPhase::Failed) {
            break;
        }
    }
    let m = app.world.get::<LunarLanding>(body).unwrap().clone();
    write_descent_proof(&m);
    assert_eq!(m.phase, LmPhase::Down, "Eagle landed");
    let real = |s: f64| s - a11::PDI_S;
    let near = |what: &str, got: f64, want: f64, tol: f64| {
        println!("{what}: {got:.1} (Eagle's {want:.1})");
        assert!(
            (got - want).abs() < tol,
            "{what}: {got:.1} against {want:.1}"
        );
    };
    near(
        "throttle-down, s",
        m.at("throttle-down").unwrap(),
        real(a11::THROTTLE_DOWN_S),
        15.0,
    );
    near("high gate, s", m.high_gate.0, real(a11::P64_S), 15.0);
    near(
        "high gate height, m",
        m.high_gate.1,
        a11::P64_ALTITUDE_M,
        400.0,
    );
    near("landing phase, s", m.low_gate.0, real(a11::P66_S), 15.0);
    near("contact light, s", m.contact_t, real(a11::CONTACT_S), 20.0);
    println!(
        "touchdown {:.2} m/s down, {:.2} across; {:.0} kg of descent propellant left (Eagle's {:.0}); {:.0} m from Tranquility Base",
        m.touchdown.0,
        m.touchdown.1,
        m.propellant_left_kg,
        a11::PROPELLANT_LEFT_KG,
        m.miss_m
    );
    assert!(m.touchdown.0 < 1.5 && m.touchdown.1 < 1.0);
    assert!(m.propellant_left_kg > 100.0);
    assert!(m.miss_m < 300.0, "{:.0} m off", m.miss_m);
}

/// The ascent flown ahead on a point mass reaches Eagle's orbit on Eagle's burn, and the
/// rendezvous plan made from it puts Columbia where the coelliptic sequence runs on Apollo
/// 11's times with Apollo 11's burns.
#[test]
fn the_climb_and_the_rendezvous_plan_like_apollo_11() {
    use engine::prelude::DVec3;
    use rocket_range::apollo::{a11_up, csm_state, plan_liftoff, plan_sequence};
    let mu = 4.902_800e12;
    let lon = a11::SITE.1.to_radians();
    let site = DVec3::new(lon.sin(), 0.0, lon.cos());
    let east = DVec3::Y.cross(site).normalize();
    let track = -east;
    let spin = DVec3::Y * 2.661_7e-6;
    let site_i = site * (1_737_400.0 + a11::SITE_HEIGHT_M);
    let plan = plan_liftoff(site_i, track, spin, mu, 4_885.0).expect("a plan");
    let (r, v) = plan.insertion;
    let c = engine_space::Conic::new(r, v, mu, 0.0);
    let nmi = |x: f64| (x - a11::APOLLO_RADIUS_M) / 1_852.0;
    println!(
        "cut-off {:.1} s (Eagle's {:.1}), {:.1} nmi up at {:.1} ft/s (10.0, 5,537.9); orbit {:.1} × {:.1} nmi (48.0 × 9.4); Columbia {:.1}° ahead at liftoff",
        plan.burn_s,
        a11_up::ASCENT_BURN_S,
        nmi(r.length()),
        v.length() / 0.3048,
        nmi(c.apoapsis()),
        nmi(c.periapsis()),
        plan.csm_u_deg
    );
    assert!((plan.burn_s - a11_up::ASCENT_BURN_S).abs() < 15.0);
    assert!((nmi(c.apoapsis()) - 48.0).abs() < 4.0);
    assert!((nmi(c.periapsis()) - 9.4).abs() < 2.0);
    let (cr, cv) = csm_state(site_i, track, mu, plan.csm_u_deg);
    let csm = engine_space::Conic::new(cr, cv, mu, 0.0).state_at(plan.burn_s);
    let csi_t = a11_up::CSI_S - a11_up::LIFTOFF_S - plan.burn_s;
    let s = plan_sequence(mu, (r, v), csm, csi_t, a11_up::CSI_DV_MPS).unwrap();
    let t0 = a11_up::LIFTOFF_S + plan.burn_s;
    println!(
        "CDH at {} ({:.2} m/s; Eagle's {} and {:.2}), TPI at {} (Eagle's {})",
        clock_text(t0 + s.cdh_t),
        s.cdh_dv.length(),
        clock_text(a11_up::CDH_S),
        a11_up::CDH_DV_MPS,
        clock_text(t0 + s.tpi_t),
        clock_text(a11_up::TPI_S)
    );
    assert!((t0 + s.tpi_t - a11_up::TPI_S).abs() < 5.0);
    assert!((t0 + s.cdh_t - a11_up::CDH_S).abs() < 600.0);
}

/// From Tranquility Base back to Columbia: liftoff, the climb to orbit, CSI, CDH, TPI, the
/// corrections, braking and docking, on Apollo 11's times.
#[test]
#[ignore = "flies the three and a half hours back to Columbia (a few minutes)"]
fn eagle_flies_back_up_to_columbia() {
    use rocket_range::apollo::{ApolloUpPlugin, LunarAscent, UpPhase, a11_up, clock_at_get};
    let mut app = sim_app();
    app.add_plugins((ApolloUpPlugin, LunarPlainPlugin));
    app.world
        .resource::<SeaLevel>()
        .set_body("Moon", a11::SITE_HEIGHT_M);
    app.world.resource_mut::<SpaceClock>().seconds = clock_at_get(a11_up::LIFTOFF_S - 30.0);
    app.update();
    let mission = rocket_range::apollo::spawn_on_surface(&mut app.world).expect("on the surface");
    let mut last_note = 0;
    let mut tilt_at_liftoff = None;
    for _ in 0..(14_000.0 * rocket_range::SIM_HZ) as usize {
        app.update();
        let m = app.world.get::<LunarAscent>(mission).unwrap();
        for (t, n) in &m.notes[last_note..] {
            println!("{}  {n}", clock_text(*t));
        }
        last_note = m.notes.len();
        if tilt_at_liftoff.is_none() && m.phase != UpPhase::Surface {
            let up = app
                .world
                .get::<engine::prelude::Transform>(m.lm)
                .unwrap()
                .rotation
                * engine::prelude::Vec3::Y;
            let s = app.world.resource::<engine_space::SpaceState>();
            let moon = s.body("Moon").unwrap().world_position;
            let p = app
                .world
                .get::<engine::prelude::Transform>(m.lm)
                .unwrap()
                .translation;
            tilt_at_liftoff = Some(up.as_dvec3().angle_between(p - moon).to_degrees());
        }
        if matches!(m.phase, UpPhase::Docked | UpPhase::Failed)
            || m.get(app.world.resource::<SpaceClock>().seconds) > a11_up::DOCKED_S + 3_600.0
        {
            break;
        }
    }
    let m = app.world.get::<LunarAscent>(mission).unwrap().clone();
    write_ascent_proof(&m, tilt_at_liftoff.unwrap_or(f64::NAN));
    let (ins_get, ins_h, ins_v, apo, peri) = m.insertion;
    let nmi = |x: f64| x / 1_852.0;
    println!(
        "Eagle upright to {:.2}° at liftoff; insertion {} at {:.1} nmi, {:.0} ft/s, {:.1} × {:.1} nmi (Eagle's {}, 10.0 nmi, 5,537.9 ft/s, 48.0 × 9.4); docked {} (Eagle's {})",
        tilt_at_liftoff.unwrap_or(f64::NAN),
        clock_text(ins_get),
        nmi(ins_h),
        ins_v / 0.3048,
        nmi(apo),
        nmi(peri),
        clock_text(a11_up::LIFTOFF_S + a11_up::ASCENT_BURN_S),
        clock_text(m.docked_get),
        clock_text(a11_up::DOCKED_S)
    );
    for b in &m.burns {
        println!(
            "  {} {:.2} m/s (planned {:.2}) at {}",
            b.name,
            b.flown_ms,
            b.planned_ms,
            clock_text(b.ignite)
        );
    }
    assert_eq!(m.phase, UpPhase::Docked);
    assert!(tilt_at_liftoff.unwrap() < 1.0, "stands upright at liftoff");
    assert!((ins_get - a11_up::LIFTOFF_S - a11_up::ASCENT_BURN_S).abs() < 15.0);
    assert!((nmi(apo) - 48.0).abs() < 4.0 && (nmi(peri) - 9.4).abs() < 2.0);
    // Each burn within a few seconds of Eagle's and of a like size.
    for b in &m.burns {
        let (at, size) = b.burn.apollo();
        assert!((b.ignite - at).abs() < 30.0, "{} on time", b.name);
        assert!(
            (b.flown_ms - size).abs() < size.max(1.0) * 0.5 + 0.5,
            "{} of a like size",
            b.name
        );
        assert!(
            (b.flown_ms - b.planned_ms).abs() < 0.05,
            "{} flown as planned",
            b.name
        );
    }
    assert!(
        (m.docked_get - a11_up::DOCKED_S).abs() < 900.0,
        "docked near 128:03"
    );
}

#[test]
#[ignore = "a sweep for tuning"]
fn sweep_csm_low_point() {
    use engine::prelude::DVec3;
    use rocket_range::apollo::{a11_up, csm_state_peri, plan_liftoff_peri, plan_sequence};
    let mu = 4.902_800e12;
    let lon = a11::SITE.1.to_radians();
    let site = DVec3::new(lon.sin(), 0.0, lon.cos());
    let east = DVec3::Y.cross(site).normalize();
    let track = -east;
    let spin = DVec3::Y * 2.661_7e-6;
    let site_i = site * (1_737_400.0 + a11::SITE_HEIGHT_M);
    for k in 0..36 {
        let peri = -180.0 + 10.0 * k as f64;
        let Some(plan) = plan_liftoff_peri(site_i, track, spin, mu, 4_885.0, peri) else {
            println!("peri {peri}: no plan");
            continue;
        };
        let (r, v) = plan.insertion;
        let (cr, cv) = csm_state_peri(site_i, track, mu, plan.csm_u_deg, peri);
        let csm = engine_space::Conic::new(cr, cv, mu, 0.0).state_at(plan.burn_s);
        let csi_t = a11_up::CSI_S - a11_up::LIFTOFF_S - plan.burn_s;
        let Some(s) = plan_sequence(mu, (r, v), csm, csi_t, a11_up::CSI_DV_MPS) else {
            continue;
        };
        let lm_cdh = {
            let c = engine_space::Conic::new(r, v, mu, 0.0).state_at(csi_t);
            let after = (c.0, c.1 + s.csi_dv);
            engine_space::Conic::new(after.0, after.1, mu, 0.0).state_at(s.cdh_t - csi_t)
        };
        let csm_cdh = engine_space::Conic::new(csm.0, csm.1, mu, 0.0).state_at(s.cdh_t);
        let co = (lm_cdh.0, lm_cdh.1 + s.cdh_dv);
        let lm_tpi = engine_space::Conic::new(co.0, co.1, mu, 0.0).state_at(s.tpi_t - s.cdh_t);
        let csm_tpi = engine_space::Conic::new(csm.0, csm.1, mu, 0.0).state_at(s.tpi_t);
        let period = engine_space::Conic::new(csm_tpi.0, csm_tpi.1, mu, 0.0)
            .period()
            .unwrap();
        let tpi = rocket_range::rendezvous::shoot(
            mu,
            lm_tpi,
            csm_tpi,
            130.0 / 360.0 * period,
            engine::prelude::DVec2::new(-100.0, 0.0),
            engine::prelude::DVec2::ZERO,
            true,
        )
        .map(|(d, _)| d.length());
        println!(
            "peri {peri:6.0}: u {:6.2}  dh {:5.2} nmi  CDH {:5.2} m/s at {}  TPI {:?} m/s range {:.1} km",
            plan.csm_u_deg,
            (csm_cdh.0.length() - lm_cdh.0.length()) / 1852.0,
            s.cdh_dv.length(),
            clock_text(a11_up::LIFTOFF_S + plan.burn_s + s.cdh_t),
            tpi,
            (csm_tpi.0 - lm_tpi.0).length() / 1e3
        );
    }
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

/// The descent's numbers for the rocketry page (apollo_descent*.csv).
fn write_descent_proof(m: &LunarLanding) {
    use std::fmt::Write;
    let mut t = String::from("t,h,to_go,fwd,climb,throttle,prop,pitch,phase\n");
    for s in &m.log {
        let _ = writeln!(
            t,
            "{:.1},{:.1},{:.0},{:.2},{:.2},{:.3},{:.0},{:.2},{}",
            s.t,
            s.altitude_m,
            s.to_go_m,
            s.forward_mps,
            s.climb_mps,
            s.throttle,
            s.propellant_kg,
            s.pitch_deg,
            s.phase
        );
    }
    write_proof_file("apollo_descent.csv", &t);
    let mut e = String::from("what,t\n");
    for (t, w) in &m.events {
        let _ = writeln!(e, "{},{t:.2}", w.replace(',', ";"));
    }
    for (k, v) in [
        ("high gate h", m.high_gate.1),
        ("high gate fwd", m.high_gate.2),
        ("high gate to go", m.high_gate.4),
        ("p66 h", m.low_gate.1),
        ("p66 fwd", m.low_gate.2),
        ("contact", m.contact_t),
        ("stop", m.stop_t),
        ("sink", m.touchdown.0),
        ("drift", m.touchdown.1),
        ("miss", m.miss_m),
        ("left kg", m.propellant_left_kg),
        ("peak tilt", m.peak_tilt_deg),
    ] {
        let _ = writeln!(e, "{k},{v:.3}");
    }
    write_proof_file("apollo_descent_events.csv", &e);
    let notes: Vec<String> = m
        .notes
        .iter()
        .map(|(t, n)| format!("{}  {n}", clock_text(a11::PDI_S + t)))
        .collect();
    write_proof_file("apollo_descent_notes.txt", &notes.join("\n"));
}

/// The flight back up's numbers for the rocketry page (apollo_up*.csv).
fn write_ascent_proof(m: &rocket_range::apollo::LunarAscent, tilt: f64) {
    use std::fmt::Write;
    let mut t = String::from("get,h,dh,along,across,range\n");
    for s in &m.log {
        let _ = writeln!(
            t,
            "{:.1},{:.0},{:.0},{:.0},{:.0},{:.0}",
            s.get, s.altitude_m, s.rel.x, s.rel.y, s.rel.z, s.range_m
        );
    }
    write_proof_file("apollo_up_track.csv", &t);
    let mut b = String::from("name,ignite,cutoff,planned_ms,flown_ms,range_m,apollo_t,apollo_ms\n");
    for r in &m.burns {
        let (at, size) = r.burn.apollo();
        let _ = writeln!(
            b,
            "{},{:.1},{:.1},{:.3},{:.3},{:.0},{at:.1},{size:.3}",
            r.name, r.ignite, r.cutoff, r.planned_ms, r.flown_ms, r.range_m
        );
    }
    write_proof_file("apollo_up_burns.csv", &b);
    let mut e = String::from("what,value\n");
    for (t, w) in &m.events {
        let _ = writeln!(e, "{},{t:.2}", w.replace(',', ";"));
    }
    let (ig, ih, iv, ia, ip) = m.insertion;
    for (k, v) in [
        ("insertion get", ig),
        ("insertion h", ih),
        ("insertion v", iv),
        ("insertion apo", ia),
        ("insertion peri", ip),
        ("liftoff get", m.liftoff_get),
        ("docked get", m.docked_get),
        ("tilt at liftoff", tilt),
    ] {
        let _ = writeln!(e, "{k},{v:.3}");
    }
    write_proof_file("apollo_up_events.csv", &e);
    let notes: Vec<String> = m
        .notes
        .iter()
        .map(|(t, n)| format!("{}  {n}", clock_text(*t)))
        .collect();
    write_proof_file("apollo_up_notes.txt", &notes.join("\n"));
}
