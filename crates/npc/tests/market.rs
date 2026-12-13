//! Market day: stallholders cry their wares, shoppers go round the stalls, haggle at the
//! counters one at a time and carry their buys in a basket (`engine_npc::market`).

mod town;

use std::collections::{HashMap, HashSet};

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::days::{Activity, Block, Resident, ResidentState, Schedule};
use engine_npc::market::{FRONT_M, Markets};
use engine_world::animation::AnimationParams;
use engine_world::{GameClock, SimulationFocus, SpotKind, WeatherState};
use town::{app, flat, pos, seconds, spot, told, yard};

/// A market yard with three stalls along its north side (the baker's, the farmer's and the
/// smith's wife's eggs), their counters facing south, and seven shoppers come for the morning.
fn market() -> (App, Vec<Entity>, Vec<(Entity, DVec3)>) {
    let mut app = app();
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(3, 8.5)
    });
    app.world.resource_mut::<engine_npc::chat::Chats>().quiet = true;
    app.world.spawn((
        Transform::from_translation(DVec3::new(0.0, 0.0, 90.0)),
        SimulationFocus::default(),
    ));
    yard(
        &mut app,
        "market",
        DVec3::new(0.0, 1.5, 0.0),
        Vec3::new(10.0, 1.5, 6.0),
    );
    let mut sellers = Vec::new();
    for (k, (id, trade)) in [
        ("npc.baker", "baker"),
        ("npc.farmer", "farmer"),
        ("npc.wife", "homemaker"),
    ]
    .into_iter()
    .enumerate()
    {
        let at = DVec3::new(-6.0 + k as f64 * 6.0, 0.0, -4.0);
        // Facing south (+Z), toward the customers.
        let s = spot(&mut app, at, SpotKind::Stall, id, "market");
        app.world.get_mut::<Transform>(s).unwrap().rotation =
            Quat::from_rotation_y(std::f32::consts::PI);
        let mut r = Resident::new(
            id,
            Schedule {
                blocks: vec![Block::new(6.0, 14.0, Activity::Work).in_room("market")],
                week: 7,
            },
        );
        r.groups.push(format!("trade.{trade}"));
        let e = app
            .world
            .spawn((
                Transform::from_translation(at),
                r,
                AnimationParams::default(),
            ))
            .id();
        sellers.push((e, at));
    }
    for k in 0..8 {
        spot(
            &mut app,
            DVec3::new(-7.0 + k as f64 * 2.0, 0.0, 4.5),
            SpotKind::Lean,
            "",
            "market",
        );
    }
    let shoppers = (0..7)
        .map(|k| {
            let r = Resident::new(
                format!("npc.shopper{k}"),
                Schedule {
                    blocks: vec![
                        Block::new(8.0, 12.0, Activity::Wander)
                            .in_room("market")
                            .at([SpotKind::Lean]),
                    ],
                    week: 7,
                },
            );
            app.world
                .spawn((
                    Transform::from_translation(DVec3::new(-9.0 + k as f64 * 3.0, 0.0, 9.0)),
                    r,
                    AnimationParams::default(),
                ))
                .id()
        })
        .collect();
    (app, shoppers, sellers)
}

#[test]
fn shoppers_go_round_the_stalls_haggle_one_at_a_time_and_carry_their_buys() {
    let (mut app, shoppers, sellers) = market();
    let mut most_at_a_counter = 0;
    let mut haggled_facing = 0;
    for _ in 0..150 {
        seconds(&mut app, 1.0);
        let m = app.world.resource::<Markets>();
        for &(_, at) in &sellers {
            let front = at + DVec3::Z * FRONT_M;
            let at_counter: Vec<Entity> = shoppers
                .iter()
                .copied()
                .filter(|&s| m.haggling(s) && flat(pos(&app, s), front) < 0.8)
                .collect();
            most_at_a_counter = most_at_a_counter.max(at_counter.len());
            for s in at_counter {
                let face = app.world.get::<Transform>(s).unwrap().rotation * Vec3::NEG_Z;
                assert_eq!(
                    app.world.get::<ResidentState>(s).unwrap().activity,
                    Activity::Shop
                );
                if face.z < -0.7 {
                    haggled_facing += 1;
                }
            }
        }
    }
    assert_eq!(most_at_a_counter, 1, "one at a counter at a time");
    assert!(
        haggled_facing >= 10,
        "facing the stallholder: {haggled_facing}"
    );
    let bought = told(&app, "bought");
    let buyers: HashSet<Entity> = bought.iter().filter_map(|e| e.actor).collect();
    let sold_by: HashMap<Entity, usize> = bought.iter().fold(HashMap::new(), |mut m, e| {
        *m.entry(e.target.unwrap()).or_default() += 1;
        m
    });
    eprintln!(
        "{} sales to {} buyers from {} stalls",
        bought.len(),
        buyers.len(),
        sold_by.len()
    );
    assert!(bought.len() >= 6, "sales: {}", bought.len());
    assert!(buyers.len() >= 4, "buyers: {}", buyers.len());
    assert!(sold_by.len() >= 2, "stalls sold from: {}", sold_by.len());
    assert!(bought.iter().all(|e| (1.0..=6.0).contains(&e.amount)));
    let wares: HashSet<String> = bought.iter().map(|e| e.item.clone()).collect();
    assert!(
        wares
            .iter()
            .all(|w| ["bread", "greens", "eggs"].contains(&w.as_str())),
        "{wares:?}"
    );
    for b in &buyers {
        assert_eq!(
            app.world.get::<AnimationParams>(*b).unwrap().get("basket"),
            1.0,
            "a buyer carries a basket"
        );
    }
    // Stalls cried their wares.
    let cries = told(&app, "cry");
    assert!(!cries.is_empty(), "no stall cried its wares");
    assert!(cries.iter().any(|c| c.item == "bread"));
    // A round over, they stand about a while and go round again: the market stays busy.
    let early = bought.len();
    let mut rested = false;
    for _ in 0..200 {
        seconds(&mut app, 1.0);
        let m = app.world.resource::<Markets>();
        rested |= shoppers
            .iter()
            .any(|&s| !m.shopping(s) && m.round_of(s).is_some_and(|r| r.0 >= r.1 && r.1 > 0));
    }
    assert!(rested, "nobody stood about between rounds");
    let later = told(&app, "bought").len() - early;
    assert!(later >= 4, "sales in the next 200 s: {later}");
    let m = app.world.resource::<Markets>();
    let again = shoppers.iter().filter(|&&s| m.rounds(s) >= 2).count();
    assert!(again >= 3, "went round again: {again}");
}

#[test]
fn the_haggling_is_heard() {
    let (mut app, shoppers, sellers) = market();
    let mut heard: Vec<BarkLine> = Vec::new();
    for _ in 0..90 {
        seconds(&mut app, 1.0);
        for b in &app.world.resource::<Barks>().said {
            if (shoppers.contains(&b.speaker) || sellers.iter().any(|s| s.0 == b.speaker))
                && !heard.contains(&b.line)
            {
                heard.push(b.line);
            }
        }
    }
    for line in [
        BarkLine::HowMuch,
        BarkLine::Price,
        BarkLine::Done,
        BarkLine::Wares,
    ] {
        assert!(heard.contains(&line), "never heard {}", line.name());
    }
    assert!(
        heard.contains(&BarkLine::TooDear) || heard.contains(&BarkLine::NoThanks),
        "nobody haggled"
    );
}

#[test]
fn nobody_shops_or_cries_in_the_rain() {
    let (mut app, shoppers, _) = market();
    app.world.resource_mut::<WeatherState>().precipitation_mm_h = 5.0;
    seconds(&mut app, 60.0);
    assert!(told(&app, "bought").is_empty());
    assert!(told(&app, "cry").is_empty());
    let m = app.world.resource::<Markets>();
    assert!(shoppers.iter().all(|&s| !m.shopping(s)));
}
