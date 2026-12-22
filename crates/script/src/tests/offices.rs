//! Round 66: titles the Valley gives, the tithing and the ale-taster (offices.rs).

use super::arms::stand_in_arms;
use super::*;

const COURT: [f64; 3] = [-33.0, 0.0, 21.0];

pub(super) fn offices_town() -> LawTown {
    let mut t = super::arms::arms_town();
    t._folder.write(
        "dialogue/shared/offices.yarn",
        include_str!("../../../../assets/rpg/scripts/dialogue/shared/offices.yarn"),
    );
    for (path, text) in [
        (
            "quests/in_the_tithing.quest",
            include_str!("../../../../assets/rpg/scripts/quests/in_the_tithing.quest"),
        ),
        (
            "quests/the_ale_taster.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_ale_taster.quest"),
        ),
        (
            "quests/the_ale_stake.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_ale_stake.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    t._folder.write(
        "places/offices.places",
        r#"{
  "places": [],
  "offices": {
    "reeve": "Aldous Penn", "with": "Orm Saddler", "instead": "Cobb Marsh",
    "view": { "every_days": 28, "offset": 5, "hour": 13 },
    "tithings": [
      { "pledge": "Ostrow", "of": "the farm and the fold", "hosts": ["Ostrow"] },
      { "pledge": "Garr Holm", "of": "the West End", "fault": "Tobb Lowe not come; at the woods, they say" },
      { "pledge": "Imke Dunmore", "of": "Halfbell and the tavern", "hosts": ["Imke Dunmore", "Wenna Kell"] }
    ],
    "brewers": [
      { "who": "Wenna Kell", "at": "tavern", "every_days": 3, "offset": 0, "hour": 9 },
      { "who": "Maddy Croft", "at": "halfbell", "every_days": 4, "offset": 1, "hour": 8, "bribes": true },
      { "who": "Gerda Lowe", "at": "westend.lowe", "every_days": 7, "offset": 2, "hour": 10, "defiant": true }
    ]
  }
}"#,
    );
    for (name, at, home) in [
        ("Ostrow", [-31.0, 0.0, 23.0], "yard.farmhouse"),
        ("Garr Holm", [-35.0, 0.0, 23.0], "westend.holm"),
        ("Orm Saddler", [-36.0, 0.0, 19.0], "westend.saddler"),
        ("Maddy Croft", [300.0, 0.0, 300.0], "halfbell.bunks"),
        ("Gerda Lowe", [-120.0, 0.0, 60.0], "westend.lowe"),
        ("Cobb Marsh", [-140.0, 0.0, 60.0], "westend.marsh"),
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
    // The view of arms keeps to its own tests.
    let _ = call_api(
        &mut t.app.world,
        "story.arms",
        json!({"act": "quiet", "quiet": true}),
    );
    t
}

pub(super) fn offices(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.offices", args).unwrap()
}

/// On to `day` at `hour` (game days from the start).
pub(super) fn go_to(app: &mut App, day: i64, hour: f64) {
    let now = crate::quest_world::game_hours(&app.world);
    let at = day as f64 * 24.0 + hour;
    assert!(at >= now, "{at} is before {now}");
    crate::quest_world::wait_hours(&mut app.world, at - now);
    app.update_n(2);
}

pub(super) fn fact(app: &App, name: &str) -> Value {
    app.world
        .resource::<crate::story::StoryFacts>()
        .values
        .get(name)
        .cloned()
        .unwrap_or(Value::Null)
}

/// A stranger received into the Valley with Wenna Kell answering for them.
fn received(app: &mut App) {
    call_api(
        &mut app.world,
        "story.stranger",
        json!({"act": "arrive", "origin": "lapsed_porter"}),
    )
    .unwrap();
    let ok = call_api(
        &mut app.world,
        "story.stranger",
        json!({"act": "offer", "who": "Wenna Kell"}),
    )
    .unwrap();
    assert_eq!(ok["host"], "Wenna Kell", "{ok}");
    app.world
        .resource_mut::<crate::stranger::Strangers>()
        .received = true;
    app.update_n(3);
}

/// The RPG's gifts recorded (the gallon of ale), chits as stand_in_arms keeps them.
fn record_gifts(
    app: &mut App,
    m: &Arc<std::sync::Mutex<Value>>,
) -> Arc<std::sync::Mutex<Vec<Value>>> {
    let gifts: Arc<std::sync::Mutex<Vec<Value>>> = Default::default();
    let (m, g) = (m.clone(), gifts.clone());
    app.register_api("rpg.give", "test", "{}", move |_, a| {
        let mut s = m.lock().unwrap();
        if a["item"] == "chit" {
            s["chits"] = json!(s["chits"].as_u64().unwrap() + a["count"].as_u64().unwrap());
        }
        g.lock().unwrap().push(a.clone());
        Ok(json!({"ok": true}))
    });
    gifts
}

fn choose_option(app: &mut App, text: &str) {
    let options = options_shown(app);
    let i = options
        .iter()
        .position(|o| o == text)
        .unwrap_or_else(|| panic!("no '{text}' in {options:?}"));
    call_api(&mut app.world, "story.choose", json!({"index": i + 1})).unwrap();
}

fn talk_offices(app: &mut App, node: &str, owner: &str) {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/offices.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

/// Received into the Valley, the player is told to come to the next view of frankpledge; at
/// it Imke Dunmore, chief pledge of the tithing Wenna Kell's guests join, brings them, they
/// swear and pay the tithing penny, and they are "of the Valley". The homage then names them
/// ale-taster with Orm Saddler; they take the office at the reeve's word.
#[test]
fn sworn_into_a_tithing_at_the_view_and_named_ale_taster() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = offices_town();
    let m = stand_in_arms(&mut app, 20, json!([]));
    received(&mut app);
    assert_eq!(fact(&app, "tithing_due"), "Imke Dunmore");
    app.update_n(3);
    assert_eq!(stage(&mut app, "in_the_tithing"), "due");
    // The view day (day 5), after the noon court; the player at the cross.
    go_to(&mut app, 5, 12.9);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(COURT[0], 0.0, COURT[2]));
    put(&mut app, "Imke Dunmore", [-31.5, 0.0, 19.0]);
    night_at(&mut app, 13.05);
    let book = offices(&mut app, json!({}));
    assert_eq!(book["leets"][0]["day"], 5, "{book}");
    let mut barks = said_for(&mut app, 300);
    night_at(&mut app, 13.6);
    barks.extend(said_for(&mut app, 2400));
    for (who, start) in [
        ("Aldous Penn", "The view of frankpledge!"),
        ("Aldous Penn", "Ostrow, for the farm and the fold."),
        ("Garr Holm", "All here but one, reeve: Tobb Lowe not come"),
        ("Aldous Penn", "Then the tithing's in mercy"),
        ("Imke Dunmore", ""),
        ("Aldous Penn", "Raise your hand."),
        ("Aldous Penn", "Sworn. A penny to the tithing"),
        (
            "Aldous Penn",
            "The homage names the ale-tasters for the year: Orm Saddler, and",
        ),
        ("Aldous Penn", "That's the view."),
    ] {
        assert!(heard_say(&barks, who, start), "{who}: {start}\n{barks:?}");
    }
    assert!(
        barks.iter().any(
            |(s, t)| s == "Imke Dunmore" && t.contains("I'll have them in mine")
                || s == "Imke Dunmore" && t.contains("My tithing will answer for them")
        ),
        "{barks:?}"
    );
    assert_eq!(fact(&app, "tithing"), "Imke Dunmore");
    assert_eq!(
        m.lock().unwrap()["chits"],
        19,
        "the tithing penny: {}",
        m.lock().unwrap()
    );
    let book = offices(&mut app, json!({}));
    assert_eq!(book["sworn"], true, "{book}");
    assert_eq!(book["office"], "ale_taster", "{book}");
    assert_eq!(book["answer"], "", "{book}");
    app.update_n(3);
    assert_eq!(stage(&mut app, "in_the_tithing"), "completed");
    assert_eq!(stage(&mut app, "the_ale_taster"), "chosen");
    // The reeve's topic: serve.
    talk_offices(&mut app, "OfficeAnswer", "Aldous Penn");
    choose_option(&mut app, "I'll serve.");
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Good. Every brew tasted")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "office_answer"), "serve");
    assert_eq!(fact(&app, "offices_style"), "ale-taster of the Valley");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_ale_taster"), "serving");
    // The view was over before the player came to the reeve's trestle (no answer in the time
    // it took), and they answered after it all the same.
    assert_eq!(offices(&mut app, json!({}))["leets"][0]["done"], true);
    assert!(fact(&app, "leet_done").as_i64().unwrap_or(0) > 0);
}

/// Absent from the view they were to be sworn at, the reeve says the tithing failed to bring
/// them, and the next view swears them. Excused for six chits, or refusing (in mercy twelve),
/// they are passed over the next view; silence is serving.
#[test]
fn absent_from_the_view_then_excused_refused_or_silent() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = offices_town();
    let m = stand_in_arms(&mut app, 40, json!([]));
    received(&mut app);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-200.0, 0.0, 200.0));
    go_to(&mut app, 5, 13.05);
    night_at(&mut app, 13.6);
    let _ = said_for(&mut app, 600);
    night_at(&mut app, 14.7);
    let barks = said_for(&mut app, 1600);
    assert!(
        barks
            .iter()
            .any(|(s, t)| s == "Aldous Penn" && t.contains("you were to bring them. Not here.")),
        "{barks:?}"
    );
    assert_eq!(fact(&app, "tithing_absent"), 6);
    app.update_n(3);
    assert_eq!(stage(&mut app, "in_the_tithing"), "missed");
    let book = offices(&mut app, json!({}));
    assert_eq!(book["sworn"], false, "{book}");
    assert_eq!(
        book["office"], "",
        "not chosen before they're sworn: {book}"
    );
    // The next view: sworn, chosen, and pays to be excused.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(COURT[0], 0.0, COURT[2]));
    go_to(&mut app, 33, 13.05);
    night_at(&mut app, 13.6);
    let _ = said_for(&mut app, 2400);
    let book = offices(&mut app, json!({}));
    assert_eq!(book["sworn"], true, "{book}");
    assert_eq!(book["office"], "ale_taster", "{book}");
    let r = offices(&mut app, json!({"act": "answer", "how": "excuse"}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(m.lock().unwrap()["chits"], 40 - 1 - 6);
    assert_eq!(r["office"], "", "{r}");
    let barks = said_for(&mut app, 600);
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "6 chits, and you're excused for the year. Cobb Marsh serves"
        ),
        "{barks:?}"
    );
    // Passed over at the next view.
    go_to(&mut app, 61, 13.05);
    night_at(&mut app, 13.6);
    let _ = said_for(&mut app, 2400);
    assert_eq!(offices(&mut app, json!({}))["office"], "");
    // The one after: chosen; refuses.
    go_to(&mut app, 89, 13.05);
    night_at(&mut app, 13.6);
    let _ = said_for(&mut app, 2400);
    let r = offices(&mut app, json!({"act": "answer", "how": "refuse"}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["owed"], 12, "{r}");
    let rs = app.world.resource::<crate::rumour::Rumours>();
    assert!(
        rs.rumours.iter().any(|x| x.kind == "office_refused"),
        "word goes round"
    );
    // Two views on: chosen again, and says nothing for a day: serves.
    go_to(&mut app, 145, 13.05);
    night_at(&mut app, 13.6);
    let _ = said_for(&mut app, 2400);
    assert_eq!(offices(&mut app, json!({}))["answer"], "");
    go_to(&mut app, 146, 14.0);
    app.update_n(3);
    let book = offices(&mut app, json!({}));
    assert_eq!(book["answer"], "serve", "{book}");
    assert_eq!(book["office"], "ale_taster", "{book}");
}

/// The ale-taster's round: Wenna Kell's ale is up and she cries for the taster; it's thin and
/// her quart not sealed (half the price, the quart noted); Gerda Lowe sold before the taster
/// came and says she brews as she likes; Maddy Croft offers a gallon to pass thin ale; a brew
/// nobody tasted is sold anyway. At the next view the presentments are read and the brewers
/// amerced (Gerda twice over the second time), the brew left untasted is neglect, and a gallon
/// found out sees the taster discharged. A save keeps the whole book.
#[test]
fn the_taster_tastes_each_brew_and_presents_the_faults_at_the_next_view() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = offices_town();
    let m = stand_in_arms(&mut app, 60, json!([]));
    let gifts = record_gifts(&mut app, &m);
    let s = crate::stranger::Strangers {
        decided: true,
        ..Default::default()
    };
    crate::stranger::restore(&mut app.world, s);
    app.update_n(3);
    assert_eq!(
        offices(&mut app, json!({}))["how"],
        "born",
        "born here: in a tithing"
    );
    // Day 6: chosen at a view of the offices' own (the test's), and serving.
    go_to(&mut app, 6, 8.0);
    let r = offices(&mut app, json!({"act": "office"}));
    assert_eq!(r["ok"], true, "{r}");
    // Wenna's day (day 6 % 3 == 0), 9:00: her ale is up; she cries when the taster comes by.
    put(&mut app, "Wenna Kell", [10.0, 0.0, -40.0]);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-60.0, 0.0, 60.0));
    let _ = offices(&mut app, json!({"act": "quiet", "quiet": true}));
    go_to(&mut app, 6, 9.1);
    let r = offices(
        &mut app,
        json!({"act": "brew", "who": "Wenna Kell", "quality": "thin", "sealed": false}),
    );
    assert_eq!(r["ok"], true, "{r}");
    let _ = offices(&mut app, json!({"act": "quiet", "quiet": false}));
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_ale_stake"), "up");
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(6.0, 0.0, -36.0));
    let barks = said_for(&mut app, 300);
    assert!(
        barks
            .iter()
            .any(|(s, t)| s == "Wenna Kell" && t.contains("Taster")),
        "{barks:?}"
    );
    talk_offices(&mut app, "AleTaste", "Wenna Kell");
    choose_option(&mut app, "Thin. Half the price, no more.");
    choose_option(&mut app, "Your quart's not sealed. That's for the court.");
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines.iter().any(|l| l.starts_with("It's thin this time.")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.starts_with("Half price!")),
        "{lines:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_ale_stake"), "completed");
    // Gerda: good ale, sold early, and she won't be told.
    put(&mut app, "Gerda Lowe", [-120.0, 0.0, 60.0]);
    let _ = offices(
        &mut app,
        json!({"act": "brew", "who": "Gerda Lowe", "quality": "good", "sealed": true, "early": true}),
    );
    talk_offices(&mut app, "AleTaste", "Gerda Lowe");
    choose_option(&mut app, "Good ale. Sell it at the full price.");
    choose_option(
        &mut app,
        "You sold before I tasted it. That's for the court.",
    );
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Sold half of it already.")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("I brew as I like, taster or no taster.")),
        "{lines:?}"
    );
    // Maddy: thin, and a gallon in it.
    let _ = offices(
        &mut app,
        json!({"act": "brew", "who": "Maddy Croft", "quality": "thin", "sealed": true}),
    );
    talk_offices(&mut app, "AleTaste", "Maddy Croft");
    choose_option(&mut app, "Call it good. I'll take that gallon.");
    let lines = lines_until_done(&mut app, 300);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("there's a gallon in it for you")),
        "{lines:?}"
    );
    assert!(
        gifts
            .lock()
            .unwrap()
            .iter()
            .any(|g| g["item"] == "ale" && g["count"] == 2),
        "{:?}",
        gifts.lock().unwrap()
    );
    // Day 12 (Wenna's, and nobody else's), and the taster never comes: sold untasted.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-200.0, 0.0, 200.0));
    go_to(&mut app, 12, 9.5);
    app.update_n(3);
    go_to(&mut app, 12, 16.0);
    app.update_n(3);
    assert_eq!(fact(&app, "ale_untasted"), "Wenna Kell");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_ale_stake"), "failed");
    // A save keeps it all.
    let saved = crate::quest_play::save_state(&app.world);
    let before = offices(&mut app, json!({}));
    crate::quest_play::load_state(&mut app.world, &saved).unwrap();
    let after = offices(&mut app, json!({}));
    assert_eq!(before["brews"], after["brews"]);
    assert_eq!(after["office"], "ale_taster");
    // The next view (day 33): the account.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(COURT[0], 0.0, COURT[2]));
    put(&mut app, "Gerda Lowe", [-30.0, 0.0, 18.0]);
    put(&mut app, "Wenna Kell", [-35.0, 0.0, 18.0]);
    go_to(&mut app, 33, 13.05);
    night_at(&mut app, 13.6);
    let barks = said_for(&mut app, 3600);
    for (who, start) in [
        ("Aldous Penn", "Ale-taster."),
        (
            "Aldous Penn",
            "The ale-taster presents Wenna Kell: sold by a quart not sealed.",
        ),
        ("Aldous Penn", "Wenna Kell in mercy, 1 chit."),
        (
            "Aldous Penn",
            "The ale-taster presents Gerda Lowe: sold their ale before the tasters came.",
        ),
        ("Gerda Lowe", "I brew as I like, taster or no taster."),
        ("Aldous Penn", "Gerda Lowe in mercy, 2 chits."),
        (
            "Aldous Penn",
            "And one brew sold that the taster never came to taste.",
        ),
    ] {
        assert!(heard_say(&barks, who, start), "{who}: {start}\n{barks:?}");
    }
    let book = offices(&mut app, json!({}));
    let leet = book["leets"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(leet["neglect"], 1, "{leet}");
    let maddy_day = 6.to_string();
    let found = crate::rumour::roll(&["Maddy Croft", &maddy_day, "gallon_told"], 1)
        < crate::offices::BRIBE_FOUND_P;
    if found {
        assert_eq!(leet["bribes"], json!(["Maddy Croft"]), "{leet}");
        assert_eq!(leet["discharged"], true, "{leet}");
        assert!(
            barks
                .iter()
                .any(|(s, t)| s == "Orm Saddler" && t.contains("walked off with a gallon")),
            "{barks:?}"
        );
        assert!(
            heard_say(&barks, "Aldous Penn", "The court discharges"),
            "{barks:?}"
        );
        assert_eq!(book["office"], "", "{book}");
        assert_eq!(fact(&app, "office_discharged"), 34);
    } else {
        assert_eq!(leet["discharged"], false, "{leet}");
        assert!(
            heard_say(&barks, "Aldous Penn", "The homage names"),
            "chosen again: {barks:?}"
        );
        assert_eq!(book["office"], "ale_taster", "{book}");
        assert_eq!(book["again"], true, "{book}");
    }
}

/// Folk greet the ale-taster by the office.
#[test]
fn folk_greet_the_ale_taster_by_the_office() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = offices_town();
    let _m = stand_in_arms(&mut app, 10, json!([]));
    let _ = offices(&mut app, json!({"act": "office"}));
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(COURT[0], 0.0, COURT[2]));
    put(&mut app, "Ostrow", [-31.0, 0.0, 22.0]);
    let r = call_api(
        &mut app.world,
        "story.arms",
        json!({"act": "notice", "who": "Ostrow", "kind": "Office"}),
    )
    .unwrap();
    assert_eq!(r["kind"], "Office", "{r}");
    let barks = said_for(&mut app, 200);
    assert!(
        barks
            .iter()
            .any(|(s, t)| s == "Ostrow" && t.contains("ale-taster")),
        "{barks:?}"
    );
}
