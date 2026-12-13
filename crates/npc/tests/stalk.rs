//! Wolves on the road at night (for the travel game's waylaid trip): a pack sent after a lone
//! traveller shadows them, rings them, goes in by turns from behind with the lunge's tell,
//! bites, and breaks off when two of it are hurt or when help comes.

use std::collections::HashSet;

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_npc::stalk::{StalkPhase, Stalker};
use engine_npc::wildlife::AnimalMind;
use engine_npc::*;
use engine_world::{
    DamageEvent, DamageKind, GameClock, LocomotionState, PersistentId, SimulationFocus, StoryEvent,
    WorldPlugin,
};
use serde_json::{Value, json};

#[derive(Resource, Default)]
struct Log {
    bites: Vec<DamageEvent>,
    told: Vec<StoryEvent>,
}

fn log(mut d: MessageReader<DamageEvent>, mut s: MessageReader<StoryEvent>, mut l: ResMut<Log>) {
    l.bites.extend(d.read().cloned());
    l.told.extend(s.read().cloned());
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
    app.init_resource::<Log>();
    app.add_systems(Last, log);
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    // Night on the road.
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(3, 23.0)
    });
    app
}

fn call(app: &mut App, name: &str, args: Value) -> Value {
    call_api(&mut app.world, name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn id(v: &Value) -> Entity {
    Entity::try_from_bits(v["id"].as_u64().unwrap()).unwrap()
}

fn traveller(app: &mut App, at: DVec3) -> Entity {
    let mut t = Transform::from_translation(at);
    t.look_to(Vec3::X, Vec3::Y);
    app.world
        .spawn((
            t,
            Faction::PLAYER,
            PersistentId(77),
            SimulationFocus::default(),
            LocomotionState::default(),
        ))
        .id()
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// The traveller a step along the road (+X) at `speed` (m/s), facing the way they go.
fn walk(app: &mut App, p: Entity, speed: f64) {
    let mut t = *app.world.get::<Transform>(p).unwrap();
    t.translation.x += speed / 60.0;
    t.look_to(Vec3::X, Vec3::Y);
    *app.world.get_mut::<Transform>(p).unwrap() = t;
}

fn phase(app: &App, w: Entity) -> StalkPhase {
    app.world
        .get::<Stalker>(w)
        .map_or(StalkPhase::Done, |s| s.phase)
}

fn now(app: &App, w: Entity) -> f64 {
    app.world.get::<engine_npc::agent::NpcClock>(w).unwrap().now
}

fn strike(app: &mut App, w: Entity, by: Entity) {
    let at = pos(app, w);
    app.world.write_message(DamageEvent {
        target: w,
        amount: 18.0,
        kind: DamageKind::Slash,
        point: at,
        impulse: Vec3::ZERO,
        source: Some(by),
    });
}

#[test]
fn waylaid_by_night_the_pack_rings_the_traveller_goes_in_by_turns_and_breaks_off_hurt() {
    let mut app = app();
    let me = traveller(&mut app, DVec3::ZERO);
    // As the travel game sends them: three, 22 m ahead on the road.
    let wolves: Vec<Entity> = (0..3)
        .map(|k| {
            id(&call(
                &mut app,
                "npc.spawn_animal",
                json!({"species": "wolf", "position": [22.0, 0.0, -1.5 + 1.5 * k as f64],
                       "herd": 801, "hunting": me.to_bits()}),
            ))
        })
        .collect();
    assert!(wolves.iter().all(|&w| phase(&app, w) == StalkPhase::Shadow));
    let mut ringed = false;
    let mut surrounded = false;
    let mut rushed = HashSet::new();
    let mut crouched = false;
    let mut two_at_once = false;
    let mut stopped = false;
    for k in 0..(90 * 60) {
        // Walking on until the pack closes, then standing.
        stopped |= wolves.iter().any(|&w| phase(&app, w) == StalkPhase::Circle);
        if !stopped {
            walk(&mut app, me, 1.3);
        }
        app.update();
        let at = pos(&app, me);
        let phases: Vec<StalkPhase> = wolves.iter().map(|&w| phase(&app, w)).collect();
        if phases.iter().all(|p| *p == StalkPhase::Circle) {
            ringed = true;
        }
        // Round them: no side of them open more than half the circle.
        if ringed && phases.contains(&StalkPhase::Circle) {
            let mut a: Vec<f64> = wolves
                .iter()
                .map(|&w| {
                    let d = pos(&app, w) - at;
                    d.z.atan2(d.x)
                })
                .collect();
            a.sort_by(f64::total_cmp);
            let gap = a
                .windows(2)
                .map(|p| p[1] - p[0])
                .chain([a[0] + std::f64::consts::TAU - a[a.len() - 1]])
                .fold(0.0, f64::max);
            let near = wolves.iter().all(|&w| flat(pos(&app, w), at) < 14.0);
            surrounded |= near && gap < std::f64::consts::PI * 1.1;
        }
        two_at_once |= phases.iter().filter(|p| **p == StalkPhase::Rush).count() > 1;
        for &w in &wolves {
            if phase(&app, w) == StalkPhase::Rush {
                rushed.insert(w);
            }
            let s = app.world.get::<Stalker>(w).unwrap();
            if s.crouching(now(&app, w)) && flat(pos(&app, w), at) < 3.5 {
                crouched = true;
            }
        }
        if k % 300 == 0 && std::env::var("TRACE").is_ok() {
            let d: Vec<f64> = wolves.iter().map(|&w| flat(pos(&app, w), at)).collect();
            let ph: Vec<&str> = phases.iter().map(|p| p.name()).collect();
            eprintln!("{k}: {ph:?} {d:.1?}");
        }
        let biters: HashSet<Entity> = app
            .world
            .resource::<Log>()
            .bites
            .iter()
            .filter(|b| b.target == me)
            .filter_map(|b| b.source)
            .collect();
        if biters.len() >= 2 {
            break;
        }
    }
    let log = app.world.resource::<Log>();
    let bites: Vec<&DamageEvent> = log.bites.iter().filter(|b| b.target == me).collect();
    let biters: HashSet<Entity> = bites.iter().filter_map(|b| b.source).collect();
    assert!(ringed, "the pack ringed them");
    assert!(surrounded, "round them on all sides");
    assert!(!two_at_once, "one at a time");
    assert!(rushed.len() >= 2, "by turns: {}", rushed.len());
    assert!(crouched, "the tell before the spring");
    assert!(biters.len() >= 2, "bitten by two of them: {}", bites.len());
    assert!(bites.iter().all(|b| (8.0..=10.0).contains(&b.amount)));
    assert!(
        log.told
            .iter()
            .any(|e| e.kind == "wolves_circle" && e.target == Some(me)),
        "told: the wolves close"
    );
    // Inspected, a wolf says what it is about.
    let v = call(&mut app, "npc.inspect", json!({"id": wolves[0].to_bits()}));
    assert!(v["stalk"].is_string(), "{v}");
    // They strike two of them: the whole pack breaks off for the woods.
    for &w in &wolves[..2] {
        strike(&mut app, w, me);
    }
    for k in 0..(30 * 60) {
        app.update();
        if k % 120 == 0 && std::env::var("TRACE").is_ok() {
            let at = pos(&app, me);
            let d: Vec<f64> = wolves.iter().map(|&w| flat(pos(&app, w), at)).collect();
            let ph: Vec<&str> = wolves.iter().map(|&w| phase(&app, w).name()).collect();
            let st: Vec<&str> = wolves
                .iter()
                .map(|&w| app.world.get::<AnimalMind>(w).unwrap().state.name())
                .collect();
            eprintln!("after {k}: {ph:?} {st:?} {d:.1?}");
        }
    }
    let at = pos(&app, me);
    for &w in &wolves {
        assert!(
            matches!(phase(&app, w), StalkPhase::Flee | StalkPhase::Done),
            "{:?}",
            phase(&app, w)
        );
        assert!(
            flat(pos(&app, w), at) > 50.0,
            "{:.0}",
            flat(pos(&app, w), at)
        );
    }
    let gone: Vec<&StoryEvent> = app
        .world
        .resource::<Log>()
        .told
        .iter()
        .filter(|e| e.kind == "wolves_gone")
        .collect();
    assert_eq!(gone.len(), 1, "told once");
    assert_eq!(gone[0].item, "hurt");
}

#[test]
fn ordered_after_them_a_pack_trails_from_behind_and_leaves_when_help_comes() {
    let mut app = app();
    let me = traveller(&mut app, DVec3::ZERO);
    // Plain wolves, 40 m back down the road, set on them with an order.
    let wolves: Vec<Entity> = (0..3)
        .map(|k| {
            id(&call(
                &mut app,
                "npc.spawn_animal",
                json!({"species": "wolf", "position": [-40.0, 0.0, -2.0 + 2.0 * k as f64], "herd": 802}),
            ))
        })
        .collect();
    let r = call(
        &mut app,
        "npc.order",
        json!({"ids": wolves.iter().map(|w| w.to_bits()).collect::<Vec<_>>(), "order": {"attack": me.to_bits()}}),
    );
    assert_eq!(r["ordered"], 3);
    // It trails them a while, behind and well back.
    let mut trailed = 0;
    for k in 0..(9 * 60) {
        walk(&mut app, me, 1.3);
        app.update();
        if k > 5 * 60 {
            let at = pos(&app, me);
            let behind = wolves.iter().all(|&w| {
                let p = pos(&app, w);
                p.x < at.x - 10.0 && flat(p, at) < 45.0
            });
            if behind && wolves.iter().all(|&w| phase(&app, w) == StalkPhase::Shadow) {
                trailed += 1;
            }
        }
    }
    assert!(trailed > 2 * 60, "trailing behind them: {trailed}");
    // Two people come down the road to them: the pack goes.
    let at = pos(&app, me);
    for k in 0..2 {
        app.world.spawn((
            Transform::from_translation(at + DVec3::new(6.0, 0.0, -1.0 + 2.0 * k as f64)),
            Faction(7),
            LocomotionState::default(),
        ));
    }
    for _ in 0..(40 * 60) {
        app.update();
    }
    for &w in &wolves {
        assert!(
            matches!(phase(&app, w), StalkPhase::Flee | StalkPhase::Done),
            "{:?}",
            phase(&app, w)
        );
        assert!(flat(pos(&app, w), at) > 50.0);
    }
    let gone: Vec<&StoryEvent> = app
        .world
        .resource::<Log>()
        .told
        .iter()
        .filter(|e| e.kind == "wolves_gone")
        .collect();
    assert_eq!(gone.len(), 1);
    assert_eq!(gone[0].item, "help");
    assert!(app.world.resource::<Log>().bites.is_empty(), "no bite");
    // Called off: an ordinary wolf again.
    call(
        &mut app,
        "npc.order",
        json!({"id": wolves[0].to_bits(), "order": "clear"}),
    );
    assert!(app.world.get::<Stalker>(wolves[0]).is_none());
}
