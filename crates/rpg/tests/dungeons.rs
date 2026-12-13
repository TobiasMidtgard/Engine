//! Dungeons in a running world with a game clock: found once, a reset due after ten days away
//! (thirty once cleared) and entering stops the clock; cleared once, with the story told; the
//! boss chest always gives its special things; a trap seen by Perception and disarmed with
//! Lockcraft; any crown but a relic will do for a crownless king; the truth needs Adept
//! Persuasion.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::dungeons::{self, Trap};
use engine_rpg::*;
use engine_world::{GameClock, Interactor, StoryEvent, WaitRequest, WorldPlugin};
use serde_json::{Value, json};

const ID: &str = "barrows_of_ruthven";

#[derive(Resource, Default)]
struct Story(Vec<StoryEvent>);

fn collect(mut read: MessageReader<StoryEvent>, mut seen: ResMut<Story>) {
    seen.0.extend(read.read().cloned());
}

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
    app.world.init_resource::<Story>();
    app.add_systems(Last, collect);
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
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
        json!({"name": "Wren", "origin": "valley_hand", "points": ["agility", "endurance"],
               "keepsake": "nothing"}),
    );
    app.update_n(2);
    (app, h)
}

fn api(app: &mut App, name: &str, args: Value) -> Value {
    call_api(&mut app.world, name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn hours(app: &mut App, h: f64) {
    app.world.write_message(WaitRequest { hours: h });
    app.update_n(2);
}

fn told(app: &App, kind: &str) -> usize {
    app.world
        .resource::<Story>()
        .0
        .iter()
        .filter(|e| e.kind == kind && e.place == ID)
        .count()
}

#[test]
fn a_dungeon_fills_again_after_ten_days_away_and_thirty_once_cleared() {
    let (mut app, me) = app();
    assert_eq!(dungeons::enter(&mut app.world, me, ID), Ok(true), "found");
    app.update_n(2);
    assert_eq!(told(&app, "dungeon_entered"), 1);
    assert!(dungeons::inside(&app.world, me, ID));
    // Ten days inside count for nothing.
    hours(&mut app, 300.0);
    assert!(!dungeons::due_reset(&app.world, me, ID), "inside");
    dungeons::leave(&mut app.world, me, ID);
    hours(&mut app, 200.0);
    // In again for a moment: the clock starts over when they leave.
    assert_eq!(
        dungeons::enter(&mut app.world, me, ID),
        Ok(false),
        "not found twice"
    );
    dungeons::leave(&mut app.world, me, ID);
    hours(&mut app, 100.0);
    assert!(
        !dungeons::due_reset(&app.world, me, ID),
        "100 h since they left"
    );
    hours(&mut app, 141.0);
    assert!(
        dungeons::due_reset(&app.world, me, ID),
        "ten days and a hour"
    );
    dungeons::mark_reset(&mut app.world, me, ID);
    assert!(
        !dungeons::due_reset(&app.world, me, ID),
        "filled: counts again"
    );
    // Cleared: once, told once, and thirty days now.
    assert!(dungeons::clear(&mut app.world, me, ID, "killed"));
    assert!(
        !dungeons::clear(&mut app.world, me, ID, "asleep"),
        "only once"
    );
    app.update_n(2);
    assert_eq!(told(&app, "dungeon_cleared"), 1);
    assert!(
        app.world
            .resource::<Story>()
            .0
            .iter()
            .any(|e| e.kind == "dungeon_cleared" && e.item == "killed")
    );
    hours(&mut app, 300.0);
    assert!(
        !dungeons::due_reset(&app.world, me, ID),
        "cleared: thirty days"
    );
    hours(&mut app, 425.0);
    assert!(dungeons::due_reset(&app.world, me, ID));
    assert!(
        dungeons::is_cleared(&app.world, me, ID),
        "still cleared after a reset"
    );
    let facts = api(&mut app, "rpg.facts", json!({}))["facts"].clone();
    assert_eq!(facts[format!("cleared_{ID}")], 1, "{facts}");
    let book = api(&mut app, "rpg.dungeons", json!({}));
    assert_eq!(book["dungeons"][0]["cleared"], "killed", "{book}");
    assert_eq!(book["dungeons"][0]["resets"], 1, "{book}");
}

#[test]
fn the_boss_chest_always_holds_the_kings_things() {
    let records = RpgRecords::base();
    for seed in 0..40 {
        let got = dungeons::boss_chest(&records, ID, 10, seed);
        let has = |id: &str| got.iter().any(|(i, n)| i == id && *n > 0);
        assert!(
            has("ruthven_round_shield") && has("ruthven_silver"),
            "{seed}: {got:?}"
        );
    }
    assert!(records.problems.is_empty(), "{:?}", records.problems);
}

#[test]
fn a_trap_is_seen_by_perception_and_disarmed_with_lockcraft() {
    let (mut app, me) = app();
    assert!(dungeons::spots(4, 40) && !dungeons::spots(3, 40));
    assert!(dungeons::disarm_chance(90.0, 25.0) > 0.9 && dungeons::disarm_chance(0.0, 25.0) < 0.35);
    let plate = app
        .world
        .spawn(Trap {
            dungeon: ID.into(),
            ..Default::default()
        })
        .id();
    app.world
        .get_mut::<stats::Attributes>(me)
        .unwrap()
        .perception = 3;
    assert!(
        !dungeons::notice(&mut app.world, me, plate),
        "too well hidden"
    );
    app.world
        .get_mut::<stats::Attributes>(me)
        .unwrap()
        .perception = 5;
    assert!(dungeons::notice(&mut app.world, me, plate), "seen");
    // A master of locks takes it apart; a novice may set it off.
    let mut master = app.world.get::<Skills>(me).unwrap().clone();
    master.skills.entry("lockcraft".into()).or_default().level = 100;
    app.world.entity_mut(me).insert(master);
    assert_eq!(dungeons::try_disarm(&mut app.world, me, plate), Ok(true));
    assert!(!app.world.get::<Trap>(plate).unwrap().armed);
    assert!(
        dungeons::try_disarm(&mut app.world, me, plate).is_err(),
        "already safe"
    );
    dungeons::sprung(&mut app.world, me, plate, dungeons::dart_damage(10));
    assert_eq!(dungeons::dart_damage(10), 30.0);
}

#[test]
fn any_crown_but_a_relic_will_do_and_the_truth_needs_an_adept() {
    let (mut app, me) = app();
    assert_eq!(dungeons::a_crown(&app.world, me), None);
    let records = app.world.resource::<RpgRecords>().clone();
    app.world
        .get_mut::<Belongings>(me)
        .unwrap()
        .add(&records, "iron_circlet", 1, None)
        .unwrap();
    assert_eq!(
        dungeons::a_crown(&app.world, me),
        None,
        "his own circlet won't do"
    );
    app.world
        .get_mut::<Belongings>(me)
        .unwrap()
        .add(&records, "paper_crown", 1, None)
        .unwrap();
    assert_eq!(
        dungeons::a_crown(&app.world, me).as_deref(),
        Some("paper_crown")
    );
    assert!(!dungeons::persuade(
        &mut app.world,
        me,
        50,
        "the Barrow King"
    ));
    let mut adept = app.world.get::<Skills>(me).unwrap().clone();
    adept.skills.entry("persuasion".into()).or_default().level = 50;
    app.world.entity_mut(me).insert(adept);
    assert!(dungeons::persuade(
        &mut app.world,
        me,
        50,
        "the Barrow King"
    ));
    assert!(!dungeons::line(&app.world, ID, "truth_yes").is_empty());
}
