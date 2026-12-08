//! Errands a quest's stage gives people (scripting-research.md §35): the grey coats walk up
//! and ask, search the rooms while you hide, follow you down the road. Skyrim gives a person
//! behaviour by putting an AI package on the quest alias they fill, so it lasts while the
//! alias does; here a stage's `errand` step gives NPC AI's errand (`crates/npc/src/errands.rs`)
//! to whoever it names, and takes it off when the quest moves past that stage.
//!
//! ```json
//! {"errand": "search", "who": "Grey coat*", "rooms": ["tavern.rooms", "tavern.common"],
//!  "name": "wardens.search"}
//! {"errand": "ask", "who": "Grey coat 1", "name": "wardens.ask"}
//! {"errand": "follow", "who": "Grey coat*", "gap": 14, "keep": true, "name": "wardens.follow"}
//! {"errand": "go_to", "who": "@innkeeper", "at": "tavern.kitchen", "run": true}
//! ```
//!
//! * `who`: a name, `Prefix*` for everyone it begins, or `@role`. `whom`: who it is about
//!   (default the player). `run`: run, not walk. `name`: the errand's name, which NPC AI puts
//!   as the `item` of what it says happened: `arrive`, `ask`, `found`, `searched`, `lost`. A
//!   quest waits for them with `happened("searched", "wardens.search")`.
//! * It lasts while the quest is in the stage that gave it; `keep` makes it last until the
//!   quest ends, `until` until the quest reaches that stage. A `go_to` or an `ask` ends once
//!   it says it got there. Removing the person ends it too.
//!   It is a standing step: saved with the story and given again after a load.
//! * It goes through NPC AI's `npc.errand` when the game has it; else through engine_world's
//!   save registry (the `Errand` component by name, and `Resident` for a body that isn't one,
//!   whom by its `PersistentId`); where nobody runs errands (the planner, a world without NPC
//!   AI) it is a stand-in, and says so.

use bevy_ecs::component::ComponentId;
use bevy_ecs::prelude::*;
use engine_core::prelude::Name;
use engine_core::registry::{ApiRegistry, call_api};
use engine_world::{PersistentId, SaveRegistry};
use serde_json::{Value as Json, json};

use crate::quest_do::{Standing, resolve_name, where_of};
use crate::quest_world::{StoryEvent, StoryWorld, glob, player, push_event};
use crate::story::{QuestBook, named};

/// The tasks NPC AI's errands know.
pub const TASKS: [&str; 4] = ["go_to", "ask", "search", "follow"];

fn s<'a>(a: &'a Json, k: &str) -> Option<&'a str> {
    a.get(k).and_then(Json::as_str)
}

fn has_api(world: &World, name: &str) -> bool {
    world
        .get_resource::<ApiRegistry>()
        .is_some_and(|r| r.get(name).is_some())
}

/// Whether anyone runs the story's errands in this world (NPC AI's `npc.errand`, or its
/// residents' saved `Errand`); else an errand is only a note and says nothing.
pub(crate) fn errands_run(world: &World) -> bool {
    has_api(world, "npc.errand") || can_save_insert(world, "Errand")
}

fn note(world: &mut World, line: String) {
    crate::quest_do::note_line(world, line);
}

/// Everyone a stage's `who` names: `"@role"`, `"Name"`, or `"Prefix*"`.
pub(crate) fn people(world: &mut World, quest: &str, who: &str) -> Vec<(Entity, String)> {
    let who = resolve_name(world, quest, who);
    if !who.contains('*') {
        return named(world, &who).map(|e| (e, who)).into_iter().collect();
    }
    let mut out: Vec<(Entity, String)> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter(|(_, n)| glob(&who, n.as_str()))
        .map(|(e, n)| (e, n.as_str().to_string()))
        .collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

/// Whom an errand is about: the player, or someone by name.
fn whom_of(world: &mut World, name: &str) -> Option<Entity> {
    if name.eq_ignore_ascii_case("player") {
        player(world)
    } else {
        named(world, name)
    }
}

/// A stage's `errand` step: given to everyone it names, and kept as standing.
pub(crate) fn give(world: &mut World, quest: &str, stage: &str, a: &Json) -> Result<(), String> {
    let task = s(a, "errand").unwrap_or_default();
    if !TASKS.contains(&task) {
        return Err(format!(
            "errand {task:?}: one of go_to, ask, search, follow"
        ));
    }
    let who = s(a, "who").ok_or_else(|| format!("errand {task}: name \"who\" goes"))?;
    let list = people(world, quest, who);
    if list.is_empty() {
        return Err(format!("errand {task}: there is no {who}"));
    }
    let whom = resolve_name(world, quest, s(a, "whom").unwrap_or("player"));
    let mut step = a.clone();
    step["whom"] = json!(whom);
    step["errand_name"] = json!(
        s(a, "name")
            .map(str::to_string)
            .unwrap_or_else(|| format!("{quest}.{task}"))
    );
    if task == "go_to" {
        let at = where_of(world, quest, a.get("at").unwrap_or(&Json::Null)).ok_or_else(|| {
            format!(
                "errand go_to: there is no place {}",
                a.get("at").unwrap_or(&Json::Null)
            )
        })?;
        step["at"] = json!([at.x, at.y, at.z]);
    }
    for (e, name) in list {
        let mut one = step.clone();
        one["who"] = json!(name);
        {
            let mut sw = world.get_resource_or_insert_with(StoryWorld::default);
            sw.errands.retain(|x| x.name != name);
            sw.errands.push(Standing {
                quest: quest.to_string(),
                stage: stage.to_string(),
                name: name.clone(),
                action: one.clone(),
            });
            sw.version += 1;
        }
        let how = apply(world, e, &one)?;
        note(
            world,
            format!("{quest}, stage {stage}: {} ({how})", describe(&one)),
        );
        // Nobody walks it here: a walk over or up to someone is taken as done at once, so a
        // scene waiting for it (`<<wait_event ask "wardens.ask">>`) goes on.
        if how.starts_with("stand-in") && matches!(task, "go_to" | "ask") {
            let mut ev = StoryEvent::new(says(task));
            ev.actor = name.clone();
            ev.target = whom.clone();
            ev.item = s(&one, "errand_name").unwrap_or_default().to_string();
            push_event(world, ev);
        }
    }
    Ok(())
}

/// "Grey coat 1 searches tavern.rooms, tavern.common for the player".
pub fn describe(a: &Json) -> String {
    let who = s(a, "who").unwrap_or("someone");
    let whom = s(a, "whom").unwrap_or("player");
    let whom = if whom.eq_ignore_ascii_case("player") {
        "the player"
    } else {
        whom
    };
    match s(a, "errand").unwrap_or_default() {
        "go_to" => format!("{who} goes to {}", a.get("at").unwrap_or(&Json::Null)),
        "ask" => format!("{who} walks up to {whom} to ask"),
        "search" => {
            let rooms: Vec<&str> = a
                .get("rooms")
                .and_then(Json::as_array)
                .map(|l| l.iter().filter_map(Json::as_str).collect())
                .unwrap_or_default();
            format!("{who} searches {} for {whom}", rooms.join(", "))
        }
        "follow" => format!(
            "{who} follows {whom} at {} m",
            a.get("gap").and_then(Json::as_f64).unwrap_or(12.0)
        ),
        other => format!("{who}: errand {other}"),
    }
}

/// The id of the component registered under that short name (`"Errand"`), if any module
/// registered one.
fn component_named(world: &World, short: &str) -> Option<ComponentId> {
    let tail = format!("::{short}");
    world
        .components()
        .iter_registered()
        .find(|(_, c)| {
            let n = c.name().to_string();
            let n = n.split('<').next().unwrap_or_default();
            n == short || n.ends_with(&tail)
        })
        .map(|(id, _)| id)
}

/// Whether `e` has the component of that short name.
fn has_named(world: &World, e: Entity, short: &str) -> bool {
    component_named(world, short)
        .is_some_and(|id| world.get_entity(e).is_ok_and(|x| x.contains_id(id)))
}

fn saved_insert(world: &mut World, e: Entity, comp: &str, v: Json) -> Option<Result<(), String>> {
    let insert = world
        .get_resource::<SaveRegistry>()?
        .components
        .iter()
        .find(|c| c.name == comp)?
        .insert;
    Some(insert(world, e, v))
}

fn can_save_insert(world: &World, comp: &str) -> bool {
    world
        .get_resource::<SaveRegistry>()
        .is_some_and(|r| r.components.iter().any(|c| c.name == comp))
}

/// A stable id for someone with none, from their name.
fn id_for(name: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in format!("story:{name}").bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h | (1 << 62)
}

/// `whom` as NPC AI's errands name them: by `PersistentId`, given one from their name if
/// they have none.
fn whom_json(world: &mut World, whom: Entity) -> Json {
    let id = match world.get::<PersistentId>(whom) {
        Some(p) => p.0,
        None => {
            let name = world
                .get::<Name>(whom)
                .map(|n| n.as_str().to_string())
                .unwrap_or_else(|| format!("{whom}"));
            let id = id_for(&name);
            world.entity_mut(whom).insert(PersistentId(id));
            id
        }
    };
    json!({ "id": id })
}

/// Gives `e` the errand `a` (its `who` and `whom` resolved); says how.
pub(crate) fn apply(world: &mut World, e: Entity, a: &Json) -> Result<&'static str, String> {
    let task = s(a, "errand").unwrap_or_default().to_string();
    let name = s(a, "errand_name").unwrap_or_default().to_string();
    let run = a.get("run").and_then(Json::as_bool).unwrap_or(false);
    let whom_name = s(a, "whom").unwrap_or("player").to_string();
    let whom = whom_of(world, &whom_name);
    if task != "go_to" && whom.is_none() {
        return Err(format!("errand {task}: there is no {whom_name}"));
    }
    if has_api(world, "npc.errand") {
        let mut args = json!({
            "who": e.to_bits(),
            "task": task,
            "name": name,
            "run": run,
        });
        if let Some(w) = whom {
            args["whom"] = json!(w.to_bits());
        }
        for k in ["at", "rooms", "gap", "action", "facing"] {
            if let Some(v) = a.get(k) {
                args[k] = v.clone();
            }
        }
        call_api(world, "npc.errand", args).map_err(|e| format!("npc.errand: {e}"))?;
        // NPC AI's residents keep the game's clock, and stand still where there is none.
        if !world.contains_resource::<engine_world::GameClock>() {
            return Ok("NPC AI, but it waits: this world has no game clock");
        }
        return Ok("NPC AI");
    }
    if !can_save_insert(world, "Errand") {
        return Ok("stand-in: no one runs errands in this world");
    }
    if !has_named(world, e, "Resident") && has_named(world, e, "Npc") {
        // A fighter: errands drive residents, and a fighter's own mind drives it.
        return Ok("stand-in: a fighter, not a resident, so no errand without npc.errand");
    }
    if !has_named(world, e, "Resident") && can_save_insert(world, "Resident") {
        let who = world
            .get::<Name>(e)
            .map(|n| n.as_str().to_string())
            .unwrap_or_default();
        let slug: String = who
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .collect();
        if let Some(Err(err)) = saved_insert(
            world,
            e,
            "Resident",
            json!({ "id": format!("story.{slug}") }),
        ) {
            return Err(format!("errand {task}: Resident: {err}"));
        }
    }
    let task_json = match task.as_str() {
        "go_to" => json!({
            "task": "go_to",
            "at": a.get("at").cloned().unwrap_or(json!([0.0, 0.0, 0.0])),
            "facing": a.get("facing").cloned().unwrap_or(Json::Null),
            "action": s(a, "action").unwrap_or_default(),
        }),
        "ask" => json!({ "task": "ask", "whom": whom_json(world, whom.unwrap()) }),
        "search" => json!({
            "task": "search",
            "rooms": a.get("rooms").cloned().unwrap_or(json!([])),
            "whom": whom_json(world, whom.unwrap()),
        }),
        _ => json!({
            "task": "follow",
            "whom": whom_json(world, whom.unwrap()),
            "gap": a.get("gap").and_then(Json::as_f64).unwrap_or(12.0),
        }),
    };
    match saved_insert(
        world,
        e,
        "Errand",
        json!({ "task": task_json, "run": run, "name": name }),
    ) {
        Some(Err(err)) => Err(format!("errand {task}: {err}")),
        _ => Ok("NPC AI's errands"),
    }
}

/// Takes the errand off `e`.
fn take_off(world: &mut World, e: Entity) {
    if has_api(world, "npc.errand") {
        let _ = call_api(
            world,
            "npc.errand",
            json!({ "who": e.to_bits(), "off": true }),
        );
        return;
    }
    if let Some(id) = component_named(world, "Errand")
        && let Ok(mut x) = world.get_entity_mut(e)
    {
        x.remove_by_id(id);
    }
}

/// What an errand says when it has done what it was sent for.
fn says(task: &str) -> &'static str {
    match task {
        "go_to" => "arrive",
        "ask" => "ask",
        "search" => "searched",
        _ => "lost",
    }
}

/// Whether quest `quest` still wants errand `st`: it is in the stage that gave it, or for
/// `keep` it is running, or for `until` it hasn't reached that stage. A walk somewhere or
/// up to someone ends once it got there (`arrive`, `ask`): they don't trail the player.
pub(crate) fn wanted(book: Option<&QuestBook>, sw: Option<&StoryWorld>, st: &Standing) -> bool {
    let Some(run) = book.and_then(|b| b.runs.get(&st.quest)) else {
        return false;
    };
    let task = s(&st.action, "errand").unwrap_or_default();
    if matches!(task, "go_to" | "ask")
        && sw.is_some_and(|w| {
            crate::quest_world::has_happened(
                w,
                says(task),
                s(&st.action, "errand_name").unwrap_or_default(),
            )
        })
    {
        return false;
    }
    let running = !run.active.is_empty();
    if let Some(until) = s(&st.action, "until") {
        return running && !run.active.iter().any(|x| x == until);
    }
    if st.action.get("keep").and_then(Json::as_bool) == Some(true) {
        return running;
    }
    run.active.contains(&st.stage)
}

/// Every second, and after a load: errands whose stage has passed come off, and those
/// still wanted go back on anyone who lost theirs (brought in again, loaded).
pub(crate) fn keep(world: &mut World) {
    let list = match world.get_resource::<StoryWorld>() {
        Some(sw) if !sw.errands.is_empty() => sw.errands.clone(),
        _ => return,
    };
    let judged: Vec<(Standing, bool)> = {
        let book = world.get_resource::<QuestBook>();
        let sw = world.get_resource::<StoryWorld>();
        list.into_iter()
            .map(|st| {
                let w = wanted(book, sw, &st);
                (st, w)
            })
            .collect()
    };
    let mut kept = Vec::new();
    for (st, still) in judged {
        let e = named(world, &st.name);
        if !still {
            if let Some(e) = e {
                take_off(world, e);
                let line = format!(
                    "{}: {} is done with its errand ({})",
                    st.quest,
                    st.name,
                    s(&st.action, "errand_name").unwrap_or_default()
                );
                note(world, line);
            }
            continue;
        }
        if let Some(e) = e
            && (has_api(world, "npc.errand") || can_save_insert(world, "Errand"))
            && component_named(world, "Errand").is_some()
            && !has_named(world, e, "Errand")
        {
            let _ = apply(world, e, &st.action);
        }
        kept.push(st);
    }
    if let Some(mut sw) = world.get_resource_mut::<StoryWorld>()
        && sw.errands.len() != kept.len()
    {
        sw.errands = kept;
        sw.version += 1;
    }
}

/// Forgets the errands of everyone `pattern` names (they were removed).
pub(crate) fn forget(world: &mut World, pattern: &str) {
    if let Some(mut sw) = world.get_resource_mut::<StoryWorld>() {
        let before = sw.errands.len();
        sw.errands.retain(|x| !glob(pattern, &x.name));
        if sw.errands.len() != before {
            sw.version += 1;
        }
    }
}

/// The people on errand `name` now (for the live player going to be found).
pub fn on_errand(world: &World, name: &str) -> Vec<String> {
    world
        .get_resource::<StoryWorld>()
        .map(|sw| {
            sw.errands
                .iter()
                .filter(|x| s(&x.action, "errand_name") == Some(name))
                .map(|x| x.name.clone())
                .collect()
        })
        .unwrap_or_default()
}
