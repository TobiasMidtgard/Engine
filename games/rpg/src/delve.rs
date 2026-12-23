//! Work in caves and dungeons as the hero's body does it (the animation module's delve cues):
//!
//! * a lit torch carried in the left hand inside a dungeon, when there is one in the pack and
//!   the hands are not busy (and anywhere dark, or with the weapons out, when one is worn in
//!   the off hand: [`crate::torch`], which puts the torch itself in the fist);
//! * a seam mined in three swings of the pick, the hero squared up to it at the swing's reach;
//! * a lock picked on one knee while the lock's screen is open, the pick snapping when it
//!   breaks;
//! * a chest knelt at and opened, its lid heaved up with the hands (lids.rs), the purse in the
//!   hand between taking and stowing;
//! * a lever hauled with both hands (cave.rs moves its gate when the lever comes down,
//!   `LEVER_DOWN_AT` in).

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::animation::{AnimationParams, AnimationTrigger};
use engine::world::interact::Interact;
use engine_anim::build::humanoid::{
    CARRY_TORCH, CHEST_AHEAD, MINE, MINE_SECS, OPEN_CHEST_SECS, PICK_LOCK, PULL_LEVER_SECS,
    SEAM_AHEAD,
};
use engine_rpg::dungeons::Dungeons;
use engine_rpg::{Belongings, ItemContainer};

use crate::flow::hero;

/// The torch the hero carries in the dark.
pub const TORCH: &str = "pitch_torch";
/// Swings to a seam.
pub const SWINGS: f32 = 3.0;
/// How far ahead a lever's pivot is when the hands are on it (the clip's `LEVER_PIVOT` z).
pub const LEVER_AHEAD: f64 = 0.7;

/// What the hero's hands are at.
#[derive(Resource, Debug, Default, Clone)]
pub struct Delving {
    /// Seconds of swinging left at a seam.
    pub mine_s: f32,
    /// Seconds of the chest clip left.
    pub chest_s: f32,
    /// Seconds of the lever clip left.
    pub lever_s: f32,
    /// The lock screen's kneel is on.
    pub picking: bool,
}

fn set_param(world: &mut World, e: Entity, key: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if (p.get(key) - v).abs() > 0.02 {
        p.set(key, v);
        world.entity_mut(e).insert(p);
    }
}

fn trigger(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
}

fn at_of(world: &World, e: Entity) -> Option<DVec3> {
    world.get::<Transform>(e).map(|t| t.translation)
}

/// Squares the hero up to `target`, `ahead` m short of it, facing it (their feet kept at
/// their height).
fn square_up(world: &mut World, h: Entity, target: Entity, ahead: f64) {
    let (Some(me), Some(it)) = (at_of(world, h), at_of(world, target)) else {
        return;
    };
    let flat = DVec3::new(it.x - me.x, 0.0, it.z - me.z);
    if flat.length() < 0.05 {
        return;
    }
    let dir = flat.normalize();
    let feet = me - DVec3::Y * 0.95;
    let at = DVec3::new(it.x, feet.y, it.z) - dir * ahead;
    // Never more than a step: the hero was in reach already.
    if at.distance(feet) < 1.2 {
        crate::flow::place_hero(world, h, at, dir.as_vec3());
    } else {
        crate::flow::face(world, h, dir.as_vec3());
    }
}

/// The hero takes to a seam with the pick (after the rules gave its ore).
pub fn start_mining(world: &mut World, seam: Entity) {
    let Some(h) = hero(world) else { return };
    square_up(world, h, seam, f64::from(SEAM_AHEAD));
    world.get_resource_or_insert_with(Delving::default).mine_s = MINE_SECS * SWINGS;
}

/// The hero kneels at a chest and lifts its lid (a chest with a lid turns its front to them
/// and lifts it with their hands, lids.rs).
pub fn open_chest(world: &mut World, chest: Entity) {
    let Some(h) = hero(world) else { return };
    match crate::lids::open(world, chest, h) {
        Some((feet, dir)) => {
            let me = at_of(world, h).map_or(feet, |m| m - DVec3::Y * 0.95);
            if feet.distance(me) < 2.5 {
                crate::flow::place_hero(world, h, feet, dir);
            } else {
                crate::flow::face(world, h, dir);
            }
        }
        None => square_up(world, h, chest, f64::from(CHEST_AHEAD)),
    }
    trigger(world, h, "open_chest");
    world.get_resource_or_insert_with(Delving::default).chest_s = OPEN_CHEST_SECS;
}

/// The hero hauls `lever` (its pin at the entity, the arm out along its +Z, swinging about its
/// X), stood [`LEVER_AHEAD`] in front of the pin; the caller moves what it works
/// `LEVER_DOWN_AT` s later, when it comes down.
pub fn pull_lever(world: &mut World, lever: Entity) {
    let Some(h) = hero(world) else { return };
    let (Some(me), Some(t)) = (at_of(world, h), world.get::<Transform>(lever).copied()) else {
        return;
    };
    let out = (t.rotation * Vec3::X).cross(Vec3::Y);
    let out = DVec3::new(f64::from(out.x), 0.0, f64::from(out.z));
    if out.length() > 0.1 {
        let out = out.normalize();
        let feet = me - DVec3::Y * 0.95;
        let at = DVec3::new(t.translation.x, feet.y, t.translation.z) + out * LEVER_AHEAD;
        if at.distance(feet) < 2.0 {
            crate::flow::place_hero(world, h, at, (-out).as_vec3());
        } else {
            crate::flow::face(world, h, (-out).as_vec3());
        }
    } else {
        square_up(world, h, lever, LEVER_AHEAD);
    }
    trigger(world, h, "pull_lever");
    world.get_resource_or_insert_with(Delving::default).lever_s = PULL_LEVER_SECS;
}

/// The hero kneels to a lock (the lock screen opened), facing it.
pub fn kneel_at_lock(world: &mut World, target: Entity) {
    let Some(h) = hero(world) else { return };
    if let (Some(me), Some(it)) = (at_of(world, h), at_of(world, target)) {
        let flat = DVec3::new(it.x - me.x, 0.0, it.z - me.z);
        if flat.length() > 0.05 {
            crate::flow::face(world, h, flat.normalize().as_vec3());
        }
    }
    world.get_resource_or_insert_with(Delving::default).picking = true;
}

/// A pick snapped in the lock.
pub fn pick_snapped(world: &mut World) {
    if let Some(h) = hero(world) {
        trigger(world, h, "pick_snap");
    }
}

/// Whether the hero's hands are at work (no torch then).
pub fn busy(world: &World) -> bool {
    world
        .get_resource::<Delving>()
        .is_some_and(|d| d.mine_s > 0.0 || d.chest_s > 0.0 || d.lever_s > 0.0 || d.picking)
        || crate::takedown::busy(world)
        || crate::above::busy(world)
        || crate::bell::busy(world)
        || crate::bodies::carrying(world).is_some()
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::escort::cutting(world).is_some()
        || crate::tinker::busy(world)
}

/// Chests opened by the hero are knelt at (after the rules searched them) (`Update`).
fn chests(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let presses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for p in presses {
        if p.actor != h {
            continue;
        }
        let Some(c) = world.get::<ItemContainer>(p.target) else {
            continue;
        };
        let label = c.label.to_lowercase();
        let chesty = ["chest", "strongbox", "coffer", "box", "crate", "trunk"]
            .iter()
            .any(|w| label.contains(w));
        let locked = c.lock > 0
            || world
                .get::<engine_rpg::thievery::Lock>(p.target)
                .is_some_and(|l| l.locked);
        if chesty && !locked {
            open_chest(world, p.target);
        }
    }
}

/// The hands' clocks; the torch in a dungeon (`Update`).
fn tick(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let Some(h) = hero(world) else { return };
    let mut d = world.get_resource_or_insert_with(Delving::default).clone();
    d.mine_s = (d.mine_s - dt).max(0.0);
    d.chest_s = (d.chest_s - dt).max(0.0);
    d.lever_s = (d.lever_s - dt).max(0.0);
    if d.picking && !world.contains_resource::<crate::thief::Picking>() {
        d.picking = false;
    }
    set_param(world, h, MINE, if d.mine_s > 0.0 { 1.0 } else { 0.0 });
    set_param(world, h, PICK_LOCK, if d.picking { 1.0 } else { 0.0 });
    world.insert_resource(d);
    let inside = world
        .get::<Dungeons>(h)
        .is_some_and(|b| b.visits.values().any(|v| v.inside));
    let torch = world
        .get::<Belongings>(h)
        .is_some_and(|b| b.count(TORCH) > 0);
    // Held up in the dark, or with the weapons out, when it is worn in the off hand
    // (`torch`); never with both hands on a weapon or a shield up.
    let wanted = (inside && torch) || crate::torch::wants(world, h);
    // (Put out and away to hide in a chest or the hay.)
    let free = !busy(world) && !crate::torch::hands_full(world, h) && !crate::hide::hiding(world);
    set_param(
        world,
        h,
        CARRY_TORCH,
        if wanted && free { 1.0 } else { 0.0 },
    );
}

pub fn register(app: &mut App) {
    app.init_resource::<Delving>();
    app.add_systems(Update, (chests, tick).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::registry::call_api;
    use engine::core::time::TimeSource;
    use serde_json::json;

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins((
            engine::input::InputPlugin,
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(engine_rpg::RpgRecords::base()),
            },
        ));
        register(&mut app);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::from_translation(DVec3::new(0.0, 0.95, 0.0)),
            ))
            .id();
        call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand", "points": ["agility", "perception"],
                   "keepsake": "nothing"}),
        )
        .unwrap();
        app.update();
        (app, h)
    }

    fn param(app: &App, h: Entity, key: &str) -> f32 {
        app.world
            .get::<AnimationParams>(h)
            .map_or(0.0, |p| p.get(key))
    }

    /// Mining swings three times at the seam, squared up to it; a chest opened is knelt at; a
    /// lever is hauled for its clip.
    #[test]
    fn the_hands_go_to_the_seam_the_chest_and_the_lever() {
        let (mut app, h) = app();
        let seam = app
            .world
            .spawn(Transform::from_translation(DVec3::new(0.0, 1.2, -1.5)))
            .id();
        start_mining(&mut app.world, seam);
        app.update();
        assert_eq!(param(&app, h, MINE), 1.0);
        let feet = app.world.get::<Transform>(h).unwrap().translation - DVec3::Y * 0.95;
        assert!(
            (feet.distance(DVec3::new(0.0, 0.0, -1.5)) - f64::from(SEAM_AHEAD)).abs() < 0.05,
            "{feet}"
        );
        app.update_n((MINE_SECS * SWINGS / 0.05) as usize + 2);
        assert_eq!(param(&app, h, MINE), 0.0);

        let chest = app
            .world
            .spawn((
                ItemContainer {
                    label: "Chest".into(),
                    ..Default::default()
                },
                Transform::from_translation(DVec3::new(0.6, 0.3, -1.4)),
            ))
            .id();
        app.world.write_message(Interact {
            actor: h,
            target: chest,
            from: DVec3::ZERO,
        });
        app.update();
        assert!(app.world.resource::<Delving>().chest_s > 0.0);
        app.update_n((OPEN_CHEST_SECS / 0.05) as usize + 2);
        assert!(!busy(&app.world));

        let lever = app
            .world
            .spawn(Transform::from_translation(DVec3::new(-0.5, 1.0, -1.0)))
            .id();
        pull_lever(&mut app.world, lever);
        app.update();
        assert!(busy(&app.world));
        app.update_n((PULL_LEVER_SECS / 0.05) as usize + 2);
        assert!(!busy(&app.world));
    }

    /// In a dungeon with a torch in the pack, the torch is carried; not while the hands work.
    #[test]
    fn a_torch_is_carried_in_the_dark_when_the_hands_are_free() {
        let (mut app, h) = app();
        call_api(
            &mut app.world,
            "rpg.give",
            json!({"item": TORCH, "count": 1}),
        )
        .unwrap();
        app.update();
        assert_eq!(param(&app, h, CARRY_TORCH), 0.0, "not outside");
        let mut book = app.world.get::<Dungeons>(h).cloned().unwrap_or_default();
        book.visits
            .entry("smugglers_cut".into())
            .or_default()
            .inside = true;
        app.world.entity_mut(h).insert(book);
        app.update();
        assert_eq!(param(&app, h, CARRY_TORCH), 1.0);
        let seam = app
            .world
            .spawn(Transform::from_translation(DVec3::new(0.0, 1.2, -1.0)))
            .id();
        start_mining(&mut app.world, seam);
        app.update();
        assert_eq!(
            param(&app, h, CARRY_TORCH),
            0.0,
            "the pick wants both hands"
        );
    }
}
