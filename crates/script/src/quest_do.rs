//! What a quest's stages do as they start: the `"do"` list of a stage in a `.quest` file
//! (scripting-research.md §32). Skyrim runs a Papyrus fragment when a stage is set
//! (`Alias_Courier.GetRef().Enable()`, `SetStage`, `StartScene`); here the same steps are
//! data, so a writer changes who comes in and what burns without touching code, the planner
//! can see them, and a save keeps what they put in the world.
//!
//! ```json
//! "do": [
//!   {"spawn": "Kit Fenn", "at": "tavern.common", "person": "kit_fenn", "tags": ["courier"]},
//!   {"spawn": "Sheepfold wolf", "count": 3, "at": "sheepfold", "api": "npc.spawn_animal",
//!    "args": {"species": "wolf", "herd": 7}},
//!   {"script": "actors/coal_store_door", "on": "Coal store door"},
//!   {"scene": "dialogue/valley/courier", "node": "Dying", "owner": "Kit Fenn"},
//!   {"api": "fire.ignite", "args": {"at": "tavern", "radius": 6}, "stand_in": "The tavern burns."},
//!   {"give": "kits_case"},
//!   {"wait_until": 21},
//!   {"remove": "Grey coat*"},
//!   {"start": "the_bell_road"}
//! ]
//! ```
//!
//! * `spawn` brings someone in by name, unless someone of that name is there already: by
//!   `api` (`npc.spawn`, `npc.spawn_animal`) with `args`, else by the game's people records
//!   (`rpg.spawn_person {person, name, at}`) when the game has them, else as a stand-in (a
//!   named point the quests and conversations can use). `count` brings "Name 1".."Name n".
//!   `tags` and `talk` (a .yarn file) make them someone to talk to, `script` gives them one.
//!   `unless_tag` skips it while someone with that Talk tag is about (a stand-in innkeeper
//!   until the game has its own).
//! * `script` puts a script on a prop of that name (`on`) once it is there.
//! * What `spawn` and `script` put in the world is *standing*: kept in the story's save,
//!   brought back after a load (or when the prop streams in) unless they died, and taken
//!   out when the quest is reset or a stage `remove`s them.
//! * `api` calls any registered API. In `args`, `"@role"` is what filled the quest's role,
//!   and a place, a role or a name given as `at`, `position`, `to`, `move`, `hold`, `near`
//!   or `face` becomes where it is (`[x, y, z]`). When the API isn't in this game, `stand_in`
//!   (or a line saying what was missed) goes to the log, and the quest goes on.
//! * `scene` starts a scene: a conversation said in the world (see `dialogue.scene`).
//! * `give` (`count`) gives the player an item (`rpg.give`).
//! * `reward` pays as a quest's `rewards` are paid (xp, chits, items, deeds, standing, guild
//!   ranks, a pardon: [`crate::standing`]); the quest's own are paid this way as it ends.
//! * `wait_until` passes game time to the next time it is that hour.
//! * `move` puts someone (or `"player"`) at a place, `event` sends a story event, `start`
//!   starts a quest.
//! * `errand` gives people one of NPC AI's errands (go to, ask, search, follow) for as long
//!   as the quest is in the stage ([`crate::quest_errands`]).
//! * `after` (seconds) on any step: it waits that long, and is dropped if the quest has left
//!   the stage by then (saved with the story).
//! * `leave` walks people off and takes them out once the player can't see them; `remove`
//!   with `unseen` takes them out where they stand once unseen; `watch` says `spotted` when one
//!   of them sees the player ([`crate::quest_sight`]).
//!
//! The planner (`story.play`) does the steps that change who is where (spawn, remove,
//! script, move, start) and skips the rest.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;
use engine_core::math::DVec3;
use engine_core::prelude::{Name, Transform};
use engine_core::registry::{ApiRegistry, call_api};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::quest_world::{StoryEvent, StoryWorld, glob, place_center, player, pos_of, push_event};
use crate::story::{QuestBook, named};

/// Someone or something a quest brought in (`spawn`), or a prop it put a script on: which
/// quest wants it.
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct QuestSpawned {
    pub quest: String,
    /// It was there before; the quest only gave it a script (it isn't taken out).
    pub prop: bool,
}

/// What a stage put in the world that a load must put back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Standing {
    pub quest: String,
    pub stage: String,
    /// The entity's name.
    pub name: String,
    /// The step, with its place resolved to where it was first done.
    pub action: Json,
}

/// A stage's step waiting its `after` seconds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Delayed {
    pub quest: String,
    pub stage: String,
    pub action: Json,
    /// Seconds still to wait.
    pub left: f64,
}

/// Steps whose `after` has passed are done, if their quest is still in the stage; those of a
/// stage the quest has left are dropped.
pub(crate) fn step_delayed(world: &mut World) {
    let dt = world
        .get_resource::<engine_core::prelude::Time>()
        .map(|t| t.delta_secs_f64())
        .unwrap_or(0.0)
        .clamp(0.0, 0.5);
    let mut list = match world.get_resource::<StoryWorld>() {
        Some(sw) if !sw.delayed.is_empty() => sw.delayed.clone(),
        _ => return,
    };
    let mut due = Vec::new();
    {
        let book = world.get_resource::<QuestBook>();
        list.retain_mut(|d| {
            let in_stage = book
                .and_then(|b| b.runs.get(&d.quest))
                .is_some_and(|r| r.active.contains(&d.stage));
            if !in_stage {
                return false;
            }
            d.left -= dt;
            if d.left <= 0.0 {
                due.push(d.clone());
                return false;
            }
            true
        });
    }
    if let Some(mut sw) = world.get_resource_mut::<StoryWorld>() {
        sw.delayed = list;
        if !due.is_empty() {
            sw.version += 1;
        }
    }
    for d in due {
        if let Err(e) = act(world, &d.quest, &d.stage, &d.action, false) {
            let line = format!("{}, stage {}: {e}", d.quest, d.stage);
            engine_core::log::warn!("{line}");
            note(world, line);
        }
    }
}

/// The last steps done and what was missed (for the console, the editor and tests).
#[derive(Resource, Debug, Default)]
pub struct StageLog {
    pub lines: VecDeque<String>,
    pub version: u64,
}

const LOG_LEN: usize = 80;

/// A line for the stage log (and the engine's log).
pub(crate) fn note_line(world: &mut World, line: String) {
    note(world, line);
}

fn note(world: &mut World, line: String) {
    engine_core::log::info!("{line}");
    let mut log = world.get_resource_or_insert_with(StageLog::default);
    log.lines.push_back(line);
    while log.lines.len() > LOG_LEN {
        log.lines.pop_front();
    }
    log.version += 1;
}

fn has_api(world: &World, name: &str) -> bool {
    world
        .get_resource::<ApiRegistry>()
        .is_some_and(|r| r.get(name).is_some())
}

/// The keys whose names become positions in `args`.
const WHERE_KEYS: [&str; 8] = [
    "at", "position", "to", "move", "hold", "near", "face", "from",
];

/// What filled `quest`'s role `r` (an entity's name, a place's id).
fn role(world: &World, quest: &str, r: &str) -> Option<String> {
    let book = world.get_resource::<QuestBook>()?;
    Some(book.runs.get(quest)?.roles.get(r)?.name.clone())
}

/// A name as written in a stage: `"@role"` becomes what filled it.
pub fn resolve_name(world: &World, quest: &str, s: &str) -> String {
    match s.strip_prefix('@') {
        Some(r) => role(world, quest, r).unwrap_or_else(|| s.to_string()),
        None => s.to_string(),
    }
}

/// Where a name is: a role's filling, the player (`"player"`), an entity, a place (from the
/// place files, else a room of that name), or `[x, y, z]`.
pub fn where_of(world: &mut World, quest: &str, v: &Json) -> Option<DVec3> {
    match v {
        Json::Array(a) => {
            let n: Vec<f64> = a.iter().filter_map(Json::as_f64).collect();
            (n.len() == 3).then(|| DVec3::new(n[0], n[1], n[2]))
        }
        Json::String(s) => {
            let name = resolve_name(world, quest, s);
            if name.eq_ignore_ascii_case("player") {
                return player(world).and_then(|p| pos_of(world, p));
            }
            if let Some(e) = named(world, &name) {
                return pos_of(world, e);
            }
            if let Some(p) = world
                .get_resource::<StoryWorld>()
                .and_then(|w| w.place(&name).cloned())
            {
                return place_center(world, &p);
            }
            room_center(world, &name)
        }
        _ => None,
    }
}

/// The middle of the room of that name (engine_world's interiors), at its floor.
pub fn room_center(world: &World, name: &str) -> Option<DVec3> {
    let room = world.get_resource::<engine_world::Indoors>()?.room(name)?;
    let b = room.boxes.first()?;
    let floor = b.center - engine_core::math::Vec3::Y * b.half_extents.y;
    Some(room.to_local.inverse().transform_point3(floor.as_dvec3()))
}

/// `args` with roles put in and the places of [`WHERE_KEYS`] as positions.
pub fn substitute(world: &mut World, quest: &str, v: &Json, key: &str) -> Json {
    match v {
        Json::Object(o) => Json::Object(
            o.iter()
                .map(|(k, x)| (k.clone(), substitute(world, quest, x, k)))
                .collect(),
        ),
        Json::Array(a) if !WHERE_KEYS.contains(&key) => {
            Json::Array(a.iter().map(|x| substitute(world, quest, x, "")).collect())
        }
        Json::String(s) if WHERE_KEYS.contains(&key) => match where_of(world, quest, v) {
            Some(p) => json!([p.x, p.y, p.z]),
            None => json!(resolve_name(world, quest, s)),
        },
        Json::String(s) if s.starts_with('@') => json!(resolve_name(world, quest, s)),
        other => other.clone(),
    }
}

/// Does the stages' steps waiting (those `QuestBook` queued as stages started). `planning`:
/// only those that change who is where.
pub(crate) fn run_actions(world: &mut World, planning: bool) {
    for _ in 0..8 {
        let list = match world.get_resource_mut::<QuestBook>() {
            Some(mut b) if !b.actions.is_empty() => std::mem::take(&mut b.actions),
            _ => break,
        };
        for (quest, stage, actions) in list {
            for a in &actions {
                // `after`: the step waits that many seconds, and is dropped if the quest has
                // left the stage by then (the planner doesn't wait).
                if !planning
                    && let Some(secs) = a.get("after").and_then(Json::as_f64)
                    && secs > 0.0
                {
                    let mut step = a.clone();
                    if let Some(o) = step.as_object_mut() {
                        o.remove("after");
                    }
                    let mut sw = world.get_resource_or_insert_with(StoryWorld::default);
                    sw.delayed.push(Delayed {
                        quest: quest.clone(),
                        stage: stage.clone(),
                        action: step,
                        left: secs,
                    });
                    sw.version += 1;
                    continue;
                }
                // A role nothing fitted at the start may fit now (an earlier step spawned it).
                if a.to_string().contains("\"@") {
                    crate::quest_world::fill_late(world, &quest);
                }
                let spawned = a.get("spawn").is_some();
                let done = act(world, &quest, &stage, a, planning);
                if spawned {
                    crate::quest_world::fill_late(world, &quest);
                }
                if let Err(e) = done {
                    let line = format!("{quest}, stage {stage}: {e}");
                    engine_core::log::warn!("{line}");
                    note(world, line);
                }
            }
        }
    }
}

fn s<'a>(a: &'a Json, k: &str) -> Option<&'a str> {
    a.get(k).and_then(Json::as_str)
}

/// One step of a stage.
fn act(
    world: &mut World,
    quest: &str,
    stage: &str,
    a: &Json,
    planning: bool,
) -> Result<(), String> {
    if let Some(name) = s(a, "spawn") {
        let count = a.get("count").and_then(Json::as_u64).unwrap_or(1).max(1);
        let base = where_of(world, quest, a.get("at").unwrap_or(&Json::Null)).ok_or_else(|| {
            format!(
                "spawn {name}: there is no place {}",
                a.get("at").unwrap_or(&Json::Null)
            )
        })?;
        for i in 0..count {
            let who = if count > 1 {
                format!("{name} {}", i + 1)
            } else {
                name.to_string()
            };
            // Spread a group round the place (a ring 1.6 m out), the first at its middle.
            let off = if count > 1 {
                let t = i as f64 / count as f64 * std::f64::consts::TAU;
                DVec3::new(t.cos(), 0.0, t.sin()) * 1.6
            } else {
                DVec3::ZERO
            };
            let mut step = a.clone();
            step["spawn"] = json!(who);
            step["at"] = json!([base.x + off.x, base.y, base.z + off.z]);
            step.as_object_mut().map(|o| o.remove("count"));
            remember(world, quest, stage, &who, &step);
            spawn(world, quest, &step)?;
        }
        return Ok(());
    }
    if let Some(path) = s(a, "script") {
        let on =
            s(a, "on").ok_or_else(|| format!("script {path}: name the prop it goes \"on\""))?;
        let on = resolve_name(world, quest, on);
        let mut step = a.clone();
        step["on"] = json!(on);
        remember(world, quest, stage, &on, &step);
        attach(world, quest, &step);
        return Ok(());
    }
    if let Some(who) = s(a, "leave") {
        let line = crate::quest_sight::leave(world, quest, a, who, planning)?;
        if !planning {
            note(world, format!("{quest}, stage {stage}: {line}"));
        }
        return Ok(());
    }
    if let Some(v) = a.get("remove") {
        let names: Vec<String> = match v {
            Json::Array(l) => l
                .iter()
                .filter_map(Json::as_str)
                .map(str::to_string)
                .collect(),
            Json::String(n) => vec![n.clone()],
            _ => return Err("remove: a name or a list of names".into()),
        };
        // `unseen`: they go once the player isn't looking (a leave on the spot).
        let unseen = a.get("unseen").and_then(Json::as_bool) == Some(true);
        for n in names {
            let n = resolve_name(world, quest, &n);
            if unseen {
                let mut step = a.clone();
                if let Some(o) = step.as_object_mut() {
                    o.remove("to");
                }
                let line = crate::quest_sight::leave(world, quest, &step, &n, planning)?;
                if !planning {
                    note(world, format!("{quest}, stage {stage}: {line}"));
                }
            } else {
                remove(world, &n);
            }
        }
        return Ok(());
    }
    if let Some(who) = s(a, "move") {
        let to = where_of(world, quest, a.get("to").unwrap_or(&Json::Null)).ok_or_else(|| {
            format!(
                "move {who}: there is no place {}",
                a.get("to").unwrap_or(&Json::Null)
            )
        })?;
        let who = resolve_name(world, quest, who);
        let e = if who.eq_ignore_ascii_case("player") {
            player(world)
        } else {
            named(world, &who)
        }
        .ok_or_else(|| format!("move: there is no {who}"))?;
        // To someone: beside their feet (their position may be their body's middle).
        let to = match a.get("to") {
            Some(Json::String(n)) => {
                let n = resolve_name(world, quest, n);
                let there = if n.eq_ignore_ascii_case("player") {
                    player(world)
                } else {
                    named(world, &n)
                };
                there
                    .and_then(|x| crate::quest_world::feet_of(world, x))
                    .unwrap_or(to)
            }
            _ => to,
        };
        crate::quest_world::put_feet(world, e, to);
        return Ok(());
    }
    if let Some(id) = s(a, "start") {
        return crate::story::start_quest(world, id, None);
    }
    if planning {
        return Ok(());
    }
    if let Some(r) = a.get("reward") {
        // What a quest pays (standing.rs): as it ends, or a stage's own step.
        let paid = crate::standing::pay_and_keep(world, quest, r);
        note(
            world,
            format!(
                "{quest}, stage {stage}: paid {}",
                if paid.is_empty() {
                    "nothing".to_string()
                } else {
                    paid.join(", ")
                }
            ),
        );
        return Ok(());
    }
    if let Some(ev) = a.get("event") {
        let ev = substitute(world, quest, ev, "");
        push_event(world, StoryEvent::from_json(&ev)?);
        return Ok(());
    }
    if let Some(h) = a.get("wait_until").and_then(Json::as_f64) {
        let now = crate::quest_world::game_hours(world);
        let wait = (h - now.rem_euclid(24.0)).rem_euclid(24.0);
        if wait > 1e-6 {
            crate::quest_world::wait_hours(world, wait);
        }
        return Ok(());
    }
    if a.get("errand").is_some() {
        return crate::quest_errands::give(world, quest, stage, a);
    }
    if a.get("watch").is_some() {
        let line = crate::quest_sight::watch(world, quest, stage, a)?;
        note(world, format!("{quest}, stage {stage}: {line}"));
        return Ok(());
    }
    if let Some(item) = s(a, "give") {
        let count = a.get("count").and_then(Json::as_u64).unwrap_or(1);
        return call_or_stand_in(
            world,
            quest,
            stage,
            "rpg.give",
            json!({ "item": item, "count": count }),
            a,
        );
    }
    if let Some(name) = s(a, "api") {
        let args = substitute(world, quest, a.get("args").unwrap_or(&json!({})), "");
        return call_or_stand_in(world, quest, stage, name, args, a);
    }
    if let Some(path) = s(a, "scene") {
        let mut opts = a.clone();
        if let Some(o) = opts.as_object_mut() {
            o.remove("scene");
        }
        let opts = substitute(world, quest, &opts, "");
        start_scene(world, path, &opts)?;
        note(
            world,
            format!("{quest}, stage {stage}: scene {path} starts"),
        );
        return Ok(());
    }
    Err(format!("a step it doesn't know: {a}"))
}

fn call_or_stand_in(
    world: &mut World,
    quest: &str,
    stage: &str,
    name: &str,
    args: Json,
    step: &Json,
) -> Result<(), String> {
    if !has_api(world, name) {
        let what = s(step, "stand_in")
            .map(str::to_string)
            .unwrap_or_else(|| format!("{name} {args} would run here"));
        note(
            world,
            format!("{quest}, stage {stage}: {name} isn't in this game (stand-in: {what})"),
        );
        return Ok(());
    }
    call_api(world, name, args).map_err(|e| format!("{name}: {e}"))?;
    note(world, format!("{quest}, stage {stage}: {name}"));
    Ok(())
}

/// Keeps a standing step (replacing one for the same name).
fn remember(world: &mut World, quest: &str, stage: &str, name: &str, step: &Json) {
    let mut sw = world.get_resource_or_insert_with(StoryWorld::default);
    sw.standing.retain(|x| x.name != name);
    sw.standing.push(Standing {
        quest: quest.to_string(),
        stage: stage.to_string(),
        name: name.to_string(),
        action: step.clone(),
    });
    sw.version += 1;
}

fn entity_from(out: &Json) -> Option<Entity> {
    ["entity", "id"]
        .iter()
        .find_map(|k| out.get(*k).and_then(Json::as_u64))
        .and_then(Entity::try_from_bits)
}

/// Brings in the one `step` names (its `at` already a position), unless they are there.
fn spawn(world: &mut World, quest: &str, step: &Json) -> Result<(), String> {
    let name = s(step, "spawn").unwrap_or_default().to_string();
    if let Some(e) = named(world, &name) {
        // Someone the game has already: only made someone to talk to, when asked and not yet.
        talker(world, e, step);
        return Ok(());
    }
    if world
        .get_resource::<StoryWorld>()
        .is_some_and(|w| w.dead.contains(&name))
    {
        return Ok(());
    }
    // A stand-in for someone the game may have already (`"unless_tag": "innkeeper"`).
    if let Some(tag) = s(step, "unless_tag") {
        let there = world
            .query::<&crate::quest_world::Talk>()
            .iter(world)
            .any(|t| t.tags.iter().any(|x| x == tag));
        if there {
            return Ok(());
        }
    }
    let at = where_of(world, quest, step.get("at").unwrap_or(&Json::Null)).unwrap_or_default();
    let pos = json!([at.x, at.y, at.z]);
    let mut how = "a stand-in";
    let mut entity = None;
    if let Some(api) = s(step, "api") {
        if has_api(world, api) {
            let mut args = substitute(world, quest, step.get("args").unwrap_or(&json!({})), "");
            if !args.is_object() {
                args = json!({});
            }
            args["name"] = json!(name);
            if args.get("position").is_none() {
                args["position"] = pos.clone();
            }
            let out =
                call_api(world, api, args).map_err(|e| format!("spawn {name}: {api}: {e}"))?;
            entity = entity_from(&out);
            how = "its API";
        }
    } else if let Some(person) = s(step, "person")
        && has_api(world, "rpg.spawn_person")
    {
        let out = call_api(
            world,
            "rpg.spawn_person",
            json!({ "person": person, "name": name, "at": pos }),
        )
        .map_err(|e| format!("spawn {name}: rpg.spawn_person: {e}"))?;
        entity = entity_from(&out);
        how = "the people records";
    }
    let e = match entity.filter(|e| world.get_entity(*e).is_ok()) {
        Some(e) => {
            if world.get::<Name>(e).is_none_or(|n| n.as_str() != name) {
                world.entity_mut(e).insert(Name::new(name.clone()));
            }
            e
        }
        None => world
            .spawn((Name::new(name.clone()), Transform::from_translation(at)))
            .id(),
    };
    world.entity_mut(e).insert(QuestSpawned {
        quest: quest.to_string(),
        prop: false,
    });
    talker(world, e, step);
    if let Some(path) = s(step, "script") {
        world.entity_mut(e).insert(crate::Script {
            path: path.to_string(),
            props: step.get("props").cloned().unwrap_or_else(|| json!({})),
            ..Default::default()
        });
    }
    let line = match s(step, "stand_in") {
        Some(w) => format!("{quest}: {name} comes in ({how}; stand-in: {w})"),
        None => format!("{quest}: {name} comes in ({how})"),
    };
    note(world, line);
    Ok(())
}

/// Brings in the people quest `quest`'s start stage brings in for someone the game may have
/// already (`"unless_tag"`: the giver), without starting it: a live run of a quest that is
/// offered in conversation needs someone to offer it. Returns who came in.
pub(crate) fn bring_givers(world: &mut World, quest: &str) -> Vec<String> {
    let Some(def) = world.resource::<QuestBook>().def(quest).cloned() else {
        return Vec::new();
    };
    let start = def.start_stage();
    let Some(stage) = def.stage_list().into_iter().find(|s| s.id == start) else {
        return Vec::new();
    };
    let mut came = Vec::new();
    for step in &stage.actions {
        let (Some(name), Some(_)) = (s(step, "spawn"), s(step, "unless_tag")) else {
            continue;
        };
        let name = name.to_string();
        let had = named(world, &name).is_some();
        if spawn(world, quest, step).is_ok() && !had && named(world, &name).is_some() {
            came.push(name);
        }
    }
    came
}

/// `step`'s `tags` and `talk` make `e` someone to talk to (unless they are already).
fn talker(world: &mut World, e: Entity, step: &Json) {
    let tags: Vec<String> = step
        .get("tags")
        .and_then(Json::as_array)
        .map(|l| {
            l.iter()
                .filter_map(Json::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let talk = s(step, "talk");
    if (!tags.is_empty() || talk.is_some()) && world.get::<crate::quest_world::Talk>(e).is_none() {
        world.entity_mut(e).insert(crate::quest_world::Talk {
            path: talk.unwrap_or_default().to_string(),
            node: s(step, "node").unwrap_or_default().to_string(),
            tags,
            ..Default::default()
        });
    }
}

/// Puts `step`'s script on its prop, when the prop is there and hasn't one.
fn attach(world: &mut World, quest: &str, step: &Json) -> bool {
    let (Some(path), Some(on)) = (s(step, "script"), s(step, "on")) else {
        return false;
    };
    let Some(e) = named(world, on) else {
        return false;
    };
    if world
        .get::<crate::Script>(e)
        .is_some_and(|x| x.path == path)
    {
        return true;
    }
    world.entity_mut(e).insert((
        crate::Script {
            path: path.to_string(),
            props: step.get("props").cloned().unwrap_or_else(|| json!({})),
            ..Default::default()
        },
        QuestSpawned {
            quest: quest.to_string(),
            prop: true,
        },
    ));
    true
}

/// Takes out what a quest brought in by that name (`*` matches any end), and forgets it.
pub fn remove(world: &mut World, pattern: &str) {
    let gone: Vec<(Entity, bool)> = world
        .query::<(Entity, &Name, &QuestSpawned)>()
        .iter(world)
        .filter(|(_, n, _)| glob(pattern, n.as_str()))
        .map(|(e, _, q)| (e, q.prop))
        .collect();
    for (e, prop) in gone {
        take_out(world, e, prop);
    }
    if let Some(mut sw) = world.get_resource_mut::<StoryWorld>() {
        let before = sw.standing.len();
        sw.standing.retain(|x| !glob(pattern, &x.name));
        if sw.standing.len() != before {
            sw.version += 1;
        }
    }
    crate::quest_errands::forget(world, pattern);
    crate::quest_sight::forget(world, Some(pattern), None, false);
}

fn take_out(world: &mut World, e: Entity, prop: bool) {
    if prop {
        // Someone else's prop: only the script goes.
        if let Ok(mut x) = world.get_entity_mut(e) {
            x.remove::<(crate::Script, QuestSpawned)>();
        }
        return;
    }
    if has_api(world, "npc.despawn") {
        let _ = call_api(world, "npc.despawn", json!({ "id": e.to_bits() }));
    }
    if let Ok(x) = world.get_entity_mut(e) {
        x.despawn();
    }
}

/// Puts the world back as the story's standing steps say: what is missing comes in again
/// (but the dead), what no quest wants any more goes. After a load, a quest reset, the
/// planner, and every second (props that stream in get their scripts).
pub fn restore_standing(world: &mut World) {
    let standing = world
        .get_resource::<StoryWorld>()
        .map(|w| w.standing.clone())
        .unwrap_or_default();
    let names: Vec<String> = standing.iter().map(|x| x.name.clone()).collect();
    let stray: Vec<(Entity, bool)> = world
        .query::<(Entity, &Name, &QuestSpawned)>()
        .iter(world)
        .filter(|(_, n, _)| !names.iter().any(|x| x == n.as_str()))
        .map(|(e, _, q)| (e, q.prop))
        .collect();
    for (e, prop) in stray {
        take_out(world, e, prop);
    }
    for st in standing {
        if st.action.get("spawn").is_some() {
            if let Err(e) = spawn(world, &st.quest, &st.action) {
                engine_core::log::warn!("{}: {e}", st.quest);
            }
        } else {
            attach(world, &st.quest, &st.action);
        }
    }
}

/// Forgets what quest `id` brought in (it was reset) and takes it out.
pub fn forget_quest(world: &mut World, id: &str) {
    if let Some(mut sw) = world.get_resource_mut::<StoryWorld>() {
        sw.standing.retain(|x| x.quest != id);
        sw.errands.retain(|x| x.quest != id);
        sw.version += 1;
    }
    crate::quest_sight::forget(world, None, Some(id), true);
    restore_standing(world);
}

/// Starts a scene from Rust (`dialogue.scene`): `opts` as the Luau function takes them,
/// names for entities.
pub fn start_scene(world: &mut World, path: &str, opts: &Json) -> Result<u64, String> {
    let node = s(opts, "node").unwrap_or("Start").to_string();
    let owner = match s(opts, "owner") {
        Some(n) => Some(
            named(world, n).ok_or_else(|| format!("scene {path}: there is no '{n}' to own it"))?,
        ),
        None => None,
    };
    let mut o = opts.clone();
    if let Some(m) = o.as_object_mut() {
        for k in ["owner", "node", "path", "scene"] {
            m.remove(k);
        }
    }
    crate::with_runtime(world, |world, rt, _| {
        let _lent = crate::access::lend_world(&rt.lua, world);
        let d: mlua::Table = rt.lua.globals().get("dialogue")?;
        let f: mlua::Function = d.get("scene")?;
        let t = crate::convert::to_lua(&rt.lua, &o)?;
        if let (Some(e), mlua::Value::Table(t)) = (owner, &t) {
            t.set("owner", crate::entity::EntityRef(e))?;
        }
        let h: mlua::Table = f.call((path.to_string(), node, t))?;
        h.get::<u64>("id")
    })?
    .map_err(|e| e.to_string())
}

/// Every second: standing steps whose prop or person is missing are done again.
pub(crate) fn keep_standing(world: &mut World) {
    let now = world
        .get_resource::<engine_core::prelude::Time>()
        .map(|t| t.elapsed_secs_f64())
        .unwrap_or(0.0);
    let due = {
        let Some(mut sw) = world.get_resource_mut::<StoryWorld>() else {
            return;
        };
        if (sw.standing.is_empty() && sw.errands.is_empty()) || now < sw.next_standing {
            false
        } else {
            sw.next_standing = now + 1.0;
            true
        }
    };
    if due {
        restore_standing(world);
        crate::quest_errands::keep(world);
    }
}
