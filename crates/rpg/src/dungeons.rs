//! Dungeons (wiki world/dungeons/index.md, "How dungeons work"; engine-design/rpg-gap-plan/
//! dungeons-rpg.md): places built to be explored, cleared and come back to.
//!
//! * **Records** ([`DungeonDef`], kind `dungeon`): its zone (the foes' levels, fixed on the
//!   first visit), its boss, the boss chest's loot list, whose its goods are, and how long it
//!   takes to fill again.
//! * **The player's book of them** ([`Dungeons`], saved): when each was found, whether they are
//!   inside, when they last left, whether it is cleared and how.
//! * **Clearing** ([`clear`]): the boss beaten (killed, talked down or put to sleep) clears it,
//!   once: [`RpgEvent::Cleared`] and the story event "dungeon_cleared". It stays cleared.
//! * **Filling again** ([`due_reset`]): Skyrim's rule (UESP, Skyrim:Respawning): ten game days
//!   away ([`RESET_DAYS`]), thirty once cleared ([`CLEARED_RESET_DAYS`]); the clock only runs
//!   while the player stays away. The game brings back its plain foes and fills its plain
//!   containers then; the boss stays beaten.
//! * **Traps** ([`Trap`]): seen by crouching near them with enough Perception ([`spots`]),
//!   disarmed with Lockcraft ([`try_disarm`]; a failed try sets it off), and a dart's damage by
//!   the dungeon's level ([`dart_damage`]).
//! * **Gates and hidden ways** ([`DungeonGate`], [`Passage::hidden`]): iron gates across a
//!   passage that a lever lifts or a key opens; passages hidden behind loose stones, found by
//!   crouching near them with enough Perception (as traps are, [`spots`]: a draught through
//!   the stones) and then shifted.
//! * **Ore veins** ([`DungeonVein`]): seams of ore in a chamber's wall that a pick mines (a
//!   [`crate::Gatherable`] "Mine"), grown back after their days.

use std::collections::BTreeMap;

use engine_core::prelude::*;
use serde_json::{Map, Value, json};

use crate::loot::{Dice, hash};
use crate::reputation::game_hours;
use crate::skills::{SkillUse, Skills};
use crate::stats::Attributes;
use crate::{RpgEvent, RpgEvents, RpgRecords};

/// Game days away before a dungeon fills again.
pub const RESET_DAYS: f64 = 10.0;
/// Game days away before a cleared dungeon fills again.
pub const CLEARED_RESET_DAYS: f64 = 30.0;
/// How near a trap must be to be seen, m (the game measures it).
pub const TRAP_SEEN_M: f64 = 6.0;

/// A dungeon's record.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DungeonDef {
    pub id: String,
    /// "The Barrows of Ruthven".
    pub name: String,
    /// Its `zone` record: the levels its foes are met at.
    pub zone: String,
    /// Its boss, a `foe` record.
    pub boss: String,
    /// The boss chest's loot list: one special item for sure.
    pub boss_chest: String,
    /// Whose its goods are: taking them is a theft (grave goods are the families').
    pub owner: String,
    /// Game days away before it fills again (0: [`RESET_DAYS`]).
    pub reset_days: f64,
    /// The same once cleared (0: [`CLEARED_RESET_DAYS`]).
    pub cleared_reset_days: f64,
    /// The wiki page.
    pub page: String,
    /// What its boss says, by moment ("wake", "kneel", ...). STAND-IN text until the story is
    /// written.
    pub lines: BTreeMap<String, String>,
    /// The levels its foes are met at, for a dungeon with no zone record of its own: the loader
    /// makes its zone (named `zone`, or its id) from these.
    pub levels: Option<[u32; 2]>,
    /// A cave the game grows from chambers and passages (caves-rpg.md).
    pub cave: Option<CaveDef>,
    /// Who lives there: brought when the player first comes near, and again when it fills.
    pub foes: Vec<DungeonFoe>,
    /// Its chests, packs and crates (filled from their loot lists, and again when it fills).
    pub chests: Vec<DungeonChest>,
    /// Its fires and lamps.
    pub lights: Vec<DungeonLight>,
    pub traps: Vec<DungeonTrap>,
    /// Gates across its passages.
    pub gates: Vec<DungeonGate>,
    /// Things lying about to pick up (a key on a crate).
    pub items: Vec<DungeonItem>,
    /// Seams of ore in its walls.
    pub veins: Vec<DungeonVein>,
}

/// A cave, in the dungeon's own frame (m; +Y up, the origin on the ground at its middle):
/// chambers joined by passages, carved out of a knoll of rock `cover` thick over the roofs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaveDef {
    pub chambers: Vec<Chamber>,
    pub passages: Vec<Passage>,
    /// Rock over the roofs, m.
    pub cover: f32,
    /// The rock's roughness and the knoll's lumps.
    pub seed: u64,
}

impl Default for CaveDef {
    fn default() -> Self {
        Self {
            chambers: Vec::new(),
            passages: Vec::new(),
            cover: 2.2,
            seed: 1,
        }
    }
}

impl CaveDef {
    pub fn chamber(&self, id: &str) -> Option<&Chamber> {
        self.chambers.iter().find(|c| c.id == id)
    }
}

/// A chamber: a hollow like an egg standing on its flat floor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chamber {
    pub id: String,
    /// The middle of its floor.
    pub at: [f32; 3],
    /// Its half width (x) and half depth (z) at the widest, m.
    pub size: [f32; 2],
    /// Floor to roof, m.
    pub height: f32,
}

impl Default for Chamber {
    fn default() -> Self {
        Self {
            id: String::new(),
            at: [0.0; 3],
            size: [4.0, 4.0],
            height: 3.6,
        }
    }
}

/// A passage between two chambers (or out to the open: `to` "out", ending at `out`; or a
/// crack up to the sky over a chamber: `to` "sky"), along its floor through the `via` points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Passage {
    pub from: String,
    pub to: String,
    pub via: Vec<[f32; 3]>,
    /// The mouth's floor outside the knoll, when `to` is "out".
    pub out: Option<[f32; 3]>,
    pub width: f32,
    pub height: f32,
    /// Walled up with loose stones at its `from` end: found by crouching near with
    /// Perception (times ten) of `hide`, then shifted.
    pub hidden: bool,
    pub hide: i32,
}

impl Default for Passage {
    fn default() -> Self {
        Self {
            from: String::new(),
            to: String::new(),
            via: Vec::new(),
            out: None,
            width: 2.4,
            height: 2.6,
            hidden: false,
            hide: 50,
        }
    }
}

impl Passage {
    /// A way out to the open.
    pub fn is_mouth(&self) -> bool {
        self.to == "out"
    }

    /// A crack up through the roof to the sky (`to` "sky"): daylight comes down it.
    pub fn is_shaft(&self) -> bool {
        self.to == "sky"
    }
}

/// Foes a dungeon holds, in one chamber.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DungeonFoe {
    /// A `foe` record.
    pub foe: String,
    pub count: u32,
    /// The chamber.
    pub at: String,
    /// What they are called (numbered after the first when more than one).
    pub name: String,
    /// Asleep (or lying up) until they hear the player.
    pub sleeping: bool,
    /// The dungeon's boss: beaten, it clears the dungeon.
    pub boss: bool,
}

/// A container a dungeon holds.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DungeonChest {
    pub name: String,
    /// Its loot list.
    pub loot: String,
    pub at: String,
    /// From the chamber's floor middle, m.
    pub offset: [f32; 3],
    /// "chest", "crate", "pack", "urn".
    pub look: String,
    /// The boss chest (one special item for sure).
    pub boss: bool,
}

/// A fire or a lamp in a chamber.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DungeonLight {
    pub at: String,
    pub offset: [f32; 3],
    /// "fire", "lantern", "candle", or "daylight" (a crack in the roof).
    pub kind: String,
}

/// A gate across the passage between chambers `from` and `to`: iron bars that slide up into
/// the roof. A lever opens it (and shuts it again); a key opens it from either side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DungeonGate {
    pub from: String,
    pub to: String,
    /// Where along the passage, 0..1 from `from`.
    pub along: f32,
    /// The lever: in chamber `at`, `offset` from its floor middle.
    pub lever: Option<DungeonSpot>,
    /// An item that unlocks it ("" for none).
    pub key: String,
    /// What the prompts call it.
    pub name: String,
}

impl Default for DungeonGate {
    fn default() -> Self {
        Self {
            from: String::new(),
            to: String::new(),
            along: 0.5,
            lever: None,
            key: String::new(),
            name: "the gate".into(),
        }
    }
}

/// A thing lying in a chamber, `offset` from its floor middle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DungeonItem {
    pub item: String,
    pub count: u32,
    pub at: String,
    pub offset: [f32; 3],
}

impl Default for DungeonItem {
    fn default() -> Self {
        Self {
            item: String::new(),
            count: 1,
            at: String::new(),
            offset: [0.0; 3],
        }
    }
}

/// A seam of ore in chamber `at`'s wall, found by looking from its middle along `bearing`
/// (degrees in the dungeon's frame: 0 along +X, 90 along +Z) at `height` over its floor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DungeonVein {
    /// The item mined ("iron_ore").
    pub ore: String,
    pub at: String,
    pub bearing: f32,
    pub height: f32,
    /// How much a mining gives.
    pub min: u32,
    pub max: u32,
    /// Days until it can be mined again.
    pub regrow_days: f32,
    /// What the prompt calls it ("an iron seam"; else from the ore).
    pub name: String,
}

impl Default for DungeonVein {
    fn default() -> Self {
        Self {
            ore: String::new(),
            at: String::new(),
            bearing: 0.0,
            height: 1.1,
            min: 2,
            max: 4,
            regrow_days: 30.0,
            name: String::new(),
        }
    }
}

/// A spot in a chamber, from its floor middle.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DungeonSpot {
    pub at: String,
    pub offset: [f32; 3],
}

/// A trap in a chamber or passage end.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DungeonTrap {
    pub at: String,
    pub offset: [f32; 3],
    /// "darts" (a plate), as [`Trap::kind`].
    pub kind: String,
    /// The Perception, times ten, that sees it (0: the default).
    pub hide: i32,
    /// Lockcraft's 0..100 to disarm it (0: the default).
    pub difficulty: f32,
}

impl DungeonDef {
    /// Game hours away before it fills again, cleared or not.
    pub fn reset_hours(&self, cleared: bool) -> f64 {
        let days = if cleared {
            if self.cleared_reset_days > 0.0 {
                self.cleared_reset_days
            } else {
                CLEARED_RESET_DAYS
            }
        } else if self.reset_days > 0.0 {
            self.reset_days
        } else {
            RESET_DAYS
        };
        days * 24.0
    }
}

/// One dungeon in the player's book.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Visit {
    /// The game hour it was first entered.
    pub first_h: f64,
    pub inside: bool,
    /// The game hour they last came out (the reset clock runs from it).
    pub left_h: Option<f64>,
    /// How it was cleared ("killed", "talked", "asleep"); empty while it isn't.
    pub cleared: String,
    pub cleared_h: Option<f64>,
    /// How many times it has filled again.
    pub resets: u32,
    /// Traps tried, for the dice.
    pub tries: u32,
}

/// The dungeons the player has found. Saved, on the player.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Dungeons {
    pub visits: BTreeMap<String, Visit>,
}

/// A trap: a pressure plate's darts, a tripwire. Saved with its dungeon's things.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trap {
    /// "darts".
    pub kind: String,
    /// What it is called in the prompt and the toasts: "a pressure plate".
    pub name: String,
    /// The dungeon it is in.
    pub dungeon: String,
    /// The Perception, times ten, that sees it (40: Perception 4).
    pub hide: i32,
    /// How hard it is to disarm, on Lockcraft's 0..100.
    pub difficulty: f32,
    pub armed: bool,
    pub found: bool,
}

impl Default for Trap {
    fn default() -> Self {
        Self {
            kind: "darts".into(),
            name: "a pressure plate".into(),
            dungeon: String::new(),
            hide: 40,
            difficulty: 25.0,
            armed: true,
            found: false,
        }
    }
}

/// A dungeon's record by id.
pub fn def(world: &World, id: &str) -> Option<DungeonDef> {
    world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.dungeons.get(id).cloned())
}

/// `who`'s visit to `id` (a default one if they haven't found it).
pub fn visit(world: &World, who: Entity, id: &str) -> Visit {
    world
        .get::<Dungeons>(who)
        .and_then(|d| d.visits.get(id).cloned())
        .unwrap_or_default()
}

fn set_visit(world: &mut World, who: Entity, id: &str, v: Visit) {
    let mut d = world.get::<Dungeons>(who).cloned().unwrap_or_default();
    d.visits.insert(id.to_string(), v);
    world.entity_mut(who).insert(d);
}

/// `who` goes in: the first time it is found (the toast, the story's "dungeon_entered", its
/// zone's level fixed to theirs), and the reset clock stops. Returns whether it was the first.
pub fn enter(world: &mut World, who: Entity, id: &str) -> Result<bool, String> {
    let d = def(world, id).ok_or_else(|| format!("no dungeon '{id}'"))?;
    let now = game_hours(world);
    let known = world
        .get::<Dungeons>(who)
        .is_some_and(|b| b.visits.contains_key(id));
    let mut v = visit(world, who, id);
    if v.inside {
        return Ok(false);
    }
    if !known {
        v.first_h = now;
    }
    v.inside = true;
    set_visit(world, who, id, v);
    if !known {
        let level = crate::foes::zone_level(world, Some(who), &d.zone);
        let levels = world
            .get_resource::<RpgRecords>()
            .and_then(|r| r.zones.get(&d.zone).map(|z| z.levels))
            .unwrap_or([level, level]);
        world
            .resource_mut::<RpgEvents>()
            .push(RpgEvent::DungeonFound {
                who,
                dungeon: id.to_string(),
                name: d.name.clone(),
                levels,
            });
    }
    Ok(!known)
}

/// `who` comes out: the reset clock starts.
pub fn leave(world: &mut World, who: Entity, id: &str) {
    let mut v = visit(world, who, id);
    if !v.inside {
        return;
    }
    v.inside = false;
    v.left_h = Some(game_hours(world));
    set_visit(world, who, id, v);
}

/// Whether `who` is inside `id` now.
pub fn inside(world: &World, who: Entity, id: &str) -> bool {
    visit(world, who, id).inside
}

/// Whether `id` has been cleared by `who`.
pub fn is_cleared(world: &World, who: Entity, id: &str) -> bool {
    !visit(world, who, id).cleared.is_empty()
}

/// Whether `id` is due to fill again: `who` has been out of it long enough (ten days, thirty
/// once cleared).
pub fn due_reset(world: &World, who: Entity, id: &str) -> bool {
    let Some(d) = def(world, id) else {
        return false;
    };
    let v = visit(world, who, id);
    match (v.inside, v.left_h) {
        (false, Some(left)) => game_hours(world) - left >= d.reset_hours(!v.cleared.is_empty()),
        _ => false,
    }
}

/// The game has filled `id` again: the next reset counts from now.
pub fn mark_reset(world: &mut World, who: Entity, id: &str) {
    let mut v = visit(world, who, id);
    v.resets += 1;
    if v.left_h.is_some() {
        v.left_h = Some(game_hours(world));
    }
    set_visit(world, who, id, v);
}

/// `id` cleared by `who`, `how` ("killed", "talked", "asleep"): true the first time (the event,
/// the story's "dungeon_cleared").
pub fn clear(world: &mut World, who: Entity, id: &str, how: &str) -> bool {
    let Some(d) = def(world, id) else {
        return false;
    };
    let mut v = visit(world, who, id);
    if !v.cleared.is_empty() {
        return false;
    }
    v.cleared = how.to_string();
    v.cleared_h = Some(game_hours(world));
    set_visit(world, who, id, v);
    world.resource_mut::<RpgEvents>().push(RpgEvent::Cleared {
        who,
        dungeon: id.to_string(),
        name: d.name,
        how: how.to_string(),
    });
    true
}

/// What the boss chest of `id` holds, rolled at `level` from `seed`: its loot list (whose
/// special entry is sure).
pub fn boss_chest(records: &RpgRecords, id: &str, level: u32, seed: u64) -> Vec<(String, u32)> {
    match records.dungeons.get(id) {
        Some(d) if !d.boss_chest.is_empty() => {
            crate::loot::roll(records, &d.boss_chest, level, seed)
        }
        _ => Vec::new(),
    }
}

/// What the boss of `id` says at `moment` (empty if nothing).
pub fn line(world: &World, id: &str, moment: &str) -> String {
    def(world, id)
        .and_then(|d| d.lines.get(moment).cloned())
        .unwrap_or_default()
}

/// The first crown `who` carries that a crownless king would take: any item tagged `crown`
/// that is not a relic (the Iron Circlet is his own).
pub fn a_crown(world: &World, who: Entity) -> Option<String> {
    let records = world.get_resource::<RpgRecords>()?;
    let bag = world.get::<crate::Belongings>(who)?;
    bag.stacks
        .iter()
        .filter(|s| s.count > 0)
        .find(|s| {
            records.items.get(&s.item).is_some_and(|d| {
                d.tags.iter().any(|t| t == "crown") && !d.tags.iter().any(|t| t == "relic")
            })
        })
        .map(|s| s.item.clone())
}

/// `who` tries to talk a boss round (Persuasion against `need`, the wiki's ranks: Adept 50):
/// true if their Persuasion is enough. Either way it teaches Persuasion.
pub fn persuade(world: &mut World, who: Entity, need: u32, on: &str) -> bool {
    let skill = world
        .get::<Skills>(who)
        .map_or(0, |s| s.level("persuasion"));
    let ok = skill >= need;
    crate::api::teach(
        world,
        who,
        SkillUse::new(who, "persuasion", if ok { 25.0 } else { 6.0 })
            .difficulty(need as f32)
            .on(on.to_string()),
    );
    ok
}

/// Whether Perception `perception` sees a trap hidden at `hide`.
pub fn spots(perception: i32, hide: i32) -> bool {
    perception * 10 >= hide
}

/// The chance Lockcraft `skill` disarms a trap of `difficulty` (0..100).
pub fn disarm_chance(skill: f32, difficulty: f32) -> f32 {
    (0.55 + (skill - difficulty) / 100.0).clamp(0.1, 0.95)
}

/// What a dart trap does at the dungeon's level.
pub fn dart_damage(level: u32) -> f32 {
    10.0 + 2.0 * level as f32
}

/// `who` crouched near `trap` (the game measures [`TRAP_SEEN_M`]): seen if their Perception
/// is enough; the event the first time. Returns whether it is found now.
pub fn notice(world: &mut World, who: Entity, trap: Entity) -> bool {
    let perception = world.get::<Attributes>(who).map_or(4, |a| a.perception);
    let Some(t) = world.get::<Trap>(trap).cloned() else {
        return false;
    };
    if t.found || !t.armed {
        return t.found;
    }
    if !spots(perception, t.hide) {
        return false;
    }
    if let Some(mut t) = world.get_mut::<Trap>(trap) {
        t.found = true;
    }
    world.resource_mut::<RpgEvents>().push(RpgEvent::TrapFound {
        who,
        what: t.name.clone(),
        trap,
        kind: t.kind.clone(),
        dungeon: t.dungeon.clone(),
    });
    true
}

/// `who` tries to disarm `trap` with Lockcraft: `Ok(true)` disarmed (taught Lockcraft),
/// `Ok(false)` failed (the game sets it off).
pub fn try_disarm(world: &mut World, who: Entity, trap: Entity) -> Result<bool, String> {
    let t = world.get::<Trap>(trap).cloned().ok_or("not a trap")?;
    if !t.armed {
        return Err(format!("{} is already safe", t.name));
    }
    let skill = world
        .get::<Skills>(who)
        .map_or(5.0, |s| s.level("lockcraft") as f32);
    let mut v = visit(world, who, &t.dungeon);
    v.tries += 1;
    let tries = v.tries;
    set_visit(world, who, &t.dungeon, v);
    // Seeded from the dungeon, the trap, the tries and the minute (never from an entity).
    let minute = (game_hours(world) * 60.0).floor() as u64;
    let mut dice = Dice::new(
        hash(&format!("{}:{}", t.dungeon, t.name)) ^ u64::from(tries).rotate_left(17) ^ minute,
    );
    let ok = dice.unit() < disarm_chance(skill, t.difficulty);
    crate::api::teach(
        world,
        who,
        SkillUse::new(who, "lockcraft", if ok { 12.0 } else { 3.0 })
            .difficulty(t.difficulty)
            .on(format!("trap:{}", t.name)),
    );
    if ok {
        if let Some(mut t) = world.get_mut::<Trap>(trap) {
            t.armed = false;
            t.found = true;
        }
        world
            .resource_mut::<RpgEvents>()
            .push(RpgEvent::TrapDisarmed {
                who,
                what: t.name.clone(),
                trap,
                kind: t.kind.clone(),
                dungeon: t.dungeon.clone(),
            });
    }
    Ok(ok)
}

/// A trap went off on `who` for `damage` (the game does the damage): the event, and it is
/// spent.
pub fn sprung(world: &mut World, who: Entity, trap: Entity, damage: f32) {
    let Some(t) = world.get::<Trap>(trap).cloned() else {
        return;
    };
    if let Some(mut t) = world.get_mut::<Trap>(trap) {
        t.armed = false;
        t.found = true;
    }
    world
        .resource_mut::<RpgEvents>()
        .push(RpgEvent::TrapSprung {
            who,
            what: t.name,
            damage,
            trap,
            kind: t.kind,
            dungeon: t.dungeon,
        });
}

/// The book as JSON.
pub fn json_of(world: &World, who: Entity) -> Value {
    let book = world.get::<Dungeons>(who).cloned().unwrap_or_default();
    let records = world.get_resource::<RpgRecords>();
    let list: Vec<Value> = book
        .visits
        .iter()
        .map(|(id, v)| {
            let name = records
                .and_then(|r| r.dungeons.get(id))
                .map(|d| d.name.clone())
                .unwrap_or_default();
            json!({"id": id, "name": name, "inside": v.inside, "cleared": v.cleared,
                   "first_h": v.first_h, "left_h": v.left_h, "resets": v.resets,
                   "reset_due": due_reset(world, who, id)})
        })
        .collect();
    json!({ "dungeons": list })
}

/// The story's facts: `cleared_<id>` 1 for each cleared dungeon, `inside_dungeon` its id.
pub fn facts(world: &World, who: Entity, f: &mut Map<String, Value>) {
    let book = world.get::<Dungeons>(who).cloned().unwrap_or_default();
    let mut here = String::new();
    for (id, v) in &book.visits {
        if !v.cleared.is_empty() {
            f.insert(format!("cleared_{id}"), Value::from(1));
        }
        if v.inside {
            here = id.clone();
        }
    }
    f.insert("inside_dungeon".into(), Value::from(here));
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.register_component::<Dungeons>(
        "The dungeons the player has found: when, inside or not, when they left, cleared and how.",
    )
    .save_component::<Dungeons>();
    app.register_component::<Trap>(
        "A trap in a dungeon: its kind and name, how well hidden, how hard to disarm, armed, found.",
    )
    .save_component::<Trap>();
    app.register_api(
        "rpg.dungeons",
        "The dungeons the player (or `who`) has found: {dungeons: [{id, name, inside, cleared \
         (how, or empty), first_h, left_h, resets, reset_due}]}.",
        "{}",
        |world, _args| {
            let e = crate::api::who(world, &_args)?;
            Ok(json_of(world, e))
        },
    );
    app.register_api(
        "rpg.fish",
        "What bites in a water: {water: lake | river | cave, hour?} -> {water, fish: [{id, \
         name, item, kg, fight, feeding}]}.",
        r#"{"water": "river", "hour": 6.5}"#,
        |world, args| {
            let records = world.get_resource::<RpgRecords>().ok_or("no RPG records")?;
            Ok(crate::fishing::api_fish(records, &args))
        },
    );
    app.register_api(
        "rpg.dice",
        "Who plays Bones (the tavern dice game): {place?} -> {players: [{id, name, person, \
         place, stakes, target, nerve}]}.",
        r#"{"place": "tavern.common"}"#,
        |world, args| {
            let records = world.get_resource::<RpgRecords>().ok_or("no RPG records")?;
            Ok(crate::dice::api_dice(records, &args))
        },
    );
    app.register_api(
        "rpg.clear_dungeon",
        "Clears a dungeon for the player (a quest's own ending): {id, how: killed | talked | \
         asleep} -> {ok, first}. Once only; it stays cleared after it fills again.",
        r#"{"id": "barrows_of_ruthven", "how": "asleep"}"#,
        |world, args| {
            let e = crate::api::who(world, &args)?;
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .ok_or("id: which dungeon")?
                .to_string();
            if def(world, &id).is_none() {
                return Err(format!("no dungeon '{id}'"));
            }
            let how = args.get("how").and_then(Value::as_str).unwrap_or("killed");
            let first = clear(world, e, &id, how);
            Ok(json!({"ok": true, "first": first}))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dungeon_fills_again_after_ten_days_and_thirty_once_cleared() {
        let d = DungeonDef::default();
        assert_eq!(d.reset_hours(false), 240.0);
        assert_eq!(d.reset_hours(true), 720.0);
        let own = DungeonDef {
            reset_days: 3.0,
            cleared_reset_days: 7.0,
            ..Default::default()
        };
        assert_eq!(own.reset_hours(false), 72.0);
        assert_eq!(own.reset_hours(true), 168.0);
    }

    #[test]
    fn traps_are_seen_by_perception_and_disarmed_by_lockcraft() {
        assert!(spots(4, 40));
        assert!(!spots(3, 40));
        assert!(disarm_chance(60.0, 25.0) > disarm_chance(10.0, 25.0));
        assert!(disarm_chance(100.0, 0.0) <= 0.95);
        assert!(disarm_chance(0.0, 100.0) >= 0.1);
        assert!(dart_damage(15) > dart_damage(5));
    }

    #[test]
    fn a_trap_is_heard_where_it_is() {
        let mut w = World::new();
        let (who, trap) = (w.spawn_empty().id(), w.spawn_empty().id());
        let ev = |n: u32| {
            let (what, kind, dungeon) = (
                "a pressure plate".to_string(),
                "darts".to_string(),
                "barrows_of_ruthven".to_string(),
            );
            match n {
                0 => RpgEvent::TrapFound {
                    who,
                    what,
                    trap,
                    kind,
                    dungeon,
                },
                1 => RpgEvent::TrapDisarmed {
                    who,
                    what,
                    trap,
                    kind,
                    dungeon,
                },
                _ => RpgEvent::TrapSprung {
                    who,
                    what,
                    damage: 14.0,
                    trap,
                    kind,
                    dungeon,
                },
            }
        };
        for (n, kind, amount) in [
            (0, "trap_found", 1.0),
            (1, "trap_disarmed", 1.0),
            (2, "trap_sprung", 14.0),
        ] {
            let s = crate::story_event(&ev(n)).unwrap();
            assert_eq!(s.kind, kind);
            assert_eq!((s.actor, s.target), (Some(who), Some(trap)));
            assert_eq!(
                (s.item.as_str(), s.place.as_str()),
                ("darts", "barrows_of_ruthven")
            );
            assert_eq!(s.amount, amount);
        }
    }
}
