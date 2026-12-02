//! Capsules coming home through the real-scale Earth's air on Rapier physics, checked against
//! Allen and Eggers' analytic ballistic entry and against an independent integration of the
//! same capsule (RK4 in Earth-centered inertial axes, with the engine's own air and drag
//! curves): deceleration, heating, parachutes and the speed it meets the sea at.

use engine::prelude::*;
use engine::world::physics::Velocity;
use engine::world::{Atmospheres, Gravity, GravityBody, WeatherState, WindField};
use engine_space::SpaceState;
use engine_vehicles::HeatShield;
use engine_vehicles::rocket::{
    PartKind, ReactionWheelSpec, Rocket, RocketDesign, Steer, blunt_cd, presets, spawn,
};
use rocket_range::{SIM_HZ, sim_app};

const G0: f64 = 9.80665;

/// The reference launcher's crew capsule on its own (Apollo's command module: 5.6 t, 3.9 m
/// across, a 4.7 m sphere-cap heat shield and three main parachutes), with a reaction wheel to
/// hold its heat shield into the air.
fn capsule() -> RocketDesign {
    let mut cm = presets::heavy_reference()
        .parts
        .into_iter()
        .find(|p| p.kind == PartKind::Command)
        .expect("crew capsule");
    cm.parent = None;
    cm.position = Vec3::ZERO;
    cm.stage = 0;
    cm.rcs = None;
    // Its centre of mass on the axis, as Mercury's was: no trim angle, so no lift (the Moon
    // trip's capsule carries Apollo's off the axis and flies with lift, tests/lifting_entry.rs).
    cm.mass_offset_m.x = 0.0;
    // Coming home the thrusters' propellant is just mass: count it in, so the capsule weighs
    // its 5.6 t and the point-mass references below use the same figure.
    if let Some(t) = cm.tank.take() {
        cm.dry_mass_kg += t.loaded_kg;
    }
    cm.wheel = Some(ReactionWheelSpec {
        torque_nm: 20_000.0,
    });
    RocketDesign {
        name: "Capsule".into(),
        parts: vec![cm],
        stages: Vec::new(),
    }
}

/// What the world knows of Earth: μ, radius, spin (inertial axes), and the mapping of the
/// turning world into inertial axes.
struct Earth {
    mu: f64,
    radius: f64,
    spin: DVec3,
}

fn earth(app: &App) -> Earth {
    let s = app.world.resource::<SpaceState>();
    let g = app.world.resource::<Gravity>();
    let e = s.body("Earth").unwrap();
    Earth {
        mu: e.mu,
        radius: e.radius_m,
        spin: s.world_from_inertial.0.inverse() * g.frame_spin.as_dvec3(),
    }
}

/// Position and velocity against Earth's center, inertial axes.
fn inertial(app: &App, e: Entity) -> (DVec3, DVec3) {
    let s = app.world.resource::<SpaceState>();
    let g = app.world.resource::<Gravity>();
    let earth = s.body("Earth").unwrap();
    let p = app.world.get::<Transform>(e).unwrap().translation;
    let v = app.world.get::<Velocity>(e).unwrap().linear;
    let r = s.to_inertial(p) - earth.inertial_position;
    let v = s.world_from_inertial.0.inverse() * g.inertial_velocity(p, v);
    (r, v)
}

/// The engine's air at an altitude over Earth (density, speed of sound).
struct Air {
    atmospheres: Atmospheres,
    weather: WeatherState,
    gravity: Gravity,
    radius: f64,
}

impl Air {
    fn new(app: &App, earth: &Earth) -> Self {
        Air {
            atmospheres: app.world.resource::<Atmospheres>().clone(),
            weather: app
                .world
                .get_resource::<WeatherState>()
                .cloned()
                .unwrap_or_default(),
            gravity: Gravity {
                bodies: vec![GravityBody {
                    center: DVec3::ZERO,
                    mu: earth.mu,
                    radius: earth.radius,
                }],
                ..Default::default()
            },
            radius: earth.radius,
        }
    }

    fn at(&self, altitude: f64) -> (f64, f64) {
        let s = self.atmospheres.sample(
            &self.weather,
            &self.gravity,
            &WindField::default(),
            DVec3::new(0.0, self.radius + altitude, 0.0),
        );
        (s.density as f64, s.speed_of_sound as f64)
    }
}

/// A capsule flying heat shield first, as a point mass: gravity, and drag on its speed
/// through air that turns with Earth.
struct Reference<'a> {
    earth: &'a Earth,
    air: &'a Air,
    mass: f64,
    area: f64,
    nose_radius: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Point {
    t: f64,
    altitude: f64,
    /// Deceleration from the air, g.
    g: f64,
    /// Sutton–Graves stagnation heating, W/m².
    flux: f64,
    speed: f64,
}

impl Reference<'_> {
    fn accel(&self, r: DVec3, v: DVec3) -> (DVec3, f64, f64) {
        let rl = r.length();
        let gravity = -r * (self.earth.mu / (rl * rl * rl));
        let (rho, sound) = self.air.at(rl - self.earth.radius);
        let air = v - self.earth.spin.cross(r);
        let speed = air.length();
        if rho <= 0.0 || speed < 1e-3 {
            return (gravity, 0.0, speed);
        }
        let cd = blunt_cd((speed / sound) as f32) as f64;
        let drag = -air * (0.5 * rho * speed * cd * self.area / self.mass);
        let flux = 1.7415e-4 * (rho / self.nose_radius).sqrt() * speed.powi(3);
        (gravity + drag, drag.length() / G0, flux)
    }

    /// Fly from `(r, v)` until `until` says stop, sampling every `every` seconds.
    fn fly(
        &self,
        mut r: DVec3,
        mut v: DVec3,
        dt: f64,
        until: impl Fn(&Point) -> bool,
    ) -> Vec<Point> {
        let mut out = Vec::new();
        let mut t = 0.0;
        loop {
            let (_, g, flux) = self.accel(r, v);
            let air = (v - self.earth.spin.cross(r)).length();
            let p = Point {
                t,
                altitude: r.length() - self.earth.radius,
                g,
                flux,
                speed: air,
            };
            out.push(p);
            if until(&p) || t > 4_000.0 {
                return out;
            }
            let f = |r: DVec3, v: DVec3| (v, self.accel(r, v).0);
            let (k1r, k1v) = f(r, v);
            let (k2r, k2v) = f(r + k1r * (dt / 2.0), v + k1v * (dt / 2.0));
            let (k3r, k3v) = f(r + k2r * (dt / 2.0), v + k2v * (dt / 2.0));
            let (k4r, k4v) = f(r + k3r * dt, v + k3v * dt);
            r += (k1r + k2r * 2.0 + k3r * 2.0 + k4r) * (dt / 6.0);
            v += (k1v + k2v * 2.0 + k3v * 2.0 + k4v) * (dt / 6.0);
            t += dt;
        }
    }
}

/// Write a flight as CSV when `ROCKET_PROOF_DIR` is set (the proof page's charts).
fn save(name: &str, points: &[Point]) {
    let Ok(dir) = std::env::var("ROCKET_PROOF_DIR") else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let mut csv = String::from("t,altitude_m,g,flux_w_m2,speed\n");
    let mut last = f64::NEG_INFINITY;
    for p in points {
        // Twice a second is plenty for a chart.
        if p.t - last >= 0.5 {
            last = p.t;
            csv += &format!(
                "{:.2},{:.1},{:.4},{:.0},{:.2}\n",
                p.t, p.altitude, p.g, p.flux, p.speed
            );
        }
    }
    let _ = std::fs::write(format!("{dir}/{name}.csv"), csv);
}

fn peak(points: &[Point], key: impl Fn(&Point) -> f64) -> Point {
    *points
        .iter()
        .max_by(|a, b| key(a).total_cmp(&key(b)))
        .unwrap()
}

/// Spawn the capsule straight above the pad at `altitude`, moving east against the stars at
/// `speed` with flight path angle `gamma_deg` (negative: descending), heat shield first.
fn spawn_entry(app: &mut App, altitude: f64, speed: f64, gamma_deg: f64) -> Entity {
    let (center, spin) = {
        let g = app.world.resource::<Gravity>();
        (g.frame_pivot, g.frame_spin.as_dvec3())
    };
    let radius = earth(app).radius;
    let up = (DVec3::ZERO - center).normalize();
    let p = center + up * (radius + altitude);
    let east = spin.cross(up).normalize();
    let gamma = gamma_deg.to_radians();
    let v_inertial = (east * gamma.cos() + up * gamma.sin()) * speed;
    let v_world = v_inertial - spin.cross(p - center);
    let nose = -v_world.normalize().as_vec3();
    let design = capsule();
    let body = {
        let mut commands = app.world.commands();
        let s = spawn(
            &mut commands,
            &design,
            Transform::from_translation(p).with_rotation(Quat::from_rotation_arc(Vec3::Y, nose)),
        );
        commands
            .entity(s.body)
            .insert(engine::world::SimulationFocus::default());
        s.body
    };
    app.world.flush();
    app.world.entity_mut(body).insert(Velocity {
        linear: v_world.as_vec3(),
        angular: Vec3::ZERO,
    });
    body
}

/// Hold the heat shield into the air (the crew's job, or the capsule's autopilot).
fn hold_shield_first(app: &mut App, body: Entity) {
    let v = app.world.get::<Velocity>(body).unwrap().linear;
    let up = {
        let g = app.world.resource::<Gravity>();
        let p = app.world.get::<Transform>(body).unwrap().translation;
        g.up_at(p)
    };
    if v.length() > 1.0 {
        let mut rocket = app.world.get_mut::<Rocket>(body).unwrap();
        rocket.steer = Steer::Point {
            direction: -v.normalize(),
            up,
        };
    }
}

/// One sample of the engine's flight.
fn sample(app: &App, body: Entity, t: f64) -> Point {
    let rocket = app.world.get::<Rocket>(body).unwrap();
    let shield = app.world.get::<HeatShield>(body);
    Point {
        t,
        altitude: rocket.telemetry.altitude_m,
        g: rocket.telemetry.axial_g.abs() as f64,
        flux: shield.map_or(0.0, |s| s.heat_flux_w_m2 as f64),
        speed: app.world.get::<Velocity>(body).unwrap().linear.length() as f64,
    }
}

/// A steep, fast entry, the case Allen and Eggers solved in closed form (1958): with gravity
/// small against drag and an exponential atmosphere of scale height H, the deceleration
/// peaks at v = vₑ·e^(−½), at vₑ² sin γ / (2eH), where the density is β sin γ / H (β the
/// ballistic coefficient m / (C_D A)).
#[test]
fn a_steep_entry_matches_allen_and_eggers() {
    let mut app = sim_app();
    app.update();
    let (v_e, gamma_deg) = (7_000.0, -45.0);
    let body = spawn_entry(&mut app, 120_000.0, v_e, gamma_deg);
    let e = earth(&app);
    let air = Air::new(&app, &e);
    let mut track = Vec::new();
    for i in 0..(120.0 * SIM_HZ) as usize {
        hold_shield_first(&mut app, body);
        app.update();
        let s = sample(&app, body, i as f64 / SIM_HZ);
        track.push(s);
        if s.altitude < 8_000.0 {
            break;
        }
    }
    let top = peak(&track, |p| p.g);
    save("reentry_steep", &track);
    // The analytic answer, with the hypersonic drag coefficient and the air's scale height
    // where the peak comes (above 20 km the air thins by e every 6.8 km).
    let design = capsule();
    let cm = &design.parts[0];
    let area = std::f64::consts::PI * (cm.radius_m as f64).powi(2);
    let beta = cm.dry_mass_kg as f64 / (blunt_cd(25.0) as f64 * area);
    let h = {
        let (r1, _) = air.at(top.altitude - 1_000.0);
        let (r2, _) = air.at(top.altitude + 1_000.0);
        2_000.0 / (r1 / r2).ln()
    };
    let sin_g = gamma_deg.to_radians().sin().abs();
    let a_max = v_e * v_e * sin_g / (2.0 * std::f64::consts::E * h) / G0;
    let rho_star = beta * sin_g / h;
    // Where the air is that thick.
    let (mut lo, mut hi) = (0.0, 120_000.0);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if air.at(mid).0 > rho_star {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let h_star = 0.5 * (lo + hi);
    // The speed at the peak, against the air (Allen and Eggers' vₑ is against the air too;
    // here the entry speed is against the stars, a few hundred m/s more at the Cape).
    let v_top = top.speed;
    println!(
        "steep entry: β {beta:.0} kg/m², H {h:.0} m; peak {:.1} g at {:.1} km and {:.0} m/s; \
         Allen–Eggers {a_max:.1} g at {:.1} km and {:.0} m/s",
        top.g,
        top.altitude / 1e3,
        v_top,
        h_star / 1e3,
        v_e * (-0.5f64).exp()
    );
    assert!(
        (top.g - a_max).abs() < 0.06 * a_max,
        "peak {:.1} g, analytic {a_max:.1}",
        top.g
    );
    assert!(
        (top.altitude - h_star).abs() < 1_500.0,
        "peak at {:.1} km, analytic {:.1}",
        top.altitude / 1e3,
        h_star / 1e3
    );
    let ratio = v_top / v_e;
    assert!(
        (ratio - (-0.5f64).exp()).abs() < 0.04,
        "speed at the peak {ratio:.3} of entry, analytic 0.607"
    );
}

/// A return from low orbit (entry at 122 km and 7.8 km/s, 1.6° down, Soyuz-like), flown by
/// the engine and by the reference: the same peak deceleration, heating and timing; the
/// shield holds; the parachutes open and it meets the sea at the canopies' terminal speed.
#[test]
fn a_capsule_comes_home_from_orbit() {
    let mut app = sim_app();
    app.update();
    let body = spawn_entry(&mut app, 121_900.0, 7_800.0, -1.6);
    app.update();
    let e = earth(&app);
    let air = Air::new(&app, &e);
    let (r0, v0) = inertial(&app, body);
    let design = capsule();
    let cm = &design.parts[0];
    let reference = Reference {
        earth: &e,
        air: &air,
        mass: cm.dry_mass_kg as f64,
        area: std::f64::consts::PI * (cm.radius_m as f64).powi(2),
        // A truncated sphere heats as a smaller one would.
        nose_radius: engine_vehicles::rocket::shield::effective_radius(
            cm.heat_shield.as_ref().unwrap().nose_radius_m,
            cm.radius_m,
        ) as f64,
    };
    let want = reference.fly(r0, v0, 0.02, |p| p.altitude < 12_000.0);
    // Arm the parachutes (they open themselves low enough and slow enough).
    app.world.get_mut::<Rocket>(body).unwrap().stage();
    let mut track = Vec::new();
    let mut hottest: f32 = 0.0;
    let mut opened = None;
    let mut splash = None;
    for i in 0..(2_400.0 * SIM_HZ) as usize {
        hold_shield_first(&mut app, body);
        app.update();
        let t = (i + 1) as f64 / SIM_HZ;
        let s = sample(&app, body, t);
        if i % (60.0 * SIM_HZ) as usize == 0 {
            println!(
                "t {t:6.0} s  alt {:6.1} km  v {:6.0} m/s  {:5.2} g  {:7.0} kW/m²",
                s.altitude / 1e3,
                s.speed,
                s.g,
                s.flux / 1e3
            );
        }
        track.push(s);
        hottest = hottest.max(app.world.get::<HeatShield>(body).unwrap().temperature_k);
        let rocket = app.world.get::<Rocket>(body).unwrap();
        if opened.is_none() && rocket.telemetry.chutes_open {
            opened = Some(s);
        }
        if s.altitude < 30.0 {
            splash = Some(s);
            break;
        }
    }
    save("reentry_engine", &track);
    save("reentry_reference", &want);
    let flown: Vec<Point> = track
        .iter()
        .copied()
        .filter(|p| p.altitude > 12_000.0)
        .collect();
    let (top, top_want) = (peak(&flown, |p| p.g), peak(&want, |p| p.g));
    let (hot, hot_want) = (peak(&flown, |p| p.flux), peak(&want, |p| p.flux));
    println!(
        "peak deceleration {:.2} g at {:.0} s, {:.1} km (reference {:.2} g at {:.0} s, {:.1} km)",
        top.g,
        top.t,
        top.altitude / 1e3,
        top_want.g,
        top_want.t,
        top_want.altitude / 1e3
    );
    println!(
        "peak heating {:.0} kW/m² at {:.0} s (reference {:.0} kW/m² at {:.0} s); shield at most {hottest:.0} K",
        hot.flux / 1e3,
        hot.t,
        hot_want.flux / 1e3,
        hot_want.t
    );
    assert!(
        (top.g - top_want.g).abs() < 0.03 * top_want.g,
        "peak {:.2} g, reference {:.2}",
        top.g,
        top_want.g
    );
    assert!((top.t - top_want.t).abs() < 4.0, "peak at {:.0} s", top.t);
    assert!(
        (top.altitude - top_want.altitude).abs() < 1_000.0,
        "peak at {:.1} km",
        top.altitude / 1e3
    );
    assert!(
        (hot.flux - hot_want.flux).abs() < 0.04 * hot_want.flux,
        "heating {:.0} kW/m², reference {:.0}",
        hot.flux / 1e3,
        hot_want.flux / 1e3
    );
    // Soyuz capsules that came home ballistic (2003, 2007, 2008) felt 8 to 9 g.
    assert!(
        (6.0..11.0).contains(&top.g),
        "peak {:.1} g for a ballistic return",
        top.g
    );
    let max_t = app.world.get::<HeatShield>(body).unwrap().max_temperature_k;
    assert!(
        hottest < max_t,
        "shield reached {hottest:.0} K of {max_t:.0}"
    );
    assert!(hottest > 1_000.0, "shield only reached {hottest:.0} K");

    let opened = opened.expect("parachutes open");
    let splash = splash.expect("down at the sea");
    // Under three round canopies the capsule falls at √(2mg / (ρ C_D A)) at sea level.
    let chute = cm.parachute.as_ref().unwrap();
    let (rho, _) = air.at(0.0);
    let terminal =
        (2.0 * cm.dry_mass_kg as f64 * G0 / (rho * chute.cd as f64 * chute.area_m2 as f64)).sqrt();
    println!(
        "parachutes open at {:.1} km, {:.0} s; down at {:.1} m/s after {:.0} s (terminal {terminal:.1} m/s; Apollo's three mains: 9.4 m/s)",
        opened.altitude / 1e3,
        opened.t,
        splash.speed,
        splash.t
    );
    assert!(
        (splash.speed - terminal).abs() < 0.08 * terminal,
        "down at {:.1} m/s, terminal {terminal:.1}",
        splash.speed
    );
}
