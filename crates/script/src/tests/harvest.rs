//! Round 73: the harvest, the boon reaping, the tithe sheaf, the neck and the gleaners
//! (harvest.rs).

use super::arms::stand_in_arms;
use super::offices::{fact, go_to, offices_town};
use super::*;

/// The reeve's acre, the tithe-holder's strip beside it, and the cross far off.
const ACRE: [f64; 3] = [100.0, 0.0, 0.0];
const STRIP: [f64; 3] = [100.0, 0.0, -12.0];
const CROSS: [f64; 3] = [0.0, 0.0, 120.0];
const FAR: [f64; 3] = [-300.0, 0.0, -300.0];

/// The boon day.
const DAY: i64 = 4;

/// The Valley's harvest on the test's own places. `owed`: at Rogation the player named who
/// moved the stone into Ostrow's barley (Round 72).
fn harvest_town(owed: bool) -> LawTown {
    let mut t = offices_town();
    t._folder.write(
        "dialogue/shared/harvest.yarn",
        include_str!("../../../../assets/rpg/scripts/dialogue/shared/harvest.yarn"),
    );
    for (path, text) in [
        (
            "quests/the_boon_reaping.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_boon_reaping.quest"),
        ),
        (
            "quests/the_tithe_sheaf.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_tithe_sheaf.quest"),
        ),
        (
            "quests/the_gleaners.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_gleaners.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    let p = |a: [f64; 3]| format!("[{}, {}, {}]", a[0], a[1], a[2]);
    t._folder.write(
        "places/harvest.places",
        &format!(
            r#"{{
  "places": [
    {{ "id": "hv.acre", "name": "the reeve's acre", "kind": "field", "at": {}, "radius": 8 }},
    {{ "id": "hv.strip", "name": "Ostrow's strip", "kind": "field", "at": {}, "radius": 6 }},
    {{ "id": "hv.cross", "name": "the cross", "kind": "cross", "at": {}, "radius": 3 }}
  ],
  "harvest": {{
    "reeve": "Aldous Penn", "hayward": "Lark Marsh", "keeper": "Mother Agnet", "sexton": "Hob Marrow",
    "baker": "Rolf Brisk", "eldest": "Fenwick Marsh", "spokesman": "Garr Holm",
    "reapers": ["Corin Wainer", "Cobb Marsh", "Orm Saddler", "Tobb Lowe", "Harl Brand", "Ash Lowe"],
    "binders": ["Hesse Holm"],
    "acre": "the reeve's acre", "field": "the long field",
    "day": {DAY}, "ask_days": 2, "reaper_hours": 88, "meal_h": 1,
    "stations": [
      {{ "kind": "horn", "id": "horn", "at": "hv.acre", "name": "the reeve's acre", "h": 6 }},
      {{ "kind": "meal", "id": "meal", "at": "hv.acre", "name": "the boon meal", "h": 12 }},
      {{ "kind": "tithe", "id": "tithe", "at": "hv.strip", "name": "Ostrow's strip", "h": 15 }},
      {{ "kind": "neck", "id": "neck", "at": "hv.acre", "name": "the last handful", "h": 18 }},
      {{ "kind": "home", "id": "home", "at": "hv.cross", "name": "the market cross", "h": 19 }},
      {{ "kind": "glean", "id": "glean", "at": "hv.acre", "name": "the stubble", "h": 8, "day": 1 }}
    ],
    "loaves": {{ "custom": 3, "per": 2, "baked": 2 }},
    "tithe": {{ "who": "Ostrow", "hidden": 4 }},
    "gleaners": ["Old Bryn Penn", "Una Vell"],
    "able": "Ash Lowe", "fine": 1
  }},
  "bounds": {{
    "keeper": "Mother Agnet", "reeve": "Aldous Penn", "eldest": "Fenwick Marsh",
    "day": 300, "stations": [
      {{ "kind": "start", "id": "cross", "at": "hv.cross", "name": "the cross" }}
    ],
    "stone": {{ "by": "Hob Brisk", "wronged": "Ostrow", "feet": 9 }}
  }}
}}"#,
            p(ACRE),
            p(STRIP),
            p(CROSS)
        ),
    );
    for (name, home) in FOLK {
        match crate::story::named(&mut t.app.world, name) {
            Some(e) => feet(&mut t.app, e, CROSS),
            None => {
                t.app.world.spawn((
                    Name::new(*name),
                    Transform::from_xyz(CROSS[0], CROSS[1], CROSS[2]),
                    crate::quest_world::Talk::default(),
                    Resident {
                        home: (*home).into(),
                    },
                ));
            }
        }
    }
    if owed {
        t.app.world.insert_resource(crate::bounds::Bounds {
            stone: "set_back".into(),
            stone_told: true,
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
    ("Hob Marrow", "westend.vell"),
    ("Rolf Brisk", "westend.brisk"),
    ("Fenwick Marsh", "westend.marsh"),
    ("Garr Holm", "westend.holm"),
    ("Corin Wainer", "westend.wainer"),
    ("Cobb Marsh", "westend.marsh"),
    ("Orm Saddler", "westend.saddler"),
    ("Tobb Lowe", "westend.lowe"),
    ("Harl Brand", "westend.brand"),
    ("Ash Lowe", "westend.lowe"),
    ("Hesse Holm", "westend.holm"),
    ("Ostrow", "yard.farmhouse"),
    ("Old Bryn Penn", "westend.penn"),
    ("Una Vell", "westend.vell"),
];

fn hv(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.harvest", args).unwrap()
}

fn feet(app: &mut App, who: Entity, at: [f64; 3]) {
    crate::quest_world::put_feet(&mut app.world, who, DVec3::new(at[0], at[1], at[2]));
}

/// Everyone at `at` (the test has no NPC AI to walk them), and the player with them.
fn all_to(app: &mut App, player: Entity, at: [f64; 3]) {
    for (i, (who, _)) in FOLK.iter().enumerate() {
        let e = crate::story::named(&mut app.world, who).unwrap();
        let a = (i as f64) * 0.6;
        feet(app, e, [at[0] + 2.5 * a.cos(), 0.0, at[2] + 2.5 * a.sin()]);
    }
    feet(app, player, [at[0] + 3.5, 0.0, at[2] + 1.0]);
}

fn talk_through(app: &mut App, node: &str, owner: &str) -> Vec<String> {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/harvest.yarn", "node": node, "owner": owner}),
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

/// Asked two days before, the newcomer reaps from the horn. At noon the bread comes short
/// (two loaves to two, the custom three) and the keeper's custumal is read: more bread. At
/// Ostrow's strip the boughed sheaves are in Ostrow's cart; the player talks them out again.
/// Eight hands cut the acre by six; the eldest offers the newcomer the last handful, and they
/// cry the neck. The hock-cart home at seven: reaped. The next morning the gleaning bell; the
/// player carries Old Bryn Penn's gleanings.
#[test]
fn the_newcomer_reaps_the_boon_has_the_custumal_read_and_cries_the_neck() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = harvest_town(false);
    let _m = stand_in_arms(&mut app, 10, json!([]));
    // Two days before: the reeve asks.
    go_to(&mut app, DAY - 2, 10.0);
    let reeve = crate::story::named(&mut app.world, "Aldous Penn").unwrap();
    feet(&mut app, reeve, CROSS);
    feet(&mut app, player, [CROSS[0] + 1.0, 0.0, CROSS[2]]);
    let lines = talk_through(&mut app, "HvAsks", "Aldous Penn");
    assert!(
        has(&lines, "The wheat's ripe on the reeve's acre."),
        "{lines:?}"
    );
    let lines = choose(&mut app, "I'll reap.", None);
    assert!(has(&lines, "Bring your back."), "{lines:?}");
    app.update_n(3);
    assert_eq!(fact(&app, "hv_asked"), true);
    assert_eq!(stage(&mut app, "the_boon_reaping"), "asked");
    // The horn at six.
    all_to(&mut app, player, ACRE);
    go_to(&mut app, DAY, 6.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Lark Marsh", "Sickles up! To the reeve's acre"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Aldous Penn", "The acre first, then your own."),
        "{barks:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_boon_reaping"), "reap");
    // The boon meal at noon: short bread.
    all_to(&mut app, player, ACRE);
    go_to(&mut app, DAY, 12.02);
    let barks = said_for(&mut app, 800);
    assert!(
        heard_say(&barks, "Mother Agnet", "Bless the bread"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Garr Holm", "2 loaves to 2 of us?"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Aldous Penn", "Rolf Brisk baked what was baked."),
        "{barks:?}"
    );
    let st = hv(&mut app, json!({}));
    let half = st["cut"].as_f64().unwrap();
    assert!((0.5..0.6).contains(&half), "{st}");
    let lines = lines_until_done(&mut app, 400);
    assert!(has(&lines, "Short bread on a boon day."), "{lines:?}");
    choose(&mut app, "Mother Agnet keeps the Valley's custumal.", None);
    let lines = all_lines(&mut app);
    assert!(
        has(
            &lines,
            "The keeper's reading it out... \"3 loaves to every 2"
        ),
        "{lines:?}"
    );
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Aldous Penn", "The book's the book."),
        "{barks:?}"
    );
    assert_eq!(hv(&mut app, json!({}))["meal"], "custom");
    // The tithe at three: Ostrow's cart.
    all_to(&mut app, player, STRIP);
    go_to(&mut app, DAY, 15.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Lark Marsh", "Every tenth sheaf has a green bough"),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "What? The shrine's had its tenth."),
        "{lines:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_tithe_sheaf"), "seen");
    let options = options_shown(&mut app);
    assert!(
        !options
            .iter()
            .any(|o| o.starts_with("I gave you your barley")),
        "nothing owed: {options:?}"
    );
    let lines = choose(&mut app, "They've got the bough on them.", Some(true));
    assert!(
        has(&lines, "...All right. All right. Out they go."),
        "{lines:?}"
    );
    app.update_n(3);
    assert_eq!(fact(&app, "hv_tithe"), "set_out");
    assert_eq!(quest(&mut app, "the_tithe_sheaf")["state"], "completed");
    // The last handful at six: eight hands cut the acre.
    all_to(&mut app, player, ACRE);
    go_to(&mut app, DAY, 18.02);
    app.update_n(3);
    let st = hv(&mut app, json!({}));
    assert!(st["cut"].as_f64().unwrap() >= 0.999, "{st}");
    let lines = lines_until_done(&mut app, 400);
    assert!(has(&lines, "One handful left standing."), "{lines:?}");
    let lines = choose(&mut app, "Give me the sickle.", None);
    assert!(has(&lines, "Cut it low, lift it high"), "{lines:?}");
    let lines = choose(&mut app, "I have 'un!", None);
    assert!(has(&lines, "What have 'ee?"), "{lines:?}");
    choose(&mut app, "A neck! A neck! A neck!", None);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Garr Holm", "Hurrah! Hurrah for the neck!"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Fenwick Marsh", "Plait it and hang it"),
        "{barks:?}"
    );
    assert_eq!(hv(&mut app, json!({}))["neck"], "you");
    // Home at seven.
    all_to(&mut app, player, CROSS);
    go_to(&mut app, DAY, 19.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Aldous Penn", "Fat beef and frumenty"),
        "{barks:?}"
    );
    let st = hv(&mut app, json!({}));
    assert_eq!(st["ended"], true, "{st}");
    assert_eq!(st["reaped"], true, "{st}");
    assert_eq!(st["kept"].as_array().unwrap().len(), 5, "{st}");
    app.update_n(3);
    assert_eq!(fact(&app, "hv_reaped"), "yes");
    assert_eq!(quest(&mut app, "the_boon_reaping")["state"], "completed");
    // The gleaning bell the next morning.
    all_to(&mut app, player, ACRE);
    go_to(&mut app, DAY + 1, 8.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Hob Marrow", "That's the gleaning bell!"),
        "{barks:?}"
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(
        has(&lines, "Gleaning's for the old, the young"),
        "{lines:?}"
    );
    assert!(
        has(&lines, "Ash Lowe reaped for a penny a day"),
        "{lines:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_gleaners"), "bell");
    let lines = choose(&mut app, "I'll carry Old Bryn Penn's gleanings", None);
    assert!(has(&lines, "That's kind."), "{lines:?}");
    app.update_n(3);
    assert_eq!(fact(&app, "hv_glean"), "carried");
    assert_eq!(quest(&mut app, "the_gleaners")["state"], "completed");
}

/// Nobody asked the player, and they were far off through the boon and the morning after:
/// every station passes without them. The meal was eaten short, the boughed sheaves went
/// home in Ostrow's cart unseen, the eldest cut the neck, and the stubble was gleaned with Ash
/// Lowe on it. No quest started.
#[test]
fn a_harvest_missed_goes_by_short_bread_hidden_sheaves_and_the_eldests_neck() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = harvest_town(false);
    feet(&mut app, player, FAR);
    go_to(&mut app, DAY + 2, 9.0);
    app.update_n(10);
    let st = hv(&mut app, json!({}));
    assert_eq!(st["reached"].as_array().unwrap().len(), 6, "{st}");
    assert_eq!(st["kept"], json!([]), "{st}");
    assert_eq!(st["meal"], "short", "{st}");
    assert_eq!(st["tithe"], "hid", "{st}");
    assert_eq!(st["neck"], "eldest", "{st}");
    assert_eq!(st["ended"], true, "{st}");
    assert_eq!(st["reaped"], false, "{st}");
    assert_eq!(st["glean"], "left", "{st}");
    assert_eq!(fact(&app, "hv_reaped"), "no");
    assert_eq!(stage(&mut app, "the_boon_reaping"), "inactive");
    assert_eq!(stage(&mut app, "the_tithe_sheaf"), "inactive");
    assert_eq!(stage(&mut app, "the_gleaners"), "inactive");
    let notes = st["notes"].to_string();
    assert!(
        notes.contains("Ostrow carted 4 of the shrine's sheaves with their own, and nobody saw"),
        "{notes}"
    );
}

/// The reapers down sickles over the bread, and the player with them: an hour lost, so the
/// acre is not cut at six but a little after seven, when the reeve has given in. The player
/// calls the hayward on Ostrow's cart. Offered the neck, they give it to the eldest, who cries
/// it. A save and a load in the middle keep it all.
#[test]
fn a_strike_over_the_bread_puts_the_neck_back_an_hour_and_the_hayward_hears_of_the_cart() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = harvest_town(false);
    go_to(&mut app, DAY - 1, 10.0);
    hv(&mut app, json!({"act": "ask"}));
    all_to(&mut app, player, ACRE);
    go_to(&mut app, DAY, 6.02);
    said_for(&mut app, 300);
    all_to(&mut app, player, ACRE);
    go_to(&mut app, DAY, 12.02);
    said_for(&mut app, 800);
    lines_until_done(&mut app, 400);
    choose(&mut app, "Down sickles, then", None);
    let lines = all_lines(&mut app);
    assert!(has(&lines, "That's it! Let the reeve watch"), "{lines:?}");
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Garr Holm", "Sickles down, all of you!"),
        "{barks:?}"
    );
    let st = hv(&mut app, json!({}));
    assert_eq!(st["meal"], "struck", "{st}");
    let strike_to = st["strike_to"].as_f64().unwrap();
    assert!(
        (strike_to - (DAY as f64 * 24.0 + 14.0)).abs() < 0.05,
        "{st}"
    );
    // The reeve gives in at two.
    all_to(&mut app, player, ACRE);
    go_to(&mut app, DAY, 14.05);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Aldous Penn", "Have it your way."),
        "{barks:?}"
    );
    // A save and a load.
    let saved = crate::quest_play::save_state(&app.world);
    crate::quest_play::load_state(&mut app.world, &saved).unwrap();
    app.update_n(2);
    assert_eq!(hv(&mut app, json!({}))["meal"], "struck");
    // The tithe: the hayward called.
    all_to(&mut app, player, STRIP);
    go_to(&mut app, DAY, 15.02);
    said_for(&mut app, 300);
    lines_until_done(&mut app, 400);
    choose(&mut app, "Lark Marsh! Over here.", None);
    let lines = all_lines(&mut app);
    assert!(
        has(
            &lines,
            "You'd call the hayward on a neighbour, for 4 sheaves?"
        ),
        "{lines:?}"
    );
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(
            &barks,
            "Lark Marsh",
            "4 of the shrine's sheaves in your cart, Ostrow."
        ),
        "{barks:?}"
    );
    assert_eq!(hv(&mut app, json!({}))["tithe"], "told");
    // Six o'clock: the acre not yet cut.
    all_to(&mut app, player, ACRE);
    go_to(&mut app, DAY, 18.02);
    app.update_n(3);
    let st = hv(&mut app, json!({}));
    assert!(st["cut"].as_f64().unwrap() < 0.95, "{st}");
    assert_eq!(st["neck"], "", "{st}");
    // A little after seven: the last handful; the eldest cuts it.
    all_to(&mut app, player, ACRE);
    go_to(&mut app, DAY, 19.1);
    app.update_n(3);
    let lines = lines_until_done(&mut app, 400);
    assert!(has(&lines, "One handful left standing."), "{lines:?}");
    choose(&mut app, "You cut it.", None);
    let lines = all_lines(&mut app);
    assert!(has(&lines, "Sixty-one of them"), "{lines:?}");
    let barks = said_for(&mut app, 800);
    assert!(
        heard_say(&barks, "Fenwick Marsh", "I have 'un! I have 'un!"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Garr Holm", "What have 'ee?"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Fenwick Marsh", "A neck! A neck!"),
        "{barks:?}"
    );
    assert_eq!(hv(&mut app, json!({}))["neck"], "eldest");
    // Home: the hock-cart.
    all_to(&mut app, player, CROSS);
    go_to(&mut app, DAY, 19.9);
    said_for(&mut app, 300);
    let st = hv(&mut app, json!({}));
    assert_eq!(st["ended"], true, "{st}");
    assert_eq!(st["reaped"], true, "{st}");
}

/// The tithe argued before its station is refused; the constable's word is only for the
/// constable; the nine feet the player won Ostrow at Rogation set the sheaves out. At the
/// gleaning the player gleans anyway and pays the hayward a chit; a choice is made once.
#[test]
fn what_ostrow_owes_sets_the_sheaves_out_and_an_able_gleaner_is_fined() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = harvest_town(true);
    let m = stand_in_arms(&mut app, 10, json!([]));
    go_to(&mut app, DAY, 5.0);
    let r = hv(&mut app, json!({"act": "tithe", "how": "owed"}));
    assert_eq!(r["ok"], false, "not yet: {r}");
    hv(&mut app, json!({"act": "quiet", "quiet": true}));
    all_to(&mut app, player, STRIP);
    hv(&mut app, json!({"act": "reach"}));
    hv(&mut app, json!({"act": "reach"}));
    let r = hv(&mut app, json!({"act": "meal", "how": "back"}));
    assert_eq!(r["meal"], "back", "{r}");
    hv(&mut app, json!({"act": "reach"}));
    let st = hv(&mut app, json!({}));
    assert_eq!(st["tithe"], "seen", "{st}");
    let r = hv(&mut app, json!({"act": "tithe", "how": "constable"}));
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(r["why"], "You're not the constable.");
    let r = hv(&mut app, json!({"act": "tithe", "how": "owed"}));
    assert_eq!(r["tithe"], "set_out", "{r}");
    let r = hv(&mut app, json!({"act": "tithe", "how": "tell"}));
    assert_eq!(r["ok"], false, "once: {r}");
    // The neck and home without talks; the player missed only home.
    hv(&mut app, json!({"act": "reach"}));
    let r = hv(&mut app, json!({"act": "neck", "how": "you"}));
    assert_eq!(r["neck"], "you", "{r}");
    hv(&mut app, json!({"act": "reach"}));
    let st = hv(&mut app, json!({}));
    assert_eq!(st["ended"], true, "{st}");
    assert_eq!(st["reaped"], true, "four of five: {st}");
    // The gleaning.
    let r = hv(&mut app, json!({"act": "glean", "how": "glean"}));
    assert_eq!(r["ok"], false, "no bell yet: {r}");
    all_to(&mut app, player, ACRE);
    hv(&mut app, json!({"act": "reach"}));
    assert_eq!(hv(&mut app, json!({}))["glean"], "rung");
    let r = hv(&mut app, json!({"act": "glean", "how": "glean"}));
    assert_eq!(r["glean"], "gleaned", "{r}");
    let paid = m.lock().unwrap()["paid"].clone();
    assert_eq!(paid[0]["to"], "Lark Marsh", "{paid}");
    assert_eq!(m.lock().unwrap()["chits"], 9);
    let r = hv(&mut app, json!({"act": "glean", "how": "carry"}));
    assert_eq!(r["ok"], false, "once: {r}");
}
