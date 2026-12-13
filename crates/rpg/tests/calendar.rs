//! The merchants' calendar, rests and poaching in a running world with a game clock: the first
//! day's date; market day refills the shelves at first bell; the rest day and Peace Day shut the
//! smith; a feast's prices where it is kept; no rest with enemies near; a rough sleep in a
//! bedroll, and nights out in the wild cut short; game killed in a preserve is stolen.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::survival::RestHere;
use engine_rpg::*;
use engine_world::{GameClock, Interactor, WaitRequest, WorldPlugin};
use serde_json::json;

fn app() -> (App, Entity) {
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
    app.insert_resource(GameClock::default());
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    let h = app
        .world
        .spawn((Name::new("Wren"), Interactor, Transform::default()))
        .id();
    api(
        &mut app,
        "rpg.new_character",
        json!({"name": "Wren", "origin": "valley_hand", "points": ["endurance", "perception"],
               "keepsake": "mothers_whetstone"}),
    );
    app.update_n(3);
    (app, h)
}

fn api(app: &mut App, name: &str, args: serde_json::Value) -> serde_json::Value {
    call_api(&mut app.world, name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Moves the clock on to `hour` of game day `day`.
fn to(app: &mut App, day: u64, hour: f64) {
    let now = app.world.resource::<GameClock>().total_hours();
    let hours = day as f64 * 24.0 + hour - now;
    assert!(
        hours > 0.0,
        "the clock only goes forward ({now} -> day {day} {hour})"
    );
    app.world.write_message(WaitRequest { hours });
    app.update_n(3);
}

fn said(app: &App, what: &str) -> bool {
    let records = app.world.resource::<RpgRecords>().clone();
    app.world
        .resource::<RpgLog>()
        .events
        .iter()
        .any(|(_, e)| e.text(&records).contains(what))
}

fn smith(app: &mut App, kind: &str) -> Entity {
    app.world
        .spawn((
            Name::new("Garr Holm"),
            Merchant {
                restock: Some("smith_stock".into()),
                chits: 300,
                hours: Some([7.0, 18.0]),
                kind: kind.into(),
                region: "the Valley".into(),
                ..Default::default()
            },
        ))
        .id()
}

#[test]
fn the_first_day_is_clayday_the_22nd_of_thaw_and_market_day_is_told_at_first_bell() {
    let (mut app, _h) = app();
    let d = api(&mut app, "rpg.date", json!({}));
    assert_eq!(d["words"], "Clayday, the 22nd of Thaw, 420", "{d}");
    assert_eq!(d["season"], "spring");
    let f = &api(&mut app, "rpg.facts", json!({}))["facts"];
    assert_eq!(f["weekday"], 0);
    assert_eq!(f["market_day"], 0);
    // An ordinary day goes untold; market day (the sixth) is told at first bell.
    to(&mut app, 1, 9.0);
    assert!(
        said(&app, "Copperday, the 23rd of Thaw"),
        "the story hears every day"
    );
    to(&mut app, 5, 4.0);
    assert!(!said(&app, "Market day"), "not before first bell");
    to(&mut app, 5, 7.0);
    assert!(said(&app, "Market day, the 27th of Thaw, 420"));
    let m = api(&mut app, "rpg.calendar", json!({}));
    assert_eq!(m["month"], "Thaw");
    assert_eq!(m["days"].as_array().unwrap().len(), 30);
    assert_eq!(m["days"][26]["today"], true);
}

#[test]
fn market_day_refills_the_shelves_and_the_rest_day_shuts_the_smith() {
    let (mut app, h) = app();
    let garr = smith(&mut app, "smith");
    let inn = smith(&mut app, "innkeeper");
    // Stocked on the fifth day at noon, the purse spent.
    to(&mut app, 4, 12.0);
    market::restock(&mut app.world, garr, h).unwrap();
    app.world.get_mut::<Merchant>(garr).unwrap().chits = 0;
    to(&mut app, 5, 5.0);
    market::restock(&mut app.world, garr, h).unwrap();
    assert_eq!(
        app.world.get::<Merchant>(garr).unwrap().chits,
        0,
        "not before first bell"
    );
    to(&mut app, 5, 8.0);
    market::restock(&mut app.world, garr, h).unwrap();
    assert!(
        app.world.get::<Merchant>(garr).unwrap().chits >= 300,
        "market day refills the purse though two days haven't passed"
    );
    assert!(
        market::shut(&mut app.world, h, garr).is_none(),
        "open on market day"
    );
    // The rest day: the smith shut, the inn open.
    to(&mut app, 6, 10.0);
    let why = market::shut(&mut app.world, h, garr).expect("shut on the rest day");
    assert!(why.contains("rest day") && why.contains("Clayday"), "{why}");
    assert!(market::shut(&mut app.world, h, inn).is_none());
    assert_eq!(
        api(&mut app, "rpg.facts", json!({}))["facts"]["rest_day"],
        1
    );
}

#[test]
fn peace_day_shuts_every_smithy_and_a_feast_halves_prices_where_it_is_kept() {
    let (mut app, h) = app();
    let garr = smith(&mut app, "smith");
    // The end of Sowing: the 30th, day 38 of the game.
    to(&mut app, 38, 10.0);
    let d = api(&mut app, "rpg.date", json!({}));
    assert_eq!(d["words"], "Goldday, the 30th of Sowing, 420", "{d}");
    let why = market::shut(&mut app.world, h, garr).expect("Peace Day");
    assert!(why.contains("Peace Day"), "{why}");
    assert_eq!(
        api(&mut app, "rpg.facts", json!({}))["facts"]["festival_peace_day"],
        1
    );
    // The Long Table (Rillvault, the 1st of Russet) halves food and drink at its inns, and not
    // in the Valley.
    to(&mut app, 189, 12.0);
    let d = api(&mut app, "rpg.date", json!({}));
    assert!(
        d["words"].as_str().unwrap().contains("the 1st of Russet"),
        "{d}"
    );
    let k =
        |app: &App, region: &str| calendar::price_factor(&app.world, "innkeeper", region, "food");
    assert!((k(&app, "Rillvault") - 0.5).abs() < 1e-6);
    assert!((k(&app, "the Valley") - 1.0).abs() < 1e-6);
}

#[test]
fn no_rest_with_enemies_near_and_a_rough_night_in_the_wild_can_be_cut_short() {
    let (mut app, h) = app();
    app.world.insert_resource(RestHere {
        blocked: Some("you can't rest with enemies near".into()),
        ..Default::default()
    });
    let err = call_api(&mut app.world, "rpg.rest", json!({"hours": 2})).unwrap_err();
    assert!(err.contains("enemies"), "{err}");
    app.world.insert_resource(RestHere::default());
    // No bedroll, no rough sleep (but the bare ground will do).
    assert!(
        call_api(
            &mut app.world,
            "rpg.rest",
            json!({"hours": 8, "sleep": true})
        )
        .is_err()
    );
    api(
        &mut app,
        "rpg.give",
        json!({"item": "bedroll_and_tent", "count": 1}),
    );
    to(&mut app, 0, 22.0);
    let r = api(
        &mut app,
        "rpg.use_item",
        json!({"item": "bedroll_and_tent"}),
    );
    assert_eq!(r["slept"], true, "{r}");
    app.update_n(3);
    let p = app.world.get::<Progress>(h).unwrap();
    assert!(
        p.rested_s > 0.0 && p.rested_rough,
        "a rough sleep rests, half as well"
    );
    assert_eq!(
        app.world
            .get::<Belongings>(h)
            .unwrap()
            .count("bedroll_and_tent"),
        1,
        "a bedroll is slept in, not used up"
    );
    // Out in wolf country at night: something comes before morning, near enough always.
    app.world.insert_resource(RestHere {
        wild: true,
        danger: 1.0,
        waits: vec!["wolves".into()],
        ..Default::default()
    });
    let mut woke = None;
    for night in 1..6 {
        to(&mut app, night, 22.0);
        let r = api(&mut app, "rpg.rest", json!({"hours": 8, "sleep": true}));
        app.update_n(3);
        if r["woken"].is_string() {
            woke = Some(r);
            break;
        }
    }
    let r = woke.expect("woken in wolf country");
    assert_eq!(r["woken"], "wolves");
    assert!(r["hours"].as_f64().unwrap() < 8.0, "{r}");
    assert!(said(&app, "Woken after"));
}

#[test]
fn game_killed_in_a_preserve_is_the_owners() {
    let (mut app, h) = app();
    let records = app.world.resource::<RpgRecords>().clone();
    let (owner, ev) = hunting::poached(&records, "reeves_chase", "deer", h).expect("deer count");
    assert_eq!(owner, "the reeve");
    assert!(hunting::poached(&records, "reeves_chase", "wolf", h).is_none());
    assert!(ev.text(&records).starts_with("Poaching"));
    api(
        &mut app,
        "rpg.give",
        json!({"item": "kitchen_knife", "count": 1}),
    );
    let body = app
        .world
        .spawn(craft::Gatherable {
            verb: "Skin".into(),
            name: "the deer".into(),
            yields: vec![craft::Yield {
                item: "venison".into(),
                min: 2,
                max: 2,
            }],
            regrow_days: 0.0,
            tool: Some("knife".into()),
            owner: Some(owner),
            ..Default::default()
        })
        .id();
    craft::gather(&mut app.world, h, body).unwrap();
    let bag = app.world.get::<Belongings>(h).unwrap();
    let s = bag.stacks.iter().find(|s| s.item == "venison").unwrap();
    assert_eq!(s.stolen_from.as_deref(), Some("the reeve"));
}
