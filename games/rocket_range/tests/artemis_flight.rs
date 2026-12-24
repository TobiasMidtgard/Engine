//! Artemis I flown: SLS's climb from the pad to the first orbit, checked against the
//! flight's timeline (booster separation at 2:12, the abort tower off at 3:16, core stage
//! cut-off at 8:03 into a 30 × 1,800 km orbit).

use engine::prelude::*;
use engine_space::SpaceClock;
use engine_vehicles::rocket::{AscentGuidance, AscentPhase, Rocket, stage_stats};
use rocket_range::artemis::{launch_t, sls_ascent, sls_design};
use rocket_range::{SIM_HZ, sim_app, spawn_on_pad};

/// The ship's position and velocity against Earth (inertial axes).
fn earth_state(app: &mut App, ship: Entity) -> (DVec3, DVec3) {
    use engine::world::Gravity;
    use engine::world::physics::Velocity;
    let space = app.world.resource::<engine_space::SpaceState>().clone();
    let gravity = app.world.resource::<Gravity>().clone();
    let anchor = &space.bodies[space.anchor.unwrap()];
    let earth = space.body("Earth").unwrap();
    let p = app.world.get::<Transform>(ship).unwrap().translation;
    let vel = app.world.get::<Velocity>(ship).unwrap().linear;
    let r = space.to_inertial(p);
    let v = space.world_from_inertial.0.inverse() * gravity.inertial_velocity(p, vel)
        + anchor.inertial_velocity;
    (r - earth.inertial_position, v - earth.inertial_velocity)
}

fn clock(app: &App) -> f64 {
    app.world.resource::<SpaceClock>().seconds
}

/// The stack's stages, as the design works them out.
#[test]
fn the_stack_has_sls_stages() {
    let d = sls_design();
    let stats = stage_stats(&d, 9.81, 101_325.0);
    for st in &stats {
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
    let lift = stats.iter().find(|s| s.stage == 1).unwrap();
    assert!(
        (lift.mass_start_kg - 2_600_000.0).abs() < 60_000.0,
        "liftoff mass {}",
        lift.mass_start_kg
    );
    assert!(lift.twr_start > 1.15, "{}", lift.twr_start);
}

/// From the pad to the first orbit.
#[test]
#[ignore = "flies the climb (a minute or two): cargo test --release -p rocket_range --test artemis_flight ascent -- --ignored --nocapture"]
fn ascent_to_the_first_orbit() {
    let mut app = sim_app();
    app.world.resource_mut::<SpaceClock>().seconds = launch_t() - 6.4;
    app.update();
    let ship = spawn_on_pad(&mut app, &sls_design());
    let mut guide = sls_ascent();
    if let Ok(h) = std::env::var("HANDOVER") {
        guide.handover_gamma_deg = h.parse().unwrap();
    }
    app.world.entity_mut(ship).insert(guide);
    let mut seen = 0;
    let mut next_print = 0.0;
    let t0 = clock(&app);
    for _ in 0..(900.0 * SIM_HZ) as usize {
        app.update();
        let g = app.world.get::<AscentGuidance>(ship).unwrap().clone();
        for e in &g.events[seen..] {
            println!(
                "  T+{:6.1} s {:<44} {:7.1} km {:6.0} m/s  q {:5.1} kPa  {:4.2} g",
                e.sample.t,
                e.what,
                e.sample.altitude_m / 1e3,
                e.sample.inertial_speed,
                e.sample.q_pa / 1e3,
                e.sample.axial_g,
            );
        }
        seen = g.events.len();
        if let Some(x) = g.track.last()
            && x.t >= next_print
        {
            next_print = x.t + 10.0;
            let r = app.world.get::<Rocket>(ship).unwrap();
            println!(
                "    T+{:5.0} {:6.1} km  vi {:5.0}  gamma {:5.1}  q {:5.1} kPa  {:4.2} g  {:5.0} t  {:?} {:?}",
                x.t,
                x.altitude_m / 1e3,
                x.inertial_speed,
                x.flight_path_deg,
                x.q_pa / 1e3,
                x.axial_g,
                r.telemetry.mass_kg / 1e3,
                x.phase,
                g.steering
            );
        }
        if matches!(g.phase, AscentPhase::Orbit | AscentPhase::Failed) {
            break;
        }
    }
    let g = app.world.get::<AscentGuidance>(ship).unwrap().clone();
    let (rr, vv) = earth_state(&mut app, ship);
    let o = engine_space::Conic::new(rr, vv, 3.986_004_418e14, 0.0);
    let r = app.world.get::<Rocket>(ship).unwrap();
    println!(
        "end: {:?} at {:.0} s; orbit {:.0} x {:.0} km; {:.0} t; next press {}",
        g.phase,
        clock(&app) - t0,
        (o.periapsis() - 6_371e3) / 1e3,
        (o.apoapsis() - 6_371e3) / 1e3,
        r.telemetry.mass_kg / 1e3,
        r.next_stage
    );
    assert_eq!(g.phase, AscentPhase::Orbit);
}

/// The whole flight: from the pad, by itself, to the distant retrograde orbit and home.
#[test]
#[ignore = "flies the whole of Artemis I (many minutes): cargo test --release -p rocket_range --test artemis_flight whole -- --ignored --nocapture"]
fn whole_flight_to_the_dro_and_home() {
    use rocket_range::entry::EntryPlugin;
    use rocket_range::mission::{MoonMission, MoonMissionPlugin, MoonPhase, TripBodies};
    let wall = std::time::Instant::now();
    let mut app = sim_app();
    app.add_plugins((MoonMissionPlugin, EntryPlugin));
    app.world.resource_mut::<SpaceClock>().seconds = launch_t() - 6.4;
    app.update();
    let bodies = TripBodies::from_world(&mut app.world).expect("Earth and Moon");
    app.insert_resource(bodies);
    let ship = spawn_on_pad(&mut app, &sls_design());
    app.world.entity_mut(ship).insert(sls_ascent());
    for _ in 0..(900.0 * SIM_HZ) as usize {
        app.update();
        let g = app.world.get::<AscentGuidance>(ship).unwrap();
        if matches!(g.phase, AscentPhase::Orbit | AscentPhase::Failed) {
            break;
        }
    }
    let g = app.world.get::<AscentGuidance>(ship).unwrap().clone();
    for e in &g.events {
        println!("  T+{:6.1} s {}", e.sample.t, e.what);
    }
    assert_eq!(g.phase, AscentPhase::Orbit, "no first orbit");
    let launch = launch_t();
    let mut m = MoonMission::artemis_i();
    m.wait_for_plans = true;
    app.world.entity_mut(ship).insert(m);
    let (mut seen, mut frames) = (0, 0u64);
    let give_up = launch + 27.0 * 86_400.0;
    let mut far = (0.0f64, 0.0f64);
    loop {
        app.update();
        frames += 1;
        let m = app.world.get::<MoonMission>(ship).expect("mission");
        for n in &m.notes[seen..] {
            println!("{n}   ({:.0} s wall)", wall.elapsed().as_secs_f64());
        }
        seen = m.notes.len();
        if let Some((t, re, _)) = m.seen_earth()
            && re.length() > far.1
        {
            far = (t, re.length());
        }
        if frames.is_multiple_of(1_200)
            && let Some(b) = m.burn_progress()
        {
            let r = app.world.get::<Rocket>(ship).unwrap();
            println!(
                "  {}: {:.1} m/s flown{}, {:.0} × {:.0} km, thrust {:.0} kN, mass {:.1} t, prop {:.1} t",
                b.name,
                b.flown_dv,
                if b.left_ms.is_finite() {
                    format!(", {:.1} left", b.left_ms)
                } else {
                    String::new()
                },
                b.low_m / 1e3,
                b.high_m / 1e3,
                r.telemetry.thrust_n / 1e3,
                r.telemetry.mass_kg / 1e3,
                r.telemetry.propellant_kg / 1e3
            );
        }
        if m.phase == MoonPhase::Entry
            && frames.is_multiple_of(600)
            && let Some(s) = m.entry_now
        {
            println!(
                "  entry {:4.0} s: {:6.1} km, {:6.0} m/s, {:5.2} g, bank {:7.1}°, {:6.0} km to go",
                s.t,
                s.altitude_m / 1e3,
                s.speed_mps,
                s.g,
                s.bank_deg,
                s.range_to_go_m / 1e3
            );
        }
        if matches!(m.phase, MoonPhase::Arrived | MoonPhase::Failed)
            || clock(&app) > give_up
            || frames > 3_000_000
        {
            break;
        }
    }
    let m = app.world.get::<MoonMission>(ship).unwrap().clone();
    println!(
        "{frames} frames, {:.2} days, {:.0} s wall; farthest from Earth {:.0} km at {}",
        (clock(&app) - launch) / 86_400.0,
        wall.elapsed().as_secs_f64(),
        far.1 / 1e3,
        rocket_range::shuttle::utc_text(far.0)
    );
    for b in &m.burns {
        println!(
            "{:<6} planned {:8.1} m/s  flown {:8.1} m/s  {:6.1} s  orbit {:9.1} × {:9.1} km  at {}",
            b.name,
            b.planned_dv,
            b.flown_dv,
            b.cutoff - b.ignite,
            b.low_m / 1e3,
            b.high_m.min(1e12) / 1e3,
            rocket_range::shuttle::utc_text(b.ignite)
        );
    }
    assert_eq!(m.phase, MoonPhase::Arrived, "{:#?}", m.notes);
    // Against the flight.
    let flown = |name: &str| m.burns.iter().find(|b| b.name == name).map(|b| b.flown_dv);
    let tli = flown("TLI").expect("a TLI");
    assert!(tli < 3_000.0, "TLI {tli:.0} m/s");
    let opf = flown("OPF").expect("an OPF");
    assert!((150.0..280.0).contains(&opf), "OPF {opf:.0} m/s");
    assert!(flown("DRI").is_some() && flown("DRD").is_some() && flown("RPF").is_some());
    assert!(
        (far.1 / rocket_range::artemis::a1::FARTHEST_M - 1.0).abs() < 0.03,
        "farthest from Earth {:.0} km (real 432,210)",
        far.1 / 1e3
    );
    let mut csv = String::from("name,planned_ms,flown_ms,burn_s,low_km,high_km,ignite_utc,met_d\n");
    for b in &m.burns {
        csv += &format!(
            "{},{:.1},{:.1},{:.1},{:.1},{:.1},{},{:.4}\n",
            b.name,
            b.planned_dv,
            b.flown_dv,
            b.cutoff - b.ignite,
            b.low_m / 1e3,
            b.high_m.min(1e12) / 1e3,
            rocket_range::shuttle::utc_text(b.ignite),
            (b.ignite - launch) / 86_400.0
        );
    }
    csv += &format!(
        "FAR,0,0,0,{:.0},0,{},{:.4}\n",
        far.1 / 1e3,
        rocket_range::shuttle::utc_text(far.0),
        (far.0 - launch) / 86_400.0
    );
    proof_file("artemis_burns.csv", &csv);
    let landing = m.landing.expect("a splashdown");
    println!(
        "splashdown at {:.2}°, {:.2}°, {:.2} nmi from the target, {:.1} m/s, {:.2} days after launch",
        landing.lat_deg,
        landing.lon_deg,
        landing.miss_m / 1_852.0,
        landing.speed_mps,
        (m.entry.map_or(0.0, |e| e.t) + landing.t - launch) / 86_400.0
    );
    assert!(
        landing.miss_m < 5.0 * 1_852.0,
        "{:.1} nmi off",
        landing.miss_m / 1_852.0
    );
}

/// Orion's skip entry from the flight's own entry interface to its splash point, 3,177 nmi
/// on: the entry guidance flies the lift up out of the first dip, over the skip's top and
/// down to the parachutes.
#[test]
#[ignore = "flies the skip entry (a minute): cargo test --release -p rocket_range --test artemis_flight skip -- --ignored --nocapture"]
fn orion_skips_home_to_its_splash_point() {
    use engine::world::physics::Velocity;
    use engine::world::{Gravity, SimulationFocus};
    use engine_space::{SpaceState, dir_from_lat_lon, travel_to};
    use engine_vehicles::rocket::spawn;
    use rocket_range::artemis::{ARTEMIS_I_ENTRY, orion_cm_design};
    use rocket_range::entry::{EntryGuidance, EntryPhase, EntryPlugin};
    const FT: f64 = 0.3048;
    const NMI: f64 = 1_852.0;
    let a = ARTEMIS_I_ENTRY;
    let mut app = sim_app();
    app.add_plugins(EntryPlugin);
    app.world.resource_mut::<SpaceClock>().seconds =
        rocket_range::artemis::utc(rocket_range::artemis::a1::EI_UTC);
    app.update();
    let design = orion_cm_design();
    let body = {
        let mut commands = app.world.commands();
        let s = spawn(&mut commands, &design, Transform::default());
        commands.entity(s.body).insert(SimulationFocus::default());
        s.body
    };
    app.world.flush();
    app.update();
    travel_to(&mut app.world, "Earth", a.lat_deg, a.lon_deg, 121_920.0).unwrap();
    for _ in 0..3 {
        app.update();
    }
    let (v_world, nose) = {
        let space = app.world.resource::<SpaceState>();
        let g = app.world.resource::<Gravity>();
        let earth = space.body("Earth").unwrap();
        let p = app.world.get::<Transform>(body).unwrap().translation;
        let up = (p - earth.world_position).normalize();
        let pole = earth.world_rotation * DVec3::Y;
        let east = pole.cross(up).normalize();
        let north = up.cross(east);
        let (gamma, heading) = (a.gamma_deg.to_radians(), a.heading_deg.to_radians());
        let v_inertial = (east * (gamma.cos() * heading.sin())
            + north * (gamma.cos() * heading.cos())
            + up * gamma.sin())
            * (a.speed_ft_s * FT);
        let v = v_inertial - g.frame_spin.as_dvec3().cross(p - g.frame_pivot);
        (v, -v.normalize().as_vec3())
    };
    app.world.get_mut::<Transform>(body).unwrap().rotation = Quat::from_rotation_arc(Vec3::Y, nose);
    app.world.entity_mut(body).insert(Velocity {
        linear: v_world.as_vec3(),
        angular: Vec3::ZERO,
    });
    app.update();
    app.world.entity_mut(body).insert({
        let mut g = EntryGuidance::new("Earth", a.splash.0, a.splash.1);
        g.steer_from_air = true;
        g
    });
    let mut phase = EntryPhase::Coast;
    let (mut low, mut top, mut dipped) = (f64::INFINITY, 0.0f64, false);
    for i in 0..(std::env::var("SKIP_S")
        .ok()
        .and_then(|x| x.parse::<f64>().ok())
        .unwrap_or(2_400.0)
        * SIM_HZ) as usize
    {
        app.update();
        let eg = app.world.get::<EntryGuidance>(body).unwrap();
        if eg.phase() != phase {
            phase = eg.phase();
            if let Some(s) = eg.log.last() {
                println!(
                    "{:6.0} s  {phase:?}: {:.1} km, {:.0} m/s, {:.2} g",
                    s.t,
                    s.altitude_m / 1e3,
                    s.speed_mps,
                    s.g
                );
            }
        }
        if let Some(s) = eg.log.last() {
            if !dipped {
                low = low.min(s.altitude_m);
                if s.altitude_m > low + 2_000.0 {
                    dipped = true;
                }
            } else {
                top = top.max(s.altitude_m);
            }
        }
        if i % (20.0 * SIM_HZ) as usize == 0
            && let Some(s) = eg.log.last()
        {
            let steer_off = {
                let r = app
                    .world
                    .get::<engine_vehicles::rocket::Rocket>(body)
                    .unwrap();
                let up = app.world.get::<Transform>(body).unwrap().rotation * Vec3::Y;
                match r.steer {
                    engine_vehicles::rocket::Steer::Point { direction, .. } => {
                        up.angle_between(direction).to_degrees()
                    }
                    _ => -1.0,
                }
            };
            println!(
                "{:6.0} s  {:6.1} km  {:6.0} m/s  {:5.2} g  bank {:7.1}°  to go {:6.0} km  off {:6.1} km  nose off {steer_off:.1}°",
                s.t,
                s.altitude_m / 1e3,
                s.speed_mps,
                s.g,
                s.bank_deg,
                s.range_to_go_m / 1e3,
                s.crossrange_m / 1e3
            );
        }
        if eg.landed.is_some() {
            break;
        }
    }
    let eg = app.world.get::<EntryGuidance>(body).unwrap().clone();
    let mut csv = String::from("t,alt_km,speed_ms,g,bank_deg,to_go_km\n");
    for s in &eg.log {
        csv += &format!(
            "{:.0},{:.2},{:.0},{:.3},{:.1},{:.1}\n",
            s.t,
            s.altitude_m / 1e3,
            s.speed_mps,
            s.g,
            s.bank_deg,
            s.range_to_go_m / 1e3
        );
    }
    proof_file("artemis_entry.csv", &csv);
    let landed = eg.landed.expect("down at the sea");
    let radius = app
        .world
        .resource::<SpaceState>()
        .body("Earth")
        .unwrap()
        .radius_m;
    let range = dir_from_lat_lon(a.lat_deg, a.lon_deg)
        .angle_between(dir_from_lat_lon(landed.lat_deg, landed.lon_deg))
        * radius;
    let peak = eg.log.iter().map(|s| s.g).fold(0.0, f64::max);
    println!(
        "{}: first dip to {:.1} km (real about 61), skip top {:.1} km (real 87.6); range {:.0} nmi ({:.0}); {:.0} s to splashdown (about {:.0}); miss {:.2} nmi ({}); peak {peak:.2} g; down at {:.1} m/s",
        a.name,
        low / 1e3,
        top / 1e3,
        range / NMI,
        a.range_nmi,
        landed.t,
        a.duration_s,
        landed.miss_m / NMI,
        a.miss_nmi,
        landed.speed_mps
    );
    proof_file(
        "artemis_skip.csv",
        &format!(
            "dip_km,top_km,range_nmi,seconds,miss_nmi,peak_g,down_ms\n{:.1},{:.1},{:.0},{:.0},{:.2},{:.2},{:.1}\n",
            low / 1e3,
            top / 1e3,
            range / NMI,
            landed.t,
            landed.miss_m / NMI,
            peak,
            landed.speed_mps
        ),
    );
    assert!(
        landed.miss_m < 5.0 * NMI,
        "missed by {:.1} nmi",
        landed.miss_m / NMI
    );
    assert!(top > 70_000.0, "no skip: top {:.0} m", top);
    assert!(peak < 6.0, "peak {peak:.1} g");
}

/// Where the rocketry page's numbers go (`ROCKET_PROOF_DIR`), if anywhere.
fn proof_file(name: &str, text: &str) {
    if let Ok(dir) = std::env::var("ROCKET_PROOF_DIR") {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(std::path::Path::new(&dir).join(name), text);
    }
}
