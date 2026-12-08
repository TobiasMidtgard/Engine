//! Scavengers and mobbing: ravens and vultures come down to a carcass (seeing it, or each other
//! over it), circle, land a few meters off and hop in to feed, and wait round the edge while a
//! wolf is at it; a rook flock mobs a fox that comes by, calling, and settles again after; an
//! eagle mobbed by crows moves on.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::wildlife::{
    Animal, AnimalMind, AnimalState, BirdFlight, Herd, Species, WildlifeSettings,
};
use engine_npc::*;
use engine_world::{AnimalCall, DamageEvent, DamageKind, WorldPlugin};

fn app() -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((WorldPlugin, NpcPlugin));
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    // The dead stay dead.
    app.world.resource_mut::<WildlifeSettings>().respawn_secs = 0.0;
    app
}

fn animal(app: &mut App, a: Animal, at: DVec3, herd: u32) -> Entity {
    app.world
        .spawn((Transform::from_translation(at), a, Herd(herd)))
        .id()
}

fn bird(app: &mut App, breed: &str, scale: f32, soars: bool, at: DVec3, herd: u32) -> Entity {
    animal(
        app,
        Animal {
            breed: Some(breed.into()),
            scale,
            soars,
            ..Animal::new(Species::Bird)
        },
        at,
        herd,
    )
}

fn kill(app: &mut App, who: Entity) {
    app.world.write_message(DamageEvent {
        target: who,
        amount: 10_000.0,
        kind: DamageKind::Slash,
        point: DVec3::Y,
        impulse: Vec3::X,
        source: None,
    });
    app.update();
    assert_eq!(state(app, who), AnimalState::Dead);
}

fn state(app: &App, e: Entity) -> AnimalState {
    app.world.get::<AnimalMind>(e).unwrap().state
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn flat(d: DVec3) -> f64 {
    DVec2::new(d.x, d.z).length()
}

#[test]
fn ravens_and_vultures_come_down_to_a_carcass_and_feed() {
    let mut a = app();
    let deer = animal(&mut a, Animal::new(Species::Deer), DVec3::ZERO, 1);
    a.update_n(30);
    kill(&mut a, deer);
    let carcass = pos(&a, deer);
    // A pair of ravens on a rock 150 m off; vultures far out over the plain, 500 m off, too
    // far to see it themselves.
    let ravens: Vec<Entity> = (0..2)
        .map(|k| {
            bird(
                &mut a,
                "raven",
                1.9,
                false,
                DVec3::new(150.0 + k as f64, 0.0, 20.0),
                2,
            )
        })
        .collect();
    let vultures: Vec<Entity> = (0..3)
        .map(|k| {
            bird(
                &mut a,
                "vulture",
                4.2,
                true,
                DVec3::new(-480.0, 0.0, 120.0 + k as f64 * 3.0),
                3,
            )
        })
        .collect();
    let mut raven_down = None;
    let mut vulture_down = None;
    let mut closest = f64::MAX;
    let mut t = 0.0;
    let mut at_it = 0;
    for _ in 0..60 * 110 {
        a.update();
        t += 1.0 / 60.0;
        let near = |a: &App, e: Entity| {
            state(a, e) == AnimalState::Perched && flat(pos(a, e) - carcass) < 6.0
        };
        if raven_down.is_none() && ravens.iter().any(|&r| near(&a, r)) {
            raven_down = Some(t);
        }
        if vulture_down.is_none() && vultures.iter().any(|&v| near(&a, v)) {
            vulture_down = Some(t);
        }
        for &r in &ravens {
            if state(&a, r) == AnimalState::Perched {
                closest = closest.min(flat(pos(&a, r) - carcass));
            }
        }
    }
    at_it = at_it.max(
        ravens
            .iter()
            .chain(&vultures)
            .filter(|&&b| state(&a, b) == AnimalState::Perched && flat(pos(&a, b) - carcass) < 8.0)
            .count(),
    );
    eprintln!(
        "ravens down at {raven_down:?} s (in to {closest:.1} m), vultures at {vulture_down:?} s; \
         {at_it} of 5 at it after 110 s"
    );
    let raven_down = raven_down.expect("the ravens found it");
    let vulture_down = vulture_down.expect("the vultures found it, by the ravens over it");
    assert!(raven_down > 15.0, "they circle it first: {raven_down:.0} s");
    assert!(closest < 1.6, "and hop in to feed: {closest:.1} m");
    assert!(vulture_down > raven_down, "the vultures after the ravens");
    assert!(at_it >= 4, "feeding at it: {at_it}");
}

#[test]
fn ravens_wait_round_a_wolf_at_its_kill() {
    let mut a = app();
    let deer = animal(&mut a, Animal::new(Species::Deer), DVec3::ZERO, 1);
    a.update_n(30);
    kill(&mut a, deer);
    let carcass = pos(&a, deer);
    // A wolf lying by the kill, full.
    let wolf = animal(
        &mut a,
        Animal::new(Species::Wolf),
        DVec3::new(1.5, 0.0, 0.0),
        9,
    );
    let ravens: Vec<Entity> = (0..3)
        .map(|k| {
            bird(
                &mut a,
                "raven",
                1.9,
                false,
                DVec3::new(90.0, 0.0, k as f64 * 2.0),
                2,
            )
        })
        .collect();
    let mut closest = f64::MAX;
    let mut down = 0usize;
    for k in 0..60 * 120 {
        // (Keep the wolf at its kill.)
        a.world.get_mut::<Transform>(wolf).unwrap().translation = DVec3::new(1.5, 0.0, 0.0);
        a.update();
        if k > 60 * 60 {
            for &r in &ravens {
                if state(&a, r) == AnimalState::Perched && flat(pos(&a, r) - carcass) < 15.0 {
                    closest = closest.min(flat(pos(&a, r) - carcass));
                    down += 1;
                }
            }
        }
    }
    eprintln!("ravens waiting round the wolf's kill, the closest at {closest:.1} m");
    assert!(down > 0, "they came to it");
    assert!(
        closest > 4.5,
        "but keep off while the wolf is there: {closest:.1} m"
    );
}

#[test]
fn rooks_mob_a_fox_that_comes_by_then_settle() {
    let mut a = app();
    let rooks: Vec<Entity> = (0..8)
        .map(|k| {
            bird(
                &mut a,
                "rook",
                1.7,
                false,
                DVec3::new((k % 4) as f64 * 1.5, 0.0, (k / 4) as f64 * 1.5),
                5,
            )
        })
        .collect();
    a.update_n(60 * 5);
    // A fox trots past 20 m off.
    let fox = animal(
        &mut a,
        Animal::new(Species::Fox),
        DVec3::new(-60.0, 0.0, 20.0),
        6,
    );
    let mut over = 0.0f64;
    let mut calls = 0usize;
    let mut cursor = a.world.resource::<Messages<AnimalCall>>().get_cursor();
    for _ in 0..60 * 50 {
        let p = pos(&a, fox);
        let to = if p.x < 60.0 {
            DVec3::new(1.0, 0.0, 0.0)
        } else {
            DVec3::ZERO
        };
        a.world.get_mut::<Transform>(fox).unwrap().translation = p + to * 2.0 / 60.0;
        a.update();
        let f = pos(&a, fox);
        let mobbing = rooks
            .iter()
            .filter(|&&r| {
                let p = pos(&a, r);
                state(&a, r) == AnimalState::Flying
                    && flat(p - f) < 12.0
                    && (1.0..12.0).contains(&(p.y - f.y))
            })
            .count();
        if mobbing >= 5 {
            over += 1.0 / 60.0;
        }
        let msgs = a.world.resource::<Messages<AnimalCall>>();
        calls += cursor
            .read(msgs)
            .filter(|c| c.species == "rook" && c.call == "caw")
            .count();
    }
    // Then it is gone, and they settle.
    a.world.despawn(fox);
    a.update_n(60 * 40);
    let settled = rooks
        .iter()
        .filter(|&&r| state(&a, r) == AnimalState::Perched)
        .count();
    eprintln!(
        "rooks mobbed the fox {over:.0} s, cawing {calls} times; {settled} of 8 down again after"
    );
    assert!(over > 8.0, "the flock mobs it: {over:.0} s");
    assert!(calls > 15, "calling as they go: {calls}");
    assert_eq!(settled, 8, "and settle again once it is gone");
    let mob = rooks
        .iter()
        .filter(|&&r| a.world.get::<BirdFlight>(r).unwrap().mob.is_some())
        .count();
    assert_eq!(mob, 0);
}

#[test]
fn an_eagle_mobbed_by_ravens_moves_on() {
    let mut a = app();
    let eagle = bird(&mut a, "eagle", 3.4, true, DVec3::ZERO, 7);
    a.update_n(60);
    let start = pos(&a, eagle);
    let ravens: Vec<Entity> = (0..4)
        .map(|k| {
            bird(
                &mut a,
                "raven",
                1.9,
                false,
                DVec3::new(20.0 + k as f64, 0.0, 6.0),
                8,
            )
        })
        .collect();
    a.update_n(60 * 90);
    let moved = flat(pos(&a, eagle) - start);
    let home = a
        .world
        .get::<AnimalMind>(eagle)
        .unwrap()
        .home
        .unwrap_or(start);
    eprintln!(
        "the eagle was mobbed and moved {moved:.0} m, its new perch {:.0} m from the old",
        flat(home - start)
    );
    let _ = ravens;
    assert!(
        flat(home - start) > 120.0,
        "it moves on: {:.0} m",
        flat(home - start)
    );
}
