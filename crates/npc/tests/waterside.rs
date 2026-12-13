//! Life at the water's edge: free townsfolk go down to the water to fish or sit by it, and the
//! children skip stones (`engine_npc::waterside`).

mod town;

use std::sync::Arc;

use engine_core::prelude::*;
use engine_npc::days::{Activity, Block, Resident, ResidentState, Schedule};
use engine_npc::waterside::{APART_M, Pastime, Waterside};
use engine_world::animation::AnimationParams;
use engine_world::{
    GameClock, Ground, GroundQuery, GroundSample, SimulationFocus, Water, WaterQuery, WaterSample,
    WeatherState,
};
use town::{app, flat, pos, seconds, told};

/// A pond beyond x 8: its bed 1.2 m down, its surface level with the bank.
struct Pond;

impl GroundQuery for Pond {
    fn sample(&self, p: DVec3) -> Option<GroundSample> {
        Some(GroundSample {
            height: if p.x >= 8.0 { -1.2 } else { 0.0 },
            normal: Vec3::Y,
            surface: Default::default(),
        })
    }
}

impl WaterQuery for Pond {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        (p.x >= 8.0).then_some(WaterSample {
            surface_height: -0.05,
            depth: 1.15,
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

/// Fourteen with the day to themselves on the meadow by the pond, four of them children.
fn meadow() -> (App, Vec<Entity>, Vec<Entity>) {
    let mut app = app();
    app.insert_resource(Ground(Arc::new(Pond)));
    app.insert_resource(Water(Arc::new(Pond)));
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(1, 11.0)
    });
    app.world.resource_mut::<engine_npc::chat::Chats>().quiet = true;
    app.world.spawn((
        Transform::from_translation(DVec3::new(-90.0, 0.0, 0.0)),
        SimulationFocus::default(),
    ));
    let mut grown = Vec::new();
    let mut kids = Vec::new();
    for k in 0..14 {
        let child = k >= 10;
        let mut r = Resident::new(
            format!("npc.meadow{k}"),
            Schedule {
                blocks: vec![Block::new(0.0, 24.0, Activity::Wander)],
                week: 7,
            },
        );
        if child {
            r.groups.push("trade.child".into());
        }
        let at = DVec3::new(
            -12.0 + (k % 5) as f64 * 3.0,
            0.0,
            -12.0 + (k / 5) as f64 * 9.0,
        );
        let e = app
            .world
            .spawn((
                Transform::from_translation(at),
                r,
                AnimationParams::default(),
            ))
            .id();
        if child { kids.push(e) } else { grown.push(e) }
    }
    (app, grown, kids)
}

fn param(app: &App, e: Entity, name: &str) -> f32 {
    app.world.get::<AnimationParams>(e).unwrap().get(name)
}

#[test]
fn free_folk_go_down_to_the_pond_to_fish_and_sit_and_the_children_skip_stones() {
    let (mut app, grown, kids) = meadow();
    seconds(&mut app, 40.0);
    let all: Vec<Entity> = grown.iter().chain(&kids).copied().collect();
    let at_water: Vec<Entity> = all
        .iter()
        .copied()
        .filter(|&e| app.world.resource::<Waterside>().of(e).is_some())
        .collect();
    eprintln!("{} of {} at the water", at_water.len(), all.len());
    assert!(at_water.len() >= 4, "some went down to the water");
    assert!(at_water.len() < all.len(), "not everyone, every day");
    assert!(
        at_water.iter().any(|e| kids.contains(e)),
        "a child left the game for the water"
    );
    // At the edge, facing out over it, spread along the bank.
    let mut places = Vec::new();
    for &e in &at_water {
        let p = pos(&app, e);
        let st = app.world.get::<ResidentState>(e).unwrap();
        assert_eq!(st.activity, Activity::Waterside);
        assert!(p.x > 6.5 && p.x < 8.0, "on the bank: {p:.1}");
        let face = (app.world.get::<Transform>(e).unwrap().rotation * Vec3::NEG_Z).as_dvec3();
        assert!(face.x > 0.7, "facing the water: {face:.2}");
        let s = app.world.resource::<Waterside>().of(e).unwrap().clone();
        let param_on = param(&app, e, s.pastime.param());
        assert_eq!(param_on, 1.0, "at its pastime ({:?})", s.pastime);
        if kids.contains(&e) {
            assert_eq!(s.pastime, Pastime::Skip, "children skip stones");
        } else {
            assert_ne!(s.pastime, Pastime::Skip);
        }
        places.push(p);
    }
    for i in 0..places.len() {
        for j in (i + 1)..places.len() {
            assert!(
                flat(places[i], places[j]) >= APART_M - 0.3,
                "too close: {:.1}",
                flat(places[i], places[j])
            );
        }
    }
    // A few minutes on: bites, a fish or two, stones skipped.
    seconds(&mut app, 180.0);
    let fishing = at_water.iter().any(|&e| {
        app.world.resource::<Waterside>().of(e).map(|s| s.pastime) == Some(Pastime::Fish)
    });
    if fishing {
        assert!(!told(&app, "catch").is_empty(), "never a fish");
    }
    {
        let skips = told(&app, "skip");
        assert!(skips.len() >= 10, "stones skipped: {}", skips.len());
        assert!(skips.iter().all(|s| (1.0..=7.0).contains(&s.amount)));
    }
}

#[test]
fn rain_sends_them_away_from_the_water() {
    let (mut app, grown, kids) = meadow();
    seconds(&mut app, 40.0);
    let all: Vec<Entity> = grown.iter().chain(&kids).copied().collect();
    let were: Vec<Entity> = all
        .iter()
        .copied()
        .filter(|&e| app.world.resource::<Waterside>().of(e).is_some())
        .collect();
    assert!(!were.is_empty());
    app.world.resource_mut::<WeatherState>().precipitation_mm_h = 6.0;
    seconds(&mut app, 3.0);
    assert!(app.world.resource::<Waterside>().spells.is_empty());
    for &e in &were {
        assert_ne!(
            app.world.get::<ResidentState>(e).unwrap().activity,
            Activity::Waterside
        );
        for p in ["fish", "sit_edge", "skip"] {
            assert_eq!(param(&app, e, p), 0.0, "still at it in the rain");
        }
    }
}
