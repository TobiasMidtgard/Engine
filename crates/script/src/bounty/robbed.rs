//! Robbed on the road: the story's side of the game going down (Round 49, research §54).
//!
//! The RPG puts the player down instead of killing them (`engine_rpg::defeat`): bandits and
//! thieves take the purse and the thing worth most into their own pockets, still marked the
//! player's, and tell it as story events (`defeated`, `robbed`). This is what follows:
//!
//! * **The robbery remembered** ([`Robbery`], saved): who, where, what was taken and its worth.
//!   The law panel shows it; `defeated` is noted ("lost the bout to ...", "taken down by ...").
//!   `quests/robbed_on_the_road.quest` starts from it (`start_on`), the robber its role.
//! * **The robber.** They remember beating you (the RPG's `beaten_by_<who>`, Shadow of
//!   Mordor's nemesis): `robbed.yarn`'s greetings. They can be made to give it all back
//!   (`<<give_back>>`), sell back what they took ([`buy_back`]: its worth), or have it lifted
//!   back off them or taken off their body (the RPG's: what was yours is not stolen); the law
//!   sees it gone from their pockets ([`STEP_S`]).
//! * **The watch** (`law.yarn`'s `Robbed`): told of a robbery (`<<report_robbery>>`), a
//!   watchman goes for a robber within [`REACH_M`] (NPC AI's errand [`ROBBER_ERRAND`]), takes
//!   them for robbery (`robbed.yarn`'s `Taken`, said over him), takes what was yours off them
//!   and walks them to the lockup ([`CELL_ERRAND`]); the goods are held for you to collect at
//!   any watchman (`<<collect_goods>>`).
//! * **The region answers.** Under the Statute of Winchester (1285) the hundred where a
//!   robbery was done answered for it, and the damages, when the robbers were not produced
//!   within forty days: a robbery told to the watch whose robber is not taken in
//!   [`ANSWER_DAYS`] is paid by the region (`<<region_answers>>`: the chits and the worth of
//!   what was taken).

use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use engine_core::registry::call_api;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use super::{Law, chits, has_api, let_go, lockup, name_of, real_now, region_of};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

/// Game days the region has to take a robber before it answers for the robbery. STAND-IN:
/// the Statute of Winchester gave the hundred forty.
pub const ANSWER_DAYS: f64 = 3.0;
/// A robber this near the watchman told (meters) is fetched at once; farther, the hue is
/// raised and the region's days run.
pub const REACH_M: f64 = 300.0;
/// The watchman's errand to the robber (NPC AI's `ask`), and the robber's to the lockup.
pub const ROBBER_ERRAND: &str = "law.robber";
pub const CELL_ERRAND: &str = "law.robber_cell";
/// Real seconds before the taking goes on without the watchman getting there, and before the
/// robber is held without reaching the cell.
pub const FETCH_WAIT_S: f64 = 60.0;
pub const LOCKUP_WAIT_S: f64 = 90.0;
/// Real seconds between looks in a robber's pockets.
pub const STEP_S: f64 = 2.0;
/// The robber's file, and the watchman's words as he takes them.
pub const ROBBED_FILE: &str = "dialogue/shared/robbed";
pub const TAKEN_NODE: &str = "Taken";
/// Robberies remembered.
const KEEP: usize = 16;

/// A robbery of the player.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Robbery {
    /// The robber's name.
    pub by: String,
    pub place: String,
    pub region: String,
    /// When, game hours.
    pub hours: f64,
    /// What they took: chits, and one thing (its record, its name as taken, its worth).
    pub chits: u64,
    pub item: String,
    pub item_name: String,
    pub worth: u64,
    /// Told to the watch: when, and whom.
    pub reported_h: Option<f64>,
    pub told: String,
    /// The robber taken by the watch (when), and what the watch holds for the player.
    pub taken_h: Option<f64>,
    pub taken_by: String,
    pub held_chits: u64,
    pub held_item: bool,
    /// How it ended ("" open): "given" back, "bought" back, "got_back" (gone from their
    /// pockets), "collected" from the watch, "answered" by the region, "dead" (on the body).
    pub how: String,
    /// What came back.
    pub back_chits: u64,
    pub back_item: bool,
    /// What the region paid.
    pub answered: u64,
    /// Its falling due was noted.
    pub due_told: bool,
    #[serde(skip)]
    pub robber: Option<Entity>,
}

impl Robbery {
    pub fn open(&self) -> bool {
        self.how.is_empty()
    }

    /// "your purse (40 chits) and the pitchfork".
    pub fn what(&self) -> String {
        let item = (!self.item.is_empty()).then(|| self.item_name.clone());
        match (self.chits, item) {
            (0, None) => "nothing".into(),
            (0, Some(i)) => i,
            (c, None) => format!("your purse ({c} chits)"),
            (c, Some(i)) => format!("your purse ({c} chits) and {i}"),
        }
    }

    /// The same, as the player says it: "my purse (40 chits) and the pitchfork".
    pub fn what_mine(&self) -> String {
        let w = self.what();
        match w.strip_prefix("your purse") {
            Some(rest) => format!("my purse{rest}"),
            None => w,
        }
    }

    /// What the region answers for: the chits and the worth of what was taken.
    pub fn owed(&self) -> u64 {
        self.chits + if self.item.is_empty() { 0 } else { self.worth }
    }

    /// When the region answers for it (game hours), once told to the watch.
    pub fn answer_at(&self) -> Option<f64> {
        self.reported_h.map(|h| h + ANSWER_DAYS * 24.0)
    }

    /// Whether the region answers for it now.
    pub fn due(&self, now: f64) -> bool {
        self.open() && self.taken_h.is_none() && self.answer_at().is_some_and(|a| now >= a)
    }

    /// One line for the law panel.
    pub fn state(&self, now: f64) -> String {
        match self.how.as_str() {
            "given" => format!("{} gave it all back", self.by),
            "bought" => "bought back".into(),
            "got_back" => "got back off them".into(),
            "collected" => "collected from the watch".into(),
            "answered" => format!("{} answered for it: {} chits", self.region, self.answered),
            "letter" => format!("the Road's letter paid {} chits", self.answered),
            "dead" => format!("{} is dead: it's on the body", self.by),
            _ if self.taken_h.is_some() => format!(
                "{} taken by {}: held by the watch for you",
                self.by,
                if self.taken_by.is_empty() {
                    "the watch"
                } else {
                    &self.taken_by
                }
            ),
            _ if self.due(now) => format!("not taken: {} answers for it", self.region),
            _ => match self.answer_at() {
                Some(at) => format!(
                    "told {}; {} answers in {}",
                    if self.told.is_empty() {
                        "the watch"
                    } else {
                        &self.told
                    },
                    self.region,
                    span(at - now)
                ),
                None => "not told to the watch".into(),
            },
        }
    }
}

/// "2 d 5 h", "5 h", "under an hour".
fn span(hours: f64) -> String {
    let h = hours.max(0.0).round() as u64;
    match (h / 24, h % 24) {
        (0, 0) => "under an hour".into(),
        (0, h) => format!("{h} h"),
        (d, 0) => format!("{d} d"),
        (d, h) => format!("{d} d {h} h"),
    }
}

/// A watchman fetching a robber (not saved: after a load the hue still stands).
#[derive(Clone, Debug, PartialEq)]
pub struct Fetch {
    /// The robbery (its index in [`Law::robbed`]).
    pub robbery: usize,
    pub guard: Entity,
    pub guard_name: String,
    pub robber: Entity,
    /// Taken: walking to the lockup.
    pub taken: bool,
    /// Real seconds when sent, or taken.
    pub since: f64,
}

/// An item's name as a thing taken: "Pitchfork" -> "the pitchfork" (the RPG's `defeat::the`).
pub fn the(name: &str) -> String {
    let mut c = name.chars();
    let lower = match c.next() {
        Some(f) => f.to_lowercase().chain(c).collect::<String>(),
        None => return String::new(),
    };
    if lower.starts_with("your ") || lower.starts_with("the ") || lower.starts_with("a ") {
        lower
    } else {
        format!("the {lower}")
    }
}

/// One stack someone carries: item, name, count, worth each, whose it was.
type Stack = (String, String, u64, u64, String);

/// What `who` carries (the RPG's `rpg.describe`): their purse, and each [`Stack`].
fn pockets(world: &mut World, who: Entity) -> Option<(u64, Vec<Stack>)> {
    if !has_api(world, "rpg.describe") {
        return None;
    }
    let sheet = call_api(world, "rpg.describe", json!({"who": who.to_bits()})).ok()?;
    let b = &sheet["belongings"];
    let stacks = b["stacks"]
        .as_array()
        .map(|s| {
            s.iter()
                .map(|s| {
                    (
                        s["item"].as_str().unwrap_or_default().to_string(),
                        s["name"].as_str().unwrap_or_default().to_string(),
                        s["count"].as_u64().unwrap_or(1),
                        s["value_chits"].as_u64().unwrap_or(0),
                        s["stolen_from"].as_str().unwrap_or_default().to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    Some((b["chits"].as_u64().unwrap_or(0), stacks))
}

/// The robber of `r`, alive and about (by its entity, else its name).
fn robber_of(world: &mut World, r: &Robbery) -> Option<Entity> {
    if world
        .get_resource::<StoryWorld>()
        .is_some_and(|s| s.dead.contains(&r.by))
    {
        return None;
    }
    r.robber
        .filter(|e| world.get_entity(*e).is_ok())
        .or_else(|| engine_core::registry::find_by_name(world, &r.by).ok())
}

/// NPC AI's and the RPG's words about a robbery or a defeat of the player (`robbed`,
/// `defeated`), and the watch's errands for a robber: whether `ev` was one.
pub(super) fn told(world: &mut World, ev: &engine_world::StoryEvent, me: Entity) -> bool {
    match ev.kind.as_str() {
        // Heard already ([`hear`]).
        "robbed" if ev.target == Some(me) => true,
        "defeated" if ev.target == Some(me) => {
            let by = ev
                .actor
                .map(|e| name_of(world, e))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "something".into());
            let text = match ev.item.strip_prefix("outcome.").unwrap_or(&ev.item) {
                "cell" => format!("taken down by {by}: to the cell"),
                "robbed" => format!("put down by {by}"),
                "bout" => format!("lost the bout to {by}"),
                "beaten" => format!("beaten by {by}, and left"),
                "mauled" => format!("mauled by {by}"),
                "spared" => format!("put down by {by}, and spared"),
                "death" => format!("killed by {by}"),
                o => format!("put down by {by} ({o})"),
            };
            world.resource_mut::<Law>().note(text);
            true
        }
        "ask" if ev.item == ROBBER_ERRAND => {
            take(world);
            true
        }
        "arrive" if ev.item == CELL_ERRAND => {
            held(world);
            true
        }
        _ => false,
    }
}

/// The RPG's robberies of the player, remembered as soon as the story looks (before the
/// quests that start from them ask after them): its own cursor on the story events.
pub fn hear(world: &mut World) {
    let Some(me) = player(world) else {
        return;
    };
    world.get_resource_or_insert_with(Law::default);
    let evs: Vec<engine_world::StoryEvent> = {
        let mut cursor = std::mem::take(&mut world.resource_mut::<Law>().robbed_cursor);
        let v = match world.get_resource::<Messages<engine_world::StoryEvent>>() {
            Some(m) => cursor
                .read(m)
                .filter(|e| e.kind == "robbed" && e.target == Some(me))
                .cloned()
                .collect(),
            None => Vec::new(),
        };
        world.resource_mut::<Law>().robbed_cursor = cursor;
        v
    };
    for ev in evs {
        robbed(world, &ev);
    }
}

/// A robbery remembered.
fn robbed(world: &mut World, ev: &engine_world::StoryEvent) {
    let robber = ev.actor.filter(|e| world.get_entity(*e).is_ok());
    let by = robber
        .map(|e| name_of(world, e))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "someone".into());
    let item = ev
        .item
        .strip_prefix("item.")
        .unwrap_or(&ev.item)
        .to_string();
    let chits = ev.amount.max(0.0) as u64;
    // Its name and worth: as the robber carries it now.
    let me_name = player(world).map(|p| name_of(world, p)).unwrap_or_default();
    let (item_name, worth) = robber
        .and_then(|r| pockets(world, r))
        .and_then(|(_, stacks)| {
            stacks
                .into_iter()
                .filter(|s| s.0 == item)
                .max_by_key(|s| (s.4 == me_name, s.3))
                .map(|s| (the(&s.1), s.3))
        })
        .unwrap_or_else(|| (the(&item.replace('_', " ")), 0));
    let at = robber
        .and_then(|e| pos_of(world, e))
        .or_else(|| player(world).and_then(|p| pos_of(world, p)));
    let region = region_of(world, &ev.place, at);
    let place = world
        .get_resource::<StoryWorld>()
        .and_then(|s| s.place(&ev.place).map(|p| p.title()))
        .unwrap_or_else(|| ev.place.clone());
    let r = Robbery {
        by: by.clone(),
        place: place.clone(),
        region,
        hours: game_hours(world),
        chits,
        item: item.clone(),
        item_name,
        worth,
        robber,
        ..Default::default()
    };
    let what = r.what();
    let mut law = world.resource_mut::<Law>();
    law.robbed.push(r);
    if law.robbed.len() > KEEP {
        law.robbed.remove(0);
        if let Some(f) = law.fetch.as_mut() {
            f.robbery = f.robbery.saturating_sub(1);
        }
    }
    law.note(if place.is_empty() {
        format!("robbed by {by}: {what}")
    } else {
        format!("robbed by {by} at {place}: {what}")
    });
}

/// The robbery the speaker did (open, not taken), else the latest open one when there is no
/// speaker: its index.
fn robbery_of(law: &Law, speaker: Option<&str>) -> Option<usize> {
    law.robbed
        .iter()
        .rposition(|r| r.open() && r.taken_h.is_none() && speaker.is_none_or(|s| r.by == s))
}

/// `story.law {act: "report_robbery", guard}`: the watchman (the speaker) is told of the
/// latest robbery not yet told; he goes for a robber within [`REACH_M`] of him.
pub(super) fn report(world: &mut World, args: &Json) -> Json {
    let guard_name = args["guard"].as_str().unwrap_or_default().to_string();
    let now = game_hours(world);
    let Some(i) = world
        .resource::<Law>()
        .robbed
        .iter()
        .rposition(|r| r.open() && r.reported_h.is_none() && r.taken_h.is_none())
    else {
        return json!({"ok": false, "why": "There's no robbery to tell of."});
    };
    let r = {
        let mut law = world.resource_mut::<Law>();
        let r = &mut law.robbed[i];
        r.reported_h = Some(now);
        r.told = guard_name.clone();
        r.clone()
    };
    let guard = engine_core::registry::find_by_name(world, &guard_name).ok();
    let robber = robber_of(world, &r);
    let near = match (
        guard.and_then(|g| pos_of(world, g)),
        robber.and_then(|e| pos_of(world, e)),
    ) {
        (Some(g), Some(b)) => g.distance(b) <= REACH_M,
        _ => false,
    };
    let busy = world.resource::<Law>().fetch.is_some();
    let sent = match (guard, robber) {
        (Some(g), Some(b)) if near && !busy => send(world, i, g, &guard_name, b),
        _ => false,
    };
    let mut law = world.resource_mut::<Law>();
    law.note(if sent {
        format!("told {guard_name} of the robbery by {}: he goes for them", r.by)
    } else {
        format!(
            "told {} of the robbery by {}: the hue is raised; if they're not taken in {} days {} answers for it",
            if guard_name.is_empty() {
                "the watch"
            } else {
                &guard_name
            },
            r.by,
            ANSWER_DAYS,
            r.region
        )
    });
    json!({"ok": true, "sent": sent, "robber": r.by, "answer_days": ANSWER_DAYS,
           "region": r.region})
}

/// Sends `guard` for the robber (NPC AI's `ask` errand; without NPC AI he takes them where
/// they stand).
fn send(world: &mut World, i: usize, guard: Entity, guard_name: &str, robber: Entity) -> bool {
    let since = real_now(world);
    world.resource_mut::<Law>().fetch = Some(Fetch {
        robbery: i,
        guard,
        guard_name: guard_name.to_string(),
        robber,
        taken: false,
        since,
    });
    let errand = has_api(world, "npc.errand")
        && call_api(
            world,
            "npc.errand",
            json!({"who": guard.to_bits(), "task": "ask", "whom": robber.to_bits(), "run": true,
                   "name": ROBBER_ERRAND}),
        )
        .is_ok();
    if !errand {
        take(world);
    }
    true
}

/// The watchman has the robber: his words, what was the player's taken off them and held,
/// and the robber walked to the lockup with him behind.
fn take(world: &mut World) {
    let Some(f) = world.resource::<Law>().fetch.clone().filter(|f| !f.taken) else {
        return;
    };
    let r = world.resource::<Law>().robbed.get(f.robbery).cloned();
    let Some(r) = r else {
        world.resource_mut::<Law>().fetch = None;
        return;
    };
    if let Err(e) = call_api(
        world,
        "story.scene",
        json!({"path": ROBBED_FILE, "node": TAKEN_NODE, "owner": f.guard_name,
               "actors": [f.guard_name, r.by], "earshot": 14.0}),
    ) {
        world
            .resource_mut::<Law>()
            .note(format!("robbed.yarn {TAKEN_NODE} wouldn't play: {e}"));
    }
    let (held_chits, held_item) = strip(world, f.robber, &r, true, true);
    let since = real_now(world);
    let now = game_hours(world);
    {
        let mut law = world.resource_mut::<Law>();
        let x = &mut law.robbed[f.robbery];
        x.taken_h = Some(now);
        x.taken_by = f.guard_name.clone();
        x.held_chits = held_chits;
        x.held_item = held_item;
        if let Some(fe) = law.fetch.as_mut() {
            fe.taken = true;
            fe.since = since;
        }
    }
    // To the lockup: the robber walks, the watchman behind.
    let cell = lockup(world, &r.region);
    let walked = match &cell {
        Some(c) if has_api(world, "npc.errand") => {
            let at = c.feet;
            let ok = call_api(
                world,
                "npc.errand",
                json!({"who": f.robber.to_bits(), "task": "go_to", "at": [at.x, at.y, at.z],
                       "name": CELL_ERRAND}),
            )
            .is_ok();
            if ok {
                let _ = call_api(
                    world,
                    "npc.errand",
                    json!({"who": f.guard.to_bits(), "task": "follow",
                           "whom": f.robber.to_bits(), "gap": 2.0, "name": ROBBER_ERRAND}),
                );
            }
            ok
        }
        _ => false,
    };
    let goods = held_words(held_chits, held_item, &r);
    world.resource_mut::<Law>().note(format!(
        "{} takes {} for robbery{}{}",
        f.guard_name,
        r.by,
        if goods.is_empty() {
            String::new()
        } else {
            format!(": {goods} held for you")
        },
        match &cell {
            Some(c) => format!("; to {}", c.title),
            None => String::new(),
        }
    ));
    if !walked {
        held(world);
    }
}

/// "40 chits and the pitchfork".
fn held_words(chits: u64, item: bool, r: &Robbery) -> String {
    match (chits, item) {
        (0, false) => String::new(),
        (0, true) => r.item_name.clone(),
        (c, false) => format!("{c} chits"),
        (c, true) => format!("{c} chits and {}", r.item_name),
    }
}

/// Takes what was the player's off the robber (the RPG's `rpg.confiscate` of what is marked
/// theirs, and `rpg.pay` from the robber's purse): (chits, the item). Without the RPG, what was
/// taken (a stand-in).
fn strip(world: &mut World, robber: Entity, r: &Robbery, purse: bool, item: bool) -> (u64, bool) {
    if !has_api(world, "rpg.confiscate") {
        return (if purse { r.chits } else { 0 }, item && !r.item.is_empty());
    }
    let me_name = player(world).map(|p| name_of(world, p)).unwrap_or_default();
    let got_item = item
        && !r.item.is_empty()
        && call_api(
            world,
            "rpg.confiscate",
            json!({"who": robber.to_bits(), "owner": me_name}),
        )
        .ok()
        .and_then(|t| t["taken"].as_array().cloned())
        .is_some_and(|t| t.iter().any(|s| s["item"] == json!(r.item)));
    let got_chits = if purse && r.chits > 0 {
        let have = pockets(world, robber).map_or(0, |p| p.0);
        let n = have.min(r.chits);
        if n > 0
            && call_api(
                world,
                "rpg.pay",
                json!({"who": robber.to_bits(), "amount": n}),
            )
            .is_ok_and(|v| v["ok"] != json!(false))
        {
            n
        } else {
            0
        }
    } else {
        0
    };
    (got_chits, got_item)
}

/// Gives the player chits and the robbery's item (the RPG's `rpg.give`; nothing without it).
fn give(world: &mut World, chits: u64, item: Option<&str>) {
    if !has_api(world, "rpg.give") {
        return;
    }
    if chits > 0 {
        let _ = call_api(world, "rpg.give", json!({"item": "chit", "count": chits}));
    }
    if let Some(i) = item.filter(|i| !i.is_empty()) {
        let _ = call_api(world, "rpg.give", json!({"item": i, "count": 1}));
    }
}

/// The robber is in the lockup (or as good as): the watchman back to his day.
fn held(world: &mut World) {
    let Some(f) = world.resource_mut::<Law>().fetch.take() else {
        return;
    };
    let_go(world, f.guard);
    let by = world
        .resource::<Law>()
        .robbed
        .get(f.robbery)
        .map(|r| (r.by.clone(), r.region.clone()));
    if let Some((by, region)) = by {
        let cell = lockup(world, &region).map(|c| c.title);
        world.resource_mut::<Law>().note(match cell {
            Some(c) => format!("{by} is held in {c} for robbery"),
            None => format!("{by} is held for robbery"),
        });
    }
}

/// `story.law {act: "collect_goods"}`: the watch gives the player what it took off a robber.
pub(super) fn collect(world: &mut World) -> Json {
    let Some(i) = world
        .resource::<Law>()
        .robbed
        .iter()
        .rposition(|r| r.open() && r.taken_h.is_some())
    else {
        return json!({"ok": false, "why": "The watch holds nothing of yours."});
    };
    let r = world.resource::<Law>().robbed[i].clone();
    give(world, r.held_chits, r.held_item.then_some(r.item.as_str()));
    let goods = held_words(r.held_chits, r.held_item, &r);
    let mut law = world.resource_mut::<Law>();
    let x = &mut law.robbed[i];
    x.how = "collected".into();
    x.back_chits = r.held_chits;
    x.back_item = r.held_item;
    law.note(if goods.is_empty() {
        format!("nothing of what {} took was on them", r.by)
    } else {
        format!("collected {goods} from the watch")
    });
    json!({"ok": true, "chits": r.held_chits, "item": if r.held_item { r.item_name } else { String::new() }})
}

/// `story.law {act: "region_answers"}`: the region pays for a robbery whose robber it didn't
/// take in time.
pub(super) fn region_answers(world: &mut World) -> Json {
    let now = game_hours(world);
    let Some(i) = world
        .resource::<Law>()
        .robbed
        .iter()
        .rposition(|r| r.due(now))
    else {
        return json!({"ok": false, "why": "Nothing's owed you yet."});
    };
    let r = world.resource::<Law>().robbed[i].clone();
    let owed = r.owed();
    give(world, owed, None);
    let mut law = world.resource_mut::<Law>();
    let x = &mut law.robbed[i];
    x.how = "answered".into();
    x.answered = owed;
    law.note(format!(
        "{} answers for the robbery by {}: {owed} chits paid",
        r.region, r.by
    ));
    json!({"ok": true, "paid": owed, "region": r.region})
}

/// A letter of conduct answers for a robbery done under it (Round 55, [`crate::road`]): the
/// open robbery by `by` done at `at_h` (else the latest open one since then) paid its owed,
/// ended "letter". What was paid.
pub(crate) fn answer_by_letter(
    world: &mut World,
    at_h: f64,
    by: &str,
    letter: &str,
) -> Option<u64> {
    let law = world.get_resource::<Law>()?;
    let i = law
        .robbed
        .iter()
        .rposition(|r| r.open() && r.by == by && (r.hours - at_h).abs() < 0.01)
        .or_else(|| {
            law.robbed
                .iter()
                .rposition(|r| r.open() && r.hours >= at_h - 0.01)
        })?;
    let r = law.robbed[i].clone();
    let owed = r.owed();
    give(world, owed, None);
    let mut law = world.resource_mut::<Law>();
    let x = &mut law.robbed[i];
    x.how = "letter".into();
    x.answered = owed;
    law.note(format!(
        "{letter} paid for the robbery by {}: {owed} chits",
        r.by
    ));
    Some(owed)
}

/// `story.law {act: "give_back", robber}`: the robber (the speaker) gives back all they took.
pub(super) fn give_back(world: &mut World, args: &Json) -> Json {
    let speaker = args["robber"].as_str().unwrap_or_default().to_string();
    let Some(i) = robbery_of(world.resource::<Law>(), Some(&speaker)) else {
        return json!({"ok": false, "why": "They took nothing of yours."});
    };
    let r = world.resource::<Law>().robbed[i].clone();
    let Some(robber) = robber_of(world, &r) else {
        return json!({"ok": false, "why": format!("{} isn't here.", r.by)});
    };
    let (c, item) = strip(world, robber, &r, true, true);
    give(world, c, item.then_some(r.item.as_str()));
    let mut law = world.resource_mut::<Law>();
    let x = &mut law.robbed[i];
    x.how = "given".into();
    x.back_chits = c;
    x.back_item = item;
    let got = held_words(c, item, &r);
    law.note(format!(
        "{} gave back {}",
        r.by,
        if got.is_empty() { "nothing" } else { &got }
    ));
    json!({"ok": true, "chits": c, "item": item})
}

/// What the robber the speaker is sells back what they took for: its worth (at least 1).
fn price(r: &Robbery) -> u64 {
    r.worth.max(1)
}

/// `story.law {act: "buy_back", robber}`: the player buys back the thing taken (the purse
/// stays theirs).
pub(super) fn buy_back(world: &mut World, args: &Json) -> Json {
    let speaker = args["robber"].as_str().unwrap_or_default().to_string();
    let Some(i) = robbery_of(world.resource::<Law>(), Some(&speaker)) else {
        return json!({"ok": false, "why": "They took nothing of yours."});
    };
    let r = world.resource::<Law>().robbed[i].clone();
    if r.item.is_empty() {
        return json!({"ok": false, "why": "They took only your purse."});
    }
    let Some(robber) = robber_of(world, &r) else {
        return json!({"ok": false, "why": format!("{} isn't here.", r.by)});
    };
    let cost = price(&r);
    if has_api(world, "rpg.pay") {
        match call_api(world, "rpg.pay", json!({"amount": cost})) {
            Ok(v) if v["ok"] == json!(false) => return json!({"ok": false, "why": v["why"]}),
            Err(e) => return json!({"ok": false, "why": e}),
            _ => {}
        }
        let _ = call_api(
            world,
            "rpg.give",
            json!({"who": robber.to_bits(), "item": "chit", "count": cost}),
        );
    }
    let (_, item) = strip(world, robber, &r, false, true);
    give(world, 0, item.then_some(r.item.as_str()));
    let mut law = world.resource_mut::<Law>();
    let x = &mut law.robbed[i];
    x.how = "bought".into();
    x.back_item = item;
    law.note(format!(
        "bought {} back from {} for {cost} chits{}",
        r.item_name,
        r.by,
        if r.chits > 0 {
            format!("; they keep your {} chits", r.chits)
        } else {
            String::new()
        }
    ));
    json!({"ok": true, "paid": cost})
}

/// `story.law {act: "fight", robber}`: the speaker sets on the player (NPC AI's `attack`
/// order); what they took can be taken off them when they're down.
pub(super) fn fight(world: &mut World, args: &Json) -> Json {
    let speaker = args["robber"].as_str().unwrap_or_default().to_string();
    let Ok(robber) = engine_core::registry::find_by_name(world, &speaker) else {
        return json!({"ok": false, "why": format!("{speaker} isn't here.")});
    };
    let Some(me) = player(world) else {
        return json!({"ok": false, "why": "There's no one to fight."});
    };
    if !has_api(world, "npc.order") {
        return json!({"ok": false, "why": "stand-in: npc.order isn't in this game"});
    }
    match call_api(
        world,
        "npc.order",
        json!({"ids": robber.to_bits(), "order": {"attack": me.to_bits()}}),
    ) {
        Ok(_) => {
            world
                .resource_mut::<Law>()
                .note(format!("{speaker} sets on them"));
            json!({"ok": true})
        }
        Err(e) => json!({"ok": false, "why": e}),
    }
}

/// `story_info("law", owner, …)` for robberies.
pub(super) fn info(world: &mut World, what: &str, owner: Option<Entity>) -> Json {
    let now = game_hours(world);
    let speaker = owner.map(|o| name_of(world, o));
    let purse = if what == "can_buy_back" {
        chits(world)
    } else {
        None
    };
    let law = world.resource::<Law>();
    let latest = law.robbed.last();
    match what {
        // Who robbed them last and what of ("" none), and whether that's settled, told.
        "robbed_by" => json!(
            law.robbed
                .iter()
                .rev()
                .find(|r| r.open())
                .map(|r| r.by.clone())
                .unwrap_or_default()
        ),
        "robbed_goods" => json!(
            law.robbed
                .iter()
                .rev()
                .find(|r| r.open())
                .map(|r| r.what_mine())
                .unwrap_or_default()
        ),
        "robbery_settled" => json!(latest.is_some_and(|r| !r.open())),
        "robbery_reported" => json!(latest.is_some_and(|r| r.reported_h.is_some())),
        "can_report" => json!(
            law.robbed
                .iter()
                .any(|r| r.open() && r.reported_h.is_none() && r.taken_h.is_none())
        ),
        // Of the speaker: whether they robbed the player (and it's not settled), what of,
        // and what they'd sell it back for.
        "robbed_me" => json!(robbery_of(law, speaker.as_deref().or(Some(""))).is_some()),
        "took_from_me" => json!(
            robbery_of(law, speaker.as_deref().or(Some("")))
                .map(|i| law.robbed[i].what())
                .unwrap_or_default()
        ),
        "buy_back" => json!(
            robbery_of(law, speaker.as_deref().or(Some("")))
                .map(|i| &law.robbed[i])
                .filter(|r| !r.item.is_empty())
                .map_or(0, price)
        ),
        "can_buy_back" => json!(
            robbery_of(law, speaker.as_deref().or(Some("")))
                .map(|i| &law.robbed[i])
                .filter(|r| !r.item.is_empty())
                .is_some_and(|r| purse.is_none_or(|c| c >= price(r)))
        ),
        // The watch's: goods held for them, and what a region owes them now.
        "goods_held" => json!(
            law.robbed
                .iter()
                .rev()
                .find(|r| r.open() && r.taken_h.is_some())
                .map(|r| held_words(r.held_chits, r.held_item, r))
                .unwrap_or_default()
        ),
        "region_owes" => json!(
            law.robbed
                .iter()
                .rev()
                .find(|r| r.due(now))
                .map_or(0, Robbery::owed)
        ),
        "answer_days" => json!(ANSWER_DAYS),
        "fetching" => json!(law.fetch.is_some()),
        _ => Json::Null,
    }
}

/// The watch's fetch going on (its fallbacks), robberies falling due, and robbers' pockets:
/// what was taken gone from them is back (lifted, or taken off the body).
pub(super) fn step(world: &mut World) {
    let real = real_now(world);
    if let Some(f) = world.resource::<Law>().fetch.clone() {
        let alive = world.get_entity(f.robber).is_ok() && world.get_entity(f.guard).is_ok();
        if !alive {
            world.resource_mut::<Law>().fetch = None;
            let_go(world, f.guard);
        } else if !f.taken && real - f.since >= FETCH_WAIT_S {
            take(world);
        } else if f.taken && real - f.since >= LOCKUP_WAIT_S {
            held(world);
        }
    }
    let now = game_hours(world);
    let due: Vec<usize> = world
        .resource::<Law>()
        .robbed
        .iter()
        .enumerate()
        .filter(|(_, r)| r.due(now) && !r.due_told)
        .map(|(i, _)| i)
        .collect();
    for i in due {
        let mut law = world.resource_mut::<Law>();
        let r = &mut law.robbed[i];
        r.due_told = true;
        let text = format!(
            "{} not taken in {} days: {} answers for the robbery ({} chits)",
            r.by,
            ANSWER_DAYS,
            r.region,
            r.owed()
        );
        law.note(text);
    }
    // Robbers' pockets, now and then.
    let last = world.resource::<Law>().pockets_at;
    if real - last < STEP_S && last > 0.0 {
        return;
    }
    world.resource_mut::<Law>().pockets_at = real;
    if !has_api(world, "rpg.describe") {
        return;
    }
    let me_name = player(world).map(|p| name_of(world, p)).unwrap_or_default();
    let fetching = world.resource::<Law>().fetch.as_ref().map(|f| f.robbery);
    let open: Vec<(usize, Robbery)> = world
        .resource::<Law>()
        .robbed
        .iter()
        .enumerate()
        .filter(|(i, r)| r.open() && r.taken_h.is_none() && Some(*i) != fetching)
        .map(|(i, r)| (i, r.clone()))
        .collect();
    for (i, r) in open {
        let dead = world
            .get_resource::<StoryWorld>()
            .is_some_and(|s| s.dead.contains(&r.by));
        if dead {
            let mut law = world.resource_mut::<Law>();
            law.robbed[i].how = "dead".into();
            law.note(format!("{} is dead: what they took is on the body", r.by));
            continue;
        }
        let Some(robber) = robber_of(world, &r) else {
            continue;
        };
        let Some((purse, stacks)) = pockets(world, robber) else {
            continue;
        };
        let item_there = !r.item.is_empty()
            && stacks
                .iter()
                .any(|s| s.0 == r.item && (s.4 == me_name || me_name.is_empty()));
        let item_back = !r.item.is_empty() && !item_there;
        let purse_back = r.chits > 0 && purse < r.chits;
        let all_back = (r.item.is_empty() || item_back) && (r.chits == 0 || purse_back);
        let mut law = world.resource_mut::<Law>();
        let x = &mut law.robbed[i];
        if item_back && !x.back_item {
            x.back_item = true;
        }
        if purse_back && x.back_chits == 0 {
            x.back_chits = r.chits.saturating_sub(purse);
        }
        if all_back {
            x.how = "got_back".into();
            let what = r.what();
            law.note(format!("got back {what} off {}", r.by));
        }
    }
}

/// For the panel: the robberies, newest last.
pub(super) fn describe(law: &Law, now: f64) -> Json {
    json!(
        law.robbed
            .iter()
            .map(|r| {
                let mut j = serde_json::to_value(r).unwrap_or_default();
                j["what"] = json!(r.what());
                j["state"] = json!(r.state(now));
                j["owed"] = json!(r.owed());
                j["answer_in_h"] = match r.answer_at() {
                    Some(a) if r.open() && r.taken_h.is_none() => json!((a - now).max(0.0)),
                    _ => Json::Null,
                };
                j
            })
            .collect::<Vec<_>>()
    )
}

/// Where a robber is now, for the panel's fetch line.
pub(super) fn fetch_line(world: &World) -> Option<String> {
    let law = world.resource::<Law>();
    let f = law.fetch.as_ref()?;
    let by = law.robbed.get(f.robbery).map(|r| r.by.clone())?;
    Some(if f.taken {
        format!("{} walks {by} to the lockup", f.guard_name)
    } else {
        format!("{} goes for {by}", f.guard_name)
    })
}
