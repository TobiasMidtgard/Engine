//! `weather.*` API functions: what the console, scripts and AI agents call.

use engine_core::math::{DVec2, DVec3};
use engine_core::prelude::*;
use engine_world::{FocusPoints, HeatField, SurfaceLayers, WeatherState, WindField};
use serde_json::{Value, json};

use crate::climate::Climate;
use crate::lightning::{ActiveBolts, StrikeRequests};
use crate::presets::WeatherPreset;
use crate::sim::{self, ForecastStep, Weather, WeatherSim, WeatherTweaks};
use crate::sky::{Sky, SkyLights};
use crate::surface::{self, GroundCache, GroundWeather};

fn preset_arg(v: &Value) -> Result<WeatherPreset, String> {
    let name = v.as_str().unwrap_or_default();
    WeatherPreset::from_name(name).ok_or_else(|| {
        let names: Vec<_> = WeatherPreset::ALL.iter().map(|p| p.name()).collect();
        format!(
            "Unknown weather \"{name}\". Use one of: {}.",
            names.join(", ")
        )
    })
}

fn f32_arg(args: &Value, key: &str) -> Option<f32> {
    args.get(key).and_then(Value::as_f64).map(|v| v as f32)
}

/// A summary of the weather right now.
pub fn describe(world: &World) -> Value {
    let state = world.resource::<WeatherState>();
    let sim = world.resource::<WeatherSim>();
    let weather = world.resource::<Weather>();
    let lights = world.resource::<SkyLights>();
    let focus = sim.focus;
    json!({
        "here": sim.preset_at(focus).name(),
        "target": weather.preset.name(),
        "auto": weather.auto,
        "fronts": sim.fronts.iter().map(|f| json!({
            "preset": f.preset.name(),
            "arrived_here": sim.front_weight(f, focus),
        })).collect::<Vec<_>>(),
        "forecast": weather.forecast.iter().map(|s| json!({
            "preset": s.preset.name(), "after_s": s.after_s, "transition_s": s.transition_s,
        })).collect::<Vec<_>>(),
        "temperature_c": state.temperature_c,
        "humidity": state.humidity,
        "pressure_hpa": state.pressure_hpa,
        "cloud_cover": state.cloud_cover,
        "cloud_base_m": state.cloud_base_m,
        "cloud_top_m": state.cloud_top_m,
        "precipitation_mm_h": state.precipitation_mm_h,
        "precipitation": format!("{:?}", state.precipitation_kind).to_lowercase(),
        "wind_m_s": state.wind.to_array(),
        "wind_speed_m_s": state.wind.length(),
        "gustiness": state.gustiness,
        "fog": state.fog,
        "dust": sim.air.dust,
        "dust_visibility_m": (sim.air.dust_extinction > 0.0)
            .then(|| 3.912 / sim.air.dust_extinction),
        "mist_on_water": world
            .get_resource::<crate::mist::MistField>()
            .map_or(0.0, |m| m.strength),
        "fog_sea": world.get_resource::<crate::sea::FogSea>().map(sea_status),
        "storm": state.storm,
        "hour": state.time_of_day_h,
        "day_of_year": state.day_of_year,
        "sun_elevation_deg": lights.sun_elevation_deg,
        "sky_clock_drives_lights": lights.in_charge,
    })
}

/// What a weather panel shows: every control with its range and value now, and the weather
/// it is producing.
pub fn panel(world: &World) -> Value {
    let weather = world.resource::<Weather>();
    let sky = world.resource::<Sky>();
    let t = &weather.tweaks;
    // name, label, unit, min, max, step, hand-set value, value now
    let state = world.resource::<WeatherState>();
    let sim = world.resource::<WeatherSim>();
    let local = sim.local_regime;
    let slider =
        |name: &str, label: &str, unit: &str, range: [f32; 3], set: Option<f32>, now: f32| {
            json!({
                "name": name, "label": label, "unit": unit,
                "min": range[0], "max": range[1], "step": range[2],
                "set": set, "now": now,
            })
        };
    json!({
        "presets": WeatherPreset::ALL.iter().map(|p| json!({
            "name": p.name(), "label": p.label(),
        })).collect::<Vec<_>>(),
        "preset": weather.preset.name(),
        "here": sim.preset_at(sim.focus).name(),
        "transition_s": weather.transition_s,
        "change_s": weather.change_s,
        "auto": weather.auto,
        "tweaks": [
            slider("cloud_cover", "Cloud cover", "", [0.0, 1.0, 0.05], t.cloud_cover, state.cloud_cover),
            slider("cloud_type", "Cloud shape (sheet, heaps, towers)", "", [0.0, 1.0, 0.05], t.cloud_type, local.cloud_type),
            slider("precipitation_mm_h", "Rain or snow", "mm/h", [0.0, 50.0, 0.5], t.precipitation_mm_h, state.precipitation_mm_h),
            slider("wind_speed_m_s", "Wind", "m/s", [0.0, 40.0, 0.5], t.wind_speed_m_s, state.wind.length()),
            slider("temperature_c", "Temperature", "°C", [-30.0, 45.0, 0.5], t.temperature_c, state.temperature_c),
            slider("fog", "Fog", "", [0.0, 1.0, 0.05], t.fog, state.fog),
            slider("humidity", "Humidity", "", [0.05, 1.0, 0.05], t.humidity, state.humidity),
            slider("dust", "Dust in the air", "", [0.0, 1.0, 0.05], t.dust, sim.air.dust),
        ],
        "wind_from_deg": weather.wind_from_deg,
        "time_scale": weather.time_scale,
        "clock": {
            "hour": sky.hour, "day_of_year": sky.day_of_year,
            "hours_per_second": sky.hours_per_second, "moon_phase": sky.moon_phase,
        },
        "now": describe(world),
    })
}

/// Set (a number), clear (null) or leave (absent) each of [`WeatherTweaks`]' values from
/// `args`; `"reset": true` clears them all first.
fn tune(t: &mut WeatherTweaks, args: &Value) -> Result<(), String> {
    if args.get("reset").and_then(Value::as_bool) == Some(true) {
        *t = WeatherTweaks::default();
    }
    let fields: [(&str, &mut Option<f32>); 8] = [
        ("cloud_cover", &mut t.cloud_cover),
        ("cloud_type", &mut t.cloud_type),
        ("precipitation_mm_h", &mut t.precipitation_mm_h),
        ("wind_speed_m_s", &mut t.wind_speed_m_s),
        ("temperature_c", &mut t.temperature_c),
        ("fog", &mut t.fog),
        ("humidity", &mut t.humidity),
        ("dust", &mut t.dust),
    ];
    for (key, field) in fields {
        match args.get(key) {
            None => {}
            Some(Value::Null) => *field = None,
            Some(v) => {
                let v = v.as_f64().filter(|v| v.is_finite()).ok_or_else(|| {
                    format!("\"{key}\" must be a number, or null to let the weather decide.")
                })?;
                *field = Some(v as f32);
            }
        }
    }
    Ok(())
}

/// The ground cover was set by hand: the ground pass is to show it at once.
fn cover_set(world: &mut World) {
    if let Some(mut set) = world.get_resource_mut::<surface::GroundCoverSet>() {
        set.0 = set.0.wrapping_add(1);
    }
}

/// Fast-forward the weather (fronts, air, ground) by `seconds` of game time.
pub fn advance(world: &mut World, seconds: f32, with_clock: bool) {
    surface::prepare(world, surface::PREPARE_RADIUS_M);
    cover_set(world);
    let step_s = 5.0f32;
    let steps = (seconds / step_s).ceil().max(0.0) as usize;
    let focus = world.resource::<FocusPoints>().primary();
    for _ in 0..steps {
        if with_clock {
            let mut sky = world.resource_mut::<Sky>();
            if sky.hours_per_second != 0.0 {
                let hours = sky.hours_per_second * step_s;
                sky.hour = (sky.hour + hours).rem_euclid(24.0);
            }
        }
        // The sky clock's time when it drives the sun, otherwise the game's.
        let clock_driven = world
            .query_filtered::<(), With<crate::sky::SunLight>>()
            .iter(world)
            .next()
            .is_some();
        let (hour, day) = if clock_driven {
            let sky = *world.resource::<Sky>();
            let mut state = world.resource_mut::<WeatherState>();
            state.time_of_day_h = sky.hour;
            state.day_of_year = sky.day_of_year;
            (sky.hour, sky.day_of_year)
        } else {
            let state = world.resource::<WeatherState>();
            (state.time_of_day_h, state.day_of_year)
        };
        let climate = *world.resource::<Climate>();
        let mut weather = world.resource::<Weather>().clone();
        world.resource_scope(|world, mut sim: Mut<WeatherSim>| {
            sim::step(&mut sim, &mut weather, &climate, focus, hour, day, step_s);
            sim::write_state(&sim, &mut world.resource_mut::<WeatherState>());
        });
        // The gust fronts come up (or die down) with the weather that was run in.
        let state = world.resource::<WeatherState>().clone();
        crate::gusts::drive(&mut world.resource_mut::<WindField>().waves, &state, step_s);
        *world.resource_mut::<Weather>() = weather;
        let params = *world.resource::<GroundWeather>();
        let state = world.resource::<WeatherState>().clone();
        world.resource_scope(|world, mut surface: Mut<SurfaceLayers>| {
            let mut cache = world.resource_mut::<GroundCache>();
            let cache = std::mem::take(&mut *cache);
            let heat = world.get_resource::<HeatField>();
            surface::update_cells(
                &mut surface,
                &cache,
                &params,
                &surface::GroundInputs {
                    weather: &state,
                    heat,
                    dt: step_s,
                },
            );
            *world.resource_mut::<GroundCache>() = cache;
        });
    }
    // The clouds the renderer draws, as the weather now is. Their own system rebuilds the map
    // off the frame as time passes, and not at all while the world's time stands still (an
    // editor's stills of a storm had a clear sky over the rain).
    world.resource_scope(|world, mut map: Mut<crate::cloudmap::CloudMap>| {
        crate::cloudmap::build(&mut map, world.resource::<WeatherSim>());
    });
    // The mist on the water is where that weather would have left it, not easing in from
    // nothing.
    if let Some(mut field) = world.get_resource_mut::<crate::mist::MistField>() {
        field.settle_now = true;
        if world.run_system_cached(crate::mist::mist_system).is_ok() {
            world.flush();
        }
    }
    settle_sea(world);
}

/// The sea of fog as it lies: how full, where its top is and how far one sees in it.
fn sea_status(sea: &crate::sea::FogSea) -> Value {
    json!({
        "asked": sea.asked,
        "fill": sea.fill,
        "top_m": sea.top_m,
        "depth_m": sea.depth_m,
        "visibility_m": (sea.extinction > 1e-5).then(|| 3.912 / sea.extinction),
        "sun_through": sea.sun_through(),
        "rain_share": sea.rain_share,
    })
}

/// Take the sea of fog straight to where the weather now has it.
fn settle_sea(world: &mut World) {
    if let Some(mut sea) = world.get_resource_mut::<crate::sea::FogSea>() {
        sea.settle_now = true;
        let _ = world.run_system_cached(crate::sea::sea_system);
    }
}

pub(crate) fn register(app: &mut App) {
    app.register_api(
        "weather.set",
        "Change the weather. A front carries it in from upwind over transition_s game seconds \
         (0 = at once). change_s: how many of those seconds the change itself takes where the \
         player stands once the front is there (null = a third of transition_s; equal to \
         transition_s = it eases in from the first moment); it stays set for later changes. \
         Presets: clear, partly_cloudy, overcast, showers, rain, storm, snow, blizzard, fog. \
         Answers with arrives_in_s (fully here) and changes_from_s (when it starts to show here).",
        r#"{"preset": "storm", "transition_s": 300, "change_s": null, "auto": false, "wind_from_deg": 250}"#,
        |world, args| {
            let preset = preset_arg(args.get("preset").unwrap_or(&Value::Null))?;
            // Before the first weather step (an editor's still, a script at load) the sim
            // would take the new preset as the weather the world begins with: begin with
            // the weather there is, so the new one comes in as a front.
            let before = world.resource::<Weather>().clone();
            world.resource_mut::<WeatherSim>().begin(&before);
            let mut weather = world.resource_mut::<Weather>();
            if let Some(t) = f32_arg(&args, "transition_s") {
                weather.transition_s = t.max(0.0);
            }
            match args.get("change_s") {
                None => {}
                Some(Value::Null) => weather.change_s = None,
                Some(v) => {
                    let v = v.as_f64().filter(|v| v.is_finite() && *v >= 0.0).ok_or(
                        "\"change_s\" must be a number of seconds, or null for a third of transition_s.",
                    )?;
                    weather.change_s = Some(v as f32);
                }
            }
            if let Some(a) = args.get("auto").and_then(Value::as_bool) {
                weather.auto = a;
            }
            if let Some(d) = f32_arg(&args, "wind_from_deg") {
                weather.wind_from_deg = d;
            }
            weather.preset = preset;
            weather.forecast.clear();
            let arrives = weather.transition_s;
            let change = weather
                .change_s
                .map_or(arrives / 3.0, |c| c.clamp(0.0, arrives));
            Ok(json!({
                "target": preset.name(),
                "arrives_in_s": arrives,
                "changes_from_s": arrives - change,
                "change_s": change,
            }))
        },
    )
    .register_api(
        "weather.panel",
        "Everything a weather panel shows: the presets, each hand-settable value with its \
         range, what it is set to (null = the weather decides) and what it is now, the wind \
         direction, time scale and clock, and the weather now. Change it with weather.tune, \
         weather.set and weather.time.",
        "{}",
        |world, _| Ok(panel(world)),
    )
    .register_api(
        "weather.tune",
        "Set weather values by hand over the presets: cloud_cover (0-1), cloud_type (0 sheet, \
         0.5 heaps, 1 towers), precipitation_mm_h, wind_speed_m_s, temperature_c, fog (0-1), \
         humidity (0-1, at the day's mean temperature), dust (0 clear air, 1 a sandstorm); null hands one back to the weather, reset clears all. Also wind_from_deg, time_scale \
         (weather runs this many times faster) and auto (pick new weather by itself).",
        r#"{"cloud_cover": 0.8, "precipitation_mm_h": 4, "temperature_c": -3, "wind_speed_m_s": null, "wind_from_deg": 200, "time_scale": 1, "reset": false}"#,
        |world, args| {
            let mut weather = world.resource_mut::<Weather>();
            let before = weather.tweaks.temperature_c;
            tune(&mut weather.tweaks, &args)?;
            if let Some(d) = f32_arg(&args, "wind_from_deg") {
                weather.wind_from_deg = d.rem_euclid(360.0);
            }
            if let Some(s) = f32_arg(&args, "time_scale") {
                weather.time_scale = s.clamp(0.0, 1000.0);
            }
            if let Some(a) = args.get("auto").and_then(Value::as_bool) {
                weather.auto = a;
            }
            // A temperature set by hand holds at once; the air doesn't take 25 minutes.
            if weather.tweaks.temperature_c != before {
                world.resource_mut::<WeatherSim>().snap_air();
            }
            Ok(panel(world))
        },
    )
    .register_api(
        "weather.get",
        "The weather now: what is overhead, what is coming, temperature, humidity, wind, \
         clouds, rain, the hour and the sun.",
        "{}",
        |world, _| Ok(describe(world)),
    )
    .register_api(
        "weather.presets",
        "List the weather presets and what each sets (cloud cover, rain mm/h, wind m/s…).",
        "{}",
        |_, _| {
            Ok(json!(
                WeatherPreset::ALL
                    .iter()
                    .map(|p| json!({ "name": p.name(), "regime": p.regime() }))
                    .collect::<Vec<_>>()
            ))
        },
    )
    .register_api(
        "weather.forecast",
        "Queue weather changes: each step starts after_s game seconds after the previous one \
         and takes transition_s to arrive. \"replace\": false appends to the queue.",
        r#"{"steps": [{"preset": "storm", "after_s": 0, "transition_s": 240}, {"preset": "clear", "after_s": 900, "transition_s": 600}], "replace": true}"#,
        |world, args| {
            let steps = args
                .get("steps")
                .and_then(Value::as_array)
                .ok_or("Pass \"steps\": a list of {preset, after_s, transition_s}.")?;
            let mut parsed = Vec::new();
            for s in steps {
                parsed.push(ForecastStep {
                    preset: preset_arg(s.get("preset").unwrap_or(&Value::Null))?,
                    after_s: f32_arg(s, "after_s").unwrap_or(0.0).max(0.0),
                    transition_s: f32_arg(s, "transition_s").unwrap_or(600.0).max(0.0),
                });
            }
            let replace = args.get("replace").and_then(Value::as_bool).unwrap_or(true);
            let time_s = world.resource::<WeatherSim>().time_s;
            let first_after = parsed.first().map(|s| s.after_s).unwrap_or(0.0);
            {
                let mut weather = world.resource_mut::<Weather>();
                if replace {
                    weather.forecast = parsed;
                } else {
                    weather.forecast.extend(parsed);
                }
            }
            if replace {
                world.resource_mut::<WeatherSim>().next_change_s = time_s + first_after as f64;
            }
            let queued = world.resource::<Weather>().forecast.len();
            Ok(json!({ "queued": queued }))
        },
    )
    .register_api(
        "weather.time",
        "Set the clock: hour (0–24, 12 = noon), day_of_year (80 ≈ spring equinox), \
         hours_per_second (0 stops time), moon_phase (0 new, 0.5 full).",
        r#"{"hour": 18.0, "day_of_year": 80, "hours_per_second": 0.0, "moon_phase": 0.5}"#,
        |world, args| {
            // A game that keeps a GameClock owns the time: set that, and the sky follows it.
            if let Some(mut clock) = world.get_resource_mut::<engine_world::GameClock>() {
                if let Some(h) = f32_arg(&args, "hour") {
                    clock.set_hour(h as f64);
                }
                if let Some(s) = f32_arg(&args, "hours_per_second") {
                    clock.timescale = (s as f64 * 3600.0).max(0.0);
                }
            }
            let mut sky = world.resource_mut::<Sky>();
            if let Some(h) = f32_arg(&args, "hour") {
                sky.hour = h.rem_euclid(24.0);
            }
            if let Some(d) = f32_arg(&args, "day_of_year") {
                sky.day_of_year = d.rem_euclid(366.0);
            }
            if let Some(s) = f32_arg(&args, "hours_per_second") {
                sky.hours_per_second = s;
            }
            if let Some(p) = f32_arg(&args, "moon_phase") {
                sky.moon_phase = p.rem_euclid(1.0);
            }
            let sky = *sky;
            let driven = world.resource::<SkyLights>().in_charge;
            Ok(json!({
                "hour": sky.hour, "day_of_year": sky.day_of_year,
                "hours_per_second": sky.hours_per_second, "moon_phase": sky.moon_phase,
                "drives_lights": driven,
            }))
        },
    )
    .register_api(
        "weather.advance",
        "Fast-forward the weather by game seconds: fronts move, air warms or cools, ground \
         gets wet or dries. with_clock also moves the sun if the clock is running.",
        r#"{"seconds": 600, "with_clock": false}"#,
        |world, args| {
            let seconds = f32_arg(&args, "seconds")
                .ok_or("Pass \"seconds\": how much game time to simulate.")?;
            if !(0.0..=7.0 * 86400.0).contains(&seconds) {
                return Err("\"seconds\" must be between 0 and a week (604800).".into());
            }
            let with_clock = args
                .get("with_clock")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            advance(world, seconds, with_clock);
            Ok(describe(world))
        },
    )
    .register_api(
        "weather.ground",
        "Set the ground cover everywhere around the player at once: wetness (0..1), \
         puddle_m (water depth in the dips), snow_m (snow depth). Covered ground stays as it \
         is. Omitted values are kept; {\"dry\": true} clears everything.",
        r#"{"wetness": 1.0, "puddle_m": 0.01, "snow_m": 0.0}"#,
        |world, args| {
            let dry = args.get("dry").and_then(Value::as_bool).unwrap_or(false);
            let wetness = f32_arg(&args, "wetness").map(|v| v.clamp(0.0, 1.0));
            let puddle = f32_arg(&args, "puddle_m").map(|v| v.clamp(0.0, 1.0));
            let snow = f32_arg(&args, "snow_m").map(|v| v.clamp(0.0, 20.0));
            if !dry && wetness.is_none() && puddle.is_none() && snow.is_none() {
                return Err("Pass \"dry\": true, or any of wetness, puddle_m, snow_m.".into());
            }
            let max_puddle_m = world.resource::<GroundWeather>().max_puddle_m;
            // Look at the ground around the player first, so water lands in the dips the
            // ground has (soft ground and paved patches differ) and covered ground stays dry.
            surface::prepare(world, surface::PREPARE_RADIUS_M);
            let cells: Vec<(f32, f32)> = {
                let cache = world.resource::<GroundCache>();
                (0..cache.cells.len())
                    .map(|i| {
                        let c = cache.cells.data[i];
                        (if c.known { c.dip } else { 0.0 }, cache.exposure(i))
                    })
                    .collect()
            };
            let mut surface = world.resource_mut::<SurfaceLayers>();
            let grid = &mut surface.grid;
            for (c, &(dip, exposure)) in grid.data.iter_mut().zip(&cells) {
                if dry {
                    c.wetness = 0.0;
                    c.puddle_m = 0.0;
                    c.snow_m = 0.0;
                }
                if exposure < 0.5 {
                    continue;
                }
                if let Some(w) = wetness {
                    c.wetness = w;
                }
                if let Some(p) = puddle {
                    // Water stands in the dips only.
                    c.puddle_m = (p * dip).min(max_puddle_m);
                }
                if let Some(s) = snow {
                    c.snow_m = s;
                }
            }
            let cells = grid.data.len();
            cover_set(world);
            Ok(json!({ "cells": cells }))
        },
    )
    .register_api(
        "weather.sea",
        "The sea of fog: fog that fills the low country round the player to a level on still, \
         damp nights and through the dawn, with the hills standing out of it; steady rain \
         without a gale pools a thinner, lower mist in a pit or a gorge, and wherever level_m \
         is given. enabled switches \
         it; strength multiplies how full the weather makes it; fill (0..1, null: the weather \
         decides) sets how full it is by hand; level_m is the world height of the full sea's \
         top and depth_m its depth (null: found from the ground round the player); \
         visibility_m is how far one sees in its thickest part; max_depth_m bounds a sea the \
         weather found itself. Returns the settings and the sea as it lies (asked, fill, \
         top_m, depth_m, visibility_m, sun_through: the share of the sun's direct light \
         that reaches the player through it, rain_share: how much of it is the rain's mist).",
        r#"{"enabled": true, "strength": 1.0, "fill": 0.8, "level_m": 60, "depth_m": 45, "visibility_m": 120}"#,
        |world, args| {
            let mut settings = *world.resource::<crate::sea::SeaSettings>();
            let number = |key: &str| args.get(key).and_then(Value::as_f64).map(|v| v as f32);
            let cleared = |key: &str| args.get(key).is_some_and(Value::is_null);
            if let Some(v) = args.get("enabled").and_then(Value::as_bool) {
                settings.enabled = v;
            }
            if let Some(v) = number("strength") {
                settings.strength = v.clamp(0.0, 4.0);
            }
            if let Some(v) = number("fill") {
                settings.fill = Some(v.clamp(0.0, 1.0));
            } else if cleared("fill") {
                settings.fill = None;
            }
            if let Some(v) = number("level_m") {
                settings.level_m = Some(v);
            } else if cleared("level_m") {
                settings.level_m = None;
            }
            if let Some(v) = number("depth_m") {
                settings.depth_m = Some(v.clamp(2.0, 2000.0));
            } else if cleared("depth_m") {
                settings.depth_m = None;
            }
            if let Some(v) = number("visibility_m") {
                settings.visibility_m = v.clamp(5.0, 5000.0);
            }
            if let Some(v) = number("max_depth_m") {
                settings.max_depth_m = v.clamp(2.0, 2000.0);
            }
            *world.resource_mut::<crate::sea::SeaSettings>() = settings;
            // Seen at once, also while the world's time stands still.
            settle_sea(world);
            let sea = *world.resource::<crate::sea::FogSea>();
            Ok(json!({
                "enabled": settings.enabled,
                "strength": settings.strength,
                "fill_set": settings.fill,
                "level_m": settings.level_m,
                "depth_set_m": settings.depth_m,
                "max_depth_m": settings.max_depth_m,
                "sea": sea_status(&sea),
            }))
        },
    )
    .register_api(
        "weather.cells",
        "Thunderstorm cells: single storms with a tower, an anvil drawn out downwind and \
         their own rain and lightning, standing far apart in the sky (the \"thunderheads\" \
         preset raises them by itself). raise adds one: bearing_deg (compass, 0 north, 90 \
         east) and distance_km from the player, age_min how long it has been growing (0 a \
         first tower, 25 in its prime under a long anvil, 50 dying), and optionally \
         life_min and strength (0..1). clear removes them all. Returns the cells: bearing \
         and distance from the player, age, life, and what each is doing.",
        r#"{"raise": {"bearing_deg": 250, "distance_km": 25, "age_min": 25}}"#,
        |world, args| {
            let focus = world.resource::<FocusPoints>().primary();
            let from = DVec2::new(focus.x, focus.z);
            let mut changed = false;
            if args.get("clear").and_then(Value::as_bool).unwrap_or(false) {
                world.resource_mut::<WeatherSim>().cells.clear();
                changed = true;
            }
            if let Some(raise) = args.get("raise") {
                let bearing = f32_arg(raise, "bearing_deg").unwrap_or(0.0);
                let far = f32_arg(raise, "distance_km").unwrap_or(25.0).clamp(0.0, 60.0);
                let age = f32_arg(raise, "age_min").unwrap_or(25.0).clamp(0.0, 180.0);
                // Before the first step the weather has not begun: begin it, so the cell
                // is laid out on the pattern the clouds will have.
                {
                    let weather = world.resource::<Weather>().clone();
                    world.resource_mut::<WeatherSim>().begin(&weather);
                }
                let mut sim = world.resource_mut::<WeatherSim>();
                sim.raise_cell(from, bearing, far * 1000.0, age * 60.0);
                let cell = sim.cells.last_mut().expect("just raised");
                if let Some(life) = f32_arg(raise, "life_min") {
                    cell.life_s = life.clamp(10.0, 240.0) * 60.0;
                }
                if let Some(strength) = f32_arg(raise, "strength") {
                    cell.strength = strength.clamp(0.0, 1.0);
                }
                changed = true;
            }
            if changed {
                // Seen at once, also while the world's time stands still.
                world.resource_scope(|world, mut map: Mut<crate::cloudmap::CloudMap>| {
                    crate::cloudmap::build(&mut map, world.resource::<WeatherSim>());
                });
            }
            let sim = world.resource::<WeatherSim>();
            let cells: Vec<Value> = sim
                .cells
                .iter()
                .map(|c| {
                    let to = sim.cell_place(c) - from;
                    let stage = c.stage(sim.time_s);
                    let doing = if stage.standing <= 0.1 {
                        "an anvil drifting off"
                    } else if stage.fed_s <= 0.0 {
                        "towering up"
                    } else if stage.virga > 0.5 {
                        "raining itself out"
                    } else {
                        "in its prime"
                    };
                    json!({
                        "bearing_deg": (-to.x).atan2(to.y).to_degrees().rem_euclid(360.0),
                        "distance_km": to.length() / 1000.0,
                        "age_min": c.age_s(sim.time_s) / 60.0,
                        "life_min": c.life_s / 60.0,
                        "strength": c.strength,
                        "doing": doing,
                    })
                })
                .collect();
            Ok(json!({ "cells": cells }))
        },
    )
    .register_api(
        "weather.glow",
        "The town's glow: the light the lamps round the player send up into the night, which \
         the clouds, rain and fog over a lit town shine with. enabled switches it; strength \
         multiplies it; up_share is the part of a lamp's light that ends up going skyward \
         (0.45: what it sends up past the roofs, and what the paving and walls send on); \
         town_scale is how many times as wide the town this one stands for is (a town built \
         small then lights the cloud over it as the full town would, never with more than \
         its streets send up). Returns the settings, the lamps counted, all their light \
         going up (up_lm) and what of it reaches the cloud base over the player \
         (cloud_base_lux, red green blue).",
        r#"{"enabled": true, "strength": 1.0, "up_share": 0.45, "town_scale": 1.0}"#,
        |world, args| {
            let mut settings = *world.resource::<crate::glow::GlowSettings>();
            let number = |key: &str| args.get(key).and_then(Value::as_f64).map(|v| v as f32);
            if let Some(v) = args.get("enabled").and_then(Value::as_bool) {
                settings.enabled = v;
            }
            if let Some(v) = number("strength") {
                settings.strength = v.clamp(0.0, 100.0);
            }
            if let Some(v) = number("up_share") {
                settings.up_share = v.clamp(0.0, 1.0);
            }
            if let Some(v) = number("town_scale") {
                settings.town_scale = v.clamp(1.0, 100.0);
            }
            if settings != *world.resource::<crate::glow::GlowSettings>() {
                *world.resource_mut::<crate::glow::GlowSettings>() = settings;
            }
            // Seen at once, also while the world's time stands still.
            let _ = world.run_system_cached(crate::glow::glow_system);
            let at = world.resource::<engine_world::FocusPoints>().primary();
            let base = world.resource::<WeatherState>().cloud_base_m.max(150.0);
            let glow = world.resource::<crate::glow::TownGlow>();
            Ok(json!({
                "enabled": settings.enabled,
                "strength": settings.strength,
                "up_share": settings.up_share,
                "town_scale": settings.town_scale,
                "lamps": glow.lamps,
                "up_lm": glow.total_lm,
                "cloud_base_lux": glow.light_at(at.x, at.z, (base as f64 - glow.lamps_y) as f32),
            }))
        },
    )
    .register_api(
        "weather.mist",
        "Mist banks on open water (canals, ponds, shores) and in the hollows of the land: they \
         rise in still, damp air at night and dawn and after rain. enabled switches them, \
         on_land the ones in hollows; strength multiplies their thickness \
         (1 = as the weather has it); density is a full bank's extinction (1/m) and depth_m its \
         depth; wisp_m is the size of its wisps and holes and albedo [r, g, b] what it scatters; \
         max_banks and reach_m bound them. Returns the settings, how much mist the weather \
         asks for now (0..1), how many banks lie near the focus and where the ones in hollows \
         are (hollows: [x, y, z, strength] each).",
        r#"{"enabled": true, "strength": 1.0, "density": 0.09, "depth_m": 1.3, "wisp_m": 9, "albedo": [0.95, 0.92, 0.87], "max_banks": 28, "reach_m": 170, "on_land": true}"#,
        |world, args| {
            let mut settings = *world.resource::<crate::mist::MistSettings>();
            if let Some(v) = args.get("enabled").and_then(Value::as_bool) {
                settings.enabled = v;
            }
            if let Some(v) = args.get("on_land").and_then(Value::as_bool) {
                settings.on_land = v;
            }
            if let Some(v) = args.get("strength").and_then(Value::as_f64) {
                settings.strength = (v as f32).clamp(0.0, 4.0);
            }
            if let Some(v) = args.get("max_banks").and_then(Value::as_u64) {
                settings.max_banks = (v as usize).min(64);
            }
            if let Some(v) = args.get("reach_m").and_then(Value::as_f64) {
                settings.reach_m = (v as f32).clamp(20.0, 400.0);
            }
            if let Some(v) = args.get("density").and_then(Value::as_f64) {
                settings.density = (v as f32).clamp(0.0, 0.5);
            }
            if let Some(v) = args.get("depth_m").and_then(Value::as_f64) {
                settings.depth_m = (v as f32).clamp(0.2, 12.0);
            }
            if let Some(v) = args.get("wisp_m").and_then(Value::as_f64) {
                settings.wisp_m = (v as f32).clamp(0.5, 60.0);
            }
            if let Some(v) = args.get("albedo").and_then(Value::as_array)
                && v.len() == 3
            {
                for (to, from) in settings.albedo.iter_mut().zip(v) {
                    *to = (from.as_f64().unwrap_or(0.9) as f32).clamp(0.0, 1.0);
                }
            }
            *world.resource_mut::<crate::mist::MistSettings>() = settings;
            // Seen at once, also while the world's time stands still, and fitted to the water
            // as it now is.
            let mut field = world.resource_mut::<crate::mist::MistField>();
            field.look_again();
            field.settle_now = true;
            world
                .run_system_cached(crate::mist::mist_system)
                .map_err(|e| format!("The mist could not be laid: {e}"))?;
            world.flush();
            let laid: Vec<crate::mist::MistBank> = world
                .query::<&crate::mist::MistBank>()
                .iter(world)
                .filter(|bank| bank.strength > 0.0)
                .copied()
                .collect();
            let hollows: Vec<[f64; 4]> = laid
                .iter()
                .filter(|bank| bank.site.land)
                .map(|bank| {
                    let at = bank.site.at;
                    [at.x.round(), at.y.round(), at.z.round(), bank.strength as f64]
                })
                .collect();
            Ok(json!({
                "banks": laid.len(),
                "hollows": hollows,
                "on_land": settings.on_land,
                "enabled": settings.enabled,
                "strength": settings.strength,
                "max_banks": settings.max_banks,
                "reach_m": settings.reach_m,
                "density": settings.density,
                "depth_m": settings.depth_m,
                "wisp_m": settings.wisp_m,
                "albedo": settings.albedo,
                "asked": world.resource::<crate::mist::MistField>().strength,
            }))
        },
    )
    .register_api(
        "weather.lightning",
        "Strike lightning at a world position (x, y, z); y is ignored, it hits the ground or \
         the tallest thing there. in_cloud: a flash inside the cloud over that point instead \
         (no bolt to the ground; the cell lights up from within). force: false keeps the bolt, \
         its light, thunder and scorch mark but throws nothing and starts no fire (an aimed \
         spell's bolt). now: strike at once, also while the world's time stands still (the \
         flash then stays at its brightest: a still picture of it). Answers with where the \
         bolt ends (at: the point it comes down on, or the point inside the cloud), to_ground, \
         and struck (true once made, false while queued for the next weather step, which \
         strikes that same point unless something taller has moved under it).",
        r#"{"at": [120, 0, 140], "in_cloud": false, "force": true, "now": false}"#,
        |world, args| {
            let at = args
                .get("at")
                .and_then(Value::as_array)
                .filter(|a| a.len() == 3)
                .ok_or("Pass \"at\": [x, y, z] in world meters.")?;
            let v: Vec<f64> = at.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect();
            if v.iter().any(|x| !x.is_finite()) {
                return Err("\"at\" must be three finite numbers.".into());
            }
            let at = DVec3::new(v[0], v[1], v[2]);
            let flag = |key: &str, default: bool| {
                args.get(key).and_then(Value::as_bool).unwrap_or(default)
            };
            let in_cloud = flag("in_cloud", false);
            let mut requests = world.resource_mut::<StrikeRequests>();
            if in_cloud {
                requests.1.push(at);
            } else if flag("force", true) {
                requests.0.push(at);
            } else {
                requests.2.push(at);
            }
            let ends = |p: DVec3| json!([p.x, p.y, p.z]);
            if flag("now", false) {
                world
                    .run_system_cached(crate::lightning::lightning_system)
                    .map_err(|e| format!("The strike could not be made: {e}"))?;
                world.flush();
                // The strike asked for: the new bolt whose channel leaves the cloud over `at`.
                let bolts = &world.resource::<ActiveBolts>().bolts;
                let bolt = bolts
                    .iter()
                    .rev()
                    .find(|b| {
                        b.age_s == 0.0
                            && b.ground != in_cloud
                            && b.channel[0].x == at.x
                            && b.channel[0].z == at.z
                    })
                    .ok_or("The strike could not be made.")?;
                return Ok(json!({
                    "struck": true, "to_ground": bolt.ground, "at": ends(bolt.channel[1]),
                }));
            }
            // Not made yet: where the next weather step will bring it down.
            let base = crate::lightning::strike_base_m(world.resource::<WeatherState>());
            let ground = world.resource::<engine_world::Ground>();
            let end = if in_cloud {
                let ground_y = ground.height(at).unwrap_or(0.0);
                DVec3::new(at.x, ground_y + base, at.z)
            } else {
                let physics = world.get_resource::<engine_world::physics::PhysicsQueries>();
                crate::lightning::landing(at, base, ground, physics)
            };
            Ok(json!({
                "queued": true, "struck": false, "to_ground": !in_cloud, "at": ends(end),
            }))
        },
    );
}
