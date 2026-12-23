//! Round 72: beating the bounds, the Rogation walk round the Valley (bounds.rs).

use super::arms::stand_in_arms;
use super::offices::{fact, go_to, offices_town};
use super::*;

/// The stations, far enough apart that a station's words are heard only there.
const CROSS: [f64; 3] = [0.0, 0.0, 40.0];
const OAK: [f64; 3] = [100.0, 0.0, 40.0];
const STONE: [f64; 3] = [100.0, 0.0, -60.0];
const HEDGE: [f64; 3] = [60.0, 0.0, -120.0];
const FORD: [f64; 3] = [20.0, 0.0, -180.0];
/// Merrit Penn's house, away from the walk.
const MERRIT: [f64; 3] = [-150.0, 0.0, 150.0];

/// Rogation Monday.
const DAY: i64 = 4;

/// The Valley's walk on the test's own places; R69's dead confessed moving the stone
/// (`confessed`) and it was set right (`righted`), or neither.
fn bounds_town(confessed: bool, righted: bool) -> LawTown {
    let mut t = offices_town();
    t._folder.write(
        "dialogue/shared/bounds.yarn",
        include_str!("../../../../assets/rpg/scripts/dialogue/shared/bounds.yarn"),
    );
    for (path, text) in [
        (
            "quests/beating_the_bounds.quest",
            include_str!("../../../../assets/rpg/scripts/quests/beating_the_bounds.quest"),
        ),
        (
            "quests/the_moved_stone.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_moved_stone.quest"),
        ),
        (
            "quests/the_hedge_on_the_common.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_hedge_on_the_common.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    let p = |a: [f64; 3]| format!("[{}, {}, {}]", a[0], a[1], a[2]);
    t._folder.write(
        "places/bounds.places",
        &format!(
            r#"{{
  "places": [
    {{ "id": "bd.cross", "name": "the cross", "kind": "cross", "at": {}, "radius": 3 }},
    {{ "id": "bd.oak", "name": "the oak", "kind": "tree", "at": {}, "radius": 4 }},
    {{ "id": "bd.stone", "name": "the stone", "kind": "merestone", "at": {}, "radius": 3 }},
    {{ "id": "bd.hedge", "name": "the old way", "kind": "way", "at": {}, "radius": 4 }},
    {{ "id": "bd.ford", "name": "the ford", "kind": "ford", "at": {}, "radius": 5 }}
  ],
  "bounds": {{
    "keeper": "Mother Agnet", "reeve": "Aldous Penn", "eldest": "Fenwick Marsh",
    "boys": ["Kit Fenn", "Pell Wainer", "Edric Holm"],
    "walkers": ["Ostrow", "Garr Holm"],
    "day": {DAY}, "start_h": 8, "pace_h": 1, "ask_days": 2, "bump_pay": 1,
    "stations": [
      {{ "kind": "start", "id": "cross", "at": "bd.cross", "name": "the market cross" }},
      {{ "kind": "gospel", "id": "oak", "at": "bd.oak", "name": "the woodmote oak" }},
      {{ "kind": "stone", "id": "long_stone", "at": "bd.stone", "name": "the long field's stone" }},
      {{ "kind": "hedge", "id": "hedge", "at": "bd.hedge", "name": "the old way" }},
      {{ "kind": "neighbour", "id": "ford", "at": "bd.ford", "name": "the ford" }},
      {{ "kind": "drink", "id": "home", "at": "bd.cross", "name": "the market cross" }}
    ],
    "stone": {{ "by": "Hob Brisk", "wronged": "Ostrow", "feet": 9 }},
    "hedge": {{ "who": "Merrit Penn" }},
    "neighbour": {{ "place": "Halfbell", "keeper": "Imke Dunmore", "walkers": ["Pim Hale"], "strip": "the ford meadow" }}
  }}
}}"#,
            p(CROSS),
            p(OAK),
            p(STONE),
            p(HEDGE),
            p(FORD)
        ),
    );
    let at = |a: [f64; 3], dx: f64, dz: f64| [a[0] + dx, a[1], a[2] + dz];
    for (name, at, home) in [
        ("Mother Agnet", at(CROSS, -2.0, 1.0), "westend.vell"),
        ("Aldous Penn", at(CROSS, -3.0, 2.0), "westend.penn"),
        ("Fenwick Marsh", at(CROSS, 2.0, 1.0), "westend.marsh"),
        ("Kit Fenn", at(CROSS, 3.0, -1.0), "westend.fenn"),
        ("Pell Wainer", at(CROSS, 4.0, -1.5), "westend.wainer"),
        ("Edric Holm", at(CROSS, 5.0, -1.0), "westend.holm"),
        ("Ostrow", at(CROSS, -4.0, -2.0), "yard.farmhouse"),
        ("Garr Holm", at(CROSS, -5.0, -1.0), "westend.holm"),
        ("Merrit Penn", MERRIT, "westend.penn"),
        ("Imke Dunmore", at(FORD, -3.0, -4.0), "halfbell.bunks"),
        ("Pim Hale", at(FORD, -1.0, -5.0), "halfbell.stable"),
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
    if confessed || righted {
        t.app.world.insert_resource(crate::revenant::Revenant {
            confessed_h: if confessed { 10.0 } else { -1.0 },
            righted_h: if righted { 12.0 } else { -1.0 },
            ..Default::default()
        });
    }
    t.app.update_n(20);
    t
}

const WALKERS: [&str; 8] = [
    "Mother Agnet",
    "Aldous Penn",
    "Fenwick Marsh",
    "Kit Fenn",
    "Pell Wainer",
    "Edric Holm",
    "Ostrow",
    "Garr Holm",
];

fn bd(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.bounds", args).unwrap()
}

fn feet(app: &mut App, who: Entity, at: [f64; 3]) {
    crate::quest_world::put_feet(&mut app.world, who, DVec3::new(at[0], at[1], at[2]));
}

/// The walkers at `at` (the test has no NPC AI to walk them), and the player with them.
fn walk_to(app: &mut App, player: Entity, at: [f64; 3]) {
    for (i, who) in WALKERS.iter().enumerate() {
        let e = crate::story::named(&mut app.world, who).unwrap();
        let a = (i as f64) * 0.8;
        feet(app, e, [at[0] + 2.0 * a.cos(), 0.0, at[2] + 2.0 * a.sin()]);
    }
    feet(app, player, [at[0] + 3.0, 0.0, at[2] + 1.0]);
}

fn talk_through(app: &mut App, node: &str, owner: &str) -> Vec<String> {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/bounds.yarn", "node": node, "owner": owner}),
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

/// The talk a station started: its lines so far (it waits at its options).
fn station_talk(app: &mut App) -> Vec<String> {
    lines_until_done(app, 400)
}

/// Asked the day before, the newcomer walks every station. At the cross the keeper orders the
/// walk; at the oak the gospel is read and the boys switched. At the long field's stone the
/// eldest bumps the newcomer, then sees the stone has crept nine feet into Ostrow's barley:
/// the player knows from R69 that Hob Brisk moved it and says so, the stone goes back by the
/// thorn under the curse, and Ostrow thanks them. At the new hedge across the old way the
/// reeve says leave it; the player has it thrown down. At the ford Halfbell's walk claims the
/// meadow; the player has the crosses lowered and the gospel read together. Bread and ale at
/// the cross: the bounds walked.
#[test]
fn the_newcomer_walks_the_bounds_names_who_moved_the_stone_and_throws_down_the_hedge() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = bounds_town(true, false);
    let _m = stand_in_arms(&mut app, 10, json!([]));
    // The day before: the keeper asks.
    go_to(&mut app, DAY - 1, 10.0);
    feet(&mut app, player, [CROSS[0] + 1.0, 0.0, CROSS[2]]);
    let lines = talk_through(&mut app, "BdAsks", "Mother Agnet");
    assert!(
        has(&lines, "On Rogation Monday we walk the bounds."),
        "{lines:?}"
    );
    let lines = choose(&mut app, "I'll walk with you.", None);
    assert!(
        has(&lines, "Then be at the market cross at 8 in the morning."),
        "{lines:?}"
    );
    app.update_n(3);
    assert_eq!(fact(&app, "bd_asked"), true);
    assert_eq!(stage(&mut app, "beating_the_bounds"), "asked");
    // The cross at eight.
    walk_to(&mut app, player, CROSS);
    go_to(&mut app, DAY, 8.02);
    let barks = said_for(&mut app, 400);
    assert!(
        heard_say(&barks, "Mother Agnet", "Bells first, then the banners"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Fenwick Marsh", "Mind where we stop, lads."),
        "{barks:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "beating_the_bounds"), "walk");
    // The oak at nine: the gospel, the switches, the halfpence.
    walk_to(&mut app, player, OAK);
    go_to(&mut app, DAY, 9.02);
    let barks = said_for(&mut app, 800);
    assert!(
        heard_say(&barks, "Mother Agnet", "He causeth the grass to grow"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Kit Fenn", "Ow! I'll remember it!"),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Fenwick Marsh", "There. A halfpenny each"),
        "{barks:?}"
    );
    // The long field's stone at ten: bumped, and the stone crept.
    walk_to(&mut app, player, STONE);
    go_to(&mut app, DAY, 10.02);
    let lines = station_talk(&mut app);
    assert!(has(&lines, "This is the long field's stone"), "{lines:?}");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_moved_stone"), "wrong");
    let lines = choose(&mut app, "Bump me, then.", None);
    assert!(has(&lines, "Ha! Up you go, and down."), "{lines:?}");
    assert!(
        has(&lines, "Wait. That's wrong. It stood by the thorn"),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.ends_with("It's crept 9 feet into Ostrow's barley.")),
        "{lines:?}"
    );
    choose(&mut app, "Hob Brisk moved it.", None);
    let lines = all_lines(&mut app);
    assert!(has(&lines, "Hob Brisk? A foot a spring"), "{lines:?}");
    let barks = said_for(&mut app, 800);
    assert!(
        heard_say(&barks, "Mother Agnet", "Cursed be he that removeth"),
        "{barks:?}"
    );
    assert!(heard_say(&barks, "Fenwick Marsh", "Amen."), "{barks:?}");
    assert!(
        heard_say(&barks, "Ostrow", "9 feet of my barley back."),
        "{barks:?}"
    );
    let st = bd(&mut app, json!({}));
    assert_eq!(st["bumped"], "you", "{st}");
    assert_eq!(st["stone"], "set_back", "{st}");
    assert_eq!(st["stone_told"], true, "{st}");
    app.update_n(3);
    assert_eq!(quest(&mut app, "the_moved_stone")["state"], "completed");
    // The hedge at eleven.
    walk_to(&mut app, player, HEDGE);
    go_to(&mut app, DAY, 11.02);
    let barks = said_for(&mut app, 500);
    assert!(
        heard_say(&barks, "Fenwick Marsh", "That hedge wasn't here"),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "That's Merrit Penn's, for the sheep."
        ),
        "{barks:?}"
    );
    let lines = station_talk(&mut app);
    assert!(has(&lines, "The reeve says leave it"), "{lines:?}");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_hedge_on_the_common"), "seen");
    choose(&mut app, "The way's the way.", None);
    let lines = all_lines(&mut app);
    assert!(has(&lines, "That's the Valley talking!"), "{lines:?}");
    let barks = said_for(&mut app, 300);
    assert!(heard_say(&barks, "Kit Fenn", "Down it comes!"), "{barks:?}");
    app.update_n(3);
    assert_eq!(fact(&app, "bd_hedge"), "down");
    assert_eq!(
        quest(&mut app, "the_hedge_on_the_common")["state"],
        "completed"
    );
    // The ford at noon: Halfbell's walk.
    walk_to(&mut app, player, FORD);
    go_to(&mut app, DAY, 12.02);
    let barks = said_for(&mut app, 500);
    assert!(
        heard_say(
            &barks,
            "Imke Dunmore",
            "This side of the water's Halfbell's"
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(&barks, "Fenwick Marsh", "It's the Valley's to the far bank"),
        "{barks:?}"
    );
    let lines = station_talk(&mut app);
    assert!(has(&lines, "Two walks and one meadow."), "{lines:?}");
    let options = options_shown(&mut app);
    assert!(
        !options
            .iter()
            .any(|o| o.starts_with("The constable's here.")),
        "not the constable: {options:?}"
    );
    choose(&mut app, "Lower the cross.", Some(true));
    let lines = all_lines(&mut app);
    assert!(has(&lines, "Imke Dunmore's lowering theirs."), "{lines:?}");
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Mother Agnet", "A foot each on the stone"),
        "{barks:?}"
    );
    assert_eq!(bd(&mut app, json!({}))["ford"], "shared");
    // Home to the cross at one: bread and ale.
    walk_to(&mut app, player, CROSS);
    go_to(&mut app, DAY, 13.02);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Mother Agnet", "Bread and ale"),
        "{barks:?}"
    );
    let st = bd(&mut app, json!({}));
    assert_eq!(st["ended"], true, "{st}");
    assert_eq!(st["walked"], true, "{st}");
    assert_eq!(st["kept"].as_array().unwrap().len(), 6, "{st}");
    app.update_n(3);
    assert_eq!(fact(&app, "bd_walked"), "yes");
    assert_eq!(quest(&mut app, "beating_the_bounds")["state"], "completed");
}

/// Nobody asked the player, and the player slept through Rogation Monday far from the walk:
/// the day after, every station has passed without them. The eldest saw the stone had crept
/// and the walkers set it back; the hedge stood on the reeve's word; the two walks came to
/// blows at the ford. The bounds were beaten, not by the player; no quest started.
#[test]
fn a_walk_slept_through_passes_by_the_stone_set_back_and_the_hedge_left() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = bounds_town(false, false);
    feet(&mut app, player, [-300.0, 0.0, -300.0]);
    go_to(&mut app, DAY + 1, 9.0);
    app.update_n(5);
    let st = bd(&mut app, json!({}));
    assert_eq!(st["ended"], true, "{st}");
    assert_eq!(st["walked"], false, "{st}");
    assert_eq!(st["reached"].as_array().unwrap().len(), 6, "{st}");
    assert_eq!(st["kept"], json!([]), "{st}");
    assert_eq!(st["stone"], "set_back", "{st}");
    assert_eq!(st["stone_told"], false, "{st}");
    assert_eq!(st["hedge"], "left", "{st}");
    assert_eq!(st["ford"], "fought", "{st}");
    assert_eq!(fact(&app, "bd_walked"), "no");
    assert_eq!(stage(&mut app, "beating_the_bounds"), "inactive");
    assert_eq!(stage(&mut app, "the_moved_stone"), "inactive");
    let notes = st["notes"].to_string();
    assert!(
        notes.contains("Fenwick Marsh saw the long field's stone had crept 9 feet"),
        "{notes}"
    );
}

/// The stone was set right after R69, so it stands true. The player pays a boy a chit to
/// take the bump, misses the oak, goes to Merrit Penn about the hedge and talks them into
/// taking it up, and at the ford has the eldest say where the bound ran. Five stations of six
/// still walks the bounds. A save and a load in the middle keep it all.
#[test]
fn a_bump_paid_for_the_hedge_maker_talked_round_and_the_old_mans_word_at_the_ford() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = bounds_town(false, true);
    let m = stand_in_arms(&mut app, 10, json!([]));
    go_to(&mut app, DAY - 1, 10.0);
    bd(&mut app, json!({"act": "ask"}));
    walk_to(&mut app, player, CROSS);
    go_to(&mut app, DAY, 8.02);
    said_for(&mut app, 300);
    // The oak without the player.
    walk_to(&mut app, player, OAK);
    feet(&mut app, player, [-200.0, 0.0, 200.0]);
    go_to(&mut app, DAY, 9.02);
    let barks = said_for(&mut app, 300);
    assert!(
        !heard_say(&barks, "Mother Agnet", "He causeth"),
        "too far: {barks:?}"
    );
    // The stone stands true.
    walk_to(&mut app, player, STONE);
    go_to(&mut app, DAY, 10.02);
    let lines = station_talk(&mut app);
    assert!(has(&lines, "This is the long field's stone"), "{lines:?}");
    let lines = choose(&mut app, "Here's a chit.", None);
    assert!(has(&lines, "Kit Fenn! Here, earn a chit."), "{lines:?}");
    assert!(has(&lines, "And it stands where it stood"), "{lines:?}");
    let paid = m.lock().unwrap()["paid"].clone();
    assert_eq!(paid[0]["to"], "Kit Fenn", "{paid}");
    assert_eq!(m.lock().unwrap()["chits"], 9);
    let st = bd(&mut app, json!({}));
    assert_eq!(st["bumped"], "paid", "{st}");
    assert_eq!(st["stone"], "true", "{st}");
    // A save and a load.
    let saved = crate::quest_play::save_state(&app.world);
    crate::quest_play::load_state(&mut app.world, &saved).unwrap();
    app.update_n(2);
    assert_eq!(bd(&mut app, json!({}))["bumped"], "paid");
    // The hedge: the player will see Merrit Penn.
    walk_to(&mut app, player, HEDGE);
    go_to(&mut app, DAY, 11.02);
    said_for(&mut app, 400);
    station_talk(&mut app);
    let lines = choose(&mut app, "I'll go to Merrit Penn myself", None);
    assert!(has(&lines, "You do that."), "{lines:?}");
    assert_eq!(bd(&mut app, json!({}))["hedge"], "merrit");
    // The ford: the old man's word.
    walk_to(&mut app, player, FORD);
    go_to(&mut app, DAY, 12.02);
    said_for(&mut app, 400);
    station_talk(&mut app);
    let lines = choose(&mut app, "Fenwick Marsh was bumped here", None);
    assert!(
        has(&lines, "The willow on the near bank, Fenwick Marsh says."),
        "{lines:?}"
    );
    assert_eq!(bd(&mut app, json!({}))["ford"], "settled");
    walk_to(&mut app, player, CROSS);
    go_to(&mut app, DAY, 13.02);
    said_for(&mut app, 300);
    let st = bd(&mut app, json!({}));
    assert_eq!(st["kept"].as_array().unwrap().len(), 5, "{st}");
    assert_eq!(st["walked"], true, "five of six: {st}");
    // Merrit Penn, after.
    feet(&mut app, player, [MERRIT[0] + 1.5, 0.0, MERRIT[2]]);
    let lines = talk_through(&mut app, "BdMerrit", "Merrit Penn");
    assert!(has(&lines, "My hedge. Twenty sheep"), "{lines:?}");
    let lines = choose(&mut app, "It's across the bounds' way", Some(true));
    assert!(
        has(&lines, "...Fine. It'll be up by Rest day."),
        "{lines:?}"
    );
    app.update_n(3);
    assert_eq!(fact(&app, "bd_hedge"), "taken");
    assert_eq!(
        quest(&mut app, "the_hedge_on_the_common")["state"],
        "completed"
    );
    assert_eq!(quest(&mut app, "beating_the_bounds")["state"], "completed");
}

/// At the ford the player pushes Halfbell's walk back over the water (word goes round) or
/// takes a bloody nose; the constable's peace is only for the constable; a choice is made
/// once.
#[test]
fn a_push_at_the_ford_and_the_constables_peace() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = bounds_town(false, false);
    go_to(&mut app, DAY, 7.0);
    let r = bd(
        &mut app,
        json!({"act": "ford", "how": "push", "pass": true}),
    );
    assert_eq!(r["ok"], false, "not met yet: {r}");
    bd(&mut app, json!({"act": "quiet", "quiet": true}));
    walk_to(&mut app, player, FORD);
    for _ in 0..5 {
        bd(&mut app, json!({"act": "reach"}));
    }
    let st = bd(&mut app, json!({}));
    assert_eq!(st["reached"].as_array().unwrap().len(), 5, "{st}");
    assert_eq!(st["ford"], "", "{st}");
    let r = bd(&mut app, json!({"act": "ford", "how": "constable"}));
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(r["why"], "You're not the constable.");
    let r = bd(
        &mut app,
        json!({"act": "ford", "how": "push", "pass": true}),
    );
    assert_eq!(r["ford"], "ours", "{r}");
    let word = call_api(&mut app.world, "story.rumour", json!({})).unwrap();
    assert!(word.to_string().contains("bounds_ford_fight"), "{word}");
    let r = bd(
        &mut app,
        json!({"act": "ford", "how": "push", "pass": false}),
    );
    assert_eq!(r["ok"], false, "once: {r}");
    let r = bd(&mut app, json!({"act": "hedge", "how": "down"}));
    assert_eq!(r["ok"], false, "the hedge was argued already: {r}");
}
