#![doc = include_str!("../README.md")]

pub mod api;
pub mod cells;
pub mod climate;
pub mod cloudmap;
pub mod demo;
pub mod glow;
pub mod gusts;
pub mod lightning;
pub mod mist;
pub mod presets;
pub mod render;
pub mod sea;
mod shift;
pub mod sight;
pub mod sim;
pub mod sky;
pub mod surface;

use engine_core::prelude::*;
use engine_render::AmbientLight;
use engine_world::{
    FocusPoints, Ground, HeatField, IgniteRequest, NoiseEvent, SurfaceLayers, SurfaceMaterials,
    WeatherState, WindField, WorldImpulse,
};

pub use climate::Climate;
pub use cloudmap::CloudMap;
pub use lightning::{ActiveBolts, Lightning};
pub use presets::{Regime, WeatherPreset};
pub use render::{CloudSettings, GroundEffectSettings, PrecipitationSettings};
pub use sim::{ForecastStep, Weather, WeatherSim, WeatherTweaks};
pub use sky::{MoonLight, Sky, SkyLights, SunLight, spawn_sky_lights};
pub use surface::{GroundPatch, GroundWeather, WeatherShelter};

/// Dynamic weather, wind, temperature, volumetric clouds, rain and snow that change the
/// ground, lightning, and the day–night sky. Add it after `DefaultPlugins`:
///
/// ```ignore
/// app.add_plugins((DefaultPlugins, engine_weather::WeatherPlugin));
/// // Later, from game code, the console or an AI agent:
/// world.resource_mut::<engine_weather::Weather>().preset = WeatherPreset::Storm;
/// // or: call_api(world, "weather.set", json!({"preset": "storm", "transition_s": 300}))
/// ```
pub struct WeatherPlugin;

impl Plugin for WeatherPlugin {
    fn build(&self, app: &mut App) {
        // Shared world resources (normally from WorldPlugin; harmless if already there).
        app.init_resource::<WeatherState>()
            .init_resource::<WindField>()
            .init_resource::<SurfaceLayers>()
            .init_resource::<HeatField>()
            .init_resource::<Ground>()
            .init_resource::<SurfaceMaterials>()
            .init_resource::<FocusPoints>()
            .init_resource::<AmbientLight>()
            .add_message::<IgniteRequest>()
            .add_message::<NoiseEvent>()
            .add_message::<WorldImpulse>();

        let weather = app
            .world
            .get_resource::<Weather>()
            .cloned()
            .unwrap_or_default();
        app.insert_resource(sim::WeatherSim::new(&weather))
            .insert_resource(weather)
            .init_resource::<Climate>()
            .init_resource::<Sky>()
            .init_resource::<SkyLights>()
            .init_resource::<GroundWeather>()
            .init_resource::<surface::GroundCoverSet>()
            .init_resource::<surface::GroundCache>()
            .init_resource::<Lightning>()
            .init_resource::<ActiveBolts>()
            .init_resource::<lightning::StrikeRequests>()
            .init_resource::<CloudMap>()
            .init_resource::<mist::MistSettings>()
            .init_resource::<mist::MistField>()
            .init_resource::<sea::SeaSettings>()
            .init_resource::<sea::FogSea>()
            .init_resource::<glow::GlowSettings>()
            .init_resource::<glow::TownGlow>()
            .init_resource::<engine_world::CloudCoverMap>()
            .register_resource::<Weather>(
                "What the weather should do: preset (clear, partly_cloudy, overcast, showers, rain, storm, \
                 snow, blizzard, fog), transition_s (game seconds for a front to arrive), auto \
                 (pick new weather by itself), forecast queue, time_scale, wind_from_deg (0 = \
                 from north/+Z, 90 = from east/−X), squall_lines (a storm front leads with a \
                 wall of towers, the hardest rain right behind its face). WeatherState is the \
                 simulated result.",
            )
            .register_resource::<Climate>(
                "Where the world is: latitude_deg, axial_tilt_deg, mean_temperature_c, \
                 seasonal_swing_c, daily_swing_c (°C), year_days.",
            )
            .register_resource::<Sky>(
                "Sky clock: hour (0–24), day_of_year, hours_per_second (0 = stopped), sun_lux, \
                 moon_lux, moon_phase (0 new, 0.5 full), night_fill (cd/m²).",
            )
            .register_resource::<GroundWeather>(
                "How rain and snow change the ground: wetting_mm, max_puddle_m, puddle_share, \
                 evaporation_mm_h, infiltration_mm_h, snow_ratio, melt_mm_per_c_day, \
                 shelter_rays, rate_hz, time_scale.",
            )
            .register_resource::<Lightning>(
                "Lightning: flashes_per_min at full storm, ground_share, radius_m, ignites \
                 (start fires), flash_lumens; far_radius_m and far_flashes_per_min for the \
                 storm cells that flash on the horizon (far_radius_m 0: near flashes only).",
            )
            .register_component::<SunLight>(
                "This DirectionalLight is the sun: the sky clock aims and dims it.",
            )
            .register_component::<MoonLight>(
                "This DirectionalLight is the moon: the sky clock aims it and sets its phase.",
            )
            .register_component::<WeatherShelter>(
                "Keeps rain and snow off the ground below it (half_extents X/Z in meters) for \
                 covers without physics colliders.",
            )
            .register_component::<GroundPatch>(
                "Ground the terrain doesn't describe (a paved yard, a sand pit): half_extents \
                 X/Z in meters, absorbency (0 asphalt .. 1 sand), puddles (share that pools).",
            )
            .add_systems(
                Update,
                (
                    sky::ensure_lights,
                    demo::instruments_system,
                    mist::mist_system,
                    (sea::sea_system, sight::sight_system).chain(),
                    glow::glow_system,
                ),
            )
            .add_systems(
                PostUpdate,
                (
                    shift::shift_system.in_set(engine_world::WorldShiftSet::Apply),
                    cloudmap::publish_cover_system.after(engine_world::WorldShiftSet::Apply),
                ),
            )
            .add_systems(
                FixedUpdate,
                (
                    sky::sky_system,
                    sim::weather_system,
                    gusts::gust_system,
                    cloudmap::cloud_map_system,
                    surface::ground_system,
                    lightning::lightning_system,
                )
                    .chain()
                    .in_set(SimSet::Environment),
            );
        api::register(app);
        render::register(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::registry::call_api;
    use engine_render::DirectionalLight;
    use serde_json::{Value, json};

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((engine_world::WorldPlugin, WeatherPlugin));
        app
    }

    #[test]
    fn plugin_registers_and_runs() {
        let mut app = app();
        app.update_n(3);
        let registry = app.world.resource::<TypeRegistry>();
        for name in ["Weather", "Climate", "Sky", "GroundWeather", "Lightning"] {
            assert!(registry.resource(name).is_some(), "{name} not registered");
        }
        // A world without lights gets a sun and a moon.
        let mut q = app.world.query::<&SunLight>();
        assert_eq!(q.iter(&app.world).count(), 1);
    }

    #[test]
    fn the_sky_follows_a_games_clock_and_its_waits() {
        let mut app = app();
        app.world
            .resource_mut::<Time>()
            .set_source(engine_core::time::TimeSource::Manual {
                step_secs: 1.0 / 30.0,
            });
        app.world.insert_resource(engine_world::GameClock {
            timescale: 0.0,
            ..engine_world::GameClock::at(10, 18.5)
        });
        app.update_n(6);
        let sky = *app.world.resource::<Sky>();
        assert!((sky.hour - 18.5).abs() < 1e-3, "{sky:?}");
        assert!((sky.day_of_year - 90.77).abs() < 0.01, "{sky:?}");
        let phase = sky.moon_phase;
        app.world
            .write_message(engine_world::WaitRequest { hours: 11.5 });
        app.update_n(4);
        let sky = *app.world.resource::<Sky>();
        let state = app.world.resource::<WeatherState>();
        assert!((sky.hour - 6.0).abs() < 1e-3, "{sky:?}");
        assert!((state.time_of_day_h - 6.0).abs() < 1e-3);
        let moved = (sky.moon_phase - phase).rem_euclid(1.0);
        assert!((moved - 11.5 / (sky::LUNAR_MONTH_DAYS * 24.0)).abs() < 1e-4);
        // The weather's clock API sets the game's clock.
        call_api(&mut app.world, "weather.time", json!({"hour": 21.0})).unwrap();
        app.update_n(4);
        let clock = *app.world.resource::<engine_world::GameClock>();
        assert_eq!(clock.day(), 11);
        assert!((clock.hour() - 21.0).abs() < 1e-6);
        assert!((app.world.resource::<Sky>().hour - 21.0).abs() < 1e-3);
    }

    #[test]
    fn a_storm_dims_the_sun_but_by_day_it_outshines_the_moon() {
        // The renderer lights the sky, haze and fog with its brightest directional light; a
        // storm at nine in the morning must not hand that to the third-quarter moon.
        let mut app = app();
        app.update_n(2);
        let w = &mut app.world;
        call_api(w, "weather.time", json!({"hour": 9.0, "moon_phase": 0.75})).unwrap();
        call_api(
            w,
            "weather.set",
            json!({"preset": "storm", "transition_s": 0}),
        )
        .unwrap();
        call_api(w, "weather.advance", json!({"seconds": 900})).unwrap();
        app.update_n(2);
        let lux = |app: &mut App, sun: bool| {
            let mut q = app.world.query::<(&DirectionalLight, Has<SunLight>)>();
            q.iter(&app.world)
                .find(|(_, is_sun)| *is_sun == sun)
                .map(|(l, _)| l.illuminance)
                .unwrap()
        };
        let (sun, moon) = (lux(&mut app, true), lux(&mut app, false));
        let lights = *app.world.resource::<SkyLights>();
        assert!(lights.moon_lux > 0.0, "the moon is up: {lights:?}");
        assert!(
            sun < lights.sun_lux * 0.02,
            "a storm deck lets almost no direct sun through: {sun} lux, {lights:?}"
        );
        assert!(sun > moon, "sun {sun} lux, moon {moon} lux");
    }

    #[test]
    fn a_sandstorm_takes_the_sun_and_leaves_it_orange() {
        let mut app = app();
        app.update_n(2);
        let sun = |app: &mut App| {
            // One fixed step, whatever the wall clock says.
            app.world.run_schedule(FixedUpdate);
            let mut q = app.world.query::<(&DirectionalLight, Has<SunLight>)>();
            let (l, _) = q.iter(&app.world).find(|(_, is_sun)| *is_sun).unwrap();
            (l.illuminance, l.color)
        };
        call_api(&mut app.world, "weather.time", json!({"hour": 13.0})).unwrap();
        call_api(&mut app.world, "weather.advance", json!({"seconds": 5})).unwrap();
        let (clear_lux, clear_color) = sun(&mut app);
        assert!(clear_lux > 50_000.0, "{clear_lux}");
        call_api(
            &mut app.world,
            "weather.set",
            json!({"preset": "sandstorm", "transition_s": 0}),
        )
        .unwrap();
        let out = call_api(&mut app.world, "weather.advance", json!({"seconds": 5})).unwrap();
        assert_eq!(out["here"], "sandstorm", "{out}");
        assert_eq!(out["dust"], 1.0, "{out}");
        let seen = out["dust_visibility_m"].as_f64().unwrap();
        assert!((200.0..320.0).contains(&seen), "{out}");
        let (lux, color) = sun(&mut app);
        assert!(lux < clear_lux * 0.02, "the sun is a pale disc: {lux} lux");
        assert!(
            color[0] == clear_color[0] && color[2] < clear_color[2] * 0.5,
            "and orange: {color:?} from {clear_color:?}"
        );
        // A little dust by hand: a warm haze, most of the sun still there.
        call_api(
            &mut app.world,
            "weather.set",
            json!({"preset": "clear", "transition_s": 0}),
        )
        .unwrap();
        call_api(&mut app.world, "weather.tune", json!({"dust": 0.3})).unwrap();
        call_api(&mut app.world, "weather.advance", json!({"seconds": 5})).unwrap();
        let (hazy, color) = sun(&mut app);
        assert!(hazy > clear_lux * 0.25 && hazy < clear_lux, "{hazy}");
        assert!(color[2] < clear_color[2], "{color:?}");
        // And the air clears: the light has its own colour back.
        call_api(&mut app.world, "weather.tune", json!({"dust": null})).unwrap();
        call_api(&mut app.world, "weather.advance", json!({"seconds": 5})).unwrap();
        assert_eq!(sun(&mut app), (clear_lux, clear_color));
    }

    /// A sea of fog set by hand: the sun goes out for the player under it, others can ask
    /// what it hides, and it goes again.
    #[test]
    fn a_sea_of_fog_dims_the_day_under_it_and_hides_what_is_in_it() {
        let mut app = app();
        app.update_n(3);
        let sun = |app: &mut App| {
            // A frame (the sea and what it hides) and one fixed step (the sky's clock).
            app.update();
            app.world.run_schedule(FixedUpdate);
            let mut q = app.world.query::<(&DirectionalLight, Has<SunLight>)>();
            let (l, _) = q.iter(&app.world).find(|(_, is_sun)| *is_sun).unwrap();
            l.illuminance
        };
        call_api(&mut app.world, "weather.time", json!({"hour": 9.0})).unwrap();
        call_api(&mut app.world, "weather.advance", json!({"seconds": 5})).unwrap();
        let clear_lux = sun(&mut app);
        assert!(clear_lux > 20_000.0, "{clear_lux}");
        let names = |app: &App| -> Vec<String> {
            let o = app.world.resource::<engine_world::Obscurance>();
            o.names().map(str::to_string).collect()
        };
        assert!(!names(&app).iter().any(|n| n == sight::FOG_SEA));

        // The focus is at the world's zero: a sea 60 m deep with its top at 50 m.
        let out = call_api(
            &mut app.world,
            "weather.sea",
            json!({"fill": 1.0, "level_m": 50.0, "depth_m": 60.0}),
        )
        .unwrap();
        assert_eq!(out["sea"]["fill"], 1.0, "{out}");
        assert_eq!(out["sea"]["top_m"], 50.0, "{out}");
        let seen = out["sea"]["visibility_m"].as_f64().unwrap();
        assert!((seen - 120.0).abs() < 1.0, "{out}");
        call_api(&mut app.world, "weather.advance", json!({"seconds": 5})).unwrap();
        let got = call_api(&mut app.world, "weather.get", json!({})).unwrap();
        assert_eq!(got["fog_sea"]["depth_m"], 60.0, "{got}");
        let fogged = sun(&mut app);
        assert!(
            fogged < clear_lux * 0.2,
            "the sun is all but gone: {fogged} of {clear_lux}"
        );
        assert!(app.world.resource::<SkyLights>().fog_dimming < 0.2);
        let o = app.world.resource::<engine_world::Obscurance>().clone();
        assert!(names(&app).iter().any(|n| n == sight::FOG_SEA));
        let through = o.transmittance(DVec3::new(0.0, 20.0, 0.0), DVec3::new(150.0, 20.0, 0.0));
        assert!(through < 0.02, "{through}");
        let above = o.transmittance(DVec3::new(0.0, 60.0, 0.0), DVec3::new(150.0, 70.0, 0.0));
        assert_eq!(above, 1.0);

        // Switched off: the day is back and nothing is hidden.
        call_api(&mut app.world, "weather.sea", json!({"enabled": false})).unwrap();
        call_api(&mut app.world, "weather.advance", json!({"seconds": 5})).unwrap();
        assert_eq!(sun(&mut app), clear_lux);
        assert!(!names(&app).iter().any(|n| n == sight::FOG_SEA));
    }

    /// Thunderheads: the weather raises single storms, the cloud map holds their anvils,
    /// a game can raise one where it wants it, and a cover set by hand switches them off.
    #[test]
    fn thunderheads_stand_as_single_storms_with_anvils() {
        let mut app = app();
        app.update_n(3);
        call_api(
            &mut app.world,
            "weather.set",
            json!({"preset": "thunderheads", "transition_s": 0}),
        )
        .unwrap();
        call_api(&mut app.world, "weather.advance", json!({"seconds": 60})).unwrap();
        let listed = call_api(&mut app.world, "weather.cells", json!({})).unwrap();
        let seeded = listed["cells"].as_array().unwrap().len();
        assert!((3..=8).contains(&seeded), "{listed}");
        assert!(app.world.resource::<cloudmap::CloudMap>().anvils);

        // One raised by hand stands where it was asked for.
        let out = call_api(
            &mut app.world,
            "weather.cells",
            json!({"clear": true, "raise": {"bearing_deg": 90.0, "distance_km": 20.0, "age_min": 30.0}}),
        )
        .unwrap();
        let cells = out["cells"].as_array().unwrap();
        assert_eq!(cells.len(), 1, "{out}");
        assert!(
            (cells[0]["bearing_deg"].as_f64().unwrap() - 90.0).abs() < 0.5,
            "{out}"
        );
        assert!(
            (cells[0]["distance_km"].as_f64().unwrap() - 20.0).abs() < 0.1,
            "{out}"
        );
        assert_eq!(cells[0]["doing"], "in its prime");
        // East is -X: a tower stands there, under the anvil's own map, and it rains under it.
        let sim = app.world.resource::<WeatherSim>();
        let tower = sim.cell_at(DVec2::new(-20_000.0, 0.0));
        assert!(tower.coverage > 0.9 && tower.cloud_type > 0.9, "{tower:?}");
        assert!(tower.anvil > 0.5, "{tower:?}");
        let map = app.world.resource::<cloudmap::CloudMap>();
        assert!(map.anvils);
        assert!(map.storm.iter().any(|t| t[0] > 128));
        // The player, 20 km off, stands in the dry.
        assert_eq!(sim.cell_at(DVec2::ZERO).precipitation_mm_h, 0.0);

        // A cloud cover set by hand is the whole sky's: no cells in it.
        call_api(&mut app.world, "weather.tune", json!({"cloud_cover": 0.1})).unwrap();
        call_api(&mut app.world, "weather.advance", json!({"seconds": 5})).unwrap();
        let sim = app.world.resource::<WeatherSim>();
        assert_eq!(sim.cell_at(DVec2::new(-20_000.0, 0.0)).anvil, 0.0);
        assert!(!app.world.resource::<cloudmap::CloudMap>().anvils);
    }

    /// Prints the humidity and the mist each preset gives through a day (for tuning).
    #[test]
    #[ignore]
    fn print_mist_through_the_day() {
        for preset in ["clear", "partly_cloudy", "overcast", "rain", "fog"] {
            for wind in [None, Some(1.0)] {
                let mut app = app();
                app.update_n(2);
                let w = &mut app.world;
                call_api(
                    w,
                    "weather.set",
                    json!({"preset": preset, "transition_s": 0}),
                )
                .unwrap();
                if let Some(wind) = wind {
                    call_api(w, "weather.tune", json!({"wind_speed_m_s": wind})).unwrap();
                }
                let mut line = format!("{preset:14} wind {wind:?}:");
                for hour in [5.0, 6.5, 8.0, 12.0, 17.0, 18.6, 22.0] {
                    call_api(
                        w,
                        "weather.time",
                        json!({"hour": hour, "hours_per_second": 0.0}),
                    )
                    .unwrap();
                    let out = call_api(w, "weather.advance", json!({"seconds": 3600})).unwrap();
                    let state = w.resource::<WeatherState>().clone();
                    let wet = w
                        .resource::<SurfaceLayers>()
                        .sample(engine_core::math::DVec3::ZERO)
                        .wetness;
                    // The sun by the clock (no frame runs here to move the state's own).
                    let sun = w.resource::<Climate>().sun_direction(hour as f32, 80.0).y;
                    line += &format!(
                        "  {hour}h rh {:.2} sun {sun:.2} mist {:.2}",
                        out["humidity"].as_f64().unwrap(),
                        mist::mist_under(&state, wet, sun, 100_000.0)
                    );
                }
                println!("{line}");
            }
        }
    }

    #[test]
    fn weather_asked_for_before_the_first_step_still_arrives_as_a_front() {
        // An editor's still, or a script at load: no weather step has run when it asks.
        let mut app = app();
        let w = &mut app.world;
        call_api(
            w,
            "weather.set",
            json!({"preset": "storm", "transition_s": 1800}),
        )
        .unwrap();
        let out = call_api(w, "weather.advance", json!({"seconds": 300})).unwrap();
        assert_ne!(out["here"], "storm", "there at once: {out}");
        assert!(out["storm"].as_f64().unwrap() < 0.2, "{out}");
        assert_eq!(out["fronts"].as_array().unwrap().len(), 1, "{out}");
        let out = call_api(w, "weather.advance", json!({"seconds": 2400})).unwrap();
        assert_eq!(out["here"], "storm", "{out}");
    }

    #[test]
    fn a_storm_asked_for_with_a_wind_comes_from_that_wind() {
        let mut app = app();
        app.update_n(2);
        let w = &mut app.world;
        // The wind blows from 250 degrees; the storm is asked for from the east-north-east.
        call_api(
            w,
            "weather.set",
            json!({"preset": "storm", "transition_s": 1800, "wind_from_deg": 72}),
        )
        .unwrap();
        call_api(w, "weather.advance", json!({"seconds": 900})).unwrap();
        let sim = w.resource::<WeatherSim>();
        let line = sim
            .squall_line(engine_core::math::DVec2::ZERO, 20_000.0)
            .expect("a squall line on its way");
        // It comes out of the east (−X) and moves west, not on with the old wind.
        assert!(line.toward.x > 0.8, "{line:?}");
        assert!(line.ahead_m > 1000.0, "{line:?}");
    }

    #[test]
    fn api_sets_and_fast_forwards_the_weather() {
        let mut app = app();
        app.update_n(2);
        let w = &mut app.world;
        call_api(
            w,
            "weather.set",
            json!({"preset": "rain", "transition_s": 120}),
        )
        .unwrap();
        let err = call_api(w, "weather.set", json!({"preset": "lava"})).unwrap_err();
        assert!(err.contains("Use one of"), "{err}");
        let out = call_api(w, "weather.advance", json!({"seconds": 900})).unwrap();
        assert_eq!(out["here"], "rain", "{out}");
        assert!(out["precipitation_mm_h"].as_f64().unwrap() > 1.0, "{out}");
        let surface = w.resource::<SurfaceLayers>();
        assert!(surface.sample(engine_core::math::DVec3::ZERO).wetness > 0.5);
        // The clouds the renderer draws came along, with no frame run since.
        let map = w.resource::<CloudMap>();
        assert!((map.built_at_s - w.resource::<WeatherSim>().time_s).abs() < 1e-6);
        let covered = map.texels.iter().filter(|t| t[0] > 100).count();
        assert!(covered * 3 > map.texels.len(), "{covered} texels overcast");

        let t = call_api(w, "weather.time", json!({"hour": 18.5})).unwrap();
        assert_eq!(t["hour"], 18.5);
        call_api(
            w,
            "weather.forecast",
            json!({"steps": [{"preset": "storm", "after_s": 0, "transition_s": 0}]}),
        )
        .unwrap();
        let out = call_api(w, "weather.advance", json!({"seconds": 10})).unwrap();
        assert_eq!(out["here"], "storm", "{out}");
        call_api(w, "weather.lightning", json!({"at": [10, 0, 10]})).unwrap();
        assert!(
            call_api(w, "weather.presets", json!({}))
                .unwrap()
                .as_array()
                .unwrap()
                .len()
                == 11
        );
    }

    #[test]
    fn a_gentle_strike_keeps_the_bolt_and_its_mark_but_throws_and_burns_nothing() {
        use engine_core::math::DVec3;
        use engine_world::{IgniteRequest, WorldImpulse};
        fn count<M: Message>(w: &World) -> usize {
            let m = w.resource::<Messages<M>>();
            m.get_cursor().read(m).count()
        }
        let mut app = app();
        app.update_n(2);
        let w = &mut app.world;
        let out = call_api(
            w,
            "weather.lightning",
            json!({"at": [40, 7, -60], "force": false, "now": true}),
        )
        .unwrap();
        assert_eq!(out["struck"], true, "{out}");
        assert_eq!(out["to_ground"], true, "{out}");
        // It answers with where the bolt came down: on the ground under the point asked for.
        let at = out["at"].as_array().expect("where it struck");
        let at = DVec3::new(
            at[0].as_f64().unwrap(),
            at[1].as_f64().unwrap(),
            at[2].as_f64().unwrap(),
        );
        assert!((at - DVec3::new(40.0, 0.0, -60.0)).length() < 1e-6, "{at}");
        let bolt = &w.resource::<crate::lightning::ActiveBolts>().bolts[0];
        assert!(bolt.ground && !bolt.segments.is_empty() && bolt.light.is_some());
        assert_eq!(bolt.channel[1], at);
        assert_eq!(count::<engine_world::LightningStrike>(w), 1, "thunder");
        assert_eq!(count::<WorldImpulse>(w), 0, "nothing thrown");
        assert_eq!(count::<IgniteRequest>(w), 0, "nothing set alight");
        let mark = w.resource::<SurfaceLayers>().sample(at).scorch;
        assert!(mark > 0.5, "a scorch mark where it struck: {mark}");
        // The same strike with its force throws what stands round it and lights dry ground.
        let out = call_api(
            w,
            "weather.lightning",
            json!({"at": [-80, 0, 30], "now": true}),
        )
        .unwrap();
        assert_eq!(out["at"], json!([-80.0, 0.0, 30.0]), "{out}");
        assert_eq!(count::<WorldImpulse>(w), 1);
        assert_eq!(count::<IgniteRequest>(w), 1);
    }

    #[test]
    fn a_queued_strike_says_where_it_will_land() {
        let mut app = app();
        app.update_n(2);
        let w = &mut app.world;
        let out = call_api(w, "weather.lightning", json!({"at": [12, 90, 5]})).unwrap();
        assert_eq!(out["queued"], true, "{out}");
        assert_eq!(out["struck"], false, "{out}");
        assert_eq!(out["at"], json!([12.0, 0.0, 5.0]), "{out}");
        let out = call_api(
            w,
            "weather.lightning",
            json!({"at": [12, 90, 5], "in_cloud": true}),
        )
        .unwrap();
        assert_eq!(out["to_ground"], false, "{out}");
        assert!(out["at"][1].as_f64().unwrap() >= 300.0, "{out}");
        let err = call_api(w, "weather.lightning", json!({"at": [1, 2]})).unwrap_err();
        assert!(err.contains("[x, y, z]"), "{err}");
    }

    #[test]
    fn a_change_can_be_given_its_own_time_at_the_player() {
        use engine_core::math::DVec2;
        // How much of the fog front is here `after` seconds into a 60 s change.
        fn here(change_s: Value, after: f64) -> (f32, Value) {
            let mut app = app();
            app.update_n(2);
            let w = &mut app.world;
            let out = call_api(
                w,
                "weather.set",
                json!({"preset": "fog", "transition_s": 60, "change_s": change_s}),
            )
            .unwrap();
            call_api(w, "weather.advance", json!({"seconds": after})).unwrap();
            let sim = w.resource::<WeatherSim>();
            let front = sim.fronts.last().expect("a front on its way");
            (sim.front_weight(front, DVec2::ZERO), out)
        }
        // As it was: the change takes the last third of the minute.
        let (at_35, out) = here(Value::Null, 35.0);
        assert_eq!(out["changes_from_s"], 40.0, "{out}");
        assert_eq!(at_35, 0.0);
        assert!(here(Value::Null, 50.0).0 > 0.3);
        assert!(here(Value::Null, 60.0).0 > 0.99);
        // Asked to take 10 s: nothing here at 45 s, all of it at 60 s.
        let (at_45, out) = here(json!(10), 45.0);
        assert_eq!(out["changes_from_s"], 50.0, "{out}");
        assert_eq!(at_45, 0.0);
        let mid = here(json!(10), 55.0).0;
        assert!((0.3..0.7).contains(&mid), "{mid}");
        assert!(here(json!(10), 60.0).0 > 0.99);
        // Asked to take the whole minute: it eases in from the start.
        let early = here(json!(60), 15.0).0;
        assert!((0.05..0.3).contains(&early), "{early}");
        let half = here(json!(60), 30.0).0;
        assert!((0.4..0.6).contains(&half), "{half}");
        assert!(here(json!(600), 60.0).0 > 0.99, "no longer than the change");
        let mut app = app();
        app.update_n(2);
        let err = call_api(
            &mut app.world,
            "weather.set",
            json!({"preset": "fog", "change_s": -3}),
        )
        .unwrap_err();
        assert!(err.contains("change_s"), "{err}");
    }

    #[test]
    fn lightning_strikes_at_once_while_time_stands_still() {
        let mut app = app();
        app.update_n(2);
        let w = &mut app.world;
        let out = call_api(
            w,
            "weather.lightning",
            json!({"at": [40, 0, -60], "now": true}),
        )
        .unwrap();
        assert_eq!(out["struck"], true, "{out}");
        // No frame has run since: the bolt stands, at its brightest, and its light is lit.
        let bolts = w.resource::<crate::lightning::ActiveBolts>();
        assert_eq!(bolts.bolts.len(), 1);
        let bolt = &bolts.bolts[0];
        assert!(bolt.ground && !bolt.segments.is_empty());
        assert!(bolt.brightness() > 0.5, "{}", bolt.brightness());
        let light = bolt.light.expect("a flash has a light");
        let lit = w.get::<engine_render::PointLight>(light).expect("spawned");
        assert!(lit.intensity_lm > 1.0e9, "{}", lit.intensity_lm);
    }

    #[test]
    fn a_flash_inside_the_cloud_has_no_bolt_and_a_far_one_no_lamp() {
        let mut app = app();
        app.update_n(2);
        let w = &mut app.world;
        for at in [[40.0, 0.0, -60.0], [16_000.0, 0.0, -12_000.0]] {
            let out = call_api(
                w,
                "weather.lightning",
                json!({"at": at, "in_cloud": true, "now": true}),
            )
            .unwrap();
            assert_eq!(out["struck"], true, "{out}");
        }
        let bolts = &w.resource::<crate::lightning::ActiveBolts>().bolts;
        assert_eq!(bolts.len(), 2);
        for bolt in bolts {
            assert!(!bolt.ground && bolt.segments.is_empty());
            assert!(
                bolt.cloud_at.y > 300.0,
                "inside the cloud: {}",
                bolt.cloud_at
            );
        }
        // The near one lights the land under it; 20 km off there is nothing here to light.
        assert!(bolts[0].light.is_some() && bolts[1].light.is_none());
        // The cloud overhead keeps its light while the horizon flickers.
        let lit = w
            .resource::<crate::lightning::ActiveBolts>()
            .brightest_from(engine_core::math::DVec3::ZERO)
            .unwrap();
        assert_eq!(lit.0, bolts[0].cloud_at);
    }

    /// Mean storm activity of the ring from 6 to 30 km round the origin (by area).
    fn storm_in_the_ring(sim: &WeatherSim) -> f64 {
        use engine_core::math::DVec2;
        let mut sum = 0.0;
        for deg in (0..360).step_by(5) {
            for k in 0..40 {
                let r = (36.0e6 + (900.0e6 - 36.0e6) * (k as f64 + 0.5) / 40.0).sqrt();
                let a = (deg as f64).to_radians();
                sum += sim.cell_at(DVec2::new(a.cos(), a.sin()) * r).storm as f64;
            }
        }
        sum / (72.0 * 40.0)
    }

    /// Runs two minutes with a storm front on its way: (far flashes seen, flashes within
    /// 9 km, the weather's own chance afterwards).
    fn two_minutes_before_the_storm(far_radius_m: f32) -> (usize, usize, String) {
        use engine_core::math::DVec2;
        let mut app = app();
        app.world
            .resource_mut::<engine_core::time::Time>()
            .set_source(engine_core::time::TimeSource::Manual { step_secs: 0.1 });
        app.world.resource_mut::<Lightning>().far_radius_m = far_radius_m;
        app.update_n(2);
        let w = &mut app.world;
        call_api(
            w,
            "weather.set",
            json!({"preset": "storm", "transition_s": 3600}),
        )
        .unwrap();
        call_api(w, "weather.advance", json!({"seconds": 1100})).unwrap();
        let sim = w.resource::<WeatherSim>();
        assert!(sim.cell_at(DVec2::ZERO).storm < 0.01, "calm here");
        let stormy = storm_in_the_ring(sim);
        assert!(stormy > 0.05, "storm over {stormy} of the ring to 30 km");
        let mut seen = std::collections::HashSet::new();
        let (mut far, mut near) = (0, 0);
        for _ in 0..1200 {
            app.update_n(1);
            for bolt in &app.world.resource::<crate::lightning::ActiveBolts>().bolts {
                if !seen.insert(bolt.cloud_at.x.to_bits()) {
                    continue;
                }
                if bolt.cloud_at.with_y(0.0).length() > 9000.0 {
                    assert!(bolt.light.is_none(), "a far flash lights no lamp here");
                    far += 1;
                } else {
                    near += 1;
                }
            }
        }
        let chance = format!("{:?}", app.world.resource::<WeatherSim>().rng);
        (far, near, chance)
    }

    #[test]
    fn a_storm_on_the_horizon_flashes_while_the_sky_here_is_calm() {
        let (far, near, chance) = two_minutes_before_the_storm(30_000.0);
        assert!((6..60).contains(&far), "{far} far flashes in two minutes");
        assert_eq!(near, 0, "no storm here yet");
        // Told to keep to the near flashes, the horizon stays dark, and the weather that
        // follows is the same either way: far flashes draw their chance elsewhere.
        let (none, near, same_chance) = two_minutes_before_the_storm(0.0);
        assert_eq!((none, near), (0, 0));
        assert_eq!(chance, same_chance);
    }

    #[test]
    fn hand_set_values_hold_over_the_weather_and_hand_back() {
        let mut app = app();
        app.update_n(2);
        let w = &mut app.world;
        call_api(
            w,
            "weather.set",
            json!({"preset": "storm", "transition_s": 0}),
        )
        .unwrap();
        call_api(w, "weather.advance", json!({"seconds": 60})).unwrap();
        let panel = call_api(
            w,
            "weather.tune",
            json!({"cloud_cover": 0.15, "temperature_c": -6.0, "precipitation_mm_h": 3.0}),
        )
        .unwrap();
        let cover = &panel["tweaks"][0];
        assert_eq!(cover["name"], "cloud_cover");
        assert!(
            (cover["set"].as_f64().unwrap() - 0.15).abs() < 1e-6,
            "{cover}"
        );
        assert_eq!(panel["presets"].as_array().unwrap().len(), 11);
        let out = call_api(w, "weather.advance", json!({"seconds": 60})).unwrap();
        // The storm's preset is still in, but the sky and the air are as set.
        assert_eq!(out["here"], "storm", "{out}");
        assert!(out["cloud_cover"].as_f64().unwrap() < 0.35, "{out}");
        assert!(
            (out["temperature_c"].as_f64().unwrap() + 6.0).abs() < 0.5,
            "{out}"
        );
        let err = call_api(w, "weather.tune", json!({"fog": "thick"})).unwrap_err();
        assert!(err.contains("must be a number"), "{err}");

        // Handed back, the storm's sky returns.
        call_api(w, "weather.tune", json!({"reset": true})).unwrap();
        let out = call_api(w, "weather.advance", json!({"seconds": 120})).unwrap();
        assert!(out["cloud_cover"].as_f64().unwrap() > 0.6, "{out}");
        let panel = call_api(w, "weather.panel", json!({})).unwrap();
        assert!(panel["tweaks"][0]["set"].is_null(), "{panel}");
    }

    #[test]
    fn ground_api_fills_only_the_dips_the_ground_has() {
        let mut app = app();
        app.world
            .resource_mut::<Time>()
            .set_source(engine_core::time::TimeSource::Manual { step_secs: 0.1 });
        // A sand pit where nothing pools next to an asphalt yard full of dips.
        app.world.spawn((
            Transform::default(),
            GroundPatch {
                half_extents: [6.0, 6.0],
                absorbency: 0.9,
                puddles: 0.0,
            },
        ));
        app.world.spawn((
            Transform::from_translation(engine_core::math::DVec3::new(20.0, 0.0, 20.0)),
            GroundPatch {
                half_extents: [9.0, 9.0],
                absorbency: 0.05,
                puddles: 0.5,
            },
        ));
        app.update_n(40);
        let set_before = app.world.resource::<surface::GroundCoverSet>().0;
        call_api(&mut app.world, "weather.ground", json!({"puddle_m": 0.02})).unwrap();
        // The ground pass is told, so a still shows the new cover at once.
        assert_eq!(
            app.world.resource::<surface::GroundCoverSet>().0,
            set_before + 1
        );
        let surface = app.world.resource::<SurfaceLayers>();
        let puddled = |x: f64, z: f64, r: f64| {
            let mut n = 0;
            for i in 0..21 {
                for j in 0..21 {
                    let p = engine_core::math::DVec3::new(
                        x + (i as f64 / 10.0 - 1.0) * r,
                        0.0,
                        z + (j as f64 / 10.0 - 1.0) * r,
                    );
                    if surface.sample(p).puddle_m > 0.001 {
                        n += 1;
                    }
                }
            }
            n
        };
        assert_eq!(puddled(0.0, 0.0, 5.0), 0, "puddles in the sand pit");
        assert!(puddled(20.0, 20.0, 8.0) > 60, "no puddles on the asphalt");
    }

    #[test]
    fn volumetric_clouds_switch_the_renderers_flat_cloud_layer_off_and_back() {
        let mut app = app();
        app.world
            .insert_resource(engine_render::RenderSettings::default());
        app.update();
        let layer = |app: &App| {
            app.world
                .resource::<engine_render::RenderSettings>()
                .sky_cloud_layer
        };
        assert!(!layer(&app), "flat layer drawn under the volumetric clouds");
        app.world.resource_mut::<render::CloudSettings>().enabled = false;
        app.update();
        assert!(layer(&app), "flat layer not back with the clouds off");
        // Someone else's choice stays: off before the clouds came on, off after they go.
        app.world
            .resource_mut::<engine_render::RenderSettings>()
            .sky_cloud_layer = false;
        app.update();
        app.world.resource_mut::<render::CloudSettings>().enabled = true;
        app.update();
        app.world.resource_mut::<render::CloudSettings>().enabled = false;
        app.update();
        assert!(!layer(&app));
    }

    #[test]
    fn ground_api_finds_the_dips_right_after_the_player_moves() {
        // A teleport moves the ground grid, and a tour sets the ground before the ground
        // simulation has looked at the new place: water must still only go where it pools.
        let mut app = app();
        let far = engine_core::math::DVec3::new(300.0, 0.0, 300.0);
        app.world.spawn((
            Transform::from_translation(far),
            GroundPatch {
                half_extents: [9.0, 9.0],
                absorbency: 0.05,
                puddles: 0.5,
            },
        ));
        app.update_n(3);
        app.world.resource_mut::<FocusPoints>().points = vec![far];
        app.world
            .resource_mut::<SurfaceLayers>()
            .grid
            .recenter(engine_core::math::DVec2::new(far.x, far.z));
        call_api(
            &mut app.world,
            "weather.ground",
            json!({"wetness": 1.0, "puddle_m": 0.02}),
        )
        .unwrap();
        let surface = app.world.resource::<SurfaceLayers>();
        let puddled = |x: f64, z: f64, r: f64| {
            let mut n = 0;
            for i in 0..21 {
                for j in 0..21 {
                    let p = far
                        + engine_core::math::DVec3::new(
                            x + (i as f64 / 10.0 - 1.0) * r,
                            0.0,
                            z + (j as f64 / 10.0 - 1.0) * r,
                        );
                    if surface.sample(p).puddle_m > 0.001 {
                        n += 1;
                    }
                }
            }
            n
        };
        // The test world's ground is a grass meadow: it drains.
        let meadow = puddled(-40.0, 0.0, 20.0);
        assert!(meadow < 20, "{meadow} of 441 meadow samples hold water");
        assert!(puddled(0.0, 0.0, 8.0) > 60, "no puddles on the asphalt");
    }
}
