//! Funerals: the dead carried from their house to the grave by four bearers, the priest ahead
//! and the household behind; the street stops and bows as it passes; prayers at the grave, the
//! coffin lowered and a mound left (`engine_npc::funeral`).

mod town;

use std::collections::HashSet;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::days::{Activity, Block, Resident, ResidentState, Schedule};
use engine_npc::funeral::{Funerals, Role};
use engine_render::MeshRenderer;
use engine_world::animation::AnimationParams;
use engine_world::{GameClock, SimulationFocus, SpotKind, StoryEvent};
use town::{app, building, flat, pos, seconds, spot, told, yard};

/// The graves before the chapel.
const GRAVE: DVec3 = DVec3::new(16.0, 0.0, 13.0);

struct Village {
    app: App,
    priest: Entity,
    kin: Vec<Entity>,
    folk: Vec<Entity>,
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

/// Ten in the morning: the mill (west) and the chapel (east) along a lane, the graves before
/// the chapel, the green between with six neighbours leaning on its fence; the miller's widow,
/// son and little girl at home, the priest in his chapel.
fn village() -> Village {
    let mut app = app();
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(4, 10.0)
    });
    app.world.resource_mut::<engine_npc::chat::Chats>().quiet = true;
    app.world
        .resource_mut::<engine_npc::market::Markets>()
        .quiet = true;
    app.world.spawn((
        Transform::from_translation(DVec3::new(0.0, 0.0, 120.0)),
        SimulationFocus::default(),
    ));
    building(&mut app, "mill", -20.0, -12.0);
    building(&mut app, "town.chapel", 12.0, 20.0);
    yard(
        &mut app,
        "green",
        DVec3::new(0.0, 1.5, 16.0),
        Vec3::new(30.0, 1.5, 10.0),
    );
    for k in 0..3 {
        spot(
            &mut app,
            GRAVE + DVec3::X * (k as f64 - 1.0) * 2.5,
            SpotKind::Other("grave".into()),
            "",
            "",
        );
    }
    for k in 0..8 {
        spot(
            &mut app,
            DVec3::new(-2.0 + k as f64 * 2.5, 0.0, 20.0),
            SpotKind::Lean,
            "",
            "green",
        );
    }
    spot(
        &mut app,
        DVec3::new(16.0, 0.0, -2.0),
        SpotKind::Altar,
        "",
        "town.chapel",
    );
    let idle = || {
        Block::new(8.0, 20.0, Activity::Wander)
            .in_room("green")
            .at([SpotKind::Lean])
    };
    let at_home = || Block::new(0.0, 24.0, Activity::Shelter).in_room("mill");
    let kin = vec![
        person(
            &mut app,
            "npc.widow",
            &["household.miller", "trade.homemaker"],
            "mill",
            at_home(),
            DVec3::new(-17.0, 0.0, 0.0),
        ),
        person(
            &mut app,
            "npc.son",
            &["household.miller", "trade.farmer"],
            "mill",
            at_home(),
            DVec3::new(-15.0, 0.0, -1.0),
        ),
        person(
            &mut app,
            "npc.girl",
            &["household.miller", "trade.child"],
            "mill",
            at_home(),
            DVec3::new(-16.0, 0.0, 1.0),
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
    let folk = (0..6)
        .map(|k| {
            person(
                &mut app,
                &format!("npc.neighbour{k}"),
                &["trade.labourer"],
                "",
                idle(),
                DVec3::new(-1.0 + k as f64 * 3.0, 0.0, 22.0),
            )
        })
        .collect();
    seconds(&mut app, 8.0);
    Village {
        app,
        priest,
        kin,
        folk,
    }
}

fn bury(app: &mut App) {
    app.world.write_message(StoryEvent {
        kind: "bury".into(),
        item: "npc.old_miller".into(),
        place: "household.miller".into(),
        ..Default::default()
    });
}

fn param(app: &App, e: Entity, name: &str) -> f32 {
    app.world
        .get::<AnimationParams>(e)
        .and_then(|a| a.values.get(name).copied())
        .unwrap_or(0.0)
}

#[test]
fn the_dead_are_carried_to_the_grave_and_the_street_bows_as_they_pass() {
    let Village {
        mut app,
        priest,
        kin,
        folk,
    } = village();
    bury(&mut app);
    seconds(&mut app, 1.0);
    assert_eq!(told(&app, "knell").len(), 1, "the bell");
    // Gathered before the mill's door, then off.
    let mut walking = false;
    for _ in 0..100 {
        seconds(&mut app, 1.0);
        if app.world.resource::<Funerals>().funerals()[0].walking() {
            walking = true;
            break;
        }
    }
    assert!(walking, "set off");
    let funeral = told(&app, "funeral");
    assert_eq!(funeral.len(), 1);
    assert_eq!(funeral[0].actor, Some(priest), "the priest leads");
    assert_eq!(funeral[0].item, "npc.old_miller");
    let f = app.world.resource::<Funerals>().funerals()[0].clone();
    let bearers = f.bearers();
    assert_eq!(bearers.len(), 4);
    assert!(
        bearers.contains(&kin[0]) && bearers.contains(&kin[1]),
        "the widow and the son carry him"
    );
    assert!(!bearers.contains(&kin[2]), "not the child");
    assert_eq!(
        app.world.resource::<Funerals>().role(kin[2]),
        Some(Role::Kin(0)),
        "the girl walks behind"
    );
    // On the way: the coffin on the bearers' shoulders, the column kept, the street bowing.
    let mut steps = 0;
    let mut carried = 0;
    let mut bowed: HashSet<Entity> = HashSet::new();
    let mut at_grave = false;
    for _ in 0..150 {
        seconds(&mut app, 0.5);
        let fs = app.world.resource::<Funerals>();
        let Some(f) = fs.funerals().first() else {
            break;
        };
        if f.at_grave() {
            at_grave = true;
            break;
        }
        steps += 1;
        let coffin = f.coffin().expect("a coffin");
        let parent = app.world.get::<ChildOf>(coffin).map(|c| c.parent());
        if parent == Some(bearers[0]) {
            carried += 1;
        }
        let b: Vec<DVec3> = bearers.iter().map(|&e| pos(&app, e)).collect();
        for x in &b {
            for y in &b {
                assert!(flat(*x, *y) < 2.4, "the bearers keep together: {b:?}");
            }
        }
        for &e in &bearers {
            assert!(param(&app, e, "carry_coffin") == 1.0);
        }
        for &n in &folk {
            if fs.bowing(n) && param(&app, n, "bow") == 1.0 {
                assert_eq!(
                    app.world.get::<ResidentState>(n).unwrap().activity,
                    Activity::Funeral
                );
                bowed.insert(n);
            }
        }
    }
    assert!(at_grave, "got to the grave");
    assert!(carried * 10 >= steps * 9, "carried {carried} of {steps}");
    assert!(steps >= 30, "a slow walk: {steps} half seconds");
    eprintln!("bowed {}", bowed.len());
    assert!(bowed.len() >= 2, "the street bowed: {bowed:?}");
    // At the grave: the priest at its head, praying; the household kneeling; prayers heard.
    let mut prayed = false;
    let mut knelt = false;
    let mut keened = false;
    for _ in 0..70 {
        seconds(&mut app, 1.0);
        let barks = app.world.resource::<Barks>();
        prayed |= barks.by(priest, 0.0).any(|b| b.line == BarkLine::Prayer)
            && param(&app, priest, "pray") == 1.0
            && flat(pos(&app, priest), GRAVE) < 2.4;
        knelt |= kin
            .iter()
            .any(|&k| param(&app, k, "mourn") == 1.0 && flat(pos(&app, k), GRAVE) < 2.0);
        keened |= kin
            .iter()
            .any(|&k| barks.by(k, 0.0).any(|b| b.line == BarkLine::Keen));
        if !told(&app, "buried").is_empty() {
            break;
        }
    }
    assert!(prayed, "the priest prayed at the head of the grave");
    assert!(knelt, "the household knelt");
    assert!(keened, "and keened");
    let buried = told(&app, "buried");
    assert_eq!(buried.len(), 1);
    assert_eq!(buried[0].item, "npc.old_miller");
    seconds(&mut app, 12.0);
    assert!(app.world.resource::<Funerals>().funerals().is_empty());
    // A mound on the grave; nobody in the funeral now, the poses down.
    let mut q = app
        .world
        .query::<(&Transform, &MeshRenderer, Option<&ChildOf>)>();
    let mounds = q
        .iter(&app.world)
        .filter(|(t, _, p)| p.is_none() && flat(t.translation, GRAVE) < 1.5)
        .count();
    assert_eq!(mounds, 1, "a mound and no coffin left");
    for e in kin.iter().chain(&folk).chain([&priest]) {
        let st = app.world.get::<ResidentState>(*e).unwrap();
        assert_ne!(st.activity, Activity::Funeral);
        for p in ["carry_coffin", "bow", "pray", "mourn"] {
            // (The priest back at his altar prays there.)
            if !(p == "pray" && *e == priest) {
                assert_eq!(param(&app, *e, p), 0.0, "{p}");
            }
        }
    }
    assert!(
        app.world.resource::<Funerals>().buried("npc.old_miller"),
        "buried once"
    );
}

#[test]
fn too_few_to_carry_them_or_quiet_no_procession() {
    // Quiet: nothing.
    let Village { mut app, .. } = village();
    app.world.resource_mut::<Funerals>().quiet = true;
    bury(&mut app);
    seconds(&mut app, 5.0);
    assert!(told(&app, "knell").is_empty());
    assert!(app.world.resource::<Funerals>().funerals().is_empty());
    // Only two grown folk anywhere: nobody to carry the coffin.
    let Village {
        mut app, folk, kin, ..
    } = village();
    for e in folk.iter().chain(&kin[1..2]) {
        app.world.despawn(*e);
    }
    bury(&mut app);
    seconds(&mut app, 5.0);
    assert!(told(&app, "knell").is_empty());
    assert!(app.world.resource::<Funerals>().funerals().is_empty());
}
