//! Round 78: Lady Day and Easter, the spring sowing, the boon harrow, the rooks and the Easter
//! eggs (lady_day.rs).

use super::arms::stand_in_arms;
use super::offices::{fact, go_to, offices_town};
use super::*;

/// The spring field, the court under the oak, and somewhere none can hear.
const FIELD: [f64; 3] = [60.0, 0.0, -40.0];
const COURT: [f64; 3] = [-40.0, 0.0, 70.0];
const FAR: [f64; 3] = [-300.0, 0.0, -300.0];

/// Lady Day, and Easter.
const DAY: i64 = 8;
const EASTER: i64 = 12;

/// What the year left: the reeve Michaelmas chose (Round 74), and Candlemas (Round 77): what
/// became of the richest holder's horse on the meadow, and of the gap in its hedge.
struct Year {
    reeve: &'static str,
    horse: &'static str,
    gap: &'static str,
}

fn lady_day_town(year: Year) -> LawTown {
    let mut t = offices_town();
    t._folder.write(
        "dialogue/shared/lady_day.yarn",
        include_str!("../../../../assets/rpg/scripts/dialogue/shared/lady_day.yarn"),
    );
    for (path, text) in [
        (
            "quests/the_spring_sowing.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_spring_sowing.quest"),
        ),
        (
            "quests/the_seed_corn.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_seed_corn.quest"),
        ),
        (
            "quests/the_easter_eggs.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_easter_eggs.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    let p = |a: [f64; 3]| format!("[{}, {}, {}]", a[0], a[1], a[2]);
    // Candlemas's block only names the gap's house: its day never comes in the test.
    t._folder.write(
        "places/lady_day.places",
        &format!(
            r#"{{
  "places": [
    {{ "id": "ld.field", "name": "the spring field", "kind": "field", "at": {}, "radius": 10 }},
    {{ "id": "ld.court", "name": "the court under the oak", "kind": "court", "at": {}, "radius": 5 }}
  ],
  "candlemas": {{
    "reeve": "Aldous Penn", "hayward": "Lark Marsh", "horse_owner": "Ostrow", "gap_house": "Cobb Marsh",
    "day": 300, "stations": [{{ "kind": "count", "id": "cm_count", "at": "ld.court", "h": 7 }}]
  }},
  "lady_day": {{
    "reeve": "Aldous Penn", "hayward": "Lark Marsh", "horse_owner": "Ostrow", "stable": "Pim Hale",
    "poor": "Gerda Lowe", "crow_keeper": "Kit Fenn", "short_house": "Garr Holm", "penny_house": "Orm Saddler",
    "day": {DAY}, "easter": {EASTER}, "ask_days": 2,
    "stations": [
      {{ "kind": "sow", "id": "ld_sow", "at": "ld.field", "name": "the sowing", "h": 8 }},
      {{ "kind": "harrow", "id": "ld_harrow", "at": "ld.field", "name": "the boon harrow", "h": 9 }},
      {{ "kind": "crows", "id": "ld_crows", "at": "ld.field", "name": "the rooks", "h": 11 }},
      {{ "kind": "eggs", "id": "ld_eggs", "at": "ld.court", "name": "the Easter eggs", "h": 10 }}
    ],
    "houses": ["Cobb Marsh", "Corin Wainer", "Wenna Kell", "Gerda Lowe"],
    "hire": 2, "seed": 1, "wage": 1, "eggs": 20, "short": 15, "egg_price": 1
  }}
}}"#,
            p(FIELD),
            p(COURT)
        ),
    );
    for (name, home) in FOLK {
        match crate::story::named(&mut t.app.world, name) {
            Some(e) => feet(&mut t.app, e, FIELD),
            None => {
                t.app.world.spawn((
                    Name::new(*name),
                    Transform::from_xyz(FIELD[0], FIELD[1], FIELD[2]),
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
    if !year.horse.is_empty() || !year.gap.is_empty() {
        t.app.world.insert_resource(crate::candlemas::Candlemas {
            horse: year.horse.into(),
            gap: year.gap.into(),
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
    ("Ostrow", "yard.farmhouse"),
    ("Pim Hale", "halfbell.stable"),
    ("Gerda Lowe", "westend.lowe"),
    ("Kit Fenn", "westend.fenn"),
    ("Garr Holm", "westend.holm"),
    ("Orm Saddler", "westend.saddler"),
    ("Cobb Marsh", "westend.marsh"),
    ("Corin Wainer", "westend.wainer"),
    ("Wenna Kell", "tavern"),
];

fn ld(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.lady_day", args).unwrap()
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
        json!({"path": "dialogue/shared/lady_day.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    lines_until_done(app, 400)
}

/// Picks the option starting `start` (its check, if any, decided `pass`) and the lines after:
/// the talk's own and those of any conversation begun after it (a bark can follow at once).
fn choose(app: &mut App, start: &str, pass: Option<bool>) -> Vec<String> {
    let state = call_api(&mut app.world, "story.state", json!({})).unwrap();
    let talk = state["all"].as_array().unwrap().last().unwrap().clone();
    let (id, seen) = (
        talk["id"].as_u64().unwrap(),
        talk["lines"].as_array().map_or(0, |l| l.len()),
    );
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
    lines_until_done(app, 400);
    let state = call_api(&mut app.world, "story.state", json!({})).unwrap();
    let mut out = Vec::new();
    for run in state["all"].as_array().unwrap() {
        let rid = run["id"].as_u64().unwrap_or(0);
        if rid < id {
            continue;
        }
        let lines = run["lines"].as_array().cloned().unwrap_or_default();
        let skip = if rid == id { seen } else { 0 };
        out.extend(
            lines
                .iter()
                .skip(skip)
                .map(|l| l["text"].as_str().unwrap_or_default().to_string()),
        );
    }
    out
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

/// The hayward asks the player's help two days before Lady Day.
fn asked(app: &mut App, player: Entity) {
    go_to(app, DAY - 2, 10.0);
    let hayward = crate::story::named(&mut app.world, "Lark Marsh").unwrap();
    feet(app, hayward, FIELD);
    feet(app, player, [FIELD[0] + 1.0, 0.0, FIELD[2]]);
    let lines = talk_through(app, "LdAsks", "Lark Marsh");
    assert!(
        has(&lines, "Lady Day, and the spring field's to be sown."),
        "{lines:?}"
    );
    assert!(lines.iter().any(|l| l.contains("I sow at 8")), "{lines:?}");
    let lines = choose(app, "I'll come and help with the sowing.", None);
    assert!(has(&lines, "Good. Wear something"), "{lines:?}");
    app.update_n(3);
    assert_eq!(fact(app, "ld_asked"), true);
}

/// The hayward asks. At the sowing the player buys Gerda a bushel of seed; Ostrow lends the
/// horse (no grudge from Candlemas); the player keeps the rooks off with the sling, and at
/// Easter makes up the score of eggs the fox cost Garr Holm.
#[test]
fn the_spring_field_sown_and_the_easter_eggs_made_good() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = lady_day_town(Year {
        reeve: "",
        horse: "",
        gap: "",
    });
    stand_in_arms(&mut app, 10, json!([]));
    asked(&mut app, player);
    assert_eq!(stage(&mut app, "the_spring_sowing"), "asked");
    // The sowing.
    all_to(&mut app, player, FIELD, near(FIELD));
    go_to(&mut app, DAY, 8.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Lark Marsh", "Lady Day. Four bushels to the acre"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Gerda Lowe", "There's nothing for my strip."),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "Gerda Lowe has no seed for their strip."),
        "{lines:?}"
    );
    choose(&mut app, "I'll buy them a bushel.", None);
    let lines = all_lines(&mut app);
    assert!(
        has(&lines, "That's a strip sown that would have stood bare."),
        "{lines:?}"
    );
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Gerda Lowe", "I won't forget it."),
        "{barks:?}"
    );
    let st = ld(&mut app, json!({}));
    assert_eq!(st["seed"], "bought", "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_seed_corn")["state"], "completed");
    // The harrow: Ostrow lends the horse.
    go_to(&mut app, DAY, 9.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Lark Marsh", "The harrow behind the sower"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Ostrow", "Take it. Mind the tines"),
        "{barks:?}"
    );
    let st = ld(&mut app, json!({}));
    assert_eq!(st["harrow"], "lent", "{st}");
    assert_eq!(st["grudge"], false, "{st}");
    // The rooks.
    go_to(&mut app, DAY, 11.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Lark Marsh", "Rooks on the oats."),
        "{barks:?}"
    );
    assert!(
        !heard_say(&barks, "Lark Marsh", "Raked by hand"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Kit Fenn", "Mm? I was up before the light."),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "There must be forty of them, and Kit Fenn asleep"),
        "{lines:?}"
    );
    choose(&mut app, "Give me the sling.", Some(true));
    let lines = all_lines(&mut app);
    assert!(has(&lines, "Between two of them!"), "{lines:?}");
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Kit Fenn", "That was a good stone."),
        "{barks:?}"
    );
    let st = ld(&mut app, json!({}));
    assert_eq!(st["crows"], "slung", "{st}");
    assert_eq!(st["field"], "sown", "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_spring_sowing")["state"], "completed");
    // Easter under the oak.
    all_to(&mut app, player, COURT, near(COURT));
    go_to(&mut app, EASTER, 10.02);
    let barks = said_for(&mut app, 900);
    assert!(
        heard_say(&barks, "Aldous Penn", "Easter, and a score of eggs a house"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Orm Saddler", "No hens at the saddler's"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Garr Holm", "The fox had my hens in Lent. 5 eggs"),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "Garr Holm brings 5 eggs of the 20."),
        "{lines:?}"
    );
    choose(&mut app, "I'll make up the score.", None);
    let lines = all_lines(&mut app);
    assert!(has(&lines, "A score, then."), "{lines:?}");
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Garr Holm", "That's my eggs paid for"),
        "{barks:?}"
    );
    let st = ld(&mut app, json!({}));
    assert_eq!(st["eggs"], "given", "{st}");
    assert_eq!(st["ended"], true, "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_easter_eggs")["state"], "completed");
}

/// Candlemas drove Ostrow's horse off the meadow: no horse for the harrow. The player says
/// nothing of Gerda's strip, fails to talk Ostrow round, and the field is raked by hand; the
/// seed lies bare and the player leaves the rooks to it. The field comes up thin.
#[test]
fn a_grudge_over_the_horse_leaves_the_seed_bare_for_the_rooks() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = lady_day_town(Year {
        reeve: "",
        horse: "driven",
        gap: "",
    });
    stand_in_arms(&mut app, 10, json!([]));
    all_to(&mut app, player, FIELD, near(FIELD));
    go_to(&mut app, DAY, 8.02);
    said_for(&mut app, 400);
    lines_until_done(&mut app, 400);
    choose(&mut app, "Say nothing.", None);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Gerda Lowe", "Well. Thistles grow without seed."),
        "{barks:?}"
    );
    go_to(&mut app, DAY, 9.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(
            &barks,
            "Ostrow",
            "You drove my horse off the meadow at Candlemas."
        ),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(has(&lines, "Ostrow won't lend the horse"), "{lines:?}");
    let lines = choose(&mut app, "I'll ask Ostrow myself.", Some(false));
    assert!(has(&lines, "No. Then it's rakes."), "{lines:?}");
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Lark Marsh", "Rakes, all of you."),
        "{barks:?}"
    );
    let st = ld(&mut app, json!({}));
    assert_eq!(st["harrow"], "hand", "{st}");
    assert_eq!(st["bare"], true, "{st}");
    go_to(&mut app, DAY, 11.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(
            &barks,
            "Lark Marsh",
            "Raked by hand, and half the seed's still lying"
        ),
        "{barks:?}"
    );
    lines_until_done(&mut app, 400);
    let lines = choose(&mut app, "Rooks have to eat too.", None);
    assert!(has(&lines, "They'll eat at harvest, then"), "{lines:?}");
    let st = ld(&mut app, json!({}));
    assert_eq!(st["seed"], "unsown", "{st}");
    assert_eq!(st["crows"], "left", "{st}");
    assert_eq!(st["field"], "thin", "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_seed_corn")["state"], "failed");
    // Easter without the player.
    all_to(&mut app, player, COURT, FAR);
    go_to(&mut app, EASTER, 10.02);
    app.update_n(10);
    go_to(&mut app, EASTER, 12.0);
    app.update_n(10);
    let st = ld(&mut app, json!({}));
    assert_eq!(st["eggs"], "passed", "{st}");
    assert_eq!(st["ended"], true, "{st}");
}

/// Candlemas had Ostrow's horse to the pinfold and presented Cobb Marsh's gap. The hayward lends
/// Gerda seed on the player's word, the player hires Pim Hale's horse and pays Kit Fenn for the
/// week; at Easter Cobb is amerced for the gap, and Garr Holm's eggs stand till Michaelmas.
#[test]
fn the_seed_lent_on_your_word_and_the_crow_keeper_paid() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = lady_day_town(Year {
        reeve: "",
        horse: "pound",
        gap: "presented",
    });
    stand_in_arms(&mut app, 10, json!([]));
    all_to(&mut app, player, FIELD, near(FIELD));
    go_to(&mut app, DAY, 8.02);
    said_for(&mut app, 400);
    lines_until_done(&mut app, 400);
    let lines = choose(&mut app, "Lend it from the lord's granary.", Some(true));
    assert!(has(&lines, "On your word, then."), "{lines:?}");
    go_to(&mut app, DAY, 9.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(
            &barks,
            "Ostrow",
            "A penny to the pinfold for my horse at Candlemas"
        ),
        "{barks:?}"
    );
    lines_until_done(&mut app, 400);
    let lines = choose(&mut app, "I'll hire Pim Hale's horse for the day.", None);
    assert!(
        has(&lines, "Done, and the harrow goes on now."),
        "{lines:?}"
    );
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Lark Marsh", "A hired horse on the boon harrow."),
        "{barks:?}"
    );
    go_to(&mut app, DAY, 11.02);
    let barks = said_for(&mut app, 400);
    assert!(
        !heard_say(&barks, "Lark Marsh", "Raked by hand"),
        "{barks:?}"
    );
    lines_until_done(&mut app, 400);
    let lines = choose(&mut app, "I'll pay Kit Fenn for the week.", None);
    assert!(has(&lines, "A penny for the week"), "{lines:?}");
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(
            &barks,
            "Kit Fenn",
            "A penny! I'll be out here every morning"
        ),
        "{barks:?}"
    );
    let st = ld(&mut app, json!({}));
    assert_eq!(st["seed"], "lent", "{st}");
    assert_eq!(st["harrow"], "hired", "{st}");
    assert_eq!(st["crows"], "paid", "{st}");
    assert_eq!(st["field"], "sown", "{st}");
    all_to(&mut app, player, COURT, near(COURT));
    go_to(&mut app, EASTER, 10.02);
    let barks = said_for(&mut app, 900);
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "And Cobb Marsh, for the gap in the meadow hedge"
        ),
        "{barks:?}"
    );
    lines_until_done(&mut app, 400);
    let lines = choose(&mut app, "Let it stand till Michaelmas.", Some(true));
    assert!(has(&lines, "Till Michaelmas, then."), "{lines:?}");
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "Till Michaelmas. Mark it on the roll."
        ),
        "{barks:?}"
    );
    let st = ld(&mut app, json!({}));
    assert_eq!(st["eggs"], "pleaded", "{st}");
    assert_eq!(st["amerced"], "Cobb Marsh", "{st}");
    assert_eq!(st["ended"], true, "{st}");
}

/// Ostrow is the year's reeve: a hard one. Lady Day passes without the player (Kit sleeps and
/// the rooks have the seed); at Easter no plea is offered for Garr Holm, and the reeve takes the
/// pot.
#[test]
fn a_hard_reeve_takes_the_pot_for_the_eggs_short() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = lady_day_town(Year {
        reeve: "Ostrow",
        horse: "",
        gap: "",
    });
    stand_in_arms(&mut app, 10, json!([]));
    for hour in [8.02, 9.02, 11.02] {
        all_to(&mut app, player, FIELD, FAR);
        go_to(&mut app, DAY, hour);
        app.update_n(10);
    }
    let st = ld(&mut app, json!({}));
    assert_eq!(st["seed"], "passed", "{st}");
    assert_eq!(st["harrow"], "lent", "{st}");
    assert_eq!(st["crows"], "passed", "{st}");
    assert_eq!(st["field"], "thin", "{st}");
    let notes = st["notes"].to_string();
    assert!(
        notes.contains("the rooks had the seed while Kit Fenn slept"),
        "{notes}"
    );
    all_to(&mut app, player, COURT, near(COURT));
    go_to(&mut app, EASTER, 10.02);
    let barks = said_for(&mut app, 900);
    assert!(heard_say(&barks, "Ostrow", "Short is short."), "{barks:?}");
    lines_until_done(&mut app, 400);
    let options = options_shown(&mut app);
    assert!(
        !options
            .iter()
            .any(|o| o.starts_with("Let it stand till Michaelmas.")),
        "{options:?}"
    );
    let lines = choose(&mut app, "It's the reeve's business.", None);
    assert!(has(&lines, "Then I'll take the pot for them."), "{lines:?}");
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Ostrow", "The pot, then, till the eggs are paid."),
        "{barks:?}"
    );
    let st = ld(&mut app, json!({}));
    assert_eq!(st["eggs"], "distrained", "{st}");
    assert_eq!(st["ended"], true, "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_easter_eggs")["state"], "failed");
    for q in ["the_spring_sowing", "the_seed_corn"] {
        assert!(
            quest(&mut app, q)["state"] != "active",
            "{q} started without the player"
        );
    }
}
