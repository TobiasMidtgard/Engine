//! Keepsakes' uses in a running world with a game clock: the lucky chit takes back a haggle
//! that would have ended it, once a day; a whetstone hones the blade in hand (the keepsake in a
//! moment, and for twice as long); the Brinewing feather calms animals; the forged pass gets
//! you through once; the letter opens and the story hears of it.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::keepsakes::{self, Honed};
use engine_rpg::reputation::Regions;
use engine_rpg::*;
use engine_world::{GameClock, Interactor, StoryEvent, WaitRequest, WorldPlugin};
use serde_json::{Value, json};

#[derive(Resource, Default)]
struct Story(Vec<StoryEvent>);

fn collect(mut read: MessageReader<StoryEvent>, mut seen: ResMut<Story>) {
    seen.0.extend(read.read().cloned());
}

fn app(keepsake: &str) -> (App, Entity) {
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
    app.world.init_resource::<Story>();
    app.add_systems(Last, collect);
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    let mut regions = Regions::default();
    regions
        .of_place
        .insert("westend".into(), "the Valley".into());
    regions.here = "the Valley".into();
    app.world.insert_resource(regions);
    app.insert_resource(GameClock::at(1, 10.0));
    let h = app
        .world
        .spawn((
            Name::new("Wren"),
            Interactor,
            Transform::from_translation(DVec3::new(0.0, 1.0, 0.0)),
        ))
        .id();
    api(
        &mut app,
        "rpg.new_character",
        json!({"name": "Wren", "origin": "raft_runner", "points": ["agility", "perception"],
               "keepsake": keepsake}),
    );
    app.update_n(2);
    app.world.get_mut::<Belongings>(h).unwrap().chits = 5000;
    (app, h)
}

fn api(app: &mut App, name: &str, args: Value) -> Value {
    call_api(&mut app.world, name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn said(app: &App, what: &str) -> bool {
    let records = app.world.resource::<RpgRecords>().clone();
    app.world
        .resource::<RpgLog>()
        .events
        .iter()
        .any(|(_, e)| e.text(&records).contains(what))
}

fn hours(app: &mut App, h: f64) {
    app.world.write_message(WaitRequest { hours: h });
    app.update_n(2);
}

#[test]
fn the_lucky_chit_takes_back_one_failed_haggle_a_day() {
    let (mut app, me) = app("lucky_chit");
    app.world.spawn((
        Name::new("Garr Holm"),
        Opinion::new("villager", "folk", "westend.holm"),
        Merchant {
            stock: vec![Stack::new("arming_sword", 4)],
            chits: 3000,
            ..Default::default()
        },
    ));
    let insult = |app: &mut App| {
        let ask = {
            let garr = app
                .world
                .query::<(Entity, &Name)>()
                .iter(&app.world)
                .find(|(_, n)| n.as_str() == "Garr Holm")
                .unwrap()
                .0;
            let def = app.world.resource::<RpgRecords>().items["arming_sword"].clone();
            market::asking(&app.world, me, garr, &def, false).buy
        };
        call_api(
            &mut app.world,
            "rpg.haggle",
            json!({"merchant": "Garr Holm", "item": "arming_sword", "offer": ask / 3}),
        )
        .unwrap()
    };
    // An insult would end it: the chit lets it pass.
    let r = insult(&mut app);
    assert_eq!(r["walked"], false, "{r}");
    assert_eq!(r["lucky"], true, "{r}");
    app.update_n(2);
    assert!(said(&app, "Your lucky chit"));
    assert_eq!(
        api(&mut app, "rpg.facts", json!({}))["facts"]["lucky_chit_ready"],
        0
    );
    // Not twice in a day.
    let r = insult(&mut app);
    assert_eq!(r["walked"], true, "{r}");
    // A spell's second try is spent for today too; tomorrow it is back.
    assert_eq!(
        api(&mut app, "rpg.second_try", json!({"what": "spell"}))["ok"],
        false
    );
    hours(&mut app, 24.0);
    assert_eq!(
        api(&mut app, "rpg.facts", json!({}))["facts"]["lucky_chit_ready"],
        1
    );
    assert_eq!(
        api(&mut app, "rpg.second_try", json!({"what": "spell"}))["ok"],
        true
    );
}

#[test]
fn a_whetstone_hones_the_blade_in_hand_and_the_keepsake_keeps_it_twice_as_long() {
    let (mut app, me) = app("mothers_whetstone");
    // The raft runner's gutting knife is a dagger: in hand.
    let records = app.world.resource::<RpgRecords>().clone();
    {
        let mut bag = app.world.get_mut::<Belongings>(me).unwrap();
        bag.add(&records, "arming_sword", 1, None).unwrap();
        bag.add(&records, keepsakes::WHETSTONE, 1, None).unwrap();
        bag.equip(&records, "arming_sword").unwrap();
    }
    app.update_n(2);
    let before = app.world.get::<CharacterStats>(me).unwrap().melee_damage;
    let r = api(
        &mut app,
        "rpg.use_item",
        json!({"item": keepsakes::MOTHERS_WHETSTONE}),
    );
    assert_eq!(r["honed"], true, "{r}");
    assert_eq!(r["took_h"], 0.0, "the keepsake hones in a moment");
    app.update_n(2);
    let honed = app.world.get::<CharacterStats>(me).unwrap().melee_damage;
    assert!(
        (honed / before - keepsakes::HONED_MULT).abs() < 1e-3,
        "{before} -> {honed}"
    );
    assert!(said(&app, "Arming sword honed") || said(&app, "honed"));
    // Twelve hours on it is still keen; past them it has dulled.
    hours(&mut app, 11.0);
    assert!(app.world.get::<CharacterStats>(me).unwrap().melee_damage > before * 1.05);
    hours(&mut app, 2.0);
    let dull = app.world.get::<CharacterStats>(me).unwrap().melee_damage;
    assert!((dull - before).abs() < 1e-3, "{dull} {before}");
    // A plain whetstone takes a minute and lasts six hours.
    let r = api(
        &mut app,
        "rpg.use_item",
        json!({"item": keepsakes::WHETSTONE}),
    );
    assert!(r["took_h"].as_f64().unwrap() > 0.0, "{r}");
    let until = app.world.get::<Honed>(me).unwrap().until_h;
    let now = app.world.resource::<GameClock>().total_hours();
    assert!((until - now - keepsakes::HONE_H - keepsakes::HONE_TAKES_H).abs() < 1e-6);
    // Nothing sharp in hand, nothing to hone.
    app.world
        .get_mut::<Belongings>(me)
        .unwrap()
        .unequip(&records, Some("arming_sword"), None)
        .unwrap();
    let r = api(
        &mut app,
        "rpg.use_item",
        json!({"item": keepsakes::WHETSTONE}),
    );
    assert_eq!(r["ok"], false, "{r}");
}

#[test]
fn the_feather_calms_animals_and_the_pass_gets_you_through_once() {
    let (calm, me) = app("brinewing_feather");
    assert!((keepsakes::calm_factor(&calm.world, me) - keepsakes::FEATHER_CALM).abs() < 1e-6);
    let (mut app2, other) = app("forged_pass");
    assert!((keepsakes::calm_factor(&app2.world, other) - 1.0).abs() < 1e-6);
    assert_eq!(
        api(&mut app2, "rpg.facts", json!({}))["facts"]["forged_pass"],
        1
    );
    let r = api(
        &mut app2,
        "rpg.spend_pass",
        json!({"at": "the night watch"}),
    );
    assert_eq!(r["ok"], true, "{r}");
    app2.update_n(2);
    assert!(said(&app2, "The forged pass got you past the night watch"));
    assert_eq!(
        api(&mut app2, "rpg.facts", json!({}))["facts"]["forged_pass"],
        0
    );
    let r = api(&mut app2, "rpg.spend_pass", json!({"at": "the gate"}));
    assert_eq!(r["ok"], false, "only once: {r}");
    assert!(
        app2.world
            .resource::<Story>()
            .0
            .iter()
            .any(|s| s.kind == "pass_used")
    );
    let _ = &mut app;
}

#[test]
fn the_letter_opens_and_the_story_hears_where_it_came_from() {
    let (mut app, me) = app("letter_you_never_opened");
    let r = api(&mut app, "rpg.use_item", json!({"item": keepsakes::LETTER}));
    assert_eq!(r["opened"], true, "{r}");
    app.update_n(2);
    let bag = app.world.get::<Belongings>(me).unwrap();
    assert_eq!(bag.count(keepsakes::LETTER), 0);
    assert_eq!(bag.count(keepsakes::READ_LETTER), 1);
    let story = &app.world.resource::<Story>().0;
    let ev = story
        .iter()
        .find(|s| s.kind == "letter_opened")
        .expect("the story hears it");
    assert_eq!(ev.place, "Vantress");
    assert_eq!(
        api(&mut app, "rpg.facts", json!({}))["facts"]["letter_opened"],
        1
    );
    // Opened once.
    let r = api(&mut app, "rpg.use_item", json!({"item": keepsakes::LETTER}));
    assert_eq!(r["ok"], false, "{r}");
}
