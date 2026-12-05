//! Walking every way through a conversation (scripting-research.md §33), as Inkle's
//! Ink-Tester plays a story many times and counts what each run reached: `story.walk` runs a
//! `.yarn` node again and again from the same facts, the player picking each option in turn
//! (and each skill check both passing and failing), with nothing shown, said or done in the
//! world. What comes back: every way through (what was picked, where it ended, the facts it
//! set, the commands it met) and every line no way reached, so a writer sees a line behind a
//! condition that never holds, or an option that never shows, before a player doesn't.
//!
//! The facts are put back after each way and at the end, so walking changes nothing.

use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::path::Path;

use bevy_ecs::prelude::*;
use serde_json::{Value as Json, json};

use crate::story::{DialogueFiles, StoryFacts, named, normalize_yarn};

/// How far `story.walk` goes.
#[derive(Clone, Debug)]
pub struct WalkOpts {
    pub path: String,
    pub node: String,
    /// Whose conversation it is (its `_:` lines, `speaker_tag()`...).
    pub owner: Option<Entity>,
    /// Facts set for the walk (on top of the world's).
    pub facts: serde_json::Map<String, Json>,
    /// Ways through listed at most (each runs the conversation once more).
    pub max_paths: usize,
    /// Picks in one way at most (a topic list asked round and round ends there).
    pub max_picks: usize,
}

impl Default for WalkOpts {
    fn default() -> Self {
        Self {
            path: String::new(),
            node: "Start".into(),
            owner: None,
            facts: Default::default(),
            max_paths: 256,
            max_picks: 24,
        }
    }
}

/// A pick: the option (from 1), and how its skill check goes.
type Pick = (usize, Option<bool>);

/// Runs one way through (story.luau's `dialogue.walk_once`).
fn run_once(world: &mut World, o: &WalkOpts, picks: &[Pick]) -> Result<Json, String> {
    let path = o.path.clone();
    let node = o.node.clone();
    let owner = o.owner;
    crate::with_runtime(world, |world, rt, _| {
        let _lent = crate::access::lend_world(&rt.lua, world);
        let d: mlua::Table = rt.lua.globals().get("dialogue")?;
        let f: mlua::Function = d.get("walk_once")?;
        let list = rt.lua.create_table()?;
        for (k, (i, pass)) in picks.iter().enumerate() {
            let p = rt.lua.create_table()?;
            p.set("i", *i)?;
            if let Some(pass) = pass {
                p.set("pass", *pass)?;
            }
            list.set(k + 1, p)?;
        }
        let opts = rt.lua.create_table()?;
        if let Some(e) = owner {
            opts.set("owner", crate::entity::EntityRef(e))?;
        }
        let out: mlua::Value = f.call((path, node, list, opts))?;
        crate::convert::to_json(&out)
    })?
    .map_err(|e| e.to_string())
}

/// A conversation state, to see a way going round in a circle: the node, the options open and
/// the facts (not how often nodes were seen).
fn state_key(world: &World, node: &Json, options: &Json) -> u64 {
    let f = world.get_resource::<StoryFacts>();
    let text = format!(
        "{node}\u{1}{options}\u{1}{}\u{1}{:?}",
        serde_json::to_string(&f.map(|f| &f.values)).unwrap_or_default(),
        f.map(|f| &f.once)
    );
    crate::lines::fnv(text.as_bytes())
}

/// The facts a way changed: {name: value} (null for one it removed).
fn changed(before: &StoryFacts, after: &StoryFacts) -> Json {
    let mut out = serde_json::Map::new();
    for (k, v) in &after.values {
        if before.values.get(k) != Some(v) {
            out.insert(k.clone(), v.clone());
        }
    }
    for k in before.values.keys() {
        if !after.values.contains_key(k) {
            out.insert(k.clone(), Json::Null);
        }
    }
    Json::Object(out)
}

/// Walks every way through `o.node` of `o.path` (breadth first: the shortest ways first).
pub fn walk(world: &mut World, o: &WalkOpts) -> Result<Json, String> {
    let saved = world.get_resource::<StoryFacts>().cloned();
    let mut start = saved.clone().unwrap_or_default();
    for (k, v) in &o.facts {
        start.set(k, v.clone());
    }
    let out = explore(world, o, &start);
    match saved {
        Some(f) => world.insert_resource(f),
        None => {
            world.remove_resource::<StoryFacts>();
        }
    }
    let mut out = out?;
    coverage(world, o, &mut out);
    Ok(out)
}

fn explore(world: &mut World, o: &WalkOpts, start: &StoryFacts) -> Result<Json, String> {
    let mut queue: VecDeque<(Vec<Pick>, Vec<u64>)> = VecDeque::from([(Vec::new(), Vec::new())]);
    let mut paths = Vec::new();
    let mut reached: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
    let mut runs = 0usize;
    let mut cut = false;
    let mut errors = 0usize;
    while let Some((picks, keys)) = queue.pop_front() {
        if paths.len() >= o.max_paths || runs >= o.max_paths * 8 {
            cut = true;
            break;
        }
        world.insert_resource(start.clone());
        let r = run_once(world, o, &picks)?;
        runs += 1;
        for l in r["lines"].as_array().into_iter().flatten() {
            if let (Some(p), Some(n)) = (l["path"].as_str(), l["line"].as_u64()) {
                reached
                    .entry(normalize_yarn(p))
                    .or_default()
                    .insert(n as u32);
            }
        }
        let ended = r["ended"].as_str().unwrap_or("end").to_string();
        let way = |how: &str, world: &World| {
            let after = world
                .get_resource::<StoryFacts>()
                .cloned()
                .unwrap_or_default();
            let visited: Vec<&String> = after
                .visits
                .iter()
                .filter(|(k, n)| start.visits.get(*k).copied().unwrap_or(0) < **n)
                .map(|(k, _)| k)
                .collect();
            json!({
                // (An empty Luau table reads as a map.)
                "picks": r["picked"].as_array().cloned().unwrap_or_default(),
                // The same picks for story.choose: the option (from 1) and how its check went.
                "choices": picks
                    .iter()
                    .map(|(i, pass)| json!({"i": i, "pass": pass}))
                    .collect::<Vec<_>>(),
                // The nodes it left (by title).
                "visited": visited,
                "ended": how,
                "node": r["node"],
                "error": r["error"],
                // Started though the node's when: didn't hold.
                "when_ignored": r["when_ignored"] == json!(true),
                "sets": changed(start, &after),
                "commands": r["effects"]
                    .as_array()
                    .map(|l| l
                        .iter()
                        .map(|e| {
                            let args: Vec<&str> = e["args"]
                                .as_array()
                                .map(|a| a.iter().filter_map(Json::as_str).collect())
                                .unwrap_or_default();
                            Json::String(
                                format!("{} {}", e["command"].as_str().unwrap_or(""), args.join(" "))
                                    .trim()
                                    .to_string(),
                            )
                        })
                        .collect::<Vec<_>>())
                    .unwrap_or_default(),
            })
        };
        if ended != "options" {
            if ended == "error" {
                errors += 1;
            }
            paths.push(way(&ended, world));
            continue;
        }
        let options = r["options"].as_array().cloned().unwrap_or_default();
        if options.is_empty() {
            paths.push(way("end", world));
            continue;
        }
        if picks.len() >= o.max_picks {
            paths.push(way("too many picks", world));
            continue;
        }
        let key = state_key(world, &r["node"], &r["options"]);
        if keys.contains(&key) {
            // Back where it was, with nothing changed: the rest of this way is walked already.
            paths.push(way("back round", world));
            continue;
        }
        let mut keys = keys;
        keys.push(key);
        for (i, opt) in options.iter().enumerate() {
            let check = opt.get("check").is_some_and(|c| !c.is_null());
            let outcomes: &[Option<bool>] = if check {
                &[Some(true), Some(false)]
            } else {
                &[None]
            };
            for pass in outcomes {
                let mut next = picks.clone();
                next.push((i + 1, *pass));
                queue.push_back((next, keys.clone()));
            }
        }
    }
    Ok(json!({
        "path": normalize_yarn(&o.path),
        "node": o.node,
        "ways": paths,
        "runs": runs,
        "errors": errors,
        "cut_short": cut,
        "reached": reached
            .iter()
            .map(|(f, l)| (f.clone(), json!(l.iter().collect::<Vec<_>>())))
            .collect::<serde_json::Map<_, _>>(),
    }))
}

/// What no way reached, in the nodes the conversation could go through: those it entered,
/// and in the file walked, those its start goes to (`<<jump>>`, `<<detour>>`, options) and on
/// from there; a node the start can't go to is another conversation.
fn coverage(world: &mut World, o: &WalkOpts, out: &mut Json) {
    let root = crate::scripts_root(world);
    let home = normalize_yarn(&o.path);
    let reached: BTreeMap<String, HashSet<u32>> = out["reached"]
        .as_object()
        .map(|m| {
            m.iter()
                .map(|(f, l)| {
                    let set = l
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|n| n.as_u64().map(|n| n as u32))
                                .collect()
                        })
                        .unwrap_or_default();
                    (f.clone(), set)
                })
                .collect()
        })
        .unwrap_or_default();
    let mut files: BTreeSet<String> = reached.keys().cloned().collect();
    files.insert(home.clone());
    let mut unreached = Vec::new();
    let mut not_entered = Vec::new();
    let (mut total, mut hit) = (0usize, 0usize);
    let mut cache = world.remove_resource::<DialogueFiles>().unwrap_or_default();
    for f in files {
        let Ok(file) = cache.get(Path::new(&root), &f) else {
            continue;
        };
        let c = &file.compiled;
        let none = HashSet::new();
        let seen = reached.get(&f).unwrap_or(&none);
        let entered: HashSet<usize> = c
            .said
            .iter()
            .filter(|l| seen.contains(&l.line))
            .map(|l| l.node)
            .collect();
        // The nodes the start goes to, and on (barks are said elsewhere, not gone to).
        let mut linked: HashSet<&str> = HashSet::new();
        if f == home {
            let mut todo = vec![o.node.as_str()];
            while let Some(t) = todo.pop() {
                if !linked.insert(t) {
                    continue;
                }
                for n in c.nodes.iter().filter(|n| n.title == t) {
                    for (target, how, _) in &n.links {
                        if how != "bark" && how != "barks" {
                            todo.push(target.as_str());
                        }
                    }
                }
            }
        }
        let counted = |i: usize| entered.contains(&i) || linked.contains(c.nodes[i].title.as_str());
        for (i, n) in c.nodes.iter().enumerate() {
            let has_lines = c.said.iter().any(|l| l.node == i);
            if counted(i) && !entered.contains(&i) && has_lines {
                not_entered.push(json!({"file": f, "node": n.title, "line": n.line}));
            }
        }
        for l in &c.said {
            if !counted(l.node) {
                continue;
            }
            total += 1;
            if seen.contains(&l.line) {
                hit += 1;
            } else {
                unreached.push(json!({
                    "file": f,
                    "line": l.line,
                    "node": c.nodes.get(l.node).map(|n| n.title.clone()).unwrap_or_default(),
                    "kind": l.kind,
                    "text": match &l.speaker {
                        Some(s) => format!("{s}: {}", l.text),
                        None => l.text.clone(),
                    },
                }));
            }
        }
    }
    world.insert_resource(cache);
    out["lines"] = json!(total);
    out["lines_reached"] = json!(hit);
    out["unreached"] = json!(unreached);
    out["nodes_not_entered"] = json!(not_entered);
}

/// `story.walk`'s arguments.
pub fn opts_from(world: &mut World, args: &Json) -> Result<WalkOpts, String> {
    let mut o = WalkOpts {
        path: args
            .get("path")
            .and_then(Json::as_str)
            .ok_or("pass the .yarn file as \"path\"")?
            .to_string(),
        ..Default::default()
    };
    if let Some(n) = args.get("node").and_then(Json::as_str) {
        o.node = n.to_string();
    }
    if let Some(name) = args.get("owner").and_then(Json::as_str) {
        o.owner = Some(named(world, name).ok_or_else(|| format!("there is no entity '{name}'"))?);
    }
    if let Some(f) = args.get("facts").and_then(Json::as_object) {
        o.facts = f.clone();
    }
    if let Some(n) = args.get("max_paths").and_then(Json::as_u64) {
        o.max_paths = (n as usize).clamp(1, 4096);
    }
    if let Some(n) = args.get("max_picks").and_then(Json::as_u64) {
        o.max_picks = (n as usize).clamp(1, 200);
    }
    Ok(o)
}

pub(crate) fn register(app: &mut engine_core::App) {
    app.register_api(
        "story.walk",
        "Walks every way through a conversation, as a tester would: {path: \
         \"dialogue/keeper\", node: \"Start\", owner: \"Keeper\" (whose conversation it is), \
         facts: {name: value} (set for the walk), max_paths: 256, max_picks: 24}. Each \
         option is picked in turn and each skill check both passes and fails, with nothing \
         shown, said or done in the world (commands are noted; give and take change \
         has_<item>), and the facts put back after. Returns the ways (picks, where it ended, \
         the facts it set, the commands it met), how many lines there are and how many were \
         reached, the lines no way reached and the nodes never entered.",
        r#"{"path": "dialogue/keeper", "node": "Start"}"#,
        |world, args| {
            let o = opts_from(world, &args)?;
            walk(world, &o)
        },
    );
}
