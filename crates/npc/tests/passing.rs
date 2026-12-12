//! Passing in the street: townsfolk step round each other, keep to the right, and give way
//! at a narrow way (`engine_npc::passing`).

mod town;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::days::{Activity, Block, Resident, Schedule};
use engine_npc::passing::Passing;
use engine_world::{GameClock, SimulationFocus, SpotKind};
use town::{app, pos, seconds, solid, spot};

/// Someone who works at a bench at `from` until 10 and at one at `to` after (the street's clock
/// starts just before 10: see [`go`]).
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

/// Settle everyone at their first bench, then strike ten: off they go.
fn go(app: &mut App) {
    seconds(app, 1.0);
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(1, 10.02)
    });
}

fn street() -> App {
    let mut app = app();
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(1, 9.9)
    });
    // They pass without stopping to talk (the chats would stop two who meet).
    app.world.resource_mut::<engine_npc::chat::Chats>().quiet = true;
    // The player far off to the side (near enough that the street is lived, too far to be
    // looked at).
    app.world.spawn((
        Transform::from_translation(DVec3::new(90.0, 0.0, 0.0)),
        SimulationFocus::default(),
    ));
    app
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// Two walk the same line from opposite ends; the closest they come, and how far apart across
/// the line (A's +X side minus B's) they were then.
fn head_on(quiet: bool) -> (f64, f64, bool) {
    let mut app = street();
    app.world.resource_mut::<Passing>().quiet = quiet;
    let a = walker(
        &mut app,
        "npc.ann",
        DVec3::new(0.0, 0.0, 11.0),
        DVec3::new(0.0, 0.0, -11.0),
    );
    let b = walker(
        &mut app,
        "npc.bert",
        DVec3::new(0.0, 0.0, -11.0),
        DVec3::new(0.0, 0.0, 11.0),
    );
    go(&mut app);
    let mut closest = f64::MAX;
    let mut across = 0.0;
    for _ in 0..(60 * 30) {
        app.update();
        let (pa, pb) = (pos(&app, a), pos(&app, b));
        let d = flat(pa, pb);
        if d < closest {
            closest = d;
            across = pa.x - pb.x;
        }
    }
    let arrived = pos(&app, a).z < -9.5 && pos(&app, b).z > 9.5;
    (closest, across, arrived)
}

#[test]
fn two_meeting_head_on_step_round_each_other_to_the_right() {
    let (before, _, _) = head_on(true);
    let (closest, across, arrived) = head_on(false);
    eprintln!(
        "walking straight: {before:.2} m; stepping round: {closest:.2} m, {across:.2} m across"
    );
    assert!(
        before < 0.3,
        "walking straight they walk into each other: {before:.2}"
    );
    assert!(closest > 0.55, "they step round each other: {closest:.2} m");
    // Ann walks toward -Z: her right is +X. Bert toward +Z: his right is -X.
    assert!(across > 0.4, "each keeps to its right: {across:.2}");
    assert!(arrived, "both got where they were going");
}

/// A river (6 m wide) across the way with one narrow bridge over it (1.6 m between its
/// rails): walls the walkers can't climb, a gap they can.
fn river(app: &mut App) {
    let w = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
    solid(app, w(-24.0, 0.0, -3.0), w(-0.8, 1.2, 3.0));
    solid(app, w(0.8, 0.0, -3.0), w(24.0, 1.2, 3.0));
}

#[test]
fn at_a_narrow_bridge_the_one_further_off_stands_aside_and_waits() {
    let mut app = street();
    river(&mut app);
    // Ann is nearer her end of the bridge than Bert is his.
    let ann = walker(
        &mut app,
        "npc.ann",
        DVec3::new(-1.5, 0.0, 9.0),
        DVec3::new(1.5, 0.0, -12.0),
    );
    let bert = walker(
        &mut app,
        "npc.bert",
        DVec3::new(1.5, 0.0, -12.5),
        DVec3::new(-1.5, 0.0, 12.0),
    );
    go(&mut app);
    let on = |p: DVec3| p.z.abs() < 3.0 && p.x.abs() < 1.0;
    let mut both_on = 0;
    let mut closest = f64::MAX;
    let mut waited_at: Option<DVec3> = None;
    let mut ann_off = None;
    let mut bert_on = None;
    for k in 0..(60 * 45) {
        app.update();
        let t = k as f64 / 60.0;
        let (pa, pb) = (pos(&app, ann), pos(&app, bert));
        closest = closest.min(flat(pa, pb));
        if on(pa) && on(pb) {
            both_on += 1;
        }
        let pass = app.world.resource::<Passing>();
        if let Some(w) = pass.waiting(bert)
            && w.to == ann
        {
            // Where he stands while he waits.
            waited_at = Some(pb);
        }
        if ann_off.is_none() && pa.z < -3.5 {
            ann_off = Some(t);
        }
        if bert_on.is_none() && on(pb) {
            bert_on = Some(t);
        }
        if k % 120 == 0 {
            eprintln!(
                "{t:.0} s: ann {pa:.1}, bert {pb:.1}, bert waits {:?}",
                pass.waiting(bert).map(|w| w.to)
            );
        }
    }
    let (pa, pb) = (pos(&app, ann), pos(&app, bert));
    eprintln!(
        "closest {closest:.2} m, both on {both_on} steps, bert waited at {waited_at:?}, ann off at {ann_off:?}, bert on at {bert_on:?}"
    );
    let gave = app.world.resource::<Passing>().gave_way.clone();
    assert!(
        gave.contains(&(bert, ann)),
        "Bert gave way to Ann: {gave:?}"
    );
    assert!(!gave.contains(&(ann, bert)), "and Ann didn't wait for Bert");
    let w = waited_at.unwrap();
    assert!(
        w.z < -3.5 && w.z > -6.5,
        "Bert waited just short of his end of the bridge: {w:?}"
    );
    // Bert walks toward +Z: his right is -X.
    assert!(w.x < -0.3, "standing aside to his right: {w:?}");
    assert_eq!(both_on, 0, "never both on the bridge");
    assert!(closest > 0.7, "they never came close: {closest:.2} m");
    assert!(
        bert_on.unwrap() > ann_off.unwrap(),
        "Bert went over once Ann was off"
    );
    assert!(
        flat(pa, DVec3::new(1.5, 0.0, -12.0)) < 1.0,
        "Ann got there: {pa:?}"
    );
    assert!(
        flat(pb, DVec3::new(-1.5, 0.0, 12.0)) < 1.0,
        "Bert got there: {pb:?}"
    );
    let barks = app.world.resource::<Barks>();
    assert!(
        barks.by(bert, 0.0).any(|b| b.line == BarkLine::AfterYou),
        "Bert said after you"
    );
    assert!(
        barks.by(ann, 0.0).any(|b| b.line == BarkLine::ThankYou),
        "Ann thanked him"
    );
}

#[test]
fn walking_the_same_way_over_a_bridge_nobody_waits() {
    let mut app = street();
    river(&mut app);
    let ann = walker(
        &mut app,
        "npc.ann",
        DVec3::new(-1.0, 0.0, 9.0),
        DVec3::new(-1.0, 0.0, -12.0),
    );
    let bert = walker(
        &mut app,
        "npc.bert",
        DVec3::new(1.0, 0.0, 11.0),
        DVec3::new(1.0, 0.0, -13.0),
    );
    go(&mut app);
    let mut closest = f64::MAX;
    for _ in 0..(60 * 35) {
        app.update();
        closest = closest.min(flat(pos(&app, ann), pos(&app, bert)));
    }
    let gave = app.world.resource::<Passing>().gave_way.clone();
    assert!(
        gave.is_empty(),
        "nobody waits for someone going their way: {gave:?}"
    );
    assert!(closest > 0.5, "the one behind keeps behind: {closest:.2} m");
    assert!(
        pos(&app, ann).z < -10.0 && pos(&app, bert).z < -11.0,
        "both over"
    );
}

#[test]
fn four_from_each_side_take_turns_over_the_bridge_and_all_get_over() {
    let mut app = street();
    river(&mut app);
    let mut people = Vec::new();
    for k in 0..8 {
        let north = k % 2 == 0;
        let i = (k / 2) as f64;
        let side = if north { 1.0 } else { -1.0 };
        let from = DVec3::new(
            -2.5 + i * 1.6 + if north { 0.0 } else { 0.7 },
            0.0,
            side * (8.0 + i * 1.6 + if north { 0.0 } else { 0.8 }),
        );
        let to = DVec3::new(-2.5 + i * 1.6, 0.0, -side * (10.0 + i * 0.8));
        people.push(walker(&mut app, &format!("npc.walker{k}"), from, to));
    }
    go(&mut app);
    let on = |p: DVec3| p.z.abs() < 3.0 && p.x.abs() < 1.0;
    let mut both_ways = 0;
    let mut over_at = None;
    for k in 0..(60 * 90) {
        app.update();
        let ps: Vec<DVec3> = people.iter().map(|&e| pos(&app, e)).collect();
        let north_on = ps.iter().step_by(2).any(|&p| on(p));
        let south_on = ps.iter().skip(1).step_by(2).any(|&p| on(p));
        if north_on && south_on {
            both_ways += 1;
        }
        let over = ps
            .iter()
            .enumerate()
            .filter(|(i, p)| if i % 2 == 0 { p.z < -4.0 } else { p.z > 4.0 })
            .count();
        if k % 600 == 0 {
            eprintln!("{} s: {over} over, both ways on {both_ways} steps", k / 60);
        }
        if over == 8 {
            over_at = Some(k as f64 / 60.0);
            break;
        }
    }
    eprintln!("all over at {over_at:?}; steps with both ways on the bridge: {both_ways}");
    assert!(
        over_at.is_some_and(|t| t < 75.0),
        "all eight got over: {over_at:?}"
    );
    // Meeting in the middle is rare and brief: one turns back.
    assert!(
        both_ways < 60 * 6,
        "both ways on the bridge for {both_ways} steps"
    );
}
