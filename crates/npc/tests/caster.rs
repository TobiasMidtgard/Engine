//! Casters: a fighter whose weapon is spells (`NpcWeapon::spells`) keeps its range like an
//! archer, telegraphs each cast as a spell with the `cast` cue, lets nothing fly from this
//! crate (the magic module casts as the wind-up ends), holds nothing in its hands, wards off
//! shots and spells, and steps back from a foe that comes close.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::*;
use engine_world::animation::AnimationTrigger;
use engine_world::combat::Loadout;
use engine_world::locomotion::LocomotionState;
use engine_world::{AttackEvent, AttackKind, DamageEvent, ProjectileTrace, WorldPlugin};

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

fn facing(at: DVec3, face: Vec3) -> Transform {
    let mut t = Transform::from_translation(at);
    t.look_to(face, Vec3::Y);
    t
}

fn caster(app: &mut App, at: DVec3, face: Vec3, weapon: NpcWeapon) -> Entity {
    app.world
        .spawn((
            facing(at, face),
            Npc::default(),
            Faction::ENEMY,
            NpcSkills::veteran(),
            weapon,
        ))
        .id()
}

/// A stand-in player that stands where it is put.
fn dummy(app: &mut App, at: DVec3) -> Entity {
    app.world
        .spawn((
            facing(at, Vec3::Z),
            Faction::PLAYER,
            LocomotionState::default(),
        ))
        .id()
}

#[test]
fn a_caster_telegraphs_spells_and_lets_the_magic_module_cast_them() {
    let mut app = app();
    let me = caster(&mut app, DVec3::ZERO, Vec3::NEG_Z, NpcWeapon::spells());
    let foe = dummy(&mut app, DVec3::new(0.0, 0.0, -11.0));
    let mut attacks = app.world.resource::<Messages<AttackEvent>>().get_cursor();
    let mut cues = app
        .world
        .resource::<Messages<AnimationTrigger>>()
        .get_cursor();
    let mut traces = app
        .world
        .resource::<Messages<ProjectileTrace>>()
        .get_cursor();
    let mut blows = app.world.resource::<Messages<DamageEvent>>().get_cursor();
    let (mut spells, mut other_kinds, mut casts, mut aims, mut shot, mut hurt) = (0, 0, 0, 0, 0, 0);
    // Each wind-up that runs its course and the aim it ends with (where magic casts to).
    let (mut was_winding, mut landed, mut aimed_near) = (None::<(f64, DVec3)>, 0, 0);
    for _ in 0..(12.0 * 60.0) as usize {
        app.update();
        let msgs = app.world.resource::<Messages<AttackEvent>>();
        for ev in attacks.read(msgs).filter(|e| e.attacker == me) {
            if ev.kind == AttackKind::Spell {
                spells += 1;
                assert_eq!(ev.target, Some(foe));
                assert!((ev.reach - 16.0).abs() < 1e-3, "reach {}", ev.reach);
            } else {
                other_kinds += 1;
            }
        }
        let msgs = app.world.resource::<Messages<AnimationTrigger>>();
        for t in cues.read(msgs).filter(|t| t.entity == me) {
            match t.name.as_str() {
                "cast" => casts += 1,
                "aim" | "draw" | "fire" | "loose" | "reload" => aims += 1,
                _ => {}
            }
        }
        let msgs = app.world.resource::<Messages<ProjectileTrace>>();
        shot += traces.read(msgs).filter(|t| t.shooter == Some(me)).count();
        let msgs = app.world.resource::<Messages<DamageEvent>>();
        hurt += blows.read(msgs).filter(|d| d.source == Some(me)).count();
        let combat = app.world.get::<NpcCombat>(me).unwrap();
        let now = app.world.get::<NpcClock>(me).unwrap().now;
        match (was_winding, combat.phase) {
            (_, AttackPhase::Windup { hit_at, aim, .. }) => was_winding = Some((hit_at, aim)),
            (Some((hit_at, aim)), AttackPhase::Recovery { .. }) => {
                // Left on time, into the recovery: magic casts now.
                assert!(
                    now >= hit_at - 1e-6,
                    "left the wind-up early at {now} < {hit_at}"
                );
                landed += 1;
                if aim.distance(DVec3::new(0.0, 1.0, -11.0)) < 1.5 {
                    aimed_near += 1;
                }
                was_winding = None;
            }
            (Some(_), _) => was_winding = None,
            _ => {}
        }
    }
    let stats = app.world.get::<NpcCombat>(me).unwrap().stats;
    assert!(spells >= 2, "spells telegraphed: {spells}, {stats:?}");
    assert_eq!(other_kinds, 0, "every attack is a spell");
    assert_eq!(casts, spells, "a cast cue with every spell");
    assert_eq!(aims, 0, "no bow or gun cues");
    assert!(landed >= 2, "wind-ups that ran their course: {landed}");
    assert_eq!(aimed_near, landed, "every cast aimed at the foe's body");
    assert_eq!(shot, 0, "nothing flies from this crate");
    assert_eq!(hurt, 0, "the magic module deals the damage");
    // Slow casts: about one every cooldown (2.2 s) at most.
    assert!(spells <= 7, "{spells} spells in 12 s");
    // Its range: it doesn't walk up to the foe.
    let at = app.world.get::<Transform>(me).unwrap().translation;
    let gap = DVec2::new(at.x, at.z + 11.0).length();
    assert!(gap > 5.0, "closed to {gap:.1} m");
}

#[test]
fn a_caster_holds_nothing_and_counts_as_no_bow_or_gun() {
    let w = NpcWeapon::spells();
    assert_eq!(
        engine_npc::intent_body::loadout_of(&w),
        Some(Loadout::default())
    );
    assert_eq!(NpcWeapon::preset("spells"), Some(w));
    assert!(w.spell && w.can_block && w.style == WeaponStyle::Ranged);
    assert!(!NpcWeapon::bow().spell && !NpcWeapon::sword().spell);
    // A little farther off than an archer of the same range would stand.
    assert!(w.ideal_range() > 8.0 && w.ideal_range() < 10.0);
}

#[test]
fn a_caster_backs_off_from_a_foe_that_comes_close() {
    let mut app = app();
    let me = caster(&mut app, DVec3::ZERO, Vec3::NEG_Z, NpcWeapon::spells());
    let foe = dummy(&mut app, DVec3::new(0.0, 0.0, -2.0));
    let mut closest = f64::MAX;
    for _ in 0..(6.0 * 60.0) as usize {
        app.update();
        // The foe keeps where it is.
        app.world.get_mut::<Transform>(foe).unwrap().translation = DVec3::new(0.0, 0.0, -2.0);
        let at = app.world.get::<Transform>(me).unwrap().translation;
        closest = closest.min(DVec2::new(at.x, at.z + 2.0).length());
    }
    let at = app.world.get::<Transform>(me).unwrap().translation;
    let gap = DVec2::new(at.x, at.z + 2.0).length();
    // Back to its range, on its own side of the foe (not round past it).
    assert!(gap > 6.0, "still {gap:.1} m from the foe");
    assert!(at.z > -2.0, "went round past the foe to {at}");
    assert!(closest > 1.5, "went in to {closest:.1} m");
    // A swordsman in its place goes in.
    let mut app = self::app();
    let sword = caster(&mut app, DVec3::ZERO, Vec3::NEG_Z, NpcWeapon::sword());
    let foe = dummy(&mut app, DVec3::new(0.0, 0.0, -2.0));
    for _ in 0..(4.0 * 60.0) as usize {
        app.update();
        app.world.get_mut::<Transform>(foe).unwrap().translation = DVec3::new(0.0, 0.0, -2.0);
    }
    let at = app.world.get::<Transform>(sword).unwrap().translation;
    assert!(
        DVec2::new(at.x, at.z + 2.0).length() < 2.5,
        "the swordsman should close in, at {at}"
    );
}

/// How often a still fighter with `weapon` has its guard (a block, a ward) up as `n` incoming
/// `kind` attacks land, and how often it dodged instead.
fn guarded(weapon: NpcWeapon, kind: AttackKind, n: usize) -> (u32, u32) {
    let mut app = app();
    let me = caster(&mut app, DVec3::ZERO, Vec3::NEG_Z, weapon);
    app.world.get_mut::<Npc>(me).unwrap().active = false;
    let foe = dummy(&mut app, DVec3::new(0.0, 0.0, -12.0));
    app.update_n(60);
    let (mut warded, mut dodged) = (0, 0);
    for _ in 0..n {
        app.world.write_message(AttackEvent {
            attacker: foe,
            target: Some(me),
            windup_secs: 0.8,
            reach: 16.0,
            kind,
        });
        app.update_n(47);
        let now = app.world.get::<NpcClock>(me).unwrap().now;
        let c = app.world.get::<NpcCombat>(me).unwrap();
        if c.is_blocking(now) {
            warded += 1;
        } else if c.is_dodging(now) {
            dodged += 1;
        }
        app.update_n(60);
    }
    (warded, dodged)
}

#[test]
fn a_caster_wards_off_spells_and_shots_where_an_archer_can_only_dodge() {
    let (warded, _) = guarded(NpcWeapon::spells(), AttackKind::Spell, 12);
    assert!(warded >= 6, "warded {warded} of 12 spells");
    let (warded, _) = guarded(NpcWeapon::spells(), AttackKind::Ranged, 12);
    assert!(warded >= 6, "warded {warded} of 12 shots");
    let (warded, dodged) = guarded(NpcWeapon::bow(), AttackKind::Spell, 12);
    assert_eq!(warded, 0, "an archer has no ward");
    assert!(dodged > 0, "an archer dodges");
}
