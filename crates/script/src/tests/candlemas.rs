//! Round 77: Candlemas, the candles, the meadow put in defence, the gap in the hedge and the
//! lambing fold (candlemas.rs).

use super::arms::stand_in_arms;
use super::offices::{fact, go_to, offices_town};
use super::*;

/// The shrine, the meadow, the meadow's hedge, the fold, and somewhere none can hear.
const SHRINE: [f64; 3] = [-40.0, 0.0, 70.0];
const MEAD: [f64; 3] = [60.0, 0.0, -40.0];
const GAP: [f64; 3] = [80.0, 0.0, -40.0];
const FOLD: [f64; 3] = [40.0, 0.0, 0.0];
const FAR: [f64; 3] = [-300.0, 0.0, -300.0];

/// Candlemas, and the morning after (the count).
const DAY: i64 = 8;

/// What the year left: the reeve Michaelmas chose (Round 74), and Christmas (Round 76): the
/// poor house's pot taken, the plough drawn forth.
struct Year {
    reeve: &'static str,
    pot_taken: bool,
    ploughed: bool,
}

fn candlemas_town(year: Year) -> LawTown {
    let mut t = offices_town();
    t._folder.write(
        "dialogue/shared/candlemas.yarn",
        include_str!("../../../../assets/rpg/scripts/dialogue/shared/candlemas.yarn"),
    );
    for (path, text) in [
        (
            "quests/the_meadow_in_defence.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_meadow_in_defence.quest"),
        ),
        (
            "quests/the_hedge_gap.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_hedge_gap.quest"),
        ),
        (
            "quests/the_lambing_fold.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_lambing_fold.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    let p = |a: [f64; 3]| format!("[{}, {}, {}]", a[0], a[1], a[2]);
    t._folder.write(
        "places/candlemas.places",
        &format!(
            r#"{{
  "places": [
    {{ "id": "cm.shrine", "name": "the shrine", "kind": "shrine", "at": {}, "radius": 3 }},
    {{ "id": "cm.mead", "name": "the common mead", "kind": "meadow", "at": {}, "radius": 12 }},
    {{ "id": "cm.gap", "name": "the gap in the mead hedge", "kind": "hedge", "at": {}, "radius": 4 }},
    {{ "id": "cm.fold", "name": "the lambing fold", "kind": "fold", "at": {}, "radius": 6 }}
  ],
  "candlemas": {{
    "reeve": "Aldous Penn", "hayward": "Lark Marsh", "keeper": "Mother Agnet", "shepherd": "Joss Arn",
    "poor": "Gerda Lowe", "horse_owner": "Ostrow", "gap_house": "Cobb Marsh", "day": {DAY}, "ask_days": 2,
    "stations": [
      {{ "kind": "candles", "id": "cm_candles", "at": "cm.shrine", "name": "the candles at the shrine", "h": 8 }},
      {{ "kind": "mead", "id": "cm_mead", "at": "cm.mead", "name": "the meadow put in defence", "h": 10 }},
      {{ "kind": "gap", "id": "cm_gap", "at": "cm.gap", "name": "the gap in the mead hedge", "h": 13 }},
      {{ "kind": "fold", "id": "cm_fold", "at": "cm.fold", "name": "the lambing fold", "h": 20 }},
      {{ "kind": "count", "id": "cm_count", "at": "cm.fold", "name": "the count at first light", "h": 7 }}
    ],
    "houses": ["Corin Wainer", "Orm Saddler", "Cobb Marsh", "Wenna Kell", "Gerda Lowe"],
    "ewes": 30, "lambs": 11, "truss": 2, "pound": 1
  }}
}}"#,
            p(SHRINE),
            p(MEAD),
            p(GAP),
            p(FOLD)
        ),
    );
    for (name, home) in FOLK {
        match crate::story::named(&mut t.app.world, name) {
            Some(e) => feet(&mut t.app, e, FOLD),
            None => {
                t.app.world.spawn((
                    Name::new(*name),
                    Transform::from_xyz(FOLD[0], FOLD[1], FOLD[2]),
                    crate::quest_world::Talk::default(),
                    Resident {
                        home: (*home).into(),
                    },
                ));
            }
        }
    }
    if !year.reeve.is_empty() {
        t.app.world.insert_resource(crate::michaelmas::Michaelmas {
            reeve: year.reeve.into(),
            account: "found".into(),
            hired: vec!["Joss Arn".into()],
            ended: true,
            ..Default::default()
        });
    }
    if year.pot_taken || year.ploughed {
        t.app.world.insert_resource(crate::christmas::Christmas {
            debtor: if year.pot_taken {
                "Gerda Lowe".into()
            } else {
                String::new()
            },
            owed: 4,
            due: if year.pot_taken { "pot" } else { "none" }.into(),
            ploughed: year.ploughed,
            ended: true,
            ..Default::default()
        });
    }
    t.app.update_n(20);
    t
}

const FOLK: &[(&str, &str)] = &[
    ("Aldous Penn", "westend.penn"),
    ("Lark Marsh", "westend.marsh"),
    ("Mother Agnet", "westend.vell"),
    ("Joss Arn", "yard.farmhouse"),
    ("Corin Wainer", "westend.wainer"),
    ("Orm Saddler", "westend.saddler"),
    ("Cobb Marsh", "westend.marsh"),
    ("Wenna Kell", "tavern"),
    ("Gerda Lowe", "westend.lowe"),
    ("Ostrow", "yard.farmhouse"),
];

fn cm(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.candlemas", args).unwrap()
}

fn feet(app: &mut App, who: Entity, at: [f64; 3]) {
    crate::quest_world::put_feet(&mut app.world, who, DVec3::new(at[0], at[1], at[2]));
}

/// Everyone at `at` (the test has no NPC AI to walk them), and the player with them (or far
/// off).
fn all_to(app: &mut App, player: Entity, at: [f64; 3], me: [f64; 3]) {
    for (i, (who, _)) in FOLK.iter().enumerate() {
        let Some(e) = crate::story::named(&mut app.world, who) else {
            continue;
        };
        let a = (i as f64) * 0.6;
        feet(app, e, [at[0] + 2.5 * a.cos(), 0.0, at[2] + 2.5 * a.sin()]);
    }
    feet(app, player, me);
}

fn near(at: [f64; 3]) -> [f64; 3] {
    [at[0] + 3.5, 0.0, at[2] + 1.0]
}

fn talk_through(app: &mut App, node: &str, owner: &str) -> Vec<String> {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/candlemas.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    lines_until_done(app, 400)
}

/// Picks the option starting `start` (its check, if any, decided `pass`) and the lines after.
fn choose(app: &mut App, start: &str, pass: Option<bool>) -> Vec<String> {
    let options = options_shown(app);
    let i = options
        .iter()
        .position(|o| o.starts_with(start))
        .unwrap_or_else(|| panic!("no '{start}' in {options:?}"));
    let mut args = json!({"index": i + 1});
    if let Some(p) = pass {
        args["pass"] = json!(p);
    }
    call_api(&mut app.world, "story.choose", args).unwrap();
    lines_until_done(app, 400)
}

/// Every line of every conversation so far (a bark can follow a talk at once).
fn all_lines(app: &mut App) -> Vec<String> {
    let state = call_api(&mut app.world, "story.state", json!({})).unwrap();
    state["all"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|c| c["lines"].as_array().cloned().unwrap_or_default())
        .map(|l| l["text"].as_str().unwrap_or_default().to_string())
        .collect()
}

fn has(lines: &[String], start: &str) -> bool {
    lines.iter().any(|l| l.starts_with(start))
}

/// The hayward asks the player's help two days before Candlemas.
fn asked(app: &mut App, player: Entity) {
    go_to(app, DAY - 2, 10.0);
    let hayward = crate::story::named(&mut app.world, "Lark Marsh").unwrap();
    feet(app, hayward, MEAD);
    feet(app, player, [MEAD[0] + 1.0, 0.0, MEAD[2]]);
    let lines = talk_through(app, "CmAsks", "Lark Marsh");
    assert!(
        has(&lines, "Candlemas is the day the meadow goes into defence."),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.contains("I walk it at 10")),
        "{lines:?}"
    );
    let lines = choose(app, "I'll come and help put it in defence.", None);
    assert!(has(&lines, "Good. Bring a stick."), "{lines:?}");
    app.update_n(3);
    assert_eq!(fact(app, "cm_asked"), true);
}

/// The hayward asks. At the shrine the candles are blessed and the plough light lit. On the
/// meadow the player has Ostrow's horse to the pinfold and buys Gerda's ewe a truss of hay; at the
/// hedge they stop Cobb's gap themselves. In the fold they hold the lantern while the shepherd
/// sets the twin on, and at the count they vouch for the dead ewe.
#[test]
fn the_meadow_kept_from_candlemas_and_the_twin_set_on_in_the_fold() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = candlemas_town(Year {
        reeve: "",
        pot_taken: false,
        ploughed: true,
    });
    stand_in_arms(&mut app, 10, json!([]));
    asked(&mut app, player);
    assert_eq!(stage(&mut app, "the_meadow_in_defence"), "asked");
    // The candles at the shrine.
    all_to(&mut app, player, SHRINE, near(SHRINE));
    go_to(&mut app, DAY, 8.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Mother Agnet", "Candlemas. Every house a candle"),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Mother Agnet",
            "And the plough light, out of the plough pennies."
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Lark Marsh",
            "Candlemas: half your wood and half your hay."
        ),
        "{barks:?}"
    );
    assert!(
        !heard_say(&barks, "Gerda Lowe", "No candle from me this year."),
        "{barks:?}"
    );
    // The meadow.
    all_to(&mut app, player, MEAD, near(MEAD));
    go_to(&mut app, DAY, 10.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(
            &barks,
            "Lark Marsh",
            "Candlemas, and the meadow goes into defence"
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Ostrow", "My horse grazed it all winter."),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "Ostrow's horse is still on the meadow"),
        "{lines:?}"
    );
    choose(&mut app, "The pinfold, the same as anyone's beast.", None);
    let lines = all_lines(&mut app);
    assert!(
        has(&lines, "The same as anyone's. Hup, there."),
        "{lines:?}"
    );
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Lark Marsh", "Into the pinfold. 1 penny, Ostrow"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Gerda Lowe", "Mine stays too."),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "Gerda Lowe's ewe, and no hay at home."),
        "{lines:?}"
    );
    choose(&mut app, "I'll buy you a truss of hay.", None);
    let lines = all_lines(&mut app);
    assert!(
        has(&lines, "A truss. That's the spring got through."),
        "{lines:?}"
    );
    let st = cm(&mut app, json!({}));
    assert_eq!(st["horse"], "pound", "{st}");
    assert_eq!(st["ewe"], "truss", "{st}");
    app.update_n(3);
    assert_eq!(
        quest(&mut app, "the_meadow_in_defence")["state"],
        "completed"
    );
    // The gap.
    all_to(&mut app, player, GAP, near(GAP));
    go_to(&mut app, DAY, 13.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(
            &barks,
            "Lark Marsh",
            "There's the gap where the hurdles should be"
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Cobb Marsh", "The hurdles rotted."),
        "{barks:?}"
    );
    lines_until_done(&mut app, 400);
    choose(&mut app, "Give me the hurdles.", None);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Cobb Marsh", "Stopped, and not by me."),
        "{barks:?}"
    );
    let st = cm(&mut app, json!({}));
    assert_eq!(st["gap"], "stopped", "{st}");
    assert_eq!(st["mead"], "kept", "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_hedge_gap")["state"], "completed");
    // The fold at night.
    all_to(&mut app, player, FOLD, near(FOLD));
    go_to(&mut app, DAY, 20.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Joss Arn", "Two ewes down tonight"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Joss Arn", "She's gone, and left a twin."),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "There's a way. Skin the dead lamb"),
        "{lines:?}"
    );
    choose(&mut app, "I'll hold the lantern.", None);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Joss Arn", "There. She's let it suck."),
        "{barks:?}"
    );
    let st = cm(&mut app, json!({}));
    assert_eq!(st["fold"], "lantern", "{st}");
    assert_eq!(st["lambs"], 12, "{st}");
    // The count at first light.
    all_to(&mut app, player, FOLD, near(FOLD));
    go_to(&mut app, DAY + 1, 7.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "30 ewes on the roll at Michaelmas, and I count 29."
        ),
        "{barks:?}"
    );
    assert!(
        !heard_say(&barks, "Aldous Penn", "A fell's easy come by."),
        "{barks:?}"
    );
    lines_until_done(&mut app, 400);
    choose(&mut app, "I was in the fold.", None);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "The fell on the roll, and the shepherd has"
        ),
        "{barks:?}"
    );
    let st = cm(&mut app, json!({}));
    assert_eq!(st["count"], "vouched", "{st}");
    assert_eq!(st["ended"], true, "{st}");
    assert_eq!(st["kept"].as_array().unwrap().len(), 5, "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_lambing_fold")["state"], "completed");
    assert_eq!(fact(&app, "cm_ended"), true);
}

/// Ostrow is reeve (Michaelmas took the richest holder) and Gerda's pot went at Christmas: no
/// candle from them. The player fails to drive Ostrow's horse off; wins Gerda's ewe the lane
/// verge; presents Cobb's gap. Saved and loaded. In the fold the player goes home and the twin
/// dies; at the count the hard reeve docks the shepherd's lamb.
#[test]
fn a_hard_reeve_keeps_the_horse_on_and_docks_the_shepherds_lamb() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = candlemas_town(Year {
        reeve: "Ostrow",
        pot_taken: true,
        ploughed: false,
    });
    stand_in_arms(&mut app, 10, json!([]));
    asked(&mut app, player);
    all_to(&mut app, player, SHRINE, near(SHRINE));
    go_to(&mut app, DAY, 8.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Gerda Lowe", "No candle from me this year."),
        "{barks:?}"
    );
    assert!(
        !heard_say(&barks, "Mother Agnet", "And the plough light"),
        "{barks:?}"
    );
    assert_eq!(cm(&mut app, json!({}))["unlit"], "Gerda Lowe");
    all_to(&mut app, player, MEAD, near(MEAD));
    go_to(&mut app, DAY, 10.02);
    said_for(&mut app, 400);
    lines_until_done(&mut app, 400);
    choose(&mut app, "I'll drive it off myself.", Some(false));
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Ostrow", "Touch my horse and see."),
        "{barks:?}"
    );
    lines_until_done(&mut app, 400);
    choose(&mut app, "Let her graze the lane verge", Some(true));
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Ostrow", "The verge by the lane, then."),
        "{barks:?}"
    );
    let st = cm(&mut app, json!({}));
    assert_eq!(st["horse"], "left", "{st}");
    assert_eq!(st["ewe"], "verge", "{st}");
    assert_eq!(st["mead"], "bitten", "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_meadow_in_defence")["state"], "failed");
    // Saved and loaded before the gap.
    let saved = crate::quest_play::save_state(&app.world);
    app.world
        .insert_resource(crate::candlemas::Candlemas::default());
    crate::quest_play::load_state(&mut app.world, &saved).unwrap();
    assert_eq!(cm(&mut app, json!({}))["horse"], "left");
    all_to(&mut app, player, GAP, near(GAP));
    go_to(&mut app, DAY, 13.02);
    said_for(&mut app, 400);
    lines_until_done(&mut app, 400);
    choose(&mut app, "Present it at the court.", None);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(
            &barks,
            "Lark Marsh",
            "Cobb Marsh, your stretch of the meadow hedge"
        ),
        "{barks:?}"
    );
    all_to(&mut app, player, FOLD, near(FOLD));
    go_to(&mut app, DAY, 20.02);
    said_for(&mut app, 400);
    lines_until_done(&mut app, 400);
    choose(&mut app, "I'll leave you to it.", None);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Joss Arn", "The twin's gone too."),
        "{barks:?}"
    );
    all_to(&mut app, player, FOLD, near(FOLD));
    go_to(&mut app, DAY + 1, 7.02);
    let barks = said_for(&mut app, 900);
    assert!(
        heard_say(&barks, "Ostrow", "A fell's easy come by."),
        "{barks:?}"
    );
    lines_until_done(&mut app, 400);
    choose(&mut app, "It's your roll.", None);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(
            &barks,
            "Joss Arn",
            "My lamb of the year, for a ewe that died lambing."
        ),
        "{barks:?}"
    );
    let st = cm(&mut app, json!({}));
    assert_eq!(st["gap"], "presented", "{st}");
    assert_eq!(st["fold"], "home", "{st}");
    assert_eq!(st["count"], "docked", "{st}");
    assert_eq!(st["lambs"], 11, "{st}");
    assert_eq!(st["ended"], true, "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_hedge_gap")["state"], "completed");
    assert_eq!(quest(&mut app, "the_lambing_fold")["state"], "failed");
}

/// Not at the fold, the player can't vouch at the count, but speaks for the shepherd and wins
/// (persuasion): their word taken.
#[test]
fn the_shepherds_word_taken_at_the_count_without_the_player_in_the_fold() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = candlemas_town(Year {
        reeve: "Ostrow",
        pot_taken: false,
        ploughed: false,
    });
    stand_in_arms(&mut app, 10, json!([]));
    for (hour, at) in [(8.02, SHRINE), (10.02, MEAD), (13.02, GAP), (20.02, FOLD)] {
        all_to(&mut app, player, at, FAR);
        go_to(&mut app, DAY, hour);
        app.update_n(10);
    }
    let st = cm(&mut app, json!({}));
    assert_eq!(st["fold"], "passed", "{st}");
    assert_eq!(st["lambs"], 11, "{st}");
    all_to(&mut app, player, FOLD, near(FOLD));
    go_to(&mut app, DAY + 1, 7.02);
    said_for(&mut app, 400);
    lines_until_done(&mut app, 400);
    let options = options_shown(&mut app);
    assert!(
        !options.iter().any(|o| o.starts_with("I was in the fold.")),
        "{options:?}"
    );
    choose(&mut app, "A shepherd loses ewes at lambing.", Some(true));
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(
            &barks,
            "Ostrow",
            "The fell on the roll, and the shepherd has"
        ),
        "{barks:?}"
    );
    let st = cm(&mut app, json!({}));
    assert_eq!(st["count"], "believed", "{st}");
    assert_eq!(st["ended"], true, "{st}");
}

/// Without the player: Ostrow's horse grazes on, Gerda's ewe goes to the pinfold, the gap stays
/// open, the twin dies, and the reeve (not a hard one) takes the shepherd's word. No quest
/// starts.
#[test]
fn candlemas_without_the_player_leaves_the_meadow_bitten() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = candlemas_town(Year {
        reeve: "",
        pot_taken: false,
        ploughed: false,
    });
    stand_in_arms(&mut app, 10, json!([]));
    go_to(&mut app, DAY - 1, 10.0);
    let lines = talk_through(&mut app, "CmPoorTalk", "Gerda Lowe");
    assert!(has(&lines, "Thin. Half your hay at Candlemas"), "{lines:?}");
    for (day, hour, at) in [
        (DAY, 8.02, SHRINE),
        (DAY, 10.02, MEAD),
        (DAY, 13.02, GAP),
        (DAY, 20.02, FOLD),
        (DAY + 1, 7.02, FOLD),
    ] {
        all_to(&mut app, player, at, FAR);
        go_to(&mut app, day, hour);
        app.update_n(10);
    }
    let st = cm(&mut app, json!({}));
    assert_eq!(st["horse"], "passed", "{st}");
    assert_eq!(st["ewe"], "passed", "{st}");
    assert_eq!(st["gap"], "passed", "{st}");
    assert_eq!(st["mead"], "bitten", "{st}");
    assert_eq!(st["fold"], "passed", "{st}");
    assert_eq!(st["count"], "believed", "{st}");
    assert_eq!(st["ended"], true, "{st}");
    assert_eq!(st["kept"].as_array().unwrap().len(), 0, "{st}");
    let notes = st["notes"].to_string();
    assert!(notes.contains("nobody moved Ostrow's horse"), "{notes}");
    app.update_n(3);
    for q in ["the_meadow_in_defence", "the_hedge_gap", "the_lambing_fold"] {
        assert!(
            quest(&mut app, q)["state"] != "active",
            "{q} started without the player"
        );
    }
    let lines = talk_through(&mut app, "CmPoorTalk", "Gerda Lowe");
    assert!(
        has(&lines, "Gone to the market from the pinfold."),
        "{lines:?}"
    );
}
