//! Wash day: each household's homemaker washes at the well or a tub before the door, pegs the
//! washing out on a line beside the house, and takes it in again, running when it rains
//! (`engine_npc::laundry`).

mod town;

use std::collections::HashSet;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::days::{Activity, Block, Resident, ResidentState, Schedule};
use engine_npc::laundry::{Laundry, Site, WASH_DAY};
use engine_render::MeshRenderer;
use engine_world::animation::AnimationParams;
use engine_world::{GameClock, SimulationFocus, SpotKind, WeatherState};
use town::{app, building, flat, pos, seconds, spot, told};

/// The well, east along the lane: near the cooper's house only.
const WELL: DVec3 = DVec3::new(70.0, 0.0, 8.0);

struct Street {
    app: App,
    /// The homemakers of the mill, the smithy and the cooper's house.
    wives: [Entity; 3],
    /// The bachelor's house has nobody to wash; the weaver is a homemaker away from home.
    bachelor: Entity,
    weaver: Entity,
}

fn person(app: &mut App, id: &str, groups: &[&str], home: &str, block: Block, at: DVec3) -> Entity {
    let mut r = Resident::new(
        id,
        Schedule {
            blocks: vec![block],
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

/// Four houses along a lane (their doors on the south side, z 4), a well far east.
fn street(hour: f64) -> Street {
    street_on(WASH_DAY as u64 + 7, hour)
}

fn street_on(day: u64, hour: f64) -> Street {
    let mut app = app();
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(day, hour)
    });
    app.world.resource_mut::<engine_npc::chat::Chats>().quiet = true;
    app.world
        .resource_mut::<engine_npc::market::Markets>()
        .quiet = true;
    app.world.spawn((
        Transform::from_translation(DVec3::new(0.0, 0.0, 160.0)),
        SimulationFocus::default(),
    ));
    building(&mut app, "mill", -30.0, -22.0);
    building(&mut app, "smithy", -12.0, -4.0);
    building(&mut app, "cooperage", 6.0, 14.0);
    building(&mut app, "lodging", 24.0, 32.0);
    spot(&mut app, WELL, SpotKind::Other("well".into()), "", "");
    let home = |room: &str| Block::new(0.0, 24.0, Activity::Work).in_room(room);
    let wives = [
        person(
            &mut app,
            "npc.miller_wife",
            &["household.miller", "trade.homemaker"],
            "mill",
            home("mill"),
            DVec3::new(-26.0, 0.0, 0.0),
        ),
        person(
            &mut app,
            "npc.smith_wife",
            &["household.smith", "trade.homemaker"],
            "smithy",
            home("smithy"),
            DVec3::new(-8.0, 0.0, 0.0),
        ),
        person(
            &mut app,
            "npc.cooper_wife",
            &["household.cooper", "trade.homemaker"],
            "cooperage",
            home("cooperage"),
            DVec3::new(10.0, 0.0, 0.0),
        ),
    ];
    let bachelor = person(
        &mut app,
        "npc.bachelor",
        &["household.lodger", "trade.labourer"],
        "lodging",
        home("lodging"),
        DVec3::new(28.0, 0.0, 0.0),
    );
    let weaver = person(
        &mut app,
        "npc.weaver",
        &["household.weaver", "trade.homemaker"],
        "lodging",
        Block::new(0.0, 24.0, Activity::Wander).in_room(""),
        DVec3::new(0.0, 0.0, 20.0),
    );
    seconds(&mut app, 0.5);
    Street {
        app,
        wives,
        bachelor,
        weaver,
    }
}

fn param(app: &App, e: Entity, name: &str) -> f32 {
    app.world
        .get::<AnimationParams>(e)
        .and_then(|a| a.values.get(name).copied())
        .unwrap_or(0.0)
}

/// The props (no parent) within `r` of `at`.
fn props_near(app: &mut App, at: DVec3, r: f64) -> usize {
    let mut q = app
        .world
        .query::<(&Transform, &MeshRenderer, Option<&ChildOf>)>();
    q.iter(&app.world)
        .filter(|(t, _, p)| p.is_none() && flat(t.translation, at) < r)
        .count()
}

#[test]
fn the_homemakers_wash_peg_it_out_and_run_it_in_when_it_rains() {
    let Street {
        mut app,
        wives,
        bachelor,
        weaver,
    } = street(9.0);
    seconds(&mut app, 2.0);
    let l = app.world.resource::<Laundry>();
    assert_eq!(l.washes().len(), 3, "three households wash");
    for w in l.washes() {
        assert!(wives.contains(&w.washer));
        assert!(w.yard.line.is_some(), "room for a line by {}", w.house);
    }
    assert!(
        !l.busy(bachelor) && !l.busy(weaver),
        "nobody to wash, or away"
    );
    let site = |app: &App, e: Entity| {
        app.world
            .resource::<Laundry>()
            .washes()
            .iter()
            .find(|w| w.washer == e)
            .map(|w| w.yard.site)
            .unwrap()
    };
    assert!(
        matches!(site(&app, wives[2]), Site::Well(_)),
        "the cooper's at the well"
    );
    assert!(
        matches!(site(&app, wives[0]), Site::Tub(_)),
        "the miller's in a tub"
    );
    // Washing: kneeling at it, beating the linen; a tub before the mill.
    let mut washed: HashSet<Entity> = HashSet::new();
    let mut at_well = false;
    let mut tub = false;
    let mut basket = false;
    let mut all_out = false;
    for _ in 0..400 {
        seconds(&mut app, 1.0);
        let l = app.world.resource::<Laundry>();
        for w in l.washes() {
            if w.washing() && param(&app, w.washer, "wash") == 1.0 {
                washed.insert(w.washer);
                let (at, _) = w.yard.site.place(w.yard.door);
                assert!(flat(pos(&app, w.washer), at) < 1.2, "at the site");
                at_well |= w.washer == wives[2] && flat(pos(&app, w.washer), WELL) < 1.5;
            }
            basket |= w.taking_in().is_none()
                && !w.washing()
                && !w.out()
                && param(&app, w.washer, "basket") == 1.0;
        }
        if l.washes().iter().all(|w| w.out()) {
            all_out = true;
            break;
        }
        if !tub && let Site::Tub(at) = site(&app, wives[0]) {
            tub = props_near(&mut app, at, 0.6) >= 1;
        }
    }
    assert_eq!(washed.len(), 3, "each washed: {washed:?}");
    assert!(at_well, "at the well");
    assert!(tub, "a tub before the mill");
    assert!(basket, "the basket carried");
    assert!(all_out, "all the washing out");
    let beats = told(&app, "wash").len();
    assert!(beats >= 30, "the linen beaten: {beats}");
    assert_eq!(told(&app, "washing_out").len(), 3);
    // Out on the lines: posts, a line and every piece by each house; the washers back at
    // their day, the poses down.
    seconds(&mut app, 3.0);
    let washes = app.world.resource::<Laundry>().washes().to_vec();
    for w in &washes {
        assert_eq!(w.hung, w.pieces.len());
        let [a, b] = w.yard.line.unwrap();
        let near = props_near(&mut app, a.lerp(b, 0.5), 2.6);
        assert!(
            near >= 3 + w.pieces.len(),
            "posts, line and washing: {near}"
        );
        let st = app.world.get::<ResidentState>(w.washer).unwrap();
        assert_ne!(st.activity, Activity::Laundry);
        assert_eq!(param(&app, w.washer, "wash"), 0.0);
        assert_eq!(param(&app, w.washer, "basket"), 0.0);
    }
    // Rain: they run out for it.
    app.world.resource_mut::<WeatherState>().precipitation_mm_h = 6.0;
    let mut ran = false;
    let mut cried = HashSet::new();
    for _ in 0..90 {
        seconds(&mut app, 1.0);
        let barks = app.world.resource::<Barks>();
        for &e in &wives {
            if barks.by(e, 0.0).any(|b| b.line == BarkLine::TheWashing) {
                cried.insert(e);
            }
        }
        let l = app.world.resource::<Laundry>();
        ran |= l.washes().iter().any(|w| w.taking_in() == Some(true));
        if l.washes().is_empty() {
            break;
        }
    }
    assert!(ran, "in a hurry");
    assert_eq!(cried.len(), 3, "\"The washing!\"");
    let ins = told(&app, "washing_in");
    assert_eq!(ins.len(), 3);
    assert!(ins.iter().all(|e| e.item == "rain"));
    assert!(
        app.world.resource::<Laundry>().washes().is_empty(),
        "all in"
    );
    for w in &washes {
        let [a, b] = w.yard.line.unwrap();
        assert_eq!(
            props_near(&mut app, a.lerp(b, 0.5), 2.6),
            0,
            "line and all taken in"
        );
    }
}

#[test]
fn it_comes_in_in_the_afternoon_and_no_wash_on_other_days_rain_or_quiet() {
    // Out in the morning, in at four in the afternoon, not in a hurry.
    let Street { mut app, .. } = street(9.0);
    for _ in 0..400 {
        seconds(&mut app, 1.0);
        let l = app.world.resource::<Laundry>();
        if !l.washes().is_empty() && l.washes().iter().all(|w| w.out()) {
            break;
        }
    }
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(WASH_DAY as u64 + 7, 17.0)
    });
    let mut calm = false;
    for _ in 0..90 {
        seconds(&mut app, 1.0);
        let l = app.world.resource::<Laundry>();
        calm |= l.washes().iter().any(|w| w.taking_in() == Some(false));
        if l.washes().is_empty() {
            break;
        }
    }
    assert!(calm, "taken in at leisure");
    let ins = told(&app, "washing_in");
    assert_eq!(ins.len(), 3);
    assert!(ins.iter().all(|e| e.item.is_empty()));
    // Another day, the rain, or quiet: no washing.
    let Street { mut app, .. } = street_on(WASH_DAY as u64 + 8, 9.0);
    seconds(&mut app, 3.0);
    assert!(
        app.world.resource::<Laundry>().washes().is_empty(),
        "not on another day"
    );
    let Street { mut app, .. } = street(7.0);
    app.world.resource_mut::<WeatherState>().precipitation_mm_h = 6.0;
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(WASH_DAY as u64 + 7, 9.0)
    });
    seconds(&mut app, 3.0);
    assert!(
        app.world.resource::<Laundry>().washes().is_empty(),
        "not in the rain"
    );
    let Street { mut app, .. } = street(7.0);
    app.world.resource_mut::<Laundry>().quiet = true;
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(WASH_DAY as u64 + 7, 9.0)
    });
    seconds(&mut app, 3.0);
    assert!(app.world.resource::<Laundry>().washes().is_empty(), "quiet");
}
