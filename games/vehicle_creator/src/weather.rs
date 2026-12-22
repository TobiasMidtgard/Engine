//! The sky over the field: real volumetric clouds from `engine_weather`, still air.
//!
//! The creator keeps its own late-afternoon sun (`hangar`), so the weather is never in
//! charge of the light: the clouds are lit by that sun, and [`follow_sun`] tells the weather
//! where it stands so the haze and sun shafts agree. Wind, rain and fog stay at zero, so a
//! test flight under the clouds flies exactly as it did under the bare sky (`WindField` is
//! what the vehicles read). `--sky clear|fair|cloudy|grey` picks the sky for shots; the
//! default is fair-weather cumulus.

use engine::prelude::*;
use engine_weather::{Weather, WeatherPreset, WeatherTweaks};

/// A sky the creator offers: a weather preset and how much of the sky it covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyChoice {
    pub name: &'static str,
    /// What the Craft tab's chip says.
    pub label: &'static str,
    pub preset: WeatherPreset,
    /// Share of the sky under cloud (0..1).
    pub cover: f32,
}

/// The skies, clear first.
pub const SKIES: [SkyChoice; 4] = [
    SkyChoice {
        name: "clear",
        label: "Clear",
        preset: WeatherPreset::Clear,
        cover: 0.12,
    },
    SkyChoice {
        name: "fair",
        label: "Fair cumulus",
        preset: WeatherPreset::PartlyCloudy,
        cover: 0.38,
    },
    SkyChoice {
        name: "cloudy",
        label: "Cloudy",
        preset: WeatherPreset::PartlyCloudy,
        cover: 0.62,
    },
    SkyChoice {
        name: "grey",
        label: "Grey",
        preset: WeatherPreset::Overcast,
        cover: 0.9,
    },
];

/// Which of [`SKIES`] is up.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SkyNow(pub usize);

/// The sky named by `--sky`, fair cumulus if none (or an unknown name) is given.
pub fn chosen() -> usize {
    let name = std::env::args()
        .skip_while(|a| a != "--sky")
        .nth(1)
        .unwrap_or_default();
    SKIES.iter().position(|s| s.name == name).unwrap_or(1)
}

/// Changes the sky at once (the Craft tab's sky chips).
pub fn set_sky(world: &mut World, i: usize) {
    let i = i.min(SKIES.len() - 1);
    world.insert_resource(SkyNow(i));
    if let Some(mut w) = world.get_resource_mut::<Weather>() {
        *w = weather_for(SKIES[i]);
    }
}

/// The weather for a sky: that preset at once, nothing changing by itself, no wind, rain
/// or fog.
pub fn weather_for(sky: SkyChoice) -> Weather {
    Weather {
        preset: sky.preset,
        transition_s: 0.0,
        auto: false,
        forecast: Vec::new(),
        tweaks: WeatherTweaks {
            cloud_cover: Some(sky.cover),
            precipitation_mm_h: Some(0.0),
            wind_speed_m_s: Some(0.0),
            fog: Some(0.0),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Puts the chosen sky in before the weather plugin reads it, then adds the plugin. Shots
/// march the clouds at full resolution every frame, so a still picture is crisp.
pub fn install(app: &mut App, shooting: bool) {
    let i = chosen();
    app.insert_resource(weather_for(SKIES[i]))
        .insert_resource(SkyNow(i))
        .add_plugins(engine_weather::WeatherPlugin)
        .add_systems(Update, follow_sun);
    if shooting {
        let mut clouds = app
            .world
            .get_resource::<engine_weather::CloudSettings>()
            .copied()
            .unwrap_or_default();
        clouds.resolution_scale = 1.0;
        clouds.temporal = false;
        clouds.steps = clouds.steps.max(128);
        clouds.light_steps = clouds.light_steps.max(8);
        app.insert_resource(clouds);
    }
}

/// The weather's idea of the sun follows the hangar's sun (the direction toward it).
pub fn follow_sun(
    suns: Query<(&Transform, &DirectionalLight)>,
    state: Option<ResMut<engine::world::WeatherState>>,
) {
    let Some(mut state) = state else { return };
    let Some((t, _)) = suns
        .iter()
        .max_by(|a, b| a.1.illuminance.total_cmp(&b.1.illuminance))
    else {
        return;
    };
    let toward = -(t.rotation * Vec3::NEG_Z);
    if toward.is_finite() && (state.sun_direction - toward).length_squared() > 1e-8 {
        state.sun_direction = toward;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sky_keeps_the_air_still_and_dry() {
        for sky in SKIES {
            let w = weather_for(sky);
            assert_eq!(w.tweaks.wind_speed_m_s, Some(0.0), "{}", sky.name);
            assert_eq!(w.tweaks.precipitation_mm_h, Some(0.0), "{}", sky.name);
            assert!(!w.auto);
        }
    }
}
