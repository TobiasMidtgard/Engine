//! Round 67: after the bell, the curfew, the taverns, the night book and the eaves (curfew.rs).

use super::arms::stand_in_arms;
use super::offices::{fact, go_to, offices, offices_town};
use super::*;

const COURT: [f64; 3] = [-33.0, 0.0, 21.0];
/// Wenna Kell's common room, where arms_town keeps her.
const TAVERN: [f64; 3] = [10.0, 0.0, -40.0];
/// The healer's house and Garr Holm's, for the eaves.
const VELL: [f64; 3] = [-60.0, 0.0, 40.0];
const HOLM: [f64; 3] = [-80.0, 0.0, 40.0];

fn curfew_town() -> LawTown {
    let mut t = offices_town();
    t._folder.write(
        "dialogue/shared/curfew.yarn",
        include_str!("../../../../assets/rpg/scripts/dialogue/shared/curfew.yarn"),
    );
    for (path, text) in [
        (
            "quests/after_the_bell.quest",
            include_str!("../../../../assets/rpg/scripts/quests/after_the_bell.quest"),
        ),
        (
            "quests/under_the_eaves.quest",
            include_str!("../../../../assets/rpg/scripts/quests/under_the_eaves.quest"),
        ),
        (
            "quests/the_closed_shutters.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_closed_shutters.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    t._folder.write(
        "places/curfew.places",
        r#"{
  "places": [],
  "curfew": {
    "bell_h": 21, "dawn_h": 5, "by": "Corran Pike", "at": "village.cross", "grace_h": 0.2,
    "sit": 2, "dark": 1, "held": 2, "evaded": 2, "eaves_fine": 2, "taverner": [2, 4, 6, 12]
  }
}"#,
    );
    for (name, at, home) in [
        ("Una Vell", VELL, "westend.vell"),
        ("Corran Pike", [-31.0, 0.0, 25.0], "halfbell.lockup"),
    ] {
        if crate::story::named(&mut t.app.world, name).is_none() {
            t.app.world.spawn((
                Name::new(name),
                Transform::from_xyz(at[0], at[1], at[2]),
                crate::quest_world::Talk::default(),
                Resident { home: home.into() },
            ));
        }
    }
    t.app.update_n(20);
    curfew(
        &mut t.app,
        json!({"act": "at", "at": COURT,
        "taverns": [{"who": "Wenna Kell", "at": TAVERN, "radius": 5.0}],
        "eaves": [
            {"house": "the healer's house", "who": "Una Vell", "at": VELL, "radius": 3.0},
            {"house": "the Holm house", "who": "Garr Holm", "at": HOLM, "radius": 3.0}
        ]}),
    );
    t
}

fn curfew(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.curfew", args).unwrap()
}

fn feet(app: &mut App, player: Entity, at: [f64; 3]) {
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(at[0], at[1], at[2]));
}

fn says(barks: &[(String, String)], who: &str, any: &[&str]) -> bool {
    barks
        .iter()
        .any(|(w, t)| w == who && any.iter().any(|a| t.starts_with(a)))
}

/// A quarter before nine Wenna Kell calls the last cup; at the bell she turns her drinkers
/// out, and tells the player again when they stay. For two chits she lets them sit on, the
/// shutters closed. Out in the street the watch asks who goes there, knows where they came
/// from ("Out of Wenna Kell's"), and lets them pass, no light on them. The next view hears it:
/// the watch presents Wenna for keeping drinkers past the bell (2 chits) and the player for
/// going abroad without a light (1 chit, paid at the cross).
#[test]
fn the_bell_shuts_the_tavern_and_a_kept_drinker_puts_the_taverner_before_the_view() {
    let LawTown {
        mut app,
        _folder,
        player,
        guard,
        ..
    } = curfew_town();
    let m = stand_in_arms(&mut app, 20, json!([]));
    go_to(&mut app, 3, 20.6);
    feet(&mut app, player, [TAVERN[0], 0.0, TAVERN[2] + 2.0]);
    night_at(&mut app, 20.8);
    let barks = said_for(&mut app, 60);
    assert!(
        says(&barks, "Wenna Kell", &["Last cups!", "Drink up."]),
        "{barks:?}"
    );
    assert_eq!(fact(&app, "curfew"), Value::Null, "not yet");
    night_at(&mut app, 21.02);
    let barks = said_for(&mut app, 60);
    assert!(
        says(
            &barks,
            "Wenna Kell",
            &["That's the bell.", "Curfew. Off home"]
        ),
        "{barks:?}"
    );
    assert_eq!(fact(&app, "curfew"), true);
    assert_eq!(curfew(&mut app, json!({}))["after_bell"], true);
    night_at(&mut app, 21.3);
    let barks = said_for(&mut app, 60);
    assert!(says(&barks, "Wenna Kell", &["You too,"]), "{barks:?}");
    // Two chits to sit on.
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/curfew.yarn", "node": "TavernSit", "owner": "Wenna Kell"}),
    )
    .unwrap();
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines.iter().any(|l| l.starts_with("Quiet, then")),
        "{lines:?}"
    );
    assert_eq!(m.lock().unwrap()["chits"], 18, "{}", m.lock().unwrap());
    assert_eq!(fact(&app, "sat_after_bell"), "Wenna Kell");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_closed_shutters"), "sitting");
    // Home through the dark: the watch asks.
    night_at(&mut app, 22.4);
    feet(&mut app, player, [0.0, 0.0, 0.0]);
    app.update_n(3);
    assert_eq!(curfew(&mut app, json!({}))["kept"][0]["left"], true);
    app.world
        .entity_mut(player)
        .insert(engine_world::LightOnBody { lux: 0.2 });
    tell(&mut app, "challenge", player, Some(guard), "", "");
    let options = options_shown(&mut app);
    assert!(
        options.contains(&"Only me, out late. I mean no harm.".to_string()),
        "{options:?}"
    );
    let lines = said(&mut app);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Abroad at this hour, and without a light.")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Out of Wenna Kell's, an hour and a half past the bell?")),
        "{lines:?}"
    );
    let i = options
        .iter()
        .position(|o| o == "Only me, out late. I mean no harm.")
        .unwrap();
    call_api(
        &mut app.world,
        "story.choose",
        json!({"index": i + 1, "pass": true}),
    )
    .unwrap();
    let _ = lines_until_done(&mut app, 300);
    app.update_n(3);
    let book = curfew(&mut app, json!({}));
    let met = book["nights"].as_array().unwrap();
    assert_eq!(met.len(), 1, "{book}");
    assert_eq!(met[0]["dark"], true, "{book}");
    assert_eq!(met[0]["from"], "Wenna Kell", "{book}");
    let held = met[0]["how"] == "held";
    let waiting = offices(&mut app, json!({}))["presents"].clone();
    let kinds: Vec<&str> = waiting
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["kind"].as_str().unwrap())
        .collect();
    assert!(kinds.contains(&"kept"), "{waiting}");
    assert!(
        kinds.contains(&if held { "held" } else { "dark" }),
        "{waiting}"
    );
    assert_eq!(fact(&app, "kept_found"), "Wenna Kell");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_closed_shutters"), "completed");
    assert_eq!(stage(&mut app, "after_the_bell"), "presented");
    // Dawn: the curfew lifts.
    go_to(&mut app, 4, 6.0);
    app.update_n(3);
    assert_eq!(fact(&app, "curfew"), false);
    // The view (day 5): the watch's presentments after the tithings.
    go_to(&mut app, 5, 12.9);
    feet(&mut app, player, COURT);
    if !held {
        app.world
            .entity_mut(player)
            .insert(engine_world::LightOnBody { lux: 20.0 });
    }
    night_at(&mut app, 13.05);
    let mut barks = said_for(&mut app, 300);
    night_at(&mut app, 13.6);
    barks.extend(said_for(&mut app, 2400));
    assert!(
        heard_say(
            &barks,
            "Watchman Aldo",
            "The watch presents Wenna Kell: kept drinkers in after the curfew bell."
        ),
        "{barks:?}"
    );
    assert!(
        says(
            &barks,
            "Wenna Kell",
            &["They begged one more cup", "The shutters were closed"]
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Aldous Penn", "Wenna Kell in mercy, 2 chits."),
        "{barks:?}"
    );
    assert!(
        barks.iter().any(|(w, t)| w == "Watchman Aldo"
            && t.starts_with("The watch presents")
            && t.contains("abroad after the curfew bell")),
        "{barks:?}"
    );
    let fine = if held { 2 } else { 1 };
    assert!(
        barks
            .iter()
            .any(|(w, t)| w == "Aldous Penn" && t.contains("in mercy") && t.contains("Paid.")),
        "{barks:?}"
    );
    assert_eq!(
        m.lock().unwrap()["chits"],
        18 - fine,
        "{}",
        m.lock().unwrap()
    );
    let book = offices(&mut app, json!({}));
    assert_eq!(book["presents"].as_array().unwrap().len(), 0, "{book}");
    assert_eq!(
        book["leets"][0]["watch"].as_array().unwrap().len(),
        2,
        "{book}"
    );
    assert_eq!(fact(&app, "walk_amerced"), 1);
    app.update_n(3);
    assert_eq!(stage(&mut app, "after_the_bell"), "completed");
}

/// The night book: passing with a light is no fault, and a watchman paid sees nobody; held
/// till morning is presented, and once a view has amerced the player for it, going without a
/// light is doubled. Standing still at the healer's wall after the bell, Una Vell asks who's
/// there and, the player still there, sees them: an eavesdropper for the view. Gone from
/// Garr Holm's wall before he looks out, nobody knows who it was. A save keeps the book.
#[test]
fn the_night_book_holds_what_the_watch_saw_and_a_householder_presents_an_eavesdropper() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = curfew_town();
    let m = stand_in_arms(&mut app, 30, json!([]));
    go_to(&mut app, 3, 21.5);
    feet(&mut app, player, [0.0, 0.0, 0.0]);
    app.update_n(3);
    assert_eq!(curfew(&mut app, json!({}))["after_bell"], true);
    // A lantern on them: no fault. A watchman paid: nothing to present.
    curfew(
        &mut app,
        json!({"act": "met", "guard": "Watchman Aldo", "how": "passed", "dark": false}),
    );
    curfew(
        &mut app,
        json!({"act": "met", "guard": "Corran Pike", "how": "bribed", "dark": true}),
    );
    assert_eq!(
        offices(&mut app, json!({}))["presents"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    // The next night, held till morning.
    go_to(&mut app, 4, 22.0);
    curfew(
        &mut app,
        json!({"act": "met", "guard": "Corran Pike", "how": "held", "dark": true}),
    );
    let waiting = offices(&mut app, json!({}))["presents"].clone();
    assert_eq!(waiting[0]["kind"], "held", "{waiting}");
    assert_eq!(waiting[0]["fine"], 2, "{waiting}");
    assert_eq!(waiting[0]["by"], "Corran Pike", "{waiting}");
    // The view reads it.
    go_to(&mut app, 5, 12.9);
    feet(&mut app, player, COURT);
    night_at(&mut app, 13.05);
    let mut barks = said_for(&mut app, 300);
    night_at(&mut app, 13.6);
    barks.extend(said_for(&mut app, 2400));
    assert!(
        barks
            .iter()
            .any(|(w, t)| w == "Corran Pike" && t.contains("held by the watch till morning")),
        "{barks:?}"
    );
    assert_eq!(m.lock().unwrap()["chits"], 28);
    // Out without a light again, after a view amerced them: doubled.
    go_to(&mut app, 6, 23.0);
    curfew(
        &mut app,
        json!({"act": "met", "guard": "Watchman Aldo", "how": "passed", "dark": true}),
    );
    let waiting = offices(&mut app, json!({}))["presents"].clone();
    assert_eq!(waiting[0]["kind"], "dark", "{waiting}");
    assert_eq!(waiting[0]["fine"], 2, "{waiting}");
    assert_eq!(waiting[0]["still"], true, "{waiting}");
    // Under the healer's eaves, still: asked, then seen.
    put(&mut app, "Una Vell", VELL);
    feet(&mut app, player, [VELL[0] + 3.5, 0.0, VELL[2]]);
    let barks = said_for(&mut app, 1800);
    assert!(
        says(
            &barks,
            "Una Vell",
            &["Who's out there?", "Who's that at my wall?"]
        ),
        "{barks:?}"
    );
    assert!(
        says(&barks, "Una Vell", &["The stranger!", "I see you,"]),
        "{barks:?}"
    );
    let waiting = offices(&mut app, json!({}))["presents"].clone();
    let eaves = waiting
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == "eaves")
        .cloned()
        .unwrap_or_else(|| panic!("{waiting}"));
    assert_eq!(eaves["by"], "Una Vell");
    assert_eq!(
        eaves["fault"],
        "listening under the eaves of the healer's house at night"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "under_the_eaves"), "seen");
    // At the Holm house's wall he hears them, and they are gone before he looks out.
    put(&mut app, "Garr Holm", HOLM);
    feet(&mut app, player, [HOLM[0] + 3.5, 0.0, HOLM[2]]);
    curfew(
        &mut app,
        json!({"act": "listen", "house": "the Holm house"}),
    );
    feet(&mut app, player, [HOLM[0] + 20.0, 0.0, HOLM[2]]);
    let barks = said_for(&mut app, 1200);
    assert!(
        says(
            &barks,
            "Garr Holm",
            &["Who's out there?", "Who's that at my wall?"]
        ),
        "{barks:?}"
    );
    assert!(
        says(&barks, "Garr Holm", &["Nobody.", "Gone, whoever"]),
        "{barks:?}"
    );
    let book = curfew(&mut app, json!({}));
    let hows: Vec<&str> = book["eaves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["how"].as_str().unwrap())
        .collect();
    assert_eq!(hows, vec!["seen", "gone"], "{book}");
    // A save keeps the night book and what waits for the view.
    let saved = crate::quest_play::save_state(&app.world);
    app.world.insert_resource(crate::curfew::Curfew::default());
    crate::quest_play::load_state(&mut app.world, &saved).unwrap();
    let book = curfew(&mut app, json!({}));
    assert_eq!(book["nights"].as_array().unwrap().len(), 4, "{book}");
    assert_eq!(
        offices(&mut app, json!({}))["presents"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}
