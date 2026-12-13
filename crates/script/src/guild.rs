//! The lodge (Round 57, research §62): a craft's own law in a town.
//!
//! * **The lodge** of the Makers' Compact (the wiki's craft guild) in a town: its hall, two
//!   wardens who are its searchers, its members and their shops. The player starts a
//!   foreign: neither joined nor free.
//! * **The ranks** follow the Compact's (the RPG's faction `makers_compact`, through
//!   `rpg.join`, `rpg.standing` and `rpg.promote` when they exist): joined as an apprentice;
//!   a journeyman by the lodge's first test (three questions of the craft and a piece made at
//!   its quality, one better if a question was missed, as Kingdom Come's smiths ask); a
//!   lodge member, free of the lodge and its mark, by redemption (two members vouch, the fee
//!   paid at the hall and the oath sworn) or patrimony (a fact an origin sets); a master by
//!   the masterpiece the wardens examine and keep. A failed piece costs a fee to try again.
//! * **Blank work**: what the player made and sold to a member before they were free is
//!   unmarked work. The lodge wants its fine; refused, or still owed when the searchers come
//!   by, the members' shops are barred to the player (`rpg.bar`).
//! * **The search** (York's searchers, London's burnings in Cheap): on the lodge's day the
//!   wardens walk the members' shops. A warden of the searched house stands aside. False work
//!   is found where it is kept if it lies open, or if the player told the searchers of it;
//!   it is seized, carried to the cross and burned with its maker made to stand by, the maker
//!   amerced (then more, then put out of the lodge), and the word goes round. A clean search
//!   of someone a bad word is going about starts a good one.
//! * **What the player learns of false work**: bought from whoever sells it on (the places
//!   file's `sold_by`), the seller can be got to name its maker, and the searchers told.
//! * **Belonging**: contracts posted at the hall (made and delivered for pay and standing,
//!   half if late); quarterage owed every week (two weeks unpaid and the freedom is lost, as
//!   Thomas Coly lost his in 1476); relief from the box when the player is down by
//!   misfortune, not their own folly, three times but not a fourth (the Ludlow Palmers).
//!
//! Defined by the places files' `guild` {lodges, false_work, orders}. Facts: guild_<lodge>_rank,
//! guild_<lodge>_vouched, guild_exam, guild_false_<id>, guild_order_<id>, guild_blank (owed).
//! Save key "guild".

use std::collections::HashMap;

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::StoryEvent;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::case::{PLAYER, has_api, hour_words, name_of, place_at, real_now, set_fact};
use crate::fair::{alive, come, day_of, dismiss, errand, give, hour_of, near, pay, slug};
use crate::quest_world::{StoryWorld, game_hours, player};

/// The lodge's talk (the examinations, the oath, the search, the burning).
pub const GUILD_FILE: &str = "dialogue/shared/lodge";
/// How near the hall, a searched shop or the cross counts as come.
pub const COME_M: f64 = 5.0;
/// How long the lodge waits for who's wanted: game hours, or real seconds.
pub const WAIT_H: f64 = 0.5;
pub const WAIT_S: f64 = 40.0;
/// Seconds between lines said over heads.
pub const SAY_S: f64 = 2.6;
/// Days the members' shops are barred to one who won't pay for blank work.
pub const BAR_DAYS: f64 = 7.0;
/// Days a maker put out of the lodge (a third fault) is barred.
pub const PUT_OUT_DAYS: f64 = 30.0;
/// False work found: the first and second fault's amercement.
pub const FALSE_FINE: [u64; 2] = [6, 12];
/// A crime this many game hours before going down makes it the player's own folly.
pub const FOLLY_H: f64 = 2.0;
/// The Compact's standing at each rank (factions.json `makers_compact`).
pub const RANKS: [&str; 5] = ["", "apprentice", "journeyman", "member", "master"];
const STANDING: [f64; 5] = [0.0, 0.0, 22.0, 45.0, 68.0];
const KEEP: usize = 24;

// ----------------------------------------------------------------------------- the defs

/// A piece the lodge asks for: its item, the least quality and how it's said.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PieceDef {
    pub item: String,
    pub quality: String,
    pub words: String,
}

/// A member's shop the searchers visit.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShopDef {
    pub who: String,
    pub at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LodgeDef {
    pub id: String,
    pub name: String,
    /// The RPG's faction it is a lodge of.
    pub faction: String,
    /// The RPG's crafts it governs ("smithing").
    pub crafts: Vec<String>,
    /// Where it meets (a place), and where false work burns.
    pub hall: String,
    pub cross: String,
    pub wardens: Vec<String>,
    pub members: Vec<String>,
    pub shops: Vec<ShopDef>,
    /// The journeyman's piece and the masterpiece.
    pub test: PieceDef,
    pub piece: PieceDef,
    /// Freedom by redemption: the fee, and how many members vouch.
    pub fee: u64,
    pub vouch: usize,
    /// To try a failed piece again.
    pub retry: u64,
    pub blank_fine: u64,
    /// Quarterage every `dues_days`; relief from the box, `relief_times` times.
    pub dues: u64,
    pub dues_days: f64,
    pub relief: u64,
    pub relief_times: u32,
    /// The search: every so many days (counted from day 0) at its hour.
    pub search_every: i64,
    pub search_hour: f64,
}

/// Work made false, kept where the searchers may find it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FalseDef {
    pub id: String,
    pub lodge: String,
    pub who: String,
    pub what: String,
    pub item: String,
    pub at: String,
    /// Only found if the searchers are told of it.
    pub hidden: bool,
    /// Who sells it on, and can name its maker.
    pub sold_by: Vec<String>,
    /// What's wrong with it, as the buyer finds it.
    pub flaw: String,
}

/// A contract posted at the hall.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OrderDef {
    pub id: String,
    pub lodge: String,
    pub who: String,
    pub item: String,
    pub quality: String,
    pub count: u32,
    pub pays: u64,
    pub days: f64,
    pub words: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildDefs {
    pub lodges: Vec<LodgeDef>,
    pub false_work: Vec<FalseDef>,
    pub orders: Vec<OrderDef>,
}

impl GuildDefs {
    pub fn extend(&mut self, o: GuildDefs) {
        self.lodges.extend(o.lodges);
        self.false_work.extend(o.false_work);
        self.orders.extend(o.orders);
    }

    pub fn is_empty(&self) -> bool {
        self.lodges.is_empty()
    }
}

fn defs(world: &World) -> GuildDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.guild.clone())
        .unwrap_or_default()
}

fn lodge_of(world: &World, id: &str) -> Option<LodgeDef> {
    let d = defs(world);
    d.lodges
        .iter()
        .find(|l| l.id == id)
        .or_else(|| d.lodges.first().filter(|_| id.is_empty()))
        .cloned()
}

/// The lodge governing a craft.
fn lodge_for_craft(world: &World, craft: &str) -> Option<LodgeDef> {
    defs(world)
        .lodges
        .into_iter()
        .find(|l| l.crafts.iter().any(|c| c == craft))
}

/// The lodges `who` belongs to (a member or a warden).
fn lodges_of(world: &World, who: &str) -> Vec<LodgeDef> {
    defs(world)
        .lodges
        .into_iter()
        .filter(|l| l.members.iter().chain(&l.wardens).any(|m| m == who))
        .collect()
}

// ----------------------------------------------------------------------------- the state

/// Something the player made (the RPG's `craft`, its quality from `rpg.events`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Made {
    pub item: String,
    pub quality: String,
    pub craft: String,
    pub wild: bool,
    pub h: f64,
    /// Sold to (a merchant), or "" still held.
    pub sold_to: String,
    /// Given up (to the lodge, or an order).
    pub gone: bool,
}

/// The player in a lodge.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Member {
    pub lodge: String,
    /// "" (a foreign), apprentice, journeyman, member, master.
    pub rank: String,
    /// How the last rank came: joined, test, redemption, patrimony, masterpiece.
    pub by: String,
    pub since_h: f64,
    /// Quarterage paid up to (game hours).
    pub paid_to_h: f64,
    pub vouched: Vec<String>,
    /// The test's questions: asked, and how many were missed.
    pub asked: bool,
    pub missed: u32,
    /// Pieces failed, and whether the fee to try again is paid.
    pub tries: u32,
    pub retry_paid: bool,
    pub relief_n: u32,
    pub relief_owed: u64,
    /// Why relief was refused the last time ("folly", "fourth").
    pub relief_no: String,
    /// Why the freedom was lost ("dues").
    pub lost: String,
}

impl Member {
    pub fn rank_n(&self) -> usize {
        rank_n(&self.rank)
    }
}

pub fn rank_n(rank: &str) -> usize {
    RANKS.iter().position(|r| *r == rank).unwrap_or(0)
}

/// Work the player sold unmarked to a member.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Blank {
    pub id: u32,
    pub lodge: String,
    pub merchant: String,
    pub item: String,
    pub h: f64,
    /// sold (the fine owed), paid, barred.
    pub state: String,
}

/// A shop the searchers come to.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stop {
    pub who: String,
    pub place: String,
    /// The warden who searches here, and one who stands aside (of this house).
    pub searcher: String,
    pub aside: String,
    /// False work kept here (its id).
    pub false_id: String,
    /// "" not yet, clean, found, hidden (false work there the searchers missed).
    pub state: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Search {
    pub id: String,
    pub lodge: String,
    pub day: i64,
    /// going, saying, burning, burnt, done.
    pub state: String,
    pub wardens: Vec<String>,
    pub stops: Vec<Stop>,
    pub i: usize,
    /// When walking to this stop (or the cross) began, real seconds and game hours.
    pub walk_real: f64,
    pub walk_h: f64,
    pub found: Vec<String>,
}

/// What the player knows of a piece of false work.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FalseState {
    /// "", bought, named, told, found, burnt.
    pub state: String,
    pub bought_from: String,
    pub told_to: String,
}

/// A piece before the wardens.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Exam {
    pub lodge: String,
    /// test, piece.
    pub kind: String,
    pub item: String,
    pub quality: String,
    pub need: String,
    /// gathering, saying, done.
    pub state: String,
    pub passed: bool,
    pub gather_real: f64,
    pub h: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OrderState {
    pub id: String,
    /// taken, done.
    pub state: String,
    pub due_h: f64,
    pub late: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Say {
    pub owner: String,
    pub node: String,
}

#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Guild {
    pub made: Vec<Made>,
    pub members: Vec<Member>,
    pub blanks: Vec<Blank>,
    pub searches: Vec<Search>,
    pub falses: HashMap<String, FalseState>,
    /// False work found, by maker.
    pub faults: HashMap<String, u32>,
    pub orders: Vec<OrderState>,
    pub exam: Option<Exam>,
    /// The last exam done (what the talk reads after).
    pub last_exam: Option<Exam>,
    pub last_crime_h: Option<f64>,
    /// The day each lodge was last searched.
    pub searched: HashMap<String, i64>,
    /// Who the last searches found clean.
    pub clean: Vec<String>,
    pub notes: Vec<String>,
    pub next_id: u32,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    #[serde(skip)]
    pub cursor: MessageCursor<StoryEvent>,
    /// No search on its own day (the editor's shots).
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Guild {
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

    pub fn member(&self, lodge: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.lodge == lodge)
    }

    fn member_mut(&mut self, lodge: &str) -> &mut Member {
        if let Some(i) = self.members.iter().position(|m| m.lodge == lodge) {
            return &mut self.members[i];
        }
        self.members.push(Member {
            lodge: lodge.to_string(),
            ..Default::default()
        });
        self.members.last_mut().expect("just pushed")
    }

    /// The search going now.
    pub fn going(&self) -> Option<usize> {
        self.searches.iter().rposition(|s| s.state != "done")
    }
}

fn keep<T>(v: &mut Vec<T>) {
    while v.len() > KEEP {
        v.remove(0);
    }
}

// ----------------------------------------------------------------------------- the helpers

/// Points the editor's shots put in for a lodge's hall and cross and the shops (its yard is not
/// the Valley's).
#[derive(Resource, Clone, Debug, Default)]
pub struct GuildPlaces {
    pub hall: HashMap<String, DVec3>,
    pub cross: HashMap<String, DVec3>,
    pub shops: HashMap<String, DVec3>,
}

fn hall_at(world: &mut World, l: &LodgeDef) -> Option<DVec3> {
    if let Some(p) = world
        .get_resource::<GuildPlaces>()
        .and_then(|g| g.hall.get(&l.id).copied())
    {
        return Some(p);
    }
    place_at(world, &l.hall)
}

fn cross_at(world: &mut World, l: &LodgeDef) -> Option<DVec3> {
    if let Some(p) = world
        .get_resource::<GuildPlaces>()
        .and_then(|g| g.cross.get(&l.id).copied())
    {
        return Some(p);
    }
    place_at(world, &l.cross).or_else(|| hall_at(world, l))
}

fn stop_at(world: &mut World, s: &Stop) -> Option<DVec3> {
    if let Some(p) = world
        .get_resource::<GuildPlaces>()
        .and_then(|g| g.shops.get(&s.who).copied())
    {
        return Some(p);
    }
    place_at(world, &s.place)
}

fn quality_n(q: &str) -> i32 {
    match q.trim().to_ascii_lowercase().as_str() {
        "fine" => 1,
        "masterwork" => 2,
        _ => 0,
    }
}

fn quality_name(n: i32) -> &'static str {
    ["Common", "Fine", "Masterwork"][n.clamp(0, 2) as usize]
}

fn bare(item: &str) -> String {
    item.strip_prefix("item.").unwrap_or(item).to_string()
}

/// "an arming sword" for an item id, from the piece's words else the id.
fn item_words(item: &str) -> String {
    let n = bare(item).replace('_', " ");
    let a = if n.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    };
    format!("{a} {n}")
}

fn piece_words(p: &PieceDef) -> String {
    if p.words.is_empty() {
        item_words(&p.item)
    } else {
        p.words.clone()
    }
}

fn rank_of(world: &World, lodge: &str) -> usize {
    world
        .get_resource::<Guild>()
        .and_then(|g| g.member(lodge).map(Member::rank_n))
        .unwrap_or(0)
}

fn rank_facts(world: &mut World, lodge: &str) {
    let (rank, vouched) = world
        .get_resource::<Guild>()
        .and_then(|g| g.member(lodge).cloned())
        .map(|m| (m.rank, m.vouched.len()))
        .unwrap_or_default();
    set_fact(world, &format!("guild_{}_rank", slug(lodge)), json!(rank));
    set_fact(
        world,
        &format!("guild_{}_vouched", slug(lodge)),
        json!(vouched),
    );
}

/// Sets the player's rank, and the RPG's faction to match (join, standing, promote).
fn set_rank(world: &mut World, l: &LodgeDef, to: usize, by: &str) {
    let now = game_hours(world);
    let from = rank_of(world, &l.id);
    {
        let mut g = world.resource_mut::<Guild>();
        let m = g.member_mut(&l.id);
        m.rank = RANKS[to.min(4)].to_string();
        m.by = by.to_string();
        m.since_h = now;
        if to >= 3 && from < 3 {
            m.paid_to_h = now + l.dues_days.max(1.0) * 24.0;
            m.lost.clear();
        }
        let line = format!("{}: {} ({by})", l.name, RANKS[to.min(4)]);
        g.note(line);
    }
    if !l.faction.is_empty() {
        if from == 0 && to >= 1 && has_api(world, "rpg.join") {
            let _ = call_api(world, "rpg.join", json!({"faction": l.faction}));
        }
        if to > from {
            let add = STANDING[to.min(4)] - STANDING[from.min(4)];
            if add > 0.0 && has_api(world, "rpg.standing") {
                let _ = call_api(world, "rpg.standing", json!({"key": l.faction, "add": add}));
            }
            if has_api(world, "rpg.promote") {
                for _ in from.max(1)..to {
                    let _ = call_api(
                        world,
                        "rpg.promote",
                        json!({"faction": l.faction, "force": true}),
                    );
                }
            }
        }
    }
    rank_facts(world, &l.id);
    crate::quest_world::push_event(
        world,
        crate::quest_world::StoryEvent {
            kind: "lodge_rank".into(),
            actor: PLAYER.into(),
            target: l.id.clone(),
            item: RANKS[to.min(4)].into(),
            data: json!({"rank": RANKS[to.min(4)], "by": by, "lodge": l.name}),
            at: now,
            ..Default::default()
        },
    );
}

/// The best held piece of `item` the player made (not sold or given up), its index.
fn held(world: &World, item: &str) -> Option<usize> {
    let g = world.get_resource::<Guild>()?;
    let item = bare(item);
    g.made
        .iter()
        .enumerate()
        .filter(|(_, m)| m.item == item && m.sold_to.is_empty() && !m.gone)
        .max_by_key(|(_, m)| quality_n(&m.quality))
        .map(|(i, _)| i)
}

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

fn queue(world: &mut World, says: Vec<Say>) {
    let real = real_now(world);
    let mut g = world.resource_mut::<Guild>();
    g.queue
        .extend(says.into_iter().filter(|s| !s.owner.is_empty()));
    g.next_say = g.next_say.max(real);
    g.version += 1;
}

fn say(owner: &str, node: &str) -> Say {
    Say {
        owner: owner.to_string(),
        node: node.to_string(),
    }
}

/// The wardens of a lodge who are alive, in order.
fn wardens(world: &mut World, l: &LodgeDef) -> Vec<String> {
    l.wardens
        .iter()
        .filter(|w| alive(world, w))
        .cloned()
        .collect()
}

/// Whether `warden` must stand aside from searching `who`'s house (it is theirs, or their kin's).
fn of_the_house(world: &mut World, warden: &str, who: &str) -> bool {
    warden == who || crate::rumour::same_home(world, warden, who)
}

// --------------------------------------------------------------------------- made and sold

/// The RPG's `craft` by the player: what was made, its quality from the RPG's own log.
fn made(world: &mut World, ev: &StoryEvent) {
    if ev.actor.is_some() && ev.actor != player(world) {
        return;
    }
    let item = bare(&ev.item);
    let (mut quality, mut craft, mut wild) = ("Common".to_string(), String::new(), false);
    if has_api(world, "rpg.events")
        && let Ok(r) = call_api(world, "rpg.events", json!({"last": 12}))
    {
        for row in r["last"].as_array().into_iter().flatten() {
            let c = &row["event"]["Crafted"];
            if c.is_object() && c["item"].as_str().is_some_and(|i| bare(i) == item) {
                quality = c["quality"].as_str().unwrap_or("Common").to_string();
                craft = c["craft"].as_str().unwrap_or_default().to_string();
                wild = c["wild"].as_bool().unwrap_or(false);
                break;
            }
        }
    }
    if craft.is_empty() {
        // Without the RPG's log: the station says which craft (an anvil is smithing).
        craft = match ev.place.as_str() {
            p if p.contains("anvil") || p.contains("smelter") => "smithing",
            p if p.contains("rack") || p.contains("workbench") => "leatherwork",
            p if p.contains("bench") => "alchemy",
            p if p.contains("fire") || p.contains("kitchen") => "cooking",
            _ => "",
        }
        .to_string();
    }
    let now = game_hours(world);
    let n = ev.amount.max(1.0) as usize;
    let mut g = world.resource_mut::<Guild>();
    for _ in 0..n.min(12) {
        g.made.push(Made {
            item: item.clone(),
            quality: quality.clone(),
            craft: craft.clone(),
            wild,
            h: now,
            ..Default::default()
        });
    }
    while g.made.len() > 48 {
        g.made.remove(0);
    }
    g.version += 1;
}

/// The RPG's `sell` by the player: a piece of their own work sold to a member before they were
/// free is blank work.
fn sold(world: &mut World, ev: &StoryEvent) {
    if ev.actor.is_some() && ev.actor != player(world) {
        return;
    }
    let item = bare(&ev.item);
    let merchant = ev.target.map(|e| name_of(world, e)).unwrap_or_default();
    let Some(i) = held(world, &item) else {
        return;
    };
    let craft = {
        let mut g = world.resource_mut::<Guild>();
        g.made[i].sold_to = if merchant.is_empty() {
            "?".into()
        } else {
            merchant.clone()
        };
        g.version += 1;
        g.made[i].craft.clone()
    };
    let Some(l) = lodge_for_craft(world, &craft) else {
        return;
    };
    let member = l.members.iter().chain(&l.wardens).any(|m| *m == merchant);
    if !member || rank_of(world, &l.id) >= 3 {
        return;
    }
    let now = game_hours(world);
    {
        let mut g = world.resource_mut::<Guild>();
        let id = g.id();
        g.blanks.push(Blank {
            id,
            lodge: l.id.clone(),
            merchant: merchant.clone(),
            item: item.clone(),
            h: now,
            state: "sold".into(),
        });
        keep(&mut g.blanks);
        g.note(format!(
            "blank work: {} sold to {merchant}",
            item_words(&item)
        ));
    }
    queue(world, vec![say(&merchant, "BlankSold")]);
    blank_fact(world);
    quest_event(
        world,
        "lodge_blank",
        &merchant,
        json!({"merchant": merchant, "what": item_words(&item), "lodge": l.name,
               "fine": l.blank_fine}),
    );
}

fn blank_owed(world: &World) -> Option<Blank> {
    world
        .get_resource::<Guild>()?
        .blanks
        .iter()
        .find(|b| b.state == "sold")
        .cloned()
}

fn blank_fact(world: &mut World) {
    let n = world
        .get_resource::<Guild>()
        .map(|g| g.blanks.iter().filter(|b| b.state == "sold").count())
        .unwrap_or(0);
    set_fact(world, "guild_blank", json!(n));
}

/// The fine for blank work paid, or refused: the members' shops are barred to the player.
pub fn fine(world: &mut World, pay_it: bool) -> Result<String, String> {
    let b = blank_owed(world).ok_or("You owe the lodge nothing.")?;
    let l = lodge_of(world, &b.lodge).ok_or("No lodge.")?;
    let to = wardens(world, &l).first().cloned().unwrap_or_default();
    if pay_it {
        pay(world, l.blank_fine, &to)?;
        let mut g = world.resource_mut::<Guild>();
        if let Some(x) = g.blanks.iter_mut().find(|x| x.id == b.id) {
            x.state = "paid".into();
        }
        g.note(format!("paid {} for blank work", l.blank_fine));
        blank_fact(world);
        return Ok("paid".into());
    }
    bar_blank(world, &l);
    Ok("barred".into())
}

/// Every unpaid blank: the members' shops barred to the player.
fn bar_blank(world: &mut World, l: &LodgeDef) {
    let owed: Vec<u32> = world
        .resource::<Guild>()
        .blanks
        .iter()
        .filter(|b| b.state == "sold" && b.lodge == l.id)
        .map(|b| b.id)
        .collect();
    if owed.is_empty() {
        return;
    }
    if has_api(world, "rpg.bar") {
        let mut shops: Vec<String> = Vec::new();
        for m in l.members.iter().chain(&l.wardens) {
            if !shops.contains(m) {
                shops.push(m.clone());
            }
        }
        for m in shops {
            let _ = call_api(
                world,
                "rpg.bar",
                json!({"merchant": m, "days": BAR_DAYS,
                       "why": format!("won't deal with you: blank work, sold against {}", l.name)}),
            );
        }
    }
    {
        let mut g = world.resource_mut::<Guild>();
        for b in g.blanks.iter_mut().filter(|b| owed.contains(&b.id)) {
            b.state = "barred".into();
        }
        g.note(format!("{}'s shops barred: blank work unpaid", l.name));
    }
    blank_fact(world);
}

// ------------------------------------------------------------------------------ the ranks

/// Joined at the lodge (an apprentice; a journeyman at once by patrimony).
pub fn join(world: &mut World, lodge: &str) -> Result<String, String> {
    let l = lodge_of(world, lodge).ok_or("There's no lodge here.")?;
    if rank_of(world, &l.id) >= 1 {
        return Err("You're of the lodge already.".into());
    }
    let fact = format!("guild_{}_patrimony", slug(&l.id));
    let patrimony = world
        .get_resource::<crate::story::StoryFacts>()
        .and_then(|f| f.values.get(&fact).cloned())
        .is_some_and(|v| {
            v.as_bool() == Some(true)
                || v.as_f64().is_some_and(|n| n > 0.0)
                || v.as_str().is_some_and(|s| !s.is_empty())
        });
    if patrimony {
        set_rank(world, &l, 2, "patrimony");
        return Ok("journeyman".into());
    }
    set_rank(world, &l, 1, "joined");
    Ok("apprentice".into())
}

/// One of the test's questions answered.
pub fn answer(world: &mut World, lodge: &str, right: bool) {
    let Some(l) = lodge_of(world, lodge) else {
        return;
    };
    let mut g = world.resource_mut::<Guild>();
    let m = g.member_mut(&l.id);
    m.asked = true;
    if !right {
        m.missed += 1;
    }
    g.version += 1;
}

/// The test's questions put again (a new try).
pub fn ask_again(world: &mut World, lodge: &str) {
    if let Some(l) = lodge_of(world, lodge) {
        let mut g = world.resource_mut::<Guild>();
        let m = g.member_mut(&l.id);
        m.asked = false;
        m.missed = 0;
    }
}

/// What a piece must be: its quality, one better for a missed question (the test only).
fn need_of(world: &World, l: &LodgeDef, kind: &str) -> String {
    let (p, missed) = if kind == "test" {
        let missed = world
            .get_resource::<Guild>()
            .and_then(|g| g.member(&l.id).map(|m| m.missed))
            .unwrap_or(0);
        (&l.test, missed)
    } else {
        (&l.piece, 0)
    };
    let base = quality_n(&p.quality);
    quality_name(base + i32::from(missed > 0)).to_string()
}

/// The player shows the wardens a piece ("test" for journeyman, "piece" the masterpiece).
pub fn show(world: &mut World, lodge: &str, kind: &str) -> Result<Exam, String> {
    let l = lodge_of(world, lodge).ok_or("There's no lodge here.")?;
    if world.resource::<Guild>().exam.is_some() {
        return Err("The wardens have a piece before them already.".into());
    }
    let rank = rank_of(world, &l.id);
    let def = match kind {
        "test" => {
            if rank != 1 {
                return Err(if rank == 0 {
                    "Join the lodge first.".into()
                } else {
                    "You've passed the lodge's test.".into()
                });
            }
            let asked = world
                .resource::<Guild>()
                .member(&l.id)
                .is_some_and(|m| m.asked);
            if !asked {
                return Err("The wardens' questions first.".into());
            }
            l.test.clone()
        }
        "piece" => {
            if rank < 3 {
                return Err("A masterpiece is for a member of the lodge.".into());
            }
            if rank >= 4 {
                return Err("You're a master already.".into());
            }
            l.piece.clone()
        }
        _ => return Err(format!("No piece \"{kind}\".")),
    };
    let i = held(world, &def.item)
        .ok_or_else(|| format!("Bring {} of your own make.", piece_words(&def)))?;
    let (tries, paid) = world
        .resource::<Guild>()
        .member(&l.id)
        .map(|m| (m.tries, m.retry_paid))
        .unwrap_or_default();
    let ws = wardens(world, &l);
    if tries > 0 && !paid {
        pay(
            world,
            l.retry,
            ws.first().map(String::as_str).unwrap_or_default(),
        )
        .map_err(|_| format!("Another try is {} chits to the lodge.", l.retry))?;
        world.resource_mut::<Guild>().member_mut(&l.id).retry_paid = true;
    }
    let made = world.resource::<Guild>().made[i].clone();
    let exam = Exam {
        lodge: l.id.clone(),
        kind: kind.into(),
        item: made.item.clone(),
        quality: made.quality.clone(),
        need: need_of(world, &l, kind),
        state: "gathering".into(),
        passed: false,
        gather_real: real_now(world),
        h: game_hours(world),
    };
    if let Some(at) = hall_at(world, &l) {
        for (n, w) in ws.iter().enumerate() {
            errand(
                world,
                w,
                at,
                "the lodge's examination",
                1.2 + n as f64 * 0.6,
            );
        }
    }
    {
        let mut g = world.resource_mut::<Guild>();
        g.exam = Some(exam.clone());
        g.note(format!(
            "{} shown: {} {}",
            if kind == "test" {
                "test piece"
            } else {
                "masterpiece"
            },
            made.quality,
            item_words(&made.item)
        ));
    }
    set_fact(world, "guild_exam", json!("gathering"));
    Ok(exam)
}

fn exam_step(world: &mut World) {
    let Some(x) = world.resource::<Guild>().exam.clone() else {
        return;
    };
    let Some(l) = lodge_of(world, &x.lodge) else {
        world.resource_mut::<Guild>().exam = None;
        return;
    };
    let real = real_now(world);
    let now = game_hours(world);
    match x.state.as_str() {
        "gathering" => {
            let at = hall_at(world, &l);
            let ws = wardens(world, &l);
            let here = ws.iter().filter(|w| come(world, w, at, COME_M)).count();
            let waited = real - x.gather_real >= WAIT_S || now - x.h >= WAIT_H;
            if here < ws.len() && !waited {
                return;
            }
            let passed = quality_n(&x.quality) >= quality_n(&x.need);
            let first = ws.first().cloned().unwrap_or_default();
            let second = ws.get(1).cloned().unwrap_or_else(|| first.clone());
            let missed = world
                .resource::<Guild>()
                .member(&l.id)
                .map(|m| m.missed)
                .unwrap_or(0);
            let mut q = vec![say(&first, "ExamOpens"), say(&first, "ExamLooks")];
            q.push(say(&second, "ExamLooks2"));
            if x.kind == "test" && missed > 0 {
                q.push(say(&second, "ExamMissed"));
            }
            q.push(say(
                &first,
                if passed { "ExamPassed" } else { "ExamFailed" },
            ));
            {
                let mut g = world.resource_mut::<Guild>();
                if let Some(e) = g.exam.as_mut() {
                    e.state = "saying".into();
                    e.passed = passed;
                }
                g.last_exam = g.exam.clone();
            }
            queue(world, q);
            set_fact(world, "guild_exam", json!("saying"));
        }
        "saying" => {
            if !world.resource::<Guild>().queue.is_empty() {
                return;
            }
            judged(world, &l, &x);
        }
        _ => {}
    }
}

fn judged(world: &mut World, l: &LodgeDef, x: &Exam) {
    {
        let mut g = world.resource_mut::<Guild>();
        let mut done = x.clone();
        done.state = "done".into();
        g.exam = None;
        g.last_exam = Some(done);
        let m = g.member_mut(&l.id);
        m.retry_paid = false;
        if x.passed {
            m.tries = 0;
        } else {
            m.tries += 1;
        }
    }
    if x.passed {
        if x.kind == "piece" {
            // The masterpiece stays with the lodge.
            if let Some(i) = held(world, &x.item) {
                world.resource_mut::<Guild>().made[i].gone = true;
            }
            if has_api(world, "rpg.take") {
                let _ = call_api(world, "rpg.take", json!({"item": x.item, "count": 1}));
            }
            set_rank(world, l, 4, "masterpiece");
        } else {
            set_rank(world, l, 2, "test");
        }
    } else {
        let line = format!("{} failed: {} wanted, {} shown", x.kind, x.need, x.quality);
        world.resource_mut::<Guild>().note(line);
        if x.kind == "test" {
            ask_again(world, &l.id);
        }
    }
    let state = if x.passed { "passed" } else { "failed" };
    set_fact(world, "guild_exam", json!(state));
    let ws = wardens(world, l);
    for w in ws {
        dismiss(world, &w);
    }
    quest_event(
        world,
        "lodge_exam",
        PLAYER,
        json!({"kind": x.kind, "passed": x.passed, "quality": x.quality, "need": x.need,
               "lodge": l.name}),
    );
}

/// Whether `who` will vouch for the player, and why not ("" yes; stranger, blank, foreign,
/// vouched).
pub fn vouch_why(world: &mut World, lodge: &str, who: &str) -> String {
    let Some(l) = lodge_of(world, lodge) else {
        return "foreign".into();
    };
    if !l.members.iter().chain(&l.wardens).any(|m| m == who) {
        return "foreign".into();
    }
    if world
        .resource::<Guild>()
        .member(&l.id)
        .is_some_and(|m| m.vouched.iter().any(|v| v == who))
    {
        return "vouched".into();
    }
    if world
        .resource::<Guild>()
        .blanks
        .iter()
        .any(|b| b.merchant == who && b.state != "paid")
    {
        return "blank".into();
    }
    let known = crate::story::named(world, who)
        .and_then(|e| crate::standing::regard_of(world, e))
        .is_some_and(|r| r.tier >= engine_world::RegardTier::Known);
    if !known {
        return "stranger".into();
    }
    String::new()
}

pub fn vouch(world: &mut World, lodge: &str, who: &str) -> Result<usize, String> {
    let l = lodge_of(world, lodge).ok_or("There's no lodge here.")?;
    let why = vouch_why(world, &l.id, who);
    if !why.is_empty() {
        return Err(why);
    }
    let n = {
        let mut g = world.resource_mut::<Guild>();
        let m = g.member_mut(&l.id);
        m.vouched.push(who.to_string());
        let n = m.vouched.len();
        g.note(format!("{who} vouches ({n} of {})", l.vouch));
        n
    };
    rank_facts(world, &l.id);
    Ok(n)
}

/// The freedom by redemption: vouched for, the fee paid at the hall, the oath sworn.
pub fn free(world: &mut World, lodge: &str) -> Result<String, String> {
    let l = lodge_of(world, lodge).ok_or("There's no lodge here.")?;
    let rank = rank_of(world, &l.id);
    if rank >= 3 {
        return Err("You're free of the lodge already.".into());
    }
    if rank < 2 {
        return Err("A journeyman first: the lodge's test.".into());
    }
    let n = world
        .resource::<Guild>()
        .member(&l.id)
        .map(|m| m.vouched.len())
        .unwrap_or(0);
    if n < l.vouch {
        return Err(format!(
            "{} of the lodge must vouch for you. {} have.",
            l.vouch, n
        ));
    }
    if blank_owed(world).is_some_and(|b| b.lodge == l.id) {
        return Err("Pay for your blank work first.".into());
    }
    let ws = wardens(world, &l);
    // A freedom lost for dues is had back for the dues.
    let lost = world
        .resource::<Guild>()
        .member(&l.id)
        .is_some_and(|m| m.lost == "dues");
    let fee = if lost { l.dues * 2 } else { l.fee };
    pay(
        world,
        fee,
        ws.first().map(String::as_str).unwrap_or_default(),
    )?;
    let first = ws.first().cloned().unwrap_or_default();
    let second = ws.get(1).cloned().unwrap_or_else(|| first.clone());
    queue(
        world,
        vec![
            say(&first, "OathAsk"),
            say(PLAYER, "OathSworn"),
            say(&second, "OathWelcome"),
        ],
    );
    set_rank(world, &l, 3, "redemption");
    Ok("member".into())
}

// ------------------------------------------------------------------- dues, relief, orders

/// Quarterage owed now (chits), and the weeks behind.
fn dues_owed(world: &World, l: &LodgeDef) -> (u64, u32) {
    let now = game_hours(world);
    let Some(m) = world.get_resource::<Guild>().and_then(|g| g.member(&l.id)) else {
        return (0, 0);
    };
    if m.rank_n() < 3 || now <= m.paid_to_h {
        return (0, 0);
    }
    let weeks = ((now - m.paid_to_h) / (l.dues_days.max(1.0) * 24.0)).floor() as u32 + 1;
    (l.dues * u64::from(weeks), weeks)
}

pub fn pay_dues(world: &mut World, lodge: &str) -> Result<u64, String> {
    let l = lodge_of(world, lodge).ok_or("There's no lodge here.")?;
    let (owed, weeks) = dues_owed(world, &l);
    if owed == 0 {
        return Err("You owe the lodge nothing.".into());
    }
    let to = wardens(world, &l).first().cloned().unwrap_or_default();
    pay(world, owed, &to)?;
    let mut g = world.resource_mut::<Guild>();
    let m = g.member_mut(&l.id);
    m.paid_to_h += f64::from(weeks) * l.dues_days.max(1.0) * 24.0;
    g.note(format!("quarterage paid: {owed}"));
    Ok(owed)
}

/// Two weeks of quarterage unpaid: the freedom is lost (back to journeyman).
fn dues_step(world: &mut World) {
    for l in defs(world).lodges {
        let (_, weeks) = dues_owed(world, &l);
        if weeks >= 2 {
            {
                let mut g = world.resource_mut::<Guild>();
                g.member_mut(&l.id).lost = "dues".into();
            }
            set_rank(world, &l, 2, "lost");
            world.resource_mut::<Guild>().member_mut(&l.id).lost = "dues".into();
            let line = format!("{}: the freedom lost for quarterage unpaid", l.name);
            world.resource_mut::<Guild>().note(line);
            quest_event(
                world,
                "lodge_lost",
                PLAYER,
                json!({"lodge": l.name, "why": "dues"}),
            );
        }
    }
}

/// The player down (the RPG's `defeated` or `robbed`): relief from the box for a member,
/// unless it was their own folly or the fourth time.
fn down(world: &mut World, ev: &StoryEvent) {
    let me = player(world);
    if ev.actor != me && ev.target != me {
        return;
    }
    let now = game_hours(world);
    let folly = world
        .resource::<Guild>()
        .last_crime_h
        .is_some_and(|h| now - h <= FOLLY_H)
        || ev.item.ends_with("cell");
    for l in defs(world).lodges {
        if rank_of(world, &l.id) < 3 {
            continue;
        }
        let mut g = world.resource_mut::<Guild>();
        let m = g.member_mut(&l.id);
        if m.relief_owed > 0 {
            continue;
        }
        if folly {
            m.relief_no = "folly".into();
        } else if m.relief_n >= l.relief_times {
            m.relief_no = "fourth".into();
        } else {
            m.relief_owed = l.relief;
            m.relief_no.clear();
        }
        g.version += 1;
    }
}

pub fn take_relief(world: &mut World, lodge: &str) -> Result<u64, String> {
    let l = lodge_of(world, lodge).ok_or("There's no lodge here.")?;
    let owed = world
        .resource::<Guild>()
        .member(&l.id)
        .map(|m| m.relief_owed)
        .unwrap_or(0);
    if owed == 0 {
        return Err("The box owes you nothing.".into());
    }
    give(world, owed);
    let mut g = world.resource_mut::<Guild>();
    let m = g.member_mut(&l.id);
    m.relief_owed = 0;
    m.relief_n += 1;
    g.note(format!("relief from the box: {owed}"));
    Ok(owed)
}

fn order_def(world: &World, id: &str) -> Option<OrderDef> {
    defs(world).orders.into_iter().find(|o| o.id == id)
}

/// The next contract at the hall nobody has taken.
fn order_open(world: &World, lodge: &str) -> Option<OrderDef> {
    let g = world.get_resource::<Guild>()?;
    defs(world)
        .orders
        .into_iter()
        .filter(|o| o.lodge == lodge || lodge.is_empty())
        .find(|o| !g.orders.iter().any(|s| s.id == o.id))
}

fn order_taken(world: &World) -> Option<(OrderDef, OrderState)> {
    let g = world.get_resource::<Guild>()?;
    let s = g.orders.iter().find(|s| s.state == "taken")?.clone();
    order_def(world, &s.id).map(|d| (d, s))
}

pub fn take_order(world: &mut World, lodge: &str) -> Result<OrderDef, String> {
    let l = lodge_of(world, lodge).ok_or("There's no lodge here.")?;
    if rank_of(world, &l.id) < 2 {
        return Err("The lodge's contracts are for journeymen and better.".into());
    }
    if order_taken(world).is_some() {
        return Err("Finish the one you've taken.".into());
    }
    let o = order_open(world, &l.id).ok_or("Nothing posted.")?;
    let due = game_hours(world) + o.days.max(0.5) * 24.0;
    {
        let mut g = world.resource_mut::<Guild>();
        g.orders.push(OrderState {
            id: o.id.clone(),
            state: "taken".into(),
            due_h: due,
            late: false,
        });
        g.note(format!(
            "contract taken: {} for {}",
            item_words(&o.item),
            o.who
        ));
    }
    set_fact(
        world,
        &format!("guild_order_{}", slug(&o.id)),
        json!("taken"),
    );
    Ok(o)
}

/// Whether the player holds what an order wants (count pieces at its quality, of their make).
fn has_for(world: &World, o: &OrderDef) -> Vec<usize> {
    let Some(g) = world.get_resource::<Guild>() else {
        return Vec::new();
    };
    let item = bare(&o.item);
    let want = quality_n(&o.quality);
    let v: Vec<usize> = g
        .made
        .iter()
        .enumerate()
        .filter(|(_, m)| {
            m.item == item && m.sold_to.is_empty() && !m.gone && quality_n(&m.quality) >= want
        })
        .map(|(i, _)| i)
        .take(o.count.max(1) as usize)
        .collect();
    if v.len() >= o.count.max(1) as usize {
        v
    } else {
        Vec::new()
    }
}

pub fn deliver(world: &mut World, who: &str) -> Result<u64, String> {
    let (o, s) = order_taken(world).ok_or("No contract taken.")?;
    if o.who != who {
        return Err(format!("It's {} who wants it.", o.who));
    }
    let v = has_for(world, &o);
    if v.is_empty() {
        return Err(format!(
            "{} of your own make, {} or better.",
            item_words(&o.item),
            o.quality
        ));
    }
    if has_api(world, "rpg.take") {
        let r = call_api(
            world,
            "rpg.take",
            json!({"item": bare(&o.item), "count": o.count.max(1)}),
        )?;
        if r["ok"] == false {
            return Err(r["why"].as_str().unwrap_or("You haven't it.").to_string());
        }
    }
    let late = game_hours(world) > s.due_h;
    let pays = if late { o.pays / 2 } else { o.pays };
    give(world, pays);
    let faction = lodge_of(world, &o.lodge)
        .map(|l| l.faction)
        .unwrap_or_default();
    if !faction.is_empty() && has_api(world, "rpg.standing") {
        let _ = call_api(
            world,
            "rpg.standing",
            json!({"key": faction, "add": if late { 1 } else { 3 }}),
        );
    }
    {
        let mut g = world.resource_mut::<Guild>();
        for i in v {
            g.made[i].gone = true;
        }
        if let Some(x) = g.orders.iter_mut().find(|x| x.id == o.id) {
            x.state = "done".into();
            x.late = late;
        }
        g.note(format!(
            "contract done: {} for {who}, {pays}{}",
            item_words(&o.item),
            if late { " (late)" } else { "" }
        ));
    }
    set_fact(
        world,
        &format!("guild_order_{}", slug(&o.id)),
        json!("done"),
    );
    quest_event(
        world,
        "lodge_order_done",
        who,
        json!({"who": who, "what": item_words(&o.item), "pays": pays, "late": late}),
    );
    Ok(pays)
}

// ------------------------------------------------------------------------- the false work

fn false_def(world: &World, id: &str) -> Option<FalseDef> {
    defs(world).false_work.into_iter().find(|f| f.id == id)
}

fn false_state(world: &World, id: &str) -> String {
    world
        .get_resource::<Guild>()
        .and_then(|g| g.falses.get(id).map(|f| f.state.clone()))
        .unwrap_or_default()
}

fn set_false(world: &mut World, id: &str, state: &str) {
    {
        let mut g = world.resource_mut::<Guild>();
        g.falses.entry(id.to_string()).or_default().state = state.to_string();
        g.version += 1;
    }
    set_fact(world, &format!("guild_false_{}", slug(id)), json!(state));
}

/// The player's purchases: false work from whoever sells it on.
fn bought(world: &mut World, ev: &StoryEvent) {
    if ev.actor.is_some() && ev.actor != player(world) {
        return;
    }
    let seller = ev.target.map(|e| name_of(world, e)).unwrap_or_default();
    let item = bare(&ev.item);
    for f in defs(world).false_work {
        if bare(&f.item) != item || !f.sold_by.contains(&seller) {
            continue;
        }
        if !false_state(world, &f.id).is_empty() {
            continue;
        }
        set_false(world, &f.id, "bought");
        world
            .resource_mut::<Guild>()
            .falses
            .entry(f.id.clone())
            .or_default()
            .bought_from = seller.clone();
        let line = format!("bought {} of {seller}: {}", item_words(&f.item), f.flaw);
        world.resource_mut::<Guild>().note(line);
        quest_event(
            world,
            "lodge_false_bought",
            &seller,
            json!({"seller": seller, "what": f.what, "flaw": f.flaw, "maker": f.who}),
        );
    }
}

/// The false work the player knows of (bought, named or told), the latest.
fn false_known(world: &World) -> Option<(FalseDef, FalseState)> {
    let g = world.get_resource::<Guild>()?;
    defs(world).false_work.into_iter().rev().find_map(|f| {
        g.falses
            .get(&f.id)
            .filter(|s| !s.state.is_empty())
            .cloned()
            .map(|s| (f, s))
    })
}

/// `who` (who sold it on) names its maker.
pub fn named(world: &mut World, who: &str) -> Result<String, String> {
    let (f, s) = false_known(world).ok_or("You've nothing of theirs.")?;
    if !f.sold_by.iter().any(|x| x == who) {
        return Err(format!("{who} didn't sell it you."));
    }
    if s.state == "bought" {
        set_false(world, &f.id, "named");
        let line = format!("{who} names {} as the maker of {}", f.who, f.what);
        world.resource_mut::<Guild>().note(line);
    }
    Ok(f.who)
}

/// The player tells a warden of the false work: the searchers go there first and look.
pub fn tip(world: &mut World, who: &str) -> Result<String, String> {
    let (f, s) = false_known(world).ok_or("You've nothing to tell.")?;
    let l = lodge_of(world, &f.lodge).ok_or("No lodge.")?;
    if !l.wardens.iter().any(|w| w == who) {
        return Err(format!("{who} isn't a warden of {}.", l.name));
    }
    if s.state != "named" {
        return Err(if s.state == "bought" {
            "Whose work is it? Find out first.".into()
        } else {
            "The searchers know.".into()
        });
    }
    set_false(world, &f.id, "told");
    {
        let mut g = world.resource_mut::<Guild>();
        g.falses.entry(f.id.clone()).or_default().told_to = who.to_string();
        g.note(format!("told {who}: {} makes {}", f.who, f.what));
    }
    Ok(f.who)
}

// ----------------------------------------------------------------------------- the search

fn search_step(world: &mut World) {
    let now = game_hours(world);
    let quiet = world.resource::<Guild>().quiet;
    if !quiet && world.resource::<Guild>().going().is_none() {
        for l in defs(world).lodges {
            if l.search_every <= 0 {
                continue;
            }
            let day = day_of(now);
            if day % l.search_every != 0 || hour_of(now) < l.search_hour {
                continue;
            }
            if world.resource::<Guild>().searched.get(&l.id) == Some(&day) {
                continue;
            }
            let _ = start_search(world, &l.id);
            break;
        }
    }
    if let Some(i) = world.resource::<Guild>().going() {
        search_go(world, i);
    }
}

/// The searchers set out: every member's shop, and wherever false work is kept.
pub fn start_search(world: &mut World, lodge: &str) -> Result<String, String> {
    let l = lodge_of(world, lodge).ok_or("No lodge.")?;
    if world.resource::<Guild>().going().is_some() {
        return Err("The searchers are out already.".into());
    }
    let ws = wardens(world, &l);
    if ws.is_empty() {
        return Err("The lodge has no wardens.".into());
    }
    let mut stops: Vec<Stop> = l
        .shops
        .iter()
        .map(|s| Stop {
            who: s.who.clone(),
            place: s.at.clone(),
            ..Default::default()
        })
        .collect();
    for f in defs(world)
        .false_work
        .into_iter()
        .filter(|f| f.lodge == l.id)
    {
        match stops.iter_mut().find(|s| s.place == f.at || s.who == f.who) {
            Some(s) => s.false_id = f.id.clone(),
            None => stops.push(Stop {
                who: f.who.clone(),
                place: f.at.clone(),
                false_id: f.id.clone(),
                ..Default::default()
            }),
        }
    }
    // A warden of the house stands aside; another searches.
    for s in stops.iter_mut() {
        let mut aside = String::new();
        let mut searcher = String::new();
        for w in &ws {
            let maker = false_def(world, &s.false_id).map(|f| f.who);
            let house =
                of_the_house(world, w, &s.who) || maker.is_some_and(|m| of_the_house(world, w, &m));
            if house {
                if aside.is_empty() {
                    aside = w.clone();
                }
            } else if searcher.is_empty() {
                searcher = w.clone();
            }
        }
        if searcher.is_empty() {
            searcher = ws[0].clone();
        }
        s.searcher = searcher;
        s.aside = aside;
    }
    let now = game_hours(world);
    let real = real_now(world);
    let id = {
        let mut g = world.resource_mut::<Guild>();
        let n = g.id();
        let id = format!("search_{n}");
        g.searches.push(Search {
            id: id.clone(),
            lodge: l.id.clone(),
            day: day_of(now),
            state: "going".into(),
            wardens: ws.clone(),
            stops,
            i: 0,
            walk_real: real,
            walk_h: now,
            found: Vec::new(),
        });
        keep(&mut g.searches);
        g.searched.insert(l.id.clone(), day_of(now));
        g.note(format!("{}: the searchers set out", l.name));
        id
    };
    send_to_stop(world, &id);
    set_fact(
        world,
        &format!("guild_{}_search", slug(&l.id)),
        json!("going"),
    );
    Ok(id)
}

fn search_idx(world: &World, id: &str) -> Option<usize> {
    world
        .resource::<Guild>()
        .searches
        .iter()
        .position(|s| s.id == id)
}

/// The wardens off to the search's next stop.
fn send_to_stop(world: &mut World, id: &str) {
    let Some(i) = search_idx(world, id) else {
        return;
    };
    let s = world.resource::<Guild>().searches[i].clone();
    let Some(stop) = s.stops.get(s.i).cloned() else {
        return;
    };
    if let Some(at) = stop_at(world, &stop) {
        for (n, w) in s.wardens.iter().enumerate() {
            errand(world, w, at, "the lodge's search", 1.4 + n as f64 * 0.7);
        }
    }
    let real = real_now(world);
    let now = game_hours(world);
    let mut g = world.resource_mut::<Guild>();
    g.searches[i].walk_real = real;
    g.searches[i].walk_h = now;
    g.version += 1;
}

fn search_go(world: &mut World, i: usize) {
    let s = world.resource::<Guild>().searches[i].clone();
    let Some(l) = lodge_of(world, &s.lodge) else {
        world.resource_mut::<Guild>().searches[i].state = "done".into();
        return;
    };
    let real = real_now(world);
    let now = game_hours(world);
    let waited = real - s.walk_real >= WAIT_S || now - s.walk_h >= WAIT_H;
    match s.state.as_str() {
        "going" => {
            let Some(stop) = s.stops.get(s.i).cloned() else {
                after_stops(world, i, &l);
                return;
            };
            let at = stop_at(world, &stop);
            if !come(world, &stop.searcher, at, COME_M) && !waited {
                return;
            }
            let found = !stop.false_id.is_empty() && {
                let f = false_def(world, &stop.false_id);
                let st = false_state(world, &stop.false_id);
                f.is_some_and(|f| !f.hidden || st == "told")
            };
            let mut q = Vec::new();
            if !stop.aside.is_empty() {
                q.push(say(&stop.aside, "SearchAside"));
            }
            q.push(say(&stop.searcher, "SearchAsk"));
            if alive(world, &stop.who) {
                q.push(say(&stop.who, "SearchShown"));
            }
            q.push(say(
                &stop.searcher,
                if found { "SearchFound" } else { "SearchClean" },
            ));
            {
                let mut g = world.resource_mut::<Guild>();
                let x = &mut g.searches[i];
                x.state = "saying".into();
                x.stops[x.i].state = if found {
                    "found".into()
                } else if stop.false_id.is_empty() {
                    "clean".into()
                } else {
                    "hidden".into()
                };
                if found {
                    x.found.push(stop.false_id.clone());
                }
            }
            queue(world, q);
            if found {
                seized(world, &l, &stop.false_id);
            }
        }
        "saying" => {
            if !world.resource::<Guild>().queue.is_empty() {
                return;
            }
            let stop = s.stops[s.i].clone();
            if stop.state == "clean" || stop.state == "hidden" {
                searched_clean(world, &stop.who, &s.wardens);
            }
            let next = {
                let mut g = world.resource_mut::<Guild>();
                let x = &mut g.searches[i];
                x.i += 1;
                x.state = "going".into();
                x.i
            };
            if next < s.stops.len() {
                send_to_stop(world, &s.id);
            } else {
                after_stops(world, i, &l);
            }
        }
        "burning" => {
            let at = cross_at(world, &l);
            let makers: Vec<String> = s
                .found
                .iter()
                .filter_map(|f| false_def(world, f).map(|d| d.who))
                .collect();
            let mut wanted = s.wardens.clone();
            wanted.extend(makers.iter().cloned());
            let here = wanted.iter().filter(|w| come(world, w, at, COME_M)).count();
            if here < wanted.len() && !waited {
                return;
            }
            burn(world, i, &l, &makers);
        }
        "burnt" => {
            if !world.resource::<Guild>().queue.is_empty() {
                return;
            }
            search_done(world, i, &l);
        }
        _ => {}
    }
}

/// The stops all searched: false work to the cross, else home.
fn after_stops(world: &mut World, i: usize, l: &LodgeDef) {
    let s = world.resource::<Guild>().searches[i].clone();
    if s.found.is_empty() {
        search_done(world, i, l);
        return;
    }
    let at = cross_at(world, l);
    if let Some(at) = at {
        for (n, w) in s.wardens.iter().enumerate() {
            errand(
                world,
                w,
                at,
                "the burning of false work",
                1.6 + n as f64 * 0.7,
            );
        }
        for f in &s.found {
            if let Some(d) = false_def(world, f) {
                errand(world, &d.who, at, "to stand by their false work", 1.1);
            }
        }
    }
    let real = real_now(world);
    let now = game_hours(world);
    let mut g = world.resource_mut::<Guild>();
    let x = &mut g.searches[i];
    x.state = "burning".into();
    x.walk_real = real;
    x.walk_h = now;
    g.version += 1;
}

/// False work found: the maker's fault, amerced, or put out of the lodge at the third.
fn seized(world: &mut World, l: &LodgeDef, id: &str) {
    let Some(f) = false_def(world, id) else {
        return;
    };
    set_false(world, id, "found");
    let fault = {
        let mut g = world.resource_mut::<Guild>();
        let n = g.faults.entry(f.who.clone()).or_insert(0);
        *n += 1;
        *n
    };
    let words = match fault {
        1 => format!("amerced {} chits", FALSE_FINE[0]),
        2 => format!("amerced {} chits", FALSE_FINE[1]),
        _ => {
            if has_api(world, "rpg.bar") {
                let _ = call_api(
                    world,
                    "rpg.bar",
                    json!({"merchant": f.who, "days": PUT_OUT_DAYS,
                           "why": format!("put out of {}", l.name)}),
                );
            }
            format!("put out of {}", l.name)
        }
    };
    {
        let mut g = world.resource_mut::<Guild>();
        g.note(format!("found at {}'s: {} ({words})", f.who, f.what));
    }
    set_fact(
        world,
        &format!("guild_faults_{}", slug(&f.who)),
        json!(fault),
    );
}

fn burn(world: &mut World, i: usize, l: &LodgeDef, makers: &[String]) {
    let s = world.resource::<Guild>().searches[i].clone();
    let speaker = s
        .stops
        .iter()
        .find(|x| x.state == "found")
        .map(|x| x.searcher.clone())
        .or_else(|| s.wardens.first().cloned())
        .unwrap_or_default();
    let mut q = vec![say(&speaker, "BurnFalse")];
    for m in makers {
        q.push(say(m, "BurnMaker"));
    }
    if let Some(other) = s.wardens.iter().find(|w| **w != speaker) {
        q.push(say(other, "BurnDone"));
    }
    queue(world, q);
    let at = cross_at(world, l);
    if let Some(at) = at
        && has_api(world, "fire.ignite")
    {
        let _ = call_api(
            world,
            "fire.ignite",
            json!({"at": [at.x + 1.2, at.y, at.z + 0.6], "radius": 0.6, "temperature_c": 800}),
        );
    }
    // The word goes round from the wardens and whoever stood by.
    let mut holders = s.wardens.clone();
    if let Some(at) = at {
        let mut but: Vec<&str> = makers.iter().map(String::as_str).collect();
        but.push(PLAYER);
        holders.extend(near(world, at, 10.0, &but));
    }
    let mut seen = std::collections::HashSet::new();
    holders.retain(|h| seen.insert(h.clone()));
    for id in &s.found {
        if let Some(f) = false_def(world, id) {
            set_false(world, id, "burnt");
            let hs: Vec<String> = holders.iter().filter(|h| **h != f.who).cloned().collect();
            crate::rumour::court_word(
                world,
                format!("false_{}_{}", f.id, s.id),
                "false_work",
                &f.who,
                &f.what,
                l.cross.clone(),
                &hs,
            );
            quest_event(
                world,
                "lodge_burnt",
                &f.who,
                json!({"maker": f.who, "what": f.what, "lodge": l.name}),
            );
        }
    }
    let mut g = world.resource_mut::<Guild>();
    g.searches[i].state = "burnt".into();
    g.note(format!("{}: false work burnt at the cross", l.name));
}

/// Someone with a bad word going about them searched and found clean: a good word starts.
fn searched_clean(world: &mut World, who: &str, wardens: &[String]) {
    {
        let mut g = world.resource_mut::<Guild>();
        if !g.clean.iter().any(|c| c == who) {
            g.clean.push(who.to_string());
            keep(&mut g.clean);
        }
    }
    let bad = crate::rumour::bad_word_about(world, who);
    if bad {
        crate::rumour::court_word(
            world,
            format!("searched_{}", slug(who)),
            "searched_clean",
            who,
            "",
            String::new(),
            wardens,
        );
    }
}

fn search_done(world: &mut World, i: usize, l: &LodgeDef) {
    // Blank work still owed when the searchers come round: the shops are barred.
    bar_blank(world, l);
    let s = world.resource::<Guild>().searches[i].clone();
    for w in &s.wardens {
        dismiss(world, w);
    }
    for f in &s.found {
        if let Some(d) = false_def(world, f) {
            dismiss(world, &d.who);
        }
    }
    {
        let mut g = world.resource_mut::<Guild>();
        g.searches[i].state = "done".into();
        let found = s.found.len();
        g.note(format!(
            "{}: the search done, {}",
            l.name,
            if found == 0 {
                "nothing false found".to_string()
            } else {
                format!("{found} false found")
            }
        ));
    }
    set_fact(
        world,
        &format!("guild_{}_search", slug(&l.id)),
        json!("done"),
    );
    quest_event(
        world,
        "lodge_searched",
        PLAYER,
        json!({"lodge": l.name, "found": s.found.len()}),
    );
}

// ---------------------------------------------------------------------------- the step

fn say_step(world: &mut World) {
    let real = real_now(world);
    let next = {
        let g = world.resource::<Guild>();
        if g.queue.is_empty() || real < g.next_say {
            return;
        }
        g.queue[0].clone()
    };
    {
        let mut g = world.resource_mut::<Guild>();
        g.queue.remove(0);
        g.next_say = real + SAY_S;
        g.version += 1;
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
            json!({"path": GUILD_FILE, "node": next.node, "owner": owner}),
        );
    }
}

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Guild::default);
    if defs(world).is_empty() {
        return;
    }
    let evs: Vec<StoryEvent> = {
        let mut cursor = world.resource::<Guild>().cursor.clone();
        let evs = world
            .get_resource::<Messages<StoryEvent>>()
            .map(|m| cursor.read(m).cloned().collect())
            .unwrap_or_default();
        world.resource_mut::<Guild>().cursor = cursor;
        evs
    };
    for ev in &evs {
        match ev.kind.as_str() {
            "craft" => made(world, ev),
            "sell" => sold(world, ev),
            "buy" => bought(world, ev),
            "crime" | "theft" => {
                if ev.actor.is_none() || ev.actor == player(world) {
                    let now = game_hours(world);
                    world.resource_mut::<Guild>().last_crime_h = Some(now);
                }
            }
            "defeated" | "robbed" => down(world, ev),
            _ => {}
        }
    }
    exam_step(world);
    search_step(world);
    dues_step(world);
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

/// The lodge a talk is about: the speaker's, else the first.
fn lodge_here(world: &World, who: &str) -> Option<LodgeDef> {
    lodges_of(world, who)
        .into_iter()
        .next()
        .or_else(|| defs(world).lodges.into_iter().next())
}

fn search_now(world: &World) -> Option<Search> {
    let g = world.get_resource::<Guild>()?;
    g.going()
        .and_then(|i| g.searches.get(i))
        .or_else(|| g.searches.last())
        .cloned()
}

/// The stop being searched now (or the last).
fn stop_now(world: &World) -> Option<Stop> {
    let s = search_now(world)?;
    s.stops
        .get(s.i.min(s.stops.len().saturating_sub(1)))
        .cloned()
}

/// `story_info("guild", owner, what)`. Of the player and the first lodge: `rank`,
/// `lodge_name`, `fee`, `vouch_need`, `vouched`, `test_item`, `test_quality`, `piece_item`,
/// `piece_quality`, `has_test`, `has_piece`, `asked`, `missed`, `need`, `retry`, `tries`,
/// `exam_kind`, `exam_passed`, `exam_item`, `exam_quality`, `exam_need`, `exam_on`,
/// `blank_owed`, `blank_fine`, `blank_merchant`, `dues_owed`, `dues`, `relief_owed`,
/// `relief_no`, `relief_left`, `lost`, `order_open`, `order_words`, `order_who`, `order_pays`,
/// `order_due`, `order_taken`, `order_quality`, `search_day`, `searching`, `search_who`,
/// `false_maker`, `false_what`, `false_state`, `false_flaw`, `false_seller`, `false_faults`.
/// Of the speaker: `is_warden`, `is_member`, `vouch_why` ("" yes), `vouched_for`,
/// `sold_false`, `kin_of_maker`, `order_mine`, `can_deliver`, `bought_blank`, `clean`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Guild::default);
    let Some(e) = owner else {
        return global(world, what);
    };
    let me = name_of(world, e);
    let l = lodge_here(world, &me).unwrap_or_default();
    match what {
        "is_warden" => json!(l.wardens.contains(&me)),
        "is_member" => json!(l.members.iter().chain(&l.wardens).any(|w| *w == me)),
        "vouch_why" => json!(vouch_why(world, &l.id, &me)),
        "vouched_for" => json!(
            world
                .resource::<Guild>()
                .member(&l.id)
                .is_some_and(|m| m.vouched.contains(&me))
        ),
        "sold_false" => json!(
            false_known(world).is_some_and(|(f, s)| f.sold_by.contains(&me) && s.state == "bought")
        ),
        "kin_of_maker" => {
            json!(false_known(world).is_some_and(|(f, _)| {
                f.who == me || crate::rumour::same_home(world, &me, &f.who)
            }))
        }
        "order_mine" => json!(order_taken(world).is_some_and(|(o, _)| o.who == me)),
        "can_deliver" => json!(
            order_taken(world).is_some_and(|(o, _)| o.who == me && !has_for(world, &o).is_empty())
        ),
        "bought_blank" => json!(
            world
                .resource::<Guild>()
                .blanks
                .iter()
                .any(|b| b.merchant == me && b.state == "sold")
        ),
        "clean" => json!(world.resource::<Guild>().clean.contains(&me)),
        _ => Json::Null,
    }
}

fn global(world: &mut World, what: &str) -> Json {
    let l = defs(world).lodges.into_iter().next().unwrap_or_default();
    let m = world
        .resource::<Guild>()
        .member(&l.id)
        .cloned()
        .unwrap_or_default();
    let exam = world
        .resource::<Guild>()
        .exam
        .clone()
        .or_else(|| world.resource::<Guild>().last_exam.clone())
        .unwrap_or_default();
    match what {
        "rank" => json!(m.rank),
        "lodge_name" => json!(l.name),
        "fee" => json!(l.fee),
        "vouch_need" => json!(l.vouch),
        "vouched" => json!(m.vouched.len()),
        "test_item" => json!(piece_words(&l.test)),
        "test_quality" => json!(l.test.quality),
        "piece_item" => json!(piece_words(&l.piece)),
        "piece_quality" => json!(l.piece.quality),
        "has_test" => json!(held(world, &l.test.item).is_some()),
        "has_piece" => json!(held(world, &l.piece.item).is_some()),
        "asked" => json!(m.asked),
        "missed" => json!(m.missed),
        "need" => json!(need_of(
            world,
            &l,
            if m.rank_n() >= 3 { "piece" } else { "test" }
        )),
        "retry" => json!(l.retry),
        "tries" => json!(m.tries),
        "exam_kind" => json!(exam.kind),
        "exam_passed" => json!(exam.passed),
        "exam_item" => json!(if exam.item.is_empty() {
            String::new()
        } else {
            item_words(&exam.item)
        }),
        "exam_quality" => json!(exam.quality),
        "exam_need" => json!(exam.need),
        "exam_on" => json!(world.resource::<Guild>().exam.is_some()),
        "blank_owed" => json!(blank_owed(world).is_some()),
        "blank_fine" => json!(l.blank_fine),
        "blank_merchant" => json!(blank_owed(world).map(|b| b.merchant).unwrap_or_default()),
        "dues_owed" => json!(dues_owed(world, &l).0),
        "dues" => json!(l.dues),
        "relief_owed" => json!(m.relief_owed),
        "relief_no" => json!(m.relief_no),
        "relief_left" => json!(l.relief_times.saturating_sub(m.relief_n)),
        "lost" => json!(m.lost),
        "order_open" => json!(order_open(world, &l.id).is_some()),
        "order_taken" => json!(order_taken(world).is_some()),
        "order_words" | "order_who" | "order_pays" | "order_due" | "order_quality" => {
            let o = order_taken(world)
                .map(|(o, s)| (o, Some(s)))
                .or_else(|| order_open(world, &l.id).map(|o| (o, None)));
            let Some((o, s)) = o else {
                return if what == "order_pays" {
                    json!(0)
                } else {
                    json!("")
                };
            };
            match what {
                "order_words" => json!(if o.words.is_empty() {
                    item_words(&o.item)
                } else {
                    o.words
                }),
                "order_who" => json!(o.who),
                "order_pays" => json!(o.pays),
                "order_quality" => json!(o.quality),
                _ => json!(
                    s.map(|s| crate::rumour::when_words(s.due_h, game_hours(world)))
                        .unwrap_or_else(|| format!("{} days", o.days))
                ),
            }
        }
        "search_day" => json!(if l.search_every <= 0 {
            String::new()
        } else {
            let now = game_hours(world);
            let day = day_of(now);
            let next = if day % l.search_every == 0 && hour_of(now) < l.search_hour {
                day
            } else {
                day + l.search_every - day.rem_euclid(l.search_every)
            };
            if next == day {
                format!("today at {}", hour_words(l.search_hour))
            } else if next == day + 1 {
                format!("tomorrow at {}", hour_words(l.search_hour))
            } else {
                format!("in {} days, at {}", next - day, hour_words(l.search_hour))
            }
        }),
        "searching" => json!(world.resource::<Guild>().going().is_some()),
        "search_who" => json!(stop_now(world).map(|s| s.who).unwrap_or_default()),
        "false_maker" | "false_what" | "false_state" | "false_flaw" | "false_seller" => {
            // The false work being searched now, else the one the player knows of.
            let f = stop_now(world)
                .filter(|s| !s.false_id.is_empty() && world.resource::<Guild>().going().is_some())
                .and_then(|s| false_def(world, &s.false_id))
                .map(|f| {
                    let st = world
                        .resource::<Guild>()
                        .falses
                        .get(&f.id)
                        .cloned()
                        .unwrap_or_default();
                    (f, st)
                })
                .or_else(|| false_known(world));
            let Some((f, s)) = f else {
                return json!("");
            };
            match what {
                "false_maker" => json!(f.who),
                "false_what" => json!(f.what),
                "false_state" => json!(s.state),
                "false_flaw" => json!(f.flaw),
                _ => json!(if s.bought_from.is_empty() {
                    f.sold_by.first().cloned().unwrap_or_default()
                } else {
                    s.bought_from
                }),
            }
        }
        "false_faults" => {
            let who = false_known(world).map(|(f, _)| f.who).unwrap_or_default();
            json!(
                world
                    .resource::<Guild>()
                    .faults
                    .get(&who)
                    .copied()
                    .unwrap_or(0)
            )
        }
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(g) = world.get_resource::<Guild>() else {
        return json!({"made": [], "members": [], "blanks": [], "searches": [], "falses": {},
                      "faults": {}, "orders": [], "notes": []});
    };
    json!({"made": g.made, "members": g.members, "blanks": g.blanks, "searches": g.searches,
           "falses": g.falses, "faults": g.faults, "orders": g.orders, "exam": g.exam,
           "last_exam": g.last_exam, "clean": g.clean, "notes": g.notes,
           "saying": !g.queue.is_empty()})
}

/// A save's lodge state put back (what isn't saved kept as it is).
pub fn restore(world: &mut World, saved: Guild) {
    let mut g = world.get_resource_or_insert_with(Guild::default);
    g.made = saved.made;
    g.members = saved.members;
    g.blanks = saved.blanks;
    g.searches = saved.searches;
    g.falses = saved.falses;
    g.faults = saved.faults;
    g.orders = saved.orders;
    g.exam = saved.exam;
    g.last_exam = saved.last_exam;
    g.last_crime_h = saved.last_crime_h;
    g.searched = saved.searched;
    g.clean = saved.clean;
    g.notes = saved.notes;
    g.next_id = saved.next_id;
    after_load(world);
}

pub fn after_load(world: &mut World) {
    if let Some(mut g) = world.get_resource_mut::<Guild>() {
        g.cursor = MessageCursor::default();
        g.queue.clear();
        // What was being said when it was saved is said again.
        if let Some(e) = g.exam.as_mut().filter(|e| e.state == "saying") {
            e.state = "gathering".into();
        }
        for s in g.searches.iter_mut() {
            match s.state.as_str() {
                "saying" => {
                    let i = s.i;
                    if let Some(st) = s.stops.get_mut(i) {
                        st.state.clear();
                    }
                    s.found
                        .retain(|f| s.stops.get(i).is_none_or(|x| x.false_id != *f));
                    s.state = "going".into();
                }
                "burnt" => s.state = "burning".into(),
                _ => {}
            }
        }
    }
}

fn point(v: &Json) -> Option<DVec3> {
    let a: Vec<f64> = v.as_array()?.iter().filter_map(Json::as_f64).collect();
    (a.len() == 3).then(|| DVec3::new(a[0], a[1], a[2]))
}

pub fn register(app: &mut App) {
    app.init_resource::<Guild>();
    app.init_resource::<GuildPlaces>();
    app.register_api(
        "story.guild",
        "The lodge: a craft's ranks, its searchers and its false work. {act: \"join\"} joins \
         (an apprentice); {act: \"answer\", right} one of the test's questions; {act: \"show\", \
         kind: \"test\"|\"piece\"} shows the wardens a piece of the player's make; {act: \
         \"vouch\", who} a member vouches; {act: \"free\"} the fee paid and the oath sworn; {act: \
         \"dues\"} quarterage; {act: \"relief\"} relief from the box; {act: \"order\"} takes the \
         next contract; {act: \"deliver\", who}; {act: \"fine\", pay} pays (or refuses) for \
         blank work; {act: \"named\", who} the seller names false work's maker; {act: \"tip\", \
         who} tells a warden; {act: \"search\"} the searchers set out now; {act: \"made\", item, \
         quality, craft} something the player made (as the RPG's craft); {act: \"rank\", rank} \
         sets the player's rank; {act: \"at\", hall?, cross?, shop?, who?} moves the hall, cross \
         or a shop (the editor's); {act: \"quiet\", quiet} no search on its day. Returns what \
         was made, ranks, blank work, searches, false work, orders and notes.",
        r#"{"act": "join"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Guild::default);
            let lodge = s("lodge");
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
                "join" => res(join(world, &lodge).map(|r| json!({"rank": r}))),
                "answer" => {
                    answer(world, &lodge, args["right"].as_bool().unwrap_or(false));
                    json!({"ok": true})
                }
                "ask_again" => {
                    ask_again(world, &lodge);
                    json!({"ok": true})
                }
                "show" => res(show(world, &lodge, &s("kind"))
                    .map(|x| json!({"need": x.need, "quality": x.quality}))),
                "vouch" => res(vouch(world, &lodge, &s("who")).map(|n| json!({"vouched": n}))),
                "free" => res(free(world, &lodge).map(|r| json!({"rank": r}))),
                "dues" => res(pay_dues(world, &lodge).map(|n| json!({"paid": n}))),
                "relief" => res(take_relief(world, &lodge).map(|n| json!({"given": n}))),
                "order" => {
                    res(take_order(world, &lodge).map(|o| json!({"order": o.id, "who": o.who})))
                }
                "deliver" => res(deliver(world, &s("who")).map(|n| json!({"paid": n}))),
                "fine" => {
                    res(fine(world, args["pay"].as_bool().unwrap_or(true))
                        .map(|r| json!({"fine": r})))
                }
                "named" => res(named(world, &s("who")).map(|m| json!({"maker": m}))),
                "tip" => res(tip(world, &s("who")).map(|m| json!({"maker": m}))),
                "search" => res(start_search(world, &lodge).map(|id| json!({"search": id}))),
                "made" => {
                    let now = game_hours(world);
                    let mut g = world.resource_mut::<Guild>();
                    let n = args["count"].as_u64().unwrap_or(1).clamp(1, 12);
                    for _ in 0..n {
                        g.made.push(Made {
                            item: bare(&s("item")),
                            quality: if s("quality").is_empty() {
                                "Common".into()
                            } else {
                                s("quality")
                            },
                            craft: if s("craft").is_empty() {
                                "smithing".into()
                            } else {
                                s("craft")
                            },
                            wild: false,
                            h: now,
                            ..Default::default()
                        });
                    }
                    g.version += 1;
                    json!({"ok": true})
                }
                "rank" => match lodge_of(world, &lodge) {
                    Some(l) => {
                        set_rank(world, &l, rank_n(&s("rank")), "set");
                        json!({"ok": true})
                    }
                    None => json!({"ok": false, "why": "No lodge."}),
                },
                "at" => {
                    let id = lodge_of(world, &lodge).map(|l| l.id).unwrap_or_default();
                    let mut gp = world.resource_mut::<GuildPlaces>();
                    if let Some(p) = args.get("hall").and_then(point) {
                        gp.hall.insert(id.clone(), p);
                    }
                    if let Some(p) = args.get("cross").and_then(point) {
                        gp.cross.insert(id.clone(), p);
                    }
                    if let Some(p) = args.get("shop").and_then(point) {
                        gp.shops.insert(s("who"), p);
                    }
                    json!({"ok": true})
                }
                "quiet" => {
                    world.resource_mut::<Guild>().quiet = args["quiet"].as_bool().unwrap_or(true);
                    json!({"ok": true})
                }
                "" => json!({"ok": true}),
                other => return Err(format!("story.guild: no act \"{other}\"")),
            };
            let mut st = state(world);
            if let (Json::Object(o), Json::Object(extra)) = (&mut st, out) {
                o.extend(extra);
            }
            Ok(st)
        },
    );
}
