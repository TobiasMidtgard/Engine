//! Records: the game's data (items, people, origins, spells, loot lists, quests' texts) as
//! named JSON objects that every module reads and that mods change without touching code.
//!
//! A record is a kind ("item", "npc", "origin"), an id unique within its kind ("iron_sword")
//! and its fields. They are loaded from `<asset_root>/records/**/*.json` in path order, then
//! from the plugin files named, in order, in `<asset_root>/plugins/load_order.txt` (one file
//! name per line, `#` comments). A later file overrides a record field by field: it names the
//! kind and id and only the fields it changes; nested objects merge the same way, lists and
//! values are replaced; `"delete": true` removes the record. This is Bethesda's master and
//! plugin model (the Creation Kit's load order; "the last loaded wins" per record, and xEdit's
//! view of who changed what): every record remembers which files touched it, which file set
//! each field, and [`Records::conflicts`] lists the fields two plugins set differently.
//!
//! A file is `{"kind": "item", "records": [{"id": "iron_sword", "weight": 3.5}, …]}` (the
//! file's kind is the default for its records; a record may give its own `kind`), or a bare
//! list of records that each give a kind.
//!
//! A record is named elsewhere by its reference `"kind.id"` ("npc.ilse_moorcroft"): kinds have
//! no dots, ids may.
//!
//! Script and console: `records.get`, `records.list`, `records.conflicts`, `records.reload`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use engine_core::prelude::*;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

/// One record after the load order: its fields, and who made them so.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub kind: String,
    pub id: String,
    /// The fields (without kind and id).
    pub data: Map<String, Value>,
    /// Every file that defined or changed it, in load order (the first defined it).
    pub sources: Vec<String>,
    /// For each top-level field, the file whose value it has.
    pub field_sources: BTreeMap<String, String>,
}

impl Record {
    /// `"kind.id"`.
    pub fn reference(&self) -> String {
        format!("{}.{}", self.kind, self.id)
    }

    /// The fields as a typed value (missing fields take the type's serde defaults).
    pub fn parse<T: DeserializeOwned>(&self) -> Result<T, String> {
        serde_json::from_value(Value::Object(self.data.clone()))
            .map_err(|e| format!("record {}: {e}", self.reference()))
    }

    /// One field.
    pub fn get(&self, field: &str) -> Option<&Value> {
        self.data.get(field)
    }
}

/// Two or more plugins set a record's field to different values; the last one loaded wins.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Conflict {
    pub kind: String,
    pub id: String,
    pub field: String,
    /// The file whose value stands.
    pub winner: String,
    /// The earlier files whose values it replaced (not the file that defined the record).
    pub overridden: Vec<String>,
}

/// Every record, after the load order. Read it anywhere; it changes only on (re)load, and
/// [`RecordsChanged`] says when.
#[derive(Resource, Debug, Clone, Default)]
pub struct Records {
    records: BTreeMap<(String, String), Record>,
    /// The files loaded, in order (relative to the asset root).
    pub files: Vec<String>,
    /// Problems found while loading (a file that isn't JSON, a record without an id).
    pub errors: Vec<String>,
    conflicts: Vec<Conflict>,
    /// Field setters per record and field, in load order, for conflicts: (file, value).
    setters: BTreeMap<(String, String, String), Vec<(String, Value)>>,
}

/// Records were loaded or reloaded: modules that cache them read them again.
#[derive(Message, Debug, Clone, Copy, Default)]
pub struct RecordsChanged;

/// Where records load from. Insert before `Startup` to point elsewhere or turn loading off.
#[derive(Resource, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordsConfig {
    /// Load at startup from the engine's asset root.
    pub load_at_startup: bool,
    /// Override the folder holding `records/` and `plugins/` (default: the asset root).
    pub root: Option<String>,
}

impl Default for RecordsConfig {
    fn default() -> Self {
        Self {
            load_at_startup: true,
            root: None,
        }
    }
}

fn merge(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(b), Value::Object(p)) => {
            for (k, v) in p {
                match b.get_mut(&k) {
                    Some(existing) if existing.is_object() && v.is_object() => merge(existing, v),
                    _ => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (b, p) => *b = p,
    }
}

impl Records {
    /// A record by kind and id.
    pub fn get(&self, kind: &str, id: &str) -> Option<&Record> {
        self.records.get(&(kind.to_string(), id.to_string()))
    }

    /// A record by its reference, `"kind.id"`.
    pub fn by_ref(&self, reference: &str) -> Option<&Record> {
        let (kind, id) = reference.split_once('.')?;
        self.get(kind, id)
    }

    /// A record's fields as a typed value.
    pub fn parse<T: DeserializeOwned>(&self, kind: &str, id: &str) -> Option<Result<T, String>> {
        self.get(kind, id).map(Record::parse)
    }

    /// Every record of a kind, by id.
    pub fn of_kind<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Record> + 'a {
        self.records
            .range((kind.to_string(), String::new())..)
            .take_while(move |((k, _), _)| k == kind)
            .map(|(_, r)| r)
    }

    /// Every record.
    pub fn iter(&self) -> impl Iterator<Item = &Record> {
        self.records.values()
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// The kinds present, with how many records each has.
    pub fn kinds(&self) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for (k, _) in self.records.keys() {
            *out.entry(k.clone()).or_insert(0) += 1;
        }
        out
    }

    /// Fields that two or more plugins set differently (the last loaded wins).
    pub fn conflicts(&self) -> &[Conflict] {
        &self.conflicts
    }

    /// Add or change records from one file's JSON (`source` names the file). Later calls
    /// override earlier ones field by field.
    pub fn apply(&mut self, source: &str, file: Value) {
        let (default_kind, list) = match file {
            Value::Array(list) => (None, list),
            Value::Object(mut o) => {
                let kind = o.get("kind").and_then(Value::as_str).map(str::to_string);
                match o.remove("records") {
                    Some(Value::Array(list)) => (kind, list),
                    _ => (None, vec![Value::Object(o)]),
                }
            }
            _ => {
                self.errors.push(format!(
                    "{source}: expected a list of records or {{\"records\": […]}}"
                ));
                return;
            }
        };
        self.files.push(source.to_string());
        for (n, rec) in list.into_iter().enumerate() {
            let Value::Object(mut fields) = rec else {
                self.errors
                    .push(format!("{source}: record {n} is not an object"));
                continue;
            };
            let kind = fields
                .remove("kind")
                .and_then(|k| k.as_str().map(str::to_string))
                .or_else(|| default_kind.clone());
            let id = fields
                .remove("id")
                .and_then(|k| k.as_str().map(str::to_string));
            let (Some(kind), Some(id)) = (kind, id) else {
                self.errors
                    .push(format!("{source}: record {n} has no kind or no id"));
                continue;
            };
            if kind.is_empty() || kind.contains('.') || id.is_empty() {
                self.errors.push(format!(
                    "{source}: record {n}: kind \"{kind}\" must be a word without dots and id \
                     \"{id}\" not empty"
                ));
                continue;
            }
            let key = (kind.clone(), id.clone());
            if fields.get("delete").and_then(Value::as_bool) == Some(true) {
                self.records.remove(&key);
                continue;
            }
            match self.records.get_mut(&key) {
                Some(r) => {
                    for (field, value) in &fields {
                        r.field_sources.insert(field.clone(), source.to_string());
                        self.setters
                            .entry((kind.clone(), id.clone(), field.clone()))
                            .or_default()
                            .push((source.to_string(), value.clone()));
                    }
                    let mut data = Value::Object(std::mem::take(&mut r.data));
                    merge(&mut data, Value::Object(fields));
                    if let Value::Object(d) = data {
                        r.data = d;
                    }
                    if r.sources.last().map(String::as_str) != Some(source) {
                        r.sources.push(source.to_string());
                    }
                }
                None => {
                    let field_sources = fields
                        .keys()
                        .map(|f| (f.clone(), source.to_string()))
                        .collect();
                    self.records.insert(
                        key,
                        Record {
                            kind,
                            id,
                            data: fields,
                            sources: vec![source.to_string()],
                            field_sources,
                        },
                    );
                }
            }
        }
        self.find_conflicts();
    }

    fn find_conflicts(&mut self) {
        self.conflicts.clear();
        for ((kind, id, field), setters) in &self.setters {
            let Some(rec) = self.get(kind, id) else {
                continue;
            };
            // Overrides by plugins after the file that defined the record.
            let defined = &rec.sources[0];
            let over: Vec<&(String, Value)> =
                setters.iter().filter(|(f, _)| f != defined).collect();
            let Some((winner, value)) = over.last() else {
                continue;
            };
            let overridden: Vec<String> = over[..over.len() - 1]
                .iter()
                .filter(|(f, v)| f != winner && v != value)
                .map(|(f, _)| f.clone())
                .collect();
            if !overridden.is_empty() {
                self.conflicts.push(Conflict {
                    kind: kind.clone(),
                    id: id.clone(),
                    field: field.clone(),
                    winner: winner.clone(),
                    overridden,
                });
            }
        }
    }

    /// Load `<root>/records/**/*.json` in path order, then the plugins listed in
    /// `<root>/plugins/load_order.txt`. Missing folders are fine (no records).
    pub fn load(root: &Path) -> Self {
        let mut out = Records::default();
        let mut base = Vec::new();
        collect_json(&root.join("records"), &mut base);
        base.sort();
        let mut files: Vec<PathBuf> = base;
        let order = root.join("plugins").join("load_order.txt");
        if let Ok(text) = std::fs::read_to_string(&order) {
            for line in text.lines() {
                let name = line.split('#').next().unwrap_or("").trim();
                if name.is_empty() {
                    continue;
                }
                let path = root.join("plugins").join(name);
                if path.is_file() {
                    files.push(path);
                } else {
                    out.errors.push(format!(
                        "plugins/load_order.txt names {name}, which is missing"
                    ));
                }
            }
        }
        for path in files {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()))
            {
                Ok(v) => out.apply(&rel, v),
                Err(e) => out.errors.push(format!("{rel}: {e}")),
            }
        }
        out
    }
}

fn collect_json(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_json(&p, out);
        } else if p.extension().is_some_and(|x| x == "json") {
            out.push(p);
        }
    }
}

fn records_root(world: &World) -> PathBuf {
    let cfg = world.get_resource::<RecordsConfig>();
    match cfg.and_then(|c| c.root.clone()) {
        Some(r) => PathBuf::from(r),
        None => PathBuf::from(
            world
                .get_resource::<EngineConfig>()
                .map_or_else(|| "assets".to_string(), |c| c.asset_root.clone()),
        ),
    }
}

/// Load (or reload) every record now and say so.
pub fn reload(world: &mut World) {
    let records = Records::load(&records_root(world));
    for e in &records.errors {
        engine_core::log::warn!("records: {e}");
    }
    world.insert_resource(records);
    world.write_message(RecordsChanged);
}

fn load_at_startup(world: &mut World) {
    if world
        .get_resource::<RecordsConfig>()
        .is_none_or(|c| c.load_at_startup)
    {
        reload(world);
    }
}

fn record_json(r: &Record) -> Value {
    json!({
        "kind": r.kind, "id": r.id, "data": r.data, "sources": r.sources,
        "field_sources": r.field_sources,
    })
}

pub(crate) fn register(app: &mut App) {
    app.init_resource::<Records>()
        .init_resource::<RecordsConfig>()
        .add_message::<RecordsChanged>()
        .add_systems(Startup, load_at_startup)
        .register_api(
            "records.get",
            "One record after the load order: its fields, the files that touched it and which \
             file set each field. ref \"kind.id\", or kind and id.",
            r#"{"ref": "item.iron_sword"} or {"kind": "item", "id": "iron_sword"}"#,
            |world, args| {
                let records = world.resource::<Records>();
                let r = match (args.get("ref").and_then(Value::as_str), args.get("kind")) {
                    (Some(reference), _) => records.by_ref(reference),
                    (None, Some(k)) => records.get(
                        k.as_str().unwrap_or(""),
                        args.get("id").and_then(Value::as_str).unwrap_or(""),
                    ),
                    _ => return Err("give ref, or kind and id".into()),
                };
                r.map(record_json).ok_or_else(|| "no such record".into())
            },
        )
        .register_api(
            "records.list",
            "Record ids of a kind (or, without kind, the kinds and their counts), the files \
             loaded and any load errors.",
            r#"{"kind": "item"}"#,
            |world, args| {
                let records = world.resource::<Records>();
                let listed = match args.get("kind").and_then(Value::as_str) {
                    Some(kind) => json!(records.of_kind(kind).map(|r| &r.id).collect::<Vec<_>>()),
                    None => json!(records.kinds()),
                };
                Ok(json!({
                    "records": listed, "files": records.files, "errors": records.errors,
                }))
            },
        )
        .register_api(
            "records.conflicts",
            "Fields that two or more plugins set differently: kind, id, field, the winning file \
             and the files it overrode.",
            "{}",
            |world, _| Ok(json!(world.resource::<Records>().conflicts())),
        )
        .register_api(
            "records.reload",
            "Load every record again from the records folder and the plugins' load order.",
            "{}",
            |world, _| {
                reload(world);
                let records = world.resource::<Records>();
                Ok(json!({ "records": records.len(), "errors": records.errors }))
            },
        );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loaded() -> Records {
        let mut r = Records::default();
        r.apply(
            "records/items.json",
            json!({"kind": "item", "records": [
                {"id": "iron_sword", "name": "Iron sword", "weight": 3.5, "value": 40,
                 "combat": {"reach": 1.1, "speed": 1.0}},
                {"id": "bread", "name": "Bread", "weight": 0.2},
            ]}),
        );
        r.apply(
            "plugins/better_swords.json",
            json!([{"kind": "item", "id": "iron_sword", "value": 55, "combat": {"speed": 1.2}}]),
        );
        r.apply(
            "plugins/cheap_swords.json",
            json!({"kind": "item", "records": [
                {"id": "iron_sword", "value": 20},
                {"id": "bread", "delete": true},
                {"kind": "npc", "id": "mara.venn", "name": "Mara"},
            ]}),
        );
        r
    }

    #[test]
    fn later_files_override_field_by_field() {
        let r = loaded();
        let sword = r.get("item", "iron_sword").unwrap();
        assert_eq!(sword.data["value"], 20);
        assert_eq!(sword.data["weight"], 3.5);
        assert_eq!(sword.data["combat"], json!({"reach": 1.1, "speed": 1.2}));
        assert_eq!(
            sword.sources,
            [
                "records/items.json",
                "plugins/better_swords.json",
                "plugins/cheap_swords.json"
            ]
        );
        assert_eq!(sword.field_sources["value"], "plugins/cheap_swords.json");
        assert_eq!(sword.field_sources["combat"], "plugins/better_swords.json");
        assert_eq!(sword.field_sources["name"], "records/items.json");
        assert!(r.get("item", "bread").is_none(), "deleted");
        assert_eq!(r.by_ref("npc.mara.venn").unwrap().data["name"], "Mara");
        assert_eq!(r.of_kind("item").count(), 1);
        assert_eq!(r.kinds().len(), 2);
    }

    #[test]
    fn two_plugins_setting_a_field_differently_is_a_conflict() {
        let r = loaded();
        assert_eq!(
            r.conflicts(),
            [Conflict {
                kind: "item".into(),
                id: "iron_sword".into(),
                field: "value".into(),
                winner: "plugins/cheap_swords.json".into(),
                overridden: vec!["plugins/better_swords.json".into()],
            }]
        );
    }

    #[test]
    fn typed_reads_and_bad_records_are_reported() {
        #[derive(Deserialize, Default)]
        #[serde(default)]
        struct Item {
            name: String,
            weight: f32,
            value: u32,
        }
        let mut r = loaded();
        let sword: Item = r.parse("item", "iron_sword").unwrap().unwrap();
        assert_eq!(
            (sword.name.as_str(), sword.weight, sword.value),
            ("Iron sword", 3.5, 20)
        );
        r.apply(
            "plugins/bad.json",
            json!([{"id": "x"}, 5, {"kind": "a.b", "id": "y"}]),
        );
        assert_eq!(r.errors.len(), 3, "{:?}", r.errors);
    }
}
