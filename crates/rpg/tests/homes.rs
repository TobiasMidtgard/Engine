//! Homes in a running world (G16): the old paddock bought from Ostrow (the deed in the
//! pack), raised in four stages from the pack's stone, timber, nails, thatch and iron (the clock
//! jumps the hours, Engineering is learned, the quests hear each stage), and furnished once it
//! stands, each upgrade once and for its price. What is built is saved with the player.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::homes::{Homes, Owned};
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
    app.world.insert_resource(GameClock::at(1, 9.0));
    app
}

fn hero(app: &mut App, chits: u64) -> Entity {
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
    app.world.get_mut::<Belongings>(e).unwrap().chits = chits;
    e
}

fn api(app: &mut App, name: &str, args: Value) -> Value {
    let r = call_api(&mut app.world, name, args).unwrap();
    app.update();
    r
}

fn give(app: &mut App, e: Entity, item: &str, n: u32) {
    let records = app.world.resource::<RpgRecords>().clone();
    app.world
        .get_mut::<Belongings>(e)
        .unwrap()
        .add(&records, item, n, None)
        .unwrap();
}

fn hours(app: &App) -> f64 {
    engine_rpg::reputation::game_hours(&app.world)
}

const HOME: &str = "old_paddock";

#[test]
fn the_paddock_is_bought_from_ostrow_and_its_deed_goes_in_the_pack() {
    let mut app = app();
    let me = hero(&mut app, 500);
    let r = api(&mut app, "rpg.buy_home", json!({"home": HOME}));
    assert_eq!(r["ok"], false, "{r}");
    let homes = api(&mut app, "rpg.homes", json!({}));
    let paddock = &homes["homes"][0];
    assert_eq!(paddock["id"], HOME);
    assert_eq!(paddock["seller"], "ostrow");
    assert_eq!(paddock["owned"], false);
    assert!(
        paddock["why_not"].as_str().unwrap().starts_with("costs 8"),
        "{paddock}"
    );

    app.world.get_mut::<Belongings>(me).unwrap().chits = 1000;
    let r = api(&mut app, "rpg.buy_home", json!({"home": HOME}));
    assert_eq!(r["ok"], true, "{r}");
    let bag = app.world.get::<Belongings>(me).unwrap();
    assert_eq!(bag.chits, 200);
    assert_eq!(bag.count("paddock_deed"), 1);
    assert!(app.world.get::<Homes>(me).unwrap().owns(HOME));
    let again = api(&mut app, "rpg.buy_home", json!({"home": HOME}));
    assert_eq!(again["ok"], false, "{again}");
    assert_eq!(app.world.get::<Belongings>(me).unwrap().chits, 200);

    let seen = app.world.resource::<Seen>();
    assert!(seen.events.iter().any(|e| matches!(e,
        RpgEvent::HomeBought { home, price: 800, .. } if home == HOME)));
    assert!(
        seen.story
            .iter()
            .any(|s| s.kind == "home_bought" && s.place == HOME)
    );
    let facts = engine_rpg::api::facts(&mut app.world, me);
    assert_eq!(facts["home_old_paddock"], 1);
    assert_eq!(facts["home_old_paddock_standing"], 0);
    assert_eq!(facts["homes_owned"], 1);
}

#[test]
fn the_house_rises_in_four_stages_from_what_you_carry() {
    let mut app = app();
    let me = hero(&mut app, 1000);
    let r = api(&mut app, "rpg.build", json!({"home": HOME}));
    assert_eq!(r["ok"], false, "not yours yet: {r}");
    api(&mut app, "rpg.buy_home", json!({"home": HOME}));

    let r = api(&mut app, "rpg.build", json!({"home": HOME}));
    assert_eq!(r["ok"], false, "{r}");
    let why = r["why"].as_str().unwrap();
    assert!(
        why.contains("12 more quarried stone") && why.contains("6 more timber"),
        "{why}"
    );

    give(&mut app, me, "quarried_stone", 20);
    give(&mut app, me, "timber", 36);
    give(&mut app, me, "nails", 60);
    give(&mut app, me, "thatch_bundle", 8);
    give(&mut app, me, "iron_fittings", 2);
    let eng0 = {
        let s = app.world.get::<Skills>(me).unwrap();
        (
            s.level("engineering"),
            s.skills.get("engineering").map_or(0.0, |s| s.xp),
        )
    };
    let t0 = hours(&app);
    let names = [
        "Footings and floor",
        "Frame and walls",
        "Roof",
        "Door and hearth",
    ];
    for (i, name) in names.iter().enumerate() {
        let r = api(&mut app, "rpg.build", json!({"home": HOME}));
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["stage"], i + 1);
        assert_eq!(r["name"], *name);
        assert_eq!(r["done"], i == 3);
        app.update();
    }
    let spent = hours(&app) - t0;
    assert!((spent - 23.0).abs() < 0.1, "built in {spent} h");
    let bag = app.world.get::<Belongings>(me).unwrap();
    for item in [
        "quarried_stone",
        "timber",
        "nails",
        "thatch_bundle",
        "iron_fittings",
    ] {
        assert_eq!(bag.count(item), 0, "{item} used up");
    }
    let s = app.world.get::<Skills>(me).unwrap();
    let eng1 = (
        s.level("engineering"),
        s.skills.get("engineering").map_or(0.0, |s| s.xp),
    );
    assert!(eng1 > eng0, "Engineering learned: {eng0:?} -> {eng1:?}");

    let r = api(&mut app, "rpg.build", json!({"home": HOME}));
    assert_eq!(r["ok"], false, "{r}");
    let homes = api(&mut app, "rpg.homes", json!({}));
    assert_eq!(homes["homes"][0]["standing"], true);
    assert_eq!(homes["homes"][0]["built"], 4);
    let seen = app.world.resource::<Seen>();
    let built: Vec<&str> = seen
        .story
        .iter()
        .filter(|s| s.place == HOME)
        .map(|s| s.kind.as_str())
        .collect();
    assert_eq!(
        built,
        [
            "home_bought",
            "home_built",
            "home_built",
            "home_built",
            "home_standing"
        ]
    );
}

#[test]
fn it_is_furnished_once_it_stands_each_upgrade_once() {
    let mut app = app();
    let me = hero(&mut app, 3000);
    api(&mut app, "rpg.buy_home", json!({"home": HOME}));
    let r = api(
        &mut app,
        "rpg.furnish",
        json!({"home": HOME, "upgrade": "bed"}),
    );
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(r["why"], "build the house first");

    app.world.get_mut::<Homes>(me).unwrap().owned.insert(
        HOME.into(),
        Owned {
            built: 4,
            ..Default::default()
        },
    );
    let before = app.world.get::<Belongings>(me).unwrap().chits;
    let r = api(
        &mut app,
        "rpg.furnish",
        json!({"home": HOME, "upgrade": "herb_table"}),
    );
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(app.world.get::<Belongings>(me).unwrap().chits, before - 500);
    let r = api(
        &mut app,
        "rpg.furnish",
        json!({"home": HOME, "upgrade": "herb_table"}),
    );
    assert_eq!(r["ok"], false, "{r}");
    assert!(
        call_api(
            &mut app.world,
            "rpg.furnish",
            json!({"home": HOME, "upgrade": "throne"})
        )
        .is_err()
    );

    app.world.get_mut::<Belongings>(me).unwrap().chits = 70;
    let r = api(
        &mut app,
        "rpg.furnish",
        json!({"home": HOME, "upgrade": "garden"}),
    );
    assert_eq!(r["ok"], false, "{r}");
    for up in ["bed", "chest"] {
        let r = api(
            &mut app,
            "rpg.furnish",
            json!({"home": HOME, "upgrade": up}),
        );
        assert_eq!(r["ok"], true, "{up}: {r}");
    }
    app.world.get_mut::<Belongings>(me).unwrap().chits = 200;
    let r = api(
        &mut app,
        "rpg.furnish",
        json!({"home": HOME, "upgrade": "lock_and_bar"}),
    );
    assert_eq!(r["ok"], true, "{r}");
    let bag = app.world.get::<Belongings>(me).unwrap();
    assert_eq!(bag.count("paddock_key"), 1, "the lock's key comes with it");
    let h = app.world.get::<Homes>(me).unwrap();
    assert!(h.has(HOME, "bed") && h.has(HOME, "chest") && h.has(HOME, "herb_table"));
    assert!(!h.has(HOME, "garden"));
    let homes = api(&mut app, "rpg.homes", json!({}));
    let ups = homes["homes"][0]["upgrades"].as_array().unwrap();
    let garden = ups.iter().find(|u| u["id"] == "garden").unwrap();
    assert_eq!(garden["has"], false);
    assert!(garden["why_not"].as_str().unwrap().starts_with("costs"));
    let seen = app.world.resource::<Seen>();
    assert_eq!(
        seen.story.iter().filter(|s| s.kind == "furnished").count(),
        4
    );
    let facts = engine_rpg::api::facts(&mut app.world, me);
    assert_eq!(facts["home_old_paddock_bed"], 1);
    assert_eq!(facts["home_old_paddock_standing"], 1);
}

#[test]
fn what_is_built_is_kept_in_a_save() {
    let mut h = Homes::default();
    let mut o = Owned {
        built: 2,
        bought_h: 33.5,
        ..Default::default()
    };
    o.upgrades.insert("bed".into());
    h.owned.insert(HOME.into(), o);
    let text = serde_json::to_string(&h).unwrap();
    let back: Homes = serde_json::from_str(&text).unwrap();
    assert_eq!(back, h);
}
