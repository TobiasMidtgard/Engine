//! Round 69: the dead who walk, a villager buried unshriven laid or burned (revenant.rs).

use super::arms::stand_in_arms;
use super::offices::{fact, go_to, offices_town};
use super::*;

/// The graves by the shrine, the bakery, the pyre on the river bank, the West End doors.
const GRAVE: [f64; 3] = [-60.0, 0.0, 90.0];
const HOME: [f64; 3] = [-50.0, 0.0, 60.0];
const PYRE: [f64; 3] = [20.0, 0.0, 30.0];
const COBB: [f64; 3] = [-140.0, 0.0, 60.0];
const DEAD: &str = "Hob Brisk";

/// The Valley's revenant; with `body` the editor's way, a stand-in bearing the dead's name at
/// the grave (no NPC AI to bring one).
fn rev_town(body: bool) -> LawTown {
    let mut t = offices_town();
    t._folder.write(
        "dialogue/shared/revenant.yarn",
        include_str!("../../../../assets/rpg/scripts/dialogue/shared/revenant.yarn"),
    );
    for (path, text) in [
        (
            "quests/the_dead_who_walk.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_dead_who_walk.quest"),
        ),
        (
            "quests/the_merestone.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_merestone.quest"),
        ),
        (
            "quests/the_bold_young_men.quest",
            include_str!("../../../../assets/rpg/scripts/quests/the_bold_young_men.quest"),
        ),
    ] {
        t._folder.write(path, text);
    }
    t._folder.write(
        "places/revenant.places",
        &format!(
            r#"{{
  "places": [
    {{ "id": "westend.graves", "name": "the graves by the shrine", "kind": "graves", "at": [{}, {}, {}], "radius": 4 }},
    {{ "id": "river_bank", "name": "the river bank below the tavern", "kind": "bank", "at": [{}, {}, {}], "radius": 6 }}
  ],
  "revenant": {{
    "who": "Hob Brisk", "words": "of the bakery, who fell from its roof at the hay harvest",
    "grave": "westend.graves", "kin": "Ama Brisk", "home": "westend.brisk",
    "keeper": "Mother Agnet", "reeve": "Aldous Penn", "watch": "Corran Pike",
    "wronged": "Ostrow",
    "wrong": "I moved the merestone between my strip and Ostrow's in the long field. A foot every spring, nine springs. Nine feet of Ostrow's barley, and I ate the bread of it.",
    "pyre": "river_bank", "bold": ["Edric Holm", "Ash Lowe", "Corin Wainer"],
    "called": ["Cobb Marsh", "Ilse Tull", "Pell Wainer", "Orm Saddler"],
    "from_day": 0, "walk_from": 0.5, "walk_to": 3.5, "burn_nights": 5, "open_h": 12
  }}
}}"#,
            GRAVE[0], GRAVE[1], GRAVE[2], PYRE[0], PYRE[1], PYRE[2]
        ),
    );
    let at = |a: [f64; 3], dx: f64, dz: f64| [a[0] + dx, a[1], a[2] + dz];
    let mut folk = vec![
        ("Mother Agnet", at(GRAVE, 3.0, -2.0), "westend.vell"),
        ("Aldous Penn", at(GRAVE, -6.0, -8.0), "westend.penn"),
        ("Corran Pike", at(GRAVE, 8.0, -10.0), "halfbell.lockup"),
        ("Ama Brisk", HOME, "westend.brisk"),
        ("Cobb Marsh", COBB, "westend.marsh"),
        ("Ilse Tull", [-150.0, 0.0, 40.0], "westend.tull"),
        ("Pell Wainer", [-160.0, 0.0, 20.0], "westend.wainer"),
        ("Orm Saddler", [-170.0, 0.0, 0.0], "westend.saddler"),
        ("Edric Holm", at(GRAVE, 4.0, 3.0), "westend.holm"),
        ("Ash Lowe", at(GRAVE, -4.0, 3.0), "westend.lowe"),
        ("Corin Wainer", at(GRAVE, 0.0, 5.0), "westend.wainer"),
    ];
    if body {
        folk.push((DEAD, at(GRAVE, 0.0, 0.9), "westend.graves"));
    }
    for (name, at, home) in folk {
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
    // The view of frankpledge and its offices keep to their own tests.
    t
}

fn rev(app: &mut App, args: Value) -> Value {
    call_api(&mut app.world, "story.revenant", args).unwrap()
}

fn feet(app: &mut App, who: Entity, at: [f64; 3]) {
    crate::quest_world::put_feet(&mut app.world, who, DVec3::new(at[0], at[1], at[2]));
}

fn talk(app: &mut App, node: &str, owner: &str) -> Vec<String> {
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/revenant.yarn", "node": node, "owner": owner}),
    )
    .unwrap();
    lines_until_done(app, 400)
}

fn choose(app: &mut App, options: &[String], text: &str) {
    let i = options
        .iter()
        .position(|o| o == text)
        .unwrap_or_else(|| panic!("no '{text}' in {options:?}"));
    call_api(
        &mut app.world,
        "story.choose",
        json!({"index": i + 1, "pass": true}),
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

fn laid(app: &mut App, name: &'static str, at: [f64; 3]) -> Entity {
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
}

fn heat(app: &App, e: Entity) -> f32 {
    app.world
        .get::<engine_world::Combustible>(e)
        .unwrap()
        .temperature_c
}

/// The first night the dead comes to Ama Brisk's bed, and in the morning Ama cries out. Ama
/// tells of the weight and the keeper that the dead died unshriven: two signs. The keeper
/// watches the grave with the player after midnight; the dead rises, the keeper conjures it,
/// and it confesses the merestone moved into Ostrow's barley. It walks no more. The reeve sets
/// the stone back, the keeper opens the grave at noon and lays an absolution on the corpse's
/// breast. Nobody else was called.
#[test]
fn the_keeper_conjures_the_dead_at_the_grave_and_the_wrong_set_right_lays_it() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = rev_town(true);
    let _m = stand_in_arms(&mut app, 5, json!([]));
    assert_eq!(rev(&mut app, json!({}))["begun_day"], 0);
    go_to(&mut app, 0, 22.0);
    assert_eq!(rev(&mut app, json!({}))["walking"], false);
    go_to(&mut app, 1, 0.75);
    let st = rev(&mut app, json!({}));
    assert_eq!(st["walking"], true, "{st}");
    assert_eq!(st["out"], true, "the dead is up: {st}");
    go_to(&mut app, 1, 7.0);
    let st = rev(&mut app, json!({}));
    assert_eq!(st["nights_walked"], 1, "{st}");
    assert_eq!(st["walks"][0]["to"], "Ama Brisk", "{st}");
    assert_eq!(st["walks"][0]["called"], true, "{st}");
    assert_eq!(st["out"], false, "back in the grave by morning: {st}");
    feet(&mut app, player, [HOME[0] + 4.0, 0.0, HOME[2]]);
    let barks = said_for(&mut app, 120);
    assert!(
        heard(&barks, "Ama Brisk", "It was Hob Brisk! On the bed"),
        "{barks:?}"
    );
    // The signs.
    let lines = talk(&mut app, "RevTellBed", "Ama Brisk");
    assert!(
        lines.iter().any(|l| l.contains("it had Hob Brisk's hands")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "rev_signs"), 1);
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_dead_who_walk"), "signs");
    let lines = talk(&mut app, "RevLeaveSoon", "Aldous Penn");
    assert!(
        lines.iter().any(|l| l.starts_with("One story's a story.")),
        "{lines:?}"
    );
    talk(&mut app, "RevTellUnshriven", "Mother Agnet");
    assert_eq!(fact(&app, "rev_signs"), 2);
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_dead_who_walk"), "choose");
    let lines = talk(&mut app, "RevWatch", "Mother Agnet");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Come to the graves by the shrine tonight")),
        "{lines:?}"
    );
    assert_eq!(rev(&mut app, json!({}))["watch_night"], 1);
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_dead_who_walk"), "watch");
    // The watch at the grave after midnight.
    go_to(&mut app, 1, 23.5);
    feet(&mut app, player, [GRAVE[0] + 3.0, 0.0, GRAVE[2] - 3.0]);
    go_to(&mut app, 2, 0.6);
    let options = options_shown(&mut app);
    let lines = said(&mut app);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Mother Agnet. You came.")),
        "{lines:?}"
    );
    assert!(rev(&mut app, json!({}))["conjured"] == true);
    choose(&mut app, &options, "What holds you out of the grave?");
    let lines = lines_until_done(&mut app, 400);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("I moved the merestone between my strip and Ostrow's")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.starts_with("Tell Aldous Penn.")),
        "{lines:?}"
    );
    let st = rev(&mut app, json!({}));
    assert_eq!(st["confessed"], true, "{st}");
    assert_eq!(st["walking"], false, "told, it walks no more: {st}");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_dead_who_walk"), "confessed");
    assert_eq!(stage(&mut app, "the_merestone"), "tell");
    // Set right, and laid at noon.
    let lines = talk(&mut app, "RevRight", "Aldous Penn");
    assert!(
        lines
            .iter()
            .any(|l| l.contains("nine years of Ostrow's barley")),
        "{lines:?}"
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_merestone"), "keeper");
    let lines = talk(&mut app, "RevLayDay", "Mother Agnet");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("We open the grave at noon today.")),
        "{lines:?}"
    );
    go_to(&mut app, 2, 11.5);
    feet(&mut app, player, [GRAVE[0] + 4.0, 0.0, GRAVE[2] - 4.0]);
    go_to(&mut app, 2, 12.02);
    let barks = said_for(&mut app, 900);
    for (who, start) in [
        ("Mother Agnet", "Gently with the spade."),
        (
            "Mother Agnet",
            "Hob Brisk, the stone is back where it stood.",
        ),
        ("Ama Brisk", "Sleep now. Sleep."),
    ] {
        assert!(heard(&barks, who, start), "{who}: {start} in {barks:?}");
    }
    let st = rev(&mut app, json!({}));
    assert_eq!(st["outcome"], "laid", "{st}");
    assert_eq!(st["sick"], json!([]), "nobody else was called: {st}");
    assert_eq!(fact(&app, "rev_laid"), true);
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_dead_who_walk"), "completed");
    assert!(went(&app, "the_dead_who_walk", "laid"));
    assert_eq!(stage(&mut app, "the_merestone"), "completed");
    assert!(went(&app, "the_merestone", "laid"));
    let lines = talk(&mut app, "RevKinLaid", "Ama Brisk");
    assert!(
        lines.iter().any(|l| l.starts_with("Like the dead.")),
        "{lines:?}"
    );
    // Laid: no walking the next night.
    go_to(&mut app, 3, 1.0);
    assert_eq!(rev(&mut app, json!({}))["walking"], false);
}

/// No body to walk (the walk unseen): the name is called all the same when the night is
/// through. The player hears Cobb Marsh wake at the door and cry out in the morning. Cobb and
/// the watch tell; the reeve gives the bold leave, and at noon they dig the dead up, find the
/// corpse ruddy and bleeding and carry the heart to the river bank, where only the pyre laid
/// there catches.
#[test]
fn the_bold_dig_up_the_dead_at_the_reeves_leave_and_burn_the_heart() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = rev_town(false);
    let _m = stand_in_arms(&mut app, 5, json!([]));
    go_to(&mut app, 1, 7.0);
    assert_eq!(rev(&mut app, json!({}))["walks"][0]["called"], true);
    feet(&mut app, player, [COBB[0] + 6.0, 0.0, COBB[2]]);
    go_to(&mut app, 2, 4.0);
    let st = rev(&mut app, json!({}));
    assert_eq!(st["walks"][1]["to"], "Cobb Marsh", "{st}");
    assert_eq!(st["sick"], json!(["Cobb Marsh"]), "{st}");
    let barks = said_for(&mut app, 300);
    assert!(
        heard(&barks, "Cobb Marsh", "Who's there? Who's calling?"),
        "{barks:?}"
    );
    go_to(&mut app, 2, 7.0);
    let barks = said_for(&mut app, 120);
    assert!(
        heard(&barks, "Cobb Marsh", "It called my name last night."),
        "{barks:?}"
    );
    let lines = talk(&mut app, "RevTellCalled", "Cobb Marsh");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("I knew the voice. Hob Brisk")),
        "{lines:?}"
    );
    let lines = talk(&mut app, "RevTellDogs", "Corran Pike");
    assert!(
        lines.iter().any(|l| l.starts_with("Quiet? Every dog")),
        "{lines:?}"
    );
    assert_eq!(fact(&app, "rev_signs"), 2);
    // The reeve's leave.
    call_api(
        &mut app.world,
        "story.start",
        json!({"path": "dialogue/shared/revenant.yarn", "node": "RevLeave", "owner": "Aldous Penn"}),
    )
    .unwrap();
    let options = options_shown(&mut app);
    choose(&mut app, &options, "Let the bold dig it up.");
    let lines = lines_until_done(&mut app, 400);
    assert!(
        lines.iter().any(|l| l.contains(
            "open the grave at noon today, cut out the heart and burn it on the river bank below \
             the tavern"
        )),
        "{lines:?}"
    );
    let st = rev(&mut app, json!({}));
    assert_eq!(st["leave"], true, "{st}");
    assert_eq!(st["opening"]["how"], "burn", "{st}");
    assert_eq!(st["opening"]["day"], 2, "{st}");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_dead_who_walk"), "bold");
    assert_eq!(stage(&mut app, "the_bold_young_men"), "noon");
    // Noon at the grave: a pyre laid on the river bank, a hayrick a little off it.
    let pyre = laid(&mut app, "the pyre on the bank", PYRE);
    let rick = laid(&mut app, "a hayrick", [PYRE[0] + 4.0, 0.0, PYRE[2]]);
    go_to(&mut app, 2, 11.5);
    feet(&mut app, player, [GRAVE[0] + 5.0, 0.0, GRAVE[2] - 4.0]);
    go_to(&mut app, 2, 12.02);
    app.update_n(3);
    assert!(
        heat(&app, pyre) < 250.0,
        "lit only when the heart is carried down"
    );
    let barks = said_for(&mut app, 1600);
    for (who, start) in [
        ("Edric Holm", "Spades in!"),
        ("Ash Lowe", "Look at it. Ruddy"),
        ("Aldous Penn", "Strike, then"),
        ("Corin Wainer", "It bleeds!"),
        ("Aldous Penn", "Out with the heart"),
        ("Ama Brisk", "Not the heart!"),
        ("Edric Holm", "Into the fire with it."),
    ] {
        assert!(heard(&barks, who, start), "{who}: {start} in {barks:?}");
    }
    assert!(heat(&app, pyre) >= 900.0);
    assert!(heat(&app, rick) < 250.0);
    let st = rev(&mut app, json!({}));
    assert_eq!(st["outcome"], "burned", "{st}");
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_dead_who_walk"), "completed");
    assert!(went(&app, "the_dead_who_walk", "burned"));
    assert!(went(&app, "the_bold_young_men", "burned"));
    let lines = talk(&mut app, "RevCalledMends", "Cobb Marsh");
    assert!(
        lines.iter().any(|l| l.starts_with("Warm as toast.")),
        "{lines:?}"
    );
    let lines = talk(&mut app, "RevKinBurned", "Ama Brisk");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("They cut out the heart")),
        "{lines:?}"
    );
    go_to(&mut app, 3, 1.0);
    assert_eq!(rev(&mut app, json!({}))["walking"], false);
}

/// Left alone, the dead calls at a new door every night (Cobb, Ilse, Pell, Orm), and after five
/// nights the bold dig it up without the player: the heart burns (nobody there to hear), and
/// the quest fails.
#[test]
fn left_alone_five_nights_the_bold_burn_the_dead_without_the_player() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = rev_town(false);
    let _m = stand_in_arms(&mut app, 5, json!([]));
    feet(&mut app, player, [400.0, 0.0, 400.0]);
    go_to(&mut app, 1, 7.0);
    rev(
        &mut app,
        json!({"act": "tell", "key": "bed", "who": "Ama Brisk"}),
    );
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_dead_who_walk"), "signs");
    let pyre = laid(&mut app, "the pyre on the bank", PYRE);
    go_to(&mut app, 4, 9.0);
    let st = rev(&mut app, json!({}));
    assert_eq!(st["nights_walked"], 4, "{st}");
    assert_eq!(st["opening"], Value::Null, "{st}");
    assert_eq!(
        st["sick"],
        json!(["Cobb Marsh", "Ilse Tull", "Pell Wainer"]),
        "{st}"
    );
    go_to(&mut app, 5, 9.0);
    let st = rev(&mut app, json!({}));
    assert_eq!(st["opening"]["by_village"], true, "{st}");
    assert_eq!(st["opening"]["day"], 5, "{st}");
    assert_eq!(st["sick"].as_array().unwrap().len(), 4, "{st}");
    go_to(&mut app, 5, 12.1);
    let st = rev(&mut app, json!({}));
    assert_eq!(st["outcome"], "burned", "{st}");
    assert_eq!(st["opening"]["heard"], false, "{st}");
    assert!(heat(&app, pyre) >= 900.0, "the heart burned all the same");
    assert_eq!(fact(&app, "rev_by_village"), true);
    app.update_n(3);
    assert_eq!(stage(&mut app, "the_dead_who_walk"), "failed");
    assert!(went(&app, "the_dead_who_walk", "left_to_them"));
}

/// The dead killed at the grave on a night it walks (the editor's stand-in body) flees into
/// the ground with the wound; the bold open the grave at noon and find the wound on the corpse.
/// A save between keeps it.
#[test]
fn the_dead_struck_by_night_flees_into_its_grave_and_the_wound_is_found_at_noon() {
    let LawTown {
        mut app,
        _folder,
        player,
        ..
    } = rev_town(true);
    let _m = stand_in_arms(&mut app, 5, json!([]));
    feet(&mut app, player, [GRAVE[0] + 3.0, 0.0, GRAVE[2]]);
    go_to(&mut app, 1, 1.0);
    let body = crate::story::named(&mut app.world, DEAD).unwrap();
    assert_eq!(rev(&mut app, json!({}))["out"], true);
    app.world
        .resource_mut::<Messages<engine_world::Died>>()
        .write(engine_world::Died {
            entity: body,
            killer: Some(player),
            cause: engine_world::DamageKind::Slash,
            point: DVec3::new(GRAVE[0], 0.0, GRAVE[2]),
        });
    app.update_n(3);
    let st = rev(&mut app, json!({}));
    assert_eq!(st["wound"], true, "{st}");
    assert_eq!(st["leave"], true, "{st}");
    assert_eq!(st["opening"]["how"], "burn", "{st}");
    assert_eq!(
        st["opening"]["day"], 1,
        "struck in the small hours: noon today: {st}"
    );
    // A save keeps it.
    let saved = crate::quest_play::save_state(&app.world);
    app.world
        .insert_resource(crate::revenant::Revenant::default());
    crate::quest_play::load_state(&mut app.world, &saved).unwrap();
    let st = rev(&mut app, json!({}));
    assert_eq!(st["wound"], true, "{st}");
    assert_eq!(st["opening"]["how"], "burn", "{st}");
    // The reeve has nothing left to give.
    let lines = talk(&mut app, "RevLeaveSoon", "Aldous Penn");
    assert!(
        lines.is_empty() || !lines[0].starts_with("One story"),
        "{lines:?}"
    );
    go_to(&mut app, 1, 11.8);
    feet(&mut app, player, [GRAVE[0] + 4.0, 0.0, GRAVE[2] - 4.0]);
    go_to(&mut app, 1, 12.02);
    let barks = said_for(&mut app, 1600);
    assert!(
        heard(&barks, "Corin Wainer", "There's the wound!"),
        "{barks:?}"
    );
    assert_eq!(rev(&mut app, json!({}))["outcome"], "burned");
}
