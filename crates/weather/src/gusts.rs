//! Drives the wind's gust fronts ([`engine_world::GustWaves`]): how hard they blow follows the
//! weather, and they travel on with the wind. Grass, trees, cloth and the rain itself read
//! them, so a squall is seen coming across a field or down a street.

use engine_core::prelude::*;
use engine_world::{GustWaves, WeatherState, WindField};

/// Below this wind (m/s at 10 m) the air is too still for fronts to form.
const CALM_M_S: f32 = 1.5;
/// From this wind up the fronts blow at their full share.
const FRESH_M_S: f32 = 7.0;

/// How hard the broad and the fine fronts blow, as shares of the wind they ride on, for a wind
/// of `speed` m/s that is `gustiness` (0..1) gusty in a thunderstorm of strength `storm`
/// (0..1). Nothing in a calm; a steady breeze shows faint cat's-paws; a storm's squalls
/// nearly double the wind as they pass.
pub fn gust_strengths(speed: f32, gustiness: f32, storm: f32) -> (f32, f32) {
    let blowing = ((speed - CALM_M_S) / (FRESH_M_S - CALM_M_S)).clamp(0.0, 1.0);
    let blowing = blowing * blowing * (3.0 - 2.0 * blowing);
    let gusty = gustiness.clamp(0.0, 1.0);
    let storm = storm.clamp(0.0, 1.0);
    (
        blowing * (0.15 + 0.55 * gusty + 0.2 * storm),
        blowing * (0.1 + 0.3 * gusty),
    )
}

/// Sets the fronts' strength from `state` (eased over a few seconds, so a front doesn't jump
/// when the weather is set by hand) and moves them on by `dt` seconds with its wind.
pub fn drive(waves: &mut GustWaves, state: &WeatherState, dt: f32) {
    let flat = Vec3::new(state.wind.x, 0.0, state.wind.z);
    let (broad, fine) = gust_strengths(flat.length(), state.gustiness, state.storm);
    let ease = 1.0 - (-dt.max(0.0) / 4.0).exp();
    waves.broad.strength += (broad - waves.broad.strength) * ease;
    waves.fine.strength += (fine - waves.fine.strength) * ease;
    waves.advance(dt.max(0.0), flat);
}

/// Each step: the fronts follow the weather.
pub(crate) fn gust_system(time: Res<Time>, state: Res<WeatherState>, mut wind: ResMut<WindField>) {
    drive(&mut wind.waves, &state, time.delta_secs());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fronts_blow_with_the_weather_and_travel_downwind() {
        let mut waves = GustWaves::default();
        let calm = WeatherState {
            wind: Vec3::new(0.6, 0.0, 0.2),
            gustiness: 0.9,
            storm: 1.0,
            ..Default::default()
        };
        for _ in 0..600 {
            drive(&mut waves, &calm, 1.0 / 30.0);
        }
        assert!(
            waves.broad.strength < 1e-3 && waves.fine.strength < 1e-3,
            "fronts in a calm: {waves:?}"
        );

        let storm = WeatherState {
            wind: Vec3::new(0.0, 0.0, -13.0),
            gustiness: 0.9,
            storm: 1.0,
            ..Default::default()
        };
        let before = waves.broad.phase;
        drive(&mut waves, &storm, 1.0 / 30.0);
        // 13 m/s over a 60 m wavelength for a thirtieth of a second.
        let moved = (waves.broad.phase - before).rem_euclid(1.0);
        assert!((moved - 13.0 / 60.0 / 30.0).abs() < 1e-4, "{moved}");
        assert!((waves.broad.dir - Vec2::new(0.0, -1.0)).length() < 1e-5);
        for _ in 0..900 {
            drive(&mut waves, &storm, 1.0 / 30.0);
        }
        assert!(waves.broad.strength > 0.8, "{waves:?}");
        assert!(waves.fine.strength > 0.3, "{waves:?}");
        // A squall's front blows well harder than the lull before it.
        let (mut low, mut high) = (f32::MAX, 0.0f32);
        for i in 0..240 {
            let v = waves.value(Vec2::new(0.0, i as f32 * 0.5));
            low = low.min(v);
            high = high.max(v);
        }
        assert!(high - low > 0.5, "fronts {low}..{high}");

        // A light steady breeze: faint fronts only.
        let (broad, fine) = gust_strengths(4.0, 0.3, 0.0);
        assert!(
            broad > 0.05 && broad < 0.25 && fine < 0.15,
            "{broad} {fine}"
        );
    }
}
