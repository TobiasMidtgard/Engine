//! The flight display: what the rocket is doing (altitude, speeds, flight path angle, the
//! orbit it is in), how much it has left (stage and total Δv, burn time), the air on it
//! (Mach, dynamic pressure), the stage list, the guidance phase and the clock's warp.

use engine::prelude::*;
use engine::world::VehicleControls;
use engine_space::{SpaceClock, rails::OnRails};
use engine_ui::{El, UiData};
use engine_vehicles::VehicleTelemetry;
use engine_vehicles::rocket::{AscentGuidance, Rocket};
use rocket_range::mission::{MoonAfterOrbit, MoonMission, MoonPhase};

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
    {"text": "Apoapsis {ship.ap_km:1} km   periapsis {ship.pe_km:1} km", "style": {"font_size": 16, "color": "#ffd27f"}},
    {"text": "Mach {ship.mach:2}   q {ship.q_kpa:1} kPa (max {ship.max_q_kpa:1})   {ship.g:2} g", "style": {"font_size": 16, "color": "#d0dae6"}},
    {"text": "Throttle {ship.throttle:0} %   thrust {ship.thrust_mn:2} MN   TWR {ship.twr:2}", "style": {"font_size": 16, "color": "#d0dae6"}},
    {"text": "Mass {ship.mass_t:1} t   propellant {ship.prop_t:1} t", "style": {"font_size": 16, "color": "#d0dae6"}},
    {"text": "Δv  stage {ship.dv_stage:0} m/s ({ship.burn_s:0} s)   total {ship.dv_total:0} m/s", "style": {"font_size": 16, "color": "#9effa8"}},
    {"text": "Stage {ship.stage} of {ship.stages}: next  {ship.next}", "style": {"font_size": 16, "color": "#ffffff"}},
    {"text": "T+ {ship.t:0} s   time ×{ship.warp:0}{ship.rails}", "style": {"font_size": 15, "color": "#8aa0b8"}}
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
    {"text": "Space stage   G autopilot to orbit   J Moon window   L fly to the Moon   Z/X throttle   WASDQE steer   T hold   , . time   M map   Tab next rocket   R reset", "style": {"font_size": 15, "color": "#b8c6d6"}}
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

#[allow(clippy::type_complexity)]
pub fn update(
    range: Res<crate::Range>,
    clock: Res<SpaceClock>,
    mut data: ResMut<UiData>,
    ships: Query<(
        &Rocket,
        &VehicleTelemetry,
        &VehicleControls,
        Option<&AscentGuidance>,
        Has<OnRails>,
    )>,
    gravity: Res<engine::world::Gravity>,
    bodies: Query<(&Transform, &engine::world::physics::Velocity)>,
) {
    let Some(ship) = range.ship else {
        return;
    };
    let Ok((rocket, tel, controls, guidance, railed)) = ships.get(ship) else {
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
    let phase = match guidance {
        Some(g) => format!("Autopilot: {:?}", g.phase),
        None if rocket.clamped => "On the pad. Space lights the engines.".into(),
        None => "Manual".into(),
    };
    let t = guidance.map_or(0.0, |g| g.elapsed_s);
    let set = |data: &mut UiData, k: &str, v: serde_json::Value| data.set(&format!("ship.{k}"), v);
    use serde_json::json;
    set(&mut data, "name", json!(rocket.design.name));
    set(&mut data, "phase", json!(phase));
    set(&mut data, "alt_km", json!(tel.altitude_m / 1e3));
    set(&mut data, "v_orbit", json!(v_orbit));
    set(&mut data, "v_surface", json!(tel.speed));
    set(&mut data, "climb", json!(climb));
    set(&mut data, "gamma", json!(gamma));
    set(&mut data, "ap_km", json!(apsis_km(tel.apoapsis_m)));
    set(&mut data, "pe_km", json!(apsis_km(tel.periapsis_m)));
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
    ships: Query<(Option<&MoonMission>, Has<MoonAfterOrbit>)>,
) {
    use serde_json::json;
    let (m, waiting) = range
        .ship
        .and_then(|s| ships.get(s).ok())
        .unwrap_or((None, false));
    let set = |data: &mut UiData, k: &str, v: String| data.set(&format!("trip.{k}"), json!(v));
    let Some(m) = m else {
        set(&mut data, "title", "Moon trip".into());
        set(
            &mut data,
            "phase",
            if waiting {
                "To orbit first, then on to the Moon".into()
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
        MoonPhase::Home => "On the way home",
        MoonPhase::Entry => "Coming down through Earth's air",
        MoonPhase::Arrived => "Down in the sea",
        MoonPhase::Failed => "Trip stopped",
    };
    set(&mut data, "title", "Moon trip".into());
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
