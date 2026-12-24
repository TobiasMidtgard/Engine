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
//!
//! The quests bring people in and kill them through `rpg.spawn_person {person, name, at}` (one
//! record can be several bodies by name: two grey coats from `seal_warden`) and `rpg.kill {who,
//! cause}` (the body goes limp, keeps no day, says nothing, and stays [`Fallen`] in saves).

use std::collections::BTreeMap;

use engine::prelude::*;
use engine::world::animation::BodyRequest;
use engine::world::animation::{AnimationParams, Ragdoll};
use engine::world::character::{AppearanceRequest, CharacterQuality};
use engine::world::records::Records;
use engine::world::{DamageKind, Died, Faction, Saved};
use engine_character::{BuildOptions, BuiltCharacter, CharacterBuild};
use engine_npc::NpcMotor;
use engine_npc::days::{Resident, Schedule};
use engine_rpg::{Belongings, Merchant, RpgRecords, Trainer};
use engine_script::quest_world::Talk;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::stage::{Site, stage_id};

/// The record file built into the game, for runs without the asset folder (tests).
pub(crate) const BASE: &str = include_str!("../../../assets/records/rpg/people.json");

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
    /// What they sell and buy (`restock`: a loot list their stock is rolled from; the seed
    /// comes from the id when 0).
    pub merchant: Option<Merchant>,
    /// The skills they teach and up to which rank.
    pub trainer: Option<Trainer>,
    /// Animation params they come in with (`clutch` for a wound held, `lame_l`).
    pub params: BTreeMap<String, f32>,
    /// Props on their body from the animation module: `bolt` (a crossbow bolt in the side).
    pub props: Vec<String>,
    /// Will travel with the player ([`engine_rpg::party`]): a follower's wage a day, how
    /// they fight, the deeds they like and mind. Their facts key is the record id.
    pub companion: Option<engine_rpg::Hireable>,
    /// What they are as a foe on the bestiary's numbers: a `foe` record id (old_sorrel,
    /// seal_warden), their level and health from it ([`crate::foes`]).
    pub foe: Option<String>,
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

/// Someone the story killed (`rpg.kill`): limp where they fell or slumped where they died, with
/// no day and nothing to say.
/// Kept in saves, so a load finds them dead.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Fallen {
    pub cause: String,
}

/// A guard or one of the watch: by their role, their groups, or a guard's post in their day
/// (as the NPC minds' law knows them).
pub fn is_the_law(def: &PersonDef) -> bool {
    let role = def.role.to_lowercase();
    role.contains("watch")
        || role.contains("guard")
        || def
            .groups
            .iter()
            .any(|g| g.contains("guard") || g.contains("watch"))
        || def.day.as_ref().is_some_and(|d| {
            d.blocks
                .iter()
                .any(|b| b.activity == engine_npc::days::Activity::Guard)
        })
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
/// `tavern` (and its rooms), `halfbell`, the mill, the West End (`westend`, and each house
/// by its room, `westend.holm`: that house's floor) and the market square (`market`). `None`
/// for places not built yet.
pub fn place(site: &Site, at: &str) -> Option<DVec3> {
    let root = at.split('.').next().unwrap_or(at);
    match root {
        "farm" | "yard" | "" => Some(site.origin),
        "sheepfold" => Some(site.at(crate::sheepfold::FOLD)),
        "tavern" => Some(site.at(crate::tavern::TAVERN)),
        "halfbell" => Some(site.at(crate::halfbell::HALFBELL)),
        "burnt_mill" | "mill" => Some(site.at(crate::mill::MILL)),
        "westend" => crate::village::place(at).map(|p| site.at(p)),
        "market" => Some(site.at(crate::village::MARKET)),
        _ => None,
    }
}

/// The middle of the floor of the room called `name`'s first box, in the world: a place no
/// code builds (a town the editor laid out and the game streamed in names its buildings' rooms
/// by their place ids).
pub fn room_floor(world: &mut World, name: &str) -> Option<DVec3> {
    let mut q = world.query::<(&engine::world::interior::Room, &GlobalTransform)>();
    q.iter(world)
        .find(|(r, _)| r.name == name)
        .and_then(|(r, g)| {
            let b = r.boxes.first()?;
            Some(g.transform_point((b.center - Vec3::Y * b.half_extents.y).as_dvec3()))
        })
}

/// Puts a person in the world from their record: at `at` (a world point) or their own spot.
pub fn spawn(world: &mut World, def: &PersonDef, at: Option<DVec3>) -> Result<Entity, String> {
    spawn_as(world, def, None, at)
}

/// The day `def` lives by, as `id`: the record's own hours, else (a person of a town built in
/// the editor: a home, a workplace and a trade, no hours) the day their trade keeps. `None`
/// for someone with neither (a traveller, a bandit).
fn resident_of(def: &PersonDef, id: &str) -> Option<Resident> {
    match &def.day {
        Some(day) => Some(Resident::new(id.to_string(), day.clone())),
        None if !def.home.is_empty() || !def.work.is_empty() => {
            Some(Resident::living(id, &def.role, &def.home, &def.work))
        }
        None => None,
    }
}

/// The save id (and resident id) of `def`'s body called `name`: `npc.<id>` under the record's
/// own name, `npc.<id>:<name>` for another body of the same record.
/// Standing height of a child this old, m: about 1.04 at four, 1.34 at nine and 1.64 at
/// fourteen (the middle of the growth charts). `None` from fifteen on: a grown body.
fn child_height(age: f32) -> Option<f32> {
    if age < 15.0 {
        Some(0.8 + 0.06 * age.max(2.0))
    } else {
        None
    }
}

/// A grown body's motor cut to a child's height: a stride as long as the legs (speed by the
/// square root of height, as a walk's pace goes), a narrower body and a lower step.
fn child_motor(m: NpcMotor, height: f32) -> NpcMotor {
    let k = height / m.height;
    let stride = k.sqrt();
    NpcMotor {
        walk_speed: m.walk_speed * stride,
        run_speed: m.run_speed * stride,
        sprint_speed: m.sprint_speed * stride,
        radius: m.radius * k,
        height,
        step_height: m.step_height * k,
        ..m
    }
}

pub fn body_id(def: &PersonDef, name: Option<&str>) -> String {
    match name {
        Some(n) if !n.is_empty() && n != def.name => format!("{}:{n}", def.npc_id()),
        _ => def.npc_id(),
    }
}

/// [`spawn`], called `name` instead of the record's name when given.
pub fn spawn_as(
    world: &mut World,
    def: &PersonDef,
    name: Option<&str>,
    at: Option<DVec3>,
) -> Result<Entity, String> {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let feet = match at {
        Some(p) => p,
        None => {
            place(&site, &def.at)
                .or_else(|| room_floor(world, &def.at))
                .ok_or_else(|| format!("{}: '{}' isn't built", def.id, def.at))?
                + DVec3::from_array(def.spot.unwrap_or_default())
        }
    };
    let seed = def.seed();
    let look = AppearanceRequest {
        seed,
        ..def.look.clone()
    };
    let id = body_id(def, name);
    // A child stands and strides as one (NPC AI wades fords and leads by the hand by height).
    // The Valley's youngest are fifteen and up, grown, so nobody there is small yet.
    let small = def
        .look
        .age
        .and_then(|[lo, hi]| child_height((lo + hi) / 2.0));
    let body = match small {
        Some(h) => BodyRequest::new("human").with_seed(seed).with_height(h),
        None => BodyRequest::new("human").with_seed(seed),
    };
    // What they will think of the player: their faction, its outlook, their home's region.
    let home = [&def.home, &def.work, &def.at]
        .into_iter()
        .find(|p| !p.is_empty())
        .cloned()
        .unwrap_or_default();
    let opinion = crate::standing::opinion_for(
        world.get_resource::<RpgRecords>(),
        &def.faction,
        &def.groups,
        &home,
    );
    let mut e = world.spawn((
        Name::new(
            name.filter(|n| !n.is_empty())
                .unwrap_or(&def.name)
                .to_string(),
        ),
        Transform::from_translation(feet),
        Person { id: def.id.clone() },
        body,
        look,
        // A crowd's detail until [`rank_detail`] finds them near the camera: forty villagers
        // at mid detail would hold some 2.5 GB.
        CharacterQuality::Crowd,
        Saved,
        stage_id(&id),
        opinion,
    ));
    if let Some(mut r) = resident_of(def, &id) {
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
        if let Some(h) = small {
            let m = e.get::<NpcMotor>().copied().unwrap_or_default();
            e.insert(child_motor(m, h));
        }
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
    // The law here: who puts you down hands you to the cell, not the ditch
    // (`engine_rpg::defeat`).
    if is_the_law(def) {
        e.insert(engine_rpg::Foe(engine_rpg::defeat::FoeKind::Watch));
    }
    if let Some(f) = &def.foe {
        e.insert(crate::foes::FoeAs(f.clone()));
    }
    if let Some(m) = &def.merchant {
        let mut m = m.clone();
        if m.seed == 0 {
            m.seed = def.seed();
        }
        // Their trade, which the calendar's rest day and festivals go by.
        if m.kind.is_empty() {
            m.kind = def.talk.clone();
        }
        e.insert(m);
    }
    if let Some(t) = &def.trainer {
        e.insert(t.clone());
    }
    if let Some(c) = &def.companion {
        let mut c = c.clone();
        if c.key.is_empty() {
            c.key = def.id.clone();
        }
        e.insert(c);
    }
    if !def.params.is_empty() {
        let mut p = AnimationParams::default();
        for (k, v) in &def.params {
            p.set(k, *v);
        }
        e.insert(p);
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
    for prop in &def.props {
        match prop.as_str() {
            "bolt" => {
                engine_anim::props::spawn_bolt(world, id);
            }
            other => tracing::warn!("person.{}: no prop '{other}'", def.id),
        }
    }
    Ok(id)
}

/// Everyone there from the start whose place is built (`Startup`, after the places).
pub fn spawn_all(world: &mut World) {
    let people = records(world);
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let nobody = world
        .get_resource::<crate::GameArgs>()
        .is_some_and(|a| a.no_people);
    for def in people.0.values().filter(|_| !nobody) {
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

/// The body of record `id` called `name`.
fn body_named(world: &mut World, id: &str, name: &str) -> Option<Entity> {
    let mut q = world.query::<(Entity, &Person, &Name)>();
    q.iter(world)
        .find(|(_, p, n)| p.id == id && n.as_str() == name)
        .map(|(e, _, _)| e)
}

/// A `[x, y, z]` from `args[key]`.
fn point(args: &Value, key: &str) -> Option<DVec3> {
    let v: Vec<f64> = args
        .get(key)?
        .as_array()?
        .iter()
        .filter_map(Value::as_f64)
        .collect();
    (v.len() == 3).then(|| DVec3::new(v[0], v[1], v[2]))
}

/// What a story death's `cause` was, as engine_world says it.
fn cause_kind(cause: &str) -> DamageKind {
    match cause {
        "slash" | "blade" | "sword" | "axe" => DamageKind::Slash,
        "pierce" | "arrow" | "bolt" | "stab" | "knife" => DamageKind::Pierce,
        "shot" | "gun" | "ballistic" => DamageKind::Ballistic,
        "fire" | "burn" | "smoke" => DamageKind::Fire,
        "cold" | "frost" => DamageKind::Cold,
        "magic" | "spell" => DamageKind::Magic,
        "fall" => DamageKind::Fall,
        "bleed" | "wound" => DamageKind::Bleed,
        _ => DamageKind::Blunt,
    }
}

/// Kills `e` for the story: down in the RPG's vitals, limp, no day, nothing to say, [`Fallen`],
/// and a [`Died`] for everyone who reacts to deaths (the quests' `kill` event among them).
/// `false` if they were already dead.
pub fn kill(world: &mut World, e: Entity, cause: &str) -> bool {
    if world.get::<Fallen>(e).is_some() {
        return false;
    }
    let mut was_down = false;
    if let Some(mut v) = world.get_mut::<engine_rpg::Vitals>(e) {
        was_down = v.down;
        v.health = 0.0;
        v.down = true;
    }
    lay_down(world, e, cause);
    world.entity_mut(e).insert(Fallen {
        cause: cause.to_string(),
    });
    if !was_down {
        let point = world
            .get::<Transform>(e)
            .map(|t| t.translation)
            .unwrap_or_default();
        if let Some(mut died) = world.get_resource_mut::<Messages<Died>>() {
            died.write(Died {
                entity: e,
                killer: None,
                cause: cause_kind(cause),
                point,
            });
        }
    }
    true
}

/// A death the story wrote (`cause` "story", a scene's `die`) or a slow wound ("bolt") is
/// played: they sit down slumped and breathe their last (the animation module's `dying`; they
/// need a wall or bench about 0.36 m behind), and stay so. Any other is a limp body.
fn played(cause: &str) -> bool {
    matches!(cause, "story" | "bolt" | "wound")
}

/// A dead body, with no day and nothing to say: limp, or played out (see [`played`]).
fn lay_down(world: &mut World, e: Entity, cause: &str) {
    let mut body = world.entity_mut(e);
    body.remove::<(Resident, Talk)>();
    if played(cause) {
        let mut p = body.get::<AnimationParams>().cloned().unwrap_or_default();
        p.set("clutch", 0.0);
        p.set("dying", 1.0);
        body.insert(p);
    } else {
        body.insert(Ragdoll { weight: 1.0 });
    }
}

/// The fallen stay down: after a load (their record gave them a day again) and whatever
/// else stands them up.
pub fn keep_fallen_down(world: &mut World) {
    let mut q = world.query::<(
        Entity,
        &Fallen,
        Option<&Ragdoll>,
        Option<&AnimationParams>,
        Has<Resident>,
        Has<Talk>,
        Has<crate::frisk::OnBack>,
    )>();
    let up: Vec<(Entity, String)> = q
        .iter(world)
        .filter(|(_, f, r, p, day, talk, on_back)| {
            // Laid on its back to be searched or stripped (frisk.rs): down, its pose the
            // animation's.
            let down = if *on_back {
                true
            } else if played(&f.cause) {
                p.is_some_and(|p| p.get("dying") >= 1.0)
            } else {
                r.is_some_and(|r| r.weight >= 1.0)
            };
            *day || *talk || !down
        })
        .map(|(e, f, ..)| (e, f.cause.clone()))
        .collect();
    for (e, cause) in up {
        lay_down(world, e, &cause);
    }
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
                let def = def_of(world, id)?;
                let e = spawn(world, &def, point(&args, "at"))?;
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
    )
    .register_api(
        "rpg.spawn_person",
        "Brings someone in from the person records: {person: id, name, at: [x, y, z]} -> \
         {entity}. `name` (default the record's) makes another body of the same record (two \
         grey coats from seal_warden); asking again for the same person and name gives the one \
         already there. Without `at`, their own spot.",
        r#"{"person": "kit_fenn", "name": "Kit Fenn", "at": [71.5, 2.5, 65.0]}"#,
        |world, args: Value| {
            let id = args
                .get("person")
                .and_then(Value::as_str)
                .ok_or("person: a person record id")?;
            let def = def_of(world, id)?;
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .filter(|n| !n.is_empty())
                .unwrap_or(&def.name)
                .to_string();
            if let Some(e) = body_named(world, id, &name) {
                return Ok(json!({"entity": e.to_bits(), "already": true}));
            }
            let e = spawn_as(world, &def, Some(&name), point(&args, "at"))?;
            Ok(json!({"entity": e.to_bits(), "save_id": body_id(&def, Some(&name))}))
        },
    )
    .register_api(
        "rpg.kill",
        "Kills someone for the story: {who: name or person id, cause}. A story death (cause \
         \"story\", the default) or a slow wound (\"bolt\", \"wound\") sits them down slumped \
         for their last breaths; any other cause leaves them limp where they stand. They keep \
         no day and say nothing, a Died goes out (the quests hear a kill), and saves keep them \
         dead.",
        r#"{"who": "Kit Fenn", "cause": "bolt"}"#,
        |world, args: Value| {
            let who = args
                .get("who")
                .and_then(Value::as_str)
                .ok_or("who: a name or person id")?;
            let cause = args.get("cause").and_then(Value::as_str).unwrap_or("story");
            let e = crate::flow::find_person(world, who)
                .ok_or_else(|| format!("there is no {who} to kill"))?;
            let killed = kill(world, e, cause);
            Ok(json!({"entity": e.to_bits(), "already": !killed}))
        },
    )
    .register_api(
        "game.side",
        "Puts people on a side, which decides who fights whom on sight: who (a name, a name \
         ending in * for everyone whose name starts so, a person id, or an entity id), side: \
         \"player\" (yours: they never turn on you, and your foes are theirs), \"enemy\", \
         \"rival\", a number, or \"none\" (nobody fights them on sight, nor they anyone). You \
         are on \"player\". Spawn someone who talks before a fight (wardens at a trough, a \
         chief who gives up) as \"none\", and turn them when the talking stops. Returns {who: \
         [ids], side}.",
        r#"{"who": "Grey coat*", "side": "rival"}"#,
        |world, args: Value| {
            let side = match args.get("side") {
                Some(Value::Number(n)) => Some(Faction(n.as_u64().unwrap_or(0) as u32)),
                Some(Value::String(s)) => match s.as_str() {
                    "player" => Some(Faction::PLAYER),
                    "enemy" => Some(Faction::ENEMY),
                    "rival" => Some(Faction::RIVAL),
                    "none" => None,
                    other => return Err(format!("no side {other:?}")),
                },
                _ => return Err("side: player, enemy, rival, a number or none".into()),
            };
            let who = sided(world, args.get("who").ok_or("who: a name, name*, or id")?)?;
            for &e in &who {
                match side {
                    Some(f) => world.entity_mut(e).insert(f),
                    None => world.entity_mut(e).remove::<Faction>(),
                };
            }
            let ids: Vec<u64> = who.iter().map(|e| e.to_bits()).collect();
            Ok(json!({"who": ids, "side": args["side"]}))
        },
    );
    app.add_systems(Update, (keep_fallen_down, rank_detail, struck_fight_back));
}

/// Someone armed and on no side whom the hero strikes turns on him: a warden walking with
/// him, a chief who gave up, a guard. They take the rival side, which fights the player's.
pub fn struck_fight_back(
    world: &mut World,
    mut hits: Local<bevy_ecs::message::MessageCursor<engine::world::DamageEvent>>,
) {
    let struck: Vec<(Entity, Option<Entity>)> = world
        .get_resource::<bevy_ecs::message::Messages<engine::world::DamageEvent>>()
        .map(|m| hits.read(m).map(|d| (d.target, d.source)).collect())
        .unwrap_or_default();
    if struck.is_empty() {
        return;
    }
    let Some(h) = crate::flow::hero(world) else {
        return;
    };
    for (e, by) in struck {
        if by == Some(h)
            && world.get_entity(e).is_ok()
            && world.get::<Faction>(e).is_none()
            && world.get::<engine_npc::NpcWeapon>(e).is_some()
            && world.get::<Fallen>(e).is_none()
        {
            world.entity_mut(e).insert(Faction::RIVAL);
        }
    }
}

/// The people `who` names for [`game.side`]: an id, a name, a person id, or `name*` for all
/// whose name starts so.
fn sided(world: &mut World, who: &Value) -> Result<Vec<Entity>, String> {
    if let Some(prefix) = who.as_str().and_then(|s| s.strip_suffix('*')) {
        let mut q = world.query::<(Entity, &Name)>();
        let all: Vec<Entity> = q
            .iter(world)
            .filter(|(_, n)| n.as_str().starts_with(prefix))
            .map(|(e, _)| e)
            .collect();
        return if all.is_empty() {
            Err(format!("nobody's name starts with {prefix:?}"))
        } else {
            Ok(all)
        };
    }
    if let Some(name) = who.as_str()
        && let Some(e) = crate::flow::find_person(world, name)
    {
        return Ok(vec![e]);
    }
    engine::core::registry::resolve_entity(world, who).map(|e| vec![e])
}

/// How near the camera (m) someone comes into close-up and leaves it, and how many at most;
/// the same for mid detail. Everyone else is drawn as a crowd. The NPC module ranks its
/// fighters so (a close-up person holds about 156 MB, mid 62, a crowd's 7).
const CLOSE_UP: (f64, f64, usize) = (5.0, 6.5, 2);
const MID: (f64, f64, usize) = (20.0, 25.0, 8);
/// How often the detail is ranked again, s (a change rebuilds the body in the background).
const RANK_EVERY: f64 = 0.5;

/// The details `people` (distance from the camera, the detail each has now) are built at:
/// nearest first, the nearest [`CLOSE_UP`] few in close-up, the next [`MID`] at mid detail,
/// the rest as a crowd. Whoever has a detail keeps it a little farther out than it is given,
/// so two people about as far don't trade it on every ranking.
pub fn details(people: &[(f64, CharacterQuality)]) -> Vec<CharacterQuality> {
    let mut order: Vec<usize> = (0..people.len()).collect();
    let mut out = vec![CharacterQuality::Crowd; people.len()];
    for (tier, (near, keep, most)) in [
        (CharacterQuality::CloseUp, CLOSE_UP),
        (CharacterQuality::Mid, MID),
    ] {
        let holds = |q: CharacterQuality| match tier {
            CharacterQuality::CloseUp => q == CharacterQuality::CloseUp,
            _ => q != CharacterQuality::Crowd,
        };
        let key = |i: usize| {
            let (d, q) = people[i];
            if holds(q) { d - (keep - near) } else { d }
        };
        order.sort_by(|&a, &b| key(a).total_cmp(&key(b)));
        let mut taken = 0;
        order.retain(|&i| {
            let (d, q) = people[i];
            let reach = if holds(q) { keep } else { near };
            if taken < most && d < reach {
                taken += 1;
                out[i] = tier;
                false
            } else {
                true
            }
        });
    }
    out
}

/// Rebuilds a change of detail may have running at once. Each holds a whole build in memory
/// until it lands, and a wait or a cut can bring the camera past a dozen people in one step:
/// all of them rebuilt together would spike memory (the cloud machine ran out at the smithy).
pub const REBUILDS_AT_ONCE: usize = 2;

/// Is a person drawn at the detail it is asked for (built, at that quality's options)?
pub fn at_detail(q: CharacterQuality, built: Option<&BuiltCharacter>) -> bool {
    let want = CharacterBuild::for_quality(q).options();
    built.is_some_and(|b| {
        b.options
            == BuildOptions {
                severed: b.options.severed,
                ..want
            }
    })
}

/// Everyone drawn at the detail they are asked for, no rebuild running (the tour waits for
/// it before a shot).
pub fn details_settled(world: &mut World) -> bool {
    let mut q = world.query_filtered::<(&CharacterQuality, Option<&BuiltCharacter>), (
        With<Person>,
        Without<Fallen>,
    )>();
    q.iter(world).all(|(q, b)| at_detail(*q, b))
}

/// The Valley's people are drawn at the detail their distance from the camera earns
/// ([`details`]), every [`RANK_EVERY`] s: the nearest changes first, at most
/// [`REBUILDS_AT_ONCE`] rebuilding at a time.
#[allow(clippy::type_complexity)]
pub fn rank_detail(
    time: Res<Time>,
    cameras: Query<(&Transform, &Camera)>,
    mut people: Query<
        (&Transform, &mut CharacterQuality, Option<&BuiltCharacter>),
        (With<Person>, Without<Fallen>),
    >,
    mut next: Local<f64>,
) {
    let now = time.elapsed_secs_f64();
    if now < *next {
        return;
    }
    *next = now + RANK_EVERY;
    let Some(eye) = cameras
        .iter()
        .find(|(_, c)| c.active)
        .map(|(t, _)| t.translation)
    else {
        return;
    };
    let now: Vec<(f64, CharacterQuality)> = people
        .iter()
        .map(|(t, q, _)| (t.translation.distance(eye), *q))
        .collect();
    let busy = people
        .iter()
        .filter(|(_, q, b)| !at_detail(**q, *b))
        .count();
    let want = details(&now);
    let mut change: Vec<usize> = (0..now.len()).filter(|&i| now[i].1 != want[i]).collect();
    change.sort_by(|&a, &b| now[a].0.total_cmp(&now[b].0));
    change.truncate(REBUILDS_AT_ONCE.saturating_sub(busy));
    for (i, (_, mut q, _)) in people.iter_mut().enumerate() {
        if change.contains(&i) {
            *q = want[i];
        }
    }
}

/// The record `id`: from the loaded people, else read now.
fn def_of(world: &mut World, id: &str) -> Result<PersonDef, String> {
    if let Some(d) = world.get_resource::<People>().and_then(|p| p.0.get(id)) {
        return Ok(d.clone());
    }
    let people = records(world);
    let def = people.0.get(id).cloned();
    if world
        .get_resource::<People>()
        .is_none_or(|p| p.0.is_empty())
    {
        world.insert_resource(people);
    }
    def.ok_or_else(|| format!("no person '{id}'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_child_is_small_and_strides_short() {
        assert!(child_height(15.0).is_none());
        let nine = child_height(9.0).unwrap();
        assert!((1.25..1.45).contains(&nine), "{nine}");
        let m = child_motor(NpcMotor::default(), 1.3);
        assert!((m.height - 1.3).abs() < 1e-6);
        let pace = m.walk_speed / NpcMotor::default().walk_speed;
        assert!((0.82..0.88).contains(&pace), "{pace}");
    }

    fn base() -> People {
        let file: Value = serde_json::from_str(BASE).unwrap();
        let mut out = BTreeMap::new();
        for v in file["records"].as_array().unwrap() {
            let p: PersonDef = serde_json::from_value(v.clone()).unwrap();
            out.insert(p.id.clone(), p);
        }
        People(out)
    }

    /// The nearest two are in close-up, the next eight at mid detail, the rest a crowd; one
    /// who has a detail keeps it a little past where another would get it.
    #[test]
    fn the_nearest_are_drawn_finest() {
        use CharacterQuality::{CloseUp, Crowd, Mid};
        let far: Vec<(f64, CharacterQuality)> = (0..14).map(|k| (1.0 + k as f64, Crowd)).collect();
        let d = details(&far);
        assert_eq!(&d[..2], &[CloseUp, CloseUp]);
        assert!(d[2..10].iter().all(|q| *q == Mid), "{d:?}");
        assert!(d[10..].iter().all(|q| *q == Mid || *q == Crowd));
        assert_eq!(d.iter().filter(|q| **q == Mid).count(), 8);
        // At 5.5 m: a newcomer stays mid, one already in close-up keeps it.
        assert_eq!(details(&[(5.5, Mid)]), vec![Mid]);
        assert_eq!(details(&[(5.5, CloseUp)]), vec![CloseUp]);
        assert_eq!(details(&[(40.0, Mid)]), vec![Crowd]);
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

    /// Who beats you down and hands you to the cell: the guards and the watch, nobody else.
    #[test]
    fn the_law_is_the_guards_and_the_watch() {
        let people = base();
        let law: Vec<&str> = people
            .0
            .values()
            .filter(|p| is_the_law(p))
            .map(|p| p.id.as_str())
            .collect();
        assert!(law.contains(&"hob"), "{law:?}");
        assert!(!law.contains(&"ostrow"), "{law:?}");
        assert!(
            people
                .0
                .values()
                .filter(|p| p.role.contains("watch"))
                .all(|p| law.contains(&p.id.as_str())),
            "{law:?}"
        );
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
        assert!(records.problems.is_empty(), "{:?}", records.problems);
        let unknown = engine_rpg::foes::unknown_kinds(
            &records,
            people.0.values().filter_map(|p| p.foe.as_deref()),
        );
        assert!(unknown.is_empty(), "no such foes: {unknown:?}");
        assert_eq!(people.0["old_sorrel"].foe.as_deref(), Some("old_sorrel"));
    }

    /// The innkeeper and the caravan master sell (their stock rolled from real lists), and the
    /// arena's trainer teaches real skills.
    #[test]
    fn the_valley_has_traders_and_a_trainer() {
        let people = base();
        let records = RpgRecords::base();
        for id in [
            "innkeeper",
            "imke_dunmore",
            "ostrow",
            "arena_trainer",
            // The West End's smith, baker, clothier, greengrocer, healer and coppersmith, and
            // Halfbell's smith.
            "garr",
            "ama",
            "merrit",
            "hild",
            "una",
            "corwen",
            "bertil",
        ] {
            let m = people.0[id].merchant.as_ref().expect(id);
            let list = m.restock.as_deref().expect(id);
            let stock = engine_rpg::loot::roll(&records, list, 1, people.0[id].seed());
            assert!(stock.len() >= 4, "{id}: {stock:?}");
            for (item, _) in &stock {
                assert!(records.items.contains_key(item), "{id} sells {item}");
            }
        }
        // The Valley hand's kit sells in the Valley, before the Bell Road (to someone who is
        // there from the start, not brought in by the story).
        let valley: Vec<&PersonDef> = people
            .0
            .values()
            .filter(|p| p.spawn != "story" && p.merchant.is_some())
            .collect();
        for k in &records.origins["valley_hand"].kit {
            let cat = &records.items[&k.item].category;
            assert!(
                valley.iter().any(|p| {
                    let m = p.merchant.as_ref().unwrap();
                    m.buys.is_empty() || m.buys.contains(cat)
                }),
                "nobody in the Valley buys {} ({cat})",
                k.item
            );
        }
        let t = people.0["arena_trainer"].trainer.as_ref().unwrap();
        assert_eq!(t.rank, 2);
        for p in people.0.values() {
            if let Some(t) = &p.trainer {
                for s in &t.skills {
                    assert!(records.skills.contains_key(s), "{} teaches {s}", p.id);
                }
            }
        }
        // The smith, the healer and the watch teach their crafts in the West End.
        for (id, skill) in [("garr", "smithing"), ("una", "alchemy"), ("harl", "spears")] {
            let t = people.0[id].trainer.as_ref().expect(id);
            assert!(t.skills.iter().any(|s| s == skill), "{id}: {:?}", t.skills);
        }
    }

    /// Every person a quest brings in (`"person": "<id>"` in a spawn step) has a record, with
    /// the talk tag the quest's lines go to.
    #[test]
    fn the_quests_find_everyone_they_bring_in() {
        let people = base();
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/rpg/scripts/quests"
        );
        let mut asked = 0;
        for f in std::fs::read_dir(dir).unwrap() {
            let text = std::fs::read_to_string(f.unwrap().path()).unwrap();
            for part in text.split("\"person\":").skip(1) {
                let id = part.split('"').nth(1).unwrap_or_default();
                assert!(people.0.contains_key(id), "a quest brings in '{id}'");
                asked += 1;
            }
        }
        assert!(asked >= 8, "{asked}");
        for (id, tag) in [
            ("innkeeper", "innkeeper"),
            ("shepherd", "shepherd"),
            ("fisherman", "fisherman"),
            ("arena_trainer", "trainer"),
            ("seal_warden", "warden"),
            ("imke_dunmore", "caravan_master"),
            ("old_sorrel", "bandit_chief"),
            ("ostrow", "farmer"),
        ] {
            assert_eq!(people.0[id].talk, tag, "{id}");
        }
    }

    #[test]
    fn townsfolk_without_hours_live_by_their_trade() {
        let weaver = PersonDef {
            id: "brook_weaver".into(),
            role: "weaver".into(),
            home: "brook.weaver".into(),
            work: "brook.loom".into(),
            ..Default::default()
        };
        let r = resident_of(&weaver, "npc.brook_weaver").expect("a day from the trade");
        assert_eq!(r.home, "brook.weaver");
        assert!(!r.schedule.blocks.is_empty(), "{:?}", r.schedule);
        // A record's own hours win; a traveller with no home or work keeps no day.
        let ostrow = &base().0["ostrow"];
        let own = resident_of(ostrow, "npc.ostrow").expect("his day");
        assert_eq!(Some(&own.schedule), ostrow.day.as_ref());
        let walker = PersonDef {
            id: "walker".into(),
            ..Default::default()
        };
        assert!(resident_of(&walker, "npc.walker").is_none());
    }

    #[test]
    fn people_stand_in_rooms_no_code_builds() {
        use engine::world::interior::{Room, RoomBox};
        let mut world = World::new();
        world.spawn((
            Room {
                name: "brook.weaver".into(),
                boxes: vec![RoomBox {
                    center: Vec3::new(1.0, 1.5, 0.0),
                    half_extents: Vec3::new(2.0, 1.5, 2.0),
                }],
                ..Default::default()
            },
            GlobalTransform::from(Transform::from_xyz(100.0, 4.0, 50.0)),
        ));
        let at = room_floor(&mut world, "brook.weaver").expect("the room");
        assert!(at.distance(DVec3::new(101.0, 4.0, 50.0)) < 1e-6, "{at}");
        assert!(room_floor(&mut world, "brook.miller").is_none());
    }
}
