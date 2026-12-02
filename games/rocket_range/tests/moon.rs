//! The trip to the Moon and back, flown end to end: the heavy rocket launched from the Cape
//! in the day's window by its own ascent guidance, then flown by [`MoonMission`] through the
//! translunar injection, the coast (on the n-body rails: Earth, Moon and Sun together), the
//! corrections, lunar orbit insertion, two turns, the burn home and the way back to the top
//! of Earth's air. Every burn is flown by physics with the rocket's own engines. Checked
//! against the plan and against Apollo 8, the command and service modules' own trip.

use engine::prelude::*;
use engine_space::SpaceClock;
use engine_space::trip::launch_windows;
use engine_vehicles::rocket::{AscentGuidance, AscentPhase, presets};
use rocket_range::entry::{EntryGuidance, EntryPlugin};
use rocket_range::mission::{MoonMission, MoonMissionPlugin, MoonPhase, TripBodies};
use rocket_range::{PAD_LAT_DEG, PAD_LON_DEG, SIM_HZ, sim_app, spawn_on_pad};

const FT: f64 = 0.3048;
const AZIMUTH: f64 = 72.06;
const AZIMUTH_F32: f32 = 72.06;

fn clock(app: &App) -> f64 {
    app.world.resource::<SpaceClock>().seconds
}

#[test]
#[ignore = "flies a whole Moon trip (several minutes): cargo test -p rocket_range --test moon -- --ignored"]
fn heavy_rocket_flies_to_the_moon_and_home() {
    let wall = std::time::Instant::now();
    let mut app = sim_app();
    app.add_plugins((MoonMissionPlugin, EntryPlugin));
    let bodies = TripBodies::from_world(&mut app.world).expect("Earth and Moon");

    // Launch in the window: the plane of the ascent through where the Moon will be when the
    // ship gets there (about two and a half hours in the parking orbit and three days out).
    let now = clock(&app);
    let lead = 2.5 * 3600.0 + 3.0 * 86_400.0;
    let windows = launch_windows(
        &bodies.list,
        bodies.earth,
        bodies.moon,
        PAD_LAT_DEG,
        PAD_LON_DEG,
        AZIMUTH,
        now + 3600.0,
        lead,
        3.0,
    );
    let launch = *windows.first().expect("a launch window in three days");
    println!(
        "launch window {:.4} d (windows: {:?})",
        launch / 86_400.0,
        windows.iter().map(|w| w / 86_400.0).collect::<Vec<_>>()
    );
    app.world.resource_mut::<SpaceClock>().seconds = launch;
    app.update();
    app.insert_resource(bodies.clone());

    // The ascent to a 190 km parking orbit, as in the ascent test.
    let ship = spawn_on_pad(&mut app, &presets::heavy_reference());
    app.world.entity_mut(ship).insert(AscentGuidance {
        handover_gamma_deg: 19.1,
        max_accel_g: 4.0,
        ..AscentGuidance::circular(190_000.0, AZIMUTH_F32)
    });
    for _ in 0..(900.0 * SIM_HZ) as usize {
        app.update();
        let g = app.world.get::<AscentGuidance>(ship).unwrap();
        if matches!(g.phase, AscentPhase::Orbit | AscentPhase::Failed) {
            break;
        }
    }
    let g = app.world.get::<AscentGuidance>(ship).unwrap();
    assert_eq!(g.phase, AscentPhase::Orbit, "no parking orbit");
    println!(
        "parking orbit after {:.0} s ({:.0} s wall)",
        clock(&app) - launch,
        wall.elapsed().as_secs_f64()
    );

    // Then the trip, by itself.
    app.world.entity_mut(ship).insert(MoonMission::default());
    let mut seen = 0;
    let mut frames = 0u64;
    // The path for the proof page: the ship against Earth and the Moon against Earth, every
    // ten minutes of space time (and every ten seconds of a burn).
    let mut track: Vec<(f64, DVec3, DVec3)> = Vec::new();
    let give_up = launch + 9.0 * 86_400.0;
    loop {
        app.update();
        frames += 1;
        let m = app.world.get::<MoonMission>(ship).expect("mission");
        for n in &m.notes[seen..] {
            println!("{n}   ({:.0} s wall)", wall.elapsed().as_secs_f64());
        }
        seen = m.notes.len();
        if let (Some((t, re, _)), Some((_, rm, _))) = (m.seen_earth(), m.seen_moon()) {
            let gap = if m.burning().is_some() { 10.0 } else { 600.0 };
            if track.last().is_none_or(|l| t - l.0 >= gap) {
                track.push((t, re, re - rm));
            }
        }
        if frames.is_multiple_of(1_200)
            && let Some(b) = m.burn_progress()
        {
            let r = app
                .world
                .get::<engine_vehicles::rocket::Rocket>(ship)
                .unwrap();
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
            && frames.is_multiple_of(1_800)
            && let Some(s) = m.entry_now
        {
            println!(
                "  entry {:4.0} s: {:6.1} km, {:6.0} m/s, {:5.2} g, bank {:7.1}°, {:6.0} km to go   ({:.0} s wall)",
                s.t,
                s.altitude_m / 1e3,
                s.speed_mps,
                s.g,
                s.bank_deg,
                s.range_to_go_m / 1e3,
                wall.elapsed().as_secs_f64()
            );
        }
        // Nine days of space time, or a million frames (a stuck warp would never get there).
        if matches!(m.phase, MoonPhase::Arrived | MoonPhase::Failed)
            || clock(&app) > give_up
            || frames > 1_000_000
        {
            break;
        }
    }
    let m = app.world.get::<MoonMission>(ship).unwrap().clone();
    println!(
        "{frames} frames, {:.1} days, {:.0} s wall",
        (clock(&app) - launch) / 86_400.0,
        wall.elapsed().as_secs_f64()
    );
    for b in &m.burns {
        println!(
            "{:<6} planned {:8.1} m/s  flown {:8.1} m/s  {:6.1} s  left {:6.2} m/s  orbit {:9.1} × {:9.1} km",
            b.name,
            b.planned_dv,
            b.flown_dv,
            b.cutoff - b.ignite,
            b.left_ms.min(1e6),
            b.low_m / 1e3,
            b.high_m / 1e3
        );
    }
    save(&m, launch, &track);
    assert_eq!(m.phase, MoonPhase::Arrived, "{:#?}", m.notes);

    let burn = |name: &str| m.burns.iter().find(|b| b.name == name);

    // TLI: the third stage's second ignition, steered to the planned aim (Apollo 8 and 11
    // gave about 3 150 m/s in 5 min 18 s / 5 min 47 s).
    let tli = burn("TLI").expect("TLI");
    assert!(
        (tli.flown_dv - tli.planned_dv).abs() < 0.03 * tli.planned_dv,
        "TLI flown {:.0} m/s for {:.0} planned",
        tli.flown_dv,
        tli.planned_dv
    );
    assert!(
        (2_900.0..3_400.0).contains(&tli.flown_dv),
        "TLI {:.0} m/s",
        tli.flown_dv
    );
    // Apollo 8's J-2 burned 317.7 s for it (NASA SP-4029).
    let tli_s = tli.cutoff - tli.ignite;
    assert!(
        (tli_s - 317.7).abs() < 0.10 * 317.7,
        "TLI burned {tli_s:.0} s against Apollo 8's 317.7"
    );

    // The pass as flown (predicted from the real state an hour out, after the corrections):
    // 111 km over the Moon, as planned.
    let pass = m.flown_pass.expect("a pass");
    assert!(
        (pass.height_m - m.perilune_m).abs() < 5_000.0,
        "passed {:.1} km over the Moon",
        pass.height_m / 1e3
    );
    // Corrections: small (Apollo 8's were 20.4 and 1.4 ft/s out and 4.8 ft/s home, 6.2, 0.4 and 1.5 m/s).
    let mcc: f64 = m
        .burns
        .iter()
        .filter(|b| b.name.starts_with("MCC"))
        .map(|b| b.flown_dv)
        .sum();
    assert!(mcc < 30.0, "corrections took {mcc:.1} m/s");

    // Lunar orbit insertion: into 111 × 312 km (Apollo 8's 60 × 168 nmi), then a circle.
    let loi1 = burn("LOI-1").expect("LOI-1");
    assert!(
        (loi1.low_m - m.perilune_m).abs() < 10_000.0
            && (loi1.high_m - m.capture_apolune_m).abs() < 15_000.0,
        "after LOI-1 {:.0} × {:.0} km",
        loi1.low_m / 1e3,
        loi1.high_m / 1e3
    );
    // Apollo 8's LOI-1 burned 246.9 s on the service module's engine into 168.5 × 60.0 nmi
    // (NASA SP-4029): about 900 m/s by the rocket equation (the report gives no Δv).
    let apollo8_loi1 = 900.0;
    assert!(
        (loi1.flown_dv - apollo8_loi1).abs() < 0.10 * apollo8_loi1,
        "LOI-1 {:.0} m/s against Apollo 8's {apollo8_loi1:.0}",
        loi1.flown_dv
    );
    let loi2 = burn("LOI-2").expect("LOI-2");
    assert!(
        loi2.high_m - loi2.low_m < 15_000.0 && (loi2.low_m - m.perilune_m).abs() < 15_000.0,
        "after LOI-2 {:.0} × {:.0} km",
        loi2.low_m / 1e3,
        loi2.high_m / 1e3
    );

    // The burn home: Apollo 8's TEI gave 3 519.0 ft/s = 1 073 m/s in 203.7 s, for a
    // 57 h 24 min coast to the air (NASA SP-4029).
    let tei = burn("TEI").expect("TEI");
    let apollo8_tei = 3_519.0 * FT;
    assert!(
        (tei.flown_dv - apollo8_tei).abs() < 0.15 * apollo8_tei,
        "TEI {:.0} m/s against Apollo 8's {apollo8_tei:.0}",
        tei.flown_dv
    );

    // The top of the air (400 000 ft, 122 km): Apollo 8 came in at 36 221.1 ft/s = 11 040 m/s
    // (NASA SP-4029); −6.5° is the entry angle Apollo aimed for.
    let ei = m.entry.expect("entry interface");
    println!(
        "entry interface: {:.1} km, {:.0} m/s, {:.2}° ({:.1} h after TEI)",
        ei.height_m / 1e3,
        ei.speed_ms,
        ei.gamma_deg,
        (ei.t - tei.cutoff) / 3600.0
    );
    // Within a quarter degree, with the last trims flown on the attitude thrusters.
    assert!(
        (ei.gamma_deg + 6.5).abs() < 0.25,
        "came in at {:.2}°",
        ei.gamma_deg
    );
    assert!(
        (10_800.0..11_200.0).contains(&ei.speed_ms),
        "came in at {:.0} m/s",
        ei.speed_ms
    );
    assert!(
        ((ei.t - tei.cutoff) - m.home_in_s).abs() < 2.0 * 3600.0,
        "home in {:.1} h",
        (ei.t - tei.cutoff) / 3600.0
    );

    // Down through the air on the capsule's lift to the splash point, against Apollo 8:
    // 6.84 g at most, 1 292 nmi from the entry interface, 869 s, 1.4 nmi from the target.
    let eg = app
        .world
        .get::<EntryGuidance>(ship)
        .expect("entry guidance");
    let landing = m.landing.expect("splashdown");
    {
        let p = app.world.get::<Transform>(ship).unwrap().translation;
        let space = app.world.resource::<engine_space::SpaceState>();
        let earth = space.body("Earth").unwrap();
        let ground = app.world.resource::<engine::world::Ground>();
        println!(
            "down {:.1} m over sea level at world {p:?}, {:.0} km from the origin; Earth's centre {:?}; ground there {:?}",
            landing.altitude_m,
            p.length() / 1e3,
            earth.world_position,
            ground.0.sample(p)
        );
    }
    let peak = eg.peak_g();
    if let Ok(dir) = std::env::var("ROCKET_PROOF_DIR") {
        let mut csv = String::from("t,altitude_m,speed_mps,g,bank_deg,range_to_go_m,flux_w_m2\n");
        for s in &eg.log {
            csv += &format!(
                "{:.0},{:.0},{:.1},{:.3},{:.1},{:.0},{:.0}\n",
                s.t, s.altitude_m, s.speed_mps, s.g, s.bank_deg, s.range_to_go_m, s.flux_w_m2
            );
        }
        std::fs::write(format!("{dir}/moon_entry_track.csv"), csv).unwrap();
    }
    println!(
        "splashdown {:.0} s after the entry interface, {:.2} nmi from the target; peak {peak:.2} g",
        landing.t,
        landing.miss_m / 1_852.0
    );
    assert!(
        landing.miss_m < 2.0 * 1_852.0,
        "{:.2} nmi from the target",
        landing.miss_m / 1_852.0
    );
    // Within 12% of Apollo 8's: the peak climbs about 6 g a degree steeper the capsule comes
    // in (6.00 g at -6.35°, 7.00 at -6.52° in two runs), so it needs the last correction
    // home, a few tenths of a m/s, flown on the attitude thrusters (6.68 g at -6.47°).
    assert!((peak - 6.84).abs() < 0.12 * 6.84, "peak {peak:.2} g");
    // Apollo 8's heat shield (SP-4029): 296 BTU/ft²/s at most, 26 140 BTU/ft² in all. The
    // peak within a quarter (convection and the shock layer's light are each known to 20 to
    // 30 per cent: 3.16 MW/m² here). The load comes out a third short (207 MJ/m²): the
    // heating here is laminar and the shock layer's light that of air in equilibrium, and the
    // brighter glow of air not yet in equilibrium high up, early in the entry, is not there.
    let flux = eg.log.iter().map(|s| s.flux_w_m2).fold(0.0, f64::max);
    let load: f64 = eg.log.iter().map(|s| s.flux_w_m2).sum();
    println!(
        "heating at most {:.2} MW/m², {:.0} MJ/m² in all (Apollo 8: 3.36 MW/m², 297 MJ/m²)",
        flux / 1e6,
        load / 1e6
    );
    assert!(
        (flux / 3.36e6 - 1.0).abs() < 0.25,
        "heating at most {:.2} MW/m²",
        flux / 1e6
    );
    assert!(
        (0.6..1.3).contains(&(load / 297e6)),
        "{:.0} MJ/m² in all",
        load / 1e6
    );
    assert!(
        (landing.t - 869.2).abs() < 0.08 * 869.2,
        "{:.0} s from the entry interface to splashdown",
        landing.t
    );
    assert!(
        landing.altitude_m < 30.0,
        "stopped {:.0} m up",
        landing.altitude_m
    );
    assert!(
        (7.0..12.0).contains(&landing.speed_mps),
        "down at {:.1} m/s",
        landing.speed_mps
    );
}

/// The trip's burns and log as CSV for the proof page (`ROCKET_PROOF_DIR`).
fn save(m: &MoonMission, launch: f64, track: &[(f64, DVec3, DVec3)]) {
    let Ok(dir) = std::env::var("ROCKET_PROOF_DIR") else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let mut csv =
        String::from("burn,planned_ms,flown_ms,ignite_h,seconds,left_ms,low_km,high_km\n");
    for b in &m.burns {
        csv += &format!(
            "{},{:.2},{:.2},{:.4},{:.1},{},{:.2},{:.2}\n",
            b.name,
            b.planned_dv,
            b.flown_dv,
            (b.ignite - launch) / 3600.0,
            b.cutoff - b.ignite,
            if b.left_ms.is_finite() {
                format!("{:.3}", b.left_ms)
            } else {
                String::new()
            },
            b.low_m / 1e3,
            if b.high_m.is_finite() {
                b.high_m / 1e3
            } else {
                -1.0
            }
        );
    }
    std::fs::write(format!("{dir}/moon_burns.csv"), csv).unwrap();
    std::fs::write(format!("{dir}/moon_log.txt"), m.notes.join("\n")).unwrap();
    let mut path =
        String::from("t_h,ship_x_km,ship_y_km,ship_z_km,moon_x_km,moon_y_km,moon_z_km\n");
    for (t, r, moon) in track {
        path += &format!(
            "{:.4},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1}\n",
            (t - launch) / 3600.0,
            r.x / 1e3,
            r.y / 1e3,
            r.z / 1e3,
            moon.x / 1e3,
            moon.y / 1e3,
            moon.z / 1e3
        );
    }
    std::fs::write(format!("{dir}/moon_track.csv"), path).unwrap();
    if let Some(ei) = m.entry {
        std::fs::write(
            format!("{dir}/moon_entry.json"),
            format!(
                "{{\"t_h\":{:.4},\"height_km\":{:.3},\"speed_ms\":{:.2},\"gamma_deg\":{:.4}}}",
                (ei.t - launch) / 3600.0,
                ei.height_m / 1e3,
                ei.speed_ms,
                ei.gamma_deg
            ),
        )
        .unwrap();
    }
}
