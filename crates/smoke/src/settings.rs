//! Smoke tuning.

use engine_core::prelude::*;

use engine_core::math::smoothstep;
use engine_world::WeatherState;

use crate::domain::StepParams;

/// Smoke tuning, live through the AI bridge (`smoke.*`, or set the resource).
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmokeSettings {
    pub enabled: bool,
    /// Simulation steps per second of world time.
    pub sim_hz: f32,
    /// Multiplier on physical buoyancy (hot smoke rising).
    pub buoyancy: f32,
    /// Downward pull per kg/m³ of smoke, m/s².
    pub weight: f32,
    /// How fast smoke takes up the wind, 1/s.
    pub wind_coupling: f32,
    /// Share of the wind coupling on vertical motion.
    pub vertical_coupling: f32,
    /// Swirl (vorticity confinement), 0 = smooth.
    pub vorticity: f32,
    /// Pressure solver iterations (more = rounder, costlier flow).
    pub iterations: u32,
    /// Seconds for smoke to thin to 1/e by itself.
    pub dissipation_secs: f32,
    /// Seconds for hot smoke to cool to 1/e.
    pub cool_secs: f32,
    /// Mixing too small for the voxels, m²/s: softer, wider clouds.
    pub diffusion_m2_s: f32,
    /// Eddies in the wind as a share of its speed (0 = a perfectly steady wind): plumes
    /// meander, puff and widen as they drift instead of streaming off in a straight tube.
    /// Of air mixed by the sun or the wind; still air at night has fewer
    /// ([`stable_air`]).
    pub turbulence: f32,
    /// Second-order (MacCormack) smoke transport: plumes stay thin and dense as they drift
    /// instead of smearing out ([`StepParams::sharp`]).
    pub sharp_advection: bool,
    /// Light blocked per kg of smoke, m²/kg (soot ≈ 8 700, grenade smoke ≈ 3 000).
    pub extinction_m2_kg: f32,
    /// Voxel size of volumes created around smoke released outside any `SmokeVolume`, m.
    pub auto_cell_m: f32,
    /// Size of those volumes, m (x, y, z).
    pub auto_size_m: [f32; 3],
    /// Smoke let out through an opening narrower than this (radius, m: a chimney) gets a
    /// volume of cells half as big, half the size: a chimney's plume is a ribbon a few
    /// voxels wide, not a string of meter-sized puffs. 0 turns it off.
    pub fine_below_radius_m: f32,
    /// Most smoke volumes at once.
    pub max_volumes: u32,
    /// Volumes farther than this from every focus point (or camera) pause.
    pub sim_radius_m: f32,
    /// How much of the smoke a bullet clears along its path (0..1).
    pub bullet_clear: f32,
    /// Radius of the clear tunnel a bullet leaves, m.
    pub tunnel_radius_m: f32,
    /// Seconds the sharp tunnel stays visible while the smoke refills it.
    pub tunnel_secs: f32,
    /// Fine billowing detail added when drawing (0 = smooth voxels).
    pub detail: f32,
    /// Most raymarch steps per pixel.
    pub max_steps: u32,
    /// Let the raymarch skip the parts of a box with no smoke in them, a brick of voxels at a
    /// time (the picture is the same; off only to time what it saves).
    pub skip_empty: bool,
    /// March the smoke at half the screen's resolution in each direction (a quarter of the
    /// rays) and lay it over the scene with a depth-aware upsample. Softer smoke edges and
    /// grain for about a quarter of the cost; off until judged from pictures.
    pub half_res: bool,
    /// Step volumes on a background task (where there is one): the frame never waits for a
    /// big plume's step; what you see is one step behind, and a step that isn't done in time
    /// is owed to the next.
    pub background: bool,
}

impl Default for SmokeSettings {
    fn default() -> Self {
        let p = StepParams::default();
        Self {
            enabled: true,
            sim_hz: 20.0,
            buoyancy: p.buoyancy,
            weight: p.weight,
            wind_coupling: p.wind_coupling,
            vertical_coupling: p.vertical_coupling,
            vorticity: p.vorticity,
            iterations: p.iterations,
            dissipation_secs: p.dissipation_secs,
            cool_secs: p.cool_secs,
            diffusion_m2_s: p.diffusion_m2_s,
            turbulence: 0.3,
            sharp_advection: p.sharp,
            extinction_m2_kg: 3000.0,
            auto_cell_m: 1.0,
            auto_size_m: [48.0, 40.0, 48.0],
            fine_below_radius_m: 0.3,
            max_volumes: 8,
            sim_radius_m: 1500.0,
            bullet_clear: 0.99,
            tunnel_radius_m: 0.18,
            tunnel_secs: 1.6,
            detail: 1.0,
            max_steps: 160,
            skip_empty: true,
            half_res: std::env::var("ENGINE_SMOKE_HALF").is_ok_and(|v| v == "1"),
            background: true,
        }
    }
}

/// How stable the air near the ground is: 0 where the sun or a wind mixes it (Pasquill
/// classes A to D), 1 on a clear night with little wind (class F), about ½ under cloud
/// (class E), after Turner's table (sun below the horizon; wind at 10 m; ≥ 4/8 cloud is
/// cloudy). In stable air a chimney's plume spreads about half as wide across the wind as
/// in neutral air and a quarter as deep (Briggs' rural σy = 0.04x against 0.08x, σz =
/// 0.016x against 0.06x), so a still evening's chimney trails a long thin ribbon.
pub fn stable_air(weather: &WeatherState) -> f32 {
    let night = 1.0 - smoothstep(-0.02, 0.08, weather.sun_direction.y);
    let clear = 1.0 - smoothstep(0.35, 0.55, weather.cloud_cover);
    // Classes F/E below about 3 m/s, E/D to 5, D above.
    let wind = weather.wind.length();
    let still = 1.0 - smoothstep(2.5, 5.5, wind);
    let calm = 1.0 - smoothstep(2.0, 3.5, wind);
    night * (calm * (0.5 + 0.5 * clear) + (still - calm) * 0.5 * clear)
}

impl SmokeSettings {
    /// These settings in `weather`: eddies and sub-grid mixing damped in stable air
    /// ([`stable_air`]). The wind's swing (σθ) is about 12° in the mixed air of a fair day
    /// (class C, which `turbulence` is tuned for) and 2° in class F (EPA's meteorological
    /// monitoring guidance): in F the eddies fall to a fifth and the mixing to a tenth, and
    /// smoke is drawn with a third of the billows: a still evening's chimney smoke trails
    /// off as a smooth ribbon (the billows eroded a thin plume into a string of puffs).
    pub fn in_weather(&self, weather: &WeatherState) -> Self {
        let s = stable_air(weather);
        Self {
            turbulence: self.turbulence * (1.0 - 0.8 * s),
            diffusion_m2_s: self.diffusion_m2_s * (1.0 - 0.9 * s),
            detail: self.detail * (1.0 - 0.65 * s),
            ..self.clone()
        }
    }

    pub fn step_params(&self, dt: f32, ambient_c: f32) -> StepParams {
        StepParams {
            dt,
            ambient_c,
            buoyancy: self.buoyancy,
            weight: self.weight,
            wind_coupling: self.wind_coupling,
            vertical_coupling: self.vertical_coupling,
            vorticity: self.vorticity,
            iterations: self.iterations.clamp(1, 100),
            dissipation_secs: self.dissipation_secs,
            cool_secs: self.cool_secs,
            diffusion_m2_s: self.diffusion_m2_s.max(0.0),
            sharp: self.sharp_advection,
        }
    }
}

#[cfg(test)]
mod stability_tests {
    use super::*;
    use engine_core::math::Vec3;

    fn weather(sun_y: f32, cloud: f32, wind: f32) -> WeatherState {
        WeatherState {
            sun_direction: Vec3::new(0.0, sun_y, 1.0).normalize(),
            cloud_cover: cloud,
            wind: Vec3::new(wind, 0.0, 0.0),
            ..Default::default()
        }
    }

    #[test]
    fn a_clear_still_night_is_stable_and_a_sunny_or_windy_one_is_not() {
        assert!(stable_air(&weather(-0.2, 0.1, 1.0)) > 0.95, "class F");
        let e = stable_air(&weather(-0.2, 0.9, 1.0));
        assert!((e - 0.5).abs() < 0.05, "class E under cloud: {e}");
        assert!(stable_air(&weather(-0.2, 0.1, 4.0)) < 0.6, "E toward D");
        assert_eq!(stable_air(&weather(-0.2, 0.1, 7.0)), 0.0, "D in a wind");
        assert_eq!(
            stable_air(&weather(0.6, 0.1, 1.0)),
            0.0,
            "the sun mixes the air"
        );
        let s = SmokeSettings::default();
        let night = s.in_weather(&weather(-0.2, 0.1, 1.0));
        assert!(night.turbulence < s.turbulence * 0.25);
        assert!(night.diffusion_m2_s < s.diffusion_m2_s * 0.15);
        assert!(night.detail < s.detail * 0.4, "smooth ribbons in still air");
        assert_eq!(s.in_weather(&weather(0.6, 0.5, 3.0)), s);
    }
}
