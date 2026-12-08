//! Mods for the story (the RPG gap plan's E13, scripting-research.md §42).
//!
//! A mod is a plugin of the records' load order (engine_world::records: `plugins/load_order.txt`,
//! one `name.json` a line, `# name.json` switched off). Its story is the folder beside it,
//! `plugins/<name>/`, laid out as the game's asset folder is: the RPG's scripts are
//! `rpg/scripts`, so a mod's quests for it are in `plugins/<name>/rpg/scripts/quests/`. A plugin
//! with no story has no folder; one that is only a story still names `name.json` in the load
//! order (`[]`, no records).
//!
//! The game's scripts folder and each mod's are layers, in load order, the last loaded winning.
//! Every story file is read through them ([`files`], [`read`]): a file only a mod has is added; a
//! file several layers have is merged by what it holds, so two mods changing different things in
//! one file both take effect (Content Patcher's `Fields` rather than its whole `Entries`;
//! RimWorld's patches rather than whole defs):
//!
//! * `.yarn`: by node. A mod's node replaces the node of that title where it stands; a new title
//!   comes after them; a node with the header `mod: delete` takes it out.
//! * `.quest`: field by field, as records are (objects merge, other values are replaced); its
//!   `stages` by `id` (a stage merges into the stage of that id, a new one is added, one with
//!   `"delete": true` is taken out).
//! * `.places`: its places by `id`, the same way.
//! * `strings/*.csv`: rows by line id.
//! * anything else (`.luau`, `.film`): the last layer's file, whole.
//!
//! Adding is the safe way, as Oblivion's modders learned: a new topic is a new file in
//! `dialogue/shared/`, and a change goes to the one node or field it changes. [`report`] says
//! what each mod adds and changes, what two mods both change (the last loaded wins: xEdit's
//! conflict winner and losers), changes identical to what they replace, changes that put back the
//! game's own after an earlier mod changed it, and what couldn't be read.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock};
use std::time::SystemTime;

use bevy_ecs::prelude::*;
use serde_json::{Value as Json, json};

/// The game's own layer's name.
pub const GAME: &str = "game";
/// The header that takes a node out (`mod: delete`).
const DELETE_HEADER: &str = "mod";

/// One layer of story files: the game's scripts folder, or a mod's.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    pub dir: PathBuf,
}

/// The mods' layers over each scripts folder (pure readers like [`files`] take only the
/// folder).
static MOUNTS: LazyLock<RwLock<HashMap<PathBuf, Vec<Layer>>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

/// A plugin in the load order, and its story.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct ModEntry {
    /// The plugin's name without `.json`.
    pub name: String,
    /// Not switched off (`# name.json`).
    pub on: bool,
    /// Its story folder (for this game's scripts).
    pub dir: PathBuf,
    /// It has one.
    pub story: bool,
}

/// Where mods come from, and the load order as last read.
#[derive(Resource, Clone, Debug, Default)]
pub struct StoryMods {
    /// The plugins folder (default: the asset root's `plugins/`, or the records' own root).
    pub plugins: Option<PathBuf>,
    /// The scripts folder's path inside a mod (default: the scripts folder's path in the asset
    /// root, `rpg/scripts`; "" when the scripts folder is elsewhere).
    pub sub: Option<String>,
    pub order: Vec<ModEntry>,
    /// Problems with the load order (a mod named twice).
    pub errors: Vec<String>,
    checked: f64,
    /// Changes whenever the layers do.
    pub version: u64,
}

// ------------------------------------------------------------------------------- layers

/// The mods' layers over `root`, in load order (none: the game's files alone).
pub fn mods_of(root: &Path) -> Vec<Layer> {
    MOUNTS
        .read()
        .ok()
        .and_then(|m| m.get(root).cloned())
        .unwrap_or_default()
}

/// The layers over `root`: the game's folder, then each mod's in load order.
pub fn layers(root: &Path) -> Vec<Layer> {
    let mut out = vec![Layer {
        name: GAME.into(),
        dir: root.to_path_buf(),
    }];
    out.extend(mods_of(root));
    out
}

/// Sets the mods' layers over `root` (what [`refresh`] does from the load order); true if they
/// changed.
pub fn mount(root: &Path, mods: Vec<Layer>) -> bool {
    let Ok(mut m) = MOUNTS.write() else {
        return false;
    };
    let was = m.get(root).cloned().unwrap_or_default();
    if was == mods {
        return false;
    }
    if mods.is_empty() {
        m.remove(root);
    } else {
        m.insert(root.to_path_buf(), mods);
    }
    true
}

/// Every file with `ext` under `folder` ("" for all) in any layer, as paths relative to the
/// layer (the same path in each: the game's `quests/x.quest` and a mod's are one file), sorted.
pub fn files(root: &Path, folder: &str, ext: &str) -> Vec<String> {
    let mut out = BTreeSet::new();
    for l in layers(root) {
        walk(&l.dir.join(folder), &l.dir, Some(ext), &mut out);
    }
    out.into_iter().collect()
}

fn walk(dir: &Path, base: &Path, ext: Option<&str>, out: &mut BTreeSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, base, ext, out);
        } else if ext.is_none_or(|x| p.extension().is_some_and(|e| e == x))
            && let Ok(rel) = p.strip_prefix(base)
        {
            out.insert(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// The layers that have `rel`, in load order: (layer, its file).
pub fn sources(root: &Path, rel: &str) -> Vec<(String, PathBuf)> {
    layers(root)
        .into_iter()
        .map(|l| (l.name, l.dir.join(rel)))
        .filter(|(_, p)| p.is_file())
        .collect()
}

/// Whether any layer has `rel`.
pub fn exists(root: &Path, rel: &str) -> bool {
    layers(root).iter().any(|l| l.dir.join(rel).is_file())
}

/// When `rel` last changed in any layer, and a number that changes with its layers (a mod
/// switched on or off changes it even when no file's time does).
pub fn stamp(root: &Path, rel: &str) -> Option<(SystemTime, u64)> {
    let src = sources(root, rel);
    let one = |p: &Path| {
        let m = std::fs::metadata(p).ok()?;
        Some((m.modified().ok()?, m.len()))
    };
    match src.as_slice() {
        [] => None,
        [(name, p)] if name == GAME => one(p),
        _ => {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            let mut newest = SystemTime::UNIX_EPOCH;
            for (name, p) in &src {
                let s = one(p);
                name.hash(&mut h);
                s.hash(&mut h);
                if let Some((t, _)) = s {
                    newest = newest.max(t);
                }
            }
            Some((newest, h.finish()))
        }
    }
}

/// The file a change to `rel` belongs in: the last layer that has it (a mod's change stays in
/// the mod), else the game's.
pub fn real_path(root: &Path, rel: &str) -> PathBuf {
    sources(root, rel)
        .pop()
        .map_or_else(|| root.join(rel), |(_, p)| p)
}

/// `rel`'s text, every layer's changes merged in load order.
pub fn read(root: &Path, rel: &str) -> Result<String, String> {
    let src = sources(root, rel);
    match src.as_slice() {
        [] => Err(format!("{rel}: there is no such file")),
        [(_, p)] => std::fs::read_to_string(p).map_err(|e| format!("{rel}: {e}")),
        _ => {
            let m = merge(rel, &texts(&src));
            for e in &m.errors {
                tracing::warn!(target: "story.mods", "{e}");
            }
            Ok(m.text)
        }
    }
}

fn texts(src: &[(String, PathBuf)]) -> Vec<(String, String)> {
    src.iter()
        .filter_map(|(n, p)| std::fs::read_to_string(p).ok().map(|t| (n.clone(), t)))
        .collect()
}

// ------------------------------------------------------------------------------- merging

/// What a layer did to one thing in a file (a node, a stage's field, a place, a row).
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Change {
    pub layer: String,
    /// The node's title, the field's path (`stages.job.objectives`), the place's or row's id;
    /// "" for the whole file.
    pub key: String,
    /// "adds", "changes", "deletes", "same" (identical to what it replaces) or "reverts" (puts
    /// back the game's own after an earlier mod changed it).
    pub kind: &'static str,
}

/// A file with its layers merged: the text, what each layer did, and what couldn't be merged.
#[derive(Clone, Debug, Default)]
pub struct Merged {
    pub text: String,
    pub changes: Vec<Change>,
    pub errors: Vec<String>,
}

/// Merges the layers' texts of `rel` (the first is the one the others change).
pub fn merge(rel: &str, layers: &[(String, String)]) -> Merged {
    let Some((first, rest)) = layers.split_first() else {
        return Merged::default();
    };
    let ext = rel.rsplit('.').next().unwrap_or("");
    match ext {
        "yarn" => merge_yarn(rel, first, rest),
        "quest" => merge_json(rel, first, rest, &["stages"], false),
        "places" => merge_json(rel, first, rest, &["places"], true),
        "csv" if rel.starts_with(crate::translate::STRINGS_FOLDER) => merge_rows(rel, first, rest),
        _ => {
            let text = &layers[layers.len() - 1].1;
            let changes = rest
                .iter()
                .map(|(n, _)| Change {
                    layer: n.clone(),
                    key: String::new(),
                    kind: "changes",
                })
                .collect();
            Merged {
                text: text.clone(),
                changes,
                errors: Vec::new(),
            }
        }
    }
}

/// Tracks each key's value as the game has it and as each layer leaves it, to tell a change
/// from one identical to what it replaces, and one that puts back the game's own.
#[derive(Default)]
struct Track {
    game: HashMap<String, Json>,
    changed_by_mod: HashMap<String, bool>,
    changes: Vec<Change>,
}

impl Track {
    fn note(&mut self, layer: &str, key: String, before: Option<&Json>, after: Option<&Json>) {
        let kind = match (before, after) {
            (None, None) => return,
            (None, Some(_)) => "adds",
            (Some(_), None) => "deletes",
            (Some(b), Some(a)) if b == a => "same",
            (Some(_), Some(a)) => {
                if self.changed_by_mod.get(&key) == Some(&true) && self.game.get(&key) == Some(a) {
                    "reverts"
                } else {
                    "changes"
                }
            }
        };
        if kind != "same" && layer != GAME {
            self.changed_by_mod.insert(key.clone(), true);
        }
        self.changes.push(Change {
            layer: layer.into(),
            key,
            kind,
        });
    }
}

// ---- yarn

/// A `.yarn` file's pieces: each node (what comes before its headers: comments, the file's
/// tags; the node from its headers through `===`; its key; a `mod: delete` header), and what
/// follows the last.
struct Block {
    lead: String,
    node: String,
    key: Option<String>,
    delete: bool,
}

/// A node's key: its title, and in a node group (several nodes of one title, told apart by
/// their `when:` headers) its conditions too: `Greeting when quest_stage("x") == "job"`.
pub fn node_key_of(title: &str, when: &[String]) -> String {
    let when: Vec<&str> = when
        .iter()
        .map(|w| w.trim())
        .filter(|w| !w.is_empty())
        .collect();
    if when.is_empty() {
        title.to_string()
    } else {
        format!("{title} when {}", when.join(" and "))
    }
}

fn yarn_blocks(text: &str) -> (Vec<Block>, String) {
    let mut out = Vec::new();
    let mut lead = String::new();
    let mut node = String::new();
    let mut title = None;
    let mut when = Vec::new();
    let mut delete = false;
    let mut in_body = false;
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if !in_body
            && node.is_empty()
            && (t.is_empty() || t.starts_with("//") || t.starts_with('#'))
        {
            lead.push_str(line);
            continue;
        }
        node.push_str(line);
        if !in_body {
            if t == "---" {
                in_body = true;
            } else if let Some((k, v)) = t.split_once(':') {
                let (k, v) = (k.trim(), v.trim());
                if k == "title" {
                    title = Some(v.to_string());
                } else if k == "when" {
                    when.push(v.to_string());
                } else if k == DELETE_HEADER && v == "delete" {
                    delete = true;
                }
            }
        } else if t == "===" {
            out.push(Block {
                lead: std::mem::take(&mut lead),
                node: std::mem::take(&mut node),
                key: title.take().map(|t: String| node_key_of(&t, &when)),
                delete,
            });
            when.clear();
            delete = false;
            in_body = false;
        }
    }
    lead.push_str(&node);
    (out, lead)
}

/// A node's text compared without its spacing.
fn node_text(text: &str) -> Json {
    json!(
        text.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    )
}

fn merge_yarn(rel: &str, first: &(String, String), rest: &[(String, String)]) -> Merged {
    let (mut blocks, mut tail) = yarn_blocks(&first.1);
    let mut track = Track::default();
    let mut errors = Vec::new();
    for b in &blocks {
        if let Some(k) = &b.key {
            track.game.insert(k.clone(), node_text(&b.node));
        }
    }
    if first.0 != GAME {
        track.changes.push(Change {
            layer: first.0.clone(),
            key: String::new(),
            kind: "adds",
        });
    }
    for (layer, text) in rest {
        let (theirs, _) = yarn_blocks(text);
        for b in theirs {
            let Some(key) = b.key.clone() else {
                continue;
            };
            let at = blocks
                .iter()
                .position(|x| x.key.as_deref() == Some(key.as_str()));
            let before = at.map(|i| node_text(&blocks[i].node));
            if b.delete {
                match at {
                    Some(i) => {
                        // What stood before it (comments, the file's tags) stays.
                        let gone = blocks.remove(i);
                        match blocks.get_mut(i) {
                            Some(next) => next.lead.insert_str(0, &gone.lead),
                            None => tail.insert_str(0, &gone.lead),
                        }
                        track.note(layer, key, before.as_ref(), None);
                    }
                    None => errors.push(format!(
                        "{layer}: {rel}: there is no node {key} to take out"
                    )),
                }
                continue;
            }
            let after = node_text(&b.node);
            track.note(layer, key, before.as_ref(), Some(&after));
            match at {
                Some(i) => blocks[i].node = b.node,
                None => {
                    // A file's last node may end without a line break.
                    if let Some(last) = blocks.last_mut()
                        && !last.node.ends_with('\n')
                    {
                        last.node.push('\n');
                    }
                    blocks.push(Block {
                        lead: if blocks.is_empty() {
                            String::new()
                        } else {
                            "\n".into()
                        },
                        ..b
                    });
                }
            }
        }
    }
    let mut out: String = blocks.into_iter().map(|b| b.lead + &b.node).collect();
    out.push_str(&tail);
    Merged {
        text: out,
        changes: track.changes,
        errors,
    }
}

// ---- json (quests, places)

/// Whole-line `//` comments blanked (as the places and films readers allow).
fn strip_comments(text: &str) -> String {
    text.lines()
        .map(|l| {
            if l.trim_start().starts_with("//") {
                ""
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn merge_json(
    rel: &str,
    first: &(String, String),
    rest: &[(String, String)],
    keyed: &[&str],
    places: bool,
) -> Merged {
    let parse = |layer: &str, text: &str| -> Result<Json, String> {
        let mut v: Json = serde_json::from_str(&strip_comments(text))
            .map_err(|e| format!("{layer}: {rel}: {e}"))?;
        // A places file may be a bare list.
        if places && v.is_array() {
            v = json!({ "places": v });
        }
        Ok(v)
    };
    let mut errors = Vec::new();
    let mut base = match parse(&first.0, &first.1) {
        Ok(v) => v,
        Err(e) => {
            // The game's own file is broken: it is read (and its error shown) as it is.
            return Merged {
                text: first.1.clone(),
                changes: Vec::new(),
                errors: vec![e],
            };
        }
    };
    let mut track = Track::default();
    flatten(&base, "", keyed, &mut track.game);
    if first.0 != GAME {
        track.changes.push(Change {
            layer: first.0.clone(),
            key: String::new(),
            kind: "adds",
        });
    }
    for (layer, text) in rest {
        match parse(layer, text) {
            Ok(patch) => merge_value(&mut base, &patch, "", keyed, layer, &mut track),
            Err(e) => errors.push(e),
        }
    }
    Merged {
        text: serde_json::to_string_pretty(&base).unwrap_or_default(),
        changes: track.changes,
        errors,
    }
}

/// Every key the merge can change, with the game's value (for "reverts").
fn flatten(v: &Json, path: &str, keyed: &[&str], out: &mut HashMap<String, Json>) {
    let Json::Object(o) = v else {
        return;
    };
    for (k, x) in o {
        let p = join(path, k);
        match x {
            Json::Array(list) if path.is_empty() && keyed.contains(&k.as_str()) => {
                for item in list {
                    if let Some(id) = item.get("id").and_then(Json::as_str) {
                        flatten(item, &join(&p, id), &[], out);
                    }
                }
            }
            Json::Object(_) => flatten(x, &p, &[], out),
            _ => {
                out.insert(p, x.clone());
            }
        }
    }
}

fn join(path: &str, k: &str) -> String {
    if path.is_empty() {
        k.to_string()
    } else {
        format!("{path}.{k}")
    }
}

fn merge_value(
    base: &mut Json,
    patch: &Json,
    path: &str,
    keyed: &[&str],
    layer: &str,
    track: &mut Track,
) {
    let (Json::Object(b), Json::Object(p)) = (&mut *base, patch) else {
        return;
    };
    for (k, v) in p {
        let key = join(path, k);
        match (b.get_mut(k), v) {
            (Some(Json::Array(list)), Json::Array(items))
                if path.is_empty() && keyed.contains(&k.as_str()) =>
            {
                merge_keyed(list, items, &key, layer, track);
            }
            (Some(old @ Json::Object(_)), Json::Object(_)) => {
                merge_value(old, v, &key, &[], layer, track);
            }
            (Some(old), _) => {
                track.note(layer, key, Some(old), Some(v));
                *old = v.clone();
            }
            (None, _) => {
                track.note(layer, key, None, Some(v));
                b.insert(k.clone(), v.clone());
            }
        }
    }
}

/// A list of things with ids (stages, places), changed by id.
fn merge_keyed(list: &mut Vec<Json>, items: &[Json], path: &str, layer: &str, track: &mut Track) {
    for item in items {
        let Some(id) = item.get("id").and_then(Json::as_str) else {
            continue;
        };
        let key = join(path, id);
        let at = list
            .iter()
            .position(|x| x.get("id").and_then(Json::as_str) == Some(id));
        if item.get("delete").and_then(Json::as_bool) == Some(true) {
            if let Some(i) = at {
                let old = list.remove(i);
                track.note(layer, key, Some(&old), None);
            }
            continue;
        }
        match at {
            Some(i) => {
                let mut fields = item.clone();
                if let Some(o) = fields.as_object_mut() {
                    o.remove("id");
                }
                merge_value(&mut list[i], &fields, &key, &[], layer, track);
            }
            None => {
                track.note(layer, key, None, Some(item));
                list.push(item.clone());
            }
        }
    }
}

// ---- translation rows

fn merge_rows(rel: &str, first: &(String, String), rest: &[(String, String)]) -> Merged {
    use crate::translate::{read_table, table_csv};
    let mut errors = Vec::new();
    let mut rows = match read_table(&first.1) {
        Ok(r) => r,
        Err(e) => {
            return Merged {
                text: first.1.clone(),
                changes: Vec::new(),
                errors: vec![format!("{}: {rel}: {e}", first.0)],
            };
        }
    };
    let mut track = Track::default();
    for r in &rows {
        track.game.insert(r.id.clone(), json!(r.text));
    }
    for (layer, text) in rest {
        match read_table(text) {
            Ok(theirs) => {
                for r in theirs {
                    let at = rows.iter().position(|x| x.id == r.id);
                    let before = at.map(|i| json!(rows[i].text));
                    track.note(layer, r.id.clone(), before.as_ref(), Some(&json!(r.text)));
                    match at {
                        Some(i) => rows[i] = r,
                        None => rows.push(r),
                    }
                }
            }
            Err(e) => errors.push(format!("{layer}: {rel}: {e}")),
        }
    }
    Merged {
        text: table_csv(&rows),
        changes: track.changes,
        errors,
    }
}

// ------------------------------------------------------------------------------- the load order

fn asset_root(world: &World) -> PathBuf {
    match world.get_resource::<engine_assets::AssetServer>() {
        Some(server) => server.root(),
        None => PathBuf::from(std::env::var("ENGINE_ASSET_ROOT").ok().unwrap_or_else(|| {
            world
                .get_resource::<engine_core::prelude::EngineConfig>()
                .map(|c| c.asset_root.clone())
                .unwrap_or_else(|| "assets".into())
        })),
    }
}

/// The plugins folder and the scripts folder's path in a mod.
fn where_mods(world: &World) -> (PathBuf, String) {
    let cfg = world.get_resource::<StoryMods>();
    let plugins = cfg.and_then(|c| c.plugins.clone()).unwrap_or_else(|| {
        world
            .get_resource::<engine_world::records::RecordsConfig>()
            .and_then(|c| c.root.clone())
            .map_or_else(|| asset_root(world), PathBuf::from)
            .join("plugins")
    });
    let sub = cfg.and_then(|c| c.sub.clone()).unwrap_or_else(|| {
        let folder = world
            .get_resource::<crate::ScriptSettings>()
            .map(|s| s.folder.clone())
            .unwrap_or_else(|| "scripts".into());
        if Path::new(&folder).is_absolute() {
            String::new()
        } else {
            folder.replace('\\', "/")
        }
    });
    (plugins, sub)
}

/// The plugins in `plugins/load_order.txt`, in order, with whether each is on.
pub fn load_order(plugins: &Path) -> Vec<(String, bool)> {
    let Ok(text) = std::fs::read_to_string(plugins.join("load_order.txt")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        let (on, name) = match t.strip_prefix('#') {
            Some(rest) => (false, rest.trim()),
            None => (true, t.split('#').next().unwrap_or("").trim()),
        };
        // A switched-off plugin is its file name alone on a commented line; other comments
        // are notes.
        if name.is_empty() || name.contains(' ') || !name.ends_with(".json") {
            continue;
        }
        out.push((name.trim_end_matches(".json").to_string(), on));
    }
    out
}

/// Reads the load order again (twice a second; `force` now) and lays the mods that are on over
/// the scripts folder.
pub fn refresh(world: &mut World, now: f64, force: bool) {
    let due = world
        .get_resource::<StoryMods>()
        .is_none_or(|m| force || m.version == 0 || now - m.checked >= 0.5 || now < m.checked);
    if !due {
        return;
    }
    let root = crate::scripts_root(world);
    let (plugins, sub) = where_mods(world);
    let mut order = Vec::new();
    let mut errors = Vec::new();
    let mut seen = BTreeSet::new();
    for (name, on) in load_order(&plugins) {
        if !seen.insert(name.clone()) {
            errors.push(format!(
                "{name} is in the load order twice: the first counts"
            ));
            continue;
        }
        let dir = if sub.is_empty() {
            plugins.join(&name)
        } else {
            plugins.join(&name).join(&sub)
        };
        let story = dir.is_dir();
        order.push(ModEntry {
            name,
            on,
            dir,
            story,
        });
    }
    let layers: Vec<Layer> = order
        .iter()
        .filter(|m| m.on && m.story)
        .map(|m| Layer {
            name: m.name.clone(),
            dir: m.dir.clone(),
        })
        .collect();
    let changed = mount(&root, layers);
    let mut m = world.get_resource_or_insert_with(StoryMods::default);
    m.checked = now;
    m.order = order;
    m.errors = errors;
    if changed || m.version == 0 {
        m.version += 1;
    }
}

// ------------------------------------------------------------------------------- the report

/// A mod's files of its own, its changes to shared files, and its errors.
type ModDoes = (Vec<String>, Vec<Json>, Vec<String>);

/// What each mod does to the story: the files it adds, what it changes in each file it shares
/// (node, field, place, row), what two mods both change (the last loaded wins), changes
/// identical to what they replace, ones that put back the game's own, and errors.
pub fn report(root: &Path) -> Json {
    let mods = mods_of(root);
    let mut by_mod: BTreeMap<String, ModDoes> = BTreeMap::new();
    let mut all = BTreeSet::new();
    for l in &mods {
        walk(&l.dir, &l.dir, None, &mut all);
        by_mod.entry(l.name.clone()).or_default();
    }
    let mut conflicts = Vec::new();
    let mut errors = Vec::new();
    for rel in &all {
        let src = sources(root, rel);
        let has_game = src.first().is_some_and(|(n, _)| n == GAME);
        if src.len() == 1 {
            by_mod
                .entry(src[0].0.clone())
                .or_default()
                .0
                .push(rel.clone());
            continue;
        }
        let m = merge(rel, &texts(&src));
        errors.extend(m.errors.iter().cloned());
        let mut who: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for c in &m.changes {
            if c.layer == GAME {
                continue;
            }
            if c.key.is_empty() && c.kind == "adds" && !has_game {
                by_mod
                    .entry(c.layer.clone())
                    .or_default()
                    .0
                    .push(rel.clone());
                continue;
            }
            by_mod.entry(c.layer.clone()).or_default().1.push(json!({
                "file": rel, "key": c.key, "kind": c.kind,
            }));
            if c.kind != "same" {
                who.entry(c.key.clone()).or_default().push(c.layer.clone());
            }
        }
        for (key, layers) in who {
            let mut uniq: Vec<String> = Vec::new();
            for l in layers {
                if !uniq.contains(&l) {
                    uniq.push(l);
                }
            }
            if uniq.len() > 1 {
                let winner = uniq.pop().unwrap_or_default();
                conflicts.push(json!({
                    "file": rel, "key": key, "winner": winner, "overridden": uniq,
                }));
            }
        }
    }
    for e in &errors {
        if let Some((layer, _)) = e.split_once(": ")
            && let Some(m) = by_mod.get_mut(layer)
        {
            m.2.push(e.clone());
        }
    }
    let order: Vec<Json> = mods
        .iter()
        .map(|l| {
            let (adds, changes, errs) = by_mod.remove(&l.name).unwrap_or_default();
            json!({
                "name": l.name,
                "dir": l.dir.to_string_lossy(),
                "adds": adds,
                "changes": changes,
                "errors": errs,
            })
        })
        .collect();
    json!({ "mods": order, "conflicts": conflicts, "errors": errors })
}

// ------------------------------------------------------------------------------- api

fn status(world: &mut World) -> Json {
    let root = crate::scripts_root(world);
    let (plugins, sub) = where_mods(world);
    let m = world
        .get_resource_or_insert_with(StoryMods::default)
        .clone();
    let mut r = report(&root);
    let off: Vec<Json> = m
        .order
        .iter()
        .map(|e| json!({"name": e.name, "on": e.on, "story": e.story, "dir": e.dir.to_string_lossy()}))
        .collect();
    r["load_order"] = json!(off);
    r["plugins"] = json!(plugins.to_string_lossy());
    r["sub"] = json!(sub);
    r["order_errors"] = json!(m.errors);
    r["version"] = json!(m.version);
    r
}

pub(crate) fn register(app: &mut engine_core::App) {
    app.init_resource::<StoryMods>();
    app.register_api(
        "story.mods",
        "Mods for the story: each plugin in plugins/load_order.txt may have a folder \
         plugins/<name>/<the scripts folder's path, rpg/scripts> laid over the game's, in load \
         order, the last loaded winning; dialogue merges by node (a `mod: delete` header takes \
         one out), quests by field and their stages by id, places by id, translations by line \
         id; other files are replaced. {} says the load order, what each mod adds and changes, \
         what two mods both change (the winner and the overridden), changes identical to what \
         they replace, ones that put back the game's own, and errors. Settings: {plugins, sub}; \
         {reload: true} reads the load order now.",
        r#"{}"#,
        |world, args| {
            {
                let mut m = world.get_resource_or_insert_with(StoryMods::default);
                if let Some(p) = args.get("plugins").and_then(Json::as_str) {
                    m.plugins = Some(p.into());
                }
                if let Some(s) = args.get("sub").and_then(Json::as_str) {
                    m.sub = Some(s.into());
                }
            }
            let now = world
                .get_resource::<engine_core::prelude::Time>()
                .map_or(0.0, |t| t.elapsed_secs_f64());
            refresh(world, now, true);
            Ok(status(world))
        },
    );
}

/// The mods that change `rel` (for showing where a story file's text comes from).
pub fn changed_by(root: &Path, rel: &str) -> Vec<String> {
    sources(root, rel)
        .into_iter()
        .map(|(n, _)| n)
        .filter(|n| n != GAME)
        .collect()
}
