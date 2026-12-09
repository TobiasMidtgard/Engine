//! The law in the story: what the player owes each region, and the watchman's word when NPC
//! AI's hue and cry stops them (Round 42, research §47).
//!
//! NPC AI's villagers see a crime, shout, fetch the watch and close in round the culprit
//! (`engine_npc::law`), and say what they do as story events; "the game keeps bounties, fines
//! and jail". This is that, by story events alone (neither crate depends on the other):
//!
//! * **Charges.** A crime is one once someone saw it (Kingdom Come: Deliverance): NPC AI's
//!   `witnessed` for the player, or its `hue` (a trespasser who would not go when told), adds
//!   the crime's fine to the bounty of the region where it was done (the place's `region`: one
//!   bounty for each, as Skyrim keeps one for each hold), once for each crime while the hue is
//!   up. Trespass [`TRESPASS`], assault [`ASSAULT`], theft [`THEFT`] and half what the goods
//!   the RPG says were stolen since are worth (Skyrim's half value; `rpg.describe`'s
//!   `value_chits`).
//! * **Stopped.** NPC AI's `accost` (the watchman come to talking distance) starts the
//!   watchman's conversation, `dialogue/shared/law.yarn`'s `Halt`, with them as its owner.
//!   There the player pays (`<<pay_bounty>>`: the bounty in chits, the stolen goods taken
//!   back), goes quietly (`<<go_to_jail>>`: [`jail_days`] in the region's lockup, passed on
//!   the clock, the goods taken back), talks their way out (a check, only for a bounty of
//!   [`LET_OFF_MAX`] or less and once in a region: `<<let_off>>`) or runs (`<<resist>>`:
//!   [`FLED`] more, and the hue goes on).
//! * **Settled.** Paying, the lockup and being let off send NPC AI's `settled` (the player as
//!   the actor, the watchman as the target, how in `item`, the chits in `amount`): everyone
//!   goes back to their day. A hue lost (`lost`: nobody saw them for a while) leaves the
//!   bounty owed, and a watchman can be paid later (law.yarn's `Settle` topic).
//! * The ledger is saved with the story (`"law"` in story.save); a hue in progress is not (NPC
//!   AI's isn't either).
//!
//! `story.law` reads and moves it; the console's `bounty` shows it; the Story tab's Law panel
//! draws it.

use std::collections::BTreeMap;

use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::*;
use engine_core::App;
use engine_core::math::DVec3;
use engine_core::prelude::Name;
use engine_core::registry::{ApiRegistry, call_api};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::quest_world::{StoryWorld, game_hours, place_around, player, pos_of};

/// Fines in chits (10 a mark; a bed for the night is 10).
pub const TRESPASS: u64 = 5;
pub const ASSAULT: u64 = 40;
/// A theft's fine before half the goods' worth.
pub const THEFT: u64 = 10;
/// Running from the watch when stopped.
pub const FLED: u64 = 20;
/// The lockup: a day for each this many chits owed, at least one day and at most
/// [`MOST_DAYS`] (Oblivion's day for each 100 gold, Skyrim's seven at most).
pub const CHITS_A_DAY: u64 = 50;
pub const MOST_DAYS: u64 = 7;
/// A watchman can be talked out of a bounty this small, once in a region.
pub const LET_OFF_MAX: u64 = 30;
/// The watchman's conversation.
pub const LAW_FILE: &str = "dialogue/shared/law";
pub const HALT_NODE: &str = "Halt";
/// The settlements kept in a region's history.
const HISTORY: usize = 8;
/// Notes kept for the Story tab.
const NOTES: usize = 16;

/// A crime charged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Charge {
    /// trespass, theft, assault, fled.
    pub crime: String,
    pub chits: u64,
    /// Where (a room or place id).
    pub place: String,
    /// Who saw it (their name).
    pub witness: String,
    /// What was taken ("Bolt of cloth"), for a theft.
    pub goods: String,
    /// Game hours.
    pub hours: f64,
}

/// How a bounty was settled.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settled {
    /// paid, jailed, let off.
    pub how: String,
    pub chits: u64,
    pub days: u64,
    pub hours: f64,
    /// The crimes it settled.
    pub crimes: Vec<String>,
}

/// One region's account with the law.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Region {
    /// Chits owed.
    pub bounty: u64,
    /// The crimes not yet settled.
    pub charges: Vec<Charge>,
    pub history: Vec<Settled>,
    /// A watchman here has let them off once.
    pub let_off: bool,
    /// The crimes charged while the hue now up is up (each counts once).
    #[serde(skip)]
    pub open: Vec<String>,
}

impl Region {
    /// The worst crime owed ("" with none).
    pub fn worst(&self) -> &str {
        let rank = |c: &str| match c {
            "assault" => 3,
            "theft" => 2,
            "fled" => 1,
            _ => 0,
        };
        self.charges
            .iter()
            .map(|c| c.crime.as_str())
            .max_by_key(|c| rank(c))
            .unwrap_or("")
    }
}

/// The watchman who stopped the player, and their conversation.
#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    pub guard: Entity,
    pub guard_name: String,
    pub region: String,
    /// The crime they were stopped for.
    pub crime: String,
    /// The conversation's id.
    pub talk: Option<u64>,
}

/// The ledger: each region's bounty, the stop going on, what was stolen since the last charge.
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Law {
    pub regions: BTreeMap<String, Region>,
    #[serde(skip)]
    pub stop: Option<Stop>,
    /// The RPG's thefts by the player not yet charged: (item record, count).
    #[serde(skip)]
    pub taken: Vec<(String, u32)>,
    /// What happened, newest last, for the Story tab.
    #[serde(skip)]
    pub notes: Vec<String>,
    #[serde(skip)]
    cursor: MessageCursor<engine_world::StoryEvent>,
    /// Changes whenever any of it does.
    #[serde(skip)]
    pub version: u64,
}

impl Law {
    pub fn bounty(&self, region: &str) -> u64 {
        self.regions.get(region).map_or(0, |r| r.bounty)
    }

    fn note(&mut self, text: String) {
        engine_core::log::info!(target: "story.law", "{text}");
        self.notes.push(text);
        if self.notes.len() > NOTES {
            self.notes.remove(0);
        }
        self.version += 1;
    }
}

/// Days in the lockup for a bounty.
pub fn jail_days(bounty: u64) -> u64 {
    bounty.div_ceil(CHITS_A_DAY).clamp(1, MOST_DAYS)
}

/// A crime's fine before any goods.
pub fn fine_for(crime: &str) -> u64 {
    match crime {
        "trespass" => TRESPASS,
        "assault" => ASSAULT,
        "theft" => THEFT,
        "fled" => FLED,
        _ => TRESPASS,
    }
}

fn has_api(world: &World, name: &str) -> bool {
    world
        .get_resource::<ApiRegistry>()
        .is_some_and(|r| r.get(name).is_some())
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map(|n| n.as_str().to_string())
        .unwrap_or_default()
}

/// The region a crime done at `place` (a room or place id) by someone at `at` belongs to: the
/// place's `region`, else that of the places round `at` (the smallest first), else the place's
/// first word ("town.ward": "town"), else "here".
pub fn region_of(world: &mut World, place: &str, at: Option<DVec3>) -> String {
    let sw = world
        .get_resource::<StoryWorld>()
        .cloned()
        .unwrap_or_default();
    if let Some(p) = sw.place(place).filter(|p| !p.region.is_empty()) {
        return p.region.clone();
    }
    if let Some(at) = at {
        if let Some(p) = place_around(world, &sw, at)
            .and_then(|id| sw.place(&id).cloned())
            .filter(|p| !p.region.is_empty())
        {
            return p.region;
        }
        let mut round: Vec<(f64, String)> = sw
            .places
            .iter()
            .filter(|p| !p.region.is_empty())
            .filter_map(|p| {
                let c = crate::quest_world::place_center(world, p)?;
                p.holds(c, at).then(|| (p.radius_m(), p.region.clone()))
            })
            .collect();
        round.sort_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, r)) = round.into_iter().next() {
            return r;
        }
    }
    match place.split('.').next() {
        Some(w) if !w.is_empty() => w.to_string(),
        _ => "here".into(),
    }
}

/// The player's stolen goods: (item record, name, count, worth in chits, owner).
pub fn stolen_goods(world: &mut World) -> Vec<(String, String, u64, u64, String)> {
    if !has_api(world, "rpg.describe") {
        return Vec::new();
    }
    let Ok(sheet) = call_api(world, "rpg.describe", json!({})) else {
        return Vec::new();
    };
    sheet["belongings"]["stacks"]
        .as_array()
        .map(|stacks| {
            stacks
                .iter()
                .filter_map(|s| {
                    let owner = s["stolen_from"].as_str()?;
                    Some((
                        s["item"].as_str().unwrap_or_default().to_string(),
                        s["name"].as_str().unwrap_or_default().to_string(),
                        s["count"].as_u64().unwrap_or(1),
                        s["value_chits"].as_u64().unwrap_or(0),
                        owner.to_string(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The player's chits (None without the RPG).
fn chits(world: &mut World) -> Option<u64> {
    if !has_api(world, "rpg.describe") {
        return None;
    }
    call_api(world, "rpg.describe", json!({}))
        .ok()
        .and_then(|s| s["belongings"]["chits"].as_u64())
}

/// Reads the story events NPC AI and the RPG sent this frame (after the story's own
/// [`crate::quest_world::gather`]).
pub fn step(world: &mut World) {
    let told: Vec<engine_world::StoryEvent> = {
        let mut law = world.get_resource_or_insert_with(Law::default).clone();
        let evs = match world.get_resource::<Messages<engine_world::StoryEvent>>() {
            Some(m) => law.cursor.read(m).cloned().collect(),
            None => Vec::new(),
        };
        world.resource_mut::<Law>().cursor = law.cursor;
        evs
    };
    let Some(me) = player(world) else {
        return;
    };
    for ev in told {
        if ev.actor != Some(me) {
            continue;
        }
        match ev.kind.as_str() {
            "crime" => {
                let item = ev
                    .item
                    .strip_prefix("item.")
                    .unwrap_or(&ev.item)
                    .to_string();
                let n = ev.amount.max(1.0) as u32;
                world.resource_mut::<Law>().taken.push((item, n));
            }
            "witnessed" | "hue" => charge(world, &ev, me),
            "recognised" => recognised(world, &ev, me),
            "accost" => stopped(world, &ev, me),
            "lost" => {
                let mut law = world.resource_mut::<Law>();
                for r in law.regions.values_mut() {
                    r.open.clear();
                }
                law.stop = None;
                let owed: u64 = law.regions.values().map(|r| r.bounty).sum();
                law.note(format!(
                    "got away from the hue and cry ({owed} chits still owed)"
                ));
                wanted(world, me);
            }
            _ => {}
        }
    }
    // A stop whose conversation ended without a word on it (walked off, or the talk closed):
    // nothing settled, the hue goes on.
    let talk = world.resource::<Law>().stop.as_ref().and_then(|s| s.talk);
    if let Some(id) = talk {
        let done = world
            .get_resource::<crate::story::StoryRuns>()
            .is_none_or(|r| r.runs.iter().find(|x| x.id == id).is_none_or(|x| x.done));
        if done {
            let mut law = world.resource_mut::<Law>();
            law.stop = None;
            law.note("the watchman's talk ended with nothing settled".into());
        }
    }
}

/// Seen again for a crime still owed (NPC AI's word gets round: a guard or a first-hand witness
/// knows the face): the hue raised anew is for a crime already charged, so it is not charged
/// again, here or wherever it is owed.
fn recognised(world: &mut World, ev: &engine_world::StoryEvent, me: Entity) {
    let crime = if ev.item.is_empty() {
        "trespass".to_string()
    } else {
        ev.item.clone()
    };
    let at = pos_of(world, me);
    let here = region_of(world, &ev.place, at);
    let who = ev.target.map(|e| name_of(world, e)).unwrap_or_default();
    let mut law = world.resource_mut::<Law>();
    let mut owed = Vec::new();
    for (name, r) in law.regions.iter_mut() {
        if (name == &here || r.charges.iter().any(|c| c.crime == crime)) && !r.open.contains(&crime)
        {
            r.open.push(crime.clone());
        }
        if r.charges.iter().any(|c| c.crime == crime) {
            owed.push(name.clone());
        }
    }
    if !law.regions.contains_key(&here) {
        law.regions
            .entry(here.clone())
            .or_default()
            .open
            .push(crime.clone());
    }
    let by = if who.is_empty() {
        String::new()
    } else {
        format!(" by {who}")
    };
    law.note(format!(
        "recognised{by} for the {crime} still owed in {}",
        if owed.is_empty() {
            "no region".to_string()
        } else {
            owed.join(", ")
        }
    ));
}

/// Tells NPC AI the player is wanted wherever a bounty stands, so that region's guards know the
/// face on sight (`wanted` {actor, item: the worst crime, place: the start of the rooms the
/// crime was done in, "" for every guard}).
fn wanted(world: &mut World, me: Entity) {
    let list: Vec<(String, String, u64)> = world
        .resource::<Law>()
        .regions
        .values()
        .filter(|r| r.bounty > 0)
        .map(|r| {
            let rooms = r
                .charges
                .iter()
                .rev()
                .find_map(|c| c.place.split_once('.').map(|(a, _)| a.to_string()))
                .unwrap_or_default();
            (r.worst().to_string(), rooms, r.bounty)
        })
        .collect();
    let Some(mut m) = world.get_resource_mut::<Messages<engine_world::StoryEvent>>() else {
        return;
    };
    for (crime, rooms, bounty) in list {
        m.write(engine_world::StoryEvent {
            kind: "wanted".into(),
            actor: Some(me),
            target: None,
            item: crime,
            place: rooms,
            amount: bounty as f64,
        });
    }
}

/// A crime seen: charged once while the hue is up.
fn charge(world: &mut World, ev: &engine_world::StoryEvent, me: Entity) {
    let crime = if ev.item.is_empty() {
        "trespass".to_string()
    } else {
        ev.item.clone()
    };
    let at = pos_of(world, me);
    let region = region_of(world, &ev.place, at);
    if world
        .resource::<Law>()
        .regions
        .get(&region)
        .is_some_and(|r| r.open.contains(&crime))
    {
        return;
    }
    let (mut chits, mut goods) = (fine_for(&crime), String::new());
    if crime == "theft" {
        let taken = std::mem::take(&mut world.resource_mut::<Law>().taken);
        let carried = stolen_goods(world);
        let mut worth = 0;
        let mut names = Vec::new();
        for (item, n) in &taken {
            if let Some((_, name, count, value, _)) = carried.iter().find(|c| &c.0 == item) {
                worth += value / (*count).max(1) * u64::from(*n);
                names.push(if *n > 1 {
                    format!("{n} × {name}")
                } else {
                    name.clone()
                });
            }
        }
        chits += worth / 2;
        goods = names.join(", ");
    }
    let witness = ev.target.map(|e| name_of(world, e)).unwrap_or_default();
    let hours = game_hours(world);
    let mut law = world.resource_mut::<Law>();
    let r = law.regions.entry(region.clone()).or_default();
    r.open.push(crime.clone());
    r.bounty += chits;
    r.charges.push(Charge {
        crime: crime.clone(),
        chits,
        place: ev.place.clone(),
        witness: witness.clone(),
        goods: goods.clone(),
        hours,
    });
    let total = r.bounty;
    let seen = if witness.is_empty() {
        String::new()
    } else {
        format!(", seen by {witness}")
    };
    let what = if goods.is_empty() {
        String::new()
    } else {
        format!(" ({goods})")
    };
    law.note(format!(
        "{crime}{what}{seen}: {chits} chits; {total} owed in {region}"
    ));
}

/// The watchman has stopped the player: their conversation.
fn stopped(world: &mut World, ev: &engine_world::StoryEvent, me: Entity) {
    let Some(guard) = ev.target else {
        return;
    };
    if world.resource::<Law>().stop.is_some() {
        return;
    }
    let at = pos_of(world, me);
    let region = region_of(world, &ev.place, at);
    // Stopped for a crime not charged yet (no word of the witness came): charge it now.
    let crime = if ev.item.is_empty() {
        "trespass".to_string()
    } else {
        ev.item.clone()
    };
    if !world
        .resource::<Law>()
        .regions
        .get(&region)
        .is_some_and(|r| r.open.contains(&crime))
    {
        let mut seen = ev.clone();
        seen.kind = "witnessed".into();
        charge(world, &seen, me);
    }
    let guard_name = name_of(world, guard);
    let mut stop = Stop {
        guard,
        guard_name: guard_name.clone(),
        region: region.clone(),
        crime,
        talk: None,
    };
    if guard_name.is_empty() {
        world
            .resource_mut::<Law>()
            .note("stopped by a watchman with no name: no talk".into());
    } else {
        match call_api(
            world,
            "story.start",
            json!({"path": LAW_FILE, "node": HALT_NODE, "owner": guard_name}),
        ) {
            Ok(r) => stop.talk = r["id"].as_u64(),
            Err(e) => world
                .resource_mut::<Law>()
                .note(format!("the watchman's talk wouldn't start: {e}")),
        }
    }
    let owed = world.resource::<Law>().bounty(&region);
    let mut law = world.resource_mut::<Law>();
    law.note(format!(
        "stopped by {} in {region}: {owed} chits owed",
        if guard_name.is_empty() {
            "the watch"
        } else {
            guard_name.as_str()
        }
    ));
    law.stop = Some(stop);
}

/// The region the law talks of now: the stop's, else where the player stands.
pub fn current_region(world: &mut World) -> String {
    if let Some(s) = &world.resource::<Law>().stop {
        return s.region.clone();
    }
    let at = player(world).and_then(|p| pos_of(world, p));
    region_of(world, "", at)
}

/// Takes the stolen goods back (`rpg.confiscate`, else each stolen stack by `rpg.take`):
/// what was taken, in words.
fn confiscate(world: &mut World) -> String {
    let goods = stolen_goods(world);
    if goods.is_empty() {
        return String::new();
    }
    if has_api(world, "rpg.confiscate") {
        let _ = call_api(world, "rpg.confiscate", json!({}));
    } else if has_api(world, "rpg.take") {
        for (item, _, count, _, _) in &goods {
            let _ = call_api(world, "rpg.take", json!({"item": item, "count": count}));
        }
    }
    goods
        .iter()
        .map(|(_, name, n, _, _)| {
            if *n > 1 {
                format!("{n} × {name}")
            } else {
                name.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Settles the region's bounty and tells NPC AI (`settled`).
fn settle(world: &mut World, region: &str, how: &str, chits: u64, days: u64) {
    let me = player(world);
    let hours = game_hours(world);
    let guard = world.resource::<Law>().stop.as_ref().map(|s| s.guard);
    {
        let mut law = world.resource_mut::<Law>();
        let r = law.regions.entry(region.to_string()).or_default();
        let crimes: Vec<String> = r.charges.drain(..).map(|c| c.crime).collect();
        r.bounty = 0;
        r.open.clear();
        r.history.push(Settled {
            how: how.into(),
            chits,
            days,
            hours,
            crimes,
        });
        if r.history.len() > HISTORY {
            r.history.remove(0);
        }
        law.stop = None;
    }
    if let Some(mut m) = world.get_resource_mut::<Messages<engine_world::StoryEvent>>() {
        m.write(engine_world::StoryEvent {
            kind: "settled".into(),
            actor: me,
            target: guard,
            item: how.into(),
            place: region.into(),
            amount: chits as f64,
        });
    }
}

/// `story.law {act}`: what the watchman's conversation does.
pub fn act(world: &mut World, what: &str) -> Result<Json, String> {
    let region = current_region(world);
    let owed = world.resource::<Law>().bounty(&region);
    match what {
        "pay" => {
            if owed > 0 && has_api(world, "rpg.pay") {
                let r = call_api(world, "rpg.pay", json!({"amount": owed}))?;
                if r["ok"] == json!(false) {
                    return Ok(json!({"ok": false, "why": r["why"]}));
                }
            }
            let goods = confiscate(world);
            settle(world, &region, "paid", owed, 0);
            world.resource_mut::<Law>().note(format!(
                "paid {owed} chits in {region}{}",
                taken_words(&goods)
            ));
            Ok(json!({"ok": true, "paid": owed, "taken": goods}))
        }
        "jail" => {
            let days = jail_days(owed);
            let goods = confiscate(world);
            let cell = lockup(world, &region);
            if let Some((_, feet)) = &cell {
                crate::quest_play::put_player(world, *feet);
            }
            // The game's jail moves its clock on the days itself and takes its toll (the RPG:
            // a skill's progress a day); without one the story waits them out.
            let planning = world.contains_resource::<crate::quest_play::Planning>();
            let jailed = if has_api(world, "rpg.jail") && !planning {
                call_api(world, "rpg.jail", json!({"days": days}))
                    .ok()
                    .filter(|r| r["ok"] != false)
            } else {
                None
            };
            if jailed.is_none() {
                crate::quest_world::wait_hours(world, days as f64 * 24.0);
            }
            let lost: Vec<String> = jailed
                .as_ref()
                .and_then(|r| r["lost"].as_array())
                .map(|l| {
                    l.iter()
                        .filter_map(|x| x["skill"].as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            settle(world, &region, "jailed", owed, days);
            let at = cell.as_ref().map(|c| c.0.clone()).unwrap_or_default();
            world.resource_mut::<Law>().note(format!(
                "{} in {}{}{}",
                days_words(days),
                if at.is_empty() {
                    "the lockup (none built: served where stopped)".to_string()
                } else {
                    at.clone()
                },
                taken_words(&goods),
                if lost.is_empty() {
                    String::new()
                } else {
                    format!("; progress lost in {}", lost.join(", "))
                }
            ));
            Ok(json!({"ok": true, "days": days, "cell": at, "taken": goods, "lost": lost}))
        }
        "let_off" => {
            let goods = confiscate(world);
            if let Some(r) = world.resource_mut::<Law>().regions.get_mut(&region) {
                r.let_off = true;
            }
            settle(world, &region, "let off", 0, 0);
            world.resource_mut::<Law>().note(format!(
                "let off in {region} ({owed} chits forgiven){}",
                taken_words(&goods)
            ));
            Ok(json!({"ok": true, "forgiven": owed, "taken": goods}))
        }
        "resist" => {
            let hours = game_hours(world);
            let me = player(world);
            let guard = world.resource::<Law>().stop.as_ref().map(|s| s.guard);
            {
                let mut law = world.resource_mut::<Law>();
                let r = law.regions.entry(region.clone()).or_default();
                r.bounty += FLED;
                r.charges.push(Charge {
                    crime: "fled".into(),
                    chits: FLED,
                    hours,
                    ..Default::default()
                });
                law.stop = None;
                let total = law.bounty(&region);
                law.note(format!(
                    "ran from the watch: {FLED} chits more, {total} owed in {region}"
                ));
            }
            if let Some(mut m) = world.get_resource_mut::<Messages<engine_world::StoryEvent>>() {
                m.write(engine_world::StoryEvent {
                    kind: "resisted".into(),
                    actor: me,
                    target: guard,
                    item: "fled".into(),
                    place: region.clone(),
                    amount: FLED as f64,
                });
            }
            if let Some(me) = me {
                wanted(world, me);
            }
            Ok(json!({"ok": true}))
        }
        other => Err(format!(
            "story.law: act pay, jail, let_off or resist (not '{other}')"
        )),
    }
}

/// "a day", "3 days".
pub fn days_words(days: u64) -> String {
    match days {
        1 => "a day".to_string(),
        n => format!("{n} days"),
    }
}

fn taken_words(goods: &str) -> String {
    if goods.is_empty() {
        String::new()
    } else {
        format!("; taken back: {goods}")
    }
}

/// The region's lockup: a place of kind "cell" in the region, else one of kind "lockup", else
/// another region's cell (Halfbell's on the Bell Road holds the Valley's thieves too): its
/// title and where the player's feet go (the middle of its room's floor, when the game built
/// a room of that id).
pub fn lockup(world: &mut World, region: &str) -> Option<(String, DVec3)> {
    let sw = world.get_resource::<StoryWorld>().cloned()?;
    let pick = sw
        .places
        .iter()
        .filter(|p| p.region == region || region.is_empty())
        .find(|p| p.kind == "cell")
        .or_else(|| {
            sw.places
                .iter()
                .filter(|p| p.region == region)
                .find(|p| p.kind == "lockup")
        })
        // A region with no lockup of its own sends them to another's cell.
        .or_else(|| sw.places.iter().find(|p| p.kind == "cell"))?
        .clone();
    let feet = crate::quest_world::place_center(world, &pick)?;
    Some((pick.title(), feet))
}

/// What a conversation asks of the law (`story_info("law", what)`).
pub fn info(world: &mut World, what: &str, owner: Option<Entity>) -> Json {
    world.get_resource_or_insert_with(Law::default);
    let region = current_region(world);
    let owed = world.resource::<Law>().bounty(&region);
    match what {
        "bounty" => json!(owed),
        "region" => json!(region),
        "crime" => {
            let law = world.resource::<Law>();
            json!(law.stop.as_ref().map_or_else(
                || {
                    law.regions
                        .get(&region)
                        .map_or("", |r| r.worst())
                        .to_string()
                },
                |s| s.crime.clone()
            ))
        }
        "stolen" => json!(stolen_goods(world).iter().map(|g| g.2).sum::<u64>()),
        "goods" => json!(
            stolen_goods(world)
                .iter()
                .map(|g| g.1.clone())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        "days" => json!(jail_days(owed)),
        "time" => json!(days_words(jail_days(owed))),
        "can_pay" => json!(chits(world).is_none_or(|c| c >= owed)),
        "can_let_off" => json!(
            owed <= LET_OFF_MAX
                && !world
                    .resource::<Law>()
                    .regions
                    .get(&region)
                    .is_some_and(|r| r.let_off)
        ),
        "lockup" => json!(lockup(world, &region).map(|l| l.0).unwrap_or_default()),
        "stopped" => json!(world.resource::<Law>().stop.is_some()),
        // Whether the speaker keeps the watch: a guard's or watchman's group (NPC AI's
        // Resident, read through the registry), or a "watch" / "guard" talk tag.
        "watch" => json!(owner.is_some_and(|e| is_watch(world, e))),
        _ => Json::Null,
    }
}

/// Whether `e` keeps the watch (NPC AI's `law::is_guard`, by its registered `Resident`).
pub fn is_watch(world: &World, e: Entity) -> bool {
    let watchy = |g: &str| g.contains("guard") || g.contains("watch");
    if world
        .get::<crate::quest_world::Talk>(e)
        .is_some_and(|t| t.tags.iter().any(|t| watchy(t)))
    {
        return true;
    }
    let Some(get) = world
        .get_resource::<engine_core::registry::TypeRegistry>()
        .and_then(|r| r.component("Resident").map(|c| c.get))
    else {
        return false;
    };
    let Some(r) = get(world, e) else {
        return false;
    };
    r["groups"]
        .as_array()
        .is_some_and(|gs| gs.iter().filter_map(Json::as_str).any(watchy))
        || r["schedule"]["blocks"]
            .as_array()
            .is_some_and(|bs| bs.iter().any(|b| b["activity"] == json!("guard")))
}

/// The ledger as JSON (story.law {}, the Story tab).
pub fn describe(world: &mut World) -> Json {
    world.get_resource_or_insert_with(Law::default);
    let region = current_region(world);
    let law = world.resource::<Law>().clone();
    json!({
        "regions": law.regions,
        "here": region,
        "stop": law.stop.as_ref().map(|s| json!({
            "guard": s.guard_name, "region": s.region, "crime": s.crime, "talk": s.talk,
        })),
        "notes": law.notes,
        "fines": {"trespass": TRESPASS, "theft": THEFT, "assault": ASSAULT, "fled": FLED,
                  "chits_a_day": CHITS_A_DAY, "most_days": MOST_DAYS, "let_off_max": LET_OFF_MAX},
    })
}

/// The console's `bounty`: each region's bounty and charges.
pub fn console(world: &mut World, args: &[&str]) -> Result<String, String> {
    world.get_resource_or_insert_with(Law::default);
    if let [region @ .., n] = args
        && let Ok(n) = n.parse::<u64>()
    {
        let region = if region.is_empty() {
            current_region(world)
        } else {
            region.join(" ")
        };
        let hours = game_hours(world);
        let mut law = world.resource_mut::<Law>();
        let r = law.regions.entry(region.clone()).or_default();
        r.bounty = n;
        if r.charges.is_empty() && n > 0 {
            r.charges.push(Charge {
                crime: "trespass".into(),
                chits: n,
                hours,
                ..Default::default()
            });
        }
        law.version += 1;
        return Ok(format!("{region}: {n} chits owed"));
    }
    let law = world.resource::<Law>().clone();
    if law
        .regions
        .values()
        .all(|r| r.bounty == 0 && r.history.is_empty())
    {
        return Ok("no bounties".into());
    }
    let mut out = Vec::new();
    for (name, r) in &law.regions {
        out.push(format!("{name}: {} chits owed", r.bounty));
        for c in &r.charges {
            out.push(format!(
                "  {} {} chits{}{}",
                c.crime,
                c.chits,
                if c.goods.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", c.goods)
                },
                if c.witness.is_empty() {
                    String::new()
                } else {
                    format!(", seen by {}", c.witness)
                }
            ));
        }
        for s in &r.history {
            out.push(format!(
                "  settled: {} ({} chits{})",
                s.how,
                s.chits,
                if s.days > 0 {
                    format!(", {} days", s.days)
                } else {
                    String::new()
                }
            ));
        }
    }
    Ok(out.join("\n"))
}

/// After a load: the events before it belong to the world that was left; no hue is up.
pub fn after_load(world: &mut World) {
    let cursor = world
        .get_resource::<Messages<engine_world::StoryEvent>>()
        .map(Messages::get_cursor_current);
    let mut law = world.get_resource_or_insert_with(Law::default);
    if let Some(c) = cursor {
        law.cursor = c;
    }
    law.stop = None;
    law.taken.clear();
    for r in law.regions.values_mut() {
        r.open.clear();
    }
    law.version += 1;
}

pub fn register(app: &mut App) {
    app.init_resource::<Law>();
    app.register_api(
        "story.law",
        "The law's ledger: each region's bounty, its charges and how it was settled, the \
         watchman's stop going on, notes. {act: \"pay\" | \"jail\" | \"let_off\" | \"resist\"} \
         does what the watchman's conversation does (pay the bounty, the lockup, let off, run).",
        r#"{"act": "pay"}"#,
        |world, args| match args.get("act").and_then(Json::as_str) {
            Some(what) => act(world, what),
            None => Ok(describe(world)),
        },
    );
}
