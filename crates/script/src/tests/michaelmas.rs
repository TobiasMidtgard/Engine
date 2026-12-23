//! Round 74: Michaelmas, the reeve's account, the choosing of the reeve and the hiring fair
//! (michaelmas.rs).

use super::arms::stand_in_arms;
use super::offices::{fact, go_to, offices_town};
use super::*;

/// The court under the oak, the green far enough off not to hear it, and somewhere further.
const COURT: [f64; 3] = [40.0, 0.0, 0.0];
const GREEN: [f64; 3] = [-40.0, 0.0, 70.0];
const FAR: [f64; 3] = [-300.0, 0.0, -300.0];

/// Michaelmas.
const DAY: i64 = 6;

/// What the player did at Round 73's harvest: the boon meal (`meal`: "" none, short, custom,
/// struck...), whether they were at the meal and at Ostrow's cart, and whether the hayward
/// sent Ash Lowe off the stubble.
struct Harvested {
    meal: &'static str,
    at_meal: bool,
    at_tithe: bool,
    sent_off: bool,
}

/// The Valley's Michaelmas on the test's own places. `auditor`: the lord's auditor is in the
/// world (else the keeper reads the roll).
fn michaelmas_town(h: Harvested, auditor: bool) -> LawTown {
    let mut t = offices_town();
    t._folder.write(
        "dialogue/shared/michaelmas.yarn",
        include_str!("../../../../assets/rpg/scripts/dialogue/shared/michaelmas.yarn"),
    );
    for (path, text) in [
        (
            "quests/the_michaelmas_account.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_michaelmas_account.quest"),
        ),
        (
            "quests/the_reeves_choosing.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_reeves_choosing.quest"),
        ),
        (
            "quests/the_hiring_fair.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_hiring_fair.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    let p = |a: [f64; 3]| format!("[{}, {}, {}]", a[0], a[1], a[2]);
    t._folder.write(
        "places/michaelmas.places",
        &format!(
            r#"{{
  "places": [
    {{ "id": "mc.court", "name": "the court under the oak", "kind": "court", "at": {}, "radius": 5 }},
    {{ "id": "mc.green", "name": "the green", "kind": "green", "at": {}, "radius": 6 }},
    {{ "id": "mc.acre", "name": "the reeve's acre", "kind": "field", "at": [200, 0, 200], "radius": 8 }}
  ],
  "harvest": {{
    "reeve": "Aldous Penn", "hayward": "Lark Marsh", "keeper": "Mother Agnet", "sexton": "Hob Marrow",
    "baker": "Rolf Brisk", "eldest": "Fenwick Marsh", "spokesman": "Garr Holm",
    "reapers": ["Corin Wainer", "Cobb Marsh", "Orm Saddler", "Tobb Lowe", "Harl Brand", "Ash Lowe"],
    "acre": "the reeve's acre", "day": 300, "ask_days": 2,
    "stations": [
      {{ "kind": "meal", "id": "meal", "at": "mc.acre", "name": "the boon meal", "h": 12 }},
      {{ "kind": "tithe", "id": "tithe", "at": "mc.acre", "name": "Ostrow's strip", "h": 15 }}
    ],
    "loaves": {{ "custom": 3, "per": 2, "baked": 2 }},
    "tithe": {{ "who": "Ostrow", "hidden": 4 }},
    "able": "Ash Lowe", "fine": 1
  }},
  "michaelmas": {{
    "auditor": "Master Odo Brent", "reeve": "Aldous Penn", "hayward": "Lark Marsh",
    "keeper": "Mother Agnet", "foreman": "Garr Holm",
    "homage": ["Orm Saddler", "Harl Brand", "Fenwick Marsh"],
    "constable": "Brannoc Tull", "day": {DAY}, "ask_days": 2,
    "stations": [
      {{ "kind": "account", "id": "account", "at": "mc.court", "name": "the Michaelmas court", "h": 9 }},
      {{ "kind": "choose", "id": "choose", "at": "mc.court", "name": "the choosing", "h": 11 }},
      {{ "kind": "fair", "id": "fair", "at": "mc.green", "name": "the hiring fair", "h": 14 }},
      {{ "kind": "ribbons", "id": "ribbons", "at": "mc.green", "name": "the ribbons", "h": 17 }}
    ],
    "candidates": ["Corin Wainer", "Garr Holm"], "richest": "Ostrow",
    "servants": [
      {{ "who": "Joss Arn", "token": "crook", "trade": "shepherd" }},
      {{ "who": "Ewan Dray", "token": "whipcord", "trade": "carter" }}
    ],
    "hirers": ["Ostrow", "Corin Wainer", "Orm Saddler"],
    "lure": {{ "by": "Ostrow", "who": "Ewan Dray", "from": "Corin Wainer", "offer": 20, "statute": 10 }},
    "seeker": "Ash Lowe", "hires_seeker": "Orm Saddler", "fasten": 1
  }}
}}"#,
            p(COURT),
            p(GREEN)
        ),
    );
    for (name, home) in FOLK {
        if !auditor && *name == "Master Odo Brent" {
            continue;
        }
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
    if !h.meal.is_empty() || h.at_meal || h.at_tithe || h.sent_off {
        let mut kept = Vec::new();
        if h.at_meal {
            kept.push("meal".to_string());
        }
        if h.at_tithe {
            kept.push("tithe".to_string());
        }
        t.app.world.insert_resource(crate::harvest::Harvest {
            meal: h.meal.into(),
            tithe: if h.at_tithe {
                "hid".into()
            } else {
                String::new()
            },
            glean: if h.sent_off {
                "turned_out".into()
            } else {
                String::new()
            },
            kept,
            ended: true,
            ..Default::default()
        });
    }
    t.app.update_n(20);
    t
}

const FOLK: &[(&str, &str)] = &[
    ("Master Odo Brent", "westend.penn"),
    ("Aldous Penn", "westend.penn"),
    ("Lark Marsh", "westend.marsh"),
    ("Mother Agnet", "westend.vell"),
    ("Garr Holm", "westend.holm"),
    ("Orm Saddler", "westend.saddler"),
    ("Harl Brand", "westend.brand"),
    ("Fenwick Marsh", "westend.marsh"),
    ("Corin Wainer", "westend.wainer"),
    ("Ostrow", "yard.farmhouse"),
    ("Brannoc Tull", "westend.tull"),
    ("Joss Arn", "westend.arn"),
    ("Ewan Dray", "westend.wainer"),
    ("Ash Lowe", "westend.lowe"),
];

fn mc(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.michaelmas", args).unwrap()
}

fn feet(app: &mut App, who: Entity, at: [f64; 3]) {
    crate::quest_world::put_feet(&mut app.world, who, DVec3::new(at[0], at[1], at[2]));
}

/// Everyone at `at` (the test has no NPC AI to walk them), and the player with them.
fn all_to(app: &mut App, player: Entity, at: [f64; 3]) {
    for (i, (who, _)) in FOLK.iter().enumerate() {
        let Some(e) = crate::story::named(&mut app.world, who) else {
            continue;
        };
        let a = (i as f64) * 0.5;
        feet(app, e, [at[0] + 2.5 * a.cos(), 0.0, at[2] + 2.5 * a.sin()]);
    }
    feet(app, player, [at[0] + 3.5, 0.0, at[2] + 1.0]);
}

fn talk_through(app: &mut App, node: &str, owner: &str) -> Vec<String> {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/michaelmas.yarn", "node": node, "owner": owner}),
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

/// The player ate the short bread at the boon and saw Ostrow's cart; the hayward sent Ash
/// Lowe off the stubble. Asked by the reeve, they keep suit of court: the auditor reads the
/// roll (eleven loaves of boon bread at the custom) and the player has the hayward's foil laid
/// to the reeve's stock: four notches that aren't on the foil. The loaves are disallowed, the
/// reeve can't pay, and the vill answers, a penny a house. The homage names Ostrow first, and
/// the player names the shrine's sheaves: Corin Wainer is taken. At the fair Ostrow bids twice
/// the statute for Corin's carter, and the player lets them sell their year; Ash Lowe, with a
/// mop head, is sent to Corin, who is short a carter now. Ribbons at five.
#[test]
fn the_tallies_find_the_boon_bread_short_and_the_gleaner_is_fastened_as_a_carter() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = michaelmas_town(
        Harvested {
            meal: "short",
            at_meal: true,
            at_tithe: true,
            sent_off: true,
        },
        true,
    );
    let m = stand_in_arms(&mut app, 10, json!([]));
    // Two days before: the reeve asks.
    go_to(&mut app, DAY - 2, 10.0);
    let reeve = crate::story::named(&mut app.world, "Aldous Penn").unwrap();
    feet(&mut app, reeve, GREEN);
    feet(&mut app, player, [GREEN[0] + 1.0, 0.0, GREEN[2]]);
    let lines = talk_through(&mut app, "McAsks", "Aldous Penn");
    assert!(
        has(&lines, "Michaelmas is the year's end, and every house owes"),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("The lord's auditor sits under the court oak at 9 in the morning.")),
        "{lines:?}"
    );
    let lines = choose(&mut app, "I'll be there.", None);
    assert!(has(&lines, "Good. Stand where the homage"), "{lines:?}");
    app.update_n(3);
    assert_eq!(fact(&app, "mc_asked"), true);
    assert_eq!(stage(&mut app, "the_michaelmas_account"), "asked");
    // The court at nine.
    all_to(&mut app, player, COURT);
    go_to(&mut app, DAY, 9.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(
            &barks,
            "Master Odo Brent",
            "Oyez! The lord's court of Michaelmas"
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Aldous Penn", "Charged: the rents of assize"),
        "{barks:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_michaelmas_account"), "account");
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "The boon bread. The roll charges 11 loaves"),
        "{lines:?}"
    );
    let options = options_shown(&mut app);
    assert!(
        options
            .iter()
            .any(|o| o.starts_with("I ate at that boon. There were 7 loaves, not 11.")),
        "{options:?}"
    );
    choose(&mut app, "Lay the foil to the stock.", None);
    let lines = all_lines(&mut app);
    assert!(
        has(&lines, "Look here. 4 notches on the reeve's stock"),
        "{lines:?}"
    );
    let barks = said_for(&mut app, 600);
    assert!(
        heard_say(&barks, "Master Odo Brent", "4 loaves disallowed."),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Aldous Penn", "I can't pay before Martinmas."),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Garr Holm",
            "The vill chose them, so the vill answers."
        ),
        "{barks:?}"
    );
    let st = mc(&mut app, json!({}));
    assert_eq!(st["account"], "found", "{st}");
    assert_eq!(st["owed"], 4, "{st}");
    assert_eq!(st["vill_paid"], true, "{st}");
    assert_eq!(m.lock().unwrap()["chits"], 9);
    app.update_n(3);
    assert_eq!(fact(&app, "mc_account"), "found");
    assert_eq!(
        quest(&mut app, "the_michaelmas_account")["state"],
        "completed"
    );
    assert_eq!(stage(&mut app, "the_reeves_choosing"), "named");
    // The choosing at eleven: not the old reeve.
    all_to(&mut app, player, COURT);
    go_to(&mut app, DAY, 11.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(
            &barks,
            "Garr Holm",
            "After that roll, the homage names Ostrow, Corin Wainer, Garr Holm."
        ),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "Three named. The lord takes the better"),
        "{lines:?}"
    );
    choose(&mut app, "Ostrow hid the shrine's sheaves", None);
    let lines = all_lines(&mut app);
    assert!(
        has(
            &lines,
            "A reeve who steals from the shrine would steal from the lord."
        ),
        "{lines:?}"
    );
    let st = mc(&mut app, json!({}));
    assert_eq!(st["reeve"], "Corin Wainer", "{st}");
    assert_eq!(st["chose"], "struck", "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_reeves_choosing")["state"], "completed");
    // The fair at two.
    all_to(&mut app, player, GREEN);
    go_to(&mut app, DAY, 14.02);
    let barks = said_for(&mut app, 600);
    assert!(
        heard_say(
            &barks,
            "Master Odo Brent",
            "Hear the statute! A carter 10 shillings"
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Ostrow", "Ewan Dray! 20 shillings the year"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Corin Wainer", "20? That's twice the statute!"),
        "{barks:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_hiring_fair"), "fair");
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "Ostrow offers my carter twice the statute"),
        "{lines:?}"
    );
    let options = options_shown(&mut app);
    assert!(
        !options
            .iter()
            .any(|o| o.starts_with("I hold the constable's staff")),
        "not the constable: {options:?}"
    );
    choose(&mut app, "It's Ewan Dray's year to sell.", None);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Ewan Dray", "20 shillings! Here's my hand on it."),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(
            &lines,
            "The hayward sent me off the stubble at the gleaning"
        ),
        "{lines:?}"
    );
    choose(&mut app, "Corin Wainer just lost their carter.", None);
    let lines = all_lines(&mut app);
    assert!(has(&lines, "A carter? I can learn a team."), "{lines:?}");
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Corin Wainer", "Can you hold a team?"),
        "{barks:?}"
    );
    let st = mc(&mut app, json!({}));
    assert_eq!(st["lure"], "sold", "{st}");
    assert_eq!(st["ash"], "corin", "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_hiring_fair")["state"], "completed");
    // The ribbons at five.
    all_to(&mut app, player, GREEN);
    go_to(&mut app, DAY, 17.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Ash Lowe", "Ribbons in my hat!"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Garr Holm", "That's Michaelmas."),
        "{barks:?}"
    );
    let st = mc(&mut app, json!({}));
    assert_eq!(st["ended"], true, "{st}");
    assert_eq!(st["kept"].as_array().unwrap().len(), 4, "{st}");
    assert_eq!(
        st["hired"],
        json!(["Ewan Dray", "Ash Lowe", "Joss Arn"]),
        "{st}"
    );
    assert_eq!(fact(&app, "mc_ended"), true);
}

/// Nobody asked the player and they were far off all Michaelmas: the bread at the boon was
/// short (nobody sent for more), so the reeve's false roll passes unheard and the old reeve is
/// taken again; Ostrow buys Corin's carter, and nobody fastens Ash Lowe. No quest started.
#[test]
fn a_michaelmas_missed_lets_a_false_roll_pass_and_leaves_the_gleaner_standing() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = michaelmas_town(
        Harvested {
            meal: "short",
            at_meal: false,
            at_tithe: false,
            sent_off: false,
        },
        true,
    );
    feet(&mut app, player, FAR);
    go_to(&mut app, DAY + 1, 9.0);
    app.update_n(10);
    let st = mc(&mut app, json!({}));
    assert_eq!(st["reached"].as_array().unwrap().len(), 4, "{st}");
    assert_eq!(st["kept"], json!([]), "{st}");
    assert_eq!(st["account"], "passed", "{st}");
    assert_eq!(st["reeve"], "Aldous Penn", "{st}");
    assert_eq!(st["chose"], "again", "{st}");
    assert_eq!(st["lure"], "passed", "{st}");
    assert_eq!(st["ash"], "passed", "{st}");
    assert_eq!(st["ended"], true, "{st}");
    assert_eq!(st["charged"], 11, "{st}");
    assert_eq!(st["foil"], 7, "{st}");
    assert_eq!(stage(&mut app, "the_michaelmas_account"), "inactive");
    assert_eq!(stage(&mut app, "the_reeves_choosing"), "inactive");
    assert_eq!(stage(&mut app, "the_hiring_fair"), "inactive");
    let notes = st["notes"].to_string();
    assert!(
        notes.contains("the Michaelmas court sat, and Aldous Penn's roll stood"),
        "{notes}"
    );
    assert!(
        notes.contains("Ash Lowe stood all day with a mop head, and nobody fastened them"),
        "{notes}"
    );
}

/// The keeper's custumal sent for the bread at the boon, so the roll is true: the player has
/// the tallies laid anyway and they fit (the reeve doesn't thank them). The homage names the
/// old reeve first and the auditor takes them again, with no talk. At the fair the player,
/// who holds the constable's staff, holds Ostrow to the statute; Ash Lowe (never sent off)
/// asks, and the player fastens them with a penny. A save and a load in the middle keep it.
#[test]
fn a_true_roll_keeps_the_reeve_and_the_constable_holds_the_fair_to_the_statute() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = michaelmas_town(
        Harvested {
            meal: "custom",
            at_meal: true,
            at_tithe: false,
            sent_off: false,
        },
        true,
    );
    let m = stand_in_arms(&mut app, 10, json!([]));
    app.world.insert_resource(crate::constable::Constable {
        office: "serving".into(),
        ..Default::default()
    });
    go_to(&mut app, DAY - 1, 10.0);
    mc(&mut app, json!({"act": "ask"}));
    all_to(&mut app, player, COURT);
    go_to(&mut app, DAY, 9.02);
    said_for(&mut app, 400);
    let lines = lines_until_done(&mut app, 400);
    assert!(has(&lines, "The boon bread."), "{lines:?}");
    let options = options_shown(&mut app);
    assert!(
        !options.iter().any(|o| o.starts_with("I ate at that boon")),
        "the bread was right: {options:?}"
    );
    choose(&mut app, "Lay the foil to the stock.", None);
    let lines = all_lines(&mut app);
    assert!(
        has(
            &lines,
            "Notch for notch. The roll is true, and Aldous Penn steps down quit."
        ),
        "{lines:?}"
    );
    let st = mc(&mut app, json!({}));
    assert_eq!(st["account"], "true", "{st}");
    assert_eq!(st["vill_paid"], false, "{st}");
    app.update_n(3);
    assert_eq!(
        quest(&mut app, "the_michaelmas_account")["state"],
        "completed"
    );
    // The choosing: the old reeve again, no talk.
    all_to(&mut app, player, COURT);
    go_to(&mut app, DAY, 11.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(
            &barks,
            "Garr Holm",
            "The homage names Aldous Penn, Corin Wainer, Garr Holm."
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Master Odo Brent", "Aldous Penn again."),
        "{barks:?}"
    );
    let st = mc(&mut app, json!({}));
    assert_eq!(st["reeve"], "Aldous Penn", "{st}");
    assert_eq!(st["chose"], "again", "{st}");
    // A save and a load.
    let saved = crate::quest_play::save_state(&app.world);
    crate::quest_play::load_state(&mut app.world, &saved).unwrap();
    app.update_n(2);
    assert_eq!(mc(&mut app, json!({}))["reeve"], "Aldous Penn");
    // The fair: the constable's staff.
    all_to(&mut app, player, GREEN);
    go_to(&mut app, DAY, 14.02);
    said_for(&mut app, 600);
    lines_until_done(&mut app, 400);
    choose(
        &mut app,
        "I hold the constable's staff. 10 shillings, Ostrow",
        None,
    );
    let lines = all_lines(&mut app);
    assert!(has(&lines, "That's the law said out loud."), "{lines:?}");
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Ostrow", "10, then. 10, and the stocks"),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "Nobody wants a hand with no trade to show."),
        "{lines:?}"
    );
    let options = options_shown(&mut app);
    assert!(
        !options
            .iter()
            .any(|o| o.starts_with("Corin Wainer just lost")),
        "the carter was kept: {options:?}"
    );
    choose(&mut app, "I'll fasten you.", None);
    let lines = all_lines(&mut app);
    assert!(has(&lines, "A penny! Then I'm yours"), "{lines:?}");
    assert_eq!(m.lock().unwrap()["chits"], 9);
    let paid = m.lock().unwrap()["paid"].clone();
    assert_eq!(paid[0]["to"], "Ash Lowe", "{paid}");
    let st = mc(&mut app, json!({}));
    assert_eq!(st["lure"], "statute", "{st}");
    assert_eq!(st["ash"], "you", "{st}");
}

/// With no auditor in the world the keeper reads the roll. Acts before their station are
/// refused; the bread can't be spoken to by one who wasn't at the boon; Corin is short a
/// carter only if they sold; each choice is made once; with the constable on the green the player can call them to the bargain, and a
/// householder, persuaded, takes the gleaner on.
#[test]
fn the_keeper_reads_the_roll_without_an_auditor_and_each_answer_is_given_once() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = michaelmas_town(
        Harvested {
            meal: "short",
            at_meal: false,
            at_tithe: false,
            sent_off: false,
        },
        false,
    );
    let _m = stand_in_arms(&mut app, 10, json!([]));
    let r = mc(&mut app, json!({"act": "account", "how": "tally"}));
    assert_eq!(r["ok"], false, "no court yet: {r}");
    mc(&mut app, json!({"act": "quiet", "quiet": true}));
    go_to(&mut app, DAY, 9.02);
    all_to(&mut app, player, COURT);
    mc(&mut app, json!({"act": "reach"}));
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(
            &barks,
            "Mother Agnet",
            "Oyez! The lord's court of Michaelmas"
        ),
        "{barks:?}"
    );
    let st = mc(&mut app, json!({}));
    assert_eq!(st["pending"], "account", "{st}");
    let r = mc(&mut app, json!({"act": "account", "how": "speak"}));
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(r["why"], "You didn't eat at the boon.");
    let r = mc(&mut app, json!({"act": "account", "how": "quiet"}));
    assert_eq!(r["account"], "quiet", "{r}");
    let r = mc(&mut app, json!({"act": "account", "how": "tally"}));
    assert_eq!(r["ok"], false, "once: {r}");
    // A false roll kept quiet: the old reeve is named and taken again.
    mc(&mut app, json!({"act": "reach"}));
    let st = mc(&mut app, json!({}));
    assert_eq!(st["reeve"], "Aldous Penn", "{st}");
    let r = mc(&mut app, json!({"act": "choose", "how": "holder"}));
    assert_eq!(r["ok"], false, "chosen: {r}");
    // The fair.
    let r = mc(&mut app, json!({"act": "ash", "how": "you"}));
    assert_eq!(r["ok"], false, "nobody's asking yet: {r}");
    all_to(&mut app, player, GREEN);
    mc(&mut app, json!({"act": "reach"}));
    let r = mc(&mut app, json!({"act": "lure", "how": "statute"}));
    assert_eq!(r["why"], "You're not the constable.", "{r}");
    let r = mc(&mut app, json!({"act": "lure", "how": "constable"}));
    assert_eq!(r["lure"], "constable", "{r}");
    let r = mc(&mut app, json!({"act": "lure", "how": "sold"}));
    assert_eq!(r["ok"], false, "once: {r}");
    let r = mc(&mut app, json!({"act": "ash", "how": "corin"}));
    assert_eq!(r["why"], "Nobody's short a carter.", "{r}");
    let r = mc(&mut app, json!({"act": "ash", "how": "show", "pass": true}));
    assert_eq!(r["ash"], "orm", "{r}");
    let r = mc(&mut app, json!({"act": "ash", "how": "leave"}));
    assert_eq!(r["ok"], false, "once: {r}");
}

/// The choosing after a false roll found out: the spokesman of the reapers, spoken for and
/// persuaded, is taken as reeve, and the vill answers for them; the shrine's sheaves can't be
/// named by one who never saw them.
#[test]
fn a_found_roll_lets_the_player_speak_for_the_reapers_spokesman() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = michaelmas_town(
        Harvested {
            meal: "short",
            at_meal: true,
            at_tithe: false,
            sent_off: false,
        },
        true,
    );
    let _m = stand_in_arms(&mut app, 10, json!([]));
    mc(&mut app, json!({"act": "quiet", "quiet": true}));
    go_to(&mut app, DAY, 9.02);
    all_to(&mut app, player, COURT);
    mc(&mut app, json!({"act": "reach"}));
    let r = mc(&mut app, json!({"act": "account", "how": "speak"}));
    assert_eq!(r["account"], "found", "{r}");
    mc(&mut app, json!({"act": "reach"}));
    let st = mc(&mut app, json!({}));
    assert_eq!(
        st["named"],
        json!(["Ostrow", "Corin Wainer", "Garr Holm"]),
        "{st}"
    );
    assert_eq!(st["pending"], "choose", "{st}");
    let r = mc(&mut app, json!({"act": "choose", "how": "struck"}));
    assert_eq!(r["why"], "You saw nothing at the harvest.", "{r}");
    let r = mc(
        &mut app,
        json!({"act": "choose", "how": "poor", "pass": true}),
    );
    assert_eq!(r["chose"], "poor", "{r}");
    let st = mc(&mut app, json!({}));
    assert_eq!(st["reeve"], "Garr Holm", "{st}");
    let notes = st["notes"].to_string();
    assert!(
        notes.contains("Garr Holm taken as reeve on your word, and the vill answers for them"),
        "{notes}"
    );
}
