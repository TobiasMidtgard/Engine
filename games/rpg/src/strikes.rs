//! The hero's blade on people and beasts. The movement module swings the hero's weapon and lands
//! its strikes only on bodies with its own `Fighter`; the Valley's people, robbers and wolves
//! are the NPC module's bodies and have none, so a swing at them found nothing (found by the
//! Magic thread, 2026-12-22). Here, the moment the hero's swing comes out (its `Strike` phase),
//! every such body in the blade's reach and arc takes the blow: the rules' melee damage
//! ([`CharacterStats::melee_damage`]), of the main-hand weapon's first damage kind (fists
//! Blunt), from the hero. Where a module judges melee (the combat module), it goes as a
//! [`MeleeContact`] and comes back as the one judged `DamageEvent`, on the struck part with its
//! armour; otherwise as the `DamageEvent` itself. Companions and the hidden are never struck,
//! nor the dead. The hero's own `Fighter` hits as hard as the rules say too.

use engine::prelude::*;
use engine::world::combat::{ItemClass, MeleeContact, MeleeJudge};
use engine::world::physics::CharacterController;
use engine::world::{DamageEvent, DamageKind};
use engine_movement::combat::{AttackPhase, CombatState, Fighter};
use engine_movement::mover::Mover;
use engine_npc::companion::Companion;
use engine_npc::{Animal, NpcBrain};
use engine_rpg::items::{CharacterStats, Slot};
use engine_rpg::{Belongings, RpgRecords};

use crate::flow::hero;
use crate::people::Person;

/// A body's radius when it has no controller to say, m.
const BODY_R: f32 = 0.35;
/// The most bodies one swing strikes.
const MAX_STRUCK: usize = 2;
/// How far above or below the hero's feet a struck body's may be, m.
const REACH_UP_M: f64 = 1.5;

/// What the hero's main hand strikes with: its class and the kind of damage it does.
pub fn main_hand(world: &World, h: Entity) -> (ItemClass, DamageKind) {
    let (Some(bag), Some(records)) = (
        world.get::<Belongings>(h),
        world.get_resource::<RpgRecords>(),
    ) else {
        return (ItemClass::None, DamageKind::Blunt);
    };
    bag.worn(records)
        .find(|(_, d)| d.slots.contains(&Slot::MainHand))
        .map_or((ItemClass::None, DamageKind::Blunt), |(_, d)| {
            (
                d.class,
                d.damage_kinds.first().copied().unwrap_or(DamageKind::Blunt),
            )
        })
}

/// What the weapon in the hero's main hand weighs, kg (none: a bare fist).
fn main_hand_kg(world: &World, h: Entity) -> Option<f32> {
    let records = world.get_resource::<RpgRecords>()?;
    let bag = world.get::<Belongings>(h)?;
    bag.worn(records)
        .find(|(_, d)| d.slots.contains(&Slot::MainHand))
        .map(|(_, d)| d.weight_kg)
}

/// Whether the hero's swing may strike `e`: a person or a beast the NPC module moves (not a
/// movement `Fighter`, which that module strikes), awake or not, not a companion, not hidden,
/// not dead.
fn strikeable(world: &World, e: Entity, h: Entity) -> bool {
    e != h
        && (world.get::<Person>(e).is_some()
            || world.get::<NpcBrain>(e).is_some()
            || world.get::<Animal>(e).is_some())
        && world.get::<Fighter>(e).is_none()
        && world.get::<Companion>(e).is_none()
        && !crate::bodies::hidden(world, e)
        && crate::bodies::body(world, e) != Some("dead")
}

/// The bodies a swing in `dir` from the hero's feet at `feet` reaches: within `reach` of their
/// surface, inside the `arc_deg` swing, nearest first.
pub fn in_swing(
    bodies: &[(Entity, DVec3, f32)],
    feet: DVec3,
    dir: Vec3,
    reach: f32,
    arc_deg: f32,
) -> Vec<(Entity, DVec3)> {
    let half_arc = (arc_deg.to_radians() * 0.5).cos();
    let mut hit: Vec<(Entity, DVec3, f32)> = bodies
        .iter()
        .filter_map(|&(e, p, r)| {
            let to = (p - feet).with_y(0.0).as_vec3();
            let d = to.length();
            if d - r > reach || (p.y - feet.y).abs() > REACH_UP_M {
                return None;
            }
            if d > 0.5 && to.normalize_or_zero().dot(dir) < half_arc {
                return None;
            }
            Some((e, p, d))
        })
        .collect();
    hit.sort_by(|a, b| a.2.total_cmp(&b.2));
    hit.into_iter()
        .take(MAX_STRUCK)
        .map(|(e, p, _)| (e, p))
        .collect()
}

/// Lands the hero's swing on the bodies the movement module doesn't strike (`Update`).
fn hero_strikes(world: &mut World, mut was: Local<Option<AttackPhase>>) {
    let Some(h) = hero(world) else { return };
    let phase = world
        .get::<CombatState>(h)
        .and_then(|c| c.attack)
        .map(|a| a.phase);
    let began = phase == Some(AttackPhase::Strike) && *was != Some(AttackPhase::Strike);
    *was = phase;
    let damage = world
        .get::<CharacterStats>(h)
        .map_or(0.0, |s| s.melee_damage);
    // The hero's Fighter (what the movement module strikes other fighters with) hits as the
    // rules say.
    if damage > 0.0
        && let Some(mut f) = world.get_mut::<Fighter>(h)
        && f.damage != damage
    {
        f.damage = damage;
    }
    if !began || damage <= 0.0 {
        return;
    }
    let Some(attack) = world.get::<CombatState>(h).and_then(|c| c.attack) else {
        return;
    };
    let Some(f) = world.get::<Fighter>(h).cloned() else {
        return;
    };
    let Some(mid) = world.get::<Transform>(h).map(|t| t.translation) else {
        return;
    };
    let feet = mid - DVec3::Y * 0.95;
    let dir = if attack.dir.length_squared() > 0.5 {
        attack.dir
    } else {
        world.get::<Mover>(h).map_or(Vec3::NEG_Z, |m| m.facing)
    };
    let bodies: Vec<(Entity, DVec3, f32)> = {
        let mut q = world.query::<(Entity, &Transform, Option<&CharacterController>)>();
        q.iter(world)
            .map(|(e, t, c)| (e, t.translation, c.map_or(BODY_R, |c| c.radius)))
            .filter(|(_, p, _)| p.distance(feet) < 6.0)
            .collect()
    };
    // Anyone in the swing at all (a movement fighter too): the blow lands, and spends itself
    // on them rather than on the world around (`power`).
    let landed = {
        let all: Vec<(Entity, DVec3, f32)> = bodies
            .iter()
            .copied()
            .filter(|(e, _, _)| *e != h && world.get::<Companion>(*e).is_none())
            .filter(|(e, _, _)| {
                world.get::<Person>(*e).is_some()
                    || world.get::<NpcBrain>(*e).is_some()
                    || world.get::<Animal>(*e).is_some()
                    || world.get::<Fighter>(*e).is_some()
            })
            .collect();
        !in_swing(&all, feet, dir, f.reach, f.arc_deg).is_empty()
    };
    let weight = engine_rpg::power::swing_weight(
        main_hand_kg(world, h),
        attack.kind == engine::world::AttackKind::Dash,
    );
    world.write_message(crate::power::Swung {
        who: h,
        at: feet + dir.as_dvec3() * f64::from(f.reach * 0.85),
        dir,
        weight,
        landed,
        fall_mps: 0.0,
    });
    let bodies: Vec<(Entity, DVec3, f32)> = bodies
        .into_iter()
        .filter(|(e, _, _)| strikeable(world, *e, h))
        .collect();
    let struck = in_swing(&bodies, feet, dir, f.reach, f.arc_deg);
    if struck.is_empty() {
        return;
    }
    let (item, kind) = main_hand(world, h);
    let judged = world.contains_resource::<MeleeJudge>();
    // A torch lit in the off hand burns them too (`torch`).
    crate::torch::burn_struck(world, h, &struck, dir);
    for (e, p) in struck {
        let blow = DamageEvent {
            target: e,
            amount: damage,
            kind,
            point: p + DVec3::Y * 1.1,
            impulse: dir * f.knockback,
            source: Some(h),
        };
        if judged {
            world.write_message(MeleeContact {
                blow,
                item,
                off_hand: false,
                entry: None,
                edge_dir: None,
                bone: None,
            });
        } else {
            world.write_message(blow);
        }
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Update, hero_strikes);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swing_strikes_the_nearest_in_reach_and_arc() {
        let w = |i: u32| Entity::from_raw_u32(i).unwrap();
        let bodies = [
            (w(1), DVec3::new(0.0, 0.0, -1.5), 0.35), // straight ahead
            (w(2), DVec3::new(1.4, 0.0, -1.0), 0.35), // ahead and right, in the arc
            (w(3), DVec3::new(0.0, 0.0, 1.5), 0.35),  // behind
            (w(4), DVec3::new(0.0, 0.0, -4.0), 0.35), // too far
            (w(5), DVec3::new(0.0, 3.0, -1.0), 0.35), // on the floor above
            (w(6), DVec3::new(-0.6, 0.0, -1.2), 0.5), // ahead and left, a wolf
        ];
        let hit = in_swing(&bodies, DVec3::ZERO, Vec3::NEG_Z, 1.6, 100.0);
        let ids: Vec<Entity> = hit.iter().map(|h| h.0).collect();
        assert_eq!(ids.len(), MAX_STRUCK);
        assert!(ids.contains(&w(6)) && ids.contains(&w(1)), "{ids:?}");
        let wide = in_swing(&bodies, DVec3::ZERO, Vec3::NEG_Z, 1.6, 120.0);
        assert!(!wide.iter().any(|h| [w(3), w(4), w(5)].contains(&h.0)));
    }
}
