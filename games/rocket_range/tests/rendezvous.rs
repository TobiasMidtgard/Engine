//! A crew ship flies up to the orbital station and docks with it, checked against Soyuz
//! MS-27's two-orbit trip to the International Space Station (April 2025).

use engine::prelude::*;
use engine::world::physics::Velocity;
use engine::world::{Gravity, SimulationFocus};
use engine_space::{SpaceClock, SpaceState};
use engine_vehicles::craft::{compile, presets, resolve};
use engine_vehicles::rocket::docking::{Docked, Docking, ports};
use engine_vehicles::rocket::rendezvous::{
    ApproachPhase, HoldLvlh, ProximityGuidance, lvlh_attitude,
};
use engine_vehicles::rocket::{Rocket, RocketDesign, spawn};
use rocket_range::sim_app;

fn design(craft: &engine_vehicles::craft::CraftDesign) -> RocketDesign {
    compile::rocket_design(craft, &resolve(craft))
}

fn clock(app: &App) -> f64 {
    app.world.resource::<SpaceClock>().seconds
}

/// The ships as built: sound designs, a free port on the crew ship's nose and one on the
/// station for visitors.
#[test]
fn the_crew_ship_and_station_have_ports() {
    for (name, craft, port_axis) in [
        ("crew launcher", presets::crew_launcher(), Vec3::Y),
        ("crew ship", presets::crew_ship_alone(), Vec3::Y),
        ("station", presets::orbital_station(), -Vec3::Z),
    ] {
        let d = design(&craft);
        assert!(d.check().is_empty(), "{name}: {:?}", d.check());
        let all: Vec<usize> = (0..d.parts.len()).collect();
        let free: Vec<_> = ports(&d, &all).into_iter().filter(|p| p.free).collect();
        assert!(
            free.iter().any(|p| p.axis.dot(port_axis) > 0.99),
            "{name}: {free:?}"
        );
        println!(
            "{name}: {:.2} t, {} parts",
            d.launch_mass_kg() / 1e3,
            d.parts.len()
        );
    }
    let ship = design(&presets::crew_ship_alone()).launch_mass_kg();
    assert!(
        (6_000.0..10_000.0).contains(&ship),
        "a Soyuz-sized ship: {ship} kg"
    );
}

const EARTH_R: f64 = 6_371_000.0;

/// The crew launcher standing on the pad (its origin is its root part, the capsule on top), with
/// the focus on it.
fn on_pad(app: &mut App) -> Entity {
    let d = design(&presets::crew_launcher());
    let stand = rocket_range::recovery::standing_height(&d) + 0.05;
    let s = spawn(
        &mut app.world.commands(),
        &d,
        Transform::from_xyz(0.0, stand, 0.0),
    );
    app.world.flush();
    app.world
        .entity_mut(s.body)
        .insert(SimulationFocus::default());
    s.body
}

/// The station in orbit for a launch from the pad now, `lead_deg` ahead; its entity and its
/// visitors' port.
fn station_in_orbit(app: &mut App, lead_deg: f64) -> (Entity, usize) {
    let d = design(&presets::orbital_station());
    let (tf, vel, hold, port) = rocket_range::rendezvous::station_pose(
        app.world.resource::<SpaceState>(),
        app.world.resource::<Gravity>(),
        &d,
        DVec3::ZERO,
        lead_deg,
    )
    .expect("a station pose");
    let s = spawn(&mut app.world.commands(), &d, tf);
    app.world.flush();
    app.world.entity_mut(s.body).insert((vel, hold));
    rocket_range::rendezvous::put_on_conic(&mut app.world, s.body).expect("on its conic");
    (s.body, port)
}

/// Station 420 km straight above the pad, moving east; returns its entity and (r, v) inertial.
fn station_over_pad(app: &mut App) -> (Entity, usize) {
    let (center, spin, mu) = {
        let s = app.world.resource::<SpaceState>();
        let g = app.world.resource::<Gravity>();
        (
            g.frame_pivot,
            g.frame_spin.as_dvec3(),
            s.body("Earth").unwrap().mu,
        )
    };
    let d = design(&presets::orbital_station());
    let r = EARTH_R + 420_000.0;
    let up = (DVec3::ZERO - center).normalize();
    let p = center + up * r;
    let east = spin.cross(up).normalize();
    let v_in = east * (mu / r).sqrt();
    let world_v = v_in - spin.cross(p - center);
    // The visitors' port faces back along the orbit; the station's top (the core's axis, its
    // ring) away from the planet where the port allows.
    let port = ports(&d, &(0..d.parts.len()).collect::<Vec<_>>())
        .into_iter()
        .find(|p| p.free)
        .expect("a free port");
    let along = -port.axis;
    let up_axis = if port.axis.dot(Vec3::Y).abs() < 0.9 {
        Vec3::Y
    } else {
        Vec3::X
    };
    let q = lvlh_attitude(along, up_axis, v_in.normalize().as_vec3(), up.as_vec3());
    let s = spawn(
        &mut app.world.commands(),
        &d,
        Transform::from_translation(p).with_rotation(q),
    );
    app.world.flush();
    app.world.entity_mut(s.body).insert((
        Velocity {
            linear: world_v.as_vec3(),
            angular: Vec3::ZERO,
        },
        HoldLvlh { along, up: up_axis },
    ));
    (s.body, port.slot)
}

/// A crew ship `rel` (LVLH: up, along, across) from the station, drifting as Hill's equations
/// have a ship that height below drift.
fn ship_near(app: &mut App, station: Entity, rel: DVec3) -> (Entity, usize) {
    let (center, spin) = {
        let g = app.world.resource::<Gravity>();
        (g.frame_pivot, g.frame_spin.as_dvec3())
    };
    let tf = *app.world.get::<Transform>(station).unwrap();
    let v = app.world.get::<Velocity>(station).unwrap().linear;
    let g = app.world.resource::<Gravity>().clone();
    let (rt, vt) = (
        tf.translation - center,
        g.inertial_velocity(tf.translation, v),
    );
    let x = rt.normalize();
    let z = rt.cross(vt).normalize();
    let y = z.cross(x);
    let n = rt.cross(vt).length() / rt.length_squared();
    let to = |l: DVec3| x * l.x + y * l.y + z * l.z;
    let rho = to(rel);
    // Coelliptic: drifting along at 1.5 n per metre below.
    let rho_dot = to(DVec3::new(0.0, -1.5 * n * rel.x, 0.0)) + (z * n).cross(rho);
    let p = tf.translation + rho;
    let v_in = vt + rho_dot;
    let world_v = v_in - spin.cross(p - center);
    let d = design(&presets::crew_ship_alone());
    let q = lvlh_attitude(Vec3::Y, Vec3::Z, y.as_vec3(), x.as_vec3());
    let s = spawn(
        &mut app.world.commands(),
        &d,
        Transform::from_translation(p).with_rotation(q),
    );
    app.world.flush();
    app.world.entity_mut(s.body).insert((
        Velocity {
            linear: world_v.as_vec3(),
            angular: Vec3::ZERO,
        },
        SimulationFocus::default(),
    ));
    let port = ports(&d, &(0..d.parts.len()).collect::<Vec<_>>())
        .into_iter()
        .find(|p| p.free)
        .expect("a port on the nose");
    (s.body, port.slot)
}

/// From 2 km behind and 300 m below, on the thrusters alone: braking to the hold point 200 m
/// out on the port's axis, station-keeping, the final approach, and a capture within the
/// docking system's limits.
#[test]
fn a_crew_ship_closes_from_two_kilometres_and_docks() {
    let wall = std::time::Instant::now();
    let mut app = sim_app();
    let (station, sport) = station_over_pad(&mut app);
    app.update();
    let (ship, port) = ship_near(&mut app, station, DVec3::new(-300.0, -2_000.0, 0.0));
    app.world.entity_mut(ship).insert((
        ProximityGuidance::new(station, port, sport),
        Docking {
            target: Some(station),
            port,
            target_port: sport,
            ..Default::default()
        },
    ));
    let t0 = clock(&app);
    let mut last_print = 0.0;
    let mut track = Vec::new();
    let mut steps = 0u64;
    let docked = loop {
        app.update();
        steps += 1;
        if let Some(d) = app.world.get::<Docked>(station) {
            break Some(d.clone());
        }
        let Some(g) = app.world.get::<ProximityGuidance>(ship) else {
            break None;
        };
        if let Some(s) = g.track.last()
            && s.t - last_print >= 60.0
        {
            last_print = s.t;
            let r = app.world.get::<Rocket>(ship).unwrap();
            let d = app.world.get::<Docking>(ship).unwrap();
            println!(
                "{:5.0} s {:?}: range {:7.1} m, closing {:6.3} m/s, lvlh ({:7.1}, {:7.1}, {:6.1}), off {:5.2} m, dv {:5.2} m/s, mono {:.1} kg; station rate {:.4} rad/s; gap {:.2}  ({:.0} s wall)",
                s.t,
                g.phase,
                s.range_m,
                s.closing_ms,
                s.lvlh[0],
                s.lvlh[1],
                s.lvlh[2],
                s.offset_m,
                s.dv_ms,
                r.propellant_kg(engine_vehicles::rocket::Propellant::Monoprop),
                app.world.get::<Velocity>(station).unwrap().angular.length(),
                d.gap_m,
                wall.elapsed().as_secs_f64()
            );
            track.push(*s);
        }
        if g.phase == ApproachPhase::Aborted || clock(&app) - t0 > 4_000.0 || steps > 400_000 {
            break None;
        }
    };
    let docked = docked.expect("docked");
    println!("docked: {docked:?} after {:.0} s", clock(&app) - t0);
    let c = docked.contacts.last().unwrap();
    assert!(
        c.closing_ms <= 0.15 && c.offset_m <= 0.12 && c.angle_deg <= 5.0,
        "{c:?}"
    );
    assert!(
        track.last().is_some_and(|s| s.dv_ms < 12.0),
        "{:?}",
        track.last()
    );
}

/// The whole trip from the pad: launch into the station's plane, MS-27's phasing burns at its
/// times, the approach and the capture, checked against Soyuz MS-27.
#[test]
#[ignore = "flies the whole three-hour trip (minutes): cargo test --release -p rocket_range --test rendezvous -- --ignored"]
fn crew_ship_flies_from_the_pad_to_the_station_and_docks() {
    use rocket_range::rendezvous::{
        CrewMission, CrewMissionPlugin, CrewPhase, crew_ascent, ms27, station_lead_deg,
    };
    let wall = std::time::Instant::now();
    let mut app = sim_app();
    app.add_plugins(CrewMissionPlugin);
    let mu = app.world.resource::<SpaceState>().body("Earth").unwrap().mu;
    let (station, port) = station_in_orbit(&mut app, station_lead_deg(mu));
    let ship = on_pad(&mut app);
    app.world.entity_mut(ship).insert(crew_ascent());
    let mission = app.world.spawn(CrewMission::new(ship, station, port)).id();
    let mut seen = 0;
    let mut frames = 0u64;
    loop {
        app.update();
        frames += 1;
        let m = app.world.get::<CrewMission>(mission).unwrap();
        for n in &m.notes[seen..] {
            println!("{n}   ({:.0} s wall)", wall.elapsed().as_secs_f64());
        }
        seen = m.notes.len();
        if frames.is_multiple_of(3_600)
            && let Some(s) = m.track.last()
        {
            println!(
                "  t {:6.0} s: {:7.2} km up, {:8.2} km along, {:6.2} km across, range {:8.2} km, {:5.1} × {:5.1} km, warp {}   ({:.0} s wall)",
                s.t,
                s.rel.x / 1e3,
                s.rel.y / 1e3,
                s.rel.z / 1e3,
                s.range_m / 1e3,
                s.low_m / 1e3,
                s.high_m / 1e3,
                app.world.resource::<SpaceClock>().warp,
                wall.elapsed().as_secs_f64()
            );
        }
        if matches!(m.phase, CrewPhase::Docked | CrewPhase::Failed)
            || m.launch_t.is_some_and(|l| clock(&app) - l > 5.0 * 3600.0)
            || frames > 2_000_000
        {
            break;
        }
    }
    let m = app.world.get::<CrewMission>(mission).unwrap().clone();
    println!(
        "insertion at L+{:.0} s: {:.1} × {:.1} km, {:.2}° behind (MS-27: {:.1} s, 200 × 242 km, 14.6°)",
        m.insertion_s,
        m.insertion_low_m / 1e3,
        m.insertion_high_m / 1e3,
        m.insertion_phase_deg,
        ms27::INSERTION_S
    );
    for b in &m.burns {
        println!("{b:?}");
    }
    println!(
        "approach from L+{:.0} s, {:.2} m/s on the thrusters; docked at L+{:.0} s (MS-27 {:.0} s)",
        m.approach_s,
        m.approach_dv_ms,
        m.docked_s,
        ms27::DOCKED_S
    );
    write_proof(&m, app.world.get::<Docked>(station));
    assert_eq!(m.phase, CrewPhase::Docked, "{:?}", m.notes);
    // MS-27: 200 × 242 km, 14.6° behind the station.
    assert!(
        (m.insertion_low_m - 200e3).abs() < 5e3,
        "{}",
        m.insertion_low_m
    );
    assert!(
        (m.insertion_high_m - 242e3).abs() < 10e3,
        "{}",
        m.insertion_high_m
    );
    assert!((m.insertion_phase_deg - ms27::PHASE_DEG).abs() < 1.0);
    // Each burn flown to its size, the sideways one small (the ascent ends in the plane).
    for b in &m.burns {
        let want = m.planned[match b.name {
            "SB1" => 0,
            "SB2" => 2,
            _ => 1,
        }];
        assert!((b.flown_ms - want).abs() < 1.0, "{b:?}");
    }
    assert!(m.planned[1] < 5.0, "sideways {:.2} m/s", m.planned[1]);
    assert!(m.planned[0] + m.planned[2] < 150.0, "{:?}", m.planned);
    // About MS-27's three hours, the approach on MS-27's 12.8 m/s or so.
    assert!(
        (m.docked_s - ms27::DOCKED_S).abs() < 900.0,
        "{}",
        m.docked_s
    );
    assert!(m.approach_dv_ms < 16.0, "{}", m.approach_dv_ms);
}

/// The trip's record for the proof page (`ROCKET_PROOF_DIR`).
fn write_proof(m: &rocket_range::rendezvous::CrewMission, docked: Option<&Docked>) {
    let Ok(dir) = std::env::var("ROCKET_PROOF_DIR") else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let l = m.launch_t.unwrap_or(0.0);
    let mut csv = String::from("t,up_m,along_m,across_m,range_m,low_m,high_m\n");
    for s in &m.track {
        csv += &format!(
            "{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1}\n",
            s.t, s.rel.x, s.rel.y, s.rel.z, s.range_m, s.low_m, s.high_m
        );
    }
    let _ = std::fs::write(format!("{dir}/crew_track.csv"), csv);
    let mut csv = String::from("name,planned_ms,flown_ms,ignite_s,cutoff_s,range_m\n");
    for b in &m.burns {
        csv += &format!(
            "{},{:.3},{:.3},{:.1},{:.1},{:.1}\n",
            b.name,
            b.planned_ms,
            b.flown_ms,
            b.ignite - l,
            b.cutoff - l,
            b.range_m
        );
    }
    let _ = std::fs::write(format!("{dir}/crew_burns.csv"), csv);
    let mut csv = String::from("t,range_m,closing_ms,up_m,along_m,across_m,offset_m,dv_ms\n");
    for s in &m.approach {
        csv += &format!(
            "{:.1},{:.3},{:.4},{:.3},{:.3},{:.3},{:.4},{:.3}\n",
            s.t, s.range_m, s.closing_ms, s.lvlh[0], s.lvlh[1], s.lvlh[2], s.offset_m, s.dv_ms
        );
    }
    let _ = std::fs::write(format!("{dir}/crew_approach.csv"), csv);
    let mut csv = String::from("what,t,range_m,dv_ms\n");
    for (what, s) in &m.approach_events {
        csv += &format!("{what},{:.1},{:.3},{:.3}\n", s.t, s.range_m, s.dv_ms);
    }
    let _ = std::fs::write(format!("{dir}/crew_events.csv"), csv);
    let c = docked.and_then(|d| d.contacts.last());
    let csv = format!(
        "insertion_s,low_m,high_m,phase_deg,approach_s,approach_dv_ms,docked_s,closing_ms,offset_m,angle_deg,lateral_ms\n\
         {:.1},{:.1},{:.1},{:.3},{:.1},{:.3},{:.1},{:.4},{:.4},{:.3},{:.4}\n",
        m.insertion_s,
        m.insertion_low_m,
        m.insertion_high_m,
        m.insertion_phase_deg,
        m.approach_s,
        m.approach_dv_ms,
        m.docked_s,
        c.map_or(0.0, |c| c.closing_ms),
        c.map_or(0.0, |c| c.offset_m),
        c.map_or(0.0, |c| c.angle_deg),
        c.map_or(0.0, |c| c.lateral_speed_ms),
    );
    let _ = std::fs::write(format!("{dir}/crew_summary.csv"), csv);
    let notes = m.notes.join("\n");
    let _ = std::fs::write(format!("{dir}/crew_notes.txt"), notes);
}
