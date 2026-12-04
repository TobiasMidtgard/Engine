//! Save games: what a module asks to keep, and the messages that save and load. The engine's
//! save plugin (`engine::save`) writes and reads the files; modules only say what is theirs.
//!
//! * `app.save_resource::<T>()` keeps a resource whole (a quest book, the game clock).
//! * `app.save_component::<T>()` keeps a component on every entity marked [`Saved`] (the
//!   player's inventory, an NPC's schedule state). Entities are found again by their
//!   [`PersistentId`]: one a cell spawned is matched to its respawn, one that isn't there is
//!   spawned with what was saved, and its owners take it from there (they see the component
//!   added).
//! * What cells remember (a crate moved, a door broken) is kept through [`crate::CellMemory`],
//!   including the cells loaded at the moment of saving.
//!
//! [`SaveRequest`] and [`LoadRequest`] ask; [`SaveFinished`] and [`GameLoaded`] answer. A
//! module that keeps state outside registered types reads [`GameLoaded`] to rebuild what it
//! derives (paths, caches). Scripts: `game.save`, `game.load`, `game.saves`.

use std::collections::HashMap;

use bevy_ecs::component::Mutable;
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::world::DeferredWorld;
use engine_core::prelude::*;
use engine_core::registry::short_type_name;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::stream::PersistentId;

/// On an entity a save keeps (with its [`PersistentId`]): the player, an NPC that walks
/// between cells, an item dropped in the world. Cell-spawned scenery needs no mark: the cell
/// memory keeps what changed on it.
///
/// A saved entity belongs to no cell: marking one a cell spawned takes it out of the cell (its
/// [`crate::CellMember`] goes), so it stays when the cell unloads, and when the cell loads
/// again its fresh copy (same id) is dropped. That is how a villager keeps her day going
/// behind a door you walked past.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[component(on_insert = saved_inserted)]
pub struct Saved;

fn saved_inserted(mut world: DeferredWorld, ctx: HookContext) {
    if world.get::<crate::CellMember>(ctx.entity).is_some() {
        world
            .commands()
            .entity(ctx.entity)
            .remove::<crate::CellMember>();
    }
}

/// `PersistentId`'s `on_insert` hook: the first entity with an id keeps it in [`PersistentIds`].
pub(crate) fn persistent_id_inserted(mut world: DeferredWorld, ctx: HookContext) {
    let Some(id) = world.get::<PersistentId>(ctx.entity).map(|p| p.0) else {
        return;
    };
    let alive = world
        .get_resource::<PersistentIds>()
        .and_then(|ids| ids.map.get(&id).copied())
        .filter(|&e| e != ctx.entity && world.get_entity(e).is_ok());
    if alive.is_none()
        && let Some(mut ids) = world.get_resource_mut::<PersistentIds>()
    {
        ids.insert(id, ctx.entity);
    }
}

/// `PersistentId`'s `on_discard` hook (replaced, removed or despawned).
pub(crate) fn persistent_id_discarded(mut world: DeferredWorld, ctx: HookContext) {
    let Some(id) = world.get::<PersistentId>(ctx.entity).map(|p| p.0) else {
        return;
    };
    if let Some(mut ids) = world.get_resource_mut::<PersistentIds>() {
        ids.remove(id, ctx.entity);
    }
}

/// How a saved resource is read and written.
#[derive(Clone)]
pub struct SavedResource {
    pub name: String,
    pub get: fn(&World) -> Option<Value>,
    pub set: fn(&mut World, Value) -> Result<(), String>,
}

/// How a saved component is read and written.
#[derive(Clone)]
pub struct SavedComponent {
    pub name: String,
    pub get: fn(&World, Entity) -> Option<Value>,
    pub insert: fn(&mut World, Entity, Value) -> Result<(), String>,
}

/// One step that upgrades a save's JSON from one version of the game's save to the next.
pub type MigrationStep = fn(&mut Value);

/// What a save keeps, as the modules asked. Read by the engine's save plugin.
#[derive(Resource, Clone, Default)]
pub struct SaveRegistry {
    pub resources: Vec<SavedResource>,
    pub components: Vec<SavedComponent>,
    /// Steps that bring an older save's JSON up to date, by the version they upgrade from:
    /// `(game, from_version, step)`. A game registers one per change of its save version.
    pub migrations: Vec<(String, u32, MigrationStep)>,
}

fn get_res<T: Resource + Serialize>(world: &World) -> Option<Value> {
    world
        .get_resource::<T>()
        .and_then(|r| serde_json::to_value(r).ok())
}

fn set_res<T: Resource + DeserializeOwned>(world: &mut World, v: Value) -> Result<(), String> {
    let r: T = serde_json::from_value(v).map_err(|e| e.to_string())?;
    world.insert_resource(r);
    Ok(())
}

fn get_comp<T: Component + Serialize>(world: &World, e: Entity) -> Option<Value> {
    world.get::<T>(e).and_then(|c| serde_json::to_value(c).ok())
}

fn insert_comp<T: Component + DeserializeOwned>(
    world: &mut World,
    e: Entity,
    v: Value,
) -> Result<(), String> {
    let c: T = serde_json::from_value(v).map_err(|e| e.to_string())?;
    world
        .get_entity_mut(e)
        .map_err(|_| format!("entity {e} is gone"))?
        .insert(c);
    Ok(())
}

/// Ask a save to keep things. Saved values are JSON, so a type's serde form is its save form:
/// `#[serde(default)]` lets saves made before a field existed still load.
pub trait SaveAppExt {
    /// Keep the resource `T` whole.
    fn save_resource<T: Resource + Serialize + DeserializeOwned>(&mut self) -> &mut Self;
    /// Keep the component `T` on every [`Saved`] entity.
    fn save_component<T>(&mut self) -> &mut Self
    where
        T: Component<Mutability = Mutable> + Serialize + DeserializeOwned;
    /// Upgrade the game `game`'s saves made at `from_version` to the next version.
    fn save_migration(&mut self, game: &str, from_version: u32, step: fn(&mut Value)) -> &mut Self;
}

impl SaveAppExt for App {
    fn save_resource<T: Resource + Serialize + DeserializeOwned>(&mut self) -> &mut Self {
        let name = short_type_name(std::any::type_name::<T>());
        let mut reg = self.world.get_resource_or_init::<SaveRegistry>();
        if !reg.resources.iter().any(|r| r.name == name) {
            reg.resources.push(SavedResource {
                name,
                get: get_res::<T>,
                set: set_res::<T>,
            });
        }
        self
    }

    fn save_component<T>(&mut self) -> &mut Self
    where
        T: Component<Mutability = Mutable> + Serialize + DeserializeOwned,
    {
        let name = short_type_name(std::any::type_name::<T>());
        let mut reg = self.world.get_resource_or_init::<SaveRegistry>();
        if !reg.components.iter().any(|c| c.name == name) {
            reg.components.push(SavedComponent {
                name,
                get: get_comp::<T>,
                insert: insert_comp::<T>,
            });
        }
        self
    }

    fn save_migration(&mut self, game: &str, from_version: u32, step: fn(&mut Value)) -> &mut Self {
        self.world
            .get_resource_or_init::<SaveRegistry>()
            .migrations
            .push((game.to_string(), from_version, step));
        self
    }
}

/// Which save it is. Quick and auto saves rotate through a few slots of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaveKind {
    /// The player chose a slot.
    #[default]
    Manual,
    /// F5.
    Quick,
    /// The game saved by itself (sleeping, entering a town, before a fight).
    Auto,
}

/// Save the game. Written at the end of the frame it is read in, off the frame.
#[derive(Message, Debug, Clone, PartialEq, Default)]
pub struct SaveRequest {
    pub kind: SaveKind,
    /// The file's name without extension for a manual save ("before the mine"); quick and auto
    /// saves name their own.
    pub slot: String,
}

/// Load a save by its slot name ("quick" for the latest quicksave, "auto" for the latest
/// autosave, "latest" for the newest of all).
#[derive(Message, Debug, Clone, PartialEq, Default)]
pub struct LoadRequest {
    pub slot: String,
}

/// A save was written (or failed).
#[derive(Message, Debug, Clone, PartialEq)]
pub struct SaveFinished {
    pub slot: String,
    pub result: Result<(), String>,
}

/// A save was loaded: everything saved is back, cells re-stream around the player.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct GameLoaded {
    pub slot: String,
    pub result: Result<(), String>,
}

/// Every entity with a [`PersistentId`], by id: find again the entity a quest role, an
/// owner or a save names. Kept up to date as ids come and go.
#[derive(Resource, Debug, Clone, Default)]
pub struct PersistentIds {
    map: HashMap<u64, Entity>,
}

impl PersistentIds {
    pub fn get(&self, id: PersistentId) -> Option<Entity> {
        self.map.get(&id.0).copied()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub(crate) fn insert(&mut self, id: u64, e: Entity) {
        self.map.insert(id, e);
    }

    pub(crate) fn remove(&mut self, id: u64, e: Entity) {
        if self.map.get(&id) == Some(&e) {
            self.map.remove(&id);
        }
    }
}

pub(crate) fn register(app: &mut App) {
    app.world.get_resource_or_init::<SaveRegistry>();
    app.init_resource::<PersistentIds>()
        .add_message::<SaveRequest>()
        .add_message::<LoadRequest>()
        .add_message::<SaveFinished>()
        .add_message::<GameLoaded>()
        .register_component::<Saved>(
            "A save game keeps this entity (by its PersistentId) with its saved components.",
        );
}
