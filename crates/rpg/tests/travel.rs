//! The roads in a running world: a story arms an ambush on the player's next trip (which the
//! travel screen starts, not the story); it waylays that trip whatever an escort says, is
//! spent, and the trip after goes as the roll says. An ambush for one road waits on that road.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::travel::{self, Travels, Waystation};
use engine_rpg::*;
use engine_world::{Interactor, WorldPlugin};
use serde_json::json;

fn app() -> App {
    let mut app = App::new();
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((
        WorldPlugin,
        RpgPlugin {
            records: Some(RpgRecords::base()),
        },
    ));
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    app
}

fn at(x: f64) -> (Transform, GlobalTransform) {
    let t = Transform::from_translation(DVec3::new(x, 0.0, 0.0));
    (t, GlobalTransform::from(t))
}

fn post(app: &mut App, id: &str, name: &str, km: f64, x: f64) {
    app.world.spawn((
        Waystation {
            id: id.into(),
            name: name.into(),
            road_km: km,
            // A quiet road: only an armed ambush stops a trip on it.
            danger: 0.0,
            waits: vec!["bandits".into()],
            ..Default::default()
        },
        at(x),
    ));
}

fn api(app: &mut App, name: &str, args: serde_json::Value) -> serde_json::Value {
    call_api(&mut app.world, name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn put(app: &mut App, hero: Entity, x: f64) {
    let (t, g) = at(x);
    app.world.entity_mut(hero).insert((t, g));
}

#[test]
fn an_armed_ambush_waylays_the_next_trip_once_whatever_the_escort() {
    let mut app = app();
    post(&mut app, "farm", "Ostrow's farm", 0.0, 0.0);
    post(&mut app, "halfbell", "Halfbell", 7.0, 500.0);
    post(&mut app, "mill", "The Burnt Mill", 11.0, 900.0);
    let hero = app
        .world
        .spawn((Name::new("Wren"), Interactor, at(0.0)))
        .id();
    api(
        &mut app,
        "rpg.new_character",
        json!({"name": "Wren", "origin": "valley_hand", "points": ["agility", "endurance"],
               "keepsake": "nothing"}),
    );
    app.update();
    app.world.entity_mut(hero).insert(Travels {
        known: vec!["farm".into(), "halfbell".into(), "mill".into()],
        ..Default::default()
    });
    app.update();

    assert_eq!(
        api(&mut app, "rpg.ambush", json!({})),
        json!({"armed": false})
    );
    assert!(
        call_api(&mut app.world, "rpg.ambush", json!({"to": "nowhere"})).is_err(),
        "an ambush on a road that isn't there"
    );
    // Armed for the mill's road: a trip to Halfbell goes by unharmed and leaves it waiting.
    let armed = api(
        &mut app,
        "rpg.ambush",
        json!({"to": "mill", "kind": "bandits"}),
    );
    assert_eq!(armed["armed"], json!(true));
    assert_eq!(armed["along"], json!(0.6));
    let facts = api(&mut app, "rpg.facts", json!({}));
    assert_eq!(facts["facts"]["ambush_armed"], json!(1), "{facts}");
    let quiet = travel::travel_with(&mut app.world, hero, "halfbell", None, true).unwrap();
    assert!(quiet.waylaid.is_none());
    assert!(app.world.get::<Travels>(hero).unwrap().ambush.is_some());

    // From Halfbell to the mill under an escort: the ambush still falls, 0.6 along, once.
    put(&mut app, hero, 500.0);
    let hit = travel::travel_with(&mut app.world, hero, "mill", None, true).unwrap();
    assert_eq!(hit.waylaid, Some((0.6, "bandits".to_string())));
    let t = app.world.get::<Travels>(hero).unwrap();
    assert!(t.ambush.is_none(), "spent");
    assert_eq!(t.waylaid, 1);
    let facts = api(&mut app, "rpg.facts", json!({}));
    assert_eq!(facts["facts"]["ambush_armed"], json!(0));

    // Spent: the next trip on the same road goes as its (quiet) roll says.
    put(&mut app, hero, 900.0);
    let home = travel::travel_with(&mut app.world, hero, "halfbell", None, false).unwrap();
    assert!(home.waylaid.is_none());

    // Any road, by name, wolves, and cleared before it falls.
    put(&mut app, hero, 500.0);
    let any = api(
        &mut app,
        "rpg.ambush",
        json!({"kind": "wolves", "along": 0.3}),
    );
    assert_eq!(any["to"], json!(null));
    assert_eq!(
        api(&mut app, "rpg.ambush", json!({"clear": true})),
        json!({"armed": false})
    );
    assert!(
        travel::travel_with(&mut app.world, hero, "farm", None, false)
            .unwrap()
            .waylaid
            .is_none()
    );
    api(
        &mut app,
        "rpg.ambush",
        json!({"to": "Halfbell", "kind": "wolves"}),
    );
    put(&mut app, hero, 0.0);
    let by_name = travel::travel_with(&mut app.world, hero, "halfbell", None, false).unwrap();
    assert_eq!(by_name.waylaid, Some((0.6, "wolves".to_string())));
}
