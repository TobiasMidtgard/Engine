//! Disguises in a running world: a watch coat put on says `disguise` {watch, how good} to the
//! story and NPC AI, taken off `undisguise`; a hood alone passes for nobody in particular, and
//! over the coat shades the face a little more; the Disguise skill and a kit make it hold up
//! closer; a close look endured teaches Disguise.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::*;
use engine_world::{Interactor, StoryEvent, WorldPlugin};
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
        json!({"name": "Wren", "origin": "valley_hand", "points": ["agility", "presence"],
               "keepsake": "nothing"}),
    )
    .unwrap();
    app.update();
    e
}

fn api(app: &mut App, name: &str, args: serde_json::Value) {
    let r = call_api(&mut app.world, name, args.clone()).unwrap();
    assert_ne!(r["ok"], false, "{name} {args}: {r}");
    app.update();
    app.update();
}

/// The story words said since the last look, by kind.
fn said(app: &mut App, kind: &str) -> Vec<StoryEvent> {
    let mut seen = app.world.resource_mut::<Seen>();
    let out = seen
        .story
        .iter()
        .filter(|s| s.kind == kind)
        .cloned()
        .collect();
    seen.story.clear();
    seen.events.clear();
    out
}

#[test]
fn a_watch_coat_on_says_disguise_and_off_says_undisguise() {
    let mut app = app();
    let e = hero(&mut app);
    said(&mut app, "");
    api(&mut app, "rpg.give", json!({"item": "watch_coat"}));
    assert!(said(&mut app, "disguise").is_empty(), "carried isn't worn");

    api(&mut app, "rpg.equip", json!({"item": "watch_coat"}));
    let on = app.world.get::<Disguised>(e).cloned().expect("disguised");
    assert_eq!(on.what, "watch");
    let words = said(&mut app, "disguise");
    assert_eq!(words.len(), 1, "said once: {words:?}");
    assert_eq!(words[0].actor, Some(e));
    assert_eq!(words[0].item, "watch", "NPC AI's word, not the item's id");
    let novice = words[0].amount;
    assert!(
        (0.4..0.65).contains(&novice),
        "a coat on a novice: {novice}"
    );

    // Worn on, it is not said again.
    for _ in 0..30 {
        app.update();
    }
    assert!(said(&mut app, "disguise").is_empty());

    api(&mut app, "rpg.unequip", json!({"item": "watch_coat"}));
    assert!(app.world.get::<Disguised>(e).is_none());
    let off = said(&mut app, "undisguise");
    assert_eq!(off.len(), 1);
    assert_eq!(off[0].actor, Some(e));
    assert_eq!(off[0].item, "watch");
}

#[test]
fn a_hood_passes_for_nobody_and_skill_and_a_kit_make_the_coat_hold_up_closer() {
    let mut app = app();
    let e = hero(&mut app);
    api(&mut app, "rpg.give", json!({"item": "plain_hood"}));
    api(&mut app, "rpg.give", json!({"item": "watch_coat"}));
    said(&mut app, "");

    api(&mut app, "rpg.equip", json!({"item": "plain_hood"}));
    let hood = said(&mut app, "disguise");
    assert_eq!(hood.len(), 1);
    assert_eq!(hood[0].item, "hood");
    assert!(
        hood[0].amount < 0.4,
        "a hood is a poor disguise: {}",
        hood[0].amount
    );

    // The coat over the hood: the coat is what they see, the hood shades the face.
    api(&mut app, "rpg.equip", json!({"item": "watch_coat"}));
    let coat = app.world.get::<Disguised>(e).cloned().unwrap();
    assert_eq!(coat.what, "watch");
    api(&mut app, "rpg.unequip", json!({"item": "watch_coat"}));
    api(&mut app, "rpg.unequip", json!({"item": "plain_hood"}));
    said(&mut app, "");

    // Skilled, with a kit: the same coat holds up close.
    call_api(
        &mut app.world,
        "rpg.train_free",
        json!({"skills": ["disguise"], "to": 60}),
    )
    .unwrap();
    api(&mut app, "rpg.give", json!({"item": "disguise_kit"}));
    api(&mut app, "rpg.equip", json!({"item": "watch_coat"}));
    let skilled = said(&mut app, "disguise");
    assert_eq!(skilled.len(), 1);
    assert!(
        skilled[0].amount > coat.quality as f64 + 0.2,
        "{} vs {}",
        skilled[0].amount,
        coat.quality
    );
    let toast = app.world.resource::<RpgLog>().events.back().cloned();
    let text = toast.map(|(_, ev)| ev.text(app.world.resource::<RpgRecords>()));
    assert!(
        text.as_deref()
            .is_some_and(|t| t.starts_with("One of the watch")),
        "{text:?}"
    );
}

#[test]
fn a_close_look_endured_teaches_disguise() {
    let mut app = app();
    let e = hero(&mut app);
    api(&mut app, "rpg.give", json!({"item": "watch_coat"}));
    api(&mut app, "rpg.equip", json!({"item": "watch_coat"}));
    let uses = |app: &App| {
        app.world
            .get::<Skills>(e)
            .unwrap()
            .skills
            .get("disguise")
            .map_or(0, |s| s.uses)
    };
    let before = uses(&app);
    let villager = app.world.spawn_empty().id();
    app.world.write_message(StoryEvent {
        kind: "suspicious".into(),
        actor: Some(e),
        target: Some(villager),
        item: "watch".into(),
        ..Default::default()
    });
    app.update();
    app.update();
    let after = uses(&app);
    assert!(after > before, "{before} -> {after}");

    app.world.write_message(StoryEvent {
        kind: "unmasked".into(),
        actor: Some(e),
        target: Some(villager),
        item: "watch".into(),
        ..Default::default()
    });
    app.update();
    app.update();
    assert!(app.world.get::<Disguised>(e).unwrap().seen_through);
}
