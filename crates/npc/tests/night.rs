//! The night (`engine_npc::watch`): the night watch walks its round of posts with a lantern,
//! stops at each and looks about, and calls the hour; it asks a stranger abroad after dark
//! who goes there, lets one who answers pass and marks one who walks off; a noise in the night
//! brings the sleepers in the nearest house to their door with a light, and back to bed after.

mod town;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::days::{Activity, Phase, Resident, ResidentState};
use engine_npc::watch::{ASK_EVERY_S, LOOK_OUT_S, Night, PAUSE_S};
use engine_world::{NoiseEvent, SpotKind, StoryEvent};
use town::*;

/// The day watchman's post in the lane by the market.
const POST: DVec3 = DVec3::new(-3.0, 0.0, 9.0);
/// The night watch's round: the lane east, the market's far side, the lane west.
const ROUND: [DVec3; 3] = [
    DVec3::new(10.0, 0.0, 8.0),
    DVec3::new(2.0, 0.0, 20.0),
    DVec3::new(-12.0, 0.0, 8.0),
];

fn activity(app: &App, e: Entity) -> Activity {
    app.world.get::<ResidentState>(e).unwrap().activity
}

fn said(app: &App, who: Entity, line: BarkLine) -> bool {
    app.world
        .resource::<Barks>()
        .said
        .iter()
        .any(|b| b.speaker == who && b.line == line)
}

fn lit(app: &App, who: Entity) -> bool {
    app.world
        .resource::<Night>()
        .lanterns
        .iter()
        .any(|l| l.0 == who)
}

/// The town at `hour` with a night watchman whose round is [`ROUND`].
fn night_town(hour: f64) -> (App, Vec<Entity>, Entity, Entity) {
    let (mut app, people, player) = settled_town(0, hour, POST);
    for (k, at) in ROUND.iter().enumerate() {
        spot(
            &mut app,
            *at,
            SpotKind::Post,
            "npc.bellman",
            &format!("town.watch.round{k}"),
        );
    }
    let bellman = app
        .world
        .spawn((
            Transform::from_translation(DVec3::new(-6.0, 0.0, 8.0)),
            Resident::living("npc.bellman", "night watchman", "town.watch", "town.watch"),
        ))
        .id();
    // The player indoors at the inn, out of the way.
    put(&mut app, player, DVec3::new(29.0, 0.05, 0.0));
    seconds(&mut app, 1.0);
    (app, people, player, bellman)
}

#[test]
fn the_night_watch_walks_its_round_with_a_lantern_and_calls_the_hour() {
    let (mut app, _, _, bellman) = night_town(23.05);
    let mut visits: Vec<(usize, f64)> = Vec::new();
    let mut t = 0.0;
    let mut lit_out = 0;
    let mut steps = 0;
    for _ in 0..(150 * 60) {
        app.update();
        t += 1.0 / 60.0;
        let p = pos(&app, bellman);
        if let Some(k) = ROUND.iter().position(|r| flat(*r, p) < 0.8)
            && visits.last().is_none_or(|v| v.0 != k)
        {
            visits.push((k, t));
        }
        steps += 1;
        if lit(&app, bellman) {
            lit_out += 1;
        }
    }
    eprintln!("visits {visits:?}");
    assert!(visits.len() >= 4, "no round: {visits:?}");
    // Round the ring, each in turn.
    for w in visits.windows(2) {
        assert_eq!(w[1].0, (w[0].0 + 1) % 3, "out of turn: {visits:?}");
        assert!(w[1].1 - w[0].1 >= PAUSE_S * 0.8, "no stop at a post");
    }
    assert_eq!(activity(&app, bellman), Activity::Guard);
    assert!(
        lit_out * 10 >= steps * 9,
        "no lantern ({lit_out} of {steps})"
    );
    let hour = told(&app, "hour");
    assert_eq!(hour.len(), 1, "{hour:?}");
    assert_eq!(hour[0].amount, 23.0);
    assert_eq!(hour[0].target, Some(bellman));
    assert!(said(&app, bellman, BarkLine::Hour));
    // Its light is a lamp in its hand.
    let night = app.world.resource::<Night>();
    let light = night.lanterns.iter().find(|l| l.0 == bellman).unwrap().1;
    assert!(app.world.get::<engine_render::PointLight>(light).is_some());
    assert_eq!(
        app.world.get::<ChildOf>(light).map(|c| c.parent()),
        Some(bellman)
    );
}

#[test]
fn the_watch_asks_a_stranger_abroad_who_goes_there_and_lets_one_who_answers_pass() {
    let (mut app, _, player, bellman) = night_town(23.3);
    // Out in the lane, where the round passes.
    let at = DVec3::new(-8.0, 0.05, 11.0);
    let mut asked = None;
    for k in 0..(60 * 60) {
        put(&mut app, player, at);
        app.update();
        if !told(&app, "challenge").is_empty() {
            asked = Some(k as f64 / 60.0);
            break;
        }
    }
    let asked = asked.expect("never asked");
    let c = told(&app, "challenge");
    assert_eq!(c[0].actor, Some(player));
    assert_eq!(c[0].target, Some(bellman));
    let d = flat(pos(&app, bellman), at);
    eprintln!("asked after {asked:.1} s, {d:.1} m off");
    assert!(d < 2.4, "asked from {d:.1} m");
    assert_eq!(activity(&app, bellman), Activity::Challenge);
    assert!(said(&app, bellman, BarkLine::Challenge));
    assert!(lit(&app, bellman));
    app.world.write_message(StoryEvent {
        kind: "answered".into(),
        actor: Some(player),
        ..Default::default()
    });
    seconds(&mut app, 2.0);
    let passed = told(&app, "passed");
    assert_eq!(passed.len(), 1);
    assert_eq!(passed[0].target, Some(bellman));
    seconds(&mut app, 10.0);
    assert_eq!(activity(&app, bellman), Activity::Guard, "never went back");
    // Not asked again soon.
    for _ in 0..(40 * 60) {
        put(&mut app, player, at);
        app.update();
    }
    assert_eq!(told(&app, "challenge").len(), 1);
    const { assert!(ASK_EVERY_S > 40.0) };
}

#[test]
fn one_who_walks_off_from_the_watch_evades_it_and_by_day_nobody_is_asked() {
    let (mut app, _, player, bellman) = night_town(23.3);
    let at = DVec3::new(-8.0, 0.05, 11.0);
    for _ in 0..(60 * 60) {
        put(&mut app, player, at);
        app.update();
        if !told(&app, "challenge").is_empty() {
            break;
        }
    }
    assert_eq!(told(&app, "challenge").len(), 1);
    put(&mut app, player, DVec3::new(-8.0, 0.05, 40.0));
    seconds(&mut app, 1.0);
    let ev = told(&app, "evaded");
    assert_eq!(ev.len(), 1);
    assert_eq!(ev[0].actor, Some(player));
    assert_eq!(ev[0].target, Some(bellman));
    // By day the watch has nothing to ask.
    let (mut app, people, player) = settled_town(1, 10.0, POST);
    let watchman = who(&people, "watchman");
    for _ in 0..(20 * 60) {
        let w = pos(&app, watchman);
        put(&mut app, player, w + DVec3::new(3.0, 0.05, 2.0));
        app.update();
    }
    assert!(told(&app, "challenge").is_empty());
}

#[test]
fn a_noise_in_the_night_brings_the_sleepers_to_their_door_with_a_light() {
    let (mut app, people, _, _) = night_town(1.0);
    let (smith, wife) = (who(&people, "smith"), who(&people, "wife"));
    for e in [smith, wife] {
        let st = app.world.get::<ResidentState>(e).unwrap();
        assert_eq!((st.activity, st.phase), (Activity::Sleep, Phase::Using));
    }
    // A footstep in the lane wakes nobody.
    app.world.write_message(NoiseEvent {
        position: DVec3::new(-20.0, 0.0, 7.0),
        radius: 5.0,
        source: None,
    });
    seconds(&mut app, 1.0);
    assert!(told(&app, "roused").is_empty());
    // A crash outside the smith's door.
    app.world.write_message(NoiseEvent {
        position: DVec3::new(-20.0, 0.0, 7.0),
        radius: 25.0,
        source: None,
    });
    seconds(&mut app, 8.0);
    let roused: Vec<Entity> = told(&app, "roused")
        .iter()
        .filter_map(|e| e.target)
        .collect();
    eprintln!("roused {}", roused.len());
    for e in [smith, wife] {
        assert!(roused.contains(&e), "slept through it");
        let p = pos(&app, e);
        let r = app.world.get::<Resident>(e).unwrap().id.clone();
        eprintln!("{r} at {p:.1}");
        assert_eq!(activity(&app, e), Activity::Roused);
        // Just inside its door (x -20, z 3.7), looking out.
        assert!(
            flat(p, DVec3::new(-20.0, 0.0, 3.0)) < 1.6,
            "{r} not at the door"
        );
        assert!(lit(&app, e), "{r} has no light");
    }
    assert!(said(&app, smith, BarkLine::WhoThere) || said(&app, wife, BarkLine::WhoThere));
    // Back to bed.
    seconds(&mut app, LOOK_OUT_S + 15.0);
    for e in [smith, wife] {
        let st = app.world.get::<ResidentState>(e).unwrap();
        assert_eq!(st.activity, Activity::Sleep);
        assert!(!lit(&app, e));
    }
    // Those far off slept on.
    let baker = who(&people, "baker");
    assert!(!roused.contains(&baker));
}

#[test]
fn the_watch_held_on_an_errand_out_of_doors_after_dark_keeps_its_lantern_lit() {
    use engine_npc::errands::{Errand, Task};
    let (mut app, _, _, bellman) = night_town(23.3);
    // The game holds him in the lane (a word with someone, walking them to the lockup).
    let at = DVec3::new(-8.0, 0.0, 11.0);
    let mut er = Errand::new(Task::GoTo {
        at,
        facing: None,
        action: String::new(),
    });
    er.name = "law.night".into();
    app.world.entity_mut(bellman).insert(er);
    seconds(&mut app, 20.0);
    assert!(flat(pos(&app, bellman), at) < 1.0, "never got there");
    assert_eq!(activity(&app, bellman), Activity::Errand);
    assert!(lit(&app, bellman), "standing in the dark");
}

#[test]
fn a_stranger_in_a_watch_coat_is_let_by_and_the_story_hears_of_it() {
    let (mut app, _, player, bellman) = night_town(23.3);
    app.world.write_message(StoryEvent {
        kind: "disguise".into(),
        actor: Some(player),
        item: "watch".into(),
        amount: 0.9,
        ..Default::default()
    });
    let at = DVec3::new(-8.0, 0.05, 11.0);
    for _ in 0..(60 * 60) {
        put(&mut app, player, at);
        app.update();
        if !told(&app, "passed_as").is_empty() {
            break;
        }
    }
    let p = told(&app, "passed_as");
    assert_eq!(p.len(), 1, "never let by: {p:?}");
    assert_eq!((p[0].actor, p[0].target), (Some(player), Some(bellman)));
    assert!(told(&app, "challenge").is_empty(), "asked who goes there");
    // Once a night.
    for _ in 0..(60 * 5) {
        put(&mut app, player, at);
        app.update();
    }
    assert_eq!(told(&app, "passed_as").len(), 1);
}
