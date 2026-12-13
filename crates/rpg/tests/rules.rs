//! The RPG rules in a running world: characters made through the API, blows that teach,
//! wounds that take health and kill once, pickups and chests that go into belongings,
//! equipment that writes the combat contract and the look.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::*;
use engine_world::character::Appearance;
use engine_world::combat::{CombatSkills, ItemClass, Loadout};
use engine_world::{
    DamageEvent, DamageKind, Died, Interact, Interactable, Interactor, WorldPlugin,
};
use serde_json::json;

#[derive(Resource, Default)]
struct Seen {
    died: Vec<Died>,
    events: Vec<RpgEvent>,
}

fn collect(mut died: MessageReader<Died>, mut ev: MessageReader<RpgEvent>, mut seen: ResMut<Seen>) {
    seen.died.extend(died.read().copied());
    seen.events.extend(ev.read().cloned());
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
            Appearance::default(),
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

#[test]
fn a_new_character_is_ordinary() {
    let mut app = app();
    let e = hero(&mut app);
    let sheet = call_api(&mut app.world, "rpg.describe", json!({})).unwrap();
    assert_eq!(sheet["level"], 1);
    assert_eq!(sheet["attributes"]["strength"], 5);
    assert_eq!(sheet["attributes"]["agility"], 5);
    let v = app.world.get::<Vitals>(e).unwrap();
    // 60 + 10·5 + 2·1, 40 + 6·(5 + 5), 20 + 8·4, 20 + 5·5.
    assert_eq!(v.max_health, 112.0);
    assert_eq!(v.max_stamina, 100.0);
    assert_eq!(v.max_mana, 52.0);
    assert_eq!(v.max_poise, 45.0);
    let stats = app.world.get::<CharacterStats>(e).unwrap();
    assert_eq!(stats.carry_limit_kg, 55.0);
    assert_eq!(stats.weapon_skill, "spears");
    // Pitchfork 14, untrained spears ×0.75, Strength 5 ×1.
    assert!(
        (stats.melee_damage - 10.5).abs() < 1e-3,
        "{}",
        stats.melee_damage
    );
    let money = app.world.get::<Belongings>(e).unwrap().chits;
    assert_eq!(money, 160, "6 marks and 10 for keeping nothing");
    // The kit is worn: the look follows it, the hands hold the pitchfork.
    let look = app.world.get::<Appearance>(e).unwrap();
    assert_eq!(look.outfit.top, "shirt");
    let l = app.world.get::<Loadout>(e).unwrap();
    assert_eq!(l.main, ItemClass::Spear);
    assert!(l.two_handed);
    let cs = app.world.get::<CombatSkills>(e).unwrap();
    assert_eq!(cs.skill(ItemClass::Spear), 0.0);
    assert!((cs.skill(ItemClass::None) - 0.0).abs() < 1e-6);
}

#[test]
fn blows_teach_and_wounds_kill_once() {
    let mut app = app();
    let e = hero(&mut app);
    let foe = app
        .world
        .spawn((
            Name::new("Bandit"),
            Attributes::default(),
            Vitals::default(),
        ))
        .id();
    for _ in 0..6 {
        app.world.write_message(DamageEvent {
            target: foe,
            amount: 25.0,
            kind: DamageKind::Pierce,
            point: DVec3::ZERO,
            impulse: Vec3::ZERO,
            source: Some(e),
        });
        app.update();
    }
    let v = app.world.get::<Vitals>(foe).unwrap();
    assert!(v.down);
    assert_eq!(v.health, 0.0);
    app.update();
    let seen = app.world.resource::<Seen>();
    assert_eq!(
        seen.died.iter().filter(|d| d.entity == foe).count(),
        1,
        "Died once"
    );
    let spears = app.world.get::<Skills>(e).unwrap().level("spears");
    assert!(
        spears >= 3,
        "a few blows teach an untrained spearman: {spears}"
    );
    assert!(
        seen.events
            .iter()
            .any(|ev| matches!(ev, RpgEvent::SkillRaised { skill, .. } if skill == "spears"))
    );
}

/// A blow past all health (a story's "killed outright") teaches no more than a heavy blow.
#[test]
fn a_blow_past_all_health_teaches_like_a_heavy_one() {
    let mut app = app();
    let e = hero(&mut app);
    let foe = app
        .world
        .spawn((Name::new("Wolf"), Attributes::default(), Vitals::default()))
        .id();
    app.world.write_message(DamageEvent {
        target: foe,
        amount: 1.0e5,
        kind: DamageKind::Pierce,
        point: DVec3::ZERO,
        impulse: Vec3::ZERO,
        source: Some(e),
    });
    app.update();
    app.update();
    let spears = app.world.get::<Skills>(e).unwrap().level("spears");
    assert!(spears <= 6, "one blow, however hard: {spears}");
}

#[test]
fn easy_repeats_teach_less_and_new_things_more() {
    let mut app = app();
    let _ = hero(&mut app);
    let first = call_api(
        &mut app.world,
        "rpg.use_skill",
        json!({"skill": "lockcraft", "xp": 10, "difficulty": 0, "subject": "lock:barn"}),
    )
    .unwrap();
    let mut last = 0.0;
    for _ in 0..10 {
        let r = call_api(
            &mut app.world,
            "rpg.use_skill",
            json!({"skill": "lockcraft", "xp": 10, "difficulty": 0, "subject": "lock:barn"}),
        )
        .unwrap();
        last = r["gained"]["xp"].as_f64().unwrap();
    }
    let new = call_api(
        &mut app.world,
        "rpg.use_skill",
        json!({"skill": "lockcraft", "xp": 10, "difficulty": 0, "subject": "lock:cellar"}),
    )
    .unwrap();
    let first = first["gained"]["xp"].as_f64().unwrap();
    let new = new["gained"]["xp"].as_f64().unwrap();
    assert!(
        last < first * 0.5,
        "the tenth easy repeat teaches much less: {first} → {last}"
    );
    assert!(
        new > last * 3.0,
        "a lock never met teaches more: {new} vs {last}"
    );
}

#[test]
fn pickups_and_chests_go_into_belongings() {
    let mut app = app();
    let e = hero(&mut app);
    let sword = call_api(
        &mut app.world,
        "rpg.spawn_item",
        json!({"item": "arming_sword", "at": [1.0, 1.0, 0.0], "owner": "Miller Ost"}),
    )
    .unwrap()["entity"]
        .as_u64()
        .unwrap();
    let sword = Entity::from_bits(sword);
    let chest = app
        .world
        .spawn((
            Name::new("Farm chest"),
            Transform::from_translation(DVec3::new(2.0, 1.0, 0.0)),
            ItemContainer {
                seed: 7,
                ..ItemContainer::with_loot("Chest", "valley_farm_chest")
            },
        ))
        .id();
    app.update();
    assert_eq!(
        app.world.get::<Interactable>(sword).unwrap().verb,
        "Steal Arming sword"
    );
    assert_eq!(
        app.world.get::<Interactable>(chest).unwrap().verb,
        "Search Chest"
    );
    let expect = engine_rpg::loot::roll(
        app.world.resource::<RpgRecords>(),
        "valley_farm_chest",
        1,
        7,
    );
    for target in [sword, chest] {
        app.world.write_message(Interact {
            actor: e,
            target,
            from: DVec3::ZERO,
        });
        app.update();
    }
    app.update();
    assert!(
        app.world.get_entity(sword).is_err(),
        "taken pickups are gone"
    );
    let bag = app.world.get::<Belongings>(e).unwrap();
    assert_eq!(bag.count("arming_sword"), 1);
    assert!(
        bag.stacks
            .iter()
            .any(|s| s.item == "arming_sword" && s.stolen_from.as_deref() == Some("Miller Ost"))
    );
    for (item, n) in &expect {
        if item != "chit" {
            assert!(bag.count(item) >= *n, "{item} ×{n} from the chest");
        }
    }
    let c = app.world.get::<ItemContainer>(chest).unwrap();
    assert!(c.rolled && c.stacks.is_empty());
    assert_eq!(
        app.world.get::<Interactable>(chest).unwrap().verb,
        "Chest (empty)"
    );
    let seen = app.world.resource::<Seen>();
    assert!(
        seen.events
            .iter()
            .any(|ev| matches!(ev, RpgEvent::Stole { owner, .. } if owner == "Miller Ost"))
    );
}

#[test]
fn equipment_writes_the_combat_contract_and_the_look() {
    let mut app = app();
    let e = hero(&mut app);
    for (item, n) in [
        ("arming_sword", 1),
        ("round_shield", 1),
        ("mail_shirt", 1),
        ("mail_coif", 1),
    ] {
        let r = call_api(
            &mut app.world,
            "rpg.give",
            json!({"item": item, "count": n}),
        )
        .unwrap();
        assert_eq!(r["ok"], true);
    }
    for item in ["arming_sword", "round_shield", "mail_shirt", "mail_coif"] {
        call_api(&mut app.world, "rpg.equip", json!({"item": item})).unwrap();
    }
    app.update();
    let l = *app.world.get::<Loadout>(e).unwrap();
    assert_eq!(
        (l.main, l.off, l.two_handed),
        (ItemClass::OneHandedBlade, ItemClass::Shield, false)
    );
    let look = app.world.get::<Appearance>(e).unwrap();
    assert_eq!(look.outfit.top, "mail");
    assert_eq!(look.headgear, "mail_coif");
    let stats = app.world.get::<CharacterStats>(e).unwrap().clone();
    assert_eq!(stats.armour[2], 14.0, "mail shirt on the body");
    assert_eq!(stats.armour[0], 12.0, "coif on the head");
    assert_eq!(stats.armour[1], 12.0, "and the neck");
    assert_eq!(stats.armour_weight, engine_rpg::items::ArmourWeight::Medium);
    assert!(stats.costs.sneak < 0.0);
    let v = app.world.get::<Vitals>(e).unwrap();
    assert!(v.max_poise > 45.0, "armour adds poise: {}", v.max_poise);
}

#[test]
fn training_and_trade_cost_money() {
    let mut app = app();
    let e = hero(&mut app);
    let before = app.world.get::<Belongings>(e).unwrap().chits;
    let r = call_api(
        &mut app.world,
        "rpg.train",
        json!({"skill": "persuasion", "points": 2}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["chits"], 2 + 4, "2 chits per point of the new level");
    assert_eq!(app.world.get::<Belongings>(e).unwrap().chits, before - 6);
    assert_eq!(app.world.get::<Skills>(e).unwrap().level("persuasion"), 2);
    let r = call_api(
        &mut app.world,
        "rpg.train",
        json!({"skill": "persuasion", "points": 4}),
    )
    .unwrap();
    assert_eq!(r["ok"], false, "five points a level");
    // A reward: First Blood trains two skills to 25 for nothing.
    let chits = app.world.get::<Belongings>(e).unwrap().chits;
    let r = call_api(
        &mut app.world,
        "rpg.train_free",
        json!({"skills": ["unarmed", "one_handed_blades", "no_such_skill"], "to": 25}),
    )
    .unwrap();
    assert_eq!(r["levels"]["unarmed"], 25, "{r}");
    assert_eq!(r["unknown"], json!(["no_such_skill"]));
    let skills = app.world.get::<Skills>(e).unwrap();
    assert_eq!(skills.level("one_handed_blades"), 25);
    assert_eq!(skills.level("persuasion"), 2, "others untouched");
    assert_eq!(app.world.get::<Belongings>(e).unwrap().chits, chits, "free");
    let m = app
        .world
        .spawn((
            Name::new("Miller Ost"),
            Merchant {
                stock: vec![Stack::new("ration", 5)],
                ..Default::default()
            },
        ))
        .id();
    let r = call_api(
        &mut app.world,
        "rpg.buy",
        json!({"merchant": "Miller Ost", "item": "ration", "count": 2}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(app.world.get::<Belongings>(e).unwrap().count("ration"), 2);
    assert_eq!(app.world.get::<Merchant>(m).unwrap().stock[0].count, 3);
    let r = call_api(&mut app.world, "rpg.pay", json!({"amount": 100000})).unwrap();
    assert_eq!(r["ok"], false);
    let check = call_api(
        &mut app.world,
        "rpg.check",
        json!({"skill": "persuasion", "difficulty": 40}),
    )
    .unwrap();
    let c = check["chance"].as_f64().unwrap();
    assert!(
        c > 0.02 && c < 0.5,
        "a nobody rarely talks a hard case round: {c}"
    );
    let facts = call_api(&mut app.world, "rpg.facts", json!({})).unwrap();
    assert_eq!(facts["facts"]["skill_persuasion"], 2);
    assert_eq!(facts["facts"]["origin"], "valley_hand");
    assert_eq!(facts["facts"]["has_ration"], 2);
}

#[test]
fn levels_come_from_skill_points() {
    let mut app = app();
    let e = hero(&mut app);
    // 25·(1+3) = 100 character xp for level 2: skill points worth their new level.
    for _ in 0..40 {
        call_api(
            &mut app.world,
            "rpg.use_skill",
            json!({"skill": "athletics", "xp": 400}),
        )
        .unwrap();
    }
    let p = app.world.get::<Progress>(e).unwrap();
    assert!(p.level >= 2, "level {}", p.level);
    assert!(p.attribute_points >= 1);
    let r = call_api(
        &mut app.world,
        "rpg.raise_attribute",
        json!({"attribute": "endurance"}),
    )
    .unwrap();
    assert_eq!(r["ok"], true);
    assert_eq!(app.world.get::<Attributes>(e).unwrap().endurance, 6);
    // The record of a level 25 skill choice waits until chosen.
    call_api(
        &mut app.world,
        "rpg.breakthrough",
        json!({"skill": "one_handed_blades", "points": 50}),
    )
    .unwrap();
    let sheet = call_api(&mut app.world, "rpg.describe", json!({})).unwrap();
    assert!(
        sheet["perk_choices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["skill"] == "one_handed_blades"),
        "{}",
        sheet["perk_choices"]
    );
    call_api(
        &mut app.world,
        "rpg.choose_perk",
        json!({"skill": "one_handed_blades", "perk": "duellist"}),
    )
    .unwrap();
    assert!(
        call_api(
            &mut app.world,
            "rpg.choose_perk",
            json!({"skill": "one_handed_blades", "perk": "shieldmate"})
        )
        .is_err()
    );
    let s = app.world.get::<Skills>(e).unwrap();
    assert!(
        s.has_perk("one_handed_blades", "riposte"),
        "the Apprentice perk opens on its own"
    );
    assert!(s.has_perk("one_handed_blades", "duellist"));
}

#[test]
fn state_round_trips_through_the_registry() {
    // What a save stores: every state type as JSON, and back.
    let mut app = app();
    let e = hero(&mut app);
    call_api(
        &mut app.world,
        "rpg.give",
        json!({"item": "healing_potion", "count": 3}),
    )
    .unwrap();
    call_api(
        &mut app.world,
        "rpg.use_skill",
        json!({"skill": "sneak", "xp": 50, "subject": "x"}),
    )
    .unwrap();
    app.update();
    let registry = app.world.resource::<TypeRegistry>().clone();
    let names = ["Attributes", "Vitals", "Skills", "Progress", "Belongings"];
    let saved: Vec<_> = names
        .iter()
        .map(|n| {
            let entry = registry.component_or_err(n).unwrap();
            (n, (entry.get)(&app.world, e).unwrap())
        })
        .collect();
    let other = app.world.spawn_empty().id();
    for (n, v) in &saved {
        let entry = registry.component_or_err(n).unwrap();
        (entry.insert)(&mut app.world, other, v.clone()).unwrap();
    }
    assert_eq!(app.world.get::<Skills>(other), app.world.get::<Skills>(e));
    assert_eq!(
        app.world.get::<Belongings>(other).unwrap().stacks,
        app.world.get::<Belongings>(e).unwrap().stacks
    );
    assert_eq!(
        app.world.get::<Progress>(other),
        app.world.get::<Progress>(e)
    );
}

#[derive(Resource, Default)]
struct Stories(Vec<engine_world::StoryEvent>);

fn stories(mut ev: MessageReader<engine_world::StoryEvent>, mut seen: ResMut<Stories>) {
    seen.0.extend(ev.read().cloned());
}

#[test]
fn quests_hear_of_it_and_waits_heal() {
    let mut app = app();
    app.world.init_resource::<Stories>();
    app.add_systems(Last, stories);
    app.world
        .insert_resource(engine_world::GameClock::at(0, 20.0));
    let e = hero(&mut app);
    call_api(&mut app.world, "rpg.give", json!({"item": "iron_key"})).unwrap();
    app.world.write_message(DamageEvent {
        target: e,
        amount: 60.0,
        kind: DamageKind::Slash,
        point: DVec3::ZERO,
        impulse: Vec3::ZERO,
        source: None,
    });
    app.update();
    let hurt = app.world.get::<Vitals>(e).unwrap().health;
    assert!(hurt < 60.0, "{hurt}");
    let r = call_api(&mut app.world, "rpg.rest", json!({"hours": 8, "bed": true})).unwrap();
    assert_eq!(r["ok"], true);
    app.update();
    app.update();
    let v = app.world.get::<Vitals>(e).unwrap();
    assert_eq!(v.health, v.max_health, "a night's sleep heals");
    assert!(app.world.get::<Progress>(e).unwrap().rested_s > 11.0 * 3600.0);
    let hour = app
        .world
        .resource::<engine_world::GameClock>()
        .total_hours();
    assert!(
        hour >= 28.0,
        "the clock jumped from 20:00 to the next morning: {hour}"
    );
    let took = app
        .world
        .resource::<Stories>()
        .0
        .iter()
        .any(|s| s.kind == "take" && s.item == "item.iron_key" && s.actor == Some(e));
    assert!(took, "{:?}", app.world.resource::<Stories>().0);
}

#[test]
fn follows_the_engine_records() {
    let mut app = App::new();
    let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");
    app.world
        .insert_resource(engine_world::records::RecordsConfig {
            load_at_startup: true,
            root: Some(assets.into()),
        });
    app.add_plugins((WorldPlugin, RpgPlugin::default()));
    app.update();
    app.update();
    let r = app.world.resource::<RpgRecords>();
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert_eq!(r.skills.len(), 42);
    let loaded = app.world.resource::<engine_world::records::Records>();
    assert!(loaded.get("item", "arming_sword").unwrap().sources[0].starts_with("records/rpg/"));
}

#[test]
fn a_bandage_stops_a_bite_bleeding() {
    use engine_world::combat::{BodyInjuries, BodyZone};
    let mut app = app();
    app.world.init_resource::<Stories>();
    app.add_systems(Last, stories);
    let e = hero(&mut app);
    let mut bitten = BodyInjuries::default();
    bitten.get_mut(BodyZone::ShinL).bleeding = 0.6;
    bitten.get_mut(BodyZone::ShinL).wound = 0.3;
    app.world.entity_mut(e).insert(bitten);
    call_api(
        &mut app.world,
        "rpg.give",
        json!({"item": "bandage", "count": 2}),
    )
    .unwrap();
    call_api(&mut app.world, "rpg.give", json!({"item": "apple"})).unwrap();
    let ate = call_api(&mut app.world, "rpg.use_item", json!({"item": "apple"})).unwrap();
    assert_eq!(ate["stopped_bleeding"], false, "an apple is no bandage");
    let bound = call_api(&mut app.world, "rpg.use_item", json!({"item": "bandage"})).unwrap();
    assert_eq!(bound["stopped_bleeding"], true);
    let inj = app.world.get::<BodyInjuries>(e).unwrap();
    assert_eq!(inj.get(BodyZone::ShinL).bleeding, 0.0);
    assert_eq!(
        inj.get(BodyZone::ShinL).wound,
        0.3,
        "the bite stays, closed"
    );
    assert!(
        app.world.get::<Vitals>(e).unwrap().healing > 0.0,
        "and it heals a little"
    );
    let again = call_api(&mut app.world, "rpg.use_item", json!({"item": "bandage"})).unwrap();
    assert_eq!(again["ok"], true);
    assert_eq!(again["stopped_bleeding"], false, "nothing left to stop");
    // The story hears it ("Bandage the bite": a `use` of item.bandage).
    app.update();
    let used: Vec<_> = app
        .world
        .resource::<Stories>()
        .0
        .iter()
        .filter(|s| s.kind == "use")
        .map(|s| s.item.as_str())
        .collect();
    assert_eq!(used, ["item.apple", "item.bandage", "item.bandage"]);
    let toasts: Vec<_> = app
        .world
        .resource::<Seen>()
        .events
        .iter()
        .filter(|ev| matches!(ev, RpgEvent::Used { .. }))
        .map(|ev| ev.text(&RpgRecords::base()))
        .collect();
    assert_eq!(toasts[1], "The bleeding stops");
}

/// A skill book teaches once (Daggerfall's and Skyrim's skill books): read the first time, its
/// skill rises by the book's points; read again, nothing. Using it reads it and keeps it. A
/// book on a shelf is read where it lies; one not carried can't be read from the pack. The
/// story hears each reading.
#[test]
fn a_book_teaches_once_and_is_kept() {
    let mut app = app();
    app.world.init_resource::<Stories>();
    app.add_systems(Last, stories);
    let e = hero(&mut app);
    let records = RpgRecords::base();
    let book = &records.items["a_hedge_herbal"];
    assert_eq!(book.category, "document");
    let t = book.teaches.clone().expect("the herbal teaches");
    assert_eq!((t.skill.as_str(), t.levels), ("alchemy", 2));
    let level = |app: &App| app.world.get::<Skills>(e).unwrap().level("alchemy");
    let before = level(&app);
    let r = call_api(
        &mut app.world,
        "rpg.read",
        json!({"item": "a_hedge_herbal"}),
    )
    .unwrap();
    assert_eq!(r["ok"], false, "not carried: {r}");
    let r = call_api(
        &mut app.world,
        "rpg.read",
        json!({"item": "a_hedge_herbal", "shelf": true}),
    )
    .unwrap();
    assert_eq!(r["taught"], json!({"skill": "alchemy", "levels": 2}), "{r}");
    assert_eq!(level(&app), before + 2);
    call_api(
        &mut app.world,
        "rpg.give",
        json!({"item": "a_hedge_herbal"}),
    )
    .unwrap();
    let r = call_api(
        &mut app.world,
        "rpg.use_item",
        json!({"item": "a_hedge_herbal"}),
    )
    .unwrap();
    assert_eq!(r["ok"], true);
    assert_eq!(r["taught"], serde_json::Value::Null, "only once: {r}");
    assert_eq!(level(&app), before + 2);
    let bag = app.world.get::<Belongings>(e).unwrap();
    assert_eq!(bag.count("a_hedge_herbal"), 1, "reading doesn't use it up");
    app.update();
    let read: Vec<_> = app
        .world
        .resource::<Stories>()
        .0
        .iter()
        .filter(|s| s.kind == "read")
        .map(|s| s.item.as_str())
        .collect();
    assert_eq!(read, ["item.a_hedge_herbal", "item.a_hedge_herbal"]);
    let r = call_api(
        &mut app.world,
        "rpg.read",
        json!({"item": "apple", "shelf": true}),
    )
    .unwrap();
    assert_eq!(r["ok"], false, "{r}");
    // Every book in the records teaches a skill that exists, or nothing.
    for (id, def) in &records.items {
        if let Some(t) = &def.teaches {
            assert!(
                records.skills.contains_key(&t.skill),
                "{id} teaches {}",
                t.skill
            );
            assert!(t.levels > 0 && t.levels <= 5, "{id}");
        }
    }
}

#[test]
fn a_guard_takes_back_stolen_goods_and_jail_costs_progress_not_points() {
    let mut app = app();
    app.world
        .insert_resource(engine_world::GameClock::at(0, 9.0));
    let e = hero(&mut app);
    let records = app.world.resource::<RpgRecords>().clone();
    {
        let mut bag = app.world.get_mut::<Belongings>(e).unwrap();
        bag.add(&records, "arming_sword", 1, Some("Miller Ost"))
            .unwrap();
        bag.add(&records, "cheese_wedge", 3, Some("Wenna Kell"))
            .unwrap();
        bag.add(&records, "cheese_wedge", 2, None).unwrap();
    }
    let r = call_api(
        &mut app.world,
        "rpg.confiscate",
        json!({"owner": "Miller Ost"}),
    )
    .unwrap();
    assert_eq!(r["ok"], true);
    let taken = r["taken"].as_array().unwrap();
    assert_eq!(taken.len(), 1, "{r}");
    assert_eq!(taken[0]["item"], "arming_sword");
    assert_eq!(taken[0]["owner"], "Miller Ost");
    assert!(taken[0]["value_chits"].as_u64().unwrap() > 0, "{r}");
    let bag = app.world.get::<Belongings>(e).unwrap();
    assert!(
        bag.stacks
            .iter()
            .all(|s| s.item != "arming_sword" || s.stolen_from.is_none())
    );
    assert_eq!(
        bag.count("cheese_wedge"),
        5,
        "Wenna's cheese is still carried"
    );
    let r = call_api(&mut app.world, "rpg.confiscate", json!({})).unwrap();
    assert_eq!(r["taken"][0]["count"], 3, "{r}");
    let bag = app.world.get::<Belongings>(e).unwrap();
    assert_eq!(bag.count("cheese_wedge"), 2, "the cheese bought stays");
    assert!(bag.stacks.iter().all(|s| s.stolen_from.is_none()));

    // Two skills part-way to their next point.
    let ids: Vec<String> = records.skills.keys().take(2).cloned().collect();
    {
        let mut skills = app.world.get_mut::<Skills>(e).unwrap();
        for s in skills.skills.values_mut() {
            s.xp = 0.0;
        }
        for (i, id) in ids.iter().enumerate() {
            let s = skills.skills.entry(id.clone()).or_default();
            s.level = 12 + i as u32;
            s.xp = 4.0;
        }
    }
    let before = app.world.get::<Skills>(e).unwrap().clone();
    let r = call_api(&mut app.world, "rpg.jail", json!({"days": 3})).unwrap();
    assert_eq!(r["ok"], true);
    assert_eq!(r["days"], 3);
    let lost = r["lost"].as_array().unwrap();
    assert_eq!(lost.len(), 2, "one skill a day while any has progress: {r}");
    app.update();
    app.update();
    let after = app.world.get::<Skills>(e).unwrap();
    for (id, s) in &before.skills {
        let now = &after.skills[id];
        assert_eq!(now.level, s.level, "{id} keeps its points");
        assert_eq!(now.xp, 0.0, "{id} lost its progress");
    }
    let hours = app
        .world
        .resource::<engine_world::GameClock>()
        .total_hours();
    assert!(hours >= 9.0 + 72.0, "three days served: {hours}");
}
