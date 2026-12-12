//! What the town thinks of you, in the story (Round 48; scripting-research.md §53).
//!
//! * **Each person's regard.** The game's reputation rules (engine_rpg) write what each person
//!   thinks of the player as engine_world's [`Regard`], and NPC AI's villagers act on it (they
//!   hail the honoured, keep clear of the distrusted, the watch shadows them, all flee a known
//!   killer). Conversations read it here: `regard()` of the speaker (-2 hated .. 4 revered, 0
//!   unknown), `regard_word()` ("Distrusted"), `regard_of("Maud")`, `fears_me()` (they know the
//!   player killed). A skill check counts it, as Kingdom Come counts reputation in speech:
//!   "Maud distrusts you -1". dialogue/shared/standing.yarn greets by it (Skyrim's positive and
//!   negative greetings), and the Valley's jobs aren't offered to one who is thought ill of
//!   (Kingdom Come II's quests that want a region's good name).
//! * **Quests pay what they promise.** A quest's `rewards` (its file's, or the ending stage's
//!   own, which replace them; a fail stage may have its own too) are paid when it ends: `xp`
//!   (`rpg.grant_xp`), `chits` and `items` (`rpg.give`), `deed` / `deeds` (`rpg.deed`: a good
//!   deed known where it was done, `to` the one it was done for, `"@role"` filled), `standing`
//!   (`rpg.standing`: a region's or a guild's), `join` and `promote` (a guild's ranks) and
//!   `pardon` (the law's, a region or the one they are in). New Vegas gives a quest's fame in
//!   its steps (1, 2, 4, 7, 12); Skyrim raises a person's relationship rank by quest. A
//!   stage's `{"reward": {...}}` step pays as the stage starts, and `<<reward join
//!   thieves_guild>>` in a conversation. What was paid is kept in the quest's run (`paid`,
//!   shown in the editor) and told as a story event `rewarded` (target the quest).

use bevy_ecs::prelude::*;
use engine_core::App;
use engine_core::registry::{ApiRegistry, call_api};
use engine_world::{Regard, RegardTier};
use serde_json::{Value as Json, json};

use crate::quest_world::{StoryEvent, game_hours, player, push_event};
use crate::story::{QuestBook, named};

/// A tier's name, as the RPG gives it.
pub fn tier_name(t: RegardTier) -> &'static str {
    match t {
        RegardTier::Hated => "Hated",
        RegardTier::Distrusted => "Distrusted",
        RegardTier::Unknown => "Unknown",
        RegardTier::Known => "Known",
        RegardTier::Respected => "Respected",
        RegardTier::Honoured => "Honoured",
        RegardTier::Revered => "Revered",
    }
}

/// What a person of that tier does, as a check's bonus says it: "Maud distrusts you".
pub fn person_words(t: RegardTier) -> &'static str {
    match t {
        RegardTier::Hated => "hates you",
        RegardTier::Distrusted => "distrusts you",
        RegardTier::Unknown => "doesn't know you",
        RegardTier::Known => "knows you",
        RegardTier::Respected => "thinks well of you",
        RegardTier::Honoured => "holds you in honour",
        RegardTier::Revered => "reveres you",
    }
}

/// What `who` thinks of the player, if they think anything (the RPG writes it): nothing while
/// the player is in a disguise they haven't seen through.
pub fn regard_of(world: &mut World, who: Entity) -> Option<Regard> {
    let me = player(world);
    // In a disguise they haven't seen through, the player is a stranger to them (Round 51).
    if crate::disguise::stranger_to(world, who) {
        return None;
    }
    world
        .get::<Regard>(who)
        .copied()
        .filter(|r| me.is_none_or(|m| r.of == m))
}

/// `story_info("regard", who, what)`: of the speaker (`ent`) or someone by name (`text`):
/// `tier` (-2..4), `word` ("Distrusted"), `value` (-100..100), `fears`, `words` ("distrusts
/// you").
pub(crate) fn info(world: &mut World, what: &str, ent: Option<Entity>, text: &str) -> Json {
    let who = ent.or_else(|| (!text.is_empty()).then(|| named(world, text)).flatten());
    let r = who.and_then(|e| regard_of(world, e));
    let tier = r.map_or(RegardTier::Unknown, |r| r.tier);
    match what {
        "tier" => json!(tier.index()),
        "word" => json!(tier_name(tier)),
        "words" => json!(person_words(tier)),
        "value" => json!(r.map_or(0, |r| i64::from(r.value))),
        "fears" => json!(r.is_some_and(|r| r.fears)),
        _ => Json::Null,
    }
}

fn has_api(world: &World, name: &str) -> bool {
    world
        .get_resource::<ApiRegistry>()
        .is_some_and(|r| r.get(name).is_some())
}

/// Calls `api` for one part of a reward; `said` is the part in words, and what came of it is
/// added when it wasn't paid.
fn call(world: &mut World, api: &str, args: Json, said: String) -> String {
    if !has_api(world, api) {
        return format!("{said} (stand-in: {api} isn't in this game)");
    }
    match call_api(world, api, args) {
        Ok(v) if v.get("ok") == Some(&json!(false)) => format!(
            "{said} (not paid: {})",
            v.get("why").and_then(Json::as_str).unwrap_or("refused")
        ),
        Ok(v) => match v.get("tier").and_then(Json::as_str) {
            // rpg.standing gives back the standing now.
            Some(t) if api == "rpg.standing" => format!("{said} (now {t})"),
            _ => said,
        },
        Err(e) => format!("{said} (failed: {e})"),
    }
}

/// The quest's title, for the RPG's "why".
fn title(world: &World, quest: &str) -> String {
    world
        .get_resource::<QuestBook>()
        .and_then(|b| b.def(quest))
        .map_or_else(|| quest.to_string(), |d| d.title.clone())
}

/// A whole number from a reward's part.
fn count(v: &Json) -> u64 {
    v.as_f64().map_or(0, |n| n.max(0.0).round() as u64)
}

/// Pays `r` (a quest's rewards, a stage's `reward`, a conversation's `<<reward>>`) for
/// `quest` ("" for none): each part paid, in words.
pub fn pay(world: &mut World, quest: &str, r: &Json) -> Vec<String> {
    let mut out = Vec::new();
    let why = title(world, quest);
    let xp = r.get("xp").map_or(0, count);
    if xp > 0 {
        let s = format!("{xp} xp");
        out.push(call(
            world,
            "rpg.grant_xp",
            json!({"amount": xp, "why": why}),
            s,
        ));
    }
    let chits = r.get("chits").map_or(0, count);
    if chits > 0 {
        let s = format!("{chits} chits");
        out.push(call(
            world,
            "rpg.give",
            json!({"item": "chit", "count": chits}),
            s,
        ));
    }
    // `items`: {"healing_potion": 2}, or [{"item": ..., "count": ...}] or ["rope"].
    let mut items: Vec<(String, u64)> = Vec::new();
    match r.get("items") {
        Some(Json::Object(m)) => items.extend(m.iter().map(|(k, v)| (k.clone(), count(v).max(1)))),
        Some(Json::Array(a)) => {
            for i in a {
                match i {
                    Json::String(s) => items.push((s.clone(), 1)),
                    o => {
                        if let Some(id) = o.get("item").and_then(Json::as_str) {
                            items.push((id.to_string(), o.get("count").map_or(1, count).max(1)));
                        }
                    }
                }
            }
        }
        _ => {}
    }
    for (item, n) in items {
        let s = if n > 1 {
            format!("{item} \u{d7}{n}")
        } else {
            item.clone()
        };
        out.push(call(
            world,
            "rpg.give",
            json!({"item": item, "count": n}),
            s,
        ));
    }
    // `deed` (one) or `deeds` (a list): {kind, text?, to?, region?, faction?, known_by?}.
    let mut deeds: Vec<Json> = Vec::new();
    if let Some(d) = r.get("deed") {
        deeds.push(d.clone());
    }
    if let Some(Json::Array(a)) = r.get("deeds") {
        deeds.extend(a.iter().cloned());
    }
    for d in deeds {
        let mut d = match d {
            Json::String(kind) => json!({ "kind": kind }),
            o => o,
        };
        let Some(kind) = d.get("kind").and_then(Json::as_str).map(str::to_string) else {
            out.push(format!("a deed with no kind: {d}"));
            continue;
        };
        let to = d
            .get("to")
            .and_then(Json::as_str)
            .map(|t| crate::quest_do::resolve_name(world, quest, t));
        if let (Some(t), Some(o)) = (&to, d.as_object_mut()) {
            o.insert("to".into(), json!(t));
        }
        let s = match &to {
            Some(t) if !t.is_empty() => format!("a deed: {kind}, for {t}"),
            _ => format!("a deed: {kind}"),
        };
        out.push(call(world, "rpg.deed", d, s));
    }
    // `standing`: {"the Valley": 5, "thieves_guild": 10}.
    if let Some(Json::Object(m)) = r.get("standing") {
        for (key, add) in m {
            let add = add.as_f64().unwrap_or(0.0);
            if add == 0.0 {
                continue;
            }
            let s = format!("{add:+} standing with {key}");
            out.push(call(
                world,
                "rpg.standing",
                json!({"key": key, "add": add}),
                s,
            ));
        }
    }
    for (part, api, said) in [
        ("join", "rpg.join", "joined"),
        ("promote", "rpg.promote", "promoted in"),
    ] {
        let list: Vec<String> = match r.get(part) {
            Some(Json::String(f)) => vec![f.clone()],
            Some(Json::Array(a)) => a
                .iter()
                .filter_map(Json::as_str)
                .map(str::to_string)
                .collect(),
            _ => Vec::new(),
        };
        for f in list {
            let s = format!("{said} {f}");
            out.push(call(world, api, json!({ "faction": f }), s));
        }
    }
    match r.get("pardon") {
        Some(Json::Bool(true)) => {
            let s = "pardoned where they are".to_string();
            out.push(call(world, "story.law", json!({"act": "pardon"}), s));
        }
        Some(Json::String(region)) => {
            let s = format!("pardoned in {region}");
            out.push(call(
                world,
                "story.law",
                json!({"act": "pardon", "region": region}),
                s,
            ));
        }
        _ => {}
    }
    out
}

/// Pays `r` for `quest` and keeps what was paid in its run, told as a story event.
pub fn pay_and_keep(world: &mut World, quest: &str, r: &Json) -> Vec<String> {
    let lines = pay(world, quest, r);
    if lines.is_empty() {
        return lines;
    }
    if !quest.is_empty()
        && let Some(mut book) = world.get_resource_mut::<QuestBook>()
        && let Some(run) = book.runs.get_mut(quest)
    {
        run.paid.extend(lines.iter().cloned());
    }
    let at = game_hours(world);
    push_event(
        world,
        StoryEvent {
            kind: "rewarded".into(),
            actor: "player".into(),
            target: quest.to_string(),
            item: lines.join("; "),
            at,
            ..Default::default()
        },
    );
    lines
}

/// Registers `story.reward` (what `<<reward>>` calls).
pub fn register(app: &mut App) {
    app.register_api(
        "story.reward",
        "Pays a reward as a quest's would be paid: {xp?, chits?, items?, deed?, deeds?, \
         standing?: {key: add}, join?, promote?, pardon?, quest?}; gives back what was paid, \
         in words.",
        r#"{"join": "thieves_guild"}"#,
        |world, args| {
            let quest = args
                .get("quest")
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string();
            let paid = pay_and_keep(world, &quest, &args);
            // A part refused (already of the guild) or missing is said as why.
            let why = paid
                .iter()
                .find(|p| p.contains(" (not paid: ") || p.contains(" (failed: "));
            Ok(match why {
                Some(w) => json!({"ok": false, "why": w, "paid": paid}),
                None => json!({"ok": !paid.is_empty(), "paid": paid}),
            })
        },
    );
}
