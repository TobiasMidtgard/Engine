//! The hunt (`engine_npc::hunt`): a thief who slips out of sight is searched for. The hue
//! spreads out ("Where'd they go?"), each to a different place, and widens; one hiding behind
//! a cart is found and the hue goes on; one who got clean away is given up for lost and the
//! town goes back to its day.

mod town;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::days::{Activity, ResidentState};
use engine_npc::law::LOSE_S;
use engine_npc::trades::MARKET_DAY;
use engine_world::{SpotKind, StoryEvent};
use town::*;

/// The watchman's post in the lane by the market.
const POST: DVec3 = DVec3::new(-3.0, 0.0, 9.0);
/// Where the theft is seen (the market).
const STALL: DVec3 = DVec3::new(1.0, 0.05, 13.0);

fn theft(app: &mut App, thief: Entity) {
    app.world.write_message(StoryEvent {
        kind: "crime".into(),
        actor: Some(thief),
        item: "item.bolt_of_cloth".into(),
        amount: 1.0,
        ..Default::default()
    });
}

fn said(app: &App, line: BarkLine) -> usize {
    app.world
        .resource::<Barks>()
        .said
        .iter()
        .filter(|b| b.line == line)
        .count()
}

fn searching(app: &App, people: &[Entity]) -> Vec<(Entity, DVec3)> {
    people
        .iter()
        .filter(|&&e| {
            app.world
                .get::<ResidentState>(e)
                .is_some_and(|s| s.activity == Activity::Search)
        })
        .map(|&e| (e, pos(app, e)))
        .collect()
}

/// A theft seen at the market; the thief then slips away to `to`.
fn seen_then_gone(to: DVec3) -> (App, Vec<Entity>, Entity) {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    put(&mut app, player, STALL);
    seconds(&mut app, 1.0);
    theft(&mut app, player);
    seconds(&mut app, 1.5);
    assert!(!told(&app, "witnessed").is_empty());
    put(&mut app, player, to);
    (app, people, player)
}

#[test]
fn a_thief_who_slips_away_is_searched_for_in_different_places() {
    let (mut app, people, _player) = seen_then_gone(DVec3::new(0.0, 0.05, 140.0));
    // Where they were, first; then "Where'd they go?", and they spread out.
    seconds(&mut app, 2.0);
    assert!(told(&app, "hunt").is_empty(), "hunting at once");
    let mut spread = 0.0f64;
    let (mut most, mut spread_out, mut not_here) = (0, 0, 0);
    for _ in 0..12 {
        seconds(&mut app, 1.0);
        spread_out = spread_out.max(said(&app, BarkLine::SpreadOut));
        not_here = not_here.max(said(&app, BarkLine::NotHere));
        let s = searching(&app, &people);
        most = most.max(s.len());
        for x in &s {
            for y in &s {
                spread = spread.max(flat(x.1, y.1));
            }
        }
    }
    assert_eq!(spread_out, 1);
    let hunters: Vec<Entity> = told(&app, "hunt").iter().filter_map(|e| e.target).collect();
    assert!(hunters.len() >= 3, "{hunters:?}");
    assert!(most >= 3, "only {most} searching at once");
    assert!(spread > 8.0, "all in one heap: {spread:.1} m");
    assert!(not_here >= 1, "never looked anywhere");
    // Nowhere to be found: lost, and back to their day.
    seconds(&mut app, LOSE_S);
    assert_eq!(told(&app, "lost").len(), 1);
    assert!(searching(&app, &people).is_empty());
}

#[test]
fn a_thief_hiding_behind_a_fence_is_found() {
    // A long fence north of the market, the thief crouched behind it, out of everyone's sight
    // from the market and the lane.
    let hide = DVec3::new(8.0, 0.05, 25.6);
    let (mut app, people, player) = seen_then_gone(hide);
    solid(
        &mut app,
        DVec3::new(-8.0, 0.0, 24.0),
        DVec3::new(16.0, 1.9, 24.5),
    );
    spot(&mut app, hide, SpotKind::Other("hide".into()), "", "");
    let mut found = None;
    for k in 0..(60 * 28) {
        app.update();
        if found.is_none() && !told(&app, "found").is_empty() {
            found = Some(k as f64 / 60.0);
            break;
        }
    }
    let at = found.expect("never found");
    eprintln!("found behind the fence after {at:.1} s");
    assert!(!told(&app, "hunt").is_empty(), "found without a hunt");
    let f = &told(&app, "found")[0];
    assert!(f.actor == Some(player));
    let finder = f.target.unwrap();
    assert!(people.contains(&finder));
    assert!(flat(pos(&app, finder), hide) < 9.0);
    // The hue goes on: no "lost".
    seconds(&mut app, 3.0);
    assert!(told(&app, "lost").is_empty());
    assert!(
        app.world
            .resource::<engine_npc::law::Crimes>()
            .hues
            .iter()
            .any(|h| h.culprit == player)
    );
}
