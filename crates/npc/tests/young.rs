//! Mothers and young: a fawn lies out alone some way from its mother, keeps still until it is
//! all but trodden on, and gets up to meet her when she comes back to it; a lamb keeps to its
//! own mother, calls when it has lost her and she calls back and comes; lambs race together
//! in the evening.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::wildlife::{Animal, AnimalMind, AnimalState, Herd, Species};
use engine_npc::*;
use engine_world::locomotion::{LocomotionMode, LocomotionState};
use engine_world::{AnimalCall, WeatherState, WorldPlugin};

fn app(hour: f32) -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((WorldPlugin, NpcPlugin));
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    sky(&mut app, hour);
    app
}

fn sky(app: &mut App, hour: f32) {
    let up = ((hour - 6.0) / 12.0 * std::f32::consts::PI).sin() * 0.85;
    let mut w = app.world.resource_mut::<WeatherState>();
    w.time_of_day_h = hour;
    w.sun_direction = Vec3::new(0.6, up, -0.4).normalize();
    w.temperature_c = 14.0;
    w.wind = Vec3::ZERO;
    w.precipitation_mm_h = 0.0;
    w.cloud_cover = 0.3;
}

fn spawn(app: &mut App, species: Species, young: bool, at: DVec3, herd: u32) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at),
            Animal {
                young,
                range: 40.0,
                ..Animal::new(species)
            },
            Herd(herd),
        ))
        .id()
}

fn mind(app: &App, e: Entity) -> &AnimalMind {
    app.world.get::<AnimalMind>(e).unwrap()
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

#[test]
fn a_fawn_lies_out_away_from_its_mother_and_she_comes_back_to_it() {
    let mut a = app(10.0);
    let doe = spawn(&mut a, Species::Deer, false, DVec3::ZERO, 1);
    let fawn = spawn(&mut a, Species::Deer, true, DVec3::new(1.5, 0.0, 1.0), 1);
    let (mut hidden, mut all) = (0.0f64, 0.0f64);
    let mut apart = Vec::new();
    let (mut meetings, mut was_hidden) = (0usize, false);
    for k in 0..60 * 900 {
        a.update();
        if k % 30 != 0 {
            continue;
        }
        all += 1.0;
        let d = flat(pos(&a, doe), pos(&a, fawn));
        let lying = mind(&a, fawn).state == AnimalState::Hide;
        if lying {
            hidden += 1.0;
            apart.push(d);
            was_hidden = true;
        } else if was_hidden && d < 3.0 {
            meetings += 1;
            was_hidden = false;
        }
    }
    apart.sort_by(f64::total_cmp);
    let median = apart.get(apart.len() / 2).copied().unwrap_or(0.0);
    eprintln!(
        "the fawn lay out {:.0}% of the time, a median {median:.0} m from its mother; she came \
         back to it {meetings} times",
        hidden / all * 100.0
    );
    assert_eq!(mind(&a, fawn).mother, Some(doe));
    assert!(hidden / all > 0.5, "it lies out most of the day");
    assert!(
        (20.0..80.0).contains(&median),
        "away from her: {median:.0} m"
    );
    assert!(meetings >= 2, "and she comes back to it: {meetings}");
}

#[test]
fn a_fawn_lying_out_keeps_still_until_it_is_all_but_trodden_on() {
    let mut a = app(10.0);
    let doe = spawn(&mut a, Species::Deer, false, DVec3::ZERO, 1);
    let fawn = spawn(&mut a, Species::Deer, true, DVec3::new(1.5, 0.0, 1.0), 1);
    // Wait for it to lie out.
    let mut n = 0;
    while mind(&a, fawn).state != AnimalState::Hide || mind(&a, fawn).bed.is_none() {
        a.update();
        n += 1;
        assert!(n < 60 * 300, "it never lay out");
    }
    a.update_n(120);
    let at = pos(&a, fawn);
    // Someone walks straight at it.
    let from = at + DVec3::new(-40.0, 0.0, 0.0);
    let man = a
        .world
        .spawn((
            Transform::from_translation(from),
            Faction::PLAYER,
            LocomotionState {
                mode: LocomotionMode::Walk,
                ..Default::default()
            },
        ))
        .id();
    let mut bolted = None;
    for _ in 0..60 * 40 {
        let p = pos(&a, man);
        let to = DVec3::new(at.x - p.x, 0.0, at.z - p.z);
        if to.length() > 0.3 {
            a.world.get_mut::<Transform>(man).unwrap().translation =
                p + to.normalize() * 1.3 / 60.0;
        }
        a.update();
        if mind(&a, fawn).state != AnimalState::Hide {
            bolted = Some(flat(pos(&a, man), pos(&a, fawn)));
            break;
        }
    }
    let bolted = bolted.expect("it bolted in the end");
    eprintln!(
        "the fawn kept still until someone was {bolted:.1} m off (its mother {:.0} m away, {:?})",
        flat(pos(&a, doe), at),
        mind(&a, doe).state
    );
    assert!(bolted < 2.5, "it lay still: {bolted:.1} m");
}

#[test]
fn lambs_keep_to_their_own_mothers() {
    let mut a = app(10.0);
    let ewes: Vec<Entity> = (0..8)
        .map(|k| {
            let ang = k as f64 * 2.4;
            let r = 2.0 * (k as f64 + 1.0).sqrt();
            spawn(
                &mut a,
                Species::Sheep,
                false,
                DVec3::new(ang.cos() * r, 0.0, ang.sin() * r),
                2,
            )
        })
        .collect();
    let lambs: Vec<Entity> = (0..5)
        .map(|k| {
            let p = pos(&a, ewes[k]) + DVec3::new(1.0, 0.0, 0.5);
            spawn(&mut a, Species::Sheep, true, p, 2)
        })
        .collect();
    a.update_n(60 * 10);
    let (mut own, mut other, mut n) = (0.0, 0.0, 0.0);
    for k in 0..60 * 240 {
        a.update();
        if k % 30 != 0 {
            continue;
        }
        for &l in &lambs {
            let Some(m) = mind(&a, l).mother else {
                continue;
            };
            let p = pos(&a, l);
            own += flat(pos(&a, m), p);
            other += ewes
                .iter()
                .filter(|&&e| e != m)
                .map(|&e| flat(pos(&a, e), p))
                .fold(f64::MAX, f64::min);
            n += 1.0;
        }
    }
    let (own, other) = (own / n, other / n);
    eprintln!(
        "a lamb stayed {own:.1} m from its mother on average, {other:.1} m from the nearest other ewe"
    );
    assert!(n > 2000.0, "each lamb has a mother");
    assert!(own < 4.5, "at its mother's side: {own:.1} m");
    assert!(
        own < other,
        "its own, not any ewe: {own:.1} against {other:.1} m"
    );
}

#[test]
fn a_lost_lamb_calls_and_its_mother_calls_back_and_comes() {
    let mut a = app(10.0);
    let ewes: Vec<Entity> = (0..6)
        .map(|k| {
            spawn(
                &mut a,
                Species::Sheep,
                false,
                DVec3::new(k as f64 * 2.0, 0.0, 0.0),
                3,
            )
        })
        .collect();
    let lamb = spawn(&mut a, Species::Sheep, true, DVec3::new(0.5, 0.0, 1.0), 3);
    a.update_n(60 * 10);
    let mum = mind(&a, lamb).mother.expect("a mother");
    // Carried off 45 m.
    let p = pos(&a, mum);
    a.world.get_mut::<Transform>(lamb).unwrap().translation = p + DVec3::new(0.0, 0.0, 45.0);
    let mut cursor = a.world.resource::<Messages<AnimalCall>>().get_cursor();
    let (mut lamb_calls, mut ewe_calls, mut back) = (0, 0, None);
    for k in 0..60 * 60 {
        a.update();
        let msgs = a.world.resource::<Messages<AnimalCall>>();
        for c in cursor.read(msgs) {
            if c.entity == lamb && c.call == "bleat" {
                lamb_calls += 1;
            } else if c.entity == mum && c.call == "bleat" {
                ewe_calls += 1;
            }
        }
        if back.is_none() && flat(pos(&a, lamb), pos(&a, mum)) < 4.0 {
            back = Some(k as f64 / 60.0);
        }
    }
    let others = ewes
        .iter()
        .filter(|&&e| e != mum)
        .map(|&e| flat(pos(&a, e), p))
        .fold(0.0, f64::max);
    eprintln!(
        "the lamb called {lamb_calls} times, its mother {ewe_calls}; together again after \
         {back:?} s (the other ewes within {others:.0} m of where they were)"
    );
    assert!(lamb_calls >= 2, "the lamb calls for her");
    assert!(ewe_calls >= 1, "she calls back");
    assert!(back.is_some_and(|t| t < 40.0), "and they find each other");
}

#[test]
fn lambs_race_together_toward_evening() {
    let race = |hour: f32| {
        let mut a = app(hour);
        let ewes: Vec<Entity> = (0..6)
            .map(|k| {
                let ang = k as f64 * 2.4;
                let r = 1.8 * (k as f64 + 1.0).sqrt();
                spawn(
                    &mut a,
                    Species::Sheep,
                    false,
                    DVec3::new(ang.cos() * r, 0.0, ang.sin() * r),
                    4,
                )
            })
            .collect();
        let lambs: Vec<Entity> = (0..6)
            .map(|k| {
                let p = pos(&a, ewes[k]) + DVec3::X;
                spawn(&mut a, Species::Sheep, true, p, 4)
            })
            .collect();
        a.update_n(60 * 5);
        let mut last: Vec<DVec3> = lambs.iter().map(|&l| pos(&a, l)).collect();
        let (mut together, mut most) = (0.0f64, 0usize);
        for _ in 0..60 * 300 {
            a.update();
            let now: Vec<DVec3> = lambs.iter().map(|&l| pos(&a, l)).collect();
            let running = now
                .iter()
                .zip(&last)
                .filter(|(p, q)| flat(**p, **q) * 60.0 > 2.2)
                .count();
            if running >= 3 {
                together += 1.0 / 60.0;
            }
            most = most.max(running);
            last = now;
        }
        (together, most)
    };
    let (evening, most) = race(17.5);
    let (morning, _) = race(9.0);
    eprintln!(
        "three or more lambs running together {evening:.0} s of five minutes in the evening (up \
         to {most} at once), {morning:.0} s in the morning"
    );
    assert!(evening > 10.0, "they race in the evening");
    assert!(most >= 4, "several together");
    assert!(morning < evening * 0.2, "not in the morning");
}
