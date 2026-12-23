//! Behavior tests: whole NPCs in a headless app (no GPU), checking that the things that make
//! them "smart" actually happen: they see and remember, react within their reaction time (and
//! slower in slow motion), block and parry, take cover when shot at, flank, take turns,
//! share sightings, keep spacing in melee, and shoot explosives next to enemies.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::*;
use engine_world::locomotion::LocomotionState;
use engine_world::physics::Collider;
use engine_world::{AttackEvent, AttackKind, DamageEvent, ProjectileTrace, WorldPlugin};

fn app() -> App {
    let mut app = App::new();
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((WorldPlugin, NpcPlugin));
    // Running each system in turn on the test's own thread is far quicker than handing them
    // about a thread pool, and changes nothing (the order is fixed: `tests/schedule_order.rs`).
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    app
}

fn run(app: &mut App, secs: f32) {
    let frames = (secs * 60.0).ceil() as usize;
    app.update_n(frames);
}

fn fighter(
    app: &mut App,
    at: DVec3,
    face: Vec3,
    faction: Faction,
    skills: NpcSkills,
    weapon: NpcWeapon,
) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at).looking_to(face, Vec3::Y),
            Npc::default(),
            faction,
            skills,
            weapon,
        ))
        .id()
}

/// A stand-in player: just a body with a faction that NPCs can see.
fn dummy(app: &mut App, at: DVec3, face: Vec3) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at).looking_to(face, Vec3::Y),
            Faction::PLAYER,
            LocomotionState::default(),
        ))
        .id()
}

fn wall(app: &mut App, center: DVec3, half: Vec3) -> Entity {
    app.world
        .spawn((Transform::from_translation(center), Collider::cuboid(half)))
        .id()
}

fn awareness(app: &App, npc: Entity, of: Entity) -> f32 {
    app.world
        .get::<NpcMemory>(npc)
        .unwrap()
        .get(of)
        .map(|k| k.awareness)
        .unwrap_or(0.0)
}

trait LookingTo {
    fn looking_to(self, dir: Vec3, up: Vec3) -> Self;
}
impl LookingTo for Transform {
    fn looking_to(mut self, dir: Vec3, up: Vec3) -> Self {
        self.look_to(dir, up);
        self
    }
}

#[test]
fn sees_what_is_in_front_not_behind_or_through_walls() {
    let mut app = app();
    let npc = fighter(
        &mut app,
        DVec3::ZERO,
        Vec3::NEG_Z,
        Faction::ENEMY,
        NpcSkills::veteran(),
        NpcWeapon::rifle(),
    );
    app.world.get_mut::<Npc>(npc).unwrap().active = false;
    let front = dummy(&mut app, DVec3::new(0.0, 0.0, -15.0), Vec3::Z);
    let behind = dummy(&mut app, DVec3::new(0.0, 0.0, 15.0), Vec3::Z);
    let hidden = dummy(&mut app, DVec3::new(10.0, 0.0, -10.0), Vec3::Z);
    wall(
        &mut app,
        DVec3::new(6.0, 1.5, -5.0),
        Vec3::new(1.0, 1.5, 3.0),
    );
    run(&mut app, 2.0);
    assert!(
        awareness(&app, npc, front) > 0.95,
        "front {}",
        awareness(&app, npc, front)
    );
    assert!(
        awareness(&app, npc, behind) < 0.01,
        "behind {}",
        awareness(&app, npc, behind)
    );
    assert!(
        awareness(&app, npc, hidden) < 0.01,
        "hidden {}",
        awareness(&app, npc, hidden)
    );
}

/// Throw `n` telegraphed melee attacks at the NPC and count how many it defended in time.
fn defended(local: Option<LocalTimeScale>, skills: NpcSkills, n: usize) -> (u32, u32) {
    let mut app = app();
    let npc = fighter(
        &mut app,
        DVec3::ZERO,
        Vec3::NEG_Z,
        Faction::ENEMY,
        skills,
        NpcWeapon::sword(),
    );
    app.world.get_mut::<Npc>(npc).unwrap().active = false;
    if let Some(l) = local {
        app.world.entity_mut(npc).insert(l);
    }
    let player = dummy(&mut app, DVec3::new(0.0, 0.0, -1.6), Vec3::Z);
    run(&mut app, 1.0);
    let mut in_time = 0;
    for _ in 0..n {
        app.world.write_message(AttackEvent {
            attacker: player,
            target: Some(npc),
            windup_secs: 0.3,
            reach: 2.0,
            kind: AttackKind::Melee,
        });
        // Check the guard right when the hit lands.
        run(&mut app, 0.29);
        let now = app.world.get::<NpcClock>(npc).unwrap().now;
        let c = app.world.get::<NpcCombat>(npc).unwrap();
        if c.is_blocking(now) || c.is_dodging(now) {
            in_time += 1;
        }
        run(&mut app, 1.0);
    }
    let stats = app.world.get::<NpcCombat>(npc).unwrap().stats;
    (in_time, stats.reacted_too_late)
}

#[test]
fn reaction_time_and_defense_decide_who_blocks() {
    let (master, _) = defended(None, NpcSkills::master(), 10);
    let (rookie, rookie_late) = defended(None, NpcSkills::rookie(), 10);
    assert!(master >= 8, "master defended {master}/10");
    assert!(rookie <= 2, "rookie defended {rookie}/10");
    assert!(
        rookie_late >= 5,
        "rookie reacted too late {rookie_late} times"
    );
}

#[test]
fn slow_motion_slows_npc_reactions() {
    // A master slowed to a fifth of normal speed reacts 5× slower in world time: too late.
    let (slowed, late) = defended(
        Some(LocalTimeScale {
            factor: 0.2,
            ignore_world_dilation: false,
        }),
        NpcSkills::master(),
        6,
    );
    assert!(slowed <= 1, "slowed master defended {slowed}/6");
    assert!(late >= 4, "{late}");
}

#[test]
fn shooters_take_cover_when_shot_at() {
    let mut app = app();
    let npc = fighter(
        &mut app,
        DVec3::new(0.0, 0.0, 0.0),
        Vec3::NEG_Z,
        Faction::ENEMY,
        NpcSkills::veteran(),
        NpcWeapon::rifle(),
    );
    let player = dummy(&mut app, DVec3::new(0.0, 0.0, -18.0), Vec3::Z);
    // A low wall a few meters to the side.
    wall(
        &mut app,
        DVec3::new(4.0, 0.6, -3.0),
        Vec3::new(1.5, 0.6, 0.3),
    );
    run(&mut app, 1.0);
    for _ in 0..30 {
        app.world.write_message(ProjectileTrace {
            from: DVec3::new(0.0, 1.5, -18.0),
            to: DVec3::new(0.6, 1.2, 2.0),
            radius: 0.05,
            speed: 600.0,
            shooter: Some(player),
        });
        run(&mut app, 0.2);
    }
    let t = app.world.get::<Transform>(npc).unwrap().translation;
    let brain = app.world.get::<NpcBrain>(npc).unwrap();
    // Behind the wall as seen from the player (the wall's back face is at z = -2.7).
    assert!(
        t.z > -2.7 && t.z < -1.0 && (t.x - 4.0).abs() < 2.2,
        "ended at {t} doing {:?}",
        brain.action
    );
    let world = app.world.resource::<TacticalWorld>();
    let blocked = world
        .raycast(DVec3::new(0.0, 1.6, -18.0), t + DVec3::Y * 0.9)
        .is_some();
    assert!(blocked, "the player can still see it at {t}");
    let stats = app.world.get::<NpcCombat>(npc).unwrap().stats;
    assert!(stats.shots > 0, "it should shoot back");
}

#[test]
fn melee_fighters_close_in_strike_and_hurt() {
    let mut app = app();
    let npc = fighter(
        &mut app,
        DVec3::new(0.0, 0.0, 6.0),
        Vec3::NEG_Z,
        Faction::ENEMY,
        NpcSkills::veteran(),
        NpcWeapon::sword(),
    );
    let player = dummy(&mut app, DVec3::ZERO, Vec3::Z);
    run(&mut app, 6.0);
    let t = app.world.get::<Transform>(npc).unwrap().translation;
    let stats = app.world.get::<NpcCombat>(npc).unwrap().stats;
    assert!(t.distance(DVec3::ZERO) < 4.5, "kept too far: {t}");
    assert!(stats.attacks >= 2, "{stats:?}");
    assert!(stats.hits >= 1, "{stats:?}");
    let _ = player;
}

#[test]
fn melee_fighters_parry_and_punish_each_other() {
    // One duel is a handful of exchanges, so fight several (each with different rolls) and
    // judge the master over all of them.
    let (mut wins, mut losses) = (0, 0);
    let (mut master_hurt, mut veteran_hurt) = (0, 0);
    for round in 0..6 {
        let mut app = app();
        for _ in 0..round {
            app.world.spawn_empty();
        }
        let a = fighter(
            &mut app,
            DVec3::new(0.0, 0.0, 3.0),
            Vec3::NEG_Z,
            Faction::ENEMY,
            NpcSkills::master(),
            NpcWeapon::sword(),
        );
        let b = fighter(
            &mut app,
            DVec3::new(0.0, 0.0, -3.0),
            Vec3::Z,
            Faction::RIVAL,
            NpcSkills::veteran(),
            NpcWeapon::sword(),
        );
        run(&mut app, 20.0);
        let sa = app.world.get::<NpcCombat>(a).unwrap().stats;
        let sb = app.world.get::<NpcCombat>(b).unwrap().stats;
        assert!(
            sa.attacks > 3 && sb.attacks > 3,
            "round {round}: {sa:?} {sb:?}"
        );
        assert!(
            sa.blocks + sa.parries + sa.dodges > 2,
            "round {round}: master defends: {sa:?}"
        );
        assert!(
            sb.blocks + sb.parries + sb.dodges > 0,
            "round {round}: veteran defends too: {sb:?}"
        );
        let ha = app.world.get::<NpcVitals>(a).unwrap().health;
        let hb = app.world.get::<NpcVitals>(b).unwrap().health;
        if ha > hb {
            wins += 1;
        } else if ha < hb {
            losses += 1;
        }
        master_hurt += sa.hits_taken;
        veteran_hurt += sb.hits_taken;
    }
    assert!(
        wins >= 4 && losses <= 1,
        "the master should win most duels: {wins} won, {losses} lost of 6"
    );
    assert!(
        master_hurt * 2 < veteran_hurt,
        "the master should take far fewer hits: {master_hurt} vs {veteran_hurt}"
    );
}

#[test]
fn squad_mates_share_sightings() {
    let mut app = app();
    let spotter = fighter(
        &mut app,
        DVec3::ZERO,
        Vec3::NEG_Z,
        Faction::ENEMY,
        NpcSkills::elite(),
        NpcWeapon::rifle(),
    );
    let mate = fighter(
        &mut app,
        DVec3::new(6.0, 0.0, 0.0),
        Vec3::Z,
        Faction::ENEMY,
        NpcSkills::elite(),
        NpcWeapon::rifle(),
    );
    for e in [spotter, mate] {
        app.world.entity_mut(e).insert(Squad(7));
    }
    let player = dummy(&mut app, DVec3::new(0.0, 0.0, -20.0), Vec3::Z);
    run(&mut app, 1.5);
    assert!(awareness(&app, spotter, player) > 0.9);
    let mem = app.world.get::<NpcMemory>(mate).unwrap();
    let k = mem.get(player).expect("the mate heard the callout");
    assert!(k.awareness >= 0.6);
}

#[test]
fn melee_squads_take_turns() {
    let mut app = app();
    app.world
        .resource_mut::<SquadSettings>()
        .max_melee_attackers = 2;
    let player = dummy(&mut app, DVec3::ZERO, Vec3::Z);
    let mut npcs = Vec::new();
    for k in 0..5 {
        let a = k as f64 / 5.0 * std::f64::consts::TAU;
        let at = DVec3::new(a.cos() * 6.0, 0.0, a.sin() * 6.0);
        let e = fighter(
            &mut app,
            at,
            (-at).as_vec3().normalize(),
            Faction::ENEMY,
            NpcSkills::elite(),
            NpcWeapon::sword(),
        );
        app.world.entity_mut(e).insert(Squad(1));
        npcs.push(e);
    }
    let mut max_winding = 0;
    for _ in 0..400 {
        app.update();
        let winding = npcs
            .iter()
            .filter(|&&e| {
                matches!(
                    app.world.get::<NpcCombat>(e).unwrap().phase,
                    AttackPhase::Windup { .. }
                )
            })
            .count();
        max_winding = max_winding.max(winding);
    }
    let attacks: u32 = npcs
        .iter()
        .map(|&e| app.world.get::<NpcCombat>(e).unwrap().stats.attacks)
        .sum();
    assert!(attacks >= 4, "{attacks}");
    assert!(max_winding <= 2, "{max_winding} attacked at once");
    let _ = player;
}

#[test]
fn shooters_detonate_explosives_next_to_enemies() {
    let mut app = app();
    let npc = fighter(
        &mut app,
        DVec3::ZERO,
        Vec3::NEG_Z,
        Faction::ENEMY,
        NpcSkills::elite(),
        NpcWeapon::rifle(),
    );
    let player = dummy(&mut app, DVec3::new(0.0, 0.0, -16.0), Vec3::Z);
    let barrel = app
        .world
        .spawn((
            Transform::from_xyz(1.2, 0.0, -16.5),
            ExplosiveProp::default(),
        ))
        .id();
    let mut hurt = false;
    for _ in 0..240 {
        app.update();
        let msgs = app.world.resource::<Messages<DamageEvent>>();
        let mut cursor = msgs.get_cursor();
        hurt |= cursor
            .read(msgs)
            .any(|d| d.target == player && d.kind == engine_world::DamageKind::Explosive);
    }
    let prop = app.world.get::<ExplosiveProp>(barrel).unwrap();
    assert!(prop.detonated, "the barrel should have been shot");
    assert!(hurt, "the blast should hurt the player");
    assert!(
        app.world
            .get::<NpcCombat>(npc)
            .unwrap()
            .stats
            .explosives_used
            >= 1
    );
}

#[test]
fn a_ranged_squad_sends_a_flanker() {
    let mut app = app();
    let _player = dummy(&mut app, DVec3::ZERO, Vec3::Z);
    // A low wall in front of the player so the squad has something to work around.
    wall(
        &mut app,
        DVec3::new(0.0, 0.6, 2.0),
        Vec3::new(3.0, 0.6, 0.3),
    );
    let mut squad = Vec::new();
    for (k, x) in [-3.0, 0.0, 3.0].into_iter().enumerate() {
        let skills = if k == 1 {
            NpcSkills::master()
        } else {
            NpcSkills::veteran()
        };
        let e = fighter(
            &mut app,
            DVec3::new(x, 0.0, 16.0),
            Vec3::NEG_Z,
            Faction::ENEMY,
            skills,
            NpcWeapon::rifle(),
        );
        app.world.entity_mut(e).insert(Squad(3));
        // Keep them alive for the test.
        app.world.get_mut::<NpcVitals>(e).unwrap().max_health = 1e6;
        app.world.get_mut::<NpcVitals>(e).unwrap().health = 1e6;
        squad.push(e);
    }
    run(&mut app, 8.0);
    let roles: Vec<&str> = squad
        .iter()
        .map(|&e| app.world.get::<NpcBrain>(e).unwrap().role)
        .collect();
    assert!(roles.contains(&"flank"), "{roles:?}");
    let flanker = squad[roles.iter().position(|r| *r == "flank").unwrap()];
    let p = app.world.get::<Transform>(flanker).unwrap().translation;
    // The player faces +Z (toward the squad); the flanker ends up well to its side.
    let dir = Vec3::new(p.x as f32, 0.0, p.z as f32).normalize();
    let angle = Vec3::Z.dot(dir).acos().to_degrees();
    assert!(angle > 55.0, "flanker at {p} ({angle}°)");
}

#[test]
fn a_movement_backend_takes_only_the_bodies_it_controls() {
    let mut app = app();
    engine_world::locomotion::claim_backend(&mut app, "test movement");
    let walker = fighter(
        &mut app,
        DVec3::ZERO,
        Vec3::NEG_Z,
        Faction::ENEMY,
        NpcSkills::veteran(),
        NpcWeapon::sword(),
    );
    let controlled = fighter(
        &mut app,
        DVec3::new(10.0, 0.0, 0.0),
        Vec3::NEG_Z,
        Faction::ENEMY,
        NpcSkills::veteran(),
        NpcWeapon::sword(),
    );
    app.world
        .entity_mut(controlled)
        .insert(engine_world::physics::CharacterController::default());
    for e in [walker, controlled] {
        app.world.get_mut::<Npc>(e).unwrap().active = false;
    }
    for _ in 0..60 {
        for e in [walker, controlled] {
            app.world
                .get_mut::<engine_world::locomotion::MoveIntent>(e)
                .unwrap()
                .direction = Vec3::Z;
        }
        app.update();
    }
    let moved = |e| app.world.get::<Transform>(e).unwrap().translation.z;
    assert!(
        moved(walker) > 2.0,
        "the fallback mover still moves NPCs without a controller"
    );
    assert!(
        moved(controlled).abs() < 1e-6,
        "the backend's bodies are left alone"
    );
}

/// One walk round a wall, with the path searched beside the frame or at once; where the
/// fighter is every step, the step it first had a path round, and that path.
fn walk_round_a_wall(beside: bool) -> (Vec<DVec3>, usize, Vec<DVec3>) {
    let mut app = app();
    app.world.resource_mut::<NpcSettings>().paths_beside = Some(beside);
    wall(
        &mut app,
        DVec3::new(0.0, 1.5, 0.0),
        Vec3::new(5.0, 1.5, 0.3),
    );
    let me = fighter(
        &mut app,
        DVec3::new(0.0, 0.0, -6.0),
        Vec3::Z,
        Faction::ENEMY,
        NpcSkills::default(),
        NpcWeapon::default(),
    );
    // One step to set it up, then the order.
    app.update();
    app.world.get_mut::<NpcBrain>(me).unwrap().order = Some(NpcOrder::MoveTo {
        at: DVec3::new(0.0, 0.0, 6.0),
    });
    let mut at = Vec::new();
    let mut first: Option<(usize, Vec<DVec3>)> = None;
    for step in 0..60 * 8 {
        app.update();
        at.push(app.world.get::<Transform>(me).unwrap().translation);
        if first.is_none()
            && let Some(nav) = app.world.get::<NavAgent>(me)
            && nav.path.len() > 1
        {
            first = Some((step, nav.path.clone()));
        }
    }
    let (step, path) = first.expect("no path round the wall");
    (at, step, path)
}

#[test]
fn a_path_searched_beside_the_frame_is_the_same_path_a_step_later() {
    let (inline, inline_step, inline_path) = walk_round_a_wall(false);
    let (beside, beside_step, beside_path) = walk_round_a_wall(true);
    // The search answers one step later, with the same waypoints.
    assert_eq!(beside_step, inline_step + 1);
    assert_eq!(beside_path, inline_path);
    // Both walk round the wall and get there.
    let goal = DVec3::new(0.0, 0.0, 6.0);
    for (name, at) in [("inline", &inline), ("beside", &beside)] {
        let end = *at.last().unwrap();
        assert!(end.distance(goal) < 1.5, "{name}: ended at {end}");
        assert!(
            at.iter().all(|p| p.x.abs() > 5.0 || p.z.abs() > 0.5),
            "{name}: walked through the wall"
        );
    }
}

/// A hall on a floor 2.5 m up over a cellar (x -4..4, z -4..4, walls to 5.4 m), the only way
/// between them a stone flight a metre wide down through a hole in the floor (x 2.7..3.7,
/// between a rail and the wall, from z -2 down to z 2): too narrow for the walking grid, so
/// the game adds a link along it, walked single file (as the RPG's tavern does).
fn hall_over_cellar(app: &mut App) -> engine_npc::nav::NavLink {
    let mut add = |min: [f64; 3], max: [f64; 3]| {
        let (min, max) = (DVec3::from(min), DVec3::from(max));
        wall(app, (min + max) * 0.5, ((max - min) * 0.5).as_vec3());
    };
    let (t, top) = (0.3, 5.4);
    add([-4.0, 0.0, -4.0], [4.0, top, -4.0 + t]);
    add([-4.0, 0.0, 4.0 - t], [4.0, top, 4.0]);
    add([-4.0, 0.0, -4.0], [-4.0 + t, top, 4.0]);
    add([4.0 - t, 0.0, -4.0], [4.0, top, 4.0]);
    // The floor (2.3..2.5) round the hole (x 2.6..3.7, z -2..2).
    add([-3.7, 2.3, -3.7], [2.6, 2.5, 3.7]);
    add([2.6, 2.3, -3.7], [3.7, 2.5, -2.0]);
    add([2.6, 2.3, 2.0], [3.7, 2.5, 3.7]);
    // The rail down the flight's open side, floor to above the hall's floor.
    add([2.6, 0.0, -2.0], [2.7, 3.4, 2.0]);
    // Eleven steps of 0.21 m, each 0.36 m long, down toward +Z.
    let rise = 2.5 / 12.0;
    for k in 0..11 {
        let z0 = -2.0 + k as f64 * 0.36;
        add(
            [2.7, 0.0, z0],
            [3.7, 2.5 - (k + 1) as f64 * rise, z0 + 0.36],
        );
    }
    engine_npc::nav::NavLink {
        a: DVec3::new(3.2, 2.5, -2.6),
        b: DVec3::new(3.2, 0.0, 2.6),
        both_ways: true,
        kind: engine_npc::nav::NavLinkKind::Door,
        cost: 1.0,
    }
}

/// Sends an NPC from `from` to hold at `to` (up to `secs`), with or without the stair's link;
/// where it ended.
fn ordered_down_the_stair(from: DVec3, to: DVec3, linked: bool, secs: f32) -> DVec3 {
    let mut app = app();
    let link = hall_over_cellar(&mut app);
    if linked {
        app.world
            .resource_mut::<engine_npc::nav::NavLinks>()
            .add(link);
    }
    let me = fighter(
        &mut app,
        from,
        Vec3::Z,
        Faction::ENEMY,
        NpcSkills::default(),
        NpcWeapon::default(),
    );
    app.update_n(3);
    // Held there (a move order ends on arrival, and it would wander back to its post).
    app.world.get_mut::<NpcBrain>(me).unwrap().order = Some(NpcOrder::Hold { at: to });
    run(&mut app, secs);
    app.world.get::<Transform>(me).unwrap().translation
}

#[test]
fn an_ordered_npc_takes_a_narrow_stair_down_to_the_cellar_and_up_again() {
    let hall = DVec3::new(-2.0, 2.5, -1.0);
    let cellar = DVec3::new(-2.0, 0.0, 1.5);
    // Without the link there's no way down: it stays in the hall.
    let end = ordered_down_the_stair(hall, cellar, false, 25.0);
    assert!(end.y > 2.0, "without a link it can't get down: {end:.2}");
    // With it, down the flight to the spot in the cellar, and back up.
    let end = ordered_down_the_stair(hall, cellar, true, 25.0);
    assert!(
        end.y < 0.3 && end.distance(cellar) < 1.0,
        "down the stair: ended at {end:.2}"
    );
    let end = ordered_down_the_stair(cellar, hall, true, 25.0);
    assert!(
        end.y > 2.3 && end.distance(hall) < 1.0,
        "up the stair: ended at {end:.2}"
    );
}

#[test]
fn one_in_the_dark_is_made_out_later_than_one_under_a_lamp() {
    let mut app = app();
    // Night.
    app.world
        .resource_mut::<engine_world::WeatherState>()
        .sun_direction = Vec3::new(0.3, -0.6, -0.7).normalize();
    let npc = fighter(
        &mut app,
        DVec3::ZERO,
        Vec3::NEG_Z,
        Faction::ENEMY,
        NpcSkills::veteran(),
        NpcWeapon::rifle(),
    );
    app.world.get_mut::<Npc>(npc).unwrap().active = false;
    let lit = dummy(&mut app, DVec3::new(-3.0, 0.0, -14.0), Vec3::Z);
    let dark = dummy(&mut app, DVec3::new(3.0, 0.0, -14.0), Vec3::Z);
    let sky = dummy(&mut app, DVec3::new(0.0, 0.0, -14.0), Vec3::Z);
    app.world
        .entity_mut(lit)
        .insert(engine_world::LightOnBody { lux: 60.0 });
    app.world
        .entity_mut(dark)
        .insert(engine_world::LightOnBody { lux: 0.05 });
    run(&mut app, 0.6);
    let (a_lit, a_dark, a_sky) = (
        awareness(&app, npc, lit),
        awareness(&app, npc, dark),
        awareness(&app, npc, sky),
    );
    eprintln!("after 0.6 s: lamp-lit {a_lit:.2}, dark {a_dark:.2}, unmeasured {a_sky:.2}");
    assert!(a_lit > a_sky && a_sky > a_dark, "{a_lit} {a_sky} {a_dark}");
    assert!(a_lit > 2.5 * a_dark);
}

/// A stream along z flowing toward +z at 0.8 m/s: its bed 0.6 m down between |x| 3, rising to
/// the banks at |x| 4.5, the water 0.55 m deep in the middle. No bridge.
struct Ford;

impl engine_world::GroundQuery for Ford {
    fn sample(&self, p: DVec3) -> Option<engine_world::GroundSample> {
        let x = p.x.abs();
        let height = if x < 3.0 {
            -0.6
        } else if x < 4.5 {
            -0.6 * (4.5 - x) / 1.5
        } else {
            0.0
        };
        Some(engine_world::GroundSample {
            height,
            normal: Vec3::Y,
            surface: Default::default(),
        })
    }
}

impl engine_world::WaterQuery for Ford {
    fn sample(&self, p: DVec3) -> Option<engine_world::WaterSample> {
        (p.x.abs() < 4.5).then_some(engine_world::WaterSample {
            surface_height: -0.05,
            depth: 0.55,
            velocity: Vec3::new(0.0, 0.0, 0.8),
            normal: Vec3::Y,
        })
    }
}

#[test]
fn one_wading_a_ford_slows_by_the_depth_leans_into_it_is_pushed_downstream_and_splashes() {
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.insert_resource(engine_world::Ground(std::sync::Arc::new(Ford)));
    app.insert_resource(engine_world::Water(std::sync::Arc::new(Ford)));
    let me = fighter(
        &mut app,
        DVec3::new(-9.0, 0.0, 0.0),
        Vec3::X,
        Faction::ENEMY,
        NpcSkills::default(),
        NpcWeapon::default(),
    );
    app.world.entity_mut(me).insert(AnimationParams::default());
    app.update();
    let to = DVec3::new(9.0, 0.0, 0.0);
    app.world.get_mut::<NpcBrain>(me).unwrap().order = Some(NpcOrder::MoveTo { at: to });
    let mut cursor = app
        .world
        .resource::<Messages<engine_world::WaterDisturbance>>()
        .get_cursor();
    let (mut splashes, mut deepest, mut fastest_dry) = (0, 0.0f32, 0.0f32);
    let mut downstream = 0.0f64;
    let mut last = app.world.get::<Transform>(me).unwrap().translation;
    for _ in 0..60 * 30 {
        app.update();
        let p = app.world.get::<Transform>(me).unwrap().translation;
        let speed = ((p - last).with_y(0.0).length() * 60.0) as f32;
        last = p;
        let wade = app.world.get::<AnimationParams>(me).unwrap().get("wade");
        deepest = deepest.max(wade);
        if p.x.abs() < 2.0 {
            downstream = downstream.max(p.z);
            assert!(speed < 1.2, "wading as fast as on dry land: {speed} at {p}");
        } else if p.x.abs() > 6.0 {
            fastest_dry = fastest_dry.max(speed);
            assert_eq!(wade, 0.0, "wading on the bank at {p}");
        }
        splashes += cursor
            .read(
                app.world
                    .resource::<Messages<engine_world::WaterDisturbance>>(),
            )
            .filter(|d| d.source == Some(me))
            .count();
        // There: it would wander off after.
        if p.distance(to) < 1.5 {
            break;
        }
    }
    let end = app.world.get::<Transform>(me).unwrap().translation;
    eprintln!(
        "end {end:.2}, deepest wade {deepest:.2}, splashes {splashes}, downstream {downstream:.2}, dry top {fastest_dry:.2}"
    );
    assert!(end.distance(to) < 1.5, "never got across: {end}");
    assert!(
        deepest > 0.25 && deepest < 0.4,
        "wade {deepest} for 0.55 m of water"
    );
    assert!(splashes >= 6, "{splashes} splashes");
    assert!(
        downstream > 0.05,
        "the current never carried it: {downstream}"
    );
}
