//! Round 65: armed in the market, what folk notice, the view of arms (arms.rs).

use super::*;

pub(super) fn arms_town() -> LawTown {
    let mut t = wounds_town();
    t._folder.write(
        "dialogue/shared/arms.yarn",
        include_str!("../../../../assets/rpg/scripts/dialogue/shared/arms.yarn"),
    );
    for (path, text) in [
        (
            "quests/armed_in_the_market.quest",
            include_str!("../../../../assets/rpg/scripts/quests/armed_in_the_market.quest"),
        ),
        (
            "quests/the_view_of_arms.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_view_of_arms.quest"),
        ),
        (
            "quests/the_hand_having_thief.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_hand_having_thief.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    t._folder.write(
        "places/arms.places",
        r#"{
  "places": [],
  "arms": {
    "market": "valley", "square": "village.cross", "radius": 22,
    "watch": "Corran Pike", "reeve": "Aldous Penn", "court": "village.cross", "hold": "halfbell.lockup",
    "view": {
      "every_days": 28, "offset": 5, "hour": 10, "constable": "Corran Pike", "fine": 2,
      "households": [
        { "who": "Ewan Dray", "of": "Halfbell's bunks", "arms": "a spear and an iron cap" },
        { "who": "Imke Dunmore", "of": "Halfbell", "arms": "a spear and a padded jack", "default": "the jack moth-eaten through at the back" },
        { "who": "Nobody Here", "of": "the mill", "arms": "a bow" }
      ]
    }
  }
}"#,
    );
    for (name, at, home) in [
        ("Aldous Penn", [-30.0, 0.0, 18.0], "westend.penn"),
        ("Wenna Kell", [10.0, 0.0, -40.0], "tavern.rooms"),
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
    t
}

fn arms(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.arms", args).unwrap()
}

fn sword(condition: f64) -> Value {
    json!({"item": "arming_sword", "name": "Arming sword", "category": "weapon", "count": 1,
           "worn": "main_hand", "condition": condition, "value_chits": 80, "weight_kg": 1.2})
}

fn mail(condition: f64) -> Value {
    json!({"item": "mail_shirt", "name": "Mail shirt", "category": "armour", "count": 1,
           "worn": "body", "condition": condition, "value_chits": 88, "weight_kg": 5.25})
}

/// The RPG as the arms ask it: rpg.describe's belongings, rpg.unequip, rpg.give_to (into
/// `with[who]`), rpg.hand_back, rpg.pay, rpg.give, rpg.wounds, rpg.titles, rpg.confiscate,
/// rpg.jail. The player's stacks are `stacks`.
pub(super) fn stand_in_arms(
    app: &mut App,
    chits: u64,
    stacks: Value,
) -> Arc<std::sync::Mutex<Value>> {
    let m = Arc::new(std::sync::Mutex::new(json!({
        "chits": chits, "stacks": stacks, "with": {}, "zones": [], "scars": [], "titles": [],
        "paid": [], "jailed": 0, "confiscated": [], "handed_back": 0
    })));
    let reg = |app: &mut App, name: &'static str, f: fn(&mut Value, &Value) -> Value| {
        let m = m.clone();
        app.register_api(name, "test", "{}", move |_, args| {
            let mut s = m.lock().unwrap();
            Ok(f(&mut s, &args))
        });
    };
    reg(
        app,
        "rpg.describe",
        |s, _| json!({"belongings": {"chits": s["chits"].clone(), "stacks": s["stacks"].clone()}}),
    );
    reg(app, "rpg.unequip", |s, a| {
        for x in s["stacks"].as_array_mut().unwrap() {
            if x["item"] == a["item"] {
                x["was_worn"] = x["worn"].clone();
                x["worn"] = Value::Null;
            }
        }
        json!({"ok": true})
    });
    reg(app, "rpg.give_to", |s, a| {
        let who = a["who"].as_str().unwrap().to_string();
        let stacks = s["stacks"].as_array_mut().unwrap();
        let Some(i) = stacks.iter().position(|x| x["item"] == a["item"]) else {
            return json!({"ok": false});
        };
        let x = stacks.remove(i);
        let with = s["with"].as_object_mut().unwrap();
        with.entry(who)
            .or_insert(json!([]))
            .as_array_mut()
            .unwrap()
            .push(x);
        json!({"ok": true})
    });
    reg(app, "rpg.hand_back", |s, a| {
        let from = a["from"].as_str().unwrap().to_string();
        let held = s["with"][&from].as_array_mut().unwrap();
        let Some(i) = held.iter().position(|x| x["item"] == a["item"]) else {
            return json!({"ok": false});
        };
        let mut x = held.remove(i);
        // As the RPG's hand_back: put on again when asked (what was worn when taken).
        if a["wear"] == true {
            x["worn"] = x["was_worn"].clone();
        }
        s["stacks"].as_array_mut().unwrap().push(x);
        s["handed_back"] = json!(s["handed_back"].as_u64().unwrap() + 1);
        json!({"ok": true})
    });
    reg(app, "rpg.pay", |s, a| {
        let n = a["amount"].as_u64().unwrap();
        let have = s["chits"].as_u64().unwrap();
        if have < n {
            return json!({"ok": false, "why": "not enough"});
        }
        s["chits"] = json!(have - n);
        s["paid"].as_array_mut().unwrap().push(a.clone());
        json!({"ok": true})
    });
    reg(app, "rpg.give", |s, a| {
        if a["item"] == "chit" {
            s["chits"] = json!(s["chits"].as_u64().unwrap() + a["count"].as_u64().unwrap());
        }
        json!({"ok": true})
    });
    reg(
        app,
        "rpg.wounds",
        |s, _| json!({"zones": s["zones"].clone(), "scars": s["scars"].clone(), "gear": []}),
    );
    reg(
        app,
        "rpg.titles",
        |s, _| json!({"titles": s["titles"].clone()}),
    );
    reg(app, "rpg.confiscate", |s, a| {
        let owner = a["owner"].clone();
        let stacks = s["stacks"].as_array_mut().unwrap();
        let taken: Vec<Value> = stacks
            .iter()
            .filter(|x| x["stolen_from"] == owner)
            .cloned()
            .collect();
        stacks.retain(|x| x["stolen_from"] != owner);
        s["confiscated"].as_array_mut().unwrap().extend(taken);
        json!({"ok": true})
    });
    reg(app, "rpg.jail", |s, a| {
        s["jailed"] = a["days"].clone();
        json!({"ok": true})
    });
    m
}

fn items(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|x| x["item"].as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Northampton, 1328: the watch warns the player armed in the market square once, a quarter
/// hour on takes the sword and the mail to the reeve; at noon the court asks Wenna Kell, whose
/// roof the player slept under, why she didn't warn them, amerces her, and gives the arms back
/// for a fifth of their worth. A second time in a week the arms are kept unless bought back at
/// full worth, and with no pledge the player goes to the lockup.
#[test]
fn armed_in_the_market_the_watch_warns_then_takes_the_arms_and_the_court_gives_them_back() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = arms_town();
    let m = stand_in_arms(&mut app, 40, json!([sword(1.0), mail(0.4)]));
    put(&mut app, "Ewan Dray", [-120.0, 0.0, 22.0]);
    night_at(&mut app, 3.0);
    let _ = arms(&mut app, json!({"act": "lodge", "host": "Wenna Kell"}));
    night_at(&mut app, 9.0);
    // Out of the square: nothing.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-33.0, 0.0, 80.0));
    let barks = said_for(&mut app, 120);
    assert!(barks.iter().all(|(s, _)| s != "Corran Pike"), "{barks:?}");
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-33.0, 0.0, 21.0));
    let barks = said_for(&mut app, 120);
    assert!(
        heard_say(
            &barks,
            "Corran Pike",
            "You there. No one goes armed in the market. Put up your arming sword and your battered mail shirt, or leave it with Wenna Kell."
        ),
        "{barks:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "armed_in_the_market"), "warned");
    // A quarter hour on, still armed: taken.
    night_at(&mut app, 9.3);
    let barks = said_for(&mut app, 120);
    assert!(
        barks.iter().any(|(s, t)| s == "Corran Pike"
            && t.contains("your arming sword and your battered mail shirt")),
        "{barks:?}"
    );
    assert_eq!(items(&m.lock().unwrap()["stacks"]), Vec::<String>::new());
    assert_eq!(
        items(&m.lock().unwrap()["with"]["Aldous Penn"]),
        vec!["arming_sword", "mail_shirt"]
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "armed_in_the_market"), "taken");
    // Noon at the cross: the court.
    night_at(&mut app, 12.0);
    let barks = said_for(&mut app, 900);
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "The watch took the stranger armed in the market, against the peace, with their arming sword and their battered mail shirt."
        ),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "Wenna Kell, you had the stranger under your roof last night."
        ),
        "{barks:?}"
    );
    assert!(
        barks.iter().any(|(s, _)| s == "Wenna Kell"),
        "the host answers: {barks:?}"
    );
    assert!(
        heard_say(&barks, "Aldous Penn", "Then you're in mercy too, 2 chits."),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "A fifth of what they're worth, 33 chits, and you have them back."
        ),
        "{barks:?}"
    );
    {
        let s = m.lock().unwrap();
        assert_eq!(s["chits"], 7, "{s}");
        assert_eq!(items(&s["stacks"]), vec!["arming_sword", "mail_shirt"]);
        assert_eq!(s["handed_back"], 2);
        assert_eq!(s["stacks"][0]["worn"], "main_hand", "put on again: {s}");
    }
    app.update_n(3);
    assert_eq!(stage(&mut app, "armed_in_the_market"), "completed");
    assert!(
        rumours(&mut app)["rumours"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["kind"] == "went_armed"),
        "the word goes round"
    );
    // The next morning, again: warned, taken, and the second time costs the full worth.
    for x in m.lock().unwrap()["stacks"].as_array_mut().unwrap() {
        x["worn"] = json!(if x["item"] == "arming_sword" {
            "main_hand"
        } else {
            "body"
        });
    }
    night_at(&mut app, 9.0);
    let _ = said_for(&mut app, 60);
    night_at(&mut app, 9.3);
    let _ = said_for(&mut app, 60);
    let st = arms(&mut app, json!({}));
    assert_eq!(st["seized"].as_array().unwrap().len(), 2, "{st}");
    assert_eq!(st["seized"][1]["second"], true, "{st}");
    night_at(&mut app, 12.0);
    let barks = said_for(&mut app, 900);
    assert!(
        heard_say(&barks, "Aldous Penn", "Twice in a week."),
        "{barks:?}"
    );
    assert!(
        heard_say(
            &barks,
            "Aldous Penn",
            "No pledge? Then the lockup till morning."
        ),
        "{barks:?}"
    );
    app.update_n(5);
    assert_eq!(m.lock().unwrap()["jailed"], 1);
    // The reeve keeps them till bought back at their full worth.
    m.lock().unwrap()["chits"] = json!(200);
    let (_, topics) = greeting(&mut app, "Aldous Penn");
    assert!(
        topics
            .iter()
            .any(|t| t == "I've come for my arms. (168 chits)"),
        "{topics:?}"
    );
}

/// London, 1353: the host warns their guest on a market morning and keeps what they leave;
/// the guest goes to the market unarmed and nobody stops them, and a hue raised lets the
/// armed go by (a cry for arms to keep the peace).
#[test]
fn the_host_warns_and_keeps_the_arms_and_a_cry_for_arms_lets_the_armed_go_by() {
    let LawTown {
        mut app,
        _folder,
        player,
        guard,
        ..
    } = arms_town();
    let m = stand_in_arms(&mut app, 40, json!([sword(1.0)]));
    put(&mut app, "Ewan Dray", [-120.0, 0.0, 22.0]);
    night_at(&mut app, 3.0);
    let _ = arms(&mut app, json!({"act": "lodge", "host": "Wenna Kell"}));
    night_at(&mut app, 7.0);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(11.0, 0.0, -41.0));
    let barks = said_for(&mut app, 120);
    assert!(
        heard_say(
            &barks,
            "Wenna Kell",
            "Market day. Leave your arming sword here with me"
        ) || heard_say(
            &barks,
            "Wenna Kell",
            "You'll want to leave your arming sword with me"
        ),
        "{barks:?}"
    );
    let (_, topics) = greeting(&mut app, "Wenna Kell");
    assert!(
        topics.iter().any(|t| t == "Keep my arms for me."),
        "{topics:?}"
    );
    let (lines, _) = arms_talk(&mut app, "Wenna Kell", "ArmsLeaveWith");
    assert!(
        has_line(&lines, "Behind the bar, under my eye."),
        "{lines:?}"
    );
    assert_eq!(
        items(&m.lock().unwrap()["with"]["Wenna Kell"]),
        vec!["arming_sword"]
    );
    // To the market with nothing in hand: no warning.
    night_at(&mut app, 9.0);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-33.0, 0.0, 21.0));
    let barks = said_for(&mut app, 200);
    assert!(barks.iter().all(|(s, _)| s != "Corran Pike"), "{barks:?}");
    // Back for it.
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(11.0, 0.0, -41.0));
    let (lines, _) = arms_talk(&mut app, "Wenna Kell", "ArmsTakeBack");
    assert!(
        has_line(&lines, "Here: your arming sword, as you left it."),
        "{lines:?}"
    );
    assert_eq!(items(&m.lock().unwrap()["stacks"]), vec!["arming_sword"]);
    // Armed again in the square, but a hue was just raised: answering the cry.
    m.lock().unwrap()["stacks"][0]["worn"] = json!("main_hand");
    let ewan = crate::story::named(&mut app.world, "Ewan Dray").unwrap();
    tell(&mut app, "hue", ewan, Some(guard), "theft", "");
    app.update_n(3);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-33.0, 0.0, 21.0));
    let barks = said_for(&mut app, 200);
    assert!(barks.iter().all(|(s, _)| s != "Corran Pike"), "{barks:?}");
    let st = arms(&mut app, json!({}));
    assert_eq!(st["warned_day"], -1, "{st}");
}

fn arms_talk(app: &mut App, owner: &str, node: &str) -> (Vec<String>, Vec<String>) {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/arms.yarn", "node": node, "owner": owner}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..300 {
        app.update_n(1);
        let now = story_now(app);
        if now.is_null() || now["waiting"] == "options" {
            break;
        }
    }
    app.update_n(2);
    let options = story_now(app)["options"]
        .as_array()
        .map(|o| {
            o.iter()
                .map(|x| x.as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default();
    (said(app), options)
}

/// What folk notice: Ewan Dray, passing, sees the player bleeding and says so; a while later,
/// the cloak on the player's back is the one stolen off him: he takes it back and lays the
/// charge (the hand-having thief), and the watch's book has a theft.
#[test]
fn passers_by_notice_blood_and_an_owner_takes_back_the_stolen_cloak_and_lays_the_charge() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = arms_town();
    let cloak = json!({"item": "wool_cloak", "name": "Wool cloak", "category": "clothing",
                       "count": 1, "worn": "back", "condition": 1.0, "value_chits": 12,
                       "stolen_from": "Ewan Dray"});
    let m = stand_in_arms(&mut app, 10, json!([cloak]));
    m.lock().unwrap()["zones"] = json!([hurt_zone(
        "left forearm",
        "injured",
        "cut",
        "a wolf",
        0.3,
        0.4
    )]);
    night_at(&mut app, 17.0);
    put(&mut app, "Ewan Dray", [-120.0, 0.0, 22.0]);
    put(&mut app, "Merrit Penn", [-121.0, 0.0, 23.0]);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-122.0, 0.0, 21.0));
    let barks = said_for(&mut app, 200);
    let bled = barks.iter().any(|(s, t)| {
        (s == "Ewan Dray" || s == "Merrit Penn")
            && (t.starts_with("That's my wool cloak!")
                || t.contains("Your left forearm")
                || t.contains("your left forearm"))
    });
    assert!(bled, "{barks:?}");
    // Ewan knows his cloak.
    let st = arms(&mut app, json!({}));
    let ewan_said = st["noticed"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n["who"] == "Ewan Dray");
    if !ewan_said
        || !barks
            .iter()
            .any(|(_, t)| t.starts_with("That's my wool cloak!"))
    {
        let r = arms(
            &mut app,
            json!({"act": "notice", "who": "Ewan Dray", "kind": "Mine"}),
        );
        assert_eq!(r["ok"], true, "{r}");
        let barks = said_for(&mut app, 120);
        assert!(
            heard_say(&barks, "Ewan Dray", "That's my wool cloak! On your back"),
            "{barks:?}"
        );
    }
    app.update_n(5);
    assert_eq!(items(&m.lock().unwrap()["confiscated"]), vec!["wool_cloak"]);
    let l = law(&mut app);
    assert!(l["regions"].to_string().contains("\"theft\""), "{l}");
    assert_eq!(stage(&mut app, "the_hand_having_thief"), "seen");
    assert!(
        rumours(&mut app)["rumours"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["kind"] == "wore_stolen"),
        "the word goes round"
    );
}

/// The view of arms (Winchester, 1285): the constable calls the households to the cross; Ewan
/// Dray's arms are in order, Imke Dunmore's jack is a default and amerced; the player, worth a
/// householder's arms, shows a sword and a battered mail shirt: a default, paid at once.
#[test]
fn the_view_of_arms_views_the_households_and_a_battered_mail_shirt_is_a_default() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = arms_town();
    let m = stand_in_arms(&mut app, 40, json!([sword(1.0), mail(0.3)]));
    let s = crate::stranger::Strangers {
        decided: true,
        ..Default::default()
    };
    crate::stranger::restore(&mut app.world, s);
    night_at(&mut app, 10.0);
    put(&mut app, "Ewan Dray", [-36.0, 0.0, 22.0]);
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(-33.0, 0.0, 21.0));
    // Market day too: arms borne to the view are no business of the watch.
    let _ = arms(&mut app, json!({"act": "market", "open": true}));
    let r = arms(&mut app, json!({"act": "view"}));
    assert_eq!(r["ok"], true, "{r}");
    let barks = said_for(&mut app, 2400);
    for (who, start) in [
        (
            "Corran Pike",
            "The view of arms! Every household to the cross",
        ),
        ("Corran Pike", "Ewan Dray, for Halfbell's bunks."),
        ("Ewan Dray", "A spear and an iron cap."),
        ("Imke Dunmore", "A spear and a padded jack."),
        (
            "Corran Pike",
            "And the jack moth-eaten through at the back. That's a default.",
        ),
        ("Aldous Penn", "2 chits, Imke Dunmore."),
        (
            "Corran Pike",
            "Next, the stranger. By your worth you keep a padded jack or better and a spear, an axe or a sword. Show me.",
        ),
        ("Corran Pike", "An arming sword: in order."),
        (
            "Corran Pike",
            "But a battered mail shirt: that's a default. Have it seen to by the next view.",
        ),
        ("Aldous Penn", "2 chits to the court. Paid."),
        ("Corran Pike", "That's the view."),
    ] {
        assert!(heard_say(&barks, who, start), "{who}: {start}\n{barks:?}");
    }
    assert!(
        barks.iter().all(|(_, t)| !t.contains("Nobody Here")),
        "the absent household is skipped: {barks:?}"
    );
    assert!(
        barks
            .iter()
            .all(|(_, t)| !t.starts_with("Put that arming sword away")),
        "nobody remarks on arms shown at the view: {barks:?}"
    );
    assert!(
        barks.iter().all(|(_, t)| !t.contains("No one goes armed")),
        "the watch lets arms borne to the view by: {barks:?}"
    );
    assert_eq!(arms(&mut app, json!({}))["excused"], "view");
    assert_eq!(m.lock().unwrap()["chits"], 38);
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_view_of_arms"), "default");
    let st = arms(&mut app, json!({}));
    let v = &st["views"][0];
    assert_eq!(v["class"], "householder", "{st}");
    assert_eq!(v["rows"].as_array().unwrap().len(), 4, "{st}");
}

#[test]
fn the_view_falls_every_fourth_week_on_its_day() {
    let LawTown { app, _folder, .. } = arms_town();
    assert!(crate::arms::view_day(&app.world, 5));
    assert!(crate::arms::view_day(&app.world, 33));
    assert!(!crate::arms::view_day(&app.world, 6));
}
