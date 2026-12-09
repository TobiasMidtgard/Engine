//! Loose ends: the story's files checked against each other (scripting-research.md §33), as
//! a writer's table read checks that every promise pays off. Each file can be right on its
//! own and the story still stall: a quest waits for `$cellar_open` that no conversation, script
//! or stage ever sets, a stage starts a scene in a node that was renamed, an objective points
//! at a place no places file has. [`loose_ends`] reads every `.yarn`, `.quest`, `.luau` and
//! `.places` file under the scripts folder and lists:
//!
//! * errors: a fact a quest or a conversation waits for that nothing sets; a scene, talk or
//!   bark in a file or node that isn't there; a place, role, quest or script named that isn't.
//! * notes: a fact set that nothing reads; a node that nothing starts or goes to.
//!
//! What sets a fact: `<<set>>` and `<<declare>>` in Yarn, `<<give item>>` (`has_item`), a
//! script's `facts.name = ...`, a quest's `facts`, a stage's `set`, `on_done`/`on_fail`, a
//! `give` step, and the game itself (engine_rpg's `rpg.facts`: `skill_*`, `has_*`...).
//!
//! The planner (`story.play`) sets facts by itself to reach a quest's exits, so it can't see
//! these; together with `story.walk` (which ways through a conversation set what) they say
//! whether the story can be played, not only whether each quest can.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use serde::Serialize;
use serde_json::{Value as Json, json};

use crate::quest_play::{Ex, parse_expr};
use crate::quest_world::StoryWorld;
use crate::story::{
    Compiled, DIALOGUE_FOLDER, QUEST_FOLDER, QuestDef, compile_yarn, find_files, normalize_yarn,
};

/// The facts engine_rpg's `rpg.facts` gives (a `*` ends a prefix), for a check made without
/// the game running: what `story.loose_ends` uses when `rpg.facts` isn't there.
pub const GAME_FACTS: [&str; 18] = [
    "attr_*",
    "skill_*",
    "perk_*",
    "has_*",
    "level",
    "origin",
    "keepsake",
    "being",
    "rested",
    "chits",
    "marks",
    "health",
    "carry_kg",
    "fame",
    "infamy",
    "standing_*",
    "tier_*",
    "rank_*",
];

/// One loose end.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LooseEnd {
    /// "error" or "note".
    pub severity: &'static str,
    pub file: String,
    pub line: u32,
    pub message: String,
}

/// Where a fact is read or set: (file, line).
type At = (String, u32);

/// Every fact: who reads it and who sets it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct FactUse {
    pub name: String,
    pub read_by: Vec<At>,
    pub set_by: Vec<At>,
    /// Given by the game (`rpg.facts`).
    pub game: bool,
}

/// What [`loose_ends`] found.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub ends: Vec<LooseEnd>,
    pub facts: Vec<FactUse>,
    pub files: usize,
}

impl Report {
    pub fn errors(&self) -> impl Iterator<Item = &LooseEnd> {
        self.ends.iter().filter(|e| e.severity == "error")
    }

    pub fn to_json(&self) -> Json {
        json!({
            "errors": self.errors().count(),
            "notes": self.ends.iter().filter(|e| e.severity == "note").count(),
            "files": self.files,
            "ends": self.ends,
            "facts": self.facts,
        })
    }
}

#[derive(Default)]
struct Scan {
    reads: BTreeMap<String, Vec<At>>,
    sets: BTreeMap<String, Vec<At>>,
    /// Starting values only (`<<declare>>`, a quest's `facts`): not something that sets it.
    declares: BTreeMap<String, Vec<At>>,
    /// Facts the game is to set (a quest's `from_game`, a Yarn file tag `#from_game:name`):
    /// where, and who.
    from_game: BTreeMap<String, (At, String)>,
    /// Reads that are scripts' (a script may read a fact only if set: never an error).
    script_reads: BTreeMap<String, Vec<At>>,
    ends: Vec<LooseEnd>,
    /// Nodes started from outside their file: (file, node).
    started: BTreeSet<(String, String)>,
    /// Text of every script, quest and places file (a node named in one counts as started).
    other_text: String,
}

impl Scan {
    fn read(&mut self, name: &str, at: At) {
        self.reads.entry(name.to_string()).or_default().push(at);
    }
    fn set(&mut self, name: &str, at: At) {
        self.sets.entry(name.to_string()).or_default().push(at);
    }
    fn declare(&mut self, name: &str, at: At) {
        self.declares.entry(name.to_string()).or_default().push(at);
    }
    fn end(&mut self, severity: &'static str, file: &str, line: u32, message: String) {
        self.ends.push(LooseEnd {
            severity,
            file: file.to_string(),
            line,
            message,
        });
    }
}

fn ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The `$names` in `text`, in order.
fn dollar_names(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, c) in text.char_indices() {
        if c != '$' {
            continue;
        }
        let rest = &text[i + 1..];
        let end = rest.find(|c: char| !ident(c)).unwrap_or(rest.len());
        if end > 0 && !rest.starts_with(|c: char| c.is_ascii_digit()) {
            out.push(rest[..end].to_string());
        }
    }
    out
}

/// The facts and functions an expression uses: (vars, calls with their first text argument).
fn expr_uses(e: &Ex, vars: &mut Vec<String>, calls: &mut Vec<(String, Vec<String>)>) {
    match e {
        Ex::Var(v) => vars.push(v.trim_start_matches('$').to_string()),
        Ex::Call(f, args) => {
            let texts = args
                .iter()
                .map(|a| match a {
                    Ex::Str(s) => s.clone(),
                    _ => String::new(),
                })
                .collect();
            calls.push((f.clone(), texts));
            for a in args {
                expr_uses(a, vars, calls);
            }
        }
        Ex::Not(x) | Ex::Neg(x) => expr_uses(x, vars, calls),
        Ex::Bin(_, a, b) => {
            expr_uses(a, vars, calls);
            expr_uses(b, vars, calls);
        }
        _ => {}
    }
}

/// The first line of `text` that has `needle` in it (1-based; 0 when none does).
fn line_of(text: &str, needle: &str) -> u32 {
    text.lines()
        .position(|l| l.contains(needle))
        .map_or(0, |i| i as u32 + 1)
}

fn yarn_file(scan: &mut Scan, file: &str, text: &str, c: &Compiled) {
    for t in &c.file_tags {
        if let Some(name) = t.strip_prefix("from_game:") {
            let n = line_of(text, &format!("#{t}"));
            scan.from_game.insert(
                name.to_string(),
                ((file.to_string(), n), "the game (a file tag)".into()),
            );
        }
    }
    for (i, raw) in text.lines().enumerate() {
        let n = i as u32 + 1;
        let t = raw.trim();
        if t.starts_with("//") || t.is_empty() {
            continue;
        }
        let at = || (file.to_string(), n);
        let mut names = dollar_names(t);
        if let Some(inner) = t.strip_prefix("<<").and_then(|r| r.strip_suffix(">>")) {
            let mut words = inner.split_whitespace();
            let word = words.next().unwrap_or("");
            match word {
                "set" if !names.is_empty() => {
                    let target = names.remove(0);
                    // `<<set $n += 1>>` reads it too.
                    if inner.contains("+=") || inner.contains("-=") {
                        scan.read(&target, at());
                    }
                    scan.set(&target, at());
                }
                "declare" if !names.is_empty() => {
                    let target = names.remove(0);
                    scan.declare(&target, at());
                }
                "give" => {
                    if let Some(item) = words.next() {
                        scan.set(&format!("has_{}", item.trim_matches('"')), at());
                    }
                }
                "wait_for" => {
                    if let Some(f) = words.next() {
                        scan.read(f.trim_matches('"').trim_start_matches('$'), at());
                    }
                }
                _ => {}
            }
        }
        for v in names {
            scan.read(&v, at());
        }
    }
}

fn quest_file(
    scan: &mut Scan,
    file: &str,
    text: &str,
    def: &QuestDef,
    places: &BTreeSet<String>,
    quests: &BTreeSet<String>,
    root: &Path,
) {
    let roles: BTreeSet<&str> = def.roles.iter().map(|r| r.id.as_str()).collect();
    let mut conds: Vec<&String> = Vec::new();
    conds.extend(def.start_when.iter());
    conds.extend(def.fail_when.iter());
    conds.extend(def.start_on.iter().flat_map(|e| e.when.iter()));
    let stages = def.stage_list();
    let objectives = def.all_objectives();
    for o in &objectives {
        conds.extend(o.done_when.iter());
        conds.extend(o.progress.iter());
        conds.extend(o.on.iter().flat_map(|e| e.when.iter()));
    }
    for st in &stages {
        conds.extend(st.next.iter().flat_map(|x| x.when.iter()));
    }
    for c in conds {
        // As the file has it (quotes escaped).
        let escaped = serde_json::to_string(c).unwrap_or_default();
        let n = line_of(text, escaped.trim_matches('"'));
        let Ok(e) = parse_expr(c) else {
            continue;
        };
        let (mut vars, mut calls) = (Vec::new(), Vec::new());
        expr_uses(&e, &mut vars, &mut calls);
        for v in vars {
            scan.read(&v, (file.to_string(), n));
        }
        for (f, args) in calls {
            let a0 = args.first().cloned().unwrap_or_default();
            let a1 = args.get(1).cloned().unwrap_or_default();
            match f.as_str() {
                "role" if !a0.is_empty() && !roles.contains(a0.as_str()) => scan.end(
                    "error",
                    file,
                    n,
                    format!("role(\"{a0}\"): the quest has no role '{a0}'"),
                ),
                "inside" | "visited_place" if !a0.is_empty() && !places.contains(&a0) => scan.end(
                    "error",
                    file,
                    n,
                    format!("{f}(\"{a0}\"): no places file has a place '{a0}'"),
                ),
                "at_place" if !a1.is_empty() && !places.contains(&a1) => scan.end(
                    "error",
                    file,
                    n,
                    format!("at_place(…, \"{a1}\"): no places file has a place '{a1}'"),
                ),
                "quest_state" | "quest_done" | "quest_active" | "quest_reached"
                    if !a0.is_empty() && !quests.contains(&a0) =>
                {
                    scan.end(
                        "error",
                        file,
                        n,
                        format!("{f}(\"{a0}\"): there is no quest '{a0}'"),
                    )
                }
                _ => {}
            }
        }
    }
    let at = |needle: &str| (file.to_string(), line_of(text, needle));
    for k in def.facts.keys() {
        scan.declare(k, at(&format!("\"{k}\"")));
    }
    for (k, who) in &def.from_game {
        scan.from_game
            .insert(k.clone(), (at(&format!("\"{k}\"")), who.clone()));
    }
    for k in def.on_done.keys().chain(def.on_fail.keys()) {
        scan.set(k, at(&format!("\"{k}\"")));
    }
    for r in &def.roles {
        if let Some(p) = &r.inside
            && !places.contains(p)
        {
            scan.end(
                "error",
                file,
                line_of(text, &format!("\"{p}\"")),
                format!("role {}: inside \"{p}\": no places file has it", r.id),
            );
        }
    }
    for o in &objectives {
        if !o.place.is_empty() && !places.contains(&o.place) {
            scan.end(
                "error",
                file,
                line_of(text, &format!("\"{}\"", o.place)),
                format!(
                    "objective \"{}\": place \"{}\": no places file has it",
                    o.text, o.place
                ),
            );
        }
    }
    for st in &stages {
        for k in st.set.keys() {
            scan.set(k, at(&format!("\"{k}\"")));
        }
        for step in &st.actions {
            let s = |k: &str| step.get(k).and_then(Json::as_str);
            let n = |needle: &str| line_of(text, needle);
            if let Some(item) = s("give") {
                scan.set(&format!("has_{item}"), at(&format!("\"{item}\"")));
            }
            if let Some(q) = s("start")
                && !quests.contains(q)
            {
                scan.end(
                    "error",
                    file,
                    n(&format!("\"{q}\"")),
                    format!("stage {}: start \"{q}\": there is no quest '{q}'", st.id),
                );
            }
            if let Some(p) = s("script") {
                let luau = if p.ends_with(".luau") {
                    p.to_string()
                } else {
                    format!("{p}.luau")
                };
                if !root.join(&luau).is_file() {
                    scan.end(
                        "error",
                        file,
                        n(&format!("\"{p}\"")),
                        format!("stage {}: script \"{p}\": there is no {luau}", st.id),
                    );
                }
            }
            // An errand for NPC AI: one it knows, and a search needs rooms.
            if let Some(task) = s("errand") {
                let problem = if !crate::quest_errands::TASKS.contains(&task) {
                    Some(format!(
                        "errand \"{task}\": one of go_to, ask, search, follow"
                    ))
                } else if s("who").is_none() {
                    Some(format!("errand \"{task}\": name \"who\" goes"))
                } else if task == "search"
                    && step
                        .get("rooms")
                        .and_then(Json::as_array)
                        .is_none_or(|r| r.is_empty())
                {
                    Some("errand \"search\": name the \"rooms\" to search".into())
                } else if task == "go_to" && step.get("at").is_none() {
                    Some("errand \"go_to\": name where, \"at\"".into())
                } else {
                    None
                };
                if let Some(m) = problem {
                    scan.end(
                        "error",
                        file,
                        n(&format!("\"{task}\"")),
                        format!("stage {}: {m}", st.id),
                    );
                }
            }
            // Someone looking back as they leave must be one of those leaving.
            if let Some(who) = s("leave")
                && let Some(lb) = step.get("look_back")
            {
                let back = lb.get("who").and_then(Json::as_str).unwrap_or_default();
                if back.is_empty()
                    || (!who.starts_with('@') && !crate::quest_world::glob(who, back))
                {
                    scan.end(
                        "error",
                        file,
                        n("\"look_back\""),
                        format!(
                            "stage {}: leave \"{who}\": look_back names \"{back}\", who isn't leaving",
                            st.id
                        ),
                    );
                }
            }
            // A scene, or someone brought in to talk to: the file and node must be there.
            let talk = s("scene").or(s("talk"));
            if let Some(p) = talk {
                let node = s("node").unwrap_or(if s("scene").is_some() { "Start" } else { "" });
                scan.started.insert((normalize_yarn(p), node.to_string()));
                // Checked with the yarn files below: (file, node, where).
                scan.ends.push(LooseEnd {
                    severity: "pending",
                    file: file.to_string(),
                    line: n(&format!("\"{p}\"")),
                    message: format!("{}\u{1}{node}\u{1}stage {}", normalize_yarn(p), st.id),
                });
            }
        }
    }
}

/// `facts.name = `, `facts.name += `, `facts["name"] = ` in a script: (name, set?).
fn script_facts(text: &str) -> Vec<(u32, String, bool)> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let n = i as u32 + 1;
        let code = line.split("--").next().unwrap_or("");
        let mut rest = code;
        while let Some(k) = rest.find("facts") {
            let before_ok = k == 0 || !ident(rest[..k].chars().last().unwrap_or(' '));
            let after = &rest[k + 5..];
            rest = after;
            if !before_ok {
                continue;
            }
            let (name, tail) = if let Some(r) = after.strip_prefix('.') {
                let end = r.find(|c: char| !ident(c)).unwrap_or(r.len());
                (r[..end].to_string(), &r[end..])
            } else if let Some(r) = after.strip_prefix("[\"") {
                match r.find('"') {
                    Some(end) => (r[..end].to_string(), r[end + 1..].trim_start_matches(']')),
                    None => continue,
                }
            } else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            let t = tail.trim_start();
            let set = (t.starts_with('=') && !t.starts_with("=="))
                || t.starts_with("+=")
                || t.starts_with("-=");
            out.push((n, name, set));
        }
    }
    out
}

fn matches_game(name: &str, game: &[String]) -> bool {
    game.iter().any(|g| match g.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => g == name,
    })
}

/// Checks the story's files under `root` against each other. `game_facts` are the facts the
/// game gives (names, or prefixes ending in `*`; [`GAME_FACTS`] for engine_rpg's).
pub fn loose_ends(root: &Path, game_facts: &[String]) -> Report {
    let mut scan = Scan::default();
    let mut world = StoryWorld::default();
    world.reload(root);
    let places: BTreeSet<String> = world.places.iter().map(|p| p.id.clone()).collect();
    for (f, p) in &world.problems {
        scan.end("error", f, p.line, p.message.clone());
    }
    for f in find_files(root, "", "places") {
        scan.other_text
            .push_str(&crate::mods::read(root, &f).unwrap_or_default());
    }
    // Yarn.
    let yarn = find_files(root, DIALOGUE_FOLDER, "yarn");
    let mut compiled: HashMap<String, Compiled> = HashMap::new();
    for f in &yarn {
        let text = crate::mods::read(root, f).unwrap_or_default();
        let c = compile_yarn(&text, f);
        yarn_file(&mut scan, f, &text, &c);
        for p in &c.problems {
            scan.end("error", f, p.line, p.message.clone());
        }
        compiled.insert(f.clone(), c);
    }
    // Quests.
    let quest_files = find_files(root, QUEST_FOLDER, "quest");
    let mut defs = Vec::new();
    for f in &quest_files {
        let text = crate::mods::read(root, f).unwrap_or_default();
        scan.other_text.push_str(&text);
        match serde_json::from_str::<QuestDef>(&text) {
            Ok(d) => defs.push((f.clone(), text, d)),
            Err(e) => scan.end("error", f, e.line() as u32, e.to_string()),
        }
    }
    let quests: BTreeSet<String> = defs.iter().map(|(_, _, d)| d.id.clone()).collect();
    for (f, text, d) in &defs {
        quest_file(&mut scan, f, text, d, &places, &quests, root);
    }
    // Scripts.
    for f in find_files(root, "", "luau") {
        let text = crate::mods::read(root, &f).unwrap_or_default();
        for (n, name, set) in script_facts(&text) {
            if set {
                scan.set(&name, (f.clone(), n));
            } else {
                scan.script_reads
                    .entry(name)
                    .or_default()
                    .push((f.clone(), n));
            }
        }
        scan.other_text.push_str(&text);
    }
    // Scenes and talk that name files and nodes.
    let pending: Vec<LooseEnd> = scan
        .ends
        .iter()
        .filter(|e| e.severity == "pending")
        .cloned()
        .collect();
    scan.ends.retain(|e| e.severity != "pending");
    for p in pending {
        let mut parts = p.message.split('\u{1}');
        let (yf, node, what) = (
            parts.next().unwrap_or(""),
            parts.next().unwrap_or(""),
            parts.next().unwrap_or(""),
        );
        match compiled.get(yf) {
            None => scan.end(
                "error",
                &p.file,
                p.line,
                format!("{what}: there is no {yf}"),
            ),
            Some(c) if !node.is_empty() && !c.nodes.iter().any(|n| n.title == node) => scan.end(
                "error",
                &p.file,
                p.line,
                format!("{what}: {yf} has no node '{node}'"),
            ),
            _ => {}
        }
    }
    // Facts.
    let mut names: BTreeSet<&String> = scan.reads.keys().collect();
    names.extend(scan.sets.keys());
    names.extend(scan.declares.keys());
    names.extend(scan.script_reads.keys());
    let mut facts = Vec::new();
    let mut ends = Vec::new();
    for name in names {
        let reads = scan.reads.get(name).cloned().unwrap_or_default();
        let script_reads = scan.script_reads.get(name).cloned().unwrap_or_default();
        let sets = scan.sets.get(name).cloned().unwrap_or_default();
        let declares = scan.declares.get(name).cloned().unwrap_or_default();
        let game = matches_game(name, game_facts);
        let outside = scan.from_game.get(name);
        if let (Some(((f, n), who)), true) = (outside, sets.is_empty() && !game) {
            if !reads.is_empty() {
                ends.push(LooseEnd {
                    severity: "note",
                    file: f.clone(),
                    line: *n,
                    message: format!("${name} waits for the game to set it: {who}"),
                });
            }
        } else if sets.is_empty() && !game {
            if let Some((f, n)) = reads.first() {
                let more = reads.len() - 1;
                ends.push(LooseEnd {
                    severity: "error",
                    file: f.clone(),
                    line: *n,
                    message: format!(
                        "${name} is waited for{} but nothing sets it ({}no <<set>>, script or \
                         stage)",
                        if more > 0 {
                            format!(
                                " here and in {more} more place{}",
                                if more > 1 { "s" } else { "" }
                            )
                        } else {
                            String::new()
                        },
                        if declares.is_empty() {
                            ""
                        } else {
                            "only a starting value; "
                        }
                    ),
                });
            }
        } else if reads.is_empty() && script_reads.is_empty() && !game {
            let (f, n) = sets
                .first()
                .or(declares.first())
                .cloned()
                .unwrap_or_default();
            ends.push(LooseEnd {
                severity: "note",
                file: f,
                line: n,
                message: format!("${name} is set but nothing reads it"),
            });
        }
        let mut read_by = reads;
        read_by.extend(script_reads);
        let mut set_by = sets;
        set_by.extend(declares);
        facts.push(FactUse {
            name: name.clone(),
            read_by,
            set_by,
            game: game || outside.is_some(),
        });
    }
    scan.ends.extend(ends);
    // Nodes nothing starts: not Start, a Greeting, a topic, an _Interrupted, gone to in its
    // file, started by a quest, or named in a script, quest or places file.
    for f in &yarn {
        let c = &compiled[f];
        let linked: BTreeSet<&str> = c
            .nodes
            .iter()
            .flat_map(|n| n.links.iter().map(|l| l.0.as_str()))
            .collect();
        let mut seen = BTreeSet::new();
        for n in &c.nodes {
            let t = n.title.as_str();
            if !seen.insert(t) {
                continue;
            }
            let entry = t == "Start"
                || t == "Greeting"
                || t == "Talk"
                || n.topic.is_some()
                || t.ends_with("_Interrupted")
                || linked.contains(t)
                || scan.started.contains(&(f.clone(), t.to_string()))
                || scan.other_text.contains(&format!("\"{t}\""));
            if !entry {
                scan.end(
                    "note",
                    f,
                    n.line,
                    format!("node {t}: nothing starts it or goes to it"),
                );
            }
        }
    }
    scan.ends.sort_by(|a, b| {
        (a.severity != "error", &a.file, a.line).cmp(&(b.severity != "error", &b.file, b.line))
    });
    Report {
        ends: scan.ends,
        facts,
        files: yarn.len() + quest_files.len(),
    }
}

/// The game's facts as `story.loose_ends` sees them: `rpg.facts`'s names (and their kinds:
/// `has_*` for `has_rope`) when the game has it, else [`GAME_FACTS`].
pub fn game_facts(world: &mut bevy_ecs::world::World) -> Vec<String> {
    let has = world
        .get_resource::<engine_core::registry::ApiRegistry>()
        .is_some_and(|r| r.get("rpg.facts").is_some());
    let mut out: Vec<String> = GAME_FACTS.iter().map(|s| s.to_string()).collect();
    if has
        && let Ok(f) = engine_core::registry::call_api(world, "rpg.facts", json!({}))
        && let Some(m) = f.get("facts").and_then(Json::as_object)
    {
        for k in m.keys() {
            out.push(k.clone());
            if let Some((kind, _)) = k.split_once('_') {
                out.push(format!("{kind}_*"));
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

pub(crate) fn register(app: &mut engine_core::App) {
    app.register_api(
        "story.loose_ends",
        "Checks the story's files against each other: a fact a quest or conversation waits \
         for that nothing sets (no <<set>>, script, quest or stage, and not the game's), a \
         scene or talk in a file or node that isn't there, a place, role, quest or script \
         named that isn't (errors); a fact set that nothing reads, a node nothing starts \
         (notes). Returns {errors, notes, ends: [{severity, file, line, message}], facts: \
         [{name, read_by, set_by, game}]}.",
        "{}",
        |world, _args| {
            let root = crate::scripts_root(world);
            let game = game_facts(world);
            Ok(loose_ends(&root, &game).to_json())
        },
    );
}
