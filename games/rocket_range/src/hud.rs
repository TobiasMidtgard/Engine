//! The flight display: what the rocket is doing (altitude, speeds, flight path angle, the
//! orbit it is in), how much it has left (stage and total Δv, burn time), the air on it
//! (Mach, dynamic pressure), the stage list, the guidance phase and the clock's warp.

use engine::prelude::*;
use engine::world::VehicleControls;
use engine_space::{SpaceClock, rails::OnRails};
use engine_ui::{El, UiData};
use engine_vehicles::VehicleTelemetry;
use engine_vehicles::rocket::{
    AscentGuidance, BellyflopGuidance, BellyflopPhase, LandingGuidance, LandingPhase, Rocket,
};
use rocket_range::apollo::{LmPhase, LunarAscent, LunarLanding, UpPhase, a11, a11_up};
use rocket_range::juno::{JunoAfterOrbit, JunoPhase, JunoTrip};
use rocket_range::mars::{MarsLanding, MarsPhase};
use rocket_range::mars_trip::{MarsAfterOrbit, MarsTrip, TripPhase, TripPlanets};
use rocket_range::mission::{MoonAfterOrbit, MoonMission, MoonPhase};
use rocket_range::rendezvous::{CrewMission, CrewPhase, clock_text, ms27};
use rocket_range::starship::StarshipFlight;
use rocket_range::webb::{WebbAfterOrbit, WebbPhase, WebbTrip};

const PANEL: &str = r##"{
  "id": "flight", "style": {"position": "absolute", "left": 28, "top": 28, "width": 430,
    "direction": "column", "gap": 6, "padding": [18, 22, 18, 22],
    "background": "#0b0f16cc", "radius": 10, "border_width": 1, "border_color": "#7fd4ff40"},
  "children": [
    {"text": "{ship.name}", "style": {"font_size": 22, "font_weight": 700, "color": "#e8f4ff"}},
    {"text": "{ship.phase}", "style": {"font_size": 15, "color": "#7fd4ff"}},
    {"text": "Altitude  {ship.alt_km:1} km", "style": {"font_size": 20, "color": "#ffffff"}},
    {"text": "Orbital speed  {ship.v_orbit:0} m/s   surface {ship.v_surface:0} m/s", "style": {"font_size": 16, "color": "#d0dae6"}},
    {"text": "Climb  {ship.climb:0} m/s   flight path {ship.gamma:1}°", "style": {"font_size": 16, "color": "#d0dae6"}},
    {"text": "{ship.apsides}", "style": {"font_size": 16, "color": "#ffd27f"}},
    {"text": "Mach {ship.mach:2}   q {ship.q_kpa:1} kPa (max {ship.max_q_kpa:1})   {ship.g:2} g", "style": {"font_size": 16, "color": "#d0dae6"}},
    {"text": "Throttle {ship.throttle:0} %   thrust {ship.thrust_mn:2} MN   TWR {ship.twr:2}", "style": {"font_size": 16, "color": "#d0dae6"}},
    {"text": "Mass {ship.mass_t:1} t   propellant {ship.prop_t:1} t", "style": {"font_size": 16, "color": "#d0dae6"}},
    {"text": "Δv  stage {ship.dv_stage:0} m/s ({ship.burn_s:0} s)   total {ship.dv_total:0} m/s", "style": {"font_size": 16, "color": "#9effa8"}},
    {"text": "Stage {ship.stage} of {ship.stages}: next  {ship.next}", "style": {"font_size": 16, "color": "#ffffff"}},
    {"text": "{ship.clock}   time ×{ship.warp:0}{ship.rails}", "style": {"font_size": 15, "color": "#8aa0b8"}}
  ]
}"##;

const TRIP: &str = r##"{
  "id": "trip", "style": {"position": "absolute", "right": 28, "top": 28, "width": 520,
    "direction": "column", "gap": 6, "padding": [18, 22, 18, 22],
    "background": "#0b0f16cc", "radius": 10, "border_width": 1, "border_color": "#ffd27f40"},
  "children": [
    {"text": "{trip.title}", "style": {"font_size": 22, "font_weight": 700, "color": "#fff1d6"}},
    {"text": "{trip.phase}", "style": {"font_size": 16, "color": "#ffd27f"}},
    {"text": "{trip.next}", "style": {"font_size": 16, "color": "#ffffff"}},
    {"text": "{trip.log0}", "style": {"font_size": 14, "color": "#c6d2de"}},
    {"text": "{trip.log1}", "style": {"font_size": 14, "color": "#c6d2de"}},
    {"text": "{trip.log2}", "style": {"font_size": 14, "color": "#c6d2de"}},
    {"text": "{trip.log3}", "style": {"font_size": 14, "color": "#c6d2de"}}
  ]
}"##;

const KEYS: &str = r##"{
  "id": "keys", "style": {"position": "absolute", "left": 28, "bottom": 24,
    "padding": [10, 16, 10, 16], "background": "#0b0f16aa", "radius": 8},
  "children": [
    {"text": "Space stage   G autopilot to orbit   K crew flight to the station   J Moon window   L fly to the Moon   Z/X throttle   WASDQE steer   T hold   , . time   M map   B booster view   Tab next rocket   R reset", "style": {"font_size": 15, "color": "#b8c6d6"}}
  ]
}"##;

pub fn spawn(world: &mut World) {
    for json in [PANEL, TRIP, KEYS] {
        match serde_json::from_str::<El>(json) {
            Ok(el) => {
                if let Err(e) = engine_ui::el::spawn(world, None, &el) {
                    engine::core::log::warn!("flight display: {e}");
                }
            }
            Err(e) => engine::core::log::warn!("flight display layout: {e}"),
        }
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update(
    range: Res<crate::Range>,
    clock: Res<SpaceClock>,
    mut data: ResMut<UiData>,
    ships: Query<(
        &Rocket,
        &VehicleTelemetry,
        &VehicleControls,
        Option<&AscentGuidance>,
        Option<&LandingGuidance>,
        Has<OnRails>,
        Option<&MarsLanding>,
    )>,
    gravity: Res<engine::world::Gravity>,
    bodies: Query<(&Transform, &engine::world::physics::Velocity)>,
    starship: Query<&StarshipFlight>,
    returns: Query<&BellyflopGuidance>,
    apollo: (Query<&LunarLanding>, Query<&LunarAscent>),
    trips: Query<&MoonMission>,
) {
    let Some(ship) = range.shown().filter(|&e| ships.contains(e)).or(range.ship) else {
        return;
    };
    let Ok((rocket, tel, controls, guidance, landing, railed, mars)) = ships.get(ship) else {
        return;
    };
    let rt = &rocket.telemetry;
    let (v_orbit, climb, gamma) = bodies.get(ship).map_or((0.0, 0.0, 0.0), |(t, v)| {
        let vi = gravity.inertial_velocity(t.translation, v.linear);
        let up = (t.translation - gravity.frame_pivot).normalize_or(DVec3::Y);
        let climb = vi.dot(up);
        let speed = vi.length();
        let gamma = if speed > 1.0 {
            (climb / speed).asin().to_degrees()
        } else {
            0.0
        };
        (speed, v.linear.as_dvec3().dot(up), gamma)
    });
    let seq = rocket.design.sequence();
    let next = seq
        .get(rocket.next_stage)
        .map_or("nothing left".to_string(), |s| s.name.clone());
    // Apollo's lander and Columbia: heights over Tranquility Base's level, Apollo's clock.
    let down = apollo.0.get(ship).ok();
    let up = apollo.1.iter().find(|m| m.lm == ship || m.csm == ship);
    let lunar = down.is_some() || up.is_some();
    let phase = match (guidance, landing) {
        _ if down.is_some() => down.map_or(String::new(), |m| capital(lm_phase(m.phase))),
        _ if up.is_some() => up.map_or(String::new(), |m| capital(up_phase(m))),
        _ if mars.is_some() => mars.map_or(String::new(), |m| capital(mars_phase(m.phase))),
        (_, Some(l)) => format!("Booster coming home: {}", landing_phase(l)),
        _ if returns.contains(ship) => returns.get(ship).map_or(String::new(), |b| {
            format!("Ship coming home: {}", ship_phase(b.phase))
        }),
        (Some(g), _) => format!("Autopilot: {:?}", g.phase),
        _ if rocket.clamped => "On the pad. Space lights the engines.".into(),
        _ => "Manual".into(),
    };
    let t = landing.map_or(guidance.map_or(0.0, |g| g.elapsed_s), |l| l.elapsed_s);
    let t = mars.map_or(t, |m| m.t);
    // Starship's stages both keep the flight's clock (the ship's ascent guidance stops at
    // cut-off, the booster's starts at staging).
    let t = starship
        .iter()
        .find_map(|f| f.liftoff_s)
        .map_or(t, |at| clock.seconds - at);
    let set = |data: &mut UiData, k: &str, v: serde_json::Value| data.set(&format!("ship.{k}"), v);
    use serde_json::json;
    set(&mut data, "name", json!(rocket.design.name));
    set(&mut data, "phase", json!(phase));
    let base = if lunar { a11::SITE_HEIGHT_M } else { 0.0 };
    set(&mut data, "alt_km", json!((tel.altitude_m - base) / 1e3));
    set(&mut data, "v_orbit", json!(v_orbit));
    set(&mut data, "v_surface", json!(tel.speed));
    set(&mut data, "climb", json!(climb));
    set(&mut data, "gamma", json!(gamma));
    set(&mut data, "ap_km", json!(apsis_km(tel.apoapsis_m)));
    set(&mut data, "pe_km", json!(apsis_km(tel.periapsis_m)));
    // Coming in from another planet the path is open (MSL arrived at 6 km/s, on a hyperbola).
    set(
        &mut data,
        "apsides",
        json!(if lunar && tel.periapsis_m < base - 50_000.0 {
            format!(
                "High point {:.1} km   falling to the ground",
                (tel.apoapsis_m - base).max(0.0) / 1e3
            )
        } else if lunar {
            format!(
                "High point {:.1} km   low point {:.1} km",
                (tel.apoapsis_m - base) / 1e3,
                (tel.periapsis_m - base) / 1e3
            )
        } else if !tel.apoapsis_m.is_finite() || tel.apoapsis_m > 1.0e11 {
            format!(
                "Escape path   periapsis {:.1} km",
                apsis_km(tel.periapsis_m)
            )
        } else {
            format!(
                "Apoapsis {:.1} km   periapsis {:.1} km",
                apsis_km(tel.apoapsis_m),
                apsis_km(tel.periapsis_m)
            )
        }),
    );
    set(&mut data, "mach", json!(rt.mach));
    set(&mut data, "q_kpa", json!(rt.q_pa / 1e3));
    set(&mut data, "max_q_kpa", json!(rt.max_q_pa / 1e3));
    set(&mut data, "g", json!(rt.axial_g));
    set(&mut data, "throttle", json!(controls.throttle * 100.0));
    set(&mut data, "thrust_mn", json!(rt.thrust_n / 1e6));
    set(&mut data, "twr", json!(rt.twr));
    set(&mut data, "mass_t", json!(rt.mass_kg / 1e3));
    set(&mut data, "prop_t", json!(rt.propellant_kg / 1e3));
    set(&mut data, "dv_stage", json!(rt.stage_delta_v_mps));
    set(&mut data, "burn_s", json!(rt.stage_burn_s));
    set(&mut data, "dv_total", json!(rt.total_delta_v_mps));
    set(&mut data, "stage", json!(rocket.next_stage));
    set(&mut data, "stages", json!(seq.len()));
    set(&mut data, "next", json!(next));
    set(&mut data, "t", json!(t));
    let get = down
        .map(|m| a11::PDI_S + m.t)
        .or_else(|| up.map(|m| m.get(clock.seconds)));
    // Artemis I's clock once the climb's guidance has handed over: elapsed time from liftoff,
    // in days as NASA wrote it (5/06:40:14).
    let met = trips
        .get(ship)
        .ok()
        .filter(|m| m.artemis.is_some())
        .map(|_| clock.seconds - rocket_range::artemis::launch_t());
    let clock_line = match (get, met) {
        (Some(g), _) => format!("GET {}", clock_text(g)),
        (None, Some(s)) => {
            let d = (s.max(0.0) / 86_400.0).floor();
            let rest = clock_text(s.max(0.0) - d * 86_400.0);
            let rest = if rest.len() < 8 {
                format!("0{rest}")
            } else {
                rest
            };
            format!("MET {d:.0}/{rest}")
        }
        _ => format!("T+ {t:.0} s"),
    };
    set(&mut data, "clock", json!(clock_line));
    set(&mut data, "warp", json!(clock.warp));
    set(
        &mut data,
        "rails",
        json!(if railed { "   on rails" } else { "" }),
    );
}

/// An apsis as the HUD shows it: telemetry already gives it as a height above the surface
/// (an escape orbit's apoapsis is infinite, and JSON has no infinity).
fn apsis_km(m: f64) -> f64 {
    if m.is_nan() {
        return 0.0;
    }
    m.clamp(-6_371_000.0, 1.0e12) / 1e3
}

/// The trip panel: where the Moon trip is, what comes next, and its last log lines.
pub fn update_trip(
    range: Res<crate::Range>,
    clock: Res<SpaceClock>,
    mut data: ResMut<UiData>,
    ships: Query<(Option<&MoonMission>, Option<&MoonAfterOrbit>)>,
) {
    use serde_json::json;
    let (m, after) = range
        .ship
        .and_then(|s| ships.get(s).ok())
        .unwrap_or((None, None));
    let waiting = after.is_some();
    let set = |data: &mut UiData, k: &str, v: String| data.set(&format!("trip.{k}"), json!(v));
    let artemis = range.pick == crate::SLS_PICK
        || after.is_some_and(|a| a.artemis)
        || m.is_some_and(|m| m.artemis.is_some());
    let Some(m) = m else {
        set(
            &mut data,
            "title",
            if artemis { "Artemis I" } else { "Moon trip" }.into(),
        );
        set(
            &mut data,
            "phase",
            if waiting && artemis {
                "SLS to the first orbit, then Orion on to the Moon".into()
            } else if waiting {
                "To orbit first, then on to the Moon".into()
            } else if artemis {
                "On pad 39B. J: Artemis I's launch day, G: fly it round the Moon and home".into()
            } else {
                "J: next launch window.  L: go (from the pad or from orbit)".into()
            },
        );
        for k in ["next", "log0", "log1", "log2", "log3"] {
            set(&mut data, k, String::new());
        }
        return;
    };
    let phase = match m.phase {
        MoonPhase::Parking => "In the parking orbit",
        MoonPhase::ToMoon => "On the way to the Moon",
        MoonPhase::LunarOrbit => "In orbit round the Moon",
        MoonPhase::Dro => "In the distant retrograde orbit",
        MoonPhase::Home => "On the way home",
        MoonPhase::Entry => "Coming down through Earth's air",
        MoonPhase::Arrived => "Down in the sea",
        MoonPhase::Failed => "Trip stopped",
    };
    set(
        &mut data,
        "title",
        if artemis { "Artemis I" } else { "Moon trip" }.into(),
    );
    set(&mut data, "phase", phase.into());
    let next = if let Some((burn, lit)) = m.burning() {
        format!("Burning: {burn}, {:.0} s", clock.seconds - lit)
    } else if let Some((what, at)) = m.next_event() {
        let left = (at - clock.seconds).max(0.0);
        let (h, min) = ((left / 3600.0).floor(), ((left % 3600.0) / 60.0).floor());
        format!("Next: {what} in {h:.0} h {min:02.0} min")
    } else {
        String::new()
    };
    set(&mut data, "next", next);
    let n = m.notes.len();
    for i in 0..4 {
        let line = n
            .checked_sub(4 - i)
            .and_then(|k| m.notes.get(k))
            .cloned()
            .unwrap_or_default();
        set(&mut data, &format!("log{i}"), line);
    }
}

/// A landing phase in plain words, with the engines it burns on.
fn landing_phase(l: &LandingGuidance) -> String {
    let engines = |n: u32| match n {
        1 => "one engine".to_string(),
        2 => "two engines".into(),
        3 => "three engines".into(),
        n => format!("{n} engines"),
    };
    match l.phase {
        LandingPhase::Separation => "let go of the upper stage".into(),
        LandingPhase::Flip => "turning round".into(),
        LandingPhase::Boostback => format!("boostback burn, {}", engines(l.boostback_nozzles)),
        LandingPhase::Coast => "coasting over the top, fins out".into(),
        LandingPhase::EntryBurn => format!("entry burn, {}", engines(l.entry_nozzles)),
        LandingPhase::Glide => "steering down on the grid fins".into(),
        LandingPhase::LandingBurn => {
            let n = if l.landing_heavy_nozzles > l.landing_nozzles
                && l.event("landing burn on its last engines").is_none()
            {
                l.landing_heavy_nozzles
            } else {
                l.landing_nozzles
            };
            format!("landing burn, {}", engines(n))
        }
        LandingPhase::Landed if l.catch_pins_y.is_some() => "caught by the tower's arms".into(),
        LandingPhase::Landed => "standing on the pad".into(),
        LandingPhase::Failed => "lost".into(),
    }
}

/// The right-hand panel while a booster is coming home: where it is, where it is headed and
/// what it has done (it takes the Moon trip's panel over; there is no trip with this rocket).
/// What Starship's ship is doing on its way home, in words.
fn ship_phase(p: BellyflopPhase) -> &'static str {
    match p {
        BellyflopPhase::Coast => "coasting, belly turned to the way it meets the air",
        BellyflopPhase::Entry => "entry, belly first at 65° to the air",
        BellyflopPhase::BellyFlop => "belly flop, falling flat on its flaps",
        BellyflopPhase::Flip => "flip, swinging upright on its engines",
        BellyflopPhase::LandingBurn => "landing burn",
        BellyflopPhase::Down => "down on the sea",
        BellyflopPhase::Failed => "lost",
    }
}

pub fn update_recovery(
    range: Res<crate::Range>,
    mut data: ResMut<UiData>,
    boosters: Query<&LandingGuidance>,
    starship: Query<&StarshipFlight>,
) {
    use serde_json::json;
    // Booster times on Starship's flight clock (its own starts at staging).
    let from = starship
        .iter()
        .find_map(|f| f.booster_from_s)
        .unwrap_or(0.0);
    let set = |data: &mut UiData, k: &str, v: String| data.set(&format!("trip.{k}"), json!(v));
    let Some(l) = boosters.iter().next() else {
        if range.crafts[range.pick].is_some() {
            set(&mut data, "title", "Booster recovery".into());
            set(
                &mut data,
                "phase",
                "G: fly to orbit. The booster comes home by itself.".into(),
            );
            set(
                &mut data,
                "next",
                "In orbit, Space lets the satellites go.".into(),
            );
        }
        return;
    };
    set(&mut data, "title", "Booster recovery".into());
    set(&mut data, "phase", {
        let p = landing_phase(l);
        let mut c = p.chars();
        c.next()
            .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
    });
    let next = match (l.touchdown, l.track.last()) {
        (Some(t), _) => format!(
            "Down {:.1} m from the pad's centre at {:.1} m/s, {:.1} t of propellant left",
            t.miss_m,
            t.sink_ms,
            t.propellant_kg / 1e3
        ),
        (None, Some(s)) => format!(
            "{:.1} km up, {:.0} m/s, {:.1} km from the pad, headed {} off",
            s.altitude_m / 1e3,
            s.speed,
            s.range_m / 1e3,
            if s.predicted_miss_m >= 2_000.0 {
                format!("{:.0} km", s.predicted_miss_m / 1e3)
            } else {
                format!("{:.0} m", s.predicted_miss_m)
            }
        ),
        _ => String::new(),
    };
    set(&mut data, "next", next);
    let n = l.events.len();
    for i in 0..4 {
        let line = n
            .checked_sub(4 - i)
            .and_then(|k| l.events.get(k))
            .map(|e| {
                format!(
                    "T+{:.0} s  {}  {:.1} km  {:.0} m/s",
                    from + e.sample.t,
                    e.what,
                    e.sample.altitude_m / 1e3,
                    e.sample.speed
                )
            })
            .unwrap_or_default();
        set(&mut data, &format!("log{i}"), line);
    }
}

/// The right-hand panel on the crew flight to the station: where the trip is against Soyuz
/// MS-27's, the next burn, the close approach's numbers and the last log lines.
pub fn update_crew(
    range: Res<crate::Range>,
    clock: Res<SpaceClock>,
    mut data: ResMut<UiData>,
    missions: Query<&CrewMission>,
) {
    use serde_json::json;
    let set = |data: &mut UiData, k: &str, v: String| data.set(&format!("trip.{k}"), json!(v));
    let Some(m) = missions.iter().next() else {
        // On the pad: the crew launcher's flight is to the station, not a booster's recovery.
        if range.crafts[range.pick]
            .as_ref()
            .is_some_and(|c| c.name.starts_with("Crew"))
        {
            set(&mut data, "title", "Crew flight to the station".into());
            set(
                &mut data,
                "phase",
                "G: fly to the station. The flight flies itself.".into(),
            );
            set(
                &mut data,
                "next",
                "Up the station's plane, two phasing burns, the approach and docking".into(),
            );
        }
        return;
    };
    let since = m.launch_t.map_or(0.0, |l| clock.seconds - l);
    set(&mut data, "title", "Crew flight to the station".into());
    let phase = match m.phase {
        CrewPhase::Ascent => "Up the station's plane to a 200 × 242 km orbit",
        CrewPhase::Phasing => "Phasing: catching up from behind and below",
        CrewPhase::Approach => "Close approach on the thrusters",
        CrewPhase::Docked => "Docked",
        CrewPhase::Failed => "Flight stopped",
    };
    set(
        &mut data,
        "phase",
        format!("L+{}   {phase}", clock_text(since)),
    );
    let next = if let Some(b) = m.burning() {
        format!("Burning: {b}")
    } else if m.phase == CrewPhase::Approach {
        match m.approach.last() {
            Some(s) => format!(
                "{:.0} m to the port, closing {:.2} m/s, {:.2} m off its axis",
                s.range_m, s.closing_ms, s.offset_m
            ),
            None => String::new(),
        }
    } else if m.phase == CrewPhase::Docked {
        format!(
            "Docked at L+{} (Soyuz MS-27: L+{})",
            clock_text(m.docked_s),
            clock_text(ms27::DOCKED_S)
        )
    } else if let Some((what, at)) = m.next_burn() {
        format!(
            "Next: {what} at L+{} (in {})",
            clock_text(at),
            clock_text(at - since)
        )
    } else if m.phase == CrewPhase::Phasing {
        format!(
            "Next: close approach at L+{} (in {})",
            clock_text(ms27::APPROACH_S),
            clock_text(ms27::APPROACH_S - since)
        )
    } else {
        String::new()
    };
    set(&mut data, "next", next);
    let n = m.notes.len();
    for i in 0..4 {
        let line = n
            .checked_sub(4 - i)
            .and_then(|k| m.notes.get(k))
            .cloned()
            .unwrap_or_default();
        set(&mut data, &format!("log{i}"), line);
    }
}

/// The right-hand panel on the crew ship's return: where it is against Soyuz MS-26's, what
/// comes next and the last log lines.
pub fn update_return(
    clock: Res<SpaceClock>,
    mut data: ResMut<UiData>,
    returns: Query<&rocket_range::crew_return::CrewReturn>,
) {
    use rocket_range::crew_return::{ReturnPhase, ms26};
    use serde_json::json;
    let Some(m) = returns.iter().next() else {
        return;
    };
    let set = |data: &mut UiData, k: &str, v: String| data.set(&format!("trip.{k}"), json!(v));
    set(&mut data, "title", "Crew ship coming home".into());
    let since = m.since(clock.seconds);
    let phase = match m.phase {
        ReturnPhase::Planning => "Docked: finding the day's pass home",
        ReturnPhase::Waiting => "Docked: waiting for the pass home",
        ReturnPhase::Undocking => "Undocked, backing away",
        ReturnPhase::Coast => "Coasting to the deorbit burn",
        ReturnPhase::Deorbit => "Deorbit burn",
        ReturnPhase::Falling => "Falling to the air",
        ReturnPhase::Entry => "Entry: steering on the capsule's lift",
        ReturnPhase::Parachutes => "Under the parachutes",
        ReturnPhase::Down => "Down on the ground",
        ReturnPhase::Failed => "Return stopped",
    };
    let clock_or = |s: f64| {
        if s >= 0.0 {
            format!("U+{}", clock_text(s))
        } else {
            format!("U-{}", clock_text(-s))
        }
    };
    set(&mut data, "phase", format!("{}   {phase}", clock_or(since)));
    let next = match m.phase {
        ReturnPhase::Planning | ReturnPhase::Waiting => format!(
            "Undocking in {}",
            clock_text((m.undock_at - clock.seconds).max(0.0))
        ),
        ReturnPhase::Undocking | ReturnPhase::Coast => format!(
            "Next: deorbit burn at U+{} (Soyuz MS-26: U+{})",
            clock_text(m.plan.map_or(ms26::DEORBIT_S, |p| p.burn_at
                - m.undock_at
                - ms26::DEORBIT_BURN_S * 0.5)),
            clock_text(ms26::DEORBIT_S)
        ),
        ReturnPhase::Deorbit => format!("Burning: {:.1} m/s retrograde", m.deorbit_planned_ms),
        ReturnPhase::Falling => "Next: module separation at 140 km".into(),
        ReturnPhase::Entry => format!("Peak so far {:.1} g (Soyuz 4 to 5)", m.peak_g),
        ReturnPhase::Parachutes => "Soft-landing motor a metre over the ground".into(),
        ReturnPhase::Down => format!(
            "Down at U+{} at {:.1} m/s, {:.1} km from the site (Soyuz MS-26: U+{})",
            clock_text(m.landed_s),
            m.touchdown_ms,
            m.miss_m / 1e3,
            clock_text(ms26::LANDING_S)
        ),
        ReturnPhase::Failed => String::new(),
    };
    set(&mut data, "next", next);
    let n = m.notes.len();
    for i in 0..4 {
        let line = n
            .checked_sub(4 - i)
            .and_then(|k| m.notes.get(k))
            .cloned()
            .unwrap_or_default();
        set(&mut data, &format!("log{i}"), line);
    }
}

/// First letter capital.
fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// A Mars landing phase in plain words.
fn mars_phase(p: MarsPhase) -> &'static str {
    match p {
        MarsPhase::Entry => "entry: steering on the aeroshell's lift",
        MarsPhase::Straighten => "straighten up and fly right",
        MarsPhase::Parachute => "under the parachute",
        MarsPhase::Powered => "powered descent, eight engines",
        MarsPhase::SkyCrane => "sky crane: the rover on its bridles",
        MarsPhase::Flyaway => "descent stage flying away",
        MarsPhase::Down => "the rover on the ground",
    }
}

/// The right-hand panel on the Mars landing: where it is against Curiosity's own landing,
/// and the last log lines.
pub fn update_mars(mut data: ResMut<UiData>, landings: Query<&MarsLanding>) {
    use rocket_range::mars::msl;
    use serde_json::json;
    let Some(m) = landings.iter().next() else {
        return;
    };
    let set = |data: &mut UiData, k: &str, v: String| data.set(&format!("trip.{k}"), json!(v));
    set(&mut data, "title", "Curiosity to Gale crater".into());
    set(
        &mut data,
        "phase",
        format!("EI+{:.0} s   {}", m.t, capital(mars_phase(m.phase))),
    );
    let next = match m.phase {
        MarsPhase::Entry => format!("Peak so far {:.1} g (MSL {:.1})", m.peak_g, msl::PEAK_G),
        MarsPhase::Straighten => format!(
            "Parachute at {:.0} m/s (MSL at EI+{:.0} s)",
            msl::CHUTE_SPEED_MPS,
            msl::CHUTE_S
        ),
        MarsPhase::Parachute => format!(
            "Backshell away {:.0} m over the ground (MSL at EI+{:.0} s)",
            msl::BACKSHELL_AGL_M,
            msl::BACKSHELL_S
        ),
        MarsPhase::Powered | MarsPhase::SkyCrane | MarsPhase::Flyaway => format!(
            "Hydrazine burned {:.0} kg so far (MSL {:.0} kg in all)",
            m.propellant_at_powered - m.log.last().map_or(0.0, |s| s.propellant_kg),
            msl::PROPELLANT_USED_KG
        ),
        MarsPhase::Down => format!(
            "Down at {:.2} m/s, {:.2} km from the target (MSL {:.2} m/s, {:.2} km)",
            m.touchdown.0,
            m.miss_m / 1e3,
            msl::TOUCHDOWN_MPS,
            msl::MISS_M / 1e3
        ),
    };
    set(&mut data, "next", next);
    let n = m.notes.len();
    for i in 0..4 {
        let line = n
            .checked_sub(4 - i)
            .and_then(|k| m.notes.get(k))
            .map(|(t, s)| format!("EI+{t:.0} s  {s}"))
            .unwrap_or_default();
        set(&mut data, &format!("log{i}"), line);
    }
}

/// A Mars trip phase in plain words.
fn trip_phase(p: TripPhase) -> &'static str {
    match p {
        TripPhase::Parking => "parking orbit, coasting to the burn",
        TripPhase::Injection => "the Centaur's burn out to Mars",
        TripPhase::Cruise => "cruise round the Sun",
        TripPhase::Approach => "approach, the capsule on its own",
        TripPhase::Landing => "entry, descent and landing",
        TripPhase::Landed => "landed in Gale crater",
        TripPhase::Failed => "the trip has failed",
    }
}

/// The right-hand panel on the way to Mars (the Atlas picked, on its way to orbit, or the
/// trip flying): days out, distances, what comes next and the last log lines. The landing's
/// own panel takes over at the entry interface.
pub fn update_mars_trip(
    range: Res<crate::Range>,
    clock: Res<SpaceClock>,
    mut data: ResMut<UiData>,
    ships: Query<(Option<&MarsTrip>, Has<MarsAfterOrbit>)>,
) {
    use serde_json::json;
    let (m, waiting) = range
        .ship
        .and_then(|s| ships.get(s).ok())
        .unwrap_or((None, false));
    if m.is_none() && !waiting && range.pick != crate::ATLAS_PICK {
        return;
    }
    let set = |data: &mut UiData, k: &str, v: String| data.set(&format!("trip.{k}"), json!(v));
    set(&mut data, "title", "Curiosity to Mars".into());
    let Some(m) = m else {
        set(
            &mut data,
            "phase",
            if waiting {
                "Atlas V 541 to a 165 × 324 km parking orbit".into()
            } else {
                "On the pad. J: MSL's launch day, G: fly it to Mars".into()
            },
        );
        set(
            &mut data,
            "next",
            "MSL: 26 Nov 2011 15:02 UTC, Gale crater on 6 Aug 2012".into(),
        );
        for i in 0..4 {
            set(&mut data, &format!("log{i}"), String::new());
        }
        return;
    };
    let t = clock.seconds;
    let days = (t - m.launch_t) / 86_400.0;
    let far = m
        .seen()
        .map(|(_, _, earth, mars)| {
            format!(
                "   Earth {:.1} M km, Mars {:.1} M km",
                earth.length() / 1e9,
                mars.length() / 1e9
            )
        })
        .unwrap_or_default();
    set(
        &mut data,
        "phase",
        format!("L+{days:.2} d   {}{far}", capital(trip_phase(m.phase))),
    );
    let next = match (m.burn_progress(), m.next_event()) {
        (Some(b), _) => format!(
            "{}: {:.2} of {:.2} m/s flown",
            b.name, b.flown_dv, b.planned_dv
        ),
        (None, Some((what, at))) => {
            let wait = if at - t > 2.0 * 86_400.0 {
                format!("{:.1} days", (at - t) / 86_400.0)
            } else {
                clock_text(at - t)
            };
            format!("Next: {what} in {wait}")
        }
        _ => format!("{:.0} million km round the Sun", m.travelled_m / 1e9),
    };
    set(&mut data, "next", next);
    let n = m.notes.len();
    for i in 0..4 {
        let line = n
            .checked_sub(4 - i)
            .and_then(|k| m.notes.get(k))
            .cloned()
            .unwrap_or_default();
        set(&mut data, &format!("log{i}"), line);
    }
}

fn juno_phase(p: JunoPhase) -> &'static str {
    match p {
        JunoPhase::Parking => "parking orbit, coasting to the burn",
        JunoPhase::Injection => "the Centaur's burn out of Earth orbit",
        JunoPhase::Cruise => "out round the Sun, past Mars's orbit and back",
        JunoPhase::Flyby => "the Earth flyby",
        JunoPhase::ToJupiter => "on to Jupiter",
        JunoPhase::Arrival => "coming in to Jupiter",
        JunoPhase::Orbit => "in orbit round Jupiter",
        JunoPhase::Done => "in orbit round Jupiter, perijove 1 passed",
        JunoPhase::Failed => "the trip has failed",
    }
}

/// The right-hand panel on the way to Jupiter: days out, distances, what comes next and the
/// last log lines.
pub fn update_juno(
    range: Res<crate::Range>,
    clock: Res<SpaceClock>,
    planets: Option<Res<TripPlanets>>,
    mut data: ResMut<UiData>,
    ships: Query<(Option<&JunoTrip>, Has<JunoAfterOrbit>)>,
) {
    use serde_json::json;
    let (m, waiting) = range
        .ship
        .and_then(|s| ships.get(s).ok())
        .unwrap_or((None, false));
    if m.is_none() && !waiting && range.pick != crate::JUNO_PICK {
        return;
    }
    let set = |data: &mut UiData, k: &str, v: String| data.set(&format!("trip.{k}"), json!(v));
    set(&mut data, "title", "Juno to Jupiter".into());
    let Some(m) = m else {
        set(
            &mut data,
            "phase",
            if waiting {
                "Atlas V 551 to a 169 × 226 km parking orbit".into()
            } else {
                "On the pad. J: Juno's launch day, G: fly it to Jupiter".into()
            },
        );
        set(
            &mut data,
            "next",
            "Juno: 5 Aug 2011 16:25 UTC, Earth flyby 9 Oct 2013, Jupiter 5 Jul 2016".into(),
        );
        for i in 0..4 {
            set(&mut data, &format!("log{i}"), String::new());
        }
        return;
    };
    let t = clock.seconds;
    let days = (t - m.launch_t) / 86_400.0;
    let far = planets
        .as_deref()
        .and_then(|p| m.distances(p))
        .map(|(sun, earth, jup)| {
            format!(
                "   Sun {:.2} AU, Earth {:.1} M km, Jupiter {:.1} M km",
                sun / engine_space::AU,
                earth / 1e9,
                jup / 1e9
            )
        })
        .unwrap_or_default();
    set(
        &mut data,
        "phase",
        format!("L+{days:.2} d   {}{far}", capital(juno_phase(m.phase))),
    );
    let next = match (m.burn_progress(), m.next_event()) {
        (Some(b), _) => format!(
            "{}: {:.2} of {:.2} m/s flown",
            b.name, b.flown_dv, b.planned_dv
        ),
        (None, Some((what, at))) => {
            let wait = if at - t > 2.0 * 86_400.0 {
                format!("{:.1} days", (at - t) / 86_400.0)
            } else {
                clock_text(at - t)
            };
            format!("Next: {what} in {wait}")
        }
        _ => format!("{:.0} million km round the Sun", m.travelled_m / 1e9),
    };
    set(&mut data, "next", next);
    let n = m.notes.len();
    for i in 0..4 {
        let line = n
            .checked_sub(4 - i)
            .and_then(|k| m.notes.get(k))
            .cloned()
            .unwrap_or_default();
        set(&mut data, &format!("log{i}"), line);
    }
}

fn lm_phase(p: LmPhase) -> &'static str {
    match p {
        LmPhase::Braking => "P63 braking: the descent engine slowing Eagle out of orbit",
        LmPhase::Approach => "P64 approach: windows forward, the site in view",
        LmPhase::Landing => "P66 landing: Armstrong flying it down by hand",
        LmPhase::Contact => "contact light",
        LmPhase::Down => "down at Tranquility Base",
        LmPhase::Failed => "landing failed",
    }
}

fn up_phase(m: &LunarAscent) -> &'static str {
    match m.phase {
        UpPhase::Surface => "at Tranquility Base, waiting for liftoff",
        UpPhase::Ascent => "P12 ascent: the ascent engine climbing to orbit",
        UpPhase::Coast if m.burning().is_some() => "rendezvous burn on the thrusters",
        UpPhase::Coast => "coelliptic rendezvous: closing on Columbia from below",
        UpPhase::Approach => "braking and docking with Columbia",
        UpPhase::Docked => "docked with Columbia",
        UpPhase::Failed => "flight back up failed",
    }
}

/// The right-hand panel on Apollo 11's landing and the flight back up to Columbia.
pub fn update_apollo(
    clock: Res<SpaceClock>,
    mut data: ResMut<UiData>,
    downs: Query<&LunarLanding>,
    ups: Query<&LunarAscent>,
) {
    use serde_json::json;
    let set = |data: &mut UiData, k: &str, v: String| data.set(&format!("trip.{k}"), json!(v));
    let notes: Vec<(f64, String)> = if let Some(m) = downs.iter().next() {
        set(&mut data, "title", "Apollo 11: Eagle to the Moon".into());
        let get = a11::PDI_S + m.t;
        set(
            &mut data,
            "phase",
            format!("GET {}   {}", clock_text(get), capital(lm_phase(m.phase))),
        );
        let next = m.log.last().map_or(String::new(), |l| {
            format!(
                "{:.0} m over the site's level, {:.0} m/s forward, {:+.1} m/s, {:.0} kg left",
                l.altitude_m, l.forward_mps, l.climb_mps, l.propellant_kg
            )
        });
        set(&mut data, "next", next);
        m.notes
            .iter()
            .map(|(t, w)| (a11::PDI_S + t, w.clone()))
            .collect()
    } else if let Some(m) = ups.iter().next() {
        set(
            &mut data,
            "title",
            "Apollo 11: Eagle back to Columbia".into(),
        );
        let get = m.get(clock.seconds);
        set(
            &mut data,
            "phase",
            format!("GET {}   {}", clock_text(get), capital(up_phase(m))),
        );
        let columbia = if m.range_m < 1.0e7 {
            if m.range_m >= 2_000.0 {
                format!(", Columbia {:.1} km away", m.range_m / 1e3)
            } else {
                format!(", Columbia {:.0} m away", m.range_m)
            }
        } else {
            String::new()
        };
        let next = if m.phase == UpPhase::Surface {
            format!(
                "Liftoff in {}{columbia}",
                clock_text(a11_up::LIFTOFF_S - get)
            )
        } else if let Some(b) = m.burning() {
            format!("Burning: {b}{columbia}")
        } else if let Some((at, b)) = m.queue.first().filter(|(at, _)| *at > get) {
            format!("Next: {} in {}{columbia}", b.name(), clock_text(at - get))
        } else {
            columbia.trim_start_matches(", ").to_string()
        };
        set(&mut data, "next", next);
        m.notes.clone()
    } else {
        return;
    };
    let n = notes.len();
    for i in 0..4 {
        let line = n
            .checked_sub(4 - i)
            .and_then(|k| notes.get(k))
            .map(|(g, w)| format!("{}  {w}", clock_text(*g)))
            .unwrap_or_default();
        set(&mut data, &format!("log{i}"), line);
    }
}

fn webb_phase(p: WebbPhase) -> &'static str {
    match p {
        WebbPhase::Injected => "on the way out, just off the upper stage",
        WebbPhase::Cruise => "on the way out to L2",
        WebbPhase::Orbit => "in orbit round L2",
        WebbPhase::Done => "in orbit round L2, the first pictures taken",
        WebbPhase::Failed => "the trip has failed",
    }
}

/// The right-hand panel on the way to L2: days out, distance from Earth, the orbit's reach,
/// what comes next and the last log lines.
pub fn update_webb(
    range: Res<crate::Range>,
    clock: Res<SpaceClock>,
    mut data: ResMut<UiData>,
    ships: Query<(Option<&WebbTrip>, Has<WebbAfterOrbit>)>,
) {
    use serde_json::json;
    let (m, waiting) = range
        .ship
        .and_then(|s| ships.get(s).ok())
        .unwrap_or((None, false));
    if m.is_none() && !waiting && range.pick != crate::WEBB_PICK {
        return;
    }
    let set = |data: &mut UiData, k: &str, v: String| data.set(&format!("trip.{k}"), json!(v));
    set(&mut data, "title", "James Webb to L2".into());
    let Some(m) = m else {
        set(
            &mut data,
            "phase",
            if waiting {
                "Ariane 5 ECA straight onto the way out to L2".into()
            } else {
                "On the pad at Kourou. J: Webb's launch day, G: fly it to L2".into()
            },
        );
        set(
            &mut data,
            "next",
            "Webb: 25 Dec 2021 12:20 UTC, L2 24 Jan 2022, first pictures 12 Jul 2022".into(),
        );
        for i in 0..4 {
            set(&mut data, &format!("log{i}"), String::new());
        }
        return;
    };
    let t = clock.seconds;
    let days = (t - m.launch_t) / 86_400.0;
    let reach = if matches!(m.phase, WebbPhase::Orbit | WebbPhase::Done) {
        format!(
            ", orbit ±{:.0}k km across, ±{:.0}k km off the ecliptic",
            m.reach.y_max / 1e6,
            m.reach.z_max / 1e6
        )
    } else {
        String::new()
    };
    set(
        &mut data,
        "phase",
        format!(
            "L+{days:.2} d   {}   {:.0}k km from Earth{reach}",
            capital(webb_phase(m.phase)),
            m.from_earth_m / 1e6
        ),
    );
    let next = match (m.burn_progress(), m.next_event()) {
        (Some(b), _) => format!(
            "{}: {:.2} of {:.2} m/s flown",
            b.name, b.flown_dv, b.planned_dv
        ),
        (None, Some((what, at))) => {
            let wait = if at - t > 2.0 * 86_400.0 {
                format!("{:.1} days", (at - t) / 86_400.0)
            } else {
                clock_text(at - t)
            };
            format!("Next: {what} in {wait}")
        }
        _ => String::new(),
    };
    set(&mut data, "next", next);
    let n = m.notes.len();
    for i in 0..4 {
        let line = n
            .checked_sub(4 - i)
            .and_then(|k| m.notes.get(k))
            .cloned()
            .unwrap_or_default();
        set(&mut data, &format!("log{i}"), line);
    }
}

fn glide_phase(p: engine_vehicles::rocket::GlidePhase) -> &'static str {
    use engine_vehicles::rocket::GlidePhase as P;
    match p {
        P::Coast => "nose up at 40°, waiting for the air",
        P::Entry => "entry: banking to bleed off the energy",
        P::Taem => "terminal area energy management",
        P::Approach => "on the outer glide slope",
        P::Flare => "the flare",
        P::Rollout => "rolling out",
        P::Stopped => "wheel stop",
        P::Failed => "the landing has failed",
    }
}

/// The right-hand panel for STS-133: mission time (or UTC on landing day), the phase, the
/// numbers that matter in it, and the last log lines.
pub fn update_shuttle(
    clock: Res<SpaceClock>,
    mut data: ResMut<UiData>,
    ups: Query<(&rocket_range::shuttle::ShuttleFlight, &Rocket)>,
    downs: Query<(
        &rocket_range::shuttle::ShuttleReturn,
        &Rocket,
        Option<&engine_vehicles::rocket::GlideGuidance>,
    )>,
) {
    use rocket_range::shuttle::{DownPhase, UpPhase, met_text, utc_text};
    use serde_json::json;
    let set = |data: &mut UiData, k: &str, v: String| data.set(&format!("trip.{k}"), json!(v));
    let notes: Vec<String> = if let Some((m, r)) = ups.iter().next() {
        set(&mut data, "title", "STS-133: Discovery to orbit".into());
        let phase = match m.phase {
            UpPhase::Ascent if m.liftoff_clock.is_none() => "on pad 39A",
            UpPhase::Ascent => "climbing",
            UpPhase::Meco => "main engines cut off",
            UpPhase::TankAway => "the external tank away",
            UpPhase::ToApogee => "coasting up to OMS-2",
            UpPhase::Oms2 => "OMS-2 burn",
            UpPhase::Orbit => "in orbit",
            UpPhase::Failed => "the ascent has failed",
        };
        set(
            &mut data,
            "phase",
            format!("{}   {}", met_text(clock.seconds), capital(phase)),
        );
        let t = &r.telemetry;
        set(
            &mut data,
            "next",
            format!(
                "{:.1} km up, Mach {:.1}, {:.2} g, {:.0} t",
                t.altitude_m / 1e3,
                t.mach,
                t.axial_g,
                t.mass_kg / 1e3
            ),
        );
        m.notes
            .iter()
            .map(|(at, w)| format!("T+{}  {w}", clock_text(*at)))
            .collect()
    } else if let Some((m, r, g)) = downs.iter().next() {
        set(
            &mut data,
            "title",
            "STS-133: Discovery home to Florida".into(),
        );
        let phase = match (m.phase, g) {
            (DownPhase::Wait, _) => "heads down, tail first, waiting for the burn",
            (DownPhase::Deorbit, _) => "deorbit burn",
            (DownPhase::Glide, Some(g)) => glide_phase(g.phase),
            (DownPhase::Glide, None) => "falling to the air",
            (DownPhase::Stopped, _) => "wheel stop on runway 15",
            (DownPhase::Failed, _) => "the landing has failed",
        };
        set(
            &mut data,
            "phase",
            format!("{} UTC   {}", utc_text(clock.seconds), capital(phase)),
        );
        let next = match g.and_then(|g| g.track.last()) {
            Some(x) => format!(
                "{:.1} km up, Mach {:.1}, {:.0} KEAS, {:.0} km to go, α {:.0}°, bank {:.0}°",
                x.altitude_m / 1e3,
                x.mach,
                x.eas_kt,
                x.to_go_m / 1e3,
                x.alpha_deg,
                x.bank_deg
            ),
            None => format!(
                "{:.0} km up, {:.0} t",
                r.telemetry.altitude_m / 1e3,
                r.telemetry.mass_kg / 1e3
            ),
        };
        set(&mut data, "next", next);
        m.notes
            .iter()
            .map(|(at, w)| format!("{}  {w}", utc_text(*at)))
            .collect()
    } else {
        return;
    };
    let n = notes.len();
    for i in 0..4 {
        let line = n
            .checked_sub(4 - i)
            .and_then(|k| notes.get(k))
            .cloned()
            .unwrap_or_default();
        set(&mut data, &format!("log{i}"), line);
    }
}
