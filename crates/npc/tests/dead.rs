//! The town finds its dead (`engine_npc::dead`): one killed in the market lies still where
//! they fell; the first to see them cries murder, the town comes running and rings the body,
//! the household kneels by it, the watch is fetched and views it, a witness names the killer
//! and the hue is raised for murder; the crowd drifts off and the household mourns at home.

mod town;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::days::{Activity, ResidentState};
use engine_npc::dead::{self, BodyRole, Dead, Deaths};
use engine_npc::law::{self, Crime, Crimes};
use engine_npc::trades::MARKET_DAY;
use engine_npc::word::{Known, Word};
use engine_world::{DamageKind, Died, SpotTaken};
use town::*;

/// The watchman's post in the lane by the market.
const POST: DVec3 = DVec3::new(-3.0, 0.0, 9.0);
/// Where she falls: the middle of the market.
const FELL: DVec3 = DVec3::new(3.0, 0.05, 15.0);

fn at_body(app: &App, e: Entity) -> Option<dead::AtBody> {
    app.world.get::<ResidentState>(e)?.at_body
}

fn said(app: &App, who: Entity, line: BarkLine) -> bool {
    app.world
        .resource::<Barks>()
        .said
        .iter()
        .any(|b| b.speaker == who && b.line == line)
}

/// The market at half past nine on market day, the smith's wife killed in the middle of it by
/// `killer` (the player unless given), the player standing off in the lane.
fn killing(killer: Option<Entity>) -> (App, Vec<Entity>, Entity, Entity) {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let wife = who(&people, "wife");
    put(&mut app, player, DVec3::new(-10.0, 0.05, 32.0));
    put(&mut app, wife, FELL);
    seconds(&mut app, 0.5);
    put(&mut app, wife, FELL);
    app.world.write_message(Died {
        entity: wife,
        killer: Some(killer.unwrap_or(player)),
        cause: DamageKind::Slash,
        point: FELL,
    });
    seconds(&mut app, 0.2);
    (app, people, player, wife)
}

#[test]
fn one_killed_lies_still_out_of_her_day_and_gives_up_her_place() {
    let (mut app, people, _, wife) = killing(None);
    assert!(app.world.get::<Dead>(wife).is_some());
    let at = pos(&app, wife);
    let st = app.world.get::<ResidentState>(wife).unwrap().clone();
    assert!(st.spot.is_none());
    // Her spot (if she had one) is nobody's now.
    let mut q = app.world.query::<&SpotTaken>();
    assert!(q.iter(&app.world).all(|t| t.by != wife));
    seconds(&mut app, 60.0);
    assert!(flat(pos(&app, wife), at) < 0.05, "the dead walked");
    // Nobody talks to the dead.
    let chats = app.world.resource::<engine_npc::chat::Chats>();
    assert!(chats.groups.iter().all(|g| !g.members.contains(&wife)));
    let _ = people;
}

#[test]
fn one_killed_at_her_place_lies_where_she_fell() {
    // Someone at a spot (leaning at the market, at a stall) is held there each step by her
    // day; killed there, nothing holds her any more and she does not slide back to it.
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let mut q = app.world.query::<(&Transform, &SpotTaken)>();
    let (who_, spot) = q
        .iter(&app.world)
        .filter(|(_, t)| people.contains(&t.by))
        .map(|(s, t)| (t.by, s.translation))
        .find(|&(e, s)| flat(pos(&app, e), s) < 0.6)
        .expect("nobody at a spot");
    // She staggers a step from it as she dies.
    let fell = spot + DVec3::new(1.6, 0.0, 1.2);
    put(&mut app, who_, fell);
    app.world.write_message(Died {
        entity: who_,
        killer: Some(player),
        cause: DamageKind::Slash,
        point: fell,
    });
    seconds(&mut app, 20.0);
    let slid = flat(pos(&app, who_), fell);
    assert!(slid < 0.05, "the dead slid {slid:.2} m back to her place");
}

#[test]
fn a_body_in_the_market_is_found_the_town_rings_it_and_the_watch_views_it() {
    let (mut app, people, _, wife) = killing(None);
    let (smith, watchman, girl) = (
        who(&people, "smith"),
        who(&people, "watchman"),
        who(&people, "girl"),
    );
    app.world
        .entity_mut(smith)
        .insert(engine_world::animation::AnimationParams::default());
    seconds(&mut app, 5.0);
    let found = told(&app, "found_dead");
    eprintln!("found: {found:?}");
    assert_eq!(found.len(), 1, "nobody found her");
    assert_eq!(found[0].actor, Some(wife));
    assert_eq!(found[0].item, "murder");
    assert_eq!(found[0].place, "market");
    let finder = found[0].target.unwrap();
    assert!(said(&app, finder, BarkLine::Murder));
    // The cry brings the town.
    seconds(&mut app, 25.0);
    let mut ring = 0;
    for (k, &e) in people.iter().enumerate() {
        let a = at_body(&app, e);
        let d = flat(pos(&app, e), FELL);
        eprintln!("{} {:?} {:.1} m", FOLK[k].0, a.map(|a| a.role), d);
        if a.is_some_and(|a| a.role == BodyRole::Gawk) && (1.6..=4.5).contains(&d) {
            ring += 1;
        }
    }
    assert!(ring >= 2, "no ring round her ({ring})");
    // Her husband kneels by her.
    assert_eq!(at_body(&app, smith).map(|a| a.role), Some(BodyRole::Kin));
    assert!(
        flat(pos(&app, smith), FELL) < 1.4,
        "the smith is not by her"
    );
    assert_eq!(
        app.world.get::<ResidentState>(smith).unwrap().activity,
        Activity::Gather
    );
    // The child keeps back.
    if let Some(a) = at_body(&app, girl) {
        assert_ne!(a.role, BodyRole::Gawk);
    }
    // The watch views the body.
    seconds(&mut app, 30.0);
    let viewed = told(&app, "viewed");
    eprintln!("viewed: {viewed:?}");
    assert_eq!(viewed.len(), 1, "the watch never viewed her");
    assert_eq!(viewed[0].target, Some(watchman));
    assert!(said(&app, watchman, BarkLine::StandBack));
    assert!(flat(pos(&app, watchman), FELL) < dead::KEEP_M + 0.8);
    // Her husband keeps his vigil on his knees after the view.
    let kneels = |app: &App| {
        app.world
            .get::<engine_world::animation::AnimationParams>(smith)
            .and_then(|a| a.values.get("mourn").copied())
    };
    assert_eq!(kneels(&app), Some(1.0), "the smith got up from her side");
    // Close enough that his hand rests on her (the `mourn` kneel lays it 0.52 m ahead).
    let d = flat(pos(&app, smith), FELL);
    assert!((0.3..0.8).contains(&d), "knelt {d:.2} m from her");
    // Nobody saw it: the watch asks, and no hue.
    assert!(said(&app, watchman, BarkLine::WhoDidThis));
    assert!(app.world.resource::<Crimes>().hues.is_empty());
    // The crowd drifts off.
    seconds(&mut app, dead::LINGER_S[1] + 10.0);
    for (k, &e) in people.iter().enumerate() {
        let a = at_body(&app, e).map(|a| a.role);
        eprintln!("later {} {a:?}", FOLK[k].0);
        assert!(
            matches!(
                a,
                None | Some(BodyRole::Kin | BodyRole::View | BodyRole::Priest)
            ),
            "{} stays",
            FOLK[k].0
        );
    }
}

#[test]
fn a_witness_names_the_killer_to_the_watch_and_the_hue_is_raised_for_murder() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let (wife, baker, watchman) = (
        who(&people, "wife"),
        who(&people, "baker"),
        who(&people, "watchman"),
    );
    // The baker saw the blow.
    app.world.resource_mut::<Word>().learn(
        baker,
        Known {
            culprit: player,
            crime: Crime::Assault,
            firsthand: true,
            since: 0.0,
        },
    );
    put(&mut app, player, DVec3::new(-10.0, 0.05, 32.0));
    put(&mut app, wife, FELL);
    put(&mut app, baker, FELL + DVec3::new(6.0, 0.0, 2.0));
    // Struck down where she stands (no step for her to go back to her place at the market).
    app.world.write_message(Died {
        entity: wife,
        killer: Some(player),
        cause: DamageKind::Slash,
        point: FELL,
    });
    seconds(&mut app, 0.5);
    // Known to the town: the assault is murder now.
    let m = told(&app, "murder");
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!((m[0].actor, m[0].target), (Some(player), Some(wife)));
    assert_eq!(
        app.world
            .resource::<Word>()
            .knows(baker, player)
            .map(|k| k.crime),
        Some(Crime::Murder)
    );
    seconds(&mut app, 60.0);
    let named = told(&app, "named");
    eprintln!("named: {named:?}");
    assert_eq!(named.len(), 1, "nobody named him");
    assert_eq!(named[0].actor, Some(player));
    assert_eq!(named[0].target, Some(watchman));
    assert_eq!(named[0].place, "npc.baker");
    seconds(&mut app, 1.0);
    let h = app.world.resource::<Crimes>().hue(player).cloned();
    assert_eq!(h.map(|h| h.crime), Some(Crime::Murder), "no hue for murder");
    let hue = told(&app, "hue");
    assert!(hue.iter().any(|e| e.item == "murder"), "{hue:?}");
    // A killer is cried as one: "Murder!", never "Stop, thief!".
    seconds(&mut app, 6.0);
    assert!(
        people.iter().all(|&e| !said(&app, e, BarkLine::HueAndCry)),
        "a murder cried as a theft"
    );
}

#[test]
fn killed_by_a_wolf_the_cry_is_for_help_and_nobody_is_hunted() {
    let (mut app, people, _) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let wife = who(&people, "wife");
    let wolf = app
        .world
        .spawn((
            Transform::from_translation(DVec3::new(60.0, 0.0, 60.0)),
            engine_npc::wildlife::Animal::new(engine_npc::wildlife::Species::Wolf),
        ))
        .id();
    app.world
        .resource_mut::<engine_npc::danger::Dangers>()
        .quiet = true;
    put(&mut app, wife, FELL);
    // Struck down where she stands (no step for her to go back to her place at the market).
    app.world.write_message(Died {
        entity: wife,
        killer: Some(wolf),
        cause: DamageKind::Pierce,
        point: FELL,
    });
    seconds(&mut app, 5.0);
    let found = told(&app, "found_dead");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].item, "beast");
    assert!(said(&app, found[0].target.unwrap(), BarkLine::FoundDead));
    seconds(&mut app, 40.0);
    assert!(told(&app, "murder").is_empty());
    assert!(app.world.resource::<Crimes>().hues.is_empty());
}

#[test]
fn the_household_mourns_at_home_when_the_body_is_taken_away() {
    let (mut app, people, _, wife) = killing(None);
    let smith = who(&people, "smith");
    seconds(&mut app, 50.0);
    assert!(told(&app, "viewed").len() == 1);
    // The game takes her away.
    app.world.despawn(wife);
    seconds(&mut app, 2.0);
    let m = told(&app, "mourn");
    eprintln!("mourn: {m:?}");
    assert!(m.iter().any(|e| e.target == Some(smith)), "{m:?}");
    assert!(m.iter().all(|e| e.place == "npc.wife"));
    // Home to the hearth, not back to the smithy.
    seconds(&mut app, 40.0);
    let st = app.world.get::<ResidentState>(smith).unwrap();
    eprintln!(
        "smith {:?} {:?} at {:.1}",
        st.activity,
        st.phase,
        pos(&app, smith)
    );
    assert_eq!(st.activity, Activity::Mourn);
    assert!(st.at_body.is_none());
    assert!(st.mourning.is_some());
    // Nobody stays at a body that is gone.
    for &e in &people {
        if e != wife {
            assert!(at_body(&app, e).is_none());
        }
    }
    assert!(app.world.resource::<Deaths>().bodies.is_empty());
    let _ = law::TALK_M;
}

#[test]
fn the_crowd_draws_more_the_bigger_it_is() {
    assert!((dead::drawn_chance(1) - 0.04).abs() < 1e-9);
    assert!(dead::drawn_chance(15) > 0.38 && dead::drawn_chance(15) < 0.45);
    assert!(dead::drawn_chance(5) > dead::drawn_chance(2));
    assert!(dead::drawn_chance(100) <= 0.6);
}
