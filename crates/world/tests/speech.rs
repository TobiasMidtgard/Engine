//! A spoken line puts `Speaking` on its speaker for as long as it lasts; the next line replaces
//! it, and it comes off when the line ends.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_world::*;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins(WorldPlugin);
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: 0.1 });
    app
}

#[test]
fn a_line_is_said_for_its_length_then_ends() {
    let mut app = app();
    let kit = app.world.spawn_empty().id();
    let you = app.world.spawn_empty().id();
    app.update();
    app.world.write_message(SpokenLine {
        to: Some(you),
        mood: "pained".into(),
        secs: 1.0,
        ..SpokenLine::new(kit, "Kit Fenn", "Take it.")
    });
    app.update();
    let s = app.world.get::<Speaking>(kit).expect("speaking").clone();
    assert_eq!(
        (s.text.as_str(), s.to, s.duration),
        ("Take it.", Some(you), 1.0)
    );
    app.update_n(5);
    assert!(app.world.get::<Speaking>(kit).is_some(), "still saying it");
    // A new line replaces the last; one with no length is timed from its text.
    let text = "Don't open it, whatever they tell you about it.";
    app.world
        .write_message(SpokenLine::new(kit, "Kit Fenn", text));
    app.update();
    let s = app.world.get::<Speaking>(kit).expect("speaking").clone();
    assert_eq!(s.text, text);
    assert!((s.duration - reading_time(text)).abs() < 1e-6);
    app.update_n((s.duration / 0.1) as usize + 3);
    assert!(app.world.get::<Speaking>(kit).is_none(), "the line ended");
}

#[test]
fn speech_say_writes_a_line() {
    let mut app = app();
    let kit = app.world.spawn_empty().id();
    app.update();
    let out = call_api(
        &mut app.world,
        "speech.say",
        serde_json::json!({"speaker": kit.to_bits(), "name": "Kit Fenn", "text": "Run.", "kind": "shout"}),
    )
    .expect("say");
    assert!((out["secs"].as_f64().unwrap() - 0.8).abs() < 1e-6);
    app.update();
    assert_eq!(
        app.world.get::<Speaking>(kit).map(|s| s.kind),
        Some(LineKind::Shout)
    );
}
