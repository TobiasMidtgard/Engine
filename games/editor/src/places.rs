//! The story's places (`places/*.places`, JSON with `//` comments, read by
//! `engine_script::quest_world`): read with the line each one is on, written back a line at a
//! time so a moved place is a one-line diff, and who uses each (quests and people). Drawn on
//! the Valley map by [`crate::places_ui`]; round notes in editor-import.md (Round 32).
//!
//! The Creation Kit marks references a quest can find with a Location Ref Type drawn as a
//! coloured square in the render window; here each place is a ring on the map at its radius,
//! and the names quests and people use are checked against the places files.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::records::{self, Catalog};

/// A places file as read.
#[derive(Debug, Clone)]
pub struct PlaceFile {
    pub path: PathBuf,
    /// Relative to the records root, for people.
    pub rel: String,
    pub text: String,
}

/// One place: its fields, its file and the line it is on (None when it spans lines: shown,
/// not moved).
#[derive(Debug, Clone)]
pub struct Place {
    pub file: usize,
    pub line: Option<usize>,
    pub data: Map<String, Value>,
}

impl Place {
    pub fn id(&self) -> &str {
        self.data.get("id").and_then(Value::as_str).unwrap_or("")
    }
}

/// Its name for people.
pub fn name_of(data: &Map<String, Value>) -> String {
    data.get("name")
        .and_then(Value::as_str)
        .or_else(|| data.get("id").and_then(Value::as_str))
        .unwrap_or("")
        .to_string()
}

pub fn text_of<'a>(data: &'a Map<String, Value>, field: &str) -> &'a str {
    data.get(field).and_then(Value::as_str).unwrap_or("")
}

/// Where it is, when `at` is a position (it can also name an entity).
pub fn position(data: &Map<String, Value>) -> Option<[f64; 3]> {
    let a = data.get("at")?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
}

/// Its radius, m (the quest world's default is 25).
pub fn radius(data: &Map<String, Value>) -> f64 {
    data.get("radius").and_then(Value::as_f64).unwrap_or(25.0)
}

/// Rooms, cellars and the like stand on floors, not on the ground.
pub fn indoors(data: &Map<String, Value>) -> bool {
    matches!(
        text_of(data, "kind"),
        "room" | "cellar" | "store" | "hearth" | "door" | "stable" | "inn"
    ) || data.contains_key("height")
}

#[derive(Debug, Clone, Default)]
pub struct Places {
    pub files: Vec<PlaceFile>,
    pub places: Vec<Place>,
    pub errors: Vec<String>,
}

impl Places {
    pub fn get(&self, id: &str) -> Option<&Place> {
        self.places.iter().find(|p| p.id() == id)
    }

    pub fn ids(&self) -> BTreeSet<String> {
        self.places.iter().map(|p| p.id().to_string()).collect()
    }
}

/// Every places file under the records root's script folders.
pub fn load(root: &Path) -> Places {
    let mut out = Places::default();
    for dir in records::script_folders(root) {
        for path in records::files_with(&dir.join("places"), &["places"]) {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            read_into(&mut out, PlaceFile { path, rel, text });
        }
    }
    out
}

/// Strips the `//` comment lines (the quest world reads them the same way).
fn clean(text: &str) -> String {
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

/// Reads one file's places into `out`.
pub fn read_into(out: &mut Places, file: PlaceFile) {
    let index = out.files.len();
    let all: Vec<Map<String, Value>> = match serde_json::from_str::<Value>(&clean(&file.text)) {
        Ok(v) => v
            .get("places")
            .or(Some(&v))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_object().cloned())
            .collect(),
        Err(e) => {
            out.errors.push(format!("{}: {e}", file.rel));
            Vec::new()
        }
    };
    // Lines that hold a whole place.
    let mut on_line: BTreeMap<String, usize> = BTreeMap::new();
    for (n, l) in file.text.lines().enumerate() {
        let t = l.trim().trim_end_matches(',');
        if t.starts_with('{')
            && t.ends_with('}')
            && let Ok(Value::Object(m)) = serde_json::from_str::<Value>(t)
            && let Some(id) = m.get("id").and_then(Value::as_str)
        {
            on_line.insert(id.to_string(), n);
        }
    }
    for data in all {
        let line = data
            .get("id")
            .and_then(Value::as_str)
            .and_then(|id| on_line.get(id).copied());
        out.places.push(Place {
            file: index,
            line,
            data,
        });
    }
    out.files.push(file);
}

// ------------------------------------------------------------------------- writing

/// A value printed the way the places files are: `{ "k": v, ... }` and `[a, b]` on one line.
pub fn print(v: &Value) -> String {
    match v {
        Value::Object(m) if m.is_empty() => "{}".into(),
        Value::Object(m) => {
            let inner: Vec<String> = m
                .iter()
                .map(|(k, v)| format!("{}: {}", Value::String(k.clone()), print(v)))
                .collect();
            format!("{{ {} }}", inner.join(", "))
        }
        Value::Array(a) => format!("[{}]", a.iter().map(print).collect::<Vec<_>>().join(", ")),
        other => other.to_string(),
    }
}

/// The order the places files write a place's fields in.
const FIELD_ORDER: [&str; 8] = [
    "id", "name", "kind", "keywords", "region", "at", "radius", "height",
];

/// A place printed on one line with its fields in `order` (the line's own order when it is
/// rewritten), then the usual order, then the rest.
pub fn print_place(data: &Map<String, Value>, order: &[String]) -> String {
    let mut keys: Vec<&str> = Vec::new();
    for k in order
        .iter()
        .map(String::as_str)
        .chain(FIELD_ORDER)
        .chain(data.keys().map(String::as_str))
    {
        if data.contains_key(k) && !keys.contains(&k) {
            keys.push(k);
        }
    }
    let inner: Vec<String> = keys
        .iter()
        .map(|k| format!("{}: {}", Value::String((*k).to_string()), print(&data[*k])))
        .collect();
    format!("{{ {} }}", inner.join(", "))
}

/// The field names of the object on a line, in their order.
fn key_order(line: &str) -> Vec<String> {
    match crate::ojson::parse(line.trim().trim_end_matches(',')) {
        Ok(crate::ojson::OJson::Obj(fields)) => fields.into_iter().map(|(k, _)| k).collect(),
        _ => Vec::new(),
    }
}

/// A coordinate to a tenth of a meter, whole numbers without a point.
pub fn coord(f: f64) -> Value {
    let r = (f * 10.0).round() / 10.0;
    crate::sheet::json_number(r, r.fract() == 0.0)
}

fn lines_of(text: &str) -> (Vec<String>, bool) {
    (
        text.lines().map(str::to_string).collect(),
        text.ends_with('\n'),
    )
}

fn join(lines: &[String], trailing: bool) -> String {
    let mut s = lines.join("\n");
    if trailing {
        s.push('\n');
    }
    s
}

/// `text` with the place on `line` replaced by `data` (indent and comma kept).
pub fn replace_line(text: &str, line: usize, data: &Map<String, Value>) -> Result<String, String> {
    let (mut lines, trailing) = lines_of(text);
    let old = lines.get(line).ok_or("the place's line is gone")?;
    let indent: String = old.chars().take_while(|c| c.is_whitespace()).collect();
    let comma = if old.trim_end().ends_with(',') {
        ","
    } else {
        ""
    };
    let order = key_order(old);
    lines[line] = format!("{indent}{}{comma}", print_place(data, &order));
    Ok(join(&lines, trailing))
}

/// `text` without the place on `line` (the comma moved off the new last place).
pub fn remove_line(text: &str, line: usize) -> Result<String, String> {
    let (mut lines, trailing) = lines_of(text);
    if line >= lines.len() {
        return Err("the place's line is gone".into());
    }
    let had_comma = lines[line].trim_end().ends_with(',');
    lines.remove(line);
    if !had_comma {
        // It was the last place: the one before it loses its comma.
        if let Some(prev) = (0..line).rev().find(|&i| {
            let t = lines[i].trim();
            !t.is_empty() && !t.starts_with("//")
        }) && lines[prev].trim_end().ends_with(',')
            && lines[prev].trim_start().starts_with('{')
        {
            let t = lines[prev].trim_end().trim_end_matches(',').to_string();
            lines[prev] = t;
        }
    }
    Ok(join(&lines, trailing))
}

/// `text` with a new place after the last one-line place (or the list's opening).
pub fn insert_place(text: &str, data: &Map<String, Value>) -> Result<String, String> {
    let (mut lines, trailing) = lines_of(text);
    let printed = print_place(data, &[]);
    let last = (0..lines.len()).rev().find(|&i| {
        let t = lines[i].trim().trim_end_matches(',');
        t.starts_with("{ \"id\"") && t.ends_with('}')
    });
    match last {
        Some(i) => {
            let indent: String = lines[i].chars().take_while(|c| c.is_whitespace()).collect();
            let comma = lines[i].trim_end().ends_with(',');
            if !comma {
                lines[i].push(',');
            }
            let tail = if comma { "," } else { "" };
            lines.insert(i + 1, format!("{indent}{printed}{tail}"));
        }
        None => {
            let open = lines
                .iter()
                .position(|l| l.contains("\"places\"") && l.contains('['))
                .ok_or("no \"places\" list in the file")?;
            let close_empty = lines[open].trim_end().ends_with("[]");
            if close_empty {
                let l = lines[open].replace("[]", "[");
                lines[open] = l;
                lines.insert(open + 1, format!("    {printed}"));
                lines.insert(open + 2, "  ]".into());
            } else {
                lines.insert(open + 1, format!("    {printed}"));
            }
        }
    }
    Ok(join(&lines, trailing))
}

/// A blank places file (what a new one would start as).
#[cfg(test)]
fn new_file_text() -> String {
    "// Places quests walk you to and people spend their days in (made in the editor).\n{\n  \"places\": []\n}\n".into()
}

// ------------------------------------------------------------------------- who uses them

/// A record that names a place.
#[derive(Debug, Clone, PartialEq)]
pub struct Use {
    pub kind: String,
    pub id: String,
    /// Where in the record (a JSON path) and what it says there, for people.
    pub path: String,
    pub what: String,
}

/// Looks like a place id (lower case, no spaces) rather than an entity's or role's name.
pub fn id_like(s: &str) -> bool {
    !s.is_empty()
        && s.len() < 48
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
        && s.chars().next().is_some_and(|c| c.is_ascii_lowercase())
}

/// Story calls whose first argument is a place.
const PLACE_CALLS: [&str; 5] = [
    "inside(\"",
    "visited_place(\"",
    "enter(\"",
    "leave(\"",
    "near(\"",
];

/// Fields that hold a place in quests and people.
const QUEST_FIELDS: [&str; 5] = ["at", "room", "place", "to_place", "where"];

fn walk(
    v: &Value,
    path: &str,
    field: &str,
    known: &BTreeSet<String>,
    out: &mut Vec<(String, String, String)>,
) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                walk(x, &format!("{path}/{k}"), k, known, out);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                walk(x, &format!("{path}/{i}"), field, known, out);
            }
        }
        Value::String(s) => {
            if QUEST_FIELDS.contains(&field) && (known.contains(s) || id_like(s)) {
                out.push((s.clone(), path.to_string(), format!("{field}: {s}")));
            }
            for call in PLACE_CALLS {
                let mut rest = s.as_str();
                while let Some(i) = rest.find(call) {
                    let after = &rest[i + call.len()..];
                    if let Some(end) = after.find('"') {
                        let id = &after[..end];
                        out.push((
                            id.to_string(),
                            path.to_string(),
                            format!("{}{id}\")", &call[..call.len() - 1]),
                        ));
                    }
                    rest = after;
                }
            }
        }
        _ => {}
    }
}

/// Who names each place (by id), and the ids named that no places file has, with who.
pub fn uses(catalog: &Catalog, places: &Places) -> BTreeMap<String, Vec<Use>> {
    let known = places.ids();
    let mut out: BTreeMap<String, Vec<Use>> = BTreeMap::new();
    for kind in records::PEOPLE_KINDS {
        for r in catalog.of_kind(kind) {
            for f in crate::people_ui::PLACE_FIELDS {
                if let Some(s) = r.data.get(f).and_then(Value::as_str)
                    && !s.is_empty()
                {
                    out.entry(s.to_string()).or_default().push(Use {
                        kind: r.kind.clone(),
                        id: r.id.clone(),
                        path: format!("/{f}"),
                        what: format!("{f}: {s}"),
                    });
                }
            }
            let blocks = r.data.get("day").and_then(|d| d.get("blocks"));
            for (i, b) in blocks
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .enumerate()
            {
                if let Some(s) = b.get("room").and_then(Value::as_str)
                    && !s.is_empty()
                {
                    let act = b.get("activity").and_then(Value::as_str).unwrap_or("day");
                    out.entry(s.to_string()).or_default().push(Use {
                        kind: r.kind.clone(),
                        id: r.id.clone(),
                        path: format!("/day/blocks/{i}/room"),
                        what: format!("{act} in {s}"),
                    });
                }
            }
        }
    }
    // Notices hang on a board named by its place id ("board": "halfbell").
    for r in catalog.of_kind("notice") {
        if let Some(s) = r.data.get("board").and_then(Value::as_str)
            && !s.is_empty()
        {
            out.entry(s.to_string()).or_default().push(Use {
                kind: r.kind.clone(),
                id: r.id.clone(),
                path: "/board".into(),
                what: format!("notice on the board: {}", r.label()),
            });
        }
    }
    for r in catalog.of_kind("quest") {
        let mut found = Vec::new();
        walk(&Value::Object(r.data.clone()), "", "", &known, &mut found);
        for (id, path, what) in found {
            let list = out.entry(id).or_default();
            if !list.iter().any(|u| u.id == r.id && u.what == what) {
                list.push(Use {
                    kind: "quest".into(),
                    id: r.id.clone(),
                    path,
                    what,
                });
            }
        }
    }
    out
}

/// A quest's stages in order, each with the places it sends the player to.
pub fn quest_route(
    quest: &Map<String, Value>,
    known: &BTreeSet<String>,
) -> Vec<(String, Vec<String>)> {
    let stages: Vec<&Map<String, Value>> = quest
        .get("stages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .collect();
    let by_id: BTreeMap<&str, &Map<String, Value>> = stages
        .iter()
        .filter_map(|s| Some((s.get("id")?.as_str()?, *s)))
        .collect();
    // Walk from the start along each stage's first exit, then the rest in file order.
    let mut order: Vec<&str> = Vec::new();
    let mut at = quest
        .get("start")
        .and_then(Value::as_str)
        .or_else(|| stages.first().and_then(|s| s.get("id")?.as_str()));
    while let Some(id) = at {
        if order.contains(&id) || !by_id.contains_key(id) {
            break;
        }
        order.push(id);
        at = by_id[id]
            .get("next")
            .and_then(Value::as_array)
            .and_then(|n| n.first())
            .and_then(|n| n.get("to"))
            .and_then(Value::as_str);
    }
    let mut out = Vec::new();
    for id in order {
        let s = by_id[id];
        let mut found = Vec::new();
        for f in ["objectives", "do"] {
            if let Some(v) = s.get(f) {
                walk(v, "", "", known, &mut found);
            }
        }
        let mut ids: Vec<String> = Vec::new();
        for (p, _, _) in found {
            if known.contains(&p) && !ids.contains(&p) {
                ids.push(p);
            }
        }
        out.push((id.to_string(), ids));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn valley() -> PlaceFile {
        let path = PathBuf::from(format!(
            "{}/../../assets/rpg/scripts/places/valley.places",
            env!("CARGO_MANIFEST_DIR")
        ));
        let text = std::fs::read_to_string(&path).unwrap();
        PlaceFile {
            path,
            rel: "rpg/scripts/places/valley.places".into(),
            text,
        }
    }

    #[test]
    fn the_valley_places_print_back_line_for_line() {
        let mut ps = Places::default();
        read_into(&mut ps, valley());
        assert!(ps.errors.is_empty(), "{:?}", ps.errors);
        assert!(ps.places.len() > 20);
        let text = ps.files[0].text.clone();
        for p in &ps.places {
            let line = p.line.expect("one line each");
            let again = replace_line(&text, line, &p.data).unwrap();
            assert_eq!(again, text, "{} doesn't print back", p.id());
        }
        let cellar = ps.get("tavern.cellar").unwrap();
        assert_eq!(position(&cellar.data), Some([76.0, 0.0, 70.0]));
        assert!(indoors(&cellar.data));
    }

    #[test]
    fn a_moved_place_is_one_line_and_new_and_removed_places_keep_the_list_valid() {
        let mut ps = Places::default();
        read_into(&mut ps, valley());
        let text = ps.files[0].text.clone();
        let farm = ps.get("farm").unwrap();
        let mut d = farm.data.clone();
        d.insert(
            "at".into(),
            json!([coord(130.04), coord(0.0), coord(-36.55)]),
        );
        let moved = replace_line(&text, farm.line.unwrap(), &d).unwrap();
        let changed: Vec<(&str, &str)> = text
            .lines()
            .zip(moved.lines())
            .filter(|(a, b)| a != b)
            .collect();
        assert_eq!(changed.len(), 1);
        assert!(
            changed[0].1.contains("\"at\": [130, 0, -36.5]")
                || changed[0].1.contains("\"at\": [130, 0, -36.6]"),
            "{}",
            changed[0].1
        );

        let new = json!({"id": "smithy", "name": "the smithy", "kind": "smithy", "at": [10, 0, 5], "radius": 4});
        let added = insert_place(&moved, new.as_object().unwrap()).unwrap();
        let mut again = Places::default();
        read_into(
            &mut again,
            PlaceFile {
                text: added.clone(),
                ..valley()
            },
        );
        assert!(again.errors.is_empty(), "{:?}", again.errors);
        assert_eq!(again.places.len(), ps.places.len() + 1);
        let smithy = again.get("smithy").unwrap();
        assert!(smithy.line.is_some());

        // Remove the last place: the list stays valid JSON.
        let removed = remove_line(&added, smithy.line.unwrap()).unwrap();
        let mut after = Places::default();
        read_into(
            &mut after,
            PlaceFile {
                text: removed,
                ..valley()
            },
        );
        assert!(after.errors.is_empty(), "{:?}", after.errors);
        assert_eq!(after.places.len(), ps.places.len());

        let empty = insert_place(&new_file_text(), new.as_object().unwrap()).unwrap();
        let mut e = Places::default();
        read_into(
            &mut e,
            PlaceFile {
                text: empty,
                ..valley()
            },
        );
        assert!(e.errors.is_empty(), "{:?}", e.errors);
        assert_eq!(e.places.len(), 1);
    }

    #[test]
    fn quests_name_places_in_fields_and_calls() {
        let known: BTreeSet<String> = ["tavern.cellar", "tavern.common", "river_bank"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let q = json!({
            "start": "a",
            "stages": [
                {"id": "a", "objectives": [{"text": "Go", "at": "tavern.common"}], "next": [{"to": "b", "when": "inside(\"tavern.cellar\")"}]},
                {"id": "b", "do": [{"spawn": "Rat", "at": "tavern.cellar"}], "objectives": [{"at": "Cellar lantern"}, {"at": "@innkeeper"}], "next": [{"to": "c"}]},
                {"id": "c", "objectives": [{"at": "river_bank"}, {"at": "the_mill"}]}
            ]
        });
        let route = quest_route(q.as_object().unwrap(), &known);
        assert_eq!(
            route,
            vec![
                ("a".to_string(), vec!["tavern.common".to_string()]),
                ("b".to_string(), vec!["tavern.cellar".to_string()]),
                ("c".to_string(), vec!["river_bank".to_string()]),
            ]
        );
        let mut found = Vec::new();
        walk(&q, "", "", &known, &mut found);
        let ids: BTreeSet<&str> = found.iter().map(|f| f.0.as_str()).collect();
        assert!(ids.contains("tavern.cellar") && ids.contains("the_mill"));
        assert!(!ids.contains("Cellar lantern") && !ids.contains("@innkeeper"));
        assert!(id_like("mill.yard") && !id_like("Kit Fenn") && !id_like("@innkeeper"));
    }
}
