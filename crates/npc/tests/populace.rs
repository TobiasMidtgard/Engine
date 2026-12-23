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
use town::{app, flat, pos, seconds, told};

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
    lagoon_with(hour, timescale, 0)
}

/// The town with `strollers` strolling the market besides its people.
fn lagoon_with(hour: f64, timescale: f64, strollers: u32) -> (App, Vec<Entity>) {
    lagoon_of(plan(), hour, timescale, strollers)
}

/// The town of `plan`.
fn lagoon_of(mut plan: TownPlan, hour: f64, timescale: f64, strollers: u32) -> (App, Vec<Entity>) {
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
    plan.yards[0].crowd = strollers;
    let made = people_town(&mut app.world, &plan);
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
    // The quay kept still: this is the walk to work (the barge's work is the next test).
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    app.world
        .resource_mut::<engine_npc::busker::Busking>()
        .quiet = true;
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
    // At work: within, or out at the shop's board (a shop opens onto the street).
    let at_work = |room: &str| {
        folk.iter()
            .filter(|&&e| {
                let st = app.world.get::<ResidentState>(e).unwrap();
                (st.activity == Activity::Work || st.activity == Activity::Shopfront)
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

#[test]
fn the_barge_comes_in_and_its_cargo_is_carried_to_the_store_and_on_over_the_bridge() {
    let (mut app, folk) = lagoon(6.3, 5.0);
    let kinds = |app: &mut App, kind: &str| {
        app.world
            .query::<&UseSpot>()
            .iter(&app.world)
            .filter(|s| s.kind == engine_world::SpotKind::Other(kind.into()))
            .count()
    };
    assert_eq!(
        kinds(&mut app, "landing"),
        1,
        "the warehouse's landing at the raft's edge"
    );
    assert_eq!(kinds(&mut app, "store"), 1);
    assert_eq!(
        kinds(&mut app, "doorstep"),
        4,
        "the shop, the inn and both stalls"
    );
    let mut barge_seen = false;
    let mut carried = false;
    let mut lowest = f64::MAX;
    let mut over_bridge = false;
    for _ in 0..(300 * 4) {
        seconds(&mut app, 0.25);
        barge_seen |= app
            .world
            .query::<&Name>()
            .iter(&app.world)
            .any(|n| n.as_str() == "barge");
        for &e in &folk {
            let p = pos(&app, e);
            lowest = lowest.min(p.y);
            let held = app
                .world
                .get::<engine_world::animation::AnimationParams>(e)
                .is_some_and(|a| a.get("carry_load") > 0.5);
            carried |= held;
            over_bridge |= held && (p.x - 15.0).abs() < 2.5 && (p.z - 2.0).abs() < 1.0;
        }
    }
    let barged = told(&app, "barge_in");
    assert_eq!(barged.len(), 1, "one barge in: {barged:?}");
    assert!(barge_seen, "the barge lay alongside");
    let unloaded = told(&app, "unload_goods").len();
    let delivered = told(&app, "deliver_goods");
    assert!(unloaded >= 4, "carried up to the store: {unloaded}");
    assert!(
        delivered.len() >= 2,
        "and on to the doorsteps: {}",
        delivered.len()
    );
    assert!(carried && over_bridge, "carried in arms over the bridge");
    for d in &delivered {
        let wants = match d.place.as_str() {
            "raft.inn.tavern" => "barrel",
            "raft.shop.shop" => "crate",
            _ => continue,
        };
        assert_eq!(d.item, wants, "what each doorstep takes: {d:?}");
    }
    assert!(
        lowest > DECK - 0.25,
        "nobody in the water: lowest {lowest:.2}"
    );
}

#[test]
fn at_nightfall_the_lamplighter_lights_the_lamps_one_by_one_and_at_dawn_puts_them_out() {
    let (mut app, folk) = lagoon(19.9, 1.0);
    let lighter = folk
        .iter()
        .copied()
        .find(|&e| {
            app.world
                .get::<Resident>(e)
                .unwrap()
                .groups
                .iter()
                .any(|g| g == "trade.lamplighter")
        })
        .expect("the town has a lamplighter");
    let lamps: Vec<DVec3> = app
        .world
        .query::<(&Transform, &UseSpot)>()
        .iter(&app.world)
        .filter(|(_, s)| s.kind == engine_world::SpotKind::Other("lamp".into()))
        .map(|(t, _)| t.translation)
        .collect();
    assert!(
        lamps.len() >= 6,
        "lamps at the bridges and the market: {}",
        lamps.len()
    );
    let burning = |app: &App| app.world.resource::<engine_npc::lamp::Lamps>().burning();
    let lights = |app: &mut App| {
        app.world
            .query::<&engine_render::PointLight>()
            .iter(&app.world)
            .count()
    };
    seconds(&mut app, 2.0);
    assert_eq!(burning(&app), 0, "dark before nightfall");
    // Nightfall: one by one, the lamplighter beside each as it catches.
    app.world.resource_mut::<GameClock>().set_hour(20.02);
    let mut lit = 0;
    let mut times = Vec::new();
    let mut lowest = f64::MAX;
    for k in 0..(400 * 4) {
        seconds(&mut app, 0.25);
        lowest = lowest.min(pos(&app, lighter).y);
        let now = burning(&app);
        if now > lit {
            assert_eq!(now, lit + 1, "one at a time");
            let p = pos(&app, lighter);
            assert!(
                lamps.iter().any(|l| flat(*l, p) < 1.3),
                "beside the lamp it lights: {p:?}"
            );
            times.push(k);
            lit = now;
        }
        if lit == lamps.len() {
            break;
        }
    }
    assert_eq!(lit, lamps.len(), "every lamp lit");
    assert!(lights(&mut app) >= lamps.len(), "each lamp a light");
    assert!(
        times.windows(2).all(|w| w[1] - w[0] >= 8),
        "a walk between lamps: {times:?}"
    );
    assert!(lowest > DECK - 0.25, "not into the water: {lowest:.2}");
    assert_eq!(told(&app, "light_lamp").len(), lamps.len());
    // Lit through the night, out at dawn.
    app.world.resource_mut::<GameClock>().set_hour(2.0);
    seconds(&mut app, 3.0);
    assert_eq!(burning(&app), lamps.len(), "through the night");
    app.world.resource_mut::<GameClock>().set_hour(5.3);
    for _ in 0..(400 * 4) {
        seconds(&mut app, 0.25);
        if burning(&app) == 0 {
            break;
        }
    }
    assert_eq!(burning(&app), 0, "out at dawn");
    assert_eq!(told(&app, "snuff_lamp").len(), lamps.len());
}

#[test]
fn on_a_working_morning_the_street_players_play_to_a_crowd_and_the_hat_goes_round() {
    let (mut app, folk) = lagoon_with(10.02, 1.0, 8);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    // The lodger's fingers kept still: this is the show (the next test is the cutpurse's).
    app.world
        .resource_mut::<engine_npc::cutpurse::Cutpurses>()
        .quiet = true;
    let pitches: Vec<DVec3> = app
        .world
        .query::<(&Transform, &UseSpot)>()
        .iter(&app.world)
        .filter(|(_, s)| s.kind == engine_world::SpotKind::Other("pitch".into()))
        .map(|(t, _)| t.translation)
        .collect();
    assert!(!pitches.is_empty(), "a pitch in the market");
    let players: Vec<Entity> = folk
        .iter()
        .copied()
        .filter(|&e| {
            app.world
                .get::<Resident>(e)
                .unwrap()
                .groups
                .iter()
                .any(|g| g == "trade.busker")
        })
        .collect();
    assert!(
        !players.is_empty() && players.len() <= pitches.len(),
        "a player, a pitch each: {} for {}",
        players.len(),
        pitches.len()
    );
    let (mut most, mut booth, mut lowest) = (0usize, false, f64::MAX);
    let mut watched_close = true;
    let mut strollers_watching = 0usize;
    for _ in 0..(420 * 4) {
        seconds(&mut app, 0.25);
        for &e in &folk {
            lowest = lowest.min(pos(&app, e).y);
        }
        let b = app.world.resource::<engine_npc::busker::Busking>().clone();
        booth |= !b.booths.is_empty();
        assert!(
            b.booths.len() <= 1,
            "one puppeteer, one booth: {:?}",
            b.booths
        );
        for s in &b.shows {
            if s.playing() {
                most = most.max(s.crowd.len());
                for w in &s.crowd {
                    // Settled watchers stand before the pitch, facing it.
                    let p = pos(&app, w.who);
                    if flat(p, s.ring(w.slot)) < 0.5 && flat(p, s.ring_middle()) > 5.0 {
                        watched_close = false;
                    }
                }
            }
        }
        let watching = app
            .world
            .query::<&engine_npc::crowd::CrowdAgent>()
            .iter(&app.world)
            .filter(|a| matches!(a.errand, engine_npc::crowd::Errand::Watch { .. }))
            .count();
        strollers_watching = strollers_watching.max(watching);
        if !told(&app, "busked").is_empty() {
            break;
        }
    }
    eprintln!("street players: crowd of {most} at most, {strollers_watching} strollers");
    assert!(
        strollers_watching >= 2,
        "strollers stopped to watch: {strollers_watching}"
    );
    assert!(booth, "the puppet booth up");
    assert!(!told(&app, "busk").is_empty(), "a set played");
    assert!(most >= 2, "a crowd gathered: {most}");
    assert!(watched_close, "the crowd round the pitch");
    let busked = told(&app, "busked");
    assert!(!busked.is_empty(), "the hat picked up");
    let coins = told(&app, "toss_coin")
        .iter()
        .filter(|c| c.target == busked[0].actor)
        .count();
    assert!(coins >= 1, "someone gave");
    assert_eq!(busked[0].amount as usize, coins);
    assert!(lowest > DECK - 0.25, "not into the water: {lowest:.2}");
}

#[test]
fn a_cutpurse_works_the_show_crowd_and_the_market_runs_them_down_to_the_stocks() {
    let (mut app, folk) = lagoon_with(10.02, 1.0, 8);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    // Every lift felt: the chase, not the luck, is under test.
    app.world
        .resource_mut::<engine_npc::cutpurse::Cutpurses>()
        .felt_in_100 = Some(100);
    let stocks: Vec<DVec3> = app
        .world
        .query::<(&Transform, &UseSpot)>()
        .iter(&app.world)
        .filter(|(_, s)| s.kind == engine_world::SpotKind::Other("stocks".into()))
        .map(|(t, _)| t.translation)
        .collect();
    assert_eq!(stocks.len(), 1, "stocks on the market");
    let nip: Vec<Entity> = folk
        .iter()
        .copied()
        .filter(|&e| {
            app.world
                .get::<Resident>(e)
                .unwrap()
                .groups
                .iter()
                .any(|g| g == engine_npc::cutpurse::GROUP)
        })
        .collect();
    assert_eq!(nip.len(), 1, "a lodger at the inn with light fingers");
    let nip = nip[0];
    assert!(
        app.world
            .get::<Resident>(nip)
            .unwrap()
            .home
            .contains("tavern"),
        "lodging at the inn"
    );
    let (mut lowest, mut behind, mut ran_m, mut last) = (f64::MAX, false, 0.0f64, None);
    for _ in 0..(480 * 4) {
        seconds(&mut app, 0.25);
        for &e in &folk {
            lowest = lowest.min(pos(&app, e).y);
        }
        let c = app.world.resource::<engine_npc::cutpurse::Cutpurses>();
        let p = pos(&app, nip);
        match c.job(nip) {
            Some(engine_npc::cutpurse::Job::Lingering { stand, .. }) => {
                behind |= flat(p, stand) < 0.8;
            }
            Some(engine_npc::cutpurse::Job::Fleeing { .. }) => {
                if let Some(l) = last {
                    ran_m += flat(p, l);
                }
                last = Some(p);
            }
            _ => {}
        }
        if !told(&app, "taken").is_empty() || !told(&app, "got_away").is_empty() {
            break;
        }
    }
    let cut = told(&app, "cut_purse");
    assert!(behind, "it stood behind its mark in the crowd");
    assert_eq!(cut.len(), 1, "a purse cut");
    assert_eq!(cut[0].actor, Some(nip));
    let mark = cut[0].target.expect("from someone");
    // One of the town, or one of the market's strollers.
    assert!(
        mark != nip
            && (folk.contains(&mark)
                || app
                    .world
                    .get::<engine_npc::crowd::CrowdAgent>(mark)
                    .is_some())
    );
    assert!(
        told(&app, "hue").iter().any(|h| h.actor == Some(nip)),
        "the hue and cry raised"
    );
    assert!(!told(&app, "fled").is_empty(), "it ran");
    assert!(ran_m > 3.0, "it ran some way: {ran_m:.1} m");
    let seized = told(&app, "seized");
    eprintln!(
        "cutpurse: ran {ran_m:.1} m, seized {}, got away {}",
        seized.len(),
        told(&app, "got_away").len()
    );
    assert_eq!(seized.len(), 1, "run down in the market");
    let by = seized[0].target.expect("by someone");
    assert!(folk.contains(&by) && by != nip);
    assert!(!told(&app, "taken").is_empty(), "given over");
    // The inn's dog ran with the hue, barking at the cutpurse.
    let bays = told(&app, "dog_bays");
    assert_eq!(bays.len(), 1, "the dog bayed once at them");
    assert_eq!(bays[0].actor, Some(nip));
    // Walked to the stocks and locked in.
    let mut locked = false;
    for _ in 0..(120 * 4) {
        seconds(&mut app, 0.25);
        locked = told(&app, "stocks").iter().any(|s| s.actor == Some(nip));
        if locked {
            break;
        }
    }
    assert!(locked, "in the stocks");
    assert!(flat(pos(&app, nip), stocks[0]) < 1.2, "at the stocks");
    assert!(lowest > DECK - 0.25, "not into the water: {lowest:.2}");
}

#[test]
fn the_inns_dog_lies_by_the_door_and_goes_its_rounds_begging_at_the_stalls() {
    let (mut app, folk) = lagoon(10.0, 1.0);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    let dogs: Vec<Entity> = app
        .world
        .query_filtered::<Entity, With<engine_npc::town_dog::TownDog>>()
        .iter(&app.world)
        .collect();
    assert_eq!(dogs.len(), 1, "one dog in town");
    let dog = dogs[0];
    let d = app
        .world
        .get::<engine_npc::town_dog::TownDog>(dog)
        .unwrap()
        .clone();
    let innkeeper = folk
        .iter()
        .copied()
        .find(|&e| role_of(&app, e) == "trade.innkeeper");
    assert_eq!(d.owner, innkeeper, "the innkeeper's dog");
    let stalls: Vec<(DVec3, String)> = app
        .world
        .query::<(&Transform, &UseSpot)>()
        .iter(&app.world)
        .filter(|(_, s)| s.kind == engine_world::SpotKind::Stall)
        .map(|(t, s)| (t.translation, s.owner.clone()))
        .collect();
    // This plan's stalls sell greens and candles: make one keeper a fishmonger.
    let keeper = folk
        .iter()
        .copied()
        .find(|&e| app.world.get::<Resident>(e).unwrap().id == stalls[0].1)
        .unwrap();
    app.world
        .get_mut::<Resident>(keeper)
        .unwrap()
        .groups
        .retain(|g| !g.starts_with("ware."));
    app.world
        .get_mut::<Resident>(keeper)
        .unwrap()
        .groups
        .push("ware.fish".into());
    let stalls: Vec<DVec3> = stalls.into_iter().map(|s| s.0).collect();
    let mut tossed = 0;
    let mut said = app
        .world
        .resource::<Messages<engine_world::StoryEvent>>()
        .get_cursor();
    let (mut lowest, mut lay, mut at_stall, mut jobs) = (f64::MAX, 0, false, Vec::new());
    for _ in 0..(900 * 4) {
        seconds(&mut app, 0.25);
        let p = pos(&app, dog);
        lowest = lowest.min(p.y);
        let msgs = app.world.resource::<Messages<engine_world::StoryEvent>>();
        tossed += said
            .read(msgs)
            .filter(|e| e.kind == "toss_scrap" && e.actor == Some(keeper) && e.item == "fish")
            .count();
        let d = app.world.get::<engine_npc::town_dog::TownDog>(dog).unwrap();
        if d.job == engine_npc::town_dog::DogJob::Lie && flat(p, d.rest) < 1.0 {
            lay += 1;
        }
        if matches!(
            d.job,
            engine_npc::town_dog::DogJob::Beg {
                asking: Some(_),
                ..
            }
        ) {
            at_stall |= stalls.iter().any(|&s| flat(s, p) < 2.4);
        }
        let name = format!("{:?}", d.job);
        let name = name.split([' ', '{']).next().unwrap_or("").to_string();
        if jobs.last() != Some(&name) {
            jobs.push(name);
        }
    }
    let d = app.world.get::<engine_npc::town_dog::TownDog>(dog).unwrap();
    assert!(lay > 4 * 120, "lay by its door a good while: {} s", lay / 4);
    assert!(jobs.iter().any(|j| j == "Beg"), "begged: {jobs:?}");
    assert!(at_stall, "sat at a stall to beg");
    assert!(d.rounds >= 3, "rounds {}", d.rounds);
    assert_eq!(tossed as u32, d.scraps, "every scrap told");
    assert!(
        jobs.iter().any(|j| j == "Follow" || j == "Greet"),
        "went after the children or to someone standing about: {jobs:?}"
    );
    assert!(lowest > DECK - 0.3, "in the water: {lowest}");
}

#[test]
fn the_milkmaid_cries_her_milk_round_the_houses_and_they_come_out_to_buy() {
    let (mut app, folk) = lagoon(6.6, 1.0);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    app.world
        .resource_mut::<engine_npc::hawker::Hawkers>()
        .buy_in_100 = Some(100);
    let hawker = |app: &App, ware: &str| {
        folk.iter().copied().find(|&e| {
            let r = app.world.get::<Resident>(e).unwrap();
            r.groups.iter().any(|g| g == engine_npc::hawker::GROUP)
                && r.groups.iter().any(|g| *g == format!("hawker.{ware}"))
        })
    };
    let milk = hawker(&app, "milk").expect("a milkmaid");
    let pies = hawker(&app, "pies").expect("a pieman");
    let stops: Vec<DVec3> = app
        .world
        .query::<(&Transform, &UseSpot)>()
        .iter(&app.world)
        .filter(|(_, s)| s.kind == engine_world::SpotKind::Other("hawk".into()))
        .map(|(t, _)| t.translation)
        .collect();
    assert!(stops.len() >= 3, "stops before the houses: {}", stops.len());
    let (mut served_close, mut lowest, mut at_stops) = (false, f64::MAX, 0);
    let (mut was_crying, mut faced) = (false, false);
    for _ in 0..(900 * 4) {
        seconds(&mut app, 0.25);
        for &e in &folk {
            lowest = lowest.min(pos(&app, e).y);
        }
        let h = app.world.resource::<engine_npc::hawker::Hawkers>();
        assert!(h.of(pies).is_none(), "no pies at breakfast");
        let crying = h.of(milk).is_some_and(|r| r.crying());
        if crying && !was_crying {
            at_stops += stops.iter().any(|s| flat(*s, pos(&app, milk)) < 1.2) as u32;
        }
        was_crying = crying;
        for b in &h.buyers {
            if matches!(b.stage, engine_npc::hawker::BuyStage::Served { .. }) {
                // Face to face over the pails.
                let ht = app.world.get::<Transform>(milk).unwrap();
                let bt = app.world.get::<Transform>(b.who).unwrap();
                let to = (bt.translation - ht.translation)
                    .with_y(0.0)
                    .normalize_or_zero();
                faced |=
                    ht.forward().as_dvec3().dot(to) > 0.7 && bt.forward().as_dvec3().dot(-to) > 0.7;
            }
            if matches!(b.stage, engine_npc::hawker::BuyStage::Served { .. }) {
                served_close |= flat(pos(&app, b.who), pos(&app, milk)) < 1.8;
            }
        }
    }
    let h = app.world.resource::<engine_npc::hawker::Hawkers>();
    let cried = told(&app, "hawk")
        .iter()
        .filter(|e| e.actor == Some(milk))
        .count() as u32;
    assert!(cried >= 3, "cried at {cried} stops");
    assert_eq!(at_stops, cried, "cried where the stops are");
    let mut bought: Vec<Entity> = told(&app, "buy")
        .iter()
        .filter(|e| e.target == Some(milk) && e.item == "milk")
        .filter_map(|e| e.actor)
        .collect();
    bought.sort_by_key(|e| e.index_u32());
    bought.dedup();
    assert!(bought.len() >= 2, "households bought: {}", bought.len());
    assert!(served_close, "served up close");
    assert!(faced, "the milkmaid and her buyer face each other");
    assert!(h.of(milk).is_none(), "the round done: {:?}", h.of(milk));
    assert!(h.buyers.is_empty(), "everyone back in");
    assert!(lowest > DECK - 0.3, "in the water: {lowest}");
}

#[test]
fn the_street_sweeps_its_steps_in_the_morning_and_splits_its_firewood_after() {
    use engine_npc::chores::{Chore, Chores, Step};
    let (mut app, folk) = lagoon(6.6, 1.0);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    app.world.resource_mut::<Chores>().in_100 = Some(100);
    let homes: Vec<String> = {
        let mut v: Vec<String> = folk
            .iter()
            .map(|&e| app.world.get::<Resident>(e).unwrap().home.clone())
            .filter(|h| !h.is_empty())
            .collect();
        v.sort();
        v.dedup();
        v
    };
    let day = app.world.resource::<GameClock>().day();
    let first = |app: &App, chore: Chore| {
        let c = app.world.resource::<Chores>();
        homes
            .iter()
            .filter_map(|h| c.hour_of(h, chore, day))
            .fold(f64::MAX, f64::min)
    };
    let at = |app: &mut App, hour: f64| {
        app.insert_resource(GameClock {
            timescale: 1.0,
            ..GameClock::at(day, hour)
        });
    };
    // A while before the street sweeps: the yards found, the woodpiles laid.
    let sweep = first(&app, Chore::Sweep);
    at(&mut app, sweep - 0.02);
    let (mut lowest, mut swept_close, mut sweeping) = (f64::MAX, true, 0);
    for _ in 0..(4 * 640) {
        seconds(&mut app, 0.25);
        for &e in &folk {
            lowest = lowest.min(pos(&app, e).y);
        }
        let c = app.world.resource::<Chores>();
        for j in &c.jobs {
            if let Step::Sweeping { .. } = j.step
                && j.talk.is_none()
            {
                sweeping += 1;
                let door = c.yards[&j.home].unwrap().door;
                // On the step or just before it, out of doors.
                swept_close &= flat(j.place, door) < 2.0;
            }
        }
    }
    let piles = app
        .world
        .query::<&Name>()
        .iter(&app.world)
        .filter(|n| n.as_str() == "woodpile")
        .count();
    assert!(piles >= 2, "woodpiles beside the houses: {piles}");
    let mut swept: Vec<Entity> = told(&app, "sweep").iter().filter_map(|e| e.actor).collect();
    swept.sort_by_key(|e| e.index_u32());
    swept.dedup();
    assert!(swept.len() >= 3, "households swept: {}", swept.len());
    assert!(sweeping > 200 && swept_close, "swept before their doors");
    assert!(
        !told(&app, "greet").is_empty(),
        "neighbours out at once call across"
    );
    assert!(
        app.world.resource::<Chores>().jobs.is_empty(),
        "all back in"
    );
    // Home from work: the first household's firewood.
    let wood = first(&app, Chore::Wood);
    at(&mut app, wood - 0.005);
    for _ in 0..(4 * 150) {
        seconds(&mut app, 0.25);
        for &e in &folk {
            lowest = lowest.min(pos(&app, e).y);
        }
    }
    let fw = told(&app, "firewood");
    assert!(
        fw.iter().any(|e| e.amount >= 8.0),
        "split and carried in: {fw:?}"
    );
    assert!(lowest > DECK - 0.3, "in the water: {lowest}");
}

#[test]
fn of_a_fine_evening_the_street_sits_out_and_calls_its_children_in() {
    use engine_npc::evening::Evenings;
    let (mut app, folk) = lagoon(18.4, 1.0);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    app.world
        .resource_mut::<engine_npc::chores::Chores>()
        .in_100 = Some(0);
    {
        let mut ev = app.world.resource_mut::<Evenings>();
        ev.in_100 = Some(100);
        ev.visits_in_100 = Some(100);
        ev.stay_in_100 = Some(100);
    }
    let day = app.world.resource::<GameClock>().day();
    let at = |app: &mut App, hour: f64| {
        app.insert_resource(GameClock {
            timescale: 1.0,
            ..GameClock::at(day, hour)
        });
    };
    // Out after supper: sat by the doors, a neighbour over, the children out to play.
    let first_out = {
        let ev = app.world.resource::<Evenings>();
        let mut homes: Vec<String> = folk
            .iter()
            .map(|&e| app.world.get::<Resident>(e).unwrap().home.clone())
            .filter(|h| !h.is_empty())
            .collect();
        homes.sort();
        homes.dedup();
        homes
            .iter()
            .filter_map(|h| ev.out_hour(h, day))
            .fold(f64::MAX, f64::min)
    };
    at(&mut app, first_out - 0.01);
    let (mut lowest, mut most_sat, mut stools, mut close) = (f64::MAX, 0, 0, true);
    for _ in 0..(4 * 420) {
        seconds(&mut app, 0.25);
        for &e in &folk {
            lowest = lowest.min(pos(&app, e).y);
        }
        let ev = app.world.resource::<Evenings>();
        let sat: Vec<_> = ev.sitters.iter().filter(|s| s.sat.is_some()).collect();
        most_sat = most_sat.max(sat.len());
        for s in &sat {
            close &= flat(pos(&app, s.who), s.seat) < 0.7;
        }
        stools = stools.max(
            app.world
                .query::<&Name>()
                .iter(&app.world)
                .filter(|n| n.as_str() == "stool")
                .count(),
        );
    }
    let households = |kind: &str| {
        let mut v: Vec<String> = told(&app, kind).iter().map(|e| e.item.clone()).collect();
        v.sort();
        v.dedup();
        v.len()
    };
    assert!(
        households("sit_out") >= 3,
        "households out: {}",
        households("sit_out")
    );
    assert!(most_sat >= 3 && close, "sat by their doors: {most_sat}");
    assert!(stools >= 3, "on stools: {stools}");
    assert!(!told(&app, "visit").is_empty(), "a neighbour over");
    assert!(households("out_to_play") >= 2, "children out");
    // Called in before bed.
    let call = {
        let ev = app.world.resource::<Evenings>();
        ev.players
            .iter()
            .map(|p| Evenings::call_hour(&p.home, day))
            .fold(f64::MAX, f64::min)
    };
    assert!(call < 20.0, "children still out to call: {call}");
    at(&mut app, call - 0.005);
    for _ in 0..(4 * 240) {
        seconds(&mut app, 0.25);
        for &e in &folk {
            lowest = lowest.min(pos(&app, e).y);
        }
    }
    assert!(!told(&app, "call_in").is_empty(), "called from the door");
    assert!(
        !told(&app, "came_in").is_empty(),
        "the children home to the door"
    );
    assert!(
        app.world.resource::<Evenings>().callers.is_empty(),
        "the caller back to its stool once they are in"
    );
    assert!(lowest > DECK - 0.3, "in the water: {lowest}");
}

#[test]
fn caught_in_a_shower_the_street_runs_for_the_doorways_and_steps_out_after() {
    use engine_npc::showers::{Showers, Stage};
    // Market morning, a crowd strolling the yard besides the town's own.
    let (mut app, folk) = lagoon_with(9.9, 1.0, 8);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    app.world
        .resource_mut::<engine_npc::chores::Chores>()
        .in_100 = Some(0);
    let rain = |app: &mut App, mm: f32| {
        let mut w = app.world.resource_mut::<engine_world::WeatherState>();
        w.precipitation_mm_h = mm;
        w.precipitation_kind = engine_world::PrecipitationKind::Rain;
    };
    seconds(&mut app, 30.0);
    // Three of the west raft out in the street before the third raft's house, and three of
    // the third raft before the west raft's, far from their own doors.
    let by_id = |app: &App, id: &str| {
        *folk
            .iter()
            .find(|&&e| app.world.get::<Resident>(e).unwrap().id == id)
            .unwrap()
    };
    for (k, (id, x)) in [
        ("npc.raft.w1.0", -21.0),
        ("npc.raft.w1.1", -23.0),
        ("npc.raft.w1.2", -24.5),
        ("npc.raft.w3.0", -37.0),
        ("npc.raft.w3.1", -39.0),
        ("npc.raft.w3.2", -36.0),
    ]
    .into_iter()
    .enumerate()
    {
        let e = by_id(&app, id);
        town::put(&mut app, e, DVec3::new(x, 0.6, 2.5 + (k % 2) as f64 * 1.5));
    }
    // It comes on: those out run for the doorways (or home, the near ones).
    rain(&mut app, 7.0);
    let (mut most_under, mut doors, mut lowest, mut ran) = (0, 0, f64::MAX, false);
    for _ in 0..(4 * 70) {
        seconds(&mut app, 0.25);
        for &e in &folk {
            lowest = lowest.min(pos(&app, e).y);
        }
        let sh = app.world.resource::<Showers>();
        let under: Vec<_> = sh
            .caught
            .iter()
            .filter(|c| matches!(c.stage, Stage::Under(_)))
            .collect();
        most_under = most_under.max(under.len());
        let mut d: Vec<&str> = under.iter().map(|c| c.door.as_str()).collect();
        d.sort();
        d.dedup();
        doors = doors.max(d.len());
        ran |= sh.caught.iter().any(|c| {
            c.stage == Stage::Running
                && app
                    .world
                    .get::<ResidentState>(c.who)
                    .is_some_and(|s| s.activity == Activity::Shower)
        });
    }
    let caught = told(&app, "rained_on").len();
    eprintln!(
        "rained on: {:?}",
        told(&app, "rained_on")
            .iter()
            .map(|e| e.item.clone())
            .collect::<Vec<_>>()
    );
    assert!(caught >= 4, "caught in it: {caught}");
    assert!(ran, "running for it");
    assert!(
        most_under >= 3 && doors >= 2,
        "under the doorways: {most_under} at {doors} doors"
    );
    // It passes: they wait to be sure, step out and go on.
    rain(&mut app, 0.0);
    seconds(&mut app, 40.0);
    let over = told(&app, "shower_over").len();
    assert!(over >= 3, "stepped out after: {over}");
    assert!(
        app.world.resource::<Showers>().caught.is_empty(),
        "all back to their day"
    );
    assert!(lowest > -0.5, "nobody in the water: {lowest:.2}");
}

#[test]
fn the_shop_lets_down_its_board_sells_over_it_to_the_street_and_shuts_at_evening() {
    use engine_npc::shops::{KeepStage, Shops};
    // Late afternoon: the shop is open on its keeper's arrival; every household sends round.
    let (mut app, folk) = lagoon_with(16.3, 1.0, 8);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    app.world
        .resource_mut::<engine_npc::chores::Chores>()
        .in_100 = Some(0);
    {
        let mut s = app.world.resource_mut::<Shops>();
        s.buy_in_100 = Some(100);
        s.browse_in_100 = Some(100);
    }
    let (mut tending, mut most_buyers, mut lowest) = (false, 0, f64::MAX);
    for _ in 0..(4 * 150) {
        seconds(&mut app, 0.25);
        for &e in &folk {
            lowest = lowest.min(pos(&app, e).y);
        }
        let s = app.world.resource::<Shops>();
        tending |= s
            .shops
            .iter()
            .any(|sh| sh.open && matches!(sh.stage, KeepStage::Tending));
        most_buyers = most_buyers.max(s.buyers.len());
    }
    let fronts = app.world.resource::<Shops>().fronts.clone();
    eprintln!(
        "fronts: {:?}",
        fronts
            .iter()
            .map(|(k, v)| (k, v.is_some()))
            .collect::<Vec<_>>()
    );
    for k in ["shop_open", "to_shop", "browse", "buy"] {
        eprintln!("{k}: {}", told(&app, k).len());
    }
    assert!(!told(&app, "shop_open").is_empty(), "the board let down");
    assert!(tending, "the keeper at the board");
    assert!(most_buyers >= 2, "buyers at the board: {most_buyers}");
    let bought = told(&app, "buy").len();
    assert!(bought >= 2, "sold over the board: {bought}");
    // Evening: the wares taken in, the shutter put up, the keeper home.
    app.insert_resource(GameClock {
        timescale: 1.0,
        ..GameClock::at(1, 17.45)
    });
    seconds(&mut app, 40.0);
    assert!(!told(&app, "shop_shut").is_empty(), "shut for the day");
    let s = app.world.resource::<Shops>();
    assert!(s.shops.iter().all(|sh| !sh.open), "no board left down");
    assert!(s.buyers.is_empty(), "nobody left waiting");
    assert!(lowest > -0.5, "nobody in the water: {lowest:.2}");
}

#[test]
fn on_a_fair_day_a_household_limewashes_the_wall_beside_its_door() {
    use engine_npc::limewash::Limewash;
    let (mut app, folk) = lagoon_of(plan(), 17.62, 1.0, 8);
    {
        let mut l = app.world.resource_mut::<Limewash>();
        l.wash_in_100 = Some(100);
        l.start_h = Some(17.6);
    }
    let (mut washing, mut lowest) = (false, f64::MAX);
    for _ in 0..(4 * 150) {
        seconds(&mut app, 0.25);
        let l = app.world.resource::<Limewash>();
        for &e in &folk {
            lowest = lowest.min(pos(&app, e).y);
            washing |= l.busy(e)
                && app
                    .world
                    .get::<ResidentState>(e)
                    .is_some_and(|s| s.activity == Activity::Chore);
        }
    }
    let l = app.world.resource::<Limewash>();
    let walls = l.walls.values().filter(|w| w.is_some()).count();
    let most = l.washed.values().map(|w| w.0).fold(0.0, f64::max);
    eprintln!("walls {walls} of {}, most washed {most:.2}", l.walls.len());
    assert!(walls >= 2, "room to wash before a few homes");
    assert!(
        !told(&app, "limewash_begun").is_empty(),
        "out with the bucket"
    );
    assert!(washing, "at it before the wall");
    assert!(most > 0.15, "a good stretch of the wall white: {most:.2}");
    assert!(lowest > -0.5, "nobody in the water: {lowest:.2}");
    // Rain: in with the bucket, the white left on the wall.
    let done: f64 = l.washed.values().map(|w| w.0).sum();
    app.world.resource_mut::<Limewash>().quiet = true;
    seconds(&mut app, 5.0);
    let l = app.world.resource::<Limewash>();
    assert!(l.jobs.is_empty(), "nobody left washing");
    let after: f64 = l.washed.values().map(|w| w.0).sum();
    assert!((after - done).abs() < 0.02, "what was done stays done");
}

#[test]
fn on_a_fair_morning_the_cooper_works_before_the_door_and_takes_it_in_at_evening() {
    use engine_npc::crafts::{Crafts, Stage};
    // The east raft's store a cooper's workshop.
    let mut plan = plan();
    let store = plan.houses.iter_mut().find(|h| h.id == "store").unwrap();
    store.use_ = Use::Workshop;
    store.trade = "cooper".into();
    let (mut app, folk) = lagoon_of(plan, 8.6, 1.0, 8);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    {
        let mut c = app.world.resource_mut::<Crafts>();
        c.out_in_100 = Some(100);
        c.watch_in_100 = Some(100);
    }
    let (mut working, mut most, mut lowest, mut crafting) = (false, 0u8, f64::MAX, false);
    for _ in 0..(4 * 200) {
        seconds(&mut app, 0.25);
        for &e in &folk {
            lowest = lowest.min(pos(&app, e).y);
            crafting |= app
                .world
                .get::<ResidentState>(e)
                .is_some_and(|s| s.activity == Activity::Craft);
        }
        let c = app.world.resource::<Crafts>();
        working |= c.works.iter().any(|w| w.laid && w.stage == Stage::Working);
        most = most.max(c.works.iter().map(|w| w.made).max().unwrap_or(0));
    }
    let pitches = app.world.resource::<Crafts>().pitches.clone();
    eprintln!(
        "pitches: {:?}",
        pitches
            .iter()
            .map(|(k, v)| (k, v.as_ref().map(|p| p.craft)))
            .collect::<Vec<_>>()
    );
    for k in ["craft_out", "craft_made", "watch"] {
        eprintln!("{k}: {}", told(&app, k).len());
    }
    assert!(!told(&app, "craft_out").is_empty(), "the work carried out");
    assert!(working && crafting, "at work before the door");
    assert!(most >= 1, "a cask done and set by the wall: {most}");
    // Evening: all of it carried back in.
    app.insert_resource(GameClock {
        timescale: 1.0,
        ..GameClock::at(1, 17.3)
    });
    seconds(&mut app, 40.0);
    assert!(!told(&app, "craft_in").is_empty(), "taken in at evening");
    let c = app.world.resource::<Crafts>();
    assert!(c.works.iter().all(|w| !w.laid), "nothing left out");
    assert!(c.watchers.is_empty(), "nobody left watching");
    assert!(lowest > -0.5, "nobody in the water: {lowest:.2}");
}

/// The test town with street furniture by the homes' doors: a bench beside `w2`'s and
/// `e1`'s, a tub before `w1`'s, a cook stand before `w3`'s, timber on the middle raft.
fn furnished() -> TownPlan {
    use engine_npc::populace::{PieceKind, PlanPiece};
    let mut plan = plan();
    let wall = |id: &str| {
        let h = plan.houses.iter().find(|h| h.id == id).unwrap();
        DVec3::new(h.floor.x, DECK, h.floor.z + h.half.y)
    };
    let piece = |kind, at: DVec3, half: DVec2, tall: f64| PlanPiece {
        kind,
        at,
        yaw: 0.0,
        half,
        tall,
    };
    let bench = |id: &str| {
        piece(
            PieceKind::Bench,
            wall(id) + DVec3::new(1.7, 0.0, 0.24),
            DVec2::new(0.8, 0.22),
            0.45,
        )
    };
    plan.pieces = vec![
        bench("w2"),
        bench("e1"),
        piece(
            PieceKind::WashTub,
            wall("w1") + DVec3::new(-1.8, 0.0, 1.0),
            DVec2::new(0.35, 0.35),
            0.5,
        ),
        piece(
            PieceKind::CookStand,
            wall("w3") + DVec3::new(1.8, 0.0, 1.0),
            DVec2::new(0.3, 0.3),
            0.85,
        ),
        piece(
            PieceKind::TimberStack,
            DVec3::new(-9.0, DECK, 6.5),
            DVec2::new(1.5, 0.5),
            0.8,
        ),
    ];
    plan
}

/// Whether anyone of `folk` stands inside a piece's solid part (a body's middle within it).
fn inside_a_piece(app: &App, folk: &[Entity]) -> Option<(Entity, DVec3)> {
    let street = app.world.resource::<engine_npc::street::Street>();
    folk.iter().find_map(|&e| {
        let p = pos(app, e);
        street
            .pieces
            .iter()
            .any(|piece| {
                let (mid, half) = piece.solid();
                let d = p - mid;
                let x = d.dot(piece.side()).abs();
                let z = d.dot(piece.front()).abs();
                x < f64::from(half.x) - 0.05 && z < f64::from(half.z) - 0.05
            })
            .then_some((e, p))
    })
}

#[test]
fn at_supper_a_household_cooks_at_its_stand_and_nobody_walks_through_the_furniture() {
    use engine_npc::street::{Cookouts, Street};
    let (mut app, folk) = lagoon_of(furnished(), 17.35, 1.0, 8);
    {
        let mut c = app.world.resource_mut::<Cookouts>();
        c.cook_in_100 = Some(100);
        c.start_h = Some(17.4);
    }
    {
        let street = app.world.resource::<Street>();
        assert_eq!(street.pieces.len(), 5);
        let homes: Vec<_> = street
            .pieces
            .iter()
            .filter_map(|p| p.home.clone())
            .collect();
        assert_eq!(
            homes.len(),
            4,
            "bench, bench, tub, stand by doors: {homes:?}"
        );
    }
    let (mut cooking, mut through) = (false, None);
    for _ in 0..(4 * 200) {
        seconds(&mut app, 0.25);
        through = through.or(inside_a_piece(&app, &folk));
        let c = app.world.resource::<Cookouts>();
        for &e in &folk {
            let at_pot = c.of(e).is_some_and(|j| flat(pos(&app, e), j.at) < 0.3);
            let ladle = app
                .world
                .get::<engine_world::animation::AnimationParams>(e)
                .is_some_and(|a| a.get("cook") > 0.5);
            let chore = app
                .world
                .get::<ResidentState>(e)
                .is_some_and(|s| s.activity == Activity::Chore);
            cooking |= at_pot && ladle && chore;
        }
    }
    assert!(!told(&app, "cook_out").is_empty(), "out to the stand");
    assert!(cooking, "stirring the pot at the stand");
    assert_eq!(through, None, "walked through a piece");
}

#[test]
fn the_supper_cooked_out_is_eaten_out_at_a_table_before_the_door() {
    use engine_npc::street::{Cookouts, Meal};
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    // At supper (17.5 to 18.5, each keeping it up to 21 minutes early or late): all home.
    let (mut app, folk) = lagoon_of(furnished(), 17.86, 1.0, 8);
    app.world
        .resource_mut::<engine_npc::chores::Chores>()
        .in_100 = Some(0);
    {
        let mut c = app.world.resource_mut::<Cookouts>();
        c.cook_in_100 = Some(100);
        c.start_h = Some(17.87);
        c.cook_s = Some(15.0);
        c.supper_s = Some(70.0);
    }
    let mut cursor = app
        .world
        .resource::<Messages<AnimationTrigger>>()
        .get_cursor();
    let mut fired: Vec<(Entity, String)> = Vec::new();
    let (mut most_sat, mut at_table, mut tabled, mut through) = (0usize, false, false, None);
    for f in 0..(60 * 260) {
        app.update();
        fired.extend(
            cursor
                .read(app.world.resource::<Messages<AnimationTrigger>>())
                .map(|t| (t.entity, t.name.clone())),
        );
        if f % 15 != 0 {
            continue;
        }
        through = through.or(inside_a_piece(&app, &folk));
        let c = app.world.resource::<Cookouts>();
        for s in &c.suppers {
            let sat: Vec<Entity> = s
                .diners
                .iter()
                .filter(|d| d.sat.is_some() && flat(pos(&app, d.who), d.at) < 0.15)
                .map(|d| d.who)
                .collect();
            most_sat = most_sat.max(sat.len());
            if matches!(s.meal, Meal::Eating { .. }) {
                at_table |= sat.iter().all(|&e| {
                    app.world
                        .get::<AnimationParams>(e)
                        .is_some_and(|a| a.get("sit") > 0.5 && a.get("at_table") > 0.5)
                }) && sat.len() >= 2;
                // Across from each other at the table, facing it.
                for d in &s.diners {
                    let to = (s.table - d.at).with_y(0.0);
                    assert!(to.length() < 0.9 && to.normalize().dot(d.face) > 0.5);
                }
            }
        }
        let laid = app
            .world
            .query::<&Name>()
            .iter(&app.world)
            .any(|n| n.as_str() == "supper table");
        tabled |= laid && !app.world.resource::<Cookouts>().suppers.is_empty();
    }
    let count = |n: &str| fired.iter().filter(|f| f.1 == n).count();
    eprintln!(
        "sat {most_sat}; eat {}, drink {}, toast {}",
        count("eat"),
        count("drink_seated"),
        count("toast_seated")
    );
    assert!(
        !told(&app, "supper_out").is_empty(),
        "never out to the table"
    );
    assert!(most_sat >= 2, "nobody sat down to it together");
    assert!(at_table, "forearms not on the table");
    assert!(tabled, "no table laid");
    assert!(count("eat") >= 4 && count("drink_seated") >= 1);
    // The health, both at once.
    assert_eq!(count("toast_seated"), 2);
    assert!(!told(&app, "supper_done").is_empty(), "never done");
    seconds(&mut app, 1.0);
    assert!(app.world.resource::<Cookouts>().suppers.is_empty());
    assert!(
        !app.world
            .query::<&Name>()
            .iter(&app.world)
            .any(|n| n.as_str() == "supper table" || n.as_str() == "tankard"),
        "the table left out"
    );
    for &e in &folk {
        if let Some(a) = app.world.get::<AnimationParams>(e) {
            assert_eq!(a.get("at_table"), 0.0, "still at the table");
        }
    }
    assert_eq!(through, None, "walked through a piece");
}

#[test]
fn of_an_evening_folk_come_out_to_the_fire_pit_and_sit_round_it_on_the_ground() {
    use engine_npc::cold::Cold;
    use engine_npc::populace::{PieceKind, PlanPiece};
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut plan = furnished();
    let pit = DVec3::new(-30.0, DECK, 5.5);
    plan.pieces.push(PlanPiece {
        kind: PieceKind::FirePit,
        at: pit,
        yaw: 0.0,
        half: DVec2::new(0.45, 0.45),
        tall: 0.2,
    });
    // As the west raft goes out to the inn, one stays home.
    let (mut app, folk) = lagoon_of(plan, 18.4, 1.0, 0);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    app.world
        .resource_mut::<engine_npc::evening::Evenings>()
        .in_100 = Some(0);
    app.world.resource_mut::<Cold>().warm_in_100 = Some(100);
    let mut cursor = app
        .world
        .resource::<Messages<AnimationTrigger>>()
        .get_cursor();
    let (mut most, mut lit, mut through) = (0usize, false, None);
    let mut fired: Vec<String> = Vec::new();
    for f in 0..(60 * 150) {
        app.update();
        fired.extend(
            cursor
                .read(app.world.resource::<Messages<AnimationTrigger>>())
                .map(|t| t.name.clone()),
        );
        if f % 15 != 0 {
            continue;
        }
        through = through.or(inside_a_piece(&app, &folk));
        let sat = folk
            .iter()
            .filter(|&&e| {
                let down = app
                    .world
                    .get::<AnimationParams>(e)
                    .is_some_and(|a| a.get("sit_ground") > 0.5);
                let r = flat(pos(&app, e), pit);
                down && (0.7..1.5).contains(&r)
            })
            .count();
        most = most.max(sat);
        lit |= app
            .world
            .query::<&Name>()
            .iter(&app.world)
            .any(|n| n.as_str() == "pit fire");
    }
    let count = |n: &str| fired.iter().filter(|f| *f == n).count();
    eprintln!(
        "sat {most}; poke {}, hands {}",
        count("poke_fire"),
        count("warm_hands_seated")
    );
    assert!(lit, "the fire lit");
    assert!(most >= 2, "sat round it: {most}");
    assert!(count("poke_fire") + count("warm_hands_seated") >= 2);
    assert_eq!(through, None, "walked through a piece");
}

#[test]
fn of_a_fine_evening_a_household_with_a_bench_sits_out_on_it() {
    use engine_npc::evening::Evenings;
    let (mut app, folk) = lagoon_of(furnished(), 18.4, 1.0, 0);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    app.world
        .resource_mut::<engine_npc::chores::Chores>()
        .in_100 = Some(0);
    {
        let mut ev = app.world.resource_mut::<Evenings>();
        ev.in_100 = Some(100);
        ev.visits_in_100 = Some(0);
        ev.stay_in_100 = Some(100);
    }
    let day = app.world.resource::<GameClock>().day();
    let out = app
        .world
        .resource::<Evenings>()
        .out_hour("raft.w2.home", day)
        .expect("w2 sits out");
    app.insert_resource(GameClock {
        timescale: 1.0,
        ..GameClock::at(day, out - 0.01)
    });
    let (mut on_bench, mut through) = (0usize, None);
    for _ in 0..(4 * 200) {
        seconds(&mut app, 0.25);
        through = through.or(inside_a_piece(&app, &folk));
        let ev = app.world.resource::<Evenings>();
        let sat = ev
            .sitters
            .iter()
            .filter(|s| s.bench && s.sat.is_some() && flat(pos(&app, s.who), s.seat) < 0.15)
            .count();
        on_bench = on_bench.max(sat);
    }
    let homes: Vec<String> = told(&app, "sit_out")
        .iter()
        .map(|e| e.item.clone())
        .collect();
    assert!(
        homes.iter().any(|h| h == "raft.w2.home"),
        "w2 out: {homes:?}"
    );
    assert!(on_bench >= 1, "sat on the bench, on its seat");
    assert_eq!(through, None, "walked through a piece");
}

#[test]
fn of_a_fine_morning_the_old_go_out_to_a_bench_and_sit_on_it() {
    use engine_npc::daybench::Daybench;
    // The test town's old all have other work (the lamps, the puppets, crying milk): the
    // children of two houses made old for this.
    let (mut app, folk) = lagoon_of(furnished(), 9.0, 1.0, 0);
    let mut elders: Vec<(Entity, String)> = Vec::new();
    for &e in &folk {
        let mut r = app.world.get_mut::<Resident>(e).unwrap();
        if r.groups[0] == "trade.child" && elders.len() < 2 {
            r.groups[0] = "trade.elder".into();
            r.schedule = engine_npc::days::Schedule::for_trade("elder", &r.home.clone(), "");
            elders.push((e, r.id.clone()));
        }
    }
    assert_eq!(elders.len(), 2, "two made old");
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    app.world
        .resource_mut::<engine_npc::chores::Chores>()
        .in_100 = Some(0);
    app.world.resource_mut::<Daybench>().in_100 = Some(100);
    let day = app.world.resource::<GameClock>().day();
    // From just before the later of the two goes out (the other already out).
    let last = elders
        .iter()
        .map(|(_, id)| {
            app.world
                .resource::<Daybench>()
                .out_hour(id, day, 0)
                .expect("out")
        })
        .fold(0.0, f64::max);
    app.insert_resource(GameClock {
        timescale: 1.0,
        ..GameClock::at(day, last - 0.01)
    });
    let (mut on_bench, mut through) = (0usize, None);
    for _ in 0..(4 * 240) {
        seconds(&mut app, 0.25);
        through = through.or(inside_a_piece(&app, &folk));
        let d = app.world.resource::<Daybench>();
        for b in 0..2 {
            let sat = d
                .sitters
                .iter()
                .filter(|s| s.bench == b && s.sat.is_some())
                .filter(|s| flat(pos(&app, s.who), s.seat) < 0.15)
                .count();
            on_bench = on_bench.max(sat);
        }
    }
    assert_eq!(told(&app, "bench_out").len(), 2, "both went out");
    assert_eq!(on_bench, 2, "sat together on one bench, each on its seat");
    assert_eq!(through, None, "walked through a piece");
}

/// The furnished town with a brazier in the market, on a day of hard frost.
fn frosty(hour: f64, strollers: u32) -> (App, Vec<Entity>) {
    use engine_npc::populace::{PieceKind, PlanPiece};
    let mut plan = furnished();
    plan.pieces.push(PlanPiece {
        kind: PieceKind::Brazier,
        at: DVec3::new(9.0, DECK, 3.5),
        yaw: 0.0,
        half: DVec2::new(0.3, 0.3),
        tall: 0.9,
    });
    let (mut app, folk) = lagoon_of(plan, hour, 1.0, strollers);
    app.insert_resource(engine_world::WeatherState {
        temperature_c: -3.0,
        ..Default::default()
    });
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    (app, folk)
}

#[test]
fn on_a_frosty_day_the_brazier_is_lit_folk_shiver_and_stop_at_it() {
    use engine_npc::cold::Cold;
    // Back to work after dinner: past the brazier by the way to the warehouse.
    let (mut app, folk) = frosty(12.9, 6);
    app.world.resource_mut::<Cold>().warm_in_100 = Some(100);
    let (mut round, mut shivering, mut through) = (0usize, 0usize, None);
    let mut strollers_warming = 0usize;
    for _ in 0..(4 * 150) {
        seconds(&mut app, 0.25);
        through = through.or(inside_a_piece(&app, &folk));
        let c = app.world.resource::<Cold>();
        let at_fire = c
            .warmers
            .iter()
            .filter(|w| w.there.is_some() && flat(pos(&app, w.who), w.at) < 0.15)
            .count();
        round = round.max(at_fire);
        let hunched = folk
            .iter()
            .filter(|&&e| {
                app.world
                    .get::<engine_world::animation::AnimationParams>(e)
                    .and_then(|a| a.values.get("chill").copied())
                    .is_some_and(|v| v > 0.5)
            })
            .count();
        shivering = shivering.max(hunched);
        let warming = app
            .world
            .query::<(
                &engine_npc::crowd::CrowdAgent,
                &engine_world::animation::AnimationParams,
            )>()
            .iter(&app.world)
            .filter(|(_, a)| a.values.get("warm_hands").copied() == Some(1.0))
            .count();
        strollers_warming = strollers_warming.max(warming);
    }
    assert!(
        strollers_warming >= 1,
        "the market's strollers stopped at the brazier too"
    );
    assert_eq!(app.world.resource::<Cold>().lit.len(), 1, "the brazier lit");
    assert!(
        round >= 1,
        "one stopped at the brazier, in its place: {round}"
    );
    assert!(shivering >= 1, "those out in the frost hunched against it");
    assert_eq!(through, None, "walked through a piece");
}

#[test]
fn on_a_frosty_evening_nobody_sits_out() {
    use engine_npc::evening::Evenings;
    let (mut app, _) = frosty(18.4, 0);
    {
        let mut ev = app.world.resource_mut::<Evenings>();
        ev.in_100 = Some(100);
        ev.stay_in_100 = Some(100);
    }
    let day = app.world.resource::<GameClock>().day();
    let out = app
        .world
        .resource::<Evenings>()
        .out_hour("raft.w2.home", day)
        .expect("w2 would sit out");
    app.insert_resource(GameClock {
        timescale: 1.0,
        ..GameClock::at(day, out - 0.01)
    });
    for _ in 0..(4 * 120) {
        seconds(&mut app, 0.25);
    }
    assert!(told(&app, "sit_out").is_empty(), "nobody out in the frost");
    assert!(app.world.resource::<Evenings>().sitters.is_empty());
}

#[test]
fn after_a_snowfall_the_households_sweep_their_fronts_and_the_ways_are_trodden() {
    use engine_npc::snow::{Snow, snow_at};
    use engine_world::SurfaceLayers;
    // A still, frosty morning after a night's snow, 12 cm on the decks.
    let (mut app, folk) = frosty(9.2, 4);
    let mut layers = SurfaceLayers::default();
    for c in layers.grid.data.iter_mut() {
        c.snow_m = 0.12;
    }
    app.insert_resource(layers);
    app.world
        .resource_mut::<engine_npc::chores::Chores>()
        .in_100 = Some(0);
    let mut sweeping = 0usize;
    let mut through = None;
    for _ in 0..(4 * 240) {
        seconds(&mut app, 0.25);
        through = through.or(inside_a_piece(&app, &folk));
        let s = app.world.resource::<Snow>();
        sweeping = sweeping.max(
            s.clearing
                .iter()
                .filter(|c| {
                    c.since.is_some()
                        && app
                            .world
                            .get::<engine_world::animation::AnimationParams>(c.who)
                            .is_some_and(|a| a.get("sweep") == 1.0 && a.get("broom") == 1.0)
                })
                .count(),
        );
    }
    let cleared = told(&app, "snow_cleared");
    assert!(sweeping >= 1, "out with the broom");
    assert!(!cleared.is_empty(), "a front cleared");
    // Its way out: swept down to the boards.
    let layers = app.world.resource::<SurfaceLayers>();
    let yards = &app.world.resource::<engine_npc::chores::Chores>().yards;
    let home = &cleared[0].place;
    let y = yards.get(home).copied().flatten().expect("its yard");
    let swept = (0..4)
        .filter(|k| snow_at(layers, y.door + y.out * (0.2 + *k as f64 * 0.8)) < 0.02)
        .count();
    assert!(swept >= 3, "the way out swept: {swept}");
    // Where people walked, the snow is packed down.
    let trodden = layers
        .grid
        .data
        .iter()
        .filter(|c| c.snow_m < 0.1 && c.snow_m > 0.0)
        .count();
    assert!(trodden >= 20, "trodden ways: {trodden}");
    assert_eq!(through, None, "walked through a piece");
}

#[test]
fn on_the_day_of_rest_the_bell_rings_the_town_into_its_pews_and_out_to_talk_after() {
    use engine_npc::days::Activity;
    use engine_npc::service::{Service, Step};
    // The store a church; the day of rest, before nine.
    let mut p = plan();
    let store = p.houses.iter_mut().find(|h| h.id == "store").unwrap();
    store.id = "church".into();
    store.use_ = Use::Temple;
    let (mut app, folk) = lagoon_of(p, 8.6, 30.0, 0);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    let rest = engine_npc::trades::REST_DAY as u64;
    app.insert_resource(GameClock {
        timescale: 30.0,
        ..GameClock::at(rest + 7, 8.6)
    });
    let (mut sat, mut knelt, mut preaching, mut talking) = (0usize, 0usize, false, 0usize);
    let mut through = None;
    let (mut knots, mut outside) = (0usize, 0usize);
    for _ in 0..(4 * 320) {
        seconds(&mut app, 0.25);
        through = through.or(inside_a_piece(&app, &folk));
        let s = app.world.resource::<Service>();
        let Some(r) = s.runs.first() else { continue };
        let param = |e: Entity, p: &str| {
            app.world
                .get::<engine_world::animation::AnimationParams>(e)
                .is_some_and(|a| a.get(p) == 1.0)
        };
        let in_it = |e: Entity| {
            app.world
                .get::<ResidentState>(e)
                .is_some_and(|st| st.activity == Activity::Service)
        };
        let seated: Vec<Entity> = r.seated.iter().map(|x| x.0).collect();
        if r.step == Step::Sermon {
            sat = sat.max(
                seated
                    .iter()
                    .filter(|&&e| in_it(e) && param(e, "sit"))
                    .count(),
            );
            preaching |= r.priest.is_some_and(|p| {
                app.world
                    .get::<engine_world::animation::AnimationParams>(p)
                    .is_some_and(|a| a.get("talk_gesture") > 0.5)
            });
        }
        if r.step == Step::Prayer {
            knelt = knelt.max(
                seated
                    .iter()
                    .filter(|&&e| in_it(e) && param(e, "pray"))
                    .count(),
            );
        }
        if r.step == Step::Out {
            knots = knots.max(r.knots.len());
            // Out of the door to their knot, not stood about in the pews.
            outside = outside.max(
                r.knots
                    .iter()
                    .flat_map(|k| k.members.iter().map(move |&e| (e, k.centre)))
                    .filter(|&(e, c)| {
                        app.world.get::<Transform>(e).is_some_and(|t| {
                            let d = t.translation - c;
                            d.x.hypot(d.z) < 2.5
                        })
                    })
                    .count(),
            );
            talking = talking.max(
                r.knots
                    .iter()
                    .flat_map(|k| k.members.iter())
                    .filter(|&&e| {
                        app.world
                            .get::<engine_world::animation::AnimationParams>(e)
                            .is_some_and(|a| a.get("talk_gesture") > 0.5)
                    })
                    .count(),
            );
        }
    }
    let bells = told(&app, "church_bell").len();
    eprintln!(
        "bells {bells}, sat {sat}, knelt {knelt}, preaching {preaching}, knots {knots}, talking {talking}, outside {outside}"
    );
    assert!(bells >= 5, "the bell rang");
    assert!(sat >= 6, "the pews full for the sermon: {sat}");
    assert!(knelt >= 6, "on their knees to pray: {knelt}");
    assert!(preaching, "the priest preached with his hands");
    assert!(!told(&app, "sermon").is_empty());
    assert!(knots >= 1 && talking >= 1, "talking outside after");
    assert!(outside >= 3, "out of the door to talk: {outside}");
    assert_eq!(through, None, "walked through a piece");
}

#[test]
fn on_a_fair_working_morning_the_neighbours_raise_a_house_frame_on_the_plot() {
    use engine_npc::raising::{CarryStep, Raising};
    // A building plot on the east raft, the frame along the raft.
    let mut p = plan();
    p.plots.push(engine_npc::populace::PlanPlot {
        at: DVec3::new(28.0, DECK, 4.3),
        facing: Vec3::X,
        owner: String::new(),
    });
    let (mut app, folk) = lagoon_of(p, 7.9, 30.0, 0);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    let rest = engine_npc::trades::REST_DAY as u64;
    app.insert_resource(GameClock {
        timescale: 30.0,
        ..GameClock::at(rest + 8, 7.9)
    });
    let (mut shouldered, mut under, mut heaving, mut hewing) = (0usize, 0usize, 0usize, 0usize);
    let mut through = None;
    let (mut piking, mut slopes) = (0usize, Vec::<f32>::new());
    for _ in 0..(4 * 600) {
        seconds(&mut app, 0.25);
        through = through.or(inside_a_piece(&app, &folk));
        let r = app.world.resource::<Raising>();
        let Some(run) = r.runs.first() else {
            if r.frames.first().is_some_and(|f| f.finished.is_some()) {
                break;
            }
            continue;
        };
        let param = |e: Entity, p: &str| {
            app.world
                .get::<engine_world::animation::AnimationParams>(e)
                .is_some_and(|a| a.get(p) == 1.0)
        };
        for c in run.carries.iter().filter(|c| c.step == CarryStep::Walk) {
            let (mid, _) = c.pose(r_now(&app), DECK);
            let on = c.team.iter().filter(|&&e| param(e, "carry_coffin")).count();
            shouldered = shouldered.max(on);
            under = under.max(
                c.team
                    .iter()
                    .filter(|&&e| {
                        app.world
                            .get::<Transform>(e)
                            .is_some_and(|t| flat(t.translation, mid) < 1.6)
                    })
                    .count(),
            );
        }
        heaving = heaving.max(run.ropes.iter().filter(|&&e| param(e, "haul")).count());
        hewing = hewing.max(run.crew.iter().filter(|&&e| param(e, "axe")).count());
        // Under a rising bent with a pike pole, sloped up to meet it.
        for &e in &run.pushers {
            if let Some(a) = app.world.get::<engine_world::animation::AnimationParams>(e)
                && a.get("pike_push") == 1.0
            {
                piking = piking.max(run.pushers.len());
                slopes.push(a.get("pike_angle"));
            }
        }
    }
    let r = app.world.resource::<Raising>();
    let f = &r.frames[0];
    let heaves = told(&app, "heave").len();
    eprintln!(
        "next {:?}, lean {:?}, shouldered {shouldered}, under {under}, heaving {heaving}, hewing {hewing}, heaves {heaves}",
        f.next(),
        f.lean
    );
    assert!(
        f.finished.is_some(),
        "the frame raised: stopped at {:?}",
        f.next()
    );
    assert!(f.lean.iter().all(|l| *l == 0.0));
    assert!(
        shouldered >= 4 && under >= 4,
        "four under a timber: {shouldered} {under}"
    );
    assert!(heaving >= 1, "on the ropes");
    assert!(hewing >= 1, "hewing the log");
    assert!(piking >= 2, "pike poles under the bent");
    let (lo, hi) = slopes
        .iter()
        .fold((f32::MAX, 0.0f32), |(l, h), &a| (l.min(a), h.max(a)));
    assert!(
        lo < 25.0 && hi > 40.0,
        "the poles steepen as it rises: {lo}..{hi}"
    );
    assert!(heaves >= 27);
    assert_eq!(told(&app, "topping_out").len(), 1);
    assert!(r.runs.is_empty());
    assert_eq!(through, None, "walked through a piece");
}

#[test]
fn as_a_storm_brews_the_town_sheets_its_woodpiles_and_stalls_and_calls_the_children_in() {
    use engine_npc::storm::{Job, Storm};
    // Market morning, a few strolling the yard.
    let (mut app, folk) = lagoon_with(9.9, 1.0, 4);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    app.world
        .resource_mut::<engine_npc::chores::Chores>()
        .in_100 = Some(0);
    seconds(&mut app, 30.0);
    // A child of the west raft out at the far end of the town.
    let kid = folk.iter().copied().find(|&e| {
        let r = app.world.get::<Resident>(e).unwrap();
        engine_npc::play::child(r) && r.home.contains("w1")
    });
    if let Some(k) = kid {
        town::put(&mut app, k, DVec3::new(20.0, 0.6, 2.5));
    }
    let blow = |app: &mut App, storm: f32, wind: f32| {
        let mut w = app.world.resource_mut::<engine_world::WeatherState>();
        w.storm = storm;
        w.wind = Vec3::new(wind, 0.0, 0.0);
    };
    blow(&mut app, 0.7, 14.0);
    let (mut covers, mut tarps, mut lookouts, mut lowest) = (0usize, 0usize, 0usize, f64::MAX);
    let mut through = None;
    let mut kid_called = false;
    for _ in 0..(4 * 70) {
        seconds(&mut app, 0.25);
        through = through.or(inside_a_piece(&app, &folk));
        for &e in &folk {
            lowest = lowest.min(pos(&app, e).y);
        }
        let st = app.world.resource::<Storm>();
        covers = covers.max(
            st.tasks
                .iter()
                .filter(|t| matches!(t.job, Job::Cover { .. }))
                .count(),
        );
        tarps = tarps.max(
            st.tasks
                .iter()
                .filter(|t| matches!(t.job, Job::Tarp { .. }))
                .count(),
        );
        kid_called |= kid.is_some_and(|k| {
            st.tasks
                .iter()
                .any(|t| t.who == k && matches!(t.job, Job::Home { .. }))
        });
        lookouts = lookouts.max(
            folk.iter()
                .filter(|&&e| {
                    app.world
                        .get::<engine_world::animation::AnimationParams>(e)
                        .is_some_and(|a| a.get("lookout") == 1.0)
                })
                .count(),
        );
    }
    let st = app.world.resource::<Storm>();
    let (piles, stalls) = (st.piles.len(), st.stalls.len());
    eprintln!(
        "covers {covers}, tarps {tarps}, piles {piles}, stalls {stalls}, lookouts {lookouts}, kid {kid:?} called {kid_called}, left {:?}",
        st.tasks
    );
    assert_eq!(told(&app, "storm_coming").len(), 1);
    assert!(piles >= 2, "woodpiles sheeted: {piles} of {covers}");
    assert!(stalls >= 1, "stalls' goods sheeted: {stalls} of {tarps}");
    assert!(lookouts >= 1, "someone at a door looking at the sky");
    assert!(kid.is_none() || kid_called, "the child sent home");
    // It blows over: the sheets come off once it has cleared.
    blow(&mut app, 0.0, 2.0);
    for _ in 0..(4 * 150) {
        seconds(&mut app, 0.25);
        through = through.or(inside_a_piece(&app, &folk));
        for &e in &folk {
            lowest = lowest.min(pos(&app, e).y);
        }
    }
    let st = app.world.resource::<Storm>();
    eprintln!(
        "after: piles {}, stalls {}",
        st.piles.len(),
        st.stalls.len()
    );
    assert_eq!(told(&app, "storm_over").len(), 1);
    assert!(st.piles.len() < piles, "sheets off the woodpiles");
    assert_eq!(through, None, "walked through a piece");
    assert!(lowest > DECK - 0.3, "in the water: {lowest}");
}

#[test]
fn in_the_rain_the_market_crowd_makes_for_the_doorways_and_comes_out_again_after() {
    use engine_npc::crowd::{CrowdAgent, Errand};
    let (mut app, folk) = lagoon_with(9.9, 1.0, 12);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    app.world
        .resource_mut::<engine_npc::chores::Chores>()
        .in_100 = Some(0);
    seconds(&mut app, 20.0);
    let crowd = |app: &mut App| {
        app.world
            .query::<&CrowdAgent>()
            .iter(&app.world)
            .map(|a| matches!(a.errand, Errand::Shelter { .. }))
            .collect::<Vec<_>>()
    };
    let before = crowd(&mut app).len();
    assert!(before >= 10, "a crowd: {before}");
    let rain = |app: &mut App, mm: f32| {
        let mut w = app.world.resource_mut::<engine_world::WeatherState>();
        w.precipitation_mm_h = mm;
        w.precipitation_kind = engine_world::PrecipitationKind::Rain;
    };
    rain(&mut app, 7.0);
    let (mut making, mut fewest, mut lowest) = (0usize, before, f64::MAX);
    for _ in 0..(4 * 60) {
        seconds(&mut app, 0.25);
        let c = crowd(&mut app);
        making = making.max(c.iter().filter(|s| **s).count());
        fewest = fewest.min(c.len());
        for &e in &folk {
            lowest = lowest.min(pos(&app, e).y);
        }
    }
    eprintln!("crowd {before}, making for shelter {making}, fewest {fewest}");
    assert!(
        making >= before / 2,
        "off out of the rain: {making} of {before}"
    );
    assert!(fewest <= before / 3, "gone in: {fewest} of {before} left");
    // It clears: out they come again.
    rain(&mut app, 0.0);
    seconds(&mut app, 60.0);
    let after = crowd(&mut app);
    eprintln!("after: {}", after.len());
    assert!(
        after.len() >= before * 2 / 3,
        "out again: {} of {before}",
        after.len()
    );
    assert!(after.iter().all(|s| !*s), "nobody still sheltering");
    assert!(lowest > DECK - 0.3, "in the water: {lowest}");
}

#[test]
fn a_resident_put_to_sleep_lies_where_it_stands_and_goes_on_its_way_after() {
    // The dockers on their way to work; one breathes in sleeping smoke.
    let (mut app, folk) = lagoon(5.1, 20.0);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    seconds(&mut app, 20.0);
    let moving = folk
        .iter()
        .copied()
        .find(|&e| {
            app.world
                .get::<engine_world::MoveIntent>(e)
                .is_some_and(|m| m.direction.length() > 0.3)
        })
        .expect("someone walking");
    app.world
        .resource_mut::<Messages<engine_world::MindEffect>>()
        .write(engine_world::MindEffect {
            target: moving,
            kind: engine_world::MindKind::Sleep,
            secs: 15.0,
            source: None,
        });
    seconds(&mut app, 1.0);
    let lay = pos(&app, moving);
    let downed = |app: &App| {
        app.world
            .get::<engine_world::animation::AnimationParams>(moving)
            .map_or(0.0, |a| a.get("downed"))
    };
    assert_eq!(downed(&app), 1.0, "lies down");
    seconds(&mut app, 12.0);
    assert!(flat(pos(&app, moving), lay) < 0.15, "walked in its sleep");
    seconds(&mut app, 3.0 + engine_npc::minds::WAKE_S + 0.5);
    assert_eq!(downed(&app), 0.0, "up again");
    assert_eq!(told(&app, "woke").len(), 1);
    seconds(&mut app, 15.0);
    assert!(flat(pos(&app, moving), lay) > 2.0, "on its way again");
}

#[test]
fn smoke_in_the_market_puts_strollers_down_where_they_walk_and_they_stroll_on_after() {
    use engine_npc::crowd::CrowdAgent;
    let (mut app, _folk) = lagoon_with(9.9, 1.0, 12);
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    seconds(&mut app, 20.0);
    // Those walking somewhere a way off (not a step from a stall they were making for, where
    // they would rightly browse on waking).
    let walking = |app: &mut App| -> Vec<Entity> {
        app.world
            .query::<(Entity, &Transform, &engine_world::MoveIntent, &CrowdAgent)>()
            .iter(&app.world)
            .filter(|(_, t, m, a)| {
                use engine_npc::crowd::Errand;
                let goal = match a.errand {
                    Errand::Stroll { to } => Some(to),
                    Errand::Browse { at, .. } => Some(at),
                    _ => None,
                };
                m.direction.length() > 0.1 && goal.is_some_and(|g| flat(g, t.translation) > 6.0)
            })
            .map(|(e, ..)| e)
            .take(4)
            .collect()
    };
    // (Waiting, if need be, for a time when some are on their way: at a given moment most
    // may be at the stalls or talking.)
    let mut strollers = walking(&mut app);
    for _ in 0..40 {
        if strollers.len() >= 2 {
            break;
        }
        seconds(&mut app, 1.0);
        strollers = walking(&mut app);
    }
    assert!(strollers.len() >= 2, "a crowd walking: {}", strollers.len());
    for &e in &strollers {
        app.world
            .resource_mut::<Messages<engine_world::MindEffect>>()
            .write(engine_world::MindEffect {
                target: e,
                kind: engine_world::MindKind::Sleep,
                secs: 10.0,
                source: None,
            });
    }
    seconds(&mut app, 1.0);
    let lay: Vec<_> = strollers.iter().map(|&e| pos(&app, e)).collect();
    let downed = |app: &App, e: Entity| {
        app.world
            .get::<engine_world::animation::AnimationParams>(e)
            .map_or(0.0, |a| a.get("downed"))
    };
    for &e in &strollers {
        assert_eq!(downed(&app, e), 1.0, "lies down");
    }
    seconds(&mut app, 8.0);
    for (i, &e) in strollers.iter().enumerate() {
        assert!(flat(pos(&app, e), lay[i]) < 0.15, "strolled in its sleep");
    }
    seconds(&mut app, 2.0 + engine_npc::minds::WAKE_S + 0.5);
    let up = strollers
        .iter()
        .filter(|&&e| app.world.get_entity(e).is_ok())
        .count();
    for &e in strollers
        .iter()
        .filter(|&&e| app.world.get_entity(e).is_ok())
    {
        assert_eq!(downed(&app, e), 0.0, "up again");
    }
    seconds(&mut app, 15.0);
    let moved = strollers
        .iter()
        .enumerate()
        .filter(|&(i, &e)| app.world.get_entity(e).is_ok() && flat(pos(&app, e), lay[i]) > 2.0)
        .count();
    eprintln!("up {up}, moved on {moved}");
    assert!(moved * 2 >= up && up >= 2, "strolling on: {moved} of {up}");
}

fn r_now(app: &App) -> f64 {
    app.world.resource::<Time>().elapsed_secs_f64()
}

#[test]
fn by_day_the_beggar_sits_by_the_church_door_and_folk_going_by_drop_coins_in_its_bowl() {
    use engine_npc::alms::Alms;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    // The store a church; the day of rest, as the town walks to church past the beggar sat
    // by its door.
    let mut p = plan();
    let store = p.houses.iter_mut().find(|h| h.id == "store").unwrap();
    store.id = "church".into();
    store.use_ = Use::Temple;
    let rest = engine_npc::trades::REST_DAY as u64;
    let (from, _) = Alms::hours("npc.raft.church.beggar", rest + 7);
    let start = from.max(8.8);
    let (mut app, folk) = lagoon_of(p, start, 1.0, 0);
    app.insert_resource(GameClock {
        timescale: 1.0,
        ..GameClock::at(rest + 7, start)
    });
    app.world.resource_mut::<engine_npc::haul::Haul>().quiet = true;
    app.world.resource_mut::<Alms>().give_in_100 = Some(100);
    let beggar = *folk
        .iter()
        .find(|&&e| {
            app.world
                .get::<Resident>(e)
                .is_some_and(|r| r.groups.iter().any(|g| g == "trade.beggar"))
        })
        .expect("a beggar where there is a church");
    let mut cursor = app
        .world
        .resource::<Messages<AnimationTrigger>>()
        .get_cursor();
    let mut fired: Vec<(Entity, String)> = Vec::new();
    let (mut sat_down, mut bowl) = (false, false);
    let mut through = None;
    for f in 0..(60 * 300) {
        app.update();
        fired.extend(
            cursor
                .read(app.world.resource::<Messages<AnimationTrigger>>())
                .map(|t| (t.entity, t.name.clone())),
        );
        if f % 30 != 0 {
            continue;
        }
        through = through.or(inside_a_piece(&app, &folk));
        let a = app.world.resource::<Alms>();
        if let Some(b) = a.beggar(beggar)
            && b.sat.is_some()
        {
            sat_down |= flat(pos(&app, beggar), b.pitch.at) < 0.3
                && app
                    .world
                    .get::<AnimationParams>(beggar)
                    .is_some_and(|p| p.get("sit_ground") > 0.5);
        }
        bowl |= app
            .world
            .query::<&Name>()
            .iter(&app.world)
            .any(|n| n.as_str() == "beggar's bowl");
    }
    let count = |n: &str| fired.iter().filter(|f| f.1 == n).count();
    let asked = told(&app, "alms_asked").len();
    let given = told(&app, "alms_given").len();
    eprintln!(
        "asked {asked}, given {given}; begged {}, tossed {}, blessed {}",
        count("beg_seated"),
        count("toss_coin"),
        count("bless_seated")
    );
    assert!(sat_down, "never sat down at its pitch");
    assert!(bowl, "no bowl before it");
    assert!(asked >= 1, "asked nobody");
    assert!(given >= 1 && count("toss_coin") >= 1, "nobody gave");
    assert!(count("beg_seated") >= 1, "never held out its hands");
    assert!(count("bless_seated") >= 1, "blessed nobody who gave");
    let coins = app
        .world
        .query::<&Name>()
        .iter(&app.world)
        .filter(|n| n.as_str() == "coin")
        .count();
    assert!(coins >= 1, "no coin in the bowl");
    assert_eq!(through, None, "walked through a piece");
}
