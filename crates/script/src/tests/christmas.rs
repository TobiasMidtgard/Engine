//! Round 76: Christmas, the Yule log, the Christmas hens, the lord's dinner and the plough
//! (christmas.rs).

use super::arms::stand_in_arms;
use super::offices::{fact, go_to, offices_town};
use super::*;

/// The chase, the court under the oak, the hall, the cross, and somewhere none can hear.
const CHASE: [f64; 3] = [60.0, 0.0, -40.0];
const COURT: [f64; 3] = [40.0, 0.0, 0.0];
const HALL: [f64; 3] = [-40.0, 0.0, 70.0];
const CROSS: [f64; 3] = [0.0, 0.0, -60.0];
const FAR: [f64; 3] = [-300.0, 0.0, -300.0];

/// Christmas Eve, Christmas Day, and the day the plough goes out.
const EVE: i64 = 8;
const DAY: i64 = 9;
const PLOUGH: i64 = 12;

/// What Michaelmas (Round 74) and Martinmas (Round 75) left: the reeve taken, and whether a
/// rent was given grace till Christmas.
struct Year {
    reeve: &'static str,
    grace: bool,
}

fn christmas_town(year: Year) -> LawTown {
    let mut t = offices_town();
    t._folder.write(
        "dialogue/shared/christmas.yarn",
        include_str!("../../../../assets/rpg/scripts/dialogue/shared/christmas.yarn"),
    );
    for (path, text) in [
        (
            "quests/the_yule_log.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_yule_log.quest"),
        ),
        (
            "quests/the_christmas_hens.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_christmas_hens.quest"),
        ),
        (
            "quests/the_lords_dinner.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_lords_dinner.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    let p = |a: [f64; 3]| format!("[{}, {}, {}]", a[0], a[1], a[2]);
    t._folder.write(
        "places/christmas.places",
        &format!(
            r#"{{
  "places": [
    {{ "id": "ch.chase", "name": "the dead oak in the chase", "kind": "wood", "at": {}, "radius": 6 }},
    {{ "id": "ch.court", "name": "the court under the oak", "kind": "court", "at": {}, "radius": 5 }},
    {{ "id": "ch.hall", "name": "the lord's hall", "kind": "hall", "at": {}, "radius": 8 }},
    {{ "id": "ch.cross", "name": "the market cross", "kind": "cross", "at": {}, "radius": 3 }}
  ],
  "michaelmas": {{
    "reeve": "Aldous Penn", "hayward": "Lark Marsh", "keeper": "Mother Agnet", "foreman": "Garr Holm",
    "day": 400, "ask_days": 2, "richest": "Ostrow",
    "stations": [
      {{ "kind": "account", "id": "account", "at": "ch.court", "name": "the Michaelmas court", "h": 9 }}
    ]
  }},
  "christmas": {{
    "reeve": "Aldous Penn", "hayward": "Lark Marsh", "keeper": "Mother Agnet", "foreman": "Garr Holm",
    "poor": "Gerda Lowe", "eve": {EVE}, "day": {DAY}, "plough_day": {PLOUGH}, "ask_days": 2,
    "stations": [
      {{ "kind": "yule", "id": "ch_yule", "at": "ch.chase", "name": "the dead oak in the chase", "h": 9 }},
      {{ "kind": "hens", "id": "ch_hens", "at": "ch.court", "name": "the Christmas hens under the oak", "h": 15 }},
      {{ "kind": "dinner", "id": "ch_dinner", "at": "ch.hall", "name": "the lord's dinner in the hall", "h": 12 }},
      {{ "kind": "plough", "id": "ch_plough", "at": "ch.cross", "name": "the plough drawn forth", "h": 8 }}
    ],
    "houses": [
      {{ "who": "Corin Wainer", "hen": true }},
      {{ "who": "Orm Saddler", "hen": false }},
      {{ "who": "Cobb Marsh", "hen": true }},
      {{ "who": "Wenna Kell", "hen": true }},
      {{ "who": "Gerda Lowe", "hen": true }},
      {{ "who": "Garr Holm", "hen": true }}
    ],
    "hands": ["Corin Wainer", "Cobb Marsh", "Orm Saddler"],
    "team": ["Kit Fenn", "Edric Holm"],
    "rent": 4, "candle_h": 1.0
  }}
}}"#,
            p(CHASE),
            p(COURT),
            p(HALL),
            p(CROSS)
        ),
    );
    for (name, home) in FOLK {
        match crate::story::named(&mut t.app.world, name) {
            Some(e) => feet(&mut t.app, e, COURT),
            None => {
                t.app.world.spawn((
                    Name::new(*name),
                    Transform::from_xyz(COURT[0], COURT[1], COURT[2]),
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
            ended: true,
            ..Default::default()
        });
    }
    if year.grace {
        t.app.world.insert_resource(crate::martinmas::Martinmas {
            debtor: "Gerda Lowe".into(),
            owed: 4,
            rent: "grace".into(),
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
    ("Garr Holm", "westend.holm"),
    ("Corin Wainer", "westend.wainer"),
    ("Orm Saddler", "westend.saddler"),
    ("Cobb Marsh", "westend.marsh"),
    ("Wenna Kell", "tavern"),
    ("Gerda Lowe", "westend.lowe"),
    ("Kit Fenn", "westend.fenn"),
    ("Edric Holm", "westend.holm"),
    ("Ostrow", "yard.farmhouse"),
];

fn ch(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.christmas", args).unwrap()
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
        let a = (i as f64) * 0.5;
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
        json!({"path": "dialogue/shared/christmas.yarn", "node": node, "owner": owner}),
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

/// The keeper bids the player to the dinner two days before Christmas Eve.
fn bidden(app: &mut App, player: Entity) {
    go_to(app, EVE - 2, 10.0);
    let keeper = crate::story::named(&mut app.world, "Mother Agnet").unwrap();
    feet(app, keeper, HALL);
    feet(app, player, [HALL[0] + 1.0, 0.0, HALL[2]]);
    let lines = talk_through(app, "ChAsks", "Mother Agnet");
    assert!(
        has(
            &lines,
            "The lord gives the vill its dinner in the hall on Christmas Day, at 12 by the bell."
        ),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.contains("at 9 in the morning")),
        "{lines:?}"
    );
    let lines = choose(
        app,
        "I'll carry the log, and I'll come to the dinner.",
        None,
    );
    assert!(has(&lines, "Bring a faggot for the fire"), "{lines:?}");
    app.update_n(3);
    assert_eq!(fact(app, "ch_asked"), true);
}

/// The keeper bids the player. At the chase the player wins Gerda a faggot off the dead oak,
/// by hook or by crook. Under the oak every house brings its fowl (Orm a penny), and nothing
/// is owed. At the dinner the old oak burns bright; Gerda has no cloth and takes the player's
/// home with all that is left on it. The two candles burn one after the other, and when the
/// Twelve Days are done the plough is drawn forth.
#[test]
fn a_faggot_by_hook_or_by_crook_and_the_players_cloth_make_a_good_christmas() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = christmas_town(Year {
        reeve: "",
        grace: false,
    });
    stand_in_arms(&mut app, 10, json!([]));
    bidden(&mut app, player);
    assert_eq!(stage(&mut app, "the_yule_log"), "asked");
    // Christmas Eve at the chase.
    all_to(&mut app, player, CHASE, near(CHASE));
    go_to(&mut app, EVE, 9.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Garr Holm", "There she lies, the old oak limb"),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Garr Holm",
            "Dead wood, or what a hook or a crook pulls down."
        ),
        "{barks:?}"
    );
    assert!(
        !heard_say(&barks, "Aldous Penn", "Leave that rotten old limb."),
        "{barks:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_yule_log"), "log");
    let lines = lines_until_done(&mut app, 400);
    assert!(has(&lines, "She's heavy, the old limb."), "{lines:?}");
    assert!(
        !has(&lines, "The reeve wants the standing ash down"),
        "{lines:?}"
    );
    choose(&mut app, "And Gerda Lowe carries no faggot?", Some(true));
    let lines = all_lines(&mut app);
    assert!(has(&lines, "Fair. Hooks up, all of you"), "{lines:?}");
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(
            &barks,
            "Gerda Lowe",
            "A faggot of my own for the hall fire."
        ),
        "{barks:?}"
    );
    let st = ch(&mut app, json!({}));
    assert_eq!(st["yule"], "gerda", "{st}");
    assert_eq!(st["faggot"], true, "{st}");
    assert_eq!(st["fire"], "bright", "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_yule_log")["state"], "completed");
    // The hens under the oak.
    all_to(&mut app, player, COURT, near(COURT));
    go_to(&mut app, EVE, 15.02);
    let barks = said_for(&mut app, 500);
    assert!(
        heard_say(&barks, "Aldous Penn", "The Christmas rent, and a fowl"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Corin Wainer", "One hen, and a fat one."),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Orm Saddler", "The fox had my hens at Allhallows."),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Lark Marsh",
            "6 houses: 5 hens and a penny in place of a hen."
        ),
        "{barks:?}"
    );
    let st = ch(&mut app, json!({}));
    assert_eq!(st["due"], "none", "{st}");
    assert_eq!(st["hens"], 5, "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_christmas_hens")["state"], "completed");
    // Gerda before the dinner.
    let lines = talk_through(&mut app, "ChPoorTalk", "Gerda Lowe");
    assert!(has(&lines, "I've a faggot for the fire now"), "{lines:?}");
    // The dinner at noon.
    all_to(&mut app, player, HALL, near(HALL));
    go_to(&mut app, DAY, 12.02);
    let barks = said_for(&mut app, 500);
    assert!(
        heard_say(
            &barks,
            "Mother Agnet",
            "Faggots on the fire, dishes on the board"
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Garr Holm", "Look at the old oak burn."),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Mother Agnet", "The first candle's lit."),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(has(&lines, "I brought my dish and my mug."), "{lines:?}");
    choose(&mut app, "Take my cloth.", None);
    let lines = all_lines(&mut app);
    assert!(has(&lines, "Yours? Then the children eat"), "{lines:?}");
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Garr Holm", "All that is left on their own cloth"),
        "{barks:?}"
    );
    let st = ch(&mut app, json!({}));
    assert_eq!(st["cloth"], "cloth", "{st}");
    assert_eq!(st["candle"], 1, "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_lords_dinner")["state"], "completed");
    // The candles.
    go_to(&mut app, DAY, 13.1);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Mother Agnet", "The first candle's down."),
        "{barks:?}"
    );
    assert_eq!(ch(&mut app, json!({}))["candle"], 2);
    go_to(&mut app, DAY, 14.1);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(
            &barks,
            "Mother Agnet",
            "The candle's out, and so is the ale."
        ),
        "{barks:?}"
    );
    assert_eq!(ch(&mut app, json!({}))["candle"], 3);
    // The plough goes out.
    all_to(&mut app, player, CROSS, near(CROSS));
    go_to(&mut app, PLOUGH, 8.02);
    let barks = said_for(&mut app, 500);
    assert!(
        heard_say(&barks, "Kit Fenn", "Forth the plough!"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Mother Agnet", "Ale and bread from the hall"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Aldous Penn", "The Twelve Days are done."),
        "{barks:?}"
    );
    let st = ch(&mut app, json!({}));
    assert_eq!(st["ended"], true, "{st}");
    assert_eq!(st["kept"].as_array().unwrap().len(), 4, "{st}");
    assert_eq!(fact(&app, "ch_ended"), true);
}

/// Martinmas gave Gerda till Christmas. The player misses the chase, so the oak comes late.
/// Under the oak the rent comes due, and the player wins Gerda the Twelve Days: no distress
/// till the plough goes out. At the dinner the fire is low, and the player shares their
/// cloth. When the plough is drawn forth, the pennies gathered at the doors pay the rent.
#[test]
fn the_twelve_days_hold_off_the_distress_and_the_plough_pennies_pay_the_rent() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = christmas_town(Year {
        reeve: "",
        grace: true,
    });
    stand_in_arms(&mut app, 10, json!([]));
    assert_eq!(
        crate::christmas::grace_due(&app.world),
        Some(("Gerda Lowe".to_string(), 4))
    );
    // The chase, without the player.
    all_to(&mut app, player, CHASE, FAR);
    go_to(&mut app, EVE, 9.02);
    app.update_n(10);
    let st = ch(&mut app, json!({}));
    assert_eq!(st["yule"], "late", "{st}");
    assert_eq!(st["fire"], "low", "{st}");
    // The hens.
    all_to(&mut app, player, COURT, near(COURT));
    go_to(&mut app, EVE, 15.02);
    let barks = said_for(&mut app, 600);
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "And there's the rent written on the roll at Martinmas: Gerda Lowe, 4 pennies"
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Gerda Lowe", "I haven't got it."),
        "{barks:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_christmas_hens"), "hens");
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "Gerda Lowe had their grace at Martinmas."),
        "{lines:?}"
    );
    assert!(has(&lines, "I'll take the brass pot"), "{lines:?}");
    choose(
        &mut app,
        "No works are owed in the Twelve Days.",
        Some(true),
    );
    let lines = all_lines(&mut app);
    assert!(has(&lines, "Till the plough goes out, then."), "{lines:?}");
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "Written on the roll: Gerda Lowe, 4 pennies, when the plough goes out."
        ),
        "{barks:?}"
    );
    assert_eq!(ch(&mut app, json!({}))["due"], "twelve");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_christmas_hens"), "twelve");
    // The dinner.
    all_to(&mut app, player, HALL, near(HALL));
    go_to(&mut app, DAY, 12.02);
    let barks = said_for(&mut app, 500);
    assert!(
        heard_say(&barks, "Garr Holm", "The log came late and the fire's low."),
        "{barks:?}"
    );
    lines_until_done(&mut app, 400);
    choose(&mut app, "Sit with me.", None);
    assert_eq!(ch(&mut app, json!({}))["cloth"], "share");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_lords_dinner")["state"], "completed");
    // The plough pays it.
    all_to(&mut app, player, CROSS, near(CROSS));
    go_to(&mut app, PLOUGH, 8.02);
    let barks = said_for(&mut app, 600);
    assert!(
        heard_say(
            &barks,
            "Kit Fenn",
            "The plough pennies are counted. Enough for the plough light and 4 over, for Gerda \
             Lowe's rent."
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Gerda Lowe", "Paid off the plough."),
        "{barks:?}"
    );
    let st = ch(&mut app, json!({}));
    assert_eq!(st["due"], "ploughed", "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_christmas_hens")["state"], "completed");
}

/// Michaelmas took Ostrow for reeve, and Martinmas gave Gerda till Christmas. At the chase the
/// reeve wants the standing ash, and the player fells it: the hayward will present it. Under
/// the oak the player leaves the rent to the reeve's office, and Gerda's brass pot goes. At the
/// dinner the green ash smokes; Gerda has no pot and no cloth, and the player leaves them at
/// the door end. A save and a load in the middle keep it.
#[test]
fn a_hard_reeve_fells_the_ash_and_takes_the_pot_and_the_poor_house_eats_at_the_door() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = christmas_town(Year {
        reeve: "Ostrow",
        grace: true,
    });
    stand_in_arms(&mut app, 10, json!([]));
    assert!(crate::christmas::hard_reeve(&app.world));
    bidden(&mut app, player);
    all_to(&mut app, player, CHASE, near(CHASE));
    go_to(&mut app, EVE, 9.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Ostrow", "Leave that rotten old limb."),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "The reeve wants the standing ash down instead."),
        "{lines:?}"
    );
    choose(&mut app, "Fell the ash.", None);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(
            &barks,
            "Lark Marsh",
            "A standing ash, out of the lord's chase."
        ),
        "{barks:?}"
    );
    let st = ch(&mut app, json!({}));
    assert_eq!(st["yule"], "green", "{st}");
    assert_eq!(st["fire"], "smoke", "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_yule_log")["state"], "failed");
    // A save and a load.
    let saved = crate::quest_play::save_state(&app.world);
    crate::quest_play::load_state(&mut app.world, &saved).unwrap();
    assert_eq!(ch(&mut app, json!({}))["yule"], "green");
    // The hens.
    all_to(&mut app, player, COURT, near(COURT));
    go_to(&mut app, EVE, 15.02);
    said_for(&mut app, 600);
    let lines = lines_until_done(&mut app, 600);
    assert!(
        has(&lines, "The brass pot's worth the rent and more."),
        "{lines:?}"
    );
    choose(&mut app, "It's your office.", None);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(
            &barks,
            "Gerda Lowe",
            "My pot. What do I cook the broth in now?"
        ),
        "{barks:?}"
    );
    let st = ch(&mut app, json!({}));
    assert_eq!(st["due"], "pot", "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_christmas_hens")["state"], "failed");
    // The dinner.
    all_to(&mut app, player, HALL, near(HALL));
    go_to(&mut app, DAY, 12.02);
    let barks = said_for(&mut app, 500);
    assert!(
        heard_say(&barks, "Garr Holm", "Green ash. It hisses and it smokes"),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "No pot, no dish. I brought a mug."),
        "{lines:?}"
    );
    choose(&mut app, "Bring one next year.", None);
    assert_eq!(ch(&mut app, json!({}))["cloth"], "none");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_lords_dinner")["state"], "failed");
}

/// The player keeps none of it. A hard reeve fells the ash, takes Gerda's pot for the rent
/// given grace, Gerda eats at the door end, and the Twelve Days end without anyone asking the
/// player anything: no quest starts.
#[test]
fn christmas_without_the_player_passes_on_the_reeves_word() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = christmas_town(Year {
        reeve: "Ostrow",
        grace: true,
    });
    stand_in_arms(&mut app, 10, json!([]));
    go_to(&mut app, EVE - 1, 10.0);
    let lines = talk_through(&mut app, "ChPoorTalk", "Gerda Lowe");
    assert!(has(&lines, "Every house brings a faggot"), "{lines:?}");
    for (day, hour, at) in [
        (EVE, 9.02, CHASE),
        (EVE, 15.02, COURT),
        (DAY, 12.02, HALL),
        (PLOUGH, 8.02, CROSS),
    ] {
        all_to(&mut app, player, at, FAR);
        go_to(&mut app, day, hour);
        app.update_n(10);
    }
    let st = ch(&mut app, json!({}));
    assert_eq!(st["yule"], "passed", "{st}");
    assert_eq!(st["fire"], "smoke", "{st}");
    assert_eq!(st["due"], "passed", "{st}");
    assert_eq!(st["cloth"], "passed", "{st}");
    assert_eq!(st["ended"], true, "{st}");
    assert_eq!(st["kept"].as_array().unwrap().len(), 0, "{st}");
    let notes = st["notes"].to_string();
    assert!(
        notes.contains("Ostrow had the standing ash down"),
        "{notes}"
    );
    assert!(
        notes.contains("Ostrow took Gerda Lowe's brass pot"),
        "{notes}"
    );
    app.update_n(3);
    for q in ["the_yule_log", "the_christmas_hens", "the_lords_dinner"] {
        assert!(
            quest(&mut app, q)["state"] != "active",
            "{q} started without the player"
        );
    }
}

/// The Twelve Days won, but the player isn't at the cross when the plough goes out: the reeve
/// takes the pot after all.
#[test]
fn the_twelve_days_end_and_the_pot_goes_if_nobody_draws_the_plough_for_the_poor_house() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = christmas_town(Year {
        reeve: "",
        grace: true,
    });
    stand_in_arms(&mut app, 10, json!([]));
    all_to(&mut app, player, COURT, near(COURT));
    go_to(&mut app, EVE, 15.02);
    lines_until_done(&mut app, 600);
    choose(
        &mut app,
        "No works are owed in the Twelve Days.",
        Some(true),
    );
    assert_eq!(ch(&mut app, json!({}))["due"], "twelve");
    for (day, hour, at) in [(DAY, 12.02, HALL), (PLOUGH, 8.02, CROSS)] {
        all_to(&mut app, player, at, FAR);
        go_to(&mut app, day, hour);
        app.update_n(10);
    }
    let st = ch(&mut app, json!({}));
    assert_eq!(st["due"], "passed", "{st}");
    assert_eq!(st["ended"], true, "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_christmas_hens")["state"], "failed");
}
