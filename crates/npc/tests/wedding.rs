//! Weddings: on the rest day's afternoon two of the town are wed at the church door before
//! their kin and neighbours, walk out under the guests' grain, lead the party through the
//! streets while the street waves, and are toasted on the green (`engine_npc::wedding`).

mod town;

use std::collections::HashSet;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::days::{Activity, Block, Resident, ResidentState, Schedule};
use engine_npc::wedding::{Role, Weddings};
use engine_world::animation::AnimationParams;
use engine_world::{GameClock, SimulationFocus, SpotKind, StoryEvent, WeatherState};
use town::{app, building, flat, pos, seconds, spot, told, yard};

/// The game's sixth day is the rest day (`trades::REST_DAY`).
const REST_DAY: u64 = 6;
/// Before the chapel's door (its door in the front wall at z 4, the couple 4 m out).
const DOOR: DVec3 = DVec3::new(16.0, 0.0, 8.0);
/// The middle of the green.
const GREEN: DVec3 = DVec3::new(0.0, 0.0, 44.0);

struct Town {
    app: App,
    priest: Entity,
    /// The miller's daughter and her mother; the smith's son and his brother.
    miller: [Entity; 2],
    smith: [Entity; 2],
    /// Neighbours by the chapel (the guests) and along the lane (the street).
    near: Vec<Entity>,
    lane: Vec<Entity>,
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

/// The chapel (east), the mill and the smithy (west) along a lane, a square before the chapel
/// with sixteen neighbours about it, the lane north to the green with six more leaning by it.
fn town(day: u64, hour: f64) -> Town {
    let mut app = app();
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(day, hour)
    });
    app.world.resource_mut::<engine_npc::chat::Chats>().quiet = true;
    app.world
        .resource_mut::<engine_npc::market::Markets>()
        .quiet = true;
    app.world.resource_mut::<engine_npc::merry::Dances>().quiet = true;
    app.world.spawn((
        Transform::from_translation(DVec3::new(0.0, 0.0, 160.0)),
        SimulationFocus::default(),
    ));
    building(&mut app, "mill", -28.0, -20.0);
    building(&mut app, "smithy", -14.0, -6.0);
    building(&mut app, "town.chapel", 12.0, 20.0);
    spot(
        &mut app,
        DVec3::new(16.0, 0.0, -2.0),
        SpotKind::Altar,
        "",
        "town.chapel",
    );
    yard(
        &mut app,
        "square",
        DVec3::new(10.0, 1.5, 16.0),
        Vec3::new(16.0, 1.5, 6.0),
    );
    yard(
        &mut app,
        "lane",
        DVec3::new(6.0, 1.5, 31.0),
        Vec3::new(14.0, 1.5, 4.0),
    );
    yard(
        &mut app,
        "green",
        DVec3::new(0.0, 1.5, 44.0),
        Vec3::new(10.0, 1.5, 6.0),
    );
    for k in 0..16 {
        spot(
            &mut app,
            DVec3::new(-5.0 + k as f64 * 2.0, 0.0, 19.0),
            SpotKind::Lean,
            "",
            "square",
        );
    }
    for k in 0..6 {
        spot(
            &mut app,
            DVec3::new(-4.0 + k as f64 * 3.0, 0.0, 33.0),
            SpotKind::Lean,
            "",
            "lane",
        );
    }
    let about = |room: &str| {
        Block::new(0.0, 24.0, Activity::Wander)
            .in_room(room)
            .at([SpotKind::Lean])
    };
    let home = |room: &str| Block::new(0.0, 24.0, Activity::Wander).in_room(room);
    let miller = [
        person(
            &mut app,
            "npc.ada",
            &["household.miller", "trade.homemaker"],
            "mill",
            home("mill"),
            DVec3::new(-24.0, 0.0, 0.0),
        ),
        person(
            &mut app,
            "npc.ada_mother",
            &["household.miller", "trade.homemaker"],
            "mill",
            home("mill"),
            DVec3::new(-22.0, 0.0, 1.0),
        ),
    ];
    let smith = [
        person(
            &mut app,
            "npc.ben",
            &["household.smith", "trade.smith"],
            "smithy",
            home("smithy"),
            DVec3::new(-10.0, 0.0, 0.0),
        ),
        person(
            &mut app,
            "npc.ben_brother",
            &["household.smith", "trade.smith"],
            "smithy",
            home("smithy"),
            DVec3::new(-8.0, 0.0, 1.0),
        ),
    ];
    let priest = person(
        &mut app,
        "npc.priest",
        &["trade.priest"],
        "town.chapel",
        Block::new(0.0, 24.0, Activity::Worship).in_room("town.chapel"),
        DVec3::new(16.0, 0.0, -1.0),
    );
    let near = (0..16)
        .map(|k| {
            let child = if k == 5 {
                "trade.child"
            } else {
                "trade.labourer"
            };
            person(
                &mut app,
                &format!("npc.near{k}"),
                &[child],
                "",
                about("square"),
                DVec3::new(-5.0 + k as f64 * 2.0, 0.0, 21.0),
            )
        })
        .collect();
    let lane = (0..6)
        .map(|k| {
            person(
                &mut app,
                &format!("npc.lane{k}"),
                &["trade.labourer"],
                "",
                about("lane"),
                DVec3::new(-4.0 + k as f64 * 3.0, 0.0, 35.0),
            )
        })
        .collect();
    Town {
        app,
        priest,
        miller,
        smith,
        near,
        lane,
    }
}

fn param(app: &App, e: Entity, name: &str) -> f32 {
    app.world
        .get::<AnimationParams>(e)
        .and_then(|a| a.values.get(name).copied())
        .unwrap_or(0.0)
}

fn wed(app: &mut App, a: Entity, b: Entity) {
    app.world.write_message(StoryEvent {
        kind: "wed".into(),
        actor: Some(a),
        target: Some(b),
        ..Default::default()
    });
}

#[test]
fn two_are_wed_at_the_church_door_showered_with_grain_and_toasted_on_the_green() {
    let Town {
        mut app,
        priest,
        miller,
        smith,
        near,
        lane,
    } = town(REST_DAY, 13.4);
    // The rest day's afternoon: the town weds two of its own.
    let mut couple = Vec::new();
    for _ in 0..10 {
        seconds(&mut app, 0.5);
        if let Some(w) = app.world.resource::<Weddings>().weddings().first() {
            couple = w.couple();
            break;
        }
    }
    assert_eq!(couple.len(), 2, "a wedding");
    let wedding = told(&app, "wedding");
    assert_eq!(wedding.len(), 1, "the bells");
    assert_eq!(wedding[0].actor, Some(couple[0]));
    assert_eq!(wedding[0].target, Some(couple[1]));
    assert!(wedding[0].amount >= 8.0, "guests: {}", wedding[0].amount);
    let id = |e: Entity| app.world.get::<Resident>(e).unwrap().clone();
    let (a, b) = (id(couple[0]), id(couple[1]));
    let houses = |r: &Resident| -> Vec<String> {
        r.groups
            .iter()
            .filter(|g| g.starts_with("household."))
            .cloned()
            .collect()
    };
    assert!(
        houses(&a).iter().all(|h| !houses(&b).contains(h)),
        "of two households: {} and {}",
        a.id,
        b.id
    );
    for r in [&a, &b] {
        assert!(
            !r.groups
                .iter()
                .any(|g| g == "trade.child" || g == "trade.priest"),
            "{} is grown and no priest",
            r.id
        );
    }
    assert!(!couple.contains(&priest));
    assert_eq!(
        app.world.resource::<Weddings>().role(priest),
        Some(Role::Priest)
    );
    // At the church door: the vows.
    let mut vows = false;
    for _ in 0..90 {
        seconds(&mut app, 1.0);
        if app.world.resource::<Weddings>().weddings()[0].vows() {
            vows = true;
            break;
        }
    }
    assert!(vows, "the vows began");
    let mut asked = 0;
    let mut answered: HashSet<Entity> = HashSet::new();
    let mut hands = false;
    let mut prayed = false;
    let mut cheered = false;
    for _ in 0..40 {
        seconds(&mut app, 1.0);
        let ws = app.world.resource::<Weddings>();
        if !ws.weddings()[0].vows() {
            break;
        }
        let barks = app.world.resource::<Barks>();
        asked += barks
            .by(priest, 0.0)
            .filter(|b| b.line == BarkLine::Vows)
            .count();
        for &c in &couple {
            if barks.by(c, 0.0).any(|b| b.line == BarkLine::IWill) {
                answered.insert(c);
            }
        }
        let (p, q) = (pos(&app, couple[0]), pos(&app, couple[1]));
        hands |= param(&app, couple[0], "hold_hands") == 1.0
            && param(&app, couple[1], "hold_hands") == 1.0
            && flat(p, q) < 1.5
            && flat(p, DOOR) < 2.5;
        prayed |= param(&app, priest, "pray") == 1.0 && flat(pos(&app, priest), DOOR) < 2.5;
        cheered |= near
            .iter()
            .chain(&miller)
            .chain(&smith)
            .any(|&g| barks.by(g, 0.0).any(|b| b.line == BarkLine::Hurrah));
    }
    assert!(asked >= 1, "the priest asked");
    assert_eq!(answered.len(), 2, "each said I will");
    assert!(hands, "hand in hand before the door");
    assert!(prayed, "the priest in the doorway");
    assert!(cheered, "the guests cheered");
    let wedded = told(&app, "wedded");
    assert_eq!(wedded.len(), 1);
    // Out between the rows under the grain, then through the lane, the street waving.
    let mut showers: HashSet<Entity> = HashSet::new();
    let mut steps = 0;
    let mut together = 0;
    let mut arm = 0;
    let mut waved: HashSet<Entity> = HashSet::new();
    let mut feast = false;
    for _ in 0..240 {
        seconds(&mut app, 0.5);
        let ws = app.world.resource::<Weddings>();
        let Some(w) = ws.weddings().first() else {
            break;
        };
        if w.feasting() {
            feast = true;
            break;
        }
        steps += 1;
        if flat(pos(&app, couple[0]), pos(&app, couple[1])) < 1.3 {
            together += 1;
        }
        if param(&app, couple[0], "arm_in_arm") == 1.0 {
            arm += 1;
        }
        for &l in &lane {
            if ws.waving(l) && param(&app, l, "wave") == 1.0 {
                assert_eq!(
                    app.world.get::<ResidentState>(l).unwrap().activity,
                    Activity::Wedding
                );
                waved.insert(l);
            }
        }
    }
    for s in told(&app, "shower") {
        assert_eq!(s.item, "grain");
        assert!(couple.contains(&s.target.unwrap()));
        showers.insert(s.actor.unwrap());
    }
    eprintln!(
        "showers {} by {} guests, waved {}, steps {steps}",
        told(&app, "shower").len(),
        showers.len(),
        waved.len()
    );
    assert!(feast, "got to the green");
    assert!(showers.len() >= 5, "the rows threw grain: {showers:?}");
    assert!(
        together * 10 >= steps * 9,
        "side by side {together} of {steps}"
    );
    assert!(arm * 10 >= steps * 7, "arm in arm {arm} of {steps}");
    assert!(steps >= 30, "a stroll: {steps} half seconds");
    assert!(waved.len() >= 2, "the street waved: {waved:?}");
    // On the green: round the couple, a toast.
    let mut round = 0;
    let mut toast = false;
    for _ in 0..60 {
        seconds(&mut app, 1.0);
        let barks = app.world.resource::<Barks>();
        toast |= near
            .iter()
            .chain(&miller)
            .chain(&smith)
            .any(|&g| barks.by(g, 0.0).any(|b| b.line == BarkLine::Toast));
        round = round.max(
            near.iter()
                .chain(&miller)
                .chain(&smith)
                .filter(|&&g| !couple.contains(&g) && flat(pos(&app, g), GREEN) < 5.0)
                .count(),
        );
        if app.world.resource::<Weddings>().weddings().is_empty() {
            break;
        }
    }
    assert!(toast, "their health drunk");
    assert!(round >= 8, "the party round them on the green: {round}");
    assert_eq!(told(&app, "feast").len(), 1);
    assert!(
        app.world.resource::<Weddings>().weddings().is_empty(),
        "over"
    );
    for &c in &couple {
        assert!(flat(pos(&app, c), GREEN) < 6.0, "the couple on the green");
    }
    seconds(&mut app, 3.0);
    // Over: back to the day, the poses down, wed once.
    for e in near
        .iter()
        .chain(&lane)
        .chain(&miller)
        .chain(&smith)
        .chain([&priest])
    {
        let st = app.world.get::<ResidentState>(*e).unwrap();
        assert_ne!(st.activity, Activity::Wedding);
        for p in ["hold_hands", "arm_in_arm", "wave"] {
            assert_eq!(param(&app, *e, p), 0.0, "{p}");
        }
    }
    let ws = app.world.resource::<Weddings>();
    assert!(ws.wed(&a.id) && ws.wed(&b.id));
    assert_eq!(told(&app, "wedding").len(), 1, "one wedding a day");
}

#[test]
fn the_game_weds_whom_it_names_and_rain_quiet_or_too_few_weds_none() {
    // Named: the miller's daughter and the smith's son, on a work morning, with their kin
    // nearest them as guests.
    let Town {
        mut app,
        miller,
        smith,
        ..
    } = town(3, 10.0);
    seconds(&mut app, 3.0);
    assert!(
        app.world.resource::<Weddings>().weddings().is_empty(),
        "no wedding on a work day"
    );
    wed(&mut app, miller[0], smith[0]);
    seconds(&mut app, 1.0);
    let ws = app.world.resource::<Weddings>();
    assert_eq!(ws.weddings().len(), 1);
    assert_eq!(ws.weddings()[0].couple(), vec![miller[0], smith[0]]);
    assert!(
        matches!(ws.role(miller[1]), Some(Role::Guest(_))),
        "her mother comes"
    );
    assert!(
        matches!(ws.role(smith[1]), Some(Role::Guest(_))),
        "his brother comes"
    );
    // Rain on the rest day: no wedding.
    let Town { mut app, .. } = town(REST_DAY, 13.4);
    app.world.resource_mut::<WeatherState>().precipitation_mm_h = 6.0;
    seconds(&mut app, 3.0);
    assert!(told(&app, "wedding").is_empty(), "not in the rain");
    // Quiet: none, even named.
    let Town {
        mut app,
        miller,
        smith,
        ..
    } = town(REST_DAY, 13.4);
    app.world.resource_mut::<Weddings>().quiet = true;
    wed(&mut app, miller[0], smith[0]);
    seconds(&mut app, 3.0);
    assert!(told(&app, "wedding").is_empty(), "quiet");
    // Nobody to witness it: no wedding.
    let Town {
        mut app,
        priest,
        miller,
        smith,
        near,
        lane,
    } = town(3, 10.0);
    for e in near
        .iter()
        .chain(&lane)
        .chain([&priest, &miller[1], &smith[1]])
    {
        app.world.despawn(*e);
    }
    wed(&mut app, miller[0], smith[0]);
    seconds(&mut app, 3.0);
    assert!(told(&app, "wedding").is_empty(), "too few to witness");
}
