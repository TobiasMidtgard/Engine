//! Thievery in a running world: a locked strongbox that asks for its key or the pins, picks that
//! snap, a door locked by the story and opened with its key, and hands in someone's pockets.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::thievery::{self, PickNote};
use engine_rpg::*;
use engine_world::{Interact, Interactable, Interactor, StoryEvent, WorldPlugin};
use serde_json::json;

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

fn press_e(app: &mut App, actor: Entity, target: Entity) {
    app.world.write_message(Interact {
        actor,
        target,
        from: DVec3::ZERO,
    });
    app.update();
    app.update();
}

/// A skill's level and xp toward the next point.
fn learnt(app: &App, e: Entity, skill: &str) -> (u32, f32) {
    let s = app.world.get::<Skills>(e).unwrap();
    (s.level(skill), s.skills.get(skill).map_or(0.0, |k| k.xp))
}

/// Lifts each pin in turn and lets the binding one go at the line, as a patient hand does.
fn pick_carefully(s: &mut thievery::PickSession) -> u32 {
    let mut snapped = 0;
    for _ in 0..400_000 {
        if s.opened {
            break;
        }
        match s.step(1.0 / 240.0, true) {
            Some(PickNote::Broke) => snapped += 1,
            Some(_) => {}
            None => match s.note {
                Some(PickNote::AtLine) => {
                    s.step(1.0 / 240.0, false);
                }
                Some(PickNote::Loose) if s.lift[s.at] >= 1.0 => s.move_to((s.at + 1) % s.pins()),
                _ => {}
            },
        }
        if s.set[s.at] && !s.opened {
            s.move_to((s.at + 1) % s.pins());
        }
    }
    snapped
}

#[test]
fn a_locked_strongbox_wants_its_key_or_the_pins_and_stays_open() {
    let mut app = app();
    let e = hero(&mut app);
    let chest = app
        .world
        .spawn((
            Name::new("Strongbox"),
            Transform::from_translation(DVec3::new(1.0, 0.5, 0.0)),
            ItemContainer {
                label: "Strongbox".into(),
                stacks: vec![Stack::new("ring", 1)],
                owner: Some("Miller Ost".into()),
                lock: 40,
                rolled: true,
                ..Default::default()
            },
        ))
        .id();
    app.update();
    let lock = app.world.get::<Lock>(chest).cloned().expect("a lock");
    assert!(lock.locked && lock.level == 40);
    assert_eq!(lock.owner.as_deref(), Some("Miller Ost"));
    assert_eq!(
        app.world.get::<Interactable>(chest).unwrap().verb,
        "Unlock Strongbox"
    );

    // E on it: locked, nothing taken.
    press_e(&mut app, e, chest);
    assert_eq!(app.world.get::<Belongings>(e).unwrap().count("ring"), 0);
    assert!(
        app.world
            .resource::<Seen>()
            .events
            .iter()
            .any(|ev| matches!(ev, RpgEvent::Locked { lock: 40, .. }))
    );

    let info = call_api(
        &mut app.world,
        "rpg.lock_info",
        json!({"target": "Strongbox"}),
    )
    .unwrap();
    assert_eq!(info["pins"], 3);
    assert_eq!(info["word"], "Apprentice");
    assert_eq!(info["has_key"], false);
    assert_eq!(info["picks"], 0);
    let none = call_api(
        &mut app.world,
        "rpg.pick_lock",
        json!({"target": "Strongbox"}),
    )
    .unwrap();
    assert_eq!(none["why"], "no lockpicks");

    // Three picks; one snaps at the screen.
    call_api(
        &mut app.world,
        "rpg.give",
        json!({"item": "lockpicks", "count": 3}),
    )
    .unwrap();
    let r = call_api(
        &mut app.world,
        "rpg.picked",
        json!({"target": "Strongbox", "broken": 1}),
    )
    .unwrap();
    assert_eq!(
        (r["opened"].as_bool(), r["picks"].as_u64()),
        (Some(false), Some(2))
    );
    assert!(app.world.get::<Lock>(chest).unwrap().locked);

    // Picked pin by pin: open, and Lockcraft learns.
    let before = learnt(&app, e, "lockcraft");
    let mut s = thievery::session(&app.world, e, chest).unwrap();
    assert_eq!(s.pins(), 3);
    pick_carefully(&mut s);
    assert!(s.opened);
    let r = call_api(
        &mut app.world,
        "rpg.picked",
        json!({"target": "Strongbox", "opened": true}),
    )
    .unwrap();
    assert_eq!(r["opened"], true);
    app.update();
    assert!(!app.world.get::<Lock>(chest).unwrap().locked);
    assert!(learnt(&app, e, "lockcraft") > before, "picking teaches");
    assert_eq!(
        app.world.get::<Interactable>(chest).unwrap().verb,
        "Steal from Strongbox"
    );
    // Someone's lock picked is a crime (if anyone saw).
    assert!(
        app.world
            .resource::<Seen>()
            .story
            .iter()
            .any(|s| s.kind == "crime" && s.item == "lock.picked" && s.target == Some(chest))
    );

    // Open now: E takes what is in it, stolen from its owner.
    press_e(&mut app, e, chest);
    let bag = app.world.get::<Belongings>(e).unwrap();
    assert!(
        bag.stacks
            .iter()
            .any(|s| s.item == "ring" && s.stolen_from.as_deref() == Some("Miller Ost"))
    );
}

#[test]
fn the_story_locks_a_door_and_its_key_opens_it() {
    let mut app = app();
    let e = hero(&mut app);
    let door = app
        .world
        .spawn((Name::new("Cell door"), Transform::default()))
        .id();
    let r = call_api(
        &mut app.world,
        "rpg.lock",
        json!({"target": "Cell door", "level": 40, "key": "iron_key"}),
    )
    .unwrap();
    assert_eq!(r["locked"], true);
    assert!(thievery::is_locked(&app.world, door));
    let r = call_api(&mut app.world, "rpg.unlock", json!({"target": "Cell door"})).unwrap();
    assert_eq!(r["why"], "you don't have its key");
    call_api(&mut app.world, "rpg.give", json!({"item": "iron_key"})).unwrap();
    // A quick pick with the key in the pocket uses the key.
    let r = call_api(
        &mut app.world,
        "rpg.pick_lock",
        json!({"target": "Cell door"}),
    )
    .unwrap();
    assert_eq!(r["ok"], true);
    assert!(!thievery::is_locked(&app.world, door));
    app.update();
    let seen = app.world.resource::<Seen>();
    assert!(seen.events.iter().any(
        |ev| matches!(ev, RpgEvent::Unlocked { how, target, .. } if how == "key" && *target == door)
    ));
    assert!(
        seen.story
            .iter()
            .any(|s| s.kind == "unlock" && s.target == Some(door) && s.actor == Some(e))
    );
    // Locked again by the story; quick hands at it with one pick and a poor roll snap it.
    call_api(&mut app.world, "rpg.take", json!({"item": "iron_key"})).unwrap();
    call_api(
        &mut app.world,
        "rpg.lock",
        json!({"target": "Cell door", "locked": true}),
    )
    .unwrap();
    call_api(&mut app.world, "rpg.give", json!({"item": "lockpicks"})).unwrap();
    let r = call_api(
        &mut app.world,
        "rpg.pick_lock",
        json!({"target": "Cell door", "roll": 0.999}),
    )
    .unwrap();
    assert_eq!(
        (r["opened"].as_bool(), r["broken"].as_u64()),
        (Some(false), Some(1))
    );
    assert_eq!(thievery::picks(&app.world, e), 0);
    assert!(thievery::is_locked(&app.world, door));
}

#[test]
fn a_hand_in_the_pockets_lifts_unfelt_or_is_felt() {
    let mut app = app();
    let e = hero(&mut app);
    let records = app.world.resource::<RpgRecords>().clone();
    let mut bag = Belongings {
        chits: 30,
        ..Default::default()
    };
    bag.add(&records, "iron_key", 1, None).unwrap();
    bag.add(&records, "short_spear", 1, None).unwrap();
    bag.stacks.last_mut().unwrap().worn = Some(Slot::MainHand);
    let guard = app
        .world
        .spawn((
            Name::new("Hob Garrow"),
            Transform::from_translation(DVec3::new(0.0, 1.0, -0.6)),
            bag,
        ))
        .id();

    let list = call_api(
        &mut app.world,
        "rpg.pockets",
        json!({"victim": "Hob Garrow", "behind": true, "light": 0.1}),
    )
    .unwrap();
    let list = list.as_array().unwrap();
    assert_eq!(list[0]["item"], "chit", "the purse first");
    assert_eq!(list[0]["count"], 30);
    let chance = |item: &str| {
        list.iter()
            .find(|p| p["item"] == item)
            .and_then(|p| p["chance"].as_f64())
            .unwrap()
    };
    assert!(chance("chit") > 0.3, "{}", chance("chit"));
    assert!(chance("iron_key") > 0.0 && chance("iron_key") < chance("chit"));
    assert_eq!(
        chance("short_spear"),
        0.0,
        "a weapon in hand can't be lifted"
    );
    // In the lamplight, face to face, it is harder.
    let lit = call_api(
        &mut app.world,
        "rpg.pockets",
        json!({"victim": "Hob Garrow", "behind": false, "light": 1.0}),
    )
    .unwrap();
    assert!(lit[0]["chance"].as_f64().unwrap() < chance("chit") - 0.2);

    // The purse, unfelt.
    let chits = app.world.get::<Belongings>(e).unwrap().chits;
    let skill = learnt(&app, e, "pickpocket");
    let r = call_api(
        &mut app.world,
        "rpg.pickpocket",
        json!({"victim": "Hob Garrow", "item": "chit", "light": 0.1, "roll": 0.0}),
    )
    .unwrap();
    assert_eq!(
        (r["lifted"].as_bool(), r["caught"].as_bool()),
        (Some(true), Some(false))
    );
    assert_eq!(app.world.get::<Belongings>(e).unwrap().chits, chits + 30);
    assert_eq!(app.world.get::<Belongings>(guard).unwrap().chits, 0);
    assert!(learnt(&app, e, "pickpocket") > skill, "lifting teaches");

    // The key, felt: nothing taken, and he knows.
    let r = call_api(
        &mut app.world,
        "rpg.pickpocket",
        json!({"victim": "Hob Garrow", "item": "iron_key", "roll": 0.99}),
    )
    .unwrap();
    assert_eq!(
        (r["lifted"].as_bool(), r["caught"].as_bool()),
        (Some(false), Some(true))
    );
    assert_eq!(
        app.world
            .get::<Belongings>(guard)
            .unwrap()
            .count("iron_key"),
        1
    );
    assert_eq!(app.world.get::<Belongings>(e).unwrap().count("iron_key"), 0);
    let r = call_api(
        &mut app.world,
        "rpg.pickpocket",
        json!({"victim": "Hob Garrow", "item": "short_spear", "roll": 0.0}),
    )
    .unwrap();
    assert_eq!(r["ok"], false);
    app.update();
    let seen = app.world.resource::<Seen>();
    assert!(seen.events.iter().any(
        |ev| matches!(ev, RpgEvent::Stole { item, owner, .. } if item == "chit" && owner == "Hob Garrow")
    ));
    assert!(
        seen.events
            .iter()
            .any(|ev| matches!(ev, RpgEvent::Caught { victim, .. } if *victim == guard))
    );
    assert!(
        seen.story
            .iter()
            .any(|s| s.kind == "crime" && s.target == Some(guard) && s.item == "item.iron_key"),
        "a felt hand tells the victim"
    );
}

#[test]
fn a_thing_slipped_in_stays_its_owners_and_a_felt_hand_moves_nothing() {
    let mut app = app();
    let e = hero(&mut app);
    let records = app.world.resource::<RpgRecords>().clone();
    {
        let mut bag = app.world.get_mut::<Belongings>(e).unwrap();
        bag.add(&records, "apple", 2, None).unwrap();
        bag.add(&records, "good_coat", 1, Some("household.marsh"))
            .unwrap();
        bag.add(&records, "iron_key", 1, None).unwrap();
        bag.add(&records, "hatchet", 1, None).unwrap();
        bag.stacks.last_mut().unwrap().worn = Some(Slot::MainHand);
    }
    let orm = app
        .world
        .spawn((
            Name::new("Orm Saddler"),
            Transform::from_translation(DVec3::new(0.0, 1.0, -0.6)),
            Belongings::default(),
        ))
        .id();
    let list = call_api(
        &mut app.world,
        "rpg.slips",
        json!({"victim": "Orm Saddler", "light": 0.2}),
    )
    .unwrap();
    let list = list.as_array().unwrap();
    assert_eq!(list[0]["item"], "good_coat", "the stolen thing first");
    assert!(
        list.iter().all(|p| p["item"] != "hatchet"),
        "nothing worn or held"
    );
    let lift = thievery::pockets(&app.world, e, orm, thievery::Moment::default());
    assert!(lift.is_empty(), "he carried nothing");

    // Felt: nothing moves.
    let r = call_api(
        &mut app.world,
        "rpg.plant",
        json!({"victim": "Orm Saddler", "item": "good_coat", "roll": 0.99}),
    )
    .unwrap();
    assert_eq!(r["caught"], true);
    assert_eq!(
        app.world.get::<Belongings>(e).unwrap().count("good_coat"),
        1
    );
    // Unfelt: his to carry, still the Marshes'.
    let r = call_api(
        &mut app.world,
        "rpg.plant",
        json!({"victim": "Orm Saddler", "item": "good_coat", "roll": 0.0}),
    )
    .unwrap();
    assert_eq!(
        (r["planted"].as_bool(), r["stolen_from"].as_str()),
        (Some(true), Some("household.marsh"))
    );
    assert_eq!(
        app.world.get::<Belongings>(e).unwrap().count("good_coat"),
        0
    );
    let his = app.world.get::<Belongings>(orm).unwrap();
    assert_eq!(his.count("good_coat"), 1);
    assert_eq!(
        his.stacks[0].stolen_from.as_deref(),
        Some("household.marsh")
    );
    // One apple of two.
    call_api(
        &mut app.world,
        "rpg.plant",
        json!({"victim": "Orm Saddler", "item": "apple", "roll": 0.0}),
    )
    .unwrap();
    assert_eq!(app.world.get::<Belongings>(e).unwrap().count("apple"), 1);
    assert_eq!(app.world.get::<Belongings>(orm).unwrap().count("apple"), 1);
}
