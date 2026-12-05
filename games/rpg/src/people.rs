//! The Valley's people, from person records (`assets/records/rpg/people.json`, kind
//! `"person"`): who they are, what they look like and wear, what they carry, where they live
//! and work, and their day (the NPC module's [`Schedule`], written as serde writes it). The
//! game spawns everyone whose place is built and who is there from the start; the story brings
//! in the rest (`game.people {spawn: id}`: Kit Fenn at supper, the wardens before dawn).
//!
//! A record's `at` is a place (`farm`, `sheepfold`, `tavern`, or a room of one, `tavern.common`)
//! and `spot` where in that place's frame they first stand. Every body keeps one id in saves
//! (`npc.<id>`), the same as its [`Resident`] id, so a save finds them again. Names marked
//! `stand_in` are placeholders until the story names them.

use std::collections::BTreeMap;

use engine::prelude::*;
use engine::world::animation::BodyRequest;
use engine::world::character::{AppearanceRequest, CharacterQuality};
use engine::world::records::Records;
use engine::world::{Faction, Saved};
use engine_npc::days::{Resident, Schedule};
use engine_rpg::{Belongings, RpgRecords};
use engine_script::quest_world::Talk;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::stage::{Site, stage_id};

/// The record file built into the game, for runs without the asset folder (tests).
const BASE: &str = include_str!("../../../assets/records/rpg/people.json");

/// One thing a person carries.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Carried {
    pub item: String,
    pub count: u32,
}

/// A person record.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PersonDef {
    pub id: String,
    pub name: String,
    pub role: String,
    /// The tag quests and topics find them by (`innkeeper`, `shepherd`).
    pub talk: String,
    pub household: String,
    /// Their home room (where they shelter) and where they work: room names or place ids.
    pub home: String,
    pub work: String,
    /// Where they first stand: a place id or a room of one.
    pub at: String,
    /// Where in that place (its own frame), m.
    pub spot: Option<[f64; 3]>,
    /// NPC groups (`child`, `elder`), besides the household.
    pub groups: Vec<String>,
    /// `villager`, `bandit`, ... (bandits fight on sight).
    pub faction: String,
    pub items: Vec<Carried>,
    /// The character module's request (seed, sex 0..1, age, outfit, headgear); a seed of 0
    /// comes from the id.
    pub look: AppearanceRequest,
    pub day: Option<Schedule>,
    /// `start` (default): there from a new game; `story`: only when the story brings them.
    pub spawn: String,
    /// A placeholder name until the story has one.
    pub stand_in: bool,
}

impl PersonDef {
    /// Their resident id and save id.
    pub fn npc_id(&self) -> String {
        format!("npc.{}", self.id)
    }

    /// The seed of their face and build: the record's, or one from the id.
    pub fn seed(&self) -> u64 {
        if self.look.seed != 0 {
            return self.look.seed;
        }
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in self.id.bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h & 0xff_ffff
    }

    pub fn at_start(&self) -> bool {
        self.spawn.is_empty() || self.spawn == "start"
    }
}

/// Who a person body is.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub id: String,
}

/// The person records, by id.
#[derive(Resource, Debug, Clone, Default)]
pub struct People(pub BTreeMap<String, PersonDef>);

/// The person records from the loaded records (with every plugin's changes), else the file
/// built into the game.
pub fn records(world: &mut World) -> People {
    let loaded = world
        .get_resource::<Records>()
        .is_some_and(|r| r.iter().next().is_some());
    let load_enabled = world
        .get_resource::<engine::world::records::RecordsConfig>()
        .is_none_or(|c| c.load_at_startup);
    if !loaded && load_enabled && world.contains_resource::<Records>() {
        engine::world::records::reload(world);
    }
    let mut out = BTreeMap::new();
    if let Some(r) = world.get_resource::<Records>() {
        for rec in r.of_kind("person") {
            let mut v = Value::Object(rec.data.clone());
            v["id"] = json!(rec.id);
            match serde_json::from_value::<PersonDef>(v) {
                Ok(p) => {
                    out.insert(p.id.clone(), p);
                }
                Err(e) => tracing::warn!("person.{}: {e}", rec.id),
            }
        }
    }
    if out.is_empty() {
        let file: Value = serde_json::from_str(BASE).unwrap_or_default();
        for v in file["records"].as_array().cloned().unwrap_or_default() {
            if let Ok(p) = serde_json::from_value::<PersonDef>(v) {
                out.insert(p.id.clone(), p);
            }
        }
    }
    People(out)
}

/// The middle of a place, in the world: `farm` (and its rooms, `yard.*`), `sheepfold`,
/// `tavern` (and its rooms). `None` for places not built yet.
pub fn place(site: &Site, at: &str) -> Option<DVec3> {
    let root = at.split('.').next().unwrap_or(at);
    match root {
        "farm" | "yard" | "" => Some(site.origin),
        "sheepfold" => Some(site.at(crate::sheepfold::FOLD)),
        "tavern" => Some(site.at(crate::tavern::TAVERN)),
        _ => None,
    }
}

/// Puts a person in the world from their record: at `at` (a world point) or their own spot.
pub fn spawn(world: &mut World, def: &PersonDef, at: Option<DVec3>) -> Result<Entity, String> {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let feet = match at {
        Some(p) => p,
        None => {
            place(&site, &def.at).ok_or_else(|| format!("{}: '{}' isn't built", def.id, def.at))?
                + DVec3::from_array(def.spot.unwrap_or_default())
        }
    };
    let seed = def.seed();
    let look = AppearanceRequest {
        seed,
        ..def.look.clone()
    };
    let mut e = world.spawn((
        Name::new(def.name.clone()),
        Transform::from_translation(feet),
        Person { id: def.id.clone() },
        BodyRequest::new("human").with_seed(seed),
        look,
        CharacterQuality::Mid,
        Saved,
        stage_id(&def.npc_id()),
    ));
    if let Some(day) = &def.day {
        let mut r = Resident::new(def.npc_id(), day.clone());
        if !def.household.is_empty() {
            r = r.of(def.household.clone());
        }
        for g in &def.groups {
            r = r.of(g.clone());
        }
        if !def.home.is_empty() {
            r = r.home(def.home.clone());
        }
        e.insert(r);
    }
    if !def.talk.is_empty() {
        e.insert(Talk {
            tags: vec![def.talk.clone()],
            ..Default::default()
        });
    }
    if def.faction == "bandit" {
        e.insert(Faction::ENEMY);
    }
    let id = e.id();
    if !def.items.is_empty()
        && let Some(records) = world.get_resource::<RpgRecords>().cloned()
    {
        let mut bag = Belongings::default();
        for c in &def.items {
            if let Err(why) = bag.add(&records, &c.item, c.count.max(1), None) {
                tracing::warn!("person.{} carries {}: {why}", def.id, c.item);
            }
        }
        world.entity_mut(id).insert(bag);
    }
    Ok(id)
}

/// Everyone there from the start whose place is built (`Startup`, after the places).
pub fn spawn_all(world: &mut World) {
    let people = records(world);
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    for def in people.0.values() {
        if !def.at_start() || place(&site, &def.at).is_none() {
            continue;
        }
        if let Err(e) = spawn(world, def, None) {
            tracing::warn!("people: {e}");
        }
    }
    world.insert_resource(people);
}

/// The body of a person by record id.
pub fn body(world: &mut World, id: &str) -> Option<Entity> {
    let mut q = world.query::<(Entity, &Person)>();
    q.iter(world).find(|(_, p)| p.id == id).map(|(e, _)| e)
}

/// `game.people`.
pub fn register(app: &mut App) {
    app.init_resource::<People>();
    app.register_api(
        "game.people",
        "The Valley's people (person records): who is in the world and where. {spawn: id, at: \
         [x, y, z] (their own spot)} brings one in; {remove: id} takes one out.",
        r#"{"spawn": "kit_fenn"}"#,
        |world, args: Value| {
            if let Some(id) = args.get("spawn").and_then(Value::as_str) {
                if let Some(e) = body(world, id) {
                    return Ok(json!({"id": e.to_bits(), "already": true}));
                }
                let def = world
                    .resource::<People>()
                    .0
                    .get(id)
                    .cloned()
                    .ok_or_else(|| format!("no person '{id}'"))?;
                let at = args.get("at").and_then(Value::as_array).and_then(|a| {
                    let v: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
                    (v.len() == 3).then(|| DVec3::new(v[0], v[1], v[2]))
                });
                let e = spawn(world, &def, at)?;
                return Ok(json!({"id": e.to_bits()}));
            }
            if let Some(id) = args.get("remove").and_then(Value::as_str) {
                let e = body(world, id).ok_or_else(|| format!("{id} isn't in the world"))?;
                world.despawn(e);
                return Ok(json!({"removed": id}));
            }
            let defs = world.resource::<People>().0.clone();
            let list: Vec<Value> = defs
                .values()
                .map(|d| {
                    let at = body(world, &d.id)
                        .and_then(|e| world.get::<Transform>(e))
                        .map(|t| t.translation.to_array());
                    json!({"id": d.id, "name": d.name, "role": d.role, "talk": d.talk,
                           "at": d.at, "in_world": at.is_some(), "position": at,
                           "stand_in": d.stand_in})
                })
                .collect();
            Ok(json!({"people": list}))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> People {
        let file: Value = serde_json::from_str(BASE).unwrap();
        let mut out = BTreeMap::new();
        for v in file["records"].as_array().unwrap() {
            let p: PersonDef = serde_json::from_value(v.clone()).unwrap();
            out.insert(p.id.clone(), p);
        }
        People(out)
    }

    #[test]
    fn ostrows_record_is_his_day() {
        let people = base();
        let o = &people.0["ostrow"];
        assert_eq!(o.name, crate::farmer::FARMER);
        assert_eq!(o.npc_id(), "npc.ostrow", "his save id and spots' owner");
        assert_eq!(o.seed(), 0x05_7a0e, "the face he had");
        assert_eq!(o.day.as_ref(), Some(&crate::farmer::day()));
    }

    #[test]
    fn every_record_reads_and_carries_real_things() {
        let people = base();
        assert!(people.0.len() >= 10);
        let records = RpgRecords::base();
        let site = Site::VALLEY;
        for p in people.0.values() {
            assert!(!p.name.is_empty() && !p.role.is_empty(), "{}", p.id);
            for c in &p.items {
                assert!(
                    records.items.contains_key(&c.item),
                    "{} carries {}",
                    p.id,
                    c.item
                );
            }
            if p.at_start() {
                assert!(
                    place(&site, &p.at).is_some(),
                    "{} starts somewhere built",
                    p.id
                );
                assert!(p.day.is_some(), "{} has a day", p.id);
            }
        }
        assert!(!people.0["kit_fenn"].at_start(), "the story brings Kit in");
    }
}
