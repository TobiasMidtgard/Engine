//! Companions' talk (Round 54): the story's side of the RPG's party (`engine_rpg::party`, G10).
//! The rules keep who travels with the player, their wages and their approval; NPC AI walks
//! them, fights with them and lets them leave. The story gives them words.
//!
//! * **Hiring.** companion.yarn's Hire topic for anyone the game marks `Hireable` and who isn't
//!   with the player: what they ask (`rpg.hire_terms`), and `<<recruit days>>` (`rpg.recruit`).
//!   A member's own topics: how they think it goes, their wage (`<<pay_wage days>>`), parting
//!   (`<<dismiss>>`).
//! * **Approval, said aloud** (Baldur's Gate 3's reactions, Dragon Age's "approves"): when the
//!   rules move a member's approval for a deed they saw (`approval` StoryEvent), the member
//!   says what they make of it over their head: at most one in [`GAP_S`] each, unless it moved
//!   [`BIG`] or more. Joining, parting and a wage falling due are said too.
//! * **Deceit.** A lie told in talk (a `lie` check) is a deed the party sees: each member
//!   weighs it by their likes (`rpg.approve {who, deed}`); Hob Garrow minds it.
//! * **The story's own choices.** `<<approve delta>>` moves the speaker's approval for what the
//!   player chose in talk (deed "story", said nothing over the head: the talk already answers).

use std::collections::HashMap;

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::StoryEvent;
use serde::Serialize;
use serde_json::{Value as Json, json};

use crate::case::{has_api, name_of, real_now};

/// The node file of the members' barks and the hire talk.
pub const COMPANION_FILE: &str = "dialogue/shared/companion";
/// A member says what they make of a deed at most once in this many real seconds ...
pub const GAP_S: f64 = 20.0;
/// ... unless their approval moved at least this much.
pub const BIG: f64 = 10.0;
/// Notes kept.
const KEEP: usize = 24;

/// What a member is saying over their head: of what (a deed, why they part, a wage), how much.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Said {
    pub kind: String,
    pub what: String,
    pub amount: f64,
    pub at: f64,
}

#[derive(Resource, Clone, Debug, Default)]
pub struct Companions {
    pub cursor: MessageCursor<StoryEvent>,
    /// By member name: the last thing said over their head.
    pub said: HashMap<String, Said>,
    pub notes: Vec<String>,
    pub version: u64,
}

impl Companions {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }
}

/// The RPG's party (`rpg.party`): its members, or none where there is no RPG.
pub fn members(world: &mut World) -> Vec<Json> {
    if !has_api(world, "rpg.party") {
        return Vec::new();
    }
    call_api(world, "rpg.party", json!({}))
        .ok()
        .and_then(|p| p["members"].as_array().cloned())
        .unwrap_or_default()
}

fn member(world: &mut World, name: &str) -> Option<Json> {
    members(world).into_iter().find(|m| m["name"] == name)
}

/// What `who` asks to travel with the player (`rpg.hire_terms`), or nothing.
fn terms(world: &mut World, who: Entity) -> Option<Json> {
    if !has_api(world, "rpg.hire_terms") {
        return None;
    }
    call_api(world, "rpg.hire_terms", json!({"who": who.to_bits()})).ok()
}

/// A deed the party sees the player do in talk: each member weighs it by their likes.
pub fn deed(world: &mut World, deed: &str) -> usize {
    if !has_api(world, "rpg.approve") {
        return 0;
    }
    let names: Vec<String> = members(world)
        .iter()
        .filter_map(|m| m["name"].as_str().map(str::to_string))
        .collect();
    for n in &names {
        let _ = call_api(world, "rpg.approve", json!({"who": n, "deed": deed}));
    }
    if !names.is_empty() {
        world
            .get_resource_or_insert_with(Companions::default)
            .note(format!("the party saw: {deed}"));
    }
    names.len()
}

fn bark(world: &mut World, who: &str, node: &str) {
    if has_api(world, "story.bark") {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": COMPANION_FILE, "node": node, "owner": who}),
        );
    }
}

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Companions::default);
    let evs: Vec<StoryEvent> = {
        let mut cursor = world.resource::<Companions>().cursor.clone();
        let evs = world
            .get_resource::<Messages<StoryEvent>>()
            .map(|m| cursor.read(m).cloned().collect())
            .unwrap_or_default();
        world.resource_mut::<Companions>().cursor = cursor;
        evs
    };
    let now = real_now(world);
    for ev in evs {
        let node = match ev.kind.as_str() {
            "approval" => {
                // The story's own choices are answered in the talk.
                if ev.item == "story" || ev.amount == 0.0 {
                    continue;
                }
                if ev.amount > 0.0 {
                    "Approves"
                } else {
                    "Disapproves"
                }
            }
            "companion_joins" => "Joins",
            "companion_parts" => "Parts",
            "wage_due" => "WageDue",
            _ => continue,
        };
        let Some(e) = ev.target else { continue };
        let who = name_of(world, e);
        if who.is_empty() {
            continue;
        }
        if ev.kind == "approval" {
            let last = world
                .resource::<Companions>()
                .said
                .get(&who)
                .filter(|s| s.kind == "approval")
                .map_or(f64::NEG_INFINITY, |s| s.at);
            if now - last < GAP_S && ev.amount.abs() < BIG {
                continue;
            }
        }
        {
            let mut cs = world.resource_mut::<Companions>();
            cs.said.insert(
                who.clone(),
                Said {
                    kind: ev.kind.clone(),
                    what: ev.item.clone(),
                    amount: ev.amount,
                    at: now,
                },
            );
            let line = match ev.kind.as_str() {
                "approval" => format!("{who}: {} {:+}", ev.item, ev.amount),
                "companion_parts" => format!("{who} parts: {}", ev.item),
                "wage_due" => format!("{who}'s wage is due ({} chits)", ev.amount),
                _ => format!("{who} joins"),
            };
            cs.note(line);
        }
        bark(world, &who, node);
    }
}

/// The deed's words for a line ("a lock picked"), as the RPG's toasts say them.
pub fn deed_words(deed: &str) -> &str {
    match deed {
        "lockpicking" => "a lock picked",
        "violence" => "violence on folk",
        "bandits" => "bandits fought",
        "paid" => "paid on time",
        "job" => "a job done",
        d => d,
    }
}

/// `story_info("companion", owner, what)`: of the speaker. Hiring: `hireable`, `kind`
/// (follower, companion), `wage`, `can`, `cause` (why not: "with_you", "room", "chits", ""
/// when they can come). With the party: `in_party`, `approval` (−100..100), `tier` (Wary ...
/// Devoted), `days_paid`, `due`. Said over their head: `deed`, `deed_words`, `delta`, `why`
/// (dismissed, unpaid, left), `wage_due`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    let Some(e) = owner else {
        return match what {
            "size" => json!(members(world).len()),
            _ => Json::Null,
        };
    };
    let name = name_of(world, e);
    match what {
        "hireable" | "kind" | "wage" | "can" | "cause" => {
            let t = terms(world, e);
            let hireable = t.as_ref().is_some_and(|t| t["kind"].is_string());
            let Some(t) = t.filter(|_| hireable) else {
                return match what {
                    "kind" | "cause" => json!(""),
                    "wage" => json!(0),
                    _ => json!(false),
                };
            };
            match what {
                "hireable" => json!(true),
                "kind" => t["kind"].clone(),
                "wage" => json!(t["wage"].as_u64().unwrap_or(0)),
                "can" => json!(t["can"] == true),
                _ => json!(if t["in_party"] == true {
                    "with_you"
                } else if t["room_left"].as_u64() == Some(0) {
                    "room"
                } else if t["can"] != true {
                    "chits"
                } else {
                    ""
                }),
            }
        }
        "in_party" | "approval" | "tier" | "days_paid" | "due" => {
            let m = member(world, &name);
            match what {
                "in_party" => json!(m.is_some()),
                "approval" => json!(m.as_ref().and_then(|m| m["approval"].as_i64()).unwrap_or(0)),
                "tier" => json!(
                    m.as_ref()
                        .and_then(|m| m["tier"].as_str().map(str::to_string))
                        .unwrap_or_default()
                ),
                "days_paid" => json!(
                    m.as_ref()
                        .and_then(|m| m["days_paid"].as_f64())
                        .map_or(0.0, f64::floor)
                ),
                _ => json!(m.is_some_and(|m| m["due"] == true)),
            }
        }
        "deed" | "deed_words" | "delta" | "why" | "wage_due" => {
            let s = world
                .get_resource::<Companions>()
                .and_then(|cs| cs.said.get(&name).cloned())
                .unwrap_or_default();
            match what {
                "deed" => json!(s.what),
                "deed_words" => json!(deed_words(&s.what)),
                "delta" => json!(s.amount),
                "why" => json!(if s.kind == "companion_parts" {
                    s.what
                } else {
                    String::new()
                }),
                _ => json!(if s.kind == "wage_due" { s.amount } else { 0.0 }),
            }
        }
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(cs) = world.get_resource::<Companions>() else {
        return json!({"said": {}, "notes": []});
    };
    json!({"said": cs.said, "notes": cs.notes})
}

/// After a load: read only what comes next.
pub fn after_load(world: &mut World) {
    let c = world
        .get_resource::<Messages<StoryEvent>>()
        .map(Messages::get_cursor_current);
    let mut cs = world.get_resource_or_insert_with(Companions::default);
    if let Some(c) = c {
        cs.cursor = c;
    }
    cs.said.clear();
}

pub fn register(app: &mut App) {
    app.init_resource::<Companions>();
    app.register_api(
        "story.companion",
        "Companions' talk (the story's side of the RPG's party): {act: \"deed\", deed} a deed \
         every member sees (each weighs it by their likes, rpg.approve). Returns what each \
         member last said over their head (an approval, joining, parting, a wage due) and \
         notes.",
        r#"{"act": "deed", "deed": "deceit"}"#,
        |world, args| {
            let act = args["act"].as_str().unwrap_or_default().to_string();
            let out = match act.as_str() {
                "deed" => {
                    let d = args["deed"].as_str().unwrap_or_default().to_string();
                    if d.is_empty() {
                        return Err("story.companion deed: which deed?".into());
                    }
                    let n = deed(world, &d);
                    json!({"ok": true, "members": n})
                }
                "" => json!({"ok": true}),
                other => return Err(format!("story.companion: no act \"{other}\"")),
            };
            let mut st = state(world);
            if let (Json::Object(o), Json::Object(extra)) = (&mut st, out) {
                o.extend(extra);
            }
            Ok(st)
        },
    );
}
