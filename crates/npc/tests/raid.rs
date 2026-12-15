//! Wolves at the sheepfold (RPG wave 2, the opening's first beat): a pack raids a fold at
//! dawn. Unguarded, it circles, goes in, kills and drags a sheep out toward the woods while
//! the flock presses into the far corner. With the hand in the fold, one wolf feints at him
//! while the others go for the sheep, a wolf he corners drops low and lunges (a bite to
//! bandage), and when he has struck two of them the pack breaks off for the woods.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::raid::{Fold, Folded, RaidPhase, Raider};
use engine_npc::wildlife::{Animal, AnimalMind, AnimalState, Herd, Species};
use engine_npc::*;
use engine_world::locomotion::{LocomotionMode, LocomotionState};
use engine_world::physics::Collider;
use engine_world::{AnimalCall, DamageEvent, DamageKind, WorldPlugin};

#[derive(Resource, Default)]
struct Bitten(Vec<DamageEvent>);

fn log_damage(mut r: MessageReader<DamageEvent>, mut log: ResMut<Bitten>) {
    log.0.extend(r.read().cloned());
}

#[derive(Resource, Default)]
struct Calls(Vec<AnimalCall>);

fn log_calls(mut r: MessageReader<AnimalCall>, mut log: ResMut<Calls>) {
    log.0.extend(r.read().cloned());
}

fn app() -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((WorldPlugin, NpcPlugin));
    app.init_resource::<Bitten>();
    app.init_resource::<Calls>();
    app.add_systems(Last, (log_damage, log_calls));
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    app
}

fn solid(app: &mut App, min: DVec3, max: DVec3) {
    app.world.spawn((
        Transform::from_translation((min + max) * 0.5),
        Collider::cuboid(((max - min) * 0.5).as_vec3()),
    ));
}

/// A drystone fold 16 by 12 m (walls 1.1 m high) with a gate 2.4 m wide in its east wall,
/// ten sheep in it, and its entity.
fn fold(app: &mut App) -> (Entity, Vec<Entity>) {
    let (hx, hz, t, h) = (8.0, 6.0, 0.4, 1.1);
    let w = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
    solid(app, w(-hx, 0.0, -hz), w(hx, h, -hz + t));
    solid(app, w(-hx, 0.0, hz - t), w(hx, h, hz));
    solid(app, w(-hx, 0.0, -hz), w(-hx + t, h, hz));
    solid(app, w(hx - t, 0.0, -hz), w(hx, h, -1.2));
    solid(app, w(hx - t, 0.0, 1.2), w(hx, h, hz));
    let f = app
        .world
        .spawn((
            Transform::default(),
            Fold {
                half_extents: Vec2::new(hx as f32 - t as f32, hz as f32 - t as f32),
            },
        ))
        .id();
    let mut sheep = Vec::new();
    for k in 0..10 {
        let at = DVec3::new(
            -5.0 + (k % 5) as f64 * 2.5,
            0.0,
            -2.5 + (k / 5) as f64 * 4.0,
        );
        sheep.push(
            app.world
                .spawn((
                    Transform::from_translation(at),
                    Animal {
                        home: Some(DVec3::ZERO),
                        range: 4.0,
                        ..Animal::new(Species::Sheep)
                    },
                    Herd(5),
                    Folded(f),
                ))
                .id(),
        );
    }
    (f, sheep)
}

/// A pack of four coming down from the woods to the north-east.
fn pack(app: &mut App, f: Entity) -> Vec<Entity> {
    (0..4)
        .map(|k| {
            let at = DVec3::new(55.0 + k as f64 * 2.0, 0.0, -40.0 - k as f64 * 1.5);
            app.world
                .spawn((
                    Transform::from_translation(at),
                    Animal::new(Species::Wolf),
                    Herd(9),
                    Raider::new(f).toward(DVec3::new(90.0, 0.0, -70.0)),
                ))
                .id()
        })
        .collect()
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn phase(app: &App, e: Entity) -> RaidPhase {
    app.world.get::<Raider>(e).unwrap().phase
}

fn dead(app: &App, e: Entity) -> bool {
    app.world.get::<AnimalMind>(e).unwrap().state == AnimalState::Dead
}

#[test]
fn unguarded_the_pack_circles_goes_in_and_drags_a_sheep_to_the_woods() {
    let mut app = app();
    let (f, sheep) = fold(&mut app);
    let wolves = pack(&mut app, f);
    let mut circled = false;
    let mut struck_at = None;
    let mut bunched = 0.0f64;
    for k in 0..(150 * 60) {
        app.update();
        circled |= wolves.iter().any(|&w| phase(&app, w) == RaidPhase::Circle);
        if struck_at.is_none() && wolves.iter().any(|&w| phase(&app, w) == RaidPhase::Strike) {
            struck_at = Some(k);
            assert!(circled, "circled before going in");
        }
        // With wolves in among them, the living flock is pressed together.
        if struck_at.is_some_and(|s| k > s + 120 && k < s + 600) {
            let alive: Vec<DVec3> = sheep
                .iter()
                .filter(|&&s| !dead(&app, s))
                .map(|&s| pos(&app, s))
                .collect();
            let c = alive.iter().copied().sum::<DVec3>() / alive.len() as f64;
            let spread = alive.iter().map(|p| flat(*p, c)).sum::<f64>() / alive.len() as f64;
            bunched = bunched.max(4.0 - spread);
        }
        if k % 300 == 0 && std::env::var("TRACE").is_ok() {
            let ph: Vec<&str> = wolves.iter().map(|&w| phase(&app, w).name()).collect();
            let d: Vec<f64> = wolves
                .iter()
                .map(|&w| flat(pos(&app, w), DVec3::ZERO))
                .collect();
            eprintln!("{k}: {ph:?} {d:.0?}");
        }
        if wolves.iter().any(|&w| {
            app.world.get::<Raider>(w).unwrap().kills > 0 && phase(&app, w) == RaidPhase::Done
        }) {
            break;
        }
    }
    assert!(struck_at.is_some(), "the pack went in");
    let killed: Vec<Entity> = sheep.iter().copied().filter(|&s| dead(&app, s)).collect();
    assert!(!killed.is_empty(), "a sheep killed");
    assert!(killed.len() <= 4, "not the whole flock: {}", killed.len());
    let dragged = killed
        .iter()
        .map(|&s| flat(pos(&app, s), DVec3::ZERO))
        .fold(0.0, f64::max);
    assert!(dragged > 25.0, "dragged out toward the woods: {dragged:.1}");
    assert!(bunched > 0.5, "the flock pressed together: {bunched:.2}");
    // Heard: the flock bleating in fright, a wolf growling as it closes.
    let calls = &app.world.resource::<Calls>().0;
    let frantic = calls
        .iter()
        .filter(|c| c.species == "sheep" && c.call == "bleat" && c.urgency >= 0.8)
        .count();
    assert!(frantic >= 5, "frightened bleats: {frantic}");
    assert!(
        calls
            .iter()
            .any(|c| c.species == "wolf" && c.call == "growl"),
        "a growl"
    );
}

#[test]
fn with_the_hand_in_the_fold_one_feints_one_lunges_and_two_struck_break_the_pack() {
    let mut app = app();
    let (f, _sheep) = fold(&mut app);
    let wolves = pack(&mut app, f);
    let hand = app
        .world
        .spawn((
            Transform::from_translation(DVec3::new(2.0, 0.0, 0.0)),
            Faction::PLAYER,
            LocomotionState {
                mode: LocomotionMode::Idle,
                ..Default::default()
            },
        ))
        .id();
    let mut feints = 0;
    let mut feint_in = false;
    let mut crouched_before_bite = false;
    for k in 0..(120 * 60) {
        app.update();
        for &w in &wolves {
            let d = flat(pos(&app, w), pos(&app, hand));
            if phase(&app, w) == RaidPhase::Feint {
                if d < 5.0 && !feint_in {
                    feint_in = true;
                } else if d > 8.0 && feint_in {
                    feint_in = false;
                    feints += 1;
                }
            }
            if app
                .world
                .get::<Raider>(w)
                .unwrap()
                .crouching(app.world.get::<engine_npc::agent::NpcClock>(w).unwrap().now)
                && d < 3.0
            {
                crouched_before_bite = true;
            }
        }
        if k % 300 == 0 && std::env::var("TRACE").is_ok() {
            let ph: Vec<&str> = wolves.iter().map(|&w| phase(&app, w).name()).collect();
            let d: Vec<f64> = wolves
                .iter()
                .map(|&w| flat(pos(&app, w), pos(&app, hand)))
                .collect();
            eprintln!("{k}: {ph:?} {d:.0?}");
        }
        let bites = app
            .world
            .resource::<Bitten>()
            .0
            .iter()
            .filter(|d| d.target == hand)
            .count();
        if feints >= 2 && bites >= 1 || k > 110 * 60 {
            break;
        }
    }
    let bites: Vec<DamageEvent> = app
        .world
        .resource::<Bitten>()
        .0
        .iter()
        .filter(|d| d.target == hand)
        .cloned()
        .collect();
    assert!(feints >= 2, "a wolf feinted at him: {feints}");
    assert!(!bites.is_empty(), "a bite to bandage");
    assert!(crouched_before_bite, "it dropped low before it sprang");
    assert!(bites.iter().all(|b| (8.0..=10.0).contains(&b.amount)));
    // He strikes two of them with the pitchfork: the pack breaks off.
    for &w in &wolves[..2] {
        let at = pos(&app, w);
        app.world.write_message(DamageEvent {
            target: w,
            amount: 18.0,
            kind: DamageKind::Pierce,
            point: at,
            impulse: Vec3::ZERO,
            source: Some(hand),
        });
    }
    for k in 0..(30 * 60) {
        app.update();
        if k % 120 == 0 && std::env::var("TRACE").is_ok() {
            let ph: Vec<&str> = wolves.iter().map(|&w| phase(&app, w).name()).collect();
            let d: Vec<DVec3> = wolves.iter().map(|&w| pos(&app, w)).collect();
            eprintln!("after {k}: {ph:?} {d:.1?}");
        }
    }
    for &w in &wolves {
        let p = phase(&app, w);
        assert!(
            matches!(p, RaidPhase::Flee | RaidPhase::Done),
            "{p:?} at {:.0}",
            flat(pos(&app, w), DVec3::ZERO)
        );
        assert!(flat(pos(&app, w), DVec3::ZERO) > 40.0);
    }
}

#[test]
fn a_fear_cast_on_the_raiders_breaks_off_the_raid_for_the_woods() {
    let mut app = app();
    let (f, _sheep) = fold(&mut app);
    let wolves = pack(&mut app, f);
    // Let them come down to the fold and begin.
    let mut began = false;
    for _ in 0..(90 * 60) {
        app.update();
        if wolves
            .iter()
            .any(|&w| phase(&app, w) != RaidPhase::Approach)
        {
            began = true;
            break;
        }
    }
    assert!(began, "the raid begun");
    let near: Vec<f64> = wolves
        .iter()
        .map(|&w| flat(pos(&app, w), DVec3::ZERO))
        .collect();
    for &w in &wolves {
        app.world
            .resource_mut::<Messages<engine_world::MindEffect>>()
            .write(engine_world::MindEffect {
                target: w,
                kind: engine_world::MindKind::Fear,
                secs: 8.0,
                source: None,
            });
    }
    for _ in 0..60 {
        app.update();
    }
    for &w in &wolves {
        assert!(
            matches!(phase(&app, w), RaidPhase::Flee | RaidPhase::Done),
            "frightened off: {:?}",
            phase(&app, w)
        );
    }
    for _ in 0..(8 * 60) {
        app.update();
    }
    let far: Vec<f64> = wolves
        .iter()
        .map(|&w| flat(pos(&app, w), DVec3::ZERO))
        .collect();
    let gone = near.iter().zip(&far).filter(|(a, b)| *b > *a).count();
    assert!(gone >= 3, "off from the fold: {near:?} -> {far:?}");
}
