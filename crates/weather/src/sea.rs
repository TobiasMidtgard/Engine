//! A sea of fog: the fog that fills a valley, a quarry pit or a marsh to a level on a still,
//! damp night and lies there through the dawn, with the hills and the towers standing out of
//! it. Cold air drains to the low ground and pools there like water, so the fog has one level
//! top over a whole basin, not a depth over each spot of ground: where the land rises through
//! that level the fog ends in a shore.
//!
//! Steady rain pools a mist of its own in the same low ground ([`rain_mist_under`]): thinner
//! and lower than a night's fog, a pale floor to a pit that the lamps glow in.
//!
//! This module decides how full the basin round the focus is ([`FogSea`]); the clouds' render
//! feature draws it (`fs_sea` in `cloud_composite.wgsl`) from inside, from the rim and from
//! the air. It is thickest a little under its top and thinner on the ground, as measured
//! radiation fog is, fills through the night, and thins and goes within the first hours of
//! sun.

use engine_core::prelude::*;
use engine_render::DirectionalLight;
use engine_world::{FocusPoints, Ground, WeatherState};

/// World seconds the sea takes to fill most of the way, and to thin once the air stops
/// pooling (measured fog goes within 15 to 30 minutes).
const FILL_S: f32 = 420.0;
const CLEAR_S: f32 = 240.0;
/// The basin is looked at afresh when the focus has moved this share of the reach, and its
/// level follows the new one no faster than this, m/s (a walk up a slope must not drag the
/// fog's top along).
const LOOK_AGAIN_SHARE: f64 = 0.12;
const LEVEL_M_S: f32 = 0.6;
/// The drift of the top's shapes wraps here (`SEA_TILE_M` in render/clouds.rs: the shader's
/// lengths divide it).
const DRIFT_WRAP_M: f32 = 16_384.0;
/// Rings of ground heights round the focus (shares of the reach) and spots on each.
const RINGS: [f64; 6] = [0.05, 0.14, 0.3, 0.5, 0.75, 1.0];
const SPOTS: usize = 16;
/// Relief (m) under which the country is flat and holds no sea (fog on a plain is the
/// weather's own, `WeatherState::fog`), and the least depth of a sea, m.
const FLAT_RELIEF_M: f32 = 8.0;
const LEAST_DEPTH_M: f32 = 6.0;
/// The share of a basin's relief the fog fills (a deeper pool drains over the lowest saddle).
const FILL_SHARE: f32 = 0.55;
/// The rain's mist stands this share of the full sea's depth, and one sees this many times
/// further in it: seen pit mist in rain lies in the bottom 20 to 40 m and hides at 100 to
/// 300 m where a night's fog hides at a stone's throw.
const RAIN_DEPTH_SHARE: f32 = 0.55;
const RAIN_SEES_FURTHER: f32 = 2.4;
/// Rain (mm/h) under which no mist pools and from which it pools fully; and the wind (m/s)
/// that begins to stir a pit out, and that empties it.
const RAIN_MIST_FROM_MM_H: f32 = 1.5;
const RAIN_MIST_FULL_MM_H: f32 = 6.0;
const RAIN_MIST_STIRRED_M_S: f32 = 11.0;
const RAIN_MIST_BLOWN_M_S: f32 = 17.0;
/// Ground within this distance of the focus counts as the walls of a pit, m.
const PIT_WALLS_M: f64 = 400.0;

/// How the sea of fog is laid (`weather.sea`).
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct SeaSettings {
    pub enabled: bool,
    /// Multiplies how full the weather makes it (1 = as the weather has it).
    pub strength: f32,
    /// How full it is, 0..1, set by hand (none: the weather decides).
    pub fill: Option<f32>,
    /// World height of the full sea's top, m (none: found from the ground round the focus).
    pub level_m: Option<f32>,
    /// The full sea's depth under its top, m (none: from the basin's relief).
    pub depth_m: Option<f32>,
    /// How far one sees in its thickest part, m.
    pub visibility_m: f32,
    /// The deepest the weather lets a sea it found itself be, m.
    pub max_depth_m: f32,
    /// How far round the focus the ground is looked at for the basin, m.
    pub reach_m: f32,
    /// How far out the sea is drawn, m.
    pub draw_m: f32,
}

impl Default for SeaSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            strength: 1.0,
            fill: None,
            level_m: None,
            depth_m: None,
            visibility_m: 120.0,
            max_depth_m: 110.0,
            reach_m: 2400.0,
            draw_m: 40_000.0,
        }
    }
}

/// The low ground round a spot: where its floor and its rim lie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Basin {
    /// Where it was looked at from (world x, z).
    pub at: DVec2,
    /// World height of the low ground, m.
    pub floor_m: f32,
    /// How deep the full sea lies in it, m.
    pub depth_m: f32,
    /// How well it is sheltered from the wind, 0..1: how far the ground within a few hundred
    /// meters stands over the floor, as a share of the relief. 0 in a broad valley, whose
    /// near ground is its floor; 1 in a pit or a gorge. The rain's mist pools by this.
    pub sheltered: f32,
}

/// The sea of fog round the focus as it now lies.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct FogSea {
    /// How full the weather asks it to be, 0..1.
    pub asked: f32,
    /// How full it is, 0..1.
    pub fill: f32,
    /// World height of its top now, m.
    pub top_m: f32,
    /// Its depth under the top now, m (0: none).
    pub depth_m: f32,
    /// What its thickest part hides, 1/m.
    pub extinction: f32,
    /// How far the wind has carried the shapes on its top (world x, z; wrapped), m.
    pub drift: Vec2,
    /// How much fog lies between the focus and the sun (or the moon), in optical depths: 0
    /// above the sea. Deep in it the sun is gone and the day is the fog's own even light.
    pub sun_depth: f32,
    /// Set by `weather.advance` and `weather.sea`: the next step takes it straight to where
    /// the weather has it.
    pub settle_now: bool,
    /// The even fog the weather's own preset lays everywhere here (0..1, `Regime::fog`), as
    /// the system last read it: under a fog like that the valley gets no sea on top of it.
    pub even_fog: f32,
    /// How much of the sea is the rain's mist rather than a night's fog, 0..1: it stands
    /// lower and is thinner by this.
    pub rain_share: f32,
    basin: Option<Basin>,
    level: Option<f32>,
}

impl FogSea {
    /// The basin the sea lies in, if the ground has been looked at.
    pub fn basin(&self) -> Option<Basin> {
        self.basin
    }

    /// What the fog hides per meter at world height `y`: none above its top, the most a
    /// quarter of the way down, a little over half of that on the ground.
    pub fn extinction_at(&self, y: f32) -> f32 {
        if self.depth_m <= 0.0 {
            return 0.0;
        }
        self.extinction * profile((self.top_m - y) / self.depth_m)
    }

    /// The world moved under the sea (a floating-origin shift): its level and its basin move
    /// along. On turned axes the basin is looked for afresh.
    pub(crate) fn follow(&mut self, shift: &engine_world::WorldShift) {
        if shift.is_translation_only() {
            let t = shift.translation;
            self.top_m += t.y as f32;
            self.level = self.level.map(|l| l + t.y as f32);
            if let Some(b) = &mut self.basin {
                b.at += DVec2::new(t.x, t.z);
                b.floor_m += t.y as f32;
            }
        } else {
            self.basin = None;
            self.level = None;
            self.settle_now = true;
        }
    }

    /// The share of the sun's direct light that reaches the focus through the fog over it
    /// (1: all of it). The sky's clock dims the sun and the moon by this.
    pub fn sun_through(&self) -> f32 {
        (-self.sun_depth).exp().max(SUN_THROUGH_FLOOR)
    }

    /// How far one sees at world height `y`, m (none: clear of the fog).
    pub fn visibility_at(&self, y: f32) -> Option<f32> {
        let e = self.extinction_at(y);
        (e > 1e-5).then(|| 3.912 / e)
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The fog's density down through it, `u` = depth under the top over the sea's depth: it
/// thins out to nothing in the top fifth (dry air mixes in from above), is thickest just
/// under that and falls to 0.55 on the ground. `sea_profile` in `cloud_composite.wgsl` is the
/// same curve.
pub fn profile(u: f32) -> f32 {
    if u <= 0.0 {
        0.0
    } else if u < 0.2 {
        u / 0.2
    } else if u < 0.35 {
        1.0
    } else if u < 1.0 {
        1.0 - 0.45 * (u - 0.35) / 0.65
    } else {
        0.55
    }
}

/// The profile summed from the top down to `u`: the fog overhead, in sea depths of the
/// thickest fog (`sea_column` in the shaders).
pub(crate) fn column(u: f32) -> f32 {
    if u <= 0.0 {
        0.0
    } else if u < 0.2 {
        u * u * 2.5
    } else if u < 0.35 {
        u - 0.1
    } else if u < 1.0 {
        let v = u - 0.35;
        0.25 + v - (0.45 / 1.3) * v * v
    } else {
        0.75375 + 0.55 * (u - 1.0)
    }
}

/// The least of the sun the fog over the focus lets through as direct light.
pub(crate) const SUN_THROUGH_FLOOR: f32 = 0.002;

/// 0..1 how full the weather makes the sea under a sun that stands `sun_height` high (the
/// sine of its elevation) and lights the ground with `sun_lux`.
pub fn sea_under(state: &WeatherState, sun_height: f32, sun_lux: f32) -> f32 {
    // Mist lies on water and in hollows on many a night (mist.rs); a whole valley fills only
    // when the air is at its stillest and all but saturated.
    let soaked = smooth(0.9, 0.97, state.humidity);
    smooth(
        0.3,
        0.85,
        soaked * crate::mist::pooling_air(state, sun_height, sun_lux),
    )
}

/// 0..1 how much mist steady rain pools in sheltered low ground. Rain that falls through the
/// air of a pit or a gorge cools and soaks it, and what the wind over the rim cannot reach
/// lies in the bottom as a thin pale pool. A gale stirs it out, and snow makes none.
pub fn rain_mist_under(state: &WeatherState) -> f32 {
    if state.precipitation_kind != engine_world::PrecipitationKind::Rain {
        return 0.0;
    }
    let wind = Vec2::new(state.wind.x, state.wind.z).length();
    smooth(
        RAIN_MIST_FROM_MM_H,
        RAIN_MIST_FULL_MM_H,
        state.precipitation_mm_h,
    ) * (1.0 - smooth(RAIN_MIST_STIRRED_M_S, RAIN_MIST_BLOWN_M_S, wind))
}

/// The basin round `at`: the ground's heights on rings out to `reach_m`. The floor is where
/// the lowest tenth of them lie, the rim where seven in ten do. None on flat country.
pub fn basin_at(ground: &Ground, at: DVec3, reach_m: f32, max_depth_m: f32) -> Option<Basin> {
    let mut heights = Vec::with_capacity(RINGS.len() * SPOTS + 1);
    let mut near = Vec::with_capacity(2 * SPOTS);
    if let Some(h) = ground.height(at) {
        heights.push(h as f32);
    }
    for (ring, share) in RINGS.iter().enumerate() {
        let r = share * reach_m as f64;
        for spot in 0..SPOTS {
            let a = (spot as f64 + 0.5 * (ring % 2) as f64) / SPOTS as f64 * std::f64::consts::TAU;
            let p = at + DVec3::new(a.cos() * r, 0.0, a.sin() * r);
            if let Some(h) = ground.height(p) {
                heights.push(h as f32);
                if r > 60.0 && r <= PIT_WALLS_M {
                    near.push(h as f32);
                }
            }
        }
    }
    if heights.len() < SPOTS {
        return None;
    }
    heights.sort_by(f32::total_cmp);
    let pick = |share: f32| heights[((heights.len() - 1) as f32 * share) as usize];
    let floor = pick(0.1);
    let relief = pick(0.7) - floor;
    if relief < FLAT_RELIEF_M {
        return None;
    }
    let depth = (relief * FILL_SHARE).clamp(LEAST_DEPTH_M, max_depth_m.max(LEAST_DEPTH_M));
    // A pit's walls stand close: the further ring of the ground near by is well up.
    near.sort_by(f32::total_cmp);
    let sheltered = if near.len() >= SPOTS {
        let walls = near[(near.len() - 1) * 6 / 10];
        smooth(0.25, 0.6, (walls - floor) / relief)
    } else {
        0.0
    };
    Some(Basin {
        at: DVec2::new(at.x, at.z),
        floor_m: floor,
        depth_m: depth,
        sheltered,
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sea_system(
    time: Res<Time>,
    settings: Res<SeaSettings>,
    state: Res<WeatherState>,
    focus: Res<FocusPoints>,
    ground: Option<Res<Ground>>,
    sim: Option<Res<crate::sim::WeatherSim>>,
    mut sea: ResMut<FogSea>,
    lights: Query<(&GlobalTransform, &DirectionalLight)>,
) {
    sea.even_fog = sim.map_or(0.0, |sim| sim.local_regime.fog);
    // The sun as the scene has it: its brightest directional light (light runs along −Z).
    let sun = lights
        .iter()
        .max_by(|a, b| a.1.illuminance.total_cmp(&b.1.illuminance))
        .map(|(at, light)| ((at.rotation() * Vec3::Z).y, light.illuminance));
    // Less the dimming the sea itself gave it (sky.rs), or a sea would keep itself in the dark.
    let sun = sun.map(|(height, lux)| (height, lux / sea.sun_through()));
    step(
        time.delta_secs(),
        sun,
        &settings,
        &state,
        focus.primary(),
        ground.as_deref(),
        &mut sea,
    );
}

/// One frame of `dt` world seconds (none: the sea settles at once).
pub(crate) fn step(
    dt: f32,
    sun: Option<(f32, f32)>,
    settings: &SeaSettings,
    state: &WeatherState,
    focus: DVec3,
    ground: Option<&Ground>,
    sea: &mut FogSea,
) {
    let settle = sea.settle_now || dt <= 0.0;
    sea.settle_now = false;
    let (sun_height, sun_lux) = sun.unwrap_or((state.sun_direction.y, 100_000.0));
    // Where the weather has laid its own thick fog over everything (the fog preset, a
    // blizzard's white-out) the low ground has its fog already: a sea in it doubled it.
    let no_fog_yet = 1.0 - smooth(0.3, 0.7, sea.even_fog);
    let night = sea_under(state, sun_height, sun_lux) * no_fog_yet;
    let rain_air = rain_mist_under(state) * no_fog_yet;

    // Where the basin lies. Looked at only while there is, or may be, fog in it.
    let wanted = settings.enabled
        && (settings.fill.is_some_and(|fill| fill > 0.0)
            || (settings.strength > 0.0 && night.max(rain_air) > 0.0));
    let reach = settings.reach_m.clamp(200.0, 20_000.0);
    if wanted || sea.fill > 0.0 {
        let here = DVec2::new(focus.x, focus.z);
        let stale = sea
            .basin
            .is_none_or(|b| b.at.distance(here) > reach as f64 * LOOK_AGAIN_SHARE);
        if (stale || settle)
            && let Some(ground) = ground
        {
            sea.basin = basin_at(ground, focus, reach, settings.max_depth_m).or(sea.basin);
        }
    }
    // The rain's mist needs shelter from the wind over the rim: a pit or a gorge, or a
    // place the game has given a level because it knows one. In a broad valley the rain's
    // own haze is all there is.
    let shelter = if settings.level_m.is_some() {
        1.0
    } else {
        sea.basin.map_or(0.0, |b| b.sheltered)
    };
    let rain = rain_air * shelter;
    sea.asked = night.max(rain);
    // Whose fog it is. Kept while nothing is asked for (the rain's mist goes as what it was),
    // and never the rain's when the fill is set by hand.
    let rain_share = if settings.fill.is_some() {
        Some(0.0)
    } else if sea.asked > 1e-3 {
        Some(((rain - night) / sea.asked).clamp(0.0, 1.0))
    } else {
        None
    };
    if let Some(share) = rain_share {
        if settle {
            sea.rain_share = share;
        } else {
            sea.rain_share += (share - sea.rain_share) * (1.0 - (-dt / CLEAR_S).exp());
        }
    }
    let target = if settings.enabled {
        settings
            .fill
            .unwrap_or(sea.asked * settings.strength)
            .clamp(0.0, 1.0)
    } else {
        0.0
    };
    if settle {
        sea.fill = target;
    } else {
        let rate = if target > sea.fill { FILL_S } else { CLEAR_S };
        sea.fill += (target - sea.fill) * (1.0 - (-dt / rate).exp());
        if (target - sea.fill).abs() < 1e-3 {
            sea.fill = target;
        }
    }

    let found = sea.basin;
    let depth_whole = settings
        .depth_m
        .or(found.map(|b| b.depth_m))
        .unwrap_or(60.0)
        .clamp(2.0, 2000.0);
    // The rain's mist stands lower over the same floor.
    let depth_full = depth_whole * (1.0 + (RAIN_DEPTH_SHARE - 1.0) * sea.rain_share);
    let level_full = settings
        .level_m
        .map(|level| level - (depth_whole - depth_full))
        .or(found.map(|b| b.floor_m + depth_full));
    let Some(level_full) = level_full else {
        // No ground to find the low country on and no level given: no sea.
        sea.depth_m = 0.0;
        sea.extinction = 0.0;
        sea.sun_depth = 0.0;
        return;
    };
    // The level follows a new basin slowly; a level set by hand is taken at once.
    let level = match sea.level {
        Some(was) if !settle && settings.level_m.is_none() => {
            was + (level_full - was).clamp(-LEVEL_M_S * dt, LEVEL_M_S * dt)
        }
        _ => level_full,
    };
    sea.level = Some(level);
    // It fills from the floor up: a thin sheet first, the whole depth when full. As it goes
    // it thins all through rather than sinking back.
    let stands = 0.35 + 0.65 * smooth(0.0, 0.7, sea.fill);
    sea.depth_m = if sea.fill > 0.0 {
        depth_full * stands
    } else {
        0.0
    };
    sea.top_m = level - depth_full * (1.0 - stands);
    let sees = settings.visibility_m.max(5.0) * (1.0 + (RAIN_SEES_FURTHER - 1.0) * sea.rain_share);
    sea.extinction = 3.912 / sees * smooth(0.0, 0.6, sea.fill);
    // The fog between the focus and the sun: what lies overhead, along the light's slant.
    sea.sun_depth = if sea.depth_m > 0.0 {
        let u = (sea.top_m - focus.y as f32) / sea.depth_m;
        sea.extinction * sea.depth_m * column(u.min(1.0)) / sun_height.max(0.06)
    } else {
        0.0
    };
    // The shapes on its top drift with what little wind there is.
    if !settle {
        let wind = Vec2::new(state.wind.x, state.wind.z) * 0.6;
        let d = sea.drift + wind * dt;
        sea.drift = Vec2::new(d.x.rem_euclid(DRIFT_WRAP_M), d.y.rem_euclid(DRIFT_WRAP_M));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn still_damp_night() -> WeatherState {
        WeatherState {
            wind: Vec3::new(0.6, 0.0, 0.2),
            humidity: 0.97,
            cloud_cover: 0.1,
            precipitation_mm_h: 0.0,
            sun_direction: Vec3::new(0.3, -0.2, 0.9).normalize(),
            ..Default::default()
        }
    }

    #[test]
    fn a_still_damp_night_fills_the_sea_and_the_day_clears_it() {
        let night = still_damp_night();
        assert!(sea_under(&night, -0.2, 0.0) > 0.9);
        // A fresh wind keeps the air from pooling; so does dry air; so does the high sun.
        let mut windy = night.clone();
        windy.wind = Vec3::new(8.0, 0.0, 0.0);
        assert_eq!(sea_under(&windy, -0.2, 0.0), 0.0);
        let mut dry = night.clone();
        dry.humidity = 0.4;
        assert_eq!(sea_under(&dry, -0.2, 0.0), 0.0);
        // Air damp enough for mist in the hollows is not yet damp enough for a sea.
        let mut misty = night.clone();
        misty.humidity = 0.86;
        assert_eq!(sea_under(&misty, -0.2, 0.0), 0.0);
        assert!(sea_under(&night, 0.6, 90_000.0) < 0.05);
        // Just after sunrise it still lies.
        assert!(sea_under(&night, 0.06, 20_000.0) > 0.9);
    }

    fn steady_rain() -> WeatherState {
        WeatherState {
            wind: Vec3::new(6.0, 0.0, 3.0),
            humidity: 0.95,
            cloud_cover: 0.97,
            precipitation_mm_h: 6.0,
            precipitation_kind: engine_world::PrecipitationKind::Rain,
            sun_direction: Vec3::new(0.3, 0.5, 0.8).normalize(),
            ..Default::default()
        }
    }

    #[test]
    fn steady_rain_pools_a_mist_and_a_gale_or_snow_does_not() {
        let rain = steady_rain();
        assert!(rain_mist_under(&rain) > 0.95);
        // By day too, where a night's fog needs the dark: the night's rule asks for nothing.
        assert_eq!(sea_under(&rain, 0.5, 40_000.0), 0.0);
        let mut drizzle = rain.clone();
        drizzle.precipitation_mm_h = 1.0;
        assert_eq!(rain_mist_under(&drizzle), 0.0);
        let mut gale = rain.clone();
        gale.wind = Vec3::new(18.0, 0.0, 0.0);
        assert_eq!(rain_mist_under(&gale), 0.0);
        let mut snow = rain.clone();
        snow.precipitation_kind = engine_world::PrecipitationKind::Snow;
        assert_eq!(rain_mist_under(&snow), 0.0);
    }

    #[test]
    fn the_rains_mist_stands_lower_and_thinner_than_a_nights_fog_over_the_same_floor() {
        let settings = SeaSettings {
            level_m: Some(140.0),
            depth_m: Some(80.0),
            ..Default::default()
        };
        let mut night = FogSea::default();
        step(
            0.0,
            Some((-0.2, 0.0)),
            &settings,
            &still_damp_night(),
            DVec3::ZERO,
            None,
            &mut night,
        );
        let mut rain = FogSea::default();
        step(
            0.0,
            Some((0.5, 40_000.0)),
            &settings,
            &steady_rain(),
            DVec3::ZERO,
            None,
            &mut rain,
        );
        assert!(night.fill > 0.9 && rain.fill > 0.9, "{night:?} {rain:?}");
        assert_eq!(night.rain_share, 0.0);
        assert!(rain.rain_share > 0.99);
        // The same floor (60 m), the top lower, and one sees more than twice as far.
        assert!((night.top_m - night.depth_m - 60.0).abs() < 0.01);
        assert!((rain.top_m - rain.depth_m - 60.0).abs() < 0.01);
        assert!((rain.depth_m - 80.0 * RAIN_DEPTH_SHARE).abs() < 0.01);
        let far = rain.visibility_at(rain.top_m - 0.3 * rain.depth_m).unwrap();
        let near = night
            .visibility_at(night.top_m - 0.3 * night.depth_m)
            .unwrap();
        assert!(
            (far / near - RAIN_SEES_FURTHER).abs() < 0.01,
            "{far} {near}"
        );

        // When the rain stops the mist goes as what it was: it does not swell into a night's
        // fog on its way out.
        let mut dry = steady_rain();
        dry.precipitation_mm_h = 0.0;
        dry.precipitation_kind = engine_world::PrecipitationKind::None;
        for _ in 0..60 {
            step(
                1.0,
                Some((0.5, 40_000.0)),
                &settings,
                &dry,
                DVec3::ZERO,
                None,
                &mut rain,
            );
        }
        assert!(rain.fill < 0.85 && rain.fill > 0.5);
        assert!(rain.rain_share > 0.99);
        // A fill set by hand is the whole sea, rain or not.
        let by_hand = SeaSettings {
            fill: Some(1.0),
            ..settings
        };
        let mut sea = FogSea::default();
        step(
            0.0,
            Some((0.5, 40_000.0)),
            &by_hand,
            &steady_rain(),
            DVec3::ZERO,
            None,
            &mut sea,
        );
        assert_eq!(sea.rain_share, 0.0);
        assert!((sea.depth_m - 80.0).abs() < 0.01);
    }

    #[test]
    fn under_the_weathers_own_thick_fog_no_sea_is_asked_for() {
        let settings = SeaSettings {
            level_m: Some(140.0),
            depth_m: Some(80.0),
            ..Default::default()
        };
        let mut sea = FogSea::default();
        let night = Some((-0.2, 0.0));
        step(
            0.0,
            night,
            &settings,
            &still_damp_night(),
            DVec3::ZERO,
            None,
            &mut sea,
        );
        assert!(sea.asked > 0.9 && sea.fill > 0.9, "asked {}", sea.asked);
        // The fog preset's even fog: the sea drains away, a light haze leaves it be.
        sea.even_fog = 0.85;
        step(
            0.0,
            night,
            &settings,
            &still_damp_night(),
            DVec3::ZERO,
            None,
            &mut sea,
        );
        assert_eq!(sea.asked, 0.0);
        assert_eq!(sea.depth_m, 0.0);
        sea.even_fog = 0.1;
        step(
            0.0,
            night,
            &settings,
            &still_damp_night(),
            DVec3::ZERO,
            None,
            &mut sea,
        );
        assert!(sea.asked > 0.9 && sea.depth_m > 70.0);
    }

    #[test]
    fn the_sea_has_one_level_top_and_is_thickest_under_it() {
        let settings = SeaSettings {
            level_m: Some(140.0),
            depth_m: Some(80.0),
            ..Default::default()
        };
        let mut sea = FogSea::default();
        step(
            0.0,
            Some((-0.2, 0.0)),
            &settings,
            &still_damp_night(),
            DVec3::ZERO,
            None,
            &mut sea,
        );
        assert!((sea.top_m - 140.0).abs() < 0.5, "top {}", sea.top_m);
        assert!((sea.depth_m - 80.0).abs() < 0.5);
        // Clear above the top, thickest a quarter down, thinner on the ground, about 120 m of
        // sight in the thick of it.
        assert_eq!(sea.extinction_at(150.0), 0.0);
        assert!(sea.visibility_at(150.0).is_none());
        let thick = sea.extinction_at(140.0 - 22.0);
        assert!(sea.extinction_at(138.0) < 0.2 * thick);
        assert!(sea.extinction_at(62.0) < 0.6 * thick && sea.extinction_at(62.0) > 0.5 * thick);
        let sight = sea.visibility_at(118.0).unwrap();
        assert!((sight - 120.0).abs() < 2.0, "sight {sight}");
    }

    #[test]
    fn the_sea_fills_slowly_and_clears_within_the_hour() {
        let settings = SeaSettings {
            level_m: Some(100.0),
            depth_m: Some(60.0),
            ..Default::default()
        };
        let night = still_damp_night();
        let mut sea = FogSea::default();
        // A minute in there is little of it; after half an hour it is nearly full.
        for _ in 0..60 {
            step(
                1.0,
                Some((-0.2, 0.0)),
                &settings,
                &night,
                DVec3::ZERO,
                None,
                &mut sea,
            );
        }
        assert!(sea.fill > 0.05 && sea.fill < 0.25, "fill {}", sea.fill);
        for _ in 0..1800 {
            step(
                1.0,
                Some((-0.2, 0.0)),
                &settings,
                &night,
                DVec3::ZERO,
                None,
                &mut sea,
            );
        }
        assert!(sea.fill > 0.95);
        let full_top = sea.top_m;
        // The sun climbs: within twenty minutes it is all but gone, and it thinned where it
        // lay rather than sinking (its top is no lower than half way down).
        for _ in 0..1200 {
            step(
                1.0,
                Some((0.7, 100_000.0)),
                &settings,
                &night,
                DVec3::ZERO,
                None,
                &mut sea,
            );
        }
        assert!(sea.fill < 0.02, "fill {}", sea.fill);
        assert!(sea.extinction < 0.002);
        assert!(sea.top_m > full_top - 0.65 * 60.0 - 0.5);
    }

    /// A round valley 120 m deep and 1.5 km across its floor, in a plateau at 300 m.
    struct Valley;
    impl engine_world::GroundQuery for Valley {
        fn sample(&self, p: DVec3) -> Option<engine_world::GroundSample> {
            let r = (p.x * p.x + p.z * p.z).sqrt();
            let rise = ((r - 750.0) / 900.0).clamp(0.0, 1.0);
            Some(engine_world::GroundSample {
                height: 180.0 + 120.0 * rise * rise * (3.0 - 2.0 * rise),
                normal: Vec3::Y,
                surface: engine_world::SurfaceId(3),
            })
        }
    }

    /// A quarry pit 100 m deep and 240 m across its floor, in a plateau at 300 m.
    struct Pit;
    impl engine_world::GroundQuery for Pit {
        fn sample(&self, p: DVec3) -> Option<engine_world::GroundSample> {
            let r = (p.x * p.x + p.z * p.z).sqrt();
            let rise = ((r - 120.0) / 120.0).clamp(0.0, 1.0);
            Some(engine_world::GroundSample {
                height: 200.0 + 100.0 * rise,
                normal: Vec3::Y,
                surface: engine_world::SurfaceId(3),
            })
        }
    }

    #[test]
    fn the_rains_mist_pools_in_a_pit_and_not_in_a_broad_valley() {
        let pit = Ground(std::sync::Arc::new(Pit));
        let valley = Ground(std::sync::Arc::new(Valley));
        let floor = DVec3::new(20.0, 200.0, -10.0);
        let in_pit = basin_at(&pit, floor, 2400.0, 110.0).unwrap();
        assert!(in_pit.sheltered > 0.95, "{in_pit:?}");
        let in_valley = basin_at(&valley, DVec3::new(100.0, 180.0, -50.0), 2400.0, 110.0).unwrap();
        assert_eq!(in_valley.sheltered, 0.0, "{in_valley:?}");

        let settings = SeaSettings::default();
        let day = Some((0.5, 40_000.0));
        let mut sea = FogSea::default();
        step(
            0.0,
            day,
            &settings,
            &steady_rain(),
            floor,
            Some(&pit),
            &mut sea,
        );
        assert!(sea.fill > 0.9 && sea.rain_share > 0.99, "{sea:?}");
        assert!(sea.depth_m > 20.0 && sea.depth_m < 40.0, "{sea:?}");
        let mut sea = FogSea::default();
        step(
            0.0,
            day,
            &settings,
            &steady_rain(),
            DVec3::new(100.0, 180.0, -50.0),
            Some(&valley),
            &mut sea,
        );
        assert_eq!(sea.fill, 0.0, "{sea:?}");
        // A still night fills the valley as before.
        step(
            0.0,
            Some((-0.2, 0.0)),
            &settings,
            &still_damp_night(),
            DVec3::new(100.0, 180.0, -50.0),
            Some(&valley),
            &mut sea,
        );
        assert!(sea.fill > 0.9 && sea.rain_share == 0.0, "{sea:?}");
    }

    #[test]
    fn the_sea_finds_the_valley_and_leaves_flat_country_alone() {
        let ground = Ground(std::sync::Arc::new(Valley));
        let floor = DVec3::new(100.0, 180.0, -50.0);
        let basin = basin_at(&ground, floor, 2400.0, 110.0).unwrap();
        assert!((basin.floor_m - 180.0).abs() < 2.0, "{basin:?}");
        // It fills a little over half of the relief: the rim stands clear.
        assert!(basin.depth_m > 50.0 && basin.depth_m < 75.0, "{basin:?}");
        assert!(basin_at(&Ground::default(), floor, 2400.0, 110.0).is_none());

        let mut sea = FogSea::default();
        let night = still_damp_night();
        let settings = SeaSettings::default();
        step(
            0.0,
            Some((-0.2, 0.0)),
            &settings,
            &night,
            floor,
            Some(&ground),
            &mut sea,
        );
        assert!(sea.fill > 0.9);
        assert!((sea.top_m - (basin.floor_m + basin.depth_m)).abs() < 0.5);
        assert!(sea.visibility_at(190.0).is_some_and(|v| v < 250.0));
        assert!(sea.visibility_at(295.0).is_none());
        // Night: no sun to hide. By day the fog over the valley floor hides it; on the rim
        // nothing does.
        step(
            0.0,
            Some((0.2, 30_000.0)),
            &SeaSettings {
                fill: Some(1.0),
                ..settings
            },
            &night,
            floor,
            Some(&ground),
            &mut sea,
        );
        assert!(sea.sun_through() < 0.01, "{}", sea.sun_through());
        let rim = DVec3::new(2000.0, 300.0, 0.0);
        let mut up = sea;
        step(
            1.0,
            Some((0.2, 30_000.0)),
            &SeaSettings {
                fill: Some(1.0),
                ..settings
            },
            &night,
            rim,
            Some(&ground),
            &mut up,
        );
        assert_eq!(up.sun_through(), 1.0);
        // Walking up out of it the sun comes back by degrees.
        let mut half = sea;
        let near_top = DVec3::new(900.0, (sea.top_m - 0.1 * sea.depth_m) as f64, 0.0);
        step(
            1.0,
            Some((0.2, 30_000.0)),
            &SeaSettings {
                fill: Some(1.0),
                ..settings
            },
            &night,
            near_top,
            Some(&ground),
            &mut half,
        );
        assert!(
            half.sun_through() > 0.5 && half.sun_through() < 1.0,
            "{}",
            half.sun_through()
        );
    }

    #[test]
    fn the_sea_keeps_its_level_over_the_ground_when_the_world_shifts() {
        let ground = Ground(std::sync::Arc::new(Valley));
        let floor = DVec3::new(100.0, 180.0, -50.0);
        let mut sea = FogSea::default();
        step(
            0.0,
            Some((-0.2, 0.0)),
            &SeaSettings::default(),
            &still_damp_night(),
            floor,
            Some(&ground),
            &mut sea,
        );
        let (top, basin) = (sea.top_m, sea.basin().unwrap());
        sea.follow(&engine_world::WorldShift::translate(DVec3::new(
            -4000.0, 25.0, 300.0,
        )));
        assert!((sea.top_m - (top + 25.0)).abs() < 1e-3);
        let moved = sea.basin().unwrap();
        assert!((moved.floor_m - (basin.floor_m + 25.0)).abs() < 1e-3);
        assert!((moved.at - (basin.at + DVec2::new(-4000.0, 300.0))).length() < 1e-6);
    }

    #[test]
    fn switched_off_or_with_no_ground_there_is_no_sea() {
        let night = still_damp_night();
        let mut sea = FogSea::default();
        step(
            0.0,
            Some((-0.2, 0.0)),
            &SeaSettings::default(),
            &night,
            DVec3::ZERO,
            None,
            &mut sea,
        );
        assert_eq!(sea.depth_m, 0.0);
        assert_eq!(sea.extinction_at(0.0), 0.0);
        let off = SeaSettings {
            enabled: false,
            level_m: Some(50.0),
            ..Default::default()
        };
        step(
            0.0,
            Some((-0.2, 0.0)),
            &off,
            &night,
            DVec3::ZERO,
            None,
            &mut sea,
        );
        assert_eq!(sea.fill, 0.0);
        assert_eq!(sea.extinction_at(10.0), 0.0);
    }
}
