//! Disguises (`engine_npc::disguise`): in another's clothes a known thief passes one who heard
//! of them until they come up close; a stranger in a guard's coat passes the
//! village but not the watch, who grows suspicious, comes up, asks and then sees through it;
//! a crime done in it gives it away; a priest's habit is no business of the watch.

mod town;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::disguise::Disguises;
use engine_npc::law::Crime;
use engine_npc::trades::MARKET_DAY;
use engine_npc::word::{Known, Word};
use engine_world::StoryEvent;
use town::*;

/// The day watchman's post in the lane by the market.
const POST: DVec3 = DVec3::new(-3.0, 0.0, 9.0);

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

fn disguise(app: &mut App, who: Entity, what: &str, quality: f64) {
    app.world.write_message(StoryEvent {
        kind: "disguise".into(),
        actor: Some(who),
        item: what.into(),
        amount: quality,
        ..Default::default()
    });
}

fn front(app: &App, e: Entity) -> DVec3 {
    (app.world.get::<Transform>(e).unwrap().rotation * Vec3::NEG_Z)
        .as_dvec3()
        .with_y(0.0)
        .normalize()
}

fn said(app: &App, who: Entity, line: BarkLine) -> bool {
    app.world
        .resource::<Barks>()
        .by(who, 0.0)
        .any(|b| b.line == line)
}

#[test]
fn a_known_thief_in_a_wardens_cloak_passes_until_up_close() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let wife = who(&people, "wife");
    heard(&mut app, wife, player);
    disguise(&mut app, player, "seal", 0.5);
    let at = pos(&app, wife);
    let face = front(&app, wife);
    // In front of her, 7 m off: without the cloak she keeps an eye on the thief
    // (tests/word.rs); in it, she takes them for a warden.
    put(&mut app, player, at + face * 7.0 + DVec3::Y * 0.05);
    seconds(&mut app, 4.0);
    assert!(told(&app, "wary").is_empty(), "known at 7 m");
    assert!(
        !app.world
            .resource::<Disguises>()
            .seen
            .contains(&(wife, player))
    );
    // Up close she looks at the face, and knows it.
    put(&mut app, player, at + face * 1.6 + DVec3::Y * 0.05);
    seconds(&mut app, 3.0);
    assert!(
        app.world
            .resource::<Disguises>()
            .seen
            .contains(&(wife, player))
    );
    let w = told(&app, "wary");
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(w[0].target, Some(wife));
}

#[test]
fn the_watch_sees_through_a_strangers_guard_coat_the_village_does_not() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let (watchman, merchant) = (who(&people, "watchman"), who(&people, "merchant"));
    disguise(&mut app, player, "guard", 0.5);
    // At the merchant's stall: she takes them for the watch.
    let m = pos(&app, merchant);
    let to = m + front(&app, merchant) * 2.0 + DVec3::Y * 0.05;
    put(&mut app, player, to);
    seconds(&mut app, 6.0);
    assert!(told(&app, "suspicious").is_empty() && told(&app, "unmasked").is_empty());
    assert_eq!(
        app.world
            .resource::<Disguises>()
            .suspicion(merchant, player),
        0.0
    );
    // Near the watchman: he looks closer, asks, comes up and sees through it.
    let at = pos(&app, watchman);
    let to = at + front(&app, watchman) * 5.0 + DVec3::Y * 0.05;
    put(&mut app, player, to);
    let mut asked_at = None;
    for k in 0..(60 * 20) {
        app.update();
        if asked_at.is_none() && !told(&app, "suspicious").is_empty() {
            asked_at = Some(k);
            assert!(said(&app, watchman, BarkLine::DoIKnowYou));
        }
        if !told(&app, "unmasked").is_empty() {
            break;
        }
    }
    assert!(asked_at.is_some(), "never asked");
    let u = told(&app, "unmasked");
    assert_eq!(u.len(), 1, "{u:?}");
    assert_eq!((u[0].actor, u[0].target), (Some(player), Some(watchman)));
    assert_eq!(u[0].item, "guard");
    assert!(said(&app, watchman, BarkLine::NotOneOfUs));
    // He came up to look (out in the lane, not in his yard: no trespass in this).
    assert!(flat(pos(&app, watchman), pos(&app, player)) < 3.0);
    assert!(told(&app, "trespass").is_empty());
}

#[test]
fn a_crime_in_disguise_gives_it_away() {
    let (mut app, _people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    put(&mut app, player, DVec3::new(0.0, 0.05, 140.0));
    disguise(&mut app, player, "guard", 0.9);
    seconds(&mut app, 0.5);
    assert!(app.world.resource::<Disguises>().of(player).is_some());
    app.world.write_message(StoryEvent {
        kind: "crime".into(),
        actor: Some(player),
        item: "item.bolt_of_cloth".into(),
        amount: 1.0,
        ..Default::default()
    });
    seconds(&mut app, 0.5);
    let b = told(&app, "disguise_blown");
    assert_eq!(b.len(), 1, "{b:?}");
    assert_eq!((b[0].actor, b[0].item.as_str()), (Some(player), "guard"));
    assert!(app.world.resource::<Disguises>().of(player).is_none());
}

#[test]
fn a_priests_habit_is_no_business_of_the_watch() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let watchman = who(&people, "watchman");
    disguise(&mut app, player, "priest", 0.3);
    let at = pos(&app, watchman);
    let to = at + front(&app, watchman) * 3.0 + DVec3::Y * 0.05;
    put(&mut app, player, to);
    seconds(&mut app, 10.0);
    assert!(told(&app, "suspicious").is_empty() && told(&app, "unmasked").is_empty());
    assert_eq!(
        app.world
            .resource::<Disguises>()
            .suspicion(watchman, player),
        0.0
    );
}

#[test]
fn a_lie_talks_the_watch_round_and_a_failed_one_gives_it_away() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let watchman = who(&people, "watchman");
    disguise(&mut app, player, "guard", 0.5);
    let at = pos(&app, watchman);
    let to = at + front(&app, watchman) * 5.0 + DVec3::Y * 0.05;
    put(&mut app, player, to);
    for _ in 0..(60 * 20) {
        app.update();
        if !told(&app, "suspicious").is_empty() {
            break;
        }
    }
    assert!(!told(&app, "suspicious").is_empty(), "never asked");
    // The story's talk: the player talked him round. His suspicion starts again.
    app.world.write_message(StoryEvent {
        kind: "talked_past".into(),
        actor: Some(player),
        target: Some(watchman),
        ..Default::default()
    });
    seconds(&mut app, 0.2);
    let s = app
        .world
        .resource::<Disguises>()
        .suspicion(watchman, player);
    assert!(s < 0.1, "still suspicious: {s}");
    assert!(told(&app, "unmasked").is_empty());
    assert!(!app.world.resource::<Disguises>().known(watchman, player));
    // A lie that fails: seen through, as if he had unmasked them himself.
    app.world.write_message(StoryEvent {
        kind: "seen_through".into(),
        actor: Some(player),
        target: Some(watchman),
        ..Default::default()
    });
    seconds(&mut app, 0.2);
    assert!(app.world.resource::<Disguises>().known(watchman, player));
}
