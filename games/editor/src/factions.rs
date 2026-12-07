//! Who fights whom, read the way the game reads it (the Creation Kit's Faction records and
//! their relations table; Skyrim's "factions are what make NPCs fight").
//!
//! Two places set a body's side ([`engine::world::Faction`]):
//! * **People records**: games/rpg gives a person the hostile side ([`Faction::ENEMY`]) when
//!   their `faction` is "bandit", and no side otherwise: NPC targeting ignores them, so they
//!   never fight and nobody fights them. Every other faction name is a label for the story.
//! * **Quest steps** that call `npc.spawn`: their `args.faction` ("enemy", "rival", "player",
//!   "prey", "predator" or a number; "enemy" when left out), as engine_npc's spawn reads it.
//!
//! Who attacks whom is [`engine::world::faction::default_factions`]: any two different sides
//! are hostile, except that fighters and animals leave each other alone and prey attack no one.

use std::collections::BTreeMap;

use engine::world::Faction;
use engine::world::faction::{Factions, default_factions};
use serde_json::Value;

use crate::records::Catalog;

/// What the game makes of a person record's `faction` (games/rpg `spawn_person`).
pub fn person_side(faction: &str) -> Option<Faction> {
    (faction == "bandit").then_some(Faction::ENEMY)
}

/// A quest spawn's side, as engine_npc's `npc.spawn` reads `args.faction` (enemy if none).
pub fn spawn_side(args: Option<&Value>) -> Result<Faction, String> {
    let Some(v) = args.and_then(|a| a.get("faction")) else {
        return Ok(Faction::ENEMY);
    };
    if let Some(n) = v.as_u64() {
        return Ok(Faction(n as u32));
    }
    Ok(match v.as_str().unwrap_or_default() {
        "player" => Faction::PLAYER,
        "enemy" => Faction::ENEMY,
        "rival" => Faction::RIVAL,
        "prey" => Faction::PREY,
        "predator" => Faction::PREDATOR,
        other => return Err(format!("unknown faction {other:?}")),
    })
}

/// A side's name for people.
pub fn side_name(f: Faction) -> String {
    match f {
        Faction::PLAYER => "the player's side".into(),
        Faction::ENEMY => "enemy".into(),
        Faction::RIVAL => "rival".into(),
        Faction::PREY => "prey".into(),
        Faction::PREDATOR => "predator".into(),
        Faction(n) => format!("side {n}"),
    }
}

/// A faction name from the people records and who has it.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: String,
    /// `person.<id>` references.
    pub members: Vec<String>,
    pub side: Option<Faction>,
}

/// A party a quest stage spawns to fight.
#[derive(Debug, Clone, PartialEq)]
pub struct Party {
    /// Its `spawn` name ("Bandit archer").
    pub label: String,
    pub count: u32,
    pub side: Result<Faction, String>,
    pub squad: Option<u64>,
    /// The person record it is, if any.
    pub person: Option<String>,
    pub at: String,
}

/// One quest stage's fight: everyone it spawns with `npc.spawn`.
#[derive(Debug, Clone, PartialEq)]
pub struct Fight {
    pub quest: String,
    pub stage: String,
    pub parties: Vec<Party>,
}

impl Fight {
    /// The distinct sides in it, the player's first.
    pub fn sides(&self) -> Vec<Faction> {
        let mut out = vec![Faction::PLAYER];
        for p in &self.parties {
            if let Ok(s) = p.side
                && !out.contains(&s)
            {
                out.push(s);
            }
        }
        out
    }
}

/// A person whose record says one thing and a quest's spawn another.
#[derive(Debug, Clone, PartialEq)]
pub struct Mismatch {
    pub person: String,
    pub record: String,
    pub quest: String,
    pub spawned: Faction,
}

#[derive(Debug, Clone, Default)]
pub struct Scan {
    pub groups: Vec<Group>,
    pub households: BTreeMap<String, Vec<String>>,
    pub fights: Vec<Fight>,
    pub mismatches: Vec<Mismatch>,
}

pub fn relations() -> Factions {
    default_factions()
}

pub fn scan(catalog: &Catalog) -> Scan {
    let mut out = Scan::default();
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut faction_of: BTreeMap<String, String> = BTreeMap::new();
    for r in crate::records::PEOPLE_KINDS
        .iter()
        .flat_map(|k| catalog.of_kind(k))
    {
        let text = |k: &str| r.data.get(k).and_then(Value::as_str).unwrap_or("");
        let f = text("faction");
        if !f.is_empty() {
            groups.entry(f.to_string()).or_default().push(r.reference());
            faction_of.insert(r.id.clone(), f.to_string());
        }
        let h = text("household");
        if !h.is_empty() {
            out.households
                .entry(
                    h.trim_start_matches("household.")
                        .trim_start_matches("faction.")
                        .to_string(),
                )
                .or_default()
                .push(r.reference());
        }
    }
    out.groups = groups
        .into_iter()
        .map(|(name, members)| Group {
            side: person_side(&name),
            name,
            members,
        })
        .collect();
    out.groups.sort_by(|a, b| {
        b.members
            .len()
            .cmp(&a.members.len())
            .then(a.name.cmp(&b.name))
    });
    for q in catalog.of_kind("quest") {
        let data = Value::Object(q.data.clone());
        for stage in data
            .get("stages")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let mut parties = Vec::new();
            spawns_in(stage, &mut parties);
            if parties.is_empty() {
                continue;
            }
            for p in &parties {
                if let (Some(person), Ok(side)) = (&p.person, &p.side)
                    && let Some(f) = faction_of.get(person)
                    && person_side(f) != Some(*side)
                    && !out
                        .mismatches
                        .iter()
                        .any(|m| &m.person == person && m.quest == q.reference())
                {
                    out.mismatches.push(Mismatch {
                        person: person.clone(),
                        record: f.clone(),
                        quest: q.reference(),
                        spawned: *side,
                    });
                }
            }
            out.fights.push(Fight {
                quest: q.reference(),
                stage: stage
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                parties,
            });
        }
    }
    out
}

fn spawns_in(v: &Value, out: &mut Vec<Party>) {
    match v {
        Value::Object(m) => {
            if m.get("api").and_then(Value::as_str) == Some("npc.spawn") {
                let text = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                let args = m.get("args");
                out.push(Party {
                    label: text("spawn"),
                    count: m.get("count").and_then(Value::as_u64).unwrap_or(1) as u32,
                    side: spawn_side(args),
                    squad: args.and_then(|a| a.get("squad")).and_then(Value::as_u64),
                    person: m.get("person").and_then(Value::as_str).map(str::to_string),
                    at: text("at"),
                });
            }
            for x in m.values() {
                spawns_in(x, out);
            }
        }
        Value::Array(a) => {
            for x in a {
                spawns_in(x, out);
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
    use std::collections::BTreeMap;

    #[test]
    fn sides_are_read_the_way_the_game_reads_them() {
        let mut r = Records::default();
        r.apply(
            "records/people.json",
            json!({"kind": "person", "records": [
                {"id": "sorrel", "faction": "bandit", "household": "household.mill"},
                {"id": "warden", "faction": "seal_wardens"},
                {"id": "ostrow", "faction": "villager", "household": "household.ostrow"},
                {"id": "hand", "faction": "villager", "household": "household.ostrow"}]}),
        );
        let quest = Rec {
            kind: "quest".into(),
            id: "road".into(),
            data: json!({"stages": [
                {"id": "talk"},
                {"id": "mill", "do": [
                    {"spawn": "Bandit", "count": 3, "api": "npc.spawn",
                     "args": {"faction": "enemy", "squad": 6}},
                    {"spawn": "Sorrel", "person": "sorrel", "api": "npc.spawn", "args": {}},
                    {"spawn": "Grey coat", "count": 2, "person": "warden", "api": "npc.spawn",
                     "args": {"faction": "rival", "squad": 7}}]}]})
            .as_object()
            .unwrap()
            .clone(),
            sources: Vec::new(),
            field_sources: BTreeMap::new(),
            quest_file: Some("q.quest".into()),
        };
        let c = Catalog::build(&r, vec![quest], &[]);
        let s = scan(&c);
        assert_eq!(s.groups[0].name, "villager");
        assert_eq!(s.groups[0].side, None);
        let bandit = s.groups.iter().find(|g| g.name == "bandit").unwrap();
        assert_eq!(bandit.side, Some(Faction::ENEMY));
        assert_eq!(s.households["ostrow"].len(), 2);
        assert_eq!(s.fights.len(), 1);
        let f = &s.fights[0];
        assert_eq!(f.stage, "mill");
        // No faction in args: enemy, as npc.spawn does.
        assert_eq!(f.parties[1].side, Ok(Faction::ENEMY));
        assert_eq!(f.sides(), [Faction::PLAYER, Faction::ENEMY, Faction::RIVAL]);
        // The warden's record has no side, the quest makes them rival; Sorrel agrees.
        assert_eq!(s.mismatches.len(), 1);
        assert_eq!(
            (s.mismatches[0].person.as_str(), s.mismatches[0].spawned),
            ("warden", Faction::RIVAL)
        );
        let rel = relations();
        assert!(rel.hostile(Faction::ENEMY, Faction::RIVAL));
        assert!(rel.hostile(Faction::RIVAL, Faction::PLAYER));
        assert!(!rel.hostile(Faction::PREY, Faction::PLAYER));
        assert!(spawn_side(Some(&json!({"faction": "pirates"}))).is_err());
    }
}
