//! The fence: selling what was stolen, and giving it back for a reward (Round 46, research §51).
//!
//! The RPG's trade already lets a merchant flagged `fence` buy stolen goods; who is a fence, how
//! the player finds one and what a fence will touch is the story's (`dialogue/shared/fence.yarn`):
//!
//! * **Knowing you.** A fence denies it to a stranger. One of the trade (a thief's skill), or a
//!   word that passes a check, and she knows them (`<<fence_known>>`); a failed approach makes
//!   her wary for [`WARY_H`] (`<<fence_wary>>`), as Kingdom Come's millers and Oblivion's guild
//!   fences open only to those vouched for.
//! * **Hot goods.** A theft is hot in its own region while word of it would still be about (round
//!   44's fade: [`super::fade_days`]), counted from when it was lifted ([`Lifted`], saved, from the
//!   RPG's `crime` events) or while a theft charged there still names it. Selling a recognisable
//!   thing near where it was taken, soon after, is how Kingdom Come's thieves get caught. The
//!   fence won't have hot goods in the house until she trusts them ([`TRUSTED`] chits' worth of
//!   stolen goods fenced); then she sits on them till they're forgotten, as fences did.
//! * **Her trade.** `<<fence_open>>` makes the speaker the RPG's fence (`Merchant.fence`, through
//!   `entity.set`) for one `<<trade>>`, and `<<fence_close>>` puts it back and counts the stolen
//!   goods gone from the pack toward her trust. A talk that ends mid-trade closes it too. Her
//!   purse and prices stay the RPG's.
//! * **Giving it back.** Jonathan Wild's London trade, before the 1718 Act made it a felony: the
//!   goods "found" and returned to their owner for a reward. `<<return_goods "reward">>` hands
//!   the speaker back what was stolen from them (`rpg.confiscate` {owner}) and takes a quarter of
//!   its worth ([`REWARD_SHARE`]); `<<return_goods>>` takes nothing. Either way a theft still
//!   charged for those goods drops their part. Not offered to an owner who saw it done.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use engine_core::registry::{call_api, find_by_name};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use super::{Law, THEFT, fade_days, has_api, name_of, region_of, stolen_goods};
use crate::quest_world::{game_hours, player, pos_of};

/// Chits' worth of stolen goods fenced before she takes hot goods too.
pub const TRUSTED: u64 = 60;
/// Hours a fence won't hear the trade spoken of again after a failed approach.
pub const WARY_H: f64 = 24.0;
/// The reward for goods given back: their worth over this.
pub const REWARD_SHARE: u64 = 4;

/// What a fence makes of the player. Saved.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fence {
    /// She knows them as one of the trade.
    pub known: bool,
    /// Chits' worth of stolen goods they have fenced with her.
    pub worth: u64,
    /// Game hours until which she won't hear of it (a failed approach).
    pub wary_until: f64,
}

impl Fence {
    pub fn trusted(&self) -> bool {
        self.worth >= TRUSTED
    }
}

/// A theft by the player: what, whose, where and when. Saved, until word of it has faded.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lifted {
    /// The item record.
    pub item: String,
    pub name: String,
    pub owner: String,
    pub region: String,
    /// Game hours.
    pub hours: f64,
    /// Worth of one, chits.
    pub worth: u64,
}

/// A fence's trade open now: who, and the stolen goods carried when it opened.
#[derive(Clone, Debug, PartialEq)]
pub struct Fencing {
    pub fence: Entity,
    pub name: String,
    /// (item, owner) -> (count, worth of the stack).
    pub before: BTreeMap<(String, String), (u64, u64)>,
}

/// The fences, by name (saved with the law).
pub type Fences = BTreeMap<String, Fence>;

/// The RPG's `crime` event for a theft: remember it lifted here and now (its goods are in the
/// pack by now; a theft that left nothing there, a hand felt in a pocket, is not kept).
pub(super) fn lifted(world: &mut World, item: &str, n: u32, me: Entity) {
    let carried = stolen_goods(world);
    let Some((_, name, count, value, owner)) = carried.iter().find(|c| c.0 == item).cloned() else {
        return;
    };
    let at = pos_of(world, me);
    let region = region_of(world, "", at);
    let hours = game_hours(world);
    let each = value / count.max(1);
    let mut law = world.resource_mut::<Law>();
    for _ in 0..n.max(1) {
        law.lifted.push(Lifted {
            item: item.to_string(),
            name: name.clone(),
            owner: owner.clone(),
            region: region.clone(),
            hours,
            worth: each,
        });
    }
    law.version += 1;
}

/// Each frame: closes a fence's trade whose talk is over, and forgets thefts long cold.
pub(super) fn step(world: &mut World) {
    let open = world.resource::<Law>().fencing.clone();
    if let Some(f) = open {
        let talking = world
            .get_resource::<crate::story::StoryRuns>()
            .is_some_and(|r| r.runs.iter().any(|x| !x.done && x.owner == f.name));
        if !talking {
            close(world);
        }
    }
    let now = game_hours(world);
    let mut law = world.resource_mut::<Law>();
    let before = law.lifted.len();
    law.lifted
        .retain(|l| now - l.hours < fade_days("theft", l.worth) * 24.0);
    if law.lifted.len() != before {
        law.version += 1;
    }
}

/// The region a fence keeps house in: where she stands, else where the player is.
fn fence_region(world: &mut World, fence: Option<Entity>) -> String {
    let at = fence
        .and_then(|e| pos_of(world, e))
        .or_else(|| player(world).and_then(|p| pos_of(world, p)));
    region_of(world, "", at)
}

/// The stolen goods carried that are hot in `region`: (name, days until word of them fades).
pub fn hot(world: &mut World, region: &str) -> Vec<(String, u64)> {
    let carried = stolen_goods(world);
    let now = game_hours(world);
    let law = world.resource::<Law>();
    let mut out: Vec<(String, u64)> = Vec::new();
    let mut add = |name: &str, left_h: f64| {
        let days = (left_h / 24.0).ceil().max(1.0) as u64;
        match out.iter_mut().find(|o| o.0 == name) {
            Some(o) => o.1 = o.1.max(days),
            None => out.push((name.to_string(), days)),
        }
    };
    for (item, name, _, _, _) in &carried {
        for l in law
            .lifted
            .iter()
            .filter(|l| &l.item == item && l.region == region)
        {
            let left = fade_days("theft", l.worth) * 24.0 - (now - l.hours);
            if left > 0.0 {
                add(name, left);
            }
        }
        // A theft still charged in the region that names them (one lifted before the law kept
        // count, or seen done and owed).
        if let Some(r) = law.regions.get(region) {
            for c in r
                .charges
                .iter()
                .filter(|c| c.crime == "theft" && c.goods.contains(name.as_str()))
            {
                let since = c.hours.max(r.last_seen);
                let left = fade_days("theft", c.chits) * 24.0 - (now - since);
                add(name, left.max(24.0));
            }
        }
    }
    out
}

/// Whether `owner` (an item's `stolen_from`) is `e`: their name, their resident id
/// ("npc.bertil") or one of their households ("household.tavern").
pub fn belongs_to(world: &World, e: Entity, owner: &str) -> bool {
    if owner.is_empty() {
        return false;
    }
    if name_of(world, e) == owner {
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
    r["id"] == json!(owner)
        || r["groups"]
            .as_array()
            .is_some_and(|gs| gs.iter().any(|g| g == &json!(owner)))
}

/// The stolen goods carried that are `owner`'s, unless they saw them taken (a theft still
/// charged that they witnessed): (item, name, count, worth, stolen_from).
pub fn returnable(world: &mut World, owner: Entity) -> Vec<(String, String, u64, u64, String)> {
    let who = name_of(world, owner);
    let goods: Vec<_> = stolen_goods(world)
        .into_iter()
        .filter(|g| belongs_to(world, owner, &g.4))
        .collect();
    let law = world.resource::<Law>();
    goods
        .into_iter()
        .filter(|g| {
            !law.regions.values().any(|r| {
                r.charges
                    .iter()
                    .any(|c| c.crime == "theft" && c.witness == who && c.goods.contains(&g.1))
            })
        })
        .collect()
}

fn words(goods: &[(String, String, u64, u64, String)]) -> String {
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

/// What a conversation asks about the fence (`story_info("law", owner, ...)`).
pub(super) fn info(world: &mut World, what: &str, owner: Option<Entity>) -> Json {
    let name = owner.map(|e| name_of(world, e)).unwrap_or_default();
    let fence = world
        .resource::<Law>()
        .fences
        .get(&name)
        .cloned()
        .unwrap_or_default();
    match what {
        "fence_known" => json!(fence.known),
        "fence_trusted" => json!(fence.trusted() || guild_trusted(world)),
        "fence_wary" => json!(fence.wary_until > game_hours(world)),
        "fence_worth" => json!(fence.worth),
        "hot" | "hot_days" => {
            let region = fence_region(world, owner);
            let hot = hot(world, &region);
            if what == "hot" {
                json!(
                    hot.iter()
                        .map(|h| h.0.clone())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            } else {
                json!(hot.iter().map(|h| h.1).max().unwrap_or(0))
            }
        }
        "has_stolen" => json!(!stolen_goods(world).is_empty()),
        "returnable" => json!(
            owner
                .map(|o| words(&returnable(world, o)))
                .unwrap_or_default()
        ),
        "return_reward" => json!(
            owner
                .map(|o| reward_for(&returnable(world, o)))
                .unwrap_or(0)
        ),
        _ => Json::Null,
    }
}

fn reward_for(goods: &[(String, String, u64, u64, String)]) -> u64 {
    let worth: u64 = goods.iter().map(|g| g.3).sum();
    if worth == 0 {
        0
    } else {
        (worth / REWARD_SHARE).max(1)
    }
}

/// `story.law {act: "fence_known" | "fence_wary" | "fence_open" | "fence_close" |
/// "return_goods", fence (the speaker's name), reward}`.
pub(super) fn act(world: &mut World, what: &str, args: &Json) -> Result<Json, String> {
    let name = args
        .get("fence")
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_string();
    if what == "fence_close" {
        return Ok(close(world));
    }
    if name.is_empty() {
        return Ok(json!({"ok": false, "why": "Nobody to deal with."}));
    }
    let e = find_by_name(world, &name)?;
    match what {
        "fence_known" => {
            let mut law = world.resource_mut::<Law>();
            let f = law.fences.entry(name.clone()).or_default();
            if !f.known {
                f.known = true;
                law.note(format!(
                    "{name} knows them now as one of the trade (a fence)"
                ));
            }
            Ok(json!({"ok": true}))
        }
        "fence_wary" => {
            let until = game_hours(world) + WARY_H;
            let mut law = world.resource_mut::<Law>();
            law.fences.entry(name.clone()).or_default().wary_until = until;
            law.note(format!(
                "{name} wouldn't hear of the trade: wary of them for a day"
            ));
            Ok(json!({"ok": true}))
        }
        "fence_open" => Ok(open(world, e, &name)),
        "return_goods" => Ok(give_back(world, e, &name, args["reward"] == json!(true))),
        other => Err(format!("story.law: no act {other}")),
    }
}

/// Makes `e` the RPG's fence for one trade.
fn open(world: &mut World, e: Entity, name: &str) -> Json {
    if world.resource::<Law>().fencing.is_some() {
        close(world);
    }
    let region = fence_region(world, Some(e));
    let trusted = world
        .resource::<Law>()
        .fences
        .get(name)
        .is_some_and(Fence::trusted)
        || guild_trusted(world);
    let hot = hot(world, &region);
    if !hot.is_empty() && !trusted {
        let goods = hot
            .iter()
            .map(|h| h.0.clone())
            .collect::<Vec<_>>()
            .join(", ");
        world
            .resource_mut::<Law>()
            .note(format!("{name} won't touch {goods}: hot in {region}"));
        return json!({"ok": false, "why": format!("{goods} is hot in {region}."), "hot": goods});
    }
    let mut before = BTreeMap::new();
    for (item, _, count, worth, owner) in stolen_goods(world) {
        let slot = before.entry((item, owner)).or_insert((0, 0));
        slot.0 += count;
        slot.1 += worth;
    }
    let set = if has_api(world, "entity.set") {
        call_api(
            world,
            "entity.set",
            json!({"entity": {"id": e.to_bits()}, "components": {"Merchant": {"fence": true}}}),
        )
        .is_ok()
    } else {
        false
    };
    world.resource_mut::<Law>().fencing = Some(Fencing {
        fence: e,
        name: name.to_string(),
        before,
    });
    json!({"ok": true, "fence": set, "hot": hot.iter().map(|h| h.0.clone()).collect::<Vec<_>>()})
}

/// Ends the fence's trade: she is an honest trader again, and what stolen goods left the pack
/// count toward her trust.
fn close(world: &mut World) -> Json {
    let Some(f) = world.resource_mut::<Law>().fencing.take() else {
        return json!({"ok": true, "fenced": 0});
    };
    if world.get_entity(f.fence).is_ok() && has_api(world, "entity.set") {
        let _ = call_api(
            world,
            "entity.set",
            json!({"entity": {"id": f.fence.to_bits()}, "components": {"Merchant": {"fence": false}}}),
        );
    }
    let mut after: BTreeMap<(String, String), u64> = BTreeMap::new();
    for (item, _, count, _, owner) in stolen_goods(world) {
        *after.entry((item, owner)).or_default() += count;
    }
    let mut fenced = 0;
    for (key, (count, worth)) in &f.before {
        let left = after.get(key).copied().unwrap_or(0).min(*count);
        fenced += worth / count.max(&1) * (count - left);
    }
    let mut law = world.resource_mut::<Law>();
    let fence = law.fences.entry(f.name.clone()).or_default();
    let was = fence.trusted();
    fence.worth += fenced;
    let now_trusted = fence.trusted();
    if fenced > 0 {
        law.note(format!(
            "fenced {fenced} chits' worth of stolen goods with {}{}",
            f.name,
            if now_trusted && !was {
                ": she trusts them now, hot goods and all"
            } else {
                ""
            }
        ));
    }
    json!({"ok": true, "fenced": fenced, "trusted": now_trusted, "newly_trusted": now_trusted && !was})
}

/// The thieves' guild the RPG keeps ranks of (the Tangle, `assets/records/rpg/factions.json`),
/// and the rank (1 the first) from which a fence takes hot goods from one of its own: the
/// Tangle's Thread, a rank above an Outside Hand (Oblivion's fences serve the guild by rank).
pub const GUILD: &str = "thieves_guild";
pub const GUILD_TRUSTED_RANK: i64 = 2;

/// The player's rank in the thieves' guild (the RPG's `rank_thieves_guild` fact; 0 not a
/// member).
pub fn guild_rank(world: &World) -> i64 {
    world
        .get_resource::<crate::story::StoryFacts>()
        .and_then(|f| f.get(&format!("rank_{GUILD}")).and_then(Json::as_f64))
        .map_or(0, |r| r as i64)
}

/// A fence trusts one of the guild's who has risen far enough in it.
fn guild_trusted(world: &World) -> bool {
    guild_rank(world) >= GUILD_TRUSTED_RANK
}

/// Gives `owner` back what was stolen from them; a reward if asked.
fn give_back(world: &mut World, owner: Entity, name: &str, reward: bool) -> Json {
    let goods = returnable(world, owner);
    if goods.is_empty() {
        return json!({"ok": false, "why": "Nothing of theirs to give back."});
    }
    let pay = if reward { reward_for(&goods) } else { 0 };
    if has_api(world, "rpg.confiscate") {
        let mut owners: Vec<&String> = goods.iter().map(|g| &g.4).collect();
        owners.dedup();
        for o in owners {
            let _ = call_api(world, "rpg.confiscate", json!({"owner": o}));
        }
    } else if has_api(world, "rpg.take") {
        for (item, _, count, _, _) in &goods {
            let _ = call_api(world, "rpg.take", json!({"item": item, "count": count}));
        }
    }
    if pay > 0 && has_api(world, "rpg.give") {
        let _ = call_api(world, "rpg.give", json!({"item": "chit", "count": pay}));
    }
    let what = words(&goods);
    // The theft still charged for them drops what they were worth.
    let mut dropped = 0;
    let items: Vec<String> = goods.iter().map(|g| g.0.clone()).collect();
    {
        let mut law = world.resource_mut::<Law>();
        for (_, n, _, worth, _) in &goods {
            for r in law.regions.values_mut() {
                if let Some(c) = r
                    .charges
                    .iter_mut()
                    .find(|c| c.crime == "theft" && c.goods.contains(n.as_str()) && c.chits > THEFT)
                {
                    let cut = (worth / 2).min(c.chits - THEFT);
                    c.chits -= cut;
                    r.bounty = r.bounty.saturating_sub(cut);
                    dropped += cut;
                }
            }
        }
        law.lifted.retain(|l| !items.contains(&l.item));
        law.note(format!(
            "gave {what} back to {name}{}{}",
            if pay > 0 {
                format!(" for a reward of {pay} chits")
            } else {
                ", asking nothing".into()
            },
            if dropped > 0 {
                format!("; the theft owed drops {dropped} chits")
            } else {
                String::new()
            }
        ));
    }
    // Asking nothing is a good deed the owner knows of (the RPG's reputation, Round 48).
    let deed = pay == 0
        && has_api(world, "rpg.deed")
        && call_api(
            world,
            "rpg.deed",
            json!({"kind": "gift", "to": name, "known_by": 1,
                   "text": format!("Gave {what} back to {name}, asking nothing")}),
        )
        .is_ok();
    json!({"ok": true, "goods": what, "reward": pay, "dropped": dropped, "deed": deed})
}
