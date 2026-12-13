//! Fetching water: morning and evening each household sends one to the well, they queue and
//! talk while one draws, and carry the pails home (`engine_npc::fetch`).

mod town;

use std::collections::HashSet;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::days::{Activity, Block, Resident, ResidentState, Schedule};
use engine_npc::fetch::{MORNING_H, Stage, Wells};
use engine_world::animation::AnimationParams;
use engine_world::{GameClock, SimulationFocus, SpotKind, WeatherState};
use town::{app, building, flat, pos, seconds, spot, told};

/// The well in the lane before the houses (their doors at z 4).
const WELL: DVec3 = DVec3::new(0.0, 0.0, 12.0);

fn person(app: &mut App, id: &str, groups: &[&str], home: &str, at: DVec3) -> Entity {
    let mut r = Resident::new(
        id,
        Schedule {
            blocks: vec![Block::new(0.0, 24.0, Activity::Work).in_room(home)],
            week: 7,
        },
    );
    r.groups.extend(groups.iter().map(|g| g.to_string()));
    r.home = home.into();
    app.world
        .spawn((
            Transform::from_translation(at),
            r,
            AnimationParams::default(),
        ))
        .id()
}

/// Four houses along a lane with a well before them at `hour` on `day`, the clock running
/// 30 game seconds a second; one homemaker in each, and a husband at home in the first.
fn lane(day: u64, hour: f64) -> (App, Vec<Entity>, Entity) {
    let mut app = app();
    app.insert_resource(GameClock {
        timescale: 30.0,
        ..GameClock::at(day, hour)
    });
    app.world.resource_mut::<engine_npc::chat::Chats>().quiet = true;
    app.world.spawn((
        Transform::from_translation(DVec3::new(0.0, 0.0, 40.0)),
        SimulationFocus::default(),
    ));
    let houses = [
        ("mill", -30.0),
        ("smithy", -14.0),
        ("cooperage", 2.0),
        ("bakery", 18.0),
    ];
    for (name, x0) in houses {
        building(&mut app, name, x0, x0 + 10.0);
    }
    spot(&mut app, WELL, SpotKind::Other("well".into()), "", "");
    let wives = houses
        .iter()
        .map(|(name, x0)| {
            person(
                &mut app,
                &format!("npc.{name}_wife"),
                &[&format!("household.{name}"), "trade.homemaker"],
                name,
                DVec3::new(x0 + 5.0, 0.0, 0.0),
            )
        })
        .collect();
    let husband = person(
        &mut app,
        "npc.miller",
        &["household.mill", "trade.farmer"],
        "mill",
        DVec3::new(-27.0, 0.0, -1.0),
    );
    seconds(&mut app, 0.5);
    (app, wives, husband)
}

fn param(app: &App, e: Entity, name: &str) -> f32 {
    app.world
        .get::<AnimationParams>(e)
        .and_then(|a| a.values.get(name).copied())
        .unwrap_or(0.0)
}

#[test]
fn each_house_fetches_water_queueing_at_the_well_and_carrying_it_home() {
    let (mut app, wives, husband) = lane(3, MORNING_H[0]);
    let (mut line_most, mut drawing_most) = (0, 0);
    let (mut in_line_ok, mut in_line) = (0, 0);
    let (mut drew, mut carried) = (HashSet::new(), HashSet::new());
    let mut hails = 0;
    let mut heard = HashSet::new();
    for _ in 0..(4 * 240) {
        seconds(&mut app, 0.25);
        for b in &app.world.resource::<Barks>().said {
            if b.line == BarkLine::Hail && heard.insert((b.speaker, (b.time * 10.0) as i64)) {
                hails += 1;
            }
        }
        let w = app.world.resource::<Wells>();
        let line = w.line(WELL);
        line_most = line_most.max(line.len());
        drawing_most = drawing_most.max(line.iter().filter(|f| f.drawing()).count());
        for (n, f) in line.iter().enumerate() {
            let p = pos(&app, f.who);
            if n > 0 && f.stage == Stage::Waiting && flat(p, f.place) < 0.8 {
                in_line += 1;
                // Behind the front, farther from the well, facing it.
                let fwd = app
                    .world
                    .get::<Transform>(f.who)
                    .unwrap()
                    .forward()
                    .as_dvec3();
                let to_well = (WELL - p).with_y(0.0).normalize_or_zero();
                if flat(p, WELL) > 1.8 && fwd.dot(to_well) > 0.5 {
                    in_line_ok += 1;
                }
            }
        }
        for f in &w.fetches {
            if f.drawing() && param(&app, f.who, "draw") > 0.5 {
                drew.insert(f.who);
            }
            if f.stage == Stage::Carrying && param(&app, f.who, "carry_water") > 0.5 {
                carried.insert(f.who);
            }
            let st = app.world.get::<ResidentState>(f.who).unwrap();
            assert_eq!(st.activity, Activity::Fetch);
        }
    }
    let fetched = told(&app, "fetched_water");
    let who: HashSet<Entity> = fetched.iter().filter_map(|e| e.actor).collect();
    assert_eq!(fetched.len(), 4, "once each house: {fetched:?}");
    assert_eq!(who, wives.iter().copied().collect(), "the homemakers");
    assert!(!who.contains(&husband));
    assert_eq!(told(&app, "draw_water").len(), 4);
    assert!(line_most >= 2, "a line at the well: {line_most}");
    assert_eq!(drawing_most, 1, "one draws at a time");
    assert!(
        in_line > 20 && in_line_ok * 10 >= in_line * 9,
        "{in_line_ok}/{in_line}"
    );
    assert_eq!(drew.len(), 4, "each wound up a bucket");
    assert_eq!(carried.len(), 4, "and carried it home");
    assert!(hails >= 1, "joining a line, a word to the one ahead");
    // All home again, the poses put away.
    seconds(&mut app, 10.0);
    assert!(app.world.resource::<Wells>().fetches.is_empty());
    for &e in &wives {
        assert_eq!(param(&app, e, "carry_water"), 0.0);
        assert_eq!(param(&app, e, "draw"), 0.0);
        let st = app.world.get::<ResidentState>(e).unwrap();
        assert_eq!(st.activity, Activity::Work);
    }
}

#[test]
fn no_fetching_at_noon_in_the_rain_or_when_quiet() {
    let (mut app, ..) = lane(3, 12.0);
    seconds(&mut app, 60.0);
    assert!(told(&app, "draw_water").is_empty());
    let (mut app, ..) = lane(3, MORNING_H[0] + 0.7);
    app.world.resource_mut::<WeatherState>().precipitation_mm_h = 5.0;
    seconds(&mut app, 60.0);
    assert!(told(&app, "draw_water").is_empty());
    let (mut app, ..) = lane(3, MORNING_H[0] + 0.7);
    app.world.resource_mut::<Wells>().quiet = true;
    seconds(&mut app, 60.0);
    assert!(app.world.resource::<Wells>().fetches.is_empty());
}
