//! Rope ferries: townsfolk queue at the landing, call the punt over, ride it across and walk on;
//! a ferryman works it in his hours (`engine_npc::ferry`).

mod town;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::days::{Activity, Block, Resident, Schedule};
use engine_npc::ferry::{Ferries, Ferry};
use engine_npc::nav::NavLinks;
use engine_world::animation::AnimationParams;
use engine_world::{GameClock, SimulationFocus, SpotKind};
use town::{app, flat, pos, seconds, solid, spot};

/// Someone who works at a bench at `from` until 10 and at one at `to` after.
fn walker(app: &mut App, id: &str, from: DVec3, to: DVec3) -> Entity {
    spot(app, from, SpotKind::Workbench, id, &format!("here.{id}"));
    spot(app, to, SpotKind::Workbench, id, &format!("there.{id}"));
    let schedule = Schedule {
        blocks: vec![
            Block::new(6.0, 10.0, Activity::Work).in_room("here."),
            Block::new(10.0, 22.0, Activity::Work).in_room("there."),
        ],
        week: 7,
    };
    app.world
        .spawn((
            Transform::from_translation(from),
            Resident::new(id, schedule),
        ))
        .id()
}

/// A river 12 m wide (z -6..6) with no bridge, and a rope ferry over it at x 0: landings at
/// z -7 and 7, the punt moored 2.5 m out from each.
fn river(app: &mut App, seats: usize, ferryman: Option<Entity>) -> Entity {
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(1, 9.9)
    });
    app.world.resource_mut::<engine_npc::chat::Chats>().quiet = true;
    app.world.spawn((
        Transform::from_translation(DVec3::new(90.0, 0.0, 0.0)),
        SimulationFocus::default(),
    ));
    solid(
        app,
        DVec3::new(-40.0, 0.0, -6.0),
        DVec3::new(40.0, 1.2, 6.0),
    );
    let ferry = Ferry {
        seats,
        ferryman,
        ..Ferry::between(DVec3::new(0.0, 0.0, -7.0), DVec3::new(0.0, 0.0, 7.0), 2.5)
    };
    app.world
        .spawn((Transform::from_translation(ferry.docks[0]), ferry))
        .id()
}

/// Settle everyone at their first bench, then strike ten.
fn go(app: &mut App) {
    seconds(app, 1.0);
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(1, 10.02)
    });
}

#[test]
fn one_waits_at_the_landing_rides_the_punt_over_and_walks_on() {
    let mut app = app();
    let ferry = river(&mut app, 6, None);
    let ann = walker(
        &mut app,
        "npc.ann",
        DVec3::new(1.0, 0.0, -13.0),
        DVec3::new(-1.0, 0.0, 13.0),
    );
    go(&mut app);
    let mut rode = false;
    let mut queued = false;
    let mut in_river_off_punt = 0;
    let mut over_at = None;
    for k in 0..(60 * 120) {
        app.update();
        let p = pos(&app, ann);
        let ferries = app.world.resource::<Ferries>();
        let aboard = ferries.riders(ferry).contains(&ann);
        rode |= aboard;
        queued |= ferries.queue(ferry, 0).contains(&ann);
        let (raft, _) = ferries.raft(ferry).unwrap();
        if p.z.abs() < 5.5 && flat(p, raft) > 2.5 {
            in_river_off_punt += 1;
        }
        if flat(p, DVec3::new(-1.0, 0.0, 13.0)) < 0.6 {
            over_at = Some(k as f64 / 60.0);
            break;
        }
    }
    let ferries = app.world.resource::<Ferries>();
    eprintln!(
        "over at {over_at:?}, crossings {}, queued {queued}, rode {rode}",
        ferries.crossings(ferry)
    );
    assert!(queued, "she waited at the landing");
    assert!(rode, "she rode the punt");
    assert!(over_at.is_some(), "she got over: at {:.1}", pos(&app, ann));
    assert_eq!(in_river_off_punt, 0, "never in the river off the punt");
    assert!(ferries.crossings(ferry) >= 1);
    let (raft, _) = ferries.raft(ferry).unwrap();
    assert!(raft.z > 4.0, "the punt lies at the far landing: {raft:.1}");
    let t = app.world.get::<Transform>(ferry).unwrap().translation;
    assert!(t.distance(raft) < 1e-6, "the punt's transform follows it");
}

#[test]
fn six_for_a_punt_of_four_go_over_in_two_trips() {
    let mut app = app();
    let ferry = river(&mut app, 4, None);
    let people: Vec<Entity> = (0..6)
        .map(|k| {
            let x = -3.0 + k as f64 * 1.2;
            walker(
                &mut app,
                &format!("npc.walker{k}"),
                DVec3::new(x, 0.0, -11.0 - (k % 2) as f64 * 1.5),
                DVec3::new(x, 0.0, 12.0 + (k % 2) as f64 * 1.5),
            )
        })
        .collect();
    go(&mut app);
    let mut most = 0;
    let mut all_over = None;
    for k in 0..(60 * 240) {
        app.update();
        let ferries = app.world.resource::<Ferries>();
        most = most.max(ferries.riders(ferry).len());
        if people.iter().all(|&e| pos(&app, e).z > 9.0) {
            all_over = Some(k as f64 / 60.0);
            break;
        }
    }
    let ferries = app.world.resource::<Ferries>();
    eprintln!(
        "all over at {all_over:?}, most aboard {most}, crossings {}",
        ferries.crossings(ferry)
    );
    assert!(most <= 4, "never more aboard than it takes: {most}");
    assert_eq!(most, 4, "a full punt the first time");
    assert!(all_over.is_some(), "all six got over");
    assert!(
        ferries.crossings(ferry) >= 3,
        "over, back for the rest, over again"
    );
}

#[test]
fn the_ferryman_answers_a_call_from_the_far_bank_and_goes_home_at_the_end_of_his_day() {
    let mut app = app();
    // The ferryman works by the south landing from 6 to 18 and goes home after.
    spot(
        &mut app,
        DVec3::new(1.5, 0.0, -7.5),
        SpotKind::Workbench,
        "npc.ferryman",
        "ferry.landing",
    );
    spot(
        &mut app,
        DVec3::new(6.0, 0.0, -15.0),
        SpotKind::Workbench,
        "npc.ferryman",
        "home.ferryman",
    );
    let fm = app
        .world
        .spawn((
            Transform::from_translation(DVec3::new(1.5, 0.0, -7.5)),
            Resident::new(
                "npc.ferryman",
                Schedule {
                    blocks: vec![
                        Block::new(6.0, 18.0, Activity::Work).in_room("ferry."),
                        Block::new(18.0, 22.0, Activity::Work).in_room("home."),
                    ],
                    week: 7,
                },
            ),
            AnimationParams::default(),
        ))
        .id();
    let ferry = river(&mut app, 6, Some(fm));
    // Bert on the north bank wants to be south.
    let bert = walker(
        &mut app,
        "npc.bert",
        DVec3::new(-1.0, 0.0, 12.0),
        DVec3::new(-1.0, 0.0, -13.0),
    );
    go(&mut app);
    let mut called = false;
    let mut coming = false;
    let mut hauled = false;
    let mut over = None;
    for k in 0..(60 * 150) {
        app.update();
        for b in &app.world.resource::<Barks>().said {
            called |= b.line == BarkLine::Ferry && b.speaker == bert;
            coming |= b.line == BarkLine::Coming && b.speaker == fm;
        }
        hauled |= app.world.get::<AnimationParams>(fm).unwrap().get("haul") > 0.5;
        if flat(pos(&app, bert), DVec3::new(-1.0, 0.0, -13.0)) < 0.6 {
            over = Some(k as f64 / 60.0);
            break;
        }
    }
    eprintln!("bert over at {over:?}, called {called}, coming {coming}, hauled {hauled}");
    assert!(app.world.resource::<Ferries>().running(ferry));
    assert!(called, "Bert called the punt over");
    assert!(coming, "the ferryman answered");
    assert!(hauled, "the ferryman hauled");
    assert!(over.is_some(), "Bert got over: {:.1}", pos(&app, bert));
    assert!(!app.world.resource::<NavLinks>().ferries.is_empty());
    // Six o'clock: the ferryman's day is done.
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(1, 18.02)
    });
    seconds(&mut app, 40.0);
    let ferries = app.world.resource::<Ferries>();
    assert!(!ferries.running(ferry), "the ferry stops out of his hours");
    assert!(!ferries.busy(fm), "he is ashore");
    assert!(
        app.world.resource::<NavLinks>().ferries.is_empty(),
        "and the way over is gone"
    );
    let (raft, _) = ferries.raft(ferry).unwrap();
    assert!(raft.z < -4.0, "the punt lies at his own bank: {raft:.1}");
    assert!(
        pos(&app, fm).z < -7.5,
        "he walks off home: {:.1}",
        pos(&app, fm)
    );
}
