//! A beach made this step is where its transform puts it on its first step, not at the
//! world's origin until transforms propagate.
//!
//! Read at the origin for one step (as it was), with the camera already over it, the
//! shallows were laid over the bare ground under the drawn beach, meters deep, and that
//! water then stood on the beach when it arrived: the showcase's cove, filmed from its first
//! frame, was a flood (2026-12-01). A test area at the origin never showed it.

use std::sync::Arc;

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_water::{BeachGround, SharedWater, WaterPlugin};
use engine_world::WorldPlugin;

#[test]
fn a_beach_is_in_place_on_its_first_step() {
    let at = DVec3::new(-330.0, 2.0, 30.0);
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 30.0,
        });
    app.add_plugins((WorldPlugin, WaterPlugin));
    app.update_n(1);
    app.world.spawn((
        Transform::from_translation(at),
        BeachGround {
            half_size: 8.0,
            height: Arc::new(|_, _| 1.5),
        },
    ));
    for step in 0..3 {
        app.update_n(1);
        let shared = app.world.resource::<SharedWater>().clone();
        let state = shared.0.read();
        assert_eq!(state.beaches.len(), 1);
        assert_eq!(state.beaches[0].0, at, "step {step}");
        assert_eq!(
            engine_water::swash::beach_height(&state.beaches, at.x + 3.0, at.z - 3.0),
            Some(at.y + 1.5),
            "step {step}"
        );
    }
}
