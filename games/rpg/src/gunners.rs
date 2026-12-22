//! Gunners (round 20; wiki play/difficulty.md: "The same ladder holds for every kind of enemy:
//! fighters, archers, gunners ..."; crafting/tinkering.md: firearms "rare and expensive away
//! from Tessara and Orravell").
//!
//! People who fight with a firearm are the NPC module's riflemen (they shoulder it, wind a shot
//! up, fire, change cover); this game makes the gun theirs and the shot this world's:
//!
//! * **The gun in their hands** is this world's walnut-and-iron carbine ([`crate::guns`]), not
//!   the animation module's polymer rifle: its parts go in place of the rifle's (and go with
//!   them when the loadout changes).
//! * **A powder gun** fires once and loads again: a highwayman's carbine ([`powder_carbine`])
//!   waits out a load between shots, and the reload is played after each.
//! * **Their shots** throw the same flash, sparks, white smoke and streak as the hero's, and the
//!   ball meets what it meets (a puff of dust and splinters, sparks from stone, a lantern
//!   shattered); a ball cracking past near the hero makes them flinch.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::animation::{AnimationParams, AnimationTrigger};
use engine::world::combat::{ItemClass, Loadout};
use engine::world::{ProjectileTrace, StoryEvent};
use engine_anim::fighter::Armed;
use engine_movement::CameraFx;
use engine_npc::NpcWeapon;
use serde_json::{Value, json};

use crate::archery::{self as bows, Met, Missile};
use crate::flow::hero;

/// Traces faster than this are shots (arrows and thrown things are slower), m/s.
const SHOT_MPS: f32 = 250.0;
/// A ball passing the hero nearer than this makes them flinch, m.
const CRACK_M: f64 = 1.3;
const CRACK_TRAUMA: f32 = 0.22;
/// A powder gunner starts loading again this long after a shot, s.
const LOAD_AFTER_S: f32 = 0.35;

/// A powder carbine as the NPC module fights with it: one heavy, slow ball, then a load.
pub fn powder_carbine() -> NpcWeapon {
    NpcWeapon {
        damage: 40.0,
        range: 60.0,
        windup: 0.7,
        recovery: 0.4,
        cooldown: 4.2,
        spread_deg: 6.0,
        projectile_speed: 350.0,
        ..NpcWeapon::carbine()
    }
}

/// A gunner's carbine in hand: its parts and muzzle (this world's gun in place of the
/// animation module's rifle).
#[derive(Component, Debug, Clone)]
pub struct GunDrawn {
    pub parts: Vec<Entity>,
    pub muzzle: Entity,
}

/// A powder gunner: loads again after each shot.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct PowderGun {
    load_in: Option<f32>,
}

fn holds_gun(l: &Loadout) -> bool {
    l.main == ItemClass::Firearm || l.off == ItemClass::Firearm
}

/// Puts this world's carbine in every gunner's hands in place of the animation module's rifle
/// (`Update`, exclusive).
fn refit(world: &mut World) {
    let h = hero(world);
    let todo: Vec<(Entity, Vec<Entity>, bool)> = world
        .query::<(Entity, &Armed, Option<&GunDrawn>)>()
        .iter(world)
        .filter(|(e, a, drawn)| {
            Some(*e) != h && holds_gun(&a.loadout) && drawn.is_none_or(|d| d.parts != a.props)
        })
        .map(|(e, a, _)| (e, a.props.clone(), a.loadout.two_handed))
        .collect();
    for (e, old, long) in todo {
        for p in old {
            if let Ok(p) = world.get_entity_mut(p) {
                p.despawn();
            }
        }
        let (parts, muzzle) = crate::guns::build_gun(world, e, long);
        crate::guns::hold_gun(world, e, long);
        if let Some(mut a) = world.get_mut::<Armed>(e) {
            a.props = parts.clone();
        }
        world.entity_mut(e).insert(GunDrawn { parts, muzzle });
    }
}

/// Their shots: the flash and smoke at the muzzle, the streak, what the ball meets, a crack
/// past the hero; a powder gun's reload after (`Update`, exclusive).
fn their_shots(world: &mut World, mut seen: Local<MessageCursor<ProjectileTrace>>) {
    let traces: Vec<ProjectileTrace> = match world.get_resource::<Messages<ProjectileTrace>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    let dt = world.resource::<Time>().delta_secs();
    let h = hero(world);
    for tr in traces {
        let Some(s) = tr.shooter else { continue };
        if Some(s) == h || tr.speed < SHOT_MPS {
            continue;
        }
        let Some(muzzle) = world.get::<GunDrawn>(s).map(|d| d.muzzle) else {
            continue;
        };
        let from = world
            .get::<GlobalTransform>(muzzle)
            .map_or(tr.from, |g| g.translation());
        let dir = (tr.to - from).normalize_or(DVec3::NEG_Z).as_vec3();
        crate::guns::flash(world, from, dir);
        crate::guns::trail(world, from, tr.to);
        // What the ball met at its end, as the hero's ball meets it.
        let back = tr.to - dir.as_dvec3() * 0.4;
        let on = tr.to + dir.as_dvec3() * 0.3;
        match bows::strike_path(world, s, Missile::Ball, None, back, on) {
            Some((
                at,
                Met::Thing {
                    entity,
                    normal,
                    hard,
                    ..
                },
            )) => crate::guns::hit_thing(world, s, entity, at, dir, normal, hard),
            Some((_, Met::Lamp(l))) => crate::guns::shatter(world, l, s),
            _ => {}
        }
        if let Some(h) = h {
            crack_past(world, h, s, from, tr.to);
        }
        if let Some(mut p) = world.get_mut::<PowderGun>(s) {
            p.load_in = Some(LOAD_AFTER_S);
        }
    }
    // A powder gunner loads after each shot.
    let loads: Vec<Entity> = world
        .query::<(Entity, &mut PowderGun)>()
        .iter_mut(world)
        .filter_map(|(e, mut p)| {
            let left = p.load_in? - dt;
            if left <= 0.0 {
                p.load_in = None;
                Some(e)
            } else {
                p.load_in = Some(left);
                None
            }
        })
        .collect();
    for e in loads {
        world.write_message(AnimationTrigger {
            entity: e,
            name: "reload".into(),
        });
    }
}

/// A ball from `from` to `to` passing near the hero `h`: they flinch, and the story hears they
/// were shot at.
fn crack_past(world: &mut World, h: Entity, shooter: Entity, from: DVec3, to: DVec3) {
    let Some(chest) = world
        .get::<Transform>(h)
        .map(|t| t.translation + DVec3::Y * 0.4)
    else {
        return;
    };
    let (near, _) = bows::nearest(from, to, chest, chest);
    if near > CRACK_M {
        return;
    }
    let mut q = world.query::<&mut CameraFx>();
    for mut fx in q.iter_mut(world) {
        fx.trauma = fx.trauma.max(CRACK_TRAUMA);
    }
    world.write_message(StoryEvent {
        kind: "shot_at".into(),
        actor: Some(shooter),
        target: Some(h),
        amount: near,
        ..Default::default()
    });
}

/// Makes `e` a powder gunner: the NPC module's rifleman with a powder carbine, loading after
/// each shot.
pub fn arm_with_powder(world: &mut World, e: Entity) {
    world
        .entity_mut(e)
        .insert((powder_carbine(), PowderGun::default()));
}

/// `rpg.gunner_fire`: the gunner `id` shoulders their gun and fires it at `at` now (a scene's
/// shot; in play the NPC module fires when its brain does).
fn gunner_fire(world: &mut World, args: &Value) -> Result<Value, String> {
    let e = engine::core::registry::resolve_entity(world, &args["id"])?;
    let at = args["at"]
        .as_array()
        .and_then(|a| {
            Some(DVec3::new(
                a.first()?.as_f64()?,
                a.get(1)?.as_f64()?,
                a.get(2)?.as_f64()?,
            ))
        })
        .ok_or("at: [x, y, z]")?;
    let muzzle = world
        .get::<GunDrawn>(e)
        .map(|d| d.muzzle)
        .ok_or("no gun drawn")?;
    let from = world
        .get::<GlobalTransform>(muzzle)
        .map(|g| g.translation())
        .ok_or("no muzzle")?;
    let mut params = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    params.set("aim", 1.0);
    world.entity_mut(e).insert(params);
    world.write_message(AnimationTrigger {
        entity: e,
        name: "fire".into(),
    });
    let speed = world
        .get::<NpcWeapon>(e)
        .map_or(350.0, |w| w.projectile_speed);
    world.write_message(ProjectileTrace {
        from,
        to: at,
        radius: 0.006,
        speed,
        shooter: Some(e),
    });
    Ok(json!({"from": [from.x, from.y, from.z], "to": [at.x, at.y, at.z]}))
}

pub fn register(app: &mut App) {
    app.add_message::<ProjectileTrace>()
        .add_message::<AnimationTrigger>()
        .add_message::<StoryEvent>()
        .add_systems(Update, (refit, their_shots).chain())
        .register_api(
            "rpg.gunner_fire",
            "A gunner fires their gun now (scenes): {id, at: [x,y,z]} -> {from, to}.",
            r#"{"id": 0, "at": [0, 1.2, 0]}"#,
            |world, args: Value| gunner_fire(world, &args),
        );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_powder_carbine_hits_hard_and_waits_out_a_load() {
        let p = powder_carbine();
        let modern = NpcWeapon::carbine();
        assert!(p.damage > modern.damage * 2.0);
        assert!(p.cooldown >= 4.0, "a load between shots");
        assert!(p.projectile_speed > SHOT_MPS && p.projectile_speed < 400.0);
        assert_eq!(p.style, modern.style);
    }
}
