//! Fishing boats: a fisher at work by the landing rows out over deep water, fishes, and rows
//! home with the catch before the working day ends (`engine_npc::boats`).

mod town;

use std::sync::Arc;

use engine_core::prelude::*;
use engine_npc::boats::{APART_M, Boats, FishingBoat, GROUND_DEPTH_M, Stage};
use engine_npc::days::{Activity, Block, Resident, ResidentState, Schedule};
use engine_world::animation::AnimationParams;
use engine_world::{
    GameClock, Ground, GroundQuery, GroundSample, SimulationFocus, SpotKind, Water, WaterQuery,
    WaterSample, WeatherState,
};
use town::{app, flat, pos, seconds, spot, told};

/// The sea beyond z 6, its bed shelving 1 m in 4 down to 4 m.
struct Harbour;

fn bed(p: DVec3) -> f64 {
    if p.z < 6.0 {
        0.0
    } else {
        -(0.2 + (p.z - 6.0) / 4.0).min(4.0)
    }
}

impl GroundQuery for Harbour {
    fn sample(&self, p: DVec3) -> Option<GroundSample> {
        Some(GroundSample {
            height: bed(p),
            normal: Vec3::Y,
            surface: Default::default(),
        })
    }
}

impl WaterQuery for Harbour {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        (p.z >= 6.0).then(|| WaterSample {
            surface_height: 0.0,
            depth: -bed(p) as f32,
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

fn depth(p: DVec3) -> f64 {
    if p.z < 6.0 { 0.0 } else { -bed(p) }
}

/// A quay on the harbour with `n` fishers, each mending nets at a bench by their landing
/// from five to one, and their boats moored off it. The clock runs at the game's own rate (thirty to one).
fn quay(n: usize, hour: f64) -> (App, Vec<(Entity, Entity)>) {
    let mut app = app();
    app.insert_resource(Ground(Arc::new(Harbour)));
    app.insert_resource(Water(Arc::new(Harbour)));
    app.insert_resource(GameClock {
        timescale: 30.0,
        ..GameClock::at(1, hour)
    });
    app.world.resource_mut::<engine_npc::chat::Chats>().quiet = true;
    app.world.spawn((
        Transform::from_translation(DVec3::new(-90.0, 0.0, 0.0)),
        SimulationFocus::default(),
    ));
    let mut out = Vec::new();
    for k in 0..n {
        let x = k as f64 * 6.0;
        let id = format!("npc.fisher{k}");
        let landing = DVec3::new(x, 0.0, 5.0);
        let mooring = DVec3::new(x, 0.0, 7.5);
        spot(
            &mut app,
            DVec3::new(x + 2.0, 0.0, 3.0),
            SpotKind::Workbench,
            &id,
            "quay.bench",
        );
        let fisher = app
            .world
            .spawn((
                Transform::from_translation(DVec3::new(x - 3.0, 0.0, -6.0)),
                Resident::new(
                    &id,
                    Schedule {
                        blocks: vec![
                            Block::new(5.0, 13.0, Activity::Work).in_room("quay."),
                            Block::new(13.0, 5.0, Activity::Wander),
                        ],
                        week: 7,
                    },
                ),
                AnimationParams::default(),
            ))
            .id();
        let boat = app
            .world
            .spawn((
                Transform::from_translation(mooring),
                FishingBoat::at(&id, landing, mooring),
            ))
            .id();
        out.push((fisher, boat));
    }
    (app, out)
}

fn stage(app: &App, boat: Entity) -> Stage {
    app.world.resource::<Boats>().stage(boat).unwrap()
}

#[test]
fn a_fisher_rows_out_at_dawn_fishes_over_deep_water_and_rows_home_with_the_catch() {
    let (mut app, crew) = quay(1, 4.9);
    let (fisher, boat) = crew[0];
    // To the bench at five, then aboard and out.
    let mut rowed = false;
    for _ in 0..240 {
        seconds(&mut app, 1.0);
        if stage(&app, boat) == Stage::Out {
            rowed = true;
            let an = app.world.get::<AnimationParams>(fisher).unwrap();
            assert_eq!(an.get("row"), 1.0, "rowing");
            assert_eq!(an.get("in_boat"), 1.0, "sitting in the boat");
            // Facing the stern: back to where the boat is going.
            let heading = app.world.get::<Transform>(boat).unwrap().rotation * Vec3::NEG_Z;
            let face = app.world.get::<Transform>(fisher).unwrap().rotation * Vec3::NEG_Z;
            assert!(
                heading.dot(face) < -0.9,
                "facing aft: {heading:.2} {face:.2}"
            );
        }
        if stage(&app, boat) == Stage::Fishing {
            break;
        }
    }
    assert!(rowed, "rowed out");
    assert_eq!(stage(&app, boat), Stage::Fishing, "out fishing by six");
    let at = pos(&app, boat);
    let ground = app.world.resource::<Boats>().ground(boat).unwrap();
    assert!(flat(at, ground) < 0.5);
    assert!(
        flat(at, DVec3::new(0.0, 0.0, 7.5)) >= 30.0,
        "well out: {at:.1}"
    );
    assert!(depth(at) >= GROUND_DEPTH_M, "over deep water");
    assert!(
        flat(pos(&app, fisher), at) < 0.5,
        "the fisher is in the boat"
    );
    assert_eq!(
        app.world.get::<ResidentState>(fisher).unwrap().activity,
        Activity::Work
    );
    assert_eq!(
        app.world
            .get::<AnimationParams>(fisher)
            .unwrap()
            .get("fish"),
        1.0
    );
    // A morning's fishing, home before one, and to the bench to mend the nets.
    let mut lowest = f64::MAX;
    for _ in 0..(60 * 12) {
        seconds(&mut app, 1.0);
        lowest = lowest.min(if stage(&app, boat) == Stage::Moored {
            f64::MAX
        } else {
            depth(pos(&app, boat))
        });
        if stage(&app, boat) == Stage::Moored {
            break;
        }
    }
    assert_eq!(stage(&app, boat), Stage::Moored, "home again");
    let hour = app.world.resource::<GameClock>().hour();
    assert!(hour < 13.0, "home before the day's end: {hour:.2}");
    assert!(lowest >= 0.4, "never aground: {lowest:.2}");
    let caught = told(&app, "catch").len();
    assert!(caught >= 2, "fish caught: {caught}");
    let ins = told(&app, "boat");
    let home = ins.iter().find(|e| e.place == "in").expect("came in");
    assert_eq!(home.amount as usize, caught);
    assert!(flat(pos(&app, boat), DVec3::new(0.0, 0.0, 7.5)) < 0.1);
    seconds(&mut app, 20.0);
    assert!(
        flat(pos(&app, fisher), DVec3::new(2.0, 0.0, 3.0)) < 1.5,
        "at the bench: {:.1}",
        pos(&app, fisher)
    );
    let an = app.world.get::<AnimationParams>(fisher).unwrap();
    assert_eq!(
        (an.get("row"), an.get("fish"), an.get("in_boat")),
        (0.0, 0.0, 0.0)
    );
    // Once a day.
    seconds(&mut app, 30.0);
    assert_eq!(stage(&app, boat), Stage::Moored);
}

#[test]
fn rain_keeps_the_boats_in_and_calls_them_home() {
    let (mut app, crew) = quay(1, 5.5);
    let (_, boat) = crew[0];
    app.world.resource_mut::<WeatherState>().precipitation_mm_h = 5.0;
    seconds(&mut app, 60.0);
    assert_eq!(stage(&app, boat), Stage::Moored, "not out in the rain");
    app.world.resource_mut::<WeatherState>().precipitation_mm_h = 0.0;
    for _ in 0..120 {
        seconds(&mut app, 1.0);
        if stage(&app, boat) == Stage::Fishing {
            break;
        }
    }
    assert_eq!(stage(&app, boat), Stage::Fishing, "out once it cleared");
    app.world.resource_mut::<WeatherState>().precipitation_mm_h = 5.0;
    seconds(&mut app, 1.0);
    assert_eq!(stage(&app, boat), Stage::In, "rowing home");
    seconds(&mut app, 90.0);
    assert_eq!(stage(&app, boat), Stage::Moored);
}

#[test]
fn boats_fish_well_apart() {
    let (mut app, crew) = quay(3, 4.9);
    for _ in 0..240 {
        seconds(&mut app, 1.0);
        if crew.iter().all(|c| stage(&app, c.1) == Stage::Fishing) {
            break;
        }
    }
    let at: Vec<DVec3> = crew.iter().map(|c| pos(&app, c.1)).collect();
    for c in &crew {
        assert_eq!(stage(&app, c.1), Stage::Fishing);
    }
    for i in 0..at.len() {
        for j in (i + 1)..at.len() {
            assert!(
                flat(at[i], at[j]) >= APART_M - 0.1,
                "too close: {:.1}",
                flat(at[i], at[j])
            );
        }
    }
}
