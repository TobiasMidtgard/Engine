//! On the road (Round 55, research §60): the story's side of the RPG's travel (G12,
//! `engine_rpg::travel`). The rules keep the waystations, the trips and the roll that says
//! whether something waits on the road; this is what people do about the road.
//!
//! * **Asking the way.** Anyone can be asked the way to a waystation the player hasn't found
//!   (way.yarn's `AskWay`). Who knows it is the places files' `road.ways` (`by`: names,
//!   `home:<prefix>`, `tag:<talk tag>`, `*`; and anyone whose home is there). They tell it in
//!   landmarks and the waystation becomes known (`rpg.discover`); one who doesn't know names
//!   one who does. A stranger (regard below Known) wants a coin for it.
//! * **Passage with a carter** (`road.carts`): booked with the master for the next time the
//!   cart leaves (the fee paid, `rpg.pay`), it sets out at its hour from its signpost with the
//!   player if they are there or by the master: `rpg.travel {to, safe: true}`, nothing waiting
//!   on the road by chance. Missed, the fee is kept, as carriers kept it.
//! * **The Road's letter** (`road.letters`, the Geleitbrief: a lord's conduct sold to
//!   travellers that made good what was robbed under it): bought for some days; a robbery in a
//!   region it covers is paid at any of its offices (`pays_at`) once, the robbery ended
//!   "letter" ([`crate::bounty::robbed`]).
//! * **The robbers' friend** (`road.askers`; the Coterels had villagers and parsons who told
//!   them who was on the road): a villager asks the player where they are bound ([`ASK_M`],
//!   once a day, way.yarn's `WhereBound`). One who sells it sets the band on that road
//!   (`rpg.ambush`; without it the story's own cart is waylaid). Waylaid there, the road was
//!   sold: who knew is the player's to work out (everyone they told). A robber of the band,
//!   beaten or bought, names who set them on, and the one named answers: held for the court on
//!   the robber's word, as the old approvers' appeals held their fellows
//!   ([`crate::case::open_by_approver`]), or made to pay the loss, or forgiven.

use std::collections::HashMap;

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::StoryEvent;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::case::{has_api, home_of, hour_words, name_of, place_at, set_fact};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

/// The road's talk.
pub const ROAD_FILE: &str = "dialogue/shared/way";
/// The question an asker puts.
pub const BOUND_NODE: &str = "WhereBound";
/// An asker puts the question within this (m) ...
pub const ASK_M: f64 = 8.0;
/// ... at most once in this many game hours.
pub const ASK_GAP_H: f64 = 20.0;
/// A road sold waits this many game days for the player.
pub const SOLD_DAYS: f64 = 2.0;
/// The cart waits this long past its hour (game hours).
pub const CART_LATE_H: f64 = 0.5;
/// The player sets out with the cart within this of its master (m), or at its signpost.
pub const CART_NEAR_M: f64 = 15.0;
/// A signpost's reach without the RPG (m; the RPG's SET_OUT_M).
pub const POST_M: f64 = 12.0;
/// A robbery this soon after a road sold was sprung (game hours) is its loss.
pub const LOSS_H: f64 = 3.0;
/// Where the band waits along the road when the story's own cart is waylaid.
pub const ALONG: f64 = 0.6;
const KEEP: usize = 24;

// ------------------------------------------------------------------------ the places files

/// Who knows the way to a waystation, and how they tell it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WayDef {
    /// The waystation's id ("halfbell").
    pub to: String,
    /// Names, `home:<prefix>`, `tag:<talk tag>`, or `*` (everyone).
    pub by: Vec<String>,
    /// The way in landmarks.
    pub words: String,
    /// What a stranger wants for it (chits).
    pub coin: u64,
}

/// A cart that takes passengers between two waystations once a day.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CartDef {
    pub master: String,
    pub from: String,
    pub to: String,
    /// The hour it leaves (0..24).
    pub leaves: f64,
    pub fee: u64,
}

/// A conduct sold to travellers: it makes good one robbery in the regions it covers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LetterDef {
    pub seller: String,
    pub name: String,
    pub fee: u64,
    pub days: f64,
    pub covers: Vec<String>,
    /// Who pays a claim on it (the seller always does).
    pub pays_at: Vec<String>,
}

/// One who asks the player where they are bound.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AskerDef {
    pub who: String,
    /// The waystations they ask about (the band's roads).
    pub roads: Vec<String>,
    /// Whether they sell what they hear, to whom (the band's name: its robbers' names begin
    /// with it), and why (STAND-IN).
    pub sells: bool,
    pub band: String,
    pub why: String,
}

/// The places files' `road`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoadDefs {
    pub ways: Vec<WayDef>,
    pub carts: Vec<CartDef>,
    pub letters: Vec<LetterDef>,
    pub askers: Vec<AskerDef>,
}

impl RoadDefs {
    pub fn extend(&mut self, o: RoadDefs) {
        self.ways.extend(o.ways);
        self.carts.extend(o.carts);
        self.letters.extend(o.letters);
        self.askers.extend(o.askers);
    }

    pub fn is_empty(&self) -> bool {
        self.ways.is_empty()
            && self.carts.is_empty()
            && self.letters.is_empty()
            && self.askers.is_empty()
    }
}

fn defs(world: &World) -> RoadDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|s| s.road.clone())
        .unwrap_or_default()
}

// ------------------------------------------------------------------------------- the state

/// A way told the player.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WayTold {
    pub who: String,
    pub to: String,
    pub to_name: String,
    pub at_h: f64,
    pub coin: u64,
}

/// Passage booked with a carter.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Booking {
    pub master: String,
    pub from: String,
    pub from_name: String,
    pub to: String,
    pub to_name: String,
    pub leaves_h: f64,
    pub fee: u64,
    /// "booked", "gone" (set out with the player), "missed", "stopped" (the trip refused:
    /// `why`).
    pub state: String,
    pub why: String,
}

/// A letter of conduct the player holds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Letter {
    pub name: String,
    pub seller: String,
    pub bought_h: f64,
    pub until_h: f64,
    pub covers: Vec<String>,
    pub pays_at: Vec<String>,
    /// "" good, "owed" (robbed under it: `robbed_by`, `owed`), "paid", "lapsed".
    pub state: String,
    pub robbed_by: String,
    pub robbed_h: f64,
    pub owed: u64,
    pub paid: u64,
}

/// The player told someone where they were bound.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Told {
    pub who: String,
    pub to: String,
    pub to_name: String,
    pub at_h: f64,
}

/// A road sold to a band.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sold {
    pub informer: String,
    pub band: String,
    pub why: String,
    pub to: String,
    pub to_name: String,
    pub region: String,
    /// Where the informer stood when they were told (the place of the sale).
    pub told_at: String,
    pub told_h: f64,
    /// "armed", "sprung", "named", "held", "paid", "forgiven", "lapsed".
    pub state: String,
    pub sprung_h: f64,
    /// Everyone the player told they were bound there (the informer among them).
    pub suspects: Vec<String>,
    /// What the robbery that followed took (chits and worth), and who robbed.
    pub loss: u64,
    pub robbed_by: String,
    /// The robber who named the informer, and the case that holds them.
    pub named_by: String,
    pub case: String,
}

impl Sold {
    /// Sprung or named, and not yet answered.
    pub fn open(&self) -> bool {
        matches!(self.state.as_str(), "sprung" | "named")
    }
}

#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Road {
    pub ways: Vec<WayTold>,
    pub bookings: Vec<Booking>,
    pub letters: Vec<Letter>,
    pub told: Vec<Told>,
    pub sold: Vec<Sold>,
    /// When each asker last asked (game hours).
    pub asked: HashMap<String, f64>,
    pub notes: Vec<String>,
    /// The asker's question open now (who, its talk's id).
    #[serde(skip)]
    pub asking: Option<(String, Option<u64>)>,
    /// Askers don't put their question by themselves (a scene that asks them itself).
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub cursor: MessageCursor<StoryEvent>,
    #[serde(skip)]
    pub version: u64,
}

impl Road {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    fn keep<T>(v: &mut Vec<T>) {
        if v.len() > KEEP {
            v.remove(0);
        }
    }
}

// --------------------------------------------------------------------------- the waystations

/// A waystation as the player knows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Station {
    pub id: String,
    pub name: String,
    pub region: String,
    pub road_km: f64,
    pub known: bool,
    pub here: bool,
}

/// Every waystation (`rpg.waystations`), in road order. Without the RPG: the ways' places,
/// known by the story's `known_<id>` facts.
pub fn stations(world: &mut World) -> Vec<Station> {
    if has_api(world, "rpg.waystations")
        && let Ok(v) = call_api(world, "rpg.waystations", json!({}))
    {
        return v["waystations"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|w| Station {
                        id: s(&w["id"]),
                        name: s(&w["name"]),
                        region: s(&w["region"]),
                        road_km: w["road_km"].as_f64().unwrap_or(0.0),
                        known: w["known"] == true,
                        here: w["here"] == true,
                    })
                    .collect()
            })
            .unwrap_or_default();
    }
    let ways = defs(world).ways;
    let facts = world.get_resource::<crate::story::StoryFacts>().cloned();
    let me = player(world).and_then(|p| pos_of(world, p));
    let mut out: Vec<Station> = Vec::new();
    for w in ways {
        if out.iter().any(|o| o.id == w.to) {
            continue;
        }
        let (name, region) = world
            .get_resource::<StoryWorld>()
            .and_then(|sw| sw.place(&w.to).map(|p| (p.title(), p.region.clone())))
            .unwrap_or_else(|| (w.to.clone(), String::new()));
        let at = place_at(world, &w.to);
        let known = facts
            .as_ref()
            .and_then(|f| f.get(&format!("known_{}", w.to)).cloned())
            .is_some_and(|v| v == json!(1) || v == json!(true));
        let here = matches!((me, at), (Some(a), Some(b)) if crate::case::flat(a, b) <= POST_M);
        out.push(Station {
            id: w.to.clone(),
            name,
            region,
            road_km: 0.0,
            known,
            here,
        });
    }
    out
}

fn s(v: &Json) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn station(world: &mut World, id: &str) -> Option<Station> {
    stations(world).into_iter().find(|w| w.id == id)
}

fn station_name(world: &mut World, id: &str) -> String {
    station(world, id)
        .map(|w| w.name)
        .unwrap_or_else(|| crate::case::place_name(world, id))
}

/// Makes a waystation known to the player (`rpg.discover`, else the fact).
fn discover(world: &mut World, id: &str) {
    if has_api(world, "rpg.discover") {
        let _ = call_api(world, "rpg.discover", json!({"id": id}));
    } else {
        set_fact(world, &format!("known_{id}"), json!(1));
    }
}

/// Whether the player stands by the signpost of `id`.
fn at_post(world: &mut World, id: &str) -> bool {
    if has_api(world, "rpg.waystations") {
        return station(world, id).is_some_and(|w| w.here);
    }
    let me = player(world).and_then(|p| pos_of(world, p));
    match (me, place_at(world, id)) {
        (Some(a), Some(b)) => crate::case::flat(a, b) <= POST_M,
        _ => false,
    }
}

// ------------------------------------------------------------------------- asking the way

/// Whether `e` (named `name`) knows the way of `w`.
fn knows_way(world: &World, e: Entity, name: &str, w: &WayDef) -> bool {
    let home = home_of(world, e);
    if !home.is_empty() && (home == w.to || home.starts_with(&format!("{}.", w.to))) {
        return true;
    }
    w.by.iter().any(|b| {
        if b == "*" || b == name {
            return true;
        }
        if let Some(p) = b.strip_prefix("home:") {
            return !home.is_empty() && (home == p || home.starts_with(&format!("{p}.")));
        }
        if let Some(t) = b.strip_prefix("tag:") {
            return world
                .get::<crate::quest_world::Talk>(e)
                .is_some_and(|tk| tk.tags.iter().any(|x| x == t));
        }
        false
    })
}

/// The way `e` would be asked: the first waystation in road order the player hasn't found
/// that has a way told of it, preferring one `e` knows. With whether they know it.
pub fn way_for(world: &mut World, e: Entity) -> Option<(WayDef, Station, bool)> {
    let name = name_of(world, e);
    let ways = defs(world).ways;
    let unknown: Vec<Station> = stations(world)
        .into_iter()
        .filter(|w| !w.known && !w.here)
        .collect();
    let mut first: Option<(WayDef, Station)> = None;
    for st in unknown {
        let Some(w) = ways.iter().find(|w| w.to == st.id) else {
            continue;
        };
        if knows_way(world, e, &name, w) {
            return Some((w.clone(), st, true));
        }
        if first.is_none() {
            first = Some((w.clone(), st));
        }
    }
    first.map(|(w, st)| (w, st, false))
}

/// One who knows the way of `w` and isn't `not` (the first name in its `by`).
fn who_knows(world: &mut World, w: &WayDef, not: &str) -> String {
    let dead = world
        .get_resource::<StoryWorld>()
        .map(|s| s.dead.clone())
        .unwrap_or_default();
    w.by.iter()
        .filter(|b| *b != "*" && !b.contains(':') && *b != not && !dead.contains(*b))
        .find(|b| crate::story::named(world, b).is_some())
        .cloned()
        .unwrap_or_default()
}

/// What a stranger wants for the way: its coin while the player is less than Known to them.
fn coin_for(world: &mut World, e: Entity, w: &WayDef) -> u64 {
    let tier = crate::standing::regard_of(world, e).map(|r| r.tier);
    if tier.is_some_and(|t| t >= engine_world::RegardTier::Known) {
        0
    } else {
        w.coin
    }
}

/// `who` tells the player the way they'd be asked: it becomes known. Its name, or why not.
pub fn tell_way(world: &mut World, who: &str) -> Result<String, String> {
    let e = crate::story::named(world, who).ok_or_else(|| format!("{who} isn't here."))?;
    let (w, st, knows) = way_for(world, e).ok_or("There's no road you don't know.")?;
    if !knows {
        return Err(format!("{who} doesn't know the way to {}.", st.name));
    }
    let coin = coin_for(world, e, &w);
    discover(world, &st.id);
    let now = game_hours(world);
    set_fact(world, &format!("way_{}", st.id), json!(who));
    let mut r = world.get_resource_or_insert_with(Road::default);
    r.ways.push(WayTold {
        who: who.to_string(),
        to: st.id.clone(),
        to_name: st.name.clone(),
        at_h: now,
        coin,
    });
    Road::keep(&mut r.ways);
    r.note(format!("{who} told the way to {}", st.name));
    Ok(st.name)
}

// ---------------------------------------------------------------------------------- carts

/// The next departure of `master`'s cart: its def and when (game hours).
pub fn next_cart(world: &World, master: &str) -> Option<(CartDef, f64)> {
    let now = game_hours(world);
    defs(world)
        .carts
        .into_iter()
        .filter(|c| c.master == master)
        .map(|c| {
            let day = (now / 24.0).floor();
            let mut t = day * 24.0 + c.leaves;
            if t < now + 0.1 {
                t += 24.0;
            }
            (c, t)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

fn booking_open(world: &World) -> Option<usize> {
    world
        .get_resource::<Road>()?
        .bookings
        .iter()
        .rposition(|b| b.state == "booked")
}

/// Pays `amount` to `to` (`rpg.pay`); why not.
fn pay(world: &mut World, amount: u64, to: &str) -> Result<(), String> {
    if amount == 0 || !has_api(world, "rpg.pay") {
        return Ok(());
    }
    let r = call_api(world, "rpg.pay", json!({"amount": amount, "to": to}))?;
    if r["ok"] == false {
        return Err(r["why"]
            .as_str()
            .unwrap_or("You haven't the chits.")
            .to_string());
    }
    Ok(())
}

/// Passage booked with `master` for their cart's next departure.
pub fn book(world: &mut World, master: &str) -> Result<Booking, String> {
    if booking_open(world).is_some() {
        return Err("You've passage booked already.".into());
    }
    let (c, leaves_h) =
        next_cart(world, master).ok_or_else(|| format!("{master} keeps no cart."))?;
    pay(world, c.fee, master)?;
    let b = Booking {
        master: master.to_string(),
        from_name: station_name(world, &c.from),
        to_name: station_name(world, &c.to),
        from: c.from,
        to: c.to,
        leaves_h,
        fee: c.fee,
        state: "booked".into(),
        why: String::new(),
    };
    set_fact(world, "cart_booked", json!(b.to));
    let mut r = world.get_resource_or_insert_with(Road::default);
    r.note(format!(
        "passage to {} with {master}: leaves {} at {}, {} chits",
        b.to_name,
        b.from_name,
        hour_words(leaves_h),
        b.fee
    ));
    r.bookings.push(b.clone());
    Road::keep(&mut r.bookings);
    Ok(b)
}

/// The player waits for the cart: the hours pass to just before it leaves.
pub fn wait_for_cart(world: &mut World) -> Result<f64, String> {
    let i = booking_open(world).ok_or("You've no passage booked.")?;
    let leaves = world.resource::<Road>().bookings[i].leaves_h;
    let left = leaves - game_hours(world) - 0.05;
    if left > 0.0 {
        crate::quest_world::wait_hours(world, left);
    }
    Ok(left.max(0.0))
}

fn near(world: &mut World, name: &str, m: f64) -> bool {
    let me = player(world).and_then(|p| pos_of(world, p));
    let them = crate::story::named(world, name).and_then(|e| pos_of(world, e));
    matches!((me, them), (Some(a), Some(b)) if crate::case::flat(a, b) <= m)
}

fn bark(world: &mut World, who: &str, node: &str) {
    if has_api(world, "story.bark") {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": ROAD_FILE, "node": node, "owner": who}),
        );
    }
}

/// The cart's hour: it sets out with the player, or without them.
fn carts(world: &mut World) {
    let Some(i) = booking_open(world) else {
        return;
    };
    let now = game_hours(world);
    let b = world.resource::<Road>().bookings[i].clone();
    if now < b.leaves_h {
        return;
    }
    let with_us = at_post(world, &b.from) || near(world, &b.master, CART_NEAR_M);
    if !with_us {
        if now > b.leaves_h + CART_LATE_H {
            let mut r = world.resource_mut::<Road>();
            r.bookings[i].state = "missed".into();
            r.note(format!(
                "{}'s cart left for {} without you (the fee kept)",
                b.master, b.to_name
            ));
            set_fact(world, &format!("cart_{}", b.to), json!("missed"));
            set_fact(world, "cart_booked", json!(""));
        }
        return;
    }
    // The carter knows the way: it is the player's from now.
    discover(world, &b.to);
    let mut args = json!({"to": b.to, "safe": true});
    // A road sold: without the RPG's ambush the band waits for the cart all the same.
    if !has_api(world, "rpg.ambush") && armed(world, &b.to).is_some() {
        args["waylaid"] = json!("bandits");
        args["along"] = json!(ALONG);
    }
    bark(world, &b.master, "CartLeaves");
    let res = if has_api(world, "rpg.travel") {
        call_api(world, "rpg.travel", args).map(|_| ())
    } else {
        Ok(())
    };
    let mut r = world.resource_mut::<Road>();
    match res {
        Ok(()) => {
            r.bookings[i].state = "gone".into();
            r.note(format!("set out for {} on {}'s cart", b.to_name, b.master));
        }
        Err(e) => {
            r.bookings[i].state = "stopped".into();
            r.bookings[i].why = e.clone();
            r.note(format!("{}'s cart couldn't take you: {e}", b.master));
        }
    }
    let state = r.bookings[i].state.clone();
    set_fact(world, &format!("cart_{}", b.to), json!(state));
    set_fact(world, "cart_booked", json!(""));
}

// -------------------------------------------------------------------------------- letters

/// The letter the player holds, good now (not lapsed, not spent).
fn letter_held(world: &World) -> Option<usize> {
    let now = game_hours(world);
    world
        .get_resource::<Road>()?
        .letters
        .iter()
        .rposition(|l| l.state.is_empty() && now <= l.until_h)
}

fn letter_def(world: &World, seller: &str) -> Option<LetterDef> {
    defs(world).letters.into_iter().find(|l| l.seller == seller)
}

/// The player buys `seller`'s letter.
pub fn buy_letter(world: &mut World, seller: &str) -> Result<Letter, String> {
    let d = letter_def(world, seller).ok_or_else(|| format!("{seller} sells no letter."))?;
    if letter_held(world).is_some() {
        return Err("You hold a letter already.".into());
    }
    pay(world, d.fee, seller)?;
    let now = game_hours(world);
    let mut pays_at = d.pays_at.clone();
    if !pays_at.contains(&d.seller) {
        pays_at.insert(0, d.seller.clone());
    }
    let l = Letter {
        name: d.name.clone(),
        seller: d.seller.clone(),
        bought_h: now,
        until_h: now + d.days * 24.0,
        covers: d.covers.clone(),
        pays_at,
        ..Default::default()
    };
    set_fact(world, "road_letter", json!(1));
    let mut r = world.get_resource_or_insert_with(Road::default);
    r.note(format!(
        "bought {} of {seller}: {} chits, good {} days on {}",
        d.name,
        d.fee,
        d.days,
        d.covers.join(" and ")
    ));
    r.letters.push(l.clone());
    Road::keep(&mut r.letters);
    Ok(l)
}

/// The letter owed on, payable by `who`.
fn letter_owed(world: &World, who: &str) -> Option<usize> {
    world
        .get_resource::<Road>()?
        .letters
        .iter()
        .rposition(|l| l.state == "owed" && l.pays_at.iter().any(|p| p == who))
}

/// A claim on the letter paid by `who`: what was paid.
pub fn claim(world: &mut World, who: &str) -> Result<u64, String> {
    let i = letter_owed(world, who).ok_or("Nothing's owed you on a letter here.")?;
    let l = world.resource::<Road>().letters[i].clone();
    let paid = crate::bounty::robbed::answer_by_letter(world, l.robbed_h, &l.robbed_by, &l.name)
        .unwrap_or(0);
    set_fact(world, "road_letter_paid", json!(paid));
    set_fact(world, "road_letter", json!(0));
    let mut r = world.resource_mut::<Road>();
    r.letters[i].state = "paid".into();
    r.letters[i].paid = paid;
    r.note(format!(
        "{who} paid {paid} chits on {} for the robbery by {}",
        l.name, l.robbed_by
    ));
    Ok(paid)
}

// ---------------------------------------------------------------------- the robbers' friend

/// The road to `to` sold and waiting: its index.
fn armed(world: &World, to: &str) -> Option<usize> {
    world
        .get_resource::<Road>()?
        .sold
        .iter()
        .rposition(|x| x.state == "armed" && x.to == to)
}

fn asker_def(world: &World, who: &str) -> Option<AskerDef> {
    defs(world).askers.into_iter().find(|a| a.who == who)
}

/// No talk going on, the law idle: an asker may put the question.
fn free_to_ask(world: &World) -> bool {
    let law_busy = world
        .get_resource::<crate::bounty::Law>()
        .is_some_and(|l| l.stop.is_some() || l.escort.is_some() || l.asked.is_some());
    let talking = world
        .get_resource::<crate::story::StoryRuns>()
        .is_some_and(|r| r.runs.iter().any(|x| !x.done && !x.bark && !x.scene));
    !law_busy && !talking
}

/// Whether the player knows any of `roads`.
fn knows_any(world: &mut World, roads: &[String]) -> bool {
    let st = stations(world);
    roads
        .iter()
        .any(|r| st.iter().any(|w| &w.id == r && w.known && !w.here))
}

/// `who` asks the player where they are bound (way.yarn's `WhereBound`).
pub fn ask(world: &mut World, who: &str) -> Result<(), String> {
    let now = game_hours(world);
    let r = call_api(
        world,
        "story.start",
        json!({"path": ROAD_FILE, "node": BOUND_NODE, "owner": who}),
    )?;
    let mut road = world.get_resource_or_insert_with(Road::default);
    road.asked.insert(who.to_string(), now);
    road.asking = Some((who.to_string(), r["id"].as_u64()));
    road.note(format!("{who} asked where you were bound"));
    Ok(())
}

/// Askers near the player put their question (once a day each).
fn askers(world: &mut World) {
    // The question open: wait for its talk to end.
    if let Some((_, id)) = world.resource::<Road>().asking.clone() {
        let done = world
            .get_resource::<crate::story::StoryRuns>()
            .is_none_or(|r| !r.runs.iter().any(|x| Some(x.id) == id && !x.done));
        if !done {
            return;
        }
        world.resource_mut::<Road>().asking = None;
    }
    if !free_to_ask(world) {
        return;
    }
    let now = game_hours(world);
    for a in defs(world).askers {
        let last = world.resource::<Road>().asked.get(&a.who).copied();
        if last.is_some_and(|l| now - l < ASK_GAP_H) || !near(world, &a.who, ASK_M) {
            continue;
        }
        if !knows_any(world, &a.roads) {
            continue;
        }
        if let Err(e) = ask(world, &a.who) {
            world
                .resource_mut::<Road>()
                .note(format!("{}'s question wouldn't start: {e}", a.who));
            // Not again this day.
            world
                .resource_mut::<Road>()
                .asked
                .insert(a.who.clone(), now);
        }
        return;
    }
}

/// The player tells `who` they are bound for `to`. One who sells it sets the band on that road.
pub fn bound(world: &mut World, who: &str, to: &str) -> Result<String, String> {
    let st = station(world, to).ok_or_else(|| format!("No waystation '{to}'."))?;
    let now = game_hours(world);
    let def = asker_def(world, who);
    {
        let mut r = world.get_resource_or_insert_with(Road::default);
        r.told.push(Told {
            who: who.to_string(),
            to: st.id.clone(),
            to_name: st.name.clone(),
            at_h: now,
        });
        Road::keep(&mut r.told);
        r.note(format!("told {who} you were bound for {}", st.name));
    }
    set_fact(world, &format!("road_told_{}", st.id), json!(who));
    let Some(d) = def.filter(|d| d.sells) else {
        return Ok(st.name);
    };
    // Sold where they told it: the informer answers in their own region's court.
    let (told_at, region) = place_of(world, who)
        .map(|(p, r)| (p, if r.is_empty() { st.region.clone() } else { r }))
        .unwrap_or_else(|| (String::new(), st.region.clone()));
    if has_api(world, "rpg.ambush") {
        let _ = call_api(
            world,
            "rpg.ambush",
            json!({"to": st.id, "kind": "bandits", "along": ALONG}),
        );
    }
    let mut r = world.resource_mut::<Road>();
    r.sold.push(Sold {
        informer: who.to_string(),
        band: d.band.clone(),
        why: d.why.clone(),
        to: st.id.clone(),
        to_name: st.name.clone(),
        region,
        told_at,
        told_h: now,
        state: "armed".into(),
        ..Default::default()
    });
    Road::keep(&mut r.sold);
    r.version += 1;
    Ok(st.name)
}

/// The region of the place `who` stands in.
fn place_of(world: &mut World, who: &str) -> Option<(String, String)> {
    let at = crate::story::named(world, who).and_then(|e| pos_of(world, e))?;
    let id = crate::case::place_holding(world, at);
    let region = world
        .get_resource::<StoryWorld>()?
        .place(&id)
        .map(|p| p.region.clone())?;
    Some((id, region))
}

/// Who the player told they were bound for `to` lately (the informer among them).
fn suspects(world: &World, to: &str, until: f64) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(r) = world.get_resource::<Road>() {
        for t in r
            .told
            .iter()
            .filter(|t| t.to == to && t.at_h <= until && until - t.at_h <= SOLD_DAYS * 24.0)
        {
            if !out.contains(&t.who) {
                out.push(t.who.clone());
            }
        }
    }
    out
}

/// Waylaid by robbers on a road sold: sprung.
fn waylaid(world: &mut World, ev: &StoryEvent) {
    if ev.item != "bandits" {
        return;
    }
    let Some(i) = armed(world, &ev.place) else {
        return;
    };
    let now = game_hours(world);
    let x = world.resource::<Road>().sold[i].clone();
    let sus = suspects(world, &x.to, now);
    {
        let mut r = world.resource_mut::<Road>();
        let s = &mut r.sold[i];
        s.state = "sprung".into();
        s.sprung_h = now;
        s.suspects = sus;
        r.note(format!(
            "waylaid on the road to {}: they were waiting for you",
            x.to_name
        ));
    }
    set_fact(world, &format!("road_sold_{}", x.to), json!("sprung"));
    // For the quest that follows (sold_on_the_road): its informer, road and suspects.
    let suspects = and_words(&world.resource::<Road>().sold[i].suspects);
    crate::quest_world::push_event(
        world,
        crate::quest_world::StoryEvent {
            kind: "road_sold".into(),
            actor: x.informer.clone(),
            target: "player".into(),
            place: x.to.clone(),
            item: x.band.clone(),
            amount: 1.0,
            data: json!({"road": x.to_name, "suspects": suspects}),
            at: now,
        },
    );
}

/// A robbery soon after a road was sprung is its loss; one under a letter is owed on it.
fn robbed(world: &mut World) {
    let now = game_hours(world);
    let Some(rob) = world
        .get_resource::<crate::bounty::Law>()
        .and_then(|l| l.robbed.last().cloned())
    else {
        return;
    };
    if !rob.open() {
        return;
    }
    let owed = rob.owed();
    let mut r = world.resource_mut::<Road>();
    if let Some(s) = r
        .sold
        .iter_mut()
        .rev()
        .find(|s| s.open() && s.loss == 0 && rob.hours >= s.sprung_h - 0.01)
        .filter(|s| now - s.sprung_h <= LOSS_H)
    {
        s.loss = owed;
        s.robbed_by = rob.by.clone();
    }
    if let Some(l) = r.letters.iter_mut().rev().find(|l| {
        l.state.is_empty()
            && rob.hours >= l.bought_h
            && rob.hours <= l.until_h
            && (l.covers.is_empty() || l.covers.contains(&rob.region))
    }) {
        l.state = "owed".into();
        l.robbed_by = rob.by.clone();
        l.robbed_h = rob.hours;
        l.owed = owed;
        let line = format!("robbed under {}: {owed} chits owed on it", l.name);
        r.note(line);
    }
    r.version += 1;
}

/// The road sold that `who` (one of its band) can name the informer of.
fn band_sold(world: &World, who: &str) -> Option<usize> {
    world.get_resource::<Road>()?.sold.iter().rposition(|s| {
        s.state == "sprung"
            && (s.robbed_by == who || (!s.band.is_empty() && who.starts_with(&s.band)))
    })
}

/// `who`, of the band, names who sold the road: the informer.
pub fn named(world: &mut World, who: &str) -> Result<String, String> {
    let i = band_sold(world, who).ok_or_else(|| format!("{who} has nobody to name."))?;
    let x = world.resource::<Road>().sold[i].clone();
    {
        let mut r = world.resource_mut::<Road>();
        r.sold[i].state = "named".into();
        r.sold[i].named_by = who.to_string();
        r.note(format!(
            "{who} named {} as the one who sold your road to {}",
            x.informer, x.to_name
        ));
    }
    set_fact(world, &format!("road_sold_{}", x.to), json!("named"));
    set_fact(world, "road_informer", json!(x.informer));
    Ok(x.informer)
}

/// The road sold whose informer has been named and not answered for it.
fn named_open(world: &World) -> Option<usize> {
    world
        .get_resource::<Road>()?
        .sold
        .iter()
        .rposition(|s| s.state == "named")
}

/// The player tells the reeve (or the watch, `guard`) who sold their road: held for the court
/// on the robber's word.
pub fn accuse(world: &mut World, guard: &str) -> Result<String, String> {
    let i = named_open(world).ok_or("Nobody's been named to you.")?;
    let x = world.resource::<Road>().sold[i].clone();
    let me = player(world).map(|p| name_of(world, p)).unwrap_or_default();
    let id = crate::case::open_by_approver(
        world,
        crate::case::ApproverCharge {
            named: x.informer.clone(),
            approver: x.named_by.clone(),
            to_name: x.to_name.clone(),
            region: x.region.clone(),
            // The sale was made where they were told, not on the road.
            place: if x.told_at.is_empty() {
                x.to.clone()
            } else {
                x.told_at.clone()
            },
            when_h: x.told_h,
            victim: me,
            to: x.to.clone(),
        },
    );
    {
        let mut r = world.resource_mut::<Road>();
        r.sold[i].state = "held".into();
        r.sold[i].case = id.clone();
        r.note(format!(
            "told {guard}: {} held for the court on {}'s word",
            x.informer, x.named_by
        ));
    }
    set_fact(world, &format!("road_sold_{}", x.to), json!("held"));
    Ok(x.informer)
}

/// The informer (`who`) pays the player's loss, and the reeve doesn't hear of it.
pub fn settle(world: &mut World, who: &str) -> Result<u64, String> {
    let i = named_open(world)
        .filter(|&i| world.resource::<Road>().sold[i].informer == who)
        .ok_or("They owe you nothing you can prove.")?;
    let x = world.resource::<Road>().sold[i].clone();
    let loss = x.loss.max(1);
    if has_api(world, "rpg.give") {
        let _ = call_api(world, "rpg.give", json!({"item": "chit", "count": loss}));
    }
    {
        let mut r = world.resource_mut::<Road>();
        r.sold[i].state = "paid".into();
        r.note(format!("{who} paid {loss} chits for the road sold"));
    }
    set_fact(world, &format!("road_sold_{}", x.to), json!("paid"));
    Ok(loss)
}

/// The informer (`who`) let off.
pub fn forgive(world: &mut World, who: &str) -> Result<(), String> {
    let i = named_open(world)
        .filter(|&i| world.resource::<Road>().sold[i].informer == who)
        .ok_or("They owe you nothing you can prove.")?;
    let to = world.resource::<Road>().sold[i].to.clone();
    {
        let mut r = world.resource_mut::<Road>();
        r.sold[i].state = "forgiven".into();
        r.note(format!("let {who} off for the road sold"));
    }
    set_fact(world, &format!("road_sold_{to}"), json!("forgiven"));
    Ok(())
}

/// Roads sold that the player never took lapse; the RPG's ambush is cleared with the last.
fn lapse(world: &mut World) {
    let now = game_hours(world);
    let mut cleared = Vec::new();
    {
        let Some(mut r) = world.get_resource_mut::<Road>() else {
            return;
        };
        for s in r.sold.iter_mut() {
            if s.state == "armed" && now - s.told_h > SOLD_DAYS * 24.0 {
                s.state = "lapsed".into();
                cleared.push(s.to.clone());
            }
        }
        for l in r.letters.iter_mut() {
            if l.state.is_empty() && now > l.until_h {
                l.state = "lapsed".into();
            }
        }
        if !cleared.is_empty() {
            r.version += 1;
        }
    }
    if !cleared.is_empty()
        && world
            .get_resource::<Road>()
            .is_some_and(|r| !r.sold.iter().any(|s| s.state == "armed"))
        && has_api(world, "rpg.ambush")
    {
        let _ = call_api(world, "rpg.ambush", json!({"clear": true}));
    }
}

// ------------------------------------------------------------------------------- each frame

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Road::default);
    let evs: Vec<StoryEvent> = {
        let mut cursor = world.resource::<Road>().cursor.clone();
        let evs = world
            .get_resource::<Messages<StoryEvent>>()
            .map(|m| cursor.read(m).cloned().collect())
            .unwrap_or_default();
        world.resource_mut::<Road>().cursor = cursor;
        evs
    };
    for ev in &evs {
        match ev.kind.as_str() {
            "waylaid" => waylaid(world, ev),
            // robbed::hear ran first this frame: the robbery is the law's last.
            "robbed" => robbed(world),
            _ => {}
        }
    }
    if defs(world).is_empty() {
        return;
    }
    carts(world);
    lapse(world);
    if !world.resource::<Road>().quiet {
        askers(world);
    }
}

// ------------------------------------------------------------------------------ the talk

/// "Halfbell and the Burnt Mill", "Gerda Lowe, Kit Fenn and Cobb Marsh".
pub fn and_words(v: &[String]) -> String {
    match v {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// `story_info("road", owner, what)`. Of the speaker: the way (`way_name`, `way_words`,
/// `way_knows`, `way_who`, `way_coin`), their cart (`cart_to`, `cart_from`, `cart_fee`,
/// `cart_leaves`, `cart_master`, `cart_booked`), their letter (`letter_sells`, `letter_name`,
/// `letter_fee`, `letter_days`, `letter_owed`, `letter_owed_chits`), the band (`band_sold`,
/// `sold_to`), the informer (`is_informer`, `loss`, `named_by`), `asker`, `told_to`. Of the
/// player (no owner): `knows` (text: an id), `letter_held`, `letter_name_held`, `letter_until`,
/// `booked`, `booked_to`, `booked_leaves`; of the last road sold that was sprung: `sold_to`,
/// `suspects`, `sprung` (nobody named yet), `informer` (once named), `named_by`, `loss`,
/// `answered` (held, paid, forgiven; "" not yet).
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, text: &str) -> Json {
    let now = game_hours(world);
    let Some(e) = owner else {
        return match what {
            "knows" => json!(stations(world).iter().any(|w| w.id == text && w.known)),
            "letter_held" => json!(letter_held(world).is_some()),
            "letter_name_held" | "letter_until" => {
                let l = letter_held(world).map(|i| world.resource::<Road>().letters[i].clone());
                match (what, l) {
                    ("letter_name_held", Some(l)) => json!(l.name),
                    ("letter_until", Some(l)) => json!(days_words(l.until_h - now)),
                    _ => json!(""),
                }
            }
            "booked" | "booked_to" | "booked_leaves" => {
                let b = booking_open(world).map(|i| world.resource::<Road>().bookings[i].clone());
                match (what, b) {
                    ("booked", b) => json!(b.is_some()),
                    ("booked_to", Some(b)) => json!(b.to_name),
                    ("booked_leaves", Some(b)) => json!(hour_words(b.leaves_h)),
                    _ => json!(""),
                }
            }
            "informer" | "sold_to" | "suspects" | "sprung" | "named_by" | "loss" | "answered" => {
                let x = world.get_resource::<Road>().and_then(|r| {
                    r.sold
                        .iter()
                        .rev()
                        .find(|s| s.state != "armed" && s.state != "lapsed")
                        .cloned()
                });
                let Some(x) = x else {
                    return if what == "sprung" {
                        json!(false)
                    } else if what == "loss" {
                        json!(0)
                    } else {
                        json!("")
                    };
                };
                let answered = matches!(x.state.as_str(), "held" | "paid" | "forgiven");
                match what {
                    "informer" => json!(if x.state == "named" || answered {
                        x.informer
                    } else {
                        String::new()
                    }),
                    "answered" => json!(if answered { x.state } else { String::new() }),
                    "sold_to" => json!(x.to_name),
                    "suspects" => json!(and_words(&x.suspects)),
                    "sprung" => json!(x.state == "sprung"),
                    "loss" => json!(x.loss),
                    _ => json!(x.named_by),
                }
            }
            _ => Json::Null,
        };
    };
    let name = name_of(world, e);
    match what {
        "way_name" | "way_words" | "way_knows" | "way_who" | "way_coin" => {
            let Some((w, st, knows)) = way_for(world, e) else {
                return match what {
                    "way_knows" => json!(false),
                    "way_coin" => json!(0),
                    _ => json!(""),
                };
            };
            match what {
                "way_name" => json!(st.name),
                "way_words" => json!(w.words),
                "way_knows" => json!(knows),
                "way_who" => json!(who_knows(world, &w, &name)),
                _ => json!(if knows { coin_for(world, e, &w) } else { 0 }),
            }
        }
        "cart_to" | "cart_from" | "cart_fee" | "cart_leaves" | "cart_master" => {
            let c = next_cart(world, &name);
            match (what, c) {
                ("cart_master", c) => json!(c.is_some()),
                ("cart_fee", c) => json!(c.map_or(0, |c| c.0.fee)),
                ("cart_to", Some((c, _))) => json!(station_name(world, &c.to)),
                ("cart_from", Some((c, _))) => json!(station_name(world, &c.from)),
                ("cart_leaves", Some((_, t))) => json!(hour_words(t)),
                _ => json!(""),
            }
        }
        "cart_booked" => json!(
            booking_open(world)
                .is_some_and(|i| world.resource::<Road>().bookings[i].master == name)
        ),
        "letter_sells" | "letter_name" | "letter_fee" | "letter_days" => {
            let d = letter_def(world, &name);
            match (what, d) {
                ("letter_sells", d) => json!(d.is_some()),
                ("letter_name", Some(d)) => json!(d.name),
                ("letter_fee", d) => json!(d.map_or(0, |d| d.fee)),
                ("letter_days", d) => json!(d.map_or(0.0, |d| d.days)),
                _ => json!(""),
            }
        }
        "letter_owed" => json!(letter_owed(world, &name).is_some()),
        "letter_owed_chits" => {
            json!(letter_owed(world, &name).map_or(0, |i| world.resource::<Road>().letters[i].owed))
        }
        "band_sold" => json!(band_sold(world, &name).is_some()),
        "sold_to" => json!(
            band_sold(world, &name)
                .or_else(|| named_open(world))
                .map(|i| world.resource::<Road>().sold[i].to_name.clone())
                .unwrap_or_default()
        ),
        "is_informer" | "loss" | "named_by" => {
            let x = named_open(world)
                .map(|i| world.resource::<Road>().sold[i].clone())
                .filter(|x| x.informer == name);
            match (what, x) {
                ("is_informer", x) => json!(x.is_some()),
                ("loss", x) => json!(x.map_or(0, |x| x.loss.max(1))),
                ("named_by", Some(x)) => json!(x.named_by),
                _ => json!(""),
            }
        }
        "asker" => json!(asker_def(world, &name).is_some()),
        "told_to" => json!(
            world
                .get_resource::<Road>()
                .and_then(|r| r.told.iter().rev().find(|t| t.who == name))
                .map(|t| t.to_name.clone())
                .unwrap_or_default()
        ),
        _ => Json::Null,
    }
}

/// "seven days", "a day", "under a day".
pub fn days_words(hours: f64) -> String {
    let d = (hours / 24.0).floor() as i64;
    match d {
        i64::MIN..=0 => "under a day".into(),
        1 => "a day".into(),
        n => format!("{} days", crate::purge::number_words(n as usize)),
    }
}

pub fn state(world: &World) -> Json {
    let Some(r) = world.get_resource::<Road>() else {
        return json!({"ways": [], "bookings": [], "letters": [], "told": [], "sold": [],
                      "notes": []});
    };
    json!({
        "ways": r.ways, "bookings": r.bookings, "letters": r.letters, "told": r.told,
        "sold": r.sold, "notes": r.notes, "asking": r.asking.as_ref().map(|a| a.0.clone()),
        "now": game_hours(world),
    })
}

/// After a load: read only what comes next.
pub fn after_load(world: &mut World) {
    let c = world
        .get_resource::<Messages<StoryEvent>>()
        .map(Messages::get_cursor_current);
    let mut r = world.get_resource_or_insert_with(Road::default);
    if let Some(c) = c {
        r.cursor = c;
    }
    r.asking = None;
    r.version += 1;
}

fn arg(args: &Json, k: &str) -> String {
    args[k].as_str().unwrap_or_default().to_string()
}

pub fn register(app: &mut App) {
    app.init_resource::<Road>();
    app.register_api(
        "story.road",
        "On the road (the story's side of the RPG's travel): {act: \"way\", who} who tells the \
         way they'd be asked (it becomes known); {act: \"book\", master} passage on their cart \
         (fee paid); {act: \"wait\"} the hours pass to the cart's; {act: \"letter\", seller} \
         buys their letter of conduct; {act: \"claim\", who} a claim on it paid; {act: \
         \"ask\", who} they ask where the player is bound; {act: \"bound\", who, to} the player \
         tells them (one who sells it sets the band on that road); {act: \"named\", who} a \
         robber names who sold the road; {act: \"accuse\", guard} the one named held for the \
         court; {act: \"settle\" | \"forgive\", who} the one named pays the loss, or is let \
         off; {act: \"quiet\", on} askers wait to be asked. Returns the road's state (ways \
         told, bookings, letters, who was told what, roads sold) with ok, why.",
        r#"{"act": "way", "who": "Kit Fenn"}"#,
        |world, args| {
            let act = arg(&args, "act");
            let res: Result<Json, String> = match act.as_str() {
                "way" => tell_way(world, &arg(&args, "who")).map(|n| json!({"to": n})),
                "book" => book(world, &arg(&args, "master")).map(|b| json!({"booking": b})),
                "wait" => wait_for_cart(world).map(|h| json!({"hours": h})),
                "letter" => buy_letter(world, &arg(&args, "seller")).map(|l| json!({"letter": l})),
                "claim" => claim(world, &arg(&args, "who")).map(|p| json!({"paid": p})),
                "ask" => ask(world, &arg(&args, "who")).map(|()| json!({})),
                "bound" => {
                    bound(world, &arg(&args, "who"), &arg(&args, "to")).map(|n| json!({"to": n}))
                }
                "named" => named(world, &arg(&args, "who")).map(|n| json!({"informer": n})),
                "accuse" => accuse(world, &arg(&args, "guard")).map(|n| json!({"held": n})),
                "settle" => settle(world, &arg(&args, "who")).map(|c| json!({"paid": c})),
                "forgive" => forgive(world, &arg(&args, "who")).map(|()| json!({})),
                "quiet" => {
                    world.resource_mut::<Road>().quiet = args["on"] != false;
                    Ok(json!({}))
                }
                "" => Ok(json!({})),
                other => return Err(format!("story.road: no act \"{other}\"")),
            };
            let out = match res {
                Ok(mut v) => {
                    v["ok"] = json!(true);
                    v
                }
                Err(why) => json!({"ok": false, "why": why}),
            };
            let mut st = state(world);
            if let (Json::Object(o), Json::Object(extra)) = (&mut st, out) {
                o.extend(extra);
            }
            Ok(st)
        },
    );
}
