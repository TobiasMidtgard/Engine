//! The torch in hand (round 19; wiki play/combat.md, Loadouts: "Weapon and torch: Light, fire on
//! every off-hand swing, and animals that keep their distance").
//!
//! A pitch torch worn in the off hand is held up, lit, while the weapons are out and whenever
//! it is dark (night, a cellar, a cave, a barrow); in a dungeon a torch in the pack is carried
//! anyway ([`crate::delve`]). The arm is the animation module's torch carry (held up ahead at
//! the shoulder); the torch is the fire module's own ([`Lamp::torch`]) in the left fist: its
//! flame streams back as it is carried and flares when it is swung, it smokes, it lights the
//! way (and lights the hero up for anyone looking, [`crate::sneak`]), and it burns down in
//! forty minutes, when the next torch in the pack is lit from it.
//!
//! * **Fire on every swing**: whoever the hero's swing strikes takes the torch's fire too (its
//!   `fire_damage`, more with the Off hand skill; [`burn_struck`]), a beast struck runs from
//!   it, and whatever burns in the swing's way (straw, a butt, a hay bale) is set alight.
//! * **Beasts keep their distance**: wolves, boars, bears, foxes and rats that come within
//!   [`FEAR_M`] of the flame turn and run from it.
//! * **It lights lamps**: a lantern, candle or torch held to its flame catches.
//!
//! Story events `torch_burned` (actor the hero, target who was burned) and `torch_spent` (a
//! torch burned down).

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::animation::AnimationParams;
use engine::world::combat::{ItemClass, Loadout};
use engine::world::interior::Indoors;
use engine::world::{
    Combustible, DamageEvent, DamageKind, GameClock, IgniteRequest, MindEffect, MindKind,
    StoryEvent,
};
use engine_anim::BoneAttachment;
use engine_anim::build::humanoid::CARRY_TORCH;
use engine_anim::build::weapons::{GRIP, HANDLE_AXIS};
use engine_fire::lamps::{Lamp, lamp_meshes};
use engine_npc::companion::Companion;
use engine_npc::{Animal, Species};
use engine_rpg::items::Slot;
use engine_rpg::{Belongings, RpgRecords};
use engine_ui::screens::ScreenRegistry;
use engine_ui::toast::{self, ToastKind};
use serde_json::{Value, json};

use crate::flow::hero;

/// The torch the hero holds (the delve's torch too).
pub const TORCH: &str = "pitch_torch";
/// Beasts this close to the flame run from it, m.
pub const FEAR_M: f64 = 6.0;
/// Each fright lasts this long, and is sent again this often while they are near, s.
const FEAR_S: f32 = 1.5;
const FEAR_EVERY_S: f32 = 0.5;
/// A beast struck by the torch runs this long, s.
const BURNED_FEAR_S: f32 = 4.0;
/// A lamp's wick this close to the torch's flame catches, m.
const TOUCH_M: f64 = 0.35;
/// What burns within this of the swing's sweep, m, is set alight.
const SWING_LIGHTS_M: f64 = 1.1;
/// How high the torch's flame sweeps through a swing, over the feet, m.
const SWEEP_Y: f64 = 1.15;
/// The torch's light at a full flame, lumens (a carried pitch torch, the animation module's).
const TORCH_LM: f32 = 420.0;
/// The fire module's torch is held at its origin; the fist holds it this far below that along
/// the handle (so its head stands where the animation module's carried torch has it), m.
const HELD_BELOW_M: f32 = 0.07;
/// The torch's fire on a body when its record says none.
const FIRE_DAMAGE: f32 = 8.0;

/// The torch lit in someone's fist.
#[derive(Component, Debug, Clone, Copy)]
pub struct HandTorch {
    pub by: Entity,
}

/// The hero's torch: the one in hand, and the resin left in it (kept while it is put away).
#[derive(Resource, Debug, Clone, Copy)]
pub struct TorchHand {
    pub lamp: Option<Entity>,
    pub fuel_secs: f32,
    fear_in: f32,
    touch_in: f32,
}

impl Default for TorchHand {
    fn default() -> Self {
        Self {
            lamp: None,
            fuel_secs: Lamp::torch().fuel_secs,
            fear_in: 0.0,
            touch_in: 0.0,
        }
    }
}

/// Whether `h` wears a torch in the off hand.
pub fn in_off_hand(world: &World, h: Entity) -> bool {
    let (Some(bag), Some(records)) = (
        world.get::<Belongings>(h),
        world.get_resource::<RpgRecords>(),
    ) else {
        return false;
    };
    bag.worn(records)
        .any(|(s, d)| d.class == ItemClass::Torch && s.worn == Some(Slot::OffHand))
}

/// Whether it is dark where the hero is (night, a cellar, a cave, a barrow).
fn dark_here(world: &World) -> bool {
    let hour = world.get_resource::<GameClock>().map_or(12.0, |c| c.hour());
    let room = world
        .get_resource::<Indoors>()
        .map_or("", |i| i.focus_room.as_str());
    crate::lamps::dark(hour, room)
}

/// Whether the hero's hands are full with the weapons out (a two-handed weapon, a shield), so
/// no torch can be held up.
pub fn hands_full(world: &World, h: Entity) -> bool {
    let out = world
        .get_resource::<crate::archery::Arms>()
        .is_some_and(|a| a.out);
    out && world
        .get::<Loadout>(h)
        .is_some_and(|l| l.two_handed || l.off == ItemClass::Shield)
}

/// Whether the hero holds up the torch they wear in the off hand: with the weapons out, or in
/// the dark.
pub fn wants(world: &World, h: Entity) -> bool {
    if !in_off_hand(world, h) {
        return false;
    }
    let out = world
        .get_resource::<crate::archery::Arms>()
        .is_some_and(|a| a.out);
    out || dark_here(world)
}

/// The hero's torch, lit in hand: the lamp and where its flame stands.
pub fn lit_torch(world: &World) -> Option<(Entity, DVec3)> {
    let lamp = world.get_resource::<TorchHand>()?.lamp?;
    if !world.get::<Lamp>(lamp).is_some_and(|l| l.lit) {
        return None;
    }
    Some((lamp, crate::lamps::flame_at(world, lamp)?))
}

/// The torch's fire on whoever a swing strikes: its record's `fire_damage`, a tenth more for
/// every ten points of Off hand.
fn fire_damage(world: &World, h: Entity) -> f32 {
    let base = world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.items.get(TORCH))
        .map_or(FIRE_DAMAGE, |d| {
            if d.fire_damage > 0.0 {
                d.fire_damage
            } else {
                FIRE_DAMAGE
            }
        });
    let skill = world
        .get::<engine_rpg::Skills>(h)
        .map_or(0, |s| s.level("off_hand"));
    base * (1.0 + skill.min(100) as f32 / 100.0)
}

/// The torch's fire on the bodies the hero's swing struck (`strikes`): fire damage, and a
/// beast struck runs from the flame.
pub fn burn_struck(world: &mut World, h: Entity, struck: &[(Entity, DVec3)], dir: Vec3) {
    if struck.is_empty() || lit_torch(world).is_none() {
        return;
    }
    let amount = fire_damage(world, h);
    for &(e, p) in struck {
        world.write_message(DamageEvent {
            target: e,
            amount,
            kind: DamageKind::Fire,
            point: p + DVec3::Y * 1.2,
            impulse: dir * 0.5,
            source: Some(h),
        });
        if world.get::<Animal>(e).is_some() {
            world.write_message(MindEffect {
                target: e,
                kind: MindKind::Fear,
                secs: BURNED_FEAR_S,
                source: Some(h),
            });
        }
        world.write_message(StoryEvent {
            kind: "torch_burned".into(),
            actor: Some(h),
            target: Some(e),
            item: TORCH.into(),
            amount: f64::from(amount),
            ..Default::default()
        });
    }
}

/// The torch in the hero's fist while the arm holds it up (the `carry_torch` the delve or
/// [`wants`] asks for), put out and away when it comes down; its resin kept between, and the
/// next torch lit when one burns down (`Update`, after the delve's hands).
fn hold_torch(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let up = world
        .get::<AnimationParams>(h)
        .is_some_and(|p| p.get(CARRY_TORCH) > 0.5)
        && world
            .get::<Belongings>(h)
            .is_some_and(|b| b.count(TORCH) > 0);
    let mut hand = *world.resource::<TorchHand>();
    let alive = hand.lamp.filter(|l| world.get_entity(*l).is_ok());
    if let Some(l) = alive {
        let fuel = world.get::<Lamp>(l).map_or(0.0, |x| x.fuel_secs);
        hand.fuel_secs = fuel.max(0.0);
        if fuel <= 0.0 {
            // Burned down: one torch fewer, and the next starts full.
            world.entity_mut(l).despawn();
            hand.lamp = None;
            hand.fuel_secs = Lamp::torch().fuel_secs;
            let left = world.get_mut::<Belongings>(h).map_or(0, |mut b| {
                let _ = b.remove(TORCH, 1);
                b.count(TORCH)
            });
            world.write_message(StoryEvent {
                kind: "torch_spent".into(),
                actor: Some(h),
                item: TORCH.into(),
                ..Default::default()
            });
            if world.contains_resource::<ScreenRegistry>() {
                let text = match left {
                    0 => "It guttered out. No torches left.".to_string(),
                    1 => "Another lit from its last flame. 1 torch left.".to_string(),
                    n => format!("Another lit from its last flame. {n} torches left."),
                };
                toast::notify(
                    world,
                    ToastKind::Info,
                    "torch",
                    "The torch burned down",
                    &text,
                    3.0,
                );
            }
            *world.resource_mut::<TorchHand>() = hand;
            return;
        }
        if !up {
            world.entity_mut(l).despawn();
            hand.lamp = None;
        }
    } else {
        hand.lamp = None;
        if up {
            hand.lamp = Some(spawn_torch(world, h, hand.fuel_secs));
        }
    }
    *world.resource_mut::<TorchHand>() = hand;
}

/// A lit torch in `h`'s left fist with `fuel_secs` of resin in it.
fn spawn_torch(world: &mut World, h: Entity, fuel_secs: f32) -> Entity {
    let mesh = lamp_meshes(world).torch;
    let at = world
        .get::<GlobalTransform>(h)
        .map_or(DVec3::ZERO, |g| g.translation());
    let t = Transform::from_translation(at);
    let a = HANDLE_AXIS.normalize();
    world
        .spawn((
            Name::new("Torch in hand"),
            HandTorch { by: h },
            Lamp {
                lumens: TORCH_LM,
                fuel_secs: fuel_secs.max(1.0),
                ..Lamp::torch()
            },
            MeshRenderer::new(mesh, crate::builder::timber()),
            t,
            GlobalTransform::from(t),
            BoneAttachment::new(h, "hand_l")
                .with_offset(GRIP - a * HELD_BELOW_M, Quat::from_rotation_arc(Vec3::Y, a))
                .in_fist(),
        ))
        .id()
}

/// The hero's swings sweep the torch's flame through what is before them: whatever burns there
/// is set alight (`Update`).
fn swing_fire(world: &mut World, mut seen: Local<MessageCursor<crate::power::Swung>>) {
    let swings: Vec<crate::power::Swung> =
        match world.get_resource::<Messages<crate::power::Swung>>() {
            Some(m) => seen.read(m).copied().collect(),
            None => return,
        };
    let Some(h) = hero(world) else { return };
    if swings.iter().all(|s| s.who != h) || lit_torch(world).is_none() {
        return;
    }
    let things: Vec<(Entity, DVec3)> = world
        .query::<(Entity, &GlobalTransform, &Combustible)>()
        .iter(world)
        .map(|(e, g, _)| (e, g.translation()))
        .collect();
    for s in swings.into_iter().filter(|s| s.who == h) {
        let sweep = s.at + DVec3::Y * SWEEP_Y;
        for &(e, p) in &things {
            // Its middle near the sweep, or the sweep over its foot.
            let near = p
                .distance(sweep)
                .min(p.with_y(sweep.y).distance(sweep) + 0.3);
            if e != h && near < SWING_LIGHTS_M {
                world.write_message(IgniteRequest {
                    position: p + (sweep - p).clamp_length_max(0.3),
                    radius: 0.35,
                    temperature_c: 700.0,
                    source: Some(h),
                });
            }
        }
    }
}

/// Beasts near the flame run from it; lamps held to it catch (`Update`).
fn flame_about(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let Some(h) = hero(world) else { return };
    let Some((torch, flame)) = lit_torch(world) else {
        return;
    };
    let mut hand = *world.resource::<TorchHand>();
    hand.fear_in -= dt;
    hand.touch_in -= dt;
    let fear = hand.fear_in <= 0.0;
    let touch = hand.touch_in <= 0.0;
    if fear {
        hand.fear_in = FEAR_EVERY_S;
    }
    if touch {
        hand.touch_in = 0.2;
    }
    *world.resource_mut::<TorchHand>() = hand;
    if fear {
        let beasts: Vec<Entity> = world
            .query::<(Entity, &Animal, &GlobalTransform)>()
            .iter(world)
            .filter(|(_, a, _)| afraid_of_fire(a.species))
            .filter(|(_, _, g)| g.translation().distance(flame) < FEAR_M)
            .map(|(e, _, _)| e)
            .collect();
        for e in beasts {
            if world.get::<Companion>(e).is_some() || crate::bodies::body(world, e) == Some("dead")
            {
                continue;
            }
            world.write_message(MindEffect {
                target: e,
                kind: MindKind::Fear,
                secs: FEAR_S,
                source: Some(h),
            });
        }
    }
    if touch {
        let lamps: Vec<Entity> = world
            .query_filtered::<(Entity, &Lamp), Without<HandTorch>>()
            .iter(world)
            .filter(|(e, l)| *e != torch && !l.lit && !l.broken && l.fuel_secs > 0.0)
            .map(|(e, _)| e)
            .collect();
        for l in lamps {
            if crate::lamps::flame_at(world, l).is_some_and(|p| p.distance(flame) < TOUCH_M) {
                crate::lamps::relight(world, l, Some(h));
            }
        }
    }
}

/// The beasts that keep away from a flame: the wild ones that hunt or forage by night, not
/// the farm's animals or the hero's horse.
pub fn afraid_of_fire(s: Species) -> bool {
    matches!(
        s,
        Species::Wolf | Species::Boar | Species::Bear | Species::Fox | Species::Rat
    )
}

pub fn register(app: &mut App) {
    app.init_resource::<TorchHand>()
        .add_systems(
            Update,
            (hold_torch, swing_fire, flame_about)
                .chain()
                .before(engine_fire::lamps::step_lamps),
        )
        .register_api(
            "rpg.torch",
            "The torch in the hero's hand: {} -> {held, lit, fuel_secs, flame: [x,y,z] | null}.",
            "{}",
            |world, _args: Value| {
                let hand = *world.resource::<TorchHand>();
                let held = hand.lamp.is_some_and(|l| world.get_entity(l).is_ok());
                let lit = lit_torch(world);
                Ok(json!({
                    "held": held,
                    "lit": lit.is_some(),
                    "fuel_secs": hand.fuel_secs,
                    "flame": lit.map(|(_, p)| [p.x, p.y, p.z]),
                }))
            },
        );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lit_torch_burns_whoever_the_swing_strikes_and_an_unlit_one_does_not() {
        let mut w = World::new();
        w.init_resource::<Messages<DamageEvent>>();
        w.init_resource::<Messages<MindEffect>>();
        w.init_resource::<Messages<StoryEvent>>();
        let h = w.spawn(Transform::default()).id();
        let at = Transform::from_xyz(0.0, 1.5, 0.0);
        let lamp = w
            .spawn((
                Lamp::torch(),
                at,
                GlobalTransform::from(at),
                HandTorch { by: h },
            ))
            .id();
        w.insert_resource(TorchHand {
            lamp: Some(lamp),
            ..Default::default()
        });
        let foe = w.spawn(Transform::from_xyz(0.0, 0.0, -1.2)).id();
        burn_struck(&mut w, h, &[(foe, DVec3::new(0.0, 0.0, -1.2))], Vec3::NEG_Z);
        let hits: Vec<DamageEvent> = w.resource_mut::<Messages<DamageEvent>>().drain().collect();
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].target, hits[0].kind), (foe, DamageKind::Fire));
        assert_eq!(hits[0].amount, FIRE_DAMAGE);
        w.get_mut::<Lamp>(lamp).unwrap().lit = false;
        burn_struck(&mut w, h, &[(foe, DVec3::new(0.0, 0.0, -1.2))], Vec3::NEG_Z);
        assert_eq!(w.resource_mut::<Messages<DamageEvent>>().drain().count(), 0);
    }

    #[test]
    fn the_wild_hunters_fear_the_flame_and_the_farms_beasts_do_not_run_from_it() {
        assert!(afraid_of_fire(Species::Wolf));
        assert!(afraid_of_fire(Species::Bear));
        assert!(!afraid_of_fire(Species::Dog));
        assert!(!afraid_of_fire(Species::Horse));
        assert!(!afraid_of_fire(Species::Sheep));
    }
}
