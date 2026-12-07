//! Mods: the plugin files after the game's records, in `plugins/load_order.txt` order, read the
//! way engine_world::records loads them (a later file changes a record field by field, objects
//! merge, other values are replaced, `"delete": true` removes it), and what each one does to
//! the game: records it adds, fields it changes, edits identical to what they replace (xEdit's
//! "identical to master" records, which mod authors clean so they can't undo a later fix),
//! deletes, and the changes a later plugin overrides (xEdit's conflict losers).
//!
//! A plugin is switched off by commenting its line out (`# name.json`), which keeps its place.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{Map, Value};

use crate::ojson::{self, OJson};

/// One record entry in a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub kind: String,
    pub id: String,
    pub fields: Map<String, Value>,
    pub delete: bool,
}

/// A file's records as the loader reads them: `{"kind", "records": […]}`, a bare list, or a
/// single record object.
pub fn entries(file: &Value) -> Result<Vec<Entry>, String> {
    let (kind, list): (Option<String>, Vec<Value>) = match file {
        Value::Array(list) => (None, list.clone()),
        Value::Object(o) => {
            let kind = o.get("kind").and_then(Value::as_str).map(str::to_string);
            match o.get("records") {
                Some(Value::Array(list)) => (kind, list.clone()),
                _ => (None, vec![file.clone()]),
            }
        }
        _ => return Err("expected a list of records or {\"records\": […]}".into()),
    };
    let mut out = Vec::new();
    for (n, rec) in list.into_iter().enumerate() {
        let Value::Object(mut fields) = rec else {
            return Err(format!("record {n} is not an object"));
        };
        let k = fields
            .remove("kind")
            .and_then(|k| k.as_str().map(str::to_string))
            .or_else(|| kind.clone());
        let id = fields
            .remove("id")
            .and_then(|k| k.as_str().map(str::to_string));
        let (Some(kind), Some(id)) = (k, id) else {
            return Err(format!("record {n} has no kind or no id"));
        };
        let delete = fields.get("delete").and_then(Value::as_bool) == Some(true);
        out.push(Entry {
            kind,
            id,
            fields,
            delete,
        });
    }
    Ok(out)
}

/// The loader's merge: objects merge key by key, anything else replaces.
pub fn merge(prev: Option<&Value>, patch: &Value) -> Value {
    match (prev, patch) {
        (Some(Value::Object(a)), Value::Object(b)) => {
            let mut out = a.clone();
            for (k, v) in b {
                let merged = merge(a.get(k), v);
                out.insert(k.clone(), merged);
            }
            Value::Object(out)
        }
        _ => patch.clone(),
    }
}

/// A line of `load_order.txt`.
#[derive(Debug, Clone, PartialEq)]
pub enum OrderLine {
    /// A plugin, on or commented out.
    Plugin { name: String, on: bool },
    /// Anything else (comments, blank lines), kept as written.
    Text(String),
}

pub fn read_order(text: &str) -> Vec<OrderLine> {
    text.lines()
        .map(|l| {
            let t = l.trim();
            if let Some(rest) = t.strip_prefix('#') {
                let name = rest.trim();
                if name.ends_with(".json") && !name.contains(' ') {
                    return OrderLine::Plugin {
                        name: name.to_string(),
                        on: false,
                    };
                }
                return OrderLine::Text(l.to_string());
            }
            let name = t.split('#').next().unwrap_or("").trim();
            if name.is_empty() {
                OrderLine::Text(l.to_string())
            } else {
                OrderLine::Plugin {
                    name: name.to_string(),
                    on: true,
                }
            }
        })
        .collect()
}

pub fn write_order(lines: &[OrderLine]) -> String {
    let mut out = String::new();
    for l in lines {
        match l {
            OrderLine::Plugin { name, on: true } => out.push_str(name),
            OrderLine::Plugin { name, on: false } => {
                out.push_str("# ");
                out.push_str(name);
            }
            OrderLine::Text(t) => out.push_str(t),
        }
        out.push('\n');
    }
    out
}

/// The plugins in order (on and off), then plugin files in `plugins/` the order doesn't name.
pub fn plugins(root: &Path) -> (Vec<OrderLine>, Vec<String>) {
    let order = std::fs::read_to_string(root.join("plugins/load_order.txt")).unwrap_or_default();
    let lines = read_order(&order);
    let named: BTreeSet<String> = lines
        .iter()
        .filter_map(|l| match l {
            OrderLine::Plugin { name, .. } => Some(name.clone()),
            OrderLine::Text(_) => None,
        })
        .collect();
    let mut unlisted: Vec<String> = std::fs::read_dir(root.join("plugins"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".json") && !named.contains(n))
        .collect();
    unlisted.sort();
    (lines, unlisted)
}

/// What one plugin's entry does to one field (or, with `field` empty, to the whole record).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Does {
    /// Adds a record no earlier file has.
    Adds,
    /// Changes a field to a new value.
    Changes,
    /// Sets a field to the value it already has: a no-op, cleanable.
    Same,
    /// Removes a record.
    Deletes,
    /// Removes a record no earlier file has.
    DeletesNothing,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub kind: String,
    pub id: String,
    pub field: String,
    pub does: Does,
    /// The value before this plugin, and after it.
    pub before: Option<Value>,
    pub value: Option<Value>,
    /// The file that defined the record (for changes).
    pub master: String,
    /// A later plugin whose value stands instead (or that deleted the record).
    pub lost_to: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub file: String,
    pub error: Option<String>,
    pub changes: Vec<Change>,
}

impl Report {
    pub fn count(&self, does: Does) -> usize {
        self.changes.iter().filter(|c| c.does == does).count()
    }

    pub fn lost(&self) -> usize {
        self.changes.iter().filter(|c| c.lost_to.is_some()).count()
    }

    /// The files whose records it changes.
    pub fn masters(&self) -> BTreeSet<String> {
        self.changes
            .iter()
            .filter(|c| matches!(c.does, Does::Changes | Does::Same | Does::Deletes))
            .map(|c| c.master.clone())
            .filter(|m| *m != self.file)
            .collect()
    }

    /// Records touched.
    pub fn records(&self) -> usize {
        self.changes
            .iter()
            .map(|c| (&c.kind, &c.id))
            .collect::<BTreeSet<_>>()
            .len()
    }
}

/// Load `files` (the game's records then the plugins on, in order; each `(name, text)`) and
/// say what every plugin does. Files that aren't plugins (`records/…`) get no report.
pub fn reports(files: &[(String, String)]) -> Vec<Report> {
    // Each record's data and the file that defined it.
    let mut state: BTreeMap<(String, String), (Map<String, Value>, String)> = BTreeMap::new();
    let mut out: Vec<Report> = Vec::new();
    for (name, text) in files {
        let plugin = name.starts_with("plugins/");
        let mut report = Report {
            file: name.clone(),
            ..Default::default()
        };
        let parsed = serde_json::from_str::<Value>(text)
            .map_err(|e| e.to_string())
            .and_then(|v| entries(&v));
        let list = match parsed {
            Ok(l) => l,
            Err(e) => {
                report.error = Some(e);
                if plugin {
                    out.push(report);
                }
                continue;
            }
        };
        for e in list {
            let key = (e.kind.clone(), e.id.clone());
            let ch = |field: &str, does: Does, before, value, master: &str| Change {
                kind: e.kind.clone(),
                id: e.id.clone(),
                field: field.to_string(),
                does,
                before,
                value,
                master: master.to_string(),
                lost_to: None,
            };
            if e.delete {
                match state.remove(&key) {
                    Some((_, master)) => {
                        report
                            .changes
                            .push(ch("", Does::Deletes, None, None, &master))
                    }
                    None => report
                        .changes
                        .push(ch("", Does::DeletesNothing, None, None, "")),
                }
                continue;
            }
            match state.get_mut(&key) {
                Some((data, master)) => {
                    for (f, v) in &e.fields {
                        let before = data.get(f).cloned();
                        let after = merge(before.as_ref(), v);
                        let does = if before.as_ref() == Some(&after) {
                            Does::Same
                        } else {
                            Does::Changes
                        };
                        report
                            .changes
                            .push(ch(f, does, before, Some(after.clone()), master));
                        data.insert(f.clone(), after);
                    }
                }
                None => {
                    report.changes.push(ch(
                        "",
                        Does::Adds,
                        None,
                        Some(Value::Object(e.fields.clone())),
                        name,
                    ));
                    state.insert(key, (e.fields.clone(), name.clone()));
                }
            }
        }
        if plugin {
            out.push(report);
        }
    }
    // Who loses: a change whose value isn't the one that stands, to the last plugin that set it.
    let mut last: BTreeMap<(String, String, String), String> = BTreeMap::new();
    let mut deleted_by: BTreeMap<(String, String), String> = BTreeMap::new();
    for r in &out {
        for c in &r.changes {
            match c.does {
                Does::Deletes => {
                    deleted_by.insert((c.kind.clone(), c.id.clone()), r.file.clone());
                }
                Does::Changes | Does::Same => {
                    last.insert(
                        (c.kind.clone(), c.id.clone(), c.field.clone()),
                        r.file.clone(),
                    );
                }
                Does::Adds | Does::DeletesNothing => {}
            }
        }
    }
    for r in &mut out {
        let file = r.file.clone();
        for c in &mut r.changes {
            let key = (c.kind.clone(), c.id.clone());
            let final_value = state.get(&key).and_then(|(d, _)| d.get(&c.field));
            match c.does {
                Does::Changes => {
                    if !state.contains_key(&key) {
                        c.lost_to = deleted_by.get(&key).cloned();
                    } else if final_value != c.value.as_ref() {
                        c.lost_to = last
                            .get(&(c.kind.clone(), c.id.clone(), c.field.clone()))
                            .cloned()
                            .filter(|w| *w != file);
                    }
                }
                Does::Adds if !state.contains_key(&key) => {
                    c.lost_to = deleted_by.get(&key).cloned();
                }
                _ => {}
            }
        }
    }
    out
}

/// A plugin file's text with its no-op fields taken out (records left with nothing to change
/// go too). `same` names them as (kind, id, field). Keeps the file's key order and spelling.
pub fn clean(text: &str, same: &BTreeSet<(String, String, String)>) -> Result<String, String> {
    let mut doc = ojson::parse(text)?;
    let default_kind = doc.get("kind").and_then(OJson::as_str).map(str::to_string);
    let list = match &mut doc {
        OJson::Arr(list) => list,
        OJson::Obj(_) => match doc.get_mut("records") {
            Some(OJson::Arr(list)) => list,
            _ => return Err("a single-record file: edit it by hand".into()),
        },
        _ => return Err("not a records file".into()),
    };
    list.retain_mut(|rec| {
        let kind = rec
            .get("kind")
            .and_then(OJson::as_str)
            .map(str::to_string)
            .or_else(|| default_kind.clone())
            .unwrap_or_default();
        let id = rec
            .get("id")
            .and_then(OJson::as_str)
            .unwrap_or("")
            .to_string();
        let fields: Vec<String> = match rec {
            OJson::Obj(f) => f.iter().map(|(k, _)| k.clone()).collect(),
            _ => return true,
        };
        let mut removed = false;
        for f in fields {
            if same.contains(&(kind.clone(), id.clone(), f.clone())) {
                rec.remove(&f);
                removed = true;
            }
        }
        // Keep it unless the cleaning left only its kind and id.
        let left = match rec {
            OJson::Obj(f) => f.iter().filter(|(k, _)| k != "id" && k != "kind").count(),
            _ => 1,
        };
        !(removed && left == 0)
    });
    let indent = ojson::indent_of(text);
    let mut out = doc.print(indent);
    if text.ends_with('\n') && !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, v: Value) -> (String, String) {
        (name.to_string(), v.to_string())
    }

    #[test]
    fn what_each_plugin_does() {
        use serde_json::json;
        let files = vec![
            file(
                "records/items.json",
                json!({"kind": "item", "records": [
                    {"id": "sword", "damage": 10, "value": 30, "look": {"tint": 1, "wear": 0}},
                    {"id": "axe", "damage": 12},
                ]}),
            ),
            file(
                "plugins/a.json",
                json!({"kind": "item", "records": [
                    {"id": "sword", "damage": 14, "value": 30, "look": {"wear": 0}},
                    {"id": "dagger", "damage": 4},
                ]}),
            ),
            file(
                "plugins/b.json",
                json!([
                    {"kind": "item", "id": "sword", "damage": 12},
                    {"kind": "item", "id": "axe", "delete": true},
                    {"kind": "item", "id": "mace", "delete": true},
                ]),
            ),
        ];
        let r = reports(&files);
        assert_eq!(r.len(), 2);
        let a = &r[0];
        assert_eq!(a.count(Does::Changes), 1);
        assert_eq!(a.count(Does::Same), 2, "value and look.wear are no-ops");
        assert_eq!(a.count(Does::Adds), 1);
        assert_eq!(a.lost(), 1, "b sets the sword's damage after a");
        let lost = a.changes.iter().find(|c| c.lost_to.is_some()).unwrap();
        assert_eq!(
            (lost.field.as_str(), lost.lost_to.as_deref()),
            ("damage", Some("plugins/b.json"))
        );
        assert_eq!(
            a.masters(),
            BTreeSet::from(["records/items.json".to_string()])
        );
        let b = &r[1];
        assert_eq!(b.count(Does::Deletes), 1);
        assert_eq!(b.count(Does::DeletesNothing), 1);
        assert_eq!(b.lost(), 0);
    }

    #[test]
    fn cleaning_keeps_the_rest_of_the_file() {
        let text = "{\n \"kind\": \"item\",\n \"records\": [\n  {\n   \"id\": \"sword\",\n   \"damage\": 14,\n   \"value\": 30\n  },\n  {\n   \"id\": \"axe\",\n   \"value\": 5\n  }\n ]\n}\n";
        let same = BTreeSet::from([
            ("item".to_string(), "sword".to_string(), "value".to_string()),
            ("item".to_string(), "axe".to_string(), "value".to_string()),
        ]);
        let out = clean(text, &same).unwrap();
        assert_eq!(
            out,
            "{\n \"kind\": \"item\",\n \"records\": [\n  {\n   \"id\": \"sword\",\n   \"damage\": 14\n  }\n ]\n}\n"
        );
    }

    #[test]
    fn load_order_lines_round_trip() {
        let text = "# Plugins, loaded in order.\nbetter.json\n# off.json\n\nlast.json # note\n";
        let lines = read_order(text);
        assert_eq!(
            lines[2],
            OrderLine::Plugin {
                name: "off.json".into(),
                on: false
            }
        );
        let back = write_order(&lines);
        assert_eq!(
            back,
            "# Plugins, loaded in order.\nbetter.json\n# off.json\n\nlast.json\n"
        );
    }
}
