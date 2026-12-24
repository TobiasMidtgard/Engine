//! Hand in hand: a grown-up and a small child of one household walking to the same place go
//! together, the child at the grown-up's right, hands joined, at the child's pace
//! (`engine_npc::hands`).

mod town;

use engine_core::prelude::*;
use engine_npc::days::{Activity, Block, Resident, Schedule};
use engine_npc::hands::{HOLD_M, Hands, LEAD_MPS};
use engine_world::animation::AnimationParams;
use engine_world::{GameClock, SimulationFocus, SpotKind};
use town::{app, flat, pos, seconds, spot};

fn person(app: &mut App, id: &str, groups: &[&str], at: DVec3) -> Entity {
    let mut r = Resident::new(
        id,
        Schedule {
            // Standing about till ten, then off to their seats (all at once).
            blocks: vec![
                Block::new(10.0, 24.0, Activity::Work).at([SpotKind::Other("seat".into())]),
                Block::new(0.0, 10.0, Activity::Wander),
            ],
            week: 7,
        },
    );
    let child = groups.iter().any(|g| g.contains("child"));
    r.groups = groups.iter().map(|g| g.to_string()).collect();
    let motor = engine_npc::NpcMotor {
        height: if child { 1.3 } else { 1.75 },
        ..Default::default()
    };
    app.world
        .spawn((
            Transform::from_translation(at),
            r,
            motor,
            AnimationParams::default(),
        ))
        .id()
}

#[test]
fn a_mother_leads_her_child_by_the_hand_at_its_pace_and_another_households_child_walks_alone() {
    let mut app = app();
    app.insert_resource(GameClock {
        timescale: 60.0,
        ..GameClock::at(2, 9.99)
    });
    app.world.resource_mut::<engine_npc::chat::Chats>().quiet = true;
    app.world.spawn((
        Transform::from_translation(DVec3::new(0.0, 0.0, 10.0)),
        SimulationFocus::default(),
    ));
    let seat = |app: &mut App, x: f64, owner: &str| {
        spot(
            app,
            DVec3::new(x, 0.0, 24.0),
            SpotKind::Other("seat".into()),
            owner,
            "",
        );
    };
    seat(&mut app, -1.0, "npc.reed_mother");
    seat(&mut app, 0.5, "npc.reed_girl");
    seat(&mut app, 3.0, "npc.moss_boy");
    let mother = person(
        &mut app,
        "npc.reed_mother",
        &["household.reed"],
        DVec3::new(-1.0, 0.0, 0.0),
    );
    let girl = person(
        &mut app,
        "npc.reed_girl",
        &["household.reed", "trade.child"],
        DVec3::new(0.5, 0.0, 0.5),
    );
    let boy = person(
        &mut app,
        "npc.moss_boy",
        &["household.moss", "trade.child"],
        DVec3::new(2.5, 0.0, 0.0),
    );
    let held = |app: &App, e: Entity| {
        app.world
            .get::<AnimationParams>(e)
            .unwrap()
            .get("hold_hands")
    };
    let (mut together, mut right, mut fastest) = (0, 0, 0.0f64);
    let mut last = pos(&app, mother);
    for _ in 0..60 * 40 {
        app.update();
        let (m, g) = (pos(&app, mother), pos(&app, girl));
        let v = (m - last).with_y(0.0) * 60.0;
        last = m;
        assert_eq!(
            held(&app, boy),
            0.0,
            "another household's child taken by the hand"
        );
        let pair = app.world.resource::<Hands>().leading(mother).cloned();
        if held(&app, mother) == 1.0 && held(&app, girl) == 1.0 && pair.is_some() {
            together += 1;
            assert!(
                flat(m, g) <= HOLD_M + 0.2,
                "hands joined {:.2} apart",
                flat(m, g)
            );
            if v.length() > 0.4 {
                fastest = fastest.max(v.length());
                // To the right of the way they go.
                let w = v.normalize();
                let side = (g - m).with_y(0.0);
                if w.x * side.z - w.z * side.x > 0.2 {
                    right += 1;
                }
            }
        }
    }
    let (m, g, b) = (pos(&app, mother), pos(&app, girl), pos(&app, boy));
    eprintln!(
        "together {together} steps, right {right}, fastest {fastest:.2}; ended {m:.1} {g:.1} {b:.1}"
    );
    assert!(together > 60 * 8, "hand in hand only {together} steps");
    assert!(
        right as f64 > together as f64 * 0.6,
        "the child mostly at her right: {right} of {together}"
    );
    assert!(
        fastest <= f64::from(LEAD_MPS) + 0.15,
        "the mother walked at {fastest:.2} m/s"
    );
    assert!(
        flat(m, DVec3::new(-1.0, 0.0, 24.0)) < 1.0 && flat(g, DVec3::new(0.5, 0.0, 24.0)) < 1.0,
        "both got there"
    );
    assert_eq!(held(&app, mother), 0.0, "let go on arriving");
    seconds(&mut app, 1.0);
}

/// A stream across the way, 10 < z < 16: its banks shelving down to a bed 0.6 m deep, its
/// surface just below the bank.
struct Stream;

impl engine_world::GroundQuery for Stream {
    fn sample(&self, p: DVec3) -> Option<engine_world::GroundSample> {
        let d = (p.z - 10.0).min(16.0 - p.z);
        let height = if d <= 0.0 {
            0.0
        } else if d < 1.5 {
            -0.6 * d / 1.5
        } else {
            -0.6
        };
        Some(engine_world::GroundSample {
            height,
            normal: Vec3::Y,
            surface: Default::default(),
        })
    }
}

impl engine_world::WaterQuery for Stream {
    fn sample(&self, p: DVec3) -> Option<engine_world::WaterSample> {
        (p.z > 10.0 && p.z < 16.0).then_some(engine_world::WaterSample {
            surface_height: -0.05,
            depth: 0.55,
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

#[test]
fn at_a_ford_too_deep_for_her_a_mother_lifts_her_child_onto_her_shoulders_carries_her_over_and_sets_her_down()
 {
    use engine_npc::hands::{Ride, ride_root};
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.insert_resource(engine_world::Ground(std::sync::Arc::new(Stream)));
    app.insert_resource(engine_world::Water(std::sync::Arc::new(Stream)));
    app.insert_resource(GameClock {
        timescale: 60.0,
        ..GameClock::at(2, 9.99)
    });
    app.world.resource_mut::<engine_npc::chat::Chats>().quiet = true;
    app.world.spawn((
        Transform::from_translation(DVec3::new(0.0, 0.0, 10.0)),
        SimulationFocus::default(),
    ));
    for (x, owner) in [(-1.0, "npc.reed_mother"), (0.5, "npc.reed_girl")] {
        spot(
            &mut app,
            DVec3::new(x, 0.0, 24.0),
            SpotKind::Other("seat".into()),
            owner,
            "",
        );
    }
    let mother = person(
        &mut app,
        "npc.reed_mother",
        &["household.reed"],
        DVec3::new(-1.0, 0.0, 0.0),
    );
    let girl = person(
        &mut app,
        "npc.reed_girl",
        &["household.reed", "trade.child"],
        DVec3::new(0.5, 0.0, 0.5),
    );
    let mut cursor = app
        .world
        .resource::<Messages<AnimationTrigger>>()
        .get_cursor();
    let mut fired: Vec<(Entity, String)> = Vec::new();
    let param = |app: &App, e: Entity, n: &str| app.world.get::<AnimationParams>(e).unwrap().get(n);
    let (mut riding, mut carried_wet, mut seat_off, mut girl_wade, mut lifted_at) =
        (0, 0, 0.0f64, 0.0f32, None);
    let mut after = 0;
    let seat_y = f64::from(ride_root(1.75, 1.3).y);
    for _ in 0..60 * 50 {
        app.update();
        fired.extend(
            cursor
                .read(app.world.resource::<Messages<AnimationTrigger>>())
                .map(|t| (t.entity, t.name.clone())),
        );
        let (m, g) = (pos(&app, mother), pos(&app, girl));
        let ride = app
            .world
            .resource::<Hands>()
            .leading(mother)
            .map(|p| p.ride);
        if ride == Some(Ride::Up) {
            riding += 1;
            assert_eq!(param(&app, girl, "on_shoulders"), 1.0);
            assert_eq!(param(&app, mother, "child_on_shoulders"), 1.0);
            assert_eq!(
                param(&app, girl, "hold_hands"),
                0.0,
                "no hands held up there"
            );
            // On her shoulders: over her, the seat's height above her feet.
            seat_off = seat_off.max(flat(m, g)).max(((g.y - m.y) - seat_y).abs());
            girl_wade = girl_wade.max(param(&app, girl, "wade"));
            if param(&app, mother, "wade") > 0.2 {
                carried_wet += 1;
            }
        }
        if ride == Some(Ride::Lift) {
            lifted_at.get_or_insert(m);
        }
        if lifted_at.is_some() && ride == Some(Ride::Walk) && m.z > 16.0 {
            after += 1;
        }
    }
    let count = |e: Entity, n: &str| fired.iter().filter(|f| f.0 == e && f.1 == n).count();
    let (m, g) = (pos(&app, mother), pos(&app, girl));
    eprintln!(
        "lifted at {lifted_at:.1?}, riding {riding} steps ({carried_wet} wading), seat off {seat_off:.2}, her wade {girl_wade:.2}, hand in hand after {after}; ended {m:.1} {g:.1}"
    );
    let at = lifted_at.expect("never lifted her");
    assert!(
        at.z < 10.0 && at.z > 7.0,
        "lifted on the bank, before the water: {at:.1}"
    );
    assert_eq!(count(mother, "lift_child"), 1);
    assert_eq!(count(girl, "lifted_onto_shoulders"), 1);
    assert_eq!(count(mother, "set_down_child"), 1);
    assert_eq!(count(girl, "set_down_from_shoulders"), 1);
    assert!(
        carried_wet > 60,
        "carried her through the water: {carried_wet} steps"
    );
    assert!(seat_off < 0.12, "kept on the shoulders: {seat_off:.2} off");
    assert_eq!(girl_wade, 0.0, "her feet kept dry");
    assert!(after > 60 * 2, "hand in hand again after: {after} steps");
    assert!(
        flat(m, DVec3::new(-1.0, 0.0, 24.0)) < 1.0 && flat(g, DVec3::new(0.5, 0.0, 24.0)) < 1.0,
        "both got there"
    );
    for (e, n) in [(girl, "on_shoulders"), (mother, "child_on_shoulders")] {
        assert_eq!(param(&app, e, n), 0.0, "{n} down at the end");
    }
}
