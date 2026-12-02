//! Apollo's command module coming home from the Moon on Rapier physics, flying its own lift:
//! the reference capsule (Apollo's shape, mass and off-axis centre of mass, so the air trims
//! it 18° off the wind at a lift-to-drag of 0.3) starts at Apollo 10's and Apollo 11's entry
//! interfaces as NASA tabulated them (SP-4029) and the entry guidance (`rocket_range::entry`)
//! rolls the lift to land at their splashdown points. Checked against what the real ones did:
//! the peak deceleration, the range, the time from entry to splashdown and the miss.

use engine::prelude::*;
use engine::world::physics::Velocity;
use engine::world::{Gravity, SimulationFocus};
use engine_space::{SpaceState, dir_from_lat_lon, travel_to};
use engine_vehicles::rocket::{Rocket, RocketDesign, presets, shield, spawn};
use engine_vehicles::{HeatShield, VehicleForces};
use rocket_range::entry::{
    APOLLO_10, APOLLO_11, ApolloEntry, EntryGuidance, EntryPhase, EntryPlugin, EntrySample,
};
use rocket_range::sim_app;

const NMI: f64 = 1_852.0;
const FT: f64 = 0.3048;

/// The reference launcher's crew capsule with its drogues, on its own after leaving the
/// service module: 4 979 kg as Apollo 8's at entry, with what is left of its thrusters'
/// propellant.
fn capsule() -> RocketDesign {
    let full = presets::heavy_reference();
    let cm = full
        .parts
        .iter()
        .find(|p| p.heat_shield.is_some())
        .expect("crew capsule")
        .clone();
    let drogue = full
        .parts
        .iter()
        .find(|p| p.parent == Some(cm.part) && p.parachute.is_some())
        .expect("drogues")
        .clone();
    let lift = Vec3::Y * cm.position.y;
    let mut cm = cm;
    cm.part = 0;
    cm.parent = None;
    cm.position -= lift;
    cm.stage = 0;
    if let Some(t) = &mut cm.tank {
        t.loaded_kg = 4_979.0 - cm.dry_mass_kg - drogue.dry_mass_kg;
    }
    let mut drogue = drogue;
    drogue.part = 1;
    drogue.parent = Some(0);
    drogue.position -= lift;
    drogue.stage = 0;
    RocketDesign {
        name: "Command module".into(),
        parts: vec![cm, drogue],
        stages: Vec::new(),
    }
}

struct Flown {
    log: Vec<EntrySample>,
    miss_m: f64,
    range_m: f64,
    seconds: f64,
    splash_mps: f64,
    reversals: u32,
    shield_peak_k: f32,
    shield_max_k: f32,
    monoprop_used_kg: f32,
    /// The glowing air's share of the heating: peak W/m² and load J/m².
    radiative_peak: f64,
    radiative_load: f64,
}

/// Put the capsule at an Apollo entry interface and let the guidance fly it down.
fn fly(a: &ApolloEntry) -> Flown {
    let mut app = sim_app();
    app.add_plugins(EntryPlugin);
    app.update();
    let design = capsule();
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
    // Moving as Apollo's did against the stars, in the world's turning axes.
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
        let (lat, lon, h) = space.lat_lon_height("Earth", p).unwrap();
        assert!(
            (lat - a.lat_deg).abs() < 0.01 && (lon - a.lon_deg).abs() < 0.01,
            "at {lat:.2}, {lon:.2}"
        );
        assert!((h - 121_920.0).abs() < 500.0, "{h:.0} m up");
        let v = v_inertial - g.frame_spin.as_dvec3().cross(p - g.frame_pivot);
        (v, -v.normalize().as_vec3())
    };
    app.world.get_mut::<Transform>(body).unwrap().rotation = Quat::from_rotation_arc(Vec3::Y, nose);
    app.world.entity_mut(body).insert(Velocity {
        linear: v_world.as_vec3(),
        angular: Vec3::ZERO,
    });
    // Guidance from the next step, once physics flies it at that speed.
    app.update();
    app.world
        .entity_mut(body)
        .insert(EntryGuidance::new("Earth", a.splash.0, a.splash.1));
    let monoprop = app
        .world
        .get::<Rocket>(body)
        .unwrap()
        .telemetry
        .propellant_kg;
    let mut shield_peak: f32 = 0.0;
    let (mut radiative_peak, mut radiative_load) = (0.0f64, 0.0f64);
    let mut phase = EntryPhase::Coast;
    for i in 0..(1_500.0 * rocket_range::SIM_HZ) as usize {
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
        if i % (30.0 * rocket_range::SIM_HZ) as usize == 0
            && let Some(s) = eg.log.last()
        {
            println!(
                "{:6.0} s  {:6.1} km  {:6.0} m/s  {:5.2} g  bank {:7.1}°  to go {:6.0} km  off {:6.1} km  {:6.0} kW/m²",
                s.t,
                s.altitude_m / 1e3,
                s.speed_mps,
                s.g,
                s.bank_deg,
                s.range_to_go_m / 1e3,
                s.crossrange_m / 1e3,
                s.flux_w_m2 / 1e3
            );
        }
        if let Some(h) = app.world.get::<HeatShield>(body) {
            shield_peak = shield_peak.max(h.temperature_k);
            let f = app.world.get::<VehicleForces>(body).unwrap().frame;
            let base = (h.area_m2 / std::f32::consts::PI).sqrt();
            let q = shield::radiative_flux(
                f.air.density.max(0.0),
                f.airspeed_vector().length(),
                base * shield::RADIATING_RADIUS_OF_BASE,
            ) as f64;
            radiative_peak = radiative_peak.max(q);
            radiative_load += q * f.dt as f64;
        }
        if eg.landed.is_some() {
            break;
        }
    }
    let eg = app.world.get::<EntryGuidance>(body).unwrap().clone();
    let landed = eg.landed.expect("down at the sea");
    let radius = app
        .world
        .resource::<SpaceState>()
        .body("Earth")
        .unwrap()
        .radius_m;
    let from = dir_from_lat_lon(a.lat_deg, a.lon_deg);
    let to = dir_from_lat_lon(landed.lat_deg, landed.lon_deg);
    let rocket = app.world.get::<Rocket>(body).unwrap();
    Flown {
        range_m: from.angle_between(to) * radius,
        miss_m: landed.miss_m,
        seconds: landed.t,
        splash_mps: landed.speed_mps,
        reversals: eg.guide.as_ref().map_or(0, |g| g.reversals),
        shield_peak_k: shield_peak,
        shield_max_k: app
            .world
            .get::<HeatShield>(body)
            .map_or(0.0, |h| h.max_temperature_k),
        monoprop_used_kg: monoprop - rocket.telemetry.propellant_kg,
        radiative_peak,
        radiative_load,
        log: eg.log,
    }
}

/// Write a flight as CSV when `ROCKET_PROOF_DIR` is set (the proof page's charts).
fn save(name: &str, log: &[EntrySample]) {
    let Ok(dir) = std::env::var("ROCKET_PROOF_DIR") else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let mut csv =
        String::from("t,altitude_m,speed_mps,g,bank_deg,range_to_go_m,crossrange_m,flux_w_m2\n");
    for s in log {
        csv += &format!(
            "{:.0},{:.0},{:.1},{:.3},{:.1},{:.0},{:.0},{:.0}\n",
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
    let _ = std::fs::write(format!("{dir}/{name}.csv"), csv);
}

fn check(a: &ApolloEntry, file: &str) {
    let f = fly(a);
    save(file, &f.log);
    let peak = f.log.iter().map(|s| s.g).fold(0.0, f64::max);
    let flux = f.log.iter().map(|s| s.flux_w_m2).fold(0.0, f64::max);
    let load: f64 = f.log.iter().map(|s| s.flux_w_m2).sum();
    println!(
        "{}: peak {peak:.2} g ({}), range {:.0} nmi ({}), {:.0} s to splashdown ({}), miss {:.2} nmi ({}), {} reversals",
        a.name,
        a.max_g,
        f.range_m / NMI,
        a.range_nmi,
        f.seconds,
        a.duration_s,
        f.miss_m / NMI,
        a.miss_nmi,
        f.reversals
    );
    println!(
        "  heating at most {:.2} MW/m², {:.0} MJ/m² in all (Apollo 8: 3.36 MW/m², 297 MJ/m²); shield at most {:.0} K of {:.0}; down at {:.1} m/s; thrusters used {:.0} kg",
        flux / 1e6,
        load / 1e6,
        f.shield_peak_k,
        f.shield_max_k,
        f.splash_mps,
        f.monoprop_used_kg
    );
    println!(
        "  of which the glowing air's light at most {:.2} MW/m², {:.0} MJ/m²",
        f.radiative_peak / 1e6,
        f.radiative_load / 1e6
    );
    // Within the flown crews' 1.3 to 1.7 nmi (and Apollo's 2 nmi target circle).
    assert!(f.miss_m < 2.0 * NMI, "missed by {:.2} nmi", f.miss_m / NMI);
    assert!(
        (f.range_m / NMI - a.range_nmi).abs() < 0.02 * a.range_nmi,
        "range {:.0} nmi",
        f.range_m / NMI
    );
    assert!(
        (peak - a.max_g).abs() < 0.12 * a.max_g,
        "peak {peak:.2} g against {}",
        a.max_g
    );
    assert!(
        (f.seconds - a.duration_s).abs() < 0.06 * a.duration_s,
        "{:.0} s to splashdown against {}",
        f.seconds,
        a.duration_s
    );
    assert!(
        f.shield_peak_k < f.shield_max_k,
        "the shield burned through"
    );
    // Apollo 8's heat shield (SP-4029): 296 BTU/ft²/s at most, 26 140 BTU/ft² in all, on
    // its own entry, not these two. Convection and the shock layer's light are each known to
    // 20 to 30 per cent, so the peak within a quarter. The load within 30: the heating here is
    // laminar all the way down, and the real boundary layer turns turbulent late in the entry
    // (about 230 MJ/m² here, a quarter under Apollo 8's).
    assert!(
        (flux / 3.36e6 - 1.0).abs() < 0.25,
        "heating at most {:.2} MW/m² against Apollo 8's 3.36",
        flux / 1e6
    );
    assert!(
        (load / 297e6 - 1.0).abs() < 0.3,
        "{:.0} MJ/m² in all against Apollo 8's 297",
        load / 1e6
    );
    assert!(
        f.radiative_peak > 0.2 * flux,
        "the glowing air gives {:.2} of {:.2} MW/m²",
        f.radiative_peak / 1e6,
        flux / 1e6
    );
    // Three mains bring 5 t down at about 9 m/s (Apollo's: 31 ft/s).
    assert!(
        (7.0..12.0).contains(&f.splash_mps),
        "down at {:.1} m/s",
        f.splash_mps
    );
}

#[test]
fn apollo_10_comes_home_on_its_lift_to_its_splash_point() {
    check(&APOLLO_10, "entry_apollo10");
}

#[test]
fn apollo_11_comes_home_on_its_lift_to_its_splash_point() {
    check(&APOLLO_11, "entry_apollo11");
}
