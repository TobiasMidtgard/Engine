//! The Records tab's model: every record after the load order (engine_world's records, E1) and
//! every quest file as a record of kind "quest", the links between them (a field named after a
//! kind, `"item": "pitchfork"`, or a `"kind.id"` reference anywhere in a text), where each one
//! is used (the Creation Kit's Use Info), the links that point nowhere, and writing an edit back
//! into one file: the active file of the Creation Kit, a plugin by default, so the records the
//! wiki makes stay as made, as xEdit's "copy as override" does.
//!
//! Files are changed with [`crate::ojson`], so a one-field edit is a one-line change.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use engine::world::records::{Conflict, Records};
use serde_json::{Map, Value};

use crate::ojson::{self, OJson};

/// The plugin edits go to unless another file is made active.
pub const EDITOR_PLUGIN: &str = "plugins/editor.json";

/// Kinds that are people: quests' givers and "reach" targets are looked up among them by name.
pub const PEOPLE_KINDS: [&str; 4] = ["person", "npc", "character", "villager"];

/// Field names that point at another kind under a name of their own.
const ALIASES: [(&str, &str); 6] = [
    ("list", "loot"),
    ("lists", "loot"),
    ("loot_list", "loot"),
    ("people", "person"),
    ("perk_skill", "skill"),
    ("opening", "quest"),
];

/// Fields of a quest that name a person by name or id.
const PERSON_FIELDS: [&str; 4] = ["giver", "reach", "speaker", "talk_to"];

/// One record: from the records (with the files that made it) or a quest file.
#[derive(Debug, Clone, PartialEq)]
pub struct Rec {
    pub kind: String,
    pub id: String,
    pub data: Map<String, Value>,
    /// Files that defined or changed it, in load order (relative to the records root).
    pub sources: Vec<String>,
    /// For each top-level field, the file whose value it has.
    pub field_sources: BTreeMap<String, String>,
    /// A quest's own file (quests are not in the load order: their file is their record).
    pub quest_file: Option<String>,
}

impl Rec {
    pub fn reference(&self) -> String {
        format!("{}.{}", self.kind, self.id)
    }

    /// Its name for people: the "name" or "title" field, else the id.
    pub fn label(&self) -> String {
        ["name", "title"]
            .iter()
            .find_map(|f| self.data.get(*f).and_then(Value::as_str))
            .map_or_else(|| self.id.clone(), str::to_string)
    }

    pub fn defined_in(&self) -> &str {
        self.sources.first().map_or("", String::as_str)
    }
}

/// A link from a record (or a file) to a record.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    /// `"kind.id"` of the record it's in, or a file path for scenes and scripts.
    pub from: String,
    /// Where: a JSON pointer in the record ("/kit/0/item"), or "line 12" in a file.
    pub at: String,
    pub kind: String,
    pub id: String,
    /// Whether the target exists.
    pub found: bool,
}

impl Link {
    pub fn target(&self) -> String {
        format!("{}.{}", self.kind, self.id)
    }
}

/// Every record and every link between them.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    /// By (kind, id).
    pub recs: BTreeMap<(String, String), Rec>,
    pub links: Vec<Link>,
    /// Links into each `"kind.id"`, as indices into `links`.
    pub used_by: HashMap<String, Vec<usize>>,
    /// Links out of each `"kind.id"`.
    pub uses: HashMap<String, Vec<usize>>,
    /// Load errors (the records' and the quest files').
    pub errors: Vec<String>,
    pub conflicts: Vec<Conflict>,
    /// The record files in load order.
    pub files: Vec<String>,
    /// Records that don't fit their kind's type (from the game's own reading of them), by ref.
    pub type_problems: BTreeMap<String, Vec<String>>,
    /// People's days read the way the NPC module reads them ([`crate::people_ui::day_problems`]).
    pub day_problems: BTreeMap<String, Vec<String>>,
}

impl Catalog {
    /// `texts`: other files that may name records (scenes, scripts), as (path, text).
    pub fn build(records: &Records, quests: Vec<Rec>, texts: &[(String, String)]) -> Self {
        let mut c = Catalog {
            errors: records.errors.clone(),
            conflicts: records.conflicts().to_vec(),
            files: records.files.clone(),
            ..Default::default()
        };
        for r in records.iter() {
            c.recs.insert(
                (r.kind.clone(), r.id.clone()),
                Rec {
                    kind: r.kind.clone(),
                    id: r.id.clone(),
                    data: r.data.clone(),
                    sources: r.sources.clone(),
                    field_sources: r.field_sources.clone(),
                    quest_file: None,
                },
            );
        }
        for q in quests {
            c.recs.insert((q.kind.clone(), q.id.clone()), q);
        }
        let kinds: BTreeSet<String> = c.recs.keys().map(|(k, _)| k.clone()).collect();
        let mut links = Vec::new();
        for rec in c.recs.values() {
            let from = rec.reference();
            for (k, v) in &rec.data {
                walk(
                    &c,
                    &kinds,
                    &from,
                    v,
                    &format!("/{}", escape(k)),
                    k,
                    &mut links,
                );
            }
        }
        for (path, text) in texts {
            for (n, line) in text.lines().enumerate() {
                for (token, quoted) in tokens(line) {
                    if let Some((kind, id, found)) = c.resolve_token(&kinds, &token)
                        && (found || quoted)
                    {
                        links.push(Link {
                            from: path.clone(),
                            at: format!("line {}", n + 1),
                            kind,
                            id,
                            found,
                        });
                    }
                }
            }
        }
        for (i, l) in links.iter().enumerate() {
            c.used_by.entry(l.target()).or_default().push(i);
            c.uses.entry(l.from.clone()).or_default().push(i);
        }
        c.links = links;
        c
    }

    pub fn get(&self, kind: &str, id: &str) -> Option<&Rec> {
        self.recs.get(&(kind.to_string(), id.to_string()))
    }

    pub fn by_ref(&self, reference: &str) -> Option<&Rec> {
        let (k, id) = reference.split_once('.')?;
        self.get(k, id)
    }

    /// The kinds present, with their counts.
    pub fn kinds(&self) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for (k, _) in self.recs.keys() {
            *out.entry(k.clone()).or_insert(0) += 1;
        }
        out
    }

    pub fn of_kind<'a>(&'a self, kind: &str) -> impl Iterator<Item = &'a Rec> + 'a {
        let kind = kind.to_string();
        self.recs
            .range((kind.clone(), String::new())..)
            .take_while(move |((k, _), _)| *k == kind)
            .map(|(_, r)| r)
    }

    /// Links that point nowhere.
    pub fn broken(&self) -> impl Iterator<Item = &Link> {
        self.links.iter().filter(|l| !l.found)
    }

    /// The id of `kind` a broken `id` most likely meant: the same but for case, `_` and `-`,
    /// or the nearest by edits (at most 2, and at most a third of its letters).
    pub fn suggest(&self, kind: &str, id: &str) -> Option<String> {
        let norm = |s: &str| s.to_lowercase().replace(['-', ' '], "_");
        let want = norm(id);
        let mut best: Option<(usize, String)> = None;
        for r in self.of_kind(kind) {
            let d = if norm(&r.id) == want {
                0
            } else {
                edits(&norm(&r.id), &want)
            };
            if d <= 2.min(want.chars().count() / 3) && best.as_ref().is_none_or(|b| d < b.0) {
                best = Some((d, r.id.clone()));
            }
        }
        best.map(|b| b.1)
    }

    /// Who uses `reference` (links into it).
    pub fn users(&self, reference: &str) -> Vec<&Link> {
        self.used_by
            .get(reference)
            .map(|v| v.iter().map(|&i| &self.links[i]).collect())
            .unwrap_or_default()
    }

    /// What `reference` links to.
    pub fn uses_of(&self, reference: &str) -> Vec<&Link> {
        self.uses
            .get(reference)
            .map(|v| v.iter().map(|&i| &self.links[i]).collect())
            .unwrap_or_default()
    }

    /// The conflicts on one record.
    pub fn conflicts_of(&self, kind: &str, id: &str) -> Vec<&Conflict> {
        self.conflicts
            .iter()
            .filter(|c| c.kind == kind && c.id == id)
            .collect()
    }

    fn people_kinds(&self) -> Vec<&'static str> {
        PEOPLE_KINDS
            .into_iter()
            .filter(|k| self.of_kind(k).next().is_some())
            .collect()
    }

    /// A person by id or name (any case), among the people kinds present.
    pub fn person(&self, name: &str) -> Option<&Rec> {
        let lower = name.to_lowercase();
        self.people_kinds().into_iter().find_map(|k| {
            self.get(k, name).or_else(|| {
                self.of_kind(k).find(|r| {
                    r.label().to_lowercase() == lower
                        || r.label().to_lowercase().split(' ').next() == Some(lower.as_str())
                        // The Talk tag quests look people up by.
                        || r.data.get("talk").and_then(Value::as_str) == Some(name)
                })
            })
        })
    }

    /// `"kind.id"` in a text: the kind is a known one, the id the longest one that exists.
    fn resolve_token(
        &self,
        kinds: &BTreeSet<String>,
        token: &str,
    ) -> Option<(String, String, bool)> {
        let (kind, rest) = token.split_once('.')?;
        if !kinds.contains(kind) || rest.is_empty() {
            return None;
        }
        // Ids may hold dots ("npc.mara.venn"); a sentence's full stop is not part of one.
        let mut id = rest.trim_end_matches('.');
        loop {
            if self.get(kind, id).is_some() {
                return Some((kind.to_string(), id.to_string(), true));
            }
            match id.rsplit_once('.') {
                Some((head, _)) => id = head,
                None => break,
            }
        }
        Some((
            kind.to_string(),
            rest.trim_end_matches('.').to_string(),
            false,
        ))
    }
}

/// A stable hash of a text (FNV-1a), for seeds.
pub fn hash_str(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

/// The kind a field named `field` points at, if any.
pub fn field_kind(field: &str, kinds: &BTreeSet<String>) -> Option<String> {
    if field == "id" || field == "kind" {
        return None;
    }
    let f = field.to_lowercase();
    if kinds.contains(&f) {
        return Some(f);
    }
    if let Some(one) = f.strip_suffix('s')
        && kinds.contains(one)
    {
        return Some(one.to_string());
    }
    ALIASES
        .iter()
        .find(|(a, _)| *a == f)
        .map(|(_, k)| k.to_string())
        .filter(|k| kinds.contains(k))
}

fn walk(
    c: &Catalog,
    kinds: &BTreeSet<String>,
    from: &str,
    v: &Value,
    path: &str,
    field: &str,
    out: &mut Vec<Link>,
) {
    match v {
        Value::String(s) if !s.is_empty() => {
            if let Some(kind) = field_kind(field, kinds)
                && !s.contains(' ')
            {
                // `"item": "item.hatchet"` names the same thing as `"item": "hatchet"`.
                let id = s.strip_prefix(&format!("{kind}.")).unwrap_or(s).to_string();
                // A person may be named by their Talk tag ("innkeeper").
                let person = PEOPLE_KINDS
                    .contains(&kind.as_str())
                    .then(|| c.person(&id))
                    .flatten();
                let (kind, id, found) = match person {
                    Some(p) => (p.kind.clone(), p.id.clone(), true),
                    None => (kind.clone(), id.clone(), c.get(&kind, &id).is_some()),
                };
                out.push(Link {
                    from: from.to_string(),
                    at: path.to_string(),
                    kind,
                    id,
                    found,
                });
                return;
            }
            if from.starts_with("quest.") && PERSON_FIELDS.contains(&field) {
                if let Some(p) = c.person(s) {
                    out.push(Link {
                        from: from.to_string(),
                        at: path.to_string(),
                        kind: p.kind.clone(),
                        id: p.id.clone(),
                        found: true,
                    });
                } else if !c.people_kinds().is_empty()
                    && !s.contains(' ')
                    && field != "reach"
                    && !s.starts_with('{')
                    && !s.starts_with('@')
                {
                    // A sentence ("The innkeeper") describes someone; an id names them. A
                    // "{giver}" or "@recipient" is a slot a board or errand fills in, and a
                    // place to reach may be any named thing in the world, not only a person.
                    out.push(Link {
                        from: from.to_string(),
                        at: path.to_string(),
                        kind: c.people_kinds()[0].to_string(),
                        id: s.clone(),
                        found: false,
                    });
                }
                return;
            }
            for (token, _) in tokens(s) {
                if let Some((kind, id, found)) = c.resolve_token(kinds, &token) {
                    out.push(Link {
                        from: from.to_string(),
                        at: path.to_string(),
                        kind,
                        id,
                        found,
                    });
                }
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                walk(c, kinds, from, item, &format!("{path}/{i}"), field, out);
            }
        }
        Value::Object(map) => {
            // An NPC call's arguments are its own words ("skills": "rookie" is a preset).
            let npc_call = map
                .get("api")
                .and_then(Value::as_str)
                .is_some_and(|a| a.starts_with("npc."));
            for (k, item) in map {
                if npc_call && k == "args" {
                    if let Value::Object(args) = item {
                        for (a, v) in args {
                            let at = format!("{path}/args/{}", escape(a));
                            walk(c, kinds, from, v, &at, "", out);
                        }
                    }
                    continue;
                }
                walk(
                    c,
                    kinds,
                    from,
                    item,
                    &format!("{path}/{}", escape(k)),
                    k,
                    out,
                );
            }
        }
        _ => {}
    }
}

/// Words with a dot in them (`item.hatchet`), and whether each stood inside quotes.
pub fn tokens(line: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut quoted = false;
    let mut word = String::new();
    let mut word_quoted = false;
    let flush = |word: &mut String, q: bool, out: &mut Vec<(String, bool)>| {
        let w = word.trim_end_matches('.');
        if w.contains('.') && !w.starts_with('.') {
            out.push((w.to_string(), q));
        }
        word.clear();
    };
    for ch in line.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' {
            if word.is_empty() {
                word_quoted = quoted;
            }
            word.push(ch);
        } else {
            flush(&mut word, word_quoted, &mut out);
            if ch == '"' || ch == '\'' {
                quoted = !quoted;
            }
        }
    }
    flush(&mut word, word_quoted, &mut out);
    out
}

// ------------------------------------------------------------------------- files

/// Where records load from: `RecordsConfig.root`, else the engine's asset root.
pub fn records_root(world: &engine::prelude::World) -> PathBuf {
    let cfg = world.get_resource::<engine::world::records::RecordsConfig>();
    match cfg.and_then(|c| c.root.clone()) {
        Some(r) => PathBuf::from(r),
        None => PathBuf::from(
            world
                .get_resource::<engine::prelude::EngineConfig>()
                .map_or_else(|| "assets".to_string(), |c| c.asset_root.clone()),
        ),
    }
}

/// The folders quests and scripts live in: `<root>/scripts` and each `<root>/<game>/scripts`.
pub fn script_folders(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![root.join("scripts")];
    if let Ok(entries) = std::fs::read_dir(root) {
        let mut games: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path().join("scripts"))
            .filter(|p| p.is_dir())
            .collect();
        games.sort();
        out.extend(games);
    }
    out.retain(|p| p.is_dir());
    out.dedup();
    out
}

/// Files under `dir` with one of `exts`, sorted.
pub fn files_with(dir: &Path, exts: &[&str]) -> Vec<PathBuf> {
    fn go(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                go(&p, exts, out);
            } else if p
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| exts.contains(&x))
            {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    go(dir, exts, &mut out);
    out.sort();
    out
}

pub fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Every `.quest` file under the script folders, as records of kind "quest".
pub fn load_quests(root: &Path) -> (Vec<Rec>, Vec<String>) {
    let mut out = Vec::new();
    let mut errors = Vec::new();
    for dir in script_folders(root) {
        for path in files_with(&dir, &["quest"]) {
            let file = rel(root, &path);
            let parsed = std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()));
            match parsed {
                Ok(Value::Object(mut data)) => {
                    let id = data
                        .remove("id")
                        .and_then(|v| v.as_str().map(str::to_string))
                        .unwrap_or_else(|| {
                            path.file_stem()
                                .map_or(String::new(), |s| s.to_string_lossy().into())
                        });
                    let field_sources = data.keys().map(|k| (k.clone(), file.clone())).collect();
                    out.push(Rec {
                        kind: "quest".into(),
                        id,
                        data,
                        sources: vec![file.clone()],
                        field_sources,
                        quest_file: Some(file),
                    });
                }
                Ok(_) => errors.push(format!("{file}: a quest file is one object")),
                Err(e) => errors.push(format!("{file}: {e}")),
            }
        }
    }
    (out, errors)
}

/// Text files that may name records: scripts and conversations, and the editor's scenes.
pub fn load_texts(root: &Path, scenes: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for dir in script_folders(root) {
        for p in files_with(&dir, &["yarn", "luau", "lua"]) {
            if let Ok(t) = std::fs::read_to_string(&p) {
                out.push((rel(root, &p), t));
            }
        }
    }
    for p in files_with(scenes, &["json"]) {
        if let Ok(t) = std::fs::read_to_string(&p) {
            out.push((p.to_string_lossy().replace('\\', "/"), t));
        }
    }
    out
}

/// A record's fields as one file has them (None: that file doesn't name it).
pub fn fields_in_file(root: &Path, file: &str, kind: &str, id: &str) -> Option<Map<String, Value>> {
    let text = std::fs::read_to_string(root.join(file)).ok()?;
    let doc = ojson::parse(&text).ok()?;
    if file.ends_with(".quest") {
        let mut v = doc.to_value();
        let m = v.as_object_mut()?;
        m.remove("id");
        return Some(m.clone());
    }
    let (default_kind, list) = entries(&doc)?;
    list.iter().find_map(|e| {
        matches(e, default_kind.as_deref(), kind, id).then(|| {
            let mut v = e.to_value();
            let m = v.as_object_mut()?;
            m.remove("kind");
            m.remove("id");
            Some(m.clone())
        })?
    })
}

fn entries(doc: &OJson) -> Option<(Option<String>, &Vec<OJson>)> {
    match doc {
        OJson::Arr(list) => Some((None, list)),
        OJson::Obj(_) => {
            let kind = doc.get("kind").and_then(OJson::as_str).map(str::to_string);
            match doc.get("records") {
                Some(OJson::Arr(list)) => Some((kind, list)),
                _ => None,
            }
        }
        _ => None,
    }
}

fn matches(e: &OJson, default_kind: Option<&str>, kind: &str, id: &str) -> bool {
    let k = e.get("kind").and_then(OJson::as_str).or(default_kind);
    k == Some(kind) && e.get("id").and_then(OJson::as_str) == Some(id)
}

/// What to do to one record in one file.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// Set these top-level fields (None removes the field; only the defining file can).
    Fields(Vec<(String, Option<Value>)>),
    /// A new record (or a whole copy) with these fields.
    Create(Map<String, Value>),
    /// Remove it: the file that defines it drops it (`defines`), a plugin says `"delete": true`.
    Delete { defines: bool },
}

/// Write one change to `file` (relative to `root`), making the file if it is new. A plugin
/// gets only the fields that change, kept in the record's entry beside the ones it already
/// set; the file's other text stays as it was.
pub fn write_change(
    root: &Path,
    file: &str,
    kind: &str,
    id: &str,
    change: &Change,
) -> Result<(), String> {
    let path = root.join(file);
    let text = std::fs::read_to_string(&path).ok();
    let indent = text.as_deref().map_or(1, ojson::indent_of);
    let mut doc = match &text {
        Some(t) => ojson::parse(t).map_err(|e| format!("{file}: {e}"))?,
        None if file.ends_with(".quest") => return Err(format!("{file} is missing")),
        None => OJson::Obj(vec![("records".into(), OJson::Arr(Vec::new()))]),
    };
    if file.ends_with(".quest") {
        apply_to_entry(&mut doc, change);
    } else {
        let default_kind = doc.get("kind").and_then(OJson::as_str).map(str::to_string);
        let list = match &mut doc {
            OJson::Arr(list) => list,
            OJson::Obj(_) => match doc.get_mut("records") {
                Some(OJson::Arr(list)) => list,
                _ => return Err(format!("{file}: no \"records\" list")),
            },
            _ => return Err(format!("{file}: not a records file")),
        };
        let at = list
            .iter()
            .position(|e| matches(e, default_kind.as_deref(), kind, id));
        let mut head = Vec::new();
        if default_kind.as_deref() != Some(kind) {
            head.push(("kind".to_string(), OJson::Str(kind.to_string())));
        }
        head.push(("id".to_string(), OJson::Str(id.to_string())));
        match (at, change) {
            (Some(i), Change::Delete { defines: true }) => {
                list.remove(i);
            }
            (Some(i), Change::Delete { .. }) => {
                list[i] = OJson::Obj(head);
                list[i].set("delete", OJson::Bool(true));
            }
            (None, Change::Delete { .. }) => {
                let mut e = OJson::Obj(head);
                e.set("delete", OJson::Bool(true));
                list.push(e);
            }
            (Some(i), _) => {
                // A record a plugin deleted and the editor brings back.
                list[i].remove("delete");
                apply_to_entry(&mut list[i], change);
            }
            (None, _) => {
                let mut e = OJson::Obj(head);
                apply_to_entry(&mut e, change);
                list.push(e);
            }
        }
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, doc.print(indent) + "\n").map_err(|e| format!("{file}: {e}"))
}

fn apply_to_entry(e: &mut OJson, change: &Change) {
    match change {
        Change::Fields(fields) => {
            for (k, v) in fields {
                match v {
                    Some(v) => {
                        let old = e.get(k).cloned();
                        e.set(k, OJson::from_value(v, old.as_ref()));
                    }
                    None => {
                        e.remove(k);
                    }
                }
            }
        }
        Change::Create(fields) => {
            if let OJson::Obj(f) = e {
                f.retain(|(k, _)| k == "kind" || k == "id");
            }
            for (k, v) in fields {
                e.set(k, OJson::from_value(v, None));
            }
        }
        Change::Delete { .. } => {}
    }
}

/// The top-level fields that differ between `before` and `after` (None: removed).
pub fn delta(
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) -> Vec<(String, Option<Value>)> {
    let mut out: Vec<(String, Option<Value>)> = after
        .iter()
        .filter(|(k, v)| before.get(*k) != Some(*v))
        .map(|(k, v)| (k.clone(), Some(v.clone())))
        .collect();
    out.extend(
        before
            .keys()
            .filter(|k| !after.contains_key(*k))
            .map(|k| (k.clone(), None)),
    );
    out
}

/// Add `file` to `plugins/load_order.txt` if it is a plugin not listed yet. True if added.
pub fn ensure_loaded(root: &Path, file: &str) -> Result<bool, String> {
    let Some(name) = file.strip_prefix("plugins/") else {
        return Ok(false);
    };
    let order = root.join("plugins").join("load_order.txt");
    let text = std::fs::read_to_string(&order).unwrap_or_default();
    if text
        .lines()
        .any(|l| l.split('#').next().unwrap_or("").trim() == name)
    {
        return Ok(false);
    }
    let mut text = text;
    if text.is_empty() {
        text.push_str("# Plugins, loaded in this order after records/ (later files win).\n");
    } else if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(name);
    text.push('\n');
    std::fs::create_dir_all(order.parent().unwrap_or(root)).map_err(|e| e.to_string())?;
    std::fs::write(&order, text).map_err(|e| e.to_string())?;
    Ok(true)
}

/// The command line "play from here" runs the game with, for a record.
pub fn play_args(rec: &Rec) -> Option<Vec<String>> {
    let id = rec.id.clone();
    let args = match rec.kind.as_str() {
        "origin" => vec!["--origin".into(), id],
        "quest" => vec!["--quest".into(), id],
        "item" => vec!["--give".into(), id],
        k if PEOPLE_KINDS.contains(&k) => vec!["--near".into(), id],
        _ => return None,
    };
    Some(args)
}

/// The fields a kind's table shows beside id and name: the scalar fields most of its records
/// have, short ones first (Unreal's Data Table shows every column; a 40-field record doesn't fit).
pub fn table_columns<'a>(recs: impl Iterator<Item = &'a Rec>, max: usize) -> Vec<String> {
    let mut count: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut n = 0;
    for r in recs {
        n += 1;
        for (k, v) in &r.data {
            if matches!(k.as_str(), "name" | "title") {
                continue;
            }
            let len = match v {
                Value::String(s) => s.chars().count(),
                Value::Number(_) | Value::Bool(_) => 4,
                Value::Array(a) => 6 * a.len().max(1),
                Value::Object(_) => continue,
                Value::Null => continue,
            };
            let e = count.entry(k).or_insert((0, 0));
            e.0 += 1;
            e.1 += len;
        }
    }
    let mut cols: Vec<(&str, usize, usize)> = count
        .into_iter()
        .filter(|(_, (c, len))| *c * 3 >= n && len / c <= 32)
        .map(|(k, (c, len))| (k, c, len / c))
        .collect();
    // Most common first; among those, the shorter.
    cols.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)).then(a.0.cmp(b.0)));
    cols.into_iter()
        .take(max)
        .map(|(k, ..)| k.to_string())
        .collect()
}

/// A short text for a value in a table cell.
pub fn cell_text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| match x {
                Value::String(s) => s.clone(),
                Value::Object(o) => o
                    .values()
                    .find_map(Value::as_str)
                    .map_or("{…}".into(), str::to_string),
                other => other.to_string(),
            })
            .collect::<Vec<_>>()
            .join(", "),
        Some(other) => other.to_string(),
    }
}

/// Levenshtein distance: the fewest letters added, removed or changed to turn `a` into `b`.
pub fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let here = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != *cb))
                .min(row[j] + 1)
                .min(here + 1);
            prev = here;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("editor-records-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("records")).unwrap();
        dir
    }

    fn catalog() -> Catalog {
        let mut r = Records::default();
        r.apply(
            "records/items.json",
            json!({"kind": "item", "records": [
                {"id": "pitchfork", "name": "Pitchfork", "weight_kg": 2.5},
                {"id": "hatchet", "name": "Hatchet"},
            ]}),
        );
        r.apply(
            "records/origins.json",
            json!({"kind": "origin", "records": [
                {"id": "valley_hand", "name": "Valley hand", "skills": ["athletics"],
                 "kit": [{"item": "pitchfork"}, {"item": "scythe"}]},
            ]}),
        );
        r.apply(
            "records/loot.json",
            json!({"kind": "loot", "records": [
                {"id": "shed", "entries": [{"item": "hatchet"}, {"list": "nowhere"}]},
            ]}),
        );
        r.apply(
            "records/people.json",
            json!({"kind": "person", "records": [
                {"id": "ostrow", "name": "Ostrow", "origin": "valley_hand", "items": ["hatchet"],
                 "talk": "farmer"},
            ]}),
        );
        r.apply(
            "records/skills.json",
            json!({"kind": "skill", "records": [{"id": "athletics"}]}),
        );
        let quest = Rec {
            kind: "quest".into(),
            id: "board_and_bed".into(),
            data: json!({"giver": "Ostrow", "stages": [{"objectives": [
                {"reach": "Ostrow"}, {"on": {"when": "event(\"item\") == \"item.hatchet\""}},
                {"on": {"when": "\"item.no_such\""}}]},
                // A Talk tag, a sentence about someone, an NPC call's preset.
                {"do": [{"person": "farmer"}, {"talk_to": "A fisherman on the jetty"},
                        {"api": "npc.spawn", "args": {"skills": "rookie"}}]}]})
            .as_object()
            .unwrap()
            .clone(),
            sources: vec!["rpg/scripts/quests/board_and_bed.quest".into()],
            field_sources: BTreeMap::new(),
            quest_file: Some("rpg/scripts/quests/board_and_bed.quest".into()),
        };
        let texts = vec![(
            "scripts/farm.luau".to_string(),
            "local it = item.hatchet -- a variable\nrpg.give(\"item.pitchfork\")\nlet x = \"item.gone\"".to_string(),
        )];
        Catalog::build(&r, vec![quest], &texts)
    }

    #[test]
    fn links_found_by_field_names_and_references() {
        let c = catalog();
        let users: Vec<String> = c
            .users("item.hatchet")
            .iter()
            .map(|l| format!("{} {}", l.from, l.at))
            .collect();
        assert!(
            users.contains(&"loot.shed /entries/0/item".to_string()),
            "{users:?}"
        );
        assert!(
            users.contains(&"person.ostrow /items/0".to_string()),
            "{users:?}"
        );
        assert!(
            users.contains(&"quest.board_and_bed /stages/0/objectives/1/on/when".to_string()),
            "{users:?}"
        );
        // Unquoted `item.hatchet` in a script is a variable's field, but it exists: a use.
        assert!(
            users.contains(&"scripts/farm.luau line 1".to_string()),
            "{users:?}"
        );
        let ostrow: Vec<String> = c
            .users("person.ostrow")
            .iter()
            .map(|l| l.at.clone())
            .collect();
        assert_eq!(
            ostrow,
            [
                "/giver",
                "/stages/0/objectives/0/reach",
                "/stages/1/do/0/person"
            ]
        );
        let broken: Vec<String> = c
            .broken()
            .map(|l| format!("{} {}", l.from, l.target()))
            .collect();
        // No link from the fisherman sentence or from the NPC call's "skills": "rookie".
        assert_eq!(
            broken,
            [
                "loot.shed loot.nowhere",
                "origin.valley_hand item.scythe",
                "quest.board_and_bed item.no_such",
                "scripts/farm.luau item.gone",
            ]
        );
        assert_eq!(c.users("origin.valley_hand").len(), 1);
    }

    #[test]
    fn slots_and_world_things_are_not_broken_links_and_typos_get_a_suggestion() {
        let c = catalog();
        let mut r = Records::default();
        r.apply(
            "records/people.json",
            json!({"kind": "person", "records": [{"id": "ostrow", "name": "Ostrow"}]}),
        );
        let quest = Rec {
            kind: "quest".into(),
            id: "letter".into(),
            data: json!({"giver": "{giver}", "stages": [{"objectives": [
                {"reach": "@recipient"}, {"reach": "Drawbridge"}, {"talk_to": "ostrwo"}]}]})
            .as_object()
            .unwrap()
            .clone(),
            sources: Vec::new(),
            field_sources: BTreeMap::new(),
            quest_file: Some("rpg/scripts/quests/letter.quest".into()),
        };
        let q = Catalog::build(&r, vec![quest], &[]);
        let broken: Vec<String> = q.broken().map(Link::target).collect();
        assert_eq!(broken, ["person.ostrwo"]);
        assert_eq!(q.suggest("person", "ostrwo").as_deref(), Some("ostrow"));
        assert_eq!(c.suggest("item", "Hatchet").as_deref(), Some("hatchet"));
        assert_eq!(c.suggest("item", "hatchit").as_deref(), Some("hatchet"));
        assert_eq!(c.suggest("item", "no_such"), None);
        assert_eq!(edits("kitten", "sitting"), 3);
    }

    #[test]
    fn a_plugin_gets_only_the_changed_fields_and_the_master_keeps_its_text() {
        let root = temp("write");
        let master = "{\n \"kind\": \"item\",\n \"records\": [\n  {\n   \"id\": \"pitchfork\",\n   \"name\": \"Pitchfork\",\n   \"weight_kg\": 2.50\n  }\n ]\n}\n";
        std::fs::write(root.join("records/items.json"), master).unwrap();
        let before = fields_in_file(&root, "records/items.json", "item", "pitchfork").unwrap();
        let mut after = before.clone();
        after.insert("weight_kg".into(), json!(3.0));
        after.insert("damage".into(), json!(9));
        let d = delta(&before, &after);
        write_change(
            &root,
            EDITOR_PLUGIN,
            "item",
            "pitchfork",
            &Change::Fields(d),
        )
        .unwrap();
        assert!(ensure_loaded(&root, EDITOR_PLUGIN).unwrap());
        assert!(!ensure_loaded(&root, EDITOR_PLUGIN).unwrap(), "listed once");
        let loaded = Records::load(&root);
        let r = loaded.get("item", "pitchfork").unwrap();
        assert_eq!(r.data["weight_kg"], json!(3.0));
        assert_eq!(r.data["name"], "Pitchfork");
        assert_eq!(r.field_sources["damage"], EDITOR_PLUGIN);
        assert_eq!(
            std::fs::read_to_string(root.join("records/items.json")).unwrap(),
            master
        );
        // The master: one field changes, the rest of the text stays.
        write_change(
            &root,
            "records/items.json",
            "item",
            "pitchfork",
            &Change::Fields(vec![("name".into(), Some(json!("Hay fork")))]),
        )
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("records/items.json")).unwrap(),
            master.replace("\"Pitchfork\"", "\"Hay fork\"")
        );
        // New, then deleted by a plugin, then by its own file.
        let mut f = Map::new();
        f.insert("name".into(), json!("Scythe"));
        write_change(
            &root,
            "records/items.json",
            "item",
            "scythe",
            &Change::Create(f),
        )
        .unwrap();
        write_change(
            &root,
            EDITOR_PLUGIN,
            "item",
            "hatchet",
            &Change::Delete { defines: false },
        )
        .unwrap();
        let loaded = Records::load(&root);
        assert_eq!(loaded.get("item", "scythe").unwrap().data["name"], "Scythe");
        write_change(
            &root,
            "records/items.json",
            "item",
            "scythe",
            &Change::Delete { defines: true },
        )
        .unwrap();
        assert!(Records::load(&root).get("item", "scythe").is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn tables_show_common_short_fields() {
        let c = catalog();
        let cols = table_columns(c.of_kind("item"), 4);
        assert_eq!(cols, ["weight_kg"]);
        assert_eq!(cell_text(Some(&json!(["a", {"item": "b"}]))), "a, b");
        assert_eq!(
            tokens("x \"item.a\" item.b. 3.5"),
            [
                ("item.a".to_string(), true),
                ("item.b".to_string(), false),
                ("3.5".to_string(), false),
            ]
        );
        let ostrow = c.get("person", "ostrow").unwrap();
        assert_eq!(play_args(ostrow).unwrap(), ["--near", "ostrow"]);
    }
}
