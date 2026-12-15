//! Market day (Round 56, research §61): the market's own law.
//!
//! * **The market court** (piepowder, *pieds poudrés*: the court of the dusty-footed): a plea
//!   at the market is tried the same day at the market cross. The steward (the reeve) presides
//!   and two traders of the market judge; the one pleaded against is summoned an hour before,
//!   and witnesses who saw the sale with them. Proof is merchants' proof: the standard weights
//!   and those who saw it, never oath-helpers. A plea not proved costs the one who brought it
//!   (the plaintiff's pledge, amerced). Before the court sits the two can agree (a licence to
//!   agree, the commonest end of a market plea): the price given back, the steward's fee paid.
//! * **Short weight**: what the player buys at the market (the RPG's `buy` event, from the
//!   merchant beside them) can be weighed against the standard at the cross. A trader in the
//!   places file's `short` sells under the assize (STAND-IN).
//! * **The assize's ladder** (the Judgement of the Pillory, 13th c.): a first and second fault
//!   amerced, a third the pillory (an hour, the short loaves hung on them, folk jeering), after
//!   that barred from the market (the RPG's `rpg.bar`, when it has one).
//! * **Forestalling**: buying goods on the road before they come to market, to sell dear. The
//!   forestaller meets the carrier on the road before the market bell (NPC AI errands bring
//!   them); whoever is near sees it, and the player who saw it can plead it. First fault: the
//!   goods forfeit and amerced; second, the pillory; then barred (STAND-IN).
//! * **A hard bargain remembered**: the RPG's `haggled` event; a merchant beaten down says so
//!   when the player comes by (once a day), and a large saving goes round as a word (rumour.rs).
//! * **The bell**: the steward rings the market open at its hour.
//!
//! Defined by the places files' `fair` {markets, assize, short, forestall}. Facts:
//! fair_weighed ("short" / "full"), fair_plea_<id> (its state), fair_faults_<slug>,
//! fair_barred_<slug>, fair_forestalled_<slug> (the day). Save key "fair".

use std::collections::HashMap;

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::StoryEvent;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::case::{PLAYER, flat, has_api, hour_words, name_of, place_at, real_now, set_fact};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

/// The market's talk (the court's barks, the bell, the forestaller's deal).
pub const FAIR_FILE: &str = "dialogue/shared/market";
/// The one pleaded against is summoned this long before the court sits (game hours).
pub const SUMMON_H: f64 = 1.0;
/// Come to the court: within this of the cross (m).
pub const COME_M: f64 = 5.0;
/// The court waits this long for those summoned (game hours, or real seconds).
pub const WAIT_H: f64 = 0.5;
pub const WAIT_S: f64 = 40.0;
/// Each line of the court said this long after the last (real seconds).
pub const SAY_S: f64 = 2.6;
/// An hour in the pillory.
pub const PILLORY_H: f64 = 1.0;
pub const PILLORY_S: f64 = 60.0;
/// Saw a sale: within this of the buyer (m).
pub const SAW_M: f64 = 6.0;
/// The court hears at most this many of those who saw it (the nearest).
pub const WITNESSES: usize = 3;
/// Those at the court jeer once the pilloried is in the pillory (within this, m), or this
/// long after (real seconds).
pub const PILLORY_M: f64 = 2.5;
pub const JEER_AFTER_S: f64 = 20.0;
/// The merchant at a sale: within this of the buyer (m).
pub const SELLER_M: f64 = 4.0;
/// Saw the forestaller's deal: within this (m).
pub const SEE_M: f64 = 25.0;
/// The forestaller and the carrier meet within this of the spot (m).
pub const MEET_M: f64 = 6.0;
/// They are sent to the spot this long before the hour (game hours).
pub const MEET_BEFORE_H: f64 = 0.75;
/// A first and a second fault: amerced this much, paid to the one wronged (chits; STAND-IN).
pub const AMERCE: [u64; 2] = [4, 8];
/// A plea not proved: the one who brought it amerced (chits).
pub const FALSE_PLEA: u64 = 3;
/// The steward's fee for a licence to agree (chits, paid by the one pleaded against).
pub const LICENCE: u64 = 1;
/// Barred from the market this many game days.
pub const BAR_DAYS: f64 = 7.0;
/// A merchant remembers a saving of this many chits or more ...
pub const BARGAIN_CHITS: f64 = 5.0;
/// ... for this many game days, and says so within this (m), once a game day.
pub const BARGAIN_DAYS: f64 = 3.0;
pub const BARGAIN_M: f64 = 5.0;
/// A saving this large goes round as a word.
pub const BARGAIN_WORD: f64 = 10.0;
const KEEP: usize = 24;

// ------------------------------------------------------------------------ the places files

/// A market: where it is, its cross (the court and the standard weights), its pillory, who
/// keeps it, its hours and its traders (who judge at its court).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MarketDef {
    pub id: String,
    pub name: String,
    pub place: String,
    pub cross: String,
    pub pillory: String,
    pub steward: String,
    pub bell: f64,
    pub close: f64,
    pub traders: Vec<String>,
}

/// What the assize says a thing should weigh ("two pounds").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AssizeDef {
    pub item: String,
    pub name: String,
    pub weight: String,
}

/// A trader who sells under the assize: what they sell short and how short (of the assize).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortDef {
    pub who: String,
    pub item: String,
    pub weighs: f64,
}

/// A forestaller: who, the carrier they meet on the road, the goods, where and at what hour
/// (before the bell), and what they ask for the goods after.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ForestallDef {
    pub who: String,
    pub seller: String,
    pub goods: String,
    pub at: String,
    pub hour: f64,
    pub sells: String,
    pub market: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FairDefs {
    pub markets: Vec<MarketDef>,
    pub assize: Vec<AssizeDef>,
    pub short: Vec<ShortDef>,
    pub forestall: Vec<ForestallDef>,
}

impl FairDefs {
    pub fn extend(&mut self, o: FairDefs) {
        self.markets.extend(o.markets);
        self.assize.extend(o.assize);
        self.short.extend(o.short);
        self.forestall.extend(o.forestall);
    }

    pub fn is_empty(&self) -> bool {
        self.markets.is_empty() && self.forestall.is_empty()
    }
}

fn defs(world: &World) -> FairDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.fair.clone())
        .unwrap_or_default()
}

// ------------------------------------------------------------------------------- the state

/// Something the player bought at a market.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Purchase {
    pub id: u32,
    pub merchant: String,
    pub item: String,
    pub count: u32,
    pub at_h: f64,
    pub market: String,
    /// Who saw it sold (not the two of them).
    pub saw: Vec<String>,
    /// "" not yet, "full", "short".
    pub weighed: String,
    /// Of the assize, as weighed.
    pub weighs: f64,
}

/// A forestaller's deal on the road.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Forestalled {
    pub id: u32,
    pub who: String,
    pub seller: String,
    pub goods: String,
    pub at: String,
    pub at_name: String,
    pub at_h: f64,
    pub day: i64,
    pub market: String,
    /// Who saw it (the player as "player").
    pub saw: Vec<String>,
    pub pleaded: bool,
}

/// A plea at the market court.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plea {
    pub id: String,
    /// "short_weight" or "forestalling".
    pub kind: String,
    pub plaintiff: String,
    pub defendant: String,
    /// The purchase's or the deal's id.
    pub about: u32,
    /// What it was about, in words ("a loaf", "eggs and butter").
    pub what: String,
    pub market: String,
    pub opened_h: f64,
    pub due_h: f64,
    /// "summoned", "sitting", "saying", "heard", "agreed".
    pub state: String,
    pub judges: Vec<String>,
    pub witnesses: Vec<String>,
    pub gather_real: f64,
    pub proved: bool,
    /// The defendant's fault this was (1 the first).
    pub fault: u32,
    /// "amerced", "pillory", "barred", "forfeit", "plaintiff_amerced", "agreed".
    pub sentence: String,
    pub fine: u64,
    pub sentence_words: String,
}

impl Plea {
    pub fn open(&self) -> bool {
        matches!(self.state.as_str(), "summoned" | "sitting" | "saying")
    }
}

/// Someone in the pillory.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pilloried {
    pub who: String,
    pub plea: String,
    pub why: String,
    pub market: String,
    pub until_h: f64,
    pub until_real: f64,
    /// Who jeers once they are in it (those at the court), and whether they have.
    pub jeer: Vec<String>,
    pub jeered: bool,
    pub done: bool,
}

/// What a merchant was beaten down by the player lately.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bargain {
    pub merchant: String,
    pub saved: f64,
    pub count: u32,
    pub last_h: f64,
    pub said_day: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Say {
    pub owner: String,
    pub node: String,
}

#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Fair {
    pub purchases: Vec<Purchase>,
    pub forestalled: Vec<Forestalled>,
    pub pleas: Vec<Plea>,
    pub pillory: Vec<Pilloried>,
    pub bargains: Vec<Bargain>,
    /// Faults found by the market court, by name.
    pub faults: HashMap<String, u32>,
    /// Barred from the market until (game hours), by name.
    pub barred: HashMap<String, f64>,
    /// The day each market's bell last rang, and each forestaller's day.
    pub rung: HashMap<String, i64>,
    pub met: HashMap<String, i64>,
    pub sent: HashMap<String, i64>,
    pub notes: Vec<String>,
    pub next_id: u32,
    /// The plea being said at the cross now.
    pub current: Option<usize>,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    #[serde(skip)]
    pub cursor: MessageCursor<StoryEvent>,
    /// No bell, no forestaller's errands, no bargains said (the editor's shots).
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Fair {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    pub fn by_id(&self, id: &str) -> Option<usize> {
        self.pleas.iter().position(|p| p.id == id)
    }

    /// The plea open now (the last).
    pub fn open_plea(&self) -> Option<usize> {
        self.pleas.iter().rposition(Plea::open)
    }
}

fn keep<T>(v: &mut Vec<T>) {
    while v.len() > KEEP {
        v.remove(0);
    }
}

// ----------------------------------------------------------------------------- the helpers

pub(crate) fn slug(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

pub(crate) fn day_of(h: f64) -> i64 {
    (h / 24.0).floor() as i64
}

pub(crate) fn hour_of(h: f64) -> f64 {
    h.rem_euclid(24.0)
}

pub(crate) fn entity_of(world: &mut World, who: &str) -> Option<Entity> {
    if who == PLAYER {
        return player(world);
    }
    crate::story::named(world, who)
}

pub(crate) fn alive(world: &mut World, who: &str) -> bool {
    if who == PLAYER {
        return true;
    }
    let dead = world
        .get_resource::<StoryWorld>()
        .is_some_and(|w| w.dead.iter().any(|d| d == who));
    !dead && entity_of(world, who).is_some()
}

pub(crate) fn where_is(world: &mut World, who: &str) -> Option<DVec3> {
    entity_of(world, who).and_then(|e| pos_of(world, e))
}

/// The folk within `m` of `at` (named, with a talk or a day; not `but`), nearest first.
pub(crate) fn near(world: &mut World, at: DVec3, m: f64, but: &[&str]) -> Vec<String> {
    let folk = crate::case::people(world);
    let mut out: Vec<(f64, String)> = Vec::new();
    for (e, n) in folk {
        if but.contains(&n.as_str()) {
            continue;
        }
        if let Some(d) = pos_of(world, e).map(|p| flat(p, at)).filter(|d| *d <= m) {
            out.push((d, n));
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|x| x.1).collect()
}

pub(crate) fn market_of(world: &World, id: &str) -> Option<MarketDef> {
    let d = defs(world);
    d.markets
        .iter()
        .find(|m| m.id == id)
        .or_else(|| d.markets.first().filter(|_| id.is_empty()))
        .cloned()
}

/// The market a point is at: the one whose place holds it, else the nearest within 60 m.
fn market_at(world: &mut World, p: DVec3) -> Option<MarketDef> {
    let d = defs(world);
    let mut best: Option<(f64, MarketDef)> = None;
    for m in d.markets {
        let Some(c) = place_at(world, &m.place).or_else(|| place_at(world, &m.cross)) else {
            // A market with no place in this world: anywhere.
            if best.is_none() {
                best = Some((f64::MAX, m));
            }
            continue;
        };
        let dist = flat(c, p);
        if dist <= 60.0 && best.as_ref().is_none_or(|b| dist < b.0) {
            best = Some((dist, m));
        }
    }
    best.map(|b| b.1)
}

/// Where a market's court sits: its cross (moved by the editor's `at`), else its place.
fn cross_at(world: &mut World, m: &MarketDef) -> Option<DVec3> {
    if let Some(p) = world
        .get_resource::<FairPlaces>()
        .and_then(|f| f.cross.get(&m.id).copied())
    {
        return Some(p);
    }
    place_at(world, &m.cross).or_else(|| place_at(world, &m.place))
}

fn pillory_at(world: &mut World, m: &MarketDef) -> Option<DVec3> {
    if let Some(p) = world
        .get_resource::<FairPlaces>()
        .and_then(|f| f.pillory.get(&m.id).copied())
    {
        return Some(p);
    }
    place_at(world, &m.pillory).or_else(|| cross_at(world, m))
}

/// Points the editor's shots put in for a market's cross and pillory (its yard is not the
/// Valley's green).
#[derive(Resource, Clone, Debug, Default)]
pub struct FairPlaces {
    pub cross: HashMap<String, DVec3>,
    pub pillory: HashMap<String, DVec3>,
    pub meet: HashMap<String, DVec3>,
}

/// The steward of a market: its `steward`, else the reeve (talk tag "reeve").
fn steward_of(world: &mut World, m: &MarketDef) -> String {
    if !m.steward.is_empty() && alive(world, &m.steward) {
        return m.steward.clone();
    }
    let folk = crate::case::people(world);
    for (e, name) in &folk {
        if world
            .get::<crate::quest_world::Talk>(*e)
            .is_some_and(|t| t.tags.iter().any(|x| x == "reeve"))
        {
            return name.clone();
        }
    }
    String::new()
}

pub(crate) fn errand(world: &mut World, who: &str, at: DVec3, name: &str, spread: f64) {
    if who == PLAYER || !has_api(world, "npc.errand") {
        return;
    }
    let Some(e) = entity_of(world, who) else {
        return;
    };
    let n = (crate::rumour::roll(&[who, name], 1) * std::f64::consts::TAU).sin_cos();
    let spot = at + DVec3::new(n.0 * spread, 0.0, n.1 * spread);
    let _ = call_api(
        world,
        "npc.errand",
        json!({"who": e.to_bits(), "task": "go_to", "name": name,
               "at": [spot.x, spot.y, spot.z]}),
    );
}

pub(crate) fn dismiss(world: &mut World, who: &str) {
    if who == PLAYER || !has_api(world, "npc.errand") {
        return;
    }
    if let Some(e) = entity_of(world, who) {
        let _ = call_api(
            world,
            "npc.errand",
            json!({"who": e.to_bits(), "off": true}),
        );
    }
}

/// Come to `at` (anyone alive, where nobody runs errands or there is no `at`).
pub(crate) fn come(world: &mut World, who: &str, at: Option<DVec3>, m: f64) -> bool {
    if !alive(world, who) {
        return false;
    }
    let Some(at) = at else {
        return true;
    };
    if who != PLAYER && !crate::quest_errands::errands_run(world) {
        return true;
    }
    where_is(world, who).is_some_and(|p| flat(p, at) <= m)
}

pub(crate) fn give(world: &mut World, chits: u64) {
    if chits > 0 && has_api(world, "rpg.give") {
        let _ = call_api(world, "rpg.give", json!({"item": "chit", "count": chits}));
    }
}

pub(crate) fn pay(world: &mut World, chits: u64, to: &str) -> Result<(), String> {
    if chits == 0 || !has_api(world, "rpg.pay") {
        return Ok(());
    }
    let r = call_api(world, "rpg.pay", json!({"amount": chits, "to": to}))?;
    if r["ok"] == false {
        return Err(r["why"]
            .as_str()
            .unwrap_or("You haven't the chits.")
            .to_string());
    }
    Ok(())
}

fn assize_of(world: &World, item: &str) -> Option<AssizeDef> {
    defs(world).assize.into_iter().find(|a| a.item == item)
}

/// "three-quarters of the assize".
pub fn weighs_words(f: f64) -> String {
    let f = (f * 100.0).round() / 100.0;
    match f {
        x if x >= 0.99 => "full weight".into(),
        x if (x - 0.75).abs() < 0.03 => "three-quarters of the assize".into(),
        x if (x - 0.5).abs() < 0.03 => "half the assize".into(),
        x if (x - 0.8).abs() < 0.03 => "four parts in five of the assize".into(),
        x if (x - 0.9).abs() < 0.03 => "nine parts in ten of the assize".into(),
        x if (x - (2.0 / 3.0)).abs() < 0.03 => "two-thirds of the assize".into(),
        x => format!("{} in a hundred of the assize", (x * 100.0).round()),
    }
}

/// "a first fault".
fn nth_words(n: u32) -> &'static str {
    match n {
        0 | 1 => "a first fault",
        2 => "a second fault",
        3 => "a third fault",
        _ => "fault upon fault",
    }
}

fn faults(world: &World, who: &str) -> u32 {
    world
        .get_resource::<Fair>()
        .and_then(|f| f.faults.get(who).copied())
        .unwrap_or(0)
}

/// Whether `who` is barred from the market now.
pub fn barred(world: &World, who: &str) -> bool {
    let now = game_hours(world);
    world
        .get_resource::<Fair>()
        .and_then(|f| f.barred.get(who).copied())
        .is_some_and(|until| until > now)
}

// ------------------------------------------------------------------------ what's bought

/// The RPG's `buy`: from the merchant beside the player (its `target`, when it gives one).
fn bought(world: &mut World, ev: &StoryEvent) {
    let me = player(world);
    if ev.actor.is_none() || ev.actor != me {
        return;
    }
    let Some(at) = me.and_then(|e| pos_of(world, e)) else {
        return;
    };
    let merchant = match ev.target {
        Some(t) => name_of(world, t),
        None => {
            // The nearest of the folk within reach of the buyer.
            let folk = crate::case::people(world);
            let mut best: Option<(f64, String)> = None;
            for (e, n) in folk {
                if let Some(p) = pos_of(world, e) {
                    let d = flat(p, at);
                    if d <= SELLER_M && best.as_ref().is_none_or(|b| d < b.0) {
                        best = Some((d, n));
                    }
                }
            }
            best.map(|b| b.1).unwrap_or_default()
        }
    };
    if merchant.is_empty() {
        return;
    }
    let Some(m) = market_at(world, at) else {
        return;
    };
    let saw = near(world, at, SAW_M, &[merchant.as_str()]);
    let now = game_hours(world);
    let mut f = world.resource_mut::<Fair>();
    let id = f.id();
    f.purchases.push(Purchase {
        id,
        merchant: merchant.clone(),
        item: ev.item.trim_start_matches("item.").to_string(),
        count: ev.amount.max(1.0) as u32,
        at_h: now,
        market: m.id.clone(),
        saw,
        ..Default::default()
    });
    keep(&mut f.purchases);
    let item = ev.item.trim_start_matches("item.").replace('_', " ");
    let line = format!("bought {item} of {merchant} at {}", m.name);
    f.note(line);
}

/// The last purchase not yet weighed of a thing the assize sets.
fn to_weigh(world: &World) -> Option<usize> {
    let d = defs(world);
    let f = world.get_resource::<Fair>()?;
    f.purchases
        .iter()
        .rposition(|p| p.weighed.is_empty() && d.assize.iter().any(|a| a.item == p.item))
}

/// The last purchase weighed short and not yet pleaded.
fn short_unpleaded(world: &World) -> Option<usize> {
    let f = world.get_resource::<Fair>()?;
    f.purchases.iter().rposition(|p| {
        p.weighed == "short"
            && !f
                .pleas
                .iter()
                .any(|x| x.kind == "short_weight" && x.about == p.id)
    })
}

/// Weighs the last purchase against the standard at the cross: "full" or "short".
pub fn weigh(world: &mut World) -> Result<Purchase, String> {
    let Some(i) = to_weigh(world) else {
        return Err("You've nothing bought to weigh.".into());
    };
    let p = world.resource::<Fair>().purchases[i].clone();
    let short = defs(world)
        .short
        .into_iter()
        .find(|s| s.who == p.merchant && s.item == p.item);
    let (weighed, weighs) = match short {
        Some(s) if s.weighs < 0.99 => ("short", s.weighs),
        _ => ("full", 1.0),
    };
    {
        let mut f = world.resource_mut::<Fair>();
        f.purchases[i].weighed = weighed.into();
        f.purchases[i].weighs = weighs;
        let line = format!(
            "weighed the {} of {} at the standard: {}",
            p.item,
            p.merchant,
            weighs_words(weighs)
        );
        f.note(line);
    }
    set_fact(world, "fair_weighed", json!(weighed));
    if weighed == "short" {
        let now = game_hours(world);
        let what = assize_of(world, &p.item)
            .map(|a| a.name)
            .unwrap_or_else(|| p.item.clone());
        crate::quest_world::push_event(
            world,
            crate::quest_world::StoryEvent {
                kind: "fair_short".into(),
                actor: PLAYER.into(),
                target: p.merchant.clone(),
                item: p.item.clone(),
                place: p.market.clone(),
                amount: weighs,
                data: json!({"seller": p.merchant, "what": what,
                             "weighs": weighs_words(weighs)}),
                at: now,
            },
        );
    }
    Ok(world.resource::<Fair>().purchases[i].clone())
}

// ------------------------------------------------------------------------- the forestaller

fn forestall_step(world: &mut World) {
    let now = game_hours(world);
    let day = day_of(now);
    let hour = hour_of(now);
    let quiet = world.resource::<Fair>().quiet;
    for d in defs(world).forestall {
        if d.who.is_empty() || d.seller.is_empty() {
            continue;
        }
        let key = format!("{}>{}", d.who, d.seller);
        let met = world.resource::<Fair>().met.get(&key).copied();
        if met == Some(day) || hour > d.hour + 1.0 || barred(world, &d.who) {
            continue;
        }
        let spot = world
            .get_resource::<FairPlaces>()
            .and_then(|f| f.meet.get(&d.who).copied())
            .or_else(|| place_at(world, &d.at));
        // Sent to the road before the hour.
        if !quiet
            && hour >= d.hour - MEET_BEFORE_H
            && world.resource::<Fair>().sent.get(&key).copied() != Some(day)
        {
            if let Some(at) = spot {
                errand(world, &d.who, at, "fair.forestall", 1.2);
                errand(world, &d.seller, at, "fair.forestall", 1.2);
            }
            world.resource_mut::<Fair>().sent.insert(key.clone(), day);
        }
        if hour < d.hour {
            continue;
        }
        let both = come(world, &d.who, spot, MEET_M) && come(world, &d.seller, spot, MEET_M);
        if !both {
            continue;
        }
        meet(world, &d, spot, now);
        world.resource_mut::<Fair>().met.insert(key, day);
    }
}

/// The forestaller buys up the carrier's goods on the road.
fn meet(world: &mut World, d: &ForestallDef, spot: Option<DVec3>, now: f64) {
    let at = spot.or_else(|| where_is(world, &d.who));
    let mut saw = match at {
        Some(at) => near(world, at, SEE_M, &[d.who.as_str(), d.seller.as_str()]),
        None => Vec::new(),
    };
    if let (Some(at), Some(p)) = (at, player(world).and_then(|e| pos_of(world, e)))
        && flat(at, p) <= SEE_M
    {
        saw.insert(0, PLAYER.to_string());
    }
    let at_name = crate::case::place_name(world, &d.at);
    let player_saw = saw.iter().any(|s| s == PLAYER);
    {
        let mut f = world.resource_mut::<Fair>();
        let id = f.id();
        f.forestalled.push(Forestalled {
            id,
            who: d.who.clone(),
            seller: d.seller.clone(),
            goods: d.goods.clone(),
            at: d.at.clone(),
            at_name: at_name.clone(),
            at_h: now,
            day: day_of(now),
            market: d.market.clone(),
            saw: saw.clone(),
            pleaded: false,
        });
        keep(&mut f.forestalled);
        f.queue.push(Say {
            owner: d.who.clone(),
            node: "Forestall".into(),
        });
        f.queue.push(Say {
            owner: d.seller.clone(),
            node: "ForestallSold".into(),
        });
        let line = format!(
            "{} bought up {}'s {} at {at_name} before the bell{}",
            d.who,
            d.seller,
            d.goods,
            if player_saw { "; you saw it" } else { "" }
        );
        f.note(line);
    }
    set_fact(
        world,
        &format!("fair_forestalled_{}", slug(&d.who)),
        json!(day_of(now)),
    );
    if player_saw {
        crate::quest_world::push_event(
            world,
            crate::quest_world::StoryEvent {
                kind: "fair_forestalled".into(),
                actor: d.who.clone(),
                target: PLAYER.into(),
                item: d.goods.clone(),
                place: d.at.clone(),
                amount: 0.0,
                data: json!({"forestaller": d.who, "goods": d.goods, "seller": d.seller,
                             "where": at_name}),
                at: now,
            },
        );
    }
    // Off to the market with the goods, to sell them dear.
    let market = market_of(world, &d.market);
    if let Some(m) = market
        && let Some(c) = place_at(world, &m.place).or_else(|| cross_at(world, &m))
    {
        if !world.resource::<Fair>().quiet {
            errand(world, &d.who, c, "fair.sell_dear", 4.0);
        }
        dismiss(world, &d.seller);
    }
}

/// The last deal the player saw and hasn't pleaded.
fn seen_unpleaded(world: &World) -> Option<usize> {
    let f = world.get_resource::<Fair>()?;
    f.forestalled
        .iter()
        .rposition(|x| !x.pleaded && x.saw.iter().any(|s| s == PLAYER))
}

// --------------------------------------------------------------------------- the court

/// Two traders of the market to judge: alive, not party to it, not a witness.
fn judges_for(world: &mut World, m: &MarketDef, but: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for t in &m.traders {
        if out.len() >= 2 {
            break;
        }
        if but.contains(t) || barred(world, t) || !alive(world, t) {
            continue;
        }
        out.push(t.clone());
    }
    out
}

/// A plea at the market court: `kind` "short_weight" (the last purchase weighed short) or
/// "forestalling" (the last deal seen). The court sits an hour on.
pub fn plead(world: &mut World, kind: &str) -> Result<Plea, String> {
    world.get_resource_or_insert_with(Fair::default);
    if world.resource::<Fair>().open_plea().is_some() {
        return Err("The court has a plea before it already.".into());
    }
    let now = game_hours(world);
    let (defendant, about, what, market, witnesses) = match kind {
        "short_weight" => {
            let Some(i) = short_unpleaded(world) else {
                return Err("You've nothing weighed short to plead.".into());
            };
            let p = world.resource::<Fair>().purchases[i].clone();
            let what = assize_of(world, &p.item)
                .map(|a| a.name)
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| p.item.clone());
            (p.merchant, p.id, what, p.market, p.saw)
        }
        "forestalling" => {
            let Some(i) = seen_unpleaded(world) else {
                return Err("You saw nobody forestall.".into());
            };
            let x = world.resource::<Fair>().forestalled[i].clone();
            world.resource_mut::<Fair>().forestalled[i].pleaded = true;
            // The carrier who sold, and anyone else who saw.
            let mut w = vec![x.seller.clone()];
            w.extend(x.saw.iter().filter(|s| *s != PLAYER).cloned());
            (x.who, x.id, x.goods, x.market, w)
        }
        k => return Err(format!("No such plea: {k}.")),
    };
    let Some(m) = market_of(world, &market) else {
        return Err("There's no market here to plead at.".into());
    };
    // The steward presides: neither judge nor witness. Two traders judge: first those who saw
    // nothing of it; on a crowded square, those who saw it too. The nearest few of the rest
    // who saw it are heard.
    let steward = steward_of(world, &m);
    let mut but = vec![defendant.clone(), PLAYER.to_string(), steward.clone()];
    but.extend(witnesses.iter().cloned());
    let mut judges = judges_for(world, &m, &but);
    if judges.len() < 2 {
        // (The first who saw it, the carrier who sold on the road, is always heard.)
        let mut but = vec![defendant.clone(), PLAYER.to_string(), steward.clone()];
        but.extend(judges.iter().cloned());
        but.extend(witnesses.first().cloned());
        let more = judges_for(world, &m, &but);
        judges.extend(more.into_iter().take(2 - judges.len()));
    }
    let witnesses: Vec<String> = witnesses
        .into_iter()
        .filter(|w| *w != defendant && *w != steward && !judges.contains(w))
        .take(WITNESSES)
        .collect();
    let plea = {
        let mut f = world.resource_mut::<Fair>();
        let n = f.pleas.len() + 1;
        let plea = Plea {
            id: format!("{kind}_{n}"),
            kind: kind.into(),
            plaintiff: PLAYER.into(),
            defendant: defendant.clone(),
            about,
            what: what.clone(),
            market: m.id.clone(),
            opened_h: now,
            due_h: now + SUMMON_H,
            state: "summoned".into(),
            judges,
            witnesses,
            ..Default::default()
        };
        f.pleas.push(plea.clone());
        keep(&mut f.pleas);
        let line = format!(
            "pleaded {} against {defendant} at {}: the court at the cross at {}",
            kind.replace('_', " "),
            m.name,
            hour_words(plea.due_h)
        );
        f.note(line);
        plea
    };
    set_fact(world, &format!("fair_plea_{}", plea.id), json!("summoned"));
    // Summoned: the one pleaded against, the steward, the judges and the witnesses go to the
    // cross.
    if let Some(at) = cross_at(world, &m) {
        let mut all = vec![defendant, steward];
        all.extend(plea.judges.iter().cloned());
        all.extend(plea.witnesses.iter().cloned());
        for w in all {
            errand(world, &w, at, "fair.court", 2.4);
        }
    }
    Ok(plea)
}

/// The two agree before the court sits (a licence to agree): the price given back to the
/// player and the steward's fee paid; the plea ends. `who` the one pleaded against.
pub fn agree(world: &mut World, who: &str) -> Result<u64, String> {
    world.get_resource_or_insert_with(Fair::default);
    // Agreed with an open plea, or before any plea on a short purchase.
    let open = {
        let f = world.resource::<Fair>();
        f.pleas
            .iter()
            .rposition(|p| p.open() && p.state == "summoned" && p.defendant == who)
    };
    let back = AMERCE[0] / 2;
    if let Some(i) = open {
        let p = world.resource::<Fair>().pleas[i].clone();
        give(world, back);
        {
            let mut f = world.resource_mut::<Fair>();
            let x = &mut f.pleas[i];
            x.state = "agreed".into();
            x.sentence = "agreed".into();
            x.fine = back;
            x.sentence_words = format!("agreed before the court sat: {back} chits back");
            let line = format!(
                "{who} agreed before the court sat: {back} chits back, the steward's fee paid"
            );
            f.note(line);
        }
        set_fact(world, &format!("fair_plea_{}", p.id), json!("agreed"));
        end_court_errands(world, &p);
        return Ok(back);
    }
    let Some(i) = short_unpleaded(world) else {
        return Err("There's nothing to agree on.".into());
    };
    let p = world.resource::<Fair>().purchases[i].clone();
    if p.merchant != who {
        return Err("There's nothing to agree on.".into());
    }
    give(world, back);
    {
        let mut f = world.resource_mut::<Fair>();
        let n = f.pleas.len() + 1;
        let market = p.market.clone();
        f.pleas.push(Plea {
            id: format!("short_weight_{n}"),
            kind: "short_weight".into(),
            plaintiff: PLAYER.into(),
            defendant: who.into(),
            about: p.id,
            what: p.item.clone(),
            market,
            state: "agreed".into(),
            sentence: "agreed".into(),
            fine: back,
            sentence_words: format!("agreed without a plea: {back} chits back"),
            ..Default::default()
        });
        keep(&mut f.pleas);
        let line = format!("{who} made the short weight good: {back} chits back");
        f.note(line);
    }
    Ok(back)
}

fn end_court_errands(world: &mut World, p: &Plea) {
    let mut all = vec![p.defendant.clone()];
    all.extend(p.judges.iter().cloned());
    all.extend(p.witnesses.iter().cloned());
    if let Some(m) = market_of(world, &p.market) {
        let s = steward_of(world, &m);
        all.push(s);
    }
    for w in all {
        dismiss(world, &w);
    }
}

/// What the plea proves: short weight by the standard and one who saw it sold (or a fault
/// found before: the court knows the trader); forestalling by the carrier's word, or anyone's
/// who saw it besides the player.
fn proved(world: &mut World, p: &Plea, here: &[String]) -> bool {
    match p.kind.as_str() {
        "short_weight" => {
            let weighed_short = world
                .resource::<Fair>()
                .purchases
                .iter()
                .any(|x| x.id == p.about && x.weighed == "short");
            weighed_short
                && (p.witnesses.iter().any(|w| here.contains(w)) || faults(world, &p.defendant) > 0)
        }
        "forestalling" => p.witnesses.iter().any(|w| here.contains(w)),
        _ => false,
    }
}

fn court_step(world: &mut World, i: usize) {
    let now = game_hours(world);
    let real = real_now(world);
    let p = world.resource::<Fair>().pleas[i].clone();
    let Some(m) = market_of(world, &p.market) else {
        return;
    };
    let at = cross_at(world, &m);
    match p.state.as_str() {
        "summoned" => {
            if now >= p.due_h {
                let mut f = world.resource_mut::<Fair>();
                f.pleas[i].state = "sitting".into();
                f.pleas[i].gather_real = real;
                f.version += 1;
            }
        }
        "sitting" => {
            let steward = steward_of(world, &m);
            let mut wanted = vec![p.defendant.clone()];
            wanted.extend(p.judges.iter().cloned());
            wanted.extend(p.witnesses.iter().cloned());
            if !steward.is_empty() {
                wanted.push(steward.clone());
            }
            let here: Vec<String> = wanted
                .iter()
                .filter(|w| come(world, w, at, COME_M))
                .cloned()
                .collect();
            let waited = now >= p.due_h + WAIT_H || real - p.gather_real >= WAIT_S;
            if here.len() < wanted.iter().filter(|w| alive_now(world, w)).count() && !waited {
                return;
            }
            let ok = proved(world, &p, &here);
            let fault = if ok {
                faults(world, &p.defendant) + 1
            } else {
                0
            };
            let (sentence, fine, words) = sentence_of(&p, ok, fault);
            let witnesses_here: Vec<String> = p
                .witnesses
                .iter()
                .filter(|w| here.contains(w))
                .cloned()
                .collect();
            let judge = p.judges.iter().find(|j| here.contains(j)).cloned();
            {
                let mut f = world.resource_mut::<Fair>();
                let x = &mut f.pleas[i];
                x.state = "saying".into();
                x.proved = ok;
                x.fault = fault;
                x.sentence = sentence.into();
                x.fine = fine;
                x.sentence_words = words;
                f.current = Some(i);
                // The court, over each head in turn.
                let mut q = vec![
                    Say {
                        owner: steward.clone(),
                        node: "CourtOpens".into(),
                    },
                    Say {
                        owner: p.defendant.clone(),
                        node: if ok && fault > 1 {
                            "CourtOwns".into()
                        } else {
                            "CourtDenies".into()
                        },
                    },
                ];
                if p.kind == "short_weight" {
                    q.push(Say {
                        owner: steward.clone(),
                        node: "CourtWeighed".into(),
                    });
                }
                for w in &witnesses_here {
                    q.push(Say {
                        owner: w.clone(),
                        node: "CourtSaw".into(),
                    });
                }
                if let Some(j) = judge {
                    q.push(Say {
                        owner: j,
                        node: if ok { "CourtFinds" } else { "CourtNotProved" }.into(),
                    });
                }
                q.push(Say {
                    owner: steward,
                    node: "CourtSentence".into(),
                });
                f.queue.extend(q);
                f.next_say = f.next_say.max(real);
                f.version += 1;
            }
            set_fact(world, &format!("fair_plea_{}", p.id), json!("saying"));
        }
        "saying" => {
            if !world.resource::<Fair>().queue.is_empty() {
                return;
            }
            heard(world, i);
        }
        _ => {}
    }
}

fn alive_now(world: &mut World, who: &str) -> bool {
    !who.is_empty() && alive(world, who)
}

/// The assize's ladder: what the court gives for this fault.
fn sentence_of(p: &Plea, proved: bool, fault: u32) -> (&'static str, u64, String) {
    if !proved {
        return (
            "plaintiff_amerced",
            FALSE_PLEA,
            format!("nothing proved, and the plea costs its bringer {FALSE_PLEA} chits"),
        );
    }
    let nth = nth_words(fault);
    match (p.kind.as_str(), fault) {
        ("short_weight", 1 | 2) => {
            let fine = AMERCE[(fault - 1) as usize];
            (
                "amerced",
                fine,
                format!("{nth}, amerced {fine} chits to the buyer"),
            )
        }
        ("short_weight", 3) => (
            "pillory",
            0,
            format!("{nth}, an hour in the pillory with {} hung on them", p.what),
        ),
        ("short_weight", _) => (
            "barred",
            0,
            format!("{nth}, barred from the market {} days", BAR_DAYS as u32),
        ),
        ("forestalling", 1) => (
            "forfeit",
            AMERCE[0],
            format!(
                "{nth}, the {} forfeit and amerced {} chits to the one who brought it",
                p.what, AMERCE[0]
            ),
        ),
        ("forestalling", 2) => ("pillory", 0, format!("{nth}, an hour in the pillory")),
        _ => (
            "barred",
            0,
            format!("{nth}, barred from the market {} days", BAR_DAYS as u32),
        ),
    }
}

/// The court has spoken: the fine paid, the pillory, the bar.
fn heard(world: &mut World, i: usize) {
    let now = game_hours(world);
    let real = real_now(world);
    let p = world.resource::<Fair>().pleas[i].clone();
    let m = market_of(world, &p.market).unwrap_or_default();
    match p.sentence.as_str() {
        "plaintiff_amerced" => {
            let steward = steward_of(world, &m);
            let _ = pay(world, p.fine, &steward);
        }
        "amerced" | "forfeit" => give(world, p.fine),
        "pillory" => {
            if let Some(at) = pillory_at(world, &m) {
                errand(world, &p.defendant, at, "fair.pillory", 0.0);
            }
            let mut f = world.resource_mut::<Fair>();
            // Those at the court jeer, once the one sentenced is in it.
            let jeer: Vec<String> = p
                .judges
                .iter()
                .chain(p.witnesses.iter())
                .take(2)
                .cloned()
                .collect();
            f.pillory.push(Pilloried {
                who: p.defendant.clone(),
                plea: p.id.clone(),
                why: p.kind.replace('_', " "),
                market: p.market.clone(),
                until_h: now + PILLORY_H,
                until_real: real + PILLORY_S,
                jeer,
                jeered: false,
                done: false,
            });
            keep(&mut f.pillory);
        }
        "barred" => {
            world
                .resource_mut::<Fair>()
                .barred
                .insert(p.defendant.clone(), now + BAR_DAYS * 24.0);
            set_fact(
                world,
                &format!("fair_barred_{}", slug(&p.defendant)),
                json!(true),
            );
            if has_api(world, "rpg.bar") {
                let why = format!("barred from {} by the market court", m.name);
                let _ = call_api(
                    world,
                    "rpg.bar",
                    json!({"merchant": p.defendant, "days": BAR_DAYS, "why": why}),
                );
            }
        }
        _ => {}
    }
    if p.proved {
        let n = {
            let mut f = world.resource_mut::<Fair>();
            let n = f.faults.entry(p.defendant.clone()).or_insert(0);
            *n += 1;
            *n
        };
        set_fact(
            world,
            &format!("fair_faults_{}", slug(&p.defendant)),
            json!(n),
        );
    }
    {
        let mut f = world.resource_mut::<Fair>();
        f.pleas[i].state = "heard".into();
        f.current = None;
        let line = format!(
            "the market court on {}'s {}: {}",
            p.defendant,
            p.kind.replace('_', " "),
            p.sentence_words
        );
        f.note(line);
    }
    set_fact(world, &format!("fair_plea_{}", p.id), json!("heard"));
    set_fact(world, "fair_sentence", json!(p.sentence));
    // The word of what the court found goes round from those who were there.
    if p.proved {
        let mut holders = p.judges.clone();
        holders.extend(p.witnesses.iter().cloned());
        if !m.id.is_empty() {
            let steward = steward_of(world, &m);
            holders.push(steward);
        }
        holders.retain(|h| !h.is_empty() && *h != p.defendant);
        crate::rumour::court_word(
            world,
            format!("court_{}", p.id),
            &p.kind,
            &p.defendant,
            &p.what,
            m.place.clone(),
            &holders,
        );
    }
    // For the quests.
    crate::quest_world::push_event(
        world,
        crate::quest_world::StoryEvent {
            kind: "fair_heard".into(),
            actor: p.defendant.clone(),
            target: PLAYER.into(),
            item: p.sentence.clone(),
            place: p.market.clone(),
            amount: p.fine as f64,
            data: json!({"defendant": p.defendant, "sentence": p.sentence_words,
                         "kind": p.kind}),
            at: now,
        },
    );
    if p.sentence != "pillory" {
        end_court_errands(world, &p);
    } else {
        let mut others = p.judges.clone();
        others.extend(p.witnesses.iter().cloned());
        for w in others {
            dismiss(world, &w);
        }
    }
}

fn pillory_step(world: &mut World) {
    let now = game_hours(world);
    let real = real_now(world);
    let n = world.resource::<Fair>().pillory.len();
    for k in 0..n {
        let x = world.resource::<Fair>().pillory[k].clone();
        if !x.done && !x.jeered {
            let at = market_of(world, &x.market).and_then(|m| pillory_at(world, &m));
            let started = x.until_real - PILLORY_S;
            let there = come(world, &x.who, at, PILLORY_M);
            if there || real - started >= JEER_AFTER_S {
                // Put in it: head and hands through the board.
                if there && let (Some(at), Some(e)) = (at, entity_of(world, &x.who)) {
                    crate::quest_world::put_feet(world, e, at);
                }
                let mut f = world.resource_mut::<Fair>();
                f.pillory[k].jeered = true;
                for j in &x.jeer {
                    f.queue.push(Say {
                        owner: j.clone(),
                        node: "PilloryJeer".into(),
                    });
                }
            }
        }
        if x.done || (now < x.until_h && real < x.until_real) {
            continue;
        }
        dismiss(world, &x.who);
        let mut f = world.resource_mut::<Fair>();
        f.pillory[k].done = true;
        let line = format!("{} let out of the pillory", x.who);
        f.note(line);
    }
}

/// Someone put in the market's pillory by another court's sentence (bones.rs: false dice):
/// they walk to it, `jeer` jeer once they are in it, and they are let out after the hour.
pub(crate) fn pillory_put(world: &mut World, who: &str, why: &str, jeer: Vec<String>) -> bool {
    let Some(m) = market_of(world, "") else {
        return false;
    };
    let Some(at) = pillory_at(world, &m) else {
        return false;
    };
    errand(world, who, at, "fair.pillory", 0.0);
    let now = game_hours(world);
    let real = real_now(world);
    let mut f = world.get_resource_or_insert_with(Fair::default);
    f.pillory.push(Pilloried {
        who: who.into(),
        plea: String::new(),
        why: why.into(),
        market: m.id.clone(),
        until_h: now + PILLORY_H,
        until_real: real + PILLORY_S,
        jeer,
        jeered: false,
        done: false,
    });
    keep(&mut f.pillory);
    f.note(format!("{who} put in the pillory for {why}"));
    true
}

/// Someone in the pillory now.
pub fn in_pillory(world: &World, who: &str) -> bool {
    world
        .get_resource::<Fair>()
        .is_some_and(|f| f.pillory.iter().any(|x| !x.done && x.who == who))
}

// ----------------------------------------------------------------- the bell and bargains

fn bell_step(world: &mut World) {
    if world.resource::<Fair>().quiet {
        return;
    }
    let now = game_hours(world);
    let day = day_of(now);
    let hour = hour_of(now);
    for m in defs(world).markets {
        if m.bell <= 0.0 || hour < m.bell || hour > m.bell + 0.5 {
            continue;
        }
        if world.resource::<Fair>().rung.get(&m.id).copied() == Some(day) {
            continue;
        }
        ring(world, &m);
    }
}

/// The steward rings the market open.
fn ring(world: &mut World, m: &MarketDef) {
    let day = day_of(game_hours(world));
    let steward = steward_of(world, m);
    let mut f = world.resource_mut::<Fair>();
    f.rung.insert(m.id.clone(), day);
    if !steward.is_empty() {
        f.queue.push(Say {
            owner: steward,
            node: "MarketBell".into(),
        });
    }
    let line = format!("the bell: {} open", m.name);
    f.note(line);
}

fn haggled(world: &mut World, ev: &StoryEvent) {
    let me = player(world);
    if ev.actor.is_none() || ev.actor != me || ev.amount <= 0.0 {
        return;
    }
    let Some(t) = ev.target else {
        return;
    };
    let merchant = name_of(world, t);
    if merchant.is_empty() {
        return;
    }
    let now = game_hours(world);
    let mut f = world.resource_mut::<Fair>();
    match f.bargains.iter_mut().find(|b| b.merchant == merchant) {
        Some(b) => {
            // A saving long past is forgotten first.
            if now - b.last_h > BARGAIN_DAYS * 24.0 {
                b.saved = 0.0;
                b.count = 0;
            }
            b.saved += ev.amount;
            b.count += 1;
            b.last_h = now;
        }
        None => f.bargains.push(Bargain {
            merchant: merchant.clone(),
            saved: ev.amount,
            count: 1,
            last_h: now,
            said_day: -1,
        }),
    }
    keep(&mut f.bargains);
    let line = format!("beat {merchant} down {} chits", ev.amount);
    f.note(line);
}

/// A merchant beaten down lately says so when the player comes by (once a game day).
fn bargain_step(world: &mut World) {
    if world.resource::<Fair>().quiet {
        return;
    }
    let now = game_hours(world);
    let day = day_of(now);
    let Some(me) = player(world).and_then(|e| pos_of(world, e)) else {
        return;
    };
    let n = world.resource::<Fair>().bargains.len();
    for k in 0..n {
        let b = world.resource::<Fair>().bargains[k].clone();
        if b.said_day == day || b.saved < BARGAIN_CHITS || now - b.last_h > BARGAIN_DAYS * 24.0 {
            continue;
        }
        if where_is(world, &b.merchant).is_none_or(|p| flat(p, me) > BARGAIN_M) {
            continue;
        }
        let mut f = world.resource_mut::<Fair>();
        f.bargains[k].said_day = day;
        f.queue.push(Say {
            owner: b.merchant.clone(),
            node: "HardBargain".into(),
        });
    }
}

fn say_step(world: &mut World) {
    let real = real_now(world);
    let next = {
        let f = world.resource::<Fair>();
        if f.queue.is_empty() || real < f.next_say {
            return;
        }
        f.queue[0].clone()
    };
    {
        let mut f = world.resource_mut::<Fair>();
        f.queue.remove(0);
        f.next_say = real + SAY_S;
        f.version += 1;
    }
    if next.owner.is_empty() || !has_api(world, "story.bark") {
        return;
    }
    let owner = if next.owner == PLAYER {
        player(world).map(|e| json!(e.to_bits()))
    } else {
        Some(json!(next.owner))
    };
    if let Some(owner) = owner {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": FAIR_FILE, "node": next.node, "owner": owner}),
        );
    }
}

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Fair::default);
    if defs(world).is_empty() {
        return;
    }
    let evs: Vec<StoryEvent> = {
        let mut cursor = world.resource::<Fair>().cursor.clone();
        let evs = world
            .get_resource::<Messages<StoryEvent>>()
            .map(|m| cursor.read(m).cloned().collect())
            .unwrap_or_default();
        world.resource_mut::<Fair>().cursor = cursor;
        evs
    };
    for ev in &evs {
        match ev.kind.as_str() {
            "buy" => bought(world, ev),
            "haggled" => haggled(world, ev),
            _ => {}
        }
    }
    bell_step(world);
    forestall_step(world);
    let n = world.resource::<Fair>().pleas.len();
    for i in 0..n {
        if world.resource::<Fair>().pleas[i].open() {
            court_step(world, i);
        }
    }
    pillory_step(world);
    bargain_step(world);
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

/// The plea being said now, else the last.
fn plea_now(world: &World) -> Option<Plea> {
    let f = world.get_resource::<Fair>()?;
    f.current
        .and_then(|i| f.pleas.get(i))
        .or_else(|| f.pleas.last())
        .cloned()
}

fn who_words(who: &str) -> String {
    if who == PLAYER {
        "you".into()
    } else {
        who.to_string()
    }
}

/// Whether a merchant's shop is open now (`rpg.market`; true without it), and when it opens.
fn shop(world: &mut World, who: &str) -> (bool, String) {
    if barred(world, who) {
        return (false, "barred".into());
    }
    if !has_api(world, "rpg.market") {
        return (true, String::new());
    }
    match call_api(world, "rpg.market", json!({"merchant": who})) {
        Ok(r) if r["ok"] != false => {
            let open = r["open"].as_bool().unwrap_or(true);
            let opens = r["opens"]
                .as_f64()
                .map(hour_words)
                .or_else(|| r["opens"].as_str().map(str::to_string))
                .unwrap_or_default();
            (open, opens)
        }
        _ => (true, String::new()),
    }
}

/// `story_info("fair", owner, what)`. Of the player and the market: `can_weigh`,
/// `weigh_item`, `weighed`, `weighs`, `assize` (what it should weigh), `short_seller`,
/// `can_plead_short`, `can_plead_forestall`, `forestaller`, `goods`, `forestalled_at`,
/// `plea_open`, `plea_due`, `plea_kind`, `defendant`, `plaintiff`, `what`, `judges`,
/// `witnesses`, `sentence`, `sentence_words`, `fine`, `fault`, `proved`, `market_name`,
/// `bell`, `short_plea`, `short_sentence`, `forestall_plea`, `forestall_sentence`. Of the
/// speaker: `is_steward`, `pleaded_against`, `can_agree`, `sold_short`
/// (weighed short and unpleaded), `forestalled` (the deal the player saw), `saved` (what the
/// player beat them down lately), `bargains`, `shut`, `opens`, `barred`, `in_pillory`,
/// `faults`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Fair::default);
    let Some(e) = owner else {
        return global(world, what);
    };
    let me = name_of(world, e);
    match what {
        "is_steward" => {
            let ms = defs(world).markets;
            let mut yes = false;
            for m in ms {
                if steward_of(world, &m) == me {
                    yes = true;
                }
            }
            json!(yes)
        }
        "pleaded_against" => json!(
            world
                .resource::<Fair>()
                .pleas
                .iter()
                .any(|p| p.open() && p.defendant == me)
        ),
        "can_agree" => {
            let f = world.resource::<Fair>();
            let open = f
                .pleas
                .iter()
                .any(|p| p.state == "summoned" && p.defendant == me);
            let short = short_unpleaded(world)
                .is_some_and(|i| world.resource::<Fair>().purchases[i].merchant == me);
            json!(open || short)
        }
        "sold_short" => json!(
            short_unpleaded(world)
                .is_some_and(|i| world.resource::<Fair>().purchases[i].merchant == me)
        ),
        "forestalled" => json!(
            seen_unpleaded(world)
                .is_some_and(|i| world.resource::<Fair>().forestalled[i].who == me)
        ),
        "saved" | "bargains" => {
            let now = game_hours(world);
            let b = world
                .resource::<Fair>()
                .bargains
                .iter()
                .find(|b| b.merchant == me && now - b.last_h <= BARGAIN_DAYS * 24.0)
                .cloned();
            match (what, b) {
                ("saved", Some(b)) => json!(b.saved),
                ("bargains", Some(b)) => json!(b.count),
                _ => json!(0),
            }
        }
        "shut" => json!(!shop(world, &me).0),
        "opens" => json!(shop(world, &me).1),
        "barred" => json!(barred(world, &me)),
        "in_pillory" => json!(in_pillory(world, &me)),
        "faults" => json!(faults(world, &me)),
        _ => Json::Null,
    }
}

fn global(world: &mut World, what: &str) -> Json {
    let purchase = |world: &World, i: Option<usize>| {
        i.and_then(|i| world.get_resource::<Fair>()?.purchases.get(i).cloned())
    };
    match what {
        "can_weigh" => json!(to_weigh(world).is_some()),
        "weigh_item" => {
            let p = purchase(world, to_weigh(world));
            json!(
                p.and_then(|p| assize_of(world, &p.item).map(|a| a.name))
                    .unwrap_or_default()
            )
        }
        "weighed" | "weighs" | "assize" | "short_seller" => {
            let p = world
                .resource::<Fair>()
                .purchases
                .iter()
                .rev()
                .find(|p| !p.weighed.is_empty())
                .cloned();
            match (what, p) {
                ("weighed", Some(p)) => json!(p.weighed),
                ("weighs", Some(p)) => json!(weighs_words(p.weighs)),
                ("assize", Some(p)) => json!(
                    assize_of(world, &p.item)
                        .map(|a| a.weight)
                        .unwrap_or_default()
                ),
                ("short_seller", Some(p)) => json!(p.merchant),
                _ => json!(""),
            }
        }
        "can_plead_short" => json!(short_unpleaded(world).is_some()),
        "can_plead_forestall" => json!(seen_unpleaded(world).is_some()),
        "forestaller" | "goods" | "forestalled_at" => {
            let x = seen_unpleaded(world)
                .map(|i| world.resource::<Fair>().forestalled[i].clone())
                .or_else(|| world.resource::<Fair>().forestalled.last().cloned());
            match (what, x) {
                ("forestaller", Some(x)) => json!(x.who),
                ("goods", Some(x)) => json!(x.goods),
                ("forestalled_at", Some(x)) => json!(x.at_name),
                _ => json!(""),
            }
        }
        "plea_open" => json!(world.resource::<Fair>().open_plea().is_some()),
        // The plea about the last purchase weighed short, or the last deal the player saw: its
        // state ("" none yet) and sentence.
        "short_plea" | "short_sentence" | "forestall_plea" | "forestall_sentence" => {
            let f = world.resource::<Fair>();
            let (kind, about) = if what.starts_with("short") {
                (
                    "short_weight",
                    f.purchases
                        .iter()
                        .rev()
                        .find(|p| p.weighed == "short")
                        .map(|p| p.id),
                )
            } else {
                (
                    "forestalling",
                    f.forestalled
                        .iter()
                        .rev()
                        .find(|x| x.saw.iter().any(|s| s == PLAYER))
                        .map(|x| x.id),
                )
            };
            let plea = about.and_then(|a| {
                f.pleas
                    .iter()
                    .rev()
                    .find(|p| p.kind == kind && p.about == a)
            });
            match (what.ends_with("plea"), plea) {
                (true, Some(p)) => json!(p.state),
                (false, Some(p)) => json!(p.sentence),
                _ => json!(""),
            }
        }
        "plea_due" | "plea_kind" | "defendant" | "plaintiff" | "what" | "judges" | "witnesses"
        | "sentence" | "sentence_words" | "fine" | "fault" | "proved" => {
            let Some(p) = plea_now(world) else {
                return if matches!(what, "fine" | "fault") {
                    json!(0)
                } else if what == "proved" {
                    json!(false)
                } else {
                    json!("")
                };
            };
            match what {
                "plea_due" => json!(hour_words(p.due_h)),
                "plea_kind" => json!(p.kind),
                "defendant" => json!(p.defendant),
                "plaintiff" => json!(who_words(&p.plaintiff)),
                "what" => json!(p.what),
                "judges" => json!(crate::road::and_words(&p.judges)),
                "witnesses" => json!(crate::road::and_words(&p.witnesses)),
                "sentence" => json!(p.sentence),
                "sentence_words" => json!(p.sentence_words),
                "fine" => json!(p.fine),
                "fault" => json!(p.fault),
                _ => json!(p.proved),
            }
        }
        "market_name" | "bell" => {
            let m = defs(world).markets.into_iter().next().unwrap_or_default();
            match what {
                "market_name" => json!(m.name),
                _ => json!(hour_words(m.bell)),
            }
        }
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(f) = world.get_resource::<Fair>() else {
        return json!({"purchases": [], "forestalled": [], "pleas": [], "pillory": [],
                      "bargains": [], "faults": {}, "barred": {}, "notes": []});
    };
    json!({"purchases": f.purchases, "forestalled": f.forestalled, "pleas": f.pleas,
           "pillory": f.pillory, "bargains": f.bargains, "faults": f.faults,
           "barred": f.barred, "notes": f.notes, "current": f.current,
           "saying": !f.queue.is_empty()})
}

/// A save's market state put back (what isn't saved kept as it is).
pub fn restore(world: &mut World, saved: Fair) {
    let mut f = world.get_resource_or_insert_with(Fair::default);
    f.purchases = saved.purchases;
    f.forestalled = saved.forestalled;
    f.pleas = saved.pleas;
    f.pillory = saved.pillory;
    f.bargains = saved.bargains;
    f.faults = saved.faults;
    f.barred = saved.barred;
    f.rung = saved.rung;
    f.met = saved.met;
    f.sent = saved.sent;
    f.notes = saved.notes;
    f.next_id = saved.next_id;
    after_load(world);
}

pub fn after_load(world: &mut World) {
    if let Some(mut f) = world.get_resource_mut::<Fair>() {
        f.cursor = MessageCursor::default();
        f.queue.clear();
        f.current = None;
        // A plea being said when it was saved is said again.
        for p in f.pleas.iter_mut().filter(|p| p.state == "saying") {
            p.state = "sitting".into();
        }
    }
}

fn point(v: &Json) -> Option<DVec3> {
    let a: Vec<f64> = v.as_array()?.iter().filter_map(Json::as_f64).collect();
    (a.len() == 3).then(|| DVec3::new(a[0], a[1], a[2]))
}

pub fn register(app: &mut App) {
    app.init_resource::<Fair>();
    app.init_resource::<FairPlaces>();
    app.register_api(
        "story.fair",
        "Market day: the market court (piepowder), short weight, forestalling, the assize's \
         ladder, hard bargains. {act: \"weigh\"} weighs the player's last purchase against the \
         standard; {act: \"plead\", kind: \"short_weight\"|\"forestalling\"} brings a plea, the \
         court sitting at the cross an hour on; {act: \"agree\", who} a licence to agree; \
         {act: \"sit\"} brings the court's hour now; {act: \"bought\", merchant, item, count?} \
         a purchase (as the RPG's buy); {act: \"forestall\", who?} the deal now; {act: \
         \"ring\"} the bell; {act: \"fault\", who, n} sets a trader's faults; {act: \"at\", \
         cross?, pillory?, meet?, who?} moves the cross, pillory or a forestaller's spot (the \
         editor's); {act: \"quiet\", quiet} no bell, errands or bargains. Returns purchases, \
         deals, pleas, the pillory, bargains, faults and notes.",
        r#"{"act": "weigh"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Fair::default);
            let out = match s("act").as_str() {
                "weigh" => match weigh(world) {
                    Ok(p) => json!({"ok": true, "weighed": p.weighed,
                                    "weighs": weighs_words(p.weighs)}),
                    Err(why) => json!({"ok": false, "why": why}),
                },
                "plead" => match plead(world, &s("kind")) {
                    Ok(p) => json!({"ok": true, "id": p.id, "due": hour_words(p.due_h)}),
                    Err(why) => json!({"ok": false, "why": why}),
                },
                "agree" => match agree(world, &s("who")) {
                    Ok(back) => json!({"ok": true, "back": back}),
                    Err(why) => json!({"ok": false, "why": why}),
                },
                "sit" => {
                    let now = game_hours(world);
                    let mut f = world.resource_mut::<Fair>();
                    match f.open_plea() {
                        Some(i) if f.pleas[i].state == "summoned" => {
                            f.pleas[i].due_h = now;
                            json!({"ok": true})
                        }
                        _ => json!({"ok": false, "why": "No plea waits for the court."}),
                    }
                }
                "bought" => {
                    let merchant = s("merchant");
                    let ev = StoryEvent {
                        kind: "buy".into(),
                        actor: player(world),
                        target: crate::story::named(world, &merchant),
                        item: s("item"),
                        place: String::new(),
                        amount: args["count"].as_f64().unwrap_or(1.0),
                    };
                    bought(world, &ev);
                    json!({"ok": true})
                }
                "forestall" => {
                    let who = s("who");
                    let now = game_hours(world);
                    let d = defs(world)
                        .forestall
                        .into_iter()
                        .find(|d| who.is_empty() || d.who == who);
                    match d {
                        Some(d) => {
                            let spot = world
                                .get_resource::<FairPlaces>()
                                .and_then(|f| f.meet.get(&d.who).copied())
                                .or_else(|| place_at(world, &d.at));
                            meet(world, &d, spot, now);
                            let key = format!("{}>{}", d.who, d.seller);
                            world.resource_mut::<Fair>().met.insert(key, day_of(now));
                            json!({"ok": true})
                        }
                        None => json!({"ok": false, "why": "No forestaller."}),
                    }
                }
                "ring" => {
                    let m = market_of(world, &s("market"));
                    match m {
                        Some(m) => {
                            ring(world, &m);
                            json!({"ok": true})
                        }
                        None => json!({"ok": false, "why": "No market."}),
                    }
                }
                "fault" => {
                    let who = s("who");
                    let n = args["n"].as_u64().unwrap_or(0) as u32;
                    world.resource_mut::<Fair>().faults.insert(who.clone(), n);
                    set_fact(world, &format!("fair_faults_{}", slug(&who)), json!(n));
                    json!({"ok": true})
                }
                "at" => {
                    let market = market_of(world, &s("market"))
                        .map(|m| m.id)
                        .unwrap_or_default();
                    let mut fp = world.resource_mut::<FairPlaces>();
                    if let Some(p) = args.get("cross").and_then(point) {
                        fp.cross.insert(market.clone(), p);
                    }
                    if let Some(p) = args.get("pillory").and_then(point) {
                        fp.pillory.insert(market.clone(), p);
                    }
                    if let Some(p) = args.get("meet").and_then(point) {
                        fp.meet.insert(s("who"), p);
                    }
                    json!({"ok": true})
                }
                "quiet" => {
                    world.resource_mut::<Fair>().quiet = args["quiet"].as_bool().unwrap_or(true);
                    json!({"ok": true})
                }
                "" => json!({"ok": true}),
                other => return Err(format!("story.fair: no act \"{other}\"")),
            };
            let mut st = state(world);
            if let (Json::Object(o), Json::Object(extra)) = (&mut st, out) {
                o.extend(extra);
            }
            Ok(st)
        },
    );
}
