//! Companions (G10): one travels with the player, keeps out of the way, keeps up, waits when
//! told, fights the player's foes, keeps still and unseen while the player sneaks, and leaves
//! when pushed too far.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_npc::companion::{Companion, CompanionCommand};
use engine_npc::*;
use engine_world::{
    LocomotionMode, LocomotionState, MoveIntent, PersistentId, SimulationFocus, StoryEvent,
    WorldPlugin,
};
use serde_json::{Value, json};

fn app() -> App {
    let mut app = App::new();
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((WorldPlugin, NpcPlugin));
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    app
}

fn call(app: &mut App, name: &str, args: Value) -> Value {
    call_api(&mut app.world, name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn id(v: &Value) -> Entity {
    Entity::try_from_bits(v["id"].as_u64().unwrap()).unwrap()
}

/// The player: a focus with a persistent id, on the player's side.
fn player(app: &mut App, at: DVec3) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at),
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

/// Walk the player a step toward `to` at `speed` (m/s), facing the way it goes.
fn walk(app: &mut App, p: Entity, to: DVec3, speed: f64) {
    let at = pos(app, p);
    let d = DVec3::new(to.x - at.x, 0.0, to.z - at.z);
    let step = speed / 60.0;
    let mut t = *app.world.get::<Transform>(p).unwrap();
    if d.length() > step {
        t.translation = at + d.normalize() * step;
        t.look_to(d.normalize().as_vec3(), Vec3::Y);
    } else {
        t.translation = DVec3::new(to.x, at.y, to.z);
    }
    *app.world.get_mut::<Transform>(p).unwrap() = t;
}

fn companion(app: &mut App, at: [f64; 3]) -> Entity {
    let c = id(&call(
        app,
        "npc.spawn",
        json!({"position": at, "faction": 7, "weapon": "sword", "skills": "veteran", "name": "Brannoc"}),
    ));
    let r = call(app, "npc.companion", json!({"who": "Brannoc"}));
    assert_eq!(r["command"], "follow");
    c
}

#[test]
fn it_walks_behind_out_of_the_way_and_keeps_up() {
    let mut app = app();
    let p = player(&mut app, DVec3::ZERO);
    let c = companion(&mut app, [3.0, 0.0, 3.0]);
    app.update_n(30);
    assert_eq!(
        app.world.get::<Faction>(c),
        Some(&Faction::PLAYER),
        "it joins its leader's side"
    );
    // Walk 40 m north (−z), then turn round and walk back 20 m.
    let mut worst = 0.0f64;
    let mut ahead = 0;
    for k in 0..(60 * 45) {
        let goal = if k < 60 * 30 {
            DVec3::new(0.0, 0.0, -40.0)
        } else {
            DVec3::new(0.0, 0.0, -20.0)
        };
        walk(&mut app, p, goal, 1.4);
        app.update();
        let (pp, cp) = (pos(&app, p), pos(&app, c));
        if k > 60 * 4 && k < 60 * 30 {
            worst = worst.max(flat(pp, cp));
            // Never in front of a player walking on.
            if cp.z < pp.z - 0.5 && flat(pp, cp) < 3.0 {
                ahead += 1;
            }
        }
    }
    assert!(worst < 5.5, "kept up: at most {worst:.1} m off");
    assert!(ahead < 30, "in the way for {ahead} steps");
    // After the turn it is behind again (south of a player going south: z bigger).
    let (pp, cp) = (pos(&app, p), pos(&app, c));
    assert!(flat(pp, cp) < 4.5, "{pp} {cp}");

    // A player who goes far off (a fast horse, a door) and looks away: it is brought up
    // behind, out of sight.
    let mut t = *app.world.get::<Transform>(p).unwrap();
    t.translation = DVec3::new(0.0, 0.0, -90.0);
    t.look_to(Vec3::NEG_Z, Vec3::Y);
    *app.world.get_mut::<Transform>(p).unwrap() = t;
    app.update_n(10);
    let (pp, cp) = (pos(&app, p), pos(&app, c));
    assert!(flat(pp, cp) < 6.0, "brought up: {pp} {cp}");
    assert!(cp.z > pp.z, "behind the player, not in front: {pp} {cp}");
}

#[test]
fn told_to_wait_it_stays_then_comes_on_follow() {
    let mut app = app();
    let p = player(&mut app, DVec3::ZERO);
    let c = companion(&mut app, [2.0, 0.0, 2.0]);
    app.update_n(60);
    let r = call(
        &mut app,
        "npc.companion",
        json!({"who": "Brannoc", "command": "wait"}),
    );
    assert!(r["command"]["wait"].is_array(), "{r}");
    let here = pos(&app, c);
    for _ in 0..(60 * 12) {
        walk(&mut app, p, DVec3::new(20.0, 0.0, 0.0), 1.6);
        app.update();
    }
    assert!(flat(pos(&app, c), here) < 1.5, "it waited");
    let said: Vec<_> = app
        .world
        .resource::<bark::Barks>()
        .said
        .iter()
        .filter(|b| b.speaker == c)
        .map(|b| b.line.name())
        .collect();
    assert!(said.contains(&"wait_here"), "{said:?}");
    call(
        &mut app,
        "npc.companion",
        json!({"who": "Brannoc", "command": "follow"}),
    );
    app.update_n(60 * 10);
    assert!(flat(pos(&app, c), pos(&app, p)) < 4.0, "and came");
}

#[test]
fn it_fights_the_players_foes_and_goes_for_the_one_it_is_sent_at() {
    let mut app = app();
    let _p = player(&mut app, DVec3::ZERO);
    let c = companion(&mut app, [2.0, 0.0, 2.0]);
    app.update_n(30);
    let a = id(&call(
        &mut app,
        "npc.spawn",
        json!({"position": [0, 0, -12], "faction": "enemy", "weapon": "sword", "face": [0, 0, 0]}),
    ));
    let b = id(&call(
        &mut app,
        "npc.spawn",
        json!({"position": [6, 0, -14], "faction": "enemy", "weapon": "sword", "face": [0, 0, 0]}),
    ));
    app.update_n(60 * 3);
    let target = app.world.get::<NpcBrain>(c).unwrap().target;
    assert!(
        target == Some(a) || target == Some(b),
        "it fights: {target:?}"
    );
    call(
        &mut app,
        "npc.companion",
        json!({"who": "Brannoc", "command": "attack", "target": b.to_bits()}),
    );
    app.update_n(30);
    assert_eq!(app.world.get::<NpcBrain>(c).unwrap().target, Some(b));
    // Once that one is down it follows again.
    call(&mut app, "npc.kill", json!({"id": b.to_bits()}));
    app.update_n(30);
    assert_eq!(
        app.world.get::<Companion>(c).unwrap().command,
        CompanionCommand::Follow
    );
}

#[test]
fn while_the_player_sneaks_it_crouches_and_goes_unseen() {
    let mut app = app();
    let p = player(&mut app, DVec3::ZERO);
    let c = companion(&mut app, [2.0, 0.0, 2.0]);
    app.update_n(60);
    app.world.get_mut::<LocomotionState>(p).unwrap().mode = LocomotionMode::Crouch;
    app.update_n(5);
    // A sentry looking straight at them from 16 m, in the open, by day.
    let sentry = id(&call(
        &mut app,
        "npc.spawn",
        json!({"position": [2, 0, -14], "faction": "enemy", "weapon": "sword", "face": [2, 0, 10]}),
    ));
    // The player keeps out of its sight (no `Faction` while hidden, for the test).
    app.world.entity_mut(p).remove::<Faction>();
    app.update_n(60 * 4);
    let knows = |app: &App| {
        app.world
            .get::<NpcMemory>(sentry)
            .unwrap()
            .known
            .iter()
            .any(|k| k.entity == c)
    };
    assert!(!knows(&app), "the sentry never saw the companion");
    assert!(
        app.world.get::<MoveIntent>(c).unwrap().crouch,
        "it crouches"
    );
    // Standing up again, it is a person to be seen like any other.
    app.world.get_mut::<LocomotionState>(p).unwrap().mode = LocomotionMode::Walk;
    app.update_n(60 * 3);
    assert!(knows(&app), "seen once it stands");
}

#[test]
fn pushed_too_far_it_warns_then_leaves_and_goes_back_to_its_own_side() {
    let mut app = app();
    let _p = player(&mut app, DVec3::ZERO);
    let c = companion(&mut app, [2.0, 0.0, 2.0]);
    app.update_n(10);
    let r = call(
        &mut app,
        "npc.approve",
        json!({"who": "Brannoc", "delta": -25}),
    );
    assert_eq!(r["said"], "companion_warns");
    let r = call(
        &mut app,
        "npc.approve",
        json!({"who": "Brannoc", "delta": -30}),
    );
    assert_eq!(r["said"], "companion_leaves");
    let kinds: Vec<String> = app
        .world
        .resource_mut::<Messages<StoryEvent>>()
        .drain()
        .map(|e| e.kind)
        .collect();
    assert!(kinds.iter().any(|k| k == "companion_leaves"), "{kinds:?}");
    app.update_n(10);
    assert_eq!(app.world.get::<Faction>(c), Some(&Faction(7)));
    assert_eq!(
        app.world.get::<Companion>(c).unwrap().command,
        CompanionCommand::Gone
    );
}

#[test]
fn an_essential_companion_is_knocked_out_not_killed_and_gets_up_after_the_fight() {
    let mut app = app();
    let _p = player(&mut app, DVec3::ZERO);
    let c = companion(&mut app, [2.0, 0.0, 2.0]);
    let r = call(
        &mut app,
        "npc.companion",
        json!({"who": "Brannoc", "essential": true}),
    );
    assert_eq!(r["essential"], true);
    app.update_n(30);
    let foe = id(&call(
        &mut app,
        "npc.spawn",
        json!({"position": [0, 0, -12], "faction": "enemy", "weapon": "sword", "face": [0, 0, 0]}),
    ));
    app.update_n(60 * 2);
    // Struck down: down, but no death for the story, only `companion_down`.
    call(&mut app, "npc.kill", json!({"id": c.to_bits()}));
    app.update();
    let died: Vec<Entity> = app
        .world
        .resource_mut::<Messages<engine_world::Died>>()
        .drain()
        .map(|d| d.entity)
        .collect();
    assert!(!died.contains(&c), "it did not die");
    let kinds = |app: &mut App| -> Vec<String> {
        app.world
            .resource_mut::<Messages<StoryEvent>>()
            .drain()
            .filter(|e| e.actor == Some(c))
            .map(|e| e.kind)
            .collect()
    };
    let mut said = Vec::new();
    for _ in 0..5 {
        app.update();
        said.extend(kinds(&mut app));
    }
    assert!(app.world.get::<NpcVitals>(c).unwrap().downed, "it is down");
    assert!(said.iter().any(|k| k == "companion_down"), "{said:?}");
    // While the foe near it still fights, it stays down.
    app.update_n(60 * 12);
    if app.world.get::<NpcBrain>(foe).unwrap().target.is_some() {
        assert!(
            app.world.get::<NpcVitals>(c).unwrap().downed,
            "not up in the middle of the fight"
        );
    }
    // The fight over, it gets up with a third of its health and comes on again.
    call(&mut app, "npc.kill", json!({"id": foe.to_bits()}));
    let mut up = false;
    said.clear();
    for _ in 0..(60 * 15) {
        app.update();
        said.extend(kinds(&mut app));
        if !app.world.get::<NpcVitals>(c).unwrap().downed {
            up = true;
            break;
        }
    }
    assert!(up, "it got up after the fight");
    for _ in 0..3 {
        app.update();
        said.extend(kinds(&mut app));
    }
    assert!(said.iter().any(|k| k == "companion_up"), "{said:?}");
    let v = app.world.get::<NpcVitals>(c).unwrap();
    let share = v.health / v.max_health;
    assert!(
        (0.3..0.4).contains(&share),
        "a third of its health: {share}"
    );
    assert_eq!(
        app.world.get::<Companion>(c).unwrap().command,
        CompanionCommand::Follow
    );
    // Not essential: it dies like anyone.
    call(
        &mut app,
        "npc.companion",
        json!({"who": "Brannoc", "essential": false}),
    );
    app.update_n(60);
    call(&mut app, "npc.kill", json!({"id": c.to_bits()}));
    app.update();
    let died: Vec<Entity> = app
        .world
        .resource_mut::<Messages<engine_world::Died>>()
        .drain()
        .map(|d| d.entity)
        .collect();
    assert!(died.contains(&c), "a companion that isn't essential dies");
}

#[test]
fn a_fallen_companion_held_down_by_the_game_stays_down_till_it_is_got_up() {
    let mut app = app();
    let _p = player(&mut app, DVec3::ZERO);
    let c = companion(&mut app, [2.0, 0.0, 2.0]);
    call(
        &mut app,
        "npc.companion",
        json!({"who": "Brannoc", "essential": true}),
    );
    app.update_n(30);
    call(&mut app, "npc.kill", json!({"id": c.to_bits()}));
    app.update_n(5);
    assert!(app.world.get::<NpcVitals>(c).unwrap().downed);
    // The hero kneels by it to bind the wound: no getting up on its own, however long.
    let r = call(&mut app, "npc.hold_down", json!({"who": "Brannoc"}));
    assert_eq!(r["held"], true);
    app.update_n(60 * 30);
    assert!(
        app.world.get::<NpcVitals>(c).unwrap().downed,
        "got up while it was being seen to"
    );
    // Bound: up at once with what the game gives it, and the story told.
    let r = call(
        &mut app,
        "npc.revive",
        json!({"who": "Brannoc", "health": 0.6}),
    );
    assert_eq!(r["revived"], true);
    let v = app.world.get::<NpcVitals>(c).unwrap();
    assert!(!v.downed);
    assert!((v.health / v.max_health - 0.6).abs() < 0.01);
    assert!(app.world.get::<combat::HeldDown>(c).is_none());
    assert!(app.world.get::<combat::Downed>(c).is_none());
    let mut said = Vec::new();
    for _ in 0..3 {
        app.update();
        said.extend(
            app.world
                .resource_mut::<Messages<StoryEvent>>()
                .drain()
                .filter(|e| e.actor == Some(c))
                .map(|e| e.kind),
        );
    }
    assert!(said.iter().any(|k| k == "companion_up"), "{said:?}");
    // Up already: nothing to revive.
    let err = call_api(&mut app.world, "npc.revive", json!({"who": "Brannoc"}));
    assert!(err.is_err());
}
