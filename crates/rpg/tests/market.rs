//! Merchants and prices in a running world (G11): a smith who shuts at eight and opens again in
//! the morning, bread cheap in the farming Valley and dear on the Bell Road, a merchant who pays
//! less for each sword more and has forgotten in two days, shelves and purses filled again every
//! two days, a fence who pays full for clean goods and less for stolen ones, and haggling: a
//! fair price shaken on, a stretch met half way, an insult that ends it for the day.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::market::{self, FENCE_CUT, RESTOCK_H};
use engine_rpg::reputation::Regions;
use engine_rpg::*;
use engine_world::{GameClock, Interactor, StoryEvent, WorldPlugin};
use serde_json::{Value, json};

#[derive(Resource, Default)]
struct Seen {
    events: Vec<RpgEvent>,
    story: Vec<StoryEvent>,
}

fn collect(
    mut ev: MessageReader<RpgEvent>,
    mut story: MessageReader<StoryEvent>,
    mut seen: ResMut<Seen>,
) {
    seen.events.extend(ev.read().cloned());
    seen.story.extend(story.read().cloned());
}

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
    app.world.init_resource::<Seen>();
    app.add_systems(Last, collect);
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    let mut regions = Regions::default();
    for (place, region, name) in [
        ("farm", "the Valley", "the Ostrow farm"),
        ("westend", "the Valley", "the West End"),
        ("halfbell", "the Bell Road", "Halfbell"),
    ] {
        regions.of_place.insert(place.into(), region.into());
        regions.names.insert(place.into(), name.into());
    }
    regions.here = "the Valley".into();
    app.world.insert_resource(regions);
    at(&mut app, 1, 10.0);
    app
}

fn at(app: &mut App, day: u64, hour: f64) {
    app.world.insert_resource(GameClock::at(day, hour));
}

fn hero(app: &mut App) -> Entity {
    let e = app
        .world
        .spawn((
            Name::new("Wren"),
            Interactor,
            Transform::from_translation(DVec3::new(0.0, 1.0, 0.0)),
        ))
        .id();
    call_api(
        &mut app.world,
        "rpg.new_character",
        json!({"name": "Wren", "origin": "valley_hand", "points": ["agility", "perception"],
               "keepsake": "nothing"}),
    )
    .unwrap();
    app.update();
    app.world.get_mut::<Belongings>(e).unwrap().chits = 5000;
    e
}

fn merchant(app: &mut App, name: &str, home: &str, m: Merchant) -> Entity {
    app.world
        .spawn((
            Name::new(name.to_string()),
            Opinion::new("villager", "folk", home),
            m,
        ))
        .id()
}

fn swords(n: u32) -> Merchant {
    Merchant {
        stock: vec![Stack::new("arming_sword", n), Stack::new("ration", 20)],
        chits: 3000,
        ..Default::default()
    }
}

fn api(app: &mut App, name: &str, args: Value) -> Value {
    call_api(&mut app.world, name, args).unwrap()
}

fn asking(app: &App, me: Entity, m: Entity, item: &str, stolen: bool) -> market::Asking {
    let def = app.world.resource::<RpgRecords>().items[item].clone();
    market::asking(&app.world, me, m, &def, stolen)
}

#[test]
fn a_smith_shuts_at_eight_and_opens_in_the_morning() {
    let mut app = app();
    let _me = hero(&mut app);
    let garr = merchant(
        &mut app,
        "Garr Holm",
        "westend.holm",
        Merchant {
            hours: Some([8.0, 20.0]),
            ..swords(3)
        },
    );
    at(&mut app, 1, 21.5);
    let r = api(
        &mut app,
        "rpg.buy",
        json!({"merchant": "Garr Holm", "item": "ration"}),
    );
    assert_eq!(r["ok"], false, "{r}");
    assert!(
        r["why"].as_str().unwrap().contains("eight in the morning"),
        "{r}"
    );
    let r = api(&mut app, "rpg.trade", json!({"merchant": "Garr Holm"}));
    assert_eq!(r["ok"], false, "the screen stays shut: {r}");
    let r = api(&mut app, "rpg.market", json!({"merchant": "Garr Holm"}));
    assert_eq!(r["open"], false);
    assert_eq!(r["hours"], "eight in the morning till eight in the evening");
    app.update();
    let seen = app.world.resource::<Seen>();
    assert!(
        seen.events
            .iter()
            .any(|e| matches!(e, RpgEvent::Shut { opens, .. } if *opens == 8.0)),
        "the toast says when they open"
    );

    at(&mut app, 2, 9.0);
    let r = api(
        &mut app,
        "rpg.buy",
        json!({"merchant": "Garr Holm", "item": "ration"}),
    );
    assert_eq!(r["ok"], true, "open in the morning: {r}");
    assert_eq!(app.world.get::<Merchant>(garr).unwrap().stock.len(), 2);

    // An inn keeps no hours.
    merchant(&mut app, "Wenna Kell", "tavern.rooms", swords(1));
    at(&mut app, 2, 23.0);
    let r = api(
        &mut app,
        "rpg.buy",
        json!({"merchant": "Wenna Kell", "item": "ration"}),
    );
    assert_eq!(r["ok"], true, "{r}");
}

#[test]
fn bread_is_cheap_in_the_farming_valley_and_dear_on_the_bell_road() {
    let mut app = app();
    let me = hero(&mut app);
    let valley = merchant(&mut app, "Hild Saddler", "westend.saddler", swords(2));
    let road = merchant(&mut app, "Imke Dunmore", "halfbell.bunks", swords(2));
    assert_eq!(market::region_of(&app.world, valley), "the Valley");
    assert_eq!(market::region_of(&app.world, road), "the Bell Road");

    let (v, r) = (
        asking(&app, me, valley, "ration", false),
        asking(&app, me, road, "ration", false),
    );
    assert!((v.region - 0.85).abs() < 1e-6 && (r.region - 1.2).abs() < 1e-6);
    assert!(v.buy < r.buy, "valley {v:?} road {r:?}");
    // Steel comes a long way to the Valley.
    let sword = asking(&app, me, valley, "arming_sword", false);
    assert!((sword.region - 1.15).abs() < 1e-6);
    assert!((asking(&app, me, road, "arming_sword", false).region - 1.0).abs() < 1e-6);

    // What you are charged is what the rows said.
    let before = app.world.get::<Belongings>(me).unwrap().chits;
    let out = api(
        &mut app,
        "rpg.buy",
        json!({"merchant": "Imke Dunmore", "item": "ration", "count": 3}),
    );
    assert_eq!(out["chits"], r.buy * 3, "{out}");
    assert_eq!(
        app.world.get::<Belongings>(me).unwrap().chits,
        before - r.buy * 3
    );
    let rows = api(&mut app, "rpg.trade", json!({"merchant": "Imke Dunmore"}));
    assert_eq!(rows["market"]["region"], "the Bell Road");
    assert!(rows["market"]["about"].as_str().unwrap().len() > 10);
}

#[test]
fn each_sword_more_fetches_less_and_two_days_later_they_have_forgotten() {
    let mut app = app();
    let me = hero(&mut app);
    let garr = merchant(&mut app, "Garr Holm", "westend.holm", swords(0));
    api(
        &mut app,
        "rpg.give",
        json!({"item": "arming_sword", "count": 8}),
    );
    let first = asking(&app, me, garr, "arming_sword", false).sell;
    assert!(first > 10);
    let mut paid = Vec::new();
    for _ in 0..4 {
        let r = api(
            &mut app,
            "rpg.sell",
            json!({"merchant": "Garr Holm", "item": "arming_sword"}),
        );
        assert_eq!(r["ok"], true, "{r}");
        paid.push(r["chits"].as_u64().unwrap());
    }
    assert_eq!(paid[0], first);
    assert!(paid.windows(2).all(|w| w[1] <= w[0]), "{paid:?}");
    assert!(paid[3] < paid[0], "the fourth fetches less: {paid:?}");
    // Four sold together fetch what four sold one by one would.
    let next4 = {
        let def = app.world.resource::<RpgRecords>().items["arming_sword"].clone();
        market::selling(&app.world, me, garr, &def, false, 4, 0)
    };
    let r = api(
        &mut app,
        "rpg.sell",
        json!({"merchant": "Garr Holm", "item": "arming_sword", "count": 4}),
    );
    assert_eq!(r["chits"].as_u64().unwrap(), next4);
    assert!(next4 < paid[3] * 4);

    // Buying one back takes it off their glut.
    let low = asking(&app, me, garr, "arming_sword", false).sell;
    api(
        &mut app,
        "rpg.buy",
        json!({"merchant": "Garr Holm", "item": "arming_sword"}),
    );
    assert!(asking(&app, me, garr, "arming_sword", false).sell > low);

    // A day on it has worn off by half; two days on they restock and forget.
    at(&mut app, 2, 10.0);
    let day = asking(&app, me, garr, "arming_sword", false).sell;
    assert!(day > low && day < first, "{low} < {day} < {first}");
    at(&mut app, 3, 10.5);
    api(&mut app, "rpg.trade", json!({"merchant": "Garr Holm"}));
    let fresh = asking(&app, me, garr, "arming_sword", false);
    assert_eq!(fresh.glut, 0.0, "{fresh:?}");
    assert!(fresh.sell >= first);
}

#[test]
fn the_shelf_and_the_purse_fill_again_every_two_days() {
    let mut app = app();
    let me = hero(&mut app);
    let ostrow = merchant(
        &mut app,
        "Ostrow",
        "farm",
        Merchant {
            restock: Some("farm_stock".into()),
            chits: 150,
            ..Default::default()
        },
    );
    let r = api(&mut app, "rpg.trade", json!({"merchant": "Ostrow"}));
    assert_eq!(r["ok"], true, "{r}");
    let m = app.world.get::<Merchant>(ostrow).unwrap().clone();
    assert!(m.stocked && !m.stock.is_empty(), "{m:?}");
    let purse = m.purse;
    assert!(purse >= 150);
    // Buy the shelf bare and sell them something worth their money.
    for s in m.stock.clone() {
        let r = api(
            &mut app,
            "rpg.buy",
            json!({"merchant": "Ostrow", "item": s.item, "count": s.count}),
        );
        assert_eq!(r["ok"], true, "{r}");
    }
    assert!(app.world.get::<Merchant>(ostrow).unwrap().stock.is_empty());
    let spent = app.world.get::<Merchant>(ostrow).unwrap().chits;
    assert!(spent > purse);

    // A day on: still bare.
    at(&mut app, 2, 10.0);
    api(&mut app, "rpg.trade", json!({"merchant": "Ostrow"}));
    assert!(app.world.get::<Merchant>(ostrow).unwrap().stock.is_empty());
    // Two days on: a new shelf, and the purse back to what they keep.
    at(&mut app, 1 + (RESTOCK_H / 24.0) as u64, 10.5);
    api(&mut app, "rpg.trade", json!({"merchant": "Ostrow"}));
    let m = app.world.get::<Merchant>(ostrow).unwrap().clone();
    assert!(!m.stock.is_empty(), "restocked");
    assert!(m.chits < spent && m.chits >= purse, "{} {purse}", m.chits);
    let r = api(&mut app, "rpg.market", json!({"merchant": "Ostrow"}));
    assert!(r["restock_in_h"].as_f64().unwrap() > 47.0, "{r}");
    let _ = me;
}

#[test]
fn a_fence_pays_full_for_clean_goods_and_its_cut_for_stolen_ones() {
    let mut app = app();
    let me = hero(&mut app);
    let fence = merchant(
        &mut app,
        "Sly Tam",
        "westend",
        Merchant {
            fence: true,
            ..swords(0)
        },
    );
    {
        let mut bag = app.world.get_mut::<Belongings>(me).unwrap();
        let mut hot = Stack::new("arming_sword", 1);
        hot.stolen_from = Some("Garr Holm".into());
        bag.stacks.push(hot);
        bag.stacks.push(Stack::new("arming_sword", 1));
    }
    let clean = asking(&app, me, fence, "arming_sword", false).sell;
    let hot = asking(&app, me, fence, "arming_sword", true).sell;
    assert!(hot < clean && hot as f32 <= clean as f32 * FENCE_CUT + 1.0);
    let r = api(
        &mut app,
        "rpg.sell",
        json!({"merchant": "Sly Tam", "item": "arming_sword"}),
    );
    assert_eq!(r["chits"].as_u64().unwrap(), clean, "clean goes first: {r}");
    let bag = app.world.get::<Belongings>(me).unwrap();
    assert!(
        bag.stacks
            .iter()
            .any(|s| s.item == "arming_sword" && s.stolen_from.is_some()),
        "the stolen one is still in the pack"
    );
    let r = api(
        &mut app,
        "rpg.sell",
        json!({"merchant": "Sly Tam", "item": "arming_sword"}),
    );
    assert_eq!(r["ok"], true, "{r}");
    assert!(r["chits"].as_u64().unwrap() < clean);
}

#[test]
fn a_fair_price_is_shaken_on_a_stretch_met_half_way_and_an_insult_ends_it() {
    let mut app = app();
    let me = hero(&mut app);
    let garr = merchant(&mut app, "Garr Holm", "westend.holm", swords(4));
    let ask = asking(&app, me, garr, "arming_sword", false).buy;
    let give = market::give(&app.world, me, garr);
    assert!((0.02..=0.32).contains(&give), "{give}");

    // Just inside what they give: done, at your price.
    let fair = ((ask as f32) * (1.0 - give * 0.9)).ceil() as u64;
    let chits = app.world.get::<Belongings>(me).unwrap().chits;
    let r = api(
        &mut app,
        "rpg.haggle",
        json!({"merchant": "Garr Holm", "item": "arming_sword", "offer": fair}),
    );
    assert_eq!(r["deal"], true, "{r}");
    assert_eq!(r["each"].as_u64().unwrap(), fair);
    assert_eq!(app.world.get::<Belongings>(me).unwrap().chits, chits - fair);
    assert_eq!(
        app.world
            .get::<Belongings>(me)
            .unwrap()
            .count("arming_sword"),
        1
    );
    assert!((r["patience"].as_f64().unwrap() - 1.0).abs() < 1e-6);

    // A stretch: they meet you half way, and their patience runs down.
    let stretch = ((ask as f32) * (1.0 - give * 2.0)).floor() as u64;
    let r = api(
        &mut app,
        "rpg.haggle",
        json!({"merchant": "Garr Holm", "item": "arming_sword", "offer": stretch}),
    );
    assert_eq!(r["deal"], false, "{r}");
    let counter = r["counter"].as_u64().unwrap();
    assert!(
        counter > stretch && counter < ask,
        "{stretch} < {counter} < {ask}"
    );
    let p = r["patience"].as_f64().unwrap();
    assert!(p < 0.8 && p > 0.3, "{r}");
    // Their counter is a deal.
    let r = api(
        &mut app,
        "rpg.haggle",
        json!({"merchant": "Garr Holm", "item": "arming_sword", "offer": counter}),
    );
    assert_eq!(r["deal"], true, "{r}");

    // Half price is an insult: they have had enough, and won't haggle today.
    let r = api(
        &mut app,
        "rpg.haggle",
        json!({"merchant": "Garr Holm", "item": "arming_sword", "offer": ask / 2}),
    );
    assert_eq!(r["walked"], true, "{r}");
    let r = api(
        &mut app,
        "rpg.haggle",
        json!({"merchant": "Garr Holm", "item": "arming_sword", "offer": ask}),
    );
    assert_eq!(r["ok"], false, "{r}");
    // Plain trade still goes on, at the asking price.
    let r = api(
        &mut app,
        "rpg.buy",
        json!({"merchant": "Garr Holm", "item": "arming_sword"}),
    );
    assert_eq!(r["ok"], true, "{r}");
    // Patience is back by the next day.
    at(&mut app, 2, 10.0);
    let m = api(&mut app, "rpg.market", json!({"merchant": "Garr Holm"}));
    assert_eq!(m["sulking"], false);
    assert!((m["patience"].as_f64().unwrap() - 1.0).abs() < 1e-6, "{m}");

    app.update();
    let seen = app.world.resource::<Seen>();
    assert!(
        seen.events
            .iter()
            .any(|e| matches!(e, RpgEvent::Haggled { saved, .. } if *saved > 0)),
        "a bargain is toasted"
    );
    assert!(seen.story.iter().any(|s| s.kind == "haggled"));
    let _ = garr;
}

/// The market court's ban (the Scripting thread's market day): barred for three days, the
/// merchant refuses trade with the court's words, rpg.market says so and the story hears it;
/// the bar lifted, they trade again; and a purchase names who sold it.
#[test]
fn a_merchant_barred_by_the_court_refuses_trade_till_the_bar_is_lifted() {
    let mut app = app();
    let _me = hero(&mut app);
    let garr = merchant(&mut app, "Garr Holm", "westend.holm", swords(3));
    let r = api(
        &mut app,
        "rpg.buy",
        json!({"merchant": "Garr Holm", "item": "ration"}),
    );
    assert_eq!(r["ok"], true, "{r}");
    app.update();
    {
        let seen = app.world.resource::<Seen>();
        let buy = seen.story.iter().find(|s| s.kind == "buy").expect("a buy");
        assert_eq!(buy.target, Some(garr), "the story knows who sold it");
    }
    let why = "barred from the market till Thursday by the market court";
    let r = api(
        &mut app,
        "rpg.bar",
        json!({"merchant": "Garr Holm", "days": 3, "why": why}),
    );
    assert_eq!(r["barred"], why, "{r}");
    let r = api(
        &mut app,
        "rpg.buy",
        json!({"merchant": "Garr Holm", "item": "ration"}),
    );
    assert_eq!(r["ok"], false);
    assert!(r["why"].as_str().unwrap().contains("market court"), "{r}");
    let m = api(&mut app, "rpg.market", json!({"merchant": "Garr Holm"}));
    assert_eq!(m["open"], false);
    assert_eq!(m["barred"], why);
    app.update();
    {
        let seen = app.world.resource::<Seen>();
        let barred = seen
            .story
            .iter()
            .find(|s| s.kind == "barred")
            .expect("told");
        assert_eq!((barred.actor, barred.amount), (Some(garr), 3.0));
        assert!(
            seen.events
                .iter()
                .any(|e| matches!(e, RpgEvent::Shut { barred: Some(w), .. } if w == why))
        );
    }
    // Two days on, still barred; four days on, free (the bar runs out by itself).
    at(&mut app, 3, 10.0);
    let r = api(
        &mut app,
        "rpg.buy",
        json!({"merchant": "Garr Holm", "item": "ration"}),
    );
    assert_eq!(r["ok"], false, "{r}");
    at(&mut app, 5, 10.0);
    let r = api(
        &mut app,
        "rpg.buy",
        json!({"merchant": "Garr Holm", "item": "ration"}),
    );
    assert_eq!(r["ok"], true, "the bar ran out: {r}");
    // Barred again, and lifted by the court.
    api(
        &mut app,
        "rpg.bar",
        json!({"merchant": "Garr Holm", "days": 7}),
    );
    let m = api(&mut app, "rpg.market", json!({"merchant": "Garr Holm"}));
    assert_eq!(m["barred"], "barred from the market");
    let r = api(
        &mut app,
        "rpg.bar",
        json!({"merchant": "Garr Holm", "clear": true}),
    );
    assert_eq!(r["barred"], Value::Null);
    let r = api(
        &mut app,
        "rpg.buy",
        json!({"merchant": "Garr Holm", "item": "ration"}),
    );
    assert_eq!(r["ok"], true, "{r}");
    app.update();
    assert!(
        app.world
            .resource::<Seen>()
            .story
            .iter()
            .any(|s| s.kind == "unbarred")
    );
    assert!(call_api(&mut app.world, "rpg.bar", json!({"merchant": "Garr Holm"})).is_err());
}
