//! Save games (RPG wave 1, E2): one file per save holding what the modules asked to keep
//! ([`engine_world::save`]), the [`Saved`] entities by [`PersistentId`], and what every
//! remembering cell changed, the cells loaded at the moment of saving included.
//!
//! A file is a short header (`ENGINE-SAVE 1`, then one line of JSON with what a load menu
//! shows: slot, kind, when, the game's day and hour, where) and the save itself as gzipped
//! JSON. The world is read on the main thread at the end of the frame that asked; compressing
//! and writing happen on a worker, so a save costs the frame only the reading. A load reads and
//! unpacks on a worker, then tears down: the [`Saved`] entities the save doesn't have go, every
//! cell that is in unloads without noting what changed, the saved values come back, and the
//! cells stream in again around the restored player with the saved memory.
//!
//! The format carries the game's save version ([`SaveConfig::version`]); an older save is
//! brought up to date by the game's migration steps (`app.save_migration`), one per version.
//!
//! [`SaveRequest`] / [`LoadRequest`] ask, [`SaveFinished`] / [`GameLoaded`] answer; scripts and
//! the console use `game.save`, `game.load`, `game.saves`.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_world::save::{
    GameLoaded, LoadRequest, PersistentIds, SaveAppExt, SaveFinished, SaveKind, SaveRegistry,
    SaveRequest, Saved,
};
use engine_world::{CellMemory, GameClock, Indoors, PersistentId};
use serde_json::{Map, Value, json};

/// The engine's save file format.
pub const FORMAT: u32 = 1;
const MAGIC: &str = "ENGINE-SAVE";
const EXT: &str = "sav";

/// Where saves go and what game wrote them.
#[derive(Resource, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveConfig {
    /// The saves folder. None: the platform's place for a game's data (on Windows
    /// `%APPDATA%\<app name>\saves`, elsewhere `~/.local/share/<app name>/saves`).
    pub dir: Option<PathBuf>,
    /// The game's name, checked on load (a showcase save won't load into the RPG).
    pub game: String,
    /// The game's save version; raise it when the saved data changes shape and register a
    /// migration step from the old one.
    pub version: u32,
    /// Quicksaves and autosaves kept, the oldest replaced.
    pub quick_slots: u32,
    pub auto_slots: u32,
}

impl Default for SaveConfig {
    fn default() -> Self {
        Self {
            dir: None,
            game: String::new(),
            version: 1,
            quick_slots: 3,
            auto_slots: 3,
        }
    }
}

impl SaveConfig {
    pub fn folder(&self, app_name: &str) -> PathBuf {
        if let Some(d) = &self.dir {
            return d.clone();
        }
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("XDG_DATA_HOME").map(PathBuf::from))
            .or_else(|| {
                std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share"))
            })
            .unwrap_or_else(|| PathBuf::from("."));
        let name: String = app_name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == ' ' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        base.join(name).join("saves")
    }
}

/// A save on disk, as the load menu lists it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveInfo {
    pub slot: String,
    pub path: PathBuf,
    /// The header: slot, kind, game, version, saved_unix, day, hour, place, at.
    pub meta: Value,
    pub bytes: u64,
}

impl SaveInfo {
    pub fn saved_unix(&self) -> f64 {
        self.meta["saved_unix"].as_f64().unwrap_or(0.0)
    }

    pub fn kind(&self) -> SaveKind {
        serde_json::from_value(self.meta["kind"].clone()).unwrap_or_default()
    }
}

/// A worker's answer for one slot.
type Job<T> = (String, Mutex<Receiver<Result<T, String>>>);

/// Saves being written and loads being read on workers.
#[derive(Resource, Default)]
struct Jobs {
    saves: Vec<Job<()>>,
    loads: Vec<Job<Value>>,
}

fn unix_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// Every save in the folder, newest first.
pub fn list_saves(dir: &Path) -> Vec<SaveInfo> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in entries.flatten() {
        let path = e.path();
        if path.extension().is_none_or(|x| x != EXT) {
            continue;
        }
        let Ok(file) = std::fs::File::open(&path) else {
            continue;
        };
        let bytes = file.metadata().map_or(0, |m| m.len());
        let mut r = BufReader::new(file);
        let mut magic = String::new();
        let mut meta = String::new();
        if r.read_line(&mut magic).is_err() || !magic.starts_with(MAGIC) {
            continue;
        }
        if r.read_line(&mut meta).is_err() {
            continue;
        }
        let Ok(meta) = serde_json::from_str::<Value>(&meta) else {
            continue;
        };
        let slot = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        out.push(SaveInfo {
            slot,
            path,
            meta,
            bytes,
        });
    }
    out.sort_by(|a, b| b.saved_unix().total_cmp(&a.saved_unix()));
    out
}

fn write_file(path: &Path, meta: &Value, body: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension("sav.tmp");
    {
        let file = std::fs::File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        let mut w = std::io::BufWriter::new(file);
        writeln!(w, "{MAGIC} {FORMAT}").map_err(|e| e.to_string())?;
        writeln!(
            w,
            "{}",
            serde_json::to_string(meta).map_err(|e| e.to_string())?
        )
        .map_err(|e| e.to_string())?;
        let mut gz = flate2::write::GzEncoder::new(w, flate2::Compression::fast());
        serde_json::to_writer(&mut gz, body).map_err(|e| e.to_string())?;
        gz.finish()
            .and_then(|mut w| w.flush())
            .map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_file(path: &Path) -> Result<Value, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut r = BufReader::new(file);
    let mut magic = String::new();
    let mut meta = String::new();
    r.read_line(&mut magic).map_err(|e| e.to_string())?;
    let format: u32 = magic
        .strip_prefix(MAGIC)
        .and_then(|v| v.trim().parse().ok())
        .ok_or_else(|| format!("{} is not a save", path.display()))?;
    if format > FORMAT {
        return Err(format!(
            "save format {format} is newer than this engine's {FORMAT}"
        ));
    }
    r.read_line(&mut meta).map_err(|e| e.to_string())?;
    let meta: Value = serde_json::from_str(&meta).map_err(|e| e.to_string())?;
    let mut text = String::new();
    flate2::read::GzDecoder::new(r)
        .read_to_string(&mut text)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut body: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    body["meta"] = meta;
    Ok(body)
}

fn folder(world: &World) -> PathBuf {
    let app_name = world
        .get_resource::<EngineConfig>()
        .map_or_else(|| "Engine".to_string(), |c| c.app_name.clone());
    world
        .get_resource::<SaveConfig>()
        .cloned()
        .unwrap_or_default()
        .folder(&app_name)
}

/// The file a save request writes: a manual slot's own name, or the oldest of the rotating
/// quick or auto slots.
fn slot_for(dir: &Path, req: &SaveRequest, cfg: &SaveConfig) -> String {
    let (prefix, n) = match req.kind {
        SaveKind::Manual => {
            let name: String = req
                .slot
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            return if name.is_empty() { "save".into() } else { name };
        }
        SaveKind::Quick => ("quick", cfg.quick_slots.max(1)),
        SaveKind::Auto => ("auto", cfg.auto_slots.max(1)),
    };
    let saves = list_saves(dir);
    let mut best: Option<(f64, String)> = None;
    for k in 1..=n {
        let slot = format!("{prefix}-{k}");
        let when = saves
            .iter()
            .find(|s| s.slot == slot)
            .map_or(f64::NEG_INFINITY, SaveInfo::saved_unix);
        if best.as_ref().is_none_or(|(t, _)| when < *t) {
            best = Some((when, slot));
        }
    }
    best.map(|(_, s)| s)
        .unwrap_or_else(|| format!("{prefix}-1"))
}

/// Which file a load names: a slot, or "quick", "auto" or "latest" for the newest of those.
fn resolve_load(dir: &Path, slot: &str) -> Option<PathBuf> {
    let saves = list_saves(dir);
    let pick = |kind: Option<SaveKind>| {
        saves
            .iter()
            .find(|s| kind.is_none_or(|k| s.kind() == k))
            .map(|s| s.path.clone())
    };
    match slot {
        "latest" | "" => pick(None),
        "quick" => pick(Some(SaveKind::Quick)),
        "auto" => pick(Some(SaveKind::Auto)),
        other => saves
            .iter()
            .find(|s| s.slot == other)
            .map(|s| s.path.clone()),
    }
}

/// Read the world into a save: (header, body).
pub fn capture(world: &mut World, slot: &str, kind: SaveKind) -> (Value, Value) {
    let registry = world.resource::<SaveRegistry>().clone();
    let cfg = world
        .get_resource::<SaveConfig>()
        .cloned()
        .unwrap_or_default();
    let mut resources = Map::new();
    for r in &registry.resources {
        if let Some(v) = (r.get)(world) {
            resources.insert(r.name.clone(), v);
        }
    }
    let mut saved: Vec<(Entity, u64)> = world
        .query_filtered::<(Entity, &PersistentId), With<Saved>>()
        .iter(world)
        .map(|(e, id)| (e, id.0))
        .collect();
    saved.sort_by_key(|(_, id)| *id);
    let entities: Vec<Value> = saved
        .iter()
        .map(|&(e, id)| {
            let components: Map<String, Value> = registry
                .components
                .iter()
                .filter_map(|c| (c.get)(world, e).map(|v| (c.name.clone(), v)))
                .collect();
            json!({ "id": id, "components": components })
        })
        .collect();
    let memory = crate::stream::memory_snapshot(world);
    let clock = world.get_resource::<GameClock>().copied();
    let place = world
        .get_resource::<Indoors>()
        .map(|i| i.focus_room.clone())
        .unwrap_or_default();
    let at = world
        .get_resource::<engine_world::FocusPoints>()
        .map(|f| f.primary().to_array());
    let meta = json!({
        "slot": slot, "kind": kind, "game": cfg.game, "version": cfg.version,
        "saved_unix": unix_now(),
        "day": clock.map(|c| c.day()), "hour": clock.map(|c| c.hour()),
        "place": place, "at": at,
    });
    let body = json!({
        "resources": resources,
        "cell_memory": memory,
        "entities": entities,
    });
    (meta, body)
}

/// Bring an older save up to the game's version with its migration steps.
fn migrate(world: &World, body: &mut Value) -> Result<(), String> {
    let cfg = world
        .get_resource::<SaveConfig>()
        .cloned()
        .unwrap_or_default();
    let meta = body["meta"].clone();
    let game = meta["game"].as_str().unwrap_or("");
    if game != cfg.game {
        return Err(format!(
            "this save is from \"{game}\", not \"{}\"",
            cfg.game
        ));
    }
    let mut version = meta["version"].as_u64().unwrap_or(1) as u32;
    if version > cfg.version {
        return Err(format!(
            "this save is version {version}, newer than the game's {}",
            cfg.version
        ));
    }
    let registry = world.resource::<SaveRegistry>();
    while version < cfg.version {
        for (g, from, step) in &registry.migrations {
            if *g == cfg.game && *from == version {
                step(body);
            }
        }
        version += 1;
    }
    Ok(())
}

/// Put a read save back into the world (see the module docs for the order).
pub fn restore(world: &mut World, mut body: Value) -> Result<(), String> {
    migrate(world, &mut body)?;
    let registry = world.resource::<SaveRegistry>().clone();
    let saved_ids: std::collections::HashSet<u64> = body["entities"]
        .as_array()
        .map(|l| l.iter().filter_map(|e| e["id"].as_u64()).collect())
        .unwrap_or_default();
    // 1. Saved entities the save doesn't have were made after it: they go.
    let extra: Vec<Entity> = world
        .query_filtered::<(Entity, &PersistentId), With<Saved>>()
        .iter(world)
        .filter(|(_, id)| !saved_ids.contains(&id.0))
        .map(|(e, _)| e)
        .collect();
    for e in extra {
        world.entity_mut(e).despawn();
    }
    // 2. Every cell that is in goes out without noting what changed; 3. the saved memory.
    crate::stream::restream(world);
    let memory: CellMemory = serde_json::from_value(body["cell_memory"].take())
        .map_err(|e| format!("cell memory: {e}"))?;
    world.insert_resource(memory);
    // 4. Resources.
    if let Value::Object(resources) = body["resources"].take() {
        for (name, value) in resources {
            match registry.resources.iter().find(|r| r.name == name) {
                Some(r) => {
                    if let Err(e) = (r.set)(world, value) {
                        engine_core::log::warn!("load: {name}: {e}");
                    }
                }
                None => engine_core::log::warn!("load: nobody keeps the resource {name} now"),
            }
        }
    }
    // 5. Saved entities: the one with the id, or a new one; then their components.
    world.flush();
    if let Value::Array(list) = body["entities"].take() {
        for mut saved in list {
            let Some(id) = saved["id"].as_u64() else {
                continue;
            };
            let found = world
                .resource::<PersistentIds>()
                .get(PersistentId(id))
                .filter(|e| world.get_entity(*e).is_ok());
            let e = match found {
                Some(e) => {
                    world.entity_mut(e).insert(Saved);
                    e
                }
                None => world.spawn((PersistentId(id), Saved)).id(),
            };
            if let Value::Object(components) = saved["components"].take() {
                for (name, value) in components {
                    match registry.components.iter().find(|c| c.name == name) {
                        Some(c) => {
                            if let Err(err) = (c.insert)(world, e, value) {
                                engine_core::log::warn!("load: {name} on {id}: {err}");
                            }
                        }
                        None => {
                            engine_core::log::warn!("load: nobody keeps the component {name} now")
                        }
                    }
                }
            }
        }
    }
    world.flush();
    Ok(())
}

fn off_frame(world: &World) -> bool {
    world
        .get_resource::<EngineConfig>()
        .is_some_and(EngineConfig::off_frame)
}

/// Where [`requests_system`] has read the requests to.
#[derive(Resource, Default)]
struct Cursors {
    saves: MessageCursor<SaveRequest>,
    loads: MessageCursor<LoadRequest>,
}

/// Whether a save or load was asked for lately (the requests stay two frames; the cursors
/// skip what was handled).
fn requests_due(saves: Res<Messages<SaveRequest>>, loads: Res<Messages<LoadRequest>>) -> bool {
    !saves.is_empty() || !loads.is_empty()
}

/// Whether a worker is writing or reading a save.
fn jobs_due(jobs: Res<Jobs>) -> bool {
    !jobs.saves.is_empty() || !jobs.loads.is_empty()
}

/// Start the saves and loads asked for this frame (`Last`, queued only when there are some).
fn requests_system(world: &mut World) {
    let mut cursors = std::mem::take(&mut *world.resource_mut::<Cursors>());
    let save_reqs: Vec<SaveRequest> = cursors
        .saves
        .read(world.resource::<Messages<SaveRequest>>())
        .cloned()
        .collect();
    let load_reqs: Vec<LoadRequest> = cursors
        .loads
        .read(world.resource::<Messages<LoadRequest>>())
        .cloned()
        .collect();
    *world.resource_mut::<Cursors>() = cursors;
    if save_reqs.is_empty() && load_reqs.is_empty() {
        return;
    }
    let dir = folder(world);
    let cfg = world
        .get_resource::<SaveConfig>()
        .cloned()
        .unwrap_or_default();
    let threaded = off_frame(world);
    for req in save_reqs {
        let slot = slot_for(&dir, &req, &cfg);
        let span = tracing::info_span!("save: capture").entered();
        let (meta, body) = capture(world, &slot, req.kind);
        drop(span);
        let path = dir.join(format!("{slot}.{EXT}"));
        if threaded {
            let (tx, rx) = channel();
            std::thread::spawn(move || {
                let _ = tx.send(write_file(&path, &meta, &body));
            });
            world
                .resource_mut::<Jobs>()
                .saves
                .push((slot, Mutex::new(rx)));
        } else {
            let result = write_file(&path, &meta, &body);
            world.write_message(SaveFinished { slot, result });
        }
    }
    // One load at a time: the last asked wins.
    if let Some(req) = load_reqs.into_iter().next_back() {
        let slot = req.slot.clone();
        match resolve_load(&dir, &slot) {
            None => {
                world.write_message(GameLoaded {
                    slot,
                    result: Err(format!("no save \"{}\" in {}", req.slot, dir.display())),
                });
            }
            Some(path) if threaded => {
                let (tx, rx) = channel();
                std::thread::spawn(move || {
                    let _ = tx.send(read_file(&path));
                });
                world
                    .resource_mut::<Jobs>()
                    .loads
                    .push((slot, Mutex::new(rx)));
            }
            Some(path) => {
                let result = read_file(&path).and_then(|body| restore(world, body));
                world.write_message(GameLoaded { slot, result });
            }
        }
    }
}

/// Finish what the workers did (`First`, queued while there are some): report written saves,
/// restore read ones.
fn jobs_system(world: &mut World) {
    let mut jobs = std::mem::take(&mut *world.resource_mut::<Jobs>());
    let mut done_saves = Vec::new();
    jobs.saves.retain(|(slot, rx)| {
        match rx.lock().map(|r| r.try_recv()) {
            Ok(Ok(result)) => done_saves.push(SaveFinished {
                slot: slot.clone(),
                result,
            }),
            Ok(Err(std::sync::mpsc::TryRecvError::Empty)) => return true,
            _ => done_saves.push(SaveFinished {
                slot: slot.clone(),
                result: Err("the save writer stopped".into()),
            }),
        }
        false
    });
    let mut read = Vec::new();
    jobs.loads.retain(|(slot, rx)| {
        match rx.lock().map(|r| r.try_recv()) {
            Ok(Ok(result)) => read.push((slot.clone(), result)),
            Ok(Err(std::sync::mpsc::TryRecvError::Empty)) => return true,
            _ => read.push((slot.clone(), Err("the save reader stopped".into()))),
        }
        false
    });
    *world.resource_mut::<Jobs>() = jobs;
    for f in done_saves {
        world.write_message(f);
    }
    for (slot, body) in read {
        let span = tracing::info_span!("save: restore").entered();
        let result = body.and_then(|b| restore(world, b));
        drop(span);
        world.write_message(GameLoaded { slot, result });
    }
}

/// Writes and reads save games. In `DefaultPlugins`.
pub struct SavePlugin;

impl Plugin for SavePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SaveConfig>()
            .init_resource::<Jobs>()
            .save_resource::<GameClock>()
            .save_component::<Transform>()
            .save_component::<Name>()
            .register_resource::<SaveConfig>(
                "Save games: dir (null = the platform's), game, version, quick_slots, \
                 auto_slots.",
            )
            .init_resource::<Cursors>()
            // Exclusive work queued only when there is some, so the frame doesn't wait for an
            // idle pool for it (engine_core::schedule::queue_when).
            .add_systems(
                First,
                jobs_due.pipe(engine_core::schedule::queue_when(jobs_system)),
            )
            .add_systems(
                Last,
                requests_due.pipe(engine_core::schedule::queue_when(requests_system)),
            )
            .register_api(
                "game.save",
                "Save the game: slot (a name, for a manual save) or kind \"quick\" / \"auto\" \
                 (rotating slots). Written at the end of the frame, off the frame.",
                r#"{"slot": "before the mine"} or {"kind": "quick"}"#,
                |world, args| {
                    let kind: SaveKind = args
                        .get("kind")
                        .map(|k| serde_json::from_value(k.clone()))
                        .transpose()
                        .map_err(|e| format!("kind: {e}"))?
                        .unwrap_or_default();
                    let slot = args["slot"].as_str().unwrap_or("").to_string();
                    if kind == SaveKind::Manual && slot.is_empty() {
                        return Err("give a slot name, or kind quick or auto".into());
                    }
                    world.write_message(SaveRequest { kind, slot });
                    Ok(json!({ "saving": true, "dir": folder(world) }))
                },
            )
            .register_api(
                "game.load",
                "Load a save by slot, or \"quick\", \"auto\" or \"latest\" for the newest of \
                 those.",
                r#"{"slot": "quick"}"#,
                |world, args| {
                    let slot = args["slot"].as_str().unwrap_or("latest").to_string();
                    world.write_message(LoadRequest { slot });
                    Ok(json!({ "loading": true }))
                },
            )
            .register_api(
                "game.saves",
                "The saves on disk, newest first: slot, kind, when, the game's day and hour, \
                 the place, size.",
                "{}",
                |world, _| {
                    let dir = folder(world);
                    let list: Vec<Value> = list_saves(&dir)
                        .into_iter()
                        .map(|s| {
                            let mut m = s.meta;
                            m["slot"] = json!(s.slot);
                            m["bytes"] = json!(s.bytes);
                            m
                        })
                        .collect();
                    Ok(json!({ "dir": dir, "saves": list }))
                },
            );
    }
}
