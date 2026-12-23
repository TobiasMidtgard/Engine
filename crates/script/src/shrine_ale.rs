//! The shrine ale: the Valley's feast for the shrine's roof, its King, its games and its money
//! (Round 71, research §77).
//!
//! The later medieval parish raised what it needed for the church's fabric with ales: the
//! churchwardens gathered malt and pence from the houses, brewed, and sold the ale at a feast
//! on the churchyard or the green, with games, a bower of green boughs and a summer King chosen
//! for the day (the Berkshire churchwardens' accounts: elms bought "to bushy Robin Hood's
//! bower", a festival King; the Robin Hood ales, from Exeter 1426-27, whose Robin led a
//! gathering to the next parishes for their pence). Edward III had men practise archery on
//! holy days and in 1363 forbade football on them.
//!
//! * **The gathering.** For [`AleDefs::ask_days`] days before the ale the wardens ask the
//!   player to go round the houses for malt or a penny (one gives nothing, one gives more), and
//!   to cut green boughs at the woodline for the bower.
//! * **The day.** At [`AleDefs::open_h`] the wardens open the ale on the green. It sells
//!   [`AleDefs::sell_h`] quarts an hour until the brew (base and every malt given) runs out;
//!   the player can buy a quart.
//! * **The King.** At the King's hour the young name a King of the ale by acclaim: the player,
//!   if they asked at least half the houses and brought the boughs, else
//!   [`KingDef::instead`]. The player as King takes the box round the givers at Halfbell and
//!   hands it to the wardens, all of it or less; a short box comes out at the count.
//! * **The games.** The butts (a `bows` check) and the ring (an `unarmed` check), a penny to
//!   enter, for a prize.
//! * **Football.** The young kick a bladder about by the trestles. Stopped (the constable is
//!   obeyed; anyone else has to make them), joined, or left: the trestle goes over and the ale
//!   with it.
//! * **The count.** At [`AleDefs::close_h`] the wardens count the pence, the ale, the fees and
//!   the box against what the roof needs: mended, or half.
//!
//! The places files' `shrine_ale` {wardens [..], at, shrine, boughs, day, open_h, close_h,
//! ask_days, houses [{who, gives: malt|penny|more|nothing}], malt_quarts, base_quarts, price,
//! sell_h, roof, king {at_h, instead, box}, gather {at, givers [{who, gives}], teller}, butts
//! {keeper, rival, at, h, fee, prize}, ring {..}, football {who [..], h, spill, wait_h}}. Lines
//! in `shrine_ale.yarn` (STAND-IN). Facts: `sa_asked`, `sa_bower`, `sa_open`, `sa_king`,
//! `sa_box`, `sa_hand`, `sa_butts`, `sa_ring`, `sa_football`, `sa_total`, `sa_roof`. Save key
//! "shrine_ale".

use engine_core::prelude::*;
use engine_core::registry::call_api;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::arms::Say;
use crate::case::{PLAYER, flat, has_api, place_at, place_holding, real_now, set_fact};
use crate::fair::{alive, day_of, dismiss, errand, give, hour_of, pay};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const SA_FILE: &str = "dialogue/shared/shrine_ale";
/// Barks this far apart (real seconds).
pub const SAY_S: f64 = 2.6;
/// The boughs are cut this near the woods' place (m, past its ring).
pub const BOUGHS_M: f64 = 30.0;
/// The young name the player King if they asked this share of the houses (and brought the
/// boughs).
pub const KING_SHARE: f64 = 0.5;
const KEEP: usize = 24;

// ------------------------------------------------------------------------- the places files

/// A house the wardens ask: `gives` malt, penny, more (three pence) or nothing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AleHouse {
    pub who: String,
    pub gives: String,
}

/// Someone at the next place who puts pence in the King's box.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AleGiver {
    pub who: String,
    pub gives: u64,
}

/// The King of the ale: named at `at_h`; `instead` when it isn't the player, whose box brings
/// `box` chits.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KingDef {
    pub at_h: f64,
    pub instead: String,
    #[serde(rename = "box")]
    pub box_chits: u64,
}

/// The King's gathering: where the givers are, who gives, and who counted it in.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GatherDef {
    pub at: String,
    pub givers: Vec<AleGiver>,
    pub teller: String,
}

/// A game at the ale: who keeps it, who to beat, where, from what hour, the penny to enter and
/// the prize.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameDef {
    pub keeper: String,
    pub rival: String,
    pub at: String,
    pub h: f64,
    pub fee: u64,
    pub prize: u64,
}

/// The young who start a football game by the trestles at `h`; left `wait_h`, the trestle goes
/// over and `spill` quarts with it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FootballDef {
    pub who: Vec<String>,
    pub h: f64,
    pub spill: u64,
    pub wait_h: f64,
}

/// The places files' `shrine_ale`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AleDefs {
    pub wardens: Vec<String>,
    pub at: String,
    pub shrine: String,
    pub boughs: String,
    pub day: i64,
    pub open_h: f64,
    pub close_h: f64,
    pub ask_days: i64,
    pub houses: Vec<AleHouse>,
    pub malt_quarts: u64,
    pub base_quarts: u64,
    pub price: u64,
    pub sell_h: f64,
    pub roof: u64,
    pub king: KingDef,
    pub gather: GatherDef,
    pub butts: GameDef,
    pub ring: GameDef,
    pub football: FootballDef,
}

impl AleDefs {
    pub fn is_empty(&self) -> bool {
        self.wardens.is_empty()
    }

    /// A later places file's block replaces the earlier one.
    pub fn extend(&mut self, other: AleDefs) {
        if !other.is_empty() {
            *self = other;
        }
    }

    pub fn warden(&self) -> String {
        self.wardens.first().cloned().unwrap_or_default()
    }

    pub fn open_h(&self) -> f64 {
        if self.open_h > 0.0 { self.open_h } else { 11.0 }
    }

    pub fn close_h(&self) -> f64 {
        if self.close_h > 0.0 {
            self.close_h
        } else {
            19.0
        }
    }

    pub fn ask_days(&self) -> i64 {
        if self.ask_days > 0 { self.ask_days } else { 3 }
    }

    pub fn price(&self) -> u64 {
        self.price.max(1)
    }

    pub fn sell_h(&self) -> f64 {
        if self.sell_h > 0.0 { self.sell_h } else { 6.0 }
    }

    pub fn king_h(&self) -> f64 {
        if self.king.at_h > 0.0 {
            self.king.at_h
        } else {
            12.0
        }
    }

    pub fn house(&self, who: &str) -> Option<&AleHouse> {
        self.houses.iter().find(|h| h.who == who)
    }

    pub fn giver(&self, who: &str) -> Option<&AleGiver> {
        self.gather.givers.iter().find(|g| g.who == who)
    }

    pub fn game(&self, which: &str) -> Option<&GameDef> {
        match which {
            "butts" => Some(&self.butts),
            "ring" => Some(&self.ring),
            _ => None,
        }
    }

    /// The whole brew in quarts.
    pub fn brew(&self, malt: u64) -> u64 {
        self.base_quarts + malt * self.malt_quarts
    }
}

pub fn defs(world: &World) -> AleDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.shrine_ale.clone())
        .unwrap_or_default()
}

/// Where the shots put the green, the butts, the ring and the next place's givers.
#[derive(Resource, Clone, Debug, Default)]
pub struct AlePlaces {
    pub green: Option<DVec3>,
    pub butts: Option<DVec3>,
    pub ring: Option<DVec3>,
    pub gather: Option<DVec3>,
}

// --------------------------------------------------------------------------------- the state

#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ShrineAle {
    /// The wardens began asking (the quest's start).
    pub began: bool,
    /// The houses asked, what came of it.
    pub asked: Vec<String>,
    pub refused: Vec<String>,
    pub malt: u64,
    pub pence: u64,
    pub boughs_cut: bool,
    pub bower: bool,
    pub opened: bool,
    pub sold: u64,
    pub bought: u64,
    pub spilled: u64,
    pub sold_h: f64,
    /// "you", the other King's name, or "".
    pub king: String,
    pub box_given: Vec<String>,
    pub box_chits: u64,
    /// "", "all" or "short".
    pub handed: String,
    pub handed_chits: u64,
    pub kept: u64,
    pub butts: String,
    pub ring: String,
    pub fees: u64,
    /// The games called (their keepers cried them).
    pub called: Vec<String>,
    /// "", "kicking", "stopped", "joined", "over".
    pub football: String,
    pub football_h: f64,
    pub counted: bool,
    pub total: u64,
    /// "", "mended", "half".
    pub roof: String,
    pub short_known: bool,
    pub notes: Vec<String>,
    pub ctx: Json,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl ShrineAle {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    pub fn king_you(&self) -> bool {
        self.king == "you"
    }

    pub fn open(&self) -> bool {
        self.opened && !self.counted
    }

    /// Quarts still in the barrels.
    pub fn left(&self, d: &AleDefs) -> u64 {
        d.brew(self.malt)
            .saturating_sub(self.sold + self.bought + self.spilled)
    }

    /// What the ale took.
    pub fn takings(&self, d: &AleDefs) -> u64 {
        (self.sold + self.bought) * d.price()
    }

    /// What the wardens have toward the roof so far (the count's total once counted).
    pub fn so_far(&self, d: &AleDefs) -> u64 {
        if self.counted {
            return self.total;
        }
        self.pence + self.takings(d) + self.fees + self.handed_chits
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

fn queue(world: &mut World, says: Vec<Say>) {
    let real = real_now(world);
    let mut s = world.resource_mut::<ShrineAle>();
    for x in says {
        if !x.owner.is_empty() {
            s.queue.push(x);
        }
    }
    s.next_say = s.next_say.max(real);
    s.version += 1;
}

fn say(owner: &str, node: &str, ctx: Json) -> Say {
    Say {
        owner: owner.into(),
        node: node.into(),
        ctx,
    }
}

fn say_step(world: &mut World) {
    let real = real_now(world);
    let next = {
        let s = world.resource::<ShrineAle>();
        if s.queue.is_empty() || real < s.next_say {
            return;
        }
        s.queue[0].clone()
    };
    // Barks wait for the talk the player is in to end.
    if crate::arms::talking(world) {
        return;
    }
    {
        let mut s = world.resource_mut::<ShrineAle>();
        s.queue.remove(0);
        s.next_say = real + SAY_S;
        if !next.ctx.is_null() {
            s.ctx = next.ctx.clone();
        }
        s.version += 1;
    }
    if has_api(world, "story.bark") && alive(world, &next.owner) {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": SA_FILE, "node": next.node, "owner": next.owner}),
        );
    }
}

fn me_at(world: &mut World) -> Option<DVec3> {
    player(world).and_then(|e| pos_of(world, e))
}

fn green_at(world: &mut World) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<AlePlaces>().and_then(|p| p.green) {
        return Some(p);
    }
    let id = defs(world).at;
    place_at(world, &id)
}

fn game_at(world: &mut World, which: &str) -> Option<DVec3> {
    let shot = world.get_resource::<AlePlaces>().and_then(|p| match which {
        "butts" => p.butts,
        "ring" => p.ring,
        _ => None,
    });
    if shot.is_some() {
        return shot;
    }
    let d = defs(world);
    let id = d.game(which).map(|g| g.at.clone()).unwrap_or_default();
    place_at(world, &id).or_else(|| green_at(world))
}

fn you(world: &mut World) -> String {
    crate::offices::you(world)
}

fn deed(world: &mut World, kind: &str, weight: f64, text: &str, to: &str) {
    if to.is_empty() || !has_api(world, "rpg.deed") {
        return;
    }
    let _ = call_api(
        world,
        "rpg.deed",
        json!({"kind": kind, "weight": weight, "text": text, "to": to, "known_by": 4}),
    );
}

/// The constable (serving, or their year done) is obeyed at the ale.
pub fn constable(world: &World) -> bool {
    world
        .get_resource::<crate::constable::Constable>()
        .is_some_and(|c| c.serving() || c.office == "done")
}

fn now_day_hour(world: &World) -> (i64, f64) {
    let now = game_hours(world);
    (day_of(now), hour_of(now))
}

/// The days the wardens go asking (up to the ale, before the count).
pub fn asking(world: &World) -> bool {
    let d = defs(world);
    if d.is_empty() {
        return false;
    }
    let (day, _) = now_day_hour(world);
    let counted = world
        .get_resource::<ShrineAle>()
        .is_some_and(|s| s.counted || s.opened);
    !counted && day >= d.day - d.ask_days() && day <= d.day
}

fn facts(world: &mut World) {
    let d = defs(world);
    let s = world.resource::<ShrineAle>().clone();
    set_fact(world, "sa_asked", json!(s.asked.len()));
    set_fact(world, "sa_bower", json!(s.bower));
    set_fact(world, "sa_open", json!(s.open()));
    set_fact(world, "sa_king", json!(s.king));
    set_fact(world, "sa_box", json!(s.box_chits));
    set_fact(world, "sa_hand", json!(s.handed));
    set_fact(world, "sa_butts", json!(s.butts));
    set_fact(world, "sa_ring", json!(s.ring));
    set_fact(world, "sa_football", json!(s.football));
    set_fact(world, "sa_total", json!(s.total));
    set_fact(world, "sa_roof", json!(s.roof));
    set_fact(world, "sa_takings", json!(s.takings(&d)));
}

// ----------------------------------------------------------------------------- the gathering

/// The player asks a house for the ale: what they give.
pub fn ask(world: &mut World, who: &str) -> Result<String, String> {
    let d = defs(world);
    let Some(h) = d.house(who).cloned() else {
        return Err(format!("{who} isn't asked for the ale"));
    };
    if !asking(world) {
        return Err("Nobody's gathering for the ale now.".into());
    }
    world.get_resource_or_insert_with(ShrineAle::default);
    if world.resource::<ShrineAle>().asked.iter().any(|w| w == who) {
        return Err(format!("{who} has been asked"));
    }
    {
        let mut s = world.resource_mut::<ShrineAle>();
        s.asked.push(who.into());
        match h.gives.as_str() {
            "malt" => {
                s.malt += 1;
                s.note(format!("{who} gave a measure of malt for the ale"));
            }
            "more" => {
                s.pence += 3;
                s.note(format!("{who} gave three pence for the ale"));
            }
            "nothing" => {
                s.refused.push(who.into());
                s.note(format!("{who} gave nothing for the ale"));
            }
            _ => {
                s.pence += 1;
                s.note(format!("{who} gave a penny for the ale"));
            }
        }
    }
    facts(world);
    quest_event(world, "sa_asked", who, json!({"gives": h.gives}));
    Ok(h.gives)
}

/// The boughs brought to the wardens: the bower goes up on the green.
pub fn bring_boughs(world: &mut World) -> Result<(), String> {
    world.get_resource_or_insert_with(ShrineAle::default);
    let s = world.resource::<ShrineAle>().clone();
    if !s.boughs_cut {
        return Err("No boughs cut.".into());
    }
    if s.bower {
        return Err("The bower's up.".into());
    }
    {
        let mut s = world.resource_mut::<ShrineAle>();
        s.bower = true;
        s.note("the bower of green boughs went up on the green".into());
    }
    facts(world);
    let warden = defs(world).warden();
    quest_event(world, "sa_bower", &warden, Json::Null);
    Ok(())
}

fn begin_step(world: &mut World) {
    if world.resource::<ShrineAle>().began || !asking(world) {
        return;
    }
    world.resource_mut::<ShrineAle>().began = true;
    let d = defs(world);
    let warden = d.warden();
    quest_event(world, "sa_begun", &warden, json!({"day": d.day}));
}

fn boughs_step(world: &mut World) {
    if !asking(world) {
        return;
    }
    let s = world.resource::<ShrineAle>().clone();
    if s.boughs_cut {
        return;
    }
    let id = defs(world).boughs;
    let (Some(at), Some(me)) = (place_at(world, &id), me_at(world)) else {
        return;
    };
    if flat(at, me) > BOUGHS_M {
        return;
    }
    {
        let mut s = world.resource_mut::<ShrineAle>();
        s.boughs_cut = true;
        s.note("you cut green boughs at the woodline".into());
    }
    facts(world);
    quest_event(world, "sa_boughs_cut", PLAYER, Json::Null);
}

// --------------------------------------------------------------------------------- the day

fn open_step(world: &mut World) {
    let d = defs(world);
    let (day, hour) = now_day_hour(world);
    let s = world.resource::<ShrineAle>().clone();
    if s.opened || s.counted || day != d.day || hour < d.open_h() || hour >= d.close_h() {
        return;
    }
    // The ale sells from the opening hour, though the player came (or woke) later.
    let from = d.day as f64 * 24.0 + d.open_h();
    {
        let mut s = world.resource_mut::<ShrineAle>();
        s.opened = true;
        s.sold_h = from;
        s.note("the wardens opened the shrine ale on the green".into());
    }
    if let Some(at) = green_at(world) {
        for (i, w) in d.wardens.iter().enumerate() {
            errand(world, w, at, "shrine_ale", 1.2 + i as f64 * 0.8);
        }
        for (i, h) in d.houses.iter().enumerate() {
            errand(world, &h.who, at, "shrine_ale", 3.0 + (i % 4) as f64 * 0.9);
        }
    }
    let warden = d.warden();
    queue(world, vec![say(&warden, "SaOpens", Json::Null)]);
    facts(world);
    quest_event(world, "sa_opened", &warden, json!({"day": day}));
}

fn sell_step(world: &mut World) {
    let d = defs(world);
    let s = world.resource::<ShrineAle>().clone();
    if !s.open() {
        return;
    }
    let now = game_hours(world);
    let quarts = ((now - s.sold_h) * d.sell_h()).floor().max(0.0) as u64;
    if quarts == 0 {
        return;
    }
    let sold = quarts.min(s.left(&d));
    let mut st = world.resource_mut::<ShrineAle>();
    st.sold += sold;
    st.sold_h += quarts as f64 / d.sell_h();
    st.version += 1;
}

/// The player buys a quart of the shrine's ale.
pub fn quart(world: &mut World) -> Result<u64, String> {
    let d = defs(world);
    let s = world.resource::<ShrineAle>().clone();
    if !s.open() {
        return Err("The ale's not open.".into());
    }
    if s.left(&d) == 0 {
        return Err("Not a drop left.".into());
    }
    let warden = d.warden();
    pay(world, d.price(), &warden)?;
    {
        let mut s = world.resource_mut::<ShrineAle>();
        s.bought += 1;
        s.note("you bought a quart of the shrine's ale".into());
    }
    facts(world);
    Ok(d.price())
}

// ---------------------------------------------------------------------------------- the King

fn king_step(world: &mut World) {
    let d = defs(world);
    let (_, hour) = now_day_hour(world);
    let s = world.resource::<ShrineAle>().clone();
    if !s.open() || !s.king.is_empty() || hour < d.king_h() {
        return;
    }
    let share = if d.houses.is_empty() {
        1.0
    } else {
        s.asked.len() as f64 / d.houses.len() as f64
    };
    let me = share >= KING_SHARE && s.bower;
    let king = if me {
        "you".to_string()
    } else {
        d.king.instead.clone()
    };
    let who = if me { you(world) } else { king.clone() };
    {
        let mut s = world.resource_mut::<ShrineAle>();
        s.king = king.clone();
        s.note(if me {
            "the young named you King of the ale".into()
        } else {
            format!("the young named {who} King of the ale")
        });
    }
    let warden = d.warden();
    queue(world, vec![say(&warden, "SaKing", json!({"who": who}))]);
    facts(world);
    quest_event(world, "sa_king", &king, json!({"you": me}));
}

/// A giver at the next place puts their pence in the King's box (the player carries it).
pub fn give_box(world: &mut World, who: &str) -> Result<u64, String> {
    let d = defs(world);
    let Some(g) = d.giver(who).cloned() else {
        return Err(format!("{who} gives nothing to the box"));
    };
    let s = world.resource::<ShrineAle>().clone();
    if !s.king_you() || !s.handed.is_empty() || s.counted {
        return Err("You aren't carrying the King's box.".into());
    }
    if s.box_given.iter().any(|w| w == who) {
        return Err(format!("{who} has given"));
    }
    give(world, g.gives);
    {
        let mut s = world.resource_mut::<ShrineAle>();
        s.box_given.push(who.into());
        s.box_chits += g.gives;
        s.note(format!("{who} put {} in the King's box", g.gives));
    }
    facts(world);
    quest_event(world, "sa_box", who, json!({"gives": g.gives}));
    Ok(g.gives)
}

/// What the player would hand in if they kept some back.
pub fn short_chits(s: &ShrineAle) -> u64 {
    s.box_chits - s.box_chits.div_ceil(2)
}

/// The King hands the box to the wardens: `all`, or `short` (half kept back).
pub fn hand(world: &mut World, how: &str) -> Result<u64, String> {
    let d = defs(world);
    let s = world.resource::<ShrineAle>().clone();
    if !s.king_you() || !s.handed.is_empty() {
        return Err("No box to hand in.".into());
    }
    if s.box_chits == 0 {
        return Err("The box is empty.".into());
    }
    let n = if how == "short" {
        short_chits(&s)
    } else {
        s.box_chits
    };
    let warden = d.warden();
    pay(world, n, &warden)?;
    {
        let mut s = world.resource_mut::<ShrineAle>();
        s.handed = if how == "short" { "short" } else { "all" }.into();
        s.handed_chits = n;
        s.kept = s.box_chits - n;
        let of = s.box_chits;
        s.note(if how == "short" {
            format!("you handed in {n} of the box's {of} and kept the rest")
        } else {
            format!("you handed in the King's box, {n} chits")
        });
    }
    facts(world);
    quest_event(world, "sa_handed", &warden, json!({"how": how, "chits": n}));
    Ok(n)
}

// --------------------------------------------------------------------------------- the games

/// Whether a game takes players now.
pub fn game_open(world: &World, which: &str) -> bool {
    let d = defs(world);
    let Some(g) = d.game(which) else {
        return false;
    };
    let Some(s) = world.get_resource::<ShrineAle>() else {
        return false;
    };
    let result = if which == "butts" { &s.butts } else { &s.ring };
    let (_, hour) = now_day_hour(world);
    s.open() && result.is_empty() && hour >= g.h
}

/// The player's turn at a game (the check rolled in talk): the fee to the wardens, the prize
/// if won.
pub fn game(world: &mut World, which: &str, won: bool) -> Result<bool, String> {
    let d = defs(world);
    let Some(g) = d.game(which).cloned() else {
        return Err(format!("no game '{which}'"));
    };
    if !game_open(world, which) {
        return Err("Not now.".into());
    }
    let warden = d.warden();
    if g.fee > 0 {
        pay(world, g.fee, &warden)?;
    }
    if won && g.prize > 0 {
        give(world, g.prize);
    }
    {
        let mut s = world.resource_mut::<ShrineAle>();
        let word = if won { "won" } else { "lost" };
        if which == "butts" {
            s.butts = word.into();
        } else {
            s.ring = word.into();
        }
        s.fees += g.fee;
        let what = if which == "butts" {
            "at the butts"
        } else {
            "in the ring"
        };
        s.note(if won {
            format!("you beat {} {what}", g.rival)
        } else {
            format!("{} beat you {what}", g.rival)
        });
    }
    if won {
        deed(world, "good", 1.0, &format!("beat them {which}"), &g.rival);
    }
    facts(world);
    quest_event(
        world,
        "sa_game",
        &g.keeper,
        json!({"game": which, "won": won}),
    );
    Ok(won)
}

/// A game's hour: its keeper cries it, and keeper and rival go to it.
fn games_step(world: &mut World) {
    let d = defs(world);
    let (_, hour) = now_day_hour(world);
    let s = world.resource::<ShrineAle>().clone();
    if !s.open() || hour >= d.close_h() {
        return;
    }
    for (which, node) in [("butts", "SaButtsCalled"), ("ring", "SaRingCalled")] {
        let Some(g) = d.game(which).cloned() else {
            continue;
        };
        if g.keeper.is_empty() || hour < g.h || s.called.iter().any(|c| c == which) {
            continue;
        }
        world.resource_mut::<ShrineAle>().called.push(which.into());
        if let Some(at) = game_at(world, which) {
            errand(world, &g.keeper, at, "shrine_ale", 1.0);
            if !g.rival.is_empty() && g.rival != g.keeper {
                errand(world, &g.rival, at, "shrine_ale", 1.8);
            }
        }
        queue(world, vec![say(&g.keeper, node, json!({"game": which}))]);
    }
}

// ------------------------------------------------------------------------------- football

fn spill(world: &mut World) {
    let d = defs(world);
    let left = world.resource::<ShrineAle>().left(&d);
    let n = d.football.spill.min(left);
    {
        let mut s = world.resource_mut::<ShrineAle>();
        s.spilled += n;
        s.note(format!("the trestle went over and {n} quarts with it"));
    }
    let warden = d.warden();
    queue(
        world,
        vec![say(&warden, "SaSpilled", json!({"spilled": n}))],
    );
}

fn football_step(world: &mut World) {
    let d = defs(world);
    if d.football.who.is_empty() {
        return;
    }
    let (_, hour) = now_day_hour(world);
    let now = game_hours(world);
    let s = world.resource::<ShrineAle>().clone();
    if !s.open() {
        return;
    }
    if s.football.is_empty() && hour >= d.football.h && hour < d.close_h() {
        {
            let mut s = world.resource_mut::<ShrineAle>();
            s.football = "kicking".into();
            s.football_h = now;
            s.note("the young started kicking a bladder about by the trestles".into());
        }
        if let Some(at) = green_at(world) {
            for (i, w) in d.football.who.iter().enumerate() {
                errand(world, w, at, "football", 2.5 + i as f64 * 1.1);
            }
        }
        let first = d.football.who[0].clone();
        queue(world, vec![say(&first, "SaFootball", Json::Null)]);
        facts(world);
        quest_event(world, "sa_football", &first, Json::Null);
        return;
    }
    let wait = if d.football.wait_h > 0.0 {
        d.football.wait_h
    } else {
        0.5
    };
    if s.football == "kicking" && now - s.football_h >= wait && !crate::arms::talking(world) {
        world.resource_mut::<ShrineAle>().football = "over".into();
        spill(world);
        facts(world);
        let first = d.football.who[0].clone();
        quest_event(world, "sa_football_over", &first, Json::Null);
    }
}

/// The player on the football: `stop` (they take it to the lane) or `join` (the trestle goes
/// over).
pub fn football(world: &mut World, how: &str) -> Result<String, String> {
    let d = defs(world);
    let s = world.resource::<ShrineAle>().clone();
    if s.football != "kicking" {
        return Err("Nobody's kicking anything.".into());
    }
    let warden = d.warden();
    let word = if how == "join" {
        world.resource_mut::<ShrineAle>().football = "joined".into();
        spill(world);
        deed(
            world,
            "bad",
            1.0,
            "kicked the trestle over at the shrine ale",
            &warden,
        );
        "joined"
    } else {
        {
            let mut s = world.resource_mut::<ShrineAle>();
            s.football = "stopped".into();
            s.note("you sent the football off the green".into());
        }
        for w in &d.football.who {
            dismiss(world, w);
        }
        deed(
            world,
            "good",
            1.0,
            "kept the peace at the shrine ale",
            &warden,
        );
        "stopped"
    };
    facts(world);
    quest_event(world, "sa_football_word", PLAYER, json!({"how": word}));
    Ok(word.into())
}

// --------------------------------------------------------------------------------- the count

fn count_step(world: &mut World) {
    let d = defs(world);
    let (day, hour) = now_day_hour(world);
    let s = world.resource::<ShrineAle>().clone();
    // The count at close; a day gone by (slept through) counts at once.
    if !s.opened || s.counted || (day == d.day && hour < d.close_h()) {
        return;
    }
    if crate::arms::talking(world) {
        return;
    }
    count(world);
}

/// The wardens count what the ale brought against the roof.
pub fn count(world: &mut World) {
    let d = defs(world);
    let s = world.resource::<ShrineAle>().clone();
    if s.counted {
        return;
    }
    // A box the King never handed in was kept.
    let (handed, kept) = if s.king_you() {
        if s.handed.is_empty() {
            (0, s.box_chits)
        } else {
            (s.handed_chits, s.kept)
        }
    } else if s.king.is_empty() {
        (0, 0)
    } else {
        (d.king.box_chits, 0)
    };
    let total = s.pence + s.takings(&d) + s.fees + handed;
    let mended = total >= d.roof;
    let roof = if mended { "mended" } else { "half" };
    {
        let mut st = world.resource_mut::<ShrineAle>();
        st.counted = true;
        st.total = total;
        st.roof = roof.into();
        st.kept = kept;
        st.note(format!(
            "the wardens counted {total} chits: {}",
            if mended {
                "the roof's paid for"
            } else {
                "half a roof"
            }
        ));
    }
    let warden = d.warden();
    let mut says = vec![say(
        &warden,
        "SaCount",
        json!({"total": total, "roof": roof}),
    )];
    if kept > 0 {
        world.resource_mut::<ShrineAle>().short_known = true;
        let given: u64 = s.box_chits;
        let teller = if d.gather.teller.is_empty() {
            warden.clone()
        } else {
            d.gather.teller.clone()
        };
        says.push(say(
            &teller,
            "SaBoxShort",
            json!({"given": given, "handed": handed}),
        ));
        for w in d.wardens.iter().chain(std::iter::once(&teller)) {
            deed(
                world,
                "bad",
                3.0,
                "kept back pence from the shrine's box",
                w,
            );
        }
        let place = green_at(world)
            .map(|p| place_holding(world, p))
            .unwrap_or_default();
        let mut holders = d.wardens.clone();
        holders.push(teller.clone());
        crate::rumour::court_word(
            world,
            format!("shrine_box_short_{}", d.day),
            "shrine_box_short",
            PLAYER,
            "the shrine's box",
            place,
            &holders,
        );
    }
    if mended && (!s.asked.is_empty() || s.bower) {
        deed(world, "good", 2.0, "helped mend the shrine's roof", &warden);
    }
    queue(world, says);
    for w in &d.wardens {
        dismiss(world, w);
    }
    for h in &d.houses {
        dismiss(world, &h.who);
    }
    for w in &d.football.who {
        dismiss(world, w);
    }
    facts(world);
    quest_event(
        world,
        "sa_counted",
        &warden,
        json!({"total": total, "roof": roof, "kept": kept}),
    );
}

// ------------------------------------------------------------------------------- the frame

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(ShrineAle::default);
    if defs(world).is_empty() {
        say_step(world);
        return;
    }
    if !world.resource::<ShrineAle>().quiet {
        begin_step(world);
        boughs_step(world);
        open_step(world);
        sell_step(world);
        king_step(world);
        games_step(world);
        football_step(world);
        count_step(world);
    }
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

/// `story_info("shrine_ale", owner, what)`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(ShrineAle::default);
    let (what, arg) = what.split_once(':').unwrap_or((what, ""));
    let Some(e) = owner else {
        return global(world, what, arg);
    };
    let me = crate::case::name_of(world, e);
    if me.is_empty() {
        return global(world, what, arg);
    }
    let d = defs(world);
    let s = world.resource::<ShrineAle>().clone();
    match what {
        "is_sa_warden" => json!(d.wardens.contains(&me)),
        "is_sa_house" => json!(d.house(&me).is_some()),
        "sa_asked_me" => json!(s.asked.contains(&me)),
        "sa_gives" => json!(d.house(&me).map(|h| h.gives.clone()).unwrap_or_default()),
        "is_sa_giver" => json!(d.giver(&me).is_some()),
        "sa_gave_me" => json!(s.box_given.contains(&me)),
        "sa_my_gift" => json!(d.giver(&me).map_or(0, |g| g.gives)),
        "is_sa_butts" => json!(!d.butts.keeper.is_empty() && d.butts.keeper == me),
        "is_sa_ring" => json!(!d.ring.keeper.is_empty() && d.ring.keeper == me),
        "is_sa_young" => json!(d.football.who.contains(&me)),
        _ => global(world, what, arg),
    }
}

fn global(world: &mut World, what: &str, arg: &str) -> Json {
    let d = defs(world);
    let s = world.resource::<ShrineAle>().clone();
    let game = |w: &str| d.game(w).cloned().unwrap_or_default();
    match what {
        "sa_warden" => json!(d.warden()),
        "sa_warden2" => json!(d.wardens.get(1).cloned().unwrap_or_else(|| d.warden())),
        "sa_you" => json!(you(world)),
        "sa_asking" => json!(asking(world)),
        "sa_open" => json!(s.open()),
        "sa_counted" => json!(s.counted),
        "sa_asked_n" => json!(s.asked.len()),
        "sa_houses_n" => json!(d.houses.len()),
        "sa_houses_left" => json!(d.houses.len().saturating_sub(s.asked.len())),
        "sa_malt" => json!(s.malt),
        "sa_pence" => json!(s.pence),
        "sa_boughs_cut" => json!(s.boughs_cut),
        "sa_bower" => json!(s.bower),
        "sa_king" => json!(if s.king_you() {
            you(world)
        } else {
            s.king.clone()
        }),
        "sa_king_you" => json!(s.king_you()),
        "sa_king_named" => json!(!s.king.is_empty()),
        "sa_instead" => json!(d.king.instead),
        "sa_box_n" => json!(s.box_chits),
        "sa_box_short" => json!(short_chits(&s)),
        "sa_box_left" => json!(
            d.gather
                .givers
                .iter()
                .filter(|g| !s.box_given.contains(&g.who))
                .count()
        ),
        "sa_handed" => json!(s.handed),
        "sa_quarts_left" => json!(s.left(&d)),
        "sa_price" => json!(d.price()),
        "sa_roof_need" => json!(d.roof),
        "sa_total" => json!(s.ctx["total"].as_u64().unwrap_or(s.total)),
        "sa_roof" => json!(s.roof),
        "sa_mended" => json!(s.roof == "mended"),
        "sa_spilled" => json!(s.ctx["spilled"].as_u64().unwrap_or(s.spilled)),
        "sa_given" => json!(s.ctx["given"].as_u64().unwrap_or(s.box_chits)),
        "sa_who" => json!(s.ctx["who"].as_str().unwrap_or_default()),
        "sa_game_open" => json!(game_open(world, arg)),
        "sa_result" => json!(match arg {
            "butts" => s.butts.clone(),
            "ring" => s.ring.clone(),
            _ => String::new(),
        }),
        "sa_fee" => json!(game(arg).fee),
        "sa_prize" => json!(game(arg).prize),
        "sa_rival" => json!(game(arg).rival),
        "sa_kicking" => json!(s.football),
        "sa_constable" => json!(constable(world)),
        "sa_young" => json!(d.football.who.first().cloned().unwrap_or_default()),
        "sa_teller" => json!(d.gather.teller),
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<ShrineAle>() else {
        return json!({"asked": [], "notes": []});
    };
    let d = defs(world);
    json!({"asked": s.asked, "refused": s.refused, "malt": s.malt, "pence": s.pence,
           "boughs_cut": s.boughs_cut, "bower": s.bower, "opened": s.opened, "sold": s.sold,
           "bought": s.bought, "spilled": s.spilled, "left": s.left(&d),
           "takings": s.takings(&d), "king": s.king, "box": s.box_chits,
           "box_given": s.box_given, "handed": s.handed, "handed_chits": s.handed_chits,
           "kept": s.kept, "butts": s.butts, "ring": s.ring, "fees": s.fees,
           "football": s.football, "counted": s.counted, "total": s.total, "roof": s.roof,
           "short_known": s.short_known, "notes": s.notes})
}

pub fn restore(world: &mut World, saved: ShrineAle) {
    let mut s = world.get_resource_or_insert_with(ShrineAle::default);
    let quiet = s.quiet;
    *s = saved;
    s.quiet = quiet;
    s.version += 1;
}

fn point(v: Option<&Json>) -> Option<DVec3> {
    let a = v?.as_array()?;
    Some(DVec3::new(
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
    ))
}

fn done(r: Result<Json, String>) -> Json {
    match r {
        Ok(v) => v,
        Err(why) => json!({"ok": false, "why": why}),
    }
}

pub fn register(app: &mut App) {
    app.init_resource::<ShrineAle>();
    app.register_api(
        "story.shrine_ale",
        "The shrine ale. {act: \"ask\", who} a house asked for malt or a penny; {act: \
         \"boughs\"} the boughs brought (the bower up); {act: \"cut\"} the boughs cut (as at \
         the woodline); {act: \"quart\"} a quart bought; {act: \"box\", who} a giver's pence in \
         the King's box; {act: \"hand\", how: all|short}; {act: \"game\", game: butts|ring, \
         won}; {act: \"football\", how: stop|join}; {act: \"count\"} the wardens count now; \
         {act: \"at\", green?, butts?, ring?, gather?} the shots' places; {act: \"quiet\", \
         quiet}. Returns the state.",
        r#"{"act": "ask", "who": "Garr Holm"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(ShrineAle::default);
            let out = match s("act").as_str() {
                "ask" => done(ask(world, &s("who")).map(|g| json!({"ok": true, "gives": g}))),
                "boughs" => done(bring_boughs(world).map(|_| json!({"ok": true}))),
                "cut" => {
                    {
                        let mut st = world.resource_mut::<ShrineAle>();
                        st.boughs_cut = true;
                        st.version += 1;
                    }
                    facts(world);
                    json!({"ok": true})
                }
                "quart" => done(quart(world).map(|p| json!({"ok": true, "paid": p}))),
                "box" => done(give_box(world, &s("who")).map(|n| json!({"ok": true, "gives": n}))),
                "hand" => done(hand(world, &s("how")).map(|n| json!({"ok": true, "chits": n}))),
                "game" => {
                    let won = args.get("won").and_then(Json::as_bool).unwrap_or(false);
                    done(game(world, &s("game"), won).map(|w| json!({"ok": true, "won": w})))
                }
                "football" => {
                    done(football(world, &s("how")).map(|h| json!({"ok": true, "how": h})))
                }
                "count" => {
                    count(world);
                    json!({"ok": true})
                }
                "at" => {
                    let mut p = world
                        .get_resource::<AlePlaces>()
                        .cloned()
                        .unwrap_or_default();
                    for (key, slot) in [
                        ("green", &mut p.green),
                        ("butts", &mut p.butts),
                        ("ring", &mut p.ring),
                        ("gather", &mut p.gather),
                    ] {
                        if args.get(key).is_some() {
                            *slot = point(args.get(key));
                        }
                    }
                    world.insert_resource(p);
                    json!({"ok": true})
                }
                "quiet" => {
                    let q = args.get("quiet").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<ShrineAle>().quiet = q;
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
            Ok(o)
        },
    );
}
