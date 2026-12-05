//! The bear in its den and the guard dogs (RPG wave 2): a bear woken near its den stands up,
//! warns, and lets someone who backs away go; someone who comes on gets a bluff that stops
//! short, then the real charge, which ends once they keep still. A guard dog barks at a
//! stranger from a few meters off (a noise its people hear), goes for one at its post, and
//! runs when badly hurt.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::den::{DenMood, Denned};
use engine_npc::guard::{DogMood, GuardDog};
use engine_npc::wildlife::{Animal, Species};
use engine_npc::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::locomotion::{LocomotionMode, LocomotionState};
use engine_world::{AnimalCall, DamageEvent, DamageKind, NoiseEvent, WorldPlugin};

#[derive(Resource, Default)]
struct Log {
    hurt: Vec<DamageEvent>,
    noise: Vec<NoiseEvent>,
    anim: Vec<AnimationTrigger>,
    calls: Vec<AnimalCall>,
}

fn log(
    mut d: MessageReader<DamageEvent>,
    mut n: MessageReader<NoiseEvent>,
    mut a: MessageReader<AnimationTrigger>,
    mut c: MessageReader<AnimalCall>,
    mut log: ResMut<Log>,
) {
    log.calls.extend(c.read().cloned());
    log.hurt.extend(d.read().cloned());
    log.noise.extend(n.read().copied());
    log.anim.extend(a.read().cloned());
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
    app
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

/// Someone the test walks by hand.
fn person(app: &mut App, at: DVec3) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at),
            Faction::PLAYER,
            LocomotionState {
                mode: LocomotionMode::Idle,
                ..Default::default()
            },
        ))
        .id()
}

/// Moves them `speed` m/s toward `to` this tick (Idle once there).
fn walk(app: &mut App, who: Entity, to: DVec3, speed: f64, mode: LocomotionMode) -> bool {
    let at = pos(app, who);
    let d = flat(to, at);
    let arrived = d < 0.05;
    let next = if arrived {
        at
    } else {
        at + (to - at).with_y(0.0) / d * (speed / 60.0).min(d)
    };
    app.world.get_mut::<Transform>(who).unwrap().translation = next;
    app.world.get_mut::<LocomotionState>(who).unwrap().mode =
        if arrived { LocomotionMode::Idle } else { mode };
    arrived
}

fn den_mood(app: &App, bear: Entity) -> DenMood {
    app.world.get::<Denned>(bear).unwrap().mood
}

/// A bear asleep on its bed at the origin, its den opening 5 m south.
fn bear(app: &mut App) -> Entity {
    app.world
        .spawn((
            Transform::default(),
            Animal::new(Species::Bear),
            Denned::new(DVec3::ZERO, DVec3::new(0.0, 0.0, 5.0)),
        ))
        .id()
}

fn hurt_of(app: &App, e: Entity) -> Vec<f32> {
    app.world
        .resource::<Log>()
        .hurt
        .iter()
        .filter(|d| d.target == e)
        .map(|d| d.amount)
        .collect()
}

fn trace(app: &App, k: usize, what: &str) {
    if k.is_multiple_of(60) && std::env::var("TRACE").is_ok() {
        eprintln!("{k}: {what}");
    }
    let _ = app;
}

#[test]
fn a_woken_bear_stands_warns_and_lets_someone_who_backs_away_go() {
    let mut app = app();
    let b = bear(&mut app);
    let p = person(&mut app, DVec3::new(0.0, 0.0, 45.0));
    let mut seen = Vec::new();
    let mut stood = false;
    // Up the path to 13 m from the den's mouth, then stands and looks.
    for k in 0..(40 * 60) {
        walk(
            &mut app,
            p,
            DVec3::new(0.0, 0.0, 18.0),
            1.4,
            LocomotionMode::Walk,
        );
        app.update();
        let m = den_mood(&app, b);
        if seen.last() != Some(&m) {
            seen.push(m);
        }
        stood |= m == DenMood::Roused
            && app
                .world
                .get::<AnimationParams>(b)
                .is_some_and(|a| a.get("stand") > 0.5);
        trace(
            &app,
            k,
            &format!("{m:?} {:.1}", flat(pos(&app, b), pos(&app, p))),
        );
        if m == DenMood::Warning && k > 0 && now_since(&app, b) > 4.0 {
            break;
        }
    }
    assert!(seen.contains(&DenMood::Roused), "woken: {seen:?}");
    assert!(stood, "stood up to see");
    assert!(seen.contains(&DenMood::Warning), "warned: {seen:?}");
    let log = app.world.resource::<Log>();
    let huffs = log
        .anim
        .iter()
        .filter(|a| a.entity == b && matches!(a.name.as_str(), "huff" | "ground_slap"))
        .count();
    assert!(huffs >= 2, "huffed: {huffs}");
    assert!(
        log.noise.iter().any(|n| n.source == Some(b)),
        "the huff is heard"
    );
    assert!(
        log.calls
            .iter()
            .any(|c| c.entity == b && c.species == "bear" && c.call == "huff"),
        "and voiced"
    );
    // Backs away slowly: let go, and the bear goes back to bed.
    for k in 0..(60 * 60) {
        walk(
            &mut app,
            p,
            DVec3::new(0.0, 0.0, 60.0),
            1.0,
            LocomotionMode::Walk,
        );
        app.update();
        trace(&app, k, &format!("{:?}", den_mood(&app, b)));
        if den_mood(&app, b) == DenMood::Asleep {
            break;
        }
    }
    let d = app.world.get::<Denned>(b).unwrap();
    assert_eq!(d.mood, DenMood::Asleep);
    assert_eq!(d.bluffs, 0, "no bluff at someone backing off");
    assert!(flat(pos(&app, b), DVec3::ZERO) < 1.0, "back on its bed");
    assert!(hurt_of(&app, p).is_empty());
}

fn now_since(app: &App, e: Entity) -> f64 {
    let now = app.world.get::<agent::NpcClock>(e).unwrap().now;
    now - app.world.get::<Denned>(e).unwrap().since
}

#[test]
fn come_on_and_it_bluffs_short_come_on_again_and_it_charges_until_you_keep_still() {
    let mut app = app();
    let b = bear(&mut app);
    let p = person(&mut app, DVec3::new(0.0, 0.0, 40.0));
    let mut bluff_min = f64::MAX;
    let mut bluffed = false;
    // Walks straight on toward the den until the bear bluffs, then stands.
    for k in 0..(60 * 60) {
        let m = den_mood(&app, b);
        if !bluffed {
            walk(
                &mut app,
                p,
                DVec3::new(0.0, 0.0, 2.0),
                1.4,
                LocomotionMode::Walk,
            );
        } else {
            let here = pos(&app, p);
            walk(&mut app, p, here, 0.0, LocomotionMode::Idle);
        }
        app.update();
        let d = flat(pos(&app, b), pos(&app, p));
        if m == DenMood::Bluff {
            bluffed = true;
            bluff_min = bluff_min.min(d);
        }
        trace(&app, k, &format!("{m:?} {d:.1}"));
        if bluffed && den_mood(&app, b) == DenMood::Warning {
            break;
        }
    }
    assert!(bluffed, "a bluff charge");
    assert!(bluff_min > 2.5, "the bluff stopped short: {bluff_min:.1} m");
    assert!(hurt_of(&app, p).is_empty(), "a bluff lands nothing");
    // Comes on again: the real charge. Struck, they lie still, and it leaves them.
    let mut charged_at = None;
    for k in 0..(40 * 60) {
        let m = den_mood(&app, b);
        if m == DenMood::Charge && charged_at.is_none() {
            charged_at = Some(k);
        }
        if charged_at.is_none() {
            let to = pos(&app, b);
            walk(&mut app, p, to, 1.4, LocomotionMode::Walk);
        } else if hurt_of(&app, p).is_empty() {
            walk(
                &mut app,
                p,
                DVec3::new(0.0, 0.0, 60.0),
                1.4,
                LocomotionMode::Walk,
            );
        } else {
            let here = pos(&app, p);
            walk(&mut app, p, here, 0.0, LocomotionMode::Idle);
        }
        app.update();
        trace(
            &app,
            k,
            &format!("{m:?} {:.1}", flat(pos(&app, b), pos(&app, p))),
        );
        if charged_at.is_some() && matches!(den_mood(&app, b), DenMood::Return | DenMood::Asleep) {
            break;
        }
    }
    assert!(charged_at.is_some(), "the real charge");
    let blows = hurt_of(&app, p);
    assert!(!blows.is_empty(), "a blow landed");
    assert!(blows.len() <= 3, "a short attack: {} blows", blows.len());
    assert!(blows.iter().all(|&a| a == engine_npc::den::BLOW));
    assert!(
        matches!(den_mood(&app, b), DenMood::Return | DenMood::Asleep),
        "it left them: {:?}",
        den_mood(&app, b)
    );
    for _ in 0..(20 * 60) {
        app.update();
    }
    assert_eq!(
        hurt_of(&app, p).len(),
        blows.len(),
        "no more blows once still"
    );
    assert!(flat(pos(&app, b), DVec3::ZERO) < 6.0, "back at its den");
}

#[test]
fn struck_the_bear_charges_whoever_did_it() {
    let mut app = app();
    let b = bear(&mut app);
    let p = person(&mut app, DVec3::new(0.0, 0.0, 20.0));
    for _ in 0..30 {
        app.update();
    }
    app.world.write_message(DamageEvent {
        target: b,
        amount: 20.0,
        kind: DamageKind::Pierce,
        point: DVec3::Y,
        impulse: Vec3::ZERO,
        source: Some(p),
    });
    let mut charged = false;
    for _ in 0..(10 * 60) {
        app.update();
        charged |= den_mood(&app, b) == DenMood::Charge;
        if !hurt_of(&app, p).is_empty() {
            break;
        }
    }
    assert!(charged, "charged at once");
    assert!(!hurt_of(&app, p).is_empty(), "and reached them");
}

/// A gang's dog at its post at the origin.
fn dog(app: &mut App) -> Entity {
    app.world
        .spawn((
            Transform::default(),
            Animal::new(Species::Dog),
            GuardDog::new(DVec3::ZERO, Faction::ENEMY),
        ))
        .id()
}

#[test]
fn a_guard_dog_barks_from_a_stand_off_goes_for_one_at_its_post_and_runs_when_hurt() {
    let mut app = app();
    let g = dog(&mut app);
    let p = person(&mut app, DVec3::new(60.0, 0.0, 0.0));
    // Walking in to 22 m: barked at, from a few meters off.
    let mut gap = f64::MAX;
    for k in 0..(40 * 60) {
        let there = walk(
            &mut app,
            p,
            DVec3::new(22.0, 0.0, 0.0),
            1.4,
            LocomotionMode::Walk,
        );
        app.update();
        let m = app.world.get::<GuardDog>(g).unwrap().mood;
        trace(
            &app,
            k,
            &format!(
                "{m:?} {:.1} dog {:.1?} p {:.1?}",
                flat(pos(&app, g), pos(&app, p)),
                pos(&app, g),
                pos(&app, p)
            ),
        );
        if there && m == DogMood::Bark {
            gap = gap.min(flat(pos(&app, g), pos(&app, p)));
        }
    }
    let gd = app.world.get::<GuardDog>(g).unwrap().clone();
    assert_eq!(gd.mood, DogMood::Bark);
    assert!(gd.barks >= 10, "barked: {}", gd.barks);
    let log = app.world.resource::<Log>();
    let barks = log
        .noise
        .iter()
        .filter(|n| n.source == Some(g) && n.radius >= 60.0)
        .count();
    assert!(barks >= 10, "its people hear it: {barks}");
    assert!(log.anim.iter().any(|a| a.entity == g && a.name == "bark"));
    let voiced = log
        .calls
        .iter()
        .filter(|c| c.entity == g && c.species == "dog" && c.call == "bark")
        .count();
    assert!(voiced >= 10, "barks voiced: {voiced}");
    assert!(gap > 4.5 && gap < 9.0, "it stood off: {gap:.1} m");
    assert!(flat(pos(&app, g), DVec3::ZERO) < 25.5, "on its leash");
    assert!(hurt_of(&app, p).is_empty());
    // Comes up to its post: it goes for them.
    for _ in 0..(15 * 60) {
        walk(
            &mut app,
            p,
            DVec3::new(3.0, 0.0, 0.0),
            1.4,
            LocomotionMode::Walk,
        );
        app.update();
        if !hurt_of(&app, p).is_empty() {
            break;
        }
    }
    assert_eq!(app.world.get::<GuardDog>(g).unwrap().mood, DogMood::Attack);
    let bites = hurt_of(&app, p);
    assert!(!bites.is_empty(), "bitten");
    assert!(bites.iter().all(|&a| a == engine_npc::guard::BITE));
    // Badly hurt, it runs.
    let at = pos(&app, g);
    app.world.write_message(DamageEvent {
        target: g,
        amount: 35.0,
        kind: DamageKind::Blunt,
        point: at,
        impulse: Vec3::ZERO,
        source: Some(p),
    });
    for _ in 0..(4 * 60) {
        app.update();
    }
    assert_eq!(app.world.get::<GuardDog>(g).unwrap().mood, DogMood::Flee);
    assert!(
        app.world
            .resource::<Log>()
            .calls
            .iter()
            .any(|c| c.entity == g && c.call == "yelp"),
        "it yelped"
    );
    assert!(
        flat(pos(&app, g), pos(&app, p)) > 6.0,
        "away from them: {:.1}",
        flat(pos(&app, g), pos(&app, p))
    );
}
