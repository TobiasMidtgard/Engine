//! The stocks: the court's petty culprit is walked to the stocks by a guard and locked in, the
//! town stands round, jeers and pelts them, their kin bring water, an elder calls "Enough!",
//! and after the sentence they are let out (`engine_npc::stocks`). The hero, sentenced, is
//! fetched and pelted the same, and a fine paid lets them out early.

mod town;

use std::collections::HashSet;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::days::{Activity, Block, Resident, ResidentState, Schedule};
use engine_npc::stocks::{ENOUGH_S, STOCKS_H, Stocks};
use engine_world::animation::AnimationParams;
use engine_world::{GameClock, SimulationFocus, SpotKind, StoryEvent, WeatherState};
use town::{app, flat, pos, seconds, spot, told, yard};

/// Where the one in the stocks sits, facing south (+Z) over the square.
const STOCKS: DVec3 = DVec3::new(0.0, 0.0, -5.0);

struct Square {
    app: App,
    culprit: Entity,
    guard: Entity,
    kin: Entity,
    elder: Entity,
    child: Entity,
    folk: Vec<Entity>,
}

fn person(app: &mut App, id: &str, groups: &[&str], block: Block, at: DVec3) -> Entity {
    let mut r = Resident::new(
        id,
        Schedule {
            blocks: vec![block],
            week: 7,
        },
    );
    r.groups.extend(groups.iter().map(|g| g.to_string()));
    app.world
        .spawn((
            Transform::from_translation(at),
            r,
            AnimationParams::default(),
        ))
        .id()
}

/// Noon on the square: the stocks at its north side, the watchman at his post across it, six
/// townsfolk and a child about the square, the culprit's wife at the well, the old priest on
/// the bench; the culprit (the miller) just out of the court at the east end. `timescale` game
/// seconds a second.
fn square(timescale: f64) -> Square {
    let mut app = app();
    app.insert_resource(GameClock {
        timescale,
        ..GameClock::at(3, 12.0)
    });
    app.world.resource_mut::<engine_npc::chat::Chats>().quiet = true;
    app.world
        .resource_mut::<engine_npc::market::Markets>()
        .quiet = true;
    app.world.spawn((
        Transform::from_translation(DVec3::new(0.0, 0.0, 90.0)),
        SimulationFocus::default(),
    ));
    yard(
        &mut app,
        "square",
        DVec3::new(0.0, 1.5, 0.0),
        Vec3::new(14.0, 1.5, 10.0),
    );
    let s = spot(
        &mut app,
        STOCKS,
        SpotKind::Other("stocks".into()),
        "",
        "square",
    );
    app.world.get_mut::<Transform>(s).unwrap().rotation =
        Quat::from_rotation_y(std::f32::consts::PI);
    for k in 0..10 {
        spot(
            &mut app,
            DVec3::new(-9.0 + k as f64 * 2.0, 0.0, 7.0),
            SpotKind::Lean,
            "",
            "square",
        );
    }
    spot(
        &mut app,
        DVec3::new(10.0, 0.0, 4.0),
        SpotKind::Post,
        "npc.watchman",
        "square",
    );
    let idle = || {
        Block::new(8.0, 20.0, Activity::Wander)
            .in_room("square")
            .at([SpotKind::Lean])
    };
    let culprit = person(
        &mut app,
        "npc.miller",
        &["household.miller", "trade.farmer"],
        idle(),
        DVec3::new(12.0, 0.0, -2.0),
    );
    let guard = person(
        &mut app,
        "npc.watchman",
        &["trade.guard"],
        Block::new(0.0, 24.0, Activity::Guard).in_room("square"),
        DVec3::new(10.0, 0.0, 4.0),
    );
    let kin = person(
        &mut app,
        "npc.millers_wife",
        &["household.miller", "trade.homemaker"],
        idle(),
        DVec3::new(-8.0, 0.0, 8.0),
    );
    let elder = person(
        &mut app,
        "npc.priest",
        &["trade.priest"],
        idle(),
        DVec3::new(-12.0, 0.0, 9.0),
    );
    let child = person(
        &mut app,
        "npc.tom",
        &["household.smith", "trade.child"],
        idle(),
        DVec3::new(6.0, 0.0, 9.0),
    );
    let folk = (0..6)
        .map(|k| {
            person(
                &mut app,
                &format!("npc.town{k}"),
                &["trade.labourer"],
                idle(),
                DVec3::new(-10.0 + k as f64 * 4.0, 0.0, 9.5),
            )
        })
        .collect();
    seconds(&mut app, 6.0);
    Square {
        app,
        culprit,
        guard,
        kin,
        elder,
        child,
        folk,
    }
}

fn sentence(app: &mut App, who: Entity, crime: &str) {
    app.world.write_message(StoryEvent {
        kind: "punished".into(),
        actor: Some(who),
        item: crime.into(),
        ..Default::default()
    });
}

#[test]
fn the_culprit_is_walked_to_the_stocks_and_the_town_jeers_and_pelts_them() {
    let Square {
        mut app,
        culprit,
        guard,
        kin,
        elder,
        child,
        folk,
    } = square(1.0);
    sentence(&mut app, culprit, "theft");
    // Walked there with the watchman at their elbow, and locked in.
    let mut beside = 0;
    for _ in 0..40 {
        seconds(&mut app, 0.5);
        let st = app.world.resource::<Stocks>();
        if st.held(culprit) {
            break;
        }
        if st.escorting(guard) && flat(pos(&app, guard), pos(&app, culprit)) < 2.5 {
            beside += 1;
        }
    }
    let st = app.world.resource::<Stocks>();
    assert!(st.held(culprit), "locked in");
    assert!(beside >= 4, "the watchman walked beside them: {beside}");
    assert!(flat(pos(&app, culprit), STOCKS) < 0.8);
    let locked = told(&app, "stocks");
    assert_eq!(locked.len(), 1, "{locked:?}");
    assert_eq!(locked[0].target, Some(guard), "the watchman locked them in");
    assert_eq!(locked[0].item, "theft");
    // The town comes to look, stands in front, jeers and throws.
    let mut most = 0;
    let mut facing = 0;
    let mut child_threw = false;
    let mut kin_jeered = false;
    let mut posed = 0;
    let mut jeered = false;
    let mut enough = None;
    let mut thrown_after_enough = Vec::new();
    let locked_said = {
        let barks = app.world.resource::<Barks>();
        barks.by(guard, 0.0).any(|b| b.line == BarkLine::InYouGo)
    };
    for _ in 0..120 {
        seconds(&mut app, 1.0);
        let barks = app.world.resource::<Barks>();
        jeered |= folk
            .iter()
            .any(|&f| barks.by(f, 0.0).any(|b| b.line == BarkLine::Jeer));
        if enough.is_none() {
            enough = barks
                .by(elder, 0.0)
                .find(|b| b.line == BarkLine::Enough)
                .map(|b| b.time);
        }
        let st = app.world.resource::<Stocks>();
        for p in st.pelts() {
            if !thrown_after_enough.contains(&p.thrown) {
                thrown_after_enough.push(p.thrown);
            }
        }
        let sentence = st.sentence_of(culprit).unwrap();
        most = most.max(st.crowd(culprit));
        for &f in &folk {
            let at = pos(&app, f);
            if st.looking_on(f) && flat(at, STOCKS) < 6.0 {
                assert!(at.z > STOCKS.z + 2.0, "in front of the stocks: {at}");
                let face = app.world.get::<Transform>(f).unwrap().rotation * Vec3::NEG_Z;
                let to = (STOCKS - at).with_y(0.0).normalize().as_vec3();
                if face.dot(to) > 0.8 {
                    facing += 1;
                }
                assert_eq!(
                    app.world.get::<ResidentState>(f).unwrap().activity,
                    Activity::Jeer
                );
                // The body shakes its fist (tests/stocks.rs is the animation's cue).
                let an = app.world.get::<AnimationParams>(f).unwrap();
                assert_eq!(an.values.get("jeer").copied(), Some(1.0));
            }
        }
        child_threw |= st.pelts().iter().any(|p| p.by == child);
        kin_jeered |= st.looking_on(kin);
        let an = app.world.get::<AnimationParams>(culprit).unwrap();
        if an.values.get("stocks").copied().unwrap_or(0.0) == 1.0 {
            posed += 1;
        }
        assert!(sentence.held());
    }
    assert!(most >= 5, "a crowd: {most}");
    assert!(facing >= 20, "facing the stocks: {facing}");
    assert!(posed >= 100, "head and hands in the boards: {posed}");
    assert!(child_threw, "the child threw");
    assert!(!kin_jeered, "the household never jeers");
    let pelts = told(&app, "pelt");
    let hits = pelts.iter().filter(|p| p.amount == 1.0).count();
    let throwers: HashSet<Entity> = pelts.iter().filter_map(|p| p.actor).collect();
    eprintln!(
        "pelts {} hits {hits} throwers {} crowd {most}",
        pelts.len(),
        throwers.len()
    );
    assert!(pelts.len() >= 8, "pelted: {}", pelts.len());
    assert!(hits >= 3 && hits < pelts.len(), "some hit, some miss");
    assert!(throwers.len() >= 4, "{throwers:?}");
    assert!(pelts.iter().all(|p| p.target == Some(culprit)));
    // The wife brought water; the priest called "Enough!".
    let water = told(&app, "water");
    assert_eq!(water.len(), 1, "{water:?}");
    assert_eq!(water[0].actor, Some(kin));
    assert!(jeered, "jeers");
    assert!(locked_said, "\"In you go\"");
    let enough = enough.expect("the priest called \"Enough!\"");
    assert!(
        thrown_after_enough
            .iter()
            .all(|&t| t < enough || t > enough + ENOUGH_S),
        "no throwing for a while after \"Enough!\" at {enough}: {thrown_after_enough:?}"
    );
}

#[test]
fn after_the_sentence_they_are_let_out_and_go_back_to_their_day() {
    let Square {
        mut app, culprit, ..
    } = square(120.0);
    sentence(&mut app, culprit, "theft");
    let secs = STOCKS_H * 3600.0 / 120.0;
    seconds(&mut app, 20.0);
    assert!(app.world.resource::<Stocks>().held(culprit));
    seconds(&mut app, secs);
    assert!(
        app.world
            .resource::<Stocks>()
            .sentence_of(culprit)
            .is_none()
    );
    let freed = told(&app, "freed");
    assert_eq!(freed.len(), 1, "{freed:?}");
    assert_eq!(freed[0].actor, Some(culprit));
    seconds(&mut app, 10.0);
    let st = app.world.get::<ResidentState>(culprit).unwrap();
    assert_eq!(st.activity, Activity::Wander);
    let an = app.world.get::<AnimationParams>(culprit).unwrap();
    assert_eq!(an.values.get("stocks").copied().unwrap_or(0.0), 0.0);
    assert!(
        app.world.resource::<Stocks>().sentences().is_empty(),
        "nobody left in"
    );
}

#[test]
fn a_hanging_crime_or_rain_brings_no_crowd() {
    // Murder is not the stocks' business.
    let Square {
        mut app, culprit, ..
    } = square(1.0);
    sentence(&mut app, culprit, "murder");
    seconds(&mut app, 20.0);
    assert!(
        app.world
            .resource::<Stocks>()
            .sentence_of(culprit)
            .is_none()
    );
    // In the rain they sit it out alone.
    let Square {
        mut app,
        culprit,
        folk,
        ..
    } = square(1.0);
    app.world.resource_mut::<WeatherState>().precipitation_mm_h = 6.0;
    sentence(&mut app, culprit, "theft");
    seconds(&mut app, 60.0);
    let st = app.world.resource::<Stocks>();
    assert!(st.sentence_of(culprit).is_some());
    assert!(folk.iter().all(|&f| !st.looking_on(f)));
    assert!(told(&app, "pelt").is_empty());
}

#[test]
fn the_hero_sentenced_is_fetched_and_pelted_and_a_fine_paid_lets_them_out() {
    let Square {
        mut app,
        guard,
        folk,
        ..
    } = square(1.0);
    // Not one of the townsfolk: a body the game moves.
    let hero = app
        .world
        .spawn((
            Name::new("the hero"),
            Transform::from_translation(DVec3::new(-12.0, 0.0, -1.0)),
        ))
        .id();
    sentence(&mut app, hero, "theft");
    // The game walks them where the stocks say: they wait for the watchman, then go.
    let (mut waited, mut beside) = (0, 0);
    for _ in 0..(60 * 40) {
        app.update();
        let st = app.world.resource::<Stocks>();
        if st.held(hero) {
            break;
        }
        let Some(to) = st.heading(hero) else { continue };
        let s = st.sentence_of(hero).unwrap();
        waited += s.waiting() as u32;
        if st.escorting(guard) && !s.waiting() && flat(pos(&app, guard), pos(&app, hero)) < 2.5 {
            beside += 1;
        }
        let mut t = app.world.get_mut::<Transform>(hero).unwrap();
        let d = (to - t.translation).with_y(0.0);
        t.translation += d.clamp_length_max(1.2 / 60.0);
    }
    let st = app.world.resource::<Stocks>();
    assert!(st.held(hero), "locked in");
    assert!(waited > 60, "waited to be fetched: {waited}");
    assert!(beside > 60, "walked there with the watchman: {beside}");
    let locked = told(&app, "stocks");
    assert_eq!(locked.len(), 1, "{locked:?}");
    assert_eq!(locked[0].actor, Some(hero));
    assert_eq!(locked[0].target, Some(guard));
    // The town comes and pelts them.
    seconds(&mut app, 60.0);
    let st = app.world.resource::<Stocks>();
    assert!(st.crowd(hero) >= 3, "a crowd: {}", st.crowd(hero));
    assert!(folk.iter().any(|&f| st.looking_on(f)));
    let pelts = told(&app, "pelt");
    assert!(pelts.len() >= 3, "pelted: {}", pelts.len());
    assert!(pelts.iter().all(|p| p.target == Some(hero)));
    // A fine paid: out at once, and the crowd goes.
    app.world.resource_mut::<Stocks>().release(hero);
    seconds(&mut app, 0.5);
    let st = app.world.resource::<Stocks>();
    assert!(st.sentence_of(hero).is_none() && st.heading(hero).is_none());
    assert_eq!(st.crowd(hero), 0);
    assert!(!folk.iter().any(|&f| st.looking_on(f)));
    let freed = told(&app, "freed");
    assert_eq!(freed.len(), 1, "{freed:?}");
    assert_eq!(freed[0].actor, Some(hero));
    assert_eq!(freed[0].place, "early");
    seconds(&mut app, 10.0);
    for &f in &folk {
        assert_ne!(
            app.world.get::<ResidentState>(f).unwrap().activity,
            Activity::Jeer
        );
    }
}
