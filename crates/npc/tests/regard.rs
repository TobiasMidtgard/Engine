//! Villagers treat you by your name (`engine_npc::regard`): what each thinks of you
//! ([`Regard`]) shows in how they meet you. The honoured are hailed, come up to and welcomed at
//! the stall; the distrusted and the hated are not greeted, kept clear of and turned away, and
//! the watch follows them about; a known killer is run from, children first, by all but the
//! watch.

mod town;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::days::{Activity, ResidentState};
use engine_npc::regard::{self, Regards};
use engine_npc::trades::MARKET_DAY;
use engine_npc::word::Word;
use engine_world::{Regard, RegardTier};
use town::*;

/// The watchman's post in the lane by the market.
const POST: DVec3 = DVec3::new(-3.0, 0.0, 9.0);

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

fn lines(app: &App, line: BarkLine) -> usize {
    app.world
        .resource::<Barks>()
        .said
        .iter()
        .filter(|b| b.line == line)
        .count()
}

/// Everyone in the town thinks `tier` of the player.
fn name(app: &mut App, people: &[Entity], player: Entity, tier: RegardTier, fears: bool) {
    let value = (tier.index() * 30).clamp(-100, 100) as i8;
    for &e in people {
        app.world.entity_mut(e).insert(Regard {
            of: player,
            value,
            tier,
            fears,
        });
    }
}

/// The player walks from the lane into the market and stops by the stall, a little at a
/// time; each step `look` sees the town.
fn walk_in(app: &mut App, player: Entity, mut look: impl FnMut(&App)) {
    // (Along the lane's far side, clear of the watchman's yard.)
    let from = DVec3::new(-16.0, 0.05, 14.0);
    let to = DVec3::new(1.0, 0.05, 13.6);
    for k in 0..=(60 * 12) {
        let u = (k as f64 / (60.0 * 8.0)).min(1.0);
        put(app, player, from.lerp(to, u));
        app.update();
        look(app);
    }
}

#[test]
fn the_honoured_are_hailed_come_up_to_and_welcomed() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    name(&mut app, &people, player, RegardTier::Honoured, false);
    let mut most = 0;
    let mut closest: Vec<f64> = vec![f64::MAX; people.len()];
    // How far apart those standing up to them are (an arc, not a queue).
    let mut apart = f64::MAX;
    walk_in(&mut app, player, |app| {
        let n = app.world.resource::<Regards>().admiring.len();
        most = most.max(n);
        let there: Vec<DVec3> = app
            .world
            .resource::<Regards>()
            .admiring
            .iter()
            .filter(|(_, a)| a.arrived.is_some())
            .map(|(e, _)| pos(app, *e))
            .collect();
        for (i, a) in there.iter().enumerate() {
            for b in &there[i + 1..] {
                apart = apart.min(flat(*a, *b));
            }
        }
        for (k, &e) in people.iter().enumerate() {
            if activity(app, e) == Activity::Greet {
                closest[k] = closest[k].min(flat(pos(app, e), pos(app, player)));
            }
        }
    });
    let hail = told(&app, "hail");
    let near: Vec<f64> = closest.iter().copied().filter(|d| *d < 1e9).collect();
    eprintln!(
        "hail {}: most at once {most}; closest {near:.1?}; {apart:.1} m apart",
        hail.len()
    );
    for (k, &e) in people.iter().enumerate() {
        eprintln!("{} {:?}", FOLK[k].0, activity(&app, e));
    }
    assert!(hail.len() >= 2, "nobody came up");
    assert!(
        hail.iter()
            .all(|e| e.actor == Some(player) && e.item == "honoured")
    );
    assert!(most <= regard::ADMIRERS);
    let came = near
        .iter()
        .filter(|&&d| d <= regard::ADMIRE_GAP_M + 0.6)
        .count();
    assert!(came >= 2, "they stopped short: {near:.1?}");
    assert!(
        apart >= 1.2,
        "they stood one behind another ({apart:.1} m apart)"
    );
    let merchant = who(&people, "merchant");
    let w = told(&app, "welcome");
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(w[0].target, Some(merchant));
    assert!(said(&app, merchant, BarkLine::Welcome));
    // A moment, and back to their day.
    seconds(&mut app, regard::ADMIRE_S + 6.0);
    assert!(people.iter().all(|&e| activity(&app, e) != Activity::Greet));
    assert!(app.world.resource::<Regards>().admiring.is_empty());
    // Once a day.
    seconds(&mut app, 10.0);
    assert_eq!(told(&app, "hail").len(), hail.len());
}

#[test]
fn a_stranger_is_greeted_only_close_by_and_nobody_comes_up() {
    let (mut app, _, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    walk_in(&mut app, player, |_| {});
    assert!(told(&app, "hail").is_empty());
    assert!(told(&app, "welcome").is_empty());
    assert_eq!(lines(&app, BarkLine::Hail), 0);
}

#[test]
fn the_hated_are_not_greeted_but_kept_clear_of_turned_away_and_followed_by_the_watch() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    name(&mut app, &people, player, RegardTier::Hated, false);
    let watchman = who(&people, "watchman");
    let mut gaps: Vec<f64> = Vec::new();
    walk_in(&mut app, player, |app| {
        if activity(app, watchman) == Activity::Shadow {
            gaps.push(flat(pos(app, watchman), pos(app, player)));
        }
    });
    let wary = told(&app, "wary");
    eprintln!(
        "wary {}: {:?}",
        wary.len(),
        wary.iter().map(|e| e.target).collect::<Vec<_>>()
    );
    assert!(wary.len() >= 2, "nobody kept clear");
    assert!(wary.iter().all(|e| e.item == "hated"));
    assert_eq!(lines(&app, BarkLine::Greet), 0, "greeted");
    // The keeper turns them away.
    let merchant = who(&people, "merchant");
    let shun = told(&app, "shun");
    assert!(shun.iter().any(|e| e.target == Some(merchant)), "{shun:?}");
    // The watch follows, keeping its distance.
    let sh = told(&app, "shadow");
    assert_eq!(sh.len(), 1, "{sh:?}");
    assert_eq!(sh[0].target, Some(watchman));
    assert!(said(&app, watchman, BarkLine::EyeOnYou));
    let tail = &gaps[gaps.len().saturating_sub(120)..];
    eprintln!(
        "the watchman follows at {:.1?}",
        tail.iter().step_by(20).collect::<Vec<_>>()
    );
    assert!(gaps.len() > 120, "never followed");
    assert!(
        tail.iter().all(|&d| (4.0..=10.5).contains(&d)),
        "{tail:.1?}"
    );
    // Those near step back out of the way (the keeper stays behind its stall).
    for &e in &people {
        if e != watchman && e != merchant && app.world.resource::<Word>().wary_of(e).is_some() {
            let d = flat(pos(&app, e), pos(&app, player));
            assert!(d > 3.0, "stood {d:.1} m off");
        }
    }
}

#[test]
fn a_known_killer_is_run_from_children_first_but_the_watch_stands() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    name(&mut app, &people, player, RegardTier::Hated, true);
    let watchman = who(&people, "watchman");
    walk_in(&mut app, player, |_| {});
    let fled: Vec<Entity> = told(&app, "danger")
        .iter()
        .filter(|e| e.item == "killer")
        .filter_map(|e| e.target)
        .collect();
    eprintln!("fled {}", fled.len());
    for (k, &e) in people.iter().enumerate() {
        eprintln!(
            "{} {:?} {:.1} m",
            FOLK[k].0,
            activity(&app, e),
            flat(pos(&app, e), pos(&app, player))
        );
    }
    assert!(fled.len() >= 3, "nobody ran");
    assert!(!fled.contains(&watchman), "the watch ran");
    assert_ne!(activity(&app, watchman), Activity::Hide);
    // Gone from the market: hiding, and a way off.
    for &e in &fled {
        assert_eq!(activity(&app, e), Activity::Hide);
    }
    // Away again: they come out.
    put(&mut app, player, DVec3::new(-10.0, 0.05, 80.0));
    seconds(&mut app, engine_npc::danger::QUIET_S + 10.0);
    for &e in &fled {
        assert_ne!(activity(&app, e), Activity::Hide);
    }
}
