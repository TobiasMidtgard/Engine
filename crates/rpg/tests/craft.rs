//! Crafting and gathering in a running world: a Mending draught brewed at the herb table comes
//! out one quality better when it is taken off at the heart of the heat and heals a quarter
//! again as much; a brew whose shared effect meets its opposite goes wild; one left too long
//! spoils; a dirk forged at the anvil hits harder for being Fine; a herb patch gives and grows
//! back; tasting tells an ingredient's first effect.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::craft::{self, Gatherable, KnownEffects, Quality, Station, Tier};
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
    app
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
    e
}

fn give(app: &mut App, item: &str, count: u32) {
    let r = call_api(
        &mut app.world,
        "rpg.give",
        json!({"item": item, "count": count}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{item}: {r}");
}

/// Sets a skill to `level` (a rank's floor: 1 Novice, 25 Apprentice, 50 Adept, 75 Expert).
fn train(app: &mut App, skill: &str, level: u32) {
    call_api(
        &mut app.world,
        "rpg.train_free",
        json!({"skills": [skill], "to": level}),
    )
    .unwrap();
}

fn station(app: &mut App, name: &str, tier: Tier, kinds: &[&str]) {
    app.world
        .spawn((Name::new(name.to_string()), Station::new(name, tier, kinds)));
}

fn bag(app: &App, e: Entity) -> Belongings {
    app.world.get::<Belongings>(e).unwrap().clone()
}

fn brew(app: &mut App, ingredients: &[&str], timing: &str, roll: f32) -> Value {
    call_api(
        &mut app.world,
        "rpg.brew",
        json!({"ingredients": ingredients, "base": "water", "station": "Vell's herb table",
               "timing": timing, "roll": roll}),
    )
    .unwrap()
}

#[test]
fn a_mending_draught_taken_off_at_the_heart_is_fine_and_heals_more() {
    let mut app = app();
    let e = hero(&mut app);
    train(&mut app, "alchemy", 10);
    station(&mut app, "Vell's herb table", Tier::Public, &["bench"]);
    give(&mut app, "woundwort", 2);
    give(&mut app, "healing_moss", 2);
    // Before brewing: what it would make, and how good it can be.
    let p = call_api(
        &mut app.world,
        "rpg.brew_preview",
        json!({"ingredients": ["woundwort", "healing_moss"], "base": "water",
               "station": "Vell's herb table"}),
    )
    .unwrap();
    assert_eq!(p["name"], "Mending draught", "{p}");
    assert_eq!(p["quality"], "Common", "a Novice's cap: {p}");
    assert_eq!(p["best"], "Fine", "one better at the heart: {p}");
    assert_eq!(p["wild"], false);

    let r = brew(&mut app, &["woundwort", "healing_moss"], "centre", 0.5);
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["item"], "mending_draught");
    assert_eq!(r["quality"], "Fine");
    assert_eq!(r["recipe"], "mending_draught");
    assert_eq!(r["effects"], json!(["Heal"]));
    let b = bag(&app, e);
    assert_eq!(b.count_quality("mending_draught", Quality::Fine), 1);
    assert_eq!(b.count("woundwort"), 1, "one of each went in");
    assert_eq!(b.count("healing_moss"), 1);
    // Brewing taught every effect of both.
    let known = app.world.get::<KnownEffects>(e).unwrap();
    assert_eq!(known.learned.get("woundwort"), Some(&4));

    // Inside the window but off the heart: as good as a Novice gets.
    let r = brew(&mut app, &["woundwort", "healing_moss"], "window", 0.5);
    assert_eq!(r["quality"], "Common", "{r}");

    // The Fine one is drunk first, and heals a quarter again as much (25 -> 31.25).
    let before = app.world.get::<Vitals>(e).unwrap().healing;
    let used = call_api(
        &mut app.world,
        "rpg.use_item",
        json!({"item": "mending_draught"}),
    )
    .unwrap();
    assert_eq!(used["ok"], true, "{used}");
    let healed = app.world.get::<Vitals>(e).unwrap().healing - before;
    assert!((healed - 31.25).abs() < 1e-3, "{healed}");
    let b = bag(&app, e);
    assert_eq!(b.count_quality("mending_draught", Quality::Fine), 0);
    assert_eq!(b.count_quality("mending_draught", Quality::Common), 1);

    // The rules and the story hear of it.
    app.update();
    let seen = app.world.resource::<Seen>();
    assert!(seen.events.iter().any(|ev| matches!(ev,
        RpgEvent::Crafted { item, quality, craft, .. }
            if item == "mending_draught" && quality == "Fine" && craft == "alchemy")));
    assert!(
        seen.story
            .iter()
            .any(|s| s.kind == "craft" && s.item.ends_with("mending_draught")),
        "{:?}",
        seen.story
    );
}

#[test]
fn a_clash_goes_wild_and_a_brew_left_too_long_spoils() {
    let mut app = app();
    let e = hero(&mut app);
    station(&mut app, "Vell's herb table", Tier::Public, &["bench"]);
    for item in ["woundwort", "healing_moss", "wolfsbane"] {
        give(&mut app, item, 2);
    }
    // Woundwort and healing moss share Heal; wolfsbane carries Harm: they clash.
    let p = call_api(
        &mut app.world,
        "rpg.brew_preview",
        json!({"ingredients": ["woundwort", "healing_moss", "wolfsbane"]}),
    )
    .unwrap();
    assert_eq!(p["wild"], true, "{p}");
    assert_eq!(p["clashes"], json!([["Heal", "Harm"]]));
    let r = brew(
        &mut app,
        &["woundwort", "healing_moss", "wolfsbane"],
        "window",
        0.0,
    );
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["wild"], true);
    assert_eq!(r["item"], "brew_heal", "the first effect for a roll of 0");
    // Without the wolfsbane, left on the flame too long: nothing but a burnt pot.
    let r = brew(&mut app, &["woundwort", "healing_moss"], "late", 0.5);
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["spoiled"], true);
    assert_eq!(r["quality"], Value::Null);
    let b = bag(&app, e);
    assert_eq!(b.count("woundwort"), 0, "spoiled: the ingredients are gone");
    assert_eq!(b.count("mending_draught"), 0);
    // Nothing left to brew with.
    let r = brew(&mut app, &["woundwort", "healing_moss"], "centre", 0.5);
    assert_eq!(r["ok"], false);
    app.update();
    let seen = app.world.resource::<Seen>();
    assert!(
        seen.events
            .iter()
            .any(|ev| matches!(ev, RpgEvent::Spoiled { item, .. } if item == "mending_draught"))
    );
}

#[test]
fn a_dirk_forged_fine_hits_harder() {
    let mut app = app();
    let e = hero(&mut app);
    station(
        &mut app,
        "Westend anvil",
        Tier::Public,
        &["smelter", "anvil", "workbench", "rack"],
    );
    // Nothing to forge with yet.
    let r = call_api(
        &mut app.world,
        "rpg.craft",
        json!({"recipe": "dirk", "station": "Westend anvil", "timing": "centre"}),
    )
    .unwrap();
    assert_eq!(r["ok"], false, "{r}");
    assert!(r["why"].as_str().unwrap().contains("Steel ingot"), "{r}");
    give(&mut app, "steel_ingot", 1);
    give(&mut app, "leather_strip", 1);
    let list = call_api(
        &mut app.world,
        "rpg.recipes",
        json!({"craft": "smithing", "station": "Westend anvil"}),
    )
    .unwrap();
    let dirk = list["recipes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "dirk")
        .cloned()
        .unwrap();
    assert_eq!(dirk["can"], true, "{dirk}");
    let r = call_api(
        &mut app.world,
        "rpg.craft",
        json!({"recipe": "dirk", "station": "Westend anvil", "timing": "centre"}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["quality"], "Fine");
    assert_eq!(r["hours"], 1.0);
    // A herb table makes no blades.
    station(&mut app, "Vell's herb table", Tier::Public, &["bench"]);
    give(&mut app, "steel_ingot", 1);
    give(&mut app, "leather_strip", 1);
    let r = call_api(
        &mut app.world,
        "rpg.craft",
        json!({"recipe": "dirk", "station": "Vell's herb table"}),
    )
    .unwrap();
    assert_eq!(r["why"], "Made at a forge", "{r}");

    call_api(&mut app.world, "rpg.equip", json!({"item": "dirk"})).unwrap();
    app.update();
    let stats = app.world.get::<CharacterStats>(e).unwrap();
    let plain = 9.0 * stats.damage_mult;
    assert!(
        (stats.melee_damage - plain * 1.15).abs() < 1e-3,
        "a Fine dirk: {} against {plain}",
        stats.melee_damage
    );
    // A Fine blade is worth twice as much.
    let records = app.world.resource::<RpgRecords>();
    let def = records.items.get("dirk").unwrap();
    assert_eq!(
        craft::value_of(def, Quality::Fine),
        craft::value_of(def, Quality::Common) * 2
    );
}

#[test]
fn a_herb_patch_gives_and_grows_back_and_tasting_teaches() {
    let mut app = app();
    let e = hero(&mut app);
    app.world.insert_resource(GameClock::default());
    let patch = app
        .world
        .spawn((
            Name::new("Woundwort by the gate"),
            Gatherable::herb("woundwort", "woundwort", 2, 3, 3.0),
        ))
        .id();
    let r = call_api(
        &mut app.world,
        "rpg.gather",
        json!({"target": "Woundwort by the gate"}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    let got = bag(&app, e).count("woundwort");
    assert!((2..=3).contains(&got), "{got}");
    let again = call_api(
        &mut app.world,
        "rpg.gather",
        json!({"target": "Woundwort by the gate"}),
    )
    .unwrap();
    assert_eq!(again["ok"], false, "picked bare: {again}");
    // Three days on it has grown back.
    app.world.resource_mut::<GameClock>().seconds += 3.0 * 24.0 * 3600.0 + 1.0;
    let r = call_api(
        &mut app.world,
        "rpg.gather",
        json!({"target": "Woundwort by the gate"}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(app.world.get::<Gatherable>(patch).unwrap().times, 2);

    // A Novice knows nothing of it until it is tasted: then its first effect.
    let k = call_api(&mut app.world, "rpg.known", json!({"item": "woundwort"})).unwrap();
    assert_eq!(k["effects"][0], json!(["Heal", false]), "{k}");
    let t = call_api(&mut app.world, "rpg.taste", json!({"item": "woundwort"})).unwrap();
    assert_eq!(t["effect"], "Heal", "{t}");
    let k = call_api(&mut app.world, "rpg.known", json!({"item": "woundwort"})).unwrap();
    assert_eq!(k["effects"][0], json!(["Heal", true]));
    assert_eq!(k["effects"][1], json!(["Mend", false]));
    // An Apprentice sees the second without tasting.
    train(&mut app, "alchemy", 25);
    let k = call_api(&mut app.world, "rpg.known", json!({"item": "woundwort"})).unwrap();
    assert_eq!(k["effects"][1], json!(["Mend", true]), "{k}");
    // A skinning knife is needed for a body.
    let wolf = app
        .world
        .spawn((
            Name::new("Dead wolf"),
            Gatherable {
                verb: "Skin".into(),
                name: "the wolf".into(),
                yields: vec![craft::Yield {
                    item: "wolf_pelt".into(),
                    min: 1,
                    max: 1,
                }],
                tool: Some("knife".into()),
                regrow_days: 0.0,
                ..Default::default()
            },
        ))
        .id();
    let r = call_api(&mut app.world, "rpg.gather", json!({"target": "Dead wolf"})).unwrap();
    if bag(&app, e)
        .stacks
        .iter()
        .all(|s| !s.item.contains("knife") && !s.item.contains("dagger") && s.item != "dirk")
    {
        assert_eq!(r["ok"], false, "{r}");
        give(&mut app, "kitchen_knife", 1);
        let r = call_api(&mut app.world, "rpg.gather", json!({"target": "Dead wolf"})).unwrap();
        assert_eq!(r["ok"], true, "{r}");
    }
    assert_eq!(bag(&app, e).count("wolf_pelt"), 1);
    assert!(
        !app.world.get::<Gatherable>(wolf).unwrap().ready(1e9),
        "once"
    );
}

#[test]
fn the_records_hold_every_recipe_together() {
    let r = RpgRecords::base();
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert!(r.recipes.len() >= 80, "{}", r.recipes.len());
    for craft in ["alchemy", "smithing", "cooking", "leatherwork"] {
        assert!(
            r.recipes.values().any(|x| x.craft == craft),
            "no {craft} recipes"
        );
    }
    // Every named alchemy potion brews from its own ingredients, without clashing.
    for x in r
        .recipes
        .values()
        .filter(|x| x.craft == "alchemy" && !x.exact)
    {
        let ins: Vec<String> = x.inputs.iter().map(|i| i.item.clone()).collect();
        if !(2..=3).contains(&ins.len()) || x.inputs.iter().any(|i| i.item.starts_with('#')) {
            continue;
        }
        let b = craft::brew_of(&r, &ins, &x.base, Rank::Master, 0.5)
            .unwrap_or_else(|e| panic!("{}: {e}", x.id));
        assert!(!b.wild, "{} clashes", x.id);
        assert_eq!(b.item, x.output, "{}", x.id);
    }
}
