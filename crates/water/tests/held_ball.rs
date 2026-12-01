//! A held ball goes where it is carried, falls when it is let go and ends in the ground's
//! water, step by step.
//!
//! Its system puts it in place through a command (it holds no write on `Transform`, so the
//! fixed step's other movers run beside it): every fixed step has to see where the step
//! before left it, or a dropped ball falls at a fraction of its speed.

use std::sync::Arc;

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_water::{BeachGround, HeldMove, HeldWater, WaterPlugin};
use engine_world::WorldPlugin;

const STEP: f64 = 1.0 / 30.0;

#[test]
fn a_ball_is_carried_falls_freely_and_lands() {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: STEP });
    app.add_plugins((WorldPlugin, WaterPlugin));
    app.update_n(1);
    app.world.spawn((
        Transform::default(),
        BeachGround {
            half_size: 8.0,
            height: Arc::new(|_, _| 0.0),
        },
    ));
    let from = DVec3::new(0.0, 20.0, 0.0);
    let to = DVec3::new(2.0, 20.0, 1.0);
    let ball = app
        .world
        .spawn((
            Transform::from_translation(from),
            HeldWater::new(1.0),
            HeldMove {
                from,
                to,
                secs: 0.5,
                age: 0.0,
            },
        ))
        .id();
    let place = |app: &App| app.world.get::<Transform>(ball).map(|t| t.translation);

    // Carried: it arrives, its mover is done with, and it hangs still.
    app.update_n(20);
    let at = place(&app).expect("held");
    assert!((at - to).length() < 1e-6, "carried to {at:?}");
    assert!(app.world.get::<HeldMove>(ball).is_none());

    // Let go: half a second of free fall, each step from where the last one left it.
    app.world
        .get_mut::<HeldWater>(ball)
        .expect("held")
        .drop_with(Vec3::ZERO);
    let mut last = at.y;
    for step in 0..15 {
        app.update_n(1);
        let y = place(&app).expect("falling").y;
        assert!(y < last, "step {step}: {y} after {last}");
        last = y;
    }
    let fell = at.y - last;
    // 0.5 g t² is 1.23 m; stepping the speed first, 1.27 m at 60 steps a second and 1.31 m
    // at 30.
    assert!((1.15..1.4).contains(&fell), "fell {fell} m in 0.5 s");

    // And down: it goes into the ground's water and is gone.
    for _ in 0..120 {
        app.update_n(1);
        if app.world.get::<HeldWater>(ball).is_none() {
            return;
        }
    }
    panic!("still falling at {:?}", place(&app));
}
