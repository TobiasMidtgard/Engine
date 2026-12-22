//! Round 68: the lights on the barrow, a hill-digger with a head in a bag hunted
//! (necromancer.rs).

use super::arms::stand_in_arms;
use super::offices::{fact, go_to, offices, offices_town};
use super::*;

/// The dig on the barrow, the cross, the hold, the shrine, the shepherd's fold.
const DIG: [f64; 3] = [60.0, 0.0, 60.0];
const COURT: [f64; 3] = [-33.0, 0.0, 21.0];
const HOLD: [f64; 3] = [-31.0, 0.0, 25.0];
const SHRINE: [f64; 3] = [-60.0, 0.0, 80.0];
const FOLD: [f64; 3] = [100.0, 0.0, -20.0];
const DIGGER: &str = "Bennet Crane";

fn necro_town() -> LawTown {
    let mut t = offices_town();
    t._folder.write(
        "dialogue/shared/necromancer.yarn",
        include_str!("../../../../assets/rpg/scripts/dialogue/shared/necromancer.yarn"),
    );
    for (path, text) in [
        (
            "quests/the_lights_on_the_barrow.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_lights_on_the_barrow.quest"),
        ),
        (
            "quests/the_head_in_the_bag.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_head_in_the_bag.quest"),
        ),
        (
            "quests/the_hill_diggers_share.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_hill_diggers_share.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    t._folder.write(
        "places/necromancer.places",
        r#"{
  "places": [],
  "necromancer": {
    "who": "Bennet Crane", "words": "a hill-digger out of the Tollands", "at": "barrows_of_ruthven",
    "reeve": "Aldous Penn", "marshal": "Corran Pike", "keeper": "Mother Agnet",
    "court": "village.cross", "hold": "halfbell.lockup", "dig_from": 23, "dig_to": 3.5,
    "harm_days": 4, "bounty": 20, "share": 30, "trove_fine": 10, "court_h": 12,
    "signs": [
      { "key": "lights", "who": "Corran Pike" },
      { "key": "lodger", "who": "Imke Dunmore" },
      { "key": "grave", "who": "Mother Agnet" },
      { "key": "cockerel", "who": "Mother Agnet" },
      { "key": "dead", "who": "Joss Arn" },
      { "key": "ewe", "who": "Joss Arn" }
    ]
  }
}"#,
    );
    let at = |a: [f64; 3], dx: f64, dz: f64| [a[0] + dx, a[1], a[2] + dz];
    for (name, at, home) in [
        ("Mother Agnet", at(SHRINE, 1.0, 0.0), "westend.shrine"),
        ("Joss Arn", FOLD, "sheepfold"),
        ("Corran Pike", at(COURT, 2.0, 4.0), "halfbell.lockup"),
        ("Imke Dunmore", [200.0, 0.0, -200.0], "halfbell.common"),
        (DIGGER, at(DIG, 1.4, 0.3), "halfbell.common"),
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
    if t.app
        .world
        .get_resource::<Messages<engine_world::Died>>()
        .is_none()
    {
        t.app.add_message::<engine_world::Died>();
    }
    t.app.update_n(20);
    necro(
        &mut t.app,
        json!({"act": "at", "at": DIG, "court": COURT, "hold": HOLD, "shrine": SHRINE}),
    );
    // The view of frankpledge and its offices keep to their own tests.
    t
}

fn necro(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.necromancer", args).unwrap()
}

fn feet(app: &mut App, player: Entity, at: [f64; 3]) {
    crate::quest_world::put_feet(&mut app.world, player, DVec3::new(at[0], at[1], at[2]));
}

fn talk(app: &mut App, node: &str, owner: &str) -> Vec<String> {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/necromancer.yarn", "node": node, "owner": owner}),
    )
    .unwrap();
    lines_until_done(app, 400)
}

fn choose(app: &mut App, options: &[String], text: &str, pass: bool) {
    let i = options
        .iter()
        .position(|o| o == text)
        .unwrap_or_else(|| panic!("no '{text}' in {options:?}"));
    call_api(
        &mut app.world,
        "story.choose",
        json!({"index": i + 1, "pass": pass}),
    )
    .unwrap();
}

/// Whether a quest went through (or ended at) a stage.
fn went(app: &App, quest: &str, stage: &str) -> bool {
    let run = &app.world.resource::<crate::story::QuestBook>().runs[quest];
    run.passed
        .iter()
        .chain(run.active.iter())
        .any(|s| s == stage)
}

fn heard(barks: &[(String, String)], who: &str, start: &str) -> bool {
    barks.iter().any(|(w, t)| w == who && t.starts_with(start))
}

/// The morning after the first night Mother Agnet cries out at the opened grave. The watch saw
/// the lights and the keeper tells of the grave: two signs, and the reeve gives a warrant and a
/// bounty of 20. An hour before midnight the digger is on the barrow with a lantern and speaks
/// first; in the reeve's name, and the persuasion holds: taken. The court sits at the cross at
/// noon: no harm done, so the digger swears and goes free, the book burns and the head goes to
/// the keeper, who lays it in its grave again. The reeve pays the bounty.
#[test]
fn the_valleys_signs_bring_a_warrant_and_the_digger_taken_swears_and_goes_free() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = necro_town();
    let m = stand_in_arms(&mut app, 5, json!([]));
    assert_eq!(necro(&mut app, json!({}))["begun_day"], 0);
    go_to(&mut app, 1, 9.0);
    assert_eq!(necro(&mut app, json!({}))["nights_dug"], 1);
    feet(&mut app, player, [SHRINE[0] + 4.0, 0.0, SHRINE[2]]);
    let barks = said_for(&mut app, 60);
    assert!(
        heard(&barks, "Mother Agnet", "Who's been at Simkin's grave?"),
        "{barks:?}"
    );
    // The signs.
    let lines = talk(&mut app, "NecroTellLights", "Corran Pike");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Grave robbers, I thought.")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "necro_signs"), 1);
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_lights_on_the_barrow"), "signs");
    let lines = talk(&mut app, "NecroWarrantSoon", "Aldous Penn");
    assert!(
        lines.iter().any(|l| l.starts_with("Lights and talk.")),
        "{lines:?}"
    );
    talk(&mut app, "NecroTellGrave", "Mother Agnet");
    assert_eq!(fact(&app, "necro_signs"), 2);
    let lines = talk(&mut app, "NecroWarrant", "Aldous Penn");
    assert!(
        lines.iter().any(|l| l.contains("there's 20 chits in it")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "necro_warrant"), true);
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_lights_on_the_barrow"), "barrow");
    // The barrow by night.
    go_to(&mut app, 1, 22.5);
    assert_eq!(necro(&mut app, json!({}))["digging"], false);
    go_to(&mut app, 1, 23.4);
    assert_eq!(necro(&mut app, json!({}))["digging"], true);
    assert!(
        crate::story::named(&mut app.world, "barrow lantern").is_some(),
        "the lights on the barrow"
    );
    feet(&mut app, player, [DIG[0] + 4.0, 0.0, DIG[2] + 2.0]);
    let options = options_shown(&mut app);
    let lines = said(&mut app);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Stand where the light's on you.")),
        "{lines:?}"
    );
    choose(
        &mut app,
        &options,
        "In the reeve's name, put down that spade. You're coming to the cross.",
        true,
    );
    let lines = lines_until_done(&mut app, 400);
    assert!(
        lines.iter().any(|l| l.starts_with("The reeve's name. Hm.")),
        "{lines:?}"
    );
    let st = necro(&mut app, json!({}));
    assert_eq!(st["outcome"], "taken", "{st}");
    assert_eq!(st["court"]["day"], 2, "{st}");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_lights_on_the_barrow"), "taken");
    // Once a night: no second meeting.
    app.update_n(30);
    assert_eq!(necro(&mut app, json!({}))["meetings"], 1);
    // The court at noon, a pyre laid by the cross (and a hayrick a little off it).
    let pyre_at = [COURT[0] + 2.0, 0.0, COURT[2] + 1.0];
    let laid = |app: &mut App, name: &'static str, at: [f64; 3]| {
        app.world
            .spawn((
                Name::new(name),
                Transform::from_xyz(at[0], at[1], at[2]),
                engine_world::Combustible {
                    fuel_kg: 4.0,
                    ignition_c: 250.0,
                    temperature_c: 15.0,
                    ..Default::default()
                },
            ))
            .id()
    };
    let pyre = laid(&mut app, "the court's pyre", pyre_at);
    let rick = laid(&mut app, "a hayrick", [pyre_at[0] + 4.0, 0.0, pyre_at[2]]);
    necro(&mut app, json!({"act": "at", "fire": pyre_at}));
    go_to(&mut app, 2, 11.5);
    feet(&mut app, player, [COURT[0] + 3.0, 0.0, COURT[2] - 3.0]);
    go_to(&mut app, 2, 12.02);
    let heat = |app: &App, e: Entity| {
        app.world
            .get::<engine_world::Combustible>(e)
            .unwrap()
            .temperature_c
    };
    app.update_n(3);
    assert!(heat(&app, pyre) < 250.0, "lit only on the marshal's word");
    let barks = said_for(&mut app, 1600);
    // Into the fire: the pyre catches, nothing else by the cross does.
    assert!(heat(&app, pyre) >= 900.0);
    assert!(heat(&app, rick) < 250.0);
    for (who, start) in [
        ("Aldous Penn", "Bring the digger forward."),
        ("Corran Pike", "Taken on"),
        (DIGGER, "I meant to find gold"),
        ("Aldous Penn", "No harm done to any"),
        ("Corran Pike", "Into the fire with it"),
        ("Mother Agnet", "The head's mine to lay."),
    ] {
        assert!(heard(&barks, who, start), "{who}: {start} in {barks:?}");
    }
    let st = necro(&mut app, json!({}));
    assert_eq!(st["court"]["verdict"], "released", "{st}");
    assert_eq!(st["bag"], "keeper", "{st}");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_lights_on_the_barrow"), "bounty");
    assert_eq!(stage(&mut app, "the_head_in_the_bag"), "bag");
    let lines = talk(&mut app, "NecroBounty", "Aldous Penn");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("You brought them in and the court heard it")),
        "{lines:?}"
    );
    assert_eq!(m.lock().unwrap()["chits"], 25, "{}", m.lock().unwrap());
    let lines = talk(&mut app, "NecroLay", "Mother Agnet");
    assert!(
        lines.iter().any(|l| l.starts_with("Come with me.")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "barrow_laid"), true);
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_lights_on_the_barrow"), "completed");
    assert!(went(&app, "the_lights_on_the_barrow", "done"));
    assert_eq!(stage(&mut app, "the_head_in_the_bag"), "completed");
    assert!(went(&app, "the_head_in_the_bag", "laid"));
}

/// Four nights dug and the dead kill one of Joss Arn's ewes: the shepherd cries out in the
/// morning and can tell of it. Taken now, the court holds the digger for the justices.
#[test]
fn a_ewe_killed_by_the_dead_holds_the_digger_for_the_justices() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = necro_town();
    let _m = stand_in_arms(&mut app, 5, json!([]));
    go_to(&mut app, 3, 9.0);
    assert_eq!(fact(&app, "necro_harm"), Value::Null, "not yet");
    feet(&mut app, player, [FOLD[0] + 5.0, 0.0, FOLD[2]]);
    go_to(&mut app, 4, 7.0);
    assert_eq!(fact(&app, "necro_harm"), true);
    let barks = said_for(&mut app, 60);
    assert!(heard(&barks, "Joss Arn", "My ewe!"), "{barks:?}");
    let lines = talk(&mut app, "NecroTellEwe", "Joss Arn");
    assert!(
        lines.iter().any(|l| l.starts_with("The dead had her")),
        "{lines:?}"
    );
    necro(
        &mut app,
        json!({"act": "tell", "key": "dead", "who": "Joss Arn"}),
    );
    assert_eq!(necro(&mut app, json!({"act": "warrant"}))["ok"], true);
    let st = necro(&mut app, json!({"act": "take"}));
    assert_eq!(st["ok"], true, "{st}");
    assert_eq!(
        st["court_day"], 4,
        "taken in the morning: the court sits today"
    );
    feet(&mut app, player, COURT);
    go_to(&mut app, 4, 12.02);
    let barks = said_for(&mut app, 1600);
    assert!(
        heard(&barks, DIGGER, "I never bid them kill anything."),
        "{barks:?}"
    );
    assert!(
        heard(&barks, "Aldous Penn", "There's harm done"),
        "{barks:?}"
    );
    assert_eq!(fact(&app, "necro_court"), "held");
}

/// Asked what they dig for, the digger offers half for silence: 30 chits of old silver. Two
/// nights more on the barrow, and then gone with the head; word of the share gets round or not
/// (half the time), and when it does the marshal presents the player at the next view for
/// treasure hid from the king, the share back and a fine of 10.
#[test]
fn a_share_of_the_hoard_buys_silence_and_word_of_it_goes_to_the_view() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = necro_town();
    let m = stand_in_arms(&mut app, 5, json!([]));
    go_to(&mut app, 1, 23.5);
    feet(&mut app, player, [DIG[0] + 3.0, 0.0, DIG[2]]);
    let options = options_shown(&mut app);
    assert!(
        !options.iter().any(|o| o.starts_with("In the reeve's name")),
        "no warrant: {options:?}"
    );
    choose(&mut app, &options, "What are you digging for?", true);
    let options = options_shown(&mut app);
    choose(&mut app, &options, "Half, then. I never saw you.", true);
    let lines = lines_until_done(&mut app, 400);
    assert!(
        lines.iter().any(|l| l.starts_with("Sensible.")),
        "{lines:?}"
    );
    assert_eq!(m.lock().unwrap()["chits"], 35);
    assert_eq!(fact(&app, "necro_outcome"), "shared");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_hill_diggers_share"), "shared");
    // Digs on the next two nights, no more words; gone at the dawn after.
    go_to(&mut app, 3, 23.5);
    let st = necro(&mut app, json!({}));
    assert_eq!(st["digging"], true, "{st}");
    assert_eq!(st["meetings"], 1, "{st}");
    go_to(&mut app, 4, 4.0);
    let st = necro(&mut app, json!({}));
    assert_eq!(st["outcome"], "gone", "{st}");
    assert_eq!(st["bag"], "gone", "{st}");
    let told = crate::necromancer::TROVE_TOLD_P > {
        // The same roll the module makes.
        let mut x: u64 = 0xcbf29ce484222325;
        for b in DIGGER
            .bytes()
            .chain("trove".bytes())
            .chain(1i64.to_le_bytes())
        {
            x ^= u64::from(b);
            x = x.wrapping_mul(0x100000001b3);
        }
        (x >> 11) as f64 / (1u64 << 53) as f64
    };
    app.update_n(3);
    let waiting = offices(&mut app, json!({}))["presents"].clone();
    let trove: Vec<&Value> = waiting
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["kind"] == "trove")
        .collect();
    if told {
        assert_eq!(st["trove"], "presented", "{st}");
        assert_eq!(trove.len(), 1, "{waiting}");
        assert_eq!(trove[0]["fine"], 40, "{waiting}");
        assert_eq!(trove[0]["by"], "Corran Pike", "{waiting}");
        assert_eq!(stage(&mut app, "the_hill_diggers_share"), "presented");
    } else {
        assert_eq!(st["trove"], "quiet", "{st}");
        assert!(trove.is_empty(), "{waiting}");
        assert_eq!(stage(&mut app, "the_hill_diggers_share"), "completed");
        assert!(went(&app, "the_hill_diggers_share", "quiet"));
    }
}

/// Words fail and the digger fights; the fight not won by dawn, the digger gets away and is
/// back the next night. The next night they fall (Died): the bag is the player's, the dead lie
/// down, and Mother Agnet lays the head. A save keeps it all.
#[test]
fn the_digger_slain_leaves_the_bag_and_a_save_keeps_it() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = necro_town();
    let _m = stand_in_arms(&mut app, 5, json!([]));
    go_to(&mut app, 1, 23.5);
    feet(&mut app, player, [DIG[0] + 3.0, 0.0, DIG[2]]);
    let options = options_shown(&mut app);
    choose(&mut app, &options, "Enough talk.", true);
    let lines = lines_until_done(&mut app, 400);
    assert!(
        lines.iter().any(|l| l.starts_with("Up, then, all of you!")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "necro_outcome"), "fight");
    // Dawn: away in the dark.
    go_to(&mut app, 2, 5.0);
    assert_eq!(fact(&app, "necro_outcome"), "");
    assert_eq!(fact(&app, "necro_fled"), 1);
    // The next night they meet again, and fight again.
    go_to(&mut app, 2, 23.5);
    let options = options_shown(&mut app);
    assert!(
        said(&mut app).iter().any(|l| l.starts_with("You again.")),
        "{:?}",
        said(&mut app)
    );
    choose(&mut app, &options, "Put the head back in its grave.", true);
    let _ = lines_until_done(&mut app, 400);
    assert_eq!(fact(&app, "necro_outcome"), "fight");
    let digger = crate::story::named(&mut app.world, DIGGER).unwrap();
    app.world
        .resource_mut::<Messages<engine_world::Died>>()
        .write(engine_world::Died {
            entity: digger,
            killer: Some(player),
            cause: engine_world::DamageKind::Slash,
            point: DVec3::new(DIG[0], 0.0, DIG[2]),
        });
    app.update_n(3);
    let st = necro(&mut app, json!({}));
    assert_eq!(st["outcome"], "slain", "{st}");
    assert_eq!(st["bag"], "carried", "{st}");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_head_in_the_bag"), "bag");
    assert_eq!(stage(&mut app, "the_lights_on_the_barrow"), "completed");
    assert!(went(&app, "the_lights_on_the_barrow", "done_unpaid"));
    // A save keeps it.
    let saved = crate::quest_play::save_state(&app.world);
    app.world
        .insert_resource(crate::necromancer::Necromancer::default());
    crate::quest_play::load_state(&mut app.world, &saved).unwrap();
    let st = necro(&mut app, json!({}));
    assert_eq!(st["outcome"], "slain", "{st}");
    assert_eq!(st["fled"], 1, "{st}");
    let lines = talk(&mut app, "NecroLay", "Mother Agnet");
    assert!(
        lines.iter().any(|l| l.starts_with("Give it here. Gently.")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "necro_bag"), "laid");
}
