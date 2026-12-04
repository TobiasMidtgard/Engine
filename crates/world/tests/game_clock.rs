//! The game clock runs on world time × timescale, jumps on a wait, and says so once.

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_world::clock::{DAY_S, HOUR_S};
use engine_world::*;

fn app(clock: Option<GameClock>) -> App {
    let mut app = App::new();
    app.add_plugins(WorldPlugin);
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    if let Some(c) = clock {
        app.world.insert_resource(c);
    }
    app
}

#[test]
fn a_minute_of_play_at_timescale_30_is_half_an_hour() {
    let mut app = app(Some(GameClock::at(0, 8.0)));
    app.update_n(3600);
    let c = *app.world.resource::<GameClock>();
    assert!((c.hour() - 8.5).abs() < 1e-6, "hour {}", c.hour());
    assert_eq!(c.timescale, 30.0);
}

#[test]
fn waiting_jumps_the_clock_and_says_so_once() {
    let mut app = app(Some(GameClock {
        timescale: 0.0,
        ..GameClock::at(4, 22.0)
    }));
    app.update();
    let mut cursor = MessageCursor::<TimeSkipped>::default();
    let hours = app.world.resource::<GameClock>().hours_until(6.0);
    app.world.write_message(WaitRequest { hours });
    app.update();
    let c = *app.world.resource::<GameClock>();
    assert_eq!(c.day(), 5);
    assert!((c.hour() - 6.0).abs() < 1e-9);
    let skipped: Vec<TimeSkipped> = cursor
        .read(app.world.resource::<Messages<TimeSkipped>>())
        .copied()
        .collect();
    assert_eq!(skipped.len(), 1);
    assert!((skipped[0].hours - 8.0).abs() < 1e-9);
    assert!((skipped[0].to_s - skipped[0].from_s - 8.0 * HOUR_S).abs() < 1e-6);
    app.update();
    assert_eq!(
        cursor
            .read(app.world.resource::<Messages<TimeSkipped>>())
            .count(),
        0
    );
}

#[test]
fn the_api_reads_sets_and_waits() {
    let mut app = app(Some(GameClock::at(0, 8.0)));
    let set = call_api(
        &mut app.world,
        "clock.set",
        serde_json::json!({"day": 3, "hour": 18.5, "timescale": 0}),
    )
    .unwrap();
    assert_eq!(set["day"], 3);
    call_api(
        &mut app.world,
        "clock.wait",
        serde_json::json!({"until": 6.0}),
    )
    .unwrap();
    app.update();
    let c = *app.world.resource::<GameClock>();
    assert!((c.seconds - (4.0 * DAY_S + 6.0 * HOUR_S)).abs() < 1e-6);
    let got = call_api(&mut app.world, "clock.get", serde_json::json!({})).unwrap();
    assert_eq!(got["day"], 4);
}

#[test]
fn without_a_clock_nothing_runs_and_the_api_says_why() {
    let mut app = app(None);
    app.update_n(3);
    assert!(app.world.get_resource::<GameClock>().is_none());
    assert!(call_api(&mut app.world, "clock.get", serde_json::json!({})).is_err());
}
