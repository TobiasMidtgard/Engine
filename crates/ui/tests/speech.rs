//! Speech in the UI: bubbles over people who say something in the world, conversation choices
//! rolled before they show, and the conversation screen saying its own lines on the speech
//! contract.

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_ui::prelude::*;
use engine_world::{LineKind, Speaking, SpokenLine};
use serde_json::{Value, json};

fn app() -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = 1920;
        w.height = 1080;
    }
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((
        engine_input::InputPlugin,
        UiPlugin,
        engine_world::WorldPlugin,
    ));
    engine_ui::demo::setup_data(&mut app.world);
    app.update_n(2);
    app
}

fn api(app: &mut App, name: &str, args: Value) -> Value {
    call_api(&mut app.world, name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn camera(app: &mut App) {
    app.world.spawn((
        engine_render::Camera::perspective(60.0),
        Transform::default().looking_at(DVec3::new(0.0, 0.0, -1.0), Vec3::Y),
    ));
}

fn say(app: &mut App, who: Entity, text: &str, kind: LineKind) {
    app.world.write_message(SpokenLine {
        kind,
        ..SpokenLine::new(who, "", text)
    });
}

#[test]
fn a_bark_gets_a_bubble_over_the_speaker_and_far_ones_none() {
    let mut app = app();
    camera(&mut app);
    let near = app
        .world
        .spawn((Name::new("Ostrow"), Transform::from_xyz(0.0, -1.6, -8.0)))
        .id();
    let far = app
        .world
        .spawn((Name::new("Shepherd"), Transform::from_xyz(4.0, -1.6, -60.0)))
        .id();
    say(&mut app, near, "Mind the cart!", LineKind::Bark);
    say(&mut app, far, "Hup! Hup!", LineKind::Bark);
    app.update_n(30);
    assert!(app.world.get::<Speaking>(near).is_some());
    let st = api(&mut app, "hud.bubbles", json!({}));
    let shown = st["shown"].as_array().unwrap();
    assert_eq!(shown.len(), 1, "{st}");
    assert_eq!(shown[0]["name"], "Ostrow");
    assert_eq!(shown[0]["text"], "Mind the cart!");
    // Over the head: the middle of the screen across, above the middle up and down (the head
    // is 0.45 m over the eye line at 8 m).
    let (x, y) = (
        shown[0]["x"].as_f64().unwrap(),
        shown[0]["y"].as_f64().unwrap(),
    );
    assert!((x - 960.0).abs() < 2.0 && y < 540.0, "{x} {y}");
    assert!(
        engine_ui::screens::find_screen(&mut app.world, "speech_bubbles").is_some(),
        "the bubble layer opens"
    );
    // A shout carries twice as far.
    say(&mut app, far, "WOLVES!", LineKind::Shout);
    app.update_n(30);
    let st = api(&mut app, "hud.bubbles", json!({}));
    assert!(
        st["shown"]
            .as_array()
            .unwrap()
            .iter()
            .all(|b| b["text"] != "WOLVES!"),
        "60 m is out of a shout's reach too: {st}"
    );
    // Turned off, none show.
    let st = api(&mut app, "hud.bubbles", json!({"enabled": false}));
    assert!(st["shown"].as_array().unwrap().is_empty(), "{st}");
}

#[test]
fn a_speech_marker_is_a_bubble_and_a_line_it_shows_gets_no_second_one() {
    let mut app = app();
    camera(&mut app);
    let kit = app
        .world
        .spawn((Name::new("Kit Fenn"), Transform::from_xyz(0.0, -1.6, -6.0)))
        .id();
    api(
        &mut app,
        "hud.marker",
        json!({"title": "Kit Fenn", "subtitle": "Which way, then?", "style": "speech",
               "entity": "Kit Fenn", "offset": [0.0, 2.05, 0.0], "always": true, "distance": false}),
    );
    say(&mut app, kit, "Which way, then?", LineKind::Conversation);
    app.update_n(20);
    let st = api(&mut app, "hud.bubbles", json!({}));
    let shown = st["shown"].as_array().unwrap();
    assert_eq!(shown.len(), 1, "one bubble, from the marker: {st}");
    assert_eq!(shown[0]["text"], "Which way, then?");
    let err = call_api(
        &mut app.world,
        "hud.marker",
        json!({"title": "x", "style": "balloon", "position": [0, 0, 0]}),
    )
    .unwrap_err();
    assert!(err.contains("speech"), "{err}");
}

#[test]
fn bubbles_step_aside_for_a_modal_screen() {
    let mut app = app();
    camera(&mut app);
    let who = app
        .world
        .spawn((Name::new("Ostrow"), Transform::from_xyz(0.0, -1.6, -8.0)))
        .id();
    say(&mut app, who, "Morning.", LineKind::Bark);
    app.update_n(20);
    assert_eq!(
        api(&mut app, "hud.bubbles", json!({}))["shown"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    api(
        &mut app,
        "ui.show",
        json!({"screen": "dialogue", "tree": "merchant_intro"}),
    );
    app.update_n(5);
    assert!(
        api(&mut app, "hud.bubbles", json!({}))["shown"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

fn check_tree(result: bool) -> Value {
    json!({
        "start": "ask",
        "speakers": {
            "me": {"name": "Mara", "side": "left"},
            "g": {"name": "Guard", "side": "right"}
        },
        "nodes": {
            "ask": {"speaker": "g", "text": "Papers.", "choices": [
                {"text": "I'm expected.", "tag": "Persuade", "chance": 0.98, "result": result,
                 "roll": "rolled 99 of 100 against 98%",
                 "parts": [{"why": "Persuasion 45", "value": 45}, {"why": "what you ask", "value": -40}],
                 "next": "ok", "fail": "no"}
            ]},
            "ok": {"speaker": "g", "text": "Go on, then.", "next": null},
            "no": {"speaker": "g", "text": "Nice try.", "next": null}
        }
    })
}

#[test]
fn a_check_rolled_before_it_shows_is_taken_as_rolled_and_its_outcome_opens_the_next_line() {
    let mut app = app();
    api(
        &mut app,
        "ui.show",
        json!({"screen": "dialogue", "tree": check_tree(false), "speed": 0}),
    );
    app.update_n(5);
    let st = api(&mut app, "dialogue.state", json!({}));
    assert_eq!(st["choices"][0]["check"], true);
    assert_eq!(st["choices"][0]["parts"][0]["why"], "Persuasion 45");
    assert!(
        st["choices"][0].get("result").is_none(),
        "never shown before it is picked"
    );
    assert!(engine_ui::input::find_id(&mut app.world, "choice_parts:0").is_some());
    api(&mut app, "dialogue.choose", json!({"index": 0}));
    app.update_n(3);
    let st = api(&mut app, "dialogue.state", json!({}));
    // 98% odds, but the rules rolled a failure.
    assert_eq!(st["node"], "no", "{st}");
    assert_eq!(st["outcome"]["passed"], false);
    assert_eq!(st["outcome"]["roll"], "rolled 99 of 100 against 98%");
    let log = st["log"].as_array().unwrap();
    assert_eq!(log[1]["roll"], "rolled 99 of 100 against 98%");
    assert!(engine_ui::input::find_id(&mut app.world, "dlg_outcome").is_some());
}

#[test]
fn a_tree_that_says_its_lines_speaks_each_once_by_its_speaker_to_the_other() {
    let mut app = app();
    let guard = app.world.spawn(Name::new("Gate guard")).id();
    let hero = app.world.spawn(Name::new("Hero")).id();
    let tree = json!({
        "start": "a",
        "say": true,
        "speakers": {
            "me": {"name": "Mara", "side": "left", "entity": "Hero"},
            "g": {"name": "Guard", "side": "right", "entity": "Gate guard"}
        },
        "nodes": {
            "a": {"speaker": "g", "text": "[b]Halt.[/b] Who goes?", "line_id": "gate:a:1", "mood": "angry", "next": "b"},
            "b": {"speaker": "me", "text": "A friend.", "line_id": "gate:a:2", "next": null}
        }
    });
    api(
        &mut app,
        "ui.show",
        json!({"screen": "dialogue", "tree": tree, "speed": 0}),
    );
    app.update_n(10);
    let s = app
        .world
        .get::<Speaking>(guard)
        .expect("the guard says the first line");
    assert_eq!(s.text, "Halt. Who goes?");
    assert_eq!(s.line_id, "gate:a:1");
    assert_eq!(s.mood, "angry");
    assert_eq!(s.to, Some(hero));
    let run = s.run;
    api(&mut app, "dialogue.next", json!({}));
    app.update_n(5);
    let s = app
        .world
        .get::<Speaking>(hero)
        .expect("then the hero answers");
    assert_eq!(s.text, "A friend.");
    assert_eq!(s.to, Some(guard));
    assert_eq!(s.run, run, "one conversation, one run");
}
