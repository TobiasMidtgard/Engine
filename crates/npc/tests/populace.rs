//! A town peopled from its plan (`engine_npc::populace`): three rafts over deep water joined by
//! two bridges, homes on the outer rafts, the market with its stalls, a shop and a tavern on
//! the middle one, a warehouse on the east raft. Nobody was written by hand.

mod town;

use std::sync::Arc;

use engine_core::prelude::*;
use engine_npc::days::{Activity, Resident, ResidentState};
use engine_npc::populace::{PlanHouse, PlanStall, PlanYard, TownPlan, Use, Walk, people_town};
use engine_npc::trades::MARKET_ROOM;
use engine_world::{
    GameClock, Ground, GroundQuery, GroundSample, SimulationFocus, UseSpot, Water, WaterQuery,
    WaterSample,
};
use town::{app, flat, pos, seconds};

/// Deck tops, meters over the water.
const DECK: f64 = 0.6;

/// Deep water everywhere, its bed 3 m down.
struct Lagoon;

impl GroundQuery for Lagoon {
    fn sample(&self, _: DVec3) -> Option<GroundSample> {
        Some(GroundSample {
            height: -3.0,
            normal: Vec3::Y,
            surface: Default::default(),
        })
    }
}

impl WaterQuery for Lagoon {
    fn sample(&self, _: DVec3) -> Option<WaterSample> {
        Some(WaterSample {
            surface_height: 0.0,
            depth: 3.0,
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

fn plan() -> TownPlan {
    let at = |x: f64, z: f64| DVec3::new(x, DECK, z);
    let house = |id: &str, use_: Use, x: f64| PlanHouse {
        id: id.into(),
        use_,
        floor: at(x, -5.0),
        half: DVec2::new(3.0, 3.5),
        yaw: 0.0,
        trade: String::new(),
    };
    let raft = |x: f64| Walk::new(at(x, 0.0), DVec2::new(12.0, 9.6), 0.0);
    let bridge = |x: f64| Walk::new(at(x, 2.0), DVec2::new(3.5, 0.8), 0.0);
    TownPlan {
        town: "raft".into(),
        seed: 11,
        walks: vec![
            raft(-30.0),
            raft(0.0),
            raft(30.0),
            bridge(-15.0),
            bridge(15.0),
        ],
        houses: vec![
            house("w1", Use::Home, -38.0),
            house("w2", Use::Home, -30.0),
            house("w3", Use::Home, -22.0),
            house("shop", Use::Shop, -6.0),
            house("inn", Use::Tavern, 6.0),
            house("store", Use::Warehouse, 26.0),
            house("e1", Use::Home, 37.0),
        ],
        yards: vec![PlanYard {
            name: MARKET_ROOM.into(),
            centre: at(0.0, 4.0),
            half: DVec2::new(10.0, 5.0),
            yaw: 0.0,
            crowd: 0,
        }],
        stalls: vec![
            PlanStall {
                at: at(-3.0, 4.0),
                facing: Vec3::Z,
            },
            PlanStall {
                at: at(3.0, 4.0),
                facing: Vec3::Z,
            },
        ],
        ..Default::default()
    }
}

fn lagoon(hour: f64, timescale: f64) -> (App, Vec<Entity>) {
    let mut app = app();
    app.insert_resource(Ground(Arc::new(Lagoon)));
    app.insert_resource(Water(Arc::new(Lagoon)));
    app.insert_resource(GameClock {
        timescale,
        ..GameClock::at(1, hour)
    });
    app.world.resource_mut::<engine_npc::chat::Chats>().quiet = true;
    app.world.spawn((
        Transform::from_translation(DVec3::new(0.0, 1.7, 40.0)),
        SimulationFocus::default(),
    ));
    let made = people_town(&mut app.world, &plan());
    assert_eq!(made.floors, 5);
    (app, made.folk)
}

fn role_of(app: &App, e: Entity) -> String {
    app.world.get::<Resident>(e).unwrap().groups[0].clone()
}

#[test]
fn the_planned_town_goes_to_work_over_its_bridges_and_nobody_walks_into_the_water() {
    // Before the labourers' day (each keeps it up to 21 minutes early or late), the clock
    // twenty times quick: the dockers of the west raft go to the warehouse.
    let (mut app, folk) = lagoon(5.1, 20.0);
    assert!(folk.len() >= 7, "a household in each home: {}", folk.len());
    let names: Vec<String> = folk
        .iter()
        .map(|&e| app.world.get::<Name>(e).unwrap().as_str().to_string())
        .collect();
    assert!(names.iter().all(|n| n.contains(' ')), "{names:?}");
    seconds(&mut app, 5.0);
    let dockers: Vec<Entity> = folk
        .iter()
        .copied()
        .filter(|&e| {
            let r = app.world.get::<Resident>(e).unwrap();
            r.groups.iter().any(|g| g == "faction.raft.store.warehouse") && pos(&app, e).x < -12.0
        })
        .collect();
    assert!(!dockers.is_empty(), "dockers from the west raft");
    let mut crossed = vec![false; dockers.len()];
    let mut lowest = f64::MAX;
    for _ in 0..(160 * 4) {
        seconds(&mut app, 0.25);
        for (k, &e) in dockers.iter().enumerate() {
            let p = pos(&app, e);
            // On a bridge: between the rafts, within its width.
            crossed[k] |= (p.x.abs() - 15.0).abs() < 2.5 && (p.z - 2.0).abs() < 1.0;
        }
        for &e in &folk {
            lowest = lowest.min(pos(&app, e).y);
        }
    }
    assert!(
        crossed.iter().all(|&c| c),
        "every docker of the west raft crossed by the bridges: {crossed:?}"
    );
    assert!(
        lowest > DECK - 0.25,
        "nobody in the water: lowest {lowest:.2}"
    );
    // At the warehouse's places on the quay, working.
    let spots: Vec<DVec3> = app
        .world
        .query::<(&Transform, &UseSpot)>()
        .iter(&app.world)
        .filter(|(_, s)| s.room == "raft.store.warehouse")
        .map(|(t, _)| t.translation)
        .collect();
    for &e in &dockers {
        let p = pos(&app, e);
        let st = app.world.get::<ResidentState>(e).unwrap();
        assert_eq!(st.activity, Activity::Work, "{}", role_of(&app, e));
        assert!(
            spots.iter().any(|&s| flat(s, p) < 1.0),
            "at a place on the quay: {p:?}"
        );
    }
}

#[test]
fn at_mid_morning_the_stallholders_keep_their_stalls_and_the_shop_and_inn_are_kept() {
    let (mut app, folk) = lagoon(10.0, 1.0);
    seconds(&mut app, 3.0);
    let stalls: Vec<(DVec3, String)> = app
        .world
        .query::<(&Transform, &UseSpot)>()
        .iter(&app.world)
        .filter(|(_, s)| s.kind == engine_world::SpotKind::Stall)
        .map(|(t, s)| (t.translation, s.owner.clone()))
        .collect();
    assert_eq!(stalls.len(), 2);
    for (at, owner) in &stalls {
        assert!(!owner.is_empty(), "each stall has its keeper");
        let keeper = folk
            .iter()
            .find(|&&e| &app.world.get::<Resident>(e).unwrap().id == owner)
            .copied()
            .unwrap();
        assert!(
            flat(pos(&app, keeper), *at) < 1.0,
            "{owner} at their stall: {:?}",
            pos(&app, keeper)
        );
    }
    let at_work = |room: &str| {
        folk.iter()
            .filter(|&&e| {
                let st = app.world.get::<ResidentState>(e).unwrap();
                st.activity == Activity::Work
                    && app
                        .world
                        .get::<Resident>(e)
                        .unwrap()
                        .schedule
                        .blocks
                        .iter()
                        .any(|b| b.room == room)
            })
            .count()
    };
    assert_eq!(
        at_work("raft.shop.shop"),
        1,
        "the shopkeeper at the counter"
    );
    assert_eq!(at_work("raft.inn.tavern"), 1, "the innkeeper");
}
