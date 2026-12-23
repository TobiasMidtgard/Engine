//! How well a body can be seen and heard: the light falling on it, how far its steps carry.
//!
//! Whoever can measure light (the game, which sees the sun, the sky through a room's openings
//! and every lamp) writes [`LightOnBody`] on the bodies it cares about; perceivers (NPC AI)
//! scale how fast they make a body out by it. A body without it is lit as the perceiver's own
//! daylight guess says.
//!
//! Whoever knows a body's gait, the floor under it, its gear and its skill (the game) writes
//! [`StepNoise`]; footstep writers (animation, movement) put that radius on the step's
//! `NoiseEvent` in place of their own guess. A body without it steps as loud as they guess.
//!
//! A body in a hiding place (a chest, under a bed) carries [`Hidden`], written by the game:
//! perceivers skip it as a focus, and only one who searches that very place finds it.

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

/// How far a body's footsteps carry now, m.
///
/// Written by the game that knows its gait, floor, armour, boots and sneaking skill (and what
/// covers the sound: rain, a crowd). Footstep writers put this radius on their step's
/// `NoiseEvent` in place of their own guess; 0 writes none. Landings, scrapes and impacts keep
/// their own radius.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StepNoise {
    pub radius_m: f32,
}

/// A body in a hiding place (shut in a chest, lying under a bed): those who look can't make it
/// out, and it makes no steps. Only one who looks in that very place (lifts the lid, looks
/// under the bed: the game's searchers) finds it. The game writes it while the body hides and
/// takes it off when it comes out.
///
/// Not saved (it names an entity of the running world); a game that saves a hidden body
/// writes its own record of the hiding place and puts this back on load.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Hidden {
    /// The hiding place: the chest, the bed.
    pub place: Entity,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_names_its_place() {
        let mut w = World::new();
        let chest = w.spawn_empty().id();
        let body = w.spawn(Hidden { place: chest }).id();
        assert_eq!(w.get::<Hidden>(body).map(|h| h.place), Some(chest));
        w.entity_mut(body).remove::<Hidden>();
        assert!(w.get::<Hidden>(body).is_none());
    }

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
