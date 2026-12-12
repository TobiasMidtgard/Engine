//! Disguises in the story (Round 51, research §56): people talk to the clothes before the face.
//!
//! NPC AI sees a disguise before the face (`engine_npc::disguise`): the game says `disguise`
//! {actor, item: what it is (`guard`, `watch`, `seal`, `priest`, `hood`, ...), amount: how good,
//! 0 to 1} and `undisguise`; NPC AI says `suspicious` (half sure: "Do I know you?") and
//! `unmasked` (sure: seen through), actor the disguised, target the villager, and
//! `disguise_blown` (a crime done in it). The story reads the same words for the player:
//!
//! * **A stranger.** Someone who hasn't seen through it doesn't know the player: what they think
//!   of them ([`crate::standing::regard_of`]) is nothing, so the distrusted aren't cold and the
//!   honoured don't hail them. As Baldur's Gate 3, where in a disguise people talk to whom you
//!   seem to be.
//! * **One of us.** Those who wear what it imitates (the watch, for a guard's coat, a watch coat
//!   or a warden's seal: [`WATCH_COLOURS`]; a priest for a habit) take the player for one of
//!   their own (disguise.yarn's greetings, law.yarn's `PassBrother` at the night's question),
//!   and the rest defer to the coat: "Yes, watchman? Is there trouble?" The Captain of Köpenick
//!   (1906) took a town hall with a captain's uniform bought piece by piece.
//! * **"Do I know you?"** When NPC AI's villager is half sure, disguise.yarn's `DoIKnowYou` runs,
//!   they its owner: a lie (a check) talks them past, as The Outer Worlds' challenge spends one
//!   of three chances ([`CHANCES`]) each time; a failed one, and they see through it.
//! * **Seen through** (NPC AI's `unmasked`, or the failed lie): they know the face again. In the
//!   watch's colours that is a crime of its own ([`IMPERSONATION`], fined as the Town Police
//!   Clauses Act 1847 s.12 fined one who wore a constable's dress), told to the law, and the
//!   watch knows the face on sight.
//! * **Blown** (`disguise_blown`): seen doing a crime in it, everyone knows the clothes; it is
//!   off.
//! * **Let by** (`passed_as`, NPC AI's watchman taking them for one of the watch and not asking
//!   who goes there): his word to a brother (law.yarn's `PassBrother`), once a night.
//!
//! The story tells NPC AI how a "Do I know you?" came out, so its villager agrees:
//! `talked_past` (its suspicion starts again) and `seen_through` (it knows the face), actor the
//! player, target the villager.
//!
//! `story.disguise {as, quality}` puts one on for the player (the game's `disguise` word: the
//! RPG would say it when the clothes go on; quests and Yarn's `<<disguise watch 0.6>>` say it
//! now), `{act: "off"}` takes it off, `{act: "talked", who}` / `{act: "seen", who}` settle a
//! "Do I know you?". What was worn, how each wearing ended and who saw through it are saved.
//! Facts: `disguised` (what, "" none), `disguise_seen` (seen through in this one).

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::{TypeRegistry, call_api};
use engine_world::StoryEvent;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::quest_world::{game_hours, player, pos_of};

/// Disguise talk: the greetings, `DoIKnowYou` and its answers.
pub const DISGUISE_FILE: &str = "dialogue/shared/disguise";
/// The talk a half-sure villager starts.
pub const ASK_NODE: &str = "DoIKnowYou";
/// Times a lie talks someone past in one wearing; after that nobody believes it.
pub const CHANCES: u32 = 3;
/// The crime of being seen through in the watch's colours.
pub const IMPERSONATION: &str = "impersonation";
/// The watch's colours: seen through in one of these is impersonating the watch.
pub const WATCH_COLOURS: [&str; 3] = ["guard", "watch", "seal"];
/// Wearings kept.
pub const KEEP: usize = 16;

/// What the player wears to pass as someone else.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Guise {
    /// What it is ("watch", "guard", "seal", "priest", "hood").
    pub what: String,
    /// How good (0 to 1).
    pub quality: f64,
    /// When it went on (game hours).
    pub since: f64,
}

/// One wearing, and how it ended.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Worn {
    pub what: String,
    pub quality: f64,
    /// "taken off", "seen through by Aldo", "blown", "changed".
    pub how: String,
    /// Who saw through it.
    pub seen: Vec<String>,
    /// Who a lie talked past.
    pub talked: Vec<String>,
    pub hours: f64,
}

/// A villager's "Do I know you?" going on.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub who: Entity,
    pub name: String,
    pub talk: Option<u64>,
}

/// The player's disguise, as the story keeps it.
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Guises {
    /// Worn now.
    pub on: Option<Guise>,
    /// Who sees through the one worn now (names).
    pub seen: Vec<String>,
    /// Who is half sure (asked "Do I know you?") and not yet talked round or sure.
    pub suspect: Vec<String>,
    /// Who a lie talked past in this one.
    pub talked: Vec<String>,
    /// Lies left in this one.
    pub chances: u32,
    /// Charged with impersonating the watch in this one.
    pub charged: bool,
    /// Every wearing, newest last.
    pub record: Vec<Worn>,
    pub notes: Vec<String>,
    #[serde(skip)]
    pub asked: Option<Asked>,
    /// Villagers waiting to ask "Do I know you?" (the player was busy).
    #[serde(skip)]
    pub waiting: Vec<Entity>,
    /// Watchmen who let the player by as one of the watch (name, game hours).
    #[serde(skip)]
    pub passed: Vec<(String, f64)>,
    #[serde(skip)]
    cursor: MessageCursor<StoryEvent>,
    #[serde(skip)]
    pub version: u64,
}

impl Guises {
    fn note(&mut self, s: String) {
        self.notes.insert(0, s);
        self.notes.truncate(KEEP);
        self.version += 1;
    }

    /// Does `name` see the player for who they are (nothing worn, or seen through)?
    pub fn knows(&self, name: &str) -> bool {
        self.on.is_none() || self.seen.iter().any(|s| s == name)
    }

    /// Is the player in a disguise `name` hasn't seen through?
    pub fn knows_not(&self, name: &str) -> bool {
        !self.knows(name)
    }

    /// Is the one worn the watch's colours?
    pub fn watch_colours(&self) -> bool {
        self.on
            .as_ref()
            .is_some_and(|g| WATCH_COLOURS.contains(&g.what.as_str()))
    }
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map(|n| n.as_str().to_string())
        .unwrap_or_default()
}

fn set_fact(world: &mut World, name: &str, value: Json) {
    world
        .get_resource_or_insert_with(crate::story::StoryFacts::default)
        .set(name, value);
}

fn tell(world: &mut World, ev: StoryEvent) {
    if world.contains_resource::<Messages<StoryEvent>>() {
        world.write_message(ev);
    }
}

/// Is the player a stranger to `who` (disguised, and not seen through by them)?
pub fn stranger_to(world: &World, who: Entity) -> bool {
    let name = name_of(world, who);
    world
        .get_resource::<Guises>()
        .is_some_and(|g| !g.knows(&name))
}

/// Does `who` wear what the disguise imitates (and so take the player for one of their own)?
pub fn wears_it(world: &World, who: Entity, what: &str) -> bool {
    match what {
        "guard" | "watch" => crate::bounty::is_watch(world, who),
        // A hood imitates no one.
        "hood" | "" => false,
        // The Seal's wardens (NPC AI's "seal" groups; the Bell Road's "warden" talk tag).
        "seal"
            if world
                .get::<crate::quest_world::Talk>(who)
                .is_some_and(|t| t.tags.iter().any(|t| t.contains("warden"))) =>
        {
            true
        }
        w => {
            let part = |g: &str| g.split(['.', '_', '-', ' ']).any(|p| p == w);
            if world
                .get::<crate::quest_world::Talk>(who)
                .is_some_and(|t| t.tags.iter().any(|t| part(t)))
            {
                return true;
            }
            let Some(get) = world
                .get_resource::<TypeRegistry>()
                .and_then(|r| r.component("Resident").map(|c| c.get))
            else {
                return false;
            };
            get(world, who).is_some_and(|v| {
                v["groups"]
                    .as_array()
                    .is_some_and(|g| g.iter().filter_map(Json::as_str).any(part))
            })
        }
    }
}

/// Does `who` take the player for one of their own now?
pub fn one_of_us(world: &World, who: Entity) -> bool {
    let Some(g) = world.get_resource::<Guises>() else {
        return false;
    };
    let Some(on) = &g.on else {
        return false;
    };
    let name = name_of(world, who);
    !g.seen.contains(&name) && wears_it(world, who, &on.what)
}

/// Does `guard` take the player for one of the watch (the night's question waves them on)? One
/// of their own, or a Warden of the Seal, whom the night watch doesn't question.
pub fn passes_as_watch(world: &World, guard: Entity) -> bool {
    let Some(g) = world.get_resource::<Guises>() else {
        return false;
    };
    if !g.watch_colours() || !g.knows_not(&name_of(world, guard)) {
        return false;
    }
    one_of_us(world, guard)
        || g.on.as_ref().is_some_and(|o| o.what == "seal") && crate::bounty::is_watch(world, guard)
}

/// Puts a disguise on (from the game's word or the story's own).
fn put_on(world: &mut World, what: &str, quality: f64) {
    let quality = quality.clamp(0.0, 1.0);
    let now = game_hours(world);
    let mut g = world.get_resource_or_insert_with(Guises::default);
    // The same again (the story's own word coming back): nothing changes.
    if g.on
        .as_ref()
        .is_some_and(|o| o.what == what && (o.quality - quality).abs() < 1e-6)
    {
        return;
    }
    if g.on.is_some() {
        end(&mut g, "changed", now);
    }
    g.on = Some(Guise {
        what: what.to_string(),
        quality,
        since: now,
    });
    g.chances = CHANCES;
    g.note(format!(
        "put on a {what} disguise ({}% good)",
        (quality * 100.0).round()
    ));
    set_fact(world, "disguised", json!(what));
    set_fact(world, "disguise_seen", json!(false));
}

/// The one worn ends `how`: kept in the record.
fn end(g: &mut Guises, how: &str, now: f64) {
    let Some(on) = g.on.take() else {
        return;
    };
    g.record.push(Worn {
        what: on.what.clone(),
        quality: on.quality,
        how: how.to_string(),
        seen: std::mem::take(&mut g.seen),
        talked: std::mem::take(&mut g.talked),
        hours: now,
    });
    let n = g.record.len();
    if n > KEEP {
        g.record.drain(..n - KEEP);
    }
    g.suspect.clear();
    g.waiting.clear();
    g.charged = false;
    g.chances = 0;
    g.note(format!("the {} disguise: {how}", on.what));
}

fn take_off(world: &mut World, how: &str) {
    let now = game_hours(world);
    let was = {
        let mut g = world.get_resource_or_insert_with(Guises::default);
        let was = g.on.is_some();
        end(&mut g, how, now);
        was
    };
    if was {
        set_fact(world, "disguised", json!(""));
    }
}

/// How near (meters) a villager waiting to ask "Do I know you?" must be for it to start.
pub const ASK_M: f64 = 8.0;

/// Half sure: their "Do I know you?", now, or once the player is done with the law or a talk
/// (and still near).
fn suspected(world: &mut World, who: Entity) {
    let name = name_of(world, who);
    let start = {
        let mut g = world.get_resource_or_insert_with(Guises::default);
        if g.on.is_none() || g.seen.contains(&name) {
            return;
        }
        if !g.suspect.contains(&name) {
            g.suspect.push(name.clone());
        }
        let again = g.talked.contains(&name);
        g.note(format!(
            "{name} asks: Do I know you?{}",
            if again { " (again)" } else { "" }
        ));
        if !name.is_empty() && !g.waiting.contains(&who) {
            g.waiting.push(who);
        }
        g.asked.is_none() && !name.is_empty()
    };
    if start {
        ask_next(world);
    }
}

/// The player can be asked now: no question going on, the law not busy with them, no talk.
fn free_to_ask(world: &World) -> bool {
    let law_busy = world
        .get_resource::<crate::bounty::Law>()
        .is_some_and(|l| l.stop.is_some() || l.escort.is_some() || l.asked.is_some());
    let talking = world
        .get_resource::<crate::story::StoryRuns>()
        .is_some_and(|r| r.runs.iter().any(|x| !x.done && !x.bark && !x.scene));
    world
        .get_resource::<Guises>()
        .is_some_and(|g| g.asked.is_none())
        && !law_busy
        && !talking
}

/// Starts the first waiting "Do I know you?" whose villager is near and still half sure.
fn ask_next(world: &mut World) {
    if !free_to_ask(world) {
        return;
    }
    let me = player(world);
    let at = me.and_then(|m| pos_of(world, m));
    let waiting = world.resource::<Guises>().waiting.clone();
    let mut pick = None;
    let mut keep = Vec::new();
    for who in waiting {
        let name = name_of(world, who);
        let g = world.resource::<Guises>();
        // Settled meanwhile (talked round or seen through), or gone.
        if name.is_empty() || !g.suspect.contains(&name) {
            continue;
        }
        let near = match (at, pos_of(world, who)) {
            (Some(a), Some(b)) => (a - b).length() <= ASK_M,
            _ => true,
        };
        if near && pick.is_none() {
            pick = Some((who, name));
        } else {
            keep.push(who);
        }
    }
    world.resource_mut::<Guises>().waiting = keep;
    let Some((who, name)) = pick else {
        return;
    };
    match call_api(
        world,
        "story.start",
        json!({"path": DISGUISE_FILE, "node": ASK_NODE, "owner": name}),
    ) {
        Ok(r) => {
            world.resource_mut::<Guises>().asked = Some(Asked {
                who,
                name,
                talk: r["id"].as_u64(),
            });
        }
        Err(e) => world
            .resource_mut::<Guises>()
            .note(format!("{name}'s question wouldn't start: {e}")),
    }
}

/// A story word about the player's disguise.
fn word(kind: &str, me: Entity, target: Option<Entity>) -> StoryEvent {
    StoryEvent {
        kind: kind.into(),
        actor: Some(me),
        target,
        item: String::new(),
        place: String::new(),
        amount: 0.0,
    }
}

/// Seen through by `who` (NPC AI's `unmasked`, or a lie that failed: then NPC AI is told,
/// `seen_through`): in the watch's colours, impersonating the watch.
fn seen_through(world: &mut World, who: Option<Entity>, name: &str, place: &str, tell_npc: bool) {
    let charge = {
        let mut g = world.get_resource_or_insert_with(Guises::default);
        if g.on.is_none() {
            return;
        }
        let first = !name.is_empty() && !g.seen.iter().any(|s| s == name);
        if first {
            g.seen.push(name.to_string());
        }
        g.suspect.retain(|s| s != name);
        if first {
            g.note(format!(
                "seen through by {}",
                if name.is_empty() { "someone" } else { name }
            ));
        }
        let charge = g.watch_colours() && !g.charged;
        if charge {
            g.charged = true;
        }
        charge
    };
    set_fact(world, "disguise_seen", json!(true));
    let me = player(world);
    if tell_npc && let (Some(me), Some(who)) = (me, who) {
        tell(world, word("seen_through", me, Some(who)));
    }
    if charge && let Some(me) = me {
        crate::bounty::charge_crime(world, me, IMPERSONATION, who, place);
    }
}

/// NPC AI's watchman took the player for one of the watch and let them by unasked
/// (`passed_as`): his word to a brother, over his head.
fn passed_as(world: &mut World, guard: Entity) {
    let name = name_of(world, guard);
    if name.is_empty() || !passes_as_watch(world, guard) {
        return;
    }
    let now = game_hours(world);
    {
        let mut g = world.resource_mut::<Guises>();
        // Once a night is enough.
        if g.passed.iter().any(|(n, h)| *n == name && now - h < 8.0) {
            return;
        }
        g.passed.retain(|(_, h)| now - h < 8.0);
        g.passed.push((name.clone(), now));
        g.note(format!(
            "{name} took them for one of the watch, and let them by"
        ));
    }
    if let Err(e) = call_api(
        world,
        "story.scene",
        json!({"path": crate::bounty::LAW_FILE, "node": "PassBrother", "owner": name,
               "actors": [name], "earshot": 14.0}),
    ) {
        world
            .resource_mut::<Guises>()
            .note(format!("law.yarn PassBrother wouldn't play: {e}"));
    }
}

/// Reads the disguise words (each frame, before the quests gather).
pub fn step(world: &mut World) {
    let evs: Vec<StoryEvent> = {
        let mut cursor = world
            .get_resource_or_insert_with(Guises::default)
            .cursor
            .clone();
        let evs = match world.get_resource::<Messages<StoryEvent>>() {
            Some(m) => cursor.read(m).cloned().collect(),
            None => Vec::new(),
        };
        world.resource_mut::<Guises>().cursor = cursor;
        evs
    };
    let Some(me) = player(world) else {
        return;
    };
    for ev in evs {
        if ev.actor != Some(me) {
            continue;
        }
        match ev.kind.as_str() {
            "disguise" => put_on(world, &ev.item, ev.amount),
            "undisguise" => take_off(world, "taken off"),
            "suspicious" => {
                if let Some(who) = ev.target {
                    suspected(world, who);
                }
            }
            "unmasked" => {
                let name = ev.target.map(|e| name_of(world, e)).unwrap_or_default();
                seen_through(world, ev.target, &name, &ev.place, false);
            }
            "passed_as" => {
                if let Some(guard) = ev.target {
                    passed_as(world, guard);
                }
            }
            "disguise_blown" => {
                set_fact(world, "disguise_seen", json!(true));
                take_off(world, "blown: seen in a crime");
            }
            _ => {}
        }
    }
    // The question's talk ended (answered, or walked off): it's over.
    let talk = world.resource::<Guises>().asked.as_ref().map(|a| a.talk);
    if let Some(talk) = talk {
        let over = talk.is_none_or(|id| {
            world
                .get_resource::<crate::story::StoryRuns>()
                .is_none_or(|r| r.runs.iter().find(|x| x.id == id).is_none_or(|x| x.done))
        });
        if over {
            world.resource_mut::<Guises>().asked = None;
        }
    }
    if world
        .get_resource::<Guises>()
        .is_some_and(|g| !g.waiting.is_empty() && g.on.is_some())
    {
        ask_next(world);
    }
}

/// `story.disguise {as, quality}`: the game's word that the player put one on.
fn wear(world: &mut World, what: &str, quality: f64) -> Json {
    let Some(me) = player(world) else {
        return json!({"ok": false, "why": "There's no player."});
    };
    put_on(world, what, quality);
    tell(
        world,
        StoryEvent {
            kind: "disguise".into(),
            actor: Some(me),
            target: None,
            item: what.to_string(),
            place: String::new(),
            amount: quality.clamp(0.0, 1.0),
        },
    );
    json!({"ok": true})
}

fn unwear(world: &mut World) -> Json {
    let Some(me) = player(world) else {
        return json!({"ok": false, "why": "There's no player."});
    };
    if world
        .get_resource::<Guises>()
        .is_none_or(|g| g.on.is_none())
    {
        return json!({"ok": false, "why": "You're wearing nothing to take off."});
    }
    take_off(world, "taken off");
    tell(
        world,
        StoryEvent {
            kind: "undisguise".into(),
            actor: Some(me),
            target: None,
            item: String::new(),
            place: String::new(),
            amount: 0.0,
        },
    );
    json!({"ok": true})
}

/// A lie talked `who` past: one chance spent, and NPC AI told (`talked_past`: its villager's
/// suspicion starts again from nothing).
fn talked(world: &mut World, who: &str) -> Json {
    let e = crate::story::named(world, who);
    let me = player(world);
    if world
        .get_resource::<Guises>()
        .is_none_or(|g| g.on.is_none())
    {
        return json!({"ok": false, "why": "You're not in disguise."});
    }
    if let (Some(e), Some(me)) = (e, me) {
        tell(world, word("talked_past", me, Some(e)));
    }
    let mut g = world.resource_mut::<Guises>();
    if !g.talked.iter().any(|t| t == who) {
        g.talked.push(who.to_string());
    }
    g.suspect.retain(|s| s != who);
    g.chances = g.chances.saturating_sub(1);
    let left = g.chances;
    g.note(format!("talked {who} past ({left} more lies will hold)"));
    json!({"ok": true, "chances": left})
}

/// The disguise as the API and the editor's panel show it.
pub fn state(world: &World) -> Json {
    let Some(g) = world.get_resource::<Guises>() else {
        return json!({"on": null, "record": [], "notes": []});
    };
    json!({
        "on": g.on, "seen": g.seen, "suspect": g.suspect, "talked": g.talked,
        "chances": g.chances, "charged": g.charged, "record": g.record, "notes": g.notes,
        "asked": g.asked.as_ref().map(|a| a.name.clone()),
    })
}

/// `story_info("disguise", owner, what)`: what Yarn and conditions ask (module docs).
pub fn info(world: &mut World, what: &str, owner: Option<Entity>) -> Json {
    let g = world.get_resource_or_insert_with(Guises::default).clone();
    let name = owner.map(|e| name_of(world, e)).unwrap_or_default();
    match what {
        "on" => json!(g.on.as_ref().map(|o| o.what.clone()).unwrap_or_default()),
        "quality" => json!(g.on.as_ref().map_or(0.0, |o| o.quality)),
        "chances" => json!(g.chances),
        "watch" => json!(g.watch_colours()),
        "sees_through" => json!(g.on.is_some() && g.seen.contains(&name)),
        "one_of_us" => json!(owner.is_some_and(|e| one_of_us(world, e))),
        "talked_past" => json!(g.talked.contains(&name)),
        "suspects" => json!(g.suspect.contains(&name)),
        "seen_by" => json!(g.seen.join(", ")),
        _ => Json::Null,
    }
}

/// After a load (or a skip past old messages): read only what comes next, and tell NPC AI
/// what the player wears again (seen through and suspicion start afresh).
pub fn after_load(world: &mut World) {
    let story = world
        .get_resource::<Messages<StoryEvent>>()
        .map(Messages::get_cursor_current);
    let on = {
        let mut g = world.get_resource_or_insert_with(Guises::default);
        if let Some(c) = story {
            g.cursor = c;
        }
        g.asked = None;
        g.waiting.clear();
        g.seen.clear();
        g.suspect.clear();
        g.talked.clear();
        g.version += 1;
        g.on.clone()
    };
    if let (Some(on), Some(me)) = (on, player(world)) {
        tell(
            world,
            StoryEvent {
                kind: "disguise".into(),
                actor: Some(me),
                target: None,
                item: on.what,
                place: String::new(),
                amount: on.quality,
            },
        );
    }
}

pub fn register(app: &mut App) {
    app.init_resource::<Guises>();
    app.register_api(
        "story.disguise",
        "The player's disguise, as the story keeps it (NPC AI sees it before the face). {as: \
         \"watch\" | \"guard\" | \"seal\" | \"priest\" | \"hood\" | ..., quality: 0..1} puts one \
         on (the game's `disguise` story word), {act: \"off\"} takes it off; {act: \"talked\", \
         who} a lie talked someone past a \"Do I know you?\" (one of three chances), {act: \
         \"seen\", who} they saw through it (in the watch's colours, impersonating the watch: \
         charged). Those who haven't seen through it don't know the player (regard nothing); \
         those who wear what it imitates take them for one of their own. Returns what is worn, \
         who saw through it, the wearings and notes.",
        r#"{"as": "watch", "quality": 0.6}"#,
        |world, args| {
            let act = args.get("act").and_then(Json::as_str).unwrap_or_default();
            let who = args
                .get("who")
                .and_then(Json::as_str)
                .unwrap_or_default()
                .to_string();
            let out = match act {
                "off" => unwear(world),
                "talked" => talked(world, &who),
                "seen" => {
                    let e = crate::story::named(world, &who);
                    seen_through(world, e, &who, "", true);
                    json!({"ok": true})
                }
                "" => match args.get("as").and_then(Json::as_str) {
                    Some(w) if !w.is_empty() => {
                        let q = args.get("quality").and_then(Json::as_f64).unwrap_or(0.5);
                        wear(world, w, q)
                    }
                    _ => json!({"ok": true}),
                },
                other => return Err(format!("unknown act {other:?} (off, talked, seen)")),
            };
            let mut s = state(world);
            if let (Json::Object(o), Json::Object(extra)) = (&mut s, out) {
                o.extend(extra);
            }
            Ok(s)
        },
    );
}
