//! Evenings at the inn (`engine_npc::tavern`): those sat at the inn drink and it goes to their
//! heads; the room toasts, late on it sings; two who have had far too much come to blows while
//! the room stands round, and it ends with one down or the innkeeper parting them; home from
//! the inn the drunk weave.

mod town;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::days::{Activity, Phase, Resident, ResidentState};
use engine_npc::tavern::{RING_M, SQUARE_M, Taverns};
use engine_world::animation::AnimationParams;
use engine_world::{GameClock, MoveIntent};
use town::*;

const POST: DVec3 = DVec3::new(-3.0, 0.0, 9.0);
/// A plain weekday.
const WEEKDAY: u64 = 1;
/// A plain weekday whose night the dice let come to blows (one night in three is quiet).
const BRAWL_DAY: u64 = 2;

/// The town at `hour` with three more who go to the inn of an evening: the smith's
/// journeyman, the cooper and the weaver (with the smith and the cloth merchant, five).
fn town_with_drinkers(day: u64, hour: f64) -> (App, Vec<Entity>, Vec<Entity>) {
    let (mut app, people, _player) = settled_town(day, hour, POST);
    let mut drinkers = vec![who(&people, "smith"), who(&people, "merchant")];
    for (k, (id, role, home, house)) in [
        ("npc.jack", "journeyman", "town.ward", "household.ward"),
        ("npc.cooper", "cooper", "town.miller", ""),
        ("npc.weaver", "weaver", "town.ward", ""),
    ]
    .into_iter()
    .enumerate()
    {
        let mut r = Resident::living(id, role, home, "");
        if !house.is_empty() {
            r = r.of(house);
        }
        let at = DVec3::new(20.0 + k as f64 * 2.0, 0.0, 6.0);
        drinkers.push(app.world.spawn((Transform::from_translation(at), r)).id());
    }
    (app, people, drinkers)
}

fn state(app: &App, e: Entity) -> &ResidentState {
    app.world.get::<ResidentState>(e).unwrap()
}

fn param(app: &App, e: Entity, name: &str) -> f32 {
    app.world
        .get::<AnimationParams>(e)
        .and_then(|a| a.values.get(name).copied())
        .unwrap_or(0.0)
}

fn said(app: &App, line: BarkLine) -> usize {
    app.world
        .resource::<Barks>()
        .said
        .iter()
        .filter(|b| b.line == line)
        .count()
}

#[test]
fn an_evening_at_the_inn_goes_to_their_heads_and_they_weave_home() {
    let (mut app, _people, drinkers) = town_with_drinkers(WEEKDAY, 18.9);
    // Two game minutes a second.
    app.world.resource_mut::<GameClock>().timescale = 120.0;
    let mut toasts = 0;
    let mut most_ale = 0.0f32;
    let mut sat_most = 0;
    // The drunkest walking home: its heading, to see it weave.
    let mut headings: Vec<f32> = Vec::new();
    let mut slowest = f32::MAX;
    let mut walker: Option<Entity> = None;
    for step in 0..(60 * 80) {
        app.update();
        let hour = app.world.resource::<GameClock>().hour();
        if step % 30 == 0 {
            toasts = toasts.max(said(&app, BarkLine::Cheers));
            let t = app.world.resource::<Taverns>();
            for &d in &drinkers {
                most_ale = most_ale.max(t.ale_of(d));
            }
            sat_most = sat_most.max(
                drinkers
                    .iter()
                    .filter(|&&d| {
                        let s = state(&app, d);
                        s.activity == Activity::Inn && s.phase == Phase::Using
                    })
                    .count(),
            );
        }
        if hour > 21.0 {
            let t = app.world.resource::<Taverns>();
            if walker.is_none() {
                walker = drinkers
                    .iter()
                    .copied()
                    .filter(|&d| state(&app, d).phase == Phase::Going && t.drunk(d) > 0.2)
                    .max_by(|a, b| t.drunk(*a).total_cmp(&t.drunk(*b)));
            }
            if let Some(w) = walker
                && state(&app, w).phase == Phase::Going
            {
                let i = app.world.get::<MoveIntent>(w).unwrap();
                let flat = Vec2::new(i.direction.x, i.direction.z);
                if flat.length() > 0.05 {
                    headings.push(flat.y.atan2(flat.x));
                    slowest = slowest.min(flat.length());
                }
                assert!(param(&app, w, "drunk") > 0.0, "walks home sober-looking");
            }
        }
        if hour > 21.4 {
            break;
        }
    }
    let songs = told(&app, "song");
    eprintln!(
        "{sat_most} sat at the inn; up to {most_ale:.2} ale; {toasts} toasts at once; \
         {} songs; the drunkest home took {} steps",
        songs.len(),
        headings.len()
    );
    assert!(sat_most >= 4, "only {sat_most} sat at the inn");
    assert!(most_ale > 0.7, "nobody got merry: {most_ale:.2}");
    assert!(toasts >= 1, "no toasts");
    assert!(!songs.is_empty(), "no song");
    assert_eq!(songs[0].place, "town.inn");
    // The walk home weaves: its heading swings to and fro.
    let w = walker.expect("nobody walked home drunk");
    let mut flips = 0;
    let mut last = 0.0f32;
    for p in headings.windows(2) {
        let mut d = p[1] - p[0];
        d = d.sin().atan2(d.cos());
        if d.abs() > 0.002 {
            if last != 0.0 && d.signum() != last.signum() {
                flips += 1;
            }
            last = d;
        }
    }
    let mut unwrapped = Vec::with_capacity(headings.len());
    for &h in &headings {
        let h = match unwrapped.last() {
            Some(&l) => {
                let d: f32 = h - l;
                l + d.sin().atan2(d.cos())
            }
            None => h,
        };
        unwrapped.push(h);
    }
    let swing = unwrapped
        .windows(60)
        .map(|w| {
            let lo = w.iter().copied().fold(f32::MAX, f32::min);
            let hi = w.iter().copied().fold(f32::MIN, f32::max);
            hi - lo
        })
        .fold(0.0f32, f32::max);
    eprintln!("weaving: {flips} turns, swinging {swing:.2} rad; slowest {slowest:.2}");
    assert!(flips >= 3, "walks straight home");
    assert!(swing > 0.3, "hardly weaves: {swing:.2} rad");
    let _ = w;
}

#[test]
fn two_who_have_had_far_too_much_brawl_and_the_room_stands_round() {
    let (mut app, people, drinkers) = town_with_drinkers(BRAWL_DAY, 19.6);
    seconds(&mut app, 12.0);
    let (smith, merchant) = (drinkers[0], drinkers[1]);
    for &d in &[smith, merchant] {
        assert_eq!(state(&app, d).activity, Activity::Inn, "not at the inn");
    }
    // The game: the smith and the merchant each down a good deal more.
    for &d in &[smith, merchant] {
        app.world.write_message(engine_world::StoryEvent {
            kind: "drink".into(),
            actor: Some(d),
            amount: 1.3,
            ..Default::default()
        });
    }
    seconds(&mut app, 1.0);
    let b = told(&app, "brawl");
    assert_eq!(b.len(), 1, "no brawl: {b:?}");
    let pair = [b[0].actor.unwrap(), b[0].target.unwrap()];
    assert!(pair.contains(&smith) && pair.contains(&merchant));
    assert_eq!(b[0].place, "town.inn");
    // They square up; the room stands round and cheers.
    let mut squared = f64::MAX;
    let mut ringed = 0;
    let mut cheered = false;
    let mut over_at = None;
    for k in 0..(60 * 30) {
        app.update();
        if k % 10 != 0 {
            continue;
        }
        squared = squared.min(flat(pos(&app, smith), pos(&app, merchant)));
        if let Some(br) = app.world.resource::<Taverns>().brawls.first().cloned() {
            let round: Vec<Entity> = br
                .ring
                .iter()
                .copied()
                .filter(|&e| {
                    state(&app, e).activity == Activity::Brawl
                        && (flat(pos(&app, e), br.at) - RING_M).abs() < 0.9
                })
                .collect();
            ringed = ringed.max(round.len());
            cheered |= round.iter().any(|&e| param(&app, e, "cheer") == 1.0);
        }
        if over_at.is_none() && !told(&app, "brawl_over").is_empty() {
            over_at = Some(k as f64 / 60.0);
        }
        if over_at.is_some_and(|t| k as f64 / 60.0 > t + 10.0) {
            break;
        }
    }
    let over = told(&app, "brawl_over");
    eprintln!(
        "squared up at {squared:.2} m; {ringed} stood round; over at {over_at:?}: {:?}",
        over.iter().map(|o| o.amount).collect::<Vec<_>>()
    );
    assert!(squared < SQUARE_M + 0.4, "never squared up: {squared:.2} m");
    assert!(ringed >= 2, "the room didn't stand round");
    assert!(cheered);
    assert_eq!(over.len(), 1, "{over:?}");
    // Ended by the innkeeper coming between them, or with one down.
    if over[0].amount == 0.0 {
        let keeper = who(&people, "innkeeper");
        let keeper_said = app
            .world
            .resource::<Barks>()
            .said
            .iter()
            .any(|b| b.speaker == keeper && b.line == BarkLine::TakeItOutside);
        assert!(
            keeper_said,
            "ended with no one down and no one parting them"
        );
    }
    // Back to their evening, fists down.
    assert!(app.world.resource::<Taverns>().brawls.is_empty());
    // One knocked down stays down hurt till someone helps them up (`engine_npc::hurt`).
    let loser = (over[0].amount > 0.5).then(|| over[0].target.unwrap());
    let hurt = app.world.resource::<engine_npc::hurt::Hurt>();
    for &d in &[smith, merchant] {
        assert_ne!(state(&app, d).activity, Activity::Brawl);
        assert_eq!(param(&app, d, "brawl"), 0.0);
        if Some(d) == loser {
            assert!(
                hurt.case_of(d).is_some() || hurt.abed(d),
                "the loser just got up"
            );
        } else if !hurt.helping(d).is_some_and(|c| c.tended()) {
            assert_eq!(param(&app, d, "knocked_down"), 0.0);
        }
    }
}
