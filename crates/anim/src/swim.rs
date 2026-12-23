//! Swimming from the movement contract: a person whose [`LocomotionState`] says
//! [`LocomotionMode::Swim`] gets [`SWIM`] raised (and dropped again when it walks out), so the
//! humanoid graph's `swimming` state treads water or swims by `speed`
//! ([`crate::build::humanoid`]'s swimming clips). A body without a locomotion state (one the
//! game moves itself) is put in the water by raising [`SWIM`] directly.

use engine_core::prelude::*;
use engine_world::animation::AnimationParams;
use engine_world::{LocomotionMode, LocomotionState};

use crate::build::humanoid::SWIM;

/// Raise or drop [`SWIM`] from each person's locomotion mode.
pub(crate) fn sense_swim(mut q: Query<(&LocomotionState, &mut AnimationParams)>) {
    for (state, mut params) in &mut q {
        let v = if state.mode == LocomotionMode::Swim {
            1.0
        } else {
            0.0
        };
        if params.get(SWIM) != v {
            params.set(SWIM, v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_swim_mode_puts_the_body_in_the_water_and_walking_takes_it_out() {
        let mut app = engine_core::App::new();
        let mut schedule = Schedule::default();
        schedule.add_systems(sense_swim);
        let e = app
            .world
            .spawn((
                LocomotionState {
                    mode: LocomotionMode::Swim,
                    ..Default::default()
                },
                AnimationParams::default(),
            ))
            .id();
        schedule.run(&mut app.world);
        assert_eq!(app.world.get::<AnimationParams>(e).unwrap().get(SWIM), 1.0);
        app.world.get_mut::<LocomotionState>(e).unwrap().mode = LocomotionMode::Walk;
        schedule.run(&mut app.world);
        assert_eq!(app.world.get::<AnimationParams>(e).unwrap().get(SWIM), 0.0);
    }
}
