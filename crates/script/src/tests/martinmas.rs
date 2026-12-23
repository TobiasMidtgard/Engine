//! Round 75: Martinmas, the pannage, rent day and the slaughter (martinmas.rs).

use super::arms::stand_in_arms;
use super::offices::{fact, go_to, offices_town};
use super::*;

/// The chase gate, the court under the oak, the green, and somewhere none of them can hear.
const GATE: [f64; 3] = [60.0, 0.0, -40.0];
const COURT: [f64; 3] = [40.0, 0.0, 0.0];
const GREEN: [f64; 3] = [-40.0, 0.0, 70.0];
const FAR: [f64; 3] = [-300.0, 0.0, -300.0];

/// The pigs go into the wood, and Martinmas.
const PANNAGE: i64 = 8;
const DAY: i64 = 12;

/// What Michaelmas (Round 74) left: the reeve taken, and whether the old reeve's roll was
/// found short and the vill paid for it.
struct Year {
    reeve: &'static str,
    found: bool,
}

fn martinmas_town(year: Year) -> LawTown {
    let mut t = offices_town();
    t._folder.write(
        "dialogue/shared/martinmas.yarn",
        include_str!("../../../../assets/rpg/scripts/dialogue/shared/martinmas.yarn"),
    );
    for (path, text) in [
        (
            "quests/the_pannage.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_pannage.quest"),
        ),
        (
            "quests/rent_day.quest",
            include_str!("../../../../assets/rpg/scripts/quests/rent_day.quest"),
        ),
        (
            "quests/the_last_share.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_last_share.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    let p = |a: [f64; 3]| format!("[{}, {}, {}]", a[0], a[1], a[2]);
    t._folder.write(
        "places/martinmas.places",
        &format!(
            r#"{{
  "places": [
    {{ "id": "mt.gate", "name": "the chase gate", "kind": "gate", "at": {}, "radius": 5 }},
    {{ "id": "mt.court", "name": "the court under the oak", "kind": "court", "at": {}, "radius": 5 }},
    {{ "id": "mt.green", "name": "the green", "kind": "green", "at": {}, "radius": 6 }}
  ],
  "michaelmas": {{
    "reeve": "Aldous Penn", "hayward": "Lark Marsh", "keeper": "Mother Agnet", "foreman": "Garr Holm",
    "day": 400, "ask_days": 2, "richest": "Ostrow",
    "stations": [
      {{ "kind": "account", "id": "account", "at": "mt.court", "name": "the Michaelmas court", "h": 9 }}
    ]
  }},
  "martinmas": {{
    "reeve": "Aldous Penn", "hayward": "Lark Marsh", "keeper": "Mother Agnet", "constable": "Brannoc Tull",
    "swineherd": "Kit Fenn", "foreman": "Garr Holm", "pannage_day": {PANNAGE}, "day": {DAY}, "ask_days": 2,
    "stations": [
      {{ "kind": "pannage", "id": "mt_gate", "at": "mt.gate", "name": "the chase gate", "h": 9 }},
      {{ "kind": "rent", "id": "mt_rent", "at": "mt.court", "name": "the rent under the oak", "h": 9 }},
      {{ "kind": "slaughter", "id": "mt_mart", "at": "mt.green", "name": "the killing on the green", "h": 13 }}
    ],
    "penny": 1,
    "houses": [
      {{ "who": "Corin Wainer", "pigs": 3 }},
      {{ "who": "Orm Saddler", "pigs": 2 }},
      {{ "who": "Cobb Marsh", "pigs": 5, "pays": 3 }},
      {{ "who": "Wenna Kell", "pigs": 2 }},
      {{ "who": "Gerda Lowe", "pigs": 2, "unringed": true }},
      {{ "who": "Garr Holm", "pigs": 1 }}
    ],
    "ring_cost": 1, "pound_loose": 1, "rent": 4, "debt": 4, "poor": "Gerda Lowe",
    "mart": ["Corin Wainer", "Orm Saddler", "Wenna Kell", "Garr Holm"]
  }}
}}"#,
            p(GATE),
            p(COURT),
            p(GREEN)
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
    if !year.reeve.is_empty() || year.found {
        t.app.world.insert_resource(crate::michaelmas::Michaelmas {
            reeve: year.reeve.into(),
            account: if year.found {
                "found".into()
            } else {
                "true".into()
            },
            vill_paid: year.found,
            owed: if year.found { 4 } else { 0 },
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
    ("Brannoc Tull", "westend.tull"),
    ("Kit Fenn", "westend.fenn"),
    ("Garr Holm", "westend.holm"),
    ("Corin Wainer", "westend.wainer"),
    ("Orm Saddler", "westend.saddler"),
    ("Cobb Marsh", "westend.marsh"),
    ("Wenna Kell", "tavern"),
    ("Gerda Lowe", "westend.lowe"),
    ("Ostrow", "yard.farmhouse"),
];

fn mt(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.martinmas", args).unwrap()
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
        json!({"path": "dialogue/shared/martinmas.yarn", "node": node, "owner": owner}),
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

/// Asked, then at the gate: the barks, and the count talk open.
fn to_the_gate(app: &mut App, player: Entity) {
    go_to(app, PANNAGE - 2, 10.0);
    let reeve = crate::martinmas::reeve(&app.world);
    let e = crate::story::named(&mut app.world, &reeve).unwrap();
    feet(app, e, GREEN);
    feet(app, player, [GREEN[0] + 1.0, 0.0, GREEN[2]]);
    talk_through(app, "MtAsks", &reeve);
    choose(app, "I'll keep it.", None);
    app.update_n(3);
    assert_eq!(fact(app, "mt_asked"), true);
    all_to(app, player, GATE);
    go_to(app, PANNAGE, 9.02);
}

/// The reeve asks the player to keep the second tally. At the gate Cobb Marsh drives five pigs
/// and says three; the player's foil has five, and Cobb pays for every one. Gerda Lowe's two
/// pigs have no rings, and the player pays the smith. At Martinmas every house pays its rent
/// (Gerda kept their pennies, and Michaelmas found no debt), and at the killing the last share
/// goes to Gerda's door: the keeper tells of Martin's cloak.
#[test]
fn a_true_tally_and_bought_rings_make_a_clean_martinmas_and_the_last_share_goes_to_the_poor() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = martinmas_town(Year {
        reeve: "",
        found: false,
    });
    let m = stand_in_arms(&mut app, 10, json!([]));
    // Two days before, the reeve asks.
    go_to(&mut app, PANNAGE - 2, 10.0);
    let reeve = crate::story::named(&mut app.world, "Aldous Penn").unwrap();
    feet(&mut app, reeve, GREEN);
    feet(&mut app, player, [GREEN[0] + 1.0, 0.0, GREEN[2]]);
    let lines = talk_through(&mut app, "MtAsks", "Aldous Penn");
    assert!(
        has(
            &lines,
            "The pigs go into the chase for the mast on the first"
        ),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("I count them in at the wood gate at 9 in the morning.")),
        "{lines:?}"
    );
    let lines = choose(&mut app, "What happens at Martinmas?", None);
    assert!(has(&lines, "The eleventh of November."), "{lines:?}");
    app.update_n(3);
    assert_eq!(fact(&app, "mt_asked"), true);
    assert_eq!(stage(&mut app, "the_pannage"), "asked");
    // The gate at nine.
    all_to(&mut app, player, GATE);
    go_to(&mut app, PANNAGE, 9.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Aldous Penn", "Open the gate! A penny a pig"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Kit Fenn", "Here, pigs, here!"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Cobb Marsh", "3 from me, reeve. 3 pigs, 3 pennies."),
        "{barks:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_pannage"), "gate");
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "Cobb Marsh says 3. Every other house said true."),
        "{lines:?}"
    );
    choose(&mut app, "5. I counted every snout", None);
    let lines = all_lines(&mut app);
    assert!(
        has(&lines, "5, then. Notch the stock to the foil"),
        "{lines:?}"
    );
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Cobb Marsh", "5, then! A newcomer with a sharp eye"),
        "{barks:?}"
    );
    let st = mt(&mut app, json!({}));
    assert_eq!(st["count"], "true", "{st}");
    assert_eq!(st["stock"], 15, "{st}");
    assert_eq!(st["foil"], 15, "{st}");
    // The rings.
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "Gerda Lowe's 2 pigs have no iron in their snouts."),
        "{lines:?}"
    );
    choose(&mut app, "I'll pay the smith.", None);
    let lines = all_lines(&mut app);
    assert!(has(&lines, "Rung, then, and in they go."), "{lines:?}");
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Gerda Lowe", "Rings in their noses"),
        "{barks:?}"
    );
    assert_eq!(m.lock().unwrap()["chits"], 9);
    let paid = m.lock().unwrap()["paid"].clone();
    assert_eq!(paid[0]["to"], "Lark Marsh", "{paid}");
    app.update_n(3);
    assert_eq!(fact(&app, "mt_rings"), "rung");
    assert_eq!(quest(&mut app, "the_pannage")["state"], "completed");
    // Gerda's talk before Martinmas.
    go_to(&mut app, DAY - 3, 10.0);
    let lines = talk_through(&mut app, "MtPoorTalk", "Gerda Lowe");
    assert!(
        has(&lines, "2 pigs in the wood and four pennies"),
        "{lines:?}"
    );
    // Rent day under the oak: every house pays.
    all_to(&mut app, player, COURT);
    go_to(&mut app, DAY, 9.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Aldous Penn", "Martinmas, and the rent's due."),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Aldous Penn", "Every house has paid."),
        "{barks:?}"
    );
    let st = mt(&mut app, json!({}));
    assert_eq!(st["debtor"], "", "{st}");
    assert_eq!(st["rent"], "none", "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "rent_day")["state"], "completed");
    // The killing at one.
    all_to(&mut app, player, GREEN);
    go_to(&mut app, DAY, 13.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Garr Holm", "The mart cow's down."),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Mother Agnet", "Puddings to every door"),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(has(&lines, "There's one share left"), "{lines:?}");
    let options = options_shown(&mut app);
    assert!(
        !options.iter().any(|o| o.starts_with("To .")),
        "nobody was distrained: {options:?}"
    );
    choose(&mut app, "To Gerda Lowe's door.", None);
    let barks = said_for(&mut app, 600);
    assert!(
        heard_say(&barks, "Mother Agnet", "Martin cut his cloak in two"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Gerda Lowe", "A pudding and a cut of beef."),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Garr Holm", "That's Martinmas."),
        "{barks:?}"
    );
    let st = mt(&mut app, json!({}));
    assert_eq!(st["share"], "poor", "{st}");
    assert_eq!(st["ended"], true, "{st}");
    assert_eq!(st["kept"].as_array().unwrap().len(), 3, "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_last_share")["state"], "completed");
    assert_eq!(fact(&app, "mt_ended"), true);
}

/// Michaelmas took Ostrow, the richest holder, for reeve. The player takes Cobb's word at the
/// gate and sends Gerda's unringed pigs to the pinfold: the pound loose comes out of their rent.
/// At Martinmas Gerda can't pay, and the reeve would take the plough ox; the player holds them
/// to a reasonable distress, and the pig goes. The share can't go to "the debtor" (Gerda is the
/// poor house already): it goes to Gerda's door. A save and a load in the middle keep it.
#[test]
fn the_pinfold_takes_the_rent_and_the_player_holds_a_hard_reeve_to_the_pig() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = martinmas_town(Year {
        reeve: "Ostrow",
        found: false,
    });
    stand_in_arms(&mut app, 10, json!([]));
    assert!(crate::martinmas::hard_reeve(&app.world));
    to_the_gate(&mut app, player);
    let barks = said_for(&mut app, 400);
    assert!(heard_say(&barks, "Ostrow", "Open the gate!"), "{barks:?}");
    lines_until_done(&mut app, 400);
    choose(&mut app, "3, as they said.", None);
    let lines = all_lines(&mut app);
    assert!(
        has(
            &lines,
            "3. The stock has 13 notches, and so does your foil."
        ),
        "{lines:?}"
    );
    lines_until_done(&mut app, 400);
    choose(&mut app, "The custom's the custom.", None);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(
            &barks,
            "Lark Marsh",
            "Into the pinfold with them. 1 penny, Gerda Lowe"
        ),
        "{barks:?}"
    );
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_pannage")["state"], "completed");
    // A save and a load.
    let saved = crate::quest_play::save_state(&app.world);
    crate::quest_play::load_state(&mut app.world, &saved).unwrap();
    let st = mt(&mut app, json!({}));
    assert_eq!(st["rings"], "pinfold", "{st}");
    assert_eq!(st["count"], "let", "{st}");
    // Rent day.
    all_to(&mut app, player, COURT);
    go_to(&mut app, DAY, 9.02);
    let barks = said_for(&mut app, 500);
    assert!(
        heard_say(&barks, "Gerda Lowe", "I haven't got it, reeve."),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Ostrow", "Then I take a distress. The plough ox"),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "Gerda Lowe owes 4 pennies and can't pay."),
        "{lines:?}"
    );
    assert!(has(&lines, "The plough ox will make them"), "{lines:?}");
    choose(&mut app, "Take the pig, not the plough ox.", None);
    let lines = all_lines(&mut app);
    assert!(has(&lines, "The statute says so, does it?"), "{lines:?}");
    let st = mt(&mut app, json!({}));
    assert_eq!(st["rent"], "pig", "{st}");
    assert_eq!(st["taken"], "pig", "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "rent_day")["state"], "completed");
    // The killing.
    all_to(&mut app, player, GREEN);
    go_to(&mut app, DAY, 13.02);
    said_for(&mut app, 400);
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "And Gerda Lowe lost a beast to the pinfold"),
        "{lines:?}"
    );
    let options = options_shown(&mut app);
    assert!(
        !options
            .iter()
            .any(|o| o.starts_with("To Gerda Lowe. They lost")),
        "the debtor is the poor house: {options:?}"
    );
    choose(&mut app, "To Gerda Lowe's door.", None);
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_last_share")["state"], "completed");
}

/// With Ostrow reeve, the player lets Gerda's unringed pigs into the wood: the hayward presents
/// them at Martinmas and the amercement takes the rent. The player's plea for time fails, and
/// the reeve takes the plough ox; the keeper calls it a seizure. The player keeps the last
/// share. Bribed at the gate: a penny in the hand and a short foil.
#[test]
fn a_failed_plea_lets_a_hard_reeve_take_the_plough_ox() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = martinmas_town(Year {
        reeve: "Ostrow",
        found: false,
    });
    let m = stand_in_arms(&mut app, 10, json!([]));
    to_the_gate(&mut app, player);
    said_for(&mut app, 400);
    lines_until_done(&mut app, 400);
    choose(&mut app, "(Close your hand on the penny", None);
    assert_eq!(m.lock().unwrap()["chits"], 11);
    lines_until_done(&mut app, 400);
    choose(&mut app, "Let them through.", None);
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_pannage")["state"], "failed");
    let st = mt(&mut app, json!({}));
    assert_eq!(st["rings"], "unringed", "{st}");
    assert_eq!(st["stock"], 13, "{st}");
    // Rent day.
    all_to(&mut app, player, COURT);
    go_to(&mut app, DAY, 9.02);
    let barks = said_for(&mut app, 500);
    assert!(
        heard_say(
            &barks,
            "Lark Marsh",
            "I present Gerda Lowe, whose pigs went unringed"
        ),
        "{barks:?}"
    );
    lines_until_done(&mut app, 400);
    choose(&mut app, "Give them till Christmas.", Some(false));
    let lines = all_lines(&mut app);
    assert!(
        has(&lines, "Promises don't fill the lord's box."),
        "{lines:?}"
    );
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Mother Agnet", "A plough ox for 4 pennies?"),
        "{barks:?}"
    );
    let st = mt(&mut app, json!({}));
    assert_eq!(st["rent"], "ox", "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "rent_day")["state"], "failed");
    // The killing.
    all_to(&mut app, player, GREEN);
    go_to(&mut app, DAY, 13.02);
    said_for(&mut app, 400);
    lines_until_done(&mut app, 400);
    choose(&mut app, "I'll keep it for my own fire.", None);
    let st = mt(&mut app, json!({}));
    assert_eq!(st["share"], "kept", "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_last_share")["state"], "failed");
}

/// Michaelmas found the old reeve's roll short and the vill paid for it; Corin Wainer is reeve.
/// The player rings Gerda's pigs, so Gerda pays; the old reeve can't pay the vill back, and
/// Corin takes their pig (the player leaves it to the office). The last share goes to Aldous
/// Penn, who lost a beast that morning. The player can't afford the rings: it's the pinfold.
#[test]
fn the_old_reeve_owes_the_vill_and_the_last_share_goes_to_the_one_distrained() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = martinmas_town(Year {
        reeve: "Corin Wainer",
        found: true,
    });
    let m = stand_in_arms(&mut app, 1, json!([]));
    assert!(!crate::martinmas::hard_reeve(&app.world));
    to_the_gate(&mut app, player);
    said_for(&mut app, 400);
    lines_until_done(&mut app, 400);
    choose(&mut app, "5. I counted every snout", None);
    lines_until_done(&mut app, 400);
    choose(&mut app, "I'll pay the smith.", None);
    assert_eq!(m.lock().unwrap()["chits"], 0);
    let st = mt(&mut app, json!({}));
    assert_eq!(st["rings"], "rung", "{st}");
    // Rent day.
    all_to(&mut app, player, COURT);
    go_to(&mut app, DAY, 9.02);
    let barks = said_for(&mut app, 500);
    assert!(
        heard_say(&barks, "Aldous Penn", "The vill paid my debt at Michaelmas"),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Corin Wainer",
            "Then I take a distress. A beast goes"
        ),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(has(&lines, "Aldous Penn owes 4 pennies"), "{lines:?}");
    let options = options_shown(&mut app);
    assert!(
        !options.iter().any(|o| o.starts_with("Take the pig, not")),
        "not a hard reeve: {options:?}"
    );
    // Nothing to pay with.
    choose(&mut app, "I'll pay the 4 pennies myself.", None);
    let lines = all_lines(&mut app);
    assert!(has(&lines, "Then the beast goes."), "{lines:?}");
    let st = mt(&mut app, json!({}));
    assert_eq!(st["rent"], "pig", "{st}");
    assert_eq!(st["debtor"], "Aldous Penn", "{st}");
    // The killing.
    all_to(&mut app, player, GREEN);
    go_to(&mut app, DAY, 13.02);
    said_for(&mut app, 400);
    lines_until_done(&mut app, 400);
    choose(&mut app, "To Aldous Penn. They lost a beast today.", None);
    let lines = all_lines(&mut app);
    assert!(has(&lines, "They'll eat tonight"), "{lines:?}");
    let st = mt(&mut app, json!({}));
    assert_eq!(st["share"], "debtor", "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_last_share")["state"], "completed");
}

/// Never asked and nowhere near: the pigs go in on the reeve's tally alone and the hayward
/// drives Gerda's to the pinfold; at Martinmas the reeve takes Gerda's pig; the share goes
/// where it always goes. No quest starts. Acts out of turn are refused.
#[test]
fn martinmas_missed_passes_on_the_reeves_word_and_acts_out_of_turn_are_refused() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = martinmas_town(Year {
        reeve: "",
        found: false,
    });
    stand_in_arms(&mut app, 10, json!([]));
    let st = mt(&mut app, json!({"act": "count", "how": "true"}));
    assert_eq!(st["ok"], false, "{st}");
    let st = mt(&mut app, json!({"act": "share", "how": "poor"}));
    assert_eq!(st["ok"], false, "{st}");
    feet(&mut app, player, FAR);
    go_to(&mut app, DAY + 1, 9.0);
    app.update_n(10);
    let st = mt(&mut app, json!({}));
    assert_eq!(st["reached"].as_array().unwrap().len(), 3, "{st}");
    assert_eq!(st["kept"], json!([]), "{st}");
    assert_eq!(st["count"], "passed", "{st}");
    assert_eq!(st["rings"], "passed", "{st}");
    assert_eq!(st["debtor"], "Gerda Lowe", "{st}");
    assert_eq!(st["rent"], "passed", "{st}");
    assert_eq!(st["taken"], "pig", "{st}");
    assert_eq!(st["share"], "passed", "{st}");
    assert_eq!(st["ended"], true, "{st}");
    assert_eq!(stage(&mut app, "the_pannage"), "inactive");
    assert_eq!(stage(&mut app, "rent_day"), "inactive");
    assert_eq!(stage(&mut app, "the_last_share"), "inactive");
    let notes = st["notes"].to_string();
    assert!(
        notes.contains("Aldous Penn counted the pigs in alone: Cobb Marsh said 3 and drove 5"),
        "{notes}"
    );
    assert!(
        notes.contains("Aldous Penn took Gerda Lowe's pig to the pinfold for 4 pennies"),
        "{notes}"
    );
}
