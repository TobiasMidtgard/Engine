//! Tinkering (wiki crafting/tinkering.md): what the Engineering skill builds, sets down and
//! takes apart.
//!
//! * **Patterns** ([`Patterns`], saved): everything a tinker builds has one. Novice patterns
//!   everyone knows (a snare, a bell on a wire); the rest are learned from a pattern sheet, a
//!   trainer (`rpg.learn_pattern`) or by taking a working one apart at a tinker's table
//!   (`rpg.take_apart`), which destroys it, teaches its pattern if your rank can follow it, and
//!   gives back some of its parts. Recipes of craft "tinkering" are made at a station of kind
//!   "tinker" with Engineering ([`crate::craft`]).
//! * **Devices** ([`DeviceDef`], records of kind "device" in devices.json, each of a "type"):
//!   set one down where you stand (`rpg.set_device`, or by using it) and it waits
//!   ([`Device`], saved):
//!   - a **snare** kills small game outright and catches a careless foot for a moment;
//!   - a **spring trap** bites (20 Pierce and a crippled shin) and holds anything up to a boar;
//!   - a **cage trap** holds a person or a wolf until its setter comes back;
//!   - a **tripwire bell** rings when anything passes, and rings again;
//!   - a **smoke mine** bursts the smoke loaded into it ([`crate::potions::cloud_at`]);
//!   - a **noisemaker** rattles after its delay and draws whoever hears it to the spot;
//!   - a **powder charge** blows when its fuse burns down: 60 damage within 3 m, locks blown
//!     open, a blast the whole valley hears ([`WorldImpulse`]);
//!   - a **clockwork decoy** walks off coughing for a minute, and foes take it for you.
//!
//!   A trap set by the player never springs on the player. It springs on a body that moves
//!   onto it, not on one that was standing there when it was set.
//! * **Held** bodies ([`Held`]) stay where the trap holds them. The player breaks free with
//!   `rpg.free` (Strength, a cage's door with Lockcraft); people and beasts struggle out of a
//!   spring trap in a while and never out of a cage.
//! * **Locks** you build go on your own doors and chests (`rpg.fit_lock`): as good as your
//!   Engineering, never better than the lock's kind, and your keys open them.

use std::collections::{BTreeSet, HashMap};

use engine_core::math::Rng;
use engine_core::prelude::*;
use engine_core::registry::resolve_entity;
use engine_world::{
    DamageEvent, DamageKind, Faction, Interactor, NoiseEvent, StoryEvent, WorldImpulse,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{arg_str, bump, fail, who};
use crate::foes::FoeLevel;
use crate::stats::{Attributes, Vitals};
use crate::thievery::Lock;
use crate::world::ItemContainer;
use crate::{Belongings, Quality, RpgRecords, Skills};

/// A device set down by hand lands this far ahead of the setter: the middle of its plate,
/// where the animation's kneel lays it for a 1.8 m body (the game scales it to the hero).
pub const SET_AHEAD_M: f64 = 0.92;
/// Seconds after setting before a trap can spring (the setter steps back).
pub const ARM_S: f32 = 2.0;
/// A body must move this far in a frame onto a device to spring it.
pub const STEP_M: f64 = 0.005;
/// A bell rings again after this long.
pub const BELL_REST_S: f32 = 8.0;
/// How often a noisemaker rattles while it runs, and a decoy coughs.
pub const RATTLE_EVERY_S: f32 = 1.0;
pub const COUGH_EVERY_S: f32 = 5.0;
/// A body with at most this much health is small game (rabbits, rats, crows).
pub const SMALL_HEALTH: f32 = 30.0;
/// A body with at most this much health is no bigger than a boar (wolves, deer, people).
pub const BOAR_HEALTH: f32 = 200.0;
/// A blast blows open locks this close.
pub const BLAST_LOCK_M: f64 = 2.0;
/// The keys to every lock the player fits.
pub const OWN_KEYS: &str = "own_keys";

// ---------------------------------------------------------------- records

/// One device record (devices.json): how an item behaves once it is set down.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceDef {
    /// The item it is.
    pub id: String,
    /// snare, spring_trap, cage, bell, smoke_mine, noisemaker, charge, decoy, lock (its
    /// record's "type": a record's own "kind" is the records' kind).
    #[serde(rename = "type")]
    pub kind: String,
    /// How near a body must come to spring it, metres.
    pub trigger_m: f32,
    /// Damage to what springs it (a charge: at its middle, less to the edge).
    pub damage: f32,
    /// How long a body is held, seconds; below 0, until it is let out.
    pub hold_s: f32,
    /// The biggest it holds: "small", "boar".
    pub holds: String,
    /// The zone a bite wounds ("shin": the side that stepped), and how badly (0..1).
    pub wound: String,
    pub wound_power: f32,
    /// The delays it can be set to (a noisemaker, a fuse), seconds; the first is the default.
    pub delay_s: Vec<f32>,
    /// How far it is heard, metres.
    pub noise_m: f32,
    /// A charge's blast, metres.
    pub radius_m: f32,
    /// How long it runs once it goes (a rattle, a decoy's walk), seconds.
    pub secs: f32,
    /// A lock's level on Lockcraft's 0..100 (the most it can be, whoever built it).
    pub lock: u32,
    /// What a lock goes on: "door", "chest", "any".
    pub on: String,
    /// What to call it in a line ("a spring trap").
    pub called: String,
}

impl Default for DeviceDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            kind: String::new(),
            trigger_m: 0.7,
            damage: 0.0,
            hold_s: 0.0,
            holds: String::new(),
            wound: String::new(),
            wound_power: 0.0,
            delay_s: Vec::new(),
            noise_m: 0.0,
            radius_m: 0.0,
            secs: 0.0,
            lock: 0,
            on: "any".into(),
            called: String::new(),
        }
    }
}

impl DeviceDef {
    /// Springs on a body that steps onto it.
    pub fn trap(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "snare" | "spring_trap" | "cage" | "bell" | "smoke_mine"
        )
    }

    /// Goes off by itself after a delay.
    pub fn timed(&self) -> bool {
        matches!(self.kind.as_str(), "noisemaker" | "charge")
    }

    pub fn called(&self, records: &RpgRecords) -> String {
        if !self.called.is_empty() {
            return self.called.clone();
        }
        records
            .items
            .get(&self.id)
            .map_or(self.id.replace('_', " "), |d| {
                format!("a {}", d.name.to_lowercase())
            })
    }
}

pub const KINDS: [&str; 9] = [
    "snare",
    "spring_trap",
    "cage",
    "bell",
    "smoke_mine",
    "noisemaker",
    "charge",
    "decoy",
    "lock",
];

// ---------------------------------------------------------------- state

/// The patterns a tinker knows beyond the Novice ones (saved).
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Patterns {
    /// Recipe ids.
    pub known: BTreeSet<String>,
}

/// A device set down in the world (saved, with its place).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
    /// Its item and record.
    pub item: String,
    pub kind: String,
    pub quality: Quality,
    /// Set by the player (it never springs on them, and they can take it back).
    pub mine: bool,
    /// Waiting to spring or go off.
    pub armed: bool,
    /// Seconds until it is armed.
    pub arm_s: f32,
    /// A timed device's seconds to go (a fuse, a noisemaker's wait).
    pub fuse_s: f32,
    /// Seconds a noisemaker still rattles, or a bell rests.
    pub run_s: f32,
    /// A smoke mine's smoke (a brew item).
    pub load: Option<String>,
    /// Sprung on something it still holds.
    pub sprung: bool,
    #[serde(skip)]
    pub holding: Option<Entity>,
    #[serde(skip)]
    pub rattle_s: f32,
}

impl Default for Device {
    fn default() -> Self {
        Self {
            item: String::new(),
            kind: String::new(),
            quality: Quality::Common,
            mine: true,
            armed: true,
            arm_s: ARM_S,
            fuse_s: -1.0,
            run_s: 0.0,
            load: None,
            sprung: false,
            holding: None,
            rattle_s: 0.0,
        }
    }
}

/// A body a trap holds where it is (saved).
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Held {
    /// Where it is held, world metres.
    pub at: DVec3,
    /// Seconds still held; below 0, until let out.
    pub left_s: f32,
    /// The device's item and kind.
    pub by: String,
    pub kind: String,
    #[serde(skip)]
    pub device: Option<Entity>,
}

/// A clockwork decoy walking off (saved).
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Decoy {
    pub left_s: f32,
    /// Its walk, world metres a second.
    pub velocity: Vec3,
    pub cough_s: f32,
    pub quality: Quality,
}

/// Something a device did, for the game's looks, sounds and lines.
#[derive(Message, Debug, Clone)]
pub struct TinkerMoment {
    pub device: Entity,
    /// "set", "armed", "sprung", "caught", "held", "freed", "rang", "rattle", "blast", "walked",
    /// "wound_down", "taken_back", "disarmed", "fitted", "taken_apart", "learned".
    pub what: String,
    /// The device's item.
    pub item: String,
    /// What it sprang on, held or hurt; for "set", who laid it by hand (none when it was
    /// put at a given spot).
    pub target: Option<Entity>,
    pub at: DVec3,
    /// Words for a line ("a rabbit", "Ostrow").
    pub text: String,
}

/// Bodies' places last frame, to tell a step onto a device from standing there.
#[derive(Resource, Default)]
struct Steps {
    last: HashMap<Entity, DVec3>,
}

// ---------------------------------------------------------------- helpers

fn at_of(world: &World, e: Entity) -> DVec3 {
    world
        .get::<Transform>(e)
        .map_or(DVec3::ZERO, |t| t.translation)
}

fn is_player(world: &World, e: Entity) -> bool {
    world.get::<Interactor>(e).is_some()
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("something".to_string(), |n| n.as_str().to_string())
}

fn story(world: &mut World, kind: &str, actor: Option<Entity>, target: Option<Entity>, item: &str) {
    world.write_message(StoryEvent {
        kind: kind.into(),
        actor,
        target,
        item: item.into(),
        ..Default::default()
    });
}

fn moment(
    world: &mut World,
    device: Entity,
    what: &str,
    target: Option<Entity>,
    text: impl Into<String>,
) {
    let item = world
        .get::<Device>(device)
        .map(|d| d.item.clone())
        .unwrap_or_default();
    let at = at_of(world, device);
    world.write_message(TinkerMoment {
        device,
        what: what.into(),
        item,
        target,
        at,
        text: text.into(),
    });
}

pub fn device_def(world: &World, item: &str) -> Option<DeviceDef> {
    world.resource::<RpgRecords>().devices.get(item).cloned()
}

/// The player, for devices they set.
fn the_player(world: &mut World) -> Option<Entity> {
    world
        .query_filtered::<Entity, With<Interactor>>()
        .iter(world)
        .next()
}

/// How big a body is for a trap: 0 small game, 1 up to a boar (people too), 2 bigger.
pub fn size_class(world: &World, e: Entity) -> u8 {
    match world.get::<FoeLevel>(e) {
        Some(f) if f.health <= SMALL_HEALTH => 0,
        Some(f) if f.health <= BOAR_HEALTH => 1,
        Some(_) => 2,
        None => 1,
    }
}

fn holds_size(holds: &str) -> u8 {
    match holds {
        "small" => 0,
        "boar" | "wolf" | "person" => 1,
        "any" => 2,
        _ => 0,
    }
}

/// What a body is called in a line: "a rabbit", "Ostrow".
fn called_body(world: &World, e: Entity) -> String {
    if let Some(f) = world.get::<FoeLevel>(e) {
        let n = f.name.to_lowercase();
        return if n.starts_with(['a', 'e', 'i', 'o', 'u']) {
            format!("an {n}")
        } else {
            format!("a {n}")
        };
    }
    name_of(world, e)
}

/// Seconds of world time this frame.
fn delta(world: &World) -> f32 {
    world.get_resource::<Time>().map_or(0.0, |t| t.delta_secs())
}

fn seed(world: &World, salt: &str) -> u64 {
    let t = world
        .get_resource::<Time>()
        .map_or(0, |t| t.elapsed_secs_f64().to_bits());
    crate::loot::hash(&format!("{salt}:{t}"))
}

/// Whether `who` knows how to build `recipe` (Novice patterns everyone knows).
pub fn knows_pattern(world: &World, who: Entity, recipe: &crate::craft::RecipeDef) -> bool {
    recipe.craft != "tinkering"
        || recipe.needs() <= crate::Rank::Novice
        || world
            .get::<Patterns>(who)
            .is_some_and(|p| p.known.contains(&recipe.id))
}

/// Teaches `who` the pattern of `recipe`: whether it was new.
pub fn learn(world: &mut World, who: Entity, recipe: &str) -> bool {
    let mut p = world.get::<Patterns>(who).cloned().unwrap_or_default();
    let new = p.known.insert(recipe.to_string());
    world.entity_mut(who).insert(p);
    if new {
        bump(world);
        story(world, "pattern_learned", Some(who), None, recipe);
    }
    new
}

/// The tinkering recipe that makes `item`.
fn recipe_for(records: &RpgRecords, item: &str) -> Option<crate::craft::RecipeDef> {
    records
        .recipes
        .values()
        .find(|r| r.craft == "tinkering" && r.output == item)
        .cloned()
}

// ---------------------------------------------------------------- setting devices down

fn take(world: &mut World, who: Entity, item: &str) -> Result<Quality, String> {
    let name = world
        .resource::<RpgRecords>()
        .items
        .get(item)
        .map_or(item.to_string(), |d| d.name.clone());
    let mut bag = world
        .get_mut::<Belongings>(who)
        .ok_or_else(|| "carries nothing".to_string())?;
    bag.take_best(item).ok_or(format!("no {name} carried"))
}

fn give(world: &mut World, who: Entity, item: &str, count: u32, quality: Quality) {
    let records = world.resource::<RpgRecords>().clone();
    if let Some(mut bag) = world.get_mut::<Belongings>(who) {
        let _ = bag.add_quality(&records, item, count, quality, None);
    }
}

/// Sets `item` down at `at` (else a step ahead of `who`): a trap armed in a moment, a timed
/// device counting down `delay_s` (else its first delay), a smoke mine loaded with `load`.
pub fn set_device(
    world: &mut World,
    who: Entity,
    item: &str,
    at: Option<DVec3>,
    delay_s: Option<f32>,
    load: Option<String>,
) -> Result<Value, String> {
    let Some(def) = device_def(world, item) else {
        return Ok(fail("That isn't something to set down."));
    };
    if def.kind == "lock" {
        return Ok(fail(
            "A lock is fitted to a door or a chest (rpg.fit_lock).",
        ));
    }
    if def.kind == "smoke_mine" {
        let brew = load.clone().unwrap_or_else(|| "smoke_jar".into());
        let ok = crate::potions::brew_def(world, &brew).is_some_and(|b| b.thrown());
        if !ok {
            return Ok(fail("A smoke mine takes a smoke jar or a smoke."));
        }
        if world
            .get::<Belongings>(who)
            .is_none_or(|b| b.count(&brew) == 0)
        {
            return Ok(fail("No smoke to load it with."));
        }
    }
    let quality = match take(world, who, item) {
        Ok(q) => q,
        Err(why) => return Ok(fail(why)),
    };
    let load = if def.kind == "smoke_mine" {
        let brew = load.unwrap_or_else(|| "smoke_jar".into());
        let _ = take(world, who, &brew);
        Some(brew)
    } else {
        None
    };
    let from = world.get::<Transform>(who).copied().unwrap_or_default();
    let ahead =
        from.translation + (from.rotation * Vec3::new(0.0, 0.0, -(SET_AHEAD_M as f32))).as_dvec3();
    let spot = at.unwrap_or(ahead);
    let fuse = if def.timed() {
        delay_s
            .or_else(|| def.delay_s.first().copied())
            .unwrap_or(10.0)
            .max(1.0)
    } else {
        -1.0
    };
    let mine = is_player(world, who);
    let e = spawn_device(
        world,
        item,
        &def,
        Device {
            item: item.into(),
            kind: def.kind.clone(),
            quality,
            mine,
            fuse_s: fuse,
            load,
            ..Default::default()
        },
        Transform::from_translation(spot).with_rotation(from.rotation),
    );
    world.write_message(crate::SkillUse::new(who, "engineering", 2.0).on(format!("set:{item}")));
    story(
        world,
        "device_set",
        Some(who),
        Some(e),
        &format!("item.{item}"),
    );
    let called = def.called(world.resource::<RpgRecords>());
    moment(world, e, "set", at.is_none().then_some(who), called);
    bump(world);
    Ok(
        json!({"ok": true, "device": e.to_bits(), "at": [spot.x, spot.y, spot.z],
              "kind": def.kind, "fuse_s": if fuse >= 0.0 { json!(fuse) } else { Value::Null }}),
    )
}

fn spawn_device(
    world: &mut World,
    item: &str,
    def: &DeviceDef,
    device: Device,
    place: Transform,
) -> Entity {
    let name = world
        .resource::<RpgRecords>()
        .items
        .get(item)
        .map_or(item.to_string(), |d| d.name.clone());
    let at = place.translation;
    let when = world
        .get_resource::<Time>()
        .map_or(0, |t| t.elapsed_secs_f64().to_bits());
    let mut id = crate::loot::hash(&format!(
        "device:{item}:{:.3},{:.3},{:.3}:{when}",
        at.x, at.y, at.z
    ));
    while world
        .get_resource::<engine_world::PersistentIds>()
        .is_some_and(|ids| ids.get(engine_world::PersistentId(id)).is_some())
    {
        id = crate::loot::hash(&format!("device again:{id}"));
    }
    let _ = def;
    world
        .spawn((
            Name::new(name),
            place,
            device,
            engine_world::PersistentId(id),
            engine_world::Saved,
        ))
        .id()
}

/// Using a device item sets it down; using a pattern sheet teaches it.
pub fn use_device(world: &mut World, who: Entity, item: &str) -> Option<Result<Value, String>> {
    let sheet = world
        .resource::<RpgRecords>()
        .items
        .get(item)
        .is_some_and(|d| d.type_name == "Pattern");
    if let Some(recipe) = item.strip_prefix("pattern_").filter(|_| sheet) {
        let records = world.resource::<RpgRecords>().clone();
        let r = records
            .recipes
            .values()
            .find(|r| r.craft == "tinkering" && (r.id == recipe || r.output == recipe))
            .cloned()?;
        let rank = crate::craft::rank_in(world.get::<Skills>(who), "tinkering");
        if rank < r.needs() {
            return Some(Ok(fail(format!(
                "The drawing is beyond you: it needs {} Engineering.",
                r.rank
            ))));
        }
        if world
            .get_mut::<Belongings>(who)
            .is_none_or(|mut b| b.remove(item, 1).is_err())
        {
            return Some(Ok(fail("No such sheet carried.")));
        }
        let new = learn(world, who, &r.id);
        return Some(Ok(
            json!({"ok": true, "learned": r.id, "new": new, "name": r.name}),
        ));
    }
    let def = device_def(world, item)?;
    if def.kind == "lock" {
        return Some(Ok(fail(
            "A lock is fitted to your own door or chest: stand by it and fit it.",
        )));
    }
    Some(set_device(world, who, item, None, None, None))
}

/// Takes back a device the player set (it goes back in the bag, a sprung trap reset), or
/// disarms someone else's (Lockcraft; a failed try springs a trap on you).
pub fn take_device(world: &mut World, who: Entity, device: Entity) -> Result<Value, String> {
    let Some(d) = world.get::<Device>(device).cloned() else {
        return Ok(fail("Nothing set there."));
    };
    let near = at_of(world, who).distance(at_of(world, device));
    if near > 3.0 {
        return Ok(fail("Too far away."));
    }
    let def = device_def(world, &d.item).unwrap_or_default();
    let mine = d.mine && is_player(world, who);
    if !mine && d.armed && def.trap() {
        let skill = world
            .get::<Skills>(who)
            .map_or(5.0, |s| s.level("lockcraft") as f32);
        let chance = crate::dungeons::disarm_chance(skill, 20.0 + def.damage);
        let roll = Rng::new(seed(world, "disarm")).f32();
        world.write_message(
            crate::SkillUse::new(who, "lockcraft", 4.0)
                .on(format!("device:{}", d.item))
                .difficulty(20.0 + def.damage),
        );
        if roll > chance {
            spring(world, device, who);
            return Ok(json!({"ok": false, "sprung": true,
                             "why": "It springs as you work at it."}));
        }
    }
    // Whatever it holds goes free.
    if let Some(h) = d.holding {
        release(world, h);
    }
    let what = if mine { "taken_back" } else { "disarmed" };
    moment(world, device, what, Some(who), "");
    world.despawn(device);
    give(world, who, &d.item, 1, d.quality);
    if let Some(load) = d.load.filter(|_| !d.sprung) {
        give(world, who, &load, 1, Quality::Common);
    }
    bump(world);
    Ok(json!({"ok": true, "taken": d.item, "how": what}))
}

// ---------------------------------------------------------------- springing

/// Springs `device` on `body`.
fn spring(world: &mut World, device: Entity, body: Entity) {
    let Some(mut d) = world.get::<Device>(device).cloned() else {
        return;
    };
    let Some(def) = device_def(world, &d.item) else {
        return;
    };
    let size = size_class(world, body);
    let at = at_of(world, device);
    let setter = if d.mine { the_player(world) } else { None };
    let who = called_body(world, body);
    let blow = |world: &mut World, amount: f32, kind: DamageKind| {
        world.write_message(DamageEvent {
            target: body,
            amount,
            kind,
            point: at,
            impulse: Vec3::ZERO,
            source: setter,
        });
    };
    match def.kind.as_str() {
        "bell" => {
            world.write_message(NoiseEvent {
                position: at,
                radius: def.noise_m,
                source: None,
            });
            d.run_s = BELL_REST_S;
            world.entity_mut(device).insert(d);
            moment(world, device, "rang", Some(body), who);
            story(world, "bell_rang", setter, Some(body), "item.tripwire_bell");
            return;
        }
        "smoke_mine" => {
            let brew = d.load.clone().unwrap_or_else(|| "smoke_jar".into());
            if let Some(b) = crate::potions::brew_def(world, &brew) {
                crate::potions::cloud_at(world, &b, d.quality, at, setter);
            }
            world.write_message(NoiseEvent {
                position: at,
                radius: 12.0,
                source: None,
            });
            d.armed = false;
            d.sprung = true;
            world.entity_mut(device).insert(d);
            moment(world, device, "sprung", Some(body), who);
            story(
                world,
                "device_sprung",
                setter,
                Some(body),
                "item.smoke_mine",
            );
            return;
        }
        _ => {}
    }
    // Jaws, nooses and cages.
    let k = d.quality.potency();
    let holds = size <= holds_size(&def.holds);
    match def.kind.as_str() {
        "snare" if size == 0 => {
            // Small game dies in the noose.
            let health = world
                .get::<FoeLevel>(body)
                .map_or(10.0, |f| f.health)
                .max(1.0);
            blow(world, health * 2.0 + 1.0, DamageKind::Pierce);
            d.armed = false;
            d.sprung = true;
            world.entity_mut(device).insert(d);
            moment(world, device, "caught", Some(body), who);
            story(world, "device_sprung", setter, Some(body), "item.snare");
            return;
        }
        "snare" if size == 2 => return,
        _ => {}
    }
    if def.damage > 0.0 {
        blow(world, def.damage * k, DamageKind::Pierce);
    }
    if !def.wound.is_empty() && def.wound_power > 0.0 {
        let left = Rng::new(seed(world, "side")).f32() < 0.5;
        let zone = match (def.wound.as_str(), left) {
            ("shin", true) => engine_world::combat::BodyZone::ShinL,
            ("shin", false) => engine_world::combat::BodyZone::ShinR,
            ("knee", true) => engine_world::combat::BodyZone::KneeL,
            _ => engine_world::combat::BodyZone::KneeR,
        };
        let called = def.called(world.resource::<RpgRecords>());
        crate::wounds::hurt(
            world,
            body,
            zone,
            def.wound_power,
            0.3,
            def.wound_power >= crate::wounds::CRIPPLED,
            &called,
            "bite",
        );
    }
    d.armed = false;
    d.sprung = true;
    if holds && def.hold_s != 0.0 {
        let player = is_player(world, body);
        let left = if player && def.hold_s > 10.0 {
            -1.0
        } else {
            def.hold_s
        };
        let held_at = at_of(world, body);
        world.entity_mut(body).insert(Held {
            at: held_at,
            left_s: left,
            by: d.item.clone(),
            kind: def.kind.clone(),
            device: Some(device),
        });
        d.holding = Some(body);
        world.entity_mut(device).insert(d);
        moment(world, device, "held", Some(body), who);
    } else {
        // Too big: it bites and breaks.
        let broke = size > holds_size(&def.holds) && def.kind != "snare";
        world.entity_mut(device).insert(d);
        moment(
            world,
            device,
            if broke { "broke" } else { "sprung" },
            Some(body),
            who,
        );
    }
    story(
        world,
        "device_sprung",
        setter,
        Some(body),
        &format!("item.{}", def.id),
    );
    bump(world);
}

/// Lets `body` go from whatever holds it.
fn release(world: &mut World, body: Entity) {
    if let Some(h) = world.get::<Held>(body).cloned() {
        world.entity_mut(body).remove::<Held>();
        if let Some(dev) = h.device
            && let Some(mut d) = world.get_mut::<Device>(dev)
        {
            d.holding = None;
        }
        if let Some(dev) = h.device.filter(|d| world.get::<Device>(*d).is_some()) {
            moment(world, dev, "freed", Some(body), called_body(world, body));
        }
        story(world, "freed", Some(body), None, &format!("item.{}", h.by));
        bump(world);
    }
}

/// The player tries to break free of what holds them: Strength against a spring trap, a
/// cage's door against Lockcraft (or a strong back).
pub fn free(world: &mut World, who: Entity) -> Result<Value, String> {
    let Some(h) = world.get::<Held>(who).cloned() else {
        return Ok(fail("Nothing holds you."));
    };
    let a = world.get::<Attributes>(who).cloned().unwrap_or_default();
    let lockcraft = world
        .get::<Skills>(who)
        .map_or(5.0, |s| s.level("lockcraft") as f32);
    let chance = if h.kind == "cage" {
        (0.1 + lockcraft / 100.0 + 0.05 * (a.strength - 7).max(0) as f32).clamp(0.05, 0.9)
    } else {
        (0.25 + 0.08 * (a.strength - 5) as f32).clamp(0.1, 0.9)
    };
    // Each try costs breath.
    if let Some(mut v) = world.get_mut::<Vitals>(who) {
        if v.stamina < 10.0 {
            return Ok(fail("Too spent to try: get your breath back."));
        }
        v.stamina -= 15.0;
    }
    let roll = Rng::new(seed(world, "free")).f32();
    if roll <= chance {
        release(world, who);
        Ok(json!({"ok": true, "free": true}))
    } else {
        Ok(json!({"ok": true, "free": false, "chance": chance}))
    }
}

/// A powder charge going off at `device`.
fn blast(world: &mut World, device: Entity) {
    let Some(d) = world.get::<Device>(device).cloned() else {
        return;
    };
    let def = device_def(world, &d.item).unwrap_or_default();
    let at = at_of(world, device);
    let setter = if d.mine { the_player(world) } else { None };
    let k = d.quality.potency();
    let r = def.radius_m.max(1.0) as f64;
    let impulse = WorldImpulse {
        center: at,
        radius: (r * 2.0) as f32,
        strength: 60.0 * k,
        energy_j: 250_000.0 * k,
        heat_c: 900.0,
        source: setter,
    };
    world.write_message(impulse);
    if let Some(n) = impulse.noise() {
        world.write_message(n);
    }
    let bodies: Vec<(Entity, DVec3)> = world
        .query_filtered::<(Entity, &Transform), Or<(With<Vitals>, With<FoeLevel>)>>()
        .iter(world)
        .map(|(e, t)| (e, t.translation))
        .collect();
    let mut hurt = 0;
    for (e, p) in bodies {
        let dist = p.distance(at);
        if dist > r {
            continue;
        }
        let fall = (1.0 - dist / r).clamp(0.25, 1.0) as f32;
        let push = ((p - at).normalize_or_zero() * 6.0).as_vec3();
        world.write_message(DamageEvent {
            target: e,
            amount: def.damage * k * fall,
            kind: DamageKind::Explosive,
            point: at,
            impulse: push,
            source: setter,
        });
        hurt += 1;
    }
    // Locks near it blown open.
    let locks: Vec<Entity> = world
        .query_filtered::<(Entity, &Transform), Or<(With<Lock>, With<ItemContainer>)>>()
        .iter(world)
        .filter(|(_, t)| t.translation.distance(at) <= BLAST_LOCK_M)
        .map(|(e, _)| e)
        .collect();
    let mut blown = 0;
    for l in locks {
        if crate::thievery::is_locked(world, l) {
            crate::thievery::open_lock(world, l);
            blown += 1;
            story(world, "lock_blown", setter, Some(l), "item.powder_charge");
        }
    }
    moment(
        world,
        device,
        "blast",
        None,
        match (hurt, blown) {
            (0, 0) => "nobody caught in it".to_string(),
            (h, 0) => format!("{h} caught in it"),
            (0, 1) => "a lock blown open".to_string(),
            (0, b) => format!("{b} locks blown open"),
            (h, 1) => format!("{h} caught in it, a lock blown open"),
            (h, b) => format!("{h} caught in it, {b} locks blown open"),
        },
    );
    story(world, "blast", setter, None, "item.powder_charge");
    world.despawn(device);
    bump(world);
}

/// A clockwork decoy wound up and let go at `device`'s spot, walking the way it faces.
fn let_go_decoy(world: &mut World, device: Entity) {
    let Some(d) = world.get::<Device>(device).cloned() else {
        return;
    };
    let def = device_def(world, &d.item).unwrap_or_default();
    let place = world.get::<Transform>(device).copied().unwrap_or_default();
    let ahead = (place.rotation * Vec3::new(0.0, 0.0, -1.0)).normalize_or_zero();
    let k = d.quality.potency();
    world.despawn(device);
    let decoy = world
        .spawn((
            Name::new("Clockwork decoy"),
            place,
            Decoy {
                left_s: def.secs.max(10.0) * k,
                velocity: ahead * 0.8,
                cough_s: 0.5,
                quality: d.quality,
            },
            Faction::PLAYER,
            Vitals {
                health: 10.0 * k,
                max_health: 10.0 * k,
                owns_health: true,
                ..Default::default()
            },
        ))
        .id();
    world.write_message(TinkerMoment {
        device: decoy,
        what: "walked".into(),
        item: d.item.clone(),
        target: None,
        at: place.translation,
        text: String::new(),
    });
    story(
        world,
        "decoy_walked",
        None,
        Some(decoy),
        "item.clockwork_decoy",
    );
}

// ---------------------------------------------------------------- the tick

pub fn busy(
    devices: Query<(), With<Device>>,
    held: Query<(), With<Held>>,
    decoys: Query<(), With<Decoy>>,
) -> bool {
    !devices.is_empty() || !held.is_empty() || !decoys.is_empty()
}

pub fn tick(world: &mut World) {
    let dt = delta(world);
    if dt <= 0.0 {
        return;
    }
    let mut steps = world.remove_resource::<Steps>().unwrap_or_default();
    let devices: Vec<(Entity, Device, DVec3)> = world
        .query::<(Entity, &Device, &Transform)>()
        .iter(world)
        .map(|(e, d, t)| (e, d.clone(), t.translation))
        .collect();
    let bodies: Vec<(Entity, DVec3)> = if devices.iter().any(|(_, d, _)| d.armed) {
        world
            .query_filtered::<(Entity, &Transform), (
                Or<(With<Vitals>, With<FoeLevel>)>,
                Without<Device>,
                Without<Decoy>,
                Without<Held>,
            )>()
            .iter(world)
            .map(|(e, t)| (e, t.translation))
            .collect()
    } else {
        Vec::new()
    };
    let player = the_player(world);
    let mut moved: HashMap<Entity, bool> = HashMap::new();
    for (e, p) in &bodies {
        let m = steps.last.get(e).is_some_and(|q| q.distance(*p) > STEP_M);
        moved.insert(*e, m);
    }
    steps.last = bodies.iter().copied().collect();
    world.insert_resource(steps);

    for (e, mut d, at) in devices {
        let Some(def) = device_def(world, &d.item) else {
            continue;
        };
        let before = d.clone();
        if d.arm_s > 0.0 {
            d.arm_s -= dt;
            if d.arm_s <= 0.0 && def.trap() {
                world.entity_mut(e).insert(d.clone());
                moment(world, e, "armed", None, "");
            }
        }
        // A bell rests between rings.
        if d.kind == "bell" && d.run_s > 0.0 {
            d.run_s -= dt;
        }
        // Timed devices count down, then go.
        if def.timed() && d.armed && d.fuse_s >= 0.0 {
            d.fuse_s -= dt;
            if d.fuse_s <= 0.0 {
                match def.kind.as_str() {
                    "charge" => {
                        world.entity_mut(e).insert(d);
                        blast(world, e);
                        continue;
                    }
                    _ => {
                        d.fuse_s = -1.0;
                        d.run_s = def.secs.max(1.0);
                        d.rattle_s = 0.0;
                        story(world, "noisemaker", None, Some(e), "item.noisemaker");
                    }
                }
            }
        }
        // A noisemaker rattles, then is spent.
        if d.kind == "noisemaker" && d.run_s > 0.0 {
            d.run_s -= dt;
            d.rattle_s -= dt;
            if d.rattle_s <= 0.0 {
                d.rattle_s = RATTLE_EVERY_S;
                world.write_message(NoiseEvent {
                    position: at,
                    radius: def.noise_m,
                    source: None,
                });
                world.entity_mut(e).insert(d.clone());
                moment(world, e, "rattle", None, "");
            }
            if d.run_s <= 0.0 {
                d.armed = false;
                d.sprung = true;
            }
        }
        if d.kind == "decoy" && d.armed && d.arm_s <= 0.0 {
            world.entity_mut(e).insert(d);
            let_go_decoy(world, e);
            continue;
        }
        if d != before {
            world.entity_mut(e).insert(d.clone());
        }
        // Traps spring on a body that steps onto them.
        let ready = d.armed && d.arm_s <= 0.0 && def.trap() && !(d.kind == "bell" && d.run_s > 0.0);
        if !ready {
            continue;
        }
        let r = def.trigger_m.max(0.2) as f64;
        let hit = bodies.iter().find(|(b, p)| {
            let dxz = DVec3::new(p.x - at.x, 0.0, p.z - at.z).length();
            dxz <= r
                && (p.y - at.y).abs() < 2.5
                && moved.get(b).copied().unwrap_or(false)
                && !(d.mine && Some(*b) == player)
        });
        if let Some((b, _)) = hit {
            spring(world, e, *b);
        }
    }

    // Held bodies stay put; spring traps let go in time.
    let held: Vec<(Entity, Held)> = world
        .query::<(Entity, &Held)>()
        .iter(world)
        .map(|(e, h)| (e, h.clone()))
        .collect();
    for (e, mut h) in held {
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation.x = h.at.x;
            t.translation.z = h.at.z;
        }
        if h.left_s >= 0.0 {
            h.left_s -= dt;
            if h.left_s <= 0.0 {
                release(world, e);
                continue;
            }
            world.entity_mut(e).insert(h);
        }
    }

    // Decoys walk, cough, and wind down.
    let decoys: Vec<(Entity, Decoy, DVec3, bool)> = world
        .query::<(Entity, &Decoy, &Transform, Option<&Vitals>)>()
        .iter(world)
        .map(|(e, d, t, v)| {
            (
                e,
                d.clone(),
                t.translation,
                v.is_some_and(|v| v.down || v.health <= 0.0),
            )
        })
        .collect();
    for (e, mut d, at, broken) in decoys {
        d.left_s -= dt;
        if broken || d.left_s <= 0.0 {
            world.write_message(TinkerMoment {
                device: e,
                what: if broken { "smashed" } else { "wound_down" }.into(),
                item: "clockwork_decoy".into(),
                target: None,
                at,
                text: String::new(),
            });
            world.despawn(e);
            // Wound down, it can be picked up and wound again; smashed, only its gears are
            // left.
            let item = if broken {
                "springs_and_gears"
            } else {
                "clockwork_decoy"
            };
            let _ = crate::api::spawn_item(world, item, 1, at, None);
            story(world, "decoy_down", None, None, "item.clockwork_decoy");
            bump(world);
            continue;
        }
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation += (d.velocity * dt).as_dvec3();
        }
        d.cough_s -= dt;
        if d.cough_s <= 0.0 {
            d.cough_s = COUGH_EVERY_S;
            world.write_message(NoiseEvent {
                position: at,
                radius: 14.0,
                source: Some(e),
            });
        }
        world.entity_mut(e).insert(d);
    }
}

// ---------------------------------------------------------------- locks

/// Fits lock `item` to `target` (a door's lock or a chest): as good as `who`'s Engineering,
/// never better than the lock's kind; their keys open it.
pub fn fit_lock(
    world: &mut World,
    who: Entity,
    item: &str,
    target: Entity,
) -> Result<Value, String> {
    let Some(def) = device_def(world, item).filter(|d| d.kind == "lock") else {
        return Ok(fail("That isn't a lock."));
    };
    let chest = world.get::<ItemContainer>(target).cloned();
    let lock = world.get::<Lock>(target).cloned();
    if chest.is_none() && lock.is_none() {
        return Ok(fail("Nothing there takes a lock."));
    }
    match def.on.as_str() {
        "chest" if chest.is_none() => return Ok(fail("That lock goes on a chest or a box.")),
        "door" if chest.is_some() => return Ok(fail("That lock goes on a door.")),
        _ => {}
    }
    let owner = lock
        .as_ref()
        .and_then(|l| l.owner.clone())
        .or_else(|| chest.as_ref().and_then(|c| c.owner.clone()));
    if owner.is_some() {
        return Ok(fail("That isn't yours to lock."));
    }
    if at_of(world, who).distance(at_of(world, target)) > 3.0 {
        return Ok(fail("Too far away."));
    }
    let quality = match take(world, who, item) {
        Ok(q) => q,
        Err(why) => return Ok(fail(why)),
    };
    let skill = world
        .get::<Skills>(who)
        .map_or(5, |s| s.level("engineering"));
    let bonus = [0, 5, 10][quality as usize];
    let level = (skill + bonus).min(def.lock);
    let new = Lock {
        level,
        key: Some(OWN_KEYS.into()),
        owner: None,
        locked: true,
    };
    world.entity_mut(target).insert(new);
    if let Some(mut c) = world.get_mut::<ItemContainer>(target) {
        c.lock = level;
    }
    if world
        .get::<Belongings>(who)
        .is_some_and(|b| b.count(OWN_KEYS) == 0)
    {
        give(world, who, OWN_KEYS, 1, Quality::Common);
    }
    world.write_message(crate::SkillUse::new(who, "engineering", 6.0).on(format!("lock:{item}")));
    story(
        world,
        "lock_fitted",
        Some(who),
        Some(target),
        &format!("item.{item}"),
    );
    world.write_message(TinkerMoment {
        device: target,
        what: "fitted".into(),
        item: item.into(),
        target: Some(target),
        at: at_of(world, target),
        text: format!("{level}"),
    });
    bump(world);
    Ok(json!({"ok": true, "level": level, "most": def.lock, "key": OWN_KEYS}))
}

// ---------------------------------------------------------------- taking apart

/// Takes one `item` apart at a tinker's table: destroyed, half its parts back, and its
/// pattern learned if `who`'s rank can follow it.
pub fn take_apart(
    world: &mut World,
    who: Entity,
    item: &str,
    station: Option<Entity>,
) -> Result<Value, String> {
    let at_table =
        crate::craft::station_for(world, who, station).is_some_and(|s| s.offers("tinker"));
    if !at_table {
        return Ok(fail("Take it apart at a tinker's table."));
    }
    let records = world.resource::<RpgRecords>().clone();
    let Some(recipe) = recipe_for(&records, item) else {
        return Ok(fail("There is no pattern in that to learn."));
    };
    let quality = match take(world, who, item) {
        Ok(q) => q,
        Err(why) => return Ok(fail(why)),
    };
    let rank = crate::craft::rank_in(world.get::<Skills>(who), "tinkering");
    let follows = rank >= recipe.needs();
    let learned = follows && learn(world, who, &recipe.id);
    let mut back = Vec::new();
    for i in &recipe.inputs {
        let n = i.count / 2;
        if n > 0 && records.items.contains_key(&i.item) {
            give(world, who, &i.item, n, Quality::Common);
            back.push(json!({"item": i.item, "count": n}));
        }
    }
    world.write_message(
        crate::SkillUse::new(who, "engineering", 8.0)
            .on(format!("apart:{item}"))
            .difficulty(match recipe.needs() {
                crate::Rank::Novice | crate::Rank::Untrained => 10.0,
                crate::Rank::Apprentice => 30.0,
                crate::Rank::Adept => 55.0,
                _ => 80.0,
            }),
    );
    let _ = quality;
    story(
        world,
        "taken_apart",
        Some(who),
        None,
        &format!("item.{item}"),
    );
    bump(world);
    Ok(json!({"ok": true, "learned": learned, "pattern": recipe.id,
              "understood": follows, "parts": back}))
}

// ---------------------------------------------------------------- json and apis

fn device_json(world: &World, e: Entity, d: &Device) -> Value {
    let records = world.resource::<RpgRecords>();
    let name = records
        .items
        .get(&d.item)
        .map_or(d.item.clone(), |x| x.name.clone());
    let at = at_of(world, e);
    json!({
        "device": e.to_bits(), "item": d.item, "name": name, "kind": d.kind,
        "mine": d.mine, "armed": d.armed && d.arm_s <= 0.0, "sprung": d.sprung,
        "fuse_s": if d.fuse_s >= 0.0 { json!(d.fuse_s) } else { Value::Null },
        "holding": d.holding.map(|h| called_body(world, h)),
        "load": d.load, "at": [at.x, at.y, at.z],
    })
}

fn patterns_json(world: &World, e: Entity) -> Value {
    let records = world.resource::<RpgRecords>();
    let rank = crate::craft::rank_in(world.get::<Skills>(e), "tinkering");
    let list: Vec<Value> = records
        .recipes
        .values()
        .filter(|r| r.craft == "tinkering")
        .map(|r| {
            json!({"recipe": r.id, "name": r.name, "rank": r.rank,
                   "known": knows_pattern(world, e, r), "can": rank >= r.needs()})
        })
        .collect();
    Value::Array(list)
}

fn api_devices(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let list: Vec<(Entity, Device)> = world
        .query::<(Entity, &Device)>()
        .iter(world)
        .map(|(e, d)| (e, d.clone()))
        .collect();
    let set: Vec<Value> = list
        .iter()
        .map(|(x, d)| device_json(world, *x, d))
        .collect();
    let held = world
        .get::<Held>(e)
        .map(|h| json!({"by": h.by, "kind": h.kind}));
    Ok(json!({"set": set, "patterns": patterns_json(world, e), "held": held}))
}

fn point(args: &Value, key: &str) -> Option<DVec3> {
    let a = args.get(key)?.as_array()?;
    Some(DVec3::new(
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
    ))
}

fn api_set(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let item = arg_str(&args, "item")?.to_string();
    let delay = args
        .get("delay_s")
        .and_then(Value::as_f64)
        .map(|d| d as f32);
    let load = args.get("load").and_then(Value::as_str).map(str::to_string);
    set_device(world, e, &item, point(&args, "at"), delay, load)
}

fn api_take(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let d = resolve_entity(world, args.get("device").ok_or("device: which one")?)?;
    take_device(world, e, d)
}

fn api_fit(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let item = arg_str(&args, "item")?.to_string();
    let t = resolve_entity(
        world,
        args.get("target").ok_or("target: a door or a chest")?,
    )?;
    fit_lock(world, e, &item, t)
}

fn api_apart(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let item = arg_str(&args, "item")?.to_string();
    let station = match args.get("station") {
        Some(s) => Some(resolve_entity(world, s)?),
        None => None,
    };
    take_apart(world, e, &item, station)
}

fn api_learn(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let id = arg_str(&args, "recipe")?.to_string();
    let records = world.resource::<RpgRecords>();
    let r = records
        .recipes
        .values()
        .find(|r| r.craft == "tinkering" && (r.id == id || r.output == id))
        .cloned()
        .ok_or_else(|| format!("no tinkering pattern '{id}'"))?;
    let new = learn(world, e, &r.id);
    Ok(json!({"ok": true, "learned": r.id, "new": new}))
}

fn api_free(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    if args.get("release").and_then(Value::as_bool) == Some(true) {
        release(world, e);
        return Ok(json!({"ok": true, "free": true}));
    }
    free(world, e)
}

/// Facts for the story: held, devices_set.
pub fn facts(world: &World, player: Entity, f: &mut serde_json::Map<String, Value>) {
    f.insert("held".into(), json!(world.get::<Held>(player).is_some()));
    let n = world
        .try_query::<&Device>()
        .map_or(0, |mut q| q.iter(world).filter(|d| d.mine).count());
    f.insert("devices_set".into(), json!(n));
}

/// Problems in the device records.
pub fn check(records: &RpgRecords) -> Vec<String> {
    let mut out = Vec::new();
    for d in records.devices.values() {
        if !records.items.contains_key(&d.id) {
            out.push(format!("device {}: no such item", d.id));
        }
        if !KINDS.contains(&d.kind.as_str()) {
            out.push(format!("device {}: unknown kind '{}'", d.id, d.kind));
        }
        if d.kind == "lock" && d.lock == 0 {
            out.push(format!("device {}: a lock with no level", d.id));
        }
        if matches!(d.kind.as_str(), "noisemaker" | "charge") && d.delay_s.is_empty() {
            out.push(format!("device {}: timed with no delay", d.id));
        }
    }
    for r in records.recipes.values().filter(|r| r.craft == "tinkering") {
        if r.station != "tinker" {
            out.push(format!(
                "recipe {}: tinkering is done at a tinker's table",
                r.id
            ));
        }
    }
    out
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.add_message::<TinkerMoment>();
    app.init_resource::<Steps>();
    app.register_component::<Patterns>("The tinkering patterns a body knows beyond the Novice.")
        .save_component::<Patterns>();
    app.register_component::<Device>(
        "A device set down: a trap, a bell, a noisemaker, a powder charge, a decoy waiting.",
    )
    .save_component::<Device>();
    app.register_component::<Held>("A body a trap holds where it is.")
        .save_component::<Held>();
    app.register_component::<Decoy>("A clockwork decoy walking off, coughing.")
        .save_component::<Decoy>();
    app.add_systems(Update, busy.pipe(engine_core::schedule::queue_when(tick)));
    app.register_api(
        "rpg.devices",
        "Devices set down ({set [{device, item, name, kind, mine, armed, sprung, fuse_s, holding, \
         load, at}]}), the tinkering patterns and whether each is known, and what holds you.",
        "{}",
        api_devices,
    )
    .register_api(
        "rpg.set_device",
        "Sets a device down a step ahead (or at): {item, at?, delay_s? (a fuse or a \
         noisemaker), load? (a smoke mine's smoke)} -> {device, kind, fuse_s}.",
        r#"{"item": "spring_trap"}"#,
        api_set,
    )
    .register_api(
        "rpg.take_device",
        "Takes back your device, or disarms another's (Lockcraft; a failed try springs it): \
         {device}.",
        r#"{"device": 0}"#,
        api_take,
    )
    .register_api(
        "rpg.fit_lock",
        "Fits a lock you carry to your own door or chest: {item, target} -> {level, key}. As good \
         as your Engineering, never better than the lock.",
        r#"{"item": "padlock", "target": "Your chest"}"#,
        api_fit,
    )
    .register_api(
        "rpg.take_apart",
        "Takes a device apart at a tinker's table: {item, station?} -> {learned, pattern, parts}.",
        r#"{"item": "spring_trap"}"#,
        api_apart,
    )
    .register_api(
        "rpg.learn_pattern",
        "Teaches a tinkering pattern (a trainer, a story): {recipe}.",
        r#"{"recipe": "spring_trap"}"#,
        api_learn,
    )
    .register_api(
        "rpg.free",
        "Tries to break free of a trap that holds you (Strength; a cage's door, Lockcraft): {} -> \
         {free}. {release: true} lets you out at once (a story, a friend).",
        "{}",
        api_free,
    );
}
