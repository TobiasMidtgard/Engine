//! Stand-ins: what the records and quests still fake, gathered for the people who will write
//! it (articy:draft's per-object status and its "unfinished" filter; Yarn Spinner's line
//! status; the "TODO" passes a Creation Kit project runs before a release).
//!
//! Four kinds of placeholder, each as the data marks it:
//! * **Names**: a person with `"stand_in": true` has a name the story hasn't given yet.
//! * **Texts**: a quest's `summary` or a stage's `log`, or a notice's `text`, that says
//!   "STAND-IN" (or begins with "stand-in").
//! * **Fakes**: a quest step with a `"stand_in"` note: the game does something simpler (a
//!   rabbit for a cellar rat) until a module can do what the note says.
//! * **Looks**: armour or clothing with no `look` (engine_rpg's `ItemLook`: what it looks like
//!   worn), so it doesn't show on the body yet.
//!
//! Dialogue lines carry their own `#status:` (engine_script::lines), counted by the UI.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::records::Catalog;

/// A text still to write.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    /// `"quest.<id>"` or `"notice.<id>"`.
    pub reference: String,
    /// The stage it belongs to ("" for the quest's own summary or a notice).
    pub stage: String,
    /// The field: "summary", "log" or "text".
    pub field: String,
    pub text: String,
}

/// A quest step the game fakes for now.
#[derive(Debug, Clone, PartialEq)]
pub struct Fake {
    pub reference: String,
    pub stage: String,
    /// What the step does now: its `api` (`npc.spawn_animal`), else `spawn`, `script`.
    pub does: String,
    /// What it stands in for (the note).
    pub note: String,
    /// The module that would make it real, from the api's prefix ("" if none).
    pub module: &'static str,
}

/// Everything still a stand-in.
#[derive(Debug, Clone, Default)]
pub struct Scan {
    /// People whose names are stand-ins (`"person.<id>"`), and how many people there are.
    pub names: Vec<String>,
    pub people: usize,
    pub texts: Vec<Text>,
    /// Every summary, log and notice text, written or not.
    pub texts_total: usize,
    pub fakes: Vec<Fake>,
    /// By worn category ([`WORN`]): (items without a look, items).
    pub looks: BTreeMap<String, (usize, usize)>,
}

impl Scan {
    pub fn looks_missing(&self) -> usize {
        self.looks.values().map(|v| v.0).sum()
    }

    pub fn items(&self) -> usize {
        self.looks.values().map(|v| v.1).sum()
    }
}

/// The item categories a `look` dresses the body for.
pub const WORN: [&str; 2] = ["armour", "clothing"];

/// Is this text a placeholder? "STAND-IN" anywhere, or "stand-in" to begin with.
pub fn is_stand_in(text: &str) -> bool {
    text.contains("STAND-IN") || text.trim_start().to_lowercase().starts_with("stand-in")
}

/// The module a quest step's api belongs to.
pub fn module_of(api: &str) -> &'static str {
    match api.split('.').next().unwrap_or("") {
        "npc" => "NPC AI",
        "fire" => "Fire and smoke",
        "rpg" => "RPG",
        "audio" => "Audio",
        "weather" => "Weather",
        "water" => "Water",
        "magic" => "Magic",
        "anim" => "Animation",
        "ui" => "UI",
        _ => "",
    }
}

pub fn scan(catalog: &Catalog) -> Scan {
    let mut out = Scan::default();
    for r in catalog.of_kind("person") {
        out.people += 1;
        if r.data.get("stand_in").and_then(Value::as_bool) == Some(true) {
            out.names.push(r.reference());
        }
    }
    for r in catalog.of_kind("quest") {
        let data = Value::Object(r.data.clone());
        let reference = r.reference();
        if let Some(s) = data.get("summary").and_then(Value::as_str) {
            out.texts_total += 1;
            if is_stand_in(s) {
                out.texts.push(Text {
                    reference: reference.clone(),
                    stage: String::new(),
                    field: "summary".into(),
                    text: s.to_string(),
                });
            }
        }
        for stage in data
            .get("stages")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let name = stage
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if let Some(s) = stage.get("log").and_then(Value::as_str) {
                out.texts_total += 1;
                if is_stand_in(s) {
                    out.texts.push(Text {
                        reference: reference.clone(),
                        stage: name.clone(),
                        field: "log".into(),
                        text: s.to_string(),
                    });
                }
            }
            fakes_in(stage, &reference, &name, &mut out.fakes);
        }
    }
    for r in catalog.of_kind("notice") {
        if let Some(s) = r.data.get("text").and_then(Value::as_str) {
            out.texts_total += 1;
            if is_stand_in(s) {
                out.texts.push(Text {
                    reference: r.reference(),
                    stage: String::new(),
                    field: "text".into(),
                    text: s.to_string(),
                });
            }
        }
    }
    for r in catalog.of_kind("item") {
        let category = r
            .data
            .get("category")
            .and_then(Value::as_str)
            .unwrap_or("other")
            .to_string();
        if !WORN.contains(&category.as_str()) {
            continue;
        }
        let e = out.looks.entry(category).or_default();
        e.1 += 1;
        if !r.data.contains_key("look") {
            e.0 += 1;
        }
    }
    out
}

/// Steps with a `stand_in` note anywhere in a stage.
fn fakes_in(v: &Value, reference: &str, stage: &str, out: &mut Vec<Fake>) {
    match v {
        Value::Object(m) => {
            if let Some(note) = m.get("stand_in").and_then(Value::as_str) {
                let api = m.get("api").and_then(Value::as_str).unwrap_or("");
                let does = if !api.is_empty() {
                    api.to_string()
                } else {
                    ["spawn", "script", "person"]
                        .iter()
                        .find(|k| m.contains_key(**k))
                        .map_or("a step".to_string(), |k| k.to_string())
                };
                out.push(Fake {
                    reference: reference.to_string(),
                    stage: stage.to_string(),
                    does,
                    note: note.to_string(),
                    module: module_of(api),
                });
            }
            for x in m.values() {
                fakes_in(x, reference, stage, out);
            }
        }
        Value::Array(a) => {
            for x in a {
                fakes_in(x, reference, stage, out);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::Rec;
    use engine::world::records::Records;
    use serde_json::json;

    #[test]
    fn stand_ins_are_found_where_the_data_marks_them() {
        let mut r = Records::default();
        r.apply(
            "records/people.json",
            json!({"kind": "person", "records": [
                {"id": "harl", "name": "Harl Brand", "stand_in": true},
                {"id": "kit", "name": "Kit Fenn"}]}),
        );
        r.apply(
            "records/items.json",
            json!({"kind": "item", "records": [
                {"id": "gambeson", "category": "armour", "look": {"top": "gambeson"}},
                {"id": "mail_shirt", "category": "armour"},
                {"id": "bread", "category": "food"}]}),
        );
        r.apply(
            "records/notices.json",
            json!({"kind": "notice", "records": [
                {"id": "mill", "text": "STAND-IN. Old Sorrel stops carts."},
                {"id": "fair", "text": "A fair at Halfbell."}]}),
        );
        let quest = Rec {
            kind: "quest".into(),
            id: "rat".into(),
            data: json!({"summary": "The first job.", "stages": [
                {"id": "job", "log": "STAND-IN. I came looking for work."},
                {"id": "cellar", "log": "A rat the size of a cat.", "do": [
                    {"spawn": "Cellar rat", "api": "npc.spawn_animal",
                     "stand_in": "a rabbit stands in for the rat"},
                    {"script": "actors/door"}]}]})
            .as_object()
            .unwrap()
            .clone(),
            sources: Vec::new(),
            field_sources: BTreeMap::new(),
            quest_file: Some("rpg/scripts/quests/rat.quest".into()),
        };
        let c = Catalog::build(&r, vec![quest], &[]);
        let s = scan(&c);
        assert_eq!(
            (s.names.as_slice(), s.people),
            (&["person.harl".to_string()][..], 2)
        );
        assert_eq!(s.texts_total, 5);
        let texts: Vec<(&str, &str)> = s
            .texts
            .iter()
            .map(|t| (t.reference.as_str(), t.stage.as_str()))
            .collect();
        assert_eq!(texts, [("quest.rat", "job"), ("notice.mill", "")]);
        assert_eq!(s.fakes.len(), 1);
        let f = &s.fakes[0];
        assert_eq!(
            (f.stage.as_str(), f.does.as_str(), f.module),
            ("cellar", "npc.spawn_animal", "NPC AI")
        );
        assert_eq!(s.looks["armour"], (1, 2));
        // Bread has no look and needs none: only worn things are counted.
        assert_eq!((s.looks_missing(), s.items()), (1, 2));
        assert!(is_stand_in("stand-in for the first quest") && !is_stand_in("A stand"));
    }
}
