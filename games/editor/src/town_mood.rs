//! "See it in": the hour and the weather a town is looked at in, one click each in the Build
//! tool's palette. A street that is pretty at noon has to work by lantern light and in the
//! rain too, and nobody should need to know which of the sky's settings does that.

use engine::prelude::*;
use engine_weather::{Sky, Weather, WeatherPreset};

/// An hour worth looking at a town in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hour {
    Morning,
    Noon,
    Evening,
    Night,
}

impl Hour {
    pub const ALL: [Self; 4] = [Self::Morning, Self::Noon, Self::Evening, Self::Night];

    pub fn label(self) -> &'static str {
        match self {
            Self::Morning => "Morning",
            Self::Noon => "Noon",
            Self::Evening => "Evening",
            Self::Night => "Night",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Self::Morning => "Low sun from the side: long shadows, every plank and stone shows",
            Self::Noon => "High sun: colours as they are",
            Self::Evening => "Just after sunset: windows and lanterns against a blue sky",
            Self::Night => "Only what you lit",
        }
    }

    /// On the clock, in hours.
    pub fn clock(self) -> f32 {
        match self {
            Self::Morning => 8.0,
            Self::Noon => 12.5,
            Self::Evening => 18.6,
            Self::Night => 23.0,
        }
    }

    /// The one the sky stands at, if it does.
    pub fn of(world: &World) -> Option<Self> {
        let now = world.get_resource::<Sky>()?.hour;
        Self::ALL
            .into_iter()
            .find(|h| (h.clock() - now).abs() < 0.05)
    }

    /// Turns the sky to it. The clock runs on from there at the rate it had.
    pub fn set(self, world: &mut World) {
        let rate = world.get_resource::<Sky>().map(|s| s.hours_per_second);
        crate::shots_kit::hold_hour(world, self.clock());
        if let (Some(rate), Some(mut sky)) = (rate, world.get_resource_mut::<Sky>()) {
            sky.hours_per_second = rate;
        }
        if let Some(mut clock) = world.get_resource_mut::<engine::world::GameClock>() {
            clock.set_hour(self.clock() as f64);
        }
    }
}

/// A weather worth looking at a town in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Air {
    Clear,
    Clouds,
    Rain,
    Storm,
    Fog,
}

impl Air {
    pub const ALL: [Self; 5] = [
        Self::Clear,
        Self::Clouds,
        Self::Rain,
        Self::Storm,
        Self::Fog,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::Clouds => "Clouds",
            Self::Rain => "Rain",
            Self::Storm => "Storm",
            Self::Fog => "Fog",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Self::Clear => "Blue sky with a few small clouds, everything dry",
            Self::Clouds => "A grey, even light without shadows",
            Self::Rain => {
                "Steady rain that has fallen a while: wet planks that mirror the lanterns, \
                 puddles, dripping eaves"
            }
            Self::Storm => "Downpour, gusts and lightning",
            Self::Fog => "Thick and still: only what stands near",
        }
    }

    fn preset(self) -> WeatherPreset {
        match self {
            Self::Clear => WeatherPreset::Clear,
            Self::Clouds => WeatherPreset::Overcast,
            Self::Rain => WeatherPreset::Rain,
            Self::Storm => WeatherPreset::Storm,
            Self::Fog => WeatherPreset::Fog,
        }
    }

    /// How long it has been like this already, in seconds: rain wets the ground and fills
    /// the puddles.
    fn for_s(self) -> f32 {
        match self {
            Self::Rain | Self::Storm => 1200.0,
            _ => 20.0,
        }
    }

    /// By its name in a script (`"rain"`).
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|a| a.label().eq_ignore_ascii_case(name.trim()))
    }

    /// The one that is in, if it is one of these.
    pub fn of(world: &World) -> Option<Self> {
        let now = world.get_resource::<Weather>()?.preset;
        Self::ALL.into_iter().find(|a| a.preset() == now)
    }

    /// Brings it in at once, all over the town.
    pub fn set(self, world: &mut World) {
        let Some(mut weather) = world.get_resource_mut::<Weather>() else {
            return;
        };
        let usual = weather.transition_s;
        weather.preset = self.preset();
        weather.transition_s = 0.0;
        weather.auto = false;
        weather.forecast.clear();
        // (The weather runs on by fixed steps, which do not run while a scene is edited.)
        engine_weather::api::advance(world, self.for_s(), false);
        if !matches!(self, Self::Rain | Self::Storm) {
            let dry = serde_json::json!({ "dry": true });
            if let Err(e) = engine::core::registry::call_api(world, "weather.ground", dry) {
                engine::core::log::warn!("town mood: the ground stays wet: {e}");
            }
        }
        if let Some(mut weather) = world.get_resource_mut::<Weather>() {
            weather.transition_s = usual;
        }
        // The clouds take their share of the sun.
        if let Some(sky) = world.get_resource::<Sky>().copied() {
            crate::shots_kit::hold_hour(world, sky.hour);
            world.insert_resource(sky);
        }
    }
}

/// The palette's two rows.
pub fn rows(ui: &mut egui::Ui, world: &mut World) {
    let (hour, air) = (Hour::of(world), Air::of(world));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.label(crate::theme::dim("See it at"));
        for h in Hour::ALL {
            let label = ui.selectable_label(hour == Some(h), h.label());
            if label.on_hover_text(h.tip()).clicked() {
                h.set(world);
            }
        }
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.label(crate::theme::dim("in"));
        for a in Air::ALL {
            let label = ui.selectable_label(air == Some(a), a.label());
            if label.on_hover_text(a.tip()).clicked() {
                a.set(world);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> App {
        let mut app = App::new();
        app.add_plugins((engine::world::WorldPlugin, engine_weather::WeatherPlugin));
        app
    }

    #[test]
    fn a_click_turns_the_sky_and_leaves_its_clock_running() {
        let mut app = world();
        app.world.resource_mut::<Sky>().hours_per_second = 0.01;
        for h in Hour::ALL {
            h.set(&mut app.world);
            assert_eq!(Hour::of(&app.world), Some(h));
            assert_eq!(app.world.resource::<Sky>().hours_per_second, 0.01);
        }
    }

    #[test]
    fn rain_comes_in_at_once_and_clear_weather_ends_it() {
        let mut app = world();
        let fall = |app: &App| {
            app.world
                .resource::<engine::world::WeatherState>()
                .precipitation_mm_h
        };
        Air::Rain.set(&mut app.world);
        assert_eq!(Air::of(&app.world), Some(Air::Rain));
        assert!(fall(&app) > 1.0, "{} mm an hour", fall(&app));
        Air::Clear.set(&mut app.world);
        assert_eq!(Air::of(&app.world), Some(Air::Clear));
        assert!(fall(&app) < 0.05, "{} mm an hour", fall(&app));
        assert_eq!(Air::named("storm"), Some(Air::Storm));
        assert_eq!(Air::named("hail"), None);
    }
}
