//! Word gets round (`engine_npc::word`): those who took up the hue and cry know the thief;
//! in a talk the one who knows tells the one who doesn't, and stops telling once everyone
//! there knows. Seen again, the thief is stopped by a watchman who only heard of it and called
//! out by one who saw it; one who only heard keeps an eye on them, steps back when they come
//! near and won't greet them, and the merchant turns them away from the stall. The game
//! settling with the thief clears it all. A watchman who only heard of the thief knows them
//! no longer at a distance once they stop fitting what he was told (`likeness` 0), only up
//! close.

mod town;

use engine_core::prelude::*;
use engine_npc::chat::{ChatGroup, Chats};
use engine_npc::days::{Activity, ResidentState};
use engine_npc::law::{Crime, LOSE_S};
use engine_npc::trades::MARKET_DAY;
use engine_npc::word::{BACK_M, Known, Word};
use engine_npc::*;
use engine_world::StoryEvent;
use town::*;

/// The watchman's post in the lane by the market.
const POST: DVec3 = DVec3::new(-3.0, 0.0, 9.0);

fn theft(app: &mut App, thief: Entity) {
    app.world.write_message(StoryEvent {
        kind: "crime".into(),
        actor: Some(thief),
        item: "item.bolt_of_cloth".into(),
        amount: 1.0,
        ..Default::default()
    });
}

fn knows(app: &App, who: Entity, culprit: Entity) -> Option<Known> {
    app.world.resource::<Word>().knows(who, culprit).copied()
}

/// `who` has heard (not seen) that `culprit` is a thief.
fn heard(app: &mut App, who: Entity, culprit: Entity) {
    app.world.resource_mut::<Word>().learn(
        who,
        Known {
            culprit,
            crime: Crime::Theft,
            firsthand: false,
            since: 0.0,
        },
    );
}

fn activity(app: &App, e: Entity) -> Activity {
    app.world.get::<ResidentState>(e).unwrap().activity
}

/// `a` and `b` stop to talk where they are.
fn talk(app: &mut App, a: Entity, b: Entity, key: u64) {
    let (pa, pb) = (pos(app, a), pos(app, b));
    let now = app.world.resource::<Time>().elapsed_secs_f64();
    app.world.resource_mut::<Chats>().groups.push(ChatGroup {
        key,
        centre: (pa + pb) * 0.5,
        members: vec![a, b],
        seated: false,
        began: now,
        until: now + 60.0,
        speaker: None,
        next_turn: now,
        turns: 0,
        turn: 0.0,
        greet: None,
    });
    for e in [a, b] {
        app.world.get_mut::<ResidentState>(e).unwrap().chat = Some(key);
    }
}

#[test]
fn those_in_the_hue_know_the_thief_and_tell_those_who_dont_in_talk() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    put(&mut app, player, DVec3::new(1.0, 0.05, 13.0));
    seconds(&mut app, 1.0);
    theft(&mut app, player);
    seconds(&mut app, 2.0);
    let witnesses: Vec<Entity> = told(&app, "witnessed")
        .iter()
        .filter_map(|e| e.target)
        .collect();
    assert!(!witnesses.is_empty());
    for &w in &witnesses {
        let k = knows(&app, w, player).expect("a witness who doesn't know");
        assert!(k.firsthand && k.crime == Crime::Theft);
    }
    // Over the hill: the hue dies down.
    put(&mut app, player, DVec3::new(0.0, 0.05, 140.0));
    seconds(&mut app, LOSE_S + 3.0);
    assert_eq!(told(&app, "lost").len(), 1);
    let knew = app.world.resource::<Word>().count(player);
    eprintln!("{knew} know of it from the hue");
    // The priest, at his altar the whole time, never heard; a witness tells him.
    let priest = who(&people, "priest");
    assert!(knows(&app, priest, player).is_none());
    let teller = witnesses[0];
    let at = pos(&app, priest);
    put(&mut app, teller, at + DVec3::new(1.1, 0.0, 0.0));
    talk(&mut app, teller, priest, 77);
    seconds(&mut app, 25.0);
    let k = knows(&app, priest, player).expect("the priest never heard");
    assert!(!k.firsthand);
    let word = told(&app, "word");
    assert!(
        word.iter()
            .any(|e| e.target == Some(priest) && e.actor == Some(player) && e.item == "theft"),
        "{word:?}"
    );
    let barks = app.world.resource::<bark::Barks>();
    assert!(
        barks
            .said
            .iter()
            .any(|b| b.speaker == teller && b.line == bark::BarkLine::Gossip),
        "it never said it"
    );
    // Told once; then both know, and nobody tells it again in that talk.
    let n = told(&app, "word").len();
    seconds(&mut app, 20.0);
    assert_eq!(told(&app, "word").len(), n, "told again and again");
    assert_eq!(app.world.resource::<Word>().count(player), knew + 1);
}

#[test]
fn a_watchman_who_only_heard_of_it_stops_the_thief_on_sight() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let watchman = who(&people, "watchman");
    heard(&mut app, watchman, player);
    let at = pos(&app, watchman);
    // Out of his sight first: nothing.
    put(&mut app, player, at + DVec3::new(0.0, 0.05, 40.0));
    seconds(&mut app, 2.0);
    assert!(told(&app, "recognised").is_empty());
    // In front of him, 9 m off.
    let face = app.world.get::<Transform>(watchman).unwrap().rotation * Vec3::NEG_Z;
    put(
        &mut app,
        player,
        at + face.as_dvec3() * 9.0 + DVec3::Y * 0.05,
    );
    // Making someone out takes a moment at 9 m (notice.rs): about two seconds standing still.
    seconds(&mut app, 3.5);
    let r = told(&app, "recognised");
    assert_eq!(r.len(), 1, "{r:?}");
    assert_eq!(r[0].target, Some(watchman));
    seconds(&mut app, 12.0);
    assert_eq!(told(&app, "accost").len(), 1, "he never stopped the thief");
    assert!(flat(pos(&app, watchman), pos(&app, player)) < 2.5);
}

#[test]
fn one_who_heard_of_it_keeps_an_eye_on_the_thief_steps_back_and_wont_greet() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let wife = who(&people, "wife");
    heard(&mut app, wife, player);
    let at = pos(&app, wife);
    let face = (app.world.get::<Transform>(wife).unwrap().rotation * Vec3::NEG_Z).as_dvec3();
    put(&mut app, player, at + face * 7.0 + DVec3::Y * 0.05);
    // She makes them out first (notice.rs).
    seconds(&mut app, 2.5);
    assert_eq!(told(&app, "wary").len(), 1);
    assert!(told(&app, "recognised").is_empty(), "only heard: no hue");
    assert_eq!(activity(&app, wife), Activity::Wary);
    // The thief comes up to her: she steps back.
    let her = pos(&app, wife);
    put(&mut app, player, her + face * 2.0 + DVec3::Y * 0.05);
    seconds(&mut app, 6.0);
    let d = flat(pos(&app, wife), pos(&app, player));
    eprintln!("stepped back to {d:.1} m");
    assert!(d >= BACK_M - 1.0, "stayed at {d:.1} m");
    // She looks at them.
    let look = app.world.get::<Transform>(wife).unwrap().rotation * Vec3::NEG_Z;
    let to = (pos(&app, player) - pos(&app, wife))
        .as_vec3()
        .with_y(0.0)
        .normalize();
    assert!(look.dot(to) > 0.8, "not watching: {}", look.dot(to));
    // No greeting from her.
    assert!(
        !app.world
            .resource::<chat::Chats>()
            .greeted
            .iter()
            .any(|&(e, f, _)| e == wife && f == player)
    );
    // Gone from her sight a while: back to her day.
    put(&mut app, player, DVec3::new(0.0, 0.05, 140.0));
    seconds(&mut app, 12.0);
    assert_ne!(activity(&app, wife), Activity::Wary);
    let _ = people;
}

#[test]
fn the_merchant_turns_a_known_thief_away_from_the_stall() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let merchant = who(&people, "merchant");
    heard(&mut app, merchant, player);
    let at = pos(&app, merchant);
    let face = (app.world.get::<Transform>(merchant).unwrap().rotation * Vec3::NEG_Z).as_dvec3();
    put(&mut app, player, at + face * 2.5 + DVec3::Y * 0.05);
    seconds(&mut app, 2.0);
    let shun = told(&app, "shun");
    assert_eq!(shun.len(), 1, "{shun:?}");
    assert_eq!(shun[0].target, Some(merchant));
    // Still at the stall.
    assert!(flat(pos(&app, merchant), at) < 0.3);
    seconds(&mut app, 5.0);
    assert_eq!(told(&app, "shun").len(), 1, "turned away again and again");
}

#[test]
fn one_who_saw_it_calls_the_thief_out_when_they_come_back() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    put(&mut app, player, DVec3::new(1.0, 0.05, 13.0));
    seconds(&mut app, 1.0);
    theft(&mut app, player);
    seconds(&mut app, 1.0);
    put(&mut app, player, DVec3::new(0.0, 0.05, 140.0));
    seconds(&mut app, LOSE_S + 3.0);
    assert_eq!(told(&app, "hue").len(), 1);
    // Back at the market a while later.
    seconds(&mut app, 30.0);
    put(&mut app, player, DVec3::new(1.0, 0.05, 13.0));
    seconds(&mut app, 2.0);
    let r = told(&app, "recognised");
    assert!(!r.is_empty(), "nobody knew the thief again");
    assert!(
        app.world.resource::<law::Crimes>().hue(player).is_some(),
        "no hue raised again"
    );
    seconds(&mut app, 20.0);
    assert_eq!(told(&app, "accost").len(), 1, "the watch never came");
    let _ = people;
}

#[test]
fn settling_with_the_thief_clears_what_the_town_knows() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    put(&mut app, player, DVec3::new(0.0, 0.05, 140.0));
    for &e in &people {
        heard(&mut app, e, player);
    }
    seconds(&mut app, 0.5);
    app.world.write_message(StoryEvent {
        kind: "settled".into(),
        actor: Some(player),
        ..Default::default()
    });
    seconds(&mut app, 1.0);
    assert_eq!(app.world.resource::<Word>().count(player), 0);
    // Seen again: nobody minds.
    put(&mut app, player, DVec3::new(1.0, 0.05, 13.0));
    seconds(&mut app, 2.0);
    assert!(told(&app, "wary").is_empty() && told(&app, "recognised").is_empty());
}

#[test]
fn word_of_a_thief_who_kept_away_is_forgotten_everywhere() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let (wife, priest) = (who(&people, "wife"), who(&people, "priest"));
    heard(&mut app, wife, player);
    heard(&mut app, priest, player);
    seconds(&mut app, 0.5);
    app.world.write_message(StoryEvent {
        kind: "forgotten".into(),
        actor: Some(player),
        ..Default::default()
    });
    seconds(&mut app, 0.5);
    assert!(knows(&app, wife, player).is_none() && knows(&app, priest, player).is_none());
}

fn likeness(app: &mut App, culprit: Entity, fits: bool) {
    app.world.write_message(StoryEvent {
        kind: "likeness".into(),
        actor: Some(culprit),
        item: "halfbell".into(),
        amount: if fits { 1.0 } else { 0.0 },
        ..Default::default()
    });
}

#[test]
fn a_thief_who_no_longer_fits_the_description_is_known_only_up_close() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let wife = who(&people, "wife");
    heard(&mut app, wife, player);
    // In another coat, hood up: 7 m in front of her she takes them for a stranger.
    likeness(&mut app, player, false);
    let at = pos(&app, wife);
    let face = (app.world.get::<Transform>(wife).unwrap().rotation * Vec3::NEG_Z).as_dvec3();
    put(&mut app, player, at + face * 7.0 + DVec3::Y * 0.05);
    seconds(&mut app, 5.0);
    assert!(
        told(&app, "wary").is_empty(),
        "known by a description they don't fit"
    );
    // Two metres off, a long look: she knows them.
    put(&mut app, player, at + face * 2.0 + DVec3::Y * 0.05);
    seconds(&mut app, 1.0);
    assert!(told(&app, "wary").is_empty(), "known at a glance");
    seconds(&mut app, 2.5);
    assert_eq!(told(&app, "wary").len(), 1);
    let _ = people;
}

#[test]
fn a_thief_back_in_the_coat_told_of_is_known_at_a_distance_again() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let watchman = who(&people, "watchman");
    heard(&mut app, watchman, player);
    likeness(&mut app, player, false);
    seconds(&mut app, 0.5);
    likeness(&mut app, player, true);
    let at = pos(&app, watchman);
    let face = (app.world.get::<Transform>(watchman).unwrap().rotation * Vec3::NEG_Z).as_dvec3();
    for _ in 0..(60 * 4) {
        put(&mut app, player, at + face * 9.0 + DVec3::Y * 0.05);
        app.update();
    }
    assert_eq!(told(&app, "recognised").len(), 1);
}
