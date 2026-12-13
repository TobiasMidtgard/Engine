//! Survival and hunting in a running world with a game clock: a rainy night chills you and a
//! fire warms you again; a day awake tires you and a night's sleep clears it; meat goes off in
//! the bag and spoiled food poisons; hunger counts only with the Survival option; a body
//! skinned at its grade rots after a day.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::survival::{Needs, Surroundings};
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

fn wait(app: &mut App, hours: f64) {
    app.world.write_message(WaitRequest { hours });
    app.update_n(3);
}

fn needs(app: &App, h: Entity) -> Needs {
    app.world.get::<Needs>(h).cloned().unwrap()
}

fn said(app: &App, what: &str) -> bool {
    let records = app.world.resource::<RpgRecords>().clone();
    app.world
        .resource::<engine_rpg::RpgLog>()
        .events
        .iter()
        .any(|(_, e)| e.text(&records).contains(what))
}

#[test]
fn a_rainy_night_chills_you_and_a_fire_warms_you_again() {
    let (mut app, h) = app();
    let dry_top = app.world.get::<Vitals>(h).unwrap().max_stamina;
    // Six degrees, a breeze and steady rain, out in the open in the origin's clothes.
    let night = Surroundings {
        air_c: 6.0,
        wind_ms: 4.0,
        rain_mm_h: 3.0,
        ..Default::default()
    };
    app.world.entity_mut(h).insert(night);
    wait(&mut app, 3.0);
    let n = needs(&app, h);
    assert!(n.wet > 0.9, "soaked: {n:?}");
    assert!(n.chill_stage() >= 3, "very cold at least: {n:?}");
    assert!(said(&app, "Very cold") || said(&app, "Freezing"), "told");
    app.update_n(2);
    let top = app.world.get::<Vitals>(h).unwrap().max_stamina;
    assert!(
        top < 0.8 * dry_top,
        "the stamina ceiling falls: {top} of {dry_top}"
    );
    // By a fire under a roof: dry and warm within the hour.
    app.world.entity_mut(h).insert(Surroundings {
        sheltered: true,
        fire_m: Some(1.5),
        ..night
    });
    wait(&mut app, 1.0);
    let n = needs(&app, h);
    assert!(n.chill_stage() <= 1, "warm again: {n:?}");
    assert!(n.wet < 0.2, "dried: {n:?}");
    assert!(said(&app, "Warm again"));
    // Furs keep the cold out: the same night in a wool coat and a lynx cloak is milder.
    let records = app.world.resource::<RpgRecords>().clone();
    let coat = engine_rpg::survival::warmth_of(records.item("ridge_goat_wool_coat").unwrap());
    let shirt = engine_rpg::survival::warmth_of(records.item("priests_habit").unwrap());
    assert!(coat > 1.5 * shirt, "wool is warmer: {coat} vs {shirt}");
}

#[test]
fn a_day_awake_tires_you_and_a_nights_sleep_clears_it() {
    let (mut app, h) = app();
    wait(&mut app, 26.0);
    let n = needs(&app, h);
    assert_eq!(n.weary_stage(), 1, "{n:?}");
    assert!(said(&app, "Tired"));
    assert_eq!(api(&mut app, "rpg.facts", json!({}))["facts"]["tired"], 1);
    // Waiting where you stand is not a sleep.
    api(&mut app, "rpg.rest", json!({"hours": 2}));
    app.update_n(4);
    assert_eq!(needs(&app, h).weary_stage(), 1, "a wait is hours awake");
    api(&mut app, "rpg.rest", json!({"hours": 8, "bed": true}));
    app.update_n(4);
    let n = needs(&app, h);
    assert_eq!(n.weary_stage(), 0, "slept it off: {n:?}");
    assert!(n.awake_h < 0.5, "{n:?}");
}

#[test]
fn meat_goes_off_in_the_bag_and_spoiled_food_poisons() {
    let (mut app, h) = app();
    api(&mut app, "rpg.give", json!({"item": "venison", "count": 3}));
    api(&mut app, "rpg.give", json!({"item": "jerky", "count": 1}));
    wait(&mut app, 40.0);
    let bag = app.world.get::<Belongings>(h).unwrap().clone();
    assert_eq!(bag.count("venison"), 3, "keeping a while");
    let v = bag.stacks.iter().find(|s| s.item == "venison").unwrap();
    assert!(v.condition < 0.5, "{}", v.condition);
    wait(&mut app, 40.0);
    let bag = app.world.get::<Belongings>(h).unwrap().clone();
    assert_eq!(bag.count("venison"), 0, "gone off");
    assert_eq!(bag.count("spoiled_food"), 3);
    assert_eq!(bag.count("jerky"), 1, "jerky keeps");
    assert!(said(&app, "went off"));
    // Spoiled food poisons: no health from food for hours.
    let r = api(&mut app, "rpg.use_item", json!({"item": "spoiled_food"}));
    assert_eq!(r["poisoned"], true);
    app.update_n(2);
    assert!(said(&app, "Food poisoning"));
    assert_eq!(
        api(&mut app, "rpg.facts", json!({}))["facts"]["poisoned"],
        1
    );
}

#[test]
fn hunger_counts_only_with_the_survival_option() {
    let (mut app, h) = app();
    wait(&mut app, 20.0);
    assert_eq!(needs(&app, h).hunger_stage(), 1, "off: always satisfied");
    api(&mut app, "rpg.survival", json!({"on": true}));
    wait(&mut app, 16.0);
    let n = needs(&app, h);
    assert!(n.hunger_stage() >= 3, "hungry: {n:?}");
    assert!(n.stamina_factor() < 0.85);
    api(
        &mut app,
        "rpg.give",
        json!({"item": "roast_meat", "count": 2}),
    );
    api(&mut app, "rpg.use_item", json!({"item": "roast_meat"}));
    api(&mut app, "rpg.use_item", json!({"item": "roast_meat"}));
    let after = needs(&app, h);
    assert!(
        after.hunger < n.hunger - 500.0,
        "{} after {}",
        after.hunger,
        n.hunger
    );
}

#[test]
fn a_clean_kill_skins_a_perfect_pelt_and_a_body_rots_after_a_day() {
    let (mut app, h) = app();
    api(
        &mut app,
        "rpg.give",
        json!({"item": "kitchen_knife", "count": 1}),
    );
    let now = engine_rpg::reputation::game_hours(&app.world);
    let body = |q, died: f64| craft::Gatherable {
        verb: "Skin".into(),
        name: "the wolf".into(),
        yields: vec![craft::Yield {
            item: "wolf_pelt".into(),
            min: 1,
            max: 1,
        }],
        regrow_days: 0.0,
        tool: Some("knife".into()),
        quality: Some(q),
        keep: 1.0,
        why: "one clean blow".into(),
        died_h: Some(died),
        ..Default::default()
    };
    let fresh = app.world.spawn(body(Quality::Masterwork, now - 1.0)).id();
    let got = craft::gather(&mut app.world, h, fresh).unwrap();
    assert_eq!(got, vec![("wolf_pelt".to_string(), 1)]);
    let bag = app.world.get::<Belongings>(h).unwrap();
    assert_eq!(bag.count_quality("wolf_pelt", Quality::Masterwork), 1);
    app.update_n(2);
    assert!(said(&app, "Perfect pelt from the wolf: one clean blow"));
    // A day and more lying out: a poor pelt; three days: nothing.
    let old = app.world.spawn(body(Quality::Masterwork, now - 30.0)).id();
    craft::gather(&mut app.world, h, old).unwrap();
    let bag = app.world.get::<Belongings>(h).unwrap();
    assert_eq!(bag.count_quality("wolf_pelt", Quality::Common), 1);
    let rotten = app.world.spawn(body(Quality::Masterwork, now - 80.0)).id();
    assert!(craft::gather(&mut app.world, h, rotten).is_err());
    // Blows are counted on whatever is hit, but not on the player.
    let wolf = app.world.spawn(Name::new("a wolf")).id();
    for kind in [
        engine_world::DamageKind::Pierce,
        engine_world::DamageKind::Bleed,
    ] {
        app.world.write_message(engine_world::DamageEvent {
            target: wolf,
            amount: 30.0,
            kind,
            point: DVec3::ZERO,
            impulse: Vec3::ZERO,
            source: Some(h),
        });
    }
    app.update_n(2);
    let w = app.world.get::<hunting::Wounds>(wolf).unwrap();
    assert_eq!(w.blows, 1, "the bleed is not a blow");
    assert_eq!(
        hunting::grade(Some(w), hunting::Size::Large).0,
        Quality::Masterwork
    );
    assert!(app.world.get::<hunting::Wounds>(h).is_none());
}
