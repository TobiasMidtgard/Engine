//! The rest day's dance (`engine_npc::merry`): on the rest day's afternoon the townsfolk with
//! nothing to do gather on the green (the market here), a piper in the middle, and dance a ring
//! round it that steps to the left and in and out; the old look on and clap; on a workday no
//! one dances, and rain sends them in. The game can put the hero in the ring.

mod town;

use engine_core::prelude::*;
use engine_npc::days::{Activity, Resident, ResidentState};
use engine_npc::merry::{Dances, MIN_R, Part};
use engine_world::animation::AnimationParams;
use town::*;

const POST: DVec3 = DVec3::new(-3.0, 0.0, 9.0);

/// The game's sixth day is the rest day (`trades::REST_DAY`, a week of seven from day 0).
const REST_DAY: u64 = 6;

/// The town at `hour` of `day`, with six more grown-ups about: the smith's journeyman and the
/// cooper, the farmer's wife and his hand, the weaver and the old grandmother.
fn town_with_folk(day: u64, hour: f64) -> (App, Vec<Entity>) {
    let (mut app, mut people, _player) = settled_town(day, hour, POST);
    for (k, (id, role, home, house)) in [
        ("npc.jack", "journeyman", "town.ward", "household.ward"),
        ("npc.cooper", "cooper", "town.miller", ""),
        (
            "npc.meg",
            "the farmer's wife",
            "town.miller",
            "household.miller",
        ),
        ("npc.hob", "farmhand", "town.miller", "household.miller"),
        ("npc.weaver", "weaver", "town.ward", ""),
        ("npc.gran", "old grandmother", "town.ward", "household.ward"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut r = Resident::living(id, role, home, "");
        if !house.is_empty() {
            r = r.of(house);
        }
        let at = DVec3::new(-14.0 + k as f64 * 5.0, 0.0, 6.0);
        people.push(app.world.spawn((Transform::from_translation(at), r)).id());
    }
    (app, people)
}

fn activity(app: &App, e: Entity) -> Activity {
    app.world.get::<ResidentState>(e).unwrap().activity
}

fn param(app: &App, e: Entity, name: &str) -> f32 {
    app.world
        .get::<AnimationParams>(e)
        .and_then(|a| a.values.get(name).copied())
        .unwrap_or(0.0)
}

#[test]
fn on_the_rest_day_afternoon_the_town_dances_a_ring_on_the_green() {
    let (mut app, people) = town_with_folk(REST_DAY, 14.6);
    // Where each dancer was round the ring, to see it turn (m along it, on average).
    let mut turned = 0.0f64;
    let mut last: Vec<(Entity, f64)> = Vec::new();
    let mut in_and_out = (f64::MAX, 0.0f64);
    for step in 0..(60 * 75) {
        app.update();
        if step > 60 * 45 && step % 6 == 0 {
            let dances = app.world.resource::<Dances>();
            let Some(d) = dances.dances.first() else {
                continue;
            };
            let centre = d.at;
            let ring: Vec<(Entity, f64, f64)> = d
                .dancers()
                .map(|m| {
                    let p = pos(&app, m.who);
                    (
                        m.who,
                        (p.z - centre.z).atan2(p.x - centre.x),
                        flat(p, centre),
                    )
                })
                .collect();
            for (e, a, r) in &ring {
                if let Some(l) = last.iter().find(|l| l.0 == *e) {
                    let da = a - l.1;
                    turned += da.sin().atan2(da.cos()) * r / ring.len() as f64;
                }
                in_and_out = (in_and_out.0.min(*r), in_and_out.1.max(*r));
            }
            last = ring.iter().map(|x| (x.0, x.1)).collect();
        }
    }
    let begun = told(&app, "dance");
    assert!(!begun.is_empty(), "no dance");
    assert_eq!(begun[0].place, "market");
    let dances = app.world.resource::<Dances>();
    let d = dances.dances.first().expect("the dance is over").clone();
    let ring: Vec<Entity> = d.dancers().map(|m| m.who).collect();
    let r = d.radius();
    eprintln!(
        "{} in the ring (r {r:.1} m), {} looking on; the ring turned {turned:.1} m, \
         {:.1}..{:.1} m from the middle",
        ring.len(),
        d.members
            .iter()
            .filter(|m| m.part == Part::Onlooker)
            .count(),
        in_and_out.0,
        in_and_out.1
    );
    assert!(ring.len() >= 5, "only {} dance", ring.len());
    assert!(r >= MIN_R);
    // A ring: everyone on it, hand in hand, spread round.
    for &e in &ring {
        assert_eq!(activity(&app, e), Activity::Dance);
        let dr = flat(pos(&app, e), d.at) - r;
        assert!(dr.abs() < 1.1, "off the ring by {dr:.1} m");
        assert_eq!(param(&app, e, "dance"), 1.0);
    }
    let mut angles: Vec<f64> = ring
        .iter()
        .map(|&e| {
            let p = pos(&app, e);
            (p.z - d.at.z).atan2(p.x - d.at.x)
        })
        .collect();
    angles.sort_by(f64::total_cmp);
    let widest_gap = angles
        .windows(2)
        .map(|w| w[1] - w[0])
        .chain([angles[0] + std::f64::consts::TAU - angles[angles.len() - 1]])
        .fold(0.0, f64::max);
    assert!(widest_gap < 2.2, "bunched up: a gap of {widest_gap:.1} rad");
    // It goes round to the left (the branle nets two steps a figure), and in and out.
    assert!(turned > 2.0, "the ring didn't turn: {turned:.1} m");
    // In to shoulder to shoulder and back out (a small ring steps in less than IN_M).
    assert!(in_and_out.1 - in_and_out.0 > 0.35, "never in and out");
    // The piper pipes at the ring; the old grandmother looks on and claps.
    let piper = d
        .members
        .iter()
        .find(|m| m.part == Part::Piper)
        .expect("no piper")
        .who;
    // (In the middle of a big ring, just outside a small one.)
    let at_pipe = d
        .place_of(piper, app.world.resource::<Time>().elapsed_secs_f64())
        .unwrap()
        .0;
    assert!(flat(pos(&app, piper), at_pipe) < 1.0);
    assert_eq!(param(&app, piper, "pipe"), 1.0);
    let gran = *people.last().unwrap();
    let gm = d
        .members
        .iter()
        .find(|m| m.who == gran)
        .expect("gran stayed home");
    assert_ne!(gm.part, Part::Dancer);
    if gm.part == Part::Onlooker {
        assert_eq!(param(&app, gran, "clap"), 1.0);
        assert!(flat(pos(&app, gran), d.at) > r + 1.0);
    }
    // Those at their work don't come (the innkeeper, the watchman).
    for id in ["innkeeper", "watchman"] {
        assert_ne!(activity(&app, who(&people, id)), Activity::Dance, "{id}");
    }
}

#[test]
fn on_a_workday_no_one_dances() {
    let (mut app, people) = town_with_folk(1, 14.2);
    seconds(&mut app, 20.0);
    assert!(told(&app, "dance").is_empty());
    for &e in &people {
        assert_ne!(activity(&app, e), Activity::Dance);
    }
}

#[test]
fn rain_ends_the_dance_and_they_stop_dancing() {
    let (mut app, people) = town_with_folk(REST_DAY, 14.6);
    seconds(&mut app, 30.0);
    assert!(!told(&app, "dance").is_empty(), "no dance");
    let ring: Vec<Entity> = app.world.resource::<Dances>().dances[0]
        .dancers()
        .map(|m| m.who)
        .collect();
    app.world
        .resource_mut::<engine_world::WeatherState>()
        .precipitation_mm_h = 6.0;
    seconds(&mut app, 3.0);
    assert!(!told(&app, "dance_ends").is_empty());
    assert!(app.world.resource::<Dances>().dances.is_empty());
    for &e in &ring {
        assert_ne!(activity(&app, e), Activity::Dance);
        assert_eq!(param(&app, e, "dance"), 0.0, "still dancing in the rain");
    }
    let _ = people;
}

#[test]
fn the_game_puts_the_hero_in_the_ring_and_takes_them_out() {
    let (mut app, _people) = town_with_folk(REST_DAY, 14.6);
    seconds(&mut app, 45.0);
    let (centre, before) = {
        let d = app
            .world
            .resource::<Dances>()
            .dances
            .first()
            .cloned()
            .expect("a dance");
        (d.at, d.dancers().count())
    };
    // The hero walks up to the ring; the game moves them to their place each frame.
    let hero = app
        .world
        .spawn((
            Name::new("the hero"),
            Transform::from_translation(centre + DVec3::new(4.5, 0.0, 0.0)),
        ))
        .id();
    let mut on_place = 0;
    for _ in 0..(60 * 20) {
        let p = pos(&app, hero);
        app.world.resource_mut::<Dances>().guest(hero, p);
        app.update();
        let dances = app.world.resource::<Dances>();
        let Some(d) = dances.of(hero) else { continue };
        let now = app.world.resource::<Time>().elapsed_secs_f64();
        let (at, _face) = d.place_of(hero, now).unwrap();
        let mut t = app.world.get_mut::<Transform>(hero).unwrap();
        let step = (at - t.translation).with_y(0.0);
        t.translation += step.clamp_length_max(2.0 / 60.0);
        on_place += (step.length() < 0.3) as u32;
    }
    let dances = app.world.resource::<Dances>();
    let d = dances.of(hero).expect("in the ring");
    let me = d.members.iter().find(|m| m.who == hero).unwrap();
    assert_eq!(me.part, Part::Dancer);
    assert!(d.dancers().count() >= before.min(7), "counted in the ring");
    assert!(
        on_place > 60 * 5,
        "kept to its place in the ring: {on_place}"
    );
    // Nobody posed or barked for the hero.
    assert!(app.world.get::<AnimationParams>(hero).is_none());
    // Dropped: out of the ring at the next step.
    app.world.resource_mut::<Dances>().unguest(hero);
    app.update();
    assert!(app.world.resource::<Dances>().of(hero).is_none());
}
