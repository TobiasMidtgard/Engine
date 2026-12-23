//! Round 71: the shrine ale, the parish's ale on the green for its church's roof
//! (shrine_ale.rs).

use super::arms::stand_in_arms;
use super::offices::{fact, go_to, offices_town};
use super::*;

/// The green (the trestles and the bower), the woodline, Halfbell's common.
const GREEN: [f64; 3] = [-60.0, 0.0, 60.0];
const WOOD: [f64; 3] = [-200.0, 0.0, 0.0];
const COMMON: [f64; 3] = [300.0, 0.0, 300.0];

/// The ale's day (Rest day in the Valley), its asking from three days before.
const DAY: i64 = 4;

/// The Valley's shrine ale on the test's own places, its people where the story wants them.
fn ale_town() -> LawTown {
    let mut t = offices_town();
    t._folder.write(
        "dialogue/shared/shrine_ale.yarn",
        include_str!("../../../../assets/rpg/scripts/dialogue/shared/shrine_ale.yarn"),
    );
    for (path, text) in [
        (
            "quests/the_shrine_ale.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_shrine_ale.quest"),
        ),
        (
            "quests/king_of_the_ale.quest",
            include_str!("../../../../assets/rpg/scripts/quests/king_of_the_ale.quest"),
        ),
        (
            "quests/the_butts_and_the_ring.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_butts_and_the_ring.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    t._folder.write(
        "places/shrine_ale.places",
        &format!(
            r#"{{
  "places": [
    {{ "id": "sa.green", "name": "the green", "kind": "green", "at": [{}, {}, {}], "radius": 12 }},
    {{ "id": "sa.shrine", "name": "the shrine", "kind": "shrine", "at": [-66, 0, 64], "radius": 2 }},
    {{ "id": "sa.wood", "name": "the woodline", "kind": "wood", "at": [{}, {}, {}], "radius": 20 }},
    {{ "id": "sa.butts", "name": "the butts", "kind": "butts", "at": [-78, 0, 70], "radius": 3 }},
    {{ "id": "sa.common", "name": "Halfbell's common", "kind": "common", "at": [{}, {}, {}], "radius": 20 }}
  ],
  "shrine_ale": {{
    "wardens": ["Mother Agnet", "Orm Saddler"], "at": "sa.green", "shrine": "sa.shrine",
    "boughs": "sa.wood", "day": {DAY}, "open_h": 11, "close_h": 19, "ask_days": 3,
    "houses": [
      {{ "who": "Garr Holm", "gives": "malt" }}, {{ "who": "Wenna Kell", "gives": "malt" }},
      {{ "who": "Corin Wainer", "gives": "penny" }}, {{ "who": "Harl Brand", "gives": "penny" }},
      {{ "who": "Gerda Lowe", "gives": "nothing" }}, {{ "who": "Imke Dunmore", "gives": "more" }}
    ],
    "malt_quarts": 10, "base_quarts": 12, "price": 1, "sell_h": 4, "roof": 40,
    "king": {{ "at_h": 12, "instead": "Tam Kell", "box": 6 }},
    "gather": {{
      "at": "sa.common", "teller": "Pim Hale",
      "givers": [{{ "who": "Pim Hale", "gives": 3 }}, {{ "who": "Corran Pike", "gives": 2 }},
                 {{ "who": "Maddy Croft", "gives": 2 }}]
    }},
    "butts": {{ "keeper": "Tam Kell", "rival": "Tam Kell", "at": "sa.butts", "h": 14, "fee": 1, "prize": 5 }},
    "ring": {{ "keeper": "Ostrow", "rival": "Brannoc Tull", "at": "sa.green", "h": 15, "fee": 1, "prize": 8 }},
    "football": {{ "who": ["Kit Fenn", "Pell Wainer", "Edric Holm"], "h": 16, "spill": 8, "wait_h": 0.5 }}
  }}
}}"#,
            GREEN[0], GREEN[1], GREEN[2], WOOD[0], WOOD[1], WOOD[2], COMMON[0], COMMON[1], COMMON[2]
        ),
    );
    let at = |a: [f64; 3], dx: f64, dz: f64| [a[0] + dx, a[1], a[2] + dz];
    for (name, at, home) in [
        ("Mother Agnet", at(GREEN, -4.0, 2.0), "westend.agnet"),
        ("Orm Saddler", at(GREEN, -6.0, 2.0), "westend.saddler"),
        ("Garr Holm", at(GREEN, 20.0, 0.0), "westend.holm"),
        ("Wenna Kell", at(GREEN, 22.0, 4.0), "tavern.rooms"),
        ("Corin Wainer", at(GREEN, 24.0, 8.0), "westend.wainer"),
        ("Harl Brand", at(GREEN, 26.0, 12.0), "westend.brand"),
        ("Gerda Lowe", at(GREEN, 28.0, 16.0), "westend.lowe"),
        ("Imke Dunmore", at(COMMON, -6.0, 0.0), "halfbell.inn"),
        ("Pim Hale", at(COMMON, 2.0, 0.0), "halfbell.hale"),
        ("Corran Pike", at(COMMON, 4.0, 2.0), "halfbell.lockup"),
        ("Maddy Croft", at(COMMON, 6.0, 4.0), "halfbell.bunks"),
        ("Tam Kell", at(GREEN, -10.0, 6.0), "tavern.rooms"),
        ("Ostrow", at(GREEN, 2.0, -2.0), "yard.farmhouse"),
        ("Brannoc Tull", at(GREEN, 4.0, -2.0), "westend.tull"),
        ("Kit Fenn", at(GREEN, 8.0, 8.0), "westend.fenn"),
        ("Pell Wainer", at(GREEN, 9.0, 9.0), "westend.wainer"),
        ("Edric Holm", at(GREEN, 10.0, 8.0), "westend.holm"),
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
    t.app.update_n(20);
    t
}

fn ale(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.shrine_ale", args).unwrap()
}

fn feet(app: &mut App, who: Entity, at: [f64; 3]) {
    crate::quest_world::put_feet(&mut app.world, who, DVec3::new(at[0], at[1], at[2]));
}

fn talk(app: &mut App, node: &str, owner: &str) {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/shrine_ale.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

fn talk_through(app: &mut App, node: &str, owner: &str) -> Vec<String> {
    talk(app, node, owner);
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

/// The chits the RPG hands the player, kept with stand_in_arms' chits.
fn chits_given(app: &mut App, m: &Arc<std::sync::Mutex<Value>>) {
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

/// Every house asked (two measures of malt, five pence, Gerda Lowe's no), the boughs cut at
/// the woodline and the bower up.
fn gather_all(app: &mut App, player: Entity) {
    go_to(app, DAY - 2, 9.0);
    app.update_n(3);
    assert_eq!(stage(app, "the_shrine_ale"), "gather");
    let lines = talk_through(app, "SaAsks", "Mother Agnet");
    assert!(
        has(&lines, "The shrine's roof lets the rain in on the altar."),
        "{lines:?}"
    );
    assert!(has(&lines, "Go round the houses for us"), "{lines:?}");
    for (who, start) in [
        ("Garr Holm", "For the roof? Take a measure of malt"),
        ("Wenna Kell", "For the roof? Take a measure of malt"),
        ("Corin Wainer", "A penny. There."),
        ("Harl Brand", "A penny. There."),
        (
            "Gerda Lowe",
            "The shrine's roof never kept the rain off mine.",
        ),
        ("Imke Dunmore", "Three pence."),
    ] {
        let lines = talk_through(app, "SaHouse", who);
        assert!(has(&lines, start), "{who}: {lines:?}");
    }
    let st = ale(app, json!({}));
    assert_eq!(st["asked"].as_array().unwrap().len(), 6, "{st}");
    assert_eq!(st["refused"], json!(["Gerda Lowe"]), "{st}");
    assert_eq!(st["malt"], 2, "{st}");
    assert_eq!(st["pence"], 5, "{st}");
    let r = ale(app, json!({"act": "ask", "who": "Garr Holm"}));
    assert_eq!(r["ok"], false, "asked once: {r}");
    // The boughs: cut at the woodline, brought to the warden.
    let r = ale(app, json!({"act": "boughs"}));
    assert_eq!(r["ok"], false, "none cut yet: {r}");
    feet(app, player, [WOOD[0] + 6.0, 0.0, WOOD[2]]);
    app.update_n(3);
    assert_eq!(ale(app, json!({}))["boughs_cut"], true);
    feet(app, player, [GREEN[0] + 2.0, 0.0, GREEN[2]]);
    let lines = talk_through(app, "SaBoughs", "Mother Agnet");
    assert!(has(&lines, "Beech and hazel"), "{lines:?}");
    assert_eq!(fact(app, "sa_bower"), true);
    assert_eq!(fact(app, "sa_asked"), 6);
}

/// The wardens of the shrine go round for the ale: every house asked, the boughs brought and
/// the bower up. On Rest day the ale opens on the green at eleven, a penny a quart. At noon
/// the young name the player King of the ale, and the King carries the box round Halfbell
/// and hands in every chit of it. A penny at the butts against Tam Kell, a penny to wrestle
/// Brannoc Tull for the ram; the young start kicking a bladder by the trestles at four and
/// the player sends it off the green. At seven the wardens count 46 chits: the roof is paid
/// for.
#[test]
fn the_houses_asked_the_bower_up_the_king_hands_in_the_box_and_the_roof_is_mended() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = ale_town();
    let m = stand_in_arms(&mut app, 30, json!([]));
    chits_given(&mut app, &m);
    gather_all(&mut app, player);
    // Rest day: the ale opens at eleven.
    go_to(&mut app, DAY, 11.05);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Mother Agnet", "The shrine ale's open!"),
        "{barks:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_shrine_ale"), "day");
    assert_eq!(stage(&mut app, "the_butts_and_the_ring"), "games");
    let st = ale(&mut app, json!({}));
    assert_eq!(st["left"], 32, "twelve and ten a measure of malt: {st}");
    let lines = talk_through(&mut app, "SaQuart", "Mother Agnet");
    assert!(has(&lines, "A penny for the roof."), "{lines:?}");
    assert_eq!(chits(&m), 29);
    // Noon: the King of the ale.
    go_to(&mut app, DAY, 12.05);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Mother Agnet", "The young ones name"),
        "{barks:?}"
    );
    assert_eq!(fact(&app, "sa_king"), "you");
    app.update_n(3);
    assert_eq!(stage(&mut app, "king_of_the_ale"), "crowned");
    let lines = talk_through(&mut app, "SaKingAsk", "Mother Agnet");
    assert!(
        has(&lines, "Take it down to Halfbell. 3 there will put in"),
        "{lines:?}"
    );
    // The box round Halfbell.
    feet(&mut app, player, COMMON);
    for (who, n) in [("Pim Hale", 3), ("Corran Pike", 2), ("Maddy Croft", 2)] {
        let lines = talk_through(&mut app, "SaBox", who);
        assert!(
            has(&lines, &format!("{n} chits for the roof.")),
            "{who}: {lines:?}"
        );
    }
    let r = ale(&mut app, json!({"act": "box", "who": "Pim Hale"}));
    assert_eq!(r["ok"], false, "given once: {r}");
    assert_eq!(fact(&app, "sa_box"), 7);
    assert_eq!(chits(&m), 36);
    feet(&mut app, player, [GREEN[0] + 2.0, 0.0, GREEN[2]]);
    talk(&mut app, "SaHand", "Mother Agnet");
    let lines = choose(&mut app, "All of it: 7 chits.", None);
    assert!(has(&lines, "Bless them. And you."), "{lines:?}");
    assert_eq!(chits(&m), 29);
    app.update_n(3);
    assert_eq!(stage(&mut app, "king_of_the_ale"), "completed");
    // The butts at two, the ring at three.
    go_to(&mut app, DAY, 15.05);
    let barks = said_for(&mut app, 600);
    assert!(
        heard_say(&barks, "Tam Kell", "To the butts! A penny a shot"),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Ostrow",
            "The ring! A penny to wrestle, and the ram to whoever throws Brannoc Tull!"
        ),
        "{barks:?}"
    );
    talk(&mut app, "SaButts", "Tam Kell");
    let lines = choose(&mut app, "Three arrows.", Some(true));
    assert!(has(&lines, "Two in the white"), "{lines:?}");
    talk(&mut app, "SaRing", "Ostrow");
    let lines = choose(&mut app, "Take hold.", Some(false));
    assert!(has(&lines, "Flat on your back."), "{lines:?}");
    assert_eq!(
        chits(&m),
        29 - 1 + 5 - 1,
        "two pennies down, the butts' prize up"
    );
    assert_eq!(fact(&app, "sa_butts"), "won");
    assert_eq!(fact(&app, "sa_ring"), "lost");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_butts_and_the_ring"), "completed");
    // Football at four: sent off the green.
    go_to(&mut app, DAY, 16.05);
    let barks = said_for(&mut app, 300);
    assert!(heard_say(&barks, "Kit Fenn", "Football!"), "{barks:?}");
    assert_eq!(fact(&app, "sa_football"), "kicking");
    talk(&mut app, "SaFootballStop", "Kit Fenn");
    let lines = choose(&mut app, "Kick it once more", Some(true));
    assert!(
        has(&lines, "All right! All right. The lane, then."),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "sa_football"), "stopped");
    // The count at seven.
    go_to(&mut app, DAY, 19.05);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Mother Agnet", "46 chits. The roof's paid for"),
        "{barks:?}"
    );
    let st = ale(&mut app, json!({}));
    assert_eq!(st["takings"], 32, "every quart sold: {st}");
    assert_eq!(st["spilled"], 0, "{st}");
    assert_eq!(
        st["total"], 46,
        "5 pence, 32 quarts, 2 fees, the box's 7: {st}"
    );
    assert_eq!(st["roof"], "mended", "{st}");
    assert_eq!(st["short_known"], false, "{st}");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_shrine_ale"), "completed");
}

/// The King keeps back four of the box's seven. At the count Pim Hale, who watched Halfbell
/// put in every penny, says what went in; the wardens and Pim think the worse of them and
/// word goes round. A save before the count keeps the box as it was.
#[test]
fn a_king_who_keeps_back_half_the_box_is_found_out_at_the_count() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = ale_town();
    let m = stand_in_arms(&mut app, 30, json!([]));
    chits_given(&mut app, &m);
    gather_all(&mut app, player);
    go_to(&mut app, DAY, 12.05);
    assert_eq!(fact(&app, "sa_king"), "you");
    for who in ["Pim Hale", "Corran Pike", "Maddy Croft"] {
        let r = ale(&mut app, json!({"act": "box", "who": who}));
        assert_eq!(r["ok"], true, "{who}: {r}");
    }
    assert_eq!(chits(&m), 37);
    talk(&mut app, "SaHand", "Mother Agnet");
    let lines = choose(&mut app, "3 chits. Halfbell was thin this year.", None);
    assert!(has(&lines, "Thin? Well."), "{lines:?}");
    assert_eq!(chits(&m), 34, "four kept back");
    app.update_n(3);
    assert_eq!(stage(&mut app, "king_of_the_ale"), "failed");
    // A save keeps it.
    let saved = crate::quest_play::save_state(&app.world);
    app.world
        .insert_resource(crate::shrine_ale::ShrineAle::default());
    crate::quest_play::load_state(&mut app.world, &saved).unwrap();
    let st = ale(&mut app, json!({}));
    assert_eq!(st["box"], 7, "{st}");
    assert_eq!(st["handed"], "short", "{st}");
    assert_eq!(st["kept"], 4, "{st}");
    assert_eq!(st["king"], "you", "{st}");
    assert_eq!(st["opened"], true, "{st}");
    // The count: Pim Hale says what went in.
    go_to(&mut app, DAY, 19.05);
    let barks = said_for(&mut app, 600);
    assert!(
        heard_say(&barks, "Mother Agnet", "40 chits. The roof's paid for"),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Pim Hale",
            "Halfbell put 7 in that box. I watched every one of them go in."
        ),
        "{barks:?}"
    );
    let st = ale(&mut app, json!({}));
    assert_eq!(st["short_known"], true, "{st}");
    assert_eq!(st["total"], 40, "5 pence, 32 quarts, the box's 3: {st}");
    assert!(
        app.world
            .resource::<crate::rumour::Rumours>()
            .rumours
            .iter()
            .any(|r| r.kind == "shrine_box_short"),
        "word goes round"
    );
}

/// Only the two malt houses asked and no bower: Tam Kell is King of the ale, and Tam's box
/// brings six. Nobody stops the football; half an hour on the trestle goes over and eight
/// quarts with it. The count comes to 30 chits, half a roof.
#[test]
fn nothing_much_gathered_tam_kell_is_king_the_football_spills_the_ale_and_half_a_roof() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = ale_town();
    let m = stand_in_arms(&mut app, 30, json!([]));
    chits_given(&mut app, &m);
    go_to(&mut app, DAY - 1, 9.0);
    for who in ["Garr Holm", "Wenna Kell"] {
        let r = ale(&mut app, json!({"act": "ask", "who": who}));
        assert_eq!(r["gives"], "malt", "{who}: {r}");
    }
    feet(&mut app, player, [GREEN[0] + 2.0, 0.0, GREEN[2]]);
    go_to(&mut app, DAY, 12.05);
    let barks = said_for(&mut app, 600);
    assert!(
        heard_say(
            &barks,
            "Mother Agnet",
            "Tam Kell is King of the ale this year!"
        ),
        "{barks:?}"
    );
    assert_eq!(fact(&app, "sa_king"), "Tam Kell");
    app.update_n(3);
    assert_eq!(stage(&mut app, "king_of_the_ale"), "inactive");
    let r = ale(&mut app, json!({"act": "box", "who": "Pim Hale"}));
    assert_eq!(r["ok"], false, "not the player's box: {r}");
    // The football, left alone.
    go_to(&mut app, DAY, 16.05);
    assert_eq!(fact(&app, "sa_football"), "kicking");
    go_to(&mut app, DAY, 16.6);
    let barks = said_for(&mut app, 600);
    assert!(
        heard_say(&barks, "Mother Agnet", "The trestle! 8 quarts in the grass"),
        "{barks:?}"
    );
    let st = ale(&mut app, json!({}));
    assert_eq!(st["football"], "over", "{st}");
    assert_eq!(st["spilled"], 8, "{st}");
    go_to(&mut app, DAY, 19.05);
    let barks = said_for(&mut app, 300);
    assert!(
        heard_say(&barks, "Mother Agnet", "30 chits. Half a roof."),
        "{barks:?}"
    );
    let st = ale(&mut app, json!({}));
    assert_eq!(st["takings"], 24, "{st}");
    assert_eq!(st["total"], 30, "24 quarts and Tam's box: {st}");
    assert_eq!(st["roof"], "half", "{st}");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_shrine_ale"), "failed");
}

/// The constable is obeyed: the young take the football down the lane without a word more.
/// Joining in instead puts the trestle over.
#[test]
fn the_constable_stops_the_football_and_a_kick_from_the_player_spills_it() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = ale_town();
    let m = stand_in_arms(&mut app, 30, json!([]));
    chits_given(&mut app, &m);
    feet(&mut app, player, [GREEN[0] + 2.0, 0.0, GREEN[2]]);
    go_to(&mut app, DAY, 16.05);
    assert_eq!(fact(&app, "sa_football"), "kicking");
    app.world
        .get_resource_or_insert_with(crate::constable::Constable::default)
        .office = "serving".into();
    let lines = talk_through(&mut app, "SaFootballStop", "Pell Wainer");
    assert!(has(&lines, "The constable. Right, right."), "{lines:?}");
    assert_eq!(fact(&app, "sa_football"), "stopped");
    // Another year, nobody stops it: the player kicks it back.
    let fresh = crate::shrine_ale::ShrineAle {
        opened: true,
        football: "kicking".into(),
        sold_h: crate::quest_world::game_hours(&app.world),
        ..Default::default()
    };
    crate::shrine_ale::restore(&mut app.world, fresh);
    talk_through(&mut app, "SaFootballJoin", "Kit Fenn");
    let lines = all_lines(&mut app);
    assert!(has(&lines, "Ha! Here it comes!"), "{lines:?}");
    let st = ale(&mut app, json!({}));
    assert_eq!(st["football"], "joined", "{st}");
    assert_eq!(st["spilled"], 8, "{st}");
}
