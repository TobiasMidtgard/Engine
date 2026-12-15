//! Foes on the bestiary's numbers in a running world (G7): the wiki's creatures, enemies,
//! bosses and zones as records; a zone's level fixed at the player's first visit; a bandit at
//! the Burnt Mill with the health of its level; a wolf's bite landing for the wiki's 8 to 10
//! whatever NPC AI's bite was, softer on Easy; kills worth the foe's experience, half again
//! for the first of a kind and less for each repeat; a boss told apart; all of it saved.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::foes::{Bestiary, FoeLevel, Zones};
use engine_rpg::*;
use engine_world::combat::{CombatDifficulty, DifficultyTier};
use engine_world::{DamageEvent, DamageKind, Died, Interactor, StoryEvent, WorldPlugin};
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
    api(
        app,
        "rpg.new_character",
        json!({"name": "Wren", "origin": "valley_hand", "points": ["agility", "endurance"],
               "keepsake": "nothing"}),
    );
    app.update();
    e
}

fn api(app: &mut App, name: &str, args: Value) -> Value {
    call_api(&mut app.world, name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn body(app: &mut App, name: &str) -> Entity {
    app.world.spawn(Name::new(name.to_string())).id()
}

fn health(app: &App, e: Entity) -> f32 {
    app.world.get::<Vitals>(e).unwrap().health
}

#[test]
fn the_bestiary_is_in_the_records() {
    let r = RpgRecords::base();
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert!(r.foes.len() > 100, "{}", r.foes.len());
    let wolf = &r.foes["wolf"];
    assert_eq!(
        (wolf.level, wolf.health, wolf.damage),
        ([3, 3], [60.0, 60.0], [8.0, 10.0])
    );
    assert_eq!(r.foes["wolf_pack_leader"].level, [6, 6]);
    assert_eq!(r.foes["cellar_rat"].health, [30.0, 30.0]);
    assert_eq!(r.foes["bandit"].level, [3, 12]);
    let sorrel = &r.foes["old_sorrel"];
    assert!(sorrel.boss);
    assert_eq!((sorrel.level, sorrel.health), ([6, 6], [140.0, 140.0]));
    assert_eq!(r.zones["valley"].levels, [1, 5]);
    assert_eq!(r.zones["burnt_mill"].levels, [3, 6]);
}

#[test]
fn a_zone_keeps_the_level_of_the_first_visit() {
    let mut app = app();
    let me = hero(&mut app);
    let z = api(&mut app, "rpg.zone", json!({"id": "valley"}));
    assert_eq!(z["level"], 1);
    // The mill is never under its own 3, however new you are.
    let z = api(&mut app, "rpg.zone", json!({"id": "burnt_mill"}));
    assert_eq!(z["level"], 3);
    // Come back at level 5: the Valley is still what it was.
    app.world.get_mut::<Progress>(me).unwrap().level = 5;
    assert_eq!(
        api(&mut app, "rpg.zone", json!({"id": "valley"}))["level"],
        1
    );
    // A first visit at 5 fixes the Bell Foothills at 5.
    assert_eq!(
        api(&mut app, "rpg.zone", json!({"id": "bell_foothills"}))["level"],
        5
    );
    let f = api(&mut app, "rpg.facts", json!({}));
    assert_eq!(f["facts"]["zone_valley"], 1);
    assert_eq!(app.world.get::<Zones>(me).unwrap().fixed.len(), 3);

    // A bandit met at the mill (fixed at 3) has the wiki's level-3 bandit's health; one
    // asked for at level 7 has more.
    let b = body(&mut app, "Mill bandit");
    let s = api(
        &mut app,
        "rpg.make_foe",
        json!({"of": b.to_bits(), "kind": "bandit", "zone": "burnt_mill"}),
    );
    assert_eq!(
        (s["level"].as_u64(), s["health"].as_f64()),
        (Some(3), Some(80.0))
    );
    let s7 = api(&mut app, "rpg.foe", json!({"kind": "bandit", "level": 7}));
    assert!(s7["health"].as_f64().unwrap() > 110.0, "{s7}");
    let f = api(&mut app, "rpg.foe", json!({"of": b.to_bits()}));
    assert_eq!(f["kind"], "bandit");
    assert_eq!(f["boss"], false);
    assert!(
        call_api(
            &mut app.world,
            "rpg.make_foe",
            json!({"of": b.to_bits(), "kind": "dragon"})
        )
        .is_err()
    );
}

#[test]
fn a_wolf_bites_for_the_wikis_numbers_and_softer_on_easy() {
    let mut app = app();
    let me = hero(&mut app);
    // Bare, so the wiki's numbers land whole (what clothes and armour take off is
    // engine_rpg::wounds's, tested there).
    call_api(
        &mut app.world,
        "rpg.unequip",
        json!({"item": "work_clothes"}),
    )
    .unwrap();
    app.update();
    let wolf = body(&mut app, "Wolf");
    // NPC AI's wolf bites for 20; the wiki's wolf for 8 to 10.
    api(
        &mut app,
        "rpg.make_foe",
        json!({"of": wolf.to_bits(), "kind": "wolf", "zone": "valley", "raw": 20.0}),
    );
    let bite = |app: &mut App, amount: f32| {
        let before = health(app, me);
        app.world.write_message(DamageEvent {
            target: me,
            amount,
            kind: DamageKind::Slash,
            point: DVec3::ZERO,
            impulse: Vec3::ZERO,
            source: Some(wolf),
        });
        app.update();
        let after = health(app, me);
        // Back to full for the next, so it never goes down.
        app.world.get_mut::<Vitals>(me).unwrap().health = before;
        before - after
    };
    for _ in 0..12 {
        let d = bite(&mut app, 20.0);
        assert!((8.0..=10.0 + 1e-3).contains(&d), "{d}");
    }
    app.world.insert_resource(CombatDifficulty {
        tier: DifficultyTier::Easy,
        ..Default::default()
    });
    let d = bite(&mut app, 20.0);
    assert!(d <= 7.0 + 1e-3, "{d}");
    // A bleed is the wound's own, not rescaled.
    app.world.insert_resource(CombatDifficulty::default());
    let before = health(&app, me);
    app.world.write_message(DamageEvent {
        target: me,
        amount: 2.0,
        kind: DamageKind::Bleed,
        point: DVec3::ZERO,
        impulse: Vec3::ZERO,
        source: Some(wolf),
    });
    app.update();
    assert!((before - health(&app, me) - 2.0).abs() < 1e-3);
    assert_eq!(app.world.get::<FoeLevel>(wolf).unwrap().level, 3);
}

#[test]
fn kills_are_worth_the_foes_experience_the_first_most_and_a_boss_is_told() {
    let mut app = app();
    let me = hero(&mut app);
    let kill = |app: &mut App, kind: &str| {
        let e = body(app, kind);
        api(
            app,
            "rpg.make_foe",
            json!({"of": e.to_bits(), "kind": kind, "zone": "valley"}),
        );
        let xp0 = app.world.get::<Progress>(me).unwrap().xp;
        let lv0 = app.world.get::<Progress>(me).unwrap().level;
        app.world.write_message(Died {
            entity: e,
            killer: Some(me),
            cause: DamageKind::Slash,
            point: DVec3::ZERO,
        });
        app.update();
        let p = app.world.get::<Progress>(me).unwrap();
        // Experience past a level-up is what's left of it plus the levels' cost.
        let mut gained = p.xp - xp0;
        for l in lv0..p.level {
            gained += engine_rpg::stats::level_cost(l);
        }
        gained
    };
    let first = kill(&mut app, "wolf");
    assert!((first - 45.0).abs() < 1e-3, "30 and half again: {first}");
    let second = kill(&mut app, "wolf");
    assert!((second - 24.0).abs() < 1e-3, "{second}");
    let rat = kill(&mut app, "house_rat");
    assert!((rat - 7.5).abs() < 1e-3, "{rat}");
    let boss = kill(&mut app, "old_sorrel");
    assert!(boss > 400.0, "{boss}");
    app.update();
    let book = app.world.get::<Bestiary>(me).unwrap().clone();
    assert_eq!(book.kinds["wolf"], 2);
    assert_eq!(book.bosses, vec!["old_sorrel".to_string()]);
    let seen = app.world.resource::<Seen>();
    let slain: Vec<&StoryEvent> = seen.story.iter().filter(|s| s.kind == "slain").collect();
    assert_eq!(slain.len(), 4);
    assert_eq!(slain[0].item, "foe.wolf");
    assert_eq!(slain[3].place, "boss");
    assert!(seen.events.iter().any(|e| matches!(
        e,
        RpgEvent::Slain { first: true, foe, .. } if foe == "wolf"
    )));
    assert_eq!(
        RpgEvent::Slain {
            who: me,
            foe: "old_sorrel".into(),
            name: "Old Sorrel".into(),
            level: 6,
            xp: 450.0,
            first: true,
            boss: true,
        }
        .text(&RpgRecords::base()),
        "Old Sorrel defeated"
    );
    let f = api(&mut app, "rpg.facts", json!({}));
    assert_eq!(f["facts"]["slain_wolf"], 2);
    assert_eq!(f["facts"]["boss_old_sorrel"], 1);
    assert_eq!(f["facts"]["bosses_slain"], 1);
    // A body that isn't a foe is still worth the old rule's.
    let nobody = body(&mut app, "Somebody");
    app.world.entity_mut(nobody).insert(Progress::default());
    let xp0 = app.world.get::<Progress>(me).unwrap().xp;
    app.world.write_message(Died {
        entity: nobody,
        killer: Some(me),
        cause: DamageKind::Slash,
        point: DVec3::ZERO,
    });
    app.update();
    assert!(app.world.get::<Progress>(me).unwrap().xp > xp0);
}
