//! Round 70: the constable's staff, the player holds the village's unpaid office (constable.rs).

use super::arms::stand_in_arms;
use super::offices::{fact, go_to, offices_town};
use super::*;

/// The view's court (the cross), the greengrocer's board, the bean rows, the Lowe house.
const COURT: [f64; 3] = [-33.0, 0.0, 21.0];
const BOARD: [f64; 3] = [-60.0, 0.0, 60.0];
const BEANS: [f64; 3] = [-72.0, 0.0, 52.0];
const LOWE: [f64; 3] = [-84.0, 0.0, 70.0];

/// The Valley's constable block (the hue's places the test's own), a sworn householder who
/// has served a year as ale-taster, and the West End.
fn con_town() -> LawTown {
    let mut t = offices_town();
    t._folder.write(
        "dialogue/shared/constable.yarn",
        include_str!("../../../../assets/rpg/scripts/dialogue/shared/constable.yarn"),
    );
    for (path, text) in [
        (
            "quests/the_constables_staff.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_constables_staff.quest"),
        ),
        (
            "quests/a_penny_for_the_stocks.quest",
            include_str!("../../../../assets/rpg/scripts/quests/a_penny_for_the_stocks.quest"),
        ),
        (
            "quests/hue_and_cry.quest",
            include_str!("../../../../assets/rpg/scripts/quests/hue_and_cry.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    t._folder.write(
        "places/constable.places",
        &format!(
            r#"{{
  "places": [
    {{ "id": "con.board", "name": "the greengrocer's board", "kind": "stall", "at": [{}, {}, {}], "radius": 3 }},
    {{ "id": "con.beans", "name": "the bean rows", "kind": "rows", "at": [{}, {}, {}], "radius": 2 }},
    {{ "id": "con.lowe", "name": "the Lowe house", "kind": "house", "at": [{}, {}, {}], "radius": 4 }}
  ],
  "constable": {{
    "reeve": "Aldous Penn", "instead": "Brannoc Tull", "after_terms": 1, "excuse": 10,
    "refuse": 20, "at": "village.cross", "watch_nights": 3, "defaulter": "Tobb Lowe",
    "watch": ["Cobb Marsh", "Brannoc Tull", "Tobb Lowe", "Wat Saddler", "Corin Wainer", "Ash Lowe"],
    "houses": ["Garr Holm", "Brannoc Tull", "Corin Wainer", "Fenwick Marsh", "Orm Saddler",
               "Gerda Lowe", "Harl Brand", "Una Vell"],
    "refuser": "Gerda Lowe", "penny": 1, "wright": "Corin Wainer", "cost": 6,
    "fine": 1, "neglect": 1, "conceal": 2, "kept_x": 2,
    "hue": {{
      "by": "Hild Saddler", "on": "Bee Lowe", "what": "the purse", "at": "con.board",
      "lost": "con.beans", "kept": "con.lowe", "truth": "wrongly",
      "saw": "Cobb Marsh", "follow": ["Orm Saddler", "Brannoc Tull", "Corin Wainer", "Gerda Lowe"],
      "idle": "Garr Holm", "after_days": 1, "hour": 10, "crime": "theft"
    }}
  }}
}}"#,
            BOARD[0], BOARD[1], BOARD[2], BEANS[0], BEANS[1], BEANS[2], LOWE[0], LOWE[1], LOWE[2]
        ),
    );
    let at = |a: [f64; 3], dx: f64, dz: f64| [a[0] + dx, a[1], a[2] + dz];
    for (name, at, home) in [
        ("Aldous Penn", at(COURT, -2.0, 1.0), "westend.penn"),
        ("Brannoc Tull", at(BOARD, 20.0, 0.0), "westend.tull"),
        ("Tobb Lowe", at(LOWE, 2.0, 0.0), "westend.lowe"),
        ("Wat Saddler", at(BEANS, -4.0, 0.0), "westend.saddler"),
        ("Corin Wainer", at(BOARD, 24.0, 4.0), "westend.wainer"),
        ("Ash Lowe", at(LOWE, -2.0, 0.0), "westend.lowe"),
        ("Fenwick Marsh", at(BOARD, 30.0, 8.0), "westend.marsh"),
        ("Harl Brand", at(BOARD, 34.0, 8.0), "westend.brand"),
        ("Una Vell", at(BOARD, 38.0, 8.0), "westend.vell"),
        ("Hild Saddler", at(BOARD, 0.0, 1.0), "westend.saddler"),
        ("Bee Lowe", at(BOARD, 1.5, 0.5), "westend.lowe"),
    ] {
        match crate::story::named(&mut t.app.world, name) {
            Some(e) => feet(&mut t.app, e, at),
            None => {
                t.app.world.spawn((
                    Name::new(name),
                    Transform::from_xyz(at[0], at[1], at[2]),
                    crate::quest_world::Talk::default(),
                    Resident { home: home.into() },
                ));
            }
        }
    }
    put(&mut t.app, "Cobb Marsh", at(BEANS, 3.0, 0.0));
    t.app.update_n(20);
    // A year as ale-taster behind them, the office laid down.
    {
        let mut o = t
            .app
            .world
            .get_resource_or_insert_with(crate::offices::Offices::default);
        o.sworn = true;
        o.terms = 1;
    }
    t
}

fn con(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.constable", args).unwrap()
}

fn feet(app: &mut App, who: Entity, at: [f64; 3]) {
    crate::quest_world::put_feet(&mut app.world, who, DVec3::new(at[0], at[1], at[2]));
}

fn talk(app: &mut App, node: &str, owner: &str) {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/constable.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

fn talk_through(app: &mut App, node: &str, owner: &str) -> Vec<String> {
    talk(app, node, owner);
    lines_until_done(app, 400)
}

fn choose_option(app: &mut App, text: &str) {
    let options = options_shown(app);
    let i = options
        .iter()
        .position(|o| o == text)
        .unwrap_or_else(|| panic!("no '{text}' in {options:?}"));
    call_api(&mut app.world, "story.choose", json!({"index": i + 1})).unwrap();
}

fn has(lines: &[String], start: &str) -> bool {
    lines.iter().any(|l| l.starts_with(start))
}

/// The pennies the RPG hands the player, kept with stand_in_arms' chits.
fn pennies_given(app: &mut App, m: &Arc<std::sync::Mutex<Value>>) {
    let m = m.clone();
    app.register_api("rpg.give", "test", "{}", move |_, a| {
        let mut s = m.lock().unwrap();
        if a["item"] == "chit" {
            s["chits"] = json!(s["chits"].as_u64().unwrap() + a["count"].as_u64().unwrap());
        }
        Ok(json!({"ok": true}))
    });
}

fn chits(m: &Arc<std::sync::Mutex<Value>>) -> u64 {
    m.lock().unwrap()["chits"].as_u64().unwrap()
}

/// Named at the view after a year as ale-taster, the player takes the staff. They tell the
/// first night's watch, who stand at the cross after the bell and greet them; the second
/// night they tell only Tobb Lowe, who says yes and never comes. A penny from each house but
/// Gerda Lowe's, and Corin Wainer has new stocks up the next morning. Hild Saddler raises the
/// hue on Bee Lowe; Cobb Marsh saw Hild stop in the bean rows, and the purse is there: the
/// hue was raised unjustly. At the next view they present Tobb and Gerda and keep the rest
/// quiet; the jurors present the nights they left unset, and the year is done.
#[test]
fn named_constable_after_a_year_at_the_ale_the_watch_the_stocks_the_hue_and_the_next_view() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = con_town();
    let m = stand_in_arms(&mut app, 30, json!([]));
    pennies_given(&mut app, &m);
    // The view (day 5) after the noon court; the player at the cross.
    go_to(&mut app, 5, 12.9);
    feet(&mut app, player, COURT);
    night_at(&mut app, 13.05);
    let mut barks = said_for(&mut app, 300);
    night_at(&mut app, 13.6);
    barks.extend(said_for(&mut app, 2400));
    for (who, start) in [
        ("Aldous Penn", "The view of frankpledge!"),
        (
            "Aldous Penn",
            "And the constable for the year. The homage names",
        ),
        ("Aldous Penn", "That's the view."),
    ] {
        assert!(heard_say(&barks, who, start), "{who}: {start}\n{barks:?}");
    }
    assert!(
        !heard_say(&barks, "Aldous Penn", "The homage names the ale-tasters"),
        "not the taster again: {barks:?}"
    );
    let st = con(&mut app, json!({}));
    assert_eq!(st["office"], "chosen", "{st}");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_constables_staff"), "chosen");
    talk(&mut app, "ConAnswer", "Aldous Penn");
    choose_option(&mut app, "Give me the staff.");
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "Here. Ash, with the township's mark"),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "con_office"), "serving");
    assert_eq!(fact(&app, "offices_style"), "constable of the Valley");
    assert_eq!(fact(&app, "con_stocks"), "broken");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_constables_staff"), "serving");
    assert_eq!(stage(&mut app, "a_penny_for_the_stocks"), "gather");
    // The first night: Cobb Marsh and Brannoc Tull by the rota.
    let lines = talk_through(&mut app, "ConWatchWho", "Aldous Penn");
    assert!(
        has(
            &lines,
            "Cobb Marsh and Brannoc Tull, by the rota. You haven't told Cobb Marsh and Brannoc Tull."
        ),
        "{lines:?}"
    );
    let lines = talk_through(&mut app, "ConSetWatch", "Cobb Marsh");
    assert!(has(&lines, "Tonight? Right."), "{lines:?}");
    let lines = talk_through(&mut app, "ConSetWatch", "Brannoc Tull");
    assert!(has(&lines, "Tonight? Right."), "{lines:?}");
    assert_eq!(fact(&app, "con_watch_set"), 1);
    go_to(&mut app, 5, 21.1);
    let st = con(&mut app, json!({}));
    assert_eq!(
        st["nights"][0]["kept"],
        json!(["Cobb Marsh", "Brannoc Tull"]),
        "{st}"
    );
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Cobb Marsh", "Evening, constable. Lantern's lit"),
        "{barks:?}"
    );
    // The second night: only Tobb told.
    go_to(&mut app, 6, 8.0);
    let st = con(&mut app, json!({}));
    assert_eq!(st["nights"][0]["home"], true, "dismissed at dawn: {st}");
    let lines = talk_through(&mut app, "ConSetWatchDefaulter", "Tobb Lowe");
    assert!(
        has(&lines, "Tonight? Aye. Aye, I'll be there."),
        "{lines:?}"
    );
    // The stocks: a penny a house.
    for who in [
        "Garr Holm",
        "Brannoc Tull",
        "Corin Wainer",
        "Fenwick Marsh",
        "Orm Saddler",
        "Harl Brand",
    ] {
        let lines = talk_through(&mut app, "ConPenny", who);
        assert!(
            has(&lines, "For the stocks? About time."),
            "{who}: {lines:?}"
        );
    }
    let lines = talk_through(&mut app, "ConPennyRefused", "Gerda Lowe");
    assert!(has(&lines, "No. Present me if you like."), "{lines:?}");
    assert_eq!(fact(&app, "con_pennies"), 6);
    assert_eq!(chits(&m), 36);
    talk(&mut app, "ConWright", "Corin Wainer");
    choose_option(&mut app, "Here's 6 chits.");
    let lines = lines_until_done(&mut app, 300);
    assert!(has(&lines, "Up by eight tomorrow."), "{lines:?}");
    assert_eq!(chits(&m), 30);
    assert_eq!(fact(&app, "con_stocks"), "paid");
    // The hue at ten, the player within earshot of the board.
    feet(&mut app, player, [BOARD[0] + 6.0, 0.0, BOARD[2]]);
    go_to(&mut app, 6, 10.05);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(
            &barks,
            "Hild Saddler",
            "Thief! Thief! the purse gone off my board, and Bee Lowe"
        ),
        "{barks:?}"
    );
    assert_eq!(fact(&app, "con_hue"), "raised");
    assert_eq!(fact(&app, "con_hue_came"), true);
    app.update_n(3);
    assert_eq!(stage(&mut app, "hue_and_cry"), "raised");
    let lines = talk_through(&mut app, "ConAskOn", "Bee Lowe");
    assert!(has(&lines, "I never touched it."), "{lines:?}");
    let lines = talk_through(&mut app, "ConAskSaw", "Cobb Marsh");
    assert!(
        has(&lines, "Only Hild Saddler coming up through the gardens"),
        "{lines:?}"
    );
    feet(&mut app, player, [BEANS[0] + 1.0, 0.0, BEANS[2]]);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Cobb Marsh", "Here, constable! In the bean rows"),
        "{barks:?}"
    );
    assert_eq!(fact(&app, "con_hue"), "found");
    talk(&mut app, "ConWord", "Aldous Penn");
    choose_option(&mut app, "Unjustly. Bee Lowe never touched it.");
    let lines = lines_until_done(&mut app, 300);
    assert!(
        has(&lines, "Then Hild Saddler is in mercy for raising it."),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "con_hue_right"), true);
    app.update_n(3);
    assert_eq!(stage(&mut app, "hue_and_cry"), "completed");
    // The bell: Tobb never comes, Wat was never told.
    go_to(&mut app, 6, 21.1);
    let st = con(&mut app, json!({}));
    assert_eq!(st["nights"][1]["defaulted"], json!(["Tobb Lowe"]), "{st}");
    let faults: Vec<(String, String)> = st["faults"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["kind"].as_str().unwrap().to_string(),
                f["who"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    for (kind, who) in [
        ("stocks", "Gerda Lowe"),
        ("hue", "Garr Holm"),
        ("hue_false", "Hild Saddler"),
        ("watch", "Tobb Lowe"),
        ("neglect", "player"),
    ] {
        assert!(
            faults.iter().any(|(k, w)| k == kind && w == who),
            "{kind} {who}: {faults:?}"
        );
    }
    // The stocks up next morning.
    go_to(&mut app, 7, 8.1);
    assert_eq!(fact(&app, "con_stocks"), "mended");
    app.update_n(3);
    assert_eq!(stage(&mut app, "a_penny_for_the_stocks"), "completed");
    // The next view (day 33): the presentments.
    go_to(&mut app, 33, 12.9);
    feet(&mut app, player, COURT);
    night_at(&mut app, 13.05);
    let mut barks = said_for(&mut app, 300);
    night_at(&mut app, 13.6);
    barks.extend(said_for(&mut app, 1200));
    assert!(
        heard_say(&barks, "Aldous Penn", "The constable. "),
        "{barks:?}"
    );
    choose_option(
        &mut app,
        "Tobb Lowe was told for the watch on the second night of the term and never came.",
    );
    choose_option(
        &mut app,
        "Gerda Lowe would not pay the penny for the stocks.",
    );
    choose_option(&mut app, "Nothing more.");
    let lines = lines_until_done(&mut app, 300);
    assert!(
        has(&lines, "Then the jurors will have their say."),
        "{lines:?}"
    );
    let barks = said_for(&mut app, 2400);
    assert!(
        heard_say(
            &barks,
            "Ostrow",
            "The jurors present that the constable left the watch unset on the second night"
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "That's the constable's year. The staff goes to Brannoc Tull."
        ),
        "{barks:?}"
    );
    let st = con(&mut app, json!({}));
    assert_eq!(st["office"], "done", "{st}");
    assert_eq!(fact(&app, "con_presented"), 2);
    let quiet =
        fact(&app, "con_kept").as_u64().unwrap() + fact(&app, "con_known").as_u64().unwrap();
    assert_eq!(quiet, 2, "Garr's idling and Hild's false hue: {st}");
    assert_ne!(fact(&app, "offices_style"), "constable of the Valley");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_constables_staff"), "completed");
}

/// Excused for ten chits, or refusing and in mercy twenty; silence is serving. Pennies
/// gathered and the stocks never paid for: the jurors present the constable for keeping the
/// stocks money (twice the pennies), and word goes round. A save between keeps it.
#[test]
fn excused_refused_or_silent_and_the_stocks_money_kept() {
    let LawTown {
        mut app, _folder, ..
    } = con_town();
    let m = stand_in_arms(&mut app, 30, json!([]));
    pennies_given(&mut app, &m);
    go_to(&mut app, 2, 9.0);
    let r = con(&mut app, json!({"act": "choose", "here": false}));
    assert_eq!(r["ok"], true, "{r}");
    let r = con(&mut app, json!({"act": "answer", "how": "excuse"}));
    assert_eq!(r["office"], "excused", "{r}");
    assert_eq!(chits(&m), 20);
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_constables_staff"), "completed");
    // Refused.
    crate::constable::restore(&mut app.world, crate::constable::Constable::default());
    con(&mut app, json!({"act": "choose"}));
    let r = con(&mut app, json!({"act": "answer", "how": "refuse"}));
    assert_eq!(r["office"], "refused", "{r}");
    assert_eq!(
        app.world.resource::<crate::offices::Offices>().owed,
        20,
        "in mercy twenty"
    );
    // Silent: a day goes by.
    crate::constable::restore(&mut app.world, crate::constable::Constable::default());
    con(&mut app, json!({"act": "choose", "here": false}));
    go_to(&mut app, 3, 9.5);
    let st = con(&mut app, json!({}));
    assert_eq!(st["office"], "serving", "silence serves: {st}");
    assert_eq!(st["stocks"], "broken", "{st}");
    // Three pennies, and the wright never paid.
    for who in ["Garr Holm", "Harl Brand", "Una Vell"] {
        let r = con(&mut app, json!({"act": "penny", "who": who}));
        assert_eq!(r["how"], "paid", "{r}");
    }
    let r = con(&mut app, json!({"act": "penny", "who": "Garr Holm"}));
    assert_eq!(r["ok"], false, "asked once: {r}");
    let r = con(&mut app, json!({"act": "penny", "who": "Ostrow"}));
    assert_eq!(r["ok"], false, "not a householder here: {r}");
    assert_eq!(chits(&m), 23);
    // A save keeps it.
    let saved = crate::quest_play::save_state(&app.world);
    app.world
        .insert_resource(crate::constable::Constable::default());
    crate::quest_play::load_state(&mut app.world, &saved).unwrap();
    let st = con(&mut app, json!({}));
    assert_eq!(st["pennies"], 3, "{st}");
    assert_eq!(
        st["asked"],
        json!(["Garr Holm", "Harl Brand", "Una Vell"]),
        "{st}"
    );
    // The view hears the constable.
    let r = con(&mut app, json!({"act": "presents"}));
    assert_eq!(r["ok"], true, "{r}");
    con(&mut app, json!({"act": "presents_done"}));
    let st = con(&mut app, json!({}));
    let kept = st["faults"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["kind"] == "kept")
        .cloned()
        .unwrap_or_else(|| panic!("{st}"));
    assert_eq!(kept["fine"], 6, "twice the pennies: {st}");
    assert_eq!(kept["state"], "presented", "{st}");
    assert_eq!(st["stocks"], "kept", "{st}");
    assert_eq!(st["office"], "done", "{st}");
    // The first night went by with nobody told: the constable's own neglect, 1 more.
    let neglect = st["faults"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["kind"] == "neglect" && f["state"] == "presented");
    assert!(neglect, "{st}");
    assert_eq!(chits(&m), 23 - 6 - 1, "amerced: {st}");
    assert!(
        app.world
            .resource::<crate::rumour::Rumours>()
            .rumours
            .iter()
            .any(|r| r.kind == "constable_kept"),
        "word goes round"
    );
    let barks = said_for(&mut app, 600);
    assert!(
        heard_say(
            &barks,
            "Ostrow",
            "The jurors present that the constable gathered 3 pennies for the stocks"
        ),
        "{barks:?}"
    );
    app.update_n(3);
    assert!(
        ["kept", "failed"].contains(&stage(&mut app, "a_penny_for_the_stocks").as_str()),
        "{}",
        stage(&mut app, "a_penny_for_the_stocks")
    );
}

/// Raised rightly and the word given justly, with new stocks at the cross: NPC AI is told to
/// put the thief in them. The word given the wrong way comes out when the purse turns up,
/// and the one wronged says so; a hue nobody answers goes cold.
#[test]
fn the_word_on_the_hue_puts_the_thief_in_the_stocks_or_comes_out_wrong() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = con_town();
    let m = stand_in_arms(&mut app, 30, json!([]));
    pennies_given(&mut app, &m);
    app.world
        .resource_mut::<crate::quest_world::StoryWorld>()
        .constable
        .hue
        .truth = "rightly".into();
    go_to(&mut app, 2, 9.0);
    con(&mut app, json!({"act": "choose"}));
    let r = con(&mut app, json!({"act": "answer", "how": "serve"}));
    assert_eq!(r["office"], "serving", "{r}");
    let r = con(&mut app, json!({"act": "wright"}));
    assert_eq!(r["cost"], 6, "{r}");
    go_to(&mut app, 3, 8.5);
    assert_eq!(fact(&app, "con_stocks"), "mended");
    // The hue raised on day 3 at ten (a day into the term): the player far off.
    feet(&mut app, player, [200.0, 0.0, 200.0]);
    go_to(&mut app, 3, 10.1);
    let st = con(&mut app, json!({}));
    assert!(st["hue"]["raised_h"].as_f64().unwrap() > 0.0, "{st}");
    assert_eq!(st["hue"]["heard"], false, "{st}");
    // Coming by, the raiser cries it again.
    feet(&mut app, player, [BOARD[0] + 20.0, 0.0, BOARD[2]]);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Hild Saddler", "Constable! Where were you?"),
        "{barks:?}"
    );
    // The purse at the Lowe house.
    feet(&mut app, player, [LOWE[0] + 1.0, 0.0, LOWE[2]]);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(
            &barks,
            "Bee Lowe",
            "That's not mine. Somebody put that there."
        ),
        "{barks:?}"
    );
    let r = con(&mut app, json!({"act": "word", "how": "justly"}));
    assert_eq!(r["right"], true, "{r}");
    assert_eq!(r["hue"]["punished"], true, "into the new stocks: {r}");
    // The wrong word: a fresh term, the truth as the Valley has it.
    app.world
        .resource_mut::<crate::quest_world::StoryWorld>()
        .constable
        .hue
        .truth = "wrongly".into();
    crate::constable::restore(&mut app.world, crate::constable::Constable::default());
    con(&mut app, json!({"act": "choose"}));
    con(&mut app, json!({"act": "answer", "how": "serve"}));
    feet(&mut app, player, [BOARD[0] + 4.0, 0.0, BOARD[2]]);
    con(&mut app, json!({"act": "raise"}));
    let r = con(&mut app, json!({"act": "word", "how": "justly"}));
    assert_eq!(r["right"], false, "{r}");
    assert_eq!(r["hue"]["punished"], false, "no stocks yet this term: {r}");
    feet(&mut app, player, [BEANS[0] + 0.5, 0.0, BEANS[2]]);
    let barks = said_for(&mut app, 600);
    assert!(
        heard_say(&barks, "Bee Lowe", "You hear that, constable? Found."),
        "{barks:?}"
    );
    assert!(
        app.world
            .resource::<crate::rumour::Rumours>()
            .rumours
            .iter()
            .any(|r| r.kind == "constable_wrong"),
        "word goes round"
    );
    app.update_n(3);
    assert!(
        ["wrong", "failed"].contains(&stage(&mut app, "hue_and_cry").as_str()),
        "{}",
        stage(&mut app, "hue_and_cry")
    );
    // Cold: raised and never answered.
    crate::constable::restore(&mut app.world, crate::constable::Constable::default());
    con(&mut app, json!({"act": "choose"}));
    con(&mut app, json!({"act": "answer", "how": "serve"}));
    feet(&mut app, player, [200.0, 0.0, 200.0]);
    con(&mut app, json!({"act": "raise"}));
    let now = crate::quest_world::game_hours(&app.world);
    crate::quest_world::wait_hours(&mut app.world, crate::constable::COLD_H + 0.2);
    app.update_n(3);
    let st = con(&mut app, json!({}));
    assert_eq!(st["hue"]["word"], "cold", "{st} at {now}");
}

/// The editor's way through a term: the offices kept still from the afternoon of the choosing
/// to the next view, the clock jumped there; the reeve still calls the view and the
/// constable's presentments.
#[test]
fn the_next_view_after_a_still_spell() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = con_town();
    let m = stand_in_arms(&mut app, 30, json!([]));
    pennies_given(&mut app, &m);
    go_to(&mut app, 5, 12.9);
    feet(&mut app, player, COURT);
    night_at(&mut app, 13.05);
    let _ = said_for(&mut app, 300);
    night_at(&mut app, 13.6);
    let _ = said_for(&mut app, 2400);
    talk(&mut app, "ConAnswer", "Aldous Penn");
    choose_option(&mut app, "Give me the staff.");
    call_api(
        &mut app.world,
        "story.offices",
        json!({"act": "quiet", "quiet": true}),
    )
    .unwrap();
    let _ = lines_until_done(&mut app, 400);
    assert_eq!(fact(&app, "con_office"), "serving");
    go_to(&mut app, 5, 15.5);
    go_to(&mut app, 33, 12.9);
    call_api(
        &mut app.world,
        "story.offices",
        json!({"act": "quiet", "quiet": false}),
    )
    .unwrap();
    go_to(&mut app, 33, 13.05);
    feet(&mut app, player, COURT);
    let mut barks = said_for(&mut app, 300);
    night_at(&mut app, 13.6);
    barks.extend(said_for(&mut app, 1200));
    let offices = call_api(&mut app.world, "story.offices", json!({})).unwrap();
    assert!(
        heard_say(&barks, "Aldous Penn", "The view of frankpledge!"),
        "{barks:?}\n{}",
        offices["leets"]
    );
    assert!(
        heard_say(&barks, "Aldous Penn", "The constable. "),
        "{barks:?}"
    );
}
