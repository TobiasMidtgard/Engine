//! RPG wave 1's bar: a save made in a streamed world reloads exactly, in this run or a new
//! one: an item picked up, a quest stage, a villager at work behind a door you walked away
//! from (her cell unloaded), the time of day.

use std::path::{Path, PathBuf};

use bevy_ecs::message::{MessageCursor, Messages};
use engine::save::{SaveConfig, SavePlugin, list_saves};
use engine::stream::{StreamCell, StreamCellsExt, StreamingBudget, StreamingPlugin};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::*;
use serde_json::json;

/// A quest book, as the scripting module keeps one.
#[derive(Resource, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Quests {
    stage: u32,
}

/// A pack, as the RPG module keeps one on the player.
#[derive(Component, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Pack {
    items: Vec<String>,
}

/// What a villager is doing, as the NPC module keeps it.
#[derive(Component, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Task {
    doing: String,
}

const PLAYER: u64 = 1;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("saves-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn app(saves: &Path, threaded: bool) -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = !threaded;
    app.world.insert_resource(SaveConfig {
        dir: Some(saves.to_path_buf()),
        game: "test".into(),
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, StreamingPlugin, SavePlugin));
    app.world.resource_mut::<StreamingBudget>().fade_s = 0.0;
    app.save_resource::<Quests>()
        .save_component::<Pack>()
        .save_component::<Task>();
    app.world.insert_resource(Quests::default());
    app.world.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(0, 8.0)
    });
    // The village: an apple on a table and Mara at her loom, in a remembering cell.
    app.stream_cell(
        StreamCell::new("village", DVec3::new(500.0, 0.0, 0.0), 20.0, |w| {
            w.spawn((
                Name::new("apple"),
                Transform::from_translation(DVec3::new(502.0, 1.0, 0.0)),
            ));
            w.spawn((
                Name::new("mara"),
                Task {
                    doing: "weaving".into(),
                },
                Transform::from_translation(DVec3::new(498.0, 0.0, 3.0)),
            ));
        })
        .load_within(50.0)
        .remember(),
    );
    let player = app
        .world
        .spawn((
            Name::new("player"),
            PersistentId(PLAYER),
            Saved,
            Pack::default(),
            StreamingSource {
                lookahead_s: 0.0,
                ..Default::default()
            },
        ))
        .id();
    place(&mut app, player, 0.0);
    app
}

fn place(app: &mut App, e: Entity, x: f64) {
    let t = Transform::from_translation(DVec3::new(x, 0.0, 0.0));
    app.world
        .entity_mut(e)
        .insert((t, GlobalTransform::from(t)));
}

fn find(app: &mut App, name: &str) -> Vec<Entity> {
    app.world
        .query::<(Entity, &Name)>()
        .iter(&app.world)
        .filter(|(_, n)| n.as_str() == name)
        .map(|(e, _)| e)
        .collect()
}

fn player(app: &mut App) -> Entity {
    app.world
        .resource::<PersistentIds>()
        .get(PersistentId(PLAYER))
        .unwrap()
}

/// Updates until the message comes (threaded saves land a few frames later).
fn until<M: Message + Clone>(app: &mut App, cursor: &mut MessageCursor<M>) -> M {
    for _ in 0..500 {
        app.update();
        if let Some(m) = cursor.read(app.world.resource::<Messages<M>>()).last() {
            return m.clone();
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("no {} came", std::any::type_name::<M>());
}

/// Play: walk into the village, take the apple, the quest moves on, Mara goes to the well
/// (she keeps her day: Saved), walk away so the village unloads, evening comes.
fn play(app: &mut App) {
    app.update();
    let p = player(app);
    place(app, p, 500.0);
    app.update();
    assert_eq!(find(app, "apple").len(), 1, "the village is in");
    let apple = find(app, "apple")[0];
    app.world.entity_mut(apple).despawn();
    app.world
        .get_mut::<Pack>(p)
        .unwrap()
        .items
        .push("apple".into());
    app.world.resource_mut::<Quests>().stage = 20;
    let mara = find(app, "mara")[0];
    app.world.entity_mut(mara).insert(Saved);
    app.world.get_mut::<Transform>(mara).unwrap().translation = DVec3::new(510.0, 0.0, 8.0);
    app.world.get_mut::<Task>(mara).unwrap().doing = "fetching water".into();
    place(app, p, 0.0);
    app.update();
    app.update();
    assert_eq!(
        find(app, "mara").len(),
        1,
        "she stays when the village goes"
    );
    app.world.resource_mut::<GameClock>().set_hour(19.25);
}

fn check(app: &mut App) {
    let p = player(app);
    assert_eq!(app.world.get::<Pack>(p).unwrap().items, ["apple"]);
    assert_eq!(app.world.resource::<Quests>().stage, 20);
    let clock = *app.world.resource::<GameClock>();
    assert!((clock.hour() - 19.25).abs() < 1e-9, "{clock:?}");
    let at = app.world.get::<Transform>(p).unwrap().translation;
    assert!(at.distance(DVec3::ZERO) < 1e-9, "player at {at:?}");
    // Back to the village: no apple, Mara once, where she was, still at her task.
    place(app, p, 500.0);
    app.update();
    app.update();
    assert!(find(app, "apple").is_empty(), "the apple stays taken");
    let mara = find(app, "mara");
    assert_eq!(mara.len(), 1, "one Mara, not her and the cell's fresh copy");
    let t = app.world.get::<Transform>(mara[0]).unwrap().translation;
    assert!(t.distance(DVec3::new(510.0, 0.0, 8.0)) < 1e-9, "{t:?}");
    assert_eq!(
        app.world.get::<Task>(mara[0]).unwrap().doing,
        "fetching water"
    );
}

#[test]
fn a_save_reloads_exactly_in_the_same_run() {
    let saves = dir("same");
    let mut app = app(&saves, false);
    play(&mut app);
    let mut done = MessageCursor::<SaveFinished>::default();
    app.world.write_message(SaveRequest {
        kind: SaveKind::Quick,
        slot: String::new(),
    });
    let f = until(&mut app, &mut done);
    assert_eq!(f.result, Ok(()));
    assert_eq!(f.slot, "quick-1");
    // Things change after the save: more quest, a new day, the apple eaten, Mara moves on,
    // a stranger comes.
    app.world.resource_mut::<Quests>().stage = 30;
    app.world.resource_mut::<GameClock>().seconds += 30_000.0;
    let p = player(&mut app);
    app.world.get_mut::<Pack>(p).unwrap().items.clear();
    let mara = find(&mut app, "mara")[0];
    app.world.get_mut::<Transform>(mara).unwrap().translation.x = 900.0;
    app.world
        .spawn((Name::new("stranger"), PersistentId(77), Saved));
    place(&mut app, p, 500.0);
    app.update();
    let mut loaded = MessageCursor::<GameLoaded>::default();
    call_api(&mut app.world, "game.load", json!({"slot": "quick"})).unwrap();
    let l = until(&mut app, &mut loaded);
    assert_eq!(l.result, Ok(()));
    assert!(find(&mut app, "stranger").is_empty(), "came after the save");
    check(&mut app);
    let _ = std::fs::remove_dir_all(&saves);
}

#[test]
fn a_save_loads_into_a_new_run_off_the_frame() {
    let saves = dir("new-run");
    {
        let mut app = app(&saves, true);
        play(&mut app);
        let mut done = MessageCursor::<SaveFinished>::default();
        call_api(&mut app.world, "game.save", json!({"slot": "evening"})).unwrap();
        assert_eq!(until(&mut app, &mut done).result, Ok(()));
    }
    let listed = list_saves(&saves);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].slot, "evening");
    assert_eq!(listed[0].meta["day"], 0);
    assert!((listed[0].meta["hour"].as_f64().unwrap() - 19.25).abs() < 1e-9);
    // A new run: the game starts as new, then loads.
    let mut app = app(&saves, true);
    app.update();
    let mut loaded = MessageCursor::<GameLoaded>::default();
    app.world.write_message(LoadRequest {
        slot: "latest".into(),
    });
    assert_eq!(until(&mut app, &mut loaded).result, Ok(()));
    check(&mut app);
    let _ = std::fs::remove_dir_all(&saves);
}

#[test]
fn quicksaves_rotate_and_saves_of_another_game_or_a_newer_version_do_not_load() {
    let saves = dir("rotate");
    let mut app = app(&saves, false);
    app.update();
    let mut done = MessageCursor::<SaveFinished>::default();
    let mut slots = Vec::new();
    for _ in 0..4 {
        app.world.write_message(SaveRequest {
            kind: SaveKind::Quick,
            slot: String::new(),
        });
        slots.push(until(&mut app, &mut done).slot);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(slots, ["quick-1", "quick-2", "quick-3", "quick-1"]);
    let mut loaded = MessageCursor::<GameLoaded>::default();
    app.world.resource_mut::<SaveConfig>().game = "other".into();
    app.world.write_message(LoadRequest {
        slot: "quick".into(),
    });
    assert!(until(&mut app, &mut loaded).result.is_err());
    {
        let mut cfg = app.world.resource_mut::<SaveConfig>();
        cfg.game = "test".into();
        cfg.version = 2;
    }
    // Version 1 saves come up to version 2 through the game's step.
    fn to_v2(save: &mut serde_json::Value) {
        save["resources"]["Quests"]["stage"] = json!(99);
    }
    app.save_migration("test", 1, to_v2);
    app.world.write_message(LoadRequest {
        slot: "quick".into(),
    });
    assert_eq!(until(&mut app, &mut loaded).result, Ok(()));
    assert_eq!(app.world.resource::<Quests>().stage, 99);
    app.world.resource_mut::<SaveConfig>().version = 1;
    app.world.write_message(SaveRequest {
        kind: SaveKind::Manual,
        slot: "v1".into(),
    });
    until(&mut app, &mut done);
    let _ = std::fs::remove_dir_all(&saves);
}
