//! Fish days (Round 61, research §66). A fish meant more in a medieval valley than food: whose
//! water it came out of, which day it was sold on, and how long ago it was caught. The RPG
//! lands fish (`fish_caught`, item and kg); this is what the Valley makes of them:
//!
//! * **Whose water.** Each water in the places file is `several` (a lord's: the reeve's lake,
//!   fished by leave; a line cast there without it is taking the reeve's fish, and the keeper
//!   who sees it wants the fish back, or the reeve amerces it) or `common` (the river below the
//!   tavern: anyone, for the pot). Leave is bought of the lord for a week.
//! * **Fish days.** On the Valley's fish days (the merchants' calendar's market day, and the
//!   rest day when the butcher is shut: STAND-IN, the world's own fasts are the story's) the
//!   tavern's table wants fish and pays double; on other days it takes one, for the pot.
//! * **Fresh.** A catch keeps a day ([`FishDefs::keeps_h`]); after that the buyer smells it
//!   and won't have it (the Liber Albus sent rotten fish out of the city).
//! * **The stick of eels.** The fisherman owes the reeve a stick of 25 eels for the water by
//!   the rest day (Domesday's eel rents); short of it, they are amerced. The player can bring
//!   eels (they bite at night) to make it up.
//! * **The kiddle.** A weir of stakes staked across the common water takes every fish that
//!   comes down (Magna Carta cl. 33 had them all pulled out); the pot-fishers catch nothing.
//!   Found, the player can tell the reeve (pulled out, the builder amerced), pull it out
//!   themselves, or take a share. Its builder pulls it out once the stick is made up.
//!
//! The places files' `fish`: the fish `days` (weekday names), how long a catch `keeps_h`, the
//! `fine` a fish taken from a lord's water costs, the `waters`, the `buyers` (who, their prices
//! by item, what a fish day multiplies them by, how many they want), the `rents` and the
//! `kiddles`. The lines are in `fish.yarn` (STAND-IN). Facts: `fish_caught_any`,
//! `fish_taken` (the water), `fish_given_back`, `fish_amerced`, `fish_leave_<water>`,
//! `fish_sold`, `fish_sold_on_fish_day`, `fish_stale_refused`, `fish_rent_paid`,
//! `fish_rent_short`, `kiddle_found`, `kiddle_told`, `kiddle_pulled`, `kiddle_share`. Save key
//! "fish".

use std::collections::HashMap;

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::StoryEvent;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::case::{PLAYER, flat, has_api, hour_words, name_of, place_at, real_now, set_fact};
use crate::fair::{alive, day_of, give, hour_of, near, pay, where_is};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const FISH_FILE: &str = "dialogue/shared/fish";
/// Barks are this far apart (real seconds).
pub const SAY_S: f64 = 2.6;
/// A keeper sees a line cast in their water this near (metres).
pub const SEE_M: f64 = 30.0;
/// The kiddle is found this near.
pub const FIND_M: f64 = 6.0;
/// A water reaches this far past its place's ring when no `reach` is given.
pub const REACH_M: f64 = 30.0;
/// Leave to fish a lord's water holds this many days.
pub const LEAVE_DAYS: f64 = 7.0;
/// A pot-fisher grumbles about the empty river at most this often (game hours).
pub const GRUMBLE_H: f64 = 6.0;
/// The merchants' calendar's week (calendar.json), for a world without the RPG's `rpg.date`.
pub const WEEKDAYS: [&str; 7] = [
    "Clayday",
    "Copperday",
    "Silverday",
    "Goldday",
    "Glassday",
    "Market day",
    "Rest day",
];
const KEEP: usize = 24;

// ------------------------------------------------------------------------- the places files

/// A water: its place, `several` (a lord's, fished by leave) or `common`, its words, its lord
/// and keeper (who watches it), what leave costs, and how far it reaches past its place's ring.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WaterDef {
    pub place: String,
    pub kind: String,
    pub words: String,
    pub lord: String,
    pub keeper: String,
    pub leave_fee: u64,
    pub reach: f64,
}

/// Who buys fish: their prices by item (chits a fish), what a fish day multiplies them by, and
/// how many they take on a fish day (one on any other).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BuyerDef {
    pub who: String,
    pub words: String,
    pub prices: HashMap<String, u64>,
    pub fish_day: f64,
    pub wants: u32,
}

/// A fish rent: who owes it to whom, in what (an item and how many), how many they have at the
/// start, and when it is due (a weekday and an hour).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RentDef {
    pub payer: String,
    pub lord: String,
    pub item: String,
    pub count: u32,
    pub has: u32,
    pub words: String,
    pub due_day: String,
    pub due_hour: f64,
}

/// A kiddle: where it stands, who staked it, across which water, and who grumbles about it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KiddleDef {
    pub place: String,
    pub builder: String,
    pub words: String,
    pub water: String,
    pub grumblers: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FishDefs {
    pub days: Vec<String>,
    pub keeps_h: f64,
    pub fine: u64,
    pub waters: Vec<WaterDef>,
    pub buyers: Vec<BuyerDef>,
    pub rents: Vec<RentDef>,
    pub kiddles: Vec<KiddleDef>,
}

impl FishDefs {
    pub fn is_empty(&self) -> bool {
        self.waters.is_empty() && self.buyers.is_empty()
    }

    pub fn extend(&mut self, o: FishDefs) {
        if !o.days.is_empty() {
            self.days = o.days;
        }
        if o.keeps_h > 0.0 {
            self.keeps_h = o.keeps_h;
        }
        if o.fine > 0 {
            self.fine = o.fine;
        }
        self.waters.extend(o.waters);
        self.buyers.extend(o.buyers);
        self.rents.extend(o.rents);
        self.kiddles.extend(o.kiddles);
    }

    pub fn water(&self, place: &str) -> Option<&WaterDef> {
        self.waters.iter().find(|w| w.place == place)
    }

    pub fn buyer(&self, who: &str) -> Option<&BuyerDef> {
        self.buyers.iter().find(|b| b.who == who)
    }

    /// How long a catch keeps (game hours).
    pub fn keeps(&self) -> f64 {
        if self.keeps_h > 0.0 {
            self.keeps_h
        } else {
            24.0
        }
    }
}

fn defs(world: &World) -> FishDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.fish.clone())
        .unwrap_or_default()
}

// ------------------------------------------------------------------------------ the state

/// A fish the player landed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Catch {
    pub id: u32,
    pub item: String,
    pub kg: f64,
    /// When (game hours).
    pub h: f64,
    /// The water's place ("" none of the places file's), and its kind then: several, common.
    pub water: String,
    pub kind: String,
    /// Fished by leave.
    pub leave: bool,
    /// Who saw it taken from a lord's water without leave.
    pub seen_by: String,
    /// Sold: to whom, for how much.
    pub sold_to: String,
    pub price: u64,
    /// Given: to whom (the stick of eels), or back to the water's keeper.
    pub given_to: String,
}

impl Catch {
    pub fn open(&self) -> bool {
        self.sold_to.is_empty() && self.given_to.is_empty()
    }
}

/// Leave to fish a lord's water, till when.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Leave {
    pub water: String,
    pub until_h: f64,
}

/// A fish rent as it stands.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rent {
    pub payer: String,
    pub has: u32,
    pub due_h: f64,
    /// How many the player brought.
    pub given: u32,
    pub paid: bool,
    pub short: bool,
}

/// A kiddle as it stands: standing, found by the player, and how it came out (told, pulled,
/// builder) or what the player took instead (share).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kiddle {
    pub place: String,
    pub standing: bool,
    pub found: bool,
    pub how: String,
}

/// A bark to be said.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Say {
    pub owner: String,
    pub node: String,
}

#[derive(Resource, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Fish {
    pub catches: Vec<Catch>,
    pub leaves: Vec<Leave>,
    pub rents: Vec<Rent>,
    pub kiddles: Vec<Kiddle>,
    /// What is owed to a lord for fish taken, unpaid.
    pub owed: u64,
    /// The last refusal at a buyer's: stale, none, enough.
    pub refused: String,
    /// The catch the talk is about (the last one taken, or sold).
    pub last: u32,
    pub next_id: u32,
    pub notes: Vec<String>,
    /// The last grumble about the kiddle (game hours), if any yet.
    pub grumbled_h: Option<f64>,
    /// The last sale: how many fish, for how many chits.
    pub sold_n: u32,
    pub sold_chits: u64,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    #[serde(skip)]
    pub cursor: MessageCursor<StoryEvent>,
    /// No rents fall due, no grumbles (the editor's shots move the clock).
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Clone for Fish {
    fn clone(&self) -> Self {
        Fish {
            catches: self.catches.clone(),
            leaves: self.leaves.clone(),
            rents: self.rents.clone(),
            kiddles: self.kiddles.clone(),
            owed: self.owed,
            refused: self.refused.clone(),
            last: self.last,
            next_id: self.next_id,
            notes: self.notes.clone(),
            grumbled_h: self.grumbled_h,
            sold_n: self.sold_n,
            sold_chits: self.sold_chits,
            queue: self.queue.clone(),
            next_say: self.next_say,
            cursor: MessageCursor::default(),
            quiet: self.quiet,
            version: self.version,
        }
    }
}

impl Fish {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    pub fn catch(&self, id: u32) -> Option<&Catch> {
        self.catches.iter().find(|c| c.id == id)
    }
}

// ----------------------------------------------------------------------------- the helpers

fn quest_event(world: &mut World, kind: &str, actor: &str, data: Json) {
    let now = game_hours(world);
    crate::quest_world::push_event(
        world,
        crate::quest_world::StoryEvent {
            kind: kind.into(),
            actor: actor.into(),
            target: PLAYER.into(),
            data,
            at: now,
            ..Default::default()
        },
    );
}

fn queue(world: &mut World, owner: &str, node: &str) {
    if owner.is_empty() {
        return;
    }
    let real = real_now(world);
    let mut f = world.resource_mut::<Fish>();
    f.queue.push(Say {
        owner: owner.into(),
        node: node.into(),
    });
    f.next_say = f.next_say.max(real);
    f.version += 1;
}

fn say_step(world: &mut World) {
    let real = real_now(world);
    let next = {
        let f = world.resource::<Fish>();
        if f.queue.is_empty() || real < f.next_say {
            return;
        }
        f.queue[0].clone()
    };
    {
        let mut f = world.resource_mut::<Fish>();
        f.queue.remove(0);
        f.next_say = real + SAY_S;
        f.version += 1;
    }
    if has_api(world, "story.bark") && alive(world, &next.owner) {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": FISH_FILE, "node": next.node, "owner": next.owner}),
        );
    }
}

/// A fish's words: its item id in words ("brown trout").
pub fn fish_words(item: &str) -> String {
    item.trim_start_matches("item.").replace('_', " ")
}

/// A catch in words with its article: "a brown trout", "an eel".
pub fn a_fish(item: &str) -> String {
    let w = fish_words(item);
    let an = w.starts_with(['a', 'e', 'i', 'o', 'u']);
    format!("{} {w}", if an { "an" } else { "a" })
}

/// Today's weekday name, from the RPG's calendar (else the game's day count).
pub fn weekday(world: &mut World) -> String {
    if has_api(world, "rpg.date")
        && let Ok(d) = call_api(world, "rpg.date", json!({}))
        && let Some(w) = d["weekday"].as_str()
        && !w.is_empty()
    {
        return w.to_string();
    }
    let day = day_of(game_hours(world)).rem_euclid(7) as usize;
    WEEKDAYS[day].to_string()
}

/// Whether today is a fish day.
pub fn fish_day(world: &mut World) -> bool {
    let d = defs(world);
    let today = weekday(world);
    d.days.contains(&today)
}

/// The next `day` (a weekday name) at `hour`, from `now` on (game hours).
fn next_weekday(now: f64, day: &str, hour: f64) -> f64 {
    let Some(wd) = WEEKDAYS.iter().position(|w| *w == day) else {
        return now + 24.0 * 7.0;
    };
    let today = day_of(now);
    for k in 0..8 {
        let d = today + k;
        if d.rem_euclid(7) as usize == wd {
            let t = d as f64 * 24.0 + hour;
            if t > now {
                return t;
            }
        }
    }
    now + 24.0 * 7.0
}

/// The water at `p`: the nearest whose place's ring (and reach) holds it.
fn water_at(world: &mut World, p: DVec3) -> Option<WaterDef> {
    let d = defs(world);
    let mut best: Option<(f64, WaterDef)> = None;
    for w in d.waters {
        let Some(at) = place_at(world, &w.place) else {
            continue;
        };
        let ring = world
            .get_resource::<StoryWorld>()
            .and_then(|s| {
                s.places
                    .iter()
                    .find(|pl| pl.id == w.place)
                    .map(|pl| f64::from(pl.radius))
            })
            .unwrap_or(0.0);
        let reach = if w.reach > 0.0 { w.reach } else { REACH_M };
        let dist = flat(p, at);
        if dist <= ring + reach && best.as_ref().is_none_or(|(b, _)| dist < *b) {
            best = Some((dist, w));
        }
    }
    best.map(|(_, w)| w)
}

fn has_leave(world: &World, water: &str) -> bool {
    let now = game_hours(world);
    world
        .get_resource::<Fish>()
        .is_some_and(|f| f.leaves.iter().any(|l| l.water == water && l.until_h > now))
}

/// How many of `item` the player carries: the RPG's pack, else the open catches.
fn carried(world: &mut World, item: &str) -> u32 {
    if has_api(world, "rpg.describe")
        && let Ok(sheet) = call_api(world, "rpg.describe", json!({}))
        && let Some(stacks) = sheet["belongings"]["stacks"].as_array()
    {
        return stacks
            .iter()
            .filter(|s| s["item"].as_str() == Some(item))
            .map(|s| s["count"].as_u64().unwrap_or(1) as u32)
            .sum();
    }
    world
        .resource::<Fish>()
        .catches
        .iter()
        .filter(|c| c.item == item && c.open())
        .count() as u32
}

fn take(world: &mut World, item: &str, n: u32) {
    if n > 0 && has_api(world, "rpg.take") {
        let _ = call_api(world, "rpg.take", json!({"item": item, "count": n}));
    }
}

/// The open catches the player still carries, newest first.
pub fn open_catches(world: &mut World) -> Vec<Catch> {
    let mut v: Vec<Catch> = world
        .resource::<Fish>()
        .catches
        .iter()
        .filter(|c| c.open())
        .cloned()
        .collect();
    v.reverse();
    let mut left: HashMap<String, u32> = HashMap::new();
    let mut out = Vec::new();
    for c in v {
        let n = match left.get(&c.item) {
            Some(n) => *n,
            None => carried(world, &c.item),
        };
        if n > 0 {
            left.insert(c.item.clone(), n - 1);
            out.push(c);
        } else {
            left.insert(c.item.clone(), 0);
        }
    }
    out
}

/// Whether a catch is still fresh.
fn fresh(world: &World, c: &Catch) -> bool {
    game_hours(world) - c.h <= defs(world).keeps()
}

// ---------------------------------------------------------------------------- the catches

fn caught(world: &mut World, ev: &StoryEvent) {
    let me = player(world);
    if ev.actor.is_some() && ev.actor != me {
        return;
    }
    let item = ev.item.trim_start_matches("item.").to_string();
    if item.is_empty() {
        return;
    }
    let at = me.and_then(|e| pos_of(world, e));
    let water = at.and_then(|p| water_at(world, p));
    let now = game_hours(world);
    let (place, kind) = water
        .as_ref()
        .map(|w| (w.place.clone(), w.kind.clone()))
        .unwrap_or_default();
    let leave = has_leave(world, &place);
    // A lord's water fished without leave: whoever watches it sees, if near.
    let mut seen = String::new();
    if let (Some(w), Some(p)) = (&water, at)
        && w.kind == "several"
        && !leave
    {
        for who in [w.keeper.as_str(), w.lord.as_str()] {
            if !who.is_empty() && where_is(world, who).is_some_and(|q| flat(p, q) <= SEE_M) {
                seen = who.to_string();
                break;
            }
        }
    }
    let words = water.as_ref().map(|w| w.words.clone()).unwrap_or_default();
    let id = {
        let mut f = world.resource_mut::<Fish>();
        f.next_id += 1;
        let id = f.next_id;
        f.catches.push(Catch {
            id,
            item: item.clone(),
            kg: ev.amount,
            h: now,
            water: place.clone(),
            kind: kind.clone(),
            leave,
            seen_by: seen.clone(),
            ..Default::default()
        });
        let where_words = if words.is_empty() {
            String::new()
        } else {
            format!(" in {words}")
        };
        f.note(format!(
            "landed {} of {:.1} kg{where_words}",
            a_fish(&item),
            ev.amount
        ));
        id
    };
    set_fact(world, "fish_caught_any", json!(true));
    quest_event(
        world,
        "fish_caught",
        PLAYER,
        json!({"item": item, "water": place, "kind": kind}),
    );
    if !seen.is_empty() {
        {
            let mut f = world.resource_mut::<Fish>();
            f.last = id;
            f.note(format!("{seen} saw it taken from {words} without leave"));
        }
        set_fact(world, "fish_taken", json!(place));
        quest_event(world, "fish_taken", &seen, json!({"water": place}));
        queue(world, &seen, "KeeperSees");
    }
}

/// A fish lost on the line: in water a kiddle has fished out, someone near grumbles.
fn lost(world: &mut World) {
    if world.resource::<Fish>().quiet {
        return;
    }
    let now = game_hours(world);
    if world
        .resource::<Fish>()
        .grumbled_h
        .is_some_and(|h| now - h < GRUMBLE_H)
    {
        return;
    }
    let Some(at) = player(world).and_then(|e| pos_of(world, e)) else {
        return;
    };
    let Some(w) = water_at(world, at) else {
        return;
    };
    let Some(k) = standing_on(world, &w.place) else {
        return;
    };
    let folk = near(world, at, 25.0, &[k.builder.as_str()]);
    if let Some(who) = folk.into_iter().find(|n| k.grumblers.contains(n)) {
        world.resource_mut::<Fish>().grumbled_h = Some(now);
        queue(world, &who, "RiverEmpty");
    }
}

/// The kiddle standing across a water, if any.
fn standing_on(world: &World, water: &str) -> Option<KiddleDef> {
    let d = defs(world);
    let f = world.get_resource::<Fish>()?;
    d.kiddles
        .into_iter()
        .find(|k| k.water == water && f.kiddles.iter().any(|s| s.place == k.place && s.standing))
}

/// The fish taken from a lord's water the talk is about: given back to its keeper.
pub fn give_back(world: &mut World) -> Result<String, String> {
    let c = taken_now(world).ok_or("You've given back nothing they saw you take.")?;
    if carried(world, &c.item) == 0 {
        return Err("You haven't it any more.".into());
    }
    take(world, &c.item, 1);
    {
        let mut f = world.resource_mut::<Fish>();
        if let Some(x) = f.catches.iter_mut().find(|x| x.id == c.id) {
            x.given_to = c.seen_by.clone();
        }
        f.note(format!(
            "gave the {} back to {}",
            fish_words(&c.item),
            c.seen_by
        ));
    }
    set_fact(world, "fish_given_back", json!(true));
    quest_event(
        world,
        "fish_given_back",
        &c.seen_by,
        json!({"item": c.item}),
    );
    Ok(c.seen_by)
}

/// The fish taken from a lord's water the talk is about: amerced by its lord (`fine` chits,
/// owed if the player can't pay).
pub fn amerce(world: &mut World) -> Result<u64, String> {
    let c = taken_now(world).ok_or("Nothing taken to answer for.")?;
    let d = defs(world);
    let fine = if d.fine > 0 { d.fine } else { 2 };
    let lord = d
        .water(&c.water)
        .map(|w| w.lord.clone())
        .unwrap_or_default();
    let paid = pay(world, fine, &lord).is_ok();
    {
        let mut f = world.resource_mut::<Fish>();
        if let Some(x) = f.catches.iter_mut().find(|x| x.id == c.id) {
            // Answered for: the fish stays the player's.
            x.seen_by = format!("{} (amerced)", x.seen_by);
        }
        if !paid {
            f.owed += fine;
        }
        f.note(format!(
            "amerced {fine} chits by {lord} for the {}{}",
            fish_words(&c.item),
            if paid { "" } else { ", owed" }
        ));
    }
    set_fact(world, "fish_amerced", json!(fine));
    quest_event(world, "fish_amerced", &lord, json!({"fine": fine}));
    Ok(fine)
}

/// The newest catch seen taken and not answered for.
fn taken_now(world: &World) -> Option<Catch> {
    world
        .resource::<Fish>()
        .catches
        .iter()
        .rev()
        .find(|c| !c.seen_by.is_empty() && !c.seen_by.ends_with("(amerced)") && c.open())
        .cloned()
}

/// Leave to fish `water` (a lord's) for a week, its fee paid to the lord.
pub fn leave(world: &mut World, water: &str) -> Result<f64, String> {
    let d = defs(world);
    let w = if water.is_empty() {
        d.waters.iter().find(|w| w.kind == "several").cloned()
    } else {
        d.water(water).cloned()
    }
    .ok_or("No such water.")?;
    if w.kind != "several" {
        return Err("Anyone may fish it.".into());
    }
    if has_leave(world, &w.place) {
        return Err("You've leave already.".into());
    }
    pay(world, w.leave_fee, &w.lord)?;
    let until = game_hours(world) + LEAVE_DAYS * 24.0;
    {
        let mut f = world.resource_mut::<Fish>();
        f.leaves.retain(|l| l.water != w.place);
        f.leaves.push(Leave {
            water: w.place.clone(),
            until_h: until,
        });
        f.note(format!(
            "leave of {} to fish {} for a week ({} chits)",
            w.lord, w.words, w.leave_fee
        ));
    }
    set_fact(world, &format!("fish_leave_{}", w.place), json!(true));
    Ok(until)
}

// ------------------------------------------------------------------------------ the sales

/// What `buyer` gives for a catch now.
fn price_of(world: &mut World, b: &BuyerDef, item: &str) -> u64 {
    let base = b.prices.get(item).copied().unwrap_or(2);
    if fish_day(world) {
        let k = if b.fish_day > 0.0 { b.fish_day } else { 2.0 };
        (base as f64 * k).round() as u64
    } else {
        base
    }
}

/// The player sells their fresh catches to `to` (a buyer): on a fish day as many as they want,
/// on any other day one. Stale fish they won't have. -> (how many, chits).
pub fn sell(world: &mut World, to: &str) -> Result<(u32, u64), String> {
    let d = defs(world);
    let b = d
        .buyer(to)
        .or_else(|| d.buyers.first().filter(|_| to.is_empty()))
        .cloned()
        .ok_or("They don't buy fish.")?;
    let open = open_catches(world);
    if open.is_empty() {
        world.resource_mut::<Fish>().refused = "none".into();
        return Err("none".into());
    }
    let day = fish_day(world);
    let wants = if day { b.wants.max(1) } else { 1 };
    let fresh_ones: Vec<Catch> = open.iter().filter(|c| fresh(world, c)).cloned().collect();
    if fresh_ones.is_empty() {
        {
            let mut f = world.resource_mut::<Fish>();
            f.refused = "stale".into();
            f.last = open[0].id;
            f.note(format!(
                "{} wouldn't have the {}: out of the water too long",
                b.who,
                fish_words(&open[0].item)
            ));
        }
        set_fact(world, "fish_stale_refused", json!(true));
        quest_event(world, "fish_stale", &b.who, json!({"item": open[0].item}));
        return Err("stale".into());
    }
    let mut n = 0u32;
    let mut paid = 0u64;
    for c in fresh_ones.into_iter().take(wants as usize) {
        let p = price_of(world, &b, &c.item);
        take(world, &c.item, 1);
        let mut f = world.resource_mut::<Fish>();
        if let Some(x) = f.catches.iter_mut().find(|x| x.id == c.id) {
            x.sold_to = b.who.clone();
            x.price = p;
        }
        f.last = c.id;
        n += 1;
        paid += p;
    }
    give(world, paid);
    {
        let mut f = world.resource_mut::<Fish>();
        f.refused.clear();
        f.sold_n = n;
        f.sold_chits = paid;
        f.note(format!(
            "sold {n} fish to {} for {paid} chits{}",
            b.who,
            if day { ", a fish day" } else { "" }
        ));
    }
    set_fact(world, "fish_sold", json!(n));
    if day {
        set_fact(world, "fish_sold_on_fish_day", json!(true));
    }
    quest_event(
        world,
        "fish_sold",
        &b.who,
        json!({"count": n, "chits": paid, "fish_day": day}),
    );
    Ok((n, paid))
}

// ------------------------------------------------------------------------------- the rents

fn rent_def(world: &World, payer: &str) -> Option<RentDef> {
    let d = defs(world);
    d.rents
        .into_iter()
        .find(|r| r.payer == payer || payer.is_empty())
}

/// The player gives `payer` what they carry of the rent's item, up to what is short.
pub fn give_rent(world: &mut World, payer: &str) -> Result<u32, String> {
    let def = rent_def(world, payer).ok_or("They owe no fish.")?;
    let (has, paid) = world
        .resource::<Fish>()
        .rents
        .iter()
        .find(|r| r.payer == def.payer)
        .map(|r| (r.has, r.paid))
        .unwrap_or((def.has, false));
    if paid {
        return Err("paid".into());
    }
    let short = def.count.saturating_sub(has);
    let n = carried(world, &def.item).min(short);
    if n == 0 {
        return Err("none".into());
    }
    // The catches given (newest first), found while they are still in the pack.
    let ids: Vec<u32> = open_catches(world)
        .iter()
        .filter(|c| c.item == def.item)
        .take(n as usize)
        .map(|c| c.id)
        .collect();
    take(world, &def.item, n);
    let done = {
        let mut f = world.resource_mut::<Fish>();
        for id in ids {
            if let Some(x) = f.catches.iter_mut().find(|x| x.id == id) {
                x.given_to = def.payer.clone();
            }
        }
        let r = f.rents.iter_mut().find(|r| r.payer == def.payer);
        let done = match r {
            Some(r) => {
                r.has += n;
                r.given += n;
                r.paid = r.has >= def.count;
                r.paid
            }
            None => false,
        };
        f.note(format!(
            "brought {} {n} {} for {}",
            def.payer,
            fish_words(&def.item),
            def.words
        ));
        done
    };
    if done {
        world
            .resource_mut::<Fish>()
            .note(format!("{} has {} made up", def.payer, def.words));
        set_fact(world, "fish_rent_paid", json!(true));
        quest_event(world, "fish_rent_paid", &def.payer, json!({}));
        // The stick made up, its payer pulls their kiddle out.
        let ks: Vec<String> = defs(world)
            .kiddles
            .iter()
            .filter(|k| k.builder == def.payer)
            .map(|k| k.place.clone())
            .collect();
        for k in ks {
            pull(world, &k, "builder");
        }
    }
    Ok(n)
}

fn rent_step(world: &mut World) {
    let d = defs(world);
    let now = game_hours(world);
    // Rents start as the places file has them.
    for def in &d.rents {
        if !world
            .resource::<Fish>()
            .rents
            .iter()
            .any(|r| r.payer == def.payer)
        {
            let due = next_weekday(now, &def.due_day, def.due_hour);
            world.resource_mut::<Fish>().rents.push(Rent {
                payer: def.payer.clone(),
                has: def.has,
                due_h: due,
                ..Default::default()
            });
        }
    }
    if world.resource::<Fish>().quiet {
        return;
    }
    let due: Vec<(usize, RentDef)> = world
        .resource::<Fish>()
        .rents
        .iter()
        .enumerate()
        .filter(|(_, r)| !r.paid && !r.short && now >= r.due_h)
        .filter_map(|(i, r)| {
            d.rents
                .iter()
                .find(|x| x.payer == r.payer)
                .cloned()
                .map(|x| (i, x))
        })
        .collect();
    for (i, def) in due {
        {
            let mut f = world.resource_mut::<Fish>();
            f.rents[i].short = true;
            let has = f.rents[i].has;
            f.note(format!(
                "{} short of {} ({has} of {}): amerced by {}",
                def.payer, def.words, def.count, def.lord
            ));
        }
        set_fact(world, "fish_rent_short", json!(true));
        quest_event(world, "fish_rent_short", &def.payer, json!({}));
    }
}

// ----------------------------------------------------------------------------- the kiddle

fn kiddle_def(world: &World, place: &str) -> Option<KiddleDef> {
    defs(world)
        .kiddles
        .into_iter()
        .find(|k| k.place == place || place.is_empty())
}

fn kiddle_step(world: &mut World) {
    let d = defs(world);
    for k in &d.kiddles {
        if !world
            .resource::<Fish>()
            .kiddles
            .iter()
            .any(|s| s.place == k.place)
        {
            world.resource_mut::<Fish>().kiddles.push(Kiddle {
                place: k.place.clone(),
                standing: true,
                ..Default::default()
            });
        }
    }
    let Some(at) = player(world).and_then(|e| pos_of(world, e)) else {
        return;
    };
    let unfound: Vec<KiddleDef> = d
        .kiddles
        .iter()
        .filter(|k| {
            world
                .resource::<Fish>()
                .kiddles
                .iter()
                .any(|s| s.place == k.place && s.standing && !s.found)
        })
        .cloned()
        .collect();
    for k in unfound {
        if place_at(world, &k.place).is_some_and(|p| flat(p, at) <= FIND_M) {
            find(world, &k);
        }
    }
}

fn find(world: &mut World, k: &KiddleDef) {
    {
        let mut f = world.resource_mut::<Fish>();
        if let Some(s) = f.kiddles.iter_mut().find(|s| s.place == k.place) {
            s.found = true;
        }
        f.note(format!("found {}", k.words));
    }
    set_fact(world, "kiddle_found", json!(true));
    quest_event(world, "kiddle_found", PLAYER, json!({"place": k.place}));
}

/// The kiddle comes out: told (the lord has it pulled, its builder amerced), pulled (the player
/// pulls it themselves), builder (its builder does).
pub fn pull(world: &mut World, place: &str, how: &str) -> bool {
    let Some(k) = kiddle_def(world, place) else {
        return false;
    };
    let lord = defs(world)
        .water(&k.water)
        .map(|w| w.lord.clone())
        .unwrap_or_default();
    {
        let mut f = world.resource_mut::<Fish>();
        let Some(s) = f.kiddles.iter_mut().find(|s| s.place == k.place) else {
            return false;
        };
        if !s.standing {
            return false;
        }
        s.standing = false;
        s.found = true;
        s.how = how.to_string();
        let words = match how {
            "told" => format!(
                "{} pulled out on {lord}'s word, {} amerced",
                k.words, k.builder
            ),
            "builder" => format!("{} pulled out by {}", k.words, k.builder),
            _ => format!("{} pulled out by you", k.words),
        };
        f.note(words);
    }
    let fact = match how {
        "told" => "kiddle_told",
        "builder" => "kiddle_gone",
        _ => "kiddle_pulled",
    };
    set_fact(world, fact, json!(true));
    if how == "told" {
        let holders: Vec<String> = [lord.clone(), k.builder.clone()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        let place_words = k.water.clone();
        crate::rumour::court_word(
            world,
            format!("kiddle_{}", crate::fair::slug(&k.builder)),
            "kiddle",
            &k.builder,
            &k.words,
            place_words,
            &holders,
        );
    }
    quest_event(world, "kiddle_out", &k.builder, json!({"how": how}));
    true
}

/// The player keeps quiet for a share of what the kiddle takes.
pub fn share(world: &mut World, place: &str) -> Result<u64, String> {
    let k = kiddle_def(world, place).ok_or("No kiddle.")?;
    {
        let mut f = world.resource_mut::<Fish>();
        let s = f
            .kiddles
            .iter_mut()
            .find(|s| s.place == k.place && s.standing)
            .ok_or("It's out.")?;
        if s.how == "share" {
            return Err("You've your share.".into());
        }
        s.how = "share".into();
        s.found = true;
        f.note(format!("keeping quiet about {} for a share", k.words));
    }
    give(world, 3);
    set_fact(world, "kiddle_share", json!(true));
    quest_event(world, "kiddle_share", &k.builder, json!({}));
    Ok(3)
}

// ----------------------------------------------------------------------------------- step

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Fish::default);
    if defs(world).is_empty() {
        return;
    }
    let evs: Vec<StoryEvent> = {
        let mut cursor = std::mem::take(&mut world.resource_mut::<Fish>().cursor);
        let evs = world
            .get_resource::<Messages<StoryEvent>>()
            .map(|m| cursor.read(m).cloned().collect())
            .unwrap_or_default();
        world.resource_mut::<Fish>().cursor = cursor;
        evs
    };
    for ev in &evs {
        match ev.kind.as_str() {
            "fish_caught" => caught(world, ev),
            "fish_lost" => lost(world),
            _ => {}
        }
    }
    let now = game_hours(world);
    if world
        .resource::<Fish>()
        .leaves
        .iter()
        .any(|l| l.until_h <= now)
    {
        let mut f = world.resource_mut::<Fish>();
        f.leaves.retain(|l| l.until_h > now);
        f.version += 1;
    }
    rent_step(world);
    kiddle_step(world);
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Fish::default);
    let Some(e) = owner else {
        return global(world, what);
    };
    let me = name_of(world, e);
    let d = defs(world);
    match what {
        "is_fish_buyer" => json!(d.buyer(&me).is_some()),
        "is_water_keeper" => json!(d.waters.iter().any(|w| w.keeper == me)),
        "is_water_lord" => json!(d.waters.iter().any(|w| w.lord == me && w.kind == "several")),
        "is_rent_payer" => json!(d.rents.iter().any(|r| r.payer == me)),
        "is_kiddle_builder" => json!(d.kiddles.iter().any(|k| k.builder == me)),
        "is_grumbler" => json!(d.kiddles.iter().any(|k| k.grumblers.contains(&me))),
        // What the speaker (a buyer) would give for the player's freshest catch now.
        "fish_price" => {
            let Some(b) = d.buyer(&me).cloned() else {
                return json!(0);
            };
            let open = open_catches(world);
            let c = open.iter().find(|c| fresh(world, c)).cloned();
            json!(c.map_or(0, |c| price_of(world, &b, &c.item)))
        }
        // How many fish the speaker takes today: what they want on a fish day, else one.
        "fish_wants" => {
            let Some(b) = d.buyer(&me).cloned() else {
                return json!(0);
            };
            json!(if fish_day(world) { b.wants.max(1) } else { 1 })
        }
        // The speaker saw the player take from their water and it isn't answered for.
        "saw_fish_taken" => json!(taken_now(world).is_some_and(|c| c.seen_by == me)),
        "fish_leave_fee" => json!(
            d.waters
                .iter()
                .find(|w| w.lord == me && w.kind == "several")
                .map_or(0, |w| w.leave_fee)
        ),
        "has_fish_leave" => {
            let w = d
                .waters
                .iter()
                .find(|w| (w.lord == me || w.keeper == me) && w.kind == "several")
                .map(|w| w.place.clone())
                .unwrap_or_default();
            json!(has_leave(world, &w))
        }
        _ => global(world, what),
    }
}

fn global(world: &mut World, what: &str) -> Json {
    let d = defs(world);
    match what {
        "fish_day" => json!(fish_day(world)),
        "fish_weekday" => json!(weekday(world)),
        "fish_carried" => json!(open_catches(world).len()),
        // The freshest catch the player carries, in words ("" none).
        "fish_fresh" => {
            let open = open_catches(world);
            json!(
                open.iter()
                    .find(|c| fresh(world, c))
                    .map(|c| fish_words(&c.item))
                    .unwrap_or_default()
            )
        }
        "fish_stale" => {
            let open = open_catches(world);
            json!(
                open.iter()
                    .find(|c| !fresh(world, c))
                    .map(|c| fish_words(&c.item))
                    .unwrap_or_default()
            )
        }
        "fish_refused" => json!(world.resource::<Fish>().refused),
        "fish_taken_words" => json!(
            taken_now(world)
                .map(|c| fish_words(&c.item))
                .unwrap_or_default()
        ),
        "fish_fine" => json!(if d.fine > 0 { d.fine } else { 2 }),
        "fish_sold_count" => json!(world.resource::<Fish>().sold_n),
        "fish_sold_chits" => json!(world.resource::<Fish>().sold_chits),
        "rent_words" => json!(d.rents.first().map(|r| r.words.clone()).unwrap_or_default()),
        "rent_count" => json!(d.rents.first().map_or(0, |r| r.count)),
        "rent_has" => json!(rent_now(world).map_or(0, |r| r.has)),
        "rent_short_by" => {
            let count = d.rents.first().map_or(0, |r| r.count);
            json!(rent_now(world).map_or(0, |r| count.saturating_sub(r.has)))
        }
        "rent_paid" => json!(rent_now(world).is_some_and(|r| r.paid)),
        "rent_short" => json!(rent_now(world).is_some_and(|r| r.short)),
        "rent_due" => json!(
            rent_now(world)
                .map(|r| format!(
                    "{}, {}",
                    d.rents
                        .first()
                        .map(|x| x.due_day.clone())
                        .unwrap_or_default(),
                    hour_words(hour_of(r.due_h))
                ))
                .unwrap_or_default()
        ),
        "rent_item_carried" => {
            let item = d.rents.first().map(|r| r.item.clone()).unwrap_or_default();
            json!(if item.is_empty() {
                0
            } else {
                carried(world, &item)
            })
        }
        "kiddle_standing" => json!(world.resource::<Fish>().kiddles.iter().any(|k| k.standing)),
        "kiddle_found" => json!(
            world
                .resource::<Fish>()
                .kiddles
                .iter()
                .any(|k| k.found && k.standing)
        ),
        "kiddle_how" => json!(
            world
                .resource::<Fish>()
                .kiddles
                .first()
                .map(|k| k.how.clone())
                .unwrap_or_default()
        ),
        "kiddle_builder" => json!(
            d.kiddles
                .first()
                .map(|k| k.builder.clone())
                .unwrap_or_default()
        ),
        "kiddle_words" => json!(
            d.kiddles
                .first()
                .map(|k| k.words.clone())
                .unwrap_or_default()
        ),
        _ => Json::Null,
    }
}

fn rent_now(world: &World) -> Option<Rent> {
    world.get_resource::<Fish>()?.rents.first().cloned()
}

pub fn state(world: &World) -> Json {
    let Some(f) = world.get_resource::<Fish>() else {
        return json!({"catches": [], "leaves": [], "rents": [], "kiddles": [], "notes": []});
    };
    json!({"catches": f.catches, "leaves": f.leaves, "rents": f.rents, "kiddles": f.kiddles,
           "owed": f.owed, "refused": f.refused, "last": f.last, "notes": f.notes})
}

/// A save's fish put back.
pub fn restore(world: &mut World, saved: Fish) {
    let mut f = world.get_resource_or_insert_with(Fish::default);
    let quiet = f.quiet;
    *f = saved;
    f.quiet = quiet;
    f.version += 1;
}

pub fn after_load(world: &mut World) {
    if let Some(mut f) = world.get_resource_mut::<Fish>() {
        f.version += 1;
    }
}

pub fn register(app: &mut App) {
    app.init_resource::<Fish>();
    app.register_api(
        "story.fish",
        "Fish days: whose water, which day, how fresh. {act: \"sell\", to?} the player sells \
         their fresh catches to a buyer (all they want on a fish day, else one; refused, why \
         \"stale\", when only stale fish are left, or \"none\"); {act: \"give_back\"} the fish \
         a keeper saw taken goes back to them; {act: \"amerce\"} the lord amerces it instead; \
         {act: \"leave\", water?} leave of its lord to fish a water for a week; {act: \
         \"rent\", payer?} the player brings eels for a fish rent; {act: \"kiddle\", how: told | \
         pulled | share | builder | found, place?}; {act: \"caught\", item, kg?, at?: [x, y, z], \
         hours_ago?} a catch written as the RPG's fish_caught would (the editor's shots); {act: \
         \"quiet\", quiet} no rents fall due, no grumbles. Returns the catches, leaves, rents, \
         kiddles and notes.",
        r#"{"act": "sell", "to": "Wenna Kell"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Fish::default);
            let res = |r: Result<Json, String>| match r {
                Ok(v) => {
                    let mut o = json!({"ok": true});
                    if let (Json::Object(o), Json::Object(v)) = (&mut o, v) {
                        o.extend(v);
                    }
                    o
                }
                Err(why) => json!({"ok": false, "why": why}),
            };
            let out = match s("act").as_str() {
                "sell" => res(sell(world, &s("to")).map(|(n, c)| json!({"sold": n, "chits": c}))),
                "give_back" => res(give_back(world).map(|who| json!({"to": who}))),
                "amerce" => res(amerce(world).map(|n| json!({"fine": n}))),
                "leave" => res(leave(world, &s("water")).map(|h| json!({"until_h": h}))),
                "rent" => res(give_rent(world, &s("payer")).map(|n| json!({"given": n}))),
                "kiddle" => {
                    let place = s("place");
                    match s("how").as_str() {
                        "share" => res(share(world, &place).map(|n| json!({"chits": n}))),
                        "found" => match kiddle_def(world, &place) {
                            Some(k) => {
                                find(world, &k);
                                json!({"ok": true})
                            }
                            None => json!({"ok": false, "why": "No kiddle."}),
                        },
                        how @ ("told" | "pulled" | "builder") => {
                            if pull(world, &place, how) {
                                json!({"ok": true})
                            } else {
                                json!({"ok": false, "why": "It's out already."})
                            }
                        }
                        other => json!({"ok": false, "why": format!("no way '{other}'")}),
                    }
                }
                "caught" => {
                    // As the RPG writes it: the player's catch, where they stand (or `at`).
                    if let Some(a) = args.get("at").and_then(Json::as_array)
                        && let (Some(x), Some(y), Some(z)) = (
                            a.first().and_then(Json::as_f64),
                            a.get(1).and_then(Json::as_f64),
                            a.get(2).and_then(Json::as_f64),
                        )
                        && let Some(me) = player(world)
                        && let Some(mut t) = world.get_mut::<Transform>(me)
                    {
                        t.translation = DVec3::new(x, y, z);
                    }
                    let me = player(world);
                    caught(
                        world,
                        &StoryEvent {
                            kind: "fish_caught".into(),
                            actor: me,
                            target: None,
                            item: s("item"),
                            place: String::new(),
                            amount: args["kg"].as_f64().unwrap_or(0.6),
                        },
                    );
                    let ago = args["hours_ago"].as_f64().unwrap_or(0.0);
                    if ago > 0.0
                        && let Some(c) = world.resource_mut::<Fish>().catches.last_mut()
                    {
                        c.h -= ago;
                    }
                    json!({"ok": true})
                }
                "quiet" => {
                    let q = args.get("quiet").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Fish>().quiet = q;
                    json!({"ok": true})
                }
                "" => json!({"ok": true}),
                other => json!({"ok": false, "why": format!("no act '{other}'")}),
            };
            let mut o = out;
            if let (Json::Object(o), Json::Object(st)) = (&mut o, state(world)) {
                for (k, v) in st {
                    o.entry(k).or_insert(v);
                }
            }
            if let Json::Object(o) = &mut o {
                o.insert("fish_day".into(), json!(fish_day(world)));
                o.insert("weekday".into(), json!(weekday(world)));
            }
            Ok(o)
        },
    );
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn the_week_counts_round_to_the_next_rest_day() {
        // Day 0 is Clayday: the rest day is day 6.
        assert_eq!(next_weekday(10.0, "Rest day", 12.0), 6.0 * 24.0 + 12.0);
        // On the rest day itself after noon: the next one.
        assert_eq!(
            next_weekday(6.0 * 24.0 + 13.0, "Rest day", 12.0),
            13.0 * 24.0 + 12.0
        );
        assert_eq!(fish_words("item.brown_trout"), "brown trout");
        assert_eq!(a_fish("eel"), "an eel");
        assert_eq!(a_fish("item.perch"), "a perch");
    }
}
