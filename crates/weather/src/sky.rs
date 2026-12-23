//! Day and night: the clock, the calendar, and the sun and moon lights they drive.
//!
//! Who drives the lights:
//! * Entities tagged [`SunLight`] / [`MoonLight`] (with a `DirectionalLight`) follow the clock.
//! * A world with no directional light at all gets a sun and a moon spawned on the first frame.
//! * A game that lights its world with its own, untagged directional light keeps full control:
//!   the clock then leaves the lights and the time in [`WeatherState`] alone, and the weather
//!   reads the time from there. Tag your light with [`SunLight`] to hand it to the clock.
//!
//! A game that keeps time inserts engine_world's `GameClock`: the sky clock then follows it
//! (hour, day of the year, rate) instead of running its own, and the moon moves on by the hours
//! that pass, waits and sleeps too. `weather.time` then sets the game clock.

use engine_core::math::{Quat, Vec3, smoothstep};
use engine_core::prelude::*;
use engine_render::{AmbientLight, DirectionalLight};
use engine_world::WeatherState;

use crate::climate::{self, Climate};
use crate::sim::WeatherSim;

/// The sky clock. Set the hour and date, or let time run with `hours_per_second`.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sky {
    /// Local solar time, hours 0..24 (12 = the sun at its highest).
    pub hour: f32,
    /// Day of the year, 0..365 (80 ≈ spring equinox, 172 ≈ midsummer in the north).
    pub day_of_year: f32,
    /// Game hours that pass per game second (0 stops the clock; 0.1 = a day in 4 minutes).
    pub hours_per_second: f32,
    /// Sunlight above the atmosphere, lux (the renderer dims and reddens it through the air).
    pub sun_lux: f32,
    /// Full-moon light, lux (≈ 0.3 on Earth).
    pub moon_lux: f32,
    /// Moon phase: 0 new, 0.25 first quarter, 0.5 full, 0.75 last quarter. Advances with the
    /// days.
    pub moon_phase: f32,
    /// Keep a faint blue fill light at night so moonless scenes still read (cd/m²).
    pub night_fill: f32,
}

impl Default for Sky {
    fn default() -> Self {
        Self {
            hour: 10.5,
            day_of_year: 80.0,
            hours_per_second: 0.0,
            sun_lux: 120_000.0,
            moon_lux: 0.3,
            moon_phase: 0.42,
            night_fill: 0.1,
        }
    }
}

/// Marks the directional light that is the sun. The sky clock aims and dims it.
#[derive(Component, Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct SunLight;

/// Marks the directional light that is the moon.
#[derive(Component, Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct MoonLight;

/// What the clock decided this step, for the renderer features and the API.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct SkyLights {
    /// Unit vector toward the sun.
    pub sun_dir: Vec3,
    /// Sun elevation, degrees.
    pub sun_elevation_deg: f32,
    pub moon_dir: Vec3,
    /// Fraction of the moon's disc that is lit.
    pub moon_lit: f32,
    /// Sun illuminance before the overcast dimming, lux.
    pub sun_lux: f32,
    /// Factor the sun was dimmed by because thick cloud covers it (1 = not dimmed).
    pub cloud_dimming: f32,
    /// Factor the sun and moon were dimmed by because of dust in the air at the player
    /// (1 = none; a sandstorm leaves a few thousandths).
    pub dust_dimming: f32,
    /// What that dust does to the colour of the direct light (white = nothing): dust takes
    /// the blue first, so the sun through it goes amber, then orange.
    pub dust_tint: Vec3,
    /// Factor the sun and moon were dimmed by because the player stands in a sea of fog
    /// (`sea::FogSea::sun_through`; 1 = above it or none). The sky and what stands out of the
    /// fog keep the whole light (the clouds feature gives it back to the sky it draws).
    pub fog_dimming: f32,
    pub moon_lux: f32,
    /// The moon's angular radius when the real moon is known (engine_world's
    /// [`MoonSource`](engine_world::MoonSource)), radians; 0 = the clock's own moon.
    pub moon_radius: f32,
    /// Another module draws the moon's disc: the clouds draw none.
    pub moon_drawn_elsewhere: bool,
    /// True while the clock drives the lights and the time (see the module docs).
    pub in_charge: bool,
}

impl Default for SkyLights {
    fn default() -> Self {
        Self {
            sun_dir: Vec3::new(0.3, 0.8, -0.5).normalize(),
            sun_elevation_deg: 50.0,
            moon_dir: Vec3::NEG_Y,
            moon_lit: 0.0,
            sun_lux: 120_000.0,
            cloud_dimming: 1.0,
            dust_dimming: 1.0,
            dust_tint: Vec3::ONE,
            fog_dimming: 1.0,
            moon_lux: 0.0,
            moon_radius: 0.0,
            moon_drawn_elsewhere: false,
            in_charge: false,
        }
    }
}

/// Days in a synodic month (new moon to new moon).
pub const LUNAR_MONTH_DAYS: f32 = 29.53;

/// Spawn a sun and a moon tagged for the clock.
pub fn spawn_sky_lights(commands: &mut Commands) {
    commands.spawn((
        SunLight,
        DirectionalLight {
            illuminance: Sky::default().sun_lux,
            ..Default::default()
        },
        Transform::default(),
    ));
    commands.spawn((
        MoonLight,
        DirectionalLight {
            color: [0.78, 0.84, 1.0],
            illuminance: 0.0,
            cast_shadows: true,
            angular_size_deg: 0.52,
        },
        Transform::default(),
    ));
}

/// First frames: give a world without any directional light a sun and a moon.
#[allow(clippy::type_complexity)]
pub(crate) fn ensure_lights(
    mut commands: Commands,
    mut done: Local<u8>,
    tagged: Query<(), Or<(With<SunLight>, With<MoonLight>)>>,
    any: Query<(), With<DirectionalLight>>,
) {
    // Wait one frame so lights spawned by the game's Startup systems exist.
    if *done >= 2 {
        return;
    }
    *done += 1;
    if *done == 2 && tagged.is_empty() && any.is_empty() {
        spawn_sky_lights(&mut commands);
    }
}

/// FixedUpdate: advance the clock, aim the lights, publish the time.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn sky_system(
    time: Res<Time>,
    mut sky: ResMut<Sky>,
    climate: Res<Climate>,
    sim: Res<WeatherSim>,
    mut state: ResMut<WeatherState>,
    mut lights_out: ResMut<SkyLights>,
    mut ambient: ResMut<AmbientLight>,
    mut suns: Query<(&mut Transform, &mut DirectionalLight), (With<SunLight>, Without<MoonLight>)>,
    mut moons: Query<(&mut Transform, &mut DirectionalLight), (With<MoonLight>, Without<SunLight>)>,
    sun_source: Option<Res<engine_world::SunSource>>,
    moon_source: Option<Res<engine_world::MoonSource>>,
    game_clock: Option<Res<engine_world::GameClock>>,
    fog_sea: Option<Res<crate::sea::FogSea>>,
    mut clock_seen: Local<Option<f64>>,
    mut clear_colors: Local<(Option<[f32; 3]>, Option<[f32; 3]>)>,
) {
    let in_charge = !suns.is_empty();
    if !in_charge {
        // The game drives its own light: follow its clock.
        *lights_out = SkyLights {
            sun_dir: state.sun_direction,
            sun_elevation_deg: state.sun_direction.y.clamp(-1.0, 1.0).asin().to_degrees(),
            in_charge: false,
            ..*lights_out
        };
        return;
    }

    if let Some(clock) = game_clock {
        // RPG wave 1 (lead, 2026-12-04): a game that keeps a GameClock owns the time; the sky
        // stands where it says, and the moon moves on by the hours that passed, waits too.
        let hours = clock_seen.map_or(0.0, |seen| (clock.seconds - seen) / 3600.0);
        *clock_seen = Some(clock.seconds);
        let mut s = *sky;
        s.hour = clock.hour() as f32;
        s.day_of_year = clock.day_of_year() as f32;
        s.hours_per_second = (clock.timescale / 3600.0) as f32;
        if hours > 0.0 {
            let lunar_h = LUNAR_MONTH_DAYS as f64 * 24.0;
            s.moon_phase = (s.moon_phase as f64 + hours / lunar_h).rem_euclid(1.0) as f32;
        }
        *sky = s;
    } else if sky.hours_per_second != 0.0 {
        let hours = sky.hours_per_second * time.delta_secs();
        let mut s = *sky;
        s.hour += hours;
        let days = s.hour.div_euclid(24.0);
        s.hour = s.hour.rem_euclid(24.0);
        s.day_of_year = (s.day_of_year + days).rem_euclid(climate.year_days);
        s.moon_phase = (s.moon_phase + hours / (LUNAR_MONTH_DAYS * 24.0)).rem_euclid(1.0);
        *sky = s;
    }

    // Perf week (Planets and terrain, 2026-11-03, for Weather to review): a space module that
    // follows this clock says where the real star stands (engine_world::SunSource), so away
    // from the home spot the sun is still the one in the sky. Playtest 3 item 36.
    // Likewise the moon: the body the night sky shows (round 23 found two moons 18-19° apart).
    let mut out = compute_lights_toward(
        &sky,
        &climate,
        &sim,
        sun_source.map(|s| s.direction),
        moon_source.map(|m| *m),
    );
    // Deep in a sea of fog the sun is gone: what light there is, is the fog's (the sky map
    // has it).
    out.fog_dimming = fog_sea.map_or(1.0, |sea| sea.sun_through());
    *lights_out = out;
    state.time_of_day_h = sky.hour;
    state.day_of_year = sky.day_of_year;
    state.sun_direction = out.sun_dir;

    for (mut t, mut light) in &mut suns {
        aim(&mut t, out.sun_dir);
        // By day the sun stays brighter than the moon however thick the cloud: the renderer
        // takes its brightest light for the sun that lights the sky, haze and fog, and a
        // moon below the horizon turned a storm at noon black.
        light.illuminance = out.sun_lux
            * (out.cloud_dimming * out.dust_dimming).max(SUN_DIMMING_FLOOR)
            * out.fog_dimming;
        tint_through_dust(&mut light, &mut clear_colors.0, out.dust_tint);
    }
    for (mut t, mut light) in &mut moons {
        aim(&mut t, out.moon_dir);
        light.illuminance = out.moon_lux
            * (out.cloud_dimming * out.dust_dimming).max(MOON_DIMMING_FLOOR)
            * out.fog_dimming;
        tint_through_dust(&mut light, &mut clear_colors.1, out.dust_tint);
    }

    // Night fill: a dim blue constant light so moonless nights still read.
    let night = smoothstep(0.05, -0.2, out.sun_dir.y);
    let day_color = Vec3::new(0.6, 0.7, 1.0);
    let night_color = Vec3::new(0.35, 0.45, 0.8);
    ambient.color = day_color.lerp(night_color, night).to_array();
    ambient.brightness = 0.05 + night * sky.night_fill;
}

/// Colour a light by the dust it shines through, and give it its own colour back when the
/// air clears (`clear` keeps that colour meanwhile).
fn tint_through_dust(light: &mut DirectionalLight, clear: &mut Option<[f32; 3]>, tint: Vec3) {
    if tint == Vec3::ONE {
        if let Some(color) = clear.take() {
            light.color = color;
        }
        return;
    }
    let color = *clear.get_or_insert(light.color);
    light.color = (Vec3::from_array(color) * tint).to_array();
}

/// Where the sun and moon are and how bright, for a clock and climate. `sim` dims the sun
/// under thick cloud.
pub fn compute_lights(sky: &Sky, climate: &Climate, sim: &WeatherSim) -> SkyLights {
    compute_lights_toward(sky, climate, sim, None, None)
}

/// [`compute_lights`] with the sun at world direction `sun` when given (engine_world's
/// [`SunSource`](engine_world::SunSource): the real star, from a space module that follows
/// this clock), else where the clock puts it over the home spot; and the moon where `moon`
/// ([`MoonSource`](engine_world::MoonSource), the real body) says, as full as it is.
pub fn compute_lights_toward(
    sky: &Sky,
    climate: &Climate,
    sim: &WeatherSim,
    sun: Option<Vec3>,
    moon: Option<engine_world::MoonSource>,
) -> SkyLights {
    // The sky's compass turns with the world's frame (see `WeatherFrame`).
    let sun_dir = sun.map(|d| d.normalize_or(Vec3::Y)).unwrap_or_else(|| {
        sim.frame
            .dir3_to_world(climate.sun_direction(sky.hour, sky.day_of_year))
    });
    let elevation = sun_dir.y.clamp(-1.0, 1.0).asin().to_degrees();
    let (moon_dir, moon_lit) = match moon {
        Some(m) => (
            m.direction.normalize_or(Vec3::NEG_Y),
            m.lit_fraction.clamp(0.0, 1.0),
        ),
        None => {
            let (d, lit) = climate::moon(climate, sky.hour, sky.day_of_year, sky.moon_phase);
            (sim.frame.dir3_to_world(d), lit)
        }
    };
    let moon_elevation = moon_dir.y.clamp(-1.0, 1.0).asin().to_degrees();
    // The renderer shades with the brightest light only, so the sun fades out during
    // nautical twilight and the moon takes over at night.
    let sun_lux = sky.sun_lux * smoothstep(-14.0, -5.0, elevation);
    let moon_lux = sky.moon_lux * moon_lit.powf(1.5) * smoothstep(-1.0, 4.0, moon_elevation);
    let by_day = sun_lux >= moon_lux;
    let (dust_dimming, dust_tint) = dust_dimming(sim, if by_day { sun_dir } else { moon_dir });
    SkyLights {
        sun_dir,
        sun_elevation_deg: elevation,
        moon_dir,
        moon_lit,
        sun_lux,
        cloud_dimming: cloud_dimming(sim, sun_dir),
        dust_dimming,
        dust_tint,
        fog_dimming: 1.0,
        moon_lux,
        moon_radius: moon.map_or(0.0, |m| (m.angular_diameter_deg * 0.5).to_radians()),
        moon_drawn_elsewhere: moon.is_some_and(|m| m.drawn_by_space),
        in_charge: true,
    }
}

/// The least of the sun that thick cloud lets through as direct light (a storm leaves the
/// ground lit by the cloud deck itself, which the renderer gets from the sky map).
pub(crate) const SUN_DIMMING_FLOOR: f32 = 0.0001;
/// The least of the moon that thick cloud lets through.
pub(crate) const MOON_DIMMING_FLOOR: f32 = 0.05;

/// How much thick cloud dims the sun at the player (1 = not at all). Only kicks in when most
/// of the sky is covered, so passing cumulus don't flicker the whole scene; the renderer's
/// cloud shadows (when it has them) handle the patchy case.
pub fn cloud_dimming(sim: &WeatherSim, sun_dir: Vec3) -> f32 {
    let overcast = smoothstep(0.55, 0.88, sim.regional_cover);
    if overcast <= 0.0 {
        return 1.0;
    }
    // Where the sun's ray crosses the middle of the cloud layer.
    let mid = sim.air.cloud_base_m + 0.5 * crate::presets::cloud_thickness_m(sim.local.cloud_type);
    let horizontal = Vec3::new(sun_dir.x, 0.0, sun_dir.z) / sun_dir.y.max(0.15);
    let offset = (horizontal * mid).clamp_length_max(30_000.0);
    let cell =
        sim.cell_at(sim.focus + engine_core::math::DVec2::new(offset.x as f64, offset.z as f64));
    let thickness = crate::presets::cloud_thickness_m(cell.cloud_type);
    let tau = smoothstep(0.3, 0.9, cell.coverage) * cell.density * thickness / 1000.0 * 5.0;
    let transmittance = (-tau).exp();
    1.0 - (1.0 - transmittance) * overcast
}

/// How much the dust in the air at the player dims a light at `toward`, and the colour it
/// leaves (white: no dust). The dust thins with height ([`DUST_SCALE_HEIGHT_M`]), so a low
/// light crosses far more of it.
pub fn dust_dimming(sim: &WeatherSim, toward: Vec3) -> (f32, Vec3) {
    let at_ground = sim.air.dust_extinction;
    if at_ground <= 0.0 {
        return (1.0, Vec3::ONE);
    }
    let tau = at_ground * crate::presets::DUST_SCALE_HEIGHT_M / toward.y.max(0.12);
    // Dust takes blue about half again as fast as red. The colour stops deepening at a
    // burnt orange: past that the direct light is gone and what is left is scattered.
    let t = tau.min(2.6);
    let through = Vec3::new((-0.86 * t).exp(), (-t).exp(), (-1.34 * t).exp());
    ((-tau).exp(), through / through.x)
}

fn aim(t: &mut Transform, toward: Vec3) {
    let up = if toward.y.abs() > 0.99 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let look = Transform::default().looking_at(-toward.as_dvec3(), up);
    t.rotation = look.rotation;
    if !t.rotation.is_finite() {
        t.rotation = Quat::IDENTITY;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sun_sets_and_moon_takes_over() {
        let climate = Climate::default();
        let sim = WeatherSim::default();
        let noon = compute_lights(
            &Sky {
                hour: 12.0,
                ..Default::default()
            },
            &climate,
            &sim,
        );
        assert!(noon.sun_lux > 100_000.0);
        let night = compute_lights(
            &Sky {
                hour: 0.0,
                moon_phase: 0.5,
                ..Default::default()
            },
            &climate,
            &sim,
        );
        assert_eq!(night.sun_lux, 0.0);
        assert!(night.moon_lux > 0.2, "full moon at midnight: {night:?}");
        assert!(night.moon_lux > night.sun_lux);
    }

    #[test]
    fn the_real_moon_steers_the_moonlight() {
        let (climate, sim) = (Climate::default(), WeatherSim::default());
        let midnight = Sky {
            hour: 0.0,
            moon_phase: 0.5,
            ..Default::default()
        };
        let own = compute_lights(&midnight, &climate, &sim);
        // The space Moon, high in the south, a thin crescent, drawn by space.
        let up = Vec3::new(0.0, 0.8, -0.6).normalize();
        let real = engine_world::MoonSource {
            direction: up,
            lit_fraction: 0.2,
            angular_diameter_deg: 0.52,
            drawn_by_space: true,
        };
        let lit = compute_lights_toward(&midnight, &climate, &sim, None, Some(real));
        assert!(lit.moon_dir.dot(up) > 0.9999);
        assert_eq!(lit.moon_lit, 0.2);
        // A crescent lights the night far less than the full moon the clock had.
        assert!(
            lit.moon_lux < own.moon_lux * 0.2,
            "{} vs {}",
            lit.moon_lux,
            own.moon_lux
        );
        assert!((lit.moon_radius - 0.26f32.to_radians()).abs() < 1e-5);
        assert!(lit.moon_drawn_elsewhere);
        // Without it the clock keeps its own moon.
        assert_eq!(own.moon_radius, 0.0);
        assert!(!own.moon_drawn_elsewhere);
    }

    #[test]
    fn the_real_star_steers_the_sun() {
        let (climate, sim) = (Climate::default(), WeatherSim::default());
        // Noon by the clock at home, but the star stands low in the east where the camera is.
        let noon = Sky {
            hour: 12.0,
            ..Default::default()
        };
        let low_east = Vec3::new(-1.0, 0.05, 0.0).normalize();
        let lights = compute_lights_toward(&noon, &climate, &sim, Some(low_east), None);
        assert!(lights.sun_dir.angle_between(low_east) < 1e-5);
        assert!((lights.sun_elevation_deg - 2.86).abs() < 0.1, "{lights:?}");
        // Below the horizon there it is night.
        let night = compute_lights_toward(&noon, &climate, &sim, Some(-Vec3::Y), None);
        assert_eq!(night.sun_lux, 0.0);
    }
}
