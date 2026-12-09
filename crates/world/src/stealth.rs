//! How well a body can be seen: the light falling on it.
//!
//! Whoever can measure light (the game, which sees the sun, the sky through a room's openings
//! and every lamp) writes [`LightOnBody`] on the bodies it cares about; perceivers (NPC AI)
//! scale how fast they make a body out by it. A body without it is lit as the perceiver's own
//! daylight guess says.

use engine_core::prelude::*;

/// Light falling on a body now: illuminance at its chest, lux.
///
/// Written by whoever can measure it (sun and moon with a shadow ray, sky through a room's
/// openings, every light in reach with a line-of-sight ray). Perceivers scale how fast they
/// make the body out by [`LightOnBody::visibility`].
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LightOnBody {
    pub lux: f32,
}

impl LightOnBody {
    /// 0 (moonless dark, 0.1 lx and under) to 1 (100 lx and over: a lamp-lit room or
    /// daylight), on a log scale, as eyes see it.
    pub fn visibility(&self) -> f32 {
        ((self.lux.max(1e-4).log10() + 1.0) / 3.0).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visibility_runs_from_dark_to_a_lit_room_on_a_log_scale() {
        let v = |lux| LightOnBody { lux }.visibility();
        assert_eq!(v(0.0), 0.0);
        assert_eq!(v(0.1), 0.0);
        assert!((v(1.0) - 1.0 / 3.0).abs() < 1e-6);
        assert!((v(10.0) - 2.0 / 3.0).abs() < 1e-6);
        assert_eq!(v(100.0), 1.0);
        assert_eq!(v(100_000.0), 1.0);
        assert_eq!(v(-5.0), 0.0);
    }
}
