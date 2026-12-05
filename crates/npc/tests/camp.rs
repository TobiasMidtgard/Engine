//! Bandits at the mill (RPG wave 2): the lookout raises the gang when someone stops at the
//! trough; ambushers stay hidden until the quarry is in their yard, then spring; the archer at
//! the window runs to her fall-back when reached; the leader holds her barricade; when half
//! the gang is down she surrenders and the rest run, and struck again she fights on.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::camp::{Bandit, Gangs, Post};
use engine_npc::minds::Spellbound;
use engine_npc::*;
use engine_world::locomotion::{LocomotionMode, LocomotionState};
use engine_world::{DamageEvent, DamageKind, StoryEvent, WorldPlugin};

const GANG: &str = "test.mill";

#[derive(Resource, Default)]
struct Told(Vec<StoryEvent>);

fn log(mut r: MessageReader<StoryEvent>, mut log: ResMut<Told>) {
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
    app.init_resource::<Told>();
    app.add_systems(Last, log);
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    app
}

fn facing(at: DVec3, dir: Vec3) -> Transform {
    let mut t = Transform::from_translation(at);
    t.look_to(dir, Vec3::Y);
    t
}

fn bandit(app: &mut App, at: DVec3, face: Vec3, weapon: NpcWeapon, b: Bandit) -> Entity {
    app.world
        .spawn((
            facing(at, face),
            Npc::default(),
            Faction::ENEMY,
            NpcSkills::veteran(),
            weapon,
            b,
        ))
        .id()
}

struct Mill {
    lookout: Entity,
    ambush: [Entity; 2],
    archer: Entity,
    leader: Entity,
    free: Entity,
}

/// The trough at (10, 0, 0) with the lookout 12 m beyond it facing it; the yard at (40, 0, 0)
/// with an ambusher hidden either side and the leader behind her barricade at its far end; the
/// archer at a window 30 m off the yard; one more fighter by the mill.
fn mill(app: &mut App) -> Mill {
    let w = |b: Post| Bandit::new(GANG, b);
    let lookout = bandit(
        app,
        DVec3::new(22.0, 0.0, 0.0),
        Vec3::NEG_X,
        NpcWeapon::sword(),
        w(Post::Lookout {
            at: DVec3::new(22.0, 0.0, 0.0),
            watch: DVec3::new(10.0, 0.0, 0.0),
            radius: 4.0,
        }),
    );
    let ambush = [-1.0, 1.0].map(|s| {
        bandit(
            app,
            DVec3::new(40.0, 0.0, 9.0 * s),
            Vec3::new(0.0, 0.0, -s as f32),
            NpcWeapon::sword(),
            w(Post::Ambush {
                at: DVec3::new(40.0, 0.0, 9.0 * s),
                zone: DVec3::new(40.0, 0.0, 0.0),
                radius: 7.0,
            }),
        )
    });
    let archer = bandit(
        app,
        DVec3::new(45.0, 0.0, 30.0),
        Vec3::NEG_Z,
        NpcWeapon::bow(),
        w(Post::Window {
            at: DVec3::new(45.0, 0.0, 30.0),
            fall_back: DVec3::new(60.0, 0.0, 40.0),
        }),
    );
    let leader = bandit(
        app,
        DVec3::new(55.0, 0.0, 0.0),
        Vec3::NEG_X,
        NpcWeapon::sword(),
        w(Post::Barricade {
            at: DVec3::new(55.0, 0.0, 0.0),
        })
        .leader(),
    );
    let free = bandit(
        app,
        DVec3::new(60.0, 0.0, -15.0),
        Vec3::NEG_X,
        NpcWeapon::sword(),
        w(Post::Free),
    );
    Mill {
        lookout,
        ambush,
        archer,
        leader,
        free,
    }
}

/// A stand-in player the test walks by hand (it takes no harm).
fn hand(app: &mut App, at: DVec3) -> Entity {
    app.world
        .spawn((
            facing(at, Vec3::X),
            Faction::PLAYER,
            LocomotionState {
                mode: LocomotionMode::Idle,
                ..Default::default()
            },
        ))
        .id()
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn walk(app: &mut App, who: Entity, to: DVec3, speed: f64) -> bool {
    let at = pos(app, who);
    let d = flat(to, at);
    let arrived = d < 0.05;
    let next = if arrived {
        at
    } else {
        at + (to - at).with_y(0.0) / d * (speed / 60.0).min(d)
    };
    app.world.get_mut::<Transform>(who).unwrap().translation = next;
    app.world.get_mut::<LocomotionState>(who).unwrap().mode = if arrived {
        LocomotionMode::Idle
    } else {
        LocomotionMode::Walk
    };
    arrived
}

fn told(app: &App, kind: &str) -> Vec<StoryEvent> {
    app.world
        .resource::<Told>()
        .0
        .iter()
        .filter(|s| s.kind == kind)
        .cloned()
        .collect()
}

fn active(app: &App, e: Entity) -> bool {
    app.world.get::<Npc>(e).unwrap().active
}

fn mind(app: &App, e: Entity) -> Spellbound {
    app.world.get::<Spellbound>(e).cloned().unwrap_or_default()
}

fn kill(app: &mut App, e: Entity, by: Entity) {
    let at = pos(app, e);
    app.world.write_message(DamageEvent {
        target: e,
        amount: 1000.0,
        kind: DamageKind::Slash,
        point: at + DVec3::Y,
        impulse: Vec3::ZERO,
        source: Some(by),
    });
}

#[test]
fn stopping_at_the_trough_raises_the_gang_and_the_ambush_springs_in_the_yard() {
    let mut app = app();
    let m = mill(&mut app);
    // A traveller the gang doesn't fight on sight (a hostile one would raise it as soon as one
    // of them saw him coming).
    let traveller = Faction(5);
    app.world
        .resource_mut::<Factions>()
        .set_allied(Faction::ENEMY, traveller, true);
    let p = hand(&mut app, DVec3::new(-30.0, 0.0, 0.0));
    *app.world.get_mut::<Faction>(p).unwrap() = traveller;
    app.world
        .entity_mut(m.lookout)
        .insert(engine_world::animation::AnimationParams::default());
    let looking = |app: &App| {
        app.world
            .get::<engine_world::animation::AnimationParams>(m.lookout)
            .unwrap()
            .get("lookout")
    };
    app.update_n(30);
    assert!(!active(&app, m.ambush[0]), "hidden");
    assert_eq!(looking(&app), 1.0, "the lookout scans the road");
    // Up the road to the trough, and a drink.
    for _ in 0..(40 * 60) {
        walk(&mut app, p, DVec3::new(10.0, 0.0, 0.0), 1.4);
        app.update();
        if !told(&app, "raise").is_empty() {
            break;
        }
    }
    let raise = told(&app, "raise");
    assert_eq!(raise.len(), 1, "the gang raised once");
    assert_eq!(raise[0].actor, Some(m.lookout), "by the lookout's shout");
    assert_eq!(raise[0].target, Some(p));
    assert_eq!(raise[0].place, GANG);
    app.update_n(5);
    assert_eq!(looking(&app), 0.0, "and stops once he has raised them");
    assert!(
        flat(pos(&app, p), DVec3::new(10.0, 0.0, 0.0)) < 0.5,
        "raised when he stopped at the trough: {:.1?}",
        pos(&app, p)
    );
    // Away from the yard: the ambushers keep hidden (a few seconds, short of their wait).
    for _ in 0..(3 * 60) {
        app.update();
    }
    assert!(m.ambush.iter().all(|&a| !active(&app, a)), "still hidden");
    assert!(told(&app, "ambush").is_empty());
    // Into the yard: they spring at him.
    for _ in 0..(30 * 60) {
        walk(&mut app, p, DVec3::new(40.0, 0.0, 0.0), 3.0);
        app.update();
        if !told(&app, "ambush").is_empty() {
            break;
        }
    }
    assert!(
        flat(pos(&app, p), DVec3::new(40.0, 0.0, 0.0)) < 7.5,
        "sprung in the yard, not before: {:.1?}",
        pos(&app, p)
    );
    app.update_n(10);
    for &a in &m.ambush {
        assert!(active(&app, a));
        assert_eq!(
            app.world.get::<NpcBrain>(a).unwrap().order,
            Some(NpcOrder::Attack {
                target: p.to_bits()
            })
        );
    }
    assert_eq!(told(&app, "ambush").len(), 1);
    let _ = (m.free, m.archer, m.leader);
}

#[test]
fn reached_at_her_window_the_archer_runs_to_her_fall_back() {
    let mut app = app();
    let m = mill(&mut app);
    let p = hand(&mut app, DVec3::new(45.0, 0.0, 60.0));
    for _ in 0..(40 * 60) {
        if walk(&mut app, p, DVec3::new(45.0, 0.0, 31.0), 2.0) {
            break;
        }
        app.update();
    }
    for _ in 0..30 {
        app.update();
    }
    let b = app.world.get::<Bandit>(m.archer).unwrap();
    assert!(b.fled, "put to flight when reached");
    assert_eq!(
        app.world.get::<NpcBrain>(m.archer).unwrap().order,
        Some(NpcOrder::Hold {
            at: DVec3::new(60.0, 0.0, 40.0)
        })
    );
    for _ in 0..(20 * 60) {
        app.update();
    }
    let at = pos(&app, m.archer);
    assert!(
        flat(at, DVec3::new(60.0, 0.0, 40.0)) < 4.0,
        "at her fall-back: {at:.1?}"
    );
}

#[test]
fn half_the_gang_down_the_leader_surrenders_and_the_rest_run_struck_she_fights_on() {
    let mut app = app();
    let m = mill(&mut app);
    let p = hand(&mut app, DVec3::new(48.0, 0.0, 0.0));
    app.update_n(60);
    assert!(
        app.world.resource::<Gangs>().0[GANG].raised_at.is_some(),
        "a foe in their yard"
    );
    // Two down: not yet.
    kill(&mut app, m.ambush[0], p);
    kill(&mut app, m.ambush[1], p);
    app.update_n(30);
    assert!(told(&app, "surrender").is_empty());
    // Three of six: she gives up.
    kill(&mut app, m.lookout, p);
    app.update_n(30);
    let s = told(&app, "surrender");
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].actor, Some(m.leader));
    assert_eq!(s[0].place, GANG);
    let now = app.world.resource::<Time>().elapsed_secs_f64();
    assert!(mind(&app, m.leader).calm(now), "she stands down");
    assert!(
        mind(&app, m.free).afraid(now) && mind(&app, m.archer).afraid(now),
        "the rest run"
    );
    assert_eq!(
        app.world
            .get::<engine_world::animation::AnimationParams>(m.leader)
            .map_or(1.0, |a| a.get("surrender")),
        1.0
    );
    for _ in 0..(5 * 60) {
        app.update();
    }
    assert!(mind(&app, m.leader).calm(app.world.resource::<Time>().elapsed_secs_f64()));
    assert!(
        flat(pos(&app, m.free), pos(&app, p))
            > flat(DVec3::new(60.0, 0.0, -15.0), DVec3::new(48.0, 0.0, 0.0)),
        "the free one ran"
    );
    // Struck after she gave up: she fights on.
    let at = pos(&app, m.leader);
    app.world.write_message(DamageEvent {
        target: m.leader,
        amount: 10.0,
        kind: DamageKind::Slash,
        point: at + DVec3::Y,
        impulse: Vec3::ZERO,
        source: Some(p),
    });
    app.update_n(30);
    assert_eq!(told(&app, "fight_on").len(), 1);
    assert!(!mind(&app, m.leader).calm(app.world.resource::<Time>().elapsed_secs_f64()));
}
