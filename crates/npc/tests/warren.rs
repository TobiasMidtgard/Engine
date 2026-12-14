//! Rabbits at the warren, and the fox: they are up toward dusk and through the night and below
//! by day; they feed close to their holes; one that sees danger thumps, and the warren goes down
//! and comes up again a while after; a fox stalks them, freezing while its rabbit looks up, and
//! rushes it from close in.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::warren::{BELOW_S, nearest_hole};
use engine_npc::wildlife::{Animal, AnimalMind, AnimalState, Herd, Species};
use engine_npc::*;
use engine_world::locomotion::{LocomotionMode, LocomotionState};
use engine_world::{AnimalCall, WeatherState, WorldPlugin};

fn app(hour: f32, sun_y: f32) -> App {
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
    let mut w = app.world.resource_mut::<WeatherState>();
    w.time_of_day_h = hour;
    w.sun_direction = Vec3::new(0.6, sun_y, -0.4).normalize();
    w.temperature_c = 12.0;
    w.wind = Vec3::ZERO;
    w.precipitation_mm_h = 0.0;
    w.cloud_cover = 0.3;
    app
}

const WARREN: DVec3 = DVec3::new(0.0, 0.0, 0.0);

/// `n` rabbits living at the warren.
fn rabbits(app: &mut App, n: usize) -> Vec<Entity> {
    (0..n)
        .map(|k| {
            let a = k as f64 * 2.4;
            let r = 3.0 + 1.2 * k as f64;
            app.world
                .spawn((
                    Transform::from_translation(WARREN + DVec3::new(a.cos() * r, 0.0, a.sin() * r)),
                    Animal {
                        home: Some(WARREN),
                        ..Animal::new(Species::Rabbit)
                    },
                    Herd(9),
                ))
                .id()
        })
        .collect()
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

fn below_share(app: &App, rabbits: &[Entity]) -> f64 {
    rabbits.iter().filter(|&&r| mind(app, r).below()).count() as f64 / rabbits.len() as f64
}

#[test]
fn rabbits_are_up_at_dusk_and_below_by_day() {
    let share = |hour: f32, sun_y: f32| {
        let mut a = app(hour, sun_y);
        let rs = rabbits(&mut a, 8);
        a.update_n(60 * 60);
        let mut below = 0.0;
        let mut n = 0.0;
        for k in 0..60 * 600 {
            a.update();
            if k % 60 == 0 {
                below += below_share(&a, &rs);
                n += 1.0;
            }
        }
        below / n
    };
    let dusk = share(19.0, 0.05);
    let noon = share(13.0, 0.8);
    eprintln!(
        "at dusk {:.0}% of the rabbits were below; at noon {:.0}%",
        dusk * 100.0,
        noon * 100.0
    );
    assert!(dusk < 0.2, "up at dusk: {:.0}%", dusk * 100.0);
    assert!(noon > 0.75, "below at noon: {:.0}%", noon * 100.0);
}

#[test]
fn rabbits_feed_close_to_their_holes() {
    let mut a = app(19.0, 0.05);
    let rs = rabbits(&mut a, 6);
    a.update_n(60 * 30);
    let (mut sum, mut n, mut most) = (0.0, 0.0, 0.0f64);
    for k in 0..60 * 600 {
        a.update();
        if k % 30 != 0 {
            continue;
        }
        for &r in &rs {
            if mind(&a, r).below() {
                continue;
            }
            let d = nearest_hole(WARREN, pos(&a, r)).1;
            sum += d;
            n += 1.0;
            most = most.max(d);
        }
    }
    eprintln!(
        "the rabbits fed a mean {:.1} m from the nearest hole, at most {most:.1} m",
        sum / n
    );
    assert!(n > 1000.0, "they were up");
    assert!(sum / n < 9.0, "close to the holes: {:.1} m", sum / n);
    assert!(most < 22.0, "never far out: {most:.1} m");
}

#[test]
fn one_thumps_the_warren_goes_down_and_comes_up_again() {
    let mut a = app(19.0, 0.05);
    let rs = rabbits(&mut a, 8);
    a.update_n(60 * 60);
    // Someone walks straight at the warren from 40 m, and stops at 12 m.
    let from = WARREN + DVec3::new(-40.0, 0.0, 6.0);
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
    let mut cursor = a.world.resource::<Messages<AnimalCall>>().get_cursor();
    let (mut thumps, mut first, mut all_down, was_up) = (0, None, None, below_share(&a, &rs));
    let mut bolts = 0;
    for k in 0..60 * 40 {
        let p = pos(&a, man);
        if flat(p, WARREN) > 12.0 {
            a.world.get_mut::<Transform>(man).unwrap().translation =
                p + (WARREN - p).normalize() * 1.4 / 60.0;
        }
        a.update();
        let msgs = a.world.resource::<Messages<AnimalCall>>();
        for c in cursor.read(msgs) {
            if c.call == "thump" && rs.contains(&c.entity) {
                thumps += 1;
                first.get_or_insert(k as f64 / 60.0);
            }
            if c.call == "bolt" && rs.contains(&c.entity) {
                bolts += 1;
            }
        }
        if all_down.is_none() && below_share(&a, &rs) > 0.99 {
            all_down = Some(k as f64 / 60.0);
        }
    }
    // They stay down a while after it has gone.
    a.world.despawn(man);
    let gone = 40.0;
    let mut up_again = None;
    for k in 0..60 * 400 {
        a.update();
        if up_again.is_none() && below_share(&a, &rs) < 0.5 {
            up_again = Some(gone + k as f64 / 60.0);
        }
    }
    eprintln!(
        "{:.0}% up before; {thumps} thumps, the first at {first:?} s, {bolts} bolted at it; all below at {all_down:?} s; \
         half up again at {up_again:?} s",
        (1.0 - was_up) * 100.0
    );
    assert!(thumps >= 1, "one thumps");
    assert!(bolts >= 2, "and the others bolt at it, each heard: {bolts}");
    let (first, down) = (first.unwrap(), all_down.expect("the warren goes down"));
    assert!(
        down - first < 8.0,
        "all down soon after the thump: {:.1} s",
        down - first
    );
    let up = up_again.expect("they come up again");
    assert!(
        up - down > BELOW_S.0 * 0.8,
        "after a while below: {:.0} s",
        up - down
    );
}

#[test]
fn a_fox_stalks_freezing_while_its_rabbit_looks_up_then_rushes() {
    let (mut caught, mut missed) = (0, 0);
    for k in 0..6 {
        let mut a = app(19.0, 0.05);
        let rs = rabbits(&mut a, 5);
        a.update_n(60 * 40);
        let ang = k as f64 * 1.05 + 0.4;
        let fox = a
            .world
            .spawn((
                Transform::from_translation(DVec3::new(ang.cos() * 45.0, 0.0, ang.sin() * 45.0)),
                Animal {
                    range: 80.0,
                    ..Animal::new(Species::Fox)
                },
            ))
            .id();
        a.update();
        a.world.get_mut::<AnimalMind>(fox).unwrap().hunger = 0.8;
        let (mut froze, mut watched, mut crept, mut rush_from) = (0.0f64, 0.0f64, 0.0f64, None);
        let mut last = pos(&a, fox);
        let mut outcome = None;
        for _ in 0..60 * 240 {
            a.update();
            let m = mind(&a, fox);
            let now = pos(&a, fox);
            let speed = flat(now, last) * 60.0;
            last = now;
            if let Some(p) = m.prey {
                let d = flat(pos(&a, p), now);
                let up = mind(&a, p).head_up || mind(&a, p).state == AnimalState::Alert;
                if m.creeping() || m.state == AnimalState::Graze {
                    if up {
                        watched += 1.0;
                        if speed < 0.3 {
                            froze += 1.0;
                        }
                    }
                    if m.creeping() {
                        crept += 1.0 / 60.0;
                    }
                }
                if speed > 4.0 && rush_from.is_none() {
                    rush_from = Some(d);
                }
                if a.world.get::<NpcVitals>(p).is_some_and(|v| v.downed)
                    || m.state == AnimalState::Feed
                {
                    outcome = Some(true);
                    break;
                }
            } else if rush_from.is_some() {
                outcome = Some(false);
                break;
            }
        }
        let _ = rs;
        eprintln!(
            "fox {k}: crept {crept:.0} s, still {:.0}% of the time its rabbit looked up, rushed from \
             {rush_from:?} m: {outcome:?}",
            froze / watched.max(1.0) * 100.0
        );
        if outcome.is_some() {
            assert!(crept > 3.0, "it creeps up first");
            assert!(
                froze > watched * 0.6,
                "and freezes while its rabbit looks up"
            );
            assert!(
                rush_from.is_some_and(|d| d < 18.0),
                "it rushes from close in"
            );
        }
        match outcome {
            Some(true) => caught += 1,
            Some(false) => missed += 1,
            None => {}
        }
    }
    assert!(caught >= 1, "it catches one now and then");
    assert!(missed >= 1, "but the rabbits often make their holes");
}
